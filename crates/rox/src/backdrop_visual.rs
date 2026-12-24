use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Entity, SharedString, UserShaderChain, UserShaderId, UserShaderPass,
    UserTextureId, Window, canvas, div, prelude::*, px,
};

use rox_core::settings::visuals::{self, Holder};
use rox_core::settings::{self, BackdropVisualConfig, Settings};
use rox_design::assets::icons;
use rox_design::palette;
use rox_milkdrop::library::Shuffle;
use rox_milkdrop::{Command, Engine, EngineOptions, Event, PresetLibrary, Rotation, Status};
use rox_panel_api::pace::{self, Pace};
use rox_panel_api::panel::Tone;
use rox_panel_api::panel::shader as surface;
use rox_panel_api::preset_browser::{
    PresetHost, Scan, failure_text, find_folder_by_relative, folder_label, preset_label,
    relative_to_roots,
};
use rox_panel_api::toast::Toast;
use rox_panel_kit::fade::{self, Fade};
use rox_panel_kit::grade::{self, Grade, GradeMode, Ground, GroundEase, Ramp, RampEase};
use rox_services::player::Player;

const MIN_SIDE: u32 = 128;
const MAX_SIDE: u32 = 4096;

const FADE: Duration = Duration::from_millis(700);

const WINDOW_STALE: Duration = Duration::from_secs(1);

const RESCAN_GAP: Duration = Duration::from_secs(5);

const INSTANCE: u64 = u64::MAX;

const FRAME_WGSL: &str = "
fn fs_user(uv: vec2<f32>) -> vec4<f32> {
    let weight = clamp(params.signals[0].x, 0.0, 1.0);
    if (weight <= 0.0) {
        return vec4<f32>(0.0, 0.0, 0.0, 0.0);
    }
    let frame_size = max(vec2<f32>(textureDimensions(frame)), vec2<f32>(1.0, 1.0));
    let bounds = max(params.resolution, vec2<f32>(1.0, 1.0));
    let fill = max(bounds.x / frame_size.x, bounds.y / frame_size.y);
    let covered = frame_size * fill;
    let margin = (covered - bounds) * 0.5;
    var source = clamp((uv * bounds + margin) / covered, vec2<f32>(0.0), vec2<f32>(1.0));
    // Slots 14 and 15 mirror the sample, which mirrors the frame.
    if (params.signals[3].z > 0.5) {
        source.x = 1.0 - source.x;
    }
    if (params.signals[3].w > 0.5) {
        source.y = 1.0 - source.y;
    }
    let graded = grade(textureSample(frame, samp, source).rgb);
    return vec4<f32>(graded * weight, weight);
}
";

const SLOT_FLIP_H: usize = 14;
const SLOT_FLIP_V: usize = 15;

struct Target {
    texture: UserTextureId,
    ramp: UserTextureId,
    ramp_sent: Option<Arc<Vec<u8>>>,
    width: u32,
    height: u32,
    chain: Option<UserShaderId>,
    last_seq: u64,
}

struct Pane {
    size: (u32, u32),
    at: Instant,
    fade: Fade,
    duration: Duration,
    playing: bool,
    held: bool,
    active: bool,
}

impl Pane {
    fn lit(&self, now: Instant) -> bool {
        (self.fade.to > 0.0 || self.fade.running(self.duration)) && self.fresh(now)
    }

    fn fresh(&self, now: Instant) -> bool {
        now.duration_since(self.at) < WINDOW_STALE
    }
}

#[derive(Default)]
struct Visual {
    engine: Option<Engine>,
    driving: Option<gpui::EntityId>,
    panes: HashMap<u64, Pane>,
    targets: HashMap<u64, Target>,
    size: Option<(u32, u32)>,
    pending: Option<(u32, u32)>,
    parked: bool,
    error: Option<String>,
    library: Option<PresetLibrary>,
    scanning: bool,
    scan_again: bool,
    scan_gen: u64,
    scanned_at: Option<Instant>,
    asked: Option<PathBuf>,
    failed: Option<(PathBuf, String)>,
    playing: HashMap<gpui::EntityId, bool>,
    current: Option<PathBuf>,
    applied: Option<Applied>,
    folders: Option<Vec<PathBuf>>,
    folder_options: Option<Arc<Vec<(String, SharedString)>>>,
    ramp: RampEase,
    ramp_at: Option<Instant>,
    texels: Option<(Ramp, Arc<Vec<u8>>)>,
    ground: GroundEase,
    ground_at: Option<Instant>,
}

#[derive(Clone, Debug, PartialEq)]
struct Applied {
    favorites_only: bool,
    lists_gen: u64,
    locked: bool,
    duration_secs: f64,
    fps: u32,
    beat_sensitivity: f32,
    hard_cuts: bool,
    rotation_folder: Option<String>,
}

