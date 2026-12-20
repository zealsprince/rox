//! A calendar year of listening in review: the year's time, where in the calendar and the clock
//! it fell, what was new, and the top lists, all measured by time.
//!
//! Years are the local clock's. Measured time is filed by the UTC hour, and an hour goes to the
//! local month, day and hour its first minute falls in. In a zone a whole number of hours from
//! UTC that's exact. In a zone off by a half or a quarter hour, an hour's time lands whole in the
//! local hour it starts in, which is the same rule `total_between` cuts a range by.

use chrono::{
    DateTime, Datelike, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, TimeZone, Timelike,
};

use rox_library::listen_time::{self, FirstHeard, StationTime};
use rox_library::listens::{self, NamePlays, Rollup, TrackPlays};
use rox_library::rusqlite::{self, Connection};

/// More stations than anyone keeps, so every one is read.
const STATIONS_ALL: usize = 10_000;

/// Hours in a week, Monday midnight first.
pub const WEEK_HOURS: usize = 7 * 24;

/// The row limits a recap is read with.
#[derive(Clone, Copy, Debug)]
pub struct RecapAsk {
    pub names: usize,
    pub songs: usize,
    pub fold: bool,
}

/// One calendar year. Every amount is milliseconds.
#[derive(Clone, Default)]
pub struct Recap {
    pub year: i32,
    pub since: i64,
    pub until: i64,
    pub total: u64,
    /// The part of `total` timed as it played. The rest is counted at a track's length.
    pub measured: u64,
    pub plays: u64,
    pub months: [u64; 12],
    /// Monday first.
    pub weekdays: [u64; 7],
    pub hours: [u64; 24],
    /// One per day of the year, January 1 first.
    pub days: Vec<u64>,
    /// One per calendar week that touches the year, each by its hours from Monday midnight. Days
    /// of a week that fall in another year hold nothing.
    pub weeks: Vec<[u64; WEEK_HOURS]>,
    pub first: FirstHeard,
    pub artists: Vec<NamePlays>,
    pub albums: Vec<NamePlays>,
    pub genres: Vec<NamePlays>,
    pub tracks: Vec<TrackPlays>,
    pub playlists: Vec<NamePlays>,
    pub stations: Vec<StationTime>,
}

impl Recap {
    /// The part of `total` counted at a track's length.
    pub fn estimated(&self) -> u64 {
        self.total.saturating_sub(self.measured)
    }

    /// The day with the most time, as its date and its time. None for an empty year.
    pub fn longest_day(&self) -> Option<(NaiveDate, u64)> {
        let (ix, &ms) = self
            .days
            .iter()
            .enumerate()
            .rev()
            .max_by_key(|(_, ms)| **ms)?;

        if ms == 0 {
            return None;
        }

        NaiveDate::from_yo_opt(self.year, ix as u32 + 1).map(|date| (date, ms))
    }

    pub fn busiest_month(&self) -> Option<(usize, u64)> {
        busiest(&self.months)
    }

    pub fn busiest_weekday(&self) -> Option<(usize, u64)> {
        busiest(&self.weekdays)
    }

    pub fn busiest_hour(&self) -> Option<(usize, u64)> {
        busiest(&self.hours)
    }
}

/// The first of the largest, or None when everything is zero.
fn busiest(amounts: &[u64]) -> Option<(usize, u64)> {
    let (ix, &ms) = amounts
        .iter()
        .enumerate()
        .rev()
        .max_by_key(|(_, ms)| **ms)?;

    (ms > 0).then_some((ix, ms))
}

/// `[since, until)` of a local calendar year, in unix seconds.
pub fn year_bounds<Tz: TimeZone>(year: i32, tz: &Tz) -> Option<(i64, i64)> {
    let start = |year| NaiveDate::from_ymd_opt(year, 1, 1).map(|d| d.and_time(NaiveTime::MIN));

    Some((
        local_instant(start(year)?, tz)?,
        local_instant(start(year + 1)?, tz)?,
    ))
}

/// The instant a local wall-clock time names. A clock that skips past it, as some zones do at
/// midnight on a daylight saving change, starts the day at the hour after.
fn local_instant<Tz: TimeZone>(at: NaiveDateTime, tz: &Tz) -> Option<i64> {
    tz.from_local_datetime(&at)
        .earliest()
        .or_else(|| {
            tz.from_local_datetime(&(at + TimeDelta::hours(1)))
                .earliest()
        })
        .map(|t| t.timestamp())
}

