use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use rox_design::palette::{ArtTint, WindowBackground};
use rox_design::tokens::SliderLook;
use rox_package::kind::Kind;
use rox_viz::signal::Signal;

use super::{
    Asset, BACKDROP_VISUAL_STRENGTH, ChromeSide, ChromeStyle, Frame, MenubarButtons, MilkdropTone,
    NamedShader, PostShaderConfig, QuickPlayConfig, RatingStyle, Settings, ToastPlace, UiScale,
    lenient,
};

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
    /// The size is what shows inside the window's edge. Otherwise it counts the shadow rox draws
    /// round its own frame on Linux, 12 px a side, which leaves a very small layout nothing.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub without_shadow: bool,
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
    /// Built-in icons the workspace draws its own way: an icon's name, such as `play`, to the id
    /// of an `svg` asset.
    #[serde(
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "lenient::map"
    )]
    pub icons: BTreeMap<String, String>,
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
            icons: BTreeMap::new(),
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
pub(super) fn collect_owners(value: &serde_json::Value, out: &mut BTreeSet<String>) {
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
    /// The workspace this one was saved from under a new name.
    #[serde(
        skip_serializing_if = "Option::is_none",
        deserialize_with = "lenient::option"
    )]
    pub forked_from: Option<ForkedFrom>,
}

/// Where a workspace started, as its source read on the day of the save.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct ForkedFrom {
    /// The source workspace's name.
    pub name: String,
    /// Who made the source, when its card said.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub author: String,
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
            && self.forked_from.is_none()
    }

    /// The card a look saved under a new name starts with. The source's text, dates and
    /// pictures describe the source, so none of them come along.
    pub fn forked(&self, source: &str) -> WorkspaceMeta {
        WorkspaceMeta {
            forked_from: Some(ForkedFrom {
                name: source.to_string(),
                author: self.author.clone(),
            }),
            ..WorkspaceMeta::default()
        }
    }

    pub fn stamp(&mut self, today: &str) {
        if self.created.is_empty() {
            self.created = today.to_string();
        }
        self.updated = today.to_string();
    }

    /// Takes the fields a person types from `said`, leaving the dates, the pictures and the source.
    pub fn describe(&mut self, said: &WorkspaceMeta) {
        self.author.clone_from(&said.author);
        self.description.clone_from(&said.description);
        self.website.clone_from(&said.website);
        self.version.clone_from(&said.version);
        self.license.clone_from(&said.license);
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
        if self.forked_from.is_none() {
            self.forked_from.clone_from(&prior.forked_from);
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
    /// How opaque the app's surfaces read, 0 to 1.
    pub surface_opacity: f32,
    /// How strongly the backdrop shows behind the surfaces, 0 to 1.
    pub backdrop_strength: f32,
    /// What's behind the backdrop and the surfaces: the theme's own color, the
    /// desktop, or the desktop blurred. Blur needs a system that offers it.
    #[serde(deserialize_with = "lenient::or_default")]
    pub window_background: WindowBackground,
    /// Whether child windows paint the cover backdrop too.
    pub backdrop_all_windows: bool,
    /// The frame defaults every panel inherits, in px.
    pub frame: Frame,
    /// Whether the 1px seams between panels paint. Off still resizes.
    pub seams: bool,
    /// Whether the playing track's art re-tints the palette.
    pub art_theming: bool,
    /// What that tint reaches: the whole palette, or only the surfaces and borders.
    #[serde(deserialize_with = "lenient::or_default")]
    pub art_tint: ArtTint,
    /// Keep song theming from swapping between light and dark.
    pub keep_theme: bool,
    /// How long a light and dark switch fades every window, in
    /// milliseconds, up to 5000. Left out takes the app's 350.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme_ease: Option<u32>,
    /// The app-wide font family. None draws in the operating system's interface font.
    /// Inter ships with rox, so a look can name it on any machine.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_font: Option<String>,
    /// The font family for display type: large headings and numbers. None draws in Martian
    /// Grotesk, which ships with rox.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_font: Option<String>,
    /// How large everything in the main windows draws, in percent. Layout sizes are measured
    /// before it: a 550 by 820 layout at 50 opens a window half that. A user's own UI Scale
    /// wins over this.
    #[serde(deserialize_with = "lenient::or_default")]
    pub default_ui_scale: UiScale,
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
    /// How far the corners of every window round where rox draws the frame,
    /// in px, held to half the window. Linux only, while `os_decorations` is
    /// off.
    pub window_rounding: f32,
    /// Where a window shows rox's own messages.
    #[serde(deserialize_with = "lenient::or_default")]
    pub toast_place: ToastPlace,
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
            window_background: WindowBackground::Solid,
            backdrop_all_windows: true,
            frame: Frame::DEFAULT,
            seams: true,
            art_theming: false,
            art_tint: ArtTint::Palette,
            keep_theme: false,
            theme_ease: None,
            app_font: None,
            display_font: None,
            default_ui_scale: UiScale::default(),
            rating_style: RatingStyle::default(),
            rating_dots: false,
            slider: SliderLook::DEFAULT,
            quick_play: QuickPlayConfig::default(),
            milkdrop: MilkdropLook::default(),
            hide_menubar: false,
            menubar_buttons: MenubarButtons::default(),
            os_decorations: true,
            window_rounding: 0.0,
            toast_place: ToastPlace::default(),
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
    /// What the frame is painted in and laid on.
    #[serde(flatten)]
    pub tone: MilkdropTone,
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
            tone: MilkdropTone::default(),
            flip_horizontal: false,
            flip_vertical: false,
        }
    }
}

