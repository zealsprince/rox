use std::cell::Cell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, AnyWindowHandle, App, Axis, Bounds, Context, DismissEvent, Div, Entity, EntityId,
    ExternalPaths, FocusHandle, Focusable as _, FontFeatures, Global, KeyDownEvent, Modifiers,
    ModifiersChangedEvent, MouseButton, PathPromptOptions, Pixels, Point, ScrollHandle,
    SharedString, Subscription, Task, WeakEntity, Window, WindowBounds, actions, canvas, div,
    overlay_phase, prelude::*, px, svg,
};
use rox_design::palette::deferred;
use rox_dock::{
    DockArea, DockAreaState, DockEvent, DockItem, Panel as _, PanelInfo, PanelView, StackPanel,
    TabPanel, ToggleZoom, register_panel,
};
use rox_library::cue::TrackKey;

use gpui::rgba;
use gpui_component::Icon;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{PopupMenu, SubmenuAim};
use gpui_component::scroll::Scrollbar;

use crate::command_palette::CommandPalette;
use crate::composite;
use crate::goto_dialog::GoTo;
use crate::integrations::media_controls::MediaSession;
use crate::integrations::placement;
use crate::integrations::tray;
use crate::panel_catalog::{self as catalog, PanelDef, PanelPlacement, PanelSection};
use crate::panel_presets;
use crate::panels::canvas::CanvasPanel;
use crate::panels::controls::ControlsPanel;
use crate::panels::drawer::DrawerPanel;
use crate::panels::group::GroupPanel;
use crate::panels::menu::{MenuConfig, MenuPanel};
use crate::panels::navigation::NavigationPanel;
use crate::panels::overlay::OverlayPanel;
use crate::panels::popover::PopoverPanel;
use crate::panels::queue_widget::QueueWidgetPanel;
use crate::panels::slide::SlidePanel;
use crate::panels::window_controls::{ControlItem, WindowControlsConfig, WindowControlsPanel};
use crate::pass_prompt;
use crate::quick_play::QuickPlay;
use rox_core::settings::declared;
use rox_core::settings::panel_presets::SaveScope;
use rox_core::settings::{
    self, GainModeSetting, LastTrack, LayoutEdit, LayoutPlacement, LayoutSize, NamedLayout,
    PanelPreset, PostShaderConfig, QueueState, QueuedFrom, QueuedTrack, Settings, ShuffleMode,
    WindowOrigin, WindowState, layouts,
};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_api::actions::{
    CloseWindow, FocusSearch, JumpToPlaying, SeekBackward, SeekForward, TogglePlayback,
};
use rox_panel_api::openers::{PresetApply, Rebuilt};
use rox_panel_api::panel::{self, AppState, Jumps, TabHosts, Tone};
use rox_panel_api::query::shared_query::SharedQuery;
use rox_panel_api::toast::Toast;
use rox_panel_api::track_ui::track_drag::PlayDrag;
use rox_panel_kit::ui::dialog_card;
use rox_panels::art::{ArtConfig, ArtPanel};
use rox_panels::artist_grid::{ArtistGridConfig, ArtistGridPanel};
use rox_panels::biography::BiographyPanel;
use rox_panels::bookmarks::BookmarksPanel;
use rox_panels::cover::CoverArtPanel;
use rox_panels::drag_anchor::DragAnchorPanel;
use rox_panels::eq_widget::EqWidgetPanel;
use rox_panels::filter::{FilterConfig, FilterPanel};
use rox_panels::folder_tree::FolderTreePanel;
use rox_panels::genre_grid::{GenreGridConfig, GenreGridPanel};
use rox_panels::greeting::GreetingPanel;
use rox_panels::grid::{GridConfig, GridPanel};
use rox_panels::health_widget::HealthWidgetPanel;
use rox_panels::history::HistoryPanel;
use rox_panels::library::{LibraryConfig, LibraryPanel};
use rox_panels::lyrics::LyricsPanel;
use rox_panels::metadata::MetadataPanel;
use rox_panels::milkdrop::MilkdropPanel;
use rox_panels::oscilloscope::OscilloscopePanel;
use rox_panels::output::OutputPanel;
use rox_panels::playlists::PlaylistsPanel;
use rox_panels::queue::QueuePanel;
use rox_panels::search::{SearchConfig, SearchPanel};
use rox_panels::shader::ShaderPanel;
use rox_panels::source_browser::{self, SourceBrowserConfig, SourceBrowserPanel};
use rox_panels::source_tree::SourceTreePanel;
use rox_panels::spacer::SpacerPanel;
use rox_panels::spectrogram::SpectrogramPanel;
use rox_panels::spectrum::SpectrumPanel;
use rox_panels::stations::StationsPanel;
use rox_panels::stats_widget::StatsWidgetPanel;
use rox_panels::status::LibraryTotals;
use rox_panels::status::StatusPanel;
use rox_panels::theme_toggle::ThemeTogglePanel;
use rox_panels::transport::{SeekStripPanel, TrackInfoPanel, TransportPanel, VolumePanel};
use rox_panels::vu::VuPanel;
use rox_panels::waveform::WaveformPanel;
use rox_services::backdrop::{NowPlayingArt, WindowBackdrop};
use rox_services::capture::Capture;
use rox_services::catalog::{Library, LibraryEvent};
use rox_services::cues::Cues;
use rox_services::discord_presence::DiscordPresence;
use rox_services::history::{History, HistoryEvent};
use rox_services::lastfm::Scrobbler;
use rox_services::librefm::LibreFm;
use rox_services::listenbrainz::ListenBrainz;
use rox_services::lyrics_lookup::{LyricsLookup, LyricsSaved};
use rox_services::player::{AbState, Player};
use rox_services::portraits::Portraits;
use rox_services::radio::Radio;
use rox_services::selection::{Selection, SelectionEvent};
use rox_services::session_restore::{self, Saved};
use rox_services::thumbs::Thumbs;
use rox_viz::signal::{Route, SignalHub};

pub(crate) mod closed;
pub(crate) mod menubar;
pub(crate) mod native_menu;

pub(crate) use closed::ReopenClosedPanel;
mod init;
pub(crate) use init::*;
mod layout;
mod modals;
use modals::*;
pub(crate) use modals::{frame_size, modal_top};
mod launcher;
mod mini;
pub(crate) use mini::*;
mod drop;
use drop::*;
mod panels;
pub(crate) use panels::*;
mod actions;
pub(crate) use actions::*;
mod layout_dialog;
use layout_dialog::*;
mod post_shader;
pub(crate) use post_shader::*;
mod menu_model;
pub(crate) use menu_model::*;
mod orders;
pub(crate) use orders::*;

const MENU_BAR_H: f32 = 30.0;

const ALT_TAP_MAX: Duration = Duration::from_millis(400);

const ALT_DOUBLE_TAP: Duration = Duration::from_millis(500);

use rox_panel_api::windows::OpenWorkspace;
use rox_panel_api::windows::{WorkspaceWindows, note_activated};
use rox_panel_kit::PlaceholderKey as _;

fn typed_workspace(workspace: &gpui::AnyWeakEntity) -> Option<Entity<Workspace>> {
    workspace.upgrade()?.downcast::<Workspace>().ok()
}

/// Every running player and library: one per workspace window, plus the one the tray holds while
/// no window is open. Each once, by player.
pub(crate) fn running_states(cx: &App) -> Vec<AppState> {
    let mut states: Vec<AppState> = cx
        .try_global::<WorkspaceWindows>()
        .map(|windows| {
            windows
                .open
                .iter()
                .filter_map(|open| typed_workspace(&open.workspace))
                .map(|workspace| workspace.read(cx).state.clone())
                .collect()
        })
        .unwrap_or_default();
    states.extend(crate::integrations::tray::held_state(cx));

    let mut seen = Vec::new();
    states.retain(|state| {
        let id = state.player.entity_id();
        let first = !seen.contains(&id);
        seen.push(id);
        first
    });
    states
}

/// Every quit ends here, including the ones that never reach a workspace: a signal, the tray, or
/// the Quit key pressed in a settings window. So the session and layout are written here.
fn persist_open_workspaces(cx: &mut App) {
    let open: Vec<_> = cx
        .try_global::<WorkspaceWindows>()
        .map(|windows| {
            windows
                .open
                .iter()
                .map(|open| (open.handle, open.workspace.clone()))
                .collect()
        })
        .unwrap_or_default();

    for (handle, workspace) in open {
        let Some(workspace) = typed_workspace(&workspace) else {
            continue;
        };

        let _ = handle.update(cx, |_, window, cx| {
            workspace.update(cx, |this, cx| this.persist(window, cx));
        });
    }
}

