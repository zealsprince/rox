//! The live look's icon replacements, read out of the asset store and handed to the renderer at
//! launch and whenever the look changes.

use std::collections::BTreeMap;
use std::sync::Mutex;

use gpui::App;
use rox_core::settings::icons::{self, Broken};

/// Each replacement the live look names that fell back to its built-in icon, by icon name.
static BROKEN: Mutex<BTreeMap<String, Broken>> = Mutex::new(BTreeMap::new());

pub(crate) fn show(replacements: &BTreeMap<String, String>, cx: &mut App) {
    let (set, broken) = icons::live(replacements);
    for broken in &broken {
        log::warn!("workspace icons: {}", broken.describe());
    }

    let broken: BTreeMap<String, Broken> = broken
        .into_iter()
        .map(|broken| (broken.name.clone(), broken))
        .collect();
    let broken_changed = match BROKEN.lock() {
        Ok(mut held) => std::mem::replace(&mut *held, broken) != *held,
        Err(_) => false,
    };

    if rox_design::assets::replace_icons(set) || broken_changed {
        cx.refresh_windows();
    }
}

pub(crate) fn broken(name: &str) -> Option<Broken> {
    BROKEN.lock().ok()?.get(name).cloned()
}
