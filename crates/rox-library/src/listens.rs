use std::collections::{HashMap, HashSet};

use rusqlite::Connection;

use crate::order::Order;
use crate::projection::Projection;

/// No foreign key: deleting a track keeps its history.
pub fn init_schema(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS listens (
            id        INTEGER PRIMARY KEY,
            track_id  INTEGER NOT NULL,
            played_at INTEGER NOT NULL,
            title     TEXT NOT NULL,
            artist    TEXT NOT NULL,
            album     TEXT NOT NULL,
            genre     TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS listens_track ON listens (track_id);
        CREATE INDEX IF NOT EXISTS listens_played ON listens (played_at);",
    )
}

pub const ORIGIN_LOCAL: &str = "";

pub const ORIGIN_SCROBBLE: &str = "lastfm";

pub const ORIGIN_ESTIMATE: &str = "estimate";

const KEY: &str = "CASE WHEN t.sub = 0 THEN t.path ELSE t.path || '#' || t.sub END";

/// Whether a track's artist is the one a snapshot was taken under. A snapshot older than the
/// track's further artists holds the first alone.
pub(crate) fn artist_matches(track: &str, held: &str) -> String {
    format!(
        "({track} = {held}
          OR ({held} <> '' AND substr({track}, 1, length({held}) + 2) = {held} || '; '))"
    )
}

fn dangling(table: &str) -> String {
    format!("NOT EXISTS (SELECT 1 FROM tracks x WHERE x.id = {table}.track_id)")
}

/// Relinks listens, and the time listened beside them, onto the tracks they were taken on.
/// Returns what the listens relinked, None when none dangled.
pub fn reattach(conn: &Connection) -> rusqlite::Result<Option<usize>> {
    let relinked = relink(conn, "listens")?;
    crate::listen_time::reattach(conn)?;

    Ok(relinked)
}

/// For any table holding a listen's `track_id`, `source`, `path` and tag snapshot.
pub(crate) fn relink(conn: &Connection, table: &str) -> rusqlite::Result<Option<usize>> {
    use crate::store::update_if_any;

    let joined = format!("{table}, tracks t");
    let dangling = dangling(table);

    update_if_any(
        conn,
        &joined,
        &format!("UPDATE {table} SET source = t.source, path = {KEY} FROM tracks t"),
        &format!(
            "t.id = {table}.track_id
               AND ({table}.source <> t.source OR {table}.path <> {KEY})"
        ),
    )?;

    if !has_dangling(conn, table)? {
        return Ok(None);
    }
    let relink = format!("UPDATE {table} SET track_id = t.id FROM tracks t");

    // A plugin key can read like a path on disk, so a listen only relinks within its own source.
    // The key is an expression on tracks, so matching on it alone scans every local track for
    // each dangling listen: 9 s for 2,000 of them against 50,000 tracks. Each half adds an
    // equality the (source, path, sub) index can take, a bare path or the path before "#sub",
    // and between them they cover every match.
    let by_key = format!(
        "{table}.path <> '' AND {table}.source = 'local'
           AND t.source = 'local' AND {KEY} = {table}.path AND {dangling}"
    );
    let stem = format!("rtrim({table}.path, '0123456789')");
    let by_path = update_if_any(
        conn,
        &joined,
        &relink,
        &format!("{by_key} AND t.path = {table}.path"),
    )? + update_if_any(
        conn,
        &joined,
        &relink,
        &format!("{by_key} AND t.path = substr({stem}, 1, length({stem}) - 1)"),
    )?;
    let by_source = update_if_any(
        conn,
        &joined,
        &relink,
        &format!(
            "{table}.path <> '' AND {table}.source <> 'local'
               AND t.source = {table}.source AND t.path = {table}.path AND {dangling}"
        ),
    )?;

    let held = format!("{table}.artist");
    let (by_t, by_c) = (
        artist_matches("t.artist", &held),
        artist_matches("c.artist", &held),
    );
    let by_tags = update_if_any(
        conn,
        table,
        &format!(
            "UPDATE {table} SET (track_id, path, source) = (
             SELECT t.id, t.path, t.source FROM tracks t WHERE t.source = 'local'
               AND t.title = {table}.title AND {by_t}
               AND t.album = {table}.album)"
        ),
        &format!(
            "{dangling}
               AND NOT ({table}.title = '' AND {table}.artist = '' AND {table}.album = '')
               AND (SELECT COUNT(*) FROM tracks c WHERE c.source = 'local'
                    AND c.title = {table}.title AND {by_c}
                    AND c.album = {table}.album) = 1"
        ),
    )?;
    Ok(Some(by_path + by_source + by_tags))
}

fn has_dangling(conn: &Connection, table: &str) -> rusqlite::Result<bool> {
    conn.query_row(
        &format!(
            "SELECT EXISTS (SELECT 1 FROM {table} WHERE {})",
            dangling(table)
        ),
        [],
        |row| row.get::<_, i64>(0),
    )
    .map(|found| found == 1)
}

pub struct Listen {
    pub track_id: i64,
    pub played_at: i64,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub path: String,
}

pub fn listen_for_path(
    conn: &Connection,
    path: &str,
    played_at: i64,
) -> rusqlite::Result<Option<Listen>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, title, artist, album, genre FROM tracks
         WHERE source = 'local' AND path = ?1 AND sub = 0",
    )?;
    let mut rows = stmt.query([path])?;
    match rows.next()? {
        Some(row) => Ok(Some(Listen {
            track_id: row.get(0)?,
            played_at,
            title: row.get(1)?,
            artist: row.get(2)?,
            album: row.get(3)?,
            genre: row.get(4)?,
            path: path.to_string(),
        })),
        None => Ok(None),
    }
}

/// A row already gone files '', which no source matches, so its listen can't relink elsewhere.
pub fn append(conn: &Connection, listen: &Listen) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(
        "INSERT INTO listens (track_id, played_at, title, artist, album, genre, path, source)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7,
                 COALESCE((SELECT source FROM tracks WHERE id = ?1), ''))",
    )?;
    stmt.execute(rusqlite::params![
        listen.track_id,
        listen.played_at,
        listen.title,
        listen.artist,
        listen.album,
        listen.genre,
        listen.path,
    ])?;
    Ok(())
}

/// Guards against runaway inserts from a corrupt or hostile response.
pub const MAX_IMPORTED_PLAYS: u32 = 50_000;

pub const UNPLAYED_ANCHOR_OFFSET_SECS: i64 = 90 * 86_400;

pub const FALLBACK_SPAN_SECS: i64 = 5 * 365 * 86_400;

#[derive(Clone, Copy, Debug)]
pub struct Ladder {
    pub now: i64,
    pub since: Option<i64>,
}

impl Ladder {
    pub fn at(now: i64) -> Ladder {
        Ladder { now, since: None }
    }

    fn floor(&self, anchor: i64, needed: usize) -> i64 {
        let since = self
            .since
            .unwrap_or_else(|| self.now.saturating_sub(FALLBACK_SPAN_SECS));
        since.min(anchor.saturating_sub(needed as i64))
    }
}

fn ladder_step(anchor: i64, floor: i64, needed: usize) -> i64 {
    let span = anchor.saturating_sub(floor).max(needed as i64);
    (span / needed as i64).max(1)
}

fn ladder_phase(track_id: i64, step: i64) -> i64 {
    let mut z = (track_id as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^= z >> 31;

    1 + (z % step as u64) as i64
}

fn capped(target: u32) -> (u32, bool) {
    (target.min(MAX_IMPORTED_PLAYS), target > MAX_IMPORTED_PLAYS)
}

pub fn import_scrobbles<F>(
    conn: &mut Connection,
    plays: &[(i64, i64)],
    mut on_progress: F,
) -> rusqlite::Result<usize>
where
    F: FnMut(usize, usize) -> bool,
{
    if plays.is_empty() {
        return Ok(0);
    }
    let tx = crate::store::write_transaction(conn)?;
    let mut seen_stmt =
        tx.prepare_cached("SELECT 1 FROM listens WHERE track_id = ?1 AND played_at = ?2")?;
    let mut track_stmt = tx.prepare_cached(
        "SELECT title, artist, album, genre,
                CASE WHEN sub = 0 THEN path ELSE path || '#' || sub END, source
         FROM tracks WHERE id = ?1",
    )?;
    let mut insert_stmt = tx.prepare_cached(
        "INSERT INTO listens
            (track_id, played_at, title, artist, album, genre, path, source, origin)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
    )?;

    type Snapshot = (String, String, String, String, String, String);
    let mut tags: HashMap<i64, Snapshot> = HashMap::new();
    let mut added = 0usize;
    let total = plays.len();
    for (index, &(track_id, played_at)) in plays.iter().enumerate() {
        if !on_progress(index, total) {
            break;
        }
        if seen_stmt.exists(rusqlite::params![track_id, played_at])? {
            continue;
        }
        let entry = match tags.entry(track_id) {
            std::collections::hash_map::Entry::Occupied(found) => found.into_mut(),
            std::collections::hash_map::Entry::Vacant(slot) => {
                let row = track_stmt.query_row([track_id], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, String>(5)?,
                    ))
                });

                let Ok(row) = row else { continue };
                slot.insert(row)
            }
        };
        let (title, artist, album, genre, path, source) = entry.clone();
        insert_stmt.execute(rusqlite::params![
            track_id,
            played_at,
            title,
            artist,
            album,
            genre,
            path,
            source,
            ORIGIN_SCROBBLE,
        ])?;
        added += 1;
    }
    on_progress(total, total);

    drop(seen_stmt);
    drop(track_stmt);
    drop(insert_stmt);
    tx.commit()?;
    Ok(added)
}

pub fn backfill_plays_batch<F>(
    conn: &mut Connection,
    targets: &[(i64, u32)],
    ladder: Ladder,
    mut on_progress: F,
) -> rusqlite::Result<usize>
where
    F: FnMut(usize, usize) -> bool,
{
    if targets.is_empty() {
        return Ok(0);
    }
    let tx = crate::store::write_transaction(conn)?;
    let mut count_stmt =
        tx.prepare_cached("SELECT COUNT(*), MIN(played_at) FROM listens WHERE track_id = ?1")?;
    let mut track_stmt = tx.prepare_cached(
        "SELECT title, artist, album, genre,
                CASE WHEN sub = 0 THEN path ELSE path || '#' || sub END
         FROM tracks WHERE id = ?1",
    )?;
    let mut insert_stmt = tx.prepare_cached(
        "INSERT INTO listens (track_id, played_at, title, artist, album, genre, path, origin)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )?;

    let mut total_added = 0usize;
    let total = targets.len();
    for (idx, &(track_id, target_plays)) in targets.iter().enumerate() {
        if !on_progress(idx, total) {
            break;
        }
        if target_plays == 0 {
            continue;
        }
        let (target_plays, clamped) = capped(target_plays);
        if clamped {
            log::warn!(
                "listens: track {track_id} claims more plays than anyone has, \
                 clamping the backfill to {MAX_IMPORTED_PLAYS}"
            );
        }
        let (current_count, min_played): (u32, Option<i64>) = count_stmt
            .query_row([track_id], |row| {
                Ok((row.get::<_, i64>(0)? as u32, row.get::<_, Option<i64>>(1)?))
            })?;
        if current_count >= target_plays {
            continue;
        }
        let needed = (target_plays - current_count) as usize;
        let track_info = track_stmt.query_row([track_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
            ))
        });
        let Ok((title, artist, album, genre, path)) = track_info else {
            continue;
        };

        let anchor =
            min_played.unwrap_or_else(|| ladder.now.saturating_sub(UNPLAYED_ANCHOR_OFFSET_SECS));
        let floor = ladder.floor(anchor, needed);
        let step = ladder_step(anchor, floor, needed);
        let phase = ladder_phase(track_id, step);
        for i in 0..needed {
            let played_at = anchor.saturating_sub(i as i64 * step).saturating_sub(phase);
            insert_stmt.execute(rusqlite::params![
                track_id,
                played_at,
                title,
                artist,
                album,
                genre,
                path,
                ORIGIN_ESTIMATE,
            ])?;
        }
        total_added += needed;
    }
    on_progress(total, total);

    drop(count_stmt);
    drop(track_stmt);
    drop(insert_stmt);
    tx.commit()?;
    Ok(total_added)
}