impl Applied {
    fn of(config: &BackdropVisualConfig) -> Applied {
        Applied {
            favorites_only: config.favorites_only,
            lists_gen: settings::milkdrop_gen(),
            locked: config.locked,
            duration_secs: config.duration_secs,
            fps: fps(config),
            beat_sensitivity: config.beat_sensitivity,
            hard_cuts: config.hard_cuts,
            rotation_folder: config.rotation_folder.clone(),
        }
    }
}

/// The backdrop's own rate, or a lower one the application's limits hold it to.
fn fps(config: &BackdropVisualConfig) -> u32 {
    pace::fps(Some(config.fps)).unwrap_or(config.fps)
}

thread_local! {
    /// One per window: each paints the backdrop on frames of its own.
    static PACES: std::cell::RefCell<HashMap<u64, Pace>> = std::cell::RefCell::new(HashMap::new());
}

fn rotation(visual: &mut Visual, config: &BackdropVisualConfig) -> Rotation {
    if config.favorites_only {
        return Rotation::Set(settings::milkdrop_favorites());
    }
    match rotation_dir(visual, config) {
        Some(folder) => Rotation::Folder(folder),
        None => Rotation::All,
    }
}

fn rotation_dir(visual: &mut Visual, config: &BackdropVisualConfig) -> Option<PathBuf> {
    let relative = config.rotation_folder.as_deref()?;
    let roots = library(visual).roots().to_vec();
    find_folder_by_relative(folders(visual), &roots, relative)
}

fn folders(visual: &mut Visual) -> &Vec<PathBuf> {
    if visual.folders.is_none() {
        visual.folders = Some(library(visual).folders());
    }
    visual.folders.as_ref().expect("just listed")
}

fn library(visual: &Visual) -> &PresetLibrary {
    static NONE: LazyLock<PresetLibrary> = LazyLock::new(PresetLibrary::default);

    visual.library.as_ref().unwrap_or(&NONE)
}

fn set_library(visual: &mut Visual, library: PresetLibrary) {
    visual.library = Some(library);
    visual.folders = None;
    visual.folder_options = None;
}

pub(crate) fn rotation_folders(cx: &mut App) -> Arc<Vec<(String, SharedString)>> {
    let mut guard = visual();
    let visual = guard.as_mut().expect("initialised on first lock");
    if let Some(options) = visual.folder_options.clone() {
        return options;
    }
    if visual.library.is_none() {
        first_scan(visual, cx);
        return Arc::new(Vec::new());
    }

    let roots = library(visual).roots().to_vec();
    let options: Vec<(String, SharedString)> = folders(visual)
        .iter()
        .filter_map(|folder| {
            let key = relative_to_roots(folder, &roots)?;
            Some((key, SharedString::from(folder_label(folder, &roots))))
        })
        .collect();
    let options = Arc::new(options);
    visual.folder_options = Some(options.clone());
    options
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BackdropRotation {
    All,
    Favorites,
    Folder(String),
}

impl BackdropRotation {
    pub(crate) fn of(config: &BackdropVisualConfig) -> BackdropRotation {
        if config.favorites_only {
            return BackdropRotation::Favorites;
        }
        match config.rotation_folder.clone() {
            Some(folder) => BackdropRotation::Folder(folder),
            None => BackdropRotation::All,
        }
    }

    pub(crate) fn apply(self, config: &mut BackdropVisualConfig) {
        match self {
            BackdropRotation::All => {
                config.favorites_only = false;
                config.rotation_folder = None;
            }
            BackdropRotation::Favorites => config.favorites_only = true,
            BackdropRotation::Folder(folder) => {
                config.favorites_only = false;
                config.rotation_folder = Some(folder);
            }
        }
    }
}

struct ScanJob {
    roots: Vec<PathBuf>,
    textures: Option<PathBuf>,
    favorites: Vec<PathBuf>,
}

impl ScanJob {
    fn read() -> ScanJob {
        let textures = settings::milkdrop_dir().join("textures");

        ScanJob {
            roots: settings::milkdrop_scan_roots(),
            textures: textures.is_dir().then_some(textures),
            favorites: settings::milkdrop_favorites(),
        }
    }

    fn run(self) -> PresetLibrary {
        let mut library = PresetLibrary::scan(&self.roots, self.textures);
        library.extend(&self.favorites);
        library
    }
}

fn first_scan(visual: &mut Visual, cx: &mut App) {
    if visual.library.is_none() && !visual.scanning {
        request_scan(visual, cx);
    }
}

fn request_scan(visual: &mut Visual, cx: &mut App) {
    if visual.scanning {
        visual.scan_again = true;
        return;
    }
    visual.scanning = true;
    visual.scanned_at = Some(Instant::now());

    let job = ScanJob::read();
    cx.spawn(async move |cx| {
        let scanned = cx
            .background_executor()
            .spawn(async move { job.run() })
            .await;
        cx.update(|cx| landed(scanned, cx)).ok();
    })
    .detach();
}

fn landed(scanned: PresetLibrary, cx: &mut App) {
    let mut guard = visual();
    let visual = guard.as_mut().expect("initialised on first lock");
    visual.scanning = false;

    if adopt(visual, scanned) {
        visual.scan_gen += 1;
        log::info!(
            "milkdrop backdrop: {} presets in the scan folders",
            library(visual).presets().len()
        );
        let rotation = rotation(visual, &settings::backdrop_visual());
        if let (Some(engine), Some(library)) = (visual.engine.as_ref(), visual.library.clone()) {
            engine.send(Command::SetLibrary { library, rotation });
        }
    }
    if std::mem::take(&mut visual.scan_again) {
        request_scan(visual, cx);
    }

    drop(guard);
    wake(cx);
}

impl Visual {
    fn forget_closed(&mut self, live: &[u64]) {
        self.panes.retain(|id, _| live.contains(id));
        self.targets.retain(|id, _| live.contains(id));
    }

    fn any_lit(&self, now: Instant) -> bool {
        self.panes.values().any(|pane| pane.lit(now))
    }

    fn any_playing(&self, now: Instant) -> bool {
        self.panes
            .values()
            .any(|pane| pane.playing && pane.fresh(now))
    }

    fn wanted_size(&self, now: Instant) -> Option<(u32, u32)> {
        let mut side: Option<(u32, u32)> = None;
        for pane in self.panes.values().filter(|pane| pane.lit(now)) {
            side = Some(match side {
                Some((w, h)) => (w.max(pane.size.0), h.max(pane.size.1)),
                None => pane.size,
            });
        }
        side
    }
}

static VISUAL: Mutex<Option<Visual>> = Mutex::new(None);

fn visual() -> MutexGuard<'static, Option<Visual>> {
    let mut guard = VISUAL.lock().unwrap();
    if guard.is_none() {
        *guard = Some(Visual::default());
    }
    guard
}

