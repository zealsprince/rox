use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, AnyWindowHandle, App, Bounds, Context, Div, ElementId, Entity, EntityId,
    FocusHandle, Global, Hsla, MouseButton, MouseDownEvent, PathPromptOptions, Pixels,
    ScrollHandle, SharedString, Stateful, Subscription, Task, WeakEntity, Window, WindowHandle,
    div, prelude::*, px, rems, size, svg,
};
use gpui_component::color_picker::{ColorPicker, ColorPickerEvent, ColorPickerState};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_component::scroll::Scrollbar;
use gpui_component::text::TextView;
use gpui_component::{Icon, Root, Sizable as _};

use crate::backdrop_visual::BackdropRotation;
use crate::embeddings;
use crate::integrations::{placement, tray};
use crate::lastfm::{import, plays_import};
use crate::pass_prompt;
use crate::replaygain_job;
use crate::startup::{updater, updates};
use crate::tempo_job;
use crate::workspace::{ApplyShaders, Workspace};
use rox_core::settings::declared::{self, Shard, Toggle};
use rox_core::settings::layouts::Preset;
use rox_core::settings::{
    self, AcousticSave, BORDER_MAX, ChromeSide, ChromeStyle, DEFAULT_PRESENCE_FIRST_LINE,
    DEFAULT_PRESENCE_HOVER, DEFAULT_PRESENCE_SECOND_LINE, DiscordStatusLine, Frame,
    GainModeSetting, LayoutSize, LyricsSave, MARGIN_MAX, NamedLayout, PADDING_MAX, PluginRecord,
    Providers, ROUNDING_MAX, RatingStyle, ReadAheadSetting, ReduceMotion, ReplayGainSave, Settings,
    ShuffleMode, Theme, ToastPlace, ToastSide, WorkspaceMeta, data_dir, settings_path,
};
use rox_design::assets::icons;
use rox_design::palette::{self, Palette, ROLES, Side, Sides};
use rox_design::tokens;
use rox_dock::{DockAreaState, DockEvent};
use rox_library::stations::{self, Refusal, Station};
use rox_library::store::{BpmCoverage, GainCoverage, Stats, Storage};
use rox_net::lastfm::{AuthPhase, has_builtin_keys};
use rox_net::providers;
use rox_net::sources::stream_probe::Probe;
use rox_panel_api::library_read::LibraryRead;
use rox_panel_api::library_wait::LibraryWait;
use rox_panel_api::panel::{self, AppState, PatternNote};
use rox_panel_api::panel_settings::{ShaderNameField, ShaderSource, source_note};
use rox_panel_api::query::search::{SearchBox, SearchEvent};
use rox_panel_api::signal_ui::{self, routes::RouteEditState};
use rox_panel_kit::ui::{
    self as settings_ui, PageBody, Query, Rows, SECTION_GAP, Section, Seg, SidesScrub,
    dialog_button, dialog_card, grid_columns, icon_button, kbd, kbd_line, page_width, sidebar,
    small_button,
};
use rox_panel_kit::{ScrubState, nav_width, text_width};
use rox_playback::continuation;
use rox_playback::engine;
use rox_playback::output;
use rox_playback::pace;
use rox_services::backdrop::{NowPlayingArt, WindowBackdrop};
use rox_services::capture;
use rox_services::catalog::{Library, LibraryEvent, LibraryJob};
use rox_services::discord_presence::DiscordPresence;
use rox_services::lastfm::Scrobbler;
use rox_services::librefm::LibreFm;
use rox_services::listenbrainz::{ListenBrainz, Status as ListenBrainzStatus};
use rox_services::player::Player;
use rox_services::thumbs::Thumbs;
use rox_viz::signal::Route;

mod analysis;
mod appearance_page;
pub(crate) use appearance_page::library_counts;
mod application_page;
mod asset_previews;
mod audio_page;
mod icon_editor;
mod integrations_page;
mod keymap_page;
mod layout_page;
mod library_page;
mod mcp_page;
mod ml_models_page;
mod playback_page;
mod plugins_page;
mod providers_page;
mod radio_page;
mod renderers_page;
mod saved_orders;
mod shader_page;
mod storage_page;
mod subsonic;
mod typed;
mod workspace_page;

use typed::{Typed, TypedFields};

use audio_page::output_mode;
use library_page::seed_root_stats;
use ml_models_page::ModelKind;
use rox_panel_kit::PlaceholderKey as _;
use storage_page::StorageInfo;

const TRACKS_COL_W: Pixels = px(56.);
const ALBUMS_COL_W: Pixels = px(56.);
const SIZE_COL_W: Pixels = px(72.);
const ACTION_COL_W: Pixels = px(48.);

/// Wider than the other windows' sidebars, for the section titles indented under a page.
const NAV_W: Pixels = px(220.);

const RG_POLL: Duration = Duration::from_millis(250);

struct OpenSettings(WindowHandle<Root>);

impl Global for OpenSettings {}

pub fn open(
    state: AppState,
    workspace: WeakEntity<Workspace>,
    workspace_window: AnyWindowHandle,
    dock: Entity<rox_dock::DockArea>,
    cx: &mut App,
) {
    if let Some(open) = cx.try_global::<OpenSettings>() {
        let handle = open.0;

        if handle
            .update(cx, |_, window, _| {
                window.activate_window();
                window.refresh();
            })
            .is_ok()
        {
            return;
        }
    }
    let min = settings_ui::MIN_SIZE;
    let (width, height) = Settings::load()
        .windows
        .settings
        .filter(|s| s.width >= f32::from(min.width) && s.height >= f32::from(min.height))
        .map(|s| (s.width, s.height))
        .unwrap_or((720., 520.));
    let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
    let handle = rox_panel_api::panel::open_child_window(
        cx,
        || rox_i18n::t!("settings-window-title"),
        bounds,
        Some(settings_ui::MIN_SIZE),
        move |window, cx| {
            cx.new(|cx| SettingsWindow::new(state, workspace, workspace_window, dock, window, cx))
        },
    );
    cx.set_global(OpenSettings(handle));
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Appearance,
    Application,
    Audio,
    Integrations,
    Keymap,
    Library,
    Mcp,
    Playback,
    Providers,
    Radio,
    Storage,
    Plugins,
    Renderers,
    Shader,
    Workspace,
    Layout,
}

impl Page {
    /// Whether the nav can unfold this page. The rest draw one untitled block.
    fn has_sections(self) -> bool {
        !matches!(self, Page::Mcp | Page::Plugins | Page::Renderers)
    }

    fn holds_custom_content(self) -> bool {
        matches!(
            self,
            Page::Plugins | Page::Renderers | Page::Shader | Page::Workspace | Page::Layout
        )
    }
}

const PAGES: &[(Page, &str, &str)] = &[
    (Page::Appearance, "settings-page-appearance", icons::PALETTE),
    (
        Page::Application,
        "settings-page-application",
        icons::SLIDERS,
    ),
    (Page::Audio, "settings-page-audio", icons::AUDIO_LINES),
    (
        Page::Integrations,
        "settings-page-integrations",
        icons::GLOBE,
    ),
    (Page::Keymap, "settings-page-keymap", icons::KEYBOARD),
    (Page::Library, "settings-page-library", icons::LIST_MUSIC),
    (Page::Mcp, "settings-page-mcp", icons::LINK),
    (Page::Playback, "settings-page-playback", icons::PLAY),
    (Page::Providers, "settings-page-providers", icons::DOWNLOAD),
    (Page::Radio, "settings-page-radio", icons::RADIO),
    (Page::Storage, "settings-page-storage", icons::DATABASE),
    (
        Page::Workspace,
        "settings-page-workspace",
        icons::APP_WINDOW,
    ),
    (
        Page::Layout,
        "settings-page-layout",
        icons::LAYOUT_DASHBOARD,
    ),
    (Page::Shader, "settings-page-shader", icons::BLEND),
    (Page::Plugins, "settings-page-plugins", icons::PLUG),
    (
        Page::Renderers,
        "settings-page-renderers",
        icons::MONITOR_PLAY,
    ),
];

/// Every page as its own name and its label's key: `audio`, `settings-page-audio`.
pub(crate) fn pages() -> impl Iterator<Item = (&'static str, &'static str)> {
    PAGES
        .iter()
        .filter_map(|&(_, label, _)| Some((label.strip_prefix("settings-page-")?, label)))
}

/// The pages the sidebar only has with AI features on.
pub(crate) const AI_PAGES: &[&str] = &["mcp"];

