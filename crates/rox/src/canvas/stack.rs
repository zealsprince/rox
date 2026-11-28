//! A stacking group's children on a live canvas: how much room each takes
//! this frame. The layout itself is rox-canvas's (`rox_canvas::stack`).
//!
//! Off design mode a child whose case hides it gives its room up over the
//! same ease its fade takes, so its neighbours glide closed as it fades and
//! open again as it comes back. In design mode every child that's switched
//! on keeps its room, hidden case or not, which is the layout the editor's
//! arithmetic measures against. A group that hugs its children follows the
//! same room, so it shrinks and grows over the same fades.

use std::borrow::Cow;
use std::time::Instant;

use rox_canvas::{CanvasItem, Content, Frame, Length, child_frames, stack};

use crate::canvas::fades::Fades;
use crate::canvas::states::{self, Applied, Cases};

/// How much room `child` takes this frame.
fn room(
    child: &CanvasItem,
    cases: &Cases,
    design: bool,
    still: bool,
    rooms: &mut Fades,
    now: Instant,
) -> f32 {
    if !child.visible {
        return 0.;
    }
    if design {
        return 1.;
    }

    // A fade of its own, with nothing but showing or not in it, so its
    // weight is the share of room it has.
    let room = Applied {
        visible: states::resolve(child, cases, None).visible,
        ..Applied::default()
    };
    rooms
        .step(&child.id, &room, states::ease_length(child, still), now)
        .opacity
}

/// Where this frame lays out the children of `group`, one frame each.
/// `children` are as their cases place them, which leaves out what a group
/// among them holds; `held` are the same children as saved, for the room a
/// hugging one takes.
#[allow(clippy::too_many_arguments)]
pub(crate) fn frames(
    group: &CanvasItem,
    frame: &Frame,
    children: &[CanvasItem],
    held: &[CanvasItem],
    cases: &Cases,
    design: bool,
    still: bool,
    rooms: &mut Fades,
    now: Instant,
) -> Vec<Frame> {
    if group.stack.is_none() {
        return vec![*frame; children.len()];
    }

    let mut presence = |child: &CanvasItem| room(child, cases, design, still, rooms, now);
    let children = hugging(group, frame, children, held, &mut presence);

    child_frames(group, frame, &children, presence)
}

/// The frame a hugging group is placed in when its parent doesn't stack it,
/// sized from what `held` holds this frame. Anything else keeps `parent`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn placed_in(
    item: &CanvasItem,
    held: &[CanvasItem],
    parent: &Frame,
    cases: &Cases,
    design: bool,
    still: bool,
    rooms: &mut Fades,
    now: Instant,
) -> Frame {
    let Some(stack) = &item.stack else {
        return *parent;
    };

    let mut presence = |child: &CanvasItem| room(child, cases, design, still, rooms, now);
    stack::hug_frame(stack, &item.place, held, parent, &mut presence)
}

/// `children` with each hugging group's hugged sides written in as units,
/// measured over what its saved copy in `held` holds, and its hug taken
/// off, since a placed copy holds nothing to measure.
fn hugging<'a>(
    group: &CanvasItem,
    frame: &Frame,
    children: &'a [CanvasItem],
    held: &[CanvasItem],
    presence: &mut dyn FnMut(&CanvasItem) -> f32,
) -> Cow<'a, [CanvasItem]> {
    let hugs = |child: &CanvasItem| {
        child
            .stack
            .is_some_and(|stack| stack.hug != stack::StackHug::None)
    };
    if !children.iter().any(hugs) {
        return Cow::Borrowed(children);
    }

    let Some(stack) = &group.stack else {
        return Cow::Borrowed(children);
    };
    let inner = stack.inner(frame.size);

    let mut out = children.to_vec();
    for (child, saved) in out.iter_mut().zip(held) {
        let (Some(own), Content::Group { items }) = (child.stack, &saved.content) else {
            continue;
        };
        if own.hug == stack::StackHug::None {
            continue;
        }

        let measure = [0, 1].map(|axis| if stack.hugs(axis) { 0. } else { inner[axis] });
        let size = stack::hugged_with(
            &own,
            &child.place,
            items,
            child.place.size_in(measure),
            presence,
        );
        for (axis, units) in size.into_iter().enumerate() {
            if own.hugs(axis) {
                child.place.size[axis] = Length::Units(units);
            }
        }
        child.stack = Some(stack::Stack {
            hug: stack::StackHug::None,
            ..own
        });
    }

    Cow::Owned(out)
}
