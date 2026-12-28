//! The charts read beside the year in review: how a year's genres and artists moved through it,
//! its clock against the other years, release decades, habits and breadth, and every year at
//! once. Every amount is milliseconds and is measured as `recap` measures it, so a chart's parts
//! add up to the totals the year in review shows.
//!
//! Years are the local clock's, and measured time goes to local buckets by the rule `recap`
//! follows: an hour lands whole in the local day and hour its first minute falls in.

use std::collections::HashMap;

use chrono::{Datelike, NaiveDate, TimeZone, Timelike, Utc};

use rox_library::listen_time;
use rox_library::listen_trends::{self, AlbumOf, SpanName, SpanPlays, SpanSongs};
use rox_library::listens::{NamePlays, Rollup};
use rox_library::rusqlite::{self, Connection};
use rox_library::text_tags::list_parts;

pub use rox_library::listen_trends::DayListen;

use crate::recap::{self, Recap};

/// Artists the concentration habit counts.
pub const CONCENTRATION_ARTISTS: usize = 10;

/// A name and one amount per bucket.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Series {
    pub name: String,
    pub amounts: Vec<u64>,
}

/// How many series to read. `fold` should be the one the year's `Recap` was read with, so the
/// names match its lists.
#[derive(Clone, Copy, Debug)]
pub struct TrendsAsk {
    pub genres: usize,
    pub artists: usize,
    pub fold: bool,
}

/// One calendar year, read alongside its `Recap`.
#[derive(Clone, Default)]
pub struct YearTrends {
    pub year: i32,
    /// The year's top genres, most time first, each with twelve amounts, January first. A track
    /// with several genres counts whole toward each, as `Recap.genres` does.
    pub genre_months: Vec<Series>,
    /// The year's top artists in the order `Recap.artists` lists them, each with one amount per
    /// entry of `Recap.weeks` (same week boundaries, same clipping to the year).
    pub artist_weeks: Vec<Series>,
    /// Each hour of the day's time averaged over the other years that have any listening. All
    /// zero when there is no other year.
    pub usual_hours: [u64; 24],
    /// Time by release decade (1990 = the 1990s), oldest first, decades with nothing left out.
    pub decades: Vec<(i32, u64)>,
    /// Time on tracks with no known release year, on stations, or gone from the library.
    pub undated: u64,
    pub habits: Habits,
    /// The mean of each habit over the other years with listening. None when there is none.
    pub usual_habits: Option<Habits>,
    pub breadth: Breadth,
    /// The calendar year before, None if it has no listening.
    pub breadth_before: Option<Breadth>,
    /// The rows of `Recap.albums`, ordered by first listen inside the year.
    pub arrivals: Vec<Arrival>,
    /// The year's dated moments, earliest first.
    pub moments: Vec<Moment>,
}

/// Each from 0 to 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Habits {
    /// Days with any time over days in the year, days so far for the current year.
    pub consistency: f32,
    /// Share of the year's time spent on songs first heard that year.
    pub discovery: f32,
    /// How uneven the days were, over the same days as `consistency`: the coefficient of
    /// variation of the per-day totals as `cv / (1 + cv)`, 0 for even days and a half at a CV
    /// of one.
    pub variance: f32,
    /// Share of the year's time on its `CONCENTRATION_ARTISTS` most heard artists.
    pub concentration: f32,
    /// Share of the year's plays that were repeats: 1 - distinct songs / plays.
    pub replay: f32,
}

/// What a year heard, each counted once: songs by artist and title ignoring case, albums and
/// artists by name as the year in review lists them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Breadth {
    pub songs: u64,
    pub albums: u64,
    pub artists: u64,
}

/// An album of the year and when it was first heard inside it, unix seconds. Measured time
/// reads as its hour's start.
#[derive(Clone)]
pub struct Arrival {
    pub album: NamePlays,
    pub first: i64,
}

/// Something that happened on one day of the year.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moment {
    /// Unix seconds: the listen it starts at, or midnight for one about a whole day.
    pub at: i64,
    pub what: MomentKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MomentKind {
    /// The year's first listen.
    First { title: String, artist: String },
    /// An artist never heard before the year, with the songs of theirs heard on their first
    /// day.
    Arrival { artist: String, songs: u64 },
    /// Every track the library holds of an album heard in one day, this many times over.
    Whole {
        album: String,
        artist: String,
        times: u64,
    },
    /// The day with the most time.
    LongestDay { ms: u64 },
    /// An artist heard again after this many months without.
    Return { artist: String, months: u64 },
}

/// How many moments of one kind a year shows.
const MOMENTS_EACH: usize = 2;
/// The fewest songs on an artist's first day for it to be an arrival.
const ARRIVAL_SONGS: u64 = 4;
/// The fewest tracks an album has for hearing all of it to be a moment. Below it a single or
/// a short EP would count on any day it came up.
const WHOLE_TRACKS: usize = 5;
/// How long an artist goes unheard, in days, before hearing them again is a return, and the
/// fewest songs of theirs that day.
const AWAY_DAYS: i64 = 180;
const RETURN_SONGS: u64 = 3;
const DAY_SECS: i64 = 86_400;

