//! Time listened, in milliseconds, per track per hour. Every second that played is filed here,
//! whether or not the play went on to count as a listen.
//!
//! Listens with no measured time are left out of the table: imported and estimated ones, and
//! rox's own from before the table existed. Those count at their track's length when read, so
//! clearing or pruning `listens` needs nothing done here.

use std::collections::HashMap;

use rusqlite::Connection;

use crate::listen_scope::{self, Artists};
use crate::listens::{self, NamePlays, Rollup, TrackPlays};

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

/// Every stretch of time in `[?1, ?2)`, one row each, read as `l` by the queries over it:
/// measured rows from the table, and derived rows for listens with no measured time. A derived
/// row stands for its track's length while the track is still there and is gone with it. `?3`
/// is the local origin and `?4` when measuring began.
pub(crate) const SPENT: &str =
    "SELECT hour AS at, track_id, title, artist, album, genre, path, source, ms
       FROM listen_time_hourly WHERE hour >= ?1 AND hour < ?2
     UNION ALL
     SELECT l.played_at, l.track_id, l.title, l.artist, l.album, l.genre, l.path, l.source,
            t.duration_ms
       FROM listens l JOIN tracks t ON t.id = l.track_id
      WHERE l.played_at >= ?1 AND l.played_at < ?2
        AND (l.origin <> ?3 OR l.played_at < ?4)";

/// `SPENT`'s parameters for `[since, until)`.
pub(crate) fn spent_params(since: i64, until: i64, began: i64) -> [rusqlite::types::Value; 4] {
    [
        since.into(),
        until.into(),
        crate::listens::ORIGIN_LOCAL.to_string().into(),
        began.into(),
    ]
}

/// Everything listened in `[since, until)`, measured and derived, in milliseconds. Measured
/// time goes by the hour it was filed under.
pub fn total_between(conn: &Connection, since: i64, until: i64) -> rusqlite::Result<u64> {
    sum_between(conn, since, until, began(conn)?)
}

fn sum_between(conn: &Connection, since: i64, until: i64, began: i64) -> rusqlite::Result<u64> {
    let mut stmt = conn.prepare_cached(&format!("SELECT COALESCE(SUM(ms), 0) FROM ({SPENT})"))?;

    stmt.query_row(spent_params(since, until, began), |row| {
        row.get::<_, i64>(0)
    })
    .map(|ms| ms.max(0) as u64)
}

/// Milliseconds per bar, bar `i` holding `[edges[i], edges[i + 1])` and nothing at or past
/// `until`, as `listens::histogram` counts plays.
pub fn histogram(conn: &Connection, edges: &[i64], until: i64) -> rusqlite::Result<Vec<u64>> {
    let began = began(conn)?;

    edges
        .windows(2)
        .map(|bar| sum_between(conn, bar[0], bar[1].min(until), began))
        .collect()
}

/// The earliest time anything was listened, measured or not.
pub fn earliest(conn: &Connection) -> rusqlite::Result<Option<i64>> {
    conn.query_row(
        "SELECT MIN(at) FROM (SELECT MIN(hour) AS at FROM listen_time_hourly
                               UNION ALL SELECT MIN(played_at) FROM listens)",
        [],
        |row| row.get(0),
    )
}

/// The latest time anything was listened, measured or not. Measured time reads as its hour's
/// start.
pub fn latest(conn: &Connection) -> rusqlite::Result<Option<i64>> {
    conn.query_row(
        "SELECT MAX(at) FROM (SELECT MAX(hour) AS at FROM listen_time_hourly
                               UNION ALL SELECT MAX(played_at) FROM listens)",
        [],
        |row| row.get(0),
    )
}

/// A quarter hour. Every zone's offset from UTC is a whole number of them, so a quarter falls
/// inside one local hour wherever it's read.
pub const QUARTER_SECS: i64 = 900;

