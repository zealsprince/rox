//! The parts of the Stats window's page past what each measure reads on its own: the other
//! measure beside every figure, the change against the time before, and the page narrowed to
//! one artist.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::mem::take;

use chrono::TimeZone;
use rox_library::listen_reach;
use rox_library::listen_scope::{self, Amount, Artists};
use rox_library::listen_time;
use rox_library::listens::{self, NamePlays, Rollup, TrackPlays};
use rox_library::rusqlite::{self, Connection};

use crate::catalog::{ListenAsk, ListenStats, Measure};
use crate::recap;

const DAY: i64 = 86_400;

/// The cards' spans, as `[since, until)` before `now`, and the span of the same length before.
fn cards(now: i64) -> [((i64, i64), (i64, i64)); 3] {
    [7, 30, 365].map(|days| {
        let len = days * DAY;
        ((now - len, i64::MAX), (now - 2 * len, now - len))
    })
}

/// The measure asked for and the other one.
fn amounts(measure: Measure) -> (Amount, Amount) {
    match measure {
        Measure::Plays => (Amount::Plays, Amount::Time),
        Measure::Time => (Amount::Time, Amount::Plays),
    }
}

fn total(conn: &Connection, amount: Amount, (since, until): (i64, i64)) -> rusqlite::Result<u64> {
    match amount {
        Amount::Plays => listens::count_between(conn, since, until),
        Amount::Time => listen_time::total_between(conn, since, until),
    }
}

/// The key a row is found by in another list of the same names.
fn key(name: &str, fold: bool) -> String {
    match fold {
        true => name.to_lowercase(),
        false => name.to_string(),
    }
}

/// Each of `lead`'s rows' amount in `other`, which holds every name.
fn others(lead: &[NamePlays], other: &[NamePlays], fold: bool) -> Vec<u64> {
    let found: HashMap<String, u64> = other
        .iter()
        .map(|row| (key(&row.name, fold), row.plays))
        .collect();

    lead.iter()
        .map(|row| found.get(&key(&row.name, fold)).copied().unwrap_or(0))
        .collect()
}

/// A whole ranking by time down to its first `limit` names that hold a play in `plays`. A
/// track that was skipped leaves seconds and no play, and those would rank its artist at zero
/// minutes.
fn played(ranked: Vec<NamePlays>, plays: &[NamePlays], limit: usize, fold: bool) -> Vec<NamePlays> {
    let heard: HashSet<String> = plays
        .iter()
        .filter(|row| row.plays > 0)
        .map(|row| key(&row.name, fold))
        .collect();

    ranked
        .into_iter()
        .filter(|row| heard.contains(&key(&row.name, fold)))
        .take(limit)
        .collect()
}

/// What a list of names ranks: names grouped `by`, in `spans`, of `artists`, the `limit` biggest.
#[derive(Clone, Copy)]
struct Ranked<'a> {
    by: Rollup,
    spans: &'a [(i64, i64)],
    artists: Artists<'a>,
    limit: usize,
}

/// Each of `rows`' amount in the other measure, `rows` being `list` by the `lead` measure. By
/// time the rows come back as only the names with a play: see `played`.
fn beside_names(
    conn: &Connection,
    (lead, other): (Amount, Amount),
    fold: bool,
    list: Ranked,
    rows: Vec<NamePlays>,
) -> rusqlite::Result<(Vec<NamePlays>, Vec<u64>)> {
    let whole = |amount| {
        let Ranked {
            by, spans, artists, ..
        } = list;
        listen_scope::rollup(conn, amount, by, spans, artists, usize::MAX, fold)
    };

    let every = whole(other)?;
    let beside = others(&rows, &every, fold);
    if lead == Amount::Plays || !beside.contains(&0) {
        return Ok((rows, beside));
    }

    // A name gives up its place, so the ones past the limit are read to fill it.
    let rows = played(whole(lead)?, &every, list.limit, fold);
    let beside = others(&rows, &every, fold);

    Ok((rows, beside))
}

