//! The main window: an in-window menubar over the dock area. gpui only
//! surfaces `set_menus` in the macOS system bar, so the bar is drawn
//! in-window to behave the same on every platform. The dock, tabs, splits,
//! and resize come from gpui-component per ADR 7; duplicate and pop-out
//! belong to the panels themselves. Playback UI is the transport panels in
//! the bottom dock; the PCM tap the audio views read is drained by the
//! player's own pump task, so nothing here has to keep rendering for
//! playback's sake.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, RwLock};
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, AnyWindowHandle, App, Axis, Bounds, Context, DismissEvent, Div, Entity,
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
use rox_panel_api::panel::{self, AppState, TabHosts, Tone};
use rox_panel_api::query::shared_query::SharedQuery;
use rox_panel_api::toast::Toast;
use rox_panel_api::track_ui::track_drag::PlayDrag;
use rox_panel_kit::ui::{Seg, chord, kbd_line};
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
use rox_panels::particles::ParticlesPanel;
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

pub(crate) mod menubar;
pub(crate) mod native_menu;

const MENU_BAR_H: f32 = 30.0;

/// How long an Alt press may last and still read as a tap rather than a
/// hold. A hold is the plain reveal; two taps pin the bar up.
const ALT_TAP_MAX: Duration = Duration::from_millis(400);

/// How far apart two Alt taps may be and still count as a double-tap.
const ALT_DOUBLE_TAP: Duration = Duration::from_millis(500);

// The registry of open workspace windows is in rox-panel-api now, so the
// app-level lookups panels make can resolve without the Workspace type. It
// holds the entity type-erased; the typed wrappers below downcast it back.
// front_workspace returns the handle and the shared state, which is all its
// callers (the tray, the taskbar, the tasks/EQ/signals/console windows, the
// single-instance guard) need.
use rox_panel_api::windows::OpenWorkspace;
use rox_panel_api::windows::{WorkspaceWindows, note_activated};
use rox_panel_kit::PlaceholderKey as _;

/// The workspace behind a registry entry, or None once its entity has
/// gone. The registry stores it type-erased so nothing below the binary
/// has to know this type.
fn typed_workspace(workspace: &gpui::AnyWeakEntity) -> Option<Entity<Workspace>> {
    workspace.upgrade()?.downcast::<Workspace>().ok()
}

/// Runs every workspace window's debounced layout save that hasn't fired yet.
/// From the quit hook, which `App::shutdown` runs before it drops the windows.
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

/// Renegotiate every window's decorations to the live flags. The main
/// windows follow OS Decorations; child windows (settings, popouts,
/// editors) follow it only with Child Windows on, and keep the OS chrome
/// otherwise. Called from the Window menu toggle and the settings window's
/// Appearance page.
pub(crate) fn apply_decorations(cx: &mut App) {
    // The macOS bar's OS Decorations row reads the flag too, and its setter
    // has no `App` to rebuild it from.
    native_menu::rebuild(cx);

    // Deferred out of the caller's update: the menu toggle runs inside the
    // very window this renegotiates, and a window can't be updated while it's
    // already on the update stack. The re-entrant update errs and the window
    // silently keeps its old chrome until restart.
    cx.defer(|cx| {
        let workspaces = workspace_handles(cx);

        // Every window rox opens is either a workspace or a child window,
        // so whatever isn't in the registry takes the child mode.
        let main = settings::window_decorations();
        let child = settings::child_window_decorations();
        for handle in cx.windows() {
            if workspaces.contains(&handle) {
                handle
                    .update(cx, |_, window, _| window.request_decorations(main))
                    .ok();
                continue;
            }

            // A child window only hears about a real change. The OS
            // Decorations flip alone leaves them where they are while
            // Child Windows is off, and asking again isn't free on every
            // backend (Wayland re-commits the surface).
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

        // Every window repaints, not just the renegotiated ones: the settings
        // window's Appearance toggle reads the flag live and would show stale
        // otherwise.
        cx.refresh_windows();
    });
}

/// The registered workspace windows' handles, for sweeps that treat them
/// apart from the child windows.
fn workspace_handles(cx: &mut App) -> Vec<AnyWindowHandle> {
    cx.default_global::<WorkspaceWindows>()
        .open
        .iter()
        .map(|w| w.handle)
        .collect()
}

/// Repaint every open window. As an effect, not through each window's
/// handle: the caller is usually mid-update inside one of them, and that
/// window's handle can't be reached until the update ends.
pub(crate) fn refresh_all_windows(cx: &mut App) {
    cx.refresh_windows();
}

/// Push the live resize-border flag at every open window, the decorations
/// apply's twin. A child window with the OS frame up ignores it, so there's
/// no need to pick out the bare ones. A no-op off Windows, where gpui
/// leaves the call unimplemented. Deferred for the same reason: the Window
/// menu runs inside one of the windows this loops over.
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

/// What the last post shader compile said, for the Shader settings page's
/// readout: None is a clean compile (or nothing installed). Shared across
/// windows because they all run the same file; the last one to compile
/// wins, which for one file is the same message.
static POST_SHADER_ERROR: RwLock<Option<String>> = RwLock::new(None);

/// The last post shader compile error, read live by the settings window.
/// The log keeps the unapproved note in English; the readout words it in
/// the user's language.
pub(crate) fn post_shader_error() -> Option<String> {
    let error = POST_SHADER_ERROR.read().unwrap().clone()?;
    if error == UNAPPROVED_POST_SHADER {
        return Some(rox_i18n::t!("shader-unapproved-post").to_string());
    }

    Some(error)
}

/// Put a line in that readout from outside the compile path, which is how
/// the settings page's own failures (an eject that won't write) end up in
/// the same place a broken shader's message does. The next apply clears
/// or overwrites it the way it always did.
pub(crate) fn note_post_shader_error(message: String) {
    *POST_SHADER_ERROR.write().unwrap() = Some(message);
}

/// The screen shader's config as the last apply read it off the file, with
/// a counter that moves every time it does. The settings window's Shader
/// page keeps a copy of the config so it isn't reading five shards per
/// render, and a workspace apply swaps the whole thing from outside that
/// window, which left the picker naming the old look's shader. Watching the
/// counter is an atomic load per render; the config only gets cloned on the
/// frames where it actually moved.
static POST_SHADER_GEN: AtomicU64 = AtomicU64::new(0);
static POST_SHADER_APPLIED: RwLock<Option<PostShaderConfig>> = RwLock::new(None);

pub(crate) fn post_shader_gen() -> u64 {
    POST_SHADER_GEN.load(Ordering::Relaxed)
}

/// The config behind that counter, for a copy that has fallen behind it.
pub(crate) fn post_shader_applied() -> Option<PostShaderConfig> {
    POST_SHADER_APPLIED.read().unwrap().clone()
}

/// The screen shader's routes as the frame loop sees them. Live rather
/// than read from settings per frame for the obvious reason, but also so
/// editing a route never touches the file the shader is compiled from: a
/// settings reapply re-reads and recompiles the WGSL, which is not what a
/// slider drag should cost.
static POST_SHADER_ROUTES: RwLock<Vec<Route>> = RwLock::new(Vec::new());

/// Point the screen shader at a new route list. The settings window calls
/// this as it edits; the per-window apply seeds it from the file.
pub(crate) fn set_post_shader_routes(routes: Vec<Route>) {
    *POST_SHADER_ROUTES.write().unwrap() = routes;
}

/// The hand-set slot values next to the routes above, live for the same
/// reason: a slider drag on the Shader page has to show up on the next
/// frame without buying a settings reload.
static POST_SHADER_MANUAL: RwLock<Vec<(u8, f32)>> = RwLock::new(Vec::new());

/// Point the screen shader at a new hand-set list. Same callers as the
/// routes setter: the settings window as it edits, the apply from the file.
pub(crate) fn set_post_shader_manual(manual: Vec<(u8, f32)>) {
    *POST_SHADER_MANUAL.write().unwrap() = manual;
}

/// The slot names the screen shader's source declares, from its `// @slot
/// n: name` comments. Read where the file is, published here so the
/// settings window's route editor can name slots without opening the file
/// on every render.
static POST_SHADER_LABELS: RwLock<Vec<Option<String>>> = RwLock::new(Vec::new());

pub(crate) fn post_shader_slot_labels() -> Vec<Option<String>> {
    POST_SHADER_LABELS.read().unwrap().clone()
}

/// Whether what's installed says it leaves the window usable, published
/// beside the labels and for the same reason: the settings page has to say
/// what the shader does to the UI without opening a file per render, and in
/// file mode the driver's read is the only place the source is ever in
/// hand. Under search that page rebuilds on every keystroke, so a read here
/// would be a syscall per character typed anywhere in settings.
///
/// Three states, because "nothing is installed" and "a scene is installed"
/// need opposite words on screen: 0 nothing, 1 a scene, 2 an overlay.
static POST_SHADER_COVERAGE: AtomicU8 = AtomicU8::new(0);

/// What the installed screen shader does to the window: None with nothing
/// running, `Some(true)` for a shader that leaves the app usable under it.
pub(crate) fn post_shader_overlay() -> Option<bool> {
    match POST_SHADER_COVERAGE.load(Ordering::Relaxed) {
        0 => None,
        code => Some(code == 2),
    }
}

/// Flip the screen shader everywhere: the menu row and the hotkey. This is
/// the escape hatch for a shader that makes windows unusable, so it binds
/// unscoped, applies immediately, and never prompts in either direction.
pub(crate) fn toggle_post_shader(cx: &mut App) {
    let on = !Settings::load().post_shader.enabled;
    settings::note_post_shader_on(on);
    Settings::update(move |s| s.post_shader.enabled = on);
    apply_post_shader(cx);
}

/// The child windows currently running the shader under the all-windows
/// option, and the program they run: the composed source plus where its
/// images come from, since a child registers the same program the
/// workspace windows do. Workspace windows never appear here; they keep
/// their own [`PostShaderDriver`]s.
#[derive(Default)]
struct ShadedChildren {
    program: Option<(String, panel::shader::ProgramCtx)>,
    windows: Vec<AnyWindowHandle>,
}

impl Global for ShadedChildren {}

/// The shader confirm dialog's window while one is up. The sweeps skip it
/// unconditionally: it's the way back from a bad shader, so it can never
/// be shaded itself.
#[derive(Default)]
struct PostShaderConfirmWindow(Option<AnyWindowHandle>);

impl Global for PostShaderConfirmWindow {}

/// Register (or clear) the confirm dialog's window before any sweep can
/// reach it. Called by the dialog on open and release.
pub(crate) fn note_confirm_window(handle: Option<AnyWindowHandle>, cx: &mut App) {
    cx.default_global::<PostShaderConfirmWindow>().0 = handle;
}

/// Where the capture service lives. Nothing reads it: no panel asks it
/// anything and nothing draws it, it only has to be held somewhere for its
/// player observer to keep firing. App-global rather than a field on
/// [`AppState`] because the byte tee it feeds off is one process-wide
/// switch in the transport, so a second copy would be two services
/// buffering the same stream.
struct CaptureService(#[allow(dead_code)] Entity<Capture>);

impl Global for CaptureService {}

/// Build the capture service over `player`, once per process. A second
/// workspace window brings its own player, and the first one holds the
/// tee, so this leaves the existing service alone.
fn start_capture(player: &Entity<Player>, library: &Entity<Library>, cx: &mut App) {
    if cx.has_global::<CaptureService>() {
        return;
    }

    let capture = cx.new(|cx| Capture::new(player, library, cx));
    cx.set_global(CaptureService(capture));
}

/// The message for a screen shader that arrived inside a look and hasn't
/// been approved yet. Shown in the settings page's readout beside the compile
/// errors, since from where the user sits it's the same question: why is
/// nothing painting?
const UNAPPROVED_POST_SHADER: &str =
    "this shader arrived with a workspace and hasn't been approved on this machine";

/// The WGSL the screen shader actually runs and where it came from,
/// resolved the way a panel surface resolves its own.
///
/// A pool name wins outright: a hit runs the pool's copy, and a miss runs
/// nothing rather than falling through to whatever inline text happens to
/// be beside it. Then the inline source, which is how a shader
/// travels inside a bundle. Then the file the config points at, the way it
/// worked before either of the other two existed.
///
/// The first two go through the approval gate, because a bundle apply is
/// exactly the "somebody else's code" path the gate exists for. The file
/// read doesn't: picking a file is the agreement, and the pick already
/// recorded it.
///
/// The origin comes back with it because a program's images resolve from
/// it: the pool entry's assets in the store, or files beside the source. It's
/// decided here rather than by the drivers so there's one reading of where
/// a shader came from instead of one per surface.
///
/// `Ok(None)` is nothing to run, `Err` a line for the settings page's
/// readout.
pub(crate) fn post_shader_program(
    config: &PostShaderConfig,
) -> Result<Option<(String, panel::shader::ProgramCtx)>, String> {
    use panel::shader::ProgramCtx;

    // Empty text is nothing to run, whichever way in it arrived, and the
    // gate reads it as approved for the same reason.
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
        // Detached: an inline source arrived inside a layout, so there's
        // nothing on this machine holding the images it might declare.
        return Ok(gated(config.source.clone())?.map(|s| (s, ProgramCtx::detached())));
    }
    let Some(path) = config.path.as_ref() else {
        return Ok(None);
    };
    std::fs::read_to_string(path)
        .map(|source| Some((source, ProgramCtx::file(path))))
        .map_err(|e| format!("reading {}: {e}", path.display()))
}

/// Just the text, for the callers comparing one config's shader against
/// another's rather than compiling it.
pub(crate) fn post_shader_source(config: &PostShaderConfig) -> Result<Option<String>, String> {
    Ok(post_shader_program(config)?.map(|(source, _)| source))
}

/// The backdrop shader's last compile message, for the settings page's
/// readout: the surface notes errors against the workspace view that
/// painted it, which a settings window has no way to name, so the paint
/// publishes here as well. None is a clean compile or nothing running.
static BACKDROP_SHADER_ERROR: LazyLock<RwLock<Option<String>>> =
    LazyLock::new(|| RwLock::new(None));

/// What the backdrop shader last said, for the Backdrop section's banner.
pub(crate) fn backdrop_shader_error() -> Option<String> {
    BACKDROP_SHADER_ERROR.read().unwrap().clone()
}

/// Put a message on that readout from outside the paint, for the page's
/// own failures: a file that won't read, an eject that can't be written.
pub(crate) fn note_backdrop_shader_error(message: String) {
    *BACKDROP_SHADER_ERROR.write().unwrap() = Some(message);
}

/// Repaint every window, for edits that go into state the backdrop layers
/// read at render time: the Backdrop section writes its config through
/// here so the shader follows the knobs live, child windows included.
pub(crate) fn refresh_backdrop(cx: &mut App) {
    cx.refresh_windows();
}

/// The look's backdrop shader to edit. Absent reads as default with All
/// Windows on; a look that leaves its children bare turns it off explicitly.
pub(crate) fn backdrop_shader_config() -> PostShaderConfig {
    settings::backdrop_shader().unwrap_or_else(|| PostShaderConfig {
        all_windows: true,
        ..Default::default()
    })
}

/// Into the cache, the bundle and every window at once. No confirm: the
/// panels paint over the backdrop, so it can never bury its own switch. A
/// config cleared back to nothing collapses to None, so exports carry no
/// empty block.
pub(crate) fn write_backdrop_shader(config: PostShaderConfig, cx: &mut App) {
    let config = (config.configured() || !config.routes.is_empty() || !config.manual.is_empty())
        .then_some(config);
    settings::note_backdrop_shader(config.clone());
    Settings::update(move |s| s.look.bundle.backdrop_shader = config);
    refresh_backdrop(cx);
}

/// Hand the backdrop layer its shade, once at startup. The layer is in
/// rox-services, under the shader machinery, so it calls back up through
/// this hook; which windows get the shade is decided here, since the
/// service can't tell a workspace from a settings window.
pub(crate) fn install_backdrop_shade() {
    rox_services::backdrop::set_shade(|window, cx| {
        // The Milkdrop visual goes first, straight over the art wash, then a
        // renderer's picture, so a backdrop shader painted after both reads
        // the composite the way it reads the bare wash.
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
    // The layer's gate goes on in the same install: whether a child window
    // paints the cover backdrop at all is the Transparency section's All
    // Windows switch, and the workspaces always do.
    rox_services::backdrop::set_gate(backdrop_allowed);
}

/// Whether a window paints the backdrop at all: the Transparency section's
/// All Windows switch, with the workspaces always in.
///
/// The service takes this as its gate, and the Milkdrop visual reads it
/// directly. The service keeps the hook in a static with no way back out,
/// and duplicating the rule as a second predicate is how the two would
/// drift apart.
fn backdrop_allowed(window: &Window, cx: &App) -> bool {
    rox_design::palette::backdrop_all_windows() || workspace_window(window, cx)
}

/// Whether the workspace in `window` is on its mini layout. A child window
/// answers for the front workspace, the one the mini command swaps.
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

/// The Transparency section's All Windows switch, into the palette's live
/// copy and the bundle at once.
pub(crate) fn set_backdrop_all_windows(on: bool, cx: &mut App) {
    rox_design::palette::set_backdrop_all_windows(on, cx);
    Settings::update(move |s| s.look.bundle.appearance.backdrop_all_windows = on);
    // The palette repaints by handle, which misses a window mid-update.
    cx.refresh_windows();
}

/// Whether this window is one of the open workspaces, which always get
/// the backdrop shade; everything else is a child gated on All Windows.
fn workspace_window(window: &Window, cx: &App) -> bool {
    let id = window.window_handle().window_id();
    cx.try_global::<WorkspaceWindows>()
        .is_some_and(|windows| windows.open.iter().any(|w| w.handle.window_id() == id))
}

/// The render side of the look's backdrop shader: the config off the cache,
/// built as a panel surface so registration, approval, routes, and frame
/// pacing all come free. Built per render like any panel's; None is a bare
/// backdrop, a disabled config, or a source the machine hasn't approved.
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

/// The element that paints it: a window-filling canvas slotted between the
/// backdrop layer and everything else, so the screen the pass reads is the
/// art wash alone and every panel drawn after it goes over the result
/// untouched.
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
                        // The surface files its compile message under this
                        // window's view; copy it where the settings page
                        // can read it without knowing the view.
                        *BACKDROP_SHADER_ERROR.write().unwrap() =
                            panel::shader::error(window.current_view());
                    },
                )
                .size_full(),
            )
            .into_any_element(),
    )
}

/// The file behind the screen shader, which is the only source hot reload
/// can watch. Set only when [`post_shader_source`] reads the file: a pool
/// entry or an inline source changes through an apply, never behind rox's
/// back, so there's nothing to stat for either of those.
fn post_shader_watch(config: &PostShaderConfig) -> Option<PathBuf> {
    if config.name.is_some() || !config.source.trim().is_empty() {
        return None;
    }
    config.path.clone()
}

/// Reapply the configured post shader everywhere. The Shader settings page's
/// controls, the toggle action, the confirm dialog's revert, and the hot
/// reload all come through here; each workspace window re-reads the file and
/// compiles it fresh, then the child windows follow when the all-windows
/// option is on. Deferred like the decorations apply, so an in-window
/// trigger can't re-enter its own update.
pub(crate) fn apply_post_shader(cx: &mut App) {
    cx.defer(|cx| {
        let config = Settings::load().post_shader;
        settings::note_post_shader_on(config.enabled);
        // Publish what the file said before any window compiles it, so a
        // settings window open over this apply can catch its copies up.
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
        // The child pass: cache the program and shade every eligible window,
        // or strip the ones shaded before. Resolved through the same order
        // the workspace windows use, so a child never runs something the
        // workspace isn't running. Errors fall through as None here; the
        // workspace pass above already surfaced them.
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
        // Repaint everything so the settings window's error readout and the
        // shaded windows come up in the same frame.
        cx.refresh_windows();
    });
}

/// The settings window's mini pin: the same record the pin button writes,
/// so the next switch to the mini restores it. A window on the mini right
/// now takes it live.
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

/// Shade every eligible window that isn't running the source yet: child
/// windows opened after the apply join through the workspace's periodic
/// sweep. Workspace windows keep their own drivers, and the confirm
/// dialog is always skipped.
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
    // A child has no player to fill a `@cover` binding, so it borrows the
    // primary workspace's art, off the same window whose frame loop pushes
    // the children their signals.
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
                // Whole program, so a child runs the same chain and the
                // same images the workspace windows do. A failure here is
                // silent: the workspace pass compiled the same text and
                // already put the message in the readout.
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

