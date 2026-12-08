use std::collections::BTreeMap;

use gpui::{App, Entity, Task};
use rox_core::settings::{Settings, SyncedCollection};
use rox_library::cue::PLUGIN_PREFIX;
use rox_library::members::{self, Holds, InLibrary};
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
    let holds = held(library, ids);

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

fn held(library: &Library, ids: &[i64]) -> Holds {
    // Rows the projection knows are local or radio skip the database altogether.
    let ids = library.plugin_ids(ids);
    if ids.is_empty() {
        return Holds::default();
    }

    let db = library.db_path();
    if !db.exists() {
        return Holds::default();
    }

    store::open(&db)
        .and_then(|conn| members::holds(&conn, &ids))
        .unwrap_or_else(|e| {
            log::warn!("plugin rows: reading what holds {} rows: {e}", ids.len());
            Holds::default()
        })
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

#[cfg(test)]
mod tests {
    use std::path::Path;

    use rox_library::cue::{self, TrackKey};
    use rox_library::members::{self, PluginTrack};
    use rox_library::rusqlite::params;
    use rox_library::{stations, store};

    use super::*;

    const DEMO: &str = "plugin:demo";

    // What the track menu read before the projection filter and the set-based reads, kept to
    // hold the new path to the same answers.
    fn held_by_row(library: &Library, ids: &[i64]) -> Holds {
        let conn = store::open(&library.db_path()).unwrap();
        members::holds(&conn, ids).unwrap()
    }

    fn keys_by_row(library: &Library, ids: &[i64]) -> Vec<TrackKey> {
        let conn = store::open(&library.db_path()).unwrap();
        ids.iter()
            .filter_map(|&id| {
                let key = store::key_for_id(&conn, id).unwrap()?;
                let sub = library.sub_for_id(id);
                Some(TrackKey { sub, ..key })
            })
            .filter(|key| &*key.source != rox_library::unknown::SOURCE)
            .collect()
    }

    fn track(key: &str) -> PluginTrack {
        PluginTrack {
            key: key.to_string(),
            title: key.to_uppercase(),
            ..PluginTrack::default()
        }
    }

    fn seed(db: &Path) {
        let mut conn = store::open(db).unwrap();
        store::init_schema(&conn).unwrap();

        for i in 0..40 {
            conn.execute(
                "INSERT INTO tracks (source, path, title, artist, album, genre, year, track_no,
                                     duration_ms, size, mtime)
                 VALUES (?1, ?2, '', '', '', '', 0, 0, 0, 0, 0)",
                params![cue::LOCAL, format!("/m/{i}.flac")],
            )
            .unwrap();
        }

        members::save(&mut conn, DEMO, &[track("a"), track("both")]).unwrap();
        members::set_collection(&mut conn, DEMO, "mix", &[track("b"), track("both")]).unwrap();
        members::set_collection(&mut conn, DEMO, "liked", &[track("both")]).unwrap();
        members::pick(&mut conn, DEMO, &[track("picked")]).unwrap();
        stations::put(
            &mut conn,
            &[stations::Station {
                url: "http://s".into(),
                name: "S".into(),
                genre: String::new(),
            }],
        )
        .unwrap();
    }

    fn ids(db: &Path, source: &str) -> Vec<i64> {
        let conn = store::open(db).unwrap();
        let mut stmt = conn
            .prepare("SELECT id FROM tracks WHERE source = ?1 ORDER BY id")
            .unwrap();
        stmt.query_map([source], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    #[test]
    fn the_track_menu_reads_the_same_rows_for_any_selection() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("library.db");
        seed(&db);
        let library = &Library::loaded_at(db.clone());

        let local = ids(&db, cue::LOCAL);
        let plugin = ids(&db, DEMO);
        let station = ids(&db, stations::SOURCE);
        let mut mixed = local.clone();
        mixed.splice(5..5, plugin.iter().rev().copied());
        mixed.extend(&station);
        mixed.extend([plugin[0], -1]);

        for selection in [&[][..], &local[..1], &local, &plugin, &mixed] {
            assert_eq!(held(library, selection), held_by_row(library, selection));
            assert_eq!(
                library.keys_for(selection).unwrap(),
                keys_by_row(library, selection)
            );

            // The menu's two plugin checks: any plugin row at all, and every row from one.
            let any_plugin =
                |keys: Vec<TrackKey>| keys.iter().any(|key| key.origin() == cue::Origin::Plugin);
            let one_plugin = |keys: Vec<TrackKey>| {
                let first = keys.first().map(|key| key.source.clone());
                first.is_some_and(|first| {
                    keys.iter()
                        .all(|key| key.origin() == cue::Origin::Plugin && key.source == first)
                })
            };
            let before = keys_by_row(library, selection);
            assert_eq!(
                library.any_plugin(selection)
                    || any_plugin(library.keys_for(&library.plugin_ids(selection)).unwrap()),
                any_plugin(before.clone()),
            );
            assert_eq!(
                library.plugin_ids(selection).len() == selection.len()
                    && one_plugin(library.keys_for(selection).unwrap()),
                one_plugin(before),
            );
        }

        assert!(library.plugin_ids(&local).is_empty());
        assert!(
            library.any_plugin(&plugin),
            "the projection answers for the plugin rows"
        );
        assert_eq!(held(library, &mixed).kept.len(), 2);
        assert_eq!(held(library, &mixed).saved.len(), 2);
    }
}
