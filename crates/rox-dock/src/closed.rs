//! rox addition: what a closed panel leaves behind, and putting it back.
//!
//! `TabPanel::remove_panel` captures the panel's dump and its seat (the group, the tab index and
//! every split that empties with it) before it detaches, and hands that to the app's hook. A move
//! (`move_panel_out`) captures nothing. The app keeps the history; this module only knows the tree.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{AnyWindowHandle, App, AppContext as _, Axis, EntityId, Global, WeakEntity, Window};

use crate::resizable::Shares;
use crate::{DockArea, PanelRegistry, PanelState, PanelView, StackPanel, TabPanel};

/// One split the panel sat in: where its branch was and what the split's shares were.
#[derive(Clone)]
pub struct Seat {
    stack: WeakEntity<StackPanel>,
    ix: usize,
    axis: Axis,
    shares: Shares,
}

#[derive(Clone)]
pub struct Closed {
    pub state: PanelState,
    pub window: AnyWindowHandle,
    pub dock: WeakEntity<DockArea>,
    tabs: WeakEntity<TabPanel>,
    tab_ix: usize,
    /// Innermost first. The first is the group's own split; the rest emptied along with it.
    seats: Vec<Seat>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placed {
    Exact,
    Nearby,
}

type Hook = Rc<dyn Fn(Closed, &mut App)>;

struct ClosedHook(Hook);

impl Global for ClosedHook {}

pub fn on_panel_closed(cx: &mut App, hook: impl Fn(Closed, &mut App) + 'static) {
    cx.set_global(ClosedHook(Rc::new(hook)));
}

pub(crate) fn report(closed: Closed, cx: &mut App) {
    let Some(hook) = cx.try_global::<ClosedHook>().map(|hook| hook.0.clone()) else {
        return;
    };
    hook(closed, cx);
}

thread_local! {
    static UNRECORDED: Cell<bool> = const { Cell::new(false) };
}

/// For a removal that isn't a close, like a preset swapping a panel for a new one.
pub fn unrecorded<R>(f: impl FnOnce() -> R) -> R {
    let was = UNRECORDED.with(|flag| flag.replace(true));
    let out = f();
    UNRECORDED.with(|flag| flag.set(was));
    out
}

pub(crate) fn recording() -> bool {
    !UNRECORDED.with(Cell::get) && !crate::panel_moving()
}

impl TabPanel {
    /// Runs before the detach, inside this group's update, so it reads only the splits above.
    pub(crate) fn capture_close(
        &self,
        panel: &Arc<dyn PanelView>,
        tabs: WeakEntity<TabPanel>,
        window: &Window,
        cx: &App,
    ) -> Option<Closed> {
        let view = panel.view();
        let tab_ix = self.panels.iter().position(|p| p.view() == view)?;
        let goes = self.panels.len() == 1
            && !(crate::is_nested_area(self.dock_area().entity_id(), cx) && self.is_last_panel(cx));

        let mut seats = Vec::new();
        let mut child = tabs.entity_id();
        let mut emptied = goes;
        let mut stack = self.parent_stack();
        while let Some(split) = stack {
            let read = split.read(cx);
            let Some(ix) = read
                .panels
                .iter()
                .position(|p| p.view().entity_id() == child)
            else {
                break;
            };
            seats.push(Seat {
                stack: split.downgrade(),
                ix,
                axis: read.axis,
                shares: read.shares(cx),
            });

            emptied = emptied && read.panels.len() == 1 && read.parent.is_some();
            if !emptied {
                break;
            }
            child = split.entity_id();
            stack = read.parent();
        }

        Some(Closed {
            state: panel.dump(cx),
            window: window.window_handle(),
            dock: self.dock_area(),
            tabs,
            tab_ix,
            seats,
        })
    }
}

impl Closed {
    pub fn panel_name(&self) -> &str {
        &self.state.panel_name
    }

    pub fn build(&self, window: &mut Window, cx: &mut App) -> Arc<dyn PanelView> {
        PanelRegistry::build_panel(
            &self.state.panel_name,
            self.dock.clone(),
            &self.state,
            &self.state.info,
            window,
            cx,
        )
        .into()
    }

    /// Puts the panel back into its own dock, as near its seat as the tree still allows. `Err`
    /// hands the panel back when nothing of the seat is left in the tree.
    pub fn restore(&self, window: &mut Window, cx: &mut App) -> Result<Placed, Arc<dyn PanelView>> {
        let panel = self.build(window, cx);
        let Some(dock) = self.dock.upgrade() else {
            return Err(panel);
        };
        let root = dock.read(cx).items().view();

        if let Some(tabs) = self.tabs.upgrade()
            && in_tree(&root, tabs.entity_id(), cx)
        {
            let len = tabs.read(cx).panels.len();
            let ix = self.tab_ix.min(len);
            tabs.update(cx, |tabs, cx| tabs.insert_panel_at(panel, ix, window, cx));
            return Ok(if ix == self.tab_ix {
                Placed::Exact
            } else {
                Placed::Nearby
            });
        }

        let found = self.seats.iter().enumerate().find_map(|(at, seat)| {
            let stack = seat.stack.upgrade()?;
            in_tree(&root, stack.entity_id(), cx).then_some((at, stack))
        });
        let Some((at, stack)) = found else {
            return Err(panel);
        };

        let weak_dock = dock.downgrade();
        let group = cx.new(|cx| TabPanel::new(None, weak_dock.clone(), window, cx));
        group.update(cx, |group, cx| group.add_panel(panel, window, cx));

        // Rebuild the splits that emptied with the panel, each holding only this branch.
        let mut branch: Arc<dyn PanelView> = Arc::new(group);
        for seat in &self.seats[..at] {
            let axis = seat.axis;
            let split = cx.new(|cx| StackPanel::new(axis, window, cx));
            split.update(cx, |split, cx| {
                split.add_panel(branch.clone(), None, weak_dock.clone(), window, cx)
            });
            branch = Arc::new(split);
        }

        let seat = &self.seats[at];
        let fits = seat.ix <= stack.read(cx).panels.len();
        let size = seat.shares.size(seat.ix);
        let shared = stack.update(cx, |stack, cx| {
            stack.insert_panel_before(branch, seat.ix, size, weak_dock, window, cx);
            stack.restore_shares(&seat.shares, cx)
        });

        Ok(if fits && shared {
            Placed::Exact
        } else {
            Placed::Nearby
        })
    }
}

fn in_tree(node: &Arc<dyn PanelView>, id: EntityId, cx: &App) -> bool {
    let view = node.view();
    if view.entity_id() == id {
        return true;
    }

    if let Ok(stack) = view.clone().downcast::<StackPanel>() {
        return stack
            .read(cx)
            .panels
            .iter()
            .any(|child| in_tree(child, id, cx));
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_suppressed_removal_records_nothing() {
        assert!(recording());
        let inside = unrecorded(|| unrecorded(recording) || recording());
        assert!(!inside, "off inside, nested or not");
        assert!(recording(), "back on after");
    }
}
