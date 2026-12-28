//! Menu aim, patched into gpui-component: the triangle, then a real menu under a simulated
//! pointer.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Bounds, Context, Entity, IntoElement, Modifiers, MouseMoveEvent, Pixels, Point, Render,
    TestAppContext, VisualTestContext, Window, div, point, prelude::*, px, size,
};
use gpui_component::menu::{
    CROSSED_REST, FIRST_REST, OPEN_REST, PopupMenu, PopupMenuItem, SubmenuAim, heading,
};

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

/// A menu of More (a submenu of `rows`) over Other, at the window's corner.
fn menu(rows: usize, cx: &mut TestAppContext) -> (Rc<Cell<bool>>, &mut VisualTestContext) {
    cx.update(gpui_component::init);
    let picked = Rc::new(Cell::new(false));
    let flag = picked.clone();
    let (_, cx) = cx.add_window_view(move |window, cx| {
        let sub = PopupMenu::build(window, cx, move |mut menu, _, _| {
            for _ in 0..rows {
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

/// Rests on More until its submenu opens.
fn open_more(cx: &mut VisualTestContext, x: f32) {
    move_to(cx, x, 18.);
    cx.executor().advance_clock(OPEN_REST);
    cx.run_until_parked();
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
    let (picked, cx) = menu(6, cx);
    open_more(cx, 60.);
    move_to(cx, 85., 46.);
    pick_in_submenu(cx);
    assert!(picked.get());
}

#[gpui::test]
fn moving_straight_down_switches_at_once(cx: &mut TestAppContext) {
    let (picked, cx) = menu(6, cx);
    open_more(cx, 60.);
    move_to(cx, 60., 46.);
    pick_in_submenu(cx);
    assert!(!picked.get());
}

#[gpui::test]
fn resting_on_a_crossed_row_switches_to_it(cx: &mut TestAppContext) {
    let (picked, cx) = menu(6, cx);
    open_more(cx, 60.);
    move_to(cx, 85., 46.);
    cx.executor().advance_clock(CROSSED_REST);
    cx.run_until_parked();
    pick_in_submenu(cx);
    assert!(!picked.get());
}

/// A tall submenu close by makes the triangle wide enough to reach straight down.
#[gpui::test]
fn moving_straight_down_beside_a_tall_submenu_switches_at_once(cx: &mut TestAppContext) {
    let (picked, cx) = menu(16, cx);
    open_more(cx, 110.);
    move_to(cx, 110., 46.);
    pick_in_submenu(cx);
    assert!(!picked.get());
}

#[gpui::test]
fn moving_back_away_inside_the_triangle_switches_at_once(cx: &mut TestAppContext) {
    let (picked, cx) = menu(16, cx);
    open_more(cx, 60.);
    move_to(cx, 90., 46.);
    move_to(cx, 80., 47.);
    pick_in_submenu(cx);
    assert!(!picked.get());
}

/// A fast mouse steps a single pixel down now and then on a diagonal.
#[gpui::test]
fn a_vertical_step_on_a_diagonal_keeps_the_submenu_open(cx: &mut TestAppContext) {
    let (picked, cx) = menu(16, cx);
    open_more(cx, 60.);
    move_to(cx, 70., 30.);
    move_to(cx, 85., 46.);
    for y in [47., 48., 49.] {
        move_to(cx, 85., y);
    }
    pick_in_submenu(cx);
    assert!(picked.get());
}

/// Stands in for a menu button's list, which waits for the pointer to rest.
#[derive(Default)]
struct Resting {
    aim: SubmenuAim,
    opened: bool,
}

impl Render for Resting {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, cx| {
                let open = |this: &mut Self, _: &mut Window, _: &mut Context<Self>| {
                    this.opened = true;
                };
                this.aim.rest_first(ev.position, window, cx, open);
            }))
    }
}

#[gpui::test]
fn a_menu_buttons_list_waits_for_the_pointer_to_rest(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|_, _| Resting::default());
    cx.run_until_parked();
    let wait = |cx: &mut VisualTestContext, time: Duration| {
        cx.executor().advance_clock(time);
        cx.run_until_parked();
    };

    for y in [10., 40., 70.] {
        move_to(cx, 20., y);
        wait(cx, FIRST_REST * 3 / 4);
    }
    assert!(!view.read_with(cx, |this, _| this.opened), "still moving");

    wait(cx, FIRST_REST);
    assert!(view.read_with(cx, |this, _| this.opened));
}

#[gpui::test]
fn passing_over_a_submenu_row_does_not_open_it(cx: &mut TestAppContext) {
    let (picked, cx) = menu(6, cx);
    move_to(cx, 60., 18.);
    pick_in_submenu(cx);
    // With no delay, touching the row is enough.
    assert_eq!(picked.get(), OPEN_REST.is_zero());
}

#[gpui::test]
fn a_click_opens_a_submenu_at_once(cx: &mut TestAppContext) {
    let (picked, cx) = menu(6, cx);
    move_to(cx, 60., 18.);
    cx.simulate_click(at(60., 18.), Modifiers::default());
    cx.run_until_parked();
    pick_in_submenu(cx);
    assert!(picked.get());
}

/// A quick move down rarely goes dead straight.
#[gpui::test]
fn a_fast_move_down_with_a_little_drift_switches_at_once(cx: &mut TestAppContext) {
    let (picked, cx) = menu(16, cx);
    open_more(cx, 110.);
    move_to(cx, 112., 46.);
    pick_in_submenu(cx);
    assert!(!picked.get());
}
