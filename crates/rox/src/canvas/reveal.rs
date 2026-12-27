use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui::FocusHandle;
use rox_canvas::{CanvasItem, Content, Effect, HoverArea, Show, Visibility};

use crate::canvas::fades::MAX_EASE_MS;

/// How long the pointer is in a hover area before a hidden item comes up, so a pass across it
/// doesn't flash.
const ARRIVE: Duration = Duration::from_millis(70);

/// How far the pointer has to go to count as moving. A mouse on a desk reports a pixel or two on
/// its own.
const WAKE: f32 = 3.;

/// The opacity under which an item takes no press and no hover.
pub(crate) const TAKES: f32 = 0.25;

pub(crate) const MAX_STAY_MS: u32 = 60_000;

/// Fade in, fade out and hide after, in milliseconds.
pub(crate) fn default_times(show: Show) -> [u32; 3] {
    match show {
        Show::Hovered => [160, 280, 350],
        Show::Moving => [160, 420, 2200],
    }
}

pub(crate) fn times(visibility: &Visibility) -> [u32; 3] {
    let [fade_in, fade_out, hide_after] = default_times(visibility.show);
    [
        visibility.fade_in.unwrap_or(fade_in).min(MAX_EASE_MS),
        visibility.fade_out.unwrap_or(fade_out).min(MAX_EASE_MS),
        visibility.hide_after.unwrap_or(hide_after).min(MAX_STAY_MS),
    ]
}

/// What an item is asked to do, judged from the pointer and what holds it up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Call {
    /// The pointer wants it.
    Come,
    /// Something opened or pressed in it is still going. Keeps it up, brings nothing up.
    Stay,
    /// Up at once, for the keyboard.
    Raise,
    Go,
}

#[derive(Clone, Copy, Debug)]
struct Reveal {
    up: bool,
    /// When `up` turns, unless a call before then says otherwise.
    due: Option<Instant>,
    from: f32,
    at: Option<Instant>,
    length: Duration,
}

impl Reveal {
    const DOWN: Reveal = Reveal {
        up: false,
        due: None,
        from: 0.,
        at: None,
        length: Duration::ZERO,
    };

    const UP: Reveal = Reveal {
        up: true,
        ..Reveal::DOWN
    };

    fn target(&self) -> f32 {
        if self.up { 1. } else { 0. }
    }

    fn settled(&self, now: Instant) -> bool {
        self.at
            .is_none_or(|at| now.saturating_duration_since(at) >= self.length)
    }

    fn level(&self, now: Instant) -> f32 {
        let Some(at) = self.at.filter(|_| !self.settled(now)) else {
            return self.target();
        };

        let t = now.saturating_duration_since(at).as_secs_f32() / self.length.as_secs_f32();
        let eased = t * t * (3. - 2. * t);
        self.from + (self.target() - self.from) * eased
    }

    /// A turn mid fade starts from the level it's at and takes only that share of the time.
    fn turn(&mut self, up: bool, times: [u32; 3], now: Instant) {
        let level = self.level(now);
        self.up = up;
        self.due = None;
        self.from = level;
        self.at = Some(now);

        let full = Duration::from_millis(u64::from(times[usize::from(!up)]));
        self.length = full.mul_f32((self.target() - level).abs());
    }

    fn call(&mut self, call: Call, visibility: &Visibility, now: Instant) -> bool {
        let times = times(visibility);
        let stay = Duration::from_millis(u64::from(times[2]));
        let moving = visibility.show == Show::Moving;

        match (call, self.up) {
            (Call::Raise, false) => self.turn(true, times, now),

            (Call::Come, false) => {
                let due = *self.due.get_or_insert(now + ARRIVE);
                if moving || now >= due || self.level(now) > 0. {
                    self.turn(true, times, now);
                    self.due = moving.then_some(now + stay);
                } else {
                    return false;
                }
            }

            (Call::Go, true) => {
                let due = *self.due.get_or_insert(now + stay);
                if now < due {
                    return false;
                }
                self.turn(false, times, now);
            }

            (Call::Come, true) if moving => {
                self.due = Some(now + stay);
                return false;
            }

            _ => {
                self.due = None;
                return false;
            }
        }

        true
    }
}

