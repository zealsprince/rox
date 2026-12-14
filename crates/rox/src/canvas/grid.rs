//! The dump lives in the item's `dock`, never `PanelState.children`, or it restores twice.

use std::sync::Arc;

use gpui::{App, AppContext as _, Context, Entity, Subscription, Window};
use rox_dock::{DockArea, DockAreaState, DockEvent, PanelInfo, PanelView, StackPanel};
use serde_json::Value;

use crate::canvas::{Depth, Nesting};
use crate::panels::canvas::CanvasPanel;
use crate::workspace::{LAYOUT_VERSION, empty_center};
use rox_panel_api::panel::AppState;

pub(crate) struct Grid {
    pub area: Entity<DockArea>,
    _changed: Subscription,
}

pub(crate) fn usable(dump: &Value) -> Option<DockAreaState> {
    serde_json::from_value::<DockAreaState>(dump.clone())
        .ok()
        .filter(|dump| {
            dump.version == Some(LAYOUT_VERSION)
                && matches!(dump.center.info, PanelInfo::Stack { .. })
        })
}

pub(crate) fn restore(
    id: &str,
    dump: &Value,
    depth: Depth,
    state: &AppState,
    window: &mut Window,
    cx: &mut Context<CanvasPanel>,
) -> Option<Grid> {
    let Some(dump) = usable(dump) else {
        log::warn!("canvas: keeping grid {id} as saved, its dock dump doesn't restore");
        return None;
    };

    let area = new_area(id, state, window, cx);
    let center = if dump.center.children.is_empty() {
        empty_center(&area.downgrade(), window, cx).0
    } else {
        let _nesting = Nesting::enter(depth);
        let _arranged = crate::composite::Nesting::enter(0);
        dump.center.to_item(area.downgrade(), window, cx)
    };
    area.update(cx, |area, cx| area.set_center(center, window, cx));

    Some(watch(area, window, cx))
}

pub(crate) fn refresh_splits(area: &Entity<DockArea>, cx: &mut App) {
    fn walk(node: &Arc<dyn PanelView>, cx: &mut App) {
        let view = node.view();
        if let Ok(stack) = view.downcast::<StackPanel>() {
            let children = stack.read(cx).panels().to_vec();
            cx.notify(stack.entity_id());
            for child in &children {
                walk(child, cx);
            }
        }
    }

    let root = area.read(cx).items().view();
    walk(&root, cx);
}

pub(crate) fn dump(grid: &Grid, cx: &App) -> Option<Value> {
    serde_json::to_value(grid.area.read(cx).dump(cx)).ok()
}

fn new_area(
    id: &str,
    state: &AppState,
    window: &mut Window,
    cx: &mut Context<CanvasPanel>,
) -> Entity<DockArea> {
    let area = cx.new(|cx| DockArea::new(format!("canvas-{id}"), Some(LAYOUT_VERSION), window, cx));
    let canvas = cx.entity_id();

    area.update(cx, |area, cx| {
        area.set_toggle_button_visible(false, cx);
        area.set_nested(canvas, cx);

        let state = state.clone();
        area.on_middle_drag_out(move |panel, _, _, cx| {
            rox_panel_api::panel::pop_out_view(panel, state.clone(), cx);
        });
    });

    area
}

fn watch(area: Entity<DockArea>, window: &mut Window, cx: &mut Context<CanvasPanel>) -> Grid {
    let changed = cx.subscribe_in(&area, window, |this, _, event: &DockEvent, window, cx| {
        if matches!(event, DockEvent::LayoutChanged) {
            this.save_soon(window, cx);
            // A grid that gains or loses its last panel shows or drops its +.
            cx.notify();
        }
    });

    Grid {
        area,
        _changed: changed,
    }
}
