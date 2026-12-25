//! The charts on a Timelines year: genres as a stream, artists as eras, the listening clock,
//! release decades, the habits and the breadth. A chart takes its colours where it's built, so
//! it comes out in the style the page is being built in, and it draws its marks the way that
//! style draws: straight, stepped, curved, in cells or in outline.

use std::f32::consts::{PI, TAU};

use gpui::{
    AnyElement, App, BorderStyle, Bounds, Div, Font, FontWeight, Path, PathBuilder, Pixels, Rgba,
    ShapedLine, SharedString, TextRun, Window, canvas, div, fill, point, prelude::*, px, quad,
    size, transparent_black,
};
use rox_design::{fonts, palette, tokens};
use rox_panel_kit::plate;

use crate::recap_style::Draw;

/// How tall the genre stream is.
const STREAM_H: f32 = 200.;
/// A band thinner than this at its thickest goes without its name inside it.
const NAMED_FROM: f32 = 15.;
/// The side of the listening clock.
const CLOCK: f32 = 190.;
/// The clock's hole.
const CLOCK_HOLE: f32 = 30.;
/// How tall the habits chart is, and how far its spokes reach.
const HABITS_H: f32 = 230.;
const HABITS_REACH: f32 = 78.;
/// The side of the breadth rings.
pub(crate) const RINGS: f32 = 170.;
/// How tall a bar's track is.
const TRACK_H: f32 = 12.;
/// How far a stepped bar's ends lean.
const SLANT: f32 = 6.;

/// The page's colours as a chart's paint closure needs them, read while the page is built.
#[derive(Clone, Copy)]
struct Tones {
    accent: Rgba,
    bright: Rgba,
    muted: Rgba,
    border: Rgba,
    ground: Rgba,
    /// What an empty track or an unlit cell is filled with.
    wash: Rgba,
}

impl Tones {
    fn now() -> Tones {
        Tones {
            accent: palette::accent(),
            bright: palette::text_bright(),
            muted: palette::text_muted(),
            border: palette::border(),
            ground: palette::bg_root(),
            wash: palette::alpha(palette::text_bright(), 0x1c),
        }
    }
}

// ── Paths and text ──

fn lay(path: &mut PathBuilder, points: &[(f32, f32)]) {
    for (ix, &(x, y)) in points.iter().enumerate() {
        match ix {
            0 => path.move_to(point(px(x), px(y))),
            _ => path.line_to(point(px(x), px(y))),
        }
    }
}

/// The shape with `points` as its corners.
fn area(points: &[(f32, f32)]) -> Option<Path<Pixels>> {
    let mut path = PathBuilder::fill();
    lay(&mut path, points);
    path.close();
    path.build().ok()
}

/// A line through `points`, back to the first one when `closed`.
fn outline(
    points: &[(f32, f32)],
    thickness: f32,
    closed: bool,
    dash: &[f32],
) -> Option<Path<Pixels>> {
    let mut path = PathBuilder::stroke(px(thickness));
    if !dash.is_empty() {
        let dash: Vec<Pixels> = dash.iter().map(|&d| px(d)).collect();
        path = path.dash_array(&dash);
    }

    lay(&mut path, points);
    if closed {
        path.close();
    }
    path.build().ok()
}

fn paint(window: &mut Window, path: Option<Path<Pixels>>, color: Rgba) {
    if let Some(path) = path {
        window.paint_path(path, color);
    }
}

fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Bounds<Pixels> {
    Bounds::from_corners(point(px(x0), px(y0)), point(px(x1), px(y1)))
}

fn dot(window: &mut Window, (x, y): (f32, f32), radius: f32, color: Rgba) {
    window.paint_quad(
        fill(
            Bounds::new(
                point(px(x - radius), px(y - radius)),
                size(px(2. * radius), px(2. * radius)),
            ),
            color,
        )
        .corner_radii(px(radius)),
    );
}

/// A box with a line round it and nothing, or a tint, inside.
fn boxed(window: &mut Window, bounds: Bounds<Pixels>, inside: Rgba, line: Rgba) {
    window.paint_quad(quad(
        bounds,
        px(0.),
        inside,
        px(1.),
        line,
        BorderStyle::default(),
    ));
}

/// A closed curve through every point.
fn curve(points: &[(f32, f32)], path: &mut PathBuilder) {
    let count = points.len();
    if count < 3 {
        return lay(path, points);
    }

    let at = |ix: usize| points[ix % count];
    path.move_to(point(px(points[0].0), px(points[0].1)));

    for ix in 0..count {
        let (before, from, to, after) = (at(ix + count - 1), at(ix), at(ix + 1), at(ix + 2));
        path.cubic_bezier_to(
            point(px(to.0), px(to.1)),
            point(
                px(from.0 + (to.0 - before.0) / 6.),
                px(from.1 + (to.1 - before.1) / 6.),
            ),
            point(
                px(to.0 - (after.0 - from.0) / 6.),
                px(to.1 - (after.1 - from.1) / 6.),
            ),
        );
    }
    path.close();
}

#[derive(Clone, Copy, PartialEq)]
enum Anchor {
    Start,
    Middle,
    End,
}

/// A face, a size and a colour for text painted inside a chart.
#[derive(Clone)]
struct Type {
    font: Font,
    size: f32,
    color: Rgba,
}

impl Type {
    fn mono(size: f32, color: Rgba) -> Type {
        let mut font = gpui::font(fonts::MARTIAN_MONO);
        font.weight = FontWeight(fonts::MARTIAN_MONO_WEIGHT);
        Type { font, size, color }
    }

    fn name(size: f32, color: Rgba) -> Type {
        let mut font = gpui::font(fonts::family());
        font.weight = FontWeight::SEMIBOLD;
        Type { font, size, color }
    }

    fn shape(&self, text: &SharedString, window: &mut Window) -> ShapedLine {
        let run = TextRun {
            len: text.len(),
            font: self.font.clone(),
            color: self.color.into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };

        window
            .text_system()
            .shape_line(text.clone(), px(self.size), &[run], None)
    }

    /// The box one line of `text` takes with its middle at `at`'s height.
    fn place(&self, line: &ShapedLine, at: (f32, f32), anchor: Anchor) -> Bounds<Pixels> {
        let width = f32::from(line.width);
        let x = match anchor {
            Anchor::Start => at.0,
            Anchor::Middle => at.0 - width / 2.,
            Anchor::End => at.0 - width,
        };
        let height = self.size * 1.3;

        Bounds::new(
            point(px(x), px(at.1 - height / 2.)),
            size(px(width), px(height)),
        )
    }

    /// One line of text with its middle at `at`'s height.
    fn paint(
        &self,
        text: &SharedString,
        at: (f32, f32),
        anchor: Anchor,
        window: &mut Window,
        cx: &mut App,
    ) {
        let line = self.shape(text, window);
        let spot = self.place(&line, at, anchor);
        let _ = line.paint(spot.origin, spot.size.height, window, cx);
    }
}

