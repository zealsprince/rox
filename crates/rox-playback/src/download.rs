//! The bytes live until the last [`Buffered`] handle goes, so the engine only ever publishes weak ones.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::plugin::ReadAt;

pub const CAP: u64 = 64 * 1024 * 1024;

const CHUNK: usize = 256 * 1024;

/// A seek waits for the read in flight, so a local file on a slow mount reads in smaller pieces.
/// At 128 KiB/s a seek took a median 0.79 s to reach audio with these, against 2.62 s with
/// [`CHUNK`]. A stream keeps the large piece: each of its reads is a request.
const LOCAL_CHUNK: usize = 64 * 1024;

const READ_WAIT: Duration = Duration::from_secs(10);

const TRAIL_POLL: Duration = Duration::from_millis(200);

const HOLD_POLL: Duration = Duration::from_millis(25);

/// How long a read waits before it says so. Shorter, and a seek on a healthy disk would flash it.
pub const WAIT_SHOWN: Duration = Duration::from_millis(200);

pub trait Buffered: Send + Sync {
    fn length(&self) -> u64;

    fn ranges(&self) -> Vec<(u64, u64)>;

    fn bytes(&self) -> Option<Arc<[u8]>>;

    fn hint(&self) -> &str;

    fn trail(&self, offset: u64, len: usize, stop: &AtomicBool) -> Option<Vec<u8>>;

    /// True when a read of these bytes won't wait: they're in, or the download has failed and
    /// the read would fail at once.
    fn ready(&self, from: u64, to: u64) -> bool;

    /// Moves the download to `at` if that byte isn't in or on its way.
    fn prefer(&self, at: u64);

    fn complete(&self) -> bool;
}

/// How long a read waits for bytes that haven't come in.
pub enum Wait {
    /// A stream: past this, the read fails and the caller's recovery takes over.
    Bounded(Duration),
    /// A local file: a slow disk is still the file, so the read waits for as long as it takes.
    Held(Hold),
}

impl Wait {
    fn chunk(&self) -> usize {
        match self {
            Wait::Bounded(_) => CHUNK,
            Wait::Held(_) => LOCAL_CHUNK,
        }
    }
}

pub struct Hold {
    /// Polled while waiting; true calls the read off with an error.
    pub abort: Arc<dyn Fn() -> bool + Send + Sync>,
    /// True once a read has waited [`WAIT_SHOWN`], false when it ends.
    pub on_wait: Arc<dyn Fn(bool) + Send + Sync>,
}

pub struct Download {
    inner: Arc<Inner>,
    wait: Wait,
}

struct Inner {
    length: u64,
    hint: String,
    chunk: usize,
    state: Mutex<State>,
    changed: Condvar,
}

struct State {
    data: Vec<u8>,
    whole: Option<Arc<[u8]>>,
    filled: Vec<(u64, u64)>,
    want: Option<u64>,
    flight: Option<(u64, u64)>,
    failed: Option<String>,
    stopped: bool,
}

impl State {
    fn covering(&self, at: u64) -> Option<(u64, u64)> {
        self.filled
            .iter()
            .copied()
            .find(|(start, end)| *start <= at && at < *end)
    }

    fn insert(&mut self, start: u64, end: u64) {
        self.filled.push((start, end));
        self.filled.sort_unstable();

        let mut merged: Vec<(u64, u64)> = Vec::with_capacity(self.filled.len());
        for (start, end) in self.filled.drain(..) {
            match merged.last_mut() {
                Some(last) if start <= last.1 => last.1 = last.1.max(end),
                _ => merged.push((start, end)),
            }
        }

        self.filled = merged;
    }

    fn gap(&self, from: u64, length: u64) -> Option<(u64, u64)> {
        let after = |from: u64| {
            let mut at = from;
            for (start, end) in &self.filled {
                if *end <= at {
                    continue;
                }
                if *start > at {
                    return Some((at, *start));
                }
                at = *end;
            }

            (at < length).then_some((at, length))
        };

        after(from).or_else(|| after(0))
    }

