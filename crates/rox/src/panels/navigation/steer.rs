//! The view commands, and how they find the Navigation they act on. A window can hold several:
//! a key goes to the one last focused or used, a mouse button to the one under the pointer,
//! `show_view` to whichever holds a view by that name, the last used first, and a pin to the
//! last used one with a Pinned block.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    AnyWindowHandle, App, Context, Entity, EntityId, Global, SharedString, Subscription,
    WeakEntity, Window, actions,
};
use rox_dock::{DockArea, PanelView, StackPanel, TabPanel};
use rox_panel_api::windows::WorkspaceWindows;

use super::NavigationPanel;
use crate::composite;

actions!(
    rox,
    [
        ViewBack,
        ViewForward,
        NextView,
        PrevView,
        ToggleNavigationFold
    ]
);

/// Shows the view by that name, in whichever Navigation of the window holds one.
#[derive(Clone, Default, PartialEq, Eq, gpui::Action)]
#[action(namespace = rox, no_json)]
pub(crate) struct ShowView {
    pub(crate) name: String,
}

pub fn init(cx: &mut App) {
    cx.on_action(|_: &ViewBack, cx| {
        on_target(cx, |nav, window, cx| nav.step_history(true, window, cx))
    });
    cx.on_action(|_: &ViewForward, cx| {
        on_target(cx, |nav, window, cx| nav.step_history(false, window, cx))
    });
    cx.on_action(|_: &NextView, cx| on_target(cx, |nav, window, cx| nav.step_view(1, window, cx)));
    cx.on_action(|_: &PrevView, cx| on_target(cx, |nav, window, cx| nav.step_view(-1, window, cx)));
    cx.on_action(|_: &ToggleNavigationFold, cx| {
        on_target(cx, |nav, _, cx| {
            nav.toggle_fold(cx);
            true
        })
    });

    cx.on_action(|show: &ShowView, cx| {
        let name = show.name.clone();
        in_front_window(cx, move |window, cx| {
            show_view_named(&name, window, cx);
        });
    });
}

/// Deferred: a window already on the update stack refuses another update.
fn in_front_window(cx: &mut App, f: impl FnOnce(&mut Window, &mut App) + 'static) {
    cx.defer(move |cx| {
        let Some((handle, _)) = rox_panel_api::windows::front_workspace(cx) else {
            return;
        };
        let _ = handle.update(cx, |_, window, cx| f(window, cx));
    });
}

fn on_target(
    cx: &mut App,
    f: impl FnOnce(&mut NavigationPanel, &mut Window, &mut Context<NavigationPanel>) -> bool + 'static,
) {
    in_front_window(cx, move |window, cx| {
        if let Some(nav) = keyboard_target(window, cx) {
            nav.update(cx, |nav, cx| f(nav, window, cx));
        }
    });
}

/// Shows `name` in the window's Navigations, the last used first. False when none holds it.
pub(crate) fn show_view_named(name: &str, window: &mut Window, cx: &mut App) -> bool {
    let Some(nav) = holding(name, window, cx) else {
        return false;
    };

    nav.update(cx, |nav, cx| nav.show_view(name, window, cx))
}

fn holding(name: &str, window: &Window, cx: &App) -> Option<Entity<NavigationPanel>> {
    let navs = in_window(window.window_handle(), cx, None);
    let holds = |nav: &Entity<NavigationPanel>| nav.read(cx).view_names().iter().any(|n| n == name);

    last_used(&navs, window, cx)
        .filter(|nav| holds(nav))
        .or_else(|| navs.into_iter().find(|nav| holds(nav)))
}

fn keyboard_target(window: &Window, cx: &App) -> Option<Entity<NavigationPanel>> {
    let navs = in_window(window.window_handle(), cx, None);
    last_used(&navs, window, cx).or_else(|| navs.into_iter().next())
}