enum Pending {
    OverwritePreset(String),
    OverwriteWorkspace(String),
    ApplyWorkspace {
        card: crate::workspaces::ApplyCard,
        imported: bool,
    },
    ClearEmbeddings(String),
    ClearMeasuredBpm,
    ClearListens,
    RemoveSubsonic(u64),
    EnablePlugin(Box<plugins_page::EnableCard>),
    /// The enable card read again, with nothing to agree to.
    ShowPlugin(Box<plugins_page::EnableCard>),
    /// The apply card read again, with nothing to apply.
    ShowWorkspace(crate::workspaces::ApplyCard),
    AddSignals {
        id: String,
        name: String,
        words: Vec<String>,
    },
    RemovePlugin(rox_plugins::Kind, String),
    UninstallPlugin {
        kind: rox_plugins::Kind,
        id: String,
        package: bool,
        data: Option<PathBuf>,
    },
    RemoveFolder(PathBuf),
    SetIntakeAgain,
    RemoveStation {
        url: String,
        name: String,
    },
    DeleteWorkspace(String),
    ExportWorkspace(Box<crate::workspace_export::Form>),
    DeletePreset(String),
    DeletePanelPreset {
        scope: rox_core::settings::panel_presets::SaveScope,
        name: String,
    },
    RemoveAsset {
        id: String,
        file: String,
    },
    RemoveLanguage {
        file: String,
        name: String,
    },
    DeleteDictionary(&'static rox_romanize::dictionary::Dictionary),
    DeleteFfmpeg {
        size: u64,
    },
    DeleteModel(&'static rox_acoustic::models::Model),
    ApplyOrder {
        kind: rox_library::order::Kind,
        order: rox_library::order::Order,
        label: SharedString,
        reach: crate::workspace::Reach,
    },
    DeleteOrder {
        kind: rox_library::order::Kind,
        name: String,
        /// An order by hand, which the panels on it stop following.
        by_hand: bool,
    },
}

impl Pending {
    fn destructive(&self) -> bool {
        match self {
            Pending::OverwritePreset(_)
            | Pending::OverwriteWorkspace(_)
            | Pending::ClearEmbeddings(_)
            | Pending::ClearMeasuredBpm
            | Pending::ClearListens
            | Pending::RemoveSubsonic(_)
            | Pending::RemovePlugin(..)
            | Pending::UninstallPlugin { .. }
            | Pending::RemoveFolder(_)
            | Pending::SetIntakeAgain
            | Pending::RemoveStation { .. }
            | Pending::DeleteWorkspace(_)
            | Pending::DeletePreset(_)
            | Pending::DeletePanelPreset { .. }
            | Pending::RemoveAsset { .. }
            | Pending::RemoveLanguage { .. }
            | Pending::DeleteDictionary(_)
            | Pending::DeleteFfmpeg { .. }
            | Pending::DeleteModel(_)
            | Pending::ApplyOrder { .. }
            | Pending::DeleteOrder { .. } => true,

            Pending::EnablePlugin(card) => card.cautious(),

            Pending::ApplyWorkspace { .. }
            | Pending::ShowPlugin(_)
            | Pending::ShowWorkspace(_)
            | Pending::AddSignals { .. }
            | Pending::ExportWorkspace(_) => false,
        }
    }
}

struct SettingsWindow {
    page: Page,
    /// The section last picked in the nav. `None` lets the scroll position say which.
    section: Option<SharedString>,
    /// Where the page came to rest after `section` was picked, None until it's painted.
    section_rest: Rc<Cell<Option<Pixels>>>,
    /// Pages whose sections are unfolded in the nav.
    unfolded: Vec<Page>,
    search: Entity<SearchBox>,
    search_scoped: bool,
    base: Palette,
    editor_mode: palette::Mode,
    keep_theme: bool,
    surface_opacity: f32,
    backdrop_strength: f32,
    backdrop_visual_strength_scrub: ScrubState,
    backdrop_visual_scale_scrub: ScrubState,
    backdrop_visual_duration_scrub: ScrubState,
    backdrop_visual_fps_scrub: ScrubState,
    backdrop_visual_sensitivity_scrub: ScrubState,
    backdrop_visual_fade_scrub: ScrubState,
    backdrop_visual_persist_gen: u64,
    /// What ran before the edits still waiting to be saved. The save writes what changed from it.
    backdrop_visual_was: Option<settings::BackdropVisualConfig>,
    backdrop_renderer_strength_scrub: ScrubState,
    backdrop_renderer_fps_scrub: ScrubState,
    visuals_fps_scrub: ScrubState,
    visuals_background_scrub: ScrubState,
    backdrop_renderer_scrubs: std::cell::RefCell<std::collections::HashMap<String, ScrubState>>,
    backdrop_renderer_persist_gen: u64,
    backdrop_renderer_was: Option<settings::BackdropRendererConfig>,
    font_size: f32,
    frame: Frame,
    restore_last_track: bool,
    fold_case: bool,
    nameless_last: bool,
    intake: rox_library::intake::Chain,
    split_genre_compounds: bool,
    split_genre_compounds_scanned: bool,
    library_exclude: Vec<String>,
    library_exclude_scanned: Vec<String>,
    exclude_input: Entity<InputState>,
    exclude_notice: Option<SharedString>,
    scan_started_with: Option<(bool, Vec<String>)>,
    portable: bool,
    portable_writable: bool,
    portable_busy: bool,
    rating_style: RatingStyle,
    rating_dots: bool,
    providers: Providers,
    acoustid_key: Entity<InputState>,
    acoustid_check: Option<KeyCheck>,
    acoustid_check_gen: u64,
    lastfm_check: Option<KeyCheck>,
    lastfm_check_gen: u64,
    pickers: Vec<Entity<ColorPickerState>>,
    surface_scrub: ScrubState,
    backdrop_scrub: ScrubState,
    font_size_scrub: ScrubState,
    margin_scrub: SidesScrub,
    padding_scrub: SidesScrub,
    rounding_scrub: ScrubState,
    slider_rounding_scrub: ScrubState,
    window_rounding_scrub: ScrubState,
    border_scrub: SidesScrub,
    margin_split: bool,
    padding_split: bool,
    border_split: bool,
    value_edit: panel::ValueEdit,
    scroll: ScrollHandle,
    /// The section the page was asked to open at, until that section is built.
    landing: std::cell::Cell<Option<&'static str>>,
    /// The roles marked among the colors, one bit each.
    marked_roles: u32,
    order_form: saved_orders::OrderForm,
    nav_scroll: ScrollHandle,
    library: Entity<Library>,
    state: AppState,
    signals: Arc<rox_viz::signal::SignalHub>,
    /// Weak, so this window never keeps a closed workspace alive.
    workspace: WeakEntity<Workspace>,
    workspace_window: AnyWindowHandle,
    composition: Entity<crate::composition_window::CompositionView>,
    now_art: Entity<NowPlayingArt>,
    backdrop: WindowBackdrop,
    player: EntityId,
    playback: Entity<Player>,
    crossfade_scrub: ScrubState,
    speed_scrub: ScrubState,
    pitch_scrub: ScrubState,
    step_scrub: ScrubState,
    step_preview_scrub: ScrubState,
    live_buffer_scrub: ScrubState,
    resume_scrub: ScrubState,
    preamp_scrub: ScrubState,
    fallback_scrub: ScrubState,
    output_exclusive: bool,
    output_devices: Vec<output::Device>,
    thumbs: Entity<Thumbs>,
    scrobbler: Entity<Scrobbler>,
    listenbrainz: Entity<ListenBrainz>,
    librefm: Entity<LibreFm>,
    discord: Entity<DiscordPresence>,
    discord_show_lastfm_button: bool,
    discord_show_youtube_button: bool,
    discord_status_line: DiscordStatusLine,
    discord_first_line: Entity<InputState>,
    discord_second_line: Entity<InputState>,
    discord_hover_line: Entity<InputState>,
    lastfm_key: Entity<InputState>,
    lastfm_secret: Entity<InputState>,
    listenbrainz_api_url: Entity<InputState>,
    listenbrainz_token: Entity<InputState>,
    broadcast_host: Entity<InputState>,
    broadcast_port: Entity<InputState>,
    broadcast_mount: Entity<InputState>,
    broadcast_user: Entity<InputState>,
    broadcast_password: Entity<InputState>,
    broadcast_name: Entity<InputState>,
    broadcast_bitrate: u32,
    broadcast_tls: bool,
    broadcast_dirty: bool,
    capture_folder: PathBuf,
    capture_pattern: Entity<InputState>,
    capture_album: Entity<InputState>,
    subsonic: Vec<subsonic::SubsonicForm>,
    subsonic_next_id: u64,
    subsonic_syncing: bool,
    subsonic_editing: Option<u64>,
    subsonic_follow: Option<Task<()>>,
    plugins: Vec<(PluginRecord, Stats)>,
    plugin_page: plugins_page::PluginsPage,
    stations: Vec<Station>,
    stations_read: LibraryRead,
    // Read when the radio page or a search shows the list, not on every landing behind it.
    stations_owed: bool,
    source_stats_read: LibraryRead,
    source_stats_owed: bool,
    library_wait: Entity<LibraryWait>,
    station_url: Entity<InputState>,
    station_name: Entity<InputState>,
    station_notice: Option<SharedString>,
    station_probing: bool,
    ffmpeg_path: Entity<InputState>,
    ffmpeg_test: Option<Result<String, String>>,
    program_folders: plugins_page::ProgramFolders,
    addons_listings: application_page::AddonsListings,
    cjk_fonts_missing: bool,
    threshold_scrub: ScrubState,
    storage: Option<StorageInfo>,
    storage_measuring: bool,
    storage_remeasure: bool,
    root_stats: Vec<(PathBuf, Stats)>,
    unreachable_roots: Vec<PathBuf>,
    rg_coverage: GainCoverage,
    rg_job: Option<Arc<replaygain_job::Progress>>,
    layout_name: Entity<InputState>,
    workspace_name: Entity<InputState>,
    workspace_card: Option<workspace_page::CardEditor>,
    workspace_authors: BTreeMap<String, String>,
    asset_previews: Entity<asset_previews::AssetPreviews>,
    primary_layout: Option<String>,
    layout_lists: layout_page::LayoutLists,
    mini_layout: Option<String>,
    pending: Option<Pending>,
    dialog_focus: FocusHandle,
    /// A window with focus nowhere gets no keys at all.
    focus: FocusHandle,
    keymap: BTreeMap<String, Vec<String>>,
    keymap_undo: Option<BTreeMap<String, Vec<String>>>,
    recording: Option<&'static str>,
    /// Whether the key being recorded is the command's global one.
    recording_global: bool,
    /// The most modifiers held at once since the recording began.
    recorded_modifiers: gpui::Modifiers,
    global_keys: BTreeMap<String, String>,
    check_updates: bool,
    prerelease_updates: bool,
    download_updates: bool,
    ai_enabled: bool,
    plugins_enabled: bool,
    plugin_favourites: bool,
    mcp_enabled: bool,
    mcp_plugins: bool,
    acoustic_auto: bool,
    tempo_auto: bool,
    acoustic_save: AcousticSave,
    prompt: Option<pass_prompt::Prompt>,
    acoustic_workers: usize,
    rg_workers: usize,
    tempo_workers: usize,
    acoustic_pace: std::collections::HashMap<String, f32>,
    rg_pace: f32,
    tempo_pace: f32,
    acoustic_coverage: rox_library::embeddings::Coverage,
    acoustic_job: Option<Arc<rox_acoustic::Progress>>,
    bpm_coverage: BpmCoverage,
    coverage_read: LibraryRead,
    coverage_owed: bool,
    tempo_job: Option<Arc<tempo_job::Progress>>,
    acoustic_source: rox_acoustic::Source,
    acoustic_ml_source: rox_acoustic::Source,
    models_kind: ModelKind,
    acoustic_local: Option<settings::LocalModel>,
    acoustic_local_error: Option<String>,
    acoustic_local_checking: bool,
    model_job: Option<Arc<rox_acoustic::models::Progress>>,
    model_sizes: Vec<(&'static str, u64)>,
    model_sizes_running: Option<bool>,
    dictionary_disk: Option<library_page::DictionaryDisk>,
    dictionary_job: Option<Arc<rox_romanize::dictionary::Progress>>,
    language: Option<String>,
    post_shader_path: Option<PathBuf>,
    post_shader_name: Option<String>,
    post_shader_source: String,
    post_shader_gen: u64,
    post_shader_save_name: ShaderNameField,
    post_shader_all_windows: bool,
    post_shader_run_idle: bool,
    post_shader_routes: Vec<Route>,
    post_shader_route_ui: RouteEditState,
    post_shader_manual: Vec<(u8, f32)>,
    post_shader_slot_scrubs: Vec<panel::ScrubState>,
    backdrop_route_ui: RouteEditState,
    backdrop_slot_scrubs: Vec<panel::ScrubState>,
    backdrop_save_name: ShaderNameField,
    backdrop_route_persist_gen: u64,
    backdrop_manual_persist_gen: u64,
    backdrop_shader_was: Option<Option<settings::PostShaderConfig>>,
    route_persist_gen: u64,
    manual_persist_gen: u64,
    persist_gen: u64,
    look_was: Option<appearance_page::Running>,
    _picker_changes: Vec<Subscription>,
    _lastfm_changes: Vec<Subscription>,
    typed: TypedFields,
    _typed_changes: Vec<Subscription>,
    /// Set when the settings file was read back or a field lost focus: the next frame puts the
    /// file's values in the fields nobody is typing into.
    follow_owed: bool,
    _file_edited: Subscription,
    _exclude_submit: Subscription,
    _station_submit: Vec<Subscription>,
    _scrobbler_changed: Subscription,
    _listenbrainz_changed: Subscription,
    _listenbrainz_submit: Vec<Subscription>,
    _librefm_changed: Subscription,
    _library_changed: Subscription,
    _library_repaint: Subscription,
    _library_jobs: Subscription,
    _subsonic_synced: Subscription,
    _backdrop_changed: Subscription,
    _language_changed: Subscription,
    _dock_changes: Vec<Subscription>,
    _search_changes: Subscription,
    _player_changed: Subscription,
    _player_view: Subscription,
    /// A subscription must not be dropped from inside its own callback.
    _record_keys: Subscription,
    _flush_on_close: Subscription,
    _flush_on_quit: Subscription,
}

#[derive(Clone)]
enum KeyCheck {
    Checking,
    Accepted,
    Refused(SharedString),
    Failed(String),
}

impl SettingsWindow {
    fn new(
        state: AppState,
        workspace: WeakEntity<Workspace>,
        workspace_window: AnyWindowHandle,
        dock: Entity<rox_dock::DockArea>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let player = state.player.entity_id();
        let app_state = state.clone();
        let focus = cx.focus_handle();
        window.focus(&focus);
        let playback = state.player;
        let _player_changed = rox_services::player::observe_output(&playback, cx);
        let _player_view = rox_services::player::observe_view(&playback, cx);

        let output_exclusive = playback.read(cx).exclusive_output();
        let output_devices = output::devices(output_mode(output_exclusive));
        let library = state.library;
        let settings = Settings::load();
        let editor_mode = palette::mode();
        let base = match editor_mode {
            palette::Mode::Dark => settings.palette_dark(),
            palette::Mode::Light => settings.palette_light(),
        };
        let root_stats = seed_root_stats(&library, cx);
        Self::measure_root_stats(&library, cx);
        Self::check_cjk_fonts(&library, cx);

        let rg_job = replaygain_job::progress(cx);
        if rg_job.is_some() {
            Self::poll_measuring(cx);
        }
        let acoustic_source = rox_services::acoustic::acoustic_source();
        let acoustic_ml_source = rox_services::acoustic::acoustic_ml_source();
        let acoustic_job = embeddings::progress(cx);
        let model_job = embeddings::models::progress(cx);
        if acoustic_job.is_some() || model_job.is_some() {
            Self::poll_analyzing(cx);
        }
        let dictionary_job = crate::romanize_job::dictionary::progress(cx);
        if dictionary_job.is_some() {
            Self::poll_dictionary(cx);
        }
        let tempo_job = tempo_job::progress(cx);
        if tempo_job.is_some() {
            Self::poll_timing(cx);
        }
        let _library_changed = cx.subscribe(
            &library,
            |this: &mut Self, library, event: &LibraryEvent, cx| {
                if !matches!(event, LibraryEvent::Updated) {
                    return;
                }
                if this.root_stats.len() != library.read(cx).roots().len() {
                    this.root_stats = seed_root_stats(&library, cx);
                }
                Self::measure_root_stats(&library, cx);
                this.coverage_owed = true;
                this.read_coverage_if_shown(cx);
                if this.page == Page::Storage {
                    this.refresh_storage(cx);
                }

                this.stations_owed = true;
                this.read_stations_if_shown(cx);
                cx.notify();
            },
        );
        let _library_repaint = cx.observe(&library, |this, _, cx| {
            this.order_form.forget_preview();
            cx.notify();
        });
        let _library_jobs =
            cx.subscribe(
                &library,
                |this: &mut Self, _, event: &LibraryJob, cx| match event {
                    LibraryJob::ScanStarted => {
                        this.scan_started_with =
                            Some((this.split_genre_compounds, this.library_exclude.clone()));
                    }

                    LibraryJob::ScanFinished => {
                        if let Some((split, exclude)) = this.scan_started_with.take() {
                            this.split_genre_compounds_scanned = split;
                            this.library_exclude_scanned = exclude;
                            cx.notify();
                        }
                    }

                    LibraryJob::WatchSettled => {}
                },
            );
        let _subsonic_synced = cx.subscribe(
            &library,
            |this: &mut Self, _, synced: &rox_services::sources::SourceSynced, cx| {
                this.subsonic_synced(synced, cx)
            },
        );
        let _record_keys = Self::record_keys(window, cx);
        let _backdrop_changed = cx.observe(&state.now_art, |_, _, cx| cx.notify());
        let _language_changed = cx.observe_global::<settings::LanguageSwitch>(|this, cx| {
            this.language = Settings::load().language;
            this.order_form.forget_preview();
            cx.notify();
        });
        let _file_edited = cx.observe_global::<crate::settings::SettingsEdited>(|this, cx| {
            this.follow_owed = true;
            cx.notify();
        });
        rox_panel_api::windows::on_close(window, cx, move |window, _| {
            let frame = window.window_bounds().get_bounds();
            Settings::update(move |s| {
                s.windows.settings = Some(LayoutSize {
                    width: frame.size.width.into(),
                    height: frame.size.height.into(),
                    ..Default::default()
                });
            });
            true
        });

        let weak = cx.weak_entity();
        let _flush_on_close = cx.on_release({
            let this = weak.clone();
            move |window: &mut Self, cx: &mut App| window.flush_pending_edits(this, cx).detach()
        });

        let _flush_on_quit = cx.on_app_quit({
            let this = weak.clone();
            move |window: &mut Self, cx: &mut Context<Self>| {
                // Dropped, not awaited: gpui never polls the foreground executor during quit,
                // so awaiting would burn the whole 100 ms budget. Measured.
                drop(window.flush_pending_edits(this.clone(), cx));

                async {}
            }
        });

        let _dock_changes = vec![
            cx.subscribe(&dock, |_, _, event: &DockEvent, cx| {
                if matches!(event, DockEvent::LayoutChanged) {
                    cx.notify();
                }
            }),
            cx.observe(&dock, |_, _, cx| cx.notify()),
        ];
        let composition = cx.new(|cx| {
            crate::composition_window::CompositionView::new(
                workspace.clone(),
                workspace_window,
                &dock,
                cx,
            )
        });
        let _scrobbler_changed = cx.observe(&state.scrobbler, |_, _, cx| cx.notify());
        let _listenbrainz_changed = cx.observe(&state.listenbrainz, |_, _, cx| cx.notify());
        let _librefm_changed = cx.observe(&state.librefm, |_, _, cx| cx.notify());
        let listenbrainz_api_url = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder_key(
                    "settings-integrations-listenbrainz-api-url-placeholder",
                    window,
                    cx,
                )
                .default_value(settings.accounts.listenbrainz.url.clone())
        });
        let listenbrainz_token = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder_key(
                    "settings-integrations-listenbrainz-token-placeholder",
                    window,
                    cx,
                )
                .masked(true)
                .default_value(settings.accounts.listenbrainz.token.clone())
        });

