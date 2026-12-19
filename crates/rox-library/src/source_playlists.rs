//! A source plugin's playlists, mirrored as rows of `playlists`. A row with a `source` belongs to
//! that plugin's service: `remote` is the service's id for it, null while a playlist rox asked
//! the service to make is unanswered, and `token` is what the last complete read of it returned.
//! `whole` is set once a read of the whole playlist landed. `unsent` is [`UNSENT`] while rox
//! holds an edit the service hasn't confirmed, and [`FAILED`] once an edit didn't go through,
//! which only a whole read clears. Its entries are the plugin's tracks as picked rows, so they
//! stay out of the library's views. rox's own playlists have no `source` and nothing here
//! touches them.
//!
//! The writes that come from a read take a `held` check, asked inside their transaction: a
//! playlist with an edit on its way keeps what rox holds, since the read can't know of the edit.
//!
//! The step that adds these columns rebuilds `playlists` and `playlist_tracks` with
//! AUTOINCREMENT, so a deleted row's id is never handed out again. The panels and the undo stack
//! name rows by id, and a read on another thread deletes and makes them while those ids are out.

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, params};

use crate::members::{self, PluginTrack};
use crate::{bookmarks, listens, playlists};

pub(crate) const SCHEMA: &str = "CREATE TABLE playlists_v34 (
            id         INTEGER PRIMARY KEY AUTOINCREMENT,
            name       TEXT NOT NULL,
            created    INTEGER NOT NULL,
            updated    INTEGER NOT NULL,
            favourite  INTEGER NOT NULL DEFAULT 0,
            kind       INTEGER NOT NULL DEFAULT 0,
            definition TEXT,
            source     TEXT,
            remote     TEXT,
            token      TEXT NOT NULL DEFAULT '',
            whole      INTEGER NOT NULL DEFAULT 0,
            unsent     INTEGER NOT NULL DEFAULT 0
        );
    INSERT INTO playlists_v34 (id, name, created, updated, favourite, kind, definition)
        SELECT id, name, created, updated, favourite, kind, definition FROM playlists;
    DROP TABLE playlists;
    ALTER TABLE playlists_v34 RENAME TO playlists;
    CREATE UNIQUE INDEX playlists_remote ON playlists (source, remote) WHERE remote IS NOT NULL;

    CREATE TABLE playlist_tracks_v34 (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            playlist_id INTEGER NOT NULL,
            track_id    INTEGER NOT NULL,
            position    INTEGER NOT NULL,
            title       TEXT NOT NULL,
            artist      TEXT NOT NULL,
            album       TEXT NOT NULL,
            path        TEXT NOT NULL DEFAULT '',
            source      TEXT NOT NULL DEFAULT 'local'
        );
    INSERT INTO playlist_tracks_v34
            (id, playlist_id, track_id, position, title, artist, album, path, source)
        SELECT id, playlist_id, track_id, position, title, artist, album, path, source
          FROM playlist_tracks;
    DROP TABLE playlist_tracks;
    ALTER TABLE playlist_tracks_v34 RENAME TO playlist_tracks;
    CREATE INDEX playlist_tracks_list ON playlist_tracks (playlist_id, position);";

/// `unsent` while an edit is out: the service's answer clears it.
pub const UNSENT: i64 = 1;
/// `unsent` once an edit failed: rox's rows may hold what the service never took.
pub const FAILED: i64 = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mirror {
    pub id: i64,
    pub remote: Option<String>,
    pub name: String,
    pub token: String,
    /// An edit was made and never confirmed, or failed.
    pub unsent: bool,
    /// An edit failed, so only a whole read settles the playlist.
    pub failed: bool,
}

/// What the Playlists panel needs to know to offer track edits on a mirror.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MirrorState {
    pub source: String,
    pub whole: bool,
    pub len: usize,
    /// An edit to it didn't reach the service, and it hasn't been read whole since.
    pub failed: bool,
}

/// The source a playlist mirrors, or `None` for one of rox's own.
pub fn owner(conn: &Connection, playlist_id: i64) -> rusqlite::Result<Option<String>> {
    conn.query_row(
        "SELECT source FROM playlists WHERE id = ?1",
        [playlist_id],
        |row| row.get(0),
    )
    .optional()
    .map(Option::flatten)
}

