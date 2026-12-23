use std::time::Instant;

use gpui::{
    AnyElement, Context, CursorStyle, HitboxBehavior, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, NavigationDirection, ScrollDelta, ScrollWheelEvent, Window, canvas, prelude::*,
};
use rox_canvas::{CanvasItem, CanvasState, Content, inside, unit_point};

use super::{CanvasPanel, Shape, ShapeKind, local_point, pinned};
use crate::canvas;
use crate::canvas::states;
use crate::canvas::target::Pointer;
use crate::canvas::text;
use crate::hold::Hold;
use crate::keymap;

// ── Commands ──

#[derive(Debug, PartialEq)]
pub(crate) enum Hit {
    Grid,
    Command { id: String, action: String },
    Target { id: String, at: [f32; 2] },
    Nothing,
}

pub(crate) fn hit(shapes: &[Shape], canvas: &CanvasState, point: [f32; 2]) -> Hit {
    let front = shapes
        .iter()
        .rev()
        .filter(|shape| shape.kind != ShapeKind::Group && !shape.hidden)
        .filter(|shape| canvas.find(&shape.id).is_some_and(|item| item.visible))
        .find(|shape| {
            inside(&shape.corners, point)
                && shape
                    .pictures
                    .as_ref()
                    .is_none_or(|pictures| pictures.iter().any(|p| p.hits(point)))
        });
    let Some(front) = front else {
        return Hit::Nothing;
    };

    if front.kind == ShapeKind::Grid {
        return Hit::Grid;
    }

    let commanded = front
        .chain()
        .iter()
        .rev()
        .filter_map(|id| canvas.find(id))
        .find(|item| commands(item));
    if let Some(item) = commanded {
        return Hit::Command {
            id: item.id.clone(),
            action: item.action.clone(),
        };
    }

    let target = canvas
        .find(&front.id)
        .is_some_and(|item| matches!(item.content, Content::Target { .. }));
    match unit_point(&front.corners, point) {
        Some([x, y]) if target => Hit::Target {
            id: front.id.clone(),
            at: [x.clamp(0., 1.), y.clamp(0., 1.)],
        },
        _ => Hit::Nothing,
    }
}

pub(crate) fn button_name(button: MouseButton) -> &'static str {
    match button {
        MouseButton::Left => "left",
        MouseButton::Right => "right",
        MouseButton::Middle => "middle",
        MouseButton::Navigate(NavigationDirection::Back) => "back",
        MouseButton::Navigate(NavigationDirection::Forward) => "forward",
    }
}

pub(crate) fn scroll_lines(delta: ScrollDelta) -> [f32; 2] {
    match delta {
        ScrollDelta::Lines(lines) => [lines.x, lines.y],
        ScrollDelta::Pixels(pixels) => [f32::from(pixels.x) / 20., f32::from(pixels.y) / 20.],
    }
}

pub(crate) fn commands(item: &CanvasItem) -> bool {
    keymap::dispatches(&item.action) && !matches!(item.content, Content::Grid { .. })
}

pub(super) fn has_commands(canvas: &CanvasState) -> bool {
    let mut found = false;
    canvas.walk(&mut |item, _| found |= commands(item));
    found
}

impl CanvasPanel {
    pub(super) fn click_layer(&self, cx: &mut Context<Self>) -> AnyElement {
        let me = cx.entity().downgrade();
        let me_id = cx.entity_id();
        let pointing = self.pointing.clone();

        let clicks = canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, cx| {
                me.update(cx, |this, _| {
                    if let Some(hold) = &this.held {
                        hold.drawn();
                    }
                })
                .ok();

                if pointing.get() {
                    window.set_cursor_style(CursorStyle::PointingHand, &hitbox);
                }

                let (hover, moving) = (hitbox.clone(), me.clone());
                let pointing = pointing.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if !phase.bubble() {
                        return;
                    }

                    let local = local_point(event.position, bounds.origin);
                    let hovered = hover.is_hovered(window);
                    let (over, looked) = moving
                        .update(cx, |this, _| {
                            let hit = this.hit_over(hovered, local);
                            if !this.on_pressed(&hit) {
                                this.held = None;
                            }
                            this.point_at(&hit, Pointer::Move);
                            (matches!(hit, Hit::Command { .. }), this.look_at(&hit))
                        })
                        .unwrap_or((false, false));
                    if over != pointing.get() || looked {
                        pointing.set(over);
                        cx.notify(me_id);
                    }
                });

                let (hover, down) = (hitbox.clone(), me.clone());
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if !phase.bubble() || !hover.is_hovered(window) {
                        return;
                    }

