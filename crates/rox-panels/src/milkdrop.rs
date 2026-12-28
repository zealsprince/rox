use std::cell::RefCell;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use gpui::{
    App, Context, Div, EntityId, EventEmitter, FocusHandle, Focusable, HighlightStyle,
    InteractiveText, MouseButton, SharedString, StyledText, Subscription, UnderlineStyle,
    UserShaderChain, UserShaderId, UserShaderPass, UserTextureId, WeakEntity, Window, canvas, div,
    prelude::*, px,
};
use gpui_component::Icon;
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use rox_dock::{Panel, PanelEvent, TabPanel};
use serde::{Deserialize, Serialize};

use rox_core::settings::visuals::{self, Holder};
use rox_core::settings::{self as core_settings, MilkdropColors, MilkdropGround, MilkdropTone};
use rox_milkdrop::{
    Command, Engine, EngineOptions, Event, NoteKind, PresetLibrary, Rotation, Status,
};
use rox_panel_api::pace::{self, Pace, VisualRows as _};
use rox_panel_api::preset_browser::{
    PresetHost, PresetNote, Scan, Thumb, Thumbnails, failure_text, find_folder_by_relative,
    folder_label, note_lines, preset_folder_actions, preset_folders, preset_label,
    relative_to_roots,
};
use rox_panel_kit::fade::{self, Fade};
use rox_panel_kit::frame_rate::{self, Readout};
use rox_panel_kit::grade::{self, Grade, GradeMode, Ground, GroundEase, Ramp, RampEase};

use crate::assets::icons;
use crate::design::{palette, tokens};
use crate::panel::shader as surface;
use crate::panel::{
    self, AppState, PageBody, PanelChrome, PanelSettings, Query, ScrubState, Section, ValueEdit,
    toggle,
};
use crate::panel_settings;

/// The ceiling keeps a maximised 5K panel from a 30 MB-per-frame readback.
const MIN_SIDE: u32 = 128;
const MAX_SIDE: u32 = 4096;

const BANNER_HOLD: Duration = Duration::from_secs(2);

const FAILED_HOLD: Duration = Duration::from_secs(6);

const NOTE_HOLD: Duration = Duration::from_secs(6);

const RESCAN_GAP: Duration = Duration::from_secs(5);

const STALL_GRACE: Duration = Duration::from_secs(5);

/// What a panel that comes up idle under Hold runs before it holds a frame. It hears silence, and
/// a fresh engine's first frame is a bare waveform on black. Three feedback presets measured
/// under 2% of pixels lit on frame 1, 9 to 20% on frame 30 and 27 to 29% on frame 60.
const WARM_FRAMES: u64 = 60;

/// From the engine coming up. Past this a warm-up that has a frame holds it, and one that has
/// none gives up.
const WARM_LIMIT: Duration = Duration::from_secs(3);

/// How long the panel goes undrawn before its engine parks. It covers a quick look at another tab
/// and a move to another window, and the lowest frame rate limit draws ten times inside it.
const UNSEEN_GRACE: Duration = Duration::from_secs(1);

const FADE_MAX: f32 = 5.0;

const TINT_DEFAULT: f32 = 0.35;

const TINT_EASE: Duration = Duration::from_millis(1200);

/// A full walk is a stat per preset, 150,000 for the big pack, so it can't run on a timer.
type RootsStamp = Vec<(PathBuf, Option<std::time::SystemTime>)>;

const FPS_MIN: u32 = 10;
const FPS_MAX: u32 = 240;

const SCALE_MIN: f32 = 0.25;
const SCALE_MAX: f32 = 1.0;

pub const PACKS: [(&str, &str); 3] = [
    (
        "presets-cream-of-the-crop",
        "https://github.com/projectM-visualizer/presets-cream-of-the-crop",
    ),
    (
        "presets-milkdrop-original",
        "https://github.com/projectM-visualizer/presets-milkdrop-original",
    ),
    (
        "presets-milkdrop-texture-pack",
        "https://github.com/projectM-visualizer/presets-milkdrop-texture-pack",
    ),
];

/// The packs hint with each pack's name as a link to where it's kept. A locale that words a
/// name its own way leaves that name as plain text.
pub fn packs_hint(id: &'static str) -> InteractiveText {
    let text: SharedString = rox_i18n::t!("milkdrop-packs-hint");

    let mut links: Vec<_> = PACKS
        .iter()
        .filter_map(|(name, url)| {
            let at = text.find(name)?;
            Some((at..at + name.len(), *url))
        })
        .collect();
    links.sort_by_key(|(range, _)| range.start);

    let link = HighlightStyle {
        color: Some(palette::accent().into()),
        underline: Some(UnderlineStyle {
            thickness: px(1.),
            ..Default::default()
        }),
        ..Default::default()
    };
    let ranges: Vec<_> = links.iter().map(|(range, _)| range.clone()).collect();
    let styled =
        StyledText::new(text).with_highlights(ranges.iter().map(|range| (range.clone(), link)));

    InteractiveText::new(id, styled).on_click(ranges, move |ix, _, cx| {
        if let Some((_, url)) = links.get(ix) {
            rox_core::desktop::open_url(cx, "milkdrop: open presets link", url)
        }
    })
}

/// The fade rides `signals[0].x` as premultiplied alpha, the contract every user shader writes
/// under. The `Rgba8UnormSrgb` texture samples as the linear light the Oklab tint expects.
const FRAME_WGSL: &str = "
fn fs_user(uv: vec2<f32>) -> vec4<f32> {
    let fade = clamp(params.signals[0].x, 0.0, 1.0);
    let frame_size = vec2<f32>(textureDimensions(frame));
    let bounds = max(params.resolution, vec2<f32>(1.0, 1.0));
    let fit = min(bounds.x / frame_size.x, bounds.y / frame_size.y);
    let fitted = frame_size * fit;
    let margin = (bounds - fitted) * 0.5;
    var source = (uv * bounds - margin) / fitted;
    // Slots 14 and 15 mirror the sample, which mirrors the frame.
    if (params.signals[3].z > 0.5) {
        source.x = 1.0 - source.x;
    }
    if (params.signals[3].w > 0.5) {
        source.y = 1.0 - source.y;
    }
    if (source.x < 0.0 || source.x > 1.0 || source.y < 0.0 || source.y > 1.0) {
        return vec4<f32>(0.0, 0.0, 0.0, fade);
    }
    let graded = grade(textureSample(frame, samp, source).rgb);
    return vec4<f32>(graded * fade, fade);
}
";

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MilkdropConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    pub flip_horizontal: bool,
    pub flip_vertical: bool,
    /// Renamed on the wire: the flattened [`PanelChrome`] already writes `locked` for the dock pin.
    #[serde(rename = "preset_locked")]
    pub locked: bool,
    pub duration_secs: f64,
    pub beat_sensitivity: f32,
    pub hard_cuts: bool,
    pub fps: u32,
    pub scale: f32,
    pub show_preset_name: bool,
    pub name_always: bool,
    pub show_controls: bool,
    pub fade: bool,
    pub fade_secs: f32,
    pub run_focused: bool,
    pub tint_strength: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotation_folder: Option<String>,
    pub favorites_only: bool,
    #[serde(flatten)]
    pub tone: MilkdropTone,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub show_frame_rate: bool,
}

impl Default for MilkdropConfig {
    fn default() -> Self {
        MilkdropConfig {
            chrome: PanelChrome::default(),
            preset: None,
            flip_horizontal: false,
            flip_vertical: false,
            locked: false,
            duration_secs: 30.0,
            beat_sensitivity: 1.0,
            hard_cuts: true,
            fps: 60,
            scale: 1.0,
            show_preset_name: true,
            name_always: false,
            show_controls: true,
            fade: false,
            fade_secs: 1.0,
            run_focused: false,
            tint_strength: TINT_DEFAULT,
            rotation_folder: None,
            favorites_only: false,
            tone: MilkdropTone::default(),
            show_frame_rate: false,
        }
    }
}

pub fn builtin_presets() -> Vec<(&'static str, MilkdropConfig)> {
    vec![
        (
            "milkdrop-preset-ambient",
            MilkdropConfig {
                duration_secs: 90.0,
                beat_sensitivity: 0.5,
                hard_cuts: false,
                show_preset_name: false,
                show_controls: false,
                fade: true,
                fade_secs: 2.5,
                tint_strength: 0.6,
                ..MilkdropConfig::default()
            },
        ),
        (
            "milkdrop-preset-party",
            MilkdropConfig {
                duration_secs: 10.0,
                beat_sensitivity: 2.0,
                hard_cuts: true,
                show_controls: false,
                tone: MilkdropTone {
                    colors: MilkdropColors::Preset,
                    ground: MilkdropGround::Dark,
                },
                tint_strength: 0.0,
                ..MilkdropConfig::default()
            },
        ),
        (
            "milkdrop-preset-browse",
            MilkdropConfig {
                duration_secs: 15.0,
                hard_cuts: false,
                show_preset_name: true,
                name_always: true,
                show_controls: true,
                ..MilkdropConfig::default()
            },
        ),
        (
            "milkdrop-preset-low-power",
            MilkdropConfig {
                fps: 30,
                scale: 0.5,
                duration_secs: 60.0,
                hard_cuts: false,
                ..MilkdropConfig::default()
            },
        ),
    ]
}

#[derive(Clone, Debug, PartialEq)]
enum RotationChoice {
    All,
    Favorites,
    Folder(PathBuf),
}

pub fn grade_mode(colors: MilkdropColors) -> GradeMode {
    match colors {
        MilkdropColors::Preset => GradeMode::Preset,
        MilkdropColors::Palette => GradeMode::Palette,
        MilkdropColors::Cover => GradeMode::Cover,
    }
}

