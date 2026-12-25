use std::cell::Cell;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gpui::{
    Along, App, Axis, BorderStyle, Bounds, Context, MouseButton, MouseMoveEvent, MouseUpEvent,
    PathBuilder, Pixels, Point, ScrollHandle, UniformListScrollHandle, Window, fill, outline,
    point, px, size,
};
use rox_design::{palette, tokens};

thread_local! {
    static PRESS_SCRUBS: Cell<bool> = const { Cell::new(false) };
}

pub fn forget_press_scrub() {
    PRESS_SCRUBS.set(false);
}

pub fn press_scrubs() -> bool {
    PRESS_SCRUBS.get()
}

#[derive(Clone, Default)]
pub struct ScrubState {
    bounds: Arc<Mutex<Option<Bounds<Pixels>>>>,
    dragging: Arc<AtomicBool>,
    hover: Arc<Mutex<Option<f32>>>,
}

impl ScrubState {
    pub fn id(&self) -> usize {
        Arc::as_ptr(&self.bounds) as usize
    }

    pub fn set_bounds(&self, bounds: Bounds<Pixels>) {
        *self.bounds.lock().unwrap() = Some(bounds);
    }

    pub fn bounds(&self) -> Option<Bounds<Pixels>> {
        *self.bounds.lock().unwrap()
    }

    pub fn width(&self) -> Option<f32> {
        let bounds = (*self.bounds.lock().unwrap())?;

        Some(f32::from(bounds.size.width)).filter(|w| *w > 0.0)
    }

    pub fn begin(&self) {
        self.dragging.store(true, Ordering::Relaxed);
        PRESS_SCRUBS.set(true);
    }

    pub fn end(&self) {
        self.dragging.store(false, Ordering::Relaxed);
    }

    pub fn is_dragging(&self) -> bool {
        self.dragging.load(Ordering::Relaxed)
    }

    pub fn fraction(&self, x: Pixels) -> Option<f32> {
        let bounds = (*self.bounds.lock().unwrap())?;
        let w = f32::from(bounds.size.width);
        if w <= 0.0 {
            return None;
        }
        Some((f32::from(x - bounds.origin.x) / w).clamp(0.0, 1.0))
    }

    /// The fraction on a vertical track, which fills from the bottom: the top edge is 1.
    pub fn fraction_vertical(&self, y: Pixels) -> Option<f32> {
        let bounds = (*self.bounds.lock().unwrap())?;
        let h = f32::from(bounds.size.height);
        if h <= 0.0 {
            return None;
        }
        Some((1.0 - f32::from(y - bounds.origin.y) / h).clamp(0.0, 1.0))
    }

    /// Where the pointer sits around a dial, as a fraction of a turn that starts and ends at the
    /// bottom, so straight up is a half. Too near the middle to have a direction, it's `None`.
    pub fn fraction_around(&self, at: Point<Pixels>) -> Option<f32> {
        let bounds = (*self.bounds.lock().unwrap())?;
        let centre = bounds.center();
        let (dx, dy) = (f32::from(at.x - centre.x), f32::from(at.y - centre.y));
        if dx.hypot(dy) < 2.0 {
            return None;
        }

        Some(dial_fraction(dx.atan2(-dy).to_degrees()))
    }

    pub fn set_hover(&self, fraction: Option<f32>) -> bool {
        let mut current = self.hover.lock().unwrap();
        if *current == fraction {
            return false;
        }
        *current = fraction;
        true
    }

    pub fn hover(&self) -> Option<f32> {
        *self.hover.lock().unwrap()
    }
}

pub fn paint_slider(
    fraction: f32,
    dimmed: bool,
    look: tokens::SliderLook,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    paint_slider_marked(
        fraction,
        None,
        dimmed,
        look,
        bounds,
        Axis::Horizontal,
        window,
    );
}

/// Where 100% sits on a volume slider that reaches past it.
pub const VOLUME_UNITY: f32 = 0.75;

/// A volume's place on its slider. Under a ceiling of 100% that's the volume itself; above it,
/// 0 to 100% takes the first three quarters and the boost the last quarter.
pub fn volume_fraction(volume: f32, ceiling: f32) -> f32 {
    if ceiling <= 1.0 {
        return volume.clamp(0.0, 1.0);
    }

    let fraction = if volume <= 1.0 {
        volume * VOLUME_UNITY
    } else {
        VOLUME_UNITY + (volume - 1.0) / (ceiling - 1.0) * (1.0 - VOLUME_UNITY)
    };
    fraction.clamp(0.0, 1.0)
}