/// `beside_names` for songs, `rows` being the `limit` biggest by the `lead` measure.
fn beside_tracks(
    conn: &Connection,
    (lead, other): (Amount, Amount),
    spans: &[(i64, i64)],
    artists: Artists,
    limit: usize,
    mut rows: Vec<TrackPlays>,
) -> rusqlite::Result<(Vec<TrackPlays>, Vec<u64>)> {
    // Reads further down the ranking until enough songs with a play turn up, or it ends.
    let mut reach = limit;
    loop {
        let beside = listen_scope::track_amounts(conn, other, spans, &rows)?;
        if lead == Amount::Plays || !beside.contains(&0) {
            return Ok((rows, beside));
        }

        let ended = rows.len() < reach;
        let kept: Vec<(TrackPlays, u64)> = rows
            .into_iter()
            .zip(beside)
            .filter(|(_, plays)| *plays > 0)
            .take(limit)
            .collect();
        if kept.len() == limit || ended {
            return Ok(kept.into_iter().unzip());
        }

        reach = reach.saturating_mul(4);
        rows = listen_scope::top_tracks(conn, lead, spans, artists, reach)?;
    }
}

const BY_TIME: (Amount, Amount) = (Amount::Time, Amount::Plays);

/// The `limit` biggest names by time in a span, only those with a play: see `played`.
pub(crate) fn played_names(
    conn: &Connection,
    by: Rollup,
    span: (i64, i64),
    limit: usize,
    fold: bool,
) -> rusqlite::Result<Vec<NamePlays>> {
    let list = Ranked {
        by,
        spans: &[span],
        artists: Artists::All,
        limit,
    };

    let rows = listen_scope::rollup(
        conn,
        Amount::Time,
        by,
        list.spans,
        list.artists,
        limit,
        fold,
    )?;
    Ok(beside_names(conn, BY_TIME, fold, list, rows)?.0)
}

/// `played_names` for songs.
pub(crate) fn played_tracks(
    conn: &Connection,
    span: (i64, i64),
    limit: usize,
) -> rusqlite::Result<Vec<TrackPlays>> {
    let (spans, all) = ([span], Artists::All);

    let rows = listen_scope::top_tracks(conn, Amount::Time, &spans, all, limit)?;
    Ok(beside_tracks(conn, BY_TIME, &spans, all, limit, rows)?.0)
}

/// How many places each row rose against `before`, a whole ranking. None for a name `before`
/// doesn't hold.
fn moves(rows: &[NamePlays], before: &[NamePlays], fold: bool) -> Vec<Option<i64>> {
    let places: HashMap<String, usize> = before
        .iter()
        .enumerate()
        .map(|(ix, row)| (key(&row.name, fold), ix))
        .collect();

    rows.iter()
        .enumerate()
        .map(|(ix, row)| {
            let was = places.get(&key(&row.name, fold))?;
            Some(*was as i64 - ix as i64)
        })
        .collect()
}

/// The whole page's other measure, changes and library reach, onto what its measure read.
pub(crate) fn fill(
    conn: &Connection,
    ask: &ListenAsk,
    stats: &mut ListenStats,
) -> rusqlite::Result<()> {
    let (lead, other) = amounts(ask.measure);
    let range = [(ask.since, ask.until)];
    let names = |by, limit, rows| {
        let list = Ranked {
            by,
            spans: &range,
            artists: Artists::All,
            limit,
        };
        beside_names(conn, (lead, other), ask.fold, list, rows)
    };

    let [week, month, year] = cards(ask.now);
    stats.week_before = total(conn, lead, week.1)?;
    stats.month_before = total(conn, lead, month.1)?;
    stats.year_before = total(conn, lead, year.1)?;
    stats.before = ask.before.map(|span| total(conn, lead, span)).transpose()?;
    stats.other_total = total(conn, other, (ask.since, ask.until))?;
    stats.first = match lead {
        Amount::Plays => listens::earliest(conn)?,
        Amount::Time => listen_time::earliest(conn)?,
    };

    (stats.artists, stats.artists_other) =
        names(Rollup::Artist, ask.names, take(&mut stats.artists))?;
    (stats.albums, stats.albums_other) = names(Rollup::Album, ask.names, take(&mut stats.albums))?;
    (stats.genres, stats.genres_other) = names(Rollup::Genre, ask.genres, take(&mut stats.genres))?;
    (stats.top_tracks, stats.tracks_other) = beside_tracks(
        conn,
        (lead, other),
        &range,
        Artists::All,
        ask.names,
        take(&mut stats.top_tracks),
    )?;

    if let Some(span) = ask.before {
        let ranked = listen_scope::rollup(
            conn,
            lead,
            Rollup::Artist,
            &[span],
            Artists::All,
            usize::MAX,
            ask.fold,
        )?;

        // With nothing heard before, every row would read as new.
        if !ranked.is_empty() {
            stats.artist_moves = moves(&stats.artists, &ranked, ask.fold);
        }
    }

    if ask.since > 0 {
        let earlier = listen_scope::rollup(
            conn,
            lead,
            Rollup::Artist,
            &[(0, ask.since)],
            Artists::All,
            usize::MAX,
            ask.fold,
        )?;
        stats.artists_new = unheard(&stats.artists, &earlier, ask.fold);
    }

    stats.reach = Some(listen_reach::reach(conn, ask.now - 365 * DAY)?);
    Ok(())
}