/// The theme's ground is read off the settled palette, as Ember reads it, so a theme flip swaps
/// it in its own time.
pub fn ground_for(ground: MilkdropGround) -> Ground {
    match ground {
        MilkdropGround::Theme => Ground::of(palette::settled().bg_root),
        MilkdropGround::Dark => Ground::dark(),
    }
}

fn render_size(width: f32, height: f32, scale_factor: f32, scale: f32) -> (u32, u32) {
    let side = |logical: f32| {
        let device = logical * scale_factor * scale;
        // f32 `max` takes the other operand when one is NaN, and the cast saturates.
        (device.round().max(0.0) as u32).clamp(MIN_SIDE, MAX_SIDE)
    };
    (side(width), side(height))
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct TintAim {
    hue: f32,
    amount: f32,
}

fn turned_hue(from: f32, to: f32, amount: f32) -> f32 {
    let apart = to - from;
    let delta = apart - std::f32::consts::TAU * (apart / std::f32::consts::TAU).round();
    from + delta * amount.clamp(0.0, 1.0)
}

fn ease_tint(current: TintAim, goal: Option<f32>, step: f32) -> TintAim {
    let step = step.clamp(0.0, 1.0);
    match goal {
        None => TintAim {
            hue: current.hue,
            amount: (current.amount - step).max(0.0),
        },
        Some(hue) if current.amount <= 0.0 => TintAim { hue, amount: step },
        Some(hue) => {
            let arc = turned_hue(current.hue, hue, 1.0) - current.hue;
            let travel = (step * std::f32::consts::PI).min(arc.abs());
            TintAim {
                hue: current.hue + arc.signum() * travel,
                amount: (current.amount + step).min(1.0),
            }
        }
    }
}

fn hard_cut(command: Command) -> Command {
    match command {
        Command::LoadPreset { path, .. } => Command::LoadPreset {
            path,
            smooth: false,
        },
        Command::NextPreset { .. } => Command::NextPreset { smooth: false },
        Command::PreviousPreset { .. } => Command::PreviousPreset { smooth: false },
        other => other,
    }
}

fn preset_name(stored: &str) -> String {
    Path::new(stored)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| stored.to_string())
}

fn find_by_name(presets: &[PathBuf], name: &str) -> Option<PathBuf> {
    presets
        .iter()
        .find(|preset| {
            preset
                .file_name()
                .is_some_and(|file| file.to_string_lossy() == name)
        })
        .cloned()
}

struct Target {
    window: u64,
    texture: UserTextureId,
    ramp: UserTextureId,
    ramp_sent: Option<Arc<Vec<u8>>>,
    width: u32,
    height: u32,
    chain: Option<UserShaderId>,
    last_seq: u64,
}

#[derive(Default)]
struct Draw {
    size: Option<(u32, u32)>,
    pending: Option<(u32, u32)>,
    target: Option<Target>,
    error: Option<String>,
    frames: u64,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Snapshot {
    pub preset: Option<PathBuf>,
    pub locked: bool,
    pub presets: usize,
    pub rotation: String,
    pub failed: Option<String>,
    pub error: Option<String>,
    pub engine: &'static str,
    pub renderer: Option<String>,
    pub projectm_version: Option<String>,
    pub frames: u64,
}

pub struct MilkdropPanel {
    state: AppState,
    config: MilkdropConfig,
    engine: Option<Engine>,
    library: Option<PresetLibrary>,
    scanning: bool,
    scan_again: bool,
    scan_gen: u64,
    scanned_at: Option<Instant>,
    scanned_stamp: Option<RootsStamp>,
    active: bool,
    folders: Vec<PathBuf>,
    folder_options: Vec<(RotationChoice, SharedString)>,
    lists_gen: u64,
    current: Option<PathBuf>,
    draw: Arc<Mutex<Draw>>,
    pace: Rc<RefCell<Pace>>,
    banner: Option<(String, Instant)>,
    notice: Option<(SharedString, String, Instant)>,
    asked: Option<PathBuf>,
    picked: Option<PathBuf>,
    stepped: std::cell::Cell<bool>,
    noting: Option<(PathBuf, Instant)>,
    failed: Option<String>,
    parked: bool,
    drawn_at: Instant,
    unseen: Option<gpui::Task<()>>,
    hovered: bool,
    since: Option<Instant>,
    held: bool,
    warm: Option<(Instant, u64)>,
    shown: Option<(u32, u32)>,
    idle: bool,
    recut: bool,
    idle_lock: bool,
    fade: Fade,
    tint: TintAim,
    tint_at: Instant,
    ramp: RampEase,
    ramp_at: Instant,
    texels: Option<(Ramp, Arc<Vec<u8>>)>,
    ground: GroundEase,
    ground_at: Instant,
    rate: Readout,
    rate_tick: Option<gpui::Task<()>>,
    told_fps: u32,
    fps_scrub: ScrubState,
    duration_scrub: ScrubState,
    sensitivity_scrub: ScrubState,
    scale_scrub: ScrubState,
    fade_scrub: ScrubState,
    tint_scrub: ScrubState,
    value_edit: ValueEdit,
    focus: FocusHandle,
    tab_panel: Option<WeakEntity<TabPanel>>,
    _player_changed: Subscription,
    _focus_wake: Option<Subscription>,
    _quit: Subscription,
    quitting: bool,
}

impl MilkdropPanel {
    pub fn new(state: AppState, mut config: MilkdropConfig, cx: &mut Context<Self>) -> Self {
        let _player_changed =
            crate::player::observe_clock(&state.player, cx, |this: &mut Self, _, cx| {
                let fps = rox_panel_api::share::fps(cx.entity_id(), Some(this.config.fps));
                this.pace.borrow_mut().notify(fps, cx)
            });
        // gpui doesn't drop its entities when the app loop returns, so without this the worker
        // still renders while glibc runs Mesa's exit handlers and segfaults in the driver.
        let _quit = cx.on_app_quit(|panel: &mut Self, _| {
            panel.quitting = true;
            let engine = panel.engine.take();
            let at = Instant::now();
            if let Some(engine) = engine.as_ref() {
                engine.stop();
            }
            async move {
                let Some(engine) = engine else {
                    return;
                };
                if engine.wait() {
                    log::info!(
                        "milkdrop panel: engine stood down {} us after the hang-up",
                        at.elapsed().as_micros()
                    );
                } else {
                    log::warn!("milkdrop panel: engine still up at quit");
                }
            }
        });

        config.preset = config.preset.as_deref().map(preset_name);
        let mut panel = MilkdropPanel {
            state,
            config,
            engine: None,
            library: None,
            scanning: false,
            scan_again: false,
            scan_gen: 0,
            scanned_at: None,
            scanned_stamp: None,
            active: false,
            folders: Vec::new(),
            folder_options: Vec::new(),
            lists_gen: core_settings::milkdrop_gen(),
            current: None,
            draw: Arc::new(Mutex::new(Draw::default())),
            pace: Rc::default(),
            banner: None,
            notice: None,
            asked: None,
            picked: None,
            stepped: std::cell::Cell::new(false),
            noting: None,
            failed: None,
            parked: false,
            drawn_at: Instant::now(),
            unseen: None,
            hovered: false,
            since: None,
            held: false,
            warm: None,
            shown: None,
            idle: false,
            recut: false,
            idle_lock: false,
            fade: Fade::default(),
            tint: TintAim::default(),
            tint_at: Instant::now(),
            ramp: RampEase::default(),
            ramp_at: Instant::now(),
            texels: None,
            ground: GroundEase::default(),
            ground_at: Instant::now(),
            rate: Readout::default(),
            rate_tick: None,
            told_fps: 0,
            fps_scrub: ScrubState::default(),
            duration_scrub: ScrubState::default(),
            sensitivity_scrub: ScrubState::default(),
            scale_scrub: ScrubState::default(),
            fade_scrub: ScrubState::default(),
            tint_scrub: ScrubState::default(),
            value_edit: ValueEdit::default(),
            focus: cx.focus_handle().tab_stop(true),
            tab_panel: None,
            _player_changed,
            _focus_wake: None,
            _quit,
            quitting: false,
        };
        panel.follow_rate(cx);
        panel
    }

    fn follow_rate(&mut self, cx: &mut Context<Self>) {
        if !self.config.show_frame_rate {
            self.rate_tick = None;
            self.rate = Readout::default();
            return;
        }

        if self.rate_tick.is_none() {
            self.rate_tick = Some(frame_rate::ticking(cx, Self::read_rate));
        }
    }

    /// Shown counts the frames the paint uploaded, made the ones the render thread published. They
    /// part when the window draws slower than the target rate, since a frame the paint never took
    /// is overwritten in the slot.
    fn read_rate(&mut self, cx: &mut Context<Self>) {
        let shown = self.draw.lock().unwrap().frames;
        let made = self.engine.as_ref().map_or(0, Engine::seq);

        if self.rate.sample(Instant::now(), &[shown, made], &[]) {
            cx.notify();
        }
    }

    fn rate_chip(&self) -> Option<Div> {
        if !self.config.show_frame_rate {
            return None;
        }
        let &[shown, made] = self.rate.values()? else {
            return None;
        };

        Some(frame_rate::chip(
            rox_i18n::t!("panel-frame-rate", fps = shown.to_string()),
            rox_i18n::t!(
                "milkdrop-frame-rate-detail",
                target = self.fps().to_string(),
                made = made.to_string()
            ),
            pace::held_line(visuals::frame_cap(Some(self.config.fps))),
        ))
    }

    /// The panel's own rate, or a lower one the application's limits hold it to.
    fn fps(&self) -> u32 {
        pace::fps(Some(self.config.fps)).unwrap_or(self.config.fps)
    }

