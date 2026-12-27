use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

use rox_canvas::{CanvasItem, CanvasState, Case, Content, Live, Viewport};
use rox_design::assets::icons;
use rox_panel_api::buttons::{self, StateCase, StateSpec};

use crate::canvas::fades;
use crate::canvas::text::{self, Values};
use crate::keymap;
use crate::panels::controls;

pub(crate) const GHOST: f32 = 0.25;

/// Keyed by state id, and by state and argument for a state that reads its item's argument.
pub(crate) type Cases = HashMap<Cow<'static, str>, &'static str>;

pub(crate) const SHAPE: &str = "canvas.shape";

const THEME: &str = "app.theme";

const ART: &str = "player.art";

const TRACK: &str = "track.";

const SHAPE_SPLIT: f32 = 1.0;

const SHAPE_BAND: f32 = 1.06;

const FIELD_CASES: &[StateCase] = &[
    StateCase {
        id: "empty",
        label_key: "canvas-case-field-empty",
        icon: icons::SQUARE_DASHED,
        color: "text_faint",
    },
    StateCase {
        id: "present",
        label_key: "canvas-case-field-present",
        icon: icons::TAG,
        color: "text",
    },
];

const fn field(id: &'static str, label_key: &'static str) -> StateSpec {
    StateSpec {
        id,
        label_key,
        cases: FIELD_CASES,
        action: "",
        read: read_by_canvas,
    }
}

/// Their ids are saved in layouts forever, like [`buttons::STATES`]'s.
pub(crate) static CANVAS_STATES: &[StateSpec] = &[
    field("track.title", "canvas-state-track-title"),
    field("track.artist", "canvas-state-track-artist"),
    field("track.albumartist", "canvas-state-track-albumartist"),
    field("track.album", "canvas-state-track-album"),
    field("track.track", "canvas-state-track-track"),
    field("track.year", "canvas-state-track-year"),
    field("track.genre", "canvas-state-track-genre"),
    field("track.station", "canvas-state-track-station"),
    field("track.source", "canvas-state-track-source"),
    field("track.format", "canvas-state-track-format"),
    StateSpec {
        id: ART,
        label_key: "canvas-state-art",
        action: "",
        read: read_by_canvas,
        cases: &[
            StateCase {
                id: "present",
                label_key: "canvas-case-art-present",
                icon: icons::IMAGE,
                color: "text",
            },
            StateCase {
                id: "none",
                label_key: "canvas-case-art-none",
                icon: icons::SQUARE_DASHED,
                color: "text_faint",
            },
        ],
    },
    StateSpec {
        id: SHAPE,
        label_key: "canvas-state-shape",
        action: "",
        read: read_by_canvas,
        cases: &[
            StateCase {
                id: "wide",
                label_key: "canvas-case-shape-wide",
                icon: icons::COLUMNS_2,
                color: "text",
            },
            StateCase {
                id: "tall",
                label_key: "canvas-case-shape-tall",
                icon: icons::ROWS_2,
                color: "text",
            },
        ],
    },
];

fn read_by_canvas(_: &buttons::Live) -> &'static str {
    ""
}

pub(crate) fn spec(id: &str) -> Option<&'static StateSpec> {
    controls::state_spec(id).or_else(|| CANVAS_STATES.iter().find(|spec| spec.id == id))
}

pub(crate) struct Sense<'a> {
    pub values: &'a Values,
    pub art: bool,
    pub shape: Option<Shape>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shape {
    Wide,
    Tall,
}

impl Shape {
    pub(crate) fn next(held: Option<Shape>, viewport: Viewport) -> Option<Shape> {
        if !(viewport.width > 0. && viewport.height > 0.) {
            return held;
        }

        let aspect = viewport.width / viewport.height;
        Some(match held {
            Some(Shape::Wide) if aspect >= SHAPE_SPLIT / SHAPE_BAND => Shape::Wide,
            Some(Shape::Tall) if aspect <= SHAPE_SPLIT * SHAPE_BAND => Shape::Tall,
            _ if aspect < SHAPE_SPLIT => Shape::Tall,
            _ => Shape::Wide,
        })
    }

    fn case(self) -> &'static str {
        match self {
            Shape::Wide => "wide",
            Shape::Tall => "tall",
        }
    }
}

fn read_canvas(id: &str, sense: &Sense) -> Option<&'static str> {
    if id == ART {
        return Some(if sense.art { "present" } else { "none" });
    }
    if id == SHAPE {
        return Some(sense.shape.unwrap_or(Shape::Wide).case());
    }

    let name = id.strip_prefix(TRACK)?;
    let empty = text::renders_empty(name, sense.values)?;
    Some(if empty { "empty" } else { "present" })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Applied<'a> {
    pub visible: bool,
    pub opacity: f32,
    pub asset: Option<&'a str>,
    pub color: Option<&'a str>,
    pub case: Option<&'a Case>,
}

impl Default for Applied<'_> {
    fn default() -> Self {
        Applied {
            visible: true,
            opacity: 1.,
            asset: None,
            color: None,
            case: None,
        }
    }
}

/// Whether its cases can name more than one state.
pub(crate) fn follows_several(item: &CanvasItem) -> bool {
    !item.also.is_empty()
}

pub(crate) fn followed(item: &CanvasItem) -> impl Iterator<Item = &'static StateSpec> {
    item.states().filter_map(spec)
}

fn follows_state(item: &CanvasItem, id: &str) -> bool {
    item.states().any(|state| state == id)
}

fn any_followed(canvas: &CanvasState, pick: impl Fn(&StateSpec) -> bool) -> bool {
    let mut found = false;
    canvas.walk(&mut |item, _| found |= followed(item).any(&pick));
    found
}

pub(crate) fn needs_values(canvas: &CanvasState) -> bool {
    let mut found = false;
    canvas.walk(&mut |item, _| found |= item.states().any(|state| state.starts_with(TRACK)));
    found
}

pub(crate) fn follows(canvas: &CanvasState) -> bool {
    any_followed(canvas, |_| true)
}

pub(crate) fn needs_views(canvas: &CanvasState) -> bool {
    any_followed(canvas, |spec| buttons::needs_views(spec.id))
}

pub(crate) fn needs_saved(canvas: &CanvasState) -> bool {
    any_followed(canvas, |spec| buttons::needs_saved(spec.id))
}

pub(crate) fn needs_marks(canvas: &CanvasState) -> bool {
    any_followed(canvas, |spec| buttons::needs_marks(spec.id))
}

fn case_key(spec: &StateSpec, item: &CanvasItem) -> Cow<'static, str> {
    match (spec.id, keymap::split(&item.action).1) {
        (id, Some(arg)) if buttons::is_own(spec) => Cow::Owned(keymap::with_arg(id, arg)),
        _ => Cow::Borrowed(spec.id),
    }
}

