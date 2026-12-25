use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use gpui::{
    App, Bounds, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, Path, Pixels, Point,
    Rgba, SharedString, Subscription, WeakEntity, Window, canvas, div, fill, point, prelude::*, px,
    size,
};
use gpui_component::Sizable as _;
use gpui_component::color_picker::{ColorPicker, ColorPickerEvent, ColorPickerState};
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use rox_dock::{Panel, PanelEvent, TabPanel};
use serde::{Deserialize, Serialize};

use rox_viz::AudioFeed;
use rox_viz::analysis::MAX_FFT_SIZE;
use rox_viz::pitch::{self, PitchTracker};

use crate::assets::icons;
use crate::design::palette;
use rox_panel_api::pace::{self, Pace, VisualRows as _};

use crate::panel::{
    self, AppState, PageBody, PanelChrome, PanelSettings, Query, ScrubState, Section,
    choices_shared, toggle,
};
use crate::panel_settings;
use crate::settings::ui as settings_ui;
use crate::spectrum::{CURVE_DEFAULT, Gradient, curve_rows, gradient_choices, ramp_color};

const WINDOW_MS_MIN: f32 = 1.0;
const WINDOW_MS_MAX: f32 = 100.0;

const GAIN_MIN: f32 = 0.25;
const GAIN_MAX: f32 = 16.0;

const LINE_W_MIN: f32 = 0.5;
const LINE_W_MAX: f32 = 4.0;

const PERSIST_MAX: f32 = 0.95;

const MAX_TRAILS: usize = 8;

const SEARCH_SPAN: usize = 3;

const MAX_PULL: usize = MAX_FFT_SIZE * 2;

const HEADROOM: f32 = 0.94;

const RAMP_STEPS: usize = 8;

const GRID_DIVS: usize = 8;

const MIN_COLS: usize = 2;
const MAX_COLS: usize = 4096;

const SILENT_AFTER: f32 = 0.15;