    fn follow_fps(&mut self) {
        let fps = self.fps();
        if self.engine.is_some() && self.told_fps != fps {
            self.told_fps = fps;
            self.send(Command::SetFps(fps));
        }
    }

    fn roots(&self) -> Vec<PathBuf> {
        core_settings::milkdrop_scan_roots()
    }

    fn library(&self) -> &PresetLibrary {
        static NONE: LazyLock<PresetLibrary> = LazyLock::new(PresetLibrary::default);

        self.library.as_ref().unwrap_or(&NONE)
    }

    fn first_scan(&mut self, cx: &mut Context<Self>) {
        if self.library.is_none() && !self.scanning {
            self.request_scan(cx);
        }
    }

    fn request_scan(&mut self, cx: &mut Context<Self>) {
        if self.scanning {
            self.scan_again = true;
            return;
        }
        self.scanning = true;
        self.scanned_at = Some(Instant::now());

        self.scanned_stamp = Some(self.roots_stamp());

        let roots = self.roots();
        let textures = rox_core::settings::milkdrop_dir().join("textures");
        let textures = textures.is_dir().then_some(textures);
        let favorites = core_settings::milkdrop_favorites();
        cx.spawn(async move |this, cx| {
            let library = cx
                .background_executor()
                .spawn(async move {
                    let mut library = PresetLibrary::scan(&roots, textures);

                    library.extend(&favorites);
                    library
                })
                .await;
            this.update(cx, |this, cx| this.scan_landed(library, cx))
                .ok();
        })
        .detach();
    }

    fn scan_landed(&mut self, library: PresetLibrary, cx: &mut Context<Self>) {
        self.scanning = false;

        if self.library.as_ref() != Some(&library) {
            log::info!(
                "milkdrop panel: {} presets in the scan folders",
                library.presets().len()
            );
            self.library = Some(library.clone());
            self.scan_gen += 1;
            self.refresh_folders();
            self.send(Command::SetLibrary {
                library,
                rotation: self.rotation(),
            });
        }
        if std::mem::take(&mut self.scan_again) {
            self.request_scan(cx);
        }
        cx.notify();
    }

    fn refresh_folders(&mut self) {
        let Some(library) = self.library.as_ref() else {
            return;
        };
        let roots = library.roots().to_vec();
        self.folders = library.folders();
        self.folder_options = self
            .folders
            .iter()
            .map(|folder| {
                let label = SharedString::from(folder_label(folder, &roots));
                (RotationChoice::Folder(folder.clone()), label)
            })
            .collect();
    }

    fn roots_stamp(&self) -> RootsStamp {
        self.roots()
            .into_iter()
            .map(|root| {
                let modified = std::fs::metadata(&root)
                    .and_then(|meta| meta.modified())
                    .ok();
                (root, modified)
            })
            .collect()
    }

    fn rescan_if_stale(&mut self, cx: &mut Context<Self>) {
        if self.scanned_stamp.as_ref() != Some(&self.roots_stamp()) {
            self.request_scan(cx);
        }
    }

    fn rotation(&self) -> Rotation {
        if self.config.favorites_only {
            return Rotation::Set(core_settings::milkdrop_favorites());
        }
        match self.rotation_dir() {
            Some(folder) => Rotation::Folder(folder),
            None => Rotation::All,
        }
    }

    fn rotation_dir(&self) -> Option<PathBuf> {
        let relative = self.config.rotation_folder.as_deref()?;
        let library = self.library.as_ref()?;
        find_folder_by_relative(&self.folders, library.roots(), relative)
    }

    fn rotation_choice(&self) -> RotationChoice {
        if self.config.favorites_only {
            return RotationChoice::Favorites;
        }
        match self.rotation_dir() {
            Some(folder) => RotationChoice::Folder(folder),
            None => RotationChoice::All,
        }
    }

    fn set_rotation(&mut self, choice: RotationChoice, cx: &mut Context<Self>) {
        match choice {
            RotationChoice::All => {
                self.config.favorites_only = false;
                self.config.rotation_folder = None;
            }
            RotationChoice::Favorites => self.config.favorites_only = true,
            RotationChoice::Folder(folder) => {
                self.config.favorites_only = false;

                self.config.rotation_folder =
                    relative_to_roots(&folder, &self.roots()).or_else(|| {
                        folder
                            .file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                    });
            }
        }
        self.send(Command::SetRotation(self.rotation()));
        cx.notify();
    }

    fn set_favorites_only(&mut self, on: bool, cx: &mut Context<Self>) {
        self.config.favorites_only = on;
        self.send(Command::SetRotation(self.rotation()));
        cx.notify();
    }

    fn current_path(&self) -> Option<PathBuf> {
        self.current.clone()
    }

    fn current_is_favorite(&self) -> bool {
        self.current_path()
            .is_some_and(|path| core_settings::is_milkdrop_favorite(&path))
    }

    fn toggle_favorite(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let on = !core_settings::is_milkdrop_favorite(&path);
        core_settings::set_milkdrop_favorite(&path, on);
        cx.notify();
    }

    fn reveal_preset(&self, cx: &mut App) {
        if let Some(path) = self.current_path() {
            rox_core::desktop::reveal_path(cx, "milkdrop: reveal preset", &path);
        }
    }

    fn follow_lists(&mut self, cx: &mut Context<Self>) {
        let generation = core_settings::milkdrop_gen();
        if generation == self.lists_gen {
            return;
        }
        self.lists_gen = generation;

        let roots = self.roots();
        if self
            .library
            .as_ref()
            .is_some_and(|library| library.roots() != roots.as_slice())
        {
            self.request_scan(cx);
            return;
        }
        let favorites = core_settings::milkdrop_favorites();
        if let Some(library) = self.library.as_mut() {
            let before = library.presets().len();
            library.extend(&favorites);
            if library.presets().len() != before {
                let library = library.clone();
                self.scan_gen += 1;
                self.refresh_folders();
                self.send(Command::SetLibrary {
                    library,
                    rotation: self.rotation(),
                });
            }
        }
        if self.config.favorites_only {
            self.send(Command::SetRotation(self.rotation()));
        }
    }

    fn open_presets_folder(cx: &mut App) {
        let folder = rox_core::settings::milkdrop_dir().join("presets");
        std::fs::create_dir_all(&folder).ok();
        rox_core::desktop::open_with_system(cx, "milkdrop: open presets folder", &folder);
    }

    fn send(&self, command: Command) {
        if let Some(engine) = self.engine.as_ref() {
            engine.send(command);
        }
    }

    fn step(&mut self, command: Command, cx: &mut Context<Self>) {
        self.stepped.set(true);
        self.change(command, cx);
    }

    /// Idle or parked there's no motion to blend from, so a change cuts straight to the new
    /// preset. Under Hold the panel warms it up before holding it, and under Fade that waits for a
    /// switch to Hold.
    fn change(&mut self, command: Command, cx: &mut Context<Self>) {
        let still = self.idle || self.parked;
        let command = if still { hard_cut(command) } else { command };
        self.recut |= still;
        self.send(command);
        cx.notify();
    }

    fn start(&mut self, size: (u32, u32), cx: &mut Context<Self>) {
        let library = self.library().clone();

        let preset = self.restore_path();
        self.asked = preset.clone();
        let engine = Engine::spawn(EngineOptions {
            feed: self.state.player.read(cx).feed(),
            library,
            preset,
            fps: self.fps(),
            width: size.0,
            height: size.1,
        });
        self.told_fps = self.fps();

        engine.send(Command::SetPresetDuration(self.config.duration_secs));
        engine.send(Command::SetBeatSensitivity(self.config.beat_sensitivity));
        engine.send(Command::SetHardCut(self.config.hard_cuts));
        engine.send(Command::SetLocked(self.config.locked));

        engine.send(Command::SetRotation(self.rotation()));
        self.engine = Some(engine);
        self.idle_lock = false;
        self.since = Some(Instant::now());
    }

    fn restore_path(&self) -> Option<PathBuf> {
        let name = self.config.preset.clone()?;
        find_by_name(self.library().presets(), &name)
    }

    fn note_preset(&mut self, path: &Path) {
        self.config.preset = Some(preset_name(&path.to_string_lossy()));
        self.current = Some(path.to_path_buf());
    }

    fn fade_duration(&self) -> Duration {
        if !self.config.fade {
            return Duration::ZERO;
        }
        rox_core::settings::motion_length(Duration::from_secs_f32(
            self.config.fade_secs.clamp(0.0, FADE_MAX),
        ))
    }

    fn opacity(&self) -> f32 {
        self.fade.opacity(self.fade_duration())
    }

    fn fading(&self) -> bool {
        self.fade.running(self.fade_duration())
    }

    fn fade_to(&mut self, to: f32) {
        let duration = self.fade_duration();
        self.fade.retarget(to, duration);
    }