pub(crate) fn read(canvas: &CanvasState, live: &buttons::Live, sense: &Sense) -> Cases {
    let mut cases = Cases::new();
    canvas.walk(&mut |item, _| {
        for spec in followed(item) {
            let key = case_key(spec, item);
            if cases.contains_key(&key) {
                continue;
            }

            let live = buttons::Live {
                arg: keymap::split(&item.action).1,
                ..live.clone()
            };
            if let Some(case) =
                read_canvas(spec.id, sense).or_else(|| buttons::read_state(spec.id, &live))
            {
                cases.insert(key, case);
            }
        }
    });
    cases
}

// ── Which case applies ──

/// Which of an item's cases is meant. An item following one state has a case for each of its
/// values, saved or not. One following several has only the cases it saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pick {
    When(&'static str),
    At(usize),
}

impl From<&'static str> for Pick {
    fn from(when: &'static str) -> Pick {
        Pick::When(when)
    }
}

impl Pick {
    /// What a preview and an element id call it. No state's value starts with a hash.
    pub(crate) fn tag(self) -> Cow<'static, str> {
        match self {
            Pick::When(when) => Cow::Borrowed(when),
            Pick::At(ix) => Cow::Owned(format!("#{ix}")),
        }
    }

    pub(crate) fn of(self, item: &CanvasItem) -> Option<&Case> {
        self.index(item).map(|ix| &item.cases[ix])
    }

    fn index(self, item: &CanvasItem) -> Option<usize> {
        match self {
            Pick::When(when) => item
                .cases
                .iter()
                .position(|case| case.when == when && case.also.is_empty()),
            Pick::At(ix) => (ix < item.cases.len()).then_some(ix),
        }
    }
}

/// The case a preview tag names, without the hover or pressed look after its colon.
fn previewed(item: &CanvasItem, preview: &str) -> Option<Pick> {
    let tag = preview.split_once(':').map_or(preview, |(tag, _)| tag);

    if follows_several(item) {
        let ix = tag.strip_prefix('#')?.parse().ok()?;
        return Some(Pick::At(ix)).filter(|pick| pick.of(item).is_some());
    }

    let spec = followed(item).next()?;
    let case = spec.cases.iter().find(|case| case.id == tag)?;
    Some(Pick::When(case.id))
}

/// The case naming the most values, all of them current. The earlier one wins a tie. A case
/// naming nothing fits any time, except on an item following one state, where it never applies.
fn matching(item: &CanvasItem, value: impl Fn(&str) -> Option<&'static str>) -> Option<usize> {
    let mut best: Option<(usize, usize)> = None;

    for (ix, case) in item.cases.iter().enumerate() {
        let fits = case
            .names(&item.state)
            .all(|(state, named)| follows_state(item, state) && value(state) == Some(named));
        let named = case.names(&item.state).count();
        if !fits || (named == 0 && !follows_several(item)) {
            continue;
        }

        if best.is_none_or(|(_, most)| named > most) {
            best = Some((ix, named));
        }
    }

    best.map(|(ix, _)| ix)
}

fn current_value(item: &CanvasItem, cases: &Cases, state: &str) -> Option<&'static str> {
    let key = case_key(spec(state)?, item);
    cases.get(&key).copied()
}

/// The case showing, and whether a preview put it there.
fn current_case(item: &CanvasItem, cases: &Cases, preview: Option<&str>) -> Option<(Pick, bool)> {
    if let Some(pick) = preview.and_then(|preview| previewed(item, preview)) {
        return Some((pick, true));
    }

    if follows_several(item) {
        let ix = matching(item, |state| current_value(item, cases, state))?;
        return Some((Pick::At(ix), false));
    }

    let when = current_value(item, cases, &item.state)?;
    Some((Pick::When(when), false))
}

/// The canvas shape a previewed case stands for, which every item following the shape shows.
pub(crate) fn shape_of(item: &CanvasItem, preview: &str) -> Option<&'static str> {
    let named = match previewed(item, preview)? {
        Pick::When(when) => (item.state == SHAPE).then_some(when)?,
        pick => {
            let names = pick.of(item)?.names(&item.state);
            names.filter(|(state, _)| *state == SHAPE).last()?.1
        }
    };

    let known = spec(SHAPE)?.cases.iter().find(|case| case.id == named)?;
    Some(known.id)
}

pub(crate) fn resolve<'a>(
    item: &'a CanvasItem,
    cases: &Cases,
    preview: Option<&str>,
) -> Applied<'a> {
    let Some((current, _)) = current_case(item, cases, preview) else {
        return Applied::default();
    };

    let Some(entry) = current.of(item) else {
        return Applied::default();
    };

    let opacity = if entry.opacity.is_finite() {
        entry.opacity.clamp(0., 1.)
    } else {
        1.
    };
    let named = |text: &'a str| Some(text).filter(|text| !text.is_empty());

    Applied {
        visible: entry.visible,
        opacity,
        asset: named(&entry.asset),
        color: named(&entry.color),
        case: Some(entry),
    }
}

pub(crate) fn fold(mut live: Live, opacity: f32) -> Live {
    live.opacity *= opacity;
    live
}

pub(crate) fn set_state(item: &mut CanvasItem, state: String) {
    let spec = spec(&state);
    item.cases.retain(|case| {
        spec.is_some_and(|spec| spec.cases.iter().any(|known| known.id == case.when))
    });
    item.state = state;

    if !matches!(item.content, Content::Grid { .. }) {
        controls::prefill_action(&mut item.action, spec);
    }
}

/// Follows `state` in place of the one at `ix`, or as one more when `ix` is past the last.
/// Nothing in its place stops following it.
pub(crate) fn set_state_at(item: &mut CanvasItem, ix: usize, state: &str) {
    if ix == 0 && !follows_several(item) {
        set_state(item, state.to_string());
        return;
    }

    let mut names: Vec<Names> = item
        .cases
        .iter()
        .map(|case| named(case, &item.state))
        .collect();
    let mut states: Vec<String> = item.states().map(str::to_string).collect();
    if states.iter().any(|held| held == state) {
        return;
    }

    let left = states.get(ix).cloned();
    match (ix < states.len(), state.is_empty()) {
        (true, true) => drop(states.remove(ix)),
        (true, false) => states[ix] = state.to_string(),
        (false, true) => return,
        (false, false) => states.push(state.to_string()),
    }

    if let Some(left) = left {
        rename_state(&mut item.cases, &mut names, &left, state);
    }

    item.state = states.first().cloned().unwrap_or_default();
    item.also = states.into_iter().skip(1).collect();
    for (case, mut names) in item.cases.iter_mut().zip(names) {
        case.when = names.remove(&item.state).unwrap_or_default();
        case.also = names;
    }
}

type Names = BTreeMap<String, String>;

fn named(case: &Case, first: &str) -> Names {
    case.names(first)
        .map(|(state, value)| (state.to_string(), value.to_string()))
        .collect()
}

