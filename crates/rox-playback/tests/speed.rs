use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use rox_library::locator::Locator;
use rox_playback::engine::{Cmd, Engine, StartQueue};
use rox_playback::rtrb::{self, Consumer};
use rox_playback::shared::Shared;

const RATE: u32 = 48_000;
const TONE_HZ: f64 = 440.0;
const TONE_PEAK: f64 = 0.5;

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
        let dir = std::env::temp_dir().join(format!("rox-speed-{name}-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("fixture directory");
        Fixtures(dir)
    }

    /// A stereo 16-bit sine, `secs` long.
    fn tone(&self, name: &str, secs: f64) -> Locator {
        let frames = (secs * RATE as f64) as u32;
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

        for n in 0..frames {
            let at = std::f64::consts::TAU * TONE_HZ * n as f64 / RATE as f64;
            let sample = ((at.sin() * TONE_PEAK) * i16::MAX as f64) as i16;
            out.extend_from_slice(&sample.to_le_bytes());
            out.extend_from_slice(&sample.to_le_bytes());
        }

        let path = self.0.join(name);
        std::fs::write(&path, out).expect("fixture written");
        Locator::Local(path)
    }
}

fn wait_for(what: &str, mut cond: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        if cond() {
            return;
        }
        thread::sleep(Duration::from_millis(1));
    }

    panic!("timed out waiting for {what}");
}

