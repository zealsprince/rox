use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, RwLock};
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, AnyWindowHandle, App, Axis, Bounds, Context, DismissEvent, Div, Entity, EntityId,
    ExternalPaths, FocusHandle, Focusable as _, FontFeatures, Global, KeyDownEvent, Modifiers,
    ModifiersChangedEvent, MouseButton, PathPromptOptions, Pixels, Point, ScrollHandle,
    SharedString, Subscription, Task, WeakEntity, Window, WindowBounds, actions, canvas, deferred,
    div, overlay_phase, prelude::*, px, svg,
};
use rox_dock::{
    DockArea, DockAreaState, DockEvent, DockItem, Panel as _, PanelInfo, PanelView, StackPanel,
    TabPanel, ToggleZoom, register_panel,
};
use rox_library::cue::TrackKey;

use gpui::rgba;
use gpui_component::Icon;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::PopupMenu;
use gpui_component::scroll::Scrollbar;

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
use crate::panels::overlay::OverlayPanel;
use crate::panels::queue_widget::QueueWidgetPanel;
use crate::panels::slide::SlidePanel;
use crate::panels::window_controls::{ControlItem, WindowControlsConfig, WindowControlsPanel};
use crate::pass_prompt;
use crate::quick_play::QuickPlay;
use rox_core::settings::panel_presets::SaveScope;
use rox_core::settings::{
    self, GainModeSetting, LastTrack, LayoutEdit, LayoutPlacement, LayoutSize, NamedLayout,
    PanelPreset, PostShaderConfig, QueueState, QueuedTrack, Settings, ShuffleMode, WindowOrigin,
    WindowState,
};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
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
use rox_panels::source_browser::{self, SourceBrowserPanel};
use rox_panels::spacer::SpacerPanel;
use rox_panels::spectrogram::SpectrogramPanel;
use rox_panels::spectrum::SpectrumPanel;
use rox_panels::stations::StationsPanel;
use rox_panels::stats_widget::StatsWidgetPanel;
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
use rox_services::player::{AbState, Player};
use rox_services::portraits::Portraits;
use rox_services::radio::Radio;
use rox_services::selection::{Selection, SelectionEvent};
use rox_services::thumbs::Thumbs;
use rox_viz::signal::{Route, SignalHub};

pub(crate) mod closed;
pub(crate) mod menubar;
pub(crate) mod native_menu;

pub(crate) use closed::ReopenClosedPanel;

const MENU_BAR_H: f32 = 30.0;

const ALT_TAP_MAX: Duration = Duration::from_millis(400);

const ALT_DOUBLE_TAP: Duration = Duration::from_millis(500);

use rox_panel_api::windows::OpenWorkspace;
use rox_panel_api::windows::{WorkspaceWindows, note_activated};
use rox_panel_kit::PlaceholderKey as _;

fn typed_workspace(workspace: &gpui::AnyWeakEntity) -> Option<Entity<Workspace>> {
    workspace.upgrade()?.downcast::<Workspace>().ok()
}

fn flush_pending_layouts(cx: &mut App) {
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
            workspace.update(cx, |this, cx| {
                if this.save_task.is_some() {
                    this.persist(window, cx);
                }
            });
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
            handle
                .update(cx, |_, window, _| window.set_resize_border(on))
                .ok();
        }
    });
}

static POST_SHADER_ERROR: RwLock<Option<String>> = RwLock::new(None);

pub(crate) fn post_shader_error() -> Option<String> {
    let error = POST_SHADER_ERROR.read().unwrap().clone()?;
    if error == UNAPPROVED_POST_SHADER {
        return Some(rox_i18n::t!("shader-unapproved-post").to_string());
    }

    Some(error)
}

pub(crate) fn note_post_shader_error(message: String) {
    *POST_SHADER_ERROR.write().unwrap() = Some(message);
}

static POST_SHADER_GEN: AtomicU64 = AtomicU64::new(0);
static POST_SHADER_APPLIED: RwLock<Option<PostShaderConfig>> = RwLock::new(None);

pub(crate) fn post_shader_gen() -> u64 {
    POST_SHADER_GEN.load(Ordering::Relaxed)
}

pub(crate) fn post_shader_applied() -> Option<PostShaderConfig> {
    POST_SHADER_APPLIED.read().unwrap().clone()
}

static POST_SHADER_ROUTES: RwLock<Vec<Route>> = RwLock::new(Vec::new());

pub(crate) fn set_post_shader_routes(routes: Vec<Route>) {
    *POST_SHADER_ROUTES.write().unwrap() = routes;
}

static POST_SHADER_MANUAL: RwLock<Vec<(u8, f32)>> = RwLock::new(Vec::new());

pub(crate) fn set_post_shader_manual(manual: Vec<(u8, f32)>) {
    *POST_SHADER_MANUAL.write().unwrap() = manual;
}

static POST_SHADER_LABELS: RwLock<Vec<Option<String>>> = RwLock::new(Vec::new());

pub(crate) fn post_shader_slot_labels() -> Vec<Option<String>> {
    POST_SHADER_LABELS.read().unwrap().clone()
}

static POST_SHADER_COVERAGE: AtomicU8 = AtomicU8::new(0);

pub(crate) fn post_shader_overlay() -> Option<bool> {
    match POST_SHADER_COVERAGE.load(Ordering::Relaxed) {
        0 => None,
        code => Some(code == 2),
    }
}

pub(crate) fn toggle_post_shader(cx: &mut App) {
    let on = !Settings::load().post_shader.enabled;
    settings::note_post_shader_on(on);
    Settings::update(move |s| s.post_shader.enabled = on);
    apply_post_shader(cx);
}

#[derive(Default)]
struct ShadedChildren {
    program: Option<(String, panel::shader::ProgramCtx)>,
    windows: Vec<AnyWindowHandle>,
}

impl Global for ShadedChildren {}

#[derive(Default)]
struct PostShaderConfirmWindow(Option<AnyWindowHandle>);

impl Global for PostShaderConfirmWindow {}

pub(crate) fn note_confirm_window(handle: Option<AnyWindowHandle>, cx: &mut App) {
    cx.default_global::<PostShaderConfirmWindow>().0 = handle;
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

const UNAPPROVED_POST_SHADER: &str =
    "this shader arrived with a workspace and hasn't been approved on this machine";

/// The pool and inline sources go through the approval gate; a picked file is its own agreement.
pub(crate) fn post_shader_program(
    config: &PostShaderConfig,
) -> Result<Option<(String, panel::shader::ProgramCtx)>, String> {
    use panel::shader::ProgramCtx;

    let gated = |source: String| match panel::shader::approved(&source) {
        true => Ok((!source.trim().is_empty()).then_some(source)),
        false => Err(UNAPPROVED_POST_SHADER.to_string()),
    };
    if let Some(name) = config.name.as_deref() {
        return match settings::shader_pool_get(name) {
            Some(entry) => Ok(gated(entry.source)?.map(|s| (s, ProgramCtx::named(name)))),
            None => Ok(None),
        };
    }
    if !config.source.trim().is_empty() {
        return Ok(gated(config.source.clone())?.map(|s| (s, ProgramCtx::detached())));
    }
    let Some(path) = config.path.as_ref() else {
        return Ok(None);
    };
    std::fs::read_to_string(path)
        .map(|source| Some((source, ProgramCtx::file(path))))
        .map_err(|e| format!("reading {}: {e}", path.display()))
}

pub(crate) fn post_shader_source(config: &PostShaderConfig) -> Result<Option<String>, String> {
    Ok(post_shader_program(config)?.map(|(source, _)| source))
}

static BACKDROP_SHADER_ERROR: LazyLock<RwLock<Option<String>>> =
    LazyLock::new(|| RwLock::new(None));

pub(crate) fn backdrop_shader_error() -> Option<String> {
    BACKDROP_SHADER_ERROR.read().unwrap().clone()
}

pub(crate) fn note_backdrop_shader_error(message: String) {
    *BACKDROP_SHADER_ERROR.write().unwrap() = Some(message);
}

pub(crate) fn refresh_backdrop(cx: &mut App) {
    cx.refresh_windows();
}

pub(crate) fn backdrop_shader_config() -> PostShaderConfig {
    settings::backdrop_shader().unwrap_or_else(|| PostShaderConfig {
        all_windows: true,
        ..Default::default()
    })
}

pub(crate) fn write_backdrop_shader(config: PostShaderConfig, cx: &mut App) {
    let config = (config.configured() || !config.routes.is_empty() || !config.manual.is_empty())
        .then_some(config);
    settings::note_backdrop_shader(config.clone());
    Settings::update(move |s| s.look.bundle.backdrop_shader = config);
    refresh_backdrop(cx);
}

pub(crate) fn install_backdrop_shade() {
    rox_services::backdrop::set_shade(|window, cx| {
        let visual = crate::backdrop_visual::layer(window, backdrop_allowed(window, cx));
        let renderer = crate::backdrop_renderer::layer(window, visual.is_some(), cx);
        let shader = settings::backdrop_shader()
            .filter(|config| config.enabled)
            .filter(|config| config.all_windows || workspace_window(window, cx))
            .and_then(|_| backdrop_shader_layer());
        if visual.is_none() && renderer.is_none() && shader.is_none() {
            return None;
        }
        Some(
            div()
                .absolute()
                .inset_0()
                .children(visual)
                .children(renderer)
                .children(shader)
                .into_any_element(),
        )
    });

    rox_services::backdrop::set_gate(backdrop_allowed);
}

fn backdrop_allowed(window: &Window, cx: &App) -> bool {
    rox_design::palette::backdrop_all_windows() || workspace_window(window, cx)
}

pub(crate) fn mini_showing(window: &Window, cx: &App) -> bool {
    let Some(windows) = cx.try_global::<WorkspaceWindows>() else {
        return false;
    };

    let handle = window.window_handle();
    let own = windows
        .open
        .iter()
        .find(|w| w.handle == handle)
        .and_then(|w| typed_workspace(&w.workspace));

    own.or_else(|| {
        windows
            .open
            .iter()
            .find_map(|w| typed_workspace(&w.workspace))
    })
    .is_some_and(|workspace| workspace.read(cx).on_mini())
}

pub(crate) fn set_backdrop_all_windows(on: bool, cx: &mut App) {
    rox_design::palette::set_backdrop_all_windows(on, cx);
    Settings::update(move |s| s.look.bundle.appearance.backdrop_all_windows = on);
    // The palette repaints by handle, which misses a window mid-update.
    cx.refresh_windows();
}

fn workspace_window(window: &Window, cx: &App) -> bool {
    let id = window.window_handle().window_id();
    cx.try_global::<WorkspaceWindows>()
        .is_some_and(|windows| windows.open.iter().any(|w| w.handle.window_id() == id))
}

fn backdrop_surface() -> Option<panel::shader::PanelSurface> {
    let config = settings::backdrop_shader()?;
    if !config.enabled {
        return None;
    }
    let chrome = panel::PanelChrome {
        shader: Some(panel::PanelShader {
            enabled: config.enabled,
            source: config.source,
            name: config.name,
            path: config.path,
            routes: config.routes,
            manual: config.manual,
            run_when_idle: config.run_when_idle,
        }),
        ..Default::default()
    };
    panel::shader::PanelSurface::build(&chrome, rox_design::palette::Sides::default())
}

fn backdrop_shader_layer() -> Option<AnyElement> {
    let surface = backdrop_surface()?;
    Some(
        div()
            .absolute()
            .inset_0()
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, cx| {
                        surface.paint(bounds, window, cx);

                        *BACKDROP_SHADER_ERROR.write().unwrap() =
                            panel::shader::error(window.current_view());
                    },
                )
                .size_full(),
            )
            .into_any_element(),
    )
}

fn post_shader_watch(config: &PostShaderConfig) -> Option<PathBuf> {
    if config.name.is_some() || !config.source.trim().is_empty() {
        return None;
    }
    config.path.clone()
}

pub(crate) fn apply_post_shader(cx: &mut App) {
    cx.defer(|cx| {
        let config = Settings::load().post_shader;
        settings::note_post_shader_on(config.enabled);

        *POST_SHADER_APPLIED.write().unwrap() = Some(config.clone());
        POST_SHADER_GEN.fetch_add(1, Ordering::Relaxed);
        let open: Vec<(AnyWindowHandle, Entity<Workspace>)> = cx
            .default_global::<WorkspaceWindows>()
            .open
            .iter()
            .filter_map(|w| Some((w.handle, typed_workspace(&w.workspace)?)))
            .collect();
        for (handle, workspace) in open {
            handle
                .update(cx, |_, window, cx| {
                    workspace.update(cx, |workspace, cx| workspace.apply_post_shader(window, cx));
                })
                .ok();
        }

        let program = (config.enabled && config.all_windows)
            .then(|| post_shader_program(&config).ok().flatten())
            .flatten();
        let previous = std::mem::take(&mut cx.default_global::<ShadedChildren>().windows);
        let shading = program.is_some();
        cx.default_global::<ShadedChildren>().program = program;
        if shading {
            sweep_shaded_children(cx);
        } else {
            for handle in previous {
                handle
                    .update(cx, |_, window, _| {
                        window.set_post_shader(None);
                    })
                    .ok();
            }
        }

        cx.refresh_windows();
    });
}

pub(crate) fn set_mini_pinned(mini: String, pinned: bool, cx: &mut App) {
    settings::set_layout_pinned(mini.clone(), pinned);

    let open: Vec<(AnyWindowHandle, Entity<Workspace>)> = cx
        .default_global::<WorkspaceWindows>()
        .open
        .iter()
        .filter_map(|w| Some((w.handle, typed_workspace(&w.workspace)?)))
        .collect();
    for (handle, workspace) in open {
        handle
            .update(cx, |_, window, cx| {
                workspace.update(cx, |workspace, cx| {
                    if workspace.active_layout.as_deref() == Some(mini.as_str()) {
                        workspace.set_pinned(pinned, window, cx);
                    }
                });
            })
            .ok();
    }
}

fn sweep_shaded_children(cx: &mut App) {
    let Some((source, ctx)) = cx.default_global::<ShadedChildren>().program.clone() else {
        return;
    };
    let workspaces: Vec<AnyWindowHandle> = cx
        .default_global::<WorkspaceWindows>()
        .open
        .iter()
        .map(|w| w.handle)
        .collect();
    let confirm = cx.default_global::<PostShaderConfirmWindow>().0;
    let shaded = cx.default_global::<ShadedChildren>().windows.clone();

    let cover_from = panel::shader::uses_cover(&source)
        .then(|| {
            cx.default_global::<WorkspaceWindows>()
                .open
                .iter()
                .min_by_key(|w| w.opened)
                .map(|w| w.handle.window_id().as_u64())
        })
        .flatten();
    for handle in cx.windows() {
        if workspaces.contains(&handle) || Some(handle) == confirm || shaded.contains(&handle) {
            continue;
        }
        let installed = handle
            .update(cx, |_, window, _| {
                if let Some(primary) = cover_from {
                    panel::shader::adopt_cover(
                        primary,
                        window.window_handle().window_id().as_u64(),
                    );
                }

                match panel::shader::register_program(window, &source, &ctx) {
                    Ok(id) => {
                        window.set_post_shader(Some(id));
                        true
                    }
                    Err(_) => false,
                }
            })
            .unwrap_or(false);
        if installed {
            cx.default_global::<ShadedChildren>().windows.push(handle);
        }
    }
}

/// Wakes by notifying the child's root view: a `refresh` rebuilds every view uncached,
/// which at frame cadence saturated the main thread.
fn push_child_signals(signals: [f32; 16], meta: [f32; 8], cx: &mut App) {
    let shaded = cx.default_global::<ShadedChildren>().windows.clone();
    for handle in shaded {
        let alive = handle
            .update(cx, |root, window, cx| {
                let mut meta = meta;
                meta[6] = panel::shader::cursor_presence(window);
                window.set_post_signals(signals, meta);
                cx.notify(root.entity_id());
            })
            .is_ok();
        if !alive {
            cx.default_global::<ShadedChildren>()
                .windows
                .retain(|h| *h != handle);
        }
    }
}

fn push_child_mouse(cx: &mut App) {
    let shaded = cx.default_global::<ShadedChildren>().windows.clone();
    for handle in shaded {
        let alive = handle
            .update(cx, |root, window, cx| {
                window.set_post_mouse();
                cx.notify(root.entity_id());
            })
            .is_ok();
        if !alive {
            cx.default_global::<ShadedChildren>()
                .windows
                .retain(|h| *h != handle);
        }
    }
}

fn post_shader_signals(hub: &SignalHub) -> [f32; panel::shader::SLOTS] {
    let manual = POST_SHADER_MANUAL.read().unwrap().clone();
    let mut targets = panel::shader::SlotTargets::default();
    for (slot, value) in &manual {
        if let Some(entry) = targets.slots.get_mut(*slot as usize) {
            *entry = *value;
        }
    }
    let routes = POST_SHADER_ROUTES.read().unwrap();
    if routes.is_empty() {
        for (slot, signal) in hub.pool().iter().take(targets.slots.len()).enumerate() {
            if manual.iter().any(|(at, _)| *at as usize == slot) {
                continue;
            }
            targets.slots[slot] = hub.value(signal.id).unwrap_or(0.0);
        }
        return targets.slots;
    }
    rox_panel_api::signal_ui::apply_routes(&routes, hub, &mut targets);
    targets.slots
}

struct PostShaderDriver {
    path: Option<PathBuf>,
    stamp: Option<(u64, i64)>,
    checked: Instant,
    active: bool,
    was_live: bool,
    meta: [f32; 8],
    run_when_idle: bool,
    uses_cover: bool,
    reads_cursor: bool,
    cover: u64,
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
            // The D-Bus name is per-process: release it before a survivor re-registers.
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
    dock_moved: bool,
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
                ws.reload_live_look(look, dock_moved, window, cx)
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
    let handle = window.window_handle();
    let entry = cx
        .try_global::<WorkspaceWindows>()?
        .open
        .iter()
        .find(|w| w.handle == handle)?;
    Some(typed_workspace(&entry.workspace)?.downgrade())
}

pub(crate) fn add_panel_submenu(
    menu: PopupMenu,
    owner: EntityId,
    tab_panel: Option<WeakEntity<TabPanel>>,
    window: &mut Window,
    cx: &mut App,
) -> PopupMenu {
    let Some(tabs) = tab_panel else {
        return menu;
    };
    let handle = window.window_handle();
    let Some(entity) = cx
        .default_global::<WorkspaceWindows>()
        .open
        .iter()
        .find(|w| w.handle == handle)
        .and_then(|w| typed_workspace(&w.workspace))
    else {
        return menu;
    };
    let dock = entity.read(cx).dock.downgrade();
    let workspace = entity.downgrade();
    let submenu = PopupMenu::build(window, cx, move |mut menu, window, cx| {
        let tabs_for_preset = tabs.clone();
        let workspace_for_preset = workspace.clone();
        menu = panel_presets::pick_submenu(
            menu,
            dock.clone(),
            0,
            window,
            cx,
            move |panel, window, cx| {
                add_beside(
                    &workspace_for_preset,
                    owner,
                    &tabs_for_preset,
                    panel,
                    window,
                    cx,
                );
            },
        );
        let tabs_for_plugin = tabs.clone();
        let workspace_for_plugin = workspace.clone();
        let add_plugin_panel = move |panel, window: &mut Window, cx: &mut App| {
            add_beside(
                &workspace_for_plugin,
                owner,
                &tabs_for_plugin,
                panel,
                window,
                cx,
            );
        };
        for section in catalog::sections() {
            match section.group {
                None => {
                    for def in section.panels {
                        menu = add_panel_item(menu, def, workspace.clone(), owner, tabs.clone());
                    }
                }
                Some((label, icon)) => {
                    let workspace = workspace.clone();
                    let tabs = tabs.clone();
                    menu = menu.submenu_with_icon(
                        Some(Icon::default().path(icon)),
                        rox_i18n::t!(label),
                        window,
                        cx,
                        move |mut menu, _, _| {
                            for def in section.panels {
                                menu = add_panel_item(
                                    menu,
                                    def,
                                    workspace.clone(),
                                    owner,
                                    tabs.clone(),
                                );
                            }
                            menu
                        },
                    );
                }
            }
        }
        panel_presets::plugins_submenu(menu, dock.clone(), 0, window, cx, add_plugin_panel)
    });
    menu.separator().item(
        gpui_component::menu::PopupMenuItem::submenu(
            rox_i18n::t!("workspace-context-add-panel"),
            submenu,
        )
        .icon(Icon::default().path(icons::PLUS)),
    )
}

