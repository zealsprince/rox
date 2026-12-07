//! One declaration per setting: the file field it lives in, its running copy, its settings row
//! and its socket name. The startup seed, a workspace switch, the settings row and
//! `settings.set` all read from here.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::App;
use serde_json::{Value, json};

use super::{AppearanceBundle, DEFAULT_LEADING_ZERO, Settings, menu_states_moved};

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

/// The copy every read goes to, so a render never loads settings.
pub enum Live {
    Own(AtomicBool),
    /// Held by a crate this one depends on.
    Elsewhere {
        load: fn() -> bool,
        store: fn(bool),
    },
    /// Held by a crate this one can't depend on. The app lends its load and store before the
    /// seed; until then a store goes nowhere and a read gives false.
    Lent(OnceLock<Lend>),
}

/// A load and a store lent by the app.
type Lend = (fn() -> bool, fn(bool));

pub struct Toggle<S: Shard> {
    /// The field's name in its file, and the socket's name for it.
    pub name: &'static str,
    /// The row's translation key; its description and search words hang off it.
    pub label: &'static str,
    pub search: &'static [&'static str],
    pub get: fn(&S) -> bool,
    pub put: fn(&mut S, bool),
    pub live: Live,
    /// What a change does here past the store, in the order the old setter did it.
    pub after: fn(&mut App),
    /// Opt-in: the socket reaches only what's marked.
    pub socket: bool,
    /// What a change does in the app, which this crate can't name. The app registers it at
    /// startup; the seed never runs it.
    pub app: OnceLock<fn(&mut App)>,
}

impl<S: Shard> Toggle<S> {
    pub fn now(&self) -> bool {
        match &self.live {
            Live::Own(on) => on.load(Ordering::Relaxed),
            Live::Elsewhere { load, .. } => load(),
            Live::Lent(lent) => lent.get().is_some_and(|(load, _)| load()),
        }
    }

    pub fn store(&self, on: bool) {
        match &self.live {
            Live::Own(slot) => slot.store(on, Ordering::Relaxed),
            Live::Elsewhere { store, .. } => store(on),
            Live::Lent(lent) => {
                if let Some((_, store)) = lent.get() {
                    store(on);
                }
            }
        }
    }

    /// The running copy and what follows it here, without touching the file.
    pub fn apply(&self, on: bool, cx: &mut App) {
        self.store(on);
        (self.after)(cx);
    }

    /// A change from a row, a menu or the socket: running copy, file, then the app.
    pub fn set(&'static self, on: bool, cx: &mut App) {
        self.apply(on, cx);

        let put = self.put;
        Settings::update(move |s| put(S::of_mut(s), on));

        if let Some(app) = self.app.get() {
            app(cx);
        }
    }

    pub fn read(&self, settings: &Settings) -> bool {
        (self.get)(S::of(settings))
    }

    pub fn write(&self, settings: &mut Settings, on: bool) {
        (self.put)(S::of_mut(settings), on);
    }

    pub fn lend(&self, load: fn() -> bool, store: fn(bool)) {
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
}

impl<S: Shard> Reach for Toggle<S> {
    fn name(&self) -> &'static str {
        self.name
    }

    fn kind(&self) -> Kind {
        Kind::Bool
    }

    fn read(&self, settings: &Settings) -> Val {
        Val::Bool(Toggle::read(self, settings))
    }

    fn write(&self, settings: &mut Settings, value: &Val) {
        Toggle::write(self, settings, value.on());
    }

    fn set(&'static self, value: Val, cx: &mut App) {
        Toggle::set(self, value.on(), cx);
    }
}

/// The declared settings the socket reaches, after the app's own table.
pub fn socket() -> impl Iterator<Item = &'static dyn Reach> {
    let look = LOOK.iter().filter(|t| t.socket).map(|t| *t as &dyn Reach);
    let core = CORE.iter().filter(|t| t.socket).map(|t| *t as &dyn Reach);
    look.chain(core)
}

fn nothing(_: &mut App) {}

fn refresh(cx: &mut App) {
    cx.refresh_windows();
}

const fn dock(load: fn() -> bool, store: fn(bool)) -> Live {
    Live::Elsewhere { load, store }
}

// ── Look: carried by a workspace, seeded again when one applies ──

pub static SEAMS: Toggle<AppearanceBundle> = Toggle {
    name: "seams",
    label: "settings-appearance-panel-seams",
    search: &["divider", "gutter", "grid lines"],
    get: |a| a.seams,
    put: |a, on| a.seams = on,
    live: dock(rox_dock::resizable::seams, rox_dock::resizable::set_seams),
    after: refresh,
    socket: true,
    app: OnceLock::new(),
};

pub static HIDE_MENUBAR: Toggle<AppearanceBundle> = Toggle {
    name: "hide_menubar",
    label: "settings-appearance-hide-menubar",
    search: &["menu bar", "toolbar", "alt"],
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
    get: |a| a.os_decorations,
    put: |a, on| a.os_decorations = on,
    live: Live::Own(AtomicBool::new(true)),
    after: nothing,
    socket: true,
    app: OnceLock::new(),
};

