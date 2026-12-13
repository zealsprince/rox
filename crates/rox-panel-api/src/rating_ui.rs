use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};

use gpui::{
    AnyElement, App, Div, MouseButton, Pixels, SharedString, Window, div, prelude::*, px, svg,
};

use rox_library::rating;

use rox_core::settings::{RatingStyle, rating_dots, rating_style};
use rox_design::assets::icons;
use rox_design::{palette, tokens};

static HOVER_KEY: AtomicU64 = AtomicU64::new(0);
static HOVER_STAR: AtomicU8 = AtomicU8::new(0);

fn hover_star(key: u64) -> u8 {
    if HOVER_KEY.load(Ordering::Relaxed) == key {
        HOVER_STAR.load(Ordering::Relaxed)
    } else {
        0
    }
}

fn set_hover(key: u64, star: u8, window: &mut Window) {
    if HOVER_KEY.load(Ordering::Relaxed) == key && HOVER_STAR.load(Ordering::Relaxed) == star {
        return;
    }
    HOVER_KEY.store(key, Ordering::Relaxed);
    HOVER_STAR.store(star, Ordering::Relaxed);
    window.refresh();
}

fn clear_hover(key: u64, window: &mut Window) {
    if HOVER_KEY.load(Ordering::Relaxed) != key {
        return;
    }
    HOVER_STAR.store(0, Ordering::Relaxed);
    window.refresh();
}

pub fn fmt(value: u8) -> SharedString {
    if value == 0 {
        "-".into()
    } else {
        rating::display(value).into()
    }
}

const STAR: Pixels = px(14.);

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

/// A rating as the panels show one, with nothing to press: its stars in the stars style,
/// its number in the numeric one.
pub fn shown(value: u8) -> Div {
    match rating_style() {
        RatingStyle::Stars => {
            let lit = (value + 10) / 20;
            let dots = rating_dots();

            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(1.))
                .children((1..=5u8).map(|star| face(star <= lit, dots)))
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
        set(if value == current { 0 } else { value }, window, cx);
    };
    match rating_style() {
        RatingStyle::Stars => {
            let shown = (current + 10) / 20;
            let dots = rating_dots();
            let hovered = hover_star(key);
            let mut stars = div()
                .id(("rating-stars", key as usize))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(1.))
                .on_hover(move |hovering, window, _| {
                    if !hovering {
                        clear_hover(key, window);
                    }
                });
            for star in 1..=5u8 {
                let filled = star <= shown;
                let set = set.clone();
                let face = if star <= hovered {
                    svg()
                        .path(icons::STAR)
                        .size(STAR)
                        .text_color(palette::accent())
                        .into_any_element()
                } else {
                    face(filled, dots)
                };
                stars = stars.child(
                    div()
                        .cursor_pointer()
                        .on_mouse_move(move |_, window, _| set_hover(key, star, window))
                        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                            cx.stop_propagation();
                            set(star * 20, window, cx);
                        })
                        .child(face),
                );
            }

            div().flex().items_center().child(stars)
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
