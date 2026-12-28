//! Time listened, grouped for charts: by quarter hour and name, by span and name, by release
//! decade, and per listen of one stretch. Every read sums the stretches `listen_time` sums, so
//! the parts of a chart add up to its totals. Placing a quarter or a span on the local calendar
//! is the caller's.

use std::collections::HashMap;

use rusqlite::Connection;

use crate::listen_time::{self, QUARTER_SECS, SPENT};
use crate::listens::{self, NamePlays, Rollup};

/// The name a rollup by time files a stretch under, read with `SPENT` as `l` joined to `t`.
fn name_of(by: Rollup) -> String {
    let (column, _) = listens::rollup_columns(by);
    format!("COALESCE(t.{column}, l.{column})")
}

/// The span of `edges` a column falls in, for a row already inside `[edges[0], edges[last])`.
fn span_of(column: &str, edges: &[i64]) -> String {
    let arms: Vec<String> = edges
        .iter()
        .skip(1)
        .enumerate()
        .map(|(ix, until)| format!("WHEN {column} < {until} THEN {ix}"))
        .collect();

    format!("CASE {} END", arms.join(" "))
}

/// The span of `edges` holding `at`, span `i` being `[edges[i], edges[i + 1])`.
fn span_at(edges: &[i64], at: i64) -> Option<usize> {
    let (&first, &last) = (edges.first()?, edges.last()?);
    if at < first || at >= last {
        return None;
    }

    Some(edges.partition_point(|&edge| edge <= at) - 1)
}

fn ms(value: i64) -> u64 {
    value.max(0) as u64
}

/// The keys a rollup merges a name under: the name itself, folded when `fold`, and for a genre
/// list each of its genres once, or an artist list each artist, as `listens::rollup` splits them.
pub fn rollup_keys(by: Rollup, name: &str, fold: bool) -> Vec<String> {
    let key = |name: &str| {
        if fold {
            name.to_lowercase()
        } else {
            name.to_string()
        }
    };

    match by {
        Rollup::Genre | Rollup::Artist => {
            let mut keys: Vec<String> = listens::names_in(by, name)
                .iter()
                .map(|part| key(part))
                .collect();
            keys.sort_unstable();
            keys.dedup();
            keys
        }

        _ => vec![key(name)],
    }
}

/// The key a name already merged by a rollup is listed under.
pub fn merged_key(name: &str, fold: bool) -> String {
    if fold {
        name.to_lowercase()
    } else {
        name.to_string()
    }
}

/// The `limit` biggest of `totals`, raw names with their time, read the way `listen_time::rollup`
/// reads them: folded and split, with the same names and order.
pub fn top_names(
    by: Rollup,
    totals: HashMap<String, u64>,
    limit: usize,
    fold: bool,
) -> Vec<NamePlays> {
    let mut groups: Vec<NamePlays> = totals
        .into_iter()
        .filter(|(_, ms)| *ms > 0)
        .map(|(name, plays)| NamePlays {
            name,
            sub: String::new(),
            plays,
            art: String::new(),
        })
        .collect();
    groups.sort_unstable_by(|a, b| b.plays.cmp(&a.plays).then_with(|| a.name.cmp(&b.name)));

    let mut top = listens::merge_rollup(by, groups, limit, fold);
    top.truncate(limit);
    top
}

/// Time in `[since, until)` per quarter hour and name, as `(start, name, ms)`, names read as
/// `listen_time::rollup` reads them. Unordered.
pub fn quarters_by(
    conn: &Connection,
    by: Rollup,
    since: i64,
    until: i64,
) -> rusqlite::Result<Vec<(i64, String, u64)>> {
    let name = name_of(by);
    let stations = listen_time::station_clause(by);

    let mut stmt = conn.prepare_cached(&format!(
        "SELECT l.at - ((l.at % {QUARTER_SECS}) + {QUARTER_SECS}) % {QUARTER_SECS} AS q,
                {name} AS name, SUM(l.ms) AS spent
         FROM ({SPENT}) l LEFT JOIN tracks t ON t.id = l.track_id
         WHERE name <> '' {stations}
         GROUP BY q, name
         HAVING spent > 0"
    ))?;

    let params = listen_time::spent_params(since, until, listen_time::began(conn)?);
    let rows = stmt.query_map(params, |row| {
        Ok((row.get(0)?, row.get(1)?, ms(row.get(2)?)))
    })?;
    rows.collect()
}

