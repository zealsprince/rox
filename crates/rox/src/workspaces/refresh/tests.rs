use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};

use rox_core::settings::{
    LayoutEdit, LayoutSize, LookState, NamedLayout, Settings, WindowState, WorkspaceBundle,
};

use super::*;
use crate::workspaces::{
    Undo, adoption_kept, apply_undo, read_undo, refresh_settings_in, restore_files, shipped_bundle,
    store_in, take_in_files,
};

const DEFAULT: &str = "(Default)";

const HISTORY_FILE: &str = "src/workspaces/shipped_history.json";

/// The live look 1.36.5 wrote on a fresh data folder after applying Default and quitting.
fn look_1_36_5() -> LookState {
    serde_json::from_str(include_str!(
        "../../../tests/fixtures/look-1.36.5-default.json"
    ))
    .unwrap()
}

/// The live look 1.36.5 wrote after applying Critters, read the way rox 2 reads it: the frame
/// image inline in its shader moves to the file table.
fn critters_1_36_5() -> LookState {
    let mut look: LookState = serde_json::from_str(include_str!(
        "../../../tests/fixtures/look-1.36.5-critters.json"
    ))
    .unwrap();
    look.bundle = as_read(look.bundle);
    look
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
    layout_print(&layout.dump)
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

fn settings_with(look: LookState) -> Settings {
    let mut s = Settings::default();
    s.look = look;
    s
}

/// Runs the launch's refresh over `s` with no saved workspaces, the way it runs on `Settings`.
fn refresh_once(s: &mut Settings) -> Option<Refreshed> {
    let tmp = tempfile::tempdir().unwrap();

    refresh_settings_in(tmp.path(), s).map(|refreshing| refreshing.done)
}

fn refreshed(look: &mut LookState) -> Refreshed {
    let mut s = settings_with(look.clone());
    let done = refresh_once(&mut s).expect("a look from a shipped workspace");
    *look = s.look;

    done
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
            let Ok(old) = serde_json::from_slice::<WorkspaceBundle>(&text) else {
                continue;
            };
            if old.name.trim() != name {
                continue;
            }

            let revision = revision_of(&as_read(old));
            if revisions.last() != Some(&revision) {
                revisions.push(revision);
            }
        }

        let revision = revision_of(&as_read(current));
        if revisions.last() != Some(&revision) {
            revisions.push(revision);
        }
        compress(&mut revisions);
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
            Some(&revision_of(&as_read(bundle))),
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

    // The working copy 1.36.5 left gains the Search and Cinema buttons.
    let live = look.layout.as_ref().unwrap();
    assert_eq!(panels(&working, "custom controls").len(), 0);
    assert_eq!(panels(live, "custom controls").len(), 2);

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
    assert_eq!(panels(working, "custom controls").len(), 2);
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

    // The split between the art and the library. The update takes the Query box above it out of
    // the outer split, which moves this one up a place.
    let sizes = &mut live["center"]["children"][2]["info"]["stack"]["sizes"];
    sizes[1] = json!(777.0);
    let resized = sizes.clone();

    refreshed(&mut look);

    let live = look.layout.as_ref().unwrap();
    let library = panels(live, "library")[0];
    let columns = library["info"]["panel"]["column_layout"]
        .as_array()
        .unwrap();
    let title = columns.iter().find(|c| c["key"] == "title").unwrap();
    assert_eq!(title["width"], json!(512.0));
    assert_eq!(
        live["center"]["children"][1]["info"]["stack"]["sizes"],
        resized
    );

    // The update still landed around them.
    assert_eq!(panels(live, "custom controls").len(), 2);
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
    let look = look_1_36_5();
    assert!(store_in(tmp.path(), &look.bundle, None));
    let before = serde_json::to_value(&look).unwrap();
    let mut s = settings_with(look);

    assert!(refresh_settings_in(tmp.path(), &mut s).is_none());
    assert_eq!(serde_json::to_value(&s.look).unwrap(), before);
    assert!(s.session.shipped_layouts.is_empty());

    // Under its own name.
    let mut look = look_1_36_5();
    look.bundle.name = "Mine".into();
    let before = serde_json::to_value(&look).unwrap();
    let mut s = settings_with(look);

    assert!(refresh_once(&mut s).is_none());
    assert_eq!(serde_json::to_value(&s.look).unwrap(), before);
}

