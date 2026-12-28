//! Stops a stream that has nothing to play, and starts it again when it has.
//!
//! A running stream is what Windows and macOS read as "audio is in use", which holds the machine
//! awake, and on every system it wakes the sound server for silence. The stream's owner thread
//! does the stopping and starting, since the stream never leaves it.

use std::sync::atomic::{AtomicBool, Ordering, fence};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use super::OutputStream;
use crate::shared::Shared;

/// How long there's nothing to play before the stream rests. A pause shorter than this resumes
/// on a running device.
pub(super) const AFTER: Duration = Duration::from_secs(5);
/// How often a running stream's owner looks.
pub(super) const LOOK: Duration = Duration::from_secs(1);

/// Whether the output rests, and the way to its owner thread.
#[derive(Default)]
pub struct Rest {
    resting: AtomicBool,
    owner: Mutex<Weak<Sender<()>>>,
}

impl Rest {
    /// The newest stream's owner. Weak, because the owner closes the stream once the strong one
    /// goes.
    pub(super) fn wake_through(&self, owner: &Arc<Sender<()>>) {
        *self.owner.lock().unwrap_or_else(|e| e.into_inner()) = Arc::downgrade(owner);
        self.resting.store(false, Ordering::Relaxed);
    }

    pub fn resting(&self) -> bool {
        self.resting.load(Ordering::Relaxed)
    }

    pub(crate) fn rouse(&self, wanted: impl FnOnce() -> bool) -> bool {
        // Pairs with the fence in `lie_down`: either this sees the stream resting, or the owner
        // sees what the caller just asked for.
        fence(Ordering::SeqCst);
        if !self.resting() || !wanted() {
            return false;
        }

        if !self.resting.swap(false, Ordering::Relaxed) {
            return false;
        }

        let owner = self.owner.lock().unwrap_or_else(|e| e.into_inner());
        owner.upgrade().is_some_and(|owner| owner.send(()).is_ok())
    }

    /// Says the stream rests, unless something was asked for meanwhile.
    fn lie_down(&self, wanted: impl FnOnce() -> bool) -> bool {
        self.resting.store(true, Ordering::Relaxed);
        fence(Ordering::SeqCst);

        // A swap that finds it already false means a rouse has sent its word, which the owner
        // reads straight after.
        !wanted() || !self.resting.swap(false, Ordering::Relaxed)
    }
}

/// How long there's been nothing to play.
#[derive(Default)]
struct Quiet {
    since: Option<Instant>,
}

impl Quiet {
    fn due(&mut self, wanted: bool, now: Instant, after: Duration) -> bool {
        if wanted {
            self.since = None;
            return false;
        }

        now.duration_since(*self.since.get_or_insert(now)) >= after
    }
}