/// One name's time inside one span.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpanName {
    /// Which of the spans asked for.
    pub span: usize,
    pub name: String,
    pub ms: u64,
    /// The first and last stretch counted. Measured time reads as its hour's start.
    pub first: i64,
    pub last: i64,
}

/// Time per name inside each span of `edges`, span `i` holding `[edges[i], edges[i + 1])`, names
/// read as `listen_time::rollup` reads them. Unordered.
pub fn spans_by(conn: &Connection, by: Rollup, edges: &[i64]) -> rusqlite::Result<Vec<SpanName>> {
    let (Some(&since), Some(&until)) = (edges.first(), edges.last()) else {
        return Ok(Vec::new());
    };
    if edges.len() < 2 {
        return Ok(Vec::new());
    }

    let span = span_of("l.at", edges);
    let name = name_of(by);
    let stations = listen_time::station_clause(by);

    let mut stmt = conn.prepare(&format!(
        "SELECT {span} AS span, {name} AS name, SUM(l.ms) AS spent, MIN(l.at), MAX(l.at)
         FROM ({SPENT}) l LEFT JOIN tracks t ON t.id = l.track_id
         WHERE name <> '' {stations}
         GROUP BY span, name
         HAVING spent > 0"
    ))?;

    let params = listen_time::spent_params(since, until, listen_time::began(conn)?);
    let rows = stmt.query_map(params, |row| {
        Ok(SpanName {
            span: row.get::<_, i64>(0)? as usize,
            name: row.get(1)?,
            ms: ms(row.get(2)?),
            first: row.get(3)?,
            last: row.get(4)?,
        })
    })?;
    rows.collect()
}

/// A span's listens: how many, and how many different songs among them. A song is its artist
/// and title ignoring case, as `listen_time::first_heard` reads one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SpanPlays {
    pub plays: u64,
    pub songs: u64,
}

/// One per span of `edges`.
pub fn plays_by_span(conn: &Connection, edges: &[i64]) -> rusqlite::Result<Vec<SpanPlays>> {
    let mut out = vec![SpanPlays::default(); edges.len().saturating_sub(1)];
    let (Some(&since), Some(&until)) = (edges.first(), edges.last()) else {
        return Ok(out);
    };
    if out.is_empty() {
        return Ok(out);
    }

    let span = span_of("played_at", edges);
    let first = listen_time::FIRST_ARTIST;

    let mut stmt = conn.prepare(&format!(
        "SELECT {span} AS span, COUNT(*), COUNT(DISTINCT lower({first}) || char(31) || lower(title))
         FROM listens WHERE played_at >= ?1 AND played_at < ?2
         GROUP BY span"
    ))?;

    let rows = stmt.query_map([since, until], |row| {
        Ok((
            row.get::<_, i64>(0)? as usize,
            ms(row.get(1)?),
            ms(row.get(2)?),
        ))
    })?;

    for row in rows {
        let (ix, plays, songs) = row?;
        out[ix] = SpanPlays { plays, songs };
    }

    Ok(out)
}

/// What a span's time went to by song.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SpanSongs {
    /// Songs with any time, by artist and title ignoring case. A station's untitled stretch is no
    /// song.
    pub heard: u64,
    /// Time on songs first heard inside the span, by `listen_time::first_heard`'s reading of
    /// first.
    pub discovered: u64,
}

