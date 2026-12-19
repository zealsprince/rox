//! rox.music's plate language for app windows: a flood block in the look's accent, a display
//! heading in Martian Grotesk with one phrase slanted, small labels in Martian Mono, and a rail
//! with a tick scale down one side. Everything takes its colours from the palette, so it follows
//! whatever look is applied.

use gpui::{
    AnyElement, BorderStyle, Bounds, Div, FontStyle, FontWeight, HighlightStyle, PathBuilder,
    Pixels, Rgba, SharedString, StyledText, canvas, div, point, prelude::*, px, quad, relative,
    size, transparent_black,
};
use rox_design::{fonts, palette};

/// How far the rail sits in from its edge.
pub const RAIL_INSET: Pixels = px(14.);

/// Room content leaves beside a rail so the ticks never meet it.
pub const RAIL_ROOM: Pixels = px(30.);

/// Room content leaves above the seam along a rail's foot, clear of its longest ticks.
pub const SEAM_ROOM: Pixels = px(20.);

const TICK_STEP: f32 = 12.;
const TICK_SHORT: f32 = 4.;
const TICK_LONG_EVERY: usize = 8;
const TICK_LONG: f32 = 9.;
const RING: f32 = 11.;
const RAIL_MARGIN: f32 = 6.;
const SLASH: f32 = 11.;

/// A block filled with the look's accent, its text in the accent's own ink.
pub fn flood() -> Div {
    div()
        .bg(palette::accent())
        .text_color(palette::text_on_accent())
}

/// Martian Grotesk at the one weight rox bundles. Size it with `text_size`.
pub fn display() -> Div {
    div()
        .font_family(fonts::MARTIAN_GROTESK)
        .font_weight(FontWeight(fonts::MARTIAN_GROTESK_WEIGHT))
        .line_height(relative(1.05))
}

/// A display heading with the first `emphasis` inside `text` slanted and in the accent. Built
/// from a translated string, so the phrase is found rather than split out of it: a translation
/// that doesn't carry the phrase draws plain.
pub fn heading(text: impl Into<SharedString>, emphasis: Option<&str>) -> Div {
    let text = text.into();
    let found = emphasis
        .filter(|phrase| !phrase.is_empty())
        .and_then(|phrase| text.find(phrase).map(|at| (at..at + phrase.len(), phrase)));

    let styled = match found {
        Some((range, phrase)) => StyledText::new(text).with_highlights([(
            range,
            HighlightStyle {
                // cosmic-text falls back only to faces of the same style, and no CJK face is
                // italic, so a phrase the Martian faces can't draw would come out blank.
                font_style: slants(phrase).then_some(FontStyle::Italic),
                color: Some(palette::accent().into()),
                ..Default::default()
            },
        )]),
        None => StyledText::new(text),
    };

    display().text_color(palette::text_bright()).child(styled)
}

/// Whether the bundled Martian faces draw every character, judged on the ranges they cover
/// whole: Latin-1 and the basic Cyrillic alphabet.
fn slants(phrase: &str) -> bool {
    phrase
        .chars()
        .all(|ch| (ch as u32) <= 0xff || ('\u{0410}'..='\u{044f}').contains(&ch))
}

/// The last word of a heading, the phrase `heading` slants when no other phrase belongs to it.
/// A title with no spaces, as Japanese and Chinese ones are, is all one word.
pub fn last_word(text: &str) -> &str {
    text.split_whitespace().next_back().unwrap_or(text)
}

/// A small label in Martian Mono.
pub fn mono_label() -> Div {
    div()
        .font_family(fonts::MARTIAN_MONO)
        .font_weight(FontWeight(fonts::MARTIAN_MONO_WEIGHT))
        .text_size(gpui::rems(MONO_SIZE))
        .line_height(relative(1.4))
        .text_color(palette::text_muted())
}

/// The mono label's text size, in rems.
pub const MONO_SIZE: f32 = 0.6875;

/// The faces a plate sets side by side on one line.
#[derive(Clone, Copy)]
pub enum Face {
    Mono,
    Grotesk,
    /// The app font. Its rise is taken between Noto Sans (0.776) and Inter (0.728), the faces
    /// it is set in most.
    Body,
}

impl Face {
    /// Ascent less descent, in ems, from the font's hhea table.
    const fn rise(self) -> f32 {
        match self {
            Face::Mono | Face::Grotesk => 0.8,
            Face::Body => 0.75,
        }
    }
}

/// One baseline for text in different faces and sizes on a row. Taffy has no baselines for
/// gpui text, so `items_baseline` lines boxes up by their bottoms and a smaller face sits low.
/// gpui centres ascent plus descent in the line box, so pieces given one line height sit on one
/// baseline once each drops by half of what its face and size fall short of the deepest.
#[derive(Clone, Copy)]
pub struct Baseline {
    line: f32,
    depth: f32,
}

impl Baseline {
    /// `line` is the shared line height and `pieces` the faces and sizes on the row, all in rems.
    pub const fn new(line: f32, pieces: &[(Face, f32)]) -> Self {
        let mut depth = 0_f32;
        let mut i = 0;
        while i < pieces.len() {
            depth = depth.max(pieces[i].0.rise() * pieces[i].1);
            i += 1;
        }

        Baseline { line, depth }
    }

    pub fn row(&self) -> Div {
        div().flex().flex_row().items_start()
    }