                    let local = local_point(event.position, bounds.origin);
                    let button = event.button;
                    down.update(cx, |this, cx| {
                        let hit = this.hit_at(local);
                        this.point_at(&hit, |at| Pointer::Down(at, button_name(button)));
                        if button != MouseButton::Left {
                            return;
                        }

                        this.pressed = match &hit {
                            Hit::Command { id, action } => {
                                cx.stop_propagation();

                                // One that repeats runs from the press, not the release.
                                if keymap::repeats(action) {
                                    this.run_command(action, window, cx);
                                    this.held = Hold::start(action, me_id, window, cx);
                                }
                                Some(id.clone())
                            }
                            _ => None,
                        };
                        if this.look_at(&hit) {
                            cx.notify();
                        }
                    })
                    .ok();
                });

                let (hover, wheel) = (hitbox.clone(), me.clone());
                window.on_mouse_event(move |event: &ScrollWheelEvent, phase, window, cx| {
                    if !phase.bubble() || !hover.is_hovered(window) {
                        return;
                    }

                    let local = local_point(event.position, bounds.origin);
                    let lines = scroll_lines(event.delta);
                    wheel
                        .update(cx, |this, _| {
                            let hit = this.hit_at(local);
                            this.point_at(&hit, |at| Pointer::Scroll(at, lines));
                        })
                        .ok();
                });

                let gone = me.clone();
                window.on_mouse_event(move |_: &gpui::MouseExitEvent, phase, _, cx| {
                    if !phase.bubble() {
                        return;
                    }

                    gone.update(cx, |this, cx| {
                        this.held = None;
                        this.point_at(&Hit::Nothing, Pointer::Move);
                        if this.looks.clear(Instant::now()) {
                            cx.notify();
                        }
                    })
                    .ok();
                });

                let up = me.clone();
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    // Before anything can stop the event short of the bubble below.
                    if phase.capture() && event.button == MouseButton::Left {
                        up.update(cx, |this, _| this.held = None).ok();
                    }

                    if !phase.bubble() {
                        return;
                    }

                    let local = local_point(event.position, bounds.origin);
                    let over = hitbox.is_hovered(window);
                    let button = event.button;
                    up.update(cx, |this, cx| {
                        let hit = this.hit_over(over, local);
                        this.point_at(&hit, |at| Pointer::Up(at, button_name(button)));
                        if button != MouseButton::Left {
                            return;
                        }

                        let pressed = this.pressed.take();
                        if this.look_at(&hit) {
                            cx.notify();
                        }
                        if !over {
                            return;
                        }

                        // The id may be a stranger's: it only ever indexes the fixed command list.
                        if let Hit::Command { id, action } = this.hit_at(local)
                            && pressed.as_deref() == Some(id.as_str())
                            && !keymap::repeats(&action)
                        {
                            cx.stop_propagation();
                            this.run_command(&action, window, cx);
                        }
                    })
                    .ok();
                });
            },
        );
        pinned(clicks).into_any_element()
    }

    fn run_command(&mut self, action: &str, window: &mut Window, cx: &mut Context<Self>) {
        keymap::dispatch(action, window, cx);

        if states::follows(&self.config.canvas) {
            cx.defer_in(window, |this, window, cx| this.recheck_states(window, cx));
        }
    }

    fn on_pressed(&self, hit: &Hit) -> bool {
        matches!(hit, Hit::Command { id, .. } if self.pressed.as_ref() == Some(id))
    }

    pub(super) fn hit_at(&self, local: [f32; 2]) -> Hit {
        hit(&self.shapes, &self.config.canvas, local)
    }

    fn hit_over(&self, hovered: bool, local: [f32; 2]) -> Hit {
        if hovered {
            self.hit_at(local)
        } else {
            Hit::Nothing
        }
    }

    fn point_at(&mut self, hit: &Hit, pointer: impl FnOnce([f32; 2]) -> Pointer) {
        let over = match hit {
            Hit::Target { id, at } => Some((id.as_str(), *at)),
            _ => None,
        };

        if self.hovered.as_deref() != over.map(|(id, _)| id) {
            if let Some(left) = self.hovered.take() {
                self.targets.point(&left, Pointer::Leave);
            }
            self.hovered = over.map(|(id, _)| id.to_string());
        }

        if let Some((id, at)) = over {
            self.targets.point(id, pointer(at));
        }
    }

    fn look_at(&mut self, hit: &Hit) -> bool {
        let over = match hit {
            Hit::Command { id, .. } => Some(id.as_str()),
            _ => None,
        };
        let over = over.filter(|id| self.config.canvas.find(id).is_some_and(canvas::looks::worn));

        self.looks
            .point(over, self.pressed.as_deref(), Instant::now())
    }

    pub(crate) fn text_error(&self, id: &str) -> Option<String> {
        text::line_of(&self.config.canvas.items, &self.bodies, id)
            .and_then(text::Line::error)
            .map(str::to_string)
    }
}