static QUITTING: AtomicBool = AtomicBool::new(false);

/// Without this the worker keeps issuing GL calls while glibc runs Mesa's exit handlers.
pub(crate) fn take_engine() -> Option<Engine> {
    QUITTING.store(true, Ordering::Relaxed);
    let mut guard = VISUAL.lock().ok()?;
    let visual = guard.as_mut()?;
    visual.parked = true;
    visual.engine.take()
}

pub(crate) fn enabled() -> bool {
    settings::backdrop_visual().enabled
}

pub(crate) fn error() -> Option<String> {
    let mut guard = visual();
    let visual = guard.as_mut()?;
    if let Some(error) = visual.error.clone() {
        return Some(error);
    }
    match visual.engine.as_ref().map(Engine::status) {
        Some(Status::Failed(message)) => Some(message),
        _ => None,
    }
}

pub(crate) fn current_preset() -> Option<PathBuf> {
    visual().as_ref().and_then(|visual| visual.current.clone())
}

pub(crate) fn set_locked(on: bool, cx: &mut App) {
    let mut config = settings::backdrop_visual();
    config.locked = on;
    config.preset = if on { current_preset() } else { None };

    switch(config, cx);
}

pub(crate) fn switch(config: BackdropVisualConfig, cx: &mut App) {
    let was = settings::backdrop_visual();
    settings::note_backdrop_visual(config.clone());
    Settings::update(move |s| persist(s, &was, &config));
    wake(cx);
}

/// Saves what changed from `was`, so a hand edit to the rest stands.
pub(crate) fn persist(s: &mut Settings, was: &BackdropVisualConfig, config: &BackdropVisualConfig) {
    let milkdrop = &mut s.look.bundle.appearance.milkdrop;
    settings::lay_changes(milkdrop, &was.look(), &config.look());
    settings::lay_changes(&mut s.backdrop_visual, was, config);
}

pub(crate) fn presets() -> Vec<PathBuf> {
    let mut guard = visual();
    let visual = guard.as_mut().expect("initialised on first lock");
    library(visual).presets().to_vec()
}

pub(crate) fn rescan(cx: &mut App) {
    let mut guard = visual();
    let visual = guard.as_mut().expect("initialised on first lock");
    request_scan(visual, cx);
}

pub(crate) fn scan() -> Scan {
    let mut guard = visual();
    let visual = guard.as_mut().expect("initialised on first lock");

    Scan {
        generation: visual.scan_gen,
        pending: visual.library.is_none(),
        skipped: library(visual).skipped().to_vec(),
        folders: library(visual).counted_roots(),
    }
}

