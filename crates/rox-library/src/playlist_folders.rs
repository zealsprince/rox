//! The folders playlists are filed in. A folder only organizes: nothing about a playlist, its
//! order in the list included, depends on where it is, and a source's service never hears of it.
//!
//! Deleting a playlist leaves its place behind, which nothing lists and [`sweep`] clears.
//! Playlist ids are never handed out twice, so a place left behind can't take in another one.

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, Transaction, params};

use crate::sort::natural_cmp;

/// `IF NOT EXISTS`, since builds from before the step made both tables in a library at 37.
pub(crate) const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS playlist_folders (
            id      INTEGER PRIMARY KEY AUTOINCREMENT,
            name    TEXT NOT NULL,
            parent  INTEGER,
            created INTEGER NOT NULL
        );
    CREATE TABLE IF NOT EXISTS playlist_places (
            playlist_id INTEGER PRIMARY KEY,
            folder_id   INTEGER NOT NULL
        );";

/// Something a folder can hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Playlist(i64),
    Folder(i64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub id: i64,
    pub name: String,
    /// The folder it's in, `None` at the top level.
    pub parent: Option<i64>,
}

/// Every folder, sorted by name, and where the playlists are. Reading it mends what the tables
/// can't promise: a parent that's gone or a loop of parents reads as the top level, so nothing
/// filed there drops out of the list.
#[derive(Clone, Debug, Default)]
pub struct Folders {
    folders: Vec<Folder>,
    places: HashMap<i64, i64>,
}

impl Folders {
    pub fn new(mut folders: Vec<Folder>, mut places: HashMap<i64, i64>) -> Folders {
        let known: HashSet<i64> = folders.iter().map(|folder| folder.id).collect();
        let mut parents: HashMap<i64, i64> = folders
            .iter()
            .filter_map(|folder| Some((folder.id, folder.parent?)))
            .filter(|(_, parent)| known.contains(parent))
            .collect();

        // Taking one folder out to the top level opens the loop it was in for the rest.
        let mut ids: Vec<i64> = known.iter().copied().collect();
        ids.sort_unstable();
        for id in ids {
            let mut at = parents.get(&id).copied();
            let mut steps = 0;
            while let Some(parent) = at.filter(|&at| at != id && steps < known.len()) {
                at = parents.get(&parent).copied();
                steps += 1;
            }

            if at == Some(id) {
                parents.remove(&id);
            }
        }

        for folder in &mut folders {
            folder.parent = parents.get(&folder.id).copied();
        }
        folders.sort_by_cached_key(|folder| folder.id);
        folders.sort_by(|a, b| {
            natural_cmp(&a.name.to_lowercase(), &b.name.to_lowercase())
                .then_with(|| a.name.cmp(&b.name))
        });
        places.retain(|_, folder| known.contains(folder));

        Folders { folders, places }
    }

    pub fn is_empty(&self) -> bool {
        self.folders.is_empty()
    }

    pub fn get(&self, id: i64) -> Option<&Folder> {
        self.folders.iter().find(|folder| folder.id == id)
    }

    /// The folders directly in `parent`, by name.
    pub fn children(&self, parent: Option<i64>) -> impl Iterator<Item = &Folder> {
        self.folders
            .iter()
            .filter(move |folder| folder.parent == parent)
    }

    /// The folder holding the item, `None` at the top level.
    pub fn place(&self, item: Item) -> Option<i64> {
        match item {
            Item::Playlist(id) => self.places.get(&id).copied(),
            Item::Folder(id) => self.get(id)?.parent,
        }
    }

    /// The folder and every one it's in, itself first.
    pub fn lineage(&self, id: i64) -> Vec<&Folder> {
        std::iter::successors(self.get(id), |folder| self.get(folder.parent?)).collect()
    }

    /// Whether `id` is `folder` or anywhere under it.
    pub fn within(&self, id: i64, folder: i64) -> bool {
        self.lineage(id).iter().any(|above| above.id == folder)
    }

    /// Whether the folder has no playlist and no folder in it.
    pub fn holds_nothing(&self, id: i64) -> bool {
        self.children(Some(id)).next().is_none() && !self.places.values().any(|&held| held == id)
    }

    /// The folder as a line of text, `Mood / Relaxed`.
    pub fn path(&self, id: i64) -> String {
        let mut names: Vec<&str> = self
            .lineage(id)
            .into_iter()
            .map(|folder| folder.name.as_str())
            .collect();
        names.reverse();

        names.join(" / ")
    }

    /// The playlist's name after the folders it's in.
    pub fn playlist_path(&self, id: i64, name: &str) -> String {
        match self.place(Item::Playlist(id)) {
            Some(folder) => format!("{} / {name}", self.path(folder)),
            None => name.to_string(),
        }
    }

