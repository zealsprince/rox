//! Allowed to allocate, lock and block; the RT line is the ring in output.rs. Symphonia 0.6 applies
//! encoder delay and padding as packet trims ([`count_frames`] checks it), except Opus's pre-skip.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::Duration as StdDuration;
use std::time::Instant;

use rox_library::cue::Span;
use rox_library::locator::Locator;
use rox_library::medley::Medley;
use rox_library::peaks::{PeakBin, PeakLanes};
use rtrb::Producer;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error;
use symphonia::core::formats::{FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::units::{Time, TimeBase, Timestamp};

use crate::chain::{Chain, Node};
use crate::codecs::LeadIn;
use crate::failure::{Failure, OpenError, RUN_STOPS_AT, Refused};
use crate::gain;
use crate::http::StationInfo;
use crate::icy::TitleSink;
use crate::latency;
use crate::local::{Ahead, LocalReader, ReadAhead};
use crate::pace::{self, Pace};
use crate::plugin::{Opener, PluginSource, Recovery};
use crate::resample::Resampler;
use crate::scratch::{self, Scratch};
use crate::shared::{
    BufferSink, QueueEntry, QueueSnapshot, RefusalSink, Segment, Shared, StreamSink, StreamState,
    TrackInfo,
};
use crate::tape::Tape;

mod medleys;

pub enum Cmd {
    TogglePause,
    Seek(f64),
    SeekLive(f64),
    /// By this much from where the last seek or step lands, to the frame. One sent before that
    /// has landed counts from its target.
    Step(f64),
    /// Plays this long through a pause and leaves the position where it is.
    Audition(f64),
    Next,
    Prev,
    Volume(f32),
    /// How fast the queue plays. A station stays at 1.
    SetSpeed(f64),
    /// Whether a speed away from 1 leaves the pitch where it was.
    SetKeepPitch(bool),
    /// Semitones on top of what the speed does to the pitch. A station takes it too: it leaves
    /// the length alone.
    SetPitch(f64),
    /// A hand took the disc. The hold itself is read off the shared state: this only wakes
    /// the loop, which may be napping on a full ring.
    Scratch,
    SetLoop(LoopMode),
    SetShuffle(bool),
    ShuffleGroups,
    /// Whether a shuffle keeps medleys together.
    SetKeepMedleys(bool),
    OrderTail(Vec<u64>),
    SetStopAfter(bool),
    SetAbLoop(Option<(f64, f64)>),
    Insert {
        after: Option<u64>,
        locators: Vec<Locator>,
        groups: Vec<Option<u64>>,
        medleys: Vec<Option<Medley>>,
        gains: Vec<gain::ReplayGain>,
        spans: Vec<Option<Span>>,
        explicit: bool,
        and_play: bool,
        /// A separate Seek would either cancel the jump (one flush per drain) or play the head first.
        start_secs: Option<f64>,
        restore: bool,
    },
    Remove {
        id: u64,
    },
    RemoveMany {
        ids: Vec<u64>,
    },
    Move {
        id: u64,
        after: Option<u64>,
    },
    Jump {
        id: u64,
    },
    ChainPush(Box<dyn Node>),
    SetCrossfade {
        secs: f32,
        albums: bool,
    },
    SetLiveBuffer(u32),
    /// Applies from the next track opened.
    SetReadAhead(ReadAhead),
    SetGainRule(gain::GainRule),
    SwapOutput(Producer<f32>),
    /// The library's folders, so a missing file can be told from a missing drive.
    SetRoots(Vec<PathBuf>),
    /// Opens the track playback stopped on, if it's still stopped there.
    Retry,
    Quit,
}

/// Sends a command whose flag the sender already raised. A pass can clear that flag, find the
/// channel still empty and park in an owed seek before the send lands, so the seek flag goes up
/// again after it. Only the seek flag: a late `interrupt` could cut a network wait the command
/// itself started.
pub fn deliver(shared: &Shared, tx: &Sender<Cmd>, cmd: Cmd) {
    let _ = tx.send(cmd);
    shared.command_sent();
}

pub const CROSSFADE_MAX_SECS: f32 = 12.0;

pub const LIVE_IDLE_HANGUP_SECS: u64 = 1800;

const MARKS_REFRESH: StdDuration = StdDuration::from_millis(16);

const IDLE_NAP: StdDuration = StdDuration::from_millis(250);

const MIN_NAP: StdDuration = StdDuration::from_millis(1);

/// How long a flush waits for the output to throw the ring away.
const FLUSH_LIMIT: StdDuration = StdDuration::from_millis(500);
const FLUSH_WAKE_LIMIT: StdDuration = StdDuration::from_secs(2);

const LIVE_BUFFER_MIN_SECS: u32 = 30;

const SEEK_END_MARGIN_SECS: f64 = 0.1;

/// How far back a seek that came down late tries first. It doubles from there.
const LATE_BACK_SECS: f64 = 0.25;

/// How far past the decoder's next read a read-ahead track must be loaded before it decodes.
/// Several packets of any codec here, so a packet never straddles bytes still on the disk.
const GATE_BYTES: u64 = 128 * 1024;

const GATE_NAP: StdDuration = StdDuration::from_millis(10);

/// A held disc is wound back only when there's more than this of its track to bring.
const WIND_LEAST_SECS: f64 = 0.05;
/// How often a waveform waiting on a track's read-ahead looks again.
const LOADED_POLL: StdDuration = StdDuration::from_millis(50);

/// Decode thread only.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum LoopMode {
    #[default]
    Off,
    All,
    One,
}

struct Source {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    origin: String,
    name: String,
    poisoned: bool,
    track_id: u32,
    time_base: Option<TimeBase>,
    device_rate: u32,
    resampler: Resampler,
    scratch: Vec<f32>,
    rg: gain::ReplayGain,
    gain: f32,
    pos_frames: u64,
    total_frames: Option<u64>,
    span: Option<SpanFrames>,
    src_frame: u64,
    opened_at: Option<Instant>,
    tape: Option<Arc<Tape>>,
    live_ext: String,
    ahead: Option<Ahead>,
    /// A seek a command called off while its bytes were on a stalled disk, tried again after.
    owed_seek: Option<f64>,
    /// The file's frame an exact seek landed on. What's decoded before it is dropped.
    start_at: u64,
    /// The chunk behind a seek, decoded before its turn, and whether more follows.
    early: Option<(Vec<f32>, bool)>,
    lead_in: LeadIn,
}

/// The next local track, read into memory on its own thread while this one plays, so the gapless
/// hand-off never waits on the disk.
struct Prefetch {
    idx: usize,
    handle: std::thread::JoinHandle<Prefetched>,
}

enum Prefetched {
    Loaded(Box<crate::local::Loaded>),
    /// The mode doesn't read this file ahead.
    Skipped,
    /// Over what was left of the cap, or the open failed: the open tries again as usual.
    Retry,
}

/// How a local file reaches the decoder.
enum LocalPlan {
    Direct,
    Ahead(Box<crate::local::Loaded>),
    Failed(OpenError),
}

/// Stopped on a track that wouldn't open. What was already ringed plays out first, then the
/// track is held paused, so a play or a retry opens it again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Halt {
    /// By entry id: a queue edit can land before the stop is taken up. A crossfade's failed
    /// open leaves the playing track to finish first.
    Due(u64),
    Draining,
    Held,
}

/// Integer math, so consecutive spans share a frame and splice exactly.
#[derive(Clone, Copy)]
struct SpanFrames {
    start: u64,
    end: Option<u64>,
}

fn ms_frames(ms: u32, rate: u32) -> u64 {
    (ms as u64 * rate as u64) / 1000
}

struct OrderEntry {
    id: u64,
    idx: usize,
    explicit: bool,
}

#[derive(Clone, Copy)]
struct AbLoop {
    track: usize,
    a: u64,
    b: u64,
}

pub const AB_MIN_SECS: f64 = 0.25;

/// Past B it carries on from A, as playback would. Before A it stops at A.
pub fn seek_in_loop(target: f64, a: f64, b: f64) -> f64 {
    let len = b - a;
    if len <= 0.0 || target < a {
        return a;
    }
    if target < b {
        return target;
    }

    a + (target - b) % len
}

pub struct Engine {
    queue: Vec<Locator>,
    groups: Vec<Option<u64>>,
    medleys: Vec<Option<Medley>>,
    keep_medleys: bool,
    gains: Vec<gain::ReplayGain>,
    spans: Vec<Option<Span>>,
    idx: usize,
    order: Vec<OrderEntry>,
    pos: usize,
    start: usize,
    next_id: u64,
    shared: Arc<Shared>,
    producer: Producer<f32>,
    device_rate: u32,
    rx: Receiver<Cmd>,
    woken: Option<Cmd>,
    loop_mode: LoopMode,
    stop_after: bool,
    stop_pending: bool,
    ab: Option<AbLoop>,
    pushed_playable: u64,
    pending: Vec<f32>,
    pending_pos: usize,
    /// The speed asked for, and the stage the mix goes through to play at it.
    speed: f64,
    keep_pitch: bool,
    pitch: f64,
    pace: Pace,
    chain: Chain,
    rule: gain::GainRule,
    fade_secs: f32,
    fade_albums: bool,
    fade: Option<Fade>,
    fade_armed: bool,
    hung_up: Option<u64>,
    /// A seek means this track: it isn't audible until its audio reaches the speakers, and seeking
    /// what is would reopen the one left.
    navigated: Option<usize>,
    live_buffer_secs: u32,
    read_ahead: ReadAhead,
    local_reader: LocalReader,
    read_ahead_cap: u64,
    prefetch: Option<Prefetch>,
    stalled_since: Option<Instant>,
    stall_shown: Option<usize>,
    opener: Option<Opener>,
    marks_rev: u64,
    marks_at: Instant,
    paused_since: Option<Instant>,
    /// A preview asked for in this pass, held until the flush it follows.
    audition: Option<f64>,
    roots: Vec<PathBuf>,
    halt: Option<Halt>,
}

/// What a hand near the oldest frame of the record gets.
enum Wind {
    Now,
    /// Not until the track's download is all in.
    Later,
    Never,
}

struct Fade {
    src: Source,
    buf: Vec<f32>,
    read: usize,
    take: Vec<f32>,
    done: u64,
    len: u64,
    ended: bool,
}

struct Wound {
    src: Source,
    at: u64,
    short: i64,
}

#[derive(Default)]
pub struct StartQueue {
    pub locators: Vec<Locator>,
    pub start: usize,
    /// Everything else plays after `start`, the entries before it included.
    pub leads: bool,
    pub explicit: Vec<bool>,
    pub groups: Vec<Option<u64>>,
    pub medleys: Vec<Option<Medley>>,
    pub keep_medleys: bool,
    /// The rest of the medley `start` is in plays after it, wherever it was listed.
    pub gathers: bool,
    pub gains: Vec<gain::ReplayGain>,
    pub spans: Vec<Option<Span>>,
    pub live_buffer_secs: u32,
    pub read_ahead: ReadAhead,
    pub opener: Option<Opener>,
    pub roots: Vec<PathBuf>,
}

impl Engine {
    pub fn new(
        queue: StartQueue,
        shared: Arc<Shared>,
        producer: Producer<f32>,
        device_rate: u32,
        rx: Receiver<Cmd>,
    ) -> Self {
        // Before any audio, so the record of what played has no hole at its start.
        shared.scratch.get_or_init(|| Scratch::new(device_rate));

        let StartQueue {
            locators: queue,
            start,
            leads,
            explicit,
            groups,
            medleys,
            keep_medleys,
            gathers,
            gains,
            spans,
            live_buffer_secs,
            read_ahead,
            opener,
            roots,
        } = queue;

        let mut start = start.min(queue.len().saturating_sub(1));
        let mut order: Vec<OrderEntry> = (0..queue.len())
            .map(|idx| OrderEntry {
                id: idx as u64,
                idx,
                explicit: explicit.get(idx).copied().unwrap_or(false),
            })
            .collect();
        if leads && !order.is_empty() {
            order[..=start].rotate_right(1);
            start = 0;
        }

        let mut medleys = medleys;
        medleys.resize(queue.len(), None);
        if gathers && !order.is_empty() {
            start = medleys::gather_start(&mut order, start, &medleys);
        }

        let mut groups = groups;
        groups.resize(queue.len(), None);
        let mut gains = gains;
        gains.resize(queue.len(), gain::ReplayGain::default());
        let mut spans = spans;
        spans.resize(queue.len(), None);
        Engine {
            order,
            groups,
            medleys,
            keep_medleys,
            gains,
            spans,
            pos: 0,
            start,
            next_id: queue.len() as u64,
            queue,
            idx: 0,
            shared,
            producer,
            device_rate,
            rx,
            woken: None,
            loop_mode: LoopMode::default(),
            stop_after: false,
            stop_pending: false,
            ab: None,
            pushed_playable: 0,
            pending: Vec::new(),
            pending_pos: 0,
            speed: 1.0,
            keep_pitch: false,
            pitch: 0.0,
            pace: Pace::new(device_rate),
            chain: Chain::new(),
            rule: gain::GainRule::default(),
            fade_secs: 0.0,
            fade_albums: false,
            fade: None,
            fade_armed: false,
            hung_up: None,
            navigated: None,
            live_buffer_secs: live_buffer_secs.max(LIVE_BUFFER_MIN_SECS),
            read_ahead,
            local_reader: crate::local::local_reader(),
            read_ahead_cap: crate::memory::read_ahead_cap(),
            prefetch: None,
            stalled_since: None,
            stall_shown: None,
            opener,
            marks_rev: 0,
            marks_at: Instant::now(),
            paused_since: None,
            audition: None,
            roots,
            halt: None,
        }
    }

    fn cancel_audition(&mut self) {
        self.audition = None;
        self.shared.audition_len.store(0, Ordering::Relaxed);
    }

    fn start_audition(&self, secs: f64) {
        let frames = (secs.max(0.0) * self.device_rate as f64).round() as u64;
        let most = (self.producer.buffer().capacity() / 2) as u64;

        self.shared.audition_at.store(0, Ordering::Relaxed);
        self.shared
            .audition_len
            .store(frames.clamp(1, most.max(1)), Ordering::Release);
    }

    /// With nothing left to decode a preview ends where the ring does. One left waiting would
    /// play the head of whatever is queued next.
    fn clip_audition(&self) {
        let ringed = (self.producer.buffer().capacity() - self.producer.slots()) / 2;
        self.shared
            .audition_len
            .fetch_min(ringed as u64, Ordering::Relaxed);
    }

    /// Room for the whole of a running preview, which plays without making any.
    fn audition_room(&self) -> usize {
        let len = self.shared.audition_len.load(Ordering::Relaxed) as usize;
        let ringed = self.producer.buffer().capacity() - self.producer.slots();

        (len * 2).saturating_sub(ringed)
    }

    pub fn run(mut self) {
        // The chain learns the rate before any sample; it resets on flushes, never at the gapless boundary.
        self.chain.reset(self.device_rate);
        self.publish_queue();
        let mut source = self.open_start();

        loop {
            // Clear before the drain, not after: the sender stores before it sends, so a clear after could
            // swallow a flag whose command is still queued.
            self.shared.interrupt.store(false, Ordering::Relaxed);
            self.shared.yield_seek.store(false, Ordering::Relaxed);

            let mut flush_to: Option<FlushAction> = None;
            // Running target, so two Nexts in one drain advance twice. Held as an entry id: a queue edit later
            // in the same drain shifts positions.
            let mut nav: Option<u64> = None;

            let mut nav_back = false;

            let mut nav_at: Option<f64> = None;

            let mut reopen_runahead = false;

            let mut resume = false;
            while let Some(cmd) = self.next_cmd() {
                match cmd {
                    Cmd::TogglePause => {
                        self.cancel_audition();
                        if source.is_none() && self.shared.ended.load(Ordering::Relaxed) {
                            self.shared.playing.store(true, Ordering::Relaxed);
                            nav = self.id_at(self.audible_pos());
                            flush_to = None;
                        } else if source.is_none() && self.hung_up.is_some() {
                            source = self.rejoin();
                        } else if source.is_none()
                            && self.halted()
                            && !self.shared.playing.load(Ordering::Relaxed)
                        {
                            source = self.retry_halt();
                        } else {
                            let now = self.shared.playing.load(Ordering::Relaxed);
                            self.shared.playing.store(!now, Ordering::Relaxed);
                        }
                    }
                    Cmd::Audition(secs) => self.audition = Some(secs),
                    Cmd::SetSpeed(speed) => self.speed = pace::clamp_speed(speed),
                    Cmd::SetKeepPitch(keep) => self.keep_pitch = keep,
                    Cmd::SetPitch(semitones) => self.pitch = pace::clamp_pitch(semitones),
                    Cmd::Scratch => self.cancel_audition(),
                    Cmd::Volume(v) => {
                        let v = v.clamp(0.0, 2.0);
                        self.shared
                            .volume_bits
                            .store(v.to_bits(), Ordering::Relaxed);
                    }
                    Cmd::Seek(secs) => {
                        self.cancel_audition();
                        // Dropped for a station: symphonia would scan forward past the live edge. Dropped here, not at the
                        // flush, since an empty flush still cuts the ring and ends the hung-up state.
                        flush_to = (!self.live_at(self.audible_pos()))
                            .then_some(FlushAction::Seek(secs.max(0.0)));
                        nav = None;
                        nav_at = None;
                    }
                    Cmd::Step(by) => {
                        self.cancel_audition();

                        let from = match flush_to {
                            Some(FlushAction::Seek(secs)) => Some(secs),
                            _ => self.step_from(source.as_ref()),
                        };
                        if let Some(from) = from.filter(|_| !self.live_at(self.audible_pos())) {
                            let target = match self.shared.ab() {
                                Some((a, b)) => seek_in_loop(from + by, a, b),
                                None => (from + by).max(0.0),
                            };
                            flush_to = Some(FlushAction::Seek(target));
                            nav = None;
                            nav_at = None;
                        }
                    }
                    Cmd::SeekLive(behind) => {
                        self.cancel_audition();
                        flush_to = Some(FlushAction::SeekLive(behind.max(0.0)));
                        nav = None;
                        nav_at = None;
                    }
                    Cmd::Next => {
                        self.cancel_audition();
                        // Off the audible track, not the decode cursor, which may already be a track ahead: Next would skip two.
                        let from = self.nav_from(nav);
                        if from + 1 < self.order.len() {
                            nav = self.id_at(from + 1);
                        } else if self.loop_mode == LoopMode::All && !self.order.is_empty() {
                            nav = self.id_at(0);
                        }
                        nav_back = false;
                        nav_at = None;
                        flush_to = None;
                    }
                    Cmd::Prev => {
                        self.cancel_audition();
                        let from = self.nav_from(nav);
                        let target = if from == 0 && self.loop_mode == LoopMode::All {
                            self.order.len().saturating_sub(1)
                        } else {
                            from.saturating_sub(1)
                        };
                        nav = self.id_at(target);
                        nav_back = true;
                        nav_at = None;
                        flush_to = None;
                    }
                    Cmd::SetLoop(mode) => {
                        self.loop_mode = mode;

                        if source.is_none() && !self.halted() {
                            nav = match mode {
                                LoopMode::One => self.id_at(self.pos),
                                LoopMode::All => self.id_at(0),
                                _ => None,
                            };
                        }
                    }
                    Cmd::SetShuffle(on) => reopen_runahead |= self.set_shuffle(on),
                    Cmd::ShuffleGroups => reopen_runahead |= self.shuffle_groups(),
                    Cmd::SetKeepMedleys(on) => self.keep_medleys = on,
                    Cmd::OrderTail(ids) => reopen_runahead |= self.order_tail(&ids),
                    Cmd::SetStopAfter(on) => self.stop_after = on,
                    Cmd::SetAbLoop(marks) => {
                        self.ab = None;
                        match marks {
                            Some((a, b)) if b - a >= AB_MIN_SECS => {
                                source = self.seek_to(source.take(), a.max(0.0));

                                let rate = self.device_rate as f64;
                                let b = (b * rate).round() as u64;
                                let floor = (AB_MIN_SECS * rate) as u64;
                                if let Some(src) = source.as_ref()
                                    && src.pos_frames + floor <= b
                                {
                                    self.ab = Some(AbLoop {
                                        track: self.idx,
                                        a: src.pos_frames,
                                        b,
                                    });
                                }
                            }
                            _ => {}
                        }
                        self.publish_ab();
                    }
                    Cmd::Insert {
                        after,
                        locators,
                        groups,
                        medleys,
                        gains,
                        spans,
                        explicit,
                        and_play,
                        start_secs,
                        restore,
                    } => {
                        self.medleys.extend(medleys);
                        let at = self.insert(after, locators, groups, gains, spans, explicit);

                        let ended = source.is_none() && self.hung_up.is_none() && !self.halted();
                        let played_out = ended && self.ring_drained();
                        if and_play || (ended && !(restore && played_out)) {
                            nav = at.and_then(|p| self.id_at(p));
                            nav_at = start_secs.filter(|_| and_play);
                        }

                        resume |= and_play;
                    }
                    Cmd::Remove { id } => reopen_runahead |= self.remove(id),
                    Cmd::RemoveMany { ids } => reopen_runahead |= self.remove_many(&ids),
                    Cmd::Move { id, after } => self.move_entry(id, after),
                    Cmd::Jump { id } => {
                        self.cancel_audition();
                        // Picking an entry plays it, paused or not.
                        if self.find(id).is_some() {
                            nav = Some(id);
                            resume = true;
                        }
                        nav_at = None;
                        flush_to = None;
                    }
                    Cmd::ChainPush(node) => self.chain.push(node),
                    Cmd::SetCrossfade { secs, albums } => {
                        self.fade_secs = crossfade_secs(secs);
                        self.fade_albums = albums;
                    }
                    Cmd::SetLiveBuffer(secs) => {
                        let secs = secs.max(LIVE_BUFFER_MIN_SECS);
                        self.live_buffer_secs = secs;

                        if let Some(tape) = source.as_ref().and_then(|src| src.tape.as_ref()) {
                            tape.set_cap_secs(secs);
                        }
                    }
                    Cmd::SetReadAhead(mode) => {
                        self.read_ahead = mode;
                        self.prefetch = None;
                    }
                    Cmd::SetGainRule(rule) => {
                        self.rule = rule;

                        if let Some(src) = source.as_mut() {
                            src.relevel(&rule);
                        }
                        if let Some(fade) = self.fade.as_mut() {
                            fade.src.relevel(&rule);
                        }
                    }
                    Cmd::SwapOutput(producer) => {
                        source = self.swap_output(producer, source.take());
                    }
                    Cmd::SetRoots(roots) => self.roots = roots,
                    Cmd::Retry => {
                        if source.is_none() && self.halted() {
                            source = self.retry_halt();
                        }
                    }
                    Cmd::Quit => return,
                }
            }
            if let Some(p) = nav.and_then(|id| self.find(id)) {
                flush_to = Some(FlushAction::Track {
                    pos: p,
                    back: nav_back,
                    at: nav_at,
                });
            }

            // A flush is the audible hole, so everything possible happens before the cut and only arithmetic after.
            let flushed = flush_to.is_some();
            if let Some(action) = flush_to {
                if !matches!(action, FlushAction::SeekLive(_)) {
                    self.hung_up = None;
                    self.halt = None;
                }
                match action {
                    FlushAction::Track { pos, back, at } => {
                        self.clear_ab();
                        source = self.skip_to(source.take(), pos, back, at);
                    }
                    FlushAction::Seek(secs) => {
                        source = self.seek_to(source.take(), secs);
                    }
                    FlushAction::SeekLive(behind) => {
                        source = self.seek_live_to(source.take(), behind);
                    }
                }
            }

            // Pay the owed resume after the flush: on a station the open is a network round trip, and resuming
            // early would play the paused ring's leftovers out of nowhere first.
            if resume {
                self.shared.playing.store(true, Ordering::Relaxed);
            }

            // After the flush, or it would start on what the flush is about to throw away.
            if let Some(secs) = self.audition.take()
                && source.is_some()
                && !self.shared.playing.load(Ordering::Relaxed)
            {
                self.start_audition(secs);
            }

            self.shared.rouse();

            if flushed {
                continue;
            }

            if let Some(secs) = source.as_ref().and_then(|src| src.owed_seek) {
                source = self.seek_to(source.take(), secs);
                if source.as_ref().is_some_and(|src| src.owed_seek.is_some()) {
                    self.nap(GATE_NAP);
                }
                continue;
            }

            // Stale runahead already in the ring still plays: cutting the audible track mid-note would be worse.
            // Never while hung up, which would reconnect under a pause.
            if reopen_runahead && self.hung_up.is_none() && !self.halted() {
                let next = self.audible_pos() + 1;
                self.pending.clear();
                self.pending_pos = 0;
                source = if next < self.order.len() {
                    self.open_at(next)
                } else if self.loop_mode == LoopMode::All && !self.order.is_empty() {
                    self.open_at(0)
                } else {
                    None
                };
                continue;
            }

            source = self.idle_hangup(source);
            source = self.follow_tape(source);

            if let Some((low, track, secs)) = self.wind_due(source.is_some()) {
                source = self.wind_back(source.take(), low, track, secs);
                continue;
            }

            // A hand on the disc takes frames many times faster than playing does, forward or
            // through a wind, so the ring is filled deep and topped up as soon as there's room.
            let held = self.shared.scratch.get().is_some_and(Scratch::held);

            let capacity = self.producer.buffer().capacity();
            let deep = held || self.fills_deep(source.as_ref());
            let room = latency::push_room(capacity, self.producer.slots(), self.device_rate, deep)
                .max(self.audition_room());
            let stop = self.pending.len().min(self.pending_pos + room);

            if let Ok(chunk) = self.producer.write_chunk_uninit(stop - self.pending_pos) {
                self.pending_pos +=
                    chunk.fill_from_iter(self.pending[self.pending_pos..stop].iter().copied());
            }
            if self.pending_pos < self.pending.len() {
                let live = source.as_ref().is_some_and(|src| src.tape.is_some());

                let nap = match held {
                    true => MIN_NAP,
                    false => self.ring_nap(live),
                };
                self.nap(nap);
                continue;
            }
            self.pushed_playable += (self.pending.len() / 2) as u64;
            self.pending.clear();
            self.pending_pos = 0;

            self.tend_prefetch(source.as_ref());

            if self.fade_due(source.as_ref()) {
                source = self.start_boundary_fade(source.take());
            }

            self.keep_pace(source.as_ref());
            if source.is_none() && self.pace.owes() {
                self.pace.finish(&mut self.pending);
                self.chain.process(&mut self.pending);
                crate::broadcast::feed(&self.pending, self.device_rate);
                continue;
            }

            if source.is_none() {
                self.clip_audition();
            }

            match source.as_mut() {
                Some(src) => {
                    // A read past the loaded bytes would block this thread, and with it every
                    // command, for as long as the disk stalls.
                    let fading_open = self.fade.as_ref().is_none_or(|f| f.src.gate_open());
                    if !src.gate_open() || !fading_open {
                        self.note_stall(true);
                        self.nap(GATE_NAP);
                        continue;
                    }
                    self.note_stall(false);

                    let device_rate = self.device_rate;
                    let mut more = src.next_chunk(device_rate, &mut self.pending);

                    if let Some(ab) = self.ab.filter(|ab| ab.track == self.idx)
                        && let Some(landed) = src.wrap_ab(ab.a, ab.b, !more, &mut self.pending)
                    {
                        let at = (self.pending.len() / 2) as u64;
                        self.register_segment_after(landed, at);
                        more = true;
                    }

                    self.mix_fade();
                    // Before the chain, so an EQ shapes what's heard at any speed.
                    self.pace.run(&mut self.pending);
                    // The chain is the last step before the ring, so its output rides flushes and the gapless boundary like any sample.
                    self.chain.process(&mut self.pending);

                    crate::broadcast::feed(&self.pending, device_rate);
                    if !more {
                        self.close_fade_fast();
                        // EOF: swap the decoder under the live stream. No flush; this is the gapless boundary.
                        source = if self.stop_after {
                            self.stop_pending = true;
                            None
                        } else if matches!(self.halt, Some(Halt::Due(_))) {
                            None
                        } else {
                            self.next_pos().and_then(|p| self.open_at(p))
                        };
                    }
                }

                None if self.hung_up.is_some() => {
                    self.nap(IDLE_NAP);
                }

                None if self.halt.is_some() => {
                    self.drop_fade();
                    self.settle_halt();

                    match self.halt {
                        Some(Halt::Held) => self.nap(IDLE_NAP),
                        Some(_) if self.ring_drained() => self.hold_halt(),
                        Some(_) => {
                            let nap = self.ring_nap(false);
                            self.nap(nap);
                        }
                        // Its entry was removed: the next pass ends the queue as usual.
                        None => {}
                    }
                }

                None => {
                    self.drop_fade();

                    if self.ring_drained() {
                        if self.stop_pending {
                            // With nothing to cue this falls through to ended, still paused.
                            if let Some(p) = self.land_stop() {
                                source = self.open_at(p);
                                if source.is_some() {
                                    continue;
                                }
                            }
                        }
                        self.shared.ended.store(true, Ordering::Relaxed);
                        self.nap(IDLE_NAP);
                    } else {
                        let nap = self.ring_nap(false);
                        self.nap(nap);
                    }
                }
            }
        }
    }

    fn next_cmd(&mut self) -> Option<Cmd> {
        self.woken.take().or_else(|| self.rx.try_recv().ok())
    }

    fn nap(&mut self, for_: StdDuration) {
        match self.rx.recv_timeout(for_) {
            Ok(cmd) => self.woken = Some(cmd),
            Err(RecvTimeoutError::Timeout) => {}

            Err(RecvTimeoutError::Disconnected) => std::thread::sleep(for_),
        }
    }

    /// Only a track read into memory, playing or fading, gets the deeper ring. Everything else
    /// buffers the half second it always has.
    fn fills_deep(&self, source: Option<&Source>) -> bool {
        let ahead = |src: &Source| src.ahead.is_some();

        source.is_some_and(ahead) || self.fade.as_ref().is_some_and(|f| ahead(&f.src))
    }

    fn ring_nap(&self, live: bool) -> StdDuration {
        let ringed = self.producer.buffer().capacity() - self.producer.slots();
        ring_nap(ringed, self.device_rate, latency::held(), live)
    }

    fn open_start(&mut self) -> Option<Source> {
        let paused = !self.shared.playing.load(Ordering::Relaxed);
        if !paused || !self.live_at(self.start) {
            self.shared
                .publish_opening(self.order.get(self.start).map(|e| e.idx));
            let source = self.open_at(self.start);
            self.shared.publish_opening(None);

            return source;
        }

        self.pos = self.start;
        self.idx = self.order[self.start].idx;
        self.hung_up = Some(0);

        self.register_segment(0.0);

        None
    }

    fn open_at(&mut self, p: usize) -> Option<Source> {
        self.open_at_from(p, 0)
    }

    /// Only a crossfade passes nonzero: the clock, track-change notification and MPRIS flip at the fade's midpoint.
    fn open_at_from(&mut self, p: usize, after: u64) -> Option<Source> {
        let (src, at, info) = self.open_file_at(p)?;
        self.adopt(at, info, 0, after);
        Some(src)
    }

    fn open_file_at(&mut self, mut p: usize) -> Option<(Source, usize, TrackInfo)> {
        // A fresh open decides for itself whether to stop again.
        if matches!(self.halt, Some(Halt::Due(_))) {
            self.halt = None;
        }

        let mut unreadable = 0;

        while p < self.order.len() {
            let i = self.order[p].idx;

            if matches!(self.queue[i], Locator::Placeholder) {
                p += 1;
                continue;
            }

            let shared = Arc::clone(&self.shared);
            let on_title: TitleSink = Arc::new(move |title| shared.publish_title(i, title));

            let shared = Arc::clone(&self.shared);
            let on_stream: StreamSink = Arc::new(move |state| shared.publish_stream(i, state));

            let shared = Arc::clone(&self.shared);
            let on_refusal: RefusalSink =
                Arc::new(move |refused| shared.publish_refusal(i, refused));

            let shared = Arc::clone(&self.shared);
            let on_buffer: BufferSink =
                Arc::new(move |download| shared.publish_buffered(i, download));

            let streamed = !matches!(self.queue[i], Locator::Local(_));
            if streamed {
                self.shared.publish_stream(i, StreamState::Opening);
            }

            let local = self.local_plan(i);

            match Source::open_titled(
                &self.queue[i],
                local,
                self.device_rate,
                self.spans[i],
                on_title,
                on_stream,
                on_refusal,
                on_buffer,
                Arc::clone(&self.shared.interrupt),
                self.live_buffer_secs,
                self.opener.as_ref(),
            ) {
                Ok((mut src, info, station)) => {
                    if streamed {
                        self.shared.publish_stream(i, StreamState::Live);
                    }

                    if let Some(station) = station.filter(|s| !s.is_empty()) {
                        self.shared.publish_station(i, station);
                    }

                    src.level(self.gains[i], &self.rule);
                    return Some((src, p, info));
                }
                Err(e) if streamed => {
                    self.shared.publish_stream(i, StreamState::Dropped);

                    log::warn!("skipping {}: {e}", logged(&self.queue[i]));

                    self.shared.publish_refusal(
                        i,
                        Refused {
                            message: e.detail,
                            link: e.link,
                        },
                    );
                    p += 1;
                }

                Err(e) => {
                    unreadable += 1;
                    if self.refuse_local(p, i, e, unreadable) {
                        return None;
                    }

                    p += 1;
                }
            }
        }

        None
    }

    /// Says why a local track wouldn't open, and whether playback stops on it: when its library
    /// folder is gone, every track after it would fail the same way, and a run of unreadable
    /// tracks is likely to go on.
    fn refuse_local(&mut self, p: usize, i: usize, e: OpenError, run: usize) -> bool {
        let track = self.queue[i].label();

        let gone = e
            .why
            .asks_after_the_folder()
            .then(|| self.unreachable_root(i))
            .flatten();
        if let Some(root) = gone {
            log::warn!(
                "{} can't be reached, stopping on {track}: {e}",
                root.display()
            );
            self.shared.publish_failure(Failure::Folder { root, track });
            self.halt = self.id_at(p).map(Halt::Due);

            return true;
        }

        if run >= RUN_STOPS_AT {
            log::warn!("stopping on {track} after {run} unreadable tracks in a row: {e}");
            self.shared.publish_failure(Failure::Run {
                count: run,
                track,
                why: e.why,
            });
            self.halt = self.id_at(p).map(Halt::Due);

            return true;
        }

        log::warn!("skipping {track}: {e}");
        self.shared
            .publish_failure(Failure::Skipped { track, why: e.why });

        false
    }

    /// The library folder holding this track, when it's missing or empty. An unmounted drive
    /// leaves an empty mount point; a dropped one leaves nothing at all. One directory entry
    /// read, on the decode thread.
    fn unreachable_root(&self, i: usize) -> Option<PathBuf> {
        let Locator::Local(path) = &self.queue[i] else {
            return None;
        };

        let root = self
            .roots
            .iter()
            .filter(|root| path.starts_with(root))
            .max_by_key(|root| root.as_os_str().len())?;

        (!rox_library::scanner::root_present(root)).then(|| root.clone())
    }

    /// Takes up a stop an open asked for, once nothing is left decoding.
    fn settle_halt(&mut self) {
        let Some(Halt::Due(id)) = self.halt else {
            return;
        };

        let Some(p) = self.find(id) else {
            self.halt = None;
            return;
        };

        self.pos = p;
        self.idx = self.order[p].idx;
        self.halt = Some(Halt::Draining);
        self.shared.ended.store(false, Ordering::Relaxed);
    }

    fn hold_halt(&mut self) {
        self.halt = Some(Halt::Held);
        self.shared.playing.store(false, Ordering::Relaxed);
        self.register_segment(0.0);
    }

    fn retry_halt(&mut self) -> Option<Source> {
        self.halt = None;
        self.shared.playing.store(true, Ordering::Relaxed);
        self.shared.ended.store(false, Ordering::Relaxed);

        self.shared
            .publish_opening(self.order.get(self.pos).map(|e| e.idx));
        let source = self.open_at(self.pos);
        self.shared.publish_opening(None);

        source
    }

    fn halted(&self) -> bool {
        matches!(self.halt, Some(Halt::Draining | Halt::Held))
    }

    fn local_plan(&mut self, i: usize) -> LocalPlan {
        let Locator::Local(path) = &self.queue[i] else {
            return LocalPlan::Direct;
        };

        if let Some(prefetch) = self.prefetch.take().filter(|p| p.idx == i) {
            match prefetch.handle.join() {
                Ok(Prefetched::Loaded(loaded)) => return LocalPlan::Ahead(loaded),
                Ok(Prefetched::Skipped) => return LocalPlan::Direct,
                Ok(Prefetched::Retry) | Err(_) => {}
            }
        }

        if !self.read_ahead.applies(path) {
            return LocalPlan::Direct;
        }

        let loaded = crate::local::load(
            path,
            self.read_ahead_cap,
            &self.local_reader,
            Arc::clone(&self.shared.yield_seek),
            self.on_wait(i),
        );

        match loaded {
            Ok(Some(loaded)) => LocalPlan::Ahead(Box::new(loaded)),
            Ok(None) => LocalPlan::Direct,
            Err(e) => LocalPlan::Failed(OpenError::io(e)),
        }
    }

    fn note_stall(&mut self, stalled: bool) {
        if !stalled {
            self.stalled_since = None;
            if let Some(idx) = self.stall_shown.take() {
                self.shared.publish_waiting(idx, false);
            }

            return;
        }

        let since = *self.stalled_since.get_or_insert_with(Instant::now);
        if since.elapsed() >= crate::download::WAIT_SHOWN {
            self.shared.publish_waiting(self.idx, true);
            self.stall_shown = Some(self.idx);
        }
    }

    fn on_wait(&self, i: usize) -> Arc<dyn Fn(bool) + Send + Sync> {
        let shared = Arc::clone(&self.shared);
        Arc::new(move |waiting| shared.publish_waiting(i, waiting))
    }

