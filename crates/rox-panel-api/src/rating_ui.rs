use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};

use gpui::{
    AnyElement, App, Bounds, Div, EntityId, MouseButton, Pixels, SharedString, Window, div,
    prelude::*, px, svg,
};

use rox_library::rating;

use rox_core::settings::{RatingStyle, rating_dots, rating_style};
use rox_design::assets::icons;
use rox_design::{palette, tokens};

static HOVER_KEY: AtomicU64 = AtomicU64::new(0);
/// The star under the pointer, or in the half stars style the half star, counted from 1.
static HOVER_STAR: AtomicU8 = AtomicU8::new(0);

fn hover_star(key: u64) -> u8 {
    if HOVER_KEY.load(Ordering::Relaxed) == key {
        HOVER_STAR.load(Ordering::Relaxed)
    } else {
        0
    }
}

// The preview is drawn by the view the stars sit in, so only that view needs to draw again. A
// window refresh would redraw every cached panel in the window for it.
fn set_hover(key: u64, star: u8, view: EntityId, cx: &mut App) {
    if HOVER_KEY.load(Ordering::Relaxed) == key && HOVER_STAR.load(Ordering::Relaxed) == star {
        return;
    }
    HOVER_KEY.store(key, Ordering::Relaxed);
    HOVER_STAR.store(star, Ordering::Relaxed);
    cx.notify(view);
}

fn clear_hover(key: u64, view: EntityId, cx: &mut App) {
    if HOVER_KEY.load(Ordering::Relaxed) != key {
        return;
    }
    HOVER_STAR.store(0, Ordering::Relaxed);
    cx.notify(view);
}

/// The five stars as the last prepaint laid them out, and the view that drew them.
#[derive(Default)]
struct Laid {
    stars: Vec<Bounds<Pixels>>,
    view: Option<EntityId>,
}

/// The star under `x`, counted from 1, or in the half stars style the half star. None in the
/// gap between two stars.
fn place_at(x: Pixels, stars: &[Bounds<Pixels>], halves: bool) -> Option<u8> {
    let (ix, star) = stars
        .iter()
        .enumerate()
        .find(|(_, star)| x >= star.left() && x < star.right())?;
    let place = ix as u8 + 1;
    if !halves {
        return Some(place);
    }

    let left = x < star.center().x;
    Some(place * 2 - u8::from(left))
}

/// What a click on `place` sets.
fn place_value(place: u8, halves: bool) -> u8 {
    if !halves {
        return place * 20;
    }

    half_value(place.div_ceil(2), place % 2 == 1)
}

/// A row of five faces that rates on a click and previews on hover. The row takes the pointer
/// as one hitbox and finds the star from where it sits, since a list draws one of these on
/// every row and each hitbox and listener there is paid again on every frame.
fn star_strip(
    key: u64,
    halves: bool,
    faces: impl IntoIterator<Item = AnyElement>,
    set: impl Fn(u8, &mut Window, &mut App) + 'static,
) -> Div {
    let laid = Rc::new(RefCell::new(Laid::default()));

    let stars = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(1.))
        .cursor_pointer()
        .children(faces)
        .on_children_prepainted({
            let laid = laid.clone();
            move |stars, window, _| {
                *laid.borrow_mut() = Laid {
                    stars,
                    view: Some(window.current_view()),
                };
            }
        })
        .id(("rating-stars", key as usize))
        .on_mouse_move({
            let laid = laid.clone();
            move |event, _, cx| {
                let laid = laid.borrow();
                // The gap between two stars keeps the preview, as leaving the row clears it.
                if let Some(view) = laid.view
                    && let Some(place) = place_at(event.position.x, &laid.stars, halves)
                {
                    set_hover(key, place, view, cx);
                }
            }
        })
        .on_hover({
            let laid = laid.clone();
            move |hovering, _, cx| {
                if !*hovering && let Some(view) = laid.borrow().view {
                    clear_hover(key, view, cx);
                }
            }
        })
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            let place = place_at(event.position.x, &laid.borrow().stars, halves);
            if let Some(place) = place {
                cx.stop_propagation();
                set(place_value(place, halves), window, cx);
            }
        });

    div().flex().items_center().child(stars)
}