/// Carries each case over to `new` where it has the same value, and otherwise takes the value
/// off it. A case that then names nothing, or the same as another, goes.
fn rename_state(cases: &mut Vec<Case>, names: &mut Vec<Names>, old: &str, new: &str) {
    let known =
        |value: &str| spec(new).is_some_and(|spec| spec.cases.iter().any(|case| case.id == value));

    let mut stripped = vec![false; names.len()];
    for (names, stripped) in names.iter_mut().zip(&mut stripped) {
        match names.remove(old) {
            Some(value) if known(&value) => drop(names.insert(new.to_string(), value)),
            Some(_) => *stripped = true,
            None => {}
        }
    }

    // A case that never named the state is the better one to keep of two alike.
    let keep: Vec<bool> = (0..names.len())
        .map(|ix| {
            let twin = |other: usize| {
                other != ix && names[other] == names[ix] && (!stripped[other] || other < ix)
            };
            !stripped[ix] || !(names[ix].is_empty() || (0..names.len()).any(twin))
        })
        .collect();

    let mut each = keep.iter();
    cases.retain(|_| each.next().copied().unwrap_or(true));
    let mut each = keep.iter();
    names.retain(|_| each.next().copied().unwrap_or(true));
}

/// Adds a case for the first combination of values no case names, looking as the item does in
/// that combination, so nothing changes until it's edited. False when every one is taken.
pub(crate) fn add_case(item: &mut CanvasItem) -> bool {
    let specs: Vec<&'static StateSpec> = followed(item).collect();
    let taken: Vec<Names> = item
        .cases
        .iter()
        .map(|case| named(case, &item.state))
        .collect();

    let count: usize = specs.iter().map(|spec| spec.cases.len()).product();
    let combination = |mut nth: usize| -> Names {
        specs
            .iter()
            .map(|spec| {
                let case = &spec.cases[nth % spec.cases.len()];
                nth /= spec.cases.len();
                (spec.id.to_string(), case.id.to_string())
            })
            .collect()
    };
    let Some(mut names) = (0..count)
        .map(combination)
        .find(|names| !taken.contains(names))
    else {
        return false;
    };

    let value = |state: &str| {
        let named = names.get(state)?;
        let case = spec(state)?.cases.iter().find(|case| case.id == named)?;
        Some(case.id)
    };
    let mut case = matching(item, value).map_or_else(Case::default, |ix| item.cases[ix].clone());

    case.when = names.remove(&item.state).unwrap_or_default();
    case.also = names;
    item.cases.push(case);
    true
}

/// Has a case name `value` for one state, or nothing for it when `value` is empty.
pub(crate) fn name_value(item: &mut CanvasItem, ix: usize, state: &str, value: &str) {
    let first = item.state == state;
    let Some(case) = item.cases.get_mut(ix) else {
        return;
    };

    if first {
        case.when = value.to_string();
    } else if value.is_empty() {
        case.also.remove(state);
    } else {
        case.also.insert(state.to_string(), value.to_string());
    }
}

pub(crate) fn edit_case(
    item: &mut CanvasItem,
    pick: impl Into<Pick>,
    edit: impl FnOnce(&mut Case),
) {
    let pick = pick.into();
    let index = match (pick.index(item), pick) {
        (Some(index), _) => index,
        (None, Pick::When(when)) => {
            item.cases.push(Case {
                when: when.to_string(),
                ..Case::default()
            });
            item.cases.len() - 1
        }
        (None, Pick::At(_)) => return,
    };

    edit(&mut item.cases[index]);

    // Among several states a plain case still holds off the ones that name less.
    if matches!(pick, Pick::When(_)) && item.cases[index].is_plain() {
        item.cases.remove(index);
    }
}

/// How an item goes to its next case: held still, or at the pace of what changed.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Turn {
    pub still: bool,
    shape: bool,
    theme: bool,
}

impl Turn {
    pub(crate) fn between(was: &Cases, now: &Cases, still: bool) -> Turn {
        let turned = |state| {
            was.get(state)
                .is_some_and(|was| Some(was) != now.get(state))
        };

        Turn {
            still,
            shape: turned(SHAPE),
            theme: turned(THEME),
        }
    }

    /// Whether this change is `state`'s. An item following one state has no other to change by.
    fn by(self, item: &CanvasItem, state: &str, turned: bool) -> bool {
        follows_state(item, state) && (turned || !follows_several(item))
    }
}

pub(crate) fn ease_length(item: &CanvasItem, turn: Turn) -> Duration {
    if item.ease.is_none() && turn.by(item, SHAPE, turn.shape) {
        return Duration::ZERO;
    }

    fades::length(item, turn.still, turn.by(item, THEME, turn.theme))
}

/// The ease an item gets when it asks for none, or None where its states each have their own.
pub(crate) fn default_ease(item: &CanvasItem) -> Option<Duration> {
    let mut eases = item.states().map(|state| {
        let probe = CanvasItem {
            state: state.to_string(),
            ..CanvasItem::default()
        };
        ease_length(&probe, Turn::default())
    });

    let first = eases.next().unwrap_or(fades::EASE);
    eases.all(|ease| ease == first).then_some(first)
}

pub(crate) fn picker_groups() -> [(&'static str, Vec<&'static StateSpec>); 4] {
    let table = |prefix: &str| {
        buttons::STATES
            .iter()
            .filter(|spec| spec.id.starts_with(prefix))
            .collect::<Vec<_>>()
    };
    let mine = |pick: fn(&str) -> bool| {
        CANVAS_STATES
            .iter()
            .filter(|spec| pick(spec.id))
            .collect::<Vec<_>>()
    };

    let mut player = table("player.");
    player.extend(mine(|id| id == ART));
    [
        ("canvas-state-heading-player", player),
        (
            "canvas-state-heading-track",
            mine(|id| id.starts_with(TRACK)),
        ),
        ("canvas-state-heading-canvas", mine(|id| id == SHAPE)),
        ("canvas-state-heading-app", table("app.")),
    ]
}

// ── A case's place and stack ──

pub(crate) fn moves_any(canvas: &CanvasState) -> bool {
    let mut found = false;
    canvas.walk(&mut |item, _| found |= item.cases.iter().any(Case::moves));
    found
}

pub(crate) fn placed<'a>(item: &'a CanvasItem, case: Option<&Case>) -> Cow<'a, CanvasItem> {
    let Some(case) = case.filter(|case| case.moves()) else {
        return Cow::Borrowed(item);
    };

    let mut out = shallow(item);
    moved(&mut out, case);
    Cow::Owned(out)
}

fn moved(item: &mut CanvasItem, case: &Case) {
    if let Some(place) = &case.place {
        item.place = place.over(item.place);
    }
    if case.stack.is_some() {
        item.stack = case.stack;
    }
}

fn shallow(item: &CanvasItem) -> CanvasItem {
    let content = match &item.content {
        Content::Group { .. } => Content::Group { items: Vec::new() },
        Content::Grid { .. } => Content::Grid {
            dock: serde_json::Value::Null,
        },
        other => other.clone(),
    };

    CanvasItem {
        id: item.id.clone(),
        name: item.name.clone(),
        place: item.place,
        visible: item.visible,
        locked: item.locked,
        opacity: item.opacity,
        sway: item.sway,
        action: item.action.clone(),
        state: item.state.clone(),
        also: item.also.clone(),
        cases: item.cases.clone(),
        hover: item.hover.clone(),
        pressed: item.pressed.clone(),
        hit: item.hit,
        ease: item.ease,
        visibility: item.visibility,
        stack: item.stack,
        content,
    }
}

