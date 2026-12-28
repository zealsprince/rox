//! How an animated visual asks for its next frame under a frame rate limit, and the words its
//! settings and readout use to say which limit holds. A visual with no limit asks exactly as it
//! would without this module: no timer and no extra frame.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{App, Context, Div, EntityId, SharedString, Task, Window, div, prelude::*};
use rox_core::settings::visuals::{self, Cap, Holder};
use rox_design::{palette, tokens};
use rox_panel_kit::ui::{self as settings_ui, Rows};
use rox_panel_kit::{Valued, locked_unless, valued};

use crate::panel::{ScrubState, ValueEdit};

/// When the next frame may go. Each slot follows the last by one frame's length rather than the
/// moment it actually went, so a late timer doesn't drift the rate down.
#[derive(Clone, Copy, Debug, Default)]
pub struct Clock {
    next: Option<Instant>,
}

impl Clock {
    /// The moment the next frame may go, or None when it may go at `now`.
    pub fn due(&self, fps: Option<u32>, now: Instant) -> Option<Instant> {
        fps?;
        self.next.filter(|at| *at > now)
    }

    pub fn went(&mut self, fps: Option<u32>, now: Instant) {
        let Some(fps) = fps.filter(|fps| *fps > 0) else {
            self.next = None;
            return;
        };

        let gap = Duration::from_secs_f64(1.0 / fps as f64);
        self.next = Some(match self.next {
            Some(at) if at <= now && now < at + gap => at + gap,
            _ => now + gap,
        });
    }
}

#[derive(Default)]
struct Turns {
    clock: Clock,
    waiting: bool,
    /// Whether the view has drawn since `Pace::notify` last asked.
    drawn: bool,
}

/// A view's frame requests held to a rate. One request that arrives before its slot becomes a
/// timer that notifies the view when the slot comes, so the last frame before the visual settles
/// is never lost.
#[derive(Default)]
pub struct Pace {
    turns: Rc<RefCell<Turns>>,
    timer: Option<Task<()>>,
}

impl Pace {
    /// `window.request_animation_frame()`, held to `fps`. Call it where that call was.
    pub fn next_frame(&mut self, fps: Option<u32>, window: &Window, cx: &mut App) {
        if self.take_turn(fps, window.current_view(), cx) {
            window.request_animation_frame();
        }
    }

    /// Call it from the view's render: [`Pace::notify`] stays quiet until it's been called.
    pub fn drawn(&mut self) {
        self.turns.borrow_mut().drawn = true;
    }

    /// `cx.notify()`, held to `fps`. A view that hasn't drawn since the last ask is off screen or
    /// already has a frame coming, and asking again would redraw its window for nothing.
    pub fn notify<V: 'static>(&mut self, fps: Option<u32>, cx: &mut Context<V>) {
        if !self.turns.borrow().drawn {
            return;
        }

        if self.take_turn(fps, cx.entity_id(), cx) {
            self.turns.borrow_mut().drawn = false;
            cx.notify();
        }
    }

    fn take_turn(&mut self, fps: Option<u32>, view: EntityId, cx: &mut App) -> bool {
        visuals::note_drawn();
        if fps.is_none() {
            if self.timer.take().is_some() {
                let mut turns = self.turns.borrow_mut();
                turns.clock = Clock::default();
                turns.waiting = false;
            }
            return true;
        }

        let now = Instant::now();
        let mut turns = self.turns.borrow_mut();
        if turns.waiting {
            return false;
        }

        let Some(at) = turns.clock.due(fps, now) else {
            turns.clock.went(fps, now);
            return true;
        };

        turns.waiting = true;
        drop(turns);

        let shared = self.turns.clone();
        self.timer = Some(cx.spawn(async move |cx| {
            cx.background_executor()
                .timer(at.saturating_duration_since(Instant::now()))
                .await;

            cx.update(|cx| {
                let mut turns = shared.borrow_mut();
                turns.waiting = false;
                turns.drawn = false;
                turns.clock.went(fps, Instant::now());
                drop(turns);
                cx.notify(view);
            })
            .ok();
        }));
        false
    }
}