// ── Keys ──

/// What a key's swatch looks like: filled as most marks are, or a line round nothing for a
/// mark the chart draws as an outline.
#[derive(Clone, Copy)]
pub(crate) enum Mark {
    Filled(Rgba),
    Boxed(Rgba),
}

impl From<Rgba> for Mark {
    fn from(color: Rgba) -> Mark {
        Mark::Filled(color)
    }
}

/// One swatch with what it stands for.
pub(crate) fn key_entry(mark: Mark, name: SharedString, draw: Draw) -> Div {
    let swatch = div().size(px(9.)).flex_none();
    let swatch = match (mark, draw) {
        (Mark::Boxed(color), _) | (Mark::Filled(color), Draw::Wire) => {
            swatch.border_1().border_color(color)
        }
        (Mark::Filled(color), Draw::Soft) => swatch.rounded_full().bg(color),
        (Mark::Filled(color), Draw::Line) => swatch.rounded(px(2.)).bg(color),
        (Mark::Filled(color), _) => swatch.bg(color),
    };

    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(5.))
        .child(swatch)
        .child(
            div()
                .text_xs()
                .text_color(palette::text_secondary())
                .child(name),
        )
}

/// A row of swatches with what each one stands for, wrapping where it runs out of room.
pub(crate) fn key<M: Into<Mark>>(
    entries: impl IntoIterator<Item = (M, SharedString)>,
    draw: Draw,
) -> Div {
    key_row().children(
        entries
            .into_iter()
            .map(|(mark, name)| key_entry(mark.into(), name, draw)),
    )
}

/// The row a key's entries sit in.
pub(crate) fn key_row() -> Div {
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_x(tokens::SPACE_MD)
        .gap_y(px(2.))
}

/// The same swatches one under the other.
pub(crate) fn key_stack<M: Into<Mark>>(
    entries: impl IntoIterator<Item = (M, SharedString)>,
    draw: Draw,
) -> Div {
    div().flex().flex_col().gap(px(2.)).children(
        entries
            .into_iter()
            .map(|(mark, name)| key_entry(mark.into(), name, draw)),
    )
}

// ── The stream ──

/// Each series' top and bottom at every tick, in a box `height` tall. The fullest tick fills
/// the box and the others are measured against it. Bands hang around the middle line, or stand
/// on the floor when `standing`.
fn stream_bands(series: &[&[u64]], height: f32, standing: bool) -> Vec<Vec<(f32, f32)>> {
    let ticks = series.iter().map(|s| s.len()).min().unwrap_or(0);
    let totals: Vec<u64> = (0..ticks)
        .map(|i| series.iter().map(|s| s[i]).sum())
        .collect();
    let most = totals.iter().copied().max().unwrap_or(0);
    if most == 0 {
        return vec![vec![(height / 2., height / 2.); ticks]; series.len()];
    }

    let tall = |v: u64| v as f32 / most as f32 * height;
    let mut edge: Vec<f32> = totals
        .iter()
        .map(|&total| match standing {
            true => height - tall(total),
            false => (height - tall(total)) / 2.,
        })
        .collect();

    series
        .iter()
        .map(|amounts| {
            let band: Vec<(f32, f32)> = (0..ticks)
                .map(|i| (edge[i], edge[i] + tall(amounts[i])))
                .collect();
            edge = band.iter().map(|&(_, low)| low).collect();
            band
        })
        .collect()
}

/// Where a band is thickest, and how thick it is there.
fn thickest(band: &[(f32, f32)]) -> (usize, f32) {
    band.iter()
        .enumerate()
        .fold((0, 0.), |(best, most), (i, &(top, low))| {
            match low - top > most {
                true => (i, low - top),
                false => (best, most),
            }
        })
}

/// The ticks where a band is thick enough to carry its name, thickest first.
fn name_spots(band: &[(f32, f32)]) -> Vec<usize> {
    let mut spots: Vec<usize> = (0..band.len())
        .filter(|&i| band[i].1 - band[i].0 > NAMED_FROM)
        .collect();
    spots.sort_by(|&a, &b| (band[b].1 - band[b].0).total_cmp(&(band[a].1 - band[a].0)));
    spots
}

/// How far a curved join has got from one tick's height to the next's, `along` of the way
/// across. The join is a cubic with both handles halfway across, so across runs
/// `1.5s - 1.5s² + s³` and height `3s² - 2s³`.
fn eased(along: f32) -> f32 {
    let (mut low, mut high) = (0_f32, 1_f32);
    for _ in 0..20 {
        let s = (low + high) / 2.;
        match 1.5 * s - 1.5 * s * s + s * s * s < along {
            true => low = s,
            false => high = s,
        }
    }

    let s = (low + high) / 2.;
    3. * s * s - 2. * s * s * s
}

/// A band's top and bottom between two ticks, `at` counted in ticks, as the style joins them:
/// straight, by a flat that jumps halfway, or by an eased curve.
fn band_at(band: &[(f32, f32)], at: f32, draw: Draw) -> (f32, f32) {
    let last = band.len().saturating_sub(1);
    let before = (at.max(0.).floor() as usize).min(last);
    let after = (before + 1).min(last);
    let along = (at - before as f32).clamp(0., 1.);

    let along = match draw {
        Draw::Step => return band[if along < 0.5 { before } else { after }],
        Draw::Soft => eased(along),
        _ => along,
    };

    (
        band[before].0 + (band[after].0 - band[before].0) * along,
        band[before].1 + (band[after].1 - band[before].1) * along,
    )
}

/// The band and the tick under a point in a stream `width` wide, the point measured from the
/// stream's top left.
pub(crate) fn stream_pick(
    series: &[&[u64]],
    draw: Draw,
    (x, y): (f32, f32),
    width: f32,
) -> Option<(usize, usize)> {
    let block = draw == Draw::Block;
    let bands = stream_bands(series, STREAM_H, block);
    let ticks = bands.first().map_or(0, Vec::len);
    if ticks == 0 || width <= 0. || !(0. ..=width).contains(&x) {
        return None;
    }

    // A column stands in the middle of its share and leaves the edges of it empty.
    if block {
        let share = width / ticks as f32;
        let tick = ((x / share) as usize).min(ticks - 1);
        let off = (x - (tick as f32 + 0.5) * share).abs();
        if off > share * 0.41 {
            return None;
        }

        return bands
            .iter()
            .position(|band| {
                band[tick].1 - band[tick].0 >= 1.5 && (band[tick].0..band[tick].1).contains(&y)
            })
            .map(|band| (band, tick));
    }

    let at = x / width * (ticks - 1) as f32;
    let tick = (at.round() as usize).min(ticks - 1);

    bands
        .iter()
        .position(|band| {
            let (top, low) = band_at(band, at, draw);
            low - top >= 0.5 && (top..low).contains(&y)
        })
        .map(|band| (band, tick))
}

