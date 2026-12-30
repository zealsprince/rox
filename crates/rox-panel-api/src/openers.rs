//! A call before install logs and does nothing, as in a windowless unit test. Never panic.

use std::sync::{Arc, OnceLock};

use gpui::{
    AnyWeakEntity, AnyWindowHandle, App, Div, Entity, EntityId, SharedString, WeakEntity, Window,
    div,
};
use gpui_component::menu::PopupMenu;
use rox_core::settings::PanelPreset;
use rox_core::settings::panel_presets::PresetEntry;
use rox_dock::{PanelState, PanelView, TabPanel};
use rox_library::cue::TrackKey;
use rox_library::lyrics::Subject;
use rox_library::playlist_folders::Item;
use rox_panel_kit::PickRow;
use rox_services::backdrop::NowPlayingArt;
use rox_services::catalog::Library;
use rox_services::lyrics::LyricsTarget;
use rox_services::plugins::Target;

use crate::grouping_adds::Ask;
use crate::panel::AppState;
use crate::panel::shader::edit::ShaderEditTarget;
use crate::pin::Pin;
use crate::preset_browser::PresetHost;

pub type Rebuilt = Box<dyn FnOnce(Arc<dyn PanelView>, &mut App)>;

/// The panel, whether it's locked, and the tab group it sits in.
pub type ReplaceItem = fn(
    PopupMenu,
    Arc<dyn PanelView>,
    bool,
    Option<WeakEntity<TabPanel>>,
    &mut Window,
    &mut App,
) -> PopupMenu;

#[derive(Clone, Debug)]
pub struct PresetApply {
    pub state: PanelPreset,
    pub named: Option<PanelPreset>,
}

impl PresetApply {
    pub fn pick(preset: PanelPreset) -> Self {
        Self {
            named: Some(preset.clone()),
            state: preset,
        }
    }

    pub fn reset(state: PanelPreset, named: Option<PanelPreset>) -> Self {
        Self { state, named }
    }
}

