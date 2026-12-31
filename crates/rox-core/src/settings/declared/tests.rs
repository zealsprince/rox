use std::collections::HashSet;
use std::sync::OnceLock;
use std::sync::atomic::AtomicBool;

use super::*;
use crate::settings::workspace_schema;

fn samples(kind: Kind) -> Vec<Val> {
    match kind {
        Kind::Bool => vec![Val::Bool(true), Val::Bool(false)],
        Kind::Choice(names) => names().into_iter().map(Val::Choice).collect(),
        Kind::Number { min, max } => vec![Val::Number(min), Val::Number(max)],
    }
}

/// A dotted name is a path into the group it names.
fn at<'a>(saved: &'a Value, name: &str) -> &'a Value {
    name.split('.').fold(saved, |value, key| &value[key])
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
        assert_eq!(*at(&saved, name), default, "{name}: the file's key");
        assert_eq!(
            declared.saved(&fresh.look.bundle.appearance),
            default,
            "{name}: fresh"
        );
        let group = name.split('.').next().unwrap();
        assert!(fields.get(group).is_some(), "{name}: the workspace schema");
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
        assert_eq!(*at(&saved, name), default, "{name}: the file's key");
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

fn socket_names_are_saved_names<T: Pick>() {
    for (value, name) in T::NAMES {
        assert_eq!(serde_json::to_value(value).unwrap(), *name);
    }
}

#[test]
fn a_choice_answers_the_socket_by_the_name_its_file_saves() {
    socket_names_are_saved_names::<RatingStyle>();
    socket_names_are_saved_names::<Theme>();
    socket_names_are_saved_names::<ReduceMotion>();
    socket_names_are_saved_names::<rox_design::palette::HighContrast>();
    socket_names_are_saved_names::<SearchWhole>();
    socket_names_are_saved_names::<LibraryCount>();
    socket_names_are_saved_names::<ShowIn>();
    socket_names_are_saved_names::<SearchTrack>();
    socket_names_are_saved_names::<GroupingAdd>();
    socket_names_are_saved_names::<ChromeStyle>();
    socket_names_are_saved_names::<ChromeSide>();
    socket_names_are_saved_names::<rox_design::palette::ArtTint>();
    socket_names_are_saved_names::<rox_design::palette::WindowBackground>();

    assert_eq!(RatingStyle::names(), ["stars", "halfstars", "numeric"]);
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

// Its own running copy, so flipping it can't reach another test through a shared static.
static PROBE: Toggle<Settings> = Toggle {
    name: "fold_case",
    label: "",
    search: &[],
    shape: (),
    get: |s| s.fold_case,
    put: |s, on| s.fold_case = on,
    live: Live::Own(AtomicBool::new(false)),
    after: |_| {},
    socket: false,
    app: OnceLock::new(),
};

#[test]
fn only_a_value_that_moved_differs() {
    let mut settings = Settings::default();
    assert!(
        !PROBE.differs(&settings),
        "the running copy matches the file"
    );

    settings.fold_case = true;
    assert!(PROBE.differs(&settings), "a hand edit moved it");
    assert!(PROBE.edited(&Settings::default(), &settings));
    assert!(
        !PROBE.edited(&settings, &settings),
        "the running copy is ahead of a save of rox's own"
    );
}

#[test]
fn a_half_saved_file_reads_as_nothing() {
    let whole = serde_json::to_string(&Settings::default()).unwrap();
    let half = &whole[..whole.len() / 2];

    assert!(Settings::from_edit(half).is_none());
    assert!(Settings::from_edit("").is_none());
    assert!(Settings::from_edit(&whole).is_some());
}

#[test]
fn an_edit_comes_back_inside_its_bounds() {
    let text = r#"{"app_font_size": 900.0, "fold_case": true}"#;
    let edited = Settings::from_edit(text).expect("a short file fills in the defaults");

    assert!(edited.fold_case);
    assert!(edited.app_font_size <= rox_design::palette::FONT_SIZE_MAX);
}

#[test]
fn the_socket_answers_the_running_value_and_reads_the_files() {
    let settings = Settings {
        fold_case: true,
        ..Settings::default()
    };

    assert_eq!(Reach::answer(&PROBE, &settings), Val::Bool(false));
    assert_eq!(Reach::read(&PROBE, &settings), Val::Bool(true));
}

#[cfg(debug_assertions)]
#[test]
fn a_running_copy_nothing_wrote_reads_early_and_a_primed_one_doesnt() {
    // No test seeds the lists, so the check is live for the whole run.
    assert!(read_early("never_declared"));

    FOLD_CASE.prime(FOLD_CASE.now());
    assert!(!read_early(FOLD_CASE.name));
}
