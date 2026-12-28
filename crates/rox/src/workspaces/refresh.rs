//! Brings a live look applied from a shipped workspace up to that workspace's current version.
//! A shipped layout the look lacks is added. A saved layout still exactly as some version of rox
//! shipped it takes the current version, and its working copy takes the current version's
//! changes wherever the user left the old value. A saved layout matching no version that shipped
//! was changed by the user and stays as it is, working copy and all.
//!
//! The rest of the look goes by the same rule one entry at a time: a palette role, an appearance
//! setting, a pool shader, a file, an icon, a signal, a panel preset, a shader slot. An entry still
//! as a shipped version had it takes the current one, and one the user changed stays.
//!
//! Every version that ever shipped is known by fingerprint from `shipped_history.json`, built
//! from the git history of the shipped files. The base for a working copy is the user's own
//! saved layout, which is that old version byte for byte, so no old dump is carried in the
//! binary. Window sizes are the user's: a layout keeps its own through a refresh.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use rox_core::settings::assets::sha256_hex;
use rox_core::settings::{
    Asset, LookState, NamedLayout, PostShaderConfig, WorkspaceBundle, icons, roxw,
};

/// Oldest first, per shipped workspace by its bundle name.
pub(crate) type History = BTreeMap<String, Vec<Revision>>;

/// One version of a shipped workspace.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Revision {
    pub(crate) print: String,
    /// Each layout's name and fingerprint, in the workspace's order.
    pub(crate) layouts: Vec<(String, String)>,
    /// Every other entry's fingerprint, by its key from [`parts_of`].
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) parts: BTreeMap<String, String>,
}

impl Revision {
    fn holds(&self, name: &str) -> bool {
        self.layouts.iter().any(|(held, _)| held == name)
    }

    fn holds_as(&self, name: &str, print: &str) -> bool {
        self.layouts
            .iter()
            .any(|(held, held_print)| held == name && held_print == print)
    }

    fn part(&self, key: &str) -> &str {
        self.parts.get(key).map_or(ABSENT, String::as_str)
    }
}

pub(crate) fn history() -> &'static History {
    static PARSED: LazyLock<History> = LazyLock::new(|| {
        let mut history: History = serde_json::from_str(include_str!("shipped_history.json"))
            .unwrap_or_else(|e| {
                log::warn!("workspace: the shipped history doesn't read: {e}");
                History::new()
            });

        history.values_mut().for_each(|revisions| expand(revisions));
        history
    });

    &PARSED
}

/// The file holds each version's entries as changes from the version before, an empty print
/// for one it dropped. Most entries never change, so that keeps it small.
fn expand(revisions: &mut [Revision]) {
    for at in 1..revisions.len() {
        let mut parts = revisions[at - 1].parts.clone();
        for (key, print) in std::mem::take(&mut revisions[at].parts) {
            match print.is_empty() {
                true => parts.remove(&key),
                false => parts.insert(key, print),
            };
        }
        revisions[at].parts = parts;
    }
}

/// What [`expand`] reads back.
#[cfg(test)]
pub(crate) fn compress(revisions: &mut [Revision]) {
    for at in (1..revisions.len()).rev() {
        let before = &revisions[at - 1].parts;
        let now = &revisions[at].parts;

        let mut changes: BTreeMap<String, String> = now
            .iter()
            .filter(|(key, print)| before.get(*key) != Some(*print))
            .map(|(key, print)| (key.clone(), print.clone()))
            .collect();
        for key in before.keys().filter(|key| !now.contains_key(*key)) {
            changes.insert(key.clone(), String::new());
        }

        revisions[at].parts = changes;
    }
}

/// Keys sorted at every level: serde_json keeps a file's own order, which no fingerprint may
/// depend on.
fn canonical(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();

            let mut sorted = Map::new();
            for key in keys {
                sorted.insert(key.clone(), canonical(&map[key]));
            }
            Value::Object(sorted)
        }

        Value::Array(items) => Value::Array(items.iter().map(canonical).collect()),

        other => other.clone(),
    }
}

fn print_of(value: &Value) -> String {
    let text = serde_json::to_string(&canonical(value)).unwrap_or_default();
    sha256_hex(text.as_bytes())
}

/// What an entry the look doesn't have prints as.
const ABSENT: &str = "";

/// A layout's dump alone. Its window size is the user's, so it never makes a layout read as
/// changed.
pub(crate) fn layout_print(dump: &Value) -> String {
    print_of(dump)
}