    fn park_or_resume(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.engine.is_none() {
            return;
        }
        let playing = self.state.player.read(cx).is_playing();
        let hold = !self.config.fade;

        let focused = hold && self.config.run_focused && self.focus.is_focused(window);
        if playing || focused {
            self.idle = false;
            self.recut = false;
            self.idle_lock(false);
            self.held = true;
            self.fade_to(1.0);
            if self.parked {
                self.parked = false;
                self.since = Some(Instant::now());
                self.send(Command::Resume);
            }
            return;
        }

        // Idle a change cuts instead of blending, and under Hold the preset only changes by hand,
        // even while a warm-up runs.
        self.idle = true;
        self.idle_lock(hold);

        // A held picture goes stale when the panel takes a new size, since the parked engine
        // never renders at it, and when the preset under it changes.
        let size = self.draw.lock().unwrap().size;
        if !self.parked {
            self.shown = size;
        }
        let resized = self.parked && size != self.shown;
        if hold && (std::mem::take(&mut self.recut) || (self.held && resized)) {
            self.held = false;
            self.warm = None;
        }

        // Nothing has played since the panel came up: run long enough for a picture, then
        // hold it. No presets keeps the panel bare under its own pill.
        let empty = self.library.as_ref().is_some_and(PresetLibrary::is_empty);
        if hold && !self.held && !empty {
            let seq = self.engine.as_ref().map_or(0, Engine::seq);
            let running = self
                .engine
                .as_ref()
                .is_some_and(|engine| matches!(engine.status(), Status::Running { .. }));
            if running {
                self.warm.get_or_insert((Instant::now(), seq));
            }

            let (frames, over) = match self.warm {
                Some((began, from)) => (seq - from, began.elapsed() >= WARM_LIMIT),
                None => (0, false),
            };
            if frames < WARM_FRAMES && !over {
                self.fade_to(1.0);
                if self.parked {
                    self.parked = false;
                    self.since = Some(Instant::now());
                    self.send(Command::Resume);
                }
                return;
            }
            self.held = seq > 0;
        }

        if hold && self.held {
            self.fade_to(1.0);
            if !self.parked {
                self.parked = true;
                self.send(Command::Pause);
            }
            return;
        }
        self.fade_to(0.0);
        if !self.parked && self.opacity() <= 0.0 {
            self.parked = true;
            self.send(Command::Pause);
        }
    }

    /// A hidden panel isn't drawn, so only a timer can tell that nobody is looking. It runs while
    /// the engine does, whether or not music plays, since a warm-up renders without any.
    fn watch_unseen(&mut self, cx: &mut Context<Self>) {
        self.drawn_at = Instant::now();
        if self.engine.is_none() || self.parked || self.unseen.is_some() {
            return;
        }

        self.unseen = Some(cx.spawn(async move |this, cx| {
            while let Ok(Some(wait)) = this.update(cx, |this, _| this.park_unseen()) {
                cx.background_executor().timer(wait).await;
            }
        }));
    }

    /// Parks an engine nobody has seen for the grace, or says how long to wait before asking
    /// again. The next draw resumes it through `park_or_resume`.
    fn park_unseen(&mut self) -> Option<Duration> {
        if !self.parked
            && let Some(left) = grace_left(self.drawn_at.elapsed())
        {
            return Some(left);
        }

        self.unseen = None;
        if self.parked {
            return None;
        }

        self.parked = true;
        self.send(Command::Pause);

        // The held picture is current at this size, so only a resize while hidden warms up again.
        self.shown = self.draw.lock().unwrap().size;
        // An engine parked before its first frame has nothing to hold, and a warm-up cut short
        // starts over, or its time limit would pass unseen.
        self.held &= self.engine.as_ref().is_some_and(|engine| engine.seq() > 0);
        self.warm = None;
        None
    }

    fn idle_lock(&mut self, on: bool) {
        if self.idle_lock != on {
            self.idle_lock = on;
            self.send(Command::SetLocked(self.config.locked || on));
        }
    }

    fn step_tint(&mut self) -> bool {
        let goal = palette::seed(self.state.player.entity_id())
            .and_then(|seed| seed.primary)
            .map(|primary| palette::rgba_to_oklch(primary).2)
            .filter(|_| self.config.tint_strength > 0.0);
        let elapsed = self.tint_at.elapsed();
        self.tint_at = Instant::now();
        let step = if rox_core::settings::reduce_motion() {
            1.0
        } else {
            elapsed.as_secs_f32() / TINT_EASE.as_secs_f32()
        };
        self.tint = ease_tint(self.tint, goal, step);
        match goal {
            Some(hue) => {
                self.tint.amount < 1.0
                    || (turned_hue(self.tint.hue, hue, 1.0) - self.tint.hue).abs() > 1e-3
            }
            None => self.tint.amount > 0.0,
        }
    }

    /// Eases toward what the colour mode paints with, and hands back the texels for where the
    /// ease has got to. Built again only when the ramp moved.
    fn step_ramp(&mut self) -> Option<Arc<Vec<u8>>> {
        let settled = palette::settled();
        let seed = palette::seed(self.state.player.entity_id());
        self.ramp.aim(grade::ramp::source(
            grade_mode(self.config.tone.colors),
            seed.as_ref(),
            palette::art_theming(),
            settled.accent,
            settled.highlight,
        ));

        let elapsed = self.ramp_at.elapsed();
        self.ramp_at = Instant::now();
        let step = if rox_core::settings::reduce_motion() {
            grade::ramp::EASE
        } else {
            elapsed
        };
        let ramp = self.ramp.step(step.as_secs_f32())?;

        if self.texels.as_ref().is_none_or(|(held, _)| *held != ramp) {
            self.texels = Some((ramp, Arc::new(ramp.texels())));
        }
        self.texels.as_ref().map(|(_, texels)| texels.clone())
    }

    /// Eases toward the ground the setting asks for, so a theme flip or a switch of Ground both
    /// cross-fade.
    fn step_ground(&mut self) -> Ground {
        let target = ground_for(self.config.tone.ground);
        self.ground.aim(target);

        let elapsed = self.ground_at.elapsed();
        self.ground_at = Instant::now();
        let step = if rox_core::settings::reduce_motion() {
            grade::GROUND_EASE
        } else {
            elapsed
        };
        self.ground.step(step.as_secs_f32()).unwrap_or(target)
    }

    fn drain_events(&mut self, cx: &mut Context<Self>) {
        let Some(engine) = self.engine.clone() else {
            return;
        };
        let mut gone = false;
        for event in engine.take_events() {
            match event {
                Event::PresetChanged(path) => {
                    self.note_preset(&path);
                    self.asked = None;
                    self.failed = None;

                    thumbnails().loaded(&path);
                    if self.config.show_preset_name {
                        self.banner = Some((preset_label(&path), Instant::now()));
                    }

                    let picked = self.picked.take_if(|picked| *picked == path).is_some();
                    let own = self.stepped.take() || picked;
                    self.noting = own.then(|| (path, Instant::now() + NOTE_HOLD));
                }
                Event::PresetNote { path, kind, detail } => noted(&path, kind, detail),
                Event::PresetFailed { path, message } => {
                    log::warn!("milkdrop preset {} failed: {message}", path.display());

                    match engine.preset() {
                        Some(showing) => self.note_preset(&showing),
                        None => {
                            self.current = None;
                            self.config.preset = None;
                        }
                    }

                    let asked = self.asked.take_if(|asked| *asked == path).is_some();
                    self.picked.take_if(|picked| *picked == path);
                    let hold = if asked { FAILED_HOLD } else { BANNER_HOLD };
                    self.notice = Some((
                        rox_i18n::t!("milkdrop-preset-failed", name = preset_label(&path)),
                        failure_text(&path, &message),
                        Instant::now() + hold,
                    ));
                    self.failed = Some(message);

                    gone |= !path.is_file();
                }
            }
        }

        if gone {
            self.request_scan(cx);
        }
    }

    fn error(&self) -> Option<String> {
        if let Some(error) = self.draw.lock().unwrap().error.clone() {
            return Some(error);
        }
        match self.engine.as_ref().map(Engine::status) {
            Some(Status::Failed(message)) => Some(message),
            _ => None,
        }
    }

    fn stall(&self) -> Option<(SharedString, SharedString)> {
        let engine = self.engine.as_ref()?;
        if self.parked || self.since?.elapsed() < STALL_GRACE {
            return None;
        }
        match engine.status() {
            Status::Starting => Some((
                rox_i18n::t!("milkdrop-still-starting"),
                rox_i18n::t!("milkdrop-still-starting-detail"),
            )),
            Status::Running {
                renderer,
                gl_version,
                ..
            } if self.draw.lock().unwrap().frames == 0 => Some((
                rox_i18n::t!("milkdrop-no-frames"),
                rox_i18n::t!(
                    "milkdrop-no-frames-detail",
                    renderer = renderer,
                    version = gl_version
                ),
            )),
            _ => None,
        }
    }

    pub fn load_preset(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.note_preset(&path);
        self.asked = Some(path.clone());
        self.picked = Some(path.clone());
        self.change(Command::LoadPreset { path, smooth: true }, cx);
    }

    pub fn set_locked(&mut self, locked: bool, cx: &mut Context<Self>) {
        self.config.locked = locked;
        self.send(Command::SetLocked(locked || self.idle_lock));
        cx.notify();
    }

    pub fn rescan_presets(&mut self, cx: &mut Context<Self>) {
        self.request_scan(cx);
        cx.notify();
    }

    pub fn next_preset(&mut self, cx: &mut Context<Self>) {
        self.step(Command::NextPreset { smooth: false }, cx);
    }

    pub fn previous_preset(&mut self, cx: &mut Context<Self>) {
        self.step(Command::PreviousPreset { smooth: false }, cx);
    }

    pub fn latest_frame(&self) -> Option<rox_milkdrop::Frame> {
        self.engine.as_ref()?.frame_after(0)
    }

    pub fn snapshot(&mut self) -> Snapshot {
        let presets = self.library().presets().len();
        let error = self.error();
        let (engine, renderer, projectm_version) = match self.engine.as_ref().map(Engine::status) {
            None => ("idle", None, None),
            Some(Status::Starting) => ("starting", None, None),
            Some(Status::Running {
                renderer,
                projectm_version,
                ..
            }) => ("running", Some(renderer), Some(projectm_version)),
            Some(Status::Failed(_)) => ("failed", None, None),
        };
        let rotation = match self.rotation_choice() {
            RotationChoice::All => "all".to_string(),
            RotationChoice::Favorites => "favorites".to_string(),
            RotationChoice::Folder(folder) => folder.to_string_lossy().into_owned(),
        };
        Snapshot {
            preset: self.current.clone(),
            locked: self.config.locked,
            presets,
            rotation,
            failed: self.failed.clone(),
            error,
            engine,
            renderer,
            projectm_version,
            frames: self.draw.lock().unwrap().frames,
        }
    }

