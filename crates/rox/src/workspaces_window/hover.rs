//! How far each preview tile has eased between resting and hovered.

use std::collections::HashMap;
use std::f32::consts::TAU;
use std::time::{Duration, Instant};

use gpui::SharedString;
use rox_design::tokens;

const EASE: Duration = Duration::from_millis((tokens::EASE_SECS * 1000.) as u64);

/// Where a tile stands: 0 at rest, 1 hovered.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Stand {
    pub glow: f32,
    /// How far down its picture the frame has panned, as a share of what is out of sight.
    pub pan: f32,
}

struct Hover {
    on: bool,
    since: Instant,
    from: Stand,
    seen: bool,
}

impl Hover {
    /// `cycle` is one pan down the picture and back.
    fn stand(&self, cycle: Duration, now: Instant) -> Stand {
        let elapsed = now.saturating_duration_since(self.since).as_secs_f32();
        let t = (elapsed / EASE.as_secs_f32()).min(1.);
        let t = t * t * (3. - 2. * t);

        if !self.on {
            return Stand {
                glow: self.from.glow * (1. - t),
                pan: self.from.pan * (1. - t),
            };
        }

        // The pan is a cosine, joined at the point on its way down where the picture stands.
        let joined = (1. - 2. * self.from.pan).clamp(-1., 1.).acos() / TAU;
        let turns = joined + elapsed / cycle.as_secs_f32().max(0.001);

        Stand {
            glow: self.from.glow + (1. - self.from.glow) * t,
            pan: 0.5 - 0.5 * (turns * TAU).cos(),
        }
    }

    fn moving(&self, now: Instant) -> bool {
        self.on || now.saturating_duration_since(self.since) < EASE
    }
}

#[derive(Default)]
pub(crate) struct Hovers {
    tiles: HashMap<SharedString, Hover>,
}

impl Hovers {
    /// Where the tile `key` stands now. `still` is Reduce Motion: no easing and no pan.
    pub(crate) fn step(
        &mut self,
        key: &SharedString,
        on: bool,
        cycle: Duration,
        still: bool,
        now: Instant,
    ) -> Stand {
        if still {
            self.tiles.remove(key);
            return Stand {
                glow: if on { 1. } else { 0. },
                pan: 0.,
            };
        }

        if !on && !self.tiles.contains_key(key) {
            return Stand::default();
        }

        let hover = self.tiles.entry(key.clone()).or_insert(Hover {
            on,
            since: now,
            from: Stand::default(),
            seen: true,
        });
        hover.seen = true;

        if hover.on != on {
            hover.from = hover.stand(cycle, now);
            hover.on = on;
            hover.since = now;
        }

        hover.stand(cycle, now)
    }

    /// Forgets the tiles at rest and the ones not drawn since the last call. True while one still
    /// moves and wants another frame.
    pub(crate) fn settle(&mut self, now: Instant) -> bool {
        self.tiles
            .retain(|_, hover| std::mem::take(&mut hover.seen) && hover.moving(now));

        !self.tiles.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CYCLE: Duration = Duration::from_secs(4);

    fn near(a: Stand, b: Stand) {
        assert!(
            (a.glow - b.glow).abs() < 1e-3 && (a.pan - b.pan).abs() < 1e-3,
            "{a:?} against {b:?}"
        );
    }

    #[test]
    fn a_tile_eases_in_pans_and_eases_back_to_rest() {
        let mut hovers = Hovers::default();
        let key = SharedString::from("a");
        let start = Instant::now();

        near(
            hovers.step(&key, true, CYCLE, false, start),
            Stand::default(),
        );
        let halfway = hovers.step(&key, true, CYCLE, false, start + CYCLE / 2);
        near(halfway, Stand { glow: 1., pan: 1. });
        assert!(hovers.settle(start + CYCLE / 2));

        let left = start + CYCLE / 2;
        near(hovers.step(&key, false, CYCLE, false, left), halfway);
        let returning = hovers.step(&key, false, CYCLE, false, left + EASE / 2);
        near(
            returning,
            Stand {
                glow: 0.5,
                pan: 0.5,
            },
        );
        assert!(hovers.settle(left + EASE / 2));

        let rest = hovers.step(&key, false, CYCLE, false, left + EASE);
        near(rest, Stand::default());
        assert!(!hovers.settle(left + EASE));
    }

    #[test]
    fn a_turn_at_any_moment_carries_on_from_where_the_tile_stood() {
        let key = SharedString::from("a");
        let start = Instant::now();

        for left in [40, 170, 900, 2600, 3900] {
            for back in [30, 200, 340] {
                let mut hovers = Hovers::default();
                hovers.step(&key, true, CYCLE, false, start);

                let left = start + Duration::from_millis(left);
                let stood = hovers.step(&key, true, CYCLE, false, left);
                near(hovers.step(&key, false, CYCLE, false, left), stood);

                let back = left + Duration::from_millis(back);
                let stood = hovers.step(&key, false, CYCLE, false, back);
                near(hovers.step(&key, true, CYCLE, false, back), stood);
            }
        }
    }

    #[test]
    fn reduce_motion_cuts_and_asks_for_no_frames() {
        let mut hovers = Hovers::default();
        let key = SharedString::from("a");
        let now = Instant::now();

        let on = hovers.step(&key, true, CYCLE, true, now);
        assert_eq!(on, Stand { glow: 1., pan: 0. });
        assert_eq!(hovers.step(&key, false, CYCLE, true, now), Stand::default());
        assert!(!hovers.settle(now));
    }

    #[test]
    fn a_tile_no_longer_drawn_is_forgotten() {
        let mut hovers = Hovers::default();
        let now = Instant::now();

        hovers.step(&"a".into(), true, CYCLE, false, now);
        assert!(hovers.settle(now));
        assert!(!hovers.settle(now));
    }
}
