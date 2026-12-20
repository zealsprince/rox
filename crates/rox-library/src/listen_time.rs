//! Time listened, in milliseconds, per track per hour. Every second that played is filed here,
//! whether or not the play went on to count as a listen.
//!
//! Listens with no measured time are left out of the table: imported and estimated ones, and
//! rox's own from before the table existed. Those count at their track's length when read, so
//! clearing or pruning `listens` needs nothing done here.

use rusqlite::Connection;

pub(crate) const TABLE: &str = "listen_time_hourly";

/// No foreign key and a snapshot of the tags, like `listens`, so time outlives its track. No
/// unique key either: a relink can bring two rows onto the same track and hour, and readers sum.
/// `listen_time_since` holds one row, when the table began measuring.
pub(crate) const SCHEMA: &str = "CREATE TABLE listen_time_hourly (
            id           INTEGER PRIMARY KEY,
            hour         INTEGER NOT NULL,
            track_id     INTEGER NOT NULL,
            source       TEXT NOT NULL,
            path         TEXT NOT NULL,
            title        TEXT NOT NULL,
            artist       TEXT NOT NULL,
            album        TEXT NOT NULL,
            genre        TEXT NOT NULL,
            context      TEXT NOT NULL DEFAULT '',
            context_id   TEXT NOT NULL DEFAULT '',
            context_name TEXT NOT NULL DEFAULT '',
            ms           INTEGER NOT NULL
        );
        CREATE INDEX listen_time_hourly_hour ON listen_time_hourly (hour, track_id);
        CREATE TABLE listen_time_since (began INTEGER NOT NULL);
        INSERT INTO listen_time_since (began) VALUES (CAST(strftime('%s', 'now') AS INTEGER));";

pub const HOUR_SECS: i64 = 3_600;

/// The start of the UTC hour holding `unix`, in unix seconds.
pub fn hour_of(unix: i64) -> i64 {
    unix - unix.rem_euclid(HOUR_SECS)
}

/// What an entry was queued from, when that's a playlist. Anything else is `None`: a station's
/// time is its own track's, so it never takes a context.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Context {
    #[default]
    None,
    /// One of rox's own playlists, smart ones included, by `playlists.id`.
    Playlist { id: i64, name: String },
    /// A playlist on a source's service, by the service's own id for it. A mirrored one is filed
    /// under its remote id, so it matches a play of the same playlist from the source's browser.
    SourcePlaylist {
        source: String,
        remote: String,
        name: String,
    },
}

const PLAYLIST: &str = "playlist";

const SOURCE_PLAYLIST: &str = "source-playlist";

impl Context {
    /// The `context`, `context_id` and `context_name` columns.
    pub fn columns(&self) -> (&'static str, String, &str) {
        match self {
            Context::None => ("", String::new(), ""),

            Context::Playlist { id, name } => (PLAYLIST, id.to_string(), name),

            Context::SourcePlaylist {
                source,
                remote,
                name,
            } => (SOURCE_PLAYLIST, format!("{source}\u{1f}{remote}"), name),
        }
    }

    /// Reads the columns back. A kind this build doesn't know reads as no context.
    pub fn from_columns(kind: &str, id: &str, name: &str) -> Context {
        match kind {
            PLAYLIST => match id.parse() {
                Ok(id) => Context::Playlist {
                    id,
                    name: name.to_string(),
                },

                Err(_) => Context::None,
            },

            SOURCE_PLAYLIST => match id.split_once('\u{1f}') {
                Some((source, remote)) => Context::SourcePlaylist {
                    source: source.to_string(),
                    remote: remote.to_string(),
                    name: name.to_string(),
                },

                None => Context::None,
            },

            _ => Context::None,
        }
    }
}

/// Time played of one track inside one hour. A station's row is the station's track: its album
/// is the station's name, and its title and artist are the song when the stream named one and
/// empty when it didn't.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Spent {
    pub track_id: i64,
    pub hour: i64,
    pub ms: u64,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub path: String,
    pub context: Context,
}

