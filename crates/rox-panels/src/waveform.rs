use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use gpui::{
    AnyElement, App, BorderStyle, Bounds, Context, Div, Entity, EventEmitter, FocusHandle,
    Focusable, MouseButton, Pixels, Rgba, SharedString, Subscription, WeakEntity, Window, canvas,
    div, fill, point, prelude::*, px, size,
};
use gpui_component::Sizable as _;
use gpui_component::color_picker::{ColorPicker, ColorPickerEvent, ColorPickerState};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use rox_dock::{Panel, PanelEvent, TabPanel};
use rox_library::bookmarks::Bookmark;
use rox_library::cue::TrackKey;
use rox_library::peaks::{PeakBin, PeakLanes};
use rox_panel_api::{cue_ui, position_bound};
use rox_panel_kit::expr::Expr;
use rox_services::cues::{Cue, CuesChanged};
use serde::{Deserialize, Serialize};

use rox_playback::growing::Growing;
use rox_playback::{LiveGap, StreamState, engine};
use rox_viz::AudioFeed;

use crate::assets::icons;
use crate::bookmark_ui;
use crate::catalog::LibraryEvent;
use crate::design::{palette, tokens};
use crate::panel::{
    self, AppState, PageBody, PanelChrome, PanelSettings, Query, ScrubState, Section,
    choices_shared, toggle,
};
use crate::panel_settings;
use crate::peaks;
use crate::settings::ui as settings_ui;
use crate::spectrum::{CURVE_DEFAULT, Gradient, gradient_choices, ramp_color};
use crate::transport::seek::{self, live_tint};

const PEAK_BINS: usize = 2048;

const LIVE_SECS_DEFAULT: f32 = 8.0;
const LIVE_SECS_MIN: f32 = 2.0;
const LIVE_SECS_MAX: f32 = 30.0;

const LIVE_COLS: usize = 256;

const LIVE_MOTION_DEFAULT: &str = "0.5 * sin(6.28 * x - 1.2 * t) + 0.25 * sin(12.6 * x + 0.7 * t)";

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LiveMode {
    Off,
    Trace,
    #[default]
    Motion,
}

impl<'de> Deserialize<'de> for LiveMode {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Name;

        impl serde::de::Visitor<'_> for Name {
            type Value = LiveMode;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("off, trace, or motion")
            }

            fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<LiveMode, E> {
                Ok(match value {
                    "off" => LiveMode::Off,
                    "trace" => LiveMode::Trace,
                    _ => LiveMode::default(),
                })
            }
        }

        deserializer.deserialize_str(Name)
    }
}

fn live_mode_choices() -> [(SharedString, LiveMode); 3] {
    [
        (rox_i18n::t!("panel-size-off"), LiveMode::Off),
        (rox_i18n::t!("waveform-live-trace"), LiveMode::Trace),
        (rox_i18n::t!("waveform-live-motion"), LiveMode::Motion),
    ]
}

const BAR_W_MIN: f32 = 1.0;
const BAR_W_MAX: f32 = 12.0;
const BAR_GAP_MAX: f32 = 8.0;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WaveformConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    pub bar_width: f32,
    pub bar_gap: f32,
    pub outline: bool,
    pub loudness: bool,
    pub shade_played: bool,
    pub split_bars: bool,
    pub played_bars: String,
    pub unplayed_bars: String,
    pub gradient: Gradient,
    pub gradient_lo: String,
    pub gradient_hi: String,
    pub split_channels: bool,
    pub scrobble_marker: bool,
    pub bookmarks: bool,
    pub live_secs: f32,
    pub live: LiveMode,
    pub live_motion: String,
}

impl Default for WaveformConfig {
    fn default() -> Self {
        WaveformConfig {
            chrome: PanelChrome::default(),
            bar_width: tokens::BAR_W,
            bar_gap: tokens::BAR_GAP,
            outline: false,
            loudness: false,
            shade_played: true,
            split_bars: false,
            played_bars: SIDE_DEFAULTS[0].into(),
            unplayed_bars: SIDE_DEFAULTS[1].into(),
            gradient: Gradient::default(),
            gradient_lo: "#22aa44".into(),
            gradient_hi: "#dd3322".into(),
            split_channels: false,
            scrobble_marker: false,
            bookmarks: true,
            live_secs: LIVE_SECS_DEFAULT,
            live: LiveMode::default(),
            live_motion: LIVE_MOTION_DEFAULT.into(),
        }
    }
}

pub fn builtin_presets() -> Vec<(&'static str, WaveformConfig)> {
    vec![
        (
            "waveform-preset-progress",
            WaveformConfig {
                bar_width: 2.0,
                bar_gap: 1.0,
                split_bars: true,
                shade_played: false,
                ..WaveformConfig::default()
            },
        ),
        (
            "waveform-preset-solid",
            WaveformConfig {
                bar_width: 1.0,
                bar_gap: 0.0,
                loudness: true,
                gradient: Gradient::Theme,
                ..WaveformConfig::default()
            },
        ),
        (
            "waveform-preset-outline",
            WaveformConfig {
                bar_width: 2.0,
                bar_gap: 0.0,
                outline: true,
                loudness: true,
                shade_played: false,
                ..WaveformConfig::default()
            },
        ),
        (
            "waveform-preset-stereo",
            WaveformConfig {
                bar_width: 2.0,
                bar_gap: 1.0,
                split_channels: true,
                loudness: true,
                gradient: Gradient::Cover,
                ..WaveformConfig::default()
            },
        ),
        (
            "waveform-preset-blocks",
            WaveformConfig {
                bar_width: 8.0,
                bar_gap: 4.0,
                gradient: Gradient::Theme,
                shade_played: false,
                ..WaveformConfig::default()
            },
        ),
    ]
}

impl WaveformConfig {
    fn bars(&self) -> (f32, f32) {
        (
            self.bar_width
                .clamp(BAR_W_MIN, settings_ui::ceiling(BAR_W_MIN, BAR_W_MAX)),
            self.bar_gap
                .clamp(0.0, settings_ui::ceiling(0., BAR_GAP_MAX)),
        )
    }

    fn live_secs(&self) -> f32 {
        if self.live_secs.is_nan() {
            LIVE_SECS_DEFAULT
        } else {
            self.live_secs.clamp(LIVE_SECS_MIN, LIVE_SECS_MAX)
        }
    }

    fn live_motion(&self) -> &str {
        let typed = self.live_motion.trim();
        if typed.is_empty() {
            LIVE_MOTION_DEFAULT
        } else {
            typed
        }
    }

    fn custom_ramp(&self) -> (Rgba, Rgba) {
        (
            palette::parse_hex(&self.gradient_lo)
                .unwrap_or_else(|| palette::alpha(palette::text_faint(), 0x66)),
            palette::parse_hex(&self.gradient_hi).unwrap_or_else(palette::accent),
        )
    }

    fn side_values(&self) -> [&str; 2] {
        [&self.played_bars, &self.unplayed_bars]
    }

    fn side_colors(&self) -> [Rgba; 2] {
        let [played, unplayed] = self.side_values();
        [
            bar_color(played, SIDE_DEFAULTS[0]),
            bar_color(unplayed, SIDE_DEFAULTS[1]),
        ]
    }
}

const SIDE_DEFAULTS: [&str; 2] = ["accent", "text_faint"];

fn linked_role(value: &str) -> Option<&'static palette::Role> {
    let value = value.trim();
    palette::ROLES.iter().find(|role| role.name == value)
}

fn bar_color(value: &str, default: &str) -> Rgba {
    let role = |value| linked_role(value).map(|role| (role.get)(&palette::eased()));
    palette::parse_hex(value)
        .or_else(|| role(value))
        .or_else(|| role(default))
        .unwrap_or_else(palette::accent)
}

struct Motion {
    source: String,
    expr: Arc<Expr>,
    error: Option<String>,
}

impl Motion {
    fn compile(source: &str) -> Motion {
        let (expr, error) = match Expr::parse(source) {
            Ok(expr) => (expr, None),
            Err(e) => (
                Expr::parse(LIVE_MOTION_DEFAULT).expect("the default expression parses"),
                Some(e.message()),
            ),
        };

        Motion {
            source: source.to_string(),
            expr: Arc::new(expr),
            error,
        }
    }

    fn sync(&mut self, source: &str) {
        if self.source != source {
            *self = Motion::compile(source);
        }
    }
}

const MIN_BAR: f32 = 2.0;

enum Peaks {
    None,
    Decoding,
    Ready(Arc<PeakLanes>),
    Failed,
    Waiting,
    Building(Building),
}

struct Building {
    shown: Option<(Arc<PeakLanes>, Arc<Arrivals>)>,
    growth: Growth,
    finishing: bool,
}

enum Growth {
    Trailing(Trailing),
    Tap {
        growing: Growing,
        cursor: u64,
        pull: Vec<f32>,
    },
}

type Grown = (PeakLanes, Vec<bool>);

type Arrivals = Vec<Option<f32>>;

struct Trailing {
    latest: Arc<Mutex<Option<Grown>>>,
    stop: Arc<AtomicBool>,
}

impl Drop for Trailing {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Building {
    fn trailing(download: Arc<dyn rox_playback::download::Buffered>, secs: f64) -> Building {
        let trailing = Trailing {
            latest: Default::default(),
            stop: Default::default(),
        };
        let (latest, stop) = (Arc::clone(&trailing.latest), Arc::clone(&trailing.stop));

        let spawned = std::thread::Builder::new()
            .name("waveform-trail".into())
            .spawn(move || {
                let result = engine::decode_peaks_trailing(
                    download,
                    secs,
                    PEAK_BINS,
                    stop,
                    |lanes, known| *latest.lock().unwrap() = Some((lanes, known)),
                );
                if let Err(e) = result {
                    log::debug!("waveform: the trailing decode ended early: {e}");
                }
            });
        if let Err(e) = spawned {
            log::warn!("waveform: could not start the trailing decode: {e}");
        }

        Building {
            shown: None,
            growth: Growth::Trailing(trailing),
            finishing: false,
        }
    }

    fn tap(feed: &AudioFeed, secs: f64) -> Building {
        let total = (secs * f64::from(feed.sample_rate())).round() as u64;

        Building {
            shown: None,
            growth: Growth::Tap {
                growing: Growing::new(PEAK_BINS, total, true),
                cursor: feed.written(),
                pull: Vec::new(),
            },
            finishing: false,
        }
    }