    /// Starts the next track's read-ahead once this one is all in memory, and drops one the queue
    /// has moved away from.
    fn tend_prefetch(&mut self, source: Option<&Source>) {
        // A fading track still holds its bytes, so it counts against the cap with the playing one.
        let fading = self
            .fade
            .as_ref()
            .and_then(|fade| fade.src.ahead.as_ref())
            .map_or(0, |ahead| ahead.length);

        let budget = source
            .and_then(|src| src.ahead.as_ref())
            .filter(|ahead| ahead.buffered.complete())
            .map(|ahead| {
                self.read_ahead_cap
                    .saturating_sub(ahead.length)
                    .saturating_sub(fading)
            });

        let next = self
            .next_pos()
            .map(|p| self.order[p].idx)
            .filter(|i| *i != self.idx);

        let target = match (budget, next) {
            (Some(budget), Some(i)) if self.read_ahead != ReadAhead::Never => {
                match &self.queue[i] {
                    Locator::Local(path) => Some((i, path.clone(), budget)),
                    _ => None,
                }
            }
            _ => None,
        };

        let Some((i, path, budget)) = target else {
            self.prefetch = None;
            return;
        };
        if self.prefetch.as_ref().is_some_and(|p| p.idx == i) {
            return;
        }

        let mode = self.read_ahead;
        let reader = Arc::clone(&self.local_reader);
        let yield_seek = Arc::clone(&self.shared.yield_seek);
        let on_wait = self.on_wait(i);

        let spawned = std::thread::Builder::new()
            .name("prefetch".into())
            .spawn(move || {
                if !mode.applies(&path) {
                    return Prefetched::Skipped;
                }

                match crate::local::load(&path, budget, &reader, yield_seek, on_wait) {
                    Ok(Some(loaded)) => Prefetched::Loaded(Box::new(loaded)),
                    Ok(None) | Err(_) => Prefetched::Retry,
                }
            });

        self.prefetch = spawned.ok().map(|handle| Prefetch { idx: i, handle });
    }

    fn adopt(&mut self, p: usize, info: TrackInfo, start: u64, after: u64) {
        let i = self.order[p].idx;

        self.navigated = None;
        self.pos = p;
        self.idx = i;
        self.fade_armed = false;
        self.shared.tracks.lock().unwrap()[i] = Some(info);
        let at_frame = self.pushed_playable + self.pace.lead(after);
        let consumed = self.shared.frames_consumed.load(Ordering::Relaxed);
        let mut segments = self.shared.segments.lock().unwrap();
        segments.push(Segment {
            at_frame,
            track: i,
            track_frame: start + after,
            speed: self.pace.speed(),
        });
        prune_segments(&mut segments, self.kept_from(consumed));
    }

    fn live_at(&self, p: usize) -> bool {
        self.order.get(p).is_some_and(|e| self.queue[e.idx].live())
    }

    fn seek_live_to(&mut self, source: Option<Source>, behind: f64) -> Option<Source> {
        let src = source?;
        let Some(tape) = src.tape.clone().filter(|_| self.pos == self.audible_pos()) else {
            return Some(src);
        };

        let was = tape.cursor();
        let at = tape.seek_target(behind);
        let hint = match src.live_ext.is_empty() {
            true => self.live_hint(self.idx),
            false => src.live_ext.clone(),
        };
        let (mut fresh, info) = match src.reopen_live(at, &hint) {
            Ok(rebuilt) => rebuilt,

            Err(e) => {
                log::warn!("live seek to {behind:.1}s behind failed: {e}");
                tape.restore_cursor(was);

                return Some(src);
            }
        };
        fresh.level(self.gains[self.idx], &self.rule);

        let elapsed = self.elapsed_frames();
        drop(src);
        self.flush_ring();
        self.adopt(self.pos, info, elapsed, 0);

        Some(fresh)
    }

    fn live_hint(&self, idx: usize) -> String {
        if let Locator::Remote(remote) = &self.queue[idx]
            && !remote.hint.is_empty()
        {
            return remote.hint.clone();
        }

        self.shared
            .station_info(idx)
            .and_then(|info| crate::http::extension_for(&info.content_type))
            .unwrap_or_default()
            .to_string()
    }

    fn follow_tape(&mut self, source: Option<Source>) -> Option<Source> {
        let Some(tape) = source.as_ref().and_then(|src| src.tape.clone()) else {
            self.shared.clear_shift();

            return source;
        };

        let ringed = self.producer.buffer().capacity() - self.producer.slots();
        let pending = self.pending.len() - self.pending_pos;
        tape.note_queued((ringed + pending) as f64 / 2.0 / self.device_rate as f64);

        let shift = tape.shift();
        self.shared.publish_shift(self.idx, shift);
        self.publish_marks(&tape);

        if tape.took_underrun() {
            log::info!("the pause outlasted the buffer, re-syncing at the back of it");

            return self.seek_live_to(source, shift.window_secs);
        }

        source
    }

    fn publish_marks(&mut self, tape: &Arc<Tape>) {
        let rev = tape.marks_rev();
        let changed = rev != self.marks_rev;
        if !changed && self.marks_at.elapsed() < MARKS_REFRESH {
            return;
        }

        self.marks_rev = rev;
        self.marks_at = Instant::now();
        self.shared
            .publish_live_marks(tape.live_marks(), tape.live_gaps(), changed);
    }

    fn idle_hangup(&mut self, source: Option<Source>) -> Option<Source> {
        let holding = source.as_ref().is_some_and(|src| src.tape.is_some())
            && !self.shared.playing.load(Ordering::Relaxed);
        if !holding {
            self.paused_since = None;

            return source;
        }

        let since = *self.paused_since.get_or_insert_with(Instant::now);
        if since.elapsed().as_secs() < LIVE_IDLE_HANGUP_SECS {
            return source;
        }

        log::info!("station paused for {LIVE_IDLE_HANGUP_SECS}s, letting the connection go");
        self.paused_since = None;

        self.hang_up(source)
    }

    fn elapsed_frames(&self) -> u64 {
        self.shared
            .position(self.device_rate)
            .filter(|(track, _)| *track == self.idx)
            .map(|(_, secs)| (secs * self.device_rate as f64).round() as u64)
            .unwrap_or(0)
    }

    fn hang_up(&mut self, source: Option<Source>) -> Option<Source> {
        let pos = self.audible_pos();
        if source.is_none() || pos != self.pos || !self.live_at(pos) {
            return source;
        }

        let elapsed = self.elapsed_frames();

        drop(source);

        self.flush_ring();
        self.hung_up = Some(elapsed);

        None
    }

    fn rejoin(&mut self) -> Option<Source> {
        let elapsed = self.hung_up.take()?;
        let pos = self.audible_pos();

        self.shared.playing.store(true, Ordering::Relaxed);
        self.shared.ended.store(false, Ordering::Relaxed);

        let (src, at, info) = self.open_file_at(pos)?;

        let start = if at == pos { elapsed } else { 0 };
        self.adopt(at, info, start, 0);

        Some(src)
    }

    fn next_pos(&self) -> Option<usize> {
        if self.loop_mode == LoopMode::One {
            Some(self.pos)
        } else if self.pos + 1 < self.order.len() {
            Some(self.pos + 1)
        } else if self.loop_mode == LoopMode::All && !self.order.is_empty() {
            Some(0)
        } else {
            None
        }
    }

    /// Stop After is one-shot: the pause that lands here disarms it.
    fn land_stop(&mut self) -> Option<usize> {
        self.stop_pending = false;

        if self.stop_after {
            self.stop_after = false;
            self.shared.playing.store(false, Ordering::Relaxed);
            self.shared.stop_fired.store(true, Ordering::Release);
        }
        self.next_pos()
    }

    fn ring_drained(&self) -> bool {
        self.producer.slots() == self.producer.buffer().capacity()
    }

    fn fades_between(&self, from: usize, to: usize) -> bool {
        let (Some(a), Some(b)) = (self.order.get(from), self.order.get(to)) else {
            return false;
        };

        if a.idx == b.idx {
            return false;
        }
        if self.keep_medleys
            && let (Some(x), Some(y)) = (self.medleys[a.idx], self.medleys[b.idx])
            && x.key == y.key
            && x.place < y.place
        {
            return false;
        }
        if self.fade_albums {
            return true;
        }
        match (self.groups[a.idx], self.groups[b.idx]) {
            (Some(x), Some(y)) => x != y,
            _ => true,
        }
    }

    fn fade_window(&self, total: Option<u64>) -> u64 {
        let len = (self.fade_secs.max(0.0) as f64 * self.device_rate as f64) as u64;
        match total {
            Some(total) => len.min(total / 2),
            None => len,
        }
    }

    fn fade_due(&self, src: Option<&Source>) -> bool {
        match src {
            Some(src) => self.window_open(src.total_frames, src.remaining()),
            None => false,
        }
    }

    fn window_open(&self, total: Option<u64>, remaining: Option<u64>) -> bool {
        if self.fade_armed
            || self.fade.is_some()
            || self.stop_after
            || self.ab.is_some_and(|ab| ab.track == self.idx)
        {
            return false;
        }
        let len = self.fade_window(total);
        if len == 0 {
            return false;
        }

        if remaining.is_none_or(|left| left > len) {
            return false;
        }
        self.next_pos()
            .is_some_and(|next| self.fades_between(self.pos, next))
    }

    fn start_boundary_fade(&mut self, old: Option<Source>) -> Option<Source> {
        let old = old?;

        self.fade_armed = true;
        let Some(next) = self.next_pos() else {
            return Some(old);
        };

        let len = self
            .fade_window(old.total_frames)
            .min(old.remaining().unwrap_or(u64::MAX));

        if len == 0 {
            return Some(old);
        }
        match self.open_at_from(next, len / 2) {
            Some(new) => {
                self.publish_fade(self.pushed_playable, self.pace.span(len), false);
                self.fade = Some(Fade::new(old, len));
                Some(new)
            }
            None => Some(old),
        }
    }

    fn skip_to(
        &mut self,
        mut old: Option<Source>,
        p: usize,
        back: bool,
        at: Option<f64>,
    ) -> Option<Source> {
        let live = self.live_at(p);

        let had_source = old.is_some();
        let wound = live.then(|| self.prepare_skip_fade(old.take())).flatten();
        if live {
            self.pos = p;
            self.idx = self.order[p].idx;
            self.claim_segment();
        }

        self.shared.publish_opening(Some(self.order[p].idx));
        let opened = self.open_file_at(p);
        self.shared.publish_opening(None);

        let draining = !had_source && self.fade.is_none() && !self.ring_drained();
        let leaving = wound.or_else(|| self.prepare_skip_fade(old));
        let cut = if draining {
            self.pushed_playable
        } else {
            self.flush_ring()
        };
        self.shared.ended.store(false, Ordering::Relaxed);

        let (mut src, pos, info) = opened?;

        let landed = at.and_then(|secs| src.seek_to_frame(secs)).unwrap_or(0.0);
        let midpoint = self.install_skip_fade(leaving, cut, back);
        let start = (landed * self.device_rate as f64).round() as u64;
        self.adopt(pos, info, start, midpoint);
        self.navigated = Some(self.idx);
        Some(src)
    }

    /// Where a step counts from.
    fn step_from(&self, source: Option<&Source>) -> Option<f64> {
        let owed = source.and_then(|src| src.owed_seek);

        owed.or_else(|| self.shared.position(self.device_rate).map(|(_, secs)| secs))
    }

    fn seek_to(&mut self, mut source: Option<Source>, secs: f64) -> Option<Source> {
        let ap = self
            .navigated
            .and_then(|idx| self.order.iter().position(|e| e.idx == idx))
            .unwrap_or_else(|| self.audible_pos());
        let mut reopened = None;
        if ap != self.pos || source.is_none() {
            reopened = self.open_file_at(ap);
            source = None;
        }

        let target = match reopened.as_mut() {
            Some((src, _, _)) => Some(src),
            None => source.as_mut(),
        };
        let landed = target.and_then(|src| {
            let landed = src.seek_owing(secs)?;
            // A command that waits, in a drag another seek, comes first.
            if !self.shared.yield_seek.load(Ordering::Relaxed) {
                src.decode_early(self.device_rate);
            }
            Some(landed)
        });
        self.flush_ring();
        if let Some((src, at, info)) = reopened {
            // On the clock at the landing from the start, or the position reads 0 in between.
            let start = landed.map_or(0, |secs| (secs * self.device_rate as f64).round() as u64);
            self.adopt(at, info, start, 0);

            self.shared.ended.store(false, Ordering::Relaxed);
            source = Some(src);
        }
        if let Some(landed) = landed {
            self.register_segment(landed);

            // In whole frames, or a mark that rounded up would leave its own time outside.
            let at = (secs * self.device_rate as f64).round() as u64;
            let outside = self
                .ab
                .is_some_and(|ab| ab.track != self.idx || at < ab.a || at > ab.b);
            if outside {
                self.clear_ab();
            }
        }
        source
    }

    /// Where the oldest frame a held disc can reach is in its track, when the hand has nearly
    /// turned back to it and the track has more before it.
    fn wind_due(&self, decoding: bool) -> Option<(u64, usize, f64)> {
        let scratch = self.shared.scratch.get()?;
        let near = (scratch::WIND_NEAR_SECS * f64::from(self.device_rate)) as u64;
        let low = scratch.near_low(near)?;

        let at = self
            .shared
            .position_at(low, self.device_rate)
            .filter(|(_, secs)| *secs > WIND_LEAST_SECS);
        let wind = at.map_or(Wind::Never, |(track, _)| self.winds(track, decoding));

        match wind {
            Wind::Now => at.map(|(track, secs)| (low, track, secs)),

            // Asked again on the next pass.
            Wind::Later => None,

            Wind::Never => {
                scratch.wall_at(low);
                None
            }
        }
    }

    /// Whether queue entry `track` can be wound back under a hand. A wind has to be a read:
    /// anything that waits on the network holds every command up with it. A file on disk
    /// always is. A stream is once all of it is in memory, and only while it's the one being
    /// decoded, since opening it again is a round trip. An A-B loop keeps to its own bounds.
    fn winds(&self, track: usize, decoding: bool) -> Wind {
        if self.ab.is_some() || self.halt.is_some() || self.hung_up.is_some() {
            return Wind::Never;
        }

        match self.queue.get(track) {
            Some(Locator::Local(_)) => Wind::Now,

            Some(stream @ (Locator::Remote(_) | Locator::Plugin(_))) if !stream.live() => {
                let open = decoding && self.idx == track;
                match self.shared.buffered(track).filter(|_| open) {
                    Some(buffered) if buffered.complete() => Wind::Now,
                    Some(_) => Wind::Later,
                    None => Wind::Never,
                }
            }

            _ => Wind::Never,
        }
    }

    /// Takes the track back from frame `low` of what played, which is `secs` into queue entry
    /// `track`, and plays it again from there. The hand keeps the disc: the callback takes
    /// this onto a second record and moves the head across once it's covered.
    fn wind_back(
        &mut self,
        mut source: Option<Source>,
        low: u64,
        track: usize,
        secs: f64,
    ) -> Option<Source> {
        let shared = Arc::clone(&self.shared);
        let Some(scratch) = shared.scratch.get() else {
            return source;
        };

        // The record can reach back into the track before the one being decoded.
        let ap = self.order.iter().position(|e| e.idx == track);
        let mut reopened = None;
        if ap != Some(self.pos) || source.is_none() {
            let opened = ap.and_then(|ap| self.open_file_at(ap).filter(|opened| opened.1 == ap));
            let Some(opened) = opened else {
                scratch.wall_at(low);
                return source;
            };

            reopened = Some(opened);
            source = None;
        }

        let target = (secs - scratch::WIND_SECS).max(0.0);
        let landed = match reopened.as_mut() {
            Some((src, _, _)) => src.seek(target),
            None => source.as_mut().and_then(|src| src.seek(target)),
        };

        // A decoder that wouldn't go is somewhere else now, so the hold ends in a seek to
        // what's heard.
        let Some(landed) = landed else {
            scratch.wall_at(low);

            let heard = shared.position(self.device_rate).map_or(secs, |(_, at)| at);
            return self.seek_to(source, heard);
        };

        scratch.ask_wind();
        let cut = self.flush_ring();

        if let Some((src, at, info)) = reopened {
            self.adopt(at, info, 0, 0);
            self.shared.ended.store(false, Ordering::Relaxed);
            source = Some(src);
        }
        self.register_segment(landed);
        self.keep_pace(source.as_ref());

        // A frame of the record is as far on in the wound audio as the wind went back.
        let rate = f64::from(self.device_rate);
        let lead = ((secs - landed) * rate / self.pace.speed()).round() as i64;
        scratch.map(cut as i64 + lead - low as i64);

        // Landed where it already was: there's no more to bring from here.
        if lead < (WIND_LEAST_SECS * rate) as i64 {
            scratch.wall_at(cut + 1);
        }

        source
    }

    fn prepare_skip_fade(&mut self, old: Option<Source>) -> Option<Wound> {
        let mut old = old?;
        if self.fade_secs <= 0.0
            || self.pos != self.audible_pos()
            || !self.shared.playing.load(Ordering::Relaxed)
        {
            return None;
        }

        let at = self.shared.frames_consumed.load(Ordering::Relaxed);
        let (_, secs) = self.shared.position_at(at, self.device_rate)?;

        let landed = old.seek_to_frame(secs)?;
        let short = ((secs - landed) * self.device_rate as f64).round() as i64;
        Some(Wound {
            src: old,
            at,
            short,
        })
    }

    fn install_skip_fade(&mut self, leaving: Option<Wound>, cut: u64, back: bool) -> u64 {
        let Some(Wound { src, at, short }) = leaving else {
            return 0;
        };

        let owed = cut.saturating_sub(at);

        if owed > self.device_rate as u64 / 4 {
            return 0;
        }
        let heard = self.pace.program(owed);
        let Some(discard) = skip_fade_discard(heard, short, self.device_rate) else {
            return 0;
        };
        let mut fade = Fade::new(src, 1);
        if discard > 0 {
            fade.pull(self.device_rate, discard as usize * 2);
        }

        let len = self
            .fade_window(fade.src.total_frames)
            .min(fade.src.remaining().unwrap_or(u64::MAX));
        if len == 0 {
            return 0;
        }
        fade.len = len;
        self.publish_fade(cut, self.pace.span(len), back);
        self.fade = Some(fade);
        len / 2
    }

    fn drop_fade(&mut self) {
        if self.fade.take().is_some() {
            self.shared.fade_len.store(0, Ordering::Release);
        }
    }

    fn close_fade_fast(&mut self) {
        let ramp = (self.device_rate as u64 / 50).max(1);
        if let Some(fade) = self.fade.as_mut() {
            fade.len = fade.len.min(fade.done + ramp);
        }
    }

    fn mix_fade(&mut self) {
        let device_rate = self.device_rate;
        let closed = {
            let Some(fade) = self.fade.as_mut() else {
                return;
            };
            fade.pull(device_rate, self.pending.len());
            gain::crossfade_mix(&mut self.pending, &fade.take, fade.done, fade.len);
            fade.done += (self.pending.len() / 2) as u64;
            fade.done >= fade.len
        };
        if closed {
            self.fade = None;
        }
    }

    fn publish_queue(&self) {
        let entries = self
            .order
            .iter()
            .map(|e| QueueEntry {
                id: e.id,
                locator: self.queue[e.idx].clone(),
                explicit: e.explicit,
                idx: e.idx,
                group: self.groups[e.idx],
            })
            .collect();
        let snapshot = Arc::new(QueueSnapshot::new(entries, self.pos));

        // Freed outside the lock, since the old one can be a library long.
        let old = std::mem::replace(&mut *self.shared.queue.lock().unwrap(), snapshot);
        drop(old);
        self.shared.queue_rev.fetch_add(1, Ordering::Release);
    }

    fn find(&self, id: u64) -> Option<usize> {
        self.order.iter().position(|e| e.id == id)
    }

    fn id_at(&self, p: usize) -> Option<u64> {
        self.order.get(p).map(|e| e.id)
    }

    fn nav_from(&self, nav: Option<u64>) -> usize {
        nav.and_then(|id| self.find(id))
            .unwrap_or_else(|| self.audible_pos())
    }

    /// Navigation anchors here, not `pos`, which leads near a boundary.
    fn audible_pos(&self) -> usize {
        let consumed = self.shared.heard_frame();
        let track = {
            let segments = self.shared.segments.lock().unwrap();
            segments
                .iter()
                .rev()
                .find(|s| s.at_frame <= consumed)
                .map(|s| s.track)
        };
        match track {
            Some(pool_idx) => self
                .order
                .iter()
                .position(|e| e.idx == pool_idx)
                .unwrap_or(self.pos),
            None => self.pos,
        }
    }

    fn insert(
        &mut self,
        after: Option<u64>,
        locators: Vec<Locator>,
        groups: Vec<Option<u64>>,
        gains: Vec<gain::ReplayGain>,
        spans: Vec<Option<Span>>,
        explicit: bool,
    ) -> Option<usize> {
        if locators.is_empty() {
            return None;
        }
        let at = match after {
            Some(id) => match self.find(id) {
                Some(p) => p + 1,
                None => self.order.len(),
            },
            None => self.order.len(),
        };
        let mut new = Vec::with_capacity(locators.len());
        for (i, locator) in locators.into_iter().enumerate() {
            let idx = self.queue.len();
            self.queue.push(locator);
            self.groups.push(groups.get(i).copied().flatten());
            self.gains.push(gains.get(i).copied().unwrap_or_default());
            self.spans.push(spans.get(i).copied().flatten());
            // Every per-pool vector grows here, or an indexed publish silently misses.
            self.shared.tracks.lock().unwrap().push(None);
            self.shared.titles.lock().unwrap().push(None);
            self.shared.station.lock().unwrap().push(None);
            self.shared.stream.lock().unwrap().push(None);
            new.push(OrderEntry {
                id: self.next_id,
                idx,
                explicit,
            });
            self.next_id += 1;
        }
        self.medleys.resize(self.queue.len(), None);
        let count = new.len();
        self.order.splice(at..at, new);
        if at <= self.pos {
            self.pos += count;
        }
        self.publish_queue();
        Some(at)
    }

    /// Removing the audible entry is refused. True when it removed the runahead, which the caller must then drop and reopen.
    fn remove(&mut self, id: u64) -> bool {
        let Some(p) = self.find(id) else {
            return false;
        };
        let audible = self.audible_pos();
        if p == audible {
            return false;
        }

        let removed_runahead = p == self.pos && self.pos != audible;
        self.order.remove(p);

        if p <= self.pos {
            self.pos = self.pos.saturating_sub(1);
        }
        self.publish_queue();
        removed_runahead
    }

    fn remove_many(&mut self, ids: &[u64]) -> bool {
        if ids.is_empty() {
            return false;
        }
        let drop: std::collections::HashSet<u64> = ids.iter().copied().collect();
        let audible = self.audible_pos();
        let keep = self.order.get(audible).map(|e| e.id);
        let cursor = self.order.get(self.pos).map(|e| e.id);

        let removed_runahead =
            self.pos != audible && cursor.is_some_and(|id| drop.contains(&id) && Some(id) != keep);
        let before = self.order.len();
        self.order
            .retain(|e| !drop.contains(&e.id) || Some(e.id) == keep);
        if self.order.len() == before {
            return false;
        }

        self.pos = cursor
            .and_then(|id| self.find(id))
            .or_else(|| keep.and_then(|id| self.find(id)))
            .unwrap_or_else(|| self.pos.min(self.order.len().saturating_sub(1)));
        self.publish_queue();
        removed_runahead
    }

    fn move_entry(&mut self, id: u64, after: Option<u64>) {
        let Some(from) = self.find(id) else {
            return;
        };
        let cur_id = self.order[self.pos].id;
        let entry = self.order.remove(from);
        let at = match after {
            Some(a) => match self.find(a) {
                Some(p) => p + 1,
                None => self.order.len(),
            },
            None => 0,
        };
        self.order.insert(at, entry);
        self.pos = self.find(cur_id).unwrap_or(self.pos);
        self.publish_queue();
    }

    fn reorder_anchor(&self) -> usize {
        if self.fade.is_some() {
            self.pos
        } else {
            self.audible_pos()
        }
    }

    fn runahead_ringed(&self) -> bool {
        let Some(entry) = self.order.get(self.pos) else {
            return false;
        };
        if self.pos == self.audible_pos() {
            return false;
        }
        let idx = entry.idx;
        let consumed = self.shared.frames_consumed.load(Ordering::Relaxed);
        let segments = self.shared.segments.lock().unwrap();

        // Only from the segment playing now on: the ones before it are kept for a disc turned
        // back by hand, and say nothing about what's been fed ahead.
        let playing = segments
            .iter()
            .filter(|s| s.at_frame <= consumed)
            .map(|s| s.at_frame)
            .max()
            .unwrap_or(0);
        segments
            .iter()
            .any(|s| s.track == idx && s.at_frame >= playing && s.at_frame < self.pushed_playable)
    }

    /// A reopen can't pull back frames already in the ring, so once the runahead has fed the ring the sort
    /// starts past it: Similar reorders on every batch, and must never splice mid-note.
    ///
    /// What was queued by hand stays ahead of the rest in its own order, and `sort` gets only the
    /// rest. A wrap under Repeat takes in the entries already heard, so there it gets them all.
    fn reorder_tail(&mut self, medleys: bool, sort: impl FnOnce(&mut [OrderEntry])) -> bool {
        let len = self.order.len();
        let anchor = self.reorder_anchor();

        let ahead = anchor + 1 < len;
        let (mut start, mut end) = if ahead {
            (anchor + 1, len)
        } else if self.loop_mode == LoopMode::All && len > 1 && anchor == len - 1 {
            (0, anchor)
        } else {
            self.publish_queue();
            return false;
        };

        if end == len && anchor + 1 < len && self.audible_pos() == len - 1 {
            end = len - 1;
        }
        if (start..end).contains(&self.pos) && self.runahead_ringed() {
            start = self.pos + 1;
        }
        if start >= end {
            self.publish_queue();
            return false;
        }

        let leads = (start..end).contains(&self.pos);
        let watched = start..=if leads { self.pos } else { start };
        let before: Vec<u64> = self.order[watched.clone()].iter().map(|e| e.id).collect();
        let tail = &mut self.order[start..end];
        let queued = if ahead {
            tail.sort_by_key(|e| !e.explicit);
            tail.partition_point(|e| e.explicit)
        } else {
            0
        };
        sort(&mut tail[queued..]);
        if medleys && self.keep_medleys {
            self.gather_medleys(start + queued, end);
        }

        let changed = leads
            && self.order[watched]
                .iter()
                .map(|e| e.id)
                .ne(before.iter().copied());
        if changed {
            self.pos = anchor;
        }
        self.publish_queue();
        changed
    }

    fn set_shuffle(&mut self, on: bool) -> bool {
        let cur = self.order.get(self.reorder_anchor()).map(|e| e.idx);

        self.reorder_tail(on, |tail| {
            if on {
                shuffle_slice(tail);
            } else {
                tail.sort_by_key(|e| (cur.is_some_and(|cur| e.idx < cur), e.idx));
            }
        })
    }

    fn shuffle_groups(&mut self) -> bool {
        #[derive(Clone, Copy, PartialEq, Eq, Hash)]
        enum Unit {
            Group(u64),
            Lone(usize),
        }

        let audible = self.order.get(self.reorder_anchor()).map(|e| e.idx);
        let playing = audible.and_then(|idx| self.groups[idx]).map(Unit::Group);

        let groups = self.groups.clone();
        let unit = move |e: &OrderEntry| match groups[e.idx] {
            Some(group) => Unit::Group(group),
            None => Unit::Lone(e.idx),
        };

        self.reorder_tail(false, |tail| {
            let mut units: Vec<Unit> = Vec::new();
            let mut seen = HashSet::new();
            for entry in tail.iter() {
                let unit = unit(entry);
                if Some(unit) != playing && seen.insert(unit) {
                    units.push(unit);
                }
            }
            shuffle_slice(&mut units);

            let rank: HashMap<Unit, usize> = units
                .into_iter()
                .enumerate()
                .map(|(at, unit)| (unit, at + 1))
                .collect();
            tail.sort_by_key(|e| {
                let unit = unit(e);
                let rank = rank.get(&unit).copied().unwrap_or(0);
                let skipped = rank == 0 && audible.is_some_and(|cur| e.idx < cur);

                (rank, skipped, e.idx)
            });
        })
    }

    fn order_tail(&mut self, ids: &[u64]) -> bool {
        let rank: HashMap<u64, usize> = ids.iter().zip(0..).map(|(&id, at)| (id, at)).collect();
        self.reorder_tail(true, |tail| {
            tail.sort_by_key(|e| rank.get(&e.id).copied().unwrap_or(usize::MAX))
        })
    }

    fn flush_ring(&mut self) -> u64 {
        self.pending.clear();
        self.pending_pos = 0;

        self.fade = None;
        self.shared.fade_len.store(0, Ordering::Release);

        self.pace.reset();
        self.chain.reset(self.device_rate);
        let seq = self.shared.flush_seq.fetch_add(1, Ordering::Release) + 1;

        // A resting output has its device to start before it can answer.
        let limit = match self.shared.rouse() {
            true => FLUSH_WAKE_LIMIT,
            false => FLUSH_LIMIT,
        };
        let deadline = Instant::now() + limit;
        while self.shared.flush_ack.load(Ordering::Acquire) < seq {
            if Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(StdDuration::from_millis(1));
        }
        self.pushed_playable = self.shared.frames_consumed.load(Ordering::Relaxed);
        self.pushed_playable
    }

    fn swap_output(&mut self, producer: Producer<f32>, source: Option<Source>) -> Option<Source> {
        let behind = source
            .as_ref()
            .and_then(|src| src.tape.as_ref())
            .filter(|_| self.pos == self.audible_pos())
            .map(|tape| {
                let ringed = self.producer.buffer().capacity() - self.producer.slots();
                let pending = self.pending.len() - self.pending_pos;
                tape.note_queued((ringed + pending) as f64 / 2.0 / self.device_rate as f64);

                tape.shift().behind_secs
            });

        log::info!("output stream replaced under the running session");
        self.producer = producer;

        if let Some(behind) = behind {
            return self.seek_live_to(source, behind);
        }

        let at = self
            .shared
            .position(self.device_rate)
            .map(|(_, secs)| secs)
            .filter(|_| source.is_some() && !self.live_at(self.audible_pos()));
        let Some(secs) = at else {
            self.flush_ring();

            return source;
        };

        self.seek_to(source, secs)
    }

    fn publish_fade(&self, at: u64, len: u64, back: bool) {
        self.shared.fade_at.store(at, Ordering::Relaxed);
        self.shared.fade_back.store(back, Ordering::Relaxed);
        self.shared.fade_len.store(len, Ordering::Release);
    }

    fn register_segment(&self, track_secs: f64) {
        self.register_segment_after(track_secs, 0);
    }

    fn register_segment_after(&self, track_secs: f64, after: u64) {
        let consumed = self.shared.frames_consumed.load(Ordering::Relaxed);
        let mut segments = self.shared.segments.lock().unwrap();
        segments.push(Segment {
            at_frame: self.pushed_playable + self.pace.lead(after),
            track: self.idx,
            track_frame: (track_secs * self.device_rate as f64).round() as u64,
            speed: self.pace.speed(),
        });
        prune_segments(&mut segments, self.kept_from(consumed));
    }

    fn claim_segment(&self) {
        let consumed = self.shared.frames_consumed.load(Ordering::Relaxed);
        let mut segments = self.shared.segments.lock().unwrap();
        segments.push(Segment {
            at_frame: consumed,
            track: self.idx,
            track_frame: 0,
            speed: self.pace.speed(),
        });
        prune_segments(&mut segments, self.kept_from(consumed));
    }

    /// Brings the stage to the speed and pitch asked for, and the clock with it. Under a station
    /// the speed is 1: a live stream arrives as fast as it plays, so it can be neither outrun nor
    /// fallen behind. Only with nothing pending, when everything the stage gave is counted.
    fn keep_pace(&mut self, source: Option<&Source>) {
        let live = source.is_some_and(|src| src.tape.is_some());
        let want = match live {
            true => 1.0,
            false => self.speed,
        };

        let was = self.pace.speed();
        if !self.pace.tune(want, self.keep_pitch, self.pitch) {
            self.speed = was;
            self.keep_pitch = self.pace.keeps_pitch();
            self.pitch = self.pace.pitch();
            return;
        }

        // The pitch changes no lengths, so the clock's segments stand as they are.
        if was == want {
            return;
        }

        let now = self.pushed_playable;
        let consumed = self.shared.frames_consumed.load(Ordering::Relaxed);
        let mut segments = self.shared.segments.lock().unwrap();
        let Some(i) = segments.iter().rposition(|s| s.at_frame <= now) else {
            return;
        };

        // What's already pushed keeps its speed. From here the track in force runs at the new
        // one, and what was registered further on comes that much sooner or later.
        let seg = &segments[i];
        let here = Segment {
            at_frame: now,
            track: seg.track,
            track_frame: seg.track_frame + ((now - seg.at_frame) as f64 * seg.speed).round() as u64,
            speed: want,
        };
        for later in segments.iter_mut().filter(|s| s.at_frame > now) {
            later.at_frame = now + ((later.at_frame - now) as f64 * was / want).round() as u64;
            later.speed = want;
        }
        segments.insert(i + 1, here);
        prune_segments(&mut segments, self.kept_from(consumed));
    }

    /// The oldest frame a disc turned back by hand can reach, which the clock still has to
    /// place on a track.
    fn kept_from(&self, consumed: u64) -> u64 {
        consumed.saturating_sub(u64::from(self.device_rate) * u64::from(scratch::KEEP_SECS))
    }

    fn clear_ab(&mut self) {
        if self.ab.take().is_some() {
            self.publish_ab();
        }
    }

    fn publish_ab(&self) {
        let rate = self.device_rate as f64;
        match self.ab {
            Some(ab) => {
                self.shared
                    .ab_b
                    .store((ab.b as f64 / rate).to_bits(), Ordering::Relaxed);
                self.shared
                    .ab_a
                    .store((ab.a as f64 / rate).to_bits(), Ordering::Release);
            }
            None => self.shared.ab_a.store(u64::MAX, Ordering::Release),
        }
    }
}

/// Half of what's buffered so the callback can't drain it dry before the next pass; a quarter under
/// a latency hold, keeping the shallow ring's cushion above a 40 ms device period.
fn ring_nap(ringed_samples: usize, device_rate: u32, held: bool, live: bool) -> StdDuration {
    let buffered = ringed_samples as f64 / 2.0 / device_rate.max(1) as f64;
    let share = if held { 4.0 } else { 2.0 };
    let cap = if live { MARKS_REFRESH } else { IDLE_NAP };

    StdDuration::from_secs_f64(buffered / share).clamp(MIN_NAP, cap)
}

/// Drops the segments that ended before `consumed`. The one in force there stays.
fn prune_segments(segments: &mut Vec<Segment>, consumed: u64) {
    let cutoff = segments
        .iter()
        .filter(|s| s.at_frame <= consumed)
        .map(|s| s.at_frame)
        .max();
    if let Some(cutoff) = cutoff {
        segments.retain(|s| s.at_frame >= cutoff);
    }
}

/// NaN passes a clamp and fails every comparison, reading as on but never fading.
fn crossfade_secs(secs: f32) -> f32 {
    if secs.is_nan() {
        return 0.0;
    }
    secs.clamp(0.0, CROSSFADE_MAX_SECS)
}

fn skip_fade_discard(owed: u64, short: i64, device_rate: u32) -> Option<u64> {
    let total = owed as i64 + short;

    if total <= 0 {
        return Some(0);
    }

    if total > device_rate as i64 {
        return None;
    }
    Some(total as u64)
}

enum FlushAction {
    Seek(f64),
    SeekLive(f64),
    Track {
        pos: usize,
        back: bool,
        at: Option<f64>,
    },
}

impl Fade {
    fn new(src: Source, len: u64) -> Fade {
        Fade {
            src,
            buf: Vec::new(),
            read: 0,
            take: Vec::new(),
            done: 0,
            len: len.max(1),
            ended: false,
        }
    }

    fn pull(&mut self, device_rate: u32, samples: usize) {
        self.take.clear();
        while self.take.len() < samples {
            let have = self.buf.len() - self.read;
            if have > 0 {
                let take = have.min(samples - self.take.len());
                self.take
                    .extend_from_slice(&self.buf[self.read..self.read + take]);
                self.read += take;
                continue;
            }
            self.buf.clear();
            self.read = 0;
            if self.ended {
                break;
            }
            if !self.src.next_chunk(device_rate, &mut self.buf) {
                self.ended = true;
            }
        }
    }
}

pub fn shuffle_slice<T>(slice: &mut [T]) {
    use std::hash::{BuildHasher, Hasher};
    let mut state = std::collections::hash_map::RandomState::new()
        .build_hasher()
        .finish()
        | 1;
    for i in (1..slice.len()).rev() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let j = (state % (i as u64 + 1)) as usize;
        slice.swap(i, j);
    }
}

pub fn reservoir<T>(items: impl IntoIterator<Item = T>, count: usize) -> Vec<T> {
    use std::hash::{BuildHasher, Hasher};
    let mut out = Vec::with_capacity(count);
    if count == 0 {
        return out;
    }
    let mut state = std::collections::hash_map::RandomState::new()
        .build_hasher()
        .finish()
        | 1;
    for (seen, item) in items.into_iter().enumerate() {
        if out.len() < count {
            out.push(item);
            continue;
        }
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let j = (state % (seen as u64 + 1)) as usize;
        if j < count {
            out[j] = item;
        }
    }
    out
}

pub fn shuffle_head<T>(slice: &mut [T], width: usize) {
    use std::hash::{BuildHasher, Hasher};
    let width = width.min(slice.len());
    if width < 2 {
        return;
    }
    for i in (1..width).rev() {
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        hasher.write_usize(i);
        let j = (hasher.finish() % (i as u64 + 1)) as usize;
        slice.swap(i, j);
    }
}

