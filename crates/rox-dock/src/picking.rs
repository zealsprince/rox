//! The panels on screen while design mode's color picker is out, by the id of their view. An
//! element knows which view it's drawn in and no more, and the picker has to name the panel and
//! open its settings.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{App, EntityId, Global};

use crate::PanelView;

static PICKING: AtomicBool = AtomicBool::new(false);

#[derive(Default)]
struct Shown(HashMap<EntityId, Arc<dyn PanelView>>);

impl Global for Shown {}

pub fn picking() -> bool {
    PICKING.load(Ordering::Relaxed)
}

pub fn set_picking(on: bool, cx: &mut App) {
    PICKING.store(on, Ordering::Relaxed);
    cx.set_global(Shown::default());
}

/// Whatever draws a panel's view says so here.
pub fn note_shown(panel: &Arc<dyn PanelView>, cx: &mut App) {
    if picking() {
        cx.default_global::<Shown>()
            .0
            .insert(panel.view().entity_id(), panel.clone());
    }
}

pub fn shown_panel(view: EntityId, cx: &App) -> Option<Arc<dyn PanelView>> {
    cx.try_global::<Shown>()?.0.get(&view).cloned()
}
