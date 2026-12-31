//! One declaration per setting: the file field it lives in, its running copy, its settings row
//! and its socket name. The startup seed, a workspace switch, the settings row and
//! `settings.set` all read from here.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

use gpui::App;
use rox_design::palette::{ArtTint, HighContrast, WindowBackground};
use serde::Serialize;
use serde_json::{Value, json};

use super::{
    AppearanceBundle, ChromeSide, ChromeStyle, GroupingAdd, LibraryCount, RatingStyle,
    ReduceMotion, SearchTrack, SearchWhole, Settings, ShowIn, Theme, ToastPlace, UiScale,
};

/// The part of the settings a declared field lives in: the settings file, or the look a workspace
/// carries.
pub trait Shard: 'static {
    fn of(settings: &Settings) -> &Self;
    fn of_mut(settings: &mut Settings) -> &mut Self;
}

impl Shard for Settings {
    fn of(settings: &Settings) -> &Self {
        settings
    }

    fn of_mut(settings: &mut Settings) -> &mut Self {
        settings
    }
}

impl Shard for AppearanceBundle {
    fn of(settings: &Settings) -> &Self {
        &settings.look.bundle.appearance
    }

    fn of_mut(settings: &mut Settings) -> &mut Self {
        &mut settings.look.bundle.appearance
    }
}

/// A value a declaration can hold: how its own running copy is kept and how the socket carries
/// it.
pub trait Held: Copy + PartialEq + Serialize + Send + Sync + 'static {
    type Cell: Sync;
    /// What a declaration adds about its values: a number's bounds, nothing for the rest.
    type Shape: Sync;

    fn load(cell: &Self::Cell) -> Self;
    fn store(cell: &Self::Cell, value: Self);
    fn kind(shape: &Self::Shape) -> Kind;
    fn val(self) -> Val;
    fn from_val(value: &Val) -> Self;
    /// What an unlent copy reads as: false, zero, the first choice.
    fn first() -> Self;

    /// Inside the shape's bounds, or `stock` when there's no reading the value at all. Only a
    /// number has bounds.
    fn bound(self, _shape: &Self::Shape, _stock: Self) -> Self {
        self
    }
}

impl Held for bool {
    type Cell = AtomicBool;
    type Shape = ();

    fn load(cell: &AtomicBool) -> bool {
        cell.load(Ordering::Relaxed)
    }

    fn store(cell: &AtomicBool, on: bool) {
        cell.store(on, Ordering::Relaxed);
    }

    fn kind(_: &()) -> Kind {
        Kind::Bool
    }

    fn val(self) -> Val {
        Val::Bool(self)
    }

    fn from_val(value: &Val) -> bool {
        value.on()
    }

    fn first() -> bool {
        false
    }
}

/// What the socket accepts, and where a load brings the file's value back to.
pub struct Bounds {
    pub min: f32,
    pub max: f32,
}

impl Held for f32 {
    type Cell = AtomicU32;
    type Shape = Bounds;

    fn load(cell: &AtomicU32) -> f32 {
        f32::from_bits(cell.load(Ordering::Relaxed))
    }

    fn store(cell: &AtomicU32, value: f32) {
        cell.store(value.to_bits(), Ordering::Relaxed);
    }

    fn kind(bounds: &Bounds) -> Kind {
        Kind::Number {
            min: bounds.min as f64,
            max: bounds.max as f64,
        }
    }

    fn val(self) -> Val {
        Val::Number(self as f64)
    }

    fn from_val(value: &Val) -> f32 {
        value.number() as f32
    }

    fn first() -> f32 {
        0.0
    }

    fn bound(self, bounds: &Bounds, stock: f32) -> f32 {
        if self.is_finite() {
            self.clamp(bounds.min, bounds.max)
        } else {
            stock
        }
    }
}

/// A whole number, such as a rate in frames a second. It rides the socket as a number.
impl Held for u32 {
    type Cell = AtomicU32;
    type Shape = Bounds;

    fn load(cell: &AtomicU32) -> u32 {
        cell.load(Ordering::Relaxed)
    }

    fn store(cell: &AtomicU32, value: u32) {
        cell.store(value, Ordering::Relaxed);
    }

    fn kind(bounds: &Bounds) -> Kind {
        Kind::Number {
            min: bounds.min as f64,
            max: bounds.max as f64,
        }
    }