/// Every year at once.
#[derive(Clone, Default)]
pub struct Lifetime {
    /// Newest first, the same years `recap::years` gives.
    pub years: Vec<YearLine>,
    /// The all-time top genres, most time first, each with one amount per entry of `years`.
    pub genre_years: Vec<Series>,
    /// The all-time top artists, most time first.
    pub lifelines: Vec<Lifeline>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct YearLine {
    pub year: i32,
    pub total: u64,
    pub plays: u64,
    /// Time per week, the weeks `Recap.weeks` cuts the year into.
    pub weeks: Vec<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lifeline {
    pub name: String,
    pub total: u64,
    /// The first and last time counted toward the artist, unix seconds. Measured time reads as
    /// its hour's start.
    pub first: i64,
    pub last: i64,
    /// One per entry of `Lifetime.years`.
    pub years: Vec<u64>,
}

/// One local year's time on the calendar, bucketed as `recap::recap` buckets it.
#[derive(Clone, Default)]
struct Clock {
    total: u64,
    days: Vec<u64>,
    hours: [u64; 24],
    weeks: Vec<u64>,
}

/// The local years from `first` on, year `i` holding `[edges[i], edges[i + 1])`.
struct Years {
    first: i32,
    edges: Vec<i64>,
}

impl Years {
    /// None when the local clock can't place one of the years.
    fn new<Tz: TimeZone>(first: i32, last: i32, tz: &Tz) -> Option<Years> {
        let edges = (first..=last + 1)
            .map(|year| recap::year_bounds(year, tz).map(|(since, _)| since))
            .collect::<Option<_>>()?;

        Some(Years { first, edges })
    }

    fn none() -> Years {
        Years {
            first: 0,
            edges: Vec::new(),
        }
    }

    fn len(&self) -> usize {
        self.edges.len().saturating_sub(1)
    }

    /// Every year anything was heard in, stretched to hold `also`.
    fn heard<Tz: TimeZone>(conn: &Connection, tz: &Tz, also: &[i32]) -> rusqlite::Result<Years> {
        let earliest = listen_time::earliest(conn)?.and_then(|at| recap::local(at, tz));
        let latest = listen_time::latest(conn)?.and_then(|at| recap::local(at, tz));

        let mut span: Option<(i32, i32)> = earliest.zip(latest).map(|(a, b)| (a.year(), b.year()));
        for &year in also {
            span = Some(match span {
                Some((first, last)) => (first.min(year), last.max(year)),
                None => (year, year),
            });
        }

        Ok(span
            .and_then(|(first, last)| Years::new(first, last, tz))
            .unwrap_or_else(Years::none))
    }

    fn year(&self, ix: usize) -> i32 {
        self.first + ix as i32
    }

    fn ix(&self, year: i32) -> Option<usize> {
        let ix = usize::try_from(year - self.first).ok()?;
        (ix < self.len()).then_some(ix)
    }

    /// Each year's calendar, from one read of every quarter hour.
    fn clocks<Tz: TimeZone>(&self, conn: &Connection, tz: &Tz) -> rusqlite::Result<Vec<Clock>> {
        let mut clocks: Vec<Clock> = (0..self.len())
            .map(|ix| {
                let (lead, days) = shape(self.year(ix)).unwrap_or((0, 0));
                Clock {
                    days: vec![0; days],
                    weeks: vec![0; (lead + days).div_ceil(7)],
                    ..Clock::default()
                }
            })
            .collect();

        let (Some(&since), Some(&until)) = (self.edges.first(), self.edges.last()) else {
            return Ok(clocks);
        };

        for (quarter, ms) in listen_time::quarters(conn, since, until)? {
            let Some(at) = recap::local(quarter, tz) else {
                continue;
            };
            let Some(ix) = self.ix(at.year()) else {
                continue;
            };
            let Some((lead, _)) = shape(at.year()) else {
                continue;
            };

            let day = at.ordinal0() as usize;
            let clock = &mut clocks[ix];

            clock.total += ms;
            clock.days[day] += ms;
            clock.hours[at.hour() as usize] += ms;
            clock.weeks[(lead + day) / 7] += ms;
        }

        Ok(clocks)
    }
}

/// The days before January 1 in its week line, and the days in the year.
fn shape(year: i32) -> Option<(usize, usize)> {
    let jan_first = NaiveDate::from_ymd_opt(year, 1, 1)?;
    let dec_last = NaiveDate::from_ymd_opt(year, 12, 31)?;

    Some((
        jan_first.weekday().num_days_from_monday() as usize,
        dec_last.ordinal() as usize,
    ))
}

/// The days of `year` that have happened by `today`.
fn days_so_far(year: i32, today: NaiveDate) -> usize {
    let days = shape(year).map_or(0, |(_, days)| days);

    match year.cmp(&today.year()) {
        std::cmp::Ordering::Less => days,

        std::cmp::Ordering::Equal => today.ordinal() as usize,

        std::cmp::Ordering::Greater => 0,
    }
}

fn share(part: u64, whole: u64) -> f32 {
    if whole == 0 {
        return 0.0;
    }

    (part as f64 / whole as f64).clamp(0.0, 1.0) as f32
}

/// `cv / (1 + cv)` of the amounts' coefficient of variation, 0 when they're all zero.
fn unevenness(days: &[u64]) -> f32 {
    if days.is_empty() {
        return 0.0;
    }

    let n = days.len() as f64;
    let mean = days.iter().sum::<u64>() as f64 / n;
    if mean == 0.0 {
        return 0.0;
    }

    let spread = days
        .iter()
        .map(|&ms| (ms as f64 - mean).powi(2))
        .sum::<f64>()
        / n;
    let cv = spread.sqrt() / mean;

    (cv / (1.0 + cv)) as f32
}

/// The year's habits, its days cut to the first `days` of them.
fn habits(clock: &Clock, days: usize, songs: SpanSongs, plays: SpanPlays, top: u64) -> Habits {
    let counted = &clock.days[..days.min(clock.days.len())];
    let active = counted.iter().filter(|&&ms| ms > 0).count();

    Habits {
        consistency: share(active as u64, counted.len() as u64),
        discovery: share(songs.discovered, clock.total),
        variance: unevenness(counted),
        concentration: share(top, clock.total),
        replay: if plays.plays == 0 {
            0.0
        } else {
            1.0 - share(plays.songs, plays.plays)
        },
    }
}

fn mean_habits(all: &[Habits]) -> Option<Habits> {
    if all.is_empty() {
        return None;
    }

    let n = all.len() as f32;
    let mean = |pick: fn(&Habits) -> f32| all.iter().map(pick).sum::<f32>() / n;

    Some(Habits {
        consistency: mean(|h| h.consistency),
        discovery: mean(|h| h.discovery),
        variance: mean(|h| h.variance),
        concentration: mean(|h| h.concentration),
        replay: mean(|h| h.replay),
    })
}

/// Raw names with their time, summed over `rows`.
fn totals<'a>(rows: impl Iterator<Item = &'a SpanName>) -> HashMap<String, u64> {
    let mut out: HashMap<String, u64> = HashMap::new();
    for row in rows {
        *out.entry(row.name.clone()).or_default() += row.ms;
    }
    out
}

/// Merge keys of `names`, each with its position.
fn positions(names: &[NamePlays], fold: bool) -> HashMap<String, usize> {
    names
        .iter()
        .enumerate()
        .map(|(ix, row)| (listen_trends::merged_key(&row.name, fold), ix))
        .collect()
}

fn today<Tz: TimeZone>(tz: &Tz) -> NaiveDate {
    tz.from_utc_datetime(&Utc::now().naive_utc()).date_naive()
}

/// The charts for `recap`'s year.
pub fn year_trends<Tz: TimeZone>(
    conn: &Connection,
    recap: &Recap,
    tz: &Tz,
    ask: &TrendsAsk,
) -> rusqlite::Result<YearTrends> {
    year_trends_on(conn, recap, tz, ask, today(tz))
}

fn year_trends_on<Tz: TimeZone>(
    conn: &Connection,
    recap: &Recap,
    tz: &Tz,
    ask: &TrendsAsk,
    today: NaiveDate,
) -> rusqlite::Result<YearTrends> {
    let year = recap.year;
    let years = Years::heard(conn, tz, &[year - 1, year])?;
    let (Some(this), Some(before)) = (years.ix(year), years.ix(year - 1)) else {
        return Ok(YearTrends {
            year,
            ..YearTrends::default()
        });
    };

    // One read each over every year, for the habits of this one and the usual of the rest.
    let clocks = years.clocks(conn, tz)?;
    let plays = listen_trends::plays_by_span(conn, &years.edges)?;
    let songs = listen_trends::songs_by_span(conn, &years.edges)?;
    let artists = listen_trends::spans_by(conn, Rollup::Artist, &years.edges)?;

    let heard = |ix: usize| clocks[ix].total > 0 || plays[ix].plays > 0;

    let year_habits = |ix: usize| {
        let top: u64 = listen_trends::top_names(
            Rollup::Artist,
            totals(artists.iter().filter(|row| row.span == ix)),
            CONCENTRATION_ARTISTS,
            ask.fold,
        )
        .iter()
        .map(|row| row.plays)
        .sum();

        habits(
            &clocks[ix],
            days_so_far(years.year(ix), today),
            songs[ix],
            plays[ix],
            // Time on a track by two of the top artists is in both of their sums.
            top.min(clocks[ix].total),
        )
    };

    let others: Vec<usize> = (0..years.len())
        .filter(|&ix| ix != this && heard(ix))
        .collect();

    let mut usual_hours = [0; 24];
    if !others.is_empty() {
        for (hour, usual) in usual_hours.iter_mut().enumerate() {
            let sum: u64 = others.iter().map(|&ix| clocks[ix].hours[hour]).sum();
            *usual = sum / others.len() as u64;
        }
    }

    let usual: Vec<Habits> = others.iter().map(|&ix| year_habits(ix)).collect();

    // Albums for the breadth of this year and the one before, and for when each arrived.
    let albums = listen_trends::spans_by(conn, Rollup::Album, &years.edges[before..=this + 1])?;

    let breadth = |ix: usize, album_span: usize| {
        let distinct = |rows: &mut dyn Iterator<Item = &SpanName>, by: Rollup| {
            let mut keys: Vec<String> = rows
                .flat_map(|row| listen_trends::rollup_keys(by, &row.name, ask.fold))
                .collect();
            keys.sort_unstable();
            keys.dedup();
            keys.len() as u64
        };

        Breadth {
            songs: songs[ix].heard,
            albums: distinct(
                &mut albums.iter().filter(|row| row.span == album_span),
                Rollup::Album,
            ),
            artists: distinct(
                &mut artists.iter().filter(|row| row.span == ix),
                Rollup::Artist,
            ),
        }
    };

    let (decades, undated) = listen_trends::decades(conn, recap.since, recap.until)?;

    Ok(YearTrends {
        year,
        genre_months: genre_months(conn, recap, tz, ask)?,
        artist_weeks: artist_weeks(conn, recap, tz, ask)?,
        usual_hours,
        decades,
        undated,
        habits: year_habits(this),
        usual_habits: mean_habits(&usual),
        breadth: breadth(this, 1),
        breadth_before: heard(before).then(|| breadth(before, 0)),
        arrivals: arrivals(recap, albums.iter().filter(|row| row.span == 1), ask.fold),
        moments: moments(conn, recap, tz)?,
    })
}

/// An album's listens on one day.
struct AlbumDay {
    /// The day's first listen of it, unix seconds.
    first: i64,
    /// How often each of its tracks came up.
    plays: HashMap<i64, u64>,
    /// How many tracks the library holds of it.
    tracks: usize,
}

/// The moments of `recap`'s year.
fn moments<Tz: TimeZone>(
    conn: &Connection,
    recap: &Recap,
    tz: &Tz,
) -> rusqlite::Result<Vec<Moment>> {
    let listens = listen_trends::listens_named(conn, recap.since, recap.until)?;
    let before = listen_trends::last_heard(conn, recap.since)?;
    let albums = listen_trends::albums_heard(conn, recap.since, recap.until)?;

    // The first of the days tied for the most time.
    let most = recap.days.iter().copied().max().filter(|&ms| ms > 0);
    let longest = most.and_then(|ms| {
        let day = recap.days.iter().position(|&day| day == ms)?;
        let date = NaiveDate::from_yo_opt(recap.year, day as u32 + 1)?;
        let (start, _) = recap::span_bounds(date, 1, recap.since, recap.until, tz)?;

        Some((start, ms))
    });

    let day = |at: i64| recap::local(at, tz).map(|at| at.date_naive());
    Ok(moments_of(&listens, &before, &albums, longest, day))
}

/// Picks the moments out of a year's `listens`, oldest first. `before` is when each artist was
/// last heard before the year, `albums` the album of each local track, `longest` the start of
/// the day with the most time and that time, and `day` the local day of an instant.
fn moments_of(
    listens: &[DayListen],
    before: &HashMap<String, i64>,
    albums: &HashMap<i64, AlbumOf>,
    longest: Option<(i64, u64)>,
    day: impl Fn(i64) -> Option<NaiveDate>,
) -> Vec<Moment> {
    let days: Vec<Option<NaiveDate>> = listens.iter().map(|l| day(l.played_at)).collect();
    let mut out = Vec::new();

    if let Some(first) = listens.first() {
        out.push(Moment {
            at: first.played_at,
            what: MomentKind::First {
                title: first.title.clone(),
                artist: first.artist.clone(),
            },
        });
    }

    if let Some((at, ms)) = longest {
        out.push(Moment {
            at,
            what: MomentKind::LongestDay { ms },
        });
    }

    // Each artist's listens, artists in the order they first came up.
    let mut order: Vec<&str> = Vec::new();
    let mut by_artist: HashMap<&str, Vec<usize>> = HashMap::new();
    for (ix, listen) in listens.iter().enumerate() {
        // A track by several artists is a listen of each.
        let names = match listen.artist.contains(';') {
            true => list_parts(&listen.artist),
            false => vec![listen.artist.as_str()],
        };

        for name in names.into_iter().filter(|name| !name.is_empty()) {
            by_artist
                .entry(name)
                .or_insert_with(|| {
                    order.push(name);
                    Vec::new()
                })
                .push(ix);
        }
    }

    let mut arrivals: Vec<(u64, i64, &str)> = Vec::new();
    let mut returns: Vec<(u64, i64, &str)> = Vec::new();
    for artist in order {
        let heard = &by_artist[artist];

        // The different songs of the artist on the day of one of their listens.
        let songs_on = |ix: usize| {
            let mut songs: Vec<(i64, &str)> = heard
                .iter()
                .filter(|&&other| days[other].is_some() && days[other] == days[ix])
                .map(|&other| (listens[other].track_id, listens[other].title.as_str()))
                .collect();
            songs.sort_unstable();
            songs.dedup();
            songs.len() as u64
        };

        let last = before.get(artist).copied();
        if last.is_none() {
            let songs = songs_on(heard[0]);
            if songs >= ARRIVAL_SONGS {
                arrivals.push((songs, listens[heard[0]].played_at, artist));
            }
        }

        // The longest stretch without them that ends inside the year.
        let mut away: Option<(i64, usize)> = None;
        let mut prev = last;
        for &ix in heard {
            let at = listens[ix].played_at;
            if let Some(gap) = prev.map(|prev| at - prev)
                && gap >= AWAY_DAYS * DAY_SECS
                && away.is_none_or(|(longest, _)| gap > longest)
                && songs_on(ix) >= RETURN_SONGS
            {
                away = Some((gap, ix));
            }
            prev = Some(at);
        }
        if let Some((gap, ix)) = away {
            let months = ((gap + 15 * DAY_SECS) / (30 * DAY_SECS)) as u64;
            returns.push((months, listens[ix].played_at, artist));
        }
    }

    // Each album's plays on each day it came up, keyed by the day, its artist and its name.
    let mut sittings: HashMap<(NaiveDate, &str, &str), AlbumDay> = HashMap::new();
    for (ix, listen) in listens.iter().enumerate() {
        let (Some(date), Some(album)) = (days[ix], albums.get(&listen.track_id)) else {
            continue;
        };
        if album.tracks < WHOLE_TRACKS {
            continue;
        }

        let sitting = sittings
            .entry((date, &album.artist, &album.album))
            .or_insert_with(|| AlbumDay {
                first: listen.played_at,
                plays: HashMap::new(),
                tracks: album.tracks,
            });
        *sitting.plays.entry(listen.track_id).or_default() += 1;
    }

    let mut wholes: Vec<(u64, usize, i64, &str, &str)> = sittings
        .into_iter()
        .filter(|(_, day)| day.plays.len() == day.tracks)
        .map(|((_, artist, album), day)| {
            let times = day.plays.values().copied().min().unwrap_or(0);
            (times, day.tracks, day.first, album, artist)
        })
        .collect();

    // The most of each first, the earlier of two alike before the later.
    arrivals.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    returns.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    wholes.sort_by(|a, b| (b.0, b.1).cmp(&(a.0, a.1)).then(a.2.cmp(&b.2)));

    out.extend(
        arrivals
            .iter()
            .take(MOMENTS_EACH)
            .map(|&(songs, at, artist)| Moment {
                at,
                what: MomentKind::Arrival {
                    artist: artist.to_string(),
                    songs,
                },
            }),
    );
    out.extend(
        returns
            .iter()
            .take(MOMENTS_EACH)
            .map(|&(months, at, artist)| Moment {
                at,
                what: MomentKind::Return {
                    artist: artist.to_string(),
                    months,
                },
            }),
    );
    out.extend(
        wholes
            .iter()
            .take(MOMENTS_EACH)
            .map(|&(times, _, at, album, artist)| Moment {
                at,
                what: MomentKind::Whole {
                    album: album.to_string(),
                    artist: artist.to_string(),
                    times,
                },
            }),
    );

    // Stable, so two moments at one instant keep the order they were found in.
    out.sort_by_key(|moment| moment.at);
    out
}

fn genre_months<Tz: TimeZone>(
    conn: &Connection,
    recap: &Recap,
    tz: &Tz,
    ask: &TrendsAsk,
) -> rusqlite::Result<Vec<Series>> {
    let rows = listen_trends::quarters_by(conn, Rollup::Genre, recap.since, recap.until)?;

    let mut raw: HashMap<String, u64> = HashMap::new();
    for (_, name, ms) in &rows {
        *raw.entry(name.clone()).or_default() += ms;
    }

    let top = listen_trends::top_names(Rollup::Genre, raw, ask.genres, ask.fold);
    let at = positions(&top, ask.fold);
    let mut out: Vec<Series> = top
        .into_iter()
        .map(|row| Series {
            name: row.name,
            amounts: vec![0; 12],
        })
        .collect();

    for (quarter, name, ms) in rows {
        let Some(local) = recap::local(quarter, tz) else {
            continue;
        };
        if local.year() != recap.year {
            continue;
        }

        for key in listen_trends::rollup_keys(Rollup::Genre, &name, ask.fold) {
            if let Some(&ix) = at.get(&key) {
                out[ix].amounts[local.month0() as usize] += ms;
            }
        }
    }

    Ok(out)
}

fn artist_weeks<Tz: TimeZone>(
    conn: &Connection,
    recap: &Recap,
    tz: &Tz,
    ask: &TrendsAsk,
) -> rusqlite::Result<Vec<Series>> {
    let top = &recap.artists[..ask.artists.min(recap.artists.len())];
    if top.is_empty() {
        return Ok(Vec::new());
    }

    let Some((lead, _)) = shape(recap.year) else {
        return Ok(Vec::new());
    };

    let at = positions(top, ask.fold);
    let mut out: Vec<Series> = top
        .iter()
        .map(|row| Series {
            name: row.name.clone(),
            amounts: vec![0; recap.weeks.len()],
        })
        .collect();

    for (quarter, name, ms) in
        listen_trends::quarters_by(conn, Rollup::Artist, recap.since, recap.until)?
    {
        let Some(local) = recap::local(quarter, tz) else {
            continue;
        };
        if local.year() != recap.year {
            continue;
        }

        let week = (lead + local.ordinal0() as usize) / 7;
        for key in listen_trends::rollup_keys(Rollup::Artist, &name, ask.fold) {
            if let Some(&ix) = at.get(&key)
                && let Some(amount) = out[ix].amounts.get_mut(week)
            {
                *amount += ms;
            }
        }
    }

    Ok(out)
}

fn arrivals<'a>(
    recap: &Recap,
    rows: impl Iterator<Item = &'a SpanName>,
    fold: bool,
) -> Vec<Arrival> {
    let mut first: HashMap<String, i64> = HashMap::new();
    for row in rows {
        let key = listen_trends::merged_key(&row.name, fold);
        let at = first.entry(key).or_insert(row.first);
        *at = (*at).min(row.first);
    }

    let mut out: Vec<Arrival> = recap
        .albums
        .iter()
        .map(|album| Arrival {
            first: first
                .get(&listen_trends::merged_key(&album.name, fold))
                .copied()
                .unwrap_or(recap.until),
            album: album.clone(),
        })
        .collect();

    // Stable, so albums that arrived in the same hour keep the year's own order.
    out.sort_by_key(|arrival| arrival.first);
    out
}