/// The volume at a place on its slider, the inverse of `volume_fraction`.
pub fn fraction_volume(fraction: f32, ceiling: f32) -> f32 {
    let fraction = fraction.clamp(0.0, 1.0);
    if ceiling <= 1.0 {
        return fraction;
    }

    if fraction <= VOLUME_UNITY {
        fraction / VOLUME_UNITY
    } else {
        1.0 + (fraction - VOLUME_UNITY) / (1.0 - VOLUME_UNITY) * (ceiling - 1.0)
    }
}

/// With boost allowed, a tick marks 100% and the fill past it is red. The warning tone is amber,
/// which the stock dark accent is too, so it wouldn't show there. Without boost,
/// it's the plain slider.
pub fn paint_volume_slider(
    volume: f32,
    ceiling: f32,
    dimmed: bool,
    look: tokens::SliderLook,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let unity = (ceiling > 1.0).then_some(VOLUME_UNITY);
    let fraction = volume_fraction(volume, ceiling);
    paint_slider_marked(
        fraction,
        unity,
        dimmed,
        look,
        bounds,
        Axis::Horizontal,
        window,
    );
}

/// `paint_volume_slider` on an upright track that fills from the bottom.
pub fn paint_volume_slider_vertical(
    volume: f32,
    ceiling: f32,
    dimmed: bool,
    look: tokens::SliderLook,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let unity = (ceiling > 1.0).then_some(VOLUME_UNITY);
    let fraction = volume_fraction(volume, ceiling);
    paint_slider_marked(
        fraction,
        unity,
        dimmed,
        look,
        bounds,
        Axis::Vertical,
        window,
    );
}

/// Measures run along the track from its start and across it from its near edge. A vertical
/// track starts at the bottom.
fn paint_slider_marked(
    fraction: f32,
    unity: Option<f32>,
    dimmed: bool,
    look: tokens::SliderLook,
    bounds: Bounds<Pixels>,
    axis: Axis,
    window: &mut Window,
) {
    let track_h = tokens::SLIDER_TRACK_H;
    let knob = if look.knob { tokens::SLIDER_KNOB } else { 0.0 };

    let (w, h) = match axis {
        Axis::Horizontal => (bounds.size.width, bounds.size.height),
        Axis::Vertical => (bounds.size.height, bounds.size.width),
    };
    let (w, h) = (f32::from(w), f32::from(h));
    if w <= knob || h <= 0.0 {
        return;
    }

    let rect = |along: f32, across: f32, length: f32, thickness: f32| match axis {
        Axis::Horizontal => Bounds::new(
            point(bounds.origin.x + px(along), bounds.origin.y + px(across)),
            size(px(length), px(thickness)),
        ),
        Axis::Vertical => Bounds::new(
            point(
                bounds.origin.x + px(across),
                bounds.origin.y + px(w - along - length),
            ),
            size(px(thickness), px(length)),
        ),
    };

    let at = |fraction: f32| knob / 2.0 + fraction.clamp(0.0, 1.0) * (w - knob);
    let knob_x = at(fraction);
    let track_y = (h - track_h) / 2.0;
    let track_r = px(look.rounding.min(track_h / 2.0));

    window.paint_quad(
        fill(
            rect(0.0, track_y, w, track_h),
            palette::alpha(palette::accent(), 0x33),
        )
        .corner_radii(track_r),
    );

    let dimmed_fill = if look.knob { 0x33 } else { 0x80 };
    let tone = |color| match dimmed {
        true => palette::alpha(color, dimmed_fill),
        false => color,
    };
    window.paint_quad(
        fill(rect(0.0, track_y, knob_x, track_h), tone(palette::accent()))
            .corner_radii(track_r.min(px(knob_x / 2.0))),
    );

    if let Some(edge) = palette::control_edge() {
        window.paint_quad(
            outline(
                rect(0.0, track_y - 1.0, w, track_h + 2.0),
                edge,
                BorderStyle::Solid,
            )
            .corner_radii(track_r + px(1.)),
        );
    }

    if let Some(unity) = unity {
        let unity_x = at(unity);

        // The boost part of the fill, over the plain fill it extends.
        if knob_x > unity_x {
            let boost_w = knob_x - unity_x;
            window.paint_quad(
                fill(
                    rect(unity_x, track_y, boost_w, track_h),
                    tone(palette::tone_bad()),
                )
                .corner_radii(track_r.min(px(boost_w / 2.0))),
            );
        }

        let tick_w = 2.0;
        let tick_h = (track_h * 3.0).min(h);
        window.paint_quad(fill(
            rect(unity_x - tick_w / 2.0, (h - tick_h) / 2.0, tick_w, tick_h),
            palette::text_muted(),
        ));
    }

    if !look.knob {
        return;
    }

    window.paint_quad(
        fill(
            rect(knob_x - knob / 2.0, (h - knob) / 2.0, knob, knob),
            if dimmed {
                palette::text_dim()
            } else {
                palette::highlight()
            },
        )
        .corner_radii(px(look.rounding.min(knob / 2.0)))
        .border_widths(px(match palette::control_edge().is_some() {
            true => 1.,
            false => 0.,
        }))
        .border_color(palette::bg_root_opaque()),
    );
}

