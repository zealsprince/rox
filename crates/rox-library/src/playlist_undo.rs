use rusqlite::{Connection, OptionalExtension, Transaction};

use crate::playlist_folders::{self, Deleted, Item};

#[derive(Clone, Debug, PartialEq)]
pub struct MemberRow {
    pub id: i64,
    pub playlist_id: i64,
    pub track_id: i64,
    pub position: i64,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub path: String,
    pub source: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub member: i64,
    pub playlist_id: i64,
    pub position: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Insert(Vec<MemberRow>),
    Delete(Vec<i64>),
    Place(Vec<Placement>),
    Rename { playlist_id: i64, name: String },
    File { item: Item, folder: Option<i64> },
    RenameFolder { id: i64, name: String },
    DeleteFolder(i64),
    RestoreFolder(Deleted),
}

impl Change {
    /// The playlists the change edits. Filing one isn't an edit: it would stamp the playlist
    /// and send it to its service.
    fn playlists(&self) -> Vec<i64> {
        match self {
            Change::Insert(rows) => rows.iter().map(|row| row.playlist_id).collect(),
            Change::Delete(_) => Vec::new(),
            Change::Place(places) => places.iter().map(|place| place.playlist_id).collect(),
            Change::Rename { playlist_id, .. } => vec![*playlist_id],

            Change::File { .. }
            | Change::RenameFolder { .. }
            | Change::DeleteFolder(_)
            | Change::RestoreFolder(_) => Vec::new(),
        }
    }

    fn files(&self, playlist_id: i64) -> bool {
        matches!(self, Change::File { item, .. } if *item == Item::Playlist(playlist_id))
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Step {
    changes: Vec<Change>,
}

impl Step {
    pub fn new(changes: Vec<Change>) -> Step {
        Step { changes }
    }

    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    pub fn then(mut self, older: Step) -> Step {
        self.changes.extend(older.changes);
        self
    }

    pub fn touches(&self, playlist_id: i64) -> bool {
        self.changes
            .iter()
            .any(|change| change.playlists().contains(&playlist_id))
    }

    /// Whether the step edits the playlist or moves it to a folder. Restoring a folder that
    /// held it doesn't count: that goes ahead without the playlist once it's deleted.
    pub fn names(&self, playlist_id: i64) -> bool {
        self.touches(playlist_id) || self.changes.iter().any(|change| change.files(playlist_id))
    }

    /// The playlists the step renames and those whose members it changes, as they stand. A
    /// deleted member is found in the playlist it's still in.
    pub fn touched(&self, conn: &Connection) -> rusqlite::Result<(Vec<i64>, Vec<i64>)> {
        let mut renamed = Vec::new();
        let mut membered = Vec::new();

        for change in &self.changes {
            match change {
                Change::Rename { playlist_id, .. } => renamed.push(*playlist_id),

                Change::Delete(members) => {
                    membered.extend(rows(conn, members)?.iter().map(|row| row.playlist_id));
                }

                Change::Place(places) => {
                    let members: Vec<i64> = places.iter().map(|place| place.member).collect();
                    membered.extend(rows(conn, &members)?.iter().map(|row| row.playlist_id));
                    membered.extend(change.playlists());
                }

                Change::Insert(_) => membered.extend(change.playlists()),

                Change::File { .. }
                | Change::RenameFolder { .. }
                | Change::DeleteFolder(_)
                | Change::RestoreFolder(_) => {}
            }
        }

        renamed.sort_unstable();
        renamed.dedup();
        membered.sort_unstable();
        membered.dedup();

        Ok((renamed, membered))
    }
}

pub fn rows(conn: &Connection, members: &[i64]) -> rusqlite::Result<Vec<MemberRow>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, playlist_id, track_id, position, title, artist, album, path, source
         FROM playlist_tracks WHERE id = ?1",
    )?;
    let mut found = Vec::with_capacity(members.len());
    for &member in members {
        let row = stmt
            .query_row([member], |row| {
                Ok(MemberRow {
                    id: row.get(0)?,
                    playlist_id: row.get(1)?,
                    track_id: row.get(2)?,
                    position: row.get(3)?,
                    title: row.get(4)?,
                    artist: row.get(5)?,
                    album: row.get(6)?,
                    path: row.get(7)?,
                    source: row.get(8)?,
                })
            })
            .optional()?;
        found.extend(row);
    }
    Ok(found)
}