pub struct Openers {
    pub tags_editor: fn(AppState, Vec<i64>, &mut App),
    pub tags_matcher: fn(Entity<Library>, Entity<NowPlayingArt>, TrackKey, &mut App),
    pub cover_editor: fn(AppState, Vec<i64>, &mut App),
    pub cover_matcher: fn(Entity<Library>, Entity<NowPlayingArt>, TrackKey, &mut App),
    pub rename_dialog: fn(AppState, Vec<i64>, &mut App),
    pub convert_dialog: fn(AppState, Vec<i64>, &mut App),
    pub trash_tracks: fn(AppState, Vec<i64>, &mut App),
    pub confirm: fn(Confirm, &mut App),
    pub grouping_ask: fn(Ask, &mut App),
    pub ffmpeg_setup: fn(&mut App),
    pub playlist_create: fn(AppState, Vec<i64>, &mut App),
    pub playlist_rename: fn(AppState, i64, String, &mut App),
    pub playlist_create_in: fn(AppState, Option<i64>, &mut App),
    pub playlist_folder_create: fn(AppState, Option<i64>, Option<Item>, &mut App),
    pub playlist_folder_rename: fn(AppState, i64, String, &mut App),
    pub bookmark_new: fn(AppState, TrackKey, f64, &mut App),
    pub bookmark_edit: fn(AppState, i64, &mut App),
    pub smart_playlist: fn(AppState, Option<i64>, Option<i64>, &mut App),
    pub eq_window: fn(&mut App),
    pub stats_window: fn(AppState, &mut App),
    pub health_window: fn(AppState, &mut App),
    pub station_directory: fn(AppState, &mut App),
    pub signals_window: fn(&mut App),
    pub shader_editor: fn(AppState, ShaderEditTarget, &mut App),
    pub milkdrop_picker: fn(Box<dyn PresetHost>, &mut App),
    pub console_notice: fn(SharedString) -> Div,
    pub lyrics_watch: fn(AnyWeakEntity, &mut App),
    pub lyrics_edit: fn(AppState, LyricsTarget, &mut App),
    /// The entity is the Lyrics panel asking, whose look the window's preview takes.
    pub lyrics_matcher: fn(AppState, LyricsTarget, AnyWeakEntity, &mut App),
    pub lyrics_saved: fn(&Subject, &Entity<Library>, &mut App),
    pub lyrics_preview: fn(&Subject, Option<&str>, &mut App),
    pub add_panel_submenu:
        fn(PopupMenu, EntityId, Option<WeakEntity<TabPanel>>, &mut Window, &mut App) -> PopupMenu,
    pub preset_sources: fn(&str) -> Vec<PresetEntry>,
    pub apply_panel_preset: fn(Arc<dyn PanelView>, PresetApply, AppState, Rebuilt, &mut App),
    pub host_items: fn(PopupMenu, EntityId, &mut Window, &mut App) -> PopupMenu,
    pub replace_item: ReplaceItem,
    pub hosted_by_composite: fn(EntityId, &App) -> bool,
    pub close_hosted: fn(EntityId, &mut Window, &mut App) -> bool,
    pub release_hosted: fn(EntityId, &mut Window, &mut App) -> bool,
    pub confirm_close_locked: fn(Arc<dyn PanelView>, WeakEntity<TabPanel>, &mut Window, &mut App),
    pub task_started: fn(&mut App),
    pub go_to_source: fn(AppState, String, Target, &mut Window, &mut App),
    pub open_source: fn(String, &mut App),
    pub dock_back_home: fn(Arc<dyn PanelView>, &mut App),
    pub panel_window_closed: fn(PanelState, &mut App),
    pub pin_item: fn(PopupMenu, Pin, &mut Window, &mut App) -> PopupMenu,
    pub quick_play: fn(String, &mut Window, &mut App),
    pub show_page: fn(AppState, Pin, &mut Window, &mut App),
    pub show_genre: fn(AppState, String, &mut Window, &mut App),
    pub power_search: fn(AppState, &str, &mut App),
    pub command_rows: fn() -> Arc<Vec<PickRow>>,
    pub command_label: fn(&str) -> Option<SharedString>,
    pub command_argument: fn(&str, AnyWindowHandle, &App) -> Option<CommandArgument>,
    pub run_command: fn(&str, &mut Window, &mut App) -> bool,
}

/// What a stored command's argument can be, for the settings row that picks it.
pub struct CommandArgument {
    pub label: SharedString,
    pub description: SharedString,
    /// Each argument with its name, an empty one first for none.
    pub options: Vec<(String, SharedString)>,
}

static OPENERS: OnceLock<Openers> = OnceLock::new();

pub struct Confirm {
    pub title: SharedString,
    pub body: SharedString,
    pub yes: SharedString,
    pub run: Box<dyn FnOnce(&mut App)>,
}

pub fn install(openers: Openers) {
    let _ = OPENERS.set(openers);
}

fn openers(what: &str) -> Option<&'static Openers> {
    match OPENERS.get() {
        Some(openers) => Some(openers),
        None => {
            log::warn!("{what} was called before the app installed its openers");
            None
        }
    }
}

pub fn confirm(ask: Confirm, cx: &mut App) {
    if let Some(openers) = openers("a delete confirm") {
        (openers.confirm)(ask, cx);
    }
}

pub fn trash_tracks(state: AppState, ids: Vec<i64>, cx: &mut App) {
    if let Some(openers) = openers("the trash confirm") {
        (openers.trash_tracks)(state, ids, cx);
    }
}

pub fn tags_editor(state: AppState, ids: Vec<i64>, cx: &mut App) {
    if let Some(openers) = openers("the tag editor") {
        (openers.tags_editor)(state, ids, cx);
    }
}

pub fn tags_matcher(
    library: Entity<Library>,
    now_art: Entity<NowPlayingArt>,
    key: TrackKey,
    cx: &mut App,
) {
    if let Some(openers) = openers("the metadata compare") {
        (openers.tags_matcher)(library, now_art, key, cx);
    }
}

pub fn cover_editor(state: AppState, ids: Vec<i64>, cx: &mut App) {
    if let Some(openers) = openers("the cover editor") {
        (openers.cover_editor)(state, ids, cx);
    }
}