/// One per span of `edges`.
///
/// Reads every sighting and every stretch once and matches them here. On 56,000 listens,
/// grouping by song in SQL and joining the stretches back costs 500 ms, and this costs 100.
pub fn songs_by_span(conn: &Connection, edges: &[i64]) -> rusqlite::Result<Vec<SpanSongs>> {
    let mut out = vec![SpanSongs::default(); edges.len().saturating_sub(1)];
    if out.is_empty() {
        return Ok(out);
    }

    // `SEEN` and `SPENT` in one pass: every hour row is both, and a listen is a sighting that
    // carries its track's length only when `SPENT` would count it.
    let mut stmt = conn.prepare_cached(
        "SELECT hour, artist, title, ms FROM listen_time_hourly
         UNION ALL
         SELECT l.played_at, l.artist, l.title,
                CASE WHEN l.origin <> ?1 OR l.played_at < ?2 THEN t.duration_ms END
           FROM listens l LEFT JOIN tracks t ON t.id = l.track_id",
    )?;

    let began = listen_time::began(conn)?;
    let mut rows = stmt.query(rusqlite::params![listens::ORIGIN_LOCAL, began])?;

    // SQLite's lower() folds ASCII only, and `first_heard` groups by it.
    let mut first: HashMap<(String, String), i64> = HashMap::new();
    let mut spent: Vec<(i64, (String, String), u64)> = Vec::new();

    while let Some(row) = rows.next()? {
        let at: i64 = row.get(0)?;
        let title: String = row.get(2)?;
        let length: Option<i64> = row.get(3)?;

        if title.is_empty() {
            continue;
        }

        let song = (
            crate::text_tags::first_name(&row.get::<_, String>(1)?).to_ascii_lowercase(),
            title.to_ascii_lowercase(),
        );

        let seen = first.entry(song.clone()).or_insert(at);
        *seen = (*seen).min(at);

        if let Some(ms) = length.map(ms).filter(|&ms| ms > 0) {
            spent.push((at, song, ms));
        }
    }

    let mut heard: Vec<std::collections::HashSet<&(String, String)>> =
        vec![Default::default(); out.len()];

    for (at, song, ms) in &spent {
        let Some(ix) = span_at(edges, *at) else {
            continue;
        };

        heard[ix].insert(song);
        if first.get(song).and_then(|&at| span_at(edges, at)) == Some(ix) {
            out[ix].discovered += ms;
        }
    }

    for (ix, songs) in heard.iter().enumerate() {
        out[ix].heard = songs.len() as u64;
    }

    Ok(out)
}

/// Time in `[since, until)` by release decade (1990 for the 1990s), oldest first with empty
/// decades left out, and the time with no decade: a track with no year, a station, or a track
/// gone from the library. A track's original year goes first and its own year stands in, as the
/// library's original year columns read.
pub fn decades(
    conn: &Connection,
    since: i64,
    until: i64,
) -> rusqlite::Result<(Vec<(i32, u64)>, u64)> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT CASE WHEN COALESCE(t.original_year, 0) > 0 THEN t.original_year
                     ELSE COALESCE(t.year, 0) END / 10 * 10 AS decade,
                SUM(l.ms)
         FROM ({SPENT}) l LEFT JOIN tracks t ON t.id = l.track_id
         GROUP BY decade
         ORDER BY decade"
    ))?;

    let params = listen_time::spent_params(since, until, listen_time::began(conn)?);
    let rows = stmt.query_map(params, |row| Ok((row.get::<_, i64>(0)?, ms(row.get(1)?))))?;

    let mut out = Vec::new();
    let mut undated = 0;

    for row in rows {
        let (decade, spent) = row?;

        match decade {
            1.. => {
                if spent > 0 {
                    out.push((decade as i32, spent));
                }
            }

            _ => undated += spent,
        }
    }

    Ok((out, undated))
}

/// One listen and the time that went to it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DayListen {
    pub played_at: i64,
    pub track_id: i64,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub ms: u64,
}

/// The listens in `[since, until)`, oldest first, tags as the library reads them.
///
/// A listen rox timed takes its track's measured time from the hours it started in, shared
/// evenly when the track started more than once in an hour. A measured hour of a track with no
/// listen starting in it goes to that track's latest listen before it in the range, a play that
/// ran on. Measured time no listen in the range started on, a play that never counted or one
/// that began before `since`, goes to none. A listen with no measured time counts at its track's
/// length, and nothing once the track is gone.
pub fn listens_timed(
    conn: &Connection,
    since: i64,
    until: i64,
) -> rusqlite::Result<Vec<DayListen>> {
    let mut timed = Vec::new();
    let mut out = Vec::new();
    for (listen, measured) in listens_tagged(conn, since, until)? {
        timed.push(measured);
        out.push(listen);
    }

    let mut hours = conn.prepare_cached(
        "SELECT hour, track_id, SUM(ms) FROM listen_time_hourly
          WHERE hour >= ?1 AND hour < ?2
          GROUP BY hour, track_id",
    )?;
    let hours = hours.query_map([since, until], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, i64>(1)?,
            ms(row.get(2)?),
        ))
    })?;

    for row in hours {
        let (hour, track, spent) = row?;

        let mine = |ix: &usize| timed[*ix] && out[*ix].track_id == track;
        let started: Vec<usize> = (0..out.len())
            .filter(mine)
            .filter(|&ix| listen_time::hour_of(out[ix].played_at) == hour)
            .collect();

        if !started.is_empty() {
            let share = spent / started.len() as u64;
            let rest = spent - share * started.len() as u64;

            for &ix in &started {
                out[ix].ms += share;
            }
            if let Some(&last) = started.last() {
                out[last].ms += rest;
            }
            continue;
        }

        let before = (0..out.len())
            .filter(mine)
            .rfind(|&ix| out[ix].played_at < hour);
        if let Some(ix) = before {
            out[ix].ms += spent;
        }
    }

    Ok(out)
}

