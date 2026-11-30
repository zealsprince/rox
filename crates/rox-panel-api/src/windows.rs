use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::sync::RwLock;

use gpui::{AnyWeakEntity, AnyWindowHandle, App, Global, SharedString, Window};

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
