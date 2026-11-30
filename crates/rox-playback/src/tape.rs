//! The network thread only appends and the decode thread only reads, under one mutex with a condvar:
//! the decode thread waiting at the live edge is the point, so lock-free wouldn't help.

use std::collections::VecDeque;
use std::io;
use std::sync::Arc;
use std::sync::Condvar;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicU32;
use std::sync::atomic::Ordering;
use std::time::Duration;
use std::time::Instant;

use crate::icy::IcyTitle;
use crate::icy::TitleSink;
use crate::shared::LiveGap;
use crate::shared::LiveMark;
use crate::shared::Shift;

const RATE_FLOOR: f64 = 16.0 * 1024.0;

const RATE_CEILING: f64 = 1024.0 * 1024.0;

const RATE_MIN_SECS: f64 = 10.0;

const RATE_MIN_WIRE: Duration = Duration::from_secs(5);

const RATE_DRIFT: f64 = 0.2;

const RATE_DRIFT_SECS: Duration = Duration::from_secs(30);

const TRIM_SLACK: usize = 16;

pub const LIVE_EDGE_SNAP_SECS: f64 = 2.0;

const BAND_MIN_SECS: f64 = 0.75;

const BAND_CHUNKS: f64 = 1.5;

const CHUNK_MAX_SECS: f64 = 4.0;

const EDGE_SETTLE_SECS: f64 = 2.0;

const EDGE_NEAR_BANDS: f64 = 0.5;
const EDGE_FAR_BANDS: f64 = 2.0;

const EDGE_SNAP_SECS: f64 = 4.0;

const LIVE_SLIP_BANDS: f64 = 1.0;