/// Malformed files have panicked symphonia. `AssertUnwindSafe` holds because callers never touch
/// the panicked reader or decoder again: `Source` owners drop it, and [`Source::decode_chunk`] sets `poisoned`.
pub(crate) fn guard_decode<T>(
    what: &str,
    origin: &str,
    f: impl FnOnce() -> T,
) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).map_err(|payload| {
        let msg = format!("{what} panicked on {origin}: {}", panic_detail(&*payload));
        log::error!("{msg}");
        msg
    })
}

fn panic_detail(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else if let Some(s) = payload.downcast_ref::<&'static str>() {
        (*s).to_string()
    } else {
        "no message".to_string()
    }
}

pub fn count_frames(path: &Path) -> Result<(u64, Option<u64>), String> {
    let (probe, info) = Source::open(&Locator::Local(path.to_path_buf()), 48000, None)?;
    drop(probe);
    let (mut src, info) =
        Source::open(&Locator::Local(path.to_path_buf()), info.sample_rate, None)?;

    let mut decoded: u64 = 0;
    let mut chunk = Vec::new();
    loop {
        chunk.clear();

        let more = src.next_chunk(info.sample_rate, &mut chunk);
        decoded += (chunk.len() / 2) as u64;
        if !more {
            break;
        }
    }
    Ok((decoded, info.num_frames))
}

pub fn decode_peaks(path: &Path, bins: usize) -> Result<PeakLanes, String> {
    let (src, info) = Source::open(&Locator::Local(path.to_path_buf()), 48000, None)?;

    peaks_of(src.at_own_rate(&info), info, bins)
}

pub fn decode_peaks_bytes(bytes: Arc<[u8]>, hint: &str, bins: usize) -> Result<PeakLanes, String> {
    let open = |rate: u32| {
        let mss = MediaSourceStream::new(
            Box::new(std::io::Cursor::new(Arc::clone(&bytes))),
            Default::default(),
        );
        Source::build(
            mss,
            hint,
            String::new(),
            "buffered stream".into(),
            rate,
            None,
            None,
            None,
            Instant::now(),
            false,
            None,
        )
    };

    let (src, info) = open(48000)?;

    peaks_of(src.at_own_rate(&info), info, bins)
}

const TRAIL_PUBLISH: StdDuration = StdDuration::from_millis(250);

/// A track read into memory gets its waveform from those bytes, so a file on a network folder
/// isn't read a second time. Without them, or when the load failed, it decodes from the path.
/// Waits for the load to finish, giving up once `stop` is raised.
pub fn decode_track_peaks(
    path: &Path,
    loaded: Option<Arc<dyn crate::download::Buffered>>,
    bins: usize,
    stop: &AtomicBool,
) -> Result<PeakLanes, String> {
    track_peaks_with(path, loaded, bins, stop, decode_peaks)
}

fn track_peaks_with(
    path: &Path,
    loaded: Option<Arc<dyn crate::download::Buffered>>,
    bins: usize,
    stop: &AtomicBool,
    from_path: impl FnOnce(&Path, usize) -> Result<PeakLanes, String>,
) -> Result<PeakLanes, String> {
    if let Some(loaded) = loaded {
        while !loaded.complete() {
            if stop.load(Ordering::Relaxed) {
                return Err("the track changed before it was read in".into());
            }
            std::thread::sleep(LOADED_POLL);
        }

        if let Some(bytes) = loaded.bytes() {
            return decode_peaks_bytes(bytes, loaded.hint(), bins);
        }
    }

    from_path(path, bins)
}

pub fn decode_peaks_trailing(
    buffered: Arc<dyn crate::download::Buffered>,
    secs: f64,
    bins: usize,
    stop: Arc<AtomicBool>,
    mut publish: impl FnMut(PeakLanes, Vec<bool>),
) -> Result<(), String> {
    let source = crate::download::Trailing::new(Arc::clone(&buffered), Arc::clone(&stop));
    let mss = MediaSourceStream::new(Box::new(source), Default::default());
    let (src, info) = Source::build(
        mss,
        buffered.hint(),
        String::new(),
        "trailing download".into(),
        48000,
        None,
        None,
        Some(secs),
        Instant::now(),
        false,
        None,
    )?;
    let mut src = src.at_own_rate(&info);

    let total = (secs * info.sample_rate as f64).round() as u64;
    let mut growing = crate::growing::Growing::new(bins, total, info.channels >= 2);
    let (mut at, mut chunk, mut published) = (0u64, Vec::new(), Instant::now());

    loop {
        chunk.clear();
        let more = src.next_chunk(info.sample_rate, &mut chunk);
        growing.add(at, &chunk);
        at += (chunk.len() / 2) as u64;

        if stop.load(Ordering::Relaxed) {
            return Err("stopped".into());
        }

        if !more {
            break;
        }

        if published.elapsed() >= TRAIL_PUBLISH && growing.any() {
            let (lanes, known) = growing.snapshot();
            publish(lanes, known);
            published = Instant::now();
        }
    }

    let (lanes, known) = growing.snapshot();
    publish(lanes, known);
    Ok(())
}

fn peaks_of(mut src: Source, info: TrackInfo, bins: usize) -> Result<PeakLanes, String> {
    const BLOCK_FRAMES: usize = 2048;
    let mut coarse: [Vec<PeakBin>; 3] = Default::default();
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    let mut sq = [0.0f64; 3];
    let mut in_block = 0usize;
    let mut chunk = Vec::new();
    loop {
        chunk.clear();

        let more = src.next_chunk(info.sample_rate, &mut chunk);
        for frame in chunk.as_chunks::<2>().0 {
            let s = [(frame[0] + frame[1]) * 0.5, frame[0], frame[1]];
            for lane in 0..3 {
                lo[lane] = lo[lane].min(s[lane]);
                hi[lane] = hi[lane].max(s[lane]);
                sq[lane] += (s[lane] as f64) * (s[lane] as f64);
            }
            in_block += 1;
            if in_block == BLOCK_FRAMES {
                for lane in 0..3 {
                    coarse[lane].push(PeakBin {
                        lo: lo[lane],
                        hi: hi[lane],
                        rms: (sq[lane] / BLOCK_FRAMES as f64).sqrt() as f32,
                    });
                }
                lo = [f32::MAX; 3];
                hi = [f32::MIN; 3];
                sq = [0.0; 3];
                in_block = 0;
            }
        }
        if !more {
            break;
        }
    }
    if in_block > 0 {
        for lane in 0..3 {
            coarse[lane].push(PeakBin {
                lo: lo[lane],
                hi: hi[lane],
                rms: (sq[lane] / in_block as f64).sqrt() as f32,
            });
        }
    }
    if coarse[0].is_empty() {
        return Err("no decodable audio".into());
    }

    let keep = if info.channels >= 2 { 3 } else { 1 };
    let mut lanes: PeakLanes = coarse
        .into_iter()
        .take(keep)
        .map(|lane| fold_bins(lane, bins))
        .collect();

    normalize_peaks(&mut lanes[..1]);
    normalize_peaks(&mut lanes[1..]);
    Ok(lanes)
}

fn fold_bins(coarse: Vec<PeakBin>, bins: usize) -> Vec<PeakBin> {
    if coarse.len() <= bins.max(1) {
        return coarse;
    }
    let per = coarse.len() as f64 / bins as f64;
    (0..bins)
        .map(|i| {
            let from = (i as f64 * per) as usize;
            let to = (((i + 1) as f64 * per) as usize).clamp(from + 1, coarse.len());
            fold_bucket(&coarse[from..to])
        })
        .collect()
}

fn fold_bucket(run: &[PeakBin]) -> PeakBin {
    let (lo, hi, sq) = run
        .iter()
        .fold((f32::MAX, f32::MIN, 0.0f64), |(lo, hi, sq), b| {
            (
                lo.min(b.lo),
                hi.max(b.hi),
                sq + (b.rms as f64) * (b.rms as f64),
            )
        });
    PeakBin {
        lo,
        hi,
        rms: (sq / run.len().max(1) as f64).sqrt() as f32,
    }
}

pub(crate) fn normalize_peaks(lanes: &mut [Vec<PeakBin>]) {
    let loudest = lanes
        .iter()
        .flatten()
        .fold(0.0f32, |m, b| m.max(b.lo.abs()).max(b.hi.abs()));
    if loudest <= 0.0 {
        return;
    }
    let curve = |v: f32| (v.abs() / loudest).powf(0.7).copysign(v);
    for b in lanes.iter_mut().flatten() {
        b.lo = curve(b.lo);
        b.hi = curve(b.hi);
        b.rms = curve(b.rms).min(b.lo.abs().max(b.hi.abs()));
    }
}

pub fn decode_window(
    locator: &Locator,
    position_secs: f64,
    device_rate: u32,
    frames: usize,
) -> Result<Vec<f32>, String> {
    if locator.path().is_none() {
        return Err("no decode window for a remote track".into());
    }

    let (mut src, _) = Source::open(locator, device_rate, None)?;
    if position_secs > 0.0 {
        let _ = src.seek(position_secs);
    }
    let mut out = Vec::with_capacity(frames * 2);
    let mut chunk = Vec::new();
    while out.len() < frames * 2 {
        chunk.clear();

        let more = src.next_chunk(device_rate, &mut chunk);
        out.extend_from_slice(&chunk);
        if !more {
            break;
        }
    }
    if out.is_empty() {
        return Err("no decodable audio".into());
    }
    Ok(out)
}

/// A track's name in the log. A plugin's comes with the source it's from.
fn logged(locator: &Locator) -> String {
    match locator {
        Locator::Plugin(stream) => format!("{} {}", stream.source, stream.key),
        _ => locator.label(),
    }
}

impl Source {
    fn open(
        locator: &Locator,
        device_rate: u32,
        span: Option<Span>,
    ) -> Result<(Source, TrackInfo), String> {
        let (source, info, _) = Source::open_titled(
            locator,
            LocalPlan::Direct,
            device_rate,
            span,
            crate::icy::no_titles(),
            crate::shared::no_stream(),
            crate::shared::no_refusal(),
            crate::shared::no_buffer(),
            Arc::new(AtomicBool::new(false)),
            LIVE_BUFFER_MIN_SECS,
            None,
        )?;

        Ok((source, info))
    }

    #[allow(clippy::too_many_arguments)]
    fn open_titled(
        locator: &Locator,
        local: LocalPlan,
        device_rate: u32,
        span: Option<Span>,
        on_title: TitleSink,
        on_stream: StreamSink,
        on_refusal: RefusalSink,
        on_buffer: BufferSink,
        interrupt: Arc<AtomicBool>,
        live_buffer_secs: u32,
        opener: Option<&Opener>,
    ) -> Result<(Source, TrackInfo, Option<StationInfo>), OpenError> {
        let began = Instant::now();
        let streamed = !matches!(locator, Locator::Local(_));

        let mut stated_secs = None;

        let mut ahead = None;

        let (mss, hint, origin, station, tape, live_ext) = match locator {
            Locator::Local(path) => {
                let mss = match local {
                    LocalPlan::Direct => {
                        let file = std::fs::File::open(path).map_err(OpenError::io)?;
                        MediaSourceStream::new(Box::new(file), Default::default())
                    }

                    LocalPlan::Ahead(loaded) => {
                        let crate::local::Loaded {
                            source,
                            ahead: held,
                        } = *loaded;
                        (on_buffer)(Arc::downgrade(&held.buffered));
                        ahead = Some(held);
                        MediaSourceStream::new(Box::new(source), Default::default())
                    }

                    LocalPlan::Failed(e) => return Err(e),
                };

                (
                    mss,
                    crate::codecs::extension(path).to_string(),
                    path.display().to_string(),
                    None,
                    None,
                    String::new(),
                )
            }

            Locator::Remote(remote) => {
                let (opened, station) =
                    crate::http::open(remote, on_title, on_stream, interrupt, live_buffer_secs)?;
                if let Some(buffered) = &opened.buffered {
                    (on_buffer)(Arc::downgrade(buffered));
                }
                let mss = MediaSourceStream::new(opened.source, Default::default());

                let hint = match remote.hint.is_empty() {
                    true => crate::http::extension_for(&station.content_type)
                        .unwrap_or("")
                        .to_string(),
                    false => remote.hint.clone(),
                };

                (
                    mss,
                    hint,
                    remote.url.clone(),
                    Some(station),
                    opened.tape,
                    String::new(),
                )
            }

            Locator::Placeholder => return Err("a placeholder has nothing to open".into()),

            Locator::Plugin(stream) => {
                let opener = opener.ok_or("no plugin opener")?;

                let opened = opener(stream)?;
                let hint = opened.hint.clone();

                log::info!(
                    "{}: the opener held the decode thread {:?}{}",
                    stream.source,
                    began.elapsed(),
                    match interrupt.load(Ordering::Relaxed) {
                        true => ", with a command waiting behind it",
                        false => "",
                    }
                );

                let origin = format!("{} {}", stream.source, stream.key);

                if stream.live {
                    let (source, tape) = crate::plugin::open_live(
                        stream,
                        opener,
                        opened,
                        on_stream,
                        interrupt,
                        live_buffer_secs,
                    )?;
                    let mss = MediaSourceStream::new(Box::new(source), Default::default());

                    (mss, hint.clone(), origin, None, Some(tape), hint)
                } else {
                    let (length, seekable) = (opened.length, opened.seekable);
                    stated_secs = opened
                        .duration_ms
                        .or(stream.duration_ms.map(u64::from))
                        .map(|ms| ms as f64 / 1000.0);

                    let (reader, buffered) = crate::plugin::reader_for(opened);
                    if let Some(buffered) = &buffered {
                        (on_buffer)(Arc::downgrade(buffered));
                    }

                    let source =
                        PluginSource::new(reader, length, seekable).with_recovery(Recovery {
                            stream: stream.clone(),
                            opener: Arc::clone(opener),
                            on_stream,
                            on_refusal,
                            on_buffer,
                            interrupt,
                        });
                    let mss = MediaSourceStream::new(Box::new(source), Default::default());

                    (mss, hint, origin, None, None, String::new())
                }
            }
        };

        let (source, info) = Source::build(
            mss,
            &hint,
            locator.label(),
            origin,
            device_rate,
            span,
            locator.path(),
            stated_secs,
            began,
            streamed,
            tape,
        )?;
        let mut source = source;
        source.live_ext = live_ext;
        source.ahead = ahead;

        Ok((source, info, station))
    }

    fn reopen_live(&self, at: u64, hint: &str) -> Result<(Source, TrackInfo), String> {
        let tape = self.tape.clone().ok_or("not a live stream")?;
        let mss = MediaSourceStream::new(
            Box::new(crate::http::live_source(&tape, at)),
            Default::default(),
        );

        let (mut source, info) = Source::build(
            mss,
            hint,
            self.name.clone(),
            self.origin.clone(),
            self.device_rate,
            None,
            None,
            None,
            Instant::now(),
            false,
            Some(tape),
        )?;
        source.live_ext = self.live_ext.clone();

        Ok((source, info))
    }

    #[allow(clippy::too_many_arguments)]
    fn build(
        mss: MediaSourceStream<'static>,
        hint: &str,
        name: String,
        origin: String,
        device_rate: u32,
        span: Option<Span>,
        path: Option<&Path>,
        outside_secs: Option<f64>,
        began: Instant,
        remote: bool,
        tape: Option<Arc<Tape>>,
    ) -> Result<(Source, TrackInfo), OpenError> {
        let probe_began = Instant::now();
        let format = guard_decode("probe", &origin, || crate::codecs::open(hint, mss))?
            .map_err(|e| OpenError::decode("probe", e))?;

        if remote {
            log::debug!(
                "stream open: probe settled in {:?}, {:?} into the open",
                probe_began.elapsed(),
                began.elapsed()
            );
        }

        let track = format
            .default_track(TrackType::Audio)
            .ok_or_else(|| OpenError::unsupported("no audio track"))?;
        let track_id = track.id;
        let time_base = track.time_base;

        let params = track
            .codec_params
            .as_ref()
            .and_then(|p| p.audio())
            .ok_or("no audio codec parameters")?;
        let sample_rate = params.sample_rate.ok_or("unknown sample rate")?;
        let channels = params.channels.as_ref().map(|c| c.count()).unwrap_or(2);

        let stated_frames = track.num_frames.filter(|n| *n > 0);
        let stated_secs = track
            .duration
            .filter(|dur| dur.get() > 0)
            .zip(time_base)
            .and_then(|(dur, tb)| tb.calc_time(Timestamp::from(dur.get() as i64)))
            .map(|t| t.as_secs_f64())
            .or_else(|| stated_frames.map(|n| n as f64 / sample_rate as f64));

        // A fragmented MP4 states its length only in the movie header; without it the track reads as zero seconds.
        // Local files only, since it rereads.
        let file_secs = stated_secs
            .or_else(|| path.and_then(rox_library::mp4::fragment_duration_secs))
            .or(outside_secs.filter(|secs| *secs > 0.0));
        let file_frames =
            stated_frames.or_else(|| file_secs.map(|s| (s * sample_rate as f64).round() as u64));

        let matroska = format.format_info().short_name == "matroska";
        let lead_in = LeadIn::of(params, track.delay.unwrap_or(0), sample_rate, matroska);

        let decoder = guard_decode("decoder setup", &origin, || {
            crate::codecs::registry().make_audio_decoder(params, &AudioDecoderOptions::default())
        })?
        .map_err(|e| OpenError::decode("decoder", e))?;

        // The span on the file's frame clock: cut after resampling, the boundary would miss by a sample or two.
        let span_frames = span.map(|s| SpanFrames {
            start: ms_frames(s.start_ms, sample_rate),
            end: s.end_ms.map(|end| ms_frames(end, sample_rate)),
        });

        let start_secs = span_frames.map_or(0.0, |sf| sf.start as f64 / sample_rate as f64);
        let (duration_secs, num_frames) = match span_frames {
            Some(sf) => {
                let frames = match sf.end {
                    Some(end) => Some(
                        end.min(file_frames.unwrap_or(u64::MAX))
                            .saturating_sub(sf.start),
                    ),
                    None => file_frames.map(|n| n.saturating_sub(sf.start)),
                };
                let secs = frames
                    .map(|n| n as f64 / sample_rate as f64)
                    .or_else(|| file_secs.map(|secs| (secs - start_secs).max(0.0)));
                (secs, frames)
            }
            None => (file_secs, file_frames),
        };

        let info = TrackInfo {
            name,
            duration_secs,
            num_frames,
            sample_rate,
            channels,
        };

        let total_frames = num_frames
            .map(|n| (n as f64 * device_rate as f64 / sample_rate as f64).round() as u64)
            .or_else(|| duration_secs.map(|secs| (secs * device_rate as f64).round() as u64));

        let mut source = Source {
            format,
            decoder,
            name: info.name.clone(),
            origin,
            poisoned: false,
            track_id,
            time_base,
            device_rate,
            resampler: Resampler::new(sample_rate, device_rate),
            scratch: Vec::new(),
            rg: gain::ReplayGain::default(),
            gain: 1.0,
            pos_frames: 0,
            total_frames,
            span: span_frames,
            src_frame: 0,
            opened_at: remote.then_some(began),
            tape,
            live_ext: String::new(),
            ahead: None,
            owed_seek: None,
            start_at: 0,
            early: None,
            lead_in,
        };

        // A Matroska track with an encoder's delay doesn't start at zero.
        if matroska
            && source.tape.is_none()
            && let Some(first) = source.seek_reader(0.0)
            && let Some(at) = time_base.and_then(|tb| tb.calc_time(first))
        {
            source.lead_in.first_stamped(at.as_secs_f64());
        }

        if let Some(start) = span_frames.map(|sf| sf.start).filter(|start| *start > 0)
            && source.seek_file_to_frame(start).is_none()
        {
            return Err(format!("seek to span start {start_secs}s failed").into());
        }

        Ok((source, info))
    }

    /// For a decode that never reaches a device, opened before its rate was known. Only right
    /// before the first chunk and without a span, since nothing already counted is rescaled.
    fn at_own_rate(mut self, info: &TrackInfo) -> Source {
        let rate = info.sample_rate;

        self.device_rate = rate;
        self.resampler = Resampler::new(rate, rate);
        self.total_frames = info.num_frames.or_else(|| {
            info.duration_secs
                .map(|secs| (secs * rate as f64).round() as u64)
        });

        self
    }

    fn level(&mut self, rg: gain::ReplayGain, rule: &gain::GainRule) {
        self.rg = rg;
        self.relevel(rule);
    }

    fn relevel(&mut self, rule: &gain::GainRule) {
        self.gain = rule.factor(self.rg);
    }

    fn remaining(&self) -> Option<u64> {
        self.total_frames
            .map(|total| total.saturating_sub(self.pos_frames))
    }

    fn span_left(&self) -> Option<u64> {
        self.span?.end.map(|end| end.saturating_sub(self.src_frame))
    }

    /// Decodes the first chunk behind a seek while what's in the ring still plays: a codec with
    /// long frames can take a while to get to where it lands.
    fn decode_early(&mut self, device_rate: u32) {
        if self.early.is_none() && self.gate_open() {
            let mut chunk = Vec::new();
            let more = self.decode_chunk(device_rate, &mut chunk);
            self.early = Some((chunk, more));
        }
    }

    fn next_chunk(&mut self, device_rate: u32, out: &mut Vec<f32>) -> bool {
        let from = out.len();
        let more = match self.early.take() {
            Some((chunk, more)) => {
                out.extend(chunk);
                more
            }
            None => self.decode_chunk(device_rate, out),
        };

        if let Some(tape) = self.tape.as_ref() {
            tape.note_audio((out.len() - from) as f64 / 2.0 / device_rate as f64);
        }

        gain::apply(&mut out[from..], self.gain);
        self.pos_frames += ((out.len() - from) / 2) as u64;

        if out.len() > from
            && let Some(began) = self.opened_at.take()
        {
            log::debug!(
                "stream open: first audio {:?} after the open began",
                began.elapsed()
            );
        }

        more
    }

    fn decode_chunk(&mut self, device_rate: u32, out: &mut Vec<f32>) -> bool {
        if self.span_left() == Some(0) {
            self.resampler.flush(out);
            return false;
        }

        if self.poisoned {
            return false;
        }
        loop {
            let read = {
                let (origin, format) = (&self.origin, &mut self.format);
                guard_decode("packet read", origin, || format.next_packet())
            };
            let Ok(read) = read else {
                self.poisoned = true;
                self.resampler.flush(out);
                return false;
            };
            let packet = match read {
                Ok(Some(p)) => p,
                Ok(None) => {
                    self.resampler.flush(out);
                    return false;
                }
                Err(e) => {
                    log::warn!("packet error, ending track: {e}");
                    self.resampler.flush(out);
                    return false;
                }
            };
            if packet.track_id != self.track_id {
                continue;
            }

            // A packet the decoder gives nothing for, as some do right after a seek, still
            // moves the count.
            if self.src_frame < self.start_at
                && let Some(at) = self.secs_of(packet.pts)
            {
                let at = at * self.resampler.src_rate() as f64;
                self.src_frame = self.src_frame.max(at.round() as u64);
            }

            let decoded = {
                let (origin, decoder, scratch) =
                    (&self.origin, &mut self.decoder, &mut self.scratch);
                guard_decode("decode", origin, || {
                    decoder.decode(&packet).map(|decoded| {
                        let frames = decoded.frames();
                        if frames == 0 {
                            return None;
                        }
                        let spec = decoded.spec();
                        let (rate, ch) = (spec.rate(), spec.channels().count());
                        scratch.resize(decoded.samples_interleaved(), 0.0);
                        decoded.copy_to_slice_interleaved(scratch);
                        Some((frames, rate, ch))
                    })
                })
            };
            let Ok(decoded) = decoded else {
                self.poisoned = true;
                self.resampler.flush(out);
                return false;
            };
            let (frames, rate, ch) = match decoded {
                Ok(Some(got)) => got,
                Ok(None) => continue,
                Err(Error::DecodeError(e)) => {
                    log::warn!("decode error, skipping packet: {e}");
                    continue;
                }
                Err(Error::IoError(e)) => {
                    log::warn!("io error, skipping packet: {e}");
                    continue;
                }
                Err(e) => {
                    log::error!("fatal decode error, ending track: {e}");
                    self.resampler.flush(out);
                    return false;
                }
            };

            if rate != self.resampler.src_rate() {
                self.resampler.flush(out);
                self.resampler = Resampler::new(rate, device_rate);
            }

            let mut stereo: Vec<f32> = match ch {
                2 => std::mem::take(&mut self.scratch),
                1 => {
                    let mut v = Vec::with_capacity(frames * 2);
                    for &s in &self.scratch {
                        v.push(s);
                        v.push(s);
                    }
                    v
                }
                n => {
                    let mut v = Vec::with_capacity(frames * 2);
                    for f in self.scratch.chunks_exact(n) {
                        v.push(f[0]);
                        v.push(f[1]);
                    }
                    v
                }
            };

            let start = self.span.map_or(0, |s| s.start).max(self.start_at);
            if self.src_frame < start {
                let skip = ((start - self.src_frame) as usize).min(frames);
                stereo.drain(..skip * 2);
                self.src_frame += skip as u64;
                if stereo.is_empty() {
                    if ch == 2 {
                        self.scratch = stereo;
                    }
                    continue;
                }
            }

            let have = (stereo.len() / 2) as u64;
            let ends = match self.span_left() {
                Some(left) if have >= left => {
                    stereo.truncate(left as usize * 2);
                    true
                }
                _ => false,
            };
            self.src_frame += (stereo.len() / 2) as u64;
            self.resampler.process(&stereo, out);
            if ends {
                self.resampler.flush(out);
            }
            if ch == 2 {
                self.scratch = stereo;
            }
            return !ends;
        }
    }

    fn wrap_ab(&mut self, a: u64, b: u64, eof: bool, out: &mut Vec<f32>) -> Option<f64> {
        if self.pos_frames < b && !eof {
            return None;
        }
        let over = self.pos_frames.saturating_sub(b) as usize * 2;
        out.truncate(out.len().saturating_sub(over));
        self.seek_to_frame(a as f64 / self.device_rate as f64)
    }

    /// False while the decoder's next read would wait on the disk, or a seek is still owed.
    fn gate_open(&self) -> bool {
        if self.owed_seek.is_some() {
            return false;
        }
        let Some(ahead) = &self.ahead else {
            return true;
        };

        let at = ahead.cursor.load(Ordering::Relaxed);
        if ahead.buffered.ready(at, at + GATE_BYTES) {
            return true;
        }

        ahead.buffered.prefer(at);
        false
    }

    /// A seek a command calls off is owed rather than lost, so it lands once the bytes come in.
    fn seek_owing(&mut self, secs: f64) -> Option<f64> {
        let landed = self.seek_to_frame(secs);

        self.owed_seek = (landed.is_none() && self.called_off()).then_some(secs);

        landed
    }

    fn called_off(&self) -> bool {
        self.ahead
            .as_ref()
            .is_some_and(|ahead| ahead.called_off.load(Ordering::Relaxed))
    }

    /// Lands on the frame at `secs`. The decoder comes down on a packet before it, and what it
    /// decodes up to there is dropped.
    fn seek_to_frame(&mut self, secs: f64) -> Option<f64> {
        let target = self.inside_track(secs).max(0.0);
        let rate = self.resampler.src_rate() as f64;
        let start = self.span.map_or(0, |span| span.start);
        let at = start + (target * rate).round() as u64;

        self.unless_called_off(|src| src.seek_file_to_frame(at))?;

        // Later than asked only when the decoder couldn't come down before the target.
        let landed = match self.src_frame > at {
            true => (self.src_frame - start) as f64 / rate,
            false => target,
        };
        self.pos_frames = (landed * self.device_rate as f64).round() as u64;

        Some(landed)
    }

    fn seek_file_to_frame(&mut self, at: u64) -> Option<f64> {
        let secs = at as f64 / self.resampler.src_rate() as f64;
        let landed = self.seek_file(self.lead_in.before(secs))?;
        self.start_at = at;

        Some(landed)
    }

    /// Lands at the start of the packet holding `secs`, or a few before it, for a caller that
    /// works from wherever it comes down.
    fn seek(&mut self, secs: f64) -> Option<f64> {
        self.unless_called_off(|src| src.seek_packet(secs))
    }

    /// Only a seek may be called off by a command: a packet read cut short would leave the
    /// decoder mid-frame.
    fn unless_called_off(&mut self, seek: impl FnOnce(&mut Self) -> Option<f64>) -> Option<f64> {
        if let Some(ahead) = &self.ahead {
            ahead.called_off.store(false, Ordering::Relaxed);
            ahead.armed.store(true, Ordering::Relaxed);
        }

        let landed = seek(self);

        if let Some(ahead) = &self.ahead {
            ahead.armed.store(false, Ordering::Relaxed);
        }

        landed
    }

    fn seek_packet(&mut self, secs: f64) -> Option<f64> {
        let secs = self.inside_track(secs);
        let Some(span) = self.span else {
            let landed = self.seek_file(secs)?;

            self.pos_frames = (landed * self.device_rate as f64).round() as u64;
            return Some(landed);
        };
        let rate = self.resampler.src_rate() as f64;
        let start = span.start as f64 / rate;

        let target = match span.end {
            Some(end) => (start + secs.max(0.0)).clamp(start, end as f64 / rate),
            None => start + secs.max(0.0),
        };
        let landed = self.seek_file(target)?;
        let rel = (landed - start).max(0.0);
        self.pos_frames = (rel * self.device_rate as f64).round() as u64;
        Some(rel)
    }

    /// A seek to the last frame fails and parks the reader at the end, so dragging the strip to its edge would end the track.
    fn inside_track(&self, secs: f64) -> f64 {
        let Some(total) = self.total_frames else {
            return secs;
        };
        let end = total as f64 / self.device_rate as f64 - SEEK_END_MARGIN_SECS;
        secs.min(end.max(0.0))
    }

    /// Where in the audio a container's timestamp is.
    fn secs_of(&self, ts: Timestamp) -> Option<f64> {
        let at = self.time_base?.calc_time(ts)?.as_secs_f64();

        Some(self.lead_in.heard(at))
    }

    fn seek_file(&mut self, secs: f64) -> Option<f64> {
        self.start_at = 0;
        self.early = None;

        let mut from = secs;
        let mut back = LATE_BACK_SECS;
        if self.lead_in.from_the_start(secs) {
            from = 0.0;
        } else if self.lead_in.matroska {
            from -= back;
        }
        let half_frame = 0.5 / self.resampler.src_rate() as f64;

        // Matroska comes down on the packet after the one asked for. Asked for anything but a
        // cluster's start, it goes on to the next cluster, and fails in the last one.
        let landed = loop {
            // The Matroska reader holds on to the packet its last seek found, and finds it again.
            if self.lead_in.matroska {
                let (origin, format) = (&self.origin, &mut self.format);
                let _ = guard_decode("packet read", origin, || format.next_packet());
            }

            let landed = self
                .seek_reader(self.lead_in.stamp(from))
                .map(|stamp| self.secs_of(stamp).unwrap_or(from.max(0.0)));
            let in_time = landed.is_some_and(|at| at <= secs.max(0.0) + half_frame);
            let final_try = !self.lead_in.matroska || self.poisoned || self.called_off();
            if in_time || final_try || from <= 0.0 {
                let Some(landed) = landed else {
                    log::warn!("seek to {secs:.3} s failed");
                    return None;
                };

                break landed;
            }

            from = (secs - back).max(0.0);
            back *= 2.0;
        };

        let (origin, decoder) = (&self.origin, &mut self.decoder);
        if guard_decode("decoder reset", origin, || decoder.reset()).is_err() {
            self.poisoned = true;
            return None;
        }

        // Re-arm, don't rebuild: the sinc table costs 1.5 ms, and an A-B wrap pays this every pass.
        self.resampler.reset();
        self.src_frame = (landed * self.resampler.src_rate() as f64).round() as u64;

        Some(landed)
    }

