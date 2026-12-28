use std::borrow::Cow;
use std::cell::Cell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use rox_canvas::{CanvasItem, CanvasState, Idle, Live};
use rox_panel_api::signal_ui::{self, RouteTargets};
use rox_viz::signal::{Route, SignalHub};

pub(crate) const PROPERTIES: [&str; 8] = ["opacity", "scale", "x", "y", "z", "rx", "ry", "rz"];

const REST_EASE: Duration = Duration::from_millis(600);

const NEW_SWAY_UNITS: f32 = 40.;
const NEW_SWAY_DEGREES: f32 = 15.;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Property {
    Opacity,
    Scale,
    Position(usize),
    Rotation(usize),
}

impl Property {
    fn parse(name: &str) -> Option<Property> {
        Some(match name {
            "opacity" => Property::Opacity,
            "scale" => Property::Scale,
            "x" => Property::Position(0),
            "y" => Property::Position(1),
            "z" => Property::Position(2),
            "rx" => Property::Rotation(0),
            "ry" => Property::Rotation(1),
            "rz" => Property::Rotation(2),
            _ => return None,
        })
    }

    fn label(self) -> String {
        let key = match self {
            Property::Opacity => "canvas-item-opacity",
            Property::Scale => "canvas-item-scale",
            Property::Position(axis) => [
                "canvas-item-position-x",
                "canvas-item-position-y",
                "canvas-item-position-z",
            ][axis],
            Property::Rotation(axis) => [
                "canvas-item-rotation-x",
                "canvas-item-rotation-y",
                "canvas-item-rotation-z",
            ][axis],
        };
        rox_i18n::t!(key).to_string()
    }
}

/// Ids may hold dots, so the property is whatever follows the last one.
fn split(target: &str) -> Option<(&str, Property)> {
    let (id, property) = target.rsplit_once('.')?;
    Some((id, Property::parse(property)?))
}

pub(crate) struct Lives<'a> {
    canvas: &'a CanvasState,
    pub live: HashMap<String, Live>,
}

impl<'a> Lives<'a> {
    pub(crate) fn new(canvas: &'a CanvasState) -> Self {
        Self {
            canvas,
            live: HashMap::new(),
        }
    }
}

impl RouteTargets for Lives<'_> {
    fn targets(&self) -> Vec<(String, String)> {
        let mut targets = Vec::new();
        self.canvas.walk(&mut |item, _| {
            let name = if item.name.is_empty() {
                item.id.as_str()
            } else {
                item.name.as_str()
            };
            for property in PROPERTIES {
                let Some(parsed) = Property::parse(property) else {
                    continue;
                };
                targets.push((
                    format!("{}.{property}", item.id),
                    rox_i18n::t!(
                        "canvas-route-target",
                        item = name.to_string(),
                        property = parsed.label()
                    )
                    .to_string(),
                ));
            }
        });
        targets
    }

    fn apply(&mut self, id: &str, value: f32) {
        let Some((item_id, property)) = split(id) else {
            return;
        };
        let Some(item) = self.canvas.find(item_id) else {
            return;
        };

        let live = self.live.entry(item_id.to_string()).or_default();
        match property {
            Property::Opacity => live.opacity *= value.max(0.),
            Property::Scale => live.scale *= value.max(0.),
            Property::Position(axis) => live.position[axis] += value * item.sway.position[axis],
            Property::Rotation(axis) => live.rotation[axis] += value * item.sway.rotation[axis],
        }
    }
}

impl Lives<'_> {
    pub(crate) fn finish(&mut self) {
        for (id, live) in self.live.iter_mut() {
            if let Some(item) = self.canvas.find(id)
                && item.opacity > 0.
            {
                live.opacity = live.opacity.min(1. / item.opacity);
            }
        }
    }
}

pub(crate) fn sways(target: &str) -> bool {
    split(target).is_some_and(|(_, property)| {
        matches!(property, Property::Position(_) | Property::Rotation(_))
    })
}