        let _listenbrainz_submit = [&listenbrainz_api_url, &listenbrainz_token]
            .into_iter()
            .map(|input| {
                cx.subscribe(input, |this: &mut Self, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                        this.connect_listenbrainz(cx);
                    }
                })
            })
            .collect();
        let lastfm_key = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder_key("settings-integrations-lastfm-key-placeholder", window, cx)
                .default_value(settings.accounts.lastfm.api_key.clone())
        });
        let lastfm_secret = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder_key(
                    "settings-integrations-lastfm-secret-placeholder",
                    window,
                    cx,
                )
                .masked(true)
                .default_value(settings.accounts.lastfm.api_secret.clone())
        });
        let _lastfm_changes = [&lastfm_key, &lastfm_secret]
            .into_iter()
            .map(|input| {
                cx.subscribe(
                    input,
                    |this: &mut Self, _, event: &InputEvent, cx| match event {
                        InputEvent::Change => {
                            this.lastfm_check = None;
                            this.lastfm_check_gen += 1;
                            cx.notify();
                        }

                        InputEvent::Blur | InputEvent::PressEnter { .. } => {
                            this.commit_lastfm(cx);
                            this.check_lastfm_pair(cx);
                        }

                        InputEvent::Focus => {}
                    },
                )
            })
            .collect();
        let broadcast_host = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder_key("settings-audio-broadcast-host-placeholder", window, cx)
                .default_value(settings.broadcast.host.clone())
        });
        let broadcast_port = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("8000")
                .default_value(settings.broadcast.port.to_string())
        });
        let broadcast_mount = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("/rox")
                .default_value(settings.broadcast.mount.clone())
        });
        let broadcast_user = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder_key("settings-audio-broadcast-user-placeholder", window, cx)
                .default_value(settings.broadcast.user.clone())
        });
        let broadcast_password = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder_key("settings-audio-broadcast-password-placeholder", window, cx)
                .masked(true)
                .default_value(settings.broadcast.password.clone())
        });
        let broadcast_name = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder_key("settings-audio-broadcast-name-placeholder", window, cx)
                .default_value(settings.broadcast.name.clone())
        });
        // Into accounts.json, not the settings file: a server password is a real credential.
        let subsonic: Vec<subsonic::SubsonicForm> = settings
            .accounts
            .subsonic_servers
            .iter()
            .enumerate()
            .map(|(id, account)| subsonic::SubsonicForm::new(id as u64, account, window, cx))
            .collect();
        let subsonic_next_id = subsonic.len() as u64;
        let plugins = subsonic::read_plugins(&settings.accounts.plugins, &[]);

        let station_url = cx.new(|cx| {
            InputState::new(window, cx).placeholder_key(
                "settings-sources-stations-url-placeholder",
                window,
                cx,
            )
        });
        let station_name = cx.new(|cx| {
            InputState::new(window, cx).placeholder_key(
                "settings-sources-stations-name-placeholder",
                window,
                cx,
            )
        });
        let _station_submit = [&station_url, &station_name]
            .into_iter()
            .map(|input| {
                cx.subscribe_in(
                    input,
                    window,
                    |this: &mut Self, _, event: &InputEvent, window, cx| {
                        if let InputEvent::PressEnter { .. } = event {
                            this.add_station(window, cx);
                        }
                    },
                )
            })
            .collect();

        let exclude_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder_key(
                "settings-library-exclude-placeholder",
                window,
                cx,
            )
        });
        let order_form = saved_orders::OrderForm::new(window, cx);
        let _exclude_submit = cx.subscribe_in(
            &exclude_input,
            window,
            |this: &mut Self, _, event: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    this.add_exclusion(window, cx);
                }
            },
        );

        let ffmpeg_path = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("ffmpeg")
                .default_value(settings.convert.ffmpeg.clone())
        });
        let program_folders =
            plugins_page::ProgramFolders::new(&settings.program_folders, window, cx);
        let addons_listings =
            application_page::AddonsListings::new(&settings.addons_listings, window, cx);

        let discord_first_line = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(DEFAULT_PRESENCE_FIRST_LINE)
                .default_value(settings.accounts.discord.first_line.clone())
        });
        let discord_second_line = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(DEFAULT_PRESENCE_SECOND_LINE)
                .default_value(settings.accounts.discord.second_line.clone())
        });
        let discord_hover_line = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(DEFAULT_PRESENCE_HOVER)
                .default_value(settings.accounts.discord.hover_line.clone())
        });
        let capture_pattern = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(settings::DEFAULT_CAPTURE_PATTERN)
                .default_value(settings.capture.pattern.clone())
        });

        let capture_album = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder_key("settings-playback-capture-album-placeholder", window, cx)
                .default_value(settings.capture.album.clone())
        });

        let acoustid_key = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder_key("settings-providers-acoustid-key-placeholder", window, cx)
                .masked(true)
                .default_value(settings.accounts.providers.acoustid_key.clone())
        });
        let mut typed = TypedFields::default();
        let _typed_changes = [
            (Typed::BroadcastHost, &broadcast_host),
            (Typed::BroadcastPort, &broadcast_port),
            (Typed::BroadcastMount, &broadcast_mount),
            (Typed::BroadcastUser, &broadcast_user),
            (Typed::BroadcastPassword, &broadcast_password),
            (Typed::BroadcastName, &broadcast_name),
            (Typed::Ffmpeg, &ffmpeg_path),
            (Typed::DiscordFirstLine, &discord_first_line),
            (Typed::DiscordSecondLine, &discord_second_line),
            (Typed::DiscordHoverLine, &discord_hover_line),
            (Typed::CapturePattern, &capture_pattern),
            (Typed::CaptureAlbum, &capture_album),
            (Typed::AcoustidKey, &acoustid_key),
        ]
        .into_iter()
        .map(|(kind, input)| typed.follow(kind, input, cx))
        .collect();

        let search = cx.new(|cx| {
            SearchBox::new("query-search", "", window, cx)
                .small()
                .icon()
        });
        let _search_changes = cx.subscribe_in(
            &search,
            window,
            |this: &mut Self, search, event, window, cx| match event {
                SearchEvent::Changed => {
                    if !search.read(cx).query().trim().is_empty() && this.storage.is_none() {
                        this.refresh_storage(cx);
                    }
                    this.read_stations_if_shown(cx);
                    this.read_source_stats_if_shown(cx);
                    this.read_coverage_if_shown(cx);
                    cx.notify();
                }
                // An empty search has no use for Escape, so it closes the window like anywhere else.
                SearchEvent::Dismissed => rox_panel_api::windows::close(window, cx),
                SearchEvent::Submitted | SearchEvent::FocusChanged => {}
            },
        );
        let appearance_frame = settings.look.bundle.appearance.frame;
        let mut pickers = Vec::with_capacity(ROLES.len());
        let mut _picker_changes = Vec::with_capacity(ROLES.len());
        for (index, role) in ROLES.iter().enumerate() {
            let picker =
                cx.new(|cx| ColorPickerState::new(window, cx).default_value((role.get)(&base)));
            _picker_changes.push(cx.subscribe_in(
                &picker,
                window,
                move |this, picker, event: &ColorPickerEvent, window, cx| {
                    let ColorPickerEvent::Change(color) = event;
                    this.role_edited(index, *color, picker, window, cx);
                },
            ));
            pickers.push(picker);
        }
        let library_wait = cx.new(|_| LibraryWait::new(library.clone()));
        SettingsWindow {
            page: Page::Appearance,
            section: None,
            section_rest: Rc::default(),
            search,
            search_scoped: false,
            base,
            editor_mode,
            keep_theme: settings.look.bundle.appearance.keep_theme,
            surface_opacity: settings.look.bundle.appearance.surface_opacity,
            backdrop_strength: settings.look.bundle.appearance.backdrop_strength,
            backdrop_visual_strength_scrub: ScrubState::default(),
            backdrop_visual_scale_scrub: ScrubState::default(),
            backdrop_visual_duration_scrub: ScrubState::default(),
            backdrop_visual_fps_scrub: ScrubState::default(),
            backdrop_visual_sensitivity_scrub: ScrubState::default(),
            backdrop_visual_fade_scrub: ScrubState::default(),
            backdrop_visual_persist_gen: 0,
            backdrop_visual_was: None,
            backdrop_renderer_strength_scrub: ScrubState::default(),
            backdrop_renderer_fps_scrub: ScrubState::default(),
            visuals_fps_scrub: ScrubState::default(),
            visuals_background_scrub: ScrubState::default(),
            backdrop_renderer_scrubs: Default::default(),
            backdrop_renderer_persist_gen: 0,
            backdrop_renderer_was: None,
            font_size: settings.app_font_size,
            frame: appearance_frame,
            restore_last_track: settings.restore_last_track,
            fold_case: settings.fold_case,
            nameless_last: settings.nameless_last,
            intake: settings.intake.clone(),
            split_genre_compounds: settings.split_genre_compounds,
            split_genre_compounds_scanned: settings.split_genre_compounds,
            library_exclude: settings.library_exclude.clone(),
            library_exclude_scanned: settings.library_exclude.clone(),
            exclude_input,
            exclude_notice: None,
            scan_started_with: None,
            portable: settings::portable_marker().is_some_and(|marker| marker.exists()),
            portable_writable: settings::portable_available(),
            portable_busy: false,
            rating_style: settings.look.bundle.appearance.rating_style,
            rating_dots: settings.look.bundle.appearance.rating_dots,
            providers: settings.accounts.providers.clone(),
            acoustid_key,
            pickers,
            surface_scrub: ScrubState::default(),
            backdrop_scrub: ScrubState::default(),
            font_size_scrub: ScrubState::default(),
            margin_scrub: SidesScrub::default(),
            padding_scrub: SidesScrub::default(),
            rounding_scrub: ScrubState::default(),
            slider_rounding_scrub: ScrubState::default(),
            window_rounding_scrub: ScrubState::default(),
            border_scrub: SidesScrub::default(),
            margin_split: appearance_frame.margin.uniform().is_none(),
            padding_split: appearance_frame.padding.uniform().is_none(),
            border_split: appearance_frame.border.uniform().is_none(),
            value_edit: panel::ValueEdit::default(),
            scroll: ScrollHandle::new(),
            landing: std::cell::Cell::new(None),
            marked_roles: 0,
            order_form,
            nav_scroll: ScrollHandle::new(),
            unfolded: Vec::new(),
            library,
            state: app_state,
            signals: state.signals,
            workspace,
            workspace_window,
            composition,
            now_art: state.now_art,
            backdrop: WindowBackdrop::default(),
            player,
            crossfade_scrub: ScrubState::default(),
            speed_scrub: ScrubState::default(),
            pitch_scrub: ScrubState::default(),
            step_scrub: ScrubState::default(),
            step_preview_scrub: ScrubState::default(),
            live_buffer_scrub: ScrubState::default(),
            resume_scrub: ScrubState::default(),
            preamp_scrub: ScrubState::default(),
            fallback_scrub: ScrubState::default(),
            output_exclusive,
            output_devices,
            playback,
            thumbs: state.thumbs,
            scrobbler: state.scrobbler.clone(),
            listenbrainz: state.listenbrainz.clone(),
            librefm: state.librefm.clone(),
            discord: state.discord.clone(),
            discord_show_lastfm_button: settings.accounts.discord.show_lastfm_button,
            discord_show_youtube_button: settings.accounts.discord.show_youtube_button,
            discord_status_line: settings.accounts.discord.status_line,
            discord_first_line,
            discord_second_line,
            discord_hover_line,
            lastfm_key,
            lastfm_secret,
            listenbrainz_api_url,
            listenbrainz_token,
            broadcast_host,
            broadcast_port,
            broadcast_mount,
            broadcast_user,
            broadcast_password,
            broadcast_name,
            broadcast_bitrate: settings.broadcast.bitrate,
            broadcast_tls: settings.broadcast.tls,
            broadcast_dirty: false,
            capture_folder: settings.capture.folder.clone(),
            capture_pattern,
            capture_album,
            subsonic,
            subsonic_next_id,
            subsonic_syncing: rox_services::sources::syncing(),
            subsonic_editing: None,
            subsonic_follow: None,
            plugins,
            plugin_page: Default::default(),
            stations: Vec::new(),
            stations_read: LibraryRead::default(),
            stations_owed: true,
            source_stats_read: LibraryRead::default(),
            source_stats_owed: true,
            library_wait,
            station_url,
            station_name,
            station_notice: None,
            station_probing: false,
            ffmpeg_path,
            ffmpeg_test: None,
            program_folders,
            addons_listings,
            cjk_fonts_missing: false,
            threshold_scrub: ScrubState::default(),
            storage: None,
            storage_measuring: false,
            storage_remeasure: false,
            root_stats,
            unreachable_roots: Vec::new(),
            rg_coverage: GainCoverage::default(),
            rg_job,
            layout_name: cx.new(|cx| {
                InputState::new(window, cx).placeholder_key(
                    "settings-workspace-layout-name-placeholder",
                    window,
                    cx,
                )
            }),
            workspace_name: cx.new(|cx| {
                InputState::new(window, cx).placeholder_key(
                    "settings-workspace-name-placeholder",
                    window,
                    cx,
                )
            }),
            workspace_card: None,
            workspace_authors: crate::workspaces::saved_authors(),
            asset_previews: {
                let previews = cx.new(asset_previews::AssetPreviews::new);
                cx.observe(&previews, |_, _, cx| cx.notify()).detach();
                previews
            },
            primary_layout: settings.look.bundle.primary_layout.clone(),
            layout_lists: Default::default(),
            mini_layout: settings.look.bundle.mini_layout.clone(),
            pending: None,
            dialog_focus: cx.focus_handle(),
            focus: focus.clone(),
            check_updates: settings.check_updates,
            prerelease_updates: settings.prerelease_updates,
            download_updates: settings.download_updates,
            ai_enabled: settings.ai_enabled,
            plugins_enabled: settings.plugins_enabled,
            plugin_favourites: settings.plugin_favourites,
            mcp_enabled: settings.mcp_enabled,
            mcp_plugins: settings.mcp_plugins,
            acoustic_auto: settings.acoustic_auto,
            tempo_auto: settings.tempo_auto,
            acoustic_save: settings.acoustic_save,
            prompt: None,
            acoustic_workers: settings.acoustic_workers.max(1),
            rg_workers: settings.replaygain_workers.max(1),
            tempo_workers: settings.tempo_workers.max(1),
            acoustic_pace: settings.session.acoustic_pace.clone(),
            rg_pace: settings.session.replaygain_pace,
            tempo_pace: settings.session.tempo_pace,
            acoustic_coverage: rox_library::embeddings::Coverage::default(),
            acoustic_job,
            bpm_coverage: BpmCoverage::default(),
            coverage_read: LibraryRead::default(),
            coverage_owed: true,
            tempo_job,
            models_kind: match &settings.acoustic_local_model {
                Some(local) if local.id == acoustic_ml_source.id() => ModelKind::Custom,
                _ => ModelKind::Recommended,
            },
            acoustic_source,
            acoustic_ml_source,
            acoustic_local: settings.acoustic_local_model.clone(),
            acoustic_local_error: None,
            acoustic_local_checking: false,
            model_job,
            model_sizes: Self::measure_models(),
            model_sizes_running: None,
            dictionary_disk: None,
            dictionary_job,
            language: settings.language.clone(),
            post_shader_path: settings.post_shader.path.clone(),
            post_shader_name: settings.post_shader.name.clone(),
            post_shader_source: settings.post_shader.source.clone(),
            post_shader_gen: crate::workspace::post_shader_gen(),
            post_shader_save_name: ShaderNameField::default(),
            post_shader_all_windows: settings.post_shader.all_windows,
            post_shader_run_idle: settings.post_shader.run_when_idle,
            post_shader_routes: settings.post_shader.routes.clone(),
            post_shader_route_ui: RouteEditState::default(),
            post_shader_manual: settings.post_shader.manual.clone(),
            post_shader_slot_scrubs: (0..panel::shader::SLOTS)
                .map(|_| panel::ScrubState::default())
                .collect(),
            backdrop_route_ui: RouteEditState::default(),
            backdrop_slot_scrubs: (0..panel::shader::SLOTS)
                .map(|_| panel::ScrubState::default())
                .collect(),
            backdrop_save_name: ShaderNameField::default(),
            backdrop_route_persist_gen: 0,
            backdrop_manual_persist_gen: 0,
            backdrop_shader_was: None,
            route_persist_gen: 0,
            manual_persist_gen: 0,
            persist_gen: 0,
            look_was: None,
            keymap: settings.keymap.clone(),
            keymap_undo: None,
            recording: None,
            recording_global: false,
            recorded_modifiers: gpui::Modifiers::default(),
            global_keys: settings.global_keys.clone(),
            _picker_changes,
            _lastfm_changes,
            typed,
            _typed_changes,
            follow_owed: false,
            _file_edited,
            _exclude_submit,
            _station_submit,
            acoustid_check: None,
            acoustid_check_gen: 0,
            lastfm_check: None,
            lastfm_check_gen: 0,
            _scrobbler_changed,
            _listenbrainz_changed,
            _listenbrainz_submit,
            _librefm_changed,
            _library_changed,
            _library_repaint,
            _library_jobs,
            _subsonic_synced,
            _backdrop_changed,
            _language_changed,
            _dock_changes,
            _search_changes,
            _player_changed,
            _player_view,
            _record_keys,
            _flush_on_close,
            _flush_on_quit,
        }
    }

    fn flush_pending_edits(&mut self, this: WeakEntity<Self>, cx: &mut App) -> Task<()> {
        self.commit_typed(cx);
        self.commit_lastfm(cx);
        self.commit_plugin_config(cx);
        self.commit_program_folders(cx);

        self.subsonic_commit(this, cx).unwrap_or(Task::ready(()))
    }

    pub(super) fn field_left(&mut self, cx: &mut Context<Self>) {
        self.follow_owed = true;
        cx.notify();
    }

    fn sync_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.follow_owed) {
            return;
        }

        let saved = Settings::load();
        self.typed.follow_file(&saved, window, cx);
        self.addons_listings.follow_file(&saved);
        self.program_folders.follow_file(&saved, window, cx);
        self.follow_plugin_config(&saved, window, cx);
        self.follow_subsonic(&saved, window, cx);
    }

    fn typed_changed(&mut self, typed: Typed, input: &Entity<InputState>, cx: &mut Context<Self>) {
        let text = input.read(cx).value().to_string();
        self.typed.touch(typed, &text);

        match typed {
            Typed::Ffmpeg => self.ffmpeg_test = None,

            Typed::AcoustidKey => {
                self.providers.acoustid_key = input.read(cx).value().trim().to_string();
                self.acoustid_check = None;
                self.acoustid_check_gen += 1;
            }

            _ => {}
        }

        cx.notify();
    }

    /// Writes what the free-text fields hold, then lets what follows them catch up.
    fn commit_typed(&mut self, cx: &mut App) {
        let changed = self.typed.commit(cx);

        if changed.iter().any(|typed| typed.is_discord()) {
            self.discord.update(cx, |d, cx| d.reload_config(cx));
        }
        if changed.iter().any(|typed| typed.is_broadcast()) {
            self.broadcast_dirty = true;
        }
        self.broadcast_moved();
    }

    fn commit_lastfm(&mut self, cx: &mut App) {
        let key = self.lastfm_key.read(cx).value().trim().to_string();
        let secret = self.lastfm_secret.read(cx).value().trim().to_string();

        self.scrobbler.update(cx, |s, cx| {
            if s.config().api_key != key {
                s.set_api_key(key, cx);
            }
            if s.config().api_secret != secret {
                s.set_api_secret(secret, cx);
            }
        });
    }

    fn label_for(&self, id: &str, fallback: &str) -> String {
        if let Some(model) = rox_acoustic::models::find(id) {
            return model.label.to_string();
        }
        self.acoustic_local
            .as_ref()
            .filter(|local| local.id == id)
            .and_then(|local| local.path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| fallback.to_string())
    }

    /// Whether a page's content is on screen: its own page, or any search, which shows them all.
    fn shows(&self, page: Page, cx: &App) -> bool {
        self.page == page || !self.search.read(cx).query().trim().is_empty()
    }

    fn open_page(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        self.flush_pending_edits(this, cx).detach();

        self.page = page;
        self.section = None;
        self.scroll.set_offset(Default::default());
        self.landing.set(None);
        self.marked_roles = 0;
        self.order_form.forget_reach();
        if !self.search_scoped {
            self.search
                .update(cx, |search, cx| search.set_value("", window, cx));
        }
        if page == Page::Storage {
            self.refresh_storage(cx);
        }
        self.read_stations_if_shown(cx);
        self.read_source_stats_if_shown(cx);
        self.read_coverage_if_shown(cx);

        // Disk state can change behind the window, so opening the page measures it fresh.
        self.dictionary_disk = None;
        self.model_sizes_running = None;
        cx.notify();
    }

    fn listed_pages(&self) -> Vec<(Page, &'static str, &'static str)> {
        PAGES
            .iter()
            .copied()
            .filter(|&(page, ..)| self.ai_enabled || page != Page::Mcp)
            .collect()
    }

    /// The sidebar's width: [`NAV_W`], or more where a page's name needs it.
    fn nav_w(&self, window: &Window) -> Pixels {
        let labels: Vec<SharedString> = self
            .listed_pages()
            .iter()
            .map(|&(_, label, _)| rox_i18n::t!(label))
            .collect();
        let fold = tokens::SPACE_SM + settings_ui::FOLD_W;
        (nav_width(&labels, settings::app_font(), window) + fold).max(NAV_W)
    }

    fn open_section(&mut self, title: SharedString, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        self.flush_pending_edits(this, cx).detach();

        self.landing.set(None);
        self.order_form.forget_reach();
        self.section = Some(title);
        self.section_rest.set(None);
        cx.notify();
    }

    /// Opens `page` if it isn't on screen and scrolls to the section titled `title`.
    fn jump_to(
        &mut self,
        page: Page,
        title: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.page != page {
            self.open_page(page, window, cx);
        }
        let page_w = page_width(self.nav_w(window), window);
        let body = self.build_page(page, &Query::parse(""), page_w, window, cx);
        if let Some(at) = body.index_of(&title) {
            self.scroll.scroll_to_top_of_item(at);
        }
        self.open_section(title, cx);
    }

    fn toggle_unfolded(&mut self, page: Page, cx: &mut Context<Self>) {
        match self.unfolded.iter().position(|open| *open == page) {
            Some(at) => {
                self.unfolded.remove(at);
            }
            None => self.unfolded.push(page),
        }
        cx.notify();
    }

    fn sync_requested_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(asked) = rox_panel_api::panel_settings::requested_app_page(cx) else {
            return;
        };
        let (key, search) = (asked.key, asked.search);

        let Some(&(page, ..)) = PAGES.iter().find(|&&(_, label, _)| label == key) else {
            return;
        };

        self.open_page(page, window, cx);
        self.landing.set(asked.section);
        self.marked_roles = rox_panel_api::picker::take_app_roles(cx);

        let card = crate::needs::requested_card(cx)
            .and_then(|(kind, id)| plugins_page::EnableCard::for_package(kind, &id));
        if let Some(card) = card {
            self.pending = Some(Pending::EnablePlugin(Box::new(card)));
            cx.notify();
        }

        if let Some(search) = search {
            self.search
                .update(cx, |box_, cx| box_.set_value(&search, window, cx));
        }
    }

    fn build_page(
        &mut self,
        page: Page,
        q: &Query,
        page_w: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageBody {
        match page {
            Page::Appearance => self.appearance_page(q, grid_columns(page_w), window, cx),
            Page::Audio => self.audio_page(q, cx),
            Page::Application => self.application_page(q, cx),
            Page::Integrations => self.integrations_page(q, cx),
            Page::Keymap => self.keymap_page(q, cx),
            Page::Library => self.library_page(q, window, cx),
            Page::Mcp => self.mcp_page(q, window, cx),
            Page::Playback => self.playback_page(q, cx),
            Page::Plugins => self.plugins_page(q, cx),
            Page::Providers => self.providers_page(q, cx),
            Page::Shader => self.shader_page(q, window, cx),
            Page::Radio => self.radio_page(q, cx),
            Page::Renderers => self.renderers_page(q, cx),
            Page::Storage => self.storage_page(q, cx),
            Page::Workspace => self.workspace_page(q, page_w, window, cx),
            Page::Layout => self.layout_page(q, page_w, window, cx),
        }
    }

    fn search_results(
        &self,
        text: &str,
        pages: Vec<(Page, &'static str, &'static str, PageBody)>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if pages.iter().all(|(_, _, _, body)| body.hits() == 0) {
            return Self::no_matches(text);
        }
        div()
            .flex()
            .flex_col()
            .gap(SECTION_GAP)
            .children(
                pages
                    .into_iter()
                    .filter(|(_, _, _, body)| body.hits() > 0)
                    .map(|(page, label, icon, body)| {
                        let rule = || div().flex_1().h(px(1.)).bg(palette::border());
                        div()
                            .flex()
                            .flex_col()
                            .gap(tokens::SPACE_SM)
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(tokens::SPACE_SM)
                                    .cursor_pointer()
                                    .text_color(palette::text_muted())
                                    .hover(|d| d.text_color(palette::text()))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, window, cx| {
                                            this.open_page(page, window, cx);
                                        }),
                                    )
                                    .child(rule())
                                    .child(svg().path(icon).size(px(14.)).flex_none())
                                    .child(rox_i18n::t!(label))
                                    .child(rule()),
                            )
                            .child(body.element())
                    }),
            )
            .into_any_element()
    }

    fn no_matches(text: &str) -> AnyElement {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .text_color(palette::text_muted())
            .child(rox_i18n::t!("settings-search-no-matches", text = text))
            .into_any_element()
    }

    fn scope_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let color = if self.search_scoped {
            palette::accent()
        } else {
            palette::text_muted()
        };
        panel::icon_control_sized(
            icons::FUNNEL,
            px(12.),
            color,
            panel::Tip::keyed("search-scope", rox_i18n::t!("settings-search-scope")),
            |this, cx| {
                this.search_scoped = !this.search_scoped;
                cx.notify();
            },
            cx,
        )
        .flex_none()
    }

    fn sidebar_action(
        &self,
        label: SharedString,
        icon: &'static str,
        open: fn() -> PathBuf,
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .px(tokens::SPACE_MD)
            .py(tokens::SPACE_XS)
            .rounded(tokens::RADIUS)
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .text_xs()
            .text_color(palette::text_muted())
            .cursor_pointer()
            .hover(|d| d.bg(palette::bg_menu_hover()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |_, _, _, cx| {
                    rox_core::desktop::open_with_system(cx, "settings: open file", &open())
                }),
            )
            .child(
                svg()
                    .path(icon)
                    .size(px(12.))
                    .flex_none()
                    .text_color(palette::text_muted()),
            )
            .child(div().min_w_0().child(label))
    }
}

