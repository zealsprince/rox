use std::sync::{Arc, Mutex};
use std::time::Instant;

use gpui::{
    App, BorderStyle, Bounds, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, Path,
    Rgba, SharedString, Subscription, WeakEntity, Window, canvas, div, fill, linear_color_stop,
    linear_gradient, point, prelude::*, px, relative, rems, size,
};
use gpui_component::Sizable as _;
use gpui_component::color_picker::{ColorPicker, ColorPickerEvent, ColorPickerState};
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use rox_dock::{Panel, PanelEvent, TabPanel};
use rox_panel_kit::axis::{fmt_axis_hz, fmt_hz};
use rox_panel_kit::config::is_true;
use serde::{Deserialize, Serialize};

use rox_viz::AudioFeed;
use rox_viz::analysis::{
    MAX_FFT_SIZE, MIN_FFT_SIZE, hz_ladder, hz_to_mel, linear_bands, log_bands, mel_bands, mel_to_hz,
};

use crate::assets::icons;
use crate::design::{palette, tokens};
use rox_panel_api::pace::{self, Pace, VisualRows as _};

use crate::panel::{
    self, AppState, PageBody, PanelChrome, PanelSettings, Query, Rows, ScrubState, Section,
    choices, choices_shared, toggle,
};
use crate::panel_settings;
use crate::settings::ui as settings_ui;

const MIN_BARS: usize = 16;
const MAX_BARS: usize = 512;

const MIN_HEIGHT: gpui::Pixels = gpui::px(16.);

const BAR_W_MIN: f32 = 1.0;
const BAR_W_MAX: f32 = 12.0;

const BAR_GAP_MIN: f32 = 0.0;
const BAR_GAP_MAX: f32 = 8.0;

const OUTLINE_W_MIN: f32 = 1.0;
const OUTLINE_W_MAX: f32 = 4.0;

const BLOCK_H_MIN: f32 = 2.0;
const BLOCK_H_MAX: f32 = 12.0;
const BLOCK_GAP_MIN: f32 = 0.0;
const BLOCK_GAP_MAX: f32 = 4.0;

const LINE_W: f32 = 1.5;

const SLIDER_MIN_HZ: f32 = 20.0;
const SLIDER_MAX_HZ: f32 = 20_000.0;

const MIN_RATIO: f32 = 2.0;

const C0_HZ: f32 = 16.352;

const FLOOR_DB: f32 = -66.0;
const CEIL_DB: f32 = -12.0;

const FLOOR_MIN: f32 = -120.0;
const FLOOR_MAX: f32 = -40.0;
const CEIL_MIN: f32 = -40.0;
const CEIL_MAX: f32 = 0.0;

const MIN_DB_SPAN: f32 = 6.0;

/// The 40/s rise and 10/s fall the bars were tuned at, as time constants.
const ATTACK_MS: f32 = 25.0;
const RELEASE_MS: f32 = 100.0;

const ATTACK_MS_MIN: f32 = 1.0;
const ATTACK_MS_MAX: f32 = 500.0;
const RELEASE_MS_MIN: f32 = 10.0;
const RELEASE_MS_MAX: f32 = 2000.0;

/// How far up the panel a band at the ceiling reaches, leaving room for the cap.
const DEPTH_FILL: f32 = 0.94;

/// Label steps for the level marks, the first that keeps the window to six marks or fewer.
const LEVEL_STEPS: [f32; 4] = [3.0, 6.0, 10.0, 20.0];
const MAX_LEVEL_MARKS: f32 = 6.0;

/// Mel and linear crowd the low marks together; closer than this, a mark keeps its rule and drops its label.
const LABEL_GAP: f32 = 0.05;

const HOLD_GRAVITY: f32 = 0.05;

const GRAVITY_MIN: f32 = 0.01;
const GRAVITY_MAX: f32 = 1.0;

pub const CURVE_DEFAULT: f32 = 1.5;
const CURVE_MIN: f32 = 0.25;
const CURVE_MAX: f32 = 4.0;

const FFT_CHOICES: &[(&str, usize)] = &[
    ("512", 512),
    ("1k", 1024),
    ("2k", 2048),
    ("4k", 4096),
    ("8k", 8192),
    ("16k", 16384),
];

const DB_MARKS: [f32; 3] = [-20.0, -40.0, -60.0];

const EPSILON: f32 = 0.002;

