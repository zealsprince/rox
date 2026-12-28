use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, RwLock};
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, EntityId, Global, IntoElement, Pixels, Styled, UserShaderId, WeakEntity, Window,
    WindowId, canvas,
};
use serde::{Deserialize, Serialize};

use rox_design::palette::Sides;
use rox_viz::signal::{Route, SignalHub};

use crate::signal_ui::{self, RouteTargets};
use rox_services::player::Player;

use super::{AppState, PanelChrome};

mod chain;
mod cursor;
pub mod edit;
mod fault;

use chain::image_fault;
pub use chain::{
    AssetImage, AssetRef, COVER_SOURCE, ChainSpec, PassSpec, ProgramCtx, fallback_cover,
    parse_chain, register_program, resolve_assets, uses_cover, uses_mask, validate_frame_pass,
    validate_program,
};
pub use cursor::{CURSOR_FADE, CURSOR_HOLD, cursor_presence, reads_cursor, watch_cursor};
pub use fault::{ShaderError, ShaderFault};

pub const SLOTS: usize = 16;

/// Approved by exact text and copied inline when picked, so editing one, comments included,
/// unapproves every saved layout using it.
pub const PLASMA: &str = include_str!("shader/plasma.wgsl");
pub const TRAILS: &str = include_str!("shader/trails.wgsl");
pub const SHEEN: &str = include_str!("shader/sheen.wgsl");
pub const SHADOW: &str = include_str!("shader/shadow.wgsl");
pub const COVER: &str = include_str!("shader/cover.wgsl");
pub const BADGE: &str = include_str!("shader/badge.wgsl");
pub const LAMP: &str = include_str!("shader/lamp.wgsl");
pub const CUBE: &str = include_str!("shader/cube.wgsl");
pub const BLOOM: &str = include_str!("shader/bloom.wgsl");
pub const TUBE: &str = include_str!("shader/tube.wgsl");

pub struct Preset {
    pub label: &'static str,
    pub blurb: &'static str,
    pub source: &'static str,
}

pub const PRESETS: &[Preset] = &[
    Preset {
        label: "Plasma",
        blurb: "shader-blurb-plasma",
        source: PLASMA,
    },
    Preset {
        label: "Trails",
        blurb: "shader-blurb-trails",
        source: TRAILS,
    },
    Preset {
        label: "Sheen",
        blurb: "shader-blurb-sheen",
        source: SHEEN,
    },
    Preset {
        label: "Shadow",
        blurb: "shader-blurb-shadow",
        source: SHADOW,
    },
    Preset {
        label: "Cover",
        blurb: "shader-blurb-cover",
        source: COVER,
    },
    Preset {
        label: "Badge",
        blurb: "shader-blurb-badge",
        source: BADGE,
    },
    Preset {
        label: "Lamp",
        blurb: "shader-blurb-lamp",
        source: LAMP,
    },
    Preset {
        label: "Cube",
        blurb: "shader-blurb-cube",
        source: CUBE,
    },
    Preset {
        label: "Bloom",
        blurb: "shader-blurb-bloom",
        source: BLOOM,
    },
    Preset {
        label: "Tube",
        blurb: "shader-blurb-tube",
        source: TUBE,
    },
];

pub const RELOAD_EVERY: Duration = Duration::from_millis(500);

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelShader {
    pub enabled: bool,
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub path: Option<PathBuf>,
    pub routes: Vec<Route>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub manual: Vec<(u8, f32)>,
    pub run_when_idle: bool,
}

impl Default for PanelShader {
    fn default() -> Self {
        PanelShader {
            enabled: true,
            source: String::new(),
            name: None,
            path: None,
            routes: Vec::new(),
            manual: Vec::new(),
            run_when_idle: false,
        }
    }
}

impl PanelShader {
    pub fn runnable(&self) -> bool {
        self.enabled && (self.name.is_some() || !self.source.trim().is_empty())
    }
}

/// Never fall through to the inline copy: stale text running under the name is worse than a blank
/// panel. Not per frame: it takes a lock and copies a page of text.
pub fn resolve_source(name: Option<&str>, inline: &str) -> Option<String> {
    match name {
        Some(name) => rox_core::settings::shader_pool_get(name).map(|shader| shader.source),
        None => (!inline.trim().is_empty()).then(|| inline.to_string()),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    Empty,
    Named { name: String, missing: bool },
    File(PathBuf),
    Example(usize),
    Custom,
}

pub fn pick(name: Option<&str>, path: Option<&Path>, resolved: Option<&str>) -> Pick {
    if let Some(name) = name {
        return Pick::Named {
            name: name.to_string(),
            missing: resolved.is_none(),
        };
    }
    let source = resolved.unwrap_or_default().trim();
    if source.is_empty() {
        return Pick::Empty;
    }
    if let Some(path) = path {
        return Pick::File(path.to_path_buf());
    }
    match PRESETS
        .iter()
        .position(|preset| preset.source.trim() == source)
    {
        Some(index) => Pick::Example(index),
        None => Pick::Custom,
    }
}

pub fn pick_label(pick: &Pick) -> String {
    match pick {
        Pick::Empty => rox_i18n::t!("shader-pick-none").to_string(),
        Pick::Named {
            name,
            missing: true,
        } => rox_i18n::t!("shader-pick-missing", name = name.clone()).to_string(),
        Pick::Named { name, .. } => name.clone(),
        Pick::File(path) => path
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_string())
            .filter(|stem| !stem.is_empty())
            .unwrap_or_else(|| path.display().to_string()),
        Pick::Example(index) => PRESETS
            .get(*index)
            .map(|preset| preset.label.to_string())
            .unwrap_or_else(|| rox_i18n::t!("shader-pick-custom").to_string()),
        Pick::Custom => rox_i18n::t!("shader-pick-custom").to_string(),
    }
}

pub fn pick_blurb(index: usize) -> gpui::SharedString {
    PRESETS
        .get(index)
        .map(|preset| rox_i18n::t!(preset.blurb))
        .unwrap_or_default()
}

/// Hex SHA-256 of the trimmed text, so an editor's trailing newline isn't a different program.
pub fn fingerprint(source: &str) -> String {
    use sha2::{Digest as _, Sha256};

    let mut hasher = Sha256::new();
    hasher.update(source.trim().as_bytes());
    format!("{:x}", hasher.finalize())
}

pub fn builtin(source: &str) -> bool {
    let source = source.trim();
    PRESETS.iter().any(|preset| preset.source.trim() == source)
}

/// Layouts and bundles carry WGSL, so applying someone's look runs their code. Nothing registers
/// until its hash is in the machine-local approved list, which only a user action writes.
pub fn approved(source: &str) -> bool {
    source.trim().is_empty()
        || builtin(source)
        || rox_core::settings::shader_approved(&fingerprint(source))
}

/// Only call where the user put the source there. Never from the layout apply or restore side.
pub fn approve(source: &str) {
    if source.trim().is_empty() || builtin(source) {
        return;
    }
    rox_core::settings::approve_shader(&fingerprint(source));
}

const EJECT_VARIANTS: u32 = 99;

pub fn live_workspace() -> String {
    rox_core::settings::Settings::load().look.bundle.name
}