const EDGE_STEP: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feed {
    Live,
    Reconnecting,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Snap {
    Anywhere,
    OggPage,
}

const OGGS: &[u8; 4] = b"OggS";

const OGG_SCAN: usize = 1 << 20;

pub struct Tape {
    inner: Mutex<Inner>,
    wake: Condvar,
    cap_secs: AtomicU32,
    snap: Snap,
    on_title: TitleSink,
    interrupt: Arc<AtomicBool>,
}

struct Inner {
    buf: Vec<u8>,
    cap_bytes: usize,
    start: u64,
    cursor: u64,
    gaps: VecDeque<u64>,
    marks: VecDeque<Mark>,
    published: Option<u64>,
    joined: bool,
    timeshifted: bool,
    live_lead: f64,
    marks_rev: u64,
    state: Feed,
    rate: Rate,
    last_chunk: usize,
    edge: Option<f64>,
    edge_since: Instant,
    edge_pull: Option<f64>,
    heard_from: u64,
    heard_secs: f64,
    heard_was: (u64, f64),
    heard_seen: f64,
    queued_secs: f64,
    underran: bool,
}

struct Mark {
    at: u64,
    title: IcyTitle,
    joined: bool,
}

/// Every published number divides by this, so a moving rate would rescale the whole strip under the listener.
struct Rate {
    held: Option<f64>,
    stated: bool,
    wire_bytes: u64,
    wire_since: Instant,
    played_bytes: u64,
    played_secs: f64,
    drifting_since: Option<Instant>,
}

impl Rate {
    fn new(stated_kbps: u32) -> Rate {
        let stated = (stated_kbps > 0).then(|| stated_kbps as f64 * 1000.0 / 8.0);

        Rate {
            held: stated,
            stated: stated.is_some(),
            wire_bytes: 0,
            wire_since: Instant::now(),
            played_bytes: 0,
            played_secs: 0.0,
            drifting_since: None,
        }
    }

    /// The window opens at the first call, not at the open, so symphonia's read-ahead cancels out
    /// instead of inflating the rate by half.
    fn played(&mut self, secs: f64) {
        if self.played_secs == 0.0 {
            self.played_bytes = 0;
        }

        self.played_secs += secs;
        if self.played_secs < RATE_MIN_SECS {
            return;
        }

        let measured = self.played_bytes as f64 / self.played_secs;
        self.played_bytes = 0;
        self.played_secs = 0.0;

        let Some(held) = self.held else {
            self.held = Some(measured);

            return;
        };
        if self.stated {
            return;
        }

        if (measured - held).abs() <= held * RATE_DRIFT {
            self.drifting_since = None;

            return;
        }

        match self.drifting_since {
            Some(since) if since.elapsed() >= RATE_DRIFT_SECS => {
                log::info!("station rate re-settled at {measured:.0} bytes/s from {held:.0}");
                self.held = Some(measured);
                self.drifting_since = None;
            }

            Some(_) => {}

            None => self.drifting_since = Some(Instant::now()),
        }
    }

    fn bytes_per_sec(&self) -> f64 {
        if let Some(held) = self.held {
            return held;
        }

        let elapsed = self.wire_since.elapsed();
        match elapsed >= RATE_MIN_WIRE {
            true => self.wire_bytes as f64 / elapsed.as_secs_f64(),
            false => RATE_FLOOR,
        }
    }
}

impl Inner {
    fn head(&self) -> u64 {
        self.start + self.buf.len() as u64
    }

    /// The rate is clamped here and only here: a made-up header shouldn't size the window.
    fn cap(&self, cap_secs: u32) -> usize {
        let bps = self.rate.bytes_per_sec().clamp(RATE_FLOOR, RATE_CEILING);

        ((bps * cap_secs as f64) as usize).min(self.cap_bytes)
    }

    fn held_secs(&self, cap_secs: u32, bps: f64) -> f64 {
        let asked = cap_secs as f64;

        match bps > 0.0 {
            true => (self.cap(cap_secs) as f64 / bps).min(asked),
            false => asked,
        }
    }

    /// Vec doubling near the ceiling would hold twice the window, so within a sixteenth of the cap growth steps by a sixteenth.
    fn reserve(&mut self, cap: usize, incoming: usize) {
        if self.buf.capacity() >= self.buf.len() + incoming {
            return;
        }

        let step = (cap / TRIM_SLACK).min(self.buf.len());
        self.buf.reserve_exact(incoming + step);
    }

    fn trim(&mut self, cap_secs: u32) {
        self.trim_to(self.cap(cap_secs));
    }

    fn trim_to(&mut self, cap: usize) {
        if self.buf.len() <= cap + cap / TRIM_SLACK {
            return;
        }

        let inside = self.inside_marks();
        let spliced = self.gaps.len();
        let drop = self.buf.len() - cap;
        self.buf.drain(..drop);
        self.start += drop as u64;

        while self.gaps.front().is_some_and(|g| *g <= self.start) {
            self.gaps.pop_front();
        }

        while self.marks.len() > 1 && self.marks[1].at <= self.start {
            self.marks.pop_front();
        }

        if self.inside_marks() != inside || self.gaps.len() != spliced {
            self.marks_rev += 1;
        }

        let keep = cap + cap / TRIM_SLACK;
        if self.buf.capacity() > keep + cap / 2 {
            self.buf.shrink_to(keep);
        }
    }

    fn inside_marks(&self) -> usize {
        self.marks.iter().filter(|mark| self.drawn(mark)).count()
    }

    fn band(&self, bps: f64) -> f64 {
        BAND_MIN_SECS.max(BAND_CHUNKS * self.chunk_secs(bps))
    }

    fn edge(&mut self, now: Instant, bps: f64) -> f64 {
        let head = self.head() as f64;
        let Some(edge) = self.edge else {
            self.edge = Some(head);
            self.edge_since = now;

            return head;
        };

        let dt = now.saturating_duration_since(self.edge_since).as_secs_f64();
        self.edge_since = now;

        let band = self.band(bps);
        let gap = (head - edge) / bps;
        let mid = (EDGE_NEAR_BANDS + EDGE_FAR_BANDS) / 2.0 * band;
        let side = (gap - mid).signum();
        if self.edge_pull.is_some_and(|from| from != side) {
            self.edge_pull = None;
        }
        if gap < EDGE_NEAR_BANDS * band || gap > EDGE_FAR_BANDS * band {
            self.edge_pull = Some(side);
        }

        let pull = match self.edge_pull {
            Some(_) => ((gap - mid) / EDGE_SETTLE_SECS).clamp(-1.0, 1.0),
            None => 0.0,
        };
        let mut edge = (edge + dt * bps * (1.0 + pull)).min(head);

        if head - edge > EDGE_SNAP_SECS.max(2.0 * EDGE_FAR_BANDS * band) * bps {
            edge = head;
        }

        self.edge = Some(edge);
        edge
    }

    fn heard(&self, bps: f64) -> f64 {
        let secs = (self.heard_secs - self.queued_secs).max(0.0);

        (self.heard_from as f64 + secs * bps)
            .min(self.cursor as f64)
            .max(self.start as f64)
    }

    fn chunk_secs(&self, bps: f64) -> f64 {
        (self.last_chunk as f64 / bps).min(CHUNK_MAX_SECS)
    }

    fn mark_index(&self, cursor: u64) -> Option<usize> {
        self.marks.iter().rposition(|mark| mark.at <= cursor)
    }

    fn drawn(&self, mark: &Mark) -> bool {
        !mark.joined && mark.at >= self.start && mark.at <= self.head()
    }

    fn title_at(&self, cursor: u64) -> Option<&Mark> {
        self.marks.get(self.mark_index(cursor)?)
    }

    fn song_bounds(&self, cursor: u64) -> (Option<u64>, Option<u64>) {
        let Some(i) = self.mark_index(cursor) else {
            return (None, None);
        };

        (
            Some(self.marks[i].at),
            self.marks.get(i + 1).map(|next| next.at),
        )
    }
}

impl Tape {
    pub fn new(
        cap_secs: u32,
        stated_kbps: u32,
        snap: Snap,
        on_title: TitleSink,
        interrupt: Arc<AtomicBool>,
    ) -> Tape {
        Tape {
            inner: Mutex::new(Inner {
                buf: Vec::new(),
                cap_bytes: crate::memory::live_buffer_cap(),
                start: 0,
                cursor: 0,
                gaps: VecDeque::new(),
                marks: VecDeque::new(),
                joined: true,
                timeshifted: false,
                live_lead: f64::INFINITY,
                published: None,
                marks_rev: 0,
                state: Feed::Live,
                rate: Rate::new(stated_kbps),
                last_chunk: 0,
                edge: None,
                edge_since: Instant::now(),
                edge_pull: None,
                heard_from: 0,
                heard_secs: 0.0,
                heard_was: (0, 0.0),
                heard_seen: 0.0,
                queued_secs: 0.0,
                underran: false,
            }),
            wake: Condvar::new(),
            cap_secs: AtomicU32::new(cap_secs),
            snap,
            on_title,
            interrupt,
        }
    }

    pub fn cap_secs(&self) -> u32 {
        self.cap_secs.load(Ordering::Relaxed)
    }

    #[cfg(test)]
    fn set_cap_bytes(&self, bytes: usize) {
        self.inner.lock().unwrap().cap_bytes = bytes;
    }

    pub fn set_cap_secs(&self, secs: u32) {
        self.cap_secs.store(secs, Ordering::Relaxed);

        let mut inner = self.inner.lock().unwrap();
        inner.trim(secs);
    }

    /// Network thread only.
    pub fn append(&self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }

        let mut inner = self.inner.lock().unwrap();
        inner.rate.wire_bytes += bytes.len() as u64;
        inner.last_chunk = bytes.len();

        let cap = inner.cap(self.cap_secs());
        inner.reserve(cap, bytes.len());
        inner.buf.extend_from_slice(bytes);
        inner.trim_to(cap);
        drop(inner);

        self.wake.notify_all();
    }

    /// Network thread only, from inside the ICY reader.
    pub fn mark_title(&self, title: IcyTitle) {
        let mut inner = self.inner.lock().unwrap();
        let at = inner.head();
        if inner.marks.back().is_some_and(|last| last.title == title) {
            return;
        }

        let joined = std::mem::take(&mut inner.joined);
        inner.marks.push_back(Mark { at, title, joined });
        if !joined {
            inner.marks_rev += 1;
        }
    }

    pub fn splice(&self) {
        let mut inner = self.inner.lock().unwrap();
        let at = inner.head();
        inner.gaps.push_back(at);

        inner.marks_rev += 1;

        inner.joined = true;
    }

    pub fn set_feed(&self, state: Feed) {
        let mut inner = self.inner.lock().unwrap();
        inner.state = state;
        drop(inner);

        self.wake.notify_all();
    }

    pub fn feed(&self) -> Feed {
        self.inner.lock().unwrap().state
    }

    /// Decode thread only, once per chunk.
    pub fn note_audio(&self, secs: f64) {
        if secs <= 0.0 {
            return;
        }

        let mut inner = self.inner.lock().unwrap();
        inner.rate.played(secs);
        inner.heard_secs += secs;
    }

    /// Decode thread only, before each look at the shift.
    pub fn note_queued(&self, secs: f64) {
        self.inner.lock().unwrap().queued_secs = secs.max(0.0);
    }

    pub fn shift(&self) -> Shift {
        self.shift_at(Instant::now())
    }

    fn shift_at(&self, now: Instant) -> Shift {
        let mut inner = self.inner.lock().unwrap();
        let bps = inner.rate.bytes_per_sec();
        let edge = inner.edge(now, bps);
        let heard = inner.heard(bps);
        let (song_at, next_at) = inner.song_bounds(heard as u64);

        let band = inner.band(bps);
        let edge_of = LIVE_EDGE_SNAP_SECS.max(inner.chunk_secs(bps));
        let behind = (edge - heard).max(0.0) / bps;

        let moving = inner.heard_secs != inner.heard_seen;
        inner.heard_seen = inner.heard_secs;
        if moving || inner.live_lead.is_infinite() {
            inner.live_lead = behind;
        } else if behind > inner.live_lead + LIVE_SLIP_BANDS * band {
            inner.timeshifted = true;
        }

        let behind_secs = match !inner.timeshifted || behind < edge_of {
            true => 0.0,
            false => behind,
        };

        Shift {
            behind_secs,
            window_secs: (edge - inner.start as f64).max(0.0) / bps,
            cap_secs: inner.held_secs(self.cap_secs(), bps),
            bytes_per_sec: bps,
            song_secs: song_at.map(|at| (heard - at as f64).max(0.0) / bps),
            song_len_secs: song_at
                .filter(|at| *at >= inner.start)
                .zip(next_at)
                .map(|(at, next)| next.saturating_sub(at) as f64 / bps),
        }
    }

    pub fn live_marks(&self) -> Vec<LiveMark> {
        self.live_marks_at(Instant::now())
    }

    fn live_marks_at(&self, now: Instant) -> Vec<LiveMark> {
        let mut inner = self.inner.lock().unwrap();
        let bps = inner.rate.bytes_per_sec();
        let edge = inner.edge(now, bps);

        inner
            .marks
            .iter()
            .filter(|mark| inner.drawn(mark))
            .map(|mark| LiveMark {
                behind_secs: (edge - mark.at as f64).max(0.0) / bps,
                artist: mark.title.artist.clone(),
                title: mark.title.title.clone(),
            })
            .collect()
    }

    pub fn live_gaps(&self) -> Vec<LiveGap> {
        self.live_gaps_at(Instant::now())
    }

    fn live_gaps_at(&self, now: Instant) -> Vec<LiveGap> {
        let mut inner = self.inner.lock().unwrap();
        let bps = inner.rate.bytes_per_sec();
        let edge = inner.edge(now, bps);
        let heard = inner.heard(bps);

        inner
            .gaps
            .iter()
            .map(|at| LiveGap {
                behind_secs: (edge - *at as f64).max(0.0) / bps,
                heard_ago_secs: (heard - *at as f64) / bps,
            })
            .collect()
    }

    pub fn marks_rev(&self) -> u64 {
        self.inner.lock().unwrap().marks_rev
    }

    pub fn cursor(&self) -> u64 {
        self.inner.lock().unwrap().cursor
    }

    pub fn took_underrun(&self) -> bool {
        let mut inner = self.inner.lock().unwrap();
        std::mem::replace(&mut inner.underran, false)
    }

    pub fn seek_target(&self, behind_secs: f64) -> u64 {
        let mut inner = self.inner.lock().unwrap();
        let bps = inner.rate.bytes_per_sec();
        let lead = (LIVE_EDGE_SNAP_SECS * bps).max(inner.last_chunk as f64 * 1.5) as u64;
        let back = ((behind_secs.max(0.0) * bps) as u64).max(lead);
        let head = inner.head();

        inner.timeshifted = back > lead;
        inner.live_lead = f64::INFINITY;

        let from = match inner.timeshifted {
            true => inner.edge.map_or(head, |edge| edge as u64),
            false => head,
        };
        let mut at = from.saturating_sub(back).max(inner.start);

        if let Some(gap) = inner.gaps.iter().rev().find(|gap| **gap > at) {
            at = *gap;
        }

        match self.snap {
            Snap::Anywhere => at,
            Snap::OggPage => next_page(&inner, at).unwrap_or(head),
        }
    }

    pub fn restore_cursor(&self, at: u64) {
        let mut inner = self.inner.lock().unwrap();
        inner.cursor = at;
        (inner.heard_from, inner.heard_secs) = inner.heard_was;

        let bps = inner.rate.bytes_per_sec();
        let lead = (LIVE_EDGE_SNAP_SECS * bps).max(inner.last_chunk as f64 * 1.5) as u64;
        inner.timeshifted = inner.head().saturating_sub(at) > lead;
        inner.live_lead = f64::INFINITY;
    }

    pub fn reader(self: &Arc<Self>, at: u64) -> TapeReader {
        let mut inner = self.inner.lock().unwrap();
        let at = at.clamp(inner.start, inner.head());
        inner.cursor = at;

        inner.heard_was = (inner.heard_from, inner.heard_secs);
        inner.heard_from = at;
        inner.heard_secs = 0.0;

        inner.published = None;
        drop(inner);

        TapeReader {
            tape: Arc::clone(self),
            cursor: at,
        }
    }
}

