//! A long track left partway picks up there the next time it starts. The player's pump feeds
//! this the audible position, and it keeps the point in the library.

use std::time::{Duration, Instant};

use rox_library::resume::{self, Point};
use rox_library::rusqlite::Connection;
use rox_library::store;

/// Left this early, a track was only tried, and it starts over next time.
const HEAD_SECS: f64 = 10.0;

/// Left this close to its end, a track is finished.
const TAIL_SECS: f64 = 30.0;

/// A track still this close to its start began at the start. One started further in was put
/// there by a bookmark or a restored session, and that choice stands.
const START_WINDOW_SECS: f64 = 2.0;

/// Two reads of one track's length never differ by more than this.
const SAME_LENGTH_SECS: f64 = 1.5;

/// How often a playing track's point is written, so a crash loses little of it.
const SAVE_EVERY: Duration = Duration::from_secs(15);

/// After a pick-up the engine still reports the track's start until the seek lands. Positions
/// short of the point are passed over for this long, or the start would be taken for where the
/// listener is.
const LANDING_WAIT: Duration = Duration::from_secs(2);
const LANDING_SLACK_SECS: f64 = 0.5;

const RETRY_EVERY: Duration = Duration::from_secs(1);

pub fn long_enough(duration_secs: f64, min_minutes: u32) -> bool {
    duration_secs >= f64::from(min_minutes) * 60.0
}

/// The point worth keeping for a track left at `position_secs`, or None when it starts over.
pub fn keep(position_secs: f64, duration_secs: f64) -> Option<u32> {
    let worth = position_secs >= HEAD_SECS && position_secs < duration_secs - TAIL_SECS;
    worth.then(|| (position_secs * 1000.0).round() as u32)
}

/// Where a track that just started should jump to, from the point saved for it.
pub fn pick_up(point: Point, position_secs: f64, duration_secs: f64) -> Option<f64> {
    let saved_length = f64::from(point.duration_ms) / 1000.0;
    if (saved_length - duration_secs).abs() > SAME_LENGTH_SECS {
        return None;
    }
    if position_secs >= START_WINDOW_SECS {
        return None;
    }

    let at = f64::from(point.position_ms) / 1000.0;
    keep(at, duration_secs).map(|_| at)
}

/// The audible track, read off the session on each tick.
#[derive(Clone, Copy)]
pub struct At {
    /// The player's count of sessions, so index 0 of the next queue is a new track.
    pub session: u64,
    pub idx: usize,
    pub secs: f64,
}

/// What the player knows of a track, asked for once when it becomes audible.
pub struct Facts {
    pub track_id: Option<i64>,
    /// None until the engine has opened the track.
    pub duration_secs: Option<f64>,
    pub live: bool,
}

struct Watch {
    track_id: i64,
    duration_secs: f64,
    secs: f64,
    /// What the library holds for this track, so an unchanged point isn't written again.
    stored: Option<u32>,
    written_at: Instant,
    landing: Option<(f64, Instant)>,
}

impl Watch {
    fn hear(&mut self, secs: f64) {
        if let Some((at, since)) = self.landing {
            if secs + LANDING_SLACK_SECS < at && since.elapsed() < LANDING_WAIT {
                return;
            }
            self.landing = None;
        }

        self.secs = secs;
    }
}

#[derive(Default)]
pub struct Resume {
    /// The audible track already looked at, long or not.
    seen: Option<(u64, usize)>,
    watch: Option<Watch>,
    conn: Option<Connection>,
    /// When the library was last asked for and didn't answer.
    asked: Option<Instant>,
}

