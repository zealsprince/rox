use std::collections::{HashMap, HashSet, VecDeque};

use gpui::{App, Entity, Global};
use serde_json::Value;

use rox_core::settings;
use rox_library::cue::{PLUGIN_PREFIX, TrackKey};
use rox_plugins::manifest::{ActionDecl, FAVOURITE_FLAG, FavouritesDecl};

use crate::catalog::{Library, LibraryEvent};
use crate::plugin_actions::{self, JobEnd, Started};
use crate::plugins::running;

const BATCH: usize = 20;

#[derive(Default)]
struct Mirror {
    seen: Option<HashSet<i64>>,
    queue: VecDeque<Push>,
    sending: bool,
}

impl Global for Mirror {}

struct Push {
    source: String,
    action: ActionDecl,
    keys: Vec<String>,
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
    }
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

    let mirror = cx.default_global::<Mirror>();
    for (source, keys) in by_source {
        let Some(action) = action(source, on) else {
            continue;
        };

        for chunk in keys.chunks(BATCH) {
            mirror.queue.push_back(Push {
                source: source.to_string(),
                action: action.clone(),
                keys: chunk.to_vec(),
            });
        }
    }

    drain(cx);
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

    let task = plugin_actions::run(&push.source, &push.action, push.keys, Value::Null, cx);
    let source = push.source;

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

        if let Some(e) = failed {
            log::warn!("{source}: syncing favourites: {e}");
        }

        cx.update(|cx| {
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