/// Where a play of each name on the page comes from.
pub(crate) fn fill_sources(
    conn: &Connection,
    ask: &ListenAsk,
    stats: &mut ListenStats,
) -> rusqlite::Result<()> {
    let from = |by, rows: &[NamePlays]| -> rusqlite::Result<Vec<Option<String>>> {
        rows.iter()
            .map(|row| {
                let found =
                    listens::tracks_for_name(conn, by, &row.name, 1, ask.fold, &ask.streams)?;
                Ok(found.map(|tracks| tracks.source))
            })
            .collect()
    };

    stats.artists_from = from(Rollup::Artist, &stats.artists)?;
    stats.albums_from = from(Rollup::Album, &stats.albums)?;
    stats.genres_from = from(Rollup::Genre, &stats.genres)?;
    Ok(())
}

/// Whether each of `rows` is missing from `earlier`, everything heard before them. Empty when
/// `earlier` is, since every row would be new.
fn unheard(rows: &[NamePlays], earlier: &[NamePlays], fold: bool) -> Vec<bool> {
    if earlier.is_empty() {
        return Vec::new();
    }

    let heard: HashSet<String> = earlier.iter().map(|row| key(&row.name, fold)).collect();

    rows.iter()
        .map(|row| !heard.contains(&key(&row.name, fold)))
        .collect()
}

/// The sum of the amounts at `[since, until)`.
fn sum(moments: &[(i64, u64)], (since, until): (i64, i64)) -> u64 {
    moments
        .iter()
        .filter(|(at, _)| *at >= since && *at < until)
        .map(|(_, amount)| amount)
        .sum()
}

/// `[since, until)` of each local day anything in `ats` falls on inside it, back to back days
/// joined into one span.
fn local_days<Tz: TimeZone>(
    ats: impl Iterator<Item = i64>,
    since: i64,
    until: i64,
    tz: &Tz,
) -> Vec<(i64, i64)> {
    let dates: BTreeSet<_> = ats
        .filter(|at| *at >= since && *at < until)
        .filter_map(|at| recap::local(at, tz))
        .map(|at| at.date_naive())
        .collect();

    let mut spans: Vec<(i64, i64)> = Vec::new();
    for date in dates {
        let Some((start, end)) = recap::span_bounds(date, 1, since, until, tz) else {
            continue;
        };

        match spans.last_mut() {
            Some(last) if last.1 == start => last.1 = end,
            _ => spans.push((start, end)),
        }
    }
    spans
}

