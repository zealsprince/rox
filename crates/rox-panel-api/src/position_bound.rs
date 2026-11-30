use gpui::{App, SharedString, div, prelude::*};
use gpui_component::Icon;
use gpui_component::menu::PopupMenuItem;
use rox_panel_kit::Tip;

use crate::panel::AppState;

pub fn allowed(state: &AppState, cx: &App) -> bool {
    !state
        .player
        .read(cx)
        .now_playing()
        .is_some_and(|now| now.live)
}

pub fn reason() -> SharedString {
    rox_i18n::t!("position-bound-streaming")
}

pub fn locked_item(label: SharedString, icon: &'static str) -> PopupMenuItem {
    PopupMenuItem::element(move |_, _| {
        Tip::keyed(label.clone(), reason()).apply(div().child(label.clone()))
    })
    .icon(Icon::default().path(icon))
    .disabled(true)
}