pub(crate) fn apply_decorations(cx: &mut App) {
    native_menu::rebuild(cx);

    // Deferred: a window already on the update stack can't be updated, and the re-entrant
    // update silently keeps the old chrome.
    cx.defer(|cx| {
        let workspaces = workspace_handles(cx);

        let main = settings::window_decorations();
        let child = settings::child_window_decorations();
        for handle in cx.windows() {
            if rox_panel_api::share::mirror_window(handle.window_id()) {
                continue;
            }
            if workspaces.contains(&handle) {
                handle
                    .update(cx, |_, window, _| window.request_decorations(main))
                    .ok();
                continue;
            }

            handle
                .update(cx, |_, window, _| {
                    let bare = matches!(
                        window.window_decorations(),
                        gpui::Decorations::Client { .. }
                    );
                    if bare != matches!(child, gpui::WindowDecorations::Client) {
                        window.request_decorations(child);
                    }
                })
                .ok();
        }

        cx.refresh_windows();
    });
}

fn workspace_handles(cx: &mut App) -> Vec<AnyWindowHandle> {
    cx.default_global::<WorkspaceWindows>()
        .open
        .iter()
        .map(|w| w.handle)
        .collect()
}

pub(crate) fn refresh_all_windows(cx: &mut App) {
    cx.refresh_windows();
}

pub(crate) fn apply_resize_border(cx: &mut App) {
    cx.defer(|cx| {
        let on = settings::resize_border();
        for handle in cx.windows() {
            if rox_panel_api::share::mirror_window(handle.window_id()) {
                continue;
            }
            handle
                .update(cx, |_, window, _| window.set_resize_border(on))
                .ok();
        }
    });
}

/// Brings the main windows to the UI scale. The rest stay at 100%.
pub(crate) fn apply_ui_scale(cx: &mut App) {
    cx.defer(|cx| {
        let open: Vec<_> = cx
            .default_global::<WorkspaceWindows>()
            .open
            .iter()
            .filter_map(|w| Some((w.handle, typed_workspace(&w.workspace)?)))
            .collect();
        for (handle, workspace) in open {
            handle
                .update(cx, |_, window, cx| {
                    workspace.update(cx, |workspace, cx| workspace.rescale(window, cx))
                })
                .ok();
        }

        // The settings row and any button showing double size.
        cx.refresh_windows();
    });
}

pub(crate) fn apply_window_background(cx: &mut App) {
    cx.defer(|cx| {
        let workspaces = workspace_handles(cx);
        for handle in cx.windows() {
            if rox_panel_api::share::mirror_window(handle.window_id()) {
                continue;
            }

            let appearance = palette::window_appearance(workspaces.contains(&handle));
            handle
                .update(cx, |_, window, _| {
                    window.set_background_appearance(appearance)
                })
                .ok();
        }

        cx.refresh_windows();
    });
}