/// How an item shows this frame.
#[derive(Clone, Debug)]
pub(crate) struct Veil {
    pub opacity: f32,
    /// Nothing of it is built or painted.
    pub gone: bool,
    /// How far along its way out it has slid.
    pub slide: f32,
    /// Stands in the tab order for the panels of an item that isn't painted.
    pub stop: Option<FocusHandle>,
}

pub(crate) type Veils = HashMap<String, Veil>;

#[derive(Default)]
pub(crate) struct Reveals {
    held: HashMap<String, Reveal>,
    stops: HashMap<String, FocusHandle>,
    previewed: Option<(String, Visibility)>,
    /// Where the pointer is over the canvas, and where it was when it last counted as moving.
    pointer: Option<[f32; 2]>,
    counted: Option<[f32; 2]>,
    /// The items kept up until the mouse button is let go.
    pressed: Vec<String>,
}

impl Reveals {
    /// Whether the pointer moved, as `Show::Moving` counts it.
    pub(crate) fn point(&mut self, at: Option<[f32; 2]>) -> bool {
        self.pointer = at;
        let Some(at) = at else {
            self.counted = None;
            return false;
        };

        let moved = self
            .counted
            .is_none_or(|from| (from[0] - at[0]).hypot(from[1] - at[1]) >= WAKE);
        if moved {
            self.counted = Some(at);
        }
        moved
    }

    pub(crate) fn pointer(&self) -> Option<[f32; 2]> {
        self.pointer
    }

    pub(crate) fn is_up(&self, id: &str) -> bool {
        self.held.get(id).is_some_and(|reveal| reveal.up)
    }

    pub(crate) fn any_up(&self) -> bool {
        self.held.values().any(|reveal| reveal.up)
    }

    pub(crate) fn press(&mut self, ids: Vec<String>) {
        self.pressed = ids;
    }

    /// Whether anything was kept up by the press.
    pub(crate) fn release(&mut self) -> bool {
        !std::mem::take(&mut self.pressed).is_empty()
    }

    pub(crate) fn is_pressed(&self, id: &str) -> bool {
        self.pressed.iter().any(|held| held == id)
    }

    /// Everything up, as design mode shows it. Leaving design mode then fades out what hides.
    pub(crate) fn stand(&mut self, items: &[(String, Visibility)], preview: Option<&str>) {
        self.keep(items);
        for (id, _) in items {
            if preview != Some(id.as_str()) {
                self.held.insert(id.clone(), Reveal::UP);
            }
        }

        if preview.is_none() {
            self.previewed = None;
        }
    }

    /// Plays the fade out when the preview starts, and in and out again when its lengths change.
    pub(crate) fn preview(&mut self, id: &str, visibility: &Visibility, now: Instant) {
        // The opacity while hidden shows by itself, and a replay would take it off the screen.
        let motion = Visibility {
            hidden: 0.,
            ..*visibility
        };
        let was = self.previewed.replace((id.to_string(), motion));
        let reveal = self.held.entry(id.to_string()).or_insert(Reveal::UP);

        match was {
            Some((held, before)) if held == id => {
                if before == motion {
                    return;
                }

                let times = times(visibility);
                if !reveal.up {
                    reveal.turn(true, times, now);
                }
                reveal.due = Some(now + Duration::from_millis(u64::from(times[0]) + 400));
            }

            _ => {
                *reveal = Reveal::UP;
                reveal.due = Some(now);
            }
        }
    }

    pub(crate) fn keep(&mut self, items: &[(String, Visibility)]) {
        let kept = |id: &String| items.iter().any(|(held, _)| held == id);
        self.held.retain(|id, _| kept(id));
        self.stops.retain(|id, _| kept(id));
    }

