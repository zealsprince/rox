use std::cell::Cell;
use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::place::{
    CENTRE, PlaceOverride, Position, centred, is_off, no_growth, no_limits, no_margin,
};
use crate::stack::{Stack, StackAlign};

pub const CANVAS_VERSION: u32 = 1;

/// Bounds how deep reading, building and drawing a hand-edited layout recurses.
pub const MAX_DEPTH: usize = 8;

pub const MAX_CANVAS_DEPTH: usize = 4;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CanvasState {
    pub version: u32,
    pub stage: Stage,
    pub camera: Camera,
    #[serde(skip_serializing_if = "Idle::is_rest")]
    pub idle: Idle,
    #[serde(deserialize_with = "lenient_items")]
    pub items: Vec<CanvasItem>,
}

impl Default for CanvasState {
    fn default() -> Self {
        Self {
            version: CANVAS_VERSION,
            stage: Stage::default(),
            camera: Camera::default(),
            idle: Idle::Rest,
            items: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stage {
    pub width: f32,
    pub height: f32,
    pub fit: Fit,
}

impl Default for Stage {
    fn default() -> Self {
        Self {
            width: 1920.,
            height: 1080.,
            fit: Fit::Anchor,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    #[default]
    Anchor,
    Contain,
    Cover,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Idle {
    #[default]
    Rest,
    Hold,
}

impl Idle {
    pub fn is_rest(&self) -> bool {
        *self == Idle::Rest
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Camera {
    pub fov: f32,
    pub parallax: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            fov: 35.,
            parallax: 0.,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CanvasItem {
    pub id: String,
    pub name: String,
    pub place: Place,
    pub visible: bool,
    pub locked: bool,
    pub opacity: f32,
    #[serde(skip_serializing_if = "Sway::is_still")]
    pub sway: Sway,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub action: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub state: String,
    /// The states it follows besides `state`, which a build that knows only one still reads.
    #[serde(
        deserialize_with = "lenient_states",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub also: Vec<String>,
    #[serde(
        deserialize_with = "lenient_cases",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub cases: Vec<Case>,
    #[serde(
        deserialize_with = "lenient_look",
        skip_serializing_if = "Option::is_none"
    )]
    pub hover: Option<Look>,
    #[serde(
        deserialize_with = "lenient_look",
        skip_serializing_if = "Option::is_none"
    )]
    pub pressed: Option<Look>,
    #[serde(deserialize_with = "lenient_hit", skip_serializing_if = "Hit::is_box")]
    pub hit: Hit,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ease: Option<u32>,
    /// When it's there at all outside design mode. None is always.
    #[serde(
        deserialize_with = "lenient_visibility",
        skip_serializing_if = "Option::is_none"
    )]
    pub visibility: Option<Visibility>,
    #[serde(
        deserialize_with = "crate::stack::lenient_stack",
        skip_serializing_if = "Option::is_none"
    )]
    pub stack: Option<Stack>,
    pub content: Content,
}

impl Default for CanvasItem {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            place: Place::default(),
            visible: true,
            locked: false,
            opacity: 1.,
            sway: Sway::default(),
            action: String::new(),
            state: String::new(),
            also: Vec::new(),
            cases: Vec::new(),
            hover: None,
            pressed: None,
            hit: Hit::Box,
            ease: None,
            visibility: None,
            stack: None,
            content: Content::default(),
        }
    }
}

impl CanvasItem {
    /// Every state it follows, the first first, each once.
    pub fn states(&self) -> impl Iterator<Item = &str> {
        let also = self.also.iter().enumerate().filter_map(|(ix, state)| {
            let fresh = *state != self.state && !self.also[..ix].contains(state);
            fresh.then_some(state)
        });

        std::iter::once(&self.state)
            .chain(also)
            .map(String::as_str)
            .filter(|state| !state.is_empty())
    }

    pub fn assets(&self) -> impl Iterator<Item = &str> {
        let looks = [&self.hover, &self.pressed].into_iter().flatten();
        let case_looks = self
            .cases
            .iter()
            .flat_map(|case| [&case.hover, &case.pressed].into_iter().flatten());
        self.content
            .asset()
            .into_iter()
            .chain(self.cases.iter().map(|case| case.asset.as_str()))
            .chain(looks.map(|look| look.asset.as_str()))
            .chain(case_looks.map(|look| look.asset.as_str()))
            .filter(|asset| !asset.is_empty())
    }

    pub fn assets_mut(&mut self, f: &mut dyn FnMut(&mut String)) {
        if let Content::Image { asset, .. } = &mut self.content
            && !asset.is_empty()
        {
            f(asset);
        }

        for case in &mut self.cases {
            if !case.asset.is_empty() {
                f(&mut case.asset);
            }
        }

        for look in [&mut self.hover, &mut self.pressed].into_iter().flatten() {
            if !look.asset.is_empty() {
                f(&mut look.asset);
            }
        }

        for case in &mut self.cases {
            for look in [&mut case.hover, &mut case.pressed].into_iter().flatten() {
                if !look.asset.is_empty() {
                    f(&mut look.asset);
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hit {
    #[default]
    Box,
    Off,
    Picture,
}

impl Hit {
    pub fn is_box(&self) -> bool {
        *self == Hit::Box
    }
}

impl Serialize for Hit {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Hit::Box => serializer.serialize_bool(true),
            Hit::Off => serializer.serialize_bool(false),
            Hit::Picture => serializer.serialize_str("picture"),
        }
    }
}

fn lenient_hit<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Hit, D::Error> {
    Ok(match Value::deserialize(deserializer)? {
        Value::Bool(true) | Value::Null => Hit::Box,
        Value::Bool(false) => Hit::Off,
        Value::String(how) if how == "picture" => Hit::Picture,
        other => {
            log::warn!("canvas: reading a hit of {other} as the whole box");
            Hit::Box
        }
    })
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Case {
    /// The value it names for the item's first state. Empty names none.
    pub when: String,
    /// The values it names for the item's other states, by state id.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub also: BTreeMap<String, String>,
    pub visible: bool,
    pub opacity: f32,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub asset: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub color: String,
    #[serde(
        deserialize_with = "lenient_look",
        skip_serializing_if = "Option::is_none"
    )]
    pub hover: Option<Look>,
    #[serde(
        deserialize_with = "lenient_look",
        skip_serializing_if = "Option::is_none"
    )]
    pub pressed: Option<Look>,
    #[serde(
        deserialize_with = "lenient_place",
        skip_serializing_if = "Option::is_none"
    )]
    pub place: Option<PlaceOverride>,
    #[serde(
        deserialize_with = "crate::stack::lenient_stack",
        skip_serializing_if = "Option::is_none"
    )]
    pub stack: Option<Stack>,
}

