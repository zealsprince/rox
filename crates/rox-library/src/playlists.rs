use std::sync::Arc;

use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::order::Order;
use crate::projection::{
    FilterSet, Filterable, Projection, QueryField, SortKey, TrackFields, parse_query,
};

/// No foreign key or uniqueness on (playlist, track): dead tracks keep rows, repeats are allowed.
pub fn init_schema(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS playlists (
            id        INTEGER PRIMARY KEY,
            name      TEXT NOT NULL,
            created   INTEGER NOT NULL,
            updated   INTEGER NOT NULL,
            favourite INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS playlist_tracks (
            id          INTEGER PRIMARY KEY,
            playlist_id INTEGER NOT NULL,
            track_id    INTEGER NOT NULL,
            position    INTEGER NOT NULL,
            title       TEXT NOT NULL,
            artist      TEXT NOT NULL,
            album       TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS playlist_tracks_list
            ON playlist_tracks (playlist_id, position);",
    )?;

    let sql: Option<String> = conn
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'playlist_tracks'",
            [],
            |row| row.get(0),
        )
        .ok();
    if sql.is_some_and(|sql| sql.contains("UNIQUE")) {
        conn.execute_batch(
            "CREATE TABLE playlist_tracks_new (
                id          INTEGER PRIMARY KEY,
                playlist_id INTEGER NOT NULL,
                track_id    INTEGER NOT NULL,
                position    INTEGER NOT NULL,
                title       TEXT NOT NULL,
                artist      TEXT NOT NULL,
                album       TEXT NOT NULL
            );
            INSERT INTO playlist_tracks_new
                SELECT id, playlist_id, track_id, position, title, artist, album
                FROM playlist_tracks;
            DROP TABLE playlist_tracks;
            ALTER TABLE playlist_tracks_new RENAME TO playlist_tracks;
            CREATE INDEX IF NOT EXISTS playlist_tracks_list
                ON playlist_tracks (playlist_id, position);",
        )?;
    }

    let has_favourite = conn
        .prepare("SELECT 1 FROM pragma_table_info('playlists') WHERE name = 'favourite'")?
        .exists([])?;
    if !has_favourite {
        conn.execute_batch(
            "ALTER TABLE playlists ADD COLUMN favourite INTEGER NOT NULL DEFAULT 0;",
        )?;
    }
    Ok(())
}

const DANGLING: &str = "NOT EXISTS (SELECT 1 FROM tracks x WHERE x.id = playlist_tracks.track_id)";

pub fn reattach(conn: &Connection) -> rusqlite::Result<Option<usize>> {
    use crate::store::update_if_any;

    update_if_any(
        conn,
        "playlist_tracks, tracks t",
        "UPDATE playlist_tracks SET path = t.path FROM tracks t",
        "t.id = playlist_tracks.track_id AND t.source = 'local'
           AND playlist_tracks.path <> t.path",
    )?;

    if !has_dangling(conn)? {
        return Ok(None);
    }
    let relink = "UPDATE playlist_tracks SET track_id = t.id FROM tracks t";

    // A plugin key can read like a path on disk, so a member only relinks within its own source.
    let by_path = update_if_any(
        conn,
        "playlist_tracks, tracks t",
        relink,
        &format!(
            "playlist_tracks.path <> '' AND playlist_tracks.source = 'local'
               AND t.source = 'local' AND t.path = playlist_tracks.path AND {DANGLING}"
        ),
    )?;
    let by_source = update_if_any(
        conn,
        "playlist_tracks, tracks t",
        relink,
        &format!(
            "playlist_tracks.path <> '' AND playlist_tracks.source <> 'local'
               AND t.source = playlist_tracks.source AND t.path = playlist_tracks.path
               AND {DANGLING}"
        ),
    )?;

    // A service's playlist holds its own source's tracks only, so no local file stands in there.
    let (by_t, by_c) = (
        crate::listens::artist_matches("t.artist", "playlist_tracks.artist"),
        crate::listens::artist_matches("c.artist", "playlist_tracks.artist"),
    );
    let by_tags = update_if_any(
        conn,
        "playlist_tracks",
        &format!(
            "UPDATE playlist_tracks SET (track_id, path, source) = (
             SELECT t.id, t.path, t.source FROM tracks t WHERE t.source = 'local'
               AND t.title = playlist_tracks.title AND {by_t}
               AND t.album = playlist_tracks.album)"
        ),
        &format!(
            "{DANGLING}
               AND NOT (playlist_tracks.title = '' AND playlist_tracks.artist = ''
                        AND playlist_tracks.album = '')
               AND playlist_tracks.playlist_id NOT IN
                   (SELECT id FROM playlists WHERE source IS NOT NULL)
               AND (SELECT COUNT(*) FROM tracks c WHERE c.source = 'local'
                    AND c.title = playlist_tracks.title AND {by_c}
                    AND c.album = playlist_tracks.album) = 1"
        ),
    )?;
    Ok(Some(by_path + by_source + by_tags))
}