pub(crate) fn folders_scan(cx: &mut App) -> Scan {
    {
        let mut guard = visual();
        let visual = guard.as_mut().expect("initialised on first lock");

        let edited = visual
            .library
            .as_ref()
            .is_some_and(|held| held.roots() != settings::milkdrop_scan_roots().as_slice());
        if (visual.library.is_none() || edited) && !visual.scanning {
            request_scan(visual, cx);
        }
    }

    scan()
}

pub(crate) fn failed() -> Option<(PathBuf, String)> {
    visual().as_ref().and_then(|visual| visual.failed.clone())
}

fn adopt(visual: &mut Visual, scanned: PresetLibrary) -> bool {
    if visual.library.as_ref() == Some(&scanned) {
        return false;
    }

    set_library(visual, scanned);
    true
}

pub(crate) struct BackdropHost;

impl PresetHost for BackdropHost {
    fn title(&self, _cx: &App) -> SharedString {
        rox_i18n::t!("milkdrop-picker-backdrop")
    }

    fn presets(&self, _cx: &mut App) -> Vec<PathBuf> {
        presets()
    }

    fn rescan(&self, cx: &mut App) {
        rescan(cx);
    }

    fn scan(&self, _cx: &App) -> Scan {
        scan()
    }

    fn current(&self, _cx: &App) -> Option<PathBuf> {
        current_preset()
    }

    fn pick(&self, path: PathBuf, cx: &mut App) {
        pick_preset(path, cx);
    }

    fn random(&self, cx: &mut App) {
        random_preset(cx);
    }
}

pub(crate) fn pick_preset(path: PathBuf, cx: &mut App) {
    let was = settings::backdrop_visual();
    let mut config = was.clone();
    config.preset = Some(path.clone());
    settings::note_backdrop_visual(config.clone());
    Settings::update(move |s| persist(s, &was, &config));
    {
        let mut guard = visual();
        if let Some(visual) = guard.as_mut() {
            visual.current = Some(path.clone());
            visual.asked = Some(path.clone());
            if let Some(engine) = visual.engine.as_ref() {
                engine.send(Command::LoadPreset { path, smooth: true });
            }
        }
    }
    wake(cx);
}

pub(crate) fn random_preset(cx: &mut App) {
    let picked = {
        let mut guard = visual();
        let visual = guard.as_mut().expect("initialised on first lock");
        let config = settings::backdrop_visual();
        first_scan(visual, cx);
        let current = visual.current.clone();
        let rotation = rotation(visual, &config);
        let library = library(visual);
        let mut indices = library.rotation_indices(&rotation);
        if indices.is_empty() {
            indices = library.rotation_indices(&Rotation::All);
        }
        let except = current
            .as_deref()
            .and_then(|path| library.index_of(path))
            .and_then(|index| indices.iter().position(|i| *i == index));
        Shuffle::new()
            .pick(indices.len(), except)
            .map(|slot| library.presets()[indices[slot]].clone())
    };
    if let Some(path) = picked {
        pick_preset(path, cx);
    }
}

pub(crate) fn note_playing(player: gpui::EntityId, playing: bool) -> bool {
    let mut guard = visual();
    let Some(visual) = guard.as_mut() else {
        return false;
    };
    visual.playing.insert(player, playing) != Some(playing)
}

pub(crate) fn wake(cx: &mut App) {
    cx.refresh_windows();
}

pub(crate) fn layer(window: &Window, allowed: bool) -> Option<AnyElement> {
    let id = window.window_handle().window_id().as_u64();
    let holding = visual()
        .as_ref()
        .is_some_and(|visual| visual.targets.contains_key(&id));
    if (!enabled() || !allowed) && !holding {
        return None;
    }
    Some(
        div()
            .absolute()
            .inset_0()
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, cx| paint(bounds, window, cx, allowed),
                )
                .size_full(),
            )
            .into_any_element(),
    )
}

fn render_size(width: f32, height: f32, scale_factor: f32, scale: f32) -> (u32, u32) {
    let side = |logical: f32| {
        let device = logical * scale_factor * scale;

        (device.round().max(0.0) as u32).clamp(MIN_SIDE, MAX_SIDE)
    };
    (side(width), side(height))
}

fn weight(strength: f32, opacity: f32) -> f32 {
    // `max` after each clamp guards NaN, which clamp passes through.
    let strength = strength.clamp(0.0, 1.0).max(0.0);
    (strength * fade::mix(opacity)).clamp(0.0, 1.0).max(0.0)
}