    /// Every folder in the order a tree lists them, each with its depth.
    pub fn walk(&self) -> Vec<(&Folder, usize)> {
        fn down<'a>(
            folders: &'a Folders,
            parent: Option<i64>,
            depth: usize,
            out: &mut Vec<(&'a Folder, usize)>,
        ) {
            for folder in folders.children(parent) {
                out.push((folder, depth));
                down(folders, Some(folder.id), depth + 1, out);
            }
        }

        let mut out = Vec::with_capacity(self.folders.len());
        down(self, None, 0, &mut out);
        out
    }
}

pub fn load(conn: &Connection) -> rusqlite::Result<Folders> {
    let mut stmt = conn.prepare_cached("SELECT id, name, parent FROM playlist_folders")?;
    let folders = stmt
        .query_map([], |row| {
            Ok(Folder {
                id: row.get(0)?,
                name: row.get(1)?,
                parent: row.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    let mut stmt = conn.prepare_cached(
        "SELECT l.playlist_id, l.folder_id
           FROM playlist_places l JOIN playlists p ON p.id = l.playlist_id",
    )?;
    let places = stmt
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<HashMap<_, _>>>()?;

    Ok(Folders::new(folders, places))
}

/// Makes a folder in `parent`, or at the top level when that one is gone.
pub fn create(
    conn: &Connection,
    name: &str,
    parent: Option<i64>,
    now: i64,
) -> rusqlite::Result<i64> {
    conn.execute(
        "INSERT INTO playlist_folders (name, parent, created)
         VALUES (?1, (SELECT id FROM playlist_folders WHERE id = ?2), ?3)",
        params![name, parent, now],
    )?;

    Ok(conn.last_insert_rowid())
}

pub fn rename(conn: &Connection, id: i64, name: &str) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE playlist_folders SET name = ?2 WHERE id = ?1",
        params![id, name],
    )?;

    Ok(())
}

/// Puts the item in `folder`, or at the top level. False when it can't go there: the folder is
/// gone, or is the item itself or under it. The favourites stay at the top level.
///
/// A playlist's `updated` is left alone, since the list runs by it and a move isn't an edit.
pub fn file(conn: &mut Connection, item: Item, folder: Option<i64>) -> rusqlite::Result<bool> {
    let tx = crate::store::write_transaction(conn)?;
    let filed = file_in(&tx, item, folder)?;
    tx.commit()?;

    Ok(filed)
}

pub(crate) fn file_in(tx: &Transaction, item: Item, folder: Option<i64>) -> rusqlite::Result<bool> {
    let folders = load(tx)?;
    if folder.is_some_and(|folder| folders.get(folder).is_none()) {
        return Ok(false);
    }

    let filed = match (item, folder) {
        (Item::Folder(id), Some(folder)) if folders.within(folder, id) => return Ok(false),

        (Item::Folder(id), _) => tx.execute(
            "UPDATE playlist_folders SET parent = ?2 WHERE id = ?1",
            params![id, folder],
        )?,

        (Item::Playlist(id), Some(folder)) => tx.execute(
            "INSERT INTO playlist_places (playlist_id, folder_id)
             SELECT id, ?2 FROM playlists WHERE id = ?1 AND favourite = 0
             ON CONFLICT (playlist_id) DO UPDATE SET folder_id = excluded.folder_id",
            params![id, folder],
        )?,

        (Item::Playlist(id), None) => {
            tx.execute("DELETE FROM playlist_places WHERE playlist_id = ?1", [id])?;
            1
        }
    };

    Ok(filed > 0)
}

/// A deleted folder with what was directly in it, enough to put it back.
#[derive(Clone, Debug, PartialEq)]
pub struct Deleted {
    pub id: i64,
    pub name: String,
    pub parent: Option<i64>,
    pub created: i64,
    pub folders: Vec<i64>,
    pub playlists: Vec<i64>,
}

/// Deletes the folder and moves what it held to where it was. No playlist is deleted. `None`
/// when there's no such folder.
pub fn delete(conn: &mut Connection, id: i64) -> rusqlite::Result<Option<Deleted>> {
    let tx = crate::store::write_transaction(conn)?;
    let deleted = delete_in(&tx, id)?;
    tx.commit()?;

    Ok(deleted)
}

pub(crate) fn delete_in(tx: &Transaction, id: i64) -> rusqlite::Result<Option<Deleted>> {
    let found: Option<(String, i64)> = tx
        .query_row(
            "SELECT name, created FROM playlist_folders WHERE id = ?1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some((name, created)) = found else {
        return Ok(None);
    };

    let tree = load(tx)?;
    let parent = tree.place(Item::Folder(id));
    let folders = tree.children(Some(id)).map(|folder| folder.id).collect();
    let mut playlists: Vec<i64> = tree
        .places
        .iter()
        .filter(|&(_, &folder)| folder == id)
        .map(|(&playlist, _)| playlist)
        .collect();
    playlists.sort_unstable();

    tx.execute(
        "UPDATE playlist_folders SET parent = ?2 WHERE parent = ?1",
        params![id, parent],
    )?;
    match parent {
        Some(parent) => tx.execute(
            "UPDATE playlist_places SET folder_id = ?2 WHERE folder_id = ?1",
            params![id, parent],
        )?,

        None => tx.execute("DELETE FROM playlist_places WHERE folder_id = ?1", [id])?,
    };
    tx.execute("DELETE FROM playlist_folders WHERE id = ?1", [id])?;

    Ok(Some(Deleted {
        id,
        name,
        parent,
        created,
        folders,
        playlists,
    }))
}

/// Puts a deleted folder back under its own id, with whatever it held that still exists. One
/// whose own folder is gone comes back at the top level. False when it's there already.
pub(crate) fn restore_in(tx: &Transaction, deleted: &Deleted) -> rusqlite::Result<bool> {
    if load(tx)?.get(deleted.id).is_some() {
        return Ok(false);
    }

    tx.execute(
        "INSERT INTO playlist_folders (id, name, parent, created) VALUES (?1, ?2, NULL, ?3)",
        params![deleted.id, deleted.name, deleted.created],
    )?;

    // `file_in` turns down what's gone, and that's left out.
    let playlists = deleted.playlists.iter().map(|&id| Item::Playlist(id));
    let folders = deleted.folders.iter().map(|&id| Item::Folder(id));
    for item in playlists.chain(folders) {
        file_in(tx, item, Some(deleted.id))?;
    }

    // Turned down when the parent is gone, which leaves the folder at the top level.
    file_in(tx, Item::Folder(deleted.id), deleted.parent)?;

    Ok(true)
}

/// Clears the places of playlists deleted without them.
pub fn sweep(conn: &Connection) -> rusqlite::Result<usize> {
    crate::store::update_if_any(
        conn,
        "playlist_places",
        "DELETE FROM playlist_places",
        "playlist_id NOT IN (SELECT id FROM playlists)",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{playlists, store};

    fn library() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        conn
    }

    fn folder(conn: &Connection, name: &str, parent: Option<i64>) -> i64 {
        create(conn, name, parent, 1).unwrap()
    }

    #[test]
    fn folders_nest_and_list_by_name() {
        let conn = library();
        let mood = folder(&conn, "Mood", None);
        folder(&conn, "disc 10", None);
        folder(&conn, "Disc 2", None);
        let calm = folder(&conn, "Calm", Some(mood));
        let late = folder(&conn, "Late", Some(calm));

        let folders = load(&conn).unwrap();
        let shown: Vec<(&str, usize)> = folders
            .walk()
            .into_iter()
            .map(|(folder, depth)| (folder.name.as_str(), depth))
            .collect();
        assert_eq!(
            shown,
            [
                ("Disc 2", 0),
                ("disc 10", 0),
                ("Mood", 0),
                ("Calm", 1),
                ("Late", 2)
            ]
        );
        assert_eq!(folders.path(late), "Mood / Calm / Late");
        assert!(folders.within(late, mood) && folders.within(mood, mood));
        assert!(!folders.within(mood, late));
    }

    #[test]
    fn a_folder_never_goes_into_itself_or_under_itself() {
        let mut conn = library();
        let a = folder(&conn, "A", None);
        let b = folder(&conn, "B", Some(a));
        let c = folder(&conn, "C", Some(b));

        for under in [a, b, c] {
            assert!(!file(&mut conn, Item::Folder(a), Some(under)).unwrap());
        }
        assert!(!file(&mut conn, Item::Folder(b), Some(99)).unwrap(), "gone");
        assert_eq!(load(&conn).unwrap().path(c), "A / B / C");

        assert!(file(&mut conn, Item::Folder(c), None).unwrap());
        assert!(file(&mut conn, Item::Folder(a), Some(c)).unwrap());
        assert_eq!(load(&conn).unwrap().path(b), "C / A / B");
    }

    #[test]
    fn filing_a_playlist_leaves_its_place_in_the_list_and_its_kind_alone() {
        let mut conn = library();
        let old = playlists::create(&conn, "Old", 1).unwrap();
        let def = playlists::SmartDef::default();
        let smart = playlists::create_smart(&conn, "Smart", &def, 2).unwrap();
        let order = |conn: &Connection| -> Vec<(i64, playlists::PlaylistKind)> {
            let listed = playlists::list(conn).unwrap();
            listed.iter().map(|p| (p.id, p.kind)).collect()
        };
        let before = order(&conn);

        let mood = folder(&conn, "Mood", None);
        assert!(file(&mut conn, Item::Playlist(old), Some(mood)).unwrap());
        assert!(file(&mut conn, Item::Playlist(smart), Some(mood)).unwrap());
        assert_eq!(order(&conn), before);

        let folders = load(&conn).unwrap();
        assert_eq!(folders.place(Item::Playlist(old)), Some(mood));
        assert_eq!(folders.playlist_path(smart, "Smart"), "Mood / Smart");

        assert!(file(&mut conn, Item::Playlist(old), None).unwrap());
        let folders = load(&conn).unwrap();
        assert_eq!(folders.place(Item::Playlist(old)), None);
        assert_eq!(folders.playlist_path(old, "Old"), "Old");
    }

    #[test]
    fn the_favourites_stay_at_the_top_level() {
        let mut conn = library();
        let hearts = playlists::ensure_favourites(&conn, 1).unwrap();
        let mood = folder(&conn, "Mood", None);

        assert!(!file(&mut conn, Item::Playlist(hearts), Some(mood)).unwrap());
        assert_eq!(load(&conn).unwrap().place(Item::Playlist(hearts)), None);
    }

    #[test]
    fn deleting_a_folder_moves_what_it_held_up_one_level() {
        let mut conn = library();
        let mood = folder(&conn, "Mood", None);
        let calm = folder(&conn, "Calm", Some(mood));
        let late = folder(&conn, "Late", Some(calm));
        let rain = playlists::create(&conn, "Rain", 1).unwrap();
        file(&mut conn, Item::Playlist(rain), Some(calm)).unwrap();

        delete(&mut conn, calm).unwrap();
        let folders = load(&conn).unwrap();
        assert_eq!(folders.path(late), "Mood / Late");
        assert_eq!(folders.place(Item::Playlist(rain)), Some(mood));

        delete(&mut conn, mood).unwrap();
        let folders = load(&conn).unwrap();
        assert_eq!(folders.path(late), "Late");
        assert_eq!(folders.place(Item::Playlist(rain)), None);
        assert_eq!(playlists::list(&conn).unwrap().len(), 1);
    }

    #[test]
    fn a_folder_holds_nothing_once_its_last_playlist_is_deleted() {
        let mut conn = library();
        let mood = folder(&conn, "Mood", None);
        let rain = playlists::create(&conn, "Rain", 1).unwrap();
        file(&mut conn, Item::Playlist(rain), Some(mood)).unwrap();
        assert!(!load(&conn).unwrap().holds_nothing(mood));

        playlists::delete(&mut conn, rain).unwrap();
        assert!(load(&conn).unwrap().holds_nothing(mood));
    }

    #[test]
    fn a_loop_or_a_missing_parent_reads_as_the_top_level() {
        let conn = library();
        for name in ["One", "Two"] {
            playlists::create(&conn, name, 1).unwrap();
        }
        conn.execute_batch(
            "INSERT INTO playlist_folders (id, name, parent, created)
             VALUES (1, 'A', 2, 1), (2, 'B', 1, 1), (3, 'Under', 2, 1),
                    (4, 'Lost', 99, 1), (5, 'Self', 5, 1);
             INSERT INTO playlist_places (playlist_id, folder_id) VALUES (1, 99), (2, 3);",
        )
        .unwrap();

        let folders = load(&conn).unwrap();
        assert_eq!(folders.walk().len(), 5, "every folder is listed");
        assert_eq!(folders.path(3), "A / B / Under");
        assert_eq!(folders.path(4), "Lost");
        assert_eq!(folders.path(5), "Self");
        assert_eq!(folders.place(Item::Playlist(1)), None);
        assert_eq!(folders.place(Item::Playlist(2)), Some(3));
    }

    #[test]
    fn a_deleted_playlist_leaves_a_place_that_takes_in_no_other_and_is_swept() {
        let mut conn = library();
        let mood = folder(&conn, "Mood", None);
        let kept = playlists::create(&conn, "Kept", 1).unwrap();
        let gone = playlists::create(&conn, "Gone", 1).unwrap();
        for id in [kept, gone] {
            file(&mut conn, Item::Playlist(id), Some(mood)).unwrap();
        }

        playlists::delete(&mut conn, gone).unwrap();
        let next = playlists::create(&conn, "Next", 2).unwrap();
        assert_eq!(load(&conn).unwrap().place(Item::Playlist(next)), None);

        assert_eq!(sweep(&conn).unwrap(), 1);
        assert_eq!(sweep(&conn).unwrap(), 0);
        let folders = load(&conn).unwrap();
        assert_eq!(folders.place(Item::Playlist(kept)), Some(mood));
    }
}
