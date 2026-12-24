use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::mat::Mat4;
use crate::place::shaped;
use crate::project::Frame;
use crate::state::{CanvasItem, Content, Place};

const SLACK: f32 = 1e-3;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stack {
    pub axis: StackAxis,
    pub gap: f32,
    pub align: StackAlign,
    pub justify: StackJustify,
    #[serde(skip_serializing_if = "no_padding")]
    pub padding: [f32; 4],
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub reverse: bool,
    #[serde(skip_serializing_if = "StackHug::is_none")]
    pub hug: StackHug,
}

impl Default for Stack {
    fn default() -> Self {
        Stack {
            axis: StackAxis::Y,
            gap: 0.,
            align: StackAlign::Start,
            justify: StackJustify::Start,
            padding: [0.; 4],
            reverse: false,
            hug: StackHug::None,
        }
    }
}

impl Stack {
    pub fn pads(&self) -> [f32; 4] {
        self.padding
            .map(|p| if p.is_finite() { p.max(0.) } else { 0. })
    }

    pub fn inner(&self, group: [f32; 2]) -> [f32; 2] {
        let [left, top, right, bottom] = self.pads();
        [
            (group[0] - left - right).max(0.),
            (group[1] - top - bottom).max(0.),
        ]
    }

    pub fn hugs(&self, axis: usize) -> bool {
        match self.hug {
            StackHug::None => false,
            StackHug::Along => axis == self.axis.along(),
            StackHug::Across => axis == self.axis.across(),
            StackHug::Both => true,
        }
    }

    fn measure(&self, group: [f32; 2]) -> [f32; 2] {
        let mut inner = self.inner(group);
        for (axis, side) in inner.iter_mut().enumerate() {
            if self.hugs(axis) {
                *side = 0.;
            }
        }
        inner
    }

    pub fn inner_frame(&self, frame: &Frame) -> Frame {
        let [left, top, ..] = self.pads();
        Frame {
            transform: frame.transform * Mat4::translate([left, top, 0.]),
            size: self.inner(frame.size),
            ..*frame
        }
    }
}

