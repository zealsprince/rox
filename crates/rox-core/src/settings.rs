pub mod assets;
pub mod guard;
pub mod layouts;
pub mod live_look;
pub mod look_history;
pub mod panel_presets;
pub mod roxo;
pub mod roxw;
pub mod shown;
mod snapshot;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{LazyLock, OnceLock, RwLock};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use gpui::{App, SharedString, WindowAppearance, WindowDecorations, px};
use serde::{Deserialize, Serialize};

use rox_playback::engine::LoopMode;
use rox_viz::signal::{Route, Signal};

use rox_design::palette::{self, Palette, Sides};
use rox_design::tokens::SliderLook;
use rox_package::kind::Kind;

use crate::acoustic;
use crate::continuation;
use crate::install;
use crate::pattern::{self, Pattern, PatternField};

pub const MIN_WINDOW_SIZE: gpui::Size<gpui::Pixels> = gpui::Size {
    width: px(20.),
    height: px(20.),
};

static WORKSPACE_MIGRATOR: OnceLock<fn(WorkspaceBundle)> = OnceLock::new();

pub fn set_workspace_migrator(migrate: fn(WorkspaceBundle)) {
    let _ = WORKSPACE_MIGRATOR.set(migrate);
}

fn exe_dir() -> Option<PathBuf> {
    if let Some(dir) = install::appimage().and_then(Path::parent) {
        return Some(dir.to_path_buf());
    }

    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
}

pub fn portable_marker() -> Option<PathBuf> {
    exe_dir().map(|dir| dir.join("portable"))
}

const PORTABLE_DATA: &str = "rox-data";

pub fn portable_data_dir() -> Option<PathBuf> {
    exe_dir().map(|dir| dir.join(PORTABLE_DATA))
}

/// On Windows a link arrives as `"%1"`, so a crafted one can carry arguments after it.
pub fn flag_args() -> Vec<String> {
    flags_before_link(std::env::args().skip(1))
}

fn flags_before_link(args: impl IntoIterator<Item = String>) -> Vec<String> {
    args.into_iter()
        .take_while(|arg| {
            !arg.get(..6)
                .is_some_and(|head| head.eq_ignore_ascii_case("rox://"))
        })
        .collect()
}

pub fn launch_flag(flag: &str) -> bool {
    flag_args().iter().any(|arg| arg == flag)
}

static DATA_DIR: OnceLock<(PathBuf, bool)> = OnceLock::new();

fn resolve_data_dir() -> (PathBuf, bool) {
    if cfg!(debug_assertions) && launch_flag("--fresh") {
        let dir = std::env::temp_dir().join("rox-fresh");
        let _ = std::fs::remove_dir_all(&dir);
        return (dir, false);
    }

    let portable =
        launch_flag("--portable") || portable_marker().is_some_and(|marker| marker.exists());
    choose_data_dir(portable, exe_dir().as_deref())
}

fn choose_data_dir(portable: bool, exe_dir: Option<&Path>) -> (PathBuf, bool) {
    if portable {
        match exe_dir {
            Some(dir) if dir_writable(dir) => return (dir.join(PORTABLE_DATA), true),
            Some(dir) => log::warn!(
                "portable mode requested, but {} takes no writes; using the OS data dir",
                dir.display()
            ),
            None => log::warn!(
                "portable mode requested, but the executable's folder is unknown; using the OS data dir"
            ),
        }
    }

    let dir = dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("rox");
    (dir, false)
}

pub fn use_data_dir(dir: PathBuf) -> bool {
    DATA_DIR.set((dir, false)).is_ok()
}

static DATA_DIR_MADE: AtomicBool = AtomicBool::new(false);

/// Made until it's there once. A writer makes its own parent, so a folder removed mid-session
/// comes back with the next save rather than with the next path lookup.
pub fn data_dir() -> PathBuf {
    let (dir, _) = DATA_DIR.get_or_init(resolve_data_dir);
    make_once(dir, &DATA_DIR_MADE);
    dir.clone()
}

fn make_once(dir: &Path, made: &AtomicBool) {
    if made.load(Ordering::Relaxed) {
        return;
    }

    match std::fs::create_dir_all(dir) {
        Ok(()) => made.store(true, Ordering::Relaxed),
        Err(e) => guard::data_dir_failed(dir, &e),
    }
}

/// Names the folder without making it, for a default that only points inside it. Whatever
/// writes there makes the folder itself.
fn data_dir_unmade() -> PathBuf {
    DATA_DIR.get_or_init(resolve_data_dir).0.clone()
}

pub fn portable() -> bool {
    DATA_DIR.get_or_init(resolve_data_dir).1
}

pub fn portable_available() -> bool {
    exe_dir().is_some_and(|dir| dir_writable(&dir))
}

fn dir_writable(dir: &Path) -> bool {
    let probe = dir.join(".rox-write-probe");

    match std::fs::write(&probe, b"") {
        Ok(()) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

static FIRST_RUN: AtomicBool = AtomicBool::new(false);

pub fn note_first_run() {
    FIRST_RUN.store(!settings_path().exists(), Ordering::Relaxed);
}

pub fn first_run() -> bool {
    FIRST_RUN.load(Ordering::Relaxed)
}

pub fn settings_path() -> PathBuf {
    data_dir().join("settings.json")
}

pub fn look_path() -> PathBuf {
    data_dir().join("workspace.json")
}

pub fn windows_path() -> PathBuf {
    data_dir().join("windows.json")
}

pub fn session_path() -> PathBuf {
    data_dir().join("session.json")
}

/// Its own file, so the settings file people hand around holds no credentials.
pub fn accounts_path() -> PathBuf {
    data_dir().join("accounts.json")
}

pub fn presets_path() -> PathBuf {
    data_dir().join("presets.json")
}

pub fn workspaces_dir() -> PathBuf {
    data_dir().join("workspaces")
}

pub fn shaders_dir() -> PathBuf {
    data_dir().join("shaders")
}

pub fn milkdrop_dir() -> PathBuf {
    data_dir().join("milkdrop")
}

pub fn package_dir(kind: Kind) -> PathBuf {
    data_dir().join(kind.folder())
}

/// Outside the plugin's folder: a write inside it would change the folder hash.
pub fn plugin_data_dir(id: &str) -> PathBuf {
    data_dir().join("plugin-data").join(id)
}

pub fn renderer_cache_dir(id: &str) -> PathBuf {
    data_dir().join("renderer-cache").join(id)
}

pub fn plugin_home_dir(id: &str) -> PathBuf {
    data_dir().join("plugin-home").join(id)
}

pub fn plugin_cache_dir() -> PathBuf {
    data_dir().join("plugin-cache")
}

pub fn catalog_dir() -> PathBuf {
    data_dir().join("catalog")
}

pub fn shader_eject_path(workspace: &str, shader: &str) -> PathBuf {
    shader_eject_path_in(&shaders_dir(), workspace, shader)
}

pub fn shader_eject_path_in(root: &Path, workspace: &str, shader: &str) -> PathBuf {
    root.join(safe_file_stem(workspace, "_local"))
        .join(format!("{}.wgsl", safe_file_stem(shader, "shader")))
}

pub fn safe_file_stem(name: &str, fallback: &str) -> String {
    let folded: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let stem = folded.trim().trim_matches('.').trim();
    if stem.is_empty() {
        fallback.to_string()
    } else {
        stem.to_string()
    }
}

pub fn write_json<T: Serialize>(path: &Path, value: &T, what: &str) -> bool {
    matches!(
        write_json_noted(path, value, what, |_| {}),
        snapshot::Wrote::Done { .. }
    )
}

fn write_json_noted<T: Serialize>(
    path: &Path,
    value: &T,
    what: &str,
    note: impl FnOnce(&str),
) -> snapshot::Wrote {
    use snapshot::Wrote;

    // Held because it wouldn't open: whatever is in it stays.
    if guard::held(path) {
        log::debug!("{what}: {} is held, not writing", path.display());
        return Wrote::Failed;
    }
    guard::before_write(path, what);

    let text = match serde_json::to_string_pretty(value) {
        Ok(text) => text,
        // A non-finite f32 fails here. Keep the old file rather than panic.
        Err(e) => {
            log::warn!("{what}: serializing: {e}");
            return Wrote::Failed;
        }
    };
    if let Some(dir) = path.parent()
        && let Err(e) = std::fs::create_dir_all(dir)
    {
        log::warn!("{what}: creating {}: {e}", dir.display());
        guard::save_failed(path, &e);
        return Wrote::Failed;
    }
    note(&text);

    // A full disk leaves part of the text behind, so the temp file goes either way. The folder
    // isn't synced: a crash then keeps either file whole and can only lose the newest change, and
    // the folder sync doubled the write on btrfs (5 ms to 10 ms).
    let tmp = path.with_extension("json.tmp");
    if let Err(e) = rox_package::fresh::write_synced(&tmp, &text) {
        log::warn!("{what}: writing {}: {e}", tmp.display());
        let _ = std::fs::remove_file(&tmp);
        guard::save_failed(path, &e);
        return Wrote::Failed;
    }

    let ours = std::fs::metadata(&tmp).ok();
    if let Err(e) = std::fs::rename(&tmp, path) {
        log::warn!("{what}: replacing {}: {e}", path.display());
        let _ = std::fs::remove_file(&tmp);
        guard::save_failed(path, &e);
        return Wrote::Failed;
    }
    let stamp = snapshot::own_stamp(ours.as_ref(), path);

    // Our own write is the newest good text, or a bad read before the next load would fall back
    // to the text from before it.
    guard::note_parsed(path, &text);
    Wrote::Done { text, stamp }
}

/// A queue fails whole, since its `cursor` indexes `entries`: dropping one would resume the wrong
/// track.
mod lenient {
    use std::collections::BTreeMap;

    use serde::{Deserialize, Deserializer};

    pub fn vec<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
    where
        D: Deserializer<'de>,
        T: serde::de::DeserializeOwned,
    {
        let raw = Vec::<serde_json::Value>::deserialize(deserializer)?;
        Ok(raw.into_iter().filter_map(parse).collect())
    }

    pub fn map<'de, D, T>(deserializer: D) -> Result<BTreeMap<String, T>, D::Error>
    where
        D: Deserializer<'de>,
        T: serde::de::DeserializeOwned,
    {
        let raw = BTreeMap::<String, serde_json::Value>::deserialize(deserializer)?;
        Ok(raw
            .into_iter()
            .filter_map(|(key, value)| parse(value).map(|parsed| (key, parsed)))
            .collect())
    }

    pub fn option<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
    where
        D: Deserializer<'de>,
        T: serde::de::DeserializeOwned,
    {
        Ok(Option::<serde_json::Value>::deserialize(deserializer)?.and_then(parse))
    }

    pub fn or_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
    where
        D: Deserializer<'de>,
        T: serde::de::DeserializeOwned + Default,
    {
        Ok(parse(serde_json::Value::deserialize(deserializer)?).unwrap_or_default())
    }

    fn parse<T: serde::de::DeserializeOwned>(value: serde_json::Value) -> Option<T> {
        match serde_json::from_value(value) {
            Ok(parsed) => Some(parsed),
            Err(e) => {
                log::warn!("settings: dropping a value that no longer parses: {e}");
                None
            }
        }
    }
}

#[derive(Clone, PartialEq)]
struct Shards {
    core: Option<String>,
    look: Option<String>,
    windows: Option<String>,
    session: Option<String>,
    accounts: Option<String>,
    presets: Option<String>,
}

/// Never falls through to the legacy read, which would resurrect stale contents.
fn load_shard<T, F>(path: &Path, what: &str, legacy: &serde_json::Value, from_legacy: F) -> T
where
    T: Default + serde::de::DeserializeOwned,
    F: FnOnce(&serde_json::Value) -> T,
{
    match guard::load(path, what) {
        guard::Loaded::Parsed((value, _)) => value,
        guard::Loaded::Missing => from_legacy(legacy),
        guard::Loaded::Reset => T::default(),
    }
}

fn from_legacy<T: Default + serde::de::DeserializeOwned>(value: &serde_json::Value) -> T {
    if value.is_null() {
        return T::default();
    }
    serde_json::from_value(value.clone()).unwrap_or_else(|e| {
        log::warn!("settings: reading the old file's contents: {e}");
        T::default()
    })
}

fn write_shard<T: Serialize>(
    path: PathBuf,
    what: &str,
    before: &Option<String>,
    after: &Option<String>,
    forced: bool,
    value: &T,
) -> snapshot::Wrote {
    write_shard_noted(path, what, before, after, forced, value, |_| {})
}

fn write_shard_noted<T: Serialize>(
    path: PathBuf,
    what: &str,
    before: &Option<String>,
    after: &Option<String>,
    forced: bool,
    value: &T,
    note: impl FnOnce(&str),
) -> snapshot::Wrote {
    if forced || before != after || !path.exists() {
        write_json_noted(&path, value, what, note)
    } else {
        snapshot::Wrote::Skipped
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(skip)]
    pub look: LookState,
    #[serde(skip)]
    pub windows: WindowsState,
    #[serde(skip)]
    pub session: SessionState,
    #[serde(skip)]
    pub accounts: AccountsState,
    #[serde(skip)]
    pub presets: PresetsState,
    /// A no-op edit would serialize to the same bytes and leave the stale keys, credentials
    /// included, on disk.
    #[serde(skip)]
    migrated: bool,
    pub library_roots: Vec<PathBuf>,
    #[serde(skip_serializing)]
    library_root: Option<PathBuf>,
    pub library_exclude: Vec<String>,
    pub watch_library: bool,

    #[serde(default)]
    pub link_recordings: bool,
    pub fold_case: bool,
    pub split_genre_compounds: bool,
    pub break_hard_links: bool,
    pub show_readings: bool,
    pub leading_zero: bool,
    #[serde(deserialize_with = "lenient::or_default")]
    pub theme: Theme,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(deserialize_with = "lenient::or_default")]
    pub reduce_motion: ReduceMotion,
    pub app_font_size: f32,
    pub restore_last_track: bool,
    pub scrobbling: bool,
    pub scrobble_threshold: f32,
    pub eq: EqSettings,
    pub crossfade_secs: f32,
    pub crossfade_restore_secs: f32,
    pub crossfade_albums: bool,
    pub step_ms: f32,
    pub step_preview_ms: f32,
    pub replay_gain: ReplayGainSettings,
    pub output: OutputSettings,
    pub broadcast: BroadcastSettings,
    pub capture: CaptureSettings,
    pub live_buffer_secs: u32,
    pub quit_to_tray: bool,
    pub track_notifications: bool,
    pub design_mode: bool,
    pub resize_lock: bool,
    pub check_updates: bool,
    pub prerelease_updates: bool,
    pub download_updates: bool,
    pub catalog_origin: String,
    pub ai_enabled: bool,
    pub plugins_enabled: bool,
    pub plugin_favourites: bool,
    pub unknown_plugin: Option<String>,
    pub program_folders: String,
    pub mcp_enabled: bool,
    pub mcp_plugins: bool,
    pub acoustic_analysis: bool,
    pub acoustic_auto: bool,
    pub tempo_analysis: bool,
    pub tempo_auto: bool,
    pub acoustic_workers: usize,
    pub replaygain_workers: usize,
    pub tempo_workers: usize,
    pub acoustic_model: String,
    pub acoustic_ml_model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub acoustic_local_model: Option<LocalModel>,
    #[serde(deserialize_with = "lenient::or_default")]
    pub acoustic_save: AcousticSave,
    pub post_shader: PostShaderConfig,
    pub backdrop_visual: BackdropVisualConfig,
    pub milkdrop: MilkdropSettings,
    pub convert: ConvertSettings,
    /// An empty list means unbound, so never remove the key to unbind.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub keymap: BTreeMap<String, Vec<String>>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct LocalModel {
    pub path: PathBuf,
    pub id: String,
    #[serde(default)]
    pub bytes: u64,
    #[serde(default)]
    pub mtime: i64,
}

pub fn file_stamp(path: &Path) -> Option<(u64, i64)> {
    let meta = std::fs::metadata(path).ok().filter(|meta| meta.is_file())?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    Some((meta.len(), mtime))
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowsState {
    #[serde(alias = "window", deserialize_with = "lenient::option")]
    pub main: Option<WindowState>,
    #[serde(deserialize_with = "lenient::option")]
    pub tag_editor: Option<TagEditorState>,
    #[serde(deserialize_with = "lenient::option")]
    pub rename_dialog: Option<RenameDialogState>,
    #[serde(alias = "stats_window", deserialize_with = "lenient::option")]
    pub stats: Option<StatsWindowState>,
    #[serde(deserialize_with = "lenient::option")]
    pub health: Option<HealthWindowState>,
    #[serde(deserialize_with = "lenient::option")]
    pub search: Option<SearchWindowState>,
    #[serde(alias = "settings_window", deserialize_with = "lenient::option")]
    pub settings: Option<LayoutSize>,
    #[serde(alias = "console_window", deserialize_with = "lenient::option")]
    pub console: Option<LayoutSize>,
    #[serde(deserialize_with = "lenient::option")]
    pub tasks: Option<LayoutSize>,
    #[serde(deserialize_with = "lenient::option")]
    pub convert_dialog: Option<LayoutSize>,
    #[serde(deserialize_with = "lenient::option")]
    pub bake_dialog: Option<LayoutSize>,
    #[serde(alias = "eq_window", deserialize_with = "lenient::option")]
    pub eq: Option<LayoutSize>,
    #[serde(deserialize_with = "lenient::option")]
    pub milkdrop_picker: Option<MilkdropPickerWindowState>,
    #[serde(deserialize_with = "lenient::option")]
    pub signals: Option<SignalsWindowState>,
    #[serde(deserialize_with = "lenient::option")]
    pub composition: Option<LayoutSize>,
    #[serde(alias = "panel_settings_window", deserialize_with = "lenient::option")]
    pub panel_settings: Option<LayoutSize>,
    pub queue_view: Option<serde_json::Value>,
    #[serde(
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "lenient::map"
    )]
    pub placements: BTreeMap<String, LayoutPlacement>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionState {
    pub volume: f32,
    pub muted: bool,
    pub loop_mode: String,
    pub shuffle: bool,
    #[serde(deserialize_with = "lenient::or_default")]
    pub shuffle_mode: ShuffleMode,
    pub continuation: continuation::Mode,
    #[serde(deserialize_with = "lenient::option")]
    pub last_track: Option<LastTrack>,
    #[serde(deserialize_with = "lenient::option")]
    pub last_queue: Option<QueueState>,
    pub last_scan: i64,
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::option"
    )]
    pub update_cache: Option<UpdateCache>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::option"
    )]
    pub update_dismissed: Option<String>,
    pub appimage_menu_declined: bool,
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub acoustic_pace: HashMap<String, f32>,
    #[serde(skip_serializing_if = "is_zero")]
    pub replaygain_pace: f32,
    #[serde(skip_serializing_if = "is_zero")]
    pub tempo_pace: f32,
    #[serde(skip_serializing_if = "is_zero")]
    pub romanize_pace: f32,
    /// Machine-local and never written by an apply, so a copied file can't carry someone else's
    /// trust decision.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub approved_shaders: BTreeSet<String>,
    /// Machine-local, so a copied settings file can't carry someone else's trust decision.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub approved_plugins: BTreeMap<String, String>,
}