/// The listens in `[since, until)`, oldest first, tags as the library reads them, with no time
/// worked out for any of them.
pub fn listens_named(
    conn: &Connection,
    since: i64,
    until: i64,
) -> rusqlite::Result<Vec<DayListen>> {
    let listens = listens_tagged(conn, since, until)?;

    Ok(listens
        .into_iter()
        .map(|(listen, _)| DayListen { ms: 0, ..listen })
        .collect())
}

/// The listens in `[since, until)`, oldest first, each with whether rox timed it. One it didn't
/// time carries its track's length, and one it did carries nothing yet.
fn listens_tagged(
    conn: &Connection,
    since: i64,
    until: i64,
) -> rusqlite::Result<Vec<(DayListen, bool)>> {
    let began = listen_time::began(conn)?;

    let mut stmt = conn.prepare_cached(
        "SELECT l.played_at, l.track_id,
                CASE WHEN t.remote_live THEN l.title ELSE COALESCE(t.title, l.title) END,
                CASE WHEN t.remote_live THEN l.artist ELSE COALESCE(t.artist, l.artist) END,
                CASE WHEN t.remote_live THEN l.album ELSE COALESCE(t.album, l.album) END,
                l.origin = ?3 AND l.played_at >= ?4, t.duration_ms
         FROM listens l LEFT JOIN tracks t ON t.id = l.track_id
         WHERE l.played_at >= ?1 AND l.played_at < ?2
         ORDER BY l.played_at, l.id",
    )?;

    let rows = stmt.query_map(
        rusqlite::params![since, until, listens::ORIGIN_LOCAL, began],
        |row| {
            let measured: bool = row.get(5)?;
            let length: Option<i64> = row.get(6)?;

            Ok((
                DayListen {
                    played_at: row.get(0)?,
                    track_id: row.get(1)?,
                    title: row.get(2)?,
                    artist: row.get(3)?,
                    album: row.get(4)?,
                    ms: if measured { 0 } else { length.map_or(0, ms) },
                },
                measured,
            ))
        },
    )?;

    rows.collect()
}

/// When each artist was last heard before `until`, unix seconds, under the name the library
/// reads for them. A track by several was each of them heard.
pub fn last_heard(conn: &Connection, until: i64) -> rusqlite::Result<HashMap<String, i64>> {
    let mut stmt = conn.prepare_cached(
        "SELECT CASE WHEN t.remote_live THEN l.artist ELSE COALESCE(t.artist, l.artist) END AS name,
                MAX(l.played_at)
         FROM listens l LEFT JOIN tracks t ON t.id = l.track_id
         WHERE l.played_at < ?1
         GROUP BY name",
    )?;

    let rows = stmt.query_map([until], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
    })?;

    let mut out: HashMap<String, i64> = HashMap::new();
    for row in rows {
        let (value, at) = row?;
        for name in listens::names_in(Rollup::Artist, &value) {
            let last = out.entry(name).or_insert(at);
            *last = (*last).max(at);
        }
    }
    Ok(out)
}

/// The album a local track is on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AlbumOf {
    /// The album artist, or the track's own artist where the album names none.
    pub artist: String,
    pub album: String,
    /// How many tracks of it the library holds.
    pub tracks: usize,
}

