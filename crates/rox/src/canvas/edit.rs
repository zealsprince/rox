use std::time::{Duration, Instant};

use rox_canvas::{
    Anchor, Camera, CanvasItem, CanvasState, Content, Frame, Length, Live, MAX_DEPTH, Mat4, Place,
    Position, Stack, Viewport, child_frame, child_frames, paint_order, project, stack,
    unproject_delta,
};

pub(crate) const SNAP_REACH: f32 = 6.;

pub(crate) const TURN_SNAP: f32 = 15.;

pub(crate) const DEPTH_STEP: f32 = 10.;

pub(crate) const CASCADE_STEP: f32 = 24.;

const MAX_UNDOS: usize = 200;

const MERGE_WINDOW: Duration = Duration::from_millis(800);

pub(crate) fn is_flat(content: &Content) -> bool {
    matches!(content, Content::Grid { .. })
}

// ── Undo ──

#[derive(Clone)]
struct Step<T> {
    before: T,
    after: T,
    key: Option<String>,
    at: Instant,
}

pub(crate) struct History<T = CanvasState> {
    undos: Vec<Step<T>>,
    redos: Vec<Step<T>>,
}

impl<T> Default for History<T> {
    fn default() -> Self {
        Self {
            undos: Vec::new(),
            redos: Vec::new(),
        }
    }
}

impl<T: Clone + PartialEq> History<T> {
    pub(crate) fn record(&mut self, before: T, after: T, key: Option<&str>, now: Instant) {
        if before == after {
            return;
        }

        self.redos.clear();

        if let (Some(key), Some(last)) = (key, self.undos.last_mut())
            && last.key.as_deref() == Some(key)
            && now.saturating_duration_since(last.at) < MERGE_WINDOW
        {
            last.after = after;
            last.at = now;
            return;
        }

        if self.undos.len() >= MAX_UNDOS {
            self.undos.remove(0);
        }

        self.undos.push(Step {
            before,
            after,
            key: key.map(str::to_owned),
            at: now,
        });
    }

    pub(crate) fn undo(&mut self) -> Option<T> {
        let step = self.undos.pop()?;
        let before = step.before.clone();
        self.redos.push(step);
        Some(before)
    }

    pub(crate) fn redo(&mut self) -> Option<T> {
        let step = self.redos.pop()?;
        let after = step.after.clone();
        self.undos.push(step);
        Some(after)
    }

    pub(crate) fn can_undo(&self) -> bool {
        !self.undos.is_empty()
    }

    pub(crate) fn can_redo(&self) -> bool {
        !self.redos.is_empty()
    }
}

// ── The tree ──

pub(crate) fn path_to(items: &[CanvasItem], id: &str) -> Option<Vec<String>> {
    for item in items {
        if item.id == id {
            return Some(vec![item.id.clone()]);
        }

        if let Content::Group { items } = &item.content
            && let Some(mut path) = path_to(items, id)
        {
            path.insert(0, item.id.clone());
            return Some(path);
        }
    }

    None
}

fn siblings_mut<'a>(
    items: &'a mut Vec<CanvasItem>,
    id: &str,
) -> Option<(&'a mut Vec<CanvasItem>, usize)> {
    if let Some(ix) = items.iter().position(|item| item.id == id) {
        return Some((items, ix));
    }

    for item in items.iter_mut() {
        if let Content::Group { items } = &mut item.content
            && let Some(found) = siblings_mut(items, id)
        {
            return Some(found);
        }
    }

    None
}

pub(crate) fn siblings<'a>(items: &'a [CanvasItem], id: &str) -> Option<&'a [CanvasItem]> {
    if items.iter().any(|item| item.id == id) {
        return Some(items);
    }

    items.iter().find_map(|item| match &item.content {
        Content::Group { items } => siblings(items, id),
        _ => None,
    })
}

pub(crate) fn parent_frame(canvas: &CanvasState, id: &str, viewport: Viewport) -> Option<Frame> {
    let (frames, ix) = sibling_frames(canvas, id, viewport)?;
    frames.get(ix).copied()
}

pub(crate) fn sibling_frames(
    canvas: &CanvasState,
    id: &str,
    viewport: Viewport,
) -> Option<(Vec<Frame>, usize)> {
    let path = path_to(&canvas.items, id)?;
    let mut items = canvas.items.as_slice();
    let mut frames = vec![Frame::stage(&canvas.stage, viewport); items.len()];

    for (step, step_id) in path.iter().enumerate() {
        let ix = items.iter().position(|item| &item.id == step_id)?;
        if step + 1 == path.len() {
            return Some((frames, ix));
        }

        let group = &items[ix];
        let Content::Group { items: children } = &group.content else {
            return None;
        };
        let frame = child_frame(group, &frames[ix], &Live::default());
        frames = child_frames(group, &frame, children, stack::shown);
        items = children;
    }

    None
}

pub(crate) fn stack_of(canvas: &CanvasState, id: &str) -> Option<Stack> {
    let mut path = path_to(&canvas.items, id)?;
    path.pop();
    canvas.find(path.last()?)?.stack
}

pub(crate) fn group_frame(canvas: &CanvasState, id: &str, viewport: Viewport) -> Option<Frame> {
    let parent = parent_frame(canvas, id, viewport)?;
    let group = canvas.find(id)?;
    matches!(group.content, Content::Group { .. })
        .then(|| child_frame(group, &parent, &Live::default()))
}

pub(crate) fn remove(canvas: &mut CanvasState, id: &str) -> Option<CanvasItem> {
    let (list, ix) = siblings_mut(&mut canvas.items, id)?;
    Some(list.remove(ix))
}

pub(crate) fn fits(canvas: &CanvasState, levels_left: usize) -> bool {
    canvas.cost().depth <= levels_left
}

// ── Moving ──

pub(crate) fn moved(
    item: &CanvasItem,
    parent: &Frame,
    camera: &Camera,
    viewport: Viewport,
    start: Position,
    screen_delta: [f32; 2],
    flat: bool,
) -> Position {
    let mut at_start = item.clone();
    at_start.place.position = start;

    let [du, dv] = unproject_delta(&at_start, parent, camera, viewport, flat, screen_delta);

    start.shifted([du, dv], parent.size)
}

pub(crate) fn snap(moving: [f32; 4], xs: &[f32], ys: &[f32], reach: f32) -> [f32; 2] {
    let pull = |own: [f32; 3], lines: &[f32]| {
        let mut best: Option<f32> = None;

        for line in lines {
            for edge in own {
                let d = line - edge;
                if d.abs() <= reach && best.is_none_or(|b| d.abs() < b.abs()) {
                    best = Some(d);
                }
            }
        }

        best.unwrap_or(0.)
    };

    let [left, top, right, bottom] = moving;
    [
        pull([left, (left + right) / 2., right], xs),
        pull([top, (top + bottom) / 2., bottom], ys),
    ]
}

// ── Resizing ──

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Edges {
    pub left: bool,
    pub top: bool,
    pub right: bool,
    pub bottom: bool,
}

impl Edges {
    pub(crate) const ALL: [Edges; 8] = [
        Edges::of(true, true, false, false),
        Edges::of(false, true, true, false),
        Edges::of(false, false, true, true),
        Edges::of(true, false, false, true),
        Edges::of(false, true, false, false),
        Edges::of(false, false, true, false),
        Edges::of(false, false, false, true),
        Edges::of(true, false, false, false),
    ];

    const fn of(left: bool, top: bool, right: bool, bottom: bool) -> Edges {
        Edges {
            left,
            top,
            right,
            bottom,
        }
    }
}

/// What a resize holds beside the edges it drags.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Hold {
    /// Width over height stays as it was.
    pub ratio: bool,
    /// The opposite side moves by the same amount, so the middle stays put.
    pub middle: bool,
}