/// A shipped file as this build reads it: icons it can't draw dropped and inline images moved
/// to the file table, the way a version 1 look is read.
pub(crate) fn as_read(mut bundle: WorkspaceBundle) -> WorkspaceBundle {
    icons::keep_known(&mut bundle);
    roxw::upgrade(&mut bundle);
    bundle
}

pub(crate) fn revision_of(bundle: &WorkspaceBundle) -> Revision {
    let layouts: Vec<(String, String)> = bundle
        .layouts
        .iter()
        .map(|layout| (layout.name.clone(), layout_print(&layout.dump)))
        .collect();

    let post = bundle.post_shader.clone().unwrap_or_default();
    let parts: BTreeMap<String, String> = parts_of(bundle, &post)
        .iter()
        .map(|(key, value)| (key.clone(), print_of(value)))
        .collect();

    let print = print_of(&serde_json::json!({ "layouts": layouts, "parts": parts }));

    Revision {
        print,
        layouts,
        parts,
    }
}

/// How a field's entries are told apart: by key in a map, by a field in a list, or the value
/// whole.
enum Spot {
    Map,
    List(&'static str),
    Whole,
}

const SPOTS: [(&str, Spot); 12] = [
    ("palette_dark", Spot::Map),
    ("palette_light", Spot::Map),
    ("appearance", Spot::Map),
    ("shaders", Spot::List("name")),
    ("assets", Spot::List("id")),
    ("icons", Spot::Map),
    ("signals", Spot::List("id")),
    ("panel_presets", Spot::List("name")),
    ("backdrop_shader", Spot::Whole),
    ("backdrop_renderer", Spot::Whole),
    ("primary_layout", Spot::Whole),
    ("mini_layout", Spot::Whole),
];

/// The screen shader runs from the settings file, not the look, so it comes in on its own.
pub(crate) const POST_SHADER: &str = "post_shader";

/// An ejected shader's path is this machine's, never part of what shipped.
const MACHINE_KEYS: [&str; 1] = ["path"];

fn id_of(item: &Value, field: &str) -> Option<String> {
    match item.get(field)? {
        Value::String(id) => Some(id.clone()),
        Value::Number(id) => Some(id.to_string()),
        _ => None,
    }
}

/// Every entry of a look past its layouts, by a key naming its field and the entry: `shaders/Lace`,
/// `palette_dark/accent`, `backdrop_shader`.
pub(crate) fn parts_of(
    bundle: &WorkspaceBundle,
    post: &PostShaderConfig,
) -> BTreeMap<String, Value> {
    let whole = serde_json::to_value(bundle).unwrap_or_default();
    let mut out = BTreeMap::new();

    for (field, spot) in &SPOTS {
        let Some(value) = whole.get(*field) else {
            continue;
        };

        match spot {
            Spot::Map => {
                for (key, entry) in value.as_object().into_iter().flatten() {
                    out.insert(format!("{field}/{key}"), entry.clone());
                }
            }

            Spot::List(by) => {
                for item in value.as_array().into_iter().flatten() {
                    let Some(id) = id_of(item, by) else {
                        continue;
                    };

                    let mut item = item.clone();
                    if let Value::Object(map) = &mut item {
                        map.retain(|key, _| !MACHINE_KEYS.contains(&key.as_str()));
                    }
                    out.insert(format!("{field}/{id}"), item);
                }
            }

            Spot::Whole => {
                out.insert(field.to_string(), value.clone());
            }
        }
    }

    out.insert(
        POST_SHADER.to_string(),
        serde_json::to_value(post).unwrap_or_default(),
    );
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    Added,
    Replaced,
    Removed,
}

/// What a refresh changed. Layouts by name, the rest by their keys from [`parts_of`].
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Refreshed {
    pub(crate) added: Vec<String>,
    pub(crate) replaced: Vec<String>,
    pub(crate) kept: Vec<String>,
    pub(crate) parts: Vec<(String, Change)>,
    /// The files the look took from the shipped workspace, to be written to the store.
    pub(crate) files: Vec<Asset>,
    /// The files the look named before the refresh and drops, or names again with other bytes.
    pub(crate) replaced_files: Vec<String>,
    /// Each changed file table entry's file name, by its key.
    pub(crate) file_names: BTreeMap<String, String>,
}

impl Refreshed {
    pub(crate) fn changed(&self) -> bool {
        !self.added.is_empty() || !self.replaced.is_empty() || !self.parts.is_empty()
    }
}

/// `taken` is the print of the version the look last took, when a refresh ran before. A layout
/// that version had and the look lacks was deleted by the user, and stays deleted. `post` is the
/// screen shader from the settings file.
pub(crate) fn refresh(
    look: &mut LookState,
    post: &mut PostShaderConfig,
    shipped: &WorkspaceBundle,
    past: &[Revision],
    taken: Option<&str>,
) -> Refreshed {
    let current = revision_of(shipped);
    let mut known = past.to_vec();
    if known.last() != Some(&current) {
        known.push(current);
    }

    let marked = taken.and_then(|print| known.iter().find(|revision| revision.print == print));
    let had = marked.or_else(|| earliest_held(look, &known));

    let mut done = Refreshed::default();
    refresh_layouts(look, shipped, &known, had, &mut done);

    let base = match marked {
        Some(revision) => Base::Exact(revision),
        None => Base::Any(&known),
    };
    refresh_parts(look, post, shipped, base, &mut done);

    done
}

fn refresh_layouts(
    look: &mut LookState,
    shipped: &WorkspaceBundle,
    known: &[Revision],
    had: Option<&Revision>,
    done: &mut Refreshed,
) {
    for layout in &shipped.layouts {
        let name = layout.name.as_str();
        let Some(at) = look.bundle.layouts.iter().position(|l| l.name == name) else {
            if had.is_some_and(|revision| revision.holds(name)) {
                continue;
            }

            look.bundle.layouts.push(layout.clone());
            done.added.push(name.to_string());
            continue;
        };

        let saved = &look.bundle.layouts[at];
        let print = layout_print(&saved.dump);
        if print == layout_print(&layout.dump) {
            continue;
        }

        if !known.iter().any(|revision| revision.holds_as(name, &print)) {
            done.kept.push(name.to_string());
            continue;
        }

        // The dump is the update's, the window size stays the user's.
        let size = saved.size;
        let incoming = NamedLayout {
            name: layout.name.clone(),
            dump: layout.dump.clone(),
            size,
        };
        let base = std::mem::replace(&mut look.bundle.layouts[at], incoming).dump;

        if let Some(edit) = look.layout_edits.get_mut(name) {
            edit.dump = merge_dump(&base, &edit.dump, &layout.dump);
        }

        if look.active_layout.as_deref() == Some(name)
            && let Some(live) = look.layout.as_mut()
        {
            *live = merge_dump(&base, live, &layout.dump);
        }

        done.replaced.push(name.to_string());
    }
}

/// The oldest version the look can have come from. Each unchanged layout names the versions
/// that shipped it as it is, and the look came from one that shipped all of them, so no earlier
/// than the latest of their first appearances.
fn earliest_held<'a>(look: &LookState, known: &'a [Revision]) -> Option<&'a Revision> {
    look.bundle
        .layouts
        .iter()
        .filter_map(|layout| {
            let print = layout_print(&layout.dump);
            known
                .iter()
                .position(|revision| revision.holds_as(&layout.name, &print))
        })
        .max()
        .map(|at| &known[at])
}

