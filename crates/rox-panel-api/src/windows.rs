use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::sync::RwLock;

use gpui::{
    AnyWeakEntity, AnyWindowHandle, App, FocusHandle, Global, KeyDownEvent, SharedString, Window,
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

/// gpui has no `get_title` off macOS, so every title goes through [`set_window_title`].
static WINDOW_TITLES: RwLock<BTreeMap<u64, String>> = RwLock::new(BTreeMap::new());

static TITLE_TAGS: RwLock<BTreeMap<u64, String>> = RwLock::new(BTreeMap::new());

/// On Wayland only a post-open set reaches the compositor.
pub fn set_window_title(window: &mut Window, title: &str) {
    let id = window.window_handle().window_id().as_u64();
    match TITLE_TAGS.read().unwrap().get(&id) {
        Some(tag) => window.set_window_title(&format!("{title}{tag}")),
        None => window.set_window_title(title),
    }
    WINDOW_TITLES.write().unwrap().insert(id, title.to_string());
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

#[cfg(test)]
mod tests {
    use super::{Escape, escape};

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
}