fn paint(bounds: gpui::Bounds<gpui::Pixels>, window: &mut Window, cx: &mut App, allowed: bool) {
    if bounds.size.width <= px(0.) || bounds.size.height <= px(0.) {
        return;
    }

    if QUITTING.load(Ordering::Relaxed) {
        return;
    }
    let config = settings::backdrop_visual();
    let id = window.window_handle().window_id().as_u64();
    let now = Instant::now();
    let mut guard = visual();
    let Some(visual) = guard.as_mut() else {
        return;
    };

    let player = surface::window_player(window, cx);
    let playing = player
        .as_ref()
        .is_some_and(|player| player.read(cx).is_playing());

    let wants = render_size(
        f32::from(bounds.size.width),
        f32::from(bounds.size.height),
        visuals::density(window.scale_factor()),
        config.scale,
    );

    let hold = !config.fade;
    let duration = settings::motion_length(if hold {
        FADE
    } else {
        Duration::from_secs_f32(
            config
                .fade_secs
                .clamp(0.0, settings::BACKDROP_VISUAL_FADE_MAX),
        )
    });
    let pane = visual.panes.entry(id).or_insert_with(|| Pane {
        size: wants,
        at: now,
        fade: Fade::settled(0.0),
        duration,
        playing: false,
        held: false,
        active: false,
    });
    pane.size = wants;
    pane.at = now;
    pane.duration = duration;
    pane.playing = playing;
    pane.held |= playing;
    let active = window.is_window_active();
    let regained = active && !pane.active;
    pane.active = active;
    let lit = config.enabled && allowed && (playing || (hold && pane.held));
    pane.fade.retarget(if lit { 1.0 } else { 0.0 }, duration);
    let opacity = pane.fade.opacity(duration);
    let running = pane.fade.running(duration);

    let due = visual
        .scanned_at
        .is_none_or(|at| at.elapsed() >= RESCAN_GAP);
    if config.enabled {
        first_scan(visual, cx);
        if regained && due && visual.library.is_some() {
            request_scan(visual, cx);
        }
    }

    if let Some(engine) = visual.engine.clone() {
        drain(visual, &engine, &config, cx);
    }

    if opacity <= 0.0 && !running {
        let live: Vec<u64> = cx
            .windows()
            .iter()
            .map(|h| h.window_id().as_u64())
            .collect();
        visual.forget_closed(&live);
        PACES.with_borrow_mut(|paces| paces.retain(|id, _| live.contains(id)));

        if !config.enabled || !allowed {
            release(visual, id, window);
        }

        if !visual.any_lit(now) {
            if !visual.parked && visual.engine.is_some() {
                visual.parked = true;
                if let Some(engine) = visual.engine.as_ref() {
                    engine.send(Command::Pause);
                }
            }
            if !config.enabled && visual.targets.is_empty() {
                visual.engine = None;
                visual.driving = None;
                visual.size = None;
                visual.pending = None;
                visual.error = None;
            }
        }
        return;
    }

    let want = visual.wanted_size(now).unwrap_or((MIN_SIDE, MIN_SIDE));
    if visual.size == Some(want) {
        visual.pending = None;
    } else if visual.size.is_none() || visual.pending == Some(want) {
        visual.pending = None;
        visual.size = Some(want);
        if let Some(engine) = visual.engine.as_ref() {
            engine.send(Command::Resize {
                width: want.0,
                height: want.1,
            });
        }
    } else {
        visual.pending = Some(want);
        window.request_animation_frame();
    }
    let Some(size) = visual.size else {
        return;
    };

    if let Some(player) = player.as_ref() {
        let swap = visual
            .driving
            .is_none_or(|driving| driving != player.entity_id() && visual.parked);

        if visual.library.is_some() && (visual.engine.is_none() || swap) {
            start(visual, player, size, cx);
        }
    }

    let awake = !hold || visual.any_playing(now);
    if awake && visual.parked {
        visual.parked = false;
        if let Some(engine) = visual.engine.as_ref() {
            engine.send(Command::Resume);
        }
    } else if !awake && !visual.parked && visual.engine.is_some() {
        visual.parked = true;
        if let Some(engine) = visual.engine.as_ref() {
            engine.send(Command::Pause);
        }
    }
    let Some(engine) = visual.engine.clone() else {
        return;
    };
    sync(visual, &engine, &config, cx);

    let fits = visual
        .targets
        .get(&id)
        .is_some_and(|target| (target.width, target.height) == size);
    if !fits {
        release(visual, id, window);
        let textures = window
            .register_dynamic_texture(size.0, size.1)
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
                visual.error = None;
                visual.targets.insert(
                    id,
                    Target {
                        texture,
                        ramp,
                        ramp_sent: None,
                        width: size.0,
                        height: size.1,
                        chain: None,
                        last_seq: 0,
                    },
                );
            }
            Err(message) => {
                visual.error = Some(message);
                return;
            }
        }
    }
    let mode = rox_panels::milkdrop::grade_mode(config.tone.colors);
    let seed = player
        .as_ref()
        .and_then(|player| palette::seed(player.entity_id()));
    let texels = step_ramp(visual, mode, seed.as_ref(), now);
    let ground = step_ground(visual, config.tone.ground, now);
    let easing = visual.ramp.easing() || visual.ground.easing();

    let Some(target) = visual.targets.get_mut(&id) else {
        return;
    };

    if let Some(texels) = texels.as_ref()
        && target
            .ramp_sent
            .as_ref()
            .is_none_or(|sent| !Arc::ptr_eq(sent, texels))
    {
        if let Err(message) = window.update_user_texture(target.ramp, texels.clone()) {
            visual.error = Some(message);
            return;
        }
        target.ramp_sent = Some(texels.clone());
    }

    if let Some(frame) = engine.frame_after(target.last_seq) {
        target.last_seq = frame.seq;
        if frame.width == target.width
            && frame.height == target.height
            && let Err(message) = window.update_user_texture(target.texture, frame.rgba8)
        {
            visual.error = Some(message);
            return;
        }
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
                visual.error = None;
            }
            Err(message) => {
                visual.error = Some(message);
                return;
            }
        }
    }
    let Some(shader) = visual.targets.get(&id).and_then(|target| target.chain) else {
        return;
    };

    let meta = surface::meta_slots(window, cx);
    let mut signals = [0.0f32; 16];
    signals[grade::SLOT_FADE] = weight(config.strength, opacity);
    signals[SLOT_FLIP_H] = if config.flip_horizontal { 1.0 } else { 0.0 };
    signals[SLOT_FLIP_V] = if config.flip_vertical { 1.0 } else { 0.0 };

    Grade::new(mode, ground, texels.is_some()).write(&mut signals);

    let still = visual.parked && !running && !easing && visual.pending.is_none();
    let moving = running || easing || visual.pending.is_some();
    if !visual.parked {
        visuals::note_drawn();
    }
    drop(guard);
    window.paint_screen_shader(bounds, shader, INSTANCE, signals, meta);
    if still {
        return;
    }

    // Only a limit from the application paces the paint, and a fade or an ease never waits.
    let paced = visuals::frame_cap(Some(config.fps))
        .filter(|cap| cap.by != Holder::Panel && !moving)
        .map(|cap| cap.fps);
    PACES.with_borrow_mut(|paces| paces.entry(id).or_default().next_frame(paced, window, cx));
}