    fn val(self) -> Val {
        Val::Number(self as f64)
    }

    fn from_val(value: &Val) -> u32 {
        value.number().round().max(0.0) as u32
    }

    fn first() -> u32 {
        0
    }

    fn bound(self, bounds: &Bounds, _stock: u32) -> u32 {
        self.clamp(bounds.min as u32, bounds.max as u32)
    }
}

/// An enum offered as a choice: each variant beside the name the socket uses, in the order it
/// lists them. Its own running copy is the variant's index.
pub trait Pick: Copy + PartialEq + Serialize + Send + Sync + 'static {
    const NAMES: &'static [(Self, &'static str)];

    fn names() -> Vec<&'static str> {
        Self::NAMES.iter().map(|(_, name)| *name).collect()
    }
}

impl<T: Pick> Held for T {
    type Cell = AtomicU8;
    type Shape = ();

    fn load(cell: &AtomicU8) -> T {
        let at = cell.load(Ordering::Relaxed) as usize;
        T::NAMES.get(at).unwrap_or(&T::NAMES[0]).0
    }

    fn store(cell: &AtomicU8, value: T) {
        let at = T::NAMES.iter().position(|(v, _)| *v == value).unwrap_or(0);
        cell.store(at as u8, Ordering::Relaxed);
    }

    fn kind(_: &()) -> Kind {
        Kind::Choice(T::names)
    }

    fn val(self) -> Val {
        let name = T::NAMES
            .iter()
            .find(|(v, _)| *v == self)
            .map_or("", |(_, name)| name);
        Val::Choice(name)
    }

    fn from_val(value: &Val) -> T {
        let given = value.choice();
        T::NAMES
            .iter()
            .find(|(_, name)| *name == given)
            .unwrap_or(&T::NAMES[0])
            .0
    }

    fn first() -> T {
        T::NAMES[0].0
    }
}

impl Pick for RatingStyle {
    const NAMES: &'static [(Self, &'static str)] = &[
        (RatingStyle::Stars, "stars"),
        (RatingStyle::HalfStars, "halfstars"),
        (RatingStyle::Numeric, "numeric"),
    ];
}

impl Pick for Theme {
    const NAMES: &'static [(Self, &'static str)] = &[
        (Theme::Dark, "dark"),
        (Theme::Light, "light"),
        (Theme::System, "system"),
    ];
}

impl Pick for ReduceMotion {
    const NAMES: &'static [(Self, &'static str)] = &[
        (ReduceMotion::System, "system"),
        (ReduceMotion::On, "on"),
        (ReduceMotion::Off, "off"),
    ];
}

impl Pick for HighContrast {
    const NAMES: &'static [(Self, &'static str)] = &[
        (HighContrast::Off, "off"),
        (HighContrast::Controls, "controls"),
        (HighContrast::Colors, "colors"),
        (HighContrast::Both, "both"),
    ];
}

impl Pick for LibraryCount {
    const NAMES: &'static [(Self, &'static str)] = &[
        (LibraryCount::Tracks, "tracks"),
        (LibraryCount::Albums, "albums"),
    ];
}

impl Pick for ShowIn {
    const NAMES: &'static [(Self, &'static str)] =
        &[(ShowIn::Adaptive, "adaptive"), (ShowIn::Search, "search")];
}

impl Pick for SearchWhole {
    const NAMES: &'static [(Self, &'static str)] =
        &[(SearchWhole::Play, "play"), (SearchWhole::Show, "show")];
}

impl Pick for SearchTrack {
    const NAMES: &'static [(Self, &'static str)] = &[
        (SearchTrack::Play, "play"),
        (SearchTrack::Next, "next"),
        (SearchTrack::Queue, "queue"),
    ];
}

impl Pick for GroupingAdd {
    const NAMES: &'static [(Self, &'static str)] = &[
        (GroupingAdd::Ask, "ask"),
        (GroupingAdd::Whole, "whole"),
        (GroupingAdd::Onward, "onward"),
        (GroupingAdd::Picked, "picked"),
    ];
}

impl Pick for ChromeStyle {
    const NAMES: &'static [(Self, &'static str)] = &[
        (ChromeStyle::Icons, "icons"),
        (ChromeStyle::Traffic, "traffic"),
    ];
}

