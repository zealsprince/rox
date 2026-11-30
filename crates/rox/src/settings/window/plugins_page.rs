//! The Plugins settings page (ADR 30): every plugin in the plugins folder,
//! a folder or a `.roxp`, and every plugin record, each with its switch, and
//! Developer mode beside a switched-on folder. A switched-on plugin's row
//! unfolds to its config, how many of its tracks are in the library, its
//! synced collections and, when it asks for it, scrobbling. The Plugins
//! switch at the head of the page lets any of them run, and the list shows
//! only while it's on.
//!
//! The switch is the approving act. Turning on a plugin this machine hasn't
//! approved opens the enable card first, and confirming it is the only way
//! an approval gets written. Installing a package only lists it.
//!
//! Renderers (ADR 37) are the same format underneath, a `.roxr` or a folder
//! in the renderers folder, and list on a page of their own
//! ([`super::renderers_page`]), which draws its rows with the row code here
//! and raises the same card.

use std::collections::{HashMap, HashSet};

use gpui_component::tooltip::Tooltip;
use rox_library::members::InLibrary;
use rox_library::projection::{FilterField, FilterSet};
use rox_panel_api::toast::Toast;
use rox_plugins::host::STOPPED_AFTER_CRASHES;
use rox_plugins::{Kind, Loaded, Origin, Status, package, shown};
use rox_services::plugin_library;
use rox_services::plugins as host;
use serde_json::Value;

use super::*;

pub(crate) use crate::enable_card::EnableCard;

/// The action cell here holds Developer mode, Pack and Remove beside the
/// switch.
const PLUGIN_ACTION_W: Pixels = px(120.);

/// Where a long tooltip wraps. gpui sizes a tooltip to its text on one line,
/// so a sentence runs off the window without a cap.
const TIP_MAX_W: Pixels = px(360.);

/// The tooltip's own margin, on each side.
const TIP_MARGIN: Pixels = px(12.);

/// The guide as of this build's release, so it describes the host that's
/// running rather than whatever main has moved on to.
const GUIDE_URL: &str = concat!(
    "https://github.com/zealsprince/rox/blob/v",
    env!("CARGO_PKG_VERSION"),
    "/README_PLUGINS.md"
);

/// The page's own state, re-read when the host's generation moves.
#[derive(Default)]
pub(super) struct PluginsPage {
    generation: Option<u64>,
    pub(super) folders: Vec<Loaded>,
    /// Member counts per synced collection, by plugin id.
    collections: HashMap<String, Vec<(String, usize)>>,
    in_library: HashMap<String, InLibrary>,
    /// The library projection the counts were read against.
    library_gen: Option<u64>,
    /// Text and number fields of switched-on plugins, by plugin id and key.
    inputs: HashMap<(String, String), ConfigInput>,
    syncing: HashSet<String>,
    /// A failed Sync Now, shown under its plugin until the next one.
    errors: HashMap<String, String>,
    /// A field changed since the hosts last picked up config.
    config_dirty: bool,
    /// Plugins whose details are unfolded, by id.
    open: HashSet<String>,
}

/// The Program Folders row's label and description, the same on every page
/// that shows the row.
pub(super) const PROGRAM_FOLDERS_KEY: &str = "settings-common-program-folders";

/// Search terms for the Program Folders row on every page it sits on.
pub(super) const PROGRAM_FOLDERS_KEYWORDS: &[&str] = &[
    "program",
    "folder",
    "path",
    "homebrew",
    "bin",
    "ffmpeg",
    "python",
    "interpreter",
    "plugin",
    "renderer",
];

/// The Program Folders field, on this page, the Renderers page and beside
/// Convert's ffmpeg row. One input per page, since search shows every row at
/// once and an input drawn twice keeps only the last one's layout for clicks.
pub(super) struct ProgramFolders {
    pub(super) plugins: Entity<InputState>,
    pub(super) renderers: Entity<InputState>,
    pub(super) convert: Entity<InputState>,
    /// Edited since the plugins folder was last rescanned for it.
    dirty: bool,
    _changes: [Subscription; 3],
}

impl ProgramFolders {
    pub(super) fn new(
        value: &str,
        window: &mut Window,
        cx: &mut Context<SettingsWindow>,
    ) -> ProgramFolders {
        let mut field =
            || cx.new(|cx| InputState::new(window, cx).default_value(value.to_string()));
        let plugins = field();
        let renderers = field();
        let convert = field();

        let _changes = [
            Self::follow(&plugins, [renderers.clone(), convert.clone()], window, cx),
            Self::follow(&renderers, [plugins.clone(), convert.clone()], window, cx),
            Self::follow(&convert, [plugins.clone(), renderers.clone()], window, cx),
        ];

        ProgramFolders {
            plugins,
            renderers,
            convert,
            dirty: false,
            _changes,
        }
    }

    /// The row's field over one page's input.
    pub(super) fn field(input: &Entity<InputState>) -> Input {
        Input::new(input).w(px(240.))
    }

    /// Every keystroke saves and reaches the program lookup, which is cheap.
    /// The rescan hashes every plugin folder, so it waits for the edit to end.
    fn follow(
        input: &Entity<InputState>,
        twins: [Entity<InputState>; 2],
        window: &mut Window,
        cx: &mut Context<SettingsWindow>,
    ) -> Subscription {
        cx.subscribe_in(
            input,
            window,
            move |this: &mut SettingsWindow, input, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    let text = input.read(cx).value().to_string();

                    // `set_value` is silent, so a twin doesn't echo back.
                    for twin in &twins {
                        if twin.read(cx).value().as_ref() != text.as_str() {
                            twin.update(cx, |twin, cx| twin.set_value(text.clone(), window, cx));
                        }
                    }

                    rox_plugins::search::set_extra_dirs(settings::split_folders(&text));
                    Settings::update(move |s| s.program_folders = text);
                    this.program_folders.dirty = true;
                    this.ffmpeg_test = None;
                    cx.notify();
                }

                InputEvent::Blur | InputEvent::PressEnter { .. } => {
                    this.commit_program_folders(cx);
                }

                _ => {}
            },
        )
    }
}

pub(super) struct ConfigInput {
    input: Entity<InputState>,
    _changes: Subscription,
}

/// How a config property draws: the contract's subset of JSON Schema, and
/// raw JSON for anything outside it.
#[derive(Debug, PartialEq)]
enum Field {
    Text { secret: bool },
    Number { integer: bool },
    Toggle,
    Choice(Vec<Value>),
    Raw,
}

fn field(schema: &Value) -> Field {
    if let Some(options) = schema["enum"].as_array() {
        return Field::Choice(options.clone());
    }

    match schema["type"].as_str() {
        Some("string") => Field::Text {
            secret: schema["format"] == "password",
        },
        Some("number") => Field::Number { integer: false },
        Some("integer") => Field::Number { integer: true },
        Some("boolean") => Field::Toggle,
        _ => Field::Raw,
    }
}

/// `(key, schema)` for each config property, in the manifest's key order as
/// serde_json keeps it.
fn properties(folder: &Loaded) -> Vec<(String, Value)> {
    folder
        .manifest
        .as_ref()
        .and_then(|m| m.config_schema["properties"].as_object())
        .map(|props| props.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
        .unwrap_or_default()
}

/// What a value reads as in a field or a menu.
fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// The one line a row shows about itself, most urgent first.
#[derive(Debug, PartialEq)]
enum Standing {
    Missing,
    Failed(String),
    Changed,
    /// A renderer's files are the ones approved, and what this system's
    /// sandbox enforces for it isn't: its card asks again.
    SandboxChanged,
    Stopped(String),
    Needs(Vec<String>),
    /// A renderer that quit five times inside ten minutes and isn't started
    /// again until it's switched off and on, or a target's Start Again.
    Quit,
    /// A renderer that quit and is waiting out its restart.
    Restarting,
    On,
    Off,
}

/// A switched-on renderer's standing from what its sessions did: what its
/// render targets say, in the row's few words. Programs are looked up as its
/// start looks them up, so the row and the pane agree.
fn renderer_standing(folder: &Loaded, standing: Standing) -> Standing {
    use rox_services::renderers;

    let on = match standing {
        Standing::On => true,
        Standing::Needs(_) => false,
        standing => return standing,
    };

    let missing = renderers::missing_programs(folder);
    if !missing.is_empty() {
        return Standing::Needs(missing);
    }
    if !on {
        return Standing::Off;
    }

    if renderers::due(&folder.id).is_none() {
        Standing::Quit
    } else if renderers::exits(&folder.id) > 0 {
        Standing::Restarting
    } else {
        Standing::On
    }
}

/// Each picked file installs on its own and toasts its own outcome. The row
/// shows up through the rescan that follows, switched off, on the Plugins
/// page or the Renderers page by what the package declares.
pub(super) fn install_plugins(window: &mut Window, cx: &mut App) {
    let rx = rox_core::desktop::prompt_for_paths(
        cx,
        "settings plugins: install",
        PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: None,
        },
    );
    let origin = window.window_handle();

    cx.spawn(async move |cx| {
        let Ok(Ok(Some(paths))) = rx.await else {
            return;
        };

        for path in paths {
            // The hash and the copy both scale with the archive, which can
            // run to a gigabyte, so neither happens on the UI thread.
            let archive = path.clone();
            let installed = cx
                .background_executor()
                .spawn(async move {
                    let peek = package::peek(&archive)?;
                    host::install_file(&archive)?;

                    Ok::<_, String>(shown::plain(&peek.manifest.name, shown::NAME_MAX, false))
                })
                .await;

            cx.update(|cx| {
                let toast = match installed {
                    Ok(name) => {
                        host::rescan(cx);
                        Toast::new(
                            panel::Tone::Good,
                            rox_i18n::t!("settings-plugins-installed", name = name),
                        )
                    }
                    Err(e) => Toast::new(panel::Tone::Bad, crate::documents::package_reason(&e))
                        .title(rox_i18n::t!(
                            "settings-plugins-install-failed",
                            file = file_name(&path)
                        )),
                };
                toast.post(origin, cx);
            })
            .ok();
        }
    })
    .detach();
}