    pub(crate) fn call(
        &mut self,
        id: &str,
        call: Call,
        visibility: &Visibility,
        now: Instant,
    ) -> bool {
        self.held
            .entry(id.to_string())
            .or_insert(Reveal::DOWN)
            .call(call, visibility, now)
    }

    /// When the next item turns if nothing else happens.
    pub(crate) fn due(&self) -> Option<Instant> {
        self.held.values().filter_map(|reveal| reveal.due).min()
    }

    pub(crate) fn stop(&mut self, id: &str, new: impl FnOnce() -> FocusHandle) -> FocusHandle {
        self.stops.entry(id.to_string()).or_insert_with(new).clone()
    }

    /// The item whose stand-in in the tab order `focused` says has the keyboard.
    pub(crate) fn tabbed(&self, focused: impl Fn(&FocusHandle) -> bool) -> Option<String> {
        self.stops
            .iter()
            .find(|(_, stop)| focused(stop))
            .map(|(id, _)| id.clone())
    }

    /// Every item that isn't plainly there, and whether one is still fading.
    pub(crate) fn veils(
        &mut self,
        items: &[(String, Visibility)],
        still: bool,
        now: Instant,
    ) -> (Veils, bool) {
        let mut veils = Veils::new();
        let mut more = false;

        for (id, visibility) in items {
            // One nobody has asked about yet starts out hidden.
            let reveal = self.held.entry(id.clone()).or_insert(Reveal::DOWN);
            if still {
                reveal.at = None;
            }

            more |= !reveal.settled(now);
            let level = reveal.level(now);
            if reveal.up && level >= 1. {
                continue;
            }

            let floor = visibility.floor();
            let slides = visibility.effect == Effect::Slide && floor <= 0.;
            veils.insert(
                id.clone(),
                Veil {
                    opacity: floor + (1. - floor) * level,
                    gone: !reveal.up && level <= 0. && floor <= 0.,
                    slide: if slides { 1. - level } else { 0. },
                    stop: None,
                },
            );
        }

        (veils, more)
    }
}

/// The items that hide, groups and what's in them alike.
pub(crate) fn hiding(items: &[CanvasItem]) -> Vec<(String, Visibility)> {
    fn walk(items: &[CanvasItem], out: &mut Vec<(String, Visibility)>) {
        for item in items {
            if let Some(visibility) = item.visibility {
                out.push((item.id.clone(), visibility));
            }
            if let Content::Group { items } = &item.content {
                walk(items, out);
            }
        }
    }

    let mut out = Vec::new();
    walk(items, &mut out);
    out
}

/// The ids of every item that isn't painted, those in a group that isn't included.
pub(crate) fn gone(items: &[CanvasItem], veils: &Veils) -> Vec<String> {
    fn walk(items: &[CanvasItem], veils: &Veils, above: bool, out: &mut Vec<String>) {
        for item in items {
            let gone = above || veils.get(&item.id).is_some_and(|veil| veil.gone);
            if gone {
                out.push(item.id.clone());
            }
            if let Content::Group { items } = &item.content {
                walk(items, veils, gone, out);
            }
        }
    }

    let mut out = Vec::new();
    walk(items, veils, false, &mut out);
    out
}

/// The grids in an item, itself included.
pub(crate) fn grids_in(item: &CanvasItem) -> Vec<String> {
    match &item.content {
        Content::Grid { .. } => vec![item.id.clone()],
        Content::Group { items } => items.iter().flat_map(grids_in).collect(),
        _ => Vec::new(),
    }
}

/// The furthest an item slides. It fades on the way, so it needn't leave the canvas.
const TRAVEL: f32 = 28.;

