//! One declaration per setting: the file field it lives in, its running copy, its settings row
//! and its socket name. The startup seed, a workspace switch, the settings row and
//! `settings.set` all read from here.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};

use gpui::App;
use rox_design::palette;
use serde::Serialize;
use serde_json::{Value, json};

use super::{
    AppearanceBundle, ChromeSide, ChromeStyle, DEFAULT_LEADING_ZERO, RatingStyle, ReduceMotion,
    Settings, Theme, menu_states_moved, reduce_motion_choice, set_reduce_motion, set_theme, theme,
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

impl Pick for ChromeStyle {
    const NAMES: &'static [(Self, &'static str)] = &[
        (ChromeStyle::Icons, "icons"),
        (ChromeStyle::Traffic, "traffic"),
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
    /// The field's name in its file, and the socket's name for it.
    pub name: &'static str,
    /// The row's translation key; its description and search words hang off it.
    pub label: &'static str,
    pub search: &'static [&'static str],
    pub shape: V::Shape,
    pub get: fn(&S) -> V,
    pub put: fn(&mut S, V),
    pub live: Live<V>,
    /// What a change does here past the store, in the order the old setter did it.
    pub after: fn(&mut App),
    /// Opt-in: the socket reaches only what's marked.
    pub socket: bool,
    /// What a change does in the app, which this crate can't name. The app registers it at
    /// startup; the seed never runs it.
    pub app: OnceLock<fn(&mut App)>,
}

pub type Toggle<S> = Declared<S, bool>;
pub type Range<S> = Declared<S, f32>;
pub type Choice<S, T> = Declared<S, T>;

