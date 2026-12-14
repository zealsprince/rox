//! The colours a Milkdrop grade paints with, built the way Ember builds its faithful look: a
//! cover's or a palette's parts laid along twelve stops by the share each one covers, each lifted
//! to one working lightness so a dark cover still glows. Colours and greys get a strip each, so a
//! coloured pixel only ever takes a colour: colours in hue order, greys dark to light. The grade
//! reads both strips as rows of texels. Where along them a pixel lands is the shader's business.

use std::time::Duration;

use gpui::Rgba;
use rox_design::cover::Part;
use rox_design::palette::{self, Seed};

use super::GradeMode;

pub const STOPS: usize = 12;

/// Texels across the strip the shader reads. At 256 a hard switch between two hues is one texel,
/// under one and a half degrees of the frame's hue circle.
pub const WIDTH: u32 = 256;

/// The colour strip, then the grey strip.
pub const ROWS: u32 = 2;

pub const EASE: Duration = Duration::from_secs(1);

const LIGHTNESS: f32 = 0.7;

/// Below this a part is a grey: its hue is noise.
const GREY_CHROMA: f32 = 0.035;

const SAME_HUE: f32 = 0.35;

const CHROMA_LIFT: f32 = 1.25;

const GLOW: (f32, f32) = (0.7, 1.15);

const GREY_GLOW: (f32, f32) = (0.55, 0.85);
const GREY_SPAN: f32 = 0.3;
const GREY_LIGHTNESS: (f32, f32) = (0.45, 0.8);
const GREY_TINT: f32 = 0.025;

/// Hue and chroma spread across a colour's run of stops, then the glow's. A lone hue spreads
/// wider so its stops can still be told apart.
const ONE_HUE_SPREAD: ((f32, f32), f32) = ((0.12, 0.25), 0.22);
const MANY_HUE_SPREAD: ((f32, f32), f32) = ((0.04, 0.1), 0.08);

const SPECK: f32 = 0.02;

/// A speck this vivid is an accent the eye goes to, kept whatever its share.
const ACCENT_CHROMA: f32 = 0.09;

/// Near-black under a colourful cover is mostly a background, so it gets a fraction of its share.
const BLACK_GROUND: (f32, f32) = (0.2, 0.15);

/// What each palette colour weighs: the cover's two, then the accent and the highlight.
const PALETTE_WEIGHTS: [f32; 4] = [0.35, 0.25, 0.25, 0.15];

const TAU: f32 = std::f32::consts::TAU;

type Lab = [f32; 3];

/// A part's colour and its share.
type Weighed = (Lch, f32);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Lch {
    l: f32,
    c: f32,
    h: f32,
}

impl Lch {
    fn of(lab: Lab) -> Lch {
        Lch {
            l: lab[0],
            c: lab[1].hypot(lab[2]),
            h: lab[2].atan2(lab[1]),
        }
    }

    fn of_part(part: &Part) -> Lch {
        Lch {
            l: part.lightness,
            c: part.chroma,
            h: part.hue,
        }
    }

    fn lab(self) -> Lab {
        [self.l, self.c * self.h.cos(), self.c * self.h.sin()]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ramp {
    hues: Strip,
    greys: Strip,

    /// How far a coloured pixel reads the colour strip, 1 with colours to paint with and 0
    /// without. It eases with the rest, so a change to or from an all-grey cover doesn't jump.
    hued: f32,
}

/// Twelve stops and the glow each is drawn with.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Strip {
    stops: [Lab; STOPS],
    glow: [f32; STOPS],
}

impl Ramp {
    /// `None` when there's nothing to paint with. A cover with no colour in it paints every
    /// pixel from its greys by lightness, and one with no greys gives its grey pixels the
    /// colours by lightness, the way a white waveform still gets a colour.
    pub fn faithful(parts: &[Part]) -> Option<Ramp> {
        let (colours, greys) = sorted_parts(parts);
        let hues = (!colours.is_empty()).then(|| colour_strip(&colours));
        let grey = (!greys.is_empty()).then(|| grey_strip(&greys));

        let (hues, greys) = match (hues, grey) {
            (Some(hues), Some(greys)) => (hues, greys),
            (Some(hues), None) => (hues, hues),
            (None, Some(greys)) => (greys, greys),
            (None, None) => return None,
        };

        Some(Ramp {
            hues,
            greys,
            hued: if colours.is_empty() { 0.0 } else { 1.0 },
        })
    }

