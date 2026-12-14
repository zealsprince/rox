//! Brings a live look applied from a shipped workspace up to that workspace's current layouts.
//! A shipped layout the look lacks is added. A saved layout still exactly as some version of rox
//! shipped it takes the current version, and its working copy takes the current version's
//! changes wherever the user left the old value. A saved layout matching no version that shipped
//! was changed by the user and stays as it is, working copy and all.
//!
//! Every version that ever shipped is known by fingerprint from `shipped_history.json`, built
//! from the git history of the shipped files. The base for a working copy is the user's own
//! saved layout, which is that old version byte for byte, so no old dump is carried in the
//! binary. Nothing here touches a look's palettes, shaders, files or appearance.

use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use rox_core::settings::assets::sha256_hex;
use rox_core::settings::{LayoutSize, LookState, NamedLayout, WorkspaceBundle};

/// Oldest first, per shipped workspace by its bundle name.
pub(crate) type History = BTreeMap<String, Vec<Revision>>;

/// One version of a shipped workspace's layouts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Revision {
    pub(crate) print: String,
    /// Each layout's name and fingerprint, in the workspace's order.
    pub(crate) layouts: Vec<(String, String)>,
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
}

pub(crate) fn history() -> &'static History {
    static PARSED: LazyLock<History> = LazyLock::new(|| {
        serde_json::from_str(include_str!("shipped_history.json")).unwrap_or_else(|e| {
            log::warn!("workspace: the shipped layout history doesn't read: {e}");
            History::new()
        })
    });

    &PARSED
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

/// A layout's dump and window size together: turning the size off is a change like any other.
pub(crate) fn layout_print(dump: &Value, size: Option<LayoutSize>) -> String {
    let size = size.map(|size| [size.width, size.height]);
    print_of(&serde_json::json!({ "dump": dump, "size": size }))
}

pub(crate) fn revision_of(layouts: &[NamedLayout]) -> Revision {
    let layouts: Vec<(String, String)> = layouts
        .iter()
        .map(|layout| (layout.name.clone(), layout_print(&layout.dump, layout.size)))
        .collect();
    let print = print_of(&serde_json::to_value(&layouts).unwrap_or_default());

    Revision { print, layouts }
}

/// What a refresh changed, by layout name, for the log.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Refreshed {
    pub(crate) added: Vec<String>,
    pub(crate) replaced: Vec<String>,
    pub(crate) kept: Vec<String>,
}

impl Refreshed {
    pub(crate) fn changed(&self) -> bool {
        !self.added.is_empty() || !self.replaced.is_empty()
    }
}

/// `taken` is the print of the version the look last took, when a refresh ran before. A layout
/// that version had and the look lacks was deleted by the user, and stays deleted.
pub(crate) fn refresh(
    look: &mut LookState,
    shipped: &WorkspaceBundle,
    past: &[Revision],
    taken: Option<&str>,
) -> Refreshed {
    let current = revision_of(&shipped.layouts);
    let mut known = past.to_vec();
    if known.last() != Some(&current) {
        known.push(current);
    }

    let had = taken
        .and_then(|print| known.iter().find(|revision| revision.print == print))
        .or_else(|| earliest_held(look, &known));

    let mut done = Refreshed::default();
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
        let print = layout_print(&saved.dump, saved.size);
        if print == layout_print(&layout.dump, layout.size) {
            continue;
        }

        if !known.iter().any(|revision| revision.holds_as(name, &print)) {
            done.kept.push(name.to_string());
            continue;
        }

        let base = std::mem::replace(&mut look.bundle.layouts[at], layout.clone()).dump;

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

    done
}

/// The oldest version the look can have come from. Each unchanged layout names the versions
/// that shipped it as it is, and the look came from one that shipped all of them, so no earlier
/// than the latest of their first appearances.
fn earliest_held<'a>(look: &LookState, known: &'a [Revision]) -> Option<&'a Revision> {
    look.bundle
        .layouts
        .iter()
        .filter_map(|layout| {
            let print = layout_print(&layout.dump, layout.size);
            known
                .iter()
                .position(|revision| revision.holds_as(&layout.name, &print))
        })
        .max()
        .map(|at| &known[at])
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
            Some(Value::Object(merge_map(base, ours, theirs)))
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

/// The new arrangement of a part of the dock, with the user's settings carried into it. A
/// split's sizes belong to the old arrangement, so the new one's stand.
fn carry(base: &Value, ours: &Value, theirs: &Value) -> Value {
    let mut out = theirs.clone();

    let container = panel_name(theirs).is_some_and(|name| CONTAINERS.contains(&name));
    if !container {
        merge_info(&mut out, base.get("info"), ours.get("info"));
    }

    let from_base = keyed(children(base));
    let from_ours = keyed(children(ours));
    let mut seen = HashMap::new();
    if let Some(Value::Array(kids)) = out.get_mut("children") {
        for kid in kids {
            carry_into(kid, &from_base, &from_ours, &mut seen);
        }
    }

    out
}

fn merge_info(node: &mut Value, base: Option<&Value>, ours: Option<&Value>) {
    let Value::Object(map) = node else {
        return;
    };

    match merge(base, ours, map.get("info")) {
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
