//! What calls an item with a Visibility up and what holds it there: the pointer, a press, an open
//! menu, the keyboard.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Context, FocusHandle, HitboxBehavior, HitboxId, MouseDownEvent,
    MouseExitEvent, MouseMoveEvent, MouseUpEvent, Subscription, Task, Window, canvas, prelude::*,
};
use rox_canvas::Visibility;

use super::{CanvasPanel, local_point, pinned};
use crate::canvas::reveal::{self, Call, Reveals, Veils};
use crate::panels::drawer;

/// How often an open menu is checked for having closed, which nothing tells the canvas about.
const MENU_POLL: Duration = Duration::from_millis(250);

/// The preview an item's Visibility eye turns on.
pub(crate) const PREVIEW: &str = ":hidden";

pub(super) struct Revealing {
    pub held: Reveals,
    /// Over every layer, so only something drawn over the canvas covers it.
    over: Rc<Cell<Option<HitboxId>>>,
    wake: Option<(Instant, Task<()>)>,
    focused: Option<FocusHandle>,
    /// Whether the keyboard put the focus where it is. A click leaves it behind on whatever it
    /// pressed, which would hold a strip up for good.
    by_key: bool,
    last_was_key: Rc<Cell<bool>>,
    _keys: Subscription,
}

impl Revealing {
    pub(super) fn new(cx: &mut App) -> Self {
        let last_was_key = Rc::new(Cell::new(false));
        let _keys = cx.intercept_keystrokes({
            let last = last_was_key.clone();
            move |_, _, _| last.set(true)
        });

        Revealing {
            held: Reveals::default(),
            over: Rc::default(),
            wake: None,
            focused: None,
            by_key: false,
            last_was_key,
            _keys,
        }
    }

    fn follow_focus(&mut self, window: &Window, cx: &App) {
        let focused = window.focused(cx);
        if focused != self.focused {
            self.by_key = self.last_was_key.get();
            self.focused = focused;
        }
    }
}

fn menu_open(window: &Window) -> bool {
    let contexts = window.context_stack();
    drawer::floating_open(&contexts) || contexts.iter().any(|context| context.contains("MenuNav"))
}

fn typing(window: &Window) -> bool {
    window
        .context_stack()
        .iter()
        .any(|context| context.contains("Input"))
}