fn no_padding(padding: &[f32; 4]) -> bool {
    *padding == [0.; 4]
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StackAxis {
    X,
    #[default]
    Y,
}

impl StackAxis {
    pub fn along(self) -> usize {
        match self {
            StackAxis::X => 0,
            StackAxis::Y => 1,
        }
    }

    pub fn across(self) -> usize {
        1 - self.along()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StackHug {
    #[default]
    None,
    Along,
    Across,
    Both,
}

impl StackHug {
    fn is_none(&self) -> bool {
        *self == StackHug::None
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StackAlign {
    #[default]
    Start,
    Center,
    End,
}

impl StackAlign {
    fn share(self) -> f32 {
        match self {
            StackAlign::Start => 0.,
            StackAlign::Center => 0.5,
            StackAlign::End => 1.,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StackJustify {
    #[default]
    Start,
    Center,
    End,
    Between,
}

impl StackJustify {
    fn share(self) -> f32 {
        match self {
            StackJustify::Start | StackJustify::Between => 0.,
            StackJustify::Center => 0.5,
            StackJustify::End => 1.,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StackCell {
    pub at: [f32; 2],
    pub size: [f32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry {
    pub size: [f32; 2],
    pub presence: f32,
    pub grow: f32,
    pub margin: [f32; 2],
    pub align: Option<StackAlign>,
    pub space: [f32; 2],
    pub most: f32,
    pub aspect: Option<f32>,
    pub fill: bool,
}

impl Entry {
    pub fn sized(size: [f32; 2]) -> Entry {
        Entry {
            size,
            presence: 1.,
            grow: 0.,
            margin: [0.; 2],
            align: None,
            space: size,
            most: f32::INFINITY,
            aspect: None,
            fill: false,
        }
    }

    fn grown(&self, along: usize, length: f32) -> [f32; 2] {
        let length = length.min(self.most).max(self.size[along]);
        let Some(aspect) = self.aspect else {
            let mut size = self.size;
            size[along] = length;
            return size;
        };

        let mut space = self.space;
        space[along] = length;
        if !(space[0] > 0. && space[1] > 0.) {
            return self.size;
        }

        let fit = shaped(space, aspect, self.fill);
        if fit[along] < self.size[along] {
            self.size
        } else {
            fit
        }
    }
}

pub fn cells(stack: &Stack, group: [f32; 2], entries: &[Entry]) -> (Vec<StackCell>, f32) {
    let along = stack.axis.along();
    let across = stack.axis.across();
    let inner = stack.inner(group);
    let gap = finite(stack.gap);

    let presences: Vec<f32> = entries.iter().map(|e| presence(e.presence)).collect();
    let margins: Vec<[f32; 2]> = entries.iter().map(|e| e.margin.map(finite)).collect();

    let mut ahead = 0f32;
    let gap_count: f32 = presences
        .iter()
        .map(|&p| {
            let share = p * ahead.min(1.);
            ahead += p;
            share
        })
        .sum();

    let fixed: f32 = entries
        .iter()
        .zip(&presences)
        .zip(&margins)
        .map(|((entry, p), m)| p * (m[0] + entry.size[along] + m[1]))
        .sum::<f32>()
        + gap * gap_count;

    let mut sizes: Vec<[f32; 2]> = entries.iter().map(|e| e.size).collect();
    if inner[along] - fixed > 0. {
        grow(entries, &presences, along, inner[along] - fixed, &mut sizes);
    }

    // Keep this summing order: a plain stack must land on exactly the same floats.
    let lay = |spread: f32| {
        let mut starts = Vec::with_capacity(entries.len());
        let mut cursor = 0f32;
        let mut ahead = 0f32;
        for (ix, size) in sizes.iter().enumerate() {
            let (p, m) = (presences[ix], margins[ix]);
            cursor += gap * p * ahead.min(1.);
            if spread != 0. {
                cursor += spread * p * ahead.min(1.);
            }
            cursor += m[0] * p;

            starts.push(cursor + (p - 1.) * size[along] / 2.);

            cursor += size[along] * p;
            cursor += m[1] * p;
            ahead += p;
        }
        (starts, cursor)
    };

    let (mut starts, mut run) = lay(0.);
    let left = inner[along] - run;
    let lead = match stack.justify {
        StackJustify::Between => {
            if left > 0. && gap_count > 0. {
                (starts, run) = lay(left / gap_count);
            }
            0.
        }
        justify => justify.share() * left,
    };

    let mut cells: Vec<StackCell> = entries
        .iter()
        .zip(starts)
        .zip(&sizes)
        .map(|((entry, start), &size)| {
            let mut at = [0.; 2];
            at[along] = lead + start;
            let align = entry.align.unwrap_or(stack.align);
            at[across] = align.share() * (inner[across] - size[across]);
            StackCell { at, size }
        })
        .collect();

    if stack.reverse {
        for cell in &mut cells {
            cell.at[along] = inner[along] - cell.at[along] - cell.size[along];
        }
    }

    (cells, run)
}

fn grow(entries: &[Entry], presences: &[f32], along: usize, room: f32, sizes: &mut [[f32; 2]]) {
    let weight = |ix: usize| {
        let grow = entries[ix].grow;
        if grow.is_finite() && grow > 0. {
            grow
        } else {
            0.
        }
    };
    let taken = |ix: usize, size: [f32; 2]| presences[ix] * (size[along] - entries[ix].size[along]);

    let mut open: Vec<usize> = (0..entries.len())
        .filter(|&ix| presences[ix] > 0. && weight(ix) > 0.)
        .collect();
    let mut pool = room;

    while !open.is_empty() && pool > 0. {
        let total: f32 = open.iter().map(|&ix| presences[ix] * weight(ix)).sum();
        if total <= 0. {
            break;
        }

        let offers: Vec<(usize, f32, [f32; 2])> = open
            .iter()
            .map(|&ix| {
                let offer = entries[ix].size[along] + (pool * weight(ix) / total).min(pool);
                (ix, offer, entries[ix].grown(along, offer))
            })
            .collect();

        // A covering child can need more than its offer to reach across. It takes that first, so
        // the others share only what's left.
        let over = |(_, offer, size): &&(usize, f32, [f32; 2])| size[along] > offer + SLACK;
        let under = |(_, offer, size): &&(usize, f32, [f32; 2])| size[along] < offer - SLACK;
        let mut settled: Vec<&(usize, f32, [f32; 2])> = offers.iter().filter(over).collect();
        if settled.is_empty() {
            settled = offers.iter().filter(under).collect();
        }
        if settled.is_empty() {
            for &(ix, _, size) in &offers {
                sizes[ix] = size;
            }
            break;
        }

        for &&(ix, _, size) in &settled {
            sizes[ix] = size;
            pool -= taken(ix, size);
            open.retain(|&other| other != ix);
        }
    }
}

pub fn entries(
    stack: &Stack,
    children: &[CanvasItem],
    group: [f32; 2],
    mut presence: impl FnMut(&CanvasItem) -> f32,
) -> Vec<Entry> {
    entries_with(stack, children, group, &mut presence)
}

fn entries_with(
    stack: &Stack,
    children: &[CanvasItem],
    group: [f32; 2],
    presence: &mut dyn FnMut(&CanvasItem) -> f32,
) -> Vec<Entry> {
    let inner = stack.measure(group);
    let along = stack.axis.along();

    children
        .iter()
        .map(|child| {
            let place = &child.place;
            Entry {
                size: hugged(child, place.size_in(inner), presence),
                presence: presence(child),
                grow: place.grow,
                margin: place.margin,
                align: place.align_self,
                space: place.space_in(inner),
                most: place.max_size[along].unwrap_or(f32::INFINITY),
                aspect: place.aspect(),
                fill: place.fill,
            }
        })
        .collect()
}

pub fn hugged(
    item: &CanvasItem,
    size: [f32; 2],
    presence: &mut dyn FnMut(&CanvasItem) -> f32,
) -> [f32; 2] {
    match (&item.stack, &item.content) {
        (Some(stack), Content::Group { items }) => {
            hugged_with(stack, &item.place, items, size, presence)
        }
        _ => size,
    }
}

pub fn hugged_with(
    stack: &Stack,
    place: &Place,
    children: &[CanvasItem],
    size: [f32; 2],
    presence: &mut dyn FnMut(&CanvasItem) -> f32,
) -> [f32; 2] {
    if stack.hug == StackHug::None {
        return size;
    }

    let along = stack.axis.along();
    let across = stack.axis.across();
    let [left, top, right, bottom] = stack.pads();
    let pads = [left + right, top + bottom];

    let mut probe = size;
    for (axis, side) in probe.iter_mut().enumerate() {
        if stack.hugs(axis) {
            *side = pads[axis];
        }
    }
    let entries = entries_with(stack, children, probe, presence);

    let mut out = size;
    if stack.hugs(along) {
        let (_, run) = cells(stack, probe, &entries);
        out[along] = place.limited(along, run + pads[along]);
    }
    if stack.hugs(across) {
        let widest = entries
            .iter()
            .map(|entry| self::presence(entry.presence) * entry.size[across])
            .fold(0f32, f32::max);
        out[across] = place.limited(across, widest + pads[across]);
    }
    out
}

pub fn hug_frame(
    stack: &Stack,
    place: &Place,
    children: &[CanvasItem],
    parent: &Frame,
    presence: &mut dyn FnMut(&CanvasItem) -> f32,
) -> Frame {
    if parent.cell.is_some() || stack.hug == StackHug::None {
        return *parent;
    }

    let size = hugged_with(stack, place, children, place.size_in(parent.size), presence);
    let [fx, fy] = place.anchor.fraction();
    let at = [
        fx * (parent.size[0] - size[0]),
        fy * (parent.size[1] - size[1]),
    ];
    parent.at_cell(StackCell { at, size })
}

pub fn shown(child: &CanvasItem) -> f32 {
    if child.visible { 1. } else { 0. }
}

fn presence(p: f32) -> f32 {
    if p.is_nan() { 0. } else { p.clamp(0., 1.) }
}

fn finite(n: f32) -> f32 {
    if n.is_finite() { n } else { 0. }
}

pub(crate) fn lenient_stack<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Stack>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    if value.is_null() {
        return Ok(None);
    }

    match Stack::deserialize(value) {
        Ok(stack) => Ok(Some(stack)),
        Err(e) => {
            log::warn!("canvas: dropping a stack that doesn't parse: {e}");
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::state::{Content, Length, Place};

    fn column(gap: f32, align: StackAlign, justify: StackJustify) -> Stack {
        Stack {
            gap,
            align,
            justify,
            ..Stack::default()
        }
    }

    fn entry(w: f32, h: f32) -> Entry {
        Entry::sized([w, h])
    }

    fn growing(w: f32, h: f32, weight: f32) -> Entry {
        Entry {
            grow: weight,
            ..entry(w, h)
        }
    }

    fn near(a: [f32; 2], b: [f32; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3
    }

    fn ats(cells: &[StackCell]) -> Vec<[f32; 2]> {
        cells.iter().map(|cell| cell.at).collect()
    }

    fn sizes(cells: &[StackCell]) -> Vec<[f32; 2]> {
        cells.iter().map(|cell| cell.size).collect()
    }

    #[test]
    fn a_column_runs_down_with_its_gaps_from_the_top() {
        let stack = column(10., StackAlign::Start, StackJustify::Start);
        let (cells, run) = super::cells(
            &stack,
            [400., 600.],
            &[entry(100., 50.), entry(200., 20.), entry(50., 30.)],
        );

        assert_eq!(ats(&cells), [[0., 0.], [0., 60.], [0., 90.]]);
        assert_eq!(sizes(&cells), [[100., 50.], [200., 20.], [50., 30.]]);
        assert_eq!(run, 120.);
    }

    #[test]
    fn centred_both_ways_the_block_sits_in_the_middle() {
        let stack = column(10., StackAlign::Center, StackJustify::Center);
        let (cells, run) =
            super::cells(&stack, [400., 600.], &[entry(100., 50.), entry(200., 20.)]);

        assert_eq!(run, 80.);
        assert_eq!(ats(&cells), [[150., 260.], [100., 320.]]);
    }

    #[test]
    fn a_row_runs_along_x_and_ends_at_the_far_side() {
        let stack = Stack {
            axis: StackAxis::X,
            gap: 5.,
            align: StackAlign::End,
            justify: StackJustify::End,
            ..Stack::default()
        };
        let (cells, run) = super::cells(&stack, [300., 100.], &[entry(40., 10.), entry(60., 100.)]);

        assert_eq!(run, 105.);
        assert_eq!(ats(&cells), [[195., 90.], [240., 0.]]);
    }

    #[test]
    fn a_hidden_child_takes_no_room_and_no_gap() {
        let stack = column(10., StackAlign::Start, StackJustify::Start);
        let mut hidden = entry(100., 50.);
        hidden.presence = 0.;

        let (cells, run) = super::cells(&stack, [400., 600.], &[hidden, entry(80., 20.)]);
        assert_eq!(cells[1].at, [0., 0.]);
        assert_eq!(run, 20.);

        let (cells, run) = super::cells(
            &stack,
            [400., 600.],
            &[entry(80., 20.), hidden, entry(80., 20.)],
        );
        assert_eq!(cells[2].at, [0., 30.]);
        assert_eq!(run, 50.);
    }

    #[test]
    fn a_child_easing_out_shrinks_in_place_and_its_neighbours_close_up() {
        let stack = column(10., StackAlign::Start, StackJustify::Start);
        let mut fading = entry(100., 40.);
        fading.presence = 0.5;

        let (cells, run) = super::cells(
            &stack,
            [400., 600.],
            &[entry(80., 20.), fading, entry(80., 20.)],
        );

        assert!(near(cells[1].at, [0., 15.]), "{cells:?}");
        assert!(near(cells[2].at, [0., 55.]), "{cells:?}");
        assert_eq!(run, 75.);

        fading.presence = f32::NAN;
        let (_, run) = super::cells(&stack, [400., 600.], &[entry(80., 20.), fading]);
        assert_eq!(run, 20.);
        fading.presence = 7.;
        let (_, run) = super::cells(&stack, [400., 600.], &[entry(80., 20.), fading]);
        assert_eq!(run, 70.);
    }

    #[test]
    fn a_run_longer_than_its_group_overflows_without_shrinking() {
        let stack = column(0., StackAlign::Start, StackJustify::Center);
        let (cells, run) = super::cells(&stack, [100., 100.], &[entry(10., 80.), entry(10., 80.)]);

        assert_eq!(run, 160.);
        assert_eq!(ats(&cells), [[0., -30.], [0., 50.]]);
    }

    #[test]
    fn one_growing_child_takes_all_the_room_left() {
        let stack = column(10., StackAlign::Start, StackJustify::Center);
        let (cells, run) = super::cells(
            &stack,
            [400., 600.],
            &[entry(100., 50.), growing(100., 40., 1.), entry(100., 30.)],
        );

        assert_eq!(cells[1].size, [100., 500.]);
        assert_eq!(ats(&cells), [[0., 0.], [0., 60.], [0., 570.]]);
        assert_eq!(run, 600.);
    }

    #[test]
    fn growing_children_share_by_weight() {
        let stack = column(0., StackAlign::Start, StackJustify::Start);
        let (cells, run) = super::cells(
            &stack,
            [400., 600.],
            &[
                growing(100., 0., 1.),
                growing(100., 0., 2.),
                entry(100., 300.),
            ],
        );

        assert!(near(cells[0].size, [100., 100.]), "{cells:?}");
        assert!(near(cells[1].size, [100., 200.]), "{cells:?}");
        assert!(near(cells[2].at, [0., 300.]), "{cells:?}");
        assert!((run - 600.).abs() < 1e-3);

        let (cells, _) = super::cells(
            &stack,
            [400., 600.],
            &[
                growing(100., 100., 1.),
                growing(100., 0., 1.),
                entry(100., 300.),
            ],
        );
        assert!(near(cells[0].size, [100., 200.]), "{cells:?}");
        assert!(near(cells[1].size, [100., 100.]), "{cells:?}");
    }

    #[test]
    fn a_child_at_its_maximum_passes_the_rest_on() {
        let stack = column(0., StackAlign::Start, StackJustify::End);
        let capped = Entry {
            most: 120.,
            ..growing(100., 20., 1.)
        };
        let (cells, run) = super::cells(
            &stack,
            [400., 600.],
            &[capped, growing(100., 20., 1.), entry(100., 60.)],
        );

        assert!(near(cells[0].size, [100., 120.]), "{cells:?}");
        assert!(near(cells[1].size, [100., 420.]), "{cells:?}");
        assert!((run - 600.).abs() < 1e-3);

        let (cells, run) = super::cells(&stack, [400., 600.], &[capped, entry(100., 60.)]);
        assert_eq!(cells[0].size, [100., 120.]);
        assert_eq!(run, 180.);
        assert_eq!(cells[0].at, [0., 420.]);
    }

    #[test]
    fn a_locked_shape_grows_into_the_largest_box_the_room_allows() {
        let cover = |width: f32| Entry {
            size: [width, 0.],
            space: [width, 0.],
            most: 540.,
            aspect: Some(1.),
            ..growing(width, 0., 1.)
        };
        let stack = column(0., StackAlign::Center, StackJustify::Center);

        let (cells, _) = super::cells(&stack, [500., 500.], &[cover(480.), entry(400., 200.)]);
        assert!(near(cells[0].size, [300., 300.]), "{cells:?}");
        assert!(near(cells[0].at, [100., 0.]), "{cells:?}");

        let (cells, run) = super::cells(&stack, [500., 1200.], &[cover(480.), entry(400., 200.)]);
        assert!(near(cells[0].size, [480., 480.]), "{cells:?}");
        assert!((run - 680.).abs() < 1e-3);
        assert!(near(cells[0].at, [10., 260.]), "{cells:?}");

        let (cells, _) = super::cells(&stack, [2000., 2000.], &[cover(1900.), entry(400., 200.)]);
        assert!(near(cells[0].size, [540., 540.]), "{cells:?}");

        let (cells, _) = super::cells(
            &stack,
            [500., 1200.],
            &[cover(480.), growing(400., 100., 1.)],
        );
        assert!(near(cells[0].size, [480., 480.]), "{cells:?}");
        assert!(near(cells[1].size, [400., 720.]), "{cells:?}");
    }

    #[test]
    fn nothing_grows_when_the_children_already_overflow() {
        let stack = column(0., StackAlign::Start, StackJustify::Start);
        let (cells, run) = super::cells(
            &stack,
            [100., 100.],
            &[growing(10., 30., 1.), entry(10., 90.)],
        );

        assert_eq!(cells[0].size, [10., 30.]);
        assert_eq!(run, 120.);
    }

    #[test]
    fn a_hidden_grower_takes_nothing_and_a_fading_one_keeps_its_box() {
        let stack = column(0., StackAlign::Start, StackJustify::Start);
        let mut hidden = growing(100., 0., 1.);
        hidden.presence = 0.;
        let (cells, _) = super::cells(
            &stack,
            [400., 600.],
            &[hidden, growing(100., 0., 1.), entry(100., 200.)],
        );
        assert!(near(cells[1].size, [100., 400.]), "{cells:?}");

        hidden.presence = 0.5;
        let (cells, run) = super::cells(&stack, [400., 600.], &[hidden, entry(100., 200.)]);
        assert!(near(cells[0].size, [100., 400.]), "{cells:?}");
        assert!((run - 400.).abs() < 1e-3);
    }

    #[test]
    fn margins_add_to_the_gap_and_go_with_a_hidden_child() {
        let stack = column(10., StackAlign::Start, StackJustify::Start);
        let mut spaced = entry(100., 40.);
        spaced.margin = [12., 20.];
        let (cells, run) = super::cells(
            &stack,
            [400., 600.],
            &[entry(100., 30.), spaced, entry(100., 30.)],
        );

        assert_eq!(ats(&cells), [[0., 0.], [0., 52.], [0., 122.]]);
        assert_eq!(run, 152.);

        let padded = entry(100., 72.);
        let (baked, baked_run) = super::cells(
            &stack,
            [400., 600.],
            &[entry(100., 30.), padded, entry(100., 30.)],
        );
        assert_eq!(baked[2].at, cells[2].at);
        assert_eq!(baked_run, run);

        spaced.presence = 0.;
        let (cells, run) = super::cells(
            &stack,
            [400., 600.],
            &[entry(100., 30.), spaced, entry(100., 30.)],
        );
        assert_eq!(cells[2].at, [0., 40.]);
        assert_eq!(run, 70.);

        let mut first = entry(100., 30.);
        first.margin = [8., 0.];
        let (cells, _) = super::cells(&stack, [400., 600.], &[first]);
        assert_eq!(cells[0].at, [0., 8.]);
    }

    #[test]
    fn between_spreads_whats_left_and_growth_leaves_it_nothing() {
        let stack = column(10., StackAlign::Start, StackJustify::Between);
        let (cells, run) = super::cells(
            &stack,
            [400., 600.],
            &[entry(100., 50.), entry(100., 50.), entry(100., 50.)],
        );
        assert_eq!(ats(&cells), [[0., 0.], [0., 275.], [0., 550.]]);
        assert_eq!(run, 600.);

        let (cells, _) = super::cells(
            &stack,
            [400., 600.],
            &[entry(100., 50.), growing(100., 50., 1.), entry(100., 50.)],
        );
        assert_eq!(ats(&cells), [[0., 0.], [0., 60.], [0., 550.]]);

        let (cells, _) = super::cells(&stack, [400., 600.], &[entry(100., 50.)]);
        assert_eq!(cells[0].at, [0., 0.]);
        let (cells, _) = super::cells(&stack, [400., 60.], &[entry(100., 50.), entry(100., 50.)]);
        assert_eq!(ats(&cells), [[0., 0.], [0., 60.]]);
    }

    #[test]
    fn a_child_can_sit_across_on_its_own() {
        let stack = column(0., StackAlign::Start, StackJustify::Start);
        let mut right = entry(100., 50.);
        right.align = Some(StackAlign::End);
        let (cells, _) = super::cells(&stack, [400., 600.], &[entry(100., 50.), right]);

        assert_eq!(ats(&cells), [[0., 0.], [300., 50.]]);
    }

    #[test]
    fn padding_keeps_the_children_inside_it() {
        let stack = Stack {
            padding: [10., 20., 30., 40.],
            ..column(0., StackAlign::End, StackJustify::End)
        };
        assert_eq!(stack.inner([400., 600.]), [360., 540.]);

        let (cells, run) = super::cells(&stack, [400., 600.], &[entry(100., 40.)]);
        assert_eq!(cells[0].at, [260., 500.]);
        assert_eq!(run, 40.);

        let half = child(Place {
            size: [Length::Stage(0.5), Length::Stage(0.5)],
            ..Place::default()
        });
        let entries = super::entries(&stack, &[half], [400., 600.], shown);
        assert_eq!(entries[0].size, [180., 270.]);

        let odd = Stack {
            padding: [-5., f32::NAN, 500., 0.],
            ..Stack::default()
        };
        assert_eq!(odd.pads(), [0., 0., 500., 0.]);
        assert_eq!(odd.inner([400., 600.]), [0., 600.]);
    }

    #[test]
    fn padding_moves_the_childrens_frame_in() {
        let stack = Stack {
            padding: [10., 20., 30., 40.],
            ..Stack::default()
        };
        let frame = Frame {
            transform: Mat4::translate([100., 0., 0.]),
            size: [400., 600.],
            opacity: 1.,
            k: 1.,
            rest: 1.,
            cell: None,
        };
        let inner = stack.inner_frame(&frame);

        assert_eq!(inner.size, [360., 540.]);
        assert_eq!(inner.transform.point([0., 0., 0.]), [110., 20., 0.]);
    }

    #[test]
    fn reversed_the_first_child_sits_at_the_far_end() {
        let stack = Stack {
            reverse: true,
            ..column(10., StackAlign::Start, StackJustify::Start)
        };
        let (cells, run) =
            super::cells(&stack, [400., 600.], &[entry(100., 50.), entry(100., 30.)]);

        assert_eq!(ats(&cells), [[0., 550.], [0., 510.]]);
        assert_eq!(run, 90.);
    }

    fn child(place: Place) -> CanvasItem {
        CanvasItem {
            place,
            content: Content::Image {
                asset: "a".into(),
                fit: Default::default(),
                slice: None,
                pixelated: false,
            },
            ..CanvasItem::default()
        }
    }

    #[test]
    fn children_keep_their_own_sizes_fractions_of_the_group_included() {
        let square = child(Place {
            size: [Length::Stage(1.), Length::Stage(0.6)],
            aspect: Some(1.),
            ..Place::default()
        });
        let capped = child(Place {
            size: [Length::Stage(1.), Length::Units(30.)],
            max_size: [Some(250.), None],
            ..Place::default()
        });
        let line = child(Place {
            size: [
                Length::Mixed {
                    stage: 0.5,
                    units: 20.,
                },
                Length::Units(24.),
            ],
            ..Place::default()
        });
        let mut off = line.clone();
        off.visible = false;
        let children = [square, capped, off, line];

        let stack = column(10., StackAlign::Center, StackJustify::Center);
        let wide = entries(&stack, &children, [1000., 500.], shown);
        let sizes: Vec<[f32; 2]> = wide.iter().map(|e| e.size).collect();
        assert_eq!(sizes, [[300., 300.], [250., 30.], [520., 24.], [520., 24.]]);
        assert_eq!(wide[2].presence, 0.);

        let (cells, run) = super::cells(&stack, [1000., 500.], &wide);
        assert_eq!(run, 300. + 10. + 30. + 10. + 24.);
        assert!(near(cells[0].at, [350., 63.]), "{cells:?}");
        assert!(near(cells[1].at, [375., 373.]), "{cells:?}");
        assert!(near(cells[3].at, [240., 413.]), "{cells:?}");

        let tall = entries(&stack, &children, [400., 1000.], shown);
        assert_eq!(tall[0].size, [400., 400.]);
        assert_eq!(tall[1].size, [250., 30.]);
    }

    #[test]
    fn a_filling_child_takes_the_room_it_draws() {
        let cover = |grow: f32| {
            child(Place {
                size: [Length::Stage(1.), Length::Units(100.)],
                aspect: Some(2.),
                fill: true,
                grow,
                ..Place::default()
            })
        };
        let line = child(Place {
            size: [Length::Stage(1.), Length::Units(50.)],
            grow: 1.,
            ..Place::default()
        });
        let stack = column(0., StackAlign::Center, StackJustify::Start);
        let laid = |children: &[CanvasItem], group: [f32; 2]| {
            let entries = entries(&stack, children, group, shown);
            super::cells(&stack, group, &entries)
        };

        let still = [cover(0.), line.clone()];
        let (cells, run) = laid(&still, [400., 600.]);
        assert_eq!(sizes(&cells), [[400., 200.], [400., 400.]]);
        assert_eq!(cells[1].at, [0., 200.]);
        assert_eq!(run, 600.);

        // Growing past its shape's height, it hangs over sideways and stays centred.
        let growing = [cover(1.)];
        let (cells, run) = laid(&growing, [400., 600.]);
        assert_eq!(cells[0].size, [1200., 600.]);
        assert_eq!(cells[0].at, [-400., 0.]);
        assert_eq!(run, 600.);
    }

    #[test]
    fn a_filling_child_that_needs_more_than_its_share_leaves_the_rest() {
        let mut cover = growing(400., 0., 1.);
        cover.aspect = Some(1.);
        cover.fill = true;
        let line = growing(400., 0., 1.);

        let stack = column(0., StackAlign::Start, StackJustify::Start);
        let (cells, run) = super::cells(&stack, [400., 600.], &[cover, line]);
        assert_eq!(sizes(&cells), [[400., 400.], [400., 200.]]);
        assert_eq!(run, 600.);
    }

    #[test]
    fn a_childs_place_carries_its_growth_margin_and_alignment() {
        let mut item = child(Place {
            size: [Length::Stage(0.8), Length::Units(0.)],
            max_size: [Some(540.), Some(540.)],
            aspect: Some(1.),
            grow: 1.,
            margin: [12., 20.],
            align_self: Some(StackAlign::End),
            ..Place::default()
        });
        item.id = "cover".into();

        let stack = column(0., StackAlign::Center, StackJustify::Center);
        let entry = entries(&stack, std::slice::from_ref(&item), [500., 800.], shown)[0];
        assert_eq!(entry.grow, 1.);
        assert_eq!(entry.margin, [12., 20.]);
        assert_eq!(entry.align, Some(StackAlign::End));
        assert_eq!(entry.space, [400., 0.]);
        assert_eq!(entry.most, 540.);

        let saved = serde_json::to_value(item.place).unwrap();
        assert_eq!(saved["grow"], json!(1.0));
        assert_eq!(saved["margin"], json!([12.0, 20.0]));
        assert_eq!(saved["align_self"], json!("end"));
        assert_eq!(serde_json::from_value::<Place>(saved).unwrap(), item.place);

        let plain = serde_json::to_value(Place::default()).unwrap();
        for key in ["grow", "margin", "align_self"] {
            assert!(plain.get(key).is_none(), "{plain}");
        }
    }

    #[test]
    fn a_stack_round_trips_and_a_plain_item_writes_none() {
        let plain = serde_json::to_value(CanvasItem::default()).unwrap();
        assert!(plain.get("stack").is_none(), "{plain}");

        let item: CanvasItem = serde_json::from_value(json!({
            "id": "card",
            "stack": { "axis": "y", "gap": 22, "align": "center", "justify": "center" },
            "content": { "kind": "group", "items": [] },
        }))
        .unwrap();
        assert_eq!(
            item.stack,
            Some(column(22., StackAlign::Center, StackJustify::Center))
        );
        let again = serde_json::to_value(&item).unwrap();
        assert_eq!(
            again["stack"],
            json!({ "axis": "y", "gap": 22.0, "align": "center", "justify": "center" })
        );

        let full: CanvasItem = serde_json::from_value(json!({
            "id": "card",
            "stack": { "justify": "between", "padding": [1, 2, 3, 4], "reverse": true },
        }))
        .unwrap();
        let stack = full.stack.unwrap();
        assert_eq!(stack.justify, StackJustify::Between);
        assert_eq!(stack.padding, [1., 2., 3., 4.]);
        assert!(stack.reverse);
        let saved = serde_json::to_value(&full).unwrap();
        assert_eq!(saved["stack"]["padding"], json!([1.0, 2.0, 3.0, 4.0]));
        assert_eq!(saved["stack"]["reverse"], json!(true));

        let short: CanvasItem =
            serde_json::from_value(json!({ "id": "r", "stack": { "axis": "x" } })).unwrap();
        assert_eq!(
            short.stack.map(|s| (s.axis, s.gap)),
            Some((StackAxis::X, 0.))
        );

        let odd: CanvasItem =
            serde_json::from_value(json!({ "id": "o", "stack": { "axis": "z" }, "opacity": 0.5 }))
                .unwrap();
        assert_eq!((odd.stack, odd.opacity), (None, 0.5));

        let wrong: CanvasItem =
            serde_json::from_value(json!({ "id": "w", "stack": { "align": "between" } })).unwrap();
        assert_eq!(wrong.stack, None);
    }

    fn hugging(hug: StackHug, padding: [f32; 4], children: Vec<CanvasItem>) -> CanvasItem {
        CanvasItem {
            id: "column".into(),
            place: Place {
                size: [Length::Stage(1.), Length::Units(264.)],
                ..Place::default()
            },
            stack: Some(Stack {
                gap: 10.,
                padding,
                hug,
                ..column(10., StackAlign::Center, StackJustify::Start)
            }),
            content: Content::Group { items: children },
            ..CanvasItem::default()
        }
    }

    fn line(id: &str, w: f32, h: f32) -> CanvasItem {
        CanvasItem {
            id: id.into(),
            ..child(Place {
                size: [Length::Units(w), Length::Units(h)],
                ..Place::default()
            })
        }
    }

    #[test]
    fn a_hugging_column_takes_the_run_of_what_it_holds() {
        let mut lines = vec![
            line("a", 200., 36.),
            line("b", 150., 28.),
            line("c", 100., 24.),
        ];
        lines[1].place.margin = [2., 4.];
        let group = hugging(StackHug::Along, [5., 6., 5., 8.], lines);

        let size = hugged(&group, [400., 264.], &mut shown);
        assert_eq!(size, [400., 36. + 2. + 28. + 4. + 24. + 20. + 14.]);

        let mut presence = |child: &CanvasItem| match child.id.as_str() {
            "b" => 0.,
            "c" => 0.5,
            _ => 1.,
        };
        let size = hugged(&group, [400., 264.], &mut presence);
        assert_eq!(size[1], 36. + 0.5 * (10. + 24.) + 14.);
    }

    #[test]
    fn hugging_across_takes_the_widest_and_limits_still_hold() {
        let mut group = hugging(
            StackHug::Both,
            [5., 0., 7., 0.],
            vec![line("a", 200., 36.), line("b", 150., 28.)],
        );
        assert_eq!(hugged(&group, [400., 264.], &mut shown), [212., 74.]);

        group.place.max_size = [Some(180.), None];
        group.place.min_size = [None, Some(100.)];
        assert_eq!(hugged(&group, [400., 264.], &mut shown), [180., 100.]);

        let plain = hugging(StackHug::None, [0.; 4], vec![line("a", 200., 36.)]);
        assert_eq!(hugged(&plain, [400., 264.], &mut shown), [400., 264.]);
        assert_eq!(hugged(&line("x", 1., 1.), [9., 9.], &mut shown), [9., 9.]);
    }

    #[test]
    fn a_fraction_of_a_hugging_side_counts_as_nothing() {
        let tall = CanvasItem {
            id: "tall".into(),
            ..child(Place {
                size: [Length::Stage(0.5), Length::Stage(0.5)],
                ..Place::default()
            })
        };
        let mixed = CanvasItem {
            id: "mixed".into(),
            ..child(Place {
                size: [
                    Length::Units(80.),
                    Length::Mixed {
                        stage: 1.,
                        units: 12.,
                    },
                ],
                ..Place::default()
            })
        };
        let group = hugging(StackHug::Along, [0.; 4], vec![tall, mixed]);

        let size = hugged(&group, [400., 264.], &mut shown);
        assert_eq!(size[1], 0. + 10. + 12.);

        let frame = Frame {
            transform: Mat4::IDENTITY,
            size,
            opacity: 1.,
            k: 1.,
            rest: 1.,
            cell: None,
        };
        let Content::Group { items } = &group.content else {
            unreachable!()
        };
        let stack = group.stack.unwrap();
        let entries = entries(&stack, items, frame.size, shown);
        assert_eq!(entries[0].size, [200., 0.]);
        assert_eq!(entries[1].size, [80., 12.]);

        let (_, run) = cells(&stack, frame.size, &entries);
        assert_eq!(run, size[1]);
    }

    #[test]
    fn a_hugging_group_inside_a_stack_takes_its_room_there() {
        let held = hugging(
            StackHug::Along,
            [0.; 4],
            vec![line("a", 100., 40.), line("b", 100., 20.)],
        );
        let outer = column(0., StackAlign::Center, StackJustify::Center);
        let entries = entries(&outer, &[held], [400., 600.], shown);
        assert_eq!(entries[0].size, [400., 70.]);
    }

    #[test]
    fn an_unstacked_hugging_group_sits_where_its_anchor_puts_it() {
        let group = hugging(StackHug::Along, [0.; 4], vec![line("a", 100., 40.)]);
        let parent = Frame {
            transform: Mat4::IDENTITY,
            size: [400., 600.],
            opacity: 1.,
            k: 1.,
            rest: 1.,
            cell: None,
        };
        let Content::Group { items } = &group.content else {
            unreachable!()
        };
        let framed = hug_frame(
            group.stack.as_ref().unwrap(),
            &group.place,
            items,
            &parent,
            &mut shown,
        );
        let cell = framed.cell.expect("a hugged box");
        assert_eq!(cell.size, [400., 40.]);
        assert_eq!(cell.at, [0., 280.], "centred, as its anchor puts it");
    }

    #[test]
    fn a_hug_writes_only_when_set() {
        let plain =
            serde_json::to_value(column(0., StackAlign::Start, StackJustify::Start)).unwrap();
        assert!(plain.get("hug").is_none(), "{plain}");

        let item: CanvasItem = serde_json::from_value(json!({
            "id": "controls",
            "stack": { "axis": "y", "align": "center", "hug": "along" },
            "content": { "kind": "group", "items": [] },
        }))
        .unwrap();
        assert_eq!(item.stack.map(|s| s.hug), Some(StackHug::Along));
        let saved = serde_json::to_value(&item).unwrap();
        assert_eq!(saved["stack"]["hug"], json!("along"));

        for (word, hug) in [("across", StackHug::Across), ("both", StackHug::Both)] {
            let read: Stack = serde_json::from_value(json!({ "hug": word })).unwrap();
            assert_eq!(read.hug, hug);
        }
    }
}