fn release(visual: &mut Visual, id: u64, window: &mut Window) {
    if let Some(old) = visual.targets.remove(&id) {
        window.release_user_texture(old.texture);
        window.release_user_texture(old.ramp);
    }
}

/// The colour mode's ramp where its ease has got to, as texels. Built again only when it moved.
fn step_ramp(
    visual: &mut Visual,
    mode: GradeMode,
    seed: Option<&palette::Seed>,
    now: Instant,
) -> Option<Arc<Vec<u8>>> {
    let settled = palette::settled();
    visual.ramp.aim(grade::ramp::source(
        mode,
        seed,
        palette::art_theming(),
        settled.accent,
        settled.highlight,
    ));

    let elapsed = visual
        .ramp_at
        .replace(now)
        .map_or(Duration::ZERO, |at| now.saturating_duration_since(at));
    let step = if settings::reduce_motion() {
        grade::ramp::EASE
    } else {
        elapsed
    };
    let ramp = visual.ramp.step(step.as_secs_f32())?;

    if visual.texels.as_ref().is_none_or(|(held, _)| *held != ramp) {
        visual.texels = Some((ramp, Arc::new(ramp.texels())));
    }
    visual.texels.as_ref().map(|(_, texels)| texels.clone())
}

/// The ground the setting asks for, eased like the panel's.
fn step_ground(visual: &mut Visual, ground: settings::MilkdropGround, now: Instant) -> Ground {
    let target = rox_panels::milkdrop::ground_for(ground);
    visual.ground.aim(target);

    let elapsed = visual
        .ground_at
        .replace(now)
        .map_or(Duration::ZERO, |at| now.saturating_duration_since(at));
    let step = if settings::reduce_motion() {
        grade::GROUND_EASE
    } else {
        elapsed
    };
    visual.ground.step(step.as_secs_f32()).unwrap_or(target)
}

