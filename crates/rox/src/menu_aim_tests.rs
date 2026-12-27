//! Menu aim, patched into gpui-component: the triangle, then a real menu under a simulated
//! pointer.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Bounds, Context, Entity, IntoElement, Modifiers, Pixels, Point, Render, TestAppContext,
    VisualTestContext, Window, div, point, prelude::*, px, size,
};
use gpui_component::menu::{PopupMenu, PopupMenuItem, heading};

#[test]
fn the_triangle_runs_from_the_pointer_to_the_near_edge() {
    let right = Bounds::new(point(px(200.), px(0.)), size(px(100.), px(100.)));
    let apex = point(px(100.), px(10.));
    assert!(heading(apex, point(px(150.), px(40.)), right));
    assert!(
        !heading(apex, point(px(100.), px(40.)), right),
        "straight down"
    );
    assert!(!heading(apex, point(px(60.), px(10.)), right), "away");

    let left = Bounds::new(point(px(0.), px(0.)), size(px(100.), px(100.)));
    let apex = point(px(200.), px(10.));
    assert!(heading(apex, point(px(150.), px(40.)), left));
    assert!(!heading(apex, point(px(200.), px(40.)), left));

    assert!(
        !heading(apex, apex, Bounds::default()),
        "nothing measured yet"
    );
}

struct Host(Entity<PopupMenu>);

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .items_start()
            .child(div().child(self.0.clone()))
    }
}

/// A menu of More (a submenu of six) over Other, at the window's corner.
fn menu(cx: &mut TestAppContext) -> (Rc<Cell<bool>>, &mut VisualTestContext) {
    cx.update(gpui_component::init);
    let picked = Rc::new(Cell::new(false));
    let flag = picked.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let sub = PopupMenu::build(window, cx, move |mut menu, _, _| {
            for _ in 0..6 {
                let flag = flag.clone();
                menu =
                    menu.item(PopupMenuItem::new("Pick").on_click(move |_, _, _| flag.set(true)));
            }
            menu
        });
        Host(PopupMenu::build(window, cx, |menu, _, _| {
            menu.item(PopupMenuItem::submenu("More", sub))
                .item(PopupMenuItem::new("Other"))
        }))
    });
    cx.run_until_parked();
    (picked, cx)
}

fn move_to(cx: &mut VisualTestContext, x: f32, y: f32) {
    cx.simulate_mouse_move(at(x, y), None, Modifiers::default());
    cx.run_until_parked();
}

fn at(x: f32, y: f32) -> Point<Pixels> {
    point(px(x), px(y))
}

/// Clicks where the submenu's third row is, if the submenu is still open.
fn pick_in_submenu(cx: &mut VisualTestContext) {
    move_to(cx, 150., 78.);
    cx.simulate_click(at(150., 78.), Modifiers::default());
    cx.run_until_parked();
}

#[gpui::test]
fn a_row_crossed_on_the_way_leaves_the_submenu_open(cx: &mut TestAppContext) {
    let (picked, cx) = menu(cx);
    move_to(cx, 60., 18.);
    move_to(cx, 85., 46.);
    pick_in_submenu(cx);
    assert!(picked.get());
}

#[gpui::test]
fn moving_straight_down_switches_at_once(cx: &mut TestAppContext) {
    let (picked, cx) = menu(cx);
    move_to(cx, 60., 18.);
    move_to(cx, 60., 46.);
    pick_in_submenu(cx);
    assert!(!picked.get());
}

#[gpui::test]
fn resting_on_a_crossed_row_switches_to_it(cx: &mut TestAppContext) {
    let (picked, cx) = menu(cx);
    move_to(cx, 60., 18.);
    move_to(cx, 85., 46.);
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
    pick_in_submenu(cx);
    assert!(!picked.get());
}