    fn scan(&self) -> Scan {
        Scan {
            generation: self.scan_gen,
            pending: self.library.is_none(),
            skipped: self.library().skipped().to_vec(),
            folders: self.library().counted_roots(),
        }
    }
}

pub fn thumbnails() -> Arc<dyn Thumbnails> {
    thumb_service().clone()
}

fn thumb_service() -> &'static Arc<ThumbService> {
    static THUMBS: std::sync::OnceLock<Arc<ThumbService>> = std::sync::OnceLock::new();
    THUMBS.get_or_init(|| {
        let dir = core_settings::milkdrop_dir();
        let textures = dir.join("textures");
        let textures = textures.is_dir().then_some(textures);
        Arc::new(ThumbService(rox_milkdrop::thumbs::Thumbnailer::new(
            dir.join("thumbs"),
            textures,
        )))
    })
}

pub fn noted(preset: &Path, kind: NoteKind, detail: String) {
    thumb_service().0.noted(preset, kind, detail);
}

pub fn notes(preset: &Path) -> Vec<PresetNote> {
    thumb_service().notes(preset)
}

struct ThumbService(rox_milkdrop::thumbs::Thumbnailer);

impl Thumbnails for ThumbService {
    fn thumb(&self, preset: &Path) -> Thumb {
        match self.0.thumb(preset) {
            rox_milkdrop::thumbs::Thumb::Ready(path) => Thumb::Ready(path),
            rox_milkdrop::thumbs::Thumb::Pending => Thumb::Pending,
            rox_milkdrop::thumbs::Thumb::Failed(message) => Thumb::Failed(message),
        }
    }

    fn notes(&self, preset: &Path) -> Vec<PresetNote> {
        self.0
            .notes(preset)
            .into_iter()
            .map(|(kind, detail)| match kind {
                NoteKind::WarpShader => PresetNote::WarpShader(detail),

                NoteKind::CompositeShader => PresetNote::CompositeShader(detail),

                NoteKind::Texture(name) => PresetNote::Texture(name),
            })
            .collect()
    }

    fn want(&self, presets: Vec<PathBuf>) {
        self.0.want(presets);
    }

    fn generation(&self) -> u64 {
        self.0.generation()
    }

    fn loaded(&self, preset: &Path) {
        self.0.loaded(preset);
    }
}

struct PanelHost(WeakEntity<MilkdropPanel>);

impl PresetHost for PanelHost {
    fn title(&self, cx: &App) -> SharedString {
        self.0
            .upgrade()
            .and_then(|panel| panel.read(cx).config.chrome.title.clone())
            .map(SharedString::from)
            .unwrap_or_else(|| rox_i18n::t!("panel-title-milkdrop"))
    }

    fn presets(&self, cx: &mut App) -> Vec<PathBuf> {
        self.0
            .upgrade()
            .map(|panel| panel.read(cx).library().presets().to_vec())
            .unwrap_or_default()
    }

    fn rescan(&self, cx: &mut App) {
        self.0.update(cx, |panel, cx| panel.rescan_presets(cx)).ok();
    }

    fn scan(&self, cx: &App) -> Scan {
        self.0
            .upgrade()
            .map(|panel| panel.read(cx).scan())
            .unwrap_or_default()
    }

    fn current(&self, cx: &App) -> Option<PathBuf> {
        self.0
            .upgrade()
            .and_then(|panel| panel.read(cx).current_path())
    }

    fn pick(&self, path: PathBuf, cx: &mut App) {
        self.0
            .update(cx, |panel, cx| panel.load_preset(path, cx))
            .ok();
    }

    fn random(&self, cx: &mut App) {
        self.0
            .update(cx, |panel, cx| {
                panel.step(Command::NextPreset { smooth: false }, cx)
            })
            .ok();
    }

    fn entity(&self) -> Option<gpui::EntityId> {
        Some(self.0.entity_id())
    }

    fn watch(
        &self,
        wake: std::rc::Rc<dyn Fn(&mut App)>,
        gone: std::rc::Rc<dyn Fn(&mut App)>,
        cx: &mut App,
    ) -> Vec<Subscription> {
        let Some(panel) = self.0.upgrade() else {
            gone(cx);
            return Vec::new();
        };
        vec![
            cx.observe(&panel, move |_, cx| wake(cx)),
            cx.observe_release(&panel, move |_, cx| gone(cx)),
        ]
    }
}

#[derive(Clone)]
struct Look {
    fade: f32,
    hue: f32,
    tint: f32,
    grade: Grade,
    ramp: Option<Arc<Vec<u8>>>,
    flip_horizontal: bool,
    flip_vertical: bool,
}

const SLOT_FLIP_H: usize = 14;
const SLOT_FLIP_V: usize = 15;

/// What's left of the grace for a panel last drawn `ago`, or None once it's over.
fn grace_left(ago: Duration) -> Option<Duration> {
    UNSEEN_GRACE.checked_sub(ago).filter(|left| !left.is_zero())
}

#[allow(clippy::too_many_arguments)]
fn paint(
    bounds: gpui::Bounds<gpui::Pixels>,
    window: &mut Window,
    cx: &mut App,
    scale: f32,
    look: Look,
    animate: Option<(Option<u32>, &RefCell<Pace>)>,
    engine: Option<&Engine>,
    draw: &Mutex<Draw>,
    panel: EntityId,
) {
    if bounds.size.width <= px(0.) || bounds.size.height <= px(0.) {
        return;
    }
    let want = render_size(
        f32::from(bounds.size.width),
        f32::from(bounds.size.height),
        visuals::density(window.scale_factor()),
        scale,
    );
    let mut draw = draw.lock().unwrap();

    if draw.size != Some(want) {
        draw.size = Some(want);
        cx.notify(panel);
    }
    let Some(engine) = engine else {
        return;
    };

    let window_id = window.window_handle().window_id().as_u64();
    let fits = draw
        .target
        .as_ref()
        .is_some_and(|target| target.window == window_id && (target.width, target.height) == want);
    if fits {
        draw.pending = None;
    } else {
        let moved = draw
            .target
            .as_ref()
            .is_none_or(|target| target.window != window_id);
        if moved || draw.pending == Some(want) {
            draw.pending = None;
            if let Some(old) = draw.target.take()
                && old.window == window_id
            {
                window.release_user_texture(old.texture);
                window.release_user_texture(old.ramp);
            }
            let textures = window
                .register_dynamic_texture(want.0, want.1)
                .and_then(|texture| {
                    match window.register_dynamic_texture(grade::ramp::WIDTH, grade::ramp::ROWS) {
                        Ok(ramp) => Ok((texture, ramp)),
                        Err(message) => {
                            window.release_user_texture(texture);
                            Err(message)
                        }
                    }
                });
            match textures {
                Ok((texture, ramp)) => {
                    draw.error = None;
                    draw.target = Some(Target {
                        window: window_id,
                        texture,
                        ramp,
                        ramp_sent: None,
                        width: want.0,
                        height: want.1,
                        chain: None,
                        last_seq: 0,
                    });
                    engine.send(Command::Resize {
                        width: want.0,
                        height: want.1,
                    });
                }
                Err(message) => {
                    if draw.error.as_deref() != Some(message.as_str()) {
                        draw.error = Some(message);
                        cx.notify(panel);
                    }
                }
            }
        } else {
            draw.pending = Some(want);
            window.request_animation_frame();
        }
    }

    let uploaded = {
        let Some(target) = draw.target.as_mut() else {
            return;
        };
        match engine.frame_after(target.last_seq) {
            Some(frame) => {
                target.last_seq = frame.seq;
                let fits = frame.width == target.width && frame.height == target.height;
                if fits
                    && let Err(message) = window.update_user_texture(target.texture, frame.rgba8)
                {
                    draw.error = Some(message);
                    cx.notify(panel);
                    return;
                }
                fits
            }
            None => false,
        }
    };
    if uploaded {
        draw.frames += 1;
    }
    let Some(target) = draw.target.as_mut() else {
        return;
    };

    if let Some(texels) = look.ramp.as_ref()
        && target
            .ramp_sent
            .as_ref()
            .is_none_or(|sent| !Arc::ptr_eq(sent, texels))
    {
        if let Err(message) = window.update_user_texture(target.ramp, texels.clone()) {
            draw.error = Some(message);
            cx.notify(panel);
            return;
        }
        target.ramp_sent = Some(texels.clone());
    }

    if target.chain.is_none() {
        let chain = UserShaderChain {
            passes: vec![UserShaderPass {
                name: "main".to_string(),
                source: grade::wgsl(FRAME_WGSL),
                scale: 1.0,
            }],
            assets: vec![
                ("frame".to_string(), target.texture),
                (grade::RAMP_ASSET.to_string(), target.ramp),
            ],
        };
        match window.register_user_shader_chain(&chain) {
            Ok(shader) => {
                target.chain = Some(shader);
                draw.error = None;
            }
            Err(message) => {
                if draw.error.as_deref() != Some(message.as_str()) {
                    draw.error = Some(message);
                    cx.notify(panel);
                }
                return;
            }
        }
    }
    let Some(shader) = draw.target.as_ref().and_then(|target| target.chain) else {
        return;
    };

    let meta = surface::meta_slots(window, cx);
    // Element opacity doesn't reach a shader region, so the fade goes through the pass.
    let mut signals = [0.0f32; 16];
    signals[grade::SLOT_FADE] = look.fade;
    signals[grade::SLOT_HUE] = look.hue;
    signals[grade::SLOT_TINT] = look.tint;
    look.grade.write(&mut signals);
    signals[SLOT_FLIP_H] = if look.flip_horizontal { 1.0 } else { 0.0 };
    signals[SLOT_FLIP_V] = if look.flip_vertical { 1.0 } else { 0.0 };
    window.paint_screen_shader(bounds, shader, panel.as_u64(), signals, meta);

    if let Some((fps, pace)) = animate {
        // A docked panel replays a cached pass with its old values, so animating needs the view
        // dirtied every frame.
        drop(draw);
        pace.borrow_mut().next_frame(fps, window, cx);
    }
}