struct CaptureService(#[allow(dead_code)] Entity<Capture>);

impl Global for CaptureService {}

fn start_capture(player: &Entity<Player>, library: &Entity<Library>, cx: &mut App) {
    if cx.has_global::<CaptureService>() {
        return;
    }

    let capture = cx.new(|cx| Capture::new(player, library, cx));
    cx.set_global(CaptureService(capture));
}

pub(crate) fn close_workspace_window(
    workspace: Option<Entity<Workspace>>,
    window: &mut Window,
    cx: &mut App,
) {
    let handle = window.window_handle();
    let open = cx.default_global::<WorkspaceWindows>();
    open.open.retain(|w| w.handle != handle);
    let last = open.open.is_empty();
    let quits = tray::closing_quits(last, settings::quit_to_tray(), tray::resident(cx));
    let stay = last && !quits && workspace.is_some();
    let mut media = None;
    if let Some(ws) = workspace {
        let player = ws.read(cx).state.player.entity_id();
        let state = stay.then(|| ws.read(cx).state.clone());
        ws.update(cx, |this, cx| {
            this.persist(window, cx);
            // souvlaki's D-Bus name is per-process: release it before a survivor re-registers.
            media = this.take_media();
        });
        match state {
            // Windows' SMTC is bound to the window handle it registered against.
            Some(state) => tray::hold(
                state,
                media.take().filter(|_| !cfg!(target_os = "windows")),
                cx,
            ),
            None => palette::forget(player, cx),
        }
    }

    placement::forget(window, cx);

    let had_media = media.take().is_some();

    if had_media
        && !last
        && let Some((handle, ws)) = cx
            .default_global::<WorkspaceWindows>()
            .open
            .first()
            .map(|w| (w.handle, typed_workspace(&w.workspace)))
    {
        let _ = handle.update(cx, |_, window, cx| {
            if let Some(ws) = ws {
                ws.update(cx, |this, cx| this.install_media(window, cx));
            }
        });
    }

    if last && !stay {
        cx.quit();
    }
}

fn close_active_window(cx: &mut App) {
    let Some(handle) = cx.active_window() else {
        return;
    };
    // Defer out of key dispatch: this window is mid-update, so updating it again is refused.
    cx.defer(move |cx| {
        let _ = handle.update(cx, |_, window, cx| {
            if is_workspace_window(window, cx) {
                let last = cx.default_global::<WorkspaceWindows>().open.len() <= 1;
                let would_quit =
                    tray::closing_quits(last, settings::quit_to_tray(), tray::resident(cx));
                if !would_quit {
                    let workspace = workspace_for_window(window, cx).and_then(|ws| ws.upgrade());
                    close_workspace_window(workspace, window, cx);
                    window.remove_window();
                }
            } else {
                window.remove_window();
            }
        });
    });
}

/// The saved session is read off the UI thread and lands on the player when it's back. The
/// player holds presses meanwhile, and the saved session stays on disk until it resolves.
fn restore_session(state: &AppState, saved: Saved, cx: &mut App) {
    state.player.update(cx, |player, _| player.begin_restore());

    // The read waits on a worker for the library's own open to settle, so it never races a
    // migration or a lock, and starts the moment the schema is current.
    let db_path = state.library.read(cx).db_path();
    let player = state.player.downgrade();
    cx.spawn(async move |cx| {
        let restored = cx
            .background_executor()
            .spawn(session_restore::resolve_after_open(db_path, saved))
            .await;
        player
            .update(cx, |player, cx| player.land_restore(restored, cx))
            .ok();
    })
    .detach();
}

pub(crate) fn play_launch_paths(
    state: &AppState,
    mode: rox_library::open_files::LaunchMode,
    paths: Vec<PathBuf>,
    cx: &mut App,
) {
    if paths.is_empty() {
        return;
    }

    let keys: Vec<TrackKey> = paths.into_iter().map(TrackKey::from).collect();
    state.player.update(cx, |player, cx| match mode {
        // One file opened is one track. More of them, or a folder's, are played as they are.
        rox_library::open_files::LaunchMode::Play if keys.len() > 1 => player.play_whole(keys, cx),

        rox_library::open_files::LaunchMode::Play => player.play(keys, cx),

        rox_library::open_files::LaunchMode::Enqueue => player.enqueue(keys, cx),
    });
}

fn loose_keys(paths: Vec<PathBuf>) -> Vec<TrackKey> {
    rox_library::open_files::resolve_audio_paths(paths)
        .into_iter()
        .map(TrackKey::from)
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShaderNotice {
    Told,
    Ask,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ApplyShaders {
    Wear,
    Skip,
}

pub(crate) fn apply_workspace_to_front(name: &str, cx: &mut App) {
    let found = cx
        .default_global::<WorkspaceWindows>()
        .open
        .iter()
        .find_map(|w| Some((w.handle, typed_workspace(&w.workspace)?)));
    if let Some((handle, ws)) = found {
        let name = name.to_string();
        let _ = handle.update(cx, |_, window, cx| {
            ws.update(cx, |ws, cx| {
                ws.apply_workspace(&name, ApplyShaders::Wear, ShaderNotice::Ask, window, cx)
            });
        });
    }
}

pub(crate) fn reload_live_look_in_front(
    look: &rox_core::settings::LookState,
    was: &rox_core::settings::LookState,
    cx: &mut App,
) {
    let found = cx
        .default_global::<WorkspaceWindows>()
        .open
        .iter()
        .find_map(|w| Some((w.handle, typed_workspace(&w.workspace)?)));
    if let Some((handle, ws)) = found {
        let _ = handle.update(cx, |_, window, cx| {
            ws.update(cx, |ws, cx| {
                ws.reload_live_look(look, Some(was), window, cx)
            });
        });
    }
}

pub(crate) fn is_workspace_window(window: &Window, cx: &mut App) -> bool {
    let handle = window.window_handle();
    cx.default_global::<WorkspaceWindows>()
        .open
        .iter()
        .any(|w| w.handle == handle)
}

pub(crate) fn workspace_for_window(window: &Window, cx: &App) -> Option<WeakEntity<Workspace>> {
    workspace_for_handle(window.window_handle(), cx)
}

pub(crate) fn workspace_for_handle(
    handle: AnyWindowHandle,
    cx: &App,
) -> Option<WeakEntity<Workspace>> {
    let entry = cx
        .try_global::<WorkspaceWindows>()?
        .open
        .iter()
        .find(|w| w.handle == handle)?;
    Some(typed_workspace(&entry.workspace)?.downgrade())
}

/// A popped-out window holds no workspace to raise the prompt in, so the front one does.
pub(crate) fn open_quick_play(query: String, window: &mut Window, cx: &mut App) {
    if let Some(ws) = workspace_for_window(window, cx).and_then(|ws| ws.upgrade()) {
        ws.update(cx, |ws, cx| ws.show_quick_play(&query, window, cx));
        return;
    }

    with_front_workspace(cx, move |ws, window, cx| {
        window.activate_window();
        ws.show_quick_play(&query, window, cx);
    });
}

/// Raises the command palette with `query` in it, in place of the search when that's up.
pub(crate) fn open_command_palette(query: String, window: &mut Window, cx: &mut App) {
    // Deferred: the search it replaces is the one asking.
    window.defer(cx, move |window, cx| {
        let Some(ws) = workspace_for_window(window, cx).and_then(|ws| ws.upgrade()) else {
            return;
        };
        ws.update(cx, |ws, cx| ws.show_palette(&query, window, cx));
    });
}

/// Bump on incompatible panel or schema changes; a dump from another version is ignored.
pub(crate) const LAYOUT_VERSION: usize = 1;

const SAVE_DEBOUNCE: Duration = Duration::from_millis(500);

const TRANSPORT_ROW_H: f32 = 120.0;

const SEARCH_BAR_H: f32 = 52.0;

pub enum WorkspaceStart {
    Restore,
    Empty,
    Preset(String),
}

pub struct Workspace {
    open_menu: Option<usize>,
    menubar_keys: bool,
    menu_top: usize,
    /// The pointer moved over the collapsed list last, so its keyboard cursor is hidden.
    menu_pointing: bool,
    /// A menu has opened from the collapsed list, so the next one needn't wait as long.
    menu_browsing: bool,
    menu_slot: Option<menubar::NavSlot>,
    menu_sub_slot: Option<usize>,
    menu_group_slot: Option<usize>,
    open_submenu: Option<usize>,
    /// Read as a flyout opens, so the layouts flyout renders without touching settings.
    menu_layouts: Vec<String>,
    open_subgroup: Option<usize>,
    menu_surfaces: [Option<Bounds<Pixels>>; 3],
    /// Menu aim, indexed by the level of the flyout aimed at.
    menu_aims: [SubmenuAim; 4],
    menubar_collapsed: bool,
    menubar_need_w: Pixels,
    menubar_bounds: Option<Bounds<Pixels>>,
    menu_root: bool,
    menu_viewport_w: Pixels,
    menu_viewport_h: Pixels,
    menu_scrolls: [ScrollHandle; 4],
    launcher_scroll: ScrollHandle,
    status_menu: Option<(Point<Pixels>, Entity<PopupMenu>, Subscription)>,
    pointer_down: bool,
    alt_tap: menubar::AltTap,
    /// gpui dispatches a bound chord's action without reaching the key listeners, so this is
    /// where an Alt chord stops counting as a tap.
    _alt_chords: Subscription,
    menubar_pinned: bool,
    menubar_touched: bool,
    bar_stands_in: bool,
    pub(crate) state: AppState,
    focus: FocusHandle,
    dock: Entity<DockArea>,
    stack: Entity<StackPanel>,
    center_tabs: Entity<TabPanel>,
    bottom_stack: Entity<StackPanel>,
    save_task: Option<Task<()>>,
    layout_error: Option<SharedString>,
    primary_layout: Option<String>,
    mini_layout: Option<String>,
    active_layout: Option<String>,
    /// The window's size when a layout that carries none took it.
    given_size: Option<LayoutSize>,
    cut_size: Option<CutSize>,
    pinned: bool,
    layout_dialog: Option<LayoutDialog>,
    dialog_focus: FocusHandle,
    _layout_input: Option<Subscription>,
    focus_before_dialog: Option<FocusHandle>,
    prompt: Option<pass_prompt::Prompt>,
    pass_focus: FocusHandle,
    value_edit: panel::ValueEdit,
    quick_play: Option<Entity<QuickPlay>>,
    palette: Option<Entity<CommandPalette>>,
    _palette_events: Option<Subscription>,
    /// What had the focus before the search or the command palette took it.
    focus_before: Option<FocusHandle>,
    drop_reveal: Option<DropReveal>,
    _quick_play_dismissed: Option<Subscription>,
    goto: Option<Entity<GoTo>>,
    _goto_dismissed: Option<Subscription>,
    queue_modal: Option<Entity<QueuePanel>>,
    backdrop: WindowBackdrop,
    titled_track: Option<TrackKey>,
    titled_live_rev: Option<u64>,
    _layout_changed: Subscription,
    _focus_lost: Subscription,
    _player_changed: Subscription,
    _clock_ticked: Subscription,
    _library_changed: Subscription,
    selection_status: Option<(usize, Option<u64>)>,
    /// The library's totals, counted when the menubar first shows more than its tracks and
    /// dropped when the library changes.
    library_totals: Cell<Option<LibraryTotals>>,
    _selection_changed: Subscription,
    _history_changed: Subscription,
    _backdrop_changed: Subscription,
    _window_activated: Subscription,
    media: Option<Entity<MediaSession>>,
    post_shader: Option<PostShaderDriver>,
}

fn tabs_item(
    panels: Vec<Arc<dyn PanelView>>,
    weak_dock: &WeakEntity<DockArea>,
    window: &mut Window,
    cx: &mut App,
) -> (DockItem, Entity<TabPanel>) {
    let item = DockItem::tabs(panels, weak_dock, window, cx);
    let view = match &item {
        DockItem::Tabs { view, .. } => view.clone(),
        _ => unreachable!("DockItem::tabs builds a Tabs item"),
    };
    (item, view)
}

fn split_view(item: &DockItem) -> Entity<StackPanel> {
    match item {
        DockItem::Split { view, .. } => view.clone(),
        _ => unreachable!("split_with_sizes builds a Split item"),
    }
}

fn empty_layout(
    weak_dock: &WeakEntity<DockArea>,
    window: &mut Window,
    cx: &mut App,
) -> (
    DockItem,
    Entity<StackPanel>,
    Entity<TabPanel>,
    Entity<StackPanel>,
) {
    let (center, center_tabs) = empty_center(weak_dock, window, cx);
    let stack = split_view(&center);
    let bottom_stack = cx.new(|cx| StackPanel::new(Axis::Horizontal, window, cx));
    (center, stack, center_tabs, bottom_stack)
}

pub(crate) fn empty_center(
    weak_dock: &WeakEntity<DockArea>,
    window: &mut Window,
    cx: &mut App,
) -> (DockItem, Entity<TabPanel>) {
    let (tabs, center_tabs) = tabs_item(Vec::new(), weak_dock, window, cx);
    let center = DockItem::split_with_sizes(
        Axis::Vertical,
        vec![tabs],
        vec![None],
        weak_dock,
        window,
        cx,
    );
    (center, center_tabs)
}

fn layout_views(
    item: &DockItem,
) -> (
    Entity<StackPanel>,
    Option<Entity<TabPanel>>,
    Option<Entity<StackPanel>>,
) {
    let DockItem::Split { view, items, .. } = item else {
        unreachable!("a restored root stack is a Split item");
    };
    let center_tabs = items.iter().find_map(|child| match child {
        DockItem::Tabs { view, .. } => Some(view.clone()),
        _ => None,
    });
    let bottom = items.iter().rev().find_map(|child| match child {
        DockItem::Split { axis, view, .. } if *axis == Axis::Horizontal => Some(view.clone()),
        _ => None,
    });
    (view.clone(), center_tabs, bottom)
}

pub struct Adopted {
    pub state: AppState,
    pub media: Option<Entity<MediaSession>>,
}

impl pass_prompt::Host for Workspace {
    fn prompt(&self) -> Option<&pass_prompt::Prompt> {
        self.prompt.as_ref()
    }

    fn prompt_mut(&mut self) -> &mut Option<pass_prompt::Prompt> {
        &mut self.prompt
    }

    fn value_edit(&self) -> &panel::ValueEdit {
        &self.value_edit
    }

    #[allow(clippy::misnamed_getters)]
    fn dialog_focus(&self) -> &FocusHandle {
        &self.pass_focus
    }
}

impl Workspace {
    pub fn new(
        start: WorkspaceStart,
        adopt: Option<Adopted>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let adopted = adopt.is_some();
        let (adopt, adopt_media) = match adopt {
            Some(adopt) => (Some(adopt.state), adopt.media),
            None => (None, None),
        };
        let state = adopt.unwrap_or_else(|| {
            let player = cx.new(Player::new);
            let feed = player.read(cx).feed();
            let library = cx.new(Library::new);

            crate::settings::notices::follow(window.window_handle(), cx);
            crate::workspaces::offer_refresh_undo(window.window_handle(), cx);
            crate::integrations::taskbar::follow(&library, cx);
            crate::embeddings::follow(&library, cx);
            crate::replaygain_job::follow(&library, cx);
            crate::tempo_job::follow(&library, cx);
            crate::canvas::spectrum::follow(&player, cx);
            rox_services::plugin_favourites::follow(&library, cx);
            rox_services::sources::follow_library(&library, cx);
            rox_services::sources::sync_at_launch(&library, cx);
            offer_fresh_library(&library, &player, cx);
            toast_failed_writes(&library, cx);
            crate::commands::watch(&library, cx);
            toast_play_failures(&player, cx);
            follow_library_roots(&library, &player, cx);

            let thumbs = cx.new(|cx| Thumbs::new(&library, cx));
            let radio = cx.new(|cx| Radio::new(&player, &library, &thumbs, cx));

            start_capture(&player, &library, cx);

            rox_services::plugins::start(library.clone(), player.clone(), cx);

            rox_services::plugins::after_apply(|cx| {
                native_menu::rebuild(cx);
                crate::canvas::target::renderers_moved(cx);
            });
            let lyrics_lookup = cx.new(|cx| LyricsLookup::new(&player, &library, cx));
            App::subscribe(cx, &lyrics_lookup, {
                let library = library.clone();
                move |_, saved: &LyricsSaved, cx| {
                    crate::lyrics::saved(&saved.0, &library, cx);
                }
            })
            .detach();

            let scrobbler = cx.new(|cx| Scrobbler::new(&player, &library, &radio, cx));
            rox_services::sources::follow_plays(&scrobbler, cx);
            let discord = cx.new(|cx| DiscordPresence::new(&player, &library, cx));
            let listenbrainz = cx.new(|cx| ListenBrainz::new(&scrobbler, cx));
            let librefm = cx.new(|cx| LibreFm::new(&scrobbler, cx));
            AppState {
                now_art: cx
                    .new(|cx| NowPlayingArt::new(player.clone(), &radio, &thumbs, &library, cx)),
                thumbs,
                portraits: cx.new(|_| Portraits::default()),
                history: cx.new(|cx| History::new(&scrobbler, cx)),
                radio,
                lyrics_lookup,
                scrobbler,
                listenbrainz,
                librefm,
                discord,
                library,
                player,
                selection: cx.new(|cx| Selection::new(cx)),
                cues: cx.new(|_| Cues::default()),
                query: cx.new(|_| SharedQuery::default()),
                tab_hosts: cx.new(|_| TabHosts::default()),
                jumps: cx.new(|_| Jumps),
                signals: Arc::new(rox_viz::signal::SignalHub::with_feed(
                    Settings::load().look.bundle.signals,
                    feed,
                )),
            }
        });
        let focus = cx.focus_handle();
        window.focus(&focus);

        let settings = Settings::load();

        let primary_layout = settings.look.bundle.primary_layout.clone();
        let mini_layout = settings.look.bundle.mini_layout.clone();

        let active_layout = match &start {
            WorkspaceStart::Restore => settings.look.active_layout.clone(),
            WorkspaceStart::Preset(name) => Some(name.clone()),
            WorkspaceStart::Empty => None,
        };

        let is_primary = cx.default_global::<WorkspaceWindows>().open.is_empty();

        if settings.restore_last_track
            && is_primary
            && !adopted
            && let Some(saved) = Saved::of(&settings.session)
        {
            restore_session(&state, saved, cx);
        }

        // Deferred through a spawn: this constructor runs inside the window's own open.
        if is_primary && settings::first_run() {
            cx.spawn(async move |this, cx| {
                this.update(cx, |this, cx| {
                    crate::startup::welcome_window::open_for_first_run(this.state.clone(), cx);
                })
                .ok();
            })
            .detach();
        }

        let dock = cx.new(|cx| DockArea::new("rox", Some(LAYOUT_VERSION), window, cx));
        let weak_dock = dock.downgrade();

        register_panels(&state, cx.entity().downgrade(), cx);

        let source = match &start {
            WorkspaceStart::Restore => settings.look.layout.clone(),
            WorkspaceStart::Preset(name) => {
                rox_core::settings::layouts::resolve(&settings, name).map(|preset| preset.dump)
            }
            WorkspaceStart::Empty => None,
        };

        let expected = source.is_some() || matches!(start, WorkspaceStart::Preset(_));
        let restored = source
            .and_then(|value| serde_json::from_value::<DockAreaState>(value).ok())
            .filter(|dump| {
                dump.version == Some(LAYOUT_VERSION)
                    && matches!(dump.center.info, PanelInfo::Stack { .. })
            })
            .map(|dump| dump.center.to_item(weak_dock.clone(), window, cx));
        let layout_error = (restored.is_none() && expected).then(|| {
            let message = match &start {
                WorkspaceStart::Preset(_) => {
                    rox_i18n::t!("workspace-layout-preset-restore-failed")
                }
                _ => rox_i18n::t!("workspace-layout-restore-failed"),
            };
            log::warn!("workspace: {message}");
            message
        });

        let (center, stack, center_tabs, bottom_stack) = match restored {
            Some(item) => {
                let (stack, tabs, bottom) = layout_views(&item);

                let tabs = tabs.unwrap_or_else(|| tabs_item(Vec::new(), &weak_dock, window, cx).1);
                let bottom = bottom
                    .unwrap_or_else(|| cx.new(|cx| StackPanel::new(Axis::Horizontal, window, cx)));
                (item, stack, tabs, bottom)
            }

            None => empty_layout(&weak_dock, window, cx),
        };

        let _layout_changed =
            cx.subscribe_in(&dock, window, |this, _, event: &DockEvent, window, cx| {
                if matches!(event, DockEvent::LayoutChanged) {
                    if this.layout_error.is_some() && !this.dock_is_empty(cx) {
                        this.layout_error = None;
                    }
                    this.save_layout_soon(window, cx);

                    // A closed panel takes the focus with it, and then no workspace key lands.
                    cx.on_next_frame(window, |this, window, cx| {
                        if window.focused(cx).is_none() {
                            window.focus(&this.focus);
                        }
                    });
                }
            });

        // Another view or workspace takes the focused panel off screen with its handle still
        // set, and then no workspace key lands.
        let _focus_lost = cx.on_focus_lost(window, |this, window, _| window.focus(&this.focus));

        let _library_changed = cx.observe(&state.library, |this, _, cx| {
            this.titled_track = None;

            if this.state.library.read(cx).busy().is_none() {
                this.library_totals.set(None);
                this.refresh_selection_status(cx);
            }
            cx.notify();
        });
        let _selection_changed =
            cx.subscribe(&state.selection, |this, _, _: &SelectionEvent, cx| {
                this.refresh_selection_status(cx);
                cx.notify();
            });
        let _player_changed = cx.observe_in(&state.player, window, |this, _, window, cx| {
            this.refresh_title(window, cx);
            this.publish_tray(cx);

            let playing = this.state.player.read(cx).is_playing();
            native_menu::sync_playback(&this.state.player, cx);

            if crate::backdrop_visual::enabled()
                && crate::backdrop_visual::note_playing(this.state.player.entity_id(), playing)
            {
                crate::backdrop_visual::wake(cx);
            }
        });

        let _clock_ticked =
            rox_services::player::observe_clock(&state.player, cx, |this, _, cx| {
                if let Some(driver) = this.post_shader.as_mut().filter(|d| d.active) {
                    driver.pace.notify(rox_panel_api::pace::fps(None), cx);
                }
            });
        let _history_changed = cx.subscribe(&state.history, |this, _, event: &HistoryEvent, cx| {
            let HistoryEvent::Recorded { track_id, claimed } = *event;
            this.state.library.update(cx, |library, cx| {
                library.record_play(track_id, cx);

                if claimed {
                    library.reload_plays(cx);
                    cx.emit(LibraryEvent::PlaylistsChanged);
                }
            });
        });
        let _backdrop_changed = cx.observe(&state.now_art, |_, _, cx| cx.notify());

        let _window_activated = cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                note_activated(window.window_handle(), cx);
                rox_services::plugins::refresh_on_focus(&this.state.library, cx);

                crate::integrations::motion::reread(cx);
            }
        });
        let _alt_chords = cx.observe_keystrokes(|this, _, _, _| this.cancel_alt_tap());
        let weak_self = cx.entity().downgrade();
        let registry = cx.default_global::<WorkspaceWindows>();
        let opened = registry.next_opened;
        registry.next_opened += 1;

        registry.open.insert(
            0,
            OpenWorkspace {
                handle: window.window_handle(),
                workspace: weak_self.into(),
                state: state.clone(),
                opened,
            },
        );
        let this = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            close_workspace_window(this.upgrade(), window, cx);
            true
        });

        dock.update(cx, |dock, cx| {
            dock.set_center(center, window, cx);
            dock.set_toggle_button_visible(false, cx);

            let state = state.clone();
            dock.on_middle_drag_out(move |panel, _, _, cx| {
                rox_panel_api::panel::pop_out_view(panel, state.clone(), cx);
            });
        });

        if is_primary && !adopted {
            crate::integrations::ipc::serve(&state, cx);
            crate::integrations::broadcast::start(&state, cx);
            crate::workspaces::watch(cx);
        }

        let media = if is_primary {
            adopt_media.or_else(|| MediaSession::new(state.clone(), window, cx))
        } else {
            None
        };

        let mut this = Workspace {
            open_menu: None,
            menubar_keys: false,
            menu_top: 0,
            menu_pointing: false,
            menu_browsing: false,
            menu_slot: None,
            menu_sub_slot: None,
            menu_group_slot: None,
            open_submenu: None,
            menu_layouts: Vec::new(),
            open_subgroup: None,
            menu_surfaces: [None; 3],
            menu_aims: Default::default(),
            menubar_collapsed: false,
            menubar_need_w: Pixels::ZERO,
            menubar_bounds: None,
            menu_root: false,
            menu_viewport_w: Pixels::ZERO,
            menu_viewport_h: Pixels::ZERO,
            menu_scrolls: std::array::from_fn(|_| ScrollHandle::new()),
            launcher_scroll: ScrollHandle::new(),
            status_menu: None,
            pointer_down: false,
            alt_tap: menubar::AltTap::default(),
            _alt_chords,
            menubar_pinned: false,
            menubar_touched: false,
            bar_stands_in: false,
            state,
            focus,
            dock,
            stack,
            center_tabs,
            bottom_stack,
            save_task: None,
            layout_error,
            primary_layout,
            mini_layout,
            pinned: false,
            active_layout,
            given_size: None,
            cut_size: None,
            layout_dialog: None,
            dialog_focus: cx.focus_handle(),
            _layout_input: None,
            focus_before_dialog: None,
            prompt: None,
            pass_focus: cx.focus_handle(),
            value_edit: panel::ValueEdit::default(),
            quick_play: None,
            palette: None,
            _palette_events: None,
            focus_before: None,
            drop_reveal: None,
            _quick_play_dismissed: None,
            goto: None,
            _goto_dismissed: None,
            queue_modal: None,
            backdrop: WindowBackdrop::default(),
            titled_track: None,
            titled_live_rev: None,
            _layout_changed,
            _focus_lost,
            _player_changed,
            _clock_ticked,
            _library_changed,
            _selection_changed,
            _history_changed,
            _backdrop_changed,
            _window_activated,
            media,
            post_shader: None,
            selection_status: None,
            library_totals: Cell::new(None),
        };

        this.refresh_selection_status(cx);
        crate::panels::navigation::tabs::refresh(cx);

        // A window that adopts a playing player gets no player change to title it from.
        this.refresh_title(window, cx);

        panel::shader::note_window(window, &this.state, cx);

        this.apply_post_shader(window, cx);

        let config = Settings::load().post_shader;
        if config.enabled && config.all_windows {
            apply_post_shader(cx);
        }
        this
    }

    fn refresh_selection_status(&mut self, cx: &App) {
        self.selection_status =
            rox_panels::status::selection_summary(&self.state.library, &self.state.selection, cx);
    }

    pub fn dock(&self) -> &Entity<DockArea> {
        &self.dock
    }

    pub(crate) fn app_state(&self) -> &AppState {
        &self.state
    }

    pub(crate) fn docks(&self, cx: &App) -> Vec<Entity<DockArea>> {
        fn hosted(node: &Arc<dyn PanelView>, cx: &App, out: &mut Vec<Entity<DockArea>>) {
            let view = node.view();
            if let Ok(stack) = view.clone().downcast::<StackPanel>() {
                for child in stack.read(cx).panels() {
                    hosted(child, cx, out);
                }
                return;
            }
            if let Ok(tabs) = view.downcast::<TabPanel>() {
                for panel in tabs.read(cx).panels() {
                    held(panel, cx, out);
                }
            }
        }

        // A canvas can sit in an arrangement's slot, not only straight in a tab group.
        fn held(panel: &Arc<dyn PanelView>, cx: &App, out: &mut Vec<Entity<DockArea>>) {
            if let Some(docks) = composite::hosted_docks(panel, cx) {
                out.extend(docks.into_iter().map(|(_, dock)| dock));
            }
            for child in composite::hosted_children(panel, cx)
                .into_iter()
                .flatten()
                .flatten()
            {
                held(&child, cx, out);
            }
        }

        let mut docks = vec![self.dock.clone()];
        let mut ix = 0;
        while ix < docks.len() {
            let root = docks[ix].read(cx).items().view();
            hosted(&root, cx, &mut docks);
            ix += 1;
        }
        docks
    }

    fn window_title(
        key: &TrackKey,
        live: bool,
        meta: Option<&rox_library::store::TrackMeta>,
    ) -> String {
        let name = meta
            .map(|m| m.title.clone())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| {
                key.path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| key.path.display().to_string())
            });

        let second = match live {
            true => meta.map(|m| m.album.clone()),
            false => meta.map(|m| m.artist.clone()),
        }
        .filter(|s| !s.is_empty());

        match second {
            Some(station) if live => format!("{name} - {station} - rox"),
            Some(artist) => format!("{artist} - {name} - rox"),
            None => format!("{name} - rox"),
        }
    }

    fn refresh_title(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let player = self.state.player.read(cx);
        let now = player.now_playing();
        let key = now.as_ref().map(|now| now.key.clone());
        let live_rev = player.title_rev();
        if key == self.titled_track && live_rev == self.titled_live_rev {
            return;
        }

        let title = match &now {
            Some(now) => {
                let meta = player.now_meta(self.state.library.read(cx));
                Self::window_title(&now.key, now.live, meta.as_ref())
            }
            None => "rox".into(),
        };

        rox_panel_api::windows::set_window_title(window, &title);
        self.titled_track = key;
        self.titled_live_rev = live_rev;
    }

    fn install_media(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.media = MediaSession::new(self.state.clone(), window, cx);
    }

    fn take_media(&mut self) -> Option<Entity<MediaSession>> {
        self.media.take()
    }

    fn publish_tray(&mut self, cx: &mut Context<Self>) {
        if self.media.is_none() {
            return;
        }
        let (has_track, playing) = {
            let player = self.state.player.read(cx);
            (player.now_playing().is_some(), player.is_playing())
        };
        tray::set_playing(has_track, playing, cx);
    }

    pub(crate) fn dock_is_empty(&self, cx: &App) -> bool {
        fn node_empty(node: &Arc<dyn PanelView>, cx: &App) -> bool {
            let view = node.view();
            if let Ok(stack) = view.clone().downcast::<StackPanel>() {
                let children = stack.read(cx).panels().to_vec();
                return children.iter().all(|child| node_empty(child, cx));
            }
            if let Ok(tabs) = view.downcast::<TabPanel>() {
                return tabs.read(cx).panels().is_empty();
            }
            false
        }
        let root = self.dock.read(cx).items().view();
        node_empty(&root, cx)
    }

    /// Whether a Window Controls panel anywhere in the layout can close the window.
    pub(crate) fn layout_closes(&self, cx: &App) -> bool {
        fn walk(node: &Arc<dyn PanelView>, cx: &App) -> bool {
            let view = node.view();
            if let Ok(stack) = view.clone().downcast::<StackPanel>() {
                return stack.read(cx).panels().iter().any(|child| walk(child, cx));
            }
            if let Ok(tabs) = view.clone().downcast::<TabPanel>() {
                return tabs.read(cx).panels().iter().any(|child| walk(child, cx));
            }
            if let Ok(controls) = view.clone().downcast::<WindowControlsPanel>() {
                return controls.read(cx).closes();
            }
            if let Ok(canvas) = view.downcast::<crate::panels::canvas::CanvasPanel>() {
                let grids = canvas.read(cx).grids();
                return grids
                    .iter()
                    .any(|grid| walk(&grid.read(cx).items().view(), cx));
            }

            crate::composite::hosted_children(node, cx)
                .into_iter()
                .flatten()
                .flatten()
                .any(|child| walk(&child, cx))
        }

        walk(&self.dock.read(cx).items().view(), cx)
    }
}