fn start(visual: &mut Visual, player: &Entity<Player>, size: (u32, u32), cx: &App) {
    let library = library(visual).clone();
    let config = settings::backdrop_visual();

    visual.engine = None;

    let preset = config.preset.clone().filter(|path| path.is_file());
    visual.asked = preset.clone();
    let engine = Engine::spawn(EngineOptions {
        feed: player.read(cx).feed(),
        library,
        preset,
        fps: fps(&config),
        width: size.0,
        height: size.1,
    });
    engine.send(Command::SetPresetDuration(config.duration_secs));
    engine.send(Command::SetBeatSensitivity(config.beat_sensitivity));
    engine.send(Command::SetHardCut(config.hard_cuts));
    engine.send(Command::SetLocked(config.locked));
    let rotation = rotation(visual, &config);
    engine.send(Command::SetRotation(rotation));
    visual.applied = Some(Applied::of(&config));
    visual.engine = Some(engine);
    visual.driving = Some(player.entity_id());
    visual.parked = false;
    visual.current = None;
    for target in visual.targets.values_mut() {
        target.last_seq = 0;
    }
}

fn sync(visual: &mut Visual, engine: &Engine, config: &BackdropVisualConfig, cx: &mut App) {
    let want = Applied::of(config);
    let Some(had) = visual.applied.clone() else {
        visual.applied = Some(want);
        return;
    };
    if had == want {
        return;
    }
    if had.locked != want.locked {
        engine.send(Command::SetLocked(want.locked));
    }
    if had.duration_secs != want.duration_secs {
        engine.send(Command::SetPresetDuration(want.duration_secs));
    }
    if had.fps != want.fps {
        engine.send(Command::SetFps(want.fps));
    }
    if had.beat_sensitivity != want.beat_sensitivity {
        engine.send(Command::SetBeatSensitivity(want.beat_sensitivity));
    }
    if had.hard_cuts != want.hard_cuts {
        engine.send(Command::SetHardCut(want.hard_cuts));
    }
    if had.lists_gen != want.lists_gen {
        let held = library(visual);
        if held.roots() != settings::milkdrop_scan_roots().as_slice() {
            request_scan(visual, cx);
        } else {
            let before = held.presets().len();
            let mut grown = held.clone();
            grown.extend(&settings::milkdrop_favorites());

            if grown.presets().len() != before {
                set_library(visual, grown.clone());
                visual.scan_gen += 1;
                let rotation = rotation(visual, config);
                engine.send(Command::SetLibrary {
                    library: grown,
                    rotation,
                });
            } else if config.favorites_only {
                let rotation = rotation(visual, config);
                engine.send(Command::SetRotation(rotation));
            }
        }
    } else if had.favorites_only != want.favorites_only
        || had.rotation_folder != want.rotation_folder
    {
        let rotation = rotation(visual, config);
        engine.send(Command::SetRotation(rotation));
    }
    visual.applied = Some(want);
}

fn drain(visual: &mut Visual, engine: &Engine, config: &BackdropVisualConfig, cx: &mut App) {
    for event in engine.take_events() {
        match event {
            Event::PresetChanged(path) => {
                if config.locked && config.preset.as_ref() != Some(&path) {
                    let mut noted = config.clone();
                    noted.preset = Some(path.clone());
                    settings::note_backdrop_visual(noted.clone());
                    let was = config.clone();
                    cx.defer(move |_| Settings::update(move |s| persist(s, &was, &noted)));
                }
                rox_panels::milkdrop::thumbnails().loaded(&path);

                if visual.asked.take_if(|asked| *asked == path).is_some() {
                    visual.failed = None;
                }
                visual.current = Some(path);
                wake(cx);
            }

            Event::PresetNote { path, kind, detail } => {
                rox_panels::milkdrop::noted(&path, kind, detail);
                wake(cx);
            }
            Event::PresetFailed { path, message } => {
                log::warn!(
                    "milkdrop backdrop preset {} failed: {message}",
                    path.display()
                );

                let showing = engine.preset();
                if config.preset.as_ref() == Some(&path) {
                    let mut noted = config.clone();
                    noted.preset = showing.clone();
                    settings::note_backdrop_visual(noted.clone());
                    let was = config.clone();
                    cx.defer(move |_| Settings::update(move |s| persist(s, &was, &noted)));
                }
                visual.current = showing;

                if visual.asked.take_if(|asked| *asked == path).is_some() {
                    let reason = failure_text(&path, &message);
                    visual.failed = Some((path.clone(), reason.clone()));
                    toast_failed(&path, reason, cx);
                }

                if !path.is_file() {
                    request_scan(visual, cx);
                }
                wake(cx);
            }
        }
    }
}