/// How far an item at `edges` (left, top, right, bottom) moves on its way out, towards the edge
/// of the canvas its centre is nearest.
pub(crate) fn way_out(edges: [f32; 4], stage: [f32; 2]) -> [f32; 2] {
    let [left, top, right, bottom] = edges;
    let centre = [(left + right) / 2., (top + bottom) / 2.];

    // Vertical first, so a strip as wide as the canvas goes up or down on a tie.
    let ways = [
        (centre[1], [0., -1.], bottom),
        (stage[1] - centre[1], [0., 1.], stage[1] - top),
        (centre[0], [-1., 0.], right),
        (stage[0] - centre[0], [1., 0.], stage[0] - left),
    ];
    let (_, way, room) = ways
        .into_iter()
        .reduce(|near, next| if next.0 < near.0 { next } else { near })
        .unwrap_or_default();

    let travel = room.clamp(0., TRAVEL);
    [way[0] * travel, way[1] * travel]
}

/// Whether the pointer calls for an item, given whether it's in the item's own box.
pub(crate) fn wanted(visibility: &Visibility, on_item: bool, on_canvas: bool, moved: bool) -> bool {
    match (visibility.show, visibility.area) {
        (Show::Moving, _) => moved && on_canvas,
        (Show::Hovered, HoverArea::Canvas) => on_canvas,
        (Show::Hovered, HoverArea::Item) => on_canvas && on_item,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn hover() -> Visibility {
        Visibility {
            fade_in: Some(200),
            fade_out: Some(400),
            hide_after: Some(300),
            ..Visibility::default()
        }
    }

    fn moving() -> Visibility {
        Visibility {
            show: Show::Moving,
            ..hover()
        }
    }

    #[test]
    fn a_pass_across_a_hidden_item_leaves_it_hidden() {
        let (mut item, at) = (Reveal::DOWN, Instant::now());

        assert!(!item.call(Call::Come, &hover(), at));
        assert!(!item.call(Call::Go, &hover(), at + ms(40)));
        assert!(!item.call(Call::Come, &hover(), at + ms(100)));
        assert!(!item.up, "the second visit starts its own wait");

        assert!(item.call(Call::Come, &hover(), at + ms(100) + ARRIVE));
        assert!(item.up);
    }

    #[test]
    fn it_stays_a_while_after_the_pointer_and_forgets_that_when_it_returns() {
        let (mut item, at) = (Reveal::UP, Instant::now());

        assert!(!item.call(Call::Go, &hover(), at));
        assert!(!item.call(Call::Come, &hover(), at + ms(250)));
        assert!(!item.call(Call::Go, &hover(), at + ms(310)));
        assert!(item.up);

        assert!(item.call(Call::Go, &hover(), at + ms(610)));
        assert!(!item.up);
    }

    #[test]
    fn a_fade_turns_back_from_where_it_is_with_no_wait() {
        let (mut item, at) = (Reveal::UP, Instant::now());
        item.turn(false, times(&hover()), at);

        let mid = at + ms(200);
        let level = item.level(mid);
        assert!((level - 0.5).abs() < 1e-3);

        assert!(item.call(Call::Come, &hover(), mid));
        assert!((item.level(mid) - level).abs() < 1e-3);
        assert!(!item.settled(mid + ms(99)));
        assert!(item.settled(mid + ms(101)), "half the way in half the time");
    }

    #[test]
    fn moving_brings_it_up_at_once_and_resting_takes_it_down() {
        let (mut item, at) = (Reveal::DOWN, Instant::now());

        assert!(item.call(Call::Come, &moving(), at));
        assert!(!item.call(Call::Come, &moving(), at + ms(200)));
        assert!(!item.call(Call::Go, &moving(), at + ms(499)));
        assert!(item.call(Call::Go, &moving(), at + ms(500)));
    }

    #[test]
    fn a_hold_keeps_it_up_past_its_time_and_brings_nothing_up() {
        let (mut item, at) = (Reveal::UP, Instant::now());
        item.call(Call::Go, &hover(), at);

        assert!(!item.call(Call::Stay, &hover(), at + ms(5000)));
        assert!(!item.call(Call::Go, &hover(), at + ms(5000)));
        assert!(item.up, "its time starts over once let go");

        let mut down = Reveal::DOWN;
        down.call(Call::Stay, &hover(), at);
        assert!(!down.up);
        assert!(down.call(Call::Raise, &hover(), at) && down.up);
    }

    #[test]
    fn a_length_of_nothing_cuts() {
        let cut = Visibility {
            fade_in: Some(0),
            fade_out: Some(0),
            hide_after: Some(0),
            ..Visibility::default()
        };
        let (mut item, at) = (Reveal::UP, Instant::now());

        assert!(item.call(Call::Go, &cut, at));
        assert_eq!((item.level(at), item.settled(at)), (0., true));
    }

    #[test]
    fn a_rested_mouse_that_jitters_isnt_moving() {
        let mut reveals = Reveals::default();

        assert!(reveals.point(Some([10., 10.])));
        assert!(!reveals.point(Some([11., 10.])));
        assert!(!reveals.point(Some([10., 11.])));
        assert!(reveals.point(Some([13., 10.])));

        assert!(!reveals.point(None));
        assert!(reveals.point(Some([13., 10.])), "it came back in");
    }

    #[test]
    fn a_dimmed_item_is_still_painted_and_one_thats_up_wears_no_veil() {
        let dim = Visibility {
            hidden: 0.4,
            effect: Effect::Slide,
            ..hover()
        };
        let items = [("a".to_string(), dim), ("b".to_string(), hover())];
        let now = Instant::now();

        let mut reveals = Reveals::default();
        for (id, visibility) in &items {
            reveals.call(id, Call::Go, visibility, now);
        }
        let (veils, more) = reveals.veils(&items, false, now);
        assert!(!more);
        assert!(!veils["a"].gone && veils["b"].gone);
        assert_eq!((veils["a"].opacity, veils["a"].slide), (0.4, 0.));

        reveals.stand(&items, None);
        assert!(reveals.veils(&items, false, now).0.is_empty());
    }

    #[test]
    fn a_hidden_group_takes_its_children_with_it() {
        let child = CanvasItem {
            id: "child".into(),
            ..CanvasItem::default()
        };
        let group = CanvasItem {
            id: "group".into(),
            visibility: Some(hover()),
            content: Content::Group { items: vec![child] },
            ..CanvasItem::default()
        };
        let items = hiding(std::slice::from_ref(&group));

        let mut reveals = Reveals::default();
        reveals.call("group", Call::Go, &hover(), Instant::now());
        let (veils, _) = reveals.veils(&items, false, Instant::now());
        assert_eq!(gone(&[group], &veils), ["group", "child"]);
    }

    #[test]
    fn a_preview_plays_out_at_once_and_again_when_a_length_changes() {
        let now = Instant::now();
        let mut reveals = Reveals::default();

        reveals.preview("a", &hover(), now);
        assert!(reveals.call("a", Call::Go, &hover(), now));

        let dimmer = Visibility {
            hidden: 0.2,
            ..hover()
        };
        reveals.preview("a", &dimmer, now + ms(500));
        assert!(!reveals.is_up("a"), "the opacity shows without a replay");

        let slower = Visibility {
            fade_out: Some(900),
            ..dimmer
        };
        reveals.preview("a", &slower, now + ms(600));
        assert!(reveals.is_up("a"));
        assert!(reveals.call("a", Call::Go, &slower, now + ms(1200)));
    }

    #[test]
    fn an_item_slides_to_the_edge_its_centre_is_nearest() {
        let stage = [1000., 600.];
        assert_eq!(way_out([0., 0., 1000., 40.], stage), [0., -TRAVEL]);
        assert_eq!(way_out([0., 560., 1000., 600.], stage), [0., TRAVEL]);
        assert_eq!(way_out([900., 0., 1000., 600.], stage), [TRAVEL, 0.]);
        assert_eq!(way_out([0., 0., 1000., 600.], stage)[0], 0.);
    }
}