    fn advance(&mut self, feed: &AudioFeed, position: f64, now: f32) {
        let grown = match &mut self.growth {
            Growth::Trailing(trailing) => trailing.latest.lock().unwrap().take(),

            Growth::Tap {
                growing,
                cursor,
                pull,
            } => {
                *cursor = feed.since(*cursor, pull);
                let frames = (pull.len() / 2) as u64;
                if frames == 0 {
                    return;
                }

                let newest = (position * f64::from(feed.sample_rate())).round() as u64;
                growing.add(newest.saturating_sub(frames), pull);

                Some(growing.snapshot())
            }
        };

        let Some((lanes, known)) = grown else {
            return;
        };

        let before = self
            .shown
            .as_ref()
            .map_or(&[][..], |(_, arrived)| arrived.as_slice());
        let arrived = known
            .iter()
            .enumerate()
            .map(|(i, &came)| before.get(i).copied().flatten().or(came.then_some(now)))
            .collect();

        self.shown = Some((Arc::new(lanes), Arc::new(arrived)));
    }

    fn trails(&self) -> bool {
        matches!(self.growth, Growth::Trailing(_))
    }

    fn finish(&mut self) {
        self.finishing = true;
        if let Growth::Trailing(trailing) = &self.growth {
            trailing.stop.store(true, Ordering::Relaxed);
        }
    }
}

fn display_lanes(set: &[Vec<PeakBin>], split: bool) -> &[Vec<PeakBin>] {
    if split && set.len() > 1 {
        &set[1..]
    } else {
        &set[..set.len().min(1)]
    }
}

#[derive(Clone)]
enum Shape {
    Blank,
    Placeholder(Option<f32>),
    Peaks(Arc<PeakLanes>, bool, f32),
    Building(Arc<PeakLanes>, Arc<Arrivals>, Option<f32>, bool, f32),
    Live(Arc<Vec<PeakBin>>),
    Motion(Arc<Expr>, f32),
}

impl Shape {
    fn same(&self, other: &Shape) -> bool {
        match (self, other) {
            (Shape::Blank, Shape::Blank) | (Shape::Placeholder(_), Shape::Placeholder(_)) => true,
            (Shape::Peaks(a, sa, _), Shape::Peaks(b, sb, _)) => Arc::ptr_eq(a, b) && sa == sb,
            (Shape::Building(.., sa, _), Shape::Building(.., sb, _)) => sa == sb,
            (Shape::Live(_), Shape::Live(_)) | (Shape::Motion(..), Shape::Motion(..)) => true,
            _ => false,
        }
    }

    fn lanes(&self) -> Option<usize> {
        match self {
            Shape::Peaks(set, split, _) | Shape::Building(set, _, _, split, _) => {
                Some(display_lanes(set, *split).len().max(1))
            }

            Shape::Live(_) | Shape::Motion(..) => Some(1),
            _ => None,
        }
    }
}

fn frames_per_col(rate: f32, secs: f32, cols: usize) -> usize {
    ((rate * secs) as usize / cols.max(1)).max(1)
}

fn bar_count(w: f32, config: &WaveformConfig) -> usize {
    let (bar_w, gap) = config.bars();

    ((w / (bar_w + gap)) as usize).max(1)
}

fn wants_frames(mode: LiveMode, streaming: bool, playing: bool, settling: bool) -> bool {
    if streaming {
        return mode != LiveMode::Off;
    }

    !playing && settling
}

struct LiveTrace {
    secs: f32,
    width: usize,
    cursor: u64,
    pull: Vec<f32>,
    lo: f32,
    hi: f32,
    square: f32,
    frames: usize,
    cols: VecDeque<PeakBin>,
    shape: Arc<Vec<PeakBin>>,
    armed: bool,
}

impl LiveTrace {
    fn new(secs: f32, width: usize) -> Self {
        let width = width.max(1);
        let cols: VecDeque<PeakBin> = std::iter::repeat_n(PeakBin::default(), width).collect();
        LiveTrace {
            secs,
            width,
            cursor: 0,
            pull: Vec::new(),
            lo: 0.0,
            hi: 0.0,
            square: 0.0,
            frames: 0,
            shape: Arc::new(cols.iter().copied().collect()),
            cols,
            armed: false,
        }
    }

    fn step(&mut self, feed: &AudioFeed, secs: f32, width: usize) -> bool {
        if secs != self.secs || width.max(1) != self.width {
            self.restart(secs, width, feed);
        }

        self.armed = true;

        let rate = feed.sample_rate().clamp(8_000, 384_000) as f32;
        let per_col = frames_per_col(rate, self.secs, self.width);
        self.cursor = feed.since(self.cursor, &mut self.pull);

        let mut landed = false;

        for frame in self.pull.as_chunks::<2>().0 {
            let sample = (frame[0] + frame[1]) * 0.5;
            self.lo = self.lo.min(sample);
            self.hi = self.hi.max(sample);
            self.square += sample * sample;
            self.frames += 1;
            if self.frames < per_col {
                continue;
            }

            self.cols.push_back(PeakBin {
                lo: self.lo,
                hi: self.hi,
                rms: (self.square / self.frames as f32).sqrt(),
            });
            self.cols.pop_front();
            self.lo = 0.0;
            self.hi = 0.0;
            self.square = 0.0;
            self.frames = 0;
            landed = true;
        }
        if landed {
            self.shape = Arc::new(self.cols.iter().copied().collect());
        }

        landed
    }

    fn reset(&mut self, feed: &AudioFeed) {
        if !self.armed {
            return;
        }

        self.restart(self.secs, self.width, feed);
    }

    fn restart(&mut self, secs: f32, width: usize, feed: &AudioFeed) {
        *self = LiveTrace::new(secs, width);
        self.cursor = feed.written();
    }
}

pub struct WaveformPanel {
    state: AppState,
    config: WaveformConfig,
    track: Option<PathBuf>,
    remote: Option<TrackKey>,
    peaks: Peaks,
    generation: u64,
    from: Shape,
    to: Shape,
    morph_at: Instant,
    scrub: ScrubState,
    bar_w_scrub: ScrubState,
    gap_scrub: ScrubState,
    live_scrub: ScrubState,
    ramp_pickers: Option<[Entity<ColorPickerState>; 2]>,
    side_pickers: Option<[Entity<ColorPickerState>; 2]>,
    _picker_changes: Vec<Subscription>,
    value_edit: panel::ValueEdit,
    epoch: Instant,
    stand_in_since: f32,
    focus: FocusHandle,
    tab_panel: Option<WeakEntity<TabPanel>>,
    feed: Arc<AudioFeed>,
    live: LiveTrace,
    motion: Motion,
    motion_secs: f32,
    motion_tick: Instant,
    motion_input: Option<(Entity<InputState>, Subscription)>,
    marks: Vec<Bookmark>,
    marks_key: Option<TrackKey>,
    hover_mark: Option<i64>,
    cues: Vec<Cue>,
    cues_key: Option<TrackKey>,
    hovered_cue: Option<u64>,
    insert_at_ms: Arc<AtomicU32>,
    _player_changed: Subscription,
    _library_changed: Subscription,
    _cues_changed: Subscription,
}

impl WaveformPanel {
    pub fn new(state: AppState, config: WaveformConfig, cx: &mut Context<Self>) -> Self {
        let _player_changed =
            crate::player::observe_clock(&state.player, cx, |_, _, cx| cx.notify());
        let _library_changed = cx.subscribe(
            &state.library,
            |this: &mut Self, _, event: &LibraryEvent, cx| {
                if matches!(
                    event,
                    LibraryEvent::BookmarksChanged | LibraryEvent::Updated
                ) {
                    this.marks_key = None;
                    cx.notify();
                }
            },
        );

        let _cues_changed = cx.subscribe(
            &state.cues,
            |this: &mut Self, _, event: &CuesChanged, cx| {
                if this.cues_key.as_ref() == Some(&event.key) {
                    this.cues_key = None;
                    cx.notify();
                }
            },
        );
        WaveformPanel {
            feed: state.player.read(cx).feed(),
            live: LiveTrace::new(config.live_secs(), LIVE_COLS),
            motion: Motion::compile(config.live_motion()),
            motion_secs: 0.0,
            motion_tick: Instant::now(),
            motion_input: None,
            state,
            config,
            track: None,
            remote: None,
            peaks: Peaks::None,
            generation: 0,
            from: Shape::Blank,
            to: Shape::Blank,
            morph_at: Instant::now(),
            scrub: ScrubState::default(),
            bar_w_scrub: ScrubState::default(),
            gap_scrub: ScrubState::default(),
            live_scrub: ScrubState::default(),
            ramp_pickers: None,
            side_pickers: None,
            _picker_changes: Vec::new(),
            value_edit: panel::ValueEdit::default(),
            epoch: Instant::now(),
            stand_in_since: 0.0,
            focus: cx.focus_handle().tab_stop(true),
            tab_panel: None,
            marks: Vec::new(),
            marks_key: None,
            hover_mark: None,
            cues: Vec::new(),
            cues_key: None,
            hovered_cue: None,
            insert_at_ms: Arc::new(AtomicU32::new(0)),
            _player_changed,
            _library_changed,
            _cues_changed,
        }
    }

    fn marks_for(&mut self, key: &TrackKey, cx: &App) -> &[Bookmark] {
        if self.marks_key.as_ref() != Some(key) {
            self.marks = self.state.library.read(cx).bookmarks_for(key);
            self.marks_key = Some(key.clone());
            self.hover_mark = None;
        }
        &self.marks
    }

    fn cues_for(&mut self, key: &TrackKey, cx: &App) -> &[Cue] {
        if self.cues_key.as_ref() != Some(key) {
            self.cues = self.state.cues.read(cx).for_key(key);
            self.cues_key = Some(key.clone());
            self.hovered_cue = None;
        }

        &self.cues
    }