/// The cover lookup for the album `key` is on. A pick is written straight into its files.
pub fn cover_matcher(
    library: Entity<Library>,
    now_art: Entity<NowPlayingArt>,
    key: TrackKey,
    cx: &mut App,
) {
    if let Some(openers) = openers("the cover lookup") {
        (openers.cover_matcher)(library, now_art, key, cx);
    }
}

pub fn rename_dialog(state: AppState, ids: Vec<i64>, cx: &mut App) {
    if let Some(openers) = openers("the rename dialog") {
        (openers.rename_dialog)(state, ids, cx);
    }
}

pub fn convert_dialog(state: AppState, ids: Vec<i64>, cx: &mut App) {
    if let Some(openers) = openers("the convert dialog") {
        (openers.convert_dialog)(state, ids, cx);
    }
}

pub fn ffmpeg_setup(cx: &mut App) {
    if let Some(openers) = openers("the FFmpeg setup window") {
        (openers.ffmpeg_setup)(cx);
    }
}

pub fn grouping_ask(ask: Ask, cx: &mut App) {
    if let Some(openers) = openers("the question about a grouping") {
        (openers.grouping_ask)(ask, cx);
    }
}

pub fn playlist_create(state: AppState, ids: Vec<i64>, cx: &mut App) {
    if let Some(openers) = openers("the new-playlist prompt") {
        (openers.playlist_create)(state, ids, cx);
    }
}

pub fn playlist_rename(state: AppState, id: i64, current: String, cx: &mut App) {
    if let Some(openers) = openers("the playlist rename prompt") {
        (openers.playlist_rename)(state, id, current, cx);
    }
}

/// The new-playlist prompt for an empty playlist in `folder`, or at the top level.
pub fn playlist_create_in(state: AppState, folder: Option<i64>, cx: &mut App) {
    if let Some(openers) = openers("the new-playlist prompt") {
        (openers.playlist_create_in)(state, folder, cx);
    }
}

/// The new-folder prompt. The folder goes in `parent`, and `item` moves into it once it's made.
pub fn playlist_folder_create(
    state: AppState,
    parent: Option<i64>,
    item: Option<Item>,
    cx: &mut App,
) {
    if let Some(openers) = openers("the new playlist folder prompt") {
        (openers.playlist_folder_create)(state, parent, item, cx);
    }
}

pub fn playlist_folder_rename(state: AppState, id: i64, current: String, cx: &mut App) {
    if let Some(openers) = openers("the playlist folder rename prompt") {
        (openers.playlist_folder_rename)(state, id, current, cx);
    }
}

pub fn bookmark_new(state: AppState, key: TrackKey, secs: f64, cx: &mut App) {
    if let Some(openers) = openers("the new-bookmark prompt") {
        (openers.bookmark_new)(state, key, secs, cx);
    }
}

pub fn bookmark_edit(state: AppState, id: i64, cx: &mut App) {
    if let Some(openers) = openers("the bookmark edit prompt") {
        (openers.bookmark_edit)(state, id, cx);
    }
}

/// The smart playlist editor, on playlist `id` or on a new one that goes in `folder`.
/// Opens Power Search with `query` in it.
pub fn power_search(state: AppState, query: &str, cx: &mut App) {
    if let Some(openers) = openers("the search window") {
        (openers.power_search)(state, query, cx);
    }
}

pub fn smart_playlist(state: AppState, id: Option<i64>, folder: Option<i64>, cx: &mut App) {
    if let Some(openers) = openers("the smart playlist editor") {
        (openers.smart_playlist)(state, id, folder, cx);
    }
}

/// Opens Search over the window, holding `query` when it isn't empty.
pub fn quick_play(query: String, window: &mut Window, cx: &mut App) {
    if let Some(openers) = openers("quick play") {
        (openers.quick_play)(query, window, cx);
    }
}