#[derive(Clone)]
pub struct TrackPlays {
    pub track_id: i64,
    pub plays: u64,
    pub last_played: i64,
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
    pub live: bool,
    pub source: String,
}

pub(crate) fn track_plays_row(row: &rusqlite::Row) -> rusqlite::Result<TrackPlays> {
    Ok(TrackPlays {
        track_id: row.get(0)?,
        plays: row.get::<_, i64>(1)? as u64,
        last_played: row.get(2)?,
        title: row.get(3)?,
        artist: row.get(4)?,
        album: row.get(5)?,
        album_artist: row.get(6)?,
        year: row.get(7)?,
        genre: row.get(8)?,
        duration_ms: row.get(9)?,
        codec: row.get(10)?,
        bitrate_kbps: row.get(11)?,
        sample_rate_hz: row.get(12)?,
        bit_depth: row.get(13)?,
        rating: row.get(14)?,
        path: row.get(15)?,
        live: row.get(16)?,
        source: row.get(17)?,
    })
}

pub(crate) const SNAPSHOT_COLUMNS: &str = "CASE WHEN t.remote_live THEN l.title
         ELSE COALESCE(t.title, l.title) END,
     CASE WHEN t.remote_live THEN l.artist
         ELSE COALESCE(t.artist, l.artist) END,
     CASE WHEN t.remote_live THEN l.album
         ELSE COALESCE(t.album, l.album) END,
     COALESCE(t.album_artist, ''), COALESCE(t.year, 0), COALESCE(t.genre, ''),
     COALESCE(t.duration_ms, 0), COALESCE(t.codec, ''), COALESCE(t.bitrate, 0),
     COALESCE(t.sample_rate, 0), COALESCE(t.bit_depth, 0),
     COALESCE(t.rating, 0), COALESCE(t.path, l.path),
     COALESCE(t.remote_live, 0), COALESCE(t.source, l.source)";

pub fn recent(
    conn: &Connection,
    since: i64,
    until: i64,
    limit: usize,
) -> rusqlite::Result<Vec<TrackPlays>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT l.track_id, 1, l.played_at, {SNAPSHOT_COLUMNS}
         FROM listens l LEFT JOIN tracks t ON t.id = l.track_id
         WHERE l.played_at >= ?1 AND l.played_at < ?2
         ORDER BY l.played_at DESC, l.id DESC LIMIT ?3"
    ))?;
    let rows = stmt.query_map([since, until, limit as i64], track_plays_row)?;
    rows.collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor {
    played_at: i64,
    id: i64,
}

impl Cursor {
    pub const START: Cursor = Cursor {
        played_at: i64::MAX,
        id: i64::MAX,
    };

    pub fn new(played_at: i64, id: i64) -> Cursor {
        Cursor { played_at, id }
    }

    pub fn played_at(self) -> i64 {
        self.played_at
    }

    pub fn id(self) -> i64 {
        self.id
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heard {
    pub played_at: i64,
    pub track_id: i64,
    pub path: String,
    pub title: String,
    pub artist: String,
    pub album: String,
}

pub fn page(
    conn: &Connection,
    before: Cursor,
    limit: usize,
    track_id: Option<i64>,
) -> rusqlite::Result<(Vec<Heard>, Option<Cursor>)> {
    let mut stmt = conn.prepare_cached(
        "SELECT played_at, track_id, path, title, artist, album, id FROM listens
         WHERE (played_at, id) < (?1, ?2) AND (?3 IS NULL OR track_id = ?3)
         ORDER BY played_at DESC, id DESC LIMIT ?4",
    )?;

    let want = limit.saturating_add(1) as i64;
    let rows = stmt.query_map(
        rusqlite::params![before.played_at, before.id, track_id, want],
        |row| {
            Ok((
                Heard {
                    played_at: row.get(0)?,
                    track_id: row.get(1)?,
                    path: row.get(2)?,
                    title: row.get(3)?,
                    artist: row.get(4)?,
                    album: row.get(5)?,
                },
                row.get::<_, i64>(6)?,
            ))
        },
    )?;
    let mut rows = rows.collect::<rusqlite::Result<Vec<_>>>()?;

    let more = rows.len() > limit;
    rows.truncate(limit);
    let next = more
        .then(|| {
            rows.last()
                .map(|(heard, id)| Cursor::new(heard.played_at, *id))
        })
        .flatten();
    Ok((rows.into_iter().map(|(heard, _)| heard).collect(), next))
}

pub fn recent_page(
    conn: &Connection,
    after: Cursor,
    limit: usize,
    mut keep: impl FnMut(&TrackPlays) -> bool,
) -> rusqlite::Result<(Vec<TrackPlays>, Option<Cursor>)> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT l.track_id, 1, l.played_at, {SNAPSHOT_COLUMNS}, l.id
         FROM listens l LEFT JOIN tracks t ON t.id = l.track_id
         WHERE (l.played_at, l.id) < (?1, ?2)
         ORDER BY l.played_at DESC, l.id DESC"
    ))?;
    let mut rows = stmt.query([after.played_at, after.id])?;

    let mut page = Vec::new();
    let mut last = None;
    while page.len() < limit {
        let Some(row) = rows.next()? else {
            return Ok((page, None));
        };

        let plays = track_plays_row(row)?;
        last = Some(Cursor {
            played_at: plays.last_played,
            id: row.get(18)?,
        });
        if keep(&plays) {
            page.push(plays);
        }
    }
    Ok((page, last))
}

pub(crate) const SONG_GROUP: &str = "l.track_id,
         CASE WHEN t.remote_live THEN l.artist END,
         CASE WHEN t.remote_live THEN l.title END";

/// Grouping every listen through the join to tracks costs 214 ms on 100,000 of them. Counting
/// per track on the (track_id, played_at) index first takes 20 ms, and only the winners fetch
/// their snapshot, from their latest listen as the grouped form does. A live station's listens
/// still group by song through the join, since one track there is many songs.
pub fn most_played(conn: &Connection, limit: usize) -> rusqlite::Result<Vec<TrackPlays>> {
    let mut stmt = conn.prepare_cached(&format!(
        "WITH per AS (
             SELECT track_id, COUNT(*) AS plays, MAX(played_at) AS last FROM listens
              WHERE track_id NOT IN (SELECT id FROM tracks WHERE remote_live)
              GROUP BY track_id
              ORDER BY plays DESC, last DESC LIMIT ?1)
         SELECT * FROM (
             SELECT per.track_id, per.plays, per.last, {SNAPSHOT_COLUMNS}
               FROM per
               JOIN listens l ON l.id = (SELECT x.id FROM listens x
                                          WHERE x.track_id = per.track_id
                                            AND x.played_at = per.last
                                          ORDER BY x.id LIMIT 1)
               LEFT JOIN tracks t ON t.id = per.track_id
             UNION ALL
             SELECT l.track_id, COUNT(*), MAX(l.played_at), {SNAPSHOT_COLUMNS}
               FROM listens l JOIN tracks t ON t.id = l.track_id
              WHERE l.track_id IN (SELECT id FROM tracks WHERE remote_live)
              GROUP BY {SONG_GROUP})
          ORDER BY 2 DESC, 3 DESC LIMIT ?1"
    ))?;
    let rows = stmt.query_map([limit as i64], track_plays_row)?;
    rows.collect()
}

pub fn top_tracks(
    conn: &Connection,
    since: i64,
    until: i64,
    limit: usize,
) -> rusqlite::Result<Vec<TrackPlays>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT l.track_id, COUNT(*) AS plays, MAX(l.played_at), {SNAPSHOT_COLUMNS}
         FROM listens l LEFT JOIN tracks t ON t.id = l.track_id
         WHERE l.played_at >= ?1 AND l.played_at < ?2
         GROUP BY {SONG_GROUP}
         HAVING COUNT(*) > 1
         ORDER BY plays DESC, MAX(l.played_at) DESC LIMIT ?3"
    ))?;
    let rows = stmt.query_map([since, until, limit as i64], track_plays_row)?;
    rows.collect()
}

/// The local tracks with no listen.
pub struct Unheard {
    /// The first of them under the order asked for.
    pub tracks: Vec<TrackPlays>,
    /// The row of every one of them the projection has a live row for.
    pub rows: Vec<u32>,
}

/// The local tracks with no listen, the first `limit` of them under `order`, which is read
/// from `p`. A track `p` has no live row for follows the ones it has, by its id, and with
/// no `p` every track does.
pub fn never_played(
    conn: &Connection,
    p: Option<&Projection>,
    order: &Order,
    limit: usize,
) -> rusqlite::Result<Unheard> {
    let unheard = never_played_ids(conn)?;

    let (first, rows) = match p {
        Some(p) => {
            let rows = rows_of(p, &unheard);

            (first_under(p, &unheard, &rows, order, limit), rows)
        }

        None => (unheard.into_iter().take(limit).collect(), Vec::new()),
    };

    Ok(Unheard {
        tracks: unplayed(conn, &first)?,
        rows,
    })
}

/// The live rows `p` has for `ids`.
fn rows_of(p: &Projection, ids: &[i64]) -> Vec<u32> {
    let wanted: HashSet<i64> = ids.iter().copied().collect();

    (0..p.len() as u32)
        .filter(|&row| !p.is_dead(row) && wanted.contains(&p.db_id[row as usize]))
        .collect()
}

pub(crate) fn never_played_ids(conn: &Connection) -> rusqlite::Result<Vec<i64>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id FROM tracks
         WHERE source = 'local' AND id NOT IN (SELECT track_id FROM listens)
         ORDER BY id",
    )?;
    let rows = stmt.query_map([], |row| row.get(0))?;
    rows.collect()
}

/// The first `limit` of `ids` under `order`, `rows` being the rows `p` has for them, then
/// the ones it has no live row for, as they came.
fn first_under(p: &Projection, ids: &[i64], rows: &[u32], order: &Order, limit: usize) -> Vec<i64> {
    let mut first: Vec<i64> = p
        .first_rows(rows, order, limit)
        .into_iter()
        .map(|row| p.db_id[row as usize])
        .collect();

    // Short of the limit, `first` is every id with a live row.
    if first.len() < limit {
        let placed: HashSet<i64> = first.iter().copied().collect();
        let rowless = ids.iter().copied().filter(|id| !placed.contains(id));

        first.extend(rowless.take(limit - first.len()));
    }

    first
}

/// The tracks with these ids as rows with no plays, in the order the ids come.
fn unplayed(conn: &Connection, ids: &[i64]) -> rusqlite::Result<Vec<TrackPlays>> {
    let picked = format!(
        "[{}]",
        ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
    );
    let mut stmt = conn.prepare_cached(
        "SELECT t.id, 0, 0, t.title, t.artist, t.album,
                t.album_artist, t.year, t.genre, t.duration_ms, t.codec, t.bitrate,
                t.sample_rate, t.bit_depth, t.rating, t.path, 0, t.source
         FROM json_each(?1) AS picked JOIN tracks t ON t.id = picked.value
         ORDER BY picked.key",
    )?;
    let rows = stmt.query_map([picked], track_plays_row)?;
    rows.collect()
}

#[derive(Clone, Copy)]
pub enum Rollup {
    Artist,
    Album,
    Genre,
}