    fn start_decode(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.track = Some(path.clone());
        self.remote = None;
        self.peaks = Peaks::Decoding;
        self.stand_in_since = self.epoch.elapsed().as_secs_f32();
        self.generation += 1;
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    if let Some(peaks) = peaks::load(&path) {
                        return Ok::<_, String>(peaks);
                    }

                    let stamp = peaks::identity(&path);
                    let decoded = engine::decode_peaks(&path, PEAK_BINS)?;
                    peaks::store(&path, stamp, &decoded);
                    Ok(decoded)
                })
                .await;
            this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                this.peaks = match result {
                    Ok(peaks) => Peaks::Ready(Arc::new(peaks)),
                    Err(e) => {
                        log::warn!("waveform decode failed: {e}");
                        Peaks::Failed
                    }
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn start_remote(&mut self, key: TrackKey, cx: &mut Context<Self>) {
        self.track = None;
        self.remote = Some(key.clone());
        self.peaks = Peaks::Decoding;
        self.stand_in_since = self.epoch.elapsed().as_secs_f32();
        self.generation += 1;
        let generation = self.generation;

        cx.spawn(async move |this, cx| {
            let (source, path) = (
                key.source.to_string(),
                key.path.to_string_lossy().into_owned(),
            );
            let stored = cx
                .background_executor()
                .spawn(async move { peaks::load_remote(&source, &path) })
                .await;

            this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }

                this.peaks = match stored {
                    Some(lanes) => Peaks::Ready(Arc::new(lanes)),
                    None => Peaks::Waiting,
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn decode_download(
        &mut self,
        key: TrackKey,
        bytes: Arc<[u8]>,
        hint: String,
        cx: &mut Context<Self>,
    ) {
        match &mut self.peaks {
            Peaks::Building(building) => building.finish(),
            peaks => *peaks = Peaks::Decoding,
        }
        let generation = self.generation;

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let lanes = engine::decode_peaks_bytes(bytes, &hint, PEAK_BINS)?;
                    peaks::store_remote(&key.source, &key.path.to_string_lossy(), &lanes);
                    Ok::<_, String>(lanes)
                })
                .await;

            this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                this.peaks = match result {
                    Ok(lanes) => Peaks::Ready(Arc::new(lanes)),
                    Err(e) => {
                        log::warn!("waveform decode failed: {e}");
                        Peaks::Failed
                    }
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn grow(
        &mut self,
        position: f64,
        duration: Option<f64>,
        key: &TrackKey,
        cx: &mut Context<Self>,
    ) {
        match &self.peaks {
            Peaks::Waiting
            | Peaks::Building(Building {
                finishing: false, ..
            }) => {}
            _ => return,
        }

        let download = self.state.player.read(cx).buffered();
        if let Some(download) = &download
            && let Some(bytes) = download.bytes()
        {
            let hint = download.hint().to_string();
            self.decode_download(key.clone(), bytes, hint, cx);
            return;
        }

        let Some(secs) = duration.filter(|secs| *secs > 0.0) else {
            return;
        };

        let fresh = match &self.peaks {
            Peaks::Building(building) => download.is_some() && !building.trails(),
            _ => true,
        };
        if fresh {
            self.peaks = Peaks::Building(match download {
                Some(download) => Building::trailing(download, secs),
                None => Building::tap(&self.feed, secs),
            });
        }

        if let Peaks::Building(building) = &mut self.peaks {
            let now = self.epoch.elapsed().as_secs_f32();
            building.advance(&self.feed, position, now);
        }
    }

    fn retarget(&mut self, shape: Shape) {
        if self.to.same(&shape) {
            self.to = shape;
            return;
        }
        if rox_core::settings::motion_progress(self.morph_at, tokens::EASE_SECS) >= 1.0 {
            self.from = self.to.clone();
        }
        self.to = shape;
        self.morph_at = Instant::now();
    }

    fn hex_picker(
        &mut self,
        seed: Rgba,
        write: fn(&mut Self, Option<Rgba>, &mut Window, &mut Context<Self>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<ColorPickerState> {
        let picker = cx.new(|cx| ColorPickerState::new(window, cx).default_value(seed));
        let sub = cx.subscribe_in(
            &picker,
            window,
            move |this, _, event: &ColorPickerEvent, window, cx| {
                let ColorPickerEvent::Change(color) = event;
                write(this, color.map(Rgba::from), window, cx);
                cx.notify();
            },
        );
        self._picker_changes.push(sub);
        picker
    }

    fn side_value(&mut self, side: usize) -> &mut String {
        if side == 0 {
            &mut self.config.played_bars
        } else {
            &mut self.config.unplayed_bars
        }
    }

    fn side_edited(
        &mut self,
        side: usize,
        color: Option<Rgba>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match color {
            Some(color) => *self.side_value(side) = palette::to_hex(color),
            None => self.set_side(side, SIDE_DEFAULTS[side], window, cx),
        }
    }

    fn set_side(&mut self, side: usize, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        *self.side_value(side) = value.into();
        let color = self.config.side_colors()[side];
        if let Some(pickers) = &self.side_pickers {
            pickers[side].update(cx, |picker, cx| picker.set_value(color, window, cx));
        }
        cx.notify();
    }

    fn side_control(
        &self,
        side: usize,
        picker: &Entity<ColorPickerState>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let value = self.config.side_values()[side];
        let linked = linked_role(value).map(|role| role.name);
        let link = settings_ui::role_link(
            ("bars-link", side),
            linked,
            None,
            move |this: &mut Self, role, window, cx| this.set_side(side, role, window, cx),
            cx,
        );
        let reset = (value != SIDE_DEFAULTS[side]).then(|| {
            settings_ui::icon_button(
                icons::REFRESH_CW,
                false,
                cx.listener(move |this, _, window, cx| {
                    this.set_side(side, SIDE_DEFAULTS[side], window, cx)
                }),
            )
        });

        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(2.))
            .child(ColorPicker::new(picker).small())
            .child(link)
            .when_some(reset, |d, reset| d.child(reset))
            .into_any_element()
    }

    fn set_bar_width(&mut self, width: f32, cx: &mut Context<Self>) {
        self.config.bar_width = width;
        cx.notify();
    }

    fn set_bar_gap(&mut self, gap: f32, cx: &mut Context<Self>) {
        self.config.bar_gap = gap;
        cx.notify();
    }

    fn set_live_secs(&mut self, secs: f32, cx: &mut Context<Self>) {
        self.config.live_secs = secs;
        cx.notify();
    }

    fn motion(&mut self) -> &Motion {
        self.motion.sync(self.config.live_motion());

        &self.motion
    }

    fn motion_input(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        if let Some((input, _)) = &self.motion_input {
            return input.clone();
        }

        let current = self.config.live_motion.clone();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(current));
        let events = cx.subscribe(&input, |this: &mut Self, input, event: &InputEvent, cx| {
            if !matches!(event, InputEvent::Change) {
                return;
            }

            this.config.live_motion = input.read(cx).value().to_string();
            cx.notify();
        });
        self.motion_input = Some((input.clone(), events));

        input
    }

    fn reset_live_motion(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.config.live_motion = LIVE_MOTION_DEFAULT.into();
        let input = self.motion_input.as_ref().map(|(input, _)| input.clone());
        if let Some(input) = input {
            input.update(cx, |input, cx| {
                input.set_value(LIVE_MOTION_DEFAULT, window, cx)
            });
        }

        cx.notify();
    }

    fn strip(
        &self,
        marker: Option<f32>,
        ab: Option<(f32, Option<f32>)>,
        marks: Vec<bookmark_ui::Mark>,
        cues: Vec<cue_ui::CueMark>,
        gaps: Vec<f32>,
    ) -> impl IntoElement + use<> {
        let scrub = self.scrub.clone();
        let player = self.state.player.clone();
        let from = self.from.clone();
        let to = self.to.clone();
        let u = rox_core::settings::motion_progress(self.morph_at, tokens::EASE_SECS);
        let t = self.epoch.elapsed().as_secs_f32();
        let still = rox_core::settings::reduce_motion();
        let config = self.config.clone();
        canvas(
            {
                let scrub = scrub.clone();
                move |bounds, _, _| scrub.set_bounds(bounds)
            },
            move |bounds, _, window, _| {
                paint_morph(
                    &from, &to, u, t, still, marker, ab, &marks, &cues, &gaps, &config, bounds,
                    window,
                );
                panel::scrub_on_paint(&scrub, window, {
                    let player = player.clone();
                    move |fraction, cx| panel::seek_fraction(&player, fraction, cx)
                });
            },
        )
        .size_full()
    }

    fn message(&self, text: impl Into<SharedString>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .text_color(palette::text_muted())
            .child(text.into())
    }
}

const SCAN_DASHES: usize = 32;
const SCAN_DUTY: f32 = 0.45;

fn live_overlay(stream: Option<StreamState>, paused: bool, behind: bool, t: f32) -> AnyElement {
    let (color, opacity) = live_tint(stream, paused, t);
    let (mark_color, mark_opacity) = seek::live_mark_tint(stream, paused, behind, t);

    let waiting = !paused
        && matches!(
            stream,
            Some(StreamState::Opening) | Some(StreamState::Reconnecting)
        );
    let dash = palette::alpha(color, 0x99);

    div()
        .absolute()
        .inset_0()
        .child(
            div()
                .absolute()
                .top(tokens::SPACE_XS)
                .right(tokens::SPACE_SM)
                .text_xs()
                .text_color(mark_color)
                .opacity(mark_opacity)
                .child(rox_i18n::t!("waveform-streaming")),
        )
        .when(waiting, |d| {
            d.child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        let w = f32::from(bounds.size.width);
                        let h = f32::from(bounds.size.height);
                        if w <= 0.0 || h <= 0.0 {
                            return;
                        }

                        let step = w / SCAN_DASHES as f32;
                        let y = bounds.origin.y + px(h / 2.0 - 0.5);
                        for i in 0..SCAN_DASHES {
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(bounds.origin.x + px(i as f32 * step), y),
                                    size(px(step * SCAN_DUTY), px(1.0)),
                                ),
                                dash,
                            ));
                        }
                    },
                )
                .absolute()
                .size_full()
                .opacity(opacity),
            )
        })
        .into_any_element()
}

fn placeholder_tint() -> Rgba {
    palette::alpha(palette::text_muted(), 0x33)
}

const STAND_IN_PULSE_SECS: f32 = 60.0;

const STAND_IN_SETTLE_SECS: f32 = 1.5;

fn stand_in_clock(t: f32, since: Option<f32>) -> f32 {
    let Some(since) = since else {
        return t;
    };

    let over = t - since - STAND_IN_PULSE_SECS;
    if over <= 0.0 {
        return t;
    }

    let over = over.min(STAND_IN_SETTLE_SECS * 5.0);
    since
        + STAND_IN_PULSE_SECS
        + STAND_IN_SETTLE_SECS * (1.0 - (-over / STAND_IN_SETTLE_SECS).exp())
}

fn stand_in_still(t: f32, since: Option<f32>) -> bool {
    since.is_some_and(|since| t - since >= STAND_IN_PULSE_SECS + STAND_IN_SETTLE_SECS * 5.0)
}

fn placeholder_bar(i: usize, lane: usize, count: usize, t: f32, max_bar: f32) -> f32 {
    let seed = (((i + lane * count) as f32 * 12.9898).sin() * 43758.547)
        .fract()
        .abs();
    let phase = i as f32 / count as f32 * std::f32::consts::TAU * 2.0 - t * 4.0;
    let pulse = phase.sin() * 0.5 + 0.5;
    ((0.2 + 0.8 * seed) * (0.25 + 0.75 * pulse) * max_bar).max(MIN_BAR / 2.0)
}

fn bucket(lane: &[PeakBin], i: usize, count: usize) -> Option<PeakBin> {
    if lane.is_empty() {
        return None;
    }

    Some(fold_bins(&lane[bin_range(lane.len(), i, count)], |_| 1.0))
}

