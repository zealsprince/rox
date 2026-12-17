//! The sender list, read on a thread of its own every half second.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use super::{LIST, MAX_SENDERS, Map, NAME_LEN, read_names};
use crate::SenderId;

const EVERY: Duration = Duration::from_millis(500);

pub(crate) struct Directory {
    shared: Arc<Shared>,
}

struct Shared {
    stop: AtomicBool,
    generation: AtomicU64,
    senders: StdMutex<Vec<SenderId>>,
}

impl Directory {
    pub(crate) fn watch() -> Self {
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            generation: AtomicU64::new(0),
            senders: StdMutex::new(Vec::new()),
        });

        let thread = shared.clone();
        let started = std::thread::Builder::new()
            .name("rox-share directory".into())
            .spawn(move || run(thread));
        if let Err(err) = started {
            log::warn!("Spout directory thread: {err}");
        }

        Self { shared }
    }

    pub(crate) fn senders(&self) -> Vec<SenderId> {
        self.shared.senders.lock().unwrap().clone()
    }

    pub(crate) fn generation(&self) -> u64 {
        self.shared.generation.load(Ordering::Relaxed)
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}

fn run(shared: Arc<Shared>) {
    while !shared.stop.load(Ordering::Relaxed) {
        // A held list keeps the last look: the next one tries again.
        if let Some(mut names) = look() {
            names.sort();
            names.dedup();
            let senders: Vec<SenderId> = names.into_iter().map(SenderId::named).collect();

            let mut current = shared.senders.lock().unwrap();
            if *current != senders {
                *current = senders;
                shared.generation.fetch_add(1, Ordering::Relaxed);
            }
        }

        std::thread::sleep(EVERY);
    }
}

fn look() -> Option<Vec<String>> {
    let Some(list) = Map::open(LIST, false) else {
        return Some(Vec::new());
    };
    let _lock = list.mutex.try_lock()?;
    let mut names = read_names(&list.read(MAX_SENDERS * NAME_LEN));

    // Left behind by a sender that died: its info map went with it.
    names.retain(|name| Map::open(name, false).is_some());
    Some(names)
}