pub fn fmt(value: u8) -> SharedString {
    if value == 0 {
        "-".into()
    } else {
        rating::display(value).into()
    }
}

const STAR: Pixels = px(14.);

/// What a click on one half of `star` sets.
fn half_value(star: u8, left: bool) -> u8 {
    if left { star * 20 - 10 } else { star * 20 }
}

/// Setting the value already held clears the rating.
fn toggled(current: u8, value: u8) -> u8 {
    if value == current { 0 } else { value }
}

/// One of the five places of a rating in stars: a filled star, or an empty one, which is
/// a dot when the setting asks for dots.
fn face(filled: bool, dots: bool) -> AnyElement {
    if !filled && dots {
        return div()
            .size(STAR)
            .flex()
            .items_center()
            .justify_center()
            .child(div().size(px(3.)).rounded_full().bg(palette::text_faint()))
            .into_any_element();
    }

    svg()
        .path(if filled {
            icons::STAR_FILLED
        } else {
            icons::STAR
        })
        .size(STAR)
        .text_color(if filled {
            palette::accent()
        } else {
            palette::text_faint()
        })
        .into_any_element()
}

/// `star`'s place in the half stars style, `lit` halves being lit.
fn half_face(star: u8, lit: u8, dots: bool) -> AnyElement {
    if lit == star * 2 - 1 {
        return svg()
            .path(icons::STAR_HALF)
            .size(STAR)
            .text_color(palette::accent())
            .into_any_element();
    }

    face(star * 2 <= lit, dots)
}

/// The hover preview's star: an accent outline, or its left half alone over a faint one.
fn preview_face(half: bool) -> AnyElement {
    let outline = || svg().path(icons::STAR).flex_none().size(STAR);
    if !half {
        return outline().text_color(palette::accent()).into_any_element();
    }

    div()
        .relative()
        .size(STAR)
        .child(outline().text_color(palette::text_faint()))
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .w(STAR * 0.5)
                .h(STAR)
                .overflow_hidden()
                .child(outline().text_color(palette::accent())),
        )
        .into_any_element()
}

/// A rating as the panels show one, with nothing to press: its stars in the stars style,
/// its number in the numeric one.
pub fn shown(value: u8) -> Div {
    match rating_style() {
        RatingStyle::Stars => {
            let lit = rating::stars(value);
            let dots = rating_dots();

            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(1.))
                .children((1..=5u8).map(|star| face(star <= lit, dots)))
        }

        RatingStyle::HalfStars => {
            let lit = rating::halves(value);
            let dots = rating_dots();

            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(1.))
                .children((1..=5u8).map(|star| half_face(star, lit, dots)))
        }

        RatingStyle::Numeric => div().child(fmt(value)),
    }
}

