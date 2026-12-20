use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::sync::RwLock;
use std::time::Duration;

use gpui::{
    AnyWeakEntity, AnyWindowHandle, App, Bounds, FocusHandle, Global, KeyDownEvent, Pixels, Point,
    SharedString, Size, Task, Window, point, px,
};

use crate::panel::AppState;

#[derive(Default)]
pub struct WorkspaceWindows {
    pub open: Vec<OpenWorkspace>,
    pub next_opened: u64,
}

pub struct OpenWorkspace {
    pub handle: AnyWindowHandle,
    pub workspace: AnyWeakEntity,
    pub state: AppState,
    pub opened: u64,
}

impl Global for WorkspaceWindows {}

pub fn note_activated(handle: AnyWindowHandle, cx: &mut App) {
    let open = &mut cx.default_global::<WorkspaceWindows>().open;
    if let Some(ix) = open.iter().position(|w| w.handle == handle) {
        let entry = open.remove(ix);
        open.insert(0, entry);
    }
}

pub fn front_workspace(cx: &mut App) -> Option<(AnyWindowHandle, AppState)> {
    cx.default_global::<WorkspaceWindows>()
        .open
        .iter()
        .find(|w| w.workspace.is_upgradable())
        .map(|w| (w.handle, w.state.clone()))
}

/// A switch between two rox windows deactivates one before the other activates, and on Wayland
/// the two arrive as separate events. The check waits this long so the switch never reads as rox
/// going to the background.
const FOREGROUND_SETTLE: Duration = Duration::from_millis(150);

