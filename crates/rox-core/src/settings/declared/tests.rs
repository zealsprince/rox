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