fn is_zero(value: &f32) -> bool {
    *value == 0.0
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AccountsState {
    pub lastfm: Lastfm,
    pub listenbrainz: ListenBrainz,
    pub librefm: LibreFm,
    pub providers: Providers,
    pub discord: DiscordSettings,
    pub subsonic_servers: Vec<SubsonicAccount>,
    #[serde(deserialize_with = "lenient::vec")]
    pub plugins: Vec<PluginRecord>,
    #[serde(skip_serializing)]
    subsonic: Option<SubsonicAccount>,
}

impl AccountsState {
    fn lookups_off() -> AccountsState {
        AccountsState {
            providers: Providers::off(),
            ..AccountsState::default()
        }
    }

    fn fold_legacy_subsonic(&mut self) {
        let Some(legacy) = self.subsonic.take() else {
            return;
        };

        if self.subsonic_servers.is_empty() && !legacy.url.trim().is_empty() {
            self.subsonic_servers.push(legacy);
        }
    }
}

impl Default for SessionState {
    fn default() -> Self {
        SessionState {
            volume: 1.0,
            muted: false,
            loop_mode: "off".into(),
            shuffle: false,
            shuffle_mode: ShuffleMode::Random,
            continuation: continuation::Mode::default(),
            last_track: None,
            last_queue: None,
            last_scan: 0,
            update_cache: None,
            update_dismissed: None,
            appimage_menu_declined: false,
            acoustic_pace: HashMap::new(),
            replaygain_pace: 0.0,
            tempo_pace: 0.0,
            romanize_pace: 0.0,
            approved_shaders: BTreeSet::new(),
            approved_plugins: BTreeMap::new(),
        }
    }
}

impl SessionState {
    pub fn loop_mode(&self) -> LoopMode {
        match self.loop_mode.as_str() {
            "all" => LoopMode::All,
            "one" => LoopMode::One,
            _ => LoopMode::Off,
        }
    }

    pub fn set_loop_mode(&mut self, mode: LoopMode) {
        self.loop_mode = match mode {
            LoopMode::Off => "off",
            LoopMode::All => "all",
            LoopMode::One => "one",
        }
        .into();
    }
}

/// Only `lenient::or_default` maps an unknown value to Random; any field holding one needs that
/// read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShuffleMode {
    #[default]
    Random,
    Similar,
    Albums,
}

impl ShuffleMode {
    pub const ALL: [ShuffleMode; 3] = [
        ShuffleMode::Random,
        ShuffleMode::Similar,
        ShuffleMode::Albums,
    ];
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Dark,
    Light,
    #[default]
    System,
}

static THEME: RwLock<Theme> = RwLock::new(Theme::Dark);

/// Cached: the platform read borrows the whole Wayland client, which panics inside window
/// construction.
static OS_APPEARANCE: RwLock<WindowAppearance> = RwLock::new(WindowAppearance::Light);

pub fn theme() -> Theme {
    *THEME.read().unwrap()
}

pub fn set_theme(theme: Theme, cx: &mut App) {
    *THEME.write().unwrap() = theme;
    palette::set_mode(resolve_theme(theme), theme_switch_ease(), cx);
}

fn theme_switch_ease() -> std::time::Duration {
    if reduce_motion() {
        std::time::Duration::ZERO
    } else {
        palette::theme_ease()
    }
}

pub fn set_language(language: Option<&str>, cx: &mut App) {
    rox_i18n::set_locale(language);
    cx.default_global::<LanguageSwitch>().0 += 1;
    cx.refresh_windows();
}

#[derive(Default)]
pub struct LanguageSwitch(pub u64);

impl gpui::Global for LanguageSwitch {}

/// The macOS menu bar is a snapshot AppKit never re-reads.
#[derive(Default)]
pub struct MenuStates(pub u64);

impl gpui::Global for MenuStates {}

fn menu_states_moved(cx: &mut App) {
    cx.default_global::<MenuStates>().0 += 1;
}

fn resolve_theme(theme: Theme) -> palette::Mode {
    match theme {
        Theme::Dark => palette::Mode::Dark,
        Theme::Light => palette::Mode::Light,
        Theme::System => match *OS_APPEARANCE.read().unwrap() {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => palette::Mode::Dark,
            WindowAppearance::Light | WindowAppearance::VibrantLight => palette::Mode::Light,
        },
    }
}

/// The only place the platform read is safe, since the event loop isn't running yet.
pub fn seed_os_appearance(cx: &App) {
    *OS_APPEARANCE.write().unwrap() = cx.window_appearance();
}