/// Time in `[since, until)` per quarter hour, as `(start, ms)` in order, empty quarters left out.
/// Measured time sits on its hour's first quarter and derived time on the quarter its listen
/// began in.
pub fn quarters(conn: &Connection, since: i64, until: i64) -> rusqlite::Result<Vec<(i64, u64)>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT l.at - ((l.at % {QUARTER_SECS}) + {QUARTER_SECS}) % {QUARTER_SECS} AS q,
                SUM(l.ms) AS spent
         FROM ({SPENT}) l
         GROUP BY q
         HAVING spent > 0
         ORDER BY q"
    ))?;

    let rows = stmt.query_map(spent_params(since, until, began(conn)?), |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?.max(0) as u64))
    })?;
    rows.collect()
}

/// The measured part of `total_between`: time rox timed as it played, leaving out what's
/// counted at a track's length.
pub fn measured_between(conn: &Connection, since: i64, until: i64) -> rusqlite::Result<u64> {
    conn.query_row(
        "SELECT COALESCE(SUM(ms), 0) FROM listen_time_hourly WHERE hour >= ?1 AND hour < ?2",
        [since, until],
        |row| row.get::<_, i64>(0),
    )
    .map(|ms| ms.max(0) as u64)
}

/// Songs and artists first heard inside a range.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FirstHeard {
    pub songs: u64,
    pub artists: u64,
    /// The newly heard artists the range spent the most time on, as `(artist, ms)`.
    pub top_artists: Vec<(String, u64)>,
}

/// Every sighting of a song, timed or not, with its tags as heard. A listen whose track is gone
/// still counts: it was heard then whatever became of the file.
const SEEN: &str = "SELECT played_at AS at, title, artist FROM listens
     UNION ALL
     SELECT hour, title, artist FROM listen_time_hourly";

/// The first name in `artist`, as `text_tags::first_name` reads one. A song goes by it, so a
/// file whose further artists were read later is the song it was.
pub(crate) const FIRST_ARTIST: &str =
    "CASE WHEN instr(artist, ';') > 1 THEN rtrim(substr(artist, 1, instr(artist, ';') - 1))
          ELSE artist END";

/// The sightings of the artists a track has gained since it was heard.
const SEEN_SINCE: &str = "SELECT l.played_at AS at, t.artist FROM tracks t
       JOIN listens l ON l.track_id = t.id
      WHERE instr(t.artist, ';') > 0 AND t.artist <> l.artist
     UNION ALL
     SELECT h.hour, t.artist FROM tracks t
       JOIN listen_time_hourly h ON h.track_id = t.id
      WHERE instr(t.artist, ';') > 0 AND t.artist <> h.artist";

/// What in `[since, until)` was heard for the first time ever. A song is its first artist and
/// title and an artist is its name, both ignoring case, so a relinked or rescanned file isn't
/// new again. A station's untitled stretch names nothing.
pub fn first_heard(
    conn: &Connection,
    since: i64,
    until: i64,
    limit: usize,
) -> rusqlite::Result<FirstHeard> {
    let songs = conn
        .prepare_cached(&format!(
            "SELECT COUNT(*) FROM (
                 SELECT MIN(at) AS first FROM ({SEEN})
                  WHERE title <> ''
                  GROUP BY lower({FIRST_ARTIST}), lower(title))
              WHERE first >= ?1 AND first < ?2"
        ))?
        .query_row([since, until], |row| row.get::<_, i64>(0))?;

    // Split here, since SQLite can't: when each artist was first heard, by folded name.
    let mut first: HashMap<String, i64> = HashMap::new();
    {
        let mut stmt = conn.prepare_cached(&format!(
            "SELECT artist, MIN(at) FROM ({SEEN}) WHERE artist <> '' GROUP BY artist
             UNION ALL
             SELECT artist, MIN(at) FROM ({SEEN_SINCE}) GROUP BY artist"
        ))?;
        let mut rows = stmt.query([])?;

        while let Some(row) = rows.next()? {
            let (value, at): (String, i64) = (row.get(0)?, row.get(1)?);
            for name in listens::names_in(Rollup::Artist, &value) {
                let seen = first.entry(name.to_ascii_lowercase()).or_insert(at);
                *seen = (*seen).min(at);
            }
        }
    }
    first.retain(|_, at| (since..until).contains(at));

    let mut stmt = conn.prepare_cached(&format!(
        "SELECT l.artist, SUM(l.ms) AS spent FROM ({SPENT}) l
          WHERE l.artist <> ''
          GROUP BY l.artist
         HAVING spent > 0"
    ))?;
    let rows = stmt.query_map(spent_params(since, until, began(conn)?), |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
    })?;

    let mut spent: HashMap<String, (String, u64)> = HashMap::new();
    for row in rows {
        let (value, ms) = row?;
        for name in listens::names_in(Rollup::Artist, &value) {
            let key = name.to_ascii_lowercase();
            if !first.contains_key(&key) {
                continue;
            }

            let (shown, sum) = spent.entry(key).or_insert_with(|| (name.clone(), 0));
            *sum += ms.max(0) as u64;
            if name < *shown {
                *shown = name;
            }
        }
    }
    let mut top_artists: Vec<(String, u64)> = spent.into_values().collect();
    top_artists.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    top_artists.truncate(limit);

    Ok(FirstHeard {
        songs: songs.max(0) as u64,
        artists: first.len() as u64,
        top_artists,
    })
}