/// The routes that move something painted. A canvas whose routes all drive hidden items draws no
/// frames for them.
pub(crate) fn seen<'a>(routes: &'a [Route], gone: &[String]) -> Cow<'a, [Route]> {
    if gone.is_empty() {
        return Cow::Borrowed(routes);
    }

    let unseen = |route: &Route| {
        split(&route.target).is_some_and(|(id, _)| gone.iter().any(|gone| gone == id))
    };
    Cow::Owned(
        routes
            .iter()
            .filter(|route| !unseen(route))
            .cloned()
            .collect(),
    )
}

pub(crate) fn running(routes: &[Route]) -> bool {
    routes.iter().any(|route| route.enabled)
}

/// A played-out queue can still read as playing, so the queue's end is checked too.
pub(crate) fn playback_running(playing: bool, ended: bool) -> bool {
    playing && !ended
}

fn lives_from(
    canvas: &CanvasState,
    factors: &[(String, f32)],
    weight: f32,
) -> HashMap<String, Live> {
    if weight <= 0. {
        return HashMap::new();
    }

    let mut lives = Lives::new(canvas);
    for (target, factor) in factors {
        lives.apply(target, *factor);
    }
    lives.finish();

    if weight < 1. {
        for live in lives.live.values_mut() {
            *live = blend(&Live::default(), live, weight);
        }
    }
    lives.live
}

fn blend(from: &Live, to: &Live, weight: f32) -> Live {
    let mix = |a: f32, b: f32| a + (b - a) * weight;

    Live {
        position: std::array::from_fn(|axis| mix(from.position[axis], to.position[axis])),
        rotation: std::array::from_fn(|axis| mix(from.rotation[axis], to.rotation[axis])),
        scale: mix(from.scale, to.scale),
        opacity: mix(from.opacity, to.opacity),
    }
}

fn blend_all(
    from: &HashMap<String, Live>,
    to: HashMap<String, Live>,
    weight: f32,
) -> HashMap<String, Live> {
    let mut out = to;
    for (id, live) in out.iter_mut() {
        *live = blend(from.get(id).unwrap_or(&Live::default()), live, weight);
    }
    for (id, live) in from {
        out.entry(id.clone())
            .or_insert_with(|| blend(live, &Live::default(), weight));
    }
    out
}

/// Reading them advances the hub.
fn factors(routes: &[Route], hub: &SignalHub) -> Vec<(String, f32)> {
    struct Collect(Vec<(String, f32)>);

    impl RouteTargets for Collect {
        fn targets(&self) -> Vec<(String, String)> {
            Vec::new()
        }

        fn apply(&mut self, id: &str, value: f32) {
            self.0.push((id.to_string(), value));
        }
    }

    let mut out = Collect(Vec::new());
    signal_ui::apply_routes(routes, hub, &mut out);
    out.0
}

#[derive(Default)]
pub(crate) struct Motion {
    running: Option<bool>,
    edge: Option<(Instant, f32)>,
    held: HashMap<String, Live>,
    born: Option<Instant>,
    /// Whether the canvas has drawn since `ask` last said yes.
    drawn: bool,
}

pub(crate) struct Pose {
    pub lives: HashMap<String, Live>,
    pub more: bool,
    pub drifts: bool,
}

impl Motion {
    fn weight(&self, now: Instant) -> f32 {
        let target = if self.running == Some(true) { 1. } else { 0. };
        let Some((at, from)) = self.edge else {
            return target;
        };

        let t = now.saturating_duration_since(at).as_secs_f32() / REST_EASE.as_secs_f32();
        if t >= 1. {
            return target;
        }

        let eased = t * t * (3. - 2. * t);
        from + (target - from) * eased
    }

    fn note(&mut self, running: bool, now: Instant) {
        match self.running {
            Some(was) if was != running => {
                let weight = self.weight(now);
                self.running = Some(running);
                self.edge = Some((now, weight));
            }
            Some(_) => {}
            None => self.running = Some(running),
        }
    }

    /// Whether a player tick should redraw the canvas. One that hasn't drawn since the last ask is
    /// off screen or already has a frame coming.
    pub(crate) fn ask(&mut self, running: bool) -> bool {
        if !self.drawn || !self.wants(running) {
            return false;
        }

        self.drawn = false;
        true
    }