#[test]
fn a_refresh_runs_once_per_shipped_change() {
    let mut s = settings_with(look_1_36_5());

    let first = refresh_once(&mut s);
    assert!(first.is_some_and(|done| done.changed()));

    // Cinema deleted after the refresh stays deleted.
    s.look.bundle.layouts.retain(|l| l.name != "Cinema");
    let before = serde_json::to_value(&s.look).unwrap();
    assert!(refresh_once(&mut s).is_none());
    assert_eq!(serde_json::to_value(&s.look).unwrap(), before);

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
    let taken = s.session.shipped_layouts.get(DEFAULT).cloned();
    let done = refresh(
        &mut s.look,
        &mut s.post_shader,
        &newer,
        &past,
        taken.as_deref(),
    );

    assert_eq!(done.replaced, ["Default"]);
    assert!(done.added.is_empty());
    assert!(done.parts.is_empty());
    assert!(s.look.bundle.layouts.iter().all(|l| l.name != "Cinema"));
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
fn a_default_the_old_layout_left_out_is_not_the_users_choice() {
    let lyrics = |config: Value| json!({ "panel_name": "lyrics", "children": [], "info": { "panel": config } });
    let nest = |panel: Value| json!({ "panel_name": "StackPanel", "children": [panel] });

    let base = lyrics(json!({ "follow": true }));
    let ours = lyrics(json!({
        "follow": true, "word_style": "fill", "word_dim": 0.6, "one_line": false,
        "hide_upcoming": true, "gap_secs": 8.0,
    }));
    let theirs = lyrics(json!({
        "follow": true, "word_style": "build", "word_dim": 1.0, "one_line": true,
        "hide_upcoming": false, "gap_secs": 5.0,
    }));
    let expected = lyrics(json!({
        "follow": true, "word_style": "build", "word_dim": 1.0, "one_line": true,
        "hide_upcoming": true, "gap_secs": 8.0,
    }));

    assert_eq!(merge_dump(&base, &ours, &theirs), expected);

    // The same where the update also rearranged what's around the panel.
    let seek = json!({ "panel_name": "seek", "children": [] });
    let mut moved = nest(theirs);
    moved["children"].as_array_mut().unwrap().insert(0, seek);
    let merged = merge_dump(&nest(base), &nest(ours), &moved);
    assert_eq!(merged["children"][1], expected);
}

/// The Default look 2.2.0 left, with its working copy written out in full as rox saves it.
#[test]
fn an_untouched_default_takes_the_new_lyrics_line() {
    let shipped = shipped_layout("Default");
    let line = |dump: &Value| {
        let config = panels(dump, "lyrics")
            .into_iter()
            .find(|panel| panel["info"]["panel"]["max_height"] == 24.0)
            .map(|panel| panel["info"]["panel"].clone());
        config.unwrap()
    };
    let keys = [
        "wheel",
        "word_style",
        "word_dim",
        "hide_upcoming",
        "one_line",
    ];

    let mut base = shipped.dump.clone();
    let mut ours = shipped.dump.clone();
    let defaults = defaults_of("lyrics").unwrap();
    for (dump, full) in [(&mut base, false), (&mut ours, true)] {
        let mut found = 0;
        strip_line(dump, &mut |config| {
            found += 1;
            for key in keys {
                config.remove(key);
                if full {
                    config.insert(key.into(), defaults[key].clone());
                }
            }
        });
        assert_eq!(found, 1);
    }

    let merged = line(&merge_dump(&base, &ours, &shipped.dump));
    for key in keys {
        assert_eq!(merged[key], line(&shipped.dump)[key], "{key}");
    }
}

/// Works on a copy of Evergreen without the title's action, so it holds whatever else a later
/// version changes.
#[test]
fn an_evergreen_in_use_gains_the_titles_jump() {
    fn strip_title(value: &mut Value) {
        if panel_name(value) == Some("track info")
            && let Some(config) = value["info"]["panel"].as_object_mut()
        {
            config.remove("piece_actions");
        }

        match value {
            Value::Object(map) => map.values_mut().for_each(strip_title),
            Value::Array(items) => items.iter_mut().for_each(strip_title),
            _ => {}
        }
    }

    let shipped = shipped_bundle("Evergreen").expect("Evergreen ships").0;
    let mut before = shipped.clone();
    for layout in &mut before.layouts {
        strip_title(&mut layout.dump);
    }
    let past = [revision_of(&before)];

    // In use, with the side column's bigger title turned down by the user.
    let mut live = before.layouts[0].dump.clone();
    let title = panel_mut(&mut live, "track info").unwrap();
    title["info"]["panel"]["scales"] = json!([1.0, 1.0]);
    let mut look = LookState {
        active_layout: Some("Evergreen".into()),
        layout: Some(live),
        bundle: before,
        ..LookState::default()
    };

    let done = refresh(
        &mut look,
        &mut PostShaderConfig::default(),
        &shipped,
        &past,
        None,
    );
    assert_eq!(done.replaced, ["Evergreen"]);

    let live = look.layout.as_ref().unwrap();
    let titles = panels(live, "track info");
    assert_eq!(titles[0]["info"]["panel"]["scales"], json!([1.0, 1.0]));
    for title in titles {
        assert_eq!(
            title["info"]["panel"]["piece_actions"],
            json!({ "title": { "action": "jump_to_playing:Songs", "click": "single" } })
        );
    }
}

/// Works on a copy of Evergreen without the source icons, so it holds whatever else a later
/// version changes.
#[test]
fn an_evergreen_in_use_gains_the_source_icons() {
    fn strip_icons(value: &mut Value) {
        if let Some(config) = value
            .pointer_mut("/info/panel")
            .and_then(Value::as_object_mut)
        {
            config.remove("source_icon");
            if let Some(Value::Array(items)) = config.get_mut("items") {
                items.retain(|item| *item != "source");
            }
        }

        match value {
            Value::Object(map) => map.values_mut().for_each(strip_icons),
            Value::Array(items) => items.iter_mut().for_each(strip_icons),
            _ => {}
        }
    }

    let shipped = shipped_bundle("Evergreen").expect("Evergreen ships").0;
    let mut before = shipped.clone();
    for layout in &mut before.layouts {
        strip_icons(&mut layout.dump);
    }
    let past = [revision_of(&before)];

    // In use, with the Albums view's tiles and the side column's pieces changed by the user.
    let mut live = before.layouts[0].dump.clone();
    let grid = panel_mut(&mut live, "album grid").unwrap();
    grid["info"]["panel"]["tile"] = json!(120.0);
    let info = panel_mut(&mut live, "track info").unwrap();
    info["info"]["panel"]["items"] = json!(["title"]);
    let mut look = LookState {
        active_layout: Some("Evergreen".into()),
        layout: Some(live),
        bundle: before,
        ..LookState::default()
    };

    refresh(
        &mut look,
        &mut PostShaderConfig::default(),
        &shipped,
        &past,
        None,
    );

    let live = look.layout.as_ref().unwrap();
    for name in ["album grid", "library", "playlists", "queue"] {
        let found = panels(live, name);
        assert!(!found.is_empty(), "{name}");
        for panel in found {
            assert_eq!(panel["info"]["panel"]["source_icon"], true, "{name}");
        }
    }
    assert_eq!(
        panels(live, "album grid")[0]["info"]["panel"]["tile"],
        json!(120.0)
    );

    let infos = panels(live, "track info");
    assert_eq!(infos[0]["info"]["panel"]["items"], json!(["title"]));
    assert_eq!(
        infos[1]["info"]["panel"]["items"],
        json!(["title", "favourite", "break", "artist", "source"])
    );
}

/// Works on a copy of Evergreen without the Speed button, so it holds whatever else a later
/// version changes.
#[test]
fn an_evergreen_with_its_own_view_buttons_gains_the_speed_button() {
    fn strip_button(value: &mut Value) {
        if panel_name(value) == Some("group")
            && child_names(value) == [Some("popover"), Some("custom controls")]
        {
            let mut buttons = value["children"][1].take();
            buttons["info"]["panel"]["max_width"] = json!(248.0);
            *value = buttons;
        }

        match value {
            Value::Object(map) => map.values_mut().for_each(strip_button),
            Value::Array(items) => items.iter_mut().for_each(strip_button),
            _ => {}
        }
    }

    let shipped = shipped_bundle("Evergreen").expect("Evergreen ships").0;
    let mut before = shipped.clone();
    for layout in &mut before.layouts {
        strip_button(&mut layout.dump);
    }
    let past = [revision_of(&before)];

    let mut live = before.layouts[0].dump.clone();
    assert!(panels(&live, "popover").is_empty());
    let buttons = panel_mut(&mut live, "custom controls").unwrap();
    buttons["info"]["panel"]["items"] = json!([3, 1]);
    let mut look = LookState {
        active_layout: Some("Evergreen".into()),
        layout: Some(live),
        bundle: before,
        ..LookState::default()
    };

    refresh(
        &mut look,
        &mut PostShaderConfig::default(),
        &shipped,
        &past,
        None,
    );

    let live = look.layout.as_ref().unwrap();
    assert_eq!(
        panels(live, "popover"),
        panels(&shipped.layouts[0].dump, "popover")
    );
    let buttons = panels(live, "custom controls")[1];
    assert_eq!(buttons["info"]["panel"]["items"], json!([3, 1]));
}

/// Runs `change` on the settings of Default's one-line lyrics panel.
fn strip_line(value: &mut Value, change: &mut impl FnMut(&mut Map<String, Value>)) {
    match value {
        Value::Object(map) => {
            if map.get("max_height").is_some_and(|height| *height == 24.0)
                && map.contains_key("word_by_word")
            {
                change(map);
            }
            map.values_mut().for_each(|value| strip_line(value, change));
        }

        Value::Array(items) => items.iter_mut().for_each(|item| strip_line(item, change)),

        _ => {}
    }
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

#[test]
fn a_1_36_5_default_look_takes_nothing_past_its_layouts() {
    let mut s = settings_with(look_1_36_5());
    let palette = s.look.bundle.palette_dark.clone();
    let appearance = serde_json::to_value(&s.look.bundle.appearance).unwrap();

    let done = refresh_once(&mut s).unwrap();

    // Default's colours, settings and shaders shipped in 1.36.5 as this build ships them.
    assert!(done.parts.is_empty(), "{:?}", done.parts);
    assert_eq!(s.look.bundle.palette_dark, palette);
    assert_eq!(
        serde_json::to_value(&s.look.bundle.appearance).unwrap(),
        appearance
    );
}

#[test]
fn a_refreshed_layout_keeps_its_window_size_and_place() {
    let mut s = settings_with(look_1_36_5());
    let own = LayoutSize {
        width: 1402.0,
        height: 1011.0,
        ..Default::default()
    };
    let left = LayoutSize {
        width: 1333.0,
        height: 777.0,
        ..Default::default()
    };
    s.look.bundle.layouts[0].size = Some(own);
    s.look.bundle.layouts[1].size = None;
    let working = s.look.layout.clone().unwrap();
    s.look.layout_edits.insert(
        "Default".into(),
        LayoutEdit {
            dump: working,
            size: Some(left),
        },
    );
    s.windows.main = Some(WindowState {
        x: 120.0,
        y: 64.0,
        width: 1402.0,
        height: 1011.0,
        maximized: false,
        pinned: false,
        display: None,
    });
    let windows = serde_json::to_value(&s.windows).unwrap();

    let done = refresh_once(&mut s).unwrap();

    assert_eq!(
        done.replaced,
        ["Default"],
        "a size of the user's own is no edit"
    );
    let default = layout(&s.look, "Default");
    assert_eq!(print(default), print(&shipped_layout("Default")));
    assert_eq!(
        default.size.map(|z| (z.width, z.height)),
        Some((1402.0, 1011.0))
    );
    assert!(layout(&s.look, "Default Mini").size.is_none());

    let edit = &s.look.layout_edits["Default"];
    assert_eq!(
        edit.size.map(|z| (z.width, z.height)),
        Some((1333.0, 777.0))
    );
    assert_eq!(panels(&edit.dump, "custom controls").len(), 2);

    assert_eq!(serde_json::to_value(&s.windows).unwrap(), windows);
}

#[test]
fn a_1_36_5_critters_look_takes_the_shipped_frame_and_undoes() {
    let mut s = settings_with(critters_1_36_5());
    let before = serde_json::to_value(&s.look).unwrap();
    let shipped = shipped_bundle("Critters").unwrap().0;

    let mut sources: Vec<String> = s
        .look
        .bundle
        .shaders
        .iter()
        .map(|x| x.source.clone())
        .collect();
    sources.extend(shipped.shaders.iter().map(|x| x.source.clone()));

    let refreshing = refresh_settings_in(tempfile::tempdir().unwrap().path(), &mut s).unwrap();
    let done = &refreshing.done;

    assert_eq!(done.replaced, ["Critters"]);
    assert_eq!(
        done.parts,
        [
            ("assets/frame".to_string(), Change::Added),
            ("assets/lace-frame".to_string(), Change::Removed),
            ("shaders/Lace".to_string(), Change::Replaced),
        ]
    );
    assert_eq!(done.replaced_files, ["lace-frame.png"]);
    assert_eq!(done.files.len(), 1);
    assert_eq!(done.files[0].file, "frame.png");

    // The image moved, the shaders' code didn't: the approval gate sees nothing new, and the
    // refresh approves nothing.
    assert_eq!(
        serde_json::to_value(&s.look.bundle.assets).unwrap(),
        serde_json::to_value(&shipped.assets).unwrap()
    );
    for shader in &s.look.bundle.shaders {
        assert!(sources.contains(&shader.source), "{}", shader.name);
    }
    assert!(s.session.approved_shaders.is_empty());

    // The files go into the store with the look kept first, and the undo puts both back.
    let tmp = tempfile::tempdir().unwrap();
    let (undo, store) = (tmp.path().join("undo"), tmp.path().join("assets"));
    std::fs::create_dir_all(&store).unwrap();
    std::fs::write(store.join("lace-frame.png"), b"1.36.5's frame").unwrap();

    let mut kept = Undo {
        workspace: "Critters".into(),
        look: serde_json::from_value(before.clone()).unwrap(),
        post_shader: s.post_shader.clone(),
        taken: None,
        version: refreshing.version.clone(),
        restored: Vec::new(),
        created: Vec::new(),
    };
    take_in_files(&undo, &store, &refreshing.stem, done, &mut kept).unwrap();

    let frame = std::fs::read(store.join("frame.png")).unwrap();
    assert_eq!(sha256_hex(&frame), shipped.assets[0].sha256);
    assert_eq!(kept.restored, ["lace-frame.png"]);
    assert_eq!(kept.created, ["frame.png"]);

    let read = read_undo(&undo).unwrap();
    restore_files(&undo, &store, &read).unwrap();
    apply_undo(read, &mut s);

    assert_eq!(serde_json::to_value(&s.look).unwrap(), before);
    assert!(!store.join("frame.png").exists());
    assert_eq!(
        std::fs::read(store.join("lace-frame.png")).unwrap(),
        b"1.36.5's frame"
    );

    // Declined: this version isn't brought in again, a later one would be.
    assert_eq!(s.session.shipped_declined["Critters"], refreshing.version);
    assert!(!s.session.shipped_layouts.contains_key("Critters"));
    assert!(refresh_once(&mut s).is_none());

    s.session
        .shipped_declined
        .insert("Critters".into(), "an older one".into());
    assert!(refresh_once(&mut s).is_some());
}

#[test]
fn colours_settings_and_shaders_the_user_changed_stay() {
    let mut s = settings_with(look_1_36_5());
    refresh_once(&mut s).unwrap();

    // After the first refresh the user moves one setting.
    s.look.bundle.appearance.backdrop_strength = 0.25;

    // A later version changes both settings, and brings a colour and a shader.
    let mut newer = shipped_default();
    newer.appearance.surface_opacity = 0.9;
    newer.appearance.backdrop_strength = 0.95;
    newer.palette_dark.insert("accent".into(), "#123456".into());
    newer.shaders.push(rox_core::settings::NamedShader {
        name: "Extra".into(),
        source: "fn fs_user(uv: vec2<f32>) -> vec4<f32> { return vec4(uv, 0.0, 1.0); }".into(),
        path: None,
        assets: Vec::new(),
    });

    let past = history()[DEFAULT].clone();
    let taken = s.session.shipped_layouts.get(DEFAULT).cloned();
    let done = refresh(
        &mut s.look,
        &mut s.post_shader,
        &newer,
        &past,
        taken.as_deref(),
    );

    let appearance = &s.look.bundle.appearance;
    assert_eq!(appearance.surface_opacity, 0.9);
    assert_eq!(appearance.backdrop_strength, 0.25);
    assert_eq!(s.look.bundle.palette_dark["accent"], "#123456");
    assert!(s.look.bundle.shaders.iter().any(|x| x.name == "Extra"));
    assert!(s.session.approved_shaders.is_empty());

    let keys: Vec<&str> = done.parts.iter().map(|(key, _)| key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "appearance/surface_opacity",
            "palette_dark/accent",
            "shaders/Extra"
        ]
    );
}

/// Diffuse as 2.3.0 shipped it, with a menu bar and no menu panel, in use.
fn diffuse_with_a_menu_bar() -> LookState {
    let bundle: WorkspaceBundle =
        serde_json::from_str(include_str!("../../../tests/fixtures/Diffuse-2.3.0.json")).unwrap();
    let bundle = as_read(bundle);

    LookState {
        layout: Some(bundle.layouts[0].dump.clone()),
        active_layout: Some("Diffuse".into()),
        bundle,
        ..LookState::default()
    }
}

#[test]
fn an_untouched_diffuse_becomes_the_canvas_one_without_a_menu_bar() {
    let mut look = diffuse_with_a_menu_bar();
    assert!(!look.bundle.appearance.hide_menubar);

    let done = refreshed(&mut look);

    assert_eq!(done.replaced, ["Diffuse"]);
    assert!(look.bundle.appearance.hide_menubar);
    assert_eq!(panels(look.layout.as_ref().unwrap(), "menu").len(), 1);
}

#[test]
fn a_changed_diffuse_keeps_its_menu_bar() {
    // Changed and saved.
    let mut look = diffuse_with_a_menu_bar();
    let spare = json!({ "panel_name": "group", "children": [] });
    let widen = |dump: &mut Value| {
        let card = panel_mut(dump, "drawer").unwrap();
        card["children"].as_array_mut().unwrap().push(spare.clone());
    };
    widen(&mut look.bundle.layouts[0].dump);
    look.layout = Some(look.bundle.layouts[0].dump.clone());

    let done = refreshed(&mut look);
    assert_eq!(done.kept, ["Diffuse"]);
    assert!(!look.bundle.appearance.hide_menubar);

    // Changed on screen only.
    let mut look = diffuse_with_a_menu_bar();
    widen(look.layout.as_mut().unwrap());

    refreshed(&mut look);
    assert!(panels(look.layout.as_ref().unwrap(), "menu").is_empty());
    assert!(!look.bundle.appearance.hide_menubar);

    // A layout of the user's own beside an untouched Diffuse.
    let mut look = diffuse_with_a_menu_bar();
    let mut own = look.bundle.layouts[0].clone();
    own.name = "Mine".into();
    look.bundle.layouts.push(own);

    refreshed(&mut look);
    assert!(!look.bundle.appearance.hide_menubar);
}