pub fn eject(name: &str, source: &str) -> std::io::Result<PathBuf> {
    eject_in(
        &rox_core::settings::shaders_dir(),
        &live_workspace(),
        name,
        source,
    )
}

pub fn eject_in(
    root: &Path,
    workspace: &str,
    name: &str,
    source: &str,
) -> std::io::Result<PathBuf> {
    let print = fingerprint(source);
    for variant in 1..=EJECT_VARIANTS {
        let stem = if variant == 1 {
            name.to_string()
        } else {
            format!("{name}-{variant}")
        };
        let path = rox_core::settings::shader_eject_path_in(root, workspace, &stem);

        if std::fs::read_to_string(&path).is_ok_and(|text| fingerprint(&text) != print) {
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, source)?;
        return Ok(path);
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        rox_i18n::t!(
            "shader-eject-name-taken",
            name = name.to_string(),
            count = EJECT_VARIANTS as u64
        )
        .to_string(),
    ))
}

pub fn eject_pool_entry(name: &str) -> std::io::Result<PathBuf> {
    let Some(entry) = rox_core::settings::shader_pool_get(name) else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            rox_i18n::t!("shader-eject-not-in-pool", name = name.to_string()).to_string(),
        ));
    };
    let path = eject_in(
        &rox_core::settings::shaders_dir(),
        &live_workspace(),
        name,
        &entry.source,
    )?;
    let mut pool = rox_core::settings::shader_pool();
    if let Some(entry) = pool.iter_mut().find(|entry| entry.name == name) {
        entry.path = Some(path.clone());
    }
    rox_core::settings::set_shader_pool(pool);
    Ok(path)
}

pub fn eject_name(label: &str, source: &str) -> String {
    let label = label.trim();
    if label.is_empty() {
        format!("shader-{}", &fingerprint(source)[..8])
    } else {
        label.to_string()
    }
}

/// Never keep a replaced entry's old bookmark: the pool watch would pull the old shader back.
pub fn save_to_pool(name: &str, source: &str, path: Option<PathBuf>) -> bool {
    approve(source);
    let captured = sibling_assets(source, path.as_deref());
    let mut pool = rox_core::settings::shader_pool();
    let replaced = match pool.iter_mut().find(|entry| entry.name == name) {
        Some(entry) => {
            entry.source = source.to_string();
            entry.path = path;

            for asset in captured {
                match entry.assets.iter_mut().find(|held| held.file == asset.file) {
                    Some(held) => *held = asset,
                    None => entry.assets.push(asset),
                }
            }
            true
        }
        None => {
            pool.push(rox_core::settings::NamedShader {
                name: name.to_string(),
                source: source.to_string(),
                path,
                assets: captured,
            });
            false
        }
    };
    rox_core::settings::set_shader_pool(pool);
    replaced
}

fn sibling_assets(source: &str, path: Option<&Path>) -> Vec<rox_core::settings::ShaderAsset> {
    let Some(dir) = path.and_then(Path::parent) else {
        return Vec::new();
    };
    let Ok(spec) = parse_chain(source) else {
        return Vec::new();
    };

    spec.assets
        .iter()
        .filter(|asset| !asset.is_cover())
        .filter_map(|asset| {
            let beside = dir.join(&asset.file);
            if !beside.is_file() {
                return None;
            }

            match rox_core::settings::assets::import(&beside) {
                Ok(stored) => Some(rox_core::settings::ShaderAsset {
                    file: asset.file.clone(),
                    asset: stored.id,
                    data: String::new(),
                }),
                Err(e) => {
                    log::warn!("shader pool: importing {}: {e}", beside.display());
                    None
                }
            }
        })
        .collect()
}

/// One for the app: a per-panel watch races itself writing back. `try_lock`: paint calls it.
static POOL_WATCH: LazyLock<Mutex<PoolWatch>> = LazyLock::new(|| Mutex::new(PoolWatch::default()));

#[derive(Default)]
struct PoolWatch {
    checked: Option<Instant>,
    stamps: HashMap<String, (u64, i64)>,
    assets: HashMap<String, (u64, i64)>,
}

pub fn poll_pool() {
    let Ok(mut watch) = POOL_WATCH.try_lock() else {
        return;
    };
    let now = Instant::now();
    if watch
        .checked
        .is_some_and(|last| now.duration_since(last) < RELOAD_EVERY)
    {
        return;
    }
    watch.checked = Some(now);

    let moved = assets_moved(
        &mut watch.assets,
        &rox_core::settings::assets::dir(),
        &rox_core::settings::assets::all(),
    );
    let mut pool = rox_core::settings::shader_pool();
    let fresh = pool_reload(&mut watch.stamps, &mut pool);

    drop(watch);

    // The table takes the edited file's new hash, or the next save would refuse it.
    if !moved.is_empty() && !rox_core::settings::assets::refresh(&moved) {
        rox_core::settings::assets::note_changed();
    }
    if fresh.is_empty() {
        return;
    }
    for source in &fresh {
        approve(source);
    }
    rox_core::settings::set_shader_pool(pool);
}

fn pool_reload(
    stamps: &mut HashMap<String, (u64, i64)>,
    pool: &mut [rox_core::settings::NamedShader],
) -> Vec<String> {
    let mut fresh = Vec::new();
    for entry in pool.iter_mut() {
        let Some(path) = entry.path.clone() else {
            continue;
        };

        let Some(stamp) = rox_core::settings::file_stamp(&path) else {
            continue;
        };
        if stamps.insert(entry.name.clone(), stamp) == Some(stamp) {
            continue;
        }
        if let Ok(text) = std::fs::read_to_string(&path)
            && text.trim() != entry.source.trim()
        {
            entry.source = text.clone();
            fresh.push(text);
        }
    }

    stamps.retain(|name, _| pool.iter().any(|entry| entry.name == *name));
    fresh
}

fn assets_moved(
    stamps: &mut HashMap<String, (u64, i64)>,
    dir: &Path,
    table: &[rox_core::settings::Asset],
) -> Vec<String> {
    let mut moved = Vec::new();

    for asset in table {
        let stamp = rox_core::settings::file_stamp(&dir.join(&asset.file));
        let seen = match stamp {
            Some(stamp) => stamps.insert(asset.file.clone(), stamp),
            None => stamps.remove(&asset.file),
        };

        let changed = match seen {
            Some(_) => seen != stamp,
            None => stamp.is_some_and(|(size, _)| size != asset.bytes),
        };
        if changed {
            moved.push(asset.file.clone());
        }
    }

    stamps.retain(|file, _| table.iter().any(|asset| asset.file == *file));

    moved
}

#[derive(Default)]
pub struct SourceWatch {
    stamp: Option<(u64, i64)>,
    seeded: bool,
    checked: Option<Instant>,
}

impl SourceWatch {
    pub fn seeded(path: Option<&Path>) -> SourceWatch {
        SourceWatch {
            stamp: path.and_then(rox_core::settings::file_stamp),
            seeded: path.is_some(),
            checked: Some(Instant::now()),
        }
    }