/// A saved item's line: its name, then its actions, which drop below the name when both don't fit.
fn table_row(id: impl Into<ElementId>) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_y(tokens::SPACE_XS)
        .py(tokens::SPACE_XS)
}

fn row_name() -> Div {
    div().flex_1().min_w(rems(NAME_FLOOR))
}

/// The least room a saved item's name keeps, in rems, before its actions drop below it.
const NAME_FLOOR: f32 = 7.5;

/// How a saved item's line fits the page.
#[derive(Clone, Copy)]
struct RowFit {
    /// The four labelled buttons don't fit on one line, so Export shows its icon alone.
    tight: bool,
}

impl RowFit {
    fn new(page_w: Pixels, window: &Window) -> Self {
        /// A small button's padding, icon and gap.
        const BUTTON: Pixels = px(8. * 2. + 12. + 4.);

        let labels = [
            rox_i18n::t!("workspace-dialog-apply"),
            rox_i18n::t!("workspace-dialog-export"),
            rox_i18n::t!("workspace-dialog-overwrite"),
        ];
        let buttons = labels
            .into_iter()
            .map(|label| {
                let text = text_width(label, SMALL_TEXT, settings::app_font(), window);
                text.ceil() + BUTTON + tokens::SPACE_SM
            })
            .fold(tokens::SPACE_SM + TRASH_W, |sum, width| sum + width);

        RowFit {
            tight: buttons > page_w,
        }
    }

