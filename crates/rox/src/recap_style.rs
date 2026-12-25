//! How the Timelines page is drawn. A style is a whole edition of the page: the surface it sits
//! on, the type its headline is set in and the way every chart draws its marks. The data, the
//! order and what a click does are the same in all of them.

use gpui::{
    AnyElement, Bounds, Div, FontWeight, PathBuilder, Pixels, Rgba, SharedString, TextCase, canvas,
    fill, point, prelude::*, px, rgb,
};
use rox_design::palette::{self, Mode, Scope};
use rox_design::{fonts, tokens};
use rox_panel_kit::plate;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Style {
    /// The workspace's own surface, fine lines.
    #[default]
    Plate,
    /// The workspace's surface, flats and cut corners.
    Vector,
    /// The look's light palette, curves.
    Print,
    /// The look's accent as the page, cells.
    Poster,
    /// Near black with a grid, outlines.
    Wire,
}

/// The way a style draws a chart's marks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Draw {
    #[default]
    Line,
    Step,
    Soft,
    Block,
    Wire,
}

/// How the genre bands are coloured. Every way starts from the look.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Colours {
    /// The look's neighbours on the wheel, a step further out each time.
    #[default]
    Shift,
    /// The look's own hue, light to dark.
    Tonal,
    /// The whole wheel, starting at the look.
    Spectrum,
}

/// How far round the wheel one shifted ink is from the next on its side, in radians.
const SHIFT_STEP: f32 = 24. * std::f32::consts::PI / 180.;

/// The least chroma a shifted or spectrum ink has, so a grey look still gives inks that can be
/// told apart.
const MIN_CHROMA: f32 = 0.06;

impl Colours {
    pub(crate) const ALL: [Colours; 3] = [Colours::Shift, Colours::Tonal, Colours::Spectrum];

    pub(crate) fn key(self) -> &'static str {
        match self {
            Colours::Shift => "shift",
            Colours::Tonal => "tonal",
            Colours::Spectrum => "spectrum",
        }
    }

    pub(crate) fn from_key(key: &str) -> Colours {
        Colours::ALL
            .into_iter()
            .find(|colours| colours.key() == key)
            .unwrap_or_default()
    }

    pub(crate) fn label(self) -> SharedString {
        match self {
            Colours::Shift => rox_i18n::t!("recap-colours-shift"),
            Colours::Tonal => rox_i18n::t!("recap-colours-tonal"),
            Colours::Spectrum => rox_i18n::t!("recap-colours-spectrum"),
        }
    }

    /// `count` inks worked out from `look`, each light or dark enough to stand off `ground`.
    /// Two shifted inks that touch sit on opposite sides of the look, one light and one dark.
    pub(crate) fn inks(self, look: Rgba, ground: Rgba, count: usize) -> Vec<Rgba> {
        let (_, chroma, hue) = palette::rgba_to_oklch(look);
        let (light, dark) = band_range(palette::rgba_to_oklch(ground).0);
        let mid = (light + dark) / 2.;

        (0..count)
            .map(|k| {
                let along = k as f32 / (count.max(2) - 1) as f32;
                let odd = k % 2 == 1;

                let (lightness, chroma, hue) = match self {
                    Colours::Tonal => (
                        light - along * (light - dark),
                        chroma * (0.95 - 0.5 * (along - 0.3).abs()),
                        hue,
                    ),

                    Colours::Shift => (
                        mid + if odd { -0.12 } else { 0.12 },
                        chroma.max(MIN_CHROMA) * 0.85,
                        hue + if odd { 1. } else { -1. } * k.div_ceil(2) as f32 * SHIFT_STEP,
                    ),

                    Colours::Spectrum => (
                        mid + 0.08,
                        chroma.clamp(MIN_CHROMA, 0.14),
                        hue + k as f32 * std::f32::consts::TAU / count as f32,
                    ),
                };

                palette::oklch_to_rgba(lightness, chroma, hue, 1.)
            })
            .collect()
    }
}

/// The lightest and the darkest a band may be on a ground of the given lightness. A light page
/// takes mid to dark bands and a dark one light to mid. A page flooded with a colour takes
/// whichever side of it has more room.
fn band_range(ground: f32) -> (f32, f32) {
    match ground {
        g if g >= 0.85 => (0.78, 0.3),
        g if g <= 0.3 => (0.88, 0.42),
        g if g >= 0.5 => (g - 0.12, 0.16),
        g => (0.95, g + 0.2),
    }
}

