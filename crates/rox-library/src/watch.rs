#[cfg(any(windows, test))]
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;

use notify_debouncer_full::notify::event::{ModifyKind, RenameMode};
use notify_debouncer_full::notify::{EventKind, RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{Config, DebounceEventResult, Debouncer, new_debouncer_opt};
#[cfg(any(windows, test))]
use notify_debouncer_full::{FileIdCache, WatchRoot, file_id::FileId};

use crate::writer;

const DEBOUNCE: Duration = Duration::from_millis(1000);

#[cfg(windows)]
type Cache = NextToLast;
#[cfg(not(windows))]
type Cache = notify_debouncer_full::RecommendedCache;

/// Pairs the two halves of a rename on Windows, which come one right after the other without a
/// mark that ties them. The debouncer's own cache pairs them by file ID, and for that it opens
/// every file below the watched folders, one at a time, before the watch stands. Here every path
/// has the same ID: the debouncer keeps only the last old name, so the next new name is its other
/// half.
#[cfg(any(windows, test))]
struct NextToLast(FileId);

#[cfg(any(windows, test))]
impl NextToLast {
    fn new() -> Self {
        NextToLast(FileId::new_inode(0, 0))
    }
}

#[cfg(any(windows, test))]
impl FileIdCache for NextToLast {
    fn cached_file_id(&self, _path: &Path) -> Option<impl AsRef<FileId>> {
        Some(&self.0)
    }

    fn add_path(&mut self, _path: &Path, _recursive_mode: RecursiveMode) {}

    fn add_single_path(&mut self, _path: &Path) {}

    fn remove_path(&mut self, _path: &Path) {}

    fn rescan(&mut self, _roots: &[WatchRoot]) {}
}

pub struct WatchBatch {
    pub paths: Vec<PathBuf>,
    pub renames: Vec<(PathBuf, PathBuf)>,
}

pub struct LibraryWatcher {
    _debouncer: Debouncer<RecommendedWatcher, Cache>,
    events: async_channel::Receiver<WatchBatch>,
    watched: usize,
    total: usize,
}

impl LibraryWatcher {
    pub fn new(roots: &[PathBuf]) -> Option<LibraryWatcher> {
        let (tx, events) = async_channel::unbounded();
        let config = Config::default().with_timeout(DEBOUNCE);
        let handler = move |result: DebounceEventResult| {
            let Ok(batch) = result else {
                return;
            };
            let mut paths: Vec<PathBuf> = Vec::new();
            let mut renames: Vec<(PathBuf, PathBuf)> = Vec::new();
            for event in batch {
                if matches!(event.kind, EventKind::Access(_)) {
                    continue;
                }

                if matches!(
                    event.kind,
                    EventKind::Modify(ModifyKind::Name(RenameMode::Both))
                ) && let [from, to] = event.paths.as_slice()
                {
                    // The writer's clone renamed over the original is a modify. Passed as a rename
                    // it would dodge the self-write filter.
                    if writer::is_clone_path(from) {
                        paths.push(to.clone());
                    } else {
                        renames.push((from.clone(), to.clone()));
                    }
                    continue;
                }

                paths.extend(
                    event
                        .paths
                        .iter()
                        .filter(|p| !writer::is_clone_path(p))
                        .cloned(),
                );
            }
            if !paths.is_empty() || !renames.is_empty() {
                let _ = tx.try_send(WatchBatch { paths, renames });
            }
        };
        let mut debouncer: Debouncer<RecommendedWatcher, Cache> =
            new_debouncer_opt(config, handler, Cache::new()).ok()?;

        let mut watched = 0;
        for root in roots {
            if debouncer.watch(root, RecursiveMode::Recursive).is_ok() {
                watched += 1;
            }
        }
        Some(LibraryWatcher {
            _debouncer: debouncer,
            events,
            watched,
            total: roots.len(),
        })
    }

    pub fn events(&self) -> async_channel::Receiver<WatchBatch> {
        self.events.clone()
    }

    pub fn coverage(&self) -> (usize, usize) {
        (self.watched, self.total)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::Instant;

    use notify_debouncer_full::notify::{self, Event, EventHandler, Watcher, WatcherKind};

    use super::*;

    static SENDER: Mutex<Option<Box<dyn EventHandler>>> = Mutex::new(None);

    /// Hands the debouncer's end to the test, which plays the system.
    struct Played;

    impl Watcher for Played {
        fn new<F: EventHandler>(handler: F, _config: notify::Config) -> notify::Result<Self> {
            *SENDER.lock().unwrap() = Some(Box::new(handler));
            Ok(Played)
        }

        fn watch(&mut self, _path: &Path, _mode: RecursiveMode) -> notify::Result<()> {
            Ok(())
        }

        fn unwatch(&mut self, _path: &Path) -> notify::Result<()> {
            Ok(())
        }

        fn kind() -> WatcherKind {
            WatcherKind::NullWatcher
        }
    }

    #[test]
    fn renames_pair_up_from_their_order_alone() {
        let (tx, rx) = std::sync::mpsc::channel();
        let config = Config::default().with_timeout(Duration::from_millis(50));
        let handler = move |result: DebounceEventResult| {
            for event in result.unwrap_or_default() {
                let _ = tx.send((event.kind, event.paths.clone()));
            }
        };
        let mut debouncer: Debouncer<Played, NextToLast> =
            new_debouncer_opt(config, handler, NextToLast::new()).unwrap();
        let root = PathBuf::from("music");
        debouncer.watch(&root, RecursiveMode::Recursive).unwrap();

        let pairs =
            [("a.mp3", "b.mp3"), ("Old", "New")].map(|(from, to)| (root.join(from), root.join(to)));
        let mut system = SENDER.lock().unwrap().take().unwrap();
        for (from, to) in &pairs {
            for (mode, path) in [(RenameMode::From, from), (RenameMode::To, to)] {
                let kind = EventKind::Modify(ModifyKind::Name(mode));
                system.handle_event(Ok(Event::new(kind).add_path(path.clone())));
            }
        }

        for _ in &pairs {
            let (kind, paths) = rx.recv_timeout(Duration::from_secs(5)).unwrap();
            let both = EventKind::Modify(ModifyKind::Name(RenameMode::Both));
            assert_eq!(kind, both);
            assert!(
                pairs
                    .iter()
                    .any(|(from, to)| paths == [from.clone(), to.clone()]),
                "{paths:?}"
            );
        }
    }

    /// Every path named until `done`, or until the wait runs out.
    fn named(watcher: &LibraryWatcher, wait: Duration, done: &[&PathBuf]) -> Vec<PathBuf> {
        let events = watcher.events();
        let until = Instant::now() + wait;
        let mut seen: Vec<PathBuf> = Vec::new();

        while Instant::now() < until && !(done.iter().all(|path| seen.contains(path))) {
            match events.try_recv() {
                Ok(batch) => {
                    seen.extend(batch.paths);
                    seen.extend(batch.renames.into_iter().map(|(_, to)| to));
                }
                Err(_) => std::thread::sleep(Duration::from_millis(20)),
            }
        }
        seen
    }

    #[test]
    fn a_folder_made_after_the_watch_is_followed_and_a_read_says_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let old = root.join("Artist/Album");
        std::fs::create_dir_all(&old).unwrap();
        let track = old.join("1.flac");
        std::fs::write(&track, b"one").unwrap();

        let watcher = LibraryWatcher::new(std::slice::from_ref(&root)).unwrap();
        assert_eq!(watcher.coverage(), (1, 1));

        let new = root.join("Artist/Later");
        std::fs::create_dir(&new).unwrap();
        let first = new.join("1.flac");
        let wait = Duration::from_secs(20);
        assert!(named(&watcher, wait, &[&new]).contains(&new));

        std::fs::write(&first, b"later").unwrap();
        assert!(named(&watcher, wait, &[&first]).contains(&first));

        let moved = old.join("2.flac");
        std::fs::rename(&first, &moved).unwrap();
        assert!(named(&watcher, wait, &[&moved]).contains(&moved));

        // Let the rename's own echoes pass before the quiet stretch.
        named(&watcher, Duration::from_secs(3), &[&root]);
        std::fs::read(&track).unwrap();
        let after_a_read = named(&watcher, Duration::from_secs(3), &[&root]);
        assert_eq!(after_a_read, Vec::<PathBuf>::new());
    }
}
