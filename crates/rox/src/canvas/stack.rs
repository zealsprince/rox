use std::borrow::Cow;
use std::time::Instant;

use rox_canvas::{CanvasItem, Content, Frame, Length, child_frames, stack};

use crate::canvas::fades::Fades;
use crate::canvas::states::{self, Applied, Cases};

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

    let room = Applied {
        visible: states::resolve(child, cases, None).visible,
        ..Applied::default()
    };
    rooms
        .step(&child.id, &room, states::ease_length(child, still), now)
        .opacity
}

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