/// A heading clockwise from straight up, in degrees, as a dial's fraction.
fn dial_fraction(degrees: f32) -> f32 {
    ((degrees + 180.0) / 360.0).clamp(0.0, 1.0)
}

/// A point on a dial's rim, `degrees` clockwise from straight up.
fn on_dial(centre: Point<Pixels>, radius: f32, degrees: f32) -> Point<Pixels> {
    let (sin, cos) = degrees.to_radians().sin_cos();
    point(centre.x + px(radius * sin), centre.y - px(radius * cos))
}

/// A round control that points where its value does: straight up is the middle of the range and
/// the bottom is both ends. The arc from the top shows how far it's turned and which way.
pub fn paint_dial(fraction: f32, bounds: Bounds<Pixels>, window: &mut Window) {
    let side = f32::from(bounds.size.width.min(bounds.size.height));
    if side <= 4.0 {
        return;
    }

    let centre = bounds.center();
    let radius = side / 2.0;
    let face = Bounds::new(
        point(centre.x - px(radius), centre.y - px(radius)),
        size(px(side), px(side)),
    );
    window.paint_quad(
        fill(face, palette::bg_control())
            .corner_radii(px(radius))
            .border_widths(px(1.))
            .border_color(palette::control_edge().unwrap_or_else(palette::border_light)),
    );

    let degrees = fraction.clamp(0.0, 1.0) * 360.0 - 180.0;
    let rim = radius - 3.0;

    if degrees.abs() >= 1.0 {
        let mut arc = PathBuilder::stroke(px(2.));
        arc.move_to(on_dial(centre, rim, 0.0));
        arc.arc_to(
            point(px(rim), px(rim)),
            px(0.),
            false,
            degrees > 0.0,
            on_dial(centre, rim, degrees),
        );
        if let Ok(path) = arc.build() {
            window.paint_path(path, palette::accent());
        }
    }

    let mut needle = PathBuilder::stroke(px(2.));
    needle.move_to(centre);
    needle.line_to(on_dial(centre, rim, degrees));
    if let Ok(path) = needle.build() {
        window.paint_path(path, palette::text());
    }
}

pub const RESUME_IDLE: Duration = Duration::from_secs(12);

#[derive(Clone, Default)]
pub struct ResumeIdle {
    at: Arc<Mutex<Option<Instant>>>,
    armed: Arc<AtomicBool>,
}

impl ResumeIdle {
    pub fn touch<P: 'static>(&self, cx: &mut Context<P>, resume: fn(&mut P, &mut Context<P>)) {
        *self.at.lock().unwrap() = Some(Instant::now());
        if self.armed.swap(true, Ordering::AcqRel) {
            return;
        }
        let at = self.at.clone();
        let armed = self.armed.clone();
        cx.spawn(async move |this, cx| {
            loop {
                let Some(last) = *at.lock().unwrap() else {
                    break;
                };
                let remaining = RESUME_IDLE.saturating_sub(last.elapsed());
                if remaining.is_zero() {
                    break;
                }
                cx.background_executor().timer(remaining).await;
            }
            armed.store(false, Ordering::Release);
            this.update(cx, resume).ok();
        })
        .detach();
    }
}

