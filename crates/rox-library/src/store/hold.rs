use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

/// The open of one library file that checks and upgrades its schema. Until it settles, every
/// other `open` of that file refuses as busy. Dropping it unsettled counts as a failed open.
pub struct Settling {
    path: PathBuf,
    hold: Arc<Hold>,
}

struct Hold {
    outcome: OnceLock<bool>,
    // Closed when the open settles. Waiters only ever see the close.
    done: async_channel::Sender<()>,
    wait: async_channel::Receiver<()>,
}

fn holds() -> &'static Mutex<HashMap<PathBuf, Arc<Hold>>> {
    static HOLDS: OnceLock<Mutex<HashMap<PathBuf, Arc<Hold>>>> = OnceLock::new();
    HOLDS.get_or_init(Default::default)
}

fn hold_for(path: &Path) -> Option<Arc<Hold>> {
    holds().lock().unwrap().get(path).cloned()
}

/// Holds `path` for its own open. A second hold on the same path replaces the first, whose
/// waiters still get the first one's outcome.
pub fn settling(path: &Path) -> Settling {
    let (done, wait) = async_channel::bounded(1);
    let hold = Arc::new(Hold {
        outcome: OnceLock::new(),
        done,
        wait,
    });
    holds()
        .lock()
        .unwrap()
        .insert(path.to_path_buf(), hold.clone());

    Settling {
        path: path.to_path_buf(),
        hold,
    }
}

impl Settling {
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Lets every other open through and wakes whoever waits, with whether the open succeeded.
    pub fn settle(self, opened: bool) {
        self.finish(opened);
    }

    fn finish(&self, opened: bool) {
        if self.hold.outcome.set(opened).is_ok() {
            self.hold.done.close();
        }
    }
}

impl Drop for Settling {
    fn drop(&mut self) {
        self.finish(false);
    }
}

/// Whether `path` is held by an open that hasn't settled.
pub fn is_settling(path: &Path) -> bool {
    hold_for(path).is_some_and(|hold| hold.outcome.get().is_none())
}

/// Resolves once `path`'s own open has settled: true if it opened, false if it failed. A file
/// nobody holds is open to all, so it resolves true at once.
pub async fn settled(path: &Path) -> bool {
    let Some(hold) = hold_for(path) else {
        return true;
    };

    // The channel never carries a message, so this returns only on the close.
    let _ = hold.wait.recv().await;
    hold.outcome.get().copied().unwrap_or(false)
}

/// What `open` answers while the file's own open runs. Busy, since waiting is the cure.
pub(super) fn still_opening() -> rusqlite::Error {
    rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_BUSY),
        Some("the library is still opening".to_string()),
    )
}

#[cfg(test)]
mod tests {
    use crate::store::{self, is_busy};

    #[test]
    fn a_held_file_refuses_every_other_open_until_it_settles() {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        let other = tmp.path().join("other.db");

        let settling = store::settling(&db);
        assert!(store::open(&db).is_err_and(|e| is_busy(&e)));
        assert!(!db.exists(), "a refused open makes no file");
        assert!(store::open(&other).is_ok(), "only the held path waits");
        assert!(store::open_settling(&settling).is_ok());

        settling.settle(true);
        assert!(store::open(&db).is_ok());
    }

    #[test]
    fn dropping_a_hold_unsettled_lets_the_others_through() {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");

        drop(store::settling(&db));
        assert!(!store::is_settling(&db));
        assert!(store::open(&db).is_ok());
    }
}