    /// The timestamp of the packet the reader comes down on.
    fn seek_reader(&mut self, secs: f64) -> Option<Timestamp> {
        let time = Time::try_from_secs_f64(secs).unwrap_or(Time::ZERO);

        let (origin, format, track_id) = (&self.origin, &mut self.format, self.track_id);
        let seeked = guard_decode("seek", origin, || {
            format.seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time,
                    track_id: Some(track_id),
                },
            )
        });
        let Ok(seeked) = seeked else {
            self.poisoned = true;
            return None;
        };

        match seeked {
            Ok(seeked) => Some(seeked.actual_ts),
            Err(e) => {
                log::debug!("seek to {secs:.3} s failed: {e}");

                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::failure::Why;
    use crate::plugin::Opened;
    use std::path::PathBuf;
    use std::sync::atomic::AtomicU64;
    use std::sync::mpsc;

    use rox_library::locator::Remote;

    use crate::icy::IcyTitle;

    fn local(path: impl Into<PathBuf>) -> Locator {
        Locator::Local(path.into())
    }

    fn test_engine(n: usize) -> Engine {
        engine_over(
            (0..n)
                .map(|i| Locator::Local(PathBuf::from(format!("t{i}"))))
                .collect(),
        )
    }

    fn engine_over(locators: Vec<Locator>) -> Engine {
        engine_with_ring(locators, 8).0
    }

    fn engine_with_ring(locators: Vec<Locator>, frames: usize) -> (Engine, rtrb::Consumer<f32>) {
        let shared = Arc::new(Shared::new(locators.len()));
        let (producer, consumer) = rtrb::RingBuffer::<f32>::new(frames * 2);
        let (_tx, rx) = mpsc::channel::<Cmd>();
        let engine = Engine::new(
            StartQueue {
                locators,
                ..StartQueue::default()
            },
            shared,
            producer,
            48000,
            rx,
        );

        (engine, consumer)
    }

    #[test]
    fn order_tail_ranks_what_it_knows_and_leaves_the_rest() {
        let mut engine = test_engine(6);
        engine.pos = 1;
        let ids: Vec<u64> = engine.order.iter().map(|e| e.id).collect();
        engine.order_tail(&[ids[5], ids[3]]);
        let after: Vec<u64> = engine.order.iter().map(|e| e.id).collect();
        assert_eq!(
            after,
            vec![ids[0], ids[1], ids[5], ids[3], ids[2], ids[4]],
            "ranked entries lead in the given order, the rest keep theirs"
        );

        assert_eq!(&after[..2], &ids[..2]);
        assert_eq!(engine.pos, 1);
    }

    #[test]
    fn order_tail_with_nothing_ranked_changes_nothing() {
        let mut engine = test_engine(4);
        engine.pos = 0;
        let before: Vec<u64> = engine.order.iter().map(|e| e.id).collect();
        engine.order_tail(&[]);
        let after: Vec<u64> = engine.order.iter().map(|e| e.id).collect();
        assert_eq!(before, after);
        engine.order_tail(&[9999]);
        assert_eq!(
            before,
            engine.order.iter().map(|e| e.id).collect::<Vec<_>>()
        );
    }

    #[test]
    fn order_tail_at_the_end_of_the_queue_is_a_no_op() {
        let mut engine = test_engine(2);
        engine.pos = 1;
        let before: Vec<u64> = engine.order.iter().map(|e| e.id).collect();
        assert!(!engine.order_tail(&[before[0]]));
        assert_eq!(
            before,
            engine.order.iter().map(|e| e.id).collect::<Vec<_>>()
        );
    }

    #[test]
    fn order_tail_reaches_the_pre_rolled_next_track() {
        let mut e = test_engine(5);
        set_audible(&e, 1);
        e.pos = 2;
        let moved_runahead = e.order_tail(&[4]);
        let after: Vec<u64> = e.order.iter().map(|en| en.id).collect();
        assert_eq!(
            after,
            vec![0, 1, 4, 2, 3],
            "the slot right after the audible entry is part of the reorder"
        );
        assert!(
            moved_runahead,
            "the open source is no longer the next track, so the caller reopens"
        );

        assert_eq!(e.pos, 1);
        assert_eq!(e.order[e.pos + 1].id, 4);
    }

    #[test]
    fn order_tail_keeps_the_runahead_when_the_next_slot_holds() {
        let mut e = test_engine(5);
        set_audible(&e, 1);
        e.pos = 2;
        let moved_runahead = e.order_tail(&[2, 4]);
        assert!(
            !moved_runahead,
            "the pre-rolled track is still next, so no reopen"
        );
        assert_eq!(e.order[e.pos].id, 2, "cursor stays on its own entry");
        assert_eq!(
            e.order.iter().map(|en| en.id).collect::<Vec<_>>(),
            vec![0, 1, 2, 4, 3]
        );
    }

    #[test]
    fn order_tail_mid_track_never_asks_for_a_reopen() {
        let mut e = test_engine(5);
        set_audible(&e, 2);
        e.pos = 2;
        let moved_runahead = e.order_tail(&[4, 3]);
        assert!(!moved_runahead);
        assert_eq!(e.pos, 2, "the playing entry stays put");
        assert_eq!(
            e.order.iter().map(|en| en.id).collect::<Vec<_>>(),
            vec![0, 1, 2, 4, 3]
        );
    }

    #[test]
    fn set_shuffle_off_reaches_the_pre_rolled_next_track() {
        let mut e = test_engine(5);
        set_audible(&e, 1);
        e.pos = 2;

        e.order.swap(2, 4);
        let moved_runahead = e.set_shuffle(false);
        assert_eq!(
            e.order.iter().map(|en| en.id).collect::<Vec<_>>(),
            vec![0, 1, 2, 3, 4]
        );
        assert!(moved_runahead, "the open source was entry 4, now not next");
        assert_eq!(e.pos, 1);
    }

    #[test]
    fn set_shuffle_off_resumes_after_the_audible_track() {
        let mut e = test_engine(6);
        set_audible(&e, 3);
        e.pos = 1;
        let shuffled = [0, 3, 5, 1, 2, 4];
        e.order
            .sort_by_key(|en| shuffled.iter().position(|&id| id == en.id));
        e.set_shuffle(false);
        assert_eq!(
            e.order.iter().map(|en| en.id).collect::<Vec<_>>(),
            vec![0, 3, 4, 5, 1, 2],
            "pool order picks up after 3, the skipped tracks trail"
        );
        assert_eq!(e.order[e.pos + 1].idx, 4);
    }

    #[test]
    fn a_start_that_leads_leaves_nothing_behind_it() {
        let (producer, _consumer) = rtrb::RingBuffer::<f32>::new(8);
        let (_tx, rx) = mpsc::channel();
        let e = Engine::new(
            StartQueue {
                locators: (0..4)
                    .map(|i| Locator::Local(PathBuf::from(format!("t{i}"))))
                    .collect(),
                start: 2,
                leads: true,
                ..StartQueue::default()
            },
            Arc::new(Shared::new(4)),
            producer,
            48_000,
            rx,
        );

        assert_eq!(e.start, 0);
        assert_eq!(
            e.order.iter().map(|en| en.id).collect::<Vec<_>>(),
            vec![2, 0, 1, 3]
        );
    }

    #[test]
    fn no_shuffle_moves_what_was_queued_by_hand() {
        let queued = |e: &Engine| -> Vec<u64> { e.order[1..3].iter().map(|en| en.id).collect() };
        let mut e = test_engine(8);
        set_audible(&e, 0);
        e.pos = 0;

        // Queued last, so pool order alone would send them to the end.
        for id in [7, 6] {
            let at = e.order.iter().position(|en| en.id == id).unwrap();
            let mut entry = e.order.remove(at);
            entry.explicit = true;
            e.order.insert(if id == 7 { 1 } else { 2 }, entry);
        }
        assert_eq!(queued(&e), [7, 6]);

        e.set_shuffle(true);
        assert_eq!(queued(&e), [7, 6], "random");

        e.order_tail(&[5, 6, 4]);
        assert_eq!(queued(&e), [7, 6], "similar");
        assert_eq!(e.order[3].id, 5);

        e.shuffle_groups();
        assert_eq!(queued(&e), [7, 6], "albums");

        e.set_shuffle(false);
        assert_eq!(
            e.order.iter().map(|en| en.id).collect::<Vec<_>>(),
            vec![0, 7, 6, 1, 2, 3, 4, 5],
            "off, the rest is back in its own order"
        );
    }

    #[test]
    fn a_wrapped_shuffle_leaves_heard_picks_where_the_order_puts_them() {
        let mut e = test_engine(4);
        e.loop_mode = LoopMode::All;
        e.order[2].explicit = true;
        set_audible(&e, 3);
        e.pos = 3;

        e.set_shuffle(false);
        assert_eq!(
            e.order.iter().map(|en| en.id).collect::<Vec<_>>(),
            vec![0, 1, 2, 3]
        );
    }

    #[test]
    fn order_tail_wraps_to_the_front_under_loop_all() {
        let mut e = test_engine(4);
        e.loop_mode = LoopMode::All;

        set_audible(&e, 3);
        e.pos = 0;
        let moved_runahead = e.order_tail(&[2]);
        assert_eq!(
            e.order.iter().map(|en| en.id).collect::<Vec<_>>(),
            vec![2, 0, 1, 3],
            "the wrapped tail is the whole order except the audible entry"
        );
        assert!(
            moved_runahead,
            "the pre-rolled entry 0 is no longer first, so the caller reopens"
        );

        assert_eq!(e.pos, 3);
        assert_eq!(e.order[0].id, 2);
    }

    #[test]
    fn set_shuffle_wraps_to_the_front_under_loop_all() {
        let mut e = test_engine(4);
        e.loop_mode = LoopMode::All;
        set_audible(&e, 3);
        e.pos = 3;
        e.order.swap(0, 2);
        let moved_runahead = e.set_shuffle(false);
        assert!(!moved_runahead, "nothing ran ahead, so nothing reopens");
        assert_eq!(
            e.order.iter().map(|en| en.id).collect::<Vec<_>>(),
            vec![0, 1, 2, 3],
            "shuffle off sorts the wrapped tail back to pool order"
        );
        assert_eq!(e.pos, 3);
    }

    #[test]
    fn shuffle_groups_keeps_albums_whole_and_finishes_the_one_playing() {
        let mut e = test_engine(10);

        set_groups(
            &mut e,
            &[
                Some(1),
                Some(1),
                Some(1),
                Some(2),
                Some(2),
                None,
                Some(3),
                Some(3),
                Some(3),
                None,
            ],
        );
        set_audible(&e, 1);
        e.pos = 1;

        e.shuffle_groups();

        let order: Vec<usize> = e.order.iter().map(|en| en.idx).collect();
        assert_eq!(order[..3], [0, 1, 2], "the playing album finishes first");

        for album in [vec![3, 4], vec![6, 7, 8]] {
            let at = order.iter().position(|idx| *idx == album[0]).unwrap();
            assert_eq!(order[at..at + album.len()], album[..], "{order:?}");
        }
        let mut sorted = order.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..10).collect::<Vec<_>>(), "nothing lost");
    }

    #[test]
    fn shuffle_groups_plays_out_the_album_from_where_it_stands() {
        let mut e = test_engine(6);
        set_groups(&mut e, &[Some(1); 6]);

        let scattered = [3, 5, 0, 4, 1, 2];
        e.order
            .sort_by_key(|en| scattered.iter().position(|&idx| idx == en.idx));
        set_audible(&e, 3);
        e.pos = 0;

        e.shuffle_groups();

        assert_eq!(
            e.order.iter().map(|en| en.idx).collect::<Vec<_>>(),
            vec![3, 4, 5, 0, 1, 2],
            "on from the playing track, the skipped ones trailing"
        );
    }

    #[test]
    fn order_tail_leaves_a_runahead_that_already_reached_the_ring() {
        let mut e = test_engine(5);
        set_audible(&e, 1);
        e.pos = 2;
        set_runahead_ringed(&mut e, 2);
        let moved_runahead = e.order_tail(&[4]);
        assert!(
            !moved_runahead,
            "no reopen, so nothing the listener hears is cut"
        );
        assert_eq!(
            e.order.iter().map(|en| en.id).collect::<Vec<_>>(),
            vec![0, 1, 2, 4, 3],
            "entry 2 keeps the slot its samples are queued for"
        );
        assert_eq!(e.pos, 2, "the cursor still points at its own entry");
    }

    #[test]
    fn a_reorder_during_a_boundary_fade_leaves_the_incoming_track_alone() {
        let fx = Fixtures::new("fade-reorder");
        let mut e = engine_over(vec![
            local(fx.wav("a.wav", 0.2)),
            local(fx.wav("b.wav", 0.2)),
        ]);
        e.insert(
            None,
            vec![local("c"), local("d")],
            Vec::new(),
            Vec::new(),
            Vec::new(),
            false,
        );

        let src = e.open_at(0).expect("the fixture opens");
        set_audible(&e, 0);
        e.pos = 1;
        e.fade = Some(Fade::new(src, 4_800));
        let moved_runahead = e.order_tail(&[1, 3]);
        assert!(
            !moved_runahead,
            "the incoming track keeps playing, so nothing reopens"
        );
        assert_eq!(
            e.order.iter().map(|en| en.id).collect::<Vec<_>>(),
            vec![0, 1, 3, 2],
            "entry 1 is audible in the mix and stays, the rest reorders"
        );
        assert_eq!(e.pos, 1);
    }

    #[test]
    fn an_ab_loop_wraps_on_b_and_comes_back_to_a() {
        let fx = Fixtures::new("ab-wrap");
        let path = fx.wav("t.wav", 2.0);
        let rate = 48_000u32;
        let a_secs = 0.5;
        let a = (a_secs * rate as f64) as u64;
        let b = rate as u64;

        let (mut probe, _) = Source::open(&local(&path), rate, None).expect("the fixture opens");
        probe.seek_to_frame(a_secs).expect("the probe lands on A");
        let mut want = Vec::new();
        while want.len() < 128 {
            assert!(
                probe.next_chunk(rate, &mut want),
                "half a second in, 2 s to go"
            );
        }
        want.truncate(128);

        let (mut src, _) = Source::open(&local(&path), rate, None).expect("the fixture opens");
        let mut out = Vec::new();
        let mut played: Vec<f32> = Vec::new();
        let mut wraps = 0;
        let mut cut = None;

        while played.len() / 2 < 4 * rate as usize {
            out.clear();
            let more = src.next_chunk(rate, &mut out);
            match src.wrap_ab(a, b, !more, &mut out) {
                Some(landed) => {
                    wraps += 1;
                    cut.get_or_insert(played.len() / 2 + out.len() / 2);
                    assert_eq!(landed, a_secs, "the wrap lands on A");
                }
                None => assert!(more, "a loop set means the source never runs out"),
            }
            played.extend_from_slice(&out);
        }

        assert!(
            wraps >= 5,
            "0.5 s sections across 4 s of output, got {wraps}"
        );
        assert_eq!(
            cut,
            Some(b as usize),
            "the overshoot comes off, so the cut is on B rather than a packet past it"
        );
        let after: Vec<f32> = played[b as usize * 2..][..128].to_vec();
        assert!(
            after.iter().any(|s| s.abs() > 1e-4),
            "the window after the wrap is music, not silence"
        );
        assert!(
            after
                .iter()
                .zip(&want)
                .all(|(got, want)| (got - want).abs() < 1e-5),
            "what plays after the wrap is what plays at A"
        );
    }

    #[test]
    fn an_ab_loop_wraps_at_eof_instead_of_ending_the_track() {
        let fx = Fixtures::new("ab-eof");
        let path = fx.wav("t.wav", 2.0);
        let rate = 48_000u32;
        let a = (1.5 * rate as f64) as u64;
        let b = (2.1 * rate as f64) as u64;
        let (mut src, _) = Source::open(&local(&path), rate, None).expect("the fixture opens");

        let mut out = Vec::new();
        let landed = loop {
            out.clear();
            let more = src.next_chunk(rate, &mut out);
            let wrapped = src.wrap_ab(a, b, !more, &mut out);
            if !more {
                break wrapped.expect("EOF with a section set wraps");
            }
            assert!(wrapped.is_none(), "nothing to wrap short of B");
        };

        assert!((landed - 1.5).abs() < 0.05, "back on A, got {landed}");
        out.clear();
        assert!(
            src.next_chunk(rate, &mut out),
            "and the decoder carries on from there"
        );
    }

    #[test]
    fn the_ab_snapshot_round_trips_and_clears() {
        let mut e = test_engine(2);
        assert_eq!(e.shared.ab(), None, "nothing loops on a fresh engine");

        e.ab = Some(AbLoop {
            track: 0,
            a: 48_000,
            b: 96_000,
        });
        e.publish_ab();
        let (a, b) = e.shared.ab().expect("the section is published");
        assert!(
            (a - 1.0).abs() < 1e-9 && (b - 2.0).abs() < 1e-9,
            "{a} to {b}"
        );

        e.clear_ab();
        assert_eq!(e.shared.ab(), None, "and clearing it is heard downstream");
    }

    #[test]
    fn a_relative_seek_stays_inside_a_looping_section() {
        assert_eq!(seek_in_loop(14.0, 12.0, 18.0), 14.0);

        assert_eq!(seek_in_loop(9.0, 12.0, 18.0), 12.0, "before A stops at A");
        assert_eq!(seek_in_loop(12.0, 12.0, 18.0), 12.0);

        assert_eq!(seek_in_loop(18.0, 12.0, 18.0), 12.0, "B is the wrap point");
        assert_eq!(
            seek_in_loop(20.0, 12.0, 18.0),
            14.0,
            "past B carries on from A"
        );
        assert_eq!(
            seek_in_loop(27.0, 12.0, 18.0),
            15.0,
            "more than a lap past B"
        );
    }

    #[test]
    fn a_seek_out_of_the_section_clears_it_and_one_inside_keeps_it() {
        let fx = Fixtures::new("ab-seek");
        let mut e = engine_over(vec![local(fx.wav("a.wav", 4.0))]);
        let source = ready_to_skip(&mut e, 0);
        e.ab = Some(AbLoop {
            track: 0,
            a: 48_000,
            b: 144_000,
        });
        e.publish_ab();

        let source = e.seek_to(source, 2.0);
        assert!(source.is_some(), "the seek stays on the track");
        assert!(
            e.shared.ab().is_some(),
            "a seek inside the section leaves it alone"
        );

        let _ = e.seek_to(source, 3.5);
        assert_eq!(
            e.shared.ab(),
            None,
            "and a seek past B is how you leave the section"
        );
    }

    #[test]
    fn a_seek_to_a_keeps_the_section_when_the_decoder_lands_before_it() {
        let fx = Fixtures::new("ab-seek-a");
        let mut e = engine_over(vec![local(fx.wav("a.wav", 4.0))]);
        // The 48 kHz file's frames don't line up with this device rate, so A sits between two.
        e.device_rate = 44_100;
        let source = ready_to_skip(&mut e, 0);
        e.ab = Some(AbLoop {
            track: 0,
            a: 44_101,
            b: 132_300,
        });
        e.publish_ab();
        let (a, _) = e.shared.ab().expect("the section is published");

        let source = e.seek_to(source, a);
        assert!(source.is_some(), "the seek stays on the track");
        assert!(e.shared.ab().is_some(), "a seek to A is inside the section");
    }

    #[test]
    fn a_skip_clears_the_section() {
        let mut e = test_engine(2);
        e.ab = Some(AbLoop {
            track: 0,
            a: 0,
            b: 48_000,
        });
        e.publish_ab();

        e.clear_ab();

        assert!(e.ab.is_none(), "the engine's own copy goes");
        assert_eq!(e.shared.ab(), None, "and so does the published one");
    }

    #[test]
    fn a_section_holds_the_boundary_fade_shut() {
        let mut e = test_engine(2);
        set_groups(&mut e, &[None, None]);
        e.fade_secs = 4.0;
        assert!(
            e.window_open(Some(480_000), Some(48_000)),
            "a second from the end of an ungrouped boundary, the window opens"
        );
        e.ab = Some(AbLoop {
            track: e.idx,
            a: 0,
            b: 48_000,
        });
        assert!(
            !e.window_open(Some(480_000), Some(48_000)),
            "with a section on this track it stays shut"
        );
    }

    struct Fixtures(PathBuf);

    impl Drop for Fixtures {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    impl Fixtures {
        fn new(name: &str) -> Fixtures {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir()
                .join(format!("rox-playback-{name}-{}-{n}", std::process::id()));
            std::fs::create_dir_all(&dir).expect("fixture directory");
            Fixtures(dir)
        }

        fn wav(&self, name: &str, secs: f64) -> PathBuf {
            self.wav_at(name, secs, 48_000)
        }

        fn wav_at(&self, name: &str, secs: f64, rate: u32) -> PathBuf {
            let frames = (secs * rate as f64) as u32;
            let data_len = frames * 4;
            let mut out: Vec<u8> = Vec::with_capacity(44 + data_len as usize);
            out.extend_from_slice(b"RIFF");
            out.extend_from_slice(&(36 + data_len).to_le_bytes());
            out.extend_from_slice(b"WAVEfmt ");
            out.extend_from_slice(&16u32.to_le_bytes());
            out.extend_from_slice(&1u16.to_le_bytes());
            out.extend_from_slice(&2u16.to_le_bytes());
            out.extend_from_slice(&rate.to_le_bytes());
            out.extend_from_slice(&(rate * 4).to_le_bytes());
            out.extend_from_slice(&4u16.to_le_bytes());
            out.extend_from_slice(&16u16.to_le_bytes());
            out.extend_from_slice(b"data");
            out.extend_from_slice(&data_len.to_le_bytes());
            for i in 0..frames {
                let t = i as f64 * 440.0 * std::f64::consts::TAU / rate as f64;
                let s = (t.sin() * 8000.0) as i16;
                out.extend_from_slice(&s.to_le_bytes());
                out.extend_from_slice(&s.to_le_bytes());
            }
            let path = self.0.join(name);
            std::fs::write(&path, out).expect("writing the fixture");
            path
        }

        fn missing(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }

    fn ready_to_skip(e: &mut Engine, consumed: u64) -> Option<Source> {
        let source = e.open_at(0);
        assert!(source.is_some(), "the fixture opens");
        e.shared.playing.store(true, Ordering::Relaxed);
        e.shared.frames_consumed.store(consumed, Ordering::Relaxed);
        e.shared.flush_ack.store(u64::MAX, Ordering::Release);
        source
    }

    fn set_audible(engine: &Engine, track: usize) {
        engine.shared.frames_consumed.store(10, Ordering::Relaxed);
        let mut segments = engine.shared.segments.lock().unwrap();
        segments.clear();
        segments.push(Segment {
            at_frame: 0,
            track,
            track_frame: 0,
            speed: 1.0,
        });
    }

    fn set_runahead_ringed(engine: &mut Engine, track: usize) {
        engine.pushed_playable = 30;
        engine.shared.segments.lock().unwrap().push(Segment {
            at_frame: 20,
            track,
            track_frame: 0,
            speed: 1.0,
        });
    }

    #[test]
    fn a_faded_in_track_is_already_playing_when_the_clock_flips() {
        let mut engine = test_engine(2);
        engine.pushed_playable = 100_000;
        let info = TrackInfo {
            name: "t1".into(),
            duration_secs: Some(200.0),
            num_frames: Some(9_600_000),
            sample_rate: 48_000,
            channels: 2,
        };

        engine.adopt(1, info, 0, 96_000);
        let flip = 100_000 + 96_000;

        assert_eq!(engine.shared.position_at(flip, 48_000), Some((1, 2.0)));
        assert_eq!(
            engine.shared.position_at(flip + 48_000, 48_000),
            Some((1, 3.0))
        );
    }

    #[test]
    fn the_nap_is_half_the_ring_and_a_quarter_under_a_hold() {
        let full = 48_000;
        assert_eq!(
            ring_nap(full, 48_000, false, false),
            StdDuration::from_millis(250)
        );
        assert_eq!(
            ring_nap(full / 5, 48_000, false, false),
            StdDuration::from_millis(50)
        );
        assert_eq!(
            ring_nap(full / 5, 48_000, true, false),
            StdDuration::from_millis(25)
        );
    }

    #[test]
    fn the_nap_is_capped_on_a_station_and_floored_on_a_dry_ring() {
        assert_eq!(ring_nap(48_000, 48_000, false, true), MARKS_REFRESH);
        assert_eq!(ring_nap(0, 48_000, false, false), MIN_NAP);
        assert_eq!(
            ring_nap(48_000, 0, false, false),
            IDLE_NAP,
            "a silly rate can't divide by zero"
        );
    }

    #[test]
    fn prune_keeps_newest_reached_and_all_future() {
        let mut segments = vec![
            Segment {
                at_frame: 0,
                track: 0,
                track_frame: 0,
                speed: 1.0,
            },
            Segment {
                at_frame: 100,
                track: 1,
                track_frame: 0,
                speed: 1.0,
            },
            Segment {
                at_frame: 200,
                track: 2,
                track_frame: 0,
                speed: 1.0,
            },
            Segment {
                at_frame: 300,
                track: 3,
                track_frame: 0,
                speed: 1.0,
            },
        ];

        prune_segments(&mut segments, 150);
        let ats: Vec<u64> = segments.iter().map(|s| s.at_frame).collect();
        assert_eq!(ats, vec![100, 200, 300]);
    }

    #[test]
    fn prune_before_any_segment_keeps_all() {
        let mut segments = vec![
            Segment {
                at_frame: 100,
                track: 0,
                track_frame: 0,
                speed: 1.0,
            },
            Segment {
                at_frame: 200,
                track: 1,
                track_frame: 0,
                speed: 1.0,
            },
        ];
        prune_segments(&mut segments, 50);
        assert_eq!(segments.len(), 2);
    }

    #[test]
    fn remove_non_runahead_entry_shifts_cursor_no_flush() {
        let mut e = test_engine(5);
        set_audible(&e, 0);
        e.pos = 0;
        let removed_runahead = e.remove(3);
        assert!(!removed_runahead, "a future entry is not the runahead");
        assert_eq!(e.pos, 0, "cursor before the removal is unaffected");
        assert_eq!(e.order.len(), 4);
    }

    #[test]
    fn remove_audible_entry_is_refused() {
        let mut e = test_engine(5);
        set_audible(&e, 2);
        e.pos = 3;
        let removed_runahead = e.remove(2);
        assert!(!removed_runahead);
        assert_eq!(e.order.len(), 5, "audible entry stays");
    }

    #[test]
    fn remove_runahead_reports_and_reanchors() {
        let mut e = test_engine(5);
        set_audible(&e, 2);
        e.pos = 3;
        let removed_runahead = e.remove(3);
        assert!(
            removed_runahead,
            "the pre-decoded next track is the runahead"
        );

        assert_eq!(e.pos, 2);
        assert_eq!(e.order.len(), 4);
    }

    #[test]
    fn remove_many_reports_runahead_when_cursor_dropped() {
        let mut e = test_engine(6);
        set_audible(&e, 2);
        e.pos = 3;
        let removed_runahead = e.remove_many(&[3, 5]);
        assert!(removed_runahead);
        assert_eq!(e.order[e.pos].id, 2);
    }

    #[test]
    fn remove_many_no_runahead_when_cursor_kept() {
        let mut e = test_engine(6);
        set_audible(&e, 2);
        e.pos = 3;
        let removed_runahead = e.remove_many(&[4, 5]);
        assert!(!removed_runahead);
        assert_eq!(e.order[e.pos].id, 3);
    }

    #[test]
    fn insert_carries_groups_into_pool_and_snapshot() {
        let mut e = test_engine(2);
        let at = e.insert(
            Some(0),
            vec![local("a"), local("b"), local("c")],
            vec![Some(7), Some(7), None],
            Vec::new(),
            Vec::new(),
            true,
        );
        assert_eq!(at, Some(1));
        let snap = e.shared.queue_snapshot();
        let groups: Vec<Option<u64>> = snap.entries.iter().map(|en| en.group).collect();
        assert_eq!(groups, vec![None, Some(7), Some(7), None, None]);
    }

    #[test]
    fn a_continuation_batch_appends_behind_the_cursor() {
        let mut e = test_engine(4);
        e.pos = 2;
        let before: Vec<u64> = e.order.iter().map(|en| en.id).collect();
        let at = e.insert(
            None,
            vec![local("c0"), local("c1")],
            vec![Some(9), Some(9)],
            Vec::new(),
            Vec::new(),
            false,
        );
        assert_eq!(at, Some(4), "the batch lands at the end of the order");
        assert_eq!(e.pos, 2, "the playing entry never moves for an append");
        let after: Vec<u64> = e.order.iter().map(|en| en.id).collect();
        assert_eq!(&after[..4], &before[..], "nothing already queued shifted");
        let snap = e.shared.queue_snapshot();

        assert!(
            snap.entries[4..].iter().all(|en| !en.explicit),
            "an appended batch is context"
        );
        assert_eq!(e.queue.len(), 6);
        assert_eq!(e.groups[4..], [Some(9), Some(9)]);
        assert_eq!(e.shared.tracks.lock().unwrap().len(), 6);
    }

    #[test]
    fn a_batch_landing_under_shuffle_joins_the_upcoming_order() {
        let mut e = test_engine(4);
        e.pos = 2;
        e.insert(
            None,
            vec![local("c0"), local("c1"), local("c2"), local("c3")],
            Vec::new(),
            Vec::new(),
            Vec::new(),
            false,
        );
        let head: Vec<u64> = e.order[..=e.pos].iter().map(|en| en.id).collect();
        e.order_tail(&[6, 4]);
        assert_eq!(
            e.order[..=e.pos].iter().map(|en| en.id).collect::<Vec<_>>(),
            head
        );
        let upcoming: Vec<u64> = e.order[e.pos + 1..].iter().map(|en| en.id).collect();
        assert_eq!(
            upcoming,
            vec![6, 4, 3, 5, 7],
            "appended entries rank alongside the ones that were already queued"
        );
    }

    #[test]
    fn appending_to_a_played_out_queue_names_the_track_to_wake_into() {
        let mut e = test_engine(2);
        e.pos = 1;
        let at = e.insert(
            None,
            vec![local("c0")],
            Vec::new(),
            Vec::new(),
            Vec::new(),
            false,
        );
        assert_eq!(at, Some(2), "the first appended entry is what plays next");
        assert_eq!(e.order[at.unwrap()].idx, 2);
    }

    #[test]
    fn an_entry_id_is_its_pool_index() {
        let mut e = test_engine(3);
        e.insert(
            Some(1),
            vec![local("a"), local("b")],
            Vec::new(),
            Vec::new(),
            Vec::new(),
            true,
        );
        e.remove(3);
        e.insert(
            None,
            vec![local("c")],
            Vec::new(),
            Vec::new(),
            Vec::new(),
            false,
        );

        assert_eq!(e.queue.len(), 6);
        assert!(e.order.iter().all(|entry| entry.id == entry.idx as u64));
    }

    #[test]
    fn insert_pads_missing_groups_with_none() {
        let mut e = test_engine(1);
        e.insert(
            None,
            vec![local("a"), local("b")],
            vec![Some(3)],
            vec![gain::ReplayGain {
                track_db: Some(-6.0),
                ..gain::ReplayGain::default()
            }],
            vec![Some(Span {
                start_ms: 1_000,
                end_ms: Some(3_000),
            })],
            false,
        );
        let snap = e.shared.queue_snapshot();
        assert_eq!(snap.entries[1].group, Some(3));
        assert_eq!(snap.entries[2].group, None);
        assert_eq!(e.gains[1].track_db, Some(-6.0));
        assert_eq!(e.gains[2], gain::ReplayGain::default());
        assert_eq!(e.spans[1].map(|s| s.start_ms), Some(1_000));
        assert_eq!(e.spans[2], None);
    }

    fn set_groups(engine: &mut Engine, groups: &[Option<u64>]) {
        engine.groups = groups.to_vec();
        engine.groups.resize(engine.queue.len(), None);
    }

    #[test]
    fn album_contiguous_boundary_keeps_its_splice() {
        let mut e = test_engine(3);
        set_groups(&mut e, &[Some(1), Some(1), Some(2)]);
        assert!(
            !e.fades_between(0, 1),
            "same album, same splice gapless always made"
        );
        assert!(e.fades_between(1, 2), "a different album is a cut");
    }

    #[test]
    fn ungrouped_boundaries_fade() {
        let mut e = test_engine(3);
        set_groups(&mut e, &[None, None, Some(1)]);
        assert!(e.fades_between(0, 1));
        assert!(e.fades_between(1, 2), "one side ungrouped still fades");
    }

    #[test]
    fn fading_albums_takes_the_record_s_own_splices_too() {
        let mut e = test_engine(2);
        set_groups(&mut e, &[Some(1), Some(1)]);
        assert!(!e.fades_between(0, 1), "off by default, the splice stands");
        e.fade_albums = true;
        assert!(e.fades_between(0, 1));
    }

    #[test]
    fn repeat_one_never_fades_into_itself() {
        let mut e = test_engine(1);
        set_groups(&mut e, &[None]);
        e.loop_mode = LoopMode::One;
        assert_eq!(e.next_pos(), Some(0));
        assert!(!e.fades_between(0, 0));
        e.fade_albums = true;
        assert!(!e.fades_between(0, 0));
    }

    #[test]
    fn next_pos_follows_the_loop_mode() {
        let mut e = test_engine(3);
        e.pos = 2;
        assert_eq!(e.next_pos(), None, "played out with looping off");
        e.loop_mode = LoopMode::All;
        assert_eq!(e.next_pos(), Some(0), "repeat-all wraps to the top");
        e.loop_mode = LoopMode::One;
        assert_eq!(e.next_pos(), Some(2), "repeat-one stays put");
        e.loop_mode = LoopMode::Off;
        e.pos = 0;
        assert_eq!(e.next_pos(), Some(1));
    }

    #[test]
    fn fade_window_never_takes_more_than_half_a_track() {
        let mut e = test_engine(2);
        e.fade_secs = 8.0;
        assert_eq!(e.fade_window(Some(4 * 48_000)), 2 * 48_000);
        assert_eq!(e.fade_window(Some(300 * 48_000)), 8 * 48_000);
    }

    #[test]
    fn zero_seconds_disables_the_fade_entirely() {
        let mut e = test_engine(2);
        set_groups(&mut e, &[None, None]);
        e.fade_secs = 0.0;
        assert!(!e.window_open(Some(100), Some(0)));
    }

    #[test]
    fn fade_opens_inside_the_window_and_not_before() {
        let mut e = test_engine(2);
        set_groups(&mut e, &[None, None]);
        e.fade_secs = 2.0;
        let total = Some(60 * 48_000);
        assert!(!e.window_open(total, Some(3 * 48_000)));
        assert!(e.window_open(total, Some(48_000)));
    }

    #[test]
    fn fade_stays_shut_for_album_tracks_and_armed_stops() {
        let mut e = test_engine(2);
        e.fade_secs = 2.0;
        let (total, left) = (Some(60 * 48_000), Some(48_000));
        set_groups(&mut e, &[Some(9), Some(9)]);
        assert!(!e.window_open(total, left));
        set_groups(&mut e, &[Some(9), Some(4)]);
        assert!(e.window_open(total, left));
        e.stop_after = true;
        assert!(!e.window_open(total, left));
    }

    #[test]
    fn a_track_of_unknown_length_never_opens_a_window() {
        let mut e = test_engine(2);
        set_groups(&mut e, &[None, None]);
        e.fade_secs = 2.0;
        assert!(!e.window_open(None, None));
    }

    #[test]
    fn a_skip_that_lands_publishes_its_fade() {
        let fx = Fixtures::new("skip-lands");
        let mut e = engine_over(vec![
            local(fx.wav("a.wav", 4.0)),
            local(fx.wav("b.wav", 4.0)),
        ]);
        e.fade_secs = 4.0;
        let source = ready_to_skip(&mut e, 48_000);

        let after = e.skip_to(source, 1, false, None);
        assert!(after.is_some(), "the second fixture opens");
        assert!(e.fade.is_some(), "the track left is under the new one");

        assert_eq!(e.shared.fade_len.load(Ordering::Acquire), 96_000);
        let (progress, back) = e.shared.crossfade().expect("the transport shows it");
        assert_eq!(progress, 0.0, "the cut landed right on the window");
        assert!(!back);
    }

    #[test]
    fn a_seek_right_after_a_skip_seeks_the_track_skipped_to() {
        let fx = Fixtures::new("skip-then-seek");
        let mut e = engine_over(vec![
            local(fx.wav("a.wav", 4.0)),
            local(fx.wav("b.wav", 4.0)),
        ]);
        e.fade_secs = 4.0;
        let source = ready_to_skip(&mut e, 48_000);

        let source = e.skip_to(source, 1, false, None);
        assert_eq!(
            e.audible_pos(),
            0,
            "under the fade the clock hasn't flipped yet"
        );

        let source = e.seek_to(source, 1.0);
        assert!(source.is_some());
        assert_eq!(e.idx, 1, "the seek stayed on the track skipped to");
        assert_eq!(e.audible_pos(), 1, "and the cut made it the one heard");
        assert!(e.fade.is_none(), "a seek cuts the fade");
    }

    #[test]
    fn any_other_adopt_forgets_the_skip() {
        let fx = Fixtures::new("skip-forgotten");
        let mut e = engine_over(vec![
            local(fx.wav("a.wav", 1.0)),
            local(fx.wav("b.wav", 1.0)),
        ]);
        let source = ready_to_skip(&mut e, 0);

        let _ = e.skip_to(source, 1, false, None);
        assert_eq!(e.navigated, Some(1));

        let _ = e.open_at(0);
        assert_eq!(e.navigated, None);
    }

    #[test]
    fn only_a_navigation_publishes_its_open() {
        let fx = Fixtures::new("opening");
        fx.wav("a.wav", 1.0);
        fx.wav("b.wav", 1.0);
        let mut e = engine_over(vec![plugin("a.wav"), plugin("b.wav")]);

        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let (shared, noted, serves) = (
            Arc::clone(&e.shared),
            Arc::clone(&seen),
            fixture_opener(&fx, Default::default()),
        );
        e.opener = Some(Arc::new(move |stream| {
            noted.lock().unwrap().push(shared.opening());
            serves(stream)
        }));

        let source = e.open_start();
        let _ = e.skip_to(source, 1, false, None);
        let _ = e.open_at(0);

        assert_eq!(*seen.lock().unwrap(), vec![Some(0), Some(1), None]);
        assert_eq!(
            e.shared.opening(),
            None,
            "and it clears when the open is done"
        );
    }

    #[test]
    fn a_skip_to_a_dead_end_leaves_no_fade_behind() {
        let fx = Fixtures::new("skip-dead-end");
        let mut e = engine_over(vec![
            local(fx.wav("a.wav", 4.0)),
            local(fx.missing("gone.wav")),
        ]);
        e.fade_secs = 4.0;
        let source = ready_to_skip(&mut e, 48_000);

        let after = e.skip_to(source, 1, false, None);
        assert!(after.is_none());
        assert!(e.fade.is_none());

        assert_eq!(e.shared.fade_len.load(Ordering::Acquire), 0);
        assert!(e.shared.crossfade().is_none());
    }

    fn engine_under(root: &Path, locators: Vec<Locator>) -> Engine {
        let mut e = engine_over(locators);
        e.roots = vec![root.to_path_buf()];
        e
    }

    #[test]
    fn a_missing_file_is_skipped_and_says_why() {
        let fx = Fixtures::new("missing-skip");
        let mut e = engine_under(
            &fx.0,
            vec![
                local(fx.missing("gone.wav")),
                local(fx.wav("b.wav", 1.0)),
                local(fx.missing("also-gone.wav")),
            ],
        );

        assert!(e.open_at(0).is_some());
        assert_eq!(e.pos, 1, "b.wav played over the skip");
        assert_eq!(e.halt, None);
        assert_eq!(
            e.shared.take_failure(),
            Some(Failure::Skipped {
                track: "gone.wav".into(),
                why: Why::Missing,
            })
        );
        assert_eq!(
            e.shared.take_refusal(),
            None,
            "a stream's channel stays quiet"
        );

        assert!(e.open_at(2).is_none());
        assert_eq!(e.halt, None, "one bad file at the end just ends the queue");
        assert_eq!(
            e.shared.take_failure(),
            Some(Failure::Skipped {
                track: "also-gone.wav".into(),
                why: Why::Missing,
            })
        );
    }

    #[test]
    fn a_queue_under_a_missing_root_stops_on_its_first_track() {
        let fx = Fixtures::new("missing-root");
        let root = fx.0.join("Media");
        let mut e = engine_under(
            &root,
            (1..=4)
                .map(|n| local(root.join(format!("Album/{n}.wav"))))
                .collect(),
        );

        assert!(e.open_at(0).is_none());
        assert_eq!(e.halt, Some(Halt::Due(0)), "stopped on the first track");
        assert_eq!(
            e.shared.take_failure(),
            Some(Failure::Folder {
                root: root.clone(),
                track: "1.wav".into(),
            }),
            "named after the first track, so nothing after it was tried"
        );
        assert_eq!(e.shared.take_failure(), None);
    }

    #[test]
    fn a_queue_under_an_empty_mount_point_stops_on_its_first_track() {
        let fx = Fixtures::new("empty-root");
        let root = fx.0.join("Media");
        std::fs::create_dir_all(&root).unwrap();
        let mut e = engine_under(
            &root,
            vec![
                local(fx.wav("before.wav", 0.25)),
                local(root.join("Album/1.wav")),
                local(root.join("Album/2.wav")),
            ],
        );

        assert!(e.open_at(1).is_none());
        assert_eq!(e.halt, Some(Halt::Due(1)));
        assert_eq!(
            e.shared.take_failure(),
            Some(Failure::Folder {
                root,
                track: "1.wav".into(),
            })
        );
    }

    #[test]
    fn three_unreadable_tracks_in_a_row_stop_on_the_third() {
        let fx = Fixtures::new("unreadable-run");
        let mut e = engine_under(
            &fx.0,
            vec![
                local(fx.missing("1.wav")),
                local(fx.missing("2.wav")),
                local(fx.missing("3.wav")),
                local(fx.wav("4.wav", 0.25)),
            ],
        );

        assert!(e.open_at(0).is_none(), "4.wav never opens");
        assert_eq!(e.halt, Some(Halt::Due(2)), "stopped on the third");
        assert_eq!(
            e.shared.take_failure(),
            Some(Failure::Run {
                count: 3,
                track: "3.wav".into(),
                why: Why::Missing,
            })
        );
    }

    #[test]
    fn two_unreadable_tracks_skip_on_to_the_next() {
        let fx = Fixtures::new("unreadable-pair");
        let mut e = engine_under(
            &fx.0,
            vec![
                local(fx.missing("1.wav")),
                local(fx.missing("2.wav")),
                local(fx.wav("3.wav", 0.25)),
            ],
        );

        assert!(e.open_at(0).is_some());
        assert_eq!((e.pos, e.halt), (2, None));
        assert!(matches!(
            e.shared.take_failure(),
            Some(Failure::Skipped { track, .. }) if track == "2.wav"
        ));
    }

    #[test]
    fn a_file_that_isnt_audio_says_rox_cant_read_it() {
        let fx = Fixtures::new("not-audio");
        let junk = fx.0.join("notes.mp3");
        std::fs::write(&junk, b"these are liner notes, not audio").unwrap();
        let mut e = engine_under(&fx.0, vec![local(junk), local(fx.wav("b.wav", 0.25))]);

        assert!(e.open_at(0).is_some());
        assert_eq!(
            e.shared.take_failure(),
            Some(Failure::Skipped {
                track: "notes.mp3".into(),
                why: Why::Unsupported,
            })
        );
    }

    #[test]
    fn a_truncated_file_says_its_damaged() {
        let fx = Fixtures::new("truncated");
        let whole = std::fs::read(fx.wav("whole.wav", 0.25)).unwrap();
        let cut = fx.0.join("cut.wav");
        std::fs::write(&cut, &whole[..30]).unwrap();
        let mut e = engine_under(&fx.0, vec![local(cut), local(fx.wav("b.wav", 0.25))]);

        assert!(e.open_at(0).is_some());
        assert_eq!(
            e.shared.take_failure(),
            Some(Failure::Skipped {
                track: "cut.wav".into(),
                why: Why::Damaged,
            })
        );
    }

    #[test]
    fn refused_streams_skip_as_before_and_never_stop_the_queue() {
        let fx = Fixtures::new("streams-refused");
        let mut e = engine_under(
            &fx.0,
            vec![
                plugin("a.wav"),
                plugin("b.wav"),
                plugin("c.wav"),
                plugin("d.wav"),
                local(fx.wav("e.wav", 0.25)),
            ],
        );

        assert!(e.open_at(0).is_some(), "the local file after them opens");
        assert_eq!((e.pos, e.halt), (4, None));
        assert_eq!(
            e.shared.take_refusal(),
            Some((3, "no plugin opener".into()))
        );
        assert_eq!(
            e.shared.take_failure(),
            None,
            "streams aren't local failures"
        );
        for i in 0..4 {
            assert_eq!(e.shared.stream_state(i), Some(StreamState::Dropped));
        }
    }

    #[test]
    fn a_halt_plays_out_holds_paused_and_retries_the_same_track() {
        let fx = Fixtures::new("halt-retry");
        let root = fx.0.join("Media");
        let parked = fx.0.join("parked");
        std::fs::create_dir_all(parked.join("Album")).unwrap();
        let tone = fx.wav("tone.wav", 0.25);
        std::fs::copy(&tone, parked.join("Album/1.wav")).unwrap();
        std::fs::copy(&tone, parked.join("Album/2.wav")).unwrap();

        let locators = vec![
            local(tone.clone()),
            local(root.join("Album/1.wav")),
            local(root.join("Album/2.wav")),
        ];
        let roots = vec![root.clone()];
        let mut run = Running::configured(locators, move |e| e.roots = roots);

        let shared = Arc::clone(&run.shared);
        wait_for("the stop to hold", || {
            run.pump();
            !shared.playing.load(Ordering::Relaxed)
        });
        assert!(!shared.ended.load(Ordering::Relaxed), "held, not ended");
        assert_eq!(run.audible(), Some(1), "on the track that wouldn't open");
        assert!(matches!(
            shared.take_failure(),
            Some(Failure::Folder { track, .. }) if track == "1.wav"
        ));

        // The drive comes back.
        std::fs::rename(&parked, &root).unwrap();
        send_queued(&run, Cmd::Retry);
        wait_for("the retried track to open", || {
            run.pump();
            shared.tracks.lock().unwrap()[1].is_some()
        });
        assert!(shared.playing.load(Ordering::Relaxed));

        run.play_out();
        assert_eq!(shared.take_failure(), None);
        run.quit();
    }

    #[test]
    fn a_retry_while_the_folder_is_still_gone_stops_again() {
        let fx = Fixtures::new("halt-retry-gone");
        let root = fx.0.join("Media");
        let roots = vec![root.clone()];
        let mut run = Running::configured(
            vec![local(root.join("1.wav")), local(root.join("2.wav"))],
            move |e| e.roots = roots,
        );

        let shared = Arc::clone(&run.shared);
        wait_for("the stop to hold", || {
            run.pump();
            !shared.playing.load(Ordering::Relaxed)
        });
        assert!(shared.take_failure().is_some());

        send_queued(&run, Cmd::TogglePause);
        wait_for("the second stop to hold", || {
            run.pump();
            shared.failure_pending.load(Ordering::Acquire)
                && !shared.playing.load(Ordering::Relaxed)
        });
        assert!(matches!(
            shared.take_failure(),
            Some(Failure::Folder { track, .. }) if track == "1.wav"
        ));
        assert_eq!(run.audible(), Some(0), "still on the first track");
        run.quit();
    }

    #[test]
    fn a_placeholder_is_stepped_over_without_a_word() {
        let fx = Fixtures::new("placeholder-skip");
        let mut e = engine_over(vec![
            local(fx.wav("a.wav", 1.0)),
            Locator::Placeholder,
            local(fx.wav("b.wav", 1.0)),
            Locator::Placeholder,
        ]);

        assert!(e.open_at(1).is_some());
        assert_eq!(e.pos, 2, "b.wav opened in its place");
        assert_eq!(e.shared.take_refusal(), None);
        assert_eq!(e.shared.stream_state(1), None, "no Opening or Dropped");

        assert!(e.open_at(3).is_none(), "nothing after it");
        assert_eq!(e.shared.take_refusal(), None, "an end with nothing to say");
        assert_eq!(e.shared.stream_state(3), None);
    }

    #[test]
    fn a_boundary_with_nothing_left_to_fade_splices_instead() {
        let fx = Fixtures::new("boundary-empty");
        let mut e = engine_over(vec![
            local(fx.wav("a.wav", 4.0)),
            local(fx.wav("b.wav", 4.0)),
        ]);
        e.fade_secs = 4.0;
        let mut src = e.open_at(0).expect("the fixture opens");

        src.pos_frames = src.total_frames.expect("wav states its length");
        assert_eq!(src.remaining(), Some(0));

        let after = e.start_boundary_fade(Some(src));
        assert!(after.is_some(), "the old source drives on");
        assert!(e.fade.is_none(), "no one-frame pseudo fade");
        assert_eq!(e.shared.fade_len.load(Ordering::Acquire), 0);
        assert_eq!(e.pos, 0, "the next track wasn't opened early");
    }

    #[test]
    fn the_wind_back_discards_flush_drift_and_a_short_landing() {
        assert_eq!(skip_fade_discard(0, 0, 48_000), Some(0));

        assert_eq!(skip_fade_discard(1_200, 4_800, 48_000), Some(6_000));

        assert_eq!(skip_fade_discard(100, -4_800, 48_000), Some(0));
        assert_eq!(skip_fade_discard(0, 96_000, 48_000), None);
    }

    #[test]
    fn a_track_shorter_than_the_fade_closes_it_at_its_own_end() {
        let fx = Fixtures::new("short-track");
        let path = fx.wav("a.wav", 4.0);
        let mut e = engine_over(vec![local(&path)]);
        let (src, _) = Source::open(&local(&path), 48_000, None).expect("the fixture opens");

        let mut fade = Fade::new(src, 12 * 48_000);
        fade.done = 5 * 48_000;
        e.fade = Some(fade);

        e.close_fade_fast();
        let fade = e.fade.as_ref().expect("still mixing, just not for long");

        assert_eq!(fade.len, 5 * 48_000 + 960);
    }

    #[test]
    fn dropping_an_unmixed_fade_takes_its_publish_with_it() {
        let fx = Fixtures::new("drop-fade");
        let path = fx.wav("a.wav", 4.0);
        let mut e = engine_over(vec![local(&path)]);
        let (src, _) = Source::open(&local(&path), 48_000, None).expect("the fixture opens");
        e.fade = Some(Fade::new(src, 96_000));
        e.publish_fade(0, 96_000, false);

        e.drop_fade();
        assert!(e.fade.is_none());
        assert_eq!(e.shared.fade_len.load(Ordering::Acquire), 0);
        assert!(e.shared.crossfade().is_none());
    }

    #[test]
    fn a_nan_crossfade_setting_reads_as_off() {
        assert_eq!(crossfade_secs(f32::NAN), 0.0);
        assert_eq!(crossfade_secs(-3.0), 0.0);
        assert_eq!(crossfade_secs(4.5), 4.5);
        assert_eq!(crossfade_secs(90.0), CROSSFADE_MAX_SECS);

        let mut e = test_engine(2);
        set_groups(&mut e, &[None, None]);
        e.fade_secs = crossfade_secs(f32::NAN);
        assert!(!e.window_open(Some(100), Some(0)));
    }

    #[test]
    fn a_stop_with_nothing_to_cue_still_pauses() {
        let mut e = test_engine(2);
        e.pos = 1;
        e.stop_after = true;
        e.stop_pending = true;
        assert_eq!(e.land_stop(), None, "played out, nothing to cue");
        assert!(!e.shared.playing.load(Ordering::Relaxed), "the stop landed");
        assert!(!e.stop_pending, "and it only lands once");
        assert!(!e.stop_after, "the last track playing out counts as fired");
        assert!(e.shared.take_stop_fired());
    }

    #[test]
    fn a_stop_mid_queue_pauses_and_names_what_play_resumes() {
        let mut e = test_engine(3);
        e.pos = 1;
        e.stop_after = true;
        e.stop_pending = true;
        assert_eq!(e.land_stop(), Some(2));
        assert!(!e.shared.playing.load(Ordering::Relaxed));
    }

    #[test]
    fn a_stop_that_lands_disarms_itself_once() {
        let mut e = test_engine(3);
        e.stop_after = true;
        e.stop_pending = true;
        e.land_stop();

        assert!(!e.stop_after, "the next track's end plays on");
        assert!(e.shared.take_stop_fired(), "the player hears it fired");
        assert!(!e.shared.take_stop_fired(), "and hears it once");
    }

    #[test]
    fn a_stop_pauses_after_one_track_and_play_runs_through_the_rest() {
        let fx = Fixtures::new("stop-after-once");
        let locators = ["a.wav", "b.wav", "c.wav"]
            .map(|name| local(fx.wav(name, 0.25)))
            .to_vec();
        let mut run = Running::configured(locators, |e| e.stop_after = true);

        let shared = Arc::clone(&run.shared);
        wait_for("the stop to land", || {
            run.pump();
            !shared.playing.load(Ordering::Relaxed)
        });
        assert!(shared.take_stop_fired());
        assert!(!shared.ended.load(Ordering::Relaxed), "paused, not ended");

        send_queued(&run, Cmd::TogglePause);
        run.play_out();
        assert!(shared.tracks.lock().unwrap()[2].is_some(), "c.wav played");
        assert!(!shared.take_stop_fired(), "nothing was left armed");
        run.quit();
    }

    #[test]
    fn a_pause_a_skip_and_a_seek_leave_an_armed_stop_armed() {
        let fx = Fixtures::new("stop-after-held");
        let locators = ["a.wav", "b.wav", "c.wav"]
            .map(|name| local(fx.wav(name, 0.5)))
            .to_vec();
        let mut run = Running::configured(locators, |e| e.stop_after = true);
        let shared = Arc::clone(&run.shared);

        send_now(&run, Cmd::TogglePause);
        wait_for("the pause", || !shared.playing.load(Ordering::Relaxed));
        send_now(&run, Cmd::TogglePause);
        send_now(&run, Cmd::Next);
        send_queued(&run, Cmd::Seek(0.1));
        assert!(!shared.take_stop_fired(), "none of them fired it");

        wait_for("the stop to land", || {
            run.pump();
            shared.stop_fired.load(Ordering::Acquire)
        });
        assert!(!shared.playing.load(Ordering::Relaxed));
        assert!(
            shared.tracks.lock().unwrap()[1].is_some(),
            "it landed after the skip"
        );
        run.quit();
    }

    #[test]
    fn a_stop_disarmed_during_the_drain_rolls_on() {
        let mut e = test_engine(3);
        e.pos = 1;
        e.stop_after = false;
        e.stop_pending = true;
        assert_eq!(e.land_stop(), Some(2));
        assert!(e.shared.playing.load(Ordering::Relaxed), "no pause landed");
        assert!(!e.shared.take_stop_fired(), "nothing fired");
    }

    #[test]
    fn a_skip_into_a_draining_ring_lets_the_ending_finish() {
        let fx = Fixtures::new("skip-draining");
        let mut e = engine_over(vec![
            local(fx.wav("a.wav", 1.0)),
            local(fx.wav("b.wav", 1.0)),
        ]);

        for _ in 0..8 {
            e.producer.push(0.25).expect("room in the test ring");
        }
        e.pushed_playable = 1_000;
        e.shared.playing.store(true, Ordering::Relaxed);
        e.shared.frames_consumed.store(996, Ordering::Relaxed);
        e.shared.flush_ack.store(u64::MAX, Ordering::Release);
        let seq = e.shared.flush_seq.load(Ordering::Acquire);

        let after = e.skip_to(None, 1, false, None);
        assert!(after.is_some(), "the second fixture opens");
        assert_eq!(
            e.shared.flush_seq.load(Ordering::Acquire),
            seq,
            "no cut, so the backend keeps what it's holding"
        );
        assert_eq!(e.pushed_playable, 1_000, "the tail still counts as pushed");

        let segments = e.shared.segments.lock().unwrap();
        assert_eq!(segments.last().map(|s| s.at_frame), Some(1_000));
    }

    #[test]
    fn a_skip_out_of_a_drained_ring_still_cuts() {
        let fx = Fixtures::new("skip-drained");
        let mut e = engine_over(vec![
            local(fx.wav("a.wav", 1.0)),
            local(fx.wav("b.wav", 1.0)),
        ]);
        e.pushed_playable = 1_000;
        e.shared.frames_consumed.store(1_000, Ordering::Relaxed);
        e.shared.flush_ack.store(u64::MAX, Ordering::Release);
        let seq = e.shared.flush_seq.load(Ordering::Acquire);

        assert!(e.skip_to(None, 1, false, None).is_some());
        assert!(e.shared.flush_seq.load(Ordering::Acquire) > seq, "cut");
    }

    #[test]
    fn a_skip_with_a_landing_opens_the_track_there() {
        let fx = Fixtures::new("skip-landing");
        let mut e = engine_over(vec![
            local(fx.wav("a.wav", 1.0)),
            local(fx.wav("b.wav", 3.0)),
        ]);
        e.pushed_playable = 1_000;
        e.shared.frames_consumed.store(1_000, Ordering::Relaxed);
        e.shared.flush_ack.store(u64::MAX, Ordering::Release);

        let src = e
            .skip_to(None, 1, false, Some(1.5))
            .expect("the second fixture opens");

        let landed = src.pos_frames;
        assert_eq!(landed, 72_000, "a second and a half in");
        let segments = e.shared.segments.lock().unwrap();
        let last = segments.last().expect("the skip registered its track");
        assert_eq!(last.track, 1);
        assert_eq!(last.track_frame, landed);
        drop(segments);
        let src = e
            .skip_to(None, 0, false, None)
            .expect("the first fixture opens");
        assert_eq!(src.pos_frames, 0);
        let segments = e.shared.segments.lock().unwrap();
        assert_eq!(segments.last().map(|s| s.track_frame), Some(0));
    }

    #[test]
    fn a_seek_out_of_the_ended_state_reopens_the_finished_track() {
        let fx = Fixtures::new("seek-ended");
        let mut e = engine_over(vec![
            local(fx.wav("a.wav", 1.0)),
            local(fx.wav("b.wav", 1.0)),
        ]);
        e.pos = 1;
        e.pushed_playable = 96_000;
        e.shared.frames_consumed.store(96_000, Ordering::Relaxed);
        e.shared.flush_ack.store(u64::MAX, Ordering::Release);
        e.shared.ended.store(true, Ordering::Relaxed);

        let after = e.seek_to(None, 0.5);

        assert!(after.is_some(), "the finished track opens again");
        assert!(
            !e.shared.ended.load(Ordering::Relaxed),
            "playing again, so nothing downstream still reads as finished"
        );
        assert_eq!(e.pos, 1, "the seek stays on the track that was showing");

        let segments = e.shared.segments.lock().unwrap();
        let landed = segments.last().map(|s| s.track_frame).expect("a segment");
        assert!(
            landed.abs_diff(24_000) < 4_800,
            "the clock lands where the click asked, half a second in, got {landed}"
        );
    }

    #[test]
    fn a_seek_to_the_very_end_lands_inside_the_track() {
        let fx = Fixtures::new("seek-edge");
        let path = fx.wav("a.wav", 1.0);
        for target in [1.0, 1.5, 60.0] {
            let (mut src, info) =
                Source::open(&local(&path), 48_000, None).expect("the fixture opens");
            let landed = src.seek(target).expect("a seek inside the track");
            assert!(
                landed < info.duration_secs.expect("the fixture states its length"),
                "seeking to {target} landed on {landed}, at or past the end"
            );
            let mut chunk = Vec::new();
            assert!(
                src.next_chunk(48_000, &mut chunk) && !chunk.is_empty(),
                "seeking to {target} left the track with audio to play"
            );
        }
    }

    fn span(start_ms: u32, end_ms: Option<u32>) -> Span {
        Span { start_ms, end_ms }
    }

    fn decode_all(path: &PathBuf, span: Option<Span>) -> Vec<f32> {
        let (mut src, _) = Source::open(&local(path), 48_000, span).expect("the fixture opens");

        drain_source(&mut src)
    }

    fn drain_source(src: &mut Source) -> Vec<f32> {
        let mut out = Vec::new();
        let mut chunk = Vec::new();
        loop {
            chunk.clear();
            let more = src.next_chunk(48_000, &mut chunk);
            out.extend_from_slice(&chunk);
            if !more {
                break;
            }
        }

        out
    }

    #[test]
    fn a_remote_open_reads_the_same_track_as_the_file() {
        let fx = Fixtures::new("remote-transparency");
        let path = fx.wav("tone.wav", 2.0);
        let bytes = std::fs::read(&path).expect("the fixture is readable");
        let served = crate::http::testing::Fake::serving(bytes, "audio/wav");

        let (mut local, local_info) =
            Source::open(&local(&path), 48_000, None).expect("the file opens");

        let url = Locator::Remote(Remote {
            url: "http://example.invalid/tone.wav".into(),
            headers: Vec::new(),
            hint: String::new(),
            live: false,
        });
        let (mut remote, remote_info) =
            crate::http::testing::with_transport(served, || Source::open(&url, 48_000, None))
                .expect("the stream opens");

        assert_eq!(remote_info.name, local_info.name, "same display name");
        assert_eq!(remote_info.sample_rate, local_info.sample_rate);
        assert_eq!(remote_info.channels, local_info.channels);
        assert_eq!(remote_info.num_frames, local_info.num_frames);
        assert_eq!(remote_info.duration_secs, local_info.duration_secs);

        assert_eq!(drain_source(&mut remote), drain_source(&mut local));
    }

    #[test]
    fn a_station_title_reaches_the_published_slot() {
        let fx = Fixtures::new("icy-title");
        let path = fx.wav("stream.wav", 1.0);
        let wav = std::fs::read(&path).expect("the fixture is readable");

        const METAINT: usize = 8192;
        let fake = live_fake(
            &wav,
            METAINT,
            &["Aphex Twin - Xtal", "Aphex Twin - Xtal", "Autechre - Rae"],
        );

        let url = Locator::Remote(Remote {
            url: "http://example.invalid/stream".into(),
            headers: Vec::new(),
            hint: "wav".into(),
            live: true,
        });
        let mut e = engine_over(vec![url]);

        let shared = Arc::clone(&e.shared);
        let opened = crate::http::testing::with_transport(fake.clone(), || {
            let mut src = e.open_at(0).expect("the stream opens");

            let opened = shared.title_rev();

            let mut chunk = Vec::new();
            for _ in 0..10_000 {
                chunk.clear();
                if !src.next_chunk(48_000, &mut chunk) {
                    break;
                }
            }

            opened
        });

        assert_eq!(
            shared.live_title(0),
            Some(IcyTitle {
                artist: "Autechre".into(),
                title: "Rae".into(),
            }),
            "the last song the station named"
        );
        assert_eq!(
            shared.title_rev() - opened,
            2,
            "two songs, not one per metadata block"
        );
    }

    #[test]
    fn a_station_description_reaches_the_published_slot() {
        let fx = Fixtures::new("icy-headers");
        let path = fx.wav("stream.wav", 0.25);
        let wav = std::fs::read(&path).expect("the fixture is readable");

        let mut fake = live_fake(&wav, 8192, &["Jazz Forever - the standards"]);
        {
            let f = Arc::get_mut(&mut fake).unwrap();
            f.station = crate::http::StationInfo {
                name: "Jazz Forever".into(),
                genre: "Jazz".into(),
                bitrate_kbps: 128,
                homepage: "https://jazzforever.example".into(),
                description: "All the standards, all night".into(),
                content_type: String::new(),
            };
        }

        let url = Locator::Remote(Remote {
            url: "http://example.invalid/stream".into(),
            headers: Vec::new(),
            hint: "wav".into(),
            live: true,
        });
        let mut e = engine_over(vec![url]);

        let shared = Arc::clone(&e.shared);
        crate::http::testing::with_transport(fake, || {
            e.open_at(0).expect("the stream opens");
        });

        let info = shared
            .station_info(0)
            .expect("the station described itself");
        assert_eq!(info.name, "Jazz Forever");
        assert_eq!(info.genre, "Jazz");
        assert_eq!(info.bitrate_kbps, 128);
        assert_eq!(info.homepage, "https://jazzforever.example");
        assert_eq!(info.content_type, "audio/wav", "the codec the row records");

        assert_eq!(shared.title_rev(), 3, "the description moves the revision");
        assert_eq!(shared.stream_state(0), Some(StreamState::Live));
    }

    fn station(url: &str) -> Locator {
        Locator::Remote(Remote {
            url: url.into(),
            headers: Vec::new(),
            hint: "wav".into(),
            live: true,
        })
    }

    fn hosted(url: &str) -> Locator {
        Locator::Remote(Remote {
            url: url.into(),
            headers: Vec::new(),
            hint: "wav".into(),
            live: false,
        })
    }

    fn live_fake(wav: &[u8], metaint: usize, titles: &[&str]) -> Arc<crate::http::testing::Fake> {
        let mut served = wav.to_vec();
        served.resize(wav.len() * 2, 0);

        let body = crate::http::testing::interleave(&served, metaint, titles);
        let mut fake = crate::http::testing::Fake::serving(body, "audio/wav");
        {
            let f = Arc::get_mut(&mut fake).unwrap();
            f.live = true;
            f.metaint = Some(metaint);

            f.pace = Some((StdDuration::from_millis(1), 1024));
        }

        fake
    }

    fn decode_until_titled(e: &Engine, src: &mut Source, chunk: &mut Vec<f32>) {
        for _ in 0..500 {
            if e.shared.live_title(0).is_some() {
                break;
            }
            chunk.clear();
            if !src.next_chunk(48_000, chunk) {
                break;
            }
        }

        assert!(
            e.shared.live_title(0).is_some(),
            "the fixture never carried a metadata block"
        );
    }

    #[test]
    fn pausing_a_live_station_keeps_the_connection_and_the_ring() {
        const METAINT: usize = 4096;
        let fx = Fixtures::new("live-pause");
        let path = fx.wav("stream.wav", 2.0);
        let wav = std::fs::read(&path).expect("the fixture is readable");
        let fake = live_fake(&wav, METAINT, &["Boards of Canada - Roygbiv"]);

        let (mut e, ring) = engine_with_ring(vec![station("http://example.invalid/live")], 64);
        e.shared.flush_ack.store(u64::MAX, Ordering::Release);

        let shared = Arc::clone(&e.shared);
        crate::http::testing::with_transport(fake.clone(), || {
            let mut source = e.open_at(0);
            assert!(source.is_some(), "the station opens");

            let mut chunk = Vec::new();
            decode_until_titled(&e, source.as_mut().unwrap(), &mut chunk);
            source.as_mut().unwrap().next_chunk(48_000, &mut e.pending);
            for i in 0..8 {
                let s = e.pending[i];
                e.producer.push(s).expect("the ring has room");
            }
            let held = ring.slots();
            assert!(held > 0, "the ring holds what was decoded");

            let tape = source
                .as_ref()
                .and_then(|src| src.tape.clone())
                .expect("a station tapes");
            let taped = tape.shift().window_secs;

            shared.playing.store(false, Ordering::Relaxed);
            source = e.idle_hangup(source);

            assert!(source.is_some(), "still connected");
            assert_eq!(fake.closed_count(), 0, "the socket is still open");
            assert_eq!(fake.ask_count(), 1, "and nothing reopened anything");
            assert_eq!(ring.slots(), held, "the ring kept the pre-pause audio");
            assert!(e.hung_up.is_none(), "there's nothing to come back to");

            wait_for("the tape to keep filling", || {
                tape.shift().window_secs > taped
            });

            assert!(shared.tracks.lock().unwrap()[0].is_some());
            assert!(shared.live_title(0).is_some());
            assert!(
                !shared.ended.load(Ordering::Relaxed),
                "a pause is not an end"
            );
        });
    }

    #[test]
    fn a_station_paused_past_the_idle_cap_hangs_up() {
        const METAINT: usize = 4096;
        let fx = Fixtures::new("live-idle");
        let path = fx.wav("stream.wav", 1.0);
        let wav = std::fs::read(&path).expect("the fixture is readable");
        let fake = live_fake(&wav, METAINT, &["Boards of Canada - Roygbiv"]);

        let mut e = engine_over(vec![station("http://example.invalid/live")]);
        e.shared.flush_ack.store(u64::MAX, Ordering::Release);

        let shared = Arc::clone(&e.shared);
        crate::http::testing::with_transport(fake.clone(), || {
            let mut source = e.open_at(0);
            let mut chunk = Vec::new();
            decode_until_titled(&e, source.as_mut().unwrap(), &mut chunk);

            shared.frames_consumed.store(48_000, Ordering::Relaxed);
            shared.playing.store(false, Ordering::Relaxed);
            source = e.idle_hangup(source);
            assert!(source.is_some(), "a fresh pause holds the connection");

            e.paused_since =
                Some(Instant::now() - StdDuration::from_secs(LIVE_IDLE_HANGUP_SECS + 1));
            source = e.idle_hangup(source);

            assert!(source.is_none(), "the source went, and the socket with it");
            assert_eq!(e.hung_up, Some(48_000), "with the clock where it stopped");
            wait_for("the body to close", || fake.closed_count() == 1);

            assert!(shared.tracks.lock().unwrap()[0].is_some());
            assert!(shared.live_title(0).is_some());
            assert!(!shared.ended.load(Ordering::Relaxed));
        });
    }

    #[test]
    fn a_live_seek_moves_the_cursor_back_through_the_tape() {
        const METAINT: usize = 4096;
        let fx = Fixtures::new("live-seek");
        let path = fx.wav("stream.wav", 2.0);
        let wav = std::fs::read(&path).expect("the fixture is readable");
        let fake = live_fake(&wav, METAINT, &["Boards of Canada - Roygbiv"]);

        let mut e = engine_over(vec![station("http://example.invalid/live")]);
        e.shared.flush_ack.store(u64::MAX, Ordering::Release);

        crate::http::testing::with_transport(fake.clone(), || {
            let mut source = e.open_at(0);
            let mut chunk = Vec::new();
            decode_until_titled(&e, source.as_mut().unwrap(), &mut chunk);

            for _ in 0..40 {
                chunk.clear();
                if !source.as_mut().unwrap().next_chunk(48_000, &mut chunk) {
                    break;
                }
            }

            let tape = source
                .as_ref()
                .and_then(|src| src.tape.clone())
                .expect("a station tapes");
            let was = tape.cursor();
            assert!(was > 0, "something has been read");

            source = e.seek_live_to(source, 3600.0);

            assert!(source.is_some(), "still playing");
            assert!(
                tape.cursor() < was,
                "the cursor went back: {} from {was}",
                tape.cursor()
            );
            assert_eq!(fake.ask_count(), 1, "and asked the station for nothing");

            chunk.clear();
            assert!(source.as_mut().unwrap().next_chunk(48_000, &mut chunk));
            assert!(!chunk.is_empty(), "audio out of the new cursor");
        });
    }

    #[test]
    fn a_live_seek_into_the_middle_of_the_stream_keeps_playing() {
        const METAINT: usize = 4096;
        let fx = Fixtures::new("live-seek-refused");
        let path = fx.wav("stream.wav", 2.0);
        let wav = std::fs::read(&path).expect("the fixture is readable");
        let fake = live_fake(&wav, METAINT, &["Boards of Canada - Roygbiv"]);

        let mut e = engine_over(vec![station("http://example.invalid/live")]);
        e.shared.flush_ack.store(u64::MAX, Ordering::Release);

        crate::http::testing::with_transport(fake.clone(), || {
            let mut source = e.open_at(0);
            let mut chunk = Vec::new();
            decode_until_titled(&e, source.as_mut().unwrap(), &mut chunk);
            for _ in 0..40 {
                chunk.clear();
                if !source.as_mut().unwrap().next_chunk(48_000, &mut chunk) {
                    break;
                }
            }

            let tape = source
                .as_ref()
                .and_then(|src| src.tape.clone())
                .expect("a station tapes");

            let behind = tape.shift().behind_secs + 0.5;
            source = e.seek_live_to(source, behind);

            assert!(source.is_some(), "still playing");
            assert_eq!(fake.ask_count(), 1, "and nothing dialled the station");

            chunk.clear();
            assert!(source.as_mut().unwrap().next_chunk(48_000, &mut chunk));
            assert!(!chunk.is_empty(), "audio carries on");
        });
    }

    #[test]
    fn a_device_swap_keeps_the_station_on_its_own_tape() {
        const METAINT: usize = 4096;
        let fx = Fixtures::new("live-swap");
        let path = fx.wav("stream.wav", 2.0);
        let wav = std::fs::read(&path).expect("the fixture is readable");
        let fake = live_fake(&wav, METAINT, &["Boards of Canada - Roygbiv"]);

        let (mut e, _ring) = engine_with_ring(vec![station("http://example.invalid/live")], 64);
        e.shared.flush_ack.store(u64::MAX, Ordering::Release);

        crate::http::testing::with_transport(fake.clone(), || {
            let mut source = e.open_at(0);
            let mut chunk = Vec::new();
            decode_until_titled(&e, source.as_mut().unwrap(), &mut chunk);
            for _ in 0..40 {
                chunk.clear();
                if !source.as_mut().unwrap().next_chunk(48_000, &mut chunk) {
                    break;
                }
            }

            let tape = source
                .as_ref()
                .and_then(|src| src.tape.clone())
                .expect("a station tapes");
            let window = tape.shift().window_secs;

            let (producer, mut fresh) = rtrb::RingBuffer::<f32>::new(64 * 2);
            source = e.swap_output(producer, source);

            assert!(source.is_some(), "the station is still playing");
            assert_eq!(fake.ask_count(), 1, "nothing dialled the station again");
            assert_eq!(fake.closed_count(), 0, "and the socket never closed");
            assert!(
                Arc::ptr_eq(
                    &tape,
                    source.as_ref().and_then(|src| src.tape.as_ref()).unwrap()
                ),
                "the same tape, not a new one"
            );

            e.producer.push(0.5).expect("the new ring has room");
            assert_eq!(fresh.pop().ok(), Some(0.5));

            wait_for("the tape to keep filling", || {
                tape.shift().window_secs > window
            });

            chunk.clear();
            assert!(source.as_mut().unwrap().next_chunk(48_000, &mut chunk));
            assert!(!chunk.is_empty(), "audio carries on out of the new cursor");
        });
    }

    #[test]
    fn a_device_swap_leaves_the_idle_hangup_clock_alone() {
        const METAINT: usize = 4096;
        let fx = Fixtures::new("live-swap-paused");
        let path = fx.wav("stream.wav", 1.0);
        let wav = std::fs::read(&path).expect("the fixture is readable");
        let fake = live_fake(&wav, METAINT, &["Boards of Canada - Roygbiv"]);

        let mut e = engine_over(vec![station("http://example.invalid/live")]);
        e.shared.flush_ack.store(u64::MAX, Ordering::Release);

        let shared = Arc::clone(&e.shared);
        crate::http::testing::with_transport(fake.clone(), || {
            let mut source = e.open_at(0);
            let mut chunk = Vec::new();
            decode_until_titled(&e, source.as_mut().unwrap(), &mut chunk);

            shared.playing.store(false, Ordering::Relaxed);
            source = e.idle_hangup(source);
            let since = Instant::now() - StdDuration::from_secs(LIVE_IDLE_HANGUP_SECS - 5);
            e.paused_since = Some(since);

            let (producer, _fresh) = rtrb::RingBuffer::<f32>::new(64 * 2);
            source = e.swap_output(producer, source);

            assert!(source.is_some(), "the pause still holds the connection");
            assert_eq!(e.paused_since, Some(since), "the pause clock didn't move");
            assert_eq!(fake.ask_count(), 1, "and nothing was dialled");

            e.paused_since = Some(Instant::now() - StdDuration::from_secs(LIVE_IDLE_HANGUP_SECS));
            source = e.idle_hangup(source);
            assert!(source.is_none(), "the cap still hangs up");
        });
    }

    #[test]
    fn a_device_swap_while_hung_up_dials_nothing() {
        const METAINT: usize = 4096;
        let fx = Fixtures::new("live-swap-hung-up");
        let path = fx.wav("stream.wav", 1.0);
        let wav = std::fs::read(&path).expect("the fixture is readable");
        let fake = live_fake(&wav, METAINT, &["Boards of Canada - Roygbiv"]);

        let mut e = engine_over(vec![station("http://example.invalid/live")]);
        e.shared.flush_ack.store(u64::MAX, Ordering::Release);

        let shared = Arc::clone(&e.shared);
        crate::http::testing::with_transport(fake.clone(), || {
            let mut source = e.open_at(0);
            let mut chunk = Vec::new();
            decode_until_titled(&e, source.as_mut().unwrap(), &mut chunk);

            shared.frames_consumed.store(48_000, Ordering::Relaxed);
            shared.playing.store(false, Ordering::Relaxed);
            e.paused_since =
                Some(Instant::now() - StdDuration::from_secs(LIVE_IDLE_HANGUP_SECS + 1));
            source = e.idle_hangup(source);
            assert!(source.is_none(), "the cap hung up");
            assert_eq!(e.hung_up, Some(48_000));

            let asked = fake.ask_count();
            let (producer, _fresh) = rtrb::RingBuffer::<f32>::new(64 * 2);
            source = e.swap_output(producer, source);

            assert!(source.is_none(), "still nothing open");
            assert_eq!(e.hung_up, Some(48_000), "and still waiting on a Play");
            assert_eq!(fake.ask_count(), asked, "nothing was dialled");
        });
    }

    #[test]
    fn a_device_swap_on_a_file_resumes_where_the_clock_stopped() {
        let fx = Fixtures::new("file-swap");
        let path = fx.wav("track.wav", 4.0);

        let (mut e, _ring) = engine_with_ring(vec![local(path)], 64);
        e.shared.flush_ack.store(u64::MAX, Ordering::Release);

        let mut source = e.open_at(0);
        assert!(source.is_some(), "the file opens");

        let mut chunk = Vec::new();
        for _ in 0..40 {
            chunk.clear();
            if !source.as_mut().unwrap().next_chunk(48_000, &mut chunk) {
                break;
            }
        }
        e.pushed_playable = 96_000;
        e.shared.frames_consumed.store(48_000, Ordering::Relaxed);
        let (_, was) = e.shared.position(48_000).expect("the clock reads");
        assert!((was - 1.0).abs() < 0.01, "a second in: {was}");

        let (producer, _fresh) = rtrb::RingBuffer::<f32>::new(64 * 2);
        source = e.swap_output(producer, source);

        assert!(source.is_some(), "the file is still playing");

        let (_, now) = e.shared.position(48_000).expect("the clock still reads");
        assert!(
            (now - was).abs() < 0.05,
            "the position carried over: {now} from {was}"
        );
        assert!(
            source.as_ref().unwrap().pos_frames.abs_diff(48_000) < 2_400,
            "and the decoder went back to it: {}",
            source.as_ref().unwrap().pos_frames
        );

        chunk.clear();
        assert!(source.as_mut().unwrap().next_chunk(48_000, &mut chunk));
        assert!(!chunk.is_empty(), "audio carries on");
    }

    #[test]
    fn resuming_a_hung_up_station_reopens_it_once() {
        const METAINT: usize = 4096;
        let fx = Fixtures::new("live-resume");
        let path = fx.wav("stream.wav", 2.0);
        let wav = std::fs::read(&path).expect("the fixture is readable");
        let fake = live_fake(&wav, METAINT, &["Boards of Canada - Roygbiv"]);

        let mut e = engine_over(vec![station("http://example.invalid/live")]);
        e.shared.flush_ack.store(u64::MAX, Ordering::Release);

        let shared = Arc::clone(&e.shared);
        crate::http::testing::with_transport(fake.clone(), || {
            let mut source = e.open_at(0);
            let mut chunk = Vec::new();
            decode_until_titled(&e, source.as_mut().unwrap(), &mut chunk);
            let titled = shared.live_title(0);

            shared.frames_consumed.store(48_000, Ordering::Relaxed);
            shared.playing.store(false, Ordering::Relaxed);
            source = e.hang_up(source.take());
            assert!(source.is_none() && e.hung_up == Some(48_000));

            let paused_at = shared.title_rev();
            source = e.rejoin();

            assert!(source.is_some(), "the station comes back");
            assert!(e.hung_up.is_none(), "and the pause state is spent");
            assert!(shared.playing.load(Ordering::Relaxed), "playing again");
            assert_eq!(fake.ask_count(), 2, "exactly one new request");

            let range = fake.asks.lock().unwrap()[1].range;
            assert_eq!(range, Some(0));

            assert_eq!(shared.position(48_000), Some((0, 1.0)));

            assert_eq!(shared.live_title(0), titled);
            assert_eq!(
                shared.title_rev() - paused_at,
                2,
                "the reopen's two states, and no song change under them"
            );
        });
    }

    struct Slow {
        inner: Arc<crate::http::testing::Fake>,
        shared: Arc<Shared>,
        at_get: std::sync::Mutex<Vec<AtGet>>,
    }

    #[derive(Clone, Copy)]
    struct AtGet {
        playing: bool,
        flushed: u64,
        position: Option<(usize, f64)>,
    }

    impl crate::http::Http for Slow {
        fn get(
            &self,
            url: &str,
            headers: &[(String, String)],
            range: Option<u64>,
        ) -> Result<crate::http::Resp, String> {
            self.at_get.lock().unwrap().push(AtGet {
                playing: self.shared.playing.load(Ordering::Relaxed),
                flushed: self.shared.flush_seq.load(Ordering::Relaxed),
                position: self.shared.position(48_000),
            });
            std::thread::sleep(StdDuration::from_millis(50));

            self.inner.get(url, headers, range)
        }
    }

    /// Runs `work` on its own thread and fails the test if it hasn't returned in 10 s. For calls
    /// that can park on a held read, where a lost race would otherwise hang the run. The thread
    /// is left behind on a timeout.
    fn within<T: Send + 'static>(what: &str, work: impl FnOnce() -> T + Send + 'static) -> T {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(work());
        });

        match rx.recv_timeout(StdDuration::from_secs(10)) {
            Ok(done) => done,
            Err(_) => panic!("{what} didn't return within 10 s"),
        }
    }

    fn wait_for(what: &str, mut cond: impl FnMut() -> bool) {
        let deadline = Instant::now() + StdDuration::from_secs(10);
        while Instant::now() < deadline {
            if cond() {
                return;
            }
            std::thread::sleep(StdDuration::from_millis(2));
        }

        panic!("timed out waiting for {what}");
    }

    #[test]
    fn a_play_now_onto_a_station_stays_silent_until_the_ring_is_cut() {
        let fx = Fixtures::new("play-now-paused");
        let path = fx.wav("local.wav", 2.0);
        let wav = std::fs::read(&path).expect("the fixture is readable");
        let fake = live_fake(&wav, 4096, &["Boards of Canada - Roygbiv"]);

        let shared = Arc::new(Shared::new(1));

        shared.flush_ack.store(u64::MAX, Ordering::Release);
        let (producer, _consumer) = rtrb::RingBuffer::<f32>::new(8192);
        let (tx, rx) = mpsc::channel::<Cmd>();
        let engine = Engine::new(
            StartQueue {
                locators: vec![local(&path)],
                ..StartQueue::default()
            },
            Arc::clone(&shared),
            producer,
            48_000,
            rx,
        );

        let watch = Arc::new(Slow {
            inner: fake,
            shared: Arc::clone(&shared),
            at_get: std::sync::Mutex::new(Vec::new()),
        });
        let driver: Arc<dyn crate::http::Http> = Arc::clone(&watch) as Arc<dyn crate::http::Http>;
        let decode = std::thread::spawn(move || {
            crate::http::testing::with_transport(driver, || engine.run());
        });

        tx.send(Cmd::TogglePause).expect("the engine is listening");
        wait_for("the pause to land", || {
            !shared.playing.load(Ordering::Relaxed)
        });

        tx.send(Cmd::Insert {
            after: None,
            locators: vec![station("http://example.invalid/live")],
            groups: Vec::new(),
            medleys: Vec::new(),
            gains: Vec::new(),
            spans: Vec::new(),
            explicit: true,
            and_play: true,
            start_secs: None,
            restore: false,
        })
        .expect("the engine is listening");

        wait_for("the station's request to go out", || {
            !watch.at_get.lock().unwrap().is_empty()
        });
        let at = watch.at_get.lock().unwrap()[0];

        assert!(
            !at.playing,
            "the callback was still silent when the request went out"
        );
        assert_eq!(
            at.flushed, 0,
            "and the ring still held the paused track, which is exactly why"
        );

        assert_eq!(
            at.position,
            Some((1, 0.0)),
            "the clock had already moved to the station"
        );

        wait_for("the resume", || shared.playing.load(Ordering::Relaxed));
        assert!(
            shared.flush_seq.load(Ordering::Relaxed) > 0,
            "the ring was cut"
        );

        assert_eq!(
            shared.stream_state(1),
            Some(StreamState::Live),
            "the inserted entry has somewhere to publish"
        );

        tx.send(Cmd::Quit).expect("the engine is listening");
        decode.join().expect("the decode thread ends cleanly");
    }

    #[test]
    fn the_live_buffer_command_recaps_the_station_on_air() {
        let fx = Fixtures::new("live-buffer-cmd");
        let path = fx.wav("stream.wav", 2.0);
        let wav = std::fs::read(&path).expect("the fixture is readable");
        let fake = live_fake(&wav, 4096, &["Boards of Canada - Roygbiv"]);

        let shared = Arc::new(Shared::new(1));
        shared.flush_ack.store(u64::MAX, Ordering::Release);
        let (producer, _consumer) = rtrb::RingBuffer::<f32>::new(8192);
        let (tx, rx) = mpsc::channel::<Cmd>();
        let engine = Engine::new(
            StartQueue {
                locators: vec![station("http://example.invalid/live")],
                live_buffer_secs: 600,
                ..StartQueue::default()
            },
            Arc::clone(&shared),
            producer,
            48_000,
            rx,
        );

        let driver = Arc::clone(&fake);
        let decode = std::thread::spawn(move || {
            crate::http::testing::with_transport(driver, || engine.run());
        });

        wait_for(
            "the station to come on at the length it started with",
            || shared.shift(0).is_some_and(|shift| shift.cap_secs == 600.0),
        );

        tx.send(Cmd::SetLiveBuffer(60))
            .expect("the engine is listening");
        wait_for("the tape to take the new length", || {
            shared.shift(0).is_some_and(|shift| shift.cap_secs == 60.0)
        });

        tx.send(Cmd::SetLiveBuffer(1))
            .expect("the engine is listening");
        wait_for("the floor to hold under it", || {
            shared.shift(0).is_some_and(|shift| shift.cap_secs == 30.0)
        });

        tx.send(Cmd::Quit).expect("the engine is listening");
        decode.join().expect("the decode thread ends cleanly");
    }

    #[test]
    fn a_paused_start_on_a_station_waits_for_play_before_it_connects() {
        let fx = Fixtures::new("paused-start");
        let path = fx.wav("stream.wav", 2.0);
        let wav = std::fs::read(&path).expect("the fixture is readable");
        let fake = live_fake(&wav, 4096, &["Boards of Canada - Roygbiv"]);

        let shared = Arc::new(Shared::new(1));
        shared.flush_ack.store(u64::MAX, Ordering::Release);

        shared.playing.store(false, Ordering::Relaxed);
        let (producer, _consumer) = rtrb::RingBuffer::<f32>::new(8192);
        let (tx, rx) = mpsc::channel::<Cmd>();
        let engine = Engine::new(
            StartQueue {
                locators: vec![station("http://example.invalid/live")],
                ..StartQueue::default()
            },
            Arc::clone(&shared),
            producer,
            48_000,
            rx,
        );

        let driver = Arc::clone(&fake);
        let decode = std::thread::spawn(move || {
            crate::http::testing::with_transport(driver, || engine.run());
        });

        wait_for("the session to come up", || shared.queue_rev() > 0);
        assert_eq!(
            fake.ask_count(),
            0,
            "a restore that came up paused asked the station for nothing"
        );

        assert_eq!(shared.position(48_000), Some((0, 0.0)));
        assert_eq!(
            shared.stream_state(0),
            None,
            "nothing opened, nothing to say"
        );

        tx.send(Cmd::TogglePause).expect("the engine is listening");

        wait_for("the station to come on", || {
            shared.stream_state(0) == Some(StreamState::Live)
        });

        assert!(shared.playing.load(Ordering::Relaxed));
        assert_eq!(fake.ask_count(), 1, "and Play is one open, not two");

        tx.send(Cmd::Quit).expect("the engine is listening");
        decode.join().expect("the decode thread ends cleanly");
    }

    struct Bytes(Vec<u8>);

    impl crate::plugin::ReadAt for Bytes {
        fn read_at(&self, offset: u64, len: usize) -> Result<Vec<u8>, String> {
            let start = (offset as usize).min(self.0.len());
            let end = (start + len).min(self.0.len());

            Ok(self.0[start..end].to_vec())
        }
    }

    fn plugin(key: &str) -> Locator {
        Locator::Plugin(rox_library::locator::PluginStream {
            source: "plugin:test".into(),
            key: key.into(),
            live: false,
            duration_ms: None,
        })
    }

    fn fixture_opener(fx: &Fixtures, asked: Arc<std::sync::Mutex<Vec<String>>>) -> Opener {
        let dir = fx.0.clone();

        Arc::new(move |stream| {
            asked.lock().unwrap().push(stream.key.clone());
            let bytes = std::fs::read(dir.join(&stream.key)).map_err(|e| e.to_string())?;

            Ok(Opened {
                length: Some(bytes.len() as u64),
                reader: Box::new(Bytes(bytes)),
                hint: "wav".into(),
                seekable: true,
                buffer_whole: true,
                duration_ms: None,
            })
        })
    }

    fn unstated_opener(fx: &Fixtures, stated_ms: Option<u64>) -> Opener {
        let mut bytes = std::fs::read(fx.wav("tone.wav", 1.0)).expect("the fixture");
        bytes[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        bytes[40..44].copy_from_slice(&u32::MAX.to_le_bytes());

        Arc::new(move |_| {
            Ok(Opened {
                length: Some(bytes.len() as u64),
                reader: Box::new(Bytes(bytes.clone())),
                hint: "wav".into(),
                seekable: true,
                buffer_whole: false,
                duration_ms: stated_ms,
            })
        })
    }

    #[test]
    fn a_stream_with_no_stated_length_takes_the_plugins_then_the_rows() {
        let fx = Fixtures::new("plugin-stated-length");
        let row = |ms| {
            Locator::Plugin(rox_library::locator::PluginStream {
                source: "plugin:test".into(),
                key: "tone.wav".into(),
                live: false,
                duration_ms: ms,
            })
        };

        let mut e = engine_over(vec![row(Some(3_000))]);
        e.opener = Some(unstated_opener(&fx, Some(1_250)));
        let (_, _, info) = e.open_file_at(0).expect("the stream opens");
        assert_eq!(info.duration_secs, Some(1.25), "the plugin's word first");

        let mut e = engine_over(vec![row(Some(3_000))]);
        e.opener = Some(unstated_opener(&fx, None));
        let (_, _, info) = e.open_file_at(0).expect("the stream opens");
        assert_eq!(info.duration_secs, Some(3.0), "then the row's");

        let mut e = engine_over(vec![row(None)]);
        e.opener = Some(unstated_opener(&fx, None));
        let (_, _, info) = e.open_file_at(0).expect("the stream opens");
        assert_eq!(info.duration_secs, None, "and nothing made up");
    }

    #[test]
    fn a_stated_length_never_overrides_the_containers() {
        let fx = Fixtures::new("plugin-container-length");
        let mut e = engine_over(vec![Locator::Plugin(rox_library::locator::PluginStream {
            source: "plugin:test".into(),
            key: "tone.wav".into(),
            live: false,
            duration_ms: Some(9_000),
        })]);
        fx.wav("tone.wav", 1.0);
        e.opener = Some(fixture_opener(&fx, Default::default()));

        let (_, _, info) = e.open_file_at(0).expect("the stream opens");
        assert_eq!(info.duration_secs, Some(1.0));
    }

    #[test]
    fn a_plugin_open_reads_the_same_track_as_the_file() {
        let fx = Fixtures::new("plugin-transparency");
        let path = fx.wav("tone.wav", 1.0);
        let (mut file, file_info) = Source::open(&local(&path), 48_000, None).expect("it opens");

        let mut e = engine_over(vec![plugin("tone.wav")]);
        e.opener = Some(fixture_opener(&fx, Default::default()));
        let (mut served, _, served_info) = e.open_file_at(0).expect("the stream opens");

        assert_eq!(
            served_info.name, "tone.wav",
            "the key stands in for a missing title"
        );
        assert_eq!(served_info.num_frames, file_info.num_frames);
        assert_eq!(served_info.duration_secs, file_info.duration_secs);
        assert_eq!(drain_source(&mut served), drain_source(&mut file));
        assert_eq!(e.shared.stream_state(0), Some(StreamState::Live));
    }

    struct Trickle(Vec<u8>);

    impl crate::plugin::ReadAt for Trickle {
        fn read_at(&self, offset: u64, len: usize) -> Result<Vec<u8>, String> {
            std::thread::sleep(StdDuration::from_millis(40));
            let start = (offset as usize).min(self.0.len());
            let end = (start + len.min(64 * 1024)).min(self.0.len());

            Ok(self.0[start..end].to_vec())
        }
    }

    #[test]
    fn a_trailing_decode_draws_what_has_come_in_and_ends_whole() {
        let fx = Fixtures::new("peaks-trailing");
        let bytes = std::fs::read(fx.wav("tone.wav", 4.0)).unwrap();
        let (_download, buffered) = crate::download::Download::start(
            Box::new(Trickle(bytes.clone())),
            bytes.len() as u64,
            "wav",
        )
        .unwrap();

        let mut seen: Vec<Vec<bool>> = Vec::new();
        decode_peaks_trailing(buffered, 4.0, 64, Default::default(), |lanes, known| {
            assert_eq!(lanes.len(), 3, "stereo keeps its channel lanes");
            seen.push(known);
        })
        .expect("the decode runs to the end");

        let partial = seen
            .iter()
            .any(|known| known.iter().any(|k| *k) && !known.iter().all(|k| *k));
        assert!(partial, "some bins drew before the download was in");
        assert!(
            seen.last().unwrap().iter().all(|k| *k),
            "and every bin by the end"
        );
    }

    #[test]
    fn a_trailing_decode_stops_when_asked() {
        let fx = Fixtures::new("peaks-trailing-stop");
        let bytes = std::fs::read(fx.wav("tone.wav", 4.0)).unwrap();
        let (_download, buffered) = crate::download::Download::start(
            Box::new(Trickle(bytes.clone())),
            bytes.len() as u64,
            "wav",
        )
        .unwrap();

        let stop = Arc::new(AtomicBool::new(false));
        let asked = Arc::clone(&stop);
        let result = decode_peaks_trailing(buffered, 4.0, 64, stop, move |_, _| {
            asked.store(true, Ordering::Relaxed);
        });

        assert!(
            result.is_err(),
            "it ended at the first publish, not the last byte"
        );
    }

    #[test]
    fn peaks_from_bytes_in_memory_match_the_files() {
        let fx = Fixtures::new("peaks-bytes");
        let path = fx.wav("tone.wav", 1.0);
        let bytes: Arc<[u8]> = std::fs::read(&path).unwrap().into();

        let from_file = decode_peaks(&path, 64).unwrap();
        assert_eq!(
            decode_peaks_bytes(Arc::clone(&bytes), "wav", 64).unwrap(),
            from_file
        );
        assert_eq!(
            decode_peaks_bytes(bytes, "", 64).unwrap(),
            from_file,
            "the probe sniffs"
        );
    }

    #[test]
    fn peaks_decode_at_the_files_own_rate_from_one_open() {
        let fx = Fixtures::new("peaks-rate");
        let path = fx.wav_at("tone.wav", 1.0, 44_100);
        // Enough bins that none fold, so the block count tells the two rates apart.
        const BINS: usize = 4096;

        let bytes: Arc<[u8]> = std::fs::read(&path).unwrap().into();

        // What the second open at the file's rate gave before the probe's source was reused.
        let (src, info) = Source::open(&Locator::Local(path.clone()), 44_100, None).unwrap();
        let native = peaks_of(src, info, BINS).unwrap();

        assert_eq!(decode_peaks(&path, BINS).unwrap(), native);
        assert_eq!(decode_peaks_bytes(bytes, "wav", BINS).unwrap(), native);

        let (src, info) = Source::open(&Locator::Local(path.clone()), 48_000, None).unwrap();
        assert_ne!(
            peaks_of(src, info, BINS).unwrap(),
            native,
            "a decode left at 48 kHz differs, so the test can tell"
        );
    }

    /// What a source opened at `rate` grows into, fed the way the trailing decode feeds it.
    fn grown_at(path: &Path, rate: u32, secs: f64, bins: usize) -> PeakLanes {
        let (mut src, info) =
            Source::open(&Locator::Local(path.to_path_buf()), rate, None).unwrap();
        let total = (secs * info.sample_rate as f64).round() as u64;
        let mut growing = crate::growing::Growing::new(bins, total, info.channels >= 2);
        let (mut at, mut chunk) = (0u64, Vec::new());

        loop {
            chunk.clear();
            let more = src.next_chunk(info.sample_rate, &mut chunk);
            growing.add(at, &chunk);
            at += (chunk.len() / 2) as u64;

            if !more {
                break;
            }
        }

        growing.snapshot().0
    }

    #[test]
    fn a_trailing_decode_runs_at_the_files_own_rate_from_one_open() {
        let fx = Fixtures::new("peaks-trailing-rate");
        let path = fx.wav_at("tone.wav", 1.0, 44_100);
        const BINS: usize = 4096;

        let bytes = std::fs::read(&path).unwrap();
        let (_download, buffered) = crate::download::Download::start(
            Box::new(Trickle(bytes.clone())),
            bytes.len() as u64,
            "wav",
        )
        .unwrap();

        let mut last = None;
        decode_peaks_trailing(buffered, 1.0, BINS, Default::default(), |lanes, _| {
            last = Some(lanes);
        })
        .unwrap();

        let native = grown_at(&path, 44_100, 1.0, BINS);
        assert_eq!(last.unwrap(), native);
        assert_ne!(
            grown_at(&path, 48_000, 1.0, BINS),
            native,
            "a decode left at 48 kHz differs, so the test can tell"
        );
    }

    struct FailsOnce {
        bytes: Arc<Vec<u8>>,
        at: u64,
        failed: Arc<AtomicBool>,
    }

    impl crate::plugin::ReadAt for FailsOnce {
        fn read_at(&self, offset: u64, len: usize) -> Result<Vec<u8>, String> {
            if offset >= self.at && !self.failed.swap(true, Ordering::Relaxed) {
                return Err("upstream went away".into());
            }

            Bytes(self.bytes.to_vec()).read_at(offset, len)
        }
    }

    #[test]
    fn a_plugin_stream_that_fails_mid_track_decodes_the_same_samples() {
        crate::http::testing::clear_naps();
        let fx = Fixtures::new("plugin-resume");
        let path = fx.wav("long.wav", 4.0);
        let (mut file, _) = Source::open(&local(&path), 48_000, None).expect("it opens");

        let bytes = Arc::new(std::fs::read(&path).unwrap());
        let failed = Arc::new(AtomicBool::new(false));
        let opens = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (served_bytes, seen, counted) =
            (Arc::clone(&bytes), Arc::clone(&failed), Arc::clone(&opens));

        let mut e = engine_over(vec![plugin("long.wav")]);
        e.opener = Some(Arc::new(move |_| {
            counted.fetch_add(1, Ordering::Relaxed);

            Ok(Opened {
                length: Some(served_bytes.len() as u64),
                reader: Box::new(FailsOnce {
                    bytes: Arc::clone(&served_bytes),
                    at: 300_000,
                    failed: Arc::clone(&seen),
                }),
                hint: "wav".into(),
                seekable: true,
                buffer_whole: true,
                duration_ms: None,
            })
        }));

        let (mut served, _, _) = e.open_file_at(0).expect("the stream opens");

        assert_eq!(drain_source(&mut served), drain_source(&mut file));
        assert!(failed.load(Ordering::Relaxed), "the read really failed");
        assert_eq!(opens.load(Ordering::Relaxed), 2, "the open and one reopen");
        assert_eq!(e.shared.stream_state(0), Some(StreamState::Live));
        assert_eq!(e.shared.take_refusal(), None);
    }

    #[test]
    fn a_plugin_queue_plays_to_the_end_and_advances() {
        let fx = Fixtures::new("plugin-queue");
        fx.wav("a.wav", 0.25);
        fx.wav("b.wav", 0.25);
        let asked = Arc::new(std::sync::Mutex::new(Vec::new()));

        let shared = Arc::new(Shared::new(2));
        shared.flush_ack.store(u64::MAX, Ordering::Release);
        let (producer, mut consumer) = rtrb::RingBuffer::<f32>::new(8192);
        let (tx, rx) = mpsc::channel::<Cmd>();
        let engine = Engine::new(
            StartQueue {
                locators: vec![plugin("a.wav"), plugin("b.wav")],
                opener: Some(fixture_opener(&fx, Arc::clone(&asked))),
                ..StartQueue::default()
            },
            Arc::clone(&shared),
            producer,
            48_000,
            rx,
        );
        let decode = std::thread::spawn(move || engine.run());

        let mut samples = 0u64;
        let mut heard = 0u64;
        wait_for("the queue to play out", || {
            let n = consumer.slots();
            if let Ok(chunk) = consumer.read_chunk(n) {
                chunk.commit_all();
            }
            samples += n as u64;
            heard = samples / 2;
            shared.frames_consumed.store(heard, Ordering::Relaxed);

            shared.ended.load(Ordering::Relaxed)
        });

        assert_eq!(*asked.lock().unwrap(), vec!["a.wav", "b.wav"]);
        assert_eq!(heard, 24_000, "both tracks, every frame");
        assert!(shared.tracks.lock().unwrap()[1].is_some());
        assert_eq!(shared.take_refusal(), None);

        tx.send(Cmd::Quit).expect("the engine is listening");
        decode.join().expect("the decode thread ends cleanly");
    }

    struct Running {
        shared: Arc<Shared>,
        tx: mpsc::Sender<Cmd>,
        consumer: rtrb::Consumer<f32>,
        samples: u64,
        decode: std::thread::JoinHandle<()>,
    }

    impl Running {
        fn start(locators: Vec<Locator>) -> Running {
            Running::boot(locators, None, 8192, |_| {})
        }

        fn restored(locators: Vec<Locator>, fake: Arc<crate::http::testing::Fake>) -> Running {
            Running::boot(locators, Some(fake), 8192, |_| {})
        }

        fn configured(locators: Vec<Locator>, configure: impl FnOnce(&mut Engine)) -> Running {
            Running::boot(locators, None, 8192, configure)
        }

        /// The ring `rings()` allocates at 48 kHz rather than the harness's short one.
        fn full_size(locators: Vec<Locator>, configure: impl FnOnce(&mut Engine)) -> Running {
            Running::boot(locators, None, FULL_RING, configure)
        }

        fn boot(
            locators: Vec<Locator>,
            paused: Option<Arc<crate::http::testing::Fake>>,
            ring: usize,
            configure: impl FnOnce(&mut Engine),
        ) -> Running {
            let shared = Arc::new(Shared::new(locators.len()));
            shared.flush_ack.store(u64::MAX, Ordering::Release);
            shared.playing.store(paused.is_none(), Ordering::Relaxed);
            let (producer, consumer) = rtrb::RingBuffer::<f32>::new(ring);
            let (tx, rx) = mpsc::channel::<Cmd>();
            let mut engine = Engine::new(
                StartQueue {
                    locators,
                    ..StartQueue::default()
                },
                Arc::clone(&shared),
                producer,
                48_000,
                rx,
            );
            configure(&mut engine);

            let decode = std::thread::spawn(move || match paused {
                Some(fake) => crate::http::testing::with_transport(fake, || engine.run()),
                None => engine.run(),
            });

            Running {
                shared,
                tx,
                consumer,
                samples: 0,
                decode,
            }
        }

        fn pump(&mut self) {
            let n = self.consumer.slots();
            if let Ok(chunk) = self.consumer.read_chunk(n) {
                chunk.commit_all();
            }
            self.samples += n as u64;
            self.shared
                .frames_consumed
                .store(self.samples / 2, Ordering::Relaxed);
        }

        fn consume(&mut self, samples: usize) {
            let n = samples.min(self.consumer.slots()) & !1;
            if let Ok(chunk) = self.consumer.read_chunk(n) {
                chunk.commit_all();
            }
            self.samples += n as u64;
            self.shared
                .frames_consumed
                .store(self.samples / 2, Ordering::Relaxed);
        }

        /// How full the ring got once the decode thread stopped pushing into it, with nothing
        /// read out meanwhile. Stillness has to outlast `IDLE_NAP`, the longest the loop sleeps.
        fn settled_fill(&self) -> usize {
            let (mut last, mut same) = (usize::MAX, 0);
            wait_for("the ring to settle", || {
                let now = self.consumer.slots();
                same = if now == last { same + 1 } else { 0 };
                last = now;
                same >= 200
            });

            last
        }

        fn play_out(&mut self) {
            let shared = Arc::clone(&self.shared);
            wait_for("the queue to play out", || {
                self.pump();
                shared.ended.load(Ordering::Relaxed)
            });
        }

        fn audible(&self) -> Option<usize> {
            self.shared.position(48_000).map(|(track, _)| track)
        }

        fn cuts(&self) -> u64 {
            self.shared.flush_seq.load(Ordering::Relaxed)
        }

        fn ids(&self) -> Vec<u64> {
            let snap = self.shared.queue_snapshot();
            snap.entries.iter().map(|e| e.id).collect()
        }

        fn send_in_one_drain(&self, cmds: Vec<Cmd>) {
            let held = self.shared.tracks.lock().unwrap();
            for cmd in cmds {
                self.tx.send(cmd).expect("the engine is listening");
            }
            drop(held);
        }

        fn quit(self) {
            self.tx.send(Cmd::Quit).expect("the engine is listening");
            wait_for("the decode thread to end", || self.decode.is_finished());
            self.decode.join().expect("the decode thread ends cleanly");
        }
    }

    fn insert(after: Option<u64>, locators: Vec<Locator>, restore: bool) -> Cmd {
        Cmd::Insert {
            after,
            locators,
            groups: Vec::new(),
            medleys: Vec::new(),
            gains: Vec::new(),
            spans: Vec::new(),
            explicit: true,
            and_play: false,
            start_secs: None,
            restore,
        }
    }

    fn hung_up_station(fx: &Fixtures) -> (Running, Arc<crate::http::testing::Fake>) {
        let wav = std::fs::read(fx.wav("stream.wav", 1.0)).expect("the fixture is readable");
        let fake = live_fake(&wav, 4096, &["Boards of Canada - Roygbiv"]);
        let run = Running::restored(
            vec![
                station("http://example.invalid/live"),
                local(fx.wav("a.wav", 0.05)),
            ],
            fake.clone(),
        );
        wait_for("the station to park", || run.audible() == Some(0));

        (run, fake)
    }

    #[test]
    fn an_insert_over_a_hung_up_station_queues_and_stays_paused() {
        let fx = Fixtures::new("hung-up-insert");
        let (mut run, fake) = hung_up_station(&fx);
        let cuts = run.cuts();

        run.tx
            .send(insert(Some(0), vec![local(fx.wav("b.wav", 0.05))], false))
            .expect("the engine is listening");
        run.tx
            .send(insert(None, vec![local(fx.wav("c.wav", 0.05))], false))
            .expect("the engine is listening");
        wait_for("the inserts", || run.ids() == [0, 2, 1, 3]);

        let until = Instant::now() + IDLE_NAP * 2;
        wait_for("the idle passes", || {
            run.pump();
            Instant::now() >= until
        });

        assert_eq!(run.cuts(), cuts, "no skip");
        assert_eq!(run.samples, 0, "not a sample reached the ring");
        assert_eq!(run.audible(), Some(0), "the station is still current");
        assert!(!run.shared.playing.load(Ordering::Relaxed), "still paused");
        assert_eq!(fake.ask_count(), 0, "and nothing dialled it");

        run.tx
            .send(Cmd::TogglePause)
            .expect("the engine is listening");
        wait_for("the rejoin", || fake.ask_count() == 1);
        wait_for("the station to play", || {
            run.pump();
            run.samples > 0
        });
        assert_eq!(run.audible(), Some(0));

        run.quit();
    }

    #[test]
    fn play_now_over_a_hung_up_station_plays_the_new_track() {
        let fx = Fixtures::new("hung-up-play-now");
        let (mut run, fake) = hung_up_station(&fx);

        run.tx
            .send(Cmd::Insert {
                after: Some(0),
                locators: vec![local(fx.wav("b.wav", 1.0))],
                groups: Vec::new(),
                medleys: Vec::new(),
                gains: Vec::new(),
                spans: Vec::new(),
                explicit: true,
                and_play: true,
                start_secs: None,
                restore: false,
            })
            .expect("the engine is listening");
        wait_for("the new track to play", || {
            run.pump();
            run.audible() == Some(2) && run.samples > 0
        });

        assert!(run.shared.playing.load(Ordering::Relaxed), "playing");
        assert_eq!(fake.ask_count(), 0, "the station wasn't dialled");

        run.quit();
    }

    #[test]
    fn a_restore_into_a_played_out_queue_opens_nothing() {
        let fx = Fixtures::new("restore-ended");
        let tracks: Vec<Locator> = ["a.wav", "b.wav", "c.wav"]
            .iter()
            .map(|name| local(fx.wav(name, 0.05)))
            .collect();
        let mut run = Running::start(tracks.clone());
        run.play_out();

        let cuts = run.cuts();
        let heard = run.samples;

        run.tx
            .send(Cmd::RemoveMany { ids: vec![0, 1] })
            .expect("the engine is listening");
        wait_for("the removal", || run.ids() == [2]);
        run.send_in_one_drain(vec![
            insert(None, vec![tracks[0].clone()], true),
            Cmd::Move { id: 3, after: None },
            insert(Some(3), vec![tracks[1].clone()], true),
        ]);
        wait_for("the restore", || run.ids() == [3, 4, 2]);

        let shared = Arc::clone(&run.shared);
        let until = Instant::now() + IDLE_NAP * 2;
        wait_for("the idle passes", || {
            run.pump();
            Instant::now() >= until
        });

        assert!(shared.ended.load(Ordering::Relaxed), "still played out");
        assert_eq!(run.samples, heard, "not a sample more reached the ring");
        assert_eq!(run.cuts(), cuts, "no skip");
        assert_eq!(
            run.audible(),
            Some(2),
            "the clock still names the last track"
        );

        run.quit();
    }

    #[test]
    fn an_insert_into_a_played_out_queue_plays_it() {
        let fx = Fixtures::new("insert-ended");
        let mut run = Running::start(vec![
            local(fx.wav("a.wav", 0.05)),
            local(fx.wav("b.wav", 0.05)),
        ]);
        run.play_out();
        let heard = run.samples;

        run.tx
            .send(insert(None, vec![local(fx.wav("c.wav", 0.05))], false))
            .expect("the engine is listening");
        wait_for("the added track to play", || {
            run.pump();
            run.audible() == Some(2)
        });
        run.play_out();

        assert_eq!(
            run.samples - heard,
            2 * 2_400,
            "the added track played, every frame of it"
        );

        run.quit();
    }

    #[test]
    fn a_wake_follows_its_entry_through_a_move_in_the_same_drain() {
        let fx = Fixtures::new("wake-move");
        let mut run = Running::start(vec![
            local(fx.wav("a.wav", 0.05)),
            local(fx.wav("b.wav", 0.05)),
        ]);
        run.play_out();
        let cuts = run.cuts();

        run.send_in_one_drain(vec![
            insert(None, vec![local(fx.wav("c.wav", 0.05))], false),
            Cmd::Move { id: 2, after: None },
        ]);
        wait_for("the wake", || run.cuts() > cuts);

        assert_eq!(run.ids(), [2, 0, 1]);
        assert_eq!(run.audible(), Some(2), "the inserted entry opened");

        run.quit();
    }

    #[test]
    fn a_jump_follows_its_entry_through_a_move_in_the_same_drain() {
        let fx = Fixtures::new("jump-move");
        let run = Running::start(vec![
            local(fx.wav("a.wav", 1.0)),
            local(fx.wav("b.wav", 1.0)),
            local(fx.wav("c.wav", 1.0)),
        ]);
        wait_for("the first track to open", || run.audible() == Some(0));
        let cuts = run.cuts();

        run.send_in_one_drain(vec![
            insert(Some(2), vec![local(fx.wav("d.wav", 1.0))], false),
            Cmd::Jump { id: 2 },
            Cmd::Move { id: 2, after: None },
        ]);
        wait_for("the jump", || run.cuts() > cuts);

        assert_eq!(run.ids(), [2, 0, 1, 3]);
        assert_eq!(run.audible(), Some(2), "the jumped-to entry opened");

        run.quit();
    }

    #[test]
    fn a_jump_plays_from_a_pause_and_one_to_nothing_leaves_it() {
        let fx = Fixtures::new("jump-paused");
        let run = Running::start(vec![
            local(fx.wav("a.wav", 1.0)),
            local(fx.wav("b.wav", 1.0)),
        ]);
        wait_for("the first track to open", || run.audible() == Some(0));
        run.shared.playing.store(false, Ordering::Relaxed);

        run.send_in_one_drain(vec![Cmd::Jump { id: 9 }, Cmd::Volume(0.5)]);
        wait_for("the drain", || {
            run.shared.volume_bits.load(Ordering::Relaxed) == 0.5_f32.to_bits()
        });
        assert!(!run.shared.playing.load(Ordering::Relaxed), "still paused");

        send_now(&run, Cmd::Jump { id: 1 });
        wait_for("the jump to play", || {
            run.audible() == Some(1) && run.shared.playing.load(Ordering::Relaxed)
        });

        run.quit();
    }

    #[test]
    fn a_plugin_that_refuses_the_open_is_skipped_with_a_refusal() {
        let fx = Fixtures::new("plugin-refuses");
        fx.wav("b.wav", 0.25);

        let refused = Refused {
            message: "the service said no".into(),
            link: Some(crate::failure::Link {
                url: "https://example.com".into(),
                label: "Sign In".into(),
            }),
        };
        let said = refused.clone();

        let serves = fixture_opener(&fx, Default::default());
        let mut e = engine_over(vec![plugin("a.wav"), plugin("b.wav")]);
        e.opener = Some(Arc::new(move |stream| {
            if stream.key == "a.wav" {
                return Err(said.clone());
            }

            serves(stream)
        }));

        assert!(e.open_at(0).is_some(), "the next entry opens");
        assert_eq!(e.pos, 1);
        assert_eq!(e.shared.take_refusal(), Some((0, refused)));
        assert_eq!(e.shared.stream_state(0), Some(StreamState::Dropped));
        assert_eq!(e.shared.stream_state(1), Some(StreamState::Live));
    }

    #[test]
    fn a_plugin_entry_with_no_opener_refuses_and_the_queue_moves_on() {
        let fx = Fixtures::new("plugin-no-host");
        let mut e = engine_over(vec![plugin("a.wav"), local(fx.wav("b.wav", 0.25))]);

        assert!(e.open_at(0).is_some(), "the local file after it opens");
        assert_eq!(e.pos, 1);
        assert_eq!(
            e.shared.take_refusal(),
            Some((0, "no plugin opener".into()))
        );
        assert_eq!(e.shared.stream_state(0), Some(StreamState::Dropped));
    }

    #[test]
    fn a_seekable_remote_pauses_the_way_a_file_does() {
        let fx = Fixtures::new("seekable-pause");
        let path = fx.wav("track.wav", 1.0);
        let wav = std::fs::read(&path).expect("the fixture is readable");
        let fake = crate::http::testing::Fake::serving(wav, "audio/wav");

        let mut e = engine_over(vec![hosted("http://example.invalid/track.wav")]);
        crate::http::testing::with_transport(fake.clone(), || {
            let source = e.open_at(0);
            assert!(source.is_some(), "the stream opens");

            let (asks, closed) = (fake.ask_count(), fake.closed_count());

            e.shared.playing.store(false, Ordering::Relaxed);
            let source = e.hang_up(source);

            assert!(source.is_some(), "the source is handed straight back");
            assert!(e.hung_up.is_none(), "nothing to come back to");
            assert_eq!(fake.closed_count(), closed, "the connection is still up");
            assert_eq!(fake.ask_count(), asks, "and it asked for nothing new");
            assert_eq!(
                e.shared.flush_seq.load(Ordering::Relaxed),
                0,
                "no flush, so the ring keeps what it was playing"
            );
        });
    }

    #[test]
    fn a_local_file_pauses_the_way_it_always_has() {
        let fx = Fixtures::new("file-pause");
        let path = fx.wav("track.wav", 1.0);

        let mut e = engine_over(vec![local(&path)]);
        let source = e.open_at(0);
        assert!(source.is_some(), "the fixture opens");

        e.shared.playing.store(false, Ordering::Relaxed);
        let source = e.hang_up(source);

        assert!(source.is_some(), "nothing here to hang up on");
        assert!(e.hung_up.is_none());
        assert_eq!(e.shared.flush_seq.load(Ordering::Relaxed), 0, "no flush");
    }

    #[test]
    fn a_span_opens_at_its_start_and_reports_its_own_length() {
        let fx = Fixtures::new("span-open");
        let path = fx.wav("image.wav", 4.0);
        let (src, info) = Source::open(&local(&path), 48_000, Some(span(1_000, Some(3_000))))
            .expect("the image opens");

        assert_eq!(info.duration_secs, Some(2.0), "the span's length, not 4s");
        assert_eq!(info.num_frames, Some(96_000));
        assert_eq!(src.total_frames, Some(96_000));
        assert_eq!(src.pos_frames, 0, "the clock starts at the span's own 0:00");
        drop(src);

        let whole = decode_all(&path, None);
        let spanned = decode_all(&path, Some(span(1_000, Some(3_000))));
        assert_eq!(spanned, whole[48_000 * 2..144_000 * 2]);
    }

    #[test]
    fn a_span_ends_on_its_boundary_frame() {
        let fx = Fixtures::new("span-boundary");
        let path = fx.wav("image.wav", 4.0);

        let spanned = decode_all(&path, Some(span(0, Some(1_234))));
        assert_eq!(spanned.len() / 2, 59_232, "cut on the exact frame");

        let whole = decode_all(&path, None);
        assert_eq!(spanned, whole[..59_232 * 2]);
    }

    #[test]
    fn two_spans_of_one_image_cover_it_end_to_end() {
        let fx = Fixtures::new("span-adjacent");
        let path = fx.wav("image.wav", 4.0);
        let first = decode_all(&path, Some(span(0, Some(2_000))));
        let second = decode_all(&path, Some(span(2_000, Some(4_000))));
        assert_eq!(first.len() / 2, 96_000);
        assert_eq!(second.len() / 2, 96_000);

        let mut spliced = first;
        spliced.extend_from_slice(&second);
        let whole = decode_all(&path, None);
        assert_eq!(spliced.len() / 2, 192_000, "the two spans are the image");
        assert_eq!(spliced, whole);
    }

    #[test]
    fn seeking_inside_a_span_stays_inside_it_and_reads_track_relative() {
        let fx = Fixtures::new("span-seek");
        let path = fx.wav("image.wav", 4.0);
        let (mut src, _) = Source::open(&local(&path), 48_000, Some(span(1_000, Some(3_000))))
            .expect("the image opens");

        let landed = src.seek(0.5).expect("the wav seeks");
        assert!(
            (landed - 0.5).abs() < 0.05,
            "landed at {landed}, which is not half a second into the track"
        );
        assert_eq!(src.pos_frames, (landed * 48_000.0).round() as u64);
        assert!(src.pos_frames > 0 && src.pos_frames < 96_000);

        let landed = src.seek(30.0).expect("the wav seeks");
        assert!(landed <= 2.0, "landed at {landed}, past the span's end");
        assert!(
            2.0 - landed < SEEK_END_MARGIN_SECS + 0.05,
            "landed at {landed}, well short of the span's end"
        );
        let left = src.remaining().expect("the span states its length");

        let mut decoded = 0u64;
        let mut chunk = Vec::new();
        loop {
            chunk.clear();
            let more = src.next_chunk(48_000, &mut chunk);
            decoded += (chunk.len() / 2) as u64;
            if !more {
                break;
            }
        }
        assert_eq!(decoded, left);
    }

    #[test]
    fn an_open_ended_span_runs_to_the_files_end() {
        let fx = Fixtures::new("span-open-end");
        let path = fx.wav("image.wav", 4.0);
        let (src, info) =
            Source::open(&local(&path), 48_000, Some(span(3_000, None))).expect("it opens");
        assert_eq!(info.duration_secs, Some(1.0));
        assert_eq!(info.num_frames, Some(48_000));
        assert_eq!(src.total_frames, Some(48_000));
        drop(src);

        let tail = decode_all(&path, Some(span(3_000, None)));
        let whole = decode_all(&path, None);
        assert_eq!(tail.len() / 2, 48_000);
        assert_eq!(tail, whole[144_000 * 2..]);
    }

    #[test]
    fn the_pool_opens_each_entry_at_its_own_span() {
        let fx = Fixtures::new("span-pool");
        let path = fx.wav("image.wav", 4.0);
        let shared = Arc::new(Shared::new(2));
        let (producer, _consumer) = rtrb::RingBuffer::<f32>::new(16);
        let (_tx, rx) = mpsc::channel::<Cmd>();
        let mut e = Engine::new(
            StartQueue {
                locators: vec![local(&path), local(&path)],
                spans: vec![Some(span(0, Some(1_000))), Some(span(1_000, None))],
                ..StartQueue::default()
            },
            shared,
            producer,
            48_000,
            rx,
        );

        let first = e.open_at(0).expect("the image opens");
        assert_eq!(first.total_frames, Some(48_000));
        drop(first);
        let second = e.open_at(1).expect("the image opens again");
        assert_eq!(second.total_frames, Some(144_000));
        let tracks = e.shared.tracks.lock().unwrap();
        assert_eq!(tracks[0].as_ref().and_then(|t| t.duration_secs), Some(1.0));
        assert_eq!(tracks[1].as_ref().and_then(|t| t.duration_secs), Some(3.0));
    }

    #[test]
    fn remove_many_keeps_audible_even_if_named() {
        let mut e = test_engine(5);
        set_audible(&e, 1);
        e.pos = 1;
        let _ = e.remove_many(&[0, 1, 2]);
        assert!(
            e.order.iter().any(|entry| entry.id == 1),
            "audible entry kept"
        );
    }

    struct PanickingDecoder;

    impl AudioDecoder for PanickingDecoder {
        fn reset(&mut self) {
            panic!("attempt to shift left with overflow");
        }

        fn decode_ref(
            &mut self,
            _packet: &symphonia::core::packet::PacketRef<'_>,
        ) -> symphonia::core::errors::Result<symphonia::core::audio::GenericAudioBufferRef<'_>>
        {
            panic!("attempt to shift left with overflow");
        }

        fn codec_info(&self) -> &symphonia::core::codecs::CodecInfo {
            unimplemented!("a panicking decoder is never asked what it is")
        }

        fn codec_params(&self) -> &symphonia::core::codecs::audio::AudioCodecParameters {
            unimplemented!("a panicking decoder is never asked what it is")
        }

        fn finalize(&mut self) -> symphonia::core::codecs::audio::FinalizeResult {
            unimplemented!("nothing finishes a decode that panicked")
        }

        fn last_decoded(&self) -> symphonia::core::audio::GenericAudioBufferRef<'_> {
            unimplemented!("nothing decoded")
        }
    }

    #[test]
    fn a_decoder_panic_ends_the_track_rather_than_the_thread() {
        let fx = Fixtures::new("decoder-panic");
        let path = fx.wav("tone.wav", 1.0);
        let (mut src, _) = Source::open(&local(&path), 48_000, None).expect("the fixture opens");
        src.decoder = Box::new(PanickingDecoder);

        let mut out = Vec::new();
        assert!(
            !src.next_chunk(48_000, &mut out),
            "a panicked decode is the end of the stream"
        );
        assert!(out.is_empty(), "and it handed out no samples");
        assert!(src.poisoned, "the source is poisoned against a second try");

        assert!(!src.next_chunk(48_000, &mut out));
        assert!(out.is_empty());
    }

    #[test]
    fn a_panic_on_seek_reads_as_a_seek_that_failed() {
        let fx = Fixtures::new("seek-panic");
        let path = fx.wav("tone.wav", 2.0);
        let (mut src, _) = Source::open(&local(&path), 48_000, None).expect("the fixture opens");
        src.decoder = Box::new(PanickingDecoder);

        assert_eq!(src.seek_file(1.0), None, "no landing to report");
        assert!(src.poisoned);
    }

    #[test]
    fn the_decode_guard_turns_a_panic_into_an_error_on_the_file() {
        let path = "/music/broken.opus";
        let err = guard_decode("decode", path, || {
            panic!("attempt to shift left with overflow")
        })
        .expect_err("a panic is an error");
        assert!(
            err.contains("/music/broken.opus"),
            "the file is named: {err}"
        );
        assert!(err.contains("shift left with overflow"), "and why: {err}");
        assert!(
            err.starts_with("decode panicked"),
            "and what was doing it: {err}"
        );

        let err = guard_decode("probe", path, || panic!("static message"))
            .expect_err("a panic is an error");
        assert!(err.contains("static message"), "{err}");

        assert_eq!(guard_decode("decode", path, || 7).ok(), Some(7));
    }

    /// Counts the opens the engine asks of its local reader.
    fn counting_reader(opens: Arc<std::sync::atomic::AtomicUsize>) -> LocalReader {
        let plain = crate::local::local_reader();

        Arc::new(move |path| {
            opens.fetch_add(1, Ordering::Relaxed);
            plain(path)
        })
    }

    #[test]
    fn read_ahead_never_keeps_the_plain_file_open() {
        let fx = Fixtures::new("read-ahead-never");
        let path = fx.wav("tone.wav", 1.0);
        let opens = Arc::new(std::sync::atomic::AtomicUsize::new(0));

        let mut e = engine_over(vec![local(&path)]);
        e.local_reader = counting_reader(Arc::clone(&opens));
        let (src, _, _) = e.open_file_at(0).expect("it opens");

        assert_eq!(
            opens.load(Ordering::Relaxed),
            0,
            "the read-ahead path never ran"
        );
        assert!(src.ahead.is_none());
        assert!(e.shared.buffered(0).is_none(), "nothing published");
    }

    #[test]
    fn a_read_ahead_open_reads_the_same_track_as_the_file() {
        let fx = Fixtures::new("read-ahead-same");
        let path = fx.wav("tone.wav", 2.0);
        let (mut file, file_info) = Source::open(&local(&path), 48_000, None).expect("it opens");

        let mut e = engine_over(vec![local(&path)]);
        e.read_ahead = ReadAhead::Always;
        let (mut ahead, _, info) = e.open_file_at(0).expect("it opens");

        assert!(ahead.ahead.is_some(), "read into memory");
        assert_eq!(info.num_frames, file_info.num_frames);
        assert_eq!(drain_source(&mut ahead), drain_source(&mut file));

        let buffered = e.shared.buffered(0).expect("the loaded range is published");
        wait_for("the read-ahead to finish", || buffered.complete());
        assert_eq!(
            buffered.ranges(),
            vec![(0, std::fs::metadata(&path).unwrap().len())]
        );
    }

    #[test]
    fn a_read_ahead_seek_lands_where_the_files_does() {
        let fx = Fixtures::new("read-ahead-seek");
        let path = fx.wav("tone.wav", 3.0);
        let (mut file, _) = Source::open(&local(&path), 48_000, None).expect("it opens");

        let mut e = engine_over(vec![local(&path)]);
        e.read_ahead = ReadAhead::Always;
        let (mut ahead, _, _) = e.open_file_at(0).expect("it opens");

        assert_eq!(ahead.seek(2.25), file.seek(2.25));
        assert_eq!(drain_source(&mut ahead), drain_source(&mut file));
        assert_eq!(ahead.seek(0.5), file.seek(0.5), "and back");
        assert_eq!(drain_source(&mut ahead), drain_source(&mut file));
    }

    #[test]
    fn a_file_over_the_cap_reads_from_disk() {
        let fx = Fixtures::new("read-ahead-cap");
        let path = fx.wav("tone.wav", 1.0);

        let mut e = engine_over(vec![local(&path)]);
        e.read_ahead = ReadAhead::Always;
        e.read_ahead_cap = 1024;
        let (mut src, _, _) = e.open_file_at(0).expect("it opens");

        assert!(src.ahead.is_none());
        assert!(e.shared.buffered(0).is_none());
        assert!(!drain_source(&mut src).is_empty(), "and still plays");
    }

    #[test]
    fn a_missing_file_under_read_ahead_skips_the_way_it_always_has() {
        let fx = Fixtures::new("read-ahead-missing");
        let gone = fx.missing("gone.wav");
        let there = fx.wav("there.wav", 0.5);

        let mut e = engine_over(vec![local(&gone), local(&there)]);
        e.read_ahead = ReadAhead::Always;
        let (_, at, _) = e.open_file_at(0).expect("the second opens");

        assert_eq!(at, 1, "the missing file was stepped over");
    }

    #[test]
    fn the_read_ahead_command_applies_from_the_next_open() {
        let fx = Fixtures::new("read-ahead-cmd");
        let path = fx.wav("tone.wav", 0.5);

        let mut run = Running::start(vec![local(&path), local(&path)]);
        run.tx.send(Cmd::SetReadAhead(ReadAhead::Always)).unwrap();

        let shared = Arc::clone(&run.shared);
        let mut seen = false;
        wait_for("the second track to open", || {
            run.pump();
            seen |= shared.buffered(1).is_some();
            seen || shared.ended.load(Ordering::Relaxed)
        });

        assert!(seen, "the second open went through memory");
        run.quit();
    }

    /// Notes how far playback had got the first time each file was opened for reading ahead.
    fn watching_reader(
        shared: Arc<Shared>,
        opens: Arc<std::sync::Mutex<Vec<(String, u64)>>>,
    ) -> LocalReader {
        let plain = crate::local::local_reader();

        Arc::new(move |path| {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let heard = shared.frames_consumed.load(Ordering::Relaxed);
            opens.lock().unwrap().push((name, heard));

            plain(path)
        })
    }

    fn opens_of(opens: &std::sync::Mutex<Vec<(String, u64)>>, name: &str) -> Vec<u64> {
        let opens = opens.lock().unwrap();
        opens
            .iter()
            .filter(|(n, _)| n == name)
            .map(|(_, heard)| *heard)
            .collect()
    }

    #[test]
    fn the_next_track_is_read_ahead_long_before_this_one_ends() {
        let fx = Fixtures::new("prefetch-gapless");
        let (a, b) = (fx.wav("a.wav", 1.0), fx.wav("b.wav", 0.5));
        let opens = Arc::new(std::sync::Mutex::new(Vec::new()));

        let watched = Arc::clone(&opens);
        let mut run = Running::configured(vec![local(&a), local(&b)], move |e| {
            e.read_ahead = ReadAhead::Always;
            e.local_reader = watching_reader(Arc::clone(&e.shared), watched);
        });
        run.play_out();

        let b_opens = opens_of(&opens, "b.wav");
        assert_eq!(b_opens.len(), 1, "one open, by the prefetch: {b_opens:?}");
        // The ring holds 4096 frames, so an open at the end of a would come past 43,904 heard.
        assert!(
            b_opens[0] < 24_000,
            "opened at {} frames into a",
            b_opens[0]
        );
        assert_eq!(run.samples / 2, 72_000, "both tracks, every frame");
        run.quit();
    }

    #[test]
    fn a_crossfade_takes_the_prefetched_track_too() {
        let fx = Fixtures::new("prefetch-fade");
        let (a, b) = (fx.wav("a.wav", 1.0), fx.wav("b.wav", 1.0));
        let opens = Arc::new(std::sync::Mutex::new(Vec::new()));

        let watched = Arc::clone(&opens);
        let mut run = Running::configured(vec![local(&a), local(&b)], move |e| {
            e.read_ahead = ReadAhead::Always;
            e.local_reader = watching_reader(Arc::clone(&e.shared), watched);
            e.fade_secs = 0.2;
        });

        let shared = Arc::clone(&run.shared);
        let mut faded = false;
        wait_for("the queue to play out", || {
            run.pump();
            faded |= shared.fade_len.load(Ordering::Relaxed) > 0;
            shared.ended.load(Ordering::Relaxed)
        });

        assert!(faded, "the boundary crossfaded");
        let b_opens = opens_of(&opens, "b.wav");
        assert_eq!(b_opens.len(), 1, "the fade opened nothing new: {b_opens:?}");
        assert!(
            b_opens[0] < 24_000,
            "opened at {} frames into a",
            b_opens[0]
        );
        run.quit();
    }

    fn prefetched_idx(e: &Engine) -> Option<usize> {
        e.prefetch.as_ref().map(|p| p.idx)
    }

    fn opened_ahead(e: &mut Engine) -> Option<Source> {
        let source = e.open_at(0);
        let buffered = source
            .as_ref()
            .and_then(|src| src.ahead.as_ref())
            .map(|ahead| Arc::clone(&ahead.buffered))
            .expect("read ahead");
        wait_for("the first track to load", || buffered.complete());

        source
    }

    #[test]
    fn the_prefetch_follows_the_queue_through_edits() {
        let fx = Fixtures::new("prefetch-edits");
        let tracks: Vec<_> = ["a.wav", "b.wav", "c.wav", "d.wav"]
            .iter()
            .map(|name| local(fx.wav(name, 0.25)))
            .collect();

        let mut e = engine_over(tracks);
        e.read_ahead = ReadAhead::Always;
        let source = opened_ahead(&mut e);

        e.tend_prefetch(source.as_ref());
        assert_eq!(prefetched_idx(&e), Some(1));

        e.remove(1);
        e.tend_prefetch(source.as_ref());
        assert_eq!(prefetched_idx(&e), Some(2), "a removal moves it on");

        e.move_entry(3, Some(0));
        e.tend_prefetch(source.as_ref());
        assert_eq!(prefetched_idx(&e), Some(3), "a reorder moves it on");

        let source = e.skip_to(source, e.find(2).unwrap(), false, None);
        e.tend_prefetch(source.as_ref());
        assert_eq!(
            prefetched_idx(&e),
            None,
            "a skip to the last track leaves nothing next"
        );

        e.read_ahead = ReadAhead::Never;
        let source = e.skip_to(source, 0, false, None);
        e.tend_prefetch(source.as_ref());
        assert_eq!(prefetched_idx(&e), None, "and never under Never");
    }

    #[test]
    fn the_prefetch_stays_inside_the_cap_with_the_playing_track() {
        let fx = Fixtures::new("prefetch-cap");
        let (a, b) = (fx.wav("a.wav", 0.5), fx.wav("b.wav", 0.5));
        let size = std::fs::metadata(&a).unwrap().len();

        let mut e = engine_over(vec![local(&a), local(&b)]);
        e.read_ahead = ReadAhead::Always;
        e.read_ahead_cap = size * 2 - 1;
        let source = opened_ahead(&mut e);

        e.tend_prefetch(source.as_ref());
        let handle = e.prefetch.take().expect("a prefetch ran").handle;
        assert!(
            matches!(handle.join(), Ok(Prefetched::Retry)),
            "both tracks don't fit, so the next waits for its own open"
        );

        let (next, _, _) = e.open_file_at(1).expect("it opens");
        assert!(next.ahead.is_some(), "on its own, it fits");
    }

    /// Holds every read that starts in `stall` until released, the way a network mount holds a
    /// read it can't answer. The tail stays readable: every open reads it for trailing tags.
    struct StalledFile {
        bytes: Vec<u8>,
        stall: std::ops::Range<u64>,
        released: Arc<AtomicBool>,
        tail_read: AtomicBool,
    }

    impl StalledFile {
        /// An open's first read is the tail, and the download makes one read at a time. Until
        /// the tail is in, the bytes ahead of the stall come slowly, or a download that got
        /// to the stall first would hold that open for good.
        fn pace(&self, offset: u64, len: usize) -> usize {
            if offset >= self.stall.end {
                self.tail_read.store(true, Ordering::Relaxed);
            }

            if self.tail_read.load(Ordering::Relaxed) || self.released.load(Ordering::Relaxed) {
                return len;
            }

            std::thread::sleep(StdDuration::from_millis(2));
            len.min(256)
        }
    }

    impl crate::plugin::ReadAt for StalledFile {
        fn read_at(&self, offset: u64, len: usize) -> Result<Vec<u8>, String> {
            let len = self.pace(offset, len);

            while self.stall.contains(&offset) && !self.released.load(Ordering::Relaxed) {
                std::thread::sleep(StdDuration::from_millis(2));
            }

            let cap = match self.released.load(Ordering::Relaxed) || offset >= self.stall.end {
                true => self.bytes.len(),
                false => self.stall.start as usize,
            };
            let start = (offset as usize).min(cap);
            let end = (start + len).min(cap);

            Ok(self.bytes[start..end].to_vec())
        }
    }

    /// Stalls the named file from `from` to near its end; every other file reads as usual.
    fn stalling_reader(name: &'static str, from: u64, released: Arc<AtomicBool>) -> LocalReader {
        let plain = crate::local::local_reader();

        Arc::new(move |path| {
            if path.file_name().is_none_or(|n| n != name) {
                return plain(path);
            }

            let bytes = std::fs::read(path)?;
            let length = bytes.len() as u64;
            let stalled = StalledFile {
                bytes,
                stall: from..length.saturating_sub(4096),
                released: Arc::clone(&released),
                tail_read: AtomicBool::new(false),
            };

            Ok((Box::new(stalled) as Box<dyn crate::plugin::ReadAt>, length))
        })
    }

    /// A 4 s track that stalls about 1.5 s in, then a short one after it.
    fn stalled_run(fx: &Fixtures) -> (Running, Arc<AtomicBool>) {
        stalled_run_over(fx.wav("a.wav", 4.0), fx)
    }

    fn stalled_run_over(a: PathBuf, fx: &Fixtures) -> (Running, Arc<AtomicBool>) {
        stalled_from(a, 300_000, fx)
    }

    fn stalled_from(a: PathBuf, from: u64, fx: &Fixtures) -> (Running, Arc<AtomicBool>) {
        let b = fx.wav("b.wav", 0.25);
        let released = Arc::new(AtomicBool::new(false));

        let name: &'static str = match a.extension().and_then(|e| e.to_str()) {
            Some("flac") => "a.flac",
            _ => "a.wav",
        };
        let reader = stalling_reader(name, from, Arc::clone(&released));
        let run = Running::configured(vec![local(&a), local(&b)], move |e| {
            e.read_ahead = ReadAhead::Always;
            e.local_reader = reader;
        });

        (run, released)
    }

    fn wait_until_waiting(run: &mut Running) {
        let shared = Arc::clone(&run.shared);
        wait_for("the waiting state", || {
            run.pump();
            shared.stream_state(0) == Some(StreamState::Waiting)
        });
    }

    /// What the Player does for a command that answers now: raise the flag, then send.
    fn send_now(run: &Running, cmd: Cmd) {
        run.shared.interrupt();
        run.tx.send(cmd).expect("the engine is listening");
    }

    fn answered_within(what: &str, limit: StdDuration, mut done: impl FnMut() -> bool) {
        let began = Instant::now();
        wait_for(what, &mut done);

        let took = began.elapsed();
        assert!(took < limit, "{what} took {took:?}");
    }

    #[test]
    fn a_stalled_disk_still_answers_pause_and_next() {
        let fx = Fixtures::new("stall-commands");
        let (mut run, released) = stalled_run(&fx);
        wait_until_waiting(&mut run);

        let heard = run.samples / 2;
        assert!(heard < 192_000, "stalled partway, at {heard} frames");

        let shared = Arc::clone(&run.shared);
        send_now(&run, Cmd::TogglePause);
        answered_within("the pause", StdDuration::from_millis(100), || {
            !shared.playing.load(Ordering::Relaxed)
        });

        send_now(&run, Cmd::Next);
        answered_within("the skip", StdDuration::from_millis(100), || {
            shared.tracks.lock().unwrap()[1].is_some()
        });

        wait_for("the waiting state to clear", || {
            shared.stream_state(0).is_none()
        });
        released.store(true, Ordering::Relaxed);
        run.quit();
    }

    #[test]
    fn the_waiting_state_clears_when_the_bytes_come_in() {
        let fx = Fixtures::new("stall-clears");
        let (mut run, released) = stalled_run(&fx);
        wait_until_waiting(&mut run);

        released.store(true, Ordering::Relaxed);
        let shared = Arc::clone(&run.shared);
        wait_for("the waiting state to clear", || {
            run.pump();
            shared.stream_state(0).is_none()
        });

        run.play_out();
        assert_eq!(run.samples / 2, 204_000, "nothing lost across the stall");
        run.quit();
    }

    /// A FLAC seek reads the stalled bytes, so the command calls it off and the loop owes it.
    #[test]
    fn a_seek_into_bytes_not_loaded_keeps_the_commands_moving() {
        let fx = Fixtures::new("stall-seek");
        let a = flac_fixture(&fx, "a.flac", 4.0);
        let (mut run, released) = stalled_run_over(a, &fx);
        wait_until_waiting(&mut run);

        run.tx.send(Cmd::Seek(3.5)).unwrap();
        // Long enough for the seek to be waiting on the stalled bytes before the pause comes.
        std::thread::sleep(StdDuration::from_millis(300));

        let shared = Arc::clone(&run.shared);
        send_now(&run, Cmd::TogglePause);
        answered_within(
            "the pause after the seek",
            StdDuration::from_millis(100),
            || !shared.playing.load(Ordering::Relaxed),
        );

        released.store(true, Ordering::Relaxed);
        send_now(&run, Cmd::TogglePause);
        wait_for("playback from the seek", || {
            run.pump();
            shared
                .position(48_000)
                .is_some_and(|(track, secs)| track == 0 && secs > 3.5)
        });

        run.play_out();
        run.quit();
    }

    /// A FLAC file of verbatim frames, enough of the format for a decoder to seek in: a seek with
    /// no seek table searches the file, reading as it goes.
    fn flac_fixture(fx: &Fixtures, name: &str, secs: f64) -> PathBuf {
        const BLOCK: usize = 4096;
        let rate = 48_000u32;
        let frames = (secs * rate as f64) as usize;

        fn crc8(bytes: &[u8]) -> u8 {
            bytes.iter().fold(0u8, |mut crc, b| {
                crc ^= b;
                for _ in 0..8 {
                    crc = if crc & 0x80 != 0 {
                        (crc << 1) ^ 0x07
                    } else {
                        crc << 1
                    };
                }
                crc
            })
        }

        fn crc16(bytes: &[u8]) -> u16 {
            bytes.iter().fold(0u16, |mut crc, b| {
                crc ^= (*b as u16) << 8;
                for _ in 0..8 {
                    crc = if crc & 0x8000 != 0 {
                        (crc << 1) ^ 0x8005
                    } else {
                        crc << 1
                    };
                }
                crc
            })
        }

        fn utf8(n: u32, out: &mut Vec<u8>) {
            match n {
                0..=0x7f => out.push(n as u8),
                0x80..=0x7ff => out.extend([0xc0 | (n >> 6) as u8, 0x80 | (n & 0x3f) as u8]),
                _ => out.extend([
                    0xe0 | (n >> 12) as u8,
                    0x80 | ((n >> 6) & 0x3f) as u8,
                    0x80 | (n & 0x3f) as u8,
                ]),
            }
        }

        let mut out = b"fLaC".to_vec();
        out.extend([0x80, 0, 0, 34]);
        out.extend((BLOCK as u16).to_be_bytes());
        out.extend((BLOCK as u16).to_be_bytes());
        out.extend([0; 6]);
        // 20 bits of rate, 3 of channels less one, 5 of bits per sample less one, 36 of length.
        let packed: u64 = ((rate as u64) << 44) | (1 << 41) | (15 << 36) | frames as u64;
        out.extend(packed.to_be_bytes());
        out.extend([0; 16]);

        for (n, start) in (0..frames).step_by(BLOCK).enumerate() {
            let len = BLOCK.min(frames - start);
            let mut frame = vec![0xff, 0xf8];
            let size_code = if len == BLOCK { 0xc0 } else { 0x70 };
            frame.push(size_code | 0x0a);
            frame.push(0x18);
            utf8(n as u32, &mut frame);
            if len != BLOCK {
                frame.extend(((len - 1) as u16).to_be_bytes());
            }
            frame.push(crc8(&frame));

            for _channel in 0..2 {
                frame.push(0x02);
                for i in start..start + len {
                    let t = i as f64 * 440.0 * std::f64::consts::TAU / rate as f64;
                    frame.extend(((t.sin() * 8000.0) as i16).to_be_bytes());
                }
            }
            let crc = crc16(&frame);
            frame.extend(crc.to_be_bytes());
            out.extend(frame);
        }

        let path = fx.0.join(name);
        std::fs::write(&path, out).expect("writing the fixture");
        path
    }

    #[test]
    fn the_flac_fixture_decodes_and_seeks() {
        let fx = Fixtures::new("flac-fixture");
        let path = flac_fixture(&fx, "tone.flac", 1.5);

        let (mut src, info) = Source::open(&local(&path), 48_000, None).expect("it opens");
        assert_eq!(info.num_frames, Some(72_000));
        let landed = src.seek(1.0).expect("it seeks");
        assert!((landed - 1.0).abs() < 0.1, "landed at {landed}");
        assert!(!drain_source(&mut src).is_empty());
    }

    #[test]
    fn a_seek_a_command_calls_off_is_owed_and_lands_later() {
        let fx = Fixtures::new("owed-seek");
        let path = flac_fixture(&fx, "tone.flac", 4.0);
        let released = Arc::new(AtomicBool::new(false));

        let mut e = engine_over(vec![local(&path)]);
        e.read_ahead = ReadAhead::Always;
        e.local_reader = stalling_reader("tone.flac", 400_000, Arc::clone(&released));
        let (e, opened) = within("the open", move || {
            let opened = e.open_file_at(0);
            (e, opened)
        });
        let (mut src, _, _) = opened.expect("the head is in");

        let buffered = src.ahead.as_ref().map(|a| Arc::clone(&a.buffered)).unwrap();
        wait_for("the download to reach the stall", || {
            buffered.ready(0, 400_000)
        });

        let yield_seek = Arc::clone(&e.shared.yield_seek);
        let caller = std::thread::spawn(move || {
            std::thread::sleep(StdDuration::from_millis(100));
            yield_seek.store(true, Ordering::Relaxed);
        });

        let began = Instant::now();
        let (mut src, landed) = within("the called-off seek", move || {
            let landed = src.seek_owing(3.5);
            (src, landed)
        });
        assert_eq!(landed, None, "called off");
        assert!(began.elapsed() < StdDuration::from_secs(2));
        assert_eq!(src.owed_seek, Some(3.5));
        assert!(!src.gate_open(), "nothing decodes while the seek is owed");
        caller.join().unwrap();

        e.shared.yield_seek.store(false, Ordering::Relaxed);
        released.store(true, Ordering::Relaxed);
        let (src, landed) = within("the owed seek", move || {
            let landed = src.seek_owing(3.5);
            (src, landed)
        });
        let landed = landed.expect("it lands once the bytes come in");
        assert!((landed - 3.5).abs() < 0.1, "landed at {landed}");
        assert_eq!(src.owed_seek, None);
    }

    /// What the Player does for a command that doesn't answer now.
    fn send_queued(run: &Running, cmd: Cmd) {
        run.shared.command_sent();
        run.tx.send(cmd).expect("the engine is listening");
    }

    #[test]
    fn a_volume_change_goes_through_a_stalled_seek() {
        let fx = Fixtures::new("stall-volume");
        let a = flac_fixture(&fx, "a.flac", 4.0);
        let (mut run, released) = stalled_run_over(a, &fx);
        wait_until_waiting(&mut run);

        send_queued(&run, Cmd::Seek(3.5));
        std::thread::sleep(StdDuration::from_millis(300));

        let shared = Arc::clone(&run.shared);
        send_queued(&run, Cmd::Volume(0.5));
        answered_within("the volume", StdDuration::from_millis(100), || {
            f32::from_bits(shared.volume_bits.load(Ordering::Relaxed)) == 0.5
        });

        send_queued(&run, Cmd::SetGainRule(gain::GainRule::default()));
        send_queued(&run, Cmd::Volume(0.25));
        answered_within(
            "a volume queued behind a gain change",
            StdDuration::from_millis(100),
            || f32::from_bits(shared.volume_bits.load(Ordering::Relaxed)) == 0.25,
        );

        released.store(true, Ordering::Relaxed);
        run.quit();
    }

    #[test]
    fn a_command_whose_flag_was_cleared_still_gets_through_a_stalled_seek() {
        let fx = Fixtures::new("stall-late-send");
        let a = flac_fixture(&fx, "a.flac", 4.0);
        let (mut run, released) = stalled_run_over(a, &fx);
        wait_until_waiting(&mut run);

        send_queued(&run, Cmd::Seek(3.5));
        std::thread::sleep(StdDuration::from_millis(300));

        // The pass that took the seek cleared its flag and holds for the bytes. A sender that
        // raised before that clear sends into the hold with no flag up.
        assert!(!run.shared.yield_seek.load(Ordering::Relaxed));

        let shared = Arc::clone(&run.shared);
        deliver(&run.shared, &run.tx, Cmd::Volume(0.5));
        answered_within("the volume", StdDuration::from_millis(100), || {
            f32::from_bits(shared.volume_bits.load(Ordering::Relaxed)) == 0.5
        });

        released.store(true, Ordering::Relaxed);
        run.quit();
    }

    #[test]
    fn the_latest_seek_replaces_a_stalled_one() {
        let fx = Fixtures::new("stall-reseek");
        // A FLAC seek with no seek table searches from the middle of the file, so the stall
        // starts past it: a seek to the start stays in loaded bytes, one to 3.5 s doesn't.
        let a = flac_fixture(&fx, "a.flac", 4.0);
        let (mut run, released) = stalled_from(a, 600_000, &fx);
        wait_until_waiting(&mut run);

        send_queued(&run, Cmd::Seek(3.5));
        std::thread::sleep(StdDuration::from_millis(300));

        // Behind where the stall stopped playback, so it plays while the first target's bytes
        // are still held.
        let stopped_at = run.shared.position(48_000).map_or(0.0, |(_, secs)| secs);
        assert!(stopped_at > 1.0, "stalled at {stopped_at}");

        send_queued(&run, Cmd::Seek(0.1));
        let shared = Arc::clone(&run.shared);
        wait_for("playback from the second seek", || {
            run.pump();
            shared
                .position(48_000)
                .is_some_and(|(track, secs)| track == 0 && secs < 0.6)
        });
        assert!(!released.load(Ordering::Relaxed), "with the stall still on");

        released.store(true, Ordering::Relaxed);
        run.play_out();
        run.quit();
    }

    const FULL_RING: usize = 48_000 * 2;
    const HALF_SECOND: usize = 48_000;

    #[test]
    fn only_a_track_in_memory_fills_past_the_half_second() {
        let fx = Fixtures::new("ring-depth");
        let path = fx.wav("tone.wav", 3.0);

        let cases = [
            ("never", ReadAhead::Never, u64::MAX, HALF_SECOND),
            ("over the cap", ReadAhead::Always, 1024, HALF_SECOND),
            ("in memory", ReadAhead::Always, u64::MAX, FULL_RING),
        ];
        for (what, mode, cap, want) in cases {
            let mut run = Running::full_size(vec![local(&path)], |e| {
                e.read_ahead = mode;
                e.read_ahead_cap = cap;
            });
            assert_eq!(run.settled_fill(), want, "{what}");

            // Most of it played, then left to refill: still no deeper.
            run.consume(want * 3 / 4);
            assert_eq!(run.settled_fill(), want, "{what}, refilled");
            run.quit();
        }
    }

    struct HandOff {
        before: usize,
        after: usize,
        faded: bool,
        cuts: u64,
        heard: u64,
    }

    /// Two tracks, only one of them small enough to read into memory, played across the
    /// boundary at whatever pace the decode thread keeps up with.
    fn hand_off(name: &str, first_in_memory: bool, fade: f32) -> HandOff {
        let fx = Fixtures::new(name);
        let (a, b) = match first_in_memory {
            true => (fx.wav("a.wav", 3.0), fx.wav("b.wav", 4.0)),
            false => (fx.wav("a.wav", 4.0), fx.wav("b.wav", 3.0)),
        };
        let larger = std::fs::metadata(&a)
            .unwrap()
            .len()
            .max(std::fs::metadata(&b).unwrap().len());

        let mut run = Running::full_size(vec![local(&a), local(&b)], |e| {
            e.read_ahead = ReadAhead::Always;
            e.read_ahead_cap = larger - 1;
            e.fade_secs = fade;
        });
        let before = run.settled_fill();
        let cuts = run.cuts();

        let shared = Arc::clone(&run.shared);
        let mut faded = false;
        // The shared fade window stays published after it closes, so past it is where it ends.
        wait_for("the second track, past any fade", || {
            run.consume(1920);
            let len = shared.fade_len.load(Ordering::Relaxed);
            faded |= len > 0;
            let fade_end = shared.fade_at.load(Ordering::Relaxed) + len;

            run.audible() == Some(1) && (len == 0 || run.samples / 2 > fade_end)
        });
        let after = run.settled_fill();
        let cuts = run.cuts() - cuts;

        run.play_out();
        let heard = run.samples / 2;
        run.quit();

        HandOff {
            before,
            after,
            faded,
            cuts,
            heard,
        }
    }

    #[test]
    fn the_ring_drains_to_the_half_second_behind_a_track_read_from_disk() {
        let h = hand_off("depth-down", true, 0.0);

        assert_eq!(h.before, FULL_RING, "a second behind the track in memory");
        assert_eq!(h.after, HALF_SECOND, "and no more once it has drained");
        assert_eq!(h.cuts, 0, "nothing flushed at the hand-off");
        assert_eq!(h.heard, 336_000, "every frame of both");
    }

    #[test]
    fn the_ring_deepens_behind_a_track_read_into_memory() {
        let h = hand_off("depth-up", false, 0.0);

        assert_eq!(h.before, HALF_SECOND);
        assert_eq!(h.after, FULL_RING);
        assert_eq!(h.cuts, 0);
        assert_eq!(h.heard, 336_000);
    }

    #[test]
    fn a_crossfade_out_of_memory_keeps_the_depth_until_the_fade_ends() {
        let h = hand_off("depth-fade-down", true, 0.3);

        assert!(h.faded, "the boundary crossfaded");
        assert_eq!(h.before, FULL_RING);
        assert_eq!(h.after, HALF_SECOND);
        assert_eq!(h.cuts, 0);
    }

    #[test]
    fn a_crossfade_into_memory_deepens_the_ring() {
        let h = hand_off("depth-fade-up", false, 0.3);

        assert!(h.faded, "the boundary crossfaded");
        assert_eq!(h.before, HALF_SECOND);
        assert_eq!(h.after, FULL_RING);
        assert_eq!(h.cuts, 0);
    }

    #[test]
    fn a_fade_holds_the_depth_while_either_side_is_in_memory() {
        let fx = Fixtures::new("depth-either");
        let (a, b) = (fx.wav("a.wav", 0.5), fx.wav("b.wav", 0.5));

        let mut e = engine_over(vec![local(&a), local(&b)]);
        e.read_ahead = ReadAhead::Always;
        let ahead = e.open_file_at(0).expect("it opens").0;
        e.read_ahead = ReadAhead::Never;
        let plain = e.open_file_at(1).expect("it opens").0;

        assert!(e.fills_deep(Some(&ahead)));
        assert!(!e.fills_deep(Some(&plain)));
        assert!(!e.fills_deep(None));

        e.fade = Some(Fade {
            src: ahead,
            buf: Vec::new(),
            read: 0,
            take: Vec::new(),
            done: 0,
            len: 0,
            ended: false,
        });
        assert!(e.fills_deep(Some(&plain)), "the fading track is in memory");
    }

    /// Holds every read of the named file until released, noting when the first one began.
    fn blocked_reader(
        name: &'static str,
        released: Arc<AtomicBool>,
        began: Arc<std::sync::Mutex<Option<Instant>>>,
    ) -> LocalReader {
        let plain = crate::local::local_reader();

        Arc::new(move |path| {
            if path.file_name().is_none_or(|n| n != name) {
                return plain(path);
            }

            let bytes = std::fs::read(path)?;
            let length = bytes.len() as u64;
            let blocked = BlockedFile {
                bytes,
                released: Arc::clone(&released),
                began: Arc::clone(&began),
            };

            Ok((Box::new(blocked) as Box<dyn crate::plugin::ReadAt>, length))
        })
    }

    struct BlockedFile {
        bytes: Vec<u8>,
        released: Arc<AtomicBool>,
        began: Arc<std::sync::Mutex<Option<Instant>>>,
    }

    impl crate::plugin::ReadAt for BlockedFile {
        fn read_at(&self, offset: u64, len: usize) -> Result<Vec<u8>, String> {
            self.began.lock().unwrap().get_or_insert_with(Instant::now);
            while !self.released.load(Ordering::Relaxed) {
                std::thread::sleep(StdDuration::from_millis(2));
            }

            let start = (offset as usize).min(self.bytes.len());
            let end = (start + len).min(self.bytes.len());

            Ok(self.bytes[start..end].to_vec())
        }
    }

    /// Plays in real time into the next track's open, which stalls, and says how long the
    /// audio kept coming after the decode thread got stuck in it.
    fn audio_after_a_stalled_open(first_in_memory: bool) -> StdDuration {
        let fx = Fixtures::new(if first_in_memory {
            "flow-deep"
        } else {
            "flow-steady"
        });
        let (a, b) = (fx.wav("a.wav", 3.0), fx.wav("b.wav", 2.5));
        let (size_a, size_b) = (
            std::fs::metadata(&a).unwrap().len(),
            std::fs::metadata(&b).unwrap().len(),
        );
        // Either way b fits alone but not beside a, so nothing prefetches it.
        let cap = match first_in_memory {
            true => size_a + size_b - 1,
            false => size_b,
        };

        let released = Arc::new(AtomicBool::new(false));
        let began = Arc::new(std::sync::Mutex::new(None));
        let reader = blocked_reader("b.wav", Arc::clone(&released), Arc::clone(&began));
        let mut run = Running::full_size(vec![local(&a), local(&b)], move |e| {
            e.read_ahead = ReadAhead::Always;
            e.read_ahead_cap = cap;
            e.local_reader = reader;
        });

        let started = Instant::now();
        let mut starved = None;
        while starved.is_none() && started.elapsed() < StdDuration::from_secs(8) {
            std::thread::sleep(StdDuration::from_millis(2));

            let due = (started.elapsed().as_secs_f64() * 48_000.0) as u64 * 2;
            let want = due.saturating_sub(run.samples) as usize;
            let had = run.consumer.slots();
            run.consume(want);

            let stuck = *began.lock().unwrap();
            if let Some(stuck) = stuck.filter(|_| had < want) {
                starved = Some(stuck.elapsed());
            }
        }

        released.store(true, Ordering::Relaxed);
        run.quit();

        starved.expect("the audio ran out")
    }

    #[test]
    #[ignore = "plays in real time for about seven seconds"]
    fn measure_audio_left_when_the_next_open_stalls() {
        let steady = audio_after_a_stalled_open(false);
        let deep = audio_after_a_stalled_open(true);
        println!("audio after the stalled open: {steady:?} at 0.5 s, {deep:?} at 1.0 s");

        assert!(deep > steady);
    }

    struct CountedFile {
        inner: Box<dyn crate::plugin::ReadAt>,
        bytes: Arc<AtomicU64>,
    }

    impl crate::plugin::ReadAt for CountedFile {
        fn read_at(&self, offset: u64, len: usize) -> Result<Vec<u8>, String> {
            let read = self.inner.read_at(offset, len)?;
            self.bytes.fetch_add(read.len() as u64, Ordering::Relaxed);

            Ok(read)
        }
    }

    /// Counts every byte the read-ahead takes from the disk.
    fn byte_counting_reader(bytes: Arc<AtomicU64>) -> LocalReader {
        let plain = crate::local::local_reader();

        Arc::new(move |path| {
            let (inner, length) = plain(path)?;
            let counted = CountedFile {
                inner,
                bytes: Arc::clone(&bytes),
            };

            Ok((Box::new(counted) as Box<dyn crate::plugin::ReadAt>, length))
        })
    }

    /// The waveform's decode with the path decode counted.
    fn waveform_of(
        path: &Path,
        loaded: Option<Arc<dyn crate::download::Buffered>>,
        stop: &AtomicBool,
        path_reads: &std::sync::atomic::AtomicUsize,
    ) -> Result<PeakLanes, String> {
        track_peaks_with(path, loaded, 64, stop, |path, bins| {
            path_reads.fetch_add(1, Ordering::Relaxed);
            decode_peaks(path, bins)
        })
    }

    #[test]
    fn a_waveform_comes_from_the_read_ahead_and_matches_the_files() {
        let fx = Fixtures::new("waveform-ahead");
        let wav = fx.wav("tone.wav", 1.5);
        let flac = flac_fixture(&fx, "tone.flac", 1.5);

        for path in [wav, flac] {
            let from_file = decode_peaks(&path, 64).unwrap();
            let bytes = Arc::new(AtomicU64::new(0));
            let path_reads = std::sync::atomic::AtomicUsize::new(0);

            let mut e = engine_over(vec![local(&path)]);
            e.read_ahead = ReadAhead::Always;
            e.local_reader = byte_counting_reader(Arc::clone(&bytes));
            let (src, _, _) = e.open_file_at(0).expect("it opens");
            let loaded = e.shared.buffered(0).expect("read into memory");

            let peaks = waveform_of(&path, Some(loaded), &AtomicBool::new(false), &path_reads);
            assert_eq!(peaks.unwrap(), from_file, "{}", path.display());
            assert_eq!(
                path_reads.load(Ordering::Relaxed),
                0,
                "the file wasn't decoded again"
            );
            assert_eq!(
                bytes.load(Ordering::Relaxed),
                std::fs::metadata(&path).unwrap().len(),
                "every byte read from the disk once"
            );
            drop(src);
        }
    }

    #[test]
    fn without_a_read_ahead_the_waveform_reads_the_file() {
        let fx = Fixtures::new("waveform-plain");
        let path = fx.wav("tone.wav", 1.0);
        let from_file = decode_peaks(&path, 64).unwrap();

        for (what, mode, cap) in [
            ("never", ReadAhead::Never, u64::MAX),
            ("over the cap", ReadAhead::Always, 1024),
        ] {
            let mut e = engine_over(vec![local(&path)]);
            e.read_ahead = mode;
            e.read_ahead_cap = cap;
            let _src = e.open_file_at(0).expect("it opens");
            let loaded = e.shared.buffered(0);
            assert!(loaded.is_none(), "{what}: nothing published");

            let path_reads = std::sync::atomic::AtomicUsize::new(0);
            let peaks = waveform_of(&path, loaded, &AtomicBool::new(false), &path_reads);
            assert_eq!(peaks.unwrap(), from_file, "{what}");
            assert_eq!(path_reads.load(Ordering::Relaxed), 1, "{what}");
        }
    }

    #[test]
    fn a_waveform_asked_for_early_waits_for_the_load_or_a_stop() {
        let fx = Fixtures::new("waveform-early");
        let path = flac_fixture(&fx, "tone.flac", 4.0);
        let from_file = decode_peaks(&path, 64).unwrap();

        for stopped in [false, true] {
            let released = Arc::new(AtomicBool::new(false));
            let mut e = engine_over(vec![local(&path)]);
            e.read_ahead = ReadAhead::Always;
            e.local_reader = stalling_reader("tone.flac", 400_000, Arc::clone(&released));
            let (e, opened) = within("the open", move || {
                let opened = e.open_file_at(0);
                (e, opened)
            });
            let _src = opened.expect("the head is in");
            let loaded = e.shared.buffered(0).expect("read into memory");

            let stop = Arc::new(AtomicBool::new(false));
            let (tx, rx) = mpsc::channel();
            let (waiting_path, waiting_stop) = (path.clone(), Arc::clone(&stop));
            std::thread::spawn(move || {
                let path_reads = std::sync::atomic::AtomicUsize::new(0);
                let peaks = waveform_of(&waiting_path, Some(loaded), &waiting_stop, &path_reads);
                let _ = tx.send((peaks, path_reads.load(Ordering::Relaxed)));
            });

            let early = rx.recv_timeout(StdDuration::from_millis(300));
            assert!(early.is_err(), "it waits while the bytes are held");

            match stopped {
                true => stop.store(true, Ordering::Relaxed),
                false => released.store(true, Ordering::Relaxed),
            }
            let (peaks, path_reads) = rx
                .recv_timeout(StdDuration::from_secs(10))
                .expect("it answers once the load ends or it's stopped");

            assert_eq!(path_reads, 0, "never the file");
            match stopped {
                true => assert!(peaks.is_err(), "called off"),
                false => assert_eq!(peaks.unwrap(), from_file),
            }
            released.store(true, Ordering::Relaxed);
        }
    }

    #[test]
    fn a_waveform_grows_from_a_loading_read_ahead_until_its_stopped() {
        let fx = Fixtures::new("waveform-grows");
        let path = flac_fixture(&fx, "tone.flac", 4.0);

        for stopped in [false, true] {
            let released = Arc::new(AtomicBool::new(false));
            let mut e = engine_over(vec![local(&path)]);
            e.read_ahead = ReadAhead::Always;
            e.local_reader = stalling_reader("tone.flac", 400_000, Arc::clone(&released));
            let (e, opened) = within("the open", move || {
                let opened = e.open_file_at(0);
                (e, opened)
            });
            let _src = opened.expect("the head is in");
            let loaded = e.shared.buffered(0).expect("read into memory");

            let stop = Arc::new(AtomicBool::new(false));
            let known = Arc::new(std::sync::Mutex::new(None));
            let (tx, rx) = mpsc::channel();
            let (trail_stop, trail_known) = (Arc::clone(&stop), Arc::clone(&known));
            std::thread::spawn(move || {
                let result = decode_peaks_trailing(loaded, 4.0, 64, trail_stop, |_, bins| {
                    *trail_known.lock().unwrap() = Some(bins);
                });
                let _ = tx.send(result);
            });

            assert!(
                rx.recv_timeout(StdDuration::from_millis(300)).is_err(),
                "it waits at the stall"
            );

            match stopped {
                true => stop.store(true, Ordering::Relaxed),
                false => released.store(true, Ordering::Relaxed),
            }
            let result = rx
                .recv_timeout(StdDuration::from_secs(10))
                .expect("it ends once the load ends or it's stopped");

            match stopped {
                true => assert!(result.is_err(), "called off"),
                false => {
                    result.unwrap();
                    let bins = known.lock().unwrap().take().expect("it published");
                    assert!(bins.iter().all(|known| *known), "every bin drawn");
                }
            }
            released.store(true, Ordering::Relaxed);
        }
    }

    /// A minute whose every frame says where it is: the left channel counts blocks of 4,096
    /// frames and the right counts frames through the block.
    fn numbered_wav(fx: &Fixtures, name: &str, secs: u32) -> PathBuf {
        let frames = secs * 48_000;
        let data_len = frames * 4;
        let mut out: Vec<u8> = Vec::with_capacity(44 + data_len as usize);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data_len).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&48_000u32.to_le_bytes());
        out.extend_from_slice(&(48_000u32 * 4).to_le_bytes());
        out.extend_from_slice(&4u16.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_len.to_le_bytes());

        for i in 0..frames {
            let block = (i / 4_096) as i16;
            let within = (i % 4_096) as i16 * 4 - 8_192;
            out.extend_from_slice(&block.to_le_bytes());
            out.extend_from_slice(&within.to_le_bytes());
        }

        let path = fx.0.join(name);
        std::fs::write(&path, out).expect("writing the fixture");
        path
    }

    /// The frame of `numbered_wav` a played frame is.
    fn numbered(l: f32, r: f32) -> i64 {
        let block = (f64::from(l) * 32_768.0).round() as i64;
        let within = ((f64::from(r) * 32_768.0).round() as i64 + 8_192) / 4;

        block * 4_096 + within
    }

    /// A paused queue behind the real callback, ten milliseconds a block. `heard` holds the
    /// frames of `numbered_wav` that came out of it, silence left out.
    struct PausedDeck {
        shared: Arc<Shared>,
        tx: mpsc::Sender<Cmd>,
        ring: rtrb::Consumer<f32>,
        tap: Producer<f32>,
        heard: Vec<i64>,
        decode: std::thread::JoinHandle<()>,
    }

    impl PausedDeck {
        fn at(secs: f64, locators: Vec<Locator>) -> PausedDeck {
            let shared = Arc::new(Shared::new(locators.len()));
            shared.playing.store(false, Ordering::Relaxed);
            let (producer, ring) = rtrb::RingBuffer::<f32>::new(FULL_RING * 5);
            let (tap, _) = rtrb::RingBuffer::<f32>::new(64);
            let (tx, rx) = mpsc::channel::<Cmd>();
            let queue = StartQueue {
                locators,
                ..StartQueue::default()
            };
            let engine = Engine::new(queue, Arc::clone(&shared), producer, 48_000, rx);

            let mut deck = PausedDeck {
                shared,
                tx,
                ring,
                tap,
                heard: Vec::new(),
                decode: std::thread::spawn(move || engine.run()),
            };
            deck.send([Cmd::Step(secs)]);
            deck.rest_at(secs);
            deck
        }

        fn send<const N: usize>(&self, cmds: [Cmd; N]) {
            for cmd in cmds {
                self.tx.send(cmd).expect("the engine is listening");
            }
        }

        fn step(&self, by: f64, preview: f64) {
            self.send([Cmd::Step(by), Cmd::Audition(preview)]);
        }

        fn block(&mut self) {
            let mut block = [0.0f32; 960];
            crate::output::fill::<f32>(&mut block, 2, &self.shared, &mut self.ring, &mut self.tap);
            self.heard.extend(
                block
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .filter(|frame| **frame != [0.0, 0.0])
                    .map(|frame| numbered(frame[0], frame[1])),
            );
        }

        fn secs(&self) -> f64 {
            self.shared.position(48_000).map_or(-1.0, |(_, secs)| secs)
        }

        fn rest_at(&mut self, secs: f64) {
            wait_for(&format!("a landing at {secs}"), || {
                self.block();
                (self.secs() - secs).abs() < 1e-4
            });
        }

        fn auditioning(&self) -> bool {
            self.shared.audition_at.load(Ordering::Relaxed)
                < self.shared.audition_len.load(Ordering::Relaxed)
        }

        /// Runs until `frames` have been heard since the last time `heard` was emptied.
        fn hear(&mut self, frames: usize) {
            wait_for("the preview", || {
                self.block();
                self.heard.len() >= frames
            });
        }

        fn quit(self) {
            self.tx.send(Cmd::Quit).expect("the engine is listening");
            self.decode.join().expect("the decode thread ends cleanly");
        }
    }

    #[test]
    fn a_paused_step_previews_from_its_landing_and_rests_there() {
        let fx = Fixtures::new("step-preview");
        let path = numbered_wav(&fx, "numbered.wav", 60);

        for (step, preview) in [(0.025, 0.1), (0.001, 0.01), (0.04, 1.5), (5.0, 5.0)] {
            let mut deck = PausedDeck::at(30.0, vec![local(&path)]);
            let mut at = 30.0;

            for by in [-step, -step, -step, step, step, step, step] {
                deck.heard.clear();
                deck.step(by, preview);
                at += by;
                let frames = (preview * 48_000.0) as usize;
                deck.hear(frames);
                for _ in 0..5 {
                    deck.block();
                }

                let from = (at * 48_000.0).round() as i64;
                assert_eq!(deck.heard.len(), frames, "{preview} s is heard once");
                assert_eq!(deck.heard[0], from, "from the landing");
                assert!(deck.heard.windows(2).all(|pair| pair[1] == pair[0] + 1));
                assert!((deck.secs() - at).abs() < 1e-4, "it rests at {at}");
            }

            deck.quit();
        }
    }

    #[test]
    fn a_step_during_a_preview_counts_from_the_landing_before_it() {
        let fx = Fixtures::new("step-interrupts");
        let path = numbered_wav(&fx, "numbered.wav", 60);
        let mut deck = PausedDeck::at(30.0, vec![local(&path)]);

        deck.step(-0.025, 0.1);
        deck.hear(2_000);
        assert!(deck.auditioning(), "partway through");

        deck.heard.clear();
        deck.step(-0.025, 0.1);
        deck.rest_at(29.95);
        deck.heard.clear();
        deck.hear(4_000);
        assert_eq!(*deck.heard.last().unwrap(), 1_437_600 + 4_799);

        // Faster than any of them can land.
        for _ in 0..20 {
            deck.step(0.025, 0.1);
        }
        deck.rest_at(30.45);
        deck.quit();
    }

    #[test]
    fn play_during_a_preview_starts_from_the_landing() {
        let fx = Fixtures::new("step-play");
        let path = numbered_wav(&fx, "numbered.wav", 60);
        let mut deck = PausedDeck::at(30.0, vec![local(&path)]);

        deck.step(-0.025, 0.1);
        deck.hear(2_000);
        deck.send([Cmd::TogglePause]);
        let shared = Arc::clone(&deck.shared);
        wait_for("the play", || shared.playing.load(Ordering::Relaxed));

        deck.heard.clear();
        deck.hear(9_600);
        assert_eq!(deck.heard[0], 1_438_800);
        assert!(deck.heard.windows(2).all(|pair| pair[1] == pair[0] + 1));
        deck.quit();
    }

    #[test]
    fn a_step_stays_inside_the_section() {
        let fx = Fixtures::new("step-section");
        let path = numbered_wav(&fx, "numbered.wav", 60);
        let mut deck = PausedDeck::at(12.0, vec![local(&path)]);
        deck.send([Cmd::SetAbLoop(Some((12.0, 13.0)))]);
        let shared = Arc::clone(&deck.shared);
        wait_for("the section", || {
            deck.block();
            shared.ab().is_some()
        });
        let (a, b) = shared.ab().unwrap();
        deck.rest_at(a);

        deck.step(-0.025, 0.1);
        deck.hear(4_800);
        assert_eq!(deck.secs(), a);

        deck.step(b - a - 0.01, 0.1);
        deck.rest_at(b - 0.01);
        deck.step(0.025, 0.1);
        deck.rest_at(a + 0.015);
        assert_eq!(shared.ab(), Some((a, b)));
        deck.quit();
    }

    #[test]
    fn a_preview_past_the_end_of_the_queue_leaves_it_there() {
        let fx = Fixtures::new("step-end");
        let path = numbered_wav(&fx, "numbered.wav", 10);
        let mut deck = PausedDeck::at(9.875, vec![local(&path)]);

        deck.step(0.025, 1.0);
        deck.hear(4_800);
        wait_for("the preview to give up", || {
            deck.block();
            !deck.auditioning()
        });
        assert!((deck.secs() - 9.9).abs() < 1e-4);
        assert!(!deck.shared.ended.load(Ordering::Relaxed));
        deck.quit();
    }

    #[test]
    fn a_step_on_a_paused_station_is_dropped_and_its_preview_plays() {
        let fx = Fixtures::new("step-station");
        let (mut run, _fake) = hung_up_station(&fx);
        let shared = Arc::clone(&run.shared);

        run.tx.send(Cmd::TogglePause).unwrap();
        wait_for("the station to come through", || {
            run.pump();
            run.samples > 0
        });
        run.tx.send(Cmd::TogglePause).unwrap();
        wait_for("the pause", || !shared.playing.load(Ordering::Relaxed));

        let cuts = run.cuts();
        run.send_in_one_drain(vec![Cmd::Step(-0.025), Cmd::Audition(0.01)]);
        wait_for("the preview", || {
            shared.audition_len.load(Ordering::Relaxed) == 480
        });
        assert_eq!(run.cuts(), cuts, "the ring was left alone");
        run.quit();
    }

    /// The numbered audio in Matroska, in 20 ms packets and five second clusters with cues to them,
    /// as the usual muxers lay it out.
    fn numbered_mka(fx: &Fixtures, name: &str, secs: u32) -> PathBuf {
        const PACKET_MS: u32 = 20;
        const CLUSTER_MS: u32 = 5_000;

        fn element(id: &[u8], body: &[u8]) -> Vec<u8> {
            let mut out = id.to_vec();
            out.extend((body.len() as u32 | 0x1000_0000).to_be_bytes());
            out.extend_from_slice(body);
            out
        }

        fn uint(id: &[u8], value: u32) -> Vec<u8> {
            element(id, &value.to_be_bytes())
        }

        let wav = std::fs::read(numbered_wav(fx, "source.wav", secs)).expect("the numbered audio");
        let audio = [
            element(&[0xb5], &48_000f32.to_be_bytes()),
            uint(&[0x9f], 2),
            uint(&[0x62, 0x64], 16),
        ];
        let track = [
            uint(&[0xd7], 1),
            uint(&[0x73, 0xc5], 1),
            uint(&[0x83], 2),
            element(&[0x86], b"A_PCM/INT/LIT"),
            element(&[0xe1], &audio.concat()),
        ];

        let info = [
            uint(&[0x2a, 0xd7, 0xb1], 1_000_000),
            element(&[0x4d, 0x80], b"rox"),
            element(&[0x57, 0x41], b"rox"),
        ];
        let index = |cues_at: u32| {
            let seek = [
                element(&[0x53, 0xab], &[0x1c, 0x53, 0xbb, 0x6b]),
                uint(&[0x53, 0xac], cues_at),
            ];
            element(
                &[0x11, 0x4d, 0x9b, 0x74],
                &element(&[0x4d, 0xbb], &seek.concat()),
            )
        };

        let mut segment = index(0);
        segment.extend(element(&[0x15, 0x49, 0xa9, 0x66], &info.concat()));
        segment.extend(element(
            &[0x16, 0x54, 0xae, 0x6b],
            &element(&[0xae], &track.concat()),
        ));

        let mut cues = Vec::new();
        let packets: Vec<&[u8]> = wav[44..].chunks(PACKET_MS as usize * 48 * 4).collect();
        for (n, blocks) in packets
            .chunks((CLUSTER_MS / PACKET_MS) as usize)
            .enumerate()
        {
            let at = n as u32 * CLUSTER_MS;
            let mut cluster = uint(&[0xe7], at);
            let place = [
                uint(&[0xf7], 1),
                uint(&[0xf1], segment.len() as u32),
                uint(&[0xf0], cluster.len() as u32),
            ];
            cues.extend(element(
                &[0xbb],
                &[uint(&[0xb3], at), element(&[0xb7], &place.concat())].concat(),
            ));

            for (n, packet) in blocks.iter().enumerate() {
                let stamp = (n as u32 * PACKET_MS) as i16;
                let mut block = vec![0x81];
                block.extend(stamp.to_be_bytes());
                block.push(0x80);
                block.extend_from_slice(packet);
                cluster.extend(element(&[0xa3], &block));
            }
            segment.extend(element(&[0x1f, 0x43, 0xb6, 0x75], &cluster));
        }
        let index = index(segment.len() as u32);
        segment[..index.len()].copy_from_slice(&index);
        segment.extend(element(&[0x1c, 0x53, 0xbb, 0x6b], &cues));

        let head = element(&[0x42, 0x82], b"matroska");
        let mut out = element(&[0x1a, 0x45, 0xdf, 0xa3], &head);
        out.extend(element(&[0x18, 0x53, 0x80, 0x67], &segment));

        let path = fx.0.join(name);
        std::fs::write(&path, out).expect("writing the fixture");
        path
    }

    #[test]
    fn a_matroska_seek_lands_on_its_frame() {
        let fx = Fixtures::new("mka-seek");
        let path = numbered_mka(&fx, "numbered.mka", 22);
        let (mut src, _) = Source::open(&local(&path), 48_000, None).expect("it opens");

        // Forwards and back, either side of a cluster's start, and inside the first and the last.
        for secs in [
            10.123, 10.1, 3.0, 4.995, 5.01, 0.0, 14.999, 15.0, 7.0, 21.5, 20.01, 21.0,
        ] {
            assert_eq!(src.seek_to_frame(secs), Some(secs), "the landing at {secs}");

            let mut out = Vec::new();
            assert!(src.next_chunk(48_000, &mut out));
            let from = (secs * 48_000.0).round() as i64;
            assert_eq!(numbered(out[0], out[1]), from, "the audio at {secs}");
        }
    }

    #[test]
    fn an_opus_seek_gives_what_a_straight_decode_gives() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");

        let path = fixtures.join("dense-transients.opus");
        let whole = decode_all(&path, None);
        let (mut src, _) = Source::open(&local(&path), 48_000, None).expect("it opens");
        for secs in [1.234, 0.0, 0.003, 0.7, 1.5] {
            assert_eq!(src.seek_to_frame(secs), Some(secs));

            let from = (secs * 48_000.0).round() as usize;
            let got = drain_source(&mut src);
            assert_eq!(got.len(), whole.len() - from * 2);
            assert!(
                got.iter()
                    .zip(&whole[from * 2..])
                    .all(|(got, want)| (got - want).abs() < 1e-4),
                "the audio at {secs}"
            );
        }

        // Matroska's timestamps are whole milliseconds, so the audio is within one of the target.
        let path = fixtures.join("dense-transients.mka");
        let whole = decode_all(&path, None);
        for secs in [0.1, 0.25, 0.4] {
            let (mut src, _) = Source::open(&local(&path), 48_000, None).expect("it opens");
            assert_eq!(src.seek_to_frame(secs), Some(secs));

            let got = drain_source(&mut src);
            let from = (secs * 48_000.0).round() as usize;
            assert!(
                (from - 48..=from + 48).any(|at| {
                    got.iter()
                        .take(960)
                        .zip(&whole[at * 2..])
                        .all(|(got, want)| (got - want).abs() < 1e-4)
                }),
                "the audio at {secs}"
            );
        }
    }

    #[test]
    fn a_seek_lands_on_its_frame_paused_and_playing() {
        let fx = Fixtures::new("seek-frame");
        let path = numbered_wav(&fx, "numbered.wav", 60);
        let mut deck = PausedDeck::at(5.0, vec![local(&path)]);

        deck.send([Cmd::Seek(30.0123)]);
        deck.rest_at(30.0123);

        deck.heard.clear();
        deck.shared.playing.store(true, Ordering::Relaxed);
        deck.hear(9_600);
        assert_eq!(deck.heard[0], 1_440_590, "it plays from the landing");

        for target in [41.0077, 12.5001, 0.1009] {
            let from = (target * 48_000.0_f64).round() as i64;
            let left_at = deck.secs();
            deck.heard.clear();
            deck.send([Cmd::Seek(target)]);

            wait_for("the landing", || {
                deck.block();
                let at = deck.secs();
                assert!(
                    (left_at..left_at + 5.0).contains(&at)
                        || (from as f64 / 48_000.0..target + 5.0).contains(&at),
                    "the position goes to {target} with nothing in between, got {at}"
                );
                deck.heard
                    .last()
                    .is_some_and(|last| (from + 4_800..from + 240_000).contains(last))
            });
            let landed = deck
                .heard
                .iter()
                .position(|frame| *frame == from)
                .expect("the target's own frame is heard");
            assert!(
                deck.heard[landed..]
                    .windows(2)
                    .all(|pair| pair[1] == pair[0] + 1)
            );
        }

        deck.quit();
    }

    #[test]
    fn the_chunk_behind_a_seek_is_decoded_before_the_sound_is_cut() {
        let fx = Fixtures::new("seek-early");
        let mut e = engine_over(vec![local(numbered_wav(&fx, "numbered.wav", 5))]);
        let source = ready_to_skip(&mut e, 0);
        let mut src = e.seek_to(source, 2.3456).unwrap();
        assert!(src.early.is_some());
        assert_eq!(src.pos_frames, 112_589, "it hasn't been played yet");

        let two_chunks = |src: &mut Source| {
            let mut out = Vec::new();
            assert!(src.next_chunk(48_000, &mut out) && src.next_chunk(48_000, &mut out));
            (out, src.pos_frames)
        };
        let got = two_chunks(&mut src);
        src.seek_to_frame(2.3456).unwrap();
        assert!(got == two_chunks(&mut src));

        src.decode_early(48_000);
        src.seek_to_frame(1.0).unwrap();
        assert!(src.early.is_none(), "another seek has no use for it");
    }

    #[test]
    fn a_drag_of_seeks_rests_on_the_last() {
        let fx = Fixtures::new("seek-drag");
        let path = numbered_wav(&fx, "numbered.wav", 60);
        let mut deck = PausedDeck::at(5.0, vec![local(&path)]);

        for n in 0..120 {
            deck.send([Cmd::Seek(10.0 + f64::from(n) * 0.3337)]);
            deck.block();
        }
        let last = 10.0 + 119.0 * 0.3337;
        deck.rest_at(last);

        deck.heard.clear();
        deck.shared.playing.store(true, Ordering::Relaxed);
        deck.hear(4_800);
        assert_eq!(deck.heard[0], (last * 48_000.0).round() as i64);

        deck.quit();
    }

    #[test]
    fn a_loop_is_the_same_frames_every_pass() {
        const PASSES: usize = 50;

        let fx = Fixtures::new("ab-passes");
        let path = numbered_wav(&fx, "numbered.wav", 60);
        let (a, b) = (30.0123, 30.6234);
        let mut deck = PausedDeck::at(5.0, vec![local(&path)]);
        deck.send([Cmd::SetAbLoop(Some((a, b)))]);
        deck.rest_at(a);

        let (first, end) = (1_440_590, 1_469_923);
        let marks = deck.shared.ab().expect("the section is set");
        assert!((marks.0 - a).abs() < 1e-4 && (marks.1 - b).abs() < 1e-4);

        let pass = (end - first) as usize;
        deck.heard.clear();
        deck.shared.playing.store(true, Ordering::Relaxed);
        let began = Instant::now();
        while deck.heard.len() < PASSES * pass {
            assert!(
                began.elapsed() < std::time::Duration::from_secs(60),
                "it keeps going"
            );
            deck.block();
            std::thread::yield_now();
        }

        for (n, frame) in deck.heard[..PASSES * pass].iter().enumerate() {
            assert_eq!(*frame, first + (n % pass) as i64, "frame {n}");
        }

        deck.quit();
    }

    #[test]
    fn an_output_swap_keeps_the_frame() {
        let fx = Fixtures::new("swap-frame");
        let mut e = engine_over(vec![local(numbered_wav(&fx, "numbered.wav", 5))]);
        let source = ready_to_skip(&mut e, 0);
        let source = e.seek_to(source, 2.3456);

        let (producer, _ring) = rtrb::RingBuffer::<f32>::new(FULL_RING * 5);
        let source = e.swap_output(producer, source).expect("it stays open");
        assert_eq!(source.pos_frames, 112_589);
    }

    #[test]
    fn a_wind_and_a_decode_window_keep_the_packets_start() {
        let fx = Fixtures::new("packet-landing");
        let path = flac_fixture(&fx, "tone.flac", 3.0);
        let whole = decode_all(&path, None);

        // 1.5 s is 2,368 frames into its packet.
        let packet = 17 * 4_096;
        let (mut src, _) = Source::open(&local(&path), 48_000, None).expect("it opens");
        src.seek(1.5).expect("it lands");
        assert_eq!(src.pos_frames, packet as u64);
        assert_eq!(drain_source(&mut src), whole[packet * 2..]);

        let window = decode_window(&local(&path), 1.5, 48_000, 4_800).expect("it decodes");
        assert_eq!(window[..4_800], whole[packet * 2..][..4_800]);
    }

    #[test]
    fn a_step_lands_on_its_frame_inside_a_packet() {
        let fx = Fixtures::new("step-frame");
        let path = flac_fixture(&fx, "tone.flac", 3.0);
        let whole = decode_all(&path, None);

        let (mut src, _) = Source::open(&local(&path), 48_000, None).expect("it opens");
        for secs in [1.5, 1.475, 0.001, 2.0] {
            assert_eq!(src.seek_to_frame(secs), Some(secs));
            let from = (secs * 48_000.0).round() as usize;
            assert_eq!(src.pos_frames, from as u64);
            assert_eq!(drain_source(&mut src), whole[from * 2..]);
        }

        let part = span(500, Some(2_500));
        let (mut src, _) = Source::open(&local(&path), 48_000, Some(part)).expect("it opens");
        assert_eq!(src.seek_to_frame(1.0), Some(1.0));
        assert_eq!(drain_source(&mut src), whole[72_000 * 2..120_000 * 2]);
    }

    #[test]
    fn a_held_disc_winds_back_past_a_seek_to_the_start_of_the_track() {
        let fx = Fixtures::new("wind");
        let path = numbered_wav(&fx, "numbered.wav", 60);

        wound_to_its_start(StartQueue {
            locators: vec![local(path)],
            ..StartQueue::default()
        });
    }

    #[test]
    fn a_stream_all_in_memory_winds_back_the_same() {
        let fx = Fixtures::new("wind-stream");
        numbered_wav(&fx, "numbered.wav", 60);

        wound_to_its_start(StartQueue {
            locators: vec![plugin("numbered.wav")],
            opener: Some(fixture_opener(&fx, Default::default())),
            ..StartQueue::default()
        });
    }

    #[test]
    fn a_stream_winds_only_once_its_all_in_and_still_open() {
        let fx = Fixtures::new("wind-stream-when");
        let bytes = std::fs::read(fx.wav("tone.wav", 4.0)).unwrap();
        let (_download, buffered) = crate::download::Download::start(
            Box::new(Trickle(bytes.clone())),
            bytes.len() as u64,
            "wav",
        )
        .unwrap();

        let mut e = engine_over(vec![plugin("tone.wav"), local("t1")]);
        assert!(matches!(e.winds(1, true), Wind::Now), "a file always");
        assert!(matches!(e.winds(0, true), Wind::Never), "nothing open");

        e.shared.publish_buffered(0, Arc::downgrade(&buffered));
        assert!(matches!(e.winds(0, true), Wind::Later), "still coming down");

        wait_for("the download", || buffered.complete());
        assert!(matches!(e.winds(0, true), Wind::Now));
        assert!(matches!(e.winds(0, false), Wind::Never), "not decoding it");

        e.idx = 1;
        assert!(
            matches!(e.winds(0, true), Wind::Never),
            "decoding the next one"
        );
    }

    /// Plays the one track in `queue`, seeks to 0:40, and turns the disc back by hand to the
    /// start through the real callback.
    fn wound_to_its_start(queue: StartQueue) {
        let shared = Arc::new(Shared::new(1));
        shared.playing.store(true, Ordering::Relaxed);
        let (producer, mut ring) = rtrb::RingBuffer::<f32>::new(FULL_RING);
        let (mut tap, _taps) = rtrb::RingBuffer::<f32>::new(64);
        let (tx, rx) = mpsc::channel::<Cmd>();
        let engine = Engine::new(queue, Arc::clone(&shared), producer, 48_000, rx);
        let decode = std::thread::spawn(move || engine.run());
        let scratch = shared.scratch.get().expect("made with the engine");

        // The device, ten milliseconds a block, with the decode thread given a moment between.
        let mut block = vec![0.0f32; 960];
        let mut play = |block: &mut Vec<f32>| {
            crate::output::fill::<f32>(block, 2, &shared, &mut ring, &mut tap);
            std::thread::sleep(StdDuration::from_micros(300));
        };
        let secs = || shared.position(48_000).map_or(0.0, |(_, secs)| secs);

        wait_for("the first second", || {
            play(&mut block);
            secs() > 1.0
        });
        tx.send(Cmd::Seek(40.0)).unwrap();
        wait_for("a second past the seek", || {
            play(&mut block);
            (41.0..42.0).contains(&secs())
        });
        let cuts = shared.flush_seq.load(Ordering::Relaxed);

        // Turned back at four times its speed, all the way to the start.
        scratch.take();
        tx.send(Cmd::Scratch).unwrap();

        let (mut offset, mut last) = (0.0, secs());
        wait_for("the start of the track", || {
            offset -= 480.0 * 4.0;
            scratch.turn(offset, -4.0);
            play(&mut block);

            // A block takes the head back no further than its fastest, and never forward.
            let now = secs();
            assert!(
                now < last + 0.02 && now > last - 0.2,
                "the clock stepped from {last} to {now}"
            );
            last = now;
            now < 0.01
        });
        assert!(scratch.near_low(48_000).is_none(), "nothing before it");
        assert_eq!(
            shared.flush_seq.load(Ordering::Relaxed),
            cuts + 4,
            "forty seconds takes four winds of ten"
        );

        // Let go, it plays on from there, and what comes out is what the clock says.
        scratch.let_go();
        wait_for("the head back on the ring", || {
            play(&mut block);
            !scratch.engaged()
        });
        for _ in 0..50 {
            let at = (secs() * 48_000.0).round() as i64;
            play(&mut block);
            let heard = numbered(block[0], block[1]);
            assert!((heard - at).abs() <= 1, "heard frame {heard} at {at}");
        }

        tx.send(Cmd::Quit).unwrap();
        decode.join().expect("the decode thread ends cleanly");
    }

    #[test]
    fn a_grown_waveform_and_the_finished_one_read_the_disk_once() {
        let fx = Fixtures::new("waveform-grown-once");
        let path = flac_fixture(&fx, "tone.flac", 1.5);
        let from_file = decode_peaks(&path, 64).unwrap();
        let bytes = Arc::new(AtomicU64::new(0));

        let mut e = engine_over(vec![local(&path)]);
        e.read_ahead = ReadAhead::Always;
        e.local_reader = byte_counting_reader(Arc::clone(&bytes));
        let (_src, _, _) = e.open_file_at(0).expect("it opens");
        let loaded = e.shared.buffered(0).expect("read into memory");

        let stop = Arc::new(AtomicBool::new(false));
        decode_peaks_trailing(Arc::clone(&loaded), 1.5, 64, stop, |_, _| {}).unwrap();

        let path_reads = std::sync::atomic::AtomicUsize::new(0);
        let peaks = waveform_of(&path, Some(loaded), &AtomicBool::new(false), &path_reads);
        assert_eq!(peaks.unwrap(), from_file);
        assert_eq!(path_reads.load(Ordering::Relaxed), 0);
        assert_eq!(
            bytes.load(Ordering::Relaxed),
            std::fs::metadata(&path).unwrap().len(),
            "every byte read from the disk once"
        );
    }
}