/// Push this frame's signal values into every shaded child window and keep
/// their frames coming. Child windows have no driver of their own; the
/// primary workspace's frame loop calls this through a defer, since a
/// window can't update its siblings mid-render. The wake is a notify on
/// the child's root view, the same wake `request_animation_frame` uses:
/// it schedules a draw where everything but the root reuses its prepaint
/// cache. A `refresh` here instead sets the window-wide refreshing flag,
/// which rebuilds every view in the child uncached, and at frame cadence
/// across a few open windows that saturated the main thread and stalled
/// the shader clock everywhere. Each push notifies again, so the cadence
/// comes from the workspace loop.
fn push_child_signals(signals: [f32; 16], meta: [f32; 8], cx: &mut App) {
    let shaded = cx.default_global::<ShadedChildren>().windows.clone();
    for handle in shaded {
        let alive = handle
            .update(cx, |root, window, cx| {
                // Everything in meta is the workspace's except the cursor,
                // which is per window: the pointer in a popped-out panel
                // never moves the workspace's, so a child running the same
                // shader would fade out with the hand right on it.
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

/// The idle half of [`push_child_signals`]: move each shaded child's mouse
/// and keep its frames coming without pushing signals, so a paused lamp
/// tracks the cursor there too while the clocks stay parked.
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

/// This frame's slot values for the screen shader, the app-wide twin of a
/// panel surface's own resolve.
///
/// Two ways in, and which one runs is decided by whether anything has been
/// routed. With routes, they resolve into slots exactly like a panel's do.
/// With none, the pool fills the slots in its own order. That's the
/// behaviour from before the routes existed, kept because a setup tuned
/// against it would otherwise go dark on upgrade. The first route someone
/// adds takes over the whole feed, which is the only reading that doesn't
/// have two things writing the same slot.
fn post_shader_signals(hub: &SignalHub) -> [f32; panel::shader::SLOTS] {
    // Hand-set values go down first and whatever fills a slot writes over
    // them, which is exactly the panel rule: a route wins while it's
    // there, the hand-set value comes back when it goes. The legacy pool
    // feed steps around hand-set slots for the same reason a route list
    // doesn't: both are somebody explicitly claiming the slot.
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

/// The per-window side of the post shader (the Shader settings page's Screen
/// Shader section): which file this window runs and its stamp, for the
/// render loop's hot reload.
struct PostShaderDriver {
    /// The file the shader was read from, None when it came from the pool
    /// or from a bundle's inline copy. Those have nothing to watch, but the
    /// driver still exists for them: it's also what pushes the shader its
    /// signals and keeps the frames coming.
    path: Option<PathBuf>,
    /// The file's stamp when it was last read, [`settings::file_stamp`]'s
    /// size and mtime. A change re-reads; None (unreadable) counts as a
    /// change too, so a file swapped back into place reloads.
    stamp: Option<(u64, i64)>,
    /// The last stat, so the hot-reload check costs one syscall a second
    /// rather than one per frame.
    checked: Instant,
    /// Whether a compiled shader is actually installed on the window. A
    /// compile error leaves the last good shader running, so this stays
    /// true through a broken edit and false only until the first success.
    active: bool,
    /// Whether the hub was live on the last look, so the frame after the
    /// music stops pushes one final update instead of freezing the
    /// uniforms mid-song. Starts true: the first update after an apply
    /// delivers signals and meta once even into a silent app.
    was_live: bool,
    /// The meta floats the last push sent. A parked hub still pushes
    /// when these move, so a theme swap or an easing art tint gets to the
    /// pass while the music is paused instead of waiting for it.
    meta: [f32; 8],
    /// The config's idle switch, held here so the frame loop doesn't read
    /// the settings file per frame. Frames keep coming while the audio is
    /// silent; the uniforms don't move, so only per-draw state (the mouse)
    /// follows along.
    run_when_idle: bool,
    /// Whether the program binds `@cover`, so the frame loop only watches
    /// the cover feed for a shader that asked for the art.
    uses_cover: bool,
    /// Whether the program reads the pointer, so only a shader that does
    /// keeps frames coming while cursor presence eases off.
    reads_cursor: bool,
    /// The cover feed's revision the program registered with. The panel
    /// surfaces re-key per frame and follow the track by themselves; this
    /// pass registers on apply, so a moved rev re-applies it.
    cover: u64,
}

/// Tear down a workspace window's app-level state: persist its layout, drop
/// its player's art tint, forget the window, and quit once the last one
/// goes. The OS close runs this from `on_window_should_close`; the Window
/// Controls close button runs it too before removing the window, since a
/// programmatic `remove_window` never fires the OS hook. `workspace` is None
/// only when the entity has already gone.
///
/// With quit-to-tray on and a way back in resident (the tray icon, the dock
/// on macOS), the last close hands the state to [`tray::hold`] instead of
/// quitting: playback keeps going and the tray's Open adopts the same state
/// into a fresh window. The art tint stays too, so the reopened window comes
/// back themed without waiting for a track change.
pub(crate) fn close_workspace_window(
    workspace: Option<Entity<Workspace>>,
    window: &mut Window,
    cx: &mut App,
) {
    let handle = window.window_handle();
    let open = cx.default_global::<WorkspaceWindows>();
    open.open.retain(|w| w.handle != handle);
    let last = open.open.is_empty();
    let stay = last && settings::quit_to_tray() && tray::resident(cx) && workspace.is_some();
    let mut media = None;
    if let Some(ws) = workspace {
        let player = ws.read(cx).state.player.entity_id();
        let state = stay.then(|| ws.read(cx).state.clone());
        ws.update(cx, |this, cx| {
            this.persist(window, cx);
            // Take the OS media service off the window before a survivor
            // re-registers it; the D-Bus name is per-process, so both can't
            // hold it at once.
            media = this.take_media();
        });
        match state {
            // Going to the tray keeps the service running where the platform
            // allows one with no window behind it, so the media keys still
            // work while the app is only an icon. Windows' SMTC is bound to
            // the window handle it registered against, so there it goes down
            // with the window and the reopen registers a fresh one.
            Some(state) => tray::hold(
                state,
                media.take().filter(|_| !cfg!(target_os = "windows")),
                cx,
            ),
            // A shared pop-out re-seeds on its next track change, so a
            // stale entry never lingers.
            None => palette::forget(player, cx),
        }
    }
    // After the persist above, which reads where KWin last had the window.
    placement::forget(window, cx);
    // Whatever the tray didn't take ends here, which frees the per-process
    // name before the hand-off below claims it again.
    let had_media = media.take().is_some();
    // The window that owned the media service just closed with others still
    // open; hand the service to a survivor so the media keys keep working.
    // Each window's service is bound to its own player, so the survivor
    // registers anew rather than inheriting this one.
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
    // Closing the last workspace window quits; without this, a settings or
    // popout window left open keeps the app running with the menubar (and
    // New Window) gone.
    if last && !stay {
        cx.quit();
    }
}

/// Close the focused window for the Cmd/Ctrl+W chord. A child window
/// (settings, stats, about, a popped-out panel) just closes, as does any
/// workspace window with others still open. The chord is a soft close, never
/// a quit: on the last workspace window it only acts when tray mode can catch
/// the app, so Cmd+W sends it to the tray instead of quitting it out from
/// under a reflex. With tray off it's a no-op there: use the menu or Cmd+Q.
fn close_active_window(cx: &mut App) {
    let Some(handle) = cx.active_window() else {
        return;
    };
    // Defer out of key dispatch: the action fires while this window is mid
    // update (taken out of the slot), so updating it again from here is
    // refused. Running a tick later, once the slot is back, lets it through.
    cx.defer(move |cx| {
        let _ = handle.update(cx, |_, window, cx| {
            if is_workspace_window(window, cx) {
                let last = cx.default_global::<WorkspaceWindows>().open.len() <= 1;
                let would_quit = last && !(settings::quit_to_tray() && tray::resident(cx));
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

/// Route OS-handed files into a workspace's player: the command line at
/// launch, and the files a second launch forwards through the single-instance
/// guard. Play replaces what's loaded, enqueue appends to the up-next queue.
pub(crate) fn play_launch_paths(
    state: &AppState,
    mode: rox_library::open_files::LaunchMode,
    paths: Vec<PathBuf>,
    cx: &mut App,
) {
    if paths.is_empty() {
        return;
    }
    // Files handed over by the OS are whole files: nothing out there names a
    // subsong, so they queue as plain tracks.
    let keys: Vec<TrackKey> = paths.into_iter().map(TrackKey::from).collect();
    state.player.update(cx, |player, cx| match mode {
        rox_library::open_files::LaunchMode::Play => player.play(keys, cx),
        rox_library::open_files::LaunchMode::Enqueue => player.enqueue(keys, cx),
    });
}

/// Filter dropped paths to decodable audio and read them as whole files.
/// A drop off the desktop names files, never subsongs; a drag out of the
/// library brings its own keys and never comes through here.
fn loose_keys(paths: Vec<PathBuf>) -> Vec<TrackKey> {
    rox_library::open_files::resolve_audio_paths(paths)
        .into_iter()
        .map(TrackKey::from)
        .collect()
}

/// Whether the caller already told the user a screen shader was coming.
/// The apply confirms name the shader and the hotkey that turns it off, so
/// the keep-or-revert window after the fact would be the same warning
/// twice. The welcome window's tiles apply straight off a click with
/// nothing in between, so there that window is the only thing that says the
/// look brought one, and it's also the way back out of a look whose menubar
/// is hidden.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShaderNotice {
    /// A confirm already read the shader out. Apply it and say nothing.
    Told,
    /// Nothing did. Open the keep-or-revert window over the fresh look.
    Ask,
}

/// Which of the apply confirm's two yeses ran, for a look that brings
/// shaders. Every apply of such a look asks, not just the first one: what a
/// shader does to a look is a matter of taste, and taste is allowed to change
/// between two applies of the same workspace.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ApplyShaders {
    /// Wear what the look brought, agreeing to any of it this machine hasn't
    /// met before.
    Wear,
    /// Apply the look bare: no overlay, no panel with a shader on it. The
    /// shader pool still travels, so anything the bundle named is a picker
    /// click away.
    Skip,
}

/// Apply a named workspace to the frontmost workspace window from app
/// level, the same path the settings window's Apply takes. The welcome
/// window's quick-start tiles come through here: they're in their own OS
/// window, with no workspace of their own to call into.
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

/// [`Workspace::reload_live_look`] on the frontmost workspace window, the
/// one a whole-look apply from app level lands on.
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

/// Whether `window` is one of the tracked workspace windows, told apart
/// from settings, popouts, and editors. The Window Controls close button
/// only runs the workspace teardown for these.
pub(crate) fn is_workspace_window(window: &Window, cx: &mut App) -> bool {
    let handle = window.window_handle();
    cx.default_global::<WorkspaceWindows>()
        .open
        .iter()
        .any(|w| w.handle == handle)
}

/// The workspace hosting `window`, when it's a workspace window (not a
/// popout, settings, or editor). The queue widget uses it to reach the
/// workspace and open the queue modal there.
pub(crate) fn workspace_for_window(window: &Window, cx: &App) -> Option<WeakEntity<Workspace>> {
    let handle = window.window_handle();
    let entry = cx
        .try_global::<WorkspaceWindows>()?
        .open
        .iter()
        .find(|w| w.handle == handle)?;
    Some(typed_workspace(&entry.workspace)?.downgrade())
}

/// Append the "Add Panel" flyout to a panel's dropdown as its own section:
/// the whole catalog as a submenu, every group (Application, Arrangement,
/// Controls, Catalogue, Details, Visualizers) as its own nested flyout. A
/// pick
/// opens the panel as a new tab of `tab_panel`, that very group, skipping
/// the placement rules the menubar routes follow. Built as a real submenu
/// the way [`rox_panel_api::query::shared_query::search_flyout`] builds its
/// Search flyout (a hand-built menu entity behind a submenu item), so it
/// works from every host of the panel menu, the content context menus
/// included. Leads with a divider so it reads as its own band rather than
/// the tail of whatever content section is above it; the separator is a
/// no-op when Add Panel would be the menu's first item. A popped-out panel
/// (no group) or a window with no workspace behind it gets nothing.
pub(crate) fn add_panel_submenu(
    menu: PopupMenu,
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
        // The saved panels lead: a preset is a panel you already decided on,
        // so it goes above the catalog it was built out of.
        let tabs_for_preset = tabs.clone();
        menu = panel_presets::pick_submenu(
            menu,
            dock.clone(),
            false,
            window,
            cx,
            move |panel, window, cx| {
                if let Some(tabs) = tabs_for_preset.upgrade() {
                    tabs.update(cx, |tabs, cx| tabs.add_panel(panel, window, cx));
                }
            },
        );
        let tabs_for_plugin = tabs.clone();
        let add_plugin_panel = move |panel, window: &mut Window, cx: &mut App| {
            if let Some(tabs) = tabs_for_plugin.upgrade() {
                tabs.update(cx, |tabs, cx| tabs.add_panel(panel, window, cx));
            }
        };
        for section in catalog::sections() {
            match section.group {
                None => {
                    for def in section.panels {
                        menu = add_panel_item(menu, def, workspace.clone(), tabs.clone());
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
                                menu = add_panel_item(menu, def, workspace.clone(), tabs.clone());
                            }
                            menu
                        },
                    );
                }
            }
        }
        panel_presets::plugins_submenu(menu, dock.clone(), false, window, cx, add_plugin_panel)
    });
    menu.separator().item(
        gpui_component::menu::PopupMenuItem::submenu(
            rox_i18n::t!("workspace-context-add-panel"),
            submenu,
        )
        .icon(Icon::default().path(icons::PLUS)),
    )
}

/// A pick or reset in a panel settings window's Presets row: rebuild `old`
/// from the apply's state in its own slot and hand the new panel back
/// through `rebuilt`. The swap runs in the workspace window hosting the
/// slot, found by its shared tab hosts.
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

    // Deferred: the pick arrives inside the settings window's own update.
    cx.defer(move |cx| {
        let _ = handle.update(cx, |_, window, cx| {
            let Some(workspace) = typed_workspace(&workspace) else {
                return;
            };
            let dock = workspace.read(cx).dock.downgrade();
            let Some(new) = panel_presets::build(&preset, dock, window, cx) else {
                return;
            };

            let swapped = match &tab_slot {
                // Insert before remove: a group emptied even for a moment takes
                // itself out of its stack.
                Some((tabs, ix)) => tabs.update(cx, |tabs, cx| {
                    tabs.insert_panel_at(new.clone(), *ix, window, cx);
                    let old = tabs
                        .panels()
                        .iter()
                        .find(|hosted| hosted.view().entity_id() == old_id)
                        .cloned();
                    match old {
                        Some(old) => {
                            tabs.remove_panel(old, window, cx);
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

            // Named after the panel's own dump of the fresh state, not the
            // preset's JSON: a panel folds and normalizes what it loads, so the
            // two differ even when nothing was touched.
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

/// One Add Panel row: build the def's panel against the workspace's state
/// and add it as a tab of the clicked group.
fn add_panel_item(
    menu: PopupMenu,
    def: &'static PanelDef,
    workspace: WeakEntity<Workspace>,
    tabs: WeakEntity<TabPanel>,
) -> PopupMenu {
    // A panel the signal pool can drive trails the glyph, which a plain
    // item has no room for, so those rows render their own line.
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
                let (Some(ws), Some(tabs)) = (workspace.upgrade(), tabs.upgrade()) else {
                    return;
                };
                let state = ws.read(cx).state.clone();
                let panel = (def.build)(&state, workspace.clone(), window, cx);
                tabs.update(cx, |tabs, cx| tabs.add_panel(panel, window, cx));
            }),
    )
}

/// Versions the layout dump in settings. Bump on incompatible panel or
/// schema changes; a dump from another version is ignored and the default
/// layout builds instead.
pub(crate) const LAYOUT_VERSION: usize = 1;

/// Layout events fire for every step of a drag or resize, so a save waits
/// out this much quiet first. The close hook catches whatever a pending
/// debounce still holds.
const SAVE_DEBOUNCE: Duration = Duration::from_millis(500);

/// The transport row's starting height, just enough for the controls plus
/// their status line. The row is a regular split in the one layout tree,
/// so it resizes and collapses like everything else.
const TRANSPORT_ROW_H: f32 = 120.0;

/// The search bar's starting height: the 30px tab strip plus its one input
/// row. It joins as a thin strip, not a tall tile, so it opens near its
/// minimum instead of taking a center panel's share.
const SEARCH_BAR_H: f32 = 52.0;

/// How far a library drag travels before the audio drop zones appear, in
/// row-scaled px: about one row, so the pointer has to leave the row it
/// grabbed. Under that, a slip that let go shows nothing and does nothing.
const DROP_REVEAL_DISTANCE: f32 = 24.0;

/// The drop zone strip's height along the bottom of the window, row-scaled.
const DROP_ZONE_HEIGHT: f32 = 96.0;

/// The reveal gate of an audio drag in flight: where the pointer was when
/// the workspace first saw the drag, and whether it has since travelled far
/// enough for the zones. One-way: once revealed they stay for the drag, so
/// drifting back toward the origin can't hide them mid-gesture.
struct DropReveal {
    origin: Point<Pixels>,
    revealed: bool,
}

// The three playback actions panels bind against are in rox-panel-api, so
// a panel's transport button and this window's keymap name the same type.
// Registration and the handlers stay here.
use rox_panel_api::actions::{SeekBackward, SeekForward, TogglePlayback};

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
        CloseWindow,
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

/// The app-level action handlers, above every window; call once at
/// startup. The chords that reach them are the keymap module's, built
/// from the settings file rather than written out here.
pub fn init(cx: &mut App) {
    // Fallback for windows without a workspace in the focus path (popped-out
    // panels); workspace windows persist their layout first via their own
    // handler, which stops the action before it gets here.
    cx.on_action(|_: &Quit, cx| cx.quit());
    // This fallback, the tray's Quit and the updater's relaunch quit without
    // a workspace window's persist, and a debounced save still waiting would
    // go with the process.
    cx.on_app_quit(|cx| {
        flush_pending_layouts(cx);
        async {}
    })
    .detach();
    cx.on_action(|_: &CloseWindow, cx| close_active_window(cx));
    // Every native-menu row that isn't one of the bound actions below comes
    // through here. Nothing binds or handles MenuCommand in a window, so the
    // global is the only stop.
    cx.on_action(|command: &MenuCommand, cx| run_menu_command(&command.command, cx));
    // The bound actions the native menu emits directly, so it can draw their
    // shortcut. A workspace window handles them itself and stops the action
    // during the bubble; these catch the case where a child window (settings,
    // stats, a popped-out panel) is key, which would otherwise swallow the
    // pick, and route it to the front workspace like every other row.
    cx.on_action(|_: &TogglePlayback, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state
                .player
                .update(cx, |player, _| player.toggle_pause());
        });
    });
    // The seven below are bound Global but were only ever handled on the
    // workspace root's own div, so a Controls button in a popped-out panel
    // window dispatched into nothing: that window has no workspace in its
    // focus path. Each gets the fallback its neighbours already have. No
    // double fire when a workspace window is focused: gpui clears
    // `propagate_event` before every bubble-phase element listener and only
    // reaches the global listeners if the element path left it set
    // (`vendor/gpui/src/window.rs`, `dispatch_action_on_node`), and
    // `App::on_action` registers Bubble-only.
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
    // The Library menu's operations. All routed through the front
    // workspace: the five passes raise a prompt that has to land over a
    // workspace window, and the rescan and the duplicate finder read that
    // window's shared state.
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
    // The zoom chords are app-wide, so they hang off global handlers rather
    // than any one window's view: whichever window has focus dispatches, and
    // the size setter repaints them all.
    cx.on_action(|_: &IncreaseFontSize, cx| nudge_font_size(1.0, cx));
    cx.on_action(|_: &DecreaseFontSize, cx| nudge_font_size(-1.0, cx));
    cx.on_action(|_: &ResetFontSize, cx| set_font_size(palette::FONT_SIZE_DEFAULT, cx));
    // The shader flip is app-wide like the zoom chords: whichever window
    // has focus dispatches, and the apply covers them all.
    cx.on_action(|_: &TogglePostShader, cx| toggle_post_shader(cx));
    // The rest of the menu's windows and transport rows, bound so they
    // answer a chord as well as a click. Each runs what its menu row runs,
    // routed through the front workspace where it needs one, so a child
    // window being key doesn't swallow the chord.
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
            ws.state.player.update(cx, |player, _| player.prev());
        });
    });
    cx.on_action(|_: &StopPlayback, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.player.update(cx, |player, cx| player.stop(cx));
        });
    });
    // One chord for the whole A-B cycle: mark, mark, clear. The player
    // holds where the cycle is, so the chord doesn't need to know. A
    // station has no position to mark, so the cycle doesn't start there;
    // AbClear stays open, since dropping a section is never the thing
    // that needs a position.
    cx.on_action(|_: &AbRepeat, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            if !rox_panel_api::position_bound::allowed(&ws.state, cx) {
                return;
            }

            ws.state.player.update(cx, |player, cx| player.ab_mark(cx));
        });
    });
    // A bookmark at the playing position: M drops one silently, Shift+M
    // asks for a name first, with the position taken at the press.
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
    // Step the playing track between its bookmarks.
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
    // The same three commands over this listen's cues. A cue takes no
    // name and no prompt, because the whole point of one is that dropping
    // it costs a single press and forgetting about it costs nothing.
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
    // The fourth, which the strip's own menu has no room for: a track can
    // collect a dozen marks in a listen and taking them off one right click
    // at a time is the kind of chore nobody does.
    cx.on_action(|_: &CueClear, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            rox_panel_api::cue_ui::clear(&ws.state, cx);
        });
    });
    // The plain draw, the transport panel's dice button without its per-panel
    // pick: a chord has no config to read a Similar mode off, and a random
    // track is what the button does everywhere it hasn't been told otherwise.
    cx.on_action(|_: &PlayRandom, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            let library = ws.state.library.clone();
            ws.state
                .player
                .update(cx, |player, cx| player.play_random(&library, cx));
        });
    });
    // The transport's remaining switches, the ones the panel's buttons flip.
    // Each is the player's own toggle, so a chord and a click agree.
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

    // Continuation's own switch, stop-after's neighbour on the strip: off, or
    // back on in whatever strategy it was last using.
    cx.on_action(|_: &ToggleContinuation, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state
                .player
                .update(cx, |player, cx| player.toggle_continuation(cx));
        });
    });

    // Cancel a running sleep timer. Only the Off row of that menu is here:
    // the other four carry a length, and a command has nowhere to put one.
    cx.on_action(|_: &SleepOff, cx| run_menu_action(MenuAction::Sleep(SleepPick::Off), cx));

    // Empty the up-next queue, the queue panel's own clear. The playing track
    // and the context around it stay; only the hand-picked entries go.
    cx.on_action(|_: &ClearQueue, cx| {
        with_front_workspace(cx, |ws, _, cx| ws.state.player.read(cx).clear_queue());
    });

    // The way out of an A-B section without stepping the cycle round to its
    // third press.
    cx.on_action(|_: &AbClear, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.player.update(cx, |player, cx| player.ab_clear(cx));
        });
    });

    // The draw button's other half. Gated where the button's hold menu is
    // gated: with nothing described there are no vectors to draw by. The
    // button falls back to a random pull there, which a command named Play
    // Similar has no business doing, so this one stays put instead.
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

    // Step the order shuffle sorts by. Similar sits the round out while it
    // has nothing to sort by, the way the shuffle button's menu leaves it
    // off: the player would read it as Random and the step would look stuck.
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

    // The crossfade pair, the transport button's press and the switch behind
    // its hold: off and back on at its last length, and whether the fade
    // takes album-contiguous boundaries too.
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

    // Step the levelling rule the engine reads (ADR 19), in the order the
    // Audio page lists it.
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

    // Claim the device for rox alone, or give it back. The running session
    // rebuilds against the other backend either way, so this is a heavier
    // press than it looks.
    cx.on_action(|_: &ToggleExclusiveOutput, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.player.update(cx, |player, cx| {
                let on = !player.exclusive_output();
                player.set_exclusive_output(on, cx);
            });
        });
    });

    // The equalizer's two buttons. App-wide like the theme flip, since the
    // bands are one set for the whole app rather than a window's.
    cx.on_action(|_: &ToggleEq, cx| {
        rox_services::player::set_eq_enabled(!rox_services::player::eq_enabled(), cx);
    });

    cx.on_action(|_: &FlattenEq, cx| rox_services::player::flatten_eq(cx));

    // The transport strip's heart, on the playing track. Nothing playing, or
    // a file the library doesn't hold, has nothing to mark.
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

    // F2: the last pick in any panel, so it works from whichever list the
    // track was chosen in. A multi-pick retitles its first track only.
    cx.on_action(|_: &RenameTrack, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            let Some(&id) = ws.state.selection.read(cx).tracks().first() else {
                return;
            };

            crate::tags::title::open(ws.state.clone(), id, cx);
        });
    });

    // The last pick in any panel, like the rename, and only ever as far as
    // the confirm.
    cx.on_action(|_: &TrashSelection, cx| {
        with_front_workspace(cx, |ws, window, cx| {
            let ids = ws.state.selection.read(cx).tracks().to_vec();
            ws.confirm_trash(ws.state.clone(), ids, window, cx);
        });
    });

    // Stop a running scan at the next file. What it already indexed stays,
    // and the projection reload still follows.
    cx.on_action(|_: &AbortScan, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state
                .library
                .update(cx, |library, cx| library.abort_scan(cx));
        });
    });
    cx.on_action(|_: &VolumeUp, cx| nudge_volume(VOLUME_STEP, cx));
    cx.on_action(|_: &VolumeDown, cx| nudge_volume(-VOLUME_STEP, cx));
    // The menu rows that had no chord: each runs exactly what its row runs,
    // through the same dispatcher, so the menu and the keymap can't drift.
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
    // The theme flip, the theme toggle panel's click as a chord: to the
    // opposite of the side rendering now, so a System pick that resolved
    // dark goes light rather than staying put. App-wide like the zoom
    // chords, since the palette is shared by every window.
    cx.on_action(|_: &ToggleTheme, cx| {
        let next = match palette::mode() {
            palette::Mode::Dark => settings::Theme::Light,
            palette::Mode::Light => settings::Theme::Dark,
        };
        settings::set_theme(next, cx);
        Settings::update(move |s| s.theme = next);
    });
    // The resize lock has no menu row; it's the Workspace page's toggle,
    // so the chord runs the same setter that toggle does.
    cx.on_action(|_: &ToggleResizeLock, cx| {
        let on = !settings::resize_lock();
        settings::set_resize_lock(on, cx);
        Settings::update(move |s| s.resize_lock = on);
    });

    // The seams and the reading names, the resize lock's shape: two settings
    // page switches with no menu row, each running the live flag that
    // repaints every window and the file write that keeps it.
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

    // Settings page switches with no menu row. Each runs what its row runs,
    // then repaints every window, since the strip and the open settings page
    // both draw the flag.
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

    // Swap between the mini layout and the primary. The panels holding this
    // button defer out of their own update because the swap dumps the dock
    // and the dump reads every panel; here the workspace is what's being
    // updated, which is how the menubar's own row calls it.
    cx.on_action(|_: &ToggleMini, cx| {
        with_front_workspace(cx, |ws, window, cx| ws.toggle_mini(window, cx));
    });

    // The two save dialogs, the same name fields the menus' "Save as" rows
    // open.
    cx.on_action(|_: &SaveLayout, cx| {
        with_front_workspace(cx, |ws, window, cx| ws.open_save_dialog(window, cx));
    });

    cx.on_action(|_: &SaveWorkspace, cx| {
        with_front_workspace(cx, |ws, window, cx| {
            ws.open_save_workspace_dialog(window, cx)
        });
    });

    // The three links out to the project. Through their menu rows, so the
    // URLs stay written down in one place.
    cx.on_action(|_: &ReportIssue, cx| run_menu_action(MenuAction::ReportIssue, cx));
    cx.on_action(|_: &OpenDiscussions, cx| run_menu_action(MenuAction::OpenDiscussions, cx));
    cx.on_action(|_: &OpenChat, cx| run_menu_action(MenuAction::OpenChat, cx));
    // Closing the focused panel is the dock's own action, dispatched at the
    // tab group like Panel Settings. It's bound as our type because the
    // dock's is handled by whichever tab panel holds focus, and a chord
    // reaching a window with no dock in the focus path should still find
    // the front workspace's rather than fall through.
    cx.on_action(|_: &ClosePanelAction, cx| {
        with_front_workspace(cx, |_, window, cx| {
            window.dispatch_action(Box::new(rox_dock::ClosePanel), cx);
        });
    });
}

