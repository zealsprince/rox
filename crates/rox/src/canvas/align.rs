use rox_canvas::{Anchor, Length, Place, Stack, StackCell};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Line {
    Left,
    CenterX,
    Right,
    Top,
    CenterY,
    Bottom,
}

impl Line {
    pub(crate) const ALL: [Line; 6] = [
        Line::Left,
        Line::CenterX,
        Line::Right,
        Line::Top,
        Line::CenterY,
        Line::Bottom,
    ];

    pub(crate) fn axis_and_end(self) -> (usize, f32) {
        match self {
            Line::Left => (0, 0.),
            Line::CenterX => (0, 0.5),
            Line::Right => (0, 1.),
            Line::Top => (1, 0.),
            Line::CenterY => (1, 0.5),
            Line::Bottom => (1, 1.),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Arrange {
    Align(Line),
    Fill,
    Fit,
}

pub(crate) fn arranged(
    place: &Place,
    parent: [f32; 2],
    cell: Option<StackCell>,
    flat: bool,
    arrange: Arrange,
) -> Option<Place> {
    let size = sizes(place, parent, cell);
    let scale = drawn_scale(place, flat);
    let area = |s: [f32; 2]| s[0] > 0. && s[1] > 0. && s[0].is_finite() && s[1].is_finite();
    if !area(size) || !area(parent) || scale <= 0. {
        return None;
    }

    let mut out = *place;
    match arrange {
        // A stack places its children from their cells and never reads the anchor.
        Arrange::Align(line) if cell.is_some() => {
            let (axis, end) = line.axis_and_end();
            let drawn = size[axis] * scale;
            let shift = drawn_shift(place, size, scale);
            let mut at = center(place, parent, cell, size);
            at[axis] = drawn / 2. + end * (parent[axis] - drawn) - shift[axis];
            let units = position_for(place, parent, cell, size, at)[axis];
            out.position.xy[axis] = out.position.xy[axis].with_units(units, parent[axis]);
        }

        // The anchor moves to the line, so the item stays on it at any size.
        Arrange::Align(line) => {
            let (axis, end) = line.axis_and_end();
            out.anchor = anchored(place.anchor, axis, end);

            out.position.xy[axis] = match followed_inset(place, axis, size[axis], scale, end) {
                Ok(share) => share,
                Err(units) => out.position.xy[axis]
                    .zeroed()
                    .with_units(units, parent[axis]),
            };
        }

        // Fractions of the parent and the centre anchor, so the item keeps filling at any size.
        Arrange::Fill => filled(&mut out, scale, parent),

        Arrange::Fit => {
            out.aspect = Some(place.aspect().unwrap_or(size[0] / size[1]));
            out.fill = false;
            filled(&mut out, scale, parent);
        }
    }

    Some(out)
}

// Anchored on the line with the position counted from that parent edge or centre in units,
// so items whose sizes are in different units share the line at any parent size.
pub(crate) fn onto_line(place: &Place, parent: [f32; 2], flat: bool, line: Line, at: f32) -> Place {
    let (axis, end) = line.axis_and_end();
    let from_end = at - end * parent[axis];

    let size = place.size_in(parent)[axis];
    let scale = drawn_scale(place, flat);

    let mut out = *place;
    out.anchor = anchored(place.anchor, axis, end);
    out.position.xy[axis] = match followed_inset(place, axis, size, scale, end) {
        Ok(share) => plus_units(share, from_end),
        Err(units) => Length::Units(from_end + units),
    };
    out
}

fn anchored(anchor: Anchor, axis: usize, end: f32) -> Anchor {
    let mut fraction = anchor.fraction();
    fraction[axis] = end;
    anchor_at(fraction)
}

// A scale draws about the pivot, so a scaled box sits off its anchor edge.
// `Err` is the inset in units, which a locked or limited size doesn't follow through a resize.
fn followed_inset(
    place: &Place,
    axis: usize,
    size: f32,
    scale: f32,
    end: f32,
) -> Result<Length, f32> {
    let inset = (scale - 1.) * (place.pivot()[axis] - end);
    let follows = place.aspect().is_none()
        && place.min_size[axis].is_none()
        && place.max_size[axis].is_none();

    if inset != 0. && follows {
        return Ok(share(place.size[axis], inset));
    }
    Err(size * inset + 0.)
}

fn plus_units(length: Length, units: f32) -> Length {
    match length {
        _ if units == 0. => length,

        Length::Units(own) => Length::Units(own + units),

        Length::Stage(stage) => Length::Mixed { stage, units },

        Length::Mixed { stage, units: own } => Length::Mixed {
            stage,
            units: own + units,
        },
    }
}

// The inset in the size's own unit, so it follows the size through a resize.
// The `+ 0.` turns a -0 into 0, which the inspector would show as "-0".
fn share(size: Length, of: f32) -> Length {
    match size {
        Length::Units(units) => Length::Units(units * of + 0.),

        Length::Stage(stage) => Length::Stage(stage * of + 0.),

        Length::Mixed { stage, units } => Length::Mixed {
            stage: stage * of + 0.,
            units: units * of + 0.,
        },
    }
}

fn filled(place: &mut Place, scale: f32, parent: [f32; 2]) {
    place.size = [Length::Stage(1. / scale); 2];
    place.anchor = Anchor::Center;

    // A pivot off the centre scales the box off the middle, and the position takes that back.
    // Without a lock the box is a fraction of the parent, so the fraction holds at any size.
    let shift = drawn_shift(place, place.size_in(parent), scale);
    place.position.xy = [0, 1].map(|axis| match parent[axis] {
        length if length > 0. => Length::Stage(-shift[axis] / length + 0.),
        _ => Length::Stage(0.),
    });
}

/// How far a scale about the pivot moves the middle of the drawn box.
fn drawn_shift(place: &Place, size: [f32; 2], scale: f32) -> [f32; 2] {
    let pivot = place.pivot();
    [0, 1].map(|axis| (1. - scale) * (pivot[axis] - 0.5) * size[axis])
}

fn anchor_at([fx, fy]: [f32; 2]) -> Anchor {
    const GRID: [Anchor; 9] = [
        Anchor::TopLeft,
        Anchor::Top,
        Anchor::TopRight,
        Anchor::Left,
        Anchor::Center,
        Anchor::Right,
        Anchor::BottomLeft,
        Anchor::Bottom,
        Anchor::BottomRight,
    ];
    let step = |f: f32| (f * 2.).round().clamp(0., 2.) as usize;

    GRID[step(fy) * 3 + step(fx)]
}

pub(crate) fn free_in(arrange: Arrange, stack: Stack) -> bool {
    match arrange {
        Arrange::Align(line) => line.axis_and_end().0 != stack.axis.along(),
        Arrange::Fill | Arrange::Fit => false,
    }
}

pub(crate) fn drawn_box(
    place: &Place,
    parent: [f32; 2],
    cell: Option<StackCell>,
    flat: bool,
) -> [f32; 4] {
    let size = sizes(place, parent, cell);
    let scale = drawn_scale(place, flat);
    let shift = drawn_shift(place, size, scale);
    let middle = center(place, parent, cell, size);
    let center = [middle[0] + shift[0], middle[1] + shift[1]];

    let drawn = [size[0] * scale, size[1] * scale];
    [
        center[0] - drawn[0] / 2.,
        center[1] - drawn[1] / 2.,
        drawn[0],
        drawn[1],
    ]
}

fn sizes(place: &Place, parent: [f32; 2], cell: Option<StackCell>) -> [f32; 2] {
    match cell {
        Some(cell) => cell.size,
        None => place.size_in(parent),
    }
}

fn drawn_scale(place: &Place, flat: bool) -> f32 {
    if flat { 1. } else { place.scale }
}

fn center(place: &Place, parent: [f32; 2], cell: Option<StackCell>, size: [f32; 2]) -> [f32; 2] {
    let [x, y, _] = place.offset_in(parent);
    if let Some(StackCell { at, .. }) = cell {
        return [at[0] + x + size[0] / 2., at[1] + y + size[1] / 2.];
    }

    let [fx, fy] = place.anchor.fraction();
    [
        fx * parent[0] + x - fx * size[0] + size[0] / 2.,
        fy * parent[1] + y - fy * size[1] + size[1] / 2.,
    ]
}

fn position_for(
    place: &Place,
    parent: [f32; 2],
    cell: Option<StackCell>,
    size: [f32; 2],
    at: [f32; 2],
) -> [f32; 2] {
    if let Some(cell) = cell {
        return [
            at[0] - size[0] / 2. - cell.at[0],
            at[1] - size[1] / 2. - cell.at[1],
        ];
    }

    let [fx, fy] = place.anchor.fraction();
    [
        at[0] - size[0] / 2. + fx * size[0] - fx * parent[0],
        at[1] - size[1] / 2. + fy * size[1] - fy * parent[1],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::selection::{self, Member};

    const STAGE: [f32; 2] = [1000., 500.];

    fn place(anchor: Anchor, position: [f32; 2], size: [Length; 2]) -> Place {
        Place {
            anchor,
            position: rox_canvas::Position::units([position[0], position[1], 7.]),
            size,
            ..Place::default()
        }
    }

    fn units(w: f32, h: f32) -> [Length; 2] {
        [Length::Units(w), Length::Units(h)]
    }

    fn close(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-3)
    }

    fn after(place: &Place, flat: bool, arrange: Arrange) -> [f32; 4] {
        let out = arranged(place, STAGE, None, flat, arrange).expect("an item with an area");
        assert_eq!(out.position.z, 7., "an arrange never moves depth");
        if let Arrange::Align(line) = arrange {
            let (axis, end) = line.axis_and_end();
            let (from, to) = (place.anchor.fraction(), out.anchor.fraction());
            assert_eq!(to[axis], end, "an align anchors the item on its line");
            assert_eq!(to[1 - axis], from[1 - axis], "and keeps the other axis");
        }
        drawn_box(&out, STAGE, None, flat)
    }

    #[test]
    fn the_box_reads_the_anchor_and_the_units() {
        let centred = place(Anchor::Center, [0., 0.], units(200., 100.));
        assert!(close(
            drawn_box(&centred, STAGE, None, true),
            [400., 200., 200., 100.]
        ));

        let corner = place(Anchor::BottomRight, [-10., -20.], units(200., 100.));
        assert!(close(
            drawn_box(&corner, STAGE, None, true),
            [790., 380., 200., 100.]
        ));

        let percent = place(
            Anchor::TopLeft,
            [50., 0.],
            [Length::Stage(0.5), Length::Stage(0.2)],
        );
        assert!(close(
            drawn_box(&percent, STAGE, None, true),
            [50., 0., 500., 100.]
        ));
    }

    #[test]
    fn each_align_lands_on_its_line_from_any_anchor() {
        for anchor in [
            Anchor::TopLeft,
            Anchor::Center,
            Anchor::BottomRight,
            Anchor::Top,
        ] {
            let item = place(anchor, [33., -21.], units(200., 100.));
            let start = drawn_box(&item, STAGE, None, true);
            let cases = [
                (Line::Left, [0., start[1]]),
                (Line::CenterX, [400., start[1]]),
                (Line::Right, [800., start[1]]),
                (Line::Top, [start[0], 0.]),
                (Line::CenterY, [start[0], 200.]),
                (Line::Bottom, [start[0], 400.]),
            ];

            for (line, [left, top]) in cases {
                let got = after(&item, true, Arrange::Align(line));
                assert!(
                    close(got, [left, top, 200., 100.]),
                    "{anchor:?} {line:?}: {got:?}"
                );
            }
        }
    }

    #[test]
    fn an_align_keeps_percent_sizes_and_the_other_axis() {
        let item = place(
            Anchor::Center,
            [120., 40.],
            [Length::Stage(0.25), Length::Stage(0.5)],
        );

        let out = arranged(&item, STAGE, None, true, Arrange::Align(Line::Right)).unwrap();
        assert_eq!(out.size, item.size);
        assert_eq!(
            out.position.xy[1],
            Length::Units(40.),
            "the other axis stays"
        );
        assert!(close(
            drawn_box(&out, STAGE, None, true),
            [750., 165., 250., 250.]
        ));
    }

    #[test]
    fn an_align_writes_a_fractional_position_as_a_fraction() {
        let mut item = place(Anchor::TopLeft, [0., 0.], units(200., 100.));
        item.position.xy = [Length::Stage(0.1), Length::Stage(0.3)];

        let out = arranged(&item, STAGE, None, true, Arrange::Align(Line::Right)).unwrap();
        assert_eq!(out.anchor, Anchor::TopRight);
        assert_eq!(out.position.xy[0], Length::Stage(0.));
        assert_eq!(
            out.position.xy[1],
            Length::Stage(0.3),
            "the other axis stays"
        );
        assert!(close(
            drawn_box(&out, STAGE, None, true),
            [800., 150., 200., 100.]
        ));

        let out = arranged(&item, STAGE, None, true, Arrange::Fill).unwrap();
        assert_eq!(out.position.xy, [Length::Stage(0.), Length::Stage(0.)]);
    }

    #[test]
    fn a_scaled_item_aligns_by_what_it_draws_and_a_flat_one_ignores_scale() {
        let mut item = place(Anchor::TopLeft, [0., 0.], units(200., 100.));
        item.scale = 2.;

        assert!(close(
            drawn_box(&item, STAGE, None, false),
            [-100., -50., 400., 200.]
        ));
        assert!(close(
            after(&item, false, Arrange::Align(Line::Left)),
            [0., -50., 400., 200.]
        ));
        assert!(close(
            after(&item, false, Arrange::Align(Line::Bottom)),
            [-100., 300., 400., 200.]
        ));
        assert!(close(
            after(&item, true, Arrange::Align(Line::Right)),
            [800., 0., 200., 100.]
        ));
    }

    const RESIZED: [f32; 2] = [640., 900.];

    #[test]
    fn fill_follows_the_parent_at_any_size() {
        let item = place(Anchor::BottomRight, [-5., -5.], units(200., 100.));
        let out = arranged(&item, STAGE, None, true, Arrange::Fill).unwrap();
        assert_eq!(out.size, [Length::Stage(1.); 2]);
        assert_eq!(out.anchor, Anchor::Center);
        assert_eq!(out.position.xy, [Length::Stage(0.); 2]);
        assert!(close(
            drawn_box(&out, STAGE, None, true),
            [0., 0., 1000., 500.]
        ));
        assert!(close(
            drawn_box(&out, RESIZED, None, true),
            [0., 0., 640., 900.]
        ));

        let mut scaled = place(Anchor::TopLeft, [0., 0.], units(10., 10.));
        scaled.scale = 2.;
        let out = arranged(&scaled, STAGE, None, false, Arrange::Fill).unwrap();
        assert_eq!(
            out.size,
            [Length::Stage(0.5); 2],
            "a scaled item draws the rest"
        );
        assert!(close(
            drawn_box(&out, RESIZED, None, false),
            [0., 0., 640., 900.]
        ));
    }

    #[test]
    fn fill_on_a_limited_or_locked_item_stays_centred() {
        let mut capped = place(Anchor::TopLeft, [30., 30.], units(200., 100.));
        capped.max_size = [Some(400.), None];
        let out = arranged(&capped, STAGE, None, true, Arrange::Fill).unwrap();
        assert!(close(
            drawn_box(&out, STAGE, None, true),
            [300., 0., 400., 500.]
        ));
        assert!(close(
            drawn_box(&out, RESIZED, None, true),
            [120., 0., 400., 900.]
        ));

        let mut locked = place(Anchor::Left, [0., 0.], units(200., 100.));
        locked.aspect = Some(2.);
        let out = arranged(&locked, STAGE, None, true, Arrange::Fill).unwrap();
        assert_eq!(out.aspect, Some(2.));
        assert!(close(
            drawn_box(&out, RESIZED, None, true),
            [0., 290., 640., 320.]
        ));
    }

    #[test]
    fn fit_locks_the_shape_and_follows_the_parent() {
        let wide = place(Anchor::TopLeft, [70., 10.], units(400., 100.));
        let out = arranged(&wide, STAGE, None, true, Arrange::Fit).unwrap();
        assert_eq!(out.aspect, Some(4.));
        assert!(close(
            drawn_box(&out, STAGE, None, true),
            [0., 125., 1000., 250.]
        ));
        assert!(close(
            drawn_box(&out, RESIZED, None, true),
            [0., 370., 640., 160.]
        ));

        let tall = place(
            Anchor::BottomRight,
            [0., 0.],
            [Length::Stage(0.1), Length::Stage(0.4)],
        );
        assert!(close(
            after(&tall, true, Arrange::Fit),
            [375., 0., 250., 500.]
        ));

        let mut kept = place(Anchor::Center, [0., 0.], units(300., 300.));
        kept.aspect = Some(0.5);
        let out = arranged(&kept, STAGE, None, true, Arrange::Fit).unwrap();
        assert_eq!(
            out.aspect,
            Some(0.5),
            "a lock it already has is the shape it keeps"
        );
    }

    #[test]
    fn a_covering_box_aligns_by_what_it_draws_and_fit_stops_it_covering() {
        let mut cover = place(Anchor::Center, [0., 0.], [Length::Stage(1.); 2]);
        cover.aspect = Some(1.);
        cover.fill = true;
        assert!(close(
            drawn_box(&cover, STAGE, None, true),
            [0., -250., 1000., 1000.]
        ));
        assert!(close(
            after(&cover, true, Arrange::Align(Line::Top)),
            [0., 0., 1000., 1000.]
        ));

        let filled = arranged(&cover, STAGE, None, true, Arrange::Fill).unwrap();
        assert!(filled.fills());

        let fit = arranged(&cover, STAGE, None, true, Arrange::Fit).unwrap();
        assert!(!fit.fills());
        assert!(close(
            drawn_box(&fit, STAGE, None, true),
            [250., 0., 500., 500.]
        ));
    }

    #[test]
    fn nothing_arranges_without_an_area() {
        let flat = place(Anchor::Center, [0., 0.], units(0., 100.));
        assert!(arranged(&flat, STAGE, None, true, Arrange::Fit).is_none());

        let item = place(Anchor::Center, [0., 0.], units(10., 10.));
        assert!(arranged(&item, [0., 500.], None, true, Arrange::Fill).is_none());
    }

    #[test]
    fn in_a_stack_an_item_measures_from_its_cell_and_moves_only_across() {
        let item = place(Anchor::BottomRight, [5., 3.], units(40., 20.));
        let cell = Some(StackCell {
            at: [100., 50.],
            size: [40., 20.],
        });
        assert!(close(
            drawn_box(&item, STAGE, cell, true),
            [105., 53., 40., 20.]
        ));

        let left = arranged(&item, STAGE, cell, true, Arrange::Align(Line::Left)).unwrap();
        assert_eq!(left.position.xy[0], Length::Units(-100.));
        assert!(close(
            drawn_box(&left, STAGE, cell, true),
            [0., 53., 40., 20.]
        ));

        let middle = arranged(&item, STAGE, cell, true, Arrange::Align(Line::CenterY)).unwrap();
        assert!(close(
            drawn_box(&middle, STAGE, cell, true),
            [105., 240., 40., 20.]
        ));

        let column = Stack::default();
        assert!(free_in(Arrange::Align(Line::Right), column));
        assert!(!free_in(Arrange::Align(Line::Top), column));
        assert!(!free_in(Arrange::Fill, column));
        let row = Stack {
            axis: rox_canvas::StackAxis::X,
            ..Stack::default()
        };
        assert!(free_in(Arrange::Align(Line::Bottom), row));
        assert!(!free_in(Arrange::Align(Line::CenterX), row));

        let grown = Some(StackCell {
            at: [100., 50.],
            size: [40., 300.],
        });
        assert!(close(
            drawn_box(&item, STAGE, grown, true),
            [105., 53., 40., 300.]
        ));
        let right = arranged(&item, STAGE, grown, true, Arrange::Align(Line::Right)).unwrap();
        assert!(close(
            drawn_box(&right, STAGE, grown, true),
            [960., 53., 40., 300.]
        ));
    }

    #[test]
    fn an_align_zeroes_a_mixed_axis_and_keeps_it_mixed() {
        let mut item = place(Anchor::TopLeft, [0., 0.], units(100., 50.));
        item.position.xy[0] = Length::Mixed {
            stage: 0.5,
            units: 20.,
        };

        let out = arranged(&item, STAGE, None, true, Arrange::Align(Line::Right)).unwrap();
        assert_eq!(
            out.position.xy[0],
            Length::Mixed {
                stage: 0.,
                units: 0.
            }
        );
        assert!(close(
            drawn_box(&out, STAGE, None, true),
            [900., 0., 100., 50.]
        ));
    }
    const WINDOWS: [[f32; 2]; 4] = [[800., 500.], [2560., 1440.], [2400., 700.], [900., 1400.]];

    fn on_line(b: [f32; 4], parent: [f32; 2], line: Line) -> bool {
        let (axis, end) = line.axis_and_end();
        let want = end * (parent[axis] - b[axis + 2]);
        (b[axis] - want).abs() < 1e-3
    }

    #[test]
    fn each_align_stays_on_its_line_at_any_window_size() {
        for line in Line::ALL {
            let item = place(Anchor::Center, [33., -21.], units(200., 100.));
            let out = arranged(&item, STAGE, None, true, Arrange::Align(line)).unwrap();
            let (axis, _) = line.axis_and_end();
            assert_eq!(out.position.xy[axis], Length::Units(0.), "{line:?}");

            for parent in std::iter::once(STAGE).chain(WINDOWS) {
                let b = drawn_box(&out, parent, None, true);
                assert!(on_line(b, parent, line), "{line:?} at {parent:?}: {b:?}");
            }
        }
    }

    #[test]
    fn an_align_changes_only_its_own_axis_of_the_anchor() {
        let corner = place(Anchor::BottomLeft, [0., 0.], units(40., 20.));
        let out = arranged(&corner, STAGE, None, true, Arrange::Align(Line::CenterX)).unwrap();
        assert_eq!(out.anchor, Anchor::Bottom);

        let lines = [Line::Left, Line::CenterX, Line::Right];
        let rows = [Line::Top, Line::CenterY, Line::Bottom];
        let grid = [
            [Anchor::TopLeft, Anchor::Top, Anchor::TopRight],
            [Anchor::Left, Anchor::Center, Anchor::Right],
            [Anchor::BottomLeft, Anchor::Bottom, Anchor::BottomRight],
        ];
        for (row, &across) in rows.iter().enumerate() {
            for (col, &along) in lines.iter().enumerate() {
                let item = place(Anchor::Center, [7., 7.], units(40., 20.));
                let once = arranged(&item, STAGE, None, true, Arrange::Align(across)).unwrap();
                let twice = arranged(&once, STAGE, None, true, Arrange::Align(along)).unwrap();
                assert_eq!(twice.anchor, grid[row][col], "{across:?} then {along:?}");
                assert_eq!(twice.position.xy, [Length::Units(0.); 2]);
            }
        }
    }

    #[test]
    fn an_align_never_moves_the_item_and_a_margin_counts_from_the_line() {
        for anchor in [Anchor::Center, Anchor::TopRight, Anchor::Left] {
            let item = place(anchor, [57., 31.], units(200., 100.));
            let start = drawn_box(&item, STAGE, None, true);
            let out = arranged(&item, STAGE, None, true, Arrange::Align(Line::Bottom)).unwrap();
            assert!(close(
                drawn_box(&out, STAGE, None, true),
                [start[0], 400., 200., 100.]
            ));
        }

        let small = place(Anchor::Center, [120., -80.], units(300., 60.));
        let low = arranged(&small, STAGE, None, true, Arrange::Align(Line::Bottom)).unwrap();
        let mut cinema = arranged(&low, STAGE, None, true, Arrange::Align(Line::CenterX)).unwrap();
        assert_eq!(cinema.anchor, Anchor::Bottom);
        cinema.position.xy[1] = Length::Units(-32.);
        for [w, h] in std::iter::once(STAGE).chain(WINDOWS) {
            assert!(close(
                drawn_box(&cinema, [w, h], None, true),
                [(w - 300.) / 2., h - 60. - 32., 300., 60.]
            ));
        }
    }

    #[test]
    fn a_scaled_or_fractional_item_stays_on_its_line_when_resized() {
        let mut scaled = place(Anchor::Center, [10., 10.], units(200., 100.));
        scaled.scale = 2.;
        let mut fraction = place(
            Anchor::TopLeft,
            [0., 0.],
            [Length::Stage(0.2), Length::Stage(0.1)],
        );
        fraction.position.xy = [Length::Stage(0.3), Length::Stage(0.4)];

        for line in Line::ALL {
            for item in [scaled, fraction] {
                let out = arranged(&item, STAGE, None, false, Arrange::Align(line)).unwrap();
                for parent in WINDOWS {
                    let b = drawn_box(&out, parent, None, false);
                    assert!(on_line(b, parent, line), "{line:?} at {parent:?}: {b:?}");
                }
            }
        }
    }

    #[test]
    fn a_scaled_item_stays_on_its_line_whatever_unit_its_size_is_in() {
        let sizes = [
            [Length::Stage(0.2), Length::Stage(0.1)],
            [
                Length::Mixed {
                    stage: 0.1,
                    units: 40.,
                },
                Length::Mixed {
                    stage: 0.05,
                    units: 20.,
                },
            ],
            units(200., 100.),
        ];
        let positions = [
            [Length::Units(10.), Length::Units(10.)],
            [Length::Stage(0.3), Length::Stage(0.4)],
        ];

        for line in Line::ALL {
            for size in sizes {
                for position in positions {
                    let mut item = place(Anchor::Center, [0., 0.], size);
                    item.position.xy = position;
                    item.scale = 1.5;

                    let out = arranged(&item, STAGE, None, false, Arrange::Align(line)).unwrap();
                    for parent in WINDOWS {
                        let b = drawn_box(&out, parent, None, false);
                        assert!(on_line(b, parent, line), "{line:?} at {parent:?}: {b:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_scaled_item_with_a_limit_lands_on_its_line_and_keeps_its_unit() {
        let mut item = place(
            Anchor::Center,
            [10., 10.],
            [Length::Stage(0.5), Length::Stage(0.5)],
        );
        item.scale = 1.5;
        item.max_size = [Some(300.), Some(200.)];

        for line in Line::ALL {
            let out = arranged(&item, STAGE, None, false, Arrange::Align(line)).unwrap();
            let (axis, _) = line.axis_and_end();

            assert!(on_line(drawn_box(&out, STAGE, None, false), STAGE, line));
            assert!(matches!(out.position.xy[axis], Length::Units(_)));
        }
    }

    fn member(anchor: Anchor, xy: [Length; 2], size: [Length; 2], scale: f32) -> Member {
        let mut place = place(anchor, [0., 0.], size);
        place.position.xy = xy;
        place.scale = scale;

        Member {
            place,
            cell: None,
            flat: scale == 1.,
        }
    }

    fn mixed_set() -> [Member; 4] {
        let mixed = |stage, units| Length::Mixed { stage, units };
        [
            member(
                Anchor::TopLeft,
                [Length::Units(120.), Length::Units(40.)],
                units(200., 100.),
                1.,
            ),
            member(
                Anchor::BottomRight,
                [Length::Stage(-0.1), Length::Stage(-0.2)],
                [Length::Stage(0.2), Length::Stage(0.1)],
                1.,
            ),
            member(
                Anchor::Center,
                [mixed(0.05, 30.), mixed(-0.1, 10.)],
                [mixed(0.1, 40.), mixed(0.05, 20.)],
                1.,
            ),
            member(
                Anchor::Right,
                [Length::Units(-80.), Length::Stage(0.1)],
                [Length::Stage(0.15), Length::Units(60.)],
                1.5,
            ),
        ]
    }

    fn set_boxes(places: &[Place], set: &[Member], parent: [f32; 2]) -> Vec<[f32; 4]> {
        places
            .iter()
            .zip(set)
            .map(|(place, member)| drawn_box(place, parent, member.cell, member.flat))
            .collect()
    }

    fn edges(boxes: &[[f32; 4]], line: Line) -> Vec<f32> {
        let (axis, end) = line.axis_and_end();
        boxes.iter().map(|b| b[axis] + end * b[axis + 2]).collect()
    }

    fn shared(edges: &[f32]) -> bool {
        edges.iter().all(|edge| (edge - edges[0]).abs() < 1e-3)
    }

    #[test]
    fn a_set_holds_its_shared_line_at_any_window_size() {
        let set = mixed_set();
        let places = set.map(|member| member.place);

        for line in Line::ALL {
            let (axis, end) = line.axis_and_end();
            let boxes = set_boxes(&places, &set, STAGE);
            let lo = boxes.iter().map(|b| b[axis]).fold(f32::INFINITY, f32::min);
            let hi = boxes
                .iter()
                .map(|b| b[axis] + b[axis + 2])
                .fold(f32::NEG_INFINITY, f32::max);
            let want = lo + end * (hi - lo);

            let out = selection::aligned(&set, STAGE, line).unwrap();
            let now = edges(&set_boxes(&out, &set, STAGE), line);
            assert!(
                now.iter().all(|edge| (edge - want).abs() < 1e-3),
                "{line:?} at the click: {now:?}, want {want}"
            );

            for parent in WINDOWS {
                let resized = edges(&set_boxes(&out, &set, parent), line);
                assert!(shared(&resized), "{line:?} at {parent:?}: {resized:?}");
            }
        }
    }

    #[test]
    fn aligning_a_set_already_on_its_line_moves_nothing_and_then_holds() {
        let set = mixed_set();

        for line in Line::ALL {
            let (axis, end) = line.axis_and_end();
            let boxes = set_boxes(&set.map(|m| m.place), &set, STAGE);
            let lo = boxes.iter().map(|b| b[axis]).fold(f32::INFINITY, f32::min);
            let hi = boxes
                .iter()
                .map(|b| b[axis] + b[axis + 2])
                .fold(f32::NEG_INFINITY, f32::max);

            // Lined up by hand with the anchors untouched, as a user drags them.
            let mut lined = set;
            for (member, b) in lined.iter_mut().zip(&boxes) {
                let mut by = [0.; 2];
                by[axis] = lo + end * (hi - lo - b[axis + 2]) - b[axis];
                member.place.position = member.place.position.shifted(by, STAGE);
            }
            let start = set_boxes(&lined.map(|m| m.place), &lined, STAGE);
            assert!(shared(&edges(&start, line)), "{line:?}");

            let out = selection::aligned(&lined, STAGE, line).unwrap();
            let now = set_boxes(&out, &lined, STAGE);
            for (a, b) in start.iter().zip(&now) {
                assert!(close(*a, *b), "{line:?} moved {a:?} to {b:?}");
            }

            for parent in WINDOWS {
                let resized = edges(&set_boxes(&out, &lined, parent), line);
                assert!(shared(&resized), "{line:?} at {parent:?}: {resized:?}");
            }
        }
    }

    #[test]
    fn a_stacked_set_aligns_in_its_own_units_and_keeps_its_anchors() {
        let mut set = mixed_set();
        for (ix, member) in set.iter_mut().enumerate() {
            let size = drawn_box(&member.place, STAGE, None, true);
            member.cell = Some(StackCell {
                at: [10., 60. * ix as f32],
                size: [size[2], size[3]],
            });
        }

        let out = selection::aligned(&set, STAGE, Line::Right).unwrap();
        let right = edges(&set_boxes(&out, &set, STAGE), Line::Right);
        assert!(shared(&right), "{right:?}");

        for (member, place) in set.iter().zip(&out) {
            assert_eq!(place.anchor, member.place.anchor);
            assert_eq!(place.position.xy[1], member.place.position.xy[1]);
            assert_eq!(
                place.position.xy[0].kind(),
                member.place.position.xy[0].kind()
            );
        }
    }

    #[test]
    fn in_a_stack_an_align_keeps_the_anchor() {
        let item = place(Anchor::BottomRight, [5., 3.], units(40., 20.));
        let cell = Some(StackCell {
            at: [100., 50.],
            size: [40., 20.],
        });
        let out = arranged(&item, STAGE, cell, true, Arrange::Align(Line::Left)).unwrap();
        assert_eq!(out.anchor, Anchor::BottomRight);
    }

    // ── Pivots ──

    fn projected_box(place: &Place, parent: [f32; 2]) -> [f32; 4] {
        let frame = rox_canvas::Frame {
            transform: rox_canvas::Mat4::IDENTITY,
            size: parent,
            opacity: 1.,
            k: 1.,
            rest: 1.,
            cell: None,
        };
        let item = rox_canvas::CanvasItem {
            place: *place,
            ..rox_canvas::CanvasItem::default()
        };
        let flat_camera = rox_canvas::Camera {
            fov: 0.,
            parallax: 0.,
        };
        let viewport = rox_canvas::Viewport {
            width: parent[0],
            height: parent[1],
        };
        let drawn = rox_canvas::project(
            &item,
            &frame,
            &flat_camera,
            viewport,
            None,
            false,
            &rox_canvas::Live::default(),
        )
        .unwrap();
        let (origin, extent) = crate::canvas::bbox(&drawn.corners);
        [origin[0], origin[1], extent[0], extent[1]]
    }

    fn pinned(anchor: Anchor, pivot: [f32; 2], scale: f32) -> Place {
        let mut item = place(anchor, [30., -20.], units(200., 100.));
        item.pivot = pivot;
        item.scale = scale;
        item
    }

    #[test]
    fn the_drawn_box_is_the_one_the_projection_draws_about_a_pivot() {
        for anchor in [Anchor::TopLeft, Anchor::Center, Anchor::BottomRight] {
            for pivot in [[0., 0.], [1., 0.25], [0.5, 0.5]] {
                let item = pinned(anchor, pivot, 1.7);
                let (want, got) = (
                    projected_box(&item, STAGE),
                    drawn_box(&item, STAGE, None, false),
                );
                assert!(close(want, got), "{anchor:?} {pivot:?}: {want:?} {got:?}");
            }
        }
    }

    #[test]
    fn an_item_scaled_about_a_pivot_lands_on_each_line_at_any_size() {
        for pivot in [[0., 0.], [1., 0.25], [0.3, 1.]] {
            for line in Line::ALL {
                let item = pinned(Anchor::Center, pivot, 1.6);
                let out = arranged(&item, STAGE, None, false, Arrange::Align(line)).unwrap();
                for parent in WINDOWS {
                    let b = projected_box(&out, parent);
                    assert!(
                        on_line(b, parent, line),
                        "{pivot:?} {line:?} at {parent:?}: {b:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn fill_about_a_pivot_fills_at_any_size() {
        let item = pinned(Anchor::TopLeft, [0., 1.], 0.6);
        let out = arranged(&item, STAGE, None, false, Arrange::Fill).unwrap();

        for parent in WINDOWS {
            let b = projected_box(&out, parent);
            assert!(
                close(b, [0., 0., parent[0], parent[1]]),
                "{parent:?}: {b:?}"
            );
        }
    }
}