/// What an entry is held to. The version the look last took, when a refresh recorded it, or
/// else any version that shipped, since a look nobody marked can't say which one it came from.
enum Base<'a> {
    Exact(&'a Revision),
    Any(&'a [Revision]),
}

impl Base<'_> {
    fn shipped_as(&self, key: &str, print: &str) -> bool {
        match self {
            Base::Exact(revision) => revision.part(key) == print,
            Base::Any(known) => known.iter().any(|revision| revision.part(key) == print),
        }
    }
}

const HIDE_MENUBAR: &str = "appearance/hide_menubar";

/// Whether every layout of the look has a menu panel where the shipped one does. The menu bar
/// can't go from a layout the user kept without one: nothing would open the menu or close the
/// window.
fn has_its_menu(look: &LookState, shipped: &WorkspaceBundle) -> bool {
    let has_menu = |dump: &Value| {
        let mut found = false;
        walk(dump, &mut |panel| {
            found |= panel_name(panel) == Some("menu");
        });
        found
    };

    let does_without = |name: Option<&str>| {
        shipped
            .layouts
            .iter()
            .any(|layout| Some(layout.name.as_str()) == name && !has_menu(&layout.dump))
    };

    let saved = look
        .bundle
        .layouts
        .iter()
        .map(|layout| (Some(layout.name.as_str()), &layout.dump));
    let edited = look
        .layout_edits
        .iter()
        .map(|(name, edit)| (Some(name.as_str()), &edit.dump));
    let live = look
        .layout
        .iter()
        .map(|dump| (look.active_layout.as_deref(), dump));

    saved
        .chain(edited)
        .chain(live)
        .all(|(name, dump)| has_menu(dump) || does_without(name))
}

