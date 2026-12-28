//! A reopened stream must be the same length: a different length is a different encode, and two never splice.
//! [`ReadAt::read_at`] blocks for as long as the plugin takes, so it's never called from the output callback.

use std::io;
use std::io::Read;
use std::io::Seek;
use std::io::SeekFrom;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use rox_library::locator::PluginStream;
use symphonia::core::io::MediaSource;

use crate::download::{Buffered, Download};
use crate::failure::Refused;
use crate::http::{BACKOFF, LiveSource, Upstream};
use crate::shared::{BufferSink, RefusalSink, StreamSink, StreamState};
use crate::tape::{Snap, Tape};

pub trait ReadAt: Send + Sync {
    fn read_at(&self, offset: u64, len: usize) -> Result<Vec<u8>, String>;
}

pub struct Opened {
    pub reader: Box<dyn ReadAt>,
    pub hint: String,
    pub length: Option<u64>,
    pub seekable: bool,
    pub buffer_whole: bool,
    pub duration_ms: Option<u64>,
}

pub(crate) fn reader_for(opened: Opened) -> (Box<dyn ReadAt>, Option<Arc<dyn Buffered>>) {
    let whole = opened
        .buffer_whole
        .then(|| crate::download::whole(opened.length, opened.seekable))
        .flatten();

    let Some(length) = whole else {
        return (opened.reader, None);
    };

    match Download::start(opened.reader, length, &opened.hint) {
        Ok((download, buffered)) => (Box::new(download), Some(buffered)),
        Err(e) => {
            log::warn!("plugin stream: {e}; reading it as it plays instead");
            (Box::new(Unbuffered), None)
        }
    }
}

struct Unbuffered;

impl ReadAt for Unbuffered {
    fn read_at(&self, _: u64, _: usize) -> Result<Vec<u8>, String> {
        Err("the download couldn't start".into())
    }
}

pub type Opener = Arc<dyn Fn(&PluginStream) -> Result<Opened, Refused> + Send + Sync>;

const CHUNK: usize = 256 * 1024;

const WINDOW: usize = 1 << 20;

pub struct Recovery {
    pub stream: PluginStream,
    pub opener: Opener,
    pub on_stream: StreamSink,
    pub on_refusal: RefusalSink,
    pub on_buffer: BufferSink,
    pub interrupt: Arc<AtomicBool>,
}

pub struct PluginSource {
    reader: Option<Box<dyn ReadAt>>,
    seekable: bool,
    len: Option<u64>,
    buf: Vec<u8>,
    buf_start: u64,
    pos: u64,
    recovery: Option<Recovery>,
    cursor: Option<Arc<AtomicU64>>,
}

impl PluginSource {
    pub fn new(reader: Box<dyn ReadAt>, length: Option<u64>, seekable: bool) -> PluginSource {
        PluginSource {
            reader: Some(reader),
            seekable,
            len: length,
            buf: Vec::new(),
            buf_start: 0,
            pos: 0,
            recovery: None,
            cursor: None,
        }
    }

    pub fn with_recovery(mut self, recovery: Recovery) -> PluginSource {
        self.recovery = Some(recovery);
        self
    }

    /// Mirrors the read position, so the engine can see what the next read will ask for.
    pub fn with_cursor(mut self, cursor: Arc<AtomicU64>) -> PluginSource {
        self.cursor = Some(cursor);
        self
    }

    fn mirror(&self) {
        if let Some(cursor) = &self.cursor {
            cursor.store(self.pos, Ordering::Relaxed);
        }
    }

    fn head(&self) -> u64 {
        self.buf_start + self.buf.len() as u64
    }

    fn fill(&mut self) -> io::Result<bool> {
        let at = self.head();
        let read = match &self.reader {
            Some(reader) => reader.read_at(at, CHUNK),
            None => Err("the stream is closed".to_string()),
        };

        let bytes = match read {
            Ok(bytes) => bytes,
            Err(lost) => self.recover(at, lost)?,
        };
        if bytes.is_empty() {
            return Ok(false);
        }

        self.buf.extend_from_slice(&bytes);
        self.trim();

        Ok(true)
    }