/// Holds `stream` until the other end of `keep` goes.
pub(super) fn hold(
    stream: &dyn OutputStream,
    shared: &Shared,
    keep: &Receiver<()>,
    after: Duration,
    look: Duration,
) {
    let mut quiet = Quiet::default();

    loop {
        if keep.recv_timeout(look) == Err(RecvTimeoutError::Disconnected) {
            return;
        }

        if !quiet.due(shared.wants_output(), Instant::now(), after) {
            continue;
        }
        if !shared.rest.lie_down(|| shared.wants_output()) {
            quiet = Quiet::default();
            continue;
        }

        if let Err(e) = stream.rest() {
            log::info!("audio output keeps running while there's nothing to play: {e}");
            shared.rest.resting.store(false, Ordering::Relaxed);

            while keep.recv().is_ok() {}
            return;
        }
        log::info!("audio output rests");

        if keep.recv().is_err() {
            return;
        }

        // Nothing would play until the device came back, so it's opened again.
        if let Err(e) = stream.wake() {
            log::error!("audio output didn't come back from its rest: {e}");
            shared.device_lost.store(true, Ordering::Release);
        } else {
            log::info!("audio output runs again");
        }
        quiet = Quiet::default();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::thread::JoinHandle;

    use rtrb::{Consumer, Producer, RingBuffer};

    use super::*;
    use crate::output::fill;
    use crate::scratch::Scratch;

    const LONG: Duration = Duration::from_secs(5);
    const SOON: Duration = Duration::from_millis(60);
    const TICK: Duration = Duration::from_millis(2);

    /// A device that asks [`fill`] for a block every tick while it runs, and keeps what it's
    /// given.
    struct Device {
        running: Arc<AtomicBool>,
        pauses: bool,
        closed: Arc<AtomicBool>,
        clock: Option<JoinHandle<()>>,
    }

    impl OutputStream for Device {
        fn rest(&self) -> Result<(), String> {
            if !self.pauses {
                return Err("can't pause".into());
            }

            self.running.store(false, Ordering::SeqCst);
            Ok(())
        }

        fn wake(&self) -> Result<(), String> {
            self.running.store(true, Ordering::SeqCst);
            Ok(())
        }
    }

    impl Drop for Device {
        fn drop(&mut self) {
            self.closed.store(true, Ordering::SeqCst);
            if let Some(clock) = self.clock.take() {
                clock.join().unwrap();
            }
        }
    }

    struct Rig {
        shared: Arc<Shared>,
        running: Arc<AtomicBool>,
        closed: Arc<AtomicBool>,
        heard: Arc<Mutex<Vec<f32>>>,
        feed: Producer<f32>,
        _tap: Consumer<f32>,
        keep: Option<Arc<Sender<()>>>,
        owner: Option<JoinHandle<()>>,
    }

    impl Rig {
        fn new(pauses: bool) -> Rig {
            let shared = Arc::new(Shared::new(1));
            let running = Arc::new(AtomicBool::new(true));
            let closed = Arc::new(AtomicBool::new(false));
            let heard = Arc::new(Mutex::new(Vec::new()));
            let (feed, mut ring) = RingBuffer::<f32>::new(96_000);
            let (mut tap_tx, tap) = RingBuffer::<f32>::new(1024);
            let (keep, keep_rx) = mpsc::channel();
            let keep = Arc::new(keep);
            shared.rest.wake_through(&keep);

            let clock = {
                let (shared, running, closed, heard) = (
                    shared.clone(),
                    running.clone(),
                    closed.clone(),
                    heard.clone(),
                );
                std::thread::spawn(move || {
                    while !closed.load(Ordering::SeqCst) {
                        std::thread::sleep(TICK);
                        if !running.load(Ordering::SeqCst) {
                            continue;
                        }

                        let mut block = [0.0f32; 64];
                        fill(&mut block, 2, &shared, &mut ring, &mut tap_tx);
                        let left = block.iter().step_by(2).copied();
                        heard.lock().unwrap().extend(left);
                    }
                })
            };

            let device = Device {
                running: running.clone(),
                pauses,
                closed: closed.clone(),
                clock: Some(clock),
            };
            let owner = {
                let shared = shared.clone();
                std::thread::spawn(move || hold(&device, &shared, &keep_rx, SOON, TICK))
            };

            Rig {
                shared,
                running,
                closed,
                heard,
                feed,
                _tap: tap,
                keep: Some(keep),
                owner: Some(owner),
            }
        }

        /// Frame `n` holds `n + 1`, so silence and the first frame can't be mixed up.
        fn push(&mut self, frames: std::ops::Range<usize>) {
            for n in frames {
                self.feed.push(n as f32 + 1.0).unwrap();
                self.feed.push(0.0).unwrap();
            }
        }

        fn play(&self, playing: bool) {
            self.shared.playing.store(playing, Ordering::Relaxed);
            self.shared.rouse();
        }

        fn sounds(&self) -> Vec<f32> {
            let heard = self.heard.lock().unwrap();
            heard.iter().copied().filter(|s| *s != 0.0).collect()
        }

        fn running(&self) -> bool {
            self.running.load(Ordering::SeqCst)
        }

        fn wait(&self, what: &str, done: impl Fn(&Rig) -> bool) {
            let end = Instant::now() + LONG;
            while !done(self) {
                assert!(Instant::now() < end, "timed out waiting for {what}");
                std::thread::sleep(Duration::from_millis(1));
            }
        }

        fn wait_rest(&self) {
            self.wait("the rest", |rig| !rig.running());
        }
    }

    impl Drop for Rig {
        fn drop(&mut self) {
            self.keep = None;
            self.owner.take().unwrap().join().unwrap();
            assert!(self.closed.load(Ordering::SeqCst), "the stream closed");
        }
    }

    #[test]
    fn a_pause_rests_the_stream_and_play_carries_on_at_the_next_frame() {
        let mut rig = Rig::new(true);
        rig.push(0..4_000);
        rig.wait("some sound", |rig| rig.sounds().len() > 200);
        assert!(rig.running(), "playing never rests");

        rig.play(false);
        rig.wait_rest();
        let at = rig.shared.frames_consumed.load(Ordering::Relaxed);
        assert_eq!(rig.sounds().len() as u64, at);

        rig.play(true);
        rig.wait("the rest of the track", |rig| rig.sounds().len() == 4_000);
        let whole: Vec<f32> = (1..=4_000).map(|n| n as f32).collect();
        assert_eq!(rig.sounds(), whole, "no frame lost or played twice");
        assert_eq!(rig.shared.frames_consumed.load(Ordering::Relaxed), 4_000);
    }

    #[test]
    fn playing_a_dry_ring_keeps_the_stream_until_the_queue_ends() {
        let rig = Rig::new(true);
        std::thread::sleep(SOON * 3);
        assert!(rig.running(), "a stalled track is still playing");

        rig.shared.ended.store(true, Ordering::Relaxed);
        rig.wait_rest();

        rig.shared.ended.store(false, Ordering::Relaxed);
        assert!(rig.shared.rouse());
        rig.wait("the wake", Rig::running);
    }

    #[test]
    fn a_seek_while_it_rests_is_answered_and_the_audio_after_it_survives() {
        let mut rig = Rig::new(true);
        rig.shared.playing.store(false, Ordering::Relaxed);
        rig.push(0..100);
        rig.wait_rest();

        let seq = rig.shared.flush_seq.fetch_add(1, Ordering::Release) + 1;
        assert!(rig.shared.rouse());
        rig.wait("the flush", |rig| {
            rig.shared.flush_ack.load(Ordering::Acquire) == seq
        });

        rig.push(500..700);
        rig.wait_rest();
        rig.play(true);
        rig.wait("the sound", |rig| rig.sounds().len() == 200);
        assert_eq!(rig.sounds()[0], 501.0);
    }

    #[test]
    fn a_preview_and_a_hand_wake_it_through_the_pause() {
        let mut rig = Rig::new(true);
        rig.shared.playing.store(false, Ordering::Relaxed);
        rig.push(0..2_000);
        rig.wait_rest();

        rig.shared.audition_at.store(0, Ordering::Relaxed);
        rig.shared.audition_len.store(64, Ordering::Release);
        assert!(rig.shared.rouse());
        rig.wait("the preview", |rig| {
            rig.shared.audition_at.load(Ordering::Relaxed) == 64
        });
        rig.wait_rest();

        let scratch = rig.shared.scratch.get_or_init(|| Scratch::new(8_000));

        scratch.take();
        assert!(rig.shared.rouse());
        rig.wait("the wake", Rig::running);
        std::thread::sleep(SOON * 2);
        assert!(rig.running(), "held, it stays up");

        scratch.let_go();
        rig.wait_rest();
    }

    #[test]
    fn a_stream_that_cant_rest_runs_on() {
        let mut rig = Rig::new(false);
        rig.play(false);
        std::thread::sleep(SOON * 3);
        assert!(rig.running());

        rig.push(0..100);
        rig.play(true);
        rig.wait("the sound", |rig| rig.sounds().len() == 100);
    }

    #[test]
    fn a_resting_stream_closes_when_its_hold_goes() {
        let rig = Rig::new(true);
        rig.play(false);
        rig.wait_rest();
        drop(rig);
    }

    #[test]
    fn quiet_counts_from_the_last_sound() {
        let mut quiet = Quiet::default();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let after = Duration::from_secs(5);

        assert!(!quiet.due(false, at(0), after));
        assert!(!quiet.due(false, at(4_999), after));
        assert!(quiet.due(false, at(5_000), after));

        assert!(!quiet.due(true, at(6_000), after));
        assert!(!quiet.due(false, at(7_000), after));
        assert!(!quiet.due(false, at(11_000), after));
        assert!(quiet.due(false, at(12_000), after));
    }

    #[test]
    fn a_play_that_lands_as_it_lies_down_is_never_slept_through() {
        let rest = Rest::default();
        let (keep, heard) = mpsc::channel();
        let keep = Arc::new(keep);
        rest.wake_through(&keep);

        assert!(!rest.lie_down(|| true), "asked for before it rested");
        assert!(!rest.resting());

        // The play lands and sends its word between the two looks.
        let rests = rest.lie_down(|| {
            assert!(rest.rouse(|| true));
            true
        });
        assert!(rests && heard.try_recv().is_ok(), "the word wakes it");
        assert!(!rest.rouse(|| true), "one word a rest");
    }
}