pub(crate) fn apply_panel_preset(
    old: Arc<dyn PanelView>,
    apply: PresetApply,
    state: AppState,
    rebuilt: Rebuilt,
    cx: &mut App,
) {
    let PresetApply {
        state: preset,
        named,
    } = apply;
    let old_id = old.view().entity_id();
    let tab_slot = state
        .tab_hosts
        .read(cx)
        .groups()
        .into_iter()
        .find_map(|tabs| {
            let ix = tabs
                .read(cx)
                .panels()
                .iter()
                .position(|hosted| hosted.view().entity_id() == old_id)?;
            Some((tabs, ix))
        });
    if tab_slot.is_none() && !composite::hosts(old_id, cx) {
        log::debug!(
            "panel presets: nothing holds {} to apply {} into",
            old.panel_name(cx),
            preset.name
        );
        return;
    }

    let level = composite::level(old_id, cx);
    let hosts = state.tab_hosts.entity_id();
    let host = cx
        .default_global::<WorkspaceWindows>()
        .open
        .iter()
        .find(|w| w.state.tab_hosts.entity_id() == hosts)
        .map(|w| (w.handle, w.workspace.clone()));
    let Some((handle, workspace)) = host else {
        log::debug!("panel presets: no workspace hosts {}", preset.name);
        return;
    };

    cx.defer(move |cx| {
        let _ = handle.update(cx, |_, window, cx| {
            let Some(workspace) = typed_workspace(&workspace) else {
                return;
            };
            let dock = workspace.read(cx).dock.downgrade();
            let built = {
                let _nesting = composite::Nesting::enter(level);
                panel_presets::build(&preset, dock, window, cx)
            };
            let Some(new) = built else {
                return;
            };

            let swapped = match &tab_slot {
                // Insert before remove: a group emptied even for a moment leaves its stack.
                Some((tabs, ix)) => tabs.update(cx, |tabs, cx| {
                    tabs.insert_panel_at(new.clone(), *ix, window, cx);
                    let old = tabs
                        .panels()
                        .iter()
                        .find(|hosted| hosted.view().entity_id() == old_id)
                        .cloned();
                    match old {
                        Some(old) => {
                            rox_dock::unrecorded(|| tabs.remove_panel(old, window, cx));
                            true
                        }
                        None => false,
                    }
                }),
                None => composite::replace_hosted(old_id, new.clone(), cx),
            };
            if !swapped {
                log::debug!(
                    "panel presets: {} left its slot before {} applied",
                    old_id,
                    preset.name
                );
                return;
            }

            let named = named.map(|preset| PanelPreset {
                panel: serde_json::to_value(new.dump(cx)).unwrap_or(preset.panel),
                ..preset
            });
            rox_panel_api::panel_settings::note_preset_apply(
                old_id,
                new.view().entity_id(),
                named,
                cx,
            );
            rebuilt(new, cx);
        });
    });
}

fn add_panel_item(
    menu: PopupMenu,
    def: &'static PanelDef,
    workspace: WeakEntity<Workspace>,
    owner: EntityId,
    tabs: WeakEntity<TabPanel>,
) -> PopupMenu {
    let item = if catalog::supports_signals(def) {
        gpui_component::menu::PopupMenuItem::element(move |_, _| {
            div()
                .flex()
                .flex_1()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_SM)
                .child(div().flex_1().child(rox_i18n::t!(def.label)))
                .child(
                    svg()
                        .path(icons::AUDIO_WAVEFORM)
                        .size_3()
                        .text_color(palette::text_faint()),
                )
        })
    } else {
        gpui_component::menu::PopupMenuItem::new(rox_i18n::t!(def.label))
    };
    menu.item(
        item.icon(Icon::default().path(def.icon))
            .on_click(move |_, window, cx| {
                let Some(ws) = workspace.upgrade() else {
                    return;
                };
                let state = ws.read(cx).state.clone();
                let panel = (def.build)(&state, workspace.clone(), window, cx);
                add_beside(&workspace, owner, &tabs, panel, window, cx);
            }),
    )
}

/// Only the active canvas's own menu fills its picked empty grid. Any other panel's adds beside it.
fn add_beside(
    workspace: &WeakEntity<Workspace>,
    owner: EntityId,
    tabs: &WeakEntity<TabPanel>,
    panel: Arc<dyn PanelView>,
    window: &mut Window,
    cx: &mut App,
) {
    let panel = match workspace.upgrade() {
        Some(ws) if crate::panels::canvas::is_active(owner) => {
            ws.update(cx, |ws, cx| ws.add_to_selected_grid(panel, window, cx))
        }
        _ => Some(panel),
    };

    if let (Some(panel), Some(tabs)) = (panel, tabs.upgrade()) {
        tabs.update(cx, |tabs, cx| tabs.add_panel(panel, window, cx));
    }
}

/// Bump on incompatible panel or schema changes; a dump from another version is ignored.
pub(crate) const LAYOUT_VERSION: usize = 1;

const SAVE_DEBOUNCE: Duration = Duration::from_millis(500);

const TRANSPORT_ROW_H: f32 = 120.0;

const SEARCH_BAR_H: f32 = 52.0;

/// gpui starts a drag after two pixels, so without this gate a slipped grab lights the drop zones.
const DROP_REVEAL_DISTANCE: f32 = 24.0;

const DROP_ZONE_HEIGHT: f32 = 96.0;

struct DropReveal {
    origin: Point<Pixels>,
    revealed: bool,
}

use rox_panel_api::actions::{
    CloseWindow, JumpToPlaying, SeekBackward, SeekForward, TogglePlayback,
};

actions!(
    rox,
    [
        OpenSettings,
        OpenCatalog,
        OpenStats,
        OpenHealth,
        OpenPowerSearch,
        OpenQuickPlay,
        FocusSearch,
        IncreaseFontSize,
        DecreaseFontSize,
        ResetFontSize,
        TogglePostShader,
        Quit,
        NewWindow,
        OpenConsole,
        OpenTasks,
        RescanLibrary,
        MeasureReplayGain,
        AnalyzeTempo,
        BuildAcoustic,
        FillSortNames,
        RomanizeLibrary,
        FindDuplicates,
        TagGenres,
        OpenWelcome,
        OpenAbout,
        OpenEqualizer,
        OpenPresetPicker,
        NextTrack,
        PreviousTrack,
        StopPlayback,
        StepBackward,
        StepForward,
        OpenGoTo,
        AbRepeat,
        AddBookmark,
        AddNamedBookmark,
        PrevBookmark,
        NextBookmark,
        Cue,
        CuePrev,
        CueNext,
        CueClear,
        PlayRandom,
        ToggleMute,
        ToggleShuffle,
        CycleLoop,
        ToggleStopAfter,
        VolumeUp,
        VolumeDown,
        OpenSignals,
        OpenComposition,
        NewEmptyWindow,
        ImportWorkspace,
        ConvertLayoutToCanvas,
        ToggleQuitToTray,
        ToggleMenubar,
        ToggleDecorations,
        ToggleDesignMode,
        ToggleResizeLock,
        ToggleArtTheming,
        ToggleTheme,
        ClosePanelAction,
        ToggleContinuation,
        ToggleCrossfade,
        ToggleCrossfadeAlbums,
        SleepOff,
        PlaySimilar,
        ClearQueue,
        AbClear,
        CycleShuffleMode,
        ToggleEq,
        FlattenEq,
        ToggleExclusiveOutput,
        CycleReplayGainMode,
        ToggleFavourite,
        RenameTrack,
        TrashSelection,
        EditTags,
        PlayNext,
        AddToQueue,
        AbortScan,
        ToggleSeams,
        ToggleReadings,
        ToggleScrobbling,
        ToggleDiscord,
        ToggleBroadcast,
        ToggleCapture,
        ToggleMilkdropBackdrop,
        ToggleMilkdropHardCuts,
        RandomMilkdropPreset,
        ToggleMilkdropLock,
        ToggleBackdropShader,
        ToggleBackdropAllWindows,
        ToggleWatchFolders,
        ToggleMini,
        SaveLayout,
        SaveWorkspace,
        ReportIssue,
        OpenDiscussions,
        OpenChat
    ]
);

pub fn init(cx: &mut App) {
    closed::init(cx);
    cx.on_action(|_: &Quit, cx| cx.quit());

    cx.on_app_quit(|cx| {
        flush_pending_layouts(cx);
        async {}
    })
    .detach();
    cx.on_action(|_: &CloseWindow, cx| close_active_window(cx));

    cx.on_action(|command: &MenuCommand, cx| run_menu_command(&command.command, cx));

    cx.on_action(|_: &TogglePlayback, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state
                .player
                .update(cx, |player, _| player.toggle_pause());
        });
    });
    // No double fire: gpui only reaches global listeners when no element listener stopped
    // propagation (`dispatch_action_on_node`).
    cx.on_action(|_: &SeekBackward, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.player.update(cx, |player, _| player.seek_by(-5.0));
        });
    });

    cx.on_action(|_: &SeekForward, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.player.update(cx, |player, _| player.seek_by(5.0));
        });
    });

    cx.on_action(|_: &StepBackward, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.player.read(cx).step_by(true);
        });
    });

    cx.on_action(|_: &StepForward, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.player.read(cx).step_by(false);
        });
    });

    cx.on_action(|_: &OpenGoTo, cx| {
        with_front_workspace(cx, |ws, window, cx| ws.toggle_goto(window, cx));
    });

    cx.on_action(|_: &OpenQuickPlay, cx| {
        with_front_workspace(cx, |ws, window, cx| ws.toggle_quick_play(window, cx));
    });

    cx.on_action(|_: &FocusSearch, cx| {
        with_front_workspace(cx, |ws, window, cx| {
            ws.dock.update(cx, |dock, cx| {
                dock.focus_panel_named("search", window, cx);
            });
        });
    });
    cx.on_action(|_: &OpenSettings, cx| {
        with_front_workspace(cx, |ws, window, cx| {
            crate::settings::window::open(
                ws.state.clone(),
                cx.entity().downgrade(),
                window.window_handle(),
                ws.dock.clone(),
                cx,
            );
        });
    });
    cx.on_action(|_: &OpenStats, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            crate::stats_window::open(ws.state.clone(), cx);
        });
    });
    cx.on_action(|_: &OpenHealth, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            crate::health_window::open(ws.state.clone(), cx);
        });
    });
    cx.on_action(|_: &OpenPowerSearch, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            crate::search_window::open(ws.state.clone(), cx);
        });
    });

    cx.on_action(|_: &RescanLibrary, cx| {
        with_front_workspace(cx, |ws, _, cx| ws.rescan_library(cx));
    });
    cx.on_action(|_: &MeasureReplayGain, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.start_pass_prompt(pass_prompt::Pass::ReplayGain, cx);
        });
    });
    cx.on_action(|_: &AnalyzeTempo, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.start_pass_prompt(
                pass_prompt::Pass::Tempo {
                    retry_refused: false,
                },
                cx,
            );
        });
    });
    cx.on_action(|_: &BuildAcoustic, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.start_pass_prompt(pass_prompt::Pass::Acoustic, cx);
        });
    });
    cx.on_action(|_: &FillSortNames, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.start_pass_prompt(
                pass_prompt::Pass::SortNames {
                    scope: crate::sortnames_job::Scope::default(),
                },
                cx,
            );
        });
    });
    cx.on_action(|_: &RomanizeLibrary, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.start_pass_prompt(pass_prompt::Pass::Romanize, cx);
        });
    });
    cx.on_action(|_: &FindDuplicates, cx| {
        with_front_workspace(cx, |ws, _, cx| ws.open_duplicates(cx));
    });
    cx.on_action(|_: &TagGenres, cx| {
        with_front_workspace(cx, |ws, _, cx| ws.open_genre_tagger(cx));
    });

    cx.on_action(|_: &IncreaseFontSize, cx| nudge_font_size(1.0, cx));
    cx.on_action(|_: &DecreaseFontSize, cx| nudge_font_size(-1.0, cx));
    cx.on_action(|_: &ResetFontSize, cx| set_font_size(palette::FONT_SIZE_DEFAULT, cx));

    cx.on_action(|_: &TogglePostShader, cx| toggle_post_shader(cx));

    cx.on_action(|_: &NewWindow, cx| crate::open_workspace(cx));
    cx.on_action(|_: &OpenConsole, cx| crate::console_window::open(cx));
    cx.on_action(|_: &OpenTasks, cx| crate::tasks_window::open(cx));
    cx.on_action(|_: &OpenCatalog, cx| crate::catalog_window::open(cx));
    cx.on_action(|_: &OpenEqualizer, cx| crate::eq_window::open(cx));
    cx.on_action(|_: &OpenPresetPicker, cx| {
        crate::milkdrop_picker::open(Box::new(crate::backdrop_visual::BackdropHost), cx)
    });
    cx.on_action(|_: &OpenWelcome, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            crate::startup::welcome_window::open(ws.state.clone(), cx);
        });
    });
    cx.on_action(|_: &OpenAbout, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            crate::startup::about_window::open(ws.state.clone(), cx);
        });
    });
    cx.on_action(|_: &NextTrack, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.player.update(cx, |player, cx| player.next(cx));
        });
    });
    cx.on_action(|_: &PreviousTrack, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.player.update(cx, |player, cx| player.prev(cx));
        });
    });
    cx.on_action(|_: &StopPlayback, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.player.update(cx, |player, cx| player.stop(cx));
        });
    });

    cx.on_action(|_: &AbRepeat, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            if !rox_panel_api::position_bound::allowed(&ws.state, cx) {
                return;
            }

            ws.state.player.update(cx, |player, cx| player.ab_mark(cx));
        });
    });

    cx.on_action(|_: &AddBookmark, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            if !rox_panel_api::position_bound::allowed(&ws.state, cx) {
                return;
            }

            crate::bookmark_dialog::drop_here(ws.state.clone(), false, cx);
        });
    });
    cx.on_action(|_: &AddNamedBookmark, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            if !rox_panel_api::position_bound::allowed(&ws.state, cx) {
                return;
            }

            crate::bookmark_dialog::drop_here(ws.state.clone(), true, cx);
        });
    });

    cx.on_action(|_: &PrevBookmark, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            rox_panel_api::bookmark_ui::step(&ws.state, false, cx);
        });
    });
    cx.on_action(|_: &NextBookmark, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            rox_panel_api::bookmark_ui::step(&ws.state, true, cx);
        });
    });

    cx.on_action(|_: &Cue, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            if !rox_panel_api::position_bound::allowed(&ws.state, cx) {
                return;
            }
            let Some(now) = ws.state.player.read(cx).now_playing() else {
                return;
            };

            let position_ms = (now.position_secs.max(0.0) * 1000.0).round() as u32;
            ws.state.cues.update(cx, |cues, cx| {
                cues.add(&now.key, position_ms, cx);
            });
        });
    });
    cx.on_action(|_: &CuePrev, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            rox_panel_api::cue_ui::step(&ws.state, false, cx);
        });
    });
    cx.on_action(|_: &CueNext, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            rox_panel_api::cue_ui::step(&ws.state, true, cx);
        });
    });

    cx.on_action(|_: &CueClear, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            rox_panel_api::cue_ui::clear(&ws.state, cx);
        });
    });

    cx.on_action(|_: &PlayRandom, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            let library = ws.state.library.clone();
            ws.state
                .player
                .update(cx, |player, cx| player.play_random(&library, cx));
        });
    });

    cx.on_action(|_: &ToggleMute, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state
                .player
                .update(cx, |player, cx| player.toggle_mute(cx));
        });
    });
    cx.on_action(|_: &ToggleShuffle, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state
                .player
                .update(cx, |player, cx| player.toggle_shuffle(cx));
        });
    });
    cx.on_action(|_: &CycleLoop, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.player.update(cx, |player, cx| {
                player.cycle_loop();
                cx.notify();
            });
        });
    });
    cx.on_action(|_: &ToggleStopAfter, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state
                .player
                .update(cx, |player, cx| player.toggle_stop_after(cx));
        });
    });

    cx.on_action(|_: &ToggleContinuation, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state
                .player
                .update(cx, |player, cx| player.toggle_continuation(cx));
        });
    });

    cx.on_action(|_: &SleepOff, cx| run_menu_action(MenuAction::Sleep(SleepPick::Off), cx));

    cx.on_action(|_: &ClearQueue, cx| {
        with_front_workspace(cx, |ws, _, cx| ws.state.player.read(cx).clear_queue());
    });

    cx.on_action(|_: &AbClear, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.player.update(cx, |player, cx| player.ab_clear(cx));
        });
    });

    cx.on_action(|_: &PlaySimilar, cx| {
        if !settings::similarity_ready() {
            return;
        }

        with_front_workspace(cx, |ws, _, cx| {
            let library = ws.state.library.clone();
            ws.state
                .player
                .update(cx, |player, cx| player.play_similar(&library, cx));
        });
    });

    cx.on_action(|_: &CycleShuffleMode, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.player.update(cx, |player, cx| {
                let similar = rox_services::player::similar_ready();
                let modes: Vec<ShuffleMode> = ShuffleMode::ALL
                    .into_iter()
                    .filter(|mode| similar || *mode != ShuffleMode::Similar)
                    .collect();
                let at = modes
                    .iter()
                    .position(|mode| *mode == player.shuffle_mode())
                    .unwrap_or(0);

                player.set_shuffle_mode(modes[(at + 1) % modes.len()], cx);
            });
        });
    });

    cx.on_action(|_: &ToggleCrossfade, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state
                .player
                .update(cx, |player, cx| player.toggle_crossfade(cx));
        });
    });

    cx.on_action(|_: &ToggleCrossfadeAlbums, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.player.update(cx, |player, cx| {
                let on = !player.crossfade_albums();
                player.set_crossfade_albums(on, cx);
            });
        });
    });

    cx.on_action(|_: &CycleReplayGainMode, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.player.update(cx, |player, cx| {
                let next = match player.replay_gain().mode {
                    GainModeSetting::Off => GainModeSetting::Track,
                    GainModeSetting::Track => GainModeSetting::Album,
                    GainModeSetting::Album => GainModeSetting::Off,
                };
                player.set_replay_gain_mode(next, cx);
            });
        });
    });

    cx.on_action(|_: &ToggleExclusiveOutput, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.player.update(cx, |player, cx| {
                let on = !player.exclusive_output();
                player.set_exclusive_output(on, cx);
            });
        });
    });

    cx.on_action(|_: &ToggleEq, cx| {
        rox_services::player::set_eq_enabled(!rox_services::player::eq_enabled(), cx);
    });

    cx.on_action(|_: &FlattenEq, cx| rox_services::player::flatten_eq(cx));

    cx.on_action(|_: &ToggleFavourite, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            let Some(key) = ws.state.player.read(cx).now_playing().map(|now| now.key) else {
                return;
            };

            let Some(id) = ws.state.library.read(cx).id_for_key(&key) else {
                return;
            };

            rox_services::plugin_favourites::toggle(&ws.state.library, id, cx);
        });
    });

    cx.on_action(|_: &RenameTrack, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            let Some(&id) = ws.state.selection.read(cx).tracks().first() else {
                return;
            };

            crate::tags::title::open(ws.state.clone(), id, cx);
        });
    });

    cx.on_action(|_: &TrashSelection, cx| {
        with_front_workspace(cx, |ws, window, cx| {
            let ids = ws.state.selection.read(cx).tracks().to_vec();
            ws.confirm_trash(ws.state.clone(), ids, window, cx);
        });
    });

    cx.on_action(|_: &EditTags, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            let ids = ws.state.selection.read(cx).tracks().to_vec();
            let files = ws.state.library.read(cx).local_ids(&ids);
            if files.is_empty() {
                return;
            }

            crate::tags::editor::open(ws.state.clone(), files, cx);
        });
    });

    cx.on_action(|_: &PlayNext, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            let ids = ws.state.selection.read(cx).tracks().to_vec();
            panel::queue_tracks(&ws.state, &ids, true, cx);
        });
    });

    cx.on_action(|_: &AddToQueue, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            let ids = ws.state.selection.read(cx).tracks().to_vec();
            panel::queue_tracks(&ws.state, &ids, false, cx);
        });
    });

    // Reached only when the focused panel has no jump of its own.
    cx.on_action(|_: &JumpToPlaying, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.jumps.update(cx, |jumps, cx| jumps.jump(cx));
        });
    });

    cx.on_action(|_: &AbortScan, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state
                .library
                .update(cx, |library, cx| library.abort_scan(cx));
        });
    });
    cx.on_action(|_: &VolumeUp, cx| nudge_volume(VOLUME_STEP, cx));
    cx.on_action(|_: &VolumeDown, cx| nudge_volume(-VOLUME_STEP, cx));

    cx.on_action(|_: &OpenSignals, cx| run_menu_action(MenuAction::OpenSignals, cx));
    cx.on_action(|_: &OpenComposition, cx| run_menu_action(MenuAction::OpenComposition, cx));
    cx.on_action(|_: &NewEmptyWindow, cx| run_menu_action(MenuAction::EmptyWindow, cx));
    cx.on_action(|_: &ImportWorkspace, cx| run_menu_action(MenuAction::ImportWorkspace, cx));
    cx.on_action(|_: &ConvertLayoutToCanvas, cx| {
        run_menu_action(MenuAction::ConvertLayoutToCanvas, cx)
    });
    cx.on_action(|_: &ToggleQuitToTray, cx| run_menu_action(MenuAction::ToggleQuitToTray, cx));
    cx.on_action(|_: &ToggleMenubar, cx| run_menu_action(MenuAction::ToggleMenubar, cx));
    cx.on_action(|_: &ToggleDecorations, cx| run_menu_action(MenuAction::ToggleDecorations, cx));
    cx.on_action(|_: &ToggleDesignMode, cx| run_menu_action(MenuAction::ToggleDesignMode, cx));
    cx.on_action(|_: &ToggleArtTheming, cx| run_menu_action(MenuAction::ToggleArtTheming, cx));

    cx.on_action(|_: &ToggleTheme, cx| {
        let next = match palette::mode() {
            palette::Mode::Dark => settings::Theme::Light,
            palette::Mode::Light => settings::Theme::Dark,
        };
        settings::set_theme(next, cx);
        Settings::update(move |s| s.theme = next);
    });

    cx.on_action(|_: &ToggleResizeLock, cx| {
        let on = !settings::resize_lock();
        settings::set_resize_lock(on, cx);
        Settings::update(move |s| s.resize_lock = on);
    });

    cx.on_action(|_: &ToggleSeams, cx| {
        let on = !settings::seams();
        settings::set_seams(on, cx);
        Settings::update(move |s| s.look.bundle.appearance.seams = on);
    });

    cx.on_action(|_: &ToggleReadings, cx| {
        let on = !settings::show_readings();
        settings::set_show_readings(on, cx);
        Settings::update(move |s| s.show_readings = on);
    });

    cx.on_action(|_: &ToggleScrobbling, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.scrobbler.update(cx, |scrobbler, cx| {
                let on = !scrobbler.scrobbling();
                scrobbler.set_scrobbling(on, cx);
            });
            refresh_all_windows(cx);
        });
    });

    cx.on_action(|_: &ToggleDiscord, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            let on = !ws.state.discord.read(cx).enabled();
            Settings::update(move |s| s.accounts.discord.enabled = on);
            ws.state
                .discord
                .update(cx, |discord, cx| discord.reload_config(cx));
            refresh_all_windows(cx);
        });
    });

    cx.on_action(|_: &ToggleBroadcast, cx| {
        let on = !rox_playback::broadcast::enabled();
        Settings::update(move |s| s.broadcast.enabled = on);
        crate::integrations::broadcast::apply();
        refresh_all_windows(cx);
    });

    cx.on_action(|_: &ToggleCapture, cx| {
        let on = !rox_playback::icy::capturing();
        Settings::update(move |s| s.capture.enabled = on);
        rox_services::capture::apply();
        refresh_all_windows(cx);
    });

    cx.on_action(|_: &ToggleMilkdropBackdrop, cx| {
        let mut config = settings::backdrop_visual();
        config.enabled = !config.enabled;
        crate::backdrop_visual::switch(config, cx);
    });

    cx.on_action(|_: &ToggleMilkdropHardCuts, cx| {
        let mut config = settings::backdrop_visual();
        config.hard_cuts = !config.hard_cuts;
        crate::backdrop_visual::switch(config, cx);
    });

    cx.on_action(|_: &RandomMilkdropPreset, cx| crate::backdrop_visual::random_preset(cx));

    cx.on_action(|_: &ToggleBackdropShader, cx| {
        let mut config = backdrop_shader_config();
        config.enabled = !config.enabled;
        write_backdrop_shader(config, cx);
    });

    cx.on_action(|_: &ToggleBackdropAllWindows, cx| {
        set_backdrop_all_windows(!rox_design::palette::backdrop_all_windows(), cx);
    });

    cx.on_action(|_: &ToggleWatchFolders, cx| {
        let Some((_, state)) = rox_panel_api::windows::front_workspace(cx) else {
            return;
        };

        state
            .library
            .update(cx, |library, cx| library.set_watch(!library.watch_on(), cx));
    });

    cx.on_action(|_: &ToggleMilkdropLock, cx| {
        crate::backdrop_visual::set_locked(!settings::backdrop_visual().locked, cx);
    });

    cx.on_action(|_: &ToggleMini, cx| {
        with_front_workspace(cx, |ws, window, cx| ws.toggle_mini(window, cx));
    });

    cx.on_action(|_: &SaveLayout, cx| {
        with_front_workspace(cx, |ws, window, cx| ws.open_save_dialog(window, cx));
    });

    cx.on_action(|_: &SaveWorkspace, cx| {
        with_front_workspace(cx, |ws, window, cx| {
            ws.open_save_workspace_dialog(window, cx)
        });
    });

    cx.on_action(|_: &ReportIssue, cx| run_menu_action(MenuAction::ReportIssue, cx));
    cx.on_action(|_: &OpenDiscussions, cx| run_menu_action(MenuAction::OpenDiscussions, cx));
    cx.on_action(|_: &OpenChat, cx| run_menu_action(MenuAction::OpenChat, cx));

    cx.on_action(|_: &ClosePanelAction, cx| {
        with_front_workspace(cx, |_, window, cx| {
            window.dispatch_action(Box::new(rox_dock::ClosePanel), cx);
        });
    });
}

