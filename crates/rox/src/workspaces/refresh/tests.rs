use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};

use rox_core::settings::{LayoutEdit, LookState, NamedLayout, WorkspaceBundle};

use super::*;
use crate::workspaces::{adoption_kept, refresh_look_in, shipped_bundle, store_in};

const DEFAULT: &str = "(Default)";

const HISTORY_FILE: &str = "src/workspaces/shipped_history.json";

/// The live look 1.36.5 wrote on a fresh data folder after applying Default and quitting.
fn look_1_36_5() -> LookState {
    serde_json::from_str(include_str!(
        "../../../tests/fixtures/look-1.36.5-default.json"
    ))
    .unwrap()
}

/// Cinema as 21b03593 first shipped it: a plain Milkdrop panel in a drawer, before the canvas.
fn pre_canvas_cinema() -> NamedLayout {
    let bundle: WorkspaceBundle = serde_json::from_str(include_str!(
        "../../../tests/fixtures/Default-21b03593.json"
    ))
    .unwrap();

    bundle
        .layouts
        .into_iter()
        .find(|layout| layout.name == "Cinema")
        .unwrap()
}

fn shipped_default() -> WorkspaceBundle {
    shipped_bundle(DEFAULT).expect("Default ships").0
}

fn shipped_layout(name: &str) -> NamedLayout {
    shipped_default()
        .layouts
        .into_iter()
        .find(|layout| layout.name == name)
        .unwrap()
}

fn print(layout: &NamedLayout) -> String {
    layout_print(&layout.dump, layout.size)
}

fn layout<'a>(look: &'a LookState, name: &str) -> &'a NamedLayout {
    look.bundle.layouts.iter().find(|l| l.name == name).unwrap()
}

fn panels<'a>(value: &'a Value, name: &str) -> Vec<&'a Value> {
    let mut found = Vec::new();
    walk(value, &mut |panel| {
        if panel_name(panel) == Some(name) {
            found.push(panel);
        }
    });
    found
}

fn panel_mut<'a>(value: &'a mut Value, name: &str) -> Option<&'a mut Value> {
    if panel_name(value) == Some(name) {
        return Some(value);
    }

    match value {
        Value::Object(map) => map.values_mut().find_map(|v| panel_mut(v, name)),
        Value::Array(items) => items.iter_mut().find_map(|v| panel_mut(v, name)),
        _ => None,
    }
}

fn refreshed(look: &mut LookState) -> Refreshed {
    let tmp = tempfile::tempdir().unwrap();
    let mut taken = BTreeMap::new();

    refresh_look_in(tmp.path(), look, &mut taken).expect("a look from a shipped workspace")
}

#[test]
#[ignore = "rewrites shipped_history.json from git: run after a shipped workspace changes"]
fn regenerate() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .current_dir(root)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}");
        out.stdout
    };

    let mut history = History::new();
    for (stem, bytes) in rox_design::assets::shipped_workspaces() {
        let current: WorkspaceBundle = serde_json::from_slice(&bytes).unwrap();
        let name = match current.name.trim() {
            "" => stem.clone(),
            named => named.to_string(),
        };

        // Newest first, each commit's hash then the file's path in it, which follows renames. A
        // merge lists no path and is passed over.
        let path = format!("assets/workspaces/{stem}.json");
        let log = git(&["log", "--follow", "--name-only", "--format=%H", "--", &path]);
        let log = String::from_utf8(log).unwrap();

        let mut versions: Vec<(&str, &str)> = Vec::new();
        let mut commit = None;
        for line in log.lines().filter(|line| !line.is_empty()) {
            let hash = line.len() == 40 && line.chars().all(|c| c.is_ascii_hexdigit());
            match (hash, commit.take()) {
                (true, _) => commit = Some(line),
                (false, Some(at)) => versions.push((at, line)),
                (false, None) => panic!("git log for {stem} gave {line:?} before a commit"),
            }
        }

        let mut revisions: Vec<Revision> = Vec::new();
        for (commit, file) in versions.into_iter().rev() {
            let text = git(&["show", &format!("{commit}:{file}")]);
            let Ok(old) = serde_json::from_slice::<Value>(&text) else {
                continue;
            };

            let old_name = old.get("name").and_then(Value::as_str).unwrap_or_default();
            if old_name.trim() != name {
                continue;
            }
            let Some(Ok(layouts)) = old
                .get("layouts")
                .map(|layouts| serde_json::from_value::<Vec<NamedLayout>>(layouts.clone()))
            else {
                continue;
            };

            let revision = revision_of(&layouts);
            if revisions.last() != Some(&revision) {
                revisions.push(revision);
            }
        }

        let revision = revision_of(&current.layouts);
        if revisions.last() != Some(&revision) {
            revisions.push(revision);
        }
        history.insert(name, revisions);
    }

    let text = serde_json::to_string_pretty(&history).unwrap() + "\n";
    std::fs::write(root.join(HISTORY_FILE), text).unwrap();
}