/// The grid a Wire page is ruled with.
const GRID_STEP: f32 = 24.;

/// How far in from a corner a Vector cut runs.
pub(crate) const CUT: f32 = 12.;

impl Style {
    pub(crate) const ALL: [Style; 5] = [
        Style::Plate,
        Style::Vector,
        Style::Print,
        Style::Poster,
        Style::Wire,
    ];

    /// The name a style is saved under.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Style::Plate => "plate",
            Style::Vector => "vector",
            Style::Print => "print",
            Style::Poster => "poster",
            Style::Wire => "wire",
        }
    }

    /// The style saved under `key`. Anything unknown is the workspace's own.
    pub(crate) fn from_key(key: &str) -> Style {
        Style::ALL
            .into_iter()
            .find(|style| style.key() == key)
            .unwrap_or_default()
    }

    pub(crate) fn label(self) -> SharedString {
        match self {
            Style::Plate => rox_i18n::t!("recap-style-plate"),
            Style::Vector => rox_i18n::t!("recap-style-vector"),
            Style::Print => rox_i18n::t!("recap-style-print"),
            Style::Poster => rox_i18n::t!("recap-style-poster"),
            Style::Wire => rox_i18n::t!("recap-style-wire"),
        }
    }

    pub(crate) fn draw(self) -> Draw {
        match self {
            Style::Plate => Draw::Line,
            Style::Vector => Draw::Step,
            Style::Print => Draw::Soft,
            Style::Poster => Draw::Block,
            Style::Wire => Draw::Wire,
        }
    }

    /// The colours the page draws with in this style, worked out from the look as it stands.
    /// None for a style that sits on the workspace's own surface.
    fn scope(self) -> Option<Scope> {
        let look = palette::accent();

        match self {
            Style::Plate | Style::Vector => None,

            // The look's own light palette, with the accent dark enough to read as ink on it.
            Style::Print => {
                let accent = held(look, 0., 0.58);
                Some(over(
                    palette::theme_palette(Mode::Light),
                    &[
                        ("accent", accent),
                        ("accent_hover", accent),
                        ("highlight", accent),
                        ("text_on_accent", palette::text_on(accent)),
                    ],
                ))
            }

            // The accent is the page, and everything on it is one ink at a few strengths.
            Style::Poster => {
                let ink = palette::text_on(look);
                let at = |a: u8| palette::alpha(ink, a);
                // What stands on the page, a tooltip or a control, steps away from the ink so
                // the ink still reads on it.
                let raised = |by: f32| palette::mix(look, palette::text_on(ink), by);
                Some(Scope::solid([
                    ("bg_root", look),
                    ("bg_panel", look),
                    ("bg_elevated", look),
                    ("bg_header", look),
                    ("bg_toolbar", look),
                    ("bg_input", raised(0.12)),
                    ("bg_control", raised(0.16)),
                    ("bg_control_active", raised(0.22)),
                    ("bg_control_hover", raised(0.26)),
                    ("bg_menubar", raised(0.2)),
                    ("bg_menu", raised(0.3)),
                    ("bg_menu_hover", raised(0.38)),
                    ("accent", ink),
                    ("accent_hover", ink),
                    ("highlight", ink),
                    ("text_on_accent", look),
                    ("text_bright", ink),
                    ("text", ink),
                    ("text_secondary", at(0xd0)),
                    ("text_dim", at(0xc0)),
                    ("text_muted", at(0xa8)),
                    ("text_faint", at(0x90)),
                    ("gridline", at(0x70)),
                    ("border", at(0x55)),
                    ("border_light", at(0x66)),
                ]))
            }

            // The look's dark palette on a deeper ground, the accent bright enough to carry a
            // hairline.
            Style::Wire => {
                let accent = held(look, 0.62, 1.);
                Some(over(
                    palette::theme_palette(Mode::Dark),
                    &[
                        ("bg_root", rgb(0x0b0b0b)),
                        ("accent", accent),
                        ("accent_hover", accent),
                        ("highlight", accent),
                        ("text_on_accent", palette::text_on(accent)),
                    ],
                ))
            }
        }
    }

    /// `text` set as this style's headline, `phrase` picked out in the accent.
    pub(crate) fn heading(self, text: impl Into<SharedString>, phrase: Option<&str>) -> Div {
        let text = text.into();

        match self {
            Style::Plate => plate::heading(text, phrase),

            Style::Vector => plate::heading_upright(text, phrase),

            Style::Print => plate::heading(text, phrase)
                .font_family(fonts::INTER)
                .font_weight(FontWeight::NORMAL),

            Style::Poster => plate::heading_upright(text, phrase).text_case(TextCase::Upper),

            Style::Wire => plate::heading_upright(text, phrase)
                .font_family(fonts::MARTIAN_MONO)
                .font_weight(FontWeight(fonts::MARTIAN_MONO_WEIGHT))
                .text_case(TextCase::Upper),
        }
    }

    /// The share of its design size the headline is set at. The mono face runs wide.
    pub(crate) fn type_scale(self) -> f32 {
        match self {
            Style::Wire => 0.66,
            _ => 1.,
        }
    }

    /// A card's frame: its corners, its edge and its ground.
    pub(crate) fn framed(self, card: Div) -> Div {
        let tint = palette::alpha(palette::accent(), 0x10);

        match self {
            Style::Plate => card
                .rounded(tokens::RADIUS)
                .bg(tint)
                .border_1()
                .border_color(palette::border()),

            Style::Vector => card
                .relative()
                .bg(tint)
                .border_1()
                .border_color(palette::border())
                .child(cut_corner()),

            Style::Print => card
                .rounded(px(10.))
                .bg(palette::alpha(palette::accent(), 0x18)),

            Style::Poster => card.border_2().border_color(palette::text_bright()),

            Style::Wire => card
                .border_1()
                .border_dashed()
                .border_color(palette::border_light()),
        }
    }

    /// The ground of what floats over the page, a tooltip say, always solid. A style with
    /// colours of its own takes it from them: the palette's opaque menu ground is the
    /// workspace's whatever scope is on.
    pub(crate) fn raised(self) -> Rgba {
        match self {
            Style::Plate | Style::Vector => palette::bg_menu_opaque(),
            Style::Print | Style::Poster | Style::Wire => palette::bg_menu(),
        }
    }

    /// How round a picture's corners are.
    pub(crate) fn art_radius(self) -> Pixels {
        match self {
            Style::Plate => px(2.),
            Style::Print => px(10.),
            Style::Vector | Style::Poster | Style::Wire => px(0.),
        }
    }
}

