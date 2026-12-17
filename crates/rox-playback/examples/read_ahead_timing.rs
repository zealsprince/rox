//! Measures local read-ahead against plain reads, with no sound card: the engine fills a ring that
//! this program drains at the device's pace.
//!
//! `read_ahead_timing open <never|always> <file> <reps>`: time from start to the first sample.
//! `read_ahead_timing play <never|always> <secs> <file>...`: resident memory and CPU while playing.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use rox_library::locator::Locator;
use rox_playback::engine::{Cmd, Engine, StartQueue};
use rox_playback::local::ReadAhead;
use rox_playback::shared::Shared;

const RATE: u32 = 48_000;

struct Rig {
    shared: Arc<Shared>,
    consumer: rtrb::Consumer<f32>,
    tx: mpsc::Sender<Cmd>,
    decode: std::thread::JoinHandle<()>,
}

fn start(mode: ReadAhead, files: &[PathBuf]) -> Rig {
    let shared = Arc::new(Shared::new(files.len()));
    shared.flush_ack.store(u64::MAX, Ordering::Release);
    shared.playing.store(true, Ordering::Relaxed);

    let (producer, consumer) = rtrb::RingBuffer::<f32>::new(RATE as usize);
    let (tx, rx) = mpsc::channel();
    let engine = Engine::new(
        StartQueue {
            locators: files.iter().cloned().map(Locator::Local).collect(),
            read_ahead: mode,
            ..StartQueue::default()
        },
        Arc::clone(&shared),
        producer,
        RATE,
        rx,
    );
    let decode = std::thread::spawn(move || engine.run());

    Rig {
        shared,
        consumer,
        tx,
        decode,
    }
}

fn stop(rig: Rig) {
    let _ = rig.tx.send(Cmd::Quit);
    rig.decode.join().unwrap();
}

fn mode(arg: &str) -> ReadAhead {
    match arg {
        "always" => ReadAhead::Always,
        _ => ReadAhead::Never,
    }
}

fn open(mode: ReadAhead, file: PathBuf, reps: usize) {
    let mut times: Vec<Duration> = (0..reps)
        .map(|_| {
            let began = Instant::now();
            let rig = start(mode, std::slice::from_ref(&file));
            while rig.consumer.slots() == 0 {
                std::thread::sleep(Duration::from_micros(50));
            }
            let took = began.elapsed();
            stop(rig);

            took
        })
        .collect();

    times.sort();
    println!(
        "open {mode:?}: median {:?}, min {:?}, max {:?} over {reps}",
        times[reps / 2],
        times[0],
        times[reps - 1]
    );
}

fn status(field: &str) -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();

    status
        .lines()
        .find_map(|line| line.strip_prefix(field))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|kb| kb.parse().ok())
        .unwrap_or(0)
}

#[cfg(unix)]
fn cpu_secs() -> f64 {
    // SAFETY: getrusage fills the one struct passed, owned by this frame.
    let usage = unsafe {
        let mut usage: libc::rusage = std::mem::zeroed();
        libc::getrusage(libc::RUSAGE_SELF, &mut usage);
        usage
    };
    let secs = |t: libc::timeval| t.tv_sec as f64 + t.tv_usec as f64 / 1e6;

    secs(usage.ru_utime) + secs(usage.ru_stime)
}

/// Windows has no getrusage and no /proc, so `play` reports 0 for both there.
#[cfg(not(unix))]
fn cpu_secs() -> f64 {
    0.0
}

fn play(mode: ReadAhead, secs: u64, files: Vec<PathBuf>) {
    let before = status("VmRSS:");
    let mut rig = start(mode, &files);
    let (cpu_began, began) = (cpu_secs(), Instant::now());

    let tick = Duration::from_millis(10);
    let mut heard = 0u64;
    let mut next_report = 5;

    while began.elapsed() < Duration::from_secs(secs) {
        std::thread::sleep(tick);

        // The device's pace: whatever 48 kHz has used up since the start.
        let due = (began.elapsed().as_secs_f64() * RATE as f64) as u64;
        let want = ((due - heard.min(due)) * 2) as usize;
        let take = want.min(rig.consumer.slots()) & !1;
        if let Ok(chunk) = rig.consumer.read_chunk(take) {
            chunk.commit_all();
        }
        heard += (take / 2) as u64;
        rig.shared.frames_consumed.store(heard, Ordering::Relaxed);

        if began.elapsed().as_secs() >= next_report {
            println!(
                "{:>3} s: rss {} MB, peak {} MB",
                next_report,
                status("VmRSS:") / 1024,
                status("VmHWM:") / 1024
            );
            next_report += 5;
        }
    }

    let cpu = cpu_secs() - cpu_began;
    let wall = began.elapsed().as_secs_f64();
    println!(
        "play {mode:?}: rss before {} MB, after {} MB, peak {} MB; cpu {:.2} s over {:.0} s ({:.2}% of a core); heard {:.1} s",
        before / 1024,
        status("VmRSS:") / 1024,
        status("VmHWM:") / 1024,
        cpu,
        wall,
        cpu / wall * 100.0,
        heard as f64 / RATE as f64
    );

    stop(rig);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    match args.first().map(String::as_str) {
        Some("open") => open(
            mode(&args[1]),
            PathBuf::from(&args[2]),
            args[3].parse().unwrap(),
        ),
        Some("play") => play(
            mode(&args[1]),
            args[2].parse().unwrap(),
            args[3..].iter().map(PathBuf::from).collect(),
        ),
        _ => eprintln!("usage: read_ahead_timing open|play ..."),
    }
}