/// A band's edge added to a path, the way the style joins two ticks: straight, by a flat that
/// jumps halfway, or by an eased curve.
fn join(path: &mut PathBuilder, points: &[(f32, f32)], draw: Draw, lead: bool) {
    for (ix, &(x, y)) in points.iter().enumerate() {
        let to = point(px(x), px(y));
        if ix == 0 {
            match lead {
                true => path.move_to(to),
                false => path.line_to(to),
            }
            continue;
        }

        let (before_x, before_y) = points[ix - 1];
        let half = (before_x + x) / 2.;
        match draw {
            Draw::Step => {
                path.line_to(point(px(half), px(before_y)));
                path.line_to(point(px(half), px(y)));
                path.line_to(to);
            }

            Draw::Soft => {
                path.cubic_bezier_to(to, point(px(half), px(before_y)), point(px(half), px(y)))
            }

            _ => path.line_to(to),
        }
    }
}

/// Named amounts over time as stacked bands, one ink each. Columns in cells, a stream around
/// the middle line in every other style. With a band picked, the others fade.
pub(crate) fn stream(
    series: Vec<(SharedString, Vec<u64>)>,
    inks: Vec<Rgba>,
    draw: Draw,
    picked: Option<usize>,
) -> AnyElement {
    let tone = Tones::now();
    let block = draw == Draw::Block;

    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, _, window, cx| {
            let amounts: Vec<&[u64]> = series.iter().map(|(_, v)| v.as_slice()).collect();
            let bands = stream_bands(&amounts, STREAM_H, block);
            let ticks = bands.first().map_or(0, Vec::len);
            if ticks == 0 || inks.is_empty() {
                return;
            }

            let (left, top) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
            let width = f32::from(bounds.size.width);
            let ink = |k: usize| {
                let ink = inks[k % inks.len()];
                match picked {
                    Some(picked) if picked != k => palette::alpha(ink, 0x48),
                    _ => ink,
                }
            };

            if block {
                let column = width / ticks as f32 * 0.82;
                for (k, band) in bands.iter().enumerate() {
                    for (i, &(from, to)) in band.iter().enumerate() {
                        if to - from < 1.5 {
                            continue;
                        }

                        let mid = left + (i as f32 + 0.5) / ticks as f32 * width;
                        window.paint_quad(fill(
                            rect(
                                (mid - column / 2.).round(),
                                (top + from).round(),
                                (mid + column / 2.).round(),
                                (top + to).round() - 1.,
                            ),
                            ink(k),
                        ));
                    }
                }
                return;
            }

            let across = |i: usize| left + i as f32 / (ticks - 1).max(1) as f32 * width;

            for (k, band) in bands.iter().enumerate() {
                if thickest(band).1 < 0.5 {
                    continue;
                }

                let over: Vec<(f32, f32)> =
                    (0..ticks).map(|i| (across(i), top + band[i].0)).collect();
                let under: Vec<(f32, f32)> = (0..ticks)
                    .rev()
                    .map(|i| (across(i), top + band[i].1))
                    .collect();
                let shape = |mut path: PathBuilder| {
                    join(&mut path, &over, draw, true);
                    join(&mut path, &under, draw, false);
                    path.close();
                    path.build().ok()
                };

                let (inside, edge, edge_w) = match draw {
                    Draw::Wire => (palette::alpha(ink(k), 0x24), ink(k), 1.3),
                    _ => (ink(k), tone.ground, 1.),
                };
                paint(window, shape(PathBuilder::fill()), inside);
                paint(window, shape(PathBuilder::stroke(px(edge_w))), edge);
            }

            // Names go on once every band is down, so none is painted over. A band is named
            // at its thickest tick where the name stays inside the band and clear of the ones
            // already placed, and goes without where there's no such tick. The key names it
            // either way.
            let mut placed: Vec<Bounds<Pixels>> = Vec::new();
            for (k, band) in bands.iter().enumerate() {
                if picked.is_some_and(|picked| picked != k) {
                    continue;
                }

                let color = match draw {
                    Draw::Wire => ink(k),
                    _ => palette::text_on(ink(k)),
                };
                let name = Type::name(11., color);
                let line = name.shape(&series[k].0, window);

                let spot = name_spots(band).into_iter().find_map(|at| {
                    let (anchor, x) = match at {
                        0 => (Anchor::Start, across(at) + 6.),
                        at if at == ticks - 1 => (Anchor::End, across(at) - 6.),
                        at => (Anchor::Middle, across(at)),
                    };
                    let middle = top + (band[at].0 + band[at].1) / 2.;
                    let spot = name.place(&line, (x, middle), anchor);

                    // The glyphs stand a couple of pixels inside the line's box.
                    let (head, foot) = (
                        f32::from(spot.top()) + 2. - top,
                        f32::from(spot.bottom()) - 2. - top,
                    );
                    let inside = [spot.left(), spot.right()].into_iter().all(|x| {
                        let at = (f32::from(x) - left) / width * (ticks - 1) as f32;
                        let (from, to) = band_at(band, at, draw);
                        x >= bounds.left() && x <= bounds.right() && from <= head && to >= foot
                    });
                    let clear = placed.iter().all(|other| !other.intersects(&spot));
                    (inside && clear).then_some(spot)
                });

                if let Some(spot) = spot {
                    let _ = line.paint(spot.origin, spot.size.height, window, cx);
                    placed.push(spot);
                }
            }
        },
    )
    .w_full()
    .h(px(STREAM_H))
    .into_any_element()
}

/// How tall one year's line is drawn.
const YEAR_LINE_H: f32 = 34.;