/// A style with its colours worked out, for one draw of the page.
pub(crate) struct Sheet {
    pub(crate) style: Style,
    scope: Option<Scope>,
    /// The workspace's accent, which a style's own colours may have replaced on the page.
    look: Rgba,
}

impl Sheet {
    pub(crate) fn new(style: Style) -> Sheet {
        Sheet {
            style,
            scope: style.scope(),
            look: palette::accent(),
        }
    }

    /// Runs `f` with the palette giving this style's colours. Elements take their colours as
    /// they're built, so the page has to be built inside.
    pub(crate) fn within<R>(&self, f: impl FnOnce() -> R) -> R {
        match &self.scope {
            Some(scope) => palette::scoped(scope, f),
            None => f(),
        }
    }

    /// The genre inks for this page. Call it inside `within`: they're set off the page's own
    /// ground.
    pub(crate) fn inks(&self, colours: Colours, count: usize) -> Vec<Rgba> {
        colours.inks(self.look, palette::bg_root(), count)
    }

    /// What lies behind the page, to fill its parent: nothing but the ground for most styles,
    /// the ruled grid for Wire. Call it inside `within`.
    pub(crate) fn backdrop(&self) -> Option<AnyElement> {
        (self.style == Style::Wire).then(grid)
    }
}

/// `color` with its lightness held between `darkest` and `lightest`, hue and chroma kept.
fn held(color: Rgba, darkest: f32, lightest: f32) -> Rgba {
    let (lightness, chroma, hue) = palette::rgba_to_oklch(color);
    palette::oklch_to_rgba(lightness.clamp(darkest, lightest), chroma, hue, color.a)
}