pub fn note_os_appearance(appearance: WindowAppearance, cx: &mut App) {
    *OS_APPEARANCE.write().unwrap() = appearance;
    if theme() == Theme::System {
        palette::set_mode(resolve_theme(Theme::System), theme_switch_ease(), cx);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReduceMotion {
    #[default]
    System,
    On,
    Off,
}

pub const SYSTEM_REPORTS_MOTION: bool = cfg!(any(target_os = "linux", target_os = "windows"));

static REDUCE_MOTION: RwLock<ReduceMotion> = RwLock::new(ReduceMotion::System);

static SYSTEM_REDUCES_MOTION: AtomicBool = AtomicBool::new(false);

pub fn reduce_motion_choice() -> ReduceMotion {
    *REDUCE_MOTION.read().unwrap()
}

pub fn reduce_motion() -> bool {
    resolve_reduce_motion(
        reduce_motion_choice(),
        SYSTEM_REDUCES_MOTION.load(Ordering::Relaxed),
    )
}

fn resolve_reduce_motion(choice: ReduceMotion, system: bool) -> bool {
    match choice {
        ReduceMotion::On => true,
        ReduceMotion::Off => false,
        ReduceMotion::System => SYSTEM_REPORTS_MOTION && system,
    }
}

/// How far a transition started at `since` has run, 0 to 1. Reduce Motion lands it at once.
pub fn motion_progress(since: std::time::Instant, secs: f32) -> f32 {
    progress(since.elapsed(), secs, reduce_motion())
}

/// A transition's length, or zero under Reduce Motion.
pub fn motion_length(length: std::time::Duration) -> std::time::Duration {
    if reduce_motion() {
        std::time::Duration::ZERO
    } else {
        length
    }
}

fn progress(elapsed: std::time::Duration, secs: f32, still: bool) -> f32 {
    if still || secs <= 0.0 {
        return 1.0;
    }

    (elapsed.as_secs_f32() / secs).min(1.0)
}

pub fn set_reduce_motion(choice: ReduceMotion, cx: &mut App) {
    *REDUCE_MOTION.write().unwrap() = choice;
    palette::set_still(reduce_motion());
    cx.refresh_windows();
}

pub fn note_system_reduces_motion(reduces: bool, cx: &mut App) {
    let was = SYSTEM_REDUCES_MOTION.swap(reduces, Ordering::Relaxed);
    palette::set_still(reduce_motion());
    if was != reduces && reduce_motion_choice() == ReduceMotion::System {
        cx.refresh_windows();
    }
}

/// Five stars or a 0-10 number in half steps, both over the library's 0-100
/// value.
#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum RatingStyle {
    #[default]
    Stars,
    Numeric,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateCache {
    pub checked_at: u64,
    pub latest: String,
    pub url: String,
}

static RATING_NUMERIC: AtomicBool = AtomicBool::new(false);

pub fn rating_style() -> RatingStyle {
    if RATING_NUMERIC.load(Ordering::Relaxed) {
        RatingStyle::Numeric
    } else {
        RatingStyle::Stars
    }
}

pub fn set_rating_style(style: RatingStyle, cx: &mut App) {
    RATING_NUMERIC.store(style == RatingStyle::Numeric, Ordering::Relaxed);
    cx.refresh_windows();
}

static RATING_DOTS: AtomicBool = AtomicBool::new(false);

pub fn rating_dots() -> bool {
    RATING_DOTS.load(Ordering::Relaxed)
}

pub fn set_rating_dots(on: bool, cx: &mut App) {
    RATING_DOTS.store(on, Ordering::Relaxed);
    cx.refresh_windows();
}

static HIDE_MENUBAR: AtomicBool = AtomicBool::new(false);

pub fn hide_menubar() -> bool {
    HIDE_MENUBAR.load(Ordering::Relaxed)
}

pub fn set_hide_menubar(on: bool, cx: &mut App) {
    HIDE_MENUBAR.store(on, Ordering::Relaxed);
    menu_states_moved(cx);
    cx.refresh_windows();
}

/// Which of the menubar's status-side buttons draw.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct MenubarButtons {
    /// The tasks button.
    pub tasks: bool,
    /// The sleep timer button.
    pub sleep: bool,
    /// The rescan button.
    pub rescan: bool,
}

impl Default for MenubarButtons {
    fn default() -> Self {
        MenubarButtons {
            tasks: true,
            sleep: true,
            rescan: true,
        }
    }
}

impl MenubarButtons {
    const TASKS: u8 = 1;
    const SLEEP: u8 = 2;
    const RESCAN: u8 = 4;

    fn to_bits(self) -> u8 {
        ((self.tasks as u8) * Self::TASKS)
            | ((self.sleep as u8) * Self::SLEEP)
            | ((self.rescan as u8) * Self::RESCAN)
    }

    fn from_bits(bits: u8) -> Self {
        MenubarButtons {
            tasks: bits & Self::TASKS != 0,
            sleep: bits & Self::SLEEP != 0,
            rescan: bits & Self::RESCAN != 0,
        }
    }
}

static MENUBAR_BUTTONS: AtomicU8 =
    AtomicU8::new(MenubarButtons::TASKS | MenubarButtons::SLEEP | MenubarButtons::RESCAN);

pub fn menubar_buttons() -> MenubarButtons {
    MenubarButtons::from_bits(MENUBAR_BUTTONS.load(Ordering::Relaxed))
}

pub fn set_menubar_buttons(buttons: MenubarButtons, cx: &mut App) {
    MENUBAR_BUTTONS.store(buttons.to_bits(), Ordering::Relaxed);
    cx.refresh_windows();
}

static FOLD_CASE: AtomicBool = AtomicBool::new(false);

pub fn fold_case() -> bool {
    FOLD_CASE.load(Ordering::Relaxed)
}

pub fn set_fold_case(on: bool) {
    FOLD_CASE.store(on, Ordering::Relaxed);
}

static SHOW_READINGS: AtomicBool = AtomicBool::new(true);

pub fn show_readings() -> bool {
    SHOW_READINGS.load(Ordering::Relaxed)
}

pub fn set_show_readings(on: bool, cx: &mut App) {
    SHOW_READINGS.store(on, Ordering::Relaxed);
    cx.refresh_windows();
}

pub const DEFAULT_LEADING_ZERO: bool = false;

static LEADING_ZERO: AtomicBool = AtomicBool::new(DEFAULT_LEADING_ZERO);

pub fn leading_zero() -> bool {
    LEADING_ZERO.load(Ordering::Relaxed)
}

pub fn set_leading_zero(on: bool, cx: &mut App) {
    LEADING_ZERO.store(on, Ordering::Relaxed);
    for window in cx.windows() {
        window.update(cx, |_, window, _| window.refresh()).ok();
    }
}

static OS_DECORATIONS: AtomicBool = AtomicBool::new(true);

pub fn os_decorations() -> bool {
    OS_DECORATIONS.load(Ordering::Relaxed)
}

pub fn window_decorations() -> WindowDecorations {
    if os_decorations() {
        WindowDecorations::Server
    } else {
        WindowDecorations::Client
    }
}

pub fn set_os_decorations(on: bool) {
    OS_DECORATIONS.store(on, Ordering::Relaxed);
}

static BARE_CHILD_WINDOWS: AtomicBool = AtomicBool::new(false);

pub fn bare_child_windows() -> bool {
    BARE_CHILD_WINDOWS.load(Ordering::Relaxed)
}

pub fn set_bare_child_windows(on: bool) {
    BARE_CHILD_WINDOWS.store(on, Ordering::Relaxed);
}

pub fn child_window_decorations() -> WindowDecorations {
    if !os_decorations() && bare_child_windows() {
        WindowDecorations::Client
    } else {
        WindowDecorations::Server
    }
}

static CHILD_TITLEBAR: AtomicBool = AtomicBool::new(true);

pub fn child_titlebar() -> bool {
    CHILD_TITLEBAR.load(Ordering::Relaxed)
}

pub fn set_child_titlebar(on: bool) {
    CHILD_TITLEBAR.store(on, Ordering::Relaxed);
}

/// Rox's own window buttons: flat icons or macOS traffic lights.
#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ChromeStyle {
    #[default]
    Icons,
    Traffic,
}

/// Which end of the fallback titlebar the buttons sit at.
#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ChromeSide {
    Left,
    #[default]
    Right,
}

static CHROME_STYLE: AtomicU8 = AtomicU8::new(ChromeStyle::Icons as u8);
static CHROME_SIDE: AtomicU8 = AtomicU8::new(ChromeSide::Right as u8);

pub fn chrome_style() -> ChromeStyle {
    match CHROME_STYLE.load(Ordering::Relaxed) {
        1 => ChromeStyle::Traffic,
        _ => ChromeStyle::Icons,
    }
}

pub fn set_chrome_style(style: ChromeStyle) {
    CHROME_STYLE.store(style as u8, Ordering::Relaxed);
}

pub fn chrome_side() -> ChromeSide {
    match CHROME_SIDE.load(Ordering::Relaxed) {
        0 => ChromeSide::Left,
        _ => ChromeSide::Right,
    }
}

pub fn set_chrome_side(side: ChromeSide) {
    CHROME_SIDE.store(side as u8, Ordering::Relaxed);
}

static RESIZE_BORDER: AtomicBool = AtomicBool::new(true);

pub fn resize_border() -> bool {
    RESIZE_BORDER.load(Ordering::Relaxed)
}

pub fn set_resize_border(on: bool) {
    RESIZE_BORDER.store(on, Ordering::Relaxed);
}

pub fn seams() -> bool {
    rox_dock::resizable::seams()
}

pub fn set_seams(on: bool, cx: &mut App) {
    rox_dock::resizable::set_seams(on);
    cx.refresh_windows();
}

pub fn design_mode() -> bool {
    rox_dock::design_mode()
}

pub fn set_design_mode(on: bool, cx: &mut App) {
    rox_dock::set_design_mode(on);
    // As an effect: the window the toggle came from is mid-update, so its handle can't be reached.
    cx.refresh_windows();
    menu_states_moved(cx);
}

pub fn resize_lock() -> bool {
    rox_dock::resize_lock()
}

pub fn set_resize_lock(on: bool, cx: &mut App) {
    rox_dock::set_resize_lock(on);
    cx.refresh_windows();
}

static QUIT_TO_TRAY: AtomicBool = AtomicBool::new(false);

pub fn quit_to_tray() -> bool {
    QUIT_TO_TRAY.load(Ordering::Relaxed)
}

pub fn set_quit_to_tray(on: bool, cx: &mut App) {
    QUIT_TO_TRAY.store(on, Ordering::Relaxed);
    menu_states_moved(cx);
}

static TRACK_NOTIFICATIONS: AtomicBool = AtomicBool::new(false);

pub fn track_notifications() -> bool {
    TRACK_NOTIFICATIONS.load(Ordering::Relaxed)
}

pub fn set_track_notifications(on: bool) {
    TRACK_NOTIFICATIONS.store(on, Ordering::Relaxed);
}

static PLUGINS_ENABLED: AtomicBool = AtomicBool::new(false);

pub fn plugins_enabled() -> bool {
    PLUGINS_ENABLED.load(Ordering::Relaxed)
}

pub fn set_plugins_enabled(on: bool, cx: &mut App) {
    PLUGINS_ENABLED.store(on, Ordering::Relaxed);
    cx.refresh_windows();
}

static PLUGIN_FAVOURITES: AtomicBool = AtomicBool::new(false);

pub fn plugin_favourites() -> bool {
    PLUGIN_FAVOURITES.load(Ordering::Relaxed)
}

pub fn set_plugin_favourites(on: bool, cx: &mut App) {
    PLUGIN_FAVOURITES.store(on, Ordering::Relaxed);
    cx.refresh_windows();
}

static UNKNOWN_PLUGIN: RwLock<Option<String>> = RwLock::new(None);

pub fn unknown_plugin() -> Option<String> {
    UNKNOWN_PLUGIN.read().unwrap().clone()
}

pub fn set_unknown_plugin(id: Option<String>) {
    *UNKNOWN_PLUGIN.write().unwrap() = id;
}

/// Empty entries are dropped, so a stray separator doesn't add the working directory to the search.
pub fn split_folders(text: &str) -> Vec<PathBuf> {
    std::env::split_paths(text.trim())
        .filter_map(|dir| {
            let dir = dir.to_str()?.trim();
            (!dir.is_empty()).then(|| PathBuf::from(dir))
        })
        .collect()
}

static ACOUSTIC_ANALYSIS: AtomicBool = AtomicBool::new(false);

pub fn acoustic_analysis() -> bool {
    ACOUSTIC_ANALYSIS.load(Ordering::Relaxed)
}

pub fn set_acoustic_analysis(on: bool, cx: &mut App) {
    ACOUSTIC_ANALYSIS.store(on, Ordering::Relaxed);
    cx.refresh_windows();
}

static TEMPO_ANALYSIS: AtomicBool = AtomicBool::new(false);

pub fn tempo_analysis() -> bool {
    TEMPO_ANALYSIS.load(Ordering::Relaxed)
}

pub fn set_tempo_analysis(on: bool, cx: &mut App) {
    TEMPO_ANALYSIS.store(on, Ordering::Relaxed);
    cx.refresh_windows();
}

static GAIN_MODE: AtomicU8 = AtomicU8::new(0);

pub fn gain_mode() -> GainModeSetting {
    match GAIN_MODE.load(Ordering::Relaxed) {
        1 => GainModeSetting::Track,
        2 => GainModeSetting::Album,
        _ => GainModeSetting::Off,
    }
}

pub fn set_gain_mode(mode: GainModeSetting, cx: &mut App) {
    GAIN_MODE.store(
        match mode {
            GainModeSetting::Off => 0,
            GainModeSetting::Track => 1,
            GainModeSetting::Album => 2,
        },
        Ordering::Relaxed,
    );
    cx.refresh_windows();
}

