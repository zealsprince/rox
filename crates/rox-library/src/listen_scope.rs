//! Listening in either measure inside a set of spans, narrowed to some artists. The Stats window
//! reads one artist's slice of its page through here, and the measure its lists don't lead with.

use std::collections::HashMap;

use rusqlite::Connection;
use rusqlite::types::Value;

use crate::listen_time;
use crate::listens::{self, NamePlays, Rollup, TrackPlays};

/// What a read adds up: listens, or milliseconds as `listen_time` counts them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Amount {
    Plays,
    Time,
}

/// Whose listening a read takes, by the name the artist rollup groups under.
#[derive(Clone, Copy, Debug)]
pub enum Artists<'a> {
    All,
    Only(&'a [String]),
    Except(&'a [String]),
}

/// Everything from the first listen on.
pub const EVER: [(i64, i64); 1] = [(i64::MIN, i64::MAX)];

/// The listening inside the `[since, until)` spans in `?1`, read as `l` with its `amount`.
const PLAYS: &str = "SELECT l.played_at AS at, l.track_id, l.title, l.artist, l.album, l.genre,
            l.path, l.source, 1 AS amount
       FROM json_each(?1) d
       JOIN listens l ON l.played_at >= json_extract(d.value, '$[0]')
                     AND l.played_at < json_extract(d.value, '$[1]')";

/// `listen_time::SPENT` over the spans in `?1`: measured hours, and a track's length for a
/// listen with nothing measured. `?2` is the local origin and `?3` when measuring began.
const TIME: &str = "SELECT h.hour AS at, h.track_id, h.title, h.artist, h.album, h.genre,
            h.path, h.source, h.ms AS amount
       FROM json_each(?1) d
       JOIN listen_time_hourly h ON h.hour >= json_extract(d.value, '$[0]')
                                AND h.hour < json_extract(d.value, '$[1]')
     UNION ALL
     SELECT l.played_at, l.track_id, l.title, l.artist, l.album, l.genre, l.path, l.source,
            t.duration_ms
       FROM json_each(?1) d
       JOIN listens l ON l.played_at >= json_extract(d.value, '$[0]')
                     AND l.played_at < json_extract(d.value, '$[1]')
       JOIN tracks t ON t.id = l.track_id
      WHERE l.origin <> ?2 OR l.played_at < ?3";

fn source(amount: Amount) -> &'static str {
    match amount {
        Amount::Plays => PLAYS,
        Amount::Time => TIME,
    }
}

/// The filter on the artist a row groups under, with the names as a JSON list in `?{at}`. All
/// is an empty exception, so every statement takes the same parameters.
pub(crate) fn artist_clause(artists: Artists, at: usize) -> String {
    let test = match artists {
        Artists::Only(_) => "IN",
        Artists::All | Artists::Except(_) => "NOT IN",
    };

    format!("COALESCE(t.artist, l.artist) {test} (SELECT value FROM json_each(?{at}))")
}

pub(crate) fn names_json(artists: Artists) -> String {
    let names = match artists {
        Artists::All => &[][..],
        Artists::Only(names) | Artists::Except(names) => names,
    };

    serde_json::to_string(names).unwrap_or_else(|_| "[]".into())
}

fn spans_json(spans: &[(i64, i64)]) -> String {
    let pairs: Vec<[i64; 2]> = spans.iter().map(|&(since, until)| [since, until]).collect();

    serde_json::to_string(&pairs).unwrap_or_else(|_| "[]".into())
}

/// `?1` to `?4` of a read over `source`. Plays leave `?2` and `?3` unread.
fn params(
    conn: &Connection,
    spans: &[(i64, i64)],
    artists: Artists,
) -> rusqlite::Result<Vec<Value>> {
    Ok(vec![
        spans_json(spans).into(),
        listens::ORIGIN_LOCAL.to_string().into(),
        listen_time::began(conn)?.into(),
        names_json(artists).into(),
    ])
}