/// The rate a visual's own limit and the application's leave it, as a frame rate.
pub fn fps(panel: Option<u32>) -> Option<u32> {
    visuals::frame_cap(panel).map(|cap| cap.fps)
}

/// The line a frame rate readout adds: the limit holding the rate and where it comes from.
pub fn held_line(cap: Option<Cap>) -> Option<SharedString> {
    let cap = cap?;
    let fps = cap.fps.to_string();

    Some(match cap.by {
        Holder::Panel => rox_i18n::t!("pace-held-panel", fps = fps),
        Holder::App => rox_i18n::t!("pace-held-app", fps = fps),
        Holder::Background => rox_i18n::t!("pace-held-background", fps = fps),
    })
}

/// What a visual's Maximum Frame Rate row says beneath it: a lower application limit that holds
/// instead, and the rate it drops to while rox is in the background.
pub fn limit_notes(panel: Option<u32>) -> Vec<SharedString> {
    let mut notes = Vec::new();

    let app = visuals::app_limit();
    if let Some(app) = app.filter(|app| panel.is_none_or(|panel| *app < panel)) {
        notes.push(rox_i18n::t!("pace-note-app", fps = app.to_string()));
    }

    let front = visuals::lowest(panel, app, None).map(|cap| cap.fps);
    if let Some(behind) = visuals::background_limit().filter(|b| front.is_none_or(|f| *b < f)) {
        notes.push(rox_i18n::t!(
            "pace-note-background",
            fps = behind.to_string()
        ));
    }

    notes
}

/// What a Render Scale row says beneath it while the picture draws below the display's own
/// resolution.
pub fn scale_note() -> Option<SharedString> {
    visuals::drawn_below()
        .map(|scale| rox_i18n::t!("pace-note-scale", scale = format!("{scale:.1}")))
}

pub fn note(lines: Vec<SharedString>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_XS)
        .text_xs()
        .text_color(palette::text_muted())
        .children(lines)
}

/// The rows a visual's settings share: Maximum Frame Rate and Render Scale, each with the note
/// that says what else holds it.
pub trait VisualRows: Sized {
    /// `control` sets the visual's own limit, `panel` is that limit as it stands.
    fn max_fps_row(
        self,
        key: &'static str,
        keywords: &[&str],
        control: impl IntoElement + 'static,
        panel: Option<u32>,
    ) -> Self;

    fn scale_row(
        self,
        key: &'static str,
        keywords: &[&str],
        control: impl IntoElement + 'static,
    ) -> Self;
}

impl VisualRows for Rows<'_> {
    fn max_fps_row(
        self,
        key: &'static str,
        keywords: &[&str],
        control: impl IntoElement + 'static,
        panel: Option<u32>,
    ) -> Self {
        self.keyed_noted(key, keywords, control, limit_notes(panel), |lines| {
            note(lines).into_any_element()
        })
    }

    fn scale_row(
        self,
        key: &'static str,
        keywords: &[&str],
        control: impl IntoElement + 'static,
    ) -> Self {
        let notes = scale_note().into_iter().collect();

        self.keyed_noted(key, keywords, control, notes, |lines| {
            note(lines).into_any_element()
        })
    }
}

