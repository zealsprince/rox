use std::cell::Cell;

use gpui::{
    App, Div, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, Stateful, Window,
    WindowId, canvas, div, prelude::*, px, rgb,
};
use rox_design::assets::icons;
use rox_design::{palette, tokens};

use crate::{Tip, forget_press_scrub, press_scrubs};

const TRAFFIC_CLOSE: u32 = 0xff5f57;
const TRAFFIC_MIN: u32 = 0xfebc2e;
const TRAFFIC_ZOOM: u32 = 0x28c840;

const MOVE_SLOP: Pixels = px(6.);

thread_local! {
    static MOVE_ARM: Cell<Option<(WindowId, Point<Pixels>)>> = const { Cell::new(None) };
}

pub fn maximize(event: &MouseDownEvent, window: &mut Window, _: &mut App) {
    if cfg!(target_os = "macos") && !event.modifiers.alt {
        window.toggle_fullscreen();
    } else {
        window.zoom_window();
    }
}

/// A strip that drags the window and zooms it on a double-click. Its controls go in a
/// [`bar_control`].
pub fn titlebar(strip: Div) -> Div {
    zoom_on_second_press(move_once_armed(
        strip.on_mouse_down(MouseButton::Left, arm_press),
    ))
}

/// The whole panel is the handle, so a press on one of its controls arms the move too.
pub fn arm_window_move(root: Div) -> Div {
    move_once_armed(root)
        .cursor_grab()
        .capture_any_mouse_down(|event, window, cx| {
            if event.button == MouseButton::Left {
                arm_press(event, window, cx);
            }
        })
}

/// Only a first press arms. The second has just zoomed the window, and a twitch before its release
/// would drag it.
fn arm_press(event: &MouseDownEvent, window: &mut Window, _: &mut App) {
    let at = (window.window_handle().window_id(), event.position);
    MOVE_ARM.set((event.click_count == 1).then_some(at));
}

/// The move waits for the pointer. Started on the press it eats the click: Windows gets a caption
/// press of its own for it, and the real second press counts from 1 again.
fn move_once_armed(strip: Div) -> Div {
    strip
        .capture_any_mouse_down(|_, _, _| forget_press_scrub())
        .capture_any_mouse_up(|_, _, _| MOVE_ARM.set(None))
        .on_mouse_up_out(MouseButton::Left, |_, _, _| MOVE_ARM.set(None))
        // Read window-wide: a quick drag is off a thin strip by its first move.
        .child(
            canvas(
                |_, _, _| (),
                |_, _, window, _| {
                    window.on_mouse_event(|event: &MouseMoveEvent, phase, window, cx| {
                        if phase.bubble() {
                            move_past_slop(event, window, cx);
                        }
                    })
                },
            )
            .absolute()
            .size_0(),
        )
}

fn move_past_slop(event: &MouseMoveEvent, window: &mut Window, cx: &mut App) {
    let Some((id, start)) = MOVE_ARM.get() else {
        return;
    };

    if id != window.window_handle().window_id()
        || event.pressed_button != Some(MouseButton::Left)
        || press_scrubs()
    {
        MOVE_ARM.set(None);
        return;
    }

    if (event.position.x - start.x).abs() < MOVE_SLOP
        && (event.position.y - start.y).abs() < MOVE_SLOP
    {
        return;
    }
    MOVE_ARM.set(None);

    cx.stop_propagation();
    window.start_window_move();
}

/// macOS lets the user pick what a title bar double-click does: zoom, minimise or nothing.
pub fn zoom_on_second_press(strip: Div) -> Div {
    strip.on_mouse_down(MouseButton::Left, |event, window, _| {
        if event.click_count != 2 {
            return;
        }
        if cfg!(target_os = "macos") {
            window.titlebar_double_click();
        } else {
            window.zoom_window();
        }
    })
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
            )
            .children(crate::ui::control_edge(tokens::RADIUS)),
    )
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::{Context, Modifiers, Render, TestAppContext, VisualTestContext, point};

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

    /// No [`zoom_on_second_press`] here: the test window can't zoom.
    struct Strip {
        whole_panel: bool,
    }

    impl Render for Strip {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let strip = div()
                .w(px(200.))
                .h(px(40.))
                .flex()
                .child(bar_control(div().size(px(40.))));
            if self.whole_panel {
                arm_window_move(strip)
            } else {
                move_once_armed(strip.on_mouse_down(MouseButton::Left, arm_press))
            }
        }
    }

    const BARE: Point<Pixels> = point(px(120.), px(20.));
    const CONTROL: Point<Pixels> = point(px(20.), px(20.));

    fn press(cx: &mut VisualTestContext, at: Point<Pixels>, click_count: usize) {
        cx.simulate_event(MouseDownEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::none(),
            click_count,
            first_mouse: false,
        });
    }

    fn armed() -> bool {
        MOVE_ARM.get().is_some()
    }

    #[gpui::test]
    fn a_second_press_leaves_no_window_move_armed(cx: &mut TestAppContext) {
        for whole_panel in [false, true] {
            let (_, cx) = cx.add_window_view(|_, _| Strip { whole_panel });

            press(cx, BARE, 1);
            assert!(armed());
            cx.simulate_mouse_up(BARE, MouseButton::Left, Modifiers::none());
            assert!(!armed());

            press(cx, BARE, 1);
            press(cx, BARE, 2);
            assert!(!armed());

            // The test window panics on a move, so this one would fail the test.
            let twitch = BARE + point(px(20.), px(0.));
            cx.simulate_mouse_move(twitch, MouseButton::Left, Modifiers::none());
        }
    }

    #[gpui::test]
    fn only_a_whole_panel_moves_by_its_controls(cx: &mut TestAppContext) {
        for whole_panel in [false, true] {
            let (_, cx) = cx.add_window_view(|_, _| Strip { whole_panel });
            press(cx, CONTROL, 1);
            assert_eq!(armed(), whole_panel);
            cx.simulate_mouse_up(CONTROL, MouseButton::Left, Modifiers::none());
        }
    }
}