/// Every artist value the listening holds an artist's name in: the name itself, the lists of
/// several artists it's one of, and with `fold` the ones that differ from those only by case.
pub fn spellings(conn: &Connection, name: &str, fold: bool) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare_cached(
        "SELECT COALESCE(t.artist, l.artist) AS name FROM listens l
           LEFT JOIN tracks t ON t.id = l.track_id
          WHERE ?1 OR instr(name, ';') > 0
         UNION
         SELECT COALESCE(t.artist, h.artist) AS name FROM listen_time_hourly h
           LEFT JOIN tracks t ON t.id = h.track_id
          WHERE ?1 OR instr(name, ';') > 0",
    )?;
    let rows = stmt.query_map([fold], |row| row.get::<_, String>(0))?;

    let mut out = Vec::new();
    for spelled in rows {
        let spelled = spelled?;
        if crate::projection::artist_has(&spelled, name, fold) {
            out.push(spelled);
        }
    }

    if !out.iter().any(|spelled| spelled == name) {
        out.push(name.to_string());
    }
    Ok(out)
}

/// When each stretch of the artists' listening began and its amount, oldest first. A listen is
/// one stretch of one, and measured time is one stretch per track and hour.
pub fn moments(
    conn: &Connection,
    amount: Amount,
    artists: Artists,
) -> rusqlite::Result<Vec<(i64, u64)>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT l.at, l.amount FROM ({}) l LEFT JOIN tracks t ON t.id = l.track_id
         WHERE {}
         ORDER BY l.at",
        source(amount),
        artist_clause(artists, 4),
    ))?;

    let rows = stmt.query_map(
        rusqlite::params_from_iter(params(conn, &EVER, artists)?),
        |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?.max(0) as u64)),
    )?;
    rows.collect()
}

/// `listens::rollup` and `listen_time::rollup` over spans and artists, `plays` holding the
/// amount. Each measure keeps its own rule on stations, as those do.
pub fn rollup(
    conn: &Connection,
    amount: Amount,
    by: Rollup,
    spans: &[(i64, i64)],
    artists: Artists,
    limit: usize,
    fold: bool,
) -> rusqlite::Result<Vec<NamePlays>> {
    let (column, sub) = listens::rollup_columns(by);
    let clip = listens::rollup_clip(by, limit, fold);
    let stations = match amount {
        Amount::Plays => String::new(),
        Amount::Time => listen_time::station_clause(by),
    };

    let mut stmt = conn.prepare_cached(&format!(
        "SELECT COALESCE(t.{column}, l.{column}) AS name, {sub}, SUM(l.amount) AS spent,
                COALESCE(MAX(CASE WHEN t.source = 'local' THEN t.path END), MAX(l.path)) AS art
         FROM ({}) l LEFT JOIN tracks t ON t.id = l.track_id
         WHERE name <> '' AND {} {stations}
         GROUP BY name
         HAVING spent > 0
         ORDER BY spent DESC, name LIMIT ?5",
        source(amount),
        artist_clause(artists, 4),
    ))?;

    let mut values = params(conn, spans, artists)?;
    values.push(clip.into());

    let rows = stmt.query_map(rusqlite::params_from_iter(values), listens::name_plays_row)?;
    let groups: Vec<NamePlays> = rows.collect::<Result<_, _>>()?;

    Ok(listens::merge_rollup(by, groups, limit, fold))
}

/// `listens::top_tracks` and `listen_time::top_tracks` over spans and artists. Plays rank only
/// songs heard more than once, as the unnarrowed list does.
pub fn top_tracks(
    conn: &Connection,
    amount: Amount,
    spans: &[(i64, i64)],
    artists: Artists,
    limit: usize,
) -> rusqlite::Result<Vec<TrackPlays>> {
    let (untitled, least) = match amount {
        Amount::Plays => ("", "COUNT(*) > 1"),
        Amount::Time => (
            "AND NOT (COALESCE(t.remote_live, 0) AND l.title = '')",
            "SUM(l.amount) > 0",
        ),
    };

    let mut stmt = conn.prepare_cached(&format!(
        "SELECT l.track_id, SUM(l.amount) AS spent, MAX(l.at), {}
         FROM ({}) l LEFT JOIN tracks t ON t.id = l.track_id
         WHERE {} {untitled}
         GROUP BY {}
         HAVING {least}
         ORDER BY spent DESC, MAX(l.at) DESC LIMIT ?5",
        listens::SNAPSHOT_COLUMNS,
        source(amount),
        artist_clause(artists, 4),
        listens::SONG_GROUP,
    ))?;

    let mut values = params(conn, spans, artists)?;
    values.push((limit as i64).into());

    let rows = stmt.query_map(rusqlite::params_from_iter(values), listens::track_plays_row)?;
    rows.collect()
}

