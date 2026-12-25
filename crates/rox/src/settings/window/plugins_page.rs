use std::collections::{HashMap, HashSet};

use gpui::Focusable as _;
use gpui_component::tooltip::Tooltip;
use rox_library::members::{self, InLibrary};
use rox_library::projection::{FilterField, FilterSet};
use rox_panel_api::toast::Toast;
use rox_plugins::host::STOPPED_AFTER_CRASHES;
use rox_plugins::{Kind, LoadError, Loaded, Origin, Status, package, shown};
use rox_services::plugins as host;
use serde_json::Value;

use super::*;

pub(crate) use crate::enable_card::EnableCard;

const PLUGIN_ACTION_W: Pixels = px(150.);

const PLUGIN_ROW: &str = "plugin-row";

/// gpui sizes a tooltip to its text on one line, so a sentence runs off the window without a cap.
const TIP_MAX_W: Pixels = px(360.);

const TIP_MARGIN: Pixels = px(12.);

const GUIDE_URL: &str = concat!(
    rox_core::repo_url!("/blob/v"),
    env!("CARGO_PKG_VERSION"),
    "/README_PLUGINS.md"
);

#[derive(Default)]
pub(super) struct PluginsPage {
    generation: Option<u64>,
    pub(super) folders: Vec<Loaded>,
    collections: HashMap<String, Vec<(String, usize)>>,
    in_library: HashMap<String, InLibrary>,
    library_gen: Option<u64>,
    counts_read: LibraryRead,
    inputs: HashMap<(Kind, String, String), ConfigInput>,
    syncing: HashSet<String>,
    errors: HashMap<String, String>,
    trash_failed: HashMap<(Kind, String), String>,
    /// Typed but not yet saved, the newest value per field.
    config_typed: HashMap<(Kind, String, String), Value>,
    open: HashSet<String>,
}

fn stored_package(kind: Kind, id: &str) -> std::path::PathBuf {
    settings::package_dir(kind).join(format!("{id}.{}", kind.ext()))
}

pub(super) const PROGRAM_FOLDERS_KEY: &str = "settings-common-program-folders";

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

/// One input per page: an input drawn twice keeps only the last one's layout for clicks.
pub(super) struct ProgramFolders {
    pub(super) plugins: Entity<InputState>,
    pub(super) renderers: Entity<InputState>,
    pub(super) convert: Entity<InputState>,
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

    /// The three are one value, so the follow waits while any of them is typed into or focused.
    /// The twins catch up through their change events.
    pub(super) fn follow_file(&self, saved: &Settings, window: &mut Window, cx: &mut App) {
        let inputs = [&self.plugins, &self.renderers, &self.convert];
        let focused = inputs
            .iter()
            .any(|input| input.read(cx).focus_handle(cx).is_focused(window));
        let text = self.plugins.read(cx).value().to_string();
        if self.dirty || focused || text == saved.program_folders {
            return;
        }

        let value = saved.program_folders.clone();
        self.plugins
            .update(cx, |input, cx| input.set_value(value, window, cx));
    }

    pub(super) fn field(input: &Entity<InputState>) -> Input {
        Input::new(input).w(px(240.))
    }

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

                    for twin in &twins {
                        if twin.read(cx).value().as_ref() != text.as_str() {
                            twin.update(cx, |twin, cx| twin.set_value(text.clone(), window, cx));
                        }
                    }

                    rox_plugins::search::set_extra_dirs(settings::split_folders(&text));
                    this.program_folders.dirty |= text != Settings::load().program_folders;
                    this.ffmpeg_test = None;
                    cx.notify();
                }

                InputEvent::Blur | InputEvent::PressEnter { .. } => {
                    this.commit_program_folders(cx);
                    this.field_left(cx);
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

fn properties(folder: &Loaded) -> Vec<(String, Value)> {
    folder
        .manifest
        .as_ref()
        .and_then(|m| m.config_schema["properties"].as_object())
        .map(|props| props.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
        .unwrap_or_default()
}

fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn stored_config<'a>(
    saved: &'a Settings,
    (kind, plugin, key): &(Kind, String, String),
) -> Option<&'a Value> {
    let record = saved
        .accounts
        .plugins
        .iter()
        .find(|record| record.is(*kind, plugin))?;
    record.config.get(key)
}