impl Pick for ArtTint {
    const NAMES: &'static [(Self, &'static str)] = &[
        (ArtTint::Palette, "palette"),
        (ArtTint::Surfaces, "surfaces"),
    ];
}

impl Pick for WindowBackground {
    const NAMES: &'static [(Self, &'static str)] = &[
        (WindowBackground::Solid, "solid"),
        (WindowBackground::Clear, "clear"),
        (WindowBackground::Frosted, "frosted"),
    ];
}

impl Pick for ToastPlace {
    const NAMES: &'static [(Self, &'static str)] = &[
        (ToastPlace::TopLeft, "top_left"),
        (ToastPlace::TopCenter, "top_center"),
        (ToastPlace::TopRight, "top_right"),
        (ToastPlace::BottomLeft, "bottom_left"),
        (ToastPlace::BottomCenter, "bottom_center"),
        (ToastPlace::BottomRight, "bottom_right"),
    ];
}

impl Pick for UiScale {
    const NAMES: &'static [(Self, &'static str)] = &[
        (UiScale::Half, "50%"),
        (UiScale::Full, "100%"),
        (UiScale::OneAndHalf, "150%"),
        (UiScale::Double, "200%"),
    ];
}

/// None goes by the workspace.
impl Pick for Option<UiScale> {
    const NAMES: &'static [(Self, &'static str)] = &[
        (None, "workspace"),
        (Some(UiScale::Half), "50%"),
        (Some(UiScale::Full), "100%"),
        (Some(UiScale::OneAndHalf), "150%"),
        (Some(UiScale::Double), "200%"),
    ];
}

impl Pick for ChromeSide {
    const NAMES: &'static [(Self, &'static str)] =
        &[(ChromeSide::Left, "left"), (ChromeSide::Right, "right")];
}

/// The copy every read goes to, so a render never loads settings.
pub enum Live<V: Held> {
    Own(V::Cell),
    /// Held by a crate this one depends on.
    Elsewhere {
        load: fn() -> V,
        store: fn(V, &mut App),
    },
    /// Held by a crate this one can't depend on. The app lends its load and store before the
    /// seed; until then a store goes nowhere and a read gives `Held::first`.
    Lent(OnceLock<Lend<V>>),
}

/// A load and a store lent by the app.
type Lend<V> = (fn() -> V, fn(V));

pub struct Declared<S: Shard, V: Held> {
    /// The field's name in its file, and the socket's name for it. A dot steps into a group.
    pub name: &'static str,
    /// The row's translation key; its description and search words hang off it.
    pub label: &'static str,
    pub search: &'static [&'static str],
    pub shape: V::Shape,
    pub get: fn(&S) -> V,
    pub put: fn(&mut S, V),
    pub live: Live<V>,
    /// What a change does here past the store, in order.
    pub after: fn(&mut App),
    /// Opt-in: the socket reaches only what's marked.
    pub socket: bool,
    /// What a change does in the app, which this crate can't name. The app registers it at
    /// startup; the seed never runs it.
    pub app: OnceLock<fn(&mut App)>,
}

pub type Toggle<S> = Declared<S, bool>;
pub type Range<S> = Declared<S, f32>;
pub type Count<S> = Declared<S, u32>;
pub type Choice<S, T> = Declared<S, T>;

// A read before anything wrote the running copy gets the stock value. The library's job starts
// before the window, so debug builds warn about such a read until the app has seeded.
static SEEDED: AtomicBool = AtomicBool::new(false);
static WRITTEN: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());

fn written(name: &'static str) {
    if cfg!(debug_assertions) && !SEEDED.load(Ordering::Relaxed) {
        WRITTEN
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(name);
    }
}

#[cfg(debug_assertions)]
fn read_early(name: &str) -> bool {
    !SEEDED.load(Ordering::Relaxed)
        && !WRITTEN
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(name)
}

/// Every list has its running copies now, so the early-read check stands down.
fn seeded() {
    SEEDED.store(true, Ordering::Relaxed);
}