#[test]
fn the_history_ends_with_each_workspace_as_it_ships() {
    for (stem, bytes) in rox_design::assets::shipped_workspaces() {
        let bundle: WorkspaceBundle = serde_json::from_slice(&bytes).unwrap();
        let last = history()
            .get(bundle.name.trim())
            .and_then(|past| past.last());

        assert_eq!(
            last,
            Some(&revision_of(&bundle.layouts)),
            "{stem} changed since its history was built: run `cargo test -p rox regenerate -- --ignored`"
        );
    }
}

#[test]
fn the_history_knows_what_1_36_5_and_the_first_cinema_shipped() {
    let past = &history()[DEFAULT];
    let shipped_as = |layout: &NamedLayout| {
        past.iter()
            .any(|revision| revision.holds_as(&layout.name, &print(layout)))
    };

    let look = look_1_36_5();
    assert_eq!(look.bundle.name, DEFAULT);
    for layout in &look.bundle.layouts {
        assert!(shipped_as(layout), "1.36.5's {}", layout.name);
    }

    assert!(shipped_as(&pre_canvas_cinema()));
}

#[test]
fn a_1_36_5_default_look_gains_cinema_and_the_new_default() {
    let mut look = look_1_36_5();
    let working = look.layout.clone().unwrap();

    let done = refreshed(&mut look);

    assert_eq!(done.added, ["Cinema"]);
    assert_eq!(
        done.replaced,
        ["Default"],
        "Default Mini ships as 1.36.5 had it"
    );
    assert!(done.kept.is_empty());

    let names: Vec<&str> = look
        .bundle
        .layouts
        .iter()
        .map(|l| l.name.as_str())
        .collect();
    assert_eq!(names, ["Default", "Default Mini", "Cinema"]);
    for layout in &shipped_default().layouts {
        assert_eq!(
            print(self::layout(&look, &layout.name)),
            print(layout),
            "{}",
            layout.name
        );
    }

    // The working copy 1.36.5 left gains Default's Cinema button.
    let live = look.layout.as_ref().unwrap();
    assert_eq!(panels(&working, "custom controls").len(), 0);
    assert_eq!(panels(live, "custom controls").len(), 1);

    // What 1.36.5 wrote out for a panel and the shipped file never named stays.
    let cover = panels(live, "cover art")[0];
    assert_eq!(
        cover["info"]["panel"]["fit"],
        panels(&working, "cover art")[0]["info"]["panel"]["fit"]
    );
}