/// One year's weeks as a single line on its own floor, each height from 0 to 1: a line, a
/// staircase, a filled curve, or a row of cells inked by how much was heard.
pub(crate) fn year_line(heights: Vec<f32>, draw: Draw) -> AnyElement {
    let tone = Tones::now();

    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, _, window, _| {
            let count = heights.len();
            if count == 0 {
                return;
            }

            let (left, top) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
            let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));

            if draw == Draw::Block {
                let cell_w = width / count as f32;
                let (y0, y1) = ((top + height * 0.25).round(), (top + height * 0.75).round());
                window.paint_quad(fill(rect(left, y0, left + width, y1), tone.wash));

                for (i, &heard) in heights.iter().enumerate() {
                    if heard < 0.02 {
                        continue;
                    }

                    let strength = 0.2 + 0.8 * heard.clamp(0., 1.);
                    window.paint_quad(fill(
                        rect(
                            (left + i as f32 * cell_w).round(),
                            y0,
                            (left + (i + 1) as f32 * cell_w).round() - 1.,
                            y1,
                        ),
                        palette::alpha(tone.accent, (strength * 255.) as u8),
                    ));
                }
                return;
            }

            // The floor a pixel off the bottom, and room above for the stroke.
            let floor = top + height - 1.;
            let rise = height - 3.;
            let points: Vec<(f32, f32)> = heights
                .iter()
                .enumerate()
                .map(|(i, &heard)| {
                    (
                        left + i as f32 / (count - 1).max(1) as f32 * width,
                        floor - heard.clamp(0., 1.) * rise,
                    )
                })
                .collect();

            window.paint_quad(fill(rect(left, floor, left + width, floor + 1.), tone.wash));

            if draw == Draw::Soft {
                let mut under = PathBuilder::fill();
                join(&mut under, &points, draw, true);
                under.line_to(point(px(left + width), px(floor)));
                under.line_to(point(px(left), px(floor)));
                under.close();
                paint(
                    window,
                    under.build().ok(),
                    palette::alpha(tone.accent, 0x38),
                );
            }

            let thickness = match draw {
                Draw::Wire => 0.9,
                Draw::Step => 1.4,
                _ => 1.3,
            };
            let mut line = PathBuilder::stroke(px(thickness));
            join(&mut line, &points, draw, true);
            paint(window, line.build().ok(), tone.accent);
        },
    )
    .w_full()
    .h(px(YEAR_LINE_H))
    .into_any_element()
}

/// The row a chart's tick labels sit in. Under columns each label sits in the middle of its
/// column. Under a stream the first and last sit at the ends.
pub(crate) fn tick_row(draw: Draw) -> Div {
    let row = div().flex().flex_row().w_full();
    match draw {
        Draw::Block => row,
        _ => row.justify_between(),
    }
}

/// One tick's label.
pub(crate) fn tick(label: SharedString, draw: Draw) -> Div {
    let tick = plate::mono_label().child(label);
    match draw {
        Draw::Block => tick.flex_1().min_w_0().text_center().truncate(),
        _ => tick,
    }
}

/// Labels each at the start of its even share of the row, for marks that begin there. A label
/// wider than its share runs on into the next one's, so leave that one empty.
pub(crate) fn starts(labels: impl IntoIterator<Item = SharedString>) -> Div {
    div()
        .flex()
        .flex_row()
        .w_full()
        .children(labels.into_iter().map(|label| {
            div()
                .flex_1()
                .min_w_0()
                .child(plate::mono_label().whitespace_nowrap().child(label))
        }))
}

// ── Bars ──

/// A track with spans drawn on it. A span is where it starts and ends, from 0 to 1 across the
/// track, and how strong it is, from 0 to 1.
pub(crate) fn track(spans: Vec<(f32, f32, f32)>, draw: Draw) -> impl IntoElement {
    let tone = Tones::now();

    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, _, window, _| {
            let (left, top) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
            let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            let round = match draw {
                Draw::Soft => height / 2.,
                Draw::Line => 2.,
                _ => 0.,
            };

            match draw {
                Draw::Wire => boxed(window, bounds, transparent_black().into(), tone.border),
                _ => window.paint_quad(fill(bounds, tone.wash).corner_radii(px(round))),
            }

            for &(from, to, strength) in &spans {
                let (x0, x1) = (
                    (left + from.clamp(0., 1.) * width).round(),
                    (left + to.clamp(0., 1.) * width).round(),
                );
                if x1 - x0 < 1. {
                    continue;
                }

                let strength = (strength.clamp(0., 1.) * 255.) as u8;
                let color = palette::alpha(tone.accent, strength);

                match draw {
                    Draw::Step if x1 - x0 > 2. * SLANT => paint(
                        window,
                        area(&[
                            (x0 + SLANT, top),
                            (x1, top),
                            (x1 - SLANT, top + height),
                            (x0, top + height),
                        ]),
                        color,
                    ),

                    // Cells five wide with two between.
                    Draw::Block => {
                        let mut x = x0;
                        while x < x1 {
                            window.paint_quad(fill(
                                rect(x, top, (x + 5.).min(x1), top + height),
                                color,
                            ));
                            x += 7.;
                        }
                    }

                    Draw::Wire => boxed(
                        window,
                        rect(x0, top, x1, top + height),
                        palette::alpha(tone.accent, strength / 5),
                        color,
                    ),

                    _ => window.paint_quad(
                        fill(rect(x0, top, x1, top + height), color)
                            .corner_radii(px(round.min((x1 - x0) / 2.))),
                    ),
                }
            }
        },
    )
    .w_full()
    .h(px(TRACK_H))
}

/// The stretches of weeks with anything in them, as spans across a track. A stretch is as
/// strong as its average week against the fullest week, and never so faint it can't be seen.
pub(crate) fn runs(amounts: &[u64]) -> Vec<(f32, f32, f32)> {
    let most = amounts.iter().copied().max().unwrap_or(0);
    if most == 0 {
        return Vec::new();
    }

    let count = amounts.len() as f32;
    let mut spans = Vec::new();
    let mut from = None;

    for ix in 0..=amounts.len() {
        let heard = amounts.get(ix).is_some_and(|&v| v > 0);
        match (from, heard) {
            (None, true) => from = Some(ix),

            (Some(start), false) => {
                let run = &amounts[start..ix];
                let mean = run.iter().sum::<u64>() as f32 / run.len() as f32;
                spans.push((
                    start as f32 / count,
                    ix as f32 / count,
                    0.35 + 0.65 * mean / most as f32,
                ));
                from = None;
            }

            _ => {}
        }
    }

    spans
}

/// A row of cells, the first `lit` in `color` and the rest washed out, with a line round the
/// one that's `marked`.
pub(crate) fn cells(
    count: usize,
    lit: usize,
    marked: Option<usize>,
    color: Rgba,
    height: f32,
) -> impl IntoElement {
    let tone = Tones::now();

    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, _, window, _| {
            let (left, top) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
            let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            let step = width / count.max(1) as f32;

            for ix in 0..count {
                let cell = rect(
                    (left + ix as f32 * step).round(),
                    top,
                    (left + (ix + 1) as f32 * step).round() - 2.,
                    top + height,
                );
                let inside = if ix < lit { color } else { tone.wash };

                match marked == Some(ix) {
                    true => boxed(window, cell, inside, tone.bright),
                    false => window.paint_quad(fill(cell, inside)),
                }
            }
        },
    )
    .w_full()
    .h(px(height))
}

// ── The clock ──

/// How far out a point on an octagon is, against the circle round it, at an angle. A corner
/// falls every eighth of a turn.
fn facet(angle: f32) -> f32 {
    let eighth = PI / 4.;
    (eighth / 2.).cos() / (angle.rem_euclid(eighth) - eighth / 2.).cos()
}