static ACOUSTIC_DESCRIBED: AtomicBool = AtomicBool::new(false);

pub fn similarity_ready() -> bool {
    acoustic_analysis() && ACOUSTIC_DESCRIBED.load(Ordering::Relaxed)
}

pub fn set_acoustic_described(described: bool, cx: &mut App) {
    if ACOUSTIC_DESCRIBED.swap(described, Ordering::Relaxed) == described {
        return;
    }
    cx.refresh_windows();
}

static APP_FONT: RwLock<Option<SharedString>> = RwLock::new(None);

pub fn app_font() -> Option<SharedString> {
    APP_FONT.read().unwrap().clone()
}

pub fn set_app_font(font: Option<String>, cx: &mut App) {
    *APP_FONT.write().unwrap() = font.map(SharedString::from);
    cx.refresh_windows();
}

pub const DEFAULT_CROSSFADE_SECS: f32 = 4.0;

pub const DEFAULT_STEP_MS: f32 = 25.0;

pub const STEP_MS_MIN: f32 = 1.0;
pub const STEP_MS_MAX: f32 = 5000.0;

pub const DEFAULT_STEP_PREVIEW_MS: f32 = 100.0;

pub const STEP_PREVIEW_MS_MIN: f32 = 10.0;
pub const STEP_PREVIEW_MS_MAX: f32 = STEP_MS_MAX;

/// Fifteen minutes, about 36 MB at 320 kbps.
pub const DEFAULT_LIVE_BUFFER_SECS: u32 = 900;

pub const LIVE_BUFFER_SECS_MIN: u32 = 30;
pub const LIVE_BUFFER_SECS_MAX: u32 = 43200;

pub fn clamp_live_buffer_secs(secs: u32) -> u32 {
    secs.clamp(LIVE_BUFFER_SECS_MIN, LIVE_BUFFER_SECS_MAX)
}

pub const MARGIN_MAX: f32 = 24.0;
pub const PADDING_MAX: f32 = 24.0;
pub const ROUNDING_MAX: f32 = 24.0;
pub const BORDER_MAX: f32 = 6.0;

fn clamp_knob(value: f32, max: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, max)
    } else {
        0.0
    }
}

/// ADR 13's frame knobs in px, the defaults every panel's `PanelTheme` can
/// override.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct Frame {
    pub margin: Sides,
    pub padding: Sides,
    pub rounding: f32,
    pub border: Sides,
}

impl Frame {
    pub const DEFAULT: Frame = Frame {
        margin: Sides::ZERO,
        padding: Sides::ZERO,
        rounding: 0.0,
        border: Sides::ZERO,
    };

    pub fn clamped(self) -> Frame {
        Frame {
            margin: self.margin.clamped(MARGIN_MAX),
            padding: self.padding.clamped(PADDING_MAX),
            rounding: clamp_knob(self.rounding, ROUNDING_MAX),
            border: self.border.clamped(BORDER_MAX),
        }
    }
}

impl Default for Frame {
    fn default() -> Self {
        Frame::DEFAULT
    }
}

static FRAME: RwLock<Frame> = RwLock::new(Frame::DEFAULT);

pub fn app_frame() -> Frame {
    *FRAME.read().unwrap()
}

pub fn set_app_frame(frame: Frame, cx: &mut App) {
    *FRAME.write().unwrap() = frame.clamped();
    cx.refresh_windows();
}

/// How the quick-play modal draws its result list.
#[derive(Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct QuickPlayConfig {
    /// Show a cover thumbnail at the left of each result.
    pub show_cover: bool,
    /// Show the artist and album line under each title.
    pub show_subtitle: bool,
    /// Show each result's duration on the right.
    pub show_duration: bool,
    /// Give each result row more height.
    pub comfortable: bool,
}

impl Default for QuickPlayConfig {
    fn default() -> Self {
        QuickPlayConfig {
            show_cover: false,
            show_subtitle: true,
            show_duration: true,
            comfortable: false,
        }
    }
}

/// What an asset file holds, worked out from its extension.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum AssetKind {
    /// A still or animated image.
    #[default]
    Image,
    /// A TrueType or OpenType font.
    Font,
}

/// One file the workspace carries.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct Asset {
    /// What configs reference. Unique in the workspace.
    pub id: String,
    /// The file's name under `assets/`. Flat, no separators.
    pub file: String,
    /// What the file holds, from its extension.
    pub kind: AssetKind,
    /// The file's SHA-256 in lowercase hex.
    pub sha256: String,
    /// The file's size.
    pub bytes: u64,
}

/// One image a shader samples via `// @asset name: file`. The bytes live in
/// the workspace's asset table.
///
/// Assets never gate: approval is over code, and an image can't run anything
/// (ADR 23).
#[derive(Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct ShaderAsset {
    /// The flat filename the shader's `// @asset` line declares.
    pub file: String,
    /// The workspace asset holding the bytes.
    pub asset: String,
    /// Version 1 only. Read so an old bundle can be drained, never written.
    #[serde(skip_serializing)]
    pub data: String,
}

impl ShaderAsset {
    pub fn decode(&self) -> Result<Vec<u8>, String> {
        BASE64
            .decode(self.data.as_bytes())
            .map_err(|err| err.to_string())
    }
}

/// One shader in a workspace's pool. The inline source is canonical; the
/// path is a local hot-reload bookmark that export scrubs.
#[derive(Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct NamedShader {
    /// Unique within a pool; the last entry wins on a repeat.
    pub name: String,
    /// The fragment stage: a `fs_user(uv)` definition and whatever it calls.
    pub source: String,
    /// The ejected working copy, for hot reload. None in exported bundles.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<PathBuf>,
    /// The images the source declares with `// @asset`.
    #[serde(
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "lenient::vec"
    )]
    pub assets: Vec<ShaderAsset>,
}

/// The whole-window post-process shader.
#[derive(Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct PostShaderConfig {
    /// Whether the pass runs at all.
    pub enabled: bool,
    /// The WGSL fragment source file, absolute.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<PathBuf>,
    /// The fragment stage inline, so it travels in a bundle. Empty falls back
    /// to reading `path` at startup.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub source: String,
    /// A pool entry by name, which wins over the inline source. A name that
    /// resolves to nothing runs nothing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Whether child windows get the shader too. The confirm dialog stays
    /// bare either way, so a hostile shader can't hide the way out.
    pub all_windows: bool,
    /// Signal routes into the sixteen slots. Empty fills signal i into slot
    /// i; any route replaces that fill, so unrouted slots read zero.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub routes: Vec<Route>,
    /// Hand-set slot values, read where nothing is routed. A route on the
    /// same slot wins.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub manual: Vec<(u8, f32)>,
    /// Keep drawing while the audio is silent. The clock only advances with
    /// the signal feed either way.
    pub run_when_idle: bool,
}

impl PostShaderConfig {
    pub fn configured(&self) -> bool {
        self.enabled || !self.source.is_empty() || self.name.is_some() || self.path.is_some()
    }
}

// These three start empty and `note_loaded` fills them at startup. Loading the settings here
// instead would have every test that touches them read the real data folder.
static APPROVED_SHADERS: LazyLock<RwLock<BTreeSet<String>>> =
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

static APPROVED_PLUGINS: LazyLock<RwLock<BTreeMap<String, String>>> =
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

fn take_approval(kind: Kind, id: &str) {
    APPROVED_PLUGINS.write().unwrap().remove(&kind.name(id));
}

fn forget_plugin_in(s: &mut Settings, kind: Kind, id: &str) {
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

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BackdropVisualConfig {
    #[serde(skip)]
    pub enabled: bool,
    #[serde(skip)]
    pub strength: f32,
    pub scale: f32,
    pub fps: u32,
    pub beat_sensitivity: f32,
    pub hard_cuts: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation_folder: Option<String>,
    #[serde(skip)]
    pub flip_horizontal: bool,
    #[serde(skip)]
    pub flip_vertical: bool,
    pub favorites_only: bool,
    pub locked: bool,
    pub duration_secs: f64,
    #[serde(skip)]
    pub color: MilkdropColor,
    pub fade: bool,
    pub fade_secs: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset: Option<PathBuf>,
}

/// How a Milkdrop frame's colours are treated before they reach the screen.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum MilkdropColor {
    /// The preset's own colours, whatever the theme.
    Preset,
    /// The preset's own colours, lightness inverted on the light theme.
    #[default]
    Theme,
    /// Lightness mapped onto a ramp from the theme's background to its accent.
    Palette,
    /// A ramp through the playing cover's dominant colour, or the accent
    /// while nothing plays.
    Cover,
}

pub const BACKDROP_VISUAL_DURATION: f64 = 30.0;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MilkdropSettings {
    pub favorites: Vec<PathBuf>,
    pub roots: Vec<PathBuf>,
}

pub const BACKDROP_VISUAL_STRENGTH: f32 = 0.35;

pub const BACKDROP_VISUAL_SCALE: f32 = 0.5;

pub const BACKDROP_VISUAL_FADE_SECS: f32 = 0.7;
pub const BACKDROP_VISUAL_FADE_MAX: f32 = 5.0;

pub const BACKDROP_VISUAL_FPS: u32 = 30;

pub const BACKDROP_VISUAL_FPS_MIN: u32 = 10;
pub const BACKDROP_VISUAL_FPS_MAX: u32 = 240;

impl Default for BackdropVisualConfig {
    fn default() -> Self {
        BackdropVisualConfig {
            enabled: false,
            strength: BACKDROP_VISUAL_STRENGTH,
            scale: BACKDROP_VISUAL_SCALE,
            fps: BACKDROP_VISUAL_FPS,
            beat_sensitivity: 1.0,
            hard_cuts: true,
            rotation_folder: None,
            flip_horizontal: false,
            flip_vertical: false,
            favorites_only: false,
            locked: true,
            duration_secs: BACKDROP_VISUAL_DURATION,
            color: MilkdropColor::default(),
            fade: true,
            fade_secs: BACKDROP_VISUAL_FADE_SECS,
            preset: None,
        }
    }
}

impl BackdropVisualConfig {
    pub fn with_look(mut self, look: &MilkdropLook) -> BackdropVisualConfig {
        self.enabled = look.enabled;
        self.strength = look.strength;
        self.color = look.color;
        self.flip_horizontal = look.flip_horizontal;
        self.flip_vertical = look.flip_vertical;
        self.clamped()
    }

    pub fn look(&self) -> MilkdropLook {
        MilkdropLook {
            enabled: self.enabled,
            strength: self.strength,
            color: self.color,
            flip_horizontal: self.flip_horizontal,
            flip_vertical: self.flip_vertical,
        }
    }

    fn clamped(mut self) -> BackdropVisualConfig {
        self.strength = if self.strength.is_finite() {
            self.strength.clamp(0.0, 1.0)
        } else {
            BACKDROP_VISUAL_STRENGTH
        };
        self.scale = if self.scale.is_finite() {
            self.scale.clamp(0.1, 1.0)
        } else {
            BACKDROP_VISUAL_SCALE
        };
        // Zero or NaN in projectM's timer is a preset switch every frame.
        self.duration_secs = if self.duration_secs.is_finite() {
            self.duration_secs.clamp(1.0, 120.0)
        } else {
            BACKDROP_VISUAL_DURATION
        };
        self.beat_sensitivity = if self.beat_sensitivity.is_finite() {
            self.beat_sensitivity.clamp(0.0, 5.0)
        } else {
            1.0
        };
        // Feeds a Duration, which panics on a negative or NaN.
        self.fade_secs = if self.fade_secs.is_finite() {
            self.fade_secs.clamp(0.0, BACKDROP_VISUAL_FADE_MAX)
        } else {
            BACKDROP_VISUAL_FADE_SECS
        };

        self.fps = if self.fps == 0 {
            BACKDROP_VISUAL_FPS
        } else {
            self.fps
                .clamp(BACKDROP_VISUAL_FPS_MIN, BACKDROP_VISUAL_FPS_MAX)
        };
        self
    }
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

/// Last.fm binds a session to the api key that authorized it.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LastfmSession {
    pub key: String,
    pub username: String,
}