pub fn placements(conn: &Connection, playlist_id: i64) -> rusqlite::Result<Vec<Placement>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, position FROM playlist_tracks WHERE playlist_id = ?1 ORDER BY position, id",
    )?;
    let rows = stmt.query_map([playlist_id], |row| {
        Ok(Placement {
            member: row.get(0)?,
            playlist_id,
            position: row.get(1)?,
        })
    })?;
    rows.collect()
}

pub fn name(conn: &Connection, playlist_id: i64) -> rusqlite::Result<Option<String>> {
    conn.query_row(
        "SELECT name FROM playlists WHERE id = ?1",
        [playlist_id],
        |row| row.get(0),
    )
    .optional()
}

pub fn apply(conn: &mut Connection, step: &Step, now: i64) -> rusqlite::Result<Option<Step>> {
    let tx = crate::store::write_transaction(conn)?;
    let mut undo = Vec::with_capacity(step.changes.len());
    let mut touched: Vec<i64> = Vec::new();

    for change in &step.changes {
        let Some(back) = apply_change(&tx, change)? else {
            return Ok(None);
        };

        touched.extend(change.playlists());
        touched.extend(back.playlists());
        undo.push(back);
    }

    touched.sort_unstable();
    touched.dedup();
    {
        let mut stamp = tx.prepare("UPDATE playlists SET updated = ?2 WHERE id = ?1")?;
        for id in touched {
            stamp.execute(rusqlite::params![id, now])?;
        }
    }
    tx.commit()?;

    undo.reverse();
    Ok(Some(Step::new(undo)))
}