    /// The colour strip `at` along it, 0 to 1.
    pub fn hue(&self, at: f32) -> Rgba {
        self.hues.colour(at)
    }

    /// The grey strip `at` along it, 0 to 1.
    pub fn grey(&self, at: f32) -> Rgba {
        self.greys.colour(at)
    }

    pub fn mix(&self, other: &Ramp, t: f32) -> Ramp {
        let t = t.clamp(0.0, 1.0);

        Ramp {
            hues: self.hues.mix(&other.hues, t),
            greys: self.greys.mix(&other.greys, t),
            hued: self.hued + (other.hued - self.hued) * t,
        }
    }

    /// [`ROWS`] rows of [`WIDTH`] sRGB RGBA8 texels: the colour strip with [`Ramp::hued`] in
    /// its alpha, then the grey strip.
    pub fn texels(&self) -> Vec<u8> {
        let byte = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
        let mut out = Vec::with_capacity((WIDTH * ROWS) as usize * 4);

        for (strip, alpha) in [(&self.hues, byte(self.hued)), (&self.greys, 255)] {
            for i in 0..WIDTH {
                let colour = strip.colour((i as f32 + 0.5) / WIDTH as f32);
                out.extend_from_slice(&[byte(colour.r), byte(colour.g), byte(colour.b), alpha]);
            }
        }
        out
    }
}

/// The colours over twelve stops by their share, each spread a little around its hue.
fn colour_strip(colours: &[Weighed]) -> Strip {
    let runs = stops_for(colours);
    let (spread, lift) = if colours.len() == 1 {
        ONE_HUE_SPREAD
    } else {
        MANY_HUE_SPREAD
    };

    let mut stops = [[0.0; 3]; STOPS];
    let mut glow = [1.0; STOPS];
    let mut stop = 0;
    for ((colour, _), &run) in colours.iter().zip(&runs) {
        for j in 0..run {
            // Where this stop sits in its colour's run, -1 to 1.
            let t = if run > 1 {
                2.0 * j as f32 / (run - 1) as f32 - 1.0
            } else {
                0.0
            };

            let h = colour.h + spread.0 * t;
            let c = colour.c * CHROMA_LIFT * (1.0 + spread.1 * t);
            stops[stop] = fitted(LIGHTNESS, c, h);
            glow[stop] = lit_glow(colour.l) * (1.0 + lift * t);
            stop += 1;
        }
    }
    Strip { stops, glow }
}

/// The greys over twelve stops by their share, dark to light. Each keeps only a trace of its
/// tint, and the glow spans the cover's own darkest to lightest.
fn grey_strip(greys: &[Weighed]) -> Strip {
    let runs = stops_for(greys);
    let (lightest, darkest) = greys.iter().fold((0.0f32, 1.0f32), |(hi, lo), p| {
        (hi.max(p.0.l), lo.min(p.0.l))
    });
    let span = (
        GREY_GLOW.0 + GREY_SPAN * darkest,
        GREY_GLOW.1 + GREY_SPAN * lightest,
    );

    let mut stops = [[0.0; 3]; STOPS];
    let mut glow = [1.0; STOPS];
    let mut stop = 0;
    for ((grey, _), &run) in greys.iter().zip(&runs) {
        for _ in 0..run {
            let rank = stop as f32 / (STOPS - 1) as f32;
            let l = GREY_LIGHTNESS.0 + (GREY_LIGHTNESS.1 - GREY_LIGHTNESS.0) * rank;
            stops[stop] = fitted(l, grey.c.min(GREY_TINT), grey.h);
            glow[stop] = span.0 + (span.1 - span.0) * rank;
            stop += 1;
        }
    }
    Strip { stops, glow }
}

impl Strip {
    /// The colour `at` along the strip, 0 to 1, with its stop's glow in its lightness.
    fn colour(&self, at: f32) -> Rgba {
        let (below, above, t) = between(at);
        let glow = self.glow[below] + (self.glow[above] - self.glow[below]) * t;
        let lab = self.smooth(below, above, t);

        // Glow scales light, and Oklab's lightness is near enough its cube root.
        let lch = Lch::of(lab);
        let lift = glow.max(0.0).cbrt();
        palette::oklch_to_rgba((lch.l * lift).min(1.0), lch.c * lift, lch.h, 1.0)
    }