impl PanelSettings for MilkdropPanel {
    fn state(&self) -> AppState {
        self.state.clone()
    }

    fn surface_shader(&self) -> bool {
        true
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
        &[("Presets", icons::FOLDER), ("Tuning", icons::SLIDERS)]
    }

    fn page_body(
        &mut self,
        page: &'static str,
        q: &Query,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageBody {
        match page {
            "Tuning" => self.tuning_page_body(q, window, cx),
            _ => self.presets_page_body(q, window, cx),
        }
    }
}

impl MilkdropPanel {
    fn presets_page_body(
        &mut self,
        q: &Query,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageBody {
        self.rescan_if_stale(cx);

        let folders = preset_folders(&self.scan(), cx);
        let actions = preset_folder_actions(|this: &mut Self, cx| this.rescan_presets(cx), cx);
        let packs = panel::banner_with(
            panel::Tone::Info,
            rox_i18n::t!("milkdrop-packs-title"),
            packs_hint("milkdrop-packs-hint"),
        );

        let total = self.library().presets().len();
        let scanned = self.library.is_some();
        let favorites: HashSet<PathBuf> = core_settings::milkdrop_favorites().into_iter().collect();
        let locked = self.config.locked;

        let mut rotations: Vec<(RotationChoice, SharedString)> = vec![
            (RotationChoice::All, rox_i18n::t!("milkdrop-rotation-all")),
            (
                RotationChoice::Favorites,
                rox_i18n::t!(
                    "milkdrop-rotation-favorites",
                    count = favorites.len().to_string()
                ),
            ),
        ];
        rotations.extend(self.folder_options.iter().cloned());
        let rotation = panel::picker(
            "milkdrop-rotation",
            self.rotation_choice(),
            rotations,
            false,
            |this: &mut Self, choice, cx| this.set_rotation(choice, cx),
            cx,
        );

        let no_favorites = (self.config.favorites_only && favorites.is_empty())
            .then(|| rox_i18n::t!("milkdrop-no-favorites"));

        let current_path = self.current_path();
        let starred = self.current_is_favorite();
        let has_current = current_path.is_some();
        let star_target = current_path.clone();
        let showing: SharedString = current_path
            .as_deref()
            .map(preset_label)
            .map(SharedString::from)
            .unwrap_or_else(|| rox_i18n::t!("milkdrop-no-preset"));
        let now_showing = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(tokens::SPACE_XS)
            .child(crate::settings::ui::small_button(
                rox_i18n::t!(if starred {
                    "milkdrop-favorited"
                } else {
                    "milkdrop-favorite-short"
                }),
                if starred {
                    icons::STAR_FILLED
                } else {
                    icons::STAR
                },
                !has_current,
                cx.listener(move |this, _, _, cx| {
                    if let Some(path) = star_target.clone() {
                        this.toggle_favorite(path, cx);
                    }
                }),
            ))
            .child(crate::settings::ui::small_button(
                rox_i18n::t!("milkdrop-reveal-short"),
                icons::EXTERNAL_LINK,
                !has_current,
                cx.listener(|this, _, _, cx| this.reveal_preset(cx)),
            ))
            .child(crate::settings::ui::small_button(
                rox_i18n::t!("milkdrop-choose"),
                icons::SEARCH,
                false,
                cx.listener(|_, _, _, cx| {
                    rox_panel_api::openers::milkdrop_picker(
                        Box::new(PanelHost(cx.entity().downgrade())),
                        cx,
                    );
                }),
            ));

        let seconds = self.config.duration_secs;
        let duration = panel::value_slider_edit(
            &self.duration_scrub,
            &self.value_edit,
            ((seconds as f32 - 1.0) / 119.0).clamp(0.0, 1.0),
            format!("{seconds:.0}s"),
            format!("{seconds:.0}"),
            |seconds: f32| ((seconds - 1.0) / 119.0).clamp(0.0, 1.0),
            |this: &mut Self, fraction, cx| {
                let seconds = (1.0 + fraction * 119.0) as f64;
                this.config.duration_secs = seconds;
                this.send(Command::SetPresetDuration(seconds));
                cx.notify();
            },
            cx,
        );

        PageBody::new()
            .section(Section::new(
                q,
                icons::FOLDER_PLUS,
                rox_i18n::t!("milkdrop-roots"),
                Some(actions.into_any_element()),
                |rows| {
                    rows.custom(
                        &[
                            "folder", "path", "library", "add", "remove", "rescan", "skipped",
                            "files", "milk2", "zip",
                        ],
                        || folders.into_any_element(),
                    )
                    .described(
                        &rox_i18n::t!("milkdrop-packs-title"),
                        &rox_i18n::t!("milkdrop-packs-hint"),
                        &["folder", "packs", "download"],
                        || packs.into_any_element(),
                    )
                },
            ))
            .section(Section::new(
                q,
                icons::GALLERY,
                rox_i18n::t!("milkdrop-presets"),
                None,
                |rows| {
                    if !scanned {
                        return rows.custom(&["empty", "none"], || {
                            div()
                                .text_xs()
                                .text_color(palette::text_muted())
                                .child(rox_panel_api::spin::working(rox_i18n::t!(
                                    "milkdrop-scanning"
                                )))
                                .into_any_element()
                        });
                    }
                    if total == 0 {
                        return rows.described(
                            &rox_i18n::t!("milkdrop-empty"),
                            &rox_i18n::t!("milkdrop-empty.description"),
                            &["empty", "none"],
                            || self.empty_presets().into_any_element(),
                        );
                    }

                    rows.described(
                        &rox_i18n::t!("milkdrop-current"),
                        &showing.clone(),
                        &["preset", "now playing", "current"],
                        || {
                            panel::setting_block_noted(
                                rox_i18n::t!("milkdrop-current"),
                                Some(showing),
                                None,
                                now_showing,
                            )
                            .into_any_element()
                        },
                    )
                    .keyed(
                        "milkdrop-locked",
                        &["pin", "fixed"],
                        toggle(
                            locked,
                            |this: &mut Self, on, cx| this.set_locked(on, cx),
                            cx,
                        ),
                    )
                    .keyed("milkdrop-duration", &["seconds", "timer"], duration)
                    .keyed(
                        "milkdrop-rotation",
                        &["random", "shuffle", "cycle"],
                        rotation,
                    )
                    .when_some(no_favorites, |rows, line| {
                        rows.custom(&["favorites", "starred"], || {
                            div()
                                .text_xs()
                                .text_color(palette::text_muted())
                                .child(line)
                                .into_any_element()
                        })
                    })
                },
            ))
    }

    fn empty_presets(&self) -> Div {
        let mut packs = div().flex().flex_col().gap(px(2.));
        for (name, url) in PACKS {
            packs = packs.child(
                div()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .hover(|d| d.text_color(palette::text_bright()))
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                        rox_core::desktop::open_url(cx, "milkdrop: open presets link", url)
                    })
                    .child(name),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .child(div().child(rox_i18n::t!("milkdrop-empty")))
            .child(
                div()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("milkdrop-empty.description")),
            )
            .child(packs)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .child(crate::settings::ui::small_button(
                        rox_i18n::t!("milkdrop-open-folder"),
                        icons::FOLDER,
                        false,
                        |_, _, cx| Self::open_presets_folder(cx),
                    )),
            )
    }