const VOLUME_STEP: f32 = 0.05;

fn nudge_volume(delta: f32, cx: &mut App) {
    with_front_workspace(cx, move |ws, _, cx| {
        ws.state.player.update(cx, |player, cx| {
            let volume = (player.volume() + delta).clamp(0.0, 1.0);
            player.set_volume(volume, cx);
        });
    });
}

fn run_menu_action(action: MenuAction, cx: &mut App) {
    with_front_workspace(cx, move |ws, window, cx| ws.run(action, window, cx));
}

fn nudge_font_size(delta: f32, cx: &mut App) {
    set_font_size(palette::app_font_size() + delta, cx);
}

fn set_font_size(size: f32, cx: &mut App) {
    let size = size.clamp(palette::FONT_SIZE_MIN, palette::FONT_SIZE_MAX);
    palette::set_app_font_size(size, cx);
    Settings::update(move |s| s.app_font_size = size);

    cx.refresh_windows();
}

fn register_panels(state: &AppState, workspace: WeakEntity<Workspace>, cx: &mut App) {
    let s = state.clone();
    register_panel(cx, "library", move |_, _, info, window, cx| {
        let config: LibraryConfig = panel::config_from_info(info);
        Box::new(cx.new(|cx| LibraryPanel::new(s.clone(), config, window, cx)))
    });

    macro_rules! configured {
        ($name:literal, $panel:ty) => {{
            let s = state.clone();
            register_panel(cx, $name, move |_, _, info, _, cx| {
                let config = panel::config_from_info(info);
                Box::new(cx.new(|cx| <$panel>::new(s.clone(), config, cx)))
            });
        }};
    }

    macro_rules! configured_windowed {
        ($name:literal, $panel:ty) => {{
            let s = state.clone();
            register_panel(cx, $name, move |_, _, info, window, cx| {
                let config = panel::config_from_info(info);
                Box::new(cx.new(|cx| <$panel>::new(s.clone(), config, window, cx)))
            });
        }};
    }

    let s = state.clone();
    register_panel(cx, "filter", move |_, _, info, window, cx| {
        let config: FilterConfig = panel::config_from_info(info);
        Box::new(cx.new(|cx| FilterPanel::new(s.clone(), config, window, cx)))
    });

    let s = state.clone();
    register_panel(cx, "folder tree", move |_, _, info, window, cx| {
        let config = panel::config_from_info(info);
        Box::new(cx.new(|cx| FolderTreePanel::new(s.clone(), config, window, cx)))
    });
    configured!("seek", SeekStripPanel);
    configured!("track info", TrackInfoPanel);
    configured!("status", StatusPanel);
    configured!("cover art", CoverArtPanel);
    configured!("metadata", MetadataPanel);
    configured!("lyrics", LyricsPanel);
    configured!("biography", BiographyPanel);
    configured!("output", OutputPanel);
    configured_windowed!("history", HistoryPanel);
    configured!("bookmarks", BookmarksPanel);

    configured_windowed!("stations", StationsPanel);
    configured_windowed!("source browser", SourceBrowserPanel);
    configured_windowed!("queue", QueuePanel);
    configured!("queue widget", QueueWidgetPanel);
    configured!("custom controls", ControlsPanel);
    configured!("eq widget", EqWidgetPanel);
    configured!("stats widget", StatsWidgetPanel);
    configured!("health widget", HealthWidgetPanel);
    // The retired rating and favourite panels restore as track info cards. [compat]
    for (name, piece) in [
        ("rating", rox_panels::transport::InfoPiece::Rating),
        ("favourite", rox_panels::transport::InfoPiece::Favourite),
    ] {
        let s = state.clone();
        register_panel(cx, name, move |_, _, info, _, cx| {
            let mut config: rox_panels::transport::TrackInfoConfig = panel::config_from_info(info);
            config.items = vec![piece];
            Box::new(cx.new(|cx| TrackInfoPanel::new(s.clone(), config, cx)))
        });
    }
    configured_windowed!("playlists", PlaylistsPanel);

    macro_rules! composite {
        ($name:literal, $panel:ty) => {{
            let s = state.clone();
            let ws = workspace.clone();
            register_panel(
                cx,
                $name,
                move |dock_area, panel_state, info, window, cx| {
                    let config = panel::config_from_info(info);
                    let slots = composite::restore_slots(&dock_area, panel_state, window, cx);
                    Box::new(
                        cx.new(|cx| <$panel>::restore(s.clone(), ws.clone(), config, slots, cx)),
                    )
                },
            );
        }};
    }
    composite!("drawer", DrawerPanel);
    composite!("group", GroupPanel);
    composite!("overlay", OverlayPanel);
    // "depth" was this panel's old name; saved layouts still use it.
    composite!("depth", OverlayPanel);
    composite!("slide", SlidePanel);

    let s = state.clone();
    let ws = workspace.clone();
    register_panel(cx, "canvas", move |_, _, info, window, cx| {
        let config = panel::config_from_info(info);
        Box::new(cx.new(|cx| CanvasPanel::restore(s.clone(), ws.clone(), config, window, cx)))
    });

    let s = state.clone();
    register_panel(cx, "album grid", move |_, _, info, window, cx| {
        let config: GridConfig = panel::config_from_info(info);
        Box::new(cx.new(|cx| GridPanel::new(s.clone(), config, window, cx)))
    });

    let s = state.clone();
    register_panel(cx, "artist grid", move |_, _, info, window, cx| {
        let config: ArtistGridConfig = panel::config_from_info(info);
        Box::new(cx.new(|cx| ArtistGridPanel::new(s.clone(), config, window, cx)))
    });

    let s = state.clone();
    register_panel(cx, "genre grid", move |_, _, info, window, cx| {
        let config: GenreGridConfig = panel::config_from_info(info);
        Box::new(cx.new(|cx| GenreGridPanel::new(s.clone(), config, window, cx)))
    });

    let s = state.clone();
    register_panel(cx, "art view", move |_, _, info, window, cx| {
        let config: ArtConfig = panel::config_from_info(info);
        Box::new(cx.new(|cx| ArtPanel::new(s.clone(), config, window, cx)))
    });

    let s = state.clone();
    register_panel(cx, "search", move |_, _, info, window, cx| {
        let config: SearchConfig = panel::config_from_info(info);
        Box::new(cx.new(|cx| SearchPanel::new(s.clone(), config, window, cx)))
    });
    configured!("playback", TransportPanel);
    configured!("volume", VolumePanel);
    configured!("spectrum", SpectrumPanel);
    configured!("spectrogram", SpectrogramPanel);
    configured!("oscilloscope", OscilloscopePanel);
    configured!("waveform", WaveformPanel);
    configured!("vu meter", VuPanel);

    configured!("shader", ShaderPanel);
    configured!("milkdrop", MilkdropPanel);
    configured!("renderer", crate::panels::renderer::RendererPanel);
    configured!("drag anchor", DragAnchorPanel);
    configured!("spacer", SpacerPanel);
    configured!("theme toggle", ThemeTogglePanel);

    let s = state.clone();
    let ws = workspace.clone();
    register_panel(cx, "window controls", move |_, _, info, _, cx| {
        let config: WindowControlsConfig = panel::config_from_info(info);
        Box::new(cx.new(|cx| WindowControlsPanel::new(s.clone(), ws.clone(), config, cx)))
    });
    // The retired mini toggle panel restores as window controls. [compat]
    let s = state.clone();
    let ws = workspace.clone();
    register_panel(cx, "mini toggle", move |_, _, info, _, cx| {
        let mut config: WindowControlsConfig = panel::config_from_info(info);
        config.items = vec![ControlItem::Mini];
        Box::new(cx.new(|cx| WindowControlsPanel::new(s.clone(), ws.clone(), config, cx)))
    });
    let s = state.clone();
    register_panel(cx, "menu", move |_, _, info, _, cx| {
        let config: MenuConfig = panel::config_from_info(info);
        Box::new(cx.new(|cx| MenuPanel::new(s.clone(), workspace.clone(), config, cx)))
    });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SleepPick {
    Off,
    Min15,
    Min30,
    Min60,
    Min90,
}

impl SleepPick {
    fn minutes(self) -> Option<u64> {
        match self {
            SleepPick::Off => None,
            SleepPick::Min15 => Some(15),
            SleepPick::Min30 => Some(30),
            SleepPick::Min60 => Some(60),
            SleepPick::Min90 => Some(90),
        }
    }

    #[cfg(any(target_os = "macos", test))]
    fn id(self) -> &'static str {
        match self {
            SleepPick::Off => "off",
            SleepPick::Min15 => "15",
            SleepPick::Min30 => "30",
            SleepPick::Min60 => "60",
            SleepPick::Min90 => "90",
        }
    }

    fn from_id(id: &str) -> Option<SleepPick> {
        Some(match id {
            "off" => SleepPick::Off,
            "15" => SleepPick::Min15,
            "30" => SleepPick::Min30,
            "60" => SleepPick::Min60,
            "90" => SleepPick::Min90,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy)]
pub(crate) enum MenuAction {
    NewWindow,
    EmptyWindow,
    TogglePlayback,
    Stop,
    AbRepeat,
    GoToTime,
    Sleep(SleepPick),
    Next,
    Previous,
    OpenSettings,
    OpenCatalog,
    OpenStats,
    OpenHealth,
    OpenPowerSearch,
    OpenQuickPlay,
    OpenConsole,
    OpenTasks,
    OpenEqualizer,
    RescanLibrary,
    MeasureReplayGain,
    AnalyzeTempo,
    BuildAcoustic,
    FillSortNames,
    RomanizeLibrary,
    FindDuplicates,
    TagGenres,
    OpenSignals,
    OpenComposition,
    OpenWelcome,
    OpenAbout,
    ReportIssue,
    OpenDiscussions,
    OpenChat,
    ToggleMenubar,
    ToggleDecorations,
    ToggleDesignMode,
    ToggleArtTheming,
    TogglePostShader,
    ImportWorkspace,
    ConvertLayoutToCanvas,
    OpenPanel(&'static PanelDef),
    ToggleQuitToTray,
    CloseWindow,
    Quit,
}

#[derive(Clone, Copy)]
pub(crate) struct MenuItem {
    pub(crate) label: &'static str,
    pub(crate) icon: &'static str,
    pub(crate) action: MenuAction,
}

#[derive(Clone, PartialEq, Eq, gpui::Action)]
#[action(namespace = rox, no_json)]
pub(crate) struct MenuCommand {
    pub(crate) command: String,
}

impl MenuAction {
    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn command_id(self) -> Option<String> {
        let id = match self {
            MenuAction::TogglePlayback
            | MenuAction::OpenSettings
            | MenuAction::OpenStats
            | MenuAction::Quit => return None,
            MenuAction::NewWindow => "new-window".into(),
            MenuAction::EmptyWindow => "empty-window".into(),
            MenuAction::Stop => "stop".into(),
            MenuAction::AbRepeat => "ab-repeat".into(),
            MenuAction::GoToTime => "go-to-time".into(),
            MenuAction::Sleep(pick) => format!("sleep:{}", pick.id()),
            MenuAction::Next => "next".into(),
            MenuAction::Previous => "previous".into(),
            MenuAction::OpenHealth => "health".into(),
            MenuAction::OpenPowerSearch => "power-search".into(),
            MenuAction::OpenQuickPlay => "quick-play".into(),
            MenuAction::OpenConsole => "console".into(),
            MenuAction::OpenTasks => "tasks".into(),
            MenuAction::OpenCatalog => "catalog".into(),
            MenuAction::OpenEqualizer => "equalizer".into(),
            MenuAction::RescanLibrary => "rescan-library".into(),
            MenuAction::MeasureReplayGain => "measure-replaygain".into(),
            MenuAction::AnalyzeTempo => "analyze-tempo".into(),
            MenuAction::BuildAcoustic => "build-acoustic".into(),
            MenuAction::FillSortNames => "fill-sort-names".into(),
            MenuAction::RomanizeLibrary => "romanize-library".into(),
            MenuAction::FindDuplicates => "find-duplicates".into(),
            MenuAction::TagGenres => "tag-genres".into(),
            MenuAction::OpenSignals => "signals".into(),
            MenuAction::OpenComposition => "composition".into(),
            MenuAction::OpenWelcome => "welcome".into(),
            MenuAction::OpenAbout => "about".into(),
            MenuAction::ReportIssue => "report-issue".into(),
            MenuAction::OpenDiscussions => "discussions".into(),
            MenuAction::OpenChat => "chat".into(),
            MenuAction::ToggleMenubar => "toggle-menubar".into(),
            MenuAction::ToggleDecorations => "toggle-decorations".into(),
            MenuAction::ToggleDesignMode => "toggle-design-mode".into(),
            MenuAction::ToggleArtTheming => "toggle-art-theming".into(),
            MenuAction::TogglePostShader => "toggle-post-shader".into(),
            MenuAction::ImportWorkspace => "import-workspace".into(),
            MenuAction::ConvertLayoutToCanvas => "layout-to-canvas".into(),
            MenuAction::ToggleQuitToTray => "toggle-quit-to-tray".into(),
            MenuAction::CloseWindow => "close-window".into(),
            // Keyed by registry name: a translator rewording the label would break the round trip.
            MenuAction::OpenPanel(def) => format!("panel:{}", def.name),
        };
        Some(id)
    }

    fn from_command_id(id: &str) -> Option<MenuAction> {
        if let Some(pick) = id.strip_prefix("sleep:") {
            return SleepPick::from_id(pick).map(MenuAction::Sleep);
        }
        if let Some(name) = id.strip_prefix("panel:") {
            return catalog::sections()
                .flat_map(|section| section.panels.iter())
                .find(|def| def.name == name)
                .map(MenuAction::OpenPanel);
        }
        Some(match id {
            "new-window" => MenuAction::NewWindow,
            "empty-window" => MenuAction::EmptyWindow,
            "stop" => MenuAction::Stop,
            "ab-repeat" => MenuAction::AbRepeat,
            "go-to-time" => MenuAction::GoToTime,
            "next" => MenuAction::Next,
            "previous" => MenuAction::Previous,
            "health" => MenuAction::OpenHealth,
            "power-search" => MenuAction::OpenPowerSearch,
            "quick-play" => MenuAction::OpenQuickPlay,
            "console" => MenuAction::OpenConsole,
            "tasks" => MenuAction::OpenTasks,
            "catalog" => MenuAction::OpenCatalog,
            "equalizer" => MenuAction::OpenEqualizer,
            "rescan-library" => MenuAction::RescanLibrary,
            "measure-replaygain" => MenuAction::MeasureReplayGain,
            "analyze-tempo" => MenuAction::AnalyzeTempo,
            "build-acoustic" => MenuAction::BuildAcoustic,
            "fill-sort-names" => MenuAction::FillSortNames,
            "romanize-library" => MenuAction::RomanizeLibrary,
            "find-duplicates" => MenuAction::FindDuplicates,
            "tag-genres" => MenuAction::TagGenres,
            "signals" => MenuAction::OpenSignals,
            "composition" => MenuAction::OpenComposition,
            "welcome" => MenuAction::OpenWelcome,
            "about" => MenuAction::OpenAbout,
            "report-issue" => MenuAction::ReportIssue,
            "discussions" => MenuAction::OpenDiscussions,
            "chat" => MenuAction::OpenChat,
            "toggle-menubar" => MenuAction::ToggleMenubar,
            "toggle-decorations" => MenuAction::ToggleDecorations,
            "toggle-design-mode" => MenuAction::ToggleDesignMode,
            "toggle-art-theming" => MenuAction::ToggleArtTheming,
            "toggle-post-shader" => MenuAction::TogglePostShader,
            "import-workspace" => MenuAction::ImportWorkspace,
            "layout-to-canvas" => MenuAction::ConvertLayoutToCanvas,
            "toggle-quit-to-tray" => MenuAction::ToggleQuitToTray,
            "close-window" => MenuAction::CloseWindow,
            _ => return None,
        })
    }
}

fn front_workspace_entity(cx: &mut App) -> Option<(AnyWindowHandle, Entity<Workspace>)> {
    cx.default_global::<WorkspaceWindows>()
        .open
        .iter()
        .find_map(|w| Some((w.handle, typed_workspace(&w.workspace)?)))
}

/// Deferred: updating a window already on the update stack is refused.
pub(crate) fn with_front_workspace(
    cx: &mut App,
    f: impl FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static,
) {
    cx.defer(move |cx| {
        let Some((handle, workspace)) = front_workspace_entity(cx) else {
            return;
        };
        let _ = handle.update(cx, |_, window, cx| {
            workspace.update(cx, |ws, cx| f(ws, window, cx));
        });
    });
}

pub(crate) fn dock_back_home(panel: Arc<dyn PanelView>, cx: &mut App) {
    with_front_workspace(cx, move |ws, window, cx| {
        let placement = catalog::def_for(panel.panel_name(cx))
            .map(|def| def.placement)
            .unwrap_or(PanelPlacement::Center);

        match placement {
            PanelPlacement::Center => ws.add_center(panel, window, cx),
            PanelPlacement::Bottom => ws.add_bottom(panel, window, cx),
            PanelPlacement::Top => ws.add_top(panel, window, cx),
        }
    });
}

pub(crate) fn trash_tracks(state: AppState, ids: Vec<i64>, cx: &mut App) {
    with_front_workspace(cx, move |ws, window, cx| {
        ws.confirm_trash(state, ids, window, cx)
    });
}

pub(crate) fn confirm_delete(ask: rox_panel_api::openers::Confirm, cx: &mut App) {
    with_front_workspace(cx, move |ws, window, cx| {
        ws.raise_confirm(LayoutDialog::ConfirmDelete(ask), window, cx);
    });
}

/// A library file that isn't a database gets one offer to start over. It never moves unasked.
fn offer_fresh_library(library: &Entity<Library>, cx: &mut App) {
    if !library.read(cx).damaged() {
        return;
    }

    let library = library.clone();
    let ask = rox_panel_api::openers::Confirm {
        title: rox_i18n::t!("library-damaged-title"),
        body: rox_i18n::t!("library-damaged-body"),
        yes: rox_i18n::t!("library-damaged-yes"),
        run: Box::new(move |cx| library.update(cx, |library, cx| library.start_fresh(cx))),
    };
    confirm_delete(ask, cx);
}

pub(crate) fn go_to_source(
    state: AppState,
    source: String,
    target: rox_services::plugins::Target,
    window: &mut Window,
    cx: &mut App,
) {
    if source_browser::go_to_open(&state, &source, &target, window, cx) {
        return;
    }

    with_front_workspace(cx, move |ws, window, cx| {
        let browser = source_browser::opened_at(ws.state.clone(), source, &target, window, cx);
        ws.add_center(Arc::new(browser), window, cx);
    });
}

fn run_menu_command(command: &str, cx: &mut App) {
    let Some((kind, name)) = command.split_once(':') else {
        match command {
            "workspace-save-new" => {
                with_front_workspace(cx, |ws, window, cx| {
                    ws.open_save_workspace_dialog(window, cx)
                });
            }
            "layout-save-new" => {
                with_front_workspace(cx, |ws, window, cx| ws.open_save_dialog(window, cx));
            }
            _ => {
                if let Some(action) = MenuAction::from_command_id(command) {
                    with_front_workspace(cx, move |ws, window, cx| ws.run(action, window, cx));
                }
            }
        }
        return;
    };
    let name = name.to_string();
    match kind {
        "workspace-apply" => with_front_workspace(cx, move |ws, _, cx| {
            ws.run_workspace(name, WorkspaceTarget::Apply, cx)
        }),
        "workspace-save" => with_front_workspace(cx, move |ws, _, cx| {
            ws.run_workspace(name, WorkspaceTarget::Overwrite, cx)
        }),
        "layout-new" => with_front_workspace(cx, move |ws, _, cx| {
            ws.run_layout(name, LayoutTarget::NewWindow, cx)
        }),
        "layout-save" => with_front_workspace(cx, move |ws, _, cx| {
            ws.run_layout(name, LayoutTarget::Overwrite, cx)
        }),
        "layout-apply" => with_front_workspace(cx, move |ws, _, cx| {
            ws.run_layout(name, LayoutTarget::Apply, cx)
        }),
        "kept-look" => {
            if let Some(kept) = settings::look_history::list()
                .into_iter()
                .find(|kept| kept.path.file_name().is_some_and(|file| *file == *name))
            {
                restore_kept_look_in_front(kept.path, cx);
            }
        }
        "panel-preset"
        | "panel-preset-window"
        | "panel-preset-global"
        | "panel-preset-global-window" => {
            let (scope, target) = match kind {
                "panel-preset" => (SaveScope::Workspace, PanelTarget::Open),
                "panel-preset-window" => (SaveScope::Workspace, PanelTarget::NewWindow),
                "panel-preset-global" => (SaveScope::Global, PanelTarget::Open),
                _ => (SaveScope::Global, PanelTarget::NewWindow),
            };
            with_front_workspace(cx, move |ws, window, cx| {
                ws.run_panel_preset(scope, name, target, window, cx)
            })
        }
        // "<plugin>/<entry>": a plugin id has no slash, an entry name may.
        "plugin-panel" | "plugin-panel-window" => {
            let target = match kind {
                "plugin-panel" => PanelTarget::Open,
                _ => PanelTarget::NewWindow,
            };
            if let Some((plugin, entry)) = name.split_once('/') {
                let (plugin, entry) = (plugin.to_string(), entry.to_string());
                with_front_workspace(cx, move |ws, window, cx| {
                    ws.run_plugin_panel(&plugin, &entry, target, window, cx)
                });
            }
        }

        "panel-window" => {
            if let Some(def) = catalog::sections()
                .flat_map(|section| section.panels.iter())
                .find(|def| def.name == name)
            {
                with_front_workspace(cx, move |ws, window, cx| {
                    ws.open_panel_window(def, window, cx)
                });
            }
        }

        _ => {
            if let Some(action) = MenuAction::from_command_id(command) {
                with_front_workspace(cx, move |ws, window, cx| ws.run(action, window, cx));
            }
        }
    }
}

pub(crate) fn panel_menu_item(def: &'static PanelDef) -> MenuItem {
    MenuItem {
        label: def.label,
        icon: def.icon,
        action: MenuAction::OpenPanel(def),
    }
}

#[derive(Clone, Copy)]
pub(crate) enum LayoutTarget {
    NewWindow,
    Overwrite,
    Apply,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PanelTarget {
    Open,
    NewWindow,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum WorkspaceTarget {
    Overwrite,
    Apply,
}

pub(crate) enum MenuEntry {
    Item(MenuItem),
    Section(&'static str),
    Panels(&'static PanelSection),
    LayoutsSubmenu {
        label: &'static str,
        icon: &'static str,
        target: LayoutTarget,
        with_new: bool,
    },
    PresetsSubmenu {
        label: &'static str,
        icon: &'static str,
        target: PanelTarget,
    },
    PanelWindowsSubmenu {
        label: &'static str,
        icon: &'static str,
    },
    PluginsSubmenu {
        label: &'static str,
        icon: &'static str,
        target: PanelTarget,
    },
    WorkspacesSubmenu {
        label: &'static str,
        icon: &'static str,
        target: WorkspaceTarget,
        with_new: bool,
    },
    KeptLooksSubmenu {
        label: &'static str,
        icon: &'static str,
    },
}

pub(crate) struct Menu {
    pub(crate) label: &'static str,
    pub(crate) entries: &'static [MenuEntry],
}

pub(crate) const MENUS: &[Menu] = &[
    Menu {
        label: "menu-application",
        entries: &[
            MenuEntry::Item(MenuItem {
                label: "menu-settings",
                icon: icons::SETTINGS,
                action: MenuAction::OpenSettings,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-catalog",
                icon: icons::GALLERY,
                action: MenuAction::OpenCatalog,
            }),
            MenuEntry::Section("menu-section-tuning"),
            MenuEntry::Item(MenuItem {
                label: "menu-equalizer",
                icon: icons::AUDIO_LINES,
                action: MenuAction::OpenEqualizer,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-signals",
                icon: icons::AUDIO_WAVEFORM,
                action: MenuAction::OpenSignals,
            }),
            MenuEntry::Section("menu-section-app"),
            MenuEntry::Item(MenuItem {
                label: "menu-tasks",
                icon: icons::LIST_CHECKS,
                action: MenuAction::OpenTasks,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-console",
                icon: icons::FILE_TEXT,
                action: MenuAction::OpenConsole,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-report-issue",
                icon: icons::BUG,
                action: MenuAction::ReportIssue,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-discussions",
                icon: icons::MESSAGES,
                action: MenuAction::OpenDiscussions,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-chat",
                icon: icons::HASH,
                action: MenuAction::OpenChat,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-welcome",
                icon: icons::INFO,
                action: MenuAction::OpenWelcome,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-about",
                icon: icons::LOGO,
                action: MenuAction::OpenAbout,
            }),
            MenuEntry::Section("menu-section-session"),
            MenuEntry::Item(MenuItem {
                label: "menu-exit",
                icon: icons::CLOSE,
                action: MenuAction::Quit,
            }),
        ],
    },
    Menu {
        label: "menu-library",
        entries: &[
            MenuEntry::Item(MenuItem {
                label: "menu-health",
                icon: icons::ACTIVITY,
                action: MenuAction::OpenHealth,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-power-search",
                icon: icons::SEARCH,
                action: MenuAction::OpenPowerSearch,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-quick-play",
                icon: icons::KEYBOARD,
                action: MenuAction::OpenQuickPlay,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-rescan-library",
                icon: icons::REFRESH_CW,
                action: MenuAction::RescanLibrary,
            }),
            MenuEntry::Section("menu-section-analyze"),
            MenuEntry::Item(MenuItem {
                label: "menu-measure-replaygain",
                icon: icons::GAUGE,
                action: MenuAction::MeasureReplayGain,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-analyze-tempo",
                icon: icons::ACTIVITY,
                action: MenuAction::AnalyzeTempo,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-build-acoustic",
                icon: icons::AUDIO_WAVEFORM,
                action: MenuAction::BuildAcoustic,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-fill-sort-names",
                icon: icons::ALIGN_LEFT,
                action: MenuAction::FillSortNames,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-romanize-library",
                icon: icons::GLOBE,
                action: MenuAction::RomanizeLibrary,
            }),
            MenuEntry::Section("menu-section-maintain"),
            MenuEntry::Item(MenuItem {
                label: "menu-find-duplicates",
                icon: icons::COPY,
                action: MenuAction::FindDuplicates,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-tag-genres",
                icon: icons::TAG,
                action: MenuAction::TagGenres,
            }),
        ],
    },
    Menu {
        label: "menu-playback",
        entries: &[
            MenuEntry::Item(MenuItem {
                label: "playback-item-play",
                icon: icons::PLAY,
                action: MenuAction::TogglePlayback,
            }),
            MenuEntry::Item(MenuItem {
                label: "playback-item-stop",
                icon: icons::STOP,
                action: MenuAction::Stop,
            }),
            MenuEntry::Item(MenuItem {
                label: "playback-item-ab-repeat",
                icon: icons::MOVE_HORIZONTAL,
                action: MenuAction::AbRepeat,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-go-to-time",
                icon: icons::CLOCK,
                action: MenuAction::GoToTime,
            }),
            MenuEntry::Section("menu-section-sleep"),
            MenuEntry::Item(MenuItem {
                label: "playback-sleep-15",
                icon: icons::MOON,
                action: MenuAction::Sleep(SleepPick::Min15),
            }),
            MenuEntry::Item(MenuItem {
                label: "playback-sleep-30",
                icon: icons::MOON,
                action: MenuAction::Sleep(SleepPick::Min30),
            }),
            MenuEntry::Item(MenuItem {
                label: "playback-sleep-60",
                icon: icons::MOON,
                action: MenuAction::Sleep(SleepPick::Min60),
            }),
            MenuEntry::Item(MenuItem {
                label: "playback-sleep-90",
                icon: icons::MOON,
                action: MenuAction::Sleep(SleepPick::Min90),
            }),
            MenuEntry::Item(MenuItem {
                label: "playback-sleep-off",
                icon: icons::CLOCK,
                action: MenuAction::Sleep(SleepPick::Off),
            }),
            MenuEntry::Section("menu-section-track"),
            MenuEntry::Item(MenuItem {
                label: "playback-item-next",
                icon: icons::SKIP_FORWARD,
                action: MenuAction::Next,
            }),
            MenuEntry::Item(MenuItem {
                label: "playback-item-previous",
                icon: icons::SKIP_BACK,
                action: MenuAction::Previous,
            }),
            MenuEntry::Section("menu-section-listening"),
            MenuEntry::Item(MenuItem {
                label: "menu-stats",
                icon: icons::CHART_PIE,
                action: MenuAction::OpenStats,
            }),
        ],
    },
    Menu {
        label: "menu-window",
        entries: &[
            MenuEntry::Item(MenuItem {
                label: "menu-new-window",
                icon: icons::PLUS,
                action: MenuAction::NewWindow,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-empty-window",
                icon: icons::SQUARE_DASHED,
                action: MenuAction::EmptyWindow,
            }),
            MenuEntry::PanelWindowsSubmenu {
                label: "menu-new-window-from-panel",
                icon: icons::EXTERNAL_LINK,
            },
            MenuEntry::Section("menu-section-interface"),
            MenuEntry::Item(MenuItem {
                label: "menu-design-mode",
                icon: icons::LAYOUT_DASHBOARD,
                action: MenuAction::ToggleDesignMode,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-hide-menubar",
                icon: icons::EYE,
                action: MenuAction::ToggleMenubar,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-os-decorations",
                icon: icons::APP_WINDOW,
                action: MenuAction::ToggleDecorations,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-song-theming",
                icon: icons::DISC,
                action: MenuAction::ToggleArtTheming,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-overlay-shader",
                icon: icons::BLEND,
                action: MenuAction::TogglePostShader,
            }),
            MenuEntry::Section("menu-section-session"),
            MenuEntry::Item(MenuItem {
                label: "menu-remain-in-tray",
                icon: icons::MINIMIZE,
                action: MenuAction::ToggleQuitToTray,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-close",
                icon: icons::CLOSE,
                action: MenuAction::CloseWindow,
            }),
        ],
    },
    Menu {
        label: "menu-workspace",
        entries: &[
            MenuEntry::WorkspacesSubmenu {
                label: "menu-apply-workspace",
                icon: icons::GALLERY,
                target: WorkspaceTarget::Apply,
                with_new: false,
            },
            MenuEntry::WorkspacesSubmenu {
                label: "menu-save-workspace",
                icon: icons::DOWNLOAD,
                target: WorkspaceTarget::Overwrite,
                with_new: true,
            },
            MenuEntry::Item(MenuItem {
                label: "menu-import-workspace",
                icon: icons::UPLOAD,
                action: MenuAction::ImportWorkspace,
            }),
            MenuEntry::KeptLooksSubmenu {
                label: "menu-restore-earlier-layout",
                icon: icons::ITERATION_CCW,
            },
            MenuEntry::Section("menu-section-layouts"),
            MenuEntry::LayoutsSubmenu {
                label: "menu-new-window-from-layout",
                icon: icons::LAYOUT_DASHBOARD,
                target: LayoutTarget::NewWindow,
                with_new: false,
            },
            MenuEntry::LayoutsSubmenu {
                label: "menu-save-layout",
                icon: icons::FOLDER_PLUS,
                target: LayoutTarget::Overwrite,
                with_new: true,
            },
            MenuEntry::LayoutsSubmenu {
                label: "menu-apply-layout",
                icon: icons::DOWNLOAD,
                target: LayoutTarget::Apply,
                with_new: false,
            },
        ],
    },
    Menu {
        label: "menu-panels",
        entries: &[
            MenuEntry::Item(MenuItem {
                label: "menu-composition",
                icon: icons::LAYERS,
                action: MenuAction::OpenComposition,
            }),
            MenuEntry::PresetsSubmenu {
                label: "menu-panels-presets",
                icon: icons::COPY,
                target: PanelTarget::Open,
            },
            MenuEntry::Panels(&catalog::APPLICATION),
            MenuEntry::Panels(&catalog::ARRANGEMENT),
            MenuEntry::Panels(&catalog::CONTROLS),
            MenuEntry::Panels(&catalog::CATALOGUE),
            MenuEntry::Panels(&catalog::DETAILS),
            MenuEntry::Panels(&catalog::VISUALIZERS),
            MenuEntry::Panels(&catalog::WIDGETS),
            MenuEntry::PluginsSubmenu {
                label: catalog::PLUGINS_LABEL,
                icon: catalog::PLUGINS_ICON,
                target: PanelTarget::Open,
            },
        ],
    },
];

pub(crate) fn plugins_show() -> bool {
    !catalog::plugin_sections().is_empty()
}

pub(crate) fn kept_looks_show() -> bool {
    !settings::look_history::list().is_empty()
}

pub(crate) fn kept_look_label(at: chrono::NaiveDateTime, now: chrono::NaiveDateTime) -> String {
    use chrono::{Datelike, Timelike};

    let shown = settings::look_history::local(at);
    let when = rox_i18n::format::format_datetime_seconds(
        shown.year(),
        shown.month() as u8,
        shown.day() as u8,
        shown.hour() as u8,
        shown.minute() as u8,
        shown.second() as u8,
    );
    let ago = rox_core::fmt::fmt_ago((now - at).num_seconds());

    rox_i18n::t!("menu-earlier-layout", when = when, ago = ago).to_string()
}

pub(crate) fn restore_kept_look_in_front(path: PathBuf, cx: &mut App) {
    with_front_workspace(cx, move |ws, window, cx| {
        ws.restore_kept_look(path, window, cx)
    });
}

pub(crate) const PANELS_MENU: usize = 5;

pub(crate) fn menu_shows(menu: usize) -> bool {
    menu != PANELS_MENU || settings::design_mode()
}

pub(crate) fn bar_menus() -> Vec<usize> {
    (0..MENUS.len()).filter(|&i| menu_shows(i)).collect()
}

pub(crate) struct PluginPanel {
    pub(crate) plugin: String,
    pub(crate) key: String,
    pub(crate) label: SharedString,
    pub(crate) trailing: Option<SharedString>,
    pub(crate) icon: &'static str,
}

pub(crate) fn plugin_panels() -> Vec<PluginPanel> {
    catalog::plugin_sections()
        .into_iter()
        .flat_map(|section| {
            let single = section.single();
            let (plugin, plugin_label) = (section.plugin, section.label);

            section.presets.into_iter().map(move |preset| {
                let (label, trailing, icon) = if single {
                    (plugin_label.clone(), None, catalog::PLUGINS_ICON)
                } else {
                    (
                        catalog::entry_label(&preset),
                        Some(plugin_label.clone()),
                        panel_presets::icon_for(&preset),
                    )
                };

                PluginPanel {
                    plugin: plugin.clone(),
                    key: preset.name,
                    label,
                    trailing,
                    icon,
                }
            })
        })
        .collect()
}

pub(crate) fn menu_item_display(
    item: MenuItem,
    is_playing: bool,
    ab: AbState,
    sleep_remaining_secs: Option<u64>,
) -> (SharedString, &'static str) {
    match item.action {
        MenuAction::TogglePlayback if is_playing => {
            (rox_i18n::t_static("menu-pause").into(), icons::PAUSE)
        }

        MenuAction::AbRepeat => {
            let label = match ab {
                AbState::Off => "playback-ab-set-a",
                AbState::ASet(_) => "playback-ab-set-b",
                AbState::Looping(..) => "playback-ab-clear",
            };
            (rox_i18n::t_static(label).into(), item.icon)
        }

        MenuAction::Sleep(SleepPick::Off) => (sleep_off_label(sleep_remaining_secs), item.icon),
        _ => (rox_i18n::t_static(item.label).into(), item.icon),
    }
}

pub(crate) fn sleep_off_label(sleep_remaining_secs: Option<u64>) -> SharedString {
    match sleep_minutes_left(sleep_remaining_secs) {
        Some(minutes) => rox_i18n::t!("playback-sleep-off-remaining", minutes = minutes),
        None => rox_i18n::t_static("playback-sleep-off").into(),
    }
}

pub(crate) fn sleep_minutes_left(sleep_remaining_secs: Option<u64>) -> Option<u64> {
    sleep_remaining_secs.map(|secs| secs.div_ceil(60).max(1))
}

pub(crate) fn signal_marked(action: MenuAction) -> bool {
    matches!(action, MenuAction::OpenPanel(def) if catalog::supports_signals(def))
}

pub(crate) fn shortcut_for(action: MenuAction) -> Option<SharedString> {
    crate::keymap::shortcut(keymap_command(action)?).map(SharedString::from)
}

fn keymap_command(action: MenuAction) -> Option<&'static str> {
    Some(match action {
        MenuAction::TogglePlayback => "toggle_playback",
        MenuAction::Stop => "stop_playback",
        MenuAction::AbRepeat => "ab_repeat",
        MenuAction::GoToTime => "go_to_time",
        MenuAction::Next => "next_track",
        MenuAction::Previous => "previous_track",
        MenuAction::NewWindow => "new_window",
        MenuAction::EmptyWindow => "new_empty_window",
        MenuAction::OpenSignals => "open_signals",
        MenuAction::OpenComposition => "open_composition",
        MenuAction::ImportWorkspace => "import_workspace",
        MenuAction::ToggleQuitToTray => "toggle_quit_to_tray",
        MenuAction::ToggleMenubar => "toggle_menubar",
        MenuAction::ToggleDecorations => "toggle_decorations",
        MenuAction::ToggleDesignMode => "toggle_design_mode",
        MenuAction::ToggleArtTheming => "toggle_art_theming",
        MenuAction::OpenSettings => "open_settings",
        MenuAction::OpenStats => "open_stats",
        MenuAction::OpenHealth => "open_health",
        MenuAction::OpenPowerSearch => "open_power_search",
        MenuAction::OpenQuickPlay => "open_quick_play",
        MenuAction::OpenTasks => "open_tasks",
        MenuAction::OpenCatalog => "open_catalog",
        MenuAction::OpenEqualizer => "open_equalizer",
        MenuAction::RescanLibrary => "rescan_library",
        MenuAction::MeasureReplayGain => "measure_replaygain",
        MenuAction::AnalyzeTempo => "analyze_tempo",
        MenuAction::BuildAcoustic => "build_acoustic",
        MenuAction::FillSortNames => "fill_sort_names",
        MenuAction::RomanizeLibrary => "romanize_library",
        MenuAction::FindDuplicates => "find_duplicates",
        MenuAction::TagGenres => "tag_genres",
        MenuAction::OpenConsole => "open_console",
        MenuAction::OpenWelcome => "open_welcome",
        MenuAction::OpenAbout => "open_about",
        MenuAction::CloseWindow => "close_window",
        MenuAction::Quit => "quit",
        MenuAction::TogglePostShader => "toggle_post_shader",
        MenuAction::Sleep(SleepPick::Off) => "sleep_off",
        MenuAction::ReportIssue => "report_issue",
        MenuAction::OpenDiscussions => "open_discussions",
        MenuAction::OpenChat => "open_chat",
        _ => return None,
    })
}

enum LayoutDialog {
    Save(Entity<InputState>),
    ConfirmOverwrite(String),
    ConfirmApply(String),
    SaveWorkspace(Entity<InputState>),
    ConfirmOverwriteWorkspace(String),
    ConfirmApplyWorkspace {
        card: Box<crate::workspaces::ApplyCard>,
        imported: bool,
        update: Option<crate::catalog::Update>,
    },
    ConfirmCloseLocked {
        panel: Arc<dyn PanelView>,
        tabs: WeakEntity<TabPanel>,
        name: SharedString,
    },
    ConfirmTrash {
        library: Entity<rox_services::catalog::Library>,
        files: Vec<PathBuf>,
    },
    ConfirmDelete(rox_panel_api::openers::Confirm),
    ConfirmConvert,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Conversion {
    OneGrid,
    EachGroup,
}

impl LayoutDialog {
    fn destructive(&self) -> bool {
        match self {
            LayoutDialog::ConfirmOverwrite(_)
            | LayoutDialog::ConfirmOverwriteWorkspace(_)
            | LayoutDialog::ConfirmTrash { .. }
            | LayoutDialog::ConfirmDelete(_)
            | LayoutDialog::ConfirmConvert => true,

            LayoutDialog::Save(_)
            | LayoutDialog::ConfirmApply(_)
            | LayoutDialog::SaveWorkspace(_)
            | LayoutDialog::ConfirmApplyWorkspace { .. }
            | LayoutDialog::ConfirmCloseLocked { .. } => false,
        }
    }
}

pub enum WorkspaceStart {
    Restore,
    Empty,
    Preset(String),
}

pub struct Workspace {
    open_menu: Option<usize>,
    menubar_keys: bool,
    menu_top: usize,
    menu_slot: Option<menubar::NavSlot>,
    menu_sub_slot: Option<usize>,
    menu_group_slot: Option<usize>,
    open_submenu: Option<usize>,
    /// Read as a flyout opens, so the layouts flyout renders without touching settings.
    menu_layouts: Vec<String>,
    open_subgroup: Option<usize>,
    menu_surfaces: [Option<Bounds<Pixels>>; 3],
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
    state: AppState,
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
    pinned: bool,
    layout_dialog: Option<LayoutDialog>,
    dialog_focus: FocusHandle,
    _layout_input: Option<Subscription>,
    focus_before_dialog: Option<FocusHandle>,
    prompt: Option<pass_prompt::Prompt>,
    pass_focus: FocusHandle,
    value_edit: panel::ValueEdit,
    quick_play: Option<Entity<QuickPlay>>,
    drop_reveal: Option<DropReveal>,
    _quick_play_dismissed: Option<Subscription>,
    goto: Option<Entity<GoTo>>,
    _goto_dismissed: Option<Subscription>,
    queue_modal: Option<Entity<QueuePanel>>,
    backdrop: WindowBackdrop,
    titled_track: Option<TrackKey>,
    titled_live_rev: Option<u64>,
    _layout_changed: Subscription,
    _player_changed: Subscription,
    _clock_ticked: Subscription,
    _library_changed: Subscription,
    selection_status: Option<(usize, Option<u64>)>,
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
            crate::integrations::taskbar::follow(&library, cx);
            crate::embeddings::follow(&library, cx);
            crate::replaygain_job::follow(&library, cx);
            crate::tempo_job::follow(&library, cx);
            crate::canvas::spectrum::follow(&player, cx);
            rox_services::plugin_favourites::follow(&library, cx);
            rox_services::sources::follow_library(&library, cx);
            rox_services::sources::sync_at_launch(&library, cx);
            offer_fresh_library(&library, cx);

            let thumbs = cx.new(|cx| Thumbs::new(&library, cx));
            let radio = cx.new(|cx| Radio::new(&player, &library, &thumbs, cx));

            start_capture(&player, &library, cx);

            rox_services::plugins::start(library.clone(), player.clone(), cx);

            rox_services::plugins::after_apply(|cx| {
                native_menu::rebuild(cx);
                crate::canvas::target::renderers_moved(cx);
            });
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

        if settings.restore_last_track && is_primary && !adopted {
            // Through `keys_for`: a station's path is a stream URL, not a local file.
            let queue = settings.session.last_queue.as_ref().and_then(|q| {
                let library = state.library.read(cx);
                let mut keys = Vec::with_capacity(q.entries.len());
                let mut explicit = Vec::with_capacity(q.entries.len());
                let mut cursor = 0;
                for (i, entry) in q.entries.iter().enumerate() {
                    let key = library
                        .keys_for(&[entry.id])
                        .ok()
                        .and_then(|mut rows| rows.pop());
                    if let Some(key) = key {
                        if i <= q.cursor {
                            cursor = keys.len();
                        }

                        keys.push(TrackKey {
                            sub: entry.sub,
                            ..key
                        });
                        explicit.push(entry.explicit);
                    }
                }
                (!keys.is_empty()).then_some((keys, explicit, cursor, q.position_secs))
            });
            if let Some((keys, explicit, cursor, position_secs)) = queue {
                let station = settings
                    .session
                    .last_queue
                    .as_ref()
                    .map(|q| q.station.clone())
                    .unwrap_or_default();

                state.player.update(cx, |player, cx| {
                    player.restore_queue(keys, explicit, cursor, position_secs, cx);
                    if !station.is_empty() {
                        player.restore_station(&station, cx);
                    }
                });
            } else if let Some(last) = settings.session.last_track {
                let key = state
                    .library
                    .read(cx)
                    .keys_for(&[last.id])
                    .ok()
                    .and_then(|mut rows| rows.pop());
                if let Some(key) = key {
                    let key = TrackKey {
                        sub: last.sub,
                        ..key
                    };
                    state
                        .player
                        .update(cx, |player, cx| player.restore(key, last.position_secs, cx));
                }
            }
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

        let _library_changed = cx.observe(&state.library, |this, _, cx| {
            this.titled_track = None;

            if this.state.library.read(cx).busy().is_none() {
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
            native_menu::sync_playback(playing, cx);

            if crate::backdrop_visual::enabled()
                && crate::backdrop_visual::note_playing(this.state.player.entity_id(), playing)
            {
                crate::backdrop_visual::wake(cx);
            }
        });

        let _clock_ticked =
            rox_services::player::observe_clock(&state.player, cx, |this, _, cx| {
                if this.post_shader.as_ref().is_some_and(|d| d.active) {
                    cx.notify();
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

        let _window_activated = cx.observe_window_activation(window, |_, window, cx| {
            if window.is_window_active() {
                note_activated(window.window_handle(), cx);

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
            crate::workspaces::watch_live(cx);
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
            menu_slot: None,
            menu_sub_slot: None,
            menu_group_slot: None,
            open_submenu: None,
            menu_layouts: Vec::new(),
            open_subgroup: None,
            menu_surfaces: [None; 3],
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
            layout_dialog: None,
            dialog_focus: cx.focus_handle(),
            _layout_input: None,
            focus_before_dialog: None,
            prompt: None,
            pass_focus: cx.focus_handle(),
            value_edit: panel::ValueEdit::default(),
            quick_play: None,
            drop_reveal: None,
            _quick_play_dismissed: None,
            goto: None,
            _goto_dismissed: None,
            queue_modal: None,
            backdrop: WindowBackdrop::default(),
            titled_track: None,
            titled_live_rev: None,
            _layout_changed,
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
        };

        this.refresh_selection_status(cx);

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

    fn apply_post_shader(&mut self, window: &mut Window, cx: &App) {
        let config = Settings::load().post_shader;

        settings::note_post_shader_on(config.enabled);
        set_post_shader_routes(config.routes.clone());
        set_post_shader_manual(config.manual.clone());
        if !config.enabled {
            self.clear_post_shader(window);

            *POST_SHADER_LABELS.write().unwrap() = post_shader_source(&config)
                .ok()
                .flatten()
                .map(|source| panel::shader::slot_labels(&source))
                .unwrap_or_default();
            return;
        }
        let mut driver = PostShaderDriver {
            path: post_shader_watch(&config),
            stamp: None,
            checked: Instant::now(),
            active: self
                .post_shader
                .as_ref()
                .is_some_and(|driver| driver.active),
            was_live: true,
            meta: [0.0; 8],
            run_when_idle: config.run_when_idle,
            uses_cover: false,
            reads_cursor: false,
            cover: 0,
        };
        driver.stamp = driver.path.as_deref().and_then(settings::file_stamp);
        let (source, ctx) = match post_shader_program(&config) {
            Ok(Some(program)) => program,
            Ok(None) => {
                self.clear_post_shader(window);
                return;
            }

            Err(error) => {
                log::warn!("post shader: {error}");
                *POST_SHADER_ERROR.write().unwrap() = Some(error);
                self.post_shader = Some(driver);
                return;
            }
        };

        *POST_SHADER_LABELS.write().unwrap() = panel::shader::slot_labels(&source);
        POST_SHADER_COVERAGE.store(
            if panel::shader::overlay(&source) {
                2
            } else {
                1
            },
            Ordering::Relaxed,
        );

        driver.uses_cover = panel::shader::uses_cover(&source);
        if driver.uses_cover {
            driver.cover = panel::shader::poll_cover(window, cx);
        }
        driver.reads_cursor = panel::shader::reads_cursor(&source);

        match panel::shader::register_program(window, &source, &ctx) {
            Ok(id) => {
                window.set_post_shader(Some(id));
                driver.active = true;
                *POST_SHADER_ERROR.write().unwrap() = None;
            }
            Err(error) => {
                log::warn!("post shader: {error}");
                *POST_SHADER_ERROR.write().unwrap() = Some(error);
            }
        }
        self.post_shader = Some(driver);
    }

    fn clear_post_shader(&mut self, window: &mut Window) {
        if self.post_shader.take().is_some_and(|driver| driver.active) {
            window.set_post_shader(None);
        }
        *POST_SHADER_ERROR.write().unwrap() = None;
        *POST_SHADER_LABELS.write().unwrap() = Vec::new();
        POST_SHADER_COVERAGE.store(0, Ordering::Relaxed);
    }

    fn drive_post_shader(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(driver) = &mut self.post_shader else {
            return;
        };

        let primary = cx
            .default_global::<WorkspaceWindows>()
            .open
            .iter()
            .min_by_key(|w| w.opened)
            .is_some_and(|w| w.handle == window.window_handle());
        if driver.checked.elapsed().as_secs_f32() > 1.0 {
            driver.checked = Instant::now();

            let moved = driver
                .path
                .as_deref()
                .is_some_and(|path| settings::file_stamp(path) != driver.stamp);
            if moved {
                apply_post_shader(cx);
            } else if primary {
                cx.defer(sweep_shaded_children);
            }
        }

        if self
            .post_shader
            .as_ref()
            .is_some_and(|driver| driver.uses_cover)
        {
            let rev = panel::shader::poll_cover(window, cx);
            if self
                .post_shader
                .as_ref()
                .is_some_and(|driver| driver.cover != rev)
            {
                self.apply_post_shader(window, cx);
                if primary {
                    cx.defer(|cx| {
                        cx.default_global::<ShadedChildren>().windows.clear();
                        sweep_shaded_children(cx);
                    });
                }
            }
        }
        if !self
            .post_shader
            .as_ref()
            .is_some_and(|driver| driver.active)
        {
            return;
        }
        let run_when_idle = self
            .post_shader
            .as_ref()
            .is_some_and(|driver| driver.run_when_idle);
        let hub = self.state.signals.clone();

        let live = hub.live();

        let settling = !live && hub.settling();
        let was_live = std::mem::replace(
            &mut self.post_shader.as_mut().expect("checked above").was_live,
            live,
        );
        let signals = post_shader_signals(&hub);
        let meta = panel::shader::meta_slots(window, cx);

        let cursor_live = self
            .post_shader
            .as_ref()
            .is_some_and(|driver| driver.reads_cursor)
            && meta[6] > 0.0;

        let stale_meta = self
            .post_shader
            .as_ref()
            .is_some_and(|driver| driver.meta != meta);

        if !live && !was_live && !settling && !stale_meta {
            if run_when_idle || cursor_live {
                window.set_post_mouse();
                window.request_animation_frame();
                if primary {
                    cx.defer(push_child_mouse);
                }
            }
            return;
        }
        if let Some(driver) = self.post_shader.as_mut() {
            driver.meta = meta;
        }
        window.set_post_signals(signals, meta);
        if live || settling || run_when_idle || cursor_live {
            window.request_animation_frame();
        }
        if primary {
            cx.defer(move |cx| push_child_signals(signals, meta, cx));
        }
    }

    pub fn dock(&self) -> &Entity<DockArea> {
        &self.dock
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

    pub(crate) fn dock_is_one_canvas(&self, cx: &App) -> bool {
        fn leaves(node: &Arc<dyn PanelView>, cx: &App, out: &mut Vec<Arc<dyn PanelView>>) {
            let view = node.view();
            if let Ok(stack) = view.clone().downcast::<StackPanel>() {
                for child in stack.read(cx).panels() {
                    leaves(child, cx, out);
                }
                return;
            }
            if let Ok(tabs) = view.downcast::<TabPanel>() {
                out.extend(tabs.read(cx).panels().iter().cloned());
            }
        }

        let mut panels = Vec::new();
        leaves(&self.dock.read(cx).items().view(), cx, &mut panels);
        matches!(panels.as_slice(), [only] if only.panel_name(cx) == crate::panels::canvas::PANEL_NAME)
    }

    fn canvas_tabs(&self, cx: &App) -> Option<Entity<TabPanel>> {
        fn first(node: &Arc<dyn PanelView>, cx: &App) -> Option<Entity<TabPanel>> {
            let view = node.view();
            if let Ok(tabs) = view.clone().downcast::<TabPanel>() {
                return Some(tabs);
            }
            let stack = view.downcast::<StackPanel>().ok()?;
            stack
                .read(cx)
                .panels()
                .iter()
                .find_map(|child| first(child, cx))
        }

        if !self.dock_is_one_canvas(cx) {
            return None;
        }
        let grid = self.docks(cx).into_iter().nth(1)?;
        let root = grid.read(cx).items().view();
        let direct = root.view().downcast::<StackPanel>().ok().and_then(|stack| {
            stack
                .read(cx)
                .panels()
                .iter()
                .find_map(|child| child.view().downcast::<TabPanel>().ok())
        });

        direct.or_else(|| first(&root, cx))
    }

    pub(crate) fn convert_layout_to_canvas(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let refusal = if self.dock_is_one_canvas(cx) {
            Some("workspace-convert-already")
        } else if self.dock_is_empty(cx) {
            Some("workspace-convert-empty")
        } else {
            None
        };

        match refusal {
            Some(key) => {
                window.activate_window();
                Toast::new(Tone::Info, rox_i18n::t!(key)).show(window, cx);
            }
            None => self.raise_confirm(LayoutDialog::ConfirmConvert, window, cx),
        }
    }

    fn convert_confirmed(
        &mut self,
        conversion: Conversion,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_layout_dialog(window, cx);

        let dump = match conversion {
            Conversion::OneGrid => self.dock_dump(cx),
            Conversion::EachGroup => self.solved_dump(cx),
        };
        let Ok(dump) = dump else {
            return;
        };
        let wrapped = match conversion {
            Conversion::OneGrid => crate::panels::canvas::wrap_layout(dump, LAYOUT_VERSION),
            Conversion::EachGroup => {
                let bounds = self.dock.read(cx).bounds();
                let mut area = [f32::from(bounds.size.width), f32::from(bounds.size.height)];

                if area[0] <= 0. || area[1] <= 0. {
                    let size = window.viewport_size();
                    area = [f32::from(size.width), f32::from(size.height)];
                }
                crate::panels::canvas::split_layout(dump, area, LAYOUT_VERSION)
            }
        };
        if !self.apply_layout(wrapped, window, cx) {
            log::warn!("workspace: the converted layout didn't apply");
            return;
        }

        if !settings::design_mode() {
            menubar::toggle_design_mode(cx);
        }

        let Some(canvas) = crate::objects::canvases(self, cx).into_iter().next() else {
            return;
        };
        canvas.update(cx, |canvas, cx| {
            canvas.select(
                Some(crate::panels::canvas::WRAPPED_GRID.to_string()),
                window,
                cx,
            )
        });
    }

    pub fn apply_layout(
        &mut self,
        dump: DockAreaState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if dump.version != Some(LAYOUT_VERSION)
            || !matches!(dump.center.info, PanelInfo::Stack { .. })
        {
            return false;
        }

        self.stash_active_edits(window, cx);

        register_panels(&self.state, cx.entity().downgrade(), cx);
        let weak_dock = self.dock.downgrade();
        let item = dump.center.to_item(weak_dock.clone(), window, cx);
        let (stack, tabs, bottom) = layout_views(&item);
        self.stack = stack;
        self.center_tabs = tabs.unwrap_or_else(|| tabs_item(Vec::new(), &weak_dock, window, cx).1);
        self.bottom_stack =
            bottom.unwrap_or_else(|| cx.new(|cx| StackPanel::new(Axis::Horizontal, window, cx)));
        self.dock
            .update(cx, |dock, cx| dock.set_center(item, window, cx));
        self.save_layout_soon(window, cx);
        true
    }

    fn apply_empty_layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stash_active_edits(window, cx);
        let weak_dock = self.dock.downgrade();
        let (center, stack, center_tabs, bottom_stack) = empty_layout(&weak_dock, window, cx);
        self.stack = stack;
        self.center_tabs = center_tabs;
        self.bottom_stack = bottom_stack;
        self.dock
            .update(cx, |dock, cx| dock.set_center(center, window, cx));
        self.layout_error = Some(rox_i18n::t!("workspace-workspace-restore-failed"));
        log::warn!("workspace: applied workspace has no restorable layout, starting empty");

        self.set_active_layout(None);
        self.save_layout_soon(window, cx);
    }

    fn set_active_layout(&mut self, name: Option<String>) {
        self.active_layout = name.clone();
        Settings::update(move |s| {
            if let Some(name) = &name {
                s.look.layout_edits.remove(name.as_str());
            }
            s.look.active_layout = name;
        });
    }

    fn dock_dump(&self, cx: &App) -> serde_json::Result<serde_json::Value> {
        let mut value = serde_json::to_value(self.dock.read(cx).dump(cx))?;
        denoise_f32(&mut value);
        Ok(value)
    }

    fn solved_dump(&self, cx: &App) -> serde_json::Result<serde_json::Value> {
        fn solve(view: &Arc<dyn PanelView>, node: &mut serde_json::Value, cx: &App) {
            let Ok(stack) = view.view().downcast::<StackPanel>() else {
                return;
            };
            let stack = stack.read(cx);
            let panels = stack.panels();
            let sizes = stack.solved_sizes(cx);

            let Some(children) = node.get_mut("children").and_then(|c| c.as_array_mut()) else {
                return;
            };
            if children.len() != panels.len() {
                return;
            }
            for (panel, child) in panels.iter().zip(children.iter_mut()) {
                solve(panel, child, cx);
            }

            if sizes.len() == panels.len()
                && let Some(stack_info) = node.pointer_mut("/info/stack")
            {
                let sizes: Vec<f32> = sizes.into_iter().map(f32::from).collect();
                stack_info["sizes"] = serde_json::json!(sizes);
            }
        }

        let mut value = self.dock_dump(cx)?;
        let root = self.dock.read(cx).items().view();
        if let Some(center) = value.get_mut("center") {
            solve(&root, center, cx);
        }
        Ok(value)
    }

    fn stash_active_edits(&self, window: &Window, cx: &mut Context<Self>) {
        let Some(name) = self.active_layout.clone() else {
            return;
        };
        let Ok(dump) = self.dock_dump(cx) else {
            return;
        };

        let size = Some(window_size(window));
        Settings::update(move |s| {
            s.look.layout_edits.insert(name, LayoutEdit { dump, size });
        });
    }

    pub fn apply_named_layout(
        &mut self,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.apply_named_layout_sized(name, window, cx).is_some()
    }

    fn apply_named_layout_sized(
        &mut self,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Option<gpui::Size<Pixels>>> {
        let settings = Settings::load();
        let preset = rox_core::settings::layouts::resolve(&settings, name)?;

        let mut size = preset.size;

        let edited = settings.look.layout_edits.get(name).cloned();
        let mut applied = false;
        if let Some(edit) = &edited
            && let Ok(dump) = serde_json::from_value::<DockAreaState>(edit.dump.clone())
        {
            applied = self.apply_layout(dump, window, cx);

            if applied && edit.size.is_some() {
                size = edit.size;
            }
        }
        if !applied {
            let dump = serde_json::from_value::<DockAreaState>(preset.dump).ok()?;
            applied = self.apply_layout(dump, window, cx);
        }
        if !applied {
            return None;
        }
        self.set_active_layout(Some(name.to_string()));

        let mut resized = None;
        if let Some(size) = size
            && !(cfg!(target_os = "macos") && window.is_fullscreen())
            && crate::window_size_override().is_none()
        {
            resized = Some(resize_clamped(window, size));
        }
        // gpui stops pumping frames for an idle, unfocused window, so wake it to draw the resize.
        window.activate_window();
        window.refresh();
        Some(resized)
    }

    pub(crate) fn apply_workspace(
        &mut self,
        name: &str,
        shaders: ApplyShaders,
        notice: ShaderNotice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((bundle, origin)) = crate::workspaces::resolve_with_origin(name) else {
            return false;
        };
        let applied = self.apply_resolved(bundle, origin, shaders, notice, window, cx);
        if applied {
            self.offer_restore("workspace-applied-title", name, window, cx);
        }

        applied
    }

    pub(crate) fn restore_previous_look(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((bundle, aside)) = crate::workspaces::take_previous() else {
            return false;
        };
        let name = bundle.name.clone();
        let origin = crate::workspaces::Origin::Saved(aside.clone());
        let applied = self.apply_resolved(
            bundle,
            origin,
            ApplyShaders::Wear,
            ShaderNotice::Told,
            window,
            cx,
        );
        let _ = std::fs::remove_file(&aside);

        if applied {
            self.offer_restore("workspace-restored-title", &name, window, cx);
        }
        applied
    }

    /// Only on the front workspace: the live look's dock is the one it holds.
    pub(crate) fn restore_kept_look(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Read before anything is kept: keeping the current look can prune this very copy.
        let look = match crate::workspaces::read_kept_look(&path) {
            Ok(look) => look,
            Err(e) => {
                log::warn!("look history: restoring {}: {e}", path.display());
                Toast::new(Tone::Bad, e)
                    .title(rox_i18n::t!("workspace-restore-earlier-failed"))
                    .show(window, cx);
                return;
            }
        };

        self.persist(window, cx);
        settings::look_history::keep_now(&settings::look_path());
        Settings::update(move |s| s.look = look);

        let look = Settings::load().look;
        crate::workspaces::show_live_look(&look, cx);
        self.reload_live_look(&look, true, window, cx);
    }

    fn apply_resolved(
        &mut self,
        bundle: rox_core::settings::WorkspaceBundle,
        origin: crate::workspaces::Origin,
        shaders: ApplyShaders,
        notice: ShaderNotice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let name = bundle.name.clone();

        self.persist(window, cx);
        crate::workspaces::keep_previous(&Settings::load());

        if let Err(e) = crate::workspaces::swap_in_files(&bundle, &origin) {
            log::warn!("workspace: applying {name:?}: {e}");
            rox_panel_api::toast::Toast::new(panel::Tone::Bad, e)
                .title(rox_i18n::t!("settings-workspace-apply-failed", name = name))
                .show(window, cx);
            return false;
        }

        let bundle = match shaders {
            ApplyShaders::Wear => bundle,
            ApplyShaders::Skip => crate::workspaces::without_shaders(&bundle),
        };

        let prior = Settings::load().post_shader;
        let prior_source = prior
            .enabled
            .then(|| post_shader_source(&prior).ok().flatten())
            .flatten();
        crate::workspaces::apply_look(&bundle, cx);

        self.state.signals.set_pool(bundle.signals.clone());
        rox_panel_api::signal_ui::pool_changed(cx);

        let mut pool = bundle.shaders.clone();
        if crate::workspaces::relink_ejected(&bundle.name, &mut pool) {
            settings::set_shader_pool(pool);
        } else {
            settings::note_shader_pool(pool);
        }

        let incoming = bundle.post_shader.clone().unwrap_or_default();
        let persist = incoming.clone();
        Settings::update(move |s| s.post_shader = persist);
        apply_post_shader(cx);

        settings::note_backdrop_shader(bundle.backdrop_shader.clone());

        settings::note_backdrop_renderer(bundle.backdrop_renderer.clone());

        let landed = incoming
            .enabled
            .then(|| post_shader_source(&incoming).ok().flatten())
            .flatten();
        if notice == ShaderNotice::Ask && landed.is_some() && landed != prior_source {
            let player = self.state.player.entity_id();
            crate::settings::shader_confirm::open(
                prior,
                player,
                self.state.now_art.clone(),
                |_| {},
                cx,
            );
        }

        self.active_layout = None;

        self.primary_layout = bundle.primary_layout.clone();
        self.mini_layout = bundle.mini_layout.clone();

        let applied = bundle
            .primary_layout
            .clone()
            .is_some_and(|primary| self.apply_named_layout(&primary, window, cx));
        if !applied {
            self.apply_empty_layout(window, cx);
        }
        cx.notify();
        true
    }

    fn offer_restore(
        &mut self,
        title: &'static str,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if crate::workspaces::previous_name().is_none() {
            return;
        }

        Toast::new(Tone::Good, rox_i18n::t!("workspace-applied-body"))
            .title(rox_i18n::t!(title, name = name))
            .key("workspace-applied")
            .action(
                rox_i18n::t!("workspace-restore-previous"),
                icons::ITERATION_CCW,
                |_, cx| {
                    with_front_workspace(cx, |ws, window, cx| {
                        ws.restore_previous_look(window, cx);
                    })
                },
            )
            .show(window, cx);
    }

    pub(crate) fn reload_live_look(
        &mut self,
        look: &rox_core::settings::LookState,
        dock_moved: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state.signals.set_pool(look.bundle.signals.clone());
        rox_panel_api::signal_ui::pool_changed(cx);
        self.primary_layout = look.bundle.primary_layout.clone();
        self.mini_layout = look.bundle.mini_layout.clone();

        if dock_moved {
            self.active_layout = None;

            let dump = look
                .layout
                .clone()
                .and_then(|value| serde_json::from_value::<DockAreaState>(value).ok());
            if !dump.is_some_and(|dump| self.apply_layout(dump, window, cx)) {
                log::warn!("workspace: the edited layout doesn't restore, keeping the dock");
            }
        }

        self.active_layout = look.active_layout.clone();
        cx.notify();
    }

    pub fn set_mini_roles(&mut self, primary: Option<String>, mini: Option<String>) {
        self.primary_layout = primary;
        self.mini_layout = mini;
    }

    pub(crate) fn mini_assigned(&self) -> bool {
        self.mini_layout.is_some()
    }

    pub(crate) fn on_mini(&self) -> bool {
        self.mini_layout.is_some() && self.active_layout == self.mini_layout
    }

    pub(crate) fn controls_state(&self) -> (bool, bool, bool, bool) {
        (
            self.mini_assigned(),
            self.on_mini(),
            self.pinned,
            self.bar_stands_in,
        )
    }

    pub(crate) fn bar_stands_in(&self) -> bool {
        self.bar_stands_in
    }

    pub(crate) fn run_panel_preset(
        &mut self,
        scope: SaveScope,
        name: String,
        target: PanelTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(preset) =
            rox_core::settings::panel_presets::resolve_in(&Settings::load(), scope, &name)
        else {
            return;
        };
        self.place_preset(&preset, target, window, cx);
    }

    pub(crate) fn run_plugin_panel(
        &mut self,
        plugin: &str,
        name: &str,
        target: PanelTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(preset) = catalog::plugin_preset(plugin, name) else {
            return;
        };
        self.place_preset(&preset, target, window, cx);
    }

    fn place_preset(
        &mut self,
        preset: &rox_core::settings::PanelPreset,
        target: PanelTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dock = self.dock.downgrade();
        let Some(panel) = panel_presets::build(preset, dock, window, cx) else {
            return;
        };

        match target {
            PanelTarget::Open => match panel_presets::placement_for(preset) {
                PanelPlacement::Center => self.add_center(panel, window, cx),
                PanelPlacement::Bottom => self.add_bottom(panel, window, cx),
                PanelPlacement::Top => self.add_top(panel, window, cx),
            },
            PanelTarget::NewWindow => panel::open_panel_window(panel, self.state.clone(), cx),
        }
    }

    pub(crate) fn open_panel_window(
        &mut self,
        def: &'static PanelDef,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let panel = (def.build)(&self.state, cx.entity().downgrade(), window, cx);
        panel::open_panel_window(panel, self.state.clone(), cx);
    }

    pub(crate) fn run_layout(
        &mut self,
        name: String,
        target: LayoutTarget,
        cx: &mut Context<Self>,
    ) {
        match target {
            LayoutTarget::NewWindow => crate::open_workspace_with(WorkspaceStart::Preset(name), cx),
            LayoutTarget::Overwrite => {
                self.layout_dialog = Some(LayoutDialog::ConfirmOverwrite(name));
                cx.notify();
            }
            LayoutTarget::Apply => {
                self.layout_dialog = Some(LayoutDialog::ConfirmApply(name));
                cx.notify();
            }
        }
    }

    pub(crate) fn run_workspace(
        &mut self,
        name: String,
        target: WorkspaceTarget,
        cx: &mut Context<Self>,
    ) {
        self.layout_dialog = Some(match target {
            WorkspaceTarget::Overwrite => LayoutDialog::ConfirmOverwriteWorkspace(name),
            WorkspaceTarget::Apply => LayoutDialog::ConfirmApplyWorkspace {
                card: Box::new(crate::workspaces::ApplyCard::for_name(&name)),
                imported: false,
                update: None,
            },
        });
        cx.notify();
    }

    pub(crate) fn open_save_workspace_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = cx.new(|cx| {
            InputState::new(window, cx).placeholder_key(
                "workspace-dialog-workspace-name-placeholder",
                window,
                cx,
            )
        });
        self._layout_input =
            Some(
                cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
                    if let InputEvent::PressEnter { .. } = event {
                        this.commit_save_workspace(window, cx);
                    }
                }),
            );
        window.focus(&input.focus_handle(cx));
        self.layout_dialog = Some(LayoutDialog::SaveWorkspace(input));
        cx.notify();
    }

    fn commit_save_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(LayoutDialog::SaveWorkspace(input)) = &self.layout_dialog else {
            return;
        };
        let name = input.read(cx).value().trim().to_string();
        if name.is_empty() {
            return;
        }
        // Flush the live dock first: panel config only reaches the settings file on the next dump.
        self.persist(window, cx);
        if crate::workspaces::path_for(&name).exists() {
            self.layout_dialog = Some(LayoutDialog::ConfirmOverwriteWorkspace(name));
            self._layout_input = None;
            cx.notify();
            return;
        }
        crate::workspaces::store(&crate::workspaces::snapshot(&name, &Settings::load()));
        self.close_layout_dialog(window, cx);
    }

    fn overwrite_workspace_confirmed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = match &self.layout_dialog {
            Some(LayoutDialog::ConfirmOverwriteWorkspace(name)) => name.clone(),
            _ => return,
        };

        self.persist(window, cx);

        crate::workspaces::store(&crate::workspaces::snapshot(&name, &Settings::load()));
        self.close_layout_dialog(window, cx);
    }

    /// `shaders` is the one click on this path that may write the approved list.
    fn apply_workspace_confirmed(
        &mut self,
        shaders: ApplyShaders,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = match &self.layout_dialog {
            Some(LayoutDialog::ConfirmApplyWorkspace { card, .. }) => {
                if shaders == ApplyShaders::Wear {
                    card.approve_shaders();
                }
                card.name.clone()
            }
            _ => return,
        };
        self.apply_workspace(&name, shaders, ShaderNotice::Told, window, cx);
        self.close_layout_dialog(window, cx);
    }

    fn import_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = rox_core::desktop::prompt_for_paths(
            cx,
            "menubar: import workspace",
            PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: None,
            },
        );
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(mut paths))) = rx.await else {
                return;
            };
            let Some(path) = paths.pop() else {
                return;
            };
            this.update_in(cx, |this, window, cx| {
                this.import_workspace_file(path, window, cx)
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn import_workspace_file(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let bundle = match crate::workspaces::import_file(&path) {
            Ok(bundle) => bundle,
            Err(e) => {
                log::warn!("workspace: importing {}: {e}", path.display());
                let file = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                rox_panel_api::toast::Toast::new(panel::Tone::Bad, e)
                    .title(rox_i18n::t!(
                        "settings-workspace-import-failed",
                        file = file
                    ))
                    .show(window, cx);
                return;
            }
        };

        self.offer_imported(&bundle, cx);
    }

    pub(crate) fn offer_imported(
        &mut self,
        bundle: &rox_core::settings::WorkspaceBundle,
        cx: &mut Context<Self>,
    ) {
        self.layout_dialog = Some(LayoutDialog::ConfirmApplyWorkspace {
            card: Box::new(crate::workspaces::ApplyCard::of(bundle)),
            imported: true,
            update: None,
        });
        cx.notify();
        native_menu::rebuild(cx);
    }

    pub(crate) fn offer_update(
        &mut self,
        bundle: &rox_core::settings::WorkspaceBundle,
        update: crate::catalog::Update,
        cx: &mut Context<Self>,
    ) {
        self.layout_dialog = Some(LayoutDialog::ConfirmApplyWorkspace {
            card: Box::new(crate::workspaces::ApplyCard::of(bundle)),
            imported: true,
            update: Some(update),
        });
        cx.notify();
        native_menu::rebuild(cx);
    }

    pub(crate) fn toggle_mini(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = if self.on_mini() {
            self.primary_layout.clone()
        } else {
            self.mini_layout.clone()
        };
        let Some(name) = target else {
            return;
        };
        // A macOS fullscreen Space drops the resize, so leave fullscreen and apply after the exit.
        #[cfg(target_os = "macos")]
        if window.is_fullscreen() {
            window.toggle_fullscreen();
            self.enter_mini_side_once(name, Window::is_fullscreen, window, cx);
            return;
        }

        // Windows and Wayland keep a window maximized through a resize, so restore first.
        #[cfg(not(target_os = "macos"))]
        if window.is_maximized() {
            window.zoom_window();
            self.enter_mini_side_once(name, Window::is_maximized, window, cx);
            return;
        }

        self.enter_mini_side(&name, window, cx);
    }

    fn enter_mini_side_once(
        &mut self,
        name: String,
        held: fn(&Window) -> bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            let mut last = None;
            for _ in 0..40 {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                let Ok(state) = this.update_in(cx, |_, window, _| (held(window), window.bounds()))
                else {
                    return;
                };

                match state {
                    (false, bounds) if last == Some(bounds) => break,
                    (_, bounds) => last = Some(bounds),
                }
            }

            this.update_in(cx, |this, window, cx| {
                this.enter_mini_side(&name, window, cx)
            })
            .ok();
        })
        .detach();
    }

    fn enter_mini_side(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let leaving = self.active_layout.clone();
        let here = LayoutPlacement {
            origin: self.placement_origin(window, cx),
            pinned: self.pinned(window, cx),
        };
        let Some(resized) = self.apply_named_layout_sized(name, window, cx) else {
            return;
        };

        if let Some(leaving) = leaving {
            settings::save_layout_placement(leaving, here);
        }

        let arriving = Settings::load()
            .windows
            .placements
            .get(name)
            .copied()
            .unwrap_or_default();
        if let Some(origin) = arriving.origin {
            placement::move_to(window, gpui::point(px(origin.x), px(origin.y)), resized, cx);
        }
        self.pinned = arriving.pinned;
        placement::set_pinned(window, arriving.pinned, cx);

        self.save_layout_soon(window, cx);
        cx.notify();
    }

    pub(crate) fn pinned(&self, window: &Window, cx: &App) -> bool {
        placement::pinned(window, cx).unwrap_or(self.pinned)
    }

    pub(crate) fn toggle_pin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pinned = !self.pinned(window, cx);
        self.set_pinned(pinned, window, cx);
        if let Some(active) = self.active_layout.clone() {
            settings::set_layout_pinned(active, pinned);
        }
    }

    fn set_pinned(&mut self, pinned: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.pinned = pinned;
        placement::set_pinned(window, pinned, cx);
        self.save_layout_soon(window, cx);
        cx.notify();
    }

    pub(crate) fn restore_placement(
        &mut self,
        saved: Option<WindowState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let origin = saved
            .filter(|w| !w.maximized)
            .map(|w| gpui::point(px(w.x), px(w.y)));
        let pinned = saved.is_some_and(|w| w.pinned);
        self.pinned = pinned;
        placement::restore(window, origin, pinned, cx);
    }

    fn placement_origin(&self, window: &Window, cx: &App) -> Option<WindowOrigin> {
        if window.is_maximized() || window.is_fullscreen() {
            return None;
        }

        let origin = placement::origin(window, cx)?;
        Some(WindowOrigin {
            x: origin.x.into(),
            y: origin.y.into(),
        })
    }

    pub(crate) fn open_save_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| {
            InputState::new(window, cx).placeholder_key(
                "workspace-dialog-layout-name-placeholder",
                window,
                cx,
            )
        });
        self._layout_input =
            Some(
                cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
                    if let InputEvent::PressEnter { .. } = event {
                        this.commit_save(window, cx);
                    }
                }),
            );
        window.focus(&input.focus_handle(cx));
        self.layout_dialog = Some(LayoutDialog::Save(input));
        cx.notify();
    }

    fn commit_save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(LayoutDialog::Save(input)) = &self.layout_dialog else {
            return;
        };
        let name = input.read(cx).value().trim().to_string();
        if name.is_empty() {
            return;
        }
        let Ok(dump) = self.dock_dump(cx) else {
            return;
        };
        let size = Some(window_size(window));
        Settings::update(move |s| {
            s.look.layout_edits.remove(name.as_str());
            if let Some(existing) = s.look.bundle.layouts.iter_mut().find(|l| l.name == name) {
                existing.dump = dump;
                existing.size = size;
            } else {
                s.look.bundle.layouts.push(NamedLayout { name, dump, size });
            }
        });
        self.close_layout_dialog(window, cx);
    }

    fn overwrite_layout(&mut self, name: &str, window: &Window, cx: &mut Context<Self>) {
        let name = name.to_string();
        let Ok(dump) = self.dock_dump(cx) else {
            return;
        };
        let size = Some(window_size(window));
        Settings::update(move |s| {
            s.look.layout_edits.remove(name.as_str());
            if let Some(existing) = s.look.bundle.layouts.iter_mut().find(|l| l.name == name) {
                existing.dump = dump;
                existing.size = size;
            } else {
                s.look.bundle.layouts.push(NamedLayout { name, dump, size });
            }
        });
        cx.notify();
    }

    fn overwrite_confirmed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = match &self.layout_dialog {
            Some(LayoutDialog::ConfirmOverwrite(name)) => name.clone(),
            _ => return,
        };
        self.overwrite_layout(&name, window, cx);
        self.close_layout_dialog(window, cx);
    }

    fn apply_confirmed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = match &self.layout_dialog {
            Some(LayoutDialog::ConfirmApply(name)) => name.clone(),
            _ => return,
        };
        self.apply_named_layout(&name, window, cx);
        self.close_layout_dialog(window, cx);
    }

    pub(crate) fn confirm_close_locked(
        &mut self,
        panel: Arc<dyn PanelView>,
        tabs: WeakEntity<TabPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = panel
            .tab_name(cx)
            .unwrap_or_else(|| panel::display_name(panel.panel_name(cx)).into());
        self.layout_dialog = Some(LayoutDialog::ConfirmCloseLocked { panel, tabs, name });
        window.focus(&self.focus);
        cx.notify();
    }

    fn close_locked_confirmed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(LayoutDialog::ConfirmCloseLocked { panel, tabs, .. }) = &self.layout_dialog else {
            return;
        };
        let panel = panel.clone();
        let id = panel.view().entity_id();
        if composite::hosts(id, cx) {
            // Deferred: recording the close reads this workspace for its dock.
            window.defer(cx, move |window, cx| {
                composite::close_hosted(id, window, cx);
            });
        } else if let Some(tabs) = tabs.upgrade() {
            tabs.update(cx, |tabs, cx| tabs.remove_panel(panel, window, cx));
        }
        self.close_layout_dialog(window, cx);
    }

    pub(crate) fn confirm_trash(
        &mut self,
        state: AppState,
        ids: Vec<i64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if ids.is_empty() {
            return;
        }

        if !panel::trashable(&state, &ids, cx) {
            // `post` would update this window again from inside its own update.
            Toast::new(Tone::Info, rox_i18n::t!("workspace-trash-not-files")).show(window, cx);
            return;
        }

        let Ok(mut files) = state.library.read(cx).paths_for(&ids) else {
            return;
        };
        files.sort();
        files.dedup();
        if files.is_empty() {
            return;
        }

        let dialog = LayoutDialog::ConfirmTrash {
            library: state.library.clone(),
            files,
        };
        self.raise_confirm(dialog, window, cx);
    }

    fn raise_confirm(&mut self, dialog: LayoutDialog, window: &mut Window, cx: &mut Context<Self>) {
        if self.layout_dialog.is_none() {
            self.focus_before_dialog = window.focused(cx);
        }

        self.layout_dialog = Some(dialog);
        window.activate_window();
        window.focus(&self.focus);
        cx.notify();
    }

    fn delete_confirmed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(LayoutDialog::ConfirmDelete(ask)) = self.layout_dialog.take() else {
            return;
        };
        self.close_layout_dialog(window, cx);

        (ask.run)(cx);
    }

    /// Always the OS trash, never an unlink: a wrong click has to be undoable.
    fn trash_confirmed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(LayoutDialog::ConfirmTrash { library, files }) = self.layout_dialog.take() else {
            return;
        };
        self.close_layout_dialog(window, cx);

        let origin = window.window_handle();
        let total = files.len();
        cx.spawn(async move |_, cx| {
            let (trashed, first_error) = cx
                .background_executor()
                .spawn(async move {
                    let mut trashed = Vec::new();
                    let mut first_error = None;

                    for path in files {
                        match trash::delete(&path) {
                            Ok(()) => trashed.push(path),

                            Err(e) => {
                                log::warn!("trash {}: {e}", path.display());
                                first_error.get_or_insert_with(|| {
                                    crate::duplicates::trash_failure(&path, &e)
                                });
                            }
                        }
                    }

                    (trashed, first_error)
                })
                .await;

            cx.update(|cx| {
                let moved = trashed.len();
                library.update(cx, |library, cx| library.remove_files(trashed, cx));

                match first_error {
                    None => Toast::new(
                        Tone::Good,
                        rox_i18n::t!("workspace-trash-done", count = moved as u64),
                    ),

                    Some(error) => Toast::new(Tone::Bad, error).title(rox_i18n::t!(
                        "workspace-trash-failed",
                        failed = (total - moved) as u64,
                        count = total as u64
                    )),
                }
                .post(origin, cx);
            })
            .ok();
        })
        .detach();
    }

    /// Capture phase: a focused search box would otherwise eat Escape before the dialog hears it.
    fn dialog_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(dialog) = self.layout_dialog.as_ref() else {
            return false;
        };
        if event.keystroke.modifiers.modified() {
            return false;
        }
        if event.keystroke.key == "escape" {
            self.close_layout_dialog(window, cx);
            return true;
        }

        if event.keystroke.key != "enter" || !self.dialog_focus.is_focused(window) {
            return false;
        }

        if dialog.destructive() {
            self.close_layout_dialog(window, cx);
            return true;
        }

        enum Yes {
            Apply,
            ApplyWorkspace,
            CloseLocked,
        }
        let yes = match dialog {
            LayoutDialog::ConfirmApply(_) => Some(Yes::Apply),
            LayoutDialog::ConfirmApplyWorkspace { card, .. } => {
                (!card.splits_apply()).then_some(Yes::ApplyWorkspace)
            }
            LayoutDialog::ConfirmCloseLocked { .. } => Some(Yes::CloseLocked),
            _ => None,
        };
        match yes {
            Some(Yes::Apply) => self.apply_confirmed(window, cx),
            Some(Yes::ApplyWorkspace) => {
                self.apply_workspace_confirmed(ApplyShaders::Skip, window, cx)
            }
            Some(Yes::CloseLocked) => self.close_locked_confirmed(window, cx),
            None => return false,
        }
        true
    }

    fn close_layout_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.layout_dialog = None;
        self._layout_input = None;

        match self.focus_before_dialog.take() {
            Some(before) => {
                window.focus(&before);

                cx.on_next_frame(window, |this, window, cx| {
                    if !this.focus.contains_focused(window, cx) {
                        window.focus(&this.focus);
                    }
                });
            }
            None => window.focus(&self.focus),
        }
        cx.notify();

        native_menu::rebuild(cx);
    }

    fn toggle_quick_play(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.quick_play.take().is_some() {
            self._quick_play_dismissed = None;
            window.focus(&self.focus);
            cx.notify();
            return;
        }
        let modal = cx.new(|cx| QuickPlay::new(self.state.clone(), window, cx));
        self._quick_play_dismissed =
            Some(
                cx.subscribe_in(&modal, window, |this, _, _: &DismissEvent, window, cx| {
                    this.quick_play = None;
                    this._quick_play_dismissed = None;
                    window.focus(&this.focus);
                    cx.notify();
                }),
            );
        window.focus(&modal.read(cx).focus_handle(cx));
        self.quick_play = Some(modal);
        cx.notify();
    }

    fn toggle_goto(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.goto.take().is_some() {
            self._goto_dismissed = None;
            window.focus(&self.focus);
            cx.notify();
            return;
        }
        if self.state.player.read(cx).now_playing().is_none() {
            return;
        }
        let modal = cx.new(|cx| GoTo::new(self.state.clone(), window, cx));
        self._goto_dismissed =
            Some(
                cx.subscribe_in(&modal, window, |this, _, _: &DismissEvent, window, cx| {
                    this.goto = None;
                    this._goto_dismissed = None;
                    window.focus(&this.focus);
                    cx.notify();
                }),
            );
        window.focus(&modal.read(cx).focus_handle(cx));
        self.goto = Some(modal);
        cx.notify();
    }

    pub(crate) fn toggle_queue_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.queue_modal.take().is_some() {
            window.focus(&self.focus);
            cx.notify();
            return;
        }
        let modal = cx.new(|cx| QueuePanel::windowed(self.state.clone(), window, cx));
        window.focus(&modal.read(cx).focus_handle(cx));
        self.queue_modal = Some(modal);
        cx.notify();
    }

    fn close_queue_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.queue_modal = None;
        window.focus(&self.focus);
        cx.notify();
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

    pub fn open_paths(
        &mut self,
        mode: rox_library::open_files::LaunchMode,
        paths: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        play_launch_paths(&self.state, mode, paths, cx);
    }

    fn play_dropped(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let paths = self.open_dropped_documents(paths, window, cx);
        self.play_keys(loose_keys(paths), cx);
    }

    fn open_dropped_documents(
        &mut self,
        paths: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<PathBuf> {
        let (documents, rest) = rox_library::open_files::split_documents(paths);
        crate::documents::open_in(self, documents, window, cx);
        rest
    }

    fn play_keys(&mut self, keys: Vec<TrackKey>, cx: &mut Context<Self>) {
        if keys.is_empty() {
            return;
        }
        self.state
            .player
            .update(cx, |player, cx| player.play_now(keys, cx));
    }

    fn queue_dropped(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let paths = self.open_dropped_documents(paths, window, cx);
        self.queue_keys(loose_keys(paths), cx);
    }

    fn queue_keys(&mut self, keys: Vec<TrackKey>, cx: &mut Context<Self>) {
        if keys.is_empty() {
            return;
        }
        self.state
            .player
            .update(cx, |player, cx| player.enqueue(keys, cx));
    }

    fn drop_zones_overlay(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let external = cx.active_drag_is::<ExternalPaths>();
        if !external && !cx.active_drag_is::<PlayDrag>() {
            self.drop_reveal = None;
            return None;
        }
        let pointer = window.mouse_position();
        let reveal = self.drop_reveal.get_or_insert(DropReveal {
            origin: pointer,
            revealed: external,
        });
        if !reveal.revealed {
            let travelled = (pointer - reveal.origin).magnitude();
            reveal.revealed = travelled >= palette::scaled_px(DROP_REVEAL_DISTANCE).to_f64();
        }
        if !reveal.revealed {
            return None;
        }

        let inert = self.dock.read(cx).accepts_drop_at(pointer, cx);

        Some(
            div()
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .justify_end()
                .p(tokens::SPACE_MD)
                .bg(rgba(0x00000033))
                .child(
                    div()
                        .h(palette::scaled_px(DROP_ZONE_HEIGHT))
                        .flex()
                        .flex_row()
                        .gap(tokens::SPACE_MD)
                        .child(self.drop_zone(
                            rox_i18n::t!("workspace-drop-play-now"),
                            icons::PLAY,
                            true,
                            inert,
                            cx,
                        ))
                        .child(self.drop_zone(
                            rox_i18n::t!("workspace-drop-add-queue"),
                            icons::LIST_MUSIC,
                            false,
                            inert,
                            cx,
                        )),
                )
                .into_any_element(),
        )
    }

    fn drop_zone(
        &self,
        label: impl Into<SharedString>,
        icon: &'static str,
        play_now: bool,
        inert: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let card = div()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(tokens::SPACE_SM)
            .rounded(tokens::RADIUS)
            .border_2();

        if inert {
            return card
                .border_color(palette::alpha(palette::border_light(), 0x55))
                .bg(palette::alpha(palette::bg_menu_opaque(), 0x66))
                .text_color(palette::text_faint())
                .child(Icon::default().path(icon))
                .child(div().text_lg().child(label.into()));
        }

        let card = card
            .occlude()
            .border_color(palette::border_light())
            .bg(palette::bg_menu_opaque())
            .text_color(palette::text_muted())
            .child(Icon::default().path(icon))
            .child(div().text_lg().child(label.into()))
            .drag_over::<ExternalPaths>(|style, _, _, _| {
                style
                    .border_color(palette::accent())
                    .bg(palette::bg_control_hover_opaque())
            })
            .drag_over::<PlayDrag>(|style, _, _, _| {
                style
                    .border_color(palette::accent())
                    .bg(palette::bg_control_hover_opaque())
            });

        if play_now {
            card.on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                this.play_dropped(paths.paths().to_vec(), window, cx);
            }))
            .on_drop(cx.listener(|this, drag: &PlayDrag, _, cx| {
                this.play_keys(drag.keys.to_vec(), cx);
            }))
        } else {
            card.on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                this.queue_dropped(paths.paths().to_vec(), window, cx);
            }))
            .on_drop(cx.listener(|this, drag: &PlayDrag, _, cx| {
                this.queue_keys(drag.keys.to_vec(), cx);
            }))
        }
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

    pub(crate) fn save_layout_soon(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_task = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(SAVE_DEBOUNCE).await;
            this.update_in(cx, |this, window, cx| this.persist(window, cx))
                .ok();
        }));
    }

    pub(crate) fn persist(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.save_task = None;
        let layout = self.dock_dump(cx).ok().filter(|_| !self.dock_is_empty(cx));
        let bounds = window.window_bounds();
        let frame = bounds.get_bounds();
        // X11's frame origin is relative to the WM's decoration, so prefer the platform's read.
        let origin = self
            .placement_origin(window, cx)
            .or_else(|| {
                let saved = (!placement::bounds_have_origin())
                    .then(|| Settings::load().windows.main)
                    .flatten()?;
                Some(WindowOrigin {
                    x: saved.x,
                    y: saved.y,
                })
            })
            .unwrap_or(WindowOrigin {
                x: frame.origin.x.into(),
                y: frame.origin.y.into(),
            });
        let window_state = WindowState {
            x: origin.x,
            y: origin.y,
            width: frame.size.width.into(),
            height: frame.size.height.into(),
            maximized: matches!(bounds, WindowBounds::Maximized(_)),
            pinned: self.pinned(window, cx),
        };

        let library = self.state.library.read(cx);
        let last_track = self.state.player.read(cx).now_playing().and_then(|now| {
            let id = library.id_for_key(&now.key)?;
            Some(LastTrack {
                id,
                sub: now.key.sub,
                position_secs: now.position_secs,
            })
        });

        let station = self.state.player.read(cx).station().unwrap_or_default();
        let last_queue = self.state.player.read(cx).queue_state().and_then(
            |(entries, cursor, position_secs)| {
                let mut tracks = Vec::with_capacity(entries.len());
                let mut new_cursor = 0;
                for (i, (key, explicit)) in entries.iter().enumerate() {
                    if let Some(id) = library.id_for_key(key) {
                        if i <= cursor {
                            new_cursor = tracks.len();
                        }
                        tracks.push(QueuedTrack {
                            id,
                            sub: key.sub,
                            explicit: *explicit,
                        });
                    }
                }
                (!tracks.is_empty()).then_some(QueueState {
                    entries: tracks,
                    cursor: new_cursor,
                    position_secs,
                    station,
                })
            },
        );
        Settings::update(move |s| {
            if let Some(layout) = layout {
                s.look.layout = Some(layout);
            }
            s.windows.main = Some(window_state);
            s.session.last_track = last_track;
            s.session.last_queue = last_queue;
        });
    }

    fn add_to_selected_grid(
        &self,
        panel: Arc<dyn PanelView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Arc<dyn PanelView>> {
        let Some(tabs) = crate::panels::canvas::selected_empty_grid(self, cx) else {
            return Some(panel);
        };

        tabs.update(cx, |tabs, cx| tabs.add_panel(panel, window, cx));
        None
    }

    fn add_center(
        &mut self,
        panel: Arc<dyn PanelView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(panel) = self.add_to_selected_grid(panel, window, cx) else {
            return;
        };

        let tabs = if let Some(tabs) = self.canvas_tabs(cx) {
            tabs
        } else if self.center_tabs.read(cx).visible(cx) {
            self.center_tabs.clone()
        } else {
            match self.state.tab_hosts.read(cx).last_live(cx) {
                Some(tabs) => tabs,
                _ => {
                    let tabs_view: Arc<dyn PanelView> = Arc::new(self.center_tabs.clone());
                    let weak_dock = self.dock.downgrade();
                    self.stack.update(cx, |stack, cx| {
                        stack.insert_panel_before(tabs_view, 0, None, weak_dock, window, cx);
                    });
                    self.center_tabs.clone()
                }
            }
        };
        tabs.update(cx, |tabs, cx| tabs.add_panel(panel, window, cx));
    }

    fn add_bottom(
        &mut self,
        panel: Arc<dyn PanelView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(panel) = self.add_to_selected_grid(panel, window, cx) else {
            return;
        };

        let weak_dock = self.dock.downgrade();

        let row: Arc<dyn PanelView> = Arc::new(self.bottom_stack.clone());
        self.stack.update(cx, |stack, cx| {
            stack.add_panel(
                row,
                Some(px(TRANSPORT_ROW_H)),
                weak_dock.clone(),
                window,
                cx,
            );
        });
        let (_, tabs) = tabs_item(vec![panel], &weak_dock, window, cx);
        self.bottom_stack.update(cx, |stack, cx| {
            stack.add_panel(Arc::new(tabs), None, weak_dock, window, cx);
        });
    }

    fn add_top(&mut self, panel: Arc<dyn PanelView>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = self.add_to_selected_grid(panel, window, cx) else {
            return;
        };

        let weak_dock = self.dock.downgrade();
        let (_, tabs) = tabs_item(vec![panel], &weak_dock, window, cx);
        self.stack.update(cx, |stack, cx| {
            stack.insert_panel_before(
                Arc::new(tabs),
                0,
                Some(px(SEARCH_BAR_H)),
                weak_dock,
                window,
                cx,
            );
        });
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

    fn empty_hint(&mut self, cx: &mut Context<Self>) -> Div {
        div()
            .absolute()
            .inset_0()
            .bg(palette::bg_elevated())
            .child(
                div()
                    .id("empty-launcher")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.launcher_scroll)
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex_grow()
                            .flex_shrink_0()
                            .py(tokens::SPACE_MD)
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .child(self.launcher_column(cx)),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .top(tokens::SPACE_SM)
                    .right(tokens::SPACE_SM)
                    .child(panel::icon_control(
                        icons::INFO,
                        palette::text_muted(),
                        panel::Tip::keyed(
                            "open-welcome-hint",
                            rox_i18n::t!("workspace-launcher-open-welcome"),
                        ),
                        |this: &mut Self, cx| {
                            crate::startup::welcome_window::open(this.state.clone(), cx);
                        },
                        cx,
                    )),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(Scrollbar::vertical(&self.launcher_scroll)),
            )
    }

    fn launcher_column(&mut self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(tokens::SPACE_MD)
            .max_w(px(600.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .pb(tokens::SPACE_XS)
                    .child(
                        svg()
                            .path(icons::LOGO)
                            .size(px(40.))
                            .text_color(palette::text()),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_color(palette::text())
                                    .child(rox_i18n::t!("workspace-launcher-title")),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(palette::text_muted())
                                    .child(rox_i18n::t!("workspace-launcher-hint")),
                            )
                            .when_some(self.layout_error.clone(), |d, message| {
                                d.child(
                                    div()
                                        .pt(tokens::SPACE_XS)
                                        .text_xs()
                                        .text_color(palette::accent())
                                        .child(message),
                                )
                            }),
                    ),
            )
            .children(catalog::sections().map(|section| {
                let tiles = section.panels.iter().map(|def| {
                    launcher_tile(
                        rox_i18n::t!(def.label),
                        def.icon,
                        catalog::supports_signals(def),
                        cx.listener(move |this, _, window, cx| {
                            this.run(MenuAction::OpenPanel(def), window, cx);
                        }),
                    )
                });
                let group_label = section
                    .group
                    .map(|(label, _)| rox_i18n::t!(label))
                    .unwrap_or_else(|| rox_i18n::t!("menu-panels"));
                launcher_section(group_label, tiles)
            }))
            .children({
                let (single, branching): (Vec<_>, Vec<_>) = catalog::plugin_sections()
                    .into_iter()
                    .partition(|section| section.single());
                let mut sections = Vec::new();

                if !single.is_empty() {
                    let tiles: Vec<Div> = single
                        .into_iter()
                        .filter_map(|section| {
                            let preset = section.presets.into_iter().next()?;
                            let (plugin, key) = (section.plugin, preset.name);
                            Some(launcher_tile(
                                section.label,
                                catalog::PLUGINS_ICON,
                                false,
                                cx.listener(move |this, _, window, cx| {
                                    this.run_plugin_panel(
                                        &plugin,
                                        &key,
                                        PanelTarget::Open,
                                        window,
                                        cx,
                                    );
                                }),
                            ))
                        })
                        .collect();
                    sections.push(launcher_section(
                        rox_i18n::t!(catalog::PLUGINS_LABEL),
                        tiles,
                    ));
                }

                for section in branching {
                    let plugin = section.plugin;
                    let tiles: Vec<Div> = section
                        .presets
                        .into_iter()
                        .map(|preset| {
                            let icon = panel_presets::icon_for(&preset);
                            let label = catalog::entry_label(&preset);
                            let (plugin, key) = (plugin.clone(), preset.name);
                            launcher_tile(
                                label,
                                icon,
                                false,
                                cx.listener(move |this, _, window, cx| {
                                    this.run_plugin_panel(
                                        &plugin,
                                        &key,
                                        PanelTarget::Open,
                                        window,
                                        cx,
                                    );
                                }),
                            )
                        })
                        .collect();
                    sections.push(launcher_section(section.label, tiles));
                }

                sections
            })
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_XS)
                    .pt(tokens::SPACE_XS)
                    .text_xs()
                    .text_color(palette::text_muted())
                    .cursor_pointer()
                    .hover(|d| d.text_color(palette::text()))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            crate::startup::welcome_window::open(this.state.clone(), cx);
                        }),
                    )
                    .child(rox_i18n::t!("workspace-launcher-need-help")),
            )
    }

    fn mini_button(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        self.mini_layout.as_ref()?;

        let (icon, tip) = if self.on_mini() {
            (icons::MAXIMIZE, rox_i18n::t!("workspace-mini-tip-back"))
        } else {
            (icons::MINIMIZE, rox_i18n::t!("workspace-mini-tip-shrink"))
        };
        Some(
            panel::Tip::keyed("mini-toggle", tip).apply(
                div()
                    .h_full()
                    .px(tokens::SPACE_MD)
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .hover(|d| d.bg(palette::bg_menu_hover()))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| this.toggle_mini(window, cx)),
                    )
                    .child(
                        svg()
                            .path(icon)
                            .size(px(14.))
                            .text_color(palette::text_muted()),
                    ),
            ),
        )
    }

    fn layout_dialog_overlay(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let dialog = self.layout_dialog.as_ref()?;
        let destructive = dialog.destructive();

        let typing = matches!(
            dialog,
            LayoutDialog::Save(_) | LayoutDialog::SaveWorkspace(_)
        );
        if !typing && !self.dialog_focus.contains_focused(window, cx) {
            window.focus(&self.dialog_focus);
        }
        let card = div()
            .track_focus(&self.dialog_focus)
            .flex()
            .flex_col()
            .gap(tokens::SPACE_MD)
            .w(px(match dialog {
                LayoutDialog::ConfirmConvert => 400.,
                _ => 320.,
            }))
            .p(tokens::SPACE_MD)
            .rounded(tokens::RADIUS)
            .bg(palette::bg_menu_opaque())
            .border_1()
            .border_color(palette::border_light())
            .shadow_md()
            .occlude();
        let card = match dialog {
            LayoutDialog::Save(input) => card
                .key_context("SearchInput")
                .child(div().child(rox_i18n::t!("workspace-dialog-save-layout-title")))
                .child(Input::new(input))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap(tokens::SPACE_SM)
                        .child(dialog_button(
                            rox_i18n::t!("workspace-dialog-cancel"),
                            false,
                            cx.listener(|this, _, window, cx| this.close_layout_dialog(window, cx)),
                        ))
                        .child(dialog_button(
                            rox_i18n::t!("workspace-dialog-save"),
                            true,
                            cx.listener(|this, _, window, cx| this.commit_save(window, cx)),
                        )),
                ),
            LayoutDialog::ConfirmOverwrite(name) => card
                .child(div().child(rox_i18n::t!(
                    "workspace-dialog-overwrite-title",
                    name = name.as_str()
                )))
                .child(
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(rox_i18n::t!("workspace-layout-overwrite-body")),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap(tokens::SPACE_SM)
                        .child(dialog_button(
                            rox_i18n::t!("workspace-dialog-cancel"),
                            destructive,
                            cx.listener(|this, _, window, cx| this.close_layout_dialog(window, cx)),
                        ))
                        .child(dialog_button(
                            rox_i18n::t!("workspace-dialog-overwrite"),
                            !destructive,
                            cx.listener(|this, _, window, cx| this.overwrite_confirmed(window, cx)),
                        )),
                ),
            LayoutDialog::ConfirmApply(name) => card
                .child(div().child(rox_i18n::t!(
                    "workspace-dialog-apply-title",
                    name = name.as_str()
                )))
                .child(
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(rox_i18n::t!("workspace-layout-apply-body")),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap(tokens::SPACE_SM)
                        .child(dialog_button(
                            rox_i18n::t!("workspace-dialog-cancel"),
                            false,
                            cx.listener(|this, _, window, cx| this.close_layout_dialog(window, cx)),
                        ))
                        .child(dialog_button(
                            rox_i18n::t!("workspace-dialog-apply"),
                            true,
                            cx.listener(|this, _, window, cx| this.apply_confirmed(window, cx)),
                        )),
                ),
            LayoutDialog::SaveWorkspace(input) => card
                .key_context("SearchInput")
                .child(div().child(rox_i18n::t!("workspace-dialog-save-workspace-title")))
                .child(Input::new(input))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap(tokens::SPACE_SM)
                        .child(dialog_button(
                            rox_i18n::t!("workspace-dialog-cancel"),
                            false,
                            cx.listener(|this, _, window, cx| this.close_layout_dialog(window, cx)),
                        ))
                        .child(dialog_button(
                            rox_i18n::t!("workspace-dialog-save"),
                            true,
                            cx.listener(|this, _, window, cx| {
                                this.commit_save_workspace(window, cx)
                            }),
                        )),
                ),
            LayoutDialog::ConfirmOverwriteWorkspace(name) => card
                .child(div().child(rox_i18n::t!(
                    "workspace-dialog-overwrite-title",
                    name = name.as_str()
                )))
                .child(
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(rox_i18n::t!("workspace-overwrite-body")),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap(tokens::SPACE_SM)
                        .child(dialog_button(
                            rox_i18n::t!("workspace-dialog-cancel"),
                            destructive,
                            cx.listener(|this, _, window, cx| this.close_layout_dialog(window, cx)),
                        ))
                        .child(dialog_button(
                            rox_i18n::t!("workspace-dialog-overwrite"),
                            !destructive,
                            cx.listener(|this, _, window, cx| {
                                this.overwrite_workspace_confirmed(window, cx)
                            }),
                        )),
                ),
            LayoutDialog::ConfirmApplyWorkspace {
                card: bundle_card,
                imported,
                update,
            } => {
                let shaders = bundle_card.shader_line();
                let split = bundle_card.splits_apply();

                let body = crate::package_card::apply_body(
                    bundle_card,
                    crate::package_card::ApplyText {
                        lead: match (update, *imported) {
                            (Some(_), _) => rox_i18n::t!("workspace-apply-updated-body"),
                            (None, true) => rox_i18n::t!("workspace-apply-imported-body"),
                            (None, false) => rox_i18n::t!("workspace-apply-body"),
                        },
                        version: update.as_ref().map(|update| match update.from.is_empty() {
                            true => rox_i18n::t!(
                                "workspace-apply-updated-version",
                                to = update.to.as_str()
                            ),
                            false => rox_i18n::t!(
                                "workspace-apply-updated-versions",
                                from = update.from.as_str(),
                                to = update.to.as_str()
                            ),
                        }),
                        notes: update
                            .as_ref()
                            .map(|update| SharedString::from(update.notes.clone())),
                        acts: true,
                    },
                );

                let footer = div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .justify_end()
                    .gap(tokens::SPACE_SM)
                    .child(dialog_button(
                        if *imported {
                            rox_i18n::t!("workspace-dialog-not-now")
                        } else {
                            rox_i18n::t!("workspace-dialog-cancel")
                        },
                        false,
                        cx.listener(|this, _, window, cx| this.close_layout_dialog(window, cx)),
                    ))
                    .child(dialog_button(
                        if split {
                            rox_i18n::t!("workspace-dialog-without-shaders")
                        } else {
                            rox_i18n::t!("workspace-dialog-apply")
                        },
                        !split,
                        cx.listener(|this, _, window, cx| {
                            this.apply_workspace_confirmed(ApplyShaders::Skip, window, cx)
                        }),
                    ))
                    .children(split.then(|| {
                        dialog_button(
                            if shaders.is_some() {
                                rox_i18n::t!("workspace-dialog-approve-apply")
                            } else {
                                rox_i18n::t!("workspace-dialog-with-shaders")
                            },
                            true,
                            cx.listener(|this, _, window, cx| {
                                this.apply_workspace_confirmed(ApplyShaders::Wear, window, cx)
                            }),
                        )
                    }));

                dialog_card("workspace-apply-card", body, footer)
                    .w(px(crate::package_card::WIDTH))
                    .track_focus(&self.dialog_focus)
                    .occlude()
            }
            LayoutDialog::ConfirmCloseLocked { name, .. } => card
                .child(div().child(rox_i18n::t!(
                    "workspace-dialog-close-title",
                    name = name.as_ref()
                )))
                .child(
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(rox_i18n::t!("workspace-panel-locked-close-body")),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap(tokens::SPACE_SM)
                        .child(dialog_button(
                            rox_i18n::t!("workspace-dialog-cancel"),
                            false,
                            cx.listener(|this, _, window, cx| this.close_layout_dialog(window, cx)),
                        ))
                        .child(dialog_button(
                            rox_i18n::t!("workspace-dialog-close"),
                            true,
                            cx.listener(|this, _, window, cx| {
                                this.close_locked_confirmed(window, cx)
                            }),
                        )),
                ),
            LayoutDialog::ConfirmTrash { files, .. } => card
                .child(div().child(rox_i18n::t!(
                    "workspace-trash-title",
                    count = files.len() as u64
                )))
                .child(
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(rox_i18n::t!("workspace-trash-body")),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap(tokens::SPACE_SM)
                        .child(dialog_button(
                            rox_i18n::t!("workspace-dialog-cancel"),
                            destructive,
                            cx.listener(|this, _, window, cx| this.close_layout_dialog(window, cx)),
                        ))
                        .child(dialog_button(
                            rox_i18n::t!("workspace-dialog-trash"),
                            !destructive,
                            cx.listener(|this, _, window, cx| this.trash_confirmed(window, cx)),
                        )),
                ),
            LayoutDialog::ConfirmDelete(ask) => card
                .child(div().child(ask.title.clone()))
                .child(
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(ask.body.clone()),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap(tokens::SPACE_SM)
                        .child(dialog_button(
                            rox_i18n::t!("workspace-dialog-cancel"),
                            destructive,
                            cx.listener(|this, _, window, cx| this.close_layout_dialog(window, cx)),
                        ))
                        .child(dialog_button(
                            ask.yes.clone(),
                            !destructive,
                            cx.listener(|this, _, window, cx| this.delete_confirmed(window, cx)),
                        )),
                ),
            LayoutDialog::ConfirmConvert => {
                let note = |key: &'static str| {
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(rox_i18n::t!(key))
                };

                card.child(div().child(rox_i18n::t!("workspace-dialog-convert-title")))
                    .child(note("workspace-dialog-convert-one-body"))
                    .child(note("workspace-dialog-convert-each-body"))
                    .child(note("workspace-dialog-convert-body"))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .justify_end()
                            .gap(tokens::SPACE_SM)
                            .child(dialog_button(
                                rox_i18n::t!("workspace-dialog-cancel"),
                                destructive,
                                cx.listener(|this, _, window, cx| {
                                    this.close_layout_dialog(window, cx)
                                }),
                            ))
                            .child(dialog_button(
                                rox_i18n::t!("workspace-dialog-convert-one"),
                                !destructive,
                                cx.listener(|this, _, window, cx| {
                                    this.convert_confirmed(Conversion::OneGrid, window, cx)
                                }),
                            ))
                            .child(dialog_button(
                                rox_i18n::t!("workspace-dialog-convert-each"),
                                !destructive,
                                cx.listener(|this, _, window, cx| {
                                    this.convert_confirmed(Conversion::EachGroup, window, cx)
                                }),
                            )),
                    )
            }
        };
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .p(tokens::SPACE_MD)
                .bg(rgba(0x00000066))
                .child(card)
                .into_any_element(),
        )
    }

    fn queue_modal_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let queue = self.queue_modal.clone()?;
        let card = div()
            .w(px(640.))
            .h(px(520.))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(tokens::RADIUS)
            .bg(palette::bg_menu_opaque())
            .border_1()
            .border_color(palette::border_light())
            .shadow_md()
            .occlude()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    this.close_queue_modal(window, cx);
                }
            }))
            .child(queue);
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0x00000066))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| this.close_queue_modal(window, cx)),
                )
                .child(card)
                .into_any_element(),
        )
    }
}