fn bin_range(len: usize, i: usize, count: usize) -> std::ops::Range<usize> {
    let per = len as f32 / count as f32;
    let from = (i as f32 * per) as usize;
    let to = (((i + 1) as f32 * per) as usize).clamp(from + 1, len);

    from..to
}

fn fold_bins(bins: &[PeakBin], scale: impl Fn(usize) -> f32) -> PeakBin {
    let folded = bins
        .iter()
        .enumerate()
        .fold(PeakBin::default(), |acc, (k, bin)| {
            let s = scale(k);
            PeakBin {
                lo: acc.lo.min(bin.lo * s),
                hi: acc.hi.max(bin.hi * s),
                rms: acc.rms + (bin.rms * s).powi(2),
            }
        });

    PeakBin {
        rms: (folded.rms / bins.len() as f32).sqrt(),
        ..folded
    }
}

#[derive(Clone, Copy)]
struct Bar {
    top: f32,
    bottom: f32,
    band_top: f32,
    band_bottom: f32,
    envelope: Rgba,
    band: Rgba,
}

impl Bar {
    fn mix(&self, other: &Bar, u: f32) -> Bar {
        let lerp = |a: f32, b: f32| a + (b - a) * u;
        Bar {
            top: lerp(self.top, other.top),
            bottom: lerp(self.bottom, other.bottom),
            band_top: lerp(self.band_top, other.band_top),
            band_bottom: lerp(self.band_bottom, other.band_bottom),
            envelope: palette::mix(self.envelope, other.envelope, u),
            band: palette::mix(self.band, other.band, u),
        }
    }

    fn flat(center: f32, color: Rgba) -> Bar {
        Bar {
            top: center,
            bottom: center,
            band_top: center,
            band_bottom: center,
            envelope: color,
            band: color,
        }
    }
}

fn envelope_bar(bin: PeakBin, center: f32, max_bar: f32, envelope: Rgba, band: Rgba) -> Bar {
    let top = center - (bin.hi * max_bar).max(MIN_BAR / 2.0);
    let bottom = center - (bin.lo * max_bar).min(-MIN_BAR / 2.0);
    let reach = bin.rms * max_bar;

    Bar {
        top,
        bottom,
        band_top: (center - reach).max(top),
        band_bottom: (center + reach).min(bottom),
        envelope,
        band,
    }
}

fn motion_bin(expr: &Expr, x: f32, t: f32) -> PeakBin {
    let value = expr.eval(x, t);
    let reach = if value.is_nan() {
        0.0
    } else {
        value.clamp(-1.0, 1.0).abs()
    };

    PeakBin {
        lo: -reach,
        hi: reach,
        rms: reach * 0.5,
    }
}

fn trace_gaps(gaps: &[LiveGap], secs: f32) -> Vec<f32> {
    if secs <= 0.0 {
        return Vec::new();
    }

    gaps.iter()
        .map(|gap| gap.heard_ago_secs)
        .filter(|ago| (0.0..=secs as f64).contains(ago))
        .map(|ago| (1.0 - ago / secs as f64) as f32)
        .collect()
}

fn flat_layers(color: Rgba) -> (Rgba, Rgba) {
    (palette::alpha(color, 0x80), color)
}

fn layer_colors(config: &WaveformConfig) -> (Rgba, Rgba) {
    match config.gradient {
        Gradient::Off => flat_layers(palette::accent()),
        gradient => {
            let custom = config.custom_ramp();
            (
                ramp_color(gradient, 0.0, custom, CURVE_DEFAULT),
                ramp_color(gradient, 1.0, custom, CURVE_DEFAULT),
            )
        }
    }
}

#[derive(Clone, Copy)]
struct Layers {
    played: (Rgba, Rgba),
    unplayed: (Rgba, Rgba),
}

impl Layers {
    fn for_config(config: &WaveformConfig) -> Layers {
        let (played, unplayed) = if config.split_bars {
            let [played, unplayed] = config.side_colors();
            (flat_layers(played), flat_layers(unplayed))
        } else {
            let source = layer_colors(config);
            (source, source)
        };
        let banded = |(envelope, band): (Rgba, Rgba)| {
            if config.loudness {
                (envelope, band)
            } else {
                (band, band)
            }
        };

        Layers {
            played: banded(played),
            unplayed: banded(unplayed),
        }
    }

    fn side(&self, played: bool) -> (Rgba, Rgba) {
        if played { self.played } else { self.unplayed }
    }
}

const PLAYED_WASH: u8 = 0x4d;

#[allow(clippy::too_many_arguments)]
fn sample(
    shape: &Shape,
    lane: usize,
    lanes: usize,
    i: usize,
    count: usize,
    x_mid: f32,
    w: f32,
    t: f32,
    still: bool,
    center: f32,
    max_bar: f32,
    layers: Layers,
) -> Bar {
    // Reduce Motion holds the stand-in's ripple and lands each arriving bin at once.
    let (fade_t, pulse_t) = if still { (f32::MAX, 0.0) } else { (t, t) };
    match shape {
        Shape::Blank => Bar::flat(center, palette::alpha(palette::text_muted(), 0)),
        Shape::Placeholder(since) => placeholder_sample(
            i,
            lane,
            count,
            stand_in_clock(pulse_t, *since),
            center,
            max_bar,
        ),

        Shape::Live(cols) => {
            let bin = if cols.len() == count {
                cols.get(i).copied()
            } else {
                bucket(cols, i, count)
            };
            let Some(bin) = bin else {
                return Bar::flat(center, palette::alpha(palette::accent(), 0));
            };

            envelope_bar(bin, center, max_bar, layers.played.0, layers.played.1)
        }

        Shape::Motion(expr, clock) => envelope_bar(
            motion_bin(expr, x_mid / w, *clock),
            center,
            max_bar,
            layers.played.0,
            layers.played.1,
        ),
        Shape::Peaks(set, split, progress) => {
            let data = display_lanes(set, *split);
            let side = layers.side(x_mid <= progress.clamp(0.0, 1.0) * w);
            let fold = |lane: &[PeakBin]| bucket(lane, i, count);
            peaks_sample(data, lane, lanes, &fold, center, max_bar, side)
        }
        Shape::Building(set, arrived, since, split, progress) => building_sample(
            set,
            arrived,
            *split,
            *progress,
            lane,
            lanes,
            i,
            count,
            x_mid,
            w,
            (fade_t, stand_in_clock(pulse_t, *since)),
            center,
            max_bar,
            layers,
        ),
    }
}

#[allow(clippy::too_many_arguments)]
fn building_sample(
    set: &[Vec<PeakBin>],
    arrived: &[Option<f32>],
    split: bool,
    progress: f32,
    lane: usize,
    lanes: usize,
    i: usize,
    count: usize,
    x_mid: f32,
    w: f32,
    (t, pulse): (f32, f32),
    center: f32,
    max_bar: f32,
    layers: Layers,
) -> Bar {
    let stand_in = placeholder_sample(i, lane, count, pulse, center, max_bar);
    if arrived.is_empty() {
        return stand_in;
    }

    let range = bin_range(arrived.len(), i, count);
    let fade = |at: f32| ((t - at) / tokens::EASE_SECS).clamp(0.0, 1.0);
    let Some(u) = arrived[range.clone()]
        .iter()
        .flatten()
        .map(|&at| fade(at))
        .reduce(f32::max)
    else {
        return stand_in;
    };

    let scale = |k: usize| {
        arrived[range.start + k].map_or(0.0, |at| (fade(at) / u.max(f32::EPSILON)).min(1.0))
    };
    let fold = |bins: &[PeakBin]| bins.get(range.clone()).map(|bins| fold_bins(bins, scale));

    let data = display_lanes(set, split);
    let side = layers.side(x_mid <= progress.clamp(0.0, 1.0) * w);
    let peaks = peaks_sample(data, lane, lanes, &fold, center, max_bar, side);
    if u >= 1.0 {
        return peaks;
    }

    stand_in.mix(&peaks, u * u * (3.0 - 2.0 * u))
}

fn placeholder_sample(
    i: usize,
    lane: usize,
    count: usize,
    t: f32,
    center: f32,
    max_bar: f32,
) -> Bar {
    let bar = placeholder_bar(i, lane, count, t, max_bar);

    let band = bar * 0.45;
    Bar {
        top: center - bar,
        bottom: center + bar,
        band_top: center - band,
        band_bottom: center + band,
        envelope: placeholder_tint(),
        band: placeholder_tint(),
    }
}

#[allow(clippy::too_many_arguments)]
fn peaks_sample(
    data: &[Vec<PeakBin>],
    lane: usize,
    lanes: usize,
    fold: &dyn Fn(&[PeakBin]) -> Option<PeakBin>,
    center: f32,
    max_bar: f32,
    (envelope, band): (Rgba, Rgba),
) -> Bar {
    let extremes = match data.len() {
        0 => None,
        1 => fold(&data[0]),
        n if n == lanes => fold(&data[lane]),

        _ => data
            .iter()
            .filter_map(|lane| fold(lane))
            .reduce(|a, b| PeakBin {
                lo: a.lo.min(b.lo),
                hi: a.hi.max(b.hi),
                rms: a.rms.max(b.rms),
            }),
    };
    let Some(bin) = extremes else {
        return Bar::flat(center, palette::alpha(palette::accent(), 0));
    };

    envelope_bar(bin, center, max_bar, envelope, band)
}

