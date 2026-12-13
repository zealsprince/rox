//! Panels closed this session, newest last, so Undo can put one back where it was. The list lives
//! in memory only and is never saved.
//!
//! A close from a tab group arrives through `rox_dock::on_panel_closed`, a slot emptied in a
//! container through `hosted_removed`, and a pop-out window closed with its panel through
//! `window_closed`. A panel swapped for another through Replace arrives through `replaced`, and
//! Undo swaps it back while the replacement still holds its place. A restore rebuilds the panel
//! from its dump through the panel registry, the way a layout loads, so whatever gates a panel (a
//! renderer's approval) still decides.

use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{AnyWindowHandle, App, EntityId, Global, WeakEntity, Window, actions};
use rox_dock::{Closed, DockArea, PanelRegistry, PanelState, PanelView, Placed, TabPanel};
use rox_panel_api::panel::{self, Tone};
use rox_panel_api::toast::Toast;

use super::{dock_back_home, with_front_workspace};

actions!(rox, [ReopenClosedPanel]);

pub(crate) const KEEP: usize = 10;

pub(crate) type Refill = Rc<dyn Fn(Arc<dyn PanelView>, &mut Window, &mut App) -> bool>;

enum Entry {
    Docked(Closed),
    Hosted {
        state: PanelState,
        window: AnyWindowHandle,
        dock: WeakEntity<DockArea>,
        refill: Refill,
    },
    Window(PanelState),
    Replaced {
        by: EntityId,
        window: AnyWindowHandle,
        swapped: Swapped,
    },
}

/// Where a replaced panel sat, and where it goes when its replacement has left that place.
pub(crate) enum Swapped {
    /// A tab: back at its old index, as a closed tab comes back.
    Tab(WeakEntity<TabPanel>, Closed),
    /// An arrangement's slot: back where Dock Back would take it.
    Hosted(PanelState, WeakEntity<DockArea>),
}

impl Swapped {
    fn state(&self) -> &PanelState {
        match self {
            Swapped::Tab(_, closed) => &closed.state,
            Swapped::Hosted(state, _) => state,
        }
    }

    fn dock(&self) -> WeakEntity<DockArea> {
        match self {
            Swapped::Tab(_, closed) => closed.dock.clone(),
            Swapped::Hosted(_, dock) => dock.clone(),
        }
    }
}

impl Entry {
    fn state(&self) -> &PanelState {
        match self {
            Entry::Docked(closed) => &closed.state,
            Entry::Hosted { state, .. } | Entry::Window(state) => state,
            Entry::Replaced { swapped, .. } => swapped.state(),
        }
    }
}

#[derive(Default)]
struct History(VecDeque<Entry>);

impl Global for History {}

pub(crate) fn init(cx: &mut App) {
    rox_dock::on_panel_closed(cx, |closed, cx| push(Entry::Docked(closed), cx));

    // Deferred: the key dispatch that brings this here holds the focused window mid-update.
    cx.on_action(|_: &ReopenClosedPanel, cx| cx.defer(reopen_last));
}

fn push(entry: Entry, cx: &mut App) {
    let history = &mut cx.default_global::<History>().0;
    history.push_back(entry);
    while history.len() > KEEP {
        history.pop_front();
    }
}

pub(crate) fn hosted_removed(
    state: PanelState,
    window: AnyWindowHandle,
    dock: WeakEntity<DockArea>,
    refill: Refill,
    cx: &mut App,
) {
    push(
        Entry::Hosted {
            state,
            window,
            dock,
            refill,
        },
        cx,
    );
}

pub(crate) fn window_closed(state: PanelState, cx: &mut App) {
    push(Entry::Window(state), cx);
}

/// `by` is the panel that took the replaced one's place.
pub(crate) fn replaced(by: EntityId, window: AnyWindowHandle, swapped: Swapped, cx: &mut App) {
    push(
        Entry::Replaced {
            by,
            window,
            swapped,
        },
        cx,
    );
}

pub(crate) fn reopen_last(cx: &mut App) {
    let Some(entry) = cx.default_global::<History>().0.pop_back() else {
        return;
    };
    let name = panel::display_name(&entry.state().panel_name).to_string();

    match entry {
        Entry::Docked(closed) => reopen_docked(closed, name, cx),

        Entry::Hosted {
            state,
            window,
            dock,
            refill,
        } => {
            let refilled = window.update(cx, |_, window, cx| {
                let panel = build(&state, dock, window, cx);
                if refill(panel.clone(), window, cx) {
                    None
                } else {
                    Some(panel)
                }
            });

            match refilled {
                Ok(None) => {}
                Ok(Some(panel)) => {
                    dock_back_home(panel, cx);
                    tell(window, Moved::Home, &name, cx);
                }
                Err(_) => rebuild_home(state, name, cx),
            }
        }

        Entry::Window(state) => with_front_workspace(cx, move |ws, window, cx| {
            let panel = build(&state, ws.dock.downgrade(), window, cx);
            panel::pop_out_view(panel, ws.state.clone(), cx);
        }),

        Entry::Replaced {
            by,
            window,
            swapped,
        } => {
            let back = window.update(cx, |_, window, cx| swap_back(by, &swapped, window, cx));

            match (back, swapped) {
                (Ok(Ok(())), _) => {}
                (Ok(Err(_)), Swapped::Tab(_, closed)) => reopen_docked(closed, name, cx),
                (Ok(Err(Some(panel))), Swapped::Hosted(..)) => {
                    dock_back_home(panel, cx);
                    tell(window, Moved::Home, &name, cx);
                }
                (Ok(Err(None)) | Err(_), swapped) => {
                    rebuild_home(swapped.state().clone(), name, cx)
                }
            }
        }
    }
}