impl Hold {
    /// Shift flips the item's link for the one drag. A locked shape holds its ratio whatever
    /// the link says, since its box can't take another one.
    pub(crate) fn of(place: &Place, shift: bool, alt: bool) -> Hold {
        Hold {
            ratio: place.aspect().is_some() || place.linked != shift,
            middle: alt,
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn resized(
    item: &CanvasItem,
    parent: &Frame,
    camera: &Camera,
    viewport: Viewport,
    start: [f32; 4],
    edges: Edges,
    delta: [f32; 2],
    floor: [f32; 2],
    hold: Hold,
    flat: bool,
) -> Place {
    if hold.ratio
        && let Some((next, target)) = ratio_box(item, parent, start, edges, delta, floor, hold)
    {
        if parent.cell.is_some() {
            return next.place;
        }
        return centred(next, parent, camera, viewport, flat, target);
    }

    let [mut left, mut top, mut right, mut bottom] = start;
    if hold.middle {
        let middle = [(left + right) / 2., (top + bottom) / 2.];
        if edges.left || edges.right {
            let by = if edges.left { -delta[0] } else { delta[0] };
            let half = ((right - left) / 2. + by).max(floor[0] / 2.);
            (left, right) = (middle[0] - half, middle[0] + half);
        }
        if edges.top || edges.bottom {
            let by = if edges.top { -delta[1] } else { delta[1] };
            let half = ((bottom - top) / 2. + by).max(floor[1] / 2.);
            (top, bottom) = (middle[1] - half, middle[1] + half);
        }
    } else {
        if edges.left {
            left = (left + delta[0]).min(right - floor[0]);
        }
        if edges.right {
            right = (right + delta[0]).max(left + floor[0]);
        }
        if edges.top {
            top = (top + delta[1]).min(bottom - floor[1]);
        }
        if edges.bottom {
            bottom = (bottom + delta[1]).max(top + floor[1]);
        }
    }

    let k = if parent.k > 0. { parent.k } else { 1. };
    held_to_limits(
        &item.place,
        0,
        [edges.left, edges.right],
        [&mut left, &mut right],
        hold.middle,
        k,
    );
    held_to_limits(
        &item.place,
        1,
        [edges.top, edges.bottom],
        [&mut top, &mut bottom],
        hold.middle,
        k,
    );
    let units = [(right - left) / k, (bottom - top) / k];

    let dragged = [edges.left || edges.right, edges.top || edges.bottom];
    let mut next = item.clone();
    for axis in 0..2 {
        if dragged[axis] {
            next.place.size[axis] =
                resized_length(item.place.size[axis], units[axis], parent.size[axis]);
        }
    }

    if parent.cell.is_some() {
        return next.place;
    }

    let target = [(left + right) / 2., (top + bottom) / 2.];
    centred(next, parent, camera, viewport, flat, target)
}

fn resized_length(length: Length, units: f32, parent_axis: f32) -> Length {
    match length {
        Length::Stage(_) if parent_axis > 0. => Length::Stage(units / parent_axis),
        Length::Mixed { .. } => length.with_units(units, parent_axis),
        Length::Stage(_) | Length::Units(_) => Length::Units(units),
    }
}

fn ratio_box(
    item: &CanvasItem,
    parent: &Frame,
    start: [f32; 4],
    edges: Edges,
    delta: [f32; 2],
    floor: [f32; 2],
    hold: Hold,
) -> Option<(CanvasItem, [f32; 2])> {
    let [left, top, right, bottom] = start;
    let (w0, h0) = (right - left, bottom - top);
    if !(w0 > 0. && h0 > 0.) {
        return None;
    }

    let horizontal = edges.left || edges.right;
    let vertical = edges.top || edges.bottom;
    let sides = if hold.middle { 2. } else { 1. };
    let grow = |near: bool, far: bool, by: f32| match (near, far) {
        (true, _) => -by * sides,
        (_, true) => by * sides,
        _ => 0.,
    };
    let w1 = w0 + grow(edges.left, edges.right, delta[0]);
    let h1 = h0 + grow(edges.top, edges.bottom, delta[1]);

    let mut factor = match (horizontal, vertical) {
        (true, true) => (w1 * w0 + h1 * h0) / (w0 * w0 + h0 * h0),
        (true, false) => w1 / w0,
        (false, true) => h1 / h0,
        (false, false) => return None,
    };

    let space = item.place.space_in(parent.size);
    let (mut most, mut least) = (f32::INFINITY, 0f32);
    for axis in 0..2 {
        if space[axis] <= 0. {
            continue;
        }
        if let Some(max) = item.place.max_size[axis] {
            most = most.min(max / space[axis]);
        }
        if let Some(min) = item.place.min_size[axis] {
            least = least.max(min / space[axis]);
        }
    }
    let floored = (floor[0] / w0).max(floor[1] / h0);
    factor = factor.min(most).max(least).max(floored);
    if !factor.is_finite() || factor <= 0. {
        return None;
    }

    let (w, h) = (w0 * factor, h0 * factor);
    let (cx, cy) = ((left + right) / 2., (top + bottom) / 2.);
    if hold.middle {
        let mut next = item.clone();
        next.place.size = scaled_sizes(item, parent, factor);
        return Some((next, [cx, cy]));
    }

    let x = if edges.left {
        right - w / 2.
    } else if edges.right {
        left + w / 2.
    } else {
        cx
    };
    let y = if edges.top {
        bottom - h / 2.
    } else if edges.bottom {
        top + h / 2.
    } else {
        cy
    };

    let mut next = item.clone();
    next.place.size = scaled_sizes(item, parent, factor);
    Some((next, [x, y]))
}

fn scaled_sizes(item: &CanvasItem, parent: &Frame, factor: f32) -> [Length; 2] {
    let space = item.place.space_in(parent.size);
    [0, 1].map(|axis| {
        resized_length(
            item.place.size[axis],
            space[axis] * factor,
            parent.size[axis],
        )
    })
}

fn centred(
    mut next: CanvasItem,
    parent: &Frame,
    camera: &Camera,
    viewport: Viewport,
    flat: bool,
    target: [f32; 2],
) -> Place {
    if let Some(projected) = project(
        &next,
        parent,
        camera,
        viewport,
        None,
        flat,
        &Live::default(),
    ) {
        let (origin, extent) = super::bbox(&projected.corners);
        let landed = [origin[0] + extent[0] / 2., origin[1] + extent[1] / 2.];
        let shift = [target[0] - landed[0], target[1] - landed[1]];

        let [du, dv] = unproject_delta(&next, parent, camera, viewport, flat, shift);
        next.place.position = next.place.position.shifted([du, dv], parent.size);
    }

    next.place
}

fn held_to_limits(
    place: &Place,
    axis: usize,
    dragged: [bool; 2],
    ends: [&mut f32; 2],
    middle: bool,
    k: f32,
) {
    let limited = place.min_size[axis].is_some() || place.max_size[axis].is_some();
    if !limited || !(dragged[0] || dragged[1]) {
        return;
    }

    let [near, far] = ends;
    let span = place.limited(axis, (*far - *near) / k) * k;
    if middle {
        let at = (*near + *far) / 2.;
        (*near, *far) = (at - span / 2., at + span / 2.);
    } else if dragged[0] {
        *near = *far - span;
    } else {
        *far = *near + span;
    }
}

pub(crate) fn with_anchor(item: &CanvasItem, parent: &Frame, anchor: Anchor) -> Place {
    let size = rox_canvas::box_size(item, parent);
    let from = item.place.anchor.fraction();
    let to = anchor.fraction();

    let mut place = item.place;
    place.anchor = anchor;
    if parent.cell.is_some() {
        return place;
    }

    for axis in 0..2 {
        let by = (from[axis] - to[axis]) * (parent.size[axis] - size[axis]);
        place.position.xy[axis] = place.position.xy[axis].shifted(by, parent.size[axis]);
    }

    place
}

/// Where each of the nine anchors sits on a drawn box, its corners clockwise from top left.
pub(crate) fn anchor_spots(corners: &[[f32; 2]; 4]) -> Vec<(Anchor, [f32; 2])> {
    Anchor::ALL
        .iter()
        .filter_map(|&anchor| {
            rox_canvas::quad_point(corners, anchor.fraction()).map(|spot| (anchor, spot))
        })
        .collect()
}

pub(crate) fn nearest_anchor(corners: &[[f32; 2]; 4], at: [f32; 2]) -> Option<Anchor> {
    let reach = |p: [f32; 2]| (p[0] - at[0]).hypot(p[1] - at[1]);

    anchor_spots(corners)
        .into_iter()
        .min_by(|a, b| reach(a.1).total_cmp(&reach(b.1)))
        .map(|(anchor, _)| anchor)
}

pub(crate) fn with_pivot(item: &CanvasItem, parent: &Frame, pivot: [f32; 2]) -> Place {
    let size = rox_canvas::box_size(item, parent);
    item.place.with_pivot(pivot, size, parent.size)
}

/// The pivot under the pointer, held to the item's own box. `snap` takes the nearest of the
/// nine spots instead.
pub(crate) fn pivot_at(corners: &[[f32; 2]; 4], at: [f32; 2], snap: bool) -> Option<[f32; 2]> {
    if snap {
        return nearest_anchor(corners, at).map(Anchor::fraction);
    }

    let unit = rox_canvas::unit_point(corners, at)?;
    Some(unit.map(|f| f.clamp(0., 1.)))
}

// ── Turning ──

pub(crate) fn ring_turn(center: [f32; 2], from: [f32; 2], to: [f32; 2]) -> f32 {
    let angle = |p: [f32; 2]| (p[1] - center[1]).atan2(p[0] - center[0]);
    let swept = (angle(to) - angle(from)).to_degrees();

    (swept + 180.).rem_euclid(360.) - 180.
}

pub(crate) fn grip_turn(travel: f32, radius: f32) -> f32 {
    if radius <= 0. {
        return 0.;
    }

    (travel / radius).to_degrees()
}

pub(crate) fn snapped(angle: f32, shift: bool) -> f32 {
    if shift {
        (angle / TURN_SNAP).round() * TURN_SNAP
    } else {
        angle
    }
}

// ── Depth ──

pub(crate) fn end_depth(depths: &[f32], index: usize, front: bool) -> Option<f32> {
    let order = paint_order(depths);
    let at = order.iter().position(|&ix| ix == index)?;
    let last = order.len().checked_sub(1)?;

    match front {
        true if at == last => None,
        false if at == 0 => None,
        true => Some(depths[order[last]] + DEPTH_STEP),
        false => Some(depths[order[0]] - DEPTH_STEP),
    }
}

pub(crate) fn depths(siblings: &[CanvasItem], parent: &Frame) -> Vec<f32> {
    siblings.iter().map(|item| depth_of(item, parent)).collect()
}

fn depth_of(item: &CanvasItem, parent: &Frame) -> f32 {
    let frame = child_frame(item, parent, &Live::default());
    frame
        .transform
        .point([frame.size[0] / 2., frame.size[1] / 2., 0.])[2]
}

pub(crate) fn z_for_depth(item: &CanvasItem, parent: &Frame, current: f32, target: f32) -> f32 {
    let along = parent.transform.vector([0., 0., 1.])[2];
    if along.abs() <= f32::EPSILON {
        return item.place.position.z;
    }

    item.place.position.z + (target - current) / along
}

/// Every item with its level, frontmost first within each group, the way the canvas paints
/// them. Each sibling is weighed in its own frame, since a stack gives each one a cell.
pub(crate) fn layers(canvas: &CanvasState, viewport: Viewport) -> Vec<(&CanvasItem, usize)> {
    let mut out = Vec::new();
    let frames = vec![Frame::stage(&canvas.stage, viewport); canvas.items.len()];
    layers_into(&canvas.items, &frames, 0, &mut out);
    out
}

fn layers_into<'a>(
    items: &'a [CanvasItem],
    frames: &[Frame],
    level: usize,
    out: &mut Vec<(&'a CanvasItem, usize)>,
) {
    let depths: Vec<f32> = items
        .iter()
        .zip(frames)
        .map(|(item, frame)| depth_of(item, frame))
        .collect();

    for ix in paint_order(&depths).into_iter().rev() {
        let item = &items[ix];
        out.push((item, level));

        if let Content::Group { items: children } = &item.content {
            let frame = child_frame(item, &frames[ix], &Live::default());
            let frames = child_frames(item, &frame, children, stack::shown);
            layers_into(children, &frames, level + 1, out);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Front,
    Back,
}

/// Where the item at `index` goes to end up with `slot` of its siblings behind it: the depth
/// it takes and its index in the list once it's out of it. It keeps its depth when that
/// already fits, and a tie with its new neighbours is settled by the index alone.
pub(crate) fn layer_slot(depths: &[f32], index: usize, slot: usize) -> Option<(f32, usize)> {
    let order = paint_order(depths);
    let rest: Vec<usize> = order.iter().copied().filter(|&ix| ix != index).collect();
    if order.iter().position(|&ix| ix == index)? == slot || slot > rest.len() {
        return None;
    }

    let behind = slot.checked_sub(1).map(|k| depths[rest[k]]);
    let ahead = rest.get(slot).map(|&ix| depths[ix]);
    let current = depths[index];

    let fits = behind.is_none_or(|lo| lo <= current) && ahead.is_none_or(|hi| current <= hi);
    let depth = match (behind, ahead) {
        _ if fits => current,
        (Some(lo), Some(hi)) if hi > lo => (lo + hi) / 2.,
        (Some(lo), Some(_)) => lo,
        (Some(lo), None) => lo + DEPTH_STEP,
        (None, Some(hi)) => hi - DEPTH_STEP,
        (None, None) => current,
    };

    // Paint order sorts by depth and keeps list order on a tie, so the item sits in the list
    // right after the last tied sibling meant to be behind it, or before the first one ahead.
    let shifted = |ix: usize| if ix > index { ix - 1 } else { ix };
    let tied = |ix: &&usize| depths[**ix] == depth;
    let last_behind = rest[..slot]
        .iter()
        .filter(tied)
        .map(|&ix| shifted(ix))
        .max();
    let first_ahead = rest[slot..]
        .iter()
        .filter(tied)
        .map(|&ix| shifted(ix))
        .min();
    let to = match (last_behind, first_ahead) {
        (Some(ix), _) => ix + 1,
        (None, Some(ix)) => ix,
        (None, None) => index,
    };

    Some((depth, to))
}

/// Moves `id` to just in front of or behind `target`, into `target`'s group first when it
/// lives in another one.
pub(crate) fn layer_beside(
    canvas: &mut CanvasState,
    id: &str,
    target: &str,
    side: Side,
    viewport: Viewport,
    levels_left: usize,
) -> bool {
    if id == target {
        return false;
    }
    let (Some(own), Some(beside)) = (path_to(&canvas.items, id), path_to(&canvas.items, target))
    else {
        return false;
    };
    if beside.iter().any(|step| step == id) {
        return false;
    }

    let before = canvas.clone();
    let parent = |path: &[String]| path.len().checked_sub(2).map(|ix| path[ix].clone());
    let into = parent(&beside);
    let moved = parent(&own) != into;
    if moved && !move_into(canvas, id, into.as_deref(), viewport, levels_left) {
        return false;
    }

    let Some((wanted, depth, to, z)) = layer_plan(canvas, id, target, side, viewport) else {
        return moved;
    };
    let Some((list, index)) = siblings_mut(&mut canvas.items, id) else {
        *canvas = before;
        return false;
    };

    let mut item = list.remove(index);
    if let Some(z) = z {
        item.place.position.z = z;
    }
    list.insert(to, item);

    // A tie only holds when the new depth lands exactly, and a parent turned edge-on can't
    // move it at all. Either way the canvas goes back to how it was rather than half moved.
    let landed = weigh(canvas, id, viewport).map(|weighed| weighed.back_to_front());
    if landed.as_ref() != Some(&wanted) {
        log::debug!("canvas: {id} didn't land at depth {depth} beside {target}");
        *canvas = before;
        return false;
    }

    true
}

/// Moves `id` past the sibling beside it in the order the canvas paints, the same move a
/// drag in the Items list makes, so a tie moves one row and not to the front.
pub(crate) fn step_layer(
    canvas: &mut CanvasState,
    id: &str,
    forward: bool,
    viewport: Viewport,
    levels_left: usize,
) -> bool {
    let Some(order) = weigh(canvas, id, viewport).map(|weighed| weighed.back_to_front()) else {
        return false;
    };
    let Some(at) = order.iter().position(|other| other == id) else {
        return false;
    };

    let (passed, side) = match forward {
        true => (order.get(at + 1), Side::Front),
        false => (at.checked_sub(1).and_then(|ix| order.get(ix)), Side::Back),
    };
    let Some(passed) = passed.cloned() else {
        return false;
    };

    layer_beside(canvas, id, &passed, side, viewport, levels_left)
}

/// The sibling ids back to front once `id` sits beside `target`, the list index it moves to,
/// and the z it takes when its depth has to change. `None` when it's already there.
fn layer_plan(
    canvas: &CanvasState,
    id: &str,
    target: &str,
    side: Side,
    viewport: Viewport,
) -> Option<(Vec<String>, f32, usize, Option<f32>)> {
    let weighed = weigh(canvas, id, viewport)?;
    let mut wanted = weighed.back_to_front();
    wanted.retain(|other| other != id);

    let at = wanted.iter().position(|other| other == target)?;
    let slot = match side {
        Side::Front => at + 1,
        Side::Back => at,
    };
    wanted.insert(slot, id.to_string());

    let index = weighed.index;
    let (depth, to) = layer_slot(&weighed.depths, index, slot)?;
    let z = (depth != weighed.depths[index]).then(|| {
        let item = &weighed.siblings[index];
        z_for_depth(item, &weighed.frames[index], weighed.depths[index], depth)
    });

    Some((wanted, depth, to, z))
}

struct Weighed<'a> {
    siblings: &'a [CanvasItem],
    frames: Vec<Frame>,
    depths: Vec<f32>,
    index: usize,
}

impl Weighed<'_> {
    fn back_to_front(&self) -> Vec<String> {
        paint_order(&self.depths)
            .into_iter()
            .map(|ix| self.siblings[ix].id.clone())
            .collect()
    }
}

fn weigh<'a>(canvas: &'a CanvasState, id: &str, viewport: Viewport) -> Option<Weighed<'a>> {
    let (frames, index) = sibling_frames(canvas, id, viewport)?;
    let siblings = siblings(&canvas.items, id)?;
    let depths = siblings
        .iter()
        .zip(&frames)
        .map(|(item, frame)| depth_of(item, frame))
        .collect();

    Some(Weighed {
        siblings,
        frames,
        depths,
        index,
    })
}

// ── Placing ──

pub(crate) fn cascaded(siblings: &[CanvasItem], place: &Place, parent: [f32; 2]) -> Position {
    let taken = |spot: Position| {
        let [x, y, _] = spot.resolve(parent);
        siblings.iter().any(|item| {
            let [sx, sy, _] = item.place.offset_in(parent);
            item.place.anchor == place.anchor
                && item.place.size == place.size
                && (sx - x).abs() < 0.5
                && (sy - y).abs() < 0.5
        })
    };

    let mut spot = place.position;
    while taken(spot) {
        spot = spot.shifted([CASCADE_STEP; 2], parent);
    }

    spot
}

// ── Groups ──

pub(crate) fn group(
    canvas: &mut CanvasState,
    id: &str,
    viewport: Viewport,
    levels_left: usize,
) -> Option<String> {
    let group_id = canvas.fresh_id("group");
    let before = canvas.clone();
    let parent = parent_frame(canvas, id, viewport);

    let (list, ix) = siblings_mut(&mut canvas.items, id)?;
    let mut item = list.remove(ix);
    let place = std::mem::replace(
        &mut item.place,
        Place {
            anchor: Anchor::Center,
            size: [Length::Stage(1.), Length::Stage(1.)],
            ..Place::default()
        },
    );

    let wrapper = CanvasItem {
        id: group_id.clone(),
        place,
        ..CanvasItem::default()
    };

    if let Some(parent) = parent {
        let inner = child_frame(&wrapper, &parent.without_cell(), &Live::default());
        carry_cases(&mut item, place, &parent.without_cell(), &inner, false);
    }

    list.insert(
        ix,
        CanvasItem {
            content: Content::Group { items: vec![item] },
            ..wrapper
        },
    );

    if !fits(canvas, levels_left) {
        *canvas = before;
        return None;
    }

    Some(group_id)
}

pub(crate) fn group_many(
    canvas: &mut CanvasState,
    ids: &[String],
    viewport: Viewport,
    levels_left: usize,
) -> Option<String> {
    let first = ids.first()?;
    if ids.len() == 1 {
        return group(canvas, first, viewport, levels_left);
    }

    let (frames, _) = sibling_frames(canvas, first, viewport)?;
    let parent = frames.first()?.without_cell();
    let parent_stacks = frames.first()?.cell.is_some();
    let group_id = canvas.fresh_id("group");
    let before = canvas.clone();

    let (list, _) = siblings_mut(&mut canvas.items, first)?;
    let picked = |item: &CanvasItem| ids.contains(&item.id);
    if list.iter().filter(|item| picked(item)).count() != ids.len() {
        return None;
    }

    let (mut lo, mut hi) = ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]);
    let mut z = f32::NEG_INFINITY;
    for (item, frame) in list.iter().zip(&frames).filter(|(item, _)| picked(item)) {
        let b =
            super::align::drawn_box(&item.place, parent.size, frame.cell, is_flat(&item.content));
        lo = [lo[0].min(b[0]), lo[1].min(b[1])];
        hi = [hi[0].max(b[0] + b[2]), hi[1].max(b[1] + b[3])];
        z = z.max(item.place.position.z);
    }

    let mut wrapper = CanvasItem {
        id: group_id.clone(),
        place: Place {
            anchor: Anchor::TopLeft,
            position: Position::units([lo[0], lo[1], z]),
            size: [Length::Units(hi[0] - lo[0]), Length::Units(hi[1] - lo[1])],
            ..Place::default()
        },
        ..CanvasItem::default()
    };
    let inner = child_frame(&wrapper, &parent, &Live::default());

    let at = list.iter().position(picked)?;
    let placed: Vec<(CanvasItem, Frame)> = std::mem::take(list).into_iter().zip(frames).collect();
    let (children, kept): (Vec<_>, Vec<_>) = placed.into_iter().partition(|(item, _)| picked(item));
    let children = children
        .into_iter()
        .map(|(mut child, from)| {
            let was = child.place;
            child.place = reexpress(&child, &from, &inner);
            carry_cases(&mut child, was, &from, &inner, false);
            child
        })
        .collect();
    let mut kept: Vec<CanvasItem> = kept.into_iter().map(|(item, _)| item).collect();

    if parent_stacks {
        zero_offsets(&mut wrapper.place);
    }
    wrapper.content = Content::Group { items: children };
    kept.insert(at, wrapper);
    *list = kept;

    if !fits(canvas, levels_left) {
        *canvas = before;
        return None;
    }

    Some(group_id)
}