#[allow(clippy::too_many_arguments)]
fn paint_morph(
    from: &Shape,
    to: &Shape,
    u: f32,
    t: f32,
    still: bool,
    marker: Option<f32>,
    ab: Option<(f32, Option<f32>)>,
    marks: &[bookmark_ui::Mark],
    cues: &[cue_ui::CueMark],
    gaps: &[f32],
    config: &WaveformConfig,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let w = f32::from(bounds.size.width);
    let h = f32::from(bounds.size.height);
    if w <= 0.0 || h <= 0.0 {
        return;
    }

    let (_, gap) = config.bars();
    let count = bar_count(w, config);
    let step = w / count as f32;

    let draw_w = (step - gap).max(1.0);

    let lanes = to.lanes().or(from.lanes()).unwrap_or(1);
    let lane_h = h / lanes as f32;

    let u = u.clamp(0.0, 1.0);
    let u = u * u * (3.0 - 2.0 * u);

    let layers = Layers::for_config(config);

    if config.shade_played {
        for (shape, weight) in [(from, 1.0 - u), (to, u)] {
            let (Shape::Peaks(_, _, progress) | Shape::Building(.., progress)) = shape else {
                continue;
            };
            let alpha = (PLAYED_WASH as f32 * weight) as u8;
            if alpha == 0 {
                continue;
            }

            window.paint_quad(fill(
                Bounds::new(bounds.origin, size(px(progress.clamp(0.0, 1.0) * w), px(h))),
                palette::alpha(layers.played.1, alpha),
            ));
        }
    }

    for lane in 0..lanes {
        let center = lane_h * lane as f32 + lane_h / 2.0;
        let max_bar = lane_h * 0.46;

        let mut prev = (center, center);
        for i in 0..count {
            let x = i as f32 * step;
            let x_mid = x + step * 0.5;
            let sampled = {
                let b = sample(
                    to, lane, lanes, i, count, x_mid, w, t, still, center, max_bar, layers,
                );
                if u < 1.0 {
                    let a = sample(
                        from, lane, lanes, i, count, x_mid, w, t, still, center, max_bar, layers,
                    );
                    a.mix(&b, u)
                } else {
                    b
                }
            };
            let (top, bottom) = (sampled.top, sampled.bottom);
            let color = sampled.envelope;
            let x0 = bounds.origin.x + px(x);
            let bar = Bounds::new(
                point(x0, bounds.origin.y + px(top)),
                size(px(draw_w), px(bottom - top)),
            );
            if !config.outline {
                window.paint_quad(fill(bar, color));
            } else if gap > 0.0 {
                window.paint_quad(gpui::outline(bar, color, BorderStyle::default()));
            } else {
                for y in [top, bottom - 1.0] {
                    window.paint_quad(fill(
                        Bounds::new(
                            point(x0, bounds.origin.y + px(y)),
                            size(px(draw_w), px(1.0)),
                        ),
                        color,
                    ));
                }
                for (a, b) in [(prev.0, top), (prev.1, bottom)] {
                    let rise = (b - a).abs();
                    if rise >= 1.0 {
                        window.paint_quad(fill(
                            Bounds::new(
                                point(x0, bounds.origin.y + px(a.min(b))),
                                size(px(1.0), px(rise)),
                            ),
                            color,
                        ));
                    }
                }
            }

            if config.loudness {
                let band_h = sampled.band_bottom - sampled.band_top;
                if band_h > 0.0 {
                    window.paint_quad(fill(
                        Bounds::new(
                            point(x0, bounds.origin.y + px(sampled.band_top)),
                            size(px(draw_w), px(band_h)),
                        ),
                        sampled.band,
                    ));
                }
            }
            prev = (top, bottom);
        }
    }

    seek::paint_gaps(
        gaps,
        (seek::GAP_NOTCH_H, h - seek::GAP_NOTCH_H),
        1.0,
        bounds,
        window,
    );

    for (shape, weight) in [(from, 1.0 - u), (to, u)] {
        let (Shape::Peaks(_, _, progress) | Shape::Building(.., progress)) = shape else {
            continue;
        };
        if let Some(marker) = marker {
            let alpha = (0x80 as f32 * weight) as u8;
            if alpha > 0 {
                window.paint_quad(fill(
                    Bounds::new(
                        point(
                            bounds.origin.x + px(marker.clamp(0.0, 1.0) * w),
                            bounds.origin.y,
                        ),
                        size(px(1.0), px(h)),
                    ),
                    palette::alpha(palette::highlight(), alpha),
                ));
            }
        }
        panel::paint_ab(ab, weight, bounds, window);
        bookmark_ui::paint_marks(marks, weight, bounds, window);
        cue_ui::paint_marks(cues, weight, bounds, window);
        let alpha = (0xd9 as f32 * weight) as u8;
        if alpha == 0 {
            continue;
        }
        let head_x = progress.clamp(0.0, 1.0) * w;
        window.paint_quad(fill(
            Bounds::new(
                point(
                    bounds.origin.x + px(head_x - tokens::PLAYHEAD_W / 2.0),
                    bounds.origin.y,
                ),
                size(px(tokens::PLAYHEAD_W), px(h)),
            ),
            palette::alpha(palette::highlight(), alpha),
        ));
    }
}

impl PanelSettings for WaveformPanel {
    fn state(&self) -> AppState {
        self.state.clone()
    }

    fn chrome(&self) -> &PanelChrome {
        &self.config.chrome
    }

    fn chrome_mut(&mut self) -> &mut PanelChrome {
        &mut self.config.chrome
    }

    fn set_custom_title(&mut self, title: Option<String>, cx: &mut Context<Self>) {
        self.config.chrome.title = title;
        panel::refresh_tab_panel(&self.tab_panel, cx);
        cx.notify();
    }