    pub fn poll(&mut self, path: &Path) -> Option<String> {
        let now = Instant::now();
        if self
            .checked
            .is_some_and(|last| now.duration_since(last) < RELOAD_EVERY)
        {
            return None;
        }
        self.checked = Some(now);
        let stamp = rox_core::settings::file_stamp(path)?;
        if self.seeded && self.stamp == Some(stamp) {
            return None;
        }
        self.seeded = true;
        self.stamp = Some(stamp);
        std::fs::read_to_string(path).ok()
    }
}

pub fn slot_target(slot: usize) -> String {
    format!("slot{slot}")
}

pub fn target_slot(id: &str) -> Option<usize> {
    let slot: usize = id.strip_prefix("slot")?.parse().ok()?;
    (slot < SLOTS).then_some(slot)
}

pub fn overlay(source: &str) -> bool {
    source
        .lines()
        .any(|line| chain::directive(line, "@overlay").is_some())
}

pub fn slot_labels(source: &str) -> Vec<Option<String>> {
    let mut labels = vec![None; SLOTS];
    for line in source.lines() {
        let Some(rest) = line.trim_start().strip_prefix("//") else {
            continue;
        };
        let Some(rest) = rest.trim_start().strip_prefix("@slot") else {
            continue;
        };
        let Some((index, name)) = rest.trim_start().split_once(':') else {
            continue;
        };
        let (Ok(index), name) = (index.trim().parse::<usize>(), name.trim()) else {
            continue;
        };
        if index < SLOTS && !name.is_empty() {
            labels[index] = Some(name.to_string());
        }
    }
    labels
}

pub fn slot_label(labels: &[Option<String>], slot: usize) -> String {
    match labels.get(slot).and_then(|name| name.clone()) {
        Some(name) => name,
        None => format!("slot {slot}"),
    }
}

pub struct SlotTargets {
    pub slots: [f32; SLOTS],
    labels: Vec<Option<String>>,
    routed: [bool; SLOTS],
}

impl Default for SlotTargets {
    fn default() -> Self {
        SlotTargets {
            slots: [0.0; SLOTS],
            labels: vec![None; SLOTS],
            routed: [false; SLOTS],
        }
    }
}

impl SlotTargets {
    pub fn labelled(source: &str) -> Self {
        SlotTargets {
            labels: slot_labels(source),
            ..SlotTargets::default()
        }
    }
}

pub fn slot_accessor(slot: usize) -> String {
    let lane = ["x", "y", "z", "w"][slot % 4];
    format!("params.signals[{}].{lane}", slot / 4)
}

pub fn manual_value(manual: &[(u8, f32)], slot: usize) -> Option<f32> {
    manual
        .iter()
        .find(|(at, _)| *at as usize == slot)
        .map(|(_, value)| *value)
}

pub fn set_manual_value(manual: &mut Vec<(u8, f32)>, slot: usize, value: f32) {
    let value = value.clamp(0.0, 1.0);
    match manual.iter_mut().find(|(at, _)| *at as usize == slot) {
        Some(entry) => entry.1 = value,
        None => manual.push((slot as u8, value)),
    }
}

pub fn seed_manual(targets: &mut SlotTargets, manual: &[(u8, f32)]) {
    for (slot, value) in manual {
        if let Some(entry) = targets.slots.get_mut(*slot as usize) {
            *entry = value.clamp(0.0, 1.0);
        }
    }
}

impl RouteTargets for SlotTargets {
    fn targets(&self) -> Vec<(String, String)> {
        (0..SLOTS)
            .map(|slot| (slot_target(slot), slot_label(&self.labels, slot)))
            .collect()
    }

    fn apply(&mut self, id: &str, value: f32) {
        let Some(slot) = target_slot(id) else {
            return;
        };

        let value = value.max(0.0);
        if self.routed[slot] {
            self.slots[slot] += value;
        } else {
            self.slots[slot] = value;
            self.routed[slot] = true;
        }
    }
}

#[derive(Default)]
struct ShaderFeeds(HashMap<WindowId, Feed>);

impl Global for ShaderFeeds {}

struct Feed {
    hub: Arc<SignalHub>,
    player: WeakEntity<Player>,
}

/// Prune on window liveness, not the player's: a closed popout's player is its parent's.
pub fn note_window(window: &Window, state: &AppState, cx: &mut App) {
    let id = window.window_handle().window_id();
    let live: HashSet<WindowId> = cx.windows().iter().map(|h| h.window_id()).collect();
    let feeds = cx.default_global::<ShaderFeeds>();
    feeds
        .0
        .retain(|window, feed| live.contains(window) && feed.player.upgrade().is_some());
    COVERS
        .write()
        .unwrap()
        .retain(|window, _| live.iter().any(|id| id.as_u64() == *window));
    feeds.0.insert(
        id,
        Feed {
            hub: state.signals.clone(),
            player: state.player.downgrade(),
        },
    );
}

struct CoverFeed {
    path: Option<PathBuf>,
    rev: u64,
    image: Option<Arc<AssetImage>>,
}

static COVERS: LazyLock<RwLock<HashMap<u64, CoverFeed>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

/// Registered textures live until the window closes (the patch never evicts), so each album costs 1
/// MB here instead of 16.
const COVER_EDGE: u32 = 512;

pub fn note_cover(window: u64, path: Option<&Path>) -> u64 {
    {
        let covers = COVERS.read().unwrap();
        if let Some(feed) = covers.get(&window) {
            if feed.path.as_deref() == path {
                return feed.rev;
            }
        } else if path.is_none() {
            return 0;
        }
    }

    let image = path.and_then(load_cover).map(Arc::new);
    let mut covers = COVERS.write().unwrap();
    let feed = covers.entry(window).or_insert(CoverFeed {
        path: None,
        rev: 0,
        image: None,
    });
    if feed.path.as_deref() != path {
        feed.path = path.map(Path::to_path_buf);
        feed.image = image;
        feed.rev += 1;
    }
    feed.rev
}

pub fn poll_cover(window: &Window, cx: &App) -> u64 {
    let id = window.window_handle().window_id().as_u64();
    let Some((_, player)) = window_feed(window, cx) else {
        return COVERS.read().unwrap().get(&id).map_or(0, |feed| feed.rev);
    };
    let path = player
        .read(cx)
        .now_playing()
        .and_then(|now| now.path().map(|path| path.to_path_buf()));
    note_cover(id, path.as_deref())
}

pub fn adopt_cover(from: u64, to: u64) {
    let mut covers = COVERS.write().unwrap();
    let Some(source) = covers
        .get(&from)
        .map(|feed| (feed.path.clone(), feed.image.clone()))
    else {
        return;
    };
    let feed = covers.entry(to).or_insert(CoverFeed {
        path: None,
        rev: 0,
        image: None,
    });
    if feed.path != source.0 {
        (feed.path, feed.image) = source;
        feed.rev += 1;
    }
}

pub(crate) fn window_cover(window: u64) -> Option<Arc<AssetImage>> {
    COVERS.read().unwrap().get(&window)?.image.clone()
}

