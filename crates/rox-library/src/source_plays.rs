//! What a source's own service counts for its tracks: how often each was played and when last.
//! A figure a row holds here stands in for rox's own listens in the library's Plays and Last
//! Played. History and the stats read rox's listens alone.

use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params};

use crate::listens::{self, Played};

pub(crate) const SCHEMA: &str = "CREATE TABLE source_plays (
            source      TEXT NOT NULL,
            path        TEXT NOT NULL,
            plays       INTEGER,
            last_played INTEGER,
            PRIMARY KEY (source, path)
        );";

/// What a source says of one track. `None` is a figure it doesn't keep, and rox's own stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counted {
    pub plays: Option<u32>,
    /// Unix seconds, 0 for never. A row holding NULL here reads rox's own last listen.
    pub last_played: Option<i64>,
}

impl Counted {
    pub fn is_unknown(&self) -> bool {
        self.plays.is_none() && self.last_played.is_none()
    }

    /// No plays and no last play is a service with nothing on the track, so rox's own listens
    /// show. Taking it as "never played" would hide them for a service that never hears rox's
    /// plays.
    fn is_nothing(&self) -> bool {
        self.plays == Some(0) && self.last_played.unwrap_or(0) == 0
    }

    /// A time a little ahead is the service's clock running fast, and reads as the present. One
    /// further out is no figure at all.
    fn taken_in(self, now: i64) -> Counted {
        let last_played = self.last_played.and_then(|at| match at {
            at if at <= now => Some(at),
            at if at <= now.saturating_add(SKEW) => Some(now),
            _ => None,
        });

        Counted {
            last_played,
            ..self
        }
    }
}

/// How far ahead of rox's clock a service's last play may be before it's thrown out.
const SKEW: i64 = 24 * 60 * 60;

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64)
}

/// Takes the source's word for each key that has a row. A figure left out keeps what was held,
/// and no plays with no last play drops what was held. Returns how many rows changed.
pub fn set(
    conn: &mut Connection,
    source: &str,
    counted: &[(String, Counted)],
) -> rusqlite::Result<usize> {
    crate::members::refuse_other_shapes(source)?;

    let tx = crate::store::write_transaction(conn)?;
    let changed = keep(&tx, source, counted)?;
    tx.commit()?;

    Ok(changed)
}

pub(crate) fn keep(
    conn: &Connection,
    source: &str,
    counted: &[(String, Counted)],
) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(
        "INSERT INTO source_plays (source, path, plays, last_played)
         SELECT ?1, ?2, ?3, ?4 WHERE EXISTS
             (SELECT 1 FROM tracks WHERE source = ?1 AND path = ?2 AND sub = 0)
         ON CONFLICT (source, path) DO UPDATE
            SET plays = COALESCE(excluded.plays, plays),
                last_played = COALESCE(excluded.last_played, last_played)
          WHERE plays IS NOT COALESCE(excluded.plays, plays)
             OR last_played IS NOT COALESCE(excluded.last_played, last_played)",
    )?;

    let mut forget =
        conn.prepare_cached("DELETE FROM source_plays WHERE source = ?1 AND path = ?2")?;

    let now = unix_now();
    let mut changed = 0;
    for (key, counted) in counted.iter() {
        let counted = counted.taken_in(now);
        if counted.is_unknown() {
            continue;
        }

        if counted.is_nothing() {
            changed += forget.execute(params![source, key])?;
            continue;
        }

        changed += stmt.execute(params![source, key, counted.plays, counted.last_played])?;
    }

    Ok(changed)
}

/// Counts a play rox made on every row of the listened track's link group that a source counts
/// for, so the figure moves before the source is asked again. The source's next word replaces it.
pub fn bump(conn: &Connection, track_id: i64, played_at: i64) -> rusqlite::Result<usize> {
    let mut stmt = conn.prepare_cached(
        "UPDATE source_plays
            SET plays = MIN(plays + 1, ?3), last_played = MAX(last_played, ?2)
          WHERE (source, path) = (SELECT source, path FROM tracks WHERE id = ?1 AND sub = 0)",
    )?;

    let mut changed = 0;
    for id in crate::links::members(conn, track_id)? {
        changed += stmt.execute(params![id, played_at, u32::MAX])?;
    }

    Ok(changed)
}