/// Each hour as its share of the whole day's time. A year with a tenth of another's listening
/// still draws a dial the same size, so the two can be compared hour by hour.
fn day_shares(hours: &[u64; 24]) -> [f32; 24] {
    let total: u64 = hours.iter().sum();
    hours.map(|ms| match total {
        0 => 0.,
        total => ms as f32 / total as f32,
    })
}

/// A day's hours round a dial, midnight at the top, against the usual year's. Wedges with the
/// usual year as a line round them, an octagon of flat wedges, round-ended spokes, or rings of
/// cells with the usual year's cell boxed.
pub(crate) fn clock(hours: &[u64; 24], usual: Option<&[u64; 24]>, draw: Draw) -> AnyElement {
    let tone = Tones::now();
    let hours = day_shares(hours);
    let usual = usual.map(day_shares);
    let most = hours
        .iter()
        .chain(usual.iter().flatten())
        .copied()
        .fold(0., f32::max);

    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, _, window, cx| {
            if most <= 0. {
                return;
            }

            let side = f32::from(bounds.size.width).min(f32::from(bounds.size.height));
            let mid = (
                f32::from(bounds.origin.x) + f32::from(bounds.size.width) / 2.,
                f32::from(bounds.origin.y) + f32::from(bounds.size.height) / 2.,
            );
            let (inner, outer) = (CLOCK_HOLE, side / 2. - 4.);
            let faceted = draw == Draw::Step;

            let at = |r: f32, a: f32| {
                let r = if faceted { r * facet(a) } else { r };
                (mid.0 + r * a.sin(), mid.1 - r * a.cos())
            };
            let reach = |v: f32| inner + (outer - inner) * (v / most);

            // A wedge between two angles and two radii. An octagon's side is straight, so its
            // wedge is four corners. A round one is cut into short sides.
            let wedge = |a0: f32, a1: f32, r0: f32, r1: f32| {
                let cuts = if faceted { 1 } else { 4 };
                let along = |r: f32, k: usize| at(r, a0 + (a1 - a0) * k as f32 / cuts as f32);
                (0..=cuts)
                    .map(|k| along(r1, k))
                    .chain((0..=cuts).rev().map(|k| along(r0, k)))
                    .collect::<Vec<_>>()
            };

            // A round-ended bar along one angle.
            let spoke = |a: f32, to: f32| {
                let (from, to) = (inner + 5., to.max(inner + 5.));
                let (dir, half) = ((a.sin(), -a.cos()), 3.5);
                let cap = |r: f32, turn: f32| {
                    (0..=6).map(move |k| {
                        let b = a + turn + PI * k as f32 / 6.;
                        (
                            mid.0 + dir.0 * r + half * b.cos(),
                            mid.1 + dir.1 * r + half * b.sin(),
                        )
                    })
                };
                cap(to, -PI).chain(cap(from, 0.)).collect::<Vec<_>>()
            };

            let step = TAU / 24.;
            let gap = 0.025;
            let levels = 5;

            for (i, &heard) in hours.iter().enumerate() {
                let (a0, a1) = (i as f32 * step + gap, (i + 1) as f32 * step - gap);
                let middle = (i as f32 + 0.5) * step;

                match draw {
                    Draw::Soft => {
                        paint(window, area(&spoke(middle, outer - 4.)), tone.wash);
                        if heard > 0. {
                            paint(window, area(&spoke(middle, reach(heard) - 4.)), tone.accent);
                        }
                    }

                    Draw::Block => {
                        let lit = match heard > 0. {
                            true => ((heard / most * levels as f32).round() as usize).max(1),
                            false => 0,
                        };
                        let marked = usual.map(|usual| {
                            ((usual[i] / most * levels as f32) as usize).min(levels - 1)
                        });

                        for level in 0..levels {
                            let ring =
                                |l: usize| inner + (outer - inner) * l as f32 / levels as f32;
                            let cell = wedge(a0, a1, ring(level) + 1., ring(level + 1) - 1.);
                            let inside = if level < lit { tone.accent } else { tone.wash };

                            paint(window, area(&cell), inside);
                            if marked == Some(level) {
                                paint(window, outline(&cell, 1., true, &[]), tone.bright);
                            }
                        }
                    }

                    Draw::Wire => {
                        let whole = wedge(a0, a1, inner, outer);
                        paint(window, outline(&whole, 0.6, true, &[]), tone.border);

                        if heard > 0. {
                            let part = wedge(a0, a1, inner, reach(heard));
                            paint(window, area(&part), palette::alpha(tone.accent, 0x33));
                            paint(window, outline(&part, 1., true, &[]), tone.accent);
                        }
                    }

                    _ => {
                        paint(window, area(&wedge(a0, a1, inner, outer)), tone.wash);
                        if heard > 0. {
                            paint(
                                window,
                                area(&wedge(a0, a1, inner, reach(heard))),
                                tone.accent,
                            );
                        }
                    }
                }
            }

            // The usual year, a line through each hour's reach. Cells box it instead.
            if let Some(usual) = usual.filter(|_| draw != Draw::Block) {
                let points: Vec<(f32, f32)> = usual
                    .iter()
                    .enumerate()
                    .map(|(i, &v)| at(reach(v), (i as f32 + 0.5) * step))
                    .collect();

                match draw {
                    Draw::Soft => {
                        let mut path = PathBuilder::stroke(px(1.2));
                        curve(&points, &mut path);
                        paint(window, path.build().ok(), tone.bright);
                    }

                    Draw::Step => paint(window, outline(&points, 1.3, true, &[]), tone.bright),

                    _ => {
                        paint(window, outline(&points, 1., true, &[]), tone.bright);
                        for &at in &points {
                            dot(window, at, 1.6, tone.bright);
                        }
                    }
                }
            }

            let hour = Type::mono(9., tone.muted);
            for (label, dx, dy) in [
                ("00", 0., -17.),
                ("06", 17., 0.),
                ("12", 0., 17.),
                ("18", -17., 0.),
            ] {
                hour.paint(
                    &SharedString::from(label),
                    (mid.0 + dx, mid.1 + dy),
                    Anchor::Middle,
                    window,
                    cx,
                );
            }
        },
    )
    .size(px(CLOCK))
    .flex_none()
    .into_any_element()
}

// ── The habits ──

/// How tall a habit's row of cells is.
const HABIT_ROW_H: f32 = 30.;