    /// Sizes `el` and drops it onto the row's baseline.
    pub fn set(&self, el: Div, face: Face, size: f32) -> Div {
        el.text_size(gpui::rems(size))
            .line_height(gpui::rems(self.line))
            .relative()
            .top(gpui::rems((self.depth - face.rise() * size) / 2.))
    }
}

/// A plate number as the site writes it, two digits from 1: "03".
pub fn number(index: usize) -> SharedString {
    format!("{:02}", index + 1).into()
}

/// A plate number out of a total: "03 / 08".
pub fn count(index: usize, total: usize) -> SharedString {
    format!("{:02} / {:02}", index + 1, total).into()
}

/// The short accent bar that marks where a plate starts.
pub fn marker() -> Div {
    div().flex_none().w(px(24.)).h(px(3.)).bg(palette::accent())
}

/// A horizontal hairline with a comb hanging from it, a tick every 12px and a long one every
/// 96px counted from the left, and the accent marker over its start. Full width, 9px tall.
pub fn seam() -> AnyElement {
    let line = palette::alpha(palette::text_muted(), 0x94);
    let strong = palette::text_muted();
    let accent = palette::accent();

    div()
        .w_full()
        .h(px(TICK_LONG))
        .flex_none()
        .relative()
        .child(
            canvas(
                |_, _, _| (),
                move |bounds: Bounds<Pixels>, _, window, _| {
                    let left = f32::from(bounds.origin.x);
                    let top = f32::from(bounds.origin.y);
                    let width = f32::from(bounds.size.width);

                    fill(left, top, width, 1., line, window);

                    let combs = (width / TICK_STEP) as usize;
                    for i in 1..combs {
                        let long = i % TICK_LONG_EVERY == 0;
                        let len = if long { TICK_LONG } else { TICK_SHORT };
                        let color = if long { strong } else { line };
                        fill(left + i as f32 * TICK_STEP, top, 1., len, color, window);
                    }

                    fill(left, top, 24_f32.min(width), 3., accent, window);
                },
            )
            .absolute()
            .inset_0(),
        )
        .into_any_element()
}

fn fill(x: f32, y: f32, w: f32, h: f32, color: Rgba, window: &mut gpui::Window) {
    window.paint_quad(quad(
        Bounds::new(point(px(x), px(y)), size(px(w), px(h))),
        px(0.),
        color,
        px(0.),
        transparent_black(),
        BorderStyle::default(),
    ));
}

/// The rail down the right of its parent and the seam along its foot, drawn over a parent that
/// has to be `relative`. Hairlines with a tick every 12px and a long one every 96px, a ring where
/// the rail starts and a slash across the corner where the two meet.
pub fn rail() -> AnyElement {
    let line = palette::alpha(palette::text_muted(), 0x94);
    let strong = palette::text_muted();

    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, _, window, _| {
            let x = f32::from(bounds.origin.x + bounds.size.width - RAIL_INSET);
            let top = f32::from(bounds.origin.y) + RAIL_MARGIN;
            let bottom = f32::from(bounds.origin.y + bounds.size.height) - RAIL_MARGIN;
            if bottom - top <= RING + SLASH {
                return;
            }

            // The hairline starts under the ring rather than through it.
            fill(x, top + RING, 1., bottom - top - RING, line, window);

            let ticks = ((bottom - top - RING - SLASH) / TICK_STEP) as usize;
            for i in 1..=ticks {
                let y = top + RING / 2. + i as f32 * TICK_STEP;
                let long = i % TICK_LONG_EVERY == 0;
                let len = if long { TICK_LONG } else { TICK_SHORT };
                fill(
                    x - len,
                    y,
                    len,
                    1.,
                    if long { strong } else { line },
                    window,
                );
            }

            window.paint_quad(quad(
                Bounds::new(
                    point(px(x - RING / 2. + 0.5), px(top)),
                    size(px(RING), px(RING)),
                ),
                px(RING / 2.),
                transparent_black(),
                px(1.),
                strong,
                BorderStyle::default(),
            ));

            // The seam along the foot, counted out from the corner so its ticks line up with the
            // rail's.
            let left = f32::from(bounds.origin.x);
            fill(left, bottom, x - left, 1., line, window);

            let combs = ((x - left) / TICK_STEP) as usize;
            for i in 1..combs {
                let at = x - i as f32 * TICK_STEP;
                let long = i % TICK_LONG_EVERY == 0;
                let len = if long { TICK_LONG } else { TICK_SHORT };
                fill(
                    at,
                    bottom - len,
                    1.,
                    len,
                    if long { strong } else { line },
                    window,
                );
            }

            let mut slash = PathBuilder::stroke(px(1.));
            slash.move_to(point(px(x - SLASH / 2.), px(bottom + SLASH / 2.)));
            slash.line_to(point(px(x + SLASH / 2. + 1.), px(bottom - SLASH / 2.)));
            if let Ok(path) = slash.build() {
                window.paint_path(path, strong);
            }
        },
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_read_as_the_site_writes_them() {
        assert_eq!(number(0), "01");
        assert_eq!(count(2, 8), "03 / 08");
    }

    #[test]
    fn the_last_word_of_a_spaceless_title_is_the_title() {
        assert_eq!(last_word("An empty window"), "window");
        assert_eq!(last_word("クイックスタート"), "クイックスタート");
        assert_eq!(last_word(""), "");
    }

    #[test]
    fn only_phrases_the_martian_faces_draw_slant() {
        assert!(slants("2.0.0-rc.1"));
        assert!(slants("окно"));
        assert!(!slants("ウィンドウ"));
    }
}