pub fn clear(conn: &Connection, source: &str) -> rusqlite::Result<usize> {
    conn.execute("DELETE FROM source_plays WHERE source = ?1", [source])
}

pub(crate) fn drop_stale(conn: &Connection, source: &str) -> rusqlite::Result<()> {
    conn.execute(
        "DELETE FROM source_plays WHERE source = ?1
           AND NOT EXISTS (SELECT 1 FROM tracks t
                            WHERE t.source = ?1 AND t.path = source_plays.path)",
        [source],
    )?;

    Ok(())
}

/// A stored figure is read wide and clamped, so a row out of range can't fail a library load.
fn read(row: &rusqlite::Row, plays: usize, last_played: usize) -> rusqlite::Result<Counted> {
    let plays: Option<i64> = row.get(plays)?;

    Ok(Counted {
        plays: plays.map(|n| n.clamp(0, u32::MAX as i64) as u32),
        last_played: row.get::<_, Option<i64>>(last_played)?.map(|at| at.max(0)),
    })
}

fn held(conn: &Connection) -> rusqlite::Result<Vec<(i64, Counted)>> {
    let mut stmt = conn.prepare_cached(
        "SELECT t.id, p.plays, p.last_played FROM source_plays p
           JOIN tracks t ON t.source = p.source AND t.path = p.path AND t.sub = 0",
    )?;
    let rows = stmt.query_map([], |row| Ok((row.get(0)?, read(row, 1, 2)?)))?;

    rows.collect()
}

/// Puts each source's count over rox's own, by track id.
pub fn overlay_counts(conn: &Connection, counts: &mut HashMap<i64, u32>) -> rusqlite::Result<()> {
    overlay(conn, Some(counts), None)
}

/// Puts each source's last play over rox's own, by track id.
pub fn overlay_last_played(
    conn: &Connection,
    last: &mut HashMap<i64, i64>,
) -> rusqlite::Result<()> {
    overlay(conn, None, Some(last))
}

/// Both overlays from one read of the table.
pub fn overlay_both(
    conn: &Connection,
    counts: &mut HashMap<i64, u32>,
    last: &mut HashMap<i64, i64>,
) -> rusqlite::Result<()> {
    overlay(conn, Some(counts), Some(last))
}

fn overlay(
    conn: &Connection,
    mut counts: Option<&mut HashMap<i64, u32>>,
    mut last: Option<&mut HashMap<i64, i64>>,
) -> rusqlite::Result<()> {
    for (id, counted) in held(conn)? {
        if let (Some(counts), Some(plays)) = (counts.as_deref_mut(), counted.plays) {
            counts.insert(id, plays);
        }
        if let (Some(last), Some(at)) = (last.as_deref_mut(), counted.last_played) {
            last.insert(id, at);
        }
    }

    Ok(())
}