/// Each song row's amount inside the spans, in the order the rows come. A station's row is its
/// song, as the top tracks group them.
pub fn track_amounts(
    conn: &Connection,
    amount: Amount,
    spans: &[(i64, i64)],
    rows: &[TrackPlays],
) -> rusqlite::Result<Vec<u64>> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }

    let mut stmt = conn.prepare_cached(&format!(
        "SELECT l.track_id, CASE WHEN t.remote_live THEN l.artist END,
                CASE WHEN t.remote_live THEN l.title END, SUM(l.amount)
         FROM ({}) l LEFT JOIN tracks t ON t.id = l.track_id
         WHERE l.track_id IN (SELECT value FROM json_each(?4))
         GROUP BY {}",
        source(amount),
        listens::SONG_GROUP,
    ))?;

    let ids: Vec<i64> = rows.iter().map(|row| row.track_id).collect();
    let mut values = params(conn, spans, Artists::All)?;
    values[3] = serde_json::to_string(&ids).unwrap_or_default().into();

    type Song = (i64, Option<String>, Option<String>);
    let found = stmt.query_map(rusqlite::params_from_iter(values), |row| {
        Ok((
            (row.get(0)?, row.get(1)?, row.get(2)?),
            row.get::<_, i64>(3)?.max(0) as u64,
        ))
    })?;
    let found: HashMap<Song, u64> = found.collect::<Result<_, _>>()?;

    Ok(rows
        .iter()
        .map(|row| {
            let song = match row.live {
                true => (
                    row.track_id,
                    Some(row.artist.clone()),
                    Some(row.title.clone()),
                ),
                false => (row.track_id, None, None),
            };
            found.get(&song).copied().unwrap_or(0)
        })
        .collect())
}

