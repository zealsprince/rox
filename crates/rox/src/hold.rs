//! A command that repeats for as long as its button is held.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{App, EntityId, Task, Window};

use crate::keymap;

const DELAY: Duration = Duration::from_millis(300);
const EVERY: Duration = Duration::from_millis(80);

/// Repeats in a row with no paint of the button before it counts as gone.
const UNDRAWN_MOST: u8 = 3;

/// Dropping it stops the repeat.
pub(crate) struct Hold {
    undrawn: Rc<Cell<u8>>,
    _repeat: Task<()>,
}

impl Hold {
    /// The repeats that follow a press, which runs the command itself. None for a command that
    /// runs once however long it's held. `host` is the view that draws the button.
    pub(crate) fn start(
        action: &str,
        host: EntityId,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Self> {
        if !keymap::repeats(action) {
            return None;
        }

        let undrawn = Rc::new(Cell::new(0));
        let missed = undrawn.clone();
        let action = action.to_string();
        let was_active = window.is_window_active();

        let repeat = window.spawn(cx, async move |cx| {
            cx.background_executor().timer(DELAY).await;

            loop {
                let ran = cx.update(|window, cx| {
                    let lost = was_active && !window.is_window_active();
                    if lost || missed.get() >= UNDRAWN_MOST {
                        return false;
                    }

                    missed.set(missed.get() + 1);
                    cx.notify(host);
                    keymap::dispatch(&action, window, cx)
                });
                if !matches!(ran, Ok(true)) {
                    return;
                }

                cx.background_executor().timer(EVERY).await;
            }
        });

        Some(Hold {
            undrawn,
            _repeat: repeat,
        })
    }

    /// Said on each paint of the button. One taken off the screen mid-press never hears the
    /// release, so its repeat has to run out without one.
    pub(crate) fn drawn(&self) {
        self.undrawn.set(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use gpui::{Empty, TestAppContext};

    use crate::workspace::SpeedUp;

    #[gpui::test]
    fn a_hold_repeats_until_it_is_dropped_or_its_button_is_gone(cx: &mut TestAppContext) {
        let ran = Rc::new(Cell::new(0));
        let counted = ran.clone();
        cx.update(|cx| cx.on_action(move |_: &SpeedUp, _| counted.set(counted.get() + 1)));

        let window = cx.add_window(|_, _| Empty);
        let start = |action: &str, cx: &mut TestAppContext| {
            window
                .update(cx, |_, window, cx| {
                    Hold::start(action, cx.entity_id(), window, cx)
                })
                .unwrap()
        };
        let wait = |millis: u64, cx: &mut TestAppContext| {
            cx.executor().advance_clock(Duration::from_millis(millis));
            cx.run_until_parked();
        };

        assert!(start("toggle_speed", cx).is_none(), "it runs once");

        let hold = start("speed_up", cx).expect("a step repeats");
        cx.run_until_parked();
        wait(290, cx);
        assert_eq!(ran.get(), 0, "the press itself is the caller's to run");

        wait(20, cx);
        assert_eq!(ran.get(), 1);
        for repeat in 2..8 {
            hold.drawn();
            wait(80, cx);
            assert_eq!(ran.get(), repeat);
        }

        drop(hold);
        wait(1_000, cx);
        assert_eq!(ran.get(), 7, "a release stops it");

        let _undrawn = start("speed_up", cx).expect("a step repeats");
        cx.run_until_parked();
        wait(300, cx);
        for _ in 0..20 {
            wait(80, cx);
        }
        assert_eq!(ran.get(), 7 + i32::from(UNDRAWN_MOST));
    }
}