    fn wants(&self, running: bool) -> bool {
        running || self.running != Some(running)
    }

    pub(crate) fn pose(
        &mut self,
        canvas: &CanvasState,
        running: bool,
        now: Instant,
        live: impl FnOnce() -> (Vec<(String, f32)>, bool),
    ) -> Pose {
        self.note(running, now);

        if !running && canvas.idle == Idle::Hold {
            self.edge = None;
            return Pose {
                lives: self.held.clone(),
                more: false,
                drifts: false,
            };
        }

        let weight = self.weight(now);
        let easing = self.edge.is_some() && weight != if running { 1. } else { 0. };
        if !running && weight <= 0. {
            return Pose {
                lives: HashMap::new(),
                more: false,
                drifts: false,
            };
        }

        let (factors, moving) = live();
        let lives = match canvas.idle {
            Idle::Rest => lives_from(canvas, &factors, weight),
            Idle::Hold => blend_all(&self.held, lives_from(canvas, &factors, 1.), weight),
        };

        if running {
            self.held = lives.clone();
        }

        Pose {
            more: easing || (running && moving),
            drifts: false,
            lives,
        }
    }
}

pub(crate) fn pose(
    motion: &mut Motion,
    canvas: &CanvasState,
    routes: &[Route],
    running: bool,
    still: bool,
    hub: &SignalHub,
) -> Pose {
    motion.drawn = true;
    let now = Instant::now();

    let music = routes
        .iter()
        .any(|route| route.enabled && route.time.is_none());
    let pose = if music {
        motion.pose(canvas, running, now, || {
            let factors = factors(routes, hub);
            (factors, hub.live() || hub.settling())
        })
    } else {
        Pose {
            lives: HashMap::new(),
            more: false,
            drifts: false,
        }
    };

    let seconds = (!still).then(|| motion.clock(now));
    over_time(canvas, routes, seconds, pose)
}

thread_local! {
    static CLOCK_HELD: Cell<Option<f64>> = const { Cell::new(None) };
}

#[cfg(debug_assertions)]
pub(crate) fn hold_clock(seconds: Option<f64>) {
    CLOCK_HELD.set(seconds);
}

pub(crate) fn held_clock() -> Option<f64> {
    CLOCK_HELD.get()
}

impl Motion {
    fn clock(&mut self, now: Instant) -> f64 {
        let born = *self.born.get_or_insert(now);
        if let Some(held) = CLOCK_HELD.get() {
            return held;
        }
        now.saturating_duration_since(born).as_secs_f64()
    }
}

fn over_time(canvas: &CanvasState, routes: &[Route], seconds: Option<f64>, pose: Pose) -> Pose {
    if !signal_ui::timed(routes) {
        return pose;
    }

    let mut lives = Lives::new(canvas);
    lives.live = pose.lives;
    match seconds {
        Some(seconds) => signal_ui::apply_time_routes(routes, seconds, &mut lives),
        None => at_rest(routes, &mut lives),
    }
    lives.finish();

    Pose {
        lives: lives.live,
        more: pose.more,
        drifts: seconds.is_some(),
    }
}

fn at_rest(routes: &[Route], lives: &mut Lives) {
    for route in routes {
        let Some(wave) = route.time.filter(|_| route.enabled) else {
            continue;
        };

        let mut value = signal_ui::span(route, wave.at(0.));
        if fades(&route.target) {
            value = value.max(signal_ui::span(route, 0.5));
        }
        lives.apply(&route.target, value);
    }
}

fn fades(target: &str) -> bool {
    split(target).is_some_and(|(_, property)| property == Property::Opacity)
}

pub(crate) fn live_for(lives: &HashMap<String, Live>, item: &CanvasItem) -> Live {
    lives.get(&item.id).copied().unwrap_or_default()
}

pub(crate) fn prune(routes: &mut Vec<Route>, canvas: &CanvasState) {
    routes.retain(|route| match route.target.rsplit_once('.') {
        Some((id, _)) => canvas.find(id).is_some(),
        None => true,
    });
}