/// `serde_json::to_value` widens f32 to f64 with expansion noise; f32's Display undoes it.
pub(crate) fn denoise_f32(value: &mut serde_json::Value) {
    use serde_json::Value;
    match value {
        Value::Number(n) if n.as_i64().is_none() && n.as_u64().is_none() => {
            if let Some(clean) = n
                .as_f64()
                .and_then(|f| (f as f32).to_string().parse::<f64>().ok())
                .and_then(serde_json::Number::from_f64)
            {
                *n = clean;
            }
        }
        Value::Array(items) => items.iter_mut().for_each(denoise_f32),
        Value::Object(map) => map.values_mut().for_each(denoise_f32),
        _ => {}
    }
}

/// gpui-component's `SHADOW_SIZE`, the inset its window border pads by.
const WINDOW_SHADOW: Pixels = px(12.);

/// What the platform calls a layout's size, the shadow rox draws round its own frame included.
pub(crate) fn outer_size(size: LayoutSize) -> gpui::Size<Pixels> {
    // The window can still be on its way to these decorations, so it isn't asked which it has.
    let own_frame =
        cfg!(any(target_os = "linux", target_os = "freebsd")) && !settings::os_decorations();
    let shadow = match size.without_shadow && own_frame {
        true => WINDOW_SHADOW * 2.,
        false => px(0.),
    };

    gpui::size(px(size.width) + shadow, px(size.height) + shadow)
        .max(&rox_core::settings::MIN_WINDOW_SIZE)
}