impl Default for Case {
    fn default() -> Self {
        Self {
            when: String::new(),
            also: BTreeMap::new(),
            visible: true,
            opacity: 1.,
            asset: String::new(),
            color: String::new(),
            hover: None,
            pressed: None,
            place: None,
            stack: None,
        }
    }
}

impl Case {
    pub fn is_plain(&self) -> bool {
        *self
            == Case {
                when: self.when.clone(),
                also: self.also.clone(),
                ..Case::default()
            }
    }

    /// The state and value pairs it names, where `first` is its item's first state.
    pub fn names<'a>(&'a self, first: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> {
        let also = self
            .also
            .iter()
            .map(|(state, value)| (state.as_str(), value.as_str()));

        std::iter::once((first, self.when.as_str()))
            .chain(also)
            .filter(|(_, value)| !value.is_empty())
    }

    pub fn moves(&self) -> bool {
        self.place.is_some() || self.stack.is_some()
    }
}

fn lenient_place<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<PlaceOverride>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    if value.is_null() {
        return Ok(None);
    }

    match PlaceOverride::deserialize(value) {
        Ok(place) => Ok(Some(place)),
        Err(e) => {
            log::warn!("canvas: dropping a case's place that doesn't parse: {e}");
            Ok(None)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub opacity: f32,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub asset: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub color: String,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            opacity: 1.,
            asset: String::new(),
            color: String::new(),
        }
    }
}

impl Look {
    pub fn is_plain(&self) -> bool {
        *self == Look::default()
    }
}

fn lenient_look<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Look>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    if value.is_null() {
        return Ok(None);
    }

    match Look::deserialize(value) {
        Ok(look) => Ok(Some(look)),
        Err(e) => {
            log::warn!("canvas: dropping a hover or pressed look that doesn't parse: {e}");
            Ok(None)
        }
    }
}

/// Keeps an item hidden or dimmed until the pointer calls it up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Visibility {
    pub show: Show,
    /// Read only while `show` is `Hovered`.
    #[serde(skip_serializing_if = "HoverArea::is_item")]
    pub area: HoverArea,
    /// What's left of its opacity while hidden. Read it through `Visibility::floor`.
    #[serde(skip_serializing_if = "is_nothing")]
    pub hidden: f32,
    /// In milliseconds, as are the two under it. None is the default for `show`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fade_in: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fade_out: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hide_after: Option<u32>,
    #[serde(skip_serializing_if = "Effect::is_fade")]
    pub effect: Effect,
}

impl Visibility {
    pub fn floor(&self) -> f32 {
        if self.hidden.is_finite() {
            self.hidden.clamp(0., 1.)
        } else {
            0.
        }
    }
}

