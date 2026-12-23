use gpui::{App, Div, MouseButton, MouseDownEvent, Stateful, Window, div, prelude::*, px, rgb};
use rox_design::assets::icons;
use rox_design::{palette, tokens};

use crate::Tip;

const TRAFFIC_CLOSE: u32 = 0xff5f57;
const TRAFFIC_MIN: u32 = 0xfebc2e;
const TRAFFIC_ZOOM: u32 = 0x28c840;

pub fn maximize(event: &MouseDownEvent, window: &mut Window, _: &mut App) {
    if cfg!(target_os = "macos") && !event.modifiers.alt {
        window.toggle_fullscreen();
    } else {
        window.zoom_window();
    }
}

/// The click count is read first because a move grab on the first press would swallow the second.
pub fn titlebar_press(event: &MouseDownEvent, window: &mut Window, _: &mut App) {
    if event.click_count >= 2 {
        titlebar_double_press(window);
    } else {
        window.start_window_move();
    }
}

/// For a strip that arms its own window move: only the second press is taken.
pub fn titlebar_second_press(event: &MouseDownEvent, window: &mut Window, _: &mut App) {
    if event.click_count == 2 {
        titlebar_double_press(window);
    }
}

/// macOS lets the user pick what a title bar double-click does: zoom, minimise or nothing.
fn titlebar_double_press(window: &Window) {
    if cfg!(target_os = "macos") {
        window.titlebar_double_click();
    } else {
        window.zoom_window();
    }
}

/// gpui hands a press to every hitbox under it, so an unwrapped control also presses the bar.
pub fn bar_control(control: impl IntoElement) -> Div {
    div()
        .flex()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(control)
}

pub fn maximize_tip(window: &Window) -> &'static str {
    if !cfg!(target_os = "macos") {
        rox_i18n::t_static("window-controls-maximize")
    } else if window.is_fullscreen() {
        rox_i18n::t_static("window-controls-exit-fullscreen")
    } else {
        rox_i18n::t_static("window-controls-fullscreen-zoom")
    }
}

pub fn maximize_icon(window: &Window) -> &'static str {
    if cfg!(target_os = "macos") && window.is_fullscreen() {
        icons::FULLSCREEN_EXIT
    } else {
        icons::STOP
    }
}

pub fn traffic_lights(
    window: &Window,
    close: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> [Stateful<Div>; 3] {
    [
        traffic_light(TRAFFIC_CLOSE, rox_i18n::t_static("panel-close"), close),
        traffic_light(
            TRAFFIC_MIN,
            rox_i18n::t_static("window-controls-minimize"),
            |_, w, _| w.minimize_window(),
        ),
        traffic_light(TRAFFIC_ZOOM, maximize_tip(window), maximize),
    ]
}

fn traffic_light(
    color: u32,
    tip: &'static str,
    handler: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    Tip::from(tip).apply(
        div()
            .size(px(12.))
            .rounded_full()
            .bg(rgb(color))
            .cursor_pointer()
            .hover(|d| d.opacity(0.8))
            .on_mouse_down(MouseButton::Left, handler),
    )
}

pub fn icon_controls(
    window: &Window,
    close: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> [Stateful<Div>; 3] {
    [
        icon_button(
            icons::MINUS,
            rox_i18n::t_static("window-controls-minimize"),
            |_, w, _| w.minimize_window(),
        ),
        icon_button(maximize_icon(window), maximize_tip(window), maximize),
        icon_button(
            icons::WINDOW_CLOSE,
            rox_i18n::t_static("panel-close"),
            close,
        ),
    ]
}

pub fn icon_button(
    icon: &'static str,
    tip: &'static str,
    handler: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    Tip::from(tip).apply(
        div()
            .size(px(24.))
            .rounded(tokens::RADIUS)
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|d| d.bg(palette::bg_control_hover()))
            .on_mouse_down(MouseButton::Left, handler)
            .child(
                gpui::svg()
                    .path(icon)
                    .size(px(14.))
                    .text_color(palette::text_muted()),
            ),
    )
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{Context, Modifiers, Render, TestAppContext, point};

    use super::*;

    struct Bar(Rc<Cell<usize>>);

    impl Render for Bar {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let presses = self.0.clone();
            div()
                .w(px(200.))
                .h(px(40.))
                .flex()
                .on_mouse_down(MouseButton::Left, move |_, _, _| {
                    presses.set(presses.get() + 1)
                })
                .child(bar_control(div().size(px(40.))))
        }
    }

    #[gpui::test]
    fn a_press_on_a_control_stays_off_the_bar(cx: &mut TestAppContext) {
        let presses = Rc::new(Cell::new(0));
        let (_, cx) = cx.add_window_view(|_, _| Bar(presses.clone()));
        cx.simulate_click(point(px(20.), px(20.)), Modifiers::none());
        assert_eq!(presses.get(), 0);
        cx.simulate_click(point(px(120.), px(20.)), Modifiers::none());
        assert_eq!(presses.get(), 1);
    }
}