    /// The name's own width, up to a cap past which it's cut with an ellipsis. A tight row caps it
    /// lower, so the first group of actions stays beside it.
    fn name_floor(self, name: Pixels, rem: Pixels) -> Pixels {
        let cap = if self.tight { 5.5 } else { NAME_FLOOR };
        name.ceil().min(rem * cap)
    }

    fn export(
        self,
        id: String,
        on_click: impl Fn(&settings_ui::Press, &mut Window, &mut App) + 'static,
    ) -> AnyElement {
        let label = rox_i18n::t!("workspace-dialog-export");
        if !self.tight {
            return small_button(label, icons::UPLOAD, false, on_click).into_any_element();
        }

        let id = SharedString::from(id);
        div()
            .id(id.clone())
            .child(
                icon_button(icons::UPLOAD, false, on_click)
                    .keyed(SharedString::from(format!("{id}-button"))),
            )
            .tooltip(move |window, cx| {
                gpui_component::tooltip::Tooltip::new(label.clone()).build(window, cx)
            })
            .into_any_element()
    }
}

/// `text_sm` and `text_xs`, in rems.
const BODY_TEXT: f32 = 0.875;
const SMALL_TEXT: f32 = 0.75;

/// An icon button: its icon and the padding around it.
const TRASH_W: Pixels = px(22.);