/// The clarity a pitch needs before the trace locks to it, and the lower one
/// it may sag to while locked, so a wavering note doesn't flip the trace
/// between the lock and the crossing from one frame to the next.
const LOCK_ON: f32 = 0.8;
const LOCK_HOLD: f32 = 0.6;

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Trigger {
    Off,
    #[default]
    Rising,
    Falling,
    /// Locks to the fundamental's period at a sub-sample offset, and takes
    /// the rising crossing while there's no clear pitch.
    Pitch,
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScopeChannels {
    #[default]
    Mono,
    Overlay,
    Split,
}

impl ScopeChannels {
    fn stereo(self) -> bool {
        self != ScopeChannels::Mono
    }
}

fn trigger_choices() -> [(SharedString, Trigger); 4] {
    [
        (rox_i18n::t!("oscilloscope-trigger-off"), Trigger::Off),
        (rox_i18n::t!("oscilloscope-trigger-rising"), Trigger::Rising),
        (
            rox_i18n::t!("oscilloscope-trigger-falling"),
            Trigger::Falling,
        ),
        (rox_i18n::t!("oscilloscope-trigger-pitch"), Trigger::Pitch),
    ]
}

fn channel_choices() -> [(SharedString, ScopeChannels); 3] {
    [
        (
            rox_i18n::t!("oscilloscope-channels-mono"),
            ScopeChannels::Mono,
        ),
        (
            rox_i18n::t!("oscilloscope-channels-overlay"),
            ScopeChannels::Overlay,
        ),
        (
            rox_i18n::t!("oscilloscope-channels-split"),
            ScopeChannels::Split,
        ),
    ]
}

/// `f32::clamp` passes NaN through; this swallows it.
fn sane(value: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if value.is_nan() {
        fallback
    } else {
        value.clamp(min, max)
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OscilloscopeConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    pub window_ms: f32,
    pub gain: f32,
    pub trigger: Trigger,
    pub trigger_level: f32,
    pub channels: ScopeChannels,
    pub line_width: f32,
    pub fill: bool,
    pub grid: bool,
    pub gradient: Gradient,
    pub gradient_lo: String,
    pub gradient_hi: String,
    pub gradient_curve: f32,
    pub persistence: f32,
    pub freeze: bool,

    /// The most frames a second it draws. None leaves it to the application's limits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_fps: Option<u32>,
}

impl Default for OscilloscopeConfig {
    fn default() -> Self {
        OscilloscopeConfig {
            chrome: PanelChrome::default(),
            window_ms: 20.0,
            gain: 1.0,
            trigger: Trigger::default(),
            trigger_level: 0.0,
            channels: ScopeChannels::default(),
            line_width: 1.5,
            fill: false,
            grid: true,
            gradient: Gradient::default(),
            gradient_lo: "#22aa44".into(),
            gradient_hi: "#dd3322".into(),
            gradient_curve: CURVE_DEFAULT,
            persistence: 0.0,
            freeze: true,
            max_fps: None,
        }
    }
}

pub fn builtin_presets() -> Vec<(&'static str, OscilloscopeConfig)> {
    vec![
        (
            "oscilloscope-preset-phosphor",
            OscilloscopeConfig {
                window_ms: 10.0,
                line_width: 1.0,
                persistence: 0.85,
                gradient: Gradient::Theme,
                ..OscilloscopeConfig::default()
            },
        ),
        (
            "oscilloscope-preset-sweep",
            OscilloscopeConfig {
                window_ms: 100.0,
                gain: 1.5,
                trigger: Trigger::Off,
                line_width: 1.0,
                fill: true,
                grid: false,
                ..OscilloscopeConfig::default()
            },
        ),
        (
            "oscilloscope-preset-zoom",
            OscilloscopeConfig {
                window_ms: 4.0,
                gain: 2.0,
                trigger_level: 0.05,
                line_width: 2.5,
                ..OscilloscopeConfig::default()
            },
        ),
        (
            "oscilloscope-preset-stereo",
            OscilloscopeConfig {
                window_ms: 30.0,
                channels: ScopeChannels::Split,
                fill: true,
                gradient: Gradient::Cover,
                ..OscilloscopeConfig::default()
            },
        ),
    ]
}

impl OscilloscopeConfig {
    fn window_ms(&self) -> f32 {
        sane(
            self.window_ms,
            WINDOW_MS_MIN,
            settings_ui::ceiling(WINDOW_MS_MIN, WINDOW_MS_MAX),
            20.0,
        )
    }

    fn line_w(&self) -> f32 {
        sane(
            self.line_width,
            LINE_W_MIN,
            settings_ui::ceiling(LINE_W_MIN, LINE_W_MAX),
            1.5,
        )
    }

    fn gain(&self) -> f32 {
        sane(self.gain, GAIN_MIN, GAIN_MAX, 1.0)
    }

    fn trigger_level(&self) -> f32 {
        sane(self.trigger_level, -1.0, 1.0, 0.0)
    }

    fn persistence(&self) -> f32 {
        sane(self.persistence, 0.0, PERSIST_MAX, 0.0)
    }

    fn trails(&self) -> usize {
        ((self.persistence() / PERSIST_MAX) * MAX_TRAILS as f32).round() as usize
    }

    fn custom_ramp(&self) -> (Rgba, Rgba) {
        (
            palette::parse_hex(&self.gradient_lo)
                .unwrap_or_else(|| palette::alpha(palette::text_faint(), 0x66)),
            palette::parse_hex(&self.gradient_hi).unwrap_or_else(palette::accent),
        )
    }
}

type Lane = Vec<(f32, f32)>;

fn trigger_at(samples: &[f32], slack: usize, trigger: Trigger, level: f32) -> Option<usize> {
    if trigger == Trigger::Off || slack == 0 {
        return None;
    }
    let end = slack.min(samples.len().saturating_sub(1));
    (0..end).find(|&i| {
        let (a, b) = (samples[i], samples[i + 1]);
        match trigger {
            Trigger::Rising | Trigger::Pitch => a <= level && b > level,
            Trigger::Falling => a >= level && b < level,
            Trigger::Off => false,
        }
    })
}

/// Where the fundamental rises through zero, at a sub-sample offset below
/// `slack`, or `None` while there's no pitch clear enough to lock to.
fn pitch_lock(
    tracker: &mut Option<PitchTracker>,
    locked: &mut bool,
    samples: &[f32],
    slack: usize,
    rate: u32,
) -> Option<f64> {
    let size = pitch::window_for(rate);
    if tracker.as_ref().is_none_or(|t| t.size() != size) {
        *tracker = Some(PitchTracker::new(size));
    }
    let found = tracker.as_mut()?.period(samples);

    let clarity = found.map_or(0.0, |p| p.clarity);
    *locked = clarity >= if *locked { LOCK_HOLD } else { LOCK_ON };
    if !*locked {
        return None;
    }
    pitch::rising_zero(samples, found?.period, slack)
}

/// Fits `n` samples starting `frac` of a sample into `samples` across
/// `cols` columns. A fractional start reads the sample after the window.
fn resample(samples: &[f32], n: usize, frac: f32, cols: usize) -> Lane {
    let last = samples.len() - 1;
    let at = |i: usize| {
        let a = samples[i];
        if frac == 0.0 {
            a
        } else {
            a + (samples[(i + 1).min(last)] - a) * frac
        }
    };

    let mut lane = Vec::with_capacity(cols);
    if n >= cols {
        for c in 0..cols {
            let from = c * n / cols;
            let to = ((c + 1) * n / cols).max(from + 1).min(n);
            let mut lo = f32::INFINITY;
            let mut hi = f32::NEG_INFINITY;
            for s in (from..to).map(at) {
                lo = lo.min(s);
                hi = hi.max(s);
            }

            if lo.is_finite() && hi.is_finite() {
                lane.push((lo, hi));
            } else {
                lane.push((0.0, 0.0));
            }
        }
    } else {
        let span = (n - 1) as f32;
        let steps = (cols - 1) as f32;
        for c in 0..cols {
            let pos = frac + c as f32 * span / steps;
            let i = (pos as usize).min(last);
            let next = samples[(i + 1).min(last)];
            let v = samples[i] + (next - samples[i]) * (pos - i as f32);
            let v = if v.is_finite() { v } else { 0.0 };
            lane.push((v, v));
        }
    }
    lane
}

struct Geometry {
    ox: f32,
    oy: f32,
    w: f32,
    fh: f32,
    amp: f32,
    split: bool,
}

impl Geometry {
    fn center(&self, lane: usize) -> f32 {
        let frame = if self.split { lane } else { 0 };
        self.oy + frame as f32 * self.fh + self.fh / 2.0
    }

    fn x(&self, col: usize, cols: usize) -> f32 {
        self.ox + col as f32 * self.w / (cols - 1).max(1) as f32
    }
}

fn push_quad(
    path: &mut Path<Pixels>,
    tl: Point<Pixels>,
    tr: Point<Pixels>,
    br: Point<Pixels>,
    bl: Point<Pixels>,
) {
    let solid = (point(0., 1.), point(0., 1.), point(0., 1.));
    path.push_triangle((tl, tr, br), solid);
    path.push_triangle((tl, br, bl), solid);
}

struct Scope {
    last_written: u64,
    last_fresh: Option<Instant>,
    left: Vec<f32>,
    right: Vec<f32>,
    trace: Vec<Lane>,
    trail: VecDeque<Vec<Lane>>,
    silent: bool,
    alive: bool,
    pitch: Option<PitchTracker>,
    locked: bool,
}

impl Scope {
    fn new() -> Self {
        Scope {
            last_written: 0,
            last_fresh: None,
            left: Vec::new(),
            right: Vec::new(),
            trace: Vec::new(),
            trail: VecDeque::new(),
            silent: true,
            alive: false,
            pitch: None,
            locked: false,
        }
    }

    fn step(&mut self, feed: &AudioFeed, cols: usize, config: &OscilloscopeConfig, hold: bool) {
        let written = feed.written();
        let fresh = written != self.last_written;
        self.last_written = written;

        if hold && !fresh {
            self.alive = false;
            return;
        }

        let now = Instant::now();
        if fresh {
            self.last_fresh = Some(now);
        }
        let stopped = self
            .last_fresh
            .is_none_or(|t| (now - t).as_secs_f32() > SILENT_AFTER);

        let trails = config.trails();
        while self.trail.len() > trails {
            self.trail.pop_front();
        }

        if fresh {
            let lanes = self.sample(feed, cols, config);
            if lanes.is_empty() {
                self.alive = true;
                return;
            }
            let previous = std::mem::replace(&mut self.trace, lanes);
            if trails > 0 && !previous.is_empty() {
                self.trail.push_back(previous);
                while self.trail.len() > trails {
                    self.trail.pop_front();
                }
            }
            self.silent = false;
            self.alive = true;
        } else if stopped {
            if self.trail.pop_front().is_some() {
                self.alive = true;
            } else if !self.silent {
                for lane in &mut self.trace {
                    lane.fill((0.0, 0.0));
                }
                self.silent = true;

                self.alive = false;
            } else {
                self.alive = false;
            }
        } else {
            self.alive = true;
        }
    }

    fn sample(&mut self, feed: &AudioFeed, cols: usize, config: &OscilloscopeConfig) -> Vec<Lane> {
        let Some((n, draw, rate)) = self.pull(feed, config) else {
            return Vec::new();
        };
        if cols < 2 {
            return Vec::new();
        }

        let start = self.trigger(n, draw, rate, config);
        let at = start.floor();
        let frac = (start - at) as f32;
        let at = at as usize;

        let mut lanes = vec![resample(&self.left[at..n], draw, frac, cols)];
        if config.channels.stereo() {
            lanes.push(resample(&self.right[at..n], draw, frac, cols));
        }
        lanes
    }

    /// Reads the newest audio into `left` and `right`, returning how much came
    /// back, how much of it draws, and the rate.
    fn pull(
        &mut self,
        feed: &AudioFeed,
        config: &OscilloscopeConfig,
    ) -> Option<(usize, usize, u32)> {
        let rate = feed.sample_rate().clamp(8_000, 384_000);
        let want = (config.window_ms() / 1000.0 * rate as f32) as usize;
        let want = want.clamp(2, MAX_PULL / SEARCH_SPAN);
        let mut total = want * SEARCH_SPAN;
        if config.trigger == Trigger::Pitch {
            total = total.max(want + pitch::window_for(rate));
        }
        let total = total.min(MAX_PULL);

        let stereo = config.channels.stereo();
        if self.left.len() < total {
            self.left.resize(total, 0.0);
        }
        if stereo && self.right.len() < total {
            self.right.resize(total, 0.0);
        }

        let n = if stereo {
            feed.latest_stereo(&mut self.left[..total], &mut self.right[..total])
        } else {
            feed.latest_mono(&mut self.left[..total])
        };
        let draw = want.min(n);
        (draw >= 2).then_some((n, draw, rate))
    }

    /// The trace's start in the pulled samples, fractional under a pitch lock.
    fn trigger(&mut self, n: usize, draw: usize, rate: u32, config: &OscilloscopeConfig) -> f64 {
        let slack = n - draw;
        let samples = &self.left[..n];

        if config.trigger == Trigger::Pitch {
            let lock = pitch_lock(&mut self.pitch, &mut self.locked, samples, slack, rate);
            if let Some(at) = lock {
                return at;
            }
        } else {
            self.locked = false;
        }

        trigger_at(samples, slack, config.trigger, config.trigger_level())
            .map_or(slack as f64, |at| at as f64)
    }

    fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window, config: &OscilloscopeConfig) {
        let w = f32::from(bounds.size.width);
        let h = f32::from(bounds.size.height);
        if w <= 0.0 || h <= 0.0 || self.trace.is_empty() {
            return;
        }
        let split = config.channels == ScopeChannels::Split && self.trace.len() > 1;
        let frames = if split { self.trace.len() } else { 1 };
        let fh = h / frames as f32;
        let geo = Geometry {
            ox: f32::from(bounds.origin.x),
            oy: f32::from(bounds.origin.y),
            w,
            fh,
            amp: fh / 2.0 * HEADROOM,
            split,
        };

        if config.grid {
            paint_grid(&geo, frames, h, window);
        }

        let fade = config.persistence();
        let depth = self.trail.len();
        for (i, frame) in self.trail.iter().enumerate() {
            paint_lanes(
                frame,
                &geo,
                window,
                config,
                fade.powi((depth - i) as i32),
                false,
            );
        }
        paint_lanes(&self.trace, &geo, window, config, 1.0, config.fill);
    }
}

fn paint_grid(geo: &Geometry, frames: usize, h: f32, window: &mut Window) {
    let center = palette::alpha(palette::gridline(), 0x3a);
    let rule = palette::alpha(palette::gridline(), 0x1c);
    let hair = |x: f32, y: f32, w: f32, h: f32| {
        Bounds::new(point(px(x), px(y)), size(px(w.max(1.0)), px(h.max(1.0))))
    };
    for frame in 0..frames {
        let yc = geo.oy + frame as f32 * geo.fh + geo.fh / 2.0;
        window.paint_quad(fill(hair(geo.ox, yc, geo.w, 1.0), center));
        for step in [0.5, 1.0] {
            for side in [-1.0, 1.0f32] {
                let y = yc + side * step * geo.amp;
                window.paint_quad(fill(hair(geo.ox, y, geo.w, 1.0), rule));
            }
        }
    }
    for div in 1..GRID_DIVS {
        let x = geo.ox + div as f32 * geo.w / GRID_DIVS as f32;
        window.paint_quad(fill(hair(x, geo.oy, 1.0, h), rule));
    }
}

fn paint_lanes(
    lanes: &[Lane],
    geo: &Geometry,
    window: &mut Window,
    config: &OscilloscopeConfig,
    fade: f32,
    filled: bool,
) {
    let gain = config.gain();
    let custom = config.custom_ramp();
    let half = config.line_w() / 2.0;
    let base = ramp_color(config.gradient, 0.0, custom, config.gradient_curve);
    for (i, lane) in lanes.iter().enumerate() {
        let cols = lane.len();
        if cols < 2 {
            continue;
        }
        let yc = geo.center(i);

        let lane_fade = if !geo.split && i > 0 {
            fade * 0.55
        } else {
            fade
        };
        let alpha = (255.0 * lane_fade).clamp(0.0, 255.0) as u8;
        if alpha == 0 {
            continue;
        }

        let mut edges = Vec::with_capacity(cols);
        for &(lo, hi) in lane {
            let lo = (lo * gain).clamp(-1.0, 1.0);
            let hi = (hi * gain).clamp(-1.0, 1.0);
            edges.push((
                yc - hi * geo.amp - half,
                yc - lo * geo.amp + half,
                lo.abs().max(hi.abs()),
            ));
        }

        let mut buckets: Vec<Option<Path<Pixels>>> = vec![None; RAMP_STEPS];
        let mut area: Option<Path<Pixels>> = None;
        for (c, pair) in edges.windows(2).enumerate() {
            let (up0, dn0, t0) = pair[0];
            let (up1, dn1, t1) = pair[1];
            let x0 = px(geo.x(c, cols));
            let x1 = px(geo.x(c + 1, cols));
            let (tl, tr) = (point(x0, px(up0)), point(x1, px(up1)));
            let (br, bl) = (point(x1, px(dn1)), point(x0, px(dn0)));

            if filled {
                let ftl = point(x0, px(up0.min(yc)));
                let ftr = point(x1, px(up1.min(yc)));
                let fbr = point(x1, px(dn1.max(yc)));
                let fbl = point(x0, px(dn0.max(yc)));
                push_quad(
                    area.get_or_insert_with(|| Path::new(ftl)),
                    ftl,
                    ftr,
                    fbr,
                    fbl,
                );
            }

            let t = t0.max(t1).clamp(0.0, 1.0);
            let step = ((t * RAMP_STEPS as f32) as usize).min(RAMP_STEPS - 1);
            push_quad(
                buckets[step].get_or_insert_with(|| Path::new(tl)),
                tl,
                tr,
                br,
                bl,
            );
        }

        if let Some(area) = area {
            window.paint_path(area, palette::alpha(base, alpha / 4));
        }
        for (step, path) in buckets.into_iter().enumerate() {
            let Some(path) = path else {
                continue;
            };
            let t = (step as f32 + 0.5) / RAMP_STEPS as f32;
            window.paint_path(
                path,
                palette::alpha(
                    ramp_color(config.gradient, t, custom, config.gradient_curve),
                    alpha,
                ),
            );
        }
    }
}

pub struct OscilloscopePanel {
    state: AppState,
    config: OscilloscopeConfig,
    feed: Arc<AudioFeed>,
    scope: Arc<Mutex<Scope>>,
    window_scrub: ScrubState,
    gain_scrub: ScrubState,
    level_scrub: ScrubState,
    line_w_scrub: ScrubState,
    persist_scrub: ScrubState,
    curve_scrub: ScrubState,
    value_edit: panel::ValueEdit,
    fps_scrub: ScrubState,
    pace: Pace,
    ramp_pickers: Option<[Entity<ColorPickerState>; 2]>,
    _ramp_changes: Vec<Subscription>,
    focus: FocusHandle,
    tab_panel: Option<WeakEntity<TabPanel>>,
    _player_changed: Subscription,
}

impl OscilloscopePanel {
    pub fn new(state: AppState, config: OscilloscopeConfig, cx: &mut Context<Self>) -> Self {
        let _player_changed =
            crate::player::observe_clock(&state.player, cx, |this: &mut Self, _, cx| {
                this.pace.notify(
                    rox_panel_api::share::fps(cx.entity_id(), this.config.max_fps),
                    cx,
                )
            });
        OscilloscopePanel {
            config,
            feed: state.player.read(cx).feed(),
            state,
            scope: Arc::new(Mutex::new(Scope::new())),
            window_scrub: ScrubState::default(),
            gain_scrub: ScrubState::default(),
            level_scrub: ScrubState::default(),
            line_w_scrub: ScrubState::default(),
            persist_scrub: ScrubState::default(),
            curve_scrub: ScrubState::default(),
            value_edit: panel::ValueEdit::default(),
            fps_scrub: ScrubState::default(),
            pace: Pace::default(),
            ramp_pickers: None,
            _ramp_changes: Vec::new(),
            focus: cx.focus_handle().tab_stop(true),
            tab_panel: None,
            _player_changed,
        }
    }

    fn set_window_ms(&mut self, ms: f32, cx: &mut Context<Self>) {
        self.config.window_ms = ms;
        cx.notify();
    }

    fn set_trigger_level(&mut self, level: f32, cx: &mut Context<Self>) {
        self.config.trigger_level = level;
        cx.notify();
    }

    fn set_line_width(&mut self, width: f32, cx: &mut Context<Self>) {
        self.config.line_width = width;
        cx.notify();
    }

    fn set_persistence(&mut self, persistence: f32, cx: &mut Context<Self>) {
        self.config.persistence = persistence;
        cx.notify();
    }

    fn set_gain(&mut self, fraction: f32, cx: &mut Context<Self>) {
        self.config.gain = GAIN_MIN * (GAIN_MAX / GAIN_MIN).powf(fraction.clamp(0.0, 1.0));
        cx.notify();
    }

    fn config_menu(
        &self,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        type ConfigToggle = (
            SharedString,
            fn(&OscilloscopePanel) -> bool,
            fn(&mut OscilloscopePanel),
        );
        let toggles: Vec<ConfigToggle> = vec![
            (
                rox_i18n::t!("oscilloscope-grid"),
                |this| this.config.grid,
                |this| this.config.grid = !this.config.grid,
            ),
            (
                rox_i18n::t!("oscilloscope-fill"),
                |this| this.config.fill,
                |this| this.config.fill = !this.config.fill,
            ),
        ];
        let panel = cx.entity();
        let submenu = PopupMenu::build(window, cx, move |mut submenu, _, cx| {
            panel::follow_panel(&panel, cx);
            for (label, is_on, set) in toggles {
                submenu = submenu.item(panel::check_row(
                    label,
                    None,
                    is_on,
                    move |this, _| set(this),
                    &panel,
                ));
            }
            submenu
        });
        menu.item(PopupMenuItem::submenu(
            rox_i18n::t!("library-menu-display"),
            submenu,
        ))
    }

    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        self.pace.drawn();

        let player = self.state.player.read(cx);
        let session = player.now_playing().is_some();
        let playing = player.is_playing();

        let hold = self.config.freeze && session && !playing && !player.queue_ended();
        if !playing && self.scope.lock().unwrap().alive {
            self.pace.next_frame(
                rox_panel_api::share::fps(cx.entity_id(), self.config.max_fps),
                window,
                cx,
            );
        }

        let config = self.config.clone();
        let scope = self.scope.clone();
        let feed = self.feed.clone();
        div().size_full().relative().bg(palette::bg_root()).child(
            canvas(
                move |_, _, _| {},
                move |bounds, _, window, _| {
                    let cols = (f32::from(bounds.size.width) as usize).clamp(MIN_COLS, MAX_COLS);
                    let mut scope = scope.lock().unwrap();
                    scope.step(&feed, cols, &config, hold);
                    scope.paint(bounds, window, &config);
                },
            )
            .size_full(),
        )
    }
}

