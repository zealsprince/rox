use std::collections::BTreeMap;

use gpui::{App, Entity, Task};
use rox_core::settings::{Settings, SyncedCollection};
use rox_library::cue::PLUGIN_PREFIX;
use rox_library::members::{self, InLibrary};
use rox_library::store;
use rox_plugins::Kind;

use crate::catalog::Library;
use crate::plugins;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    pub source: String,
    pub id: String,
    pub title: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Removable {
    pub saved: Vec<(String, Vec<String>)>,
    pub kept: Vec<Kept>,
}

impl Removable {
    pub fn is_empty(&self) -> bool {
        self.saved.is_empty() && self.kept.is_empty()
    }
}

pub fn removable(library: &Library, ids: &[i64]) -> Removable {
    if ids.is_empty() {
        return Removable::default();
    }

    let db = library.db_path();
    if !db.exists() {
        return Removable::default();
    }

    let holds = match store::open(&db).and_then(|conn| members::holds(&conn, ids)) {
        Ok(holds) => holds,
        Err(e) => {
            log::warn!("plugin rows: reading what holds {} rows: {e}", ids.len());
            return Removable::default();
        }
    };

    let mut saved: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (source, path) in holds.saved {
        saved.entry(source).or_default().push(path);
    }

    let records = match holds.kept.is_empty() {
        true => Vec::new(),
        false => Settings::load().accounts.plugins,
    };
    let kept = holds
        .kept
        .into_iter()
        .map(|(source, id)| {
            let title = records
                .iter()
                .filter(|record| record.kind == Kind::Plugin)
                .filter(|record| source.strip_prefix(PLUGIN_PREFIX) == Some(record.id.as_str()))
                .flat_map(|record| record.synced.iter())
                .find(|collection| collection.id == id)
                .map(|collection| collection.title.clone())
                .filter(|title| !title.is_empty())
                .unwrap_or_else(|| id.clone());

            Kept { source, id, title }
        })
        .collect();

    Removable {
        saved: saved.into_iter().collect(),
        kept,
    }
}

pub fn remove(
    library: Entity<Library>,
    saved: Vec<(String, Vec<String>)>,
    cx: &mut App,
) -> Task<Result<usize, String>> {
    let writes: Vec<_> = saved
        .into_iter()
        .map(|(source, paths)| plugins::unsave(library.clone(), &source, paths, cx))
        .collect();

    cx.spawn(async move |_| {
        let mut gone = 0;
        for write in writes {
            gone += write.await?;
        }

        Ok(gone)
    })
}

pub fn stop_keeping(
    library: Entity<Library>,
    kept: &Kept,
    cx: &mut App,
) -> Task<Result<usize, String>> {
    let collection = SyncedCollection {
        id: kept.id.clone(),
        title: kept.title.clone(),
        ..SyncedCollection::default()
    };

    plugins::set_synced(library, &kept.source, collection, false, cx)
}

pub fn in_library(library: &Library, source: &str) -> InLibrary {
    let db = library.db_path();
    if !db.exists() {
        return InLibrary::default();
    }

    store::open(&db)
        .and_then(|conn| members::in_library(&conn, source))
        .inspect_err(|e| log::warn!("{source}: counting its library rows: {e}"))
        .unwrap_or_default()
}