fn file_name(path: &std::path::Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

fn standing(
    folder: Option<&Loaded>,
    record: Option<&PluginRecord>,
    approved: bool,
    status: Option<Status>,
) -> Standing {
    let Some(folder) = folder else {
        return Standing::Missing;
    };

    if let Some(error) = &folder.error {
        return Standing::Failed(error.clone());
    }
    if folder.manifest.is_none() {
        return Standing::Failed(String::new());
    }

    let on = record.is_some_and(|record| record.enabled);
    let was_approved = record.is_some_and(|record| !record.hash.is_empty());
    if !approved && (on || was_approved) {
        return Standing::Changed;
    }

    if on && let Some(Status::Stopped(reason)) = status {
        return Standing::Stopped(reason);
    }

    let missing: Vec<String> = folder
        .programs
        .iter()
        .filter(|(_, found)| !found)
        .map(|(program, _)| program.clone())
        .collect();
    if !missing.is_empty() {
        return Standing::Needs(missing);
    }

    match on {
        true => Standing::On,
        false => Standing::Off,
    }
}

/// A renderer's tier on its row, only where it differs from the line over
/// the list, which says what every renderer runs as on this system: one that
/// asks to run unconfined, or for the network or folders, named. The card
/// says the rest.
fn tier_mark(tier: &rox_plugins::sandbox::Tier) -> Option<SharedString> {
    use rox_plugins::sandbox::Tier;

    match tier {
        Tier::Sandboxed {
            network, folders, ..
        } => {
            let what = asks_words(*network, 0, folders, false)?;
            Some(rox_i18n::t!("settings-plugins-tier-asks", what = what))
        }

        Tier::Unconfined => Some(rox_i18n::t!("settings-plugins-tier-unconfined")),

        // Every renderer runs so here, and the line over the list says why.
        Tier::Permissions(_) => None,
    }
}

/// A plugin's tier on its row (ADR 39). No line over the plugin list says
/// what they run as, since most ask for nothing, so each tier is named.
fn plugin_tier_mark(tier: &rox_plugins::sandbox::Tier) -> SharedString {
    use rox_plugins::sandbox::Tier;

    match tier {
        Tier::Sandboxed {
            network,
            hosts,
            folders,
            picked,
            ..
        } => match asks_words(*network, hosts.len(), folders, !picked.is_empty()) {
            Some(what) => rox_i18n::t!("settings-plugins-tier-sandboxed-asks", what = what),
            None => rox_i18n::t!("settings-plugins-tier-sandboxed"),
        },
        Tier::Unconfined => rox_i18n::t!("settings-plugins-tier-unconfined"),
        Tier::Permissions(_) => rox_i18n::t!("settings-plugins-tier-not-here"),
    }
}

/// A sandboxed tier's asks, as a row names them: the network, how many
/// hosts it lists, its folders and one the user picks. None when it asks
/// for nothing.
fn asks_words(
    network: bool,
    hosts: usize,
    folders: &[rox_plugins::sandbox::Folder],
    picked: bool,
) -> Option<String> {
    use rox_plugins::sandbox::Folder;

    let asks: Vec<SharedString> = network
        .then(|| rox_i18n::t!("settings-plugins-tier-network"))
        .into_iter()
        .chain((hosts > 0).then(|| rox_i18n::t!("settings-plugins-tier-hosts", count = hosts)))
        .chain(picked.then(|| rox_i18n::t!("settings-plugins-tier-picked")))
        .chain(folders.iter().map(|folder| match folder {
            Folder::Library => rox_i18n::t!("settings-plugins-tier-library"),
            Folder::Music => rox_i18n::t!("settings-plugins-folder-music"),
            Folder::Pictures => rox_i18n::t!("settings-plugins-folder-pictures"),
            Folder::Videos => rox_i18n::t!("settings-plugins-folder-videos"),
            Folder::Documents => rox_i18n::t!("settings-plugins-folder-documents"),
            Folder::Downloads => rox_i18n::t!("settings-plugins-folder-downloads"),
        }))
        .collect();

    (!asks.is_empty()).then(|| asks.join(", "))
}

/// One refusal by a plugin's proxy, as its row says it. The host is the
/// plugin's own choice, shown plain and capped by the proxy.
fn refusal_words(refusal: &rox_plugins::hosts::Refusal) -> SharedString {
    use rox_plugins::hosts::{Class, Why};

    let target = refusal.target.as_str();
    match &refusal.why {
        Why::Undeclared => rox_i18n::t!("settings-plugins-refused-undeclared", target = target),
        Why::NotPlain => rox_i18n::t!("settings-plugins-refused-not-plain", target = target),
        Why::Resolves(Class::Private) => {
            rox_i18n::t!("settings-plugins-refused-private", target = target)
        }
        Why::Resolves(_) => rox_i18n::t!("settings-plugins-refused-special", target = target),
        Why::Unresolved(_) => rox_i18n::t!("settings-plugins-refused-unresolved", target = target),
    }
}

/// What a folder a plugin reads from its config field is, under the field:
/// the folder it's granted, or why it isn't one.
fn picked_words(written: &str) -> SharedString {
    use rox_plugins::sandbox::NotGranted;

    match rox_services::renderers::chosen_folder(written) {
        Ok(path) => rox_i18n::t!(
            "settings-plugins-picked-granted",
            path = path.display().to_string()
        ),
        Err(NotGranted::Unset) => rox_i18n::t!("settings-plugins-picked-unset"),
        Err(NotGranted::NotAbsolute) => rox_i18n::t!("settings-plugins-picked-relative"),
        Err(NotGranted::NotAFolder) => rox_i18n::t!("settings-plugins-picked-missing"),
        Err(NotGranted::TooWide) => rox_i18n::t!("settings-plugins-picked-too-wide"),
    }
}

/// The line over the renderer list: what every renderer runs as on this
/// system, so a row only marks where it differs.
pub(super) fn sandbox_line(support: &rox_plugins::sandbox::Support) -> SharedString {
    use rox_plugins::sandbox::{Support, Unavailable};

    match support {
        Support::Sandbox { gaps, .. } if gaps.any() => {
            rox_i18n::t!("settings-plugins-renderers-sandboxed-gaps")
        }
        Support::Sandbox { .. } => rox_i18n::t!("settings-plugins-renderers-sandboxed"),
        Support::Unavailable(Unavailable::Platform) => {
            rox_i18n::t!("settings-plugins-renderers-unsandboxed-platform")
        }
        Support::Unavailable(Unavailable::NoLandlock) => {
            rox_i18n::t!("settings-plugins-renderers-unsandboxed-kernel")
        }
        Support::Unavailable(Unavailable::LandlockOff) => {
            rox_i18n::t!("settings-plugins-renderers-unsandboxed-off")
        }
        Support::Unavailable(Unavailable::NoSeccomp) => {
            rox_i18n::t!("settings-plugins-renderers-unsandboxed-seccomp")
        }
        Support::Unavailable(Unavailable::Failed(error)) => rox_i18n::t!(
            "settings-plugins-renderers-unsandboxed-failed",
            error = error.as_str()
        ),
    }
}

impl Standing {
    fn text(&self) -> SharedString {
        match self {
            Standing::Missing => rox_i18n::t!("settings-plugins-standing-missing"),
            Standing::Failed(_) => rox_i18n::t!("settings-plugins-standing-failed"),
            Standing::Changed => rox_i18n::t!("settings-plugins-standing-changed"),
            Standing::SandboxChanged => rox_i18n::t!("settings-plugins-standing-sandbox-changed"),
            Standing::Stopped(reason) if reason == STOPPED_AFTER_CRASHES => {
                rox_i18n::t!("settings-plugins-standing-stopped")
            }
            Standing::Stopped(reason) => reason.clone().into(),
            Standing::Needs(programs) => rox_i18n::t!(
                "settings-plugins-standing-needs",
                programs = programs.join(", ")
            ),
            Standing::Quit => rox_i18n::t!("settings-plugins-standing-quit"),
            Standing::Restarting => rox_i18n::t!("settings-plugins-standing-restarting"),
            Standing::On => rox_i18n::t!("settings-library-source-on"),
            Standing::Off => rox_i18n::t!("settings-library-source-off"),
        }
    }
}

/// A tooltip that wraps at [`TIP_MAX_W`], or narrower in a window too small
/// for that, so it never runs past the window's edge.
pub(super) fn wrapped_tip(text: SharedString, window: &mut Window, cx: &mut App) -> gpui::AnyView {
    let room = window.viewport_size().width - TIP_MARGIN * 2.;
    let width = if room < TIP_MAX_W { room } else { TIP_MAX_W };

    // The cap goes on a block of its own: the tooltip lays its text out in
    // a row, where a cap on the row clips the line instead of wrapping it.
    Tooltip::element(move |_, _| div().max_w(width).child(text.clone())).build(window, cx)
}

/// Whether a scanned package lists on the Renderers page: one that loads
/// as a renderer, or one that doesn't load and was found in the renderers
/// folder or refused as a renderer.
pub(super) fn is_renderer(folder: &Loaded) -> bool {
    folder.kind == Kind::Renderer
}

/// Whether a record whose package is gone was a renderer, by the manifest it
/// was last approved under, so its Missing row stays on its own page.
pub(super) fn was_renderer(record: &PluginRecord) -> bool {
    record.approved_manifest["capabilities"]["renderer"].is_object()
}

/// Member counts per collection, on its own connection like the Sources
/// table's stats.
fn read_collections(library: &Entity<Library>, id: &str, cx: &App) -> Vec<(String, usize)> {
    let db = library.read(cx).db_path();
    if !db.exists() {
        return Vec::new();
    }

    rox_library::store::open(&db)
        .ok()
        .and_then(|conn| rox_library::members::collections(&conn, &format!("plugin:{id}")).ok())
        .unwrap_or_default()
}

impl SettingsWindow {
    /// Off stops every plugin; each keeps its own switch for when this comes
    /// back on.
    fn set_plugins_enabled(&mut self, on: bool, cx: &mut Context<Self>) {
        self.plugins_enabled = on;
        Settings::update(move |s| s.plugins_enabled = on);
        settings::set_plugins_enabled(on, cx);
        // The folder watch starts only once plugins are on, so whatever
        // landed before that is found here.
        if on {
            host::rescan(cx);
        }
        host::apply(cx);
        cx.notify();
    }

    fn set_plugin_favourites(&mut self, on: bool, cx: &mut Context<Self>) {
        self.plugin_favourites = on;
        Settings::update(move |s| s.plugin_favourites = on);
        rox_services::plugin_favourites::set_enabled(&self.library, on, cx);
        cx.notify();
    }

    /// Read off the global each render: a Play From pick in a panel sets it
    /// too.
    fn lookup_field(&self, cx: &mut Context<Self>) -> AnyElement {
        let sources = host::searchable_sources();
        let current = settings::unknown_plugin();
        let label = current
            .as_ref()
            .and_then(|id| sources.iter().find(|(source, _)| source == id))
            .map(|(_, label)| SharedString::from(label.clone()));
        let asks = label.is_none();
        let this = cx.entity().downgrade();

        settings_ui::select_field(
            "settings-plugins-lookup-field",
            label.unwrap_or_else(|| rox_i18n::t!("settings-plugins-lookup-ask")),
            asks,
        )
        .dropdown_menu(move |mut menu, _, _| {
            let choices = std::iter::once((None, rox_i18n::t!("settings-plugins-lookup-ask")))
                .chain(
                    sources
                        .iter()
                        .map(|(id, label)| (Some(id.clone()), SharedString::from(label.clone()))),
                );
            for (id, label) in choices {
                let this = this.clone();
                let checked = current == id;
                menu = menu.item(PopupMenuItem::new(label).checked(checked).on_click(
                    move |_, _, cx| {
                        let id = id.clone();
                        settings::set_unknown_plugin(id.clone());
                        Settings::update(move |s| s.unknown_plugin = id);
                        this.update(cx, |_, cx| cx.notify()).ok();
                    },
                ));
            }

            menu
        })
        .into_any_element()
    }

    /// From render: re-read when the host moved, and give every text field a
    /// switched-on plugin's config shows an input to hold it. The Renderers
    /// page reads the same folders, with plugins on or off.
    pub(super) fn sync_plugins(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.plugin_page.generation != Some(host::generation()) {
            self.refresh_plugins(cx);
        }

        // Open, the Renderers page follows the folder so a renderer copied
        // in lists without a Rescan. The watch only rescans.
        if self.page == Page::Renderers {
            host::watch_folder(cx);
        }

        if !self.plugins_enabled {
            return;
        }

        // A Remove from Library elsewhere moves the counts without moving the host.
        if self.plugin_page.library_gen != Some(self.library.read(cx).projection_gen()) {
            self.read_plugin_counts(cx);
        }

        self.ensure_config_inputs(window, cx);
    }

    fn refresh_plugins(&mut self, cx: &mut Context<Self>) {
        // Read first, so a change landing mid-refresh moves it again.
        self.plugin_page.generation = Some(host::generation());

        let records = Settings::load().accounts.plugins;
        self.plugins = subsonic::read_plugins(&records, &self.library, cx);
        self.plugin_page.folders = host::loaded();
        self.read_plugin_counts(cx);
    }

    fn read_plugin_counts(&mut self, cx: &mut Context<Self>) {
        let library = self.library.read(cx);
        self.plugin_page.library_gen = Some(library.projection_gen());

        let ids: Vec<String> = self.plugins.iter().map(|(r, _)| r.id.clone()).collect();
        self.plugin_page.collections = ids
            .iter()
            .map(|id| (id.clone(), read_collections(&self.library, id, cx)))
            .collect();
        self.plugin_page.in_library = ids
            .into_iter()
            .map(|id| {
                let counts = plugin_library::in_library(library, &format!("plugin:{id}"));
                (id, counts)
            })
            .collect();
    }

    fn record(&self, id: &str) -> Option<&PluginRecord> {
        self.plugins
            .iter()
            .map(|(record, _)| record)
            .find(|record| record.id == id)
    }

    fn ensure_config_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut wanted = Vec::new();
        for folder in &self.plugin_page.folders {
            let Some(record) = self.record(&folder.id).filter(|r| r.enabled) else {
                continue;
            };

            for (key, schema) in properties(folder) {
                let id = (folder.id.clone(), key.clone());
                if self.plugin_page.inputs.contains_key(&id) {
                    continue;
                }

                let kind = field(&schema);
                if matches!(kind, Field::Text { .. } | Field::Number { .. }) {
                    wanted.push((id, kind, plain(&record.config[key.as_str()])));
                }
            }
        }

        for ((id, key), kind, value) in wanted {
            let secret = matches!(kind, Field::Text { secret: true });
            let input = cx.new(|cx| {
                InputState::new(window, cx)
                    .masked(secret)
                    .default_value(value)
            });

            let (plugin, name) = (id.clone(), key.clone());
            let _changes = cx.subscribe(&input, move |this, input, event: &InputEvent, cx| {
                match event {
                    InputEvent::Change => {
                        let text = input.read(cx).value().to_string();
                        let Some(value) = parse(&kind, &text) else {
                            return;
                        };

                        host::set_config(&plugin, &name, value);
                        this.plugin_page.config_dirty = true;
                    }

                    // The host restarts with its new config once the edit ends.
                    InputEvent::Blur | InputEvent::PressEnter { .. } => {
                        this.commit_plugin_config(cx);
                    }

                    _ => {}
                }
            });

            self.plugin_page
                .inputs
                .insert((id, key), ConfigInput { input, _changes });
        }
    }

    /// Rescans so each plugin's Needs line follows the folders. Running
    /// plugins keep the PATH they started with. Also run when the page is
    /// left or the window closes.
    pub(super) fn commit_program_folders(&mut self, cx: &mut App) {
        if std::mem::take(&mut self.program_folders.dirty) {
            host::rescan(cx);
        }
    }

    /// Restarts any host whose config moved. Also run when the page is left
    /// or the window closes, since those end an edit without a blur.
    pub(super) fn commit_plugin_config(&mut self, cx: &mut App) {
        if std::mem::take(&mut self.plugin_page.config_dirty) {
            host::apply(cx);
        }
    }

    pub(super) fn switch_plugin(&mut self, id: &str, on: bool, cx: &mut Context<Self>) {
        if !on {
            host::set_enabled(id, false, cx);
            self.refresh_plugins(cx);
            cx.notify();
            return;
        }

        let Some(folder) = self
            .plugin_page
            .folders
            .iter()
            .find(|folder| folder.id == id && folder.runs())
            .cloned()
        else {
            return;
        };

        // This exact folder was approved before, as the tier it runs as
        // now when it's a renderer: switching on asks nothing.
        let approved = settings::plugin_approved(id, &folder.hash)
            && rox_services::renderers::sandbox_approved(&folder, self.record(id));
        if approved {
            host::approve(&folder, cx);
            self.plugin_page.open.insert(id.to_string());
            self.refresh_plugins(cx);
            self.offer_renderer_signals(id);
        } else if let Some(card) = EnableCard::of(folder, self.record(id)) {
            self.pending = Some(Pending::EnablePlugin(Box::new(card)));
        }

        cx.notify();
    }

    /// Only ever called from the enable card's Switch On.
    pub(super) fn confirm_enable_plugin(&mut self, card: Box<EnableCard>, cx: &mut Context<Self>) {
        let id = card.folder().id.clone();
        card.accept(cx);
        self.plugin_page.open.insert(id.clone());
        self.refresh_plugins(cx);
        self.offer_renderer_signals(&id);
        cx.notify();
    }

    /// The signals renderer `id` asks for that the pool lacks, once it's
    /// switched on as it stands, for the offer and its Add.
    fn renderer_signals_missing(&self, id: &str) -> (String, Vec<rox_viz::signal::Signal>) {
        let renderer = rox_services::renderers::all()
            .into_iter()
            .find(|renderer| renderer.id == id && renderer.approved && renderer.enabled);

        match renderer {
            Some(renderer) => (
                crate::canvas::target::renderer_label(&renderer),
                rox_services::renderers::signals_to_add(&renderer.signals, &self.signals.pool()),
            ),
            None => (String::new(), Vec::new()),
        }
    }

    /// Offers what a renderer just switched on here asks for, as a canvas
    /// and a Renderer panel offer it. Nothing goes in the pool until Add.
    pub(super) fn offer_renderer_signals(&mut self, id: &str) {
        let (name, missing) = self.renderer_signals_missing(id);
        if missing.is_empty() {
            return;
        }

        let words = crate::canvas::target::words_for(&missing, &self.signals.pool());
        self.pending = Some(Pending::AddSignals {
            id: id.to_string(),
            name,
            words,
        });
    }

    /// The offer's Add, read again, since the pool can move while it's up.
    pub(super) fn add_renderer_signals(&mut self, id: &str, cx: &mut Context<Self>) {
        let (_, adding) = self.renderer_signals_missing(id);
        if adding.is_empty() {
            return;
        }

        let hub = self.signals.clone();
        hub.edit(|pool| {
            crate::objects::merge_signals(pool, &adding);
        });
        rox_panel_api::signal_ui::persist_pool_soon(&hub, cx);
        log::info!(
            "settings: added {} signals renderer:{id} asks for",
            adding.len()
        );
        cx.notify();
    }

    pub(super) fn remove_plugin(&mut self, id: String, cx: &mut Context<Self>) {
        // The file the catalog would have stored it as, which is where the
        // install put it.
        let kind = self.plugin_kind(&id);
        let stored = settings::package_dir(kind).join(format!("{id}.{}", kind.ext()));

        let removing = host::remove(&id, cx);
        crate::catalog::forget(&stored, cx);

        self.plugin_page
            .inputs
            .retain(|(plugin, _), _| *plugin != id);
        self.plugin_page.open.remove(&id);
        self.refresh_plugins(cx);

        cx.spawn(async move |this, cx| {
            if let Err(e) = removing.await {
                log::warn!("plugin:{id}: removing its rows failed: {e}");
            }

            this.update(cx, |this, cx| {
                this.refresh_plugins(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();

        cx.notify();
    }

    /// Whether the plugin's folder is still in the plugins folder, loadable
    /// or not.
    pub(super) fn plugin_folder_present(&self, id: &str) -> bool {
        self.plugin_page
            .folders
            .iter()
            .any(|folder| folder.id == id)
    }

    /// Whether the package holding `id` is a renderer, so its rows and its
    /// confirms say so.
    pub(super) fn plugin_is_renderer(&self, id: &str) -> bool {
        self.plugin_kind(id) == Kind::Renderer
    }

    /// What the package holding `id` is, or for a record whose package is
    /// gone, what it was last approved as.
    fn plugin_kind(&self, id: &str) -> Kind {
        let found = self
            .plugin_page
            .folders
            .iter()
            .find(|folder| folder.id == id)
            .map(|folder| folder.kind);
        let was = self.record(id).map(|record| match was_renderer(record) {
            true => Kind::Renderer,
            false => Kind::Plugin,
        });

        found.or(was).unwrap_or(Kind::Plugin)
    }

    /// Whether the package holding `id` came from a `.roxp` or a `.roxr`, so
    /// removing it deletes the file. The first row for an id is the holder, the one
    /// `host::remove` acts on.
    pub(super) fn plugin_is_package(&self, id: &str) -> bool {
        self.plugin_page
            .folders
            .iter()
            .find(|folder| folder.id == id)
            .is_some_and(|folder| matches!(folder.origin, Origin::Package(_)))
    }

    /// Packing hashes and compresses the whole folder, so it runs off the UI
    /// thread.
    fn pack_plugin(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let home = dirs::home_dir().unwrap_or_default();
        let file = format!("{id}.{}", self.plugin_kind(id).ext());
        let rx = rox_core::desktop::prompt_for_new_path(
            cx,
            "settings plugins: pack",
            &home,
            Some(file.as_str()),
        );

        let origin = window.window_handle();
        let name = self.plugin_name(id);
        let id = id.to_string();

        cx.spawn(async move |_, cx| {
            let Ok(Ok(Some(path))) = rx.await else {
                return;
            };

            let out = path.clone();
            let packed = cx
                .background_executor()
                .spawn(async move { host::pack(&id, &out) })
                .await;

            let toast = match packed {
                Ok(previews) => Toast::new(
                    panel::Tone::Good,
                    crate::previews::packed_line(&path, &previews),
                ),
                Err(e) => Toast::new(panel::Tone::Bad, crate::documents::package_reason(&e))
                    .title(rox_i18n::t!("settings-plugins-pack-failed", name = name)),
            };
            cx.update(|cx| toast.post(origin, cx)).ok();
        })
        .detach();
    }

    pub(super) fn plugin_name(&self, id: &str) -> String {
        let manifest_name = self
            .plugin_page
            .folders
            .iter()
            .find(|folder| folder.id == id)
            .and_then(|folder| folder.manifest.as_ref())
            .map(|manifest| manifest.name.clone());

        manifest_name
            .or_else(|| {
                self.record(id)
                    .map(|record| shown::plain(&record.label, shown::NAME_MAX, false))
                    .filter(|label| !label.is_empty())
            })
            .unwrap_or_else(|| id.to_string())
    }

    fn toggle_plugin_open(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.plugin_page.open.remove(id) {
            self.plugin_page.open.insert(id.to_string());
        }
        cx.notify();
    }

    fn sync_plugin(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.plugin_page.syncing.insert(id.to_string()) {
            return;
        }
        self.plugin_page.errors.remove(id);

        let sync = host::sync_now(self.library.clone(), &format!("plugin:{id}"), cx);
        let id = id.to_string();

        cx.spawn(async move |this, cx| {
            let outcome = sync.await;

            this.update(cx, |this, cx| {
                this.plugin_page.syncing.remove(&id);
                if let Err(e) = outcome {
                    this.plugin_page.errors.insert(id.clone(), e);
                }

                let counts = read_collections(&this.library, &id, cx);
                this.plugin_page.collections.insert(id, counts);
                cx.notify();
            })
            .ok();
        })
        .detach();

        cx.notify();
    }

    pub(super) fn plugins_page(&self, q: &Query, cx: &mut Context<Self>) -> PageBody {
        let controls = package_controls(
            Kind::Plugin,
            rox_i18n::t!("settings-plugins-guide"),
            GUIDE_URL,
        );

        // One row per plugin the scan found, then one per record whose plugin
        // is gone. Renderers list on their own page.
        let (rows, missing) = self.package_rows(false, cx);
        let empty = rows.is_empty();

        let mut keywords = vec![
            "plugin",
            "extension",
            "source",
            "folder",
            "approve",
            "developer",
        ];
        keywords.extend(
            self.plugin_page
                .folders
                .iter()
                .filter(|f| !is_renderer(f))
                .map(|f| f.id.as_str()),
        );
        keywords.extend(missing.iter().copied());

        let intro = div()
            .text_xs()
            .text_color(palette::text_muted())
            .child(rox_i18n::t!("settings-plugins-intro"));

        let table = div().flex().flex_col().children(rows).when(empty, |d| {
            d.child(
                div()
                    .py(tokens::SPACE_XS)
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("settings-plugins-empty")),
            )
        });

        PageBody::new().section(Section::new(
            q,
            icons::PLUG,
            rox_i18n::t!("settings-page-plugins"),
            Some(controls.into_any_element()),
            |rows| {
                rows.keyed(
                    "settings-plugins-enable",
                    &["plugin", "extension", "source", "addon"],
                    panel::toggle(self.plugins_enabled, Self::set_plugins_enabled, cx),
                )
                .when(self.plugins_enabled, |rows| {
                    rows.keyed(
                        PROGRAM_FOLDERS_KEY,
                        PROGRAM_FOLDERS_KEYWORDS,
                        ProgramFolders::field(&self.program_folders.plugins),
                    )
                    .keyed(
                        "settings-plugins-favourites",
                        &["favourite", "favorite", "heart", "sync"],
                        panel::toggle(self.plugin_favourites, Self::set_plugin_favourites, cx),
                    )
                    .keyed(
                        "settings-plugins-lookup",
                        &["unknown", "search", "play from", "default", "lookup"],
                        self.lookup_field(cx),
                    )
                    .custom(&keywords, || intro.into_any_element())
                    .custom(&keywords, || table.into_any_element())
                })
            },
        ))
    }

    /// The rows of one page: the renderers, or everything else. Each package
    /// the scan found, then each record whose package is gone, with the ids
    /// of those for the page's search words.
    pub(super) fn package_rows(
        &self,
        renderers: bool,
        cx: &mut Context<Self>,
    ) -> (Vec<AnyElement>, Vec<&str>) {
        // The scan puts the plugin holding an id ahead of every package it
        // refused, and those share its id, so each refused one draws as its
        // own row under its own key.
        let mut seen: HashMap<&str, usize> = HashMap::new();
        let mut rows: Vec<AnyElement> = Vec::new();
        for folder in &self.plugin_page.folders {
            let before = seen.entry(folder.id.as_str()).or_default();
            let refused = (*before > 0).then_some((folder, *before));
            *before += 1;

            if is_renderer(folder) == renderers {
                rows.push(self.plugin_row(&folder.id, refused, cx).into_any_element());
            }
        }

        let missing: Vec<&str> = self
            .plugins
            .iter()
            .map(|(record, _)| record)
            .filter(|record| !self.plugin_page.folders.iter().any(|f| f.id == record.id))
            .filter(|record| was_renderer(record) == renderers)
            .map(|record| record.id.as_str())
            .collect();
        for id in &missing {
            rows.push(self.plugin_row(id, None, cx).into_any_element());
        }

        (rows, missing)
    }

    /// `refused` is a package the scan turned away because another plugin
    /// holds its id, with how many rows for that id came before it. It has
    /// no record of its own: the one under its id is the holder's. A
    /// renderer's row is drawn here too, for the Renderers page.
    fn plugin_row(
        &self,
        id: &str,
        refused: Option<(&Loaded, usize)>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (folder, record, key) = match refused {
            // A valid id has no colon, so this key can't be another plugin's.
            Some((folder, before)) => (Some(folder), None, format!("{id}:refused-{before}")),
            None => (
                self.plugin_page.folders.iter().find(|f| f.id == id),
                self.record(id),
                id.to_string(),
            ),
        };
        let files_approved = folder.is_some_and(|f| settings::plugin_approved(id, &f.hash));
        let sandbox_holds =
            folder.is_none_or(|f| rox_services::renderers::sandbox_approved(f, record));
        let standing = match standing(
            folder,
            record,
            files_approved && sandbox_holds,
            host::status(id),
        ) {
            // The files didn't change, so "changed on disk" would be wrong.
            Standing::Changed if files_approved => Standing::SandboxChanged,
            standing => standing,
        };
        let standing = match folder.filter(|folder| is_renderer(folder)) {
            Some(folder) => renderer_standing(folder, standing),
            None => standing,
        };
        let on = record.is_some_and(|r| r.enabled) && folder.is_some_and(Loaded::runs);
        // A renderer has no source, providers or config rows to unfold.
        let renderer = folder.is_some_and(is_renderer);
        let foldable = on && !renderer;
        let open = foldable && self.plugin_page.open.contains(id);

        let version = folder
            .and_then(|f| f.manifest.as_ref())
            .map(|m| m.version.clone())
            .unwrap_or_default();

        // What a renderer runs as here, beside its version (ADR 38), and a
        // plugin that asks for a tier (ADR 39).
        let tier = folder.and_then(
            |f| match f.manifest.as_ref()?.capabilities.renderer.as_ref() {
                Some(cap) => tier_mark(&rox_services::renderers::tier(f, cap)),
                None => rox_services::renderers::plugin_tier(f).map(|t| plugin_tier_mark(&t)),
            },
        );

        // Only a switched-on plugin has details to fold. The rest keep the
        // chevron's width so every name lines up.
        let fold = match foldable {
            true => {
                let plugin = id.to_string();
                icon_button(
                    match open {
                        true => icons::CHEVRON_DOWN,
                        false => icons::CHEVRON_RIGHT,
                    },
                    false,
                    cx.listener(move |this, _, _, cx| this.toggle_plugin_open(&plugin, cx)),
                )
                .keyed(SharedString::from(format!("plugin-fold-{id}")))
                .into_any_element()
            }
            false => div()
                .flex_none()
                .w(px(14.) + tokens::SPACE_XS * 2.)
                .into_any_element(),
        };

        let name = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .child(fold)
            .child(
                svg()
                    .path(match renderer {
                        true => icons::MONITOR_PLAY,
                        false => icons::PLUG,
                    })
                    .size(px(14.))
                    .flex_none()
                    .text_color(palette::text_muted()),
            )
            .children(crate::previews::row_thumb(
                folder.and_then(crate::previews::Set::of_plugin),
                &key,
                cx,
            ))
            .child(div().min_w_0().truncate().child(match refused {
                Some((folder, _)) => file_name(&folder.dir),
                None => self.plugin_name(id),
            }))
            .when(!version.is_empty(), |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(version),
                )
            })
            .when_some(tier, |d, tier| {
                d.child(
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(tier),
                )
            })
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(standing.text()),
            );

        let remove = record.map(|_| {
            let key = SharedString::from(format!("plugin-remove-{id}"));
            let id = id.to_string();
            icon_button(
                icons::CLOSE,
                false,
                cx.listener(move |this, _, _, cx| {
                    this.pending = Some(Pending::RemovePlugin(id.clone()));
                    cx.notify();
                }),
            )
            .keyed(key)
        });

        // A package isn't edited in place, so Developer mode and Pack are a
        // folder's alone.
        let is_folder = folder.is_some_and(|f| f.origin == Origin::Folder);
        let developing = host::developing(id);

        let pack = (on && is_folder && developing).then(|| {
            let plugin = id.to_string();
            div()
                .id(SharedString::from(format!("plugin-pack-{id}")))
                .child(
                    icon_button(
                        icons::UPLOAD,
                        false,
                        cx.listener(move |this, _, window, cx| {
                            this.pack_plugin(&plugin, window, cx)
                        }),
                    )
                    .keyed(SharedString::from(format!("plugin-pack-button-{id}"))),
                )
                .tooltip(move |window, cx| {
                    let tip = match renderer {
                        true => rox_i18n::t!("settings-plugins-pack-renderer"),
                        false => rox_i18n::t!("settings-plugins-pack"),
                    };
                    Tooltip::new(tip).build(window, cx)
                })
        });

        let developer = (on && is_folder).then(|| {
            let plugin = id.to_string();
            div()
                .id(SharedString::from(format!("plugin-developer-{id}")))
                .child(
                    icon_button(
                        icons::SQUARE_TERMINAL,
                        false,
                        cx.listener(move |this, _, _, cx| {
                            host::set_developing(&plugin, !developing);
                            this.refresh_plugins(cx);
                            cx.notify();
                        }),
                    )
                    .keyed(SharedString::from(format!("plugin-developer-button-{id}")))
                    .when(developing, |d| d.bg(palette::bg_control_active())),
                )
                .tooltip(move |window, cx| {
                    let tip = match renderer {
                        true => rox_i18n::t!("settings-plugins-renderer-developer"),
                        false => rox_i18n::t!("settings-plugins-developer"),
                    };
                    wrapped_tip(tip, window, cx)
                })
        });

        let switch: Option<AnyElement> = match folder {
            Some(folder) if folder.runs() => {
                let id = id.to_string();
                Some(
                    panel::toggle(
                        on,
                        move |this: &mut Self, on, cx| this.switch_plugin(&id, on, cx),
                        cx,
                    )
                    .into_any_element(),
                )
            }
            Some(_) => Some(panel::toggle_locked(false).into_any_element()),
            None => None,
        };

        let line = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_MD)
            .py(tokens::SPACE_XS)
            .border_b_1()
            .border_color(palette::border())
            .when(!on, |row| row.text_color(palette::text_muted()))
            .child(name)
            .child(
                div()
                    .w(PLUGIN_ACTION_W)
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_end()
                    .gap(tokens::SPACE_XS)
                    .children(pack)
                    .children(developer)
                    .children(remove)
                    .children(switch),
            );

        let failure = match &standing {
            Standing::Failed(reason) if !reason.is_empty() => {
                Some(crate::documents::package_reason(reason).to_string())
            }
            _ => None,
        };
        // What a renderer that quit last wrote to stderr, behind the reason.
        let said = match &standing {
            Standing::Quit | Standing::Restarting => {
                Some(rox_services::renderers::last_words(id)).filter(|said| !said.is_empty())
            }
            _ => None,
        };
        // A refused package shares the holder's id, and the error is the
        // holder's.
        let sync_error = match refused {
            Some(_) => None,
            None => self.plugin_page.errors.get(id).cloned(),
        };

        // Approved when a plugin that asked for nothing ran with the user's
        // permissions, and sandboxed now (ADR 39). Said on its row until a
        // new approval, louder once it has stopped. The user can hide the
        // quiet form; a stop brings it back, since the note may say why.
        let upgraded = (on && refused.is_none())
            .then_some(folder)
            .flatten()
            .filter(|folder| rox_services::renderers::sandboxed_since_approval(folder, record))
            .and_then(|_| {
                let stopped = matches!(standing, Standing::Stopped(_));
                if !stopped && record.is_some_and(|r| r.sandbox_note_hidden) {
                    return None;
                }

                let mut lines = vec![rox_i18n::t!("settings-plugins-now-sandboxed")];
                if stopped {
                    lines.push(rox_i18n::t!("settings-plugins-now-sandboxed-stopped"));
                }
                let banner = panel::banner(
                    match stopped {
                        true => panel::Tone::Warn,
                        false => panel::Tone::Info,
                    },
                    rox_i18n::t!("settings-plugins-now-sandboxed-title"),
                    lines,
                );

                let page = cx.entity().downgrade();
                let plugin = id.to_string();
                let hide = (!stopped).then(|| {
                    small_button(
                        rox_i18n::t!("settings-plugins-now-sandboxed-hide"),
                        icons::CLOSE,
                        false,
                        move |_, _, cx| {
                            host::hide_sandbox_note(&plugin);
                            page.update(cx, |page, cx| {
                                page.refresh_plugins(cx);
                                cx.notify();
                            })
                            .ok();
                        },
                    )
                    .keyed(SharedString::from(format!("plugin-{id}-hide-sandbox-note")))
                });

                Some(banner.children(hide))
            });

        // What its proxy turned away, for the user and the plugin's author.
        let turned_away = match refused {
            Some(_) => Vec::new(),
            None => host::refused(id),
        };
        let turned_away = (!turned_away.is_empty()).then(|| {
            panel::banner(
                panel::Tone::Warn,
                rox_i18n::t!("settings-plugins-refused-title"),
                turned_away.iter().rev().map(refusal_words).collect(),
            )
        });

        let below = open
            || failure.is_some()
            || sync_error.is_some()
            || said.is_some()
            || upgraded.is_some()
            || turned_away.is_some();

        div()
            .id(SharedString::from(format!("plugin-{key}")))
            .flex()
            .flex_col()
            .gap(tokens::SPACE_XS)
            // Whatever hangs under the line keeps clear of the next row's.
            .when(below, |d| d.pb(tokens::SPACE_MD))
            .child(line)
            .when_some(failure, |d, reason| {
                d.child(panel::banner(
                    panel::Tone::Bad,
                    match renderer {
                        true => rox_i18n::t!("settings-plugins-renderer-failed-title"),
                        false => rox_i18n::t!("settings-plugins-failed-title"),
                    },
                    vec![reason.into()],
                ))
            })
            .when_some(said, |d, said| {
                d.child(panel::banner(
                    panel::Tone::Bad,
                    rox_i18n::t!("settings-plugins-renderer-last-words"),
                    said.into_iter().map(Into::into).collect(),
                ))
            })
            .when_some(sync_error, |d, error| {
                d.child(panel::banner(
                    panel::Tone::Bad,
                    rox_i18n::t!("settings-plugins-sync-failed"),
                    vec![error.into()],
                ))
            })
            .children(upgraded)
            .children(turned_away)
            .when(open, |d| {
                d.children(folder.map(|folder| self.plugin_details(folder, cx)))
            })
    }

    /// Under a switched-on plugin: scrobbling and lyrics if it asks, its
    /// config, what it has in the library, and its synced collections.
    fn plugin_details(&self, folder: &Loaded, cx: &mut Context<Self>) -> Div {
        let id = folder.id.clone();
        let record = self.record(&id);
        let config = record.map(|r| r.config.clone()).unwrap_or(Value::Null);

        let manifest = folder.manifest.as_ref();
        let cap = manifest.and_then(|m| m.capabilities.source.as_ref());
        let providers = manifest
            .map(|m| m.capabilities.providers)
            .unwrap_or_default();

        let mut body = div().flex().flex_col().gap(tokens::SPACE_SM);
        // Each row under its own name, so its switch keeps its own focus.
        let row = |name: &str| div().id(SharedString::from(format!("plugin-{id}-{name}")));

        if cap.is_some_and(|cap| cap.scrobble) {
            body = body.child(row("scrobble").child(Self::plugin_switch(
                &id,
                rox_i18n::t!("settings-plugins-scrobble"),
                rox_i18n::try_translate("settings-plugins-scrobble.description"),
                record.is_some_and(|r| r.scrobble),
                host::set_scrobble,
                cx,
            )));
        }

        // One switch covers both lyrics roles, so its line says which ones
        // this plugin declares.
        let lyrics_line = match (cap.is_some_and(|cap| cap.lyrics), providers.lyrics) {
            (true, true) => Some("settings-plugins-lyrics-both"),
            (true, false) => Some("settings-plugins-lyrics-own"),
            (false, true) => Some("settings-plugins-lyrics-library"),
            (false, false) => None,
        };
        if let Some(line) = lyrics_line {
            body = body.child(row("lyrics").child(Self::plugin_switch(
                &id,
                rox_i18n::t!("settings-plugins-lyrics"),
                Some(rox_i18n::t!(line)),
                record.is_some_and(|r| r.lyrics),
                host::set_lyrics,
                cx,
            )));
        }

        if providers.metadata {
            body = body.child(row("metadata").child(Self::plugin_switch(
                &id,
                rox_i18n::t!("settings-plugins-metadata"),
                rox_i18n::try_translate("settings-plugins-metadata.description"),
                record.is_some_and(|r| r.metadata),
                host::set_metadata,
                cx,
            )));
        }

        if providers.artist {
            body = body.child(row("artist").child(Self::plugin_switch(
                &id,
                rox_i18n::t!("settings-plugins-artist"),
                rox_i18n::try_translate("settings-plugins-artist.description"),
                record.is_some_and(|r| r.artist),
                host::set_artist,
                cx,
            )));
        }

        // The config fields whose folder the sandbox lets it read.
        let picked: Vec<String> = match rox_services::renderers::plugin_tier(folder) {
            Some(rox_plugins::sandbox::Tier::Sandboxed { picked, .. }) => picked,
            _ => Vec::new(),
        };

        for (key, schema) in properties(folder) {
            let title = schema["title"]
                .as_str()
                .filter(|title| !title.is_empty())
                .unwrap_or(&key)
                .to_string();
            let description = schema["description"]
                .as_str()
                .filter(|text| !text.is_empty())
                .map(|text| SharedString::from(text.to_string()));
            let current = &config[key.as_str()];

            // Whatever the plugin's own description says, rox says what the
            // sandbox grants from this field.
            let description = match picked.contains(&key) {
                true => {
                    let grant = picked_words(current.as_str().unwrap_or_default());
                    Some(match description {
                        Some(text) => format!("{text}\n{grant}").into(),
                        None => grant,
                    })
                }
                false => description,
            };

            let control = self.config_control(&id, &key, &schema, current, cx);
            body = body.child(row(&format!("config-{key}")).child(panel::setting_row(
                title,
                description,
                control,
            )));
        }

        // Library counts and synced collections only exist for a source.
        if cap.is_none() {
            return body;
        }

        body.child(self.library_block(&id))
            .child(self.synced_block(&id, record, cx))
    }

    /// One of a plugin's switches. `set` writes its record, then the page re-reads.
    fn plugin_switch(
        id: &str,
        title: SharedString,
        description: Option<SharedString>,
        on: bool,
        set: fn(&str, bool),
        cx: &mut Context<Self>,
    ) -> Div {
        let plugin = id.to_string();
        panel::setting_row(
            title,
            description,
            panel::toggle(
                on,
                move |this: &mut Self, on, cx| {
                    set(&plugin, on);
                    this.refresh_plugins(cx);
                    cx.notify();
                },
                cx,
            ),
        )
    }

    /// How many of the plugin's tracks are in the library, with a way to see
    /// them there.
    fn library_block(&self, id: &str) -> Div {
        let counts = self
            .plugin_page
            .in_library
            .get(id)
            .copied()
            .unwrap_or_default();

        let source = format!("plugin:{id}");
        let state = self.state.clone();
        let workspace_window = self.workspace_window;
        let show = small_button(
            rox_i18n::t!("settings-plugins-show-in-library"),
            icons::SEARCH,
            counts.tracks == 0,
            move |_, _, cx| show_in_library(&state, &source, workspace_window, cx),
        )
        .keyed(SharedString::from(format!("plugin-{id}-show-in-library")));

        let line = |label: SharedString, count: usize| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_MD)
                .child(div().flex_1().min_w_0().truncate().child(label))
                .child(
                    div()
                        .flex_none()
                        .text_color(palette::text_muted())
                        .child(rox_i18n::t!(
                            "settings-common-tracks-count",
                            count = count as u64
                        )),
                )
        };

        let header = div()
            .text_xs()
            .text_color(palette::text_muted())
            .child(rox_i18n::t!("settings-plugins-library"));

        settings_ui::nested(
            div()
                .flex()
                .flex_col()
                .gap(tokens::SPACE_XS)
                .child(settings_ui::block_header(header, show))
                .child(line(
                    rox_i18n::t!("settings-plugins-library-all"),
                    counts.tracks,
                ))
                .child(line(
                    rox_i18n::t!("settings-plugins-library-saved"),
                    counts.saved,
                )),
        )
    }

    fn config_control(
        &self,
        id: &str,
        key: &str,
        schema: &Value,
        current: &Value,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match field(schema) {
            Field::Text { .. } | Field::Number { .. } => {
                match self
                    .plugin_page
                    .inputs
                    .get(&(id.to_string(), key.to_string()))
                {
                    Some(field) => Input::new(&field.input).w(px(240.)).into_any_element(),
                    // Made on the next render.
                    None => div().into_any_element(),
                }
            }

            Field::Toggle => {
                let (plugin, name) = (id.to_string(), key.to_string());
                panel::toggle(
                    current.as_bool().unwrap_or(false),
                    move |this: &mut Self, on, cx| {
                        host::set_config(&plugin, &name, Value::Bool(on));
                        this.refresh_plugins(cx);
                        host::apply(cx);
                        cx.notify();
                    },
                    cx,
                )
                .into_any_element()
            }

            Field::Choice(options) => {
                let host_entity = cx.entity().downgrade();
                let (plugin, name) = (id.to_string(), key.to_string());
                let picked = current.clone();

                settings_ui::select_field(
                    SharedString::from(format!("plugin-{id}-{key}")),
                    plain(current),
                    current.is_null(),
                )
                .dropdown_menu(move |mut menu, _, _| {
                    for option in &options {
                        let (this, plugin, name, value) = (
                            host_entity.clone(),
                            plugin.clone(),
                            name.clone(),
                            option.clone(),
                        );
                        menu = menu.item(
                            PopupMenuItem::new(plain(option))
                                .checked(*option == picked)
                                .on_click(move |_, _, cx| {
                                    host::set_config(&plugin, &name, value.clone());
                                    host::apply(cx);
                                    if let Some(this) = this.upgrade() {
                                        this.update(cx, |this, cx| {
                                            this.refresh_plugins(cx);
                                            cx.notify();
                                        });
                                    }
                                }),
                        );
                    }

                    menu
                })
                .into_any_element()
            }

            Field::Raw => readout(match current.is_null() {
                true => schema.to_string(),
                false => current.to_string(),
            })
            .into_any_element(),
        }
    }

    fn synced_block(&self, id: &str, record: Option<&PluginRecord>, cx: &mut Context<Self>) -> Div {
        let syncing = self.plugin_page.syncing.contains(id);
        let plugin = id.to_string();
        let sync = small_button(
            rox_i18n::t!("settings-plugins-sync-now"),
            icons::REFRESH_CW,
            syncing,
            cx.listener(move |this, _, _, cx| this.sync_plugin(&plugin, cx)),
        );

        let counts = self.plugin_page.collections.get(id);
        let synced = record.map(|r| r.synced.as_slice()).unwrap_or_default();

        let lines: Vec<Div> =
            synced
                .iter()
                .map(|collection| {
                    let count = counts
                        .and_then(|counts| counts.iter().find(|(c, _)| *c == collection.id))
                        .map(|(_, count)| *count)
                        .unwrap_or(0);
                    let title = match collection.title.is_empty() {
                        true => collection.id.clone(),
                        false => collection.title.clone(),
                    };

                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(tokens::SPACE_MD)
                        .child(div().flex_1().min_w_0().truncate().child(title))
                        .child(div().flex_none().text_color(palette::text_muted()).child(
                            rox_i18n::t!("settings-common-tracks-count", count = count as u64),
                        ))
                })
                .collect();
        let none = lines.is_empty();

        let header = div()
            .text_xs()
            .text_color(palette::text_muted())
            .child(rox_i18n::t!("settings-plugins-synced"));

        settings_ui::nested(
            div()
                .flex()
                .flex_col()
                .gap(tokens::SPACE_XS)
                .child(settings_ui::block_header(header, sync))
                .children(lines)
                .when(none, |d| {
                    d.child(coverage_note(
                        rox_i18n::t!("settings-plugins-synced-none").to_string(),
                    ))
                }),
        )
    }
}