/// How far one volume chord moves the level: 5%, the same step one wheel
/// notch over a transport volume control takes.
const VOLUME_STEP: f32 = 0.05;

/// Step the front workspace's volume by `delta`, within the same 0 to
/// 100% the wheel keeps to. The setter unmutes, so stepping while muted
/// brings the sound back the way the slider would.
fn nudge_volume(delta: f32, cx: &mut App) {
    with_front_workspace(cx, move |ws, _, cx| {
        ws.state.player.update(cx, |player, cx| {
            let volume = (player.volume() + delta).clamp(0.0, 1.0);
            player.set_volume(volume, cx);
        });
    });
}

/// Run a menu row from a chord: the front workspace's dispatcher, the
/// same one a click on the row reaches.
fn run_menu_action(action: MenuAction, cx: &mut App) {
    with_front_workspace(cx, move |ws, window, cx| ws.run(action, window, cx));
}

/// Nudge the app font size by `delta` px from where it stands.
fn nudge_font_size(delta: f32, cx: &mut App) {
    set_font_size(palette::app_font_size() + delta, cx);
}

/// Set the app font size and persist it. The live setter clamps to the
/// palette's range and repaints every window; the settings write keeps the
/// new size across launches, the same pair the settings slider drives. A
/// user-level readability choice, so it's stored on `Settings` directly and
/// persists across workspace switches, like the theme pick.
fn set_font_size(size: f32, cx: &mut App) {
    let size = size.clamp(palette::FONT_SIZE_MIN, palette::FONT_SIZE_MAX);
    palette::set_app_font_size(size, cx);
    Settings::update(move |s| s.app_font_size = size);
    // The palette's own repaint goes through each window's handle, which
    // can't reach the window dispatching this action mid-update.
    cx.refresh_windows();
}

