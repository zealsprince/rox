//! Changes rox couldn't write because the file on disk doesn't parse, most likely someone's save
//! in progress. Each is the difference rox made to one shard, so it lands on whatever the user
//! saves, not on the text rox last read. It waits beside the file as `<name>.held.json`, which
//! keeps it through a quit or a crash.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{AccountsState, LookState, PresetsState, SessionState, Settings, WindowsState};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Patch {
    Set(Value),
    Remove,
    Inside(BTreeMap<String, Patch>),
}

/// None when nothing changed. Objects are compared key by key, so a change to one field leaves
/// the user's edits to its neighbours alone.
pub(crate) fn diff(before: &Value, after: &Value) -> Option<Patch> {
    if before == after {
        return None;
    }

    let (Value::Object(before), Value::Object(after)) = (before, after) else {
        return Some(Patch::Set(after.clone()));
    };

    let mut keys = BTreeMap::new();
    for (key, now) in after {
        let change = match before.get(key) {
            Some(was) => diff(was, now),
            None => Some(Patch::Set(now.clone())),
        };
        if let Some(change) = change {
            keys.insert(key.clone(), change);
        }
    }
    for key in before.keys().filter(|key| !after.contains_key(*key)) {
        keys.insert(key.clone(), Patch::Remove);
    }

    Some(Patch::Inside(keys))
}

/// The newer change wins where both touch the same value.
pub(crate) fn merge(older: Patch, newer: Patch) -> Patch {
    match (older, newer) {
        (Patch::Inside(mut keys), Patch::Inside(newer)) => {
            for (key, change) in newer {
                let merged = match keys.remove(&key) {
                    Some(was) => merge(was, change),
                    None => change,
                };
                keys.insert(key, merged);
            }
            Patch::Inside(keys)
        }

        (_, newer) => newer,
    }
}

pub(crate) fn apply(value: &mut Value, patch: &Patch) {
    match patch {
        Patch::Set(new) => *value = new.clone(),

        // Only a key can be removed, which its object does below.
        Patch::Remove => {}

        Patch::Inside(keys) => {
            if !value.is_object() {
                *value = Value::Object(Default::default());
            }
            let Value::Object(map) = value else {
                return;
            };

            for (key, change) in keys {
                match change {
                    Patch::Remove => {
                        map.remove(key);
                    }
                    change => apply(map.entry(key.clone()).or_insert(Value::Null), change),
                }
            }
        }
    }
}

/// Writes only what changed between `was` and `now`, so a save keeps the file's own value for
/// everything it didn't touch, a hand edit included.
pub fn lay_changes<T: Clone + Serialize + DeserializeOwned>(file: &mut T, was: &T, now: &T) {
    let value = |held: &T| serde_json::to_value(held).unwrap_or_default();
    let (was, now_value) = (value(was), value(now));
    if was == now_value {
        return;
    }

    let mut laid = value(file);
    lay(&mut laid, &was, &now_value);
    *file = serde_json::from_value(laid).unwrap_or_else(|_| now.clone());
}

/// Unlike `apply`, a value that isn't an object in the file takes the whole of `now`: a frame
/// knob prints as one number while its sides match, and one side laid on that would lose three.
fn lay(file: &mut Value, was: &Value, now: &Value) {
    if was == now {
        return;
    }

    let (Value::Object(file), Value::Object(was), Value::Object(now)) = (&mut *file, was, now)
    else {
        *file = now.clone();
        return;
    };

    for (key, value) in now {
        match (file.get_mut(key), was.get(key)) {
            (Some(held), Some(was)) => lay(held, was, value),
            (_, was) if was != Some(value) => {
                file.insert(key.clone(), value.clone());
            }
            _ => {}
        }
    }
    for key in was.keys().filter(|key| !now.contains_key(*key)) {
        file.remove(key);
    }
}

/// Where a shard's held change waits.
pub(crate) fn sidecar(path: &Path) -> PathBuf {
    path.with_extension("held.json")
}

pub(crate) fn read_sidecar(path: &Path) -> Option<Patch> {
    let text = std::fs::read_to_string(sidecar(path)).ok()?;

    match serde_json::from_str(&text) {
        Ok(patch) => Some(patch),
        Err(e) => {
            log::warn!("settings: {} doesn't read: {e}", sidecar(path).display());
            None
        }
    }
}

pub(crate) fn write_sidecar(path: &Path, patch: &Patch) {
    let held = sidecar(path);
    let written = serde_json::to_string_pretty(patch)
        .map_err(std::io::Error::other)
        .and_then(|text| rox_package::fresh::write_synced(&held, &text));

    if let Err(e) = written {
        log::warn!("settings: keeping a held change in {}: {e}", held.display());
    }
}

pub(crate) fn remove_sidecar(path: &Path) {
    let held = sidecar(path);

    match std::fs::remove_file(&held) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => log::warn!("settings: removing {}: {e}", held.display()),
    }
}

/// One shard of `settings` as the file writes it, in `Shards` order.
pub(crate) fn shard(settings: &Settings, index: usize) -> Value {
    let value = match index {
        0 => serde_json::to_value(settings),
        1 => serde_json::to_value(&settings.look),
        2 => serde_json::to_value(&settings.windows),
        3 => serde_json::to_value(&settings.session),
        4 => serde_json::to_value(&settings.accounts),
        _ => serde_json::to_value(&settings.presets),
    };
    value.unwrap_or_default()
}