    fn recover(&mut self, at: u64, first: String) -> io::Result<Vec<u8>> {
        let Some(rec) = self.recovery.take() else {
            return Err(io::Error::other(first));
        };
        let name = rec.stream.source.clone();

        let Some(length) = self.len.filter(|_| self.seekable) else {
            let reason = format!("{first}, and the stream can't resume where it stopped");
            return Err(give_up(&rec, reason.into()));
        };

        let mut lost = Refused::from(first);
        for (attempt, wait) in BACKOFF.iter().enumerate() {
            self.reader = None;

            (rec.on_stream)(StreamState::Reconnecting);
            log::info!(
                "plugin stream dropped ({lost}), reopening in {wait:?} (attempt {} of {})",
                attempt + 1,
                BACKOFF.len()
            );

            if crate::http::nap(*wait, &rec.interrupt) {
                log::info!("plugin stream retry abandoned: a command is waiting");
                (rec.on_stream)(StreamState::Dropped);

                return Err(io::Error::other(format!("{name}: {lost}")));
            }

            let opened = match (rec.opener)(&rec.stream) {
                Ok(opened) => opened,
                Err(e) => {
                    lost = e;
                    continue;
                }
            };

            if opened.length != Some(length) {
                let reason = format!(
                    "the stream came back as a different encode ({} bytes where it was {length}), and two encodes don't splice",
                    opened.length.map_or("unknown".into(), |l| l.to_string())
                );
                return Err(give_up(&rec, reason.into()));
            }

            let (reader, buffered) = reader_for(opened);
            match reader.read_at(at, CHUNK) {
                Ok(bytes) => {
                    log::info!(
                        "plugin stream recovered at byte {at} after {} attempt(s)",
                        attempt + 1
                    );
                    self.reader = Some(reader);
                    if let Some(buffered) = &buffered {
                        (rec.on_buffer)(Arc::downgrade(buffered));
                    }
                    (rec.on_stream)(StreamState::Live);
                    self.recovery = Some(rec);

                    return Ok(bytes);
                }

                Err(e) => lost = e.into(),
            }
        }

        Err(give_up(&rec, lost))
    }

    fn trim(&mut self) {
        if self.buf.len() <= WINDOW {
            return;
        }

        let behind = (self.pos - self.buf_start) as usize;
        let drop = (self.buf.len() - WINDOW / 2).min(behind);
        self.buf.drain(..drop);
        self.buf_start += drop as u64;
    }
}

fn give_up(rec: &Recovery, refused: Refused) -> io::Error {
    let logged = format!("{}: {refused}", rec.stream.source);
    log::warn!("plugin stream gone: {logged}");
    (rec.on_stream)(StreamState::Dropped);
    (rec.on_refusal)(refused);

    io::Error::other(logged)
}

impl Read for PluginSource {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }

        if self.pos == self.head() && !self.fill()? {
            return Ok(0);
        }

        let off = (self.pos - self.buf_start) as usize;
        let n = out.len().min(self.buf.len() - off);
        out[..n].copy_from_slice(&self.buf[off..off + n]);
        self.pos += n as u64;
        self.mirror();

        Ok(n)
    }
}

impl Seek for PluginSource {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let target = match from {
            SeekFrom::Start(at) => Some(at),

            SeekFrom::Current(delta) => self.pos.checked_add_signed(delta),

            // Symphonia asks this of sources it hasn't checked `is_seekable` on.
            SeekFrom::End(delta) => match self.len {
                Some(len) => len.checked_add_signed(delta),
                None => return Err(io::Error::other("no length to seek from the end of")),
            },
        }
        .ok_or_else(|| io::Error::other("seek out of range"))?;

        if target >= self.buf_start && target <= self.head() {
            self.pos = target;
            self.mirror();
            return Ok(target);
        }

        if !self.seekable {
            return Err(io::Error::other("stream is not seekable"));
        }

        self.buf.clear();
        self.buf_start = target;
        self.pos = target;
        self.mirror();

        Ok(target)
    }
}

