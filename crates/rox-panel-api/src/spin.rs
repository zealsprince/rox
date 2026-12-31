use std::collections::HashSet;
use std::f32::consts::TAU;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use gpui::{
    App, Div, EntityId, Global, Hsla, IntoElement, ParentElement, RenderOnce, SharedString, Styled,
    Transformation, Window, div, prelude::FluentBuilder as _, radians,
};
use gpui_component::{Icon, IconName, Sizable, Size};
use rox_design::{palette, tokens};

const STEPS: u128 = 16;

const TICK: Duration = Duration::from_millis(60);

/// For a mark that turns for minutes: each step redraws the window it's in.
const SLOW_TICK: Duration = Duration::from_millis(250);

const SLOW_STEPS: u128 = 8;

const STILL_TICK: Duration = Duration::from_millis(500);

/// A wait shorter than this never shows its spinner. A warm launch loads in about three frames,
/// and a spinner that long reads as a flicker.
pub const HOLD_BACK: Duration = Duration::from_millis(150);

/// Whether a wait that began `waited` ago is drawn: while its read is still out, and past the
/// hold-back a quick read never reaches.
pub fn wait_shows(waited: Option<Duration>, pending: bool) -> bool {
    waited.is_some_and(|waited| pending && waited >= HOLD_BACK)
}

#[derive(IntoElement)]
pub struct Spinner {
    size: Size,
    color: Option<Hsla>,
    slow: bool,
}

impl Spinner {
    pub fn new() -> Self {
        Self {
            size: Size::Medium,
            color: None,
            slow: false,
        }
    }

    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }

    /// Four steps a second, for work that can run for minutes.
    pub fn slow(mut self, slow: bool) -> Self {
        self.slow = slow;
        self
    }
}

impl Default for Spinner {
    fn default() -> Self {
        Self::new()
    }
}

impl Sizable for Spinner {
    fn with_size(mut self, size: impl Into<Size>) -> Self {
        self.size = size.into();
        self
    }
}

pub fn turn(still: bool, since: Duration) -> f32 {
    if still {
        return 0.;
    }

    stepped(since, TICK, STEPS)
}

fn stepped(since: Duration, tick: Duration, steps: u128) -> f32 {
    let step = since.as_millis() / tick.as_millis() % steps;
    step as f32 / steps as f32
}

fn epoch() -> Instant {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    *EPOCH.get_or_init(Instant::now)
}

#[derive(Default)]
struct Booked(HashSet<EntityId>);

impl Global for Booked {}

// One wake-up per view, booked only while a mark is drawn, so a hidden one costs no frames.
fn book(view: EntityId, every: Duration, cx: &mut App) {
    if !cx.default_global::<Booked>().0.insert(view) {
        return;
    }

    cx.spawn(async move |cx| {
        cx.background_executor().timer(every).await;
        cx.update(|cx| {
            cx.default_global::<Booked>().0.remove(&view);
            cx.notify(view);
        })
        .ok();
    })
    .detach();
}

impl RenderOnce for Spinner {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let still = rox_core::settings::reduce_motion();
        let every = match (still, self.slow) {
            (true, _) => STILL_TICK,
            (false, true) => SLOW_TICK,
            (false, false) => TICK,
        };
        book(window.current_view(), every, cx);

        let since = epoch().elapsed();
        let turned = match self.slow && !still {
            true => stepped(since, SLOW_TICK, SLOW_STEPS),
            false => turn(still, since),
        };

        Icon::new(IconName::LoaderCircle)
            .with_size(self.size)
            .when_some(self.color, |icon, color| icon.text_color(color))
            .transform(Transformation::rotate(radians(turned * TAU)))
    }
}

/// The mark beside a line of work under way, sized to sit in running text. It takes the line's
/// colour, so a muted line gets a muted mark.
pub fn working(line: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_XS)
        .min_w_0()
        .child(div().flex_none().child(Spinner::new().xsmall()))
        .child(div().min_w_0().child(line.into()))
}

/// A pane with nothing to show until the work lands: the mark above what's under way.
pub fn wait_face(line: impl Into<SharedString>) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(tokens::SPACE_SM)
        .p(tokens::SPACE_MD)
        .text_center()
        .text_color(palette::text_muted())
        .child(Spinner::new().with_size(Size::Small))
        .child(div().child(line.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wait_shows_only_for_a_read_still_out_past_the_hold_back() {
        let long = HOLD_BACK + Duration::from_millis(1);

        assert!(wait_shows(Some(long), true));
        assert!(!wait_shows(Some(HOLD_BACK / 2), true), "a quick read");
        assert!(!wait_shows(Some(long), false), "the read is back");
        assert!(!wait_shows(None, true), "a refresh nobody asked for");
    }

    #[test]
    fn reduce_motion_holds_the_mark_still() {
        for millis in [0, 59, 60, 500, 959, 10_000, 86_400_000] {
            assert_eq!(turn(true, Duration::from_millis(millis)), 0.);
        }
    }

    #[test]
    fn the_mark_steps_a_sixteenth_each_tick_and_comes_round() {
        assert_eq!(turn(false, Duration::ZERO), 0.);
        assert_eq!(turn(false, Duration::from_millis(59)), 0.);
        assert_eq!(turn(false, Duration::from_millis(240)), 0.25);
        assert_eq!(turn(false, Duration::from_millis(960)), 0.);
    }

    #[test]
    fn a_slow_mark_steps_an_eighth_four_times_a_second() {
        let slow = |millis| stepped(Duration::from_millis(millis), SLOW_TICK, SLOW_STEPS);

        assert_eq!(slow(249), 0.);
        assert_eq!(slow(250), 0.125);
        assert_eq!(slow(1_000), 0.5);
        assert_eq!(slow(2_000), 0.);
    }
}