pub static RESIZE_BORDER: Toggle<AppearanceBundle> = Toggle {
    name: "resize_border",
    label: "settings-appearance-resize-border",
    search: &["border", "edge", "frame", "borderless"],
    get: |a| a.resize_border,
    put: |a, on| a.resize_border = on,
    live: Live::Own(AtomicBool::new(true)),
    after: nothing,
    socket: false,
    app: OnceLock::new(),
};

/// In seed order.
pub static LOOK: &[&Toggle<AppearanceBundle>] =
    &[&SEAMS, &HIDE_MENUBAR, &OS_DECORATIONS, &RESIZE_BORDER];

// ── Core: the settings file ──

pub static FOLD_CASE: Toggle<Settings> = Toggle {
    name: "fold_case",
    label: "settings-library-merge-case",
    search: &["fold", "duplicates", "capitalization"],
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
    get: |s| s.quit_to_tray,
    put: |s, on| s.quit_to_tray = on,
    live: Live::Own(AtomicBool::new(false)),
    after: menu_states_moved,
    socket: true,
    app: OnceLock::new(),
};

pub static DESIGN_MODE: Toggle<Settings> = Toggle {
    name: "design_mode",
    label: "settings-appearance-design-mode",
    search: &["edit", "layout", "rearrange", "lock"],
    get: |s| s.design_mode,
    put: |s, on| s.design_mode = on,
    live: dock(rox_dock::design_mode, rox_dock::set_design_mode),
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
    get: |s| s.resize_lock,
    put: |s, on| s.resize_lock = on,
    live: dock(rox_dock::resize_lock, rox_dock::set_resize_lock),
    after: refresh,
    socket: true,
    app: OnceLock::new(),
};

/// In seed order.
pub static CORE: &[&Toggle<Settings>] = &[
    &FOLD_CASE,
    &SHOW_READINGS,
    &LEADING_ZERO,
    &SPLIT_GENRE_COMPOUNDS,
    &BREAK_HARD_LINKS,
    &QUIT_TO_TRAY,
    &DESIGN_MODE,
    &RESIZE_LOCK,
];

pub fn seed_look(appearance: &AppearanceBundle, cx: &mut App) {
    for toggle in LOOK {
        toggle.apply((toggle.get)(appearance), cx);
    }
}

pub fn seed_core(settings: &Settings, cx: &mut App) {
    for toggle in CORE {
        toggle.apply((toggle.get)(settings), cx);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::settings::workspace_schema;

    fn starts_at<S: Shard>(toggle: &Toggle<S>, default: bool) {
        if let Live::Own(cell) = &toggle.live {
            assert_eq!(
                cell.load(Ordering::Relaxed),
                default,
                "{}: the running copy",
                toggle.name
            );
        }
    }

    #[test]
    fn a_look_declaration_names_its_field_default_and_schema_entry() {
        let stock = AppearanceBundle::default();
        let fresh = Settings::default();
        let saved = serde_json::to_value(&stock).unwrap();
        let schema = workspace_schema();
        let fields = &schema["$defs"]["AppearanceBundle"]["properties"];

        for toggle in LOOK {
            let name = toggle.name;
            let default = (toggle.get)(&stock);
            assert_eq!(
                toggle.read(&fresh),
                default,
                "{name}: a fresh settings file"
            );
            assert_eq!(
                saved[name],
                serde_json::json!(default),
                "{name}: the file's key"
            );
            assert!(fields.get(name).is_some(), "{name}: the workspace schema");
            starts_at(toggle, default);
        }
    }

    #[test]
    fn a_core_declaration_names_its_field_and_default() {
        let stock = Settings::default();
        let saved = serde_json::to_value(&stock).unwrap();

        for toggle in CORE {
            let name = toggle.name;
            let default = (toggle.get)(&stock);
            assert_eq!(
                saved[name],
                serde_json::json!(default),
                "{name}: the file's key"
            );
            starts_at(toggle, default);
        }
    }

    #[test]
    fn put_writes_the_field_get_reads() {
        for toggle in LOOK {
            let mut appearance = AppearanceBundle::default();
            let flipped = !(toggle.get)(&appearance);
            (toggle.put)(&mut appearance, flipped);
            assert_eq!((toggle.get)(&appearance), flipped, "{}", toggle.name);
        }
        for toggle in CORE {
            let mut settings = Settings::default();
            let flipped = !(toggle.get)(&settings);
            (toggle.put)(&mut settings, flipped);
            assert_eq!((toggle.get)(&settings), flipped, "{}", toggle.name);
        }
    }

    #[test]
    fn declared_names_and_labels_are_unique() {
        let names: Vec<&str> = LOOK
            .iter()
            .map(|t| t.name)
            .chain(CORE.iter().map(|t| t.name))
            .collect();
        let labels: Vec<&str> = LOOK
            .iter()
            .map(|t| t.label)
            .chain(CORE.iter().map(|t| t.label))
            .collect();

        assert_eq!(names.iter().collect::<HashSet<_>>().len(), names.len());
        assert_eq!(labels.iter().collect::<HashSet<_>>().len(), labels.len());
    }
}