pub(crate) fn sway_new(before: &[Route], after: &[Route], canvas: &mut CanvasState) {
    for route in after {
        if before.iter().any(|old| old.target == route.target) {
            continue;
        }
        let Some((id, property)) = split(&route.target) else {
            continue;
        };
        let Some(item) = canvas.find_mut(id) else {
            continue;
        };

        match property {
            Property::Position(axis) if item.sway.position[axis] == 0. => {
                item.sway.position[axis] = NEW_SWAY_UNITS;
            }
            Property::Rotation(axis) if item.sway.rotation[axis] == 0. => {
                item.sway.rotation[axis] = NEW_SWAY_DEGREES;
            }
            _ => {}
        }
    }
}

pub(crate) fn same(a: &[Route], b: &[Route]) -> bool {
    a == b
}

#[derive(Clone)]
pub(crate) struct Snapshot {
    pub canvas: CanvasState,
    pub routes: Vec<Route>,
}

impl PartialEq for Snapshot {
    fn eq(&self, other: &Self) -> bool {
        self.canvas == other.canvas && same(&self.routes, &other.routes)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use rox_canvas::{Content, Sway};
    use rox_viz::signal::{Curve, Shape, Wave};

    use super::*;
    use crate::canvas::edit::{self, History};

    fn item(id: &str) -> CanvasItem {
        CanvasItem {
            id: id.to_string(),
            ..CanvasItem::default()
        }
    }

    fn route(target: &str) -> Route {
        Route {
            target: target.to_string(),
            ..Route::default()
        }
    }

    fn canvas(items: Vec<CanvasItem>) -> CanvasState {
        CanvasState {
            items,
            ..CanvasState::default()
        }
    }

    #[test]
    fn a_route_scales_opacity_by_its_share() {
        let canvas = canvas(vec![CanvasItem {
            opacity: 0.8,
            ..item("logo")
        }]);
        let mut lives = Lives::new(&canvas);

        lives.apply("logo.opacity", 0.5);
        lives.finish();
        assert_eq!(lives.live["logo"].opacity, 0.5);

        let mut lives = Lives::new(&canvas);
        lives.apply("logo.opacity", 3.);
        lives.finish();
        assert_eq!(lives.live["logo"].opacity, 1.25);
    }

    #[test]
    fn a_position_route_with_no_sway_moves_nothing() {
        let canvas = canvas(vec![item("logo")]);
        let mut lives = Lives::new(&canvas);

        lives.apply("logo.x", 1.);
        lives.apply("logo.rz", 1.);
        assert_eq!(lives.live["logo"].position, [0.; 3]);
        assert_eq!(lives.live["logo"].rotation, [0.; 3]);
    }

    #[test]
    fn a_position_route_moves_by_its_share_of_the_sway() {
        let canvas = canvas(vec![CanvasItem {
            sway: Sway {
                position: [0., 40., 0.],
                rotation: [0., 0., 30.],
            },
            ..item("logo")
        }]);
        let mut lives = Lives::new(&canvas);

        lives.apply("logo.y", 0.5);
        lives.apply("logo.rz", 0.25);
        assert_eq!(lives.live["logo"].position, [0., 20., 0.]);
        assert_eq!(lives.live["logo"].rotation, [0., 0., 7.5]);
        assert_eq!(lives.live["logo"].scale, 1.);
    }

    #[test]
    fn an_unknown_target_does_nothing() {
        let canvas = canvas(vec![item("logo")]);
        let mut lives = Lives::new(&canvas);

        lives.apply("ghost.opacity", 0.2);
        lives.apply("logo.wobble", 0.2);
        lives.apply("logo", 0.2);
        assert!(lives.live.is_empty());
    }

    #[test]
    fn routes_on_one_field_add_their_sways_and_multiply_their_shares() {
        let canvas = canvas(vec![CanvasItem {
            opacity: 0.5,
            sway: Sway {
                position: [0., 40., 0.],
                rotation: [0., 0., 30.],
            },
            ..item("logo")
        }]);
        let mut lives = Lives::new(&canvas);

        lives.apply("logo.scale", 0.5);
        lives.apply("logo.scale", 1.5);
        lives.apply("logo.y", 0.5);
        lives.apply("logo.y", -0.25);
        lives.apply("logo.rz", 1.);
        lives.apply("logo.rz", 1.);
        lives.apply("logo.opacity", 4.);
        lives.apply("logo.opacity", 0.25);
        lives.finish();

        let live = lives.live["logo"];
        assert_eq!(live.scale, 0.75);
        assert_eq!(live.position[1], 10.);
        assert_eq!(live.rotation[2], 60.);
        assert_eq!(live.opacity, 1., "the product is capped, not each share");

        let mut lives = Lives::new(&canvas);
        lives.apply("logo.opacity", 0.25);
        lives.apply("logo.opacity", 4.);
        lives.finish();
        assert_eq!(lives.live["logo"].opacity, 1.);
    }

    #[test]
    fn a_share_below_zero_holds_opacity_and_scale_at_zero_and_swings_a_sway() {
        let canvas = canvas(vec![CanvasItem {
            sway: Sway {
                position: [40., 0., 0.],
                ..Sway::default()
            },
            ..item("logo")
        }]);
        let mut lives = Lives::new(&canvas);

        lives.apply("logo.opacity", -0.5);
        lives.apply("logo.scale", -2.);
        lives.apply("logo.x", -1.);
        let live = lives.live["logo"];
        assert_eq!(live.opacity, 0.);
        assert_eq!(live.scale, 0.);
        assert_eq!(live.position[0], -40.);
    }

    #[test]
    fn targets_list_every_item_in_tree_order() {
        let canvas = canvas(vec![
            item("a"),
            CanvasItem {
                content: Content::Group {
                    items: vec![item("b.1"), item("c")],
                },
                ..item("group")
            },
            item("d"),
        ]);
        let targets = Lives::new(&canvas).targets();

        let ids: Vec<&str> = targets
            .iter()
            .step_by(PROPERTIES.len())
            .map(|(id, _)| id.rsplit_once('.').map_or("", |(item, _)| item))
            .collect();
        assert_eq!(ids, ["a", "group", "b.1", "c", "d"]);
        assert_eq!(targets.len(), 5 * PROPERTIES.len());
        assert_eq!(targets[1].0, "a.scale");

        let mut lives = Lives::new(&canvas);
        lives.apply("b.1.opacity", 0.5);
        assert_eq!(lives.live["b.1"].opacity, 0.5);
    }

    #[test]
    fn deleting_an_item_takes_its_routes_and_undo_returns_them() {
        let mut now = Snapshot {
            canvas: canvas(vec![
                item("keep"),
                CanvasItem {
                    content: Content::Group {
                        items: vec![item("inner")],
                    },
                    ..item("group")
                },
            ]),
            routes: vec![route("keep.opacity"), route("group.y"), route("inner.rz")],
        };
        let mut history = History::default();

        let before = now.clone();
        edit::remove(&mut now.canvas, "group").expect("present");
        prune(&mut now.routes, &now.canvas);
        history.record(before.clone(), now.clone(), None, Instant::now());

        let targets: Vec<&str> = now.routes.iter().map(|r| r.target.as_str()).collect();
        assert_eq!(targets, ["keep.opacity"]);

        let back = history.undo().expect("one step");
        assert!(back == before);
        assert_eq!(back.routes.len(), 3);
        assert!(back.canvas.find("inner").is_some());
    }

    #[test]
    fn a_new_axis_route_gets_a_sway_where_it_has_none() {
        let mut canvas = canvas(vec![
            item("a"),
            CanvasItem {
                sway: Sway {
                    position: [5., 0., 0.],
                    ..Sway::default()
                },
                ..item("b")
            },
        ]);
        let after = [
            route("a.x"),
            route("a.ry"),
            route("a.opacity"),
            route("b.x"),
        ];

        sway_new(&[], &after, &mut canvas);
        let a = canvas.find("a").expect("present").sway;
        assert_eq!(a.position, [NEW_SWAY_UNITS, 0., 0.]);
        assert_eq!(a.rotation, [0., NEW_SWAY_DEGREES, 0.]);
        assert_eq!(canvas.find("b").expect("present").sway.position[0], 5.);
    }

    fn routed(idle: Idle) -> (CanvasState, Vec<(String, f32)>) {
        let canvas = CanvasState {
            idle,
            ..canvas(vec![CanvasItem {
                sway: Sway {
                    position: [40., 0., 0.],
                    ..Sway::default()
                },
                ..item("logo")
            }])
        };
        let factors = vec![
            ("logo.opacity".to_string(), 0.),
            ("logo.x".to_string(), 0.5),
        ];
        (canvas, factors)
    }

    #[test]
    fn at_rest_an_item_has_no_offsets_once_the_ease_is_done() {
        let (canvas, factors) = routed(Idle::Rest);
        let mut motion = Motion::default();
        let start = Instant::now();

        let playing = motion.pose(&canvas, true, start, || (factors.clone(), true));
        assert_eq!(playing.lives["logo"].opacity, 0.);
        assert_eq!(playing.lives["logo"].position[0], 20.);

        let paused = start + Duration::from_millis(10);
        motion.pose(&canvas, false, paused, || (factors.clone(), false));
        let easing = motion.pose(&canvas, false, paused + REST_EASE / 2, || {
            (factors.clone(), false)
        });
        let live = easing.lives["logo"];
        assert!(live.opacity > 0. && live.opacity < 1.);
        assert!(live.position[0] > 0. && live.position[0] < 20.);
        assert!(easing.more);

        let rested = motion.pose(&canvas, false, paused + REST_EASE, || {
            panic!("a canvas at rest doesn't read the hub")
        });
        assert!(rested.lives.is_empty());
        assert!(!rested.more);
    }

    #[test]
    fn resuming_from_rest_eases_back_in() {
        let (canvas, factors) = routed(Idle::Rest);
        let mut motion = Motion::default();
        let start = Instant::now();

        motion.pose(&canvas, false, start, || (factors.clone(), false));
        let resumed = start + Duration::from_millis(10);
        motion.pose(&canvas, true, resumed, || (factors.clone(), true));

        let halfway = motion.pose(&canvas, true, resumed + REST_EASE / 2, || {
            (factors.clone(), true)
        });
        assert!(halfway.lives["logo"].position[0] < 20.);

        let back = motion.pose(&canvas, true, resumed + REST_EASE, || {
            (factors.clone(), true)
        });
        assert_eq!(back.lives["logo"].position[0], 20.);
    }

    #[test]
    fn held_an_item_keeps_its_last_offsets_and_asks_for_no_frames() {
        let (canvas, factors) = routed(Idle::Hold);
        let mut motion = Motion::default();
        let start = Instant::now();

        let playing = motion.pose(&canvas, true, start, || (factors.clone(), true));
        let held = motion.pose(&canvas, false, start + Duration::from_millis(10), || {
            panic!("a held canvas doesn't read the hub")
        });
        assert_eq!(held.lives["logo"], playing.lives["logo"]);
        assert!(!held.more);

        let later = motion.pose(&canvas, false, start + REST_EASE * 10, || {
            panic!("a held canvas doesn't read the hub")
        });
        assert_eq!(later.lives["logo"], playing.lives["logo"]);
    }

    #[test]
    fn a_held_canvas_with_nothing_played_yet_starts_at_rest() {
        let (canvas, _) = routed(Idle::Hold);
        let held = Motion::default().pose(&canvas, false, Instant::now(), || {
            panic!("a held canvas doesn't read the hub")
        });
        assert!(held.lives.is_empty());
        assert!(!held.more);
    }

    #[test]
    fn a_canvas_with_no_routes_is_unaffected() {
        let canvas = canvas(vec![item("logo")]);
        assert!(!running(&[]));

        for idle in [Idle::Rest, Idle::Hold] {
            let canvas = CanvasState {
                idle,
                ..canvas.clone()
            };
            let mut motion = Motion::default();
            let start = Instant::now();

            let playing = motion.pose(&canvas, true, start, || (Vec::new(), false));
            assert!(playing.lives.is_empty());

            let paused = start + Duration::from_millis(10);
            let stopped = motion.pose(&canvas, false, paused, || (Vec::new(), false));
            assert!(stopped.lives.is_empty());

            let settled = motion.pose(&canvas, false, paused + REST_EASE, || (Vec::new(), false));
            assert!(settled.lives.is_empty());
            assert!(!settled.more);
        }
    }

    #[test]
    fn the_default_is_rest_and_isnt_written_to_the_saved_config() {
        use crate::panels::canvas::CanvasConfig;

        let config = CanvasConfig::default();
        assert_eq!(config.canvas.idle, Idle::Rest);
        let saved = serde_json::to_value(&config).expect("serializes");
        assert!(saved.get("idle").is_none());

        let read: CanvasConfig = serde_json::from_value(serde_json::json!({})).expect("parses");
        assert_eq!(read.canvas.idle, Idle::Rest);

        let mut held = config;
        held.canvas.idle = Idle::Hold;
        let saved = serde_json::to_value(&held).expect("serializes");
        assert_eq!(saved["idle"], "hold");
    }

    #[test]
    fn a_player_tick_redraws_only_while_playing_or_on_a_flip() {
        let (canvas, factors) = routed(Idle::Rest);
        let mut motion = Motion::default();
        assert!(motion.wants(false));

        motion.pose(&canvas, true, Instant::now(), || (factors.clone(), true));
        assert!(motion.wants(true));
        assert!(motion.wants(false));

        motion.pose(&canvas, false, Instant::now(), || (factors.clone(), false));
        assert!(!motion.wants(false));
    }

    #[test]
    fn a_canvas_asks_once_a_draw_and_never_off_screen() {
        let (canvas, routes) = drifting(true);
        let hub = SignalHub::unfed(Vec::new());
        let mut motion = Motion::default();
        assert!(!motion.ask(true), "it has never drawn");

        for _ in 0..3 {
            pose(&mut motion, &canvas, &routes, true, false, &hub);
            assert!(motion.ask(true));
            assert!(!motion.ask(true));
            assert!(!motion.ask(false), "its next draw reads the flip itself");
        }
    }

    fn drifting(enabled: bool) -> (CanvasState, Vec<Route>) {
        let canvas = canvas(vec![CanvasItem {
            sway: Sway {
                position: [0., 40., 0.],
                ..Sway::default()
            },
            ..item("logo")
        }]);
        let routes = vec![Route {
            enabled,
            time: Some(Wave {
                period: 2.,
                shape: Shape::Saw,
                phase: 0.,
            }),
            ..route("logo.y")
        }];
        (canvas, routes)
    }

    fn still() -> Pose {
        Pose {
            lives: HashMap::new(),
            more: false,
            drifts: false,
        }
    }

    #[test]
    fn a_time_route_moves_its_item_on_the_canvas_clock() {
        let (canvas, mut routes) = drifting(true);

        let quarter = over_time(&canvas, &routes, Some(0.5), still());
        assert_eq!(quarter.lives["logo"].position[1], 10.);
        assert!(quarter.drifts, "a time route keeps the canvas drawing");
        assert!(!quarter.more, "and paces its own frames");
        let half = over_time(&canvas, &routes, Some(1.), still());
        assert_eq!(half.lives["logo"].position[1], 20.);

        routes[0].curve = Curve::EaseIn;
        let bent = over_time(&canvas, &routes, Some(1.), still());
        assert_eq!(bent.lives["logo"].position[1], 10.);
    }

    #[test]
    fn a_time_route_adds_to_a_music_route_on_the_same_field() {
        let (canvas, routes) = drifting(true);
        let music = || Pose {
            lives: HashMap::from([(
                "logo".to_string(),
                Live {
                    position: [0., 8., 0.],
                    opacity: 0.5,
                    ..Live::default()
                },
            )]),
            more: true,
            drifts: false,
        };

        let both = over_time(&canvas, &routes, Some(0.5), music());
        assert_eq!(both.lives["logo"].position[1], 18.);
        assert_eq!(both.lives["logo"].opacity, 0.5, "the time route leaves it");
        assert!(
            both.more && both.drifts,
            "music asks every frame, time paces"
        );

        let rested = over_time(&canvas, &routes, None, music());
        assert_eq!(rested.lives["logo"].position[1], 8.);
        assert!(rested.more && !rested.drifts);

        let fade = Route {
            from: 0.5,
            time: Some(Wave {
                period: 2.,
                shape: Shape::Saw,
                phase: 0.,
            }),
            ..route("logo.opacity")
        };
        let faded = over_time(&canvas, &[fade], Some(1.), music());
        assert!((faded.lives["logo"].opacity - 0.375).abs() < 1e-6);
    }

    #[test]
    fn a_span_from_minus_one_swings_round_home() {
        let (canvas, mut routes) = drifting(true);
        routes[0].from = -1.;
        routes[0].time = Some(Wave {
            period: 4.,
            shape: Shape::Sine,
            phase: 0.,
        });

        let at = |seconds: f64| over_time(&canvas, &routes, Some(seconds), still()).lives["logo"];
        let near = |a: f32, b: f32| (a - b).abs() < 1e-3;
        assert!(near(at(0.).position[1], -40.));
        assert!(near(at(1.).position[1], 0.));
        assert!(near(at(2.).position[1], 40.));
        assert!(near(at(3.).position[1], 0.));
    }

    #[test]
    fn a_time_route_runs_whatever_playback_does_and_reads_no_hub() {
        let (canvas, routes) = drifting(true);
        let hub = SignalHub::unfed(Vec::new());

        for idle in [Idle::Rest, Idle::Hold] {
            let canvas = CanvasState {
                idle,
                ..canvas.clone()
            };
            let mut motion = Motion::default();
            for running in [false, true] {
                let posed = pose(&mut motion, &canvas, &routes, running, false, &hub);
                assert!(posed.drifts);
                assert!(posed.lives.contains_key("logo"));
            }
        }

        let (canvas, routes) = drifting(false);
        let posed = pose(&mut Motion::default(), &canvas, &routes, false, false, &hub);
        assert!(!posed.more && !posed.drifts);
        assert!(posed.lives.is_empty());
    }

    #[test]
    fn held_still_a_time_route_rests_at_its_phase_and_asks_for_no_frames() {
        let (canvas, mut routes) = drifting(true);
        routes[0].time = Some(Wave {
            phase: 0.25,
            ..routes[0].time.unwrap()
        });
        let hub = SignalHub::unfed(Vec::new());

        let mut motion = Motion::default();
        for _ in 0..2 {
            let posed = pose(&mut motion, &canvas, &routes, false, true, &hub);
            assert!(!posed.more && !posed.drifts);

            assert_eq!(posed.lives["logo"].position[1], 10.);
        }
    }

    #[test]
    fn held_still_a_fade_never_rests_invisible() {
        let canvas = canvas(vec![item("bubble")]);
        let fade = |phase: f32| Route {
            time: Some(Wave {
                period: 40.,
                shape: Shape::Triangle,
                phase,
            }),
            ..route("bubble.opacity")
        };

        let rested = over_time(&canvas, &[fade(0.)], None, still());
        assert_eq!(rested.lives["bubble"].opacity, 0.5);
        assert!(!rested.drifts);

        let lit = over_time(&canvas, &[fade(0.4)], None, still());
        assert!((lit.lives["bubble"].opacity - 0.8).abs() < 1e-6);

        let (canvas, routes) = drifting(true);
        let rested = over_time(&canvas, &routes, None, still());
        assert_eq!(rested.lives["logo"].position[1], 0.);
    }

    #[test]
    fn a_change_to_a_wave_or_a_curve_is_an_edit() {
        let (_, routes) = drifting(true);
        let mut changed = routes.clone();
        assert!(same(&routes, &changed));

        changed[0].time = Some(Wave::default());
        assert!(!same(&routes, &changed));

        let mut bent = routes.clone();
        bent[0].curve = Curve::Power(3.);
        assert!(!same(&routes, &bent));
    }

    #[test]
    fn paused_stopped_and_a_played_out_queue_all_count_as_not_running() {
        assert!(playback_running(true, false));
        assert!(!playback_running(false, false));
        assert!(!playback_running(true, true));
        assert!(!playback_running(false, true));
    }
}