/// Plays the ring out five times as fast as a device would, keeping the left channel.
fn speakers(
    shared: Arc<Shared>,
    mut ring: Consumer<f32>,
    heard: Arc<Mutex<Vec<f32>>>,
    stop: Arc<AtomicBool>,
) {
    const STEP: Duration = Duration::from_millis(2);
    let frames_per_step = RATE as usize / 100;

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
                let (head, tail) = chunk.as_slices();
                heard
                    .lock()
                    .unwrap()
                    .extend(head.iter().chain(tail).step_by(2));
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
    heard: Arc<Mutex<Vec<f32>>>,
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

impl Rig {
    /// Starts the queue with `first` already waiting, so it's in force before any audio.
    fn start(locators: Vec<Locator>, first: Vec<Cmd>) -> Rig {
        let shared = Arc::new(Shared::new(locators.len()));
        let (producer, consumer) = rtrb::RingBuffer::<f32>::new(RATE as usize);
        let (tx, rx) = mpsc::channel::<Cmd>();
        for cmd in first {
            tx.send(cmd).expect("the channel is open");
        }

        let engine = Engine::new(
            StartQueue {
                locators,
                ..StartQueue::default()
            },
            Arc::clone(&shared),
            producer,
            RATE,
            rx,
        );

        let stop = Arc::new(AtomicBool::new(false));
        let heard = Arc::new(Mutex::new(Vec::new()));
        let out = {
            let (shared, heard, stop) =
                (Arc::clone(&shared), Arc::clone(&heard), Arc::clone(&stop));
            thread::spawn(move || speakers(shared, consumer, heard, stop))
        };
        let decode = thread::spawn(move || engine.run());

        Rig {
            shared,
            tx,
            heard,
            stop,
            threads: vec![decode, out],
        }
    }

    fn send(&self, cmd: Cmd) {
        self.tx.send(cmd).expect("the engine is listening");
    }

    fn audible(&self) -> Option<(usize, f64)> {
        self.shared.position(RATE)
    }

    fn consumed_secs(&self) -> f64 {
        self.shared.frames_consumed.load(Ordering::Relaxed) as f64 / RATE as f64
    }

    fn ended(&self) -> bool {
        self.shared.ended.load(Ordering::Relaxed)
    }

    fn heard(&self) -> Vec<f32> {
        self.heard.lock().unwrap().clone()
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

/// Upward zero crossings a second, which is the pitch of a sine.
fn pitch(mono: &[f32]) -> f64 {
    let ups = mono
        .windows(2)
        .filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0)
        .count();
    ups as f64 * RATE as f64 / mono.len() as f64
}

fn roughest(mono: &[f32]) -> f32 {
    mono.windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .fold(0.0, f32::max)
}

/// The steepest a tone at `speed` climbs between two samples.
fn slope(speed: f64) -> f32 {
    (std::f64::consts::TAU * TONE_HZ * speed / RATE as f64 * TONE_PEAK) as f32
}

#[test]
fn a_queue_at_double_speed_takes_half_the_time_and_its_clock_keeps_track_time() {
    let fx = Fixtures::new("double");
    let rig = Rig::start(
        vec![fx.tone("a.wav", 3.0), fx.tone("b.wav", 3.0)],
        vec![Cmd::SetSpeed(2.0)],
    );

    // Two seconds of track for each second played.
    let mut flip = None;
    wait_for("the queue to end", || {
        let played = rig.consumed_secs();
        match rig.audible() {
            Some((0, secs)) if played > 0.2 => {
                assert!(
                    (secs - played * 2.0).abs() < 0.1,
                    "{secs}s at {played}s played"
                );
            }
            Some((1, _)) => {
                flip.get_or_insert(played);
            }
            _ => {}
        }
        rig.ended()
    });

    // The second track takes over as the first one's three seconds run out, at a second and a
    // half, give or take the chunk a boundary is early by.
    let flip = flip.expect("the second track played");
    assert!((flip - 1.5).abs() < 0.2, "flipped {flip}s in");

    let total = rig.consumed_secs();
    assert!(
        (total - 3.0).abs() < 0.05,
        "{total}s for six seconds of queue"
    );

    let heard = rig.heard();
    let got = pitch(&heard[4_800..heard.len() - 4_800]);
    assert!((got - TONE_HZ * 2.0).abs() < 3.0, "{got} Hz");
    assert!(
        roughest(&heard[..heard.len() - 64]) < slope(2.0) * 1.4,
        "gapless still"
    );
}

#[test]
fn keeping_pitch_a_queue_at_double_speed_takes_half_the_time_at_the_same_note() {
    let fx = Fixtures::new("keep");
    let rig = Rig::start(
        vec![fx.tone("a.wav", 3.0), fx.tone("b.wav", 3.0)],
        vec![Cmd::SetKeepPitch(true), Cmd::SetSpeed(2.0)],
    );

    let mut flip = None;
    wait_for("the queue to end", || {
        let played = rig.consumed_secs();
        match rig.audible() {
            Some((0, secs)) if played > 0.2 => {
                assert!(
                    (secs - played * 2.0).abs() < 0.1,
                    "{secs}s at {played}s played"
                );
            }
            Some((1, _)) => {
                flip.get_or_insert(played);
            }
            _ => {}
        }
        rig.ended()
    });

    let flip = flip.expect("the second track played");
    assert!((flip - 1.5).abs() < 0.2, "flipped {flip}s in");

    let total = rig.consumed_secs();
    assert!(
        (total - 3.0).abs() < 0.05,
        "{total}s for six seconds of queue"
    );

    // Half as long, and still the note that was recorded.
    let heard = rig.heard();
    let got = pitch(&heard[4_800..heard.len() - 4_800]);
    assert!((got - TONE_HZ).abs() < 3.0, "{got} Hz");
    assert!(
        roughest(&heard[..heard.len() - 2_400]) < slope(1.0) * 1.4,
        "gapless still"
    );
}

#[test]
fn keep_pitch_turned_on_and_off_mid_track_leaves_the_clock_and_the_sound_unbroken() {
    let fx = Fixtures::new("keep-toggle");
    let rig = Rig::start(vec![fx.tone("a.wav", 9.0)], vec![Cmd::SetSpeed(1.5)]);

    let reached = |secs: f64| rig.audible().is_some_and(|(_, at)| at > secs);
    wait_for("the first stretch of track", || reached(2.0));
    rig.send(Cmd::SetKeepPitch(true));
    wait_for("the next", || reached(5.0));
    rig.send(Cmd::SetKeepPitch(false));

    let mut last = rig.audible().map_or(0.0, |(_, secs)| secs);
    wait_for("the track to end", || {
        if let Some((_, secs)) = rig.audible() {
            assert!(secs >= last - 0.001, "back from {last} to {secs}");
            assert!(secs - last < 0.25, "a leap from {last} to {secs}");
            last = secs;
        }
        rig.ended()
    });
    assert!(
        (last - 9.0).abs() < 0.1,
        "the clock ends at the track's end: {last}"
    );

    // Nine seconds at one and a half times, whichever way the pitch went.
    let total = rig.consumed_secs();
    assert!((total - 6.0).abs() < 0.1, "{total}s played");

    // Both notes were heard: the raised one through the filter, the recorded one in between.
    let heard = rig.heard();
    let raised = pitch(&heard[9_600..48_000]);
    assert!((raised - TONE_HZ * 1.5).abs() < 5.0, "{raised} Hz at first");
    let kept = pitch(&heard[120_000..144_000]);
    assert!((kept - TONE_HZ).abs() < 5.0, "{kept} Hz in the middle");

    assert!(
        roughest(&heard[..heard.len() - 64]) < slope(1.5) * 1.4,
        "no step at either change"
    );
}

#[test]
fn a_change_of_speed_mid_track_keeps_the_clock_and_the_sound_unbroken() {
    let fx = Fixtures::new("change");
    let rig = Rig::start(vec![fx.tone("a.wav", 8.0)], Vec::new());

    wait_for("a second to play", || {
        rig.audible().is_some_and(|(_, secs)| secs > 1.0)
    });
    rig.send(Cmd::SetSpeed(1.5));

    // The clock never steps back or leaps, through the change and after it.
    let mut last = rig.audible().map_or(0.0, |(_, secs)| secs);
    let mut slowest_rise = f64::MAX;
    let mut mark = (rig.consumed_secs(), last);
    wait_for("the track to end", || {
        if let Some((_, secs)) = rig.audible() {
            assert!(secs >= last - 0.001, "back from {last} to {secs}");
            assert!(secs - last < 0.25, "a leap from {last} to {secs}");
            last = secs;

            // Once the change has reached the speakers, a played second is a second and a half.
            let played = rig.consumed_secs();
            if secs > 4.0 && played - mark.0 > 0.5 {
                slowest_rise = slowest_rise.min((secs - mark.1) / (played - mark.0));
                mark = (played, secs);
            } else if secs <= 4.0 {
                mark = (played, secs);
            }
        }
        rig.ended()
    });

    assert!(
        (last - 8.0).abs() < 0.1,
        "the clock ends at the track's end: {last}"
    );
    assert!(
        (slowest_rise - 1.5).abs() < 0.1,
        "{slowest_rise} track seconds a second"
    );

    let heard = rig.heard();
    assert!(
        roughest(&heard[..heard.len() - 64]) < slope(1.5) * 1.4,
        "no seam"
    );

    let tail = &heard[heard.len() - 48_000..heard.len() - 4_800];
    let got = pitch(tail);
    assert!((got - TONE_HZ * 1.5).abs() < 4.0, "{got} Hz at the end");
}

#[test]
fn a_seek_at_half_speed_lands_where_it_was_asked() {
    let fx = Fixtures::new("seek");
    let rig = Rig::start(vec![fx.tone("a.wav", 8.0)], vec![Cmd::SetSpeed(0.5)]);

    wait_for("it to start", || {
        rig.audible().is_some_and(|(_, secs)| secs > 0.1)
    });
    rig.send(Cmd::Seek(6.0));

    wait_for("the seek to land", || {
        rig.audible().is_some_and(|(_, secs)| secs >= 6.0)
    });
    let (_, landed) = rig.audible().unwrap();
    assert!(landed < 6.3, "landed at {landed}");

    // Half a track second for each second played from there.
    let (from, at) = (rig.consumed_secs(), landed);
    wait_for("a while more", || rig.consumed_secs() - from > 1.0);
    let (_, now) = rig.audible().unwrap();
    let rise = (now - at) / (rig.consumed_secs() - from);
    assert!((rise - 0.5).abs() < 0.08, "{rise} track seconds a second");
}