fn next_page(inner: &Inner, at: u64) -> Option<u64> {
    let from = at.saturating_sub(inner.start) as usize;
    let end = inner.buf.len().min(from + OGG_SCAN);

    inner.buf[from..end]
        .windows(OGGS.len())
        .position(|w| w == OGGS)
        .map(|off| at + off as u64)
}

pub struct TapeReader {
    tape: Arc<Tape>,
    cursor: u64,
}

impl io::Read for TapeReader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }

        loop {
            let mut inner = self.tape.inner.lock().unwrap();

            if self.cursor < inner.start {
                self.cursor = inner.start;
                inner.underran = true;
            }

            let head = inner.head();
            if self.cursor < head {
                let off = (self.cursor - inner.start) as usize;
                let n = out.len().min(inner.buf.len() - off);
                out[..n].copy_from_slice(&inner.buf[off..off + n]);
                self.cursor += n as u64;
                inner.cursor = self.cursor;
                inner.rate.played_bytes += n as u64;

                // Fire after unlocking: the sink runs engine code and mustn't hold the network thread up.
                let mark = inner
                    .title_at(self.cursor)
                    .filter(|mark| inner.published != Some(mark.at))
                    .map(|mark| (mark.at, mark.title.clone()));
                let title = mark.map(|(at, title)| {
                    inner.published = Some(at);
                    title
                });
                let on_title = Arc::clone(&self.tape.on_title);
                drop(inner);

                if let Some(title) = title {
                    on_title(title);
                }

                return Ok(n);
            }

            match inner.state {
                Feed::Done => {
                    return Err(io::Error::other("the station is gone"));
                }

                // Never checked while the feed is live, or a pause would kill the stream it means to hold.
                Feed::Reconnecting if self.tape.interrupt.load(Ordering::Relaxed) => {
                    return Err(io::Error::other(
                        "the station is down and a command is waiting",
                    ));
                }

                _ => {
                    let _ = self.tape.wake.wait_timeout(inner, EDGE_STEP).unwrap();
                }
            }
        }
    }
}