fn resize_clamped(window: &mut Window, size: LayoutSize, cx: &App) -> gpui::Size<Pixels> {
    let size = outer_size(size);
    let asked = window.display_size(size);
    let shown = rox_panel_api::windows::fit_to_displays(asked, cx);
    let size = match shown == asked {
        true => size,
        false => shown.map(|side| side / window.scale_boost()),
    };

    window.resize(size);

    // A layout can be taller than what's left below the window's top.
    let bounds = Bounds {
        origin: window.bounds().origin,
        size: shown,
    };
    if let Some(origin) = rox_panel_api::windows::pulled_into_view(bounds, cx) {
        window.move_to(origin);
    }

    size
}

/// A size the display couldn't hold at one UI scale, for the next scale to try again.
#[derive(Clone, Copy)]
struct CutSize {
    asked: LayoutSize,
    got: LayoutSize,
}

impl CutSize {
    /// `now`, unless it's still the size this one was cut to.
    fn restored(cut: Option<Self>, now: LayoutSize) -> LayoutSize {
        // The platform rounds to its own pixels, up to two of a small window's.
        let near = |a: f32, b: f32| (a - b).abs() <= 2.0;

        match cut {
            Some(cut) if near(cut.got.width, now.width) && near(cut.got.height, now.height) => {
                cut.asked
            }
            _ => now,
        }
    }
}