impl LastfmSession {
    fn connected(&self) -> bool {
        !self.key.is_empty()
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Lastfm {
    pub api_key: String,
    pub api_secret: String,
    pub sessions: BTreeMap<String, LastfmSession>,
    pub imported: BTreeMap<String, i64>,
    #[serde(skip_serializing)]
    session_key: String,
    #[serde(skip_serializing)]
    username: String,
    #[serde(skip_serializing)]
    scrobbling: Option<bool>,
    pub love_favourites: bool,
    #[serde(skip_serializing)]
    threshold: Option<f32>,
}

pub fn clamp_threshold(threshold: f32) -> f32 {
    if threshold.is_finite() {
        threshold.clamp(0.1, 1.0)
    } else {
        0.5
    }
}

const UNATTRIBUTED: &str = "";

impl Lastfm {
    /// A present but empty entry is a recorded refusal, so a launch never retries a session that
    /// isn't its own.
    pub fn session(&self, api_key: &str) -> Option<&LastfmSession> {
        if api_key.is_empty() {
            return None;
        }
        match self.sessions.get(api_key) {
            Some(session) => session.connected().then_some(session),
            None => self.sessions.get(UNATTRIBUTED).filter(|s| s.connected()),
        }
    }

    pub fn username(&self, api_key: &str) -> &str {
        self.session(api_key).map_or("", |s| s.username.as_str())
    }

    pub fn connected_elsewhere(&self, api_key: &str) -> bool {
        self.sessions
            .iter()
            .any(|(key, session)| key != api_key && session.connected())
    }

    pub fn connect(&mut self, api_key: &str, key: String, username: String) {
        self.sessions
            .insert(api_key.to_string(), LastfmSession { key, username });
    }

    pub fn clear_session(&mut self, api_key: &str) {
        if api_key.is_empty() {
            return;
        }
        self.sessions
            .insert(api_key.to_string(), LastfmSession::default());
    }

    pub fn attribute(&mut self, api_key: &str) -> bool {
        if api_key.is_empty() || self.sessions.contains_key(api_key) {
            return false;
        }
        let Some(session) = self.sessions.remove(UNATTRIBUTED) else {
            return false;
        };
        self.sessions.insert(api_key.to_string(), session);
        true
    }

    pub fn imported_through(&self, user: &str) -> Option<i64> {
        self.imported.get(&user.to_lowercase()).copied()
    }

    pub fn note_import(&mut self, user: &str, through: i64) {
        let slot = self.imported.entry(user.to_lowercase()).or_default();
        *slot = (*slot).max(through);
    }

    pub fn forget_imports(&mut self) {
        self.imported.clear();
    }

    fn fold_legacy_session(&mut self) {
        let (key, username) = (
            std::mem::take(&mut self.session_key),
            std::mem::take(&mut self.username),
        );
        if key.is_empty() || !self.sessions.is_empty() {
            return;
        }
        self.sessions
            .insert(UNATTRIBUTED.to_string(), LastfmSession { key, username });
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ListenBrainz {
    pub token: String,
    pub username: Option<String>,
    pub url: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LibreFm {
    pub session_key: String,
    pub username: String,
}

/// Stored in the clear because the protocol derives a per-request token from it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SubsonicAccount {
    pub enabled: bool,
    pub name: String,
    pub url: String,
    pub user: String,
    pub password: String,
    pub last_sync: i64,
    pub report_plays: bool,
    pub sync_at_launch: bool,
}

/// By hand so an account saved before `report_plays` or `sync_at_launch` existed reads them as on.
impl Default for SubsonicAccount {
    fn default() -> Self {
        SubsonicAccount {
            enabled: false,
            name: String::new(),
            url: String::new(),
            user: String::new(),
            password: String::new(),
            last_sync: 0,
            report_plays: true,
            sync_at_launch: true,
        }
    }
}

impl SubsonicAccount {
    pub fn label(&self) -> String {
        let name = self.name.trim();
        if !name.is_empty() {
            return name.to_string();
        }

        let url = self.url.trim();
        let rest = url.split_once("://").map_or(url, |(_, rest)| rest);

        rest.split(['/', '?', '#'])
            .next()
            .unwrap_or_default()
            .to_string()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PluginRecord {
    pub id: String,
    pub kind: Kind,
    pub enabled: bool,
    pub label: String,
    pub hash: String,
    pub approved_manifest: serde_json::Value,
    pub sandbox: String,
    pub scrobble: bool,
    pub lyrics: bool,
    pub metadata: bool,
    pub artist: bool,
    pub synced: Vec<SyncedCollection>,
    pub config: serde_json::Value,
    pub sandbox_note_hidden: bool,
}

impl PluginRecord {
    pub fn is(&self, kind: Kind, id: &str) -> bool {
        self.kind == kind && self.id == id
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncedCollection {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub kind: String,
    pub art: String,
    pub token: String,
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LyricsSave {
    Tag,
    Sidecar,
    #[default]
    Store,
}

pub fn lyrics_dir() -> PathBuf {
    data_dir().join("lyrics")
}

pub fn artists_dir() -> PathBuf {
    data_dir().join("artists")
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Providers {
    pub lrclib: bool,
    #[serde(deserialize_with = "lenient::or_default")]
    pub lyrics_save: LyricsSave,
    pub musicbrainz: bool,
    pub itunes: bool,
    pub deezer: bool,
    pub lastfm_art: bool,
    pub artist: bool,
    pub acoustid: bool,
    pub acoustid_key: String,
}

impl Providers {
    fn off() -> Providers {
        Providers {
            lrclib: false,
            musicbrainz: false,
            itunes: false,
            deezer: false,
            lastfm_art: false,
            artist: false,
            acoustid: false,
            ..Providers::default()
        }
    }
}

impl Default for Providers {
    fn default() -> Self {
        Providers {
            lrclib: true,
            lyrics_save: LyricsSave::default(),
            musicbrainz: true,
            itunes: true,
            deezer: true,
            lastfm_art: true,
            artist: true,
            acoustid: true,
            acoustid_key: String::new(),
        }
    }
}

pub fn eq_presets_dir() -> PathBuf {
    data_dir().join("eq").join("presets")
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EqSettings {
    pub enabled: bool,
    pub gains: Vec<f32>,
    #[serde(default)]
    pub freqs: Vec<f32>,
    #[serde(default)]
    pub qs: Vec<f32>,
    #[serde(default, deserialize_with = "lenient::or_default")]
    pub analyzer: AnalyzerStyle,
    /// Snapped to a power of two on read, so a hand-edited value can't panic the window.
    pub fft_size: usize,
    #[serde(default)]
    pub convolver: ConvolverSettings,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AnalyzerStyle {
    #[default]
    Wave,
    Bars,
    Off,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConvolverSettings {
    pub enabled: bool,
    pub profile: rox_playback::convolver::BuiltinHesuviProfile,
    pub ir_path: Option<String>,
    pub mode: rox_playback::convolver::ConvolverMode,
    pub wet: f32,
    pub gain_db: f32,
    pub stereo_width: f32,
    pub crossfeed: f32,
    pub channel_gains_db: Vec<f32>,
}

impl Default for ConvolverSettings {
    fn default() -> Self {
        ConvolverSettings {
            enabled: false,
            profile: rox_playback::convolver::BuiltinHesuviProfile::None,
            ir_path: None,
            mode: rox_playback::convolver::ConvolverMode::default(),
            wet: 1.0,
            gain_db: 0.0,
            stereo_width: 1.0,
            crossfeed: 0.0,
            channel_gains_db: vec![0.0; 7],
        }
    }
}

impl Default for EqSettings {
    fn default() -> Self {
        EqSettings {
            enabled: false,
            gains: vec![0.0; rox_playback::eq::BANDS],
            freqs: rox_playback::eq::BAND_HZ.to_vec(),
            qs: vec![rox_playback::eq::Q_DEFAULT; rox_playback::eq::BANDS],
            analyzer: AnalyzerStyle::default(),
            fft_size: 8192,
            convolver: ConvolverSettings::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReplayGainSettings {
    #[serde(deserialize_with = "lenient::or_default")]
    pub mode: GainModeSetting,
    pub preamp_db: f32,
    pub fallback_db: f32,
    #[serde(deserialize_with = "lenient::or_default")]
    pub save: ReplayGainSave,
    pub auto: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReplayGainSave {
    #[default]
    Database,
    Tags,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AcousticSave {
    #[default]
    Database,
    Tags,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GainModeSetting {
    #[default]
    Off,
    Track,
    Album,
}

impl ReplayGainSettings {
    pub fn rule(&self) -> rox_playback::gain::GainRule {
        use rox_playback::gain::GainMode;
        rox_playback::gain::GainRule {
            mode: match self.mode {
                GainModeSetting::Off => GainMode::Off,
                GainModeSetting::Track => GainMode::Track,
                GainModeSetting::Album => GainMode::Album,
            },
            preamp_db: self.preamp_db,
            fallback_db: self.fallback_db,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OutputSettings {
    pub exclusive: bool,
    pub device: Option<String>,
    pub exclusive_device: Option<String>,
    #[serde(default)]
    pub rate: Option<u32>,
    #[serde(default)]
    pub format: Option<String>,
    #[serde(default)]
    pub period_ms: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BroadcastSettings {
    pub enabled: bool,
    pub host: String,
    pub port: u16,
    pub mount: String,
    pub user: String,
    pub password: String,
    pub name: String,
    pub bitrate: u32,
}

impl Default for BroadcastSettings {
    fn default() -> Self {
        BroadcastSettings {
            enabled: false,
            host: String::new(),
            port: 8000,
            mount: "/rox".into(),
            user: "source".into(),
            password: String::new(),
            name: String::new(),
            bitrate: 192,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CaptureSettings {
    pub enabled: bool,
    pub folder: PathBuf,
    pub pattern: String,
    pub album: String,
}

impl Default for CaptureSettings {
    fn default() -> Self {
        CaptureSettings {
            enabled: false,
            // Empty until a read fills it in, since the default reads user-dirs.dirs and serde
            // builds a default even for a file that names the folder.
            folder: PathBuf::new(),
            pattern: DEFAULT_CAPTURE_PATTERN.to_string(),
            album: String::new(),
        }
    }
}

pub const DEFAULT_CAPTURE_PATTERN: &str = "%station%/%artist% - %title%";

impl CaptureSettings {
    pub fn parsed_pattern<F: PatternField>(&self) -> Pattern<F> {
        if let Ok(pattern) = pattern::parse(&self.pattern) {
            return pattern;
        }

        log::warn!(
            "capture: {:?} is not a pattern, using the default",
            self.pattern
        );

        pattern::parse(DEFAULT_CAPTURE_PATTERN).expect("the default capture pattern parses")
    }
}

pub fn default_capture_folder() -> PathBuf {
    dirs::audio_dir()
        .map(|dir| dir.join("rox Captures"))
        .unwrap_or_else(|| data_dir_unmade().join("captures"))
}

pub const DEFAULT_PRESENCE_FIRST_LINE: &str = "%artist% - %title%";

pub const DEFAULT_PRESENCE_SECOND_LINE: &str = "%album%";

pub const DEFAULT_PRESENCE_HOVER: &str = "%format%";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiscordStatusLine {
    App,
    #[default]
    First,
    Second,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscordSettings {
    pub enabled: bool,
    pub show_lastfm_button: bool,
    pub show_youtube_button: bool,
    pub first_line: String,
    pub second_line: String,
    pub hover_line: String,
    #[serde(deserialize_with = "lenient::or_default")]
    pub status_line: DiscordStatusLine,
}

impl Default for DiscordSettings {
    fn default() -> Self {
        DiscordSettings {
            enabled: false,
            show_lastfm_button: true,
            show_youtube_button: true,
            first_line: DEFAULT_PRESENCE_FIRST_LINE.to_string(),
            second_line: DEFAULT_PRESENCE_SECOND_LINE.to_string(),
            hover_line: DEFAULT_PRESENCE_HOVER.to_string(),
            status_line: DiscordStatusLine::First,
        }
    }
}

/// A named dock layout preset. The dump stays raw JSON so the file loads
/// when the layout schema moves.
#[derive(Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct NamedLayout {
    pub name: String,
    pub dump: serde_json::Value,
    /// The window size the preset restores to. None keeps the current size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<LayoutSize>,
}

/// A single configured panel saved under a name. Raw JSON keeps rox-core off
/// the dock crate.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PanelPreset {
    pub name: String,
    /// The dock's `PanelState` as JSON.
    pub panel: serde_json::Value,
}

impl PanelPreset {
    pub fn panel_name(&self) -> Option<&str> {
        self.panel.get("panel_name")?.as_str()
    }
}

/// A window size in logical pixels.
#[derive(Clone, Copy, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct LayoutSize {
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct LayoutEdit {
    pub dump: serde_json::Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<LayoutSize>,
}

pub const WORKSPACE_VERSION: u32 = 2;

/// A shareable workspace: layouts, palettes, pools, and appearance. Machine
/// and account state stays out, so a bundle travels as pure look.
#[derive(Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct WorkspaceBundle {
    /// Format version; a reader refuses a bundle from a newer format.
    pub version: u32,
    /// The bundle's name. Empty falls back to the file stem.
    pub name: String,
    /// The layout presets, each a named dock dump.
    #[serde(
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "lenient::vec"
    )]
    pub layouts: Vec<NamedLayout>,
    /// The panel presets. In the bundle because they can name pool shaders.
    #[serde(
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "lenient::vec"
    )]
    pub panel_presets: Vec<PanelPreset>,
    /// The mini-player button's primary layout, by preset name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub primary_layout: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mini_layout: Option<String>,
    /// Role name to `#rrggbb`. Empty means the designed defaults.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub palette_dark: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub palette_light: BTreeMap<String, String>,
    /// The signal pool the looks route from. An apply replaces it wholesale.
    #[serde(
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "lenient::vec"
    )]
    pub signals: Vec<Signal>,
    /// The named WGSL the looks point into. An apply replaces it wholesale.
    #[serde(
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "lenient::vec"
    )]
    pub shaders: Vec<NamedShader>,
    /// The files the workspace carries, each under `assets/` in its archive.
    #[serde(
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "lenient::vec"
    )]
    pub assets: Vec<Asset>,
    /// Who made this workspace and what it is.
    #[serde(skip_serializing_if = "WorkspaceMeta::is_empty")]
    pub meta: WorkspaceMeta,
    /// The whole-window shader. None applies as disabled, never as "leave
    /// what's there".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub post_shader: Option<PostShaderConfig>,
    /// The shader over the backdrop and under the panels. None means a bare
    /// backdrop.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backdrop_shader: Option<PostShaderConfig>,
    /// A renderer drawing the backdrop, over the cover and under the
    /// backdrop shader. None means none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backdrop_renderer: Option<BackdropRendererConfig>,
    /// The appearance knobs.
    pub appearance: AppearanceBundle,
    /// The plugins and renderers the layouts, panel presets and backdrop
    /// use, each as `<kind>/<id>`, worked out on save. Applying names the
    /// ones not running; the panels still restore without them.
    #[serde(
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "lenient::vec"
    )]
    pub requires: Vec<String>,
}

impl Default for WorkspaceBundle {
    fn default() -> Self {
        WorkspaceBundle {
            version: WORKSPACE_VERSION,
            name: String::new(),
            layouts: Vec::new(),
            panel_presets: Vec::new(),
            primary_layout: None,
            mini_layout: None,
            palette_dark: BTreeMap::new(),
            palette_light: BTreeMap::new(),
            signals: Vec::new(),
            shaders: Vec::new(),
            assets: Vec::new(),
            meta: WorkspaceMeta::default(),
            post_shader: None,
            backdrop_shader: None,
            backdrop_renderer: None,
            appearance: AppearanceBundle::default(),
            requires: Vec::new(),
        }
    }
}

const PLUGIN_OWNER: &str = "plugin:";

/// The Renderer panel's `panel_name`: its owner names a renderer, as a canvas target's does.
pub const RENDERER_PANEL: &str = "renderer";

fn owner_id(owner: Option<&serde_json::Value>) -> Option<&str> {
    owner?
        .as_str()?
        .strip_prefix(PLUGIN_OWNER)
        .filter(|id| !id.is_empty())
}

/// Every owner reads `plugin:<id>` whatever its kind, so where it sits decides which kind it names.
fn collect_owners(value: &serde_json::Value, out: &mut BTreeSet<String>) {
    match value {
        serde_json::Value::Object(map) => {
            let target = map.get("kind").and_then(|kind| kind.as_str()) == Some("target");
            let renderer_panel =
                map.get("panel_name").and_then(|name| name.as_str()) == Some(RENDERER_PANEL);

            if let Some(id) = owner_id(map.get("owner")) {
                let kind = match target {
                    true => Kind::Renderer,
                    false => Kind::Plugin,
                };
                out.insert(kind.name(id));
            }

            let info = map.get("info");
            if renderer_panel
                && let Some(id) = owner_id(info.and_then(|info| info.pointer("/panel/owner")))
            {
                out.insert(Kind::Renderer.name(id));
            }

            map.iter()
                .filter(|(key, _)| !(renderer_panel && *key == "info"))
                .for_each(|(_, child)| collect_owners(child, out));
        }

        serde_json::Value::Array(items) => items.iter().for_each(|v| collect_owners(v, out)),

        _ => {}
    }
}

/// A test holds `assets/workspace.schema.json` to this output.
pub fn workspace_schema() -> serde_json::Value {
    let mut schema = serde_json::to_value(schemars::schema_for!(WorkspaceBundle))
        .expect("schema serializes: it is built from plain maps");
    if let Some(root) = schema.as_object_mut() {
        root.insert(
            "required".into(),
            serde_json::json!(["version", "name", "appearance"]),
        );
    }
    schema
}

/// The card on a workspace. Free text throughout; empty means unset.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct WorkspaceMeta {
    /// Who made it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub author: String,
    /// What the look is going for.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Where to find it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub website: String,
    /// The author's own version string, unrelated to the file format's.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub version: String,
    /// The terms it's shared under.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub license: String,
    /// When it was first exported, ISO `YYYY-MM-DD`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub created: String,
    /// When it was last exported, same shape.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub updated: String,
    /// Screenshots of the look, each a file under `previews/` in the
    /// archive. A list that doesn't read costs only itself.
    #[serde(
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "rox_package::preview::lenient"
    )]
    pub previews: Vec<rox_package::preview::Preview>,
}

impl WorkspaceMeta {
    pub fn is_empty(&self) -> bool {
        self.author.is_empty()
            && self.description.is_empty()
            && self.website.is_empty()
            && self.version.is_empty()
            && self.license.is_empty()
            && self.created.is_empty()
            && self.updated.is_empty()
            && self.previews.is_empty()
    }

    pub fn stamp(&mut self, today: &str) {
        if self.created.is_empty() {
            self.created = today.to_string();
        }
        self.updated = today.to_string();
    }

    pub fn carry_forward(&mut self, prior: &WorkspaceMeta) {
        for (mine, theirs) in [
            (&mut self.author, &prior.author),
            (&mut self.description, &prior.description),
            (&mut self.website, &prior.website),
            (&mut self.version, &prior.version),
            (&mut self.license, &prior.license),
        ] {
            if mine.is_empty() {
                mine.clone_from(theirs);
            }
        }
        if !prior.created.is_empty() {
            self.created.clone_from(&prior.created);
        }
    }
}

pub fn local_today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// The appearance knobs a workspace carries. The theme pick and font size
/// stay out: they're the user's own choices.
#[derive(Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct AppearanceBundle {
    /// How opaque the app's surfaces read, 0 to 1 (ADR 10).
    pub surface_opacity: f32,
    /// How strongly the backdrop shows behind the surfaces, 0 to 1.
    pub backdrop_strength: f32,
    /// Whether child windows paint the cover backdrop too.
    pub backdrop_all_windows: bool,
    /// The frame defaults every panel inherits, in px.
    pub frame: Frame,
    /// Whether the 1px seams between panels paint. Off still resizes.
    pub seams: bool,
    /// Whether the playing track's art re-tints the palette (ADR 10).
    pub art_theming: bool,
    /// Keep song theming from swapping between light and dark.
    pub keep_theme: bool,
    /// How long a light and dark switch fades every window, in
    /// milliseconds, up to 5000. Left out takes the app's 350.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme_ease: Option<u32>,
    /// The app-wide font family. None follows the platform default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_font: Option<String>,
    /// How ratings read and click.
    #[serde(deserialize_with = "lenient::or_default")]
    pub rating_style: RatingStyle,
    /// Whether unfilled star slots draw a faint dot.
    pub rating_dots: bool,
    /// How the value sliders draw.
    pub slider: SliderLook,
    /// The quick-play modal's appearance.
    pub quick_play: QuickPlayConfig,
    /// The Milkdrop backdrop's look. Per-machine state lives in
    /// [`BackdropVisualConfig`].
    pub milkdrop: MilkdropLook,
    /// Hide the menubar except while alt is held or a menu is open.
    pub hide_menubar: bool,
    /// Which of the bar's status-side buttons show.
    pub menubar_buttons: MenubarButtons,
    /// Whether the main windows get the OS's own titlebar and borders.
    pub os_decorations: bool,
    /// Whether child windows go bare too while `os_decorations` is off.
    pub bare_child_windows: bool,
    /// Whether those bare child windows draw the fallback titlebar.
    pub child_titlebar: bool,
    /// How the fallback titlebar's buttons draw.
    #[serde(deserialize_with = "lenient::or_default")]
    pub chrome_style: ChromeStyle,
    /// Which end of the fallback titlebar the buttons sit at.
    #[serde(deserialize_with = "lenient::or_default")]
    pub chrome_side: ChromeSide,
    /// Whether bare windows resize from their edges. Windows only.
    pub resize_border: bool,
}

impl Default for AppearanceBundle {
    fn default() -> Self {
        AppearanceBundle {
            surface_opacity: 1.0,
            backdrop_strength: 1.0,
            backdrop_all_windows: true,
            frame: Frame::DEFAULT,
            seams: true,
            art_theming: false,
            keep_theme: false,
            theme_ease: None,
            app_font: None,
            rating_style: RatingStyle::default(),
            rating_dots: false,
            slider: SliderLook::DEFAULT,
            quick_play: QuickPlayConfig::default(),
            milkdrop: MilkdropLook::default(),
            hide_menubar: false,
            menubar_buttons: MenubarButtons::default(),
            os_decorations: true,
            bare_child_windows: false,
            child_titlebar: true,
            chrome_style: ChromeStyle::default(),
            chrome_side: ChromeSide::default(),
            resize_border: true,
        }
    }
}

/// The Milkdrop backdrop's share of a look.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct MilkdropLook {
    /// Whether the visual runs at all.
    pub enabled: bool,
    /// The pass's alpha over the blurred cover, 0 to 1.
    pub strength: f32,
    /// How the frame's colours meet the theme.
    pub color: MilkdropColor,
    /// Mirror the frame left to right.
    pub flip_horizontal: bool,
    /// Mirror the frame top to bottom.
    pub flip_vertical: bool,
}

impl Default for MilkdropLook {
    fn default() -> Self {
        MilkdropLook {
            enabled: false,
            strength: BACKDROP_VISUAL_STRENGTH,
            color: MilkdropColor::default(),
            flip_horizontal: false,
            flip_vertical: false,
        }
    }
}

pub const BACKDROP_RENDERER_SCALES: [u32; 5] = [50, 75, 100, 150, 200];

pub const BACKDROP_RENDERER_SCALE: u32 = 50;

/// A renderer drawing the backdrop (ADR 37): one session per window that
/// shows it, at the window's size times the render scale. Naming one
/// switches nothing on: it runs only once its own switch and approval say
/// so.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct BackdropRendererConfig {
    /// Whether it draws at all.
    pub enabled: bool,
    /// The renderer, as `plugin:<id>`. Empty with none picked.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub owner: String,
    /// Its pixels as a percent of the window's: 50, 75, 100, 150 or 200.
    pub scale: u32,
    /// The picture over the cover, 0 to 1.
    pub strength: f32,
    /// Pause it while the music is paused or stopped.
    pub rests: bool,
    /// Child windows draw it too, each with a session of its own.
    pub all_windows: bool,
    /// The renderer's settings by key, as its manifest declares them.
    #[schemars(with = "Option<BTreeMap<String, serde_json::Value>>")]
    #[serde(skip_serializing_if = "serde_json::Value::is_null")]
    pub settings: serde_json::Value,
    /// The settings of each renderer it drew with before, by id, so picking
    /// one again finds them.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub aside: BTreeMap<String, serde_json::Value>,
}

impl Default for BackdropRendererConfig {
    fn default() -> Self {
        BackdropRendererConfig {
            enabled: false,
            owner: String::new(),
            scale: BACKDROP_RENDERER_SCALE,
            strength: 1.0,
            rests: false,
            all_windows: false,
            settings: serde_json::Value::Null,
            aside: BTreeMap::new(),
        }
    }
}

impl BackdropRendererConfig {
    pub fn renderer(&self) -> Option<&str> {
        self.owner
            .strip_prefix(PLUGIN_OWNER)
            .filter(|id| !id.is_empty())
    }

    pub fn clamped(mut self) -> BackdropRendererConfig {
        if !BACKDROP_RENDERER_SCALES.contains(&self.scale) {
            self.scale = BACKDROP_RENDERER_SCALE;
        }
        self.strength = if self.strength.is_finite() {
            self.strength.clamp(0.0, 1.0)
        } else {
            1.0
        };
        self
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LookState {
    pub bundle: WorkspaceBundle,
    pub layout: Option<serde_json::Value>,
    pub active_layout: Option<String>,
    #[serde(
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "lenient::map"
    )]
    pub layout_edits: BTreeMap<String, LayoutEdit>,
}

impl LookState {
    fn from_legacy(value: &serde_json::Value) -> LookState {
        let mut bundle: WorkspaceBundle = serde_json::from_value(value.clone()).unwrap_or_default();

        bundle.appearance = serde_json::from_value(value.clone()).unwrap_or_default();
        bundle.name = String::new();
        bundle.version = WORKSPACE_VERSION;
        LookState {
            bundle,
            layout: value.get("layout").cloned().filter(|v| !v.is_null()),
            active_layout: value
                .get("active_layout")
                .and_then(|v| v.as_str())
                .map(str::to_string),
            layout_edits: value
                .get("layout_edits")
                .cloned()
                .and_then(|v| serde_json::from_value(v).ok())
                .unwrap_or_default(),
        }
    }
}

/// Shaders are inlined at save: the pool is per workspace, so a name would resolve elsewhere after
/// a switch.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PresetsState {
    #[serde(
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "lenient::vec"
    )]
    pub panel_presets: Vec<PanelPreset>,
}

pub(crate) const SHADER_PANEL: &str = "shader";

fn scrub_dump_paths(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(map) => {
            if let Some(serde_json::Value::Object(shader)) = map.get_mut("shader") {
                shader.remove("path");
            }

            if map.get("panel_name").and_then(|name| name.as_str()) == Some(SHADER_PANEL)
                && let Some(serde_json::Value::Object(config)) =
                    map.get_mut("info").and_then(|info| info.get_mut("panel"))
            {
                config.remove("path");
            }
            for child in map.values_mut() {
                scrub_dump_paths(child);
            }
        }
        serde_json::Value::Array(items) => items.iter_mut().for_each(scrub_dump_paths),
        _ => {}
    }
}

/// One of four walks over the same shapes. Whatever gets added to one belongs in all of them.
pub fn dump_shader_sources(value: &serde_json::Value) -> Vec<String> {
    let mut out = Vec::new();
    collect_dump_shader_sources(value, &mut out);
    out
}

/// Trusted or not. A pool name counts the same as inline text.
pub fn dump_wears_shader(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Object(map) => {
            if let Some(serde_json::Value::Object(shader)) = map.get("shader") {
                let on = shader
                    .get("enabled")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                if on && (has_text(shader, "name") || has_text(shader, "source")) {
                    return true;
                }
            }

            if map.get("panel_name").and_then(|name| name.as_str()) == Some(SHADER_PANEL) {
                let config = map.get("info").and_then(|info| info.get("panel"));
                let quiet = match config {
                    Some(serde_json::Value::Object(config)) => {
                        let emptied = !has_text(config, "name")
                            && config.contains_key("source")
                            && !has_text(config, "source");
                        let off = config.get("enabled").and_then(|v| v.as_bool()) == Some(false);
                        emptied || off
                    }
                    _ => false,
                };
                if !quiet {
                    return true;
                }
            }
            map.values().any(dump_wears_shader)
        }
        serde_json::Value::Array(items) => items.iter().any(dump_wears_shader),
        _ => false,
    }
}

fn has_text(map: &serde_json::Map<String, serde_json::Value>, key: &str) -> bool {
    map.get(key)
        .and_then(|v| v.as_str())
        .is_some_and(|text| !text.trim().is_empty())
}

/// Never delete them instead: the Shader panel would lose its way back to the look's shader.
pub fn strip_dump_shaders(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(map) => {
            if let Some(serde_json::Value::Object(shader)) = map.get_mut("shader") {
                shader.insert("enabled".into(), serde_json::Value::Bool(false));
            }
            if map.get("panel_name").and_then(|name| name.as_str()) == Some(SHADER_PANEL) {
                let info = map
                    .entry("info")
                    .or_insert_with(|| serde_json::json!({}))
                    .as_object_mut();
                if let Some(info) = info {
                    let config = info
                        .entry("panel")
                        .or_insert_with(|| serde_json::json!({}))
                        .as_object_mut();
                    if let Some(config) = config {
                        config.insert("enabled".into(), serde_json::Value::Bool(false));
                    }
                }
            }
            for child in map.values_mut() {
                strip_dump_shaders(child);
            }
        }
        serde_json::Value::Array(items) => items.iter_mut().for_each(strip_dump_shaders),
        _ => {}
    }
}