fn is_nothing(value: &f32) -> bool {
    *value == 0.
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Show {
    /// While the pointer is in its hover area.
    #[default]
    Hovered,
    /// While the pointer moves over the canvas, and until it has rested a while.
    Moving,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HoverArea {
    #[default]
    Item,
    Canvas,
}

impl HoverArea {
    pub fn is_item(&self) -> bool {
        *self == HoverArea::Item
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    #[default]
    Fade,
    /// Fades and moves towards the nearest edge of the canvas.
    Slide,
}

impl Effect {
    pub fn is_fade(&self) -> bool {
        *self == Effect::Fade
    }
}

/// One that doesn't parse leaves the item always shown.
fn lenient_visibility<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Visibility>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    if value.is_null() {
        return Ok(None);
    }

    match Visibility::deserialize(value) {
        Ok(visibility) => Ok(Some(visibility)),
        Err(e) => {
            log::warn!("canvas: dropping a visibility that doesn't parse: {e}");
            Ok(None)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Place {
    pub anchor: Anchor,
    pub position: Position,
    pub size: [Length; 2],
    #[serde(skip_serializing_if = "no_limits")]
    pub min_size: [Option<f32>; 2],
    #[serde(skip_serializing_if = "no_limits")]
    pub max_size: [Option<f32>; 2],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aspect: Option<f32>,
    /// A held shape covers its width and height instead of sitting inside them. Read it through
    /// `Place::fills`.
    #[serde(skip_serializing_if = "is_off")]
    pub fill: bool,
    /// Width and height edit together at their current ratio. An editing aid, unlike `aspect`,
    /// which holds the drawn shape.
    #[serde(skip_serializing_if = "is_off")]
    pub linked: bool,
    pub rotation: [f32; 3],
    pub scale: f32,
    /// The point the item turns and scales about, as a fraction of its own box. Read it
    /// through `Place::pivot`.
    #[serde(skip_serializing_if = "centred")]
    pub pivot: [f32; 2],
    #[serde(skip_serializing_if = "no_growth")]
    pub grow: f32,
    #[serde(skip_serializing_if = "no_margin")]
    pub margin: [f32; 2],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub align_self: Option<StackAlign>,
}

impl Default for Place {
    fn default() -> Self {
        Self {
            anchor: Anchor::Center,
            position: Position::default(),
            size: [Length::Units(480.), Length::Units(320.)],
            min_size: [None; 2],
            max_size: [None; 2],
            aspect: None,
            fill: false,
            linked: false,
            rotation: [0.; 3],
            scale: 1.,
            pivot: CENTRE,
            grow: 0.,
            margin: [0.; 2],
            align_self: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sway {
    pub position: [f32; 3],
    pub rotation: [f32; 3],
}

impl Sway {
    fn is_still(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Length {
    Units(f32),
    Stage(f32),
    Mixed { stage: f32, units: f32 },
}

impl Length {
    pub fn resolve(self, parent_axis: f32) -> f32 {
        match self {
            Length::Units(n) => n,
            Length::Stage(f) => f * parent_axis,
            Length::Mixed { stage, units } => stage * parent_axis + units,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Anchor {
    TopLeft,
    Top,
    TopRight,
    Left,
    #[default]
    Center,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

impl Anchor {
    pub const ALL: [Anchor; 9] = [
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

    pub fn fraction(self) -> [f32; 2] {
        match self {
            Anchor::TopLeft => [0., 0.],
            Anchor::Top => [0.5, 0.],
            Anchor::TopRight => [1., 0.],
            Anchor::Left => [0., 0.5],
            Anchor::Center => [0.5, 0.5],
            Anchor::Right => [1., 0.5],
            Anchor::BottomLeft => [0., 1.],
            Anchor::Bottom => [0.5, 1.],
            Anchor::BottomRight => [1., 1.],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageFit {
    #[default]
    Contain,
    Cover,
    Stretch,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    Left,
    #[default]
    Center,
    Right,
}

// `remote = "Self"` makes the derives inherent fns, which the trait impls wrap to keep `Unknown`
// raw.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(remote = "Self", tag = "kind", rename_all = "snake_case")]
pub enum Content {
    Grid {
        dock: Value,
    },
    Group {
        #[serde(default, deserialize_with = "lenient_items")]
        items: Vec<CanvasItem>,
    },
    Image {
        asset: String,
        #[serde(default)]
        fit: ImageFit,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        slice: Option<[u32; 4]>,
        /// Hard pixel edges at any size, for every picture the item shows, its cases and looks
        /// included.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        pixelated: bool,
    },
    Text {
        text: String,
        #[serde(default)]
        font: Option<String>,
        size: f32,
        color: String,
        #[serde(default)]
        align: Align,
    },
    Shader {
        shader: Value,
    },
    Target {
        /// Named `owner` because the dump walkers read that key into `requires`.
        owner: String,
        width: u32,
        height: u32,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        rests: bool,
        #[serde(default)]
        config: Value,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        aside: BTreeMap<String, Value>,
        #[serde(default)]
        sizing: TargetSize,
        #[serde(default = "full_scale", skip_serializing_if = "is_full_scale")]
        scale: u32,
        #[serde(default = "cover")]
        fit: ImageFit,
        #[serde(default = "prompts", skip_serializing_if = "is_prompting")]
        prompt: bool,
        /// The most frames a second it shows. None leaves it to the application's limits.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_fps: Option<u32>,
    },
    #[serde(skip)]
    Unknown(Value),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetSize {
    Fixed,

    #[default]
    Follow,
}

fn full_scale() -> u32 {
    100
}

fn is_full_scale(scale: &u32) -> bool {
    *scale == 100
}

fn prompts() -> bool {
    true
}

fn is_prompting(prompt: &bool) -> bool {
    *prompt
}

fn cover() -> ImageFit {
    ImageFit::Cover
}

const KINDS: [&str; 6] = ["grid", "group", "image", "text", "shader", "target"];

impl Default for Content {
    fn default() -> Self {
        Content::Unknown(Value::Null)
    }
}

impl Content {
    pub fn asset(&self) -> Option<&str> {
        match self {
            Content::Image { asset, .. } => Some(asset.as_str()).filter(|a| !a.is_empty()),
            _ => None,
        }
    }
}

impl Serialize for Content {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Content::Unknown(value) => value.serialize(serializer),
            known => Content::serialize(known, serializer),
        }
    }
}

impl<'de> Deserialize<'de> for Content {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        let kind = value.get("kind").and_then(Value::as_str);

        // Checked while reading, so a hand-edited canvas can't nest without end.
        let _level = match kind {
            Some("group") => match GroupLevel::enter() {
                Some(level) => Some(level),
                None => {
                    log::warn!(
                        "canvas: a group nests past {MAX_DEPTH} levels, keeping it as saved"
                    );
                    return Ok(Content::Unknown(value));
                }
            },
            _ => None,
        };

        match Content::deserialize(&value) {
            Ok(content) => Ok(content),

            Err(e) => {
                match kind {
                    Some(kind) if KINDS.contains(&kind) => {
                        log::warn!("canvas: keeping a {kind} item whose body doesn't parse: {e}")
                    }
                    _ => log::debug!("canvas: keeping an item of a kind this build doesn't know"),
                }
                Ok(Content::Unknown(value))
            }
        }
    }
}

thread_local! {
    static GROUP_LEVEL: Cell<usize> = const { Cell::new(0) };
}

struct GroupLevel;

impl GroupLevel {
    fn enter() -> Option<GroupLevel> {
        GROUP_LEVEL.with(|level| {
            if level.get() >= MAX_DEPTH {
                return None;
            }

            level.set(level.get() + 1);
            Some(GroupLevel)
        })
    }
}

impl Drop for GroupLevel {
    fn drop(&mut self) {
        GROUP_LEVEL.with(|level| level.set(level.get() - 1));
    }
}

fn lenient_items<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<CanvasItem>, D::Error> {
    let raw = Vec::<Value>::deserialize(deserializer)?;

    Ok(raw
        .into_iter()
        .filter_map(|value| match CanvasItem::deserialize(value) {
            Ok(item) => Some(item),
            Err(e) => {
                log::warn!("canvas: dropping an item that doesn't parse: {e}");
                None
            }
        })
        .collect())
}

fn lenient_states<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<String>, D::Error> {
    let value = Value::deserialize(deserializer)?;

    Vec::<String>::deserialize(value).or_else(|e| {
        log::warn!("canvas: dropping an item's other states, which don't parse: {e}");
        Ok(Vec::new())
    })
}

fn lenient_cases<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Case>, D::Error> {
    let Value::Array(raw) = Value::deserialize(deserializer)? else {
        log::warn!("canvas: dropping cases that aren't a list");
        return Ok(Vec::new());
    };

    Ok(raw
        .into_iter()
        .filter_map(|value| match Case::deserialize(value) {
            Ok(case) => Some(case),
            Err(e) => {
                log::warn!("canvas: dropping a case that doesn't parse: {e}");
                None
            }
        })
        .collect())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cost {
    pub items: usize,
    pub grids: usize,
    pub shaders: usize,
    pub depth: usize,
    pub targets: usize,
    pub target_pixels: u64,
}

impl CanvasState {
    pub fn walk(&self, f: &mut dyn FnMut(&CanvasItem, usize)) {
        walk_items(&self.items, 0, f);
    }

    pub fn find(&self, id: &str) -> Option<&CanvasItem> {
        find_in(&self.items, id)
    }

    pub fn find_mut(&mut self, id: &str) -> Option<&mut CanvasItem> {
        find_in_mut(&mut self.items, id)
    }

    pub fn grid_dumps(&self) -> Vec<&Value> {
        let mut dumps = Vec::new();
        collect_dumps(&self.items, &mut dumps);
        dumps
    }

    pub fn fresh_id(&self, stem: &str) -> String {
        let mut taken = HashSet::new();
        self.walk(&mut |item, _| {
            taken.insert(item.id.clone());
        });

        if !taken.contains(stem) {
            return stem.to_owned();
        }

        (2..)
            .map(|n| format!("{stem}-{n}"))
            .find(|id| !taken.contains(id))
            .expect("an unbounded range finds a free id")
    }

    pub fn cost(&self) -> Cost {
        let mut cost = Cost::default();

        self.walk(&mut |item, level| {
            cost.items += 1;

            match item.content {
                Content::Grid { .. } => cost.grids += 1,
                Content::Shader { .. } => cost.shaders += 1,
                Content::Group { .. } => cost.depth = cost.depth.max(level + 1),
                Content::Target { width, height, .. } => {
                    cost.targets += 1;

                    cost.target_pixels = cost
                        .target_pixels
                        .saturating_add(u64::from(width) * u64::from(height));
                }
                _ => {}
            }
        });

        cost
    }
}

fn walk_items(items: &[CanvasItem], level: usize, f: &mut dyn FnMut(&CanvasItem, usize)) {
    for item in items {
        f(item, level);

        if let Content::Group { items } = &item.content {
            walk_items(items, level + 1, f);
        }
    }
}

fn find_in<'a>(items: &'a [CanvasItem], id: &str) -> Option<&'a CanvasItem> {
    items.iter().find_map(|item| {
        if item.id == id {
            return Some(item);
        }

        match &item.content {
            Content::Group { items } => find_in(items, id),
            _ => None,
        }
    })
}

fn find_in_mut<'a>(items: &'a mut [CanvasItem], id: &str) -> Option<&'a mut CanvasItem> {
    for item in items {
        if item.id == id {
            return Some(item);
        }

        if let Content::Group { items } = &mut item.content
            && let Some(found) = find_in_mut(items, id)
        {
            return Some(found);
        }
    }

    None
}

fn collect_dumps<'a>(items: &'a [CanvasItem], dumps: &mut Vec<&'a Value>) {
    for item in items {
        match &item.content {
            Content::Grid { dock } => dumps.push(dock),
            Content::Group { items } => collect_dumps(items, dumps),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn grid(id: &str) -> CanvasItem {
        CanvasItem {
            id: id.into(),
            content: Content::Grid {
                dock: json!({ "root": id }),
            },
            ..CanvasItem::default()
        }
    }

    fn group(id: &str, items: Vec<CanvasItem>) -> CanvasItem {
        CanvasItem {
            id: id.into(),
            content: Content::Group { items },
            ..CanvasItem::default()
        }
    }

    fn nested(levels: usize) -> CanvasItem {
        (0..levels).fold(grid("leaf"), |inner, n| {
            group(&format!("g{n}"), vec![inner])
        })
    }

    #[test]
    fn a_canvas_round_trips() {
        let canvas = CanvasState {
            stage: Stage {
                width: 1280.,
                height: 720.,
                fit: Fit::Cover,
            },
            camera: Camera {
                fov: 50.,
                parallax: 12.,
            },
            items: vec![
                grid("grid"),
                group(
                    "group",
                    vec![CanvasItem {
                        id: "cover".into(),
                        name: "Cover".into(),
                        place: Place {
                            anchor: Anchor::TopRight,
                            position: Position::units([-20., 20., 40.]),
                            size: [Length::Stage(0.5), Length::Units(200.)],
                            rotation: [0., 25., 0.],
                            scale: 1.5,
                            ..Place::default()
                        },
                        locked: true,
                        opacity: 0.8,
                        sway: Sway {
                            position: [0., 0., 30.],
                            rotation: [0., 10., 0.],
                        },
                        action: "play_pause".into(),
                        content: Content::Image {
                            asset: "a1b2".into(),
                            fit: ImageFit::Cover,
                            slice: None,
                            pixelated: false,
                        },
                        ..CanvasItem::default()
                    }],
                ),
                CanvasItem {
                    id: "title".into(),
                    content: Content::Text {
                        text: "%artist% - %title%".into(),
                        font: Some("Inter".into()),
                        size: 32.,
                        color: "#ffffff".into(),
                        align: Align::Left,
                    },
                    ..CanvasItem::default()
                },
                CanvasItem {
                    id: "glow".into(),
                    content: Content::Shader {
                        shader: json!({ "preset": "glow" }),
                    },
                    ..CanvasItem::default()
                },
            ],
            ..CanvasState::default()
        };

        let text = serde_json::to_string(&canvas).unwrap();
        let back: CanvasState = serde_json::from_str(&text).unwrap();

        assert_eq!(back, canvas);
        assert!(text.contains(r#""size":[{"stage":0.5},{"units":200.0}]"#));
        assert!(text.contains(r#""fit":"cover""#));
        assert!(text.contains(r#""anchor":"top_right""#));
    }

    #[test]
    fn a_broken_item_costs_only_itself() {
        let canvas: CanvasState = serde_json::from_value(json!({
            "items": [
                { "id": "a", "content": { "kind": "image", "asset": "v" } },
                { "id": 7, "opacity": "loud" },
                { "id": "b", "content": { "kind": "group", "items": [
                    { "id": "c" },
                    { "id": "d", "visible": "maybe" },
                ] } },
            ]
        }))
        .unwrap();

        let mut ids = Vec::new();
        canvas.walk(&mut |item, _| ids.push(item.id.clone()));

        assert_eq!(ids, ["a", "b", "c"]);
    }

    #[test]
    fn an_unknown_kind_comes_back_byte_for_byte() {
        let raw = r#"{"extra":{"deep":[1,2.5,"x",null]},"kind":"hologram","z":true}"#;
        let item: CanvasItem =
            serde_json::from_str(&format!(r#"{{"id":"h","content":{raw}}}"#)).unwrap();

        assert!(matches!(item.content, Content::Unknown(_)));
        assert_eq!(serde_json::to_string(&item.content).unwrap(), raw);
    }

    #[test]
    fn a_video_or_model_item_is_kept_as_saved_like_any_unknown_kind() {
        for raw in [
            r#"{"asset":"clip","kind":"video"}"#,
            r#"{"asset":"ship","kind":"model"}"#,
        ] {
            let item: CanvasItem =
                serde_json::from_str(&format!(r#"{{"id":"x","content":{raw}}}"#)).unwrap();

            assert!(matches!(item.content, Content::Unknown(_)), "{raw}");
            assert_eq!(item.content.asset(), None);
            assert_eq!(serde_json::to_string(&item.content).unwrap(), raw);
        }
    }

    #[test]
    fn a_known_kind_with_a_bad_body_is_kept_not_dropped() {
        let body = json!({ "kind": "image", "asset": 42 });
        let canvas: CanvasState =
            serde_json::from_value(json!({ "items": [{ "id": "i", "content": body.clone() }] }))
                .unwrap();

        assert_eq!(canvas.items.len(), 1);
        assert_eq!(canvas.items[0].content, Content::Unknown(body.clone()));

        let again = serde_json::to_value(&canvas).unwrap();
        assert_eq!(again["items"][0]["content"], body);
    }

    #[test]
    fn an_old_canvas_reads_fields_it_never_had() {
        let canvas: CanvasState = serde_json::from_value(json!({
            "items": [{ "id": "a", "place": { "position": [10, 0, 0] }, "content": { "kind": "image", "asset": "x" } }]
        }))
        .unwrap();

        assert_eq!(canvas.version, CANVAS_VERSION);
        assert_eq!(canvas.stage, Stage::default());
        assert_eq!(canvas.camera.fov, 35.);

        let item = &canvas.items[0];
        assert_eq!(item.place.position, Position::units([10., 0., 0.]));
        assert_eq!(item.place.size, [Length::Units(480.), Length::Units(320.)]);
        assert_eq!(item.place.anchor, Anchor::Center);
        assert_eq!(item.place.scale, 1.);
        assert!(item.visible && !item.locked);
        assert_eq!(item.opacity, 1.);
        assert_eq!(
            item.content,
            Content::Image {
                asset: "x".into(),
                fit: ImageFit::Contain,
                slice: None,
                pixelated: false,
            }
        );
    }

    #[test]
    fn a_pixelated_image_saves_the_switch_and_a_smooth_one_writes_nothing() {
        let smooth = r#"{"kind":"image","asset":"x","fit":"cover","slice":[1,2,3,4]}"#;
        let content: Content = serde_json::from_str(smooth).unwrap();
        assert!(matches!(
            content,
            Content::Image {
                pixelated: false,
                ..
            }
        ));
        assert_eq!(serde_json::to_string(&content).unwrap(), smooth);

        let hard = r#"{"kind":"image","asset":"x","fit":"contain","pixelated":true}"#;
        let content: Content = serde_json::from_str(hard).unwrap();
        assert!(matches!(
            content,
            Content::Image {
                pixelated: true,
                ..
            }
        ));
        assert_eq!(serde_json::to_string(&content).unwrap(), hard);
    }

    #[test]
    fn a_plain_item_writes_no_sway_and_no_action() {
        let value = serde_json::to_value(grid("g")).unwrap();
        let object = value.as_object().unwrap();

        assert!(!object.contains_key("sway"));
        assert!(!object.contains_key("action"));
        assert!(object.contains_key("place"));
    }

    #[test]
    fn fresh_ids_count_up_and_see_inside_groups() {
        let mut canvas = CanvasState::default();
        assert_eq!(canvas.fresh_id("grid"), "grid");

        canvas
            .items
            .push(group("group", vec![grid("grid"), grid("grid-2")]));
        assert_eq!(canvas.fresh_id("grid"), "grid-3");
        assert_eq!(canvas.fresh_id("group"), "group-2");
        assert_eq!(canvas.fresh_id("image"), "image");
    }

    #[test]
    fn find_reaches_a_grandchild() {
        let mut canvas = CanvasState {
            items: vec![
                grid("top"),
                group("outer", vec![group("inner", vec![grid("deep")])]),
            ],
            ..CanvasState::default()
        };

        assert_eq!(canvas.find("deep").map(|i| i.id.as_str()), Some("deep"));
        assert!(canvas.find("missing").is_none());

        canvas.find_mut("deep").unwrap().name = "Found".into();
        assert_eq!(canvas.find("deep").unwrap().name, "Found");

        let dumps = canvas.grid_dumps();
        assert_eq!(
            dumps,
            [&json!({ "root": "top" }), &json!({ "root": "deep" })]
        );
    }

    #[test]
    fn a_group_past_the_depth_cap_is_kept_as_saved() {
        let saved = serde_json::to_value(CanvasState {
            items: vec![nested(MAX_DEPTH + 1)],
            ..CanvasState::default()
        })
        .unwrap();

        let canvas: CanvasState = serde_json::from_value(saved.clone()).unwrap();

        let mut levels = Vec::new();
        canvas.walk(&mut |item, level| {
            levels.push((level, matches!(item.content, Content::Unknown(_))))
        });

        let expected: Vec<_> = (0..=MAX_DEPTH)
            .map(|level| (level, level == MAX_DEPTH))
            .collect();
        assert_eq!(levels, expected);
        assert_eq!(canvas.cost().depth, MAX_DEPTH);
        assert_eq!(serde_json::to_value(&canvas).unwrap(), saved);

        let fits: CanvasState = serde_json::from_value(
            serde_json::to_value(CanvasState {
                items: vec![nested(MAX_DEPTH)],
                ..CanvasState::default()
            })
            .unwrap(),
        )
        .unwrap();
        assert_eq!(fits.find("leaf").map(|i| i.id.as_str()), Some("leaf"));
    }

    #[test]
    fn cost_counts_every_level() {
        let shader = CanvasItem {
            content: Content::Shader { shader: json!({}) },
            ..CanvasItem::default()
        };

        let canvas = CanvasState {
            items: vec![
                grid("a"),
                shader.clone(),
                group("g", vec![grid("b"), group("h", vec![shader])]),
            ],
            ..CanvasState::default()
        };

        assert_eq!(
            canvas.cost(),
            Cost {
                items: 6,
                grids: 2,
                shaders: 2,
                depth: 2,
                ..Cost::default()
            }
        );
    }

    fn target(id: &str, owner: &str, width: u32, height: u32) -> CanvasItem {
        CanvasItem {
            id: id.into(),
            content: Content::Target {
                owner: owner.into(),
                width,
                height,
                rests: false,
                config: Value::Null,
                aside: BTreeMap::new(),
                sizing: TargetSize::Follow,
                scale: 100,
                fit: ImageFit::Cover,
                prompt: true,
                max_fps: None,
            },
            ..CanvasItem::default()
        }
    }

    #[test]
    fn a_target_round_trips() {
        let mut bars = target("bars", "plugin:bars", 1280, 720);
        if let Content::Target { config, .. } = &mut bars.content {
            *config = json!({ "palette": "ember", "count": 32 });
        }
        let canvas = CanvasState {
            items: vec![bars, target("blank", "", 16, 16)],
            ..CanvasState::default()
        };

        let text = serde_json::to_string(&canvas).unwrap();
        let back: CanvasState = serde_json::from_str(&text).unwrap();

        assert_eq!(back, canvas);
        assert!(text.contains(r#""kind":"target""#));

        let bare: CanvasItem = serde_json::from_value(json!({
            "id": "t",
            "content": { "kind": "target", "owner": "", "width": 64, "height": 32 },
        }))
        .unwrap();
        assert_eq!(bare.content, target("t", "", 64, 32).content);
        assert_eq!(bare.assets().count(), 0);

        assert!(!text.contains("rests"), "{text}");
        let mut calm = target("calm", "plugin:bars", 64, 32);
        if let Content::Target { rests, .. } = &mut calm.content {
            *rests = true;
        }
        let written = serde_json::to_value(&calm).unwrap();
        assert_eq!(written["content"]["rests"], json!(true));
        assert_eq!(serde_json::from_value::<CanvasItem>(written).unwrap(), calm);

        assert!(!text.contains("prompt"), "{text}");
        let mut blank = target("blank", "", 64, 32);
        if let Content::Target { prompt, .. } = &mut blank.content {
            *prompt = false;
        }
        let written = serde_json::to_value(&blank).unwrap();
        assert_eq!(written["content"]["prompt"], json!(false));
        assert_eq!(
            serde_json::from_value::<CanvasItem>(written).unwrap(),
            blank
        );
    }

    #[test]
    fn a_target_always_writes_its_sizing_and_fit() {
        let mut fixed = target("t", "plugin:bars", 1920, 1080);
        let written = serde_json::to_value(&fixed).unwrap();
        assert_eq!(written["content"]["sizing"], json!("follow"));
        assert_eq!(written["content"]["fit"], json!("cover"));

        if let Content::Target {
            sizing, scale, fit, ..
        } = &mut fixed.content
        {
            (*sizing, *scale, *fit) = (TargetSize::Fixed, 150, ImageFit::Stretch);
        }
        let written = serde_json::to_value(&fixed).unwrap();
        assert_eq!(written["content"]["sizing"], json!("fixed"));
        assert_eq!(written["content"]["scale"], json!(150));
        assert_eq!(written["content"]["fit"], json!("stretch"));
        assert_eq!(
            serde_json::from_value::<CanvasItem>(written).unwrap(),
            fixed
        );
    }

    #[test]
    fn a_target_counts_its_pixels() {
        let canvas = CanvasState {
            items: vec![
                target("a", "plugin:bars", 1920, 1080),
                group("g", vec![target("b", "plugin:bars", 1280, 720)]),
            ],
            ..CanvasState::default()
        };

        let cost = canvas.cost();
        assert_eq!(cost.targets, 2);
        assert_eq!(cost.target_pixels, 1920 * 1080 + 1280 * 720);

        let huge = CanvasState {
            items: vec![
                target("x", "plugin:bars", u32::MAX, u32::MAX),
                target("y", "plugin:bars", u32::MAX, u32::MAX),
            ],
            ..CanvasState::default()
        };
        assert_eq!(huge.cost().target_pixels, u64::MAX);
    }

    #[test]
    fn a_target_names_its_renderer_as_owner() {
        let value = serde_json::to_value(target("t", "plugin:bars", 640, 360)).unwrap();

        assert_eq!(value["content"]["owner"], "plugin:bars");
        assert!(value["content"].get("renderer").is_none());

        let body = json!({ "kind": "target", "owner": "plugin:bars" });
        let item: CanvasItem =
            serde_json::from_value(json!({ "id": "t", "content": body.clone() })).unwrap();
        assert_eq!(item.content, Content::Unknown(body));
    }

    #[test]
    fn an_item_with_no_cases_saves_as_before() {
        let value = serde_json::to_value(grid("g")).unwrap();
        let object = value.as_object().unwrap();

        assert!(!object.contains_key("state"));
        assert!(!object.contains_key("cases"));

        let old: CanvasItem = serde_json::from_value(json!({ "id": "o" })).unwrap();
        assert!(old.state.is_empty() && old.cases.is_empty());
    }

    #[test]
    fn a_broken_case_costs_only_itself() {
        let item: CanvasItem = serde_json::from_value(json!({
            "id": "play",
            "state": "player.playback",
            "cases": [
                { "when": "playing", "asset": "pause" },
                { "when": 7 },
                { "when": "paused", "visible": false, "opacity": 0.5 },
                "loud",
            ],
            "content": { "kind": "image", "asset": "play" },
        }))
        .unwrap();

        assert_eq!(item.id, "play");
        assert_eq!(item.cases.len(), 2);
        assert_eq!(item.cases[0].when, "playing");
        assert!(item.cases[0].visible, "a missing field takes its default");
        assert_eq!(item.cases[0].opacity, 1.);
        assert!(!item.cases[1].visible);

        let item: CanvasItem =
            serde_json::from_value(json!({ "id": "x", "state": "player.mute", "cases": "no" }))
                .unwrap();
        assert_eq!(item.state, "player.mute");
        assert!(item.cases.is_empty());
    }

    #[test]
    fn unknown_ids_in_a_state_and_its_cases_survive_a_save() {
        let saved = json!({
            "id": "x",
            "state": "player.from_a_newer_build",
            "cases": [{ "when": "sideways", "visible": false, "opacity": 1.0 }],
            "content": { "kind": "image", "asset": "a" },
        });
        let item: CanvasItem = serde_json::from_value(saved.clone()).unwrap();
        let again = serde_json::to_value(&item).unwrap();

        assert_eq!(again["state"], saved["state"]);
        assert_eq!(again["cases"], saved["cases"]);
    }

    #[test]
    fn every_asset_an_item_names_includes_its_cases() {
        let mut item = CanvasItem {
            content: Content::Image {
                asset: "play".into(),
                fit: ImageFit::Contain,
                slice: None,
                pixelated: false,
            },
            cases: vec![
                Case {
                    when: "playing".into(),
                    asset: "pause".into(),
                    ..Case::default()
                },
                Case {
                    when: "paused".into(),
                    ..Case::default()
                },
            ],
            ..CanvasItem::default()
        };
        assert_eq!(item.assets().collect::<Vec<_>>(), ["play", "pause"]);

        item.assets_mut(&mut |asset| asset.push_str("-2"));
        assert_eq!(item.assets().collect::<Vec<_>>(), ["play-2", "pause-2"]);
        assert!(item.cases[1].asset.is_empty(), "an empty case stays empty");

        let text = CanvasItem {
            content: Content::Text {
                text: "%title%".into(),
                font: None,
                size: 12.,
                color: "text".into(),
                align: Align::Center,
            },
            cases: vec![Case {
                when: "on".into(),
                asset: "stray".into(),
                ..Case::default()
            }],
            ..CanvasItem::default()
        };
        assert_eq!(text.assets().collect::<Vec<_>>(), ["stray"]);
    }

    #[test]
    fn a_hover_and_pressed_look_round_trip_and_a_plain_item_writes_neither() {
        let item: CanvasItem = serde_json::from_value(json!({
            "id": "play",
            "action": "play_pause",
            "hover": { "opacity": 0.8, "asset": "play-lit" },
            "pressed": { "asset": "play-down" },
            "content": { "kind": "image", "asset": "play" },
        }))
        .unwrap();

        let hover = item.hover.as_ref().expect("a hover look");
        assert_eq!(hover.opacity, 0.8);
        assert_eq!(item.pressed.as_ref().map(|look| look.opacity), Some(1.));
        assert_eq!(
            serde_json::from_value::<CanvasItem>(serde_json::to_value(&item).unwrap()).unwrap(),
            item
        );

        let plain = serde_json::to_value(grid("g")).unwrap();
        assert!(plain.get("hover").is_none() && plain.get("pressed").is_none());

        let odd: CanvasItem = serde_json::from_value(json!({
            "id": "x",
            "hover": "glow",
            "pressed": { "opacity": "half" },
        }))
        .unwrap();
        assert_eq!(odd.id, "x");
        assert!(odd.hover.is_none() && odd.pressed.is_none());
    }

    #[test]
    fn every_asset_an_item_names_includes_its_looks() {
        let mut item = CanvasItem {
            content: Content::Image {
                asset: "play".into(),
                fit: ImageFit::Contain,
                slice: None,
                pixelated: false,
            },
            hover: Some(Look {
                asset: "lit".into(),
                ..Look::default()
            }),
            pressed: Some(Look {
                opacity: 0.5,
                ..Look::default()
            }),
            ..CanvasItem::default()
        };
        assert_eq!(item.assets().collect::<Vec<_>>(), ["play", "lit"]);

        item.assets_mut(&mut |asset| asset.push_str("-2"));
        assert_eq!(item.assets().collect::<Vec<_>>(), ["play-2", "lit-2"]);
        assert!(item.pressed.as_ref().unwrap().asset.is_empty());
        assert!(!item.pressed.as_ref().unwrap().is_plain());
        assert!(Look::default().is_plain());
    }

    #[test]
    fn hit_and_ease_round_trip_and_a_plain_item_writes_neither() {
        let plain = serde_json::to_value(grid("g")).unwrap();
        assert!(plain.get("hit").is_none() && plain.get("ease").is_none());

        for (saved, hit) in [
            (json!(false), Hit::Off),
            (json!("picture"), Hit::Picture),
            (json!(true), Hit::Box),
        ] {
            let item: CanvasItem =
                serde_json::from_value(json!({ "id": "x", "hit": saved.clone(), "ease": 0 }))
                    .unwrap();
            assert_eq!(item.hit, hit);
            assert_eq!(item.ease, Some(0));

            let again = serde_json::to_value(&item).unwrap();
            let written = if hit.is_box() { None } else { Some(&saved) };
            assert_eq!(again.get("hit"), written);
            assert_eq!(again["ease"], json!(0));
        }

        let odd: CanvasItem =
            serde_json::from_value(json!({ "id": "x", "hit": "alpha", "opacity": 0.5 })).unwrap();
        assert_eq!((odd.hit, odd.opacity), (Hit::Box, 0.5));
    }

    #[test]
    fn a_cases_looks_round_trip_and_name_their_assets() {
        let saved = json!({
            "id": "play-body",
            "state": "player.playback",
            "cases": [{
                "when": "playing", "visible": true, "opacity": 1.0, "asset": "gel_green",
                "hover": { "opacity": 1.0, "asset": "gel_green_lit" },
                "pressed": { "opacity": 0.5 },
            }],
            "content": { "kind": "image", "asset": "gel", "fit": "contain" },
        });
        let mut item: CanvasItem = serde_json::from_value(saved.clone()).unwrap();
        assert!(!item.cases[0].is_plain());
        assert_eq!(
            serde_json::to_value(&item).unwrap()["cases"],
            saved["cases"]
        );
        assert_eq!(
            item.assets().collect::<Vec<_>>(),
            ["gel", "gel_green", "gel_green_lit"]
        );

        item.assets_mut(&mut |asset| asset.push_str("-2"));
        let hover = item.cases[0].hover.as_ref().unwrap();
        assert_eq!(hover.asset, "gel_green_lit-2");

        let odd: CanvasItem = serde_json::from_value(json!({
            "id": "x",
            "cases": [{ "when": "on", "asset": "a", "hover": 7 }],
        }))
        .unwrap();
        assert_eq!(odd.cases[0].asset, "a");
        assert!(odd.cases[0].hover.is_none());
    }

    #[test]
    fn a_visibility_round_trips_and_an_item_without_one_writes_nothing() {
        let plain = r#"{"id":"a","content":{"kind":"image","asset":"x"}}"#;
        let item: CanvasItem = serde_json::from_str(plain).unwrap();
        assert_eq!(item.visibility, None);
        assert!(!serde_json::to_string(&item).unwrap().contains("visibility"));

        let short = json!({ "show": "hovered" });
        let read = |raw: &Value| -> CanvasItem {
            serde_json::from_value(json!({ "id": "a", "visibility": raw })).unwrap()
        };
        assert_eq!(read(&short).visibility, Some(Visibility::default()));
        assert_eq!(
            serde_json::to_value(read(&short)).unwrap()["visibility"],
            short,
            "only what was chosen is written"
        );

        let full = json!({
            "show": "moving", "area": "canvas", "hidden": 0.5,
            "fade_in": 0, "fade_out": 900, "hide_after": 1200, "effect": "slide",
        });
        assert_eq!(
            serde_json::to_value(read(&full)).unwrap()["visibility"],
            full
        );
    }

    #[test]
    fn a_visibility_that_doesnt_parse_leaves_the_item_shown() {
        for raw in [json!({ "show": "at_dusk" }), json!(7), json!(null)] {
            let item: CanvasItem =
                serde_json::from_value(json!({ "id": "a", "opacity": 0.5, "visibility": raw }))
                    .unwrap();
            assert_eq!((item.visibility, item.opacity), (None, 0.5), "{raw}");
        }

        let odd = Visibility {
            hidden: f32::NAN,
            ..Visibility::default()
        };
        assert_eq!(odd.floor(), 0.);
    }

    #[test]
    fn an_item_saved_before_hit_ease_and_case_looks_writes_back_the_same() {
        let saved = r#"{"id":"b","name":"","place":{"anchor":"center","position":[0.0,0.0,0.0],"size":[{"units":480.0},{"units":320.0}],"rotation":[0.0,0.0,0.0],"scale":1.0},"visible":true,"locked":false,"opacity":1.0,"action":"next_track","state":"app.theme","cases":[{"when":"dark","visible":true,"opacity":1.0,"asset":"night"}],"hover":{"opacity":0.8},"content":{"kind":"image","asset":"day","fit":"contain"}}"#;
        let item: CanvasItem = serde_json::from_str(saved).unwrap();

        assert_eq!(serde_json::to_string(&item).unwrap(), saved);
    }

    fn four_ways() -> Value {
        json!({
            "id": "play",
            "state": "player.playback",
            "also": ["app.theme"],
            "cases": [
                { "when": "playing", "visible": true, "opacity": 1.0, "asset": "pause",
                  "hover": { "opacity": 1.0, "asset": "pause-lit" } },
                { "when": "", "also": { "app.theme": "light" }, "visible": true, "opacity": 1.0,
                  "asset": "play-light", "pressed": { "opacity": 1.0, "asset": "play-light-down" } },
                { "when": "playing", "also": { "app.theme": "light" }, "visible": true,
                  "opacity": 1.0, "asset": "pause-light" },
            ],
            "content": { "kind": "image", "asset": "play", "fit": "contain" },
        })
    }

    #[test]
    fn an_item_following_two_states_round_trips_and_names_every_asset() {
        let saved = four_ways();
        let mut item: CanvasItem = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(
            item.states().collect::<Vec<_>>(),
            ["player.playback", "app.theme"]
        );
        assert_eq!(
            item.cases[2].names(&item.state).collect::<Vec<_>>(),
            [("player.playback", "playing"), ("app.theme", "light")]
        );

        let again = serde_json::to_value(&item).unwrap();
        assert_eq!(again["also"], saved["also"]);
        assert_eq!(again["cases"], saved["cases"]);

        let every = [
            "play",
            "pause",
            "play-light",
            "pause-light",
            "pause-lit",
            "play-light-down",
        ];
        assert_eq!(item.assets().collect::<Vec<_>>(), every);

        item.assets_mut(&mut |asset| asset.push_str("-2"));
        assert!(item.assets().all(|asset| asset.ends_with("-2")));
        assert_eq!(item.assets().count(), every.len());
    }

    #[test]
    fn other_states_that_dont_parse_cost_only_themselves() {
        let item: CanvasItem = serde_json::from_value(json!({
            "id": "x",
            "state": "player.mute",
            "also": 7,
            "cases": [
                { "when": "muted", "asset": "a" },
                { "when": "muted", "also": "light", "asset": "b" },
            ],
        }))
        .unwrap();

        assert_eq!(item.states().collect::<Vec<_>>(), ["player.mute"]);
        assert_eq!(item.cases.len(), 1, "a case never loses a value it named");
        assert_eq!(item.cases[0].asset, "a");
    }

    #[test]
    fn each_state_is_followed_once() {
        let item: CanvasItem = serde_json::from_value(json!({
            "state": "app.theme",
            "also": ["player.mute", "app.theme", "", "player.mute"],
        }))
        .unwrap();

        assert_eq!(
            item.states().collect::<Vec<_>>(),
            ["app.theme", "player.mute"]
        );
    }

    #[test]
    fn a_plain_case_changes_nothing() {
        let plain = Case {
            when: "on".into(),
            ..Case::default()
        };
        assert!(plain.is_plain());

        for changed in [
            Case {
                visible: false,
                ..plain.clone()
            },
            Case {
                opacity: 0.5,
                ..plain.clone()
            },
            Case {
                asset: "a".into(),
                ..plain.clone()
            },
            Case {
                color: "accent".into(),
                ..plain.clone()
            },
        ] {
            assert!(!changed.is_plain(), "{changed:?}");
        }
    }

    #[test]
    fn asset_names_only_what_holds_one() {
        let image = Content::Image {
            asset: "a".into(),
            fit: ImageFit::Stretch,
            slice: None,
            pixelated: false,
        };

        assert_eq!(image.asset(), Some("a"));
        assert_eq!(
            Content::Image {
                asset: String::new(),
                fit: ImageFit::Contain,
                slice: None,
                pixelated: false,
            }
            .asset(),
            None
        );
        assert_eq!(Content::Shader { shader: json!({}) }.asset(), None);
    }

    #[test]
    fn a_case_without_a_place_or_stack_writes_back_as_it_was_read() {
        let saved = json!({
            "when": "dark",
            "visible": false,
            "opacity": 0.5,
            "asset": "night",
            "hover": { "opacity": 0.8 },
        });

        let case: Case = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!((case.place, case.stack), (None, None));
        assert!(!case.moves());

        let again = serde_json::to_value(&case).unwrap();
        assert_eq!(again["when"], saved["when"]);
        assert!(again.get("place").is_none() && again.get("stack").is_none());
        assert_eq!(serde_json::from_value::<Case>(again).unwrap(), case);
    }

    #[test]
    fn a_case_place_and_stack_round_trip_and_junk_costs_only_itself() {
        let case: Case = serde_json::from_value(json!({
            "when": "tall",
            "place": { "anchor": "top", "size": [{ "stage": 1.0 }, { "stage": 0.5 }] },
            "stack": { "axis": "x", "gap": 24 },
        }))
        .unwrap();

        let place = case.place.expect("a place");
        assert_eq!(place.anchor, Some(Anchor::Top));
        assert_eq!(place.size, Some([Length::Stage(1.), Length::Stage(0.5)]));
        assert_eq!(place.position, None);
        assert_eq!(case.stack.map(|stack| stack.gap), Some(24.));
        assert!(case.moves() && !case.is_plain());

        let saved = serde_json::to_value(&case).unwrap();
        assert_eq!(
            saved["place"],
            json!({ "anchor": "top", "size": [{ "stage": 1.0 }, { "stage": 0.5 }] })
        );
        assert_eq!(serde_json::from_value::<Case>(saved).unwrap(), case);

        let odd: Case = serde_json::from_value(json!({
            "when": "tall",
            "opacity": 0.5,
            "place": { "anchor": "sideways" },
            "stack": { "axis": "z" },
        }))
        .unwrap();
        assert_eq!((odd.place, odd.stack, odd.opacity), (None, None, 0.5));
    }

    #[test]
    fn a_place_override_lays_only_its_fields_over_the_items() {
        let own = Place {
            anchor: Anchor::Left,
            size: [Length::Stage(0.3), Length::Stage(1.)],
            aspect: Some(1.),
            ..Place::default()
        };
        let over = PlaceOverride {
            anchor: Some(Anchor::Top),
            size: Some([Length::Stage(1.), Length::Stage(0.35)]),
            ..PlaceOverride::default()
        };

        let placed = over.over(own);
        assert_eq!(placed.anchor, Anchor::Top);
        assert_eq!(placed.size, [Length::Stage(1.), Length::Stage(0.35)]);
        assert_eq!((placed.aspect, placed.scale), (Some(1.), 1.));
        assert_eq!(PlaceOverride::default().over(own), own);

        let mut taken = over;
        let mut moved = placed;
        moved.position = Position::units([0., 40., 0.]);
        moved.aspect = None;
        taken.take(&placed, &moved);
        assert_eq!(taken.anchor, Some(Anchor::Top));
        assert_eq!(taken.position, Some(Position::units([0., 40., 0.])));
        assert_eq!(taken.rotation, None);

        assert_eq!(taken.aspect, Some(0.));
        assert_eq!(taken.over(own).aspect(), None);
        assert_eq!(taken.pivot, None);

        let mut pinned = placed;
        pinned.pivot = [1., 0.];
        taken.take(&placed, &pinned);
        assert_eq!(taken.pivot, Some([1., 0.]));
        assert_eq!(taken.over(own).pivot(), [1., 0.]);
    }
}