    /// Two hues far apart switch at the midpoint rather than blend, so no mud is drawn between
    /// them. A grey blends into its neighbour.
    fn smooth(&self, below: usize, above: usize, t: f32) -> Lab {
        let (a, b) = (Lch::of(self.stops[below]), Lch::of(self.stops[above]));
        if a.c > GREY_CHROMA && b.c > GREY_CHROMA && hue_distance(a.h, b.h) > 2.0 * SAME_HUE {
            return if t < 0.5 {
                self.stops[below]
            } else {
                self.stops[above]
            };
        }
        lerp(self.stops[below], self.stops[above], t)
    }

    fn mix(&self, other: &Strip, t: f32) -> Strip {
        Strip {
            stops: std::array::from_fn(|i| mix_colour(self.stops[i], other.stops[i], t)),
            glow: std::array::from_fn(|i| self.glow[i] + (other.glow[i] - self.glow[i]) * t),
        }
    }
}

/// What a grade mode paints with. Cover reads the cover's own parts, song theming or not, and
/// falls back to the palette with no cover. Palette takes the theme's accent and highlight, and
/// the cover's two colours too when song theming is on.
pub fn source(
    mode: GradeMode,
    seed: Option<&Seed>,
    art_theming: bool,
    accent: Rgba,
    highlight: Rgba,
) -> Option<Ramp> {
    let palette = || {
        let art = seed.filter(|_| art_theming);
        Ramp::faithful(&palette_parts(
            art.and_then(|s| s.primary),
            art.and_then(|s| s.secondary),
            accent,
            highlight,
        ))
    };

    match mode {
        GradeMode::Preset | GradeMode::Theme => None,
        GradeMode::Palette => palette(),
        GradeMode::Cover => seed
            .map(|seed| seed.parts)
            .filter(|parts| !parts.is_empty())
            .and_then(|parts| Ramp::faithful(parts.as_slice()))
            .or_else(palette),
    }
}

pub fn palette_parts(
    primary: Option<Rgba>,
    secondary: Option<Rgba>,
    accent: Rgba,
    highlight: Rgba,
) -> Vec<Part> {
    let weighed: Vec<(Rgba, f32)> = [primary, secondary, Some(accent), Some(highlight)]
        .into_iter()
        .zip(PALETTE_WEIGHTS)
        .filter_map(|(colour, weight)| Some((colour?, weight)))
        .collect();
    let total: f32 = weighed.iter().map(|w| w.1).sum();

    weighed
        .into_iter()
        .map(|(colour, weight)| {
            let (lightness, chroma, hue) = palette::rgba_to_oklch(colour);
            Part {
                lightness,
                chroma,
                hue,
                area: weight / total,
            }
        })
        .collect()
}

/// Ember's easing between looks: a second on a smoothstep, from wherever the last one had got to.
#[derive(Clone, Copy, Debug, Default)]
pub struct RampEase {
    from: Option<Ramp>,
    to: Option<Ramp>,
    at: f32,
}

impl RampEase {
    /// With no ramp on either side there's nothing to ease between, and the new one is taken
    /// as it comes.
    pub fn aim(&mut self, target: Option<Ramp>) {
        if target == self.to {
            return;
        }

        self.from = self.now().filter(|_| target.is_some());
        self.at = 0.0;
        self.to = target;
    }

    pub fn step(&mut self, dt: f32) -> Option<Ramp> {
        self.at = (self.at + dt.max(0.0)).min(EASE.as_secs_f32());
        self.now()
    }

    pub fn now(&self) -> Option<Ramp> {
        match (self.from, self.to) {
            (Some(from), Some(to)) if self.easing() => {
                let u = (self.at / EASE.as_secs_f32()).clamp(0.0, 1.0);
                Some(from.mix(&to, u * u * (3.0 - 2.0 * u)))
            }
            _ => self.to,
        }
    }

