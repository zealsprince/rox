use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

use gpui::{App, Entity, Global};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use rox_core::settings;
use rox_library::cue::{PLUGIN_PREFIX, TrackKey};
use rox_plugins::manifest::{ActionDecl, FAVOURITE_FLAG, FavouritesDecl};

use crate::catalog::{Library, LibraryEvent};
use crate::plugin_actions::{self, JobEnd, Started};
use crate::plugins::running;

const BATCH: usize = 20;

const OWED_FILE: &str = "plugin-favourites-owed.json";

#[derive(Default)]
struct Mirror {
    seen: Option<HashSet<i64>>,
    queue: VecDeque<Push>,
    sending: bool,
    owed: Option<Owed>,
}

impl Global for Mirror {}

struct Push {
    source: String,
    action: ActionDecl,
    keys: Vec<String>,
    on: bool,
}

/// Every heart change that hasn't reached its plugin, by source, each key with the side it
/// goes to. A change stays owed until the plugin answers it, across restarts of rox.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Owed(BTreeMap<String, BTreeMap<String, bool>>);

impl Owed {
    fn load(path: &Path) -> Owed {
        std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    fn save(&self, path: &Path) {
        let written = match self.0.is_empty() {
            true => match std::fs::remove_file(path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                _ => Ok(()),
            },
            false => serde_json::to_vec(self)
                .map_err(|e| e.to_string())
                .and_then(|bytes| std::fs::write(path, bytes).map_err(|e| e.to_string())),
        };

        if let Err(e) = written {
            log::warn!("plugin favourites: saving {OWED_FILE} failed: {e}");
        }
    }

    fn owe(&mut self, source: &str, keys: &[String], on: bool) {
        let owed = self.0.entry(source.to_string()).or_default();
        owed.extend(keys.iter().map(|key| (key.clone(), on)));
    }

    /// Only a key still owed this call's side is paid. One owed the other side stays.
    fn paid(&mut self, source: &str, keys: &[String], on: bool) {
        let Some(owed) = self.0.get_mut(source) else {
            return;
        };

        for key in keys {
            if owed.get(key) == Some(&on) {
                owed.remove(key);
            }
        }
        if owed.is_empty() {
            self.0.remove(source);
        }
    }

    fn owed(&self, source: &str) -> [(bool, Vec<String>); 2] {
        let side = |on: bool| -> Vec<String> {
            self.0
                .get(source)
                .into_iter()
                .flatten()
                .filter(|(_, owed)| **owed == on)
                .map(|(key, _)| key.clone())
                .collect()
        };

        [(true, side(true)), (false, side(false))]
    }

    fn forget(&mut self, source: &str) {
        self.0.remove(source);
    }
}

fn owed_path() -> PathBuf {
    settings::data_dir().join(OWED_FILE)
}

fn owed(cx: &mut App) -> &mut Owed {
    cx.default_global::<Mirror>()
        .owed
        .get_or_insert_with(|| Owed::load(&owed_path()))
}

pub fn follow(library: &Entity<Library>, cx: &mut App) {
    App::subscribe(cx, library, |library, event, cx| match event {
        LibraryEvent::PlaylistsChanged => mirror(&library, cx),
        LibraryEvent::Updated => seed(&library, cx),
        _ => {}
    })
    .detach();
}

pub fn set_enabled(library: &Entity<Library>, on: bool, cx: &mut App) {
    settings::set_plugin_favourites(on, cx);

    plugin_actions::bump_flags();
    seed(library, cx);

    if !on {
        cx.default_global::<Mirror>().queue.clear();

        let owed = owed(cx);
        *owed = Owed::default();
        owed.save(&owed_path());
    }
}

/// Sends what the plugin is owed. Called once its host is up.
pub fn resend(source: &str, cx: &mut App) {
    if !settings::plugin_favourites() {
        return;
    }

    let due = owed(cx).owed(source);

    for (on, keys) in due {
        if keys.is_empty() {
            continue;
        }

        match action(source, on) {
            Some(action) => push(source, &action, &keys, on, cx),
            None => {
                let owed = owed(cx);
                owed.forget(source);
                owed.save(&owed_path());
            }
        }
    }

    drain(cx);
}

pub fn absorb(library: &Entity<Library>, cx: &mut App) {
    seed(library, cx);
}

pub fn remote(key: &TrackKey) -> Option<bool> {
    if !settings::plugin_favourites() || !key.source.starts_with(PLUGIN_PREFIX) {
        return None;
    }

    declared(&key.source)?;
    let flags = plugin_actions::flags_for(&key.source, key.path.to_str()?)?;

    Some(flags.iter().any(|flag| flag == FAVOURITE_FLAG))
}

pub fn toggle(library: &Entity<Library>, id: i64, cx: &mut App) {
    let (local, key) = {
        let library = library.read(cx);
        let key = library
            .keys_for(&[id])
            .ok()
            .and_then(|keys| keys.into_iter().next());
        (library.is_favourite(id), key)
    };

    if local && let Some(key) = key.filter(|key| remote(key) == Some(false)) {
        queue(&[key], true, cx);
        return;
    }

    library.update(cx, |library, cx| library.set_favourites(&[id], !local, cx));
}

fn seed(library: &Entity<Library>, cx: &mut App) {
    let seen = settings::plugin_favourites().then(|| library.read(cx).favourite_ids());
    cx.default_global::<Mirror>().seen = seen;
}

fn mirror(library: &Entity<Library>, cx: &mut App) {
    if !settings::plugin_favourites() {
        cx.default_global::<Mirror>().seen = None;
        return;
    }

    let now = library.read(cx).favourite_ids();
    let Some(before) = cx.default_global::<Mirror>().seen.replace(now.clone()) else {
        return;
    };

    let added: Vec<i64> = now.difference(&before).copied().collect();
    let removed: Vec<i64> = before.difference(&now).copied().collect();

    for (ids, on) in [(added, true), (removed, false)] {
        if ids.is_empty() {
            continue;
        }

        let keys = library.read(cx).keys_for(&ids).unwrap_or_default();
        queue(&keys, on, cx);
    }
}

fn queue(keys: &[TrackKey], on: bool, cx: &mut App) {
    let mut by_source: HashMap<&str, Vec<String>> = HashMap::new();
    for key in keys {
        if !key.source.starts_with(PLUGIN_PREFIX) || remote(key) == Some(on) {
            continue;
        }

        if let Some(path) = key.path.to_str() {
            by_source
                .entry(&key.source)
                .or_default()
                .push(path.to_string());
        }
    }

    for (source, keys) in by_source {
        let running = running(source).is_some();
        let action = action(source, on);

        // A plugin that's down may still declare favourites once it's back, so its change waits.
        if running && action.is_none() {
            continue;
        }

        let owed = owed(cx);
        owed.owe(source, &keys, on);
        owed.save(&owed_path());

        if let Some(action) = action {
            push(source, &action, &keys, on, cx);
        }
    }

    drain(cx);
}

fn push(source: &str, action: &ActionDecl, keys: &[String], on: bool, cx: &mut App) {
    let mirror = cx.default_global::<Mirror>();

    for chunk in keys.chunks(BATCH) {
        mirror.queue.push_back(Push {
            source: source.to_string(),
            action: action.clone(),
            keys: chunk.to_vec(),
            on,
        });
    }
}

fn drain(cx: &mut App) {
    let mirror = cx.default_global::<Mirror>();
    if mirror.sending {
        return;
    }
    let Some(push) = mirror.queue.pop_front() else {
        return;
    };
    mirror.sending = true;

    let task = plugin_actions::run(
        &push.source,
        &push.action,
        push.keys.clone(),
        Value::Null,
        cx,
    );
    let Push {
        source, keys, on, ..
    } = push;

    cx.spawn(async move |cx| {
        let failed = match task.await {
            Ok(Started::Done(_)) => None,

            Ok(Started::Job(job)) => {
                let Ok(watch) = cx.update(|cx| plugin_actions::watch(job, cx)) else {
                    return;
                };

                match watch.await {
                    JobEnd::Failed(e) => Some(e),
                    JobEnd::Finished(_) | JobEnd::Stopped => None,
                }
            }

            Err(e) => Some(e),
        };

        if let Some(e) = &failed {
            log::warn!("{source}: syncing favourites: {e}");
        }

        cx.update(|cx| {
            if failed.is_none() {
                let owed = owed(cx);
                owed.paid(&source, &keys, on);
                owed.save(&owed_path());
            }

            cx.default_global::<Mirror>().sending = false;
            cx.refresh_windows();
            drain(cx);
        })
        .ok();
    })
    .detach();
}

fn declared(source: &str) -> Option<FavouritesDecl> {
    let running = running(source)?;
    let cap = running.host.manifest().capabilities.source.as_ref()?;

    cap.favourites.clone()
}

fn action(source: &str, on: bool) -> Option<ActionDecl> {
    let declared = declared(source)?;
    let id = match on {
        true => declared.add,
        false => declared.remove,
    };

    plugin_actions::actions(source)
        .into_iter()
        .find(|action| action.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEMO: &str = "plugin:demo";

    fn keys(keys: &[&str]) -> Vec<String> {
        keys.iter().map(|key| key.to_string()).collect()
    }

    #[test]
    fn a_change_stays_owed_until_its_side_is_answered() {
        let mut owed = Owed::default();
        owed.owe(DEMO, &keys(&["a", "b"]), true);
        owed.owe(DEMO, &keys(&["c"]), false);
        assert_eq!(
            owed.owed(DEMO),
            [(true, keys(&["a", "b"])), (false, keys(&["c"]))]
        );

        owed.owe(DEMO, &keys(&["b"]), false);
        owed.paid(DEMO, &keys(&["a", "b"]), true);
        assert_eq!(
            owed.owed(DEMO),
            [(true, keys(&[])), (false, keys(&["b", "c"]))],
            "b was taken back before the add was answered, so the removal is still owed"
        );

        owed.paid(DEMO, &keys(&["b", "c"]), false);
        assert_eq!(owed, Owed::default());
    }

    #[test]
    fn what_is_owed_outlives_the_process() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join(OWED_FILE);
        assert_eq!(Owed::load(&path), Owed::default());

        let mut owed = Owed::default();
        owed.owe(DEMO, &keys(&["a"]), true);
        owed.owe("plugin:other", &keys(&["x"]), false);
        owed.save(&path);
        assert_eq!(Owed::load(&path), owed);

        owed.forget(DEMO);
        owed.paid("plugin:other", &keys(&["x"]), false);
        owed.save(&path);
        assert!(!path.exists(), "nothing owed leaves no file");
    }
}