/// A panel walking the window from inside its own update, where reading itself panics. The walk
/// takes the docks it holds from here instead.
pub(crate) struct Here {
    pub(crate) id: EntityId,
    pub(crate) docks: Vec<Entity<DockArea>>,
}

/// The window's Navigations in the order the docks hold them, nested ones after their host.
pub(crate) fn in_window(
    window: AnyWindowHandle,
    cx: &App,
    here: Option<&Here>,
) -> Vec<Entity<NavigationPanel>> {
    let Some(workspace) = crate::workspace::workspace_for_handle(window, cx)
        .and_then(|workspace| workspace.upgrade())
    else {
        return Vec::new();
    };

    let mut walk = Walk {
        here,
        docks: vec![workspace.read(cx).dock().clone()],
        out: Vec::new(),
    };
    let mut ix = 0;
    while ix < walk.docks.len() {
        let root = walk.docks[ix].read(cx).items().view();
        walk.node(&root, cx);
        ix += 1;
    }
    walk.out
}

struct Walk<'a> {
    here: Option<&'a Here>,
    docks: Vec<Entity<DockArea>>,
    out: Vec<Entity<NavigationPanel>>,
}

impl Walk<'_> {
    fn node(&mut self, node: &Arc<dyn PanelView>, cx: &App) {
        let view = node.view();
        if let Ok(stack) = view.clone().downcast::<StackPanel>() {
            for child in stack.read(cx).panels() {
                self.node(child, cx);
            }
            return;
        }

        if let Ok(tabs) = view.downcast::<TabPanel>() {
            for panel in tabs.read(cx).panels() {
                self.panel(panel, cx);
            }
        }
    }

    /// A canvas holds whole docks, walked after this one.
    fn panel(&mut self, panel: &Arc<dyn PanelView>, cx: &App) {
        if let Some(here) = self.here.filter(|here| here.id == panel.view().entity_id()) {
            self.docks.extend(here.docks.iter().cloned());
            return;
        }

        if let Ok(nav) = panel.view().downcast::<NavigationPanel>() {
            self.out.push(nav);
        }
        if let Some(docks) = composite::hosted_docks(panel, cx) {
            self.docks.extend(docks.into_iter().map(|(_, dock)| dock));
        }
        for child in composite::hosted_children(panel, cx)
            .into_iter()
            .flatten()
            .flatten()
        {
            self.panel(&child, cx);
        }
    }
}

/// The Navigations a button in `own` reaches: its own window's, or the front workspace
/// window's when `own` holds no workspace, as a popped-out panel's doesn't. A press makes its
/// own workspace window the front one, so `show_view` lands where this looked.
fn reached(own: AnyWindowHandle, cx: &App, here: Option<&Here>) -> Vec<Entity<NavigationPanel>> {
    let open: Vec<AnyWindowHandle> = cx
        .try_global::<WorkspaceWindows>()
        .map(|windows| {
            windows
                .open
                .iter()
                .filter(|w| w.workspace.is_upgradable())
                .map(|w| w.handle)
                .collect()
        })
        .unwrap_or_default();

    match reach(own, &open) {
        Some(window) => in_window(window, cx, here),
        None => Vec::new(),
    }
}

/// `open` is the workspace windows, the front one first.
fn reach(own: AnyWindowHandle, open: &[AnyWindowHandle]) -> Option<AnyWindowHandle> {
    open.iter()
        .find(|handle| **handle == own)
        .or(open.first())
        .copied()
}

/// The views showing in the Navigations a button in `own` reaches, one per Navigation.
pub(crate) fn showing(own: AnyWindowHandle, cx: &App, here: Option<&Here>) -> Vec<SharedString> {
    reached(own, cx, here)
        .iter()
        .filter_map(|nav| {
            nav.read(cx)
                .active_view()
                .map(|name| SharedString::from(name.to_string()))
        })
        .collect()
}