/// Every year with listening, its time and plays, and the all-time top genres and artists
/// across them.
pub fn lifetime<Tz: TimeZone>(
    conn: &Connection,
    tz: &Tz,
    ask: &TrendsAsk,
) -> rusqlite::Result<Lifetime> {
    let years = Years::heard(conn, tz, &[])?;
    if years.len() == 0 {
        return Ok(Lifetime::default());
    }

    let clocks = years.clocks(conn, tz)?;
    let plays = listen_trends::plays_by_span(conn, &years.edges)?;

    // Newest first, as `recap::years` lists them, and where each year sits in that list.
    let heard: Vec<usize> = (0..years.len())
        .rev()
        .filter(|&ix| clocks[ix].total > 0 || plays[ix].plays > 0)
        .collect();
    let line_of: HashMap<usize, usize> = heard
        .iter()
        .enumerate()
        .map(|(line, &ix)| (ix, line))
        .collect();

    let lines = heard
        .iter()
        .map(|&ix| YearLine {
            year: years.year(ix),
            total: clocks[ix].total,
            plays: plays[ix].plays,
            weeks: clocks[ix].weeks.clone(),
        })
        .collect();

    // Genres across the years, a list counting whole toward each of its genres.
    let genres = listen_trends::spans_by(conn, Rollup::Genre, &years.edges)?;
    let top = listen_trends::top_names(Rollup::Genre, totals(genres.iter()), ask.genres, ask.fold);
    let at = positions(&top, ask.fold);
    let mut genre_years: Vec<Series> = top
        .into_iter()
        .map(|row| Series {
            name: row.name,
            amounts: vec![0; heard.len()],
        })
        .collect();

    for row in &genres {
        let Some(&line) = line_of.get(&row.span) else {
            continue;
        };

        for key in listen_trends::rollup_keys(Rollup::Genre, &row.name, ask.fold) {
            if let Some(&ix) = at.get(&key) {
                genre_years[ix].amounts[line] += row.ms;
            }
        }
    }

    let artists = listen_trends::spans_by(conn, Rollup::Artist, &years.edges)?;
    let top = listen_trends::top_names(
        Rollup::Artist,
        totals(artists.iter()),
        ask.artists,
        ask.fold,
    );
    let at = positions(&top, ask.fold);
    let mut lifelines: Vec<Lifeline> = top
        .into_iter()
        .map(|row| Lifeline {
            name: row.name,
            total: row.plays,
            first: i64::MAX,
            last: i64::MIN,
            years: vec![0; heard.len()],
        })
        .collect();

    for row in &artists {
        for key in listen_trends::rollup_keys(Rollup::Artist, &row.name, ask.fold) {
            let Some(&ix) = at.get(&key) else {
                continue;
            };
            let line = &mut lifelines[ix];

            line.first = line.first.min(row.first);
            line.last = line.last.max(row.last);
            if let Some(&year) = line_of.get(&row.span) {
                line.years[year] += row.ms;
            }
        }
    }

    Ok(Lifetime {
        years: lines,
        genre_years,
        lifelines,
    })
}