#[derive(Clone, Default)]
pub struct FlickState {
    inner: Arc<Mutex<FlickInner>>,
    dragging: Arc<AtomicBool>,
}

#[derive(Default)]
struct FlickInner {
    samples: VecDeque<(f32, Instant)>,
    travel: f32,
    velocity: f32,
}

const FLICK_DEAD_ZONE: f32 = 4.0;

const FLICK_DECAY: f32 = 0.02;

const FLICK_REST: f32 = 12.0;

const FLICK_WINDOW: f32 = 0.1;

impl FlickState {
    pub fn begin(&self, y: Pixels) {
        let mut inner = self.inner.lock().unwrap();
        inner.samples.clear();
        inner.samples.push_back((f32::from(y), Instant::now()));
        inner.travel = 0.0;
        inner.velocity = 0.0;
        self.dragging.store(true, Ordering::Relaxed);
    }

    pub fn is_dragging(&self) -> bool {
        self.dragging.load(Ordering::Relaxed)
    }

    pub fn scrolled(&self) -> bool {
        self.inner.lock().unwrap().travel > FLICK_DEAD_ZONE
    }

    fn track(&self, y: Pixels) -> f32 {
        let mut inner = self.inner.lock().unwrap();
        let y = f32::from(y);
        let Some(&(last_y, _)) = inner.samples.back() else {
            return 0.0;
        };
        let now = Instant::now();
        inner.samples.push_back((y, now));
        while inner
            .samples
            .front()
            .is_some_and(|&(_, at)| now.duration_since(at).as_secs_f32() > FLICK_WINDOW)
        {
            inner.samples.pop_front();
        }
        let dy = y - last_y;
        inner.travel += dy.abs();
        if inner.travel > FLICK_DEAD_ZONE {
            dy
        } else {
            0.0
        }
    }

    fn end(&self) {
        self.dragging.store(false, Ordering::Relaxed);
        let mut inner = self.inner.lock().unwrap();
        let now = Instant::now();
        while inner
            .samples
            .front()
            .is_some_and(|&(_, at)| now.duration_since(at).as_secs_f32() > FLICK_WINDOW)
        {
            inner.samples.pop_front();
        }
        inner.velocity = match (inner.samples.front(), inner.samples.back()) {
            (Some(&(y0, t0)), Some(&(y1, t1))) if t1 > t0 => {
                (y1 - y0) / t1.duration_since(t0).as_secs_f32()
            }
            _ => 0.0,
        };
        inner.samples.clear();
    }

    /// `still` is Reduce Motion: a release lands where it was let go.
    pub fn coast(&self, dt: f32, still: bool) -> Option<f32> {
        if self.is_dragging() {
            return None;
        }
        let mut inner = self.inner.lock().unwrap();
        if still || inner.velocity.abs() < FLICK_REST {
            inner.velocity = 0.0;
            return None;
        }
        let dy = inner.velocity * dt;
        inner.velocity *= FLICK_DECAY.powf(dt);
        Some(dy)
    }
}

/// Call from paint: window handlers last one frame. `apply` must notify so they re-arm.
pub fn flick_on_paint_axis(
    flick: &FlickState,
    axis: Axis,
    window: &mut Window,
    apply: impl Fn(f32, &mut App) + 'static,
) {
    if !flick.is_dragging() {
        return;
    }
    window.on_mouse_event({
        let flick = flick.clone();
        move |event: &MouseMoveEvent, phase, _, cx| {
            if !phase.bubble() || !flick.is_dragging() {
                return;
            }
            // A release outside the window never fires the up handler.
            if event.pressed_button != Some(MouseButton::Left) {
                flick.end();
                return;
            }
            let d = flick.track(event.position.along(axis));
            if d != 0.0 {
                apply(d, cx);
            }
        }
    });
    window.on_mouse_event({
        let flick = flick.clone();
        move |_: &MouseUpEvent, phase, _, _| {
            if phase.bubble() {
                flick.end();
            }
        }
    });
}

/// The handle's `item` size is the viewport despite the name.
pub fn glide_target(handle: &UniformListScrollHandle, ix: usize, count: usize) -> Option<Pixels> {
    if count == 0 {
        return None;
    }
    let sizes = handle.0.borrow().last_item_size?;
    let item_h = sizes.contents.height / count as f32;
    let viewport_h = sizes.item.height;
    if viewport_h <= px(0.) {
        return None;
    }
    let y = item_h * ix as f32 - (viewport_h - item_h) * 0.5;
    let max = (sizes.contents.height - viewport_h).max(px(0.));
    Some(y.clamp(px(0.), max))
}