#[test]
fn the_pre_canvas_cinema_becomes_the_canvas_one() {
    let mut look = look_1_36_5();
    let cinema = pre_canvas_cinema();
    look.bundle.layouts.push(cinema.clone());

    // A visit left a working copy, with the Milkdrop panel's cycle shortened.
    let mut visited = cinema.dump.clone();
    let milkdrop = panel_mut(&mut visited, "milkdrop").unwrap();
    milkdrop["info"]["panel"]["duration_secs"] = json!(12.0);
    let edit = LayoutEdit {
        dump: visited,
        size: None,
    };
    look.layout_edits.insert("Cinema".into(), edit);

    let done = refreshed(&mut look);

    assert!(done.added.is_empty());
    assert!(done.replaced.contains(&"Cinema".to_string()));
    assert_eq!(
        print(layout(&look, "Cinema")),
        print(&shipped_layout("Cinema"))
    );

    let working = &look.layout_edits["Cinema"].dump;
    let canvas = panels(working, "canvas");
    assert_eq!(canvas.len(), 1);

    // The one Milkdrop panel sits in the canvas, with the shorter cycle.
    let milkdrop = panels(working, "milkdrop");
    assert_eq!(milkdrop.len(), 1);
    assert_eq!(panels(canvas[0], "milkdrop").len(), 1);
    assert_eq!(milkdrop[0]["info"]["panel"]["duration_secs"], json!(12.0));
    assert_eq!(panels(working, "custom controls").len(), 1);
}

#[test]
fn a_changed_panel_and_a_resized_split_keep_their_changes() {
    let mut look = look_1_36_5();
    let live = look.layout.as_mut().unwrap();

    let library = panel_mut(live, "library").unwrap();
    let columns = library["info"]["panel"]["column_layout"]
        .as_array_mut()
        .unwrap();
    let title = columns.iter_mut().find(|c| c["key"] == "title").unwrap();
    title["width"] = json!(512.0);

    let sizes = live["center"]["info"]["stack"]["sizes"]
        .as_array_mut()
        .unwrap();
    let last = sizes.len() - 1;
    sizes[last] = json!(777.0);
    let resized = live["center"]["info"]["stack"]["sizes"].clone();

    refreshed(&mut look);

    let live = look.layout.as_ref().unwrap();
    let library = panels(live, "library")[0];
    let columns = library["info"]["panel"]["column_layout"]
        .as_array()
        .unwrap();
    let title = columns.iter().find(|c| c["key"] == "title").unwrap();
    assert_eq!(title["width"], json!(512.0));
    assert_eq!(live["center"]["info"]["stack"]["sizes"], resized);

    // The update still landed around them.
    assert_eq!(panels(live, "custom controls").len(), 1);
}

#[test]
fn a_layout_saved_over_stays_as_saved() {
    let mut look = look_1_36_5();
    let mut saved = look.layout.clone().unwrap();
    panel_mut(&mut saved, "spectrum").unwrap()["info"]["panel"]["bar_width"] = json!(9.0);
    look.bundle.layouts[0].dump = saved.clone();
    look.layout = Some(saved.clone());

    let done = refreshed(&mut look);

    assert_eq!(done.kept, ["Default"]);
    assert_eq!(done.added, ["Cinema"]);
    assert_eq!(layout(&look, "Default").dump, saved);
    assert_eq!(look.layout, Some(saved));
}

#[test]
fn a_saved_or_imported_workspace_is_never_touched() {
    let tmp = tempfile::tempdir().unwrap();

    // Saved under the shipped name, which it shadows.
    let mut look = look_1_36_5();
    assert!(store_in(tmp.path(), &look.bundle, None));
    let before = serde_json::to_value(&look).unwrap();
    let mut taken = BTreeMap::new();

    assert!(refresh_look_in(tmp.path(), &mut look, &mut taken).is_none());
    assert_eq!(serde_json::to_value(&look).unwrap(), before);
    assert!(taken.is_empty());

    // Under its own name.
    let empty = tempfile::tempdir().unwrap();
    let mut look = look_1_36_5();
    look.bundle.name = "Mine".into();
    let before = serde_json::to_value(&look).unwrap();

    assert!(refresh_look_in(empty.path(), &mut look, &mut taken).is_none());
    assert_eq!(serde_json::to_value(&look).unwrap(), before);
}