/// Install, Reveal Folder, Rescan and a guide, at the head of the Plugins
/// and the Renderers pages. Install on either takes either kind and puts it
/// in its own folder, and Reveal Folder opens the page's own.
pub(super) fn package_controls(kind: Kind, guide: SharedString, url: &'static str) -> Div {
    let dir = settings::package_dir(kind);
    let key = kind.folder();

    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_XS)
        .child(
            small_button(
                rox_i18n::t!("settings-plugins-install"),
                icons::DOWNLOAD,
                false,
                |_, window, cx| install_plugins(window, cx),
            )
            .keyed(SharedString::from(format!("{key}-install"))),
        )
        .child(small_button(
            rox_i18n::t!("settings-plugins-reveal"),
            icons::FOLDER,
            false,
            move |_, _, cx| {
                // rox never makes the folder on its own; this is where
                // the user asks for it. The watch picks it up.
                if let Err(e) = std::fs::create_dir_all(&dir) {
                    log::warn!("plugins: creating {}: {e}", dir.display());
                }
                rox_core::desktop::reveal_path(cx, "settings plugins: reveal folder", &dir);
            },
        ))
        .child(small_button(
            rox_i18n::t!("settings-common-rescan"),
            icons::REFRESH_CW,
            false,
            |_, _, cx| host::rescan(cx),
        ))
        .child(small_button(
            guide,
            icons::EXTERNAL_LINK,
            false,
            move |_, _, cx| rox_core::desktop::open_url(cx, "settings plugins: open guide", url),
        ))
}