    fn pages(&self) -> &'static [(&'static str, &'static str)] {
        &[("Layout", icons::ALIGN_LEFT)]
    }

    fn page_body(
        &mut self,
        _page: &'static str,
        q: &Query,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageBody {
        if self.config.gradient == Gradient::Custom && self.ramp_pickers.is_none() {
            let (lo, hi) = self.config.custom_ramp();
            let lo = self.hex_picker(
                lo,
                |this, c, _, _| {
                    if let Some(c) = c {
                        this.config.gradient_lo = palette::to_hex(c);
                    }
                },
                window,
                cx,
            );
            let hi = self.hex_picker(
                hi,
                |this, c, _, _| {
                    if let Some(c) = c {
                        this.config.gradient_hi = palette::to_hex(c);
                    }
                },
                window,
                cx,
            );
            self.ramp_pickers = Some([lo, hi]);
        }
        if self.config.split_bars && self.side_pickers.is_none() {
            let [played, unplayed] = self.config.side_colors();
            let played = self.hex_picker(
                played,
                |this, c, window, cx| this.side_edited(0, c, window, cx),
                window,
                cx,
            );
            let unplayed = self.hex_picker(
                unplayed,
                |this, c, window, cx| this.side_edited(1, c, window, cx),
                window,
                cx,
            );
            self.side_pickers = Some([played, unplayed]);
        }

        if let Some(pickers) = self.side_pickers.clone() {
            let colors = self.config.side_colors();
            for (side, value) in self.config.side_values().into_iter().enumerate() {
                let color = colors[side];
                if linked_role(value).is_some()
                    && pickers[side].read(cx).value() != Some(color.into())
                {
                    pickers[side].update(cx, |picker, cx| picker.set_value(color, window, cx));
                }
            }
        }
        let split = self.config.split_bars;
        let (bar_w, gap) = self.config.bars();
        let live_secs = self.config.live_secs();

        let mode = self.config.live;
        let motion_error = self.motion().error.clone();
        let motion_input = self.motion_input(window, cx);

        PageBody::new()
            .section(Section::bare(q, |rows| {
                rows.keyed(
                    "waveform-bar-width",
                    &[],
                    settings_ui::scalar(
                        &self.bar_w_scrub,
                        &self.value_edit,
                        bar_w,
                        settings_ui::span(BAR_W_MIN, BAR_W_MAX, " px"),
                        Self::set_bar_width,
                        cx,
                    ),
                )
                .keyed(
                    "waveform-bar-gap",
                    &[],
                    settings_ui::scalar(
                        &self.gap_scrub,
                        &self.value_edit,
                        gap,
                        settings_ui::span(0., BAR_GAP_MAX, " px"),
                        Self::set_bar_gap,
                        cx,
                    ),
                )
                .keyed(
                    "waveform-outline",
                    &[],
                    toggle(
                        self.config.outline,
                        |this: &mut Self, on, cx| {
                            this.config.outline = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "waveform-loudness",
                    &[],
                    toggle(
                        self.config.loudness,
                        |this: &mut Self, on, cx| {
                            this.config.loudness = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "waveform-shade-played",
                    &[],
                    toggle(
                        self.config.shade_played,
                        |this: &mut Self, on, cx| {
                            this.config.shade_played = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "waveform-split-bars",
                    &[],
                    toggle(
                        split,
                        |this: &mut Self, on, cx| {
                            this.config.split_bars = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .when_some(
                    split.then(|| self.side_pickers.clone()).flatten(),
                    |rows, [played, unplayed]| {
                        rows.keyed(
                            "waveform-played-bars",
                            &[],
                            self.side_control(0, &played, cx),
                        )
                        .keyed(
                            "waveform-unplayed-bars",
                            &[],
                            self.side_control(1, &unplayed, cx),
                        )
                    },
                )
                .when(!split, |rows| {
                    rows.keyed(
                        "waveform-gradient-mode",
                        &[],
                        choices_shared(
                            &gradient_choices(),
                            self.config.gradient,
                            |this: &mut Self, gradient, cx| {
                                this.config.gradient = gradient;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                    .when_some(
                        (self.config.gradient == Gradient::Custom)
                            .then(|| self.ramp_pickers.clone())
                            .flatten(),
                        |rows, [lo, hi]| {
                            rows.keyed(
                                "spectrum-gradient-base-color",
                                &[],
                                ColorPicker::new(&lo).small(),
                            )
                            .keyed(
                                "spectrum-gradient-tip-color",
                                &[],
                                ColorPicker::new(&hi).small(),
                            )
                        },
                    )
                })
                .keyed(
                    "waveform-split-channels",
                    &[],
                    toggle(
                        self.config.split_channels,
                        |this: &mut Self, on, cx| {
                            this.config.split_channels = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "waveform-scrobble-marker",
                    &[],
                    toggle(
                        self.config.scrobble_marker,
                        |this: &mut Self, on, cx| {
                            this.config.scrobble_marker = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "waveform-bookmarks",
                    &[],
                    toggle(
                        self.config.bookmarks,
                        |this: &mut Self, on, cx| {
                            this.config.bookmarks = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
            }))
            .section(Section::new(
                q,
                icons::AUDIO_WAVEFORM,
                rox_i18n::t!("waveform-section-live"),
                None,
                |rows| {
                    rows.keyed(
                        "waveform-live-mode",
                        &[],
                        choices_shared(
                            &live_mode_choices(),
                            mode,
                            |this: &mut Self, mode, cx| {
                                this.config.live = mode;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                    .when(mode == LiveMode::Trace, |rows| {
                        rows.keyed(
                            "waveform-live-window",
                            &[],
                            settings_ui::scalar(
                                &self.live_scrub,
                                &self.value_edit,
                                live_secs,
                                settings_ui::span(LIVE_SECS_MIN, LIVE_SECS_MAX, "s").hard(),
                                Self::set_live_secs,
                                cx,
                            ),
                        )
                    })
                    .when(mode == LiveMode::Motion, |rows| {
                        let field = div()
                            .flex()
                            .flex_col()
                            .gap(tokens::SPACE_XS)
                            .child(Input::new(&motion_input).small())
                            .when_some(motion_error, |d, error| {
                                let line =
                                    rox_i18n::t!("waveform-live-expression-error", reason = error);

                                d.child(div().text_xs().text_color(palette::tone_bad()).child(line))
                            });

                        rows.labelled(&rox_i18n::t!("waveform-live-expression"), &[], || {
                            panel::setting_block(
                                rox_i18n::t!("waveform-live-expression"),
                                Some(rox_i18n::t!("waveform-live-expression.description")),
                                Some(
                                    settings_ui::small_button(
                                        rox_i18n::t!("panel-reset"),
                                        icons::REFRESH_CW,
                                        self.config.live_motion() == LIVE_MOTION_DEFAULT,
                                        cx.listener(|this, _, window, cx| {
                                            this.reset_live_motion(window, cx)
                                        }),
                                    )
                                    .into_any_element(),
                                ),
                                field,
                            )
                            .into_any_element()
                        })
                    })
                },
            ))
    }
}

impl EventEmitter<PanelEvent> for WaveformPanel {}

impl Focusable for WaveformPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for WaveformPanel {
    fn panel_name(&self) -> &'static str {
        "waveform"
    }

    rox_panel_api::opens_settings!();

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        panel::title_text(
            self.config.chrome.title.as_deref(),
            rox_i18n::t!("panel-title-waveform"),
        )
    }

    fn tab_name(&self, _cx: &App) -> Option<SharedString> {
        self.config.chrome.title.clone().map(SharedString::from)
    }

    fn locked(&self, _cx: &App) -> bool {
        self.config.chrome.locked
    }

    fn inner_padding(&self, _cx: &App) -> bool {
        false
    }

    fn min_size(&self, _cx: &App) -> gpui::Size<Pixels> {
        crate::panel::chrome_min_size(
            &self.config.chrome,
            gpui::size(
                rox_dock::resizable::PANEL_MIN_SIZE,
                rox_dock::resizable::PANEL_MIN_SIZE,
            ),
        )
    }

    fn max_size(&self, cx: &App) -> gpui::Size<Pixels> {
        crate::panel::chrome_max_size(&self.config.chrome, self.min_size(cx))
    }

    fn dump(&self, _cx: &App) -> rox_dock::PanelState {
        let mut state = rox_dock::PanelState::new(self);
        state.info = rox_dock::PanelInfo::panel(
            serde_json::to_value(self.config.clone()).unwrap_or(serde_json::Value::Null),
        );
        state
    }

    fn on_added_to(
        &mut self,
        tab_panel: WeakEntity<TabPanel>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tab_panel = Some(tab_panel.clone());
        self.state
            .tab_hosts
            .update(cx, |hosts, _| hosts.report(tab_panel));
    }

    fn on_removed(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        self.tab_panel = None;
    }

    fn dropdown_menu(
        &mut self,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        let weak = cx.entity().downgrade();
        let menu = menu.item(
            PopupMenuItem::new(rox_i18n::t!("waveform-split-channels"))
                .checked(self.config.split_channels)
                .on_click(move |_, _, cx| {
                    let Some(this) = weak.upgrade() else { return };
                    this.update(cx, |this, cx| {
                        this.config.split_channels = !this.config.split_channels;
                        cx.notify();
                    });
                }),
        );
        let weak = cx.entity().downgrade();
        let menu = menu.item(
            PopupMenuItem::new(rox_i18n::t!("waveform-scrobble-marker"))
                .checked(self.config.scrobble_marker)
                .on_click(move |_, _, cx| {
                    let Some(this) = weak.upgrade() else { return };
                    this.update(cx, |this, cx| {
                        this.config.scrobble_marker = !this.config.scrobble_marker;
                        cx.notify();
                    });
                }),
        );
        let weak = cx.entity().downgrade();
        let menu = menu.item(
            PopupMenuItem::new(rox_i18n::t!("waveform-bookmarks"))
                .checked(self.config.bookmarks)
                .on_click(move |_, _, cx| {
                    let Some(this) = weak.upgrade() else { return };
                    this.update(cx, |this, cx| {
                        this.config.bookmarks = !this.config.bookmarks;
                        cx.notify();
                    });
                }),
        );
        let menu =
            panel_settings::rename_item(menu, &cx.entity(), self.tab_panel.clone(), window, cx);
        let menu = panel_settings::settings_item(menu, &cx.entity(), cx);
        let menu = panel::duplicate_item(
            menu,
            &cx.entity(),
            self.tab_panel.clone(),
            |this, _window, cx| {
                let (state, config) = {
                    let panel = this.read(cx);
                    (panel.state.clone(), panel.config.clone())
                };
                WaveformPanel::new(state, config, cx)
            },
        );
        panel::popout_item(
            menu,
            &cx.entity(),
            self.tab_panel.clone(),
            self.state.clone(),
            window,
        )
    }
}

impl Render for WaveformPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = self.config.chrome.clone();
        let focus = self.focus.clone();
        panel::themed(&chrome, || self.body(window, cx).track_focus(&focus))
    }
}

impl WaveformPanel {
    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let player = self.state.player.read(cx);

        let now = player.now_playing().filter(|_| !player.queue_ended());
        let playing = player.is_playing();
        let ab_state = player.ab_state();

        let between_tracks = now.is_none() && player.is_active() && !player.queue_ended();

        let live = now.as_ref().is_some_and(|now| now.live);

        let tick = Instant::now();
        if live && playing {
            self.motion_secs += tick.duration_since(self.motion_tick).as_secs_f32();
        }
        self.motion_tick = tick;

        if let Some(now) = &now {
            // Keyed on the file: a cue rip's tracks share one image.
            if let Some(path) = now.path()
                && self.track.as_deref() != Some(path)
            {
                self.start_decode(path.to_path_buf(), cx);
            }

            if now.path().is_none() && !live && self.remote.as_ref() != Some(&now.key) {
                self.start_remote(now.key.clone(), cx);
            }

            if now.path().is_none() && !live {
                self.grow(now.position_secs, now.duration_secs, &now.key, cx);
            }
        }

        let marker = (self.config.scrobble_marker)
            .then(|| self.state.scrobble_marker(cx))
            .flatten();

        let ab = now
            .as_ref()
            .and_then(|now| panel::ab_fractions(ab_state, now.duration_secs));

        let positional = position_bound::allowed(&self.state, cx);

        let marks = match (&now, self.config.bookmarks && positional) {
            (Some(now), true) => {
                let key = now.key.clone();
                let duration = now.duration_secs;
                bookmark_ui::marks(self.marks_for(&key, cx), duration)
            }
            _ => Vec::new(),
        };
        let hover_mark = self.hover_mark;
        let cues = match (&now, positional) {
            (Some(now), true) => {
                let key = now.key.clone();
                let duration = now.duration_secs;
                cue_ui::marks(self.cues_for(&key, cx), duration)
            }
            _ => Vec::new(),
        };
        let hovered_cue = self.hovered_cue;

        let gaps = match live && self.config.live == LiveMode::Trace {
            true => trace_gaps(
                &self.state.player.read(cx).live_gaps(),
                self.config.live_secs(),
            ),

            false => Vec::new(),
        };

        let mut hover_duration: Option<f64> = None;

        let opening = self.state.player.read(cx).opening().is_some();
        let body = match (&now, &self.peaks) {
            (Some(_), _) if live => match self.config.live {
                LiveMode::Off => {
                    self.from = Shape::Blank;
                    self.to = Shape::Blank;
                    div().into_any_element()
                }

                LiveMode::Trace => {
                    let width = self
                        .scrub
                        .width()
                        .map(|w| bar_count(w, &self.config))
                        .unwrap_or(LIVE_COLS);
                    self.live.step(&self.feed, self.config.live_secs(), width);
                    self.retarget(Shape::Live(self.live.shape.clone()));
                    self.strip(None, None, Vec::new(), Vec::new(), gaps.clone())
                        .into_any_element()
                }

                LiveMode::Motion => {
                    let expr = self.motion().expr.clone();
                    self.retarget(Shape::Motion(expr, self.motion_secs));
                    self.strip(None, None, Vec::new(), Vec::new(), Vec::new())
                        .into_any_element()
                }
            },
            (_, _) if opening => {
                self.retarget(Shape::Placeholder(None));
                self.strip(None, None, Vec::new(), Vec::new(), Vec::new())
                    .into_any_element()
            }

            (None, _) if between_tracks => self
                .strip(marker, ab, marks.clone(), cues.clone(), Vec::new())
                .into_any_element(),
            (None, _) | (Some(_), Peaks::None) => {
                self.from = Shape::Blank;
                self.to = Shape::Blank;
                div().into_any_element()
            }
            (Some(_), Peaks::Failed) => {
                self.from = Shape::Blank;
                self.to = Shape::Blank;
                self.message(rox_i18n::t!("waveform-unavailable"))
                    .into_any_element()
            }
            (Some(_), Peaks::Decoding | Peaks::Waiting)
            | (Some(_), Peaks::Building(Building { shown: None, .. })) => {
                self.retarget(Shape::Placeholder(Some(self.stand_in_since)));
                self.strip(marker, ab, marks.clone(), cues.clone(), Vec::new())
                    .into_any_element()
            }
            (
                Some(now),
                Peaks::Building(Building {
                    shown: Some((lanes, known)),
                    ..
                }),
            ) => {
                let progress = now
                    .duration_secs
                    .filter(|d| *d > 0.0)
                    .map(|d| (now.position_secs / d) as f32)
                    .unwrap_or(0.0);
                hover_duration = now.duration_secs.filter(|d| *d > 0.0);
                self.retarget(Shape::Building(
                    lanes.clone(),
                    known.clone(),
                    Some(self.stand_in_since),
                    self.config.split_channels,
                    progress,
                ));
                self.strip(marker, ab, marks.clone(), cues.clone(), Vec::new())
                    .into_any_element()
            }
            (Some(now), Peaks::Ready(peaks)) => {
                let progress = now
                    .duration_secs
                    .filter(|d| *d > 0.0)
                    .map(|d| (now.position_secs / d) as f32)
                    .unwrap_or(0.0);
                hover_duration = now.duration_secs.filter(|d| *d > 0.0);
                self.retarget(Shape::Peaks(
                    peaks.clone(),
                    self.config.split_channels,
                    progress,
                ));
                self.strip(marker, ab, marks.clone(), cues.clone(), Vec::new())
                    .into_any_element()
            }
        };

        if !live || self.config.live != LiveMode::Trace {
            self.live.reset(&self.feed);
        }

        let morphing = rox_core::settings::motion_progress(self.morph_at, tokens::EASE_SECS) < 1.0;

        let still = match &self.to {
            Shape::Placeholder(since) | Shape::Building(_, _, since, ..) => {
                stand_in_still(self.epoch.elapsed().as_secs_f32(), *since)
            }
            _ => false,
        };
        let tapped = matches!(&self.peaks, Peaks::Building(building) if !building.trails());
        let generating = match self.to {
            Shape::Placeholder(_) => !rox_core::settings::reduce_motion() && !(still && tapped),
            Shape::Building(..) => !(still && tapped),
            _ => false,
        };
        let settling = between_tracks || morphing || generating;
        if wants_frames(self.config.live, live && playing, playing, settling) {
            window.request_animation_frame();
        }

        let insert =
            now.as_ref()
                .zip(hover_duration.filter(|_| positional))
                .map(|(now, duration)| {
                    seek::insert_layer(
                        &self.state,
                        &now.key,
                        duration,
                        &self.scrub,
                        &self.insert_at_ms,
                        cx,
                    )
                });

        div()
            .size_full()
            .bg(palette::bg_root())
            .relative()
            .when(!live, |d| {
                d.cursor_pointer().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                        this.scrub.begin();
                        if let Some(fraction) = this.scrub.fraction(event.position.x) {
                            panel::seek_fraction(&this.state.player, fraction, cx);
                        }
                        cx.notify();
                    }),
                )
            })
            // Ahead of the shape and both overlays: last in line for a right click. See
            // `seek::insert_layer`.
            .children(insert)
            .child(body)
            .when(live, |d| {
                let stream = now.as_ref().and_then(|now| now.stream);

                let behind = now
                    .as_ref()
                    .is_some_and(|now| seek::behind_live(now.shift.as_ref()));
                d.child(live_overlay(
                    stream,
                    !playing,
                    behind,
                    self.epoch.elapsed().as_secs_f32(),
                ))
            })
            .when_some(hover_duration, |d, duration| {
                d.child(panel::seek_hover(&self.scrub, duration, cx))
            })
            .when_some(
                now.as_ref()
                    .filter(|_| hover_duration.is_some() && !marks.is_empty()),
                |d, now| {
                    d.child(bookmark_ui::overlay(
                        &self.state,
                        &now.key,
                        &marks,
                        hover_mark,
                        &self.scrub,
                        |this: &mut Self, id, _| this.hover_mark = id,
                        cx,
                    ))
                },
            )
            .when_some(
                now.as_ref()
                    .filter(|_| hover_duration.is_some() && !cues.is_empty()),
                |d, now| {
                    d.child(cue_ui::overlay(
                        &self.state,
                        &now.key,
                        &cues,
                        hovered_cue,
                        &self.scrub,
                        |this: &mut Self, id, _| this.hovered_cue = id,
                        cx,
                    ))
                },
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed_with(frames: usize, level: f32) -> AudioFeed {
        let feed = AudioFeed::new();
        feed.set_sample_rate(48_000);
        let samples: Vec<f32> = (0..frames)
            .flat_map(|i| {
                let v = if i % 2 == 0 { level } else { -level };
                [v, v]
            })
            .collect();
        feed.push(&samples);
        feed
    }

    #[test]
    fn a_building_strip_draws_known_bins_and_the_stand_in_elsewhere() {
        let mut lanes = vec![vec![PeakBin::default(); 4]];
        lanes[0][1] = PeakBin {
            lo: -0.8,
            hi: 0.8,
            rms: 0.5,
        };
        let arrived = vec![None, Some(0.0), None, None];
        let shape = Shape::Building(Arc::new(lanes), Arc::new(arrived), None, false, 1.0);
        let layers = Layers {
            played: (palette::accent(), palette::accent()),
            unplayed: (palette::accent(), palette::accent()),
        };
        let bar = |i, t| {
            sample(
                &shape,
                0,
                1,
                i,
                4,
                i as f32 + 0.5,
                4.0,
                t,
                false,
                50.0,
                40.0,
                layers,
            )
        };

        assert_eq!(
            bar(0, 1.0).envelope,
            placeholder_tint(),
            "nothing came in here"
        );
        assert_eq!(
            bar(1, 1.0).envelope,
            palette::accent(),
            "a played bin in full"
        );
        assert!(bar(1, 1.0).top < 50.0 - 30.0, "at its own height");
    }

    #[test]
    fn a_long_stand_in_slows_to_a_stop() {
        let since = Some(10.0);
        assert_eq!(
            stand_in_clock(30.0, since),
            30.0,
            "pulses on the epoch clock"
        );
        assert_eq!(
            stand_in_clock(1e6, None),
            1e6,
            "the opening one never settles"
        );

        let at = 10.0 + STAND_IN_PULSE_SECS;
        let step = stand_in_clock(at + 0.01, since) - at;
        assert!((step - 0.01).abs() < 1e-3, "no jump in speed: {step}");

        let held = stand_in_clock(at + 60.0, since);
        assert!(held < at + STAND_IN_SETTLE_SECS + 1e-3);
        assert_eq!(stand_in_clock(at + 600.0, since), held, "then it holds");

        assert!(!stand_in_still(at, since));
        assert!(stand_in_still(at + 60.0, since));
        assert!(!stand_in_still(1e6, None));
    }

    #[test]
    fn reduce_motion_holds_the_stand_in_and_lands_a_bin_at_once() {
        let lanes = Arc::new(vec![vec![PeakBin {
            lo: -0.8,
            hi: 0.8,
            rms: 0.4,
        }]]);
        let layers = Layers {
            played: (palette::accent(), palette::accent()),
            unplayed: (palette::accent(), palette::accent()),
        };
        let top = |shape: &Shape, t, still| {
            sample(shape, 0, 1, 0, 1, 0.5, 1.0, t, still, 50.0, 40.0, layers).top
        };

        let waiting = Shape::Placeholder(None);
        assert_eq!(top(&waiting, 0.3, true), top(&waiting, 2.9, true));
        assert!(top(&waiting, 0.3, false) != top(&waiting, 0.5, false));

        let arrived = Shape::Building(lanes, Arc::new(vec![Some(1.0)]), None, false, 1.0);
        let full = top(&arrived, 1.0 + tokens::EASE_SECS, false);
        assert_eq!(top(&arrived, 1.0, true), full);
        assert!(top(&arrived, 1.0, false) != full);
    }

    #[test]
    fn a_bar_eases_in_from_the_stand_in() {
        let bin = |reach: f32| PeakBin {
            lo: -reach,
            hi: reach,
            rms: reach / 2.0,
        };
        let lanes = Arc::new(vec![vec![bin(0.1), bin(0.8)]]);
        let shape = |arrived| Shape::Building(lanes.clone(), Arc::new(arrived), None, false, 1.0);
        let layers = Layers {
            played: (palette::accent(), palette::accent()),
            unplayed: (palette::accent(), palette::accent()),
        };
        let top = |shape: &Shape, t| {
            sample(shape, 0, 1, 0, 1, 0.5, 1.0, t, false, 50.0, 40.0, layers).top
        };

        let both = shape(vec![Some(0.0), Some(0.0)]);
        let stand_in = |t| placeholder_sample(0, 0, 1, t, 50.0, 40.0).top;
        let full = top(&both, tokens::EASE_SECS);
        assert_eq!(
            top(&both, 0.0),
            stand_in(0.0),
            "the frame it lands, still the stand-in"
        );

        let mid = tokens::EASE_SECS / 2.0;
        let half = top(&both, mid);
        let (lo, hi) = (stand_in(mid).min(full), stand_in(mid).max(full));
        assert!(lo < half && half < hi, "halfway, between the two: {half}");

        let quiet = shape(vec![Some(0.0), None]);
        let late = shape(vec![Some(0.0), Some(1.0)]);
        assert_eq!(
            top(&late, 1.0),
            top(&quiet, 1.0),
            "no step the frame it lands"
        );
        assert_eq!(
            top(&late, 1.0 + tokens::EASE_SECS),
            full,
            "at the loud bin's height once it's in"
        );
    }

    #[test]
    fn the_tap_bins_what_plays_at_the_playhead() {
        let feed = AudioFeed::new();
        feed.set_sample_rate(48_000);
        let mut building = Building::tap(&feed, 10.0);

        feed.push(&vec![0.5; 4800 * 2]);
        building.advance(&feed, 5.0, 0.0);

        let (_, arrived) = building.shown.expect("something drew");
        let lit: Vec<usize> = (0..arrived.len())
            .filter(|&i| arrived[i].is_some())
            .collect();
        let mid = PEAK_BINS / 2;
        assert!(
            lit.first().is_some_and(|&i| i > mid - 30) && lit.last().is_some_and(|&i| i <= mid),
            "the tenth of a second before the middle: {lit:?}"
        );
    }

    #[test]
    fn a_bin_keeps_the_time_it_came_in() {
        let feed = AudioFeed::new();
        feed.set_sample_rate(48_000);
        let mut building = Building::tap(&feed, 10.0);

        feed.push(&vec![0.5; 4800 * 2]);
        building.advance(&feed, 5.0, 1.0);
        feed.push(&vec![0.5; 4800 * 2]);
        building.advance(&feed, 5.1, 2.0);

        let (_, arrived) = building.shown.expect("something drew");
        let stamps: Vec<f32> = arrived.iter().flatten().copied().collect();
        assert_eq!(
            stamps.first(),
            Some(&1.0),
            "the first batch keeps its stamp"
        );
        assert_eq!(stamps.last(), Some(&2.0), "the second batch gets its own");
    }

    #[test]
    fn the_trace_scrolls_a_fixed_number_of_columns() {
        let per_col = frames_per_col(48_000.0, LIVE_SECS_DEFAULT, LIVE_COLS);
        let feed = feed_with(per_col, 0.5);
        let mut trace = LiveTrace::new(LIVE_SECS_DEFAULT, LIVE_COLS);

        assert_eq!(trace.shape.len(), LIVE_COLS, "a fresh trace is full width");
        assert!(
            trace.step(&feed, LIVE_SECS_DEFAULT, LIVE_COLS),
            "a full column landed"
        );
        assert_eq!(trace.shape.len(), LIVE_COLS, "and the width didn't change");

        let newest = trace.cols.back().copied().expect("the column that landed");
        assert!((newest.hi - 0.5).abs() < 0.01);
        assert!((newest.lo + 0.5).abs() < 0.01);
        assert!((newest.rms - 0.5).abs() < 0.01, "a square wave is its peak");
        assert_eq!(
            trace.cols.front().copied().map(|bin| bin.hi),
            Some(0.0),
            "the oldest end is still the silence it started as"
        );
    }

    #[test]
    fn a_partial_column_waits() {
        let per_col = frames_per_col(48_000.0, LIVE_SECS_DEFAULT, LIVE_COLS);
        let feed = feed_with(per_col / 2, 0.5);
        let mut trace = LiveTrace::new(LIVE_SECS_DEFAULT, LIVE_COLS);

        assert!(
            !trace.step(&feed, LIVE_SECS_DEFAULT, LIVE_COLS),
            "nothing finished"
        );
        assert_eq!(trace.frames, per_col / 2, "the frames are held");
        assert!(
            trace.cols.iter().all(|bin| bin.hi == 0.0),
            "and no column moved"
        );
    }

    #[test]
    fn a_reset_forgets_the_station_and_skips_the_ring() {
        let feed = feed_with(4096, 0.5);
        let mut trace = LiveTrace::new(LIVE_SECS_DEFAULT, LIVE_COLS);

        trace.reset(&feed);
        assert_eq!(trace.cursor, 0, "an untouched trace is left alone");

        trace.step(&feed, LIVE_SECS_DEFAULT, LIVE_COLS);
        trace.reset(&feed);
        assert_eq!(trace.cursor, feed.written(), "caught up to the tap");
        assert_eq!(trace.secs, LIVE_SECS_DEFAULT, "the window survives a reset");
        assert!(trace.cols.iter().all(|bin| bin.hi == 0.0));
    }

    #[test]
    fn a_changed_window_starts_the_trace_over() {
        let per_col = frames_per_col(48_000.0, LIVE_SECS_DEFAULT, LIVE_COLS);
        let feed = feed_with(per_col * 2, 0.5);
        let mut trace = LiveTrace::new(LIVE_SECS_DEFAULT, LIVE_COLS);

        assert!(
            trace.step(&feed, LIVE_SECS_DEFAULT, LIVE_COLS),
            "columns landed"
        );
        assert!(
            trace.cols.iter().any(|bin| bin.hi > 0.0),
            "the trace has audio in it"
        );

        assert!(
            !trace.step(&feed, LIVE_SECS_MAX, LIVE_COLS),
            "the restart left nothing behind to finish a column with"
        );
        assert_eq!(trace.secs, LIVE_SECS_MAX, "the trace took the new window");
        assert_eq!(trace.shape.len(), LIVE_COLS, "the width never moves");
        assert!(
            trace.cols.iter().all(|bin| bin.hi == 0.0),
            "and the old columns are gone"
        );
        assert_eq!(trace.cursor, feed.written(), "caught up to the tap");
    }

    #[test]
    fn a_changed_width_starts_the_trace_over_at_the_new_bar_count() {
        let per_col = frames_per_col(48_000.0, LIVE_SECS_DEFAULT, LIVE_COLS);
        let feed = feed_with(per_col * 4, 0.5);
        let mut trace = LiveTrace::new(LIVE_SECS_DEFAULT, LIVE_COLS);
        trace.step(&feed, LIVE_SECS_DEFAULT, LIVE_COLS);
        assert!(trace.cols.iter().any(|bin| bin.hi > 0.0));

        assert!(
            !trace.step(&feed, LIVE_SECS_DEFAULT, 120),
            "the restart left nothing behind to finish a column with"
        );
        assert_eq!(trace.width, 120);
        assert_eq!(trace.shape.len(), 120, "one column per bar");
        assert!(trace.cols.iter().all(|bin| bin.hi == 0.0));
        assert_eq!(
            frames_per_col(48_000.0, LIVE_SECS_DEFAULT, 120),
            (48_000.0 * LIVE_SECS_DEFAULT) as usize / 120,
            "and each column now covers a wider slice of the window"
        );
    }

    #[test]
    fn a_column_covers_the_window_cut_into_columns() {
        for rate in [44_100.0, 48_000.0, 96_000.0] {
            for secs in [LIVE_SECS_MIN, LIVE_SECS_DEFAULT, LIVE_SECS_MAX] {
                let covered = frames_per_col(rate, secs, LIVE_COLS) as f32 / rate;
                assert!(
                    (covered - secs / LIVE_COLS as f32).abs() < 1e-4,
                    "{secs}s at {rate} Hz gave {covered}s a column"
                );
            }
        }
    }

    #[test]
    fn split_bars_color_each_side_of_the_playhead() {
        let bin = PeakBin {
            lo: -0.5,
            hi: 0.5,
            rms: 0.25,
        };
        let shape = Shape::Peaks(Arc::new(vec![vec![bin; 2]]), false, 0.5);
        let config = WaveformConfig {
            split_bars: true,
            played_bars: "#ff0000".into(),
            unplayed_bars: "#0000ff".into(),
            ..WaveformConfig::default()
        };
        let layers = Layers::for_config(&config);
        let bar = |i: usize| {
            sample(
                &shape,
                0,
                1,
                i,
                2,
                i as f32 + 0.5,
                2.0,
                0.0,
                false,
                50.0,
                40.0,
                layers,
            )
        };

        assert_eq!(bar(0).envelope, gpui::rgb(0xff0000), "behind the playhead");
        assert_eq!(bar(1).envelope, gpui::rgb(0x0000ff), "ahead of it");
    }

    #[test]
    fn a_bar_color_follows_a_link_and_shrugs_off_junk() {
        let palette = palette::eased();
        assert_eq!(bar_color("accent", "text_faint"), palette.accent, "linked");
        assert_eq!(
            bar_color(" highlight ", "accent"),
            palette.highlight,
            "trimmed"
        );
        assert_eq!(
            bar_color("#ff0000", "accent"),
            gpui::rgb(0xff0000),
            "a hex holds"
        );
        assert_eq!(
            bar_color("sparkle", "text_faint"),
            palette.text_faint,
            "junk takes the default link"
        );
    }

    #[test]
    fn config_accessors_swallow_junk() {
        for (set, want) in [
            (f32::NAN, LIVE_SECS_DEFAULT),
            (0.0, LIVE_SECS_MIN),
            (-30.0, LIVE_SECS_MIN),
            (600.0, LIVE_SECS_MAX),
            (f32::INFINITY, LIVE_SECS_MAX),
            (f32::NEG_INFINITY, LIVE_SECS_MIN),
        ] {
            let config = WaveformConfig {
                live_secs: set,
                ..WaveformConfig::default()
            };
            assert_eq!(config.live_secs(), want, "{set} landed wrong");
        }

        for set in ["", "   ", "\n\t"] {
            let config = WaveformConfig {
                live_motion: set.into(),
                ..WaveformConfig::default()
            };
            assert_eq!(
                config.live_motion(),
                LIVE_MOTION_DEFAULT,
                "{set:?} landed wrong"
            );
        }

        let config = WaveformConfig {
            live_motion: "  x * 2  ".into(),
            ..WaveformConfig::default()
        };
        assert_eq!(config.live_motion(), "x * 2", "read trimmed");
    }

    #[test]
    fn an_unknown_mode_takes_the_default_and_leaves_the_rest_alone() {
        let config: WaveformConfig = serde_json::from_str(r#"{"live":"sparkle","bar_gap":3.0}"#)
            .expect("the rest of the config still loads");
        assert_eq!(config.live, LiveMode::Motion);
        assert_eq!(config.bar_gap, 3.0);

        for (name, want) in [
            ("off", LiveMode::Off),
            ("trace", LiveMode::Trace),
            ("motion", LiveMode::Motion),
        ] {
            let config: WaveformConfig = serde_json::from_str(&format!(r#"{{"live":"{name}"}}"#))
                .expect("a name it knows loads");
            assert_eq!(config.live, want);
            assert_eq!(
                serde_json::to_value(config.live).ok(),
                Some(serde_json::Value::String(name.into())),
                "and goes back out as it came in"
            );
        }
    }

    #[test]
    fn a_bad_expression_falls_back_to_the_default() {
        let default = Motion::compile(LIVE_MOTION_DEFAULT);
        assert!(default.error.is_none(), "the default parses");

        let broken = Motion::compile("0.5 * sin(");
        let reason = broken.error.clone().expect("the row says what went wrong");
        assert!(reason.contains(" at "), "and where in the line: {reason}");
        for i in 0..16 {
            let x = i as f32 / 15.0;
            assert_eq!(
                broken.expr.eval(x, 0.5),
                default.expr.eval(x, 0.5),
                "the default shape is what's drawing"
            );
        }

        let mut motion = broken;
        motion.sync("x");
        assert!(motion.error.is_none());
        assert_eq!(motion.expr.eval(0.25, 0.0), 0.25);
    }

    #[test]
    fn a_bar_off_a_wild_expression_stays_on_the_strip() {
        let wild = |src: &str| {
            let expr = Expr::parse(src).expect("parses");
            motion_bin(&expr, 0.5, 0.0)
        };

        assert_eq!(wild("1 / 0").hi, 1.0, "an infinity clamps to the edge");
        assert_eq!(wild("sqrt(0 - 1)").hi, 0.0, "a NaN draws flat");
        assert_eq!(wild("0 - 99").hi, 1.0, "and the envelope is symmetric");
        let bin = wild("0.5");
        assert_eq!((bin.lo, bin.hi, bin.rms), (-0.5, 0.5, 0.25));
    }

    #[test]
    fn the_strip_off_over_a_station_asks_for_no_frames() {
        assert!(!wants_frames(LiveMode::Off, true, true, false));
        assert!(wants_frames(LiveMode::Trace, true, true, false));
        assert!(wants_frames(LiveMode::Motion, true, true, false));

        for mode in [LiveMode::Off, LiveMode::Trace, LiveMode::Motion] {
            assert!(
                !wants_frames(mode, false, true, false),
                "a playing file leaves the frames to the pump"
            );
            assert!(
                !wants_frames(mode, false, false, false),
                "and a settled paused strip parks"
            );

            assert!(wants_frames(mode, false, false, true));
        }
    }

    #[test]
    fn builtin_presets_round_trip_through_the_dump() {
        let presets = builtin_presets();
        let keys: std::collections::HashSet<_> = presets.iter().map(|(key, _)| *key).collect();
        assert_eq!(keys.len(), presets.len(), "preset keys are unique");

        for (key, config) in presets {
            let info = rox_dock::PanelInfo::panel(serde_json::to_value(&config).unwrap());
            let back: WaveformConfig = panel::config_from_info(&info);

            assert_eq!(back.bar_width, config.bar_width, "{key}");
            assert_eq!(back.bar_gap, config.bar_gap, "{key}");
            assert_eq!(back.outline, config.outline, "{key}");
            assert_eq!(back.loudness, config.loudness, "{key}");
            assert_eq!(back.shade_played, config.shade_played, "{key}");
            assert_eq!(back.split_bars, config.split_bars, "{key}");
            assert_eq!(back.played_bars, config.played_bars, "{key}");
            assert_eq!(back.unplayed_bars, config.unplayed_bars, "{key}");
            assert!(back.gradient == config.gradient, "{key}");
            assert_eq!(back.split_channels, config.split_channels, "{key}");
            assert_eq!(back.scrobble_marker, config.scrobble_marker, "{key}");
            assert_eq!(back.bookmarks, config.bookmarks, "{key}");
            assert_eq!(back.live, config.live, "{key}");
            assert!(back.chrome.title.is_none(), "{key}");
        }
    }
}
