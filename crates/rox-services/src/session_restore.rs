//! The saved session comes back after the window opens, read off the UI thread. Until it lands,
//! the presses that would act on it are held here, and persistence leaves the saved session as
//! it is on disk.

use std::cell::Cell;
use std::path::{Path, PathBuf};

use rox_core::settings::{LastTrack, QueueState, SessionState};
use rox_library::cue::TrackKey;
use rox_library::listen_time::Context as ListenContext;
use rox_library::{store, unknown};

use crate::player::Prefetched;
use crate::queue_context::EntryFrom;

/// What the last run saved, copied out of the settings for the background read.
pub struct Saved {
    queue: Option<QueueState>,
    track: Option<LastTrack>,
}

impl Saved {
    pub fn of(session: &SessionState) -> Option<Saved> {
        if session.last_queue.is_none() && session.last_track.is_none() {
            return None;
        }

        Some(Saved {
            queue: session.last_queue.clone(),
            track: session.last_track,
        })
    }
}

pub enum Restored {
    Queue {
        keys: Vec<TrackKey>,
        explicit: Vec<bool>,
        cursor: usize,
        position_secs: f64,
        station: String,
        prefetched: Prefetched,
        /// What each entry was queued from, by the entry.
        contexts: Vec<EntryFrom>,
    },
    Track {
        key: TrackKey,
        position_secs: f64,
        prefetched: Prefetched,
    },
    /// Nothing the session named is in the library any more.
    Gone,
    /// The library couldn't be read, so nothing is known about the session.
    Unavailable,
}

/// Reads the saved session against the library on its own connection. The queue wins, and the
/// last track stands in only when none of the queue is left, as the restore always did.
pub fn resolve(db_path: &Path, saved: &Saved) -> Restored {
    // Opening would make an empty database where the user's one should be.
    if !db_path.exists() {
        return Restored::Unavailable;
    }

    match read(db_path, saved) {
        Ok(restored) => restored,
        Err(e) => {
            log::warn!("session: couldn't read the library to restore it: {e}");
            Restored::Unavailable
        }
    }
}

/// Waits off the UI thread for the library's own open to settle, then reads. A failed open leaves
/// nothing to read against.
pub async fn resolve_after_open(db_path: PathBuf, saved: Saved) -> Restored {
    if !store::settled(&db_path).await {
        return Restored::Unavailable;
    }
    resolve(&db_path, &saved)
}

fn read(db_path: &Path, saved: &Saved) -> rox_library::rusqlite::Result<Restored> {
    let conn = store::open(db_path)?;

    let queued = saved
        .queue
        .iter()
        .flat_map(|q| q.entries.iter().map(|e| e.id));
    let ids: Vec<i64> = queued.chain(saved.track.map(|t| t.id)).collect();
    let found = store::keys_for_ids(&conn, &ids)?;

    // An Unknown row has nothing to open, so it never comes back into a queue.
    let key = |id: i64, sub: u16| {
        found
            .get(&id)
            .filter(|key| &*key.source != unknown::SOURCE)
            .map(|key| TrackKey { sub, ..key.clone() })
    };

    if let Some(queue) = &saved.queue {
        let mut keys = Vec::with_capacity(queue.entries.len());
        let mut explicit = Vec::with_capacity(queue.entries.len());
        let mut contexts = Vec::with_capacity(queue.entries.len());
        let mut cursor = 0;
        for (i, entry) in queue.entries.iter().enumerate() {
            let Some(key) = key(entry.id, entry.sub) else {
                continue;
            };
            if i <= queue.cursor {
                cursor = keys.len();
            }
            keys.push(key);
            explicit.push(entry.explicit);
            contexts.push(EntryFrom {
                heard: entry.from.as_ref().map_or(ListenContext::None, |from| {
                    ListenContext::from_columns(&from.kind, &from.id, &from.name)
                }),
                name: entry.origin.clone().map(Into::into),
                refill: entry.refill,
            });
        }

        if !keys.is_empty() {
            let prefetched = Prefetched::read(&conn, &keys);
            return Ok(Restored::Queue {
                keys,
                explicit,
                cursor,
                position_secs: queue.position_secs,
                station: queue.station.clone(),
                prefetched,
                contexts,
            });
        }
    }

    if let Some(track) = saved.track
        && let Some(key) = key(track.id, track.sub)
    {
        let prefetched = Prefetched::read(&conn, std::slice::from_ref(&key));
        return Ok(Restored::Track {
            key,
            position_secs: track.position_secs,
            prefetched,
        });
    }

    Ok(Restored::Gone)
}