impl MediaSource for PluginSource {
    fn is_seekable(&self) -> bool {
        self.seekable
    }

    fn byte_len(&self) -> Option<u64> {
        self.len
    }
}

struct LiveUpstream {
    stream: PluginStream,
    opener: Opener,
    reader: Option<Box<dyn ReadAt>>,
    pos: u64,
}

impl Upstream for LiveUpstream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let reader = self
            .reader
            .as_ref()
            .ok_or_else(|| io::Error::other("the stream is closed"))?;

        let bytes = reader
            .read_at(self.pos, buf.len())
            .map_err(io::Error::other)?;
        let n = bytes.len().min(buf.len());
        buf[..n].copy_from_slice(&bytes[..n]);
        self.pos += n as u64;

        Ok(n)
    }

    fn reconnect(&mut self) -> Result<(), String> {
        self.reader = None;

        let opened = (self.opener)(&self.stream)?;
        self.reader = Some(opened.reader);
        self.pos = 0;

        Ok(())
    }
}

fn snap_for(hint: &str) -> Snap {
    match hint.eq_ignore_ascii_case("ogg") || hint.eq_ignore_ascii_case("opus") {
        true => Snap::OggPage,
        false => Snap::Anywhere,
    }
}

pub fn open_live(
    stream: &PluginStream,
    opener: &Opener,
    opened: Opened,
    on_stream: StreamSink,
    interrupt: Arc<AtomicBool>,
    window_secs: u32,
) -> Result<(LiveSource, Arc<Tape>), String> {
    let tape = Arc::new(Tape::new(
        window_secs,
        0,
        snap_for(&opened.hint),
        crate::icy::no_titles(),
        Arc::clone(&interrupt),
    ));

    let upstream = LiveUpstream {
        stream: stream.clone(),
        opener: Arc::clone(opener),
        reader: Some(opened.reader),
        pos: 0,
    };
    let tape = crate::http::feed_tape(
        tape,
        Box::new(upstream),
        "plugin stream",
        on_stream,
        interrupt,
    )?;

    Ok((crate::http::live_source(&tape, 0), tape))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct Memory {
        bytes: Vec<u8>,
        most: usize,
        asked: Mutex<Vec<u64>>,
    }

    impl Memory {
        fn new(bytes: Vec<u8>, most: usize) -> Arc<Memory> {
            Arc::new(Memory {
                bytes,
                most,
                asked: Mutex::new(Vec::new()),
            })
        }

        fn asked(&self) -> Vec<u64> {
            self.asked.lock().unwrap().clone()
        }
    }

    impl ReadAt for Arc<Memory> {
        fn read_at(&self, offset: u64, len: usize) -> Result<Vec<u8>, String> {
            self.asked.lock().unwrap().push(offset);

            let start = (offset as usize).min(self.bytes.len());
            let end = (start + len.min(self.most)).min(self.bytes.len());

            Ok(self.bytes[start..end].to_vec())
        }
    }

    struct Failing;

    impl ReadAt for Failing {
        fn read_at(&self, _: u64, _: usize) -> Result<Vec<u8>, String> {
            Err("upstream went away".into())
        }
    }

    fn pattern(len: usize) -> Vec<u8> {
        (0..len).map(|i| (i % 251) as u8).collect()
    }

    fn source(memory: &Arc<Memory>, seekable: bool) -> PluginSource {
        let len = memory.bytes.len() as u64;

        PluginSource::new(Box::new(Arc::clone(memory)), Some(len), seekable)
    }

    #[test]
    fn a_sequential_read_returns_every_byte_then_ends() {
        let bytes = pattern(CHUNK * 3 + 17);
        let memory = Memory::new(bytes.clone(), usize::MAX);
        let mut src = source(&memory, true);

        let mut out = Vec::new();
        src.read_to_end(&mut out).expect("the stream reads");

        assert_eq!(out, bytes);
        assert_eq!(src.read(&mut [0; 16]).unwrap(), 0, "and stays ended");
        assert_eq!(src.byte_len(), Some(bytes.len() as u64));
    }

    #[test]
    fn short_reads_still_add_up_to_the_whole_stream() {
        let bytes = pattern(10_000);
        let memory = Memory::new(bytes.clone(), 333);
        let mut src = source(&memory, false);

        let mut out = Vec::new();
        src.read_to_end(&mut out).expect("the stream reads");

        assert_eq!(out, bytes);

        let asked = memory.asked();
        for pair in asked.windows(2) {
            assert!(pair[1] - pair[0] <= 333);
        }
    }

    #[test]
    fn a_seek_inside_the_window_asks_the_plugin_nothing() {
        let bytes = pattern(CHUNK * 2);
        let memory = Memory::new(bytes.clone(), usize::MAX);
        let mut src = source(&memory, false);

        let mut head = [0; 4096];
        src.read_exact(&mut head).unwrap();
        let asked = memory.asked().len();

        assert_eq!(src.seek(SeekFrom::Start(10)).unwrap(), 10);
        let mut again = [0; 32];
        src.read_exact(&mut again).unwrap();

        assert_eq!(&again[..], &bytes[10..42]);
        assert_eq!(memory.asked().len(), asked, "served from memory");
    }

    #[test]
    fn a_seek_outside_the_window_reads_at_the_new_offset() {
        let bytes = pattern(WINDOW * 3);
        let memory = Memory::new(bytes.clone(), usize::MAX);
        let mut src = source(&memory, true);

        let target = (WINDOW * 2 + 5) as u64;
        assert_eq!(src.seek(SeekFrom::Start(target)).unwrap(), target);

        let mut out = [0; 64];
        src.read_exact(&mut out).unwrap();

        assert_eq!(&out[..], &bytes[target as usize..target as usize + 64]);
        assert_eq!(memory.asked().last(), Some(&target));

        src.seek(SeekFrom::Start(0)).unwrap();
        src.read_exact(&mut out).unwrap();
        assert_eq!(&out[..], &bytes[..64]);
    }

    #[test]
    fn an_unseekable_stream_refuses_a_seek_it_cant_serve() {
        let bytes = pattern(WINDOW * 3);
        let memory = Memory::new(bytes, usize::MAX);
        let mut src = source(&memory, false);

        let mut out = vec![0; WINDOW * 2];
        src.read_exact(&mut out).unwrap();

        let back = src.seek(SeekFrom::Start(0));
        assert!(
            back.is_err(),
            "the start is gone and the plugin can't go back"
        );

        let ahead = src.seek(SeekFrom::Start((WINDOW * 3 - 1) as u64));
        assert!(ahead.is_err(), "nor skip ahead");

        assert!(!src.is_seekable());
    }

    #[test]
    fn a_plugin_error_surfaces_as_an_io_error() {
        let mut src = PluginSource::new(Box::new(Failing), None, false);

        let err = src.read(&mut [0; 16]).expect_err("the read fails");
        assert_eq!(err.to_string(), "upstream went away");

        assert!(
            src.seek(SeekFrom::End(0)).is_err(),
            "no length to count back from"
        );
    }

    mod recovery {
        use super::super::*;
        use super::{Failing, pattern};
        use std::sync::Mutex;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::time::{Duration, Instant};

        use crate::http::testing;
        use crate::shared::StreamState;

        struct Flaky {
            bytes: Arc<Vec<u8>>,
            fail_at: u64,
            fails: Arc<AtomicUsize>,
        }

        impl ReadAt for Flaky {
            fn read_at(&self, offset: u64, len: usize) -> Result<Vec<u8>, String> {
                if offset + len as u64 > self.fail_at
                    && self
                        .fails
                        .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1))
                        .is_ok()
                {
                    return Err("upstream went away".into());
                }

                let start = (offset as usize).min(self.bytes.len());
                let end = (start + len).min(self.bytes.len());

                Ok(self.bytes[start..end].to_vec())
            }
        }

        struct Harness {
            opens: Arc<AtomicUsize>,
            states: Arc<Mutex<Vec<StreamState>>>,
            refusals: Arc<Mutex<Vec<Refused>>>,
            interrupt: Arc<AtomicBool>,
        }

        fn stream() -> PluginStream {
            PluginStream {
                source: "plugin:test".into(),
                key: "k".into(),
                live: false,
                duration_ms: None,
            }
        }

        fn flaky(
            bytes: Vec<u8>,
            fail_at: u64,
            fails: usize,
            reopen_len: u64,
        ) -> (PluginSource, Harness) {
            testing::clear_naps();

            let bytes = Arc::new(bytes);
            let len = bytes.len() as u64;
            let fails = Arc::new(AtomicUsize::new(fails));
            let opens = Arc::new(AtomicUsize::new(0));

            let reader = Flaky {
                bytes: Arc::clone(&bytes),
                fail_at,
                fails: Arc::clone(&fails),
            };

            let counted = Arc::clone(&opens);
            let opener: Opener = Arc::new(move |_| {
                counted.fetch_add(1, Ordering::Relaxed);

                Ok(Opened {
                    reader: Box::new(Flaky {
                        bytes: Arc::clone(&bytes),
                        fail_at,
                        fails: Arc::clone(&fails),
                    }),
                    hint: String::new(),
                    length: Some(reopen_len),
                    seekable: true,
                    buffer_whole: false,
                    duration_ms: None,
                })
            });

            let states = Arc::new(Mutex::new(Vec::new()));
            let refusals = Arc::new(Mutex::new(Vec::new()));
            let interrupt = Arc::new(AtomicBool::new(false));

            let (seen, said) = (Arc::clone(&states), Arc::clone(&refusals));
            let src =
                PluginSource::new(Box::new(reader), Some(len), true).with_recovery(Recovery {
                    stream: stream(),
                    opener,
                    on_stream: Arc::new(move |state| seen.lock().unwrap().push(state)),
                    on_refusal: Arc::new(move |reason| said.lock().unwrap().push(reason)),
                    on_buffer: crate::shared::no_buffer(),
                    interrupt: Arc::clone(&interrupt),
                });

            let harness = Harness {
                opens,
                states,
                refusals,
                interrupt,
            };

            (src, harness)
        }

        #[test]
        fn a_read_that_fails_once_resumes_at_the_same_byte() {
            let bytes = pattern(CHUNK * 3);
            let (mut src, h) = flaky(bytes.clone(), CHUNK as u64 + 10, 1, bytes.len() as u64);

            let mut out = Vec::new();
            src.read_to_end(&mut out).expect("it recovers");

            assert_eq!(out, bytes, "every byte, none twice");
            assert_eq!(h.opens.load(Ordering::Relaxed), 1, "one reopen");
            assert_eq!(
                *h.states.lock().unwrap(),
                vec![StreamState::Reconnecting, StreamState::Live]
            );
            assert!(h.refusals.lock().unwrap().is_empty());
            assert_eq!(
                testing::napped(),
                Duration::ZERO,
                "the first attempt is free"
            );
        }

        #[test]
        fn a_reopen_with_a_different_length_drops_with_a_refusal() {
            let bytes = pattern(CHUNK * 3);
            let (mut src, h) = flaky(bytes.clone(), CHUNK as u64 + 10, 1, bytes.len() as u64 + 1);

            let mut out = Vec::new();
            assert!(src.read_to_end(&mut out).is_err(), "the track ends");

            assert_eq!(h.states.lock().unwrap().last(), Some(&StreamState::Dropped));
            let refusals = h.refusals.lock().unwrap();
            assert_eq!(refusals.len(), 1);
            let message = &refusals[0].message;
            assert!(message.contains("different encode"), "{message}");
        }

        #[test]
        fn four_failed_attempts_drop_the_stream() {
            let bytes = pattern(CHUNK * 3);
            let (mut src, h) = flaky(
                bytes.clone(),
                CHUNK as u64 + 10,
                usize::MAX,
                bytes.len() as u64,
            );

            let mut out = Vec::new();
            let err = src.read_to_end(&mut out).expect_err("the track ends");

            assert_eq!(h.opens.load(Ordering::Relaxed), BACKOFF.len());
            assert_eq!(testing::napped(), Duration::from_secs(1 + 2 + 4));
            assert_eq!(h.states.lock().unwrap().last(), Some(&StreamState::Dropped));
            let refusals = h.refusals.lock().unwrap();
            assert_eq!(refusals.len(), 1);
            assert_eq!(err.to_string(), format!("plugin:test: {}", refusals[0]));

            assert!(src.read(&mut [0; 16]).is_err());
            assert_eq!(h.opens.load(Ordering::Relaxed), BACKOFF.len());
        }

        #[test]
        fn an_interrupt_during_the_wait_abandons_the_recovery() {
            let bytes = pattern(CHUNK * 3);
            let (mut src, h) = flaky(
                bytes.clone(),
                CHUNK as u64 + 10,
                usize::MAX,
                bytes.len() as u64,
            );
            testing::interrupt_after(1, Arc::clone(&h.interrupt));

            let mut out = Vec::new();
            assert!(src.read_to_end(&mut out).is_err());

            assert_eq!(
                h.opens.load(Ordering::Relaxed),
                1,
                "the free attempt, then the flag"
            );
            assert_eq!(testing::naps(), vec![crate::http::NAP_STEP]);
            assert_eq!(h.states.lock().unwrap().last(), Some(&StreamState::Dropped));
            assert!(
                h.refusals.lock().unwrap().is_empty(),
                "the listener asked for something else"
            );
        }

        #[test]
        fn a_refused_reopen_hands_over_its_link() {
            testing::clear_naps();
            let said = Arc::new(Mutex::new(Vec::new()));
            let refusals = Arc::clone(&said);
            let refused = Refused {
                message: "Sign in".into(),
                link: Some(crate::failure::Link {
                    url: "https://example.com".into(),
                    label: String::new(),
                }),
            };
            let answer = refused.clone();
            let opener: Opener = Arc::new(move |_| Err(answer.clone()));

            let mut src =
                PluginSource::new(Box::new(Failing), Some(8), true).with_recovery(Recovery {
                    stream: stream(),
                    opener,
                    on_stream: crate::shared::no_stream(),
                    on_refusal: Arc::new(move |refused| said.lock().unwrap().push(refused)),
                    on_buffer: crate::shared::no_buffer(),
                    interrupt: Arc::new(AtomicBool::new(false)),
                });

            assert!(src.read(&mut [0; 16]).is_err());
            assert_eq!(*refusals.lock().unwrap(), vec![refused]);
        }

        #[test]
        fn a_stream_that_cant_seek_gives_up_at_once() {
            testing::clear_naps();
            let said = Arc::new(Mutex::new(Vec::new()));
            let refusals = Arc::clone(&said);
            let opener: Opener = Arc::new(|_| Err("unused".into()));

            let mut src =
                PluginSource::new(Box::new(Failing), None, false).with_recovery(Recovery {
                    stream: stream(),
                    opener,
                    on_stream: crate::shared::no_stream(),
                    on_refusal: Arc::new(move |reason| said.lock().unwrap().push(reason)),
                    on_buffer: crate::shared::no_buffer(),
                    interrupt: Arc::new(AtomicBool::new(false)),
                });

            assert!(src.read(&mut [0; 16]).is_err());
            assert!(testing::naps().is_empty());
            assert_eq!(refusals.lock().unwrap().len(), 1);
        }

        struct Endless {
            reads: Arc<AtomicUsize>,
            dies_after: usize,
        }

        impl ReadAt for Endless {
            fn read_at(&self, offset: u64, len: usize) -> Result<Vec<u8>, String> {
                if self.reads.fetch_add(1, Ordering::Relaxed) >= self.dies_after {
                    return Err("the broadcast dropped".into());
                }

                std::thread::sleep(Duration::from_millis(1));
                let n = len.min(512);

                Ok((0..n as u64).map(|i| ((offset + i) % 251) as u8).collect())
            }
        }

        fn live_stream() -> PluginStream {
            PluginStream {
                live: true,
                ..stream()
            }
        }

        fn endless(dies_after: usize) -> Opened {
            endless_counted(dies_after, Arc::new(AtomicUsize::new(0)))
        }

        fn endless_counted(dies_after: usize, reads: Arc<AtomicUsize>) -> Opened {
            Opened {
                reader: Box::new(Endless { reads, dies_after }),
                hint: "mp3".into(),
                length: None,
                seekable: false,
                buffer_whole: false,
                duration_ms: None,
            }
        }

        fn wait_for(what: &str, mut ready: impl FnMut() -> bool) {
            let deadline = Instant::now() + Duration::from_secs(5);
            while Instant::now() < deadline {
                if ready() {
                    return;
                }

                std::thread::sleep(Duration::from_millis(2));
            }

            panic!("timed out waiting for {what}");
        }

        fn watched() -> (StreamSink, Arc<Mutex<Vec<StreamState>>>) {
            let seen = Arc::new(Mutex::new(Vec::new()));
            let sink = Arc::clone(&seen);

            (
                Arc::new(move |state| sink.lock().unwrap().push(state)),
                seen,
            )
        }

        #[test]
        fn a_paused_live_stream_resumes_from_the_tape() {
            testing::clear_naps();
            let opener: Opener = Arc::new(|_| Ok(endless(usize::MAX)));
            let reads = Arc::new(AtomicUsize::new(0));
            let (mut src, _tape) = open_live(
                &live_stream(),
                &opener,
                endless_counted(usize::MAX, Arc::clone(&reads)),
                crate::shared::no_stream(),
                Arc::new(AtomicBool::new(false)),
                60,
            )
            .expect("it opens");

            let mut first = vec![0u8; 1000];
            src.read_exact(&mut first).unwrap();

            let before = reads.load(Ordering::Relaxed);
            wait_for("the feed to read on through the pause", || {
                reads.load(Ordering::Relaxed) > before + 10
            });

            let mut after = vec![0u8; 1000];
            src.read_exact(&mut after).unwrap();

            let mut expected = first.clone();
            expected.extend_from_slice(&after);
            assert_eq!(
                expected,
                (0..2000u64).map(|i| (i % 251) as u8).collect::<Vec<_>>(),
                "it picked up exactly where it paused"
            );
        }

        #[test]
        fn a_dropped_live_feed_reconnects_and_marks_a_gap() {
            testing::clear_naps();
            let opens = Arc::new(AtomicUsize::new(0));
            let counted = Arc::clone(&opens);
            let opener: Opener = Arc::new(move |_| {
                counted.fetch_add(1, Ordering::Relaxed);
                Ok(endless(usize::MAX))
            });

            let (watch, seen) = watched();
            let (mut src, tape) = open_live(
                &live_stream(),
                &opener,
                endless(4),
                watch,
                Arc::new(AtomicBool::new(false)),
                60,
            )
            .expect("it opens");

            let mut out = vec![0u8; 8192];
            src.read_exact(&mut out).expect("the audio keeps coming");

            wait_for("the recovery to publish", || {
                seen.lock().unwrap().last() == Some(&StreamState::Live)
            });
            assert_eq!(
                *seen.lock().unwrap(),
                vec![StreamState::Reconnecting, StreamState::Live]
            );
            assert_eq!(
                opens.load(Ordering::Relaxed),
                1,
                "one reopen, at the live edge"
            );
            assert!(tape.marks_rev() > 0, "the join is marked on the tape");
        }

        #[test]
        fn a_live_feed_out_of_attempts_drops() {
            testing::clear_naps();
            let opener: Opener = Arc::new(|_| Err("the plugin is gone".into()));

            let (watch, seen) = watched();
            let (mut src, _tape) = open_live(
                &live_stream(),
                &opener,
                endless(0),
                watch,
                Arc::new(AtomicBool::new(false)),
                60,
            )
            .expect("it opens");

            assert!(
                src.read(&mut [0u8; 64]).is_err(),
                "the failure reaches the decoder"
            );
            wait_for("the feed to give up", || {
                seen.lock().unwrap().last() == Some(&StreamState::Dropped)
            });
            assert_eq!(testing::napped(), Duration::from_secs(1 + 2 + 4));
        }
    }
}