/// The field a new saved item is named in, wide enough for its placeholder on one line.
fn name_field(
    input: &Entity<InputState>,
    placeholder: SharedString,
    window: &Window,
) -> impl IntoElement {
    /// The input's padding and border, and the caret's room.
    const CHROME: Pixels = px(8. * 2. + 2. + 6.);

    let text = text_width(placeholder, BODY_TEXT, settings::app_font(), window);
    Input::new(input)
        .small()
        .w((text + CHROME).ceil().max(px(150.)))
        .max_w_full()
}

fn row_actions() -> Div {
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_end()
        .gap(tokens::SPACE_SM)
        .min_w_0()
        .ml_auto()
        // Padding rather than a column gap: taffy counts the gap against a wrapped line too.
        .pl(tokens::SPACE_SM)
}

/// Two actions that wrap as one, so a lone trash can never gets a line to itself.
fn button_pair() -> Div {
    div()
        .flex()
        .flex_row()
        .flex_none()
        .items_center()
        .gap(tokens::SPACE_SM)
}

fn action_cell(actions: impl IntoElement) -> Div {
    div()
        .w(ACTION_COL_W)
        .flex_none()
        .flex()
        .flex_row()
        .justify_end()
        .child(actions)
}

fn number_cell(width: Pixels, value: String) -> Div {
    div()
        .w(width)
        .flex_none()
        .text_right()
        .text_color(palette::text_muted())
        .child(value)
}