fn collect_dump_shader_sources(value: &serde_json::Value, out: &mut Vec<String>) {
    match value {
        serde_json::Value::Object(map) => {
            if let Some(serde_json::Value::Object(shader)) = map.get("shader")
                && let Some(source) = shader.get("source").and_then(|s| s.as_str())
            {
                out.push(source.to_string());
            }

            if map.get("panel_name").and_then(|name| name.as_str()) == Some(SHADER_PANEL)
                && let Some(serde_json::Value::Object(config)) =
                    map.get("info").and_then(|info| info.get("panel"))
                && let Some(source) = config.get("source").and_then(|s| s.as_str())
            {
                out.push(source.to_string());
            }
            for child in map.values() {
                collect_dump_shader_sources(child, out);
            }
        }
        serde_json::Value::Array(items) => items
            .iter()
            .for_each(|item| collect_dump_shader_sources(item, out)),
        _ => {}
    }
}

impl WorkspaceBundle {
    pub fn from_settings(name: String, s: &Settings) -> WorkspaceBundle {
        let mut bundle = s.look.bundle.clone();
        bundle.version = WORKSPACE_VERSION;
        bundle.name = name;
        if let Some(dump) = s.look.layout.clone() {
            let active = s
                .look
                .active_layout
                .clone()
                .unwrap_or_else(|| "Untitled".to_string());
            let size = s.windows.main.as_ref().map(|w| LayoutSize {
                width: w.width,
                height: w.height,
            });
            if let Some(existing) = bundle.layouts.iter_mut().find(|l| l.name == active) {
                existing.dump = dump;
                existing.size = size;
            } else {
                bundle.layouts.push(NamedLayout {
                    name: active.clone(),
                    dump,
                    size,
                });
            }
            if bundle.primary_layout.is_none() {
                bundle.primary_layout = Some(active);
            }
        }

        if s.post_shader.configured() {
            bundle.post_shader = Some(s.post_shader.clone());
        }
        bundle.inline_post_shader();
        bundle.scrub_paths();
        bundle.requires = bundle.required_plugins();
        bundle.meta.stamp(&local_today());
        bundle
    }

