//! A Previous at the front of the queue that fills backward (ADR 17) is three
//! commands the engine already has: an insert behind the front track, a move
//! in front of it, and a plain Prev. These drive them through the real decode
//! loop, with a thread standing in for the output callback, to pin that the
//! engine needs nothing new for it.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use rox_library::locator::Locator;
use rox_playback::engine::{Cmd, Engine, StartQueue};
use rox_playback::rtrb::{self, Consumer};
use rox_playback::shared::Shared;

const RATE: u32 = 48_000;

/// Long enough that no test reaches a natural boundary.
const TRACK_SECS: f64 = 6.0;

struct Fixtures(PathBuf);

impl Drop for Fixtures {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Fixtures {
    fn new(name: &str) -> Fixtures {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "rox-queue-rewind-{name}-{}-{n}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("fixture directory");
        Fixtures(dir)
    }

    /// 16-bit stereo silence at the engine's rate.
    fn wav(&self, name: &str) -> Locator {
        let frames = (TRACK_SECS * RATE as f64) as u32;
        let data_len = frames * 4;
        let mut out: Vec<u8> = Vec::with_capacity(44 + data_len as usize);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data_len).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&RATE.to_le_bytes());
        out.extend_from_slice(&(RATE * 4).to_le_bytes());
        out.extend_from_slice(&4u16.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_len.to_le_bytes());
        out.resize(44 + data_len as usize, 0);

        let path = self.0.join(name);
        std::fs::write(&path, out).expect("fixture written");
        Locator::Local(path)
    }
}

/// The deadline only catches a broken build.
fn wait_for(what: &str, mut cond: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if cond() {
            return;
        }
        thread::sleep(Duration::from_millis(2));
    }

    panic!("timed out waiting for {what}");
}

/// The callback's side of the ring, paced at the device rate: discard on a
/// flush and ack it, otherwise play what's there and advance the clock.
fn speakers(shared: Arc<Shared>, mut ring: Consumer<f32>, stop: Arc<AtomicBool>) {
    const STEP: Duration = Duration::from_millis(10);
    let frames_per_step = (RATE as u64 * STEP.as_millis() as u64 / 1000) as usize;

    while !stop.load(Ordering::Relaxed) {
        let seq = shared.flush_seq.load(Ordering::Acquire);
        if seq != shared.flush_ack.load(Ordering::Relaxed) {
            if let Ok(stale) = ring.read_chunk(ring.slots()) {
                stale.commit_all();
            }
            shared.flush_ack.store(seq, Ordering::Release);
        } else if shared.playing.load(Ordering::Relaxed) {
            let frames = frames_per_step.min(ring.slots() / 2);
            if let Ok(chunk) = ring.read_chunk(frames * 2) {
                chunk.commit_all();
                shared
                    .frames_consumed
                    .fetch_add(frames as u64, Ordering::Relaxed);
            }
        }
        thread::sleep(STEP);
    }
}

struct Rig {
    shared: Arc<Shared>,
    tx: mpsc::Sender<Cmd>,
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

impl Rig {
    /// A session as `Session::start` builds one, restores included.
    fn start(locators: Vec<Locator>, explicit: Vec<bool>, start: usize) -> Rig {
        let shared = Arc::new(Shared::new(locators.len()));
        let (producer, consumer) = rtrb::RingBuffer::<f32>::new(RATE as usize);
        let (tx, rx) = mpsc::channel::<Cmd>();
        let engine = Engine::new(
            StartQueue {
                locators,
                start,
                explicit,
                ..StartQueue::default()
            },
            Arc::clone(&shared),
            producer,
            RATE,
            rx,
        );

        let stop = Arc::new(AtomicBool::new(false));
        let out = {
            let (shared, stop) = (Arc::clone(&shared), Arc::clone(&stop));
            thread::spawn(move || speakers(shared, consumer, stop))
        };
        let decode = thread::spawn(move || engine.run());

        Rig {
            shared,
            tx,
            stop,
            threads: vec![decode, out],
        }
    }

    fn send(&self, cmd: Cmd) {
        self.tx.send(cmd).expect("the engine is listening");
    }

    /// The pool index and seconds the speakers are on.
    fn audible(&self) -> Option<(usize, f64)> {
        self.shared.position(RATE)
    }

    fn hears(&self, idx: usize) -> bool {
        self.audible().is_some_and(|(at, _)| at == idx)
    }

    /// Pool indices in play order.
    fn order(&self) -> Vec<usize> {
        let snap = self.shared.queue_snapshot();
        snap.entries.iter().map(|e| e.idx).collect()
    }