#[test]
fn a_refresh_runs_once_per_shipped_change() {
    let tmp = tempfile::tempdir().unwrap();
    let mut look = look_1_36_5();
    let mut taken = BTreeMap::new();

    let first = refresh_look_in(tmp.path(), &mut look, &mut taken);
    assert!(first.is_some_and(|done| done.changed()));

    // Cinema deleted after the refresh stays deleted.
    look.bundle.layouts.retain(|l| l.name != "Cinema");
    let before = serde_json::to_value(&look).unwrap();
    assert!(refresh_look_in(tmp.path(), &mut look, &mut taken).is_none());
    assert_eq!(serde_json::to_value(&look).unwrap(), before);

    // A later update changes Default again: Default takes it, and Cinema still stays deleted.
    let shipped = shipped_default();
    let mut newer = shipped.clone();
    let default = newer
        .layouts
        .iter_mut()
        .find(|l| l.name == "Default")
        .unwrap();
    panel_mut(&mut default.dump, "seek").unwrap()["info"]["panel"]["thickness"] = json!(6.0);

    let past = history()[DEFAULT].clone();
    let done = refresh(
        &mut look,
        &newer,
        &past,
        taken.get(DEFAULT).map(String::as_str),
    );

    assert_eq!(done.replaced, ["Default"]);
    assert!(done.added.is_empty());
    assert!(look.bundle.layouts.iter().all(|l| l.name != "Cinema"));
}

#[test]
fn the_adopting_backup_is_the_look_before_its_first_refresh() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("rox");
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/data-1.36.5");
    std::fs::create_dir_all(&data).unwrap();
    for entry in std::fs::read_dir(&from).unwrap().flatten() {
        if entry.file_type().unwrap().is_file() {
            std::fs::copy(entry.path(), data.join(entry.file_name())).unwrap();
        }
    }

    let written = include_str!("../../../tests/fixtures/look-1.36.5-default.json");
    std::fs::write(data.join("workspace.json"), written).unwrap();

    crate::startup::adopt::take_over(&data).unwrap();
    assert!(adoption_kept(&data));

    // A look rox 2 has written differs from 1.36.5's, so the backup doesn't hold it.
    std::fs::write(data.join("workspace.json"), "{}").unwrap();
    assert!(!adoption_kept(&data));
}

#[test]
fn a_working_copy_left_as_it_was_takes_the_new_one_whole() {
    let base = json!({ "panel_name": "seek", "children": [], "info": { "panel": { "a": 1 } } });
    let theirs = json!({ "panel_name": "seek", "children": [], "info": { "panel": { "a": 2 } } });

    assert_eq!(merge_dump(&base, &base, &theirs), theirs);
}

#[test]
fn each_side_keeps_what_only_it_changed() {
    let base = json!({ "a": 1, "b": 1, "c": 1 });
    let ours = json!({ "a": 5, "b": 1, "c": 7, "filled": true });
    let theirs = json!({ "a": 1, "b": 2, "c": 9, "new": true });

    let merged = merge_dump(&base, &ours, &theirs);
    assert_eq!(
        merged,
        json!({ "a": 5, "b": 2, "c": 7, "new": true, "filled": true })
    );
}

#[test]
fn a_part_the_user_rearranged_stays_as_they_left_it() {
    let tab = |name: &str| json!({ "panel_name": "TabPanel", "children": [{ "panel_name": name, "children": [] }] });
    let stack = |kids: Vec<Value>| json!({ "panel_name": "StackPanel", "children": kids, "info": { "stack": { "sizes": [] } } });

    let base = stack(vec![tab("seek"), tab("volume")]);
    let ours = stack(vec![tab("volume"), tab("seek")]);
    let theirs = stack(vec![tab("seek"), tab("volume"), tab("custom controls")]);

    assert_eq!(merge_dump(&base, &ours, &theirs), ours);
}