    pub fn required_plugins(&self) -> Vec<String> {
        let mut ids = BTreeSet::new();
        for layout in &self.layouts {
            collect_owners(&layout.dump, &mut ids);
        }
        for preset in &self.panel_presets {
            collect_owners(&preset.panel, &mut ids);
        }
        if let Some(id) = self.backdrop_renderer_id() {
            ids.insert(Kind::Renderer.name(id));
        }

        ids.into_iter().collect()
    }

    pub fn backdrop_renderer_id(&self) -> Option<&str> {
        self.backdrop_renderer
            .as_ref()
            .filter(|config| config.enabled)
            .and_then(BackdropRendererConfig::renderer)
    }

    pub fn inline_post_shader(&mut self) {
        for shader in [self.post_shader.as_mut(), self.backdrop_shader.as_mut()]
            .into_iter()
            .flatten()
        {
            if !shader.source.is_empty() {
                continue;
            }
            if let Some(path) = shader.path.as_ref()
                && let Ok(source) = std::fs::read_to_string(path)
            {
                shader.source = source;
            }
        }
    }

    /// So an import never aims a hot reload at someone else's file. Every `path` would take a
    /// folder root too.
    pub fn scrub_paths(&mut self) {
        for shader in &mut self.shaders {
            shader.path = None;
        }
        if let Some(post) = self.post_shader.as_mut() {
            post.path = None;
        }
        if let Some(backdrop) = self.backdrop_shader.as_mut() {
            backdrop.path = None;
        }
        for layout in &mut self.layouts {
            scrub_dump_paths(&mut layout.dump);
        }
    }