fn coverage_note(text: String) -> Div {
    div()
        .text_xs()
        .text_color(palette::text_muted())
        .child(text)
}

/// A coverage note, with the mark beside it while the job it reports is under way.
fn note_for(text: String, working: bool) -> Div {
    match working {
        true => div()
            .text_xs()
            .text_color(palette::text_muted())
            .child(rox_panel_api::spin::working(text)),
        false => coverage_note(text),
    }
}

fn readout(value: String) -> Div {
    div().text_color(palette::text_muted()).child(value)
}

fn human_size(bytes: u64) -> String {
    rox_core::fmt::fmt_bytes(bytes)
}

/// The section the sidebar marks for where the page is scrolled to.
fn section_in_view(scroll: &ScrollHandle) -> usize {
    let bottoms: Vec<f32> = std::iter::successors(Some(0), |at| Some(at + 1))
        .map_while(|at| scroll.bounds_for_item(at))
        .map(|section| f32::from(section.bottom() - scroll.bounds().top()))
        .collect();

    section_at(
        &bottoms,
        f32::from(scroll.bounds().size.height),
        f32::from(-scroll.offset().y),
        f32::from(scroll.max_offset().height),
    )
}

/// The first of `bottoms` past a line that starts at the viewport's top. The last sections can't
/// be scrolled up to it, so over the last stretch the line moves down to the viewport's bottom.
fn section_at(bottoms: &[f32], viewport: f32, scrolled: f32, max: f32) -> usize {
    let stretch = viewport.min(max);
    let near_end = match stretch > 0. {
        true => (1. - (max - scrolled) / stretch).clamp(0., 1.),
        false => 0.,
    };
    let line = scrolled + viewport * near_end;

    bottoms
        .iter()
        .position(|bottom| *bottom >= line)
        .unwrap_or(bottoms.len().saturating_sub(1))
}

impl Render for SettingsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::integrations::frames::frame_begins(window, cx);

        let player = self.player;
        palette::note_focus(player, window.is_window_active(), cx);

        self.sync_editor_side(window, cx);

        self.sync_running_look();

        self.sync_post_shader();

        self.sync_requested_page(window, cx);

        self.sync_plugins(window, cx);

        self.sync_model_sizes(cx);

        self.sync_acoustic_source(cx);

        self.sync_file(window, cx);

        self.post_shader_route_ui.sync(&self.post_shader_routes);

        let text = self.search.read(cx).query().trim().to_string();
        let q = Query::parse(&text).listed();
        let scoped = self.search_scoped;

        self.sync_layout_lists(self.page == Page::Layout || (q.active() && !scoped));
        self.sync_dictionary_disk(self.page == Page::Library || (q.active() && !scoped), cx);
        if self.page == Page::Workspace || (q.active() && !scoped) {
            self.asset_previews
                .update(cx, |previews, cx| previews.sync(cx));
        }

        let pages = self.listed_pages();
        let nav_w = self.nav_w(window);
        let page_w = page_width(nav_w, window);

        let results: Option<Vec<_>> = (q.active() && !scoped).then(|| {
            pages
                .iter()
                .map(|&(page, label, icon)| {
                    (
                        page,
                        label,
                        icon,
                        self.build_page(page, &q, page_w, window, cx),
                    )
                })
                .collect()
        });

        let scope = self.scope_button(cx).into_any_element();
        let search = self
            .search
            .update(cx, |search, cx| search.element_with_suffix(Some(scope), cx));

        panel::window_body(player, || {
            // Built ahead of the sidebar, which lists the sections of the pages unfolded in it.
            let mut titles = Vec::new();
            let mut shown = None;
            let page = match results.as_ref() {
                Some(_) => Vec::new(),
                None => {
                    let body = self.build_page(self.page, &q, page_w, window, cx);
                    if q.active() && body.hits() == 0 {
                        vec![Self::no_matches(&text)]
                    } else {
                        if !q.active() {
                            titles = body.titles();
                            if let Some(title) =
                                self.landing.get().and_then(|name| body.title_of(name))
                            {
                                self.landing.set(None);
                                if let Some(at) = body.index_of(&title) {
                                    self.scroll.scroll_to_top_of_item(at);
                                }
                                self.section = Some(title);
                                self.section_rest.set(None);
                            }

                            // A picked section is marked until the page moves.
                            let moved = self
                                .section_rest
                                .get()
                                .is_some_and(|rest| rest != self.scroll.offset().y);
                            if moved {
                                self.section = None;
                            }

                            shown = self
                                .section
                                .clone()
                                .filter(|picked| titles.contains(picked))
                                .or_else(|| titles.get(section_in_view(&self.scroll)).cloned());
                        }
                        body.into_sections(shown.as_ref())
                    }
                }
            };
            let listed: Vec<Page> = pages
                .iter()
                .map(|&(page, ..)| page)
                .filter(|page| !q.active() && self.unfolded.contains(page))
                .collect();
            let mut unfolded = Vec::with_capacity(listed.len());
            for page in listed {
                let titles = match page == self.page {
                    true => titles.clone(),
                    false => self.build_page(page, &q, page_w, window, cx).titles(),
                };
                unfolded.push((page, titles));
            }

            let sidebar = sidebar()
                .w(nav_w)
                .child(
                    div()
                        .on_mouse_down_out(cx.listener(|this, _, window, cx| {
                            if this.search.read(cx).is_focused(window, cx) {
                                window.focus(&this.focus);
                            }
                        }))
                        .child(search),
                )
                .child(settings_ui::nav_scroll(
                    "settings-nav",
                    &self.nav_scroll,
                    |nav| {
                        nav.children(pages.iter().enumerate().flat_map(
                            |(index, &(page, label, icon))| {
                                let empty = results
                                    .as_ref()
                                    .is_some_and(|results| results[index].3.hits() == 0);

                                let apart = page.holds_custom_content()
                                    && index.checked_sub(1).is_none_or(|before| {
                                        !pages[before].0.holds_custom_content()
                                    });
                                let current = self.page == page;
                                let open = unfolded.iter().find(|(open, _)| *open == page);
                                let children: Vec<AnyElement> = open
                                    .into_iter()
                                    .flat_map(|(_, titles)| titles)
                                    .map(|title| {
                                        let picked = current && shown.as_ref() == Some(title);
                                        let title = title.clone();
                                        settings_ui::tree_child(
                                            title.clone(),
                                            picked,
                                            move |this: &mut Self, window, cx| {
                                                this.jump_to(page, title.clone(), window, cx);
                                            },
                                            cx,
                                        )
                                        .into_any_element()
                                    })
                                    .collect();
                                // With its sections listed, the one in view carries the highlight.
                                let picked = current && children.is_empty();
                                let pick =
                                    move |this: &mut Self,
                                          window: &mut Window,
                                          cx: &mut Context<Self>| {
                                        if this.page == page {
                                            this.toggle_unfolded(page, cx);
                                        } else {
                                            this.open_page(page, window, cx);
                                            if !this.unfolded.contains(&page) {
                                                this.toggle_unfolded(page, cx);
                                            }
                                        }
                                    };
                                let row = settings_ui::tree_item(
                                    rox_i18n::t!(label),
                                    icon,
                                    page.has_sections().then_some(open.is_some()),
                                    picked,
                                    pick,
                                    cx,
                                )
                                .when(empty, |d| d.opacity(0.4));
                                apart
                                    .then(settings_ui::nav_divider)
                                    .map(IntoElement::into_any_element)
                                    .into_iter()
                                    .chain(std::iter::once(row.into_any_element()))
                                    .chain(children)
                            },
                        ))
                    },
                ))
                .child(self.sidebar_action(
                    rox_i18n::t!("settings-sidebar-settings-file"),
                    icons::FILE_TEXT,
                    settings_path,
                    cx,
                ))
                .child(self.sidebar_action(
                    rox_i18n::t!("settings-sidebar-data-folder"),
                    icons::FOLDER,
                    data_dir,
                    cx,
                ));

            let heading = results.is_none().then(|| {
                pages
                    .iter()
                    .find(|(page, ..)| *page == self.page)
                    .map(|&(_, label, _)| rox_i18n::t!(label))
            });
            let titled = heading.is_some();
            let page = match results {
                Some(results) => vec![self.search_results(&text, results, cx)],
                None => page,
            };

            div()
                .size_full()
                .track_focus(&self.focus)
                .on_modifiers_changed(cx.listener(
                    |this, event: &gpui::ModifiersChangedEvent, _, cx| {
                        this.record_modifiers(event.modifiers, cx)
                    },
                ))
                .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                    if !event.keystroke.modifiers.secondary() {
                        return;
                    }

                    if matches!(event.keystroke.key.as_str(), "f" | "l") {
                        window.focus(&this.search.read(cx).focus_handle(cx));
                    }
                }))
                .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                    rox_panel_api::windows::close_on_escape(event, &this.focus, window, cx);
                }))
                .flex()
                .flex_row()
                .bg(palette::bg_elevated())
                .text_color(palette::text_bright())
                .text_sm()
                .font_family(settings::app_font())
                .children(self.backdrop.layer(&self.now_art, window, cx))
                .child(sidebar)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .relative()
                        .bg(palette::bg_panel())
                        .flex()
                        .flex_col()
                        .children(heading.flatten().map(|heading| {
                            div()
                                .flex_none()
                                .px(tokens::SPACE_MD)
                                .py(tokens::SPACE_SM)
                                .text_xl()
                                .font_weight(gpui::FontWeight::BOLD)
                                .child(heading)
                        }))
                        .child(
                            div()
                                .flex_1()
                                .min_h_0()
                                .relative()
                                .child(
                                    div()
                                        .id("settings-page")
                                        .size_full()
                                        .flex()
                                        .flex_col()
                                        .gap(settings_ui::ISLAND_GAP)
                                        .overflow_y_scroll()
                                        .track_scroll(&self.scroll)
                                        .on_scroll_wheel(cx.listener(|_, _, _, cx| cx.notify()))
                                        .px(tokens::SPACE_MD)
                                        .pb(tokens::SPACE_MD)
                                        .when(!titled, |d| d.pt(tokens::SPACE_MD))
                                        .children(page.into_iter().map(|section| {
                                            // Kept at its own height, so the page scrolls.
                                            div().flex_none().child(section)
                                        })),
                                )
                                .child({
                                    let rest = self.section_rest.clone();
                                    let scroll = self.scroll.clone();
                                    gpui::canvas(
                                        |_, _, _| {},
                                        move |_, _, _, _| {
                                            if rest.get().is_none() {
                                                rest.set(Some(scroll.offset().y));
                                            }
                                        },
                                    )
                                    .absolute()
                                    .size_0()
                                })
                                .child(
                                    div()
                                        .absolute()
                                        .inset_0()
                                        .child(Scrollbar::vertical(&self.scroll)),
                                ),
                        ),
                )
                .children(self.subsonic_dialog(window, cx))
                .children(self.confirm_overlay(window, cx))
                .children(pass_prompt::overlay(self, window, cx))
                .into_any_element()
        })
    }
}

