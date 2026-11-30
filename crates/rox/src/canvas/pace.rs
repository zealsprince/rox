use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui::{Context, Task};

use crate::panels::canvas::CanvasPanel;

pub(crate) const STEP: f32 = 1.0;

pub(crate) const FADE_STEP: f32 = 2. / 255.;

const LONGEST: Duration = Duration::from_millis(250);

const FIRST: Duration = Duration::from_millis(16);

#[derive(Clone, Copy, Debug)]
pub(crate) struct Seen {
    pub corners: [[f32; 2]; 4],
    pub opacity: f32,
}

#[derive(Default)]
pub(crate) struct Pace {
    last: Option<(Instant, HashMap<String, Seen>)>,
    wake: Option<Task<()>>,
}

impl Pace {
    pub(crate) fn follow(
        &mut self,
        seen: HashMap<String, Seen>,
        now: Instant,
        cx: &mut Context<CanvasPanel>,
    ) {
        let wait = match self.last.take() {
            Some((at, before)) => wait(&before, &seen, now.saturating_duration_since(at)),
            None => FIRST,
        };
        self.last = Some((now, seen));

        self.wake = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |_, cx| cx.notify()).ok();
        }));
    }

    pub(crate) fn stop(&mut self) {
        self.last = None;
        self.wake = None;
    }
}

fn wait(
    before: &HashMap<String, Seen>,
    now: &HashMap<String, Seen>,
    elapsed: Duration,
) -> Duration {
    let secs = elapsed.as_secs_f32();
    if secs <= 0. {
        return Duration::ZERO;
    }

    let mut moved = 0f32;
    let mut faded = 0f32;
    for (id, seen) in now {
        let Some(was) = before.get(id) else {
            continue;
        };

        for (a, b) in seen.corners.iter().zip(&was.corners) {
            moved = moved.max((a[0] - b[0]).hypot(a[1] - b[1]));
        }
        faded = faded.max((seen.opacity - was.opacity).abs());
    }

    let rate = (moved / STEP).max(faded / FADE_STEP) / secs;
    if !rate.is_finite() {
        return Duration::ZERO;
    }
    if rate <= 0. {
        return LONGEST;
    }

    Duration::from_secs_f32(1. / rate).min(LONGEST)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32, opacity: f32) -> HashMap<String, Seen> {
        let corners = [[x, 0.], [x + 10., 0.], [x + 10., 10.], [x, 10.]];
        HashMap::from([("bubble".to_string(), Seen { corners, opacity })])
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn close(a: Duration, b: Duration) -> bool {
        (a.as_secs_f32() - b.as_secs_f32()).abs() < 1e-4
    }

    #[test]
    fn the_wait_is_how_long_a_step_takes_at_the_speed_measured() {
        assert!(close(wait(&at(0., 1.), &at(0.5, 1.), ms(20)), ms(40)));

        assert!(close(wait(&at(0., 1.), &at(1., 1.), ms(20)), ms(20)));
    }

    #[test]
    fn a_fade_paces_by_colour_levels() {
        let level = 1. / 255.;
        let waited = wait(&at(0., 0.5), &at(0., 0.5 + level), ms(20));
        assert!(close(waited, ms(40)));
    }

    #[test]
    fn nothing_moving_waits_the_longest_and_a_jump_draws_at_once() {
        assert_eq!(wait(&at(0., 1.), &at(0., 1.), ms(20)), LONGEST);
        assert_eq!(wait(&at(0., 1.), &at(0.001, 1.), ms(20)), LONGEST);

        assert!(wait(&at(0., 1.), &at(900., 1.), ms(30)) < ms(1));
    }

    #[test]
    fn an_item_new_since_the_last_frame_has_no_speed() {
        let before = HashMap::new();
        assert_eq!(wait(&before, &at(500., 1.), ms(20)), LONGEST);
    }
}