impl Resume {
    /// One pump tick. `min_minutes` is None while the setting is off. Returns where to seek when
    /// the track that just became audible has a point to pick up.
    pub fn tick(
        &mut self,
        at: Option<At>,
        min_minutes: Option<u32>,
        facts: impl FnOnce() -> Facts,
    ) -> Option<f64> {
        let (Some(at), Some(min_minutes)) = (at, min_minutes) else {
            self.leave();
            return None;
        };

        if self.seen == Some((at.session, at.idx)) {
            if let Some(watch) = self.watch.as_mut() {
                watch.hear(at.secs);
                if watch.written_at.elapsed() >= SAVE_EVERY {
                    self.write();
                }
            }
            return None;
        }

        self.leave();
        let facts = facts();
        if facts.live {
            self.seen = Some((at.session, at.idx));
            return None;
        }

        // Not open yet, so the next tick asks again.
        let duration_secs = facts.duration_secs?;

        let long = facts
            .track_id
            .filter(|_| long_enough(duration_secs, min_minutes));
        let Some(track_id) = long else {
            self.seen = Some((at.session, at.idx));
            return None;
        };

        // The library can still be opening when a restored session starts playing. The track
        // is asked about again until it answers, or the rest of this play would go unwatched.
        let conn = connection(&mut self.conn, &mut self.asked)?;
        self.seen = Some((at.session, at.idx));

        // A point that couldn't be read is left alone: watching the track anyway would write
        // its start over the point.
        let stored = resume::get(conn, track_id).ok()?;
        let jump = stored.and_then(|point| pick_up(point, at.secs, duration_secs));

        self.watch = Some(Watch {
            track_id,
            duration_secs,
            secs: jump.unwrap_or(at.secs),
            stored: stored.map(|point| point.position_ms),
            written_at: Instant::now(),
            landing: jump.map(|at| (at, Instant::now())),
        });
        jump
    }

    /// The watched track is no longer the audible one: its point is written, and whatever
    /// plays next is looked at afresh.
    pub fn leave(&mut self) {
        self.write();
        self.watch = None;
        self.seen = None;
    }

    fn write(&mut self) {
        let Some(watch) = self.watch.as_mut() else {
            return;
        };
        watch.written_at = Instant::now();

        let want = keep(watch.secs, watch.duration_secs);
        if want == watch.stored {
            return;
        }
        let Some(conn) = connection(&mut self.conn, &mut self.asked) else {
            return;
        };

        let done = match want {
            Some(position_ms) => resume::set(
                conn,
                watch.track_id,
                Point {
                    position_ms,
                    duration_ms: (watch.duration_secs * 1000.0).round() as u32,
                },
            ),
            None => resume::clear(conn, watch.track_id),
        };

        match done {
            Ok(()) => watch.stored = want,

            // A scan holds the lock. The next round writes it.
            Err(e) if store::is_busy(&e) => {}

            Err(e) => log::debug!(
                "resume: the point for track {} wasn't saved: {e}",
                watch.track_id
            ),
        }
    }

    #[cfg(test)]
    fn over(conn: Connection) -> Self {
        Resume {
            conn: Some(conn),
            ..Resume::default()
        }
    }
}

/// Opened on first use. The store refuses it while the library's own open runs, and a later
/// use tries again.
fn connection<'a>(
    slot: &'a mut Option<Connection>,
    asked: &mut Option<Instant>,
) -> Option<&'a Connection> {
    if slot.is_none() {
        // The pump asks on every tick, and a library that doesn't answer isn't opened that often.
        if asked.is_some_and(|at| at.elapsed() < RETRY_EVERY) {
            return None;
        }
        *asked = Some(Instant::now());

        *slot = open();
    }

    slot.as_ref()
}

/// A test never opens the library in the user's data folder.
#[cfg(test)]
fn open() -> Option<Connection> {
    None
}