pub(crate) fn placed_children<'a>(
    children: &'a [CanvasItem],
    cases: &Cases,
    preview: Option<(&str, &str)>,
) -> Cow<'a, [CanvasItem]> {
    let entry = |child: &'a CanvasItem| {
        let preview = preview
            .filter(|(id, _)| *id == child.id)
            .map(|(_, case)| case);
        resolve(child, cases, preview).case
    };
    if !children
        .iter()
        .any(|child| entry(child).is_some_and(Case::moves))
    {
        return Cow::Borrowed(children);
    }

    Cow::Owned(
        children
            .iter()
            .map(|child| {
                let mut out = shallow(child);
                if let Some(case) = entry(child) {
                    moved(&mut out, case);
                }
                out
            })
            .collect(),
    )
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct View {
    pub cases: Cases,
    pub preview: Option<(String, String)>,
    pub across: Option<&'static str>,
}

/// Where an edit made under a view lands.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Route {
    Case(Pick),

    /// A new case like the one given, naming this value as well.
    Split(Option<usize>, &'static str, &'static str),
}

impl View {
    fn preview_for(&self, item: &CanvasItem) -> Option<&str> {
        self.preview
            .as_ref()
            .filter(|(id, _)| *id == item.id)
            .map(|(_, case)| case.as_str())
    }

    fn routed(&self, item: &CanvasItem) -> Option<Route> {
        let current = current_case(item, &self.cases, self.preview_for(item));
        if let Some((pick, previewed)) = current
            && (previewed || pick.of(item).is_some_and(Case::moves))
        {
            return Some(Route::Case(pick));
        }

        let across = self.across.filter(|state| follows_state(item, state))?;
        let value = current_value(item, &self.cases, across)?;
        match current.map(|(pick, _)| pick) {
            Some(Pick::When(when)) => Some(Route::Case(Pick::When(when))),

            Some(Pick::At(ix)) if named(&item.cases[ix], &item.state).contains_key(across) => {
                Some(Route::Case(Pick::At(ix)))
            }

            Some(Pick::At(ix)) => Some(Route::Split(Some(ix), across, value)),
            None => Some(Route::Split(None, across, value)),
        }
    }

    fn routes_any(&self, canvas: &CanvasState) -> bool {
        let mut found = false;
        canvas.walk(&mut |item, _| found |= self.routed(item).is_some());
        found
    }

    fn entry<'a>(&self, item: &'a CanvasItem) -> Option<&'a Case> {
        resolve(item, &self.cases, self.preview_for(item)).case
    }
}

pub(crate) fn drawn<'a>(canvas: &'a CanvasState, view: &View) -> Cow<'a, CanvasState> {
    let mut moves = false;
    canvas.walk(&mut |item, _| moves |= view.entry(item).is_some_and(Case::moves));
    if !moves {
        return Cow::Borrowed(canvas);
    }

    let mut out = canvas.clone();
    each_mut(&mut out.items, &mut |item| {
        if let Some(case) = view.entry(item).filter(|case| case.moves()).cloned() {
            moved(item, &case);
        }
    });
    Cow::Owned(out)
}

pub(crate) fn edit_drawn(
    canvas: &mut CanvasState,
    view: &View,
    edit: impl FnOnce(&mut CanvasState),
) {
    if !view.routes_any(canvas) {
        edit(canvas);
        return;
    }

    let before = drawn(canvas, view).into_owned();
    let mut after = before.clone();
    edit(&mut after);

    let base = std::mem::take(canvas);
    each_mut(&mut after.items, &mut |item| {
        let (Some(own), Some(was)) = (base.find(&item.id), before.find(&item.id)) else {
            return;
        };

        let (place, stack) = (item.place, item.stack);
        let (moved, restacked) = (place != was.place, stack != was.stack);
        item.place = own.place;
        item.stack = own.stack;

        let Some(route) = view.routed(own) else {
            item.place = place;
            item.stack = stack;
            return;
        };

        if moved || restacked {
            let pick = match route {
                Route::Case(pick) => pick,
                Route::Split(from, state, value) => {
                    let like = from.and_then(|ix| item.cases.get(ix)).cloned();
                    item.cases.push(like.unwrap_or_default());

                    let ix = item.cases.len() - 1;
                    name_value(item, ix, state, value);
                    Pick::At(ix)
                }
            };

            edit_case(item, pick, |case| {
                if moved {
                    case.place.get_or_insert_default().take(&was.place, &place);
                }
                if restacked {
                    case.stack = stack;
                }
            });
        }
    });
    *canvas = after;
}

fn each_mut(items: &mut [CanvasItem], f: &mut dyn FnMut(&mut CanvasItem)) {
    for item in items {
        f(item);
        if let Content::Group { items } = &mut item.content {
            each_mut(items, f);
        }
    }
}

#[cfg(test)]
mod tests {
    use rox_canvas::{Camera, Frame, Viewport, project};
    use serde_json::json;

    use super::*;

    fn item(value: serde_json::Value) -> CanvasItem {
        serde_json::from_value(value).expect("an item parses")
    }

    fn play_button() -> CanvasItem {
        item(json!({
            "id": "play",
            "state": "player.playback",
            "cases": [
                { "when": "playing", "asset": "pause", "opacity": 0.5 },
                { "when": "paused", "visible": false },
            ],
            "content": { "kind": "image", "asset": "play" },
        }))
    }

    fn cases(pairs: &[(&'static str, &'static str)]) -> Cases {
        pairs
            .iter()
            .map(|(id, case)| (Cow::Borrowed(*id), *case))
            .collect()
    }

    #[test]
    fn layout_items_hold_a_case_each() {
        let layout = |name: &str| {
            item(json!({
                "id": name,
                "state": buttons::LAYOUT_STATE,
                "action": keymap::with_arg("switch_layout", name),
                "content": { "kind": "image", "asset": "play" },
            }))
        };
        let (cinema, compact) = (layout("Cinema"), layout("Compact"));
        let spec = followed(&cinema).next().expect("the layout state is known");

        assert_ne!(case_key(spec, &cinema), case_key(spec, &compact));

        let play = play_button();
        let playback = followed(&play).next().expect("playback is known");
        assert_eq!(case_key(playback, &play), "player.playback");
    }

    #[test]
    fn view_items_hold_a_case_each_and_ask_for_the_views() {
        let view = |name: &str| {
            item(json!({
                "id": name,
                "state": buttons::VIEW_STATE,
                "action": keymap::with_arg("show_view", name),
                "content": { "kind": "image", "asset": "play" },
            }))
        };
        let (lyrics, songs) = (view("Lyrics"), view("Songs"));
        let spec = followed(&lyrics).next().expect("the view state is known");
        assert_ne!(case_key(spec, &lyrics), case_key(spec, &songs));

        let mut canvas = CanvasState::default();
        assert!(!needs_views(&canvas));
        canvas.items.push(lyrics);
        assert!(needs_views(&canvas));
        assert!(
            picker_groups()[3]
                .1
                .iter()
                .any(|spec| spec.id == buttons::VIEW_STATE),
            "the inspector lists it with the app states"
        );
    }

