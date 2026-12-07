//! One declaration per setting: the file field it lives in, its running copy, its settings row
//! and its socket name. The startup seed, a workspace switch, the settings row and
//! `settings.set` all read from here.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::App;

use super::{AppearanceBundle, Settings, menu_states_moved};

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
}

pub struct Toggle<S: Shard> {
    /// The field's name in its file, and the socket's name for it.
    pub name: &'static str,
    /// The row's translation key; its description and search words hang off it.
    pub label: &'static str,
    pub search: &'static [&'static str],
    pub default: bool,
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
        }
    }

    pub fn store(&self, on: bool) {
        match &self.live {
            Live::Own(slot) => slot.store(on, Ordering::Relaxed),
            Live::Elsewhere { store, .. } => store(on),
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

        self.write_file(on);
        self.app_effect(cx);
    }

    /// The socket's order: file first, then the running copy and the app.
    pub fn set_saved_first(&'static self, on: bool, cx: &mut App) {
        self.write_file(on);
        self.apply(on, cx);
        self.app_effect(cx);
    }

    fn write_file(&self, on: bool) {
        let put = self.put;
        Settings::update(move |s| put(S::of_mut(s), on));
    }

    pub fn app_effect(&self, cx: &mut App) {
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

    pub fn on_change(&self, hook: fn(&mut App)) {
        if self.app.set(hook).is_err() {
            log::warn!("settings: {} already has its app hook", self.name);
        }
    }
}

// ── Look: carried by a workspace, seeded again when one applies ──

pub static HIDE_MENUBAR: Toggle<AppearanceBundle> = Toggle {
    name: "hide_menubar",
    label: "settings-appearance-hide-menubar",
    search: &["menu bar", "toolbar", "alt"],
    default: false,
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

/// In seed order.
pub static LOOK: &[&Toggle<AppearanceBundle>] = &[&HIDE_MENUBAR];

// ── Core: the settings file ──

/// In seed order.
pub static CORE: &[&Toggle<Settings>] = &[];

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

    #[test]
    fn a_look_declaration_names_its_field_default_and_schema_entry() {
        let stock = AppearanceBundle::default();
        let fresh = Settings::default();
        let saved = serde_json::to_value(&stock).unwrap();
        let schema = workspace_schema();
        let fields = &schema["$defs"]["AppearanceBundle"]["properties"];

        for toggle in LOOK {
            let name = toggle.name;
            assert_eq!((toggle.get)(&stock), toggle.default, "{name}: the default");
            assert_eq!(
                toggle.read(&fresh),
                toggle.default,
                "{name}: a fresh settings file"
            );
            assert_eq!(
                saved[name],
                serde_json::json!(toggle.default),
                "{name}: the file's key"
            );
            assert!(fields.get(name).is_some(), "{name}: the workspace schema");
        }
    }

    #[test]
    fn a_core_declaration_names_its_field_and_default() {
        let stock = Settings::default();
        let saved = serde_json::to_value(&stock).unwrap();

        for toggle in CORE {
            let name = toggle.name;
            assert_eq!((toggle.get)(&stock), toggle.default, "{name}: the default");
            assert_eq!(
                saved[name],
                serde_json::json!(toggle.default),
                "{name}: the file's key"
            );
        }
    }

    #[test]
    fn put_writes_the_field_get_reads() {
        for toggle in LOOK {
            let mut appearance = AppearanceBundle::default();
            (toggle.put)(&mut appearance, !toggle.default);
            assert_eq!(
                (toggle.get)(&appearance),
                !toggle.default,
                "{}",
                toggle.name
            );
        }
        for toggle in CORE {
            let mut settings = Settings::default();
            (toggle.put)(&mut settings, !toggle.default);
            assert_eq!((toggle.get)(&settings), !toggle.default, "{}", toggle.name);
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