fn float_modal(modal: impl IntoElement) -> Div {
    div()
        .absolute()
        .inset_0()
        .occlude()
        .flex()
        .flex_col()
        .items_center()
        .pt(px(96.))
        .child(modal)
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

fn resize_clamped(window: &mut Window, size: LayoutSize) -> gpui::Size<Pixels> {
    let size = gpui::size(
        px(size.width).max(rox_core::settings::MIN_WINDOW_SIZE.width),
        px(size.height).max(rox_core::settings::MIN_WINDOW_SIZE.height),
    );
    window.resize(size);
    size
}

fn window_size(window: &Window) -> LayoutSize {
    let size = window.window_bounds().get_bounds().size;
    LayoutSize {
        width: size.width.into(),
        height: size.height.into(),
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

pub(crate) fn menu_section(label: &'static str) -> Div {
    div()
        .mt(tokens::SPACE_XS)
        .pt(tokens::SPACE_XS)
        .px(tokens::SPACE_MD)
        .border_t_1()
        .border_color(palette::border())
        .text_xs()
        .text_color(palette::text_muted())
        .child(rox_i18n::t!(label))
}

fn tile_row() -> Div {
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_center()
        .gap(tokens::SPACE_SM)
}

fn launcher_section(header: impl Into<SharedString>, tiles: impl IntoIterator<Item = Div>) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(tokens::SPACE_SM)
        .child(
            div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(header.into()),
        )
        .child(tile_row().children(tiles))
}

fn launcher_tile(
    label: impl Into<SharedString>,
    icon: &'static str,
    signals: bool,
    on_click: impl Fn(&gpui::MouseDownEvent, &mut Window, &mut App) + 'static,
) -> Div {
    div()
        .flex_none()
        .px(tokens::SPACE_MD)
        .py(tokens::SPACE_XS)
        .rounded(tokens::RADIUS)
        .cursor_pointer()
        .bg(palette::bg_control())
        .hover(|d| d.bg(palette::bg_control_hover()))
        .on_mouse_down(MouseButton::Left, on_click)
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_SM)
        .child(
            svg()
                .path(icon)
                .size_3p5()
                .text_color(palette::text_muted()),
        )
        .child(label.into())
        .when(signals, |d| {
            d.child(
                svg()
                    .path(icons::AUDIO_WAVEFORM)
                    .size_3()
                    .text_color(palette::text_faint()),
            )
        })
}

fn dialog_button(
    label: impl Into<SharedString>,
    primary: bool,
    on_click: impl Fn(&gpui::MouseDownEvent, &mut Window, &mut App) + 'static,
) -> Div {
    div()
        .flex_none()
        .px(tokens::SPACE_MD)
        .py(tokens::SPACE_XS)
        .rounded(tokens::RADIUS)
        .cursor_pointer()
        .map(|d| {
            if primary {
                d.bg(palette::accent())
                    .text_color(palette::text_on_accent())
                    .hover(|d| d.opacity(0.9))
            } else {
                d.bg(palette::bg_control())
                    .hover(|d| d.bg(palette::bg_control_hover()))
            }
        })
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            window.prevent_default();
            on_click(event, window, cx);
        })
        .child(label.into())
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
            || (window.modifiers().alt && !self.pointer_down);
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
                .on_action(cx.listener(|this, _: &FindDuplicates, _, cx| {
                    this.open_duplicates(cx);
                }))
                .on_action(cx.listener(|this, _: &TagGenres, _, cx| {
                    this.open_genre_tagger(cx);
                }))
                .on_action(cx.listener(|this, _: &OpenQuickPlay, window, cx| {
                    this.toggle_quick_play(window, cx);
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
                // Quit bypasses the window close hook, so dump the layout and frame here.
                .on_action(cx.listener(|this, _: &Quit, window, cx| {
                    this.persist(window, cx);
                    cx.quit();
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
                .when_some(settings::app_font(), |d, font| d.font_family(font))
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
                        .when(dock_empty, |d| d.child(self.empty_hint(cx))),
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
                // Not deferred: gpui panics on a defer_draw inside a deferred draw.
                // `overlay_phase` keeps a panel's end-of-frame shader pass from swallowing it.
                .when_some(self.quick_play.clone(), |d, modal| {
                    d.child(overlay_phase(float_modal(modal)))
                })
                .when_some(self.goto.clone(), |d, modal| {
                    d.child(overlay_phase(float_modal(modal)))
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
    use super::denoise_f32;
    use serde_json::json;

    use rox_library::cue::TrackKey;
    use rox_library::store::TrackMeta;
    use std::path::PathBuf;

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
                    crate::keymap::command(id).is_some(),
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
        assert_eq!(rows, 11, "the menu grew or shrank without this test");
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

#[cfg(test)]
mod shader_feed_tests {
    use super::*;
    use rox_viz::AudioFeed;
    use rox_viz::signal::Source;

    fn silent_hub() -> (SignalHub, u64) {
        let hub = SignalHub::with_feed(Vec::new(), Arc::new(AudioFeed::new()));
        let (id, _) = hub.add(
            Source::Band {
                lo: 30.0,
                hi: 120.0,
            },
            0.0,
        );

        assert!(
            hub.value(id).is_some(),
            "the first read should give the band a slot"
        );
        (hub, id)
    }

    #[test]
    fn routes_take_over_the_feed_and_nothing_routed_keeps_pool_order() {
        let (hub, id) = silent_hub();
        set_post_shader_routes(Vec::new());
        assert_eq!(post_shader_signals(&hub), [0.0; panel::shader::SLOTS]);

        set_post_shader_routes(vec![Route {
            enabled: true,
            signal: id,
            target: panel::shader::slot_target(3),
            from: 0.5,
            to: 1.0,
            ..Route::default()
        }]);
        let signals = post_shader_signals(&hub);

        assert!(
            (signals[3] - 0.5).abs() < 1e-4,
            "slot 3 should read the route's quiet end, got {}",
            signals[3]
        );

        assert_eq!(signals[0], 0.0);

        set_post_shader_routes(vec![Route {
            enabled: true,
            signal: id + 99,
            target: panel::shader::slot_target(1),
            from: 0.5,
            to: 1.0,
            ..Route::default()
        }]);
        assert_eq!(post_shader_signals(&hub), [0.0; panel::shader::SLOTS]);

        set_post_shader_manual(vec![(5, 0.75), (3, 0.2)]);
        set_post_shader_routes(vec![Route {
            enabled: true,
            signal: id,
            target: panel::shader::slot_target(3),
            from: 0.5,
            to: 1.0,
            ..Route::default()
        }]);
        let signals = post_shader_signals(&hub);
        assert!(
            (signals[5] - 0.75).abs() < 1e-4,
            "an unrouted hand-set slot reads its value, got {}",
            signals[5]
        );
        assert!(
            (signals[3] - 0.5).abs() < 1e-4,
            "the route wins over the hand-set value, got {}",
            signals[3]
        );

        set_post_shader_routes(Vec::new());
        set_post_shader_manual(vec![(0, 0.9)]);
        let signals = post_shader_signals(&hub);
        assert!(
            (signals[0] - 0.9).abs() < 1e-4,
            "the pool feed steps around a hand-set slot, got {}",
            signals[0]
        );
        set_post_shader_manual(Vec::new());
        set_post_shader_routes(Vec::new());
    }
}

#[cfg(test)]
mod post_shader_program_tests {
    use super::*;
    use panel::shader::ProgramCtx;

    const SOURCE: &str = "fn fs_user(uv: vec2<f32>) -> vec4<f32> { return vec4<f32>(1.0); }";

    #[test]
    fn the_post_program_carries_where_its_source_came_from() {
        settings::note_approved(&panel::shader::fingerprint(SOURCE));

        let inline = PostShaderConfig {
            source: SOURCE.to_string(),
            ..PostShaderConfig::default()
        };
        assert_eq!(
            post_shader_program(&inline).expect("inline resolves"),
            Some((SOURCE.to_string(), ProgramCtx::detached()))
        );

        settings::note_shader_pool(vec![settings::NamedShader {
            name: "Grain".to_string(),
            source: SOURCE.to_string(),
            path: None,
            assets: Vec::new(),
        }]);
        let named = PostShaderConfig {
            name: Some("Grain".to_string()),
            source: "// the config's own".to_string(),
            ..PostShaderConfig::default()
        };
        assert_eq!(
            post_shader_program(&named).expect("the pool resolves"),
            Some((SOURCE.to_string(), ProgramCtx::named("Grain")))
        );

        settings::note_shader_pool(Vec::new());
        assert_eq!(
            post_shader_program(&named).expect("a miss isn't an error"),
            None
        );

        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("rox-post-shader-origin");
        std::fs::create_dir_all(&dir).expect("scratch dir");
        let path = dir.join("post.wgsl");
        std::fs::write(&path, SOURCE).expect("write");
        let file = PostShaderConfig {
            path: Some(path.clone()),
            ..PostShaderConfig::default()
        };
        assert_eq!(
            post_shader_program(&file).expect("the file resolves"),
            Some((SOURCE.to_string(), ProgramCtx::file(&path)))
        );
        std::fs::remove_dir_all(&dir).ok();

        settings::forget_approved(&panel::shader::fingerprint(SOURCE));
    }
}