    #[test]
    fn speed_items_hold_a_case_each() {
        let speed = |speed: &str| {
            item(json!({
                "id": speed,
                "state": buttons::SPEED_STATE,
                "action": keymap::with_arg("set_speed", speed),
                "content": { "kind": "image", "asset": "play" },
            }))
        };
        let (slow, fast) = (speed("0.5"), speed("1.5"));
        let spec = followed(&slow).next().expect("the speed state is known");

        assert_ne!(case_key(spec, &slow), case_key(spec, &fast));
    }

    #[test]
    fn an_item_following_nothing_is_unchanged() {
        let mut plain = play_button();
        plain.state.clear();

        let applied = resolve(&plain, &cases(&[("player.playback", "paused")]), None);
        assert_eq!(applied, Applied::default());
        assert!(!follows(&CanvasState {
            items: vec![plain],
            ..CanvasState::default()
        }));
    }

    #[test]
    fn an_unknown_state_is_unchanged() {
        let mut newer = play_button();
        newer.state = "player.from_a_newer_build".to_string();

        let mut held = Cases::new();
        held.insert("player.from_a_newer_build".into(), "paused");
        assert_eq!(resolve(&newer, &held, None), Applied::default());
        assert_eq!(resolve(&newer, &held, Some("paused")), Applied::default());

        let canvas = CanvasState {
            items: vec![newer],
            ..CanvasState::default()
        };
        assert!(!follows(&canvas), "an unknown state builds no live state");
        assert!(!needs_marks(&canvas));
    }

    #[test]
    fn a_case_with_no_entry_is_unchanged() {
        let mut button = play_button();
        button.cases.retain(|case| case.when == "playing");

        assert_eq!(
            resolve(&button, &cases(&[("player.playback", "paused")]), None),
            Applied::default()
        );

        button.cases[0].when = "sideways".to_string();
        assert_eq!(
            resolve(&button, &cases(&[("player.playback", "playing")]), None),
            Applied::default()
        );
        assert_eq!(
            resolve(&button, &Cases::new(), Some("sideways")),
            Applied::default()
        );
    }

    #[test]
    fn a_hidden_case_hides_the_item() {
        let button = play_button();
        let applied = resolve(&button, &cases(&[("player.playback", "paused")]), None);
        assert!(!applied.visible);
        assert!(resolve(&button, &cases(&[("player.playback", "playing")]), None).visible);
    }

    #[test]
    fn a_case_swaps_an_images_asset() {
        let button = play_button();

        let playing = resolve(&button, &cases(&[("player.playback", "playing")]), None);
        assert_eq!(playing.asset, Some("pause"));
        assert_eq!(playing.color, None);

        let previewed = resolve(
            &button,
            &cases(&[("player.playback", "paused")]),
            Some("playing"),
        );
        assert_eq!(previewed.asset, Some("pause"));
        assert!(previewed.visible);
    }

    #[test]
    fn a_case_looks_preview_draws_its_case() {
        let button = play_button();
        let paused = cases(&[("player.playback", "paused")]);

        let previewed = resolve(&button, &paused, Some("playing:hover"));
        assert_eq!(previewed.asset, Some("pause"));
        assert_eq!(
            previewed.case.map(|case| case.when.as_str()),
            Some("playing")
        );

        assert!(!resolve(&button, &paused, Some(":hover")).visible);
    }

    #[test]
    fn a_cases_opacity_multiplies_the_items() {
        let mut button = play_button();
        button.opacity = 0.8;
        let applied = resolve(&button, &cases(&[("player.playback", "playing")]), None);
        assert_eq!(applied.opacity, 0.5);

        let routed = Live {
            opacity: 0.5,
            ..Live::default()
        };
        let viewport = Viewport {
            width: 800.,
            height: 600.,
        };
        let stage = Frame::stage(&rox_canvas::Stage::default(), viewport);
        let camera = Camera {
            fov: 0.,
            ..Camera::default()
        };
        let projected = project(
            &button,
            &stage,
            &camera,
            viewport,
            None,
            false,
            &fold(routed, applied.opacity),
        )
        .expect("in front of the camera");
        assert!((projected.opacity - 0.8 * 0.5 * 0.5).abs() < 1e-6);

        button.cases[0].opacity = f32::NAN;
        let odd = resolve(&button, &cases(&[("player.playback", "playing")]), None);
        assert_eq!(odd.opacity, 1.);
        button.cases[0].opacity = 7.;
        let odd = resolve(&button, &cases(&[("player.playback", "playing")]), None);
        assert_eq!(odd.opacity, 1.);
    }

    #[test]
    fn changing_the_state_keeps_only_the_cases_it_has() {
        let mut button = play_button();
        button.cases.push(Case {
            when: "muted".to_string(),
            visible: false,
            ..Case::default()
        });

        set_state(&mut button, "player.mute".to_string());
        let whens: Vec<&str> = button.cases.iter().map(|case| case.when.as_str()).collect();
        assert_eq!(whens, ["muted"]);
        assert_eq!(button.state, "player.mute");

        set_state(&mut button, String::new());
        assert!(button.cases.is_empty(), "None takes every case with it");
        assert!(button.state.is_empty());
    }

    #[test]
    fn picking_a_state_fills_an_empty_on_click_only() {
        let mut button = play_button();
        set_state(&mut button, "player.repeat".to_string());
        assert_eq!(button.action, "cycle_loop");

        button.action = "next_track".to_string();
        set_state(&mut button, "player.playback".to_string());
        assert_eq!(button.action, "next_track");

        let mut grid = item(json!({ "id": "g", "content": { "kind": "grid", "dock": null } }));
        set_state(&mut grid, "player.playback".to_string());
        assert!(grid.action.is_empty(), "a grid's panels own its click");
    }

    #[test]
    fn a_case_edited_back_to_plain_saves_as_no_entry() {
        let mut button = item(json!({
            "id": "b",
            "state": "player.mute",
            "content": { "kind": "image", "asset": "a" },
        }));

        edit_case(&mut button, "muted", |case| case.visible = false);
        assert_eq!(button.cases.len(), 1);
        assert!(!button.cases[0].visible);

        edit_case(&mut button, "muted", |case| case.opacity = 0.3);
        assert_eq!(button.cases.len(), 1, "the same case is edited in place");

        edit_case(&mut button, "muted", |case| {
            case.visible = true;
            case.opacity = 1.;
        });
        assert!(button.cases.is_empty());

        let saved = serde_json::to_value(&button).unwrap();
        assert!(saved.get("cases").is_none());
    }

    #[test]
    fn marks_are_wanted_only_by_the_favourite() {
        let heart = item(json!({
            "id": "h",
            "state": "player.favourite",
            "content": { "kind": "image", "asset": "a" },
        }));
        let canvas = CanvasState {
            items: vec![play_button()],
            ..CanvasState::default()
        };
        assert!(follows(&canvas));
        assert!(!needs_marks(&canvas));

        let canvas = CanvasState {
            items: vec![item(json!({
                "id": "g",
                "content": { "kind": "group", "items": [heart] },
            }))],
            ..CanvasState::default()
        };
        assert!(needs_marks(&canvas));
    }