impl<S: Shard, V: Held> Declared<S, V> {
    pub fn now(&self) -> V {
        #[cfg(debug_assertions)]
        if read_early(self.name) {
            log::warn!("settings: {} read before its seed", self.name);
        }

        match &self.live {
            Live::Own(cell) => V::load(cell),
            Live::Elsewhere { load, .. } => load(),
            Live::Lent(lent) => match lent.get() {
                Some((load, _)) => load(),
                None => V::first(),
            },
        }
    }

    fn store(&self, value: V, cx: &mut App) {
        written(self.name);
        match &self.live {
            Live::Own(cell) => V::store(cell, value),
            Live::Elsewhere { store, .. } => store(value, cx),
            Live::Lent(lent) => {
                if let Some((_, store)) = lent.get() {
                    store(value);
                }
            }
        }
    }

    /// The running copy and what follows it here, without touching the file.
    pub fn apply(&self, value: V, cx: &mut App) {
        self.store(value, cx);
        (self.after)(cx);
    }

    /// A change from a row, a menu or the socket: running copy, file, then the app.
    pub fn set(&'static self, value: V, cx: &mut App) {
        self.apply(value, cx);

        let put = self.put;
        Settings::update(move |s| put(S::of_mut(s), value));

        if let Some(app) = self.app.get() {
            app(cx);
        }
    }

    pub fn read(&self, settings: &Settings) -> V {
        (self.get)(S::of(settings))
    }

    pub fn write(&self, settings: &mut Settings, value: V) {
        (self.put)(S::of_mut(settings), value);
    }

    /// The running copy alone, for a job that starts before the app exists. The seed still runs
    /// later and does the rest.
    pub fn prime(&self, value: V) {
        written(self.name);
        match &self.live {
            Live::Own(cell) => V::store(cell, value),
            Live::Lent(lent) => {
                if let Some((_, store)) = lent.get() {
                    store(value);
                }
            }
            Live::Elsewhere { .. } => {
                log::warn!("settings: {} has no running copy to prime", self.name);
            }
        }
    }

    pub fn lend(&self, load: fn() -> V, store: fn(V)) {
        let Live::Lent(lent) = &self.live else {
            log::warn!("settings: {} keeps its own running copy", self.name);
            return;
        };

        if lent.set((load, store)).is_err() {
            log::warn!("settings: {} is already lent", self.name);
        }
    }

    pub fn on_change(&self, hook: fn(&mut App)) {
        if self.app.set(hook).is_err() {
            log::warn!("settings: {} already has its app hook", self.name);
        }
    }
}

/// A setting's value as the socket carries it.
#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Bool(bool),
    Choice(&'static str),
    Number(f64),
}

impl Val {
    pub fn json(&self) -> Value {
        match self {
            Val::Bool(on) => json!(on),
            Val::Choice(name) => json!(name),
            Val::Number(n) => json!(n),
        }
    }

    pub fn on(&self) -> bool {
        matches!(self, Val::Bool(true))
    }

    pub fn choice(&self) -> &'static str {
        match self {
            Val::Choice(name) => name,
            _ => "",
        }
    }

    pub fn number(&self) -> f64 {
        match self {
            Val::Number(n) => *n,
            _ => 0.0,
        }
    }
}

#[derive(Clone, Copy)]
pub enum Kind {
    Bool,
    Choice(fn() -> Vec<&'static str>),
    Number { min: f64, max: f64 },
}

impl Kind {
    pub fn parse(&self, value: &Value) -> Result<Val, String> {
        match self {
            Kind::Bool => value
                .as_bool()
                .map(Val::Bool)
                .ok_or_else(|| "takes true or false".to_string()),

            Kind::Choice(names) => {
                let names = names();
                value
                    .as_str()
                    .and_then(|given| names.iter().find(|name| **name == given))
                    .map(|name| Val::Choice(name))
                    .ok_or_else(|| format!("takes one of {}", names.join(", ")))
            }

            Kind::Number { min, max } => value
                .as_f64()
                .filter(|n| n.is_finite() && (*min..=*max).contains(n))
                .map(Val::Number)
                .ok_or_else(|| format!("takes a number from {min} to {max}")),
        }
    }

