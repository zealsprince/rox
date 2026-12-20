use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{LazyLock, RwLock};

use rox_package::kind::Kind;

use super::{
    BackdropRendererConfig, BackdropVisualConfig, MilkdropLook, NamedShader, PostShaderConfig,
    Settings, milkdrop_dir,
};

// These three start empty and `note_loaded` fills them at startup. Loading the settings here
// instead would have every test that touches them read the real data folder.
pub(super) static APPROVED_SHADERS: LazyLock<RwLock<BTreeSet<String>>> =
    LazyLock::new(|| RwLock::new(BTreeSet::new()));

/// Trusted by construction. Never persisted, since the set changes with the build.
static SHIPPED_SHADERS: LazyLock<RwLock<BTreeSet<String>>> =
    LazyLock::new(|| RwLock::new(BTreeSet::new()));

pub fn trust_shipped(fingerprints: impl IntoIterator<Item = String>) {
    SHIPPED_SHADERS.write().unwrap().extend(fingerprints);
}

pub fn shader_approved(fingerprint: &str) -> bool {
    APPROVED_SHADERS.read().unwrap().contains(fingerprint)
        || SHIPPED_SHADERS.read().unwrap().contains(fingerprint)
}

pub fn note_approved(fingerprint: &str) -> bool {
    APPROVED_SHADERS
        .write()
        .unwrap()
        .insert(fingerprint.to_string())
}

pub fn approve_shader(fingerprint: &str) {
    if !note_approved(fingerprint) {
        return;
    }
    let fingerprint = fingerprint.to_string();
    Settings::update(move |s| {
        s.session.approved_shaders.insert(fingerprint);
    });
}

pub fn forget_approved(fingerprint: &str) {
    APPROVED_SHADERS.write().unwrap().remove(fingerprint);
}

pub(super) static APPROVED_PLUGINS: LazyLock<RwLock<BTreeMap<String, String>>> =
    LazyLock::new(|| RwLock::new(BTreeMap::new()));

/// Any other hash, an empty one included, is a plugin nobody agreed to run.
/// Keyed by `<kind>/<id>`, so a renderer's approval never counts for a plugin with its id.
pub fn plugin_approved(kind: Kind, id: &str, hash: &str) -> bool {
    !hash.is_empty()
        && APPROVED_PLUGINS
            .read()
            .unwrap()
            .get(&kind.name(id))
            .is_some_and(|approved| approved == hash)
}

/// Only a direct user action calls this: switching the plugin on is the approving act.
pub fn approve_plugin(kind: Kind, id: &str, hash: &str) {
    let (name, hash) = (kind.name(id), hash.to_string());
    APPROVED_PLUGINS
        .write()
        .unwrap()
        .insert(name.clone(), hash.clone());

    Settings::update(move |s| {
        s.session.approved_plugins.insert(name, hash);
    });
}

/// The approval goes with the record, so installing the same package again asks as a new install does.
pub fn forget_plugin(kind: Kind, id: &str) {
    take_approval(kind, id);

    let id = id.to_string();
    Settings::update(move |s| forget_plugin_in(s, kind, &id));
}

pub(super) fn take_approval(kind: Kind, id: &str) {
    APPROVED_PLUGINS.write().unwrap().remove(&kind.name(id));
}

pub(super) fn forget_plugin_in(s: &mut Settings, kind: Kind, id: &str) {
    s.session.approved_plugins.remove(&kind.name(id));
    s.accounts.plugins.retain(|record| !record.is(kind, id));
}

static SHADER_POOL: LazyLock<RwLock<Vec<NamedShader>>> = LazyLock::new(|| RwLock::new(Vec::new()));

static SHADER_POOL_REV: AtomicU64 = AtomicU64::new(0);

/// Once at startup, before anything asks for an approval or the shader pool. The approvals are
/// added, not swapped, so nothing noted before this call is lost.
pub fn note_loaded(settings: &Settings) {
    APPROVED_SHADERS
        .write()
        .unwrap()
        .extend(settings.session.approved_shaders.iter().cloned());
    APPROVED_PLUGINS.write().unwrap().extend(
        settings
            .session
            .approved_plugins
            .iter()
            .map(|(name, hash)| (name.clone(), hash.clone())),
    );
    *SHADER_POOL.write().unwrap() = settings.look.bundle.shaders.clone();
}

pub fn shader_pool() -> Vec<NamedShader> {
    SHADER_POOL.read().unwrap().clone()
}

pub fn shader_pool_get(name: &str) -> Option<NamedShader> {
    SHADER_POOL
        .read()
        .unwrap()
        .iter()
        .find(|shader| shader.name == name)
        .cloned()
}

pub fn set_shader_pool(shaders: Vec<NamedShader>) {
    note_shader_pool(shaders.clone());
    Settings::update(move |s| {
        s.look.bundle.shaders = shaders;
    });
}

pub fn note_shader_pool(shaders: Vec<NamedShader>) {
    *SHADER_POOL.write().unwrap() = shaders;
    SHADER_POOL_REV.fetch_add(1, Ordering::Relaxed);
}