    pub fn apply_to(mut self, s: &mut Settings) {
        s.look.layout_edits.clear();

        self.meta.previews.clear();
        s.look.bundle = self;
    }
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LastTrack {
    pub id: i64,
    pub sub: u16,
    pub position_secs: f64,
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct QueueState {
    pub entries: Vec<QueuedTrack>,
    pub cursor: usize,
    pub position_secs: f64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub station: String,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct QueuedTrack {
    pub id: i64,
    #[serde(default)]
    pub sub: u16,
    pub explicit: bool,
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct TagEditorState {
    pub width: f32,
    pub height: f32,
    pub columns: Vec<f32>,
    pub hidden: Vec<String>,
    pub shown: Vec<String>,
    pub tag_columns: BTreeMap<String, f32>,
    pub sort_fields: bool,
    pub pattern: String,
    pub replace_regex: bool,
    pub replace_ignore_case: bool,
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct RenameDialogState {
    pub width: f32,
    pub height: f32,
    pub patterns: Vec<String>,
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ConvertSettings {
    pub preset: String,
    pub destination: Option<PathBuf>,
    pub pattern: String,
    pub custom_ext: String,
    pub custom_args: String,
    pub mirror: bool,
    pub ffmpeg: String,
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct StatsWindowState {
    pub width: f32,
    pub height: f32,
    pub range: String,
}

#[derive(Clone, Copy, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct HealthWindowState {
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Copy, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SearchWindowState {
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct SignalsWindowState {
    pub width: f32,
    pub height: f32,
    pub about: bool,
}

impl Default for SignalsWindowState {
    fn default() -> Self {
        SignalsWindowState {
            width: 0.,
            height: 0.,
            about: true,
        }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct MilkdropPickerWindowState {
    pub width: f32,
    pub height: f32,
    pub favorites_only: bool,
    pub nested: bool,
}

impl Default for MilkdropPickerWindowState {
    fn default() -> Self {
        MilkdropPickerWindowState {
            width: 0.,
            height: 0.,
            favorites_only: false,
            nested: true,
        }
    }
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowState {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
    pub pinned: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowOrigin {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LayoutPlacement {
    pub origin: Option<WindowOrigin>,
    pub pinned: bool,
}

static LAYOUT_PINS: LazyLock<RwLock<BTreeMap<String, bool>>> = LazyLock::new(|| {
    let pins = Settings::load()
        .windows
        .placements
        .iter()
        .map(|(name, placement)| (name.clone(), placement.pinned))
        .collect();
    RwLock::new(pins)
});

pub fn layout_pinned(name: &str) -> bool {
    LAYOUT_PINS
        .read()
        .unwrap()
        .get(name)
        .copied()
        .unwrap_or(false)
}

pub fn save_layout_placement(name: String, placement: LayoutPlacement) {
    LAYOUT_PINS
        .write()
        .unwrap()
        .insert(name.clone(), placement.pinned);
    Settings::update(move |s| {
        s.windows.placements.insert(name, placement);
    });
}

pub fn set_layout_pinned(name: String, pinned: bool) {
    LAYOUT_PINS.write().unwrap().insert(name.clone(), pinned);
    Settings::update(move |s| {
        s.windows.placements.entry(name).or_default().pinned = pinned;
    });
}

fn seed_threshold(settings: &mut Settings, core: &serde_json::Value) {
    let legacy = settings.accounts.lastfm.threshold.take();
    if core.get("scrobble_threshold").is_some() {
        return;
    }
    if let Some(threshold) = legacy {
        settings.scrobble_threshold = threshold;
    }
}

fn seed_scrobbling(settings: &mut Settings, core: &serde_json::Value) {
    let legacy = settings.accounts.lastfm.scrobbling.take();
    if core.get("scrobbling").is_some() {
        return;
    }
    if let Some(scrobbling) = legacy {
        settings.scrobbling = scrobbling;
    }
}

/// A symlink, dangling or not, is no backup of ours: `fresh` replaces it rather than writing
/// through it.
fn backup_wanted(backup: &Path) -> bool {
    match std::fs::symlink_metadata(backup) {
        Ok(meta) => meta.file_type().is_symlink(),
        Err(_) => true,
    }
}

fn back_up_presplit(backup: &Path, raw: &str) {
    if backup_wanted(backup)
        && let Err(e) = rox_package::fresh::write(backup, raw)
    {
        log::warn!("settings: backing up to {}: {e}", backup.display());
    }
}

fn drain_v1_look_in(look: &mut LookState, assets_dir: &Path, shard: &Path, announce: bool) -> bool {
    let inline = look
        .bundle
        .shaders
        .iter()
        .flat_map(|shader| &shader.assets)
        .any(|carried| !carried.data.is_empty());
    if !inline {
        return false;
    }

    let backup = shard.with_extension("json.bak-v1");
    if backup_wanted(&backup)
        && shard.exists()
        && let Err(e) = rox_package::fresh::copy(shard, &backup)
    {
        log::warn!("settings: backing up to {}: {e}", backup.display());
        return false;
    }

    let mut bundle = look.bundle.clone();
    let drained = roxw::upgrade(&mut bundle);
    if announce {
        log::info!("settings: moving {} shader images to files", drained.len());
    }

    for (asset, bytes) in &drained {
        let path = assets_dir.join(&asset.file);
        let current = assets::sha256_file(&path).ok();
        if current.is_some_and(|(_, sha256)| sha256 == asset.sha256) {
            continue;
        }

        if let Err(e) = assets::write_file_in(assets_dir, &asset.file, bytes) {
            log::warn!("settings: moving shader images: {e}");
            return false;
        }
    }

    look.bundle = bundle;

    true
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            look: LookState::default(),
            migrated: false,
            windows: WindowsState::default(),
            session: SessionState::default(),
            accounts: AccountsState::default(),
            presets: PresetsState::default(),
            library_roots: Vec::new(),
            library_root: None,
            library_exclude: Vec::new(),
            watch_library: true,
            link_recordings: false,
            fold_case: false,
            split_genre_compounds: true,
            break_hard_links: false,
            show_readings: true,
            leading_zero: DEFAULT_LEADING_ZERO,
            theme: Theme::default(),
            language: None,
            reduce_motion: ReduceMotion::default(),
            app_font_size: palette::FONT_SIZE_DEFAULT,
            restore_last_track: true,
            scrobbling: true,
            scrobble_threshold: 0.5,
            eq: EqSettings::default(),
            crossfade_secs: 0.0,
            crossfade_restore_secs: DEFAULT_CROSSFADE_SECS,
            step_ms: DEFAULT_STEP_MS,
            step_preview_ms: DEFAULT_STEP_PREVIEW_MS,
            crossfade_albums: false,
            replay_gain: ReplayGainSettings::default(),
            output: OutputSettings::default(),
            broadcast: BroadcastSettings::default(),
            capture: CaptureSettings::default(),
            live_buffer_secs: DEFAULT_LIVE_BUFFER_SECS,
            quit_to_tray: false,
            track_notifications: false,
            design_mode: true,
            resize_lock: false,
            check_updates: true,
            catalog_origin: String::new(),
            prerelease_updates: false,
            download_updates: false,
            ai_enabled: false,
            plugins_enabled: false,
            plugin_favourites: false,
            unknown_plugin: None,
            program_folders: String::new(),
            mcp_enabled: false,
            mcp_plugins: false,
            acoustic_analysis: false,
            acoustic_auto: false,
            tempo_analysis: false,
            tempo_auto: false,
            acoustic_workers: acoustic::DEFAULT_WORKERS,
            replaygain_workers: acoustic::DEFAULT_WORKERS,
            tempo_workers: acoustic::DEFAULT_WORKERS,
            acoustic_model: acoustic::MODEL.to_string(),
            acoustic_ml_model: acoustic::PANNS_CNN10.to_string(),
            acoustic_local_model: None,
            acoustic_save: AcousticSave::default(),
            post_shader: PostShaderConfig::default(),
            backdrop_visual: BackdropVisualConfig::default(),
            milkdrop: MilkdropSettings::default(),
            convert: ConvertSettings::default(),
            keymap: BTreeMap::new(),
        }
    }
}

impl Settings {
    pub fn load() -> Settings {
        snapshot::STORE.load(&data_dir_unmade(), data_dir)
    }

    /// The six files as they are on disk, through the guard.
    fn read_in(paths: &snapshot::Paths) -> Settings {
        let (mut settings, raw, value) = Self::read_core(&paths.core);

        settings.migrated = raw.is_some() && Self::shard_missing_in(&paths.dir);
        if let Some(text) = raw.as_deref()
            && settings.migrated
        {
            Self::migrate_split(&value, text, &paths.core);
        }
        settings.look = live_look::load(&paths.look, &value);

        settings.migrated |= Self::drain_v1_look(&mut settings.look, paths);
        settings.windows = load_shard(&paths.windows, "windows", &value, from_legacy);
        settings.session = load_shard(&paths.session, "session", &value, from_legacy);
        settings.accounts = Self::read_accounts(&paths.accounts, &value);
        // Never from the legacy map: its `panel_presets` are the workspace's, not the global
        // tier's.
        settings.presets = load_shard(&paths.presets, "presets", &value, |_| {
            PresetsState::default()
        });

        settings.normalize(&value);
        settings
    }

    /// Brings back in range what a hand edit or an old file can carry, and folds legacy keys.
    /// Says whether anything changed, so a snapshot knows its prints still hold.
    fn normalize(&mut self, core: &serde_json::Value) -> bool {
        fn fix(slot: &mut f32, fix: impl FnOnce(f32) -> f32) -> bool {
            let value = fix(*slot);
            let changed = slot.to_bits() != value.to_bits();
            *slot = value;
            changed
        }

        fn unit(value: f32) -> f32 {
            if value.is_finite() {
                value.clamp(0.0, 1.0)
            } else {
                1.0
            }
        }

        let mut changed = fix(&mut self.session.volume, |volume| {
            if volume.is_finite() {
                volume.clamp(0.0, 2.0)
            } else {
                1.0
            }
        });

        let appearance = &mut self.look.bundle.appearance;
        changed |= fix(&mut appearance.surface_opacity, unit);
        changed |= fix(&mut appearance.backdrop_strength, unit);
        let frame = appearance.frame.clamped();
        changed |= frame != appearance.frame;
        appearance.frame = frame;

        let visual = self
            .backdrop_visual
            .clone()
            .with_look(&self.look.bundle.appearance.milkdrop);
        changed |= visual != self.backdrop_visual;
        self.backdrop_visual = visual;

        // The legacy keys are taken on the first read, so these only change an old file's read.
        let lastfm = &self.accounts.lastfm;
        changed |= lastfm.threshold.is_some()
            || lastfm.scrobbling.is_some()
            || !lastfm.session_key.is_empty()
            || !lastfm.username.is_empty()
            || self.accounts.subsonic.is_some();
        seed_threshold(self, core);
        seed_scrobbling(self, core);
        changed |= fix(&mut self.scrobble_threshold, clamp_threshold);
        self.accounts.lastfm.fold_legacy_session();
        self.accounts.fold_legacy_subsonic();

        // Negative origins are real on multi-monitor setups, so only the size gets floored.
        let bad_frame = self
            .windows
            .main
            .as_ref()
            .is_some_and(|w| [w.x, w.y, w.width, w.height].iter().any(|v| !v.is_finite()));
        if bad_frame {
            self.windows.main = None;
            changed = true;
        } else if let Some(w) = self.windows.main.as_mut() {
            changed |= fix(&mut w.width, |v| v.max(f32::from(MIN_WINDOW_SIZE.width)));
            changed |= fix(&mut w.height, |v| v.max(f32::from(MIN_WINDOW_SIZE.height)));
        }

        if self.library_roots.is_empty()
            && let Some(root) = self.library_root.take()
        {
            self.library_roots.push(root);
            changed = true;
        }

        // Resolved once and saved with the next write, as it always was, so captures keep their
        // folder when the music folder moves later.
        if self.capture.folder.as_os_str().is_empty() {
            self.capture.folder = default_capture_folder();
            changed = true;
        }

        changed
    }

    /// The settings, the raw text and its map. A file set aside or held gives the defaults and
    /// no text, so nothing migrates from it.
    fn read_core(path: &Path) -> (Settings, Option<String>, serde_json::Value) {
        match guard::load::<Settings>(path, "settings") {
            guard::Loaded::Parsed((settings, text)) => {
                let value = serde_json::from_str(&text).unwrap_or_default();
                (settings, Some(text), value)
            }
            guard::Loaded::Missing | guard::Loaded::Reset => {
                (Settings::default(), None, serde_json::Value::Null)
            }
        }
    }

    /// A reset file would turn every online lookup back on, so it reads as all of them off until
    /// a file that parses says otherwise.
    fn read_accounts(path: &Path, legacy: &serde_json::Value) -> AccountsState {
        match guard::load(path, "accounts") {
            guard::Loaded::Parsed((accounts, _)) => accounts,
            guard::Loaded::Missing => from_legacy(legacy),
            guard::Loaded::Reset => {
                guard::note_accounts_off();
                AccountsState::lookups_off()
            }
        }
    }

    /// `presets.json` stays off the list, or an install split before it existed would migrate
    /// again.
    fn shard_missing_in(dir: &Path) -> bool {
        [
            "workspace.json",
            "windows.json",
            "session.json",
            "accounts.json",
        ]
        .iter()
        .any(|file| !dir.join(file).exists())
    }

    fn migrate_split(value: &serde_json::Value, raw: &str, core: &Path) {
        let Some(migrate) = WORKSPACE_MIGRATOR.get() else {
            return;
        };
        static DONE: AtomicBool = AtomicBool::new(false);
        if DONE.swap(true, Ordering::Relaxed) {
            return;
        }
        back_up_presplit(&core.with_extension("json.bak-presplit"), raw);
        let saved: Vec<WorkspaceBundle> = value
            .get("workspaces")
            .cloned()
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        if saved.is_empty() {
            return;
        }
        log::info!("settings: moving {} workspaces to files", saved.len());
        for bundle in saved {
            migrate(bundle);
        }
    }

    /// Every load, not once: a later load's save would drop the images, since `data` is never
    /// written.
    fn drain_v1_look(look: &mut LookState, paths: &snapshot::Paths) -> bool {
        static LOGGED: AtomicBool = AtomicBool::new(false);
        let logged = LOGGED.load(Ordering::Relaxed);

        let drained = drain_v1_look_in(look, &assets::dir_in(&paths.dir), &paths.look, !logged);
        if drained {
            LOGGED.store(true, Ordering::Relaxed);
        }

        drained
    }

    pub fn update(f: impl FnOnce(&mut Settings)) {
        snapshot::STORE.update(&data_dir_unmade(), data_dir, f);
    }

    fn prints(&self) -> Shards {
        Shards {
            core: serde_json::to_string(self).ok(),
            look: serde_json::to_string(&self.look).ok(),
            windows: serde_json::to_string(&self.windows).ok(),
            session: serde_json::to_string(&self.session).ok(),
            accounts: serde_json::to_string(&self.accounts).ok(),
            presets: serde_json::to_string(&self.presets).ok(),
        }
    }

    /// In `Shards` order.
    fn save_changed_in(
        &self,
        paths: &snapshot::Paths,
        before: &Shards,
        after: &Shards,
    ) -> [snapshot::Wrote; 6] {
        let forced = self.migrated;
        let core = write_shard(
            paths.core.clone(),
            "settings",
            &before.core,
            &after.core,
            forced,
            self,
        );

        let look = write_shard_noted(
            paths.look.clone(),
            "look",
            &before.look,
            &after.look,
            forced,
            &self.look,
            |text| {
                look_history::keep_before_write(&paths.look);
                live_look::note_written(text);
            },
        );
        let windows = write_shard(
            paths.windows.clone(),
            "windows",
            &before.windows,
            &after.windows,
            forced,
            &self.windows,
        );
        let session = write_shard(
            paths.session.clone(),
            "session",
            &before.session,
            &after.session,
            forced,
            &self.session,
        );
        let accounts = write_shard(
            paths.accounts.clone(),
            "accounts",
            &before.accounts,
            &after.accounts,
            forced,
            &self.accounts,
        );
        let presets = write_shard(
            paths.presets.clone(),
            "presets",
            &before.presets,
            &after.presets,
            forced,
            &self.presets,
        );

        [core, look, windows, session, accounts, presets]
    }

    pub fn palette_dark(&self) -> Palette {
        Palette::from_map(&self.look.bundle.palette_dark)
    }

    pub fn palette_light(&self) -> Palette {
        Palette::from_map_over(Palette::light(), &self.look.bundle.palette_light)
    }

    pub fn palette_map_mut(&mut self, mode: palette::Mode) -> &mut BTreeMap<String, String> {
        match mode {
            palette::Mode::Dark => &mut self.look.bundle.palette_dark,
            palette::Mode::Light => &mut self.look.bundle.palette_light,
        }
    }
}

#[cfg(test)]
mod tests;