pub const BACKDROP_RENDERER_SCALES: [u32; 5] = [50, 75, 100, 150, 200];

pub const BACKDROP_RENDERER_SCALE: u32 = 50;

/// A renderer drawing the backdrop: one session per window that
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
    /// The most frames a second it draws. None leaves it to the application's limits.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_fps: Option<u32>,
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
            max_fps: None,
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
        self.max_fps = self
            .max_fps
            .map(|fps| fps.clamp(super::visuals::FPS_MIN, super::visuals::FPS_MAX));
        self
    }
}

pub(crate) const SHADER_PANEL: &str = "shader";
const SOURCE_BROWSER_PANEL: &str = "source browser";
const PLAYLISTS_PANEL: &str = "playlists";

/// Drops every shader's file path. A file at that path runs as the user's own pick, past the
/// approval gate, so a dump arriving from elsewhere never carries one.
pub fn scrub_dump_paths(value: &mut serde_json::Value) {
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

/// Drops the places a source browser remembers an order for and the playlist folders a
/// Playlists panel has folded, saying whether it held any. The places are node ids and typed
/// searches, and a folder's id names another folder in someone else's library, so a file that
/// leaves the machine must not carry them. Saved workspaces keep them, which is how switching back finds them.
pub fn scrub_dump_places(value: &mut serde_json::Value) -> bool {
    match value {
        serde_json::Value::Object(map) => {
            let mut dropped = false;
            let key = match map.get("panel_name").and_then(|name| name.as_str()) {
                Some(SOURCE_BROWSER_PANEL) => Some("orders"),
                Some(PLAYLISTS_PANEL) => Some("folded_folders"),
                _ => None,
            };
            if let Some(key) = key
                && let Some(serde_json::Value::Object(config)) =
                    map.get_mut("info").and_then(|info| info.get_mut("panel"))
            {
                dropped = config.remove(key).is_some();
            }

            map.values_mut()
                .fold(dropped, |dropped, child| scrub_dump_places(child) | dropped)
        }
        serde_json::Value::Array(items) => items
            .iter_mut()
            .fold(false, |dropped, item| scrub_dump_places(item) | dropped),
        _ => false,
    }
}

/// Drops every panel's send key. The key points into this computer's own send settings, so a
/// dump leaving this computer or arriving from another never carries one.
pub fn scrub_dump_send_keys(value: &mut serde_json::Value) -> bool {
    match value {
        serde_json::Value::Object(map) => {
            let mut dropped = false;
            // Panel configs flatten their chrome, so the key sits beside the panel's own fields.
            if map.contains_key("panel_name")
                && let Some(serde_json::Value::Object(panel)) =
                    map.get_mut("info").and_then(|info| info.get_mut("panel"))
            {
                dropped = panel.remove("send").is_some();
            }

            map.values_mut().fold(dropped, |dropped, child| {
                scrub_dump_send_keys(child) | dropped
            })
        }
        serde_json::Value::Array(items) => items
            .iter_mut()
            .fold(false, |dropped, item| scrub_dump_send_keys(item) | dropped),
        _ => false,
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

        if !bundle.name.is_empty() && bundle.name != name {
            bundle.meta = bundle.meta.forked(&bundle.name);
        }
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
                ..Default::default()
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
        for preset in &mut self.panel_presets {
            scrub_dump_paths(&mut preset.panel);
        }
    }

    /// What an export leaves out beyond `scrub_paths`, in every layout and panel preset.
    /// Says whether there was anything to leave out.
    pub fn scrub_places(&mut self) -> bool {
        let layouts = self.layouts.iter_mut().map(|layout| &mut layout.dump);
        let presets = self
            .panel_presets
            .iter_mut()
            .map(|preset| &mut preset.panel);

        let places = layouts
            .chain(presets)
            .fold(false, |dropped, dump| scrub_dump_places(dump) | dropped);
        self.scrub_send_keys() | places
    }

    /// What goes on every export and every import: no panel's send key.
    pub fn scrub_send_keys(&mut self) -> bool {
        let layouts = self.layouts.iter_mut().map(|layout| &mut layout.dump);
        let presets = self
            .panel_presets
            .iter_mut()
            .map(|preset| &mut preset.panel);

        layouts
            .chain(presets)
            .fold(false, |dropped, dump| scrub_dump_send_keys(dump) | dropped)
    }

    pub fn apply_to(mut self, s: &mut Settings) {
        s.look.layout_edits.clear();

        self.meta.previews.clear();
        s.look.bundle = self;
    }
}