    fn slice(&self, from: u64, to: u64) -> Vec<u8> {
        let (from, to) = (from as usize, to as usize);

        match &self.whole {
            Some(whole) => whole[from..to].to_vec(),
            None => self.data[from..to].to_vec(),
        }
    }
}

impl Download {
    pub fn start(
        reader: Box<dyn ReadAt>,
        length: u64,
        hint: &str,
    ) -> Result<(Download, Arc<dyn Buffered>), String> {
        Download::start_with(reader, length, hint, Wait::Bounded(READ_WAIT))
    }

    pub fn start_with(
        reader: Box<dyn ReadAt>,
        length: u64,
        hint: &str,
        wait: Wait,
    ) -> Result<(Download, Arc<dyn Buffered>), String> {
        let inner = Arc::new(Inner {
            length,
            hint: hint.to_string(),
            chunk: wait.chunk(),
            state: Mutex::new(State {
                data: vec![0; length as usize],
                whole: None,
                filled: Vec::new(),
                want: None,
                flight: None,
                failed: None,
                stopped: false,
            }),
            changed: Condvar::new(),
        });

        let running = Arc::clone(&inner);
        std::thread::Builder::new()
            .name("download".into())
            .spawn(move || running.run(reader))
            .map_err(|e| format!("could not start the download: {e}"))?;

        let buffered: Arc<dyn Buffered> = inner.clone();

        Ok((Download { inner, wait }, buffered))
    }
}

impl Drop for Download {
    fn drop(&mut self) {
        if let Ok(mut state) = self.inner.state.lock() {
            state.stopped = true;
        }
        self.inner.changed.notify_all();
    }
}

impl Inner {
    fn run(&self, reader: Box<dyn ReadAt>) {
        let began = Instant::now();
        let mut cursor = 0;

        loop {
            let (at, len) = {
                let Ok(mut state) = self.state.lock() else {
                    return;
                };
                if state.stopped {
                    return;
                }
                if let Some(want) = state.want.take() {
                    cursor = want;
                }

                let Some((start, end)) = state.gap(cursor, self.length) else {
                    let data = std::mem::take(&mut state.data);
                    state.whole = Some(Arc::from(data));
                    drop(state);
                    self.changed.notify_all();

                    log::info!(
                        "download: {} bytes in {:.2} s",
                        self.length,
                        began.elapsed().as_secs_f64()
                    );

                    return;
                };

                let len = (end - start).min(self.chunk as u64);
                state.flight = Some((start, start + len));

                (start, len as usize)
            };

            let answer = reader.read_at(at, len);

            let Ok(mut state) = self.state.lock() else {
                return;
            };
            state.flight = None;

            let bytes = match answer {
                Ok(bytes) if bytes.is_empty() => {
                    state.failed = Some(format!(
                        "the stream ended at byte {at}, short of {}",
                        self.length
                    ));
                    drop(state);
                    self.changed.notify_all();

                    return;
                }

                Ok(bytes) => bytes,

                Err(e) => {
                    state.failed = Some(e);
                    drop(state);
                    self.changed.notify_all();

                    return;
                }
            };

            let n = bytes.len().min(len);
            let end = at + n as u64;
            state.data[at as usize..end as usize].copy_from_slice(&bytes[..n]);
            state.insert(at, end);
            cursor = end;
            drop(state);

            self.changed.notify_all();
        }
    }
}

impl ReadAt for Download {
    fn read_at(&self, offset: u64, len: usize) -> Result<Vec<u8>, String> {
        let inner = &self.inner;
        if offset >= inner.length || len == 0 {
            return Ok(Vec::new());
        }

        let began = Instant::now();
        let mut shown = false;
        let mut state = inner.state.lock().map_err(|_| "the download is poisoned")?;

        let answer = loop {
            if let Some((_, end)) = state.covering(offset) {
                break Ok(state.slice(offset, end.min(offset + len as u64)));
            }

            if let Some(failed) = &state.failed {
                break Err(failed.clone());
            }

            let coming = state
                .flight
                .is_some_and(|(start, end)| start <= offset && offset < end);
            if !coming {
                state.want = Some(offset);
            }

            let nap = match &self.wait {
                Wait::Bounded(limit) => {
                    let left = limit.saturating_sub(began.elapsed());
                    if left.is_zero() {
                        break Err(format!("no bytes at {offset} within {}s", limit.as_secs()));
                    }

                    left
                }

                Wait::Held(hold) => {
                    if (hold.abort)() {
                        break Err(format!("the read at {offset} was called off"));
                    }

                    if !shown && began.elapsed() >= WAIT_SHOWN {
                        shown = true;
                        (hold.on_wait)(true);
                    }

                    HOLD_POLL
                }
            };

            state = inner
                .changed
                .wait_timeout(state, nap)
                .map_err(|_| "the download is poisoned")?
                .0;
        };
        drop(state);

        if let (true, Wait::Held(hold)) = (shown, &self.wait) {
            (hold.on_wait)(false);
        }

        answer
    }
}

