//! The view commands, and how they find the Navigation they act on. A window can hold several:
//! a key goes to the one last focused or used, a mouse button to the one under the pointer,
//! `show_view` and a jump that names a view to whichever holds a view by that name, the last
//! used first. Where no Navigation holds one, both take a panel in a tab instead ([`super::tabs`]).
//! A pin goes to the last used one with a Pinned block.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    AnyWindowHandle, App, Context, Entity, EntityId, Global, SharedString, Subscription,
    WeakEntity, Window, actions,
};
use rox_dock::{DockArea, PanelView, StackPanel, TabPanel};
use rox_panel_api::panel::AppState;
use rox_panel_api::windows::WorkspaceWindows;

use super::NavigationPanel;
use super::tabs::{self, Named};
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

/// Shows the view by that name, in whichever Navigation of the window holds one, or else the
/// panel in a tab that goes by it.
#[derive(Clone, Default, PartialEq, Eq, gpui::Action)]
#[action(namespace = rox, no_json)]
pub(crate) struct ShowView {
    pub(crate) name: String,
}

/// Shows the view by that name, then jumps to the playing track in it.
#[derive(Clone, Default, PartialEq, Eq, gpui::Action)]
#[action(namespace = rox, no_json)]
pub(crate) struct JumpToPlayingIn {
    pub(crate) view: String,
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
        in_front_window(cx, move |_, window, cx| {
            show_view_named(&name, window, cx);
        });
    });

    cx.on_action(|jump: &JumpToPlayingIn, cx| {
        let view = jump.view.clone();
        in_front_window(cx, move |state, window, cx| {
            jump_in_view(&view, state, window, cx)
        });
    });
}

/// Nothing playing leaves the view alone, and a name nothing in the window has leaves the plain
/// jump.
/// The switch and the jump land in one update, so the view's first frame has the track in place.
fn jump_in_view(name: &str, state: &AppState, window: &mut Window, cx: &mut App) {
    if state.player.read(cx).now_playing().is_none() {
        return;
    }

    let Some(nav) = holding(name, window, cx) else {
        let raised = tabs::raise(name, window, cx).map(|raised| {
            let panels = tabs::ids(&raised, cx);
            (panels, raised.opening)
        });
        state.jumps.update(cx, |jumps, cx| match raised {
            Some((panels, opening)) => jumps.jump_within(panels, opening, cx),
            None => jumps.jump(cx),
        });
        return;
    };

    let opening = nav.read(cx).active_view() != Some(name);
    nav.update(cx, |nav, cx| nav.show_view(name, window, cx));

    let Some(view) = nav.read(cx).deck.active().cloned() else {
        return;
    };
    let panels = panels_under(&view, cx);
    state
        .jumps
        .update(cx, |jumps, cx| jumps.jump_within(panels, opening, cx));
}

/// Deferred: a window already on the update stack refuses another update.
fn in_front_window(cx: &mut App, f: impl FnOnce(&AppState, &mut Window, &mut App) + 'static) {
    cx.defer(move |cx| {
        let Some((handle, state)) = rox_panel_api::windows::front_workspace(cx) else {
            return;
        };
        let _ = handle.update(cx, |_, window, cx| f(&state, window, cx));
    });
}

fn on_target(
    cx: &mut App,
    f: impl FnOnce(&mut NavigationPanel, &mut Window, &mut Context<NavigationPanel>) -> bool + 'static,
) {
    in_front_window(cx, move |_, window, cx| {
        if let Some(nav) = keyboard_target(window, cx) {
            nav.update(cx, |nav, cx| f(nav, window, cx));
        }
    });
}

/// Whether the Navigation a key reaches has a view to go back to, and one to go forward to. None
/// where the window has no Navigation.
pub(crate) fn steps(window: &Window, cx: &App) -> Option<(bool, bool)> {
    let nav = keyboard_target(window, cx)?;
    let history = &nav.read(cx).deck.history;

    Some((history.can_back(), history.can_forward()))
}

/// Shows `name` in the window's Navigations, the last used first, or brings up the tab that goes
/// by it. False when the window has neither.
pub(crate) fn show_view_named(name: &str, window: &mut Window, cx: &mut App) -> bool {
    let Some(nav) = holding(name, window, cx) else {
        return tabs::raise(name, window, cx).is_some();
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
        panels: Vec::new(),
        out: Vec::new(),
    };
    walk.through_docks(cx);
    walk.out
}

/// `view` and every panel it hosts, a canvas's docks included.
pub(super) fn panels_under(view: &Arc<dyn PanelView>, cx: &App) -> Vec<EntityId> {
    let mut walk = Walk {
        here: None,
        docks: Vec::new(),
        panels: Vec::new(),
        out: Vec::new(),
    };
    walk.panel(view, cx);
    walk.through_docks(cx);
    walk.panels
}

struct Walk<'a> {
    here: Option<&'a Here>,
    docks: Vec<Entity<DockArea>>,
    panels: Vec<EntityId>,
    out: Vec<Entity<NavigationPanel>>,
}

impl Walk<'_> {
    /// Takes the docks in turn, with those a dock adds on the way.
    fn through_docks(&mut self, cx: &App) {
        let mut ix = 0;
        while ix < self.docks.len() {
            let root = self.docks[ix].read(cx).items().view();
            self.node(&root, cx);
            ix += 1;
        }
    }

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

        self.panels.push(panel.view().entity_id());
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
    match reached_window(own, cx) {
        Some(window) => in_window(window, cx, here),
        None => Vec::new(),
    }
}

fn reached_window(own: AnyWindowHandle, cx: &App) -> Option<AnyWindowHandle> {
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

    reach(own, &open)
}

/// `open` is the workspace windows, the front one first.
fn reach(own: AnyWindowHandle, open: &[AnyWindowHandle]) -> Option<AnyWindowHandle> {
    open.iter()
        .find(|handle| **handle == own)
        .or(open.first())
        .copied()
}

/// The views showing in the Navigations a button in `own` reaches, one per Navigation, and the
/// panels on screen.
pub(crate) fn showing(own: AnyWindowHandle, cx: &App, here: Option<&Here>) -> Vec<SharedString> {
    let mut showing: Vec<SharedString> = reached(own, cx, here)
        .iter()
        .filter_map(|nav| {
            nav.read(cx)
                .active_view()
                .map(|name| SharedString::from(name.to_string()))
        })
        .collect();
    if let Some(window) = reached_window(own, cx) {
        showing.extend(tabs::showing(window, cx));
    }
    showing
}

/// Every view name the Navigations a button in `own` reaches hold, once each, then the panels in
/// its window's tabs, for a picker.
pub(crate) fn view_names(own: AnyWindowHandle, cx: &App, here: Option<&Here>) -> Vec<Named> {
    let mut names: Vec<Named> = Vec::new();
    for nav in reached(own, cx, here) {
        for name in nav.read(cx).view_names() {
            if !names.iter().any(|held| held.name == name) {
                names.push(Named::view(name));
            }
        }
    }
    if let Some(window) = reached_window(own, cx) {
        tabs::add_names(window, &mut names, cx);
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
