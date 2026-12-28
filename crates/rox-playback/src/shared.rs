//! The RT callback only ever touches the atomics; the mutexes are decode-thread and UI-thread only.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::OnceLock;
use std::sync::Weak;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64};

use rox_library::locator::Locator;

use crate::download::Buffered;
use crate::failure::{Failure, Refused};
use crate::http::StationInfo;
use crate::icy::IcyTitle;
use crate::output::Rest;
use crate::scratch::Scratch;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamState {
    Opening,
    Live,
    Reconnecting,
    Dropped,
    /// A local file read into memory is waiting on a slow disk.
    Waiting,
}

pub type StreamSink = Arc<dyn Fn(StreamState) + Send + Sync>;

pub fn no_stream() -> StreamSink {
    Arc::new(|_| {})
}

pub type RefusalSink = Arc<dyn Fn(Refused) + Send + Sync>;

pub fn no_refusal() -> RefusalSink {
    Arc::new(|_| {})
}

pub type BufferSink = Arc<dyn Fn(Weak<dyn Buffered>) + Send + Sync>;

pub fn no_buffer() -> BufferSink {
    Arc::new(|_| {})
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shift {
    pub behind_secs: f64,
    pub window_secs: f64,
    pub cap_secs: f64,
    pub bytes_per_sec: f64,
    pub song_secs: Option<f64>,
    pub song_len_secs: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LiveMark {
    pub behind_secs: f64,
    pub artist: String,
    pub title: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LiveGap {
    pub behind_secs: f64,
    pub heard_ago_secs: f64,
}

const NO_SHIFT: u64 = u64::MAX;

fn secs_bits(secs: Option<f64>) -> u64 {
    secs.unwrap_or(f64::NAN).to_bits()
}

fn secs_of(bits: u64) -> Option<f64> {
    let secs = f64::from_bits(bits);

    secs.is_finite().then_some(secs)
}

pub struct Segment {
    pub at_frame: u64,
    pub track: usize,
    pub track_frame: u64,
    /// Track frames to a device frame from here on: the speed it plays at.
    pub speed: f64,
}

#[derive(Clone)]
pub struct QueueEntry {
    pub id: u64,
    pub locator: Locator,
    pub explicit: bool,
    pub idx: usize,
    pub group: Option<u64>,
}

#[derive(Default)]
pub struct QueueSnapshot {
    pub entries: Vec<QueueEntry>,
    pub cursor: usize,
    /// Whether any entry still waits for its track to be found.
    pub placeholders: bool,
    /// Where each pool index plays, since the pump asks several times a tick.
    places: Vec<Option<u32>>,
}

impl QueueSnapshot {
    pub fn new(entries: Vec<QueueEntry>, cursor: usize) -> Self {
        let pool = entries.iter().map(|e| e.idx + 1).max().unwrap_or(0);
        let mut places = vec![None; pool];
        for (at, entry) in entries.iter().enumerate() {
            places[entry.idx].get_or_insert(at as u32);
        }

        QueueSnapshot {
            placeholders: entries
                .iter()
                .any(|e| matches!(e.locator, Locator::Placeholder)),
            entries,
            cursor,
            places,
        }
    }

    /// The first entry that plays the pool's track `idx`.
    pub fn place_of(&self, idx: usize) -> Option<usize> {
        self.places
            .get(idx)
            .copied()
            .flatten()
            .map(|at| at as usize)
    }
}

#[derive(Clone)]
pub struct TrackInfo {
    pub name: String,
    pub duration_secs: Option<f64>,
    pub num_frames: Option<u64>,
    pub sample_rate: u32,
    pub channels: usize,
}

pub struct Shared {
    pub playing: AtomicBool,
    /// How many frames from the front of the ring to play through a pause. None of them count as
    /// consumed, so the position stays at the front and a play starts there. The decode thread
    /// writes this one and the callback the next, so neither loses the other's word.
    pub audition_len: AtomicU64,
    pub audition_at: AtomicU64,
    /// An epoch, not a flag: a flag's clear races the callback and eats the new track's first samples.
    pub flush_seq: AtomicU64,
    pub flush_ack: AtomicU64,
    pub fade_at: AtomicU64,
    pub fade_len: AtomicU64,
    pub fade_back: AtomicBool,
    /// Written b first and read a first, so a reader never pairs a new A with an old B.
    pub ab_a: AtomicU64,
    pub ab_b: AtomicU64,
    pub volume_bits: AtomicU32,
    pub frames_consumed: AtomicU64,
    /// The hand on the record. There from when the output's rate is known.
    pub scratch: OnceLock<Scratch>,
    pub ended: AtomicBool,
    pub device_lost: AtomicBool,
    pub rest: Rest,
    pub interrupt: Arc<AtomicBool>,
    /// Raised for every command. A read-ahead seek waiting on the disk gives way to it and is
    /// owed until the next pass, so nothing queues behind the stall.
    pub yield_seek: Arc<AtomicBool>,
    pub segments: Mutex<Vec<Segment>>,
    pub tracks: Mutex<Vec<Option<TrackInfo>>>,
    pub titles: Mutex<Vec<Option<IcyTitle>>>,
    pub station: Mutex<Vec<Option<StationInfo>>>,
    pub stream: Mutex<Vec<Option<StreamState>>>,
    pub queue: Mutex<Arc<QueueSnapshot>>,
    pub queue_rev: AtomicU64,
    pub title_rev: AtomicU64,
    pub shift_idx: AtomicU64,
    pub shift_behind: AtomicU64,
    pub shift_window: AtomicU64,
    pub shift_cap: AtomicU64,
    pub shift_rate: AtomicU64,
    pub shift_song: AtomicU64,
    pub shift_song_len: AtomicU64,
    pub live_marks: Mutex<Vec<LiveMark>>,
    pub live_gaps: Mutex<Vec<LiveGap>>,
    /// The queue index refused, and what its source answered.
    pub refusal: Mutex<Option<(usize, Refused)>>,
    pub refusal_pending: AtomicBool,
    pub failure: Mutex<Option<Failure>>,
    pub failure_pending: AtomicBool,
    /// Raised when an armed Stop After pauses at a track's end. The engine has already
    /// disarmed itself, and the player clears its own flag on taking this.
    pub stop_fired: AtomicBool,
    pub buffered: Mutex<HashMap<usize, Weak<dyn Buffered>>>,
    pub opening: AtomicU64,
}

impl Shared {
    pub fn new(queue_len: usize) -> Self {
        Shared {
            playing: AtomicBool::new(true),
            audition_len: AtomicU64::new(0),
            audition_at: AtomicU64::new(0),
            flush_seq: AtomicU64::new(0),
            flush_ack: AtomicU64::new(0),
            fade_at: AtomicU64::new(0),
            fade_len: AtomicU64::new(0),
            fade_back: AtomicBool::new(false),
            ab_a: AtomicU64::new(u64::MAX),
            ab_b: AtomicU64::new(0),
            volume_bits: AtomicU32::new(1.0f32.to_bits()),
            frames_consumed: AtomicU64::new(0),
            scratch: OnceLock::new(),
            ended: AtomicBool::new(false),
            device_lost: AtomicBool::new(false),
            rest: Rest::default(),
            interrupt: Arc::new(AtomicBool::new(false)),
            yield_seek: Arc::new(AtomicBool::new(false)),
            segments: Mutex::new(Vec::new()),
            tracks: Mutex::new(vec![None; queue_len]),
            titles: Mutex::new(vec![None; queue_len]),
            station: Mutex::new(vec![None; queue_len]),
            stream: Mutex::new(vec![None; queue_len]),
            queue: Mutex::default(),
            queue_rev: AtomicU64::new(0),
            title_rev: AtomicU64::new(0),
            shift_idx: AtomicU64::new(NO_SHIFT),
            shift_behind: AtomicU64::new(0),
            shift_window: AtomicU64::new(0),
            shift_cap: AtomicU64::new(0),
            shift_rate: AtomicU64::new(0),
            shift_song: AtomicU64::new(secs_bits(None)),
            shift_song_len: AtomicU64::new(secs_bits(None)),
            live_marks: Mutex::new(Vec::new()),
            live_gaps: Mutex::new(Vec::new()),
            refusal: Mutex::new(None),
            refusal_pending: AtomicBool::new(false),
            failure: Mutex::new(None),
            failure_pending: AtomicBool::new(false),
            stop_fired: AtomicBool::new(false),
            buffered: Mutex::new(HashMap::new()),
            opening: AtomicU64::new(u64::MAX),
        }
    }

    pub fn publish_opening(&self, idx: Option<usize>) {
        use std::sync::atomic::Ordering;

        let value = idx.map_or(u64::MAX, |idx| idx as u64);
        if self.opening.swap(value, Ordering::AcqRel) != value {
            self.title_rev.fetch_add(1, Ordering::Release);
        }
    }

    pub fn opening(&self) -> Option<usize> {
        let value = self.opening.load(std::sync::atomic::Ordering::Acquire);
        (value != u64::MAX).then_some(value as usize)
    }

    pub fn publish_buffered(&self, idx: usize, download: Weak<dyn Buffered>) {
        let mut buffered = self.buffered.lock().unwrap();
        buffered.retain(|_, weak| weak.strong_count() > 0);
        buffered.insert(idx, download);
    }

    pub fn buffered(&self, idx: usize) -> Option<Arc<dyn Buffered>> {
        self.buffered.lock().unwrap().get(&idx)?.upgrade()
    }

    pub fn publish_refusal(&self, idx: usize, refused: Refused) {
        *self.refusal.lock().unwrap() = Some((idx, refused));
        self.refusal_pending
            .store(true, std::sync::atomic::Ordering::Release);
    }

    pub fn take_stop_fired(&self) -> bool {
        self.stop_fired
            .swap(false, std::sync::atomic::Ordering::AcqRel)
    }

    pub fn take_refusal(&self) -> Option<(usize, Refused)> {
        if !self
            .refusal_pending
            .swap(false, std::sync::atomic::Ordering::Acquire)
        {
            return None;
        }

        self.refusal.lock().unwrap().take()
    }

    /// The newest wins, as with a refusal: the UI keys its toast, so a run of skips reads as one.
    pub fn publish_failure(&self, failure: Failure) {
        *self.failure.lock().unwrap() = Some(failure);
        self.failure_pending
            .store(true, std::sync::atomic::Ordering::Release);
    }

    pub fn take_failure(&self) -> Option<Failure> {
        if !self
            .failure_pending
            .swap(false, std::sync::atomic::Ordering::Acquire)
        {
            return None;
        }

        self.failure.lock().unwrap().take()
    }

    pub fn publish_title(&self, idx: usize, title: IcyTitle) {
        let mut titles = self.titles.lock().unwrap();
        let Some(slot) = titles.get_mut(idx) else {
            return;
        };
        if slot.as_ref() == Some(&title) {
            return;
        }

        *slot = Some(title);
        drop(titles);

        self.title_rev
            .fetch_add(1, std::sync::atomic::Ordering::Release);
    }

    pub fn live_title(&self, idx: usize) -> Option<IcyTitle> {
        self.titles.lock().unwrap().get(idx).cloned().flatten()
    }

    pub fn publish_station(&self, idx: usize, info: StationInfo) {
        let mut station = self.station.lock().unwrap();
        let Some(slot) = station.get_mut(idx) else {
            return;
        };
        if slot.as_ref() == Some(&info) {
            return;
        }

        *slot = Some(info);
        drop(station);

        self.title_rev
            .fetch_add(1, std::sync::atomic::Ordering::Release);
    }

    pub fn station_info(&self, idx: usize) -> Option<StationInfo> {
        self.station.lock().unwrap().get(idx).cloned().flatten()
    }

    pub fn publish_stream(&self, idx: usize, state: StreamState) {
        let mut stream = self.stream.lock().unwrap();
        let Some(slot) = stream.get_mut(idx) else {
            return;
        };
        if *slot == Some(state) {
            return;
        }

        *slot = Some(state);
        drop(stream);

        self.title_rev
            .fetch_add(1, std::sync::atomic::Ordering::Release);
    }

    /// Only a local track's empty slot takes the waiting state, so a stream's own state stands.
    pub fn publish_waiting(&self, idx: usize, waiting: bool) {
        let mut stream = self.stream.lock().unwrap();
        let Some(slot) = stream.get_mut(idx) else {
            return;
        };

        let next = match (waiting, *slot) {
            (true, None) => Some(StreamState::Waiting),
            (false, Some(StreamState::Waiting)) => None,
            _ => return,
        };
        *slot = next;
        drop(stream);

        self.title_rev
            .fetch_add(1, std::sync::atomic::Ordering::Release);
    }

    pub fn stream_state(&self, idx: usize) -> Option<StreamState> {
        self.stream.lock().unwrap().get(idx).copied().flatten()
    }

    pub fn title_rev(&self) -> u64 {
        self.title_rev.load(std::sync::atomic::Ordering::Acquire)
    }

    /// The index is stored last and read first, so a reader never pairs one entry's numbers with another's.
    pub fn publish_shift(&self, idx: usize, shift: Shift) {
        use std::sync::atomic::Ordering;

        self.shift_behind
            .store(shift.behind_secs.to_bits(), Ordering::Relaxed);
        self.shift_window
            .store(shift.window_secs.to_bits(), Ordering::Relaxed);
        self.shift_cap
            .store(shift.cap_secs.to_bits(), Ordering::Relaxed);
        self.shift_rate
            .store(shift.bytes_per_sec.to_bits(), Ordering::Relaxed);
        self.shift_song
            .store(secs_bits(shift.song_secs), Ordering::Relaxed);
        self.shift_song_len
            .store(secs_bits(shift.song_len_secs), Ordering::Relaxed);
        self.shift_idx.store(idx as u64, Ordering::Release);
    }

    pub fn clear_shift(&self) {
        self.shift_idx
            .store(NO_SHIFT, std::sync::atomic::Ordering::Release);

        let marks = std::mem::take(&mut *self.live_marks.lock().unwrap());
        let gaps = std::mem::take(&mut *self.live_gaps.lock().unwrap());
        if !marks.is_empty() || !gaps.is_empty() {
            self.title_rev
                .fetch_add(1, std::sync::atomic::Ordering::Release);
        }
    }

    pub fn publish_live_marks(&self, marks: Vec<LiveMark>, gaps: Vec<LiveGap>, changed: bool) {
        *self.live_marks.lock().unwrap() = marks;
        *self.live_gaps.lock().unwrap() = gaps;

        if changed {
            self.title_rev
                .fetch_add(1, std::sync::atomic::Ordering::Release);
        }
    }

    pub fn live_marks(&self) -> Vec<LiveMark> {
        self.live_marks.lock().unwrap().clone()
    }

    pub fn live_gaps(&self) -> Vec<LiveGap> {
        self.live_gaps.lock().unwrap().clone()
    }

    pub fn shift(&self, idx: usize) -> Option<Shift> {
        use std::sync::atomic::Ordering;

        if self.shift_idx.load(Ordering::Acquire) != idx as u64 {
            return None;
        }

        Some(Shift {
            behind_secs: f64::from_bits(self.shift_behind.load(Ordering::Relaxed)),
            window_secs: f64::from_bits(self.shift_window.load(Ordering::Relaxed)),
            cap_secs: f64::from_bits(self.shift_cap.load(Ordering::Relaxed)),
            bytes_per_sec: f64::from_bits(self.shift_rate.load(Ordering::Relaxed)),
            song_secs: secs_of(self.shift_song.load(Ordering::Relaxed)),
            song_len_secs: secs_of(self.shift_song_len.load(Ordering::Relaxed)),
        })
    }

    /// Shared, not copied: a queue can hold a whole library, and this is read on every tick.
    pub fn queue_snapshot(&self) -> Arc<QueueSnapshot> {
        self.queue.lock().unwrap().clone()
    }

    pub fn queue_rev(&self) -> u64 {
        self.queue_rev.load(std::sync::atomic::Ordering::Acquire)
    }

    pub fn upcoming_from(&self, audible: Option<usize>) -> Option<(usize, usize)> {
        let queue = self.queue_snapshot();
        if queue.entries.is_empty() {
            return None;
        }
        let at = audible
            .and_then(|idx| queue.place_of(idx))
            .unwrap_or(queue.cursor);
        Some((at, queue.entries.len().saturating_sub(at + 1)))
    }

    pub fn entry_id_at(&self, audible: Option<usize>) -> Option<u64> {
        let queue = self.queue_snapshot();
        let at = audible
            .and_then(|idx| queue.place_of(idx))
            .unwrap_or(queue.cursor);
        queue.entries.get(at).map(|e| e.id)
    }

    pub fn volume(&self) -> f32 {
        f32::from_bits(self.volume_bits.load(std::sync::atomic::Ordering::Relaxed))
    }

    /// Cuts a wait on the network as well as a seek waiting on the disk.
    pub fn interrupt(&self) {
        self.interrupt
            .store(true, std::sync::atomic::Ordering::Relaxed);
        self.command_sent();
    }

    pub fn command_sent(&self) {
        self.yield_seek
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// Whether the output has anything to do: something to play, or a flush to acknowledge.
    pub fn wants_output(&self) -> bool {
        use std::sync::atomic::Ordering;

        let playing = self.playing.load(Ordering::Relaxed) && !self.ended.load(Ordering::Relaxed);
        let auditioning =
            self.audition_at.load(Ordering::Relaxed) < self.audition_len.load(Ordering::Acquire);
        let flushing =
            self.flush_seq.load(Ordering::Acquire) != self.flush_ack.load(Ordering::Acquire);

        playing || auditioning || flushing || self.scratch.get().is_some_and(Scratch::sounding)
    }

    /// Wakes a resting output if there's something for it to do, and says whether it did.
    /// Whatever sets one of the things [`Self::wants_output`] reads calls this after.
    pub fn rouse(&self) -> bool {
        self.rest.rouse(|| self.wants_output())
    }

    pub fn device_lost(&self) -> bool {
        self.device_lost.load(std::sync::atomic::Ordering::Acquire)
    }

    pub fn crossfade(&self) -> Option<(f32, bool)> {
        use std::sync::atomic::Ordering::{Acquire, Relaxed};

        let len = self.fade_len.load(Acquire);
        if len == 0 {
            return None;
        }
        let at = self.fade_at.load(Relaxed);
        let consumed = self.frames_consumed.load(Relaxed);
        let done = consumed.checked_sub(at)?;
        if done >= len {
            return None;
        }
        Some((done as f32 / len as f32, self.fade_back.load(Relaxed)))
    }

    pub fn ab(&self) -> Option<(f64, f64)> {
        let a = self.ab_a.load(std::sync::atomic::Ordering::Acquire);
        if a == u64::MAX {
            return None;
        }
        let b = self.ab_b.load(std::sync::atomic::Ordering::Relaxed);
        Some((f64::from_bits(a), f64::from_bits(b)))
    }

    /// The frame coming out of the speakers. A disc turned back by hand is behind the frames
    /// taken off the ring until it has played its way up to them again.
    pub fn heard_frame(&self) -> u64 {
        let consumed = self
            .frames_consumed
            .load(std::sync::atomic::Ordering::Relaxed);
        let behind = self.scratch.get().map_or(0, Scratch::behind);

        consumed.saturating_add_signed(-behind)
    }

    pub fn position(&self, device_rate: u32) -> Option<(usize, f64)> {
        self.position_at(self.heard_frame(), device_rate)
    }

    /// Track seconds to a played second in what's coming out now. A station's is 1 whatever
    /// speed was asked for.
    pub fn speed(&self) -> f64 {
        let consumed = self.heard_frame();
        let segments = self.segments.lock().unwrap();

        segments
            .iter()
            .rev()
            .find(|s| s.at_frame <= consumed)
            .map_or(1.0, |s| s.speed)
    }

    pub fn position_at(&self, consumed: u64, device_rate: u32) -> Option<(usize, f64)> {
        let segments = self.segments.lock().unwrap();
        let seg = segments.iter().rev().find(|s| s.at_frame <= consumed)?;
        let frame = seg.track_frame as f64 + (consumed - seg.at_frame) as f64 * seg.speed;
        Some((seg.track, frame / device_rate as f64))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::Ordering;

    #[test]
    fn waiting_marks_a_local_slot_and_clears_back_to_nothing() {
        let shared = Shared::new(2);
        shared.publish_waiting(0, true);
        assert_eq!(shared.stream_state(0), Some(StreamState::Waiting));

        shared.publish_waiting(0, false);
        assert_eq!(shared.stream_state(0), None);

        shared.publish_stream(1, StreamState::Reconnecting);
        shared.publish_waiting(1, true);
        shared.publish_waiting(1, false);
        assert_eq!(
            shared.stream_state(1),
            Some(StreamState::Reconnecting),
            "a stream keeps its own state"
        );
    }

    #[test]
    fn a_refusal_is_read_once() {
        let shared = Shared::new(2);
        assert_eq!(shared.take_refusal(), None);

        shared.publish_refusal(1, "the server refused the stream: nope".into());
        assert_eq!(
            shared.take_refusal(),
            Some((1, "the server refused the stream: nope".into()))
        );
        assert_eq!(shared.take_refusal(), None);
    }

    #[test]
    fn the_newest_refusal_wins() {
        let shared = Shared::new(2);
        shared.publish_refusal(0, "first".into());
        shared.publish_refusal(1, "second".into());

        assert_eq!(shared.take_refusal(), Some((1, "second".into())));
    }

    fn push_segment(shared: &Shared, at_frame: u64, track: usize, track_frame: u64) {
        shared.segments.lock().unwrap().push(Segment {
            at_frame,
            track,
            track_frame,
            speed: 1.0,
        });
    }

    #[test]
    fn a_snapshot_places_each_pool_track_at_its_first_entry() {
        let entry = |id, idx, locator| QueueEntry {
            id,
            locator,
            explicit: false,
            idx,
            group: None,
        };
        let local = || Locator::Local(PathBuf::from("t"));

        let queue = QueueSnapshot::new(
            vec![
                entry(0, 3, local()),
                entry(1, 0, local()),
                entry(2, 3, local()),
            ],
            0,
        );
        assert_eq!(queue.place_of(3), Some(0));
        assert_eq!(queue.place_of(0), Some(1));
        assert_eq!(queue.place_of(1), None);
        assert_eq!(queue.place_of(9), None);
        assert!(!queue.placeholders);

        let waiting = QueueSnapshot::new(vec![entry(0, 0, Locator::Placeholder)], 0);
        assert!(waiting.placeholders);
    }

    #[test]
    fn upcoming_counts_from_the_audible_entry() {
        let shared = Shared::new(5);
        *shared.queue.lock().unwrap() = Arc::new(QueueSnapshot::new(
            (0..5)
                .map(|i| QueueEntry {
                    id: i as u64,
                    locator: Locator::Local(PathBuf::from(if i == 3 {
                        "t0".to_string()
                    } else {
                        format!("t{i}")
                    })),
                    explicit: false,
                    idx: i,
                    group: None,
                })
                .collect(),
            1,
        ));
        assert_eq!(shared.upcoming_from(Some(0)), Some((0, 4)));
        assert_eq!(shared.upcoming_from(Some(3)), Some((3, 1)));
        assert_eq!(shared.upcoming_from(Some(4)), Some((4, 0)));
        assert_eq!(shared.upcoming_from(None), Some((1, 3)));
        assert_eq!(shared.upcoming_from(Some(99)), Some((1, 3)));

        assert!(Shared::new(0).upcoming_from(None).is_none());
    }

    #[test]
    fn position_none_before_any_segment() {
        let shared = Shared::new(1);
        assert!(shared.position(48000).is_none());
    }

    #[test]
    fn position_resolves_track_and_seconds() {
        let shared = Shared::new(2);
        push_segment(&shared, 0, 0, 0);
        shared.frames_consumed.store(48000, Ordering::Relaxed);
        assert_eq!(shared.position(48000), Some((0, 1.0)));
    }

    #[test]
    fn position_takes_newest_reached_segment() {
        let shared = Shared::new(3);
        push_segment(&shared, 0, 0, 0);
        push_segment(&shared, 96000, 1, 24000);
        push_segment(&shared, 200000, 2, 0);
        shared
            .frames_consumed
            .store(96000 + 48000, Ordering::Relaxed);
        assert_eq!(shared.position(48000), Some((1, 1.5)));
    }

    #[test]
    fn crossfade_reads_off_the_output_clock() {
        let shared = Shared::new(1);
        assert!(
            shared.crossfade().is_none(),
            "nothing published, nothing to show"
        );
        shared.fade_at.store(48_000, Ordering::Relaxed);
        shared.fade_back.store(true, Ordering::Relaxed);
        shared.fade_len.store(96_000, Ordering::Release);
        assert!(shared.crossfade().is_none());
        shared
            .frames_consumed
            .store(48_000 + 24_000, Ordering::Relaxed);
        let (progress, back) = shared.crossfade().expect("in the window");
        assert!((progress - 0.25).abs() < 1e-6);
        assert!(back, "the skip that started it went backwards");

        shared
            .frames_consumed
            .store(48_000 + 96_000, Ordering::Relaxed);
        assert!(shared.crossfade().is_none());
    }

    #[test]
    fn device_lost_flag_round_trips() {
        let shared = Shared::new(1);
        assert!(!shared.device_lost());
        shared.device_lost.store(true, Ordering::Release);
        assert!(shared.device_lost());
    }
}