impl CanvasPanel {
    /// The veils for this frame. Each frame asks for a judgement of its own, since a change of
    /// focus or an edit only shows up as a render.
    pub(super) fn veils(
        &mut self,
        active: bool,
        still: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Veils {
        let items = reveal::hiding(&self.config.canvas.items);
        if items.is_empty() {
            self.revealing.held.keep(&items);
            self.revealing.wake = None;
            return Veils::new();
        }

        if self.design {
            let preview = self.hidden_preview(active, &items);
            self.revealing
                .held
                .stand(&items, preview.as_ref().map(|(id, _)| id.as_str()));
            if let Some((id, visibility)) = &preview {
                self.revealing.held.preview(id, visibility, Instant::now());
            }
        } else {
            self.revealing.held.keep(&items);
        }

        // Not here: the key contexts of a window that hasn't drawn yet can't be read.
        cx.defer_in(window, |this, window, cx| {
            if this.judge(false, window, cx) {
                cx.notify();
            }
        });

        let (mut veils, more) = self.revealing.held.veils(&items, still, Instant::now());
        if more {
            window.request_animation_frame();
        }

        if !self.design {
            self.stand_in(&mut veils, window, cx);
        }
        veils
    }

    /// The item whose hidden state is previewed, unless one of several selected.
    fn hidden_preview(
        &self,
        active: bool,
        items: &[(String, Visibility)],
    ) -> Option<(String, Visibility)> {
        let (id, case) = self.inspector.preview().filter(|_| active)?;
        if case != PREVIEW || self.selected.primary() != Some(id) {
            return None;
        }
        items.iter().find(|(held, _)| held == id).cloned()
    }

    /// An item that isn't painted isn't in the tab order, so an empty stop takes its place there.
    /// The focus landing on it brings the item up and moves on into it.
    fn stand_in(&mut self, veils: &mut Veils, window: &mut Window, cx: &mut Context<Self>) {
        let tabbed = self.revealing.held.tabbed(|stop| stop.is_focused(window));
        // This frame paints the item, so its own stops are there by the next.
        if tabbed
            .as_ref()
            .is_some_and(|id| self.revealing.held.is_up(id))
        {
            cx.on_next_frame(window, |this, window, _| {
                if this
                    .revealing
                    .held
                    .tabbed(|stop| stop.is_focused(window))
                    .is_some()
                {
                    window.focus_next();
                }
            });
        }

        for (id, veil) in veils {
            if !veil.gone && tabbed.as_ref() != Some(id) {
                continue;
            }

            let holds_panels = self
                .config
                .canvas
                .find(id)
                .is_some_and(|item| !reveal::grids_in(item).is_empty());
            if holds_panels {
                let new = || cx.focus_handle().tab_index(0).tab_stop(true);
                veil.stop = Some(self.revealing.held.stop(id, new));
            }
        }
    }

    /// Whether the keyboard is in an item, or something is being typed there.
    fn has_keyboard(&self, id: &str, window: &Window, cx: &App) -> bool {
        (self.revealing.by_key || typing(window)) && self.has_focus(id, window, cx)
    }

    fn has_focus(&self, id: &str, window: &Window, cx: &App) -> bool {
        let Some(item) = self.config.canvas.find(id) else {
            return false;
        };
        reveal::grids_in(item).iter().any(|grid| {
            self.grid_panels(grid, cx)
                .iter()
                .any(|(panel, _)| panel.focus_handle(cx).contains_focused(window, cx))
        })
    }

    /// Asks every item that hides whether it should be up. True when one turned.
    fn judge(&mut self, moved: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let mut items = reveal::hiding(&self.config.canvas.items);
        if self.design {
            let active = self.is_active(cx);
            let preview = self.hidden_preview(active, &items);
            items.retain(|item| preview.as_ref() == Some(item));
        }
        if items.is_empty() {
            self.revealing.wake = None;
            return false;
        }

        self.revealing.follow_focus(window, cx);
        let tabbed = self.revealing.held.tabbed(|stop| stop.is_focused(window));

        let pointer = self.revealing.held.pointer();
        let covered = pointer.is_some()
            && self
                .revealing
                .over
                .get()
                .is_some_and(|over| !over.is_hovered(window));

        // The inspector covers the canvas too, and there it reads as the pointer being gone.
        let floating = !self.design && (covered || menu_open(window));
        let pointer = pointer.filter(|_| !covered);

        let now = Instant::now();
        let mut turned = false;
        for (id, visibility) in &items {
            let on_item =
                pointer.is_some_and(|at| self.shape(id).is_some_and(|shape| shape.holds(at)));
            let wanted = reveal::wanted(visibility, on_item, pointer.is_some(), moved);

            let call = if tabbed.as_ref() == Some(id)
                || (!self.design && self.has_keyboard(id, window, cx))
            {
                Call::Raise
            } else if floating || self.revealing.held.is_pressed(id) {
                Call::Stay
            } else if wanted {
                Call::Come
            } else {
                Call::Go
            };
            if !self.revealing.held.call(id, call, visibility, now) {
                continue;
            }

            turned = true;
            // Keys go nowhere while the focus is on something that isn't painted.
            let leaves = call == Call::Go && visibility.floor() <= 0.;
            if !self.design && leaves && self.has_focus(id, window, cx) {
                cx.defer_in(window, |this, window, _| window.focus(&this.focus));
            }
        }

        let poll = (floating && self.revealing.held.any_up()).then(|| now + MENU_POLL);
        let due = [self.revealing.held.due(), poll]
            .into_iter()
            .flatten()
            .min();
        self.wake_to_judge(due, window, cx);
        turned
    }

    /// A move that puts the time off leaves the timer as it is, to look again when it fires.
    fn wake_to_judge(&mut self, due: Option<Instant>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(due) = due else {
            self.revealing.wake = None;
            return;
        };
        if self
            .revealing
            .wake
            .as_ref()
            .is_some_and(|(at, _)| *at <= due)
        {
            return;
        }

        let task = cx.spawn_in(window, async move |this, cx| {
            let wait = due.saturating_duration_since(Instant::now());
            cx.background_executor().timer(wait).await;

            this.update_in(cx, |this, window, cx| {
                this.revealing.wake = None;
                if this.judge(false, window, cx) {
                    cx.notify();
                }
            })
            .ok();
        });
        self.revealing.wake = Some((due, task));
    }

    fn press_holds(&mut self, at: [f32; 2], window: &Window) {
        let covered = self
            .revealing
            .over
            .get()
            .is_some_and(|over| !over.is_hovered(window));

        let ids = reveal::hiding(&self.config.canvas.items)
            .into_iter()
            .map(|(id, _)| id)
            .filter(|id| self.revealing.held.is_up(id))
            // A press in something floating over the canvas can't be placed, so it keeps them all.
            .filter(|id| covered || self.shape(id).is_some_and(|shape| shape.holds(at)))
            .collect();
        self.revealing.held.press(ids);
    }

    /// Hears the pointer in the capture phase, since the panels on a grid stop the bubble.
    pub(super) fn reveal_layer(&self, cx: &mut Context<Self>) -> AnyElement {
        let me = cx.entity().downgrade();
        let over = self.revealing.over.clone();
        let last_was_key = self.revealing.last_was_key.clone();

        let layer = canvas(
            move |bounds, window, _| {
                let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
                over.set(Some(hitbox.id));
            },
            move |bounds, _, window, _| {
                let moving = me.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if !phase.capture() {
                        return;
                    }

                    let inside = bounds.contains(&event.position);
                    let at = inside.then(|| local_point(event.position, bounds.origin));
                    let held = event.pressed_button.is_some();
                    moving
                        .update(cx, |this, cx| {
                            // A release outside the window never arrives.
                            if !held {
                                this.revealing.held.release();
                            }
                            let moved = this.revealing.held.point(at);
                            if this.judge(moved, window, cx) {
                                cx.notify();
                            }
                        })
                        .ok();
                });

                let down = me.clone();
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if !phase.capture() {
                        return;
                    }

                    last_was_key.set(false);
                    let at = local_point(event.position, bounds.origin);
                    down.update(cx, |this, _| this.press_holds(at, window)).ok();
                });

                let up = me.clone();
                window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                    if !phase.capture() {
                        return;
                    }

                    up.update(cx, |this, cx| {
                        if this.revealing.held.release() && this.judge(false, window, cx) {
                            cx.notify();
                        }
                    })
                    .ok();
                });

                window.on_mouse_event(move |_: &MouseExitEvent, phase, window, cx| {
                    if !phase.capture() {
                        return;
                    }

                    me.update(cx, |this, cx| {
                        this.revealing.held.point(None);
                        if this.judge(false, window, cx) {
                            cx.notify();
                        }
                    })
                    .ok();
                });
            },
        );
        pinned(layer).into_any_element()
    }
}