/// Every view name the Navigations a button in `own` reaches hold, once each, for a picker.
pub(crate) fn view_names(own: AnyWindowHandle, cx: &App, here: Option<&Here>) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for nav in reached(own, cx, here) {
        for name in nav.read(cx).view_names() {
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names
}

// ── Which Navigation a key reaches ──

/// Each window's Navigations by when they were last used, the latest first.
#[derive(Default)]
struct LastUsed(HashMap<AnyWindowHandle, Vec<WeakEntity<NavigationPanel>>>);

impl Global for LastUsed {}

/// Notes `nav` as the one a key reaches in its window.
pub(crate) fn note_used(nav: &Entity<NavigationPanel>, window: &Window, cx: &mut App) {
    let handle = window.window_handle();
    let id = nav.entity_id();
    let held = cx
        .try_global::<LastUsed>()
        .and_then(|used| used.0.get(&handle))
        .and_then(|recent| recent.first())
        .is_some_and(|weak| weak.entity_id() == id);
    if held {
        return;
    }

    let used = &mut cx.default_global::<LastUsed>().0;
    used.retain(|_, recent| {
        recent.retain(|weak| weak.upgrade().is_some());
        !recent.is_empty()
    });
    let recent = used.entry(handle).or_default();
    recent.retain(|weak| weak.entity_id() != id);
    recent.insert(0, nav.downgrade());
}

/// The last used of `navs`. One closed since, though Undo keeps it alive, isn't among them.
fn last_used(
    navs: &[Entity<NavigationPanel>],
    window: &Window,
    cx: &App,
) -> Option<Entity<NavigationPanel>> {
    let weak = cx
        .try_global::<LastUsed>()?
        .0
        .get(&window.window_handle())?
        .first()?;
    navs.iter()
        .find(|nav| nav.entity_id() == weak.entity_id())
        .cloned()
}

/// `navs` with the most recently used first, then the ones never used in dock order.
fn by_use(
    navs: Vec<Entity<NavigationPanel>>,
    window: &Window,
    cx: &App,
) -> Vec<Entity<NavigationPanel>> {
    let recent: Vec<EntityId> = cx
        .try_global::<LastUsed>()
        .and_then(|used| used.0.get(&window.window_handle()))
        .map(|recent| recent.iter().map(|weak| weak.entity_id()).collect())
        .unwrap_or_default();

    let mut navs = navs;
    navs.sort_by_key(|nav| {
        recent
            .iter()
            .position(|id| *id == nav.entity_id())
            .unwrap_or(usize::MAX)
    });
    navs
}

/// Where "Pin to Navigation" pins: the last used Navigation with a Pinned block.
pub(crate) fn pin_target(window: &Window, cx: &App) -> Option<Entity<NavigationPanel>> {
    by_use(in_window(window.window_handle(), cx, None), window, cx)
        .into_iter()
        .find(|nav| nav.read(cx).deck.config.has_block(super::Block::Pins))
}

// ── Telling buttons a view changed ──

/// Taking the global mutably is the notification: gpui wakes the observers off the borrow.
#[derive(Default)]
pub(crate) struct ViewsChanged;

impl Global for ViewsChanged {}

pub(crate) fn views_changed(cx: &mut App) {
    let _ = cx.default_global::<ViewsChanged>();
}

/// Redraws a panel whose buttons follow the view showing.
pub(crate) fn observe_views<V: 'static>(cx: &mut Context<V>) -> Subscription {
    cx.observe_global::<ViewsChanged>(|_, cx| cx.notify())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    #[gpui::test]
    fn a_button_reaches_its_own_workspace_window_or_else_the_front_one(cx: &mut TestAppContext) {
        let mut window = || {
            cx.add_empty_window()
                .update(|window, _| window.window_handle())
        };
        let (front, back, popped) = (window(), window(), window());
        let open = [front, back];

        assert!(
            reach(back, &open) == Some(back),
            "its own window, front or not"
        );
        assert!(
            reach(popped, &open) == Some(front),
            "a popped-out panel's window has no Navigations of its own"
        );
        assert!(reach(popped, &[]).is_none());
    }
}