/// Which habit a point in the chart's box is on: the spoke it's nearest round the centre, or
/// in cells the row it's in. None at the very centre, where every spoke meets.
pub(crate) fn habit_at(
    draw: Draw,
    (x, y): (f32, f32),
    (width, height): (f32, f32),
) -> Option<usize> {
    if draw == Draw::Block {
        let row = (y / HABIT_ROW_H).floor();
        return (0. ..5.).contains(&row).then_some(row as usize);
    }

    let (dx, dy) = (x - width / 2., y - (height / 2. + 4.));
    if dx.hypot(dy) < 6. {
        return None;
    }

    // Clockwise from straight up, as the spokes are laid.
    let turn = dx.atan2(-dy).rem_euclid(TAU);
    Some((turn / (TAU / 5.)).round() as usize % 5)
}

/// Five habits from 0 to 1, for the usual year and then the year showing, on five spokes. In
/// cells each habit is a meter with the usual year's cell boxed.
pub(crate) fn habits(
    names: [SharedString; 5],
    now: [f32; 5],
    usual: Option<[f32; 5]>,
    draw: Draw,
) -> AnyElement {
    let tone = Tones::now();

    if draw == Draw::Block {
        let meter = 12;
        let rows = names.into_iter().enumerate().map(|(i, name)| {
            let lit = (now[i].clamp(0., 1.) * meter as f32).round() as usize;
            let marked = usual
                .map(|usual| (usual[i].clamp(0., 1.) * meter as f32).round() as usize)
                .and_then(|at| at.checked_sub(1));

            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_SM)
                .h(px(HABIT_ROW_H))
                .child(
                    plate::mono_label()
                        .w(px(124.))
                        .flex_none()
                        .truncate()
                        .child(name),
                )
                .child(cells(meter, lit, marked, tone.accent, 12.))
        });

        return div().flex().flex_col().children(rows).into_any_element();
    }

    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, _, window, cx| {
            let mid = (
                f32::from(bounds.origin.x) + f32::from(bounds.size.width) / 2.,
                f32::from(bounds.origin.y) + f32::from(bounds.size.height) / 2. + 4.,
            );
            // A narrow page leaves less room beside the chart for the names.
            let reach = HABITS_REACH
                .min(f32::from(bounds.size.width) / 2. - 70.)
                .max(30.);
            let at = |i: usize, r: f32| {
                let a = i as f32 / 5. * TAU;
                (mid.0 + r * a.sin(), mid.1 - r * a.cos())
            };
            let corners = |r: f32| (0..5).map(|i| at(i, r)).collect::<Vec<_>>();

            let dash: &[f32] = match draw {
                Draw::Line | Draw::Wire => &[3., 3.],
                _ => &[],
            };

            for part in [0.5, 1.] {
                let ring = match draw {
                    Draw::Step => corners(reach * part),
                    _ => (0..48)
                        .map(|k| {
                            let a = k as f32 / 48. * TAU;
                            (
                                mid.0 + reach * part * a.sin(),
                                mid.1 - reach * part * a.cos(),
                            )
                        })
                        .collect(),
                };
                paint(window, outline(&ring, 1., true, dash), tone.border);
            }

            let label = Type::mono(9.5, tone.muted);
            for (i, name) in names.iter().enumerate() {
                paint(
                    window,
                    outline(&[mid, at(i, reach)], 1., false, dash),
                    tone.border,
                );

                let (x, y) = at(i, reach + 12.);
                let anchor = match x - mid.0 {
                    d if d.abs() < 4. => Anchor::Middle,
                    d if d > 0. => Anchor::Start,
                    _ => Anchor::End,
                };
                label.paint(name, (x, y), anchor, window, cx);
            }

            let sets = usual
                .map(|usual| (tone.muted, usual))
                .into_iter()
                .chain([(tone.accent, now)]);

            for (color, values) in sets {
                let points: Vec<(f32, f32)> = (0..5)
                    .map(|i| at(i, reach * values[i].clamp(0., 1.)))
                    .collect();
                let inside = palette::alpha(
                    color,
                    match draw {
                        Draw::Soft => 0x48,
                        Draw::Wire => 0x14,
                        _ => 0x2e,
                    },
                );

                match draw {
                    Draw::Soft => {
                        let mut shape = PathBuilder::fill();
                        curve(&points, &mut shape);
                        paint(window, shape.build().ok(), inside);

                        let mut line = PathBuilder::stroke(px(1.2));
                        curve(&points, &mut line);
                        paint(window, line.build().ok(), color);
                    }

                    _ => {
                        paint(window, area(&points), inside);
                        paint(window, outline(&points, 1.2, true, &[]), color);
                    }
                }

                for &(x, y) in &points {
                    match draw {
                        Draw::Step => {
                            window.paint_quad(fill(rect(x - 2.5, y - 2.5, x + 2.5, y + 2.5), color))
                        }
                        Draw::Soft => {}
                        _ => dot(window, (x, y), 2.4, color),
                    }
                }
            }
        },
    )
    .w_full()
    .h(px(HABITS_H))
    .into_any_element()
}

// ── The rings ──

/// The first `part` of a square's edge, walked clockwise from its top left corner.
fn square_walk(left: f32, top: f32, side: f32, part: f32) -> Vec<(f32, f32)> {
    let corners = [
        (left, top),
        (left + side, top),
        (left + side, top + side),
        (left, top + side),
        (left, top),
    ];
    let mut left_to_walk = part.clamp(0., 1.) * 4. * side;
    let mut points = vec![corners[0]];

    for pair in corners.windows(2) {
        if left_to_walk <= 0. {
            break;
        }

        let (from, to) = (pair[0], pair[1]);
        let along = (left_to_walk / side).min(1.);
        points.push((
            from.0 + (to.0 - from.0) * along,
            from.1 + (to.1 - from.1) * along,
        ));
        left_to_walk -= side;
    }

    points
}

/// How far round its ring a count goes and where the count before it stands, both against
/// the bigger of the two. A ring against its own past alone is full whenever the count grew,
/// so the mark is what tells a little more from eight times as much. No mark with nothing
/// before.
pub(crate) fn ring_part(now: u64, before: Option<u64>) -> (f32, Option<f32>) {
    let most = now.max(before.unwrap_or(0));
    if most == 0 {
        return (0., None);
    }

    let share = |count: u64| count as f32 / most as f32;
    (share(now), before.filter(|&count| count > 0).map(share))
}

/// A short line across a ring's track at `at`, lying along `across`, a unit vector. The
/// ground under it keeps it clear of the ink it crosses.
fn ring_mark(window: &mut Window, at: (f32, f32), across: (f32, f32), reach: f32, tone: &Tones) {
    let ends = [
        (at.0 - across.0 * reach, at.1 - across.1 * reach),
        (at.0 + across.0 * reach, at.1 + across.1 * reach),
    ];

    paint(window, outline(&ends, 6., false, &[]), tone.ground);
    paint(window, outline(&ends, 2., false, &[]), tone.bright);
}

/// How far in each ring sits from the one outside it.
const RING_STEP: f32 = 20.;
/// The rings as rows of cells: a row's height and the gap under it.
const RING_ROW_H: f32 = 22.;
const RING_ROW_GAP: f32 = 16.;