impl<S: Shard, V: Held> Declared<S, V> {
    pub fn now(&self) -> V {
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

fn nothing(_: &mut App) {}

fn refresh(cx: &mut App) {
    cx.refresh_windows();
}

/// rox_dock's copies take no context.
macro_rules! dock {
    ($load:path, $store:path) => {
        Live::Elsewhere {
            load: $load,
            store: |on, _| $store(on),
        }
    };
}

// ── Look: carried by a workspace, seeded again when one applies ──

pub static SEAMS: Toggle<AppearanceBundle> = Toggle {
    name: "seams",
    label: "settings-appearance-panel-seams",
    search: &["divider", "gutter", "grid lines"],
    shape: (),
    get: |a| a.seams,
    put: |a, on| a.seams = on,
    live: dock!(rox_dock::resizable::seams, rox_dock::resizable::set_seams),
    after: refresh,
    socket: true,
    app: OnceLock::new(),
};

pub static ART_THEMING: Toggle<AppearanceBundle> = Toggle {
    name: "art_theming",
    label: "settings-appearance-song-theming",
    search: &["album art", "tint", "accent"],
    shape: (),
    get: |a| a.art_theming,
    put: |a, on| a.art_theming = on,
    live: Live::Elsewhere {
        load: palette::art_theming,
        store: palette::set_art_theming,
    },
    after: nothing,
    socket: true,
    app: OnceLock::new(),
};

pub static RATING_STYLE: Choice<AppearanceBundle, RatingStyle> = Choice {
    name: "rating_style",
    label: "settings-playback-rating-scale",
    search: &["stars", "numeric"],
    shape: (),
    get: |a| a.rating_style,
    put: |a, style| a.rating_style = style,
    live: Live::Own(AtomicU8::new(0)),
    after: refresh,
    socket: true,
    app: OnceLock::new(),
};

pub static RATING_DOTS: Toggle<AppearanceBundle> = Toggle {
    name: "rating_dots",
    label: "settings-playback-unrated-dots",
    search: &["stars", "empty"],
    shape: (),
    get: |a| a.rating_dots,
    put: |a, on| a.rating_dots = on,
    live: Live::Own(AtomicBool::new(false)),
    after: refresh,
    socket: true,
    app: OnceLock::new(),
};

pub static HIDE_MENUBAR: Toggle<AppearanceBundle> = Toggle {
    name: "hide_menubar",
    label: "settings-appearance-hide-menubar",
    search: &["menu bar", "toolbar", "alt"],
    shape: (),
    get: |a| a.hide_menubar,
    put: |a, on| a.hide_menubar = on,
    live: Live::Own(AtomicBool::new(false)),
    after: |cx| {
        menu_states_moved(cx);
        cx.refresh_windows();
    },
    socket: true,
    app: OnceLock::new(),
};

pub static OS_DECORATIONS: Toggle<AppearanceBundle> = Toggle {
    name: "os_decorations",
    label: "settings-appearance-os-decorations",
    search: &["title bar", "chrome", "frameless"],
    shape: (),
    get: |a| a.os_decorations,
    put: |a, on| a.os_decorations = on,
    live: Live::Own(AtomicBool::new(true)),
    after: nothing,
    socket: true,
    app: OnceLock::new(),
};

pub static CHROME_STYLE: Choice<AppearanceBundle, ChromeStyle> = Choice {
    name: "chrome_style",
    label: "settings-appearance-chrome-style",
    search: &["title bar", "buttons", "close", "traffic lights"],
    shape: (),
    get: |a| a.chrome_style,
    put: |a, style| a.chrome_style = style,
    live: Live::Own(AtomicU8::new(0)),
    after: nothing,
    socket: true,
    app: OnceLock::new(),
};

/// Right is the default, the second name.
pub static CHROME_SIDE: Choice<AppearanceBundle, ChromeSide> = Choice {
    name: "chrome_side",
    label: "settings-appearance-chrome-side",
    search: &["title bar", "buttons", "align", "left", "right"],
    shape: (),
    get: |a| a.chrome_side,
    put: |a, side| a.chrome_side = side,
    live: Live::Own(AtomicU8::new(1)),
    after: nothing,
    socket: true,
    app: OnceLock::new(),
};

pub static RESIZE_BORDER: Toggle<AppearanceBundle> = Toggle {
    name: "resize_border",
    label: "settings-appearance-resize-border",
    search: &["border", "edge", "frame", "borderless"],
    shape: (),
    get: |a| a.resize_border,
    put: |a, on| a.resize_border = on,
    live: Live::Own(AtomicBool::new(true)),
    after: nothing,
    socket: false,
    app: OnceLock::new(),
};

/// In seed order.
pub static LOOK: &[&dyn Seed<AppearanceBundle>] = &[
    &SEAMS,
    &ART_THEMING,
    &RATING_STYLE,
    &RATING_DOTS,
    &HIDE_MENUBAR,
    &OS_DECORATIONS,
    &CHROME_STYLE,
    &CHROME_SIDE,
    &RESIZE_BORDER,
];

// ── Early: core settings seeded ahead of the palette setters ──

pub static THEME: Choice<Settings, Theme> = Choice {
    name: "theme",
    label: "settings-appearance-theme",
    search: &["dark", "light", "mode", "appearance"],
    shape: (),
    get: |s| s.theme,
    put: |s, theme| s.theme = theme,
    live: Live::Elsewhere {
        load: theme,
        store: set_theme,
    },
    after: nothing,
    socket: true,
    app: OnceLock::new(),
};

pub static REDUCE_MOTION: Choice<Settings, ReduceMotion> = Choice {
    name: "reduce_motion",
    label: "settings-appearance-reduce-motion",
    search: &["animation", "motion", "accessibility", "still"],
    shape: (),
    get: |s| s.reduce_motion,
    put: |s, choice| s.reduce_motion = choice,
    live: Live::Elsewhere {
        load: reduce_motion_choice,
        store: set_reduce_motion,
    },
    after: nothing,
    socket: true,
    app: OnceLock::new(),
};

/// In seed order. Theme's switch ease reads reduce_motion, which it always ran ahead of.
pub static EARLY: &[&dyn Seed<Settings>] = &[&THEME, &REDUCE_MOTION];

// ── Core: the settings file ──

pub static APP_FONT_SIZE: Range<Settings> = Range {
    name: "app_font_size",
    label: "settings-appearance-font-size",
    search: &["text size", "scale", "zoom"],
    shape: Bounds {
        min: palette::FONT_SIZE_MIN,
        max: palette::FONT_SIZE_MAX,
    },
    get: |s| s.app_font_size,
    put: |s, size| s.app_font_size = size,
    live: Live::Elsewhere {
        load: palette::app_font_size,
        store: palette::set_app_font_size,
    },
    after: nothing,
    socket: true,
    app: OnceLock::new(),
};

pub static FOLD_CASE: Toggle<Settings> = Toggle {
    name: "fold_case",
    label: "settings-library-merge-case",
    search: &["fold", "duplicates", "capitalization"],
    shape: (),
    get: |s| s.fold_case,
    put: |s, on| s.fold_case = on,
    live: Live::Own(AtomicBool::new(false)),
    after: nothing,
    socket: false,
    app: OnceLock::new(),
};

pub static SPLIT_GENRE_COMPOUNDS: Toggle<Settings> = Toggle {
    name: "split_genre_compounds",
    label: "settings-library-split-genres",
    search: &["separator", "multi-genre"],
    shape: (),
    get: |s| s.split_genre_compounds,
    put: |s, on| s.split_genre_compounds = on,
    live: Live::Lent(OnceLock::new()),
    after: nothing,
    socket: false,
    app: OnceLock::new(),
};

pub static BREAK_HARD_LINKS: Toggle<Settings> = Toggle {
    name: "break_hard_links",
    label: "settings-library-break-hard-links",
    search: &["hard link", "link", "inode", "copy", "refused", "save"],
    shape: (),
    get: |s| s.break_hard_links,
    put: |s, on| s.break_hard_links = on,
    live: Live::Lent(OnceLock::new()),
    after: nothing,
    socket: false,
    app: OnceLock::new(),
};

pub static SHOW_READINGS: Toggle<Settings> = Toggle {
    name: "show_readings",
    label: "settings-show-readings",
    search: &["romaji", "reading", "pronunciation", "sort name"],
    shape: (),
    get: |s| s.show_readings,
    put: |s, on| s.show_readings = on,
    live: Live::Own(AtomicBool::new(true)),
    after: refresh,
    socket: true,
    app: OnceLock::new(),
};

pub static LEADING_ZERO: Toggle<Settings> = Toggle {
    name: "leading_zero",
    label: "settings-track-leading-zero",
    search: &["track number", "zero", "padding", "01", "digits"],
    shape: (),
    get: |s| s.leading_zero,
    put: |s, on| s.leading_zero = on,
    live: Live::Own(AtomicBool::new(DEFAULT_LEADING_ZERO)),
    after: |cx| {
        for window in cx.windows() {
            window.update(cx, |_, window, _| window.refresh()).ok();
        }
    },
    socket: false,
    app: OnceLock::new(),
};

pub static QUIT_TO_TRAY: Toggle<Settings> = Toggle {
    name: "quit_to_tray",
    label: "settings-application-remain-in-tray",
    search: &["quit", "minimize", "background"],
    shape: (),
    get: |s| s.quit_to_tray,
    put: |s, on| s.quit_to_tray = on,
    live: Live::Own(AtomicBool::new(false)),
    after: menu_states_moved,
    socket: true,
    app: OnceLock::new(),
};

pub static TRACK_NOTIFICATIONS: Toggle<Settings> = Toggle {
    name: "track_notifications",
    label: "settings-application-track-notifications",
    search: &[
        "notification",
        "notify",
        "popup",
        "now playing",
        "track change",
    ],
    shape: (),
    get: |s| s.track_notifications,
    put: |s, on| s.track_notifications = on,
    live: Live::Own(AtomicBool::new(false)),
    after: nothing,
    socket: true,
    app: OnceLock::new(),
};

pub static DESIGN_MODE: Toggle<Settings> = Toggle {
    name: "design_mode",
    label: "settings-appearance-design-mode",
    search: &["edit", "layout", "rearrange", "lock"],
    shape: (),
    get: |s| s.design_mode,
    put: |s, on| s.design_mode = on,
    live: dock!(rox_dock::design_mode, rox_dock::set_design_mode),
    // As an effect: the window the toggle came from is mid-update, so its handle can't be reached.
    after: |cx| {
        cx.refresh_windows();
        menu_states_moved(cx);
    },
    socket: true,
    app: OnceLock::new(),
};

pub static RESIZE_LOCK: Toggle<Settings> = Toggle {
    name: "resize_lock",
    label: "settings-application-lock-panel-resize",
    search: &["resize", "lock", "design", "drag", "seam"],
    shape: (),
    get: |s| s.resize_lock,
    put: |s, on| s.resize_lock = on,
    live: dock!(rox_dock::resize_lock, rox_dock::set_resize_lock),
    after: refresh,
    socket: true,
    app: OnceLock::new(),
};

/// In seed order.
pub static CORE: &[&dyn Seed<Settings>] = &[
    &APP_FONT_SIZE,
    &FOLD_CASE,
    &SHOW_READINGS,
    &LEADING_ZERO,
    &SPLIT_GENRE_COMPOUNDS,
    &BREAK_HARD_LINKS,
    &QUIT_TO_TRAY,
    &TRACK_NOTIFICATIONS,
    &DESIGN_MODE,
    &RESIZE_LOCK,
];

pub fn seed_look(appearance: &AppearanceBundle, cx: &mut App) {
    for declared in LOOK {
        declared.seed(appearance, cx);
    }
}

pub fn seed_early(settings: &Settings, cx: &mut App) {
    for declared in EARLY {
        declared.seed(settings, cx);
    }
}

pub fn seed_core(settings: &Settings, cx: &mut App) {
    for declared in CORE {
        declared.seed(settings, cx);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::settings::workspace_schema;

    fn samples(kind: Kind) -> Vec<Val> {
        match kind {
            Kind::Bool => vec![Val::Bool(true), Val::Bool(false)],
            Kind::Choice(names) => names().into_iter().map(Val::Choice).collect(),
            Kind::Number { min, max } => vec![Val::Number(min), Val::Number(max)],
        }
    }

    #[test]
    fn a_look_declaration_names_its_field_default_and_schema_entry() {
        let stock = AppearanceBundle::default();
        let fresh = Settings::default();
        let saved = serde_json::to_value(&stock).unwrap();
        let schema = workspace_schema();
        let fields = &schema["$defs"]["AppearanceBundle"]["properties"];

        for declared in LOOK {
            let name = declared.name();
            let default = declared.saved(&stock);
            assert_eq!(saved[name], default, "{name}: the file's key");
            assert_eq!(
                declared.saved(&fresh.look.bundle.appearance),
                default,
                "{name}: fresh"
            );
            assert!(fields.get(name).is_some(), "{name}: the workspace schema");
            if let Some(running) = declared.running() {
                assert_eq!(running, default, "{name}: the running copy");
            }
        }
    }

    #[test]
    fn a_core_declaration_names_its_field_and_default() {
        let stock = Settings::default();
        let saved = serde_json::to_value(&stock).unwrap();

        for declared in EARLY.iter().chain(CORE) {
            let name = declared.name();
            let default = declared.saved(&stock);
            assert_eq!(saved[name], default, "{name}: the file's key");
            if let Some(running) = declared.running() {
                assert_eq!(running, default, "{name}: the running copy");
            }
        }
    }

    #[test]
    fn write_puts_what_read_gets() {
        let every = LOOK
            .iter()
            .map(|d| *d as &dyn Reach)
            .chain(EARLY.iter().chain(CORE).map(|d| *d as _));

        for declared in every {
            let mut settings = Settings::default();
            for value in samples(declared.kind()) {
                declared.write(&mut settings, &value);
                assert_eq!(declared.read(&settings), value, "{}", declared.name());
            }
        }
    }

    #[test]
    fn declared_names_are_unique() {
        let names: Vec<&str> = LOOK
            .iter()
            .map(|d| d.name())
            .chain(EARLY.iter().chain(CORE).map(|d| d.name()))
            .collect();

        assert_eq!(names.iter().collect::<HashSet<_>>().len(), names.len());
    }
}