/// Teach the dock's registry to rebuild every panel type from a layout
/// dump. Registered per workspace so the builders capture that workspace's
/// entities; the restore runs synchronously right after, before another
/// workspace can re-register. The workspace handle is for the panels that
/// drive it back: the window controls' mini toggle and the menu panel.
fn register_panels(state: &AppState, workspace: WeakEntity<Workspace>, cx: &mut App) {
    let s = state.clone();
    register_panel(cx, "library", move |_, _, info, window, cx| {
        let config: LibraryConfig = panel::config_from_info(info);
        Box::new(cx.new(|cx| LibraryPanel::new(s.clone(), config, window, cx)))
    });
    // A panel whose config is stored in the layout dump.
    macro_rules! configured {
        ($name:literal, $panel:ty) => {{
            let s = state.clone();
            register_panel(cx, $name, move |_, _, info, _, cx| {
                let config = panel::config_from_info(info);
                Box::new(cx.new(|cx| <$panel>::new(s.clone(), config, cx)))
            });
        }};
    }
    // The same, but the constructor takes a window: a searching panel spins up
    // its search box's input state at build, like the library's and grid's.
    macro_rules! configured_windowed {
        ($name:literal, $panel:ty) => {{
            let s = state.clone();
            register_panel(cx, $name, move |_, _, info, window, cx| {
                let config = panel::config_from_info(info);
                Box::new(cx.new(|cx| <$panel>::new(s.clone(), config, window, cx)))
            });
        }};
    }
    // Filter takes a window at build so its quick-search box can spin up
    // an input state, like the library panel's search.
    let s = state.clone();
    register_panel(cx, "filter", move |_, _, info, window, cx| {
        let config: FilterConfig = panel::config_from_info(info);
        Box::new(cx.new(|cx| FilterPanel::new(s.clone(), config, window, cx)))
    });
    // The folder tree takes a window at build to match its constructor,
    // like the filter's.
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
    // The stations panel builds its add-row inputs, so it takes a window.
    configured_windowed!("stations", StationsPanel);
    configured_windowed!("source browser", SourceBrowserPanel);
    configured_windowed!("queue", QueuePanel);
    configured!("queue widget", QueueWidgetPanel);
    configured!("custom controls", ControlsPanel);
    configured!("eq widget", EqWidgetPanel);
    configured!("stats widget", StatsWidgetPanel);
    configured!("health widget", HealthWidgetPanel);
    // The retired standalone rating and favourite panels: their names
    // restore as track info cards holding the one piece, so a layout
    // saved with them keeps its stars and heart. The chrome (caps, theme,
    // locks) reads straight across, both configs flatten the same shape;
    // the next save writes the card, and the migration is done. [compat]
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
    // The composition hosts rebuild their children through this same
    // registry, and take the workspace handle so their slot menus can
    // build replacements from the catalog.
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
    // "depth" was this panel's old name; keep the alias so layouts saved
    // before the rename still rebuild it.
    composite!("depth", OverlayPanel);
    composite!("slide", SlidePanel);
    // A canvas keeps its children inside its config as grids, each its own
    // dock, so there are no slots to restore. It takes the window to build
    // them.
    let s = state.clone();
    let ws = workspace.clone();
    register_panel(cx, "canvas", move |_, _, info, window, cx| {
        let config = panel::config_from_info(info);
        Box::new(cx.new(|cx| CanvasPanel::restore(s.clone(), ws.clone(), config, window, cx)))
    });
    // The grid takes the window like the library: its search box builds
    // an input state.
    let s = state.clone();
    register_panel(cx, "album grid", move |_, _, info, window, cx| {
        let config: GridConfig = panel::config_from_info(info);
        Box::new(cx.new(|cx| GridPanel::new(s.clone(), config, window, cx)))
    });
    // The artist wall has a search box too, so it takes the window like
    // the album grid.
    let s = state.clone();
    register_panel(cx, "artist grid", move |_, _, info, window, cx| {
        let config: ArtistGridConfig = panel::config_from_info(info);
        Box::new(cx.new(|cx| ArtistGridPanel::new(s.clone(), config, window, cx)))
    });
    // The genre wall, the artist grid's sibling over the "; " lists.
    let s = state.clone();
    register_panel(cx, "genre grid", move |_, _, info, window, cx| {
        let config: GenreGridConfig = panel::config_from_info(info);
        Box::new(cx.new(|cx| GenreGridPanel::new(s.clone(), config, window, cx)))
    });
    // The art strip shares the grid's search box, so it takes the window
    // the same way.
    let s = state.clone();
    register_panel(cx, "art view", move |_, _, info, window, cx| {
        let config: ArtConfig = panel::config_from_info(info);
        Box::new(cx.new(|cx| ArtPanel::new(s.clone(), config, window, cx)))
    });
    // The search panel builds its box's input state, so it takes the window
    // like the library.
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
    // Registered whether or not experimental features are on: the flag
    // gates the panel menus, not a layout that already holds one.
    configured!("particles", ParticlesPanel);
    configured!("shader", ShaderPanel);
    configured!("milkdrop", MilkdropPanel);
    configured!("renderer", crate::panels::renderer::RendererPanel);
    configured!("drag anchor", DragAnchorPanel);
    configured!("spacer", SpacerPanel);
    configured!("theme toggle", ThemeTogglePanel);
    // These two drive the workspace back, so their builders take its
    // handle alongside the shared state.
    let s = state.clone();
    let ws = workspace.clone();
    register_panel(cx, "window controls", move |_, _, info, _, cx| {
        let config: WindowControlsConfig = panel::config_from_info(info);
        Box::new(cx.new(|cx| WindowControlsPanel::new(s.clone(), ws.clone(), config, cx)))
    });
    // The retired mini toggle panel restores as window controls holding
    // just the mini button. Chrome and alignment read straight across,
    // both configs flatten the same shape; the next save writes window
    // controls, and the migration is done. [compat]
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

/// How long the sleep timer runs, as the menu offers it. Fixed picks
/// rather than a number entry: the menu system has no field to type into,
/// and a persisted default belongs in the settings window, which is a
/// different feature from "stop after this one, I'm going to bed".
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SleepPick {
    Off,
    Min15,
    Min30,
    Min60,
    Min90,
}

impl SleepPick {
    /// The duration to arm, None for the row that cancels.
    fn minutes(self) -> Option<u64> {
        match self {
            SleepPick::Off => None,
            SleepPick::Min15 => Some(15),
            SleepPick::Min30 => Some(30),
            SleepPick::Min60 => Some(60),
            SleepPick::Min90 => Some(90),
        }
    }

    /// The pick's half of a `sleep:` command id, and back. Only the native
    /// bar encodes, so this exists for the same reason `panel:` does, and
    /// carries the same cfg: off macOS nothing but the test calls it.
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
    /// Toggle play/pause on the current track. Labeled "Play"; the trailing
    /// Space shortcut matches the global [`TogglePlayback`] binding.
    TogglePlayback,
    Stop,
    /// Step the A-B cycle: mark A, mark B, clear. The row's label says
    /// which of the three a pick would do.
    AbRepeat,
    /// Open the go-to modal: type a timestamp and land on it.
    GoToTime,
    /// Set or cancel the sleep timer. Five rows, one action: the timer
    /// arms the stop-after that already exists, so the track playing when
    /// it fires plays out and the next one cues paused.
    Sleep(SleepPick),
    Next,
    Previous,
    OpenSettings,
    /// Open the catalog window, the workspaces, plugins and objects rox can
    /// install.
    OpenCatalog,
    OpenStats,
    /// Open the library health page, the tag-and-structure report beside
    /// the listening one.
    OpenHealth,
    /// Open the power search window: one library view in a window of its
    /// own, searching over its own query instead of the app-wide one.
    OpenPowerSearch,
    /// Open the quick-play modal over this window, the Ctrl+P jump with a
    /// menu row in front of it.
    OpenQuickPlay,
    OpenConsole,
    OpenTasks,
    OpenEqualizer,
    /// Scan every remembered library folder again, the menubar status
    /// area's refresh button with a menu row in front of it.
    RescanLibrary,
    /// The five library passes, each raising the shared start prompt
    /// rather than going straight to work: four of them cost an afternoon
    /// on a large library and one of those can rewrite every file in it.
    /// The fifth is minutes, and raises the prompt anyway, because it's
    /// also where its refusal gets explained.
    MeasureReplayGain,
    AnalyzeTempo,
    BuildAcoustic,
    FillSortNames,
    RomanizeLibrary,
    /// Open the duplicate finder, which until now only the health
    /// window's duplicates tile could reach.
    FindDuplicates,
    /// Open the genre tagger, the walk through every track with no genre.
    TagGenres,
    /// Open the shared signal pool, the window behind every panel's routes.
    OpenSignals,
    /// Open the composition window: this window's panels as arranged, and
    /// the way to turn the layout into a canvas.
    OpenComposition,
    OpenWelcome,
    OpenAbout,
    /// The three links out to the project, each opening in the browser:
    /// the issue form, the discussions board, and the IRC channel.
    ReportIssue,
    OpenDiscussions,
    OpenChat,
    ToggleMenubar,
    ToggleDecorations,
    /// Flip design mode: whether the layout can be rearranged in place, or
    /// reads as finished furniture.
    ToggleDesignMode,
    /// Flip song theming: the playing track's art tinting the palette.
    ToggleArtTheming,
    /// Flip the screen shader, the hotkey's menu twin. Never prompts.
    TogglePostShader,
    /// Pick a workspace file and add it to the collection.
    ImportWorkspace,
    /// Wrap the window's layout in a canvas panel that fills it, after a
    /// confirm, since there's no undo.
    ConvertLayoutToCanvas,
    /// Open a catalog panel with its default config, opening where its
    /// placement says. One action for every panel in the catalog.
    OpenPanel(&'static PanelDef),
    ToggleQuitToTray,
    CloseWindow,
    Quit,
}

#[derive(Clone, Copy)]
pub(crate) struct MenuItem {
    /// An i18n key, not display text. `MENUS` is `const`, and a translator
    /// call isn't, so every renderer resolves this through
    /// [`menu_item_display`] (or, off the shared path, `t_static`
    /// directly) rather than showing it as-is. A panel row is the one
    /// exception: [`panel_menu_item`] fills this from [`PanelDef::label`],
    /// which is a catalog identifier, not one of ours.
    pub(crate) label: &'static str,
    pub(crate) icon: &'static str,
    pub(crate) action: MenuAction,
}

/// A native-menu pick, encoded as a string so one action covers the whole
/// menu tree. The macOS system bar dispatches actions rather than calling
/// our handlers, and only a registered `Action` can pass through it, so
/// every row that isn't already a bound action (Play, Settings, Stats,
/// Quit) encodes itself here and [`run_menu_command`] decodes it back.
/// See [`MenuAction::command_id`] for the encoding. `no_json` because this
/// is only ever built in code, never named in a keymap file, which is what
/// the JSON path is for. It also keeps schemars out of our dependencies.
#[derive(Clone, PartialEq, Eq, gpui::Action)]
#[action(namespace = rox, no_json)]
pub(crate) struct MenuCommand {
    pub(crate) command: String,
}

impl MenuAction {
    /// This action as a [`MenuCommand`] payload, or None for the four that
    /// go through their own bound action so the native menu can draw their
    /// shortcut. Panels encode by label, which the catalog keys on. Only the
    /// native bar encodes, and that's macOS-only, so off macOS this is dead.
    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn command_id(self) -> Option<String> {
        let id = match self {
            // These go through their own actions, for the shortcut.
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
            // Keyed by registry name. The label is an i18n key that a
            // translator is free to reword, so encoding identity in it
            // means the round trip stops resolving the moment one does.
            MenuAction::OpenPanel(def) => format!("panel:{}", def.name),
        };
        Some(id)
    }

    /// The inverse of [`MenuAction::command_id`]. A panel resolves through
    /// the catalog, so a row for a panel that has since been gated off
    /// (experimental) decodes to None and the pick does nothing.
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

/// The workspace a native-menu pick drives: the frontmost one, with its
/// window. The system bar belongs to the app rather than any one window, and
/// it stays reachable while a child window (settings, stats, a popped-out
/// panel) has focus, so picks route here instead of at the key window.
fn front_workspace_entity(cx: &mut App) -> Option<(AnyWindowHandle, Entity<Workspace>)> {
    cx.default_global::<WorkspaceWindows>()
        .open
        .iter()
        .find_map(|w| Some((w.handle, typed_workspace(&w.workspace)?)))
}

/// Run `f` against the frontmost workspace inside its own window. Deferred:
/// a menu pick can arrive while that window is mid-update (its own render
/// dispatched the action), and updating a window already on the update stack
/// is refused, the same reason [`close_active_window`] defers.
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

/// Dock Back into a front workspace with no tab group showing. The panel
/// goes where the Panels menu puts its kind, which in an emptied window
/// makes it the first panel.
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

/// Move to Trash from a track menu. The ask goes up in the front workspace,
/// since a popped-out panel's window has no dialog of its own.
pub(crate) fn trash_tracks(state: AppState, ids: Vec<i64>, cx: &mut App) {
    with_front_workspace(cx, move |ws, window, cx| {
        ws.confirm_trash(state, ids, window, cx)
    });
}

/// A panel's delete confirm, raised the way [`trash_tracks`] raises its own.
pub(crate) fn confirm_delete(ask: rox_panel_api::openers::Confirm, cx: &mut App) {
    with_front_workspace(cx, move |ws, window, cx| {
        ws.raise_confirm(LayoutDialog::ConfirmDelete(ask), window, cx);
    });
}

/// Go to from a menu outside an External Sources panel. A new browser goes
/// where the Panels menu puts one: the newest tab group can be a one-line
/// strip, and a browser opened there is out of sight.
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

/// Run a native-menu pick. The plain rows decode back to a [`MenuAction`]
/// and go through the same [`Workspace::run`] the in-window bar uses; the
/// workspace and layout rows have a name in them, so they route to the same
/// flyout handlers those rows call directly.
fn run_menu_command(command: &str, cx: &mut App) {
    let Some((kind, name)) = command.split_once(':') else {
        // The nameless rows: a plain action, or a save dialog.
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
        // A catalog panel straight into a window of its own, the Window
        // menu's half of the same flyout. Keyed by registry name like
        // "panel:".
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
        // "panel:<label>" and anything else with a colon in it.
        _ => {
            if let Some(action) = MenuAction::from_command_id(command) {
                with_front_workspace(cx, move |ws, window, cx| ws.run(action, window, cx));
            }
        }
    }
}

/// A catalog entry as a dropdown row, for the renderers that show panel
/// sections: the def's own label and icon over its open action.
pub(crate) fn panel_menu_item(def: &'static PanelDef) -> MenuItem {
    MenuItem {
        label: def.label,
        icon: def.icon,
        action: MenuAction::OpenPanel(def),
    }
}

/// What picking a preset in a layouts flyout does.
#[derive(Clone, Copy)]
pub(crate) enum LayoutTarget {
    /// Open a fresh window built from the preset.
    NewWindow,
    /// Replace the preset with the current arrangement.
    Overwrite,
    /// Swap the current window into the preset, after a confirm.
    Apply,
}

/// What picking a panel in a presets or panel flyout does: put it in this
/// window's layout, or open it in a window of its own.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PanelTarget {
    Open,
    NewWindow,
}

/// What picking a workspace in a workspaces flyout does.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum WorkspaceTarget {
    /// Replace the bundle with the current look. The Save flyout only offers
    /// user bundles, so this never targets a shipped one.
    Overwrite,
    /// Apply the bundle's whole look to this window, after a confirm.
    Apply,
}

/// A dropdown row: an action item, a muted section heading over a divider,
/// a run of panel-catalog entries, or a layout-presets flyout whose items
/// come from the saved presets at open time.
pub(crate) enum MenuEntry {
    Item(MenuItem),
    Section(&'static str),
    /// A catalog section: a bare one renders as plain rows in place, a
    /// labeled group as a submenu that flies out on hover.
    Panels(&'static PanelSection),
    LayoutsSubmenu {
        label: &'static str,
        icon: &'static str,
        target: LayoutTarget,
        /// Lead the flyout with a "New..." row that opens the save dialog,
        /// the Save Layout submenu's way to a fresh preset.
        with_new: bool,
    },
    /// A panel-presets flyout whose items are the saved panels, read at open
    /// time; picking one builds that panel configured and does the flyout's
    /// `target` with it.
    PresetsSubmenu {
        label: &'static str,
        icon: &'static str,
        target: PanelTarget,
    },
    /// The whole panel picker as a two-level flyout: the saved presets, then
    /// the catalog's own groups, each flying out into its panels. Every pick
    /// opens the panel in a window of its own, which is the one thing this
    /// flyout is for.
    PanelWindowsSubmenu {
        label: &'static str,
        icon: &'static str,
    },
    /// The running plugins' declared panels, read at open time; picking one
    /// does the flyout's `target` with it. Not drawn while no plugin
    /// declares a panel, the gate [`plugins_show`] applies.
    PluginsSubmenu {
        label: &'static str,
        icon: &'static str,
        target: PanelTarget,
    },
    /// A workspaces flyout whose items are the saved and shipped workspaces,
    /// read at open time; picking one does the flyout's `target` with that
    /// bundle behind a confirm.
    WorkspacesSubmenu {
        label: &'static str,
        icon: &'static str,
        target: WorkspaceTarget,
        /// Lead the flyout with a "New..." row that opens the save dialog,
        /// the Save Workspace submenu's way to a fresh bundle.
        with_new: bool,
    },
}

pub(crate) struct Menu {
    /// An i18n key, not display text, same as [`MenuItem::label`]. Every
    /// renderer wraps it in `t!`/`t_static` before showing it.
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
            // The two instruments: windows you work while the music plays,
            // rather than preferences you set and close.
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
    // Everything the library does to itself, in one menu: the scan that
    // finds the files, the passes that measure them, the finder that
    // pairs them up, and the health report that says what's still
    // missing. Tasks and Stats are deliberately not here: Tasks covers
    // every background job rox runs, not just the library's, and Stats is
    // about listening rather than about the collection.
    Menu {
        label: "menu-library",
        entries: &[
            // The report leads: it's the row you open most, and it points
            // at everything below it.
            MenuEntry::Item(MenuItem {
                label: "menu-health",
                icon: icons::ACTIVITY,
                action: MenuAction::OpenHealth,
            }),
            // Straight under the report, since the report's own numbers open
            // into it: a search window over one explicit set of tracks.
            MenuEntry::Item(MenuItem {
                label: "menu-power-search",
                icon: icons::SEARCH,
                action: MenuAction::OpenPowerSearch,
            }),
            // The lighter search beside the heavier one: the modal that
            // jumps to a track rather than a window to work in.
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
            // The five passes, each behind the start prompt: an afternoon
            // of work is a choice made in front of an estimate, so the
            // trailing dots are honest about there being a step first.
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
            // Under the fill rather than beside it: the two answer the
            // same question, and reading the characters is what's left
            // once MusicBrainz has had its go.
            MenuEntry::Item(MenuItem {
                label: "menu-romanize-library",
                icon: icons::GLOBE,
                action: MenuAction::RomanizeLibrary,
            }),
            // The finder. Its own section, since it's the one row that
            // changes the collection rather than measuring it.
            MenuEntry::Section("menu-section-maintain"),
            MenuEntry::Item(MenuItem {
                label: "menu-find-duplicates",
                icon: icons::COPY,
                action: MenuAction::FindDuplicates,
            }),
            // The other hand-run collection job: the finder decides what
            // to remove, this decides what a track is.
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
            // The label follows the cycle, so the row says what the pick
            // would do rather than naming the feature and leaving you to
            // work out which press you're on.
            MenuEntry::Item(MenuItem {
                label: "playback-item-ab-repeat",
                icon: icons::MOVE_HORIZONTAL,
                action: MenuAction::AbRepeat,
            }),
            // Beside A-B rather than with Next and Previous: both are about
            // a place inside the track, where those two leave it.
            MenuEntry::Item(MenuItem {
                label: "menu-go-to-time",
                icon: icons::CLOCK,
                action: MenuAction::GoToTime,
            }),
            // Fixed durations and a cancel row. The timer arms the stop
            // above rather than ending playback on the minute: a track cut
            // off mid-phrase is the one thing nobody falling asleep wants.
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
            // The one row that reads the timer back: with one running it
            // says how long is left, which is where the countdown lives
            // until something asks for it on the transport.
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
            // What the listening added up to, which is a playback fact
            // rather than a library one: it counts plays, not files.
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
            // One panel in a window of its own: a saved preset arrives
            // configured, a catalog pick bare, both the shape a panel dragged
            // out of the dock ends up in.
            MenuEntry::PanelWindowsSubmenu {
                label: "menu-new-window-from-panel",
                icon: icons::EXTERNAL_LINK,
            },
            MenuEntry::Section("menu-section-interface"),
            // Here as well as on the bar's own button, so the menus reach it
            // while the Panels menu it brings out is hidden.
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
                // Closes this window, unlike Application's Exit which quits.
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
            MenuEntry::Section("menu-section-layouts"),
            MenuEntry::LayoutsSubmenu {
                label: "menu-new-window-from-layout",
                icon: icons::LAYOUT_DASHBOARD,
                target: LayoutTarget::NewWindow,
                with_new: false,
            },
            MenuEntry::LayoutsSubmenu {
                label: "menu-save-layout",
                icon: icons::UPLOAD,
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
    // Only on the bar in design mode, at the end of the row so nothing moves
    // when it comes and goes: every row past the first puts a panel into the
    // layout. See [`menu_shows`].
    Menu {
        label: "menu-panels",
        entries: &[
            MenuEntry::Item(MenuItem {
                label: "menu-composition",
                icon: icons::LAYERS,
                action: MenuAction::OpenComposition,
            }),
            // The panels you already configured lead the ones you haven't.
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
            // Drawn only while the flag is on, the gate [`section_shows`]
            // applies for every menu that renders this table. It was
            // missing here entirely, so turning experimental features on
            // grew the right-click Add Panel flyout, which reads the
            // catalog directly, and left this menu one group short.
            MenuEntry::Panels(&catalog::EXPERIMENTAL),
            MenuEntry::PluginsSubmenu {
                label: catalog::PLUGINS_LABEL,
                icon: catalog::PLUGINS_ICON,
                target: PanelTarget::Open,
            },
        ],
    },
];

/// Whether a catalog section shows in the menus as things stand: the
/// experimental run stays out until the Development page turns it on, the
/// same gate [`catalog::sections`] applies to the pickers that read the
/// table directly.
pub(crate) fn section_shows(section: &'static PanelSection) -> bool {
    !catalog::is_experimental(section) || settings::experimental()
}

/// Whether the plugin flyouts draw: only while a running plugin declares a
/// panel this rox has.
pub(crate) fn plugins_show() -> bool {
    !catalog::plugin_sections().is_empty()
}

/// The Panels menu's place in [`MENUS`]: last, on every bar.
pub(crate) const PANELS_MENU: usize = 5;

/// Whether a top menu is on the in-window bar: the Panels menu only while
/// design mode is on, since everything in it edits the layout.
pub(crate) fn menu_shows(menu: usize) -> bool {
    menu != PANELS_MENU || settings::design_mode()
}

/// The top menus as the in-window bar and the menu panel draw them, by
/// [`MENUS`] index, in table order. The Panels menu is last, so the menus
/// ahead of it keep their places when design mode brings it out.
pub(crate) fn bar_menus() -> Vec<usize> {
    (0..MENUS.len()).filter(|&i| menu_shows(i)).collect()
}

/// One plugin entry as the hand-built flyouts list it. They go two levels
/// deep and count rows for the keyboard, so a plugin that branches can't
/// nest a third: its entries sit in the one run, each trailing its name.
pub(crate) struct PluginPanel {
    pub(crate) plugin: String,
    /// What [`catalog::plugin_preset`] resolves the pick by.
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

/// The keybinding a dropdown row trails, Zed-style, matching [`init`]'s
/// bindings. Only the primary chord shows; secondaries like Ctrl+I stay
/// off the label.
/// The label and icon a dropdown row shows, read live. Most rows are static,
/// but the Play/Pause toggle flips both to match the player: "Pause" while
/// playing, "Play" while stopped or paused.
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
        // Three presses, three labels: the row names the next step of the
        // cycle, the same way Play flips to Pause.
        MenuAction::AbRepeat => {
            let label = match ab {
                AbState::Off => "playback-ab-set-a",
                AbState::ASet(_) => "playback-ab-set-b",
                AbState::Looping(..) => "playback-ab-clear",
            };
            (rox_i18n::t_static(label).into(), item.icon)
        }
        // The cancel row carries the readout. Rounded up and floored at a
        // minute, so the last stretch says "1 min left" rather than
        // counting down to a zero that reads as "no timer".
        MenuAction::Sleep(SleepPick::Off) => (sleep_off_label(sleep_remaining_secs), item.icon),
        // `item.label` is an i18n key, not display text. See `menu_section`.
        _ => (rox_i18n::t_static(item.label).into(), item.icon),
    }
}

/// The cancel row's text: the plain "no timer" line, or the countdown
/// once one runs. Shared with the status bar's sleep dropdown so the two
/// never read a different minute.
pub(crate) fn sleep_off_label(sleep_remaining_secs: Option<u64>) -> SharedString {
    match sleep_minutes_left(sleep_remaining_secs) {
        Some(minutes) => rox_i18n::t!("playback-sleep-off-remaining", minutes = minutes),
        None => rox_i18n::t_static("playback-sleep-off").into(),
    }
}

/// Whole minutes the timer has left, rounded up and floored at one, so the
/// last stretch says "1 min left" rather than counting down to a zero that
/// reads as "no timer".
pub(crate) fn sleep_minutes_left(sleep_remaining_secs: Option<u64>) -> Option<u64> {
    sleep_remaining_secs.map(|secs| secs.div_ceil(60).max(1))
}

/// Whether a dropdown row trails the signal glyph: a catalog row for a
/// panel whose settings have knobs the shared pool can drive. Read by
/// every menu that renders the catalog, so the mark can't be in one list
/// and missing from the next.
pub(crate) fn signal_marked(action: MenuAction) -> bool {
    matches!(action, MenuAction::OpenPanel(def) if catalog::supports_signals(def))
}

pub(crate) fn shortcut_for(action: MenuAction) -> Option<SharedString> {
    crate::keymap::shortcut(keymap_command(action)?).map(SharedString::from)
}

/// The keymap command a menu row runs on, so the row can trail the chord
/// it's really bound to rather than one written out beside it that a
/// rebind would make a lie. `None` for the rows nothing binds: the panels
/// and the links out to the project.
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

/// A layout action waiting on its dialog, floated over the window: naming a
/// new preset to save, or confirming an apply that replaces the current
/// arrangement.
enum LayoutDialog {
    Save(Entity<InputState>),
    ConfirmOverwrite(String),
    ConfirmApply(String),
    /// Naming a new workspace bundle built from the current look.
    SaveWorkspace(Entity<InputState>),
    /// Replacing a saved workspace of the same name with the current look.
    ConfirmOverwriteWorkspace(String),
    /// Applying a saved or shipped workspace, which replaces the whole look.
    /// Holds the card the confirm reads out, built when the dialog opens so
    /// the bundle behind it isn't reparsed every frame the dialog is up.
    ConfirmApplyWorkspace {
        card: Box<crate::workspaces::ApplyCard>,
        /// Whether the bundle just arrived from a file, which changes what
        /// the dialog says: an import has already saved it, so the offer is
        /// to apply it now rather than to replace what's there.
        imported: bool,
        /// A catalog install that went over an earlier install's file.
        update: Option<crate::catalog::Update>,
    },
    /// Taking a pinned panel out of the layout. Holds what to close so the
    /// confirm can do it without going looking again.
    ConfirmCloseLocked {
        panel: Arc<dyn PanelView>,
        tabs: WeakEntity<TabPanel>,
        name: SharedString,
    },
    /// Moving tracks' files to the OS trash. Holds the paths as they resolved
    /// when the dialog opened, so the yes moves what the count named.
    ConfirmTrash {
        library: Entity<rox_services::catalog::Library>,
        files: Vec<PathBuf>,
    },
    /// A delete a panel asked about, such as a playlist or a bookmark.
    ConfirmDelete(rox_panel_api::openers::Confirm),
    /// Turning the window's layout into a canvas, which has no undo.
    ConfirmConvert,
}

/// The two canvases Convert to Canvas can build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Conversion {
    /// The whole layout in one grid, splitters and all.
    OneGrid,
    /// Each tab group a grid of its own, where it shows now.
    EachGroup,
}

impl LayoutDialog {
    /// Whether the yes destroys or replaces something saved. Such a confirm
    /// defaults to Cancel: Enter backs out, Cancel wears the accent, and the
    /// yes takes a click.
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

/// How a workspace window opens, which the menubar's Window entries pick.
pub enum WorkspaceStart {
    /// Launch and plain New Window: restore the saved working layout, and
    /// on launch the last playing track.
    Restore,
    /// A blank dock the user fills from the Panels menu.
    Empty,
    /// Built from a named preset's dump.
    Preset(String),
}

pub struct Workspace {
    open_menu: Option<usize>,
    /// The menubar is taking keys: its access letters are underlined and the
    /// arrows walk it. Armed by a clean Alt tap on a docked bar, or by the
    /// double-tap that pins a hidden one. Off macOS only, where the bar
    /// actually holds the menus.
    menubar_keys: bool,
    /// Which top menu the keyboard cursor sits on while [`Self::menubar_keys`]
    /// is on. Independent of [`Self::open_menu`]: the cursor walks the bar
    /// with nothing dropped down, and only opening one lines the two up.
    menu_top: usize,
    /// The keyboard cursor inside the open dropdown, as an entry index and
    /// the row within it for the one entry kind that draws a run of them.
    /// None until a key moves it, which is how a mouse-opened menu starts
    /// with no row lit.
    menu_slot: Option<menubar::NavSlot>,
    /// The keyboard cursor inside the open flyout, by row. Rows there come
    /// from disk (presets, workspaces) or the catalog, so there's no entry
    /// index to hang it on.
    menu_sub_slot: Option<usize>,
    /// The keyboard cursor inside the panel picker's group flyout, the one
    /// surface a level deeper than the rest.
    menu_group_slot: Option<usize>,
    /// Which submenu entry of the open dropdown is flown out, by entry
    /// index. Hovering an entry moves it, closing the menu clears it.
    open_submenu: Option<usize>,
    /// The second level, for the one flyout that has groups inside it: the
    /// Window menu's panel picker, whose rows are the presets and the catalog
    /// groups. Indexed within that flyout, cleared with the level above it.
    open_subgroup: Option<usize>,
    /// The painted bounds of the open dropdown ([0]) and the panel picker's
    /// flyout ([1]), captured each frame they draw. The next frame's flyouts
    /// read them to pick a side, the same measure-then-decide the
    /// gpui-component menus run on. A collapsed bar puts its root surface
    /// at [0] and shifts the two along by one.
    menu_surfaces: [Option<Bounds<Pixels>>; 3],
    /// The menus are folded behind one button because the bar ran out of
    /// room for them. Decided from the last paint, see
    /// [`Self::note_menubar_fit`]; the bar draws the row it measured so a
    /// resize settles in a frame.
    menubar_collapsed: bool,
    /// The width the unfolded row wanted at its last paint: the menus, the
    /// status side squeezed to its floor, and the chrome around them. A
    /// collapsed bar unfolds once the window has that much again.
    menubar_need_w: Pixels,
    /// The painted bounds of the bar itself, set before its status side
    /// paints so the fit check has both halves in one frame.
    menubar_bounds: Option<Bounds<Pixels>>,
    /// The collapsed bar's root surface is open: the list of top menus,
    /// with [`Self::open_menu`] saying which of them is flown out. Always
    /// false while the bar is unfolded.
    menu_root: bool,
    /// The window width at the last menu paint, the other half of the
    /// side decision.
    menu_viewport_w: Pixels,
    /// The window height at the last menubar or menu paint, what caps a
    /// surface's rows so they scroll rather than run off the bottom. See
    /// [`Self::menu_fit`].
    menu_viewport_h: Pixels,
    /// One scroll position per menu surface level, the dropdown's and its
    /// flyouts', root first. A collapsed bar's root list takes [0] and
    /// shifts the rest along by one, the same as [`Self::menu_surfaces`].
    /// Reset as each level closes, so a reopened list starts at its top.
    menu_scrolls: [ScrollHandle; 4],
    /// The empty window's launcher list, for its scrollbar.
    launcher_scroll: ScrollHandle,
    /// The popup off the menubar's status side, the sleep dropdown or the
    /// right-click button toggles, pinned where the press landed, with the
    /// dismiss subscription that clears it.
    status_menu: Option<(Point<Pixels>, Entity<PopupMenu>, Subscription)>,
    /// A mouse button is held down somewhere in the window. Alt+drag is
    /// the compositor's window move/resize, so an alt-revealed menubar
    /// stays hidden while a button is down: the overlay must never be in
    /// front of the drag. Tracked in the capture phase so an occluding
    /// child can't hide the press.
    pointer_down: bool,
    /// The Alt press run behind the pin below: two clean taps of the key
    /// leave a hidden menubar up.
    alt_tap: menubar::AltTap,
    /// A hidden menubar is pinned up: it stays without Alt held, so its
    /// buttons can be clicked unmodified. Dropped when the pointer leaves
    /// the bar, on a press below it, on escape, or on another double-tap.
    menubar_pinned: bool,
    /// The pinned bar has had the pointer over it, so the next time the
    /// pointer leaves it the pin drops. Without this the pin would fall the
    /// instant it went up, before the pointer ever reached the bar.
    menubar_touched: bool,
    /// The revealed bar is up with its own window buttons, so a Window
    /// Controls panel in this window leaves its own out (see
    /// [`Workspace::controls_state`]).
    bar_stands_in: bool,
    state: AppState,
    /// Fallback focus so the key bindings keep a dispatch path under the
    /// Workspace context even before a panel takes focus. The dock focuses
    /// the active panel on activation and takes over from there.
    focus: FocusHandle,
    dock: Entity<DockArea>,
    /// The root of the one layout tree: center tabs over the transport
    /// row, vertically. One tree rather than center-plus-bottom-dock so
    /// closing or moving everything in one region collapses the rest up
    /// into the space.
    stack: Entity<StackPanel>,
    /// The tab panel the layout starts with. Panels-menu panels go here
    /// while it's still showing.
    center_tabs: Entity<TabPanel>,
    /// The transport row's stack: the transport groups at start, and the
    /// row Panels-menu audio panels append to.
    bottom_stack: Entity<StackPanel>,
    /// The debounce for layout saves; replacing it cancels the running
    /// timer, so only a quiet layout dumps.
    save_task: Option<Task<()>>,
    /// Why this window's layout fell back to empty, shown by the empty
    /// hint until a layout change leaves panels standing. None when the
    /// empty start was asked for.
    layout_error: Option<SharedString>,
    /// The mini-player button's two presets, by name. Cached off the settings
    /// file so the menubar never reads disk per frame; the settings window
    /// pushes changes back through [`Workspace::set_mini_roles`]. The button
    /// hides unless a mini preset is set.
    primary_layout: Option<String>,
    mini_layout: Option<String>,
    /// The named preset this window is on, copied to settings on every
    /// apply. Which side of the mini toggle shows falls out of comparing it to
    /// `mini_layout`; a workspace save captures into it. None is an unnamed
    /// arrangement.
    active_layout: Option<String>,
    /// Kept above other windows, as rox last set it. Read through
    /// [`Workspace::pinned`], which prefers the window manager's word.
    pinned: bool,
    /// The layout save/apply dialog while it's up; dropped on close.
    layout_dialog: Option<LayoutDialog>,
    /// The keyboard's home while a dialog is up. The dialog claims it on
    /// open so Enter and Escape reach it wherever focus was, and hands it
    /// back to the workspace on the way out.
    dialog_focus: FocusHandle,
    /// Submits the save dialog's name field on Enter.
    _layout_input: Option<Subscription>,
    /// What held focus when a panel's confirm went up, so the panel hears
    /// its keys again once the confirm closes.
    focus_before_dialog: Option<FocusHandle>,
    /// The analysis pass's start prompt while the Library menu has one up.
    /// The workspace hosts it the way the health and tasks windows do, so
    /// a pass started from the menu asks the same question about workers
    /// and cost that every other door to it asks.
    prompt: Option<pass_prompt::Prompt>,
    /// The prompt's own keyboard home, separate from `dialog_focus` so the
    /// two never fight over one handle: the layout dialog and the prompt
    /// can both be up, and a handle tracked by two elements in a frame is
    /// a focus bug rather than a shared one.
    pass_focus: FocusHandle,
    /// The prompt's click-to-type slider state.
    value_edit: panel::ValueEdit,
    /// The quick-play modal while it's up; dropped on dismiss.
    quick_play: Option<Entity<QuickPlay>>,
    /// The audio drop zones' reveal gate for the drag in flight, None
    /// between drags. See [`Self::drop_zones_overlay`].
    drop_reveal: Option<DropReveal>,
    /// Clears `quick_play` and hands focus back when the modal dismisses.
    _quick_play_dismissed: Option<Subscription>,
    /// The go-to modal while it's up; dropped on dismiss.
    goto: Option<Entity<GoTo>>,
    /// Clears `goto` and hands focus back when the modal dismisses.
    _goto_dismissed: Option<Subscription>,
    /// The queue modal the queue widget opens when no queue panel is docked;
    /// a throwaway queue panel floated over the workspace, dropped on close.
    queue_modal: Option<Entity<QueuePanel>>,
    /// This window's slice of the backdrop: what it painted last, for
    /// retiring the texture on a new bake.
    backdrop: WindowBackdrop,
    /// The playing path the window title currently reflects; None while
    /// the title is the plain app name. Compared each player tick so the
    /// tag lookup and the platform title call only run on a track change.
    titled_track: Option<TrackKey>,
    /// The station-title revision the window title was built at. A stream
    /// changes song without the key moving, so the key compare alone would
    /// leave the station's name in the title bar all evening.
    titled_live_rev: Option<u64>,
    _layout_changed: Subscription,
    /// The title refresh hangs off the player and bails on the path compare.
    _player_changed: Subscription,
    _clock_ticked: Subscription,
    /// The menubar's right side shows the catalog status, so library
    /// updates must repaint the workspace.
    _library_changed: Subscription,
    /// What the menubar's status line shows while a selection stands: how
    /// many rows are picked and their summed time. None with nothing
    /// picked, where the line stays the catalog's own status; the time is
    /// None for a pick of stations, which have no duration to sum.
    /// Computed when the selection or the catalog moves, so the bar never
    /// scans the projection per frame.
    selection_status: Option<(usize, Option<u64>)>,
    /// A new pick rescopes that line.
    _selection_changed: Subscription,
    /// A recorded listen bumps its track's play count in the shared
    /// projection, so plays columns move without a reload.
    _history_changed: Subscription,
    /// A new bake must repaint the window that shows it.
    _backdrop_changed: Subscription,
    /// Keeps the window registry frontmost-first, so the tray, the native
    /// menu, and the file handoff act on the window the user was last in.
    _window_activated: Subscription,
    /// The OS media service, on the primary window only: the D-Bus name is
    /// per-process, so a second window never registers its own. `None` on
    /// every other window and when the platform backend won't come up. The
    /// window holds it rather than owns it: a close hands it to a surviving
    /// window or to the tray, and it only dies when the app does.
    media: Option<Entity<MediaSession>>,
    /// The whole-window post shader this window runs, None while the
    /// setting is off or pathless. See [`PostShaderDriver`].
    post_shader: Option<PostShaderDriver>,
}

/// A one-group tabs item plus the TabPanel entity inside it, for wiring the
/// group into a stack.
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

/// The split's StackPanel entity, for keeping a handle to a stack a
/// DockItem builder created.
fn split_view(item: &DockItem) -> Entity<StackPanel> {
    match item {
        DockItem::Split { view, .. } => view.clone(),
        _ => unreachable!("split_with_sizes builds a Split item"),
    }
}

/// The starting layout: the library tab group over the transport row.
/// Returns the center item plus the workspace's add targets: the root
/// stack, the center tabs, and the transport row's stack.
/// A blank starting layout: one empty tab group in the root stack, no
/// transport row. The group renders to nothing while empty, so the window
/// is bare until the Panels menu adds something; the detached transport
/// stack comes back with it for [`Workspace::add_bottom`] to attach on
/// first use, same as a restored layout with no row.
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

/// One empty tab group in a vertical root split, and that group: the tree
/// of a blank window, and of a new grid in a canvas.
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

/// Pull the workspace's add targets back out of a restored layout: the
/// root stack, the first tab group (where add_center prefers to put
/// things), and the last horizontal split (the transport row add_bottom
/// appends to).
/// The latter two are heuristics over a tree the user may have rearranged,
/// so they can come up empty.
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

/// What a window opening over the tray's hold takes back from it: the live
/// shared state, and the OS media service when it stayed up while no window
/// was open. Only a reopen has one; every other open starts from nothing.
pub struct Adopted {
    pub state: AppState,
    pub media: Option<Entity<MediaSession>>,
}

/// The pass prompt's host side. The Library menu's five pass rows raise it
/// here, so the prompt lands over the workspace rather than pulling a
/// window up in front of the one the pick was made in.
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

    // Not `self.dialog_focus`, which the lint assumes from the name: the
    // layout dialog owns that one, and one handle tracked by two overlays
    // in a frame is a focus bug rather than a shared handle.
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
        // A reopen from the tray adopts the state the last close handed to
        // the hold, so the playing player, library, and art come straight
        // over; every other open builds its own world.
        let adopted = adopt.is_some();
        let (adopt, adopt_media) = match adopt {
            Some(adopt) => (Some(adopt.state), adopt.media),
            None => (None, None),
        };
        let state = adopt.unwrap_or_else(|| {
            let player = cx.new(Player::new);
            let feed = player.read(cx).feed();
            let library = cx.new(Library::new);
            // The catalog says when a scan starts and when a watch sync has
            // settled; what happens next is the app's, not the service's.
            // Both hang off the app rather than this window, so a close to
            // the tray leaves them on the library the hold keeps.
            crate::integrations::taskbar::follow(&library, cx);
            crate::embeddings::follow(&library, cx);
            crate::replaygain_job::follow(&library, cx);
            crate::tempo_job::follow(&library, cx);
            crate::canvas::spectrum::follow(&player, cx);
            rox_services::plugin_favourites::follow(&library, cx);
            // What a station is playing, built here rather than inside any
            // one consumer: the scrobbler files listens off its turnovers
            // and the backdrop looks up the song's cover off the same ones.
            // It comes after the thumbnail service because it also writes
            // into it: a station's logo is filed the first time it plays.
            let thumbs = cx.new(|cx| Thumbs::new(&library, cx));
            let radio = cx.new(|cx| Radio::new(&player, &library, &thumbs, cx));
            // Saving songs off a station, if the setting says so. Hangs off
            // the app rather than this window, because the tee it drains is
            // one switch in the transport.
            start_capture(&player, &library, cx);
            // The plugin host, once per app like capture. It always starts
            // and scans the plugins folder, which renderers need too. Which
            // plugins then run is up to Enable Plugins and their own switches.
            rox_services::plugins::start(library.clone(), player.clone(), cx);
            // The macOS bar is built once and lists the running plugins'
            // panels, so it's rebuilt whenever which plugins run can change.
            // A render target resting on a refusal asks the gate again.
            rox_services::plugins::after_apply(|cx| {
                native_menu::rebuild(cx);
                crate::canvas::target::renderers_moved(cx);
            });
            let scrobbler = cx.new(|cx| Scrobbler::new(&player, &library, &radio, cx));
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
                // This run's cue points. Built here with the rest so a
                // reopen from the tray carries the marks over: the hold
                // hands the whole state back, and a listener who marked a
                // long mix before closing to the tray still has the marks
                // when the window comes up again.
                cues: cx.new(|_| Cues::default()),
                query: cx.new(|_| SharedQuery::default()),
                tab_hosts: cx.new(|_| TabHosts::default()),
                // Bound to this window's player, so whatever reads a signal
                // also keeps the hub moving and nothing has to tick it.
                signals: Arc::new(rox_viz::signal::SignalHub::with_feed(
                    Settings::load().look.bundle.signals,
                    feed,
                )),
            }
        });
        let focus = cx.focus_handle();
        window.focus(&focus);

        // The first workspace window is the launch, so it brings back what
        // was playing: the saved id resolves against the library and loads
        // paused at the saved position. A track gone from the library
        // resolves to nothing and the start stays cold. New Window opens
        // idle; its player is its own.
        let settings = Settings::load();
        // The mini-player roles are kept in the struct so the menubar never
        // reads the file per frame; captured before the layout field moves
        // out below.
        let primary_layout = settings.look.bundle.primary_layout.clone();
        let mini_layout = settings.look.bundle.mini_layout.clone();
        // Which named preset this window opens on: the persisted one on a
        // restore, the named preset a preset window built from, and nothing
        // for an empty window. A restore that falls back to the default
        // arrangement below still claims the saved name, which the next apply
        // or save corrects.
        let active_layout = match &start {
            WorkspaceStart::Restore => settings.look.active_layout.clone(),
            WorkspaceStart::Preset(name) => Some(name.clone()),
            WorkspaceStart::Empty => None,
        };
        // The first window to open is the primary: it restores the last track
        // and owns the OS media service. The global is still empty here; this
        // window joins it below, so a later New Window reads false.
        let is_primary = cx.default_global::<WorkspaceWindows>().open.is_empty();
        // An adopted player is already where the user left it, often
        // playing; the launch restore would yank it back to the saved spot.
        if settings.restore_last_track && is_primary && !adopted {
            // Prefer the whole queue: resolve each id back to its key, keeping
            // the explicit flags parallel and realigning the cursor past any
            // entry whose file has left the library. An older file with only
            // last_track falls through to the single-track restore.
            //
            // Through `keys_for` rather than the paths alone, because the
            // source is half of what a key is now: a station's path is a
            // stream URL, and rebuilt as a local one it comes back as a file
            // that was never there.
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
                        // The sub comes off the saved entry rather than the
                        // library: the id names the row, but the projection
                        // that would say which subsong it is may not be
                        // loaded this early in a launch.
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
                // The same source-aware lookup the queue above takes, for the
                // same reason: this path is what an older settings file
                // restores through, and a station saved in one is still a
                // station.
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

        // A first launch (no settings file yet) gets the welcome window
        // over this primary workspace. Deferred through a spawn: this
        // constructor runs inside the window's own open, no place to open
        // another.
        if is_primary && settings::first_run() {
            cx.spawn(async move |this, cx| {
                this.update(cx, |this, cx| {
                    crate::startup::welcome_window::open(this.state.clone(), cx);
                })
                .ok();
            })
            .detach();
        }

        let dock = cx.new(|cx| DockArea::new("rox", Some(LAYOUT_VERSION), window, cx));
        let weak_dock = dock.downgrade();

        register_panels(&state, cx.entity().downgrade(), cx);

        // Where the dock starts, by how the window was opened: launch and
        // plain New Window restore the saved working layout, a preset window
        // builds from that named dump, an empty window skips straight to the
        // blank fallback below. A dump it can't trust (wrong version, no
        // stack root) falls through the same as none.
        let source = match &start {
            WorkspaceStart::Restore => settings.look.layout.clone(),
            WorkspaceStart::Preset(name) => {
                rox_core::settings::layouts::resolve(&settings, name).map(|preset| preset.dump)
            }
            WorkspaceStart::Empty => None,
        };
        // A dump that exists but won't restore, or a preset whose name no
        // longer resolves, is a failure the window should say out loud; a
        // plain start with nothing saved is not.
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
                // The preferred add targets may be gone from a rearranged
                // layout; fresh detached entities take their place, and the
                // add paths attach them back into the tree on first use.
                let tabs = tabs.unwrap_or_else(|| tabs_item(Vec::new(), &weak_dock, window, cx).1);
                let bottom = bottom
                    .unwrap_or_else(|| cx.new(|cx| StackPanel::new(Axis::Horizontal, window, cx)));
                (item, stack, tabs, bottom)
            }
            // Everything without a restorable dump starts empty: the blank
            // window and the first run because that's what was asked for, a
            // broken dump because an empty window that says why beats a
            // default arrangement nobody arranged.
            None => empty_layout(&weak_dock, window, cx),
        };

        // Save the layout when it settles after a change, and once more on
        // close, which also catches window moves and resizes: those emit no
        // dock events. A change that leaves panels standing also retires the
        // fallback notice: the layout is the user's again.
        let _layout_changed =
            cx.subscribe_in(&dock, window, |this, _, event: &DockEvent, window, cx| {
                if matches!(event, DockEvent::LayoutChanged) {
                    if this.layout_error.is_some() && !this.dock_is_empty(cx) {
                        this.layout_error = None;
                    }
                    this.save_layout_soon(window, cx);
                }
            });
        // Observe rather than subscribe: scan progress ticks notify the
        // library without emitting Updated, and the badge needs those too.
        // A catalog change can also retag the playing track, so the title
        // re-derives on the next player tick.
        let _library_changed = cx.observe(&state.library, |this, _, cx| {
            this.titled_track = None;
            // The selection readout is summed off the projection, so a
            // catalog change moves it too. Not while a scan runs: the line
            // is the scan's own progress then, and its ticks land here
            // fast enough that a scan per tick would be wasted work.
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
            // The native Play/Pause row is baked in, so it has to be rebuilt
            // when the player flips. Read here and handed over, since the
            // rebuild can't reach back through this workspace mid-update.
            let playing = this.state.player.read(cx).is_playing();
            native_menu::sync_playback(playing, cx);
            // The Milkdrop backdrop parks itself at the bottom of its fade,
            // and nothing repaints a layer that stopped asking for frames.
            // A play or a stop is what has to wake every window drawing it;
            // the ticks in between are not.
            if crate::backdrop_visual::enabled()
                && crate::backdrop_visual::note_playing(this.state.player.entity_id(), playing)
            {
                crate::backdrop_visual::wake(cx);
            }
        });
        // The shader's frame loop is in render and sustains itself through
        // frame requests, but only render can start it. Nothing else
        // re-renders the workspace on a resume, so a parked shader would sit
        // frozen until a track change; while one is running, the clock's
        // tick re-arms it. Only then: a workspace that redraws per tick
        // redraws the whole window.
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

                // The claim moved listens and a heart behind the Library's
                // back. The favourites mirrors diff on this, so Sync
                // Favourites sends the plugin track's add.
                if claimed {
                    library.reload_plays(cx);
                    cx.emit(LibraryEvent::PlaylistsChanged);
                }
            });
        });
        let _backdrop_changed = cx.observe(&state.now_art, |_, _, cx| cx.notify());
        // Frontmost lookups follow focus, so every workspace window reports
        // its own activation. Deactivation is nobody's business: the window
        // losing focus to a child (settings, a popout) is still the
        // workspace the user is in.
        let _window_activated = cx.observe_window_activation(window, |_, window, cx| {
            if window.is_window_active() {
                note_activated(window.window_handle(), cx);
                // A reduced-motion change made in the desktop's settings
                // lands when the user comes back.
                crate::integrations::motion::reread(cx);
            }
        });
        let weak_self = cx.entity().downgrade();
        let registry = cx.default_global::<WorkspaceWindows>();
        let opened = registry.next_opened;
        registry.next_opened += 1;
        // At the head: a window opens focused, and the activation observer
        // above only fires on a later focus change.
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

        // Zoom needs nothing from the workspace anymore: adding tab panels
        // to stacks makes the dock area subscribe them, and the zoomed
        // panel covers the whole dock area, which is the whole window under
        // the menu bar.
        dock.update(cx, |dock, cx| {
            dock.set_center(center, window, cx);
            dock.set_toggle_button_visible(false, cx);
            // A middle drag released outside the window pops the panel out
            // into its own OS window, same as the menu's Pop Out.
            let state = state.clone();
            dock.on_middle_drag_out(move |panel, _, _, cx| {
                rox_panel_api::panel::pop_out_view(panel, state.clone(), cx);
            });
        });

        // The launch also binds the control socket (ADR 22), which hangs off
        // the app rather than any window: the drain holds its own state
        // clone, so a close to the tray leaves the socket serving. A reopen
        // adopts the same entities the running server is already bound to,
        // so only the first ever open binds. The workspace disk watches are
        // app-level for the same reason and start on the same edge.
        if is_primary && !adopted {
            crate::integrations::ipc::serve(&state, cx);
            crate::integrations::broadcast::start(&state, cx);
            crate::workspaces::watch(cx);
            crate::workspaces::watch_live(cx);
        }

        // The primary window owns the OS media service: a session the tray
        // hands back when it kept one alive, a fresh registration otherwise.
        // Everything past that point is the session's own business: it
        // drains the keys onto the player and publishes back out on its own
        // observer, with or without a window in front of it.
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
        // The selection is app-wide, so a window opened while a pick stands
        // comes up scoped to it rather than waiting for the next click.
        this.refresh_selection_status(cx);
        // Panel surface shaders paint far from any state handle, so the
        // window's hub and player go on the registry they look up.
        panel::shader::note_window(window, &this.state, cx);
        // The configured screen shader goes on as the window opens, so a
        // restart comes up running it without a trip through the settings
        // window.
        this.apply_post_shader(window, cx);
        // With the all-windows option on, the per-window apply above isn't
        // enough: the app-level pass has to run once to cache the source
        // for the child sweeps, or children opened later stay bare.
        let config = Settings::load().post_shader;
        if config.enabled && config.all_windows {
            apply_post_shader(cx);
        }
        this
    }

    /// Re-sum the menubar's selection readout: one projection scan, run on
    /// a new pick or a catalog change rather than per frame. It costs
    /// nothing with an empty selection, which is the common case.
    fn refresh_selection_status(&mut self, cx: &App) {
        self.selection_status =
            rox_panels::status::selection_summary(&self.state.library, &self.state.selection, cx);
    }

    /// Install or clear this window's post shader from the settings file.
    /// The resolve and compile happen here, synchronously: a failure logs,
    /// puts its message in the shared readout, and leaves whatever compiled
    /// last still running, so a broken edit never blanks the effect.
    fn apply_post_shader(&mut self, window: &mut Window, cx: &App) {
        let config = Settings::load().post_shader;
        // Keep the live switch and the slot feeds in step; the startup path
        // comes through here before any app-level apply has run.
        settings::note_post_shader_on(config.enabled);
        set_post_shader_routes(config.routes.clone());
        set_post_shader_manual(config.manual.clone());
        if !config.enabled {
            self.clear_post_shader(window);
            // The switch being off doesn't unname the slots. Those names come
            // off the source the config points at rather than off anything
            // that's running, and the Shader page goes on showing the slots
            // as hand-set knobs while the pass is parked. So without this,
            // flipping the shader off turned every row from "bend" back into
            // "slot 0". A config pointing nowhere still leaves them bare,
            // which is the [`clear_post_shader`] case above.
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
            // A pool name that matches no entry, or a config pointing
            // nowhere. Same teardown as the switch being off: there's
            // nothing to run, and leaving the last one up would be running
            // something this look never asked for.
            Ok(None) => {
                self.clear_post_shader(window);
                return;
            }
            // The stamp still moves on, so fixing the file reloads it.
            Err(error) => {
                log::warn!("post shader: {error}");
                *POST_SHADER_ERROR.write().unwrap() = Some(error);
                self.post_shader = Some(driver);
                return;
            }
        };
        // The slot names travel with the source, so the settings window's
        // route editor names them the way a panel's does.
        *POST_SHADER_LABELS.write().unwrap() = panel::shader::slot_labels(&source);
        POST_SHADER_COVERAGE.store(
            if panel::shader::overlay(&source) {
                2
            } else {
                1
            },
            Ordering::Relaxed,
        );
        // A program binding `@cover` registers with the art the feed holds
        // right now, and the frame loop measures track changes against the
        // revision it took.
        driver.uses_cover = panel::shader::uses_cover(&source);
        if driver.uses_cover {
            driver.cover = panel::shader::poll_cover(window, cx);
        }
        driver.reads_cursor = panel::shader::reads_cursor(&source);
        // The whole program: the text splits into its passes here and its
        // images are read from wherever the source resolved from, so a
        // split or an unreadable image ends up in the same readout a naga
        // error does.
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

    /// Take the shader off this window and clear the shared readouts: the
    /// state before anything is configured, which is also where a switched
    /// off or unresolvable one ends up.
    fn clear_post_shader(&mut self, window: &mut Window) {
        if self.post_shader.take().is_some_and(|driver| driver.active) {
            window.set_post_shader(None);
        }
        *POST_SHADER_ERROR.write().unwrap() = None;
        *POST_SHADER_LABELS.write().unwrap() = Vec::new();
        POST_SHADER_COVERAGE.store(0, Ordering::Relaxed);
    }

    /// The screen shader's frame loop, run from render: re-read the file
    /// when its stamp moves (one stat a second, the pump cadence render
    /// already runs at), and while audio moves, push the pool's signals into
    /// the shader's slots (slot i takes pool signal i) and ask for the next
    /// frame. A silent hub stops the feed, which freezes the shader clock
    /// and parks the frame requests, the same self-parking discipline the
    /// visualizer panels keep.
    fn drive_post_shader(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(driver) = &mut self.post_shader else {
            return;
        };
        // The oldest open workspace handles the app-wide concerns: the
        // child sweeps and their signal feed run once, not per workspace.
        // By open serial, not the list's head: the registry reorders on
        // activation, and the app-wide role shouldn't hop windows every
        // time focus moves.
        let primary = cx
            .default_global::<WorkspaceWindows>()
            .open
            .iter()
            .min_by_key(|w| w.opened)
            .is_some_and(|w| w.handle == window.window_handle());
        if driver.checked.elapsed().as_secs_f32() > 1.0 {
            driver.checked = Instant::now();
            // Only a shader read from a file can change without an apply;
            // the pool and the inline copies come round through one.
            let moved = driver
                .path
                .as_deref()
                .is_some_and(|path| settings::file_stamp(path) != driver.stamp);
            if moved {
                // Through the app-level apply, so every shaded window
                // follows the edit rather than just this one. Never
                // prompts: the hot reload is the authoring loop.
                apply_post_shader(cx);
            } else if primary {
                // Catch child windows opened since the last apply.
                cx.defer(sweep_shaded_children);
            }
        }
        // A program using the track's art follows the track. The poll
        // costs a map read and a path compare per frame until the playing
        // file turns over; then this window re-applies with the new art,
        // and the primary re-shades the children running the same program.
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
                        // The children hold ids registered with the old
                        // art; forgotten, the sweep re-registers them and
                        // the new registration replaces the old in place.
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
        // The live check advances the hub itself, so this loop keeps the
        // clock moving on a workspace where nothing else reads a signal.
        let live = hub.live();
        // The release tail. Live goes false the moment the audio stops, but
        // a smoothed signal is still falling for a second or two after
        // that, and a shader driven by one needs those frames: without them
        // the last push is the one that sticks and the effect freezes
        // wherever it was rather than fading out.
        let settling = !live && hub.settling();
        let was_live = std::mem::replace(
            &mut self.post_shader.as_mut().expect("checked above").was_live,
            live,
        );
        let signals = post_shader_signals(&hub);
        let meta = panel::shader::meta_slots(window, cx);
        // A pass that reads the pointer keeps its frames coming while the
        // pointer counts for anything, so a paused window still plays out
        // the fade rather than leaving the light stuck wherever the cursor
        // was last seen. It parks itself: presence reaches zero a couple of
        // seconds after the hand stops, and the probe in `render` wakes the
        // window when the hand comes back.
        let cursor_live = self
            .post_shader
            .as_ref()
            .is_some_and(|driver| driver.reads_cursor)
            && meta[6] > 0.0;
        // Meta isn't audio. The theme can flip, the art tint can ease, the
        // volume can move, all while the hub is parked, and a shader
        // tuning itself to the palette has to hear about it or it keeps
        // the theme it was last pushed under until the music moves again.
        // So a changed meta counts as something to say, same as a live
        // hub. It settles by itself: the push stores what it sent, and the
        // next idle frame compares equal and goes back to sleep.
        let stale_meta = self
            .post_shader
            .as_ref()
            .is_some_and(|driver| driver.meta != meta);
        // A hub gone quiet still owes the shader one last word: without it
        // the uniforms freeze mid-song, and a paused window keeps showing
        // the play state on every repaint. The push after the last live
        // frame sends the parked signals and a meta that says stopped.
        // After that the pass sleeps until the music moves again, unless
        // the idle switch keeps its frames coming: the uniforms hold
        // still, and the frames are for the state that updates per draw,
        // which is the mouse.
        if !live && !was_live && !settling && !stale_meta {
            if run_when_idle || cursor_live {
                // The uniforms hold still, but the mouse is stored beside
                // them rather than read per draw, so an idle frame has to
                // push it across itself or the lamp freezes mid-pause.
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
            // Deferred: a window can't update its siblings from inside its
            // own render.
            cx.defer(move |cx| push_child_signals(signals, meta, cx));
        }
    }

    /// The dock area, for the settings window's Layout page: the tree
    /// view walks it and export dumps it.
    pub fn dock(&self) -> &Entity<DockArea> {
        &self.dock
    }

    /// The window's dock, then every dock a canvas in it hosts, nested ones
    /// included.
    pub(crate) fn docks(&self, cx: &App) -> Vec<Entity<DockArea>> {
        // Walks the live stack and tab entities, which follow drags the
        // DockItem tree hasn't been rebuilt for.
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
                    if let Some(docks) = composite::hosted_docks(panel, cx) {
                        out.extend(docks.into_iter().map(|(_, dock)| dock));
                    }
                }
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

    /// Whether the dock holds one panel and it's a canvas: what converting
    /// the layout leaves, so converting again would only nest it.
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

    /// In a window that is one canvas, the tab group in its first grid that a
    /// plain window would add to: the first one directly under the root
    /// split, as `layout_views` picks it, or else the first anywhere. Without
    /// it the panel lands as a tab beside the canvas and a tab strip appears
    /// over the whole window.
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

    /// Convert Layout to Canvas: asks first, since nothing takes it back. A
    /// window with nothing to convert says so instead of building a canvas
    /// around an empty grid.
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

    /// The dock's layout becomes a canvas that fills the window: one grid
    /// holding all of it, or a grid for each tab group where it shows now.
    /// The panels look the same afterwards, so a grid comes up selected with
    /// the inspector open, in design mode, or the convert reads as nothing
    /// having happened.
    fn convert_confirmed(
        &mut self,
        conversion: Conversion,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_layout_dialog(window, cx);

        // One grid keeps the layout's own weights, as any saved layout does.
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

                // A dock that hasn't painted has no bounds: the window's.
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

    /// Swap in an imported layout dump: the launch restore's checks and
    /// rebuild, on a live workspace. A dump from another version or with
    /// a non-stack root is refused, same as a stale saved layout.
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
        // Fold the outgoing layout's live dock into its working copy before
        // the swap, so switching away keeps its unsaved tweaks. Synchronous,
        // because the debounced save below would otherwise be the only
        // writer, and it dumps the incoming layout, not this one.
        self.stash_active_edits(window, cx);
        // The registry's builders capture one workspace's entities;
        // re-register so the rebuild runs against this one even after
        // another window registered over it.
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

    /// Fall a live workspace back to the blank layout: the reset a workspace
    /// bundle with no resolvable layout applies. Same swap as
    /// [`apply_layout`], but the center is the empty start and the empty
    /// hint says why it's empty, rather than a stand-in arrangement nobody
    /// arranged.
    fn apply_empty_layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Keep the outgoing layout's tweaks the same as any other swap.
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
        // The empty build has no name of its own.
        self.set_active_layout(None);
        self.save_layout_soon(window, cx);
    }

    /// Record the named preset the window is now on and copy it to settings,
    /// straight away rather than through the debounced layout save, so a
    /// workspace save right after an apply captures the right layout.
    fn set_active_layout(&mut self, name: Option<String>) {
        self.active_layout = name.clone();
        Settings::update(move |s| {
            // The layout in front of you keeps its live dock in
            // `settings.look.layout`, not the working-copy store, so clear any
            // stale copy as it becomes active.
            if let Some(name) = &name {
                s.look.layout_edits.remove(name.as_str());
            }
            s.look.active_layout = name;
        });
    }

    /// The dock's current layout as a JSON value, denoised: the shape saved
    /// into settings and written out in an exported workspace bundle. The
    /// denoise pass matters because [`serde_json::to_value`] widens the dump's
    /// f32 sizes and panel configs to f64, so a raw dump comes out with
    /// 17-digit float tails; [`denoise_f32`] snaps them back to clean numbers.
    fn dock_dump(&self, cx: &App) -> serde_json::Result<serde_json::Value> {
        let mut value = serde_json::to_value(self.dock.read(cx).dump(cx))?;
        denoise_f32(&mut value);
        Ok(value)
    }

    /// [`dock_dump`](Self::dock_dump) with each split's sizes as laid out
    /// now instead of its weights. A pinned row's weight can say more than
    /// it gets, and the converted boxes have to be the ones on screen.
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

    /// Fold this window's live dock into the active layout's working copy,
    /// the unsaved-tweaks store a later switch reads back. A window on an
    /// unnamed arrangement (the default build, a one-off import) has no name
    /// to key on, so this no-ops; its live dock is stored in
    /// `settings.look.layout` for the launch restore instead.
    fn stash_active_edits(&self, window: &Window, cx: &mut Context<Self>) {
        let Some(name) = self.active_layout.clone() else {
            return;
        };
        let Ok(dump) = self.dock_dump(cx) else {
            return;
        };
        // The current window size goes with it, read live off the window
        // rather than the debounced `settings.windows.main`, so a resize made
        // just before the switch comes back with the layout.
        let size = Some(window_size(window));
        Settings::update(move |s| {
            s.look.layout_edits.insert(name, LayoutEdit { dump, size });
        });
    }

    /// Apply a saved preset by name. Returns false when
    /// no preset has that name or its dump is one [`apply_layout`]
    /// refuses.
    pub fn apply_named_layout(
        &mut self,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.apply_named_layout_sized(name, window, cx).is_some()
    }

    /// [`Self::apply_named_layout`], saying what size it resized the window
    /// to, if it did. None when it didn't apply.
    fn apply_named_layout_sized(
        &mut self,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Option<gpui::Size<Pixels>>> {
        let settings = Settings::load();
        let preset = rox_core::settings::layouts::resolve(&settings, name)?;
        // Size to the preset by default; a working copy with its own size
        // overrides that below, so a resize made while editing comes back too.
        let mut size = preset.size;
        // Prefer the layout's working copy, the unsaved tweaks kept from the
        // last time it was in front of you, over the pristine preset. A
        // missing copy, or one an older version can no longer load, falls
        // back to the saved dump.
        let edited = settings.look.layout_edits.get(name).cloned();
        let mut applied = false;
        if let Some(edit) = &edited
            && let Ok(dump) = serde_json::from_value::<DockAreaState>(edit.dump.clone())
        {
            applied = self.apply_layout(dump, window, cx);
            // The working copy's own size wins when it has one; a copy
            // from before sizes were stored keeps the preset's.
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
        // Size the window to whichever source won above (the working copy's
        // size, or the preset's); neither having one leaves the window as is.
        // Except in a macOS fullscreen Space, where AppKit owns the frame and
        // a resize is dropped or fights the Space: swap the layout, leave the
        // frame alone. The mini toggle exits fullscreen before applying, so
        // its resize still takes. A `--window-size` launch also pins the
        // frame: preset sizes stay stored, they just don't move the window
        // that session, so every look screenshots at the flag's one size.
        let mut resized = None;
        if let Some(size) = size
            && !(cfg!(target_os = "macos") && window.is_fullscreen())
            && crate::window_size_override().is_none()
        {
            resized = Some(resize_clamped(window, size));
        }
        // A programmatic resize only shows on the next drawn frame, and gpui
        // stops pumping frames for a window that's idle and not focused.
        // Applying from the settings window leaves this one in exactly that
        // state, so the resized dock sat stale until the compositor woke it
        // on the next focus, which is why it looked gone until you tabbed
        // back. Wake it and mark it dirty so the new layout draws now.
        window.activate_window();
        window.refresh();
        Some(resized)
    }

    /// Apply a shipped or saved workspace to this window: the whole look
    /// through the shared path, then this window's dock swaps to the bundle's
    /// primary layout, or resets to the default arrangement when the bundle
    /// has no layout. The empty launcher's way to start from a vendored
    /// look; a blank window has nothing to replace, so it acts straight off
    /// the click with no confirm. The settings window's apply comes through
    /// here too, so both entry points share one flow.
    ///
    /// The workspace's files go in first. A stage that fails says so in a
    /// toast and stops the apply before anything is replaced. Returns whether
    /// the apply went ahead.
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

    /// Bring back the look the last apply replaced, through the same apply.
    /// Its shaders come back as they were and nothing is approved: code
    /// nobody agreed to stays off. The look this replaces is kept in turn,
    /// so a second restore goes back again.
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

        // One copy of the look on screen, kept before anything of it is
        // replaced, with the dock as it stands written to it first.
        self.persist(window, cx);
        crate::workspaces::keep_previous(&Settings::load());

        if let Err(e) = crate::workspaces::swap_in_files(&bundle, &origin) {
            log::warn!("workspace: applying {name:?}: {e}");
            rox_panel_api::toast::Toast::new(panel::Tone::Bad, e)
                .title(rox_i18n::t!("settings-workspace-apply-failed", name = name))
                .show(window, cx);
            return false;
        }
        // Without Shaders takes them out here, before anything reads the
        // bundle: the overlay and every panel with one on it, the pool left
        // alone. Everything downstream then applies a look that doesn't
        // have any, so there's no second reading of the choice.
        let bundle = match shaders {
            ApplyShaders::Wear => bundle,
            ApplyShaders::Skip => crate::workspaces::without_shaders(&bundle),
        };
        // What the screen shader is running right now, read before anything
        // moves: it's both the revert target for the countdown below and the
        // thing the incoming one is compared against. Resolved against the
        // pool that's still live, since that's what's actually on screen.
        let prior = Settings::load().post_shader;
        let prior_source = prior
            .enabled
            .then(|| post_shader_source(&prior).ok().flatten())
            .flatten();
        crate::workspaces::apply_look(&bundle, cx);
        // The look's signal pool replaces the live one the same wholesale
        // way; apply_look already persisted it into settings.
        self.state.signals.set_pool(bundle.signals.clone());
        rox_panel_api::signal_ui::pool_changed(cx);
        // The shader pool goes over the live one exactly the same way, and
        // apply_look persisted it in the same write. A saved bundle arrives
        // with its file bookmarks scrubbed, so anything still in the
        // shaders folder gets linked back up first; that's what keeps hot
        // reload alive across a save and reapply, and it's the one part
        // worth a second write.
        let mut pool = bundle.shaders.clone();
        if crate::workspaces::relink_ejected(&bundle.name, &mut pool) {
            settings::set_shader_pool(pool);
        } else {
            settings::note_shader_pool(pool);
        }
        // The screen shader belongs to the look too, but it's stored in the
        // machine settings rather than in the bundle apply_look wrote, so it
        // goes in here. A bundle that brings none applies as the disabled
        // default: an apply replaces the look wholesale, and leaving the old
        // shader running over a new look isn't that.
        let incoming = bundle.post_shader.clone().unwrap_or_default();
        let persist = incoming.clone();
        Settings::update(move |s| s.post_shader = persist);
        apply_post_shader(cx);
        // The backdrop shader is inside the bundle apply_look already
        // wrote, so only the cache needs the news.
        settings::note_backdrop_shader(bundle.backdrop_shader.clone());
        // A renderer it names runs only if it's already switched on here.
        settings::note_backdrop_renderer(bundle.backdrop_renderer.clone());
        // A shader that came in with the look gets the keep-or-revert window
        // a risky apply from the settings page does, but only where nothing
        // said it was coming: the confirms name the shader and the hotkey
        // that turns it off, and asking again the moment it's applied is the
        // second warning for one decision. Either way it's only a change
        // worth proving: an apply that turns the shader off, or installs the
        // same source that was already running, prompts nothing.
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
        // A whole-look swap drops the previous layout's unsaved edits along
        // with the rest of the old look (apply_look cleared the store); forget
        // the old active name too, so the apply below doesn't stash a stale
        // copy back into the freshly cleared store.
        self.active_layout = None;
        // The mini roles are cached off the file for the menubar; apply_look
        // already persisted them, this just moves the live copy.
        self.primary_layout = bundle.primary_layout.clone();
        self.mini_layout = bundle.mini_layout.clone();
        // The bundle's primary layout fills the window. A bundle without one
        // (or whose named layout no longer resolves) resets to the empty
        // layout with the fallback notice rather than leaving the previous
        // workspace's dock in place, since applying a workspace replaces the
        // look wholesale.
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

    /// The toast after an apply, with the way back to the look it replaced
    /// while one is kept.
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

    /// The live look's file changed outside rox, and this window takes the
    /// parts of it a window holds. The dock rebuilds only when the file's
    /// dump moved, and from that dump the way a launch restores it, so a
    /// palette edit never resets an arrangement.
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
            // The file already holds every layout's working copy, so the
            // outgoing dock mustn't be stashed over the one it names.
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

    /// The mini-player button's config, so the settings window can push a
    /// role change back and the menubar picks it up without a file read.
    pub fn set_mini_roles(&mut self, primary: Option<String>, mini: Option<String>) {
        self.primary_layout = primary;
        self.mini_layout = mini;
    }

    /// Whether a mini layout is assigned, the gate every mini toggle
    /// shows behind.
    pub(crate) fn mini_assigned(&self) -> bool {
        self.mini_layout.is_some()
    }

    /// Whether the window is on the mini preset, the side of the toggle that
    /// decides the glyph and which way the next click goes. Falls out of the
    /// active layout rather than a separate flag, so it's always in step with
    /// what's actually showing.
    pub(crate) fn on_mini(&self) -> bool {
        self.mini_layout.is_some() && self.active_layout == self.mini_layout
    }

    /// What the window controls show: mini assigned, on mini, and the pin as
    /// last set here.
    pub(crate) fn controls_state(&self) -> (bool, bool, bool, bool) {
        (
            self.mini_assigned(),
            self.on_mini(),
            self.pinned,
            self.bar_stands_in,
        )
    }

    /// Whether the bar a hidden menubar reveals is up with window buttons of
    /// its own, standing in for the look's.
    pub(crate) fn bar_stands_in(&self) -> bool {
        self.bar_stands_in
    }

    /// A presets-flyout pick, shared with the menu panel: build the saved
    /// panel and either put it in this window, where its kind says panels of
    /// that sort go, or open it in a window of its own. A preset deleted
    /// while the menu stood open does nothing.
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

    /// A plugin panel pick from any flyout. Resolved again here, so a plugin
    /// stopped while the menu stood open picks as a no-op.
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

    /// A catalog pick from the Window menu's panel flyout: the panel with its
    /// stock config, in a window of its own.
    pub(crate) fn open_panel_window(
        &mut self,
        def: &'static PanelDef,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let panel = (def.build)(&self.state, cx.entity().downgrade(), window, cx);
        panel::open_panel_window(panel, self.state.clone(), cx);
    }

    /// A layouts-flyout pick, shared with the menu panel: open a preset
    /// window, or stage the overwrite/apply confirm dialog.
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

    /// A workspaces-flyout pick, shared with the menu panel: stage the
    /// overwrite or apply confirm, since either replaces a whole look
    /// wholesale.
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

    /// Open the save-workspace dialog: a focused name field that Enter or the
    /// button commits into a bundle of the current look.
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

    /// Save the current look under the dialog's name as a new workspace. An
    /// empty name waits; a name already saved routes through the overwrite
    /// confirm, matching the settings window's Save Current. A shipped
    /// bundle's name saves straight through with no confirm: the new user
    /// bundle shadows it wherever names resolve, which is the expected way
    /// to fork a shipped look.
    fn commit_save_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(LayoutDialog::SaveWorkspace(input)) = &self.layout_dialog else {
            return;
        };
        let name = input.read(cx).value().trim().to_string();
        if name.is_empty() {
            return;
        }
        // Flush the live dock first. Panel config like the library's column
        // arrangement is only written to the settings file on the next layout
        // dump, so without this the bundle would capture whatever's stale on
        // disk.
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

    /// Replace the pending workspace with the current look, the confirm
    /// dialog's yes. Only user bundles get this confirm, and one deleted
    /// since the dialog opened just comes back: the write goes to the file
    /// the name picks either way.
    fn overwrite_workspace_confirmed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = match &self.layout_dialog {
            Some(LayoutDialog::ConfirmOverwriteWorkspace(name)) => name.clone(),
            _ => return,
        };
        // Flush the live dock so the overwrite captures current panel config,
        // not the stale disk copy. See commit_save_workspace.
        self.persist(window, cx);
        // The bundle's name picks its file, so an overwrite writes back over
        // the same one a first save wrote: both are the one write, and the
        // card the old file held comes along through the snapshot.
        crate::workspaces::store(&crate::workspaces::snapshot(&name, &Settings::load()));
        self.close_layout_dialog(window, cx);
    }

    /// Apply the pending workspace to this window, the confirm dialog's yes.
    /// `shaders` is the difference between the dialog's two yes buttons: the
    /// running one agrees to whatever code the bundle brought, which is the
    /// one click on this whole path that may write the approved list, and the
    /// bare one strips the shaders out of the look on the way in.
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

    /// Pick a workspace file and add it to the collection, the settings
    /// window's Import path from the menu.
    ///
    /// A bundle with shaders this machine has never agreed to run opens
    /// the apply confirm on the way in, so what arrived is read out as it
    /// arrives rather than a week later when somebody applies it.
    /// Backing out of that dialog is exactly the old behaviour: the file is
    /// saved, nothing is approved, and nothing is running it.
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

    /// The import half, for any way a file arrives: stored under a deduped
    /// name, then offered through the apply confirm. A refused file says why
    /// in a toast.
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

    /// The apply confirm for a workspace an import just stored. Always
    /// offered, whatever it holds: a file from outside never applies by
    /// itself, and the card is the only answer a double-click gets.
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

    /// The apply confirm for a catalog update that went over the file an
    /// earlier install stored: the same card and the same yeses, saying
    /// which version it was and is.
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

    /// Toggle the mini layout: on the mini preset the click goes back to the
    /// primary, on anything else it goes to the mini preset. The named preset
    /// is the whole story now, so there's no stash to restore and no separate
    /// flag to flip; whichever side we end on becomes the active layout, and
    /// the glyph follows. A missing target (no primary to return to, no mini
    /// to enter) leaves the dock where it is.
    pub(crate) fn toggle_mini(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = if self.on_mini() {
            self.primary_layout.clone()
        } else {
            self.mini_layout.clone()
        };
        let Some(name) = target else {
            return;
        };
        // On macOS the window may be in its own fullscreen Space, where
        // AppKit owns the frame: the layout's resize is dropped and the mini
        // player would come up stretched over the whole screen. Leave
        // fullscreen first and apply the layout once the exit transition has
        // finished, so the resize hits a normal window.
        #[cfg(target_os = "macos")]
        if window.is_fullscreen() {
            window.toggle_fullscreen();
            self.enter_mini_side_once(name, Window::is_fullscreen, window, cx);
            return;
        }

        // Windows and Wayland keep a window maximized through a resize: the
        // mini player came up pinned to the screen corner, still maximized,
        // and the sizes saved for the two layouts got crossed. Restore
        // first. macOS has no such state: a window there counts as maximized
        // only while its frame fills the screen.
        #[cfg(not(target_os = "macos"))]
        if window.is_maximized() {
            window.zoom_window();
            self.enter_mini_side_once(name, Window::is_maximized, window, cx);
            return;
        }

        self.enter_mini_side(&name, window, cx);
    }

    /// [`Self::enter_mini_side`] once the window has left the state `held`
    /// reports. gpui exposes no did-exit hook, so poll: the state cleared
    /// and the frame stable across two ticks means the transition is done.
    /// The cap keeps a stuck transition from swallowing the toggle.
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

    /// Swap to one side of the mini toggle, carrying the window placement
    /// with it: the layout being left keeps where it sat and its pin, and
    /// the one arriving goes back to its own. A layout with no record stays
    /// where the window is, unpinned, so a pin only ever set on the mini
    /// doesn't follow you back to a layout with no button to undo it.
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

    /// Whether the window stays above others. The window manager's answer
    /// wins where it gives one, so a pin set from its own menu shows here.
    pub(crate) fn pinned(&self, window: &Window, cx: &App) -> bool {
        placement::pinned(window, cx).unwrap_or(self.pinned)
    }

    /// Recorded against the layout straight away rather than on the way out,
    /// so the settings window's mini pin reads the same state this button
    /// sets.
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

    /// Put a just-opened window where the last one sat, pinned if it was.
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

    /// Where the window sits, for a placement record. A maximized or
    /// fullscreen frame isn't a position to come back to.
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

    /// Open the save dialog: a focused name field that Enter or the button
    /// commits into a new preset.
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

    /// Save the current arrangement under the dialog's name, a new preset or
    /// an update to one that already has that name. An empty name waits.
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
            // Committing the edits clears the working copy; the saved preset
            // is the state now.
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

    /// Replace a preset with the current arrangement and window size. The
    /// push fallback covers a preset deleted since the menu listed it.
    fn overwrite_layout(&mut self, name: &str, window: &Window, cx: &mut Context<Self>) {
        let name = name.to_string();
        let Ok(dump) = self.dock_dump(cx) else {
            return;
        };
        let size = Some(window_size(window));
        Settings::update(move |s| {
            // Overwriting is a save under the pending name; the working copy
            // it replaces is now the saved preset.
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

    /// Overwrite the pending preset with the current arrangement, the
    /// confirm dialog's yes.
    fn overwrite_confirmed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = match &self.layout_dialog {
            Some(LayoutDialog::ConfirmOverwrite(name)) => name.clone(),
            _ => return,
        };
        self.overwrite_layout(&name, window, cx);
        self.close_layout_dialog(window, cx);
    }

    /// Apply the pending preset to this window, the confirm dialog's yes.
    fn apply_confirmed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = match &self.layout_dialog {
            Some(LayoutDialog::ConfirmApply(name)) => name.clone(),
            _ => return,
        };
        self.apply_named_layout(&name, window, cx);
        self.close_layout_dialog(window, cx);
    }

    /// Ask before taking a pinned panel out of the layout, the Close entry's
    /// route when the panel is locked. The pin is there to shrug off stray
    /// clicks, so the entry asks rather than swallowing the click: a menu
    /// item that does nothing reads as broken.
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

    /// Close the pinned panel the confirm named. The lock stays what it is;
    /// this one click gets through it.
    fn close_locked_confirmed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(LayoutDialog::ConfirmCloseLocked { panel, tabs, .. }) = &self.layout_dialog else {
            return;
        };
        let panel = panel.clone();
        if let Some(tabs) = tabs.upgrade() {
            tabs.update(cx, |tabs, cx| tabs.remove_panel(panel, window, cx));
        }
        self.close_layout_dialog(window, cx);
    }

    /// Ask before moving these tracks' files to the OS trash. A selection
    /// holding anything but files of their own (a cue track, a plugin's or a
    /// server's song) is refused whole rather than trimmed, so the count in
    /// the ask is the selection the user made.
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

    /// A confirm a panel asked for. The workspace takes focus for the
    /// dialog's keys, and remembers what had it to give it back.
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

    /// Move the files the confirm named. Always the OS trash, never an
    /// unlink: a wrong click has to be something the user can take back.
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

    /// Enter and Escape while a dialog is up, and whether the key was the
    /// dialog's. Taken in the capture phase: the dialog occludes the window,
    /// so nothing under it should be seeing keys at all, and a focused search
    /// box would otherwise eat Escape on its own clear-then-dismiss ladder
    /// before the dialog ever heard it.
    ///
    /// Enter takes the yes. The two dialogs with a name field are the
    /// exception, since the input commits on its own Enter, and so is an apply
    /// that splits its yes in two: choosing between running a look's shaders
    /// and leaving them out is the whole question there, so it gets a click.
    /// On a destructive confirm Enter cancels.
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
        // Enter only while the dialog itself holds the keyboard. Tab from
        // there lands on its own buttons, and once one has focus Enter
        // belongs to it: a yes on a focused Cancel is the opposite of what
        // was asked for.
        if event.keystroke.key != "enter" || !self.dialog_focus.is_focused(window) {
            return false;
        }

        if dialog.destructive() {
            self.close_layout_dialog(window, cx);
            return true;
        }

        /// Which button Enter presses. Named rather than called straight off
        /// the dialog so the borrow above ends before the yes takes `self`.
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

    /// Drop the layout dialog and hand focus back to the workspace so the
    /// playback keys keep working.
    fn close_layout_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.layout_dialog = None;
        self._layout_input = None;

        match self.focus_before_dialog.take() {
            Some(before) => {
                window.focus(&before);

                // What had focus can be gone by now, such as the menu the
                // confirm was picked from. Then the workspace keeps the keys.
                cx.on_next_frame(window, |this, window, cx| {
                    if !this.focus.contains_focused(window, cx) {
                        window.focus(&this.focus);
                    }
                });
            }
            None => window.focus(&self.focus),
        }
        cx.notify();
        // Every save, overwrite, and apply comes through here on its way out,
        // so this is the one place that catches a workspace or layout the
        // native menu's baked-in submenus would otherwise miss. A cancel rebuilds
        // an identical bar, which costs nothing worth branching for.
        native_menu::rebuild(cx);
    }

    /// Open the quick-play modal, or close it when it's already up. The
    /// modal takes the keyboard through its search input; dismissal hands
    /// focus back to the workspace so the playback keys keep working.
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

    /// Open the go-to modal, or close it when it's already up. Nothing
    /// playing opens nothing: there's no track to move inside of, which is
    /// the same silence the bookmark and A-B keys answer with. Focus and
    /// dismissal work the way quick-play's do.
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

    /// Open the queue modal, or close it when it's already up. The queue
    /// widget calls this when no queue panel is docked, so a click always
    /// does something. A fresh queue panel each open, dropped on close; its
    /// view (columns, headings) is stored in settings, so it comes back the
    /// way it was left.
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

    /// Drop the queue modal and hand focus back to the workspace, so the
    /// playback keys keep working. The scrim's click-out and the card's
    /// Escape both come through here.
    fn close_queue_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.queue_modal = None;
        window.focus(&self.focus);
        cx.notify();
    }

    /// The window title for a playing track, split out of the refresh so the
    /// string can be checked without a window behind it.
    ///
    /// A file reads "artist - title": the artist leads because it's the part a
    /// listener scans a taskbar for. A station inverts it to "song - station",
    /// because the row that plays for hours is the station and the part that
    /// moves is the song, so the moving part goes where the eye already is.
    /// Nothing is invented: a station that hasn't announced a song yet is just
    /// its own name, and an untagged file falls back to its file name the same
    /// way the track info readout does.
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

        // The overlay writes the station's own name into the album, which is
        // the closest thing a stream has to one.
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

    /// Keep the window title on the playing track: "artist - title - rox"
    /// while something plays, the plain app name otherwise. Untagged files
    /// fall back to their file name, same as the track info readout. A
    /// station reads "song - station - rox", the song first because the
    /// station is the part that stays put while the title bar changes.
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

    /// Route OS-handed files into the shared player. The launch path
    /// (`rox song.flac` and the .desktop actions) comes through here after
    /// the window's player exists; paths are already filtered to decodable
    /// audio.
    /// Play replaces the restored session so double-clicking a file starts it;
    /// enqueue appends. The player is path-based, so files outside the library
    /// play fine.
    pub fn open_paths(
        &mut self,
        mode: rox_library::open_files::LaunchMode,
        paths: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        play_launch_paths(&self.state, mode, paths, cx);
    }

    /// Play files or tracks dropped onto the window body now, filtered to
    /// decodable audio. A drop onto the window reads as "play this", so it
    /// splices in right after the current track and jumps to it, keeping the
    /// rest of the queue behind it. Dropping onto the queue panel adds to the
    /// queue instead; that panel's own handler catches the drop first. An OS
    /// file open (the .desktop default) still replaces the session, that path
    /// runs through open_paths, not here.
    fn play_dropped(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let paths = self.open_dropped_documents(paths, window, cx);
        self.play_keys(loose_keys(paths), cx);
    }

    /// A rox document dropped on either card is opened, which lists it and
    /// asks. What's left is the audio half of the drop.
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

    /// The same for a drag out of the library, which already has keys and
    /// so never loses a cue track's number on the way over.
    fn play_keys(&mut self, keys: Vec<TrackKey>, cx: &mut Context<Self>) {
        if keys.is_empty() {
            return;
        }
        self.state
            .player
            .update(cx, |player, cx| player.play_now(keys, cx));
    }

    /// Add dropped files or tracks to the up-next queue, filtered to decodable
    /// audio. The Add to queue drop zone routes here.
    fn queue_dropped(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let paths = self.open_dropped_documents(paths, window, cx);
        self.queue_keys(loose_keys(paths), cx);
    }

    /// The same for a library drag, keys and all.
    fn queue_keys(&mut self, keys: Vec<TrackKey>, cx: &mut Context<Self>) {
        if keys.is_empty() {
            return;
        }
        self.state
            .player
            .update(cx, |player, cx| player.enqueue(keys, cx));
    }

    /// The Play now / Add to queue drop zones, shown only while an audio
    /// payload is dragged: a file from the OS (ExternalPaths) or a track from
    /// the library (PlayDrag). Other drags (panel docking, queue reorder)
    /// leave them hidden. Rendered as the top layer so a drop on a zone
    /// always lands there: an occluded window-root target misses it because
    /// the panels block the hit test.
    ///
    /// Two guards keep a slip from playing something. A library drag has to
    /// travel [`DROP_REVEAL_DISTANCE`] from where it started before the
    /// zones appear at all: gpui turns a press into a drag after two pixels,
    /// so without the gate a row grabbed for an instant would light up the
    /// whole window and the release would land somewhere. And the zones are
    /// a strip along the bottom rather than a split of the window, so the
    /// rest of the workspace is neutral: letting go there drops nothing.
    /// The backdrop dims without occluding, so a drop on a queue row still
    /// reaches the queue's own handler. An OS file drag skips the gate; it
    /// enters the window already committed.
    ///
    /// The third guard is the panels themselves. A panel that takes this
    /// drag on its body ([`rox_dock::Panel::accepts_drop`]) would never see
    /// it with a card sitting over it, so while the pointer is on one the
    /// cards go inert: they still draw, faded, but register no occlusion and
    /// no handlers, and the drop falls through to the panel. They stay drawn
    /// rather than hidden so the strip doesn't blink in and out as the
    /// pointer crosses from one panel to the next.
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

        // Asked once per frame rather than per card: it walks the dock tree.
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

    /// One drop zone card. `play_now` true plays the drop after the current
    /// track and jumps to it; false appends it to the queue. Both accept a
    /// file from the OS and a track dragged from the library. Occluded so
    /// the drop is the card's alone and never also hits what it covers.
    ///
    /// `inert` says a panel under the card has claimed the drag. The card
    /// then washes out and gives up its occlusion, its drag-over styling and
    /// its handlers, leaving the release to the hitbox below it.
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

    /// Register the OS media service over this window's state. The hand-off
    /// target when the window that owned the service closes with this one
    /// still open. The D-Bus name is per-process, so the old owner has to
    /// release it first.
    fn install_media(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.media = MediaSession::new(self.state.clone(), window, cx);
    }

    /// Hand the OS media service off this window, freeing the per-process
    /// D-Bus name. The service itself only ends when whoever takes it here
    /// drops it.
    fn take_media(&mut self) -> Option<Entity<MediaSession>> {
        self.media.take()
    }

    /// Push the play state to the tray's Play/Pause label, from the window
    /// that owns the media service so several windows don't fight over it.
    /// Gated in the tray, so player notifies don't turn into D-Bus writes.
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

    /// Debounced persist: wait out [`SAVE_DEBOUNCE`] of quiet, then dump.
    /// Replacing the task cancels the previous timer.
    pub(crate) fn save_layout_soon(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_task = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(SAVE_DEBOUNCE).await;
            this.update_in(cx, |this, window, cx| this.persist(window, cx))
                .ok();
        }));
    }

    /// Dump the dock layout and the window frame into the settings file.
    /// With several windows open the last writer wins; the file records the
    /// layout most recently touched.
    ///
    /// Except an empty one. A blank dock has nothing to restore, and writing
    /// it here takes the saved working layout down with it: open Empty
    /// Window, close it, and the next New Window comes back blank because
    /// this is what it saved. So an empty dock leaves the stored layout
    /// alone and the window frame still goes in.
    pub(crate) fn persist(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.save_task = None;
        let layout = self.dock_dump(cx).ok().filter(|_| !self.dock_is_empty(cx));
        let bounds = window.window_bounds();
        let frame = bounds.get_bounds();
        // The platform's read of the position where it has one, since X11's
        // frame origin is relative to the WM's decoration. Without one (a
        // maximized or minimized window, or KWin not having reported yet), Wayland keeps
        // the last real position rather than saving its made-up origin.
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
        // The playing track is stored as its library id, for the launch
        // restore. Nothing playing, or a file outside the library, clears
        // it: the next launch starts cold.
        let library = self.state.library.read(cx);
        let last_track = self.state.player.read(cx).now_playing().and_then(|now| {
            let id = library.id_for_key(&now.key)?;
            Some(LastTrack {
                id,
                sub: now.key.sub,
                position_secs: now.position_secs,
            })
        });
        // The whole queue goes in too, as library ids so a path change
        // doesn't break it, keeping each entry's explicit flag and the
        // audible cursor. A file outside the library drops from the order;
        // the cursor tracks the last kept entry at or before it so it stays
        // on the playing track. Everything gone (or nothing playing) clears
        // it and the single-track fallback above does the restore.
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

    /// An emptied grid selected in a canvas takes the panel, wherever its
    /// kind usually goes. Hands the panel back when no grid is the target.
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

        // The dock's own add-to-center always targets the initial tabs item,
        // but drags and closes can empty that tab panel out of the tree.
        // Add to it while it still shows, otherwise to the newest live tab
        // panel, and failing both put the original one back at the top of
        // the root stack, above the transport row.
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

    /// New audio and transport panels join the transport row as their own
    /// tab group at the end. A new group rather than a new tab, so they end
    /// up next to the transport pieces instead of hiding one. The library
    /// stays a center panel: it needs the tall area, and keeping additions
    /// on the center path preserves the recovery route when every center
    /// panel has been closed or popped out.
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
        // The row removes itself from the tree when its last group closes,
        // so put it back at the bottom of the root stack first. A no-op
        // while it's still attached: stacks skip panels they already hold.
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

    /// The search bar joins the top of the root stack as its own thin tab
    /// group across the whole window, above the center panels. A search bar
    /// reads as a strip rather than a tall tile, so it goes in sized to just
    /// its input row rather than splitting a center panel's height.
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

    /// Whether the dock shows no panels at all: every stack walked down
    /// to tab groups and all of them empty. The face an Empty Window
    /// opens with, or closing the last panel leaves behind.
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

    /// The empty dock's launcher, floated mid-window: an empty tab group
    /// renders to nothing, so without this a blank window gives no way in.
    /// The rox mark heads it, then the panel catalog, one titled section
    /// per group. The whole-look pickers are in the welcome window's
    /// quick-start tiles now; this stays the piece-by-piece way in.
    fn empty_hint(&mut self, cx: &mut Context<Self>) -> Div {
        div()
            .absolute()
            .inset_0()
            // An empty dock paints no surface of its own, so without this
            // the launcher's copy would be drawn straight onto the backdrop
            // art. The same page surface the settings pages use: opaque at
            // full surface opacity, thinning with the rest.
            .bg(palette::bg_elevated())
            // Centred while it fits. In a short window the column runs from
            // the top and scrolls, since a centred column taller than the
            // window paints up over the menubar.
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
            // A way back to the welcome window's quick-start tiles, since
            // this launcher replaced it as the empty window's face.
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
            // The absolute wrapper gives the scrollbar its bounds.
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(Scrollbar::vertical(&self.launcher_scroll)),
            )
    }

    /// The launcher's mark, catalog and help line, one centred column.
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
                            // The fallback notice: this window is
                            // empty because a layout wouldn't
                            // restore, not because the user asked.
                            // Accent rather than a status red: the
                            // app recovered, this is emphasis.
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
            // The panel catalog: one titled section per group; the
            // bare center run reads under a plain "Panels".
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
            // The running plugins after the catalog: one Plugins run
            // for those that are a single entry, and a section of its
            // own for each that branches.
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
            // Under the whole catalog: the other way back to the
            // welcome window's quick-start, spelled out for anyone who
            // read past the panels without spotting the corner info.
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

    /// The mini-player toggle, at the menubar's left edge before the menus.
    /// Shows whenever a mini layout is assigned; the glyph flips to say
    /// which way the next click goes. Built inline rather than through
    /// [`panel::icon_control`] because the swap needs the window the icon
    /// helper doesn't pass, and it reads like a menu button beside them.
    fn mini_button(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        self.mini_layout.as_ref()?;
        // The glyph says which way the click goes and the tip says it in
        // words, since two arrows pointing in and two pointing out are a
        // coin flip to anyone who hasn't clicked it before.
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

    /// The layout save/apply dialog, floated over the window on its own
    /// occluding layer. The save card sets the `SearchInput` key context
    /// so space and arrows type into the name field instead of driving
    /// playback, the search boxes' trick.
    fn layout_dialog_overlay(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let dialog = self.layout_dialog.as_ref()?;
        let destructive = dialog.destructive();
        // The dialog holds the keyboard while it's up, unless the focus has
        // already moved inside it, which Tab walking its buttons does. The
        // two dialogs with a name field are left alone: the field takes
        // focus as it opens, and it hasn't rendered here yet to be seen as
        // inside anything.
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
            // The convert's two yeses and their sentences need the room.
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
                let screen = bundle_card.screen_shader.clone();
                // Whether the yes splits in two. Code nobody has agreed to
                // splits it, and so does a look that just runs shaders,
                // however many times it's been applied before.
                let split = bundle_card.splits_apply();
                let line = |text: SharedString| {
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(text)
                };
                card
                    // The shader list and the screen shader's hotkey line both
                    // need the room; a plain apply keeps the dialogs' shared
                    // width.
                    .when(split || screen.is_some(), |d| d.w(px(380.)))
                    .child(div().child(match (update, *imported) {
                        (Some(_), _) => rox_i18n::t!(
                            "workspace-apply-updated-title",
                            name = bundle_card.name.as_str()
                        ),
                        (None, true) => rox_i18n::t!(
                            "workspace-apply-imported-title",
                            name = bundle_card.name.as_str()
                        ),
                        (None, false) => rox_i18n::t!(
                            "workspace-dialog-apply-title",
                            name = bundle_card.name.as_str()
                        ),
                    }))
                    .children(update.as_ref().map(|update| {
                        line(match update.from.is_empty() {
                            true => rox_i18n::t!(
                                "workspace-apply-updated-version",
                                to = update.to.as_str()
                            ),
                            false => rox_i18n::t!(
                                "workspace-apply-updated-versions",
                                from = update.from.as_str(),
                                to = update.to.as_str()
                            ),
                        })
                    }))
                    .children(
                        update
                            .as_ref()
                            .filter(|update| !update.notes.is_empty())
                            .map(|update| line(update.notes.clone().into())),
                    )
                    .children(bundle_card.byline.clone().map(line))
                    .children(
                        bundle_card.description.clone().map(|text| {
                            crate::enable_card::authors_words(text, "apply-card-words")
                        }),
                    )
                    .children(crate::previews::Strip::new(bundle_card.previews.clone()))
                    .children(bundle_card.needs.iter().map(crate::needs::row))
                    .children(bundle_card.heavy.clone().map(line))
                    .children(bundle_card.weight.iter().cloned().map(line))
                    .child(line(match (update, *imported) {
                        (Some(_), _) => rox_i18n::t!("workspace-apply-updated-body"),
                        (None, true) => rox_i18n::t!("workspace-apply-imported-body"),
                        (None, false) => rox_i18n::t!("workspace-apply-body"),
                    }))
                    // A screen shader covers the whole window, so it gets said
                    // before the apply rather than asked about after, and the
                    // way back off comes with it.
                    .children(screen.clone().map(line))
                    .children(screen.map(|_| {
                        kbd_line([
                            Seg::Text(rox_i18n::t!("workspace-screen-shader-hint-before")),
                            Seg::Key(chord("Shift+X")),
                            Seg::Text(rox_i18n::t!("workspace-hint-or")),
                            Seg::Key(rox_i18n::t!("menu-window")),
                            Seg::Text(rox_i18n::t!("workspace-hint-then")),
                            Seg::Key(rox_i18n::t!("menu-overlay-shader")),
                        ])
                        .text_xs()
                    }))
                    .children(shaders.clone().map(line))
                    // Shaders that came with a look are somebody else's code,
                    // so the yes that runs them says so, and the yes that
                    // doesn't is right beside it. Once they're agreed to the
                    // question is only about the look, and the line says that
                    // instead.
                    .children(split.then(|| {
                        line(if shaders.is_some() {
                            rox_i18n::t!("workspace-apply-shaders-approve-body")
                        } else {
                            rox_i18n::t!("workspace-apply-shaders-plain-body")
                        })
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .justify_end()
                            .gap(tokens::SPACE_SM)
                            .child(dialog_button(
                                if *imported {
                                    rox_i18n::t!("workspace-dialog-not-now")
                                } else {
                                    rox_i18n::t!("workspace-dialog-cancel")
                                },
                                false,
                                cx.listener(|this, _, window, cx| {
                                    this.close_layout_dialog(window, cx)
                                }),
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
                                        this.apply_workspace_confirmed(
                                            ApplyShaders::Wear,
                                            window,
                                            cx,
                                        )
                                    }),
                                )
                            })),
                    )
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
                .bg(rgba(0x00000066))
                .child(card)
                .into_any_element(),
        )
    }

    /// The queue modal: the queue panel floated over the workspace on a
    /// dimming scrim. The card occludes, so a click on it stays on the queue;
    /// a click on the scrim outside it closes, as does Escape, which bubbles
    /// up from the focused queue panel (its own key handler leaves Escape
    /// alone). Sized fixed so the queue keeps a definite height off the dock.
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