/// `listens::recent` narrowed to artists.
pub fn recent(
    conn: &Connection,
    since: i64,
    until: i64,
    artists: Artists,
    limit: usize,
) -> rusqlite::Result<Vec<TrackPlays>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT l.track_id, 1, l.played_at, {}
         FROM listens l LEFT JOIN tracks t ON t.id = l.track_id
         WHERE l.played_at >= ?1 AND l.played_at < ?2 AND {}
         ORDER BY l.played_at DESC, l.id DESC LIMIT ?4",
        listens::SNAPSHOT_COLUMNS,
        artist_clause(artists, 3),
    ))?;

    let values: [Value; 4] = [
        since.into(),
        until.into(),
        names_json(artists).into(),
        (limit as i64).into(),
    ];
    let rows = stmt.query_map(values, listens::track_plays_row)?;
    rows.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::listen_time::{Context, Spent};
    use crate::listens::Listen;

    const HOUR: i64 = 1_765_000_800;
    const DAY: i64 = 86_400;

    fn library() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        crate::store::init_schema(&conn).unwrap();
        conn
    }

    fn track(conn: &Connection, path: &str, artist: &str, album: &str, genre: &str) -> i64 {
        conn.execute(
            "INSERT INTO tracks (source, path, title, artist, album, genre, year, track_no,
                                 duration_ms, size, mtime)
             VALUES ('local', ?1, ?1, ?2, ?3, ?4, 0, 0, 180000, 0, 0)",
            rusqlite::params![path, artist, album, genre],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    /// An estimated listen, which has nothing measured and counts at its track's length.
    fn listen(conn: &Connection, track_id: i64, played_at: i64) {
        let (title, artist, album, genre): (String, String, String, String) = conn
            .query_row(
                "SELECT title, artist, album, genre FROM tracks WHERE id = ?1",
                [track_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        listens::append(
            conn,
            &Listen {
                track_id,
                played_at,
                title,
                artist,
                album,
                genre,
                path: String::new(),
            },
        )
        .unwrap();
        conn.execute(
            "UPDATE listens SET origin = 'estimate' WHERE id = last_insert_rowid()",
            [],
        )
        .unwrap();
    }

    fn names(rows: &[NamePlays]) -> Vec<(&str, u64)> {
        rows.iter().map(|r| (r.name.as_str(), r.plays)).collect()
    }

    fn only(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn an_unnarrowed_rollup_reads_as_each_measures_own() {
        let conn = library();
        let a = track(&conn, "/m/a.flac", "A", "One", "Rock");
        let b = track(&conn, "/m/b.flac", "B", "Two", "Jazz; Rock");
        for (id, at) in [(a, HOUR), (a, HOUR + 60), (b, HOUR + 120), (b, HOUR + DAY)] {
            listen(&conn, id, at);
        }
        listen_time::add(
            &conn,
            &Spent {
                track_id: b,
                hour: HOUR,
                ms: 90_000,
                title: "/m/b.flac".into(),
                artist: "B".into(),
                album: "Two".into(),
                genre: "Jazz; Rock".into(),
                path: "/m/b.flac".into(),
                context: Context::None,
            },
        )
        .unwrap();

        let span = [(HOUR, HOUR + DAY)];
        for by in [Rollup::Artist, Rollup::Album, Rollup::Genre] {
            let plays = rollup(&conn, Amount::Plays, by, &span, Artists::All, 10, false).unwrap();
            let time = rollup(&conn, Amount::Time, by, &span, Artists::All, 10, false).unwrap();

            let own_plays = listens::rollup(&conn, by, HOUR, HOUR + DAY, 10, false).unwrap();
            let own_time = listen_time::rollup(&conn, by, HOUR, HOUR + DAY, 10, false).unwrap();
            assert_eq!(names(&plays), names(&own_plays));
            assert_eq!(names(&time), names(&own_time));
        }
    }

    #[test]
    fn a_rollup_narrows_to_an_artist_and_leaves_one_out() {
        let conn = library();
        let a = track(&conn, "/m/a.flac", "A", "One", "Rock");
        let a2 = track(&conn, "/m/a2.flac", "a", "Other", "Pop");
        let b = track(&conn, "/m/b.flac", "B", "Two", "Jazz");
        for (id, at) in [(a, HOUR), (a, HOUR + 1), (a2, HOUR + 2), (b, HOUR + 3)] {
            listen(&conn, id, at);
        }

        let spelled = spellings(&conn, "A", true).unwrap();
        let mut sorted = spelled.clone();
        sorted.sort();
        assert_eq!(sorted, ["A", "a"], "folding takes every case of the name");
        assert_eq!(spellings(&conn, "A", false).unwrap(), ["A"]);

        let albums = rollup(
            &conn,
            Amount::Plays,
            Rollup::Album,
            &EVER,
            Artists::Only(&spelled),
            10,
            true,
        )
        .unwrap();
        assert_eq!(names(&albums), [("One", 2), ("Other", 1)]);

        let others = rollup(
            &conn,
            Amount::Plays,
            Rollup::Artist,
            &EVER,
            Artists::Except(&spelled),
            10,
            true,
        )
        .unwrap();
        assert_eq!(names(&others), [("B", 1)]);
    }

    #[test]
    fn a_rollup_over_days_counts_only_inside_them() {
        let conn = library();
        let a = track(&conn, "/m/a.flac", "A", "One", "Rock");
        let b = track(&conn, "/m/b.flac", "B", "Two", "Jazz");
        let c = track(&conn, "/m/c.flac", "C", "Three", "Jazz");

        // A on days 0 and 2, B beside it on both, C only on day 1.
        for (id, at) in [
            (a, HOUR),
            (b, HOUR + 60),
            (c, HOUR + DAY),
            (c, HOUR + DAY + 60),
            (a, HOUR + 2 * DAY),
            (b, HOUR + 2 * DAY + 60),
        ] {
            listen(&conn, id, at);
        }

        let days = [(HOUR, HOUR + DAY), (HOUR + 2 * DAY, HOUR + 3 * DAY)];
        let besides = only(&["A"]);
        for amount in [Amount::Plays, Amount::Time] {
            let alongside = rollup(
                &conn,
                amount,
                Rollup::Artist,
                &days,
                Artists::Except(&besides),
                10,
                false,
            )
            .unwrap();
            let names: Vec<&str> = alongside.iter().map(|r| r.name.as_str()).collect();
            assert_eq!(names, ["B"], "C was never heard on A's days");
        }
    }

    #[test]
    fn moments_hold_every_listen_and_hour_of_an_artist() {
        let conn = library();
        let a = track(&conn, "/m/a.flac", "A", "One", "Rock");
        let b = track(&conn, "/m/b.flac", "B", "Two", "Jazz");
        listen(&conn, a, HOUR + 10);
        listen(&conn, b, HOUR + 20);
        listen(&conn, a, HOUR + 30);

        let artist = only(&["A"]);
        let plays = moments(&conn, Amount::Plays, Artists::Only(&artist)).unwrap();
        assert_eq!(plays, [(HOUR + 10, 1), (HOUR + 30, 1)]);

        let time = moments(&conn, Amount::Time, Artists::Only(&artist)).unwrap();
        assert_eq!(time, [(HOUR + 10, 180_000), (HOUR + 30, 180_000)]);
    }

    #[test]
    fn top_tracks_narrow_and_carry_the_other_measure() {
        let conn = library();
        let a = track(&conn, "/m/a.flac", "A", "One", "Rock");
        let a2 = track(&conn, "/m/a2.flac", "A", "One", "Rock");
        let b = track(&conn, "/m/b.flac", "B", "Two", "Jazz");
        for (id, at) in [(a, HOUR), (a, HOUR + 1), (a, HOUR + 2), (a2, HOUR + 3)] {
            listen(&conn, id, at);
        }
        for at in 0..5 {
            listen(&conn, b, HOUR + 10 + at);
        }

        let artist = only(&["A"]);
        let plays = top_tracks(&conn, Amount::Plays, &EVER, Artists::Only(&artist), 10).unwrap();
        assert_eq!(
            plays
                .iter()
                .map(|r| (r.track_id, r.plays))
                .collect::<Vec<_>>(),
            [(a, 3)],
            "a song heard once is no repeat"
        );

        let time = top_tracks(&conn, Amount::Time, &EVER, Artists::Only(&artist), 10).unwrap();
        assert_eq!(
            time.iter()
                .map(|r| (r.track_id, r.plays))
                .collect::<Vec<_>>(),
            [(a, 540_000), (a2, 180_000)]
        );

        assert_eq!(
            track_amounts(&conn, Amount::Plays, &EVER, &time).unwrap(),
            [3, 1]
        );
        assert_eq!(
            track_amounts(&conn, Amount::Time, &[(HOUR, HOUR + 2)], &plays).unwrap(),
            [360_000],
            "only the listens inside the span count"
        );
    }

    #[test]
    fn recent_listens_narrow_to_an_artist() {
        let conn = library();
        let a = track(&conn, "/m/a.flac", "A", "One", "Rock");
        let b = track(&conn, "/m/b.flac", "B", "Two", "Jazz");
        listen(&conn, a, HOUR);
        listen(&conn, b, HOUR + 1);
        listen(&conn, a, HOUR + 2);

        let artist = only(&["A"]);
        let rows = recent(&conn, 0, i64::MAX, Artists::Only(&artist), 10).unwrap();
        assert_eq!(
            rows.iter().map(|r| r.last_played).collect::<Vec<_>>(),
            [HOUR + 2, HOUR]
        );
    }
}