pub fn shader_pool_rev() -> u64 {
    SHADER_POOL_REV.load(Ordering::Relaxed)
}

static BACKDROP_SHADER: LazyLock<RwLock<Option<PostShaderConfig>>> =
    LazyLock::new(|| RwLock::new(Settings::load().look.bundle.backdrop_shader.clone()));

pub fn backdrop_shader() -> Option<PostShaderConfig> {
    BACKDROP_SHADER.read().unwrap().clone()
}

pub fn note_backdrop_shader(config: Option<PostShaderConfig>) {
    *BACKDROP_SHADER.write().unwrap() = config;
}

static BACKDROP_RENDERER: LazyLock<RwLock<Option<BackdropRendererConfig>>> = LazyLock::new(|| {
    RwLock::new(
        Settings::load()
            .look
            .bundle
            .backdrop_renderer
            .map(BackdropRendererConfig::clamped),
    )
});

pub fn backdrop_renderer() -> Option<BackdropRendererConfig> {
    BACKDROP_RENDERER.read().unwrap().clone()
}

pub fn note_backdrop_renderer(config: Option<BackdropRendererConfig>) {
    *BACKDROP_RENDERER.write().unwrap() = config.map(BackdropRendererConfig::clamped);
}

pub fn backdrop_shader_on() -> bool {
    BACKDROP_SHADER
        .read()
        .unwrap()
        .as_ref()
        .is_some_and(|config| config.enabled)
}

static POST_SHADER_ON: AtomicBool = AtomicBool::new(false);

pub fn post_shader_on() -> bool {
    POST_SHADER_ON.load(Ordering::Relaxed)
}

pub fn note_post_shader_on(on: bool) {
    POST_SHADER_ON.store(on, Ordering::Relaxed);
}

static BACKDROP_VISUAL: LazyLock<RwLock<BackdropVisualConfig>> = LazyLock::new(|| {
    let settings = Settings::load();
    RwLock::new(
        settings
            .backdrop_visual
            .clone()
            .with_look(&settings.look.bundle.appearance.milkdrop),
    )
});

pub fn backdrop_visual() -> BackdropVisualConfig {
    BACKDROP_VISUAL.read().unwrap().clone()
}

pub fn note_backdrop_visual(config: BackdropVisualConfig) {
    *BACKDROP_VISUAL.write().unwrap() = config.clamped();
}

pub fn set_backdrop_visual_look(look: &MilkdropLook) {
    let mut cache = BACKDROP_VISUAL.write().unwrap();
    *cache = cache.clone().with_look(look);
}

static MILKDROP_FAVORITES: LazyLock<RwLock<Vec<PathBuf>>> =
    LazyLock::new(|| RwLock::new(Settings::load().milkdrop.favorites.clone()));

static MILKDROP_ROOTS: LazyLock<RwLock<Vec<PathBuf>>> =
    LazyLock::new(|| RwLock::new(Settings::load().milkdrop.roots.clone()));

static MILKDROP_GEN: AtomicU64 = AtomicU64::new(0);

pub fn milkdrop_favorites() -> Vec<PathBuf> {
    MILKDROP_FAVORITES.read().unwrap().clone()
}

pub fn milkdrop_roots() -> Vec<PathBuf> {
    MILKDROP_ROOTS.read().unwrap().clone()
}

/// The folder under the user's own presets folder that the presets rox ships are copied into.
pub const MILKDROP_SHIPPED: &str = "rox";

pub fn milkdrop_shipped_dir() -> PathBuf {
    milkdrop_dir().join("presets").join(MILKDROP_SHIPPED)
}

pub fn milkdrop_scan_roots() -> Vec<PathBuf> {
    let mut roots = vec![milkdrop_dir().join("presets")];
    roots.extend(milkdrop_roots());
    roots
}

pub fn set_milkdrop_roots(roots: Vec<PathBuf>) -> bool {
    {
        let mut held = MILKDROP_ROOTS.write().unwrap();
        if *held == roots {
            return false;
        }
        *held = roots.clone();
    }
    MILKDROP_GEN.fetch_add(1, Ordering::AcqRel);
    Settings::update(move |s| s.milkdrop.roots = roots);
    true
}

pub fn milkdrop_gen() -> u64 {
    MILKDROP_GEN.load(Ordering::Acquire)
}

pub fn is_milkdrop_favorite(path: &Path) -> bool {
    MILKDROP_FAVORITES
        .read()
        .unwrap()
        .iter()
        .any(|favorite| favorite == path)
}

pub fn set_milkdrop_favorite(path: &Path, on: bool) -> bool {
    let changed = {
        let mut favorites = MILKDROP_FAVORITES.write().unwrap();
        let held = favorites.iter().position(|favorite| favorite == path);
        match (held, on) {
            (None, true) => {
                favorites.push(path.to_path_buf());
                true
            }
            (Some(index), false) => {
                favorites.remove(index);
                true
            }
            _ => false,
        }
    };
    if changed {
        MILKDROP_GEN.fetch_add(1, Ordering::AcqRel);
        let favorites = milkdrop_favorites();
        Settings::update(move |s| s.milkdrop.favorites = favorites);
    }
    changed
}