#[derive(Clone)]
pub struct NamePlays {
    pub name: String,
    pub sub: String,
    pub plays: u64,
    pub art: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrackSummary {
    pub first_played: i64,
    pub last_played: i64,
    pub recent_plays: u64,
}

pub fn track_summary(
    conn: &Connection,
    track_id: i64,
    since: i64,
) -> rusqlite::Result<Option<TrackSummary>> {
    let mut stmt = conn.prepare_cached(
        "SELECT MIN(played_at), MAX(played_at),
                SUM(CASE WHEN played_at >= ?2 THEN 1 ELSE 0 END)
         FROM listens WHERE track_id = ?1",
    )?;
    let row = stmt.query_row(rusqlite::params![track_id, since], |r| {
        Ok((
            r.get::<_, Option<i64>>(0)?,
            r.get::<_, Option<i64>>(1)?,
            r.get::<_, Option<i64>>(2)?,
        ))
    })?;
    Ok(match row {
        (Some(first_played), Some(last_played), recent) => Some(TrackSummary {
            first_played,
            last_played,
            recent_plays: recent.unwrap_or(0).max(0) as u64,
        }),
        _ => None,
    })
}

pub fn rollup(
    conn: &Connection,
    by: Rollup,
    since: i64,
    until: i64,
    limit: usize,
    fold: bool,
) -> rusqlite::Result<Vec<NamePlays>> {
    let (column, sub) = rollup_columns(by);
    let clip = rollup_clip(by, limit, fold);

    let mut stmt = conn.prepare_cached(&format!(
        "SELECT COALESCE(t.{column}, l.{column}) AS name, {sub}, COUNT(*) AS plays,
                COALESCE(MAX(CASE WHEN t.source = 'local' THEN t.path END), MAX(l.path)) AS art
         FROM listens l LEFT JOIN tracks t ON t.id = l.track_id
         WHERE l.played_at >= ?1 AND l.played_at < ?2 AND name <> ''
         GROUP BY name
         ORDER BY plays DESC, name LIMIT ?3"
    ))?;
    let rows = stmt.query_map([since, until, clip], name_plays_row)?;
    let groups: Vec<NamePlays> = rows.collect::<Result<_, _>>()?;

    Ok(merge_rollup(by, groups, limit, fold))
}

/// The column a rollup groups by and the line under each name, for a query that reads the
/// listen side as `l` and the track as `t`.
pub(crate) fn rollup_columns(by: Rollup) -> (&'static str, &'static str) {
    let column = match by {
        Rollup::Artist => "artist",
        Rollup::Album => "album",
        Rollup::Genre => "genre",
    };

    let sub = match by {
        Rollup::Album => "MAX(COALESCE(t.album_artist, l.artist))",
        _ => "''",
    };

    (column, sub)
}

/// How many groups the query keeps. Folded names, and the split genres and artists, merge
/// afterwards, so those need every group.
pub(crate) fn rollup_clip(by: Rollup, limit: usize, fold: bool) -> i64 {
    if fold || splits(by) {
        i64::MAX
    } else {
        limit as i64
    }
}

pub(crate) fn name_plays_row(row: &rusqlite::Row) -> rusqlite::Result<NamePlays> {
    Ok(NamePlays {
        name: row.get(0)?,
        sub: row.get(1)?,
        plays: row.get::<_, i64>(2)?.max(0) as u64,
        art: row.get(3)?,
    })
}

/// Whether a value of the rollup's column can hold several names.
fn splits(by: Rollup) -> bool {
    matches!(by, Rollup::Genre | Rollup::Artist)
}

/// The names a rollup files a value under: each genre of a genre list and each artist of an
/// artist list, once.
pub(crate) fn names_in(by: Rollup, value: &str) -> Vec<String> {
    match by {
        Rollup::Genre => crate::genre::split(value)
            .map(crate::genre::resolve)
            .collect(),

        Rollup::Artist if value.contains(';') => {
            let names = crate::text_tags::list_parts(value);

            match names.is_empty() {
                true => vec![value.to_string()],
                false => names.into_iter().map(str::to_string).collect(),
            }
        }

        _ => vec![value.to_string()],
    }
}

/// Folds names that differ only by case, when `fold`, and splits a list into its names,
/// then keeps the `limit` biggest. Each group's `plays` can be any amount that adds up.
pub(crate) fn merge_rollup(
    by: Rollup,
    groups: Vec<NamePlays>,
    limit: usize,
    fold: bool,
) -> Vec<NamePlays> {
    if !(fold || splits(by)) {
        return groups;
    }

    struct Merged {
        name: String,
        sub: String,
        plays: u64,
        art: String,
        best: u64,
    }
    let mut merged: HashMap<String, Merged> = HashMap::new();
    let mut tally = |name: &str, sub: &str, plays: u64, art: &str| {
        let key = if fold {
            name.to_lowercase()
        } else {
            name.to_string()
        };
        let entry = merged.entry(key).or_insert_with(|| Merged {
            name: name.to_string(),
            sub: sub.to_string(),
            plays: 0,
            art: art.to_string(),
            best: 0,
        });
        entry.plays += plays;
        if plays > entry.best || (plays == entry.best && *name < *entry.name) {
            entry.best = plays;
            entry.name = name.to_string();
            entry.sub = sub.to_string();
            entry.art = art.to_string();
        }
    };
    for group in &groups {
        if !splits(by) {
            tally(&group.name, &group.sub, group.plays, &group.art);
            continue;
        }

        let mut parts = names_in(by, &group.name);
        if fold {
            parts.sort_unstable_by_key(|p| p.to_lowercase());
            parts.dedup_by(|a, b| a.to_lowercase() == b.to_lowercase());
        } else {
            parts.sort_unstable();
            parts.dedup();
        }
        for part in parts {
            tally(&part, "", group.plays, &group.art);
        }
    }
    let mut out: Vec<NamePlays> = merged
        .into_values()
        .map(|m| NamePlays {
            name: m.name,
            sub: m.sub,
            plays: m.plays,
            art: m.art,
        })
        .collect();
    out.sort_unstable_by(|a, b| b.plays.cmp(&a.plays).then_with(|| a.name.cmp(&b.name)));
    out.truncate(limit);
    out
}

/// A track's listens: how many, and the unix seconds of the latest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Played {
    pub count: u32,
    pub last: u32,
}

/// A listen's time as the projection keeps it. A time before 1970 reads as never played.
pub fn stamp(played_at: i64) -> u32 {
    played_at.clamp(0, u32::MAX as i64) as u32
}

pub fn counts(conn: &Connection) -> rusqlite::Result<HashMap<i64, u32>> {
    let mut stmt =
        conn.prepare_cached("SELECT track_id, COUNT(*) FROM listens GROUP BY track_id")?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)? as u32))
    })?;
    rows.collect()
}

pub fn last_played(conn: &Connection) -> rusqlite::Result<HashMap<i64, i64>> {
    let mut stmt =
        conn.prepare_cached("SELECT track_id, MAX(played_at) FROM listens GROUP BY track_id")?;
    let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    rows.collect()
}

pub fn earliest(conn: &Connection) -> rusqlite::Result<Option<i64>> {
    conn.query_row("SELECT MIN(played_at) FROM listens", [], |row| row.get(0))
}

/// Listens per bar, bar `i` counting `[edges[i], edges[i + 1])` and nothing at or past
/// `until`. The caller places the edges, so a bar can be a local calendar day of any length.
pub fn histogram(conn: &Connection, edges: &[i64], until: i64) -> rusqlite::Result<Vec<u64>> {
    let mut stmt = conn
        .prepare_cached("SELECT COUNT(*) FROM listens WHERE played_at >= ?1 AND played_at < ?2")?;

    edges
        .windows(2)
        .map(|bar| {
            stmt.query_row([bar[0], bar[1].min(until)], |row| row.get::<_, i64>(0))
                .map(|n| n as u64)
        })
        .collect()
}

/// A name's local tracks.
pub fn ids_for_name(
    conn: &Connection,
    by: Rollup,
    name: &str,
    limit: usize,
    fold: bool,
) -> rusqlite::Result<Vec<i64>> {
    ids_for_name_in(conn, crate::cue::LOCAL, by, name, limit, fold)
}

/// The tracks a name plays, all from one source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NameTracks {
    pub source: String,
    pub ids: Vec<i64>,
}

/// A name's local tracks, or those of the first of `streams` that has any. One source only, so
/// an album two services hold isn't played twice.
pub fn tracks_for_name(
    conn: &Connection,
    by: Rollup,
    name: &str,
    limit: usize,
    fold: bool,
    streams: &[String],
) -> rusqlite::Result<Option<NameTracks>> {
    let sources = std::iter::once(crate::cue::LOCAL).chain(streams.iter().map(String::as_str));

    for source in sources {
        let ids = ids_for_name_in(conn, source, by, name, limit, fold)?;
        if !ids.is_empty() {
            return Ok(Some(NameTracks {
                source: source.to_string(),
                ids,
            }));
        }
    }
    Ok(None)
}

fn ids_for_name_in(
    conn: &Connection,
    source: &str,
    by: Rollup,
    name: &str,
    limit: usize,
    fold: bool,
) -> rusqlite::Result<Vec<i64>> {
    let column = match by {
        Rollup::Artist => "artist",
        Rollup::Album => "album",
        Rollup::Genre => "genre",
    };

    if fold || splits(by) {
        // An artist written as asked for is the name itself or on a list, so the rest stay out
        // of the sort.
        let exact = !fold && matches!(by, Rollup::Artist);
        let mut stmt = conn.prepare_cached(&format!(
            "SELECT id, {column} FROM tracks
              WHERE source = ?1 AND (NOT ?2 OR {column} = ?3 OR instr({column}, ';') > 0)
             ORDER BY album_artist, album, disc_no, track_no"
        ))?;
        let rows = stmt.query_map(rusqlite::params![source, exact, name], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (id, value) = row?;
            let hit = match by {
                Rollup::Genre => crate::genre::has(&value, name, fold),
                Rollup::Artist => crate::projection::artist_has(&value, name, fold),
                _ => crate::value_eq(&value, name, fold),
            };
            if hit {
                out.push(id);
                if out.len() == limit {
                    break;
                }
            }
        }
        return Ok(out);
    }
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT id FROM tracks WHERE source = ?1 AND {column} = ?2
         ORDER BY album_artist, album, disc_no, track_no LIMIT ?3"
    ))?;

    let limit = i64::try_from(limit).unwrap_or(i64::MAX);
    let rows = stmt.query_map(rusqlite::params![source, name, limit], |row| row.get(0))?;
    rows.collect()
}

