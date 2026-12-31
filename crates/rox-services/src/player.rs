use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, mpsc};
use std::time::{Duration, Instant};

use futures::future::{Either, select};
use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, Global, SharedString, Subscription, Task,
};

use rox_core::QUEUE_CAP;
use rox_core::settings::{
    ConvolverSettings, GainModeSetting, ReadAheadSetting, ReplayGainSave, ReplayGainSettings,
    Settings, ShuffleMode, clamp_live_buffer_secs, declared,
};
use rox_library::cue::{Origin, Span, TrackKey};
use rox_library::embeddings;
use rox_library::listen_time::Context as ListenContext;
use rox_library::locator::Locator;
use rox_library::medley::{self, Medley};
use rox_library::song;
use rox_library::store;
use rox_playback::IcyTitle;
use rox_playback::LiveGap;
use rox_playback::LiveMark;
use rox_playback::Shift;
use rox_playback::StationInfo;
use rox_playback::StreamState;
use rox_playback::continuation::{self, Pick};
use rox_playback::convolver::{self, Convolver, ConvolverParams, WavIr};
pub use rox_playback::convolver::{
    BuiltinHesuviProfile, ConvolverMode, IrLayout, POINT_BL, POINT_BR, POINT_FC, POINT_FL,
    POINT_FR, POINT_SL, POINT_SR, SURROUND_POINTS,
};
use rox_playback::engine::{self, Cmd, StartQueue, seek_in_loop, shuffle_head, shuffle_slice};
use rox_playback::eq::{Eq, EqParams};
use rox_playback::failure::{Failure, Why};
use rox_playback::gain;
use rox_playback::output::{self, Mode, Negotiated, Request};
use rox_playback::pace;
use rox_playback::rtrb::Consumer;
use rox_playback::scratch::Scratch;
use rox_playback::shared::{QueueEntry, QueueSnapshot, Shared};
use rox_viz::AudioFeed;

use crate::catalog::Library;
use crate::grouping_adds::Beside;
use crate::pending_play::{LateOpen, PendingPlay, Then, late_open};
use crate::play_error::PlayError;
use crate::player_file::{self, Kept, OnFile};
pub use crate::queue_context::Shown;
use crate::queue_context::{EntryFrom, QueueContext};
use crate::queue_undo::{self, EntryRef, Item, Op, Order, QueueStep};
use crate::resume::{self, Resume};
use crate::session_restore::{self, Answer, Landing, PendingRestore, Press, Restored};
use crate::sources_registry;
use crate::undo::History;
use crate::unknown_resolver::{self, Edit, Found, Job, Placeholders, Slot, Step, Waiting};

pub use rox_core::fmt::{fmt_time, fmt_time_padded, fmt_time_precise};

pub use rox_playback::engine::LoopMode;

const PUMP_INTERVAL: Duration = Duration::from_millis(16);

/// How often the pump looks once it rests. Commands and the scratch bring it back at once, so
/// this is only for what comes from outside: a lost device, a sleep timer running out.
const PUMP_REST: Duration = Duration::from_millis(500);

/// Looks in a row that find nothing before the pump or the tap rests, each about a second. A
/// command's answer from the engine lands well inside it.
const PUMP_SETTLE: u32 = 60;
const TAP_SETTLE: u32 = 200;

/// The tap ring holds 16,384 samples (about 170 ms at 48 kHz stereo), so this has headroom
/// before the callback drops pushes.
const TAP_INTERVAL: Duration = Duration::from_millis(5);

/// Still inside the ring's headroom, for sound that starts without a command.
const TAP_REST: Duration = Duration::from_millis(100);

/// How long a play waits on the UI thread for its output before going on without it. Opens took
/// 20 to 38 ms on a healthy desktop, so a healthy play lands inside this and nothing changes.
const OPEN_BUDGET: Duration = Duration::from_millis(150);

/// When a play still without an output gives up and says so.
const OPEN_LIMIT: Duration = Duration::from_secs(10);

/// Opens left stuck past their limit, each one a thread blocked wherever the device left it.
/// Past this many a new play waits for one to come back. If none does, the new play's own limit
/// parks it with the stuck error like any other.
const STUCK_OPENS: usize = 2;

/// How long quit waits for the stream to close.
const QUIT_RELEASE: Duration = Duration::from_millis(200);

const PAUSED_SHIFT_STEPS: f64 = 30.0;

const QUEUE_WAIT_TRIES: usize = 40;
const QUEUE_WAIT_STEP: Duration = Duration::from_millis(25);

const SKIP_SETTLE: Duration = Duration::from_secs(30);

const SKIP_BAND_BASE: usize = 4;
const SKIP_BAND_GROWTH: usize = 4;

const SIMILAR_BAND: usize = 8;

const SIMILAR_POOL: usize = SIMILAR_BAND * 16;

const SONG_SPACING: usize = 25;

fn random_index(len: usize) -> usize {
    use std::hash::{BuildHasher, Hasher};
    let hash = std::collections::hash_map::RandomState::new()
        .build_hasher()
        .finish();
    (hash % len as u64) as usize
}

fn random_pool<'a>(scope: &'a continuation::Scope, library: &'a [i64]) -> &'a [i64] {
    match scope {
        continuation::Scope::View(ids) if !ids.is_empty() => ids,
        _ => library,
    }
}

const HEARD_CAP: usize = QUEUE_CAP;

/// Adds `pool` behind what's remembered, each id at its latest place. Read from the newest end,
/// since a pool can hold the whole library and only the last few stay.
fn remember_held(heard: &mut VecDeque<i64>, pool: impl DoubleEndedIterator<Item = i64>) {
    let mut seen = HashSet::new();
    let newest: VecDeque<i64> = pool
        .rev()
        .chain(heard.iter().rev().copied())
        .filter(|&id| seen.insert(id))
        .take(HEARD_CAP)
        .collect();

    *heard = newest.into_iter().rev().collect();
}

fn draw_at(pool: &[i64], seen: &HashSet<i64>) -> Option<usize> {
    if pool.is_empty() {
        return None;
    }
    let fresh: Vec<usize> = (0..pool.len())
        .filter(|&at| !seen.contains(&pool[at]))
        .collect();
    Some(match fresh.is_empty() {
        true => random_index(pool.len()),
        false => fresh[random_index(fresh.len())],
    })
}

fn draw_run(
    library: &Library,
    pool: &[i64],
    seen: &HashSet<i64>,
) -> Option<(Vec<TrackKey>, usize)> {
    let at = draw_at(pool, seen)?;
    let drawn = library.keys_for(&[pool[at]]).ok()?.pop()?;
    let (lo, hi) = run_window(at, pool.len());
    let keys = library.keys_for(&pool[lo..hi]).ok()?;

    let start = keys.iter().position(|key| *key == drawn)?;
    Some((keys, start))
}

fn fresh_band(near: &[(i64, f32)], seen: &HashSet<i64>) -> Vec<i64> {
    let fresh: Vec<i64> = near
        .iter()
        .map(|&(id, _)| id)
        .filter(|id| !seen.contains(id))
        .collect();
    if fresh.is_empty() {
        return near.iter().map(|&(id, _)| id).collect();
    }
    fresh
}

fn one_per_song(
    conn: &rox_library::rusqlite::Connection,
    seed: i64,
    seen: &HashSet<i64>,
    near: &[(i64, f32)],
) -> Vec<(i64, f32)> {
    let candidates: Vec<i64> = near.iter().map(|&(id, _)| id).collect();
    let mut lookup = candidates.clone();
    lookup.push(seed);
    lookup.extend(seen.iter().copied());
    let Ok(keys) = song::keys_for(conn, &lookup) else {
        return near.to_vec();
    };
    let blocked = song::keys_of(&keys, seen.iter().copied().chain([seed]));
    let kept: HashSet<i64> = song::distinct(&candidates, &keys, &blocked, SIMILAR_BAND)
        .into_iter()
        .collect();
    if kept.is_empty() {
        return near.to_vec();
    }
    near.iter()
        .copied()
        .filter(|(id, _)| kept.contains(id))
        .collect()
}

/// The songs of `held` that have one, in its order, and the song of each ranked entry.
fn entry_songs(
    conn: &rox_library::rusqlite::Connection,
    held: &[i64],
    ranked: &[(u64, i64, f32)],
) -> (Vec<String>, HashMap<u64, String>) {
    let mut lookup: Vec<i64> = ranked.iter().map(|&(_, id, _)| id).collect();
    lookup.extend(held);
    let Ok(keys) = song::keys_for(conn, &lookup) else {
        return (Vec::new(), HashMap::new());
    };
    let songs = ranked
        .iter()
        .filter_map(|&(entry, id, _)| Some((entry, keys.get(&id)?.clone())))
        .collect();
    let held = held.iter().filter_map(|id| keys.get(id).cloned()).collect();
    (held, songs)
}

/// The track the similar order measures from: the anchor, or the playing one while the anchor
/// has no vector to measure by.
fn similar_seed(
    conn: &rox_library::rusqlite::Connection,
    anchor: Option<i64>,
    playing: Option<i64>,
    model: &str,
) -> Option<i64> {
    [anchor, playing]
        .into_iter()
        .flatten()
        .find(|&id| embeddings::has(conn, id, model).unwrap_or(false))
}

/// The entries of `tail` with a vector, nearest to `seed` first. Other takes of the seed's song
/// and of the playing one wait their turn.
fn rank_tail(
    conn: &rox_library::rusqlite::Connection,
    seed: i64,
    playing: Option<i64>,
    model: &str,
    tail: Vec<(u64, i64)>,
) -> Option<Vec<u64>> {
    let scores: HashMap<i64, f32> = embeddings::ranked(conn, seed, model)
        .ok()?
        .into_iter()
        .collect();

    let mut ranked: Vec<(u64, i64, f32)> = tail
        .into_iter()
        .filter_map(|(entry, id)| Some((entry, id, *scores.get(&id)?)))
        .collect();
    ranked.sort_by(|a, b| b.2.total_cmp(&a.2));

    let held: Vec<i64> = [seed]
        .into_iter()
        .chain(playing.filter(|&id| id != seed))
        .collect();
    let (held, songs) = entry_songs(conn, &held, &ranked);
    let mut ids: Vec<u64> = ranked.into_iter().map(|(entry, _, _)| entry).collect();
    song::space(&mut ids, SONG_SPACING, &held, |entry| {
        songs.get(entry).map(String::as_str)
    });

    Some(ids)
}

fn run_window(at: usize, len: usize) -> (usize, usize) {
    let lo = at
        .saturating_sub(QUEUE_CAP / 2)
        .min(len.saturating_sub(QUEUE_CAP));
    (lo, (lo + QUEUE_CAP).min(len))
}

fn queue_running_dry(upcoming: usize, loop_mode: LoopMode) -> bool {
    loop_mode == LoopMode::Off && upcoming <= continuation::FLOOR
}

fn rewinds_from(at: usize, loop_mode: LoopMode, mode: continuation::Mode) -> bool {
    at == 0 && loop_mode == LoopMode::Off && mode != continuation::Mode::Off
}

fn continuation_wanted(playing: bool, stop_after: bool) -> bool {
    playing && !stop_after
}

fn audible(playing: bool, ended: bool) -> bool {
    playing && !ended
}

pub fn similar_ready() -> bool {
    rox_core::settings::similarity_ready() || crate::plugins::any_radio()
}

fn similar_draw_now(
    mode: continuation::Mode,
    similar: bool,
    playing: bool,
    stop_after: bool,
) -> bool {
    similar && mode != continuation::Mode::Off && continuation_wanted(playing, stop_after)
}

/// An anchored queue keeps its order from track to track. Ranking it again from whatever plays
/// walks away from the pick one neighbour at a time.
fn reseed_at_boundary(
    similar: bool,
    anchored: bool,
    skipped: bool,
    audible: usize,
    last: Option<usize>,
) -> bool {
    similar && !anchored && !skipped && last.is_some_and(|at| at != audible)
}

/// What a similar ranking reads off the queue.
struct SimilarInputs {
    anchor: Option<i64>,
    playing: Option<i64>,
    tail: Vec<(u64, i64)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SkipReseed {
    Idle,
    InFlight { passed: bool },
    Ready,
}

impl SkipReseed {
    fn spend(self) -> (Self, bool) {
        match self {
            Self::Idle => (Self::Idle, false),
            Self::InFlight { .. } => (Self::InFlight { passed: true }, true),
            Self::Ready => (Self::Idle, true),
        }
    }

    fn landed(self) -> Self {
        match self {
            Self::InFlight { passed: false } => Self::Ready,
            _ => Self::Idle,
        }
    }

    fn abandon(self) -> (Self, bool) {
        (Self::Idle, self == Self::InFlight { passed: true })
    }
}

fn skip_band(skips: u32) -> usize {
    if skips == 0 {
        return 1;
    }
    SKIP_BAND_BASE.saturating_mul(SKIP_BAND_GROWTH.saturating_pow(skips - 1))
}

/// The open in flight, for the pending play with the same id.
struct OutputOpen {
    id: u64,
    opening: output::Opening,
    shared: Arc<Shared>,
    since: Instant,
    woke: Task<()>,
}

/// Slows a polling loop down once it keeps finding nothing.
#[derive(Default)]
struct Pace {
    still: u32,
}

impl Pace {
    /// True once `settle` looks in a row found nothing.
    fn rests(&mut self, busy: bool, settle: u32) -> bool {
        self.still = if busy {
            0
        } else {
            self.still.saturating_add(1)
        };

        self.still >= settle
    }
}

/// Moves what the output taps into the feed on a thread of its own. On the UI thread a
/// window busy drawing holds back every visual that follows the music, and a stall past the
/// ring's length drops samples.
struct Tap {
    stop: Arc<AtomicBool>,
    stirred: Arc<AtomicBool>,
    thread: Option<std::thread::Thread>,
}

impl Tap {
    fn start(mut tap: Consumer<f32>, feed: Arc<AudioFeed>) -> Tap {
        let stop = Arc::new(AtomicBool::new(false));
        let stirred = Arc::new(AtomicBool::new(false));
        let (stopped, woken) = (stop.clone(), stirred.clone());

        let spawned = std::thread::Builder::new()
            .name("audio-tap".into())
            .spawn(move || {
                let mut pace = Pace::default();

                while !stopped.load(Ordering::Relaxed) {
                    let heard = Self::drain(&mut tap, &feed);
                    let busy = woken.swap(false, Ordering::Relaxed) || heard;

                    if pace.rests(busy, TAP_SETTLE) {
                        std::thread::park_timeout(TAP_REST);
                    } else {
                        std::thread::sleep(TAP_INTERVAL);
                    }
                }
            });

        let thread = match spawned {
            Ok(handle) => Some(handle.thread().clone()),
            Err(e) => {
                log::warn!("audio tap: no thread, so visuals hear nothing: {e}");
                None
            }
        };

        Tap {
            stop,
            stirred,
            thread,
        }
    }

    fn stir(&self) {
        self.stirred.store(true, Ordering::Relaxed);
        self.unpark();
    }

    fn unpark(&self) {
        if let Some(thread) = &self.thread {
            thread.unpark();
        }
    }

    /// Whether there was anything to move.
    fn drain(tap: &mut Consumer<f32>, feed: &AudioFeed) -> bool {
        let n = tap.slots();
        if n == 0 {
            return false;
        }
        let Ok(chunk) = tap.read_chunk(n) else {
            return false;
        };

        let (a, b) = chunk.as_slices();
        feed.push(a);
        feed.push(b);
        chunk.commit_all();

        true
    }
}

impl Drop for Tap {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.unpark();
    }
}

struct Session {
    shared: Arc<Shared>,
    tx: mpsc::Sender<Cmd>,
    tap: Tap,
    /// Tells a resting pump to look again.
    stirs: (async_channel::Sender<()>, async_channel::Receiver<()>),
    /// A faulted device is released before its replacement opens: a backend asked
    /// for the same card while the dead handle holds it answers busy.
    hold: Option<output::Hold>,
    device_rate: u32,
    negotiated: output::Negotiated,
    queue: Vec<TrackKey>,
    gains: Vec<gain::ReplayGain>,
    live: Vec<bool>,
    moved_audible: Option<u64>,
}

impl Session {
    /// Every command calls off a seek stuck on the disk, which stays owed. Up before the send,
    /// so the seek gives way while the command is still queued.
    fn post(&self, cmd: Cmd) {
        match answers_now(&cmd) {
            true => self.shared.interrupt(),
            false => self.shared.command_sent(),
        }

        engine::deliver(&self.shared, &self.tx, cmd);
        self.stir();
    }

    /// Whatever sets the session going without [`Self::post`] calls this, or the screen follows
    /// up to [`PUMP_REST`] late.
    fn stir(&self) {
        // A full channel already holds a stir the pump hasn't read.
        let _ = self.stirs.0.try_send(());
        self.tap.stir();
    }

    #[allow(clippy::too_many_arguments)]
    fn start(
        shared: Arc<Shared>,
        out: output::Opened,
        queue: StartQueue,
        keys: Vec<TrackKey>,
        volume: f32,
        loop_mode: LoopMode,
        shuffle: Option<Cmd>,
        stop_after: bool,
        paused_at: Option<f64>,
        crossfade: (f32, bool),
        pace: (f32, bool, f32),
        rule: gain::GainRule,
        feed: Arc<AudioFeed>,
    ) -> Result<Session, String> {
        shared
            .volume_bits
            .store(volume.to_bits(), Ordering::Relaxed);
        let device_rate = out.sample_rate;
        let (tx, rx) = mpsc::channel::<Cmd>();
        let _ = tx.send(Cmd::SetLoop(loop_mode));
        // A restore passes None: its saved order is already shuffled, and
        // re-sending would reshuffle the unplayed tail.
        if let Some(shuffle) = shuffle {
            let _ = tx.send(shuffle);
        }
        if stop_after {
            let _ = tx.send(Cmd::SetStopAfter(true));
        }

        if let Some(secs) = paused_at {
            shared.playing.store(false, Ordering::Relaxed);

            if queue
                .locators
                .get(queue.start)
                .is_some_and(seeks_on_restore)
            {
                let _ = tx.send(Cmd::Seek(secs));
            }
        }

        let _ = tx.send(Cmd::SetCrossfade {
            secs: crossfade.0,
            albums: crossfade.1,
        });
        let (speed, keep_pitch, pitch) = pace;
        let _ = tx.send(Cmd::SetKeepPitch(keep_pitch));
        let _ = tx.send(Cmd::SetSpeed(f64::from(speed)));
        let _ = tx.send(Cmd::SetPitch(f64::from(pitch)));
        let _ = tx.send(Cmd::SetGainRule(rule));

        let _ = tx.send(Cmd::ChainPush(Box::new(Eq::new(eq_params().clone()))));
        let _ = tx.send(Cmd::ChainPush(Box::new(Convolver::new(
            convolver_params().clone(),
        ))));
        let gains = queue.gains.clone();
        let live = live_flags(&queue.locators);
        let engine = engine::Engine::new(queue, shared.clone(), out.producer, device_rate, rx);
        std::thread::Builder::new()
            .name("decode".into())
            .spawn(move || engine.run())
            .map_err(|e| format!("spawn decode thread: {e}"))?;
        Ok(Session {
            shared,
            tx,
            tap: Tap::start(out.tap, feed),
            stirs: async_channel::bounded(1),
            hold: Some(out.hold),
            device_rate,
            negotiated: out.negotiated,
            queue: keys,
            gains,
            live,
            moved_audible: None,
        })
    }
}

fn live_flags(locators: &[Locator]) -> Vec<bool> {
    locators.iter().map(Locator::live).collect()
}

fn seeks_on_restore(start: &Locator) -> bool {
    !start.live()
}

fn replaces_queue(keys: &[TrackKey]) -> bool {
    !keys.is_empty() && keys.iter().all(|key| key.origin() == Origin::Radio)
}

struct QueueMeta {
    groups: Vec<Option<u64>>,
    medleys: Vec<Option<Medley>>,
    gains: Vec<gain::ReplayGain>,
    ids: Vec<Option<i64>>,
    spans: Vec<Option<Span>>,
}

/// A queue's metadata and locators read ahead off the UI thread. The open uses them when it
/// lands on the same queue, and reads its own when tracks were added meanwhile.
pub struct Prefetched {
    meta: QueueMeta,
    locators: Vec<Locator>,
}

impl Prefetched {
    pub(crate) fn read(conn: &rox_library::rusqlite::Connection, keys: &[TrackKey]) -> Self {
        Prefetched {
            meta: resolve_queue_meta(Some(conn), keys),
            locators: resolve_locators(Some(conn), keys),
        }
    }

    fn fits(&self, queue: &[TrackKey]) -> bool {
        self.meta.ids.len() == queue.len() && self.locators.len() == queue.len()
    }
}

/// Where each album in a queue begins. A track outside any album is one of its own.
fn album_starts(groups: &[Option<u64>]) -> Vec<usize> {
    let mut seen = HashSet::new();

    groups
        .iter()
        .enumerate()
        .filter(|(_, group)| group.is_none_or(|group| seen.insert(group)))
        .map(|(ix, _)| ix)
        .collect()
}

/// Where each unit of a shuffle that keeps medleys together begins.
fn medley_starts(medleys: &[Option<Medley>]) -> Vec<usize> {
    let units = medley::split(medleys);
    units.iter().map(|unit| unit[0]).collect()
}

fn resolve_queue_meta(
    conn: Option<&rox_library::rusqlite::Connection>,
    keys: &[TrackKey],
) -> QueueMeta {
    let mut meta = QueueMeta {
        groups: Vec::with_capacity(keys.len()),
        medleys: Vec::with_capacity(keys.len()),
        gains: Vec::with_capacity(keys.len()),
        ids: Vec::with_capacity(keys.len()),
        spans: Vec::with_capacity(keys.len()),
    };
    for key in keys {
        let row = conn
            .zip(key.path.to_str())
            .and_then(|(conn, path)| {
                store::queue_meta_for_key(conn, &key.source, path, key.sub).ok()
            })
            .unwrap_or_default();
        let rg = row.replay_gain;
        meta.groups.push(row.group);
        meta.medleys.push(row.medley);
        meta.gains.push(gain::ReplayGain {
            track_db: rg.track_db,
            track_peak: rg.track_peak,
            album_db: rg.album_db,
            album_peak: rg.album_peak,
        });
        meta.ids.push(row.id);
        meta.spans.push(row.span);
    }
    meta
}

/// A pruned row answers with an empty URL so the open fails instead of
/// reading whatever file sits at the id's path.
fn resolve_locators(
    conn: Option<&rox_library::rusqlite::Connection>,
    keys: &[TrackKey],
) -> Vec<Locator> {
    keys.iter()
        .map(|key| {
            if key.is_local() {
                return Locator::Local(key.path.clone());
            }

            if key.origin() == Origin::Unknown {
                return Locator::Placeholder;
            }

            let row = conn.zip(key.path.to_str()).and_then(|(conn, path)| {
                let id = store::queue_meta_for_key(conn, &key.source, path, key.sub)
                    .ok()?
                    .id?;
                store::locators_for(conn, &[id]).ok()?.pop()
            });

            let mut remote = match row {
                Some(Locator::Remote(remote)) => remote,

                Some(plugin @ Locator::Plugin(_)) => return plugin,

                _ => rox_library::locator::Remote {
                    url: String::new(),
                    headers: Vec::new(),
                    hint: String::new(),
                    live: false,
                },
            };

            sources_registry::authorize(&key.source, &mut remote);
            Locator::Remote(remote)
        })
        .collect()
}

fn follow_moved_keys(keys: &mut [TrackKey], moved: &HashMap<&PathBuf, &PathBuf>) -> Vec<usize> {
    let mut changed = Vec::new();

    for (idx, key) in keys.iter_mut().enumerate() {
        if !key.is_local() {
            continue;
        }

        if let Some(to) = moved.get(&key.path) {
            key.path = (*to).clone();
            changed.push(idx);
        }
    }

    changed
}

fn slots(snap: &QueueSnapshot) -> Vec<Slot> {
    snap.entries
        .iter()
        .map(|e| Slot {
            id: e.id,
            placeholder: matches!(e.locator, Locator::Placeholder),
        })
        .collect()
}

#[derive(Clone)]
pub struct NowPlaying {
    pub key: TrackKey,
    pub position_secs: f64,
    pub duration_secs: Option<f64>,
    pub audible_idx: usize,
    pub live: bool,
    pub song_start_secs: Option<f64>,
    pub song_from_start: bool,
    pub origin: Origin,
    pub stream: Option<StreamState>,
    pub shift: Option<Shift>,
}

impl NowPlaying {
    pub fn path(&self) -> Option<&std::path::Path> {
        self.key.is_local().then_some(self.key.path.as_path())
    }
}

fn song_start_of(position_secs: f64, shift: Option<Shift>, observed: Option<f64>) -> Option<f64> {
    shift
        .and_then(|shift| shift.song_secs)
        .map(|into| position_secs - into)
        .or(observed)
}

pub fn song_clock(position_secs: f64, song_start_secs: Option<f64>) -> f64 {
    match song_start_secs {
        Some(start) => (position_secs - start).max(0.0),
        None => position_secs,
    }
}

fn live_step_target(delta: f64, shift: &Shift) -> Option<f64> {
    let behind = shift.behind_secs;
    let target = (behind - delta).clamp(0.0, shift.window_secs.max(0.0));

    ((target - behind).abs() >= rox_playback::LIVE_EDGE_SNAP_SECS).then_some(target)
}

struct SongStart {
    idx: usize,
    rev: u64,
    title: IcyTitle,
    at_secs: f64,
    from_start: bool,
}

fn song_heard_from_start(last: Option<&SongStart>, live: bool, idx: usize, secs: f64) -> bool {
    last.is_some_and(|last| live && last.idx == idx && last.from_start && secs >= last.at_secs)
}

fn starts_new_song(last: Option<&SongStart>, idx: usize, title: &IcyTitle) -> bool {
    match last {
        Some(last) => last.idx != idx || &last.title != title,
        None => true,
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.shared.interrupt();
        let _ = self.tx.send(Cmd::Quit);
    }
}

fn answers_now(cmd: &Cmd) -> bool {
    matches!(
        cmd,
        Cmd::TogglePause
            | Cmd::SeekLive(_)
            | Cmd::Next
            | Cmd::Prev
            | Cmd::Jump { .. }
            | Cmd::Retry
            | Cmd::RemoveMany { .. }
            | Cmd::Quit
            | Cmd::Insert { and_play: true, .. }
    )
}

// The ring holds the whole of the longest preview.
const _: () =
    assert!(rox_core::settings::STEP_PREVIEW_MS_MAX as usize <= rox_playback::latency::AUDITION_MS);

const FADE_STEPS: u8 = 64;

#[derive(Clone, Copy, PartialEq)]
pub struct FadeView {
    pub step: u8,
    pub back: bool,
}