/// The page narrowed to one artist. Its totals and bars add up the artist's own listening;
/// its artist list is the others heard on the artist's local days, by their amount on them.
pub(crate) fn artist_stats<Tz: TimeZone>(
    conn: &Connection,
    ask: &ListenAsk,
    name: &str,
    tz: &Tz,
) -> rusqlite::Result<ListenStats> {
    let (lead, other) = amounts(ask.measure);
    let (since, until) = (ask.since, ask.until);
    let range = [(since, until)];

    let spelled = listen_scope::spellings(conn, name, ask.fold)?;
    let only = Artists::Only(&spelled);
    let led = listen_scope::moments(conn, lead, only)?;
    let beside = listen_scope::moments(conn, other, only)?;

    let ats = led.iter().chain(&beside).map(|(at, _)| *at);
    let days = local_days(ats, since, until, tz);

    let names = |by, spans: &[(i64, i64)], artists, limit| {
        let rows = listen_scope::rollup(conn, lead, by, spans, artists, limit, ask.fold)?;
        let list = Ranked {
            by,
            spans,
            artists,
            limit,
        };
        beside_names(conn, (lead, other), ask.fold, list, rows)
    };
    let (artists, artists_other) =
        names(Rollup::Artist, &days, Artists::Except(&spelled), ask.names)?;
    let (albums, albums_other) = names(Rollup::Album, &range, only, ask.names)?;
    let (genres, genres_other) = names(Rollup::Genre, &range, only, ask.genres)?;

    let top_tracks = listen_scope::top_tracks(conn, lead, &range, only, ask.names)?;
    let (top_tracks, tracks_other) =
        beside_tracks(conn, (lead, other), &range, only, ask.names, top_tracks)?;

    let bars = ask
        .chart
        .windows(2)
        .map(|bar| sum(&led, (bar[0], bar[1].min(until))))
        .collect();

    let [week, month, year] = cards(ask.now);
    Ok(ListenStats {
        week: sum(&led, week.0),
        month: sum(&led, month.0),
        year: sum(&led, year.0),
        total: sum(&led, (i64::MIN, i64::MAX)),
        range_total: sum(&led, (since, until)),
        imported: listens::tally(conn)?.imported,
        bars,
        artists,
        albums,
        genres,
        top_tracks,
        recents: listen_scope::recent(conn, since, until, only, ask.recents)?,
        week_before: sum(&led, week.1),
        month_before: sum(&led, month.1),
        year_before: sum(&led, year.1),
        before: ask.before.map(|span| sum(&led, span)),
        other_total: sum(&beside, (since, until)),
        first: led.first().map(|(at, _)| *at),
        artists_other,
        albums_other,
        genres_other,
        tracks_other,
        ..ListenStats::default()
    })
}

#[cfg(test)]
mod tests {
    use chrono::FixedOffset;

    use super::*;

    fn row(name: &str, plays: u64) -> NamePlays {
        NamePlays {
            name: name.into(),
            sub: String::new(),
            plays,
            art: String::new(),
        }
    }

    #[test]
    fn a_row_finds_its_other_amount_by_name_folded_or_not() {
        let lead = [row("Abba", 3), row("Gone", 1)];
        let other = [row("ABBA", 90), row("Zed", 4)];

        assert_eq!(others(&lead, &other, true), [90, 0]);
        assert_eq!(others(&lead, &other, false), [0, 0]);
    }

    #[test]
    fn a_name_is_new_when_nothing_earlier_holds_it() {
        let now = [row("A", 9), row("b", 5), row("C", 2)];
        let earlier = [row("B", 7), row("C", 4)];

        assert_eq!(unheard(&now, &earlier, true), [true, false, false]);
        assert_eq!(unheard(&now, &earlier, false), [true, true, false]);
        assert!(unheard(&now, &[], false).is_empty());
    }

    #[test]
    fn a_rank_moves_by_the_places_it_rose() {
        let now = [row("A", 9), row("B", 5), row("C", 2)];
        let before = [row("B", 7), row("C", 4), row("A", 1)];

        assert_eq!(moves(&now, &before, false), [Some(2), Some(-1), Some(-1)]);
        assert_eq!(
            moves(&[row("New", 1)], &before, false),
            [None],
            "a name with no rank before has nowhere to move from"
        );
    }

    #[test]
    fn a_page_narrowed_to_an_artist_adds_up_its_own_listening() {
        let conn = Connection::open_in_memory().unwrap();
        rox_library::store::init_schema(&conn).unwrap();

        let now = 1_765_065_600;
        let heard = |artist: &str, album: &str, at: i64| {
            let listen = listens::Listen {
                track_id: 0,
                played_at: at,
                title: format!("{artist} song"),
                artist: artist.into(),
                album: album.into(),
                genre: "Rock".into(),
                path: String::new(),
            };
            listens::append(&conn, &listen).unwrap();
        };

        // A three times this week and once the week before, B beside it on one day, C alone.
        heard("A", "One", now - DAY);
        heard("A", "One", now - DAY + 60);
        heard("B", "Two", now - DAY + 120);
        heard("A", "Other", now - 3 * DAY);
        heard("A", "One", now - 10 * DAY);
        heard("C", "Three", now - 5 * DAY);

        let ask = ListenAsk {
            now,
            since: now - 7 * DAY,
            until: i64::MAX,
            chart: vec![now - 7 * DAY, now - 2 * DAY, now],
            names: 10,
            genres: 10,
            recents: 10,
            songs: 0,
            fold: false,
            measure: Measure::Plays,
            before: Some((now - 14 * DAY, now - 7 * DAY)),
            artist: Some("A".into()),
            streams: Vec::new(),
        };
        let stats = artist_stats(&conn, &ask, "A", &chrono::Utc).unwrap();

        assert_eq!((stats.week, stats.week_before, stats.total), (3, 1, 4));
        assert_eq!((stats.range_total, stats.before), (3, Some(1)));
        assert_eq!(stats.bars, [1, 2]);
        assert_eq!(
            stats
                .albums
                .iter()
                .map(|r| (r.name.as_str(), r.plays))
                .collect::<Vec<_>>(),
            [("One", 2), ("Other", 1)]
        );
        assert_eq!(
            stats
                .artists
                .iter()
                .map(|r| r.name.as_str())
                .collect::<Vec<_>>(),
            ["B"],
            "C was heard, but never on a day A was"
        );
        assert_eq!(stats.recents.len(), 3);
        assert!(stats.reach.is_none());
    }