/// One track's figures with the source's over them, or `None` when it has never been played by
/// either count.
pub(crate) fn over(
    conn: &Connection,
    id: i64,
    own: Option<Played>,
) -> rusqlite::Result<Option<Played>> {
    let mut stmt = conn.prepare_cached(
        "SELECT p.plays, p.last_played FROM source_plays p
           JOIN tracks t ON t.source = p.source AND t.path = p.path AND t.sub = 0
          WHERE t.id = ?1",
    )?;
    let counted = stmt.query_row([id], |row| read(row, 0, 1)).optional()?;

    let Some(counted) = counted else {
        return Ok(own);
    };

    let own = own.unwrap_or_default();
    let played = Played {
        count: counted.plays.unwrap_or(own.count),
        last: counted.last_played.map_or(own.last, listens::stamp),
    };

    Ok((played != Played::default()).then_some(played))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::members::{self, PluginTrack};
    use crate::store;

    const DEMO: &str = "plugin:demo";

    fn library(keys: &[&str]) -> (tempfile::TempDir, Connection) {
        let tmp = tempfile::tempdir().unwrap();
        let mut conn = store::open(&tmp.path().join("library.db")).unwrap();
        store::init_schema(&conn).unwrap();

        let rows: Vec<PluginTrack> = keys
            .iter()
            .map(|key| PluginTrack {
                key: key.to_string(),
                title: key.to_string(),
                ..Default::default()
            })
            .collect();
        members::pick(&mut conn, DEMO, &rows).unwrap();

        (tmp, conn)
    }

    fn id_of(conn: &Connection, key: &str) -> i64 {
        conn.query_row(
            "SELECT id FROM tracks WHERE source = ?1 AND path = ?2",
            params![DEMO, key],
            |row| row.get(0),
        )
        .unwrap()
    }

    fn counted(plays: Option<u32>, last_played: Option<i64>) -> Counted {
        Counted { plays, last_played }
    }

    #[test]
    fn a_sources_figures_go_over_rox_own_and_a_missing_one_leaves_them() {
        let (_tmp, mut conn) = library(&["a", "b", "c"]);
        let (a, b, c) = (id_of(&conn, "a"), id_of(&conn, "b"), id_of(&conn, "c"));

        let said = [
            ("a".to_string(), counted(Some(12), Some(500))),
            ("b".to_string(), counted(Some(0), None)),
            ("c".to_string(), counted(None, None)),
            ("gone".to_string(), counted(Some(9), Some(9))),
        ];
        assert_eq!(
            set(&mut conn, DEMO, &said).unwrap(),
            1,
            "b has no plays and no last play, c says nothing, gone has no row"
        );

        let mut counts = HashMap::from([(a, 3), (b, 3), (c, 3)]);
        overlay_counts(&conn, &mut counts).unwrap();
        assert_eq!((counts[&a], counts[&b], counts[&c]), (12, 3, 3));

        let mut last = HashMap::from([(a, 100), (b, 100), (c, 100)]);
        overlay_last_played(&conn, &mut last).unwrap();
        assert_eq!((last[&a], last[&b], last[&c]), (500, 100, 100));
    }

    #[test]
    fn a_second_word_moves_only_what_changed_and_keeps_what_it_leaves_out() {
        let (_tmp, mut conn) = library(&["a"]);
        let a = id_of(&conn, "a");

        let first = [("a".to_string(), counted(Some(12), Some(500)))];
        assert_eq!(set(&mut conn, DEMO, &first).unwrap(), 1);
        assert_eq!(set(&mut conn, DEMO, &first).unwrap(), 0);

        let fewer = [("a".to_string(), counted(Some(13), None))];
        assert_eq!(set(&mut conn, DEMO, &fewer).unwrap(), 1);

        let played = over(&conn, a, None).unwrap().unwrap();
        assert_eq!((played.count, played.last), (13, 500));
    }

    #[test]
    fn a_play_in_rox_moves_the_figures_a_source_keeps() {
        let (_tmp, mut conn) = library(&["a", "b", "c"]);
        let (a, b, c) = (id_of(&conn, "a"), id_of(&conn, "b"), id_of(&conn, "c"));

        let said = [
            ("a".to_string(), counted(Some(12), Some(500))),
            ("b".to_string(), counted(None, Some(500))),
        ];
        set(&mut conn, DEMO, &said).unwrap();

        assert_eq!(bump(&conn, a, 900).unwrap(), 1);
        assert_eq!(bump(&conn, b, 400).unwrap(), 1);
        assert_eq!(
            bump(&conn, c, 900).unwrap(),
            0,
            "the source counts nothing for c"
        );

        let a = over(&conn, a, None).unwrap().unwrap();
        assert_eq!((a.count, a.last), (13, 900));

        let own = Played { count: 2, last: 50 };
        let b = over(&conn, b, Some(own)).unwrap().unwrap();
        assert_eq!(
            (b.count, b.last),
            (2, 500),
            "an older play in rox leaves the later one"
        );

        assert_eq!(over(&conn, c, Some(own)).unwrap(), Some(own));
        assert_eq!(over(&conn, c, None).unwrap(), None);
    }

    #[test]
    fn a_source_with_no_plays_and_no_last_play_leaves_rox_own_figures() {
        let (_tmp, mut conn) = library(&["a", "b"]);
        let (a, b) = (id_of(&conn, "a"), id_of(&conn, "b"));
        let own = Played { count: 4, last: 50 };

        for nothing in [counted(Some(0), Some(0)), counted(Some(0), None)] {
            assert_eq!(
                set(&mut conn, DEMO, &[("a".to_string(), nothing)]).unwrap(),
                0
            );
            assert_eq!(over(&conn, a, Some(own)).unwrap(), Some(own));
            assert_eq!(over(&conn, a, None).unwrap(), None);
        }

        // A figure it held goes when the service has nothing on the track any more.
        let held = [("a".to_string(), counted(Some(9), Some(500)))];
        assert_eq!(set(&mut conn, DEMO, &held).unwrap(), 1);
        let nothing = [("a".to_string(), counted(Some(0), Some(0)))];
        assert_eq!(set(&mut conn, DEMO, &nothing).unwrap(), 1);
        assert_eq!(over(&conn, a, Some(own)).unwrap(), Some(own));

        // No plays with a last play is still the service's word.
        let dated = [("b".to_string(), counted(Some(0), Some(500)))];
        assert_eq!(set(&mut conn, DEMO, &dated).unwrap(), 1);
        let played = over(&conn, b, Some(own)).unwrap().unwrap();
        assert_eq!((played.count, played.last), (0, 500));
    }

    fn local_track(conn: &Connection, path: &str) -> i64 {
        conn.execute(
            "INSERT INTO tracks (path, title, artist, album_artist, album, genre, year,
                                 disc_no, track_no, duration_ms, codec, bitrate, sample_rate,
                                 bit_depth, size, mtime)
             VALUES (?1, 'a', 'Artist', 'Artist', 'Album', '', 2000,
                     0, 1, 125000, 'flac', 900, 44100, 16, 1, 1)",
            [path],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    fn listen(conn: &Connection, track_id: i64, played_at: i64) {
        let listen = listens::Listen {
            track_id,
            played_at,
            title: String::new(),
            artist: String::new(),
            album: String::new(),
            genre: String::new(),
            path: String::new(),
        };
        listens::append(conn, &listen).unwrap();
        bump(conn, track_id, played_at).unwrap();
    }

    fn stored_plays(conn: &Connection, key: &str) -> i64 {
        conn.query_row(
            "SELECT plays FROM source_plays WHERE source = ?1 AND path = ?2",
            params![DEMO, key],
            |row| row.get(0),
        )
        .unwrap()
    }

    /// Every reader of a track's plays, as (plays, last played) with 0 for never.
    fn read_everywhere(conn: &Connection, id: i64) -> [(u32, u32); 3] {
        let row = crate::track_row::by_ids(conn, &[id])
            .unwrap()
            .remove(&id)
            .unwrap();
        let stored = (row.plays, row.last_played.map_or(0, listens::stamp));

        let projection = crate::projection::Projection::load_serial(conn, false).unwrap();
        let at = projection.db_id.iter().position(|&row| row == id).unwrap();
        let projected = (
            projection.plays[at].load(std::sync::atomic::Ordering::Relaxed),
            projection.last_played[at].load(std::sync::atomic::Ordering::Relaxed),
        );

        let asked = crate::store::plays_for_ids(conn, &[id])
            .unwrap()
            .remove(&id)
            .map_or((0, 0), |played| (played.count, played.last));

        [stored, projected, asked]
    }

    #[test]
    fn every_reader_agrees_on_what_a_source_left_out_and_what_it_had_nothing_on() {
        let (_tmp, mut conn) = library(&["both", "plays", "zero", "none"]);
        let ids: Vec<i64> = ["both", "plays", "zero", "none"]
            .iter()
            .map(|key| id_of(&conn, key))
            .collect();
        for &id in &ids {
            listen(&conn, id, 300);
        }

        let said = [
            ("both".to_string(), counted(Some(12), Some(500))),
            ("plays".to_string(), counted(Some(7), None)),
            ("zero".to_string(), counted(Some(0), Some(0))),
        ];
        set(&mut conn, DEMO, &said).unwrap();

        let wanted = [(12, 500), (7, 300), (1, 300), (1, 300)];
        for (&id, wanted) in ids.iter().zip(wanted) {
            assert_eq!(read_everywhere(&conn, id), [wanted; 3], "track {id}");
        }
    }

    #[test]
    fn a_figure_at_the_limit_stays_there_and_the_library_still_loads() {
        let (_tmp, mut conn) = library(&["a"]);
        let a = id_of(&conn, "a");

        set(
            &mut conn,
            DEMO,
            &[("a".to_string(), counted(Some(u32::MAX), Some(10)))],
        )
        .unwrap();
        bump(&conn, a, 20).unwrap();
        assert_eq!(stored_plays(&conn, "a"), u32::MAX as i64);

        // A row written before the bump saturated holds more than a u32.
        conn.execute("UPDATE source_plays SET plays = ?1", [u32::MAX as i64 + 1])
            .unwrap();

        let projection = crate::projection::Projection::load_serial(&conn, false).unwrap();
        assert_eq!(
            projection.plays[0].load(std::sync::atomic::Ordering::Relaxed),
            u32::MAX
        );
        assert_eq!(over(&conn, a, None).unwrap().unwrap().count, u32::MAX);
        assert_eq!(
            crate::store::plays_for_ids(&conn, &[a]).unwrap()[&a].count,
            u32::MAX
        );
    }

    #[test]
    fn a_listen_on_a_linked_local_copy_moves_the_sources_figure() {
        let (_tmp, mut conn) = library(&["a"]);
        let plugin = id_of(&conn, "a");
        let local = local_track(&conn, "/m/a.flac");
        crate::links::link(&mut conn, &[plugin, local]).unwrap();

        set(
            &mut conn,
            DEMO,
            &[("a".to_string(), counted(Some(40), Some(100)))],
        )
        .unwrap();
        listen(&conn, local, 900);

        assert_eq!(stored_plays(&conn, "a"), 41);

        let mut counts = listens::counts(&conn).unwrap();
        let mut last = listens::last_played(&conn).unwrap();
        crate::links::fold_counts(&conn, &mut counts).unwrap();
        crate::links::fold_last_played(&conn, &mut last).unwrap();
        overlay_both(&conn, &mut counts, &mut last).unwrap();

        assert_eq!((counts[&plugin], last[&plugin]), (41, 900));
        assert_eq!(
            (counts[&local], last[&local]),
            (1, 900),
            "the local copy shows rox's own count"
        );
    }

    #[test]
    fn a_last_play_ahead_of_the_clock_is_held_at_the_present_or_dropped() {
        let (_tmp, mut conn) = library(&["near", "far"]);
        let now = unix_now();

        let said = [
            ("near".to_string(), counted(Some(1), Some(now + 3600))),
            ("far".to_string(), counted(Some(2), Some(now + 10 * SKEW))),
        ];
        set(&mut conn, DEMO, &said).unwrap();

        let held: HashMap<i64, Counted> = held(&conn).unwrap().into_iter().collect();
        let near = held[&id_of(&conn, "near")];
        let far = held[&id_of(&conn, "far")];

        assert!(near.last_played.unwrap() <= unix_now());
        assert!(near.last_played.unwrap() >= now);
        assert_eq!(
            far,
            counted(Some(2), None),
            "a time that far out is no figure"
        );
    }

    #[test]
    fn figures_go_with_their_rows_and_with_the_source() {
        let (_tmp, mut conn) = library(&["a", "b"]);
        let said = [
            ("a".to_string(), counted(Some(1), None)),
            ("b".to_string(), counted(Some(2), None)),
        ];
        set(&mut conn, DEMO, &said).unwrap();

        members::remove_track(&mut conn, DEMO, "a").unwrap();
        let left: Vec<String> = conn
            .prepare("SELECT path FROM source_plays")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(left, ["b"]);

        members::remove_source(&mut conn, DEMO).unwrap();
        let rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM source_plays", [], |row| row.get(0))
            .unwrap();
        assert_eq!(rows, 0);

        assert!(set(&mut conn, crate::cue::LOCAL, &said).is_err());
    }
}