/// The `AND` clause a rollup by time filters `SPENT` joined to `t` with. A station files its own
/// name as the album, and its time has a list of its own.
pub(crate) fn station_clause(by: Rollup) -> String {
    match by {
        Rollup::Album => format!(
            "AND COALESCE(t.source, l.source) <> '{}'",
            crate::stations::SOURCE
        ),

        _ => String::new(),
    }
}

/// `listens::rollup` by time: names as the plays rollup reads them, each with its milliseconds
/// in `plays`.
pub fn rollup(
    conn: &Connection,
    by: Rollup,
    since: i64,
    until: i64,
    limit: usize,
    fold: bool,
) -> rusqlite::Result<Vec<NamePlays>> {
    let (column, sub) = listens::rollup_columns(by);
    let clip = listens::rollup_clip(by, limit, fold);
    let stations = station_clause(by);

    let mut stmt = conn.prepare_cached(&format!(
        "SELECT COALESCE(t.{column}, l.{column}) AS name, {sub}, SUM(l.ms) AS spent,
                COALESCE(MAX(CASE WHEN t.source = 'local' THEN t.path END), MAX(l.path)) AS art
         FROM ({SPENT}) l LEFT JOIN tracks t ON t.id = l.track_id
         WHERE name <> '' {stations}
         GROUP BY name
         HAVING spent > 0
         ORDER BY spent DESC, name LIMIT ?5"
    ))?;

    let mut params = spent_params(since, until, began(conn)?).to_vec();
    params.push(clip.into());

    let rows = stmt.query_map(rusqlite::params_from_iter(params), listens::name_plays_row)?;
    let groups: Vec<NamePlays> = rows.collect::<Result<_, _>>()?;

    Ok(listens::merge_rollup(by, groups, limit, fold))
}

/// `listens::top_tracks` by time, with each track's milliseconds in `plays`. A station's songs
/// rank one by one, and its untitled time stays with the station.
pub fn top_tracks(
    conn: &Connection,
    since: i64,
    until: i64,
    limit: usize,
) -> rusqlite::Result<Vec<TrackPlays>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT l.track_id, SUM(l.ms) AS spent, MAX(l.at), {}
         FROM ({SPENT}) l LEFT JOIN tracks t ON t.id = l.track_id
         WHERE NOT (COALESCE(t.remote_live, 0) AND l.title = '')
         GROUP BY {}
         HAVING spent > 0
         ORDER BY spent DESC, MAX(l.at) DESC LIMIT ?5",
        listens::SNAPSHOT_COLUMNS,
        listens::SONG_GROUP,
    ))?;

    let mut params = spent_params(since, until, began(conn)?).to_vec();
    params.push((limit as i64).into());

    let rows = stmt.query_map(rusqlite::params_from_iter(params), listens::track_plays_row)?;
    rows.collect()
}