    #[test]
    fn a_name_that_was_only_skipped_stays_out_of_the_lists_by_time() {
        let conn = Connection::open_in_memory().unwrap();
        rox_library::store::init_schema(&conn).unwrap();

        let now = 1_765_065_600;
        let at = now - DAY;
        let spent = |track_id: i64, artist: &str, ms: u64| {
            let spent = listen_time::Spent {
                track_id,
                hour: at - at % 3600,
                ms,
                title: format!("{artist} song"),
                artist: artist.into(),
                album: format!("{artist} album"),
                genre: format!("{artist} genre"),
                ..Default::default()
            };
            listen_time::add(&conn, &spent).unwrap();
        };
        let heard = |track_id: i64, artist: &str| {
            let listen = listens::Listen {
                track_id,
                played_at: at,
                title: format!("{artist} song"),
                artist: artist.into(),
                album: format!("{artist} album"),
                genre: format!("{artist} genre"),
                path: String::new(),
            };
            listens::append(&conn, &listen).unwrap();
        };

        // The most time went to a track that never counted as a play.
        spent(1, "Skipped", 300_000);
        spent(2, "Played", 200_000);
        spent(3, "Also", 100_000);
        heard(2, "Played");
        heard(3, "Also");

        let ask = ListenAsk {
            now,
            since: now - 7 * DAY,
            until: i64::MAX,
            chart: vec![now - 7 * DAY, now],
            names: 2,
            genres: 2,
            recents: 10,
            songs: 0,
            fold: false,
            measure: Measure::Time,
            before: None,
            artist: None,
            streams: Vec::new(),
        };
        let stats = crate::catalog::listen_stats(&conn, &ask, &chrono::Utc).unwrap();

        let names = |rows: &[NamePlays]| -> Vec<String> {
            rows.iter().map(|row| row.name.clone()).collect()
        };
        assert_eq!(names(&stats.artists), ["Played", "Also"]);
        assert_eq!(stats.artists_other, [1, 1]);
        assert_eq!(names(&stats.albums), ["Played album", "Also album"]);
        assert_eq!(names(&stats.genres), ["Played genre", "Also genre"]);

        let songs: Vec<&str> = stats.top_tracks.iter().map(|t| t.artist.as_str()).collect();
        assert_eq!(songs, ["Played", "Also"]);
        assert_eq!(stats.tracks_other, [1, 1]);

        // Its time is still time listened.
        assert_eq!(stats.range_total, 600_000);

        // By plays nothing is left out, whatever its time.
        let ask = ListenAsk {
            measure: Measure::Plays,
            ..ask
        };
        let stats = crate::catalog::listen_stats(&conn, &ask, &chrono::Utc).unwrap();
        assert_eq!(stats.artists.len(), 2);
    }

    #[test]
    fn days_follow_the_local_clock_and_join_when_back_to_back() {
        // Two hours east of UTC: 23:00 UTC is already the next local day.
        let tz = FixedOffset::east_opt(2 * 3600).unwrap();
        let midnight = 1_765_065_600 - 2 * 3600;

        let days = local_days(
            [midnight + 60, midnight + DAY + 60, midnight + 3 * DAY + 60].into_iter(),
            i64::MIN,
            i64::MAX,
            &tz,
        );
        assert_eq!(
            days,
            [
                (midnight, midnight + 2 * DAY),
                (midnight + 3 * DAY, midnight + 4 * DAY)
            ]
        );

        let cut = local_days([midnight + 60].into_iter(), midnight + 30, i64::MAX, &tz);
        assert_eq!(
            cut,
            [(midnight + 30, midnight + DAY)],
            "a day keeps to the range"
        );
    }
}