fn refresh_parts(
    look: &mut LookState,
    post: &mut PostShaderConfig,
    shipped: &WorkspaceBundle,
    base: Base,
    done: &mut Refreshed,
) {
    let shipped_post = shipped.post_shader.clone().unwrap_or_default();
    let ours = parts_of(&look.bundle, post);
    let theirs = parts_of(shipped, &shipped_post);

    let keys: BTreeSet<&String> = ours.keys().chain(theirs.keys()).collect();
    let mut taking: Vec<(String, Option<Value>, Change)> = Vec::new();
    for key in keys {
        let (left, right) = (ours.get(key), theirs.get(key));
        if left == right {
            continue;
        }

        let print = left.map_or_else(String::new, print_of);
        if !base.shipped_as(key, &print) {
            continue;
        }

        if key == HIDE_MENUBAR && right == Some(&Value::Bool(true)) && !has_its_menu(look, shipped)
        {
            continue;
        }

        let change = match (left, right) {
            (None, _) => Change::Added,
            (_, None) => Change::Removed,
            _ => Change::Replaced,
        };
        taking.push((key.clone(), right.cloned(), change));
    }

    keep_names_apart(&ours, &mut taking);

    let mut bundle = serde_json::to_value(&look.bundle).unwrap_or_default();
    let mut post_value = serde_json::to_value(&*post).unwrap_or_default();
    let dropping =
        |key: &str, change: Change| change == Change::Removed && key.starts_with("assets/");

    for (key, value, change) in &taking {
        if dropping(key, *change) {
            continue;
        }

        match key == POST_SHADER {
            true => post_value = value.clone().unwrap_or_default(),
            false => put(&mut bundle, key, value.clone()),
        }
    }

    // A file anything else in the look still names stays, whatever its table entry says.
    taking.retain(|(key, _, change)| {
        if !dropping(key, *change) {
            return true;
        }

        let id = key.trim_start_matches("assets/");
        let named = still_named(&bundle, look, id);
        if !named {
            put(&mut bundle, key, None);
        }
        !named
    });

    let (Ok(merged), Ok(merged_post)) = (
        serde_json::from_value::<WorkspaceBundle>(bundle),
        serde_json::from_value::<PostShaderConfig>(post_value),
    ) else {
        log::warn!("workspace: a refreshed look doesn't read back, leaving its settings");
        return;
    };

    for (key, _, change) in &taking {
        if let Some(id) = key.strip_prefix("assets/") {
            let was = look.bundle.assets.iter().find(|asset| asset.id == id);
            let now = merged.assets.iter().find(|asset| asset.id == id);
            if let Some(was) = was {
                done.replaced_files.push(was.file.clone());
            }
            if let Some(now) = now {
                done.files.push(now.clone());
            }
            if let Some(shown) = now.or(was) {
                done.file_names.insert(key.clone(), shown.file.clone());
            }
        }

        if key == POST_SHADER {
            look.bundle.post_shader = shipped.post_shader.clone();
        }

        done.parts.push((key.clone(), *change));
    }

    let kept_post = look.bundle.post_shader.clone();
    look.bundle = WorkspaceBundle {
        post_shader: kept_post,
        ..merged
    };
    *post = merged_post;
}

/// Whether anything in the look past the file table names `id`: a shader's image, an icon, a
/// panel or canvas item in any layout.
fn still_named(bundle: &Value, look: &LookState, id: &str) -> bool {
    let named_past_table = match bundle {
        Value::Object(fields) => fields
            .iter()
            .any(|(field, value)| field != "assets" && names(value, id)),
        _ => false,
    };

    named_past_table
        || look.layout.as_ref().is_some_and(|dump| names(dump, id))
        || look.layout_edits.values().any(|edit| names(&edit.dump, id))
}

fn names(value: &Value, id: &str) -> bool {
    match value {
        Value::String(text) => text == id,
        Value::Array(items) => items.iter().any(|item| names(item, id)),
        Value::Object(map) => map.values().any(|item| names(item, id)),
        _ => false,
    }
}