    fn viewport(width: f32, height: f32) -> Viewport {
        Viewport { width, height }
    }

    #[test]
    fn the_shape_turns_only_past_the_band_either_side_of_square() {
        let next = |held, width| Shape::next(held, viewport(width, 1000.));

        assert_eq!(next(None, 1001.), Some(Shape::Wide));
        assert_eq!(next(None, 999.), Some(Shape::Tall));

        assert_eq!(next(Some(Shape::Wide), 970.), Some(Shape::Wide));
        assert_eq!(next(Some(Shape::Wide), 944.), Some(Shape::Wide));
        assert_eq!(next(Some(Shape::Wide), 940.), Some(Shape::Tall));

        assert_eq!(next(Some(Shape::Tall), 1030.), Some(Shape::Tall));
        assert_eq!(next(Some(Shape::Tall), 1060.), Some(Shape::Tall));
        assert_eq!(next(Some(Shape::Tall), 1061.), Some(Shape::Wide));

        assert_eq!(
            Shape::next(Some(Shape::Tall), viewport(0., 1000.)),
            Some(Shape::Tall)
        );
        assert_eq!(Shape::next(None, viewport(800., 0.)), None);
    }

    fn sense(values: &Values) -> Sense<'_> {
        Sense {
            values,
            art: false,
            shape: None,
        }
    }

    #[test]
    fn a_field_reads_empty_exactly_when_its_placeholder_renders_nothing() {
        use crate::canvas::text::CanvasField;

        let values: Values = vec![
            (CanvasField::Title, "Roygbiv".into()),
            (CanvasField::Album, "   ".into()),
            (CanvasField::Year, "1998".into()),
        ];
        let read = |id| read_canvas(id, &sense(&values));

        assert_eq!(read("track.title"), Some("present"));
        assert_eq!(read("track.year"), Some("present"));

        assert_eq!(read("track.album"), Some("empty"));
        assert_eq!(read("track.artist"), Some("empty"));
        assert_eq!(read("track.nonsense"), None);

        let none = Values::new();
        assert_eq!(read_canvas("track.title", &sense(&none)), Some("empty"));
    }

    #[test]
    fn art_and_shape_read_what_the_canvas_holds() {
        let values = Values::new();
        let mut held = sense(&values);
        assert_eq!(read_canvas(ART, &held), Some("none"));
        assert_eq!(read_canvas(SHAPE, &held), Some("wide"));

        held.art = true;
        held.shape = Some(Shape::Tall);
        assert_eq!(read_canvas(ART, &held), Some("present"));
        assert_eq!(read_canvas(SHAPE, &held), Some("tall"));

        assert_eq!(read_canvas("player.playback", &held), None);
    }

    #[test]
    fn every_filled_placeholder_has_a_field_state_and_every_state_is_listed_once() {
        for placeholder in text::PLACEHOLDERS {
            let id = format!("{TRACK}{}", placeholder.trim_matches('%'));
            assert!(spec(&id).is_some(), "{placeholder} has no {id}");
        }

        for canvas in CANVAS_STATES {
            assert!(
                buttons::STATES.iter().all(|spec| spec.id != canvas.id),
                "{} is in both tables",
                canvas.id
            );
        }

        let listed: Vec<&str> = picker_groups()
            .iter()
            .flat_map(|(_, specs)| specs.iter().map(|spec| spec.id))
            .collect();
        let every = buttons::STATES.iter().chain(CANVAS_STATES);
        assert_eq!(listed.len(), every.clone().count());
        for spec in every {
            assert_eq!(
                listed.iter().filter(|id| **id == spec.id).count(),
                1,
                "{}",
                spec.id
            );
        }
    }

    #[test]
    fn a_change_moves_at_the_pace_of_the_state_that_changed() {
        let rest = Turn::default();
        let held = Turn {
            still: true,
            ..rest
        };

        let mut shaped = item(json!({ "id": "s", "state": SHAPE }));
        assert_eq!(ease_length(&shaped, rest), Duration::ZERO);

        shaped.ease = Some(120);
        assert_eq!(ease_length(&shaped, rest), Duration::from_millis(120));
        assert_eq!(ease_length(&shaped, held), Duration::ZERO);

        let playing = item(json!({ "id": "p", "state": "player.playback" }));
        assert_eq!(ease_length(&playing, rest), fades::EASE);
        let themed = item(json!({ "id": "t", "state": THEME }));
        assert_eq!(
            ease_length(&themed, rest),
            rox_design::palette::theme_ease()
        );

        let every = item(json!({
            "id": "e", "state": "player.playback", "also": [THEME, SHAPE],
        }));
        let was = cases(&[
            ("player.playback", "playing"),
            (THEME, "dark"),
            (SHAPE, "wide"),
        ]);
        let after = |state, value| {
            let mut now = was.clone();
            now.insert(Cow::Borrowed(state), value);
            Turn::between(&was, &now, false)
        };
        assert_eq!(
            ease_length(&every, after("player.playback", "paused")),
            fades::EASE
        );
        assert_eq!(
            ease_length(&every, after(THEME, "light")),
            rox_design::palette::theme_ease()
        );
        assert_eq!(ease_length(&every, after(SHAPE, "tall")), Duration::ZERO);
        assert_eq!(
            ease_length(&playing, after(SHAPE, "tall")),
            fades::EASE,
            "a state the item doesn't follow has no say"
        );

        assert_eq!(default_ease(&playing), Some(fades::EASE));
        assert_eq!(default_ease(&every), None, "its states ease differently");
    }

    // ── Items following several states ──

    fn four_ways() -> CanvasItem {
        item(json!({
            "id": "play",
            "state": "player.playback",
            "also": [THEME],
            "hover": { "asset": "play-lit" },
            "cases": [
                { "when": "playing", "asset": "pause", "hover": { "asset": "pause-lit" } },
                { "also": { "app.theme": "light" }, "asset": "play-day",
                  "hover": { "asset": "play-day-lit" } },
                { "when": "playing", "also": { "app.theme": "light" }, "asset": "pause-day",
                  "hover": { "asset": "pause-day-lit" } },
            ],
            "content": { "kind": "image", "asset": "play" },
        }))
    }

    fn at(playback: &'static str, theme: &'static str) -> Cases {
        cases(&[("player.playback", playback), (THEME, theme)])
    }

    #[test]
    fn a_button_has_a_picture_and_a_hover_for_each_combination() {
        let button = four_ways();
        let shown = |playback, theme| {
            let held = at(playback, theme);
            let applied = resolve(&button, &held, None);
            let hover = applied.case.map_or(&button.hover, |case| &case.hover);
            let hover = hover.as_ref().map(|look| look.asset.clone()).unwrap();
            (applied.asset.unwrap_or("play").to_string(), hover)
        };
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());

        assert_eq!(shown("paused", "dark"), pair("play", "play-lit"));
        assert_eq!(shown("playing", "dark"), pair("pause", "pause-lit"));
        assert_eq!(shown("paused", "light"), pair("play-day", "play-day-lit"));
        assert_eq!(
            shown("playing", "light"),
            pair("pause-day", "pause-day-lit")
        );
    }

    #[test]
    fn the_case_naming_most_wins_and_the_earlier_one_a_tie() {
        let winner = |held: serde_json::Value| {
            let item = item(json!({
                "id": "x", "state": "player.playback", "also": [THEME], "cases": held,
            }));
            let held = at("playing", "light");
            resolve(&item, &held, None).asset.map(str::to_string)
        };
        let light = json!({ "also": { "app.theme": "light" }, "asset": "light" });
        let playing = json!({ "when": "playing", "asset": "playing" });
        let both = json!({
            "when": "playing", "also": { "app.theme": "light" }, "asset": "both",
        });
        let dark = json!({
            "when": "playing", "also": { "app.theme": "dark" }, "asset": "dark",
        });
        let any = json!({ "asset": "any" });
        let stray = json!({ "also": { "player.mute": "on" }, "asset": "stray" });

        assert_eq!(winner(json!([light, playing])).as_deref(), Some("light"));
        assert_eq!(winner(json!([playing, light])).as_deref(), Some("playing"));
        assert_eq!(
            winner(json!([any, light, both, dark])).as_deref(),
            Some("both")
        );
        assert_eq!(winner(json!([dark, any])).as_deref(), Some("any"));
        assert_eq!(
            winner(json!([dark, stray])),
            None,
            "a state it doesn't follow"
        );
    }

    #[test]
    fn a_case_naming_nothing_never_applies_to_an_item_following_one_state() {
        let mut button = play_button();
        button.cases.insert(
            0,
            Case {
                asset: "stray".into(),
                ..Case::default()
            },
        );

        let playing = cases(&[("player.playback", "playing")]);
        assert_eq!(resolve(&button, &playing, None).asset, Some("pause"));
        button.cases.truncate(1);
        assert_eq!(resolve(&button, &playing, None), Applied::default());
    }

    #[test]
    fn without_its_other_states_the_item_reads_as_following_the_first() {
        let mut saved = serde_json::to_value(four_ways()).unwrap();
        saved.as_object_mut().unwrap().remove("also");
        for case in saved["cases"].as_array_mut().unwrap() {
            case.as_object_mut().unwrap().remove("also");
        }

        let older = item(saved);
        assert_eq!(
            resolve(&older, &at("playing", "light"), None).asset,
            Some("pause")
        );
        assert_eq!(resolve(&older, &at("paused", "light"), None).asset, None);
    }

    #[test]
    fn every_state_an_item_follows_is_read() {
        let canvas = canvas(vec![item(json!({
            "id": "x",
            "state": "player.from_a_newer_build",
            "also": ["track.album", "player.favourite", buttons::VIEW_STATE],
        }))]);

        assert!(follows(&canvas));
        assert!(needs_values(&canvas) && needs_marks(&canvas) && needs_views(&canvas));
    }

    #[test]
    fn a_state_joins_changes_and_leaves_with_its_values() {
        let mut button = play_button();
        let own = button.cases.clone();

        set_state_at(&mut button, 1, THEME);
        assert_eq!(button.also, [THEME]);
        assert_eq!(button.cases, own, "the cases it had stand for any theme");
        set_state_at(&mut button, 1, "player.playback");
        assert_eq!(button.also, [THEME], "no state twice");

        let mut four = four_ways();
        set_state_at(&mut four, 0, "");
        assert_eq!((four.state.as_str(), four.also.len()), (THEME, 0));
        let left: Vec<_> = four
            .cases
            .iter()
            .map(|case| (&*case.when, &*case.asset))
            .collect();
        assert_eq!(left, [("light", "play-day")]);

        let mut four = four_ways();
        set_state_at(&mut four, 1, "");
        assert_eq!(four.state, "player.playback");
        let left: Vec<_> = four
            .cases
            .iter()
            .map(|case| (&*case.when, &*case.asset))
            .collect();
        assert_eq!(left, [("playing", "pause")]);
        assert!(four.also.is_empty() && four.cases[0].also.is_empty());

        let mut fields = item(json!({
            "id": "f", "state": "app.theme", "also": ["track.title"],
            "cases": [{ "when": "dark", "also": { "track.title": "empty" }, "asset": "a" }],
        }));
        set_state_at(&mut fields, 1, "track.album");
        assert_eq!(
            fields.cases[0].also["track.album"], "empty",
            "a shared value stays"
        );
    }

    #[test]
    fn a_new_case_takes_a_free_combination_and_changes_nothing_yet() {
        let mut button = four_ways();
        let before = button.clone();

        while add_case(&mut button) {
            assert!(button.cases.len() < 50);
        }
        for playback in ["playing", "paused"] {
            for theme in ["dark", "light"] {
                let held = at(playback, theme);
                let was = resolve(&before, &held, None).asset;
                assert_eq!(resolve(&button, &held, None).asset, was);
            }
        }

        let last = button.cases.len() - 1;
        edit_case(&mut button, Pick::At(last), |case| *case = Case::default());
        assert_eq!(
            button.cases.len(),
            last + 1,
            "a plain case among several stays"
        );
    }

    #[test]
    fn a_previewed_case_shows_whatever_would_win() {
        let button = four_ways();
        let held = at("playing", "light");

        assert_eq!(resolve(&button, &held, Some("#0")).asset, Some("pause"));
        assert_eq!(
            resolve(&button, &held, Some("#1:hover")).asset,
            Some("play-day")
        );
        assert_eq!(resolve(&button, &held, Some("#9")).asset, Some("pause-day"));
        assert_eq!(
            resolve(&button, &held, Some(":hover")).asset,
            Some("pause-day")
        );

        for spec in buttons::STATES.iter().chain(CANVAS_STATES) {
            assert!(spec.cases.iter().all(|case| !case.id.starts_with('#')));
        }
    }

    #[test]
    fn a_shape_edit_on_an_item_following_more_stays_in_that_shape() {
        let mut held = canvas(vec![item(json!({
            "id": "x",
            "state": "player.playback",
            "also": [SHAPE],
            "cases": [{ "when": "playing", "asset": "pause" }],
            "content": { "kind": "image", "asset": "play" },
        }))]);
        let own = held.items[0].place;

        let across = View {
            cases: cases(&[("player.playback", "playing"), (SHAPE, "tall")]),
            preview: None,
            across: Some(SHAPE),
        };
        edit_drawn(&mut held, &across, |drawn| {
            drawn.find_mut("x").unwrap().place.scale = 3.;
        });

        let edited = &held.items[0];
        assert_eq!(edited.place, own);
        assert_eq!(edited.cases.len(), 2);
        assert_eq!(edited.cases[0].place, None);

        let tall = resolve(edited, &across.cases, None);
        assert_eq!(tall.asset, Some("pause"), "it keeps what playing showed");
        assert_eq!(tall.case.and_then(|case| case.place?.scale), Some(3.));

        let wide = cases(&[("player.playback", "playing"), (SHAPE, "wide")]);
        assert_eq!(resolve(edited, &wide, None).case, Some(&edited.cases[0]));
        assert_eq!(shape_of(edited, "#1"), Some("tall"));
        assert_eq!(shape_of(edited, "#0"), None);
    }

    fn deck() -> CanvasItem {
        item(json!({
            "id": "deck",
            "state": SHAPE,
            "place": { "anchor": "left", "size": [{ "stage": 0.3 }, { "stage": 1.0 }] },
            "stack": { "axis": "y", "gap": 10 },
            "cases": [{
                "when": "tall",
                "place": { "anchor": "top", "size": [{ "stage": 1.0 }, { "stage": 0.4 }] },
                "stack": { "axis": "x", "gap": 20 },
            }],
            "content": { "kind": "group", "items": [
                { "id": "cover", "content": { "kind": "image", "asset": "c" } },
                { "id": "list", "content": { "kind": "grid", "dock": { "big": true } } },
            ] },
        }))
    }

    fn canvas(items: Vec<CanvasItem>) -> CanvasState {
        CanvasState {
            items,
            ..CanvasState::default()
        }
    }

    #[test]
    fn a_case_that_moves_places_a_shallow_copy() {
        let deck = deck();
        let wide = cases(&[(SHAPE, "wide")]);
        let tall = cases(&[(SHAPE, "tall")]);

        let as_wide = placed(&deck, resolve(&deck, &wide, None).case);
        assert!(matches!(as_wide, Cow::Borrowed(_)), "no entry, no copy");

        let as_tall = placed(&deck, resolve(&deck, &tall, None).case);
        assert_eq!(as_tall.place.anchor, rox_canvas::Anchor::Top);
        assert_eq!(as_tall.stack.map(|stack| stack.gap), Some(20.));

        assert!(matches!(&as_tall.content, Content::Group { items } if items.is_empty()));
    }

    #[test]
    fn a_stacks_children_are_copied_only_when_one_moves() {
        let Content::Group { items } = deck().content else {
            unreachable!()
        };
        assert!(matches!(
            placed_children(&items, &cases(&[(SHAPE, "tall")]), None),
            Cow::Borrowed(_)
        ));

        let mut moving = items.clone();
        moving[1].state = SHAPE.to_string();
        moving[1].cases = vec![Case {
            when: "tall".into(),
            place: Some(rox_canvas::PlaceOverride {
                size: Some([rox_canvas::Length::Units(5.), rox_canvas::Length::Units(6.)]),
                ..Default::default()
            }),
            ..Case::default()
        }];
        let laid = placed_children(&moving, &cases(&[(SHAPE, "tall")]), None);
        assert_eq!(laid[1].place.size[0], rox_canvas::Length::Units(5.));

        assert!(matches!(&laid[1].content, Content::Grid { dock } if dock.is_null()));
    }

    fn view(case: &'static str, preview: Option<&str>) -> View {
        View {
            cases: cases(&[(SHAPE, case)]),
            preview: preview.map(|case| ("deck".to_string(), case.to_string())),
            across: None,
        }
    }

    #[test]
    fn an_edit_under_a_previewed_case_lands_in_that_case_only() {
        let mut held = canvas(vec![deck()]);
        let own = held.items[0].place;

        edit_drawn(&mut held, &view("wide", Some("tall")), |drawn| {
            let deck = drawn.find_mut("deck").unwrap();
            assert_eq!(
                deck.place.anchor,
                rox_canvas::Anchor::Top,
                "edits see it drawn"
            );
            deck.place.position = rox_canvas::Position::units([0., 30., 0.]);
        });

        let deck = &held.items[0];
        assert_eq!(deck.place, own, "the item's own place is untouched");
        let tall = deck.cases[0].place.expect("tall keeps its place");
        assert_eq!(
            tall.position,
            Some(rox_canvas::Position::units([0., 30., 0.]))
        );
        assert_eq!(tall.anchor, Some(rox_canvas::Anchor::Top));

        let Content::Group { items } = &deck.content else {
            unreachable!()
        };
        assert!(matches!(&items[1].content, Content::Grid { dock } if dock["big"] == true));
    }

    #[test]
    fn an_edit_where_no_case_moves_the_item_lands_on_the_item() {
        let mut held = canvas(vec![deck()]);
        let tall = held.items[0].cases[0].clone();

        edit_drawn(&mut held, &view("wide", None), |drawn| {
            drawn.find_mut("deck").unwrap().place.scale = 2.;
        });
        assert_eq!(held.items[0].place.scale, 2.);
        assert_eq!(held.items[0].cases[0], tall);

        edit_drawn(&mut held, &view("tall", None), |drawn| {
            let deck = drawn.find_mut("deck").unwrap();
            deck.stack = deck
                .stack
                .map(|stack| rox_canvas::Stack { gap: 4., ..stack });
        });
        assert_eq!(held.items[0].stack.map(|stack| stack.gap), Some(10.));
        assert_eq!(
            held.items[0].cases[0].stack.map(|stack| stack.gap),
            Some(4.)
        );
    }

    #[test]
    fn a_canvas_where_nothing_moves_is_edited_straight() {
        let mut plain = canvas(vec![play_button()]);
        let before = plain.clone();
        let mut seen = None;
        edit_drawn(&mut plain, &View::default(), |canvas| {
            seen = Some(canvas.clone());
            canvas.items[0].opacity = 0.5;
        });

        assert_eq!(seen, Some(before));
        assert!(matches!(drawn(&plain, &View::default()), Cow::Borrowed(_)));
        assert_eq!(plain.items[0].opacity, 0.5);
    }

    #[test]
    fn a_reset_drops_the_cases_place_and_keeps_the_items() {
        let mut held = canvas(vec![deck()]);
        let own = held.items[0].place;

        edit_drawn(&mut held, &view("tall", None), |drawn| {
            let deck = drawn.find_mut("deck").unwrap();
            edit_case(deck, "tall", |case| case.place = None);
        });

        assert_eq!(held.items[0].place, own);
        assert_eq!(held.items[0].cases[0].place, None);
        assert!(held.items[0].cases[0].stack.is_some());
    }

    #[test]
    fn the_shape_preview_reaches_every_item_following_it() {
        let mut follower = play_button();
        follower.id = "other".into();
        follower.state = SHAPE.to_string();
        follower.cases.clear();
        let mut held = canvas(vec![deck(), follower]);

        let across = View {
            cases: cases(&[(SHAPE, "tall")]),
            preview: None,
            across: Some(SHAPE),
        };
        edit_drawn(&mut held, &across, |drawn| {
            drawn.find_mut("other").unwrap().place.scale = 3.;
        });

        let other = &held.items[1];
        assert_eq!(other.place.scale, 1.);
        assert_eq!(other.cases[0].when, "tall");
        assert_eq!(other.cases[0].place.and_then(|place| place.scale), Some(3.));
    }
}
