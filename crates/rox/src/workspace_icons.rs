//! The live look's icon replacements, read out of the asset store and handed to the renderer at
//! launch and whenever the look changes.

use std::collections::BTreeMap;

use gpui::App;
use rox_core::settings::icons;

pub(crate) fn show(replacements: &BTreeMap<String, String>, cx: &mut App) {
    let (set, dropped) = icons::live(replacements);
    for line in dropped {
        log::warn!("workspace icons: {line}");
    }

    if rox_design::assets::replace_icons(set) {
        cx.refresh_windows();
    }
}