/// Measured time per playlist in `[since, until)`, `plays` holding the milliseconds. Each goes
/// by the name it was last heard under, so a playlist deleted since keeps its name.
pub fn playlists(
    conn: &Connection,
    since: i64,
    until: i64,
    limit: usize,
) -> rusqlite::Result<Vec<NamePlays>> {
    // A bare column beside MAX() comes from the row holding the max, in SQLite.
    let mut stmt = conn.prepare_cached(
        "WITH named AS (
             SELECT context, context_id, context_name, MAX(hour) FROM listen_time_hourly
              WHERE context <> '' GROUP BY context, context_id)
         SELECT named.context_name, '', SUM(h.ms) AS spent,
                COALESCE(MAX(CASE WHEN t.source = 'local' THEN t.path END), MAX(h.path))
           FROM listen_time_hourly h
           JOIN named ON named.context = h.context AND named.context_id = h.context_id
           LEFT JOIN tracks t ON t.id = h.track_id
          WHERE h.hour >= ?1 AND h.hour < ?2
          GROUP BY h.context, h.context_id
         HAVING spent > 0
          ORDER BY spent DESC, named.context_name LIMIT ?3",
    )?;

    let rows = stmt.query_map([since, until, limit as i64], listens::name_plays_row)?;
    rows.collect()
}

/// A station and the time spent on it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StationTime {
    pub track_id: i64,
    pub name: String,
    pub ms: u64,
    /// Its most listened titled songs, as `(title, artist, ms)`.
    pub songs: Vec<(String, String, u64)>,
}

/// Time per station in `[since, until)`, titled or not, each with its top `songs`.
pub fn stations(
    conn: &Connection,
    since: i64,
    until: i64,
    limit: usize,
    songs: usize,
) -> rusqlite::Result<Vec<StationTime>> {
    let began = began(conn)?;

    let mut stmt = conn.prepare_cached(&format!(
        "SELECT l.track_id, COALESCE(t.title, MAX(l.album)), SUM(l.ms) AS spent
         FROM ({SPENT}) l LEFT JOIN tracks t ON t.id = l.track_id
         WHERE COALESCE(t.source, l.source) = '{}'
         GROUP BY l.track_id
         HAVING spent > 0
         ORDER BY spent DESC LIMIT ?5",
        crate::stations::SOURCE,
    ))?;

    let mut params = spent_params(since, until, began).to_vec();
    params.push((limit as i64).into());

    let rows = stmt.query_map(rusqlite::params_from_iter(params), |row| {
        Ok(StationTime {
            track_id: row.get(0)?,
            name: row.get(1)?,
            ms: row.get::<_, i64>(2)?.max(0) as u64,
            songs: Vec::new(),
        })
    })?;
    let mut out: Vec<StationTime> = rows.collect::<Result<_, _>>()?;

    let mut songs_of = conn.prepare_cached(&format!(
        "SELECT l.title, l.artist, SUM(l.ms) AS spent FROM ({SPENT}) l
          WHERE l.track_id = ?5 AND l.title <> ''
          GROUP BY l.title, l.artist
         HAVING spent > 0
          ORDER BY spent DESC, l.title LIMIT ?6"
    ))?;

    for station in &mut out {
        let mut params = spent_params(since, until, began).to_vec();
        params.push(station.track_id.into());
        params.push((songs as i64).into());

        let rows = songs_of.query_map(rusqlite::params_from_iter(params), |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get::<_, i64>(2)?.max(0) as u64,
            ))
        })?;
        station.songs = rows.collect::<Result<_, _>>()?;
    }

    Ok(out)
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

/// What one exported row is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// One listen from `listens`, at the time it started.
    Listen,
    /// The measured time of one track inside one UTC hour, at the hour's start.
    Hour,
}

/// Where an exported row's milliseconds come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Timing {
    /// Timed as it played. Only hour rows are measured.
    Measured,
    /// A listen with no timing, counted at its track's length. An estimate.
    TrackLength,
    /// A listen rox timed. Its time is in its track's hour rows, which hold every second played
    /// in that hour, so the listen carries none of its own.
    InHourRows,
    /// A listen with no timing whose track is gone, so no length is known. Counted as nothing.
    Unknown,
}

/// One row of a listening export. Summing `ms` over every row of a range gives `total_between`
/// for it: each second counts once, in an hour row or as a listen's track length.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exported {
    pub shape: Shape,
    /// Unix seconds: when a listen started, or the start of an hour row's hour.
    pub at: i64,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub source: String,
    pub ms: Option<u64>,
    pub timing: Timing,
}