pub fn state(conn: &Connection, playlist_id: i64) -> rusqlite::Result<Option<MirrorState>> {
    conn.query_row(
        "SELECT p.source, p.whole,
                (SELECT COUNT(*) FROM playlist_tracks m WHERE m.playlist_id = p.id),
                p.unsent = ?2
           FROM playlists p WHERE p.id = ?1 AND p.source IS NOT NULL",
        params![playlist_id, FAILED],
        |row| {
            Ok(MirrorState {
                source: row.get(0)?,
                whole: row.get(1)?,
                len: row.get::<_, i64>(2)? as usize,
                failed: row.get(3)?,
            })
        },
    )
    .optional()
}

pub fn remote(conn: &Connection, playlist_id: i64) -> rusqlite::Result<Option<String>> {
    conn.query_row(
        "SELECT remote FROM playlists WHERE id = ?1",
        [playlist_id],
        |row| row.get(0),
    )
    .optional()
    .map(Option::flatten)
}

fn mirror_of(row: &rusqlite::Row) -> rusqlite::Result<Mirror> {
    let unsent: i64 = row.get(4)?;

    Ok(Mirror {
        id: row.get(0)?,
        remote: row.get(1)?,
        name: row.get(2)?,
        token: row.get(3)?,
        unsent: unsent != 0,
        failed: unsent == FAILED,
    })
}

pub fn mirrors(conn: &Connection, source: &str) -> rusqlite::Result<Vec<Mirror>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, remote, name, token, unsent FROM playlists WHERE source = ?1 ORDER BY id",
    )?;
    let rows = stmt.query_map([source], mirror_of)?;

    rows.collect()
}

/// The mirror with this id, when it is one of the source's.
pub fn mirror(
    conn: &Connection,
    source: &str,
    playlist_id: i64,
) -> rusqlite::Result<Option<Mirror>> {
    conn.query_row(
        "SELECT id, remote, name, token, unsent FROM playlists WHERE id = ?1 AND source = ?2",
        params![playlist_id, source],
        mirror_of,
    )
    .optional()
}

/// A playlist rox is making on the service, with no id from it yet. rox sends the whole list,
/// so it starts out whole.
pub fn create(conn: &Connection, source: &str, name: &str, now: i64) -> rusqlite::Result<i64> {
    members::refuse_other_shapes(source)?;

    conn.execute(
        "INSERT INTO playlists (name, created, updated, source, whole, unsent)
         VALUES (?1, ?2, ?2, ?3, 1, ?4)",
        params![name, now, source, UNSENT],
    )?;

    Ok(conn.last_insert_rowid())
}

/// Puts the id the service answered a create with on the row rox made for it, and on no other.
pub fn set_remote(
    conn: &Connection,
    source: &str,
    playlist_id: i64,
    remote: &str,
) -> rusqlite::Result<usize> {
    conn.execute(
        "UPDATE playlists SET remote = ?3 WHERE id = ?1 AND source = ?2 AND remote IS NULL",
        params![playlist_id, source, remote],
    )
}

/// The token the service gave the playlist as rox last wrote it, so the next edit's check
/// knows the service hasn't moved since.
pub fn set_token(conn: &Connection, playlist_id: i64, token: &str) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE playlists SET token = ?2 WHERE id = ?1 AND source IS NOT NULL",
        params![playlist_id, token],
    )?;

    Ok(())
}

/// Marks the mirrors among `ids` as holding an edit their service hasn't confirmed. Made before
/// the edit's own write, so a crash between the two leaves the mark rather than a silent edit.
pub fn mark_unsent(conn: &Connection, ids: &[i64]) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(
        "UPDATE playlists SET unsent = ?2 WHERE id = ?1 AND source IS NOT NULL AND unsent = 0",
    )?;
    for id in ids {
        stmt.execute(params![id, UNSENT])?;
    }

    Ok(())
}

/// An edit to the playlist didn't reach the service. No later answer clears this: only a read
/// of the whole playlist does.
pub fn mark_failed(conn: &Connection, playlist_id: i64) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE playlists SET unsent = ?2 WHERE id = ?1 AND source IS NOT NULL",
        params![playlist_id, FAILED],
    )?;

    Ok(())
}

/// The sources with a playlist a failed edit left marked.
pub fn failed_sources(conn: &Connection) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT source FROM playlists WHERE unsent = ?1 AND source IS NOT NULL",
    )?;
    let sources = stmt.query_map([FAILED], |row| row.get(0))?;

    sources.collect()
}

/// An edit left unsent by a rox that quit has no outbox to answer it, so it counts as failed and
/// the playlist is read back before the next edit to its tracks goes out.
pub fn fail_unsent(conn: &Connection) -> rusqlite::Result<usize> {
    conn.execute(
        "UPDATE playlists SET unsent = ?1 WHERE unsent = ?2",
        params![FAILED, UNSENT],
    )
}