/// The listens of a local day, oldest first, each with the time that went to it. A listen rox
/// timed takes its track's measured hours from the one it started in, so a day's listens can sum
/// to less than the day's total: time no listen of the day started on stays out.
pub fn day_listens<Tz: TimeZone>(
    conn: &Connection,
    date: NaiveDate,
    tz: &Tz,
) -> rusqlite::Result<Vec<DayListen>> {
    let Some((since, until)) = recap::span_bounds(date, 1, i64::MIN, i64::MAX, tz) else {
        return Ok(Vec::new());
    };

    listen_trends::listens_timed(conn, since, until)
}

#[cfg(test)]
mod tests {
    use chrono::FixedOffset;
    use rox_library::listen_time::{Context, Spent};
    use rox_library::listens::{ORIGIN_LOCAL, ORIGIN_SCROBBLE};
    use rox_library::rusqlite::params;
    use rox_library::store;

    use super::*;
    use crate::recap::RecapAsk;

    const RECAP: RecapAsk = RecapAsk {
        names: 10,
        songs: 3,
        fold: false,
        streams: Vec::new(),
    };

    const ASK: TrendsAsk = TrendsAsk {
        genres: 10,
        artists: 10,
        fold: false,
    };

    fn library() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        conn.execute("UPDATE listen_time_since SET began = 0", [])
            .unwrap();
        conn
    }

    fn utc() -> FixedOffset {
        FixedOffset::east_opt(0).unwrap()
    }

    fn at(y: i32, m: u32, d: u32, h: u32) -> i64 {
        Utc.with_ymd_and_hms(y, m, d, h, 0, 0).unwrap().timestamp()
    }

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    /// A library track by `artist` on `album`, released `year` and first released `original`.
    fn track(conn: &Connection, title: &str, artist: &str, genre: &str, years: (u16, u16)) -> i64 {
        conn.execute(
            "INSERT INTO tracks (source, path, title, artist, album, genre, year, original_year,
                                 track_no, duration_ms, size, mtime)
             VALUES ('local', '/m/' || ?1, ?1, ?2, ?2 || ' LP', ?3, ?4, ?5, 0, 180000, 0, 0)",
            params![title, artist, genre, years.0, years.1],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    fn tags(conn: &Connection, id: i64) -> (String, String, String, String) {
        conn.query_row(
            "SELECT title, artist, album, genre FROM tracks WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap()
    }

    /// Files `ms` of a track for the UTC hour holding `unix`, tagged as the library has it.
    fn time_only(conn: &Connection, id: i64, unix: i64, ms: u64) {
        let (title, artist, album, genre) = tags(conn, id);

        listen_time::add(
            conn,
            &Spent {
                track_id: id,
                hour: listen_time::hour_of(unix),
                ms,
                path: format!("/m/{title}"),
                title,
                artist,
                album,
                genre,
                context: Context::None,
            },
        )
        .unwrap();
    }

    /// `time_only`, and the play that went with it. A list ranks only what has one.
    fn heard(conn: &Connection, id: i64, unix: i64, ms: u64) {
        let (title, artist, album, genre) = tags(conn, id);

        let play = rox_library::listens::Listen {
            track_id: id,
            played_at: listen_time::hour_of(unix),
            path: format!("/m/{title}"),
            title,
            artist,
            album,
            genre,
        };
        rox_library::listens::append(conn, &play).unwrap();

        time_only(conn, id, unix, ms);
    }

    /// A listen as rox records one, timed or not by `origin`.
    fn listen(conn: &Connection, id: i64, unix: i64, origin: &str) {
        conn.execute(
            "INSERT INTO listens (track_id, played_at, title, artist, album, genre, path, origin)
             SELECT id, ?2, title, artist, album, genre, path, ?3 FROM tracks WHERE id = ?1",
            params![id, unix, origin],
        )
        .unwrap();
    }

    /// A listen with no measured time, counted at its track's length.
    fn imported(conn: &Connection, id: i64, unix: i64) {
        listen(conn, id, unix, ORIGIN_SCROBBLE);
    }

    fn trends(conn: &Connection, year: i32, tz: &FixedOffset, today: NaiveDate) -> YearTrends {
        let recap = recap::recap(conn, year, tz, &RECAP).unwrap().unwrap();
        year_trends_on(conn, &recap, tz, &ASK, today).unwrap()
    }

    fn series(rows: &[Series]) -> Vec<(&str, Vec<u64>)> {
        rows.iter()
            .map(|s| (s.name.as_str(), s.amounts.clone()))
            .collect()
    }

    fn month(m: usize, ms: u64) -> Vec<u64> {
        let mut out = vec![0; 12];
        out[m] = ms;
        out
    }

    #[test]
    fn genre_months_split_a_list_and_cut_at_the_local_month_and_year() {
        let conn = library();
        let tz = FixedOffset::west_opt(5 * 3600).unwrap();
        let both = track(&conn, "Both", "Ana Vell", "Rock; Jazz", (2001, 0));
        let rock = track(&conn, "Rock", "Ana Vell", "Rock", (2001, 0));

        // 02:00 UTC on February 1 is still January 31 here, and on January 1 it's last year.
        heard(&conn, both, at(2025, 2, 1, 2), 60_000);
        heard(&conn, rock, at(2025, 2, 1, 6), 10_000);
        heard(&conn, rock, at(2025, 1, 1, 2), 5_000);

        let year = trends(&conn, 2025, &tz, date(2026, 6, 1));
        let mut rock = month(0, 60_000);
        rock[1] = 10_000;
        assert_eq!(
            series(&year.genre_months),
            [("Rock", rock), ("Jazz", month(0, 60_000))]
        );

        let recap = recap::recap(&conn, 2025, &tz, &RECAP).unwrap().unwrap();
        let named: Vec<(&str, u64)> = recap
            .genres
            .iter()
            .map(|g| (g.name.as_str(), g.plays))
            .collect();
        let summed: Vec<(&str, u64)> = year
            .genre_months
            .iter()
            .map(|s| (s.name.as_str(), s.amounts.iter().sum()))
            .collect();
        assert_eq!(summed, named, "the same genres the year in review lists");

        let before = trends(&conn, 2024, &tz, date(2026, 6, 1));
        assert_eq!(series(&before.genre_months), [("Rock", month(11, 5_000))]);
    }

    #[test]
    fn artist_weeks_follow_the_recaps_weeks_and_order() {
        let conn = library();
        let tz = utc();
        let ana = track(&conn, "One", "Ana Vell", "Rock", (2001, 0));
        let bo = track(&conn, "Two", "Bo Strand", "Rock", (2001, 0));

        // Week 0 of 2025 starts on Monday December 30, 2024, and only its 2025 days count.
        heard(&conn, ana, at(2024, 12, 31, 12), 900_000);
        heard(&conn, ana, at(2025, 1, 2, 12), 20_000);
        heard(&conn, ana, at(2025, 1, 6, 0), 30_000);
        heard(&conn, bo, at(2025, 1, 5, 23), 40_000);
        heard(&conn, bo, at(2025, 12, 31, 23), 7_000);

        let recap = recap::recap(&conn, 2025, &tz, &RECAP).unwrap().unwrap();
        let year = year_trends_on(&conn, &recap, &tz, &ASK, date(2026, 6, 1)).unwrap();

        let names: Vec<&str> = year.artist_weeks.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Ana Vell", "Bo Strand"]);

        let weeks = recap.weeks.len();
        assert_eq!(weeks, 53);
        assert!(year.artist_weeks.iter().all(|s| s.amounts.len() == weeks));

        let ana = &year.artist_weeks[0].amounts;
        assert_eq!((ana[0], ana[1]), (20_000, 30_000));

        let bo = &year.artist_weeks[1].amounts;
        assert_eq!((bo[0], bo[52]), (40_000, 7_000));

        for (week, hours) in recap.weeks.iter().enumerate() {
            let stacked: u64 = year.artist_weeks.iter().map(|s| s.amounts[week]).sum();
            assert_eq!(stacked, hours.iter().sum::<u64>(), "week {week}");
        }
    }

    #[test]
    fn artist_weeks_fold_names_the_way_the_recap_did() {
        let conn = library();
        let tz = utc();
        let upper = track(&conn, "One", "Ana Vell", "Rock", (2001, 0));
        let lower = track(&conn, "Two", "ana vell", "Rock", (2001, 0));

        heard(&conn, upper, at(2025, 3, 3, 12), 20_000);
        heard(&conn, lower, at(2025, 3, 10, 12), 5_000);

        let folded = RecapAsk {
            fold: true,
            ..RECAP
        };
        let recap = recap::recap(&conn, 2025, &tz, &folded).unwrap().unwrap();
        let ask = TrendsAsk { fold: true, ..ASK };
        let year = year_trends_on(&conn, &recap, &tz, &ask, date(2026, 6, 1)).unwrap();

        assert_eq!(year.artist_weeks.len(), 1);
        assert_eq!(year.artist_weeks[0].name, recap.artists[0].name);
        assert_eq!(year.artist_weeks[0].amounts.iter().sum::<u64>(), 25_000);
    }

    #[test]
    fn usual_hours_average_the_other_years_with_listening() {
        let conn = library();
        let tz = utc();
        let id = track(&conn, "One", "Ana Vell", "Rock", (2001, 0));

        heard(&conn, id, at(2022, 5, 1, 9), 10_000);
        heard(&conn, id, at(2023, 5, 1, 9), 30_000);
        heard(&conn, id, at(2023, 5, 1, 22), 4_000);
        heard(&conn, id, at(2025, 5, 1, 9), 99_000);

        let year = trends(&conn, 2025, &tz, date(2026, 6, 1));
        assert_eq!(
            year.usual_hours[9], 20_000,
            "2024 heard nothing and isn't counted"
        );
        assert_eq!(year.usual_hours[22], 2_000);
        assert_eq!(year.usual_hours.iter().sum::<u64>(), 22_000);
    }

    #[test]
    fn a_year_with_one_listen_has_no_usual() {
        let conn = library();
        let tz = utc();
        let id = track(&conn, "One", "Ana Vell", "Rock", (1994, 0));
        imported(&conn, id, at(2025, 7, 4, 20));

        let year = trends(&conn, 2025, &tz, date(2026, 6, 1));
        assert_eq!(year.usual_hours, [0; 24]);
        assert_eq!(year.usual_habits, None);
        assert_eq!(year.breadth_before, None);
        assert_eq!(year.decades, [(1990, 180_000)]);
        assert_eq!(year.undated, 0);
        assert_eq!(series(&year.genre_months), [("Rock", month(6, 180_000))]);
        assert_eq!(
            year.breadth,
            Breadth {
                songs: 1,
                albums: 1,
                artists: 1
            }
        );
        assert_eq!(year.habits.replay, 0.0);
        assert_eq!(year.habits.discovery, 1.0);
        assert_eq!(year.habits.concentration, 1.0);
        assert!((year.habits.consistency - 1.0 / 365.0).abs() < 1e-6);
    }

    #[test]
    fn decades_take_the_original_year_and_leave_the_unknown_undated() {
        let conn = library();
        let tz = utc();
        let reissue = track(&conn, "Reissue", "Ana Vell", "Rock", (2011, 1979));
        let own = track(&conn, "Own", "Ana Vell", "Rock", (1980, 0));
        let undated = track(&conn, "Undated", "Ana Vell", "Rock", (0, 0));
        let gone = track(&conn, "Gone", "Bo Strand", "Rock", (2015, 0));

        heard(&conn, reissue, at(2025, 3, 1, 9), 1_000);
        heard(&conn, own, at(2025, 3, 1, 10), 2_000);
        heard(&conn, undated, at(2025, 3, 1, 11), 4_000);
        heard(&conn, gone, at(2025, 3, 1, 12), 8_000);
        imported(&conn, gone, at(2025, 3, 2, 12));
        conn.execute("DELETE FROM tracks WHERE id = ?1", [gone])
            .unwrap();

        let recap = recap::recap(&conn, 2025, &tz, &RECAP).unwrap().unwrap();
        let year = year_trends_on(&conn, &recap, &tz, &ASK, date(2026, 6, 1)).unwrap();

        assert_eq!(year.decades, [(1970, 1_000), (1980, 2_000)]);
        assert_eq!(year.undated, 12_000, "a gone track's measured time stays");
        assert_eq!(
            year.decades.iter().map(|d| d.1).sum::<u64>() + year.undated,
            recap.total
        );
    }

    #[test]
    fn an_empty_year_has_no_habits() {
        let conn = library();
        let tz = utc();
        let id = track(&conn, "One", "Ana Vell", "Rock", (2001, 0));
        heard(&conn, id, at(2023, 5, 1, 9), 10_000);

        let year = trends(&conn, 2024, &tz, date(2026, 6, 1));
        assert_eq!(year.habits, Habits::default());
        assert_eq!(year.breadth, Breadth::default());
        assert!(year.genre_months.is_empty());
        assert!(
            year.artist_weeks
                .iter()
                .all(|s| s.amounts.iter().all(|&ms| ms == 0))
        );
        assert!(year.arrivals.is_empty());

        let usual = year.usual_habits.unwrap();
        assert_eq!(usual.discovery, 1.0, "2023 is the one other year");
        assert_eq!(
            year.breadth_before,
            Some(Breadth {
                songs: 1,
                albums: 1,
                artists: 1
            })
        );
    }

    #[test]
    fn an_even_year_has_no_variance_and_full_consistency() {
        let conn = library();
        let tz = utc();
        let id = track(&conn, "One", "Ana Vell", "Rock", (2001, 0));

        let mut day = date(2023, 1, 1);
        while day.year() == 2023 {
            let noon = day.and_hms_opt(12, 0, 0).unwrap().and_utc().timestamp();
            heard(&conn, id, noon, 60_000);
            day = day.succ_opt().unwrap();
        }

        let habits = trends(&conn, 2023, &tz, date(2026, 6, 1)).habits;
        assert_eq!(habits.consistency, 1.0);
        assert_eq!(habits.variance, 0.0);
        assert_eq!(habits.concentration, 1.0);

        // Midway through the year only the days so far count.
        let habits = trends(&conn, 2023, &tz, date(2023, 3, 1)).habits;
        assert_eq!(habits.consistency, 1.0);
        assert_eq!(habits.variance, 0.0);
    }

    #[test]
    fn one_busy_day_is_as_uneven_as_a_year_gets() {
        let conn = library();
        let tz = utc();
        let id = track(&conn, "One", "Ana Vell", "Rock", (2001, 0));
        heard(&conn, id, at(2023, 4, 1, 12), 60_000);

        let habits = trends(&conn, 2023, &tz, date(2026, 6, 1)).habits;
        let cv = 364f32.sqrt();
        assert!((habits.variance - cv / (1.0 + cv)).abs() < 1e-4);
        assert_eq!(unevenness(&[0, 0]), 0.0);
        assert_eq!(unevenness(&[]), 0.0);
        assert_eq!(unevenness(&[5, 5, 5]), 0.0);
        assert_eq!(unevenness(&[0, 2]), 0.5, "a CV of one");
    }

    #[test]
    fn habits_count_new_songs_top_artists_and_repeats() {
        let conn = library();
        let tz = utc();
        let old = track(&conn, "Old", "Ana Vell", "Rock", (2001, 0));
        let new = track(&conn, "New", "Ana Vell", "Rock", (2001, 0));

        time_only(&conn, old, at(2022, 5, 1, 9), 1_000);
        time_only(&conn, old, at(2023, 5, 1, 9), 30_000);
        time_only(&conn, new, at(2023, 5, 2, 9), 10_000);

        // Ten more artists at a second each, so the top ten leave one out.
        for n in 0..10 {
            let id = track(
                &conn,
                &format!("S{n}"),
                &format!("Guest {n}"),
                "Rock",
                (2001, 0),
            );
            time_only(&conn, id, at(2023, 6, 1, n), 1_000);
        }

        // Four plays of two songs.
        for day in 1..=3 {
            listen(&conn, old, at(2023, 5, day, 9), ORIGIN_LOCAL);
        }
        listen(&conn, new, at(2023, 5, 2, 9), ORIGIN_LOCAL);

        let habits = trends(&conn, 2023, &tz, date(2026, 6, 1)).habits;
        assert_eq!(habits.discovery, share(20_000, 50_000));
        assert_eq!(habits.concentration, share(49_000, 50_000));
        assert_eq!(habits.replay, 0.5);
    }

    #[test]
    fn breadth_counts_the_year_and_the_one_before() {
        let conn = library();
        let tz = utc();
        let a = track(&conn, "A", "Ana Vell", "Rock", (2001, 0));
        let b = track(&conn, "B", "Ana Vell", "Rock", (2001, 0));
        let c = track(&conn, "C", "Bo Strand", "Jazz", (2001, 0));

        heard(&conn, a, at(2024, 2, 1, 9), 1_000);
        heard(&conn, a, at(2025, 2, 1, 9), 1_000);
        heard(&conn, b, at(2025, 2, 1, 10), 1_000);
        heard(&conn, c, at(2025, 2, 1, 11), 1_000);

        let year = trends(&conn, 2025, &tz, date(2026, 6, 1));
        assert_eq!(
            year.breadth,
            Breadth {
                songs: 3,
                albums: 2,
                artists: 2
            }
        );
        assert_eq!(
            year.breadth_before,
            Some(Breadth {
                songs: 1,
                albums: 1,
                artists: 1
            })
        );
    }

    #[test]
    fn arrivals_order_the_years_albums_by_first_listen() {
        let conn = library();
        let tz = utc();
        let late = track(&conn, "Late", "Ana Vell", "Rock", (2001, 0));
        let early = track(&conn, "Early", "Bo Strand", "Rock", (2001, 0));

        heard(&conn, late, at(2024, 12, 1, 9), 1_000);
        heard(&conn, early, at(2025, 1, 5, 9), 1_000);
        heard(&conn, late, at(2025, 2, 5, 9), 90_000);

        let year = trends(&conn, 2025, &tz, date(2026, 6, 1));
        let read: Vec<(&str, i64)> = year
            .arrivals
            .iter()
            .map(|a| (a.album.name.as_str(), a.first))
            .collect();
        assert_eq!(
            read,
            [
                ("Bo Strand LP", at(2025, 1, 5, 9)),
                ("Ana Vell LP", at(2025, 2, 5, 9))
            ],
            "first inside the year, not ever, whatever the time"
        );
    }

    #[test]
    fn a_lifetime_lines_up_with_each_years_recap() {
        let conn = library();
        let tz = FixedOffset::east_opt(9 * 3600).unwrap();
        let ana = track(&conn, "One", "Ana Vell", "Rock; Jazz", (2001, 0));
        let bo = track(&conn, "Two", "Bo Strand", "Folk", (2001, 0));

        // 20:00 UTC on December 31 is the new year's morning here.
        heard(&conn, ana, at(2022, 12, 31, 20), 60_000);
        heard(&conn, ana, at(2024, 3, 1, 9), 10_000);
        heard(&conn, bo, at(2024, 3, 2, 9), 25_000);
        imported(&conn, bo, at(2024, 3, 3, 9));

        let life = lifetime(&conn, &tz, &ASK).unwrap();
        let years: Vec<i32> = life.years.iter().map(|y| y.year).collect();
        assert_eq!(years, recap::years(&conn, &tz).unwrap());
        assert_eq!(years, [2024, 2023]);

        for line in &life.years {
            let recap = recap::recap(&conn, line.year, &tz, &RECAP)
                .unwrap()
                .unwrap();
            assert_eq!(line.total, recap.total);
            assert_eq!(line.plays, recap.plays);

            let weeks: Vec<u64> = recap.weeks.iter().map(|w| w.iter().sum()).collect();
            assert_eq!(line.weeks, weeks);
        }

        assert_eq!(
            series(&life.genre_years),
            [
                ("Folk", vec![205_000, 0]),
                ("Jazz", vec![10_000, 60_000]),
                ("Rock", vec![10_000, 60_000]),
            ]
        );

        let lines: Vec<(&str, u64, i64, i64, Vec<u64>)> = life
            .lifelines
            .iter()
            .map(|l| (l.name.as_str(), l.total, l.first, l.last, l.years.clone()))
            .collect();
        assert_eq!(
            lines,
            [
                (
                    "Bo Strand",
                    205_000,
                    at(2024, 3, 2, 9),
                    at(2024, 3, 3, 9),
                    vec![205_000, 0]
                ),
                (
                    "Ana Vell",
                    70_000,
                    at(2022, 12, 31, 20),
                    at(2024, 3, 1, 9),
                    vec![10_000, 60_000]
                ),
            ]
        );
    }

    #[test]
    fn an_empty_library_has_no_lifetime() {
        let life = lifetime(&library(), &utc(), &ASK).unwrap();
        assert!(life.years.is_empty());
        assert!(life.genre_years.is_empty());
        assert!(life.lifelines.is_empty());
    }

    #[test]
    fn a_day_gives_each_listen_its_time() {
        let conn = library();
        let tz = FixedOffset::west_opt(5 * 3600).unwrap();
        let timed = track(&conn, "Timed", "Ana Vell", "Rock", (2001, 0));
        let twice = track(&conn, "Twice", "Ana Vell", "Rock", (2001, 0));
        let gone = track(&conn, "Gone", "Bo Strand", "Rock", (2001, 0));
        let old = track(&conn, "Old", "Bo Strand", "Rock", (2001, 0));

        // March 1 here runs from 05:00 UTC on March 1 to 05:00 on March 2.
        let start = at(2025, 3, 1, 5);
        listen(&conn, timed, start + 3_000, ORIGIN_LOCAL);
        time_only(&conn, timed, start, 100_000);
        time_only(&conn, timed, start + 3_600, 50_000);

        listen(&conn, twice, start + 7_300, ORIGIN_LOCAL);
        listen(&conn, twice, start + 7_500, ORIGIN_LOCAL);
        time_only(&conn, twice, start + 7_200, 101);

        imported(&conn, old, start + 20_000);
        imported(&conn, gone, start + 30_000);
        conn.execute("DELETE FROM tracks WHERE id = ?1", [gone])
            .unwrap();

        // Outside the day on both sides.
        listen(&conn, timed, start - 60, ORIGIN_LOCAL);
        time_only(&conn, timed, start - 3_600, 9_000);
        imported(&conn, old, at(2025, 3, 2, 5));

        let day = day_listens(&conn, date(2025, 3, 1), &tz).unwrap();
        let read: Vec<(i64, &str, u64)> = day
            .iter()
            .map(|l| (l.played_at - start, l.title.as_str(), l.ms))
            .collect();
        assert_eq!(
            read,
            [
                (3_000, "Timed", 150_000),
                (7_300, "Twice", 50),
                (7_500, "Twice", 51),
                (20_000, "Old", 180_000),
                (30_000, "Gone", 0),
            ]
        );
        assert_eq!(
            day[4].artist, "Bo Strand",
            "a gone track keeps its snapshot"
        );
    }

    fn named(at: i64, id: i64, artist: &str, title: &str) -> DayListen {
        DayListen {
            played_at: at,
            track_id: id,
            title: title.into(),
            artist: artist.into(),
            album: String::new(),
            ms: 0,
        }
    }

    fn utc_day(at: i64) -> Option<NaiveDate> {
        recap::local(at, &utc()).map(|at| at.date_naive())
    }

    #[test]
    fn a_year_opens_with_its_first_listen_and_dates_its_longest_day() {
        let listens = [
            named(at(2026, 1, 2, 9), 1, "Ana Vell", "One"),
            named(at(2026, 3, 1, 9), 1, "Ana Vell", "One"),
        ];
        let before = HashMap::from([("Ana Vell".to_string(), at(2025, 12, 30, 9))]);
        let longest = Some((at(2026, 3, 1, 0), 7_200_000));

        let moments = moments_of(&listens, &before, &HashMap::new(), longest, utc_day);
        assert_eq!(
            moments,
            [
                Moment {
                    at: at(2026, 1, 2, 9),
                    what: MomentKind::First {
                        title: "One".into(),
                        artist: "Ana Vell".into()
                    }
                },
                Moment {
                    at: at(2026, 3, 1, 0),
                    what: MomentKind::LongestDay { ms: 7_200_000 }
                },
            ]
        );

        assert!(moments_of(&[], &before, &HashMap::new(), None, utc_day).is_empty());
    }

    #[test]
    fn an_artist_arrives_with_enough_songs_on_a_first_day_ever() {
        let day = at(2026, 5, 4, 20);
        let mut listens: Vec<DayListen> = (0..4)
            .map(|n| named(day + n * 200, 10 + n, "Bo Marsh", &format!("Song {n}")))
            .collect();
        // A repeat is no new song, and three songs are too few.
        listens.push(named(day + 900, 10, "Bo Marsh", "Song 0"));
        listens.extend((0..3).map(|n| named(day + 1000 + n, 20 + n, "Cy Dell", "Other")));
        // Heard before the year, so no arrival however many songs.
        listens.extend((0..5).map(|n| named(day + 2000 + n, 30 + n, "Ana Vell", "Old")));
        let before = HashMap::from([("Ana Vell".to_string(), at(2025, 12, 30, 9))]);

        let moments = moments_of(&listens, &before, &HashMap::new(), None, utc_day);
        let arrivals: Vec<&Moment> = moments
            .iter()
            .filter(|m| matches!(m.what, MomentKind::Arrival { .. }))
            .collect();
        assert_eq!(
            arrivals,
            [&Moment {
                at: day,
                what: MomentKind::Arrival {
                    artist: "Bo Marsh".into(),
                    songs: 4
                }
            }]
        );
    }

    #[test]
    fn an_artist_returns_after_long_enough_away() {
        let back = at(2026, 6, 1, 18);
        let mut listens: Vec<DayListen> = (0..3)
            .map(|n| named(back + n * 200, 10 + n, "Ana Vell", &format!("Song {n}")))
            .collect();
        // Away long enough, back for one song only.
        listens.push(named(back + 5000, 40, "Cy Dell", "Lone"));
        // Away inside the year: January, then nothing until November.
        listens.insert(0, named(at(2026, 1, 3, 9), 50, "Bo Marsh", "Early"));
        listens.extend((0..3).map(|n| named(at(2026, 11, 3, 9) + n, 50 + n, "Bo Marsh", "Late")));

        let before = HashMap::from([
            ("Ana Vell".to_string(), at(2025, 4, 2, 18)),
            ("Cy Dell".to_string(), at(2024, 1, 1, 0)),
            ("Bo Marsh".to_string(), at(2025, 12, 30, 9)),
        ]);

        let moments = moments_of(&listens, &before, &HashMap::new(), None, utc_day);
        let returns: Vec<(&MomentKind, i64)> = moments
            .iter()
            .filter(|m| matches!(m.what, MomentKind::Return { .. }))
            .map(|m| (&m.what, m.at))
            .collect();
        assert_eq!(
            returns,
            [
                (
                    &MomentKind::Return {
                        artist: "Ana Vell".into(),
                        months: 14
                    },
                    back
                ),
                (
                    &MomentKind::Return {
                        artist: "Bo Marsh".into(),
                        months: 10
                    },
                    at(2026, 11, 3, 9)
                ),
            ]
        );
    }

    #[test]
    fn an_album_heard_whole_in_a_day_counts_how_many_times_over() {
        let album = |tracks: usize| AlbumOf {
            artist: "Ana Vell".into(),
            album: "Long Player".into(),
            tracks,
        };
        let albums: HashMap<i64, AlbumOf> = (1..=5).map(|id| (id, album(5))).collect();
        let day = at(2026, 2, 7, 10);

        // Twice through, and the first track a third time.
        let mut listens: Vec<DayListen> = (0..10)
            .map(|n| named(day + n * 200, n % 5 + 1, "Ana Vell", "Track"))
            .collect();
        listens.push(named(day + 3000, 1, "Ana Vell", "Track"));
        // Four of the five the day after.
        listens.extend((0..4).map(|n| named(day + DAY_SECS + n, n + 1, "Ana Vell", "Track")));

        let before = HashMap::from([("Ana Vell".to_string(), 0)]);
        let wholes = |albums: &HashMap<i64, AlbumOf>| -> Vec<Moment> {
            moments_of(&listens, &before, albums, None, utc_day)
                .into_iter()
                .filter(|m| matches!(m.what, MomentKind::Whole { .. }))
                .collect()
        };

        assert_eq!(
            wholes(&albums),
            [Moment {
                at: day,
                what: MomentKind::Whole {
                    album: "Long Player".into(),
                    artist: "Ana Vell".into(),
                    times: 2
                }
            }]
        );

        // An album of four tracks is too short to count.
        let short: HashMap<i64, AlbumOf> = (1..=4).map(|id| (id, album(4))).collect();
        assert!(wholes(&short).is_empty());
    }

    #[test]
    fn a_year_reads_its_moments_from_the_library() {
        let conn = library();
        let tz = utc();
        let ids: Vec<i64> = (0..5)
            .map(|n| track(&conn, &format!("Song {n}"), "Ana Vell", "Rock", (2020, 0)))
            .collect();
        for (n, id) in ids.iter().enumerate() {
            imported(&conn, *id, at(2026, 3, 9, 10) + n as i64 * 200);
        }

        let got = trends(&conn, 2026, &tz, date(2026, 12, 31));
        let kinds: Vec<&MomentKind> = got.moments.iter().map(|m| &m.what).collect();
        assert_eq!(
            kinds,
            [
                &MomentKind::LongestDay { ms: 900_000 },
                &MomentKind::First {
                    title: "Song 0".into(),
                    artist: "Ana Vell".into()
                },
                &MomentKind::Arrival {
                    artist: "Ana Vell".into(),
                    songs: 5
                },
                &MomentKind::Whole {
                    album: "Ana Vell LP".into(),
                    artist: "Ana Vell".into(),
                    times: 1
                },
            ]
        );
        assert_eq!(got.moments[0].at, at(2026, 3, 9, 0));
    }
}