/// Narrow the shared search to the plugin's source alone and raise the
/// workspace, where every panel following that search shows what it has.
fn show_in_library(state: &AppState, source: &str, workspace: AnyWindowHandle, cx: &mut App) {
    let mut filter = FilterSet::default();
    filter.toggle(FilterField::Source, source);

    state.query.update(cx, |query, cx| {
        query.set(String::new(), cx);
        query.set_filter(filter, cx);
    });

    workspace
        .update(cx, |_, window, _| window.activate_window())
        .ok();
}

/// None leaves the stored value alone: a number field mid-edit ("1.") that
/// doesn't parse yet.
fn parse(kind: &Field, text: &str) -> Option<Value> {
    match kind {
        Field::Number { .. } if text.trim().is_empty() => Some(Value::Null),
        Field::Number { integer: true } => text.trim().parse::<i64>().ok().map(Value::from),
        Field::Number { integer: false } => text
            .trim()
            .parse::<f64>()
            .ok()
            .and_then(serde_json::Number::from_f64)
            .map(Value::Number),
        _ => Some(Value::String(text.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_contract_subset_draws_as_rows() {
        assert_eq!(
            field(&json!({ "type": "string" })),
            Field::Text { secret: false }
        );
        assert_eq!(
            field(&json!({ "type": "string", "format": "password" })),
            Field::Text { secret: true }
        );
        assert_eq!(
            field(&json!({ "type": "integer" })),
            Field::Number { integer: true }
        );
        assert_eq!(
            field(&json!({ "type": "number" })),
            Field::Number { integer: false }
        );
        assert_eq!(field(&json!({ "type": "boolean" })), Field::Toggle);
        assert_eq!(
            field(&json!({ "type": "string", "enum": ["a", "b"] })),
            Field::Choice(vec![json!("a"), json!("b")])
        );

        for other in [
            json!({ "type": "array" }),
            json!({ "type": "object" }),
            json!({}),
        ] {
            assert_eq!(field(&other), Field::Raw, "{other}");
        }
    }

    #[test]
    fn a_number_field_writes_only_what_parses() {
        let integer = Field::Number { integer: true };
        assert_eq!(parse(&integer, "42"), Some(json!(42)));
        assert_eq!(parse(&integer, "4.2"), None);
        assert_eq!(parse(&integer, " "), Some(Value::Null));

        let number = Field::Number { integer: false };
        assert_eq!(parse(&number, "0.5"), Some(json!(0.5)));
        assert_eq!(parse(&number, "x"), None);

        let text = Field::Text { secret: true };
        assert_eq!(parse(&text, " pw "), Some(json!(" pw ")));
    }

    fn folder(error: Option<&str>, programs: &[(&str, bool)]) -> Loaded {
        let manifest = rox_plugins::manifest::parse(
            r#"{ "id": "tones", "name": "Tones", "version": "1", "api": 1,
                 "entry": { "native": { "linux-x86_64": "a" } } }"#,
        )
        .unwrap();

        Loaded {
            id: "tones".into(),
            dir: "/plugins/tones".into(),
            origin: rox_plugins::Origin::Folder,
            kind: Kind::Plugin,
            manifest: Some(manifest),
            document: Value::Null,
            hash: "beef".into(),
            programs: programs
                .iter()
                .map(|(program, found)| (program.to_string(), *found))
                .collect(),
            error: error.map(str::to_string),
            icon: None,
            action_icons: Vec::new(),
        }
    }

    fn record(enabled: bool, hash: &str) -> PluginRecord {
        PluginRecord {
            id: "tones".into(),
            enabled,
            hash: hash.into(),
            ..Default::default()
        }
    }

    #[test]
    fn a_row_says_the_most_urgent_thing_first() {
        let ok = folder(None, &[]);
        let on = record(true, "beef");

        assert_eq!(standing(None, Some(&on), true, None), Standing::Missing);
        assert_eq!(
            standing(Some(&folder(Some("bad"), &[])), Some(&on), true, None),
            Standing::Failed("bad".into())
        );
        assert_eq!(
            standing(Some(&ok), Some(&record(false, "cafe")), false, None),
            Standing::Changed
        );
        assert_eq!(
            standing(
                Some(&ok),
                Some(&on),
                true,
                Some(Status::Stopped(STOPPED_AFTER_CRASHES.into()))
            ),
            Standing::Stopped(STOPPED_AFTER_CRASHES.into())
        );
        assert_eq!(
            standing(
                Some(&folder(None, &[("dl", false), ("ok", true)])),
                None,
                false,
                None
            ),
            Standing::Needs(vec!["dl".into()])
        );
        assert_eq!(standing(Some(&ok), Some(&on), true, None), Standing::On);
        assert_eq!(standing(Some(&ok), None, false, None), Standing::Off);
    }

    #[test]
    fn a_folder_never_approved_reads_off_not_changed() {
        let ok = folder(None, &[]);

        assert_eq!(
            standing(Some(&ok), Some(&record(false, "")), false, None),
            Standing::Off
        );
    }

    #[test]
    fn a_plugin_row_names_its_tier() {
        use rox_plugins::sandbox::{Gaps, Tier, Unavailable};

        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let sandboxed = |network, folders| Tier::Sandboxed {
            network,
            hosts: Vec::new(),
            folders,
            picked: Vec::new(),
            interpreter: Vec::new(),
            gaps: Gaps::default(),
        };

        assert_eq!(
            plugin_tier_mark(&sandboxed(false, Vec::new())),
            rox_i18n::t!("settings-plugins-tier-sandboxed")
        );
        let what = rox_i18n::t!("settings-plugins-tier-network").to_string();
        assert_eq!(
            plugin_tier_mark(&sandboxed(true, Vec::new())),
            rox_i18n::t!("settings-plugins-tier-sandboxed-asks", what = what)
        );
        assert_eq!(
            plugin_tier_mark(&Tier::Unconfined),
            rox_i18n::t!("settings-plugins-tier-unconfined")
        );
        assert_eq!(
            plugin_tier_mark(&Tier::Permissions(Unavailable::Platform)),
            rox_i18n::t!("settings-plugins-tier-not-here")
        );

        let listed = Tier::Sandboxed {
            network: false,
            hosts: vec!["api.example.org".into(), "*.cdn.example.org".into()],
            folders: Vec::new(),
            picked: vec!["folder".into()],
            interpreter: Vec::new(),
            gaps: Gaps::default(),
        };
        assert_eq!(
            plugin_tier_mark(&listed),
            "Sandboxed, asks for 2 computers, a folder you choose"
        );
    }

    #[test]
    fn a_refusal_says_where_and_why() {
        use rox_plugins::hosts::{Class, Refusal, Why};

        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let words = |why| {
            refusal_words(&Refusal {
                target: "elsewhere.example.net:443".into(),
                why,
            })
        };

        assert_eq!(
            words(Why::Undeclared),
            "elsewhere.example.net:443: its manifest doesn't list it"
        );
        assert_eq!(
            words(Why::Resolves(Class::Private)),
            "elsewhere.example.net:443: it leads to a computer on your own network"
        );
        assert_eq!(
            words(Why::Unresolved("x".into())),
            "elsewhere.example.net:443: the name doesn't resolve"
        );
    }

    #[test]
    fn a_renderer_row_marks_only_a_tier_off_the_default() {
        use rox_plugins::sandbox::{Folder, Gaps, Tier, Unavailable};

        let sandboxed = |network, folders| Tier::Sandboxed {
            network,
            hosts: Vec::new(),
            folders,
            picked: Vec::new(),
            interpreter: Vec::new(),
            gaps: Gaps::default(),
        };

        // The line over the list says this much for every row.
        assert_eq!(tier_mark(&sandboxed(false, Vec::new())), None);
        assert_eq!(tier_mark(&Tier::Permissions(Unavailable::Platform)), None);

        assert_eq!(
            tier_mark(&Tier::Unconfined),
            Some(rox_i18n::t!("settings-plugins-tier-unconfined"))
        );

        // What it asks for is named, the network first, in the folders' order.
        let what = [
            rox_i18n::t!("settings-plugins-tier-network"),
            rox_i18n::t!("settings-plugins-tier-library"),
            rox_i18n::t!("settings-plugins-folder-pictures"),
        ]
        .join(", ");
        assert_eq!(
            tier_mark(&sandboxed(true, vec![Folder::Library, Folder::Pictures])),
            Some(rox_i18n::t!("settings-plugins-tier-asks", what = what))
        );
    }

    #[test]
    fn the_line_over_the_renderers_says_what_this_system_does() {
        use rox_plugins::sandbox::{Gaps, Support, Unavailable};

        let sandbox = |gaps| Support::Sandbox { abi: 6, gaps };
        assert_eq!(
            sandbox_line(&sandbox(Gaps::default())),
            rox_i18n::t!("settings-plugins-renderers-sandboxed")
        );
        assert_eq!(
            sandbox_line(&sandbox(Gaps {
                signals: true,
                truncate: false,
                hosts: false,
            })),
            rox_i18n::t!("settings-plugins-renderers-sandboxed-gaps")
        );
        assert_eq!(
            sandbox_line(&Support::Unavailable(Unavailable::NoLandlock)),
            rox_i18n::t!("settings-plugins-renderers-unsandboxed-kernel")
        );

        // A failed apply names its reason.
        let failed = sandbox_line(&Support::Unavailable(Unavailable::Failed("EPERM".into())));
        assert!(failed.contains("EPERM"), "{failed}");
    }
}