/// A held change laid over one shard. A change that no longer fits the shard's shape is dropped
/// rather than reset the shard.
pub(crate) fn overlay(settings: &mut Settings, index: usize, patch: &Patch) {
    let mut value = shard(settings, index);
    apply(&mut value, patch);

    let laid = match index {
        0 => serde_json::from_value::<Settings>(value).map(|mut core| {
            core.look = std::mem::take(&mut settings.look);
            core.windows = std::mem::take(&mut settings.windows);
            core.session = std::mem::take(&mut settings.session);
            core.accounts = std::mem::take(&mut settings.accounts);
            core.presets = std::mem::take(&mut settings.presets);
            core.migrated = settings.migrated;
            *settings = core;
        }),
        1 => serde_json::from_value::<LookState>(value).map(|look| settings.look = look),
        2 => serde_json::from_value::<WindowsState>(value).map(|w| settings.windows = w),
        3 => serde_json::from_value::<SessionState>(value).map(|s| settings.session = s),
        4 => serde_json::from_value::<AccountsState>(value).map(|a| settings.accounts = a),
        _ => serde_json::from_value::<PresetsState>(value).map(|p| settings.presets = p),
    };

    if let Err(e) = laid {
        log::warn!("settings: a held change no longer fits, dropping it: {e}");
    }
}

#[cfg(test)]
mod tests {
    use rox_design::palette;
    use serde_json::json;

    use super::*;

    #[test]
    fn a_change_lands_on_the_neighbours_someone_else_edited() {
        let before = json!({ "a": 1, "eq": { "on": false, "gain": 0.0 } });
        let ours = json!({ "a": 1, "eq": { "on": true, "gain": 0.0 } });
        let patch = diff(&before, &ours).unwrap();

        let mut theirs = json!({ "a": 2, "eq": { "on": false, "gain": 3.0 } });
        apply(&mut theirs, &patch);

        assert_eq!(theirs, json!({ "a": 2, "eq": { "on": true, "gain": 3.0 } }));
    }

    #[test]
    fn a_removed_key_stays_removed_and_null_is_a_value() {
        let patch = diff(&json!({ "gone": 1, "kept": 1 }), &json!({ "kept": null })).unwrap();

        let mut theirs = json!({ "gone": 5, "kept": 5, "theirs": 5 });
        apply(&mut theirs, &patch);

        assert_eq!(theirs, json!({ "kept": null, "theirs": 5 }));
    }

    #[test]
    fn the_newer_change_wins_and_both_are_kept() {
        let first = diff(&json!({ "a": 0, "b": 0 }), &json!({ "a": 1, "b": 0 })).unwrap();
        let second = diff(&json!({ "a": 1, "b": 0 }), &json!({ "a": 2, "b": 3 })).unwrap();

        let mut value = json!({ "a": 0, "b": 0, "c": 9 });
        apply(&mut value, &merge(first, second));

        assert_eq!(value, json!({ "a": 2, "b": 3, "c": 9 }));
    }

    #[test]
    fn nothing_changed_is_no_patch() {
        assert_eq!(diff(&json!({ "a": [1, 2] }), &json!({ "a": [1, 2] })), None);
    }

    #[test]
    fn a_patch_survives_its_sidecar() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        let patch = diff(&json!({ "a": 1 }), &json!({ "a": 2, "b": null })).unwrap();

        write_sidecar(&path, &patch);
        assert_eq!(read_sidecar(&path), Some(patch));

        remove_sidecar(&path);
        assert_eq!(read_sidecar(&path), None);
    }

    #[test]
    fn a_save_lays_down_only_what_it_changed() {
        #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
        #[serde(default)]
        struct Page {
            opacity: f32,
            size: f32,
            #[serde(skip_serializing_if = "Option::is_none")]
            name: Option<String>,
        }
        let page = |opacity, size, name: Option<&str>| Page {
            opacity,
            size,
            name: name.map(str::to_string),
        };

        // The size was edited in the file while the page moved its opacity and cleared its name.
        let mut file = page(0.6, 20.0, Some("old"));
        lay_changes(
            &mut file,
            &page(0.6, 16.0, Some("old")),
            &page(0.7, 16.0, None),
        );
        assert_eq!(file, page(0.7, 20.0, None));

        let sides = |top, left| palette::Sides {
            top,
            left,
            ..palette::Sides::all(5.0)
        };
        let mut linked = palette::Sides::all(8.0);
        lay_changes(&mut linked, &sides(1.0, 2.0), &sides(1.0, 3.0));
        assert_eq!(linked, sides(1.0, 3.0), "the file holds one number");

        let mut absent: Option<Page> = None;
        lay_changes(&mut absent, &None, &Some(page(0.7, 16.0, None)));
        assert_eq!(absent, Some(page(0.7, 16.0, None)));
    }

    #[test]
    fn a_core_change_keeps_the_other_shards() {
        let mut settings = Settings::default();
        settings.session.volume = 0.25;
        let patch = diff(&json!({}), &json!({ "fold_case": true })).unwrap();

        overlay(&mut settings, 0, &patch);

        assert!(settings.fold_case);
        assert_eq!(settings.session.volume, 0.25);
    }
}