/// The album of each local track heard in `[since, until)`, by track id. A track with no album
/// is left out.
pub fn albums_heard(
    conn: &Connection,
    since: i64,
    until: i64,
) -> rusqlite::Result<HashMap<i64, AlbumOf>> {
    let mut stmt = conn.prepare_cached(
        "WITH sized AS (
             SELECT id, album,
                    CASE WHEN COALESCE(album_artist, '') <> '' THEN album_artist ELSE artist END
                        AS by
             FROM tracks WHERE source = 'local' AND album <> ''
         ),
         sizes AS (SELECT by, album, COUNT(*) AS tracks FROM sized GROUP BY by, album)
         SELECT s.id, s.by, s.album, z.tracks
         FROM sized s JOIN sizes z ON z.by = s.by AND z.album = s.album
         WHERE s.id IN (SELECT track_id FROM listens WHERE played_at >= ?1 AND played_at < ?2)",
    )?;

    stmt.query_map([since, until], |row| {
        Ok((
            row.get(0)?,
            AlbumOf {
                artist: row.get(1)?,
                album: row.get(2)?,
                tracks: row.get::<_, i64>(3)?.max(0) as usize,
            },
        ))
    })?
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::listen_time::{Context, HOUR_SECS, Spent};

    const HOUR: i64 = 1_765_000_800;

    fn library() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::store::init_schema(&conn).unwrap();
        conn.execute("UPDATE listen_time_since SET began = 0", [])
            .unwrap();
        conn
    }

    fn track(conn: &Connection, artist: &str, title: &str) -> i64 {
        conn.execute(
            "INSERT INTO tracks (source, path, title, artist, album, genre, year, track_no,
                                 duration_ms, size, mtime)
             VALUES ('local', '/m/' || ?2, ?2, ?1, 'B', 'G', 0, 0, 180000, 0, 0)",
            [artist, title],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    fn spent(conn: &Connection, id: i64, artist: &str, title: &str, hour: i64, ms: u64) {
        listen_time::add(
            conn,
            &Spent {
                track_id: id,
                hour,
                ms,
                title: title.into(),
                artist: artist.into(),
                album: "B".into(),
                genre: "G".into(),
                path: format!("/m/{title}"),
                context: Context::None,
            },
        )
        .unwrap();
    }

    #[test]
    fn a_span_holds_its_start_and_not_its_end() {
        let edges = [10, 20, 30];

        assert_eq!(span_at(&edges, 9), None);
        assert_eq!(span_at(&edges, 10), Some(0));
        assert_eq!(span_at(&edges, 19), Some(0));
        assert_eq!(span_at(&edges, 20), Some(1));
        assert_eq!(span_at(&edges, 29), Some(1));
        assert_eq!(span_at(&edges, 30), None);
        assert_eq!(span_at(&[10], 10), None);
        assert_eq!(span_at(&[], 10), None);
    }

    #[test]
    fn spans_split_names_at_their_edges_and_sum_to_the_rollup() {
        let conn = library();
        let id = track(&conn, "Ana Vell", "One");
        let edges = [HOUR, HOUR + 2 * HOUR_SECS, HOUR + 4 * HOUR_SECS];

        spent(&conn, id, "Ana Vell", "One", HOUR - HOUR_SECS, 1);
        spent(&conn, id, "Ana Vell", "One", HOUR, 10);
        spent(&conn, id, "Ana Vell", "One", HOUR + HOUR_SECS, 20);
        spent(&conn, id, "Ana Vell", "One", HOUR + 2 * HOUR_SECS, 40);
        spent(&conn, id, "Ana Vell", "One", HOUR + 4 * HOUR_SECS, 80);

        let mut rows = spans_by(&conn, Rollup::Artist, &edges).unwrap();
        rows.sort_by_key(|row| row.span);
        let read: Vec<(usize, u64, i64, i64)> = rows
            .iter()
            .map(|r| (r.span, r.ms, r.first, r.last))
            .collect();
        assert_eq!(
            read,
            [
                (0, 30, HOUR, HOUR + HOUR_SECS),
                (1, 40, HOUR + 2 * HOUR_SECS, HOUR + 2 * HOUR_SECS),
            ]
        );

        let rollup =
            listen_time::rollup(&conn, Rollup::Artist, edges[0], edges[2], 10, false).unwrap();
        assert_eq!(rollup[0].plays, 70);
        assert!(
            spans_by(&conn, Rollup::Artist, &edges[..1])
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn songs_by_span_find_what_first_heard_finds() {
        let conn = library();
        let old = track(&conn, "Ana Vell", "Old");
        let new = track(&conn, "Bo Strand", "New");
        let edges = [HOUR, HOUR + 2 * HOUR_SECS];

        // Known before the span under other casing, then new inside it.
        spent(&conn, old, "ana vell", "OLD", HOUR - HOUR_SECS, 1_000);
        spent(&conn, old, "Ana Vell", "Old", HOUR, 5_000);
        spent(&conn, new, "Bo Strand", "New", HOUR + HOUR_SECS, 7_000);

        let songs = songs_by_span(&conn, &edges).unwrap();
        assert_eq!(
            songs,
            [SpanSongs {
                heard: 2,
                discovered: 7_000
            }]
        );

        let first = listen_time::first_heard(&conn, edges[0], edges[1], 5).unwrap();
        assert_eq!(first.songs, 1);
    }

    #[test]
    fn an_artist_was_last_heard_at_their_latest_listen_before_the_cut() {
        let conn = library();
        let id = track(&conn, "Ana Vell", "One");
        for at in [HOUR, HOUR + 60, HOUR + HOUR_SECS] {
            conn.execute(
                "INSERT INTO listens (track_id, played_at, title, artist, album, genre, path)
                 VALUES (?1, ?2, 'One', 'Recorded As', 'B', 'G', '')",
                [id, at],
            )
            .unwrap();
        }

        // The library's tag stands in for the one the listen was recorded with.
        let heard = last_heard(&conn, HOUR + HOUR_SECS).unwrap();
        assert_eq!(heard.get("Ana Vell"), Some(&(HOUR + 60)));
        assert_eq!(heard.len(), 1);

        assert!(last_heard(&conn, HOUR).unwrap().is_empty());
    }

    #[test]
    fn a_heard_track_knows_its_album_and_how_many_tracks_it_has() {
        let conn = library();
        let one = track(&conn, "Ana Vell", "One");
        track(&conn, "Ana Vell", "Two");
        let other = track(&conn, "Bo Marsh", "Three");
        for id in [one, other] {
            conn.execute(
                "INSERT INTO listens (track_id, played_at, title, artist, album, genre, path)
                 VALUES (?1, ?2, 'T', 'A', 'B', 'G', '')",
                [id, HOUR],
            )
            .unwrap();
        }

        // Both artists have an album called B, and each is its own.
        let albums = albums_heard(&conn, HOUR, HOUR + 1).unwrap();
        assert_eq!(albums.len(), 2);
        assert_eq!(
            albums[&one],
            AlbumOf {
                artist: "Ana Vell".into(),
                album: "B".into(),
                tracks: 2
            }
        );
        assert_eq!(albums[&other].tracks, 1);

        assert!(albums_heard(&conn, HOUR + 1, HOUR + 2).unwrap().is_empty());
    }

    #[test]
    fn plays_by_span_count_repeats_once_as_songs() {
        let conn = library();
        let id = track(&conn, "Ana Vell", "One");
        for at in [HOUR, HOUR + 60, HOUR + HOUR_SECS] {
            conn.execute(
                "INSERT INTO listens (track_id, played_at, title, artist, album, genre, path)
                 VALUES (?1, ?2, 'One', 'Ana Vell', 'B', 'G', '')",
                [id, at],
            )
            .unwrap();
        }

        let plays = plays_by_span(&conn, &[HOUR, HOUR + HOUR_SECS, HOUR + 2 * HOUR_SECS]).unwrap();
        assert_eq!(
            plays,
            [
                SpanPlays { plays: 2, songs: 1 },
                SpanPlays { plays: 1, songs: 1 }
            ]
        );
    }

    #[test]
    fn a_genre_list_keys_each_genre_once() {
        assert_eq!(
            rollup_keys(Rollup::Genre, "Rock; Jazz; rock", false),
            ["Jazz", "Rock", "rock"]
        );
        assert_eq!(
            rollup_keys(Rollup::Genre, "Rock; Jazz; rock", true),
            ["jazz", "rock"]
        );
        assert_eq!(rollup_keys(Rollup::Artist, "Ana Vell", true), ["ana vell"]);
    }
}