fn window_size(window: &Window) -> LayoutSize {
    let size = window.window_bounds().get_bounds().size;
    LayoutSize {
        width: size.width.into(),
        height: size.height.into(),
        ..Default::default()
    }
}

pub(crate) fn flyout_leftward(
    surfaces: &[Option<Bounds<Pixels>>],
    level: usize,
    viewport_w: Pixels,
) -> bool {
    let Some(&Some(bounds)) = surfaces.get(level) else {
        return false;
    };
    let est = px(240.);
    if bounds.origin.x < est {
        return false;
    }
    let parent_flipped = level
        .checked_sub(1)
        .and_then(|parent| surfaces.get(parent))
        .and_then(|parent| parent.as_ref())
        .is_some_and(|parent| bounds.origin.x < parent.origin.x);
    parent_flipped || bounds.right() + est > viewport_w
}

pub(crate) fn flyout_side(d: Div, leftward: bool) -> Div {
    if leftward {
        d.right_full()
    } else {
        d.left_full()
    }
}

/// `menu_section` in a gpui-component menu, or `first_section` while the menu is still empty.
/// The row is a heading, so hover and the keyboard pass over it.
pub(crate) fn popup_section(menu: PopupMenu, label: &'static str) -> PopupMenu {
    popup_heading(menu, rox_i18n::t!(label))
}

/// [`popup_section`] over text that isn't a fixed key, such as a name.
pub(crate) fn popup_heading(menu: PopupMenu, text: SharedString) -> PopupMenu {
    let first = menu.is_empty();
    menu.heading(move |_, _| {
        let section = section_of(text.clone());
        match first {
            true => section.mt_0().pt_0().border_t_0(),
            false => section,
        }
    })
}

/// A heading at the top of a list, with no rule above it.
pub(crate) fn first_section(label: &'static str) -> Div {
    menu_section(label).mt_0().pt_0().border_t_0()
}

pub(crate) fn menu_section(label: &'static str) -> Div {
    section_of(rox_i18n::t!(label))
}

fn section_of(text: SharedString) -> Div {
    div()
        .mt(tokens::SPACE_XS)
        .pt(tokens::SPACE_XS)
        .px(tokens::SPACE_MD)
        .border_t_1()
        .border_color(palette::border())
        .text_xs()
        .text_color(palette::text_muted())
        .child(text)
}

impl Workspace {
    pub(crate) fn rescan_library(&mut self, cx: &mut Context<Self>) {
        self.state
            .library
            .update(cx, |library, cx| library.rescan(cx));
    }

    pub(crate) fn start_pass_prompt(&mut self, pass: pass_prompt::Pass, cx: &mut Context<Self>) {
        let library = self.state.library.clone();
        pass_prompt::raise(self, pass, library, cx);
    }

    pub(crate) fn open_duplicates(&mut self, cx: &mut Context<Self>) {
        crate::duplicates::open(
            self.state.library.clone(),
            self.state.thumbs.clone(),
            self.state.now_art.clone(),
            cx,
        );
    }

    pub(crate) fn open_genre_tagger(&mut self, cx: &mut Context<Self>) {
        crate::genre_tagger::open(self.state.clone(), cx);
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::integrations::frames::frame_begins(window, cx);

        self.drive_post_shader(window, cx);

        let menubar_hidden = settings::hide_menubar();

        if !menubar_hidden {
            self.menubar_pinned = false;
            self.menubar_touched = false;
        }

        let menubar_revealed = self.menubar_pinned
            || self.menubar_keys
            || self.open_menu.is_some()
            || self.menu_root
            || (window.modifiers().alt
                && !self.pointer_down
                && !rox_panel_api::picker::holds_modifiers(cx));
        let stands_in = menubar_hidden
            && menubar_revealed
            && !cfg!(target_os = "macos")
            && !settings::os_decorations();
        if stands_in != self.bar_stands_in {
            self.bar_stands_in = stands_in;
            let me = cx.entity_id();

            // A notify made while the window draws is dropped, so it goes on the next turn.
            cx.defer(move |cx| cx.notify(me));
        }

        let player = self.state.player.entity_id();
        palette::note_focus(player, window.is_window_active(), cx);
        let dock_empty = self.dock_is_empty(cx);

        let weak = cx.weak_entity();
        let close = move |_: &gpui::MouseDownEvent, window: &mut Window, cx: &mut App| {
            let weak = weak.clone();
            window.defer(cx, move |window, cx| {
                close_workspace_window(weak.upgrade(), window, cx);
                window.remove_window();
            });
        };
        panel::workspace_body(player, || {
            let body = div()
                .flex()
                .flex_col()
                .size_full()
                .track_focus(&self.focus)
                // Bindings beat key listeners: the bar needs `MenuNav` for space and arrows.
                .key_context(if self.menubar_keys {
                    "Workspace MenuNav"
                } else {
                    "Workspace"
                })
                .on_action(cx.listener(|this, _: &TogglePlayback, _, cx| {
                    this.state
                        .player
                        .update(cx, |player, _| player.toggle_pause());
                }))
                .on_action(cx.listener(|this, _: &SeekBackward, _, cx| {
                    this.state
                        .player
                        .update(cx, |player, _| player.seek_by(-5.0));
                }))
                .on_action(cx.listener(|this, _: &SeekForward, _, cx| {
                    this.state
                        .player
                        .update(cx, |player, _| player.seek_by(5.0));
                }))
                .on_action(cx.listener(|this, _: &StepBackward, _, cx| {
                    this.state.player.read(cx).step_by(true);
                }))
                .on_action(cx.listener(|this, _: &StepForward, _, cx| {
                    this.state.player.read(cx).step_by(false);
                }))
                .on_action(cx.listener(|this, _: &OpenGoTo, window, cx| {
                    this.toggle_goto(window, cx);
                }))
                .on_action(cx.listener(|this, _: &OpenSettings, window, cx| {
                    crate::settings::window::open(
                        this.state.clone(),
                        cx.entity().downgrade(),
                        window.window_handle(),
                        this.dock.clone(),
                        cx,
                    );
                }))
                .on_action(cx.listener(|this, _: &OpenStats, _, cx| {
                    crate::stats_window::open(this.state.clone(), cx);
                }))
                .on_action(cx.listener(|this, _: &OpenRecap, _, cx| {
                    crate::stats_window::open_recap(this.state.clone(), cx);
                }))
                .on_action(cx.listener(|this, _: &ExportListens, _, cx| {
                    crate::stats_window::export(this.state.clone(), cx);
                }))
                .on_action(cx.listener(|this, _: &OpenHealth, _, cx| {
                    crate::health_window::open(this.state.clone(), cx);
                }))
                .on_action(cx.listener(|this, _: &OpenPowerSearch, _, cx| {
                    crate::search_window::open(this.state.clone(), cx);
                }))
                .on_action(cx.listener(|this, _: &RescanLibrary, _, cx| {
                    this.rescan_library(cx);
                }))
                .on_action(cx.listener(|this, _: &MeasureReplayGain, _, cx| {
                    this.start_pass_prompt(pass_prompt::Pass::ReplayGain, cx);
                }))
                .on_action(cx.listener(|this, _: &AnalyzeTempo, _, cx| {
                    this.start_pass_prompt(
                        pass_prompt::Pass::Tempo {
                            retry_refused: false,
                        },
                        cx,
                    );
                }))
                .on_action(cx.listener(|this, _: &BuildAcoustic, _, cx| {
                    this.start_pass_prompt(pass_prompt::Pass::Acoustic, cx);
                }))
                .on_action(cx.listener(|this, _: &FillSortNames, _, cx| {
                    this.start_pass_prompt(
                        pass_prompt::Pass::SortNames {
                            scope: crate::sortnames_job::Scope::default(),
                        },
                        cx,
                    );
                }))
                .on_action(cx.listener(|this, _: &RomanizeLibrary, _, cx| {
                    this.start_pass_prompt(pass_prompt::Pass::Romanize, cx);
                }))
                .on_action(cx.listener(|this, _: &DownloadLyrics, _, cx| {
                    this.start_pass_prompt(pass_prompt::Pass::Lyrics, cx);
                }))
                .on_action(cx.listener(|this, _: &FindDuplicates, _, cx| {
                    this.open_duplicates(cx);
                }))
                .on_action(cx.listener(|this, _: &TagGenres, _, cx| {
                    this.open_genre_tagger(cx);
                }))
                .on_action(cx.listener(|this, _: &OpenQuickPlay, window, cx| {
                    this.toggle_quick_play(window, cx);
                }))
                .on_action(cx.listener(|this, _: &OpenCommandPalette, window, cx| {
                    this.toggle_palette(window, cx);
                }))
                .on_action(cx.listener(|this, _: &FocusSearch, window, cx| {
                    for dock in this.docks(cx) {
                        if dock.update(cx, |dock, cx| dock.focus_panel_named("search", window, cx))
                        {
                            break;
                        }
                    }
                }))
                .on_action(cx.listener(|this, _: &ToggleZoom, window, cx| {
                    this.dock
                        .update(cx, |dock, cx| dock.toggle_zoom_active(window, cx));
                }))
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key != "escape" || event.keystroke.modifiers.modified() {
                        return;
                    }
                    if this.unpin_menubar(cx) {
                        cx.stop_propagation();
                        return;
                    }
                    if !rox_panel_api::floating::cards(window, cx).is_empty() {
                        window.defer(cx, |window, cx| {
                            rox_panel_api::floating::close_newest(window, cx);
                        });
                        cx.stop_propagation();
                        return;
                    }
                    if this.dock.update(cx, |dock, cx| dock.zoom_out(window, cx)) {
                        cx.stop_propagation();
                    }
                }))
                .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    this.cancel_alt_tap();