/// How far in from the box's edge the outermost ring's track runs.
fn ring_inset(draw: Draw) -> f32 {
    match draw {
        Draw::Step => 6.,
        _ => 10.,
    }
}

/// Which ring a point in the rings' box is on: the one whose track it's nearest, or in cells
/// the row it's in. The hole in the middle is the innermost ring's. None outside them all.
pub(crate) fn ring_at(
    draw: Draw,
    (x, y): (f32, f32),
    (width, height): (f32, f32),
) -> Option<usize> {
    if draw == Draw::Block {
        // A gap is split between the rows either side of it.
        let row = ((y + RING_ROW_GAP / 2.) / (RING_ROW_H + RING_ROW_GAP)).floor();
        return (0. ..3.).contains(&row).then_some(row as usize);
    }

    let side = width.min(height);
    let (dx, dy) = (x - side / 2., y - side / 2.);
    let out = match draw {
        Draw::Step => dx.abs().max(dy.abs()),
        _ => dx.hypot(dy),
    };

    let nth = ((side / 2. - ring_inset(draw) - out) / RING_STEP).round();
    (nth >= 0.).then_some((nth as usize).min(2))
}

/// One ring per part, drawn as far round as the part goes, from 0 to 1, with a mark across it
/// where the part's second number falls. Nested squares when stepped, and a row of cells each
/// in cells, where the mark is a line round one cell.
pub(crate) fn rings(parts: [(f32, Option<f32>); 3], inks: [Rgba; 3], draw: Draw) -> AnyElement {
    let tone = Tones::now();

    if draw == Draw::Block {
        let meter = 16;
        let lit = |part: f32| (part.clamp(0., 1.) * meter as f32).round() as usize;

        return div()
            .w(px(RINGS))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(RING_ROW_GAP))
            .children((0..3).map(|i| {
                let (part, mark) = parts[i];
                let marked = mark.map(|mark| lit(mark).max(1) - 1);
                cells(meter, lit(part), marked, inks[i], RING_ROW_H)
            }))
            .into_any_element();
    }

    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, _, window, _| {
            let (left, top) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
            let side = f32::from(bounds.size.width).min(f32::from(bounds.size.height));
            let mid = (left + side / 2., top + side / 2.);

            for (i, (&(part, mark), &ink)) in parts.iter().zip(&inks).enumerate() {
                let part = part.clamp(0., 1.);
                let mark = mark.map(|mark| mark.clamp(0., 1.));

                if draw == Draw::Step {
                    let inset = ring_inset(draw) + i as f32 * RING_STEP;
                    let (x, y, edge) = (left + inset, top + inset, side - 2. * inset);

                    paint(
                        window,
                        outline(&square_walk(x, y, edge, 1.), 9., true, &[]),
                        tone.wash,
                    );
                    if part > 0. {
                        let walked = square_walk(x, y, edge, part);
                        paint(window, outline(&walked, 9., part >= 1., &[]), ink);
                    }

                    // Across the side the walk is on when it gets there.
                    if let Some(mark) = mark
                        && let [.., from, at] = square_walk(x, y, edge, mark).as_slice()
                    {
                        let level = (at.0 - from.0).abs() > (at.1 - from.1).abs();
                        let across = if level { (0., 1.) } else { (1., 0.) };
                        ring_mark(window, *at, across, 7.5, &tone);
                    }
                    continue;
                }

                let radius = side / 2. - ring_inset(draw) - i as f32 * RING_STEP;
                let round = |to: f32| {
                    let cuts = ((to * 96.).ceil() as usize).max(1);
                    (0..=cuts)
                        .map(|k| {
                            let a = to * TAU * k as f32 / cuts as f32;
                            (mid.0 + radius * a.sin(), mid.1 - radius * a.cos())
                        })
                        .collect::<Vec<_>>()
                };
                let (thick, dash): (f32, &[f32]) = match draw {
                    Draw::Soft => (13., &[]),
                    Draw::Wire => (3., &[2., 4.]),
                    _ => (8., &[]),
                };

                // The closing point repeats the first, so the track is closed without it.
                let whole = round(1.);
                paint(
                    window,
                    outline(&whole[..whole.len() - 1], thick, true, dash),
                    tone.wash,
                );
                if part <= 0. {
                    continue;
                }

                let arc = round(part);
                match part >= 1. {
                    true => paint(
                        window,
                        outline(&arc[..arc.len() - 1], thick, true, &[]),
                        ink,
                    ),
                    false => paint(window, outline(&arc, thick, false, &[]), ink),
                }

                if draw == Draw::Soft && part < 1. {
                    dot(window, arc[0], thick / 2., ink);
                    dot(window, arc[arc.len() - 1], thick / 2., ink);
                }
            }

            // Over every arc, so a ring's ink never covers its neighbour's mark.
            for (i, &(_, mark)) in parts.iter().enumerate() {
                let Some(mark) = mark.filter(|_| draw != Draw::Step) else {
                    continue;
                };

                let radius = side / 2. - ring_inset(draw) - i as f32 * RING_STEP;
                let angle = mark.clamp(0., 1.) * TAU;
                let out = (angle.sin(), -angle.cos());
                let at = (mid.0 + radius * out.0, mid.1 + radius * out.1);
                let reach = match draw {
                    Draw::Soft => 9.5,
                    _ => 7.,
                };
                ring_mark(window, at, out, reach, &tone);
            }
        },
    )
    .size(px(RINGS))
    .flex_none()
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fullest_tick_fills_the_stream_and_bands_stack_without_a_gap() {
        let bands = stream_bands(&[&[10, 0, 30], &[10, 0, 10]], 100., false);

        assert_eq!(bands[0][2], (0., 75.));
        assert_eq!(bands[1][2], (75., 100.));
        assert_eq!(bands[0][0], (25., 50.));
        assert_eq!(bands[1][0], (50., 75.));
        assert_eq!(
            bands[0][1],
            (50., 50.),
            "an empty tick pinches to the middle"
        );
    }

    #[test]
    fn standing_bands_end_on_the_floor() {
        let bands = stream_bands(&[&[10, 30], &[10, 10]], 100., true);

        assert_eq!(bands[1][0].1, 100.);
        assert_eq!(bands[1][1].1, 100.);
        assert_eq!(bands[0][0].0, 50.);
    }

    #[test]
    fn a_stream_with_nothing_in_it_is_flat() {
        let bands = stream_bands(&[&[0, 0]], 100., false);
        assert!(bands[0].iter().all(|&(top, low)| top == low));
    }

    #[test]
    fn a_band_is_named_where_its_thick_enough_thickest_first() {
        let band = [(0., 4.), (0., 40.), (0., 20.), (0., 15.)];
        assert_eq!(name_spots(&band), [1, 2]);
    }

    #[test]
    fn a_curved_join_eases_out_of_one_tick_and_into_the_next() {
        assert!(eased(0.).abs() < 1e-3);
        assert!((eased(0.5) - 0.5).abs() < 1e-3);
        assert!((eased(1.) - 1.).abs() < 1e-3);
        assert!(eased(0.2) < 0.2 && eased(0.8) > 0.8);
    }

    #[test]
    fn a_point_in_the_stream_picks_its_band_and_nearest_tick() {
        // Two ticks, both full: the first band is the top half, the second the bottom half.
        let series: [&[u64]; 2] = [&[10, 10], &[10, 10]];
        let pick = |x, y, draw| stream_pick(&series, draw, (x, y), 100.);

        assert_eq!(pick(10., 50., Draw::Line), Some((0, 0)));
        assert_eq!(pick(90., 150., Draw::Line), Some((1, 1)));
        assert_eq!(pick(90., 150., Draw::Soft), Some((1, 1)));
        assert_eq!(pick(120., 50., Draw::Line), None);

        // Columns leave a gap between them: the middle of the row is in neither.
        assert_eq!(pick(25., 150., Draw::Block), Some((1, 0)));
        assert_eq!(pick(50., 150., Draw::Block), None);
    }

    #[test]
    fn between_ticks_a_band_runs_straight_and_a_stepped_one_holds_the_nearer_tick() {
        let band = [(0., 10.), (20., 40.)];

        assert_eq!(band_at(&band, 0.25, Draw::Line), (5., 17.5));
        assert_eq!(band_at(&band, 0.25, Draw::Step), (0., 10.));
        assert_eq!(band_at(&band, 0.75, Draw::Step), (20., 40.));
        assert_eq!(band_at(&band, 9., Draw::Line), (20., 40.));
    }

    #[test]
    fn a_days_hours_are_shares_of_the_day() {
        let mut hours = [0; 24];
        (hours[3], hours[9]) = (30, 10);
        let shares = day_shares(&hours);

        assert_eq!((shares[3], shares[9], shares[0]), (0.75, 0.25, 0.));
        assert!(day_shares(&[0; 24]).iter().all(|&share| share == 0.));
    }

    #[test]
    fn weeks_with_listening_join_into_runs() {
        let spans = runs(&[0, 4, 4, 0, 0, 2, 0, 0]);

        assert_eq!(spans.len(), 2);
        assert_eq!((spans[0].0, spans[0].1), (0.125, 0.375));
        assert_eq!(spans[0].2, 1.);
        assert_eq!((spans[1].0, spans[1].1), (0.625, 0.75));
        assert!(spans[1].2 > 0.35 && spans[1].2 < 1.);

        assert_eq!(runs(&[0, 0, 3]).last().map(|s| s.1), Some(1.));
        assert!(runs(&[0, 0]).is_empty());
    }

    #[test]
    fn an_octagons_corners_reach_the_circle_and_its_sides_fall_short() {
        assert!((facet(0.) - 1.).abs() < 1e-5);
        assert!((facet(PI / 4.) - 1.).abs() < 1e-5);
        assert!((facet(PI / 8.) - (PI / 8.).cos()).abs() < 1e-5);
    }

    #[test]
    fn a_ring_is_scaled_to_the_bigger_year_and_marks_the_one_before() {
        // Grown eightfold: a full ring, and the year before an eighth of the way round.
        assert_eq!(ring_part(448, Some(56)), (1., Some(0.125)));

        // Fallen short: the arc stops and the mark is at the end of the track.
        assert_eq!(ring_part(50, Some(200)), (0.25, Some(1.)));

        assert_eq!(ring_part(40, None), (1., None));
        assert_eq!(ring_part(40, Some(0)), (1., None));
        assert_eq!(ring_part(0, None), (0., None));
        assert_eq!(ring_part(0, Some(30)), (0., Some(1.)));
    }

    #[test]
    fn a_point_in_the_rings_picks_the_track_it_is_nearest() {
        let box_ = (RINGS, RINGS);
        let mid = RINGS / 2.;

        // Straight up from the centre: the outer track, the middle one, the inner one.
        assert_eq!(ring_at(Draw::Line, (mid, 10.), box_), Some(0));
        assert_eq!(ring_at(Draw::Line, (mid, 31.), box_), Some(1));
        assert_eq!(ring_at(Draw::Line, (mid, 52.), box_), Some(2));
        assert_eq!(ring_at(Draw::Line, (mid, mid), box_), Some(2), "the hole");
        assert_eq!(
            ring_at(Draw::Line, (2., 2.), box_),
            None,
            "a corner of the box"
        );

        // A square's corner is on its track, where a circle's box has nothing.
        assert_eq!(ring_at(Draw::Step, (6., 6.), box_), Some(0));
        assert_eq!(ring_at(Draw::Step, (mid, 46.), box_), Some(2));

        assert_eq!(ring_at(Draw::Block, (40., 5.), (RINGS, 98.)), Some(0));
        assert_eq!(ring_at(Draw::Block, (40., 45.), (RINGS, 98.)), Some(1));
        assert_eq!(ring_at(Draw::Block, (40., 90.), (RINGS, 98.)), Some(2));
    }

    #[test]
    fn a_square_is_walked_clockwise_from_its_top_left() {
        assert_eq!(square_walk(0., 0., 10., 0.), [(0., 0.)]);
        assert_eq!(square_walk(0., 0., 10., 0.25), [(0., 0.), (10., 0.)]);
        assert_eq!(
            square_walk(0., 0., 10., 0.375),
            [(0., 0.), (10., 0.), (10., 5.)]
        );
        assert_eq!(square_walk(0., 0., 10., 1.).len(), 5);
    }

    #[test]
    fn a_point_in_the_habits_picks_the_spoke_it_is_nearest() {
        let size = (300., 230.);
        let mid = (150., 119.);
        let pick = |dx: f32, dy: f32| habit_at(Draw::Line, (mid.0 + dx, mid.1 + dy), size);

        assert_eq!(pick(0., -60.), Some(0), "straight up");
        assert_eq!(pick(60., -20.), Some(1), "up and right");
        assert_eq!(pick(40., 60.), Some(2), "down and right");
        assert_eq!(pick(-40., 60.), Some(3), "down and left");
        assert_eq!(pick(-60., -20.), Some(4), "up and left");
        // Just left of straight up is still the first spoke.
        assert_eq!(pick(-5., -60.), Some(0));
        assert_eq!(pick(1., 1.), None);

        assert_eq!(habit_at(Draw::Block, (40., 10.), size), Some(0));
        assert_eq!(habit_at(Draw::Block, (40., 140.), size), Some(4));
        assert_eq!(habit_at(Draw::Block, (40., 160.), size), None);
    }
}
