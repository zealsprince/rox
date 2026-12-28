//! How the pointer behaves over menu rows, shared by the menu bar and the menu panel.
//!
//! Depths count outwards: 0 is a root list whose menus open to the side, 1 a menu's submenu,
//! 2 a group inside that submenu.

use gpui::{
    Context, InteractiveElement, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point,
    Styled, Window,
};
use gpui_component::menu::SubmenuAim;
use rox_design::palette;

pub(crate) trait MenuHover: Sized + 'static {
    /// The aim at the flyout open at `depth`.
    fn aim(&mut self, depth: usize) -> &mut SubmenuAim;

    /// The row whose flyout is open at `depth`.
    fn open_row(&self, depth: usize) -> Option<usize>;

    /// Opens `row`'s flyout at `depth`, or closes the one there.
    fn set_open_row(&mut self, depth: usize, row: Option<usize>);

    /// The pointer is moving on to `row`, with the last flyout still open.
    fn switching(&mut self, _depth: usize, _row: Option<usize>) {}

    /// Whether the next flyout at `depth` is the first from a menu button.
    fn first_open(&self, _depth: usize) -> bool {
        false
    }
}

/// The pointer is on a row at `depth`. `row` is the flyout it opens, if it opens one.
pub(crate) fn point_at<V: MenuHover>(
    menu: &mut V,
    depth: usize,
    row: Option<usize>,
    at: Point<Pixels>,
    window: &mut Window,
    cx: &mut Context<V>,
) {
    let open = menu.open_row(depth);
    if open == row {
        if row.is_some() {
            menu.aim(depth).on_head(at);
        }
        return;
    }

    let arrive = move |menu: &mut V, _: &mut Window, _: &mut Context<V>| {
        menu.set_open_row(depth, row);
        menu.aim(depth).on_head(at);
    };

    if open.is_some() {
        let bounds = menu.aim(depth).measured();
        // A row crossed on the way has rested long enough if the aim runs `arrive`.
        if !menu.aim(depth).crossing(at, bounds, window, cx, arrive) {
            return;
        }
    }

    menu.switching(depth, row);
    if open.is_some() {
        menu.set_open_row(depth, None);
    }
    cx.notify();

    if row.is_some() {
        // Passing over a row isn't asking for its flyout, so wait for a rest.
        if menu.first_open(depth) {
            menu.aim(depth).rest_first(at, window, cx, arrive);
        } else {
            menu.aim(depth).rest(at, window, cx, arrive);
        }
    }
}

pub(crate) trait HoverRow: InteractiveElement + Sized {
    /// The hover fill, if `hoverable`. It isn't while a flyout is open beside the row, so a row
    /// crossed on the way to it doesn't light up next to the one that owns it.
    fn hover_if(self, hoverable: bool) -> Self {
        if hoverable {
            self.hover(|d| d.bg(palette::bg_control_hover_opaque()))
        } else {
            self
        }
    }

    /// Hands the pointer on this row to [`point_at`]. A click opens the flyout at once.
    fn tracks_pointer<V: MenuHover>(
        self,
        depth: usize,
        row: Option<usize>,
        cx: &mut Context<V>,
    ) -> Self {
        let this = self.on_mouse_move(cx.listener(move |menu, ev: &MouseMoveEvent, window, cx| {
            point_at(menu, depth, row, ev.position, window, cx);
        }));
        if row.is_none() {
            return this;
        }

        this.on_mouse_down(
            MouseButton::Left,
            cx.listener(move |menu, _: &MouseDownEvent, _, cx| {
                if menu.open_row(depth) != row {
                    menu.set_open_row(depth, row);
                    cx.notify();
                }
            }),
        )
    }
}

impl<E: InteractiveElement> HoverRow for E {}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui_component::menu::{FIRST_REST, OPEN_REST};

    use gpui::{
        IntoElement, Modifiers, Render, TestAppContext, VisualTestContext, div, point, prelude::*,
        px,
    };

    use super::*;

    /// Three rows 20 px tall and 100 wide, with the flyout's place to their right.
    #[derive(Default)]
    struct List {
        aim: SubmenuAim,
        open: Option<usize>,
        opened_any: bool,
    }

    impl MenuHover for List {
        fn aim(&mut self, _: usize) -> &mut SubmenuAim {
            &mut self.aim
        }

        fn open_row(&self, _: usize) -> Option<usize> {
            self.open
        }

        fn set_open_row(&mut self, _: usize, row: Option<usize>) {
            self.aim.clear();
            self.open = row;
        }

        fn switching(&mut self, _: usize, _: Option<usize>) {
            self.opened_any |= self.open.is_some();
        }

        fn first_open(&self, _: usize) -> bool {
            !self.opened_any
        }
    }

    impl Render for List {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            // The first two rows have flyouts, the third is a plain row.
            let row = |i: usize, opens: Option<usize>, cx: &mut Context<Self>| {
                div()
                    .id(("row", i))
                    .absolute()
                    .top(px(i as f32 * 21.))
                    .w(px(100.))
                    .h(px(20.))
                    .tracks_pointer(0, opens, cx)
            };
            div()
                .relative()
                .size_full()
                .child(row(0, Some(0), cx))
                .child(row(1, Some(1), cx))
                .child(row(2, None, cx))
                .child(
                    div()
                        .absolute()
                        .left(px(120.))
                        .top(px(0.))
                        .w(px(100.))
                        .h(px(200.))
                        .child(self.aim.surface()),
                )
        }
    }

    fn move_to(cx: &mut VisualTestContext, x: f32, y: f32) {
        cx.simulate_mouse_move(point(px(x), px(y)), None, Modifiers::default());
        cx.run_until_parked();
    }

    fn wait(cx: &mut VisualTestContext, time: Duration) {
        cx.executor().advance_clock(time);
        cx.run_until_parked();
    }

    #[gpui::test]
    fn only_the_first_flyout_waits_long(cx: &mut TestAppContext) {
        let (list, cx) = cx.add_window_view(|_, _| List::default());
        cx.run_until_parked();
        let open = |cx: &mut VisualTestContext| list.read_with(cx, |list, _| list.open);

        move_to(cx, 10., 10.);
        wait(cx, FIRST_REST / 2);
        assert_eq!(open(cx), None);
        wait(cx, FIRST_REST);
        assert_eq!(open(cx), Some(0));

        // Straight down, so no aim: the old one closes and the next is soon there.
        move_to(cx, 10., 31.);
        assert_eq!(open(cx), OPEN_REST.is_zero().then_some(1));
        wait(cx, OPEN_REST);
        assert_eq!(open(cx), Some(1));
    }

    #[gpui::test]
    fn a_crossed_row_waits_and_a_plain_one_closes(cx: &mut TestAppContext) {
        let (list, cx) = cx.add_window_view(|_, _| List::default());
        cx.run_until_parked();
        let open = |cx: &mut VisualTestContext| list.read_with(cx, |list, _| list.open);

        cx.simulate_click(point(px(60.), px(10.)), Modifiers::default());
        cx.run_until_parked();
        assert_eq!(open(cx), Some(0));

        move_to(cx, 60., 10.);
        move_to(cx, 80., 31.);
        assert_eq!(open(cx), Some(0), "heading for the flyout");

        move_to(cx, 80., 52.);
        assert_eq!(open(cx), None, "straight down onto the plain row");
    }
}