/// The service took rox's edit. The mark stays while another edit is still `held`, and a
/// failed edit's mark stays until a whole read.
pub fn confirm(
    conn: &mut Connection,
    playlist_id: i64,
    held: impl Fn(i64) -> bool,
) -> rusqlite::Result<()> {
    let tx = crate::store::write_transaction(conn)?;
    if !held(playlist_id) {
        tx.execute(
            "UPDATE playlists SET unsent = 0 WHERE id = ?1 AND unsent = ?2",
            params![playlist_id, UNSENT],
        )?;
    }

    tx.commit()
}

/// Takes the service's list of `(id, name)`. A playlist it names that rox lacks is made, unread,
/// a changed name is taken, and a mirror it no longer names is deleted. A `held` mirror is left
/// as it is, and a playlist `deleting` names is one rox is deleting on the service, so it isn't
/// made again. Returns the ids of the rows it changed or deleted.
pub fn put_listed(
    conn: &mut Connection,
    source: &str,
    listed: &[(String, String)],
    held: impl Fn(i64) -> bool,
    deleting: impl Fn(&str) -> bool,
    now: i64,
) -> rusqlite::Result<Vec<i64>> {
    members::refuse_other_shapes(source)?;

    let tx = crate::store::write_transaction(conn)?;
    let had: HashMap<String, Mirror> = mirrors(&tx, source)?
        .into_iter()
        .filter_map(|mirror| Some((mirror.remote.clone()?, mirror)))
        .collect();
    let named: HashSet<&str> = listed.iter().map(|(remote, _)| remote.as_str()).collect();

    let mut changed = Vec::new();
    for (remote, name) in listed {
        match had.get(remote) {
            // Asked only of a mirror it would rename: `held` names it as rewritten.
            Some(mirror) if mirror.name == *name || held(mirror.id) => {}

            Some(mirror) => {
                tx.execute(
                    "UPDATE playlists SET name = ?2, updated = ?3 WHERE id = ?1",
                    params![mirror.id, name, now],
                )?;
                changed.push(mirror.id);
            }

            None if deleting(remote) => {}

            None => {
                tx.execute(
                    "INSERT INTO playlists (name, created, updated, source, remote)
                     VALUES (?1, ?2, ?2, ?3, ?4)",
                    params![name, now, source, remote],
                )?;
                changed.push(tx.last_insert_rowid());
            }
        }
    }

    for mirror in had.values() {
        if named.contains(mirror.remote.as_deref().unwrap_or_default()) || held(mirror.id) {
            continue;
        }

        delete(&tx, mirror.id)?;
        changed.push(mirror.id);
    }

    tx.commit()?;

    Ok(changed)
}

/// The mirrors that wait on an answer to a create rox no longer has queued: one whose answer
/// was lost, or one left by a quit. Each is deleted, and a create the service did make comes
/// back with the next listing. Returns their ids.
pub fn drop_unmade(
    conn: &mut Connection,
    source: &str,
    making: impl Fn(i64) -> bool,
) -> rusqlite::Result<Vec<i64>> {
    let tx = crate::store::write_transaction(conn)?;
    let unmade: Vec<i64> = mirrors(&tx, source)?
        .into_iter()
        .filter(|mirror| mirror.remote.is_none() && !making(mirror.id))
        .map(|mirror| mirror.id)
        .collect();

    for &id in &unmade {
        delete(&tx, id)?;
    }
    tx.commit()?;

    Ok(unmade)
}

fn delete(conn: &Connection, playlist_id: i64) -> rusqlite::Result<()> {
    conn.execute(
        "DELETE FROM playlist_tracks WHERE playlist_id = ?1",
        [playlist_id],
    )?;
    conn.execute("DELETE FROM playlists WHERE id = ?1", [playlist_id])?;

    Ok(())
}

/// Whether a read of `tracks` would change the playlist's entries.
pub fn differs(
    conn: &Connection,
    playlist_id: i64,
    tracks: &[PluginTrack],
) -> rusqlite::Result<bool> {
    let held = items(conn, playlist_id)?;
    Ok(!held
        .iter()
        .map(String::as_str)
        .eq(tracks.iter().map(|track| track.key.as_str())))
}

/// What a read of a playlist returned.
pub struct Read<'a> {
    pub tracks: &'a [PluginTrack],
    pub token: &'a str,
    /// The read reached the end of the playlist.
    pub whole: bool,
}