/// The occluding layer a modal floats on: the whole workspace, with the
/// modal near the top, so a click outside it dismisses without also
/// landing on whatever is underneath.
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

/// Snap every float in a serialized dock dump to the shortest decimal that
/// round-trips through f32. The dump's sizes and panel configs are all f32,
/// but [`serde_json::to_value`] widens them to f64 and bakes in the expansion
/// noise: 0.05 comes back as 0.05000000074505806, a splitter at 584.31px as
/// 584.3106079101562. Walking the value once strips that back to clean numbers
/// without touching the actual value, since f32's Display is already the
/// shortest round-tripping decimal. Integers serialize as i64/u64 and are
/// exact, so they're left alone.
pub(crate) fn denoise_f32(value: &mut serde_json::Value) {
    use serde_json::Value;
    match value {
        // Integers deserialize as i64/u64 and are exact; only widened f64s need
        // snapping, so the guard skips the integer numbers.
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

/// Resize the window to a preset's stored size, floored at the window
/// minimum. A bad or zero size in a preset would otherwise collapse the
/// window to nothing on a layout swap or mini toggle.
fn resize_clamped(window: &mut Window, size: LayoutSize) -> gpui::Size<Pixels> {
    let size = gpui::size(
        px(size.width).max(rox_core::settings::MIN_WINDOW_SIZE.width),
        px(size.height).max(rox_core::settings::MIN_WINDOW_SIZE.height),
    );
    window.resize(size);
    size
}

/// The window's content size in logical pixels, for storing with a layout
/// preset. A maximized window reports its restore size, the size the preset
/// makes sense to reopen at.
fn window_size(window: &Window) -> LayoutSize {
    let size = window.window_bounds().get_bounds().size;
    LayoutSize {
        width: size.width.into(),
        height: size.height.into(),
    }
}

/// Which side the flyout hanging off the surface at `level` should open:
/// right of its parent by default, left when the window is out of room on
/// the right, and still left while a flipped chain has room to keep going,
/// so a deep flyout never doubles back over its grandparent. `surfaces` are
/// the menu surfaces' painted bounds from the last frame, root first, one
/// per open level; the estimate stands in for the flyout's own width, which
/// is unknown until it paints. Shared by the menubar and the menu panel.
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

/// A flyout's horizontal anchor on its row, the side
/// [`flyout_leftward`] picked.
pub(crate) fn flyout_side(d: Div, leftward: bool) -> Div {
    if leftward {
        d.right_full()
    } else {
        d.left_full()
    }
}

/// A muted heading over a divider, grouping the rows below it in a dropdown.
/// `label` is an i18n key, not display text. The table that builds these
/// rows is `const` and can't call a translator, so the key travels
/// unresolved until it gets here.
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

/// A launcher row: a centered wrap of tiles.
fn tile_row() -> Div {
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_center()
        .gap(tokens::SPACE_SM)
}

/// A titled launcher block: a centered header over its wrap of tiles. The
/// headers stay muted and small so the tiles carry the weight.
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

/// A launcher tile: an icon-and-label chip that opens a panel or applies
/// a layout with one click. `signals` trails the pool's glyph, the mark
/// the menus put on the same panels.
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

/// A dialog button: the primary one reads as a filled accent control, the
/// rest as plain controls.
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
            // Or the card takes focus as the press bubbles out to it, after
            // a close handed focus back to what had it.
            window.prevent_default();
            on_click(event, window, cx);
        })
        .child(label.into())
}