#[derive(Debug, PartialEq)]
enum Standing {
    Missing,
    /// `None` when the folder holds nothing to say why, only no manifest.
    Failed(Option<LoadError>),
    Changed,
    SandboxChanged,
    Stopped(String),
    Needs(Vec<String>),
    Quit,
    Restarting,
    On,
    Off,
}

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
            let archive = path.clone();
            let installed = cx
                .background_executor()
                .spawn(async move {
                    let peek = package::peek(&archive)?;
                    host::install_file(&archive)?;

                    Ok::<_, LoadError>(shown::plain(&peek.manifest.name, shown::NAME_MAX, false))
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
                    Err(e) => Toast::new(panel::Tone::Bad, crate::documents::load_error_line(&e))
                        .title(rox_i18n::t!(
                            "settings-plugins-install-failed",
                            file = crate::documents::file_name(&path)
                        )),
                };
                toast.post(origin, cx);
            })
            .ok();
        }
    })
    .detach();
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
        return Standing::Failed(Some(error.clone()));
    }
    if folder.manifest.is_none() {
        return Standing::Failed(None);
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

        Tier::Permissions(_) => None,
    }
}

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

fn picked_words(written: &str) -> SharedString {
    use rox_plugins::sandbox::NotGranted;

    match rox_services::renderers::chosen_folder(written) {
        Ok(path) => {
            let path = path.display().to_string();

            // A resolved path on Windows carries the `\\?\` prefix, which the user never wrote.
            #[cfg(windows)]
            let path = match path.strip_prefix(r"\\?\") {
                Some(rest) if !rest.starts_with("UNC") => rest.to_string(),
                _ => path,
            };

            rox_i18n::t!("settings-plugins-picked-granted", path = path)
        }
        Err(NotGranted::Unset) => rox_i18n::t!("settings-plugins-picked-unset"),
        Err(NotGranted::NotAbsolute) => rox_i18n::t!("settings-plugins-picked-relative"),
        Err(NotGranted::NotAFolder) => rox_i18n::t!("settings-plugins-picked-missing"),
        Err(NotGranted::TooWide) => rox_i18n::t!("settings-plugins-picked-too-wide"),
    }
}

pub(super) fn sandbox_line(support: &rox_plugins::sandbox::Support) -> Option<SharedString> {
    use rox_plugins::sandbox::{Support, Unavailable};

    let line = match support {
        Support::Sandbox { .. } => return None,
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
        Support::Unavailable(Unavailable::NoPermissions) => {
            rox_i18n::t!("settings-plugins-renderers-unsandboxed-permissions-windows")
        }
        Support::Unavailable(Unavailable::NetworkDrive) => {
            rox_i18n::t!("settings-plugins-renderers-unsandboxed-network-drive-windows")
        }
    };

    Some(line)
}

impl Standing {
    /// `None` for On and Off, which the row's switch already shows.
    fn text(&self) -> Option<SharedString> {
        Some(match self {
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
            Standing::On | Standing::Off => return None,
        })
    }
}

pub(super) fn wrapped_tip(text: SharedString, window: &mut Window, cx: &mut App) -> gpui::AnyView {
    let room = window.viewport_size().width - TIP_MARGIN * 2.;
    let width = if room < TIP_MAX_W { room } else { TIP_MAX_W };

    // Capped on its own block: a cap on the tooltip's text row clips instead of wrapping.
    Tooltip::element(move |_, _| div().max_w(width).child(text.clone())).build(window, cx)
}

/// Only a folder that runs has a card, and a refused copy is never the one that would run.
fn shows_card(folder: Option<&Loaded>, refused: bool) -> bool {
    !refused && folder.is_some_and(Loaded::runs)
}

pub(super) fn is_renderer(folder: &Loaded) -> bool {
    folder.kind == Kind::Renderer
}