#[cfg(not(test))]
fn open() -> Option<Connection> {
    let db = rox_core::settings::data_dir_unmade().join("library.db");

    // Opening would make an empty database where the user's one should be.
    if !db.exists() {
        return None;
    }
    let conn = store::open(&db).ok()?;

    // These reads and writes run on the UI thread. With no busy handler a locked database
    // answers at once, and the point is written on a later round.
    conn.busy_handler(None::<fn(i32) -> bool>).ok()?;
    Some(conn)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: f64 = 3_600.0;
    const MIX: i64 = 7;

    fn library() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        conn
    }

    fn at(session: u64, idx: usize, secs: f64) -> Option<At> {
        Some(At { session, idx, secs })
    }

    fn track(track_id: i64, duration_secs: f64) -> impl FnOnce() -> Facts {
        move || Facts {
            track_id: Some(track_id),
            duration_secs: Some(duration_secs),
            live: false,
        }
    }

    fn unasked() -> Facts {
        panic!("a track already looked at was asked about again")
    }

    fn stored(resume: &Resume, track_id: i64) -> Option<u32> {
        resume::get(resume.conn.as_ref().unwrap(), track_id)
            .unwrap()
            .map(|point| point.position_ms)
    }

    #[test]
    fn a_track_counts_as_long_from_the_minimum_up() {
        assert!(long_enough(30.0 * 60.0, 30));
        assert!(!long_enough(30.0 * 60.0 - 1.0, 30));
    }

    #[test]
    fn a_track_barely_started_or_all_but_over_keeps_no_point() {
        assert_eq!(keep(5.0, 2.0 * HOUR), None);
        assert_eq!(keep(HOUR, 2.0 * HOUR), Some(3_600_000));
        assert_eq!(keep(2.0 * HOUR - 10.0, 2.0 * HOUR), None);
    }

    #[test]
    fn a_point_moves_only_a_track_of_the_same_length_that_began_at_its_start() {
        let point = Point {
            position_ms: 3_600_000,
            duration_ms: 7_200_000,
        };

        assert_eq!(pick_up(point, 0.02, 2.0 * HOUR), Some(HOUR));
        assert_eq!(pick_up(point, 0.02, 2.0 * HOUR + 1.0), Some(HOUR));
        assert_eq!(
            pick_up(point, 0.02, 3.0 * HOUR),
            None,
            "another track with the id"
        );
        assert_eq!(
            pick_up(point, 900.0, 2.0 * HOUR),
            None,
            "started from a bookmark"
        );
    }

    #[test]
    fn a_mix_left_halfway_starts_there_next_time_and_from_the_top_once_finished() {
        let mut resume = Resume::over(library());

        // An hour in, then another queue takes over.
        assert_eq!(
            resume.tick(at(1, 0, 0.0), Some(30), track(MIX, 2.0 * HOUR)),
            None
        );
        assert_eq!(resume.tick(at(1, 0, HOUR), Some(30), unasked), None);
        resume.leave();
        assert_eq!(stored(&resume, MIX), Some(3_600_000));

        // The next day it starts from the top and is moved to the hour.
        let jump = resume.tick(at(2, 3, 0.01), Some(30), track(MIX, 2.0 * HOUR));
        assert_eq!(jump, Some(HOUR));

        // The seek hasn't landed, so the start the engine still reports isn't where it's left.
        assert_eq!(resume.tick(at(2, 3, 0.03), Some(30), unasked), None);
        resume.leave();
        assert_eq!(stored(&resume, MIX), Some(3_600_000));

        // Played to its end, the point goes.
        resume.tick(at(3, 0, 0.0), Some(30), track(MIX, 2.0 * HOUR));
        resume.tick(at(3, 0, HOUR), Some(30), unasked);
        resume.tick(at(3, 0, 2.0 * HOUR - 1.0), Some(30), unasked);
        assert_eq!(resume.tick(at(3, 1, 0.0), Some(30), track(8, 200.0)), None);
        assert_eq!(stored(&resume, MIX), None);
    }

    #[test]
    fn a_short_track_a_station_and_a_switched_off_setting_keep_nothing() {
        let mut resume = Resume::over(library());

        resume.tick(at(1, 0, 0.0), Some(30), track(8, 200.0));
        resume.tick(at(1, 0, 100.0), Some(30), unasked);
        resume.leave();
        assert_eq!(stored(&resume, 8), None);

        let station = || Facts {
            track_id: Some(9),
            duration_secs: None,
            live: true,
        };
        resume.tick(at(2, 0, 0.0), Some(30), station);
        resume.tick(at(2, 0, HOUR), Some(30), unasked);
        resume.leave();
        assert_eq!(stored(&resume, 9), None);

        resume.tick(at(3, 0, 0.0), None, unasked);
        resume.tick(at(3, 0, HOUR), None, unasked);
        resume.leave();
        assert_eq!(stored(&resume, MIX), None);
    }

    #[test]
    fn a_track_the_engine_hasnt_opened_is_asked_about_again() {
        let mut resume = Resume::over(library());
        let unopened = || Facts {
            track_id: Some(MIX),
            duration_secs: None,
            live: false,
        };

        resume.tick(at(1, 0, 0.0), Some(30), unopened);
        resume.tick(at(1, 0, 0.5), Some(30), track(MIX, 2.0 * HOUR));
        resume.tick(at(1, 0, HOUR), Some(30), unasked);
        resume.leave();

        assert_eq!(stored(&resume, MIX), Some(3_600_000));
    }

    #[test]
    fn a_long_track_is_asked_about_again_until_the_library_answers() {
        let mut resume = Resume::default();

        resume.tick(at(1, 0, 0.0), Some(30), track(MIX, 2.0 * HOUR));
        assert!(resume.seen.is_none());

        resume.conn = Some(library());
        resume.tick(at(1, 0, 600.0), Some(30), track(MIX, 2.0 * HOUR));
        resume.tick(at(1, 0, HOUR), Some(30), unasked);
        resume.leave();

        assert_eq!(stored(&resume, MIX), Some(3_600_000));
    }
}
