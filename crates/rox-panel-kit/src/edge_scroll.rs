use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{Along, Axis, Bounds, Pixels, Point, ScrollHandle, px};

/// How far in from an edge the scrolling starts, at most a third of the list.
const BAND: f32 = 56.;

/// Pixels a second with the pointer on the edge itself.
const TOP_SPEED: f32 = 1800.;

/// The longest time one step covers, so a frame that stalled doesn't jump the list.
const LONGEST_STEP: f32 = 0.05;

/// Scrolls a list while something dragged is held near the edge it scrolls toward, so one
/// drag reaches a place that is out of view. The list aims it from a drag-move handler and
/// steps it while drawing.
#[derive(Clone, Default)]
pub struct EdgeScroll {
    /// Pixels a second, toward the end of the list when positive.
    speed: Rc<Cell<f32>>,
    stepped: Rc<Cell<Option<Instant>>>,
}

impl EdgeScroll {
    /// Takes the pointer's place over the list's `viewport`. Whether the list should draw
    /// again to start scrolling.
    pub fn aim(&self, at: Point<Pixels>, viewport: Bounds<Pixels>, axis: Axis) -> bool {
        let speed = match viewport.contains(&at) {
            true => edge_speed(
                f32::from(at.along(axis) - viewport.origin.along(axis)),
                f32::from(viewport.size.along(axis)),
            ),

            false => 0.,
        };
        self.speed.set(speed);

        speed != 0.
    }

    /// Moves `handle` by the time since the last step. `dragging` is whether the drag the
    /// list takes is held. Whether another frame is wanted.
    pub fn step(&self, handle: &ScrollHandle, axis: Axis, dragging: bool) -> bool {
        if !dragging {
            self.speed.set(0.);
        }

        let speed = self.speed.get();
        if speed == 0. {
            self.stepped.set(None);
            return false;
        }

        let now = Instant::now();
        let dt = self.stepped.replace(Some(now)).map_or(0., |last| {
            now.duration_since(last).as_secs_f32().min(LONGEST_STEP)
        });

        let offset = handle.offset();
        let end = handle.max_offset().along(axis).max(px(0.));
        let to = (-offset.along(axis) + px(speed * dt)).clamp(px(0.), end);
        handle.set_offset(offset.apply_along(axis, |_| -to));

        let stopped = (speed < 0. && to <= px(0.)) || (speed > 0. && to >= end);
        if stopped {
            self.stepped.set(None);
        }

        !stopped
    }
}

/// The speed for a pointer `at` pixels into a list `extent` long: none in the middle, and
/// rising with the square of the depth into the band at either end.
fn edge_speed(at: f32, extent: f32) -> f32 {
    let band = BAND.min(extent / 3.);
    if band <= 0. {
        return 0.;
    }

    let depth = if at < band {
        (at - band) / band
    } else if at > extent - band {
        (at - (extent - band)) / band
    } else {
        0.
    };
    let depth = depth.clamp(-1., 1.);

    depth * depth.abs() * TOP_SPEED
}

#[cfg(test)]
mod tests {
    use gpui::{point, size};

    use super::*;

    #[test]
    fn the_middle_of_a_list_scrolls_nothing() {
        assert_eq!(edge_speed(200., 400.), 0.);
        assert_eq!(edge_speed(BAND, 400.), 0.);
        assert_eq!(edge_speed(400. - BAND, 400.), 0.);
    }

    #[test]
    fn the_edges_scroll_fastest_and_each_its_own_way() {
        assert_eq!(edge_speed(0., 400.), -TOP_SPEED);
        assert_eq!(edge_speed(400., 400.), TOP_SPEED);
        assert_eq!(edge_speed(-20., 400.), -TOP_SPEED);
    }

    #[test]
    fn halfway_into_the_band_is_a_quarter_of_the_speed() {
        assert_eq!(edge_speed(BAND / 2., 400.), -TOP_SPEED / 4.);
        assert_eq!(edge_speed(400. - BAND / 2., 400.), TOP_SPEED / 4.);
    }

    #[test]
    fn a_short_list_keeps_a_middle_that_scrolls_nothing() {
        assert_eq!(edge_speed(45., 90.), 0.);
        assert_eq!(edge_speed(15., 90.), -TOP_SPEED / 4.);
        assert_eq!(edge_speed(10., 0.), 0.);
    }

    #[test]
    fn a_pointer_off_the_list_aims_nothing() {
        let edge = EdgeScroll::default();
        let viewport = Bounds::new(point(px(100.), px(100.)), size(px(300.), px(400.)));

        assert!(edge.aim(point(px(200.), px(110.)), viewport, Axis::Vertical));
        assert!(!edge.aim(point(px(50.), px(110.)), viewport, Axis::Vertical));
        assert!(!edge.aim(point(px(200.), px(300.)), viewport, Axis::Vertical));
        assert!(edge.aim(point(px(110.), px(300.)), viewport, Axis::Horizontal));
    }

    #[test]
    fn a_step_with_the_drag_let_go_stops_the_scroll() {
        let edge = EdgeScroll::default();
        let viewport = Bounds::new(point(px(0.), px(0.)), size(px(300.), px(400.)));
        edge.aim(point(px(10.), px(395.)), viewport, Axis::Vertical);

        assert!(!edge.step(&ScrollHandle::new(), Axis::Vertical, false));
        assert_eq!(edge.speed.get(), 0.);
    }
}