fn load_cover(path: &Path) -> Option<AssetImage> {
    let (bytes, _mime) = rox_library::art::cover_art_of(path, rox_library::art::ArtKind::Front)?;
    let image = image::load_from_memory(&bytes).ok()?;
    let image = if image.width().max(image.height()) > COVER_EDGE {
        image.resize(
            COVER_EDGE,
            COVER_EDGE,
            image::imageops::FilterType::Triangle,
        )
    } else {
        image
    };
    let image = image.to_rgba8();
    Some(AssetImage {
        width: image.width(),
        height: image.height(),
        rgba8: image.into_raw(),
    })
}

/// What gpui returns with no shader pipeline: a Mac build without `macos-blade`, or DirectX below
/// shader model 5.0.
const NO_PIPELINE: &str = "unsupported";

pub fn unsupported(error: &str) -> bool {
    error == NO_PIPELINE || error.ends_with(&format!(": {NO_PIPELINE}"))
}

pub fn no_pipeline_note() -> gpui::SharedString {
    rox_i18n::t!("shader-no-pipeline-note")
}

pub fn no_pipeline_title() -> gpui::SharedString {
    rox_i18n::t!("shader-no-pipeline-title")
}

type Errors = LazyLock<RwLock<HashMap<EntityId, ShaderError>>>;

/// Every paint of a shader that doesn't register writes this one, so a failed file action has its
/// own beside it.
static ERRORS: Errors = LazyLock::new(|| RwLock::new(HashMap::new()));

static ACTIONS: Errors = LazyLock::new(|| RwLock::new(HashMap::new()));

fn note(errors: &Errors, panel: EntityId, error: Option<ShaderError>) {
    let mut errors = errors.write().unwrap();
    match error {
        Some(error) => {
            errors.insert(panel, error);
        }

        None => {
            errors.remove(&panel);
        }
    }
}

/// What the last paint ran into.
pub fn error(panel: EntityId) -> Option<ShaderError> {
    ERRORS.read().unwrap().get(&panel).cloned()
}

fn note_error(panel: EntityId, message: Option<String>) {
    note(&ERRORS, panel, message.map(ShaderError::Program));
}

/// A failed file action on a panel's shader. It stands until the next one, or until the shader
/// changes.
pub fn action_error(panel: EntityId) -> Option<ShaderError> {
    ACTIONS.read().unwrap().get(&panel).cloned()
}

pub fn note_action(panel: EntityId, failed: Option<ShaderError>) {
    note(&ACTIONS, panel, failed);
}

/// For an edit: neither error is about the shader that runs next.
pub fn clear_errors(panel: EntityId) {
    note(&ERRORS, panel, None);
    note(&ACTIONS, panel, None);
}

/// gpui caches successes but re-runs naga on every rejection, and the wrapper registers from paint.
static FAILED: LazyLock<RwLock<HashMap<(u64, u64), String>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

fn source_hash(source: &str) -> u64 {
    use std::hash::{Hash as _, Hasher as _};

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    source.hash(&mut hasher);
    hasher.finish()
}

fn program_key(window: u64, source: &str, ctx: &ProgramCtx, cover: u64) -> (u64, u64) {
    use std::hash::{Hash as _, Hasher as _};

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    source.hash(&mut hasher);
    ctx.name.hash(&mut hasher);
    ctx.path.hash(&mut hasher);
    rox_core::settings::shader_pool_rev().hash(&mut hasher);
    rox_core::settings::assets::rev().hash(&mut hasher);
    cover.hash(&mut hasher);
    (window, hasher.finish())
}

/// Keyed by window too: a popped-out panel draws in two, and a `UserShaderId` is per window.
struct Live {
    config: u64,
    watch: SourceWatch,
    hot: Option<String>,
    good: Option<(u64, UserShaderId)>,
    touched: Instant,
}

static LIVE: LazyLock<RwLock<HashMap<(u64, EntityId), Live>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

static CONTENT: LazyLock<RwLock<HashMap<EntityId, f32>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

pub fn note_content_shape(panel: EntityId, shape: f32) {
    CONTENT.write().unwrap().insert(panel, shape);
}

pub fn forget_content_shape(panel: EntityId) {
    CONTENT.write().unwrap().remove(&panel);
}

fn content_shape(panel: EntityId) -> f32 {
    CONTENT.read().unwrap().get(&panel).copied().unwrap_or(0.0)
}

const LIVE_TTL: Duration = Duration::from_secs(300);

pub fn hot_source(panel: EntityId) -> Option<String> {
    LIVE.read()
        .unwrap()
        .iter()
        .find(|((_, id), live)| *id == panel && live.hot.is_some())
        .and_then(|(_, live)| live.hot.clone())
}