fn toast_failed(path: &Path, reason: String, cx: &mut App) {
    let name = preset_label(path);

    // Deferred: this runs inside a window's paint.
    cx.defer(move |cx| {
        let picker = crate::milkdrop_picker::window(cx);
        let Some(origin) = picker
            .or_else(|| cx.active_window())
            .or_else(|| cx.windows().first().copied())
        else {
            return;
        };

        let mut toast = Toast::new(Tone::Warn, reason)
            .title(rox_i18n::t!("milkdrop-preset-failed", name = name))
            .key("milkdrop-backdrop-failed");
        if picker.is_none() {
            toast = toast.action(rox_i18n::t!("milkdrop-choose"), icons::SEARCH, |_, cx| {
                crate::milkdrop_picker::open(Box::new(BackdropHost), cx)
            });
        }
        toast.post(origin, cx);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_render_size_clamps_both_sides() {
        assert_eq!(render_size(1920., 1080., 1.0, 0.5), (960, 540));
        assert_eq!(render_size(4., 4., 1.0, 0.5), (MIN_SIDE, MIN_SIDE));
        assert_eq!(render_size(9000., 9000., 2.0, 1.0), (MAX_SIDE, MAX_SIDE));
        assert_eq!(render_size(f32::NAN, -5., 1.0, 0.5), (MIN_SIDE, MIN_SIDE));
    }

    #[test]
    fn the_frame_pass_compiles_with_the_grade_in_scope() {
        surface::validate_frame_pass(&grade::wgsl(FRAME_WGSL), &["frame", grade::RAMP_ASSET])
            .expect("the backdrop's pass validates");
    }

    #[test]
    fn the_weight_is_the_strength_scaled_by_the_fade() {
        assert_eq!(weight(0.0, 1.0), 0.0);
        assert_eq!(weight(1.0, 1.0), 1.0);
        assert_eq!(weight(0.5, 0.0), 0.0);
        assert!(weight(0.5, 0.5) < 0.25);
        assert!(weight(f32::NAN, f32::NAN).is_finite());
    }

    fn lit_pane(size: (u32, u32), now: Instant) -> Pane {
        Pane {
            size,
            at: now,
            fade: Fade::settled(1.0),
            duration: FADE,
            playing: true,
            held: true,
            active: true,
        }
    }

    #[test]
    fn a_rescan_takes_in_a_preset_dropped_in_after_the_first_scan() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp
            .path()
            .join(format!("rox-backdrop-rescan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Pack")).unwrap();
        let roots = [dir.clone()];

        let mut visual = Visual::default();
        assert!(adopt(&mut visual, PresetLibrary::scan(&roots, None)));
        assert!(library(&visual).is_empty());
        assert!(folders(&mut visual).is_empty());

        std::fs::write(dir.join("dropped.milk"), b"").unwrap();
        std::fs::write(dir.join("Pack/nested.milk"), b"").unwrap();
        assert!(adopt(&mut visual, PresetLibrary::scan(&roots, None)));
        assert_eq!(
            library(&visual).presets(),
            &[dir.join("Pack/nested.milk"), dir.join("dropped.milk")]
        );
        assert_eq!(folders(&mut visual), &vec![dir.clone(), dir.join("Pack")]);

        assert!(!adopt(&mut visual, PresetLibrary::scan(&roots, None)));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_shared_size_is_the_per_axis_max_of_the_lit_windows() {
        let now = Instant::now();
        let mut visual = Visual::default();
        visual.panes.insert(1, lit_pane((1920, 600), now));
        visual.panes.insert(2, lit_pane((800, 1200), now));
        assert_eq!(visual.wanted_size(now), Some((1920, 1200)));
        visual.panes.get_mut(&1).expect("inserted").at = now - WINDOW_STALE * 2;
        assert_eq!(visual.wanted_size(now), Some((800, 1200)));
        visual.forget_closed(&[2]);
        assert!(!visual.panes.contains_key(&1));
        assert!(visual.panes.contains_key(&2));
    }

    #[test]
    fn a_dark_window_neither_sizes_the_render_nor_holds_the_worker_awake() {
        let now = Instant::now();
        let mut visual = Visual::default();
        visual.panes.insert(1, lit_pane((1920, 1080), now));
        visual.panes.insert(
            2,
            Pane {
                size: (3840, 2160),
                at: now,
                fade: Fade::settled(0.0),
                duration: FADE,
                playing: false,
                held: false,
                active: false,
            },
        );
        assert_eq!(visual.wanted_size(now), Some((1920, 1080)));
        assert!(visual.any_lit(now));
        visual.panes.get_mut(&1).expect("inserted").fade = Fade::settled(0.0);
        assert!(!visual.any_lit(now));
        assert_eq!(visual.wanted_size(now), None);
    }

    #[test]
    fn under_hold_the_park_waits_on_audio_rather_than_light() {
        let now = Instant::now();
        let mut visual = Visual::default();
        visual.panes.insert(1, lit_pane((1920, 1080), now));
        assert!(visual.any_playing(now));
        visual.panes.get_mut(&1).expect("inserted").playing = false;
        assert!(visual.any_lit(now));
        assert!(!visual.any_playing(now));
        visual
            .panes
            .insert(2, lit_pane((800, 600), now - WINDOW_STALE * 2));
        assert!(!visual.any_playing(now));
    }
}