/// An incoming file whose name a file the user kept already holds stays out, so two table
/// entries never share a file.
fn keep_names_apart(
    ours: &BTreeMap<String, Value>,
    taking: &mut Vec<(String, Option<Value>, Change)>,
) {
    let file_of = |value: &Value| {
        value
            .get("file")
            .and_then(Value::as_str)
            .map(str::to_ascii_lowercase)
    };

    let moving: BTreeSet<&String> = taking.iter().map(|(key, _, _)| key).collect();
    let held: BTreeSet<String> = ours
        .iter()
        .filter(|(key, _)| key.starts_with("assets/") && !moving.contains(key))
        .filter_map(|(_, value)| file_of(value))
        .collect();

    taking.retain(|(key, value, _)| {
        if !key.starts_with("assets/") {
            return true;
        }

        let clash = value
            .as_ref()
            .and_then(file_of)
            .is_some_and(|file| held.contains(&file));
        if clash {
            log::info!("workspace: {key} would share a file the look already holds, leaving it");
        }
        !clash
    });
}

/// Sets or clears one entry of a serialized bundle.
fn put(bundle: &mut Value, key: &str, value: Option<Value>) {
    let Value::Object(fields) = bundle else {
        return;
    };
    let (field, entry) = match key.split_once('/') {
        Some((field, entry)) => (field, Some(entry)),
        None => (key, None),
    };
    let Some((_, spot)) = SPOTS.iter().find(|(name, _)| *name == field) else {
        return;
    };

    match (spot, entry) {
        (Spot::Whole, _) | (_, None) => match value {
            Some(value) => {
                fields.insert(field.to_string(), value);
            }
            None => {
                fields.remove(field);
            }
        },

        (Spot::Map, Some(entry)) => {
            let map = fields
                .entry(field.to_string())
                .or_insert_with(|| Value::Object(Map::new()));
            let Value::Object(map) = map else {
                return;
            };

            match value {
                Some(value) => map.insert(entry.to_string(), value),
                None => map.remove(entry),
            };
        }

        (Spot::List(by), Some(entry)) => {
            let list = fields
                .entry(field.to_string())
                .or_insert_with(|| Value::Array(Vec::new()));
            let Value::Array(items) = list else {
                return;
            };

            let at = items
                .iter()
                .position(|item| id_of(item, by).as_deref() == Some(entry));
            match (at, value) {
                (Some(at), Some(value)) => items[at] = value,
                (Some(at), None) => {
                    items.remove(at);
                }
                (None, Some(value)) => items.push(value),
                (None, None) => {}
            }
        }
    }
}

const CONTAINERS: [&str; 2] = ["StackPanel", "TabPanel"];

fn panel_name(value: &Value) -> Option<&str> {
    value.get("panel_name")?.as_str()
}

fn children(value: &Value) -> &[Value] {
    value
        .get("children")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn child_names(value: &Value) -> Vec<Option<&str>> {
    children(value).iter().map(panel_name).collect()
}

/// Panels and their nesting, settings aside.
fn same_shape(a: &Value, b: &Value) -> bool {
    let (left, right) = (children(a), children(b));

    panel_name(a) == panel_name(b)
        && left.len() == right.len()
        && left.iter().zip(right).all(|(a, b)| same_shape(a, b))
}

/// The working copy `ours` with what changed from `base` to `theirs`. A value the user left as
/// it was takes the new one, and a value the user changed stays as they set it. A part of the dock the
/// user rearranged stays as the user left it. A part the update rearranged and the user didn't
/// takes the new arrangement, with each panel's settings carried over by its kind and its place
/// among the panels of that kind.
pub(crate) fn merge_dump(base: &Value, ours: &Value, theirs: &Value) -> Value {
    merge(Some(base), Some(ours), Some(theirs)).unwrap_or_else(|| ours.clone())
}

/// What a panel sets where its saved settings leave a key out. The working copy writes every key,
/// so a value an older shipped layout left out looks like the user's own without these.
fn defaults_of(panel: &str) -> Option<&'static Map<String, Value>> {
    static LYRICS: LazyLock<Value> = LazyLock::new(|| {
        // A new panel's defaults differ from what a left out key means, so read them from an
        // empty config.
        let config: rox_panels::lyrics::LyricsConfig =
            serde_json::from_str("{}").unwrap_or_default();

        // Through text, as a saved file is: a Value made straight from an f32 holds other digits.
        let text = serde_json::to_string(&config).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or_default()
    });

    match panel {
        "lyrics" => LYRICS.as_object(),
        _ => None,
    }
}