impl SettingsWindow {
    fn set_plugins_enabled(&mut self, on: bool, cx: &mut Context<Self>) {
        self.plugins_enabled = on;
        Settings::update(move |s| s.plugins_enabled = on);
        settings::set_plugins_enabled(on, cx);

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

    pub(super) fn sync_plugins(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.plugin_page.generation != Some(host::generation()) {
            self.refresh_plugins(cx);
        }

        if self.page == Page::Renderers {
            host::watch_folder(cx);
        }

        if !self.plugins_enabled {
            return;
        }

        let stale = self.plugin_page.library_gen != Some(self.library.read(cx).projection_gen());
        if stale && self.shows(Page::Plugins, cx) {
            self.read_plugin_counts(cx);
        }

        self.ensure_config_inputs(window, cx);
    }

    fn refresh_plugins(&mut self, cx: &mut Context<Self>) {
        self.plugin_page.generation = Some(host::generation());

        let records = Settings::load().accounts.plugins;
        self.plugins = subsonic::read_plugins(&records, &self.plugins);
        self.plugin_page.folders = host::loaded();
        self.plugin_page.library_gen = None;
        self.source_stats_owed = true;
        self.read_source_stats_if_shown(cx);
    }

    /// Refused while the library opens. Its landing moves the projection on, which owes this again.
    fn read_plugin_counts(&mut self, cx: &mut Context<Self>) {
        let library = self.library.clone();
        self.plugin_page.library_gen = Some(library.read(cx).projection_gen());

        let ids: Vec<String> = self
            .plugins
            .iter()
            .filter(|(r, _)| r.kind == Kind::Plugin)
            .map(|(r, _)| r.id.clone())
            .collect();
        self.plugin_page.counts_read.read(
            &library,
            "settings plugins",
            cx,
            |this| &mut this.plugin_page.counts_read,
            move |conn| {
                let mut collections = HashMap::new();
                let mut in_library = HashMap::new();
                for id in ids {
                    let source = format!("plugin:{id}");
                    collections.insert(id.clone(), members::collections(conn, &source)?);
                    in_library.insert(id, members::in_library(conn, &source)?);
                }

                Ok((collections, in_library))
            },
            |this, (collections, in_library), _| {
                this.plugin_page.collections = collections;
                this.plugin_page.in_library = in_library;
            },
        );
    }

    fn record(&self, kind: Kind, id: &str) -> Option<&PluginRecord> {
        self.plugins
            .iter()
            .map(|(record, _)| record)
            .find(|record| record.is(kind, id))
    }

    fn ensure_config_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut wanted = Vec::new();
        for folder in &self.plugin_page.folders {
            let Some(record) = self.record(folder.kind, &folder.id).filter(|r| r.enabled) else {
                continue;
            };

            for (key, schema) in properties(folder) {
                let id = (folder.kind, folder.id.clone(), key.clone());
                if self.plugin_page.inputs.contains_key(&id) {
                    continue;
                }

                let kind = field(&schema);
                if matches!(kind, Field::Text { .. } | Field::Number { .. }) {
                    wanted.push((id, kind, plain(&record.config[key.as_str()])));
                }
            }
        }

        for ((package, id, key), kind, value) in wanted {
            let secret = matches!(kind, Field::Text { secret: true });
            let input = cx.new(|cx| {
                InputState::new(window, cx)
                    .masked(secret)
                    .default_value(value)
            });

            let (plugin, name) = (id.clone(), key.clone());
            let _changes =
                cx.subscribe(
                    &input,
                    move |this, input, event: &InputEvent, cx| match event {
                        InputEvent::Change => {
                            let text = input.read(cx).value().to_string();
                            let Some(value) = parse(&kind, &text) else {
                                return;
                            };

                            // A follow from the file lands the stored value, which isn't typed.
                            let id = (package, plugin.clone(), name.clone());
                            if stored_config(&Settings::load(), &id) == Some(&value) {
                                this.plugin_page.config_typed.remove(&id);
                            } else {
                                this.plugin_page.config_typed.insert(id, value);
                            }
                        }

                        InputEvent::Blur | InputEvent::PressEnter { .. } => {
                            this.commit_plugin_config(cx);
                            this.field_left(cx);
                        }

                        _ => {}
                    },
                );

            self.plugin_page
                .inputs
                .insert((package, id, key), ConfigInput { input, _changes });
        }
    }

    /// Fields not typed into since their last save take the stored config. The focused one waits
    /// for focus to leave it.
    pub(super) fn follow_plugin_config(
        &mut self,
        saved: &Settings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for (id, config) in &self.plugin_page.inputs {
            if self.plugin_page.config_typed.contains_key(id) {
                continue;
            }

            let Some(stored) = stored_config(saved, id) else {
                continue;
            };
            let value = plain(stored);
            let state = config.input.read(cx);
            if state.value().as_ref() == value || state.focus_handle(cx).is_focused(window) {
                continue;
            }

            config
                .input
                .update(cx, |input, cx| input.set_value(value, window, cx));
        }
    }