thread_local! {
    static PACES: std::cell::RefCell<HashMap<EntityId, crate::pace::Pace>> =
        std::cell::RefCell::new(HashMap::new());

    /// Outermost panel first.
    static WAITING: std::cell::RefCell<Vec<Waiting>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// A panel being painted, and its surface until that's painted too.
struct Waiting {
    panel: EntityId,
    bounds: Bounds<Pixels>,
    surface: Option<PanelSurface>,
}

/// Paints a panel's body and its surface. The surface goes last, unless the body has a
/// `surface_here`.
pub fn paint_with_surface(
    surface: PanelSurface,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
    body: impl FnOnce(&mut Window, &mut App),
) {
    let panel = window.current_view();
    WAITING.with_borrow_mut(|all| {
        all.push(Waiting {
            panel,
            bounds,
            surface: Some(surface),
        })
    });
    body(window, cx);

    let left = WAITING.with_borrow_mut(|all| all.pop());
    if let Some(surface) = left.and_then(|waiting| waiting.surface) {
        surface.paint(bounds, window, cx);
    }
}

/// Where a panel's own surface shader runs. What the panel paints after this stays out of the
/// shader, so buttons over a picture stay readable.
pub fn surface_here() -> impl IntoElement {
    canvas(
        |_, _, _| {},
        |_, _, window, cx| {
            // A panel inside another one must not take the outer panel's surface.
            let view = window.current_view();
            let taken = WAITING.with_borrow_mut(|all| {
                let waiting = all.last_mut().filter(|waiting| waiting.panel == view)?;

                waiting
                    .surface
                    .take()
                    .map(|surface| (waiting.bounds, surface))
            });

            if let Some((bounds, surface)) = taken {
                surface.paint(bounds, window, cx);
            }
        },
    )
    .absolute()
    .size_0()
}

pub struct PanelSurface {
    source: String,
    name: Option<String>,
    path: Option<PathBuf>,
    routes: Vec<Route>,
    manual: Vec<(u8, f32)>,
    run_when_idle: bool,
    inset: Sides,
    wants_mask: bool,
}

impl PanelSurface {
    /// Pool names resolve here, so the pool's copy goes through the same approval gate as inline
    /// text.
    pub fn build(chrome: &PanelChrome, margin: Sides) -> Option<PanelSurface> {
        let shader = chrome.shader.as_ref().filter(|s| s.runnable())?;
        let source = resolve_source(shader.name.as_deref(), &shader.source)?;
        if !approved(&source) {
            return None;
        }
        let wants_mask = uses_mask(&source);
        Some(PanelSurface {
            wants_mask,
            source,
            name: shader.name.clone(),
            // Never watch the panel's bookmark on a named surface: it points at pre-name inline
            // text.
            path: shader.name.is_none().then(|| shader.path.clone()).flatten(),
            routes: shader.routes.clone(),
            manual: shader.manual.clone(),
            run_when_idle: shader.run_when_idle,
            inset: margin,
        })
    }

    pub fn wants_mask(&self) -> bool {
        self.wants_mask
    }

    pub fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        self.paint_on(None, bounds, window, cx);
    }

    pub fn paint_face(
        &self,
        corners: [gpui::Point<Pixels>; 4],
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<bool> {
        self.paint_on(Some(corners), bounds, window, cx)
    }

    fn paint_on(
        &self,
        corners: Option<[gpui::Point<Pixels>; 4]>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<bool> {
        let panel = window.current_view();
        let window_id = window.window_handle().window_id().as_u64();
        let (source, last_good) = self.current(window_id, panel);
        let ctx = ProgramCtx::of(self.name.as_deref(), self.path.as_deref());
        let cover = if uses_cover(&source) {
            poll_cover(window, cx)
        } else {
            0
        };
        let key = program_key(window_id, &source, &ctx, cover);
        let shader = match last_good {
            Some((seen, shader)) if seen == key.1 => Some(shader),
            _ => {
                let last_good = last_good.map(|(_, shader)| shader);
                // Read out here: a guard in the match head lives through the arms, and the failing
                // one takes the write lock.
                let failed = FAILED.read().unwrap().get(&key).cloned();
                match failed {
                    Some(message) => {
                        note_error(panel, Some(message));
                        last_good
                    }
                    None => match register_program(window, &source, &ctx) {
                        Ok(shader) => {
                            note_error(panel, None);
                            self.note_good(window_id, panel, key.1, shader);
                            Some(shader)
                        }
                        Err(message) => {
                            FAILED.write().unwrap().insert(key, message.clone());
                            note_error(panel, Some(message));
                            last_good
                        }
                    },
                }
            }
        };
        let shader = shader?;
        let (signals, live) = self.signals(window, cx);
        let mut meta = meta_slots(window, cx);

        meta[7] = content_shape(panel);

        let cursor = reads_cursor(&source);
        if cursor {
            watch_cursor(window);
        }
        let bounds = body_rect(bounds, self.inset);
        // Screen, last frame, images or multiple passes need the region pass; uniforms-only is an
        // in-scene quad. Getting this backwards paints nothing.
        let screen = window
            .user_shader_caps(shader)
            .is_some_and(|caps| caps.screen_pass_only());
        match corners {
            _ if screen => {
                window.paint_screen_shader(bounds, shader, panel.as_u64(), signals, meta)
            }
            Some(corners) => window.paint_user_shader_quad(corners, shader, signals, meta),
            None => window.paint_user_shader(bounds, shader, signals, meta),
        }
        // Cached panels need `request_animation_frame` to animate. A window `refresh` rebuilds
        // every view uncached and stalls the frame loop.
        if live || self.run_when_idle || (cursor && meta[6] > 0.0) {
            let fps = crate::pace::fps(None);
            PACES.with_borrow_mut(|paces| {
                paces.entry(panel).or_default().next_frame(fps, window, cx)
            });
        }

        Some(screen)
    }

    /// Only reached by an approved surface, so a bundle can't have rox read and trust a path of its
    /// choosing.
    fn current(&self, window: u64, panel: EntityId) -> (String, Option<(u64, UserShaderId)>) {
        poll_pool();
        let config = source_hash(&self.source);
        let mut fresh = None;
        let (source, good) = {
            let mut live = LIVE.write().unwrap();
            let entry = match live.entry((window, panel)) {
                std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
                std::collections::hash_map::Entry::Vacant(entry) => entry.insert(Live {
                    config,
                    watch: SourceWatch::default(),
                    hot: None,
                    good: None,
                    touched: Instant::now(),
                }),
            };
            if entry.config != config {
                entry.config = config;
                entry.hot = None;
                entry.watch = SourceWatch::seeded(self.path.as_deref());
            }
            entry.touched = Instant::now();
            if let Some(path) = &self.path
                && let Some(text) = entry.watch.poll(path)
            {
                let running = entry.hot.as_deref().unwrap_or(&self.source);
                if text.trim() != running.trim() {
                    // The user pointed rox at this file, so approve what comes out, or the gate
                    // trips on restart.
                    fresh = Some(text.clone());
                    entry.hot = Some(text);
                }
            }
            (
                entry.hot.clone().unwrap_or_else(|| self.source.clone()),
                entry.good,
            )
        };

        if let Some(text) = fresh {
            approve(&text);
        }
        (source, good)
    }

    fn note_good(&self, window: u64, panel: EntityId, key: u64, shader: UserShaderId) {
        let mut live = LIVE.write().unwrap();
        if let Some(entry) = live.get_mut(&(window, panel)) {
            entry.good = Some((key, shader));
        }
        if live.len() > 32 {
            cursor::sweep_cursor();
            let now = Instant::now();
            live.retain(|_, entry| now.duration_since(entry.touched) < LIVE_TTL);
        }
    }

    fn signals(&self, window: &Window, cx: &App) -> ([f32; SLOTS], bool) {
        let mut targets = SlotTargets::default();
        seed_manual(&mut targets, &self.manual);
        let Some((hub, _)) = window_feed(window, cx) else {
            return (targets.slots, false);
        };
        signal_ui::apply_routes(&self.routes, &hub, &mut targets);
        (targets.slots, hub.live() || hub.settling())
    }
}

fn body_rect(bounds: Bounds<Pixels>, inset: Sides) -> Bounds<Pixels> {
    let hold = |value: f32, axis: Pixels| gpui::px(value.max(0.0)).min(axis / 2.0);
    let (width, height) = (bounds.size.width, bounds.size.height);
    let (top, bottom) = (hold(inset.top, height), hold(inset.bottom, height));
    let (left, right) = (hold(inset.left, width), hold(inset.right, width));
    Bounds {
        origin: bounds.origin + gpui::point(left, top),
        size: gpui::size(width - left - right, height - top - bottom),
    }
}

pub fn window_player(window: &Window, cx: &App) -> Option<gpui::Entity<Player>> {
    window_feed(window, cx).map(|(_, player)| player)
}

fn window_feed(window: &Window, cx: &App) -> Option<(Arc<SignalHub>, gpui::Entity<Player>)> {
    let feeds = cx.try_global::<ShaderFeeds>()?;
    let feed = feeds.0.get(&window.window_handle().window_id())?;
    Some((feed.hub.clone(), feed.player.upgrade()?))
}

/// Slot 7, the content shape, reads zero here; a panel surface fills it.
pub fn meta_slots(window: &Window, cx: &App) -> [f32; 8] {
    let mut meta = [0.0f32; 8];

    meta[6] = cursor_presence(window);
    // Root background luma, 0 black to 1 white.
    let bg = rox_design::palette::bg_root_opaque();
    meta[4] = (0.2126 * bg.r + 0.7152 * bg.g + 0.0722 * bg.b).clamp(0.0, 1.0);

    meta[5] = match rox_design::palette::mode() {
        rox_design::palette::Mode::Light => 1.0,
        rox_design::palette::Mode::Dark => 0.0,
    };
    let Some((_, player)) = window_feed(window, cx) else {
        return meta;
    };
    let player = player.read(cx);
    // Volume runs to 200%, but the slot is documented 0..1.
    meta[0] = if player.muted() {
        0.0
    } else {
        player.volume().clamp(0.0, 1.0)
    };
    if let Some(now) = player.now_playing() {
        let duration = now.duration_secs.unwrap_or(0.0);
        if duration > 0.0 {
            meta[1] = (now.position_secs / duration).clamp(0.0, 1.0) as f32;
        }
        meta[3] = duration as f32;
    }
    meta[2] = if player.is_playing() { 1.0 } else { 0.0 };
    meta
}

#[cfg(test)]
static POOL_GUARD: Mutex<()> = Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;
    use rox_viz::AudioFeed;
    use rox_viz::signal::Source;

    #[test]
    fn slot_targets_round_trip() {
        for slot in 0..SLOTS {
            assert_eq!(target_slot(&slot_target(slot)), Some(slot));
        }
        assert_eq!(target_slot("slot16"), None);
        assert_eq!(target_slot("bass"), None);
        assert_eq!(target_slot(""), None);
    }

    #[test]
    fn routes_on_one_slot_add_over_its_hand_set_value_and_stay_at_zero_up() {
        let mut targets = SlotTargets::default();
        seed_manual(&mut targets, &[(2, 0.9), (5, 0.4)]);

        targets.apply(&slot_target(2), 0.25);
        targets.apply(&slot_target(2), 0.5);
        assert_eq!(targets.slots[2], 0.75, "the first replaces, the rest add");
        assert_eq!(targets.slots[5], 0.4, "an unrouted slot keeps its own");

        targets.apply(&slot_target(7), -0.5);
        assert_eq!(targets.slots[7], 0.0);
    }

    #[test]
    fn a_config_lands_on_the_picker_entry_it_came_from() {
        rox_i18n::pin_thread_locale("en-CA");
        assert_eq!(pick(None, None, None), Pick::Empty);
        assert_eq!(pick(None, None, Some("  \n ")), Pick::Empty);
        assert_eq!(pick_label(&Pick::Empty), rox_i18n::t!("shader-pick-none"));

        assert_eq!(pick(None, None, Some(PLASMA)), Pick::Example(0));
        assert_eq!(pick(None, None, Some(TRAILS)), Pick::Example(1));
        assert_eq!(
            pick(None, None, Some(&format!("{PLASMA}\n\n"))),
            Pick::Example(0)
        );
        assert_eq!(pick_label(&Pick::Example(0)), "Plasma");
        assert_eq!(pick_label(&Pick::Example(1)), "Trails");

        let path = PathBuf::from("/home/someone/shaders/grain.wgsl");
        assert_eq!(pick(None, Some(&path), Some(PLASMA)), Pick::File(path));
        assert_eq!(
            pick_label(&Pick::File("/home/someone/shaders/grain.wgsl".into())),
            "grain"
        );
        assert_eq!(pick_label(&Pick::File("/".into())), "/");

        assert_eq!(pick(None, None, Some("// mine")), Pick::Custom);
        assert_eq!(
            pick_label(&Pick::Custom),
            rox_i18n::t!("shader-pick-custom")
        );

        assert_eq!(
            pick(
                Some("Grain"),
                Some(&PathBuf::from("/tmp/x.wgsl")),
                Some("// mine")
            ),
            Pick::Named {
                name: "Grain".to_string(),
                missing: false,
            }
        );
        assert_eq!(
            pick(Some("Grain"), None, None),
            Pick::Named {
                name: "Grain".to_string(),
                missing: true,
            }
        );
        assert_eq!(
            pick_label(&Pick::Named {
                name: "Grain".to_string(),
                missing: false,
            }),
            "Grain"
        );
        assert_eq!(
            pick_label(&Pick::Named {
                name: "Grain".to_string(),
                missing: true,
            }),
            "Grain (missing)"
        );
    }

    #[test]
    fn the_cover_feed_revs_only_when_the_track_turns_over() {
        let window = u64::MAX - 7;
        let child = u64::MAX - 8;
        assert_eq!(
            note_cover(window, None),
            0,
            "idle from the start writes nothing"
        );
        let a = PathBuf::from("/nowhere/a.flac");
        assert_eq!(note_cover(window, Some(&a)), 1);
        assert_eq!(note_cover(window, Some(&a)), 1, "same track holds still");
        assert_eq!(
            note_cover(window, Some(&PathBuf::from("/nowhere/b.flac"))),
            2
        );
        assert_eq!(note_cover(window, None), 3, "stopping is a change too");
        assert!(window_cover(window).is_none());

        note_cover(window, Some(&a));
        adopt_cover(window, child);
        let rev = |id: u64| COVERS.read().unwrap().get(&id).map(|feed| feed.rev);
        assert_eq!(rev(child), Some(1));
        adopt_cover(window, child);
        assert_eq!(rev(child), Some(1), "adopting the same art moves nothing");
    }

    #[test]
    fn every_example_brings_its_own_blurb() {
        for (index, preset) in PRESETS.iter().enumerate() {
            let blurb = pick_blurb(index);
            assert!(
                !blurb.trim().is_empty() && !blurb.contains('⟦'),
                "{} ships without a line to print under it",
                preset.label
            );
        }
        assert_eq!(pick_blurb(PRESETS.len()), "");
    }

    #[test]
    fn resolve_source_reads_the_pool_before_the_inline_copy() {
        let _pool = POOL_GUARD.lock().unwrap_or_else(|held| held.into_inner());
        rox_core::settings::note_shader_pool(vec![rox_core::settings::NamedShader {
            name: "Grain".to_string(),
            source: "// the pool's grain".to_string(),
            path: None,
            assets: Vec::new(),
        }]);

        assert_eq!(
            resolve_source(Some("Grain"), "// the panel's own"),
            Some("// the pool's grain".to_string())
        );
        assert_eq!(resolve_source(Some("Bloom"), "// the panel's own"), None);
        assert_eq!(
            resolve_source(None, "// the panel's own"),
            Some("// the panel's own".to_string())
        );
        assert_eq!(resolve_source(None, "   \n "), None);
        assert_eq!(resolve_source(None, ""), None);

        rox_core::settings::note_shader_pool(Vec::new());
        assert_eq!(resolve_source(Some("Grain"), "// the panel's own"), None);
    }

    #[test]
    fn a_named_shader_is_runnable_without_its_own_source() {
        let named = PanelShader {
            name: Some("Grain".to_string()),
            source: String::new(),
            ..PanelShader::default()
        };
        assert!(named.runnable());

        let off = PanelShader {
            enabled: false,
            ..named.clone()
        };
        assert!(!off.runnable(), "the switch still wins");

        let bare = PanelShader {
            source: "  \n".to_string(),
            ..PanelShader::default()
        };
        assert!(!bare.runnable(), "no name and no text is nothing to run");
    }

    #[test]
    fn a_pool_name_rides_the_shader_config() {
        let shader = PanelShader {
            name: Some("Grain".to_string()),
            ..PanelShader::default()
        };
        let dumped = serde_json::to_value(&shader).expect("dump");
        assert_eq!(dumped["name"], "Grain");
        let read: PanelShader = serde_json::from_value(dumped).expect("read back");
        assert_eq!(read.name.as_deref(), Some("Grain"));

        let nameless = serde_json::to_value(PanelShader::default()).expect("dump");
        assert!(
            nameless.get("name").is_none(),
            "an unnamed shader writes no key: {nameless}"
        );

        let older: PanelShader = serde_json::from_value(serde_json::json!({
            "enabled": true,
            "source": "// mine",
        }))
        .expect("older dumps still load");
        assert!(older.name.is_none());
        assert_eq!(older.source, "// mine");
    }

    #[test]
    fn slot_labels_read_the_comment_convention() {
        let source = "// @slot 0: bass\n\
                      //@slot 3 : the  drums \n\
                      // @slot 99: out of range\n\
                      // @slot two: not a number\n\
                      // just a comment\n\
                      fn fs_user(uv: vec2<f32>) -> vec4<f32> { return vec4<f32>(1.0); }";
        let labels = slot_labels(source);
        assert_eq!(labels[0].as_deref(), Some("bass"));
        assert_eq!(labels[3].as_deref(), Some("the  drums"));
        assert_eq!(labels[1], None);
        assert_eq!(slot_label(&labels, 0), "bass");
        assert_eq!(slot_label(&labels, 7), "slot 7");
    }

    fn loud_hub() -> (SignalHub, u64) {
        let feed = Arc::new(AudioFeed::new());
        let hub = SignalHub::with_feed(Vec::new(), feed.clone());
        let (id, _) = hub.add(
            Source::Band {
                lo: 800.0,
                hi: 2000.0,
            },
            0.0,
        );
        let mut phase = 0.0f32;
        for _ in 0..60 {
            let mut samples = vec![0.0f32; 4096];
            for frame in samples.chunks_mut(2) {
                phase += std::f32::consts::TAU * 1170.0 / 48_000.0;
                frame[0] = phase.sin();
                frame[1] = frame[0];
            }
            feed.push(&samples);

            hub.value(id);
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
        (hub, id)
    }

    #[test]
    fn routes_resolve_into_slots() {
        let (hub, loud) = loud_hub();
        assert!(
            hub.value(loud).unwrap_or(0.0) > 0.5,
            "the band signal should be up before the routes are read"
        );

        let route = |signal, target: String, from, to, enabled| Route {
            enabled,
            signal,
            target,
            from,
            to,
            ..Route::default()
        };
        let routes = vec![
            route(loud, slot_target(2), 0.0, 1.0, true),
            route(loud, slot_target(5), 0.0, 0.5, true),
            route(loud, slot_target(7), 0.0, 1.0, false),
            route(999, slot_target(9), 0.0, 1.0, true),
            route(loud, "nowhere".to_string(), 0.0, 1.0, true),
            route(loud, slot_target(SLOTS), 0.0, 1.0, true),
        ];
        let mut targets = SlotTargets::default();
        signal_ui::apply_routes(&routes, &hub, &mut targets);

        let full = targets.slots[2];
        assert!(full > 0.5, "slot 2 should carry the signal, got {full}");
        assert!(
            (targets.slots[5] - full * 0.5).abs() < 0.05,
            "slot 5 should sit at half the span"
        );
        assert_eq!(targets.slots[7], 0.0);
        assert_eq!(targets.slots[9], 0.0);
        assert_eq!(targets.slots[0], 0.0);
    }

    #[test]
    fn targets_list_every_slot_by_name() {
        let targets = SlotTargets::labelled("// @slot 1: mids\n");
        let listed = targets.targets();
        assert_eq!(listed.len(), SLOTS);
        assert_eq!(listed[1], ("slot1".to_string(), "mids".to_string()));
        assert_eq!(listed[4], ("slot4".to_string(), "slot 4".to_string()));
    }

    fn novel_source(tag: &str) -> String {
        format!(
            "// {tag} {:?}\nfn fs_user(uv: vec2<f32>) -> vec4<f32> {{ return vec4<f32>(uv, 0.0, 1.0); }}",
            std::time::SystemTime::now()
        )
    }

    #[test]
    fn a_source_that_arrives_serialized_waits() {
        let source = novel_source("arrived");
        assert!(
            !approved(&source),
            "a source nobody has agreed to must not run"
        );

        let print = fingerprint(&source);
        assert!(rox_core::settings::note_approved(&print));
        assert!(approved(&source), "an approved hash runs");
        assert!(!approved(&novel_source("arrived twice")));
        rox_core::settings::forget_approved(&print);
        assert!(!approved(&source), "and the gate closes again");
    }

    #[test]
    fn the_builtins_need_no_list() {
        for Preset { label, source, .. } in PRESETS {
            assert!(builtin(source), "{label} is one of ours");
            assert!(approved(source), "{label} ships with the binary");
            assert!(
                !rox_core::settings::shader_approved(&fingerprint(source)),
                "{label} shouldn't need a list entry to pass the gate"
            );
        }
        approve(PLASMA);
        assert!(!rox_core::settings::shader_approved(&fingerprint(PLASMA)));
        assert!(approved(""));
        assert!(approved("   \n "));
    }

    #[test]
    fn fingerprints_ignore_the_edges_and_nothing_else() {
        let source = "fn fs_user(uv: vec2<f32>) -> vec4<f32> { return vec4<f32>(1.0); }";
        assert_eq!(fingerprint(source), fingerprint(&format!("\n{source}\n\n")));
        assert_ne!(
            fingerprint(source),
            fingerprint(&source.replace("1.0", "0.0")),
            "a changed constant is a changed shader"
        );
        let print = fingerprint(source);
        assert_eq!(print.len(), 64);
        assert!(print.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn a_builtin_survives_a_round_trip_through_a_layout() {
        let dumped = serde_json::to_string(&PLASMA.to_string()).expect("dump");
        let read: String = serde_json::from_str(&dumped).expect("read");
        assert!(approved(&read));
    }

    fn scratch(tmp: &tempfile::TempDir, name: &str) -> PathBuf {
        let dir = tmp.path().join(format!("rox-shader-watch-{name}"));
        std::fs::create_dir_all(&dir).expect("scratch dir");
        dir.join("shader.wgsl")
    }

    #[test]
    fn an_unseeded_watch_reads_once_then_waits_for_the_file_to_move() {
        let tmp = tempfile::tempdir().unwrap();
        let path = scratch(&tmp, "unseeded");
        std::fs::write(&path, "one").expect("write");
        let mut watch = SourceWatch::default();
        assert_eq!(watch.poll(&path).as_deref(), Some("one"));

        assert_eq!(watch.poll(&path), None);
        watch.checked = None;
        assert_eq!(watch.poll(&path), None, "nothing moved");

        watch.checked = None;
        std::fs::write(&path, "one two three").expect("rewrite");
        assert_eq!(watch.poll(&path).as_deref(), Some("one two three"));
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_seeded_watch_waits_for_the_next_edit() {
        let tmp = tempfile::tempdir().unwrap();
        let path = scratch(&tmp, "seeded");
        std::fs::write(&path, "one").expect("write");
        let mut watch = SourceWatch::seeded(Some(path.as_path()));
        watch.checked = None;
        assert_eq!(watch.poll(&path), None);
        watch.checked = None;
        std::fs::write(&path, "one two three").expect("rewrite");
        assert_eq!(watch.poll(&path).as_deref(), Some("one two three"));
        watch.checked = None;
        std::fs::remove_file(&path).ok();
        assert_eq!(watch.poll(&path), None);
        watch.checked = None;
        std::fs::write(&path, "back again, longer").expect("rewrite");
        assert_eq!(watch.poll(&path).as_deref(), Some("back again, longer"));
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_watch_with_no_file_has_nothing_to_seed() {
        let watch = SourceWatch::seeded(None);
        assert!(!watch.seeded);
        assert!(watch.stamp.is_none());
    }

    fn eject_root(tmp: &tempfile::TempDir, name: &str) -> PathBuf {
        let root = tmp.path().join(format!("rox-shader-eject-{name}"));
        std::fs::remove_dir_all(&root).ok();
        root
    }

    #[test]
    fn ejecting_over_a_diverged_file_takes_the_next_name() {
        let tmp = tempfile::tempdir().unwrap();
        let root = eject_root(&tmp, "collision");
        let named = |stem: &str| rox_core::settings::shader_eject_path_in(&root, "Nightfall", stem);

        let first = eject_in(&root, "Nightfall", "Grain", "// one").expect("eject");
        assert_eq!(first, named("Grain"));
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "// one");

        let again = eject_in(&root, "Nightfall", "Grain", "\n// one\n").expect("eject");
        assert_eq!(again, first);

        let second = eject_in(&root, "Nightfall", "Grain", "// two").expect("eject");
        assert_eq!(second, named("Grain-2"));
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "\n// one\n");

        let third = eject_in(&root, "Nightfall", "Grain", "// three").expect("eject");
        assert_eq!(third, named("Grain-3"));
        assert_eq!(
            eject_in(&root, "Nightfall", "Grain", "// two").expect("eject"),
            named("Grain-2")
        );

        let awkward = eject_in(&root, "Nightfall", "a/b", "// slashed").expect("eject");
        assert_eq!(awkward, named("a b"));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn the_pool_watch_pulls_an_edit_into_its_entry() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = eject_root(&tmp, "pool-watch");
        std::fs::create_dir_all(&dir).expect("scratch dir");
        let path = dir.join("grain.wgsl");
        std::fs::write(&path, "// one").expect("write");

        let entry =
            |name: &str, source: &str, path: Option<PathBuf>| rox_core::settings::NamedShader {
                name: name.to_string(),
                source: source.to_string(),
                path,
                assets: Vec::new(),
            };
        let mut pool = vec![
            entry("Grain", "// one", Some(path.clone())),
            entry("Bloom", "// bloom", None),
        ];
        let mut stamps = HashMap::new();

        assert!(pool_reload(&mut stamps, &mut pool).is_empty());

        std::fs::write(&path, "// one, and then some more").expect("rewrite");
        assert_eq!(
            pool_reload(&mut stamps, &mut pool),
            vec!["// one, and then some more".to_string()]
        );
        assert_eq!(pool[0].source, "// one, and then some more");
        assert!(pool_reload(&mut stamps, &mut pool).is_empty());
        assert_eq!(pool[1].source, "// bloom");

        assert!(pool_reload(&mut stamps, &mut Vec::new()).is_empty());
        assert!(stamps.is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn ejecting_writes_only_the_source() {
        let tmp = tempfile::tempdir().unwrap();
        let root = eject_root(&tmp, "assets");
        let source = "// @asset plate: plate.png\nfn fs_user() {}";

        let path = eject_in(&root, "Nightfall", "Stamp", source).expect("eject");
        let folder: Vec<_> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        assert_eq!(folder, vec![path.clone()], "the plate stays in the store");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), source);

        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn an_edited_asset_file_bumps_the_rev() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = eject_root(&tmp, "asset-watch");
        std::fs::create_dir_all(&dir).expect("scratch dir");
        std::fs::write(dir.join("plate.png"), b"one").expect("write");

        let table = vec![rox_core::settings::Asset {
            id: "plate".to_string(),
            file: "plate.png".to_string(),
            bytes: 3,
            ..Default::default()
        }];
        let moved = vec!["plate.png".to_string()];
        let mut stamps = HashMap::new();

        assert!(
            assets_moved(&mut stamps, &dir, &table).is_empty(),
            "a first sighting of the size the table holds is only stamped"
        );
        assert!(assets_moved(&mut stamps, &dir, &table).is_empty());

        std::fs::write(dir.join("plate.png"), b"one and two").expect("rewrite");
        assert_eq!(assets_moved(&mut stamps, &dir, &table), moved);
        assert!(assets_moved(&mut stamps, &dir, &table).is_empty());

        std::fs::remove_file(dir.join("plate.png")).expect("remove");
        assert_eq!(
            assets_moved(&mut stamps, &dir, &table),
            moved,
            "a vanished file moved"
        );

        std::fs::write(dir.join("plate.png"), b"one and two").expect("rewrite");
        assert_eq!(assets_moved(&mut HashMap::new(), &dir, &table), moved);

        assert!(assets_moved(&mut stamps, &dir, &[]).is_empty());
        assert!(
            stamps.is_empty(),
            "a file the table dropped loses its stamp"
        );

        let before = rox_core::settings::assets::rev();
        rox_core::settings::assets::note_changed();
        assert!(rox_core::settings::assets::rev() > before);

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn an_ejected_name_falls_back_to_the_source() {
        assert_eq!(eject_name("  Wall  ", "// mine"), "Wall");
        let hashed = eject_name("", "// mine");
        assert!(hashed.starts_with("shader-"), "{hashed}");
        assert_eq!(hashed.len(), "shader-".len() + 8);
        assert_ne!(hashed, eject_name("", "// somebody else's"));
    }

    #[test]
    fn body_rect_pulls_in_by_the_margin() {
        let bounds = Bounds {
            origin: gpui::point(gpui::px(10.), gpui::px(20.)),
            size: gpui::size(gpui::px(100.), gpui::px(50.)),
        };
        let inner = body_rect(bounds, Sides::all(5.0));
        assert_eq!(inner.origin.x, gpui::px(15.));
        assert_eq!(inner.origin.y, gpui::px(25.));
        assert_eq!(inner.size.width, gpui::px(90.));
        assert_eq!(inner.size.height, gpui::px(40.));
        let lopsided = body_rect(
            bounds,
            Sides::ZERO.with(rox_design::palette::Side::Left, 8.0),
        );
        assert_eq!(lopsided.origin.x, gpui::px(18.));
        assert_eq!(lopsided.origin.y, gpui::px(20.));
        assert_eq!(lopsided.size.width, gpui::px(92.));
        assert_eq!(lopsided.size.height, gpui::px(50.));
        let squeezed = body_rect(bounds, Sides::all(400.0));
        assert!(squeezed.size.width >= gpui::px(0.));
        assert!(squeezed.size.height >= gpui::px(0.));
    }
}