impl io::Seek for TapeReader {
    fn seek(&mut self, from: io::SeekFrom) -> io::Result<u64> {
        let mut inner = self.tape.inner.lock().unwrap();
        let target = match from {
            io::SeekFrom::Start(at) => Some(at),

            io::SeekFrom::Current(delta) => self.cursor.checked_add_signed(delta),

            io::SeekFrom::End(_) => {
                return Err(io::Error::other("a live stream has no end to seek from"));
            }
        }
        .ok_or_else(|| io::Error::other("seek out of range"))?;

        if target < inner.start || target > inner.head() {
            return Err(io::Error::other("seek outside the buffered window"));
        }

        self.cursor = target;
        inner.cursor = target;

        Ok(target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::io::Seek;
    use std::io::SeekFrom;

    fn tape(cap_secs: u32, kbps: u32) -> Arc<Tape> {
        Arc::new(Tape::new(
            cap_secs,
            kbps,
            Snap::Anywhere,
            crate::icy::no_titles(),
            Arc::new(AtomicBool::new(false)),
        ))
    }

    fn bytes(n: usize) -> Vec<u8> {
        (0..n).map(|i| (i % 251) as u8).collect()
    }

    fn feed(tape: &Tape, n: usize) {
        for chunk in bytes(n).chunks(16_000) {
            tape.append(chunk);
        }
    }

    #[test]
    fn a_read_behind_the_edge_comes_straight_out_of_the_window() {
        let tape = tape(60, 128);
        tape.append(&bytes(4096));

        let mut reader = tape.reader(0);
        let mut out = vec![0u8; 1024];
        assert_eq!(reader.read(&mut out).unwrap(), 1024);
        assert_eq!(out, bytes(4096)[..1024]);
        assert_eq!(tape.cursor(), 1024);
    }

    #[test]
    fn the_window_drops_its_oldest_past_the_cap() {
        let tape = tape(10, 256);
        tape.append(&bytes(512 * 1024));

        let window = tape.shift().window_secs;
        let inner = tape.inner.lock().unwrap();
        assert_eq!(inner.buf.len(), 320 * 1000, "trimmed back to the cap");
        assert_eq!(inner.start, 512 * 1024 - 320 * 1000);
        assert!(
            (window - 10.0).abs() < 0.01,
            "ten seconds of tape: {window}"
        );
    }

    #[test]
    fn a_cursor_that_fell_off_the_back_snaps_and_says_so() {
        let tape = tape(10, 256);
        let mut reader = tape.reader(0);
        tape.append(&bytes(512 * 1024));

        let mut out = vec![0u8; 16];
        assert_eq!(reader.read(&mut out).unwrap(), 16);
        assert!(tape.took_underrun(), "the read fell off the back");
        assert!(!tape.took_underrun(), "and the flag is taken once");
        assert_eq!(tape.cursor(), 512 * 1024 - 320 * 1000 + 16);
    }

    #[test]
    fn a_read_at_the_edge_waits_for_the_next_chunk() {
        let tape = tape(60, 128);
        let mut reader = tape.reader(0);

        let writer = Arc::clone(&tape);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(30));
            writer.append(&bytes(64));
        });

