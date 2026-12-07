pub mod assets;
mod bundle;
mod files;
pub mod guard;
pub mod layouts;
mod live;
pub mod live_look;
pub mod look_history;
pub mod panel_presets;
mod paths;
pub mod roxo;
pub mod roxw;
pub mod shown;
mod snapshot;
mod state;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, OnceLock, RwLock};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use gpui::{App, px};
use serde::{Deserialize, Serialize};

use rox_playback::engine::LoopMode;
use rox_viz::signal::Route;

use rox_design::palette::{self, Palette, Sides};
use rox_package::kind::Kind;

use crate::acoustic;
use crate::continuation;
use crate::pattern::{self, Pattern, PatternField};

pub use bundle::*;
pub use files::*;
pub use live::*;
pub use paths::*;
pub use state::*;

pub const MIN_WINDOW_SIZE: gpui::Size<gpui::Pixels> = gpui::Size {
    width: px(20.),
    height: px(20.),
};

static WORKSPACE_MIGRATOR: OnceLock<fn(WorkspaceBundle)> = OnceLock::new();

pub fn set_workspace_migrator(migrate: fn(WorkspaceBundle)) {
    let _ = WORKSPACE_MIGRATOR.set(migrate);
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

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateCache {
    pub checked_at: u64,
    pub latest: String,
    pub url: String,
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