impl Buffered for Inner {
    fn length(&self) -> u64 {
        self.length
    }

    fn ranges(&self) -> Vec<(u64, u64)> {
        self.state
            .lock()
            .map(|state| state.filled.clone())
            .unwrap_or_default()
    }

    fn bytes(&self) -> Option<Arc<[u8]>> {
        self.state.lock().ok()?.whole.clone()
    }

    fn hint(&self) -> &str {
        &self.hint
    }

    fn ready(&self, from: u64, to: u64) -> bool {
        let to = to.min(self.length);
        if from >= to {
            return true;
        }

        let Ok(state) = self.state.lock() else {
            return true;
        };

        state.whole.is_some()
            || state.failed.is_some()
            || state.covering(from).is_some_and(|(_, end)| end >= to)
    }

    fn prefer(&self, at: u64) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };

        let coming = state
            .flight
            .is_some_and(|(start, end)| start <= at && at < end);
        if at < self.length && state.covering(at).is_none() && !coming {
            state.want = Some(at);
        }
    }

    fn complete(&self) -> bool {
        self.state.lock().is_ok_and(|state| state.whole.is_some())
    }

    fn trail(&self, offset: u64, len: usize, stop: &AtomicBool) -> Option<Vec<u8>> {
        if offset >= self.length || len == 0 {
            return Some(Vec::new());
        }

        let mut state = self.state.lock().ok()?;
        loop {
            if let Some((_, end)) = state.covering(offset) {
                return Some(state.slice(offset, end.min(offset + len as u64)));
            }

            if state.failed.is_some() || state.stopped || stop.load(Ordering::Relaxed) {
                return None;
            }

            state = self.changed.wait_timeout(state, TRAIL_POLL).ok()?.0;
        }
    }
}

pub(crate) struct Trailing {
    buffered: Arc<dyn Buffered>,
    pos: u64,
    stop: Arc<AtomicBool>,
}

impl Trailing {
    pub(crate) fn new(buffered: Arc<dyn Buffered>, stop: Arc<AtomicBool>) -> Trailing {
        Trailing {
            buffered,
            pos: 0,
            stop,
        }
    }
}

impl std::io::Read for Trailing {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        let bytes = self
            .buffered
            .trail(self.pos, out.len(), &self.stop)
            .ok_or_else(|| std::io::Error::other("the download went away"))?;

        out[..bytes.len()].copy_from_slice(&bytes);
        self.pos += bytes.len() as u64;
        Ok(bytes.len())
    }
}

impl std::io::Seek for Trailing {
    fn seek(&mut self, from: std::io::SeekFrom) -> std::io::Result<u64> {
        let length = self.buffered.length();
        let to = match from {
            std::io::SeekFrom::Start(at) => Some(at),
            std::io::SeekFrom::End(by) => length.checked_add_signed(by),
            std::io::SeekFrom::Current(by) => self.pos.checked_add_signed(by),
        };

        self.pos = to.ok_or_else(|| std::io::Error::other("a seek before the start"))?;
        Ok(self.pos)
    }
}

impl symphonia::core::io::MediaSource for Trailing {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        None
    }
}