/// The `info` of a shipped panel with its defaults written out, for the keys both other sides set.
fn filled_info(
    panel: Option<&str>,
    base: Option<&Value>,
    ours: Option<&Value>,
    theirs: Option<&Value>,
) -> Option<Value> {
    let mut info = base?.clone();
    let Some(defaults) = panel.and_then(defaults_of) else {
        return Some(info);
    };

    let sets = |side: Option<&Value>, key: &str| {
        side.and_then(|info| info.get("panel")?.get(key)).is_some()
    };
    if let Some(Value::Object(config)) = info.get_mut("panel") {
        for (key, value) in defaults {
            if !config.contains_key(key) && sets(ours, key) && sets(theirs, key) {
                config.insert(key.clone(), value.clone());
            }
        }
    }

    Some(info)
}

fn merge(base: Option<&Value>, ours: Option<&Value>, theirs: Option<&Value>) -> Option<Value> {
    if ours == base {
        return theirs.cloned();
    }
    if theirs == base || ours == theirs {
        return ours.cloned();
    }

    let (Some(base), Some(ours), Some(theirs)) = (base, ours, theirs) else {
        return ours.cloned();
    };

    let names = [panel_name(base), panel_name(ours), panel_name(theirs)];
    if names.iter().any(Option::is_some) {
        let one_panel = names.iter().all(|name| name.is_some() && *name == names[0]);
        if !one_panel || !same_shape(ours, base) {
            return Some(ours.clone());
        }

        if child_names(base) != child_names(theirs) {
            return Some(carry(base, ours, theirs));
        }
    }

    match (base, ours, theirs) {
        (Value::Object(base), Value::Object(ours), Value::Object(theirs)) => {
            let mut base = base.clone();
            let info = filled_info(
                names[0],
                base.get("info"),
                ours.get("info"),
                theirs.get("info"),
            );
            if let Some(info) = info {
                base.insert("info".into(), info);
            }

            Some(Value::Object(merge_map(&base, ours, theirs)))
        }

        (Value::Array(base), Value::Array(ours), Value::Array(theirs))
            if base.len() == ours.len() && ours.len() == theirs.len() =>
        {
            let merged = base
                .iter()
                .zip(ours)
                .zip(theirs)
                .map(|((base, ours), theirs)| {
                    merge(Some(base), Some(ours), Some(theirs)).unwrap_or(Value::Null)
                })
                .collect();
            Some(Value::Array(merged))
        }

        _ => Some(ours.clone()),
    }
}

/// The new version's keys in its order, then the keys only the working copy has.
fn merge_map(
    base: &Map<String, Value>,
    ours: &Map<String, Value>,
    theirs: &Map<String, Value>,
) -> Map<String, Value> {
    let keys = theirs
        .keys()
        .chain(ours.keys().filter(|key| !theirs.contains_key(*key)));

    let mut out = Map::new();
    for key in keys {
        if let Some(value) = merge(base.get(key), ours.get(key), theirs.get(key)) {
            out.insert(key.clone(), value);
        }
    }

    out
}

/// The new arrangement of a part of the dock, with the user's settings carried into it. A split
/// the update rearranged takes its new sizes, and one it left alone keeps the user's.
fn carry(base: &Value, ours: &Value, theirs: &Value) -> Value {
    let mut out = theirs.clone();

    let container = panel_name(theirs).is_some_and(|name| CONTAINERS.contains(&name));
    if !container {
        merge_info(&mut out, base.get("info"), ours.get("info"));
    }

    let from_base = keyed(children(base));
    let from_ours = keyed(children(ours));
    let mut seen = HashMap::new();
    let mut splits = Vec::new();
    for (was, left) in children(base).iter().zip(children(ours)) {
        pair_splits(was, left, &mut splits);
    }
    if let Some(Value::Array(kids)) = out.get_mut("children") {
        for kid in kids {
            carry_into(kid, &from_base, &from_ours, &mut seen);
            carry_sizes(kid, &splits);
        }
    }

    out
}