    /// What the player's fill sends once the lookup has a track: insert behind
    /// the front entry, wait for the insert's id, move it in front, Prev.
    fn fill_ahead(&self, locator: Locator) {
        let snap = self.shared.queue_snapshot();
        let front = snap.entries[0].id;
        let idx = snap.entries.len();

        self.send(Cmd::Insert {
            after: Some(front),
            locators: vec![locator],
            groups: Vec::new(),
            gains: Vec::new(),
            spans: Vec::new(),
            explicit: false,
            and_play: false,
            start_secs: None,
        });

        let mut id = None;
        wait_for("the insert to publish", || {
            let snap = self.shared.queue_snapshot();
            id = snap.entries.iter().find(|e| e.idx == idx).map(|e| e.id);
            id.is_some()
        });

        self.send(Cmd::Move {
            id: id.unwrap(),
            after: None,
        });
        self.send(Cmd::Prev);
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = self.tx.send(Cmd::Quit);
        self.stop.store(true, Ordering::Relaxed);
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

/// Andrew's case: the front track is partway in, Previous fills the one
/// before it, then Next walks forward over it onto the old front and on.
#[test]
fn a_track_filled_in_ahead_of_the_front_plays_and_next_walks_on_from_it() {
    let fx = Fixtures::new("fill");
    let (sixth, seventh, fifth) = (fx.wav("06.wav"), fx.wav("07.wav"), fx.wav("05.wav"));
    let rig = Rig::start(vec![sixth, seventh], Vec::new(), 0);

    wait_for("the front track to play partway", || {
        rig.audible()
            .is_some_and(|(at, secs)| at == 0 && secs > 0.3)
    });

    rig.fill_ahead(fifth);
    wait_for("the filled track to play", || rig.hears(2));
    assert_eq!(rig.order(), vec![2, 0, 1], "in front of the old front");
    assert!(
        !rig.shared.queue_snapshot().entries[0].explicit,
        "context, like a dry-out batch"
    );

    rig.send(Cmd::Next);
    wait_for("Next onto the old front", || rig.hears(0));
    rig.send(Cmd::Next);
    wait_for("and on past it", || rig.hears(1));
}

/// The fill stacks: each press goes one further back.
#[test]
fn a_second_fill_goes_in_front_of_the_first() {
    let fx = Fixtures::new("twice");
    let (sixth, fifth, fourth) = (fx.wav("06.wav"), fx.wav("05.wav"), fx.wav("04.wav"));
    let rig = Rig::start(vec![sixth], Vec::new(), 0);
    wait_for("the front track to play", || rig.hears(0));

    rig.fill_ahead(fifth);
    wait_for("the fifth to play", || rig.hears(1));
    rig.fill_ahead(fourth);
    wait_for("the fourth to play", || rig.hears(2));

    assert_eq!(rig.order(), vec![2, 1, 0]);
}

/// What Previous does without the fill. Mid-queue it steps back however far
/// in the track is; at the front it restarts the track.
#[test]
fn previous_steps_back_mid_queue_and_restarts_at_the_front() {
    let fx = Fixtures::new("today");
    let (first, second) = (fx.wav("01.wav"), fx.wav("02.wav"));
    let rig = Rig::start(vec![first, second], Vec::new(), 1);

    wait_for("the second track to play partway", || {
        rig.audible()
            .is_some_and(|(at, secs)| at == 1 && secs > 0.3)
    });
    rig.send(Cmd::Prev);
    wait_for("the step back", || rig.hears(0));

    wait_for("the first track to play partway", || {
        rig.audible()
            .is_some_and(|(at, secs)| at == 0 && secs > 0.3)
    });
    let before = rig.audible().unwrap().1;
    rig.send(Cmd::Prev);
    wait_for("the restart", || {
        rig.audible()
            .is_some_and(|(at, secs)| at == 0 && secs < before - 0.2)
    });
}

/// The saved queue is the snapshot's entries and the audible cursor, and a
/// restore starts a session from them. A filled track comes back where it was.
#[test]
fn a_restore_from_the_saved_queue_keeps_the_filled_track() {
    let fx = Fixtures::new("restore");
    let (sixth, seventh, fifth) = (fx.wav("06.wav"), fx.wav("07.wav"), fx.wav("05.wav"));
    let (locators, explicit, cursor) = {
        let rig = Rig::start(vec![sixth.clone(), seventh.clone()], Vec::new(), 0);
        wait_for("the front track to play", || rig.hears(0));
        rig.fill_ahead(fifth.clone());
        wait_for("the filled track to play", || rig.hears(2));

        let snap = rig.shared.queue_snapshot();
        let (audible, _) = rig.audible().unwrap();
        let cursor = snap.entries.iter().position(|e| e.idx == audible).unwrap();
        let locators: Vec<Locator> = snap.entries.iter().map(|e| e.locator.clone()).collect();
        let explicit: Vec<bool> = snap.entries.iter().map(|e| e.explicit).collect();
        (locators, explicit, cursor)
    };
    assert_eq!(locators, vec![fifth, sixth, seventh]);
    assert_eq!(cursor, 0);

    let rig = Rig::start(locators, explicit, cursor);
    wait_for("the restored front to play", || rig.hears(0));
    rig.send(Cmd::Next);
    wait_for("Next onto the sixth", || rig.hears(1));
    rig.send(Cmd::Next);
    wait_for("and the seventh", || rig.hears(2));
}