    fn tuning_page_body(
        &mut self,
        q: &Query,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageBody {
        let config = self.config.clone();

        let fps = crate::settings::ui::scalar(
            &self.fps_scrub,
            &self.value_edit,
            config.fps as f32,
            crate::settings::ui::span(FPS_MIN as f32, FPS_MAX as f32, " fps").hard(),
            |this: &mut Self, fps, cx| {
                this.config.fps = (fps.round() as u32).clamp(FPS_MIN, FPS_MAX);
                this.follow_fps();
                cx.notify();
            },
            cx,
        );

        let sensitivity = panel::value_slider_edit(
            &self.sensitivity_scrub,
            &self.value_edit,
            (config.beat_sensitivity / 5.0).clamp(0.0, 1.0),
            format!("{:.2}", config.beat_sensitivity),
            format!("{:.2}", config.beat_sensitivity),
            |value: f32| (value / 5.0).clamp(0.0, 1.0),
            |this: &mut Self, fraction, cx| {
                let value = fraction * 5.0;
                this.config.beat_sensitivity = value;
                this.send(Command::SetBeatSensitivity(value));
                cx.notify();
            },
            cx,
        );

        let percent = (config.scale * 100.0).round();
        let scale = panel::value_slider_edit(
            &self.scale_scrub,
            &self.value_edit,
            ((config.scale - SCALE_MIN) / (SCALE_MAX - SCALE_MIN)).clamp(0.0, 1.0),
            format!("{percent:.0}%"),
            format!("{percent:.0}"),
            |percent: f32| {
                ((percent / 100.0 - SCALE_MIN) / (SCALE_MAX - SCALE_MIN)).clamp(0.0, 1.0)
            },
            |this: &mut Self, fraction, cx| {
                let percent = (SCALE_MIN + fraction * (SCALE_MAX - SCALE_MIN)) * 100.0;
                this.config.scale = percent.round() / 100.0;
                cx.notify();
            },
            cx,
        );

        let tint_percent = (config.tint_strength * 100.0).round();
        let tint = panel::value_slider_edit(
            &self.tint_scrub,
            &self.value_edit,
            config.tint_strength.clamp(0.0, 1.0),
            format!("{tint_percent:.0}%"),
            format!("{tint_percent:.0}"),
            |percent: f32| (percent / 100.0).clamp(0.0, 1.0),
            |this: &mut Self, fraction, cx| {
                this.config.tint_strength = (fraction * 100.0).round() / 100.0;
                cx.notify();
            },
            cx,
        );

        let colors = panel::choices_shared(
            &[
                (
                    rox_i18n::t!("milkdrop-color-preset"),
                    MilkdropColors::Preset,
                ),
                (
                    rox_i18n::t!("milkdrop-color-palette"),
                    MilkdropColors::Palette,
                ),
                (rox_i18n::t!("milkdrop-color-cover"), MilkdropColors::Cover),
            ],
            config.tone.colors,
            |this: &mut Self, colors, cx| {
                this.config.tone.colors = colors;
                cx.notify();
            },
            cx,
        );

        let ground = panel::choices_shared(
            &[
                (rox_i18n::t!("milkdrop-ground-theme"), MilkdropGround::Theme),
                (rox_i18n::t!("milkdrop-ground-dark"), MilkdropGround::Dark),
            ],
            config.tone.ground,
            |this: &mut Self, ground, cx| {
                this.config.tone.ground = ground;
                cx.notify();
            },
            cx,
        );

        let idle = panel::choices_shared(
            &[
                (rox_i18n::t!("milkdrop-idle-hold"), false),
                (rox_i18n::t!("milkdrop-idle-fade"), true),
            ],
            config.fade,
            |this: &mut Self, fade, cx| {
                this.config.fade = fade;
                cx.notify();
            },
            cx,
        );

        let fade = panel::value_slider_edit(
            &self.fade_scrub,
            &self.value_edit,
            (config.fade_secs / FADE_MAX).clamp(0.0, 1.0),
            format!("{:.1}s", config.fade_secs),
            format!("{:.1}", config.fade_secs),
            |seconds: f32| (seconds / FADE_MAX).clamp(0.0, 1.0),
            |this: &mut Self, fraction, cx| {
                this.config.fade_secs = (fraction * FADE_MAX * 10.0).round() / 10.0;
                cx.notify();
            },
            cx,
        );

        PageBody::new().section(Section::new(
            q,
            icons::SLIDERS,
            rox_i18n::t!("milkdrop-tuning"),
            None,
            |rows| {
                rows.keyed(
                    "milkdrop-beat-sensitivity",
                    &["beat", "reactivity"],
                    sensitivity,
                )
                .keyed(
                    "milkdrop-hard-cuts",
                    &["instant", "snap"],
                    toggle(
                        config.hard_cuts,
                        |this: &mut Self, on, cx| {
                            this.config.hard_cuts = on;
                            this.send(Command::SetHardCut(on));
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .max_fps_row(
                    "milkdrop-fps",
                    &["frame rate", "speed", "fps", "maximum"],
                    fps,
                    Some(config.fps),
                )
                .scale_row("milkdrop-scale", &["zoom", "size", "resolution"], scale)
                .keyed("milkdrop-color", &["palette", "cover", "hue"], colors)
                .keyed(
                    "milkdrop-ground",
                    &["background", "light", "dark", "theme", "print"],
                    ground,
                )
                .when(config.tone.colors == MilkdropColors::Preset, |rows| {
                    rows.keyed("milkdrop-tint", &["strength", "blend"], tint)
                })
                .keyed("milkdrop-idle", &["hold", "fade"], idle)
                .when(config.fade, |rows| {
                    rows.keyed("milkdrop-fade-duration", &["seconds", "transition"], fade)
                })
                .when(!config.fade, |rows| {
                    rows.keyed(
                        "milkdrop-run-focused",
                        &["focus", "background"],
                        toggle(
                            config.run_focused,
                            |this: &mut Self, on, cx| {
                                this.config.run_focused = on;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                })
                .keyed(
                    "milkdrop-show-name",
                    &["title", "banner"],
                    toggle(
                        config.show_preset_name,
                        |this: &mut Self, on, cx| {
                            this.config.show_preset_name = on;
                            if !on {
                                this.banner = None;
                            }
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .when(config.show_preset_name, |rows| {
                    rows.keyed(
                        "milkdrop-name-always",
                        &["persist", "sticky"],
                        toggle(
                            config.name_always,
                            |this: &mut Self, on, cx| {
                                this.config.name_always = on;

                                if on
                                    && this.banner.is_none()
                                    && let Some(path) = this.current_path()
                                {
                                    this.banner = Some((preset_label(&path), Instant::now()));
                                }
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                })
                .keyed(
                    "milkdrop-show-controls",
                    &["buttons", "overlay"],
                    toggle(
                        config.show_controls,
                        |this: &mut Self, on, cx| {
                            this.config.show_controls = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "milkdrop-show-frame-rate",
                    &["fps", "frames", "performance"],
                    toggle(
                        config.show_frame_rate,
                        |this: &mut Self, on, cx| {
                            this.config.show_frame_rate = on;
                            this.follow_rate(cx);
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "milkdrop-flip-horizontal",
                    &["mirror", "x"],
                    toggle(
                        config.flip_horizontal,
                        |this: &mut Self, on, cx| {
                            this.config.flip_horizontal = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "milkdrop-flip-vertical",
                    &["mirror", "y"],
                    toggle(
                        config.flip_vertical,
                        |this: &mut Self, on, cx| {
                            this.config.flip_vertical = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
            },
        ))
    }
}

impl EventEmitter<PanelEvent> for MilkdropPanel {}

impl Focusable for MilkdropPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for MilkdropPanel {
    fn panel_name(&self) -> &'static str {
        "milkdrop"
    }

    rox_panel_api::opens_settings!();

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        panel::title_text(
            self.config.chrome.title.as_deref(),
            rox_i18n::t!("panel-title-milkdrop"),
        )
    }

    rox_panel_api::chrome_panel!();

    fn inner_padding(&self, _cx: &App) -> bool {
        false
    }

    fn min_size(&self, _cx: &App) -> gpui::Size<gpui::Pixels> {
        panel::chrome_min_size(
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
        let panel = cx.entity();
        let next = panel.downgrade();
        let previous = panel.downgrade();
        let random = panel.downgrade();
        let choose = panel.downgrade();
        let reveal = panel.downgrade();
        let folder = rox_core::settings::milkdrop_dir().join("presets");

        let menu = menu
            .item(
                PopupMenuItem::new(rox_i18n::t!("milkdrop-next"))
                    .icon(Icon::default().path(icons::SKIP_FORWARD))
                    .on_click(move |_, _, cx| {
                        next.update(cx, |panel, cx| {
                            panel.step(Command::NextPreset { smooth: true }, cx)
                        })
                        .ok();
                    }),
            )
            .item(
                PopupMenuItem::new(rox_i18n::t!("milkdrop-previous"))
                    .icon(Icon::default().path(icons::SKIP_BACK))
                    .on_click(move |_, _, cx| {
                        previous
                            .update(cx, |panel, cx| {
                                panel.step(Command::PreviousPreset { smooth: true }, cx)
                            })
                            .ok();
                    }),
            )
            .item(
                PopupMenuItem::new(rox_i18n::t!("milkdrop-random"))
                    .icon(Icon::default().path(icons::SHUFFLE))
                    .on_click(move |_, _, cx| {
                        random
                            .update(cx, |panel, cx| {
                                panel.step(Command::NextPreset { smooth: false }, cx)
                            })
                            .ok();
                    }),
            )
            .item(
                PopupMenuItem::new(rox_i18n::t!("milkdrop-choose"))
                    .icon(Icon::default().path(icons::SEARCH))
                    .on_click(move |_, _, cx| {
                        rox_panel_api::openers::milkdrop_picker(
                            Box::new(PanelHost(choose.clone())),
                            cx,
                        );
                    }),
            )
            .item(panel::check_row(
                rox_i18n::t!("milkdrop-locked"),
                Some(icons::LOCK),
                |this: &Self| this.config.locked,
                |this: &mut Self, cx| {
                    let locked = !this.config.locked;
                    this.set_locked(locked, cx);
                },
                &panel,
            ))
            .separator()
            .item(panel::check_row(
                rox_i18n::t!("milkdrop-favorite"),
                Some(icons::STAR),
                |this: &Self| this.current_is_favorite(),
                |this: &mut Self, cx| {
                    if let Some(path) = this.current_path() {
                        this.toggle_favorite(path, cx);
                    }
                },
                &panel,
            ))
            .item(panel::check_row(
                rox_i18n::t!("milkdrop-favorites-only"),
                Some(icons::STAR_FILLED),
                |this: &Self| this.config.favorites_only,
                |this: &mut Self, cx| {
                    let on = !this.config.favorites_only;
                    this.set_favorites_only(on, cx);
                },
                &panel,
            ))
            .separator()
            .item(panel::check_row(
                rox_i18n::t!("milkdrop-flip-horizontal"),
                Some(icons::FLIP_HORIZONTAL),
                |this: &Self| this.config.flip_horizontal,
                |this: &mut Self, _| this.config.flip_horizontal = !this.config.flip_horizontal,
                &panel,
            ))
            .item(panel::check_row(
                rox_i18n::t!("milkdrop-flip-vertical"),
                Some(icons::FLIP_VERTICAL),
                |this: &Self| this.config.flip_vertical,
                |this: &mut Self, _| this.config.flip_vertical = !this.config.flip_vertical,
                &panel,
            ))
            .separator()
            .item(
                PopupMenuItem::new(rox_i18n::t!("milkdrop-reveal"))
                    .icon(Icon::default().path(icons::EXTERNAL_LINK))
                    .disabled(self.current.is_none())
                    .on_click(move |_, _, cx| {
                        let path = reveal
                            .upgrade()
                            .and_then(|panel| panel.read(cx).current_path());
                        if let Some(path) = path {
                            rox_core::desktop::reveal_path(cx, "milkdrop: reveal preset", &path);
                        }
                    }),
            )
            .item(
                PopupMenuItem::new(rox_i18n::t!("milkdrop-open-folder"))
                    .icon(Icon::default().path(icons::FOLDER))
                    .on_click(move |_, _, cx| {
                        std::fs::create_dir_all(&folder).ok();
                        rox_core::desktop::open_with_system(
                            cx,
                            "milkdrop: open presets folder",
                            &folder,
                        );
                    }),
            );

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
                MilkdropPanel::new(state, config, cx)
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

impl Render for MilkdropPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = self.config.chrome.clone();
        let focus = self.focus.clone();
        panel::themed(&chrome, || self.body(window, cx).track_focus(&focus))
    }
}

impl MilkdropPanel {
    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        self.pace.borrow_mut().drawn();

        if self._focus_wake.is_none() {
            let panel = cx.entity_id();
            self._focus_wake = Some(window.on_focus_in(&self.focus.clone(), cx, move |_, cx| {
                cx.notify(panel);
            }));
        }

        let active = window.is_window_active();
        let due = self.scanned_at.is_none_or(|at| at.elapsed() >= RESCAN_GAP);
        if active && !self.active && due && self.library.is_some() {
            self.request_scan(cx);
        }
        self.active = active;
        self.first_scan(cx);

        let size = self.draw.lock().unwrap().size;
        if let (Some(size), None) = (size, self.engine.as_ref())
            && !self.quitting
            && self.library.is_some()
        {
            self.start(size, cx);
        }
        self.drain_events(cx);
        self.follow_lists(cx);
        self.park_or_resume(window, cx);
        self.watch_unseen(cx);
        self.follow_fps();
        let tinting = self.step_tint();
        let ramp = self.step_ramp();
        let ground = self.step_ground();

        let fading = self.fading();
        let easing = fading || tinting || self.ramp.easing() || self.ground.easing();
        let running = !self.parked
            && matches!(
                self.engine.as_ref().map(Engine::status),
                Some(Status::Starting) | Some(Status::Running { .. })
            );
        let animate = easing || running;

        // Only a limit from the application paces the paint, so a panel with its own rate alone
        // repaints as it always has. An ease is interface motion and never waits.
        let paced = visuals::frame_cap(Some(self.config.fps))
            .filter(|cap| cap.by != Holder::Panel && !easing)
            .map(|cap| cap.fps);
        if running {
            visuals::note_drawn();
        }

        let opacity = self.opacity();
        let show = opacity > 0.0 || fading;

        let grade = Grade::new(grade_mode(self.config.tone.colors), ground, ramp.is_some());
        let look = Look {
            fade: fade::mix(opacity),
            hue: self.tint.hue,
            tint: if grade.tints() {
                self.tint.amount * self.config.tint_strength.clamp(0.0, 1.0)
            } else {
                0.0
            },
            grade,
            ramp,
            flip_horizontal: self.config.flip_horizontal,
            flip_vertical: self.config.flip_vertical,
        };

        let noted: Vec<SharedString> = self
            .noting
            .as_ref()
            .filter(|(path, until)| Instant::now() < *until && self.current.as_ref() == Some(path))
            .map(|(path, _)| note_lines(&notes(path)))
            .unwrap_or_default();
        let banner = self
            .banner
            .as_ref()
            .filter(|(_, at)| {
                self.config.name_always || at.elapsed() < BANNER_HOLD || !noted.is_empty()
            })
            .map(|(text, _)| text.clone());
        let notice = self
            .notice
            .as_ref()
            .filter(|(_, _, until)| Instant::now() < *until)
            .map(|(headline, reason, _)| (headline.clone(), reason.clone()));

        let covered = rox_panel_api::panel::under_inspector(cx.entity_id());
        let no_presets = self.library.as_ref().is_some_and(PresetLibrary::is_empty);
        let banner = banner.filter(|_| notice.is_none() && !no_presets && !covered);
        let rate = self.rate_chip();
        let no_presets = no_presets && notice.is_none();
        let choose = cx.entity().downgrade();
        let error = self.error();
        let controls = self.config.show_controls && error.is_none() && !covered;

        let overlay = match error {
            Some(message) => Some((rox_i18n::t!("milkdrop-no-gl"), SharedString::from(message))),
            None => self.stall(),
        };
        let starred = self.current_is_favorite();

        let scale = self.config.scale;
        let engine = self.engine.clone();
        let draw = self.draw.clone();
        let pace = self.pace.clone();
        let panel = cx.entity().entity_id();

        div().size_full().relative().bg(palette::bg_root()).child(
            div()
                .id("milkdrop-body")
                .size_full()
                .relative()
                .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                    if this.hovered != *hovered {
                        this.hovered = *hovered;
                        cx.notify();
                    }
                }))
                .when(show, |body| {
                    body.child(
                        canvas(
                            |_, _, _| {},
                            move |bounds, _, window, cx| {
                                paint(
                                    bounds,
                                    window,
                                    cx,
                                    scale,
                                    look,
                                    animate.then_some((paced, &pace)),
                                    engine.as_ref(),
                                    &draw,
                                    panel,
                                );
                            },
                        )
                        .size_full(),
                    )
                })
                .child(surface::surface_here())
                // Blade and DirectX both run the frame's shader region at its paint order, so
                // a later plain child already draws over it. Deferred, these would paint after the
                // whole window, over a drawer or overlay slid across the panel.
                .children(banner.map(|text| {
                    let pill = Self::pill().child(text);
                    if noted.is_empty() {
                        return pill;
                    }

                    pill.max_w(px(420.)).flex().flex_col().children(
                        noted
                            .into_iter()
                            .map(|line| div().text_color(palette::text_muted()).child(line)),
                    )
                }))
                .children(notice.map(|(headline, reason)| {
                    Self::pill()
                        .max_w(px(420.))
                        .flex()
                        .flex_col()
                        .child(headline)
                        .child(div().text_color(palette::text_muted()).child(reason))
                }))
                .when(no_presets, |body| {
                    body.child(
                        Self::pill()
                            .id("milkdrop-no-presets")
                            .cursor_pointer()
                            .hover(|pill| pill.bg(palette::bg_menu_hover()))
                            .child(rox_i18n::t!("milkdrop-empty-panel"))
                            .on_click(move |_, _, cx| {
                                rox_panel_api::openers::milkdrop_picker(
                                    Box::new(PanelHost(choose.clone())),
                                    cx,
                                );
                            }),
                    )
                })
                .when(controls, |body| body.child(self.controls(starred, cx)))
                // A plain child, so a dialog's scrim still covers it.
                .children(rate)
                .children(overlay.map(|(headline, detail)| {
                    div()
                        .absolute()
                        .inset_0()
                        .p(tokens::SPACE_MD)
                        .flex()
                        .flex_col()
                        .gap(tokens::SPACE_SM)
                        .items_center()
                        .justify_center()
                        .text_center()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(headline)
                        // Wrapped to a column, so a wide panel's message stays clear of
                        // an inspector open at the canvas edge.
                        .child(div().max_w(px(420.)).child(detail))
                })),
        )
    }
}

impl MilkdropPanel {
    fn pill() -> Div {
        div()
            .absolute()
            .left(tokens::SPACE_MD)
            .bottom(tokens::SPACE_MD)
            .px(tokens::SPACE_SM)
            .py(px(2.))
            .rounded(tokens::RADIUS)
            .bg(palette::bg_control())
            .text_xs()
            .text_color(palette::text())
    }

    fn controls(&self, starred: bool, cx: &mut Context<Self>) -> Div {
        use crate::settings::ui::icon_button;

        // The buttons follow the panel's Text Size, like the preset name beside them.
        let size = px(14.) * panel::own_text_scale(&self.config.chrome.theme).unwrap_or(1.);
        div()
            .absolute()
            .right(tokens::SPACE_MD)
            .bottom(tokens::SPACE_MD)
            .flex()
            .flex_row()
            .items_center()
            .gap(px(2.))
            .p(px(2.))
            .rounded(tokens::RADIUS)
            .bg(palette::bg_control())
            .opacity(if self.hovered { 1. } else { 0. })
            .child(
                icon_button(
                    icons::SKIP_BACK,
                    false,
                    cx.listener(|this, _, _, cx| {
                        this.step(Command::PreviousPreset { smooth: true }, cx)
                    }),
                )
                .icon_size(size),
            )
            .child(
                icon_button(
                    icons::SKIP_FORWARD,
                    false,
                    cx.listener(|this, _, _, cx| {
                        this.step(Command::NextPreset { smooth: true }, cx)
                    }),
                )
                .icon_size(size),
            )
            .child(
                icon_button(
                    icons::SHUFFLE,
                    false,
                    cx.listener(|this, _, _, cx| {
                        this.step(Command::NextPreset { smooth: false }, cx)
                    }),
                )
                .icon_size(size),
            )
            .child(
                icon_button(
                    if starred {
                        icons::STAR_FILLED
                    } else {
                        icons::STAR
                    },
                    self.current.is_none(),
                    cx.listener(|this, _, _, cx| {
                        if let Some(path) = this.current_path() {
                            this.toggle_favorite(path, cx);
                        }
                    }),
                )
                .icon_size(size)
                .when(starred, |star| star.text_color(palette::accent())),
            )
    }
}

#[cfg(test)]
mod tests;