impl Workspace {
    /// Scan every remembered library folder again, the Library menu's row
    /// and the menubar status area's refresh button running the same call.
    /// No guard on the folder list: [`Library::rescan`] is already a no-op
    /// with nothing to scan or a scan already out.
    pub(crate) fn rescan_library(&mut self, cx: &mut Context<Self>) {
        self.state
            .library
            .update(cx, |library, cx| library.rescan(cx));
    }

    /// Raise the start prompt for one of the analysis passes over this
    /// window. Nothing starts here; the prompt does the starting once the
    /// cost has been read.
    pub(crate) fn start_pass_prompt(&mut self, pass: pass_prompt::Pass, cx: &mut Context<Self>) {
        let library = self.state.library.clone();
        pass_prompt::raise(self, pass, library, cx);
    }

    /// Open the duplicate finder, the same window the health window's
    /// duplicates tile opens.
    pub(crate) fn open_duplicates(&mut self, cx: &mut Context<Self>) {
        crate::duplicates::open(
            self.state.library.clone(),
            self.state.thumbs.clone(),
            self.state.now_art.clone(),
            cx,
        );
    }

    /// Open the genre tagger, the same window the health window's genre
    /// tile opens.
    pub(crate) fn open_genre_tagger(&mut self, cx: &mut Context<Self>) {
        crate::genre_tagger::open(self.state.clone(), cx);
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::integrations::frames::frame_begins(window, cx);

        // The screen shader's hot reload and signal feed run off the render
        // loop; it keeps its own frame requests going while audio moves.
        self.drive_post_shader(window, cx);
        // A hidden menubar comes back while alt is held, and stays while a
        // dropdown is open so releasing alt can't strand one barless.
        let menubar_hidden = settings::hide_menubar();
        // A pin from the last time the bar was hidden has nothing to hold up
        // once the bar is docked again.
        if !menubar_hidden {
            self.menubar_pinned = false;
            self.menubar_touched = false;
        }
        // Alt reveals the hidden bar, but Alt+drag is the compositor's
        // window move/resize; suppress the reveal while a button is down so
        // the overlay is never in front of the drag. An open menu keeps
        // it up regardless (that press landed on a menu, not a drag), and so
        // does a double-tap pin, which is the way to click the bar without a
        // modifier changing what the click means.
        let menubar_revealed = self.menubar_pinned
            || self.menubar_keys
            || self.open_menu.is_some()
            || self.menu_root
            || (window.modifiers().alt && !self.pointer_down);
        // The window controls observe this to step aside, and a notify made
        // while the window draws is dropped, so it goes on the next turn.
        let stands_in = menubar_hidden
            && menubar_revealed
            && !cfg!(target_os = "macos")
            && !settings::os_decorations();
        if stands_in != self.bar_stands_in {
            self.bar_stands_in = stands_in;
            let me = cx.entity_id();
            cx.defer(move |cx| cx.notify(me));
        }
        // Every panel in this window renders under its player's art tint,
        // and the window claims the one widget theme while it holds focus.
        let player = self.state.player.entity_id();
        palette::note_focus(player, window.is_window_active(), cx);
        let dock_empty = self.dock_is_empty(cx);
        // The close this window's own titlebar runs when it has one: the
        // same teardown the OS close button gets, so shutting the last
        // window still quits and takes its children with it.
        let weak = cx.weak_entity();
        let close = move |_: &gpui::MouseDownEvent, window: &mut Window, cx: &mut App| {
            // Deferred for the reason the window controls panel defers: the
            // teardown persists the layout, and dumping reads every panel
            // while this one is mid-render.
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
                // The armed menubar carries `MenuNav` so the playback bindings
                // let go of space and the arrows: bindings beat key listeners,
                // so the capture handler below would never see them otherwise.
                // Same carve-out a focused search box and a live type-ahead
                // phrase get.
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
                    // The window's dock first, then the docks inside canvases.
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
                // Escape backs out of a zoomed panel. A raw listener, not a
                // binding: bindings win over key listeners, and the escape
                // ladders (search boxes, quick-play) are listeners that stop
                // propagation, so a binding here would steal their escape.
                // This runs last in the bubble, so it only sees what they let
                // through.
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
                // Any keystroke under a held Alt makes it a chord rather than
                // the tap that pins the bar. Captured so a panel eating the key
                // can't hide it; bare modifiers arrive as a modifiers change,
                // not a keystroke, so Alt itself never gets here. The same
                // capture is where the armed menubar takes its keys, ahead of
                // every panel's own listener.
                .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    this.cancel_alt_tap();
                    // The dialog goes first: it sits over the menubar too, so
                    // an armed bar behind it doesn't get to answer for it.
                    if this.dialog_key(event, window, cx) || this.menu_key(event, window, cx) {
                        cx.stop_propagation();
                    }
                }))
                // Quit bypasses the window close hook, so dump the layout and
                // frame here or a pending debounce and any window move since
                // the last save are lost.
                .on_action(cx.listener(|this, _: &Quit, window, cx| {
                    this.persist(window, cx);
                    cx.quit();
                }))
                // Alt reveals a hidden menubar, so modifier flips repaint. Gated
                // on the setting so the common case stays free of repaints. The
                // tap tracking runs either way, since the bar can be hidden
                // between the two taps.
                .on_modifiers_changed(cx.listener(|this, event: &ModifiersChangedEvent, _, cx| {
                    this.note_modifiers(event.modifiers, cx);
                    if settings::hide_menubar() {
                        cx.notify();
                    }
                }))
                // Track the mouse button in the capture phase so the
                // alt-revealed bar can duck a window move/resize drag. Capture
                // beats the occluding overlay and any panel that eats the
                // press; only the alt-reveal path cares, so repaint just there.
                .capture_any_mouse_down(cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                    // A press under a held Alt is a drag, not a tap.
                    this.cancel_alt_tap();
                    // A press anywhere but the bar itself is the user going
                    // back to the app, so the pin has done its job. The bar
                    // is full width at the top, so the height is the whole
                    // test. A dropdown occludes the body, so a press on one
                    // never gets here; a pick does this itself.
                    if event.position.y > px(MENU_BAR_H) {
                        this.unpin_menubar(cx);
                        // The pointer taking over ends the keyboard's turn,
                        // so the letters and the cursor go with it.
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
                // A compositor-driven Alt+drag can swallow the release, leaving
                // the flag stuck down. Any later move with no button held
                // reconciles it, so the next Alt press reveals the bar again.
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
                // The app font cascades from here into the menubar, dock, and
                // every panel; a panel's own font override layers over it in
                // the themed wrapper. None follows the platform default.
                .when_some(settings::app_font(), |d, font| d.font_family(font))
                // The backdrop paints first, under the menubar and dock; how
                // much shows through is the surfaces' call (ADR 10's strength
                // scalar).
                .children(self.backdrop.layer(&self.state.now_art, window, cx))
                // The screen shader's cursor watch. It has to be registered
                // from a paint, and the driver above runs in render, so a
                // probe that draws nothing does it. Without it a pass
                // that faded its cursor effect out and parked its frames
                // waits for something else to dirty the window before it
                // notices the hand is back on the mouse.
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
                        // The hint floats over the dock area only, so it
                        // never covers the menubar or the overlays below.
                        .when(dock_empty, |d| d.child(self.empty_hint(cx))),
                )
                // A hidden bar floats over the dock while revealed, so the
                // layout never shifts under it. After the dock child so it
                // paints on top; occlude keeps its clicks off what it covers.
                .when(menubar_hidden && menubar_revealed, |d| {
                    d.child(
                        div()
                            // Stateful for the hover below, which clears a
                            // pinned bar.
                            .id("menubar-reveal")
                            .absolute()
                            .top_0()
                            .left_0()
                            .right_0()
                            .occlude()
                            // A pinned bar clears itself once the pointer has
                            // been over it and left again.
                            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                                this.note_menubar_hover(*hovered, cx);
                            }))
                            // Its own near-solid surface, whatever the look's:
                            // it floats over the look's drawing.
                            .child(palette::floored(|| self.menubar(true, window, cx))),
                    )
                })
                // The quick-play modal floats over everything on an occluding
                // layer, so a click outside it dismisses without also landing
                // on whatever is underneath. Not deferred: it's the last
                // child so it already paints on top, and the search box's
                // suggestion popover defers itself; gpui panics on a
                // defer_draw inside a deferred draw. `overlay_phase` buys
                // the rest of that deal: painting last puts it over the
                // dock's primitives, but a panel's region shader pass runs at
                // the end of the frame and would swallow it, so it has to
                // record in the same draw-order range menus and tooltips do.
                .when_some(self.quick_play.clone(), |d, modal| {
                    d.child(overlay_phase(float_modal(modal)))
                })
                // The go-to modal floats the same way, in the same spot.
                .when_some(self.goto.clone(), |d, modal| {
                    d.child(overlay_phase(float_modal(modal)))
                })
                // The layout save/apply dialog floats over everything, same as
                // quick-play and for the same reasons: last child, not deferred.
                .children(self.layout_dialog_overlay(window, cx).map(overlay_phase))
                // The pass start prompt the Library menu raises, floated the
                // same way and for the same reasons.
                .children(pass_prompt::overlay(self, window, cx).map(overlay_phase))
                // The queue modal floats the same way, last so it paints over
                // the dock.
                .children(self.queue_modal_overlay(cx).map(overlay_phase))
                // The Play now / Add to queue drop zones. Last child so they
                // go on top of every panel, which also makes them the topmost
                // hitbox: an occluded workspace-root drop target would miss the
                // drop entirely (panels block the hit test).
                .children(self.drop_zones_overlay(window, cx).map(overlay_phase))
                // The layer paints in the overlay phase on its own.
                .children(rox_panel_api::toast::layer(window, cx))
                .into_any_element();
            // A workspace window that asked the compositor for its frame and
            // didn't get one draws its own, the way the child windows do.
            // Asking to go bare (OS Decorations, off) is left alone: that
            // layout has the window controls panel for this.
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

    /// A row with just the three tags the title reads; the rest is what an
    /// untagged file resolves to anyway.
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

    /// The title bar: artist first for a file, song first for a station,
    /// and the file name when there is nothing tagged to say.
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

        // No artist to lead with, so the title stands alone.
        assert_eq!(
            super::Workspace::window_title(&file, false, Some(&tags("So What", "", ""))),
            "So What - rox"
        );

        // Nothing tagged at all: the file names itself.
        assert_eq!(
            super::Workspace::window_title(&file, false, None),
            "So What - rox"
        );

        // A station, the overlay already applied: the song leads and the
        // station holds the second slot the artist has on a file.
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

        // Nothing announced yet, so the row's own title (the station name)
        // is the whole of it. Nothing is invented to fill the second slot.
        assert_eq!(
            super::Workspace::window_title(&station, true, Some(&tags("Jazz FM", "", ""))),
            "Jazz FM - rox"
        );
    }

    /// Every id [`super::keymap_command`] hands back has to be one the
    /// keymap registry actually knows, or the row silently loses its
    /// shortcut instead of failing anywhere visible.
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

    /// The Library menu is the one menu whose rows are all one keymap
    /// group, and the group is what the Keymap page draws them under. A row
    /// that lands in Windows instead shows up nowhere near the rest of the
    /// library's operations, which is the whole thing this menu fixed.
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

    /// Every Library row survives the native bar's round trip through a
    /// string. A row that encodes and decodes to something else is a macOS
    /// menu pick that quietly runs the wrong thing.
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
            // The rows that go through their own bound action encode to
            // None on purpose, so the native bar can draw their shortcut.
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

    /// The same round trip for every plain row on every menu. The design
    /// mode row once encoded to an id nothing decoded, so the macOS pick did
    /// nothing.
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

    /// The five sleep rows are the only Playback rows that encode a
    /// payload into their command id, so the native bar's round trip is
    /// where a mistyped prefix would show up: a pick that decoded to the
    /// wrong duration would quietly stop playback at the wrong minute.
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
        // The exact f64 expansions serde_json::to_value produces from f32
        // sizes and configs, the way they landed in saved layouts.
        let mut v = json!({
            "sizes": [584.3106079101562f64, 429.8237609863281f64],
            "config": {
                "cap_gravity": 0.05000000074505806f64,
                "line_spacing": 1.899999976158142f64,
            },
        });
        denoise_f32(&mut v);
        // Re-serialized, the numbers read as their clean f32 form.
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
        // Integers deserialize as i64/u64, so nothing is touched.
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

    /// Overwrites and the trash default to Cancel; an apply keeps Enter as
    /// yes.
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

    /// A hub with one band signal, read once so the engine has a slot
    /// to read. Silent: what's being checked here is which path fills the
    /// slots, and a route reads its Quiet end at silence, which makes the
    /// two paths tell themselves apart with no audio at all.
    fn silent_hub() -> (SignalHub, u64) {
        let hub = SignalHub::with_feed(Vec::new(), Arc::new(AudioFeed::new()));
        let (id, _) = hub.add(
            Source::Band {
                lo: 30.0,
                hi: 120.0,
            },
            0.0,
        );
        // The first read steps the engine, which is what gives the band its slot.
        assert!(
            hub.value(id).is_some(),
            "the first read should give the band a slot"
        );
        (hub, id)
    }

    /// Both paths in one test: they share a process-wide static, and two
    /// tests setting it would race each other in the same binary.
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
        // The route's Quiet end, which the pool-order feed has no way to
        // produce: it can only ever hand a slot the signal's own value.
        assert!(
            (signals[3] - 0.5).abs() < 1e-4,
            "slot 3 should read the route's quiet end, got {}",
            signals[3]
        );
        // And slot 0 no longer takes pool signal 0 just for being first.
        assert_eq!(signals[0], 0.0);

        // A route pointing at a signal the pool never held leaves its
        // slot alone rather than falling back to the pool order.
        set_post_shader_routes(vec![Route {
            enabled: true,
            signal: id + 99,
            target: panel::shader::slot_target(1),
            from: 0.5,
            to: 1.0,
            ..Route::default()
        }]);
        assert_eq!(post_shader_signals(&hub), [0.0; panel::shader::SLOTS]);

        // Hand-set values, the panel rule on the app-wide list: they stand
        // where nothing else fills the slot, and a route wins while it's there.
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

        // And the legacy pool-order feed steps around a hand-set slot:
        // pool signal 0 reads silent zero, which would overwrite the knob
        // without the skip.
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

    /// The screen shader's images resolve from wherever its text came
    /// from, so the resolve hands both back together rather than leaving
    /// each driver to work the origin out again.
    #[test]
    fn the_post_program_carries_where_its_source_came_from() {
        // The cache alone, so a test run leaves no agreement behind in the
        // settings file.
        settings::note_approved(&panel::shader::fingerprint(SOURCE));

        // Inline, the way a shader arrives inside a look: detached, since
        // nothing on this machine holds what it might declare.
        let inline = PostShaderConfig {
            source: SOURCE.to_string(),
            ..PostShaderConfig::default()
        };
        assert_eq!(
            post_shader_program(&inline).expect("inline resolves"),
            Some((SOURCE.to_string(), ProgramCtx::detached()))
        );

        // A name wins over the inline copy, and the images then come out of
        // the pool entry.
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
        // And a name that matches no entry is nothing to run, images or not.
        settings::note_shader_pool(Vec::new());
        assert_eq!(
            post_shader_program(&named).expect("a miss isn't an error"),
            None
        );

        // A file, whose folder is where its images are looked for.
        let dir = std::env::temp_dir().join("rox-post-shader-origin");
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