    pub(super) fn commit_program_folders(&mut self, cx: &mut App) {
        if !std::mem::take(&mut self.program_folders.dirty) {
            return;
        }

        let text = self.program_folders.plugins.read(cx).value().to_string();
        Settings::update(move |s| s.program_folders = text);
        host::rescan(cx);
    }

    pub(super) fn commit_plugin_config(&mut self, cx: &mut App) {
        let typed = std::mem::take(&mut self.plugin_page.config_typed);
        if typed.is_empty() {
            return;
        }

        for ((package, plugin, name), value) in typed {
            host::set_config(package, &plugin, &name, value);
        }
        host::apply(cx);
    }

    pub(super) fn switch_plugin(&mut self, kind: Kind, id: &str, on: bool, cx: &mut Context<Self>) {
        if !on {
            host::set_enabled(kind, id, false, cx);
            self.refresh_plugins(cx);
            cx.notify();
            return;
        }

        let Some(folder) = self
            .plugin_page
            .folders
            .iter()
            .find(|folder| folder.is(kind, id) && folder.runs())
            .cloned()
        else {
            return;
        };

        // Switching back on without a card only for the very folder this kind approved.
        let approved = settings::plugin_approved(kind, id, &folder.hash)
            && rox_services::renderers::sandbox_approved(&folder, self.record(kind, id));
        if approved {
            host::approve(&folder, cx);
            self.plugin_page.open.insert(kind.name(id));
            self.refresh_plugins(cx);
            if kind == Kind::Renderer {
                self.offer_backdrop_signals(id);
            }
        } else if let Some(card) = EnableCard::of(folder, self.record(kind, id)) {
            self.pending = Some(Pending::EnablePlugin(Box::new(card)));
        }

        cx.notify();
    }

    /// Opens the enable card to read. Nothing on it writes an approval.
    fn show_plugin_card(&mut self, kind: Kind, id: &str, cx: &mut Context<Self>) {
        let folder = self
            .plugin_page
            .folders
            .iter()
            .find(|folder| folder.is(kind, id) && folder.runs())
            .cloned();
        let Some(card) = folder.and_then(|folder| EnableCard::of(folder, self.record(kind, id)))
        else {
            return;
        };

        self.pending = Some(Pending::ShowPlugin(Box::new(card)));
        cx.notify();
    }

    /// Writes an approval: only the enable card's Switch On may call this.
    pub(super) fn confirm_enable_plugin(&mut self, card: Box<EnableCard>, cx: &mut Context<Self>) {
        let (kind, id) = (card.folder().kind, card.folder().id.clone());
        card.accept(cx);
        self.plugin_page.open.insert(kind.name(&id));
        self.refresh_plugins(cx);
        if kind == Kind::Renderer {
            self.offer_backdrop_signals(&id);
        }
        cx.notify();
    }

    /// Switching a renderer on offers its signals here only when it draws the backdrop. A panel
    /// or a canvas offers them where it's added.
    fn offer_backdrop_signals(&mut self, id: &str) {
        let backdrop = crate::backdrop_renderer::config();
        if backdrop.enabled && backdrop.renderer() == Some(id) {
            self.offer_renderer_signals(id);
        }
    }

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