/// Adds onto the row already holding this track, tags, context and hour, or starts one. A row already
/// gone files source '', which no track matches, the way `listens::append` does.
pub fn add(conn: &Connection, spent: &Spent) -> rusqlite::Result<()> {
    if spent.ms == 0 {
        return Ok(());
    }

    let ms = i64::try_from(spent.ms).unwrap_or(i64::MAX);
    let (context, context_id, context_name) = spent.context.columns();

    let grown = conn
        .prepare_cached(
            "UPDATE listen_time_hourly SET ms = ms + ?1
             WHERE id = (SELECT id FROM listen_time_hourly
                          WHERE hour = ?2 AND track_id = ?3 AND path = ?4 AND title = ?5
                            AND artist = ?6 AND album = ?7 AND context = ?8 AND context_id = ?9
                          LIMIT 1)",
        )?
        .execute(rusqlite::params![
            ms,
            spent.hour,
            spent.track_id,
            spent.path,
            spent.title,
            spent.artist,
            spent.album,
            context,
            context_id,
        ])?;
    if grown > 0 {
        return Ok(());
    }

    conn.prepare_cached(
        "INSERT INTO listen_time_hourly
            (hour, track_id, source, path, title, artist, album, genre,
             context, context_id, context_name, ms)
         VALUES (?1, ?2, COALESCE((SELECT source FROM tracks WHERE id = ?2), ''),
                 ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
    )?
    .execute(rusqlite::params![
        spent.hour,
        spent.track_id,
        spent.path,
        spent.title,
        spent.artist,
        spent.album,
        spent.genre,
        context,
        context_id,
        context_name,
        ms,
    ])?;
    Ok(())
}

pub fn reattach(conn: &Connection) -> rusqlite::Result<Option<usize>> {
    crate::listens::relink(conn, TABLE)
}

/// When measuring began, unix seconds. A local listen played before it has no time here.
pub fn began(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row("SELECT MIN(began) FROM listen_time_since", [], |row| {
        row.get::<_, Option<i64>>(0)
    })
    .map(|began| began.unwrap_or(i64::MAX))
}

/// Milliseconds a listen with no measured time stands for: its track's length while the track
/// is still there, zero once it's gone.
const DERIVED: &str = "SELECT COALESCE(SUM(t.duration_ms), 0) FROM listens l
       JOIN tracks t ON t.id = l.track_id
      WHERE l.played_at >= ?1 AND l.played_at < ?2
        AND (l.origin <> ?3 OR l.played_at < ?4)";

/// Everything listened in `[since, until)`, measured and derived, in milliseconds. Measured
/// time goes by the hour it was filed under.
pub fn total_between(conn: &Connection, since: i64, until: i64) -> rusqlite::Result<u64> {
    let measured: i64 = conn.query_row(
        "SELECT COALESCE(SUM(ms), 0) FROM listen_time_hourly WHERE hour >= ?1 AND hour < ?2",
        [since, until],
        |row| row.get(0),
    )?;

    let derived: i64 = conn.query_row(
        DERIVED,
        rusqlite::params![since, until, crate::listens::ORIGIN_LOCAL, began(conn)?],
        |row| row.get(0),
    )?;

    Ok(measured.max(0) as u64 + derived.max(0) as u64)
}

/// Milliseconds measured in `[since, until)` for entries queued from one playlist. Unmeasured
/// history never knew where it was queued from, so nothing is derived here.
pub fn context_between(
    conn: &Connection,
    context: &Context,
    since: i64,
    until: i64,
) -> rusqlite::Result<u64> {
    let (kind, id, _) = context.columns();

    conn.query_row(
        "SELECT COALESCE(SUM(ms), 0) FROM listen_time_hourly
          WHERE context = ?1 AND context_id = ?2 AND hour >= ?3 AND hour < ?4",
        rusqlite::params![kind, id, since, until],
        |row| row.get::<_, i64>(0),
    )
    .map(|ms| ms.max(0) as u64)
}

/// Measured milliseconds held, for the tally.
pub fn measured(conn: &Connection) -> rusqlite::Result<u64> {
    conn.query_row(
        "SELECT COALESCE(SUM(ms), 0) FROM listen_time_hourly",
        [],
        |row| row.get::<_, i64>(0),
    )
    .map(|ms| ms.max(0) as u64)
}

pub(crate) fn clear(conn: &Connection) -> rusqlite::Result<usize> {
    conn.execute("DELETE FROM listen_time_hourly", [])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::listens::{self, Clear, Listen};

    const HOUR: i64 = 1_765_000_800;

    fn library() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::store::init_schema(&conn).unwrap();
        conn
    }

    fn track(conn: &Connection, source: &str, path: &str, duration_ms: i64) -> i64 {
        conn.execute(
            "INSERT INTO tracks (source, path, title, artist, album, genre, year, track_no,
                                 duration_ms, size, mtime)
             VALUES (?1, ?2, 'T', 'A', 'B', 'G', 0, 0, ?3, 0, 0)",
            rusqlite::params![source, path, duration_ms],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    fn spent(track_id: i64, hour: i64, ms: u64) -> Spent {
        Spent {
            track_id,
            hour,
            ms,
            title: "T".into(),
            artist: "A".into(),
            album: "B".into(),
            genre: "G".into(),
            path: "/m/a.flac".into(),
            context: Context::None,
        }
    }

    fn listen(conn: &Connection, track_id: i64, played_at: i64, origin: &str) {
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
        conn.execute(
            "UPDATE listens SET origin = ?1 WHERE id = last_insert_rowid()",
            [origin],
        )
        .unwrap();
    }

    fn set_began(conn: &Connection, at: i64) {
        conn.execute("UPDATE listen_time_since SET began = ?1", [at])
            .unwrap();
    }

    fn rows(conn: &Connection) -> Vec<(i64, i64, i64)> {
        conn.prepare("SELECT hour, track_id, ms FROM listen_time_hourly ORDER BY hour, id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    #[test]
    fn an_hour_starts_on_the_hour() {
        assert_eq!(hour_of(HOUR), HOUR);
        assert_eq!(hour_of(HOUR + 3_599), HOUR);
        assert_eq!(hour_of(HOUR + 3_600), HOUR + 3_600);
        assert_eq!(hour_of(-1), -3_600);
    }

    #[test]
    fn time_in_one_hour_adds_up_and_the_next_hour_starts_its_own_row() {
        let conn = library();
        let id = track(&conn, "local", "/m/a.flac", 200_000);

        add(&conn, &spent(id, HOUR, 1_500)).unwrap();
        add(&conn, &spent(id, HOUR, 2_500)).unwrap();
        add(&conn, &spent(id, HOUR + HOUR_SECS, 700)).unwrap();
        add(&conn, &spent(id, HOUR, 0)).unwrap();

        assert_eq!(
            rows(&conn),
            [(HOUR, id, 4_000), (HOUR + HOUR_SECS, id, 700)]
        );
        let source: String = conn
            .query_row("SELECT source FROM listen_time_hourly LIMIT 1", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(source, "local");
    }

    #[test]
    fn a_station_files_its_time_titled_or_not_and_a_song_is_its_own_row() {
        let conn = library();
        let station = track(&conn, crate::stations::SOURCE, "https://host/jazz", 0);
        let on_air = |title: &str, artist: &str, ms| Spent {
            track_id: station,
            hour: HOUR,
            ms,
            title: title.into(),
            artist: artist.into(),
            album: "Jazz Forever".into(),
            genre: "Jazz".into(),
            path: "https://host/jazz".into(),
            context: Context::None,
        };

        add(&conn, &on_air("", "", 20_000)).unwrap();
        add(&conn, &on_air("So What", "Miles Davis", 60_000)).unwrap();

        let by_station: i64 = conn
            .query_row(
                "SELECT SUM(ms) FROM listen_time_hourly WHERE source = 'radio' AND track_id = ?1",
                [station],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            by_station, 80_000,
            "every second on the station is its time"
        );

        let by_artist: i64 = conn
            .query_row(
                "SELECT SUM(ms) FROM listen_time_hourly WHERE artist = 'Miles Davis'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(by_artist, 60_000, "only the titled stretch is the song's");
    }

    #[test]
    fn unmeasured_history_counts_at_the_tracks_length_by_origin() {
        let conn = library();
        let id = track(&conn, "local", "/m/a.flac", 180_000);
        set_began(&conn, HOUR);

        listen(&conn, id, HOUR - 60, listens::ORIGIN_LOCAL);
        listen(&conn, id, HOUR + 60, listens::ORIGIN_LOCAL);
        listen(&conn, id, HOUR + 120, listens::ORIGIN_SCROBBLE);
        listen(&conn, id, HOUR + 180, listens::ORIGIN_ESTIMATE);
        add(&conn, &spent(id, HOUR, 42_000)).unwrap();

        let all = total_between(&conn, 0, i64::MAX).unwrap();
        assert_eq!(
            all,
            3 * 180_000 + 42_000,
            "the local listen after the step counts only what was measured"
        );
        assert_eq!(total_between(&conn, 0, HOUR).unwrap(), 180_000);

        let rows: i64 = conn
            .query_row("SELECT COUNT(*) FROM listen_time_hourly", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 1, "derived time is never written");
    }

    #[test]
    fn a_listen_whose_track_is_gone_counts_nothing_and_measured_time_stays() {
        let conn = library();
        let id = track(&conn, "local", "/m/a.flac", 180_000);
        set_began(&conn, HOUR);
        listen(&conn, id, HOUR - 60, listens::ORIGIN_LOCAL);
        add(&conn, &spent(id, HOUR, 5_000)).unwrap();

        conn.execute("DELETE FROM tracks WHERE id = ?1", [id])
            .unwrap();

        assert_eq!(total_between(&conn, 0, i64::MAX).unwrap(), 5_000);
    }

    #[test]
    fn a_dangling_row_relinks_by_path_with_its_listens() {
        let conn = library();
        let old = track(&conn, "local", "/m/a.flac", 180_000);
        add(&conn, &spent(old, HOUR, 5_000)).unwrap();
        // Above the old row, or SQLite hands its id straight back.
        track(&conn, "local", "/m/b.flac", 1);
        conn.execute("DELETE FROM tracks WHERE id = ?1", [old])
            .unwrap();
        let new = track(&conn, "local", "/m/a.flac", 180_000);
        assert_ne!(old, new);

        listens::reattach(&conn).unwrap();

        assert_eq!(rows(&conn), [(HOUR, new, 5_000)]);
    }

    #[test]
    fn clearing_everything_clears_time_and_clearing_imports_keeps_it() {
        let conn = library();
        let id = track(&conn, "local", "/m/a.flac", 180_000);
        add(&conn, &spent(id, HOUR, 5_000)).unwrap();
        listen(&conn, id, HOUR + 60, listens::ORIGIN_SCROBBLE);

        let tally = listens::tally(&conn).unwrap();
        assert_eq!((tally.total, tally.measured_ms), (1, 5_000));

        listens::clear(&conn, Clear::Imported).unwrap();
        let tally = listens::tally(&conn).unwrap();
        assert_eq!((tally.total, tally.measured_ms), (0, 5_000));
        assert!(!tally.is_empty(), "time alone is still history to clear");

        listens::clear(&conn, Clear::Everything).unwrap();
        assert!(listens::tally(&conn).unwrap().is_empty());
        assert!(rows(&conn).is_empty());
        assert!(
            began(&conn).unwrap() < i64::MAX,
            "the stamp outlives a clear"
        );
    }

    #[test]
    fn the_same_track_in_one_hour_from_two_contexts_is_two_rows() {
        let conn = library();
        let id = track(&conn, "local", "/m/a.flac", 180_000);
        let mix = Context::Playlist {
            id: 7,
            name: "Mix".into(),
        };
        let from = |context: Context, ms| Spent {
            context,
            ..spent(id, HOUR, ms)
        };

        add(&conn, &from(Context::None, 1_000)).unwrap();
        add(&conn, &from(mix.clone(), 2_000)).unwrap();
        add(&conn, &from(mix.clone(), 3_000)).unwrap();

        assert_eq!(rows(&conn), [(HOUR, id, 1_000), (HOUR, id, 5_000)]);
        assert_eq!(context_between(&conn, &mix, 0, i64::MAX).unwrap(), 5_000);

        let other = Context::Playlist {
            id: 8,
            name: "Mix".into(),
        };
        assert_eq!(context_between(&conn, &other, 0, i64::MAX).unwrap(), 0);
        assert_eq!(
            context_between(&conn, &mix, HOUR + HOUR_SECS, i64::MAX).unwrap(),
            0
        );
    }

    #[test]
    fn a_context_reads_back_from_its_columns() {
        let contexts = [
            Context::None,
            Context::Playlist {
                id: 42,
                name: "Mix".into(),
            },
            Context::SourcePlaylist {
                source: "plugin:demo".into(),
                remote: "pl:9".into(),
                name: "Theirs".into(),
            },
        ];

        for context in contexts {
            let (kind, id, name) = context.columns();
            assert_eq!(Context::from_columns(kind, &id, name), context);
        }

        assert_eq!(Context::from_columns("later-kind", "x", "y"), Context::None);
        assert_eq!(Context::from_columns("playlist", "x", "y"), Context::None);
    }
}
