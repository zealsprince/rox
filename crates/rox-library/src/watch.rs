use std::path::PathBuf;
use std::time::Duration;

use notify_debouncer_full::notify::event::{ModifyKind, RenameMode};
use notify_debouncer_full::notify::{EventKind, RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{DebounceEventResult, Debouncer, RecommendedCache, new_debouncer};

use crate::writer;

const DEBOUNCE: Duration = Duration::from_millis(1000);

pub struct WatchBatch {
    pub paths: Vec<PathBuf>,
    pub renames: Vec<(PathBuf, PathBuf)>,
}

pub struct LibraryWatcher {
    _debouncer: Debouncer<RecommendedWatcher, RecommendedCache>,
    events: async_channel::Receiver<WatchBatch>,
    watched: usize,
    total: usize,
}

impl LibraryWatcher {
    pub fn new(roots: &[PathBuf]) -> Option<LibraryWatcher> {
        let (tx, events) = async_channel::unbounded();
        let mut debouncer = new_debouncer(DEBOUNCE, None, move |result: DebounceEventResult| {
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
        })
        .ok()?;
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
    use std::time::Instant;

    use super::*;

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