pub(crate) fn ungroup(canvas: &mut CanvasState, id: &str, viewport: Viewport) -> bool {
    let Some(parent) = parent_frame(canvas, id, viewport) else {
        return false;
    };
    let Some(inner) = group_frame(canvas, id, viewport) else {
        return false;
    };
    let froms = match canvas.find(id) {
        Some(
            group @ CanvasItem {
                content: Content::Group { items },
                ..
            },
        ) => child_frames(group, &inner, items, stack::shown),
        _ => return false,
    };

    let Some((list, ix)) = siblings_mut(&mut canvas.items, id) else {
        return false;
    };
    let group = list.remove(ix);
    let Content::Group { items } = group.content else {
        list.insert(ix, group);
        return false;
    };

    let into_stack = parent.cell.is_some();
    let lifted = items.into_iter().zip(froms).map(|(mut child, from)| {
        let was = child.place;
        child.place = reexpress(&child, &from, &parent.without_cell());
        carry_cases(&mut child, was, &from, &parent.without_cell(), into_stack);
        if into_stack {
            zero_offsets(&mut child.place);
        }
        child.opacity *= group.opacity;
        child.visible &= group.visible;
        child.locked |= group.locked;
        child
    });
    list.splice(ix..ix, lifted);

    true
}

pub(crate) fn move_into(
    canvas: &mut CanvasState,
    id: &str,
    into: Option<&str>,
    viewport: Viewport,
    levels_left: usize,
) -> bool {
    if let Some(into) = into {
        let inside_itself =
            path_to(&canvas.items, into).is_none_or(|path| path.iter().any(|step| step == id));
        if inside_itself {
            return false;
        }
    }

    let Some(from) = parent_frame(canvas, id, viewport) else {
        return false;
    };
    let to = match into {
        Some(into) => match group_frame(canvas, into, viewport) {
            Some(frame) => frame,
            None => return false,
        },
        None => Frame::stage(&canvas.stage, viewport),
    };

    let into_stack = into
        .and_then(|into| canvas.find(into))
        .is_some_and(|group| group.stack.is_some());

    let before = canvas.clone();
    let Some(mut item) = remove(canvas, id) else {
        return false;
    };
    let was = item.place;
    item.place = reexpress(&item, &from, &to);
    carry_cases(&mut item, was, &from, &to, into_stack);
    if into_stack {
        zero_offsets(&mut item.place);
    }

    let list = match into {
        Some(into) => match canvas.find_mut(into).map(|group| &mut group.content) {
            Some(Content::Group { items }) => items,
            _ => {
                *canvas = before;
                return false;
            }
        },
        None => &mut canvas.items,
    };
    list.push(item);

    if !fits(canvas, levels_left) {
        *canvas = before;
        return false;
    }

    true
}

fn carry_cases(item: &mut CanvasItem, was: Place, from: &Frame, to: &Frame, into_stack: bool) {
    let now = item.place;
    let mut probe = CanvasItem {
        cases: Vec::new(),
        ..item.clone()
    };

    for case in &mut item.cases {
        let Some(own) = case.place.as_mut() else {
            continue;
        };

        probe.place = own.over(was);
        let mut moved = reexpress(&probe, from, to);
        if into_stack {
            zero_offsets(&mut moved);
        }

        if own.anchor.is_some() {
            own.anchor = Some(moved.anchor);
        }
        if own.position.is_some() {
            own.position = Some(moved.position);
        }
        if own.size.is_some() {
            own.size = Some(moved.size);
        }
        if own.rotation.is_some() {
            own.rotation = Some(moved.rotation);
        }
        if own.scale.is_some() {
            own.scale = Some(moved.scale);
        }
        own.take(&now, &moved);
    }
}

pub(crate) fn reexpress(item: &CanvasItem, from: &Frame, to: &Frame) -> Place {
    let own = child_frame(item, from, &Live::default());
    let size = own.size;

    // The pivot is the one point a turn and a scale leave where it is.
    let [px, py] = item.place.pivot();
    let fixed = own.transform.point([px * size[0], py * size[1], 0.]);

    let Some(back) = invert(&to.transform) else {
        return item.place;
    };

    let linear = back * own.transform;
    let column = linear.vector([1., 0., 0.]);
    let scale = (column[0] * column[0] + column[1] * column[1] + column[2] * column[2]).sqrt();
    let rotation = if scale > f32::EPSILON {
        euler_xyz(&linear, scale)
    } else {
        item.place.rotation
    };

    let [fx, fy] = item.place.anchor.fraction();
    let pivot = [(px - fx) * size[0], (py - fy) * size[1]];
    let local = back.point(fixed);
    let units = [
        local[0] - pivot[0] - fx * to.size[0],
        local[1] - pivot[1] - fy * to.size[1],
    ];
    let xy = item.place.position.xy;
    let position = Position {
        xy: [0, 1].map(|axis| xy[axis].with_units(units[axis], to.size[axis])),
        z: local[2],
    };

    let length = |old: Length, units: f32, axis: usize| match old {
        Length::Stage(_) if to.size[axis] > 0. => Length::Stage(units / to.size[axis]),
        Length::Stage(_) => Length::Units(units),
        Length::Mixed { .. } => old.with_units(units, to.size[axis]),
        Length::Units(_) => Length::Units(units),
    };

    Place {
        anchor: item.place.anchor,
        position,
        size: [
            length(item.place.size[0], size[0], 0),
            length(item.place.size[1], size[1], 1),
        ],
        rotation,
        scale: if scale > f32::EPSILON {
            scale
        } else {
            item.place.scale
        },
        ..item.place
    }
}

fn euler_xyz(m: &Mat4, scale: f32) -> [f32; 3] {
    let r = |row: usize, col: usize| m.0[row][col] / scale;
    let b = r(0, 2).clamp(-1., 1.).asin();

    // Gimbal lock: x and z turn about one axis and only their sum is known, so z takes none.
    if b.cos().abs() < 1e-5 {
        let a = r(2, 1).atan2(r(1, 1));
        return [a.to_degrees(), b.to_degrees(), 0.];
    }

    let a = (-r(1, 2)).atan2(r(2, 2));
    let c = (-r(0, 1)).atan2(r(0, 0));

    // Adding zero turns a negative zero into a plain one for the readouts.
    [
        a.to_degrees() + 0.,
        b.to_degrees() + 0.,
        c.to_degrees() + 0.,
    ]
}

fn invert(m: &Mat4) -> Option<Mat4> {
    let a = &m.0;
    let cof =
        |r0: usize, r1: usize, c0: usize, c1: usize| a[r0][c0] * a[r1][c1] - a[r0][c1] * a[r1][c0];

    let det = a[0][0] * cof(1, 2, 1, 2) - a[0][1] * cof(1, 2, 0, 2) + a[0][2] * cof(1, 2, 0, 1);
    if det.abs() <= f32::EPSILON {
        return None;
    }

    let inv = [
        [cof(1, 2, 1, 2), -cof(0, 2, 1, 2), cof(0, 1, 1, 2)],
        [-cof(1, 2, 0, 2), cof(0, 2, 0, 2), -cof(0, 1, 0, 2)],
        [cof(1, 2, 0, 1), -cof(0, 2, 0, 1), cof(0, 1, 0, 1)],
    ]
    .map(|row| row.map(|v| v / det));

    let t = [a[0][3], a[1][3], a[2][3]];
    let mut out = Mat4::IDENTITY;
    for r in 0..3 {
        for c in 0..3 {
            out.0[r][c] = inv[r][c];
        }
        out.0[r][3] = -(inv[r][0] * t[0] + inv[r][1] * t[1] + inv[r][2] * t[2]);
    }

    Some(out)
}

// ── Stacks ──

fn zero_offsets(place: &mut Place) {
    for axis in &mut place.position.xy {
        *axis = axis.zeroed();
    }
}

pub(crate) fn set_stack(
    canvas: &mut CanvasState,
    id: &str,
    stack: Option<Stack>,
    viewport: Viewport,
) -> bool {
    let inner = group_frame(canvas, id, viewport);
    let Some(group) = canvas.find_mut(id) else {
        return false;
    };
    let was = group.stack;
    let Content::Group { items } = &group.content else {
        return false;
    };

    match (was, stack, inner) {
        (None, Some(_), _) => {
            group.stack = stack;
            if let Content::Group { items } = &mut group.content {
                items
                    .iter_mut()
                    .for_each(|child| zero_offsets(&mut child.place));
            }
        }

        (Some(_), None, Some(inner)) => {
            let froms = child_frames(group, &inner, items, stack::shown);
            let places: Vec<Place> = items
                .iter()
                .zip(&froms)
                .map(|(child, from)| reexpress(child, from, &inner))
                .collect();

            group.stack = None;
            if let Content::Group { items } = &mut group.content {
                for (child, place) in items.iter_mut().zip(places) {
                    child.place = place;
                }
            }
        }

        _ => group.stack = stack,
    }

    true
}