/// Every split under `base` with the user's copy of it. The two have the same shape.
fn pair_splits<'a>(base: &'a Value, ours: &'a Value, out: &mut Vec<(&'a Value, &'a Value)>) {
    if panel_name(base) == Some("StackPanel") {
        out.push((base, ours));
    }

    for (was, left) in children(base).iter().zip(children(ours)) {
        pair_splits(was, left, out);
    }
}

/// Gives a split the user's sizes where one split of the old arrangement holds the same panels.
/// Two that do can't be told apart, and take the new sizes.
fn carry_sizes(node: &mut Value, splits: &[(&Value, &Value)]) {
    if panel_name(node) == Some("StackPanel") {
        let mut same = splits.iter().filter(|(was, _)| same_shape(was, node));
        if let (Some((was, left)), None) = (same.next(), same.next()) {
            merge_info(node, was.get("info"), left.get("info"));
        }
    }

    if let Some(Value::Array(kids)) = node.get_mut("children") {
        for kid in kids {
            carry_sizes(kid, splits);
        }
    }
}

fn merge_info(node: &mut Value, base: Option<&Value>, ours: Option<&Value>) {
    let filled = filled_info(panel_name(node), base, ours, node.get("info"));
    let Value::Object(map) = node else {
        return;
    };

    match merge(filled.as_ref(), ours, map.get("info")) {
        Some(info) => map.insert("info".into(), info),
        None => map.remove("info"),
    };
}

type Keyed<'a> = HashMap<(String, usize), &'a Value>;

/// Every panel under `nodes` that isn't a split or a tab strip, by its kind and its place among
/// the panels of that kind, in the order `walk` visits them.
fn keyed(nodes: &[Value]) -> Keyed<'_> {
    let mut seen = HashMap::new();
    let mut out = HashMap::new();
    for node in nodes {
        walk(node, &mut |panel| {
            let name = panel_name(panel).unwrap_or_default().to_string();
            let at = seen.entry(name.clone()).or_insert(0usize);
            out.insert((name, *at), panel);
            *at += 1;
        });
    }

    out
}

/// Pre-order, children ahead of settings, so panels inside a canvas count after the dock's.
fn walk<'a>(value: &'a Value, visit: &mut impl FnMut(&'a Value)) {
    match value {
        Value::Object(map) => {
            if panel_name(value).is_some_and(|name| !CONTAINERS.contains(&name)) {
                visit(value);
            }

            for kid in children(value) {
                walk(kid, visit);
            }

            let mut keys: Vec<&String> = map.keys().filter(|key| *key != "children").collect();
            keys.sort();
            for key in keys {
                walk(&map[key], visit);
            }
        }

        Value::Array(items) => items.iter().for_each(|item| walk(item, visit)),

        _ => {}
    }
}

fn carry_into(node: &mut Value, base: &Keyed, ours: &Keyed, seen: &mut HashMap<String, usize>) {
    let carried = panel_name(node)
        .filter(|name| !CONTAINERS.contains(name))
        .map(str::to_string);

    if let Some(name) = carried {
        let at = seen.entry(name.clone()).or_insert(0);
        let key = (name, *at);
        *at += 1;

        // An update adds a popover with its contents. Counted, they'd take the settings of the
        // user's panels of the same kind.
        if key.0 == "popover" && !base.contains_key(&key) {
            return;
        }

        if let (Some(was), Some(left)) = (base.get(&key), ours.get(&key)) {
            merge_info(node, was.get("info"), left.get("info"));

            if let Some(Value::Array(kids)) = node.get_mut("children") {
                for kid in kids {
                    carry_into(kid, base, ours, seen);
                }
            }

            // The merge took the panels inside its settings along, so they're only counted.
            if let Some(info) = node.get("info") {
                walk(info, &mut |panel| {
                    let name = panel_name(panel).unwrap_or_default().to_string();
                    *seen.entry(name).or_insert(0) += 1;
                });
            }
            return;
        }
    }

    match node {
        Value::Object(map) => {
            if let Some(Value::Array(kids)) = map.get_mut("children") {
                for kid in kids {
                    carry_into(kid, base, ours, seen);
                }
            }

            let mut keys: Vec<String> = map
                .keys()
                .filter(|key| *key != "children")
                .cloned()
                .collect();
            keys.sort();
            for key in keys {
                if let Some(value) = map.get_mut(&key) {
                    carry_into(value, base, ours, seen);
                }
            }
        }

        Value::Array(items) => {
            for item in items {
                carry_into(item, base, ours, seen);
            }
        }

        _ => {}
    }
}

#[cfg(test)]
mod tests;