fn reopen_docked(closed: Closed, name: String, cx: &mut App) {
    let window = closed.window;
    let placed = window.update(cx, |_, window, cx| closed.restore(window, cx));

    match placed {
        Ok(Ok(Placed::Exact)) => {}
        Ok(Ok(Placed::Nearby)) => tell(window, Moved::Nearby, &name, cx),
        Ok(Err(panel)) => {
            dock_back_home(panel, cx);
            tell(window, Moved::Home, &name, cx);
        }
        Err(_) => rebuild_home(closed.state, name, cx),
    }
}

/// Puts the replaced panel back in its replacement's place, and the replacement goes unrecorded.
/// `Err` when the replacement has left that place, with the panel if one was built for it.
fn swap_back(
    by: EntityId,
    swapped: &Swapped,
    window: &mut Window,
    cx: &mut App,
) -> Result<(), Option<Arc<dyn PanelView>>> {
    let tabs = match swapped {
        Swapped::Tab(tabs, _) => {
            let tabs = tabs.upgrade().filter(|tabs| {
                tabs.read(cx)
                    .panels()
                    .iter()
                    .any(|held| held.view().entity_id() == by)
            });
            match tabs {
                Some(tabs) => Some(tabs),
                None => return Err(None),
            }
        }
        Swapped::Hosted(..) => None,
    };

    let panel = {
        let _nesting = crate::composite::Nesting::enter(crate::composite::level(by, cx));
        build(swapped.state(), swapped.dock(), window, cx)
    };
    let back = match tabs {
        Some(tabs) => tabs
            .update(cx, |tabs, cx| {
                tabs.replace_panel(by, panel.clone(), window, cx)
            })
            .is_some(),
        None => crate::composite::replace_hosted(by, panel.clone(), cx),
    };
    if back { Ok(()) } else { Err(Some(panel)) }
}

/// The window it was closed in is gone too, so it goes where Dock Back would take it.
fn rebuild_home(state: PanelState, name: String, cx: &mut App) {
    with_front_workspace(cx, move |ws, window, cx| {
        let panel = build(&state, ws.dock.downgrade(), window, cx);
        dock_back_home(panel, cx);
        moved_toast(Moved::Home, &name).show(window, cx);
    });
}

fn build(
    state: &PanelState,
    dock: WeakEntity<DockArea>,
    window: &mut Window,
    cx: &mut App,
) -> Arc<dyn PanelView> {
    PanelRegistry::build_panel(&state.panel_name, dock, state, &state.info, window, cx).into()
}

#[derive(Clone, Copy)]
enum Moved {
    Nearby,
    Home,
}

fn moved_toast(moved: Moved, name: &str) -> Toast {
    let message = match moved {
        Moved::Nearby => rox_i18n::t!("panel-reopen-nearby", panel = name),
        Moved::Home => rox_i18n::t!("panel-reopen-home", panel = name),
    };
    Toast::new(Tone::Info, message)
}

fn tell(window: AnyWindowHandle, moved: Moved, name: &str, cx: &mut App) {
    moved_toast(moved, name).post(window, cx);
}

#[cfg(test)]
pub(crate) fn len(cx: &App) -> usize {
    cx.try_global::<History>()
        .map_or(0, |history| history.0.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn the_list_keeps_only_the_newest(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            for n in 0..KEEP + 3 {
                let state = PanelState {
                    panel_name: format!("kept-{n}"),
                    ..PanelState::default()
                };
                window_closed(state, cx);
            }
            assert_eq!(len(cx), KEEP);

            let history = &cx.global::<History>().0;
            assert_eq!(history.front().unwrap().state().panel_name, "kept-3");
            assert_eq!(
                history.back().unwrap().state().panel_name,
                format!("kept-{}", KEEP + 2)
            );
        });
    }

    #[gpui::test]
    fn undo_with_nothing_closed_does_nothing(cx: &mut gpui::TestAppContext) {
        cx.update(reopen_last);
        cx.update(|cx| assert_eq!(len(cx), 0));
    }
}