                    if this.dialog_key(event, window, cx) || this.menu_key(event, window, cx) {
                        cx.stop_propagation();
                    }
                }))
                .on_modifiers_changed(cx.listener(|this, event: &ModifiersChangedEvent, _, cx| {
                    this.note_modifiers(event.modifiers, cx);
                    if settings::hide_menubar() {
                        cx.notify();
                    }
                }))
                .capture_any_mouse_down(cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                    this.cancel_alt_tap();

                    if event.position.y > px(MENU_BAR_H) {
                        this.unpin_menubar(cx);

                        this.drop_menu_keys(cx);
                    }
                    if !this.pointer_down {
                        this.pointer_down = true;
                        if settings::hide_menubar() && this.open_menu.is_none() {
                            cx.notify();
                        }
                    }
                }))
                .capture_any_mouse_up(cx.listener(|this, _, _, cx| {
                    if this.pointer_down {
                        this.pointer_down = false;
                        if settings::hide_menubar() && this.open_menu.is_none() {
                            cx.notify();
                        }
                    }
                }))
                // A compositor Alt+drag can swallow the release; a buttonless move fixes it.
                .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, _, cx| {
                    if this.pointer_down && event.pressed_button.is_none() {
                        this.pointer_down = false;
                        if settings::hide_menubar() && this.open_menu.is_none() {
                            cx.notify();
                        }
                    }
                }))
                .bg(palette::bg_elevated())
                .text_color(palette::text_bright())
                .text_sm()
                .font_family(settings::app_font())
                .children(self.backdrop.layer(&self.state.now_art, window, cx))
                .when(
                    self.post_shader
                        .as_ref()
                        .is_some_and(|driver| driver.reads_cursor),
                    |d| {
                        d.child(
                            canvas(
                                |_, _, _| {},
                                |_, _, window: &mut Window, _| panel::shader::watch_cursor(window),
                            )
                            .absolute()
                            .size_0(),
                        )
                    },
                )
                .when(!menubar_hidden, |d| {
                    d.child(self.menubar(false, window, cx))
                })
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .relative()
                        .child(self.dock.clone())
                        .when(dock_empty, |d| d.child(self.empty_hint(window, cx)))
                        .children(self.design_hint(dock_empty, cx)),
                )
                .when(menubar_hidden && menubar_revealed, |d| {
                    d.child(
                        div()
                            .id("menubar-reveal")
                            .absolute()
                            .top_0()
                            .left_0()
                            .right_0()
                            .occlude()
                            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                                this.note_menubar_hover(*hovered, cx);
                            }))
                            .child(palette::floored(|| self.menubar(true, window, cx))),
                    )
                })
                .children(rox_panel_api::floating::layer(window, cx))
                // Not deferred: gpui panics on a defer_draw inside a deferred draw.
                // `overlay_phase` keeps a panel's end-of-frame shader pass from swallowing it.
                .when_some(self.quick_play.clone(), |d, modal| {
                    // A press outside closes it from here: the modal's own `on_mouse_down_out`
                    // would take one on a menu that reaches past its edge as well.
                    let float = float_modal(modal, window)
                        .when(declared::SEARCH_DIM.now(), |d| dimmed(d, window))
                        .on_any_mouse_down(
                            cx.listener(|this, _, window, cx| this.toggle_quick_play(window, cx)),
                        );
                    d.child(overlay_phase(float))
                })
                .when_some(self.palette.clone(), |d, modal| {
                    let float = float_modal(modal, window)
                        .when(declared::SEARCH_DIM.now(), |d| dimmed(d, window))
                        .on_any_mouse_down(
                            cx.listener(|this, _, window, cx| this.close_palette(window, cx)),
                        );
                    d.child(overlay_phase(float))
                })
                .when_some(self.goto.clone(), |d, modal| {
                    d.child(overlay_phase(float_modal(modal, window)))
                })
                .children(self.layout_dialog_overlay(window, cx).map(overlay_phase))
                .children(pass_prompt::overlay(self, window, cx).map(overlay_phase))
                .children(self.queue_modal_overlay(cx).map(overlay_phase))
                .children(self.drop_zones_overlay(window, cx).map(overlay_phase))
                .children(
                    crate::composition_window::outline::layer(cx.entity_id(), cx)
                        .map(overlay_phase),
                )
                .children(rox_panel_api::toast::layer(window, cx))
                .into_any_element();

            let body = rox_panel_api::picker::over(body, window, cx);
            rox_panel_api::fallback_chrome::framed(
                settings::window_decorations(),
                body,
                window,
                Some(self.state.player.entity_id()),
                close,
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{CutSize, LayoutSize, denoise_f32, outer_size};
    use serde_json::json;

    use gpui::{Modifiers, TestAppContext, point, px, size};
    use rox_library::cue::TrackKey;
    use rox_library::store::TrackMeta;
    use std::path::PathBuf;

    fn sized(width: f32, height: f32) -> LayoutSize {
        LayoutSize {
            width,
            height,
            ..Default::default()
        }
    }

    #[gpui::test]
    fn a_scaled_window_reads_sizes_and_the_pointer_in_its_own_pixels(cx: &mut TestAppContext) {
        let (_, cx) = cx.add_window_view(|_, _| gpui::Empty);

        cx.update(|window, _| {
            window.set_scale_boost(0.5);
            window.resize(size(px(550.), px(820.)));
        });
        cx.run_until_parked();
        cx.update(|window, _| {
            assert_eq!(window.window_bounds().get_bounds().size.width, px(550.));
            assert_eq!(window.display_size(window.bounds().size).height, px(410.));
        });

        cx.simulate_mouse_move(point(px(100.), px(40.)), None, Modifiers::default());
        cx.update(|window, _| {
            assert_eq!(window.mouse_position(), point(px(200.), px(80.)));

            // Under the same spot of the display once the scale is gone.
            window.set_scale_boost(1.0);
            assert_eq!(window.mouse_position(), point(px(100.), px(40.)));
        });
    }

    #[test]
    fn a_size_the_display_cut_comes_back_unless_the_window_was_resized() {
        let cut = Some(CutSize {
            asked: sized(550., 820.),
            got: sized(550., 500.),
        });

        assert_eq!(CutSize::restored(cut, sized(550., 501.)).height, 820.);
        assert_eq!(CutSize::restored(cut, sized(550., 460.)).height, 460.);
        assert_eq!(CutSize::restored(None, sized(550., 500.)).height, 500.);
    }

    #[test]
    fn a_layout_size_counts_the_shadow_unless_it_says_otherwise() {
        assert_eq!(outer_size(sized(560., 28.)), size(px(560.), px(28.)));

        // No window of ours has a shadow with the OS's frame round it.
        let bare = LayoutSize {
            without_shadow: true,
            ..sized(560., 28.)
        };
        assert_eq!(outer_size(bare), size(px(560.), px(28.)));
    }

    fn tags(title: &str, artist: &str, album: &str) -> TrackMeta {
        TrackMeta {
            title: title.into(),
            artist: artist.into(),
            album: album.into(),
            track_no: 0,
            album_artist: String::new(),
            year: 0,
            genre: String::new(),
            duration_ms: 0,
            codec: String::new(),
            bitrate_kbps: 0,
            sample_rate_hz: 0,
            bit_depth: 0,
            rating: 0,
        }
    }

    #[test]
    fn window_titles_put_the_moving_part_first() {
        let file = TrackKey::from(PathBuf::from("/m/So What.flac"));
        assert_eq!(
            super::Workspace::window_title(
                &file,
                false,
                Some(&tags("So What", "Miles Davis", "Kind of Blue"))
            ),
            "Miles Davis - So What - rox"
        );

        assert_eq!(
            super::Workspace::window_title(&file, false, Some(&tags("So What", "", ""))),
            "So What - rox"
        );

        assert_eq!(
            super::Workspace::window_title(&file, false, None),
            "So What - rox"
        );

        let station = TrackKey {
            source: rox_library::cue::source_id("radio"),
            path: PathBuf::from("https://stream.example/live"),
            sub: 0,
        };
        assert_eq!(
            super::Workspace::window_title(
                &station,
                true,
                Some(&tags("So What", "Miles Davis", "Jazz FM"))
            ),
            "So What - Jazz FM - rox"
        );

        assert_eq!(
            super::Workspace::window_title(&station, true, Some(&tags("Jazz FM", "", ""))),
            "Jazz FM - rox"
        );
    }

    #[test]
    fn every_menu_row_names_a_command_the_keymap_has() {
        for menu in super::MENUS {
            for entry in menu.entries {
                let super::MenuEntry::Item(item) = entry else {
                    continue;
                };
                let Some(id) = super::keymap_command(item.action) else {
                    continue;
                };
                assert!(
                    crate::keymap::command(crate::keymap::split(id).0).is_some(),
                    "{id} is not a keymap command"
                );
            }
        }
    }

    #[test]
    fn library_menu_rows_are_all_one_keymap_group() {
        let menu = super::MENUS
            .iter()
            .find(|menu| menu.label == "menu-library")
            .expect("the Library menu is on the bar");
        let mut rows = 0;
        for entry in menu.entries {
            let super::MenuEntry::Item(item) = entry else {
                continue;
            };
            let id = super::keymap_command(item.action)
                .unwrap_or_else(|| panic!("{} names no keymap command", item.label));
            let command = crate::keymap::command(id).expect("the keymap has it");
            assert!(
                command.group == crate::keymap::Group::Library,
                "{id} is not in the Library group"
            );
            rows += 1;
        }
        assert_eq!(rows, 13, "the menu grew or shrank without this test");
    }

    #[test]
    fn library_menu_rows_round_trip_through_their_command_id() {
        let menu = super::MENUS
            .iter()
            .find(|menu| menu.label == "menu-library")
            .expect("the Library menu is on the bar");
        for entry in menu.entries {
            let super::MenuEntry::Item(item) = entry else {
                continue;
            };

            let Some(id) = item.action.command_id() else {
                continue;
            };
            let back = super::MenuAction::from_command_id(&id)
                .unwrap_or_else(|| panic!("{id} decodes to nothing"));
            assert_eq!(
                back.command_id(),
                item.action.command_id(),
                "{id} decodes to a different row"
            );
        }
    }

    #[test]
    fn every_menu_row_round_trips_through_its_command_id() {
        for menu in super::MENUS {
            for entry in menu.entries {
                let super::MenuEntry::Item(item) = entry else {
                    continue;
                };
                let Some(id) = item.action.command_id() else {
                    continue;
                };
                let back = super::MenuAction::from_command_id(&id)
                    .unwrap_or_else(|| panic!("{id} decodes to nothing"));
                assert_eq!(
                    back.command_id(),
                    Some(id.clone()),
                    "{id} decodes elsewhere"
                );
            }
        }
    }

    #[test]
    fn every_sleep_pick_round_trips_through_its_command_id() {
        use super::{MenuAction, SleepPick};
        for pick in [
            SleepPick::Off,
            SleepPick::Min15,
            SleepPick::Min30,
            SleepPick::Min60,
            SleepPick::Min90,
        ] {
            let id = MenuAction::Sleep(pick)
                .command_id()
                .expect("a sleep row encodes");
            let back = MenuAction::from_command_id(&id).expect("and decodes");
            let MenuAction::Sleep(back) = back else {
                panic!("{id} decodes to a different kind of row");
            };
            assert_eq!(back, pick, "{id} decodes to a different duration");
        }
        assert!(MenuAction::from_command_id("sleep:45").is_none());
    }

    #[test]
    fn the_speed_menu_is_the_transports_presets_and_each_round_trips() {
        use super::{MenuAction, speed_items};

        let mut speeds = Vec::new();
        for item in speed_items() {
            let id = item.action.command_id().expect("a speed row encodes");
            let back = MenuAction::from_command_id(&id).expect("and decodes");
            assert_eq!(
                back.command_id(),
                Some(id.clone()),
                "{id} decodes elsewhere"
            );

            if let MenuAction::Speed(percent) = item.action {
                speeds.push(f32::from(percent) / 100.);
            }
        }

        assert_eq!(speeds, rox_panels::transport::SPEEDS);
        assert!(MenuAction::from_command_id("speed:110").is_none());
    }

    #[test]
    fn the_pitch_menu_is_the_transports_presets_and_each_round_trips() {
        use super::{MenuAction, menu_model::keymap_command, pitch_items};

        let mut shifts = Vec::new();
        for item in pitch_items() {
            let MenuAction::Pitch(semitones) = item.action else {
                panic!("a row that isn't a shift");
            };

            let id = item.action.command_id().expect("a pitch row encodes");
            let back = MenuAction::from_command_id(&id).expect("and decodes");
            assert_eq!(back.command_id(), Some(id));
            assert!(
                keymap_command(item.action).is_some(),
                "{semitones} has a key to show"
            );
            shifts.push(semitones);
        }

        assert_eq!(shifts, rox_panels::transport::PITCHES);
        assert!(MenuAction::from_command_id("pitch:6").is_none());
    }

    #[test]
    fn denoise_strips_widened_f32_tails() {
        let mut v = json!({
            "sizes": [584.3106079101562f64, 429.8237609863281f64],
            "config": {
                "cap_gravity": 0.05000000074505806f64,
                "line_spacing": 1.899999976158142f64,
            },
        });
        denoise_f32(&mut v);

        let s = serde_json::to_string(&v).unwrap();
        assert!(s.contains("584.3106"), "{s}");
        assert!(s.contains("429.82376"), "{s}");
        assert!(s.contains("0.05"), "{s}");
        assert!(s.contains("1.9"), "{s}");
        assert!(!s.contains("0.05000000"), "{s}");
        assert!(!s.contains("584.3106079"), "{s}");
    }

    #[test]
    fn denoise_leaves_integers_and_strings_alone() {
        let mut v = json!({
            "active_index": 2,
            "axis": 1,
            "panel_name": "album grid",
            "count": 50000,
        });
        let before = v.clone();
        denoise_f32(&mut v);

        assert_eq!(v, before);
    }

    #[test]
    fn denoise_is_idempotent() {
        let mut v = json!({ "w": 0.05000000074505806f64, "sizes": [713.17626953125f64] });
        denoise_f32(&mut v);
        let once = v.clone();
        denoise_f32(&mut v);
        assert_eq!(v, once);
    }

    #[test]
    fn destructive_layout_dialogs() {
        use super::LayoutDialog;

        assert!(LayoutDialog::ConfirmOverwrite("a".into()).destructive());
        assert!(LayoutDialog::ConfirmOverwriteWorkspace("a".into()).destructive());
        assert!(!LayoutDialog::ConfirmApply("a".into()).destructive());
        assert!(LayoutDialog::ConfirmConvert.destructive());
        assert!(
            LayoutDialog::ConfirmDelete(rox_panel_api::openers::Confirm {
                title: "a".into(),
                body: "b".into(),
                yes: "c".into(),
                run: Box::new(|_| {}),
            })
            .destructive()
        );
    }
}