    pub fn easing(&self) -> bool {
        self.from.is_some() && self.at < EASE.as_secs_f32()
    }
}

fn between(at: f32) -> (usize, usize, f32) {
    let at = if at.is_finite() { at } else { 0.0 };
    let x = (at.clamp(0.0, 1.0) * STOPS as f32 - 0.5).clamp(0.0, (STOPS - 1) as f32);
    let below = x.floor() as usize;
    let above = (below + 1).min(STOPS - 1);
    (below, above, x - below as f32)
}

fn lit_glow(l: f32) -> f32 {
    GLOW.0 + (GLOW.1 - GLOW.0) * smoothstep(0.15, 0.85, l)
}

/// Like parts merge, greys apart from colours, then specks drop out. Colours run in hue order
/// starting past the widest gap between them, so the strip never wraps through a hue the cover
/// doesn't hold. Greys run dark to light.
fn sorted_parts(parts: &[Part]) -> (Vec<Weighed>, Vec<Weighed>) {
    let merge = |into: &mut Vec<Weighed>, part: Weighed, same: &dyn Fn(&Lch, &Lch) -> bool| {
        if let Some(near) = into.iter_mut().find(|p| same(&p.0, &part.0)) {
            let total = near.1 + part.1;
            let (a, b) = (near.0.lab(), part.0.lab());
            let lab = std::array::from_fn(|i| (a[i] * near.1 + b[i] * part.1) / total.max(1e-6));
            *near = (Lch::of(lab), total);
        } else {
            into.push(part);
        }
    };

    let mut colours = Vec::new();
    let mut greys = Vec::new();
    for part in parts {
        let part = (Lch::of_part(part), part.area);
        if part.0.c >= GREY_CHROMA {
            merge(&mut colours, part, &|a, b| {
                hue_distance(a.h, b.h) < SAME_HUE
            });
        } else {
            merge(&mut greys, part, &|a, b| (a.l - b.l).abs() < 0.12);
        }
    }
    colours.retain(|p| p.1 >= SPECK || p.0.c >= ACCENT_CHROMA);
    greys.retain(|p| p.1 >= SPECK);

    if !colours.is_empty() {
        for grey in greys.iter_mut().filter(|p| p.0.l < BLACK_GROUND.0) {
            grey.1 *= BLACK_GROUND.1;
        }
    }

    colours.sort_by(|a, b| a.0.h.rem_euclid(TAU).total_cmp(&b.0.h.rem_euclid(TAU)));
    if colours.len() > 1 {
        let after =
            |i: usize| (colours[(i + 1) % colours.len()].0.h - colours[i].0.h).rem_euclid(TAU);
        let gap = (0..colours.len())
            .max_by(|&a, &b| after(a).total_cmp(&after(b)))
            .unwrap_or(0);
        let len = colours.len();
        colours.rotate_left((gap + 1) % len);
    }
    greys.sort_by(|a, b| a.0.l.total_cmp(&b.0.l));
    (colours, greys)
}

/// How many of the twelve stops each part gets, by its share. Every part that survived the
/// merge gets at least one while there's room.
fn stops_for(parts: &[Weighed]) -> Vec<usize> {
    let areas: Vec<f32> = parts.iter().map(|p| p.1).collect();
    let total: f32 = areas.iter().sum::<f32>().max(1e-6);
    let wanted: Vec<f32> = areas.iter().map(|a| a / total * STOPS as f32).collect();

    let mut runs: Vec<usize> = wanted.iter().map(|w| (w.floor() as usize).max(1)).collect();
    let short = |runs: &[usize], i: usize| wanted[i] - runs[i] as f32;

    while runs.iter().sum::<usize>() > STOPS {
        let over = (0..runs.len())
            .filter(|&i| runs[i] > 1)
            .min_by(|&a, &b| short(&runs, a).total_cmp(&short(&runs, b)));
        match over {
            Some(i) => runs[i] -= 1,
            None => {
                let smallest = (0..runs.len())
                    .filter(|&i| runs[i] > 0)
                    .min_by(|&a, &b| wanted[a].total_cmp(&wanted[b]))
                    .unwrap_or(0);
                runs[smallest] = 0;
            }
        }
    }
    while runs.iter().sum::<usize>() < STOPS {
        let most = (0..runs.len())
            .max_by(|&a, &b| short(&runs, a).total_cmp(&short(&runs, b)))
            .unwrap_or(0);
        runs[most] += 1;
    }
    runs
}

fn fitted(l: f32, c: f32, h: f32) -> Lab {
    let (l, c, h) = palette::rgba_to_oklch(palette::oklch_to_rgba(l, c.max(0.0), h, 1.0));
    Lch { l, c, h }.lab()
}

fn lerp(a: Lab, b: Lab, t: f32) -> Lab {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// A straight Oklab blend greys out between two hues, so the chroma is blended on its own and
/// put back.
fn mix_colour(a: Lab, b: Lab, t: f32) -> Lab {
    if t <= 0.0 || a == b {
        return a;
    }
    if t >= 1.0 {
        return b;
    }

    let mut lab = lerp(a, b, t);
    let (ca, cb) = (a[1].hypot(a[2]), b[1].hypot(b[2]));
    let chroma = ca + (cb - ca) * t;
    let now = lab[1].hypot(lab[2]);
    if now > 1e-4 {
        lab[1] *= chroma / now;
        lab[2] *= chroma / now;
    }
    let lch = Lch::of(lab);
    fitted(lch.l, lch.c, lch.h)
}

fn hue_distance(a: f32, b: f32) -> f32 {
    ((b - a + std::f32::consts::PI).rem_euclid(TAU) - std::f32::consts::PI).abs()
}

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rox_design::cover::{self, Parts};

    fn part(colour: u32, area: f32) -> Part {
        let (lightness, chroma, hue) = palette::rgba_to_oklch(gpui::rgb(colour));
        Part {
            lightness,
            chroma,
            hue,
            area,
        }
    }

    fn lch(colour: Rgba) -> Lch {
        let (l, c, h) = palette::rgba_to_oklch(colour);
        Lch { l, c, h }
    }

    fn colours(ramp: &Ramp) -> Vec<Lch> {
        (0..STOPS)
            .map(|i| lch(ramp.hue((i as f32 + 0.5) / STOPS as f32)))
            .collect()
    }

    fn greys(ramp: &Ramp) -> Vec<Lch> {
        (0..STOPS)
            .map(|i| lch(ramp.grey((i as f32 + 0.5) / STOPS as f32)))
            .collect()
    }

    fn degrees(h: f32) -> f32 {
        h.to_degrees().rem_euclid(360.0)
    }

    #[test]
    fn nothing_to_paint_with_is_no_ramp() {
        assert_eq!(Ramp::faithful(&[]), None);
        assert_eq!(
            source(
                GradeMode::Theme,
                None,
                true,
                gpui::rgb(0xffb300),
                gpui::rgb(0xfacc15)
            ),
            None
        );
    }

    #[test]
    fn a_purple_and_teal_cover_draws_no_red_and_its_gold_speck_stays() {
        let ramp = Ramp::faithful(&[
            part(0x5b2a86, 0.5),
            part(0x1f8a8a, 0.4),
            part(0xe0b020, 0.015),
            part(0x101014, 0.085),
        ])
        .unwrap();

        let drawn = colours(&ramp);
        for c in &drawn {
            let h = degrees(c.h);
            assert!(
                !(0.0..40.0).contains(&h) && h < 350.0,
                "a red was drawn: {c:?}"
            );
        }
        let gold = degrees(lch(gpui::rgb(0xe0b020)).h);
        assert!(
            drawn.iter().any(|c| (degrees(c.h) - gold).abs() < 10.0),
            "the gold accent went missing: {drawn:?}"
        );
    }

    #[test]
    fn a_black_and_white_cover_draws_in_greys() {
        let ramp = Ramp::faithful(&[part(0x0a0a0a, 0.6), part(0xf0f0f0, 0.4)]).unwrap();
        for c in greys(&ramp) {
            assert!(c.c <= GREY_TINT + 0.005, "{c:?}");
        }

        let first = lch(ramp.grey(0.0));
        let last = lch(ramp.grey(1.0));
        assert!(
            first.l < last.l,
            "greys run dark to light: {first:?} {last:?}"
        );

        assert_eq!(ramp.hued, 0.0, "a coloured pixel reads the greys too");
        assert_eq!(ramp.hues, ramp.greys);
    }

    #[test]
    fn a_coloured_pixel_takes_only_colours_and_a_grey_one_only_greys() {
        // The light theme's palette: an amber accent and a near-black highlight.
        let ramp = Ramp::faithful(&palette_parts(
            None,
            None,
            gpui::rgb(0xb07d00),
            gpui::rgb(0x1f1f1f),
        ))
        .unwrap();
        let amber = lch(gpui::rgb(0xb07d00)).h;

        assert_eq!(ramp.hued, 1.0);
        for c in colours(&ramp) {
            assert!(c.c > GREY_CHROMA, "a grey took a hue: {c:?}");
            assert!(hue_distance(c.h, amber) < 0.15, "{c:?}");
        }
        for c in greys(&ramp) {
            assert!(c.c <= GREY_TINT + 0.005, "{c:?}");
        }
    }

    #[test]
    fn with_no_greys_a_grey_pixel_takes_the_colours() {
        let ramp = Ramp::faithful(&[part(0x5b2a86, 0.5), part(0x1f8a8a, 0.5)]).unwrap();
        assert_eq!(ramp.greys, ramp.hues);
    }

    #[test]
    fn one_hue_spreads_over_its_stops_and_stays_its_hue() {
        let blue = part(0x1e46dc, 1.0);
        let ramp = Ramp::faithful(&[blue]).unwrap();
        let drawn = colours(&ramp);

        let hues: Vec<f32> = drawn.iter().map(|c| c.h).collect();
        let span = hue_distance(hues[0], hues[STOPS - 1]);
        assert!(span > 0.15 && span < 0.3, "{span}");
        for c in &drawn {
            assert!(hue_distance(c.h, blue.hue) < 0.15, "{c:?}");
        }
    }

    #[test]
    fn two_far_hues_switch_rather_than_blend() {
        let ramp = Ramp::faithful(&[part(0xd02020, 0.5), part(0x2040e0, 0.5)]).unwrap();
        let (red, blue) = (part(0xd02020, 0.0).hue, part(0x2040e0, 0.0).hue);

        for i in 0..WIDTH {
            let c = lch(ramp.hue((i as f32 + 0.5) / WIDTH as f32));
            let near = hue_distance(c.h, red).min(hue_distance(c.h, blue));
            assert!(near < 0.2, "texel {i} is a hue neither colour holds: {c:?}");
        }
    }

    #[test]
    fn a_dark_cover_is_lifted_to_glow_and_a_muted_one_stays_muted() {
        let dark = Ramp::faithful(&[part(0x3a2410, 1.0)]).unwrap();
        let vivid = Ramp::faithful(&[part(0xff5000, 1.0)]).unwrap();

        let (dark, vivid) = (lch(dark.hue(0.5)), lch(vivid.hue(0.5)));
        assert!(dark.l > 0.5, "lifted to the working lightness: {dark:?}");
        assert!(
            dark.c < vivid.c * 0.6,
            "and still muted: {dark:?} {vivid:?}"
        );
    }

    #[test]
    fn the_palette_weighs_the_covers_colours_over_the_accents() {
        let parts = palette_parts(
            Some(gpui::rgb(0xff0000)),
            Some(gpui::rgb(0x00ff00)),
            gpui::rgb(0x0000ff),
            gpui::rgb(0xffff00),
        );
        let areas: Vec<f32> = parts.iter().map(|p| p.area).collect();
        assert_eq!(areas, PALETTE_WEIGHTS.to_vec());

        let lone = palette_parts(None, None, gpui::rgb(0x0000ff), gpui::rgb(0xffff00));
        assert_eq!(lone.len(), 2);
        assert!((lone[0].area - 0.625).abs() < 1e-6);
    }

    #[test]
    fn cover_reads_the_cover_and_falls_back_to_the_palette() {
        let accent = gpui::rgb(0xffb300);
        let highlight = gpui::rgb(0xfacc15);
        let blue = cover::parts(&[30, 70, 220, 255].repeat(128 * 128));
        let seed = Seed {
            primary: Some(gpui::rgb(0x1e46dc)),
            secondary: None,
            lightness: 0.4,
            parts: blue,
        };

        let covered = source(GradeMode::Cover, Some(&seed), false, accent, highlight).unwrap();
        for c in colours(&covered) {
            assert!(hue_distance(c.h, blue.as_slice()[0].hue) < 0.15, "{c:?}");
        }

        let bare = Seed {
            parts: Parts::default(),
            ..seed
        };
        let fallback = source(GradeMode::Cover, Some(&bare), false, accent, highlight);
        let palette = source(GradeMode::Palette, None, false, accent, highlight);
        assert!(fallback.is_some());
        assert_eq!(fallback, palette);
        assert_eq!(
            source(GradeMode::Cover, None, false, accent, highlight),
            palette
        );
    }

    #[test]
    fn the_palette_takes_the_covers_colours_only_under_song_theming() {
        let accent = gpui::rgb(0xffb300);
        let highlight = gpui::rgb(0xfacc15);
        let seed = Seed {
            primary: Some(gpui::rgb(0x2040e0)),
            secondary: None,
            lightness: 0.4,
            parts: Parts::default(),
        };

        let plain = source(GradeMode::Palette, Some(&seed), false, accent, highlight).unwrap();
        let themed = source(GradeMode::Palette, Some(&seed), true, accent, highlight).unwrap();
        let blue = lch(gpui::rgb(0x2040e0)).h;
        let has_blue = |ramp: &Ramp| {
            colours(ramp)
                .iter()
                .any(|c| c.c > GREY_CHROMA && hue_distance(c.h, blue) < 0.2)
        };
        assert!(!has_blue(&plain));
        assert!(has_blue(&themed));
    }

    #[test]
    fn the_texels_are_a_colour_row_then_a_grey_row() {
        let row = WIDTH as usize * 4;
        let alphas = |texels: &[u8]| -> Vec<u8> { texels.chunks(4).map(|t| t[3]).collect() };

        let blue = Ramp::faithful(&[part(0x1e46dc, 1.0)]).unwrap().texels();
        assert_eq!(blue.len(), row * ROWS as usize);
        assert!(alphas(&blue).iter().all(|&a| a == 255));

        let grey = Ramp::faithful(&[part(0x808080, 1.0)]).unwrap();
        let texels = grey.texels();
        assert!(
            alphas(&texels[..row]).iter().all(|&a| a == 0),
            "no colours to read"
        );
        assert!(alphas(&texels[row..]).iter().all(|&a| a == 255));

        let half = Ramp::faithful(&[part(0x1e46dc, 1.0)])
            .unwrap()
            .mix(&grey, 0.5)
            .texels();
        assert!(
            alphas(&half[..row]).iter().all(|&a| a == 128),
            "an ease to an all-grey cover hands over gradually"
        );
    }

    #[test]
    fn a_change_of_ramp_eases_over_a_second_and_a_first_one_lands_at_once() {
        let red = Ramp::faithful(&[part(0xd02020, 1.0)]).unwrap();
        let blue = Ramp::faithful(&[part(0x2040e0, 1.0)]).unwrap();

        let mut ease = RampEase::default();
        ease.aim(Some(red));
        assert_eq!(ease.now(), Some(red), "nothing to ease from");
        assert!(!ease.easing());

        ease.aim(Some(blue));
        assert!(ease.easing());
        let half = ease.step(0.5).unwrap();
        assert_ne!(half, red);
        assert_ne!(half, blue);

        assert_eq!(ease.step(0.6), Some(blue));
        assert!(!ease.easing());

        ease.aim(None);
        assert_eq!(ease.now(), None);
        ease.aim(Some(red));
        assert_eq!(ease.now(), Some(red), "back from no ramp lands at once");
    }

    #[test]
    fn a_mid_ease_retarget_starts_from_where_it_had_got_to() {
        let red = Ramp::faithful(&[part(0xd02020, 1.0)]).unwrap();
        let blue = Ramp::faithful(&[part(0x2040e0, 1.0)]).unwrap();
        let green = Ramp::faithful(&[part(0x20c040, 1.0)]).unwrap();

        let mut ease = RampEase::default();
        ease.aim(Some(red));
        ease.aim(Some(blue));
        let midway = ease.step(0.5).unwrap();

        ease.aim(Some(green));
        assert_eq!(ease.now(), Some(midway));
    }
}