impl PanelSettings for OscilloscopePanel {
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
            let mut build = |seed: Rgba, write: fn(&mut Self, Rgba)| {
                let picker = cx.new(|cx| ColorPickerState::new(window, cx).default_value(seed));
                let sub = cx.subscribe_in(
                    &picker,
                    window,
                    move |this, _, event: &ColorPickerEvent, _, cx| {
                        let ColorPickerEvent::Change(color) = event;
                        if let Some(color) = color {
                            write(this, Rgba::from(*color));
                            cx.notify();
                        }
                    },
                );
                self._ramp_changes.push(sub);
                picker
            };
            let lo = build(lo, |this, c| this.config.gradient_lo = palette::to_hex(c));
            let hi = build(hi, |this, c| this.config.gradient_hi = palette::to_hex(c));
            self.ramp_pickers = Some([lo, hi]);
        }
        let window_ms = self.config.window_ms();
        let gain = self.config.gain();
        let level = self.config.trigger_level();
        let line_w = self.config.line_w();
        let persistence = self.config.persistence();

        let max_fps = self.config.max_fps;

        let rate = pace::max_fps_control(
            &self.fps_scrub,
            &self.value_edit,
            max_fps,
            |this: &mut Self, fps, cx| {
                this.config.max_fps = fps;

                cx.notify();
            },
            cx,
        );

        PageBody::new()
            .section(Section::new(
                q,
                icons::ACTIVITY,
                rox_i18n::t!("viz-section-signal"),
                None,
                |rows| {
                    rows.max_fps_row(
                        "panel-max-fps",
                        &["fps", "frame rate", "maximum", "performance"],
                        rate,
                        max_fps,
                    )
                    .keyed(
                        "oscilloscope-window",
                        &[],
                        settings_ui::scalar(
                            &self.window_scrub,
                            &self.value_edit,
                            window_ms,
                            settings_ui::span(WINDOW_MS_MIN, WINDOW_MS_MAX, " ms"),
                            Self::set_window_ms,
                            cx,
                        ),
                    )
                    .keyed(
                        "oscilloscope-gain",
                        &[],
                        panel::value_slider_edit(
                            &self.gain_scrub,
                            &self.value_edit,
                            (gain / GAIN_MIN).ln() / (GAIN_MAX / GAIN_MIN).ln(),
                            format!("{gain:.2}x"),
                            format!("{gain:.2}"),
                            |v| (v.max(GAIN_MIN) / GAIN_MIN).ln() / (GAIN_MAX / GAIN_MIN).ln(),
                            Self::set_gain,
                            cx,
                        ),
                    )
                    .keyed(
                        "oscilloscope-trigger",
                        &[],
                        choices_shared(
                            &trigger_choices(),
                            self.config.trigger,
                            |this: &mut Self, trigger, cx| {
                                this.config.trigger = trigger;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                    .when(self.config.trigger != Trigger::Off, |rows| {
                        rows.keyed(
                            "oscilloscope-trigger-level",
                            &[],
                            settings_ui::scalar(
                                &self.level_scrub,
                                &self.value_edit,
                                level,
                                settings_ui::span(-1.0, 1.0, "").decimals(2).hard(),
                                Self::set_trigger_level,
                                cx,
                            ),
                        )
                    })
                    .keyed(
                        "oscilloscope-channels",
                        &[],
                        choices_shared(
                            &channel_choices(),
                            self.config.channels,
                            |this: &mut Self, channels, cx| {
                                this.config.channels = channels;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                },
            ))
            .section(Section::new(
                q,
                icons::AUDIO_WAVEFORM,
                rox_i18n::t!("oscilloscope-section-trace"),
                None,
                |rows| {
                    rows.keyed(
                        "oscilloscope-line-width",
                        &[],
                        settings_ui::scalar(
                            &self.line_w_scrub,
                            &self.value_edit,
                            line_w,
                            settings_ui::span(LINE_W_MIN, LINE_W_MAX, " px").decimals(1),
                            Self::set_line_width,
                            cx,
                        ),
                    )
                    .keyed(
                        "oscilloscope-fill",
                        &[],
                        toggle(
                            self.config.fill,
                            |this: &mut Self, on, cx| {
                                this.config.fill = on;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                    .keyed(
                        "oscilloscope-persistence",
                        &[],
                        settings_ui::scalar(
                            &self.persist_scrub,
                            &self.value_edit,
                            persistence,
                            settings_ui::span(0.0, PERSIST_MAX, "").decimals(2).hard(),
                            Self::set_persistence,
                            cx,
                        ),
                    )
                },
            ))
            .section(Section::new(
                q,
                icons::PALETTE,
                rox_i18n::t!("viz-section-color"),
                None,
                |rows| {
                    rows.keyed(
                        "oscilloscope-gradient-mode",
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
                    .when(self.config.gradient != Gradient::Off, |rows| {
                        curve_rows(
                            rows,
                            &self.curve_scrub,
                            &self.value_edit,
                            self.config.gradient_curve,
                            |this: &mut Self, curve, cx| {
                                this.config.gradient_curve = curve;
                                cx.notify();
                            },
                            cx,
                        )
                    })
                },
            ))
            .section(Section::new(
                q,
                icons::LAYOUT_GRID,
                rox_i18n::t!("viz-section-scale"),
                None,
                |rows| {
                    rows.keyed(
                        "oscilloscope-grid",
                        &[],
                        toggle(
                            self.config.grid,
                            |this: &mut Self, on, cx| {
                                this.config.grid = on;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                },
            ))
    }

    fn behavior_section(
        &mut self,
        q: &Query,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Section> {
        vec![Section::new(
            q,
            icons::PAUSE,
            rox_i18n::t!("viz-section-playback"),
            None,
            |rows| {
                rows.keyed(
                    "oscilloscope-hold-on-pause",
                    &[],
                    toggle(
                        self.config.freeze,
                        |this: &mut Self, on, cx| {
                            this.config.freeze = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
            },
        )]
    }
}

impl EventEmitter<PanelEvent> for OscilloscopePanel {}

impl Focusable for OscilloscopePanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for OscilloscopePanel {
    fn panel_name(&self) -> &'static str {
        "oscilloscope"
    }

    rox_panel_api::opens_settings!();

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        panel::title_text(
            self.config.chrome.title.as_deref(),
            rox_i18n::t!("panel-title-oscilloscope"),
        )
    }

    rox_panel_api::chrome_panel!();

    fn inner_padding(&self, _cx: &App) -> bool {
        false
    }

    fn min_size(&self, _cx: &App) -> gpui::Size<gpui::Pixels> {
        crate::panel::chrome_min_size(
            &self.config.chrome,
            gpui::size(
                rox_dock::resizable::PANEL_MIN_SIZE,
                rox_dock::resizable::PANEL_MIN_SIZE,
            ),
        )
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
        let menu = self.config_menu(menu, window, cx);
        let menu = panel_settings::rename_item(
            menu,
            &cx.entity(),
            self,
            self.tab_panel.clone(),
            window,
            cx,
        );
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
                OscilloscopePanel::new(state, config, cx)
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

impl Render for OscilloscopePanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = self.config.chrome.clone();
        let focus = self.focus.clone();
        panel::themed(&chrome, || self.body(window, cx).track_focus(&focus))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_trigger_finds_the_first_rising_crossing() {
        let samples: Vec<f32> = (0..400)
            .map(|i| (i as f32 * std::f32::consts::TAU / 40.0).sin())
            .collect();
        let at = trigger_at(&samples, 200, Trigger::Rising, 0.0).unwrap();
        assert!(at < 200);
        assert!(samples[at] <= 0.0 && samples[at + 1] > 0.0);
    }

    #[test]
    fn the_falling_trigger_takes_the_other_side() {
        let samples: Vec<f32> = (0..400)
            .map(|i| (i as f32 * std::f32::consts::TAU / 40.0).sin())
            .collect();
        let at = trigger_at(&samples, 200, Trigger::Falling, 0.0).unwrap();
        assert!(samples[at] >= 0.0 && samples[at + 1] < 0.0);
    }

    #[test]
    fn no_crossing_reports_none() {
        let flat = vec![0.5f32; 100];
        assert_eq!(trigger_at(&flat, 50, Trigger::Rising, 0.0), None);
        assert_eq!(trigger_at(&flat, 50, Trigger::Off, 0.0), None);
        assert_eq!(trigger_at(&flat, 0, Trigger::Rising, 0.0), None);
    }

    #[test]
    fn columns_keep_both_ends_of_what_they_cover() {
        let lane = resample(&[0.0, -0.5, 1.0, 0.25], 4, 0.0, 2);
        assert_eq!(lane, vec![(-0.5, 0.0), (0.25, 1.0)]);
    }

    #[test]
    fn a_short_window_interpolates_instead_of_stepping() {
        let lane = resample(&[0.0, 1.0], 2, 0.0, 3);
        assert_eq!(lane.len(), 3);
        assert_eq!(lane[0], (0.0, 0.0));
        assert_eq!(lane[1], (0.5, 0.5));
        assert_eq!(lane[2], (1.0, 1.0));
    }

    #[test]
    fn a_fractional_start_reads_between_samples() {
        let ramp = [0.0, 1.0, 2.0, 3.0];
        assert_eq!(
            resample(&ramp, 3, 0.5, 3),
            vec![(0.5, 0.5), (1.5, 1.5), (2.5, 2.5)]
        );
        let lane = resample(&ramp, 2, 0.25, 3);
        assert_eq!(lane, vec![(0.25, 0.25), (0.75, 0.75), (1.25, 1.25)]);
    }

    #[test]
    fn garbage_samples_flatten_rather_than_escaping() {
        let lane = resample(&[f32::NAN, f32::NAN, f32::NAN, f32::NAN], 4, 0.0, 2);
        assert!(lane.iter().all(|&(lo, hi)| lo == 0.0 && hi == 0.0));
    }

    #[test]
    fn config_accessors_swallow_junk() {
        let config = OscilloscopeConfig {
            window_ms: f32::NAN,
            gain: -4.0,
            trigger_level: 12.0,
            line_width: f32::NAN,
            persistence: f32::INFINITY,
            ..OscilloscopeConfig::default()
        };
        assert_eq!(config.window_ms(), 20.0);
        assert_eq!(config.gain(), GAIN_MIN);
        assert_eq!(config.trigger_level(), 1.0);
        assert_eq!(config.line_w(), 1.5);
        assert_eq!(config.persistence(), PERSIST_MAX);
        assert_eq!(config.trails(), MAX_TRAILS);
    }

    #[test]
    fn persistence_off_keeps_no_trail() {
        assert_eq!(OscilloscopeConfig::default().trails(), 0);
    }

    #[test]
    fn builtin_presets_round_trip_through_the_dump() {
        let presets = builtin_presets();
        let keys: std::collections::HashSet<_> = presets.iter().map(|(key, _)| *key).collect();
        assert_eq!(keys.len(), presets.len(), "preset keys are unique");

        for (key, config) in presets {
            let info = rox_dock::PanelInfo::panel(serde_json::to_value(&config).unwrap());
            let back: OscilloscopeConfig = panel::config_from_info(&info);

            assert_eq!(back.window_ms, config.window_ms, "{key}");
            assert_eq!(back.gain, config.gain, "{key}");
            assert!(back.trigger == config.trigger, "{key}");
            assert_eq!(back.trigger_level, config.trigger_level, "{key}");
            assert!(back.channels == config.channels, "{key}");
            assert_eq!(back.line_width, config.line_width, "{key}");
            assert_eq!(back.fill, config.fill, "{key}");
            assert_eq!(back.grid, config.grid, "{key}");
            assert!(back.gradient == config.gradient, "{key}");
            assert_eq!(back.persistence, config.persistence, "{key}");
            assert_eq!(back.freeze, config.freeze, "{key}");
            assert!(back.chrome.title.is_none(), "{key}");
        }
    }

    const RATE: u32 = 44_100;

    /// Streams a stereo source into a feed a frame at a time, the way the
    /// pump does, and returns where in the source's period each frame's
    /// trace started, in samples.
    fn trigger_positions(
        config: &OscilloscopeConfig,
        source: impl Fn(f64) -> f32,
        period: f64,
        frames: usize,
    ) -> Vec<f64> {
        let feed = AudioFeed::new();
        feed.set_sample_rate(RATE);
        let mut scope = Scope::new();
        let mut cursor = 0usize;
        let mut chunk = Vec::new();

        (0..frames + 8)
            .filter_map(|k| {
                chunk.clear();
                for _ in 0..735 + (k * 37) % 23 {
                    let s = source(cursor as f64);
                    chunk.extend([s, s]);
                    cursor += 1;
                }
                feed.push(&chunk);

                let (n, draw, rate) = scope.pull(&feed, config).unwrap();
                let start = scope.trigger(n, draw, rate, config);
                let t = (feed.written() / 2) as f64 - n as f64 + start;
                (k >= 8).then_some(t.rem_euclid(period))
            })
            .collect()
    }

    /// The largest frame-to-frame move of the trace against its source, in
    /// samples, wrapped to the nearest period.
    fn jitter(positions: &[f64], period: f64) -> f64 {
        positions
            .windows(2)
            .map(|pair| {
                let d = (pair[1] - pair[0]).rem_euclid(period);
                d.min(period - d)
            })
            .fold(0.0, f64::max)
    }

    fn sine(hz: f64) -> impl Fn(f64) -> f32 {
        move |t| (std::f64::consts::TAU * hz * t / RATE as f64).sin() as f32 * 0.5
    }

    fn with_trigger(trigger: Trigger) -> OscilloscopeConfig {
        OscilloscopeConfig {
            trigger,
            ..OscilloscopeConfig::default()
        }
    }

    #[test]
    fn the_pitch_lock_holds_a_tone_the_crossing_jitters_on() {
        for hz in [110.0, 220.0, 441.7, 1234.5] {
            let period = RATE as f64 / hz;
            let rising = jitter(
                &trigger_positions(&with_trigger(Trigger::Rising), sine(hz), period, 60),
                period,
            );
            let locked = jitter(
                &trigger_positions(&with_trigger(Trigger::Pitch), sine(hz), period, 60),
                period,
            );
            assert!(rising > 0.5, "{hz} Hz: the crossing moved only {rising}");
            assert!(locked < 0.001, "{hz} Hz: the lock moved {locked}");
        }
    }

    #[test]
    fn the_pitch_lock_holds_at_every_window_length() {
        let period = RATE as f64 / 196.0;
        for window_ms in [1.0, 4.0, 20.0, 100.0] {
            let config = OscilloscopeConfig {
                window_ms,
                ..with_trigger(Trigger::Pitch)
            };
            let locked = jitter(&trigger_positions(&config, sine(196.0), period, 30), period);
            assert!(locked < 0.001, "{window_ms} ms: the lock moved {locked}");
        }
    }

    #[test]
    fn without_a_pitch_the_lock_takes_the_rising_crossing() {
        let mut seed = 0x9e37_79b9u32;
        let noise: Vec<f32> = (0..8192)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                seed as f32 / u32::MAX as f32 - 0.5
            })
            .collect();

        let feed = AudioFeed::new();
        feed.set_sample_rate(RATE);
        let stereo: Vec<f32> = noise.iter().flat_map(|&s| [s, s]).collect();
        feed.push(&stereo);

        let mut scope = Scope::new();
        let pitch = with_trigger(Trigger::Pitch);
        let (n, draw, rate) = scope.pull(&feed, &pitch).unwrap();
        let locked = scope.trigger(n, draw, rate, &pitch);
        assert!(!scope.locked);

        let rising = trigger_at(&scope.left[..n], n - draw, Trigger::Rising, 0.0).unwrap();
        assert_eq!(locked, rising as f64);
        assert_eq!(scope.sample(&feed, 64, &pitch).len(), 1);
    }

    #[test]
    fn silence_under_the_lock_draws_flat_without_panicking() {
        let feed = AudioFeed::new();
        feed.set_sample_rate(RATE);
        feed.push(&vec![0.0; 16_384]);

        let mut scope = Scope::new();
        let config = OscilloscopeConfig {
            channels: ScopeChannels::Split,
            ..with_trigger(Trigger::Pitch)
        };
        let lanes = scope.sample(&feed, 64, &config);
        assert_eq!(lanes.len(), 2);
        assert!(
            lanes
                .iter()
                .flatten()
                .all(|&(lo, hi)| lo == 0.0 && hi == 0.0)
        );

        feed.push(&vec![f32::NAN; 16_384]);
        let lanes = scope.sample(&feed, 64, &config);
        assert!(
            lanes
                .iter()
                .flatten()
                .all(|&(lo, hi)| lo == 0.0 && hi == 0.0)
        );
    }

    #[test]
    fn a_short_feed_falls_back_instead_of_locking() {
        let feed = AudioFeed::new();
        feed.set_sample_rate(RATE);
        let tone: Vec<f32> = (0..300).flat_map(|t| [sine(220.0)(t as f64); 2]).collect();
        feed.push(&tone);

        let mut scope = Scope::new();
        let lanes = scope.sample(&feed, 64, &with_trigger(Trigger::Pitch));
        assert_eq!(lanes.len(), 1);
        assert!(!scope.locked);
    }

    #[test]
    fn saved_configs_keep_their_trigger() {
        for (saved, trigger) in [
            (r#"{"trigger":"off"}"#, Trigger::Off),
            (
                r#"{"trigger":"rising","trigger_level":0.1}"#,
                Trigger::Rising,
            ),
            (r#"{"trigger":"falling"}"#, Trigger::Falling),
            (r#"{"window_ms":10.0}"#, Trigger::Rising),
        ] {
            let info = rox_dock::PanelInfo::panel(serde_json::from_str(saved).unwrap());
            let config: OscilloscopeConfig = panel::config_from_info(&info);
            assert!(config.trigger == trigger, "{saved}");
        }
        assert!(OscilloscopeConfig::default().trigger == Trigger::Rising);
    }

    #[test]
    fn the_pitch_trigger_saves_as_pitch() {
        let config = with_trigger(Trigger::Pitch);
        let value = serde_json::to_value(&config).unwrap();
        assert_eq!(value["trigger"], "pitch");

        let back: OscilloscopeConfig = panel::config_from_info(&rox_dock::PanelInfo::panel(value));
        assert!(back.trigger == Trigger::Pitch);
    }
}