pub(crate) fn stack_slot(middles: &[Option<f32>], index: usize, moved: f32) -> usize {
    let roomed = |ix: usize| middles[ix].is_some();
    let passed = (0..middles.len())
        .filter(|&ix| ix != index && middles[ix].is_some_and(|middle| middle < moved))
        .count();
    if passed == (0..index).filter(|&ix| roomed(ix)).count() {
        return index;
    }

    let others: Vec<usize> = (0..middles.len()).filter(|&ix| ix != index).collect();
    let mut seen = 0;
    for (k, &ix) in others.iter().enumerate() {
        if !roomed(ix) {
            continue;
        }
        if seen == passed {
            return k;
        }
        seen += 1;
    }

    others.len()
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StackDrag {
    pub along: usize,
    pub index: Option<usize>,
    pub middles: Vec<Option<f32>>,
    pub sign: f32,
}

impl StackDrag {
    pub(crate) fn at(
        canvas: &CanvasState,
        id: &str,
        viewport: Viewport,
        alone: bool,
    ) -> Option<StackDrag> {
        let stack = stack_of(canvas, id)?;
        let along = stack.axis.along();
        let sign = if stack.reverse { -1. } else { 1. };
        let (frames, index) = sibling_frames(canvas, id, viewport)?;
        let siblings = siblings(&canvas.items, id)?;

        let middles = siblings
            .iter()
            .zip(&frames)
            .map(|(item, frame)| {
                let cell = frame.cell?;
                let offset = item.place.position.xy[along].resolve(frame.size[along]);
                let middle = cell.at[along] + offset + cell.size[along] / 2.;
                (stack::shown(item) > 0.).then_some(middle * sign)
            })
            .collect();

        Some(StackDrag {
            along,
            index: alone.then_some(index),
            middles,
            sign,
        })
    }

    pub(crate) fn slot(&self, by: f32) -> Option<usize> {
        let index = self.index?;
        let start = self.middles.get(index).copied().flatten()?;
        Some(stack_slot(&self.middles, index, start + by * self.sign))
    }
}

pub(crate) fn reorder(canvas: &mut CanvasState, id: &str, to: usize) -> bool {
    let Some((list, ix)) = siblings_mut(&mut canvas.items, id) else {
        return false;
    };
    let to = to.min(list.len() - 1);
    if to == ix {
        return false;
    }

    let item = list.remove(ix);
    list.insert(to, item);
    true
}

pub(crate) fn held_by_growth(canvas: &CanvasState, id: &str) -> [bool; 2] {
    let Some(stack) = stack_of(canvas, id) else {
        return [false; 2];
    };
    let Some(item) = canvas.find(id) else {
        return [false; 2];
    };
    if !(item.place.grow.is_finite() && item.place.grow > 0.) {
        return [false; 2];
    }

    if item.place.aspect().is_some() {
        return [true; 2];
    }
    let mut held = [false; 2];
    held[stack.axis.along()] = true;
    held
}

pub(crate) fn levels_left(level: usize) -> usize {
    MAX_DEPTH.saturating_sub(level)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rox_canvas::{LengthKind, Projected, Stage};
    use serde_json::json;

    const VIEW: Viewport = Viewport {
        width: 1600.,
        height: 900.,
    };

    fn camera() -> Camera {
        Camera {
            fov: 35.,
            parallax: 0.,
        }
    }

    fn stage() -> Frame {
        Frame::stage(&Stage::default(), VIEW)
    }

    fn image(id: &str, position: [f32; 3], size: [f32; 2]) -> CanvasItem {
        CanvasItem {
            id: id.into(),
            place: Place {
                position: Position::units(position),
                size: [Length::Units(size[0]), Length::Units(size[1])],
                ..Place::default()
            },
            content: Content::Image {
                asset: "a".into(),
                fit: Default::default(),
                slice: None,
                pixelated: false,
            },
            ..CanvasItem::default()
        }
    }

    fn grid(id: &str, position: [f32; 3], size: [Length; 2]) -> CanvasItem {
        CanvasItem {
            id: id.into(),
            place: Place {
                position: Position::units(position),
                size,
                ..Place::default()
            },
            content: Content::Grid {
                dock: json!({ "id": id }),
            },
            ..CanvasItem::default()
        }
    }

    fn cascade_at(siblings: &[CanvasItem], place: &Place) -> [f32; 3] {
        cascaded(siblings, place, stage().size).resolve(stage().size)
    }

    fn new_at_centre() -> Place {
        image("new", [0.; 3], [100., 100.]).place
    }

    #[test]
    fn a_first_item_takes_the_spot_it_was_given() {
        let others = [image("a", [200., 0., 0.], [100., 100.])];
        assert_eq!(cascade_at(&others, &new_at_centre()), [0.; 3]);
        assert_eq!(cascade_at(&[], &new_at_centre()), [0.; 3]);
    }

    #[test]
    fn each_new_copy_steps_down_and_right_past_the_ones_already_there() {
        let step = CASCADE_STEP;
        let mut siblings = Vec::new();

        let mut spots = Vec::new();
        for n in 0..4 {
            let spot = cascade_at(&siblings, &new_at_centre());
            spots.push(spot);
            siblings.push(image(&format!("copy{n}"), spot, [100., 100.]));
        }

        assert_eq!(
            spots,
            [
                [0., 0., 0.],
                [step, step, 0.],
                [2. * step, 2. * step, 0.],
                [3. * step, 3. * step, 0.],
            ]
        );
    }

    #[test]
    fn a_gap_in_the_cascade_is_filled_first() {
        let siblings = [image("b", [CASCADE_STEP, CASCADE_STEP, 0.], [100., 100.])];
        assert_eq!(cascade_at(&siblings, &new_at_centre()), [0.; 3]);
    }

    #[test]
    fn an_item_of_another_size_or_on_another_anchor_leaves_the_spot_free() {
        let full = grid("grid", [0.; 3], [Length::Stage(1.), Length::Stage(1.)]);
        assert_eq!(cascade_at(&[full], &new_at_centre()), [0.; 3]);

        let mut corner = image("corner", [0.; 3], [100., 100.]);
        corner.place.anchor = Anchor::TopLeft;
        assert_eq!(cascade_at(&[corner], &new_at_centre()), [0.; 3]);
    }

    #[test]
    fn a_copy_at_another_depth_still_covers_the_spot_on_screen() {
        let deeper = image("deeper", [0., 0., 300.], [100., 100.]);
        assert_eq!(
            cascade_at(&[deeper], &new_at_centre()),
            [CASCADE_STEP, CASCADE_STEP, 0.]
        );
    }

    fn put(item: &CanvasItem, parent: &Frame) -> Projected {
        project(
            item,
            parent,
            &camera(),
            VIEW,
            None,
            is_flat(&item.content),
            &Live::default(),
        )
        .expect("in front of the camera")
    }

    fn center(projected: &Projected) -> [f32; 2] {
        let c = projected.corners;
        [
            (c[0][0] + c[1][0] + c[2][0] + c[3][0]) / 4.,
            (c[0][1] + c[1][1] + c[2][1] + c[3][1]) / 4.,
        ]
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.05
    }

    fn same_corners(a: &Projected, b: &Projected) -> bool {
        a.corners
            .iter()
            .zip(b.corners)
            .all(|(p, q)| near(p[0], q[0]) && near(p[1], q[1]))
    }

    fn on_screen(canvas: &CanvasState, id: &str) -> Projected {
        let parent = parent_frame(canvas, id, VIEW).expect("placed");
        put(canvas.find(id).expect("present"), &parent)
    }

    #[test]
    fn a_drag_moves_the_item_by_the_drag() {
        let mut item = image("a", [0., 0., 0.], [200., 100.]);
        let before = center(&put(&item, &stage()));

        item.place.position = moved(
            &item,
            &stage(),
            &camera(),
            VIEW,
            Position::units([0.; 3]),
            [40., -25.],
            is_flat(&item.content),
        );
        let after = center(&put(&item, &stage()));

        assert!(near(after[0] - before[0], 40.), "{before:?} {after:?}");
        assert!(near(after[1] - before[1], -25.), "{before:?} {after:?}");
    }

    #[test]
    fn a_far_item_moves_more_units_for_the_same_drag() {
        let near_item = image("n", [0., 0., 0.], [200., 100.]);
        let far_item = image("f", [0., 0., -800.], [200., 100.]);

        let near_move = moved(
            &near_item,
            &stage(),
            &camera(),
            VIEW,
            Position::units([0.; 3]),
            [30., 0.],
            is_flat(&near_item.content),
        );
        let far_move = moved(
            &far_item,
            &stage(),
            &camera(),
            VIEW,
            Position::units([0., 0., -800.]),
            [30., 0.],
            is_flat(&far_item.content),
        );

        let units = |p: Position| p.resolve(stage().size);
        assert!(near(units(near_move)[0], 30.));
        assert!(
            units(far_move)[0] > units(near_move)[0] * 1.5,
            "{far_move:?}"
        );
        assert_eq!(far_move.z, -800.);
    }

    #[test]
    fn snapping_pulls_an_edge_within_reach_and_leaves_one_out_of_reach() {
        let xs = [0., 800., 1600.];
        let ys = [0., 450., 900.];

        let pull = snap([4., 20., 204., 120.], &xs, &ys, SNAP_REACH);
        assert_eq!(pull, [-4., 0.]);

        let pull = snap([703., 300., 903., 500.], &xs, &ys, SNAP_REACH);
        assert_eq!(pull, [-3., 0.]);
    }

    #[test]
    fn a_resize_from_the_left_keeps_the_right_edge() {
        let item = grid(
            "g",
            [100., 50., 0.],
            [Length::Units(400.), Length::Units(300.)],
        );
        let start = super::super::bbox(&put(&item, &stage()).corners);
        let start = [
            start.0[0],
            start.0[1],
            start.0[0] + start.1[0],
            start.0[1] + start.1[1],
        ];
        let left = Edges {
            left: true,
            ..Edges::default()
        };

        let mut next = item.clone();
        next.place = resized(
            &item,
            &stage(),
            &camera(),
            VIEW,
            start,
            left,
            [-60., 0.],
            [10., 10.],
            Hold::of(&item.place, false, false),
            is_flat(&item.content),
        );
        let (origin, extent) = super::super::bbox(&put(&next, &stage()).corners);

        assert!(near(origin[0], start[0] - 60.), "{origin:?}");
        assert!(
            near(origin[0] + extent[0], start[2]),
            "{origin:?} {extent:?}"
        );
        assert!(near(origin[1], start[1]));
        assert_eq!(next.place.size[0], Length::Units(460.));
    }

    fn locked() -> CanvasItem {
        let mut item = grid("g", [0., 0., 0.], [Length::Stage(0.25), Length::Stage(0.5)]);
        item.place.aspect = Some(1.);
        item
    }

    fn screen_box(item: &CanvasItem) -> [f32; 4] {
        let (origin, extent) = super::super::bbox(&put(item, &stage()).corners);
        [
            origin[0],
            origin[1],
            origin[0] + extent[0],
            origin[1] + extent[1],
        ]
    }

    fn drag(item: &CanvasItem, edges: Edges, delta: [f32; 2], floor: f32) -> CanvasItem {
        let mut next = item.clone();
        next.place = resized(
            item,
            &stage(),
            &camera(),
            VIEW,
            screen_box(item),
            edges,
            delta,
            [floor, floor],
            Hold::of(&item.place, false, false),
            is_flat(&item.content),
        );
        next
    }

    #[test]
    fn a_corner_scales_a_covering_box_under_the_pointer() {
        let mut item = locked();
        item.place.fill = true;
        let start = screen_box(&item);
        assert!(near(start[2] - start[0], 450.) && near(start[3] - start[1], 450.));

        let corner = Edges {
            right: true,
            bottom: true,
            ..Edges::default()
        };
        let next = drag(&item, corner, [90., 90.], 10.);
        let after = screen_box(&next);
        assert!(next.place.fills());
        assert!(
            near(after[0], start[0]) && near(after[1], start[1]),
            "{after:?}"
        );
        assert!(
            near(after[2], start[2] + 90.) && near(after[3], start[3] + 90.),
            "{after:?}"
        );
    }

    #[test]
    fn a_corner_scales_a_locked_box_and_keeps_the_opposite_corner() {
        let item = locked();
        let start = screen_box(&item);
        assert!(near(start[2] - start[0], 400.) && near(start[3] - start[1], 400.));

        let corner = Edges {
            right: true,
            bottom: true,
            ..Edges::default()
        };
        let next = drag(&item, corner, [100., 60.], 10.);
        let after = screen_box(&next);
        let (w, h) = (after[2] - after[0], after[3] - after[1]);
        assert!(near(w, h), "{w} {h}");
        assert!(near(w, 480.), "{w}");
        assert!(
            near(after[0], start[0]) && near(after[1], start[1]),
            "{after:?}"
        );

        assert!(fraction_near(next.place.size[0], 0.3));
        assert!(fraction_near(next.place.size[1], 0.6));
    }

    #[test]
    fn an_edge_scales_a_locked_box_about_the_middle_of_its_other_sides() {
        let item = locked();
        let start = screen_box(&item);
        let right = Edges {
            right: true,
            ..Edges::default()
        };

        let next = drag(&item, right, [-100., 0.], 10.);
        let after = screen_box(&next);
        assert!(near(after[2] - after[0], 300.) && near(after[3] - after[1], 300.));
        assert!(near(after[0], start[0]), "the left edge stays");
        let middle = |b: [f32; 4]| (b[1] + b[3]) / 2.;
        assert!(near(middle(after), middle(start)), "{after:?}");
    }

    #[test]
    fn a_locked_resize_stops_at_a_limit_and_the_floor_with_its_shape() {
        let mut item = locked();
        item.place.max_size = [Some(500.), None];
        let corner = Edges {
            right: true,
            bottom: true,
            ..Edges::default()
        };

        let grown = screen_box(&drag(&item, corner, [400., 400.], 10.));
        assert!(near(grown[2] - grown[0], 500.) && near(grown[3] - grown[1], 500.));

        let shrunk = screen_box(&drag(&item, corner, [-600., -600.], 50.));
        assert!(near(shrunk[2] - shrunk[0], 50.) && near(shrunk[3] - shrunk[1], 50.));
    }

    #[test]
    fn a_stage_length_stays_a_fraction_through_a_resize() {
        let item = grid("g", [0., 0., 0.], [Length::Stage(0.5), Length::Units(300.)]);
        let (origin, extent) = super::super::bbox(&put(&item, &stage()).corners);
        let start = [
            origin[0],
            origin[1],
            origin[0] + extent[0],
            origin[1] + extent[1],
        ];
        let corner = Edges {
            right: true,
            bottom: true,
            ..Edges::default()
        };

        let place = resized(
            &item,
            &stage(),
            &camera(),
            VIEW,
            start,
            corner,
            [160., 20.],
            [10., 10.],
            Hold::of(&item.place, false, false),
            is_flat(&item.content),
        );

        match place.size[0] {
            Length::Stage(f) => assert!(near(f, 0.6), "{f}"),
            other => panic!("became {other:?}"),
        }
        assert_eq!(place.size[1], Length::Units(320.));
    }

    #[test]
    fn changing_the_anchor_or_the_unit_leaves_the_item_in_place() {
        let mut item = image("a", [40., -30., 0.], [200., 100.]);
        item.place.rotation = [0., 20., 0.];
        let before = put(&item, &stage());

        for anchor in [Anchor::TopLeft, Anchor::BottomRight, Anchor::Top] {
            let mut moved = item.clone();
            moved.place = with_anchor(&item, &stage(), anchor);
            assert!(same_corners(&before, &put(&moved, &stage())), "{anchor:?}");
        }

        let mut switched = item.clone();
        switched.place.size[0] = item.place.size[0].with_kind(LengthKind::Stage, stage().size[0]);
        assert!(matches!(switched.place.size[0], Length::Stage(_)));
        assert!(same_corners(&before, &put(&switched, &stage())));

        switched.place.size[0] =
            switched.place.size[0].with_kind(LengthKind::Mixed, stage().size[0]);
        switched.place.position.xy[1] =
            item.place.position.xy[1].with_kind(LengthKind::Mixed, stage().size[1]);
        assert!(matches!(switched.place.size[0], Length::Mixed { .. }));
        assert!(same_corners(&before, &put(&switched, &stage())));
    }

    fn fractional(id: &str) -> CanvasItem {
        let mut item = image(id, [0.; 3], [200., 100.]);
        item.place.anchor = Anchor::TopLeft;
        item.place.position = Position {
            xy: [Length::Stage(0.25), Length::Units(40.)],
            z: 0.,
        };
        item
    }

    fn fraction_near(length: Length, want: f32) -> bool {
        matches!(length, Length::Stage(f) if (f - want).abs() < 1e-4)
    }

    #[test]
    fn a_drag_on_a_fractional_axis_writes_a_fraction() {
        let mut item = fractional("a");
        let before = center(&put(&item, &stage()));

        let position = moved(
            &item,
            &stage(),
            &camera(),
            VIEW,
            item.place.position,
            [160., 30.],
            false,
        );

        assert!(fraction_near(position.xy[0], 0.35), "{position:?}");
        assert!(matches!(position.xy[1], Length::Units(n) if near(n, 70.)));

        item.place.position = position;
        let after = center(&put(&item, &stage()));
        assert!(near(after[0] - before[0], 160.), "{before:?} {after:?}");
        assert!(near(after[1] - before[1], 30.), "{before:?} {after:?}");
    }

    #[test]
    fn a_resize_stops_at_a_limit_and_keeps_the_edge_not_dragged() {
        let mut item = grid(
            "g",
            [0., 0., 0.],
            [Length::Stage(0.25), Length::Units(300.)],
        );
        item.place.min_size = [Some(300.), None];
        item.place.max_size = [Some(500.), None];

        let (origin, extent) = super::super::bbox(&put(&item, &stage()).corners);
        let start = [
            origin[0],
            origin[1],
            origin[0] + extent[0],
            origin[1] + extent[1],
        ];
        let resize = |edges: Edges, delta: [f32; 2]| {
            let mut next = item.clone();
            next.place = resized(
                &item,
                &stage(),
                &camera(),
                VIEW,
                start,
                edges,
                delta,
                [10., 10.],
                Hold::of(&item.place, false, false),
                true,
            );
            (
                next.place.size[0],
                super::super::bbox(&put(&next, &stage()).corners),
            )
        };

        let left = Edges {
            left: true,
            ..Edges::default()
        };
        let (width, (origin, extent)) = resize(left, [-300., 0.]);
        assert!(fraction_near(width, 500. / 1600.), "{width:?}");
        assert!(
            near(origin[0] + extent[0], start[2]),
            "{origin:?} {extent:?}"
        );
        assert!(near(extent[0], 500.));

        let right = Edges {
            right: true,
            ..Edges::default()
        };
        let (width, (origin, extent)) = resize(right, [-250., 0.]);
        assert!(fraction_near(width, 300. / 1600.), "{width:?}");
        assert!(near(origin[0], start[0]), "{origin:?}");
        assert!(near(extent[0], 300.));
    }

    #[test]
    fn a_new_anchor_or_a_new_group_keeps_a_fractional_axis_fractional_and_in_place() {
        let item = fractional("pic");
        let before = put(&item, &stage());

        for anchor in [Anchor::Center, Anchor::BottomRight] {
            let mut moved = item.clone();
            moved.place = with_anchor(&item, &stage(), anchor);
            assert!(moved.place.position.xy[0].is_fraction(), "{anchor:?}");
            assert!(!moved.place.position.xy[1].is_fraction(), "{anchor:?}");
            assert!(same_corners(&before, &put(&moved, &stage())), "{anchor:?}");
        }

        let mut turned = image("turned", [100., -50., -80.], [600., 400.]);
        turned.place.rotation = [0., 20., 0.];
        turned.content = Content::Group { items: Vec::new() };
        let mut canvas = CanvasState {
            items: vec![item, turned],
            ..CanvasState::default()
        };

        assert!(move_into(
            &mut canvas,
            "pic",
            Some("turned"),
            VIEW,
            MAX_DEPTH
        ));
        let inside = canvas.find("pic").expect("present");
        assert!(inside.place.position.xy[0].is_fraction());
        assert!(same_corners(&before, &on_screen(&canvas, "pic")));
    }

    #[test]
    fn a_cascade_steps_a_fractional_axis_by_the_same_units() {
        let first = fractional("first");
        let spot = cascaded(std::slice::from_ref(&first), &first.place, stage().size);

        assert!(
            fraction_near(spot.xy[0], 0.25 + CASCADE_STEP / 1600.),
            "{spot:?}"
        );
        assert_eq!(spot.xy[1], Length::Units(40. + CASCADE_STEP));
    }

    #[test]
    fn the_ring_turns_by_the_angle_the_pointer_swept() {
        let c = [100., 100.];
        assert!(near(ring_turn(c, [200., 100.], [100., 200.]), 90.));
        assert!(near(ring_turn(c, [200., 100.], [100., 0.]), -90.));

        assert!(near(ring_turn(c, [0., 90.], [0., 110.]), -11.42));

        let mut item = image("a", [0., 0., 0.], [200., 100.]);
        item.place.rotation[2] = ring_turn(c, [200., 100.], [100., 200.]);
        let corners = put(&item, &stage()).corners;
        assert!(corners[1][1] > corners[0][1] + 150., "{corners:?}");
    }

    #[test]
    fn shift_snaps_a_turn_to_fifteen_degrees() {
        assert_eq!(snapped(37., true), 30.);
        assert_eq!(snapped(38., true), 45.);
        assert_eq!(snapped(-8., true), -15.);
        assert_eq!(snapped(37., false), 37.);
        assert!(near(
            grip_turn(std::f32::consts::FRAC_PI_2 * 100., 100.),
            90.
        ));
    }

    #[test]
    fn bring_forward_passes_exactly_one_sibling() {
        let spread = || {
            flat_canvas(vec![
                at_z("a", 0.),
                at_z("b", 10.),
                at_z("c", 20.),
                at_z("d", 30.),
            ])
        };

        let mut canvas = spread();
        assert!(step_layer(&mut canvas, "a", true, VIEW, MAX_DEPTH));
        assert_eq!(front_to_back(&canvas), ["d", "c", "a", "b"]);

        let mut canvas = spread();
        assert!(step_layer(&mut canvas, "d", false, VIEW, MAX_DEPTH));
        assert_eq!(front_to_back(&canvas), ["c", "d", "b", "a"]);
        assert!(!step_layer(&mut canvas, "c", true, VIEW, MAX_DEPTH));

        let mut tied = flat_canvas(vec![at_z("a", 5.), at_z("b", 5.), at_z("c", 5.)]);
        assert!(step_layer(&mut tied, "a", true, VIEW, MAX_DEPTH));
        assert_eq!(front_to_back(&tied), ["c", "a", "b"]);
        assert!(tied.items.iter().all(|item| item.place.position.z == 5.));

        assert!(step_layer(&mut tied, "c", false, VIEW, MAX_DEPTH));
        assert_eq!(front_to_back(&tied), ["a", "c", "b"]);
    }

    #[test]
    fn to_front_and_to_back_pass_every_sibling() {
        let depths = [0., 30., 10., 20.];

        let z = end_depth(&depths, 2, true).expect("room to go");
        let mut moved = depths;
        moved[2] = z;
        assert_eq!(paint_order(&moved).last(), Some(&2));

        let z = end_depth(&depths, 1, false).expect("room to go");
        let mut moved = depths;
        moved[1] = z;
        assert_eq!(paint_order(&moved).first(), Some(&1));

        assert_eq!(end_depth(&depths, 1, true), None);
        assert_eq!(end_depth(&depths, 0, false), None);
        assert_eq!(end_depth(&[4.], 0, true), None);
    }

    #[test]
    fn grouping_leaves_the_item_where_it_was_on_screen() {
        let mut item = image("pic", [120., -40., -200.], [300., 200.]);
        item.place.rotation = [10., 25., -5.];
        item.place.anchor = Anchor::TopLeft;
        let mut canvas = CanvasState {
            items: vec![item, grid("g", [0., 0., 0.], [Length::Stage(0.5); 2])],
            ..CanvasState::default()
        };
        let before = on_screen(&canvas, "pic");
        let grid_before = on_screen(&canvas, "g");

        let group_id = group(&mut canvas, "pic", VIEW, MAX_DEPTH).expect("groups");
        assert_eq!(
            path_to(&canvas.items, "pic"),
            Some(vec![group_id, "pic".into()])
        );
        assert!(same_corners(&before, &on_screen(&canvas, "pic")));

        group(&mut canvas, "g", VIEW, MAX_DEPTH).expect("groups");
        assert!(same_corners(&grid_before, &on_screen(&canvas, "g")));
    }

    #[test]
    fn grouping_several_leaves_each_where_it_was_on_screen() {
        let mut tilted = image("tilted", [120., -40., -200.], [300., 200.]);
        tilted.place.rotation = [10., 25., -5.];
        let mut corner = image("corner", [-30., 20., 60.], [80., 120.]);
        corner.place.anchor = Anchor::BottomRight;
        let mut fraction = grid("g", [0., 0., 0.], [Length::Stage(0.25); 2]);
        fraction.place.position.xy[0] = Length::Stage(-0.2);
        let mut canvas = CanvasState {
            items: vec![
                image("left", [0., 0., 0.], [10., 10.]),
                tilted,
                corner,
                fraction,
            ],
            ..CanvasState::default()
        };
        let ids = ["tilted", "corner", "g"].map(String::from);
        let before = ids.clone().map(|id| on_screen(&canvas, &id));

        let made = group_many(&mut canvas, &ids, VIEW, MAX_DEPTH).expect("groups");
        let tops: Vec<&str> = canvas.items.iter().map(|item| item.id.as_str()).collect();
        assert_eq!(tops, ["left", made.as_str()], "in the first one's slot");

        for (id, was) in ids.iter().zip(&before) {
            assert_eq!(
                path_to(&canvas.items, id),
                Some(vec![made.clone(), id.clone()])
            );
            assert!(same_corners(was, &on_screen(&canvas, id)), "{id} moved");
        }
        assert!(
            canvas.find("g").unwrap().place.position.xy[0].is_fraction(),
            "a fractional axis stays a fraction of the new box"
        );

        let held = canvas.clone();
        let split = ["left".to_string(), "g".to_string()];
        assert_eq!(group_many(&mut canvas, &split, VIEW, MAX_DEPTH), None);
        assert!(canvas == held);
    }

    #[test]
    fn ungrouping_leaves_every_child_where_it_was_on_screen() {
        let mut a = image("a", [-80., 30., 40.], [200., 120.]);
        a.place.rotation = [0., 30., 0.];
        a.place.scale = 1.5;
        let mut b = image("b", [90., -20., -60.], [100., 160.]);
        b.place.anchor = Anchor::BottomRight;
        let g = grid(
            "g",
            [10., 10., 0.],
            [Length::Stage(0.25), Length::Units(90.)],
        );

        let mut wrapper = CanvasItem {
            id: "group".into(),
            place: Place {
                position: Position::units([200., 50., -100.]),
                size: [Length::Units(500.), Length::Units(400.)],
                rotation: [15., -20., 10.],
                scale: 0.8,
                ..Place::default()
            },
            opacity: 0.5,
            content: Content::Group {
                items: vec![a, b, g],
            },
            ..CanvasItem::default()
        };
        wrapper.place.anchor = Anchor::Left;
        let mut canvas = CanvasState {
            items: vec![wrapper],
            ..CanvasState::default()
        };

        let before: Vec<Projected> = ["a", "b", "g"]
            .iter()
            .map(|id| on_screen(&canvas, id))
            .collect();

        assert!(ungroup(&mut canvas, "group", VIEW));
        assert_eq!(canvas.items.len(), 3);

        for (id, was) in ["a", "b", "g"].iter().zip(&before) {
            let now = on_screen(&canvas, id);
            assert!(same_corners(was, &now), "{id}: {was:?} became {now:?}");
            assert!(near(now.opacity, was.opacity), "{id}");
        }
        assert!(matches!(canvas.items[2].place.size[0], Length::Stage(_)));
    }

    #[test]
    fn moving_into_a_turned_group_keeps_the_screen_position() {
        let mut pic = image("pic", [-300., 100., 50.], [240., 180.]);
        pic.place.rotation = [0., 0., 20.];
        let turned = CanvasItem {
            id: "turned".into(),
            place: Place {
                position: Position::units([250., -60., -150.]),
                rotation: [-20., 35., 5.],
                scale: 1.25,
                ..Place::default()
            },
            content: Content::Group { items: Vec::new() },
            ..CanvasItem::default()
        };
        let mut canvas = CanvasState {
            items: vec![pic, turned],
            ..CanvasState::default()
        };
        let before = on_screen(&canvas, "pic");

        assert!(move_into(
            &mut canvas,
            "pic",
            Some("turned"),
            VIEW,
            MAX_DEPTH
        ));
        assert_eq!(
            path_to(&canvas.items, "pic"),
            Some(vec!["turned".into(), "pic".into()])
        );
        assert!(same_corners(&before, &on_screen(&canvas, "pic")));

        assert!(!move_into(
            &mut canvas,
            "turned",
            Some("turned"),
            VIEW,
            MAX_DEPTH
        ));

        assert!(move_into(&mut canvas, "pic", None, VIEW, MAX_DEPTH));
        assert!(same_corners(&before, &on_screen(&canvas, "pic")));
    }

    fn in_case(canvas: &CanvasState, id: &str) -> Projected {
        let parent = parent_frame(canvas, id, VIEW).expect("placed");
        let item = canvas.find(id).expect("present");
        let own = item.cases[0].place.expect("a case place");
        let shown = CanvasItem {
            place: own.over(item.place),
            ..item.clone()
        };
        put(&shown, &parent)
    }

    #[test]
    fn a_case_place_stays_on_screen_through_group_ungroup_and_move() {
        let mut pic = image("pic", [120., -40., 0.], [300., 200.]);
        pic.place.rotation = [0., 0., 12.];
        pic.cases = vec![rox_canvas::Case {
            when: "tall".into(),
            place: Some(rox_canvas::PlaceOverride {
                position: Some(Position::units([-200., 90., 30.])),
                size: Some([Length::Units(150.), Length::Stage(0.2)]),
                ..rox_canvas::PlaceOverride::default()
            }),
            ..rox_canvas::Case::default()
        }];
        let turned = CanvasItem {
            id: "turned".into(),
            place: Place {
                position: Position::units([250., -60., -150.]),
                rotation: [-20., 35., 5.],
                scale: 1.25,
                ..Place::default()
            },
            content: Content::Group { items: Vec::new() },
            ..CanvasItem::default()
        };
        let mut canvas = CanvasState {
            items: vec![pic, turned],
            ..CanvasState::default()
        };
        let base = on_screen(&canvas, "pic");
        let case = in_case(&canvas, "pic");

        let made = group(&mut canvas, "pic", VIEW, MAX_DEPTH).expect("groups");
        assert!(same_corners(&case, &in_case(&canvas, "pic")), "grouped");
        assert!(same_corners(&base, &on_screen(&canvas, "pic")));

        assert!(ungroup(&mut canvas, &made, VIEW));
        assert!(same_corners(&case, &in_case(&canvas, "pic")), "ungrouped");

        assert!(move_into(
            &mut canvas,
            "pic",
            Some("turned"),
            VIEW,
            MAX_DEPTH
        ));
        assert!(same_corners(&case, &in_case(&canvas, "pic")), "moved in");
        assert!(same_corners(&base, &on_screen(&canvas, "pic")));

        assert!(move_into(&mut canvas, "pic", None, VIEW, MAX_DEPTH));
        assert!(same_corners(&case, &in_case(&canvas, "pic")), "moved out");

        let ids = ["pic".to_string(), "turned".to_string()];
        group_many(&mut canvas, &ids, VIEW, MAX_DEPTH).expect("groups both");
        assert!(
            same_corners(&case, &in_case(&canvas, "pic")),
            "grouped with another"
        );
    }

    #[test]
    fn grouping_stops_at_the_cap() {
        let mut canvas = CanvasState {
            items: vec![image("pic", [0.; 3], [10., 10.])],
            ..CanvasState::default()
        };

        for _ in 0..2 {
            group(&mut canvas, "pic", VIEW, 2).expect("under the cap");
        }

        let saved = canvas.clone();
        assert_eq!(group(&mut canvas, "pic", VIEW, 2), None);
        assert_eq!(canvas, saved);
    }

    #[test]
    fn undo_restores_a_deleted_grid() {
        let dock = json!({ "version": 1, "center": { "kept": true } });
        let mut canvas = CanvasState {
            items: vec![CanvasItem {
                id: "grid".into(),
                content: Content::Grid { dock: dock.clone() },
                ..CanvasItem::default()
            }],
            ..CanvasState::default()
        };
        let mut undo = History::default();

        let before = canvas.clone();
        remove(&mut canvas, "grid").expect("present");
        undo.record(before, canvas.clone(), None, Instant::now());
        assert!(canvas.items.is_empty());

        let back = undo.undo().expect("one step");
        match &back.find("grid").expect("restored").content {
            Content::Grid { dock: restored } => assert_eq!(restored, &dock),
            _ => panic!("came back as something else"),
        }

        assert!(undo.redo().expect("redoes").items.is_empty());
    }

    #[test]
    fn one_drag_is_one_undo_step() {
        let mut canvas = CanvasState {
            items: vec![image("pic", [0.; 3], [100., 100.])],
            ..CanvasState::default()
        };
        let mut undo = History::default();

        let start = canvas.clone();
        for step in 1..=20 {
            let item = canvas.find_mut("pic").expect("present");
            item.place.position = moved(
                &start.items[0],
                &stage(),
                &camera(),
                VIEW,
                Position::units([0.; 3]),
                [step as f32 * 5., 0.],
                is_flat(&start.items[0].content),
            );
        }
        undo.record(start.clone(), canvas.clone(), None, Instant::now());

        assert_eq!(undo.undo(), Some(start));
        assert!(!undo.can_undo());
        assert!(undo.can_redo());
    }

    #[test]
    fn a_scrub_merges_and_a_new_edit_drops_the_redos() {
        let mut undo = History::default();
        let at = |n: usize| {
            let mut canvas = CanvasState::default();
            canvas.camera.fov = n as f32;
            canvas
        };
        let now = Instant::now();

        undo.record(at(0), at(1), Some("fov"), now);
        undo.record(at(1), at(2), Some("fov"), now + Duration::from_millis(100));
        undo.record(
            at(2),
            at(3),
            Some("parallax"),
            now + Duration::from_millis(200),
        );

        assert_eq!(undo.undo(), Some(at(2)));
        assert_eq!(undo.undo(), Some(at(0)));

        undo.record(at(0), at(9), None, now);
        assert!(!undo.can_redo());
    }

    // ── Mixed lengths and stacks ──

    fn mixed(stage: f32, units: f32) -> Length {
        Length::Mixed { stage, units }
    }

    #[test]
    fn a_drag_on_a_mixed_axis_moves_its_units_and_keeps_its_fraction() {
        let mut item = image("a", [0.; 3], [200., 100.]);
        item.place.anchor = Anchor::TopLeft;
        item.place.position.xy = [mixed(-0.25, -17.), Length::Units(40.)];
        let before = center(&put(&item, &stage()));

        let position = moved(
            &item,
            &stage(),
            &camera(),
            VIEW,
            item.place.position,
            [160., 30.],
            false,
        );

        let Length::Mixed { stage: f, units } = position.xy[0] else {
            panic!("still mixed: {position:?}");
        };
        assert_eq!(f, -0.25, "the fraction stays");
        assert!(near(units, -17. + 160.), "{units}");

        item.place.position = position;
        let after = center(&put(&item, &stage()));
        assert!(near(after[0] - before[0], 160.), "{before:?} {after:?}");

        let nudged = position.shifted([-10., 0.], stage().size);
        assert!(
            matches!(nudged.xy[0], Length::Mixed { stage: f, units: u } if f == -0.25 && near(u, units - 10.)),
            "{nudged:?}"
        );
    }

    #[test]
    fn a_resize_on_a_mixed_side_moves_its_units() {
        let mut item = grid("g", [0.; 3], [mixed(1., 48.), Length::Units(300.)]);
        item.place.anchor = Anchor::TopLeft;
        let shown = put(&item, &stage());
        let (origin, extent) = super::super::bbox(&shown.corners);
        let start = [
            origin[0],
            origin[1],
            origin[0] + extent[0],
            origin[1] + extent[1],
        ];

        let edges = Edges {
            right: true,
            ..Edges::default()
        };
        let place = resized(
            &item,
            &stage(),
            &camera(),
            VIEW,
            start,
            edges,
            [-48., 0.],
            [10., 10.],
            Hold::of(&item.place, false, false),
            true,
        );
        assert_eq!(place.size[0], mixed(1., 0.));
        assert_eq!(place.size[1], Length::Units(300.));
    }

    fn card() -> CanvasState {
        let cover = {
            let mut cover = image("cover", [0.; 3], [0., 0.]);
            cover.place.size = [Length::Stage(1.), Length::Stage(0.6)];
            cover.place.aspect = Some(1.);
            cover
        };
        let line = |id: &str| image(id, [0.; 3], [300., 24.]);
        let mut card = image("card", [0.; 3], [800., 600.]);
        card.stack = Some(Stack {
            gap: 20.,
            align: rox_canvas::StackAlign::Center,
            justify: rox_canvas::StackJustify::Center,
            ..Stack::default()
        });
        card.content = Content::Group {
            items: vec![cover, line("title"), line("artist")],
        };

        CanvasState {
            items: vec![card],
            ..CanvasState::default()
        }
    }

    #[test]
    fn the_editor_measures_a_stacked_child_from_its_cell() {
        let canvas = card();

        let cover = parent_frame(&canvas, "cover", VIEW).unwrap();
        assert_eq!(cover.cell.map(|c| c.at), Some([220., 76.]));
        let artist = parent_frame(&canvas, "artist", VIEW).unwrap();
        assert_eq!(artist.cell.map(|c| c.at), Some([250., 500.]));
        assert_eq!(stack_of(&canvas, "artist").map(|s| s.gap), Some(20.));
        assert!(stack_of(&canvas, "card").is_none());

        let mut hidden = canvas.clone();
        hidden.find_mut("title").unwrap().visible = false;
        let artist = parent_frame(&hidden, "artist", VIEW).unwrap();
        assert_eq!(artist.cell.map(|c| c.at), Some([250., 478.]));
    }

    #[test]
    fn a_stacked_child_resizes_and_turns_anchor_without_its_offset_moving() {
        let canvas = card();
        let parent = parent_frame(&canvas, "title", VIEW).unwrap();
        let title = canvas.find("title").unwrap();

        let edges = Edges {
            right: true,
            ..Edges::default()
        };
        let place = resized(
            title,
            &parent,
            &camera(),
            VIEW,
            [0., 0., 300., 24.],
            edges,
            [40., 0.],
            [10., 10.],
            Hold::of(&title.place, false, false),
            false,
        );
        assert_eq!(place.size[0], Length::Units(340.));
        assert_eq!(place.position, title.place.position);

        let anchored = with_anchor(title, &parent, Anchor::BottomRight);
        assert_eq!(anchored.anchor, Anchor::BottomRight);
        assert_eq!(anchored.position, title.place.position);
    }

    #[test]
    fn switching_a_stack_on_lays_out_and_off_keeps_everything_in_place() {
        let mut canvas = card();
        let stack = canvas.find("card").unwrap().stack;

        let before: Vec<Projected> = ["cover", "title", "artist"]
            .iter()
            .map(|id| on_screen(&canvas, id))
            .collect();
        assert!(set_stack(&mut canvas, "card", None, VIEW));
        assert!(canvas.find("card").unwrap().stack.is_none());
        for (id, was) in ["cover", "title", "artist"].iter().zip(&before) {
            assert!(same_corners(was, &on_screen(&canvas, id)), "{id}");
        }

        canvas.find_mut("title").unwrap().place.position.xy[0] = mixed(0.1, 5.);
        assert!(set_stack(&mut canvas, "card", stack, VIEW));
        let title = canvas.find("title").unwrap();
        assert_eq!(title.place.position.xy, [mixed(0., 0.), Length::Units(0.)]);
        assert!(same_corners(&before[1], &on_screen(&canvas, "title")));

        canvas.find_mut("title").unwrap().place.position.xy[0] = Length::Units(7.);
        let wider = Stack {
            gap: 40.,
            ..stack.unwrap()
        };
        assert!(set_stack(&mut canvas, "card", Some(wider), VIEW));
        assert_eq!(
            canvas.find("title").unwrap().place.position.xy[0],
            Length::Units(7.)
        );

        assert!(!set_stack(&mut canvas, "cover", stack, VIEW), "not a group");
    }

    #[test]
    fn moving_into_a_stack_lets_it_place_the_item_and_ungrouping_keeps_places() {
        let mut canvas = card();
        canvas
            .items
            .push(image("loose", [300., 200., 15.], [100., 50.]));

        assert!(move_into(
            &mut canvas,
            "loose",
            Some("card"),
            VIEW,
            MAX_DEPTH
        ));
        let loose = canvas.find("loose").unwrap();
        assert_eq!(loose.place.position.xy, [Length::Units(0.); 2]);
        assert!(parent_frame(&canvas, "loose", VIEW).unwrap().cell.is_some());

        let before: Vec<Projected> = ["cover", "title", "artist", "loose"]
            .iter()
            .map(|id| on_screen(&canvas, id))
            .collect();
        assert!(ungroup(&mut canvas, "card", VIEW));
        for (id, was) in ["cover", "title", "artist", "loose"].iter().zip(&before) {
            assert!(same_corners(was, &on_screen(&canvas, id)), "{id}");
        }
    }

    #[test]
    fn grouping_stacked_siblings_makes_one_entry_at_the_first_ones_slot() {
        let mut canvas = card();
        let ids = vec!["title".to_string(), "artist".to_string()];

        let made = group_many(&mut canvas, &ids, VIEW, MAX_DEPTH).expect("grouped");
        let Some(Content::Group { items }) = canvas.find("card").map(|c| &c.content) else {
            panic!("the card");
        };
        let order: Vec<&str> = items.iter().map(|item| item.id.as_str()).collect();
        assert_eq!(order, ["cover", made.as_str()]);

        let wrapper = canvas.find(&made).unwrap();
        assert_eq!(wrapper.place.position.xy, [Length::Units(0.); 2]);
        assert_eq!(wrapper.place.size_in([800., 600.]), [300., 68.]);
    }

    #[test]
    fn a_drag_along_a_stack_picks_the_slot_its_middle_has_crossed() {
        let canvas = card();
        let drag = StackDrag::at(&canvas, "cover", VIEW, true).expect("in a stack");
        assert_eq!(drag.along, 1);
        assert_eq!(
            drag.middles,
            [Some(256.), Some(76. + 380. + 12.), Some(76. + 424. + 12.)]
        );

        assert_eq!(drag.slot(100.), Some(0));
        assert_eq!(drag.slot(220.), Some(1));
        assert_eq!(drag.slot(400.), Some(2));

        let set = StackDrag::at(&canvas, "cover", VIEW, false).unwrap();
        assert_eq!(set.slot(400.), None);
        assert!(
            StackDrag::at(&canvas, "card", VIEW, true).is_none(),
            "not stacked"
        );

        let mut moved = canvas.clone();
        assert!(reorder(&mut moved, "cover", 2));
        assert!(!reorder(&mut moved, "cover", 2), "already there");
        let artist = parent_frame(&moved, "artist", VIEW).unwrap();
        assert_eq!(artist.cell.map(|c| c.at), Some([250., 120.]));
    }

    #[test]
    fn in_a_reversed_stack_a_drag_reads_the_list_the_other_way() {
        let mut canvas = card();
        canvas
            .find_mut("card")
            .unwrap()
            .stack
            .as_mut()
            .unwrap()
            .reverse = true;
        let drag = StackDrag::at(&canvas, "cover", VIEW, true).unwrap();

        assert_eq!(drag.sign, -1.);
        assert_eq!(drag.slot(-100.), Some(0));
        assert_eq!(drag.slot(-220.), Some(1));
        assert_eq!(drag.slot(-400.), Some(2));
    }

    fn growing_card() -> CanvasState {
        let mut canvas = card();
        let cover = canvas.find_mut("cover").unwrap();
        cover.place.size = [Length::Stage(1.), Length::Units(0.)];
        cover.place.grow = 1.;
        cover.place.margin = [0., 30.];
        canvas
    }

    #[test]
    fn a_grown_child_measures_and_drags_by_its_grown_box() {
        let canvas = growing_card();

        let cover = parent_frame(&canvas, "cover", VIEW).unwrap();
        let cell = cover.cell.unwrap();
        assert_eq!(cell.size, [482., 482.]);
        assert_eq!(cell.at, [159., 0.]);
        let title = parent_frame(&canvas, "title", VIEW).unwrap();
        assert_eq!(title.cell.unwrap().at, [250., 482. + 30. + 20.]);

        let drag = StackDrag::at(&canvas, "cover", VIEW, true).unwrap();
        assert_eq!(drag.middles[0], Some(241.));

        assert_eq!(held_by_growth(&canvas, "cover"), [true, true]);
        assert_eq!(held_by_growth(&canvas, "title"), [false, false]);
        let mut unlocked = canvas.clone();
        unlocked.find_mut("cover").unwrap().place.aspect = None;
        assert_eq!(held_by_growth(&unlocked, "cover"), [false, true]);
    }

    #[test]
    fn a_resize_across_a_grown_child_leaves_its_base_alone() {
        let mut canvas = growing_card();
        canvas.find_mut("cover").unwrap().place.aspect = None;
        let parent = parent_frame(&canvas, "cover", VIEW).unwrap();
        let cover = canvas.find("cover").unwrap();

        let place = resized(
            cover,
            &parent,
            &camera(),
            VIEW,
            [0., 0., 800., 482.],
            Edges {
                right: true,
                ..Edges::default()
            },
            [-80., 0.],
            [10., 10.],
            Hold::of(&cover.place, false, false),
            true,
        );
        assert_eq!(place.size, [Length::Stage(0.9), Length::Units(0.)]);
    }

    #[test]
    fn switching_a_stack_off_keeps_a_grown_child_at_its_grown_size() {
        let mut canvas = growing_card();
        let before = on_screen(&canvas, "cover");

        assert!(set_stack(&mut canvas, "card", None, VIEW));
        assert!(same_corners(&before, &on_screen(&canvas, "cover")));
    }

    #[test]
    fn a_slot_never_trades_places_with_a_sibling_that_takes_no_room() {
        let middles = [Some(10.), None, Some(50.), Some(90.)];

        assert_eq!(stack_slot(&middles, 2, 40.), 2);
        assert_eq!(stack_slot(&middles, 2, 20.), 2);

        assert_eq!(stack_slot(&middles, 2, 5.), 0);

        assert_eq!(stack_slot(&middles, 0, 70.), 2);
        assert_eq!(stack_slot(&middles, 0, 95.), 3);
    }

    // ── Linking, resizing from the middle and moving the anchor ──

    fn held(item: &CanvasItem, edges: Edges, delta: [f32; 2], hold: Hold) -> CanvasItem {
        let mut next = item.clone();
        next.place = resized(
            item,
            &stage(),
            &camera(),
            VIEW,
            screen_box(item),
            edges,
            delta,
            [10., 10.],
            hold,
            is_flat(&item.content),
        );
        next
    }

    fn drawn_ratio(item: &CanvasItem) -> f32 {
        let [left, top, right, bottom] = screen_box(item);
        (right - left) / (bottom - top)
    }

    fn middle_of(item: &CanvasItem) -> [f32; 2] {
        let [left, top, right, bottom] = screen_box(item);
        [(left + right) / 2., (top + bottom) / 2.]
    }

    const RIGHT: Edges = Edges::of(false, false, true, false);
    const BOTTOM_RIGHT: Edges = Edges::of(false, false, true, true);
    const TOP_LEFT: Edges = Edges::of(true, true, false, false);

    fn linked_grid() -> CanvasItem {
        let mut item = grid(
            "g",
            [60., -20., 0.],
            [Length::Units(400.), Length::Units(200.)],
        );
        item.place.linked = true;
        item
    }

    #[test]
    fn a_linked_handle_keeps_the_ratio_and_shift_frees_it() {
        let item = linked_grid();
        assert!(near(drawn_ratio(&item), 2.));

        for (edges, delta) in [
            (RIGHT, [100., 0.]),
            (BOTTOM_RIGHT, [100., 10.]),
            (TOP_LEFT, [-40., -90.]),
        ] {
            let next = held(&item, edges, delta, Hold::of(&item.place, false, false));
            assert!(
                near(drawn_ratio(&next), 2.),
                "{edges:?}: {}",
                drawn_ratio(&next)
            );
        }

        let freed = held(&item, RIGHT, [100., 0.], Hold::of(&item.place, true, false));
        assert_eq!(freed.place.size[1], Length::Units(200.));
        assert!(near(drawn_ratio(&freed), 2.5));

        let mut loose = item.clone();
        loose.place.linked = false;
        let free = held(
            &loose,
            RIGHT,
            [100., 0.],
            Hold::of(&loose.place, false, false),
        );
        assert_eq!(free.place.size[1], Length::Units(200.));
        let kept = held(
            &loose,
            RIGHT,
            [100., 0.],
            Hold::of(&loose.place, true, false),
        );
        assert!(near(drawn_ratio(&kept), 2.));
    }

    #[test]
    fn a_locked_shape_holds_its_ratio_whatever_the_link_or_shift_say() {
        let item = locked();
        for (linked, shift) in [(false, false), (false, true), (true, true)] {
            let mut place = item.place;
            place.linked = linked;
            let hold = Hold::of(&place, shift, false);
            assert!(hold.ratio, "linked {linked} shift {shift}");
        }
    }

    #[test]
    fn a_linked_drag_keeps_each_side_in_its_own_kind() {
        let mut item = grid("g", [0.; 3], [Length::Stage(0.25), Length::Units(200.)]);
        item.place.linked = true;
        let ratio = drawn_ratio(&item);

        let next = held(
            &item,
            BOTTOM_RIGHT,
            [80., 30.],
            Hold::of(&item.place, false, false),
        );
        assert_eq!(next.place.size[0].kind(), LengthKind::Stage);
        assert_eq!(next.place.size[1].kind(), LengthKind::Units);
        assert!(
            near(drawn_ratio(&next), ratio),
            "{} {ratio}",
            drawn_ratio(&next)
        );
    }

    #[test]
    fn alt_resizes_from_the_middle() {
        let item = grid(
            "g",
            [60., -20., 0.],
            [Length::Units(400.), Length::Units(200.)],
        );
        let middle = Hold {
            ratio: false,
            middle: true,
        };
        let at = middle_of(&item);
        let start = screen_box(&item);

        let next = held(&item, RIGHT, [50., 0.], middle);
        let after = screen_box(&next);
        assert!(near(after[2] - after[0], 500.), "{after:?}");
        assert!(near(after[3] - after[1], 200.));
        assert!(near(middle_of(&next)[0], at[0]) && near(middle_of(&next)[1], at[1]));
        assert!(near(after[0], start[0] - 50.), "the left edge moved too");

        let next = held(&item, TOP_LEFT, [-30., -20.], middle);
        let after = screen_box(&next);
        assert!(near(after[2] - after[0], 460.) && near(after[3] - after[1], 240.));
        assert!(near(middle_of(&next)[0], at[0]) && near(middle_of(&next)[1], at[1]));

        let squashed = held(&item, RIGHT, [-1000., 0.], middle);
        let after = screen_box(&squashed);
        assert!(near(after[2] - after[0], 10.), "the floor holds: {after:?}");
        assert!(near(middle_of(&squashed)[0], at[0]));

        let mut capped = item.clone();
        capped.place.max_size = [Some(450.), None];
        let next = held(&capped, RIGHT, [100., 0.], middle);
        let after = screen_box(&next);
        assert!(near(after[2] - after[0], 450.), "{after:?}");
        assert!(near(middle_of(&next)[0], at[0]));
    }

    #[test]
    fn alt_with_a_link_scales_about_the_middle_and_keeps_the_ratio() {
        let item = linked_grid();
        let at = middle_of(&item);

        for (edges, delta) in [(BOTTOM_RIGHT, [60., 0.]), (RIGHT, [-40., 0.])] {
            let next = held(&item, edges, delta, Hold::of(&item.place, false, true));
            assert!(near(drawn_ratio(&next), 2.), "{edges:?}");
            let now = middle_of(&next);
            assert!(
                near(now[0], at[0]) && near(now[1], at[1]),
                "{edges:?}: {now:?}"
            );
        }

        let next = held(&item, RIGHT, [50., 0.], Hold::of(&item.place, false, true));
        let after = screen_box(&next);
        assert!(near(after[2] - after[0], 500.), "{after:?}");
    }

    fn turned(anchor: Anchor, position: Position, size: [Length; 2]) -> CanvasItem {
        let mut item = image("a", [0.; 3], [0., 0.]);
        item.place.anchor = anchor;
        item.place.position = position;
        item.place.size = size;
        item.place.rotation = [10., 25., -15.];
        item.place.scale = 1.4;
        item
    }

    #[test]
    fn moving_the_anchor_snaps_to_the_nearest_spot_and_leaves_the_item_in_place() {
        let places = [
            (
                Position::units([40., -30., -60.]),
                [Length::Units(240.), Length::Units(120.)],
            ),
            (
                Position {
                    xy: [Length::Stage(0.1), mixed(-0.05, 12.)],
                    z: 30.,
                },
                [Length::Stage(0.2), mixed(0.1, 40.)],
            ),
        ];

        for (position, size) in places {
            for from in Anchor::ALL {
                let item = turned(from, position, size);
                let before = put(&item, &stage());

                for to in Anchor::ALL {
                    let spot = rox_canvas::quad_point(&before.corners, to.fraction()).unwrap();
                    let pointer = [spot[0] + 3., spot[1] - 2.];
                    assert_eq!(nearest_anchor(&before.corners, pointer), Some(to));

                    let mut moved = item.clone();
                    moved.place = with_anchor(&item, &stage(), to);
                    assert_eq!(moved.place.anchor, to);
                    assert_eq!(moved.place.position.xy[0].kind(), position.xy[0].kind());
                    assert!(
                        same_corners(&before, &put(&moved, &stage())),
                        "{from:?} to {to:?} with {size:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_groups_anchor_moves_without_moving_it_or_its_items() {
        let mut pic = image("pic", [120., -40., -100.], [300., 200.]);
        pic.place.rotation = [0., 20., 5.];
        let mut canvas = CanvasState {
            items: vec![pic],
            ..CanvasState::default()
        };
        let id = group(&mut canvas, "pic", VIEW, MAX_DEPTH).expect("groups");
        if let Some(group) = canvas.find_mut(&id) {
            group.place.rotation = [0., 0., 12.];
            group.place.scale = 0.8;
        }
        let before = on_screen(&canvas, "pic");

        for anchor in Anchor::ALL {
            let parent = parent_frame(&canvas, &id, VIEW).unwrap();
            let place = with_anchor(canvas.find(&id).unwrap(), &parent, anchor);
            canvas.find_mut(&id).unwrap().place = place;
            assert!(
                same_corners(&before, &on_screen(&canvas, "pic")),
                "{anchor:?}"
            );
        }
    }

    #[test]
    fn a_hugging_groups_anchor_moves_by_the_box_it_hugs() {
        let mut canvas = card();
        if let Some(card) = canvas.find_mut("card") {
            card.stack.as_mut().unwrap().hug = rox_canvas::StackHug::Both;
        }
        let before = on_screen(&canvas, "title");

        for anchor in [Anchor::TopLeft, Anchor::BottomRight, Anchor::Right] {
            let parent = parent_frame(&canvas, "card", VIEW).unwrap();
            let place = with_anchor(canvas.find("card").unwrap(), &parent, anchor);
            canvas.find_mut("card").unwrap().place = place;
            assert!(
                same_corners(&before, &on_screen(&canvas, "title")),
                "{anchor:?}"
            );
        }
    }

    #[test]
    fn a_linked_size_typed_in_the_inspector_measures_in_its_parent() {
        let mut pic = image("pic", [0.; 3], [200., 100.]);
        pic.place.size[0] = Length::Stage(0.5);
        pic.place.linked = true;
        let mut canvas = CanvasState {
            items: vec![pic],
            ..CanvasState::default()
        };
        let id = group(&mut canvas, "pic", VIEW, MAX_DEPTH).expect("groups");
        assert!(
            canvas.find(&id).unwrap().place.linked,
            "the group takes the item's box"
        );

        let inside = &mut canvas.find_mut("pic").unwrap().place;
        inside.size = [Length::Stage(0.5), Length::Units(60.)];
        inside.linked = true;

        let parent = parent_frame(&canvas, "pic", VIEW).unwrap();
        assert!(near(parent.size[0], 800.), "{:?}", parent.size);
        let place = canvas.find("pic").unwrap().place;
        let was = [0, 1].map(|axis| place.size[axis].resolve(parent.size[axis]));
        let size = place.linked_size(0, Length::Stage(0.25), parent.size);
        assert_eq!(size[1], Length::Units(was[1] / 2.));

        // The group itself links the same way against the stage.
        let mut group = canvas.find(&id).unwrap().place;
        group.linked = true;
        let stage = parent_frame(&canvas, &id, VIEW).unwrap();
        let ratio = group.size[0].resolve(stage.size[0]) / group.size[1].resolve(stage.size[1]);
        let size = group.linked_size(1, Length::Units(50.), stage.size);
        assert!(near(size[0].resolve(stage.size[0]) / 50., ratio));
    }

    // ── Pivots ──

    fn pivoted(
        anchor: Anchor,
        position: Position,
        size: [Length; 2],
        pivot: [f32; 2],
    ) -> CanvasItem {
        let mut item = turned(anchor, position, size);
        item.place.pivot = pivot;
        item
    }

    fn two_places() -> [(Position, [Length; 2]); 2] {
        [
            (
                Position::units([40., -30., -60.]),
                [Length::Units(240.), Length::Units(120.)],
            ),
            (
                Position {
                    xy: [Length::Stage(0.1), mixed(-0.05, 12.)],
                    z: 30.,
                },
                [Length::Stage(0.2), mixed(0.1, 40.)],
            ),
        ]
    }

    #[test]
    fn dragging_the_pivot_follows_the_pointer_and_leaves_the_item_in_place() {
        for (position, size) in two_places() {
            for anchor in [Anchor::TopLeft, Anchor::Center, Anchor::BottomRight] {
                let item = pivoted(anchor, position, size, [0.5, 0.5]);
                let before = put(&item, &stage());

                for want in [[0., 0.], [0.2, 0.7], [1., 0.35]] {
                    let pointer = rox_canvas::quad_point(&before.corners, want).unwrap();
                    let pivot = pivot_at(&before.corners, pointer, false).unwrap();
                    assert!(
                        near(pivot[0], want[0]) && near(pivot[1], want[1]),
                        "{pivot:?}"
                    );

                    let mut moved = item.clone();
                    moved.place = with_pivot(&item, &stage(), pivot);
                    assert_eq!(moved.place.position.xy[0].kind(), position.xy[0].kind());
                    assert!(
                        same_corners(&before, &put(&moved, &stage())),
                        "{anchor:?} to {want:?} with {size:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_snapped_pivot_takes_the_nearest_spot_and_a_free_one_stays_on_the_box() {
        let item = pivoted(
            Anchor::Center,
            Position::default(),
            [Length::Units(240.), Length::Units(120.)],
            [0.5, 0.5],
        );
        let corners = put(&item, &stage()).corners;

        for spot in Anchor::ALL {
            let at = rox_canvas::quad_point(&corners, spot.fraction()).unwrap();
            let pointer = [at[0] + 4., at[1] - 3.];
            assert_eq!(pivot_at(&corners, pointer, true), Some(spot.fraction()));
        }

        let outside = rox_canvas::quad_point(&corners, [1.6, -0.4]).unwrap();
        assert_eq!(pivot_at(&corners, outside, false), Some([1., 0.]));
    }

    #[test]
    fn moving_the_anchor_leaves_an_item_with_a_pivot_in_place() {
        for (position, size) in two_places() {
            for from in Anchor::ALL {
                let item = pivoted(from, position, size, [0.15, 0.85]);
                let before = put(&item, &stage());

                for to in Anchor::ALL {
                    let mut moved = item.clone();
                    moved.place = with_anchor(&item, &stage(), to);
                    assert!(
                        same_corners(&before, &put(&moved, &stage())),
                        "{from:?} to {to:?} with {size:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn grouping_and_ungrouping_keep_items_turned_about_their_pivots() {
        let mut pic = image("pic", [120., -40., -100.], [300., 200.]);
        pic.place.rotation = [10., 20., 5.];
        pic.place.scale = 1.3;
        pic.place.pivot = [0.9, 0.1];
        let mut other = image("other", [-200., 60., 40.], [120., 160.]);
        other.place.rotation = [0., -30., 15.];
        other.place.pivot = [0., 1.];
        let mut canvas = CanvasState {
            items: vec![pic, other],
            ..CanvasState::default()
        };
        let before = [on_screen(&canvas, "pic"), on_screen(&canvas, "other")];

        let id = group_many(
            &mut canvas,
            &["pic".into(), "other".into()],
            VIEW,
            MAX_DEPTH,
        )
        .expect("groups");
        if let Some(group) = canvas.find_mut(&id) {
            group.place.rotation = [0., 15., -10.];
            group.place.scale = 0.9;
            group.place.pivot = [0.2, 0.3];
        }
        let turned = [on_screen(&canvas, "pic"), on_screen(&canvas, "other")];
        assert!(
            !same_corners(&before[0], &turned[0]),
            "the group's turn reaches its items"
        );

        assert!(ungroup(&mut canvas, &id, VIEW));
        for (id, was) in ["pic", "other"].iter().zip(&turned) {
            let now = on_screen(&canvas, id);
            assert!(same_corners(was, &now), "{id}: {was:?} became {now:?}");
            assert_eq!(
                canvas.find(id).unwrap().place.pivot(),
                if *id == "pic" { [0.9, 0.1] } else { [0., 1.] }
            );
        }
    }

    #[test]
    fn a_groups_pivot_moves_without_moving_its_items() {
        let mut canvas = card();
        if let Some(card) = canvas.find_mut("card") {
            card.place.rotation = [0., 0., 18.];
            card.place.scale = 1.2;
        }

        for hug in [rox_canvas::StackHug::None, rox_canvas::StackHug::Both] {
            if let Some(card) = canvas.find_mut("card") {
                card.stack.as_mut().unwrap().hug = hug;
            }
            let before = on_screen(&canvas, "title");

            for pivot in [[0., 0.], [1., 0.4], [0.5, 0.5]] {
                let parent = parent_frame(&canvas, "card", VIEW).unwrap();
                let place = with_pivot(canvas.find("card").unwrap(), &parent, pivot);
                canvas.find_mut("card").unwrap().place = place;
                assert!(
                    same_corners(&before, &on_screen(&canvas, "title")),
                    "{hug:?} {pivot:?}"
                );
            }
        }
    }

    // ── Layer order ──

    fn flat_canvas(items: Vec<CanvasItem>) -> CanvasState {
        CanvasState {
            items,
            ..CanvasState::default()
        }
    }

    fn at_z(id: &str, z: f32) -> CanvasItem {
        image(id, [0., 0., z], [100., 100.])
    }

    fn group_of(id: &str, items: Vec<CanvasItem>) -> CanvasItem {
        CanvasItem {
            id: id.into(),
            content: Content::Group { items },
            ..CanvasItem::default()
        }
    }

    fn listed(canvas: &CanvasState) -> Vec<(&str, usize)> {
        layers(canvas, VIEW)
            .into_iter()
            .map(|(item, level)| (item.id.as_str(), level))
            .collect()
    }

    fn front_to_back(canvas: &CanvasState) -> Vec<&str> {
        listed(canvas).into_iter().map(|(id, _)| id).collect()
    }

    #[test]
    fn the_list_reads_frontmost_first_inside_every_group() {
        let canvas = flat_canvas(vec![
            at_z("back", -50.),
            group_of("g", vec![at_z("low", 0.), at_z("high", 20.)]),
            at_z("tied", 0.),
            at_z("front", 40.),
        ]);

        assert_eq!(
            listed(&canvas),
            [
                ("front", 0),
                ("tied", 0),
                ("g", 0),
                ("high", 1),
                ("low", 1),
                ("back", 0),
            ],
            "a tie paints later in the list, so it lists higher"
        );
    }

    #[test]
    fn a_tied_row_moves_by_its_place_in_the_list_and_keeps_its_depth() {
        let mut canvas = flat_canvas(vec![at_z("a", 0.), at_z("b", 0.), at_z("c", 0.)]);
        assert_eq!(front_to_back(&canvas), ["c", "b", "a"]);

        assert!(layer_beside(
            &mut canvas,
            "a",
            "b",
            Side::Front,
            VIEW,
            MAX_DEPTH
        ));
        assert_eq!(front_to_back(&canvas), ["c", "a", "b"]);
        assert!(canvas.items.iter().all(|item| item.place.position.z == 0.));

        assert!(layer_beside(
            &mut canvas,
            "c",
            "b",
            Side::Back,
            VIEW,
            MAX_DEPTH
        ));
        assert_eq!(front_to_back(&canvas), ["a", "b", "c"]);

        assert!(
            !layer_beside(&mut canvas, "a", "b", Side::Front, VIEW, MAX_DEPTH),
            "already there"
        );
        assert!(!layer_beside(
            &mut canvas,
            "a",
            "a",
            Side::Back,
            VIEW,
            MAX_DEPTH
        ));
    }

    #[test]
    fn a_row_dropped_between_depths_takes_one_between_them() {
        let mut canvas = flat_canvas(vec![at_z("a", 0.), at_z("b", 20.), at_z("c", 40.)]);

        assert!(layer_beside(
            &mut canvas,
            "c",
            "a",
            Side::Front,
            VIEW,
            MAX_DEPTH
        ));
        assert_eq!(front_to_back(&canvas), ["b", "c", "a"]);
        assert!(near(canvas.find("c").unwrap().place.position.z, 10.));

        assert!(layer_beside(
            &mut canvas,
            "a",
            "b",
            Side::Front,
            VIEW,
            MAX_DEPTH
        ));
        assert_eq!(front_to_back(&canvas), ["a", "b", "c"], "to the very front");
        assert!(near(
            canvas.find("a").unwrap().place.position.z,
            20. + DEPTH_STEP
        ));

        assert!(layer_beside(
            &mut canvas,
            "a",
            "c",
            Side::Back,
            VIEW,
            MAX_DEPTH
        ));
        assert_eq!(front_to_back(&canvas), ["b", "c", "a"], "to the very back");
        assert!(near(
            canvas.find("a").unwrap().place.position.z,
            10. - DEPTH_STEP
        ));
    }

    #[test]
    fn a_row_dropped_between_a_tie_meets_it_and_slots_in_by_index() {
        let mut canvas = flat_canvas(vec![at_z("a", 0.), at_z("b", 0.), at_z("c", 30.)]);

        assert!(layer_beside(
            &mut canvas,
            "c",
            "a",
            Side::Front,
            VIEW,
            MAX_DEPTH
        ));
        assert_eq!(front_to_back(&canvas), ["b", "c", "a"]);
        assert!(near(canvas.find("c").unwrap().place.position.z, 0.));
        let order: Vec<&str> = canvas.items.iter().map(|item| item.id.as_str()).collect();
        assert_eq!(order, ["a", "c", "b"]);
    }

    #[test]
    fn inside_a_group_rows_reorder_among_their_own_siblings() {
        let mut canvas = flat_canvas(vec![
            at_z("out", 0.),
            group_of("g", vec![at_z("x", 0.), at_z("y", 0.), at_z("z", 0.)]),
        ]);
        assert_eq!(front_to_back(&canvas), ["g", "z", "y", "x", "out"]);

        assert!(layer_beside(
            &mut canvas,
            "x",
            "z",
            Side::Front,
            VIEW,
            MAX_DEPTH
        ));
        assert_eq!(front_to_back(&canvas), ["g", "x", "z", "y", "out"]);
        assert_eq!(
            path_to(&canvas.items, "x"),
            Some(vec!["g".into(), "x".into()])
        );
    }

    #[test]
    fn a_row_dropped_beside_one_in_another_group_moves_there_and_stays_put() {
        // Depths that already fit both times, so the item never has to change its z.
        let mut pic = image("pic", [120., -40., -30.], [300., 200.]);
        pic.place.rotation = [0., 0., 10.];
        let turned = CanvasItem {
            place: Place {
                position: Position::units([250., -60., 0.]),
                rotation: [0., 0., 20.],
                ..Place::default()
            },
            ..group_of("g", vec![at_z("x", -50.), at_z("y", 0.)])
        };
        let mut canvas = flat_canvas(vec![pic, turned]);
        assert_eq!(front_to_back(&canvas), ["g", "y", "x", "pic"]);
        let before = on_screen(&canvas, "pic");

        assert!(layer_beside(
            &mut canvas,
            "pic",
            "x",
            Side::Front,
            VIEW,
            MAX_DEPTH
        ));
        assert_eq!(front_to_back(&canvas), ["g", "y", "pic", "x"]);
        assert!(same_corners(&before, &on_screen(&canvas, "pic")));

        assert!(layer_beside(
            &mut canvas,
            "pic",
            "g",
            Side::Back,
            VIEW,
            MAX_DEPTH
        ));
        assert_eq!(front_to_back(&canvas), ["g", "y", "x", "pic"]);
        assert!(same_corners(&before, &on_screen(&canvas, "pic")));
    }

    #[test]
    fn a_group_never_lands_beside_its_own_children() {
        let mut canvas = flat_canvas(vec![group_of("g", vec![at_z("x", 0.)]), at_z("a", 0.)]);
        let before = canvas.clone();

        assert!(!layer_beside(
            &mut canvas,
            "g",
            "x",
            Side::Front,
            VIEW,
            MAX_DEPTH
        ));
        assert_eq!(canvas, before);
    }

    #[test]
    fn a_reorder_is_one_undo_step() {
        let mut canvas = flat_canvas(vec![at_z("a", 0.), at_z("b", 20.), at_z("c", 40.)]);
        let mut undo = History::default();

        let before = canvas.clone();
        assert!(layer_beside(
            &mut canvas,
            "c",
            "a",
            Side::Back,
            VIEW,
            MAX_DEPTH
        ));
        undo.record(before.clone(), canvas.clone(), None, Instant::now());
        assert_eq!(front_to_back(&canvas), ["b", "a", "c"]);

        let back = undo.undo().expect("one step");
        assert_eq!(back, before);
        assert_eq!(front_to_back(&back), ["c", "b", "a"]);
    }

    #[test]
    fn a_slot_keeps_a_depth_that_already_fits() {
        assert_eq!(layer_slot(&[0., 10., 20.], 0, 0), None, "already there");
        assert_eq!(layer_slot(&[0., 0., 0.], 0, 2), Some((0., 2)));
        assert_eq!(layer_slot(&[0., 0., 0.], 2, 0), Some((0., 0)));
        assert_eq!(layer_slot(&[0., 10., 20.], 0, 1), Some((15., 0)));
        assert_eq!(layer_slot(&[4.], 0, 0), None);
    }
}