fn has_dangling(conn: &Connection) -> rusqlite::Result<bool> {
    conn.query_row(
        &format!("SELECT EXISTS (SELECT 1 FROM playlist_tracks WHERE {DANGLING})"),
        [],
        |row| row.get::<_, i64>(0),
    )
    .map(|found| found == 1)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlaylistKind {
    #[default]
    Static,
    Smart,
}

impl PlaylistKind {
    fn from_column(value: i64) -> PlaylistKind {
        match value {
            1 => PlaylistKind::Smart,
            _ => PlaylistKind::Static,
        }
    }

    fn column(self) -> i64 {
        match self {
            PlaylistKind::Static => 0,
            PlaylistKind::Smart => 1,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SmartDef {
    pub query: String,
    pub filter: FilterSet,
    /// The order the matched tracks run in, which is the library's own when empty.
    #[serde(with = "stored_sort")]
    pub sort: Order,
    pub limit: Option<u32>,
    /// Top-level keys a newer rox wrote, carried through an edit so saving here keeps them.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// How a definition's order is stored: null for the library's own, one sort as the pair of
/// its key and whether it descends, and more than one as a list of sorts. A build that
/// reads only the pair can't read a list, so it locks the playlist and loses none of the
/// sorts. A key this build doesn't have fails the read the same way, where an `Order` read
/// on its own would drop the sort.
mod stored_sort {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use crate::order::{Order, Sort};
    use crate::projection::SortKey;

    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Stored {
        Pair(SortKey, bool),
        List(Vec<Sort>),
    }

    pub fn serialize<S: Serializer>(order: &Order, serializer: S) -> Result<S::Ok, S::Error> {
        match order.sorts() {
            [] => serializer.serialize_none(),

            [one] => (one.key, one.descending).serialize(serializer),

            many => many.serialize(serializer),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Order, D::Error> {
        Ok(match Option::<Stored>::deserialize(deserializer)? {
            None => Order::default(),

            Some(Stored::Pair(key, descending)) => Order::by(key, descending),

            Some(Stored::List(sorts)) => sorts.into_iter().collect(),
        })
    }
}

/// What a playlist row holds in its definition column.
#[derive(Clone, Debug, PartialEq)]
pub enum Stored {
    Absent,
    Readable(SmartDef),
    /// A JSON object this build can't read: it names a field, sort or value from a newer rox.
    Newer(String),
    /// Text that isn't a JSON object at all, so no rox wrote it as it stands.
    Damaged(String),
}

impl Stored {
    fn of(json: String) -> Stored {
        if let Ok(def) = serde_json::from_str(&json) {
            return Stored::Readable(def);
        }

        let object = serde_json::from_str::<serde_json::Value>(&json).is_ok_and(|v| v.is_object());
        if object {
            Stored::Newer(json)
        } else {
            Stored::Damaged(json)
        }
    }

    pub fn readable(self) -> Option<SmartDef> {
        match self {
            Stored::Readable(def) => Some(def),
            _ => None,
        }
    }

    /// The stored text when it can't be edited here, which locks the playlist to rename and
    /// delete.
    pub fn locked(&self) -> Option<&str> {
        match self {
            Stored::Newer(raw) | Stored::Damaged(raw) => Some(raw),
            Stored::Absent | Stored::Readable(_) => None,
        }
    }
}

impl SmartDef {
    /// Whether a play can change what the definition matches or the order it runs in.
    pub fn reads_listens(&self) -> bool {
        let asks = parse_query(&self.query)
            .iter()
            .any(|term| matches!(term.field, Some(QueryField::Plays | QueryField::LastPlayed)));
        let sorts = self
            .sort
            .sorts()
            .iter()
            .any(|sort| matches!(sort.key, SortKey::Plays | SortKey::LastPlayed));

        asks || sorts
    }

    pub fn ids(&self, projection: &Projection, order: Arc<Vec<u32>>) -> Vec<i64> {
        self.rows(projection, order)
            .iter()
            .filter_map(|&row| projection.db_id.get(row as usize).copied())
            .collect()
    }

    pub fn rows(&self, projection: &Projection, order: Arc<Vec<u32>>) -> Vec<u32> {
        let (rows, _) = crate::view::view_for(
            projection,
            order,
            &crate::view::ViewSpec {
                query: &self.query,
                filter: &self.filter,
                similar: None,
                tracks: &self.sort,
                grouping: None,
            },
        );
        let mut rows: Vec<u32> = rows
            .iter()
            .filter_map(|row| match row {
                crate::view::Row::Track(row) => Some(*row),
                _ => None,
            })
            .collect();
        if let Some(limit) = self.limit {
            rows.truncate(limit as usize);
        }
        rows
    }
}

#[derive(Clone)]
pub struct Playlist {
    pub id: i64,
    pub name: String,
    pub tracks: u64,
    pub favourite: bool,
    pub kind: PlaylistKind,
    /// The source whose service holds it, `None` for one of rox's own.
    pub source: Option<String>,
}

#[derive(Clone)]
pub struct PlaylistTrack {
    pub member_id: i64,
    pub track_id: i64,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub year: u16,
    pub genre: String,
    pub duration_ms: u32,
    pub codec: String,
    pub bitrate_kbps: u16,
    pub sample_rate_hz: u32,
    pub bit_depth: u8,
    pub rating: u8,
    pub path: String,
    pub source: String,
}

impl Filterable for PlaylistTrack {
    fn fields(&self) -> TrackFields<'_> {
        TrackFields {
            db_id: Some(self.track_id),
            title: &self.title,
            artist: &self.artist,
            album_artist: &self.album_artist,
            album: &self.album,
            genre: &self.genre,
            year: self.year,
            codec: &self.codec,
            path: &self.path,
            source: &self.source,
        }
    }
}

pub fn create(conn: &Connection, name: &str, now: i64) -> rusqlite::Result<i64> {
    conn.execute(
        "INSERT INTO playlists (name, created, updated) VALUES (?1, ?2, ?2)",
        rusqlite::params![name, now],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn create_smart(
    conn: &Connection,
    name: &str,
    def: &SmartDef,
    now: i64,
) -> rusqlite::Result<i64> {
    conn.execute(
        "INSERT INTO playlists (name, created, updated, kind, definition)
         VALUES (?1, ?2, ?2, ?3, ?4)",
        rusqlite::params![name, now, PlaylistKind::Smart.column(), encode(def)],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn set_definition(
    conn: &Connection,
    id: i64,
    def: &SmartDef,
    now: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE playlists SET definition = ?2, kind = ?3, updated = ?4 WHERE id = ?1",
        rusqlite::params![id, encode(def), PlaylistKind::Smart.column(), now],
    )?;
    Ok(())
}

pub fn definition(conn: &Connection, id: i64) -> rusqlite::Result<Option<SmartDef>> {
    stored(conn, id).map(Stored::readable)
}

pub fn stored(conn: &Connection, id: i64) -> rusqlite::Result<Stored> {
    let json: Option<String> = conn
        .query_row(
            "SELECT definition FROM playlists WHERE id = ?1",
            [id],
            |row| row.get(0),
        )
        .optional()?
        .flatten();

    Ok(json.map_or(Stored::Absent, Stored::of))
}

fn encode(def: &SmartDef) -> String {
    serde_json::to_string(def).unwrap_or_default()
}

pub fn rename(conn: &Connection, id: i64, name: &str, now: i64) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE playlists SET name = ?2, updated = ?3 WHERE id = ?1",
        rusqlite::params![id, name, now],
    )?;
    Ok(())
}

pub fn delete(conn: &mut Connection, id: i64) -> rusqlite::Result<()> {
    let tx = crate::store::write_transaction(conn)?;
    tx.execute("DELETE FROM playlist_tracks WHERE playlist_id = ?1", [id])?;
    tx.execute("DELETE FROM playlists WHERE id = ?1", [id])?;
    tx.commit()
}

pub fn list(conn: &Connection) -> rusqlite::Result<Vec<Playlist>> {
    let mut stmt = conn.prepare_cached(
        "SELECT p.id, p.name,
                (SELECT COUNT(*) FROM playlist_tracks m WHERE m.playlist_id = p.id),
                p.favourite, p.kind, p.source
         FROM playlists p
         ORDER BY p.favourite DESC, p.updated DESC, p.id DESC",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(Playlist {
            id: row.get(0)?,
            name: row.get(1)?,
            tracks: row.get::<_, i64>(2)? as u64,
            favourite: row.get::<_, i64>(3)? != 0,
            kind: PlaylistKind::from_column(row.get(4)?),
            source: row.get(5)?,
        })
    })?;
    rows.collect()
}

pub fn ensure_favourites(conn: &Connection, now: i64) -> rusqlite::Result<i64> {
    if let Some(id) = favourites_id(conn)? {
        return Ok(id);
    }
    conn.execute(
        "INSERT INTO playlists (name, created, updated, favourite)
         VALUES ('Favourites', ?1, ?1, 1)",
        [now],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn favourites_id(conn: &Connection) -> rusqlite::Result<Option<i64>> {
    conn.query_row(
        "SELECT id FROM playlists WHERE favourite = 1 ORDER BY id LIMIT 1",
        [],
        |row| row.get(0),
    )
    .optional()
}

pub fn favourite_track_ids(conn: &Connection) -> rusqlite::Result<Vec<i64>> {
    let Some(fav) = favourites_id(conn)? else {
        return Ok(Vec::new());
    };
    let mut stmt =
        conn.prepare_cached("SELECT track_id FROM playlist_tracks WHERE playlist_id = ?1")?;
    let rows = stmt.query_map([fav], |row| row.get(0))?;
    rows.collect()
}

fn dedupe_favourite_members(conn: &Connection, fav: i64) -> rusqlite::Result<usize> {
    conn.execute(
        "DELETE FROM playlist_tracks
          WHERE playlist_id = ?1
            AND id NOT IN (SELECT MIN(id) FROM playlist_tracks
                            WHERE playlist_id = ?1 GROUP BY track_id)",
        [fav],
    )
}

pub fn dedupe_favourites(conn: &Connection, now: i64) -> rusqlite::Result<usize> {
    let Some(fav) = favourites_id(conn)? else {
        return Ok(0);
    };
    let dropped = dedupe_favourite_members(conn, fav)?;
    if dropped > 0 {
        conn.execute(
            "UPDATE playlists SET updated = ?2 WHERE id = ?1",
            rusqlite::params![fav, now],
        )?;
    }
    Ok(dropped)
}

pub fn is_favourite(conn: &Connection, track_id: i64) -> rusqlite::Result<bool> {
    let Some(fav) = favourites_id(conn)? else {
        return Ok(false);
    };
    Ok(conn
        .query_row(
            "SELECT 1 FROM playlist_tracks WHERE playlist_id = ?1 AND track_id = ?2 LIMIT 1",
            rusqlite::params![fav, track_id],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

pub fn set_favourite(
    conn: &mut Connection,
    track_id: i64,
    on: bool,
    now: i64,
) -> rusqlite::Result<()> {
    let tx = crate::store::write_transaction(conn)?;
    set_favourite_in(&tx, track_id, on, now)?;
    tx.commit()
}

/// Hearts or unhearts each track and every track linked to it, all of them or none.
pub fn set_favourites(
    conn: &mut Connection,
    track_ids: &[i64],
    on: bool,
    now: i64,
) -> rusqlite::Result<()> {
    let tx = crate::store::write_transaction(conn)?;
    for &id in track_ids {
        for member in crate::links::members(&tx, id).unwrap_or_else(|_| vec![id]) {
            set_favourite_in(&tx, member, on, now)?;
        }
    }
    tx.commit()
}

fn set_favourite_in(conn: &Connection, track_id: i64, on: bool, now: i64) -> rusqlite::Result<()> {
    let fav = ensure_favourites(conn, now)?;
    let member = conn
        .query_row(
            "SELECT 1 FROM playlist_tracks WHERE playlist_id = ?1 AND track_id = ?2 LIMIT 1",
            rusqlite::params![fav, track_id],
            |_| Ok(()),
        )
        .optional()?
        .is_some();
    match (on, member) {
        (true, false) => add_in(conn, fav, &[track_id], now).map(|_| ()),
        (false, true) => {
            conn.execute(
                "DELETE FROM playlist_tracks WHERE playlist_id = ?1 AND track_id = ?2",
                rusqlite::params![fav, track_id],
            )?;
            conn.execute(
                "UPDATE playlists SET updated = ?2 WHERE id = ?1",
                rusqlite::params![fav, now],
            )?;
            Ok(())
        }
        _ => Ok(()),
    }
}

pub fn add(
    conn: &mut Connection,
    playlist_id: i64,
    track_ids: &[i64],
    now: i64,
) -> rusqlite::Result<Vec<i64>> {
    if track_ids.is_empty() {
        return Ok(Vec::new());
    }
    let tx = crate::store::write_transaction(conn)?;
    let added = add_in(&tx, playlist_id, track_ids, now)?;
    tx.commit()?;

    Ok(added)
}

fn add_in(
    conn: &Connection,
    playlist_id: i64,
    track_ids: &[i64],
    now: i64,
) -> rusqlite::Result<Vec<i64>> {
    let mut next: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(position) + 1, 0) FROM playlist_tracks WHERE playlist_id = ?1",
            [playlist_id],
            |row| row.get(0),
        )
        .unwrap_or(0);
    let mut added_ids: Vec<i64> = Vec::with_capacity(track_ids.len());
    {
        let mut insert = conn.prepare_cached(
            "INSERT INTO playlist_tracks
                (playlist_id, track_id, position, title, artist, album, path, source)
             SELECT ?1, t.id, ?3, t.title, t.artist, t.album, t.path, t.source
             FROM tracks t WHERE t.id = ?2
               AND EXISTS (SELECT 1 FROM playlists WHERE id = ?1)
               AND (t.source <> 'unknown'
                    OR ?1 IN (SELECT id FROM playlists WHERE favourite = 1))",
        )?;
        for &track_id in track_ids {
            let added = insert.execute(rusqlite::params![playlist_id, track_id, next])?;

            if added > 0 {
                added_ids.push(conn.last_insert_rowid());
                next += 1;
            }
        }
    }
    if favourites_id(conn)? == Some(playlist_id) {
        dedupe_favourite_members(conn, playlist_id)?;

        let alive: std::collections::HashSet<i64> = {
            let mut stmt = conn.prepare("SELECT id FROM playlist_tracks WHERE playlist_id = ?1")?;
            let rows = stmt.query_map([playlist_id], |row| row.get::<_, i64>(0))?;
            rows.filter_map(Result::ok).collect()
        };
        added_ids.retain(|id| alive.contains(id));
    }
    conn.execute(
        "UPDATE playlists SET updated = ?2 WHERE id = ?1",
        rusqlite::params![playlist_id, now],
    )?;

    Ok(added_ids)
}

pub fn remove_member(conn: &Connection, member_id: i64, now: i64) -> rusqlite::Result<()> {
    let playlist_id: Option<i64> = conn
        .query_row(
            "SELECT playlist_id FROM playlist_tracks WHERE id = ?1",
            [member_id],
            |row| row.get(0),
        )
        .ok();
    conn.execute("DELETE FROM playlist_tracks WHERE id = ?1", [member_id])?;
    if let Some(playlist_id) = playlist_id {
        conn.execute(
            "UPDATE playlists SET updated = ?2 WHERE id = ?1",
            rusqlite::params![playlist_id, now],
        )?;
    }
    Ok(())
}

pub fn move_member(
    conn: &mut Connection,
    member_id: i64,
    to_playlist: i64,
    now: i64,
) -> rusqlite::Result<()> {
    let from: Option<i64> = conn
        .query_row(
            "SELECT playlist_id FROM playlist_tracks WHERE id = ?1",
            [member_id],
            |row| row.get(0),
        )
        .ok();
    let Some(from) = from else { return Ok(()) };
    if from == to_playlist {
        return Ok(());
    }
    let tx = crate::store::write_transaction(conn)?;
    let next: i64 = tx
        .query_row(
            "SELECT COALESCE(MAX(position) + 1, 0) FROM playlist_tracks WHERE playlist_id = ?1",
            [to_playlist],
            |row| row.get(0),
        )
        .unwrap_or(0);
    tx.execute(
        "UPDATE playlist_tracks SET playlist_id = ?2, position = ?3 WHERE id = ?1",
        rusqlite::params![member_id, to_playlist, next],
    )?;
    tx.execute(
        "UPDATE playlists SET updated = ?2 WHERE id = ?1 OR id = ?3",
        rusqlite::params![from, now, to_playlist],
    )?;
    tx.commit()
}

pub fn reorder(
    conn: &mut Connection,
    playlist_id: i64,
    member_ids: &[i64],
    now: i64,
) -> rusqlite::Result<()> {
    let tx = crate::store::write_transaction(conn)?;
    {
        let mut stmt = tx.prepare_cached(
            "UPDATE playlist_tracks SET position = ?2 WHERE id = ?1 AND playlist_id = ?3",
        )?;
        for (pos, &member_id) in member_ids.iter().enumerate() {
            stmt.execute(rusqlite::params![member_id, pos as i64, playlist_id])?;
        }
    }
    tx.execute(
        "UPDATE playlists SET updated = ?2 WHERE id = ?1",
        rusqlite::params![playlist_id, now],
    )?;
    tx.commit()
}

pub fn place_members(
    conn: &mut Connection,
    playlist_id: i64,
    members: &[i64],
    before: Option<i64>,
    now: i64,
) -> rusqlite::Result<()> {
    if members.is_empty() {
        return Ok(());
    }
    let tx = crate::store::write_transaction(conn)?;
    let mut touched: Vec<i64> = vec![playlist_id];
    {
        let mut src = tx.prepare("SELECT playlist_id FROM playlist_tracks WHERE id = ?1")?;
        let mut mv = tx.prepare("UPDATE playlist_tracks SET playlist_id = ?2 WHERE id = ?1")?;
        for &member in members {
            if let Ok(from) = src.query_row([member], |row| row.get::<_, i64>(0))
                && from != playlist_id
                && !touched.contains(&from)
            {
                touched.push(from);
            }
            mv.execute(rusqlite::params![member, playlist_id])?;
        }
    }
    let moved: std::collections::HashSet<i64> = members.iter().copied().collect();
    let existing: Vec<i64> = {
        let mut stmt = tx.prepare(
            "SELECT id FROM playlist_tracks WHERE playlist_id = ?1 ORDER BY position, id",
        )?;
        let rows = stmt.query_map([playlist_id], |row| row.get::<_, i64>(0))?;
        rows.filter_map(Result::ok)
            .filter(|id| !moved.contains(id))
            .collect()
    };
    let at = before
        .and_then(|b| existing.iter().position(|&id| id == b))
        .unwrap_or(existing.len());
    let mut order: Vec<i64> = Vec::with_capacity(existing.len() + members.len());
    order.extend_from_slice(&existing[..at]);
    order.extend_from_slice(members);
    order.extend_from_slice(&existing[at..]);
    {
        let mut up = tx.prepare("UPDATE playlist_tracks SET position = ?2 WHERE id = ?1")?;
        for (pos, &id) in order.iter().enumerate() {
            up.execute(rusqlite::params![id, pos as i64])?;
        }
    }
    if favourites_id(&tx)? == Some(playlist_id) {
        dedupe_favourite_members(&tx, playlist_id)?;
    }
    {
        let mut stamp = tx.prepare("UPDATE playlists SET updated = ?2 WHERE id = ?1")?;
        for id in touched {
            stamp.execute(rusqlite::params![id, now])?;
        }
    }
    tx.commit()
}

pub fn remove_members(conn: &mut Connection, member_ids: &[i64], now: i64) -> rusqlite::Result<()> {
    if member_ids.is_empty() {
        return Ok(());
    }
    let tx = crate::store::write_transaction(conn)?;
    let mut touched: Vec<i64> = Vec::new();
    {
        let mut src = tx.prepare("SELECT playlist_id FROM playlist_tracks WHERE id = ?1")?;
        let mut del = tx.prepare("DELETE FROM playlist_tracks WHERE id = ?1")?;
        for &member in member_ids {
            if let Ok(from) = src.query_row([member], |row| row.get::<_, i64>(0))
                && !touched.contains(&from)
            {
                touched.push(from);
            }
            del.execute([member])?;
        }
    }
    {
        let mut stamp = tx.prepare("UPDATE playlists SET updated = ?2 WHERE id = ?1")?;
        for id in touched {
            stamp.execute(rusqlite::params![id, now])?;
        }
    }
    tx.commit()
}

pub fn tracks(conn: &Connection, playlist_id: i64) -> rusqlite::Result<Vec<PlaylistTrack>> {
    let mut stmt = conn.prepare_cached(
        "SELECT m.id, m.track_id,
                COALESCE(t.title, m.title),
                COALESCE(t.artist, m.artist),
                COALESCE(t.album, m.album),
                COALESCE(t.album_artist, ''),
                COALESCE(t.year, 0),
                COALESCE(t.genre, ''),
                COALESCE(t.duration_ms, 0),
                COALESCE(t.codec, ''),
                COALESCE(t.bitrate, 0),
                COALESCE(t.sample_rate, 0),
                COALESCE(t.bit_depth, 0),
                COALESCE(t.rating, 0),
                COALESCE(t.path, m.path),
                COALESCE(t.source, '')
         FROM playlist_tracks m LEFT JOIN tracks t ON t.id = m.track_id
         WHERE m.playlist_id = ?1
         ORDER BY m.position, m.id",
    )?;
    let rows = stmt.query_map([playlist_id], |row| {
        Ok(PlaylistTrack {
            member_id: row.get(0)?,
            track_id: row.get(1)?,
            title: row.get(2)?,
            artist: row.get(3)?,
            album: row.get(4)?,
            album_artist: row.get(5)?,
            year: row.get(6)?,
            genre: row.get(7)?,
            duration_ms: row.get(8)?,
            codec: row.get(9)?,
            bitrate_kbps: row.get(10)?,
            sample_rate_hz: row.get(11)?,
            bit_depth: row.get(12)?,
            rating: row.get(13)?,
            path: row.get(14)?,
            source: row.get(15)?,
        })
    })?;
    rows.collect()
}

pub fn ids(conn: &Connection, playlist_id: i64) -> rusqlite::Result<Vec<i64>> {
    let mut stmt = conn.prepare_cached(
        "SELECT m.track_id FROM playlist_tracks m JOIN tracks t ON t.id = m.track_id
         WHERE m.playlist_id = ?1 ORDER BY m.position, m.id",
    )?;
    let rows = stmt.query_map([playlist_id], |row| row.get(0))?;
    rows.collect()
}

pub struct ExportTrack {
    pub path: String,
    pub title: String,
    pub artist: String,
    pub duration_secs: i64,
}

impl ExportTrack {
    /// The one line a playlist file shows for the track. A break in a tag would start a line the
    /// player reads as another entry.
    pub fn display(&self) -> String {
        let display = if self.artist.is_empty() {
            self.title.clone()
        } else {
            format!("{} - {}", self.artist, self.title)
        };

        rox_package::text::single_line(&display, usize::MAX)
    }
}

pub fn export_rows(conn: &Connection, playlist_id: i64) -> rusqlite::Result<Vec<ExportTrack>> {
    let mut stmt = conn.prepare_cached(
        "SELECT t.path, t.title, t.artist, t.duration_ms
         FROM playlist_tracks m JOIN tracks t ON t.id = m.track_id
         WHERE m.playlist_id = ?1 AND t.source = 'local'
         ORDER BY m.position, m.id",
    )?;
    let rows = stmt.query_map([playlist_id], |row| {
        Ok(ExportTrack {
            path: row.get(0)?,
            title: row.get(1)?,
            artist: row.get(2)?,
            duration_secs: (row.get::<_, i64>(3)? + 500) / 1000,
        })
    })?;
    rows.collect()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::order::Sort;
    use crate::projection::SortKey;
    use crate::{TrackRow, store};

    fn track(path: &str, title: &str, artist: &str, album: &str) -> TrackRow {
        TrackRow {
            remote_url: String::new(),
            remote_live: false,
            title_sort: String::new(),
            artist_sort: String::new(),
            album_artist_sort: String::new(),
            album_sort: String::new(),
            sub: 0,
            cue: None,
            path: path.into(),
            title: title.into(),
            artist: artist.into(),
            album_artist: artist.into(),
            album: album.into(),
            genre: String::new(),
            comment: String::new(),
            composer: String::new(),
            recording_id: String::new(),
            isrc: String::new(),
            month: 0,
            day: 0,
            year: 0,
            disc_no: 0,
            track_no: 0,
            duration_ms: 0,
            codec: String::new(),
            bitrate_kbps: 0,
            sample_rate_hz: 0,
            bit_depth: 0,
            rating: 0,
            replay_gain: Default::default(),
            bpm: None,
            size: 0,
            mtime: 0,
            ..Default::default()
        }
    }

    fn seed() -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(
            &mut conn,
            &[
                track("/m/1.mp3", "One", "A", "First"),
                track("/m/2.mp3", "Two", "A", "First"),
                track("/m/3.mp3", "Three", "B", "Second"),
            ],
        )
        .unwrap();
        conn
    }

    fn has_column(conn: &Connection, table: &str, column: &str) -> bool {
        conn.prepare(&format!(
            "SELECT 1 FROM pragma_table_info('{table}') WHERE name = '{column}'"
        ))
        .unwrap()
        .exists([])
        .unwrap()
    }

    #[test]
    fn the_smart_columns_land_on_a_fresh_db() {
        let fresh = Connection::open_in_memory().unwrap();
        store::init_schema(&fresh).unwrap();
        assert!(has_column(&fresh, "playlists", "kind"));
        assert!(has_column(&fresh, "playlists", "definition"));
    }

    #[test]
    fn a_definition_round_trips_through_the_row() {
        let conn = seed();
        let def = SmartDef {
            query: "rating:>=4 plays:0".into(),
            filter: FilterSet {
                fields: vec![(
                    crate::projection::FilterField::Genre,
                    vec!["Shoegaze".into(), "Dream Pop".into()],
                )],
                ids: None,
            },
            sort: Order::by(SortKey::Rating, true),
            limit: Some(50),
            ..SmartDef::default()
        };
        let id = create_smart(&conn, "Best Of", &def, 100).unwrap();

        assert_eq!(definition(&conn, id).unwrap().as_ref(), Some(&def));
        let row = list(&conn)
            .unwrap()
            .into_iter()
            .find(|p| p.id == id)
            .unwrap();
        assert_eq!(row.kind, PlaylistKind::Smart);
        assert_eq!(row.tracks, 0, "a smart playlist holds no member rows");

        let edited = SmartDef {
            query: "artist:air".into(),
            ..SmartDef::default()
        };
        set_definition(&conn, id, &edited, 110).unwrap();
        assert_eq!(definition(&conn, id).unwrap().as_ref(), Some(&edited));

        let plain = create(&conn, "Plain", 100).unwrap();
        assert_eq!(definition(&conn, plain).unwrap(), None);
        conn.execute(
            "UPDATE playlists SET definition = 'not json' WHERE id = ?1",
            [id],
        )
        .unwrap();
        assert_eq!(definition(&conn, id).unwrap(), None);
    }

    #[test]
    fn a_definition_stores_the_shape_older_builds_read() {
        let full = SmartDef {
            query: "rating:>=4".into(),
            filter: FilterSet {
                fields: vec![(
                    crate::projection::FilterField::Genre,
                    vec!["Shoegaze".into()],
                )],
                ids: None,
            },
            sort: Order::by(SortKey::Rating, true),
            limit: Some(50),
            ..SmartDef::default()
        };

        assert_eq!(
            encode(&SmartDef::default()),
            r#"{"query":"","filter":{"fields":[],"ids":null},"sort":null,"limit":null}"#
        );
        assert_eq!(
            encode(&full),
            r#"{"query":"rating:>=4","filter":{"fields":[["Genre",["Shoegaze"]]],"ids":null},"sort":["Rating",true],"limit":50}"#
        );
    }

    #[test]
    fn a_smart_definition_resolves_to_the_tracks_it_names() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        let mut loved = track("/m/1.mp3", "Loved", "A", "First");
        loved.rating = 100;
        let mut liked = track("/m/2.mp3", "Liked", "B", "Second");
        liked.rating = 80;
        let mut played = track("/m/3.mp3", "Played", "C", "Third");
        played.rating = 100;
        let plain = track("/m/4.mp3", "Plain", "D", "Fourth");
        store::insert_batch(&mut conn, &[loved, liked, played, plain]).unwrap();
        crate::listens::append(
            &conn,
            &crate::listens::Listen {
                track_id: 3,
                played_at: 1_700_000_000,
                title: "Played".into(),
                artist: "C".into(),
                album: "Third".into(),
                genre: String::new(),
                path: "/m/3.mp3".into(),
            },
        )
        .unwrap();
        let projection = Projection::load_serial(&conn, false).unwrap();
        let order = Arc::new(projection.sort_canonical());

        let def = SmartDef {
            query: "rating:>=4 plays:0".into(),
            ..SmartDef::default()
        };
        assert_eq!(
            def.ids(&projection, order.clone()),
            [1, 2],
            "the four-star-and-up tracks nobody has played"
        );

        let capped = SmartDef {
            query: "rating:>=4".into(),
            sort: Order::by(SortKey::Title, true),
            limit: Some(2),
            ..SmartDef::default()
        };
        assert_eq!(capped.ids(&projection, order.clone()), [3, 1]);

        let everything = SmartDef {
            limit: Some(1),
            ..SmartDef::default()
        };
        assert_eq!(everything.ids(&projection, order).len(), 1);
    }

    #[test]
    fn a_definition_knows_when_a_play_can_change_it() {
        let asking = |query: &str| SmartDef {
            query: query.into(),
            ..SmartDef::default()
        };
        assert!(asking("lastplayed:>30d").reads_listens());
        assert!(asking("air -plays:0").reads_listens());
        assert!(!asking("rating:>=4 plays").reads_listens());
        assert!(!SmartDef::default().reads_listens());

        assert!(sorted_by(&[(SortKey::Title, false), (SortKey::Plays, true)]).reads_listens());
        assert!(!sorted_by(&[(SortKey::Rating, true)]).reads_listens());
    }

    fn sorted_by(sorts: &[(SortKey, bool)]) -> SmartDef {
        SmartDef {
            sort: sorts
                .iter()
                .map(|&(key, descending)| Sort { key, descending })
                .collect(),
            ..SmartDef::default()
        }
    }

    #[test]
    fn an_order_of_several_sorts_is_stored_as_a_list_and_one_sort_as_the_pair() {
        let one = sorted_by(&[(SortKey::Year, true)]);
        let two = sorted_by(&[(SortKey::Rating, true), (SortKey::Title, false)]);

        assert_eq!(
            encode(&one),
            r#"{"query":"","filter":{"fields":[],"ids":null},"sort":["Year",true],"limit":null}"#
        );
        assert_eq!(
            encode(&two),
            r#"{"query":"","filter":{"fields":[],"ids":null},"sort":[{"key":"Rating","descending":true},{"key":"Title"}],"limit":null}"#
        );

        for def in [SmartDef::default(), one, two] {
            assert_eq!(Stored::of(encode(&def)), Stored::Readable(def));
        }
    }

    /// The pair is all a build with one sort to a definition reads. Its read of a list has
    /// to fail, which is what locks the playlist there.
    #[test]
    fn a_list_of_sorts_does_not_read_as_the_pair() {
        #[derive(Deserialize)]
        struct OneSort {
            #[allow(dead_code)]
            sort: Option<(SortKey, bool)>,
        }

        let pair = encode(&sorted_by(&[(SortKey::Year, true)]));
        let two = encode(&sorted_by(&[
            (SortKey::Rating, true),
            (SortKey::Year, false),
        ]));
        let three = encode(&sorted_by(&[
            (SortKey::Rating, true),
            (SortKey::Year, false),
            (SortKey::Title, false),
        ]));

        assert!(serde_json::from_str::<OneSort>(&pair).is_ok());
        assert!(serde_json::from_str::<OneSort>(&two).is_err());
        assert!(serde_json::from_str::<OneSort>(&three).is_err());
    }

    #[test]
    fn a_list_naming_a_key_this_build_lacks_is_from_a_newer_rox() {
        let newer = r#"{"query":"","sort":[{"key":"Rating","descending":true},{"key":"Mood"}]}"#;

        assert_eq!(Stored::of(newer.into()), Stored::Newer(newer.into()));
    }

    #[test]
    fn the_matched_tracks_run_in_every_sort_of_the_order() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        let mut first = track("/m/1.mp3", "Beta", "A", "First");
        first.rating = 80;
        let mut second = track("/m/2.mp3", "Alpha", "B", "Second");
        second.rating = 80;
        let mut third = track("/m/3.mp3", "Gamma", "C", "Third");
        third.rating = 100;
        store::insert_batch(&mut conn, &[first, second, third]).unwrap();
        let projection = Projection::load_serial(&conn, false).unwrap();
        let order = Arc::new(projection.sort_canonical());

        let by_rating = sorted_by(&[(SortKey::Rating, true)]);
        let then_title = sorted_by(&[(SortKey::Rating, true), (SortKey::Title, false)]);

        assert_eq!(
            by_rating.ids(&projection, order.clone()),
            [3, 1, 2],
            "equal ratings stay in the library's order"
        );
        assert_eq!(then_title.ids(&projection, order), [3, 2, 1]);
    }

    fn composed_library() -> (Projection, Arc<Vec<u32>>) {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        let mut bach = track("/m/1.mp3", "Air", "Orchestra", "Suites");
        bach.composer = "Johann Sebastian Bach".into();
        let mut pair = track("/m/2.mp3", "Lied", "Bach Choir", "Songs");
        pair.composer = "Clara Schumann; Robert Schumann".into();
        let plain = track("/m/3.mp3", "Bach Remixed", "D", "Fourth");
        store::insert_batch(&mut conn, &[bach, pair, plain]).unwrap();
        let projection = Projection::load_serial(&conn, true).unwrap();
        let order = Arc::new(projection.sort_canonical());
        (projection, order)
    }

    #[test]
    fn a_definition_from_before_composer_matches_what_it_did() {
        let (projection, order) = composed_library();
        let saved = r#"{"query":"bach","filter":{"fields":[["Artist",["Bach Choir","D"]]],"ids":null},"sort":["Title",false],"limit":null}"#;
        let def: SmartDef = serde_json::from_str(saved).unwrap();

        assert_eq!(def.ids(&projection, order), [3, 2]);
    }

    #[test]
    fn a_composer_definition_resolves_and_round_trips() {
        let conn = seed();
        let (projection, order) = composed_library();
        let mut filter = FilterSet::default();
        filter.toggle(crate::projection::FilterField::Composer, "Robert Schumann");
        let picked = SmartDef {
            filter,
            ..SmartDef::default()
        };
        let pinned = SmartDef {
            query: "composer:bach".into(),
            ..SmartDef::default()
        };

        assert_eq!(picked.ids(&projection, order.clone()), [2]);
        assert_eq!(pinned.ids(&projection, order), [1]);
        for def in [picked, pinned] {
            let id = create_smart(&conn, "Composed", &def, 100).unwrap();
            assert_eq!(definition(&conn, id).unwrap(), Some(def));
        }
    }

    /// What this build does with a definition a newer rox wrote: it reads as no definition,
    /// and the playlists panel lists it locked. The smart editor opens it locked and saves only
    /// the name, so the stored definition survives.
    #[test]
    fn a_definition_naming_a_field_this_build_lacks_reads_as_none_and_stays_stored() {
        let conn = seed();
        let id = create_smart(&conn, "Newer", &SmartDef::default(), 100).unwrap();
        for newer in [
            r#"{"query":"","filter":{"fields":[["Mood",["Calm"]]],"ids":null}}"#,
            r#"{"query":"","sort":["Mood",true]}"#,
        ] {
            conn.execute(
                "UPDATE playlists SET definition = ?2 WHERE id = ?1",
                rusqlite::params![id, newer],
            )
            .unwrap();

            assert_eq!(definition(&conn, id).unwrap(), None);
            assert_eq!(stored(&conn, id).unwrap(), Stored::Newer(newer.into()));
            let raw: String = conn
                .query_row(
                    "SELECT definition FROM playlists WHERE id = ?1",
                    [id],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(raw, newer);
        }
    }

    #[test]
    fn a_definition_that_isnt_a_json_object_reads_as_damaged() {
        let conn = seed();
        let id = create_smart(&conn, "Damaged", &SmartDef::default(), 100).unwrap();
        for damaged in [
            r#"{"query":"air","filt"#,
            "",
            "not json",
            "[1,2]",
            "null",
            "\"air\"",
        ] {
            conn.execute(
                "UPDATE playlists SET definition = ?2 WHERE id = ?1",
                rusqlite::params![id, damaged],
            )
            .unwrap();

            let read = stored(&conn, id).unwrap();
            assert_eq!(read, Stored::Damaged(damaged.into()), "{damaged:?}");
            assert_eq!(read.locked(), Some(damaged));
        }
    }

    #[test]
    fn stored_tells_an_absent_definition_from_an_unreadable_one() {
        let conn = seed();
        let plain = create(&conn, "Plain", 100).unwrap();
        let smart = create_smart(&conn, "Smart", &SmartDef::default(), 100).unwrap();

        assert_eq!(stored(&conn, plain).unwrap(), Stored::Absent);
        assert_eq!(
            stored(&conn, smart).unwrap(),
            Stored::Readable(SmartDef::default())
        );
    }

    #[test]
    fn a_rename_leaves_an_unreadable_definition_byte_for_byte() {
        let conn = seed();
        let id = create_smart(&conn, "Newer", &SmartDef::default(), 100).unwrap();
        let newer = r#"{"query":"","filter":{"fields":[["Mood",["Calm"]]],"ids":null}}"#;
        conn.execute(
            "UPDATE playlists SET definition = ?2 WHERE id = ?1",
            rusqlite::params![id, newer],
        )
        .unwrap();

        rename(&conn, id, "Renamed", 110).unwrap();

        assert_eq!(stored(&conn, id).unwrap(), Stored::Newer(newer.into()));
    }

    #[test]
    fn a_rename_leaves_a_damaged_definition_byte_for_byte() {
        let conn = seed();
        let id = create_smart(&conn, "Damaged", &SmartDef::default(), 100).unwrap();
        let damaged = r#"{"query":"air","filt"#;
        conn.execute(
            "UPDATE playlists SET definition = ?2 WHERE id = ?1",
            rusqlite::params![id, damaged],
        )
        .unwrap();

        rename(&conn, id, "Renamed", 110).unwrap();

        assert_eq!(stored(&conn, id).unwrap(), Stored::Damaged(damaged.into()));
        let renamed = list(&conn)
            .unwrap()
            .into_iter()
            .find(|p| p.id == id)
            .unwrap();
        assert_eq!(renamed.name, "Renamed");
    }

    #[test]
    fn an_unknown_top_level_key_survives_an_edit() {
        let conn = seed();
        let id = create_smart(&conn, "Newer", &SmartDef::default(), 100).unwrap();
        conn.execute(
            "UPDATE playlists SET definition = ?2 WHERE id = ?1",
            rusqlite::params![id, r#"{"query":"air","mood":{"calm":true}}"#],
        )
        .unwrap();

        let mut def = definition(&conn, id)
            .unwrap()
            .expect("an extra key still reads");
        assert_eq!(def.query, "air");
        assert_eq!(def.extra["mood"], serde_json::json!({"calm": true}));

        def.query = "artist:air".into();
        set_definition(&conn, id, &def, 110).unwrap();

        let saved = definition(&conn, id).unwrap().unwrap();
        assert_eq!(saved.query, "artist:air");
        assert_eq!(saved.extra["mood"], serde_json::json!({"calm": true}));
    }

    #[test]
    fn a_never_played_list_drops_a_track_once_it_plays() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(
            &mut conn,
            &[
                track("/m/1.mp3", "One", "A", "First"),
                track("/m/2.mp3", "Two", "A", "First"),
            ],
        )
        .unwrap();
        let def = SmartDef {
            query: "plays:0".into(),
            ..SmartDef::default()
        };
        let id = create_smart(&conn, "Never Played", &def, 100).unwrap();

        let materialize = |conn: &Connection| -> Vec<i64> {
            let def = definition(conn, id).unwrap().unwrap();
            let projection = Projection::load_serial(conn, false).unwrap();
            let order = Arc::new(projection.sort_canonical());
            def.ids(&projection, order)
        };
        assert_eq!(materialize(&conn), [1, 2]);

        crate::listens::append(
            &conn,
            &crate::listens::Listen {
                track_id: 1,
                played_at: 1_700_000_000,
                title: "One".into(),
                artist: "A".into(),
                album: "First".into(),
                genre: String::new(),
                path: "/m/1.mp3".into(),
            },
        )
        .unwrap();
        assert_eq!(
            materialize(&conn),
            [2],
            "the played track leaves the list on the next pass"
        );
        assert_eq!(
            list(&conn).unwrap()[0].tracks,
            0,
            "and no member row was written either way"
        );
    }

    #[test]
    fn duplicates_are_kept_and_addressed_by_member() {
        let mut conn = seed();
        let pl = create(&conn, "Favourites", 100).unwrap();

        add(&mut conn, pl, &[1, 2, 1], 100).unwrap();
        let members = tracks(&conn, pl).unwrap();
        assert_eq!(
            members.iter().map(|m| m.title.as_str()).collect::<Vec<_>>(),
            ["One", "Two", "One"],
            "the same track lands twice"
        );

        remove_member(&conn, members[0].member_id, 110).unwrap();
        assert_eq!(
            tracks(&conn, pl)
                .unwrap()
                .iter()
                .map(|m| m.title.as_str())
                .collect::<Vec<_>>(),
            ["Two", "One"],
            "the other copy stays"
        );
        assert_eq!(ids(&conn, pl).unwrap(), [2, 1]);
    }

    #[test]
    fn add_returns_the_member_ids_it_made() {
        let mut conn = seed();
        let pl = create(&conn, "A", 100).unwrap();

        let first = add(&mut conn, pl, &[1, 2], 100).unwrap();
        let members: Vec<i64> = tracks(&conn, pl)
            .unwrap()
            .iter()
            .map(|m| m.member_id)
            .collect();
        assert_eq!(first, members, "the new rows, in insertion order");

        let second = add(&mut conn, pl, &[3], 110).unwrap();
        let after = tracks(&conn, pl).unwrap();
        assert_eq!(second, [after[2].member_id]);

        assert!(add(&mut conn, pl, &[404], 120).unwrap().is_empty());
    }

    #[test]
    fn reorder_and_move_between_playlists() {
        let mut conn = seed();
        let a = create(&conn, "A", 100).unwrap();
        let b = create(&conn, "B", 100).unwrap();
        add(&mut conn, a, &[1, 2, 3], 100).unwrap();

        let members = tracks(&conn, a).unwrap();
        let order: Vec<i64> = vec![
            members[2].member_id,
            members[0].member_id,
            members[1].member_id,
        ];
        reorder(&mut conn, a, &order, 110).unwrap();
        assert_eq!(ids(&conn, a).unwrap(), [3, 1, 2]);

        let first = tracks(&conn, a).unwrap()[0].member_id;
        move_member(&mut conn, first, b, 120).unwrap();
        assert_eq!(ids(&conn, a).unwrap(), [1, 2]);
        assert_eq!(ids(&conn, b).unwrap(), [3]);
    }

    #[test]
    fn favourites_playlist_is_made_once_and_toggles_cleanly() {
        let mut conn = seed();
        let fav = ensure_favourites(&conn, 100).unwrap();
        assert_eq!(ensure_favourites(&conn, 100).unwrap(), fav);
        assert_eq!(
            list(&conn).unwrap().len(),
            1,
            "just the one favourites playlist"
        );
        assert!(list(&conn).unwrap()[0].favourite, "and it carries the flag");

        assert!(!is_favourite(&conn, 1).unwrap());
        set_favourite(&mut conn, 1, true, 110).unwrap();
        set_favourite(&mut conn, 1, true, 111).unwrap();
        assert!(is_favourite(&conn, 1).unwrap());
        assert_eq!(favourite_track_ids(&conn).unwrap(), [1]);

        set_favourite(&mut conn, 1, false, 120).unwrap();
        assert!(!is_favourite(&conn, 1).unwrap());
        assert!(favourite_track_ids(&conn).unwrap().is_empty());
    }

    #[test]
    fn favourites_hold_a_track_once_however_it_arrives() {
        let mut conn = seed();
        let fav = ensure_favourites(&conn, 100).unwrap();

        set_favourite(&mut conn, 1, true, 110).unwrap();
        add(&mut conn, fav, &[1, 2], 111).unwrap();
        assert_eq!(
            ids(&conn, fav).unwrap(),
            [1, 2],
            "the add lands the new track and leaves the old one alone"
        );

        let other = create(&conn, "Other", 100).unwrap();
        add(&mut conn, other, &[1], 112).unwrap();
        let dragged = tracks(&conn, other).unwrap()[0].member_id;
        place_members(&mut conn, fav, &[dragged], None, 113).unwrap();
        assert_eq!(
            ids(&conn, fav).unwrap(),
            [1, 2],
            "still favourited once, and the drag emptied its source"
        );
        assert!(tracks(&conn, other).unwrap().is_empty());

        set_favourite(&mut conn, 1, false, 120).unwrap();
        assert!(!is_favourite(&conn, 1).unwrap());
    }

    #[test]
    fn add_to_favourites_reports_only_the_rows_that_survived() {
        let mut conn = seed();
        let fav = ensure_favourites(&conn, 100).unwrap();
        set_favourite(&mut conn, 1, true, 110).unwrap();
        let kept = tracks(&conn, fav).unwrap()[0].member_id;

        let landed = add(&mut conn, fav, &[1, 2], 111).unwrap();
        let members = tracks(&conn, fav).unwrap();
        assert_eq!(members.len(), 2, "track 1 is in there once");
        assert_eq!(
            members[0].member_id, kept,
            "and it is the row the heart already had"
        );
        assert_eq!(
            landed,
            [members[1].member_id],
            "only the row for the new track comes back"
        );
    }

    #[test]
    fn startup_clears_duplicates_an_older_build_left_behind() {
        let mut conn = seed();
        let fav = ensure_favourites(&conn, 100).unwrap();
        add(&mut conn, fav, &[1, 2], 100).unwrap();
        conn.execute(
            "INSERT INTO playlist_tracks
                (playlist_id, track_id, position, title, artist, album, path, source)
             VALUES (?1, 1, 9, 'One', 'A', 'First', '/m/1.mp3', 'local')",
            [fav],
        )
        .unwrap();
        assert_eq!(ids(&conn, fav).unwrap(), [1, 2, 1]);

        assert_eq!(dedupe_favourites(&conn, 130).unwrap(), 1, "one row dropped");
        assert_eq!(ids(&conn, fav).unwrap(), [1, 2]);
        assert_eq!(
            dedupe_favourites(&conn, 131).unwrap(),
            0,
            "and the sweep is a no-op on a list that's already clean"
        );
    }

    #[test]
    fn favourites_pins_to_the_top_of_the_list() {
        let conn = seed();
        create(&conn, "Later", 200).unwrap();
        ensure_favourites(&conn, 100).unwrap();
        let names: Vec<String> = list(&conn).unwrap().into_iter().map(|p| p.name).collect();
        assert_eq!(
            names,
            ["Favourites", "Later"],
            "favourites leads even though it is older"
        );
    }

    #[test]
    fn place_members_reorders_a_block_before_a_target() {
        let mut conn = seed();
        let pl = create(&conn, "A", 100).unwrap();
        add(&mut conn, pl, &[1, 2, 3], 100).unwrap();
        let m = tracks(&conn, pl).unwrap();
        place_members(
            &mut conn,
            pl,
            &[m[0].member_id, m[2].member_id],
            Some(m[1].member_id),
            110,
        )
        .unwrap();
        assert_eq!(
            ids(&conn, pl).unwrap(),
            [1, 3, 2],
            "the block lands before the target, in order"
        );
    }

    #[test]
    fn place_members_appends_when_no_target() {
        let mut conn = seed();
        let pl = create(&conn, "A", 100).unwrap();
        add(&mut conn, pl, &[1, 2, 3], 100).unwrap();
        let m = tracks(&conn, pl).unwrap();
        place_members(&mut conn, pl, &[m[0].member_id], None, 110).unwrap();
        assert_eq!(
            ids(&conn, pl).unwrap(),
            [2, 3, 1],
            "no target sends the block to the end"
        );
    }

    #[test]
    fn place_members_moves_across_playlists_at_a_spot() {
        let mut conn = seed();
        let a = create(&conn, "A", 100).unwrap();
        let b = create(&conn, "B", 100).unwrap();
        add(&mut conn, a, &[1, 2], 100).unwrap();
        add(&mut conn, b, &[3], 100).unwrap();
        let from_a = tracks(&conn, a).unwrap()[0].member_id;
        let target_b = tracks(&conn, b).unwrap()[0].member_id;
        place_members(&mut conn, b, &[from_a], Some(target_b), 110).unwrap();
        assert_eq!(ids(&conn, a).unwrap(), [2], "it leaves A");
        assert_eq!(
            ids(&conn, b).unwrap(),
            [1, 3],
            "and lands before the target in B"
        );
    }

    #[test]
    fn remove_members_drops_several_across_playlists() {
        let mut conn = seed();
        let a = create(&conn, "A", 100).unwrap();
        let b = create(&conn, "B", 100).unwrap();
        add(&mut conn, a, &[1, 2], 100).unwrap();
        add(&mut conn, b, &[3], 100).unwrap();
        let drop_a = tracks(&conn, a).unwrap()[0].member_id;
        let drop_b = tracks(&conn, b).unwrap()[0].member_id;
        remove_members(&mut conn, &[drop_a, drop_b], 110).unwrap();
        assert_eq!(ids(&conn, a).unwrap(), [2]);
        assert!(ids(&conn, b).unwrap().is_empty());
    }

    #[test]
    fn export_rows_are_ordered_and_playable_only() {
        let mut conn = seed();
        let pl = create(&conn, "Export", 100).unwrap();
        add(&mut conn, pl, &[3, 1], 100).unwrap();
        conn.execute("DELETE FROM tracks WHERE id = 1", []).unwrap();

        let rows = export_rows(&conn, pl).unwrap();
        assert_eq!(
            rows.iter().map(|r| r.path.as_str()).collect::<Vec<_>>(),
            ["/m/3.mp3"],
            "order follows the playlist, the deleted track drops with no file behind it"
        );
        assert_eq!(rows[0].title, "Three");
    }

    fn member_path(conn: &Connection, member_id: i64) -> String {
        conn.query_row(
            "SELECT path FROM playlist_tracks WHERE id = ?1",
            [member_id],
            |row| row.get(0),
        )
        .unwrap()
    }

    #[test]
    fn reattach_relinks_by_path_after_a_prune() {
        let mut conn = seed();
        let pl = create(&conn, "Mix", 100).unwrap();
        add(&mut conn, pl, &[1], 100).unwrap();

        conn.execute("DELETE FROM tracks WHERE id = 1", []).unwrap();
        assert!(ids(&conn, pl).unwrap().is_empty(), "the member dangles");
        store::insert_batch(&mut conn, &[track("/m/1.mp3", "One", "A", "First")]).unwrap();
        let new_id = store::id_for_path(&conn, crate::cue::LOCAL, "/m/1.mp3")
            .unwrap()
            .unwrap();
        assert_ne!(new_id, 1, "the returned file lands under a fresh id");

        assert_eq!(reattach(&conn).unwrap(), Some(1));
        assert_eq!(ids(&conn, pl).unwrap(), [new_id], "the member plays again");
    }

    #[test]
    fn reattach_falls_back_to_the_tag_snapshot() {
        let mut conn = seed();
        let pl = create(&conn, "Mix", 100).unwrap();
        add(&mut conn, pl, &[1], 100).unwrap();

        conn.execute("DELETE FROM tracks WHERE id = 1", []).unwrap();
        store::insert_batch(&mut conn, &[track("/new/1.mp3", "One", "A", "First")]).unwrap();
        let new_id = store::id_for_path(&conn, crate::cue::LOCAL, "/new/1.mp3")
            .unwrap()
            .unwrap();

        assert_eq!(reattach(&conn).unwrap(), Some(1));
        let members = tracks(&conn, pl).unwrap();
        assert_eq!(members[0].track_id, new_id);
        assert_eq!(
            member_path(&conn, members[0].member_id),
            "/new/1.mp3",
            "the tag match rewrites the path snapshot for next time"
        );
    }

    #[test]
    fn reattach_never_guesses_between_ambiguous_tags() {
        let mut conn = seed();
        let pl = create(&conn, "Mix", 100).unwrap();
        add(&mut conn, pl, &[1], 100).unwrap();
        conn.execute("DELETE FROM tracks WHERE id = 1", []).unwrap();
        store::insert_batch(
            &mut conn,
            &[
                track("/x/1.mp3", "One", "A", "First"),
                track("/y/1.mp3", "One", "A", "First"),
            ],
        )
        .unwrap();

        assert_eq!(reattach(&conn).unwrap(), Some(0));
        assert!(
            ids(&conn, pl).unwrap().is_empty(),
            "the member stays a snapshot"
        );
        assert_eq!(tracks(&conn, pl).unwrap()[0].title, "One", "still readable");
    }

    #[test]
    fn reattach_gates_on_a_library_with_nothing_dangling() {
        let mut conn = seed();
        let pl = create(&conn, "Mix", 100).unwrap();
        add(&mut conn, pl, &[1, 2], 100).unwrap();
        assert_eq!(reattach(&conn).unwrap(), None, "nothing to match");
        assert_eq!(reattach(&conn).unwrap(), None);

        conn.execute("DELETE FROM tracks WHERE id = 1", []).unwrap();
        store::insert_batch(&mut conn, &[track("/m/1.mp3", "One", "A", "First")]).unwrap();
        let new_id = store::id_for_path(&conn, crate::cue::LOCAL, "/m/1.mp3")
            .unwrap()
            .unwrap();
        assert_eq!(reattach(&conn).unwrap(), Some(1));
        assert_eq!(ids(&conn, pl).unwrap(), [new_id, 2]);
        assert_eq!(reattach(&conn).unwrap(), None, "and it closes again");
    }

    #[test]
    fn reattach_keeps_the_path_snapshot_current_across_renames() {
        let mut conn = seed();
        let pl = create(&conn, "Mix", 100).unwrap();
        add(&mut conn, pl, &[1], 100).unwrap();

        store::rename_within(&mut conn, Path::new("/m/1.mp3"), Path::new("/m/one.mp3")).unwrap();
        assert_eq!(
            reattach(&conn).unwrap(),
            None,
            "nothing dangles on a rename, so the matchers never run"
        );
        let member = tracks(&conn, pl).unwrap()[0].member_id;
        assert_eq!(member_path(&conn, member), "/m/one.mp3");

        conn.execute("DELETE FROM tracks WHERE id = 1", []).unwrap();
        store::insert_batch(&mut conn, &[track("/m/one.mp3", "One", "A", "First")]).unwrap();
        let new_id = store::id_for_path(&conn, crate::cue::LOCAL, "/m/one.mp3")
            .unwrap()
            .unwrap();
        assert_eq!(reattach(&conn).unwrap(), Some(1));
        assert_eq!(
            ids(&conn, pl).unwrap(),
            [new_id],
            "the refreshed path relinks"
        );
    }

    #[test]
    fn snapshot_outlives_a_deleted_track() {
        let mut conn = seed();
        let pl = create(&conn, "Mix", 100).unwrap();
        add(&mut conn, pl, &[1], 100).unwrap();
        conn.execute("DELETE FROM tracks WHERE id = 1", []).unwrap();

        let rows = tracks(&conn, pl).unwrap();
        assert_eq!(rows[0].title, "One", "the snapshot keeps the row readable");
        assert_eq!(
            rows[0].path, "/m/1.mp3",
            "and the snapshot path keeps the cover column resolvable"
        );
        assert!(
            ids(&conn, pl).unwrap().is_empty(),
            "but a deleted track has no file to play"
        );
    }

    fn streamed(key: &str) -> crate::members::PluginTrack {
        crate::members::PluginTrack {
            key: key.into(),
            title: "Streamed".into(),
            artist: "C".into(),
            album_artist: "C".into(),
            album: "Third".into(),
            ..Default::default()
        }
    }

    #[test]
    fn a_plugin_member_outlives_its_row_and_relinks_when_it_returns() {
        let mut conn = seed();
        let demo = "plugin:demo";

        crate::members::set_collection(&mut conn, demo, "liked", &[streamed("k1")]).unwrap();
        let id = store::id_for_path(&conn, demo, "k1").unwrap().unwrap();
        let pl = create(&conn, "Mix", 100).unwrap();
        add(&mut conn, pl, &[id], 100).unwrap();

        crate::members::pick(&mut conn, demo, &[streamed("k2")]).unwrap();

        assert_eq!(
            crate::members::drop_collection(&mut conn, demo, "liked").unwrap(),
            1
        );
        assert!(ids(&conn, pl).unwrap().is_empty(), "the member dangles");
        assert_eq!(
            tracks(&conn, pl).unwrap()[0].title,
            "Streamed",
            "the tag snapshot keeps the entry"
        );

        crate::members::pick(&mut conn, demo, &[streamed("k1")]).unwrap();
        let back = store::id_for_path(&conn, demo, "k1").unwrap().unwrap();
        assert_ne!(back, id, "the row came back under a fresh id");
        assert_eq!(ids(&conn, pl).unwrap(), [back], "and the pick relinked it");
    }

    #[test]
    fn a_plugin_member_never_attaches_to_a_local_file_at_its_key() {
        let mut conn = seed();
        let demo = "plugin:demo";

        crate::members::set_collection(&mut conn, demo, "liked", &[streamed("/m/1.mp3")]).unwrap();
        let id = store::id_for_path(&conn, demo, "/m/1.mp3")
            .unwrap()
            .unwrap();
        let pl = create(&conn, "Mix", 100).unwrap();
        add(&mut conn, pl, &[id], 100).unwrap();

        crate::members::drop_collection(&mut conn, demo, "liked").unwrap();

        assert_eq!(reattach(&conn).unwrap(), Some(0));
        assert!(
            ids(&conn, pl).unwrap().is_empty(),
            "the local file at the same path is a different track"
        );
    }

    #[test]
    fn playlist_writes_wait_for_a_held_lock() {
        use crate::store::{lands_after_the_holder, test_track};

        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("library.db");
        let mut conn = crate::store::open(&path).unwrap();
        crate::store::init_schema(&conn).unwrap();
        let tracks: Vec<i64> = (0..4)
            .map(|i| test_track(&conn, &format!("/m/{i}.flac")))
            .collect();
        let list = create(&conn, "a", 1).unwrap();
        let other = create(&conn, "b", 1).unwrap();

        let added = lands_after_the_holder(&path, || add(&mut conn, list, &tracks, 2));
        assert_eq!(ids(&conn, list).unwrap(), tracks);

        lands_after_the_holder(&path, || set_favourite(&mut conn, tracks[0], true, 3));
        assert!(is_favourite(&conn, tracks[0]).unwrap());

        lands_after_the_holder(&path, || move_member(&mut conn, added[0], other, 4));
        lands_after_the_holder(&path, || {
            place_members(&mut conn, list, &added[1..2], Some(added[3]), 5)
        });
        lands_after_the_holder(&path, || remove_members(&mut conn, &added[2..3], 6));
        assert_eq!(ids(&conn, other).unwrap(), vec![tracks[0]]);
        assert_eq!(ids(&conn, list).unwrap().len(), 2);
    }

    #[test]
    fn a_heart_that_fails_part_way_through_a_link_group_changes_none_of_it() {
        let mut conn = seed();
        let group = [1, 2, 3];
        crate::links::link(&mut conn, &group).unwrap();
        let hearted = |conn: &Connection| -> Vec<bool> {
            group
                .iter()
                .map(|&id| is_favourite(conn, id).unwrap())
                .collect()
        };

        conn.execute_batch(
            "CREATE TEMP TRIGGER refuse BEFORE INSERT ON playlist_tracks WHEN NEW.track_id = 2
             BEGIN SELECT RAISE(ABORT, 'forced'); END;",
        )
        .unwrap();
        assert!(set_favourites(&mut conn, &[1], true, 10).is_err());
        assert_eq!(hearted(&conn), [false, false, false]);

        conn.execute_batch("DROP TRIGGER refuse").unwrap();
        set_favourites(&mut conn, &[1], true, 11).unwrap();
        assert_eq!(hearted(&conn), [true, true, true]);

        conn.execute_batch(
            "CREATE TEMP TRIGGER refuse BEFORE DELETE ON playlist_tracks WHEN OLD.track_id = 2
             BEGIN SELECT RAISE(ABORT, 'forced'); END;",
        )
        .unwrap();
        assert!(set_favourites(&mut conn, &[3], false, 12).is_err());
        assert_eq!(hearted(&conn), [true, true, true]);
    }
}