        let mut out = vec![0u8; 64];
        let began = Instant::now();
        assert_eq!(reader.read(&mut out).unwrap(), 64);
        assert!(began.elapsed() >= Duration::from_millis(20), "it waited");
    }

    #[test]
    fn a_waiting_command_ends_a_read_at_a_dead_edge() {
        let interrupt = Arc::new(AtomicBool::new(false));
        let tape = Arc::new(Tape::new(
            60,
            128,
            Snap::Anywhere,
            crate::icy::no_titles(),
            Arc::clone(&interrupt),
        ));
        let mut reader = tape.reader(0);
        tape.set_feed(Feed::Reconnecting);
        interrupt.store(true, Ordering::Relaxed);

        let mut out = vec![0u8; 16];
        assert!(reader.read(&mut out).is_err());
    }

    #[test]
    fn a_dead_station_ends_the_read() {
        let tape = tape(60, 128);
        let mut reader = tape.reader(0);
        tape.set_feed(Feed::Done);

        let mut out = vec![0u8; 16];
        assert!(reader.read(&mut out).is_err());
    }

    #[test]
    fn a_seek_never_crosses_a_gap() {
        let tape = tape(600, 256);
        feed(&tape, 64_000);
        tape.splice();
        feed(&tape, 64_000);

        assert_eq!(tape.seek_target(3.0), 64_000, "held at the splice");

        assert_eq!(
            tape.seek_target(1.0),
            64_000,
            "a second back is the lead, and the lead sits on the splice"
        );
        feed(&tape, 64_000);
        assert_eq!(
            tape.seek_target(1.0),
            64_000 + 64_000,
            "with room behind the edge the lead clears the splice"
        );
    }

    #[test]
    fn a_seek_target_holds_to_what_the_tape_has() {
        let tape = tape(600, 256);
        feed(&tape, 64_000);

        assert_eq!(tape.seek_target(600.0), 0, "the oldest byte held");

        assert_eq!(tape.seek_target(0.0), 0, "two seconds of a two-second tape");
        feed(&tape, 64_000);
        assert_eq!(tape.seek_target(0.0), 64_000, "the edge less the lead");
    }

    #[test]
    fn an_ogg_seek_lands_on_a_page_header() {
        let tape = Arc::new(Tape::new(
            600,
            256,
            Snap::OggPage,
            crate::icy::no_titles(),
            Arc::new(AtomicBool::new(false)),
        ));
        let mut stream = bytes(32_000);
        stream.extend_from_slice(OGGS);
        stream.extend_from_slice(&bytes(32_000));
        tape.append(&stream);

        assert_eq!(tape.seek_target(1.5), 32_000, "forward to the page");
    }

    #[test]
    fn titles_fire_as_the_cursor_reaches_them() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        let tape = Arc::new(Tape::new(
            600,
            256,
            Snap::Anywhere,
            Arc::new(move |title: IcyTitle| sink.lock().unwrap().push(title.title)),
            Arc::new(AtomicBool::new(false)),
        ));

        let song = |title: &str| IcyTitle {
            artist: String::new(),
            title: title.to_string(),
        };

        let mut reader = tape.reader(0);
        tape.mark_title(song("first"));
        tape.append(&bytes(1000));
        tape.mark_title(song("second"));
        tape.append(&bytes(1000));

        let mut out = vec![0u8; 500];
        assert_eq!(reader.read(&mut out).unwrap(), 500);
        assert_eq!(*seen.lock().unwrap(), vec!["first".to_string()]);

        let mut out = vec![0u8; 1000];
        assert_eq!(reader.read(&mut out).unwrap(), 1000);
        assert_eq!(
            *seen.lock().unwrap(),
            vec!["first".to_string(), "second".to_string()],
            "the second song lands once the cursor is past its mark"
        );
    }

    #[test]
    fn a_connect_burst_reads_as_live_until_the_listener_steps_back() {
        let tape = tape(600, 256);
        feed(&tape, 192_000);

        let mut reader = tape.reader(0);
        assert_eq!(tape.shift().behind_secs, 0.0, "at the front of the burst");

        let t0 = Instant::now();
        for second in 1..=10 {
            feed(&tape, 32_000);
            let mut out = vec![0u8; 32_000];
            assert_eq!(reader.read(&mut out).unwrap(), 32_000);
            tape.note_audio(1.0);

            let now = t0 + Duration::from_secs(second);
            assert_eq!(tape.shift_at(now).behind_secs, 0.0, "still live");
        }

        let at = tape.seek_target(10.0);
        let _reader = tape.reader(at);
        let behind = tape.shift().behind_secs;
        assert!(
            (behind - 10.0).abs() < 1.0,
            "ten seconds into the buffer: {behind}"
        );

        let at = tape.seek_target(0.0);
        let _reader = tape.reader(at);
        assert_eq!(tape.shift().behind_secs, 0.0, "live again");
    }

    #[test]
    fn a_burst_that_lands_after_the_first_look_still_reads_as_live() {
        let tape = tape(600, 128);
        tape.append(&bytes(4_000));

        let t0 = Instant::now();
        let mut reader = tape.reader(0);
        assert_eq!(tape.shift_at(t0).behind_secs, 0.0, "live at the open");

        let mut buffered = 0usize;
        for tick in 1..=2000u64 {
            if tick <= 16 || tick % 25 == 0 {
                tape.append(&bytes(4_000));
            }

            if buffered < 160 {
                let mut out = vec![0u8; 32 * 1024];
                buffered += reader.read(&mut out).unwrap();
            }
            buffered -= 160;
            tape.note_audio(0.01);

            let now = t0 + Duration::from_millis(tick * 10);
            let behind = tape.shift_at(now).behind_secs;
            assert_eq!(behind, 0.0, "still live {tick} ticks in: {behind}");
        }
    }

    #[test]
    fn a_pause_that_lets_the_broadcast_run_on_stops_reading_as_live() {
        let tape = tape(600, 256);
        feed(&tape, 64_000);

        let _reader = tape.reader(0);
        assert_eq!(tape.shift().behind_secs, 0.0, "live at the open");

        feed(&tape, 960_000);

        let behind = tape.shift().behind_secs;
        assert!(
            (behind - 32.0).abs() < 2.0,
            "the pause is a real distance: {behind}"
        );
    }

    #[test]
    fn the_strip_moves_smoothly_while_the_edge_and_the_reads_arrive_in_bursts() {
        let song = |title: &str| IcyTitle {
            artist: String::new(),
            title: title.to_string(),
        };

        for chunk_secs in [0.25, 1.0, 2.0] {
            let chunk = (chunk_secs * 32_000.0) as usize;
            let period = (chunk_secs * 100.0) as usize;

            let tape = tape(600, 256);
            tape.mark_title(song("on at the connect"));
            feed(&tape, 960_000);
            tape.mark_title(song("second"));
            feed(&tape, 960_000);

            let t0 = Instant::now();
            let at = tape.seek_target(30.0);
            let mut reader = tape.reader(at);
            let mut buffered = 0usize;
            let mut seen = Vec::new();
            for tick in 1..=6000u64 {
                if tick % period as u64 == 0 {
                    tape.append(&bytes(chunk));
                }

                if buffered < 320 {
                    let mut out = vec![0u8; 32 * 1024];
                    buffered += reader.read(&mut out).unwrap();
                }
                buffered -= 320;
                tape.note_audio(0.01);

                let now = t0 + Duration::from_millis(tick * 10);
                let shift = tape.shift_at(now);
                let mark = tape.live_marks_at(now)[0].behind_secs;
                seen.push((shift.behind_secs, shift.window_secs, mark));
            }

            for pair in seen.windows(2) {
                let ((behind, window, mark), (behind_next, window_next, mark_next)) =
                    (pair[0], pair[1]);

                assert!(
                    (behind_next - behind).abs() <= 0.011,
                    "the playhead jumped on a {chunk_secs}s chunk: {behind} to {behind_next}"
                );
                assert!(
                    (0.0..=0.021).contains(&(window_next - window)),
                    "the bar jumped on a {chunk_secs}s chunk: {window} to {window_next}"
                );
                assert!(
                    (0.0..=0.021).contains(&(mark_next - mark)),
                    "the mark jumped on a {chunk_secs}s chunk: {mark} to {mark_next}"
                );
            }

            let settled = seen[3000..].iter().map(|(behind, _, _)| *behind);
            let (lo, hi) = settled.fold((f64::MAX, f64::MIN), |(lo, hi), b| (lo.min(b), hi.max(b)));
            assert!(
                hi - lo < 0.02,
                "the playhead wandered {:.3}s on a {chunk_secs}s chunk",
                hi - lo
            );

            let (behind, _, _) = seen[seen.len() - 1];
            assert!(
                (behind - 30.0).abs() < 1.0 + 1.5 * chunk_secs,
                "still about thirty seconds behind on a {chunk_secs}s chunk: {behind}"
            );
        }
    }

    #[test]
    fn a_smaller_cap_trims_the_window_it_already_holds() {
        let tape = tape(60, 256);
        tape.append(&bytes(1_920_000));
        assert_eq!(tape.inner.lock().unwrap().buf.len(), 1_920_000);

        tape.set_cap_secs(10);

        assert_eq!(tape.cap_secs(), 10);
        assert_eq!(tape.inner.lock().unwrap().buf.len(), 320_000);
        assert_eq!(tape.shift().cap_secs, 10.0);
    }

    #[test]
    fn a_larger_cap_keeps_every_byte_it_already_had() {
        let tape = tape(60, 256);
        tape.append(&bytes(1_920_000));

        tape.set_cap_secs(600);

        assert_eq!(tape.cap_secs(), 600);
        assert_eq!(tape.inner.lock().unwrap().buf.len(), 1_920_000);
        let window = tape.shift().window_secs;
        assert!(
            (window - 60.0).abs() < 0.5,
            "what's held, not the cap: {window}"
        );
        assert_eq!(tape.shift().cap_secs, 600.0);
    }

    #[test]
    fn the_memory_ceiling_cuts_a_window_the_setting_asked_for() {
        let tape = tape(600, 256);
        tape.set_cap_bytes(2_000_000);
        feed(&tape, 19_200_000);

        let held = tape.inner.lock().unwrap().buf.len();
        assert!(
            held <= 2_000_000 + 2_000_000 / TRIM_SLACK,
            "held {held} bytes"
        );
        assert_eq!(tape.cap_secs(), 600, "the setting itself is untouched");
        assert_eq!(tape.shift().cap_secs, 62.5, "and the strip is drawn to it");
    }

    #[test]
    fn the_allocation_stays_inside_the_ceiling() {
        let tape = tape(600, 256);
        feed(&tape, 38_400_000);

        let inner = tape.inner.lock().unwrap();
        let capacity = inner.buf.capacity();
        assert!(inner.buf.len() <= 19_200_000 + 19_200_000 / TRIM_SLACK);
        assert!(capacity < 24_000_000, "allocation of {capacity} bytes");
    }

    #[test]
    fn a_smaller_cap_hands_the_allocation_back() {
        let tape = tape(600, 256);
        feed(&tape, 19_200_000);
        assert!(tape.inner.lock().unwrap().buf.capacity() >= 19_200_000);

        tape.set_cap_secs(60);

        let inner = tape.inner.lock().unwrap();
        assert_eq!(inner.buf.len(), 1_920_000);
        let capacity = inner.buf.capacity();
        assert!(capacity < 4_000_000, "allocation of {capacity} bytes");
    }

    #[test]
    fn the_shift_carries_the_rate_the_window_is_sized_at() {
        let tape = tape(600, 256);
        tape.append(&bytes(64_000));

        assert_eq!(tape.shift().bytes_per_sec, 32_000.0);
    }

    #[test]
    fn the_shift_carries_the_buffer_length_it_was_set_to() {
        let tape = tape(600, 256);
        tape.append(&bytes(64_000));

        let shift = tape.shift();
        assert_eq!(shift.cap_secs, 600.0);
        assert_eq!(shift.window_secs, 2.0, "and what has actually arrived");
    }

    #[test]
    fn the_marks_come_back_as_distances_from_the_edge() {
        let tape = tape(600, 256);
        let song = |name: &str| IcyTitle {
            artist: "Boards of Canada".into(),
            title: name.into(),
        };

        tape.mark_title(song("Telephasic Workshop"));
        tape.append(&bytes(32_000));
        tape.mark_title(song("Roygbiv"));
        tape.append(&bytes(96_000));
        tape.mark_title(song("Olson"));
        tape.append(&bytes(64_000));
        tape.mark_title(song("Rue the Whirl"));
        tape.append(&bytes(32_000));

        let marks = tape.live_marks();
        let seen: Vec<_> = marks
            .iter()
            .map(|mark| (mark.title.as_str(), mark.behind_secs))
            .collect();

        assert_eq!(
            seen,
            vec![("Roygbiv", 6.0), ("Olson", 3.0), ("Rue the Whirl", 1.0)],
            "oldest first, each back from the live edge"
        );
        assert!(marks.iter().all(|mark| mark.artist == "Boards of Canada"));
    }

    #[test]
    fn the_gaps_come_back_on_both_axes() {
        let tape = tape(600, 256);
        let mut reader = tape.reader(0);

        feed(&tape, 64_000);
        let rev = tape.marks_rev();
        tape.splice();
        feed(&tape, 96_000);
        assert!(tape.marks_rev() > rev, "the reconnect changed the set");

        let mut out = vec![0u8; 160_000];
        assert_eq!(reader.read(&mut out).unwrap(), 160_000);
        tape.note_audio(5.0);

        let gaps = tape.live_gaps();
        assert_eq!(gaps.len(), 1, "one connection, one break");
        assert_eq!(
            gaps[0].behind_secs, 3.0,
            "two seconds in, three from the edge"
        );
        assert_eq!(
            gaps[0].heard_ago_secs, 3.0,
            "and three seconds of audio ago"
        );

        feed(&tape, 32_000);
        tape.splice();

        let gaps = tape.live_gaps();
        assert_eq!(gaps.len(), 2, "both still inside the window");
        assert_eq!(
            gaps[1].heard_ago_secs, -1.0,
            "a second of audio still to come"
        );
        assert!(gaps[0].behind_secs > gaps[1].behind_secs, "oldest first");
    }

    #[test]
    fn a_gap_trimmed_off_the_back_stops_being_published() {
        let tape = tape(10, 256);

        feed(&tape, 64_000);
        tape.splice();
        feed(&tape, 64_000);
        assert_eq!(tape.live_gaps().len(), 1, "inside the window");
        let rev = tape.marks_rev();

        feed(&tape, 320_000);
        assert!(tape.live_gaps().is_empty(), "rolled off with the tape");
        assert!(tape.marks_rev() > rev, "and the set said it changed");
    }

    #[test]
    fn a_mark_trimmed_off_the_back_stops_being_published() {
        let tape = tape(10, 256);
        let song = |name: &str| IcyTitle {
            artist: String::new(),
            title: name.into(),
        };

        tape.mark_title(song("tuning in"));
        tape.mark_title(song("first"));
        tape.append(&bytes(160_000));
        tape.mark_title(song("second"));
        assert_eq!(tape.live_marks().len(), 2, "both still inside");
        let rev = tape.marks_rev();

        tape.append(&bytes(320_000));

        let marks = tape.live_marks();
        assert_eq!(marks.len(), 1, "the trimmed one went");
        assert_eq!(marks[0].title, "second");
        assert!(tape.marks_rev() > rev, "and the set said it changed");

        let _reader = tape.reader(0);
        assert!(tape.shift().song_secs.is_some());
    }

    #[test]
    fn the_marks_say_how_far_into_a_song_the_cursor_is() {
        let tape = tape(600, 256);
        let song = |title: &str| IcyTitle {
            artist: String::new(),
            title: title.to_string(),
        };

        tape.mark_title(song("first"));
        tape.append(&bytes(64_000));
        tape.mark_title(song("second"));
        tape.append(&bytes(64_000));

        let shift = tape.shift();
        assert_eq!(shift.song_secs, Some(0.0));
        assert_eq!(shift.song_len_secs, Some(2.0), "mark to mark");

        let mut reader = tape.reader(32_000);
        let shift = tape.shift();
        assert_eq!(shift.song_secs, Some(1.0));
        assert_eq!(shift.song_len_secs, Some(2.0));

        let mut out = vec![0u8; 48_000];
        assert_eq!(reader.read(&mut out).unwrap(), 48_000);
        tape.note_audio(1.5);
        let shift = tape.shift();
        assert_eq!(shift.song_secs, Some(0.5));
        assert_eq!(shift.song_len_secs, None, "the newest song is unfinished");
    }

    #[test]
    fn a_stream_with_no_marks_has_no_song_clock() {
        let tape = tape(600, 256);
        tape.append(&bytes(64_000));

        let shift = tape.shift();
        assert_eq!(shift.song_secs, None);
        assert_eq!(shift.song_len_secs, None);
    }

    #[test]
    fn a_song_trimmed_off_the_back_keeps_its_clock_and_loses_its_length() {
        let tape = tape(10, 256);
        let song = |title: &str| IcyTitle {
            artist: String::new(),
            title: title.to_string(),
        };

        tape.mark_title(song("first"));
        tape.append(&bytes(320_000));
        tape.mark_title(song("second"));
        tape.append(&bytes(64_000));

        let start = tape.inner.lock().unwrap().start;
        assert!(start > 0, "the oldest bytes were dropped");

        let _reader = tape.reader(start + 16_000);
        let shift = tape.shift();
        assert_eq!(
            shift.song_secs,
            Some((start + 16_000) as f64 / 32_000.0),
            "counted from the mark, gone bytes and all"
        );
        assert_eq!(shift.song_len_secs, None, "and no length to claim");
    }

    #[test]
    fn a_stated_rate_is_never_replaced_by_a_measurement() {
        let tape = tape(600, 256);
        let song = |name: &str| IcyTitle {
            artist: String::new(),
            title: name.into(),
        };

        tape.mark_title(song("tuning in"));
        feed(&tape, 320_000);
        tape.mark_title(song("first"));
        feed(&tape, 320_000);

        let mut reader = tape.reader(0);
        let window = tape.shift().window_secs;
        let mark = tape.live_marks()[0].behind_secs;
        assert_eq!(window, 20.0, "twenty seconds at the stated rate");

        for _ in 0..20 {
            let mut out = vec![0u8; 24_000];
            assert_eq!(reader.read(&mut out).unwrap(), 24_000);
            tape.note_audio(1.0);
        }

        assert_eq!(tape.shift().window_secs, window, "the bar didn't move");
        assert_eq!(tape.live_marks()[0].behind_secs, mark, "nor the mark");
        assert_eq!(tape.shift().bytes_per_sec, 32_000.0);
    }

    #[test]
    fn an_unstated_rate_settles_once_and_then_holds() {
        let tape = tape(600, 0);
        feed(&tape, 640_000);

        let mut reader = tape.reader(0);
        let mut seen = vec![tape.shift().window_secs];

        for _ in 0..16 {
            let mut out = vec![0u8; 32_000];
            assert_eq!(reader.read(&mut out).unwrap(), 32_000);
            tape.note_audio(1.0);
            seen.push(tape.shift().window_secs);
        }

        let mut distinct = seen.clone();
        distinct.dedup();
        assert_eq!(
            distinct.len(),
            2,
            "one settle and nothing after it: {seen:?}"
        );

        let settled = *seen.last().expect("samples");
        assert!(
            (settled - 20.0).abs() < 3.0,
            "about twenty seconds of tape at the measured rate: {settled}"
        );
    }

    #[test]
    fn a_seek_outside_the_window_is_refused() {
        let tape = tape(600, 256);
        tape.append(&bytes(1000));

        let mut reader = tape.reader(500);
        assert_eq!(reader.seek(SeekFrom::Start(750)).unwrap(), 750);
        assert!(reader.seek(SeekFrom::Start(2000)).is_err());
        assert!(reader.seek(SeekFrom::End(-10)).is_err());
    }

    #[test]
    fn a_seek_to_live_lands_a_chunk_behind_the_edge() {
        let tape = tape(600, 128);
        tape.set_feed(Feed::Live);
        let bps = tape.inner.lock().unwrap().rate.bytes_per_sec();

        let chunk = bytes(16 * 1024);
        while (tape.inner.lock().unwrap().head() as f64) < bps * 60.0 {
            tape.append(&chunk);
        }
        let head = tape.inner.lock().unwrap().head();

        let at_live = tape.seek_target(0.0);
        let lead = head - at_live;
        let want = (LIVE_EDGE_SNAP_SECS * bps) as u64;
        assert!(
            lead >= want && lead <= want + chunk.len() as u64,
            "lead {lead} vs {want}"
        );

        let back = tape.seek_target(30.0);
        assert!(
            head - back > lead,
            "an asked-for distance is further than the lead"
        );
    }
}