/// Writes what a read of the playlist returned: each track a picked row, the entries in the
/// order sent, the token, and whether it was whole. Entries that already match keep their rows.
/// A `held` playlist is left alone; it's asked whether the read would rewrite the entries. A
/// whole read takes the place of any edit rox held, so it clears `unsent`. Returns whether the
/// entries changed or the playlist became whole or stopped being so, either of which changes
/// what the panel offers.
pub fn set_entries(
    conn: &mut Connection,
    source: &str,
    playlist_id: i64,
    read: &Read,
    held: impl Fn(i64, bool) -> bool,
) -> rusqlite::Result<bool> {
    members::refuse_other_shapes(source)?;

    let tx = crate::store::write_transaction(conn)?;
    let was_whole: Option<bool> = tx
        .query_row(
            "SELECT whole FROM playlists WHERE id = ?1 AND source = ?2",
            params![playlist_id, source],
            |row| row.get(0),
        )
        .optional()?;
    let Some(was_whole) = was_whole else {
        return Ok(false);
    };

    let same = !differs(&tx, playlist_id, read.tracks)?;
    if held(playlist_id, !same) {
        return Ok(false);
    }

    // The reattach passes walk every listen and member in the library, the larger part of this
    // transaction, and only a row this read made can give a dangling entry its track back.
    let rows = |tx: &rusqlite::Transaction| -> rusqlite::Result<i64> {
        tx.query_row(
            "SELECT COUNT(*) FROM tracks WHERE source = ?1",
            [source],
            |row| row.get(0),
        )
    };
    let had = rows(&tx)?;
    members::upsert(&tx, source, read.tracks)?;
    members::hold(&tx, source, members::PICKED, read.tracks)?;
    if rows(&tx)? != had {
        playlists::reattach(&tx)?;
        listens::reattach(&tx)?;
        bookmarks::reattach(&tx)?;
    }

    if !same {
        tx.execute(
            "DELETE FROM playlist_tracks WHERE playlist_id = ?1",
            [playlist_id],
        )?;

        let mut insert = tx.prepare_cached(
            "INSERT INTO playlist_tracks
                (playlist_id, track_id, position, title, artist, album, path, source)
             SELECT ?1, t.id, ?2, t.title, t.artist, t.album, t.path, t.source
               FROM tracks t WHERE t.source = ?3 AND t.path = ?4 AND t.sub = 0",
        )?;
        for (position, track) in read.tracks.iter().enumerate() {
            insert.execute(params![playlist_id, position as i64, source, track.key])?;
        }
    }

    tx.execute(
        "UPDATE playlists
            SET token = ?2, whole = ?3, unsent = CASE WHEN ?3 THEN 0 ELSE unsent END
          WHERE id = ?1",
        params![playlist_id, read.token, read.whole],
    )?;
    tx.commit()?;

    Ok(!same || was_whole != read.whole)
}

/// The playlist's entries as its source's keys, in order, each the key it was added with. A
/// plugin's key never changes, and the track row it pointed at may be gone and its id taken by
/// another, so the row isn't asked. An entry from another source is left out.
pub fn items(conn: &Connection, playlist_id: i64) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare_cached(
        "SELECT m.path FROM playlist_tracks m
           JOIN playlists p ON p.id = m.playlist_id
          WHERE m.playlist_id = ?1 AND m.source = p.source AND m.path <> ''
          ORDER BY m.position, m.id",
    )?;
    let rows = stmt.query_map([playlist_id], |row| row.get(0))?;

    rows.collect()
}

/// Deletes every mirror of the source from rox, never from the service.
pub fn clear(conn: &Connection, source: &str) -> rusqlite::Result<usize> {
    conn.execute(
        "DELETE FROM playlist_tracks
          WHERE playlist_id IN (SELECT id FROM playlists WHERE source = ?1)",
        [source],
    )?;

    conn.execute("DELETE FROM playlists WHERE source = ?1", [source])
}