/// A row for a declared toggle. Label, search words and switch come from the declaration, and a
/// flip runs its whole change.
trait ToggleRow {
    fn toggle<S: Shard, P: 'static>(self, toggle: &'static Toggle<S>, cx: &mut Context<P>) -> Self;
}

impl ToggleRow for Rows<'_> {
    fn toggle<S: Shard, P: 'static>(self, toggle: &'static Toggle<S>, cx: &mut Context<P>) -> Self {
        let switch = panel::toggle(
            toggle.now(),
            move |_: &mut P, on, cx| {
                toggle.set(on, cx);
                cx.notify();
            },
            cx,
        );
        self.keyed(toggle.label, toggle.search, switch)
    }
}

#[cfg(test)]
mod tests {
    use super::{NAME_FLOOR, PAGES, Page, RowFit};
    use gpui::px;
    use rox_design::assets::icons;

    #[test]
    fn every_section_is_marked_on_the_way_to_the_end() {
        use super::section_at;

        // Six sections of 200 in a viewport of 600, so the page stops with the fourth on top.
        let bottoms = [200., 400., 600., 800., 1000., 1200.];
        assert_eq!(section_at(&bottoms, 600., 0., 600.), 0);
        assert_eq!(section_at(&bottoms, 600., 600., 600.), 5);

        let mut marked: Vec<usize> = (0..=600)
            .map(|scrolled| section_at(&bottoms, 600., scrolled as f32, 600.))
            .collect();
        assert!(marked.is_sorted());
        marked.dedup();
        assert_eq!(marked, [0, 1, 2, 3, 4, 5]);

        assert_eq!(section_at(&bottoms, 1200., 0., 0.), 0, "nothing to scroll");
        assert_eq!(section_at(&[], 600., 0., 0.), 0, "not laid out yet");
    }

    #[test]
    fn a_row_name_keeps_its_own_width_up_to_a_cap() {
        let rem = px(16.);
        let roomy = RowFit { tight: false };
        let tight = RowFit { tight: true };

        assert_eq!(roomy.name_floor(px(29.4), rem), px(30.));
        assert_eq!(roomy.name_floor(px(900.), rem), rem * NAME_FLOOR);
        assert_eq!(tight.name_floor(px(29.4), rem), px(30.));
        assert!(tight.name_floor(px(900.), rem) < roomy.name_floor(px(900.), rem));
    }

    fn label(page: Page) -> &'static str {
        match page {
            Page::Appearance => "settings-page-appearance",
            Page::Application => "settings-page-application",
            Page::Audio => "settings-page-audio",
            Page::Keymap => "settings-page-keymap",
            Page::Integrations => "settings-page-integrations",
            Page::Library => "settings-page-library",
            Page::Mcp => "settings-page-mcp",
            Page::Playback => "settings-page-playback",
            Page::Plugins => "settings-page-plugins",
            Page::Providers => "settings-page-providers",
            Page::Radio => "settings-page-radio",
            Page::Renderers => "settings-page-renderers",
            Page::Shader => "settings-page-shader",
            Page::Storage => "settings-page-storage",
            Page::Workspace => "settings-page-workspace",
            Page::Layout => "settings-page-layout",
        }
    }

    const ALL: &[Page] = &[
        Page::Appearance,
        Page::Application,
        Page::Audio,
        Page::Integrations,
        Page::Keymap,
        Page::Library,
        Page::Mcp,
        Page::Playback,
        Page::Plugins,
        Page::Providers,
        Page::Radio,
        Page::Renderers,
        Page::Shader,
        Page::Storage,
        Page::Workspace,
        Page::Layout,
    ];

    #[test]
    fn every_page_is_in_the_sidebar() {
        for &page in ALL {
            let label = label(page);
            assert!(
                PAGES.iter().any(|&(p, l, _)| p == page && l == label),
                "{label} is missing from the sidebar"
            );
        }
        assert_eq!(PAGES.len(), ALL.len(), "the sidebar has a stray entry");
    }

    #[test]
    fn the_custom_content_pages_are_workspace_layout_shader_plugins_and_renderers() {
        let custom: Vec<&str> = PAGES
            .iter()
            .filter(|&&(page, ..)| page.holds_custom_content())
            .map(|&(_, label, _)| label)
            .collect();
        assert_eq!(
            custom,
            [
                "settings-page-workspace",
                "settings-page-layout",
                "settings-page-shader",
                "settings-page-plugins",
                "settings-page-renderers",
            ]
        );
    }

    #[test]
    fn the_nav_sorts_rox_pages_alphabetically_then_lists_the_custom_content_pages() {
        let split = PAGES
            .iter()
            .position(|&(page, ..)| page.holds_custom_content())
            .expect("a custom content page");
        let (core, custom) = PAGES.split_at(split);
        assert!(
            custom.iter().all(|&(page, ..)| page.holds_custom_content()),
            "a rox page sits among the custom content pages"
        );

        let labels: Vec<String> = core.iter().map(|&(_, l, _)| l.to_lowercase()).collect();
        let mut want = labels.clone();
        want.sort();
        assert_eq!(labels, want, "the rox pages are out of alphabetical order");
    }

    #[test]
    fn the_panels_name_the_action_that_opens_this_window() {
        use gpui::Action as _;

        assert_eq!(
            crate::workspace::OpenSettings.name(),
            rox_panel_api::panel_settings::SETTINGS_ACTION
        );
    }

    #[test]
    fn the_shader_page_wears_the_blend_icon() {
        let entry = PAGES
            .iter()
            .find(|&&(_, label, _)| label == "settings-page-shader")
            .expect("a Shader page");
        assert_eq!(entry.2, icons::BLEND);
    }

    #[test]
    fn no_two_pages_share_an_icon() {
        for (index, &(_, label, icon)) in PAGES.iter().enumerate() {
            assert!(
                PAGES[index + 1..]
                    .iter()
                    .all(|&(_, _, other)| other != icon),
                "{label} shares its icon with a later page"
            );
        }
    }

    #[test]
    fn destructive_confirms() {
        use super::Pending;

        for pending in [
            Pending::OverwritePreset("a".into()),
            Pending::OverwriteWorkspace("a".into()),
            Pending::ClearEmbeddings("m".into()),
            Pending::ClearMeasuredBpm,
            Pending::ClearListens,
            Pending::RemoveSubsonic(1),
            Pending::RemovePlugin(rox_plugins::Kind::Plugin, "p".into()),
            Pending::UninstallPlugin {
                kind: rox_plugins::Kind::Renderer,
                id: "r".into(),
                package: false,
                data: None,
            },
            Pending::RemoveFolder("/music".into()),
            Pending::SetIntakeAgain,
            Pending::RemoveStation {
                url: "http://a".into(),
                name: "a".into(),
            },
            Pending::DeleteWorkspace("a".into()),
            Pending::DeletePreset("a".into()),
            Pending::DeletePanelPreset {
                scope: rox_core::settings::panel_presets::SaveScope::Global,
                name: "a".into(),
            },
            Pending::RemoveAsset {
                id: "a".into(),
                file: "a.png".into(),
            },
            Pending::RemoveLanguage {
                file: "rox-sv.ftl".into(),
                name: "a".into(),
            },
            Pending::DeleteDictionary(&rox_romanize::dictionary::IPADIC),
            Pending::DeleteFfmpeg { size: 1 },
            Pending::DeleteModel(&rox_acoustic::models::CATALOG[0]),
            Pending::ApplyOrder {
                kind: rox_library::order::Kind::Album,
                order: Default::default(),
                label: "a".into(),
                reach: Default::default(),
            },
            Pending::DeleteOrder {
                kind: rox_library::order::Kind::Album,
                name: "a".into(),
                by_hand: false,
            },
        ] {
            assert!(pending.destructive());
        }
    }
}