/// Every role of `base`, with the ones `changed` names taking its colours.
fn over(base: palette::Palette, changed: &[(&'static str, Rgba)]) -> Scope {
    let rest = palette::ROLES
        .iter()
        .map(|role| (role.name, (role.get)(&base)));

    Scope::solid(changed.iter().copied().chain(rest))
}

/// Faint rules every `GRID_STEP` across the whole of a `relative` parent.
fn grid() -> AnyElement {
    let line = palette::alpha(palette::text_bright(), 0x0d);

    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, _, window, _| {
            let (left, top) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
            let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));

            for column in 1..(width / GRID_STEP).ceil() as usize {
                let x = left + column as f32 * GRID_STEP;
                window.paint_quad(fill(
                    Bounds::from_corners(
                        point(px(x), px(top)),
                        point(px(x + 1.), px(top + height)),
                    ),
                    line,
                ));
            }

            for row in 1..(height / GRID_STEP).ceil() as usize {
                let y = top + row as f32 * GRID_STEP;
                window.paint_quad(fill(
                    Bounds::from_corners(
                        point(px(left), px(y)),
                        point(px(left + width), px(y + 1.)),
                    ),
                    line,
                ));
            }
        },
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

/// The top right corner of a `relative` parent cut off on the diagonal: the corner painted out
/// in the page's ground, and the cut edged like the parent's border.
pub(crate) fn cut_corner() -> AnyElement {
    let (ground, edge) = (palette::bg_root(), palette::border());

    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, _, window, _| {
            let (right, top) = (f32::from(bounds.right()), f32::from(bounds.origin.y));
            let (from, to) = (
                point(px(right - CUT), px(top)),
                point(px(right), px(top + CUT)),
            );

            // A pixel past the corner both ways, so the parent's own border is covered too.
            let mut corner = PathBuilder::fill();
            corner.move_to(from - point(px(0.), px(1.)));
            corner.line_to(point(px(right + 1.), px(top - 1.)));
            corner.line_to(to + point(px(1.), px(0.)));
            corner.close();
            if let Ok(path) = corner.build() {
                window.paint_path(path, ground);
            }

            let mut cut = PathBuilder::stroke(px(1.));
            cut.move_to(from);
            cut.line_to(to);
            if let Ok(path) = cut.build() {
                window.paint_path(path, edge);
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
    fn a_style_comes_back_from_its_key_and_an_unknown_key_is_the_workspaces_own() {
        for style in Style::ALL {
            assert_eq!(Style::from_key(style.key()), style);
        }

        assert_eq!(Style::from_key(""), Style::Plate);
        assert_eq!(Style::from_key("gone"), Style::Plate);
    }

    #[test]
    fn colours_come_back_from_their_key() {
        for colours in Colours::ALL {
            assert_eq!(Colours::from_key(colours.key()), colours);
        }
        assert_eq!(Colours::from_key(""), Colours::Shift);
    }

    #[test]
    fn every_ink_stands_inside_the_grounds_range() {
        let look = rgb(0xffb300);

        for ground in [rgb(0xececec), rgb(0x0b0b0b), look] {
            let (light, dark) = band_range(palette::rgba_to_oklch(ground).0);
            for colours in Colours::ALL {
                for ink in colours.inks(look, ground, 7) {
                    let lightness = palette::rgba_to_oklch(ink).0;
                    assert!(
                        lightness <= light + 0.02 && lightness >= dark - 0.02,
                        "{colours:?} gave {lightness} outside {dark} to {light}"
                    );
                }
            }
        }
    }

    #[test]
    fn shifted_inks_alternate_sides_of_the_look_and_tonal_ones_keep_its_hue() {
        let look = rgb(0x3aa0ff);
        let hue = |ink: Rgba| palette::rgba_to_oklch(ink).2;
        let turn = |ink: Rgba| {
            let d = (hue(ink) - hue(look)).rem_euclid(std::f32::consts::TAU);
            if d > std::f32::consts::PI {
                d - std::f32::consts::TAU
            } else {
                d
            }
        };

        let shifted = Colours::Shift.inks(look, rgb(0x0b0b0b), 5);
        assert!(turn(shifted[1]) > 0.2 && turn(shifted[2]) < -0.2);
        assert!(turn(shifted[3]) > turn(shifted[1]));

        for ink in Colours::Tonal.inks(look, rgb(0x0b0b0b), 5) {
            assert!(turn(ink).abs() < 0.12, "tonal ink turned {}", turn(ink));
        }
    }

    #[test]
    fn a_held_colour_keeps_inside_its_range() {
        let amber = rgb(0xffb300);
        let (bright, _, _) = palette::rgba_to_oklch(amber);

        let (ink, _, _) = palette::rgba_to_oklch(held(amber, 0., 0.58));
        assert!(bright > 0.58 && ink <= 0.585, "{bright} came down to {ink}");

        let navy = rgb(0x10204a);
        let (lifted, _, _) = palette::rgba_to_oklch(held(navy, 0.62, 1.));
        assert!(lifted >= 0.615, "{lifted}");

        let (left, _, _) = palette::rgba_to_oklch(held(amber, 0.62, 1.));
        assert!(
            (left - bright).abs() < 0.01,
            "a colour inside the range is left alone"
        );
    }
}
