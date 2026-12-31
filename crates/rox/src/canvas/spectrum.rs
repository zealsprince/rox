//! Magnitudes only, never samples or phase: a renderer could record what the user plays.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, Thread};
use std::time::{Duration, Instant};

use gpui::{App, Entity};
use rox_frames::spectrum::{self as mapping, Spectrum};
use rox_plugins::process;
use rox_services::player::{self, Player};
use rox_viz::AudioFeed;
use rox_viz::signal::{HUB_FFT, SILENT_AFTER};
use rox_viz::spectrum::Rows;

#[cfg(unix)]
type Owned = std::os::fd::OwnedFd;
#[cfg(windows)]
type Owned = std::os::windows::io::OwnedHandle;

struct Shared {
    handle: Owned,
    leases: AtomicUsize,
    writer: Mutex<Writer>,
}

struct Writer {
    map: Spectrum,
    rows: Rows,
    written: u64,
    fresh_at: Option<Instant>,
    playing: bool,
}

static SHARED: OnceLock<Result<Shared, String>> = OnceLock::new();

/// The mapping's layout promises at most this many writes a second.
const STEP: Duration = Duration::from_millis(16);

static PLAYING: AtomicBool = AtomicBool::new(false);
/// One for every player followed.
static WRITERS: Mutex<Vec<Thread>> = Mutex::new(Vec::new());

pub(crate) struct Lease {
    shared: &'static Shared,
}

pub(crate) fn lease() -> Option<Lease> {
    let shared = SHARED.get_or_init(|| {
        Shared::create().inspect_err(|e| log::warn!("renderers: no spectrum mapping: {e}"))
    });

    let lease = shared.as_ref().ok().map(Shared::lease);
    writers().iter().for_each(Thread::unpark);

    lease
}

fn writers() -> std::sync::MutexGuard<'static, Vec<Thread>> {
    WRITERS.lock().unwrap_or_else(|e| e.into_inner())
}

impl Lease {
    #[cfg(unix)]
    pub(crate) fn lent(&self) -> process::Lent<'static> {
        use std::os::fd::AsFd;

        self.shared.handle.as_fd()
    }

    #[cfg(windows)]
    pub(crate) fn lent(&self) -> process::Lent<'static> {
        use std::os::windows::io::AsHandle;

        process::Lent {
            handle: self.shared.handle.as_handle(),
            access: mapping::CHILD_ACCESS,
        }
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        self.shared.release();
    }
}

/// Writes on a thread of its own: on the UI thread a window busy drawing halves the writes, and
/// a renderer's picture falls behind the music.
pub(crate) fn follow(player: &Entity<Player>, cx: &mut App) {
    PLAYING.store(player.read(cx).is_playing(), Ordering::Relaxed);
    player::observe_clock_app(player, cx, |player, cx| {
        PLAYING.store(player.read(cx).is_playing(), Ordering::Relaxed);
    });

    let feed = player.read(cx).feed();
    let spawned = thread::Builder::new()
        .name("spectrum".into())
        .spawn(move || write(&feed));
    if let Err(e) = spawned {
        log::warn!("renderers: no spectrum thread, so the mapping stays silent: {e}");
    }
}

fn write(feed: &Arc<AudioFeed>) {
    // Ahead of the first look: a lease taken from here on unparks this thread, and one taken
    // earlier is there to be seen.
    writers().push(thread::current());

    loop {
        let leased = match SHARED.get() {
            Some(Ok(shared)) if shared.leases.load(Ordering::Acquire) > 0 => Some(shared),
            _ => None,
        };

        match leased {
            Some(shared) => {
                shared.step(feed, PLAYING.load(Ordering::Relaxed), Instant::now());
                thread::sleep(STEP);
            }
            // `lease` unparks this.
            None => thread::park(),
        }
    }
}