    pub(super) fn remove_plugin(&mut self, kind: Kind, id: String, cx: &mut Context<Self>) {
        // A package that stays installed keeps its Add-ons record, so its updates still show.
        if !self.plugin_folder_present(kind, &id) {
            crate::addons::forget(&stored_package(kind, &id), cx);
        }

        let removing = host::remove(kind, &id, cx);
        self.forget_plugin_inputs(kind, &id);
        self.refresh_plugins(cx);

        cx.spawn(async move |this, cx| {
            if let Err(e) = removing.await {
                log::warn!("{}: removing its rows failed: {e}", kind.name(&id));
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

    pub(super) fn uninstall_plugin(&mut self, kind: Kind, id: String, cx: &mut Context<Self>) {
        self.plugin_page.trash_failed.remove(&(kind, id.clone()));

        let uninstalling = host::uninstall(kind, &id, crate::duplicates::to_trash, cx);
        self.refresh_plugins(cx);

        cx.spawn(async move |this, cx| {
            let outcome = uninstalling.await;

            this.update(cx, |this, cx| {
                match outcome {
                    Ok(()) => {
                        crate::addons::forget(&stored_package(kind, &id), cx);
                        this.forget_plugin_inputs(kind, &id);
                    }

                    Err(e) => {
                        this.plugin_page.trash_failed.insert((kind, id), e);
                    }
                }

                this.refresh_plugins(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();

        cx.notify();
    }

    fn forget_plugin_inputs(&mut self, kind: Kind, id: &str) {
        self.plugin_page
            .inputs
            .retain(|(held, plugin, _), _| !(*held == kind && plugin == id));
        self.plugin_page.open.remove(&kind.name(id));
        self.plugin_page
            .trash_failed
            .remove(&(kind, id.to_string()));
    }

    pub(super) fn plugin_folder_present(&self, kind: Kind, id: &str) -> bool {
        self.plugin_page
            .folders
            .iter()
            .any(|folder| folder.is(kind, id))
    }

    fn pack_plugin(&mut self, kind: Kind, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let home = dirs::home_dir().unwrap_or_default();
        let file = format!("{id}.{}", kind.ext());
        let rx = rox_core::desktop::prompt_for_new_path(
            cx,
            "settings plugins: pack",
            &home,
            Some(file.as_str()),
        );

        let origin = window.window_handle();
        let name = self.plugin_name(kind, id);
        let id = id.to_string();

        cx.spawn(async move |_, cx| {
            let Ok(Ok(Some(path))) = rx.await else {
                return;
            };

            let out = path.clone();
            let packed = cx
                .background_executor()
                .spawn(async move { host::pack(kind, &id, &out) })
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

    pub(super) fn plugin_name(&self, kind: Kind, id: &str) -> String {
        let manifest_name = self
            .plugin_page
            .folders
            .iter()
            .find(|folder| folder.is(kind, id))
            .and_then(|folder| folder.manifest.as_ref())
            .map(|manifest| manifest.name.clone());

        manifest_name
            .or_else(|| {
                self.record(kind, id)
                    .map(|record| shown::plain(&record.label, shown::NAME_MAX, false))
                    .filter(|label| !label.is_empty())
            })
            .unwrap_or_else(|| id.to_string())
    }

    fn toggle_plugin_open(&mut self, kind: Kind, id: &str, cx: &mut Context<Self>) {
        if !self.plugin_page.open.remove(&kind.name(id)) {
            self.plugin_page.open.insert(kind.name(id));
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

                // The page reads its counts again on its next frame.
                this.plugin_page.library_gen = None;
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

        PageBody::new().section(Section::bare(q, |rows| {
            rows.custom(&keywords, || controls.into_any_element())
                .keyed(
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
        }))
    }

    pub(super) fn package_rows(
        &self,
        renderers: bool,
        cx: &mut Context<Self>,
    ) -> (Vec<AnyElement>, Vec<&str>) {
        let kind = match renderers {
            true => Kind::Renderer,
            false => Kind::Plugin,
        };

        let mut seen: HashMap<(Kind, &str), usize> = HashMap::new();
        let mut rows: Vec<AnyElement> = Vec::new();
        for folder in &self.plugin_page.folders {
            let before = seen.entry((folder.kind, folder.id.as_str())).or_default();
            let refused = (*before > 0).then_some((folder, *before));
            *before += 1;

            if folder.kind == kind {
                rows.push(
                    self.plugin_row(kind, &folder.id, refused, cx)
                        .into_any_element(),
                );
            }
        }

        let missing: Vec<&str> = self
            .plugins
            .iter()
            .map(|(record, _)| record)
            .filter(|record| record.kind == kind)
            .filter(|record| {
                !self
                    .plugin_page
                    .folders
                    .iter()
                    .any(|f| f.is(kind, &record.id))
            })
            .map(|record| record.id.as_str())
            .collect();
        for id in &missing {
            rows.push(self.plugin_row(kind, id, None, cx).into_any_element());
        }

        (rows, missing)
    }

    fn plugin_row(
        &self,
        kind: Kind,
        id: &str,
        refused: Option<(&Loaded, usize)>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (folder, record, key) = match refused {
            Some((folder, before)) => (Some(folder), None, format!("{id}:refused-{before}")),
            None => (
                self.plugin_page.folders.iter().find(|f| f.is(kind, id)),
                self.record(kind, id),
                id.to_string(),
            ),
        };
        let files_approved = folder.is_some_and(|f| settings::plugin_approved(kind, id, &f.hash));
        let sandbox_holds =
            folder.is_none_or(|f| rox_services::renderers::sandbox_approved(f, record));
        let standing = match standing(
            folder,
            record,
            files_approved && sandbox_holds,
            match kind {
                Kind::Plugin => host::status(id),
                Kind::Renderer => None,
            },
        ) {
            Standing::Changed if files_approved => Standing::SandboxChanged,
            standing => standing,
        };
        let standing = match folder.filter(|folder| is_renderer(folder)) {
            Some(folder) => renderer_standing(folder, standing),
            None => standing,
        };
        let on = record.is_some_and(|r| r.enabled) && folder.is_some_and(Loaded::runs);

        let renderer = kind == Kind::Renderer;
        let foldable = on && !renderer;
        let open = foldable && self.plugin_page.open.contains(&kind.name(id));

        let version = folder
            .and_then(|f| f.manifest.as_ref())
            .map(|m| m.version.clone())
            .unwrap_or_default();

        let tier = folder.and_then(
            |f| match f.manifest.as_ref()?.capabilities.renderer.as_ref() {
                Some(cap) => tier_mark(&rox_services::renderers::tier(f, cap)),
                None => rox_services::renderers::plugin_tier(f).map(|t| plugin_tier_mark(&t)),
            },
        );

        let fold = match foldable {
            _ if renderer => None,
            true => {
                let plugin = id.to_string();
                Some(
                    icon_button(
                        match open {
                            true => icons::CHEVRON_DOWN,
                            false => icons::CHEVRON_RIGHT,
                        },
                        false,
                        cx.listener(move |this, _, _, cx| {
                            this.toggle_plugin_open(kind, &plugin, cx)
                        }),
                    )
                    .keyed(SharedString::from(format!("plugin-fold-{id}")))
                    .into_any_element(),
                )
            }
            false => Some(
                div()
                    .flex_none()
                    .w(px(14.) + tokens::SPACE_XS * 2.)
                    .into_any_element(),
            ),
        };

        let subtitle: Vec<SharedString> = (!version.is_empty())
            .then(|| version.into())
            .into_iter()
            .chain(tier)
            .chain(standing.text())
            .collect();

        let label: SharedString = match refused {
            Some((folder, _)) => crate::documents::file_name(&folder.dir).into(),
            None => self.plugin_name(kind, id).into(),
        };
        let label = match shows_card(folder, refused.is_some()) {
            true => {
                let plugin = id.to_string();
                settings_ui::card_name(
                    SharedString::from(format!("plugin-card-{id}")),
                    PLUGIN_ROW,
                    label,
                    rox_i18n::t!("settings-common-show-card"),
                    cx.listener(move |this, _, _, cx| this.show_plugin_card(kind, &plugin, cx)),
                )
                .into_any_element()
            }
            false => div().truncate().child(label).into_any_element(),
        };

        let title = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(label)
            .when(!subtitle.is_empty(), |d| {
                d.child(
                    div()
                        .min_w_0()
                        .flex()
                        .flex_row()
                        .gap(tokens::SPACE_SM)
                        .overflow_hidden()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .children(
                            subtitle
                                .into_iter()
                                .map(|part| div().flex_none().child(part)),
                        ),
                )
            });

        let name = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .children(fold)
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
            .child(title);

        let remove_tip = match (renderer, folder.is_some()) {
            (false, true) => Some("settings-plugins-remove-tip"),
            (false, false) => Some("settings-plugins-remove-missing-tip"),
            (true, false) => Some("settings-plugins-remove-renderer-missing-tip"),
            (true, true) => None,
        };
        let remove = record.zip(remove_tip).map(|(_, tip)| {
            let plugin = id.to_string();
            div()
                .id(SharedString::from(format!("plugin-remove-{id}")))
                .child(
                    icon_button(
                        icons::CLOSE,
                        false,
                        cx.listener(move |this, _, _, cx| {
                            this.pending = Some(Pending::RemovePlugin(kind, plugin.clone()));
                            cx.notify();
                        }),
                    )
                    .keyed(SharedString::from(format!("plugin-remove-button-{id}"))),
                )
                .tooltip(move |window, cx| wrapped_tip(rox_i18n::t!(tip), window, cx))
        });

        let uninstall = folder.filter(|_| refused.is_none()).map(|folder| {
            let plugin = id.to_string();
            let package = matches!(folder.origin, Origin::Package(_));
            div()
                .id(SharedString::from(format!("plugin-uninstall-{id}")))
                .child(
                    icon_button(
                        icons::TRASH,
                        false,
                        cx.listener(move |this, _, _, cx| {
                            let data = settings::plugin_data_dir(&plugin);
                            this.pending = Some(Pending::UninstallPlugin {
                                kind,
                                id: plugin.clone(),
                                package,
                                data: (kind == Kind::Plugin && data.is_dir()).then_some(data),
                            });
                            cx.notify();
                        }),
                    )
                    .keyed(SharedString::from(format!("plugin-uninstall-button-{id}"))),
                )
                .tooltip(|window, cx| {
                    wrapped_tip(rox_i18n::t!("settings-plugins-uninstall-tip"), window, cx)
                })
        });

        let is_folder = folder.is_some_and(|f| f.origin == Origin::Folder);
        let developing = host::developing(kind, id);

        let pack = (on && is_folder && developing).then(|| {
            let plugin = id.to_string();
            div()
                .id(SharedString::from(format!("plugin-pack-{id}")))
                .child(
                    icon_button(
                        icons::UPLOAD,
                        false,
                        cx.listener(move |this, _, window, cx| {
                            this.pack_plugin(kind, &plugin, window, cx)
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
                            host::set_developing(kind, &plugin, !developing);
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
                        move |this: &mut Self, on, cx| this.switch_plugin(kind, &id, on, cx),
                        cx,
                    )
                    .into_any_element(),
                )
            }
            Some(_) => Some(panel::toggle_locked(false).into_any_element()),
            None => None,
        };

        let line = div()
            .group(PLUGIN_ROW)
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
                    .children(uninstall)
                    .children(switch),
            );

        let failure = match &standing {
            Standing::Failed(Some(error)) => {
                Some(crate::documents::load_error_line(error).to_string())
            }
            _ => None,
        };

        let said = match &standing {
            Standing::Quit | Standing::Restarting if kind == Kind::Renderer => {
                Some(rox_services::renderers::last_words(id)).filter(|said| !said.is_empty())
            }
            _ => None,
        };

        let sync_error = match (refused, kind) {
            (None, Kind::Plugin) => self.plugin_page.errors.get(id).cloned(),
            _ => None,
        };

        let trash_failed = refused
            .is_none()
            .then(|| {
                self.plugin_page
                    .trash_failed
                    .get(&(kind, id.to_string()))
                    .cloned()
            })
            .flatten();

        let turned_away = match (refused, kind) {
            (None, Kind::Plugin) => host::refused(id),
            _ => Vec::new(),
        };
        let turned_away = (!turned_away.is_empty()).then(|| {
            panel::banner(
                panel::Tone::Warn,
                rox_i18n::t!("settings-plugins-refused-title"),
                turned_away.iter().rev().map(refusal_words).collect(),
            )
        });

        let left_out = folder
            .filter(|_| refused.is_none())
            .and_then(|folder| folder.manifest.as_ref())
            .map(|manifest| &manifest.translated.left_out)
            .filter(|reasons| !reasons.is_empty())
            .map(|reasons| {
                panel::banner(
                    panel::Tone::Warn,
                    rox_i18n::t!("settings-plugins-untranslated-title"),
                    reasons.iter().map(|why| why.clone().into()).collect(),
                )
            });

        let below = open
            || failure.is_some()
            || left_out.is_some()
            || sync_error.is_some()
            || trash_failed.is_some()
            || said.is_some()
            || turned_away.is_some();

        div()
            .id(SharedString::from(format!("plugin-{key}")))
            .flex()
            .flex_col()
            .gap(tokens::SPACE_XS)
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
            .when_some(trash_failed, |d, error| {
                d.child(panel::banner(
                    panel::Tone::Bad,
                    rox_i18n::t!("settings-plugins-uninstall-failed"),
                    vec![error.into()],
                ))
            })
            .children(left_out)
            .children(turned_away)
            .when(open, |d| {
                d.children(folder.map(|folder| self.plugin_details(folder, cx)))
            })
    }

    fn plugin_details(&self, folder: &Loaded, cx: &mut Context<Self>) -> Div {
        let (kind, id) = (folder.kind, folder.id.clone());
        let record = self.record(kind, &id);
        let config = record.map(|r| r.config.clone()).unwrap_or(Value::Null);

        let manifest = folder.manifest.as_ref();
        let cap = manifest.and_then(|m| m.capabilities.source.as_ref());
        let providers = manifest
            .map(|m| m.capabilities.providers)
            .unwrap_or_default();

        let mut body = div().flex().flex_col().gap(tokens::SPACE_SM);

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

        let picked: Vec<String> = match rox_services::renderers::plugin_tier(folder) {
            Some(rox_plugins::sandbox::Tier::Sandboxed { picked, .. }) => picked,
            _ => Vec::new(),
        };

        let locale = rox_i18n::locale();
        let translated = manifest.map(|m| &m.translated.config);

        for (key, mut schema) in properties(folder) {
            if let Some(texts) = translated.and_then(|config| config.get(&key)) {
                texts.apply(&mut schema, locale);
            }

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

            let control = self.config_control(kind, &id, &key, &schema, current, cx);
            body = body.child(row(&format!("config-{key}")).child(panel::setting_row(
                title,
                description,
                control,
            )));
        }

        if cap.is_none() {
            return body;
        }

        body.child(self.library_block(&id))
            .child(self.synced_block(&id, record, cx))
    }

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
        kind: Kind,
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
                    .get(&(kind, id.to_string(), key.to_string()))
                {
                    Some(field) => Input::new(&field.input).w(px(240.)).into_any_element(),
                    None => div().into_any_element(),
                }
            }

            Field::Toggle => {
                let (plugin, name) = (id.to_string(), key.to_string());
                panel::toggle(
                    current.as_bool().unwrap_or(false),
                    move |this: &mut Self, on, cx| {
                        host::set_config(kind, &plugin, &name, Value::Bool(on));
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
                                    host::set_config(kind, &plugin, &name, value.clone());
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

pub(super) fn package_controls(kind: Kind, guide: SharedString, url: &'static str) -> Div {
    let dir = settings::package_dir(kind);
    let key = kind.folder();

    div()
        .flex()
        .flex_row()
        .flex_wrap()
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
    fn on_and_off_are_left_to_the_switch() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);

        assert_eq!(Standing::On.text(), None);
        assert_eq!(Standing::Off.text(), None);
        assert_eq!(
            Standing::Missing.text(),
            Some(rox_i18n::t!("settings-plugins-standing-missing"))
        );
        assert_eq!(
            Standing::Quit.text(),
            Some(rox_i18n::t!("settings-plugins-standing-quit"))
        );
    }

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

    fn folder(error: Option<LoadError>, programs: &[(&str, bool)]) -> Loaded {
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
            error,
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
            standing(
                Some(&folder(Some(LoadError::FolderSymlink), &[])),
                Some(&on),
                true,
                None
            ),
            Standing::Failed(Some(LoadError::FolderSymlink))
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
    fn only_a_row_that_runs_opens_a_card_from_its_name() {
        let ok = folder(None, &[]);
        assert!(shows_card(Some(&ok), false));

        assert!(!shows_card(Some(&ok), true), "a refused copy");
        assert!(!shows_card(None, false), "a record with no folder");
        assert!(
            !shows_card(Some(&folder(Some(LoadError::FolderSymlink), &[])), false),
            "a folder that failed to load"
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
            "Sandboxed, asks for 2 addresses, a folder you choose"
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

        assert_eq!(tier_mark(&sandboxed(false, Vec::new())), None);
        assert_eq!(tier_mark(&Tier::Permissions(Unavailable::Platform)), None);

        assert_eq!(
            tier_mark(&Tier::Unconfined),
            Some(rox_i18n::t!("settings-plugins-tier-unconfined"))
        );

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
        assert_eq!(sandbox_line(&sandbox(Gaps::default())), None);
        assert_eq!(
            sandbox_line(&sandbox(Gaps {
                signals: true,
                ..Gaps::default()
            })),
            None
        );
        assert_eq!(
            sandbox_line(&Support::Unavailable(Unavailable::NoLandlock)),
            Some(rox_i18n::t!(
                "settings-plugins-renderers-unsandboxed-kernel"
            ))
        );

        let failed = sandbox_line(&Support::Unavailable(Unavailable::Failed("EPERM".into())))
            .unwrap_or_default();
        assert!(failed.contains("EPERM"), "{failed}");
    }
}