pub fn count_between(conn: &Connection, since: i64, until: i64) -> rusqlite::Result<u64> {
    conn.query_row(
        "SELECT COUNT(*) FROM listens WHERE played_at >= ?1 AND played_at < ?2",
        [since, until],
        |row| row.get::<_, i64>(0),
    )
    .map(|n| n as u64)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clear {
    Imported,
    Everything,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub total: u64,
    pub imported: u64,
    /// Milliseconds of measured time, which can be held with no listen at all.
    pub measured_ms: u64,
}

impl Tally {
    pub fn is_empty(&self) -> bool {
        self.total == 0 && self.measured_ms == 0
    }
}

pub fn tally(conn: &Connection) -> rusqlite::Result<Tally> {
    let (total, imported) = conn.query_row(
        "SELECT COUNT(*), COUNT(*) FILTER (WHERE origin <> ?1) FROM listens",
        [ORIGIN_LOCAL],
        |row| Ok((row.get::<_, i64>(0)? as u64, row.get::<_, i64>(1)? as u64)),
    )?;

    Ok(Tally {
        total,
        imported,
        measured_ms: crate::listen_time::measured(conn)?,
    })
}

pub fn clear(conn: &Connection, what: Clear) -> rusqlite::Result<usize> {
    let gone = match what {
        Clear::Imported => {
            conn.execute("DELETE FROM listens WHERE origin <> ?1", [ORIGIN_LOCAL])?
        }
        Clear::Everything => {
            crate::listen_time::clear(conn)?;
            conn.execute("DELETE FROM listens", [])?
        }
    };
    crate::unknown::prune(conn)?;

    Ok(gone)
}

/// The local tracks released in a decade (1990 for the 1990s), in library order. A track's
/// original year goes first and its own year stands in, as the time by decade is counted.
pub fn ids_for_decade(conn: &Connection, decade: i32, limit: usize) -> rusqlite::Result<Vec<i64>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id FROM tracks
         WHERE source = 'local'
           AND CASE WHEN COALESCE(original_year, 0) > 0 THEN original_year
                    ELSE COALESCE(year, 0) END / 10 * 10 = ?1
         ORDER BY album_artist, album, disc_no, track_no LIMIT ?2",
    )?;

    let limit = i64::try_from(limit).unwrap_or(i64::MAX);
    let rows = stmt.query_map(rusqlite::params![decade, limit], |row| row.get(0))?;
    rows.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projection::SortKey;
    use crate::{TrackRow, store};

    #[test]
    fn a_track_by_several_artists_counts_for_each() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(
            &mut conn,
            &[
                track("/m/1.mp3", "Duet", "Ann; Bo", "One", "rock"),
                track("/m/2.mp3", "Solo", "Bo", "Two", "rock"),
            ],
        )
        .unwrap();
        for (id, at, title, artist) in [
            (1, 10, "Duet", "Ann"),
            (1, 20, "Duet", "Ann; Bo"),
            (2, 30, "Solo", "Bo"),
        ] {
            conn.execute(
                "INSERT INTO listens (track_id, played_at, title, artist, album, genre)
                 VALUES (?1, ?2, ?3, ?4, '', '')",
                rusqlite::params![id, at, title, artist],
            )
            .unwrap();
        }

        for fold in [false, true] {
            let top = rollup(&conn, Rollup::Artist, 0, i64::MAX, 1, fold).unwrap();
            let named: Vec<(&str, u64)> = top
                .iter()
                .map(|row| (row.name.as_str(), row.plays))
                .collect();
            assert_eq!(named, [("Bo", 3)], "the limit is on names");

            let mut ids = ids_for_name(&conn, Rollup::Artist, "Bo", 10, fold).unwrap();
            ids.sort_unstable();
            assert_eq!(ids, [1, 2]);
            assert_eq!(
                ids_for_name(&conn, Rollup::Artist, "Ann", 10, fold).unwrap(),
                [1]
            );
        }

        let first = crate::listen_time::first_heard(&conn, 15, 40, 5).unwrap();
        assert_eq!(
            first.songs, 1,
            "the duet is the song it was under Ann alone"
        );
        assert_eq!(first.artists, 0, "Bo was on it already");
    }

    #[test]
    fn a_moved_file_that_gained_artists_keeps_its_listens() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(
            &mut conn,
            &[
                track("/new/1.mp3", "Duet", "Ann; Bo", "One", "rock"),
                track("/new/2.mp3", "Other", "Anna; Bo", "One", "rock"),
            ],
        )
        .unwrap();
        conn.execute_batch(
            "INSERT INTO listens (track_id, played_at, title, artist, album, genre)
             VALUES (90, 1, 'Duet', 'Ann', 'One', ''), (91, 2, 'Other', 'Ann', 'One', '')",
        )
        .unwrap();

        reattach(&conn).unwrap();

        let ids: Vec<i64> = conn
            .prepare("SELECT track_id FROM listens ORDER BY played_at")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(ids, [1, 91], "Ann is no part of Anna");
    }

    #[test]
    fn a_decade_holds_its_tracks_by_original_year_first() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(
            &mut conn,
            &[
                track("/m/1.mp3", "One", "A", "First", "rock"),
                track("/m/2.mp3", "Two", "A", "Second", "rock"),
                track("/m/3.mp3", "Three", "A", "Third", "rock"),
                track("/m/4.mp3", "Four", "A", "Fourth", "rock"),
            ],
        )
        .unwrap();

        // A 1994 album, a 2011 reissue of a 1997 one, a 2003 one, and one with no year.
        for (path, year, original) in [
            ("/m/1.mp3", 1994, 0),
            ("/m/2.mp3", 2011, 1997),
            ("/m/3.mp3", 2003, 0),
            ("/m/4.mp3", 0, 0),
        ] {
            conn.execute(
                "UPDATE tracks SET year = ?2, original_year = ?3 WHERE path = ?1",
                rusqlite::params![path, year, original],
            )
            .unwrap();
        }

        assert_eq!(ids_for_decade(&conn, 1990, 10).unwrap().len(), 2);
        assert_eq!(ids_for_decade(&conn, 1990, 1).unwrap().len(), 1);
        assert_eq!(ids_for_decade(&conn, 2000, 10).unwrap().len(), 1);
        assert!(ids_for_decade(&conn, 2010, 10).unwrap().is_empty());
        assert_eq!(
            ids_for_decade(&conn, 0, 10).unwrap().len(),
            1,
            "a track with no year is in no decade the chart lists"
        );
    }

    fn track(path: &str, title: &str, artist: &str, album: &str, genre: &str) -> TrackRow {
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
            genre: genre.into(),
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

    fn listen(conn: &Connection, path: &str, at: i64) {
        let listen = listen_for_path(conn, path, at).unwrap().unwrap();
        append(conn, &listen).unwrap();
    }

    #[test]
    fn history_pages_walk_back_without_repeats_and_narrow_to_one_track() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(
            &mut conn,
            &[
                track("/m/1.mp3", "One", "A", "First", "rock"),
                track("/m/2.mp3", "Two", "B", "Second", "jazz"),
            ],
        )
        .unwrap();

        for (path, at) in [
            ("/m/1.mp3", 100),
            ("/m/2.mp3", 200),
            ("/m/1.mp3", 200),
            ("/m/2.mp3", 300),
            ("/m/1.mp3", 400),
        ] {
            listen(&conn, path, at);
        }

        let mut seen = Vec::new();
        let mut cursor = Cursor::START;
        loop {
            let (heard, next) = page(&conn, cursor, 2, None).unwrap();
            assert!(heard.len() <= 2);
            seen.extend(heard.iter().map(|h| (h.played_at, h.path.clone())));
            match next {
                Some(next) => cursor = next,
                None => break,
            }
        }
        assert_eq!(
            seen,
            vec![
                (400, "/m/1.mp3".to_string()),
                (300, "/m/2.mp3".to_string()),
                (200, "/m/1.mp3".to_string()),
                (200, "/m/2.mp3".to_string()),
                (100, "/m/1.mp3".to_string()),
            ]
        );

        let one: i64 = conn
            .query_row("SELECT id FROM tracks WHERE path = '/m/1.mp3'", [], |r| {
                r.get(0)
            })
            .unwrap();
        let (heard, next) = page(&conn, Cursor::START, 10, Some(one)).unwrap();
        assert_eq!(
            heard.iter().map(|h| h.played_at).collect::<Vec<_>>(),
            vec![400, 200, 100]
        );
        assert_eq!(next, None, "a page that holds the rest has no next");

        let (heard, _) = page(&conn, Cursor::new(200, 0), 10, None).unwrap();
        assert_eq!(
            heard.iter().map(|h| h.played_at).collect::<Vec<_>>(),
            vec![100]
        );
    }

    #[test]
    fn recent_pages_walk_the_whole_record() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(
            &mut conn,
            &[
                track("/m/1.mp3", "One", "A", "First", "rock"),
                track("/m/2.mp3", "Two", "B", "Second", "jazz"),
            ],
        )
        .unwrap();

        for (path, at) in [
            ("/m/1.mp3", 100),
            ("/m/2.mp3", 200),
            ("/m/1.mp3", 200),
            ("/m/2.mp3", 300),
            ("/m/1.mp3", 400),
        ] {
            listen(&conn, path, at);
        }

        let mut seen = Vec::new();
        let mut cursor = Some(Cursor::START);
        while let Some(after) = cursor {
            let (page, next) = recent_page(&conn, after, 2, |_| true).unwrap();
            seen.extend(page.iter().map(|r| (r.title.clone(), r.last_played)));
            cursor = next;
        }
        assert_eq!(
            seen,
            [
                ("One".to_string(), 400),
                ("Two".to_string(), 300),
                ("One".to_string(), 200),
                ("Two".to_string(), 200),
                ("One".to_string(), 100),
            ],
            "every listen once, newest first, ties by insertion"
        );

        let (page, next) = recent_page(&conn, Cursor::START, 10, |r| r.artist == "B").unwrap();
        assert_eq!(
            page.len(),
            2,
            "the filter reaches past what a page would hold"
        );
        assert_eq!(next, None, "and a scan that hit the bottom says so");
    }

    #[test]
    fn stats_derive_from_events() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(
            &mut conn,
            &[
                track("/m/1.mp3", "One", "A", "First", "rock"),
                track("/m/2.mp3", "Two", "A", "First", "rock"),
                track("/m/3.mp3", "Three", "B", "Second", "jazz"),
            ],
        )
        .unwrap();
        listen(&conn, "/m/1.mp3", 100);
        listen(&conn, "/m/1.mp3", 300);
        listen(&conn, "/m/3.mp3", 200);

        let all = recent(&conn, 0, i64::MAX, 10).unwrap();
        assert_eq!(
            all.iter().map(|r| r.last_played).collect::<Vec<_>>(),
            [300, 200, 100],
            "recent runs newest first"
        );
        assert_eq!(
            recent(&conn, 200, i64::MAX, 10).unwrap().len(),
            2,
            "a range bound drops older events"
        );
        assert_eq!(
            recent(&conn, 0, 300, 10).unwrap().len(),
            2,
            "and the upper edge is exclusive"
        );

        let most = most_played(&conn, 10).unwrap();
        assert_eq!((most[0].title.as_str(), most[0].plays), ("One", 2));

        let never = never_played(&conn, None, &Order::default(), 10)
            .unwrap()
            .tracks;
        assert_eq!(never.len(), 1);
        assert_eq!(never[0].title, "Two");

        let genres = rollup(&conn, Rollup::Genre, 0, i64::MAX, 10, false).unwrap();
        assert_eq!(
            genres
                .iter()
                .map(|g| (g.name.as_str(), g.plays))
                .collect::<Vec<_>>(),
            [("rock", 2), ("jazz", 1)]
        );
        let albums = rollup(&conn, Rollup::Album, 0, i64::MAX, 10, false).unwrap();
        assert_eq!(
            (albums[0].name.as_str(), albums[0].sub.as_str()),
            ("First", "A"),
            "the album rollup carries the album artist"
        );
        assert!(
            albums.iter().all(|a| a.art.starts_with("/m/")),
            "and a file under the name, for the row's cover"
        );

        let recent_genres = rollup(&conn, Rollup::Genre, 200, i64::MAX, 10, false).unwrap();
        assert_eq!(
            recent_genres
                .iter()
                .map(|g| (g.name.as_str(), g.plays))
                .collect::<Vec<_>>(),
            [("jazz", 1), ("rock", 1)],
            "a range bound re-counts the rollup"
        );

        assert_eq!(count_between(&conn, 0, i64::MAX).unwrap(), 3);
        assert_eq!(count_between(&conn, 200, i64::MAX).unwrap(), 2);
        assert_eq!(count_between(&conn, 100, 300).unwrap(), 2);
        assert_eq!(
            rollup(&conn, Rollup::Genre, 0, 300, 10, false)
                .unwrap()
                .iter()
                .map(|g| (g.name.as_str(), g.plays))
                .collect::<Vec<_>>(),
            [("jazz", 1), ("rock", 1)],
            "an upper bound re-counts the rollup too"
        );

        assert_eq!(
            ids_for_name(&conn, Rollup::Artist, "A", 10, false)
                .unwrap()
                .len(),
            2,
            "a rollup name resolves to its library tracks"
        );
        assert_eq!(
            ids_for_name(&conn, Rollup::Genre, "jazz", 10, false)
                .unwrap()
                .len(),
            1
        );

        assert_eq!(earliest(&conn).unwrap(), Some(100));
        assert_eq!(
            histogram(&conn, &[100, 200, 300, 400, 500], i64::MAX).unwrap(),
            [1, 1, 1, 0],
            "one count per bar, empty bars included"
        );
        assert_eq!(
            histogram(&conn, &[0, 1000], i64::MAX).unwrap(),
            [3],
            "one bar swallows everything"
        );
        assert_eq!(
            histogram(&conn, &[100, 150, 400], i64::MAX).unwrap(),
            [1, 2],
            "bars needn't share a length"
        );
        assert_eq!(
            histogram(&conn, &[100, 200, 400], 300).unwrap(),
            [1, 1],
            "a bounded span stops at its edge"
        );
    }

    #[test]
    fn genre_rollup_splits_lists() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(
            &mut conn,
            &[
                track("/m/1.mp3", "One", "A", "First", "Rock; Shoegaze"),
                track("/m/2.mp3", "Two", "A", "First", "Rock"),
                track("/m/3.mp3", "Three", "B", "Second", "Shoegaze"),
            ],
        )
        .unwrap();
        listen(&conn, "/m/1.mp3", 100);
        listen(&conn, "/m/2.mp3", 200);
        listen(&conn, "/m/3.mp3", 300);
        listen(&conn, "/m/3.mp3", 400);

        let genres = rollup(&conn, Rollup::Genre, 0, i64::MAX, 10, false).unwrap();
        assert_eq!(
            genres
                .iter()
                .map(|g| (g.name.as_str(), g.plays))
                .collect::<Vec<_>>(),
            [("Shoegaze", 3), ("Rock", 2)],
            "the list track counts under both of its values"
        );
        assert_eq!(
            rollup(&conn, Rollup::Genre, 0, i64::MAX, 1, false)
                .unwrap()
                .len(),
            1
        );

        assert_eq!(
            ids_for_name(&conn, Rollup::Genre, "Shoegaze", 10, false)
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            ids_for_name(&conn, Rollup::Genre, "Rock; Shoegaze", 10, false)
                .unwrap()
                .len(),
            0,
            "the raw list string is not a rollup name"
        );
    }

    #[test]
    fn folded_rollup_merges_case_variants() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(
            &mut conn,
            &[
                track("/m/1.mp3", "One", "Neu!", "First", "Krautrock"),
                track("/m/2.mp3", "Two", "neu!", "First", "krautrock"),
            ],
        )
        .unwrap();
        listen(&conn, "/m/1.mp3", 100);
        listen(&conn, "/m/1.mp3", 200);
        listen(&conn, "/m/2.mp3", 300);

        let exact = rollup(&conn, Rollup::Artist, 0, i64::MAX, 10, false).unwrap();
        assert_eq!(exact.len(), 2, "exact keeps casings apart");

        let artists = rollup(&conn, Rollup::Artist, 0, i64::MAX, 10, true).unwrap();
        assert_eq!(
            artists
                .iter()
                .map(|a| (a.name.as_str(), a.plays))
                .collect::<Vec<_>>(),
            [("Neu!", 3)],
            "one line, the most-played casing"
        );
        let genres = rollup(&conn, Rollup::Genre, 0, i64::MAX, 10, true).unwrap();
        assert_eq!(
            genres
                .iter()
                .map(|g| (g.name.as_str(), g.plays))
                .collect::<Vec<_>>(),
            [("Krautrock", 3)]
        );

        assert_eq!(
            ids_for_name(&conn, Rollup::Artist, "Neu!", 10, true)
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            ids_for_name(&conn, Rollup::Artist, "Neu!", 10, false)
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn never_played_takes_an_order() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        let mut zebra = track("/m/1.mp3", "Zebra", "A", "First", "rock");
        zebra.year = 2010;
        let mut mango = track("/m/2.mp3", "Mango", "A", "First", "rock");
        mango.track_no = 2;
        mango.year = 1999;
        let mut apple = track("/m/3.mp3", "apple", "B", "Second", "rock");
        apple.year = 1999;
        let undated = track("/m/4.mp3", "Undated", "C", "Third", "rock");
        store::insert_batch(&mut conn, &[zebra, mango, apple, undated]).unwrap();
        let p = Projection::load_serial(&conn, true).unwrap();

        let titles = |order: Order, limit| {
            never_played(&conn, Some(&p), &order, limit)
                .unwrap()
                .tracks
                .iter()
                .map(|t| t.title.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            titles(Order::default(), 10),
            ["Zebra", "Mango", "apple", "Undated"]
        );
        assert_eq!(
            titles(Order::by(SortKey::AlbumArtist, true), 10),
            ["Undated", "apple", "Zebra", "Mango"],
            "an artist's tracks keep their own order when the artists run backwards"
        );
        assert_eq!(
            titles(Order::by(SortKey::Title, false), 10),
            ["apple", "Mango", "Undated", "Zebra"],
            "a title sort folds case, so a lowercase name lands among its peers"
        );
        assert_eq!(
            titles(Order::by(SortKey::Year, false), 10),
            ["Mango", "apple", "Zebra", "Undated"],
            "equal years keep the base order between them, and no year is last"
        );
        assert_eq!(
            titles(Order::by(SortKey::Year, true), 10),
            ["Zebra", "Mango", "apple", "Undated"],
            "in both directions"
        );
        assert_eq!(
            titles(Order::by(SortKey::Title, false), 1),
            ["apple"],
            "the limit cuts after the sort, not before it"
        );
    }

    #[test]
    fn the_never_played_rows_are_the_ones_of_tracks_with_no_listen() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        let zebra = track("/m/1.mp3", "Zebra", "A", "First", "rock");
        let mango = track("/m/2.mp3", "Mango", "A", "First", "rock");
        let apple = track("/m/3.mp3", "Apple", "A", "First", "rock");
        store::insert_batch(&mut conn, &[zebra, mango, apple]).unwrap();
        let p = Projection::load_serial(&conn, true).unwrap();
        listen(&conn, "/m/2.mp3", 100);

        let unheard = never_played(&conn, Some(&p), &Order::default(), 1).unwrap();
        let mut titles: Vec<&str> = unheard
            .rows
            .iter()
            .map(|&row| p.resolve(row).title)
            .collect();
        titles.sort_unstable();

        assert_eq!(unheard.tracks.len(), 1, "the limit cuts the tracks alone");
        assert_eq!(titles, ["Apple", "Zebra"]);

        let unread = never_played(&conn, None, &Order::default(), 10).unwrap();
        assert!(unread.rows.is_empty(), "no projection, no rows of one");
    }

    #[test]
    fn a_track_with_no_row_follows_the_ones_that_have_one() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        let zebra = track("/m/1.mp3", "Zebra", "A", "First", "rock");
        let mango = track("/m/2.mp3", "Mango", "A", "First", "rock");
        store::insert_batch(&mut conn, &[zebra, mango]).unwrap();
        let p = Projection::load_serial(&conn, true).unwrap();
        store::insert_batch(
            &mut conn,
            &[track("/m/3.mp3", "Apple", "A", "First", "rock")],
        )
        .unwrap();

        let titles = |p: Option<&Projection>, limit| {
            never_played(&conn, p, &Order::by(SortKey::Title, false), limit)
                .unwrap()
                .tracks
                .iter()
                .map(|t| t.title.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(titles(Some(&p), 10), ["Mango", "Zebra", "Apple"]);
        assert_eq!(
            titles(Some(&p), 2),
            ["Mango", "Zebra"],
            "the limit fills from the sorted rows first"
        );
        assert_eq!(
            titles(None, 10),
            ["Zebra", "Mango", "Apple"],
            "with no projection the tracks come by id"
        );
    }

    #[test]
    fn another_sources_row_is_not_waiting_to_be_heard() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(&mut conn, &[track("/m/1.mp3", "One", "A", "First", "rock")]).unwrap();
        conn.execute(
            "INSERT INTO tracks (source, path, title, artist, album, genre, year, track_no,
                duration_ms, size, mtime)
             VALUES ('stream', 'rox://1', 'Streamed', 'B', 'Second', 'jazz', 0, 1, 0, 0, 0)",
            [],
        )
        .unwrap();
        assert_eq!(
            never_played(&conn, None, &Order::default(), 10)
                .unwrap()
                .tracks
                .iter()
                .map(|t| t.title.clone())
                .collect::<Vec<_>>(),
            ["One"]
        );
    }

    #[test]
    fn another_sources_row_is_not_queueable() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(&mut conn, &[track("/m/1.mp3", "One", "A", "First", "rock")]).unwrap();
        conn.execute(
            "INSERT INTO tracks (source, path, title, artist, album_artist, album, genre, year,
                track_no, duration_ms, size, mtime)
             VALUES ('stream', 'rox://1', 'Streamed', 'A', 'A', 'First', 'rock', 0, 2, 0, 0, 0)",
            [],
        )
        .unwrap();
        let local = ids_for_name(&conn, Rollup::Artist, "A", 10, false).unwrap();
        assert_eq!(local.len(), 1, "the indexed lookup skips another source");
        assert_eq!(
            ids_for_name(&conn, Rollup::Artist, "a", 10, true).unwrap(),
            local,
            "so does the walk a folded name takes"
        );
        assert_eq!(
            ids_for_name(&conn, Rollup::Genre, "rock", 10, false).unwrap(),
            local,
            "and the one a genre takes"
        );
    }

    #[test]
    fn a_name_with_no_files_plays_from_the_first_source_that_has_it() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(&mut conn, &[track("/m/1.mp3", "One", "A", "Owned", "rock")]).unwrap();
        for (source, path, album) in [
            ("plugin:a", "1", "Owned"),
            ("plugin:a", "2", "Streamed"),
            ("plugin:b", "3", "Streamed"),
            ("plugin:off", "4", "Hidden"),
        ] {
            conn.execute(
                "INSERT INTO tracks (source, path, title, artist, album_artist, album, genre, year,
                    track_no, duration_ms, size, mtime)
                 VALUES (?1, ?2, 'T', 'A', 'A', ?3, 'rock', 0, 1, 0, 0, 0)",
                [source, path, album],
            )
            .unwrap();
        }

        let streams = ["plugin:b".to_string(), "plugin:a".to_string()];
        let found = |name: &str, fold| {
            tracks_for_name(&conn, Rollup::Album, name, 10, fold, &streams)
                .unwrap()
                .map(|tracks| (tracks.source, tracks.ids.len()))
        };

        for fold in [false, true] {
            assert_eq!(found("Owned", fold), Some(("local".into(), 1)));
            assert_eq!(found("Streamed", fold), Some(("plugin:b".into(), 1)));
            assert_eq!(found("Hidden", fold), None);
        }
    }

    #[test]
    fn reattach_carries_history_to_a_returned_file() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(
            &mut conn,
            &[
                track("/m/1.mp3", "One", "A", "First", "rock"),
                track("/m/2.mp3", "Two", "A", "First", "rock"),
            ],
        )
        .unwrap();
        listen(&conn, "/m/1.mp3", 100);
        listen(&conn, "/m/1.mp3", 200);

        conn.execute("DELETE FROM tracks WHERE id = 1", []).unwrap();
        store::insert_batch(&mut conn, &[track("/m/1.mp3", "One", "A", "First", "rock")]).unwrap();
        let new_id: i64 = conn
            .query_row("SELECT id FROM tracks WHERE path = '/m/1.mp3'", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_ne!(new_id, 1, "the returned file lands under a fresh id");

        assert_eq!(reattach(&conn).unwrap(), Some(2));
        let most = most_played(&conn, 10).unwrap();
        assert_eq!((most[0].track_id, most[0].plays), (new_id, 2));
        assert!(
            never_played(&conn, None, &Order::default(), 10)
                .unwrap()
                .tracks
                .iter()
                .all(|t| t.track_id != new_id),
            "the returned file is not a stranger to its own history"
        );
    }

    #[test]
    fn reattach_falls_back_to_the_tag_snapshot() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(
            &mut conn,
            &[
                track("/m/1.mp3", "One", "A", "First", "rock"),
                track("/m/2.mp3", "Two", "A", "First", "rock"),
            ],
        )
        .unwrap();
        listen(&conn, "/m/1.mp3", 100);

        conn.execute("DELETE FROM tracks WHERE id = 1", []).unwrap();
        store::insert_batch(
            &mut conn,
            &[track("/new/1.mp3", "One", "A", "First", "rock")],
        )
        .unwrap();
        let new_id: i64 = conn
            .query_row(
                "SELECT id FROM tracks WHERE path = '/new/1.mp3'",
                [],
                |row| row.get(0),
            )
            .unwrap();

        assert_eq!(reattach(&conn).unwrap(), Some(1));
        let (track_id, path): (i64, String) = conn
            .query_row("SELECT track_id, path FROM listens", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .unwrap();
        assert_eq!(track_id, new_id);
        assert_eq!(
            path, "/new/1.mp3",
            "the tag match rewrites the path snapshot for next time"
        );
    }

    #[test]
    fn reattach_never_guesses_between_ambiguous_tags() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(
            &mut conn,
            &[
                track("/m/1.mp3", "One", "A", "First", "rock"),
                track("/m/2.mp3", "Two", "A", "First", "rock"),
            ],
        )
        .unwrap();
        listen(&conn, "/m/1.mp3", 100);

        conn.execute("DELETE FROM tracks WHERE id = 1", []).unwrap();
        store::insert_batch(
            &mut conn,
            &[
                track("/x/1.mp3", "One", "A", "First", "rock"),
                track("/y/1.mp3", "One", "A", "First", "rock"),
            ],
        )
        .unwrap();

        assert_eq!(reattach(&conn).unwrap(), Some(0));
        let path: String = conn
            .query_row("SELECT path FROM listens", [], |row| row.get(0))
            .unwrap();
        assert_eq!(path, "/m/1.mp3", "the listen stays a snapshot");
    }

    #[test]
    fn reattach_gates_on_a_library_with_nothing_dangling() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(
            &mut conn,
            &[
                track("/m/1.mp3", "One", "A", "First", "rock"),
                track("/m/2.mp3", "Two", "A", "First", "rock"),
            ],
        )
        .unwrap();
        listen(&conn, "/m/1.mp3", 100);
        listen(&conn, "/m/2.mp3", 200);
        assert_eq!(reattach(&conn).unwrap(), None, "nothing to match");
        assert_eq!(reattach(&conn).unwrap(), None);

        conn.execute("DELETE FROM tracks WHERE id = 1", []).unwrap();
        store::insert_batch(&mut conn, &[track("/m/1.mp3", "One", "A", "First", "rock")]).unwrap();
        assert_eq!(reattach(&conn).unwrap(), Some(1));
        assert_eq!(reattach(&conn).unwrap(), None, "and it closes again");
    }

    #[test]
    fn reattach_keeps_a_rips_listens_on_their_own_tracks() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();

        let cue_track = |sub: u16, start_ms: u32| {
            let mut row = track("/m/disc.flac", "Untitled", "A", "Rip", "rock");
            row.sub = sub;
            row.track_no = sub;
            row.cue = Some(crate::CueSlice {
                cue_path: "/m/disc.cue".into(),
                span: crate::cue::Span {
                    start_ms,
                    end_ms: Some(start_ms + 1000),
                },
            });
            row
        };

        store::insert_batch(
            &mut conn,
            &[
                cue_track(1, 0),
                cue_track(2, 1000),
                track("/m/keep.mp3", "Keeper", "B", "Other", "jazz"),
            ],
        )
        .unwrap();
        let id_for = |conn: &Connection, sub: u16| -> i64 {
            conn.query_row(
                "SELECT id FROM tracks WHERE path = '/m/disc.flac' AND sub = ?1",
                [sub],
                |row| row.get(0),
            )
            .unwrap()
        };
        for sub in [1u16, 2] {
            append(
                &conn,
                &Listen {
                    track_id: id_for(&conn, sub),
                    played_at: sub as i64 * 100,
                    title: "Untitled".into(),
                    artist: "A".into(),
                    album: "Rip".into(),
                    genre: "rock".into(),
                    path: format!("/m/disc.flac#{sub}"),
                },
            )
            .unwrap();
        }

        conn.execute("DELETE FROM tracks WHERE path = '/m/disc.flac'", [])
            .unwrap();
        store::insert_batch(&mut conn, &[cue_track(1, 0), cue_track(2, 1000)]).unwrap();

        assert_eq!(reattach(&conn).unwrap(), Some(2));
        for sub in [1u16, 2] {
            let relinked: i64 = conn
                .query_row(
                    "SELECT track_id FROM listens WHERE path = ?1",
                    [format!("/m/disc.flac#{sub}")],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(
                relinked,
                id_for(&conn, sub),
                "each listen lands on the row of its own span"
            );
        }
    }

    #[test]
    fn snapshot_outlives_a_deleted_track() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(
            &mut conn,
            &[track("/m/1.mp3", "Gone", "A", "First", "rock")],
        )
        .unwrap();
        listen(&conn, "/m/1.mp3", 100);
        conn.execute("DELETE FROM tracks", []).unwrap();

        let recent = recent(&conn, 0, i64::MAX, 10).unwrap();
        assert_eq!(
            recent[0].title, "Gone",
            "the snapshot keeps the row readable"
        );
        assert_eq!(
            recent[0].path, "/m/1.mp3",
            "and the snapshot path keeps the cover column resolvable"
        );
        assert_eq!(
            recent[0].source, "local",
            "and the snapshot source keeps the source column filled"
        );
        let artists = rollup(&conn, Rollup::Artist, 0, i64::MAX, 10, false).unwrap();
        assert_eq!(artists[0].name, "A");
    }

    #[test]
    fn backfill_plays_fills_counts_and_is_idempotent() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(
            &mut conn,
            &[
                track("/m/1.mp3", "One", "A", "First", "rock"),
                track("/m/2.mp3", "Two", "A", "First", "rock"),
            ],
        )
        .unwrap();

        let track1: i64 = conn
            .query_row("SELECT id FROM tracks WHERE path = ?1", ["/m/1.mp3"], |r| {
                r.get(0)
            })
            .unwrap();
        let track2: i64 = conn
            .query_row("SELECT id FROM tracks WHERE path = ?1", ["/m/2.mp3"], |r| {
                r.get(0)
            })
            .unwrap();
        let now = 1_700_000_000i64;

        let added = backfill_plays_batch(
            &mut conn,
            &[(track1, 1000), (track2, 42)],
            Ladder::at(now),
            |_, _| true,
        )
        .unwrap();
        assert_eq!(added, 1042);

        let count_map = counts(&conn).unwrap();
        assert_eq!(count_map.get(&track1).copied(), Some(1000));
        assert_eq!(count_map.get(&track2).copied(), Some(42));

        let added_again = backfill_plays_batch(
            &mut conn,
            &[(track1, 1000), (track2, 42)],
            Ladder::at(now),
            |_, _| true,
        )
        .unwrap();
        assert_eq!(added_again, 0);

        let added_diff =
            backfill_plays_batch(&mut conn, &[(track1, 1005)], Ladder::at(now), |_, _| true)
                .unwrap();
        assert_eq!(added_diff, 5);
        let count_map_after = counts(&conn).unwrap();
        assert_eq!(count_map_after.get(&track1).copied(), Some(1005));
    }

    #[test]
    fn backfill_plays_preserves_existing_recent_timestamps() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(&mut conn, &[track("/m/1.mp3", "One", "A", "First", "rock")]).unwrap();
        let track_id: i64 = conn
            .query_row("SELECT id FROM tracks WHERE path = ?1", ["/m/1.mp3"], |r| {
                r.get(0)
            })
            .unwrap();

        listen(&conn, "/m/1.mp3", 1_700_000_000);

        let added = backfill_plays_batch(
            &mut conn,
            &[(track_id, 10)],
            Ladder::at(1_700_050_000),
            |_, _| true,
        )
        .unwrap();
        assert_eq!(added, 9);

        let count_map = counts(&conn).unwrap();
        assert_eq!(count_map.get(&track_id).copied(), Some(10));

        let lp_map = last_played(&conn).unwrap();
        assert_eq!(lp_map.get(&track_id).copied(), Some(1_700_000_000));
    }

    #[test]
    fn backfill_plays_unplayed_tracks_anchored_in_past() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(
            &mut conn,
            &[track(
                "/m/unplayed.mp3",
                "Unplayed",
                "Artist",
                "Album",
                "pop",
            )],
        )
        .unwrap();
        let track_id: i64 = conn
            .query_row(
                "SELECT id FROM tracks WHERE path = ?1",
                ["/m/unplayed.mp3"],
                |r| r.get(0),
            )
            .unwrap();

        let now = 1_700_000_000i64;
        let added = backfill_plays_batch(&mut conn, &[(track_id, 5)], Ladder::at(now), |_, _| true)
            .unwrap();
        assert_eq!(added, 5);

        let lp_map = last_played(&conn).unwrap();
        let last = lp_map.get(&track_id).copied().unwrap();
        assert!(last <= now - UNPLAYED_ANCHOR_OFFSET_SECS);
    }

    #[test]
    fn backfill_plays_sanity_cap() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(
            &mut conn,
            &[track("/m/capped.mp3", "Capped", "Artist", "Album", "pop")],
        )
        .unwrap();
        let track_id: i64 = conn
            .query_row(
                "SELECT id FROM tracks WHERE path = ?1",
                ["/m/capped.mp3"],
                |r| r.get(0),
            )
            .unwrap();

        let now = 1_700_000_000i64;
        let added = backfill_plays_batch(
            &mut conn,
            &[(track_id, 1_000_000)],
            Ladder::at(now),
            |_, _| true,
        )
        .unwrap();
        assert_eq!(added, MAX_IMPORTED_PLAYS as usize);
    }

    #[test]
    fn imported_scrobbles_keep_their_own_seconds_and_survive_a_rerun() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(
            &mut conn,
            &[
                track("/m/1.mp3", "One", "A", "First", "rock"),
                track("/m/2.mp3", "Two", "A", "First", "rock"),
            ],
        )
        .unwrap();
        let id = |path: &str| -> i64 {
            conn.query_row("SELECT id FROM tracks WHERE path = ?1", [path], |r| {
                r.get(0)
            })
            .unwrap()
        };
        let (one, two) = (id("/m/1.mp3"), id("/m/2.mp3"));

        let history = [
            (one, 1_700_000_000),
            (one, 1_600_000_000),
            (two, 1_650_000_000),
        ];
        assert_eq!(
            import_scrobbles(&mut conn, &history, |_, _| true).unwrap(),
            3
        );

        let played: Vec<i64> = recent(&conn, 0, i64::MAX, 10)
            .unwrap()
            .iter()
            .map(|row| row.last_played)
            .collect();
        assert_eq!(played, [1_700_000_000, 1_650_000_000, 1_600_000_000]);
        assert_eq!(counts(&conn).unwrap().get(&one).copied(), Some(2));

        assert_eq!(
            import_scrobbles(&mut conn, &history, |_, _| true).unwrap(),
            0
        );
        assert_eq!(counts(&conn).unwrap().get(&one).copied(), Some(2));

        let next = [(one, 1_700_000_000), (two, 1_710_000_000)];
        assert_eq!(import_scrobbles(&mut conn, &next, |_, _| true).unwrap(), 1);
        assert_eq!(
            counts(&conn).unwrap().get(&two).copied(),
            Some(2),
            "the second it hadn't seen lands beside the one it had"
        );
    }

    #[test]
    fn a_scrobble_import_stops_where_it_is_asked_to() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(&mut conn, &[track("/m/1.mp3", "One", "A", "First", "rock")]).unwrap();
        let one: i64 = conn
            .query_row("SELECT id FROM tracks WHERE path = ?1", ["/m/1.mp3"], |r| {
                r.get(0)
            })
            .unwrap();

        let history = [(one, 100), (one, 200), (one, 300)];
        let added = import_scrobbles(&mut conn, &history, |done, _| done < 2).unwrap();
        assert_eq!(added, 2, "what it got through is kept");
        assert_eq!(counts(&conn).unwrap().get(&one).copied(), Some(2));
    }

    #[test]
    fn an_invented_ladder_spreads_across_the_accounts_own_span() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(&mut conn, &[track("/m/1.mp3", "One", "A", "First", "rock")]).unwrap();
        let one: i64 = conn
            .query_row("SELECT id FROM tracks WHERE path = ?1", ["/m/1.mp3"], |r| {
                r.get(0)
            })
            .unwrap();

        let now = 1_700_000_000i64;
        let since = now - 4 * 365 * 86_400;
        let ladder = Ladder {
            now,
            since: Some(since),
        };
        assert_eq!(
            backfill_plays_batch(&mut conn, &[(one, 100)], ladder, |_, _| true).unwrap(),
            100
        );

        let mut played: Vec<i64> = conn
            .prepare("SELECT played_at FROM listens WHERE track_id = ?1 ORDER BY played_at")
            .unwrap()
            .query_map([one], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        played.sort_unstable();
        assert_eq!(played.len(), 100);
        assert!(
            played[0] >= since,
            "nothing lands before the account existed"
        );
        assert!(
            *played.last().unwrap() <= now - UNPLAYED_ANCHOR_OFFSET_SECS,
            "and nothing lands in the recent past"
        );

        let weeks: std::collections::HashSet<i64> =
            played.iter().map(|at| at / (7 * 86_400)).collect();
        assert!(
            weeks.len() > 50,
            "the ladder piled up: {} weeks for 100 plays",
            weeks.len()
        );
    }

    #[test]
    fn a_ladder_with_no_registration_still_spreads() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(&mut conn, &[track("/m/1.mp3", "One", "A", "First", "rock")]).unwrap();
        let one: i64 = conn
            .query_row("SELECT id FROM tracks WHERE path = ?1", ["/m/1.mp3"], |r| {
                r.get(0)
            })
            .unwrap();

        let now = 1_700_000_000i64;
        backfill_plays_batch(&mut conn, &[(one, 20)], Ladder::at(now), |_, _| true).unwrap();
        let spread: i64 = conn
            .query_row(
                "SELECT MAX(played_at) - MIN(played_at) FROM listens WHERE track_id = ?1",
                [one],
                |row| row.get(0),
            )
            .unwrap();
        assert!(
            spread > 365 * 86_400,
            "a fallback span still has to be a span: {spread} seconds"
        );
    }

    #[test]
    fn a_tight_span_still_gives_every_rung_its_own_second() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(&mut conn, &[track("/m/1.mp3", "One", "A", "First", "rock")]).unwrap();
        let one: i64 = conn
            .query_row("SELECT id FROM tracks WHERE path = ?1", ["/m/1.mp3"], |r| {
                r.get(0)
            })
            .unwrap();

        let now = 1_700_000_000i64;
        let ladder = Ladder {
            now,
            since: Some(now - 60),
        };
        backfill_plays_batch(&mut conn, &[(one, 10)], ladder, |_, _| true).unwrap();
        let distinct: i64 = conn
            .query_row(
                "SELECT COUNT(DISTINCT played_at) FROM listens WHERE track_id = ?1",
                [one],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(distinct, 10, "no two rungs share a second");
    }

    #[test]
    fn ladders_from_one_import_dont_stack_on_the_same_seconds() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        let rows: Vec<TrackRow> = (0..300)
            .map(|n| track(&format!("/m/{n}.mp3"), "Song", "A", "Alb", "pop"))
            .collect();
        store::insert_batch(&mut conn, &rows).unwrap();
        let ids: Vec<i64> = conn
            .prepare("SELECT id FROM tracks ORDER BY id")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();

        let now = 1_700_000_000i64;
        let ladder = Ladder {
            now,
            since: Some(now - 10 * 365 * 86_400),
        };
        let targets: Vec<(i64, u32)> = ids.iter().map(|&id| (id, 1)).collect();
        assert_eq!(
            backfill_plays_batch(&mut conn, &targets, ladder, |_, _| true).unwrap(),
            300
        );

        let distinct: i64 = conn
            .query_row("SELECT COUNT(DISTINCT played_at) FROM listens", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert!(
            distinct > 290,
            "the ladders lined up again: 300 plays on {distinct} seconds"
        );
        let busiest: i64 = conn
            .query_row(
                "SELECT MAX(n) FROM (SELECT COUNT(*) n FROM listens GROUP BY played_at / 86400)",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(busiest <= 3, "one day took {busiest} of the 300");
        let spread: i64 = conn
            .query_row(
                "SELECT MAX(played_at) - MIN(played_at) FROM listens",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(
            spread > 9 * 365 * 86_400,
            "a decade of account collapsed to {spread} seconds"
        );
    }

    #[test]
    fn a_clear_can_take_the_imported_rows_alone() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(&mut conn, &[track("/m/1.mp3", "One", "A", "First", "rock")]).unwrap();
        let one: i64 = conn
            .query_row("SELECT id FROM tracks WHERE path = ?1", ["/m/1.mp3"], |r| {
                r.get(0)
            })
            .unwrap();

        listen(&conn, "/m/1.mp3", 1_700_000_000);
        import_scrobbles(&mut conn, &[(one, 1_600_000_000)], |_, _| true).unwrap();
        backfill_plays_batch(&mut conn, &[(one, 8)], Ladder::at(1_700_000_000), |_, _| {
            true
        })
        .unwrap();

        let before = tally(&conn).unwrap();
        assert_eq!(before.total, 8);
        assert_eq!(before.imported, 7, "only the watched play is rox's own");

        assert_eq!(clear(&conn, Clear::Imported).unwrap(), 7);
        let after = tally(&conn).unwrap();
        assert_eq!((after.total, after.imported), (1, 0));
        assert_eq!(
            last_played(&conn).unwrap().get(&one).copied(),
            Some(1_700_000_000),
            "the play that survived is the one rox saw"
        );

        assert_eq!(clear(&conn, Clear::Everything).unwrap(), 1);
        assert_eq!(tally(&conn).unwrap(), Tally::default());
    }

    #[test]
    fn a_count_past_the_cap_says_so() {
        assert_eq!(capped(42), (42, false));
        assert_eq!(capped(MAX_IMPORTED_PLAYS), (MAX_IMPORTED_PLAYS, false));
        assert_eq!(
            capped(MAX_IMPORTED_PLAYS + 1),
            (MAX_IMPORTED_PLAYS, true),
            "past the cap it clamps, and the caller warns"
        );
    }

    #[test]
    fn backfill_plays_cancellation() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(
            &mut conn,
            &[
                track("/m/1.mp3", "One", "A", "Alb", "pop"),
                track("/m/2.mp3", "Two", "A", "Alb", "pop"),
            ],
        )
        .unwrap();
        let track1: i64 = conn
            .query_row("SELECT id FROM tracks WHERE path = ?1", ["/m/1.mp3"], |r| {
                r.get(0)
            })
            .unwrap();
        let track2: i64 = conn
            .query_row("SELECT id FROM tracks WHERE path = ?1", ["/m/2.mp3"], |r| {
                r.get(0)
            })
            .unwrap();

        let now = 1_700_000_000i64;
        let added = backfill_plays_batch(
            &mut conn,
            &[(track1, 5), (track2, 5)],
            Ladder::at(now),
            |idx, _| idx < 1,
        )
        .unwrap();
        assert_eq!(added, 5);

        let count_map = counts(&conn).unwrap();
        assert_eq!(count_map.get(&track1).copied(), Some(5));
        assert_eq!(count_map.get(&track2).copied(), None);
    }

    /// The plain GROUP BY form, the oracle the tests hold `most_played` to.
    fn most_played_grouped(conn: &Connection, limit: usize) -> Vec<TrackPlays> {
        let mut stmt = conn
            .prepare(&format!(
                "SELECT l.track_id, COUNT(*) AS plays, MAX(l.played_at), {SNAPSHOT_COLUMNS}
                 FROM listens l LEFT JOIN tracks t ON t.id = l.track_id
                 GROUP BY {SONG_GROUP}
                 ORDER BY plays DESC, MAX(l.played_at) DESC LIMIT ?1"
            ))
            .unwrap();
        stmt.query_map([limit as i64], track_plays_row)
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    fn row_key(r: &TrackPlays) -> String {
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
            r.track_id,
            r.plays,
            r.last_played,
            r.title,
            r.artist,
            r.album,
            r.album_artist,
            r.path,
            r.live,
            r.source,
            r.rating
        )
    }

    /// The same rows in the same order. Rows tied on both plays and last listen have no order
    /// in either form, so each run of them compares as a set.
    fn same_ranking(got: &[TrackPlays], want: &[TrackPlays]) {
        let rank = |rows: &[TrackPlays]| -> Vec<(u64, i64, Vec<String>)> {
            let mut runs: Vec<(u64, i64, Vec<String>)> = Vec::new();
            for r in rows {
                match runs.last_mut() {
                    Some(run) if run.0 == r.plays && run.1 == r.last_played => {
                        run.2.push(row_key(r));
                    }
                    _ => runs.push((r.plays, r.last_played, vec![row_key(r)])),
                }
            }
            for run in &mut runs {
                run.2.sort();
            }
            runs
        };
        assert_eq!(rank(got), rank(want));
    }

    #[test]
    fn most_played_ranks_as_the_grouped_form_with_live_and_gone_rows_mixed() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(
            &mut conn,
            &[
                track("/m/a.mp3", "Alpha", "A", "First", "rock"),
                track("/m/b.mp3", "Bravo", "B", "First", "rock"),
                track("/m/c.mp3", "Charlie", "C", "Second", "jazz"),
                track("/m/d.mp3", "Delta", "D", "Second", "jazz"),
                track("/m/e.mp3", "Echo", "E", "Third", "pop"),
                track("/m/gone.mp3", "Gone", "G", "Lost", "rock"),
            ],
        )
        .unwrap();

        let mut stations = Vec::new();
        for url in ["https://one/stream", "https://two/stream"] {
            let mut station = track(url, "Station", "Radio", "", "");
            station.remote_url = url.into();
            station.remote_live = true;
            stations.push(station);
        }
        store::upsert_source_rows(&mut conn, "radio", &stations).unwrap();
        let one = store::id_for_path(&conn, "radio", "https://one/stream")
            .unwrap()
            .unwrap();
        let two = store::id_for_path(&conn, "radio", "https://two/stream")
            .unwrap()
            .unwrap();

        // Alpha three times, Bravo three times but heard less lately, Charlie and Delta twice
        // with the same last second (a full tie), Echo once.
        for (path, at) in [
            ("/m/a.mp3", 100),
            ("/m/a.mp3", 500),
            ("/m/a.mp3", 900),
            ("/m/b.mp3", 110),
            ("/m/b.mp3", 120),
            ("/m/b.mp3", 800),
            ("/m/c.mp3", 130),
            ("/m/c.mp3", 700),
            ("/m/d.mp3", 140),
            ("/m/d.mp3", 700),
            ("/m/e.mp3", 150),
            ("/m/gone.mp3", 160),
        ] {
            listen(&conn, path, at);
        }

        // Retagged between its two listens, so only the latest listen's snapshot is right. The
        // deleted file keeps its listens and their snapshots.
        conn.execute(
            "UPDATE tracks SET title = 'Gone Again' WHERE path = '/m/gone.mp3'",
            [],
        )
        .unwrap();
        listen(&conn, "/m/gone.mp3", 650);
        conn.execute("DELETE FROM tracks WHERE path = '/m/gone.mp3'", [])
            .unwrap();

        // Songs on two stations: repeats, the same song heard on both, a song whose album
        // snapshot changed between plays, and a count that ties a local track's.
        let heard = |track_id: i64, at: i64, title: &str, artist: &str, album: &str| {
            append(
                &conn,
                &Listen {
                    track_id,
                    played_at: at,
                    title: title.into(),
                    artist: artist.into(),
                    album: album.into(),
                    genre: String::new(),
                    path: String::new(),
                },
            )
            .unwrap();
        };
        heard(one, 200, "Breathe", "The Prodigy", "Fat of the Land");
        heard(one, 600, "Breathe", "The Prodigy", "Fat of the Land");
        heard(one, 850, "Breathe", "The Prodigy", "Remastered");
        heard(one, 300, "Firestarter", "The Prodigy", "");
        heard(two, 400, "Breathe", "The Prodigy", "Live");
        heard(two, 950, "Breathe", "The Prodigy", "Live");
        heard(two, 420, "Porcelain", "Moby", "Play");
        heard(two, 700, "Porcelain", "Moby", "Play");
        heard(one, 710, "Firestarter", "The Prodigy", "");

        let all = most_played_grouped(&conn, 100);
        assert_eq!(
            all.len(),
            10,
            "five local songs, the gone one, four station songs"
        );
        assert!(all.iter().any(|r| r.live));
        assert!(
            all.iter().any(|r| r.title == "Gone Again"),
            "the deleted file's latest snapshot"
        );
        same_ranking(&most_played(&conn, 100).unwrap(), &all);

        // Cut wherever the cut doesn't split a full tie, where neither form picks a winner.
        for limit in 1..all.len() {
            let (last, next) = (&all[limit - 1], &all[limit]);
            if (last.plays, last.last_played) == (next.plays, next.last_played) {
                continue;
            }
            same_ranking(
                &most_played(&conn, limit).unwrap(),
                &most_played_grouped(&conn, limit),
            );
        }
    }

    #[test]
    fn a_live_row_reads_its_snapshots() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(
            &mut conn,
            &[track("/m/1.mp3", "Typo", "A", "First", "rock")],
        )
        .unwrap();

        listen(&conn, "/m/1.mp3", 100);
        conn.execute("UPDATE tracks SET title = 'Fixed'", [])
            .unwrap();

        let mut station = track("https://host/stream", "The Station", "Radio", "", "");
        station.remote_url = "https://host/stream".into();
        station.remote_live = true;
        store::upsert_source_rows(&mut conn, "radio", &[station]).unwrap();
        let station_id = store::id_for_path(&conn, "radio", "https://host/stream")
            .unwrap()
            .unwrap();

        for (at, title, artist) in [
            (200, "Breathe", "The Prodigy"),
            (300, "Firestarter", "The Prodigy"),
        ] {
            append(
                &conn,
                &Listen {
                    track_id: station_id,
                    played_at: at,
                    title: title.into(),
                    artist: artist.into(),
                    album: "The Station".into(),
                    genre: String::new(),
                    path: String::new(),
                },
            )
            .unwrap();
        }

        let rows = recent(&conn, 0, i64::MAX, 10).unwrap();
        assert_eq!(
            rows.iter().map(|r| r.title.as_str()).collect::<Vec<_>>(),
            ["Firestarter", "Breathe", "Fixed"],
            "the file follows its retagged row, each station play its own song"
        );
        assert_eq!(
            rows[0].artist, "The Prodigy",
            "the announced act, not the station's name"
        );
        assert_eq!(
            rows.iter().map(|r| r.live).collect::<Vec<_>>(),
            [true, true, false],
            "and the flag that tells the two kinds of row apart"
        );

        let played = most_played(&conn, 10).unwrap();
        let mut station_rows: Vec<_> = played
            .iter()
            .filter(|r| r.track_id == station_id)
            .map(|r| (r.title.as_str(), r.plays))
            .collect();
        station_rows.sort();
        assert_eq!(
            station_rows,
            [("Breathe", 1), ("Firestarter", 1)],
            "each station song counts its own plays, not the station's"
        );
    }

    #[test]
    fn top_tracks_rank_songs_within_the_range() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(&mut conn, &[track("/m/1.mp3", "One", "A", "First", "rock")]).unwrap();

        for at in [50, 100, 150, 400] {
            listen(&conn, "/m/1.mp3", at);
        }

        let mut station = track("https://host/stream", "The Station", "Radio", "", "");
        station.remote_url = "https://host/stream".into();
        station.remote_live = true;
        store::upsert_source_rows(&mut conn, "radio", &[station]).unwrap();
        let station_id = store::id_for_path(&conn, "radio", "https://host/stream")
            .unwrap()
            .unwrap();

        for (at, title) in [(200, "Breathe"), (250, "Firestarter"), (300, "Breathe")] {
            append(
                &conn,
                &Listen {
                    track_id: station_id,
                    played_at: at,
                    title: title.into(),
                    artist: "The Prodigy".into(),
                    album: "The Station".into(),
                    genre: String::new(),
                    path: String::new(),
                },
            )
            .unwrap();
        }

        let top = top_tracks(&conn, 100, 1000, 10).unwrap();
        assert_eq!(
            top.iter()
                .map(|r| (r.title.as_str(), r.plays))
                .collect::<Vec<_>>(),
            [("One", 3), ("Breathe", 2)],
            "each station song ranks on its own, the range clips the file, and a single play doesn't rank"
        );
        assert_eq!(top[1].track_id, station_id);
        assert!(top[1].live);
    }

    mod by_source {
        use super::super::*;
        use super::track;
        use crate::members::{self, PluginTrack};
        use crate::stations::{self, Station};
        use crate::store;

        const DEMO: &str = "plugin:demo";

        fn db() -> Connection {
            let conn = Connection::open_in_memory().unwrap();
            store::init_schema(&conn).unwrap();

            conn
        }

        fn keep(conn: &mut Connection) {
            store::insert_batch(conn, &[track("/m/keep.mp3", "Keep", "K", "K", "")]).unwrap();
        }

        fn id_of(conn: &Connection, source: &str, path: &str) -> Option<i64> {
            conn.query_row(
                "SELECT id FROM tracks WHERE source = ?1 AND path = ?2",
                [source, path],
                |row| row.get(0),
            )
            .ok()
        }

        fn heard(conn: &Connection, track_id: i64, path: &str, title: &str, at: i64) {
            let listen = Listen {
                track_id,
                played_at: at,
                title: title.into(),
                artist: "Artist".into(),
                album: "Album".into(),
                genre: String::new(),
                path: path.into(),
            };
            append(conn, &listen).unwrap();
        }

        fn snapshot(conn: &Connection) -> Vec<(i64, String, String)> {
            let mut stmt = conn
                .prepare("SELECT track_id, source, path FROM listens ORDER BY played_at")
                .unwrap();
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .unwrap()
                .map(Result::unwrap)
                .collect()
        }

        fn plugin_track(key: &str, title: &str) -> PluginTrack {
            PluginTrack {
                key: key.into(),
                title: title.into(),
                artist: "Artist".into(),
                album: "Album".into(),
                ..Default::default()
            }
        }

        #[test]
        fn a_pruned_plugin_rows_listens_keep_their_tags_and_relink_when_it_returns() {
            let mut conn = db();
            members::pick(&mut conn, DEMO, &[plugin_track("k1", "Song")]).unwrap();
            keep(&mut conn);
            let old = id_of(&conn, DEMO, "k1").unwrap();
            heard(&conn, old, "k1", "Song", 100);
            heard(&conn, old, "k1", "Song", 200);
            assert_eq!(
                snapshot(&conn)[0],
                (old, DEMO.into(), "k1".into()),
                "the source went in with it"
            );

            members::remove_track(&mut conn, DEMO, "k1").unwrap();
            assert_eq!(id_of(&conn, DEMO, "k1"), None);
            let most = most_played(&conn, 10).unwrap();
            assert_eq!(
                (most[0].title.as_str(), most[0].plays),
                ("Song", 2),
                "the tags outlive the row"
            );

            members::pick(&mut conn, DEMO, &[plugin_track("k1", "Song")]).unwrap();
            let new = id_of(&conn, DEMO, "k1").unwrap();
            assert_ne!(new, old);
            assert!(
                snapshot(&conn).iter().all(|(id, _, _)| *id == new),
                "the pick relinked both"
            );
        }

        #[test]
        fn a_station_removed_and_added_back_gets_its_history() {
            let mut conn = db();
            let station = Station {
                url: "http://radio.invalid/stream".into(),
                name: "Station".into(),
                genre: String::new(),
            };
            stations::put(&mut conn, std::slice::from_ref(&station)).unwrap();
            keep(&mut conn);
            let old = id_of(&conn, stations::SOURCE, &station.url).unwrap();
            heard(&conn, old, &station.url, "Station", 100);

            stations::remove(&mut conn, &station.url).unwrap();
            stations::put(&mut conn, std::slice::from_ref(&station)).unwrap();
            let new = id_of(&conn, stations::SOURCE, &station.url).unwrap();

            assert_ne!(new, old);
            assert_eq!(
                snapshot(&conn),
                vec![(new, stations::SOURCE.into(), station.url.clone())]
            );
        }

        #[test]
        fn a_plugin_key_never_attaches_to_a_local_file_at_that_path() {
            let mut conn = db();
            members::pick(&mut conn, DEMO, &[plugin_track("/m/1.mp3", "Plugin song")]).unwrap();
            keep(&mut conn);
            let old = id_of(&conn, DEMO, "/m/1.mp3").unwrap();
            heard(&conn, old, "/m/1.mp3", "Plugin song", 100);
            members::remove_track(&mut conn, DEMO, "/m/1.mp3").unwrap();

            store::insert_batch(&mut conn, &[track("/m/1.mp3", "Local song", "L", "L", "")])
                .unwrap();
            let local = id_of(&conn, "local", "/m/1.mp3").unwrap();

            assert_eq!(reattach(&conn).unwrap(), Some(0));
            assert_eq!(snapshot(&conn), vec![(old, DEMO.into(), "/m/1.mp3".into())]);
            assert_ne!(old, local);
        }

        #[test]
        fn a_listen_whose_row_is_already_gone_files_no_source() {
            let conn = db();
            heard(&conn, 999, "/m/1.mp3", "Ghost", 100);

            assert_eq!(
                snapshot(&conn),
                vec![(999, String::new(), "/m/1.mp3".into())]
            );
        }
    }

    #[test]
    fn listen_imports_wait_for_a_held_lock() {
        use crate::store::{lands_after_the_holder, test_track};

        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("library.db");
        let mut conn = crate::store::open(&path).unwrap();
        crate::store::init_schema(&conn).unwrap();
        let id = test_track(&conn, "/m/yesterday.flac");

        let imported = lands_after_the_holder(&path, || {
            import_scrobbles(&mut conn, &[(id, 1_000), (id, 2_000)], |_, _| true)
        });
        assert_eq!(imported, 2);
    }
}