pub fn whole(length: Option<u64>, seekable: bool) -> Option<u64> {
    length.filter(|len| seekable && (1..=CAP).contains(len))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn pattern(len: usize) -> Vec<u8> {
        (0..len).map(|i| (i % 251) as u8).collect()
    }

    struct Memory {
        bytes: Vec<u8>,
        reads: Arc<AtomicUsize>,
        fail_after: usize,
        delay: Duration,
    }

    impl ReadAt for Memory {
        fn read_at(&self, offset: u64, len: usize) -> Result<Vec<u8>, String> {
            if self.reads.fetch_add(1, Ordering::Relaxed) >= self.fail_after {
                return Err("the plugin exited".into());
            }
            std::thread::sleep(self.delay);

            let start = (offset as usize).min(self.bytes.len());
            let end = (start + len).min(self.bytes.len());

            Ok(self.bytes[start..end].to_vec())
        }
    }

    fn download(len: usize, fail_after: usize) -> (Download, Arc<dyn Buffered>, Arc<AtomicUsize>) {
        download_paced(len, fail_after, Duration::ZERO)
    }

    fn download_paced(
        len: usize,
        fail_after: usize,
        delay: Duration,
    ) -> (Download, Arc<dyn Buffered>, Arc<AtomicUsize>) {
        let reads = Arc::new(AtomicUsize::new(0));
        let memory = Memory {
            bytes: pattern(len),
            reads: Arc::clone(&reads),
            fail_after,
            delay,
        };
        let (download, buffered) = Download::start(Box::new(memory), len as u64, "m4a").unwrap();

        (download, buffered, reads)
    }

    fn wait_complete(buffered: &Arc<dyn Buffered>) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while buffered.bytes().is_none() {
            assert!(Instant::now() < deadline, "the download never finished");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn ranges_merge_as_they_meet() {
        let mut state = State {
            data: Vec::new(),
            whole: None,
            filled: Vec::new(),
            want: None,
            flight: None,
            failed: None,
            stopped: false,
        };
        state.insert(0, 10);
        state.insert(20, 30);
        assert_eq!(state.filled, vec![(0, 10), (20, 30)]);

        state.insert(10, 20);
        assert_eq!(state.filled, vec![(0, 30)]);

        assert_eq!(state.gap(0, 50), Some((30, 50)));
        state.filled = vec![(0, 10), (50, 100)];
        assert_eq!(
            state.gap(60, 100),
            Some((10, 50)),
            "past a jump, the skipped part"
        );
    }

    #[test]
    fn the_whole_stream_comes_down_and_hands_over_every_byte() {
        let len = CHUNK * 3 + 17;
        let (download, buffered, _) = download(len, usize::MAX);

        assert_eq!(download.read_at(0, 100).unwrap(), pattern(100));
        wait_complete(&buffered);

        assert_eq!(&buffered.bytes().unwrap()[..], &pattern(len)[..]);
        assert_eq!(buffered.ranges(), vec![(0, len as u64)]);
        assert_eq!(buffered.hint(), "m4a");
        assert_eq!(
            download.read_at(len as u64 - 5, 100).unwrap(),
            pattern(len)[len - 5..]
        );
        assert!(download.read_at(len as u64, 10).unwrap().is_empty());
    }

    #[test]
    fn a_read_past_the_download_moves_it_and_the_gap_fills_after() {
        let len = CHUNK * 20;
        let (download, buffered, _) = download(len, usize::MAX);

        let far = (CHUNK * 15 + 3) as u64;
        assert_eq!(
            download.read_at(far, 10).unwrap(),
            pattern(len)[far as usize..][..10]
        );

        wait_complete(&buffered);
        assert_eq!(&buffered.bytes().unwrap()[..], &pattern(len)[..]);
    }

    #[test]
    fn a_trailing_reader_waits_for_bytes_without_moving_the_download() {
        let len = CHUNK * 8;
        let (_download, buffered, _) = download_paced(len, usize::MAX, Duration::from_millis(5));
        let stop = AtomicBool::new(false);

        let far = (CHUNK * 6 + 7) as u64;
        assert_eq!(
            buffered.trail(far, 10, &stop).unwrap(),
            pattern(len)[far as usize..][..10]
        );

        let ranges = buffered.ranges();
        assert_eq!(ranges.first().map(|r| r.0), Some(0));
        assert!(ranges.len() == 1, "no gap was jumped: {ranges:?}");

        assert_eq!(buffered.trail(len as u64, 10, &stop), Some(Vec::new()));
    }

    #[test]
    fn a_trailing_reader_lets_go_when_stopped_or_dropped() {
        let len = CHUNK * 4;
        let (download, buffered, _) = download_paced(len, usize::MAX, Duration::from_millis(50));

        let stop = AtomicBool::new(true);
        assert_eq!(buffered.trail((len - 1) as u64, 1, &stop), None);

        drop(download);
        let stop = AtomicBool::new(false);
        assert_eq!(buffered.trail((len - 1) as u64, 1, &stop), None);
    }

    #[test]
    fn bytes_already_here_outlive_a_failed_stream() {
        let len = CHUNK * 4;
        let (download, buffered, _) = download(len, 2);

        let deadline = Instant::now() + Duration::from_secs(5);
        while buffered.ranges() != vec![(0, (CHUNK * 2) as u64)] {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }

        assert_eq!(download.read_at(10, 10).unwrap(), pattern(len)[10..20]);
        let err = download.read_at((CHUNK * 3) as u64, 10).unwrap_err();
        assert_eq!(
            err, "the plugin exited",
            "the failure reaches the caller's recovery"
        );
        assert!(buffered.bytes().is_none());
    }

    #[test]
    fn dropping_the_download_stops_it() {
        let len = CHUNK * 200;
        let (download, buffered, reads) = download_paced(len, usize::MAX, Duration::from_millis(2));
        download.read_at(0, 1).unwrap();

        drop(download);
        std::thread::sleep(Duration::from_millis(50));
        let after = reads.load(Ordering::Relaxed);
        std::thread::sleep(Duration::from_millis(50));

        assert_eq!(
            reads.load(Ordering::Relaxed),
            after,
            "no reads after the drop"
        );
        assert!(buffered.bytes().is_none());
    }

    /// Serves bytes below `open_until` and holds every read past it until released.
    struct Gated {
        bytes: Vec<u8>,
        open_until: u64,
        released: Arc<AtomicBool>,
    }

    impl ReadAt for Gated {
        fn read_at(&self, offset: u64, len: usize) -> Result<Vec<u8>, String> {
            while offset >= self.open_until && !self.released.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(2));
            }

            let cap = match self.released.load(Ordering::Relaxed) {
                true => self.bytes.len(),
                false => self.open_until as usize,
            };
            let start = (offset as usize).min(cap);
            let end = (start + len).min(cap);

            Ok(self.bytes[start..end].to_vec())
        }
    }

    fn gated(len: usize, open_until: u64) -> (Gated, Arc<AtomicBool>) {
        let released = Arc::new(AtomicBool::new(false));
        let gated = Gated {
            bytes: pattern(len),
            open_until,
            released: Arc::clone(&released),
        };

        (gated, released)
    }

    fn hold(abort: Arc<AtomicBool>, seen: Arc<std::sync::Mutex<Vec<bool>>>) -> Wait {
        Wait::Held(Hold {
            abort: Arc::new(move || abort.load(Ordering::Relaxed)),
            on_wait: Arc::new(move |waiting| seen.lock().unwrap().push(waiting)),
        })
    }

    #[test]
    fn a_local_file_reads_in_smaller_pieces_than_a_stream() {
        let len = CHUNK * 2;
        let reads_for = |wait: Wait| {
            let reads = Arc::new(AtomicUsize::new(0));
            let memory = Memory {
                bytes: pattern(len),
                reads: Arc::clone(&reads),
                fail_after: usize::MAX,
                delay: Duration::ZERO,
            };
            let (_download, buffered) =
                Download::start_with(Box::new(memory), len as u64, "flac", wait).unwrap();
            wait_complete(&buffered);

            reads.load(Ordering::Relaxed)
        };

        let held = hold(Arc::new(AtomicBool::new(false)), Default::default());
        assert_eq!(reads_for(Wait::Bounded(READ_WAIT)), len / CHUNK);
        assert_eq!(reads_for(held), len / LOCAL_CHUNK);
    }

    #[test]
    fn a_bounded_read_gives_up_on_a_stall() {
        let len = CHUNK * 4;
        let (reader, _released) = gated(len, CHUNK as u64);
        let (download, _) = Download::start_with(
            Box::new(reader),
            len as u64,
            "flac",
            Wait::Bounded(Duration::from_millis(50)),
        )
        .unwrap();

        let err = download.read_at((CHUNK * 2) as u64, 10).unwrap_err();
        assert!(err.starts_with("no bytes at"), "{err}");
    }

    #[test]
    fn a_held_read_waits_out_the_stall_and_says_it_waited() {
        let len = CHUNK * 4;
        let (reader, released) = gated(len, CHUNK as u64);
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let wait = hold(Arc::new(AtomicBool::new(false)), Arc::clone(&seen));
        let (download, _) =
            Download::start_with(Box::new(reader), len as u64, "flac", wait).unwrap();

        // Several times the bounded limit above, and past the point the read says it's waiting.
        let stall = Duration::from_millis(400);
        std::thread::spawn(move || {
            std::thread::sleep(stall);
            released.store(true, Ordering::Relaxed);
        });

        let began = Instant::now();
        let far = (CHUNK * 3 + 5) as u64;
        assert_eq!(
            download.read_at(far, 10).unwrap(),
            pattern(len)[far as usize..][..10]
        );

        assert!(began.elapsed() >= stall, "the read really waited");
        assert_eq!(*seen.lock().unwrap(), vec![true, false]);
    }

    #[test]
    fn a_held_read_that_comes_at_once_says_nothing() {
        let len = CHUNK * 2;
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let wait = hold(Arc::new(AtomicBool::new(false)), Arc::clone(&seen));
        let reader = Memory {
            bytes: pattern(len),
            reads: Arc::new(AtomicUsize::new(0)),
            fail_after: usize::MAX,
            delay: Duration::ZERO,
        };
        let (download, _) =
            Download::start_with(Box::new(reader), len as u64, "flac", wait).unwrap();

        assert_eq!(download.read_at(0, 10).unwrap(), pattern(len)[..10]);
        assert!(seen.lock().unwrap().is_empty());
    }

    #[test]
    fn a_held_read_is_called_off_when_asked() {
        let len = CHUNK * 4;
        let (reader, _released) = gated(len, CHUNK as u64);
        let abort = Arc::new(AtomicBool::new(false));
        let wait = hold(Arc::clone(&abort), Default::default());
        let (download, _) =
            Download::start_with(Box::new(reader), len as u64, "flac", wait).unwrap();

        let asked = Arc::clone(&abort);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            asked.store(true, Ordering::Relaxed);
        });

        let began = Instant::now();
        let err = download.read_at((CHUNK * 3) as u64, 10).unwrap_err();
        assert!(err.contains("called off"), "{err}");
        assert!(began.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn ready_answers_for_bytes_in_and_prefer_moves_the_download() {
        let len = CHUNK * 20;
        let (download, buffered, _) = download_paced(len, usize::MAX, Duration::from_millis(5));
        download.read_at(0, 1).unwrap();

        let far = (CHUNK * 15) as u64;
        buffered.prefer(far);

        let deadline = Instant::now() + Duration::from_secs(5);
        while !buffered.ready(far, far + 10) {
            assert!(Instant::now() < deadline, "the preferred bytes never came");
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(
            buffered.ranges().len() > 1 || buffered.complete(),
            "the download jumped ahead: {:?}",
            buffered.ranges()
        );

        assert!(
            buffered.ready(len as u64, len as u64 + 5),
            "past the end never waits"
        );
        wait_complete(&buffered);
        assert!(buffered.ready(0, len as u64));
        assert!(buffered.complete());
    }

    #[test]
    fn only_a_seekable_stream_of_known_length_under_the_cap_is_whole() {
        assert_eq!(whole(Some(10), true), Some(10));
        assert_eq!(whole(Some(10), false), None);
        assert_eq!(whole(None, true), None);
        assert_eq!(whole(Some(0), true), None);
        assert_eq!(whole(Some(CAP + 1), true), None);
    }
}
