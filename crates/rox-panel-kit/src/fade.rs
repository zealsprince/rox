use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
pub struct Fade {
    pub from: f32,
    pub to: f32,
    pub since: Instant,
}

impl Default for Fade {
    fn default() -> Self {
        Fade {
            from: 1.0,
            to: 1.0,
            since: Instant::now(),
        }
    }
}

impl Fade {
    pub fn settled(at: f32) -> Fade {
        Fade {
            from: at,
            to: at,
            since: Instant::now(),
        }
    }

    pub fn opacity(&self, duration: Duration) -> f32 {
        opacity(self.since.elapsed(), duration, self.from, self.to)
    }

    pub fn running(&self, duration: Duration) -> bool {
        self.from != self.to && self.since.elapsed() < duration
    }

    pub fn retarget(&mut self, to: f32, duration: Duration) {
        if self.to == to {
            return;
        }
        *self = Fade {
            from: self.opacity(duration),
            to,
            since: Instant::now(),
        };
    }
}

pub fn opacity(elapsed: Duration, duration: Duration, from: f32, to: f32) -> f32 {
    if duration.is_zero() {
        return to;
    }
    let progress = (elapsed.as_secs_f32() / duration.as_secs_f32()).clamp(0.0, 1.0);
    from + (to - from) * progress
}

/// Blade writes `Bgra8Unorm` under `ColorSpace::Srgb` with no hardware encode, so a mix `m` reads
/// as `m^(2.2/3)`. Raising the ramp to `3/2.2` cancels that.
pub const SHAPE: f32 = 3.0 / 2.2;

/// The derivation assumes a near-black background, which every stock theme has.
pub fn mix(opacity: f32) -> f32 {
    // `max` after the clamp is the NaN guard: clamp passes NaN, and NaN in the uniforms draws
    // nothing.
    opacity.clamp(0.0, 1.0).max(0.0).powf(SHAPE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ramp_runs_on_the_clock_and_stops_at_its_target() {
        let second = Duration::from_secs(1);

        assert_eq!(opacity(Duration::ZERO, second, 1.0, 0.0), 1.0);
        assert_eq!(opacity(Duration::from_millis(500), second, 1.0, 0.0), 0.5);
        assert_eq!(opacity(second, second, 1.0, 0.0), 0.0);

        assert_eq!(opacity(Duration::from_secs(30), second, 1.0, 0.0), 0.0);

        assert_eq!(opacity(Duration::ZERO, second, 0.0, 1.0), 0.0);
        assert_eq!(opacity(Duration::from_millis(250), second, 0.0, 1.0), 0.25);
        assert_eq!(opacity(second, second, 0.0, 1.0), 1.0);

        let turned = opacity(Duration::from_millis(500), second, 0.4, 1.0);
        assert!((turned - 0.7).abs() < 1e-6, "half way from 0.4 to 1.0");

        assert_eq!(opacity(Duration::ZERO, Duration::ZERO, 1.0, 0.0), 0.0);
        assert_eq!(opacity(Duration::ZERO, Duration::ZERO, 0.0, 1.0), 1.0);
    }

    #[test]
    fn the_shaping_holds_both_ends_and_bends_the_middle() {
        assert_eq!(mix(0.0), 0.0);
        assert_eq!(mix(1.0), 1.0);

        for step in 1..10 {
            let ramp = step as f32 / 10.0;
            let mixed = mix(ramp);
            assert!(mixed < ramp, "{ramp} shaped to {mixed}");
            assert!(mixed > 0.0);
        }

        let mut last = mix(0.0);
        for step in 1..=100 {
            let mixed = mix(step as f32 / 100.0);
            assert!(mixed > last, "step {step}");
            last = mixed;
        }

        assert_eq!(mix(-1.0), 0.0);
        assert_eq!(mix(2.0), 1.0);
        assert!(mix(f32::NAN).is_finite());

        for step in 1..10 {
            let ramp = step as f32 / 10.0;
            let perceived = mix(ramp).powf(2.2 / 3.0);
            assert!(
                (perceived - ramp).abs() < 1e-5,
                "{ramp} read as {perceived}"
            );
        }
    }

    #[test]
    fn a_turnaround_starts_where_the_last_fade_got_to() {
        let second = Duration::from_secs(1);
        let mut fade = Fade::settled(1.0);
        fade.retarget(0.0, second);
        assert!(fade.running(second));

        let since = fade.since;
        fade.retarget(0.0, second);
        assert_eq!(fade.since, since);
        fade.retarget(1.0, second);
        assert!(fade.from < 1.0, "turned around at {}", fade.from);
    }
}