/// The tap drains on a ~16ms timer; dipping between ticks reads as shimmer.
const SILENT_AFTER: f32 = 0.15;

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SpectrumStyle {
    #[default]
    Bars,
    Blocks,
    Line,
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Orientation {
    #[default]
    Bottom,
    Top,
    Left,
    Right,
}

impl Orientation {
    pub fn horizontal(self) -> bool {
        matches!(self, Orientation::Bottom | Orientation::Top)
    }

    pub fn tip_angle(self) -> f32 {
        match self {
            Orientation::Bottom => 0.0,
            Orientation::Top => 180.0,
            Orientation::Left => 90.0,
            Orientation::Right => 270.0,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Gradient {
    #[default]
    Off,
    Theme,
    Cover,
    Custom,
}

impl<'de> Deserialize<'de> for Gradient {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Legacy(bool),
            Named(String),
        }
        Ok(match Raw::deserialize(deserializer)? {
            Raw::Legacy(false) => Gradient::Off,
            Raw::Legacy(true) => Gradient::Theme,
            Raw::Named(name) => match name.as_str() {
                "theme" => Gradient::Theme,
                "cover" => Gradient::Cover,
                "custom" => Gradient::Custom,
                _ => Gradient::Off,
            },
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Labels {
    #[default]
    Off,
    Pitch,
    Freq,
}

impl<'de> Deserialize<'de> for Labels {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Legacy(bool),
            Named(String),
        }
        Ok(match Raw::deserialize(deserializer)? {
            Raw::Legacy(false) => Labels::Off,
            Raw::Legacy(true) => Labels::Pitch,
            Raw::Named(name) => match name.as_str() {
                "pitch" => Labels::Pitch,
                "freq" => Labels::Freq,
                _ => Labels::Off,
            },
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FreqScale {
    #[default]
    Log,
    Mel,
    Linear,
}

impl<'de> Deserialize<'de> for FreqScale {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        Ok(match String::deserialize(deserializer)?.as_str() {
            "mel" => FreqScale::Mel,
            "linear" => FreqScale::Linear,
            _ => FreqScale::Log,
        })
    }
}

impl FreqScale {
    fn is_log(&self) -> bool {
        *self == FreqScale::Log
    }

    /// Where `hz` sits along `lo..hi`, 0 at `lo` and 1 at `hi`.
    pub fn frac(self, hz: f32, lo: f32, hi: f32) -> f32 {
        match self {
            FreqScale::Log => (hz / lo).ln() / (hi / lo).ln(),
            FreqScale::Mel => {
                let lo_mel = hz_to_mel(lo);
                (hz_to_mel(hz) - lo_mel) / (hz_to_mel(hi) - lo_mel)
            }
            FreqScale::Linear => (hz - lo) / (hi - lo),
        }
    }

    fn hz_at(self, t: f32, lo: f32, hi: f32) -> f32 {
        match self {
            FreqScale::Log => lo * (hi / lo).powf(t),
            FreqScale::Mel => {
                let lo_mel = hz_to_mel(lo);
                mel_to_hz(lo_mel + (hz_to_mel(hi) - lo_mel) * t)
            }
            FreqScale::Linear => lo + (hi - lo) * t,
        }
    }

    fn bands(self, count: usize, lo: f32, hi: f32, rate: u32, half: usize) -> Vec<(usize, usize)> {
        let layout = match self {
            FreqScale::Log => log_bands,
            FreqScale::Mel => mel_bands,
            FreqScale::Linear => linear_bands,
        };
        layout(count, lo, hi, rate, half)
    }
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Symmetry {
    #[default]
    None,
    Forward,
    Reverse,
}

impl Symmetry {
    fn mirrored(self) -> bool {
        self != Symmetry::None
    }

    fn reversed(self) -> bool {
        self == Symmetry::Reverse
    }
}

fn style_choices() -> [(SharedString, SpectrumStyle); 3] {
    [
        (rox_i18n::t!("spectrum-style-bars"), SpectrumStyle::Bars),
        (rox_i18n::t!("spectrum-style-blocks"), SpectrumStyle::Blocks),
        (rox_i18n::t!("spectrum-style-line"), SpectrumStyle::Line),
    ]
}

pub fn orientation_choices() -> [(SharedString, Orientation); 4] {
    [
        (rox_i18n::t!("valign-bottom"), Orientation::Bottom),
        (rox_i18n::t!("valign-top"), Orientation::Top),
        (rox_i18n::t!("side-left"), Orientation::Left),
        (rox_i18n::t!("side-right"), Orientation::Right),
    ]
}

fn label_choices() -> [(SharedString, Labels); 3] {
    [
        (rox_i18n::t!("panel-size-off"), Labels::Off),
        (rox_i18n::t!("spectrum-labels-pitch"), Labels::Pitch),
        (rox_i18n::t!("spectrum-labels-frequency"), Labels::Freq),
    ]
}

fn scale_choices() -> [(SharedString, FreqScale); 3] {
    [
        (rox_i18n::t!("spectrum-scale-log"), FreqScale::Log),
        (rox_i18n::t!("spectrum-scale-mel"), FreqScale::Mel),
        (rox_i18n::t!("spectrum-scale-linear"), FreqScale::Linear),
    ]
}

fn symmetry_choices() -> [(SharedString, Symmetry); 3] {
    [
        (rox_i18n::t!("shader-pick-none"), Symmetry::None),
        (rox_i18n::t!("spectrum-symmetry-forward"), Symmetry::Forward),
        (rox_i18n::t!("spectrum-symmetry-reverse"), Symmetry::Reverse),
    ]
}

pub fn gradient_choices() -> [(SharedString, Gradient); 4] {
    [
        (rox_i18n::t!("panel-size-off"), Gradient::Off),
        (rox_i18n::t!("spectrum-gradient-theme"), Gradient::Theme),
        (rox_i18n::t!("spectrum-gradient-cover"), Gradient::Cover),
        (rox_i18n::t!("shader-pick-custom"), Gradient::Custom),
    ]
}

pub fn curve_rows<'a, P: 'static>(
    rows: Rows<'a>,
    scrub: &ScrubState,
    edit: &panel::ValueEdit,
    curve: f32,
    apply: impl Fn(&mut P, f32, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Rows<'a> {
    rows.keyed(
        "spectrum-gradient-curve",
        &["gradient", "curve", "bend"],
        settings_ui::scalar(
            scrub,
            edit,
            curve.clamp(CURVE_MIN, CURVE_MAX),
            settings_ui::span(CURVE_MIN, CURVE_MAX, "")
                .decimals(2)
                .hard(),
            apply,
            cx,
        ),
    )
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SpectrumConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    pub style: SpectrumStyle,
    pub orientation: Orientation,
    pub symmetry: Symmetry,
    pub freq_lo: f32,
    pub freq_hi: f32,
    pub bar_width: f32,
    pub bar_gap: f32,
    pub block_height: f32,
    pub block_gap: f32,
    pub fft_size: usize,
    pub split: bool,
    pub split_hz: f32,
    pub fft_size_hi: usize,
    pub gradient: Gradient,
    pub gradient_lo: String,
    pub gradient_hi: String,
    pub gradient_curve: f32,
    pub outline: bool,
    pub outline_width: f32,
    pub caps: bool,
    pub freeze: bool,
    pub cap_gravity: f32,
    pub labels: Labels,

    // Skipped at their defaults, so a config that lacks them saves back byte for byte.
    #[serde(skip_serializing_if = "FreqScale::is_log")]
    pub freq_scale: FreqScale,
    #[serde(skip_serializing_if = "is_floor_default")]
    pub floor_db: f32,
    #[serde(skip_serializing_if = "is_ceil_default")]
    pub ceil_db: f32,
    #[serde(skip_serializing_if = "is_attack_default")]
    pub attack_ms: f32,
    #[serde(skip_serializing_if = "is_release_default")]
    pub release_ms: f32,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub level_marks: bool,
    #[serde(skip_serializing_if = "is_true")]
    pub level_lines: bool,

    /// The most frames a second it draws. None leaves it to the application's limits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_fps: Option<u32>,
}

fn is_floor_default(db: &f32) -> bool {
    *db == FLOOR_DB
}

fn is_ceil_default(db: &f32) -> bool {
    *db == CEIL_DB
}

fn is_attack_default(ms: &f32) -> bool {
    *ms == ATTACK_MS
}

fn is_release_default(ms: &f32) -> bool {
    *ms == RELEASE_MS
}

/// `f32::clamp` passes NaN through; this swallows it.
fn sane(value: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if value.is_nan() {
        fallback
    } else {
        value.clamp(min, max)
    }
}

impl Default for SpectrumConfig {
    fn default() -> Self {
        SpectrumConfig {
            chrome: PanelChrome::default(),
            style: SpectrumStyle::default(),
            orientation: Orientation::default(),
            symmetry: Symmetry::default(),
            freq_lo: 30.0,
            freq_hi: 16_000.0,
            bar_width: tokens::BAR_W,
            bar_gap: tokens::BAR_GAP,
            block_height: 3.0,
            block_gap: 1.0,
            fft_size: 8192,
            split: false,
            split_hz: 1_000.0,
            fft_size_hi: MAX_FFT_SIZE,
            gradient: Gradient::default(),
            gradient_lo: "#33aacc".into(),
            gradient_hi: "#cc5588".into(),
            gradient_curve: CURVE_DEFAULT,
            outline: false,
            outline_width: 1.0,
            caps: true,
            freeze: true,
            cap_gravity: HOLD_GRAVITY,
            labels: Labels::default(),
            freq_scale: FreqScale::default(),
            floor_db: FLOOR_DB,
            ceil_db: CEIL_DB,
            attack_ms: ATTACK_MS,
            release_ms: RELEASE_MS,
            level_marks: false,
            level_lines: true,
            max_fps: None,
        }
    }
}

pub fn builtin_presets() -> Vec<(&'static str, SpectrumConfig)> {
    vec![
        (
            "spectrum-preset-retro",
            SpectrumConfig {
                style: SpectrumStyle::Blocks,
                bar_width: 5.0,
                bar_gap: 1.0,
                block_height: 2.0,
                block_gap: 1.0,
                gradient: Gradient::Theme,
                gradient_curve: 1.0,
                fft_size: 4096,
                cap_gravity: 0.15,
                ..SpectrumConfig::default()
            },
        ),
        (
            "spectrum-preset-smooth",
            SpectrumConfig {
                style: SpectrumStyle::Line,
                bar_width: 2.0,
                bar_gap: 0.0,
                fft_size: 16384,
                gradient: Gradient::Cover,
                caps: false,
                ..SpectrumConfig::default()
            },
        ),
        (
            "spectrum-preset-ambient",
            SpectrumConfig {
                symmetry: Symmetry::Reverse,
                bar_width: 6.0,
                bar_gap: 4.0,
                freq_hi: 12_000.0,
                gradient: Gradient::Cover,
                gradient_curve: 2.5,
                caps: false,
                freeze: false,
                ..SpectrumConfig::default()
            },
        ),
        (
            "spectrum-preset-analyzer",
            SpectrumConfig {
                bar_width: 1.0,
                bar_gap: 1.0,
                freq_lo: 20.0,
                freq_hi: 20_000.0,
                fft_size: 16384,
                split: true,
                split_hz: 500.0,
                fft_size_hi: 4096,
                gradient: Gradient::Theme,
                cap_gravity: 0.02,
                labels: Labels::Freq,
                ..SpectrumConfig::default()
            },
        ),
    ]
}

impl SpectrumConfig {
    fn range(&self) -> (f32, f32) {
        let lo = self.freq_lo.clamp(SLIDER_MIN_HZ, SLIDER_MAX_HZ);
        let hi = self
            .freq_hi
            .clamp(SLIDER_MIN_HZ, SLIDER_MAX_HZ)
            .max(lo * MIN_RATIO)
            .min(SLIDER_MAX_HZ);
        (lo.min(hi / MIN_RATIO), hi)
    }

    fn bar_w(&self) -> f32 {
        self.bar_width
            .clamp(BAR_W_MIN, settings_ui::ceiling(BAR_W_MIN, BAR_W_MAX))
    }

    fn bar_gap(&self) -> f32 {
        self.bar_gap
            .clamp(BAR_GAP_MIN, settings_ui::ceiling(BAR_GAP_MIN, BAR_GAP_MAX))
    }

    fn outline_w(&self) -> f32 {
        self.outline_width.clamp(
            OUTLINE_W_MIN,
            settings_ui::ceiling(OUTLINE_W_MIN, OUTLINE_W_MAX),
        )
    }

    fn block_h(&self) -> f32 {
        self.block_height
            .clamp(BLOCK_H_MIN, settings_ui::ceiling(BLOCK_H_MIN, BLOCK_H_MAX))
    }

    fn custom_ramp(&self) -> (Rgba, Rgba) {
        (
            palette::parse_hex(&self.gradient_lo)
                .unwrap_or_else(|| palette::alpha(palette::text_faint(), 0x66)),
            palette::parse_hex(&self.gradient_hi).unwrap_or_else(palette::accent),
        )
    }

    fn block_gap(&self) -> f32 {
        self.block_gap.clamp(
            BLOCK_GAP_MIN,
            settings_ui::ceiling(BLOCK_GAP_MIN, BLOCK_GAP_MAX),
        )
    }

    fn gravity(&self) -> f32 {
        self.cap_gravity.clamp(GRAVITY_MIN, GRAVITY_MAX)
    }

    /// A ceiling at or under the floor is pushed up to keep a usable window.
    fn db_window(&self) -> (f32, f32) {
        let floor = sane(self.floor_db, FLOOR_MIN, FLOOR_MAX, FLOOR_DB);
        let ceil = sane(self.ceil_db, CEIL_MIN, CEIL_MAX, CEIL_DB).max(floor + MIN_DB_SPAN);
        (floor, ceil)
    }

    fn attack_ms(&self) -> f32 {
        sane(self.attack_ms, ATTACK_MS_MIN, ATTACK_MS_MAX, ATTACK_MS)
    }

    fn release_ms(&self) -> f32 {
        sane(self.release_ms, RELEASE_MS_MIN, RELEASE_MS_MAX, RELEASE_MS)
    }

    /// Rise and fall rates per second, the reciprocals of the time constants.
    fn ease_rates(&self) -> (f32, f32) {
        (1000.0 / self.attack_ms(), 1000.0 / self.release_ms())
    }

    fn frac(&self, hz: f32) -> f32 {
        let (lo, hi) = self.range();
        self.freq_scale.frac(hz, lo, hi)
    }

    /// Clamp before rounding: `next_power_of_two` overflows past the top power of two.
    fn fft_lo(&self) -> usize {
        self.fft_size
            .clamp(MIN_FFT_SIZE, MAX_FFT_SIZE)
            .next_power_of_two()
    }

    fn fft_hi(&self) -> usize {
        self.fft_size_hi
            .clamp(MIN_FFT_SIZE, MAX_FFT_SIZE)
            .next_power_of_two()
    }
}

fn frac_to_hz(fraction: f32) -> f32 {
    SLIDER_MIN_HZ * (SLIDER_MAX_HZ / SLIDER_MIN_HZ).powf(fraction.clamp(0.0, 1.0))
}

fn hz_to_frac(hz: f32) -> f32 {
    (hz / SLIDER_MIN_HZ).ln() / (SLIDER_MAX_HZ / SLIDER_MIN_HZ).ln()
}

struct Zone {
    size: usize,
    bands: Vec<(usize, usize)>,
}

#[derive(PartialEq)]
struct Mapping {
    count: usize,
    rate: u32,
    freq_lo: f32,
    freq_hi: f32,
    fft_lo: usize,
    fft_hi: usize,
    split_hz: f32,
    scale: FreqScale,
}

impl Mapping {
    fn zones(&self) -> Vec<Zone> {
        let zone = |bars: usize, size: usize, lo: f32, hi: f32| Zone {
            size,
            bands: self.scale.bands(bars, lo, hi, self.rate, size / 2),
        };
        if self.split_hz <= 0.0 {
            return vec![zone(self.count, self.fft_lo, self.freq_lo, self.freq_hi)];
        }
        let frac = self.scale.frac(self.split_hz, self.freq_lo, self.freq_hi);
        let split_bar = ((frac * self.count as f32).round()).clamp(0.0, self.count as f32) as usize;
        if split_bar == 0 {
            return vec![zone(self.count, self.fft_hi, self.freq_lo, self.freq_hi)];
        }
        if split_bar == self.count {
            return vec![zone(self.count, self.fft_lo, self.freq_lo, self.freq_hi)];
        }

        // Each zone is laid out on its own, so the split has to fall on a band edge of the
        // whole range for the scale to run on unbroken across it.
        let edge = self.scale.hz_at(
            split_bar as f32 / self.count as f32,
            self.freq_lo,
            self.freq_hi,
        );
        vec![
            zone(split_bar, self.fft_lo, self.freq_lo, edge),
            zone(self.count - split_bar, self.fft_hi, edge, self.freq_hi),
        ]
    }
}

struct Bars {
    last_written: u64,
    last_tick: Option<Instant>,
    mapping: Option<Mapping>,
    zones: Vec<Zone>,
    targets: Vec<f32>,
    last_fresh: Option<Instant>,
    levels: Vec<f32>,
    holds: Vec<f32>,
    hold_vel: Vec<f32>,
    alive: bool,
}

impl Bars {
    fn new() -> Self {
        Bars {
            last_written: 0,
            last_tick: None,
            mapping: None,
            zones: Vec::new(),
            targets: Vec::new(),
            last_fresh: None,
            levels: Vec::new(),
            holds: Vec::new(),
            hold_vel: Vec::new(),
            alive: false,
        }
    }

    fn step(&mut self, feed: &AudioFeed, axis: f32, config: &SpectrumConfig, hold: bool) {
        let (freq_lo, freq_hi) = config.range();
        let gravity = config.gravity();
        let now = Instant::now();
        let dt = self
            .last_tick
            .map(|t| (now - t).as_secs_f32().min(0.1))
            .unwrap_or(1.0 / 60.0);
        self.last_tick = Some(now);

        let written = feed.written();
        let fresh = written != self.last_written;
        self.last_written = written;

        let count =
            ((axis / (config.bar_w() + config.bar_gap())) as usize).clamp(MIN_BARS, MAX_BARS);
        let mapping = Mapping {
            count,
            rate: feed.sample_rate(),
            freq_lo,
            freq_hi,
            fft_lo: config.fft_lo(),
            fft_hi: config.fft_hi(),
            split_hz: if config.split {
                config.split_hz.clamp(SLIDER_MIN_HZ, SLIDER_MAX_HZ)
            } else {
                0.0
            },
            scale: config.freq_scale,
        };
        let remap = self.mapping.as_ref() != Some(&mapping);
        if remap {
            self.zones = mapping.zones();
            self.mapping = Some(mapping);
            self.targets = vec![0.0; count];
            self.levels = vec![0.0; count];
            self.holds = vec![0.0; count];
            self.hold_vel = vec![0.0; count];
        }

        if hold && !fresh && !remap {
            self.alive = false;
            return;
        }

        if fresh {
            self.last_fresh = Some(now);
        }
        let stopped = self
            .last_fresh
            .is_none_or(|t| (now - t).as_secs_f32() > SILENT_AFTER);

        let (floor, ceil) = config.db_window();
        let (attack, release) = config.ease_rates();

        let mut alive = false;
        let mut bar = 0;
        for zone in &self.zones {
            let mags = if fresh || remap {
                feed.magnitudes(zone.size)
            } else {
                None
            };
            for &(lo, hi) in zone.bands.iter() {
                let i = bar;
                bar += 1;
                if let Some(mags) = &mags {
                    let mut peak = 0.0f32;
                    for &m in &mags[lo..hi] {
                        peak = peak.max(m);
                    }
                    self.targets[i] = level_of(peak, floor, ceil);
                } else if stopped {
                    self.targets[i] = 0.0;
                }
                let target = self.targets[i];
                if hold {
                    self.levels[i] = target;
                } else {
                    self.levels[i] = ease(self.levels[i], target, attack, release, dt);
                }

                if !config.caps || self.levels[i] >= self.holds[i] {
                    self.holds[i] = self.levels[i];
                    self.hold_vel[i] = 0.0;
                } else {
                    self.hold_vel[i] += gravity * dt;
                    self.holds[i] = (self.holds[i] - self.hold_vel[i] * dt).max(self.levels[i]);
                }
                if self.levels[i] > EPSILON || self.holds[i] > EPSILON {
                    alive = true;
                }
            }
        }
        self.alive = alive;
    }

    fn paint(&self, bounds: Bounds<gpui::Pixels>, window: &mut Window, config: &SpectrumConfig) {
        let w = f32::from(bounds.size.width);
        let h = f32::from(bounds.size.height);
        let count = self.levels.len();
        if count == 0 || w <= 0.0 || h <= 0.0 {
            return;
        }

        let orientation = config.orientation;
        let mirror = config.symmetry.mirrored();
        let reversed = config.symmetry.reversed();
        let (axis, depth) = if orientation.horizontal() {
            (w, h)
        } else {
            (h, w)
        };
        let half = if mirror { axis / 2.0 } else { axis };
        let max_d = depth * DEPTH_FILL;
        let step = half / count as f32;
        let bar_w = (step - config.bar_gap()).max(1.0);

        let origin = bounds.origin;
        let rect = move |a: f32, aw: f32, d: f32, dw: f32| {
            let (x, y, rw, rh) = match orientation {
                Orientation::Bottom => (a, h - d - dw, aw, dw),
                Orientation::Top => (a, d, aw, dw),
                Orientation::Left => (d, h - a - aw, dw, aw),
                Orientation::Right => (w - d - dw, h - a - aw, dw, aw),
            };
            Bounds::new(
                point(origin.x + px(x), origin.y + px(y)),
                size(px(rw), px(rh)),
            )
        };

        // The level marks overlay draws its own rules.
        if config.level_lines && !config.level_marks {
            let (floor, ceil) = config.db_window();
            for db in DB_MARKS {
                let t = (db - floor) / (ceil - floor);
                if !(0.0..=1.0).contains(&t) {
                    continue;
                }

                window.paint_quad(fill(
                    rect(0.0, axis, t * max_d, 1.0),
                    palette::alpha(palette::gridline(), 0x28),
                ));
            }
        }

        let block_h = config.block_h();
        let cell = block_h + config.block_gap();
        let cells = ((max_d / cell) as usize).max(1);

        if config.style == SpectrumStyle::Line {
            self.paint_line(bounds, window, config, axis, half, step, max_d);
        } else {
            for (i, &level) in self.levels.iter().enumerate() {
                let a0 = i as f32 * step;
                let a0 = if reversed { half - a0 - bar_w } else { a0 };
                let slots = [a0, axis - a0 - bar_w];
                let slots = if mirror { &slots[..] } else { &slots[..1] };
                let base = bar_color(config, level);
                for &a in slots {
                    if config.style == SpectrumStyle::Blocks {
                        let lit = (level * cells as f32).round() as usize;
                        for c in 0..lit {
                            let color = bar_color(config, (c as f32 + 0.5) / cells as f32);
                            window
                                .paint_quad(fill(rect(a, bar_w, c as f32 * cell, block_h), color));
                        }

                        if lit == 0 {
                            window.paint_quad(fill(
                                rect(a, bar_w, 0.0, block_h),
                                palette::alpha(base, 0x40),
                            ));
                        }
                        continue;
                    }
                    let bar = rect(a, bar_w, 0.0, (level * max_d).max(2.0));
                    if config.outline {
                        window.paint_quad(gpui::quad(
                            bar,
                            0.,
                            gpui::transparent_black(),
                            config.outline_w(),
                            base,
                            BorderStyle::default(),
                        ));
                    } else {
                        window.paint_quad(fill(
                            bar,
                            linear_gradient(
                                orientation.tip_angle(),
                                linear_color_stop(base, 0.0),
                                linear_color_stop(palette::alpha(base, 0x40), 1.0),
                            ),
                        ));
                    }
                }
            }
        }

        if !config.caps {
            return;
        }

        for (i, &hold) in self.holds.iter().enumerate().take(count) {
            let a0 = i as f32 * step;
            let a0 = if reversed { half - a0 - bar_w } else { a0 };
            let slots = [a0, axis - a0 - bar_w];
            let slots = if mirror { &slots[..] } else { &slots[..1] };
            for &a in slots {
                let cap = if config.style == SpectrumStyle::Blocks {
                    let c = ((hold * cells as f32).ceil() as usize)
                        .saturating_sub(1)
                        .min(cells - 1);
                    rect(a, bar_w, c as f32 * cell, block_h)
                } else {
                    rect(a, bar_w, (hold * max_d).min(depth - 1.0), 1.0)
                };
                window.paint_quad(fill(cap, palette::highlight()));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_line(
        &self,
        bounds: Bounds<gpui::Pixels>,
        window: &mut Window,
        config: &SpectrumConfig,
        axis: f32,
        half: f32,
        step: f32,
        max_d: f32,
    ) {
        let count = self.levels.len();
        let w = f32::from(bounds.size.width);
        let h = f32::from(bounds.size.height);
        let orientation = config.orientation;
        let origin = bounds.origin;
        let at = move |a: f32, d: f32| {
            let (x, y) = match orientation {
                Orientation::Bottom => (a, h - d),
                Orientation::Top => (a, d),
                Orientation::Left => (d, h - a),
                Orientation::Right => (w - d, h - a),
            };
            point(origin.x + px(x), origin.y + px(y))
        };

        let mut tips = Vec::with_capacity(count + 2);
        tips.push((0.0, (self.levels[0] * max_d).max(2.0)));
        for (i, &level) in self.levels.iter().enumerate() {
            tips.push((i as f32 * step + step / 2.0, (level * max_d).max(2.0)));
        }
        tips.push((half, (self.levels[count - 1] * max_d).max(2.0)));

        let ramp = match config.gradient {
            Gradient::Off => None,
            Gradient::Theme => Some((
                palette::alpha(palette::text_faint(), 0x66),
                palette::accent(),
            )),
            Gradient::Cover => Some((
                palette::accent(),
                palette::mix(palette::accent(), palette::highlight(), 0.85),
            )),
            Gradient::Custom => Some(config.custom_ramp()),
        };

        let reversed = config.symmetry.reversed();
        let halves: &[bool] = if config.symmetry.mirrored() {
            &[false, true]
        } else {
            &[false]
        };
        for &reflect in halves {
            let pos = move |a: f32| {
                let a = if reversed { half - a } else { a };
                if reflect { axis - a } else { a }
            };
            let solid = (point(0., 1.), point(0., 1.), point(0., 1.));
            let mut area = Path::new(at(pos(tips[0].0), 0.0));
            let mut stroke = Path::new(at(pos(tips[0].0), tips[0].1));
            for pair in tips.windows(2) {
                let (a0, d0) = pair[0];
                let (a1, d1) = pair[1];
                area.push_triangle((at(pos(a0), d0), at(pos(a1), d1), at(pos(a1), 0.0)), solid);
                area.push_triangle((at(pos(a0), d0), at(pos(a1), 0.0), at(pos(a0), 0.0)), solid);
                let (u0, u1) = ((d0 - LINE_W).max(0.0), (d1 - LINE_W).max(0.0));
                stroke.push_triangle((at(pos(a0), d0), at(pos(a1), d1), at(pos(a1), u1)), solid);
                stroke.push_triangle((at(pos(a0), d0), at(pos(a1), u1), at(pos(a0), u0)), solid);
            }
            if let Some((lo, hi)) = ramp {
                let angle = orientation.tip_angle();
                window.paint_path(
                    area,
                    linear_gradient(
                        angle,
                        linear_color_stop(palette::alpha(lo, 0x22), 0.0),
                        linear_color_stop(palette::alpha(hi, 0x40), 1.0),
                    ),
                );
                window.paint_path(
                    stroke,
                    linear_gradient(
                        angle,
                        linear_color_stop(lo, 0.0),
                        linear_color_stop(hi, 1.0),
                    ),
                );
            } else {
                window.paint_path(area, palette::alpha(palette::accent(), 0x33));
                window.paint_path(stroke, palette::accent());
            }
        }
    }
}

/// A band's peak magnitude as a height, 0 at `floor` dBFS and 1 at `ceil`.
fn level_of(peak: f32, floor: f32, ceil: f32) -> f32 {
    let db = 20.0 * (peak + 1e-9).log10();
    ((db - floor) / (ceil - floor)).clamp(0.0, 1.0)
}

/// One frame of the bar's ease: it covers `rate * dt` of the gap, so about 63% of a step
/// lands in one time constant and a frame longer than that lands all of it.
fn ease(level: f32, target: f32, attack: f32, release: f32, dt: f32) -> f32 {
    let rate = if target > level { attack } else { release };
    level + (target - level) * (rate * dt).min(1.0)
}

fn bar_color(config: &SpectrumConfig, t: f32) -> Rgba {
    ramp_color(
        config.gradient,
        t,
        config.custom_ramp(),
        config.gradient_curve,
    )
}

pub fn ramp_color(gradient: Gradient, t: f32, custom: (Rgba, Rgba), curve: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0).powf(curve.clamp(CURVE_MIN, CURVE_MAX));
    match gradient {
        Gradient::Off => palette::accent(),
        Gradient::Theme => palette::mix(
            palette::alpha(palette::text_faint(), 0x66),
            palette::accent(),
            t,
        ),
        Gradient::Cover => palette::mix(palette::accent(), palette::highlight(), 0.85 * t),
        Gradient::Custom => {
            let (lo, hi) = custom;
            palette::mix(lo, hi, t)
        }
    }
}

fn axis_rule(orientation: Orientation, frac: f32, color: Rgba) -> Div {
    let rule = div().absolute().border_color(color);
    if orientation.horizontal() {
        rule.top_0().bottom_0().left(relative(frac)).border_l_1()
    } else {
        rule.left_0().right_0().bottom(relative(frac)).border_b_1()
    }
}

fn axis_fracs(symmetry: Symmetry, frac: f32) -> Vec<f32> {
    if !symmetry.mirrored() {
        return vec![frac];
    }
    let frac = if symmetry.reversed() {
        1.0 - frac
    } else {
        frac
    };
    vec![frac / 2.0, 1.0 - frac / 2.0]
}

/// Each mark's place along the axis and its label, `None` where a mel or linear axis
/// packs it too close to the last labeled one.
fn scale_marks(config: &SpectrumConfig) -> Vec<(f32, Option<String>)> {
    let (freq_lo, freq_hi) = config.range();
    let marks: Vec<(f32, String)> = match config.labels {
        Labels::Off => Vec::new(),
        Labels::Pitch => (0..=10)
            .map(|octave| (C0_HZ * 2f32.powi(octave), format!("C{octave}")))
            .filter(|(freq, _)| (freq_lo..=freq_hi).contains(freq))
            .map(|(freq, label)| (config.frac(freq), label))
            .collect(),
        Labels::Freq => hz_ladder(freq_lo, freq_hi)
            .into_iter()
            .filter(|(_, _, major)| *major)
            .map(|(hz, _, _)| (config.frac(hz), fmt_axis_hz(hz)))
            .collect(),
    };

    if config.freq_scale.is_log() {
        return marks
            .into_iter()
            .map(|(frac, text)| (frac, Some(text)))
            .collect();
    }

    let mut last: Option<f32> = None;
    marks
        .into_iter()
        .map(|(frac, text)| {
            if last.is_some_and(|prev| frac - prev < LABEL_GAP) {
                return (frac, None);
            }

            last = Some(frac);
            (frac, Some(text))
        })
        .collect()
}

fn labels_overlay(config: &SpectrumConfig) -> Div {
    let mut overlay = div().absolute().inset_0();
    for (frac, label) in scale_marks(config) {
        let fracs = axis_fracs(config.symmetry, frac);

        let labeled = fracs.len() > 1 || frac <= 0.97;
        overlay = overlay.child(axis_mark(
            config.orientation,
            fracs[0],
            label.filter(|_| labeled),
        ));
        if let Some(&mirrored) = fracs.get(1) {
            overlay = overlay.child(axis_mark(config.orientation, mirrored, None));
        }
    }
    overlay
}

fn axis_mark(orientation: Orientation, frac: f32, label: Option<String>) -> Div {
    let mark = axis_rule(orientation, frac, palette::alpha(palette::gridline(), 0x1f));
    let Some(text) = label else {
        return mark;
    };
    let label = div()
        .text_xs()
        .text_color(palette::text_faint())
        .whitespace_nowrap()
        .child(text);
    match orientation {
        Orientation::Bottom => mark
            .flex()
            .flex_col()
            .justify_end()
            .child(label.pl(px(3.)).pb(px(2.))),
        Orientation::Top => mark
            .flex()
            .flex_col()
            .justify_start()
            .child(label.pl(px(3.)).pt(px(2.))),
        Orientation::Left => mark
            .flex()
            .justify_start()
            .child(label.pl(px(3.)).pb(px(2.))),
        Orientation::Right => mark.flex().justify_end().child(label.pr(px(3.)).pb(px(2.))),
    }
}

/// Round dBFS levels inside the window, bottom up. The floor is left out, since it's the base line.
fn level_ladder(floor: f32, ceil: f32) -> Vec<f32> {
    let span = ceil - floor;
    let step = LEVEL_STEPS
        .into_iter()
        .find(|step| span / step <= MAX_LEVEL_MARKS)
        .unwrap_or(LEVEL_STEPS[LEVEL_STEPS.len() - 1]);

    let mut marks = Vec::new();
    let mut db = (floor / step).floor() * step + step;
    while db <= ceil + 1e-3 {
        marks.push(db);
        db += step;
    }
    marks
}

fn level_overlay(config: &SpectrumConfig) -> Div {
    let (floor, ceil) = config.db_window();
    let ladder = level_ladder(floor, ceil);
    let top = ladder.len().saturating_sub(1);

    let mut overlay = div().absolute().inset_0();
    for (i, db) in ladder.into_iter().enumerate() {
        let frac = (db - floor) / (ceil - floor) * DEPTH_FILL;
        let text = if i == top {
            format!("{db:.0} dBFS")
        } else {
            format!("{db:.0}")
        };
        overlay = overlay.child(level_mark(
            config.orientation,
            frac,
            text,
            config.level_lines,
        ));
    }
    overlay
}

/// A rule across the bands at `frac` of the panel's depth, labeled at the low end of the axis.
/// With `line` off the rule is clear but still there, so the label keeps its place.
fn level_mark(orientation: Orientation, frac: f32, text: String, line: bool) -> Div {
    let strength = if line { 0x28 } else { 0x00 };
    let rule = div()
        .absolute()
        .border_color(palette::alpha(palette::gridline(), strength));
    let label = div()
        .text_xs()
        .text_color(palette::text_faint())
        .whitespace_nowrap()
        .child(text);

    match orientation {
        Orientation::Bottom => rule
            .left_0()
            .right_0()
            .bottom(relative(frac))
            .border_b_1()
            .child(label.pl(px(3.)).pb(px(1.))),
        Orientation::Top => rule
            .left_0()
            .right_0()
            .top(relative(frac))
            .border_t_1()
            .child(label.pl(px(3.)).pt(px(1.))),
        Orientation::Left => rule
            .top_0()
            .bottom_0()
            .left(relative(frac))
            .border_l_1()
            .flex()
            .flex_col()
            .justify_end()
            .child(label.pl(px(3.)).pb(px(2.))),
        Orientation::Right => rule
            .top_0()
            .bottom_0()
            .right(relative(frac))
            .border_r_1()
            .flex()
            .flex_col()
            .justify_end()
            .items_end()
            .child(label.pr(px(3.)).pb(px(2.))),
    }
}

const BAND_LABEL_GAP: f32 = 0.08;

pub fn band_overlay(
    config: &SpectrumConfig,
    lo: f32,
    hi: f32,
    label: Option<String>,
    strong: bool,
) -> Div {
    let color = palette::alpha(palette::highlight(), if strong { 0xe6 } else { 0x8c });
    let (frac_lo, frac_hi) = (config.frac(lo), config.frac(hi));

    let low = match &label {
        Some(name) => format!("{name}, {}", fmt_hz(lo)),
        None => fmt_hz(lo),
    };
    let bounds = [
        (frac_lo, Some(low), false),
        (
            frac_hi,
            (frac_hi - frac_lo >= BAND_LABEL_GAP).then(|| fmt_hz(hi)),
            true,
        ),
    ];
    let mut overlay = div().absolute().inset_0();
    for (frac, text, far) in bounds {
        if !(0.0..=1.0).contains(&frac) {
            continue;
        }

        for (i, frac) in axis_fracs(config.symmetry, frac).into_iter().enumerate() {
            overlay = overlay.child(match text.clone().filter(|_| i == 0) {
                Some(text) => band_mark(config.orientation, frac, &text, color, far),
                None => axis_rule(config.orientation, frac, color),
            });
        }
    }
    overlay
}

fn band_mark(orientation: Orientation, frac: f32, text: &str, color: Rgba, far: bool) -> Div {
    let label = div()
        .text_xs()
        .line_height(rems(1.))
        .text_color(color)
        .whitespace_nowrap()
        .child(text.to_string());
    let rule = div().absolute().border_color(color);
    if orientation.horizontal() {
        let rule = if far {
            rule.top_0()
                .bottom_0()
                .right(relative(1.0 - frac))
                .border_r_1()
        } else {
            rule.top_0().bottom_0().left(relative(frac)).border_l_1()
        };

        // Backed, since the bars draw under it.
        let label = label
            .px(px(3.))
            .bg(palette::alpha(palette::bg_root_solid(), 0xcc));

        rule.flex()
            .flex_col()
            .justify_start()
            .child(if far { label.mt(rems(1.)) } else { label })
    } else {
        let rule = if far {
            rule.left_0()
                .right_0()
                .top(relative(1.0 - frac))
                .border_t_1()
        } else {
            rule.left_0().right_0().bottom(relative(frac)).border_b_1()
        };
        rule.flex().justify_end().child(label.pr(px(3.)).py(px(2.)))
    }
}

pub struct SpectrumPanel {
    state: AppState,
    config: SpectrumConfig,
    feed: Arc<AudioFeed>,
    bars: Arc<Mutex<Bars>>,
    lo_scrub: ScrubState,
    hi_scrub: ScrubState,
    bar_w_scrub: ScrubState,
    bar_gap_scrub: ScrubState,
    block_h_scrub: ScrubState,
    block_gap_scrub: ScrubState,
    outline_w_scrub: ScrubState,
    gravity_scrub: ScrubState,
    curve_scrub: ScrubState,
    split_scrub: ScrubState,
    floor_scrub: ScrubState,
    ceil_scrub: ScrubState,
    attack_scrub: ScrubState,
    release_scrub: ScrubState,
    value_edit: panel::ValueEdit,
    fps_scrub: ScrubState,
    pace: Pace,
    ramp_pickers: Option<[Entity<ColorPickerState>; 2]>,
    _ramp_changes: Vec<Subscription>,
    focus: FocusHandle,
    tab_panel: Option<WeakEntity<TabPanel>>,
    _player_changed: Subscription,
}

impl SpectrumPanel {
    pub fn new(state: AppState, config: SpectrumConfig, cx: &mut Context<Self>) -> Self {
        let _player_changed =
            crate::player::observe_clock(&state.player, cx, |this: &mut Self, _, cx| {
                this.pace.notify(
                    rox_panel_api::share::fps(cx.entity_id(), this.config.max_fps),
                    cx,
                )
            });
        SpectrumPanel {
            config,
            feed: state.player.read(cx).feed(),
            state,
            bars: Arc::new(Mutex::new(Bars::new())),
            lo_scrub: ScrubState::default(),
            hi_scrub: ScrubState::default(),
            bar_w_scrub: ScrubState::default(),
            bar_gap_scrub: ScrubState::default(),
            block_h_scrub: ScrubState::default(),
            block_gap_scrub: ScrubState::default(),
            outline_w_scrub: ScrubState::default(),
            gravity_scrub: ScrubState::default(),
            curve_scrub: ScrubState::default(),
            split_scrub: ScrubState::default(),
            floor_scrub: ScrubState::default(),
            ceil_scrub: ScrubState::default(),
            attack_scrub: ScrubState::default(),
            release_scrub: ScrubState::default(),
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

    fn set_freq_lo(&mut self, fraction: f32, cx: &mut Context<Self>) {
        let hi = self.config.freq_hi.clamp(SLIDER_MIN_HZ, SLIDER_MAX_HZ);
        let ceil = (hi / MIN_RATIO).max(SLIDER_MIN_HZ);
        self.config.freq_lo = frac_to_hz(fraction).clamp(SLIDER_MIN_HZ, ceil);
        cx.notify();
    }

    fn set_freq_hi(&mut self, fraction: f32, cx: &mut Context<Self>) {
        let lo = self.config.freq_lo.clamp(SLIDER_MIN_HZ, SLIDER_MAX_HZ);
        let floor = (lo * MIN_RATIO).min(SLIDER_MAX_HZ);
        self.config.freq_hi = frac_to_hz(fraction).clamp(floor, SLIDER_MAX_HZ);
        cx.notify();
    }

    fn set_bar_width(&mut self, width: f32, cx: &mut Context<Self>) {
        self.config.bar_width = width;
        cx.notify();
    }

    fn set_bar_gap(&mut self, gap: f32, cx: &mut Context<Self>) {
        self.config.bar_gap = gap;
        cx.notify();
    }

    fn set_block_height(&mut self, height: f32, cx: &mut Context<Self>) {
        self.config.block_height = height;
        cx.notify();
    }

    fn set_block_gap(&mut self, gap: f32, cx: &mut Context<Self>) {
        self.config.block_gap = gap;
        cx.notify();
    }

    fn set_outline_width(&mut self, width: f32, cx: &mut Context<Self>) {
        self.config.outline_width = width;
        cx.notify();
    }

    fn set_split_hz(&mut self, fraction: f32, cx: &mut Context<Self>) {
        self.config.split_hz = frac_to_hz(fraction).clamp(SLIDER_MIN_HZ, SLIDER_MAX_HZ);
        cx.notify();
    }

    fn set_floor_db(&mut self, db: f32, cx: &mut Context<Self>) {
        self.config.floor_db = db;
        cx.notify();
    }

    fn set_ceil_db(&mut self, db: f32, cx: &mut Context<Self>) {
        self.config.ceil_db = db;
        cx.notify();
    }

    fn set_attack_ms(&mut self, ms: f32, cx: &mut Context<Self>) {
        self.config.attack_ms = ms;
        cx.notify();
    }

    fn set_release_ms(&mut self, ms: f32, cx: &mut Context<Self>) {
        self.config.release_ms = ms;
        cx.notify();
    }

    fn set_gravity(&mut self, fraction: f32, cx: &mut Context<Self>) {
        self.config.cap_gravity =
            GRAVITY_MIN * (GRAVITY_MAX / GRAVITY_MIN).powf(fraction.clamp(0.0, 1.0));
        cx.notify();
    }

    fn freq_slider(
        &self,
        scrub: &ScrubState,
        hz: f32,
        apply: fn(&mut Self, f32, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> Div {
        panel::value_slider_edit(
            scrub,
            &self.value_edit,
            hz_to_frac(hz),
            fmt_hz(hz),
            format!("{hz:.0}"),
            hz_to_frac,
            apply,
            cx,
        )
    }
}

impl PanelSettings for SpectrumPanel {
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
        let bar_w = self.config.bar_w();
        let bar_gap = self.config.bar_gap();
        let block_h = self.config.block_h();
        let block_gap = self.config.block_gap();
        let outline_w = self.config.outline_w();
        let gravity = self.config.gravity();
        let (floor, ceil) = self.config.db_window();
        let attack_ms = self.config.attack_ms();
        let release_ms = self.config.release_ms();
        let style = self.config.style;
        let split = self.config.split;
        let outline = self.config.outline;
        let gradient = self.config.gradient;
        let ramp_pickers = self.ramp_pickers.clone();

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
                rox_i18n::t!("viz-section-analysis"),
                None,
                |rows| {
                    rows.max_fps_row(
                        "panel-max-fps",
                        &["fps", "frame rate", "maximum", "performance"],
                        rate,
                        max_fps,
                    )
                    .row(
                        rox_i18n::t!("signal-low-bound"),
                        Some(rox_i18n::t!("spectrum-low-bound-description")),
                        self.freq_slider(
                            &self.lo_scrub,
                            self.config.freq_lo,
                            Self::set_freq_lo,
                            cx,
                        ),
                    )
                    .row(
                        rox_i18n::t!("signal-high-bound"),
                        Some(rox_i18n::t!("spectrum-high-bound-description")),
                        self.freq_slider(
                            &self.hi_scrub,
                            self.config.freq_hi,
                            Self::set_freq_hi,
                            cx,
                        ),
                    )
                    .keyed(
                        "spectrum-frequency-scale",
                        &["log", "mel", "linear", "spacing"],
                        choices_shared(
                            &scale_choices(),
                            self.config.freq_scale,
                            |this: &mut Self, scale, cx| {
                                this.config.freq_scale = scale;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                    .keyed(
                        "spectrum-floor",
                        &["db", "level", "range"],
                        settings_ui::scalar(
                            &self.floor_scrub,
                            &self.value_edit,
                            floor,
                            settings_ui::span(FLOOR_MIN, FLOOR_MAX, " dB").hard(),
                            Self::set_floor_db,
                            cx,
                        ),
                    )
                    .keyed(
                        "spectrum-ceiling",
                        &["db", "level", "range"],
                        settings_ui::scalar(
                            &self.ceil_scrub,
                            &self.value_edit,
                            ceil,
                            settings_ui::span(CEIL_MIN, CEIL_MAX, " dB").hard(),
                            Self::set_ceil_db,
                            cx,
                        ),
                    )
                    .keyed(
                        "spectrum-attack",
                        &["smoothing", "rise"],
                        settings_ui::scalar(
                            &self.attack_scrub,
                            &self.value_edit,
                            attack_ms,
                            settings_ui::span(ATTACK_MS_MIN, ATTACK_MS_MAX, " ms").log(),
                            Self::set_attack_ms,
                            cx,
                        ),
                    )
                    .keyed(
                        "spectrum-release",
                        &["smoothing", "fall", "decay"],
                        settings_ui::scalar(
                            &self.release_scrub,
                            &self.value_edit,
                            release_ms,
                            settings_ui::span(RELEASE_MS_MIN, RELEASE_MS_MAX, " ms").log(),
                            Self::set_release_ms,
                            cx,
                        ),
                    )
                    .keyed(
                        "spectrum-fft-size",
                        &["resolution", "window"],
                        choices(
                            FFT_CHOICES,
                            self.config.fft_lo(),
                            |this: &mut Self, size, cx| {
                                this.config.fft_size = size;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                    .keyed(
                        "spectrum-split-zones",
                        &["dual", "fft"],
                        toggle(
                            self.config.split,
                            |this: &mut Self, on, cx| {
                                this.config.split = on;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                    .when(split, |rows| {
                        rows.keyed(
                            "spectrum-split-at",
                            &["crossover", "frequency"],
                            self.freq_slider(
                                &self.split_scrub,
                                self.config.split_hz,
                                Self::set_split_hz,
                                cx,
                            ),
                        )
                        .keyed(
                            "spectrum-high-fft-size",
                            &["resolution", "window"],
                            choices(
                                FFT_CHOICES,
                                self.config.fft_hi(),
                                |this: &mut Self, size, cx| {
                                    this.config.fft_size_hi = size;
                                    cx.notify();
                                },
                                cx,
                            ),
                        )
                    })
                },
            ))
            .section(Section::new(
                q,
                icons::AUDIO_LINES,
                rox_i18n::t!("spectrum-section-bands"),
                None,
                |rows| {
                    rows.keyed(
                        "spectrum-style",
                        &["bars", "blocks", "line"],
                        choices_shared(
                            &style_choices(),
                            self.config.style,
                            |this: &mut Self, style, cx| {
                                this.config.style = style;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                    .keyed(
                        "spectrum-orientation",
                        &["up", "down", "left", "right"],
                        choices_shared(
                            &orientation_choices(),
                            self.config.orientation,
                            |this: &mut Self, orientation, cx| {
                                this.config.orientation = orientation;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                    .keyed(
                        "spectrum-symmetry",
                        &["mirror", "center"],
                        choices_shared(
                            &symmetry_choices(),
                            self.config.symmetry,
                            |this: &mut Self, symmetry, cx| {
                                this.config.symmetry = symmetry;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                    .keyed(
                        "spectrum-bar-width",
                        &["thickness"],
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
                        "spectrum-bar-gap",
                        &["spacing"],
                        settings_ui::scalar(
                            &self.bar_gap_scrub,
                            &self.value_edit,
                            bar_gap,
                            settings_ui::span(BAR_GAP_MIN, BAR_GAP_MAX, " px"),
                            Self::set_bar_gap,
                            cx,
                        ),
                    )
                    .when(style == SpectrumStyle::Blocks, |rows| {
                        rows.keyed(
                            "spectrum-block-height",
                            &["size"],
                            settings_ui::scalar(
                                &self.block_h_scrub,
                                &self.value_edit,
                                block_h,
                                settings_ui::span(BLOCK_H_MIN, BLOCK_H_MAX, " px"),
                                Self::set_block_height,
                                cx,
                            ),
                        )
                        .keyed(
                            "spectrum-block-gap",
                            &["spacing"],
                            settings_ui::scalar(
                                &self.block_gap_scrub,
                                &self.value_edit,
                                block_gap,
                                settings_ui::span(BLOCK_GAP_MIN, BLOCK_GAP_MAX, " px"),
                                Self::set_block_gap,
                                cx,
                            ),
                        )
                    })
                    .when(style == SpectrumStyle::Bars, |rows| {
                        rows.keyed(
                            "spectrum-outline-bars",
                            &["stroke", "border"],
                            toggle(
                                self.config.outline,
                                |this: &mut Self, on, cx| {
                                    this.config.outline = on;
                                    cx.notify();
                                },
                                cx,
                            ),
                        )
                        .when(outline, |rows| {
                            rows.keyed(
                                "spectrum-outline-width",
                                &["stroke", "thickness"],
                                settings_ui::scalar(
                                    &self.outline_w_scrub,
                                    &self.value_edit,
                                    outline_w,
                                    settings_ui::span(OUTLINE_W_MIN, OUTLINE_W_MAX, " px"),
                                    Self::set_outline_width,
                                    cx,
                                ),
                            )
                        })
                    })
                },
            ))
            .section(Section::new(
                q,
                icons::PALETTE,
                rox_i18n::t!("viz-section-color"),
                None,
                |rows| {
                    rows.keyed(
                        "spectrum-gradient-mode",
                        &["ramp", "color"],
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
                        (gradient == Gradient::Custom)
                            .then_some(ramp_pickers)
                            .flatten(),
                        |rows, [lo, hi]| {
                            rows.keyed(
                                "spectrum-gradient-base-color",
                                &["low", "color"],
                                ColorPicker::new(&lo).small(),
                            )
                            .keyed(
                                "spectrum-gradient-tip-color",
                                &["high", "color"],
                                ColorPicker::new(&hi).small(),
                            )
                        },
                    )
                    .when(
                        gradient != Gradient::Off && style != SpectrumStyle::Line,
                        |rows| {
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
                        },
                    )
                },
            ))
            .section(Section::new(
                q,
                icons::GAUGE,
                rox_i18n::t!("viz-section-peaks"),
                None,
                |rows| {
                    rows.keyed(
                        "spectrum-peak-caps",
                        &["hold", "marker"],
                        toggle(
                            self.config.caps,
                            |this: &mut Self, on, cx| {
                                this.config.caps = on;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                    .keyed(
                        "spectrum-cap-gravity",
                        &["fall", "speed"],
                        panel::value_slider_edit(
                            &self.gravity_scrub,
                            &self.value_edit,
                            (gravity / GRAVITY_MIN).ln() / (GRAVITY_MAX / GRAVITY_MIN).ln(),
                            format!("{gravity:.2}"),
                            format!("{gravity:.2}"),
                            |v| (v / GRAVITY_MIN).ln() / (GRAVITY_MAX / GRAVITY_MIN).ln(),
                            Self::set_gravity,
                            cx,
                        ),
                    )
                },
            ))
            .section(Section::new(
                q,
                icons::HASH,
                rox_i18n::t!("viz-section-scale"),
                None,
                |rows| {
                    rows.keyed(
                        "spectrum-axis-labels",
                        &["hz", "frequency", "numbers"],
                        choices_shared(
                            &label_choices(),
                            self.config.labels,
                            |this: &mut Self, labels, cx| {
                                this.config.labels = labels;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                    .keyed(
                        "spectrum-level-lines",
                        &["db", "gridlines", "grid"],
                        toggle(
                            self.config.level_lines,
                            |this: &mut Self, on, cx| {
                                this.config.level_lines = on;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                    .keyed(
                        "spectrum-level-marks",
                        &["db", "dbfs", "gridlines"],
                        toggle(
                            self.config.level_marks,
                            |this: &mut Self, on, cx| {
                                this.config.level_marks = on;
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
            icons::PLAY,
            rox_i18n::t!("viz-section-playback"),
            None,
            |rows| {
                rows.keyed(
                    "spectrum-hold-on-pause",
                    &["freeze", "pause"],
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

impl EventEmitter<PanelEvent> for SpectrumPanel {}

impl Focusable for SpectrumPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for SpectrumPanel {
    fn panel_name(&self) -> &'static str {
        "spectrum"
    }

    rox_panel_api::opens_settings!();

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        panel::title_text(
            self.config.chrome.title.as_deref(),
            rox_i18n::t!("panel-title-spectrum"),
        )
    }

    rox_panel_api::chrome_panel!();

    fn inner_padding(&self, _cx: &App) -> bool {
        false
    }

    fn min_size(&self, _cx: &App) -> gpui::Size<gpui::Pixels> {
        crate::panel::chrome_min_size(
            &self.config.chrome,
            gpui::size(rox_dock::resizable::PANEL_MIN_SIZE, MIN_HEIGHT),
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
                SpectrumPanel::new(state, config, cx)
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

impl Render for SpectrumPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = self.config.chrome.clone();
        let focus = self.focus.clone();
        panel::themed(&chrome, || self.body(window, cx).track_focus(&focus))
    }
}

impl SpectrumPanel {
    fn config_menu(
        &self,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        type ConfigToggle = (
            SharedString,
            fn(&SpectrumPanel) -> bool,
            fn(&mut SpectrumPanel),
        );
        let toggles: Vec<ConfigToggle> = vec![
            (
                rox_i18n::t!("spectrum-peak-caps"),
                |this| this.config.caps,
                |this| this.config.caps = !this.config.caps,
            ),
            (
                rox_i18n::t!("spectrum-level-lines"),
                |this| this.config.level_lines,
                |this| this.config.level_lines = !this.config.level_lines,
            ),
            (
                rox_i18n::t!("spectrum-level-marks"),
                |this| this.config.level_marks,
                |this| this.config.level_marks = !this.config.level_marks,
            ),
        ];
        let panel = cx.entity();
        let submenu = PopupMenu::build(window, cx, move |mut submenu, _, cx| {
            panel::follow_panel(&panel, cx);

            for (label, style) in style_choices() {
                submenu = submenu.item(panel::check_row(
                    label,
                    None,
                    move |this: &SpectrumPanel| this.config.style == style,
                    move |this, _| this.config.style = style,
                    &panel,
                ));
            }
            submenu = submenu.separator();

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
        if !playing && self.bars.lock().unwrap().alive {
            self.pace.next_frame(
                rox_panel_api::share::fps(cx.entity_id(), self.config.max_fps),
                window,
                cx,
            );
        }

        let config = self.config.clone();
        let bars = self.bars.clone();
        let feed = self.feed.clone();
        let mut root = div().size_full().relative().bg(palette::bg_root()).child(
            canvas(
                move |_, _, _| {},
                move |bounds, _, window, _| {
                    let axis = if config.orientation.horizontal() {
                        bounds.size.width
                    } else {
                        bounds.size.height
                    };
                    let axis = f32::from(axis) / if config.symmetry.mirrored() { 2.0 } else { 1.0 };
                    let mut bars = bars.lock().unwrap();
                    bars.step(&feed, axis, &config, hold);
                    bars.paint(bounds, window, &config);
                },
            )
            .size_full(),
        );
        if self.config.labels != Labels::Off {
            root = root.child(labels_overlay(&self.config));
        }

        if self.config.level_marks {
            root = root.child(level_overlay(&self.config));
        }

        if self.config.split && self.split_scrub.is_dragging() {
            let split = self.config.split_hz.clamp(SLIDER_MIN_HZ, SLIDER_MAX_HZ);
            let frac = self.config.frac(split);
            if (0.0..=1.0).contains(&frac) {
                for frac in axis_fracs(self.config.symmetry, frac) {
                    root = root.child(axis_rule(
                        self.config.orientation,
                        frac,
                        palette::alpha(palette::highlight(), 0xd9),
                    ));
                }
            }
        }
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curve_bends_the_middle_and_pins_the_ends() {
        let ramp = (gpui::rgb(0x000000), gpui::rgb(0xffffff));
        let at = |t, curve| ramp_color(Gradient::Custom, t, ramp, curve);

        assert_eq!(at(0.5, 1.0), palette::mix(ramp.0, ramp.1, 0.5), "straight");
        assert_eq!(
            at(0.5, 2.0),
            palette::mix(ramp.0, ramp.1, 0.25),
            "held back"
        );
        for curve in [CURVE_MIN, CURVE_DEFAULT, CURVE_MAX] {
            assert_eq!(at(0.0, curve), ramp.0, "base at {curve}");
            assert_eq!(at(1.0, curve), ramp.1, "tip at {curve}");
        }

        assert_eq!(at(0.5, 0.0), at(0.5, CURVE_MIN), "clamped");
    }

    #[test]
    fn labels_read_the_old_bool_as_the_pitch_scale() {
        let on: Labels = serde_json::from_str("true").unwrap();
        let off: Labels = serde_json::from_str("false").unwrap();
        assert_eq!(on, Labels::Pitch);
        assert_eq!(off, Labels::Off);
    }

    #[test]
    fn labels_round_trip_by_name_and_shrug_off_junk() {
        for mode in [Labels::Off, Labels::Pitch, Labels::Freq] {
            let json = serde_json::to_string(&mode).unwrap();
            assert_eq!(serde_json::from_str::<Labels>(&json).unwrap(), mode);
        }
        let unknown: Labels = serde_json::from_str("\"notes\"").unwrap();
        assert_eq!(unknown, Labels::Off);
    }

    #[test]
    fn the_frequency_scale_marks_the_ladder_across_the_range() {
        let config = SpectrumConfig {
            freq_lo: 30.0,
            freq_hi: 16_000.0,
            labels: Labels::Freq,
            ..SpectrumConfig::default()
        };
        let marks = scale_marks(&config);
        let labels: Vec<&str> = marks
            .iter()
            .map(|(_, text)| text.as_deref().unwrap())
            .collect();
        assert_eq!(
            labels,
            vec!["50", "100", "200", "500", "1k", "2k", "5k", "10k"]
        );
        for (frac, _) in &marks {
            assert!((0.0..=1.0).contains(frac));
        }
        assert!(marks.windows(2).all(|pair| pair[0].0 < pair[1].0));
    }

    #[test]
    fn a_hand_edited_fft_size_lands_in_range_instead_of_overflowing() {
        let junk = SpectrumConfig {
            fft_size: usize::MAX,
            fft_size_hi: usize::MAX,
            ..SpectrumConfig::default()
        };
        for size in [junk.fft_lo(), junk.fft_hi()] {
            assert!((MIN_FFT_SIZE..=MAX_FFT_SIZE).contains(&size));
            assert!(size.is_power_of_two());
        }

        let low = SpectrumConfig {
            fft_size: 0,
            fft_size_hi: 0,
            ..SpectrumConfig::default()
        };
        assert_eq!(low.fft_lo(), MIN_FFT_SIZE);
        assert_eq!(low.fft_hi(), MIN_FFT_SIZE);

        for (&(_, offered), want) in FFT_CHOICES.iter().zip(FFT_CHOICES.iter().map(|c| c.1)) {
            let config = SpectrumConfig {
                fft_size: offered,
                fft_size_hi: offered,
                ..SpectrumConfig::default()
            };
            assert_eq!(config.fft_lo(), want);
            assert_eq!(config.fft_hi(), want);
        }
    }

    #[test]
    fn the_pitch_scale_still_marks_the_octaves() {
        let config = SpectrumConfig {
            labels: Labels::Pitch,
            ..SpectrumConfig::default()
        };
        let labels: Vec<String> = scale_marks(&config)
            .into_iter()
            .map(|(_, text)| text.unwrap())
            .collect();

        assert_eq!(
            labels,
            vec!["C1", "C2", "C3", "C4", "C5", "C6", "C7", "C8", "C9"]
        );
    }

    /// A config with every field but the calibration ones, written the way the panel writes it.
    const SAVED_BEFORE: &str = r##"{"title":"Analyzer","style":"blocks","orientation":"left","symmetry":"reverse","freq_lo":20.0,"freq_hi":20000.0,"bar_width":3.0,"bar_gap":1.0,"block_height":2.0,"block_gap":1.0,"fft_size":16384,"split":true,"split_hz":500.0,"fft_size_hi":4096,"gradient":"custom","gradient_lo":"#112233","gradient_hi":"#445566","gradient_curve":2.5,"outline":false,"outline_width":1.0,"caps":true,"freeze":false,"cap_gravity":0.02,"labels":"freq"}"##;

    #[test]
    fn a_config_without_the_calibration_fields_saves_byte_for_byte() {
        let info = rox_dock::PanelInfo::panel(serde_json::from_str(SAVED_BEFORE).unwrap());
        let config: SpectrumConfig = panel::config_from_info(&info);

        assert!(config.freq_scale == FreqScale::Log);
        assert_eq!(config.db_window(), (-66.0, -12.0));
        assert_eq!(config.ease_rates(), (40.0, 10.0));
        assert!(!config.level_marks);
        assert!(config.level_lines);

        assert_eq!(serde_json::to_string(&config).unwrap(), SAVED_BEFORE);
        // The layout node is a `Value`, which widens every f32, so it's the keys that have to match there.
        let node = serde_json::to_value(&config).unwrap();
        let saved = serde_json::from_str::<serde_json::Value>(SAVED_BEFORE).unwrap();
        let keys = |value: &serde_json::Value| -> Vec<String> {
            value.as_object().unwrap().keys().cloned().collect()
        };
        assert_eq!(
            keys(&node),
            keys(&saved),
            "the layout node holds the same keys"
        );

        let defaults = serde_json::to_value(SpectrumConfig::default()).unwrap();
        for key in [
            "freq_scale",
            "floor_db",
            "ceil_db",
            "attack_ms",
            "release_ms",
            "level_marks",
            "level_lines",
        ] {
            assert!(defaults.get(key).is_none(), "{key} saved at its default");
        }
    }

    #[test]
    fn log_bands_still_lay_out_the_default_panel() {
        for split_hz in [0.0, 500.0] {
            let mapping = Mapping {
                count: 200,
                rate: 44_100,
                freq_lo: 30.0,
                freq_hi: 16_000.0,
                fft_lo: 8192,
                fft_hi: 4096,
                split_hz,
                scale: FreqScale::Log,
            };
            let zones = mapping.zones();

            if split_hz == 0.0 {
                assert_eq!(zones[0].bands, log_bands(200, 30.0, 16_000.0, 44_100, 4096));
                continue;
            }

            // The split edge as the log layout computes it.
            let frac = (split_hz / 30.0f32).ln() / (16_000.0f32 / 30.0).ln();
            let split_bar = (frac * 200.0).round() as usize;
            let edge = 30.0 * (16_000.0f32 / 30.0).powf(split_bar as f32 / 200.0);
            assert_eq!(
                zones[0].bands,
                log_bands(split_bar, 30.0, edge, 44_100, 4096)
            );
            assert_eq!(
                zones[1].bands,
                log_bands(200 - split_bar, edge, 16_000.0, 44_100, 2048)
            );
        }
    }

    #[test]
    fn every_scale_splits_into_zones_that_add_up() {
        for scale in [FreqScale::Log, FreqScale::Mel, FreqScale::Linear] {
            let mapping = Mapping {
                count: 128,
                rate: 48_000,
                freq_lo: 20.0,
                freq_hi: 20_000.0,
                fft_lo: 16384,
                fft_hi: 2048,
                split_hz: 2_000.0,
                scale,
            };
            let zones = mapping.zones();
            assert_eq!(zones.len(), 2, "{scale:?}");
            assert_eq!(
                zones.iter().map(|zone| zone.bands.len()).sum::<usize>(),
                128,
                "{scale:?}"
            );

            let t = scale.frac(2_000.0, 20.0, 20_000.0);
            assert!(
                (scale.hz_at(t, 20.0, 20_000.0) - 2_000.0).abs() < 0.5,
                "{scale:?}"
            );
        }
    }

    #[test]
    fn the_new_settings_round_trip() {
        let config = SpectrumConfig {
            freq_scale: FreqScale::Mel,
            floor_db: -90.0,
            ceil_db: -6.0,
            attack_ms: 5.0,
            release_ms: 400.0,
            level_marks: true,
            level_lines: false,
            ..SpectrumConfig::default()
        };
        let json = serde_json::to_string(&config).unwrap();
        for key in [
            r#""freq_scale":"mel""#,
            r#""floor_db":-90.0"#,
            r#""ceil_db":-6.0"#,
            r#""attack_ms":5.0"#,
            r#""release_ms":400.0"#,
            r#""level_marks":true"#,
            r#""level_lines":false"#,
        ] {
            assert!(json.contains(key), "{key} missing from {json}");
        }

        let info = rox_dock::PanelInfo::panel(serde_json::from_str(&json).unwrap());
        let back: SpectrumConfig = panel::config_from_info(&info);
        assert!(back.freq_scale == FreqScale::Mel);
        assert_eq!(back.floor_db, -90.0);
        assert_eq!(back.ceil_db, -6.0);
        assert_eq!(back.attack_ms, 5.0);
        assert_eq!(back.release_ms, 400.0);
        assert!(back.level_marks);
        assert!(!back.level_lines);

        let linear = SpectrumConfig {
            freq_scale: FreqScale::Linear,
            ..SpectrumConfig::default()
        };
        let json = serde_json::to_string(&linear).unwrap();
        let back: SpectrumConfig = serde_json::from_str(&json).unwrap();
        assert!(back.freq_scale == FreqScale::Linear);
    }

    fn sine_feed(hz: f32, dbfs: f32, rate: u32) -> AudioFeed {
        let amp = 10f32.powf(dbfs / 20.0);
        let feed = AudioFeed::new();
        feed.set_sample_rate(rate);
        let samples: Vec<f32> = (0..MAX_FFT_SIZE)
            .flat_map(|i| {
                let s = amp * (std::f32::consts::TAU * hz * i as f32 / rate as f32).sin();
                [s, s]
            })
            .collect();
        feed.push(&samples);
        feed
    }

    #[test]
    fn a_sine_lands_at_its_level_in_the_db_window() {
        let rate = 48_000;
        let fft = 8192;
        let bin = 100;
        let hz = bin as f32 * rate as f32 / fft as f32;

        for scale in [FreqScale::Log, FreqScale::Mel, FreqScale::Linear] {
            for (floor, ceil) in [(-66.0, -12.0), (-90.0, 0.0), (-48.0, -24.0)] {
                for dbfs in [-30.0f32, -40.0] {
                    let config = SpectrumConfig {
                        freq_scale: scale,
                        floor_db: floor,
                        ceil_db: ceil,
                        fft_size: fft,
                        ..SpectrumConfig::default()
                    };
                    let feed = sine_feed(hz, dbfs, rate);
                    let mut bars = Bars::new();
                    bars.step(&feed, 1024.0, &config, false);

                    let at = bars.zones[0]
                        .bands
                        .iter()
                        .position(|&(lo, hi)| (lo..hi).contains(&bin))
                        .expect("a band holds the tone");
                    let want = ((dbfs - floor) / (ceil - floor)).clamp(0.0, 1.0);
                    let got = bars.targets[at];
                    assert!(
                        (got - want).abs() < 0.01,
                        "{scale:?} {floor}..{ceil}, {dbfs} dBFS: {got} against {want}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_ease_covers_most_of_a_step_in_one_time_constant() {
        let config = SpectrumConfig::default();
        assert_eq!(config.ease_rates(), (40.0, 10.0), "the tuned rates");

        let run = |from: f32, to: f32, ms: f32, steps: usize| {
            let config = SpectrumConfig {
                attack_ms: ms,
                release_ms: ms,
                ..SpectrumConfig::default()
            };
            let (attack, release) = config.ease_rates();
            (0..steps).fold(from, |level, _| ease(level, to, attack, release, 0.001))
        };

        // 1 ms frames are short enough to land within a hundredth of 1 - 1/e.
        let rise = run(0.0, 1.0, 25.0, 25);
        assert!((rise - 0.632).abs() < 0.01, "rose {rise}");
        let fall = run(1.0, 0.0, 100.0, 100);
        assert!((fall - 0.368).abs() < 0.01, "fell to {fall}");

        let slow = run(0.0, 1.0, 50.0, 25);
        assert!(
            slow < rise * 0.7,
            "doubling the attack slows the rise: {slow} against {rise}"
        );

        assert_eq!(
            ease(0.2, 0.9, 40.0, 10.0, 0.5),
            0.9,
            "a frame past the time constant lands the target"
        );
        assert!(
            ease(0.5, 0.0, 1000.0, 10.0, 0.01) > 0.4,
            "falling runs on the release"
        );
    }

    #[test]
    fn nonsense_settings_clamp_without_a_panic() {
        let inverted = SpectrumConfig {
            floor_db: -10.0,
            ceil_db: -80.0,
            ..SpectrumConfig::default()
        };
        let (floor, ceil) = inverted.db_window();
        assert_eq!(floor, FLOOR_MAX);
        assert!(
            ceil >= floor + MIN_DB_SPAN,
            "the window collapsed: {floor}..{ceil}"
        );

        let junk = SpectrumConfig {
            floor_db: f32::NAN,
            ceil_db: f32::INFINITY,
            attack_ms: f32::NAN,
            release_ms: -5.0,
            ..SpectrumConfig::default()
        };
        assert_eq!(junk.db_window(), (FLOOR_DB, CEIL_MAX));
        assert_eq!(junk.attack_ms(), ATTACK_MS);
        assert_eq!(junk.release_ms(), RELEASE_MS_MIN);

        let zero = SpectrumConfig {
            attack_ms: 0.0,
            release_ms: f32::INFINITY,
            ..SpectrumConfig::default()
        };
        let (attack, release) = zero.ease_rates();
        assert!(attack.is_finite() && release.is_finite() && release > 0.0);

        let unknown: SpectrumConfig =
            serde_json::from_str(r#"{"freq_scale":"bark","level_marks":true}"#).unwrap();
        assert!(
            unknown.freq_scale == FreqScale::Log,
            "an unknown scale reads as log"
        );
        assert!(
            unknown.level_marks,
            "and the rest of the config survives it"
        );

        let feed = sine_feed(1000.0, -20.0, 48_000);
        for config in [inverted, junk, zero] {
            let mut bars = Bars::new();
            bars.step(&feed, 512.0, &config, false);
            assert!(bars.targets.iter().all(|t| (0.0..=1.0).contains(t)));
            assert!(bars.levels.iter().all(|l| l.is_finite()));
        }
    }

    #[test]
    fn a_level_mark_without_its_line_keeps_only_the_label() {
        for orientation in [
            Orientation::Bottom,
            Orientation::Top,
            Orientation::Left,
            Orientation::Right,
        ] {
            let ink = |line| {
                let mut mark = level_mark(orientation, 0.5, "-40".into(), line);
                mark.style().border_color.expect("a rule has a color").a
            };
            assert!(ink(true) > 0.0);
            assert_eq!(ink(false), 0.0);
        }
    }

    #[test]
    fn the_level_ladder_stays_inside_the_window_at_a_readable_step() {
        assert_eq!(
            level_ladder(-66.0, -12.0),
            vec![-60.0, -50.0, -40.0, -30.0, -20.0]
        );
        assert_eq!(
            level_ladder(-90.0, 0.0),
            vec![-80.0, -60.0, -40.0, -20.0, 0.0]
        );

        for floor in [-120.0f32, -96.5, -66.0, -40.0] {
            for ceil in [-34.0f32, -12.0, -6.0, 0.0] {
                if ceil < floor + MIN_DB_SPAN {
                    continue;
                }

                let ladder = level_ladder(floor, ceil);
                assert!(!ladder.is_empty(), "{floor}..{ceil}");
                assert!(ladder.len() <= 7, "{floor}..{ceil}: {ladder:?}");
                assert!(ladder.iter().all(|db| *db > floor && *db <= ceil + 1e-3));
            }
        }
    }

    #[test]
    fn a_packed_axis_drops_the_labels_that_would_collide() {
        let log = SpectrumConfig {
            labels: Labels::Freq,
            ..SpectrumConfig::default()
        };
        assert!(scale_marks(&log).iter().all(|(_, text)| text.is_some()));

        let linear = SpectrumConfig {
            freq_scale: FreqScale::Linear,
            ..log.clone()
        };
        let marks = scale_marks(&linear);
        let labeled: Vec<&str> = marks
            .iter()
            .filter_map(|(_, text)| text.as_deref())
            .collect();
        assert_eq!(labeled, vec!["50", "1k", "2k", "5k", "10k"]);
        assert_eq!(
            marks.len(),
            scale_marks(&log).len(),
            "every rule still draws"
        );

        let mel = SpectrumConfig {
            freq_scale: FreqScale::Mel,
            ..log
        };
        let marks = scale_marks(&mel);
        assert!(marks.windows(2).all(|pair| pair[0].0 < pair[1].0));
        assert!(marks.iter().all(|(frac, _)| (0.0..=1.0).contains(frac)));
    }

    #[test]
    fn builtin_presets_round_trip_through_the_dump() {
        let presets = builtin_presets();
        let mut keys: Vec<&str> = presets.iter().map(|(key, _)| *key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), presets.len(), "duplicate preset key");

        for (key, config) in presets {
            let info = rox_dock::PanelInfo::panel(serde_json::to_value(&config).unwrap());
            let back: SpectrumConfig = panel::config_from_info(&info);

            assert!(back.style == config.style, "{key}");
            assert!(back.orientation == config.orientation, "{key}");
            assert!(back.symmetry == config.symmetry, "{key}");
            assert_eq!(back.freq_lo, config.freq_lo, "{key}");
            assert_eq!(back.freq_hi, config.freq_hi, "{key}");
            assert_eq!(back.bar_width, config.bar_width, "{key}");
            assert_eq!(back.bar_gap, config.bar_gap, "{key}");
            assert_eq!(back.block_height, config.block_height, "{key}");
            assert_eq!(back.block_gap, config.block_gap, "{key}");
            assert_eq!(back.fft_size, config.fft_size, "{key}");
            assert_eq!(back.split, config.split, "{key}");
            assert_eq!(back.split_hz, config.split_hz, "{key}");
            assert_eq!(back.fft_size_hi, config.fft_size_hi, "{key}");
            assert!(back.gradient == config.gradient, "{key}");
            assert_eq!(back.gradient_curve, config.gradient_curve, "{key}");
            assert_eq!(back.caps, config.caps, "{key}");
            assert_eq!(back.freeze, config.freeze, "{key}");
            assert_eq!(back.cap_gravity, config.cap_gravity, "{key}");
            assert_eq!(back.labels, config.labels, "{key}");
            assert!(back.chrome.title.is_none(), "{key}");
        }
    }
}