fn local<Tz: TimeZone>(unix: i64, tz: &Tz) -> Option<DateTime<Tz>> {
    tz.timestamp_opt(unix, 0).single()
}

/// The local years anything was heard in, newest first.
pub fn years<Tz: TimeZone>(conn: &Connection, tz: &Tz) -> rusqlite::Result<Vec<i32>> {
    let (Some(first), Some(last)) = (listen_time::earliest(conn)?, listen_time::latest(conn)?)
    else {
        return Ok(Vec::new());
    };
    let (Some(first), Some(last)) = (local(first, tz), local(last, tz)) else {
        return Ok(Vec::new());
    };

    let mut out = Vec::new();
    for year in (first.year()..=last.year()).rev() {
        let Some((since, until)) = year_bounds(year, tz) else {
            continue;
        };

        // A listen whose track is gone counts no time, and it was still heard that year.
        if listen_time::total_between(conn, since, until)? > 0
            || listens::count_between(conn, since, until)? > 0
        {
            out.push(year);
        }
    }

    Ok(out)
}

/// The year in review, or None when the year can't be placed on the local clock.
pub fn recap<Tz: TimeZone>(
    conn: &Connection,
    year: i32,
    tz: &Tz,
    ask: &RecapAsk,
) -> rusqlite::Result<Option<Recap>> {
    let Some((since, until)) = year_bounds(year, tz) else {
        return Ok(None);
    };
    let (Some(jan_first), Some(dec_last)) = (
        NaiveDate::from_ymd_opt(year, 1, 1),
        NaiveDate::from_ymd_opt(year, 12, 31),
    ) else {
        return Ok(None);
    };

    let day_count = dec_last.ordinal() as usize;
    let lead = jan_first.weekday().num_days_from_monday() as usize;

    let mut recap = Recap {
        year,
        since,
        until,
        days: vec![0; day_count],
        weeks: vec![[0; WEEK_HOURS]; (lead + day_count).div_ceil(7)],
        ..Recap::default()
    };

    // Every amount in the calendar cards and the ridges comes from this one pass.
    for (quarter, ms) in listen_time::quarters(conn, since, until)? {
        let Some(at) = local(quarter, tz) else {
            continue;
        };
        if at.year() != year {
            continue;
        }

        let day = at.ordinal0() as usize;
        let weekday = at.weekday().num_days_from_monday() as usize;
        let hour = at.hour() as usize;

        recap.months[at.month0() as usize] += ms;
        recap.weekdays[weekday] += ms;
        recap.hours[hour] += ms;
        recap.days[day] += ms;
        recap.weeks[(lead + day) / 7][weekday * 24 + hour] += ms;
    }

    recap.total = recap.days.iter().sum();
    recap.measured = listen_time::measured_between(conn, since, until)?;
    recap.plays = listens::count_between(conn, since, until)?;
    recap.first = listen_time::first_heard(conn, since, until, ask.names)?;

    let rollup = |by, limit| listen_time::rollup(conn, by, since, until, limit, ask.fold);
    recap.artists = rollup(Rollup::Artist, ask.names)?;
    recap.genres = rollup(Rollup::Genre, ask.names)?;
    recap.tracks = listen_time::top_tracks(conn, since, until, ask.names)?;
    recap.playlists = listen_time::playlists(conn, since, until, ask.names)?;

    // A station files its name as the album, and it has a list of its own here.
    let stations = listen_time::stations(conn, since, until, STATIONS_ALL, ask.songs)?;
    let mut albums = rollup(Rollup::Album, ask.names + stations.len())?;
    albums.retain(|album| !stations.iter().any(|station| station.name == album.name));
    albums.truncate(ask.names);

    recap.albums = albums;
    recap.stations = stations.into_iter().take(ask.names).collect();

    Ok(Some(recap))
}

#[cfg(test)]
mod tests {
    use chrono::FixedOffset;
    use rox_library::listen_time::{Context, Spent};
    use rox_library::store;

    use super::*;

    const ASK: RecapAsk = RecapAsk {
        names: 10,
        songs: 3,
        fold: false,
    };