pub fn glide_step(handle: &UniformListScrollHandle, target: Pixels, dt: f32) -> bool {
    let base = handle.0.borrow().base_handle.clone();
    let mut offset = base.offset();
    let current = -offset.y;
    let diff = target - current;
    if diff.abs() < px(1.) {
        offset.y = -target;
        base.set_offset(offset);
        return false;
    }

    let step = 1.0 - (0.08_f32).powf(dt * 10.0);
    offset.y = -(current + diff * step.clamp(0.0, 1.0));
    base.set_offset(offset);
    true
}

pub fn glide_target_axis(
    handle: &ScrollHandle,
    axis: Axis,
    ix: usize,
    count: usize,
) -> Option<Pixels> {
    if count == 0 {
        return None;
    }
    let viewport = handle.bounds().size.along(axis);
    if viewport <= px(0.) {
        return None;
    }

    let max = handle.max_offset().along(axis);
    let item = (max + viewport) / count as f32;
    let target = item * ix as f32 - (viewport - item) * 0.5;
    Some(target.clamp(px(0.), max))
}

/// Whether the item at `ix` of `count` equal ones lies whole inside the viewport. True
/// while the viewport has no size, since nothing can be brought into it then.
pub fn item_in_view(handle: &ScrollHandle, axis: Axis, ix: usize, count: usize) -> bool {
    let viewport = handle.bounds().size.along(axis);
    let extent = handle.max_offset().along(axis) + viewport;

    spans(
        f32::from(viewport),
        f32::from(extent),
        f32::from(-handle.offset().along(axis)),
        ix,
        count,
    )
}

fn spans(viewport: f32, extent: f32, scrolled: f32, ix: usize, count: usize) -> bool {
    if viewport <= 0. || count == 0 {
        return true;
    }

    let item = extent / count as f32;
    let start = item * ix as f32;

    start >= scrolled - 1. && start + item <= scrolled + viewport + 1.
}

pub fn glide_target_at(
    handle: &ScrollHandle,
    axis: Axis,
    origin: Pixels,
    extent: Pixels,
) -> Option<Pixels> {
    let viewport = handle.bounds().size.along(axis);
    if viewport <= px(0.) {
        return None;
    }
    let max = handle.max_offset().along(axis);
    Some((origin - (viewport - extent) * 0.5).clamp(px(0.), max))
}

pub fn glide_snap_axis(handle: &ScrollHandle, axis: Axis, target: Pixels) -> bool {
    let offset = handle.offset();
    if (-offset.along(axis) - target).abs() < px(1.) {
        return true;
    }
    handle.set_offset(offset.apply_along(axis, |_| -target));
    false
}

pub fn glide_step_axis(handle: &ScrollHandle, axis: Axis, target: Pixels, dt: f32) -> bool {
    let offset = handle.offset();
    let current = -offset.along(axis);
    let diff = target - current;
    if diff.abs() < px(1.) {
        handle.set_offset(offset.apply_along(axis, |_| -target));
        return false;
    }

    let step = 1.0 - (0.08_f32).powf(dt * 10.0);
    let next = current + diff * step.clamp(0.0, 1.0);
    handle.set_offset(offset.apply_along(axis, |_| -next));
    true
}

/// Call from paint: window handlers last one frame. `apply` must notify so they re-arm.
pub fn scrub_on_paint(
    scrub: &ScrubState,
    window: &mut Window,
    apply: impl Fn(f32, &mut App) + 'static,
) {
    scrub_on_paint_by(scrub, window, |scrub, at| scrub.fraction(at.x), apply);
}

/// `scrub_on_paint` for a vertical track, read through `ScrubState::fraction_vertical`.
pub fn scrub_on_paint_vertical(
    scrub: &ScrubState,
    window: &mut Window,
    apply: impl Fn(f32, &mut App) + 'static,
) {
    scrub_on_paint_by(
        scrub,
        window,
        |scrub, at| scrub.fraction_vertical(at.y),
        apply,
    );
}