/// Shows one album or artist: as a tag in the workspace's filter where a Query box filters it, on
/// its page in Search elsewhere.
pub fn show_page(state: AppState, pin: Pin, window: &mut Window, cx: &mut App) {
    if let Some(openers) = openers("an album or artist") {
        (openers.show_page)(state, pin, window, cx);
    }
}

/// Shows the genre `name` on its page in Search.
pub fn show_genre(state: AppState, name: String, window: &mut Window, cx: &mut App) {
    if let Some(openers) = openers("a genre") {
        (openers.show_genre)(state, name, window, cx);
    }
}

/// The commands a click can run, a row for none first.
pub fn command_rows() -> Arc<Vec<PickRow>> {
    match openers("the command list") {
        Some(openers) => (openers.command_rows)(),
        None => Arc::default(),
    }
}

/// What a stored command does, or None when it can't run.
pub fn command_label(action: &str) -> Option<SharedString> {
    if action.is_empty() {
        return None;
    }

    (openers("a command's label")?.command_label)(action)
}

/// The argument a stored command takes. `own` is the window its panel draws in, whose views
/// a view command names.
pub fn command_argument(action: &str, own: AnyWindowHandle, cx: &App) -> Option<CommandArgument> {
    (openers("a command's argument")?.command_argument)(action, own, cx)
}

pub fn run_command(action: &str, window: &mut Window, cx: &mut App) -> bool {
    match openers("a command") {
        Some(openers) => (openers.run_command)(action, window, cx),
        None => false,
    }
}

pub fn eq_window(cx: &mut App) {
    if let Some(openers) = openers("the equalizer window") {
        (openers.eq_window)(cx);
    }
}

pub fn stats_window(state: AppState, cx: &mut App) {
    if let Some(openers) = openers("the stats window") {
        (openers.stats_window)(state, cx);
    }
}

pub fn health_window(state: AppState, cx: &mut App) {
    if let Some(openers) = openers("the health window") {
        (openers.health_window)(state, cx);
    }
}

pub fn station_directory(state: AppState, cx: &mut App) {
    if let Some(openers) = openers("the station directory") {
        (openers.station_directory)(state, cx);
    }
}

pub fn signals_window(cx: &mut App) {
    if let Some(openers) = openers("the signals window") {
        (openers.signals_window)(cx);
    }
}

pub fn milkdrop_picker(host: Box<dyn PresetHost>, cx: &mut App) {
    if let Some(openers) = openers("the preset picker") {
        (openers.milkdrop_picker)(host, cx);
    }
}

pub fn console_notice(message: impl Into<SharedString>) -> Div {
    match openers("the console notice") {
        Some(openers) => (openers.console_notice)(message.into()),
        None => div(),
    }
}

pub fn lyrics_watch(panel: AnyWeakEntity, cx: &mut App) {
    if let Some(openers) = openers("the lyrics watch") {
        (openers.lyrics_watch)(panel, cx);
    }
}

pub fn lyrics_edit(state: AppState, target: LyricsTarget, cx: &mut App) {
    if let Some(openers) = openers("the lyrics editor") {
        (openers.lyrics_edit)(state, target, cx);
    }
}

pub fn lyrics_matcher(state: AppState, target: LyricsTarget, from: AnyWeakEntity, cx: &mut App) {
    if let Some(openers) = openers("the lyrics search") {
        (openers.lyrics_matcher)(state, target, from, cx);
    }
}

pub fn shader_editor(state: AppState, target: ShaderEditTarget, cx: &mut App) {
    if let Some(openers) = openers("the shader editor") {
        (openers.shader_editor)(state, target, cx);
    }
}

pub fn lyrics_saved(subject: &Subject, library: &Entity<Library>, cx: &mut App) {
    if let Some(openers) = openers("the lyrics reload broadcast") {
        (openers.lyrics_saved)(subject, library, cx);
    }
}

pub fn lyrics_preview(subject: &Subject, text: Option<&str>, cx: &mut App) {
    if let Some(openers) = openers("the lyrics preview broadcast") {
        (openers.lyrics_preview)(subject, text, cx);
    }
}