/// A switch for a visual's own limit, with the rate under it. The slider stays while the
/// limit is off, showing what switching it on would set.
pub fn max_fps_control<P: 'static>(
    scrub: &ScrubState,
    edit: &ValueEdit,
    max_fps: Option<u32>,
    set: impl Fn(&mut P, Option<u32>, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Valued {
    let on = max_fps.is_some();
    let rate = {
        let set = set.clone();
        settings_ui::scalar(
            scrub,
            edit,
            max_fps.unwrap_or(visuals::MAX_FPS) as f32,
            settings_ui::span(visuals::FPS_MIN as f32, visuals::FPS_MAX as f32, " fps").hard(),
            move |this: &mut P, fps, cx| {
                if !on {
                    return;
                }
                let fps = (fps.round() as u32).clamp(visuals::FPS_MIN, visuals::FPS_MAX);
                set(this, Some(fps), cx);
            },
            cx,
        )
    };

    let switch = crate::panel::toggle(
        on,
        move |this: &mut P, on, cx| set(this, on.then_some(visuals::MAX_FPS), cx),
        cx,
    );

    valued(switch, Some(locked_unless(on, rate)))
}

#[cfg(test)]
mod tests {
    use gpui::{AnyView, Entity, StyleRefinement, TestAppContext, VisualTestContext};

    use super::*;

    fn after(start: Instant, millis: u64) -> Instant {
        start + Duration::from_millis(millis)
    }

    #[test]
    fn with_no_limit_every_frame_goes_at_once() {
        let start = Instant::now();
        let mut clock = Clock::default();

        for tick in 0..10 {
            let now = after(start, tick);
            assert_eq!(clock.due(None, now), None);
            clock.went(None, now);
        }
    }

    #[test]
    fn a_limit_spaces_frames_a_frame_length_apart() {
        let start = Instant::now();
        let mut clock = Clock::default();

        assert_eq!(
            clock.due(Some(10), start),
            None,
            "the first frame goes at once"
        );
        clock.went(Some(10), start);

        assert_eq!(
            clock.due(Some(10), after(start, 16)),
            Some(after(start, 100))
        );
        assert_eq!(clock.due(Some(10), after(start, 100)), None);
    }

    #[test]
    fn a_late_timer_keeps_the_cadence() {
        let start = Instant::now();
        let mut clock = Clock::default();
        clock.went(Some(10), start);

        // Each slot fires 3 ms late. The rate holds at 10 rather than sliding toward 9.7.
        let mut went = Vec::new();
        for slot in 1..=20u64 {
            let at = clock.due(Some(10), start).unwrap();
            assert_eq!(at, after(start, slot * 100));
            let late = at + Duration::from_millis(3);
            clock.went(Some(10), late);
            went.push(late);
        }
        assert_eq!(*went.last().unwrap(), after(start, 2003));
    }

    #[test]
    fn a_long_rest_starts_the_cadence_over() {
        let start = Instant::now();
        let mut clock = Clock::default();
        clock.went(Some(10), start);

        let back = after(start, 5_000);
        assert_eq!(clock.due(Some(10), back), None);
        clock.went(Some(10), back);
        assert_eq!(clock.due(Some(10), back), Some(after(start, 5_100)));
    }

    #[test]
    fn lifting_the_limit_forgets_the_slot() {
        let start = Instant::now();
        let mut clock = Clock::default();
        clock.went(Some(10), start);

        clock.went(None, after(start, 1));
        assert_eq!(clock.due(Some(10), after(start, 2)), None);
    }

    struct Visual {
        pace: Pace,
        fps: Option<u32>,
        draws: usize,
    }

    impl Render for Visual {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.pace.drawn();
            self.draws += 1;
            div().size_full()
        }
    }

    /// Reads the visual whether or not it shows it, as a tab strip does for a tab's title, so
    /// the visual's notify redraws the window either way.
    struct Tabs {
        visual: Entity<Visual>,
        front: bool,
        draws: usize,
    }

    impl Render for Tabs {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.draws += 1;
            let _title = self.visual.read(cx).fps;

            div().size_full().children(self.front.then(|| {
                AnyView::from(self.visual.clone()).cached(StyleRefinement::default().size_full())
            }))
        }
    }

    struct Rig<'a> {
        tabs: Entity<Tabs>,
        visual: Entity<Visual>,
        cx: &'a mut VisualTestContext,
    }

    impl Rig<'_> {
        fn new(fps: Option<u32>, cx: &mut TestAppContext) -> Rig<'_> {
            let (tabs, cx) = cx.add_window_view(|_, cx| Tabs {
                visual: cx.new(|_| Visual {
                    pace: Pace::default(),
                    fps,
                    draws: 0,
                }),
                front: true,
                draws: 0,
            });
            let visual = tabs.read_with(cx, |tabs, _| tabs.visual.clone());
            cx.run_until_parked();

            Rig { tabs, visual, cx }
        }

        /// The window's redraws and the visual's own over `ticks` playback ticks.
        fn tick(&mut self, ticks: usize) -> (usize, usize) {
            let before = self.draws();
            for _ in 0..ticks {
                self.visual
                    .update(self.cx, |visual, cx| visual.pace.notify(visual.fps, cx));
                self.cx.run_until_parked();
            }

            self.since(before)
        }

        fn wait(&mut self, length: Duration) -> (usize, usize) {
            let before = self.draws();
            self.cx.executor().advance_clock(length);
            self.cx.run_until_parked();

            self.since(before)
        }

        fn show(&mut self, front: bool) {
            self.tabs.update(self.cx, |tabs, cx| {
                tabs.front = front;
                cx.notify();
            });
            self.cx.run_until_parked();
        }

        fn draws(&mut self) -> (usize, usize) {
            let window = self.tabs.read_with(self.cx, |tabs, _| tabs.draws);
            (window, self.visual.read_with(self.cx, |v, _| v.draws))
        }

        fn since(&mut self, before: (usize, usize)) -> (usize, usize) {
            let now = self.draws();
            (now.0 - before.0, now.1 - before.1)
        }
    }

    const SLOT: Duration = Duration::from_secs(1);

    #[gpui::test]
    fn a_visual_on_screen_draws_on_every_tick(cx: &mut TestAppContext) {
        let mut rig = Rig::new(None, cx);

        assert_eq!(rig.tick(20), (20, 20));
    }

    #[gpui::test]
    fn a_hidden_visual_asks_once_until_it_shows_again(cx: &mut TestAppContext) {
        let mut rig = Rig::new(None, cx);
        rig.tick(3);

        rig.show(false);
        assert_eq!(rig.tick(20), (1, 0), "one redraw, without the visual in it");
        assert_eq!(rig.tick(20), (0, 0));

        rig.show(true);
        assert_eq!(rig.tick(20), (20, 20));
    }

    // The slots run on the real clock, so they're a second long and a slow machine still lands
    // its ticks inside one.
    #[gpui::test]
    fn a_limited_visual_on_screen_draws_once_a_slot(cx: &mut TestAppContext) {
        let mut rig = Rig::new(Some(1), cx);
        assert_eq!(rig.tick(5), (1, 1), "the first goes at once");

        for _ in 0..3 {
            assert_eq!(rig.wait(SLOT), (1, 1));
            assert_eq!(rig.tick(5), (0, 0), "the rest wait for the slot");
        }
    }

    #[gpui::test]
    fn a_slot_that_comes_up_hidden_is_the_last_ask(cx: &mut TestAppContext) {
        let mut rig = Rig::new(Some(1), cx);
        rig.tick(2);

        rig.show(false);
        assert_eq!(rig.wait(SLOT), (1, 0));
        for _ in 0..3 {
            assert_eq!(rig.tick(5), (0, 0));
            assert_eq!(rig.wait(SLOT), (0, 0));
        }

        rig.show(true);
        rig.tick(2);
        assert_eq!(rig.wait(SLOT), (1, 1));
    }

    #[gpui::test]
    fn lifting_the_limit_while_a_slot_waits_keeps_a_visual_drawing(cx: &mut TestAppContext) {
        let mut rig = Rig::new(Some(1), cx);
        rig.tick(2);

        rig.visual.update(rig.cx, |visual, _| visual.fps = None);
        assert_eq!(rig.tick(10), (10, 10));
    }
}
