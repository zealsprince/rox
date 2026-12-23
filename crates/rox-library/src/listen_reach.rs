//! How far listening reaches into the local library: what's never been played, what's been
//! played once, and the albums gone quiet.

use rusqlite::Connection;

/// The local library against its listening.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reach {
    pub tracks: u64,
    /// Tracks with at least one listen.
    pub played: u64,
    pub once: u64,
    /// Albums heard before, and not since the cutoff.
    pub quiet_albums: u64,
}

/// Listens per local track, the tracks with none left out.
const PER_TRACK: &str = "WITH per AS (
         SELECT track_id, COUNT(*) AS n, MAX(played_at) AS last FROM listens GROUP BY track_id)";

/// `quiet_albums` counts the albums whose latest listen is before `cutoff`.
pub fn reach(conn: &Connection, cutoff: i64) -> rusqlite::Result<Reach> {
    let (tracks, played, once) = conn.query_row(
        &format!(
            "{PER_TRACK}
             SELECT COUNT(*), COUNT(per.track_id), COUNT(*) FILTER (WHERE per.n = 1)
               FROM tracks t LEFT JOIN per ON per.track_id = t.id
              WHERE t.source = 'local'"
        ),
        [],
        |row| {
            Ok((
                row.get::<_, i64>(0)? as u64,
                row.get::<_, i64>(1)? as u64,
                row.get::<_, i64>(2)? as u64,
            ))
        },
    )?;

    Ok(Reach {
        tracks,
        played,
        once,
        quiet_albums: quiet_albums(conn, cutoff)?.len() as u64,
    })
}

/// The local tracks heard exactly once, by id.
pub fn played_once(conn: &Connection) -> rusqlite::Result<Vec<i64>> {
    let mut stmt = conn.prepare_cached(&format!(
        "{PER_TRACK}
         SELECT t.id FROM tracks t JOIN per ON per.track_id = t.id
          WHERE t.source = 'local' AND per.n = 1
          ORDER BY t.id"
    ))?;
    let rows = stmt.query_map([], |row| row.get(0))?;
    rows.collect()
}

/// The local tracks with no listen, by id.
pub fn never_played(conn: &Connection) -> rusqlite::Result<Vec<i64>> {
    crate::listens::never_played_ids(conn)
}

/// The local albums, by name as an album row plays them, that were heard and haven't been
/// since `cutoff`. An album never heard at all is left out: its tracks are never played.
pub fn quiet_albums(conn: &Connection, cutoff: i64) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare_cached(&format!(
        "{PER_TRACK}
         SELECT t.album FROM tracks t LEFT JOIN per ON per.track_id = t.id
          WHERE t.source = 'local' AND t.album <> ''
          GROUP BY t.album
         HAVING MAX(per.last) < ?1
          ORDER BY t.album"
    ))?;
    let rows = stmt.query_map([cutoff], |row| row.get(0))?;
    rows.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::listens::{self, Listen};

    const NOW: i64 = 1_765_000_800;
    const YEAR: i64 = 365 * 86_400;

    fn library() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::store::init_schema(&conn).unwrap();
        conn
    }

    fn track(conn: &Connection, source: &str, path: &str, album: &str) -> i64 {
        conn.execute(
            "INSERT INTO tracks (source, path, title, artist, album, genre, year, track_no,
                                 duration_ms, size, mtime)
             VALUES (?1, ?2, ?2, 'A', ?3, 'G', 0, 0, 180000, 0, 0)",
            rusqlite::params![source, path, album],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    fn listen(conn: &Connection, track_id: i64, played_at: i64) {
        listens::append(
            conn,
            &Listen {
                track_id,
                played_at,
                title: "T".into(),
                artist: "A".into(),
                album: "B".into(),
                genre: "G".into(),
                path: String::new(),
            },
        )
        .unwrap();
    }

    #[test]
    fn the_library_splits_into_unheard_once_and_more() {
        let conn = library();
        let never = track(&conn, "local", "/m/1.flac", "Fresh");
        let once = track(&conn, "local", "/m/2.flac", "Old");
        let twice = track(&conn, "local", "/m/3.flac", "Old");
        let remote = track(&conn, "radio", "https://host/a", "");
        listen(&conn, once, NOW - 2 * YEAR);
        listen(&conn, twice, NOW - 2 * YEAR);
        listen(&conn, twice, NOW - 3 * YEAR);
        listen(&conn, remote, NOW);

        assert_eq!(
            reach(&conn, NOW - YEAR).unwrap(),
            Reach {
                tracks: 3,
                played: 2,
                once: 1,
                quiet_albums: 1,
            },
            "another source's track is no part of the library"
        );
        assert_eq!(never_played(&conn).unwrap(), [never]);
        assert_eq!(played_once(&conn).unwrap(), [once]);
    }

    #[test]
    fn an_album_heard_this_year_or_never_is_not_quiet() {
        let conn = library();
        let old = track(&conn, "local", "/m/1.flac", "Old");
        let mixed = track(&conn, "local", "/m/2.flac", "Mixed");
        let mixed_recent = track(&conn, "local", "/m/3.flac", "Mixed");
        track(&conn, "local", "/m/4.flac", "Fresh");
        listen(&conn, old, NOW - 2 * YEAR);
        listen(&conn, mixed, NOW - 2 * YEAR);
        listen(&conn, mixed_recent, NOW - 10);

        assert_eq!(quiet_albums(&conn, NOW - YEAR).unwrap(), ["Old"]);
    }
}