    fn library() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        conn.execute("UPDATE listen_time_since SET began = 0", [])
            .unwrap();
        conn
    }

    fn track(conn: &Connection, path: &str, artist: &str, duration_ms: i64) -> i64 {
        conn.execute(
            "INSERT INTO tracks (source, path, title, artist, album, genre, year, track_no,
                                 duration_ms, size, mtime)
             VALUES ('local', ?1, ?1, ?2, 'B', 'G', 0, 0, ?3, 0, 0)",
            rox_library::rusqlite::params![path, artist, duration_ms],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    /// Files `ms` for the UTC hour holding `unix`.
    fn heard(conn: &Connection, id: i64, title: &str, artist: &str, unix: i64, ms: u64) {
        listen_time::add(
            conn,
            &Spent {
                track_id: id,
                hour: listen_time::hour_of(unix),
                ms,
                title: title.into(),
                artist: artist.into(),
                album: "B".into(),
                genre: "G".into(),
                path: title.into(),
                context: Context::None,
            },
        )
        .unwrap();
    }

    fn utc(y: i32, m: u32, d: u32, h: u32) -> i64 {
        chrono::Utc
            .with_ymd_and_hms(y, m, d, h, 0, 0)
            .unwrap()
            .timestamp()
    }

    /// Two hours of the same listening around a UTC new year: one at 02:00 on January 1 and one
    /// at 20:00 on December 31.
    fn new_years_eve() -> Connection {
        let conn = library();
        let id = track(&conn, "/m/a.flac", "A", 180_000);
        heard(
            &conn,
            id,
            "Late",
            "Late Band",
            utc(2025, 12, 31, 20),
            60_000,
        );
        heard(&conn, id, "Early", "Early Band", utc(2026, 1, 1, 2), 30_000);
        conn
    }

    #[test]
    fn west_of_utc_the_first_hours_of_a_utc_year_are_the_old_years_night() {
        let conn = new_years_eve();
        let tz = FixedOffset::west_opt(5 * 3600).unwrap();

        assert_eq!(years(&conn, &tz).unwrap(), [2025]);

        let old = recap(&conn, 2025, &tz, &ASK).unwrap().unwrap();
        assert_eq!(old.total, 90_000);
        assert_eq!(old.months[11], 90_000);
        assert_eq!(old.hours[15], 60_000, "20:00 UTC is 15:00");
        assert_eq!(old.hours[21], 30_000, "02:00 UTC is 21:00 the day before");
        assert_eq!(old.busiest_hour(), Some((15, 60_000)));
        assert_eq!(
            old.longest_day(),
            Some((NaiveDate::from_ymd_opt(2025, 12, 31).unwrap(), 90_000))
        );
        assert_eq!(old.busiest_weekday(), Some((2, 90_000)), "a Wednesday");
        assert_eq!(old.first.songs, 2);

        let new = recap(&conn, 2026, &tz, &ASK).unwrap().unwrap();
        assert_eq!(new.total, 0);
        assert_eq!(new.longest_day(), None);
        assert_eq!(new.busiest_month(), None);
    }

    #[test]
    fn east_of_utc_the_last_hours_of_a_utc_year_are_the_new_years_morning() {
        let conn = new_years_eve();
        let tz = FixedOffset::east_opt(9 * 3600).unwrap();

        assert_eq!(years(&conn, &tz).unwrap(), [2026]);

        let new = recap(&conn, 2026, &tz, &ASK).unwrap().unwrap();
        assert_eq!(new.total, 90_000);
        assert_eq!(new.months[0], 90_000);
        assert_eq!(new.hours[5], 60_000, "20:00 UTC is 05:00 the next day");
        assert_eq!(new.hours[11], 30_000);
        assert_eq!(new.weekdays[3], 90_000, "January 1 2026 is a Thursday");
        assert_eq!(new.days[0], 90_000);

        // January 1 2026 is a Thursday, so the first week line starts three days early.
        assert_eq!(new.weeks.len(), 53);
        assert_eq!(new.weeks[0][3 * 24 + 5], 60_000);
        assert_eq!(new.weeks[0][3 * 24 + 11], 30_000);
        assert_eq!(new.weeks[0][..3 * 24].iter().sum::<u64>(), 0);

        assert_eq!(recap(&conn, 2025, &tz, &ASK).unwrap().unwrap().total, 0);
    }

    #[test]
    fn half_an_hour_off_an_hour_lands_whole_in_the_local_hour_it_starts_in() {
        let conn = new_years_eve();
        let tz = FixedOffset::east_opt(5 * 3600 + 1800).unwrap();

        // 20:00 UTC is 01:30 on January 1, so both hours are the new year's.
        let new = recap(&conn, 2026, &tz, &ASK).unwrap().unwrap();
        assert_eq!(new.total, 90_000);
        assert_eq!(new.hours[1], 60_000);
        assert_eq!(new.hours[7], 30_000);

        let (since, until) = year_bounds(2026, &tz).unwrap();
        assert_eq!(
            listen_time::total_between(&conn, since, until).unwrap(),
            new.total,
            "the cards and the range cut the year in the same place"
        );
    }

    #[test]
    fn a_year_splits_measured_from_estimated_and_knows_what_was_new() {
        let conn = library();
        let tz = FixedOffset::east_opt(0).unwrap();
        let old = track(&conn, "/m/old.flac", "Old Band", 200_000);
        let new = track(&conn, "/m/new.flac", "New Band", 100_000);

        heard(
            &conn,
            old,
            "/m/old.flac",
            "Old Band",
            utc(2024, 6, 1, 12),
            5_000,
        );
        heard(
            &conn,
            old,
            "/m/old.flac",
            "Old Band",
            utc(2025, 3, 3, 8),
            40_000,
        );
        heard(
            &conn,
            new,
            "/m/new.flac",
            "New Band",
            utc(2025, 3, 4, 9),
            70_000,
        );

        // An imported listen counts at the track's length.
        conn.execute(
            "INSERT INTO listens (track_id, played_at, title, artist, album, genre, path, origin)
             VALUES (?1, ?2, '/m/new.flac', 'New Band', 'B', 'G', '', 'lastfm')",
            [new, utc(2025, 3, 4, 10)],
        )
        .unwrap();

        assert_eq!(years(&conn, &tz).unwrap(), [2025, 2024]);

        let year = recap(&conn, 2025, &tz, &ASK).unwrap().unwrap();
        assert_eq!(year.total, 210_000);
        assert_eq!(year.measured, 110_000);
        assert_eq!(year.estimated(), 100_000);
        assert_eq!(year.plays, 1);
        assert_eq!(year.busiest_month(), Some((2, 210_000)));
        assert_eq!(
            year.longest_day(),
            Some((NaiveDate::from_ymd_opt(2025, 3, 4).unwrap(), 170_000))
        );

        assert_eq!((year.first.songs, year.first.artists), (1, 1));
        assert_eq!(year.first.top_artists, [("New Band".to_string(), 170_000)]);
        assert_eq!(year.artists[0].name, "New Band");
        assert_eq!(year.tracks[0].track_id, new);
    }

    #[test]
    fn a_station_is_no_album() {
        let conn = library();
        let tz = FixedOffset::east_opt(0).unwrap();
        let album = track(&conn, "/m/a.flac", "A", 180_000);
        conn.execute(
            "INSERT INTO tracks (source, path, title, artist, album, genre, year, track_no,
                                 duration_ms, size, mtime, remote_live)
             VALUES ('radio', 'https://host/jazz', 'Jazz FM', '', 'Jazz FM', '', 0, 0, 0, 0, 0, 1)",
            [],
        )
        .unwrap();
        let station = conn.last_insert_rowid();

        heard(&conn, album, "/m/a.flac", "A", utc(2025, 5, 1, 12), 60_000);
        listen_time::add(
            &conn,
            &Spent {
                track_id: station,
                hour: utc(2025, 5, 1, 13),
                ms: 600_000,
                album: "Jazz FM".into(),
                path: "https://host/jazz".into(),
                ..Spent::default()
            },
        )
        .unwrap();

        let year = recap(&conn, 2025, &tz, &ASK).unwrap().unwrap();
        assert_eq!(
            year.albums
                .iter()
                .map(|a| a.name.as_str())
                .collect::<Vec<_>>(),
            ["B"]
        );
        assert_eq!(year.stations[0].name, "Jazz FM");
        assert_eq!(year.total, 660_000);
    }

    #[test]
    fn nothing_heard_is_no_years() {
        let tz = FixedOffset::east_opt(0).unwrap();
        assert!(years(&library(), &tz).unwrap().is_empty());
    }
}