struct ForegroundCheck(#[allow(dead_code)] Task<()>);

impl Global for ForegroundCheck {}

/// Keeps `visuals::in_background` true while no rox window is active. Every rox window has a
/// gpui-component `Root` at its base, so watching each new one reaches them all.
pub fn follow_foreground(cx: &mut App) {
    cx.observe_new::<gpui_component::Root>(|_, window, cx| {
        if let Some(window) = window {
            cx.observe_window_activation(window, |_, _, cx| check_foreground(cx))
                .detach();
        }
    })
    .detach();
}

fn check_foreground(cx: &mut App) {
    let check = cx.spawn(async move |cx| {
        cx.background_executor().timer(FOREGROUND_SETTLE).await;

        cx.update(|cx| {
            let front = cx.windows().into_iter().any(|handle| {
                handle
                    .update(cx, |_, window, _| window.is_window_active())
                    .unwrap_or(false)
            });
            rox_core::settings::visuals::set_in_background(!front, cx);
        })
        .ok();
    });

    cx.set_global(ForegroundCheck(check));
}

/// gpui has no `get_title` off macOS, so every title goes through [`set_window_title`].
static WINDOW_TITLES: RwLock<BTreeMap<u64, String>> = RwLock::new(BTreeMap::new());

static TITLE_TAGS: RwLock<BTreeMap<u64, String>> = RwLock::new(BTreeMap::new());

/// The most a title takes, its tag included. A title travels as one Wayland message, which
/// libwayland caps at 4096 bytes: a 4083 byte title fits, one more drops the connection.
const TITLE_BYTES: usize = 1024;

/// Titles carry track tags and stream titles, text from outside: a NUL in one panics gpui's
/// Wayland call.
pub fn clean_title(title: &str) -> String {
    rox_package::text::single_line(title, TITLE_BYTES)
}

/// On Wayland only a post-open set reaches the compositor. The cleaned title is the one kept,
/// so the fallback strip and `rox ctl windows` show what the compositor got.
pub fn set_window_title(window: &mut Window, title: &str) {
    let id = window.window_handle().window_id().as_u64();
    let tag = TITLE_TAGS.read().unwrap().get(&id).cloned();

    let (sent, kept) = titled(title, tag.as_deref());
    window.set_window_title(&sent);
    WINDOW_TITLES.write().unwrap().insert(id, kept);
}

/// What the compositor gets and what's kept. The tag goes on after the cut, since KWin finds
/// the window by it.
fn titled(title: &str, tag: Option<&str>) -> (String, String) {
    let room = TITLE_BYTES.saturating_sub(tag.map_or(0, str::len));
    let title = rox_package::text::single_line(title, room);

    match tag {
        Some(tag) => (format!("{title}{tag}"), title),
        None => (title.clone(), title),
    }
}

pub fn set_title_tag(window: &mut Window, tag: Option<String>) {
    let id = window.window_handle().window_id().as_u64();
    match tag {
        Some(tag) => TITLE_TAGS.write().unwrap().insert(id, tag),
        None => TITLE_TAGS.write().unwrap().remove(&id),
    };

    let title = window_title(id).unwrap_or_default();
    set_window_title(window, &title);
}

pub fn window_title(id: u64) -> Option<String> {
    WINDOW_TITLES.read().unwrap().get(&id).cloned()
}

#[derive(Default)]
struct TitleSources(HashMap<u64, Rc<dyn Fn() -> SharedString>>);

impl Global for TitleSources {}

pub fn set_window_title_with(
    window: &mut Window,
    title: impl Fn() -> SharedString + 'static,
    cx: &mut App,
) {
    let id = window.window_handle().window_id().as_u64();
    set_window_title(window, &title());
    cx.default_global::<TitleSources>()
        .0
        .insert(id, Rc::new(title));
}

pub fn retitle(cx: &mut App) {
    let sources = std::mem::take(&mut cx.default_global::<TitleSources>().0);
    let mut kept = HashMap::new();

    for handle in cx.windows() {
        let id = handle.window_id().as_u64();
        let Some(title) = sources.get(&id) else {
            continue;
        };

        let text = title();
        if handle
            .update(cx, |_, window, _| set_window_title(window, &text))
            .is_ok()
        {
            kept.insert(id, title.clone());
        }
    }

    cx.default_global::<TitleSources>().0.extend(kept);
}

type CloseHook = Rc<dyn Fn(&mut Window, &mut App) -> bool>;

#[derive(Default)]
struct CloseHooks(HashMap<u64, CloseHook>);

impl Global for CloseHooks {}

/// The hook runs on the OS close button and on every in-app [`close`]; `false` keeps the window.
pub fn on_close(
    window: &Window,
    cx: &mut App,
    hook: impl Fn(&mut Window, &mut App) -> bool + 'static,
) {
    let id = window.window_handle().window_id().as_u64();
    let hook: CloseHook = Rc::new(hook);

    // A window closed by a button of its own never runs its hook, so its entry would stay.
    let open: Vec<u64> = cx
        .windows()
        .iter()
        .map(|open| open.window_id().as_u64())
        .collect();
    let hooks = &mut cx.default_global::<CloseHooks>().0;
    hooks.retain(|id, _| open.contains(id));
    hooks.insert(id, hook.clone());

    // gpui runs the should-close callback only for the OS close, never for remove_window.
    window.on_window_should_close(cx, move |window, cx| closing(id, &hook, window, cx));
}

/// Closes a window from inside the app the way its OS close button would.
pub fn close(window: &mut Window, cx: &mut App) {
    let id = window.window_handle().window_id().as_u64();
    let hook = cx.default_global::<CloseHooks>().0.get(&id).cloned();
    let goes = hook.is_none_or(|hook| closing(id, &hook, window, cx));

    if goes {
        window.remove_window();
    }
}

fn closing(id: u64, hook: &CloseHook, window: &mut Window, cx: &mut App) -> bool {
    let goes = hook(window, cx);
    if goes {
        cx.default_global::<CloseHooks>().0.remove(&id);
    }
    goes
}

#[derive(Debug, PartialEq)]
enum Escape {
    Close,
    LeaveField,
}

fn escape(key: &str, modified: bool, in_text_field: bool) -> Option<Escape> {
    if key != "escape" || modified {
        return None;
    }

    if in_text_field {
        Some(Escape::LeaveField)
    } else {
        Some(Escape::Close)
    }
}

/// From a window root's key down, so every control inside has had Escape first.
pub fn close_on_escape(
    event: &KeyDownEvent,
    root: &FocusHandle,
    window: &mut Window,
    cx: &mut App,
) {
    // A text field passes on an Escape it doesn't use, and its typed value would go with the window.
    let in_text_field = window
        .context_stack()
        .iter()
        .any(|context| context.contains("Input"));

    let keys = &event.keystroke;
    match escape(&keys.key, keys.modifiers.modified(), in_text_field) {
        Some(Escape::LeaveField) => {
            cx.stop_propagation();
            window.focus(root);
        }

        Some(Escape::Close) => {
            cx.stop_propagation();
            close(window, cx);
        }

        None => {}
    }
}

/// Used when no display is known yet, which is every Wayland launch: gpui reads the outputs only
/// once its event loop runs. Vulkan guarantees 4096 as the smallest surface limit, so a window
/// this size opens on any GPU at scale 1, and up to scale 4 on the common 16384 limit.
const UNKNOWN_DISPLAY_LIMIT: Size<Pixels> = Size {
    width: px(4096.),
    height: px(4096.),
};

/// Caps a window size to the largest display on each axis before the window opens. A size past
/// the GPU's surface limit makes the swapchain panic, and a saved one does it on every launch.
pub fn fit_to_displays(size: Size<Pixels>, cx: &App) -> Size<Pixels> {
    let displays = cx.displays();

    cap_size(
        size,
        displays.iter().map(|display| display.work_area().size),
    )
}

/// Where a window has to go for all of it to show, or None where it already does. Windows only:
/// the other systems' window managers do this themselves.
pub fn pulled_into_view(bounds: Bounds<Pixels>, cx: &App) -> Option<Point<Pixels>> {
    if !cfg!(target_os = "windows") {
        return None;
    }

    let areas: Vec<_> = cx.displays().iter().map(|d| d.work_area()).collect();
    inside(bounds, &areas)
}

fn inside(bounds: Bounds<Pixels>, areas: &[Bounds<Pixels>]) -> Option<Point<Pixels>> {
    let overlap = |area: &Bounds<Pixels>| {
        let shared = area.intersect(&bounds).size;
        f32::from(shared.width.max(px(0.))) * f32::from(shared.height.max(px(0.)))
    };
    let area = areas
        .iter()
        .max_by(|a, b| overlap(a).total_cmp(&overlap(b)))?;

    // The top left wins where the window is larger than the area, so the caption stays in reach.
    let origin = point(
        bounds
            .origin
            .x
            .min(area.right() - bounds.size.width)
            .max(area.origin.x),
        bounds
            .origin
            .y
            .min(area.bottom() - bounds.size.height)
            .max(area.origin.y),
    );

    (origin != bounds.origin).then_some(origin)
}

fn cap_size(size: Size<Pixels>, displays: impl IntoIterator<Item = Size<Pixels>>) -> Size<Pixels> {
    // A display that reports no area yet says nothing about the limit.
    let limit = displays
        .into_iter()
        .filter(|d| d.width > px(0.) && d.height > px(0.))
        .reduce(|a, b| a.max(&b))
        .unwrap_or(UNKNOWN_DISPLAY_LIMIT);

    size.min(&limit)
}

#[cfg(test)]
mod tests {
    use super::{Escape, TITLE_BYTES, cap_size, escape, inside, titled};
    use gpui::{Bounds, Pixels, point, px, size};

    fn area(x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
        Bounds {
            origin: point(px(x), px(y)),
            size: size(px(width), px(height)),
        }
    }

    #[test]
    fn a_window_over_the_taskbar_moves_up() {
        let desktop = [area(0., 0., 1280., 752.)];

        assert_eq!(
            inside(area(0., 45., 1160., 740.), &desktop),
            Some(point(px(0.), px(12.)))
        );
        assert_eq!(inside(area(60., 0., 1160., 752.), &desktop), None);
    }

    #[test]
    fn a_window_larger_than_the_desktop_keeps_its_caption_in_reach() {
        let desktop = [area(0., 40., 1280., 760.)];

        assert_eq!(
            inside(area(-20., 100., 1400., 900.), &desktop),
            Some(point(px(0.), px(40.)))
        );
    }

    #[test]
    fn a_window_stays_on_the_monitor_it_covers_most() {
        let monitors = [area(0., 0., 1920., 1032.), area(1920., 0., 2560., 1392.)];

        assert_eq!(
            inside(area(1800., 900., 1200., 700.), &monitors),
            Some(point(px(1920.), px(692.)))
        );
    }

    #[test]
    fn a_saved_size_past_every_display_is_cut_to_the_largest() {
        let displays = vec![size(px(1920.), px(1080.)), size(px(1080.), px(1920.))];

        assert_eq!(
            cap_size(size(px(17000.), px(5000.)), displays),
            size(px(1920.), px(1920.))
        );
    }

    #[test]
    fn a_size_that_fits_is_left_alone() {
        let displays = vec![size(px(2560.), px(1440.))];

        assert_eq!(
            cap_size(size(px(1280.), px(720.)), displays),
            size(px(1280.), px(720.))
        );
    }

    #[test]
    fn with_no_display_known_the_safe_limit_applies() {
        let empty = vec![size(px(0.), px(0.))];

        assert_eq!(
            cap_size(size(px(40000.), px(900.)), empty),
            size(px(4096.), px(900.))
        );
        assert_eq!(
            cap_size(size(px(1e9), px(1e9)), Vec::new()),
            size(px(4096.), px(4096.))
        );
    }

    #[test]
    fn a_bare_escape_closes_the_window() {
        assert_eq!(escape("escape", false, false), Some(Escape::Close));
    }

    #[test]
    fn a_text_field_gives_up_focus_before_the_window_closes() {
        assert_eq!(escape("escape", false, true), Some(Escape::LeaveField));
    }

    #[test]
    fn other_keys_and_chords_leave_the_window_open() {
        assert_eq!(escape("escape", true, false), None);
        assert_eq!(escape("w", false, false), None);
    }

    #[test]
    fn a_title_with_a_nul_or_a_break_reaches_the_compositor_as_one_clean_line() {
        let (sent, kept) = titled("Gen - NUL\0HERE - rox", None);
        assert_eq!(sent, "Gen - NUL HERE - rox");
        assert_eq!(kept, sent);

        let (sent, _) = titled("CTRL\nBELL\u{7} - rox", Some(" [rox:7]"));
        assert_eq!(sent, "CTRL BELL - rox [rox:7]");
    }

    #[test]
    fn a_long_title_is_cut_and_keeps_its_tag_whole() {
        let long = format!("Gen - {} - rox", "A".repeat(6_000));

        let (sent, kept) = titled(&long, None);
        assert_eq!(sent.len(), TITLE_BYTES);
        assert_eq!(kept, sent);

        let tag = " [rox:4294967297]";
        let (sent, kept) = titled(&long, Some(tag));
        assert_eq!(sent.len(), TITLE_BYTES);
        assert!(sent.ends_with(tag));
        assert_eq!(format!("{kept}{tag}"), sent);
    }
}