fn apply_change(tx: &Transaction, change: &Change) -> rusqlite::Result<Option<Change>> {
    match change {
        Change::Insert(rows) => {
            let mut taken = tx.prepare_cached("SELECT 1 FROM playlist_tracks WHERE id = ?1")?;
            let mut list = tx.prepare_cached("SELECT 1 FROM playlists WHERE id = ?1")?;
            for row in rows {
                if taken.exists([row.id])? || !list.exists([row.playlist_id])? {
                    return Ok(None);
                }
            }

            let mut insert = tx.prepare_cached(
                "INSERT INTO playlist_tracks
                    (id, playlist_id, track_id, position, title, artist, album, path, source)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            )?;
            for row in rows {
                insert.execute(rusqlite::params![
                    row.id,
                    row.playlist_id,
                    row.track_id,
                    row.position,
                    row.title,
                    row.artist,
                    row.album,
                    row.path,
                    row.source,
                ])?;
            }
            Ok(Some(Change::Delete(
                rows.iter().map(|row| row.id).collect(),
            )))
        }

        Change::Delete(members) => {
            let found = rows(tx, members)?;
            if found.len() != members.len() {
                return Ok(None);
            }

            let mut delete = tx.prepare_cached("DELETE FROM playlist_tracks WHERE id = ?1")?;
            for &member in members {
                delete.execute([member])?;
            }
            Ok(Some(Change::Insert(found)))
        }

        Change::Place(places) => {
            let members: Vec<i64> = places.iter().map(|place| place.member).collect();
            let found = rows(tx, &members)?;
            let mut list = tx.prepare_cached("SELECT 1 FROM playlists WHERE id = ?1")?;
            if found.len() != members.len() {
                return Ok(None);
            }
            for place in places {
                if !list.exists([place.playlist_id])? {
                    return Ok(None);
                }
            }

            let mut update = tx.prepare_cached(
                "UPDATE playlist_tracks SET playlist_id = ?2, position = ?3 WHERE id = ?1",
            )?;
            for place in places {
                update.execute(rusqlite::params![
                    place.member,
                    place.playlist_id,
                    place.position
                ])?;
            }
            let back = found
                .iter()
                .map(|row| Placement {
                    member: row.id,
                    playlist_id: row.playlist_id,
                    position: row.position,
                })
                .collect();
            Ok(Some(Change::Place(back)))
        }

        Change::Rename { playlist_id, name } => {
            let Some(was) = self::name(tx, *playlist_id)? else {
                return Ok(None);
            };

            tx.execute(
                "UPDATE playlists SET name = ?2 WHERE id = ?1",
                rusqlite::params![playlist_id, name],
            )?;
            Ok(Some(Change::Rename {
                playlist_id: *playlist_id,
                name: was,
            }))
        }

        Change::File { item, folder } => {
            let there = match item {
                Item::Playlist(id) => self::name(tx, *id)?.is_some(),
                Item::Folder(id) => playlist_folders::load(tx)?.get(*id).is_some(),
            };
            let was = playlist_folders::load(tx)?.place(*item);
            if !there || !playlist_folders::file_in(tx, *item, *folder)? {
                return Ok(None);
            }

            Ok(Some(Change::File {
                item: *item,
                folder: was,
            }))
        }

        Change::RenameFolder { id, name } => {
            let folders = playlist_folders::load(tx)?;
            let Some(was) = folders.get(*id) else {
                return Ok(None);
            };

            playlist_folders::rename(tx, *id, name)?;
            Ok(Some(Change::RenameFolder {
                id: *id,
                name: was.name.clone(),
            }))
        }

        Change::DeleteFolder(id) => {
            Ok(playlist_folders::delete_in(tx, *id)?.map(Change::RestoreFolder))
        }

        Change::RestoreFolder(deleted) => {
            Ok(playlist_folders::restore_in(tx, deleted)?
                .then_some(Change::DeleteFolder(deleted.id)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{TrackRow, playlists, store};

    fn track(path: &str, title: &str) -> TrackRow {
        TrackRow {
            recording_id: String::new(),
            isrc: String::new(),
            remote_url: String::new(),
            remote_live: false,
            title_sort: String::new(),
            artist_sort: String::new(),
            album_artist_sort: String::new(),
            album_sort: String::new(),
            sub: 0,
            cue: None,
            path: path.into(),
            title: title.into(),
            artist: "A".into(),
            album_artist: "A".into(),
            album: "First".into(),
            genre: String::new(),
            comment: String::new(),
            composer: String::new(),
            month: 0,
            day: 0,
            year: 0,
            disc_no: 0,
            track_no: 0,
            duration_ms: 0,
            codec: String::new(),
            bitrate_kbps: 0,
            sample_rate_hz: 0,
            bit_depth: 0,
            rating: 0,
            replay_gain: Default::default(),
            bpm: None,
            size: 0,
            mtime: 0,
            ..Default::default()
        }
    }

    fn seed() -> (Connection, Vec<i64>) {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(
            &mut conn,
            &[
                track("/m/1.mp3", "One"),
                track("/m/2.mp3", "Two"),
                track("/m/3.mp3", "Three"),
                track("/m/4.mp3", "Four"),
            ],
        )
        .unwrap();
        let ids: Vec<i64> = conn
            .prepare("SELECT id FROM tracks ORDER BY path")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        (conn, ids)
    }

    fn listed(conn: &Connection, playlist: i64) -> Vec<(i64, String)> {
        playlists::tracks(conn, playlist)
            .unwrap()
            .into_iter()
            .map(|t| (t.member_id, t.title))
            .collect()
    }

    fn round_trip(conn: &mut Connection, playlist: i64, undo: Step, before: &[(i64, String)]) {
        let after = listed(conn, playlist);

        let redo = apply(conn, &undo, 1).unwrap().expect("applies");
        assert_eq!(listed(conn, playlist), before);

        let again = apply(conn, &redo, 2).unwrap().expect("redoes");
        assert_eq!(listed(conn, playlist), after);

        apply(conn, &again, 3).unwrap().expect("undoes again");
        assert_eq!(listed(conn, playlist), before);
    }

    #[test]
    fn a_removal_comes_back_with_its_member_ids() {
        let (mut conn, tracks) = seed();
        let list = playlists::create(&conn, "Mix", 0).unwrap();
        let members = playlists::add(&mut conn, list, &tracks, 0).unwrap();
        let before = listed(&conn, list);

        let gone = vec![members[1], members[2]];
        let undo = Step::new(vec![Change::Insert(rows(&conn, &gone).unwrap())]);
        playlists::remove_members(&mut conn, &gone, 0).unwrap();

        round_trip(&mut conn, list, undo, &before);
    }

    #[test]
    fn an_add_and_a_reorder_round_trip() {
        let (mut conn, tracks) = seed();
        let list = playlists::create(&conn, "Mix", 0).unwrap();
        let members = playlists::add(&mut conn, list, &tracks[..2], 0).unwrap();

        let before = listed(&conn, list);
        let placed = placements(&conn, list).unwrap();
        let added = playlists::add(&mut conn, list, &tracks[2..], 0).unwrap();
        playlists::place_members(&mut conn, list, &added, Some(members[1]), 0).unwrap();
        let undo = Step::new(vec![Change::Delete(added), Change::Place(placed)]);
        round_trip(&mut conn, list, undo, &before);

        let before = listed(&conn, list);
        let undo = Step::new(vec![Change::Place(placements(&conn, list).unwrap())]);
        playlists::place_members(&mut conn, list, &members[..1], None, 0).unwrap();
        round_trip(&mut conn, list, undo, &before);
    }

    #[test]
    fn a_rename_round_trips() {
        let (mut conn, _) = seed();
        let list = playlists::create(&conn, "Mix", 0).unwrap();

        let undo = Step::new(vec![Change::Rename {
            playlist_id: list,
            name: name(&conn, list).unwrap().unwrap(),
        }]);
        playlists::rename(&conn, list, "Road Trip", 0).unwrap();

        let redo = apply(&mut conn, &undo, 1).unwrap().expect("applies");
        assert_eq!(name(&conn, list).unwrap().as_deref(), Some("Mix"));
        apply(&mut conn, &redo, 2).unwrap().expect("redoes");
        assert_eq!(name(&conn, list).unwrap().as_deref(), Some("Road Trip"));
    }

    #[test]
    fn a_step_names_the_playlists_it_renames_and_those_whose_members_it_moves() {
        let (mut conn, tracks) = seed();
        let mix = playlists::create(&conn, "Mix", 0).unwrap();
        let other = playlists::create(&conn, "Other", 0).unwrap();
        let members = playlists::add(&mut conn, mix, &tracks, 0).unwrap();

        let step = Step::new(vec![
            Change::Rename {
                playlist_id: other,
                name: "Was".into(),
            },
            Change::Delete(vec![members[0]]),
            Change::Place(vec![Placement {
                member: members[1],
                playlist_id: other,
                position: 0,
            }]),
        ]);

        assert_eq!(
            step.touched(&conn).unwrap(),
            (vec![other], vec![mix, other])
        );
    }

    #[test]
    fn a_step_against_rows_changed_elsewhere_is_refused_whole() {
        let (mut conn, tracks) = seed();
        let list = playlists::create(&conn, "Mix", 0).unwrap();
        let members = playlists::add(&mut conn, list, &tracks, 0).unwrap();

        let undo = Step::new(vec![
            Change::Delete(vec![members[0]]),
            Change::Delete(vec![members[3]]),
        ]);
        playlists::remove_members(&mut conn, &[members[3]], 0).unwrap();
        let before = listed(&conn, list);

        assert_eq!(apply(&mut conn, &undo, 1).unwrap(), None);
        assert_eq!(listed(&conn, list), before, "the first delete rolled back");

        let gone = rows(&conn, &[members[2]]).unwrap();
        playlists::remove_members(&mut conn, &[members[2]], 0).unwrap();
        conn.execute(
            "INSERT INTO playlist_tracks (id, playlist_id, track_id, position, title, artist, album)
             VALUES (?1, ?2, ?3, 9, '', '', '')",
            rusqlite::params![members[2], list, tracks[0]],
        )
        .unwrap();
        let undo = Step::new(vec![Change::Insert(gone)]);
        assert_eq!(apply(&mut conn, &undo, 1).unwrap(), None);
    }

    /// Every folder by path and every playlist's place, as text.
    fn filed(conn: &Connection) -> Vec<String> {
        let folders = playlist_folders::load(conn).unwrap();
        let mut lines: Vec<String> = folders
            .walk()
            .into_iter()
            .map(|(folder, _)| format!("{}: {}", folder.id, folders.path(folder.id)))
            .collect();
        for list in playlists::list(conn).unwrap() {
            lines.push(folders.playlist_path(list.id, &list.name));
        }
        lines
    }

    fn updated(conn: &Connection, id: i64) -> i64 {
        conn.query_row("SELECT updated FROM playlists WHERE id = ?1", [id], |row| {
            row.get(0)
        })
        .unwrap()
    }

    #[test]
    fn a_folder_delete_and_a_move_round_trip_without_stamping_a_playlist() {
        let (mut conn, _) = seed();
        let mood = playlist_folders::create(&conn, "Mood", None, 1).unwrap();
        let calm = playlist_folders::create(&conn, "Calm", Some(mood), 1).unwrap();
        playlist_folders::create(&conn, "Late", Some(calm), 1).unwrap();
        let rain = playlists::create(&conn, "Rain", 5).unwrap();
        let glad = playlists::create(&conn, "Glad", 4).unwrap();
        let item = Item::Playlist(rain);
        playlist_folders::file(&mut conn, item, Some(calm)).unwrap();
        playlist_folders::file(&mut conn, Item::Playlist(glad), Some(mood)).unwrap();
        let start = filed(&conn);

        playlist_folders::file(&mut conn, item, None).unwrap();
        let moved = Step::new(vec![Change::File {
            item,
            folder: Some(calm),
        }]);
        let redo = apply(&mut conn, &moved, 90).unwrap().expect("applies");
        assert_eq!(filed(&conn), start);
        apply(&mut conn, &redo, 90).unwrap().expect("redoes");
        apply(&mut conn, &moved, 90).unwrap().expect("undoes again");

        let deleted = playlist_folders::delete(&mut conn, calm).unwrap().unwrap();
        let gone = filed(&conn);
        assert_ne!(gone, start);
        let undo = Step::new(vec![Change::RestoreFolder(deleted)]);
        let redo = apply(&mut conn, &undo, 90).unwrap().expect("applies");
        assert_eq!(filed(&conn), start, "the same folder, holding the same");
        apply(&mut conn, &redo, 90).unwrap().expect("redoes");
        assert_eq!(filed(&conn), gone);

        assert_eq!((updated(&conn, rain), updated(&conn, glad)), (5, 4));
        assert_eq!(undo.touched(&conn).unwrap(), (vec![], vec![]));
    }

    #[test]
    fn a_folder_rename_round_trips() {
        let (mut conn, _) = seed();
        let mood = playlist_folders::create(&conn, "Mood", None, 1).unwrap();
        let undo = Step::new(vec![Change::RenameFolder {
            id: mood,
            name: "Before".into(),
        }]);

        let redo = apply(&mut conn, &undo, 1).unwrap().expect("applies");
        assert_eq!(playlist_folders::load(&conn).unwrap().path(mood), "Before");
        apply(&mut conn, &redo, 1).unwrap().expect("redoes");
        assert_eq!(playlist_folders::load(&conn).unwrap().path(mood), "Mood");
    }

    #[test]
    fn a_folder_step_naming_something_deleted_is_refused_whole() {
        let (mut conn, _) = seed();
        let mood = playlist_folders::create(&conn, "Mood", None, 1).unwrap();
        let calm = playlist_folders::create(&conn, "Calm", None, 1).unwrap();
        let rain = playlists::create(&conn, "Rain", 1).unwrap();
        let kept = playlists::create(&conn, "Kept", 1).unwrap();
        for id in [rain, kept] {
            playlist_folders::file(&mut conn, Item::Playlist(id), Some(calm)).unwrap();
        }
        playlist_folders::delete(&mut conn, calm).unwrap();
        playlists::delete(&mut conn, rain).unwrap();
        let there = Deleted {
            id: mood,
            name: "Mood".into(),
            parent: None,
            created: 1,
            folders: Vec::new(),
            playlists: vec![kept],
        };
        let before = filed(&conn);

        let file = |item, folder| Change::File { item, folder };
        let steps = [
            file(Item::Playlist(rain), None),
            file(Item::Playlist(kept), Some(calm)),
            file(Item::Folder(calm), Some(mood)),
            file(Item::Folder(mood), Some(mood)),
            Change::RenameFolder {
                id: calm,
                name: "Quiet".into(),
            },
            Change::DeleteFolder(calm),
            Change::RestoreFolder(there),
        ];
        for change in steps {
            let step = Step::new(vec![change]);
            assert_eq!(apply(&mut conn, &step, 1).unwrap(), None, "{step:?}");
            assert_eq!(filed(&conn), before, "{step:?}");
        }
    }

    #[test]
    fn a_folder_comes_back_with_whatever_it_held_that_still_exists() {
        let (mut conn, _) = seed();
        let mood = playlist_folders::create(&conn, "Mood", None, 1).unwrap();
        let calm = playlist_folders::create(&conn, "Calm", Some(mood), 1).unwrap();
        let late = playlist_folders::create(&conn, "Late", Some(calm), 1).unwrap();
        let lost = playlist_folders::create(&conn, "Lost", Some(calm), 1).unwrap();
        let rain = playlists::create(&conn, "Rain", 1).unwrap();
        let kept = playlists::create(&conn, "Kept", 1).unwrap();
        for id in [rain, kept] {
            playlist_folders::file(&mut conn, Item::Playlist(id), Some(calm)).unwrap();
        }

        let held = playlist_folders::delete(&mut conn, calm).unwrap().unwrap();
        playlists::delete(&mut conn, rain).unwrap();
        playlist_folders::delete(&mut conn, lost).unwrap();
        let gone = filed(&conn);

        let undo = Step::new(vec![Change::RestoreFolder(held)]);
        let redo = apply(&mut conn, &undo, 1).unwrap().expect("applies");
        let back = [
            format!("{mood}: Mood"),
            format!("{calm}: Mood / Calm"),
            format!("{late}: Mood / Calm / Late"),
            "Mood / Calm / Kept".to_string(),
        ];
        assert_eq!(filed(&conn), back);

        let again = apply(&mut conn, &redo, 1).unwrap().expect("redoes");
        assert_eq!(filed(&conn), gone);
        apply(&mut conn, &again, 1).unwrap().expect("undoes again");
        assert_eq!(filed(&conn), back);
    }

    #[test]
    fn a_folder_whose_own_folder_is_gone_comes_back_at_the_top_level() {
        let (mut conn, _) = seed();
        let mood = playlist_folders::create(&conn, "Mood", None, 1).unwrap();
        let calm = playlist_folders::create(&conn, "Calm", Some(mood), 1).unwrap();
        let kept = playlists::create(&conn, "Kept", 1).unwrap();
        playlist_folders::file(&mut conn, Item::Playlist(kept), Some(calm)).unwrap();

        let held = playlist_folders::delete(&mut conn, calm).unwrap().unwrap();
        playlist_folders::delete(&mut conn, mood).unwrap();
        let gone = filed(&conn);

        let undo = Step::new(vec![Change::RestoreFolder(held)]);
        let redo = apply(&mut conn, &undo, 1).unwrap().expect("applies");
        assert_eq!(
            filed(&conn),
            [format!("{calm}: Calm"), "Calm / Kept".into()]
        );
        apply(&mut conn, &redo, 1).unwrap().expect("redoes");
        assert_eq!(filed(&conn), gone);
    }

    #[test]
    fn a_step_names_the_playlist_it_moves_and_not_the_ones_a_folder_held() {
        let moved = Step::new(vec![Change::File {
            item: Item::Playlist(7),
            folder: None,
        }]);
        assert!(moved.names(7) && !moved.touches(7));

        let held = Deleted {
            id: 1,
            name: "Mood".into(),
            parent: None,
            created: 1,
            folders: Vec::new(),
            playlists: vec![7],
        };
        assert!(!Step::new(vec![Change::RestoreFolder(held)]).names(7));
    }

    #[test]
    fn a_deleted_playlists_steps_are_refused() {
        let (mut conn, tracks) = seed();
        let list = playlists::create(&conn, "Mix", 0).unwrap();
        let members = playlists::add(&mut conn, list, &tracks, 0).unwrap();

        let gone = rows(&conn, &members[..1]).unwrap();
        playlists::remove_members(&mut conn, &members[..1], 0).unwrap();
        let undo = Step::new(vec![Change::Insert(gone)]);
        assert!(undo.touches(list));

        playlists::delete(&mut conn, list).unwrap();
        assert_eq!(apply(&mut conn, &undo, 1).unwrap(), None);
    }
}