    pub fn describe(&self) -> Value {
        match self {
            Kind::Bool => json!({ "type": "bool" }),
            Kind::Choice(names) => json!({ "type": "choice", "values": names() }),
            Kind::Number { min, max } => json!({ "type": "number", "min": min, "max": max }),
        }
    }
}

/// What the socket sees of a setting, declared here or kept by hand in the app.
pub trait Reach: Sync {
    fn name(&self) -> &'static str;
    fn kind(&self) -> Kind;
    fn read(&self, settings: &Settings) -> Val;
    fn write(&self, settings: &mut Settings, value: &Val);
    fn set(&'static self, value: Val, cx: &mut App);

    /// What the socket reports: the value the app runs on where it keeps one, the file's
    /// otherwise.
    fn answer(&self, saved: &Settings) -> Val {
        self.read(saved)
    }

    fn socket(&self) -> bool {
        true
    }
}

impl<S: Shard, V: Held> Reach for Declared<S, V> {
    fn name(&self) -> &'static str {
        self.name
    }

    fn kind(&self) -> Kind {
        V::kind(&self.shape)
    }

    fn read(&self, settings: &Settings) -> Val {
        Declared::read(self, settings).val()
    }

    fn answer(&self, _: &Settings) -> Val {
        self.now().val()
    }

    fn write(&self, settings: &mut Settings, value: &Val) {
        Declared::write(self, settings, V::from_val(value));
    }

    fn set(&'static self, value: Val, cx: &mut App) {
        Declared::set(self, V::from_val(&value), cx);
    }

    fn socket(&self) -> bool {
        self.socket
    }
}

/// A declaration as its shard's seed list holds it, whatever its kind.
pub trait Seed<S>: Reach {
    fn seed(&self, shard: &S, cx: &mut App);
    /// The field as the file writes it, for the tests.
    fn saved(&self, shard: &S) -> Value;
    /// Its own running copy, if it keeps one, for the tests.
    fn running(&self) -> Option<Value>;
    /// Brings a loaded value back inside its bounds; true when that changed it.
    fn bound(&self, settings: &mut Settings, stock: &Settings) -> bool;
    /// True when the shard holds a value other than the running one.
    fn differs(&self, shard: &S) -> bool;
    fn edited(&self, before: &S, after: &S) -> bool;
    /// A value a hand edit changed. Unlike the startup seed this runs the app hook, since nothing
    /// else will bring the windows, the tray or the notifications in line.
    fn reseed(&self, shard: &S, cx: &mut App);
}

impl<S: Shard, V: Held> Seed<S> for Declared<S, V> {
    fn seed(&self, shard: &S, cx: &mut App) {
        self.apply((self.get)(shard), cx);
    }

    fn saved(&self, shard: &S) -> Value {
        serde_json::to_value((self.get)(shard)).unwrap_or_default()
    }

    fn running(&self) -> Option<Value> {
        match &self.live {
            Live::Own(cell) => serde_json::to_value(V::load(cell)).ok(),
            _ => None,
        }
    }

    fn bound(&self, settings: &mut Settings, stock: &Settings) -> bool {
        let loaded = self.read(settings);
        let fixed = loaded.bound(&self.shape, self.read(stock));
        if fixed == loaded {
            return false;
        }

        self.write(settings, fixed);
        true
    }

    fn differs(&self, shard: &S) -> bool {
        (self.get)(shard) != self.now()
    }

    fn edited(&self, before: &S, after: &S) -> bool {
        (self.get)(before) != (self.get)(after)
    }

    fn reseed(&self, shard: &S, cx: &mut App) {
        self.seed(shard, cx);

        if let Some(app) = self.app.get() {
            app(cx);
        }
    }
}

/// Every declared value back inside its bounds after a load; true when any moved.
pub fn bound_all(settings: &mut Settings, stock: &Settings) -> bool {
    let look = LOOK
        .iter()
        .fold(false, |moved, d| d.bound(settings, stock) | moved);
    let core = EARLY
        .iter()
        .chain(CORE)
        .fold(false, |moved, d| d.bound(settings, stock) | moved);
    look | core
}

/// The declared settings the socket reaches, after the app's own table.
pub fn socket() -> impl Iterator<Item = &'static dyn Reach> {
    let early = EARLY.iter().map(|d| *d as &dyn Reach);
    let look = LOOK.iter().map(|d| *d as &dyn Reach);
    let core = CORE.iter().map(|d| *d as &dyn Reach);
    early.chain(look).chain(core).filter(|d| d.socket())
}

mod list;
pub use list::*;

#[cfg(test)]
mod tests;