/// A restore on its way, holding what was pressed before it lands.
#[derive(Default)]
pub(crate) struct PendingRestore {
    resume: Cell<bool>,
    pub(crate) added: Vec<TrackKey>,
    /// The library couldn't be read. Nothing will land, but the saved session is kept.
    pub(crate) unavailable: bool,
}

impl PendingRestore {
    pub(crate) fn unreadable() -> PendingRestore {
        PendingRestore {
            unavailable: true,
            ..PendingRestore::default()
        }
    }

    pub(crate) fn resumes(&self) -> bool {
        self.resume.get()
    }

    pub(crate) fn toggle(&self) {
        self.resume.set(!self.resume.get());
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Press {
    /// Play, pause or the media key: the transport toggle.
    Toggle,
    /// Tracks queued at the end or next, without playing them.
    Add,
    /// Something else played: a launch file, `add --now`, a double-click.
    PlayOther,
    Stop,
    /// The damaged library was set aside, so the saved ids name nothing.
    Fresh,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    /// The restore takes it: a toggle flips whether it plays on landing, an add queues after it.
    Hold,
    /// The restore is dropped, and the press acts as it would with nothing saved.
    Forget,
    /// No restore stands in the way.
    Pass,
}

pub(crate) fn press(pending: Option<&PendingRestore>, press: Press) -> Answer {
    let Some(pending) = pending else {
        return Answer::Pass;
    };

    match press {
        Press::Toggle | Press::Add if !pending.unavailable => Answer::Hold,
        // Nothing will land to resume, and the player has nothing else to toggle.
        Press::Toggle => Answer::Pass,
        Press::Add | Press::PlayOther | Press::Stop | Press::Fresh => Answer::Forget,
    }
}

/// Persistence writes the live session only once no restore is pending or unreadable. Saving
/// then would write nothing over a session that was never read.
pub(crate) fn keeps_saved(pending: Option<&PendingRestore>) -> bool {
    pending.is_some()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Found {
    Session,
    Gone,
    Unavailable,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Landing {
    /// Something else played or stopped meanwhile, so the restore is dropped.
    Drop,
    /// Unreadable with nothing pressed: keep the saved session and wait.
    Keep,
    /// Start the restored session, then play it if a toggle asked and queue the adds.
    Apply { resume: bool, added: Vec<TrackKey> },
    /// Nothing to restore: the adds start a queue of their own.
    Enqueue(Vec<TrackKey>),
}

pub(crate) fn landing(pending: Option<PendingRestore>, found: Found) -> Landing {
    let Some(pending) = pending else {
        return Landing::Drop;
    };

    match found {
        Found::Session => Landing::Apply {
            resume: pending.resumes(),
            added: pending.added,
        },

        Found::Unavailable if pending.added.is_empty() => Landing::Keep,

        Found::Gone | Found::Unavailable => Landing::Enqueue(pending.added),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn key(name: &str) -> TrackKey {
        TrackKey::from(PathBuf::from(format!("/music/{name}.flac")))
    }

    fn waiting() -> PendingRestore {
        PendingRestore::default()
    }

    #[test]
    fn with_nothing_pending_every_press_passes() {
        for each in [
            Press::Toggle,
            Press::Add,
            Press::PlayOther,
            Press::Stop,
            Press::Fresh,
        ] {
            assert_eq!(press(None, each), Answer::Pass);
        }
        assert!(!keeps_saved(None));
    }

    #[test]
    fn a_waiting_restore_holds_toggles_and_adds_and_forgets_for_anything_else() {
        let pending = waiting();

        assert_eq!(press(Some(&pending), Press::Toggle), Answer::Hold);
        assert_eq!(press(Some(&pending), Press::Add), Answer::Hold);
        assert_eq!(press(Some(&pending), Press::PlayOther), Answer::Forget);
        assert_eq!(press(Some(&pending), Press::Stop), Answer::Forget);
        assert_eq!(press(Some(&pending), Press::Fresh), Answer::Forget);
        assert!(keeps_saved(Some(&pending)));
    }

    #[test]
    fn an_unreadable_restore_keeps_the_saved_session_until_something_new_starts() {
        let pending = PendingRestore::unreadable();

        assert!(keeps_saved(Some(&pending)));
        assert_eq!(press(Some(&pending), Press::Toggle), Answer::Pass);
        assert_eq!(press(Some(&pending), Press::Add), Answer::Forget);
        assert_eq!(press(Some(&pending), Press::PlayOther), Answer::Forget);
        assert_eq!(press(Some(&pending), Press::Stop), Answer::Forget);
        assert_eq!(press(Some(&pending), Press::Fresh), Answer::Forget);
    }

    #[test]
    fn toggles_before_landing_decide_whether_it_plays() {
        let mut pending = waiting();
        pending.toggle();
        pending.added.push(key("a"));

        assert_eq!(
            landing(Some(pending), Found::Session),
            Landing::Apply {
                resume: true,
                added: vec![key("a")],
            }
        );

        let twice = waiting();
        twice.toggle();
        twice.toggle();
        assert_eq!(
            landing(Some(twice), Found::Session),
            Landing::Apply {
                resume: false,
                added: Vec::new(),
            }
        );
    }

    #[test]
    fn a_landing_after_something_else_played_is_dropped() {
        assert_eq!(landing(None, Found::Session), Landing::Drop);
        assert_eq!(landing(None, Found::Unavailable), Landing::Drop);
    }

    #[test]
    fn an_unreadable_library_keeps_waiting_unless_tracks_were_added() {
        assert_eq!(landing(Some(waiting()), Found::Unavailable), Landing::Keep);

        let mut added = waiting();
        added.added.push(key("b"));
        assert_eq!(
            landing(Some(added), Found::Unavailable),
            Landing::Enqueue(vec![key("b")])
        );
        assert_eq!(
            landing(Some(waiting()), Found::Gone),
            Landing::Enqueue(Vec::new())
        );
    }

    fn library(dir: &Path) -> (std::path::PathBuf, Vec<i64>) {
        let db = dir.join("library.db");
        let conn = store::open(&db).unwrap();
        store::init_schema(&conn).unwrap();

        let mut ids = Vec::new();
        for name in ["a", "b"] {
            conn.execute(
                "INSERT INTO tracks (path, title, artist, album, genre, year, track_no,
                                     duration_ms, size, mtime)
                 VALUES (?1, '', '', '', '', 0, 0, 0, 0, 0)",
                [format!("/music/{name}.flac")],
            )
            .unwrap();
            ids.push(conn.last_insert_rowid());
        }
        ids.push(unknown::row(&conn, "Artist", "Song", "").unwrap());
        (db, ids)
    }

    fn entry(id: i64) -> rox_core::settings::QueuedTrack {
        rox_core::settings::QueuedTrack {
            id,
            sub: 0,
            explicit: id % 2 == 0,
            from: None,
            origin: None,
            refill: false,
        }
    }

    fn queue(ids: &[i64], cursor: usize) -> Option<QueueState> {
        Some(QueueState {
            entries: ids.iter().copied().map(entry).collect(),
            cursor,
            position_secs: 12.5,
            station: String::new(),
        })
    }

    #[test]
    fn a_restored_queue_keeps_its_order_and_repeats_and_drops_what_is_gone() {
        let tmp = tempfile::tempdir().unwrap();
        let (db, ids) = library(tmp.path());
        let (a, b, unknown_row) = (ids[0], ids[1], ids[2]);

        // The cursor sits on the repeat of a, behind a missing id and the Unknown row.
        let saved = Saved {
            queue: queue(&[a, 999, unknown_row, b, a], 4),
            track: None,
        };
        let Restored::Queue {
            keys,
            explicit,
            cursor,
            position_secs,
            ..
        } = resolve(&db, &saved)
        else {
            panic!("the queue should come back");
        };

        assert_eq!(keys, vec![key("a"), key("b"), key("a")]);
        assert_eq!(explicit, vec![a % 2 == 0, b % 2 == 0, a % 2 == 0]);
        assert_eq!(cursor, 2);
        assert_eq!(position_secs, 12.5);
    }

    #[test]
    fn a_restored_queue_brings_back_what_each_entry_was_queued_from() {
        let tmp = tempfile::tempdir().unwrap();
        let (db, ids) = library(tmp.path());
        let (a, b) = (ids[0], ids[1]);

        let mut saved = queue(&[a, 999, b], 0).unwrap();
        let mix = ListenContext::Playlist {
            id: 7,
            name: "Mix".into(),
        };
        let (kind, id, name) = mix.columns();
        let from = rox_core::settings::QueuedFrom {
            kind: kind.into(),
            id,
            name: name.into(),
        };
        saved.entries[0].from = Some(from.clone());
        saved.entries[1].from = Some(from);
        saved.entries[2].origin = Some("Alpha".into());
        saved.entries[2].refill = true;

        let saved = Saved {
            queue: Some(saved),
            track: None,
        };
        let Restored::Queue { contexts, .. } = resolve(&db, &saved) else {
            panic!("the queue should come back");
        };

        assert_eq!(
            contexts,
            vec![
                mix.into(),
                EntryFrom {
                    heard: ListenContext::None,
                    name: Some("Alpha".into()),
                    refill: true,
                }
            ],
            "the gone entry takes its tag"
        );
    }

    #[test]
    fn the_last_track_stands_in_only_when_none_of_the_queue_is_left() {
        let tmp = tempfile::tempdir().unwrap();
        let (db, ids) = library(tmp.path());
        let track = LastTrack {
            id: ids[1],
            sub: 0,
            position_secs: 3.0,
        };

        let saved = Saved {
            queue: queue(&[998, 999], 0),
            track: Some(track),
        };
        assert!(matches!(
            resolve(&db, &saved),
            Restored::Track { key: found, .. } if found == key("b")
        ));

        let gone = Saved {
            queue: queue(&[998], 0),
            track: None,
        };
        assert!(matches!(resolve(&db, &gone), Restored::Gone));
    }

    #[test]
    fn an_unreadable_or_missing_library_is_unavailable_and_left_as_it_was() {
        let tmp = tempfile::tempdir().unwrap();
        let saved = Saved {
            queue: queue(&[1], 0),
            track: None,
        };

        let missing = tmp.path().join("missing.db");
        assert!(matches!(resolve(&missing, &saved), Restored::Unavailable));
        assert!(!missing.exists());

        let garbage = tmp.path().join("garbage.db");
        std::fs::write(&garbage, vec![0x5a; 64 * 1024]).unwrap();
        assert!(matches!(resolve(&garbage, &saved), Restored::Unavailable));
    }

    /// Runs the restore's wait, and answers what it landed, or None while it still waits.
    fn waiting_restore(
        db: PathBuf,
        cx: &mut gpui::TestAppContext,
    ) -> std::rc::Rc<std::cell::RefCell<Option<Restored>>> {
        let saved = Saved {
            queue: None,
            track: Some(LastTrack {
                id: 7,
                sub: 0,
                position_secs: 3.0,
            }),
        };
        let landed = std::rc::Rc::new(std::cell::RefCell::new(None));
        let into = landed.clone();
        let read = cx.background_executor.spawn(resolve_after_open(db, saved));
        cx.foreground_executor
            .spawn(async move { *into.borrow_mut() = Some(read.await) })
            .detach();
        landed
    }

    #[gpui::test]
    fn the_restore_reads_the_moment_the_open_settles(cx: &mut gpui::TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        store::init_schema(&store::open(&db).unwrap()).unwrap();

        let settling = store::settling(&db);
        let landed = waiting_restore(db.clone(), cx);
        cx.run_until_parked();
        assert!(landed.borrow().is_none(), "it waits while the open runs");

        settling.settle(true);
        cx.run_until_parked();
        assert!(matches!(*landed.borrow(), Some(Restored::Gone)));
    }

    #[gpui::test]
    fn a_failed_open_lands_the_restore_as_unavailable(cx: &mut gpui::TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        store::init_schema(&store::open(&db).unwrap()).unwrap();

        let settling = store::settling(&db);
        let landed = waiting_restore(db, cx);
        drop(settling);
        cx.run_until_parked();
        assert!(matches!(*landed.borrow(), Some(Restored::Unavailable)));
    }
}