/// `scrub_on_paint` for a dial, read through `ScrubState::fraction_around`.
pub fn scrub_on_paint_around(
    scrub: &ScrubState,
    window: &mut Window,
    apply: impl Fn(f32, &mut App) + 'static,
) {
    scrub_on_paint_by(scrub, window, |scrub, at| scrub.fraction_around(at), apply);
}

fn scrub_on_paint_by(
    scrub: &ScrubState,
    window: &mut Window,
    fraction: fn(&ScrubState, Point<Pixels>) -> Option<f32>,
    apply: impl Fn(f32, &mut App) + 'static,
) {
    if !scrub.is_dragging() {
        return;
    }
    window.on_mouse_event({
        let scrub = scrub.clone();
        move |event: &MouseMoveEvent, phase, _, cx| {
            if !phase.bubble() || !scrub.is_dragging() {
                return;
            }
            // A release outside the window never fires the up handler.
            if event.pressed_button != Some(MouseButton::Left) {
                scrub.end();
                return;
            }
            if let Some(fraction) = fraction(&scrub, event.position) {
                apply(fraction, cx);
            }
        }
    });
    window.on_mouse_event({
        let scrub = scrub.clone();
        move |_: &MouseUpEvent, phase, _, _| {
            if phase.bubble() {
                scrub.end();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{
        FlickState, ScrubState, VOLUME_UNITY, forget_press_scrub, fraction_volume, press_scrubs,
        spans, volume_fraction,
    };

    #[test]
    fn an_item_is_in_view_when_the_viewport_holds_all_of_it() {
        // Ten lines of 100 in a viewport of 300, scrolled to 250: line 3 is whole, lines
        // 2 and 5 are cut by an edge.
        assert!(spans(300., 1000., 250., 3, 10));
        assert!(spans(300., 1000., 250., 4, 10));
        assert!(!spans(300., 1000., 250., 2, 10));
        assert!(!spans(300., 1000., 250., 5, 10));
        assert!(!spans(300., 1000., 250., 9, 10));

        assert!(
            spans(0., 1000., 250., 9, 10),
            "no viewport to bring it into"
        );
        assert!(spans(300., 0., 0., 0, 0), "nothing listed");
    }

    #[test]
    fn a_dial_reads_up_as_the_middle_and_the_bottom_as_both_ends() {
        assert_eq!(super::dial_fraction(0.0), 0.5);
        assert_eq!(super::dial_fraction(90.0), 0.75);
        assert_eq!(super::dial_fraction(-90.0), 0.25);
        assert_eq!(super::dial_fraction(180.0), 1.0);
        assert_eq!(super::dial_fraction(-180.0), 0.0);
    }

    #[test]
    fn without_boost_the_volume_slider_is_the_volume() {
        for volume in [0.0, 0.25, 0.5, 1.0] {
            assert_eq!(volume_fraction(volume, 1.0), volume);
            assert_eq!(fraction_volume(volume, 1.0), volume);
        }
        assert_eq!(volume_fraction(1.5, 1.0), 1.0);
    }

    #[test]
    fn with_boost_100_percent_sits_at_three_quarters() {
        assert_eq!(volume_fraction(1.0, 2.0), VOLUME_UNITY);
        assert_eq!(volume_fraction(0.5, 2.0), 0.375);
        assert_eq!(volume_fraction(1.5, 2.0), 0.875);
        assert_eq!(volume_fraction(2.0, 2.0), 1.0);

        for volume in [0.0, 0.3, 1.0, 1.2, 2.0] {
            let back = fraction_volume(volume_fraction(volume, 2.0), 2.0);
            assert!((back - volume).abs() < 1e-5, "{volume} came back as {back}");
        }
    }

    #[test]
    fn a_scrub_claims_the_press_it_began_on() {
        forget_press_scrub();
        assert!(!press_scrubs());

        let scrub = ScrubState::default();
        scrub.begin();
        assert!(press_scrubs());

        scrub.end();
        assert!(press_scrubs());

        forget_press_scrub();
        assert!(!press_scrubs());
    }

    #[test]
    fn reduce_motion_lands_a_flick_where_it_was_let_go() {
        let flick = FlickState::default();
        flick.inner.lock().unwrap().velocity = 800.0;
        assert_eq!(flick.coast(0.5, false), Some(400.0));
        assert!(flick.coast(0.5, true).is_none());
        assert!(flick.coast(0.5, false).is_none());
    }
}