impl FadeView {
    pub fn progress(&self) -> f32 {
        self.step as f32 / FADE_STEPS as f32
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum AbState {
    #[default]
    Off,
    ASet(f64),
    Looping(f64, f64),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum AbStep {
    Pending(f64),
    Send(Option<(f64, f64)>),
    Nothing,
}

fn ab_step(state: AbState, pos: f64) -> AbStep {
    match state {
        AbState::Looping(..) => AbStep::Send(None),
        AbState::ASet(a) if pos - a >= engine::AB_MIN_SECS => AbStep::Send(Some((a, pos))),
        AbState::ASet(_) => AbStep::Nothing,
        AbState::Off => AbStep::Pending(pos),
    }
}

fn ab_section(a: f64, b: f64) -> Option<(f64, f64)> {
    if !a.is_finite() || !b.is_finite() || a < 0.0 || b < 0.0 {
        return None;
    }
    let (a, b) = if a <= b { (a, b) } else { (b, a) };
    (b - a >= engine::AB_MIN_SECS).then_some((a, b))
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum SleepStep {
    Nothing,
    Arm,
    Clear,
}

fn sleep_step(now: Instant, sleep: Option<Instant>, stop_after: bool) -> SleepStep {
    match sleep {
        Some(ends_at) if now >= ends_at => {
            if stop_after {
                SleepStep::Clear
            } else {
                SleepStep::Arm
            }
        }
        _ => SleepStep::Nothing,
    }
}

/// Stop After is one-shot: once its stop lands, nothing is armed for the next track or session.
/// Numbers the tracks as they're heard. A queue entry's own id won't do: every session counts
/// them from 0, and a rebuild gives the track that's playing another one.
#[derive(Default)]
struct TracksHeard {
    last: Option<EntryRef>,
    count: u64,
}

fn passed(refused_at: Option<usize>, playing: Option<usize>) -> bool {
    refused_at
        .zip(playing)
        .is_some_and(|(refused, playing)| playing > refused)
}

impl TracksHeard {
    /// The number of the track at `entry`, which stays the same for as long as that entry plays.
    fn note(&mut self, entry: Option<EntryRef>) -> Option<u64> {
        let entry = entry?;
        if self.last.replace(entry) != Some(entry) {
            self.count += 1;
        }

        Some(self.count)
    }

    fn remap(&mut self, remap: &HashMap<EntryRef, EntryRef>) {
        if let Some(last) = self.last.as_mut()
            && let Some(now) = remap.get(last)
        {
            *last = *now;
        }
    }
}

fn armed_after(armed: bool, fired: bool) -> bool {
    armed && !fired
}

#[derive(Clone, PartialEq)]
struct PumpKey {
    view: PlayerView,
    entry: Option<u64>,
    opening: Option<TrackKey>,
    rev: Option<u64>,
}

#[derive(Debug, PartialEq)]
enum Wake {
    Player,
    Clock,
    Nobody,
}

fn pump_wake(changed: bool, playing: bool, paused_moved: bool) -> Wake {
    if changed {
        Wake::Player
    } else if playing || paused_moved {
        Wake::Clock
    } else {
        Wake::Nobody
    }
}

/// gpui redraws every window whose last frame read an entity that notifies,
/// so the clock notifies apart from the player.
pub struct Clock;

#[derive(Clone, PartialEq)]
pub struct PlayerView {
    pub track: Option<TrackKey>,
    pub duration_secs: Option<f64>,
    pub playing: bool,
    pub active: bool,
    pub ended: bool,
    pub loop_mode: LoopMode,
    pub shuffle: bool,
    pub shuffle_mode: ShuffleMode,
    pub continuation: continuation::Mode,
    pub crossfade_secs: f32,
    pub speed: f32,
    pub pitch: f32,
    pub stop_after: bool,
    pub ab: AbState,
    pub sleep_remaining_secs: Option<u64>,
    pub muted: bool,
    pub volume: f32,
    pub error: Option<PlayError>,
    pub fade: Option<FadeView>,
    pub title_rev: u64,
}

#[derive(Clone, PartialEq)]
pub struct OutputStatus {
    pub negotiated: Negotiated,
    pub source_rate: Option<u32>,
    pub leveling_db: Option<f32>,
}

impl OutputStatus {
    fn signed_db(db: f32) -> String {
        let sign = if db < 0.0 { "-" } else { "+" };
        format!(
            "{sign}{}",
            rox_i18n::format::format_float(f64::from(db.abs()), 1)
        )
    }

    pub fn lines(&self, expanded: bool, confirm_rate: bool) -> Vec<SharedString> {
        let resampling = self
            .source_rate
            .is_some_and(|source| source != self.negotiated.sample_rate);
        let mut lines: Vec<SharedString> = Vec::new();

        if let Some(why) = &self.negotiated.fallback {
            lines.push(rox_i18n::t!(
                "output-fell-back-to-shared",
                why = why.to_string()
            ));
        }

        if expanded {
            if let Some(db) = self.leveling_db {
                lines.push(rox_i18n::t!(
                    "output-replaygain-levelling",
                    db = Self::signed_db(db)
                ));
            }
            if let Some(source) = self.source_rate {
                if resampling {
                    lines.push(rox_i18n::t!("output-rate-resampled", rate = source));
                } else if confirm_rate {
                    lines.push(rox_i18n::t!("output-rate-native", rate = source));
                }
            }
        } else {
            let mut bits: Vec<SharedString> = Vec::new();
            if let Some(db) = self.leveling_db {
                bits.push(rox_i18n::t!(
                    "output-replaygain-short",
                    db = Self::signed_db(db)
                ));
            }
            if let Some(source) = self.source_rate {
                if resampling {
                    bits.push(rox_i18n::t!("output-rate-resampled-short", rate = source));
                } else if confirm_rate {
                    bits.push(rox_i18n::t!("output-rate-native-short", rate = source));
                }
            }
            if !bits.is_empty() {
                lines.push(
                    bits.iter()
                        .map(SharedString::as_ref)
                        .collect::<Vec<_>>()
                        .join(", ")
                        .into(),
                );
            }
        }
        lines
    }
}

/// Each entry's key, whether it was queued by hand, what it was queued from, and the id the
/// library had for it then.
pub type QueueStatePersist = (Vec<(TrackKey, bool, EntryFrom, Option<i64>)>, usize, f64);

/// What follows the last track of the queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AtTheEnd {
    Stops,
    Repeats,
    RepeatsTrack,
    Refills(Refill),
    /// Keep Playing is looking for tracks right now.
    Drawing,
}

/// Where Keep Playing gets its tracks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refill {
    List,
    Random,
    Albums,
    Similar,
    Unplayed,
    /// The plugin the play came from.
    Source,
}

/// A local track that wouldn't play, for the UI to toast.
pub struct PlayFailed(pub Failure);

impl EventEmitter<PlayFailed> for Player {}

const GLIDE_EVERY: Duration = Duration::from_millis(40);

/// A speed on its way to the one set. Dropping it leaves the speed where it got to.
struct Glide {
    at: f32,
    _steps: Task<()>,
}

pub type PlayOrder = (Vec<(u64, TrackKey, bool)>, usize);

pub struct Player {
    session: Option<Session>,
    /// A play waiting on its output, or parked after the open failed or went quiet.
    pending: Option<PendingPlay>,
    opener: Option<OutputOpen>,
    /// A lost device reopening under the running engine.
    swapping: Option<OutputOpen>,
    swap_limit: Option<Task<()>>,
    /// Opens past their limit. Each keeps its wake, so one that comes back is seen at once.
    stuck: Vec<OutputOpen>,
    /// The last session's stream on its way out. The next open waits for it on its own thread.
    released: Option<output::Released>,
    open_ids: u64,
    error: Option<PlayError>,
    /// The place in the queue of the track the last refusal was about.
    refused_at: Option<usize>,
    feed: Arc<AudioFeed>,
    tracks_heard: TracksHeard,
    settings: Settings,
    pump: Option<Task<()>>,
    glide: Option<Glide>,
    on_file: OnFile,
    persist_gen: u64,
    meta_conn: Option<rox_library::rusqlite::Connection>,
    restoring: Option<PendingRestore>,
    stop_after: bool,
    ab_pending_a: Option<(TrackKey, f64)>,
    sleep: Option<Instant>,
    /// How long the running sleep timer was set for.
    sleep_set: Option<Duration>,
    similar_skips: u32,
    last_skip: Option<Instant>,
    /// The session plays its queue as given, whatever shuffle is set to, until shuffle is changed.
    in_order: bool,
    reseeded_at: Option<usize>,
    skip_reseed: SkipReseed,
    /// The track the listener picked, which the similar order and its refills measure from.
    /// Empty after a pick inside the queue, until that track is audible.
    anchor: Cell<Option<i64>>,
    follow_rate: Option<u32>,
    refused_rates: Vec<u32>,
    scope: continuation::Scope,
    pool_ids: Vec<Option<i64>>,
    pool_context: QueueContext,
    heard: VecDeque<i64>,
    /// The pump ticks every 16 ms and a provider takes tens of ms, so without
    /// this one dry-out fires dozens.
    continuing: bool,
    continued_rev: Option<u64>,
    /// A Previous is filling backward: another press before it lands would fill from the same track twice.
    rewinding: bool,
    last_continuation: continuation::Mode,
    song_start: Option<SongStart>,
    unknown_source: Option<String>,
    placeholders: Placeholders,
    clock: Entity<Clock>,
    queue_undo: RefCell<History<QueueStep>>,
    queue_session: u64,
    resume: Resume,
}

#[cfg(not(test))]
use output::open_owned as open_output;
#[cfg(test)]
use tests::open_silent as open_output;

impl Player {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let mut settings = Settings::load();

        // A volume saved while Volume Boost was on comes back at 100% once it's off.
        let ceiling = rox_core::settings::volume_ceiling();
        if settings.session.volume > ceiling {
            settings.session.volume = ceiling;
            update_settings(move |s| s.session.volume = ceiling);
        }

        Self::with_settings(settings, cx)
    }

    fn with_settings(settings: Settings, cx: &mut Context<Self>) -> Self {
        let last_continuation = match settings.session.continuation {
            continuation::Mode::Off => continuation::Mode::default(),
            mode => mode,
        };
        cx.on_app_quit(|this: &mut Player, _| {
            this.close_for_quit();
            async {}
        })
        .detach();

        Player {
            session: None,
            pending: None,
            opener: None,
            swapping: None,
            swap_limit: None,
            stuck: Vec::new(),
            released: None,
            open_ids: 0,
            error: None,
            refused_at: None,
            feed: Arc::new(AudioFeed::new()),
            tracks_heard: TracksHeard::default(),
            on_file: OnFile::new(player_file::PLAYBACK, &settings),
            settings,
            pump: None,
            glide: None,
            persist_gen: 0,
            meta_conn: None,
            restoring: None,
            stop_after: false,
            ab_pending_a: None,
            sleep: None,
            sleep_set: None,
            similar_skips: 0,
            last_skip: None,
            in_order: false,
            reseeded_at: None,
            skip_reseed: SkipReseed::Idle,
            anchor: Cell::new(None),
            follow_rate: None,
            refused_rates: Vec::new(),
            scope: continuation::Scope::default(),
            pool_ids: Vec::new(),
            pool_context: QueueContext::default(),
            heard: VecDeque::new(),
            continuing: false,
            continued_rev: None,
            rewinding: false,
            last_continuation,
            song_start: None,
            unknown_source: None,
            placeholders: Placeholders::default(),
            clock: cx.new(|_| Clock),
            queue_undo: RefCell::default(),
            queue_session: 0,
            resume: Resume::default(),
        }
    }

    fn pump_key(&self, entry: Option<u64>) -> PumpKey {
        let mut view = self.view();
        view.sleep_remaining_secs = view.sleep_remaining_secs.map(|secs| secs.div_ceil(60));
        PumpKey {
            view,
            entry,
            opening: self.opening(),
            rev: self.queue_rev(),
        }
    }

    /// Opened on first use. The store refuses it while the library's own open runs, and the next
    /// use tries again.
    fn meta_conn(&mut self) -> Option<&rox_library::rusqlite::Connection> {
        if self.meta_conn.is_none() {
            let db = rox_core::settings::data_dir().join("library.db");
            self.meta_conn = db.exists().then(|| store::open(&db).ok()).flatten();
        }
        self.meta_conn.as_ref()
    }

    fn queue_meta_for(&mut self, keys: &[TrackKey]) -> QueueMeta {
        resolve_queue_meta(self.meta_conn(), keys)
    }

    fn locators_for(&self, keys: &[TrackKey]) -> Vec<Locator> {
        resolve_locators(self.meta_conn.as_ref(), keys)
    }

    pub fn feed(&self) -> Arc<AudioFeed> {
        self.feed.clone()
    }

    pub fn now_playing(&self) -> Option<NowPlaying> {
        let session = self.session.as_ref()?;
        let (track, secs) = session.shared.position(session.device_rate)?;
        let key = session.queue.get(track)?.clone();
        let duration_secs = {
            let tracks = session.shared.tracks.lock().unwrap();
            tracks
                .get(track)
                .and_then(|t| t.as_ref())
                .and_then(|t| t.duration_secs)
        };
        let origin = key.origin();
        let live = session.live.get(track).copied().unwrap_or(false);
        let shift = live.then(|| session.shared.shift(track)).flatten();

        let observed = self
            .song_start
            .as_ref()
            .filter(|start| live && start.idx == track)
            .map(|start| start.at_secs);
        let song_start_secs = song_start_of(secs, shift, observed);
        let song_from_start = song_heard_from_start(self.song_start.as_ref(), live, track, secs);

        Some(NowPlaying {
            key,
            position_secs: secs,
            duration_secs,
            audible_idx: track,
            live,
            song_start_secs,
            song_from_start,
            origin,
            stream: session.shared.stream_state(track),
            shift,
        })
    }

    pub fn live_marks(&self) -> Vec<LiveMark> {
        let Some(session) = self.session.as_ref() else {
            return Vec::new();
        };
        let Some((track, _)) = session.shared.position(session.device_rate) else {
            return Vec::new();
        };

        match session.shared.shift(track).is_some() {
            true => session.shared.live_marks(),
            false => Vec::new(),
        }
    }

    pub fn live_gaps(&self) -> Vec<LiveGap> {
        let Some(session) = self.session.as_ref() else {
            return Vec::new();
        };
        let Some((track, _)) = session.shared.position(session.device_rate) else {
            return Vec::new();
        };

        match session.shared.shift(track).is_some() {
            true => session.shared.live_gaps(),
            false => Vec::new(),
        }
    }

    pub fn seek_to(&self, secs: f64) {
        if self.session.is_none() {
            if let Some(pending) = self.waiting() {
                pending.seek(secs);
            }
            return;
        }

        self.send(Cmd::Seek(secs.max(0.0)));
    }

    pub fn seek_live(&self, behind_secs: f64) {
        self.send(Cmd::SeekLive(behind_secs.max(0.0)));
    }

    pub fn go_live(&self) {
        self.seek_live(0.0);
    }

    pub fn play(&mut self, queue: Vec<TrackKey>, cx: &mut Context<Self>) {
        self.play_at(queue, 0, cx);
    }

    /// Plays `queue` from `start` and keeps what's queued by hand, right after the first track.
    /// For one track picked out of its list.
    pub fn play_at(&mut self, queue: Vec<TrackKey>, start: usize, cx: &mut Context<Self>) {
        let queued = self.queued_unheard();
        self.play_carrying(queue, start, false, None, queued, cx);
    }

    /// Plays `queue` in place of what's queued by hand, for a whole folder, album or playlist.
    /// A queue undo brings the old order back.
    pub fn play_whole(&mut self, queue: Vec<TrackKey>, cx: &mut Context<Self>) {
        if !self.shuffle() || queue.is_empty() {
            self.play_carrying(queue, 0, false, None, Vec::new(), cx);
            return;
        }

        // Only an album or a medley has to start at its first track, so only then is the queue
        // read here.
        let albums = self.shuffle_mode() == ShuffleMode::Albums;
        let medleys = self.shuffles_medleys();
        let read = (albums || medleys).then(|| Prefetched {
            meta: self.queue_meta_for(&queue),
            locators: self.locators_for(&queue),
        });

        let mut starts = match &read {
            Some(read) if medleys => medley_starts(&read.meta.medleys),
            Some(read) => album_starts(&read.meta.groups),
            None => (0..queue.len()).collect(),
        };
        shuffle_slice(&mut starts);
        let start = starts.first().copied().unwrap_or(0);

        self.play_carrying(queue, start, true, read, Vec::new(), cx);
    }

    /// As [`Self::play_whole`], from `start` even with shuffle on, and with the tracks before it
    /// already behind it.
    pub fn play_whole_from(&mut self, queue: Vec<TrackKey>, start: usize, cx: &mut Context<Self>) {
        self.play_carrying(queue, start, false, None, Vec::new(), cx);
    }

    /// As [`Self::play_whole`], in the order given even with shuffle on. The setting stays as it
    /// is, and changing it shuffles what's left.
    pub fn play_in_order(&mut self, queue: Vec<TrackKey>, cx: &mut Context<Self>) {
        if queue.is_empty() {
            return;
        }

        let replaced = self.replaced_queue();
        self.start_session(queue, 0, None, Vec::new(), true, cx);
        self.in_order = true;
        self.settle_play(0, Vec::new(), replaced, cx);
    }

    fn play_carrying(
        &mut self,
        queue: Vec<TrackKey>,
        start: usize,
        leads: bool,
        prefetched: Option<Prefetched>,
        queued: Vec<TrackKey>,
        cx: &mut Context<Self>,
    ) {
        if queue.is_empty() {
            return;
        }

        let start = start.min(queue.len() - 1);
        let replaced = self.replaced_queue();
        self.start_session_with(queue, start, leads, None, Vec::new(), false, prefetched, cx);
        self.settle_play(start, queued, replaced, cx);
    }

    /// The undo step for the queue a new play is about to replace.
    fn replaced_queue(&mut self) -> Option<Op> {
        let heard = self.unheard_pick().is_none();

        // A play that never got its output passes on the step for the queue it had replaced.
        match self.order_model() {
            Some(order) => order.rebuild_back(heard),
            None => self.pending.as_mut().and_then(PendingPlay::take_replaced),
        }
    }

    /// Finishes a play that just started its session, or leaves that to the output's landing.
    fn settle_play(
        &mut self,
        start: usize,
        queued: Vec<TrackKey>,
        replaced: Option<Op>,
        cx: &mut Context<Self>,
    ) {
        if self.session.is_some() {
            self.finish_play_at(start, queued, replaced, cx);
        } else if let Some(pending) = self.pending.as_mut() {
            pending.then = Then::Splice {
                at: start,
                queued,
                replaced,
            };
        }
    }

    /// What's queued by hand and still ahead, whether the session is up or waiting on its output.
    fn queued_unheard(&self) -> Vec<TrackKey> {
        if self.session.is_none() {
            return self
                .pending
                .as_ref()
                .map(PendingPlay::queued)
                .unwrap_or_default();
        }

        self.unheard_pick()
            .iter()
            .chain(&self.queued())
            .map(|entry| self.key_for(entry))
            .collect()
    }

    /// The first of the tracks queued while nothing played, while it still waits for its first
    /// play. The engine already has it as the current entry, so `queued` leaves it out.
    fn unheard_pick(&self) -> Option<QueueEntry> {
        let session = self.session.as_ref()?;
        let begun = self
            .now_playing()
            .is_some_and(|now| now.position_secs > 0.0);
        if begun || session.shared.playing.load(Ordering::Relaxed) {
            return None;
        }

        let snap = session.shared.queue_snapshot();
        if self.audible_index(&snap).unwrap_or(snap.cursor) != 0 {
            return None;
        }

        snap.entries.first().filter(|entry| entry.explicit).cloned()
    }

    fn finish_play_at(
        &mut self,
        start: usize,
        queued: Vec<TrackKey>,
        replaced: Option<Op>,
        cx: &mut Context<Self>,
    ) {
        if let Some(op) = replaced {
            self.record_queue(vec![op], None);
        }

        if !queued.is_empty() {
            self.splice(
                Some(start as u64),
                queued,
                None,
                true,
                false,
                None,
                false,
                cx,
            );
        }
    }

    /// Marks the saved session as on its way, so presses before it lands are held for it and
    /// persistence leaves it alone.
    pub fn begin_restore(&mut self) {
        self.restoring = Some(PendingRestore::default());
    }

    /// While true, persistence keeps the saved session on disk instead of the live one.
    pub fn keeps_saved_session(&self) -> bool {
        session_restore::keeps_saved(self.restoring.as_ref())
    }

    /// The damaged library was set aside, so the saved session names nothing any more.
    pub fn forget_restore(&mut self, cx: &mut Context<Self>) {
        if session_restore::press(self.restoring.as_ref(), Press::Fresh) == Answer::Forget {
            self.restoring = None;
            cx.notify();
        }
    }

    /// The saved session, read off the UI thread, is back.
    pub fn land_restore(&mut self, restored: Restored, cx: &mut Context<Self>) {
        let found = match &restored {
            Restored::Queue { .. } | Restored::Track { .. } => session_restore::Found::Session,
            Restored::Gone => session_restore::Found::Gone,
            Restored::Unavailable => session_restore::Found::Unavailable,
        };

        match session_restore::landing(self.restoring.take(), found) {
            Landing::Drop => {}

            Landing::Keep => self.restoring = Some(PendingRestore::unreadable()),

            Landing::Enqueue(added) => {
                if !added.is_empty() {
                    self.enqueue(added, cx);
                }
            }

            Landing::Apply { resume, added } => {
                self.start_restored(restored, cx);
                if resume {
                    self.toggle_pause();
                }
                if !added.is_empty() {
                    self.enqueue(added, cx);
                }
            }
        }
        cx.notify();
    }

    fn start_restored(&mut self, restored: Restored, cx: &mut Context<Self>) {
        let (queue, cursor, position_secs, explicit, station, prefetched, contexts) = match restored
        {
            Restored::Queue {
                keys,
                explicit,
                cursor,
                position_secs,
                station,
                prefetched,
                contexts,
            } => (
                keys,
                cursor,
                position_secs,
                explicit,
                station,
                prefetched,
                contexts,
            ),

            Restored::Track {
                key,
                position_secs,
                prefetched,
            } => (
                vec![key],
                0,
                position_secs,
                Vec::new(),
                String::new(),
                prefetched,
                Vec::new(),
            ),

            Restored::Gone | Restored::Unavailable => return,
        };

        self.start_session_with(
            queue,
            cursor,
            false,
            Some(position_secs.max(0.0)),
            explicit,
            true,
            Some(prefetched),
            cx,
        );
        self.tag_head(contexts);
        self.queue_undo.borrow_mut().clear();

        if !station.is_empty() {
            self.restore_station(&station, cx);
        }
    }

    pub fn queue_rev(&self) -> Option<u64> {
        Some(self.session.as_ref()?.shared.queue_rev())
    }

    /// Which queue this is and how often it changed. `queue_rev` counts from 0 in every session,
    /// so on its own it can read the same across two plays.
    pub fn queue_version(&self) -> Option<(u64, u64)> {
        Some((self.queue_session, self.queue_rev()?))
    }

    pub fn title_rev(&self) -> Option<u64> {
        Some(self.session.as_ref()?.shared.title_rev())
    }

    pub fn live_title(&self) -> Option<IcyTitle> {
        let session = self.session.as_ref()?;
        let (track, _) = session.shared.position(session.device_rate)?;

        session.shared.live_title(track)
    }

    pub fn station_info(&self) -> Option<StationInfo> {
        let session = self.session.as_ref()?;
        let (track, _) = session.shared.position(session.device_rate)?;

        session.shared.station_info(track)
    }

    pub fn stream_state(&self) -> Option<StreamState> {
        let session = self.session.as_ref()?;
        let (track, _) = session.shared.position(session.device_rate)?;

        session.shared.stream_state(track)
    }

    pub fn song_elapsed(&self) -> Option<f64> {
        let now = self.now_playing()?;

        now.song_start_secs
            .map(|start| song_clock(now.position_secs, Some(start)))
    }

    pub fn now_meta(&self, library: &Library) -> Option<store::TrackMeta> {
        let key = self.now_playing()?.key;

        self.live_over(library.meta_for_key(&key))
    }

    pub fn live_over(&self, row: Option<store::TrackMeta>) -> Option<store::TrackMeta> {
        let Some(title) = self.live_title() else {
            return row;
        };

        Some(crate::radio::live_tags(row, &title))
    }

    /// Everything after the playing entry, in the order it will play.
    pub fn upcoming(&self) -> Vec<QueueEntry> {
        self.with_upcoming(|entries| entries.to_vec())
    }

    pub fn queued(&self) -> Vec<QueueEntry> {
        self.queued_up_to(usize::MAX)
    }

    /// The first `n` of the hand-queued tracks.
    pub fn queued_up_to(&self, n: usize) -> Vec<QueueEntry> {
        self.with_upcoming(|entries| {
            entries
                .iter()
                .filter(|entry| entry.explicit)
                .take(n)
                .cloned()
                .collect()
        })
    }

    fn with_upcoming<R: Default>(&self, read: impl FnOnce(&[QueueEntry]) -> R) -> R {
        let Some(session) = self.session.as_ref() else {
            return R::default();
        };
        let snap = session.shared.queue_snapshot();

        // Until the first track opens nothing is audible, and the cursor names it.
        let current = self.audible_index(&snap).unwrap_or(snap.cursor);

        read(snap.entries.get(current + 1..).unwrap_or_default())
    }

    pub fn opening(&self) -> Option<TrackKey> {
        let session = self.session.as_ref()?;
        if let Some(idx) = session.shared.opening() {
            return self.key_at(idx);
        }

        let waiting = self.placeholders.waiting.as_ref()?;
        (waiting.from == self.playing_after()).then(|| waiting.key.clone())
    }

    pub fn buffered(&self) -> Option<Arc<dyn rox_playback::download::Buffered>> {
        let session = self.session.as_ref()?;
        let (track, _) = session.shared.position(session.device_rate)?;

        session.shared.buffered(track)
    }

    pub fn upcoming_locators(&self, n: usize) -> Vec<Locator> {
        let Some(session) = self.session.as_ref() else {
            return Vec::new();
        };
        let snap = session.shared.queue_snapshot();
        let start = self.decode_index(&snap).map(|i| i + 1).unwrap_or(0);

        snap.entries
            .get(start..)
            .unwrap_or(&[])
            .iter()
            .take(n)
            .map(|e| e.locator.clone())
            .collect()
    }

    pub fn up_next(&self, n: usize) -> Vec<(u64, TrackKey)> {
        let Some(session) = self.session.as_ref() else {
            return Vec::new();
        };
        let snap = session.shared.queue_snapshot();
        let start = self.audible_index(&snap).map(|i| i + 1).unwrap_or(0);

        snap.entries
            .get(start..)
            .unwrap_or(&[])
            .iter()
            .take(n)
            .map(|e| (e.id, self.key_for(e)))
            .collect()
    }

    pub fn queued_count(&self) -> usize {
        self.with_upcoming(|entries| entries.iter().filter(|entry| entry.explicit).count())
    }

    pub fn key_for(&self, entry: &QueueEntry) -> TrackKey {
        self.key_at(entry.idx)
            .unwrap_or_else(|| match &entry.locator {
                Locator::Local(path) => TrackKey::from(path.clone()),

                Locator::Remote(remote) => TrackKey {
                    source: rox_library::cue::source_id(""),
                    path: PathBuf::from(&remote.url),
                    sub: 0,
                },

                Locator::Plugin(stream) => TrackKey {
                    source: rox_library::cue::source_id(&stream.source),
                    path: PathBuf::from(&stream.key),
                    sub: 0,
                },

                Locator::Placeholder => TrackKey {
                    source: rox_library::cue::source_id(rox_library::unknown::SOURCE),
                    path: PathBuf::new(),
                    sub: 0,
                },
            })
    }

    pub fn key_at(&self, idx: usize) -> Option<TrackKey> {
        self.session.as_ref()?.queue.get(idx).cloned()
    }

    /// `key_at` without the copy, for reading a whole queue.
    pub fn pool_key(&self, idx: usize) -> Option<&TrackKey> {
        self.session.as_ref()?.queue.get(idx)
    }

    /// The id the library had for a pool track when it was queued.
    pub fn pool_id(&self, idx: usize) -> Option<i64> {
        self.pool_ids.get(idx).copied().flatten()
    }

    pub fn queue_state(&self) -> Option<QueueStatePersist> {
        // A play still waiting on its output, or parked, is the queue: saving nothing here
        // would wipe the saved queue on the next persist.
        let Some(session) = self.session.as_ref() else {
            return self.pending.as_ref().map(PendingPlay::persisted);
        };
        let snap = session.shared.queue_snapshot();
        if snap.entries.is_empty() {
            return None;
        }
        let cursor = self.audible_index(&snap).unwrap_or(snap.cursor);
        let position_secs = self.now_playing().map(|n| n.position_secs).unwrap_or(0.0);
        let entries = snap
            .entries
            .iter()
            .map(|e| {
                let id = self.pool_id(e.idx);
                (self.key_for(e), e.explicit, self.entry_from(e.idx), id)
            })
            .collect();
        Some((entries, cursor, position_secs))
    }

    pub fn play_order(&self) -> Option<PlayOrder> {
        let session = self.session.as_ref()?;
        let snap = session.shared.queue_snapshot();
        if snap.entries.is_empty() {
            return None;
        }
        let cursor = self.audible_index(&snap).unwrap_or(snap.cursor);
        let entries = snap
            .entries
            .iter()
            .map(|e| (e.id, self.key_for(e), e.explicit))
            .collect();
        Some((entries, cursor))
    }

    pub fn play_next(&mut self, keys: Vec<TrackKey>, cx: &mut Context<Self>) {
        let after = self.playing_after();
        let undo = self.insert(after, keys, false, cx);
        self.record_queue(undo.into_iter().collect(), None);
    }

    pub fn play_now(&mut self, keys: Vec<TrackKey>, cx: &mut Context<Self>) {
        if keys.is_empty() {
            return;
        }

        let leaving = self.playing_station();

        let cleared = match replaces_queue(&keys) {
            true => self.edit_queue(Op::Remove(self.queued_refs())),
            false => None,
        };

        let after = self.playing_after();
        let added = self.insert(after, keys, true, cx);
        self.record_queue(added.into_iter().chain(cleared).collect(), None);

        if let Some(id) = leaving {
            self.drop_when_left(id, cx);
        }
    }

    pub fn enqueue(&mut self, keys: Vec<TrackKey>, cx: &mut Context<Self>) {
        let after = self.enqueue_after();
        let undo = self.insert(after, keys, false, cx);
        self.record_queue(undo.into_iter().collect(), None);
    }

    /// What's on both sides of the place [`Player::play_next`] or [`Player::enqueue`] adds at.
    pub fn beside_add(&self, next: bool) -> Beside {
        let after = match next {
            true => self.playing_after(),
            false => self.enqueue_after(),
        };
        let (Some(session), Some(after)) = (self.session.as_ref(), after) else {
            return Beside::default();
        };

        let snap = session.shared.queue_snapshot();
        let Some(at) = snap.entries.iter().position(|entry| entry.id == after) else {
            return Beside::default();
        };
        let (before, rest) = snap.entries.split_at(at + 1);
        Beside {
            before: before.iter().rev().map(|e| self.pool_id(e.idx)).collect(),
            after: rest.iter().map(|e| self.pool_id(e.idx)).collect(),
        }
    }

    fn audible_index(&self, snap: &QueueSnapshot) -> Option<usize> {
        let now = self.now_playing()?;
        snap.place_of(now.audible_idx)
    }

    fn adopted_index(&self, snap: &QueueSnapshot) -> Option<usize> {
        let session = self.session.as_ref()?;
        let adopted = session.shared.segments.lock().unwrap().last()?.track;
        snap.place_of(adopted)
    }

    fn decode_index(&self, snap: &QueueSnapshot) -> Option<usize> {
        let session = self.session.as_ref()?;

        session
            .shared
            .opening()
            .and_then(|idx| snap.place_of(idx))
            .or_else(|| self.adopted_index(snap))
            .or_else(|| self.audible_index(snap))
    }

    fn playing_after(&self) -> Option<u64> {
        let session = self.session.as_ref()?;
        let audible = self.now_playing().map(|now| now.audible_idx);
        session.shared.entry_id_at(audible)
    }

    fn playing_station(&self) -> Option<u64> {
        let now = self.now_playing()?;
        if now.origin != Origin::Radio {
            return None;
        }

        self.playing_after()
    }

    fn enqueue_after(&self) -> Option<u64> {
        let session = self.session.as_ref()?;
        let snap = session.shared.queue_snapshot();
        let cursor = self.audible_index(&snap).unwrap_or(snap.cursor);
        let mut after = snap.entries.get(cursor).map(|e| e.id)?;
        let mut i = cursor + 1;
        while let Some(entry) = snap.entries.get(i) {
            if !entry.explicit {
                break;
            }
            after = entry.id;
            i += 1;
        }
        Some(after)
    }

    fn insert(
        &mut self,
        after: Option<u64>,
        keys: Vec<TrackKey>,
        and_play: bool,
        cx: &mut Context<Self>,
    ) -> Option<Op> {
        if keys.is_empty() {
            return None;
        }

        if self.session.is_none() {
            // A restore on its way takes the adds, and they queue after it once it lands.
            if !and_play
                && session_restore::press(self.restoring.as_ref(), Press::Add) == Answer::Hold
                && let Some(restoring) = self.restoring.as_mut()
            {
                restoring.added.extend(keys);
                cx.notify();
                return None;
            }

            // A play waiting on its output takes the adds, so they start and persist with it.
            if !and_play && let Some(pending) = self.pending.as_mut() {
                pending.added.extend(keys);
                cx.notify();
                return None;
            }

            if and_play {
                self.play(keys, cx);
                return None;
            }

            let explicit = vec![true; keys.len()];
            let count = keys.len() as u64;
            self.start_session(keys, 0, Some(0.0), explicit, true, cx);
            if self.session.is_some() {
                return Some(Op::Remove(
                    (0..count).map(|id| self.entry_ref(id)).collect(),
                ));
            }
            return None;
        }

        let ids = self.splice(after, keys, None, true, and_play, None, false, cx);
        Some(Op::Remove(
            ids.into_iter().map(|id| self.entry_ref(id)).collect(),
        ))
    }

    pub fn play_now_at(&mut self, key: TrackKey, secs: f64, cx: &mut Context<Self>) {
        if self.session.is_none() {
            self.play(vec![key], cx);
            self.seek_to(secs);
            return;
        }
        let after = self.playing_after();
        let ids = self.splice(
            after,
            vec![key],
            None,
            true,
            true,
            Some(secs.max(0.0)),
            false,
            cx,
        );
        let undo = Op::Remove(ids.into_iter().map(|id| self.entry_ref(id)).collect());
        self.record_queue(vec![undo], None);
    }

    #[allow(clippy::too_many_arguments)]
    fn splice(
        &mut self,
        after: Option<u64>,
        keys: Vec<TrackKey>,
        groups: Option<Vec<Option<u64>>>,
        explicit: bool,
        and_play: bool,
        start_secs: Option<f64>,
        restore: bool,
        cx: &mut Context<Self>,
    ) -> Vec<u64> {
        if self.session.is_none() {
            return Vec::new();
        }
        let meta = self.queue_meta_for(&keys);
        let groups = match groups {
            Some(picked) => picked
                .into_iter()
                .zip(meta.groups)
                .map(|(picked, library)| picked.or(library))
                .collect(),
            None => meta.groups,
        };
        self.pool_ids.extend(meta.ids);
        self.pool_context.grow(self.pool_ids.len());
        let locators = self.locators_for(&keys);
        let Some(session) = self.session.as_mut() else {
            return Vec::new();
        };

        let first = session.queue.len() as u64;
        let ids = (first..first + keys.len() as u64).collect();
        session.queue.extend(keys);
        session.gains.extend(meta.gains.iter().copied());
        session.live.extend(live_flags(&locators));

        let cmd = Cmd::Insert {
            after,
            locators,
            groups,
            medleys: meta.medleys,
            gains: meta.gains,
            spans: meta.spans,
            explicit,
            and_play,
            start_secs,
            restore,
        };
        session.post(cmd);
        if and_play {
            self.anchor.set(None);
        }
        cx.notify();
        ids
    }

    pub fn follow_moves(&mut self, moves: &[(PathBuf, PathBuf)], cx: &mut Context<Self>) {
        let audible = self.now_playing().map(|now| now.audible_idx);
        let Some(session) = self.session.as_mut() else {
            return;
        };

        let moved: HashMap<&PathBuf, &PathBuf> =
            moves.iter().map(|(from, to)| (from, to)).collect();
        let rekeyed = follow_moved_keys(&mut session.queue, &moved);
        if rekeyed.is_empty() {
            return;
        }

        let snap = session.shared.queue_snapshot();
        let mut swaps = Vec::new();
        for entry in &snap.entries {
            if !rekeyed.contains(&entry.idx) {
                continue;
            }

            match Some(entry.idx) == audible {
                true => session.moved_audible = Some(entry.id),
                false => swaps.push(entry.clone()),
            }
        }

        for entry in swaps {
            self.swap_entry(&entry, cx);
        }
        cx.notify();
    }

    fn swap_moved_audible(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.session.as_ref().and_then(|s| s.moved_audible) else {
            return;
        };
        if self.playing_after() == Some(id) {
            return;
        }

        let Some(session) = self.session.as_mut() else {
            return;
        };
        session.moved_audible = None;

        let entry = session
            .shared
            .queue_snapshot()
            .entries
            .iter()
            .find(|e| e.id == id)
            .cloned();
        if let Some(entry) = entry {
            self.swap_entry(&entry, cx);
        }
    }

    fn swap_entry(&mut self, entry: &QueueEntry, cx: &mut Context<Self>) {
        let Some(key) = self.key_at(entry.idx) else {
            return;
        };

        let ids = self.splice(
            Some(entry.id),
            vec![key],
            Some(vec![entry.group]),
            entry.explicit,
            false,
            None,
            false,
            cx,
        );
        self.send(Cmd::Remove { id: entry.id });

        if let Some(&id) = ids.first() {
            let from = self.entry_from(entry.idx);
            self.pool_context.tag(id as usize, from);
            self.follow_queue_ref(entry.id, id);
        }
    }

    pub fn remove_from_queue(&self, id: u64) {
        self.remove_many_from_queue(vec![id]);
    }

    pub fn remove_many_from_queue(&self, ids: Vec<u64>) {
        if ids.is_empty() {
            return;
        }

        let refs = ids.into_iter().map(|id| self.entry_ref(id)).collect();
        let undo = self.edit_queue(Op::Remove(refs));
        self.record_queue(undo.into_iter().collect(), None);
    }

    pub fn clear_queue(&self) {
        let undo = self.edit_queue(Op::Remove(self.queued_refs()));
        self.record_queue(undo.into_iter().collect(), None);
    }

    /// Not a command behind the insert: the engine drains its channel before
    /// acting and refuses to remove the audible entry.
    fn drop_when_left(&self, id: u64, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            for _ in 0..QUEUE_WAIT_TRIES {
                cx.background_executor().timer(QUEUE_WAIT_STEP).await;

                let Ok(playing) = this.update(cx, |this, _| this.playing_entry()) else {
                    return;
                };
                if playing == Some(id) {
                    continue;
                }

                this.update(cx, |this, _| this.send(Cmd::Remove { id }))
                    .ok();
                return;
            }
        })
        .detach();
    }

    pub fn play_queued(&self, id: u64) {
        if let Some(after) = self.playing_entry().filter(|&playing| playing != id) {
            self.send(Cmd::Move {
                id,
                after: Some(after),
            });
        }
        self.jump_to(id);
    }

    /// Jumps ahead to an entry of what plays after the hand-queued tracks. Those before it move
    /// along behind it, so the jump doesn't pass them over.
    pub fn jump_ahead(&self, id: u64) {
        let mut after = id;
        for entry in self
            .upcoming()
            .iter()
            .take_while(|entry| entry.id != id)
            .filter(|entry| entry.explicit)
        {
            self.send(Cmd::Move {
                id: entry.id,
                after: Some(after),
            });
            after = entry.id;
        }

        self.jump_to(id);
    }

    pub fn move_in_queue(&self, id: u64, after: Option<u64>) {
        self.move_run_in_queue(&[id], after);
    }

    pub fn move_run_in_queue(&self, ids: &[u64], after: Option<u64>) {
        let mut undo = Vec::new();
        let mut after = after;
        for &id in ids {
            let to = after.map(|after| self.entry_ref(after));
            undo.extend(self.edit_queue(Op::Move {
                entry: self.entry_ref(id),
                after: to,
            }));
            after = Some(id);
        }

        undo.reverse();
        let key = ids.iter().map(|id| id.to_string()).collect::<Vec<_>>();
        let key = format!("move:{}:{}", self.queue_session, key.join(","));
        self.record_queue(undo, Some(&key));
    }

    /// A jump is a pick, so the similar order measures from where it lands.
    pub fn jump_to(&self, id: u64) {
        // Starting the playing track over crosses no boundary that would settle it.
        let landed = match self.playing_entry() == Some(id) {
            true => self.audible_track(),
            false => None,
        };
        self.anchor.set(landed);
        self.send(Cmd::Jump { id });
    }

    pub fn playing_entry(&self) -> Option<u64> {
        self.playing_after()
    }

    // ── Queue undo ──

    pub fn undo_queue(&mut self, cx: &mut Context<Self>) -> bool {
        self.step_queue(true, cx)
    }

    pub fn redo_queue(&mut self, cx: &mut Context<Self>) -> bool {
        self.step_queue(false, cx)
    }

    fn step_queue(&mut self, back: bool, cx: &mut Context<Self>) -> bool {
        loop {
            let step = {
                let mut history = self.queue_undo.borrow_mut();
                match back {
                    true => history.take_undo(),
                    false => history.take_redo(),
                }
            };
            let Some(step) = step else {
                return false;
            };
            let Some(mut order) = self.order_model() else {
                self.queue_undo.borrow_mut().clear();
                return false;
            };

            let applied = order.apply(step);
            self.remap_queue_steps(&applied.remap);
            if applied.edits.is_empty() {
                continue;
            }

            self.send_queue_edits(applied.edits, cx);

            let mut history = self.queue_undo.borrow_mut();
            match back {
                true => history.undone(applied.undo),
                false => history.redone(applied.undo),
            }
            cx.notify();
            return true;
        }
    }

    fn entry_ref(&self, id: u64) -> EntryRef {
        EntryRef::new(self.queue_session, id)
    }

    fn queued_refs(&self) -> Vec<EntryRef> {
        self.queued()
            .iter()
            .map(|entry| self.entry_ref(entry.id))
            .collect()
    }

    fn order_model(&self) -> Option<Order> {
        let session = self.session.as_ref()?;
        let entries = session
            .shared
            .queue_snapshot()
            .entries
            .iter()
            .map(|entry| {
                let item = Item {
                    key: self.key_for(entry),
                    explicit: entry.explicit,
                    group: entry.group,
                    from: self.entry_from(entry.idx),
                };
                (entry.id, item)
            })
            .collect();

        Some(Order::new(
            self.queue_session,
            entries,
            self.playing_after(),
            session.queue.len() as u64,
        ))
    }

    fn edit_queue(&self, op: Op) -> Option<Op> {
        let mut order = self.order_model()?;
        let applied = order.apply(QueueStep::new(vec![op]));

        for edit in applied.edits {
            match edit {
                queue_undo::Edit::Remove(ids) => self.send(Cmd::RemoveMany { ids }),

                queue_undo::Edit::Move { id, after } => self.send(Cmd::Move { id, after }),

                queue_undo::Edit::Insert { .. } => {
                    log::warn!("queue edit planned an insert outside an undo");
                }
            }
        }

        applied.undo.into_ops().into_iter().next()
    }

    fn send_queue_edits(&mut self, edits: Vec<queue_undo::Edit>, cx: &mut Context<Self>) {
        for edit in edits {
            match edit {
                queue_undo::Edit::Insert { after, items } => {
                    let explicit = items.first().is_some_and(|item| item.explicit);
                    let mut keys = Vec::with_capacity(items.len());
                    let mut groups = Vec::with_capacity(items.len());
                    let mut tags = Vec::with_capacity(items.len());
                    for item in items {
                        keys.push(item.key);
                        groups.push(item.group);
                        tags.push(item.from);
                    }

                    let ids =
                        self.splice(after, keys, Some(groups), explicit, false, None, true, cx);
                    for (id, from) in ids.into_iter().zip(tags) {
                        self.pool_context.tag(id as usize, from);
                    }
                }

                queue_undo::Edit::Remove(ids) => self.send(Cmd::RemoveMany { ids }),

                queue_undo::Edit::Move { id, after } => self.send(Cmd::Move { id, after }),
            }
        }
    }

    fn record_queue(&self, undo: Vec<Op>, key: Option<&str>) {
        if undo.is_empty() {
            return;
        }

        self.queue_undo
            .borrow_mut()
            .record(QueueStep::new(undo), key, Instant::now());
    }

    fn follow_queue_ref(&self, was: u64, now: u64) {
        let remap = HashMap::from([(self.entry_ref(was), self.entry_ref(now))]);
        self.remap_queue_steps(&remap);
    }

    fn remap_queue_steps(&self, remap: &HashMap<EntryRef, EntryRef>) {
        if remap.is_empty() {
            return;
        }

        for step in self.queue_undo.borrow_mut().steps_mut() {
            step.remap(remap);
        }
    }

    fn start_session(
        &mut self,
        queue: Vec<TrackKey>,
        start: usize,
        paused_at: Option<f64>,
        explicit: Vec<bool>,
        preserve_order: bool,
        cx: &mut Context<Self>,
    ) {
        self.start_session_with(
            queue,
            start,
            false,
            paused_at,
            explicit,
            preserve_order,
            None,
            cx,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn start_session_with(
        &mut self,
        queue: Vec<TrackKey>,
        start: usize,
        leads: bool,
        paused_at: Option<f64>,
        explicit: Vec<bool>,
        preserve_order: bool,
        prefetched: Option<Prefetched>,
        cx: &mut Context<Self>,
    ) {
        if queue.is_empty() {
            return;
        }
        let start = start.min(queue.len() - 1);

        // Anything that starts a session of its own replaces the one still being restored.
        if session_restore::press(self.restoring.as_ref(), Press::PlayOther) == Answer::Forget {
            self.restoring = None;
        }

        remember_held(&mut self.heard, self.pool_ids.iter().flatten().copied());
        self.pool_ids = Vec::new();
        self.pool_context = QueueContext::default();
        self.scope = continuation::Scope::default();
        self.unknown_source = None;
        self.placeholders.reset();
        self.continuing = false;
        self.continued_rev = None;
        self.rewinding = false;

        self.in_order = false;
        self.reseeded_at = None;
        self.skip_reseed = SkipReseed::Idle;
        self.anchor.set(None);
        self.song_start = None;
        self.end_session();
        self.queue_session += 1;

        // The newest play wins. An open still running for an older one is dropped when it lands.
        let id = self.next_open_id();
        let mut pending = PendingPlay::new(id, queue, start, explicit, preserve_order, paused_at);
        pending.leads = leads;
        pending.prefetched = prefetched;
        self.pending = Some(pending);
        self.open_pending(cx);
        cx.notify();
    }

    fn next_open_id(&mut self) -> u64 {
        self.open_ids += 1;
        self.open_ids
    }

    fn end_session(&mut self) {
        // The pump stops with the session, so this is the last word on where its track was left.
        self.resume.leave();

        let Some(mut session) = self.session.take() else {
            return;
        };

        // A stop that landed after the last pump would otherwise re-arm the next session.
        self.stop_after = armed_after(self.stop_after, session.shared.take_stop_fired());

        // The next open waits on this off the UI thread, so the device is free when it asks.
        self.released = session.hold.take().map(output::Hold::release);
    }

    /// Starts the open for the pending play, unless one is already running. A healthy open lands
    /// inside the budget and the play goes on in line. A slow one lands through `collect`.
    fn open_pending(&mut self, cx: &mut Context<Self>) {
        self.sweep_stuck(cx);

        let Some(pending) = self.pending.as_mut().filter(|p| !p.parked) else {
            return;
        };

        if pending.limit.is_none() {
            let id = pending.id;
            pending.limit = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(OPEN_LIMIT).await;
                this.update(cx, |this, cx| this.give_up(id, cx)).ok();
            }));
        }

        // One open at a time. With PipeWire every open asks the session bus, and a second ask
        // behind a stuck first one would only stick too.
        if self.opener.is_some() || self.stuck.len() >= STUCK_OPENS {
            return;
        }

        pending.fold_added();
        let id = pending.id;
        let shared = Arc::new(Shared::new(pending.queue.len()));
        shared
            .volume_bits
            .store(self.effective_volume().to_bits(), Ordering::Relaxed);

        let (tx, woke) = async_channel::bounded(1);
        let opening = open_output(
            self.output_request(),
            shared.clone(),
            self.released.take(),
            move || {
                let _ = tx.try_send(());
            },
        );
        let woke = cx.spawn(async move |this, cx| {
            if woke.recv().await.is_ok() {
                this.update(cx, |this, cx| this.collect(id, cx)).ok();
            }
        });
        self.opener = Some(OutputOpen {
            id,
            opening,
            shared,
            since: Instant::now(),
            woke,
        });

        let landed = self
            .opener
            .as_ref()
            .and_then(|open| open.opening.wait(OPEN_BUDGET));
        if let Some(result) = landed {
            self.settle(result, cx);
        }
    }

    fn collect(&mut self, id: u64, cx: &mut Context<Self>) {
        let result = self
            .opener
            .as_ref()
            .filter(|open| open.id == id)
            .and_then(|open| open.opening.take());
        if let Some(result) = result {
            self.sweep_stuck(cx);
            self.settle(result, cx);
            return;
        }

        // A stuck open came back. It frees a slot a waiting play may need.
        self.open_pending(cx);
        cx.notify();
    }

    /// Takes every stuck open that has come back since the last look.
    fn sweep_stuck(&mut self, cx: &mut Context<Self>) {
        let mut at = 0;
        while at < self.stuck.len() {
            let Some(result) = self.stuck[at].opening.take() else {
                at += 1;
                continue;
            };

            let open = self.stuck.remove(at);
            // This can run inside its wake, so it finishes on its own rather than being dropped.
            open.woke.detach();
            self.late(open.id, open.shared, result, cx);
        }
    }

    /// An open left behind at its limit has come back. If the play it was for is still parked
    /// on it, and not long ago, the play goes on after all. Anything else closes the stream.
    fn late(
        &mut self,
        id: u64,
        shared: Arc<Shared>,
        result: Result<output::Opened, String>,
        cx: &mut Context<Self>,
    ) {
        let secs = self
            .pending
            .as_ref()
            .map_or(0, |p| p.asked.elapsed().as_secs());

        match (late_open(self.pending.as_ref(), id, Instant::now()), result) {
            (LateOpen::Land, Ok(opened)) => {
                log::info!("audio output: the open left behind answered after {secs} s, playing");
                if let Some(pending) = self.pending.as_mut() {
                    pending.parked = false;
                }
                self.error = None;
                self.land(shared, opened, cx);
            }

            (LateOpen::Land, Err(e)) => {
                log::warn!("audio output: the open left behind failed after {secs} s: {e}");
                self.park(rox_i18n::t!("player-error-output", reason = e), cx);
            }

            (LateOpen::Close, Ok(opened)) => {
                log::info!("audio output: an open nobody wants any more answered, closing it");
                self.released = Some(opened.hold.release());
            }

            (LateOpen::Close, Err(_)) => {}
        }
    }

    fn settle(&mut self, result: Result<output::Opened, String>, cx: &mut Context<Self>) {
        let Some(open) = self.opener.take() else {
            return;
        };
        // This can run inside that task, so it finishes on its own rather than being dropped.
        open.woke.detach();

        let ours = self
            .pending
            .as_ref()
            .is_some_and(|p| p.id == open.id && !p.parked);
        if !ours {
            // Replaced or stopped while it opened. Its stream closes on its own thread, and the
            // next open waits for that.
            if let Ok(opened) = result {
                log::info!("audio output: an open nobody wants any more landed, closing it");
                self.released = Some(opened.hold.release());
            }
            self.open_pending(cx);
            return;
        }

        log::debug!(
            "audio output: opened in {} ms",
            open.since.elapsed().as_millis()
        );
        match result {
            Ok(opened) => self.land(open.shared, opened, cx),

            Err(e) => {
                log::warn!("audio output: {e}");
                self.park(rox_i18n::t!("player-error-output", reason = e), cx);
            }
        }
    }

    /// The limit for the play `id`. Whatever is still opening has run at least this long and is
    /// left to finish or not on its own thread.
    fn give_up(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(pending) = self.pending.as_mut().filter(|p| p.id == id && !p.parked) else {
            return;
        };

        // This runs inside the limit's own task.
        if let Some(limit) = pending.limit.take() {
            limit.detach();
        }

        let waited = pending.asked.elapsed().as_secs();
        if let Some(open) = self.opener.take() {
            log::warn!("audio output: no answer after {waited} s, leaving that open behind");
            self.stuck.push(open);
        }

        let secs = OPEN_LIMIT.as_secs();
        self.park(rox_i18n::t!("player-error-output-stuck", secs = secs), cx);
    }

    /// Keeps a failed play for status and persistence. A device change, a new play or stop
    /// moves it on.
    fn park(&mut self, error: SharedString, cx: &mut Context<Self>) {
        if let Some(pending) = self.pending.as_mut() {
            pending.parked = true;
            pending.limit = None;
        }

        self.error = Some(error.into());
        cx.notify();
    }

    /// Opens the pending play again with the current output settings.
    fn reopen_pending(&mut self, cx: &mut Context<Self>) {
        let id = self.next_open_id();
        let Some(pending) = self.pending.as_mut() else {
            return;
        };

        pending.id = id;
        pending.asked = Instant::now();
        pending.parked = false;
        pending.limit = None;
        self.error = None;
        self.open_pending(cx);
        cx.notify();
    }

    fn land(&mut self, shared: Arc<Shared>, opened: output::Opened, cx: &mut Context<Self>) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        let paused_at = pending.paused_at();
        let resumes = pending.resumes();
        let PendingPlay {
            queue,
            start,
            leads,
            explicit,
            preserve_order,
            then,
            added,
            prefetched,
            contexts,
            ..
        } = pending;

        let (meta, locators) = match prefetched.filter(|read| read.fits(&queue)) {
            Some(read) => (read.meta, read.locators),
            None => (self.queue_meta_for(&queue), self.locators_for(&queue)),
        };
        let (groups, medleys) = (meta.groups, meta.medleys);
        let (gains, spans) = (meta.gains, meta.spans);
        let prime = paused_at.map(|secs| {
            let offset = spans
                .get(start)
                .copied()
                .flatten()
                .map(|span| span.start_ms as f64 / 1000.0)
                .unwrap_or(0.0);
            (locators[start].clone(), offset + secs.max(0.0))
        });
        self.pool_ids = meta.ids;
        if self.anchor.get().is_none() {
            self.anchor.set(self.pool_ids.get(start).copied().flatten());
        }
        self.pool_context.open(queue.len(), contexts);

        let shuffle = match (preserve_order, self.settings.session.shuffle) {
            (true, _) => None,
            (false, false) => Some(Cmd::SetShuffle(false)),
            (false, true) => Some(self.shuffle_cmd()),
        };
        match Session::start(
            shared,
            opened,
            StartQueue {
                locators,
                start,
                leads,
                explicit,
                groups,
                medleys,
                keep_medleys: self.keep_groupings(),
                gathers: !preserve_order && self.shuffles_medleys(),
                gains,
                spans,
                live_buffer_secs: clamp_live_buffer_secs(self.settings.live_buffer_secs),
                read_ahead: self.settings.read_ahead.mode(),
                opener: crate::openers::current(),
                roots: self.settings.library_roots.clone(),
            },
            queue,
            self.effective_volume(),
            self.settings.session.loop_mode(),
            shuffle,
            self.stop_after,
            paused_at,
            (self.settings.crossfade_secs, self.settings.crossfade_albums),
            (self.speed(), self.settings.speed_keep_pitch, self.pitch()),
            self.settings.replay_gain.rule(),
            self.feed.clone(),
        ) {
            Ok(session) => {
                self.feed.set_sample_rate(session.device_rate);
                let rate = session.device_rate;
                // Ask the next open for the rate this one settled on, exclusive only: a
                // shared mixer rate would open exclusive at the wrong rate first.
                self.follow_rate = (session.negotiated.mode == Mode::Exclusive)
                    .then_some(session.negotiated.sample_rate);
                self.session = Some(session);
                // It opened at the speed a glide was heading for.
                self.glide = None;
                self.error = None;
                self.start_pump(cx);
                if let Some((locator, secs)) = prime {
                    self.prime_feed(locator, secs, rate, cx);
                }

                if !preserve_order
                    && self.settings.session.shuffle
                    && self.shuffle_mode() == ShuffleMode::Similar
                {
                    self.order_tail_by_similarity(1, None, false, cx);
                }

                // Pressed while it waited.
                if resumes {
                    self.send(Cmd::TogglePause);
                }

                if let Then::Splice {
                    at,
                    queued,
                    replaced,
                } = then
                {
                    self.finish_play_at(at, queued, replaced, cx);
                }

                if !added.is_empty() {
                    self.enqueue(added, cx);
                }
            }

            Err(e) => {
                log::warn!("audio output: {e}");
                self.error = Some(rox_i18n::t!("player-error-output", reason = e).into());
            }
        }
        cx.notify();
    }

    /// Quit waits for the stream to close, up to `QUIT_RELEASE`.
    fn close_for_quit(&mut self) {
        self.resume.leave();

        let Some(hold) = self.session.as_mut().and_then(|s| s.hold.take()) else {
            return;
        };

        if !hold.release().wait(Some(QUIT_RELEASE)) {
            log::warn!(
                "audio output: the stream still hadn't closed {} ms into quit",
                QUIT_RELEASE.as_millis()
            );
        }
    }

    /// The user's stop, which also drops a restore still on its way.
    pub fn stop(&mut self, cx: &mut Context<Self>) {
        if session_restore::press(self.restoring.as_ref(), Press::Stop) == Answer::Forget {
            self.restoring = None;
        }
        self.halt(cx);
    }

    fn halt(&mut self, cx: &mut Context<Self>) {
        self.end_session();
        // Stop drops a waiting or parked play, queue and all.
        self.pending = None;
        self.queue_undo.borrow_mut().clear();
        self.pump = None;
        self.error = None;
        self.ab_pending_a = None;

        self.sleep = None;
        cx.notify();
    }

    fn start_pump(&mut self, cx: &mut Context<Self>) {
        let mut seen = self.pump_key(self.playing_entry());
        let mut seen_pos = self.paused_key();
        let Some(stirs) = self.session.as_ref().map(|session| session.stirs.1.clone()) else {
            return;
        };

        self.pump = Some(cx.spawn(async move |this, cx| {
            let mut pace = Pace::default();
            let mut rests = false;

            loop {
                let stirred = if rests {
                    let look = cx.background_executor().timer(PUMP_REST);
                    let mut stir = std::pin::pin!(stirs.recv());
                    matches!(select(look, stir.as_mut()).await, Either::Right(_))
                } else {
                    cx.background_executor().timer(PUMP_INTERVAL).await;
                    stirs.try_recv().is_ok()
                };

                let busy = this.update(cx, |this, cx| {
                    this.session.as_ref()?;

                    if this
                        .session
                        .as_ref()
                        .is_some_and(|s| s.shared.device_lost())
                    {
                        return this.reopen_device(cx).then_some(true);
                    }

                    if this.follow_source_rate(cx) {
                        return None;
                    }
                    let entry = this.playing_entry();
                    let heard = entry.map(|id| this.entry_ref(id));
                    this.feed.set_track(this.tracks_heard.note(heard));
                    this.tick_sleep(cx);

                    this.continue_if_dry(cx);

                    this.reseed_on_boundary(cx);
                    this.track_song_start();
                    this.track_resume();
                    this.take_refusal(cx);
                    this.pass_refusal(cx);
                    this.take_failure(cx);
                    this.take_stop_fired(cx);
                    this.swap_moved_audible(cx);
                    let key = this.pump_key(entry);
                    let playing = key.view.playing;

                    let pos = if playing { None } else { this.paused_key() };
                    let wake = pump_wake(key != seen, playing, pos != seen_pos);
                    match wake {
                        Wake::Player => cx.notify(),
                        Wake::Clock => this.clock.update(cx, |_, cx| cx.notify()),
                        Wake::Nobody => {}
                    }

                    // An open can outlast the settling, on a server or a disk that spins up.
                    let busy = wake != Wake::Nobody
                        || key.opening.is_some()
                        || this
                            .session
                            .as_ref()
                            .is_some_and(|s| s.shared.wants_output());
                    seen = key;
                    seen_pos = pos;
                    Some(busy)
                });

                let Ok(Some(busy)) = busy else {
                    break;
                };
                rests = pace.rests(busy || stirred, PUMP_SETTLE);
            }
        }));
    }

    /// Keeps a long track's point while it plays, and moves one that just started to the point
    /// it was left at.
    fn track_resume(&mut self) {
        let min_minutes = declared::RESUME_LONG_TRACKS
            .now()
            .then(|| declared::RESUME_MIN_MINUTES.now());
        let Some(session) = self.session.as_ref() else {
            self.resume.leave();
            return;
        };

        let position = session.shared.position(session.device_rate);
        let at = position.map(|(idx, secs)| resume::At {
            session: self.queue_session,
            idx,
            secs,
        });
        let pool_ids = &self.pool_ids;
        let facts = || {
            let idx = position.map_or(0, |(idx, _)| idx);
            let tracks = session.shared.tracks.lock().unwrap();
            resume::Facts {
                track_id: pool_ids.get(idx).copied().flatten(),
                duration_secs: tracks
                    .get(idx)
                    .and_then(|track| track.as_ref())
                    .and_then(|track| track.duration_secs),
                live: session.live.get(idx).copied().unwrap_or(false),
            }
        };

        if let Some(secs) = self.resume.tick(at, min_minutes, facts) {
            self.seek_to(secs);
        }
    }

    fn track_song_start(&mut self) {
        let Some(session) = self.session.as_ref() else {
            self.song_start = None;
            return;
        };

        let audible = session
            .shared
            .position(session.device_rate)
            .filter(|(track, _)| session.live.get(*track).copied().unwrap_or(false));
        let Some((idx, secs)) = audible else {
            self.song_start = None;
            return;
        };

        let rev = session.shared.title_rev();
        if self
            .song_start
            .as_ref()
            .is_some_and(|start| start.idx == idx && start.rev == rev)
        {
            return;
        }

        let Some(title) = session.shared.live_title(idx) else {
            self.song_start = None;
            return;
        };

        if starts_new_song(self.song_start.as_ref(), idx, &title) {
            let from_start = self.song_start.is_some();
            self.song_start = Some(SongStart {
                idx,
                rev,
                title,
                at_secs: secs,
                from_start,
            });
        } else if let Some(start) = self.song_start.as_mut() {
            start.rev = rev;
        }
    }

    /// Keep it out of the engine: firing there would put the audio thread inside
    /// the library stores.
    fn continue_if_dry(&mut self, cx: &mut Context<Self>) {
        self.request_continuation(false, cx);
    }

    fn request_continuation(&mut self, force: bool, cx: &mut Context<Self>) {
        let mode = self.settings.session.continuation;
        if mode == continuation::Mode::Off || self.continuing {
            return;
        }
        if !continuation_wanted(self.transport_playing(), self.stop_after) {
            return;
        }
        let Some(session) = self.session.as_ref() else {
            return;
        };
        let rev = session.shared.queue_rev();
        if !force && self.continued_rev == Some(rev) {
            return;
        }

        if !force && !self.running_dry() {
            return;
        }
        let anchor = self.anchor.get();
        let mut seed = continuation::Seed {
            track: self.audible_track(),
            scope: self.scope.clone(),
            recent: self.pool_ids.iter().flatten().copied().collect(),
            count: continuation::BATCH,
            model: crate::acoustic::acoustic_source().id().to_string(),
        };

        let order = self.queue_order();
        let medleys = self.keep_groupings()
            && !matches!(seed.scope, continuation::Scope::Provided(_))
            && (mode == continuation::Mode::Weighted
                || matches!(
                    order,
                    continuation::Order::Random | continuation::Order::Similar
                ));
        self.continuing = true;
        self.continued_rev = Some(rev);
        cx.notify();
        let db_path = rox_core::settings::data_dir().join("library.db");
        cx.spawn(async move |this, cx| {
            let provided = matches!(seed.scope, continuation::Scope::Provided(_));
            let picks = cx
                .background_executor()
                .spawn(async move {
                    let conn = store::open(&db_path).ok()?;
                    if order == continuation::Order::Similar {
                        seed.track = similar_seed(&conn, anchor, seed.track, &seed.model);
                    }

                    let mut picks = continuation::draw(mode, order, &conn, &seed);
                    if order == continuation::Order::Random {
                        shuffle_slice(&mut picks);
                    }

                    Some(match medleys {
                        true => continuation::keep_medleys(&conn, &seed, &picks),
                        false => picks,
                    })
                })
                .await
                .unwrap_or_default();

            if provided && !picks.is_empty() {
                cx.update(crate::plugins::reload_library).ok();
            }
            this.update(cx, |this, cx| {
                this.continuing = false;
                this.land_continuation(mode, order, force, picks, cx);
                if force {
                    this.continued_rev = None;
                }
                cx.notify();

                if order != continuation::Order::Similar && this.similar_order() {
                    this.request_continuation(true, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Never start a successor session: the gapless boundary holds because these
    /// are more entries in the append-only pool.
    fn land_continuation(
        &mut self,
        mode: continuation::Mode,
        order: continuation::Order,
        force: bool,
        picks: Vec<Pick>,
        cx: &mut Context<Self>,
    ) {
        if mode != self.settings.session.continuation
            || order != self.queue_order()
            || self.continued_rev.is_none()
            || self.session.is_none()
        {
            return;
        }

        if !continuation_wanted(self.transport_playing(), self.stop_after)
            || (!force && !self.running_dry())
        {
            return;
        }
        if picks.is_empty() {
            log::info!("continuation: {} had nothing left", mode.label());
            return;
        }
        let resolved = self.resolve_picks(&picks);
        if resolved.is_empty() {
            return;
        }

        let (keys, groups): (Vec<TrackKey>, Vec<Option<u64>>) = resolved.into_iter().unzip();

        let ids = self.splice(None, keys, Some(groups), false, false, None, false, cx);
        self.tag_refill(&ids);

        if self.similar_order() {
            self.order_tail_by_similarity(1, None, false, cx);
        }
    }

    fn tag_refill(&mut self, ids: &[u64]) {
        for &id in ids {
            let from = EntryFrom {
                refill: true,
                ..EntryFrom::default()
            };
            self.pool_context.tag(id as usize, from);
        }
    }

    fn reseed_on_boundary(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.as_ref() else {
            return;
        };
        let Some((audible, _)) = session.shared.position(session.device_rate) else {
            return;
        };
        let last = self.reseeded_at.replace(audible);
        if last == Some(audible) {
            return;
        }

        let (claim, skipped) = self.skip_reseed.spend();
        self.skip_reseed = claim;

        let anchored = self.anchor.get().is_some();
        if !anchored {
            self.anchor.set(self.audible_track());
        }

        if reseed_at_boundary(self.similar_order(), anchored, skipped, audible, last) {
            self.order_tail_by_similarity(1, None, false, cx);
        }
    }

    fn audible_track(&self) -> Option<i64> {
        let session = self.session.as_ref()?;
        let (audible, _) = session.shared.position(session.device_rate)?;
        self.pool_ids.get(audible).copied().flatten()
    }

    fn running_dry(&self) -> bool {
        let Some(session) = self.session.as_ref() else {
            return false;
        };
        let audible = session.shared.position(session.device_rate).map(|(t, _)| t);
        let Some((_, upcoming)) = session.shared.upcoming_from(audible) else {
            return false;
        };
        queue_running_dry(upcoming, self.settings.session.loop_mode())
    }

    fn similar_order(&self) -> bool {
        !self.in_order
            && self.settings.session.shuffle
            && self.shuffle_mode() == ShuffleMode::Similar
    }

    /// What happens once everything in the queue has played.
    pub fn at_the_end(&self) -> AtTheEnd {
        match self.settings.session.loop_mode() {
            LoopMode::One => return AtTheEnd::RepeatsTrack,
            LoopMode::All => return AtTheEnd::Repeats,
            LoopMode::Off => {}
        }

        let mode = self.settings.session.continuation;
        if mode == continuation::Mode::Off {
            return AtTheEnd::Stops;
        }
        if self.continuing {
            return AtTheEnd::Drawing;
        }

        let order = self.queue_order();
        AtTheEnd::Refills(match (&self.scope, mode, order) {
            (continuation::Scope::Provided(_), ..) => Refill::Source,
            (_, _, continuation::Order::Similar) => Refill::Similar,
            (_, continuation::Mode::Weighted, _) => Refill::Unplayed,
            (_, _, continuation::Order::Random) => Refill::Random,
            (_, _, continuation::Order::Albums) => Refill::Albums,
            (_, _, continuation::Order::Browse) => Refill::List,
        })
    }

    fn queue_order(&self) -> continuation::Order {
        if !self.settings.session.shuffle {
            return continuation::Order::Browse;
        }

        match self.shuffle_mode() {
            ShuffleMode::Similar => continuation::Order::Similar,
            ShuffleMode::Albums => continuation::Order::Albums,
            ShuffleMode::Random => continuation::Order::Random,
        }
    }

    fn resolve_picks(&mut self, picks: &[Pick]) -> Vec<(TrackKey, Option<u64>)> {
        let Some(conn) = self.meta_conn() else {
            return Vec::new();
        };
        picks
            .iter()
            .filter_map(|pick| {
                let key = store::key_for_id(conn, pick.id).ok().flatten()?;
                Some((key, pick.group))
            })
            .collect()
    }

    pub fn continuation_mode(&self) -> continuation::Mode {
        self.settings.session.continuation
    }

    pub fn set_continuation_mode(&mut self, mode: continuation::Mode, cx: &mut Context<Self>) {
        if self.settings.session.continuation == mode {
            return;
        }
        self.settings.session.continuation = mode;
        if mode != continuation::Mode::Off {
            self.last_continuation = mode;
        }
        self.continued_rev = None;
        update_settings(move |s| s.session.continuation = mode);
        cx.notify();
    }

    pub fn toggle_continuation(&mut self, cx: &mut Context<Self>) {
        let mode = match self.settings.session.continuation {
            continuation::Mode::Off => self.last_continuation,
            _ => continuation::Mode::Off,
        };
        self.set_continuation_mode(mode, cx);
    }

    pub fn set_scope(&mut self, scope: continuation::Scope) {
        self.scope = scope;
    }

    pub fn set_unknown_source(&mut self, source: Option<String>) {
        self.unknown_source = source;
    }

    /// Files the entries the latest play opened with under `context`. Called after the play,
    /// never before, the way `set_scope` is: starting a session clears every entry's context.
    pub fn set_context(&mut self, context: ListenContext) {
        for from in self.head_mut() {
            from.heard = context.clone();
        }
    }

    /// As [`Self::set_context`], for a play drawn from several playlists: one context per
    /// entry, in the order they were played.
    pub fn set_contexts(&mut self, contexts: Vec<ListenContext>) {
        for (from, context) in self.head_mut().iter_mut().zip(contexts) {
            from.heard = context;
        }
    }

    /// Names what the latest play was of, for the Queue panel's heading over what plays next.
    /// Called after the play, as `set_context` is.
    pub fn set_played_from(&mut self, name: impl Into<SharedString>) {
        let name: SharedString = name.into();
        if name.is_empty() {
            return;
        }

        for from in self.head_mut() {
            from.name = Some(name.clone());
        }
    }

    /// The tags of the entries the session opened with, whether the open has landed or is still
    /// on its way.
    fn head_mut(&mut self) -> &mut [EntryFrom] {
        match (&self.session, self.pending.as_mut()) {
            (None, Some(pending)) => {
                pending
                    .contexts
                    .resize(pending.queue.len(), EntryFrom::default());
                &mut pending.contexts
            }

            _ => self.pool_context.head_mut(),
        }
    }

    /// One tag each by pool index.
    fn tag_head(&mut self, tags: Vec<EntryFrom>) {
        for (slot, from) in self.head_mut().iter_mut().zip(tags) {
            *slot = from;
        }
    }

    /// What the entry at pool index `idx` was queued from.
    pub fn entry_from(&self, idx: usize) -> EntryFrom {
        self.pool_context.of(idx)
    }

    pub fn station(&self) -> Option<String> {
        match &self.scope {
            continuation::Scope::Provided(provided) => provided.saved(),
            _ => None,
        }
    }

    pub fn restore_station(&mut self, saved: &str, cx: &App) {
        if let Some(scope) = crate::plugins::station_from(saved, cx) {
            self.scope = scope;
        }
    }

    fn draw_seen(&self) -> HashSet<i64> {
        self.pool_ids
            .iter()
            .flatten()
            .copied()
            .chain(self.heard.iter().copied())
            .collect()
    }

    pub fn play_random(&mut self, library: &Entity<Library>, cx: &mut Context<Self>) {
        let scope = self.scope.clone();
        let seen = self.draw_seen();
        let drawn = {
            let library = library.read(cx);

            let all: Vec<i64> = library
                .projection()
                .map(|p| {
                    library
                        .order()
                        .iter()
                        .map(|&row| p.db_id[row as usize])
                        .collect()
                })
                .unwrap_or_default();

            draw_run(library, random_pool(&scope, &all), &seen)
                .or_else(|| draw_run(library, &all, &seen))
        };
        let Some((keys, start)) = drawn else { return };
        self.play_at(keys, start, cx);

        self.scope = scope;
    }

    pub fn play_similar_to(
        &mut self,
        seed: i64,
        library: &Entity<Library>,
        cx: &mut Context<Self>,
    ) {
        let db_path = rox_core::settings::data_dir().join("library.db");
        let model = crate::acoustic::acoustic_source().id().to_string();

        let seen = self.draw_seen();
        let library = library.clone();
        cx.spawn(async move |this, cx| {
            let drawn = cx
                .background_executor()
                .spawn(async move {
                    let conn = store::open(&db_path).ok()?;
                    let near =
                        embeddings::nearest_ranked(&conn, seed, &model, SIMILAR_POOL).ok()?;
                    let near = one_per_song(&conn, seed, &seen, &near);
                    let band = fresh_band(&near, &seen);
                    if band.is_empty() {
                        return None;
                    }
                    Some(band[random_index(band.len())])
                })
                .await;
            let Some(id) = drawn else {
                log::info!("play similar: nothing analyzed to draw from");
                return;
            };
            this.update(cx, |this, cx| {
                let Ok(keys) = library.read(cx).keys_for(&[id]) else {
                    return;
                };
                this.play(keys, cx);

                this.shuffle_in_mode(ShuffleMode::Similar, cx);
                // What plays is one of its neighbours. The pick is what was asked about.
                this.anchor.set(Some(seed));
            })
            .ok();
        })
        .detach();
    }

    pub fn play_similar(&mut self, library: &Entity<Library>, cx: &mut Context<Self>) {
        let Some(seed) = self
            .now_playing()
            .and_then(|now| library.read(cx).id_for_key(&now.key))
        else {
            return;
        };
        self.play_similar_to(seed, library, cx);
    }

    fn rebuild_session(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(session) = self.session.as_ref() else {
            // An output setting changed with no session: a waiting or parked play tries the new
            // settings.
            self.reopen_pending(cx);
            return false;
        };
        let was_playing = session.shared.playing.load(Ordering::Relaxed);
        let Some((entries, cursor, position_secs)) = self.queue_state() else {
            return false;
        };
        let mut keys = Vec::with_capacity(entries.len());
        let mut explicit = Vec::with_capacity(entries.len());
        let mut contexts = Vec::with_capacity(entries.len());
        for (key, by_hand, context, _) in entries {
            keys.push(key);
            explicit.push(by_hand);
            contexts.push(context);
        }
        let renumbered: Vec<EntryRef> = session
            .shared
            .queue_snapshot()
            .entries
            .iter()
            .map(|e| self.entry_ref(e.id))
            .collect();

        let scope = self.scope.clone();
        let anchor = self.anchor.get();
        let unknown_source = self.unknown_source.take();
        let adopting = std::mem::take(&mut self.placeholders.adopting);
        self.start_session(keys, cursor, Some(position_secs), explicit, true, cx);
        self.scope = scope;
        if anchor.is_some() {
            self.anchor.set(anchor);
        }
        self.unknown_source = unknown_source;
        self.placeholders.adopting = adopting;
        self.tag_head(contexts);

        let remap = renumbered
            .into_iter()
            .enumerate()
            .map(|(id, was)| (was, self.entry_ref(id as u64)))
            .collect();
        self.remap_queue_steps(&remap);
        self.tracks_heard.remap(&remap);

        if was_playing {
            if self.session.is_some() {
                self.send(Cmd::TogglePause);
            } else if let Some(pending) = self.pending.as_ref() {
                pending.set_resume(true);
            }
        }
        true
    }

    fn reopen_device(&mut self, cx: &mut Context<Self>) -> bool {
        if self.session.is_none() {
            return false;
        }

        self.swap_output(cx);
        true
    }

    /// Reopens a lost device under the running engine. Healthy, it lands inside the budget. If it
    /// doesn't, the session plays into the ring until the swap lands or gives up.
    fn swap_output(&mut self, cx: &mut Context<Self>) {
        if self.swapping.is_some() {
            return;
        }

        let request = self.output_request();
        let id = self.next_open_id();
        let Some(session) = self.session.as_mut() else {
            return;
        };

        session.shared.device_lost.store(false, Ordering::Release);

        let after = session.hold.take().map(output::Hold::release);
        let shared = session.shared.clone();
        let (tx, woke) = async_channel::bounded(1);
        let opening = output::open_owned(request, shared.clone(), after, move || {
            let _ = tx.try_send(());
        });
        let woke = cx.spawn(async move |this, cx| {
            if woke.recv().await.is_ok() {
                this.update(cx, |this, cx| this.collect_swap(id, cx)).ok();
            }
        });
        self.swap_limit = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(OPEN_LIMIT).await;
            this.update(cx, |this, cx| this.give_up_swap(id, cx)).ok();
        }));
        self.swapping = Some(OutputOpen {
            id,
            opening,
            shared,
            since: Instant::now(),
            woke,
        });

        let landed = self
            .swapping
            .as_ref()
            .and_then(|open| open.opening.wait(OPEN_BUDGET));
        if let Some(result) = landed {
            self.settle_swap(result, cx);
        }
    }

    fn collect_swap(&mut self, id: u64, cx: &mut Context<Self>) {
        let result = self
            .swapping
            .as_ref()
            .filter(|open| open.id == id)
            .and_then(|open| open.opening.take());
        if let Some(result) = result {
            self.settle_swap(result, cx);
            return;
        }

        // A reopen left behind came back. It frees a slot a waiting play may need.
        self.open_pending(cx);
        cx.notify();
    }

    fn settle_swap(&mut self, result: Result<output::Opened, String>, cx: &mut Context<Self>) {
        let Some(open) = self.swapping.take() else {
            return;
        };
        open.woke.detach();
        self.swap_limit = None;

        // The session it was for may have been stopped or replaced while it opened.
        let current = self
            .session
            .as_ref()
            .is_some_and(|s| Arc::ptr_eq(&s.shared, &open.shared));
        if !current {
            if let Ok(out) = result {
                self.released = Some(out.hold.release());
            }
            return;
        }

        let out = match result {
            Ok(out) => out,
            Err(e) => {
                log::warn!("audio output: reopen after device loss failed: {e}");
                self.rebuild_after_loss(cx);

                return;
            }
        };

        let Some(session) = self.session.as_mut() else {
            return;
        };
        if out.sample_rate != session.device_rate {
            log::info!(
                "audio output came back at {} Hz, was {}; rebuilding the session",
                out.sample_rate,
                session.device_rate
            );
            self.released = Some(out.hold.release());
            self.rebuild_after_loss(cx);

            return;
        }

        log::info!(
            "audio output reopened on {}, keeping the engine",
            out.negotiated.device
        );
        session.negotiated = out.negotiated;
        session.tap = Tap::start(out.tap, self.feed.clone());
        session.hold = Some(out.hold);

        session.post(Cmd::SwapOutput(out.producer));
        self.error = None;
        cx.notify();
    }

    fn give_up_swap(&mut self, id: u64, cx: &mut Context<Self>) {
        if self.swapping.as_ref().is_none_or(|open| open.id != id) {
            return;
        }

        // This runs inside the limit's own task.
        if let Some(limit) = self.swap_limit.take() {
            limit.detach();
        }

        if let Some(open) = self.swapping.take() {
            log::warn!("audio output: reopen after device loss didn't answer, leaving it behind");
            self.stuck.push(open);
        }
        self.rebuild_after_loss(cx);
    }

    /// The engine can't keep going on what came back, so the session starts over on the output
    /// as it is now. With no queue to start, playback stops.
    fn rebuild_after_loss(&mut self, cx: &mut Context<Self>) {
        if self.rebuild_session(cx) {
            return;
        }

        self.halt(cx);
        self.error = Some(rox_i18n::t!("player-error-device-lost").into());
        cx.notify();
    }

    fn follow_source_rate(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(session) = self.session.as_ref() else {
            return false;
        };
        if session.negotiated.mode != Mode::Exclusive {
            return false;
        }
        if self.settings.output.rate.is_some() {
            return false;
        }
        let Some(rate) = self.source_rate() else {
            return false;
        };
        if rate == session.device_rate || self.refused_rates.contains(&rate) {
            return false;
        }
        self.follow_rate = Some(rate);
        if !self.rebuild_session(cx) {
            return false;
        }

        if self.negotiated().is_some_and(|n| n.sample_rate != rate) {
            self.refused_rates.push(rate);
        }
        true
    }

    fn source_rate(&self) -> Option<u32> {
        let session = self.session.as_ref()?;
        let (track, _) = session.shared.position(session.device_rate)?;
        let tracks = session.shared.tracks.lock().unwrap();
        tracks
            .get(track)
            .and_then(|t| t.as_ref())
            .map(|t| t.sample_rate)
    }

    fn negotiated(&self) -> Option<&Negotiated> {
        self.session.as_ref().map(|s| &s.negotiated)
    }

    fn output_request(&self) -> Request {
        let output = &self.settings.output;
        let exclusive = output.exclusive;
        Request {
            mode: if exclusive {
                Mode::Exclusive
            } else {
                Mode::Shared
            },
            device: if exclusive {
                output.exclusive_device.clone()
            } else {
                output.device.clone()
            },
            rate: output.rate.or(self.follow_rate),
            format: output.format.clone(),
            period_ms: output.period_ms,
        }
    }

    pub fn output_status(&self) -> Option<OutputStatus> {
        Some(OutputStatus {
            negotiated: self.negotiated()?.clone(),
            source_rate: self.source_rate(),
            leveling_db: self.leveling_db(),
        })
    }

    pub fn fault_output(&self) -> bool {
        let Some(session) = self.session.as_ref() else {
            return false;
        };
        session.shared.device_lost.store(true, Ordering::Release);

        true
    }

    fn leveling_db(&self) -> Option<f32> {
        let session = self.session.as_ref()?;
        let (track, _) = session.shared.position(session.device_rate)?;
        let rg = session.gains.get(track).copied().unwrap_or_default();
        let factor = self.settings.replay_gain.rule().factor(rg);
        (factor != 1.0).then(|| 20.0 * factor.log10())
    }

    pub fn eq_response_db(&self, hz: f32) -> f32 {
        let rate = self
            .session
            .as_ref()
            .map(|session| session.device_rate)
            .unwrap_or(48_000);
        eq_params().response_db(hz, rate)
    }

    pub fn crossfade_secs(&self) -> f32 {
        self.settings.crossfade_secs
    }

    pub fn crossfade_albums(&self) -> bool {
        self.settings.crossfade_albums
    }

    pub fn set_crossfade_secs(&mut self, secs: f32, cx: &mut Context<Self>) {
        let secs = secs.clamp(0.0, engine::CROSSFADE_MAX_SECS);
        if self.settings.crossfade_secs == secs {
            return;
        }
        self.settings.crossfade_secs = secs;

        if secs > 0.0 {
            self.settings.crossfade_restore_secs = secs;
        }
        self.send_crossfade();

        self.persist_playback_soon(cx);
        cx.notify();
    }

    pub fn toggle_crossfade(&mut self, cx: &mut Context<Self>) {
        let secs = if self.settings.crossfade_secs > 0.0 {
            0.0
        } else {
            self.crossfade_restore_secs()
        };
        self.set_crossfade_secs(secs, cx);
    }

    pub fn crossfade_restore_secs(&self) -> f32 {
        let secs = self.settings.crossfade_restore_secs;
        if secs > 0.0 {
            secs
        } else {
            rox_core::settings::DEFAULT_CROSSFADE_SECS
        }
    }

    /// How fast the queue plays, pitch following it. A station plays at 1 whatever this says.
    pub fn speed(&self) -> f32 {
        pace::clamp_speed(f64::from(self.settings.speed)) as f32
    }

    /// The speed of what's coming out of the speakers. It trails a change of [`Self::speed`] by
    /// what was already buffered, and on a station it stays 1.
    pub fn heard_speed(&self) -> f64 {
        self.session
            .as_ref()
            .map_or(1.0, |session| session.shared.speed())
    }

    /// Takes the playing record in hand. From here it plays where [`Self::scratch_turn`] puts
    /// it, backwards included, until [`Self::scratch_let_go`]. False with nothing loaded.
    pub fn scratch_take(&self) -> bool {
        let Some((session, scratch)) = self.session.as_ref().zip(self.scratch()) else {
            return false;
        };

        scratch.take();
        session.shared.rouse();
        self.send(Cmd::Scratch);
        true
    }

    /// How far the record has turned since it was taken, in seconds of playing, and how fast
    /// it's turning, as a multiple of playing speed. Said every frame it's held.
    pub fn scratch_turn(&self, secs: f64, speed: f64) {
        let Some((session, scratch)) = self.session.as_ref().zip(self.scratch()) else {
            return;
        };
        scratch.turn(secs * f64::from(session.device_rate), speed);
        session.stir();
    }

    /// Lets the record go. It finds the player's speed and carries on from where it was left.
    pub fn scratch_let_go(&self) {
        if let Some((session, scratch)) = self.session.as_ref().zip(self.scratch()) {
            scratch.let_go();
            session.stir();
        }
    }

    fn scratch(&self) -> Option<&Scratch> {
        self.session.as_ref()?.shared.scratch.get()
    }

    pub fn set_speed(&mut self, speed: f32, cx: &mut Context<Self>) {
        let speed = pace::clamp_speed(f64::from(speed)) as f32;
        let gliding = self.glide.take().is_some();
        if self.settings.speed == speed && !gliding {
            return;
        }

        self.send(Cmd::SetSpeed(f64::from(speed)));
        self.keep_speed(speed, cx);
    }

    /// As [`Self::set_speed`], reached in small steps. [`Self::speed`] and the saved setting are
    /// the new speed from the start, so nothing ever reads or keeps one from the middle.
    pub fn glide_speed(&mut self, speed: f32, cx: &mut Context<Self>) {
        let speed = pace::clamp_speed(f64::from(speed)) as f32;
        if self.settings.speed == speed {
            return;
        }

        if !self.is_playing() {
            self.set_speed(speed, cx);
            return;
        }

        let from = self.glide.as_ref().map_or(self.speed(), |glide| glide.at);
        let steps = cx.spawn(async move |this, cx| {
            for step in pace::glide(f64::from(from), f64::from(speed)) {
                cx.background_executor().timer(GLIDE_EVERY).await;

                let stepped = this.update(cx, |this, _| {
                    this.send(Cmd::SetSpeed(step));
                    if let Some(glide) = this.glide.as_mut() {
                        glide.at = step as f32;
                    }
                });
                if stepped.is_err() {
                    return;
                }
            }

            this.update(cx, |this, cx| {
                this.glide = None;
                cx.notify();
            })
            .ok();
        });

        self.glide = Some(Glide {
            at: from,
            _steps: steps,
        });
        self.keep_speed(speed, cx);
    }

    /// Whether the speed is still on its way to [`Self::speed`].
    pub fn gliding(&self) -> bool {
        self.glide.is_some()
    }

    /// The settings file as just read, after any hand edit in it was applied here.
    pub fn took_file(&mut self, file: &Settings) {
        self.on_file.took(file);
    }

    fn keep_speed(&mut self, speed: f32, cx: &mut Context<Self>) {
        self.settings.speed = speed;
        if speed != 1.0 {
            self.settings.speed_restore = speed;
        }

        self.persist_playback_soon(cx);
        cx.notify();
    }

    /// Moves the speed by a number of steps, stopping at either end of the range.
    pub fn step_speed(&mut self, steps: f64, cx: &mut Context<Self>) {
        self.set_speed(pace::step_speed(f64::from(self.speed()), steps) as f32, cx);
    }

    pub fn toggle_speed(&mut self, cx: &mut Context<Self>) {
        let speed = match self.speed() == 1.0 {
            true => self.speed_restore(),
            false => 1.0,
        };
        self.set_speed(speed, cx);
    }

    /// The speed a toggle away from 1 goes back to.
    pub fn speed_restore(&self) -> f32 {
        let speed = pace::clamp_speed(f64::from(self.settings.speed_restore)) as f32;
        match speed == 1.0 {
            true => rox_core::settings::DEFAULT_SPEED_RESTORE,
            false => speed,
        }
    }

    pub fn keep_pitch(&self) -> bool {
        self.settings.speed_keep_pitch
    }

    pub fn set_keep_pitch(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.settings.speed_keep_pitch == on {
            return;
        }
        self.settings.speed_keep_pitch = on;
        self.send(Cmd::SetKeepPitch(on));
        update_settings(move |s| s.speed_keep_pitch = on);
        cx.notify();
    }

    /// How far the pitch is shifted, in semitones. With Keep Pitch on it's the whole change,
    /// and with it off it adds to the one the speed makes.
    pub fn pitch(&self) -> f32 {
        pace::clamp_pitch(f64::from(self.settings.pitch)) as f32
    }

    pub fn set_pitch(&mut self, semitones: f32, cx: &mut Context<Self>) {
        let semitones = pace::clamp_pitch(f64::from(semitones)) as f32;
        if self.settings.pitch == semitones {
            return;
        }

        self.settings.pitch = semitones;
        self.send(Cmd::SetPitch(f64::from(semitones)));
        self.persist_playback_soon(cx);
        cx.notify();
    }

    /// Moves the shift by a number of semitones, stopping at either end of the range.
    pub fn step_pitch(&mut self, steps: f64, cx: &mut Context<Self>) {
        self.set_pitch(pace::step_pitch(f64::from(self.pitch()), steps) as f32, cx);
    }

    pub fn set_crossfade_albums(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.settings.crossfade_albums == on {
            return;
        }
        self.settings.crossfade_albums = on;
        self.send_crossfade();
        update_settings(move |s| s.crossfade_albums = on);
        cx.notify();
    }

    pub fn live_buffer_secs(&self) -> u32 {
        clamp_live_buffer_secs(self.settings.live_buffer_secs)
    }

    pub fn set_live_buffer_secs(&mut self, secs: u32, cx: &mut Context<Self>) {
        let secs = clamp_live_buffer_secs(secs);
        if self.settings.live_buffer_secs == secs {
            return;
        }
        self.settings.live_buffer_secs = secs;
        self.send(Cmd::SetLiveBuffer(secs));
        crate::capture::follow_live_buffer(secs);
        self.persist_playback_soon(cx);
        cx.notify();
    }

    pub fn read_ahead(&self) -> ReadAheadSetting {
        self.settings.read_ahead
    }

    /// Takes effect from the next track opened; the playing one keeps how it was read.
    pub fn set_read_ahead(&mut self, mode: ReadAheadSetting, cx: &mut Context<Self>) {
        if self.settings.read_ahead == mode {
            return;
        }

        self.settings.read_ahead = mode;
        self.send(Cmd::SetReadAhead(mode.mode()));
        self.persist_playback_soon(cx);
        cx.notify();
    }

    /// The library's folders as they stand, so the engine can tell a missing file from a
    /// missing drive.
    pub fn set_library_roots(&mut self, roots: Vec<PathBuf>) {
        if self.settings.library_roots == roots {
            return;
        }

        self.settings.library_roots = roots.clone();
        self.send(Cmd::SetRoots(roots));
    }

    /// Opens the track playback stopped on again, if it is still stopped there.
    pub fn retry(&self) {
        self.send(Cmd::Retry);
    }

    pub fn live_bytes_per_sec(&self) -> Option<f64> {
        let session = self.session.as_ref()?;
        let (track, _) = session.shared.position(session.device_rate)?;

        Some(session.shared.shift(track)?.bytes_per_sec)
    }

    pub fn replay_gain(&self) -> ReplayGainSettings {
        self.settings.replay_gain
    }

    pub fn set_replay_gain_mode(&mut self, mode: GainModeSetting, cx: &mut Context<Self>) {
        if self.settings.replay_gain.mode == mode {
            return;
        }
        self.settings.replay_gain.mode = mode;
        self.send_gain_rule();
        update_settings(move |s| s.replay_gain.mode = mode);

        rox_core::settings::set_gain_mode(mode, cx);
        cx.notify();
    }

    pub fn set_replay_gain_preamp(&mut self, db: f32, cx: &mut Context<Self>) {
        if self.settings.replay_gain.preamp_db == db {
            return;
        }
        self.settings.replay_gain.preamp_db = db;
        self.send_gain_rule();
        self.persist_playback_soon(cx);
        cx.notify();
    }

    pub fn set_replay_gain_fallback(&mut self, db: f32, cx: &mut Context<Self>) {
        if self.settings.replay_gain.fallback_db == db {
            return;
        }
        self.settings.replay_gain.fallback_db = db;
        self.send_gain_rule();
        self.persist_playback_soon(cx);
        cx.notify();
    }

    /// The player flushes `replay_gain` whole, so a value written around it gets
    /// clobbered.
    pub fn set_replay_gain_save(&mut self, save: ReplayGainSave, cx: &mut Context<Self>) {
        if self.settings.replay_gain.save == save {
            return;
        }
        self.settings.replay_gain.save = save;
        update_settings(move |s| s.replay_gain.save = save);
        cx.notify();
    }

    pub fn set_replay_gain_auto(&mut self, auto: bool, cx: &mut Context<Self>) {
        if self.settings.replay_gain.auto == auto {
            return;
        }
        self.settings.replay_gain.auto = auto;
        update_settings(move |s| s.replay_gain.auto = auto);
        cx.notify();
    }

    fn send_gain_rule(&self) {
        self.send(Cmd::SetGainRule(self.settings.replay_gain.rule()));
    }

    fn send_crossfade(&self) {
        self.send(Cmd::SetCrossfade {
            secs: self.settings.crossfade_secs,
            albums: self.settings.crossfade_albums,
        });
    }

    pub fn crossfade(&self) -> Option<FadeView> {
        let (progress, back) = self.session.as_ref()?.shared.crossfade()?;
        Some(FadeView {
            step: (progress.clamp(0.0, 1.0) * FADE_STEPS as f32) as u8,
            back,
        })
    }

    pub fn exclusive_output(&self) -> bool {
        self.settings.output.exclusive
    }

    pub fn output_device(&self) -> Option<&str> {
        let output = &self.settings.output;
        if output.exclusive {
            output.exclusive_device.as_deref()
        } else {
            output.device.as_deref()
        }
    }

    pub fn set_exclusive_output(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.settings.output.exclusive == on {
            return;
        }
        self.settings.output.exclusive = on;
        update_settings(move |s| s.output.exclusive = on);

        self.refused_rates.clear();
        self.rebuild_session(cx);
        cx.notify();
    }

    pub fn set_output_device(&mut self, device: Option<String>, cx: &mut Context<Self>) {
        if self.output_device() == device.as_deref() {
            return;
        }
        let exclusive = self.settings.output.exclusive;
        if exclusive {
            self.settings.output.exclusive_device = device.clone();
        } else {
            self.settings.output.device = device.clone();
        }
        update_settings(move |s| {
            if exclusive {
                s.output.exclusive_device = device;
            } else {
                s.output.device = device;
            }
        });
        self.refused_rates.clear();
        self.rebuild_session(cx);
        cx.notify();
    }

    pub fn set_output_rate(&mut self, rate: Option<u32>, cx: &mut Context<Self>) {
        if self.settings.output.rate == rate {
            return;
        }
        self.settings.output.rate = rate;
        update_settings(move |s| s.output.rate = rate);
        self.refused_rates.clear();
        self.follow_rate = None;
        self.rebuild_session(cx);
        cx.notify();
    }

    pub fn set_output_format(&mut self, format: Option<String>, cx: &mut Context<Self>) {
        if self.settings.output.format == format {
            return;
        }
        self.settings.output.format = format.clone();
        update_settings(move |s| s.output.format = format);
        self.rebuild_session(cx);
        cx.notify();
    }

    pub fn set_output_period(&mut self, ms: Option<f64>, cx: &mut Context<Self>) {
        if self.settings.output.period_ms == ms {
            return;
        }
        self.settings.output.period_ms = ms;
        update_settings(move |s| s.output.period_ms = ms);
        self.rebuild_session(cx);
        cx.notify();
    }

    pub fn output_rate(&self) -> Option<u32> {
        self.settings.output.rate
    }

    pub fn output_format(&self) -> Option<&str> {
        self.settings.output.format.as_deref()
    }

    pub fn output_period(&self) -> Option<f64> {
        self.settings.output.period_ms
    }

    fn position_key(&self) -> Option<(usize, u64)> {
        let session = self.session.as_ref()?;
        let (track, secs) = session.shared.position(session.device_rate)?;
        Some((track, secs.to_bits()))
    }

    fn paused_key(&self) -> Option<(usize, u64, u64)> {
        let session = self.session.as_ref()?;
        let (track, secs) = self.position_key()?;
        let moved = session
            .shared
            .shift(track)
            .map(|shift| ((shift.behind_secs + shift.window_secs) * PAUSED_SHIFT_STEPS) as u64)
            .unwrap_or(0);

        Some((track, secs, moved))
    }

    fn prime_feed(&self, locator: Locator, secs: f64, rate: u32, cx: &mut Context<Self>) {
        if locator.path().is_none() {
            return;
        }

        let feed = self.feed.clone();
        let before = feed.written();
        cx.spawn(async move |this, cx| {
            let window = cx
                .background_executor()
                .spawn(async move {
                    engine::decode_window(&locator, secs, rate, rox_viz::analysis::MAX_FFT_SIZE)
                })
                .await;
            let Ok(samples) = window else { return };
            this.update(cx, |this, cx| {
                if feed.written() != before || this.is_playing() {
                    return;
                }
                feed.push(&samples);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn send(&self, cmd: Cmd) {
        if let Some(session) = &self.session {
            session.post(cmd);
        }
    }

    pub fn toggle_pause(&self) {
        if self.session.is_none() {
            if let Some(pending) = self.waiting() {
                pending.toggle();
            } else if session_restore::press(self.restoring.as_ref(), Press::Toggle) == Answer::Hold
                && let Some(restoring) = self.restoring.as_ref()
            {
                restoring.toggle();
            }
            return;
        }

        self.send(Cmd::TogglePause);
    }

    /// The play waiting on its output, if one is. A parked play isn't waiting.
    fn waiting(&self) -> Option<&PendingPlay> {
        self.pending.as_ref().filter(|p| !p.parked)
    }

    /// Next and Previous before the session exists move where it will start.
    fn step_waiting(&mut self, forward: bool, cx: &mut Context<Self>) -> bool {
        if self.session.is_some() {
            return false;
        }

        if let Some(pending) = self.pending.as_mut().filter(|p| !p.parked) {
            pending.step(forward);
            cx.notify();
        }
        true
    }

    pub fn next(&mut self, cx: &mut Context<Self>) {
        if self.step_waiting(true, cx) {
            return;
        }

        if self.hold_for_placeholder(cx) {
            return;
        }

        self.skip(cx);
    }

    fn hold_for_placeholder(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(session) = self.session.as_ref() else {
            return false;
        };
        let snap = session.shared.queue_snapshot();
        if !snap.placeholders {
            self.placeholders.waiting = None;
            return false;
        }
        let order = slots(&snap);

        let cursor = self.decode_index(&snap).unwrap_or(snap.cursor);
        for id in unknown_resolver::passed(&order, cursor, &self.placeholders.gone) {
            self.send_away(id);
        }

        let audible = self.audible_index(&snap);
        let waiting = self.placeholders.waiting.as_ref().map(|w| w.id);
        let (skip, wait) =
            match unknown_resolver::next_step(&order, audible, waiting, &self.placeholders.gone) {
                Step::Skip(skip) => (skip, None),
                Step::Wait(skip, id) => (skip, Some(id)),
            };

        for id in skip {
            self.send_away(id);
        }

        let from = self.playing_after();
        self.placeholders.waiting = wait.and_then(|id| {
            let entry = snap.entries.iter().find(|e| e.id == id)?;
            Some(Waiting {
                id,
                key: self.key_for(entry),
                from,
            })
        });

        if self.placeholders.waiting.is_none() {
            return false;
        }

        cx.notify();
        true
    }

    fn send_away(&mut self, id: u64) {
        self.send(Cmd::Remove { id });
        self.placeholders.gone.insert(id);
    }

    pub(crate) fn placeholder_waiting(&self) -> Option<u64> {
        self.placeholders.waiting.as_ref().map(|w| w.id)
    }

    pub(crate) fn placeholder_found(&self, key: &TrackKey) -> Option<Found> {
        self.placeholders.found.get(key).cloned()
    }

    pub(crate) fn placeholder_jobs(&mut self) -> Vec<Job> {
        let Some(session) = self.session.as_ref() else {
            return Vec::new();
        };
        let snap = session.shared.queue_snapshot();
        if !snap.placeholders {
            return Vec::new();
        }
        let order = slots(&snap);

        let cursor = self.decode_index(&snap).unwrap_or(snap.cursor);
        for id in unknown_resolver::passed(&order, cursor, &self.placeholders.gone) {
            if self.placeholder_waiting() == Some(id) {
                self.placeholders.waiting = None;
            }
            self.send_away(id);
        }

        let mut ids: Vec<u64> = unknown_resolver::up_next(&order, cursor, &self.placeholders.gone)
            .into_iter()
            .collect();
        ids.extend(self.placeholder_waiting());

        let source = unknown_resolver::source_for(
            self.unknown_source.as_deref(),
            rox_core::settings::unknown_plugin().as_deref(),
            &crate::plugins::searchable_sources(),
        );
        let run = self.placeholders.run;

        let mut jobs = Vec::new();
        for id in ids {
            if !self.placeholders.asked.insert(id) {
                continue;
            }

            if let Some(entry) = snap.entries.iter().find(|e| e.id == id) {
                jobs.push(Job {
                    run,
                    id,
                    key: self.key_for(entry),
                    source: source.clone(),
                });
            }
        }
        jobs
    }

    pub(crate) fn land_placeholder(
        &mut self,
        run: u64,
        id: u64,
        found: Option<Found>,
        cx: &mut Context<Self>,
    ) {
        if run != self.placeholders.run {
            return;
        }
        let Some(session) = self.session.as_ref() else {
            return;
        };
        let snap = session.shared.queue_snapshot();
        let order = slots(&snap);
        let cursor = self.decode_index(&snap).unwrap_or(snap.cursor);

        let held = self
            .placeholders
            .waiting
            .take_if(|waiting| waiting.id == id)
            .is_some_and(|waiting| waiting.from == self.playing_after());

        let entry = snap.entries.iter().find(|e| e.id == id);
        let Some(entry) = entry.filter(|_| !self.placeholders.gone.contains(&id)) else {
            if held {
                self.next(cx);
            }
            return;
        };
        let explicit = entry.explicit;

        if let Some(found) = &found {
            self.placeholders
                .found
                .insert(self.key_for(entry), found.clone());
        }

        let hit = found.as_ref().map(|found| found.key.clone());
        let mut swapped = false;
        let mut landed = None;
        for edit in unknown_resolver::landing(&order, cursor, id, hit) {
            match edit {
                Edit::InsertAfter(after, key) => {
                    if let Some(found) = &found {
                        self.placeholders
                            .adopting
                            .insert(key.clone(), found.unknown_id);
                    }
                    let ids = self.splice(
                        Some(after),
                        vec![key],
                        None,
                        explicit,
                        false,
                        None,
                        false,
                        cx,
                    );
                    landed = ids.first().copied();
                    swapped = true;
                }

                Edit::Remove(gone) => {
                    self.send_away(gone);
                    if let Some(hit) = landed.filter(|_| gone == id) {
                        self.follow_queue_ref(gone, hit);
                    }
                }
            }
        }

        if held {
            match swapped {
                true => self.skip(cx),
                false => self.next(cx),
            }
        }
        cx.notify();
    }

    pub(crate) fn take_heard(&mut self) -> Option<(i64, TrackKey)> {
        if self.placeholders.adopting.is_empty() {
            return None;
        }

        let key = self.now_playing()?.key;
        let unknown_id = self.placeholders.adopting.remove(&key)?;
        Some((unknown_id, key))
    }

    fn skip(&mut self, cx: &mut Context<Self>) {
        self.send(Cmd::Next);
        if !self.similar_order() {
            return;
        }

        let now = Instant::now();
        let settled = self
            .last_skip
            .is_none_or(|at| now.duration_since(at) >= SKIP_SETTLE);
        self.similar_skips = if settled { 1 } else { self.similar_skips + 1 };
        self.last_skip = Some(now);

        let leaving = self.seed_entry();
        // Claim the boundary before ranking: the pump sees the landing first and
        // would re-seed it at a band of one.
        self.skip_reseed = SkipReseed::InFlight { passed: false };
        self.order_tail_by_similarity(skip_band(self.similar_skips), leaving, true, cx);
    }

    fn seed_entry(&self) -> Option<u64> {
        let session = self.session.as_ref()?;
        let snap = session.shared.queue_snapshot();
        let at = self.audible_index(&snap).unwrap_or(snap.cursor);
        snap.entries.get(at).map(|e| e.id)
    }

    pub fn prev(&mut self, cx: &mut Context<Self>) {
        if self.step_waiting(false, cx) {
            return;
        }

        if self.rewinding {
            return;
        }

        if !self.rewind(cx) {
            self.send(Cmd::Prev);
        }
    }

    fn rewind(&mut self, cx: &mut Context<Self>) -> bool {
        let mode = self.settings.session.continuation;
        let Some(session) = self.session.as_ref() else {
            return false;
        };
        let snap = session.shared.queue_snapshot();
        let at = self.audible_index(&snap).unwrap_or(snap.cursor);
        if !rewinds_from(at, self.settings.session.loop_mode(), mode) {
            return false;
        }

        let Some(head) = snap.entries.get(at) else {
            return false;
        };

        let Some(track) = self.pool_ids.get(head.idx).copied().flatten() else {
            return false;
        };

        let seed = continuation::Seed {
            track: Some(track),
            scope: self.scope.clone(),
            recent: self.pool_ids.iter().flatten().copied().collect(),
            count: 1,
            model: String::new(),
        };
        let order = self.queue_order();
        let (head, shared) = (head.id, Arc::clone(&session.shared));
        let db_path = rox_core::settings::data_dir().join("library.db");
        self.rewinding = true;

        cx.spawn(async move |this, cx| {
            let pick = cx
                .background_executor()
                .spawn(async move {
                    let conn = store::open(&db_path).ok()?;
                    continuation::draw_before(mode, order, &conn, &seed)
                })
                .await;

            this.update(cx, |this, cx| this.land_rewind(&shared, head, pick, cx))
                .ok();
        })
        .detach();
        true
    }

    /// Dropped if the listener moved first: the press belonged to a track no longer at the front.
    fn land_rewind(
        &mut self,
        shared: &Arc<Shared>,
        head: u64,
        pick: Option<Pick>,
        cx: &mut Context<Self>,
    ) {
        if !self.same_session(shared) {
            return;
        }

        self.rewinding = false;
        if self.front_entry() != Some(head) {
            return;
        }

        let resolved = match pick {
            Some(pick) => self.resolve_picks(&[pick]),
            None => Vec::new(),
        };
        let Some((key, group)) = resolved.into_iter().next() else {
            self.send(Cmd::Prev);
            return;
        };

        // Insert can only go after an entry, so it lands behind the head and moves in front once it has an id.
        let Some(idx) = self.session.as_ref().map(|s| s.queue.len()) else {
            return;
        };
        self.rewinding = true;
        self.splice(
            Some(head),
            vec![key],
            Some(vec![group]),
            false,
            false,
            None,
            false,
            cx,
        );

        let shared = Arc::clone(shared);
        cx.spawn(async move |this, cx| {
            for _ in 0..QUEUE_WAIT_TRIES {
                cx.background_executor().timer(QUEUE_WAIT_STEP).await;

                let snap = shared.queue_snapshot();
                let Some(id) = snap.entries.iter().find(|e| e.idx == idx).map(|e| e.id) else {
                    continue;
                };

                this.update(cx, |this, _| {
                    if this.same_session(&shared) {
                        this.rewinding = false;
                        this.move_in_queue(id, None);
                        this.send(Cmd::Prev);
                    }
                })
                .ok();
                return;
            }

            this.update(cx, |this, _| {
                if this.same_session(&shared) {
                    this.rewinding = false;
                }
            })
            .ok();
        })
        .detach();
    }

    fn same_session(&self, shared: &Arc<Shared>) -> bool {
        self.session
            .as_ref()
            .is_some_and(|session| Arc::ptr_eq(&session.shared, shared))
    }

    fn front_entry(&self) -> Option<u64> {
        let session = self.session.as_ref()?;
        let snap = session.shared.queue_snapshot();
        let at = self.audible_index(&snap).unwrap_or(snap.cursor);

        (at == 0).then(|| snap.entries.first().map(|e| e.id))?
    }

    pub fn is_playing(&self) -> bool {
        audible(self.transport_playing(), self.queue_ended())
    }

    fn transport_playing(&self) -> bool {
        match self.session.as_ref() {
            Some(s) => s.shared.playing.load(Ordering::Relaxed),
            // Play and pause presses read this, so a waiting play or restore answers as it will
            // start.
            None => {
                self.waiting().is_some_and(PendingPlay::will_play)
                    || self.restoring.as_ref().is_some_and(PendingRestore::resumes)
            }
        }
    }

    pub fn is_active(&self) -> bool {
        self.session.is_some()
    }

    pub fn queue_ended(&self) -> bool {
        self.session
            .as_ref()
            .map(|s| s.shared.ended.load(Ordering::Relaxed))
            .unwrap_or(false)
    }

    pub fn volume(&self) -> f32 {
        self.settings.session.volume
    }

    pub fn muted(&self) -> bool {
        self.settings.session.muted
    }

    fn effective_volume(&self) -> f32 {
        if self.settings.session.muted {
            0.0
        } else {
            self.settings.session.volume
        }
    }

    pub fn loop_mode(&self) -> LoopMode {
        self.settings.session.loop_mode()
    }

    pub fn seek_by(&self, delta: f64) {
        let Some(session) = &self.session else {
            return;
        };
        let Some((track, secs)) = session.shared.position(session.device_rate) else {
            return;
        };

        if session.live.get(track).copied().unwrap_or(false) {
            if let Some(target) = session
                .shared
                .shift(track)
                .and_then(|shift| live_step_target(delta, &shift))
            {
                self.seek_live(target);
            }
            return;
        }

        // A relative seek stays inside a looping section. A seek to a position, on the seek bar or
        // from a bookmark, is still how you leave it.
        let target = match session.shared.ab() {
            Some((a, b)) => seek_in_loop(secs + delta, a, b),
            None => (secs + delta).max(0.0),
        };
        session.post(Cmd::Seek(target));
    }

    /// Paused, the step is counted from the last one's landing and a preview plays from where
    /// this one lands. Playing, or on a station, it's a seek like any other.
    pub fn step_by(&self, back: bool) {
        let step = self.step_ms() as f64 / 1000.0;
        let by = if back { -step } else { step };

        if self.is_playing() {
            self.seek_by(by);
            return;
        }

        match self.on_station() {
            true => self.seek_by(by),
            false => self.send(Cmd::Step(by)),
        }
        self.send(Cmd::Audition(self.step_preview_ms() as f64 / 1000.0));
    }

    fn on_station(&self) -> bool {
        self.session.as_ref().is_some_and(|session| {
            session
                .shared
                .position(session.device_rate)
                .and_then(|(track, _)| session.live.get(track).copied())
                .unwrap_or(false)
        })
    }

    pub fn step_ms(&self) -> f32 {
        Self::in_range(
            self.settings.step_ms,
            rox_core::settings::STEP_MS_MIN,
            rox_core::settings::STEP_MS_MAX,
            rox_core::settings::DEFAULT_STEP_MS,
        )
    }

    pub fn step_preview_ms(&self) -> f32 {
        Self::in_range(
            self.settings.step_preview_ms,
            rox_core::settings::STEP_PREVIEW_MS_MIN,
            rox_core::settings::STEP_PREVIEW_MS_MAX,
            rox_core::settings::DEFAULT_STEP_PREVIEW_MS,
        )
    }

    fn in_range(value: f32, min: f32, max: f32, stock: f32) -> f32 {
        if value.is_finite() {
            value.clamp(min, max)
        } else {
            stock
        }
    }

    pub fn set_step_ms(&mut self, ms: f32, cx: &mut Context<Self>) {
        let ms = ms.clamp(
            rox_core::settings::STEP_MS_MIN,
            rox_core::settings::STEP_MS_MAX,
        );
        if self.settings.step_ms == ms {
            return;
        }
        self.settings.step_ms = ms;
        self.persist_playback_soon(cx);
        cx.notify();
    }

    pub fn set_step_preview_ms(&mut self, ms: f32, cx: &mut Context<Self>) {
        let ms = ms.clamp(
            rox_core::settings::STEP_PREVIEW_MS_MIN,
            rox_core::settings::STEP_PREVIEW_MS_MAX,
        );
        if self.settings.step_preview_ms == ms {
            return;
        }
        self.settings.step_preview_ms = ms;
        self.persist_playback_soon(cx);
        cx.notify();
    }

    pub fn set_volume(&mut self, volume: f32, cx: &mut Context<Self>) {
        let volume = volume.clamp(0.0, rox_core::settings::volume_ceiling());
        self.settings.session.volume = volume;
        self.settings.session.muted = false;
        self.send(Cmd::Volume(volume));
        self.persist_playback_soon(cx);
        cx.notify();
    }

    /// The wheel and the volume keys. A step from a volume above the ceiling lands on it, so
    /// nothing louder than the setting allows comes back.
    pub fn nudge_volume(&mut self, delta: f32, cx: &mut Context<Self>) {
        self.set_volume(self.volume() + delta, cx);
    }

    /// Lowers a volume above the ceiling to it, keeping mute as it is. For Volume Boost going
    /// off.
    pub fn fit_volume(&mut self, cx: &mut Context<Self>) {
        let ceiling = rox_core::settings::volume_ceiling();
        if self.settings.session.volume <= ceiling {
            return;
        }

        self.settings.session.volume = ceiling;
        self.send(Cmd::Volume(self.effective_volume()));
        self.persist_playback_soon(cx);
        cx.notify();
    }

    fn persist_playback_soon(&mut self, cx: &mut Context<Self>) {
        self.persist_gen += 1;
        let generation = self.persist_gen;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(200))
                .await;

            this.update(cx, |this, _| {
                if this.persist_gen != generation {
                    return;
                }

                let (player, on_file) = (&this.settings, &this.on_file);
                update_settings(|s| {
                    s.session.volume = player.session.volume;
                    s.session.muted = player.session.muted;
                    on_file.put(s, player);
                });
                this.on_file.saved(&Settings::load(), &this.settings);
            })
            .ok();
        })
        .detach();
    }

    pub fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        let muted = !self.settings.session.muted;
        self.settings.session.muted = muted;
        self.send(Cmd::Volume(self.effective_volume()));
        update_settings(move |s| s.session.muted = muted);
        cx.notify();
    }

    pub fn shuffle(&self) -> bool {
        self.settings.session.shuffle
    }

    pub fn shuffle_mode(&self) -> ShuffleMode {
        let mode = self.settings.session.shuffle_mode;
        if mode == ShuffleMode::Similar && !similar_ready() {
            return ShuffleMode::Random;
        }
        mode
    }

    pub fn set_shuffle_mode(&mut self, mode: ShuffleMode, cx: &mut Context<Self>) {
        if self.settings.session.shuffle_mode == mode {
            return;
        }
        self.settings.session.shuffle_mode = mode;
        update_settings(move |s| s.session.shuffle_mode = mode);
        if self.settings.session.shuffle {
            self.apply_shuffle_order(cx);
        }
        cx.notify();
    }

    /// Whether tracks of one album with the same Grouping stay together in a shuffle.
    pub fn keep_groupings(&self) -> bool {
        self.settings.session.keep_groupings
    }

    /// Whether the shuffle that's on keeps them together. An album shuffle keeps whole albums.
    pub fn shuffles_medleys(&self) -> bool {
        self.keep_groupings() && self.shuffle() && self.shuffle_mode() != ShuffleMode::Albums
    }

    pub fn set_keep_groupings(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.settings.session.keep_groupings == on {
            return;
        }
        self.settings.session.keep_groupings = on;
        update_settings(move |s| s.session.keep_groupings = on);

        self.send(Cmd::SetKeepMedleys(on));
        if self.shuffle() && !self.in_order {
            match self.shuffle_mode() {
                ShuffleMode::Random => self.send(Cmd::SetShuffle(true)),
                ShuffleMode::Similar => self.order_tail_by_similarity(1, None, false, cx),
                ShuffleMode::Albums => {}
            }
        }
        cx.notify();
    }

    pub fn toggle_shuffle(&mut self, cx: &mut Context<Self>) {
        self.set_shuffle_with(!self.settings.session.shuffle, cx);
    }

    pub fn set_shuffle(&mut self, on: bool) {
        if self.settings.session.shuffle == on {
            return;
        }
        self.settings.session.shuffle = on;
        self.send(Cmd::SetShuffle(on));
        update_settings(move |s| s.session.shuffle = on);
    }

    pub fn shuffle_in_mode(&mut self, mode: ShuffleMode, cx: &mut Context<Self>) {
        self.settings.session.shuffle_mode = mode;
        self.settings.session.shuffle = true;
        update_settings(move |s| {
            s.session.shuffle_mode = mode;
            s.session.shuffle = true;
        });
        self.apply_shuffle_order(cx);
        cx.notify();
    }

    fn set_shuffle_with(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.settings.session.shuffle == on {
            return;
        }
        self.settings.session.shuffle = on;
        update_settings(move |s| s.session.shuffle = on);
        if on {
            self.apply_shuffle_order(cx);
        } else {
            self.send(Cmd::SetShuffle(false));
        }
        cx.notify();
    }

    fn shuffle_cmd(&self) -> Cmd {
        match self.shuffle_mode() {
            ShuffleMode::Albums => Cmd::ShuffleGroups,
            ShuffleMode::Random | ShuffleMode::Similar => Cmd::SetShuffle(true),
        }
    }

    fn apply_shuffle_order(&mut self, cx: &mut Context<Self>) {
        self.in_order = false;

        match self.shuffle_mode() {
            ShuffleMode::Random => self.send(Cmd::SetShuffle(true)),
            ShuffleMode::Albums => self.send(Cmd::ShuffleGroups),
            ShuffleMode::Similar => {
                // Turned on mid-queue, it's about what's playing.
                if let Some(track) = self.audible_track() {
                    self.anchor.set(Some(track));
                }
                self.order_tail_by_similarity(1, None, false, cx);

                if similar_draw_now(
                    self.settings.session.continuation,
                    self.similar_order(),
                    self.transport_playing(),
                    self.stop_after,
                ) {
                    self.request_continuation(true, cx);
                }
            }
        }
    }

    fn order_tail_by_similarity(
        &mut self,
        band: usize,
        leaving: Option<u64>,
        from_skip: bool,
        cx: &mut Context<Self>,
    ) {
        let db_path = rox_core::settings::data_dir().join("library.db");
        cx.spawn(async move |this, cx| {
            let mut inputs = None;
            for attempt in 0..QUEUE_WAIT_TRIES {
                if attempt > 0 {
                    cx.background_executor().timer(QUEUE_WAIT_STEP).await;
                }
                inputs = this
                    .update(cx, |this, _| this.similarity_inputs(leaving))
                    .ok()
                    .flatten();
                if inputs.is_some() {
                    break;
                }
            }
            let Some(inputs) = inputs else {
                if from_skip {
                    this.update(cx, |this, cx| this.release_skip_reseed(cx))
                        .ok();
                }
                return;
            };
            let model = crate::acoustic::acoustic_source().id().to_string();
            let SimilarInputs {
                anchor,
                playing,
                tail,
            } = inputs;
            let (seed, ranked) = cx
                .background_executor()
                .spawn(async move {
                    let Ok(conn) = store::open(&db_path) else {
                        return (anchor, None);
                    };
                    let Some(seed) = similar_seed(&conn, anchor, playing, &model) else {
                        return (None, None);
                    };

                    let ranked = rank_tail(&conn, seed, playing, &model, tail).map(|mut ids| {
                        shuffle_head(&mut ids, band);
                        ids
                    });
                    (Some(seed), ranked)
                })
                .await;

            // An anchor with no vector gives way to the track that stood in for it. With none
            // either, the next boundary settles one.
            this.update(cx, |this, _| {
                if anchor.is_some() && this.anchor.get() == anchor {
                    this.anchor.set(seed);
                }
            })
            .ok();

            let Some(ids) = ranked.filter(|ids: &Vec<u64>| !ids.is_empty()) else {
                log::info!("shuffle: nothing analyzed to order the queue by");
                if from_skip {
                    this.update(cx, |this, cx| this.release_skip_reseed(cx))
                        .ok();
                }
                return;
            };
            this.update(cx, |this, cx| {
                if this.settings.session.shuffle && this.shuffle_mode() == ShuffleMode::Similar {
                    if from_skip {
                        this.skip_reseed = this.skip_reseed.landed();
                    }
                    this.send(Cmd::OrderTail(ids));
                    cx.notify();
                } else if from_skip {
                    this.release_skip_reseed(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn release_skip_reseed(&mut self, cx: &mut Context<Self>) {
        let (claim, owed) = self.skip_reseed.abandon();
        self.skip_reseed = claim;
        if owed && self.similar_order() {
            self.order_tail_by_similarity(1, None, false, cx);
        }
    }

    fn similarity_inputs(&self, leaving: Option<u64>) -> Option<SimilarInputs> {
        let session = self.session.as_ref()?;
        let snap = session.shared.queue_snapshot();

        let at = leaving
            .and_then(|_| self.adopted_index(&snap))
            .or_else(|| self.audible_index(&snap))
            .unwrap_or(snap.cursor);
        let entry = snap.entries.get(at)?;

        if leaving == Some(entry.id) {
            return None;
        }
        let playing = self.pool_ids.get(entry.idx).copied().flatten();
        let tail: Vec<(u64, i64)> = snap
            .entries
            .get(at + 1..)?
            .iter()
            .filter_map(|e| Some((e.id, self.pool_ids.get(e.idx).copied().flatten()?)))
            .collect();
        (!tail.is_empty()).then(|| SimilarInputs {
            anchor: self.anchor.get(),
            playing,
            tail,
        })
    }

    pub fn stop_after(&self) -> bool {
        self.stop_after
    }

    pub fn toggle_stop_after(&mut self, cx: &mut Context<Self>) {
        // A stop that landed since the last pump disarmed the engine, so a press then arms it.
        self.take_stop_fired(cx);
        self.stop_after = !self.stop_after;
        self.send(Cmd::SetStopAfter(self.stop_after));
        cx.notify();
    }

    pub fn ab_state(&self) -> AbState {
        if let Some((a, b)) = self.session.as_ref().and_then(|s| s.shared.ab()) {
            return AbState::Looping(a, b);
        }
        let Some((key, a)) = self.ab_pending_a.as_ref() else {
            return AbState::Off;
        };
        match self.now_playing() {
            Some(now) if now.key == *key => AbState::ASet(*a),
            _ => AbState::Off,
        }
    }

    pub fn ab_mark(&mut self, cx: &mut Context<Self>) {
        let Some(now) = self.now_playing() else {
            return;
        };
        match ab_step(self.ab_state(), now.position_secs) {
            AbStep::Pending(a) => self.ab_pending_a = Some((now.key, a)),
            AbStep::Send(marks) => {
                self.ab_pending_a = None;
                self.send(Cmd::SetAbLoop(marks));
            }
            AbStep::Nothing => self.ab_pending_a = None,
        }
        cx.notify();
    }

    pub fn ab_clear(&mut self, cx: &mut Context<Self>) {
        self.ab_pending_a = None;
        self.send(Cmd::SetAbLoop(None));
        cx.notify();
    }

    pub fn ab_set(&mut self, a: f64, b: f64, cx: &mut Context<Self>) -> Result<(), String> {
        if self.now_playing().is_none() {
            return Err("nothing is playing".into());
        }
        let Some(marks) = ab_section(a, b) else {
            return Err(format!(
                "a section needs two positions in seconds at least {} apart",
                engine::AB_MIN_SECS
            ));
        };
        self.ab_pending_a = None;
        self.send(Cmd::SetAbLoop(Some(marks)));
        cx.notify();
        Ok(())
    }

    pub fn set_sleep(&mut self, after: Option<Duration>, cx: &mut Context<Self>) {
        self.sleep = after.map(|after| Instant::now() + after);
        self.sleep_set = after;
        cx.notify();
    }

    pub fn sleep_remaining(&self) -> Option<Duration> {
        let now = Instant::now();
        self.sleep
            .map(|ends_at| ends_at.saturating_duration_since(now))
    }

    /// How long the running sleep timer was set for, None with none running.
    pub fn sleep_set_for(&self) -> Option<Duration> {
        self.sleep.and(self.sleep_set)
    }

    fn tick_sleep(&mut self, cx: &mut Context<Self>) {
        match sleep_step(Instant::now(), self.sleep, self.stop_after) {
            SleepStep::Nothing => return,
            SleepStep::Arm => self.toggle_stop_after(cx),
            SleepStep::Clear => {}
        }
        self.sleep = None;
        cx.notify();
    }

    pub fn cycle_loop(&mut self, cx: &mut Context<Self>) {
        let mode = match self.settings.session.loop_mode() {
            LoopMode::Off => LoopMode::All,
            LoopMode::All => LoopMode::One,
            LoopMode::One => LoopMode::Off,
        };
        self.settings.session.set_loop_mode(mode);
        self.send(Cmd::SetLoop(mode));
        update_settings(|s| s.session.set_loop_mode(mode));
        cx.notify();
    }

    fn take_stop_fired(&mut self, cx: &mut Context<Self>) {
        let fired = self
            .session
            .as_ref()
            .is_some_and(|s| s.shared.take_stop_fired());

        if fired {
            self.stop_after = armed_after(self.stop_after, fired);
            cx.notify();
        }
    }

    fn take_refusal(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.as_ref() else {
            return;
        };

        let Some((idx, refused)) = session.shared.take_refusal() else {
            return;
        };

        let source = session.queue.get(idx).map(|key| &*key.source);
        self.error = Some(PlayError::refused(source, refused));
        self.refused_at = Some(idx);
        cx.notify();
    }

    /// Drops a refusal once a track after the refused one plays, so it isn't what the queue ends
    /// on, and one about a plugin that wasn't running once it runs.
    fn pass_refusal(&mut self, cx: &mut Context<Self>) {
        let playing = self
            .session
            .as_ref()
            .and_then(|session| session.shared.position(session.device_rate))
            .map(|(idx, _)| idx);
        let Some(refusal) = self.error.as_ref().and_then(|e| e.refusal.as_ref()) else {
            return;
        };

        let back = refusal.off && crate::plugins::is_up(&refusal.source);
        if back || passed(self.refused_at, playing) {
            self.error = None;
            cx.notify();
        }
    }

    fn take_failure(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.as_ref() else {
            return;
        };

        let Some(failure) = session.shared.take_failure() else {
            return;
        };

        let (title, body) = failure_lines(&failure);
        self.error = Some(SharedString::from(format!("{title}. {body}")).into());

        cx.emit(PlayFailed(failure));
        cx.notify();
    }

    pub fn error(&self) -> Option<SharedString> {
        self.error.as_ref().map(|error| error.line.clone())
    }

    /// [`Player::error`] with its parts.
    pub fn play_error(&self) -> Option<&PlayError> {
        self.error.as_ref()
    }

    pub fn view(&self) -> PlayerView {
        let now = self.now_playing();
        PlayerView {
            track: now.as_ref().map(|now| now.key.clone()),
            duration_secs: now.and_then(|now| now.duration_secs),
            playing: self.is_playing(),
            active: self.is_active(),
            ended: self.queue_ended(),
            loop_mode: self.loop_mode(),
            shuffle: self.shuffle(),
            shuffle_mode: self.shuffle_mode(),
            continuation: self.continuation_mode(),
            crossfade_secs: self.crossfade_secs(),
            speed: self.speed(),
            pitch: self.pitch(),
            stop_after: self.stop_after(),
            ab: self.ab_state(),
            sleep_remaining_secs: self.sleep_remaining().map(|left| left.as_secs()),
            muted: self.muted(),
            volume: self.volume(),
            error: self.error.clone(),
            fade: self.crossfade(),
            title_rev: self.title_rev().unwrap_or(0),
        }
    }
}

/// A failure's headline and the line under it. The track sits on one line and the reason on the
/// other, so a long file name never pushes the reason out of sight.
pub fn failure_lines(failure: &Failure) -> (SharedString, SharedString) {
    match failure {
        Failure::Skipped { track, why } => (
            rox_i18n::t!("player-failed-skipped", track = track.clone()),
            why_line(why),
        ),

        Failure::Run { count, track, why } => (
            rox_i18n::t!("player-failed-run", count = *count as u64),
            rox_i18n::t!(
                "player-failed-run-last",
                track = track.clone(),
                reason = why_line(why).to_string()
            ),
        ),

        Failure::Folder { root, track } => (
            rox_i18n::t!("player-failed-folder", folder = root.display().to_string()),
            rox_i18n::t!("player-failed-folder-stopped", track = track.clone()),
        ),
    }
}

fn why_line(why: &Why) -> SharedString {
    match why {
        Why::Missing => rox_i18n::t!("player-why-missing"),
        Why::Unreachable => rox_i18n::t!("player-why-unreachable"),
        Why::Denied => rox_i18n::t!("player-why-denied"),
        Why::Unsupported => rox_i18n::t!("player-why-unsupported"),
        Why::Damaged => rox_i18n::t!("player-why-damaged"),
        Why::Other(error) => rox_i18n::t!("player-why-other", error = error.clone()),
    }
}

/// Process-wide values, with what the file held of them when they were last read or written.
struct ProcessWide<P> {
    params: Arc<P>,
    on_file: Mutex<OnFile>,
}

impl<P> ProcessWide<P> {
    fn new(params: P, kept: &'static [Kept], settings: &Settings) -> ProcessWide<P> {
        ProcessWide {
            params: Arc::new(params),
            on_file: Mutex::new(OnFile::new(kept, settings)),
        }
    }

    fn on_file(&self) -> MutexGuard<'_, OnFile> {
        self.on_file.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The stock settings in a test, which must not touch the data folder.
fn saved_settings() -> Settings {
    match cfg!(test) {
        true => Settings::default(),
        false => Settings::load(),
    }
}

/// Tests must not write the data folder of whoever runs them.
fn update_settings(change: impl FnOnce(&mut Settings)) {
    if !cfg!(test) {
        Settings::update(change);
    }
}

fn shared_eq() -> &'static ProcessWide<EqParams> {
    static EQ: OnceLock<ProcessWide<EqParams>> = OnceLock::new();
    EQ.get_or_init(|| {
        let settings = saved_settings();
        let saved = &settings.eq;
        let params = EqParams::new(saved.enabled, &saved.gains, &saved.freqs, &saved.qs);
        ProcessWide::new(params, player_file::EQ, &settings)
    })
}

fn eq_params() -> &'static Arc<EqParams> {
    &shared_eq().params
}

fn save_eq() {
    let eq = shared_eq();
    eq.on_file().save(&player_file::running_eq(&eq.params));
}

/// Applies what a hand edit to the settings file changed of the equalizer and the convolver, and
/// names it.
pub fn reseed_eq(before: &Settings, edited: &Settings, cx: &mut App) -> Vec<&'static str> {
    if before.eq == edited.eq {
        return Vec::new();
    }

    let eq = shared_eq();
    let mut applied = player_file::apply_eq(&before.eq, &edited.eq, &eq.params);
    eq.on_file().took(edited);

    let (was, now) = (&before.eq.convolver, &edited.eq.convolver);
    if was != now {
        applied.extend(player_file::apply_convolver(was, now, &CONVOLVER.params));
        if (&was.profile, &was.ir_path) != (&now.profile, &now.ir_path) {
            CONVOLVER.params.set_ir(saved_ir(now));
            applied.push("eq.convolver.profile");
        }
        CONVOLVER.on_file().took(edited);
    }

    if !applied.is_empty() {
        eq_changed(cx);
    }
    applied
}

#[derive(Default)]
pub struct EqChanged;

impl Global for EqChanged {}

/// Taking the global mutably is the notification: gpui wakes observers off
/// the borrow.
fn eq_changed(cx: &mut App) {
    let _ = cx.default_global::<EqChanged>();
}

pub fn observe_eq<V: 'static>(cx: &mut Context<V>) -> Subscription {
    cx.observe_global::<EqChanged>(|_, cx| cx.notify())
}

pub fn eq_enabled() -> bool {
    eq_params().enabled()
}

pub fn eq_gain(band: usize) -> f32 {
    eq_params().gain(band)
}

pub fn set_eq_enabled(on: bool, cx: &mut App) {
    eq_params().set_enabled(on);
    update_settings(move |s| s.eq.enabled = on);
    eq_changed(cx);
}

pub fn set_eq_gain(band: usize, db: f32, cx: &mut App) {
    eq_params().set_gain(band, db);
    persist_eq_soon(cx);
    eq_changed(cx);
}

pub fn flatten_eq(cx: &mut App) {
    eq_params().flatten();
    save_eq();
    eq_changed(cx);
}

pub fn eq_freq(band: usize) -> f32 {
    eq_params().freq(band)
}

pub fn eq_q(band: usize) -> f32 {
    eq_params().q(band)
}

pub fn set_eq_freq(band: usize, hz: f32, cx: &mut App) {
    eq_params().set_freq(band, hz);
    persist_eq_soon(cx);
    eq_changed(cx);
}

pub fn set_eq_q(band: usize, q: f32, cx: &mut App) {
    eq_params().set_q(band, q);
    persist_eq_soon(cx);
    eq_changed(cx);
}

pub fn reset_eq_band(band: usize, cx: &mut App) {
    let params = eq_params();
    params.set_freq(band, rox_playback::eq::BAND_HZ[band]);
    params.set_gain(band, 0.0);
    params.set_q(band, rox_playback::eq::Q_DEFAULT);
    save_eq();
    eq_changed(cx);
}

pub fn reset_eq_shape(cx: &mut App) {
    eq_params().reset_shape();
    save_eq();
    eq_changed(cx);
}

pub fn apply_graphic_eq(gains: &[f32; rox_playback::eq::BANDS], cx: &mut App) {
    let params = eq_params();
    params.apply_graphic_curve(gains);
    save_eq();
    eq_changed(cx);
}

pub fn apply_eq_bands(bands: &[(f32, f32, f32)], cx: &mut App) {
    let params = eq_params();
    for (band, &(hz, db, q)) in bands.iter().take(rox_playback::eq::BANDS).enumerate() {
        params.set_freq(band, hz);
        params.set_gain(band, db);
        params.set_q(band, q);
    }

    save_eq();
    eq_changed(cx);
}

fn persist_eq_soon(cx: &mut App) {
    static GEN: AtomicU64 = AtomicU64::new(0);
    let mine = GEN.fetch_add(1, Ordering::Relaxed) + 1;
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(Duration::from_millis(200))
            .await;
        if GEN.load(Ordering::Relaxed) != mine {
            return;
        }
        save_eq();
    })
    .detach();
}

fn saved_ir(saved: &ConvolverSettings) -> Option<WavIr> {
    saved.profile.load_ir().or_else(|| {
        let path = std::path::Path::new(saved.ir_path.as_ref()?);
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("ir.wav");
        let file = std::fs::File::open(path).ok()?;
        convolver::parse_wav_reader(name, std::io::BufReader::new(file)).ok()
    })
}

static CONVOLVER: std::sync::LazyLock<ProcessWide<ConvolverParams>> =
    std::sync::LazyLock::new(|| {
        let settings = saved_settings();
        let saved = &settings.eq.convolver;
        let params = ConvolverParams::new(
            saved.enabled,
            saved.wet,
            saved.gain_db,
            saved.mode,
            saved.stereo_width,
            saved.crossfeed,
            Some(&saved.channel_gains_db),
            saved_ir(saved),
        );
        ProcessWide::new(params, player_file::CONVOLVER, &settings)
    });

pub fn convolver_params() -> &'static Arc<ConvolverParams> {
    &CONVOLVER.params
}

pub fn convolver_enabled() -> bool {
    convolver_params().enabled()
}

pub fn set_convolver_enabled(on: bool, cx: &mut App) {
    convolver_params().set_enabled(on);
    update_settings(move |s| s.eq.convolver.enabled = on);
    eq_changed(cx);
}

pub fn convolver_mode() -> ConvolverMode {
    convolver_params().mode()
}

pub fn set_convolver_mode(mode: ConvolverMode, cx: &mut App) {
    convolver_params().set_mode(mode);
    update_settings(move |s| s.eq.convolver.mode = mode);
    eq_changed(cx);
}

pub fn convolver_wet() -> f32 {
    convolver_params().wet()
}

pub fn set_convolver_wet(wet: f32, cx: &mut App) {
    convolver_params().set_wet(wet);
    persist_convolver_soon(cx);
    eq_changed(cx);
}

pub fn convolver_gain_db() -> f32 {
    convolver_params().gain_db()
}

pub fn set_convolver_gain_db(db: f32, cx: &mut App) {
    convolver_params().set_gain_db(db);
    persist_convolver_soon(cx);
    eq_changed(cx);
}

pub fn convolver_stereo_width() -> f32 {
    convolver_params().stereo_width()
}

pub fn set_convolver_stereo_width(width: f32, cx: &mut App) {
    convolver_params().set_stereo_width(width);
    persist_convolver_soon(cx);
    eq_changed(cx);
}

pub fn convolver_crossfeed() -> f32 {
    convolver_params().crossfeed()
}

pub fn set_convolver_crossfeed(crossfeed: f32, cx: &mut App) {
    convolver_params().set_crossfeed(crossfeed);
    persist_convolver_soon(cx);
    eq_changed(cx);
}

pub fn convolver_channel_gain_db(ch: usize) -> f32 {
    convolver_params().channel_gain_db(ch)
}

pub fn set_convolver_channel_gain_db(ch: usize, db: f32, cx: &mut App) {
    convolver_params().set_channel_gain_db(ch, db);
    persist_convolver_soon(cx);
    eq_changed(cx);
}

pub fn reset_convolver_channel_gains(cx: &mut App) {
    for ch in 0..SURROUND_POINTS {
        convolver_params().set_channel_gain_db(ch, 0.0);
    }
    persist_convolver_soon(cx);
    eq_changed(cx);
}

pub fn reset_convolver_mix(cx: &mut App) {
    let defaults = ConvolverSettings::default();
    let params = convolver_params();
    params.set_wet(defaults.wet);
    params.set_stereo_width(defaults.stereo_width);
    params.set_crossfeed(defaults.crossfeed);
    params.set_gain_db(defaults.gain_db);
    persist_convolver_soon(cx);
    eq_changed(cx);
}

pub fn convolver_ir_name() -> Option<String> {
    convolver_params().current_ir().map(|ir| ir.name.clone())
}

pub fn convolver_ir_layout() -> Option<IrLayout> {
    convolver_params().current_ir().map(|ir| ir.layout)
}

pub fn convolver_profile() -> BuiltinHesuviProfile {
    convolver_params()
        .current_ir()
        .map_or(BuiltinHesuviProfile::None, |ir| ir.profile)
}

pub fn set_convolver_profile(profile: BuiltinHesuviProfile, cx: &mut App) {
    convolver_params().set_ir(profile.load_ir());
    update_settings(move |s| {
        s.eq.convolver.profile = profile;
        s.eq.convolver.ir_path = None;
    });
    eq_changed(cx);
}

pub fn apply_convolver_ir(path: std::path::PathBuf, cx: &mut App) -> Result<IrLayout, String> {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("ir.wav")
        .to_string();
    let file = std::fs::File::open(&path).map_err(|e| format!("Failed to open WAV file: {e}"))?;
    let ir = convolver::parse_wav_reader(&name, std::io::BufReader::new(file))?;
    let layout = ir.layout;
    convolver_params().set_ir(Some(ir));
    let path_str = path.to_string_lossy().to_string();
    update_settings(move |s| {
        s.eq.convolver.profile = BuiltinHesuviProfile::None;
        s.eq.convolver.ir_path = Some(path_str);
    });
    eq_changed(cx);
    Ok(layout)
}

pub fn clear_convolver_ir(cx: &mut App) {
    convolver_params().set_ir(None);
    update_settings(move |s| {
        s.eq.convolver.profile = BuiltinHesuviProfile::None;
        s.eq.convolver.ir_path = None;
    });
    eq_changed(cx);
}

fn persist_convolver_soon(cx: &mut App) {
    static GEN: AtomicU64 = AtomicU64::new(0);
    let mine = GEN.fetch_add(1, Ordering::Relaxed) + 1;
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(Duration::from_millis(200))
            .await;
        if GEN.load(Ordering::Relaxed) != mine {
            return;
        }
        let running = player_file::running_convolver(&CONVOLVER.params);
        CONVOLVER.on_file().save(&running);
    })
    .detach();
}

pub fn observe_clock<V: 'static>(
    player: &Entity<Player>,
    cx: &mut Context<V>,
    on_tick: impl FnMut(&mut V, Entity<Player>, &mut Context<V>) + 'static,
) -> Subscription {
    let on_tick = Rc::new(RefCell::new(on_tick));
    let clock = player.read(cx).clock.clone();

    let changed = {
        let on_tick = on_tick.clone();
        cx.observe(player, move |this, player, cx| {
            (on_tick.borrow_mut())(this, player, cx)
        })
    };

    let weak = player.downgrade();
    let ticked = cx.observe(&clock, move |this, _, cx| {
        if let Some(player) = weak.upgrade() {
            (on_tick.borrow_mut())(this, player, cx);
        }
    });

    Subscription::join(changed, ticked)
}

pub fn observe_clock_app(
    player: &Entity<Player>,
    cx: &mut App,
    on_tick: impl FnMut(Entity<Player>, &mut App) + 'static,
) {
    let on_tick = Rc::new(RefCell::new(on_tick));
    let clock = player.read(cx).clock.clone();

    {
        let on_tick = on_tick.clone();
        cx.observe(player, move |player, cx| (on_tick.borrow_mut())(player, cx))
            .detach();
    }

    let weak = player.downgrade();
    cx.observe(&clock, move |_, cx| {
        if let Some(player) = weak.upgrade() {
            (on_tick.borrow_mut())(player, cx);
        }
    })
    .detach();
}

pub fn observe_view<V: 'static>(player: &Entity<Player>, cx: &mut Context<V>) -> Subscription {
    let mut last = player.read(cx).view();
    cx.observe(player, move |_, player, cx| {
        let now = player.read(cx).view();
        if now != last {
            last = now;
            cx.notify();
        }
    })
}

pub fn observe_output<V: 'static>(player: &Entity<Player>, cx: &mut Context<V>) -> Subscription {
    let mut last = player.read(cx).output_status();
    observe_clock(player, cx, move |_, player, cx| {
        let now = player.read(cx).output_status();
        if now != last {
            last = now;
            cx.notify();
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── A player with no device ──

    thread_local! {
        /// Holds the next open back until its sender goes.
        static HELD: RefCell<Option<mpsc::Receiver<()>>> = const { RefCell::new(None) };
    }

    /// An output nothing reads from, so the first track opens and stays at its start.
    struct Silent {
        _ring: Consumer<f32>,
    }

    impl output::OutputStream for Silent {}

    pub(super) fn open_silent(
        _: Request,
        _: Arc<Shared>,
        after: Option<output::Released>,
        woke: impl FnOnce() + Send + 'static,
    ) -> output::Opening {
        let held = HELD.take();

        output::owned(after, woke, move || {
            if let Some(held) = held {
                let _ = held.recv();
            }

            let (producer, ring) = rox_playback::rtrb::RingBuffer::new(2048);
            let (_, tap) = rox_playback::rtrb::RingBuffer::new(16);
            Ok(output::OpenOutput {
                stream: Box::new(Silent { _ring: ring }),
                negotiated: Negotiated {
                    mode: Mode::Shared,
                    device: "silent".into(),
                    sample_rate: 8000,
                    channels: 2,
                    format: "f32".into(),
                    fallback: None,
                },
                sample_rate: 8000,
                ring_frames: 1024,
                producer,
                tap,
            })
        })
    }

    /// The real engine over files of silence, with nothing read from or written to the data
    /// folder.
    struct Deck<'a> {
        player: Entity<Player>,
        music: tempfile::TempDir,
        cx: &'a mut gpui::TestAppContext,
    }

    impl<'a> Deck<'a> {
        fn new(cx: &'a mut gpui::TestAppContext) -> Self {
            // The decode thread and the opens run on threads of their own.
            cx.executor().allow_parking();

            let mut settings = Settings::default();
            settings.session.continuation = continuation::Mode::Off;
            let player = cx.new(|cx| {
                let mut player = Player::with_settings(settings, cx);
                player.meta_conn = Some(tagged(&[]).0);
                player
            });

            Deck {
                player,
                music: tempfile::tempdir().unwrap(),
                cx,
            }
        }

        fn keys(&self, names: &[&str]) -> Vec<TrackKey> {
            names
                .iter()
                .map(|name| {
                    let path = self.music.path().join(format!("{name}.wav"));
                    if !path.exists() {
                        std::fs::write(&path, silence(1.0)).unwrap();
                    }
                    TrackKey::from(path)
                })
                .collect()
        }

        fn update<R>(&mut self, act: impl FnOnce(&mut Player, &mut Context<Player>) -> R) -> R {
            self.player.update(self.cx, act)
        }

        fn whole(&mut self, names: &[&str]) {
            let keys = self.keys(names);
            self.update(|player, cx| player.play_whole(keys, cx));
        }

        fn single(&mut self, names: &[&str], start: usize) {
            let keys = self.keys(names);
            self.update(|player, cx| player.play_at(keys, start, cx));
        }

        fn enqueue(&mut self, names: &[&str]) {
            let keys = self.keys(names);
            self.update(|player, cx| player.enqueue(keys, cx));
        }

        /// The order as `history > playing next next`, with a star on what was queued by hand.
        fn order(&mut self) -> String {
            self.update(|player, _| {
                let playing = player.playing_entry();
                let entries = player.play_order().map(|(entries, _)| entries);
                let shown: Vec<String> = entries
                    .into_iter()
                    .flatten()
                    .map(|(id, key, explicit)| {
                        let name = key.path.file_stem().unwrap().to_string_lossy();
                        let mark = if playing == Some(id) { ">" } else { "" };
                        let star = if explicit { "*" } else { "" };
                        format!("{mark}{name}{star}")
                    })
                    .collect();
                shown.join(" ")
            })
        }

        /// Waits for the engine to have done everything asked of it.
        fn settles_on(&mut self, order: &str) {
            self.settles(|now| now == order);
        }

        fn settles(&mut self, wanted: impl Fn(&str) -> bool) -> String {
            let until = Instant::now() + Duration::from_secs(10);
            loop {
                self.cx.run_until_parked();
                let now = self.order();
                if wanted(&now) {
                    return now;
                }

                assert!(Instant::now() < until, "still {now:?}");
                std::thread::sleep(Duration::from_millis(5));
            }
        }

        fn shown_from(&mut self) -> Vec<Option<String>> {
            self.update(|player, _| {
                player
                    .upcoming()
                    .iter()
                    .map(|entry| player.entry_from(entry.idx).shown())
                    .map(|shown| match shown? {
                        Shown::Named(name) => Some(name.to_string()),
                        Shown::Refill => Some("refill".to_string()),
                    })
                    .collect()
            })
        }
    }

    #[test]
    fn a_refusal_is_passed_only_by_a_later_track() {
        assert!(passed(Some(1), Some(2)));
        assert!(!passed(Some(1), Some(0)), "read ahead of the playing track");
        assert!(!passed(Some(1), None));
    }

    #[gpui::test]
    fn a_refusal_names_the_source_of_the_track_it_was_about(cx: &mut gpui::TestAppContext) {
        let mut deck = Deck::new(cx);
        deck.whole(&["a1", "a2"]);
        deck.settles_on(">a1 a2");

        let error = deck.update(|player, cx| {
            let session = player.session.as_mut().unwrap();
            session.queue[1].source = Arc::from("plugin:demo");
            session.shared.publish_refusal(
                1,
                rox_playback::failure::Refused {
                    message: "Sign in first".into(),
                    link: Some(rox_playback::failure::Link {
                        url: "https://example.com/device".into(),
                        label: "Sign In".into(),
                    }),
                },
            );

            player.take_refusal(cx);
            player.play_error().cloned().unwrap()
        });
        let refusal = error.refusal.unwrap();
        assert_eq!(refusal.source, "plugin:demo");
        assert_eq!(refusal.link.unwrap().url, "https://example.com/device");
        assert_eq!(deck.update(|player, _| player.error()), Some(error.line));

        deck.whole(&["b1"]);
        deck.settles_on(">b1");
        assert_eq!(deck.update(|player, _| player.error()), None);
    }

    fn silence(secs: f64) -> Vec<u8> {
        let rate = 8000u32;
        let data = vec![0u8; (secs * f64::from(rate)) as usize * 4];
        let len = data.len() as u32;

        let mut out = Vec::with_capacity(44 + data.len());
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + len).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&rate.to_le_bytes());
        out.extend_from_slice(&(rate * 4).to_le_bytes());
        out.extend_from_slice(&4u16.to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&len.to_le_bytes());
        out.extend(data);
        out
    }

    #[gpui::test]
    fn a_whole_play_takes_the_place_of_the_queue_and_undo_brings_it_back(
        cx: &mut gpui::TestAppContext,
    ) {
        let mut deck = Deck::new(cx);
        deck.whole(&["d1", "d2", "d3"]);
        deck.settles_on(">d1 d2 d3");
        deck.enqueue(&["b1", "b2"]);
        deck.settles_on(">d1 b1* b2* d2 d3");

        deck.whole(&["a1", "a2", "a3"]);
        deck.settles_on(">a1 a2 a3");

        assert!(deck.update(|player, cx| player.undo_queue(cx)));
        deck.settles_on("d1 >a1 b1* b2* d2 d3");

        assert!(deck.update(|player, cx| player.redo_queue(cx)));
        deck.settles_on(">a1 a2 a3");
    }

    #[test]
    fn a_shuffled_album_play_can_begin_at_any_album() {
        let groups = [Some(1), Some(1), None, Some(2), Some(2), None, Some(1)];
        assert_eq!(album_starts(&groups), [0, 2, 3, 5]);
    }

    #[gpui::test]
    fn a_whole_play_with_shuffle_on_begins_anywhere_and_plays_it_all(
        cx: &mut gpui::TestAppContext,
    ) {
        let mut deck = Deck::new(cx);
        deck.update(|player, _| player.settings.session.shuffle = true);
        let names = ["a1", "a2", "a3", "a4", "a5", "a6"];

        let mut first = HashSet::new();
        for _ in 0..40 {
            deck.whole(&names);
            let order = deck.settles(|order| order.starts_with('>'));
            let mut played: Vec<&str> = order.split(' ').collect();

            // Nothing counts as heard before the track it began on.
            assert!(played[0].starts_with('>'), "{order}");
            first.insert(played[0].to_string());

            played.sort_by_key(|name| name.trim_start_matches('>').to_string());
            let all: Vec<&str> = played.iter().map(|n| n.trim_start_matches('>')).collect();
            assert_eq!(all, names);
        }
        assert!(first.len() > 1, "always began on {first:?}");
    }

    #[gpui::test]
    fn a_play_in_order_ignores_shuffle_until_it_changes(cx: &mut gpui::TestAppContext) {
        let mut deck = Deck::new(cx);
        let names: Vec<String> = (10..40).map(|ix| format!("a{ix}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();

        for mode in ShuffleMode::ALL {
            deck.update(|player, _| {
                player.settings.session.shuffle = true;
                player.settings.session.shuffle_mode = mode;
            });
            let keys = deck.keys(&names);
            deck.update(|player, cx| player.play_in_order(keys, cx));

            deck.settles_on(&format!(">{}", names.join(" ")));
            assert!(deck.update(|player, _| player.shuffle() && !player.similar_order()));
        }

        deck.update(|player, cx| player.shuffle_in_mode(ShuffleMode::Random, cx));
        let whole = format!(">{}", names.join(" "));
        deck.settles(|order| order != whole);
    }

    /// `names` in the deck's library, all on one album, `medley` of them with one grouping.
    fn with_medley(deck: &mut Deck, names: &[&str], medley: &[&str]) {
        let keys = deck.keys(names);
        deck.update(|player, _| {
            let conn = player.meta_conn.as_ref().unwrap();
            for (at, (key, name)) in keys.iter().zip(names).enumerate() {
                let grouping = if medley.contains(name) { "g" } else { "" };
                conn.execute(
                    "INSERT INTO tracks (path, title, artist, album, album_artist, genre, year,
                        track_no, disc_no, duration_ms, size, mtime, grouping)
                     VALUES (?1, ?2, 'A', 'al', 'A', 'g', 0, ?3, 1, 1000, 0, 0, ?4)",
                    params![key.path.to_str().unwrap(), name, at as i64 + 1, grouping],
                )
                .unwrap();
            }

            player.settings.session.shuffle = true;
            player.settings.session.keep_groupings = true;
        });
    }

    const EIGHT: [&str; 8] = ["a", "b", "m1", "m2", "m3", "c", "d", "e"];

    #[gpui::test]
    fn a_whole_play_keeps_groupings_together(cx: &mut gpui::TestAppContext) {
        let mut deck = Deck::new(cx);
        with_medley(&mut deck, &EIGHT, &["m1", "m2", "m3"]);

        let mut led = 0;
        for _ in 0..40 {
            deck.whole(&EIGHT);
            let order = deck.settles(|order| order.starts_with('>') && order.contains("m1 m2 m3"));
            led += usize::from(order.starts_with(">m1"));
        }
        assert!(led > 0, "one can be where a play begins");
    }

    #[gpui::test]
    fn a_track_from_the_middle_of_a_grouping_plays_on_to_its_end(cx: &mut gpui::TestAppContext) {
        let mut deck = Deck::new(cx);
        with_medley(&mut deck, &EIGHT, &["m1", "m2", "m3"]);

        for _ in 0..10 {
            deck.single(&EIGHT, 3);
            let order = deck.settles(|order| order.contains(">m2 m3 "));
            let (_, ahead) = order.split_once(">m2 m3 ").unwrap();
            assert!(order.starts_with("a b >m2"), "{order}");
            assert!(ahead.contains("m1") && !ahead.starts_with("m1"), "{order}");
        }

        // Saved and opened again, it's in the same order.
        let order = deck.order();
        let (saved, cursor, _) = deck.update(|player, _| player.queue_state()).unwrap();
        let keys: Vec<TrackKey> = saved.into_iter().map(|entry| entry.0).collect();
        deck.update(|player, cx| {
            player.start_session(keys, cursor, Some(0.0), Vec::new(), true, cx)
        });
        deck.settles_on(&order);
    }

    #[gpui::test]
    fn keep_groupings_switched_while_playing_leaves_the_track_alone(cx: &mut gpui::TestAppContext) {
        let mut deck = Deck::new(cx);
        with_medley(&mut deck, &EIGHT, &["m1", "m2", "m3"]);
        deck.update(|player, _| player.settings.session.keep_groupings = false);
        deck.single(&EIGHT, 0);
        deck.settles(|order| order.starts_with(">a"));
        deck.enqueue(&["e", "m3"]);
        deck.settles(|order| order.starts_with(">a e* m3* "));

        deck.update(|player, cx| player.set_keep_groupings(true, cx));
        deck.settles(|order| order.starts_with(">a e* m3* ") && order.contains("m1 m2 m3"));

        // An undo takes the two back out, and the grouping stays whole.
        assert!(deck.update(|player, cx| player.undo_queue(cx)));
        deck.settles(|order| {
            order.starts_with(">a ") && !order.contains('*') && order.contains("m1 m2 m3")
        });

        deck.update(|player, cx| player.set_keep_groupings(false, cx));
        deck.settles(|order| order.starts_with(">a "));
    }

    #[gpui::test]
    fn keep_groupings_leaves_a_play_in_order_alone(cx: &mut gpui::TestAppContext) {
        let mut deck = Deck::new(cx);
        let names = ["m2", "a", "m1", "b", "m3", "c"];
        with_medley(&mut deck, &names, &["m1", "m2", "m3"]);
        let keys = deck.keys(&names);
        deck.update(|player, cx| player.play_in_order(keys, cx));
        deck.settles_on(">m2 a m1 b m3 c");

        for on in [false, true] {
            deck.update(|player, cx| player.set_keep_groupings(on, cx));
            deck.enqueue(&["d"]);
            deck.settles(|order| order.contains("d*"));
            assert!(deck.order().ends_with("d* a m1 b m3 c"), "{}", deck.order());
        }
        assert!(deck.update(|player, _| player.in_order));
    }

    #[gpui::test]
    fn one_track_out_of_its_list_keeps_the_queue_behind_it(cx: &mut gpui::TestAppContext) {
        let mut deck = Deck::new(cx);
        deck.whole(&["d1", "d2"]);
        deck.settles_on(">d1 d2");
        deck.enqueue(&["b1", "b2"]);
        deck.settles_on(">d1 b1* b2* d2");

        deck.single(&["a1", "a2", "a3"], 1);
        deck.settles_on("a1 >a2 b1* b2* a3");
    }

    #[gpui::test]
    fn a_queue_made_with_nothing_playing_keeps_its_first_track(cx: &mut gpui::TestAppContext) {
        let mut deck = Deck::new(cx);
        deck.enqueue(&["b1", "b2"]);
        deck.settles_on(">b1* b2*");
        deck.single(&["a1", "a2"], 0);
        deck.settles_on(">a1 b1* b2* a2");

        // The undo of a whole play has the same first track to bring back.
        deck.update(|player, cx| player.stop(cx));
        deck.enqueue(&["b1", "b2"]);
        deck.settles_on(">b1* b2*");
        deck.whole(&["a1", "a2"]);
        deck.settles_on(">a1 a2");

        assert!(deck.update(|player, cx| player.undo_queue(cx)));
        deck.settles_on(">a1 b1* b2*");
    }

    #[gpui::test]
    fn a_second_play_while_the_output_opens_keeps_the_queue_and_its_undo(
        cx: &mut gpui::TestAppContext,
    ) {
        let mut deck = Deck::new(cx);
        deck.whole(&["d1", "d2"]);
        deck.settles_on(">d1 d2");
        deck.enqueue(&["b1", "b2"]);
        deck.settles_on(">d1 b1* b2* d2");

        let (open, held) = mpsc::channel();
        HELD.set(Some(held));
        deck.single(&["a1", "a2"], 0);
        assert!(deck.update(|player, _| player.session.is_none()), "waiting");
        deck.enqueue(&["b3"]);
        deck.single(&["c1", "c2"], 0);
        drop(open);
        deck.settles_on(">c1 b1* b2* b3* c2");

        assert!(deck.update(|player, cx| player.undo_queue(cx)));
        deck.settles_on("d1 >c1 b1* b2* d2");
    }

    #[gpui::test]
    fn a_jump_past_the_queue_takes_it_along(cx: &mut gpui::TestAppContext) {
        let mut deck = Deck::new(cx);
        deck.whole(&["a1", "a2", "a3", "a4"]);
        deck.settles_on(">a1 a2 a3 a4");
        deck.enqueue(&["b1", "b2"]);
        deck.settles_on(">a1 b1* b2* a2 a3 a4");

        deck.update(|player, _| {
            let a3 = player.upcoming()[3].id;
            player.jump_ahead(a3);
        });
        deck.settles_on("a1 a2 >a3 b1* b2* a4");
    }

    #[gpui::test]
    fn what_a_play_was_of_stays_with_its_entries(cx: &mut gpui::TestAppContext) {
        let alpha = || Some("Alpha".to_string());
        let mut deck = Deck::new(cx);
        deck.whole(&["a1", "a2", "a3"]);
        deck.update(|player, _| player.set_played_from("Alpha"));
        deck.settles_on(">a1 a2 a3");
        deck.enqueue(&["b1"]);
        deck.settles_on(">a1 b1* a2 a3");
        assert_eq!(deck.shown_from(), [None, alpha(), alpha()]);

        let saved = deck.update(|player, _| player.queue_state()).unwrap().0;
        assert_eq!(saved[0].2.name, Some("Alpha".into()));

        deck.whole(&["c1", "c2"]);
        deck.settles_on(">c1 c2");
        assert_eq!(deck.shown_from(), [None]);

        assert!(deck.update(|player, cx| player.undo_queue(cx)));
        deck.settles_on("a1 >c1 b1* a2 a3");
        assert_eq!(deck.shown_from(), [None, alpha(), alpha()]);
    }

    #[gpui::test]
    fn the_end_of_the_queue_says_what_the_settings_make_of_it(cx: &mut gpui::TestAppContext) {
        let mut deck = Deck::new(cx);
        let mut end = |mode, loops, shuffle: Option<ShuffleMode>| {
            deck.update(|player, _| {
                let session = &mut player.settings.session;
                session.continuation = mode;
                session.set_loop_mode(loops);
                session.shuffle = shuffle.is_some();
                session.shuffle_mode = shuffle.unwrap_or_default();
                player.at_the_end()
            })
        };

        use continuation::Mode::{Continue, Off, Weighted};
        assert_eq!(end(Off, LoopMode::Off, None), AtTheEnd::Stops);
        assert_eq!(end(Continue, LoopMode::All, None), AtTheEnd::Repeats);
        assert_eq!(end(Continue, LoopMode::One, None), AtTheEnd::RepeatsTrack);

        let refills = |refill| AtTheEnd::Refills(refill);
        assert_eq!(end(Continue, LoopMode::Off, None), refills(Refill::List));
        assert_eq!(
            end(Weighted, LoopMode::Off, None),
            refills(Refill::Unplayed)
        );
        assert_eq!(
            end(Continue, LoopMode::Off, Some(ShuffleMode::Random)),
            refills(Refill::Random)
        );
        assert_eq!(
            end(Continue, LoopMode::Off, Some(ShuffleMode::Albums)),
            refills(Refill::Albums)
        );
    }

    #[gpui::test]
    fn what_keep_playing_adds_is_marked_as_its_own(cx: &mut gpui::TestAppContext) {
        let mut deck = Deck::new(cx);
        deck.whole(&["a1"]);
        deck.settles_on(">a1");

        let picked = deck.keys(&["r1"]);
        deck.update(|player, cx| {
            let ids = player.splice(None, picked, None, false, false, None, false, cx);
            player.tag_refill(&ids);
        });
        deck.settles_on(">a1 r1");
        assert_eq!(deck.shown_from(), [Some("refill".to_string())]);

        let saved = deck.update(|player, _| player.queue_state()).unwrap().0;
        assert!(!saved[0].2.refill);
        assert!(saved[1].2.refill);
    }

    // ── The rest ──

    #[test]
    fn a_track_keeps_its_number_until_another_is_heard() {
        let at = |session, id| Some(EntryRef::new(session, id));
        let mut heard = TracksHeard::default();

        let first = heard.note(at(1, 0));
        assert!(first.is_some());
        assert_eq!(heard.note(None), None);
        assert_eq!(heard.note(at(1, 0)), first, "a gap isn't a new track");
        assert_ne!(heard.note(at(1, 1)), first);

        let last = heard.note(at(1, 0));
        assert_ne!(
            heard.note(at(2, 0)),
            last,
            "a new queue counts from 0 again"
        );
    }

    #[test]
    fn a_rebuilt_session_keeps_the_number_of_the_track_it_was_playing() {
        let mut heard = TracksHeard::default();
        let playing = heard.note(Some(EntryRef::new(1, 7)));

        heard.remap(&HashMap::from([(EntryRef::new(1, 7), EntryRef::new(2, 3))]));
        assert_eq!(heard.note(Some(EntryRef::new(2, 3))), playing);
    }

    use rox_library::rusqlite::{Connection, params};

    fn tagged(rows: &[(&str, &str)]) -> (Connection, Vec<i64>) {
        let conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        let mut ids = Vec::new();
        for (i, (artist, title)) in rows.iter().enumerate() {
            conn.execute(
                "INSERT INTO tracks (path, title, artist, album, album_artist, genre, year,
                    track_no, disc_no, duration_ms, size, mtime)
                 VALUES (?1, ?2, ?3, 'al', ?3, 'g', 0, 1, 1, 200000, 0, 0)",
                params![format!("/m/{i:03}.flac"), title, artist],
            )
            .unwrap();
            ids.push(conn.last_insert_rowid());
        }
        (conn, ids)
    }

    #[test]
    fn the_tap_reaches_the_feed_with_no_ui_thread_draining_it() {
        let (mut producer, consumer) = rox_playback::rtrb::RingBuffer::<f32>::new(1024);
        let feed = Arc::new(AudioFeed::new());
        let tap = Tap::start(consumer, feed.clone());

        let chunk = [0.25_f32; 512];
        for sample in chunk {
            producer.push(sample).unwrap();
        }

        let until = Instant::now() + Duration::from_secs(5);
        while feed.written() < chunk.len() as u64 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(feed.written(), chunk.len() as u64);

        // A dropped tap stops its thread, which then lets the ring go.
        drop(tap);
        let until = Instant::now() + Duration::from_secs(5);
        while !producer.is_abandoned() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(producer.is_abandoned());
    }

    #[test]
    fn a_loop_rests_after_a_still_stretch_and_starts_over_on_anything() {
        let mut pace = Pace::default();

        assert!(!pace.rests(false, 3));
        assert!(!pace.rests(false, 3));
        assert!(pace.rests(false, 3));
        assert!(pace.rests(false, 3), "and keeps resting");

        assert!(!pace.rests(true, 3));
        assert!(!pace.rests(false, 3));
        assert!(!pace.rests(false, 3));
        assert!(pace.rests(false, 3));
    }

    #[test]
    fn a_resting_tap_hears_what_starts_with_and_without_a_stir() {
        let (mut producer, consumer) = rox_playback::rtrb::RingBuffer::<f32>::new(1024);
        let feed = Arc::new(AudioFeed::new());
        let tap = Tap::start(consumer, feed.clone());

        let mut sent = 0;
        for stirs in [true, false] {
            std::thread::sleep(TAP_INTERVAL * (TAP_SETTLE + 40));

            if stirs {
                tap.stir();
            }
            for _ in 0..512 {
                producer.push(0.25).unwrap();
            }
            sent += 512;

            let until = Instant::now() + Duration::from_secs(5);
            while feed.written() < sent && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(2));
            }
            assert_eq!(feed.written(), sent);
        }
    }

    #[test]
    fn the_ab_cycle_marks_then_loops_then_clears() {
        assert_eq!(ab_step(AbState::Off, 12.0), AbStep::Pending(12.0));
        assert_eq!(
            ab_step(AbState::ASet(12.0), 18.5),
            AbStep::Send(Some((12.0, 18.5)))
        );
        assert_eq!(
            ab_step(AbState::Looping(12.0, 18.5), 14.0),
            AbStep::Send(None)
        );
        assert_eq!(ab_step(AbState::Off, 3.0), AbStep::Pending(3.0));
    }

    #[test]
    fn a_section_set_outright_is_ordered_and_floored() {
        assert_eq!(ab_section(12.0, 18.5), Some((12.0, 18.5)));
        assert_eq!(ab_section(18.5, 12.0), Some((12.0, 18.5)));
        assert_eq!(ab_section(12.0, 12.1), None);
        assert_eq!(ab_section(12.0, 12.0), None);
        assert_eq!(ab_section(-1.0, 5.0), None);
        assert_eq!(ab_section(f64::NAN, 5.0), None);
    }

    #[test]
    fn the_sleep_timer_fires_at_its_moment_and_not_before() {
        let now = Instant::now();
        let ends_at = now + Duration::from_secs(60);
        assert_eq!(sleep_step(now, Some(ends_at), false), SleepStep::Nothing);
        assert_eq!(
            sleep_step(ends_at - Duration::from_millis(1), Some(ends_at), false),
            SleepStep::Nothing
        );
        assert_eq!(sleep_step(ends_at, Some(ends_at), false), SleepStep::Arm);
        assert_eq!(
            sleep_step(ends_at + Duration::from_secs(5), Some(ends_at), false),
            SleepStep::Arm
        );
        assert_eq!(sleep_step(now, None, false), SleepStep::Nothing);
        assert_eq!(sleep_step(now, None, true), SleepStep::Nothing);
    }

    #[test]
    fn a_fired_sleep_timer_never_disarms_a_stop_already_set() {
        let now = Instant::now();
        assert_eq!(sleep_step(now, Some(now), false), SleepStep::Arm);
        assert_eq!(sleep_step(now, Some(now), true), SleepStep::Clear);
    }

    #[test]
    fn a_session_after_a_fired_stop_starts_disarmed() {
        assert!(
            !armed_after(true, true),
            "the next session starts with this"
        );
        assert!(armed_after(true, false), "armed and not yet fired");
        assert!(!armed_after(false, false));
    }

    #[test]
    fn a_sleep_timer_leaves_nothing_armed_once_its_stop_lands() {
        let ends_at = Instant::now();

        // The timer runs out with nothing armed: it arms the stop and clears itself.
        let armed = match sleep_step(ends_at, Some(ends_at), false) {
            SleepStep::Arm => true,
            step => panic!("expected the timer to arm, got {step:?}"),
        };
        let sleep: Option<Instant> = None;

        // The track ends, the stop lands.
        let armed = armed_after(armed, true);
        assert!(!armed);
        assert_eq!(sleep_step(ends_at, sleep, armed), SleepStep::Nothing);
    }

    #[test]
    fn a_second_mark_too_close_to_the_first_drops_it() {
        assert_eq!(ab_step(AbState::ASet(12.0), 12.05), AbStep::Nothing);

        assert_eq!(ab_step(AbState::ASet(12.0), 4.0), AbStep::Nothing);
    }

    #[test]
    fn a_similar_draw_leaves_the_seed_s_own_song_behind() {
        let (conn, ids) = tagged(&[
            ("Heart", "Barracuda"),
            ("Heart", "Barracuda (Live)"),
            ("Heart", "Barracuda (Live In Japan)"),
            ("Heart", "Barracuda - Live"),
            ("Heart", "Barracuda [2010 Remaster]"),
            ("Heart", "Crazy On You"),
            ("Heart", "Magic Man"),
        ]);

        let near: Vec<(i64, f32)> = ids
            .iter()
            .skip(1)
            .enumerate()
            .map(|(at, &id)| (id, 1.0 - at as f32 / 100.0))
            .collect();
        let band = one_per_song(&conn, ids[0], &HashSet::new(), &near);
        assert_eq!(
            band.iter().map(|&(id, _)| id).collect::<Vec<_>>(),
            vec![ids[5], ids[6]],
            "the draw stayed on the seed's own song"
        );
    }

    #[test]
    fn a_similar_draw_skips_a_song_the_session_already_heard() {
        let (conn, ids) = tagged(&[
            ("Heart", "Barracuda"),
            ("Heart", "Crazy On You (Live)"),
            ("Heart", "Magic Man"),
        ]);
        let near: Vec<(i64, f32)> = vec![(ids[1], 0.9), (ids[2], 0.8)];

        let seen: HashSet<i64> = [ids[1]].into_iter().collect();
        let band = one_per_song(&conn, ids[0], &seen, &near);
        assert_eq!(
            band.iter().map(|&(id, _)| id).collect::<Vec<_>>(),
            vec![ids[2]]
        );
    }

    #[test]
    fn a_similar_draw_on_nothing_but_copies_still_plays() {
        let (conn, ids) = tagged(&[
            ("Heart", "Barracuda"),
            ("Heart", "Barracuda (Live)"),
            ("Heart", "Barracuda - Live"),
        ]);
        let near: Vec<(i64, f32)> = vec![(ids[1], 0.99), (ids[2], 0.98)];
        assert_eq!(one_per_song(&conn, ids[0], &HashSet::new(), &near).len(), 2);
    }

    #[test]
    fn the_ordering_reads_a_song_identity_per_queue_entry() {
        let (conn, ids) = tagged(&[
            ("Heart", "Barracuda"),
            ("Heart", "Barracuda (Live)"),
            ("", ""),
        ]);
        let ranked = vec![(10u64, ids[1], 0.9), (11u64, ids[2], 0.8)];
        let (held, songs) = entry_songs(&conn, &[ids[0], ids[2]], &ranked);
        assert_eq!(held.len(), 1, "a tagged seed has an identity");
        assert_eq!(songs.get(&10), Some(&held[0]), "the live take is the song");
        assert!(!songs.contains_key(&11), "an untagged row has no identity");
    }

    #[test]
    fn the_band_opens_up_with_each_skip_in_a_run() {
        assert_eq!(skip_band(0), 1, "settled radio plays the nearest track");
        assert_eq!(skip_band(1), 4);
        assert_eq!(skip_band(2), 16);
        assert_eq!(skip_band(3), 64);

        let mut last = 0;
        for skips in 0..64 {
            let band = skip_band(skips);
            assert!(band >= last, "band never narrows mid-run");
            last = band;
        }
    }

    #[test]
    fn shuffling_the_head_leaves_the_ranking_behind_it() {
        let ranked: Vec<u64> = (0..20).collect();
        let mut ids = ranked.clone();
        shuffle_head(&mut ids, 5);
        assert_eq!(
            &ids[5..],
            &ranked[5..],
            "the tail past the band is untouched"
        );
        let mut head = ids[..5].to_vec();
        head.sort();
        assert_eq!(head, ranked[..5], "the band holds the same entries");
    }

    #[test]
    fn a_random_draw_stays_inside_the_playing_view() {
        let all = vec![1, 2, 3, 4, 5];
        let view = continuation::Scope::View(vec![7, 8].into());
        assert_eq!(random_pool(&view, &all), &[7, 8]);
        assert_eq!(
            random_pool(&continuation::Scope::Library, &all),
            all.as_slice()
        );

        let single = continuation::Scope::View(vec![7].into());
        assert_eq!(random_pool(&single, &all), &[7]);
    }

    #[test]
    fn an_empty_view_falls_back_to_the_library() {
        let all = vec![1, 2, 3];
        let empty = continuation::Scope::View(Vec::new().into());
        assert_eq!(random_pool(&empty, &all), all.as_slice());
        assert!(random_pool(&empty, &[]).is_empty());
    }

    #[test]
    fn a_random_draw_brings_the_run_around_it() {
        assert_eq!(run_window(0, 40), (0, 40));
        assert_eq!(run_window(39, 40), (0, 40));

        let len = QUEUE_CAP * 3;

        let (lo, hi) = run_window(len / 2, len);
        assert_eq!((lo, hi), (len / 2 - QUEUE_CAP / 2, len / 2 + QUEUE_CAP / 2));
        assert_eq!(run_window(10, len), (0, QUEUE_CAP));

        let (lo, hi) = run_window(len - 1, len);
        assert_eq!((lo, hi), (len - QUEUE_CAP, len));
        for at in [0, 1, QUEUE_CAP, len / 2, len - 2, len - 1] {
            let (lo, hi) = run_window(at, len);
            assert!(
                lo <= at && at < hi,
                "the draw at {at} sits outside {lo}..{hi}"
            );
            assert_eq!(hi - lo, QUEUE_CAP, "a full window either side of {at}");
        }
    }

    #[test]
    fn a_random_draw_avoids_what_the_session_has_held() {
        let pool = vec![1, 2, 3, 4, 5];
        let seen: HashSet<i64> = [1, 2, 4, 5].into_iter().collect();
        for _ in 0..32 {
            assert_eq!(draw_at(&pool, &seen), Some(2), "3 is the one fresh track");
        }

        let all: HashSet<i64> = pool.iter().copied().collect();
        for _ in 0..32 {
            let at = draw_at(&pool, &all).expect("an exhausted pool still draws");
            assert!(at < pool.len());
        }
        assert_eq!(draw_at(&[], &seen), None);
    }

    #[test]
    fn the_similar_band_skips_heard_neighbours_until_it_runs_out() {
        let near = vec![(10, 0.9), (11, 0.8), (12, 0.7)];
        let seen: HashSet<i64> = [10, 12].into_iter().collect();
        assert_eq!(fresh_band(&near, &seen), vec![11]);

        let all: HashSet<i64> = [10, 11, 12].into_iter().collect();
        assert_eq!(fresh_band(&near, &all), vec![10, 11, 12]);

        assert!(fresh_band(&[], &seen).is_empty());
    }

    #[test]
    fn the_heard_ring_stops_the_bounce_between_two_neighbours() {
        let mut heard = VecDeque::new();

        remember_held(&mut heard, [1].into_iter());
        let pool = [Some(2)];
        let seen: HashSet<i64> = pool
            .iter()
            .flatten()
            .copied()
            .chain(heard.iter().copied())
            .collect();

        let band = vec![(1, 0.95), (3, 0.9)];
        assert_eq!(fresh_band(&band, &seen), vec![3], "the press walks on");
    }

    #[test]
    fn the_heard_ring_dedupes_and_evicts_oldest_first() {
        let mut heard = VecDeque::new();
        remember_held(&mut heard, [1, 2, 3].into_iter());
        remember_held(&mut heard, [2].into_iter());
        assert_eq!(heard.iter().copied().collect::<Vec<_>>(), vec![1, 3, 2]);
        remember_held(&mut heard, (0..HEARD_CAP as i64).map(|i| 100 + i));
        assert_eq!(heard.len(), HEARD_CAP, "the ring never grows past the cap");
        assert!(!heard.contains(&1), "the oldest aged out first");
        assert_eq!(heard.back(), Some(&(100 + HEARD_CAP as i64 - 1)));

        // Two passes over a library: only the end of the last one is worth keeping.
        let library = HEARD_CAP as i64 * 60;
        remember_held(&mut heard, (0..library).chain(0..library));
        assert!(
            heard
                .iter()
                .copied()
                .eq(library - HEARD_CAP as i64..library)
        );
    }

    #[test]
    fn a_random_index_lands_inside_the_pool() {
        for len in 1..16 {
            for _ in 0..64 {
                assert!(random_index(len) < len);
            }
        }
    }

    #[test]
    fn the_trigger_fires_inside_the_floor_and_not_above_it() {
        assert!(!queue_running_dry(19, LoopMode::Off));

        assert!(!queue_running_dry(3, LoopMode::Off));
        assert!(queue_running_dry(2, LoopMode::Off));
        assert!(queue_running_dry(1, LoopMode::Off));

        assert!(queue_running_dry(0, LoopMode::Off));
    }

    #[test]
    fn a_pause_or_an_armed_stop_keeps_the_queue_from_growing() {
        assert!(continuation_wanted(true, false));
        assert!(!continuation_wanted(false, false), "a paused queue");
        assert!(
            !continuation_wanted(true, true),
            "stop-after is armed, so the queue stays as it is"
        );
        assert!(!continuation_wanted(false, true));
    }

    #[test]
    fn only_a_state_change_wakes_the_player() {
        assert_eq!(pump_wake(true, true, false), Wake::Player, "a handover");
        assert_eq!(pump_wake(true, false, false), Wake::Player, "a pause");
        assert_eq!(pump_wake(false, true, false), Wake::Clock, "audio moving");
        assert_eq!(pump_wake(false, false, true), Wake::Clock, "a paused seek");
        assert_eq!(pump_wake(false, false, false), Wake::Nobody, "paused");
    }

    #[test]
    fn a_played_out_queue_is_not_playing() {
        assert!(audible(true, false), "a track playing");
        assert!(!audible(true, true), "the engine's flag is still up");
        assert!(!audible(false, false), "a pause");
        assert!(!audible(false, true), "an ended queue after stop-after");
    }

    #[test]
    fn engaging_the_similar_order_draws_without_waiting_for_the_floor() {
        assert!(similar_draw_now(
            continuation::Mode::Continue,
            true,
            true,
            false
        ));
        assert!(similar_draw_now(
            continuation::Mode::Weighted,
            true,
            true,
            false
        ));

        assert!(!similar_draw_now(
            continuation::Mode::Continue,
            false,
            true,
            false
        ));
    }

    #[test]
    fn the_similar_draw_respects_off_and_the_transport() {
        assert!(!similar_draw_now(
            continuation::Mode::Off,
            true,
            true,
            false
        ));
        assert!(
            continuation::provider(continuation::Mode::Off, continuation::Order::Similar).is_none()
        );
        assert!(!similar_draw_now(
            continuation::Mode::Continue,
            true,
            false,
            false
        ));
        assert!(!similar_draw_now(
            continuation::Mode::Continue,
            true,
            true,
            true
        ));
    }

    #[test]
    fn a_natural_boundary_leaves_an_anchored_order_alone() {
        assert!(!reseed_at_boundary(true, true, false, 7, Some(6)));
    }

    #[test]
    fn a_boundary_with_no_anchor_reseeds_the_ordering() {
        assert!(reseed_at_boundary(true, false, false, 7, Some(6)));

        assert!(!reseed_at_boundary(true, false, false, 7, Some(7)));
        assert!(!reseed_at_boundary(false, false, false, 7, Some(6)));

        assert!(!reseed_at_boundary(true, false, false, 0, None));
    }

    const MODEL: &str = "test-vectors-1";

    /// Tracks with vectors a twelfth of a turn apart, so the nearest to one are beside it.
    fn dial() -> (Connection, Vec<i64>) {
        let titles: Vec<String> = (0..12)
            .map(|at| format!("Song {}", (b'a' + at) as char))
            .collect();
        let rows: Vec<(&str, &str)> = titles
            .iter()
            .map(|title| ("Heart", title.as_str()))
            .collect();
        let (conn, ids) = tagged(&rows);
        embeddings::init_schema(&conn).unwrap();

        for (step, &id) in ids.iter().enumerate() {
            let angle = step as f32 / ids.len() as f32 * std::f32::consts::TAU;
            embeddings::upsert(&conn, id, MODEL, &[angle.cos(), angle.sin()]).unwrap();
        }
        (conn, ids)
    }

    #[test]
    fn the_tail_ranks_from_the_anchor_whatever_is_playing() {
        let (conn, ids) = dial();
        let tail = vec![(10, ids[6]), (11, ids[4]), (12, ids[1]), (13, ids[2])];

        for playing in [ids[0], ids[5]] {
            let ranked = rank_tail(&conn, ids[0], Some(playing), MODEL, tail.clone());
            assert_eq!(ranked, Some(vec![12, 13, 11, 10]));
        }
    }

    #[test]
    fn other_takes_of_the_pick_and_the_playing_song_wait() {
        let (conn, ids) = dial();
        for (id, title) in [(ids[1], "Song a (Live)"), (ids[2], "Song f (Live)")] {
            conn.execute(
                "UPDATE tracks SET title = ?2 WHERE id = ?1",
                params![id, title],
            )
            .unwrap();
        }

        let tail = vec![(10, ids[1]), (11, ids[2]), (12, ids[3])];
        let ranked = rank_tail(&conn, ids[0], Some(ids[5]), MODEL, tail);
        assert_eq!(ranked.unwrap()[0], 12);
    }

    #[test]
    fn the_playing_track_stands_in_for_an_anchor_with_no_vector() {
        let (conn, ids) = dial();
        let (bare, other) = (Some(ids[0]), Some(ids[1]));
        assert_eq!(similar_seed(&conn, bare, other, MODEL), bare);
        assert_eq!(similar_seed(&conn, None, other, MODEL), other);

        conn.execute(
            "DELETE FROM embeddings WHERE track_id = ?1",
            params![ids[0]],
        )
        .unwrap();
        assert_eq!(similar_seed(&conn, bare, other, MODEL), other);
        assert_eq!(similar_seed(&conn, bare, bare, MODEL), None);
    }

    #[gpui::test]
    fn the_anchor_moves_with_a_pick_and_stays_through_a_track_change(
        cx: &mut gpui::TestAppContext,
    ) {
        let mut deck = Deck::new(cx);
        let names = ["a", "b", "c", "d"];
        with_medley(&mut deck, &names, &[]);
        deck.update(|player, _| player.settings.session.shuffle = false);

        deck.single(&names, 1);
        deck.settles_on("a >b c d");
        let ids = deck.update(|player, _| player.pool_ids.clone());
        assert!(ids[1].is_some());

        let anchor = |deck: &mut Deck| {
            deck.update(|player, cx| {
                player.reseed_on_boundary(cx);
                player.anchor.get()
            })
        };
        assert_eq!(anchor(&mut deck), ids[1], "where the play began");

        deck.update(|player, cx| player.next(cx));
        deck.settles_on("a b >c d");
        assert_eq!(anchor(&mut deck), ids[1], "a skip isn't a pick");

        deck.update(|player, _| {
            let next = player.upcoming()[0].id;
            player.jump_to(next);
        });
        deck.settles_on("a b c >d");
        assert_eq!(anchor(&mut deck), ids[3], "a jump is");

        let keys = deck.keys(&["a"]);
        deck.update(|player, cx| player.play_now(keys, cx));
        deck.settles_on("a b c d >a*");
        assert_eq!(anchor(&mut deck), ids[0], "and so is a play into the queue");
    }

    #[test]
    fn a_skip_pays_for_the_boundary_it_causes() {
        assert!(!reseed_at_boundary(true, false, true, 7, Some(6)));

        assert!(reseed_at_boundary(true, false, false, 8, Some(7)));
    }

    #[test]
    fn a_skips_claim_covers_the_boundary_that_beats_it() {
        let claim = SkipReseed::InFlight { passed: false };
        let (claim, paid) = claim.spend();
        assert!(paid, "the boundary is the skip's, ranked or not yet");
        assert_eq!(claim, SkipReseed::InFlight { passed: true });

        assert_eq!(claim.landed(), SkipReseed::Idle);
        assert!(!SkipReseed::Idle.spend().1, "so the next one re-seeds");
    }

    #[test]
    fn a_skips_claim_waits_when_the_ranking_lands_first() {
        let claim = SkipReseed::InFlight { passed: false }.landed();
        assert_eq!(claim, SkipReseed::Ready);
        let (claim, paid) = claim.spend();
        assert!(paid, "already ranked at the band the run earned");
        assert_eq!(claim, SkipReseed::Idle, "and only for the one boundary");
    }

    #[test]
    fn a_ranking_that_gives_up_hands_the_boundary_back() {
        let (claim, owed) = SkipReseed::InFlight { passed: true }.abandon();
        assert!(owed, "the pump declined for an order that never arrived");
        assert_eq!(claim, SkipReseed::Idle);

        let (claim, owed) = SkipReseed::InFlight { passed: false }.abandon();
        assert!(!owed);
        assert!(!claim.spend().1);
    }

    #[test]
    fn previous_fills_backward_only_from_the_front_with_no_loop() {
        use continuation::Mode as Continuation;

        assert!(rewinds_from(0, LoopMode::Off, Continuation::Continue));
        assert!(rewinds_from(0, LoopMode::Off, Continuation::Weighted));
        assert!(!rewinds_from(1, LoopMode::Off, Continuation::Continue));
        assert!(!rewinds_from(5, LoopMode::Off, Continuation::Continue));
        assert!(!rewinds_from(0, LoopMode::Off, Continuation::Off));
        assert!(!rewinds_from(0, LoopMode::All, Continuation::Continue));
        assert!(!rewinds_from(0, LoopMode::One, Continuation::Continue));
    }

    #[test]
    fn loop_suppresses_the_trigger_at_any_distance() {
        for mode in [LoopMode::All, LoopMode::One] {
            assert!(!queue_running_dry(0, mode));
            assert!(!queue_running_dry(1, mode));
            assert!(!queue_running_dry(19, mode));
        }
    }

    #[test]
    fn a_band_of_one_or_wider_than_the_queue_is_safe() {
        let ranked: Vec<u64> = (0..5).collect();
        let mut ids = ranked.clone();
        shuffle_head(&mut ids, 1);
        assert_eq!(ids, ranked);
        shuffle_head(&mut ids, 0);
        assert_eq!(ids, ranked);
        let mut wide = ranked.clone();
        shuffle_head(&mut wide, 999);
        wide.sort();
        assert_eq!(wide, ranked);
        let mut empty: Vec<u64> = Vec::new();
        shuffle_head(&mut empty, 4);
        assert!(empty.is_empty());
    }

    #[test]
    fn cue_tracks_of_one_image_share_an_album_group() {
        let mut conn = rox_library::rusqlite::Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        let image = "/m/Album/disc.flac";
        store::insert_batch(
            &mut conn,
            &[
                cue_row(image, 1, 0, Some(180_000)),
                cue_row(image, 2, 180_000, Some(400_000)),
                cue_row(image, 3, 400_000, None),
                other_album_row("/m/Other/loose.flac"),
            ],
        )
        .unwrap();

        let keys = [
            TrackKey {
                source: rox_library::cue::local(),
                path: PathBuf::from(image),
                sub: 1,
            },
            TrackKey {
                source: rox_library::cue::local(),
                path: PathBuf::from(image),
                sub: 2,
            },
            TrackKey {
                source: rox_library::cue::local(),
                path: PathBuf::from(image),
                sub: 3,
            },
            TrackKey::from(PathBuf::from("/m/Other/loose.flac")),
        ];
        let meta = resolve_queue_meta(Some(&conn), &keys);

        assert!(meta.groups[0].is_some(), "a cue track is grouped at all");
        assert_eq!(
            meta.groups[0], meta.groups[1],
            "tracks 1 and 2 of one rip are the same album"
        );
        assert_eq!(meta.groups[1], meta.groups[2]);
        assert_ne!(
            meta.groups[2], meta.groups[3],
            "a track off another record is not"
        );

        assert_eq!(
            meta.spans[0],
            Some(Span {
                start_ms: 0,
                end_ms: Some(180_000)
            })
        );
        assert_eq!(
            meta.spans[2],
            Some(Span {
                start_ms: 400_000,
                end_ms: None
            }),
            "the last track of an image runs to the file's own end"
        );
        assert_eq!(meta.spans[3], None, "a plain file plays whole");
        assert_eq!(meta.ids.len(), 4);
        assert!(meta.ids.iter().all(|id| id.is_some()));
        assert_ne!(meta.ids[0], meta.ids[1], "each cue track is its own row");
    }

    #[test]
    fn a_missing_database_defaults_every_key() {
        let keys = [
            TrackKey::from(PathBuf::from("/m/a.flac")),
            TrackKey {
                source: rox_library::cue::local(),
                path: PathBuf::from("/m/disc.flac"),
                sub: 4,
            },
        ];
        let meta = resolve_queue_meta(None, &keys);
        assert_eq!(meta.groups, vec![None, None]);
        assert_eq!(meta.ids, vec![None, None]);
        assert_eq!(meta.spans, vec![None, None]);
        assert_eq!(meta.gains.len(), 2);
    }

    #[test]
    fn a_remote_key_resolves_through_the_source_that_authorizes_it() {
        let mut conn = rox_library::rusqlite::Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();

        let source = "test:resolve-authorizes";
        let mut row = album_row("sg-1", "Album");
        row.remote_url = "https://srv/rest/stream.view?id=sg-1&format=raw".into();
        store::upsert_source_rows(&mut conn, source, &[row]).unwrap();

        crate::sources_registry::install(
            source,
            Box::new(|remote| {
                remote.headers.push(("X-Test".into(), "1".into()));
                remote.url = format!("{}&t=tok&s=salt", remote.url);
            }),
        );

        let key = TrackKey {
            source: rox_library::cue::source_id(source),
            path: PathBuf::from("sg-1"),
            sub: 0,
        };
        let locators = resolve_locators(Some(&conn), std::slice::from_ref(&key));

        let pruned = TrackKey {
            path: PathBuf::from("gone"),
            ..key
        };
        let missing = resolve_locators(Some(&conn), &[pruned]);

        crate::sources_registry::forget(source);

        match &locators[0] {
            Locator::Remote(remote) => {
                assert_eq!(
                    remote.url,
                    "https://srv/rest/stream.view?id=sg-1&format=raw&t=tok&s=salt"
                );
                assert_eq!(
                    remote.headers,
                    vec![("X-Test".to_string(), "1".to_string())]
                );
            }
            other => panic!("a remote row resolved to {other:?}"),
        }

        match &missing[0] {
            Locator::Remote(remote) => assert!(remote.url.is_empty()),
            other => panic!("a pruned row resolved to {other:?}"),
        }
    }

    #[test]
    fn a_plugin_key_resolves_to_its_stream_without_the_authorize_table() {
        let mut conn = rox_library::rusqlite::Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();

        let source = "plugin:resolve-passes";
        let mut row = album_row("album/a.flac", "Album");
        row.remote_live = true;
        store::upsert_source_rows(&mut conn, source, &[row]).unwrap();

        crate::sources_registry::install(
            source,
            Box::new(|remote| remote.url = "https://nowhere".into()),
        );

        let key = TrackKey {
            source: rox_library::cue::source_id(source),
            path: PathBuf::from("album/a.flac"),
            sub: 0,
        };
        let locators = resolve_locators(Some(&conn), std::slice::from_ref(&key));

        let pruned = TrackKey {
            path: PathBuf::from("gone"),
            ..key
        };
        let missing = resolve_locators(Some(&conn), &[pruned]);

        crate::sources_registry::forget(source);

        assert_eq!(
            locators[0],
            Locator::Plugin(rox_library::locator::PluginStream {
                source: source.into(),
                key: "album/a.flac".into(),
                live: true,
                duration_ms: Some(180_000),
            })
        );
        assert!(live_flags(&locators)[0]);
        assert!(!seeks_on_restore(&locators[0]));

        match &missing[0] {
            Locator::Remote(remote) => assert!(remote.url.is_empty()),
            other => panic!("a pruned row resolved to {other:?}"),
        }
    }

    #[test]
    fn an_unknown_key_queues_as_a_placeholder() {
        let conn = rox_library::rusqlite::Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        let id = rox_library::unknown::row(&conn, "Artist", "Song", "").unwrap();
        let key = store::key_for_id(&conn, id).unwrap().unwrap();

        let locators = resolve_locators(Some(&conn), std::slice::from_ref(&key));
        assert_eq!(locators, [Locator::Placeholder]);
        assert!(!live_flags(&locators)[0]);

        let meta = resolve_queue_meta(Some(&conn), &[key]);
        assert_eq!(meta.ids, [Some(id)]);
    }

    fn album_row(path: &str, album: &str) -> rox_library::TrackRow {
        rox_library::TrackRow {
            remote_url: String::new(),
            remote_live: false,
            title_sort: String::new(),
            artist_sort: String::new(),
            album_artist_sort: String::new(),
            album_sort: String::new(),
            path: path.to_string(),
            sub: 0,
            cue: None,
            title: "Song".into(),
            artist: "X".into(),
            album_artist: "X".into(),
            album: album.to_string(),
            genre: String::new(),
            comment: String::new(),
            composer: String::new(),
            recording_id: String::new(),
            isrc: String::new(),
            month: 0,
            day: 0,
            year: 0,
            disc_no: 0,
            track_no: 0,
            duration_ms: 180_000,
            codec: "flac".into(),
            bitrate_kbps: 0,
            sample_rate_hz: 0,
            bit_depth: 0,
            rating: 0,
            replay_gain: Default::default(),
            bpm: None,
            size: 0,
            mtime: 0,
            ..Default::default()
        }
    }

    fn other_album_row(path: &str) -> rox_library::TrackRow {
        album_row(path, "Other")
    }

    fn cue_row(path: &str, sub: u16, start_ms: u32, end_ms: Option<u32>) -> rox_library::TrackRow {
        rox_library::TrackRow {
            remote_url: String::new(),
            remote_live: false,
            sub,
            track_no: sub,
            cue: Some(rox_library::CueSlice {
                cue_path: "/m/Album/disc.cue".into(),
                span: Span { start_ms, end_ms },
            }),
            ..album_row(path, "Album")
        }
    }

    fn title(artist: &str, song: &str) -> IcyTitle {
        IcyTitle {
            artist: artist.into(),
            title: song.into(),
        }
    }

    #[test]
    fn the_song_clock_counts_the_song_not_the_listen() {
        assert_eq!(song_clock(930.0, Some(870.0)), 60.0);
        assert_eq!(song_clock(930.0, None), 930.0);
        assert_eq!(song_clock(869.5, Some(870.0)), 0.0);
    }

    #[test]
    fn a_seek_into_a_song_reads_the_song_off_the_buffer() {
        let shift = |song_secs| {
            Some(Shift {
                behind_secs: 300.0,
                window_secs: 600.0,
                cap_secs: 600.0,
                bytes_per_sec: 16_000.0,
                song_secs,
                song_len_secs: None,
            })
        };

        let start = song_start_of(930.0, shift(Some(45.0)), Some(870.0));
        assert_eq!(song_clock(930.0, start), 45.0);

        let start = song_start_of(930.0, shift(None), Some(870.0));
        assert_eq!(song_clock(930.0, start), 60.0);

        assert_eq!(song_start_of(930.0, None, None), None);
    }

    #[test]
    fn a_step_through_a_station_stays_inside_its_buffer() {
        let at = |behind_secs| Shift {
            behind_secs,
            window_secs: 600.0,
            cap_secs: 600.0,
            bytes_per_sec: 16_000.0,
            song_secs: None,
            song_len_secs: None,
        };

        assert_eq!(live_step_target(5.0, &at(300.0)), Some(295.0));
        assert_eq!(live_step_target(-5.0, &at(300.0)), Some(305.0));

        assert_eq!(live_step_target(5.0, &at(3.0)), Some(0.0));

        assert_eq!(live_step_target(-5.0, &at(597.0)), Some(600.0));

        assert_eq!(live_step_target(5.0, &at(0.0)), None);
        assert_eq!(live_step_target(-5.0, &at(600.0)), None);

        assert_eq!(live_step_target(-0.025, &at(300.0)), None);
    }

    #[test]
    fn a_republished_title_does_not_restart_the_song() {
        let standing = SongStart {
            idx: 3,
            rev: 7,
            title: title("Boards of Canada", "Roygbiv"),
            at_secs: 870.0,
            from_start: true,
        };

        assert!(starts_new_song(None, 3, &standing.title));
        assert!(!starts_new_song(
            Some(&standing),
            3,
            &title("Boards of Canada", "Roygbiv")
        ));
        assert!(starts_new_song(
            Some(&standing),
            3,
            &title("Boards of Canada", "Olson")
        ));

        assert!(starts_new_song(
            Some(&standing),
            4,
            &title("Boards of Canada", "Roygbiv")
        ));
    }

    #[test]
    fn only_a_watched_turnover_counts_as_a_song_start() {
        let record = |from_start| SongStart {
            idx: 3,
            rev: 7,
            title: title("Boards of Canada", "Roygbiv"),
            at_secs: 870.0,
            from_start,
        };

        assert!(song_heard_from_start(Some(&record(true)), true, 3, 900.0));

        assert!(!song_heard_from_start(Some(&record(false)), true, 3, 900.0));

        assert!(!song_heard_from_start(Some(&record(true)), true, 3, 800.0));

        assert!(!song_heard_from_start(Some(&record(true)), true, 4, 900.0));
        assert!(!song_heard_from_start(Some(&record(true)), false, 3, 900.0));
        assert!(!song_heard_from_start(None, true, 3, 900.0));
    }

    fn station(url: &str) -> TrackKey {
        TrackKey {
            source: rox_library::cue::source_id(rox_library::stations::SOURCE),
            path: PathBuf::from(url),
            sub: 0,
        }
    }

    fn remote(url: &str, live: bool) -> Locator {
        Locator::Remote(rox_library::locator::Remote {
            url: url.into(),
            headers: Vec::new(),
            hint: String::new(),
            live,
        })
    }

    #[test]
    fn a_restore_seeks_to_everything_but_a_stream() {
        assert!(seeks_on_restore(&Locator::Local(PathBuf::from(
            "/m/a.flac"
        ))));
        assert!(seeks_on_restore(&remote(
            "https://srv/rest/stream?id=1",
            false
        )));
        assert!(!seeks_on_restore(&remote(
            "https://stream.example/live",
            true
        )));
    }

    #[test]
    fn only_an_all_station_batch_replaces_the_queue() {
        let live = station("https://stream.example/live");
        let jazz = station("https://stream.example/jazz");
        let file = TrackKey::from(PathBuf::from("/m/a.flac"));
        let served = TrackKey {
            source: rox_library::cue::source_id("subsonic:home"),
            path: PathBuf::from("tr-1042"),
            sub: 0,
        };

        assert!(replaces_queue(std::slice::from_ref(&live)));
        assert!(replaces_queue(&[live.clone(), jazz]));

        assert!(!replaces_queue(&[]));

        assert!(!replaces_queue(std::slice::from_ref(&file)));
        assert!(!replaces_queue(&[served]));
        assert!(!replaces_queue(&[live.clone(), file.clone()]));
        assert!(!replaces_queue(&[file, live]));
    }

    #[test]
    fn moved_keys_follow_the_file() {
        let old = PathBuf::from("/m/a/t3.flac");
        let new = PathBuf::from("/m/Artist/Album/03 - Song.flac");
        let other = TrackKey::from(PathBuf::from("/m/a/t4.flac"));
        let served = TrackKey {
            source: rox_library::cue::source_id("subsonic:1"),
            path: old.clone(),
            sub: 0,
        };
        let mut keys = vec![
            TrackKey::from(old.clone()),
            other.clone(),
            served.clone(),
            TrackKey::from(old.clone()),
        ];

        let moved = HashMap::from([(&old, &new)]);
        assert_eq!(follow_moved_keys(&mut keys, &moved), vec![0, 3]);

        assert_eq!(keys[0].path, new);
        assert_eq!(keys[1], other);
        assert_eq!(keys[2], served);
        assert_eq!(keys[3].path, new);
    }
}