/// Every listen and every measured hour of `artists` in `[since, until)`, oldest first, by the
/// same cut `total_between` makes. An hour row and a listen at the same instant come hour
/// first. A row is an artist's by the name the Stats page groups it under.
pub fn exported(
    conn: &Connection,
    since: i64,
    until: i64,
    artists: Artists,
) -> rusqlite::Result<Vec<Exported>> {
    let began = began(conn)?;
    let theirs = listen_scope::artist_clause(artists, 5);
    let mut stmt = conn.prepare(&format!(
        "SELECT 0, l.hour, l.title, l.artist, l.album, l.source, l.ms, 0, l.id
           FROM listen_time_hourly l LEFT JOIN tracks t ON t.id = l.track_id
          WHERE l.hour >= ?1 AND l.hour < ?2 AND {theirs}
         UNION ALL
         SELECT 1, l.played_at, l.title, l.artist, l.album, l.source, t.duration_ms,
                CASE WHEN l.origin = ?3 AND l.played_at >= ?4 THEN 1 ELSE 0 END, l.id
           FROM listens l LEFT JOIN tracks t ON t.id = l.track_id
          WHERE l.played_at >= ?1 AND l.played_at < ?2 AND {theirs}
         ORDER BY 2, 1, 9"
    ))?;

    let rows = stmt.query_map(
        rusqlite::params![
            since,
            until,
            crate::listens::ORIGIN_LOCAL,
            began,
            listen_scope::names_json(artists)
        ],
        |row| {
            let listen = row.get::<_, i64>(0)? == 1;
            let ms = row.get::<_, Option<i64>>(6)?.map(|ms| ms.max(0) as u64);
            let timed = row.get::<_, i64>(7)? == 1;

            let (shape, ms, timing) = match (listen, timed, ms) {
                (false, _, ms) => (Shape::Hour, ms, Timing::Measured),

                (true, true, _) => (Shape::Listen, None, Timing::InHourRows),

                (true, false, Some(ms)) => (Shape::Listen, Some(ms), Timing::TrackLength),

                (true, false, None) => (Shape::Listen, None, Timing::Unknown),
            };

            Ok(Exported {
                shape,
                at: row.get(1)?,
                title: row.get(2)?,
                artist: row.get(3)?,
                album: row.get(4)?,
                source: row.get(5)?,
                ms,
                timing,
            })
        },
    )?;
    rows.collect()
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
    fn a_station_stays_out_of_the_albums_and_keeps_its_own_list() {
        let conn = library();
        let album = track(&conn, "local", "/m/a.flac", 180_000);
        let station = track(&conn, crate::stations::SOURCE, "https://host/jazz", 0);
        conn.execute(
            "UPDATE tracks SET title = 'Jazz FM', album = 'Jazz FM', remote_live = 1 WHERE id = ?1",
            [station],
        )
        .unwrap();

        add(&conn, &spent(album, HOUR, 60_000)).unwrap();
        add(
            &conn,
            &Spent {
                album: "Jazz FM".into(),
                path: "https://host/jazz".into(),
                ..spent(station, HOUR + HOUR_SECS, 600_000)
            },
        )
        .unwrap();

        let albums = rollup(&conn, Rollup::Album, 0, i64::MAX, 10, false).unwrap();
        assert_eq!(
            albums
                .iter()
                .map(|r| (r.name.as_str(), r.plays))
                .collect::<Vec<_>>(),
            [("B", 60_000)]
        );

        let stations = stations(&conn, 0, i64::MAX, 10, 0).unwrap();
        assert_eq!(stations[0].name, "Jazz FM");
        assert_eq!(stations[0].ms, 600_000);

        let artists = rollup(&conn, Rollup::Artist, 0, i64::MAX, 10, false).unwrap();
        assert_eq!(
            artists[0].plays, 660_000,
            "only the albums leave the station out"
        );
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

    #[test]
    fn rollups_by_time_add_measured_and_derived_and_bars_split_them() {
        let conn = library();
        let id = track(&conn, "local", "/m/a.flac", 180_000);
        set_began(&conn, HOUR);

        // One derived listen before measuring began, then measured time two hours on.
        listen(&conn, id, HOUR - 60, listens::ORIGIN_LOCAL);
        add(&conn, &spent(id, HOUR + 2 * HOUR_SECS, 42_000)).unwrap();

        let artists = rollup(&conn, Rollup::Artist, 0, i64::MAX, 10, false).unwrap();
        assert_eq!(
            artists
                .iter()
                .map(|r| (r.name.as_str(), r.plays))
                .collect::<Vec<_>>(),
            [("A", 222_000)]
        );

        let genres = rollup(&conn, Rollup::Genre, 0, i64::MAX, 10, true).unwrap();
        assert_eq!(genres[0].plays, 222_000, "the merged rollups sum time too");

        let top = top_tracks(&conn, 0, i64::MAX, 10).unwrap();
        assert_eq!(
            top.iter()
                .map(|r| (r.track_id, r.plays))
                .collect::<Vec<_>>(),
            [(id, 222_000)],
            "one play is enough to rank by time"
        );

        let edges = [
            HOUR - HOUR_SECS,
            HOUR,
            HOUR + HOUR_SECS,
            HOUR + 3 * HOUR_SECS,
        ];
        assert_eq!(
            histogram(&conn, &edges, i64::MAX).unwrap(),
            [180_000, 0, 42_000]
        );
        assert_eq!(
            histogram(&conn, &edges, HOUR + 2 * HOUR_SECS).unwrap(),
            [180_000, 0, 0],
            "nothing at or past until"
        );
        assert_eq!(earliest(&conn).unwrap(), Some(HOUR - 60));
    }

    #[test]
    fn a_playlist_keeps_the_name_it_was_last_heard_under() {
        let conn = library();
        let id = track(&conn, "local", "/m/a.flac", 180_000);
        let named = |name: &str| Context::Playlist {
            id: 7,
            name: name.into(),
        };
        let from = |context: Context, hour, ms| Spent {
            context,
            ..spent(id, hour, ms)
        };

        add(&conn, &from(named("Old"), HOUR, 1_000)).unwrap();
        add(&conn, &from(named("New"), HOUR + HOUR_SECS, 2_000)).unwrap();
        add(&conn, &from(Context::None, HOUR, 50_000)).unwrap();
        add(
            &conn,
            &from(
                Context::SourcePlaylist {
                    source: "plugin".into(),
                    remote: "7".into(),
                    name: "Theirs".into(),
                },
                HOUR,
                500,
            ),
        )
        .unwrap();

        let rows = playlists(&conn, 0, i64::MAX, 10).unwrap();
        assert_eq!(
            rows.iter()
                .map(|r| (r.name.as_str(), r.plays))
                .collect::<Vec<_>>(),
            [("New", 3_000), ("Theirs", 500)],
            "one row per playlist by kind and id, and time with no playlist isn't one"
        );

        let early = playlists(&conn, 0, HOUR + HOUR_SECS, 10).unwrap();
        assert_eq!(
            early
                .iter()
                .map(|r| (r.name.as_str(), r.plays))
                .collect::<Vec<_>>(),
            [("New", 1_000), ("Theirs", 500)],
            "a range only counts its own hours, under the latest name"
        );
    }

    #[test]
    fn quarters_place_measured_time_on_its_hour_and_a_listen_on_its_own_quarter() {
        let conn = library();
        let id = track(&conn, "local", "/m/a.flac", 180_000);
        set_began(&conn, HOUR);

        listen(
            &conn,
            id,
            HOUR - 2 * HOUR_SECS + 1_000,
            listens::ORIGIN_LOCAL,
        );
        add(&conn, &spent(id, HOUR, 42_000)).unwrap();
        add(&conn, &spent(id, HOUR + HOUR_SECS, 8_000)).unwrap();

        // 1,000 s into the hour is its second quarter.
        assert_eq!(
            quarters(&conn, 0, i64::MAX).unwrap(),
            [
                (HOUR - 2 * HOUR_SECS + QUARTER_SECS, 180_000),
                (HOUR, 42_000),
                (HOUR + HOUR_SECS, 8_000),
            ]
        );
        assert_eq!(
            quarters(&conn, HOUR, HOUR + HOUR_SECS).unwrap(),
            [(HOUR, 42_000)]
        );

        assert_eq!(measured_between(&conn, 0, i64::MAX).unwrap(), 50_000);
        assert_eq!(measured_between(&conn, 0, HOUR + 1).unwrap(), 42_000);
        assert_eq!(
            total_between(&conn, 0, HOUR + 1).unwrap()
                - measured_between(&conn, 0, HOUR + 1).unwrap(),
            180_000,
            "what isn't measured is counted at the track's length"
        );

        assert_eq!(latest(&conn).unwrap(), Some(HOUR + HOUR_SECS));
        assert_eq!(latest(&library()).unwrap(), None);
    }

    #[test]
    fn first_heard_counts_what_had_never_played_before_the_range() {
        let conn = library();
        let old = track(&conn, "local", "/m/a.flac", 180_000);
        let new = track(&conn, "local", "/m/b.flac", 200_000);
        let station = track(&conn, crate::stations::SOURCE, "https://host/jazz", 0);
        set_began(&conn, 0);

        let heard = |id, hour, title: &str, artist: &str, ms| Spent {
            title: title.into(),
            artist: artist.into(),
            ..spent(id, hour, ms)
        };

        // Known before the range, heard again inside it under other casing.
        add(
            &conn,
            &heard(old, HOUR - HOUR_SECS, "Song", "Old Band", 1_000),
        )
        .unwrap();
        add(&conn, &heard(old, HOUR, "SONG", "old band", 5_000)).unwrap();

        // New inside the range: two songs by one new artist, one by a known artist.
        add(&conn, &heard(new, HOUR, "Fresh", "New Band", 60_000)).unwrap();
        add(
            &conn,
            &heard(new, HOUR + HOUR_SECS, "Fresher", "New Band", 30_000),
        )
        .unwrap();
        add(&conn, &heard(old, HOUR, "Other", "Old Band", 2_000)).unwrap();

        // A station's untitled stretch names nothing.
        add(&conn, &heard(station, HOUR, "", "", 90_000)).unwrap();

        // Heard first after the range.
        add(
            &conn,
            &heard(new, HOUR + 5 * HOUR_SECS, "Late", "Later Band", 1_000),
        )
        .unwrap();

        let first = first_heard(&conn, HOUR, HOUR + 2 * HOUR_SECS, 5).unwrap();
        assert_eq!(first.songs, 3, "Fresh, Fresher and Other");
        assert_eq!(first.artists, 1);
        assert_eq!(first.top_artists, [("New Band".to_string(), 90_000)]);

        // An imported listen before the range makes the artist known.
        conn.execute(
            "INSERT INTO listens (track_id, played_at, title, artist, album, genre, path, origin)
             VALUES (0, ?1, 'Fresh', 'NEW BAND', '', '', '', 'lastfm')",
            [HOUR - 10],
        )
        .unwrap();

        let first = first_heard(&conn, HOUR, HOUR + 2 * HOUR_SECS, 5).unwrap();
        assert_eq!((first.songs, first.artists), (2, 0));
        assert!(first.top_artists.is_empty());
    }

    #[test]
    fn a_station_totals_its_time_and_ranks_its_titled_songs() {
        let conn = library();
        let station = track(&conn, crate::stations::SOURCE, "https://host/jazz", 0);
        conn.execute("UPDATE tracks SET remote_live = 1 WHERE id = ?1", [station])
            .unwrap();
        let file = track(&conn, "local", "/m/a.flac", 180_000);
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
        add(&conn, &on_air("Blue in Green", "Miles Davis", 30_000)).unwrap();
        add(&conn, &spent(file, HOUR, 90_000)).unwrap();

        let rows = stations(&conn, 0, i64::MAX, 10, 1).unwrap();
        assert_eq!(rows.len(), 1, "a file is no station");
        assert_eq!(rows[0].track_id, station);
        assert_eq!(rows[0].ms, 110_000, "untitled time is the station's too");
        assert_eq!(
            rows[0].songs,
            [("So What".to_string(), "Miles Davis".to_string(), 60_000)]
        );

        let top = top_tracks(&conn, 0, i64::MAX, 10).unwrap();
        assert_eq!(
            top.iter()
                .map(|r| (r.title.as_str(), r.plays))
                .collect::<Vec<_>>(),
            [
                ("T", 90_000),
                ("So What", 60_000),
                ("Blue in Green", 30_000)
            ],
            "station songs rank one by one, without the untitled stretch"
        );
    }

    #[test]
    fn an_export_lists_every_listen_and_hour_once_and_sums_to_the_total() {
        let conn = library();
        let kept = track(&conn, "local", "/m/a.flac", 180_000);
        let gone = track(&conn, "local", "/m/b.flac", 200_000);
        set_began(&conn, HOUR);

        // Before measuring began, an import, a timed listen with its hour, and a gone track.
        listen(&conn, kept, HOUR - 2 * HOUR_SECS, listens::ORIGIN_LOCAL);
        listen(&conn, kept, HOUR + 60, listens::ORIGIN_SCROBBLE);
        listen(&conn, kept, HOUR + 600, listens::ORIGIN_LOCAL);
        add(&conn, &spent(kept, HOUR, 170_000)).unwrap();
        listen(&conn, gone, HOUR - HOUR_SECS, listens::ORIGIN_ESTIMATE);
        conn.execute("DELETE FROM tracks WHERE id = ?1", [gone])
            .unwrap();

        // Outside the range on both sides.
        listen(&conn, kept, HOUR - 10 * HOUR_SECS, listens::ORIGIN_LOCAL);
        add(&conn, &spent(kept, HOUR + 3 * HOUR_SECS, 9_000)).unwrap();

        let since = HOUR - 3 * HOUR_SECS;
        let until = HOUR + 3 * HOUR_SECS;
        let rows = exported(&conn, since, until, Artists::All).unwrap();

        let seen: Vec<_> = rows
            .iter()
            .map(|r| (r.shape, r.at, r.ms, r.timing))
            .collect();
        assert_eq!(
            seen,
            [
                (
                    Shape::Listen,
                    HOUR - 2 * HOUR_SECS,
                    Some(180_000),
                    Timing::TrackLength
                ),
                (Shape::Listen, HOUR - HOUR_SECS, None, Timing::Unknown),
                (Shape::Hour, HOUR, Some(170_000), Timing::Measured),
                (Shape::Listen, HOUR + 60, Some(180_000), Timing::TrackLength),
                (Shape::Listen, HOUR + 600, None, Timing::InHourRows),
            ]
        );
        assert_eq!(rows[2].title, "T");
        assert_eq!(rows[2].source, "local");

        let summed: u64 = rows.iter().filter_map(|r| r.ms).sum();
        assert_eq!(summed, total_between(&conn, since, until).unwrap());
    }

    #[test]
    fn an_empty_range_exports_nothing() {
        let conn = library();
        let id = track(&conn, "local", "/m/a.flac", 180_000);
        add(&conn, &spent(id, HOUR, 1_000)).unwrap();

        assert!(
            exported(&conn, HOUR + HOUR_SECS, HOUR + 2 * HOUR_SECS, Artists::All)
                .unwrap()
                .is_empty()
        );
        assert!(
            exported(&library(), 0, i64::MAX, Artists::All)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn an_export_of_one_artist_leaves_the_others_out() {
        let conn = library();
        let theirs = track(&conn, "local", "/m/a.flac", 180_000);
        let other = track(&conn, "local", "/m/b.flac", 200_000);
        conn.execute("UPDATE tracks SET artist = 'Other' WHERE id = ?1", [other])
            .unwrap();
        set_began(&conn, HOUR);

        listen(&conn, theirs, HOUR - HOUR_SECS, listens::ORIGIN_LOCAL);
        listen(&conn, other, HOUR - HOUR_SECS + 60, listens::ORIGIN_LOCAL);
        add(&conn, &spent(theirs, HOUR, 170_000)).unwrap();
        add(&conn, &spent(other, HOUR, 90_000)).unwrap();

        // The listen and the hour of the other track were filed under A, as the helpers file
        // everything. The track's own artist is what the Stats page groups it under.
        let only = ["A".to_string()];
        let rows = exported(&conn, 0, i64::MAX, Artists::Only(&only)).unwrap();
        let seen: Vec<_> = rows.iter().map(|r| (r.shape, r.ms)).collect();
        assert_eq!(
            seen,
            [(Shape::Listen, Some(180_000)), (Shape::Hour, Some(170_000))]
        );

        let all = exported(&conn, 0, i64::MAX, Artists::All).unwrap();
        assert_eq!(all.len(), 4);
    }
}