/// `key` must be stable and unique to what it rates (the track id, an input's entity id).
pub fn control(
    key: u64,
    current: u8,
    set: impl Fn(u8, &mut Window, &mut App) + Clone + 'static,
) -> Div {
    let set = move |value: u8, window: &mut Window, cx: &mut App| {
        set(toggled(current, value), window, cx);
    };
    match rating_style() {
        RatingStyle::Stars => {
            let shown = rating::stars(current);
            let dots = rating_dots();
            let hovered = hover_star(key);
            let faces = (1..=5u8).map(|star| {
                if star <= hovered {
                    svg()
                        .path(icons::STAR)
                        .size(STAR)
                        .text_color(palette::accent())
                        .into_any_element()
                } else {
                    face(star <= shown, dots)
                }
            });

            star_strip(key, false, faces, set)
        }

        RatingStyle::HalfStars => {
            let lit = rating::halves(current);
            let dots = rating_dots();
            let hovered = hover_star(key);
            let faces = (1..=5u8).map(|star| {
                if star * 2 <= hovered {
                    preview_face(false)
                } else if star * 2 - 1 == hovered {
                    preview_face(true)
                } else {
                    half_face(star, lit, dots)
                }
            });

            star_strip(key, true, faces, set)
        }

        RatingStyle::Numeric => {
            let mut strip = div()
                .flex()
                .flex_row()
                .items_center()
                .flex_1()
                .cursor_pointer();
            for step in 1..=20u8 {
                let on = current >= step * 5;
                let set = set.clone();
                strip = strip.child(
                    div()
                        .flex_1()
                        .h(px(14.))
                        .flex()
                        .items_center()
                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                            cx.stop_propagation();
                            set(step * 5, window, cx);
                        })
                        .child(
                            div()
                                .h(px(3.))
                                .w_full()
                                .when(step == 1, |d| d.rounded_l_full())
                                .when(step == 20, |d| d.rounded_r_full())
                                .bg(if on {
                                    palette::accent()
                                } else {
                                    palette::bg_control()
                                }),
                        ),
                );
            }
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_SM)
                .child(
                    div()
                        .w(px(24.))
                        .flex_none()
                        .text_right()
                        .text_color(if current == 0 {
                            palette::text_faint()
                        } else {
                            palette::text_muted()
                        })
                        .child(fmt(current)),
                )
                .child(strip)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_left_half_of_a_star_sets_the_half_and_the_right_the_whole() {
        assert_eq!(half_value(1, true), 10);
        assert_eq!(half_value(1, false), 20);
        assert_eq!(half_value(3, true), 50);
        assert_eq!(half_value(3, false), 60);
        assert_eq!(half_value(5, true), 90);
        assert_eq!(half_value(5, false), 100);
    }

    fn strip() -> Vec<Bounds<Pixels>> {
        // Five 14 px stars a pixel apart, as `star_strip` lays them out.
        (0..5)
            .map(|ix| {
                Bounds::new(
                    gpui::point(px(100. + ix as f32 * 15.), px(10.)),
                    gpui::size(STAR, STAR),
                )
            })
            .collect()
    }

    #[test]
    fn the_pointer_finds_its_star_by_position() {
        let stars = strip();
        assert_eq!(place_at(px(100.), &stars, false), Some(1));
        assert_eq!(place_at(px(113.9), &stars, false), Some(1));
        assert_eq!(place_at(px(114.5), &stars, false), None, "the gap");
        assert_eq!(place_at(px(115.), &stars, false), Some(2));
        assert_eq!(place_at(px(173.), &stars, false), Some(5));
        assert_eq!(place_at(px(99.), &stars, false), None);
        assert_eq!(place_at(px(174.), &stars, false), None);
    }

    #[test]
    fn a_half_star_is_found_by_its_side_and_sets_the_same_as_before() {
        let stars = strip();
        assert_eq!(place_at(px(101.), &stars, true), Some(1));
        assert_eq!(place_at(px(108.), &stars, true), Some(2));
        assert_eq!(place_at(px(131.), &stars, true), Some(5));
        assert_eq!(place_at(px(138.), &stars, true), Some(6));

        for star in 1..=5u8 {
            assert_eq!(place_value(star * 2 - 1, true), half_value(star, true));
            assert_eq!(place_value(star * 2, true), half_value(star, false));
            assert_eq!(place_value(star, false), star * 20);
        }
    }

    #[test]
    fn setting_the_held_value_clears_it() {
        assert_eq!(toggled(50, half_value(3, true)), 0);
        assert_eq!(toggled(60, half_value(3, true)), 50);
        assert_eq!(toggled(0, half_value(1, true)), 10);
        assert_eq!(toggled(100, half_value(5, false)), 0);
        assert_eq!(
            toggled(73, half_value(4, true)),
            70,
            "a value between halves isn't cleared"
        );
    }
}