impl Shared {
    fn create() -> Result<Shared, String> {
        let mut map = Spectrum::create().map_err(|e| e.to_string())?;
        let handle = map
            .child_handle()
            .try_clone_to_owned()
            .map_err(|e| e.to_string())?;
        if !map.read_only() {
            log::warn!("renderers: this kernel can't seal the spectrum read-only");
        }

        map.write(None);

        Ok(Shared {
            handle,
            leases: AtomicUsize::new(0),
            writer: Mutex::new(Writer {
                map,
                rows: Rows::default(),
                written: 0,
                fresh_at: None,
                playing: false,
            }),
        })
    }

    fn lease(&'static self) -> Lease {
        self.leases.fetch_add(1, Ordering::AcqRel);
        Lease { shared: self }
    }

    fn release(&self) {
        if self.leases.fetch_sub(1, Ordering::AcqRel) == 1 {
            self.lock().quiet();
        }
    }

    fn step(&self, feed: &AudioFeed, playing: bool, now: Instant) {
        self.lock().step(feed, playing, now);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Writer> {
        self.writer.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Writer {
    fn step(&mut self, feed: &AudioFeed, playing: bool, now: Instant) {
        let written = feed.written();
        let fresh = written != self.written;
        self.written = written;
        if fresh {
            self.fresh_at = Some(now);
        }

        let heard = self
            .fresh_at
            .is_some_and(|at| now.duration_since(at) <= Duration::from_secs_f32(SILENT_AFTER));
        if !playing || !heard {
            self.quiet();
            return;
        }
        if !fresh {
            return;
        }

        let Some(mags) = feed.magnitudes(HUB_FFT) else {
            return;
        };
        let sample_rate = feed.sample_rate();
        self.rows.fill(&mags, sample_rate);
        self.map.write(Some(mapping::Rows {
            log: self.rows.log(),
            linear: self.rows.linear(),
            sample_rate,
        }));
        self.playing = true;
    }

    fn quiet(&mut self) {
        if self.playing {
            self.map.write(None);
            self.playing = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;

    use rox_frames::spectrum::{Snapshot, SpectrumRead, SpectrumReader};

    use super::*;

    fn shared() -> &'static Shared {
        Box::leak(Box::new(Shared::create().unwrap()))
    }

    fn tone(feed: &AudioFeed, hz: f32, frames: usize) {
        let samples: Vec<f32> = (0..frames)
            .flat_map(|i| {
                let s = 0.03 * (TAU * hz * i as f32 / 48_000.0).sin();
                [s, s]
            })
            .collect();
        feed.push(&samples);
    }

    fn read(shared: &Shared) -> Snapshot {
        let reader =
            SpectrumReader::open(shared.writer.lock().unwrap().map.child_handle()).unwrap();
        let mut got = Snapshot::default();
        assert!(matches!(reader.read(&mut got), SpectrumRead::Whole(_)));
        got
    }

    #[test]
    fn the_layout_rox_frames_writes_is_the_one_the_rows_fill_and_hello_names() {
        use rox_services::renderers;
        use rox_viz::spectrum as rows;

        assert_eq!(rows::LOG_BINS, mapping::LOG_BINS);
        assert_eq!(rows::LINEAR_BINS, mapping::LINEAR_BINS);
        assert_eq!(rows::LOG_LOW_HZ, mapping::LOG_LOW_HZ);
        assert_eq!(rows::LOG_HIGH_HZ, mapping::LOG_HIGH_HZ);
        assert_eq!(rows::LINEAR_BIN_HZ, mapping::LINEAR_BIN_HZ);
        assert_eq!(rox_viz::signal::FLOOR_DB, mapping::FLOOR_DB);
        assert_eq!(rox_viz::signal::MAX_DB, mapping::MAX_DB);

        assert_eq!(renderers::SPECTRUM_BYTES as usize, mapping::BYTES);
        assert_eq!(renderers::SPECTRUM_LOG_BINS as usize, mapping::LOG_BINS);
        assert_eq!(
            renderers::SPECTRUM_LINEAR_BINS as usize,
            mapping::LINEAR_BINS
        );
        assert_eq!(renderers::SPECTRUM_RATE, mapping::RATE);
    }

    #[test]
    fn it_writes_while_a_lease_is_out_and_music_plays_and_rests_otherwise() {
        let shared = shared();
        let feed = AudioFeed::new();
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);

        assert_eq!(read(shared).seq, 2, "written once at birth, as silence");

        let lease = shared.lease();
        tone(&feed, 1000.0, 2048);
        shared.step(&feed, true, at(0));
        let first = read(shared);
        assert!(first.playing);
        assert_eq!(first.seq, 4);
        assert_eq!(first.sample_rate, 48_000);
        let loudest = (0..first.log.len())
            .max_by(|&a, &b| first.log[a].total_cmp(&first.log[b]))
            .unwrap();
        assert_eq!(loudest, 72, "1 kHz is log bin 72");

        shared.step(&feed, true, at(16));
        assert_eq!(read(shared).seq, 4);

        tone(&feed, 1000.0, 768);
        shared.step(&feed, true, at(32));
        assert_eq!(read(shared).seq, 6);

        shared.step(&feed, true, at(250));
        let quiet = read(shared);
        assert_eq!(quiet.seq, 8);
        assert!(!quiet.playing);
        assert!(quiet.log.iter().all(|&v| v == 0.0));
        shared.step(&feed, true, at(266));
        shared.step(&feed, false, at(282));
        assert_eq!(read(shared).seq, 8, "an idle spectrum isn't written");

        tone(&feed, 1000.0, 768);
        shared.step(&feed, true, at(298));
        assert_eq!(read(shared).seq, 10);

        tone(&feed, 1000.0, 768);
        shared.step(&feed, false, at(314));
        let paused = read(shared);
        assert_eq!((paused.seq, paused.playing), (12, false));

        drop(lease);
        assert_eq!(shared.leases.load(Ordering::Acquire), 0);
    }

    #[test]
    fn a_silent_passage_in_a_playing_track_is_written_as_playing() {
        let shared = shared();
        let feed = AudioFeed::new();
        let now = Instant::now();
        let _lease = shared.lease();

        feed.push(&vec![0.0; 4096]);
        shared.step(&feed, true, now);
        let first = read(shared);
        assert!(first.playing);
        assert!(first.log.iter().chain(&first.linear).all(|&v| v == 0.0));

        feed.push(&vec![0.0; 1536]);
        shared.step(&feed, true, now + Duration::from_millis(16));
        let next = read(shared);
        assert_eq!((next.seq, next.playing), (first.seq + 2, true));
    }

    #[test]
    fn the_last_lease_back_stops_it_and_leaves_zeros() {
        let shared = shared();
        let feed = AudioFeed::new();
        let now = Instant::now();

        let (one, two) = (shared.lease(), shared.lease());
        assert_eq!(shared.leases.load(Ordering::Acquire), 2);
        tone(&feed, 440.0, 2048);
        shared.step(&feed, true, now);
        assert!(read(shared).playing);

        drop(one);
        assert!(read(shared).playing, "a second session still reads it");

        drop(two);
        assert_eq!(shared.leases.load(Ordering::Acquire), 0);
        let left = read(shared);
        assert!(!left.playing && left.log.iter().all(|&v| v == 0.0));
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn every_lease_lends_the_one_read_only_mapping() {
        use std::os::fd::AsRawFd;

        let shared = shared();
        let (one, two) = (shared.lease(), shared.lease());
        assert_eq!(one.lent().as_raw_fd(), two.lent().as_raw_fd());

        // SAFETY: an mmap of an fd the mapping holds open, unmapped at once on success.
        let writable = unsafe {
            let map = libc::mmap(
                std::ptr::null_mut(),
                mapping::BYTES,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                one.lent().as_raw_fd(),
                0,
            );
            let mapped = map != libc::MAP_FAILED;
            if mapped {
                libc::munmap(map, mapping::BYTES);
            }
            mapped
        };
        assert!(!writable, "the lent handle can't map it writable");
        assert!(SpectrumReader::open(one.lent()).is_ok());
    }
}