pub fn clear_source(conn: &mut Connection, source: &str) -> rusqlite::Result<usize> {
    let tx = crate::store::write_transaction(conn)?;
    let cleared = clear(&tx, source)?;
    tx.commit()?;

    Ok(cleared)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store;

    const DEMO: &str = "plugin:demo";

    fn library() -> (tempfile::TempDir, Connection) {
        let tmp = tempfile::tempdir().unwrap();
        let conn = store::open(&tmp.path().join("library.db")).unwrap();
        store::init_schema(&conn).unwrap();

        (tmp, conn)
    }

    fn tracks(keys: &[&str]) -> Vec<PluginTrack> {
        keys.iter()
            .map(|key| PluginTrack {
                key: key.to_string(),
                title: key.to_uppercase(),
                ..Default::default()
            })
            .collect()
    }

    fn listed(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(remote, name)| (remote.to_string(), name.to_string()))
            .collect()
    }

    fn id_of(conn: &Connection, remote: &str) -> i64 {
        conn.query_row(
            "SELECT id FROM playlists WHERE source = ?1 AND remote = ?2",
            params![DEMO, remote],
            |row| row.get(0),
        )
        .unwrap()
    }

    fn take_listing(
        conn: &mut Connection,
        listed: &[(String, String)],
        held: &HashSet<i64>,
    ) -> rusqlite::Result<bool> {
        put_listed(conn, DEMO, listed, |id| held.contains(&id), |_| false, 1)
            .map(|changed| !changed.is_empty())
    }

    fn read_into(
        conn: &mut Connection,
        source: &str,
        playlist_id: i64,
        tracks: &[PluginTrack],
        token: &str,
    ) -> rusqlite::Result<bool> {
        let read = Read {
            tracks,
            token,
            whole: true,
        };
        set_entries(conn, source, playlist_id, &read, |_, _| false)
    }

    fn whole_and_unsent(conn: &Connection, playlist_id: i64) -> (bool, bool) {
        conn.query_row(
            "SELECT whole, unsent FROM playlists WHERE id = ?1",
            [playlist_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap()
    }

    #[test]
    fn a_listing_makes_renames_and_drops_mirrors_and_leaves_rox_own_alone() {
        let (_tmp, mut conn) = library();
        let own = playlists::create(&conn, "Mine", 1).unwrap();
        let none = HashSet::new();

        let first = listed(&[("p1", "Road Trip"), ("p2", "Gym")]);
        assert!(take_listing(&mut conn, &first, &none).unwrap());
        assert!(!take_listing(&mut conn, &first, &none).unwrap());

        let second = listed(&[("p1", "Long Road Trip"), ("p3", "New")]);
        assert!(take_listing(&mut conn, &second, &none).unwrap());

        let names: Vec<(Option<String>, String)> = mirrors(&conn, DEMO)
            .unwrap()
            .into_iter()
            .map(|mirror| (mirror.remote, mirror.name))
            .collect();
        assert_eq!(
            names,
            [
                (Some("p1".into()), "Long Road Trip".into()),
                (Some("p3".into()), "New".into())
            ]
        );

        assert_eq!(owner(&conn, own).unwrap(), None);
        assert_eq!(
            owner(&conn, id_of(&conn, "p1")).unwrap().as_deref(),
            Some(DEMO)
        );
        assert!(playlists::list(&conn).unwrap().iter().any(|p| p.id == own));
    }

    #[test]
    fn a_listing_leaves_a_held_mirror_and_one_still_being_made() {
        let (_tmp, mut conn) = library();
        let none = HashSet::new();
        take_listing(&mut conn, &listed(&[("p1", "A"), ("p2", "B")]), &none).unwrap();
        let making = create(&conn, DEMO, "Being Made", 2).unwrap();

        let held = HashSet::from([id_of(&conn, "p1")]);
        take_listing(&mut conn, &listed(&[("p2", "B")]), &held).unwrap();
        take_listing(&mut conn, &[], &held).unwrap();

        let left: Vec<i64> = mirrors(&conn, DEMO).unwrap().iter().map(|m| m.id).collect();
        assert_eq!(left, [id_of(&conn, "p1"), making]);
    }

    #[test]
    fn entries_are_picked_rows_in_the_order_sent() {
        let (_tmp, mut conn) = library();
        take_listing(&mut conn, &listed(&[("p1", "A")]), &HashSet::new()).unwrap();
        let p1 = id_of(&conn, "p1");

        assert!(read_into(&mut conn, DEMO, p1, &tracks(&["b", "a", "b"]), "t1").unwrap());
        assert_eq!(items(&conn, p1).unwrap(), ["b", "a", "b"]);

        let members: Vec<i64> = playlists::tracks(&conn, p1)
            .unwrap()
            .iter()
            .map(|t| t.member_id)
            .collect();
        assert!(
            !read_into(&mut conn, DEMO, p1, &tracks(&["b", "a", "b"]), "t2").unwrap(),
            "the same entries keep their rows"
        );
        let kept: Vec<i64> = playlists::tracks(&conn, p1)
            .unwrap()
            .iter()
            .map(|t| t.member_id)
            .collect();
        assert_eq!(members, kept);

        assert!(read_into(&mut conn, DEMO, p1, &tracks(&["a"]), "t3").unwrap());
        assert_eq!(items(&conn, p1).unwrap(), ["a"]);
        assert_eq!(mirrors(&conn, DEMO).unwrap()[0].token, "t3");

        let picked = members::picked_only_ids(&conn).unwrap();
        assert_eq!(
            picked.len(),
            2,
            "both tracks stay out of the library's views"
        );
    }

    #[test]
    fn entries_never_land_in_rox_own_playlist_or_another_sources() {
        let (_tmp, mut conn) = library();
        let own = playlists::create(&conn, "Mine", 1).unwrap();

        assert!(!read_into(&mut conn, DEMO, own, &tracks(&["a"]), "t").unwrap());
        assert!(playlists::tracks(&conn, own).unwrap().is_empty());
        assert!(read_into(&mut conn, crate::cue::LOCAL, own, &[], "t").is_err());
    }

    #[test]
    fn a_picked_track_in_a_mirror_outlives_the_pick_expiry() {
        let (_tmp, mut conn) = library();
        take_listing(&mut conn, &listed(&[("p1", "A")]), &HashSet::new()).unwrap();
        let p1 = id_of(&conn, "p1");
        read_into(&mut conn, DEMO, p1, &tracks(&["a"]), "t").unwrap();
        members::pick(&mut conn, DEMO, &tracks(&["loose"])).unwrap();
        conn.execute("UPDATE tracks SET mtime = 0", []).unwrap();

        let expired = members::expire_picks(&mut conn, 100, &HashSet::new()).unwrap();

        assert_eq!(expired, 1, "only the pick no mirror holds");
        assert_eq!(items(&conn, p1).unwrap(), ["a"]);
    }

    #[test]
    fn removing_the_source_deletes_its_mirrors_only() {
        let (_tmp, mut conn) = library();
        let own = playlists::create(&conn, "Mine", 1).unwrap();
        take_listing(&mut conn, &listed(&[("p1", "A")]), &HashSet::new()).unwrap();
        let p1 = id_of(&conn, "p1");
        read_into(&mut conn, DEMO, p1, &tracks(&["a"]), "t").unwrap();

        members::remove_source(&mut conn, DEMO).unwrap();

        assert!(mirrors(&conn, DEMO).unwrap().is_empty());
        let left: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM playlist_tracks WHERE playlist_id = ?1",
                [p1],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(left, 0);
        assert!(playlists::list(&conn).unwrap().iter().any(|p| p.id == own));
    }

    #[test]
    fn a_dangling_mirror_entry_keeps_its_key_and_never_relinks_to_a_local_file() {
        let (_tmp, mut conn) = library();
        take_listing(&mut conn, &listed(&[("p1", "A")]), &HashSet::new()).unwrap();
        let p1 = id_of(&conn, "p1");
        read_into(&mut conn, DEMO, p1, &tracks(&["a"]), "t").unwrap();

        let file = PluginTrack {
            key: "/m/a.mp3".into(),
            title: "A".into(),
            ..Default::default()
        };
        store::insert_batch(&mut conn, &[members::row_for(&file, 0)]).unwrap();
        conn.execute(
            "UPDATE playlist_tracks SET artist = '', album = '' WHERE playlist_id = ?1",
            [p1],
        )
        .unwrap();

        members::remove_track(&mut conn, DEMO, "a").unwrap();

        assert_eq!(items(&conn, p1).unwrap(), ["a"]);
        let source: String = conn
            .query_row(
                "SELECT COALESCE(t.source, '') FROM playlist_tracks m
                   LEFT JOIN tracks t ON t.id = m.track_id WHERE m.playlist_id = ?1",
                [p1],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(source, "", "still dangling, not the local file");
    }

    #[test]
    fn a_made_playlist_takes_its_id_once_answered() {
        let (_tmp, conn) = library();
        let id = create(&conn, DEMO, "New", 1).unwrap();
        assert_eq!(remote(&conn, id).unwrap(), None);

        assert_eq!(set_remote(&conn, "plugin:other", id, "p6").unwrap(), 0);
        set_remote(&conn, DEMO, id, "p7").unwrap();
        assert_eq!(remote(&conn, id).unwrap().as_deref(), Some("p7"));
        assert_eq!(
            set_remote(&conn, DEMO, id, "p9").unwrap(),
            0,
            "an id once given stays"
        );

        let own = playlists::create(&conn, "Mine", 1).unwrap();
        assert_eq!(set_remote(&conn, DEMO, own, "p8").unwrap(), 0);
    }

    #[test]
    fn a_listed_mirror_is_unread_until_a_read_reaches_its_end() {
        let (_tmp, mut conn) = library();
        take_listing(&mut conn, &listed(&[("p1", "A")]), &HashSet::new()).unwrap();
        let p1 = id_of(&conn, "p1");
        assert_eq!(state(&conn, p1).unwrap().map(|s| s.whole), Some(false));

        let part = Read {
            tracks: &tracks(&["a", "b"]),
            token: "",
            whole: false,
        };
        set_entries(&mut conn, DEMO, p1, &part, |_, _| false).unwrap();
        let state_after_part = state(&conn, p1).unwrap().unwrap();
        assert!(
            !state_after_part.whole,
            "a read cut short is not the playlist"
        );
        assert_eq!(state_after_part.len, 2);

        read_into(&mut conn, DEMO, p1, &tracks(&["a"]), "t").unwrap();
        assert!(state(&conn, p1).unwrap().unwrap().whole);

        let own = playlists::create(&conn, "Mine", 1).unwrap();
        assert_eq!(state(&conn, own).unwrap(), None);
    }

    #[test]
    fn a_read_leaves_a_held_playlist_as_rox_has_it() {
        let (_tmp, mut conn) = library();
        take_listing(&mut conn, &listed(&[("p1", "A")]), &HashSet::new()).unwrap();
        let p1 = id_of(&conn, "p1");
        read_into(&mut conn, DEMO, p1, &tracks(&["a"]), "t1").unwrap();

        let read = Read {
            tracks: &tracks(&["z"]),
            token: "t2",
            whole: true,
        };
        assert!(!set_entries(&mut conn, DEMO, p1, &read, |id, _| id == p1).unwrap());

        assert_eq!(items(&conn, p1).unwrap(), ["a"]);
        assert_eq!(mirrors(&conn, DEMO).unwrap()[0].token, "t1");
    }

    #[test]
    fn a_whole_read_or_the_last_confirm_clears_the_unsent_mark() {
        let (_tmp, mut conn) = library();
        take_listing(&mut conn, &listed(&[("p1", "A")]), &HashSet::new()).unwrap();
        let p1 = id_of(&conn, "p1");
        let own = playlists::create(&conn, "Mine", 1).unwrap();

        mark_unsent(&conn, &[p1, own]).unwrap();
        assert_eq!(whole_and_unsent(&conn, p1), (false, true));
        assert_eq!(
            whole_and_unsent(&conn, own),
            (false, false),
            "rox's own never"
        );

        confirm(&mut conn, p1, |_| true).unwrap();
        assert!(whole_and_unsent(&conn, p1).1, "another edit is still out");
        confirm(&mut conn, p1, |_| false).unwrap();
        assert!(!whole_and_unsent(&conn, p1).1);

        mark_unsent(&conn, &[p1]).unwrap();
        read_into(&mut conn, DEMO, p1, &tracks(&["a"]), "t").unwrap();
        assert_eq!(whole_and_unsent(&conn, p1), (true, false));
    }

    #[test]
    fn a_listing_never_makes_again_a_playlist_rox_is_deleting() {
        let (_tmp, mut conn) = library();
        let listed = listed(&[("p1", "A"), ("p2", "B")]);

        put_listed(
            &mut conn,
            DEMO,
            &listed,
            |_| false,
            |remote| remote == "p2",
            1,
        )
        .unwrap();

        let remotes: Vec<Option<String>> = mirrors(&conn, DEMO)
            .unwrap()
            .into_iter()
            .map(|mirror| mirror.remote)
            .collect();
        assert_eq!(remotes, [Some("p1".to_string())]);
    }

    #[test]
    fn a_made_playlist_with_no_create_waiting_is_dropped() {
        let (_tmp, mut conn) = library();
        take_listing(&mut conn, &listed(&[("p1", "A")]), &HashSet::new()).unwrap();
        let waiting = create(&conn, DEMO, "Waiting", 1).unwrap();
        let orphan = create(&conn, DEMO, "Orphan", 1).unwrap();
        playlists::add(&mut conn, orphan, &[], 1).unwrap();

        let dropped = drop_unmade(&mut conn, DEMO, |id| id == waiting).unwrap();

        assert_eq!(dropped, [orphan]);
        let left: Vec<i64> = mirrors(&conn, DEMO).unwrap().iter().map(|m| m.id).collect();
        assert_eq!(left, [id_of(&conn, "p1"), waiting]);
    }

    #[test]
    fn a_read_that_makes_a_playlist_whole_says_so_with_the_same_entries() {
        let (_tmp, mut conn) = library();
        take_listing(&mut conn, &listed(&[("p1", "Empty")]), &HashSet::new()).unwrap();
        let p1 = id_of(&conn, "p1");

        assert!(
            read_into(&mut conn, DEMO, p1, &[], "t").unwrap(),
            "the panel learns it takes edits"
        );
        assert!(!read_into(&mut conn, DEMO, p1, &[], "t").unwrap());
    }

    #[test]
    fn a_failed_edit_keeps_its_mark_past_a_later_confirm() {
        let (_tmp, mut conn) = library();
        take_listing(&mut conn, &listed(&[("p1", "A")]), &HashSet::new()).unwrap();
        let p1 = id_of(&conn, "p1");

        mark_failed(&conn, p1).unwrap();
        mark_unsent(&conn, &[p1]).unwrap();
        confirm(&mut conn, p1, |_| false).unwrap();

        let mirror = mirror(&conn, DEMO, p1).unwrap().unwrap();
        assert!(mirror.unsent && mirror.failed);

        read_into(&mut conn, DEMO, p1, &tracks(&["a"]), "t").unwrap();
        let mirror = mirror_after(&conn, p1);
        assert!(!mirror.unsent && !mirror.failed, "a whole read settles it");
    }

    fn mirror_after(conn: &Connection, playlist_id: i64) -> Mirror {
        mirror(conn, DEMO, playlist_id).unwrap().unwrap()
    }

    #[test]
    fn a_listing_asks_held_only_of_a_mirror_it_would_change() {
        let (_tmp, mut conn) = library();
        let first = listed(&[("p1", "A"), ("p2", "B")]);
        take_listing(&mut conn, &first, &HashSet::new()).unwrap();

        let asked = std::cell::RefCell::new(Vec::new());
        let held = |id| {
            asked.borrow_mut().push(id);
            false
        };
        put_listed(&mut conn, DEMO, &first, held, |_| false, 2).unwrap();
        assert!(
            asked.borrow().is_empty(),
            "nothing changed, so no undo goes"
        );

        let renamed = listed(&[("p1", "A2"), ("p2", "B")]);
        put_listed(&mut conn, DEMO, &renamed, held, |_| false, 3).unwrap();
        assert_eq!(*asked.borrow(), [id_of(&conn, "p1")]);
    }

    #[test]
    fn a_track_a_mirror_holds_outlives_its_collection_and_keeps_its_key() {
        let (_tmp, mut conn) = library();
        take_listing(&mut conn, &listed(&[("p1", "A")]), &HashSet::new()).unwrap();
        let p1 = id_of(&conn, "p1");
        read_into(&mut conn, DEMO, p1, &[], "t").unwrap();

        // rox adds a track from a kept collection, so no pick holds it, then the collection
        // drops it.
        members::set_collection(&mut conn, DEMO, "c1", &tracks(&["x", "a"])).unwrap();
        let a: i64 = conn
            .query_row("SELECT id FROM tracks WHERE path = 'a'", [], |row| {
                row.get(0)
            })
            .unwrap();
        playlists::add(&mut conn, p1, &[a], 2).unwrap();
        members::set_collection(&mut conn, DEMO, "c1", &tracks(&["x"])).unwrap();

        let kept: i64 = conn
            .query_row("SELECT COUNT(*) FROM tracks WHERE id = ?1", [a], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(kept, 1, "the row the mirror holds stays");
        assert!(
            members::picked_only_ids(&conn).unwrap().contains(&a),
            "and the library's own views leave it out"
        );

        // Were its id handed to another track, the mirror still sends the key it added.
        conn.execute(
            "UPDATE playlist_tracks SET track_id = ?2 WHERE playlist_id = ?1",
            params![p1, a + 100],
        )
        .unwrap();
        assert_eq!(items(&conn, p1).unwrap(), ["a"]);
    }

    #[test]
    fn a_read_that_makes_a_dangling_entrys_row_again_relinks_it() {
        let (_tmp, mut conn) = library();
        take_listing(&mut conn, &listed(&[("p1", "A")]), &HashSet::new()).unwrap();
        let p1 = id_of(&conn, "p1");
        read_into(&mut conn, DEMO, p1, &tracks(&["a"]), "t1").unwrap();
        members::remove_track(&mut conn, DEMO, "a").unwrap();

        assert!(!read_into(&mut conn, DEMO, p1, &tracks(&["a"]), "t2").unwrap());

        let linked: String = conn
            .query_row(
                "SELECT COALESCE(t.path, '') FROM playlist_tracks m
                   LEFT JOIN tracks t ON t.id = m.track_id WHERE m.playlist_id = ?1",
                [p1],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(linked, "a");
    }
}