pub fn add_panel_submenu(
    menu: PopupMenu,
    owner: EntityId,
    tab_panel: Option<WeakEntity<TabPanel>>,
    window: &mut Window,
    cx: &mut App,
) -> PopupMenu {
    match openers("the Add Panel flyout") {
        Some(openers) => (openers.add_panel_submenu)(menu, owner, tab_panel, window, cx),
        None => menu,
    }
}

pub fn host_items(
    menu: PopupMenu,
    child: EntityId,
    window: &mut Window,
    cx: &mut App,
) -> PopupMenu {
    match openers("the hosted panel's rows") {
        Some(openers) => (openers.host_items)(menu, child, window, cx),
        None => menu,
    }
}

pub fn replace_item(
    menu: PopupMenu,
    panel: Arc<dyn PanelView>,
    locked: bool,
    tab_panel: Option<WeakEntity<TabPanel>>,
    window: &mut Window,
    cx: &mut App,
) -> PopupMenu {
    match openers("the Replace flyout") {
        Some(openers) => (openers.replace_item)(menu, panel, locked, tab_panel, window, cx),
        None => menu,
    }
}

pub fn hosted_by_composite(child: EntityId, cx: &App) -> bool {
    match openers("the composite host check") {
        Some(openers) => (openers.hosted_by_composite)(child, cx),
        None => false,
    }
}

pub fn close_hosted(child: EntityId, window: &mut Window, cx: &mut App) -> bool {
    match openers("the hosted panel's close") {
        Some(openers) => (openers.close_hosted)(child, window, cx),
        None => false,
    }
}

pub fn release_hosted(child: EntityId, window: &mut Window, cx: &mut App) -> bool {
    match openers("the hosted panel's release") {
        Some(openers) => (openers.release_hosted)(child, window, cx),
        None => false,
    }
}

pub fn confirm_close_locked(
    panel: Arc<dyn PanelView>,
    tabs: WeakEntity<TabPanel>,
    window: &mut Window,
    cx: &mut App,
) {
    if let Some(openers) = openers("the pinned-panel close confirm") {
        (openers.confirm_close_locked)(panel, tabs, window, cx);
    }
}

pub fn task_started(cx: &mut App) {
    if let Some(openers) = openers("the tasks repaint") {
        (openers.task_started)(cx);
    }
}

pub fn go_to_source(
    state: AppState,
    source: String,
    target: Target,
    window: &mut Window,
    cx: &mut App,
) {
    if let Some(openers) = openers("Go to") {
        (openers.go_to_source)(state, source, target, window, cx);
    }
}

/// Shows a plugin source where the front window has it, else in a new External Sources panel. One
/// that can't answer opens the Plugins page.
pub fn open_source(source: String, cx: &mut App) {
    if let Some(openers) = openers("a plugin source") {
        (openers.open_source)(source, cx);
    }
}

pub fn dock_back_home(panel: Arc<dyn PanelView>, cx: &mut App) {
    if let Some(openers) = openers("Dock Back") {
        (openers.dock_back_home)(panel, cx);
    }
}

pub fn panel_window_closed(state: PanelState, cx: &mut App) {
    if let Some(openers) = openers("the closed panel list") {
        (openers.panel_window_closed)(state, cx);
    }
}

/// "Pin to Navigation" for `pin`, when the window holds a Navigation with a Pinned block.
pub fn pin_item(menu: PopupMenu, pin: Pin, window: &mut Window, cx: &mut App) -> PopupMenu {
    match openers("Pin to Navigation") {
        Some(openers) => (openers.pin_item)(menu, pin, window, cx),
        None => menu,
    }
}

pub fn preset_sources(kind: &str) -> Vec<PresetEntry> {
    match openers("the preset sources") {
        Some(openers) => (openers.preset_sources)(kind),
        None => Vec::new(),
    }
}

pub fn apply_panel_preset(
    panel: Arc<dyn PanelView>,
    apply: PresetApply,
    state: AppState,
    rebuilt: Rebuilt,
    cx: &mut App,
) {
    if let Some(openers) = openers("the preset apply") {
        (openers.apply_panel_preset)(panel, apply, state, rebuilt, cx);
    }
}
