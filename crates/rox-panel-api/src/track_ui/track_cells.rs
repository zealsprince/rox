use gpui::{Div, MouseButton, div, prelude::*, px, svg};

use crate::panel::AppState;
use rox_design::assets::icons;
use rox_design::palette;

pub const ROW_GROUP: &str = "track-row";

pub fn rating(state: AppState, id: i64, value: u8) -> Div {
    crate::rating_ui::control(id as u64, value, move |rating, _, cx| {
        state
            .library
            .update(cx, |library, cx| library.rate(id, rating, cx));
    })
    .h_full()
    .when(value == 0 && !rox_core::settings::rating_dots(), |d| {
        d.opacity(0.).group_hover(ROW_GROUP, |s| s.opacity(1.))
    })
}

pub fn favourite(state: AppState, id: i64, on: bool) -> Div {
    div()
        .h_full()
        .flex()
        .items_center()
        .cursor_pointer()
        .child(
            svg()
                .path(if on {
                    icons::HEART_FILLED
                } else {
                    icons::HEART
                })
                .size(px(15.))
                .text_color(if on {
                    palette::accent()
                } else {
                    palette::text_faint()
                }),
        )
        .when(!on, |d| {
            d.opacity(0.).group_hover(ROW_GROUP, |s| s.opacity(1.))
        })
        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
            cx.stop_propagation();
            state
                .library
                .update(cx, |library, cx| library.set_favourites(&[id], !on, cx));
        })
}
