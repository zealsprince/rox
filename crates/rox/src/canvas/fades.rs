use std::collections::HashMap;
use std::time::{Duration, Instant};

use rox_canvas::{CanvasItem, Content};
use rox_design::palette;

use crate::canvas::states::Applied;

pub(crate) const EASE: Duration = Duration::from_millis(180);

pub(crate) const MAX_EASE_MS: u32 = 5000;

/// `themed` is a change that came with the theme, which moves at the palette's own pace.
pub(crate) fn length(item: &CanvasItem, still: bool, themed: bool) -> Duration {
    if still || matches!(item.content, Content::Shader { .. }) {
        return Duration::ZERO;
    }

    match item.ease {
        Some(ms) => Duration::from_millis(u64::from(ms.min(MAX_EASE_MS))),
        None if themed => palette::theme_ease(),
        None => EASE,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Mix<'a> {
    parts: [(Option<&'a str>, f32); 4],
    len: usize,
}

impl<'a> Mix<'a> {
    pub(crate) fn one(name: Option<&'a str>) -> Mix<'a> {
        Mix {
            parts: [(name, 1.); 4],
            len: 1,
        }
    }

    fn of(held: &'a [(Option<String>, f32)]) -> Mix<'a> {
        let mut mix = Mix::one(None);
        for (ix, (name, share)) in held.iter().take(mix.parts.len()).enumerate() {
            mix.parts[ix] = (name.as_deref(), *share);
            mix.len = ix + 1;
        }
        mix
    }

    pub(crate) fn parts(&self) -> &[(Option<&'a str>, f32)] {
        &self.parts[..self.len]
    }

    #[cfg(test)]
    pub(crate) fn top(&self) -> Option<&'a str> {
        self.parts[self.len - 1].0
    }

    pub(crate) fn blend(&mut self, name: Option<&'a str>, weight: f32) {
        if weight <= 0. || (self.len == 1 && self.parts[0].0 == name) {
            return;
        }

        if weight >= 1. {
            *self = Mix::one(name);
            return;
        }

        for part in &mut self.parts[..self.len] {
            part.1 *= 1. - weight;
        }

        if self.len == self.parts.len() {
            let faintest = (0..self.len)
                .min_by(|a, b| self.parts[*a].1.total_cmp(&self.parts[*b].1))
                .unwrap_or(0);
            self.parts.copy_within(faintest + 1..self.len, faintest);
            self.len -= 1;
        }

        self.parts[self.len] = (name, weight);
        self.len += 1;
    }
}

const COVER_CELLS: usize = 32;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Coverage(Box<[f32]>);

impl Coverage {
    pub(crate) fn of(width: usize, height: usize, pixels: &[u8]) -> Coverage {
        if width == 0 || height == 0 || pixels.len() < width * height * 4 {
            return Coverage(vec![0.; COVER_CELLS * COVER_CELLS].into());
        }

        let span = |cell: usize, side: usize| {
            let from = cell * side / COVER_CELLS;
            from..((cell + 1) * side / COVER_CELLS).max(from + 1)
        };

        let mut cells = Vec::with_capacity(COVER_CELLS * COVER_CELLS);
        for row in 0..COVER_CELLS {
            for column in 0..COVER_CELLS {
                let (mut sum, mut count) = (0u32, 0u32);
                for y in span(row, height) {
                    for x in span(column, width) {
                        sum += u32::from(pixels[(y * width + x) * 4 + 3]);
                        count += 1;
                    }
                }
                cells.push(sum as f32 / (count as f32 * 255.));
            }
        }

        Coverage(cells.into())
    }

    fn under(&self, over: &Coverage) -> f32 {
        let (mut shared, mut mine) = (0., 0.);
        for (a, b) in self.0.iter().zip(over.0.iter()) {
            shared += a * b;
            mine += a;
        }

        if mine > 0. { shared / mine } else { 1. }
    }
}

pub(crate) fn mix_draws(mix: &Mix, covers: &[Option<&Coverage>]) -> Vec<f32> {
    let parts = mix.parts();

    let under = |lower: usize, upper: usize| match (
        covers.get(lower).copied().flatten(),
        covers.get(upper).copied().flatten(),
    ) {
        (Some(lower), Some(upper)) => lower.under(upper),
        _ => 1.,
    };

    let mut draws = vec![0.; parts.len()];
    for ix in (0..parts.len()).rev() {
        let through: f32 = (ix + 1..parts.len())
            .map(|above| 1. - draws[above] * under(ix, above))
            .product();

        draws[ix] = if through > 0. {
            (parts[ix].1 / through).min(1.)
        } else {
            0.
        };
    }

    draws
}

#[derive(Clone, Debug, PartialEq)]
struct Pose {
    visible: bool,
    opacity: f32,
    asset: Option<String>,
    color: Option<String>,
}

impl Pose {
    fn of(applied: &Applied) -> Pose {
        Pose {
            visible: applied.visible,
            opacity: applied.opacity,
            asset: applied.asset.map(str::to_string),
            color: applied.color.map(str::to_string),
        }
    }

    fn is(&self, applied: &Applied) -> bool {
        self.visible == applied.visible
            && self.opacity == applied.opacity
            && self.asset.as_deref() == applied.asset
            && self.color.as_deref() == applied.color
    }

    fn weight(&self) -> f32 {
        if self.visible { self.opacity } else { 0. }
    }
}

type Held = Vec<(Option<String>, f32)>;

fn held(mix: &Mix) -> Held {
    mix.parts()
        .iter()
        .map(|(name, share)| (name.map(str::to_string), *share))
        .collect()
}

struct Fade {
    to: Pose,
    from_pictures: Held,
    from_colors: Held,
    from_weight: f32,
    at: Option<Instant>,
    length: Duration,
    seen: bool,
}

impl Fade {
    fn progress(&self, now: Instant) -> f32 {
        let Some(at) = self.at else {
            return 1.;
        };

        let t = now.saturating_duration_since(at).as_secs_f32() / self.length.as_secs_f32();
        if t >= 1. {
            return 1.;
        }

        t * t * (3. - 2. * t)
    }

    fn mixes(&self, t: f32) -> (Mix<'_>, Mix<'_>) {
        let mut pictures = Mix::of(&self.from_pictures);
        pictures.blend(self.to.asset.as_deref(), t);
        let mut colors = Mix::of(&self.from_colors);
        colors.blend(self.to.color.as_deref(), t);
        (pictures, colors)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Faded<'a> {
    pub opacity: f32,
    pub shown: bool,
    pub pointer: bool,
    pub pictures: Mix<'a>,
    pub colors: Mix<'a>,
}

impl<'a> Faded<'a> {
    #[cfg(test)]
    pub(crate) fn at_once(applied: &Applied<'a>) -> Faded<'a> {
        Faded {
            opacity: if applied.visible { applied.opacity } else { 0. },
            shown: applied.visible,
            pointer: applied.visible,
            pictures: Mix::one(applied.asset),
            colors: Mix::one(applied.color),
        }
    }
}

#[derive(Default)]
pub(crate) struct Fades {
    items: HashMap<String, Fade>,
}

impl Fades {
    pub(crate) fn step(
        &mut self,
        id: &str,
        applied: &Applied,
        length: Duration,
        now: Instant,
    ) -> Faded<'_> {
        if !self.items.contains_key(id) {
            let fade = Fade {
                to: Pose::of(applied),
                from_pictures: vec![(applied.asset.map(str::to_string), 1.)],
                from_colors: vec![(applied.color.map(str::to_string), 1.)],
                from_weight: 0.,
                at: None,
                length,
                seen: true,
            };
            self.items.insert(id.to_string(), fade);
        }
        let fade = self.items.get_mut(id).expect("held a line above");
        fade.seen = true;

        if !fade.to.is(applied) {
            let t = fade.progress(now);
            let showing = fade.from_weight + (fade.to.weight() - fade.from_weight) * t;

            let (pictures, colors) = fade.mixes(t);
            let (pictures, colors) = (held(&pictures), held(&colors));
            fade.from_pictures = pictures;
            fade.from_colors = colors;
            fade.from_weight = showing;
            fade.to = Pose::of(applied);
            fade.at = (!length.is_zero()).then_some(now);
            fade.length = length;
        } else if length.is_zero() {
            fade.at = None;
        }

        let t = fade.progress(now);
        if t >= 1. {
            fade.at = None;
        }

        let (pictures, colors) = fade.mixes(t);
        let to = &fade.to;

        Faded {
            opacity: fade.from_weight + (to.weight() - fade.from_weight) * t,
            shown: to.visible || fade.at.is_some(),
            pointer: to.visible,
            pictures,
            colors,
        }
    }

    pub(crate) fn settle(&mut self) -> bool {
        self.items.retain(|_, fade| std::mem::take(&mut fade.seen));
        self.items.values().any(|fade| fade.at.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn case(visible: bool, opacity: f32, asset: Option<&'static str>) -> Applied<'static> {
        Applied {
            visible,
            opacity,
            asset,
            ..Applied::default()
        }
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn a_first_sight_cuts_and_asks_for_nothing() {
        let mut fades = Fades::default();
        let now = Instant::now();

        let faded = fades.step("a", &case(true, 0.5, Some("x")), EASE, now);
        assert_eq!(faded.opacity, 0.5);
        assert_eq!(faded.pictures.parts(), &[(Some("x"), 1.)]);
        assert!(!fades.settle());
    }

    #[test]
    fn a_case_change_eases_and_then_asks_for_nothing() {
        let mut fades = Fades::default();
        let start = Instant::now();
        fades.step("a", &case(true, 1., Some("play")), EASE, start);
        fades.settle();

        let pause = case(true, 0.5, Some("pause"));
        let first = fades.step("a", &pause, EASE, start);
        assert_eq!(first.opacity, 1., "the change starts where it stood");
        assert_eq!(first.pictures.parts(), &[(Some("play"), 1.)]);
        assert!(fades.settle(), "a running fade wants frames");

        let midway = fades.step("a", &pause, EASE, start + EASE / 2);
        assert!((midway.opacity - 0.75).abs() < 1e-6);
        assert_eq!(
            midway.pictures.parts(),
            &[(Some("play"), 0.5), (Some("pause"), 0.5)],
            "half each at the middle, the new one on top"
        );
        fades.settle();

        let done = fades.step("a", &pause, EASE, start + EASE);
        assert_eq!(done.opacity, 0.5);
        assert_eq!(done.pictures.parts(), &[(Some("pause"), 1.)]);
        assert!(!fades.settle());
    }

    #[test]
    fn a_hidden_case_fades_out_and_lets_go_of_the_pointer_at_once() {
        let mut fades = Fades::default();
        let start = Instant::now();
        fades.step("a", &case(true, 1., None), EASE, start);

        let hidden = case(false, 1., None);
        let leaving = fades.step("a", &hidden, EASE, start + ms(1));
        assert!(leaving.shown && !leaving.pointer);

        let gone = fades.step("a", &hidden, EASE, start + ms(1) + EASE);
        assert!(!gone.shown && !gone.pointer);
        assert_eq!(gone.opacity, 0.);

        let back = fades.step("a", &case(true, 1., None), EASE, start + EASE * 3);
        assert!(back.shown && back.pointer);
        assert_eq!(back.opacity, 0.);
    }

    #[test]
    fn a_cut_lands_in_the_frame_it_came() {
        let mut fades = Fades::default();
        let now = Instant::now();
        fades.step("a", &case(true, 1., Some("play")), Duration::ZERO, now);

        let faded = fades.step("a", &case(false, 1., Some("pause")), Duration::ZERO, now);
        assert!(!faded.shown);
        assert_eq!(faded.pictures.parts(), &[(Some("pause"), 1.)]);
        assert!(!fades.settle());
    }

    #[test]
    fn a_change_mid_fade_carries_on_from_where_it_stood() {
        let mut fades = Fades::default();
        let start = Instant::now();
        fades.step("a", &case(true, 1., None), EASE, start);
        fades.step("a", &case(false, 1., None), EASE, start);

        let midway = start + EASE / 2;
        let stood = fades
            .step("a", &case(false, 1., None), EASE, midway)
            .opacity;
        let turned = fades.step("a", &case(true, 1., None), EASE, midway).opacity;
        assert!((stood - turned).abs() < 1e-6, "{stood} then {turned}");
    }

    #[test]
    fn a_change_mid_crossfade_turns_back_from_the_mix_it_showed() {
        let mut fades = Fades::default();
        let start = Instant::now();
        fades.step("a", &case(true, 1., Some("day")), EASE, start);
        fades.step("a", &case(true, 1., Some("night")), EASE, start);

        let late = start + EASE * 3 / 4;
        let night = case(true, 1., Some("night"));
        let stood = held(&fades.step("a", &night, EASE, late).pictures);
        let day = case(true, 1., Some("day"));
        let turned = held(&fades.step("a", &day, EASE, late).pictures);
        assert_eq!(stood, turned);
        assert_eq!(turned.len(), 2);

        let back = fades.step("a", &day, EASE, late + EASE / 2).pictures;
        let sum: f32 = back.parts().iter().map(|(_, share)| share).sum();
        assert!((sum - 1.).abs() < 1e-6, "{back:?}");
        assert_eq!(back.top(), Some("day"));
        let landed = fades.step("a", &day, EASE, late + EASE).pictures;
        assert_eq!(landed.parts(), &[(Some("day"), 1.)]);
    }

    #[test]
    fn items_not_drawn_are_forgotten() {
        let mut fades = Fades::default();
        let now = Instant::now();
        fades.step("a", &case(true, 1., None), EASE, now);
        fades.settle();
        fades.settle();
        assert!(fades.items.is_empty());
    }

    #[test]
    fn an_items_own_ease_is_held_in_range() {
        let mut item = CanvasItem::default();
        assert_eq!(length(&item, false, false), EASE);
        assert_eq!(
            length(&item, true, false),
            Duration::ZERO,
            "Reduce Motion cuts"
        );

        item.ease = Some(0);
        assert_eq!(length(&item, false, false), Duration::ZERO);
        item.ease = Some(u32::MAX);
        assert_eq!(length(&item, false, false), ms(u64::from(MAX_EASE_MS)));

        item.ease = None;
        item.content = Content::Shader {
            shader: serde_json::Value::Null,
        };
        assert_eq!(length(&item, false, false), Duration::ZERO);
    }

    #[test]
    fn a_blend_sums_to_one() {
        for step in 0..=10 {
            let weight = step as f32 / 10.;
            let mut colors = Mix::one(None);
            colors.blend(Some("accent"), weight);
            let sum: f32 = colors.parts().iter().map(|(_, w)| w).sum();
            assert!((sum - 1.).abs() < 1e-6);
        }

        let mut same = Mix::one(Some("a"));
        same.blend(Some("a"), 0.5);
        assert_eq!(same.parts(), &[(Some("a"), 1.)]);
    }

    #[test]
    fn a_full_mix_lets_its_faintest_go() {
        let mut mix = Mix::one(Some("a"));
        for (name, weight) in [("b", 0.9), ("c", 0.8), ("d", 0.7), ("e", 0.6)] {
            mix.blend(Some(name), weight);
        }
        assert_eq!(mix.parts().len(), 4);
        assert_eq!(mix.top(), Some("e"));
    }

    #[test]
    fn a_change_that_came_with_the_theme_takes_its_ease_unless_the_item_says() {
        let mut item = CanvasItem::default();
        assert_eq!(length(&item, false, true), palette::theme_ease());
        assert_eq!(
            length(&item, true, true),
            Duration::ZERO,
            "Reduce Motion cuts"
        );

        item.ease = Some(120);
        assert_eq!(length(&item, false, true), ms(120));
    }

    fn cover(alpha: impl Fn(usize, usize) -> u8) -> Coverage {
        let side = COVER_CELLS;
        let pixels: Vec<u8> = (0..side * side)
            .flat_map(|ix| [0, 0, 0, alpha(ix % side, ix / side)])
            .collect();
        Coverage::of(side, side, &pixels)
    }

    fn composite(layers: &[(f32, f32)], draws: &[f32], shares: &[f32], backdrop: f32) -> [f32; 2] {
        let drawn = layers
            .iter()
            .zip(draws)
            .fold(backdrop, |under, ((color, alpha), draw)| {
                draw * alpha * color + (1. - draw * alpha) * under
            });
        let truth = layers
            .iter()
            .zip(shares)
            .map(|((color, alpha), share)| share * (alpha * color + (1. - alpha) * backdrop))
            .sum();
        [drawn, truth]
    }

    fn shares(mix: &Mix) -> Vec<f32> {
        mix.parts().iter().map(|(_, share)| *share).collect()
    }

    #[test]
    fn two_opaque_pictures_of_one_shape_mix_exactly_the_whole_way() {
        let disc = |x: usize, y: usize| {
            let off = (x as f32 - 15.5).hypot(y as f32 - 15.5);
            if off < 12. { 255 } else { 0 }
        };
        let (day, night) = (cover(disc), cover(disc));
        let sky = cover(|_, _| 255);

        for t in [0.1, 0.25, 0.5, 0.75, 0.9] {
            let mut pictures = Mix::one(Some("day"));
            pictures.blend(Some("night"), t);
            let shares = shares(&pictures);

            let draws = mix_draws(&pictures, &[Some(&day), Some(&night)]);
            assert!(
                (draws[0] - 1.).abs() < 1e-5 && (draws[1] - t).abs() < 1e-6,
                "{t}: {draws:?}"
            );
            let [drawn, truth] = composite(&[(0.9, 1.), (0.1, 1.)], &draws, &shares, 0.5);
            assert!((drawn - truth).abs() < 1e-5, "{t}: {drawn} against {truth}");

            let draws = mix_draws(&pictures, &[Some(&day), Some(&sky)]);
            assert!((draws[0] - 1.).abs() < 1e-5, "{t}: {draws:?}");
        }
    }

    #[test]
    fn pictures_that_share_nothing_each_draw_at_their_share() {
        let left = cover(|x, _| if x < 16 { 255 } else { 0 });
        let right = cover(|x, _| if x >= 16 { 255 } else { 0 });

        for t in [0.1, 0.5, 0.9] {
            let mut pictures = Mix::one(Some("left"));
            pictures.blend(Some("right"), t);
            let draws = mix_draws(&pictures, &[Some(&left), Some(&right)]);
            assert!((draws[0] - (1. - t)).abs() < 1e-5, "{t}: {draws:?}");

            let shares = shares(&pictures);
            let [drawn, truth] = composite(&[(0.9, 1.), (0.1, 0.)], &draws, &shares, 0.5);
            assert!((drawn - truth).abs() < 1e-5, "{t}: {drawn} against {truth}");
        }
    }

    #[test]
    fn a_partial_overlap_neither_cuts_nor_dips_far() {
        let wide = cover(|_, _| 255);
        let half = cover(|x, _| if x < 16 { 255 } else { 0 });

        let mut last = 1.;
        for step in 1..=20 {
            let t = step as f32 / 20.;
            let mut pictures = Mix::one(Some("wide"));
            pictures.blend(Some("half"), t);
            let draws = mix_draws(&pictures, &[Some(&wide), Some(&half)]);
            if step == 20 {
                assert_eq!(draws, [1.], "landed");
                break;
            }

            assert!(draws[0] <= last + 1e-6, "{t}: {draws:?}");
            last = draws[0];

            let shared = draws[1] + (1. - draws[1]) * draws[0];
            assert!(shared > 0.8, "{t}: {shared}");
        }
        assert!(last < 0.1, "{last}");
    }

    #[test]
    fn a_translucent_crossfade_holds_its_density() {
        let glass = cover(|_, _| 112);
        let alpha = 112. / 255.;
        for t in [0.1, 0.25, 0.5, 0.75, 0.9] {
            let mut pictures = Mix::one(Some("day"));
            pictures.blend(Some("night"), t);

            let draws = mix_draws(&pictures, &[Some(&glass), Some(&glass)]);
            let shares = shares(&pictures);
            let [drawn, truth] = composite(&[(1., alpha), (1., alpha)], &draws, &shares, 0.);
            assert!((drawn - truth).abs() < 1e-5, "{t}: {drawn} against {truth}");
        }
    }

    #[test]
    fn a_change_mid_crossfade_still_mixes_to_the_glass() {
        let glass = cover(|_, _| 128);
        let alpha = 128. / 255.;
        let mut pictures = Mix::one(Some("a"));
        pictures.blend(Some("b"), 0.4);
        pictures.blend(Some("c"), 0.3);
        assert_eq!(pictures.parts().len(), 3);

        let shares = shares(&pictures);
        assert!((shares.iter().sum::<f32>() - 1.).abs() < 1e-6);

        let draws = mix_draws(&pictures, &[Some(&glass); 3]);
        let [drawn, truth] = composite(&[(1., alpha); 3], &draws, &shares, 0.);
        assert!((drawn - truth).abs() < 1e-5, "{drawn} against {truth}");

        assert_eq!(mix_draws(&Mix::one(Some("a")), &[Some(&glass)]), [1.]);
        let mut pending = Mix::one(Some("a"));
        pending.blend(Some("b"), 0.5);
        assert_eq!(mix_draws(&pending, &[Some(&glass), None]), [1., 0.5]);
    }

    #[test]
    fn coverage_is_the_mean_alpha_by_cell() {
        let pixels: Vec<u8> = (0..64 * 64)
            .flat_map(|ix| [0, 0, 0, if ix % 64 < 32 { 255 } else { 0 }])
            .collect();
        let half = Coverage::of(64, 64, &pixels);
        let full = cover(|_, _| 255);
        assert!((full.under(&half) - 0.5).abs() < 1e-6);
        assert!((half.under(&full) - 1.).abs() < 1e-6);

        let clear = cover(|_, _| 0);
        assert_eq!(clear.under(&full), 1., "nothing to cover");
        assert_eq!(full.under(&clear), 0.);
    }
}
