//! Whether each track has lyrics, kept in the library so nothing has to look on disk to say so.
//! The answer is the one `load` gives: a track marked as having none has none, and otherwise a
//! sheet or the file's own tag will do.

use std::collections::HashSet;
use std::path::Path;

use rusqlite::{Connection, params};

use super::{SIDECAR_EXTS, Subject, marked_none, none_marker, sheet_text, store_file};
use crate::store;

/// The bits of `tracks.lyrics`. The scanner sets this one from the file's tag, and the passes
/// here set the other two.
pub(crate) const TAG: u8 = 1;
/// A sheet beside the file, or one rox saved in its own folder.
const SHEET: u8 = 2;
/// Marked as having none.
const NONE: u8 = 4;

/// The column a projection reads: whether the track shows lyrics, its own or those of a track
/// it's linked to. A linked track's stand in only for a track that has none and no mark. A
/// file still owed a read, and a track whose source hasn't been asked, may have some.
///
/// CROSS JOIN keeps SQLite to the order written. Left to choose, it walks every local track for
/// each linked one, which takes a load of 60,000 tracks from 0.1 s to 40 s.
pub(crate) const SHOWN: &str = "
    CASE
        WHEN lyrics & 4 THEN 0
        WHEN lyrics & 3 THEN 1
        WHEN source <> 'local' THEN 2
        WHEN (SELECT EXISTS (SELECT 1 FROM track_links)) AND EXISTS (
            SELECT 1 FROM track_links l
              CROSS JOIN track_links m ON m.group_id = l.group_id
              CROSS JOIN tracks t ON t.id = m.track_id
             WHERE l.track_id = tracks.id AND l.group_id <> 0
               AND t.source = 'local' AND t.lyrics & 4 = 0 AND t.lyrics & 3 <> 0) THEN 1
        WHEN mtime <= 0 THEN 2
        ELSE 0
    END";

/// What `SHOWN` reads as: yes, no, or none when it isn't known.
pub fn known(shown: u8) -> Option<bool> {
    match shown {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

/// The names in rox's own lyrics folder, read once for a pass over many tracks.
fn saved_names(store_dir: Option<&Path>) -> HashSet<String> {
    store_dir
        .and_then(|dir| std::fs::read_dir(dir).ok())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect()
}

/// A path without its extension, folded, which is how a sheet finds its track in a pass. A
/// folder that tells the cases apart is settled by the read that follows a hit.
fn beside(path: &Path) -> String {
    path.with_extension("").to_string_lossy().to_lowercase()
}

/// `known` is what the library already says. A sheet it knows of isn't read again: a pass
/// over every track would otherwise open every sheet at each scan.
fn state(
    subject: &Subject,
    known: u8,
    sheets: &HashSet<String>,
    saved: &HashSet<String>,
    store_dir: Option<&Path>,
) -> u8 {
    let in_store = |file: std::path::PathBuf| {
        file.file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| saved.contains(name))
    };
    if !saved.is_empty() && store_dir.is_some_and(|dir| in_store(none_marker(dir, subject))) {
        return NONE;
    }

    let by_file = !sheets.is_empty()
        && subject.file().is_some_and(|path| {
            sheets.contains(&beside(path))
                || sheets.contains(&path.to_string_lossy().to_lowercase())
        });
    let by_store =
        !saved.is_empty() && store_dir.is_some_and(|dir| in_store(store_file(dir, subject)));
    if !by_file && !by_store {
        return 0;
    }

    match known & SHEET != 0 || sheet_text(subject, store_dir).is_some() {
        true => SHEET,
        false => 0,
    }
}

fn put(conn: &mut Connection, changes: &[(i64, u8)]) -> rusqlite::Result<()> {
    if changes.is_empty() {
        return Ok(());
    }

    let tx = store::write_transaction(conn)?;
    {
        let mut stmt =
            tx.prepare_cached("UPDATE tracks SET lyrics = (lyrics & ?2) | ?3 WHERE id = ?1")?;
        for (id, state) in changes {
            stmt.execute(params![id, TAG, state])?;
        }
    }
    tx.commit()
}

/// Every local track under `root`, `sheets` being the lyric files a walk of it met. A sheet
/// that came or went leaves its track's own file as it was, so the scan's check for changed
/// files can't stand in for this.
pub(crate) fn settle_under(
    conn: &mut Connection,
    root: &Path,
    sheets: &[std::path::PathBuf],
    store_dir: Option<&Path>,
) -> rusqlite::Result<()> {
    let sheets: HashSet<String> = sheets.iter().map(|path| beside(path)).collect();
    let saved = saved_names(store_dir);
    let (lo, hi) = store::path_range(root);

    let mut changes = Vec::new();
    {
        let mut stmt = conn.prepare(
            "SELECT id, path, lyrics FROM tracks
              WHERE source = 'local' AND path >= ?1 AND path < ?2",
        )?;
        let mut rows = stmt.query(params![lo, hi])?;
        while let Some(row) = rows.next()? {
            let known: u8 = row.get(2)?;
            let subject = Subject::File(row.get::<_, String>(1)?.into());
            let state = state(&subject, known, &sheets, &saved, store_dir);
            if state != known & !TAG {
                changes.push((row.get(0)?, state));
            }
        }
    }

    put(conn, &changes)
}

/// Every track with no file here: a server's and a plugin's, whose sheets are the ones rox
/// saved. What their source would answer isn't known until it's asked.
pub fn settle_remote(conn: &mut Connection, store_dir: &Path) -> rusqlite::Result<()> {
    let none = HashSet::new();
    let saved = saved_names(Some(store_dir));

    let mut changes = Vec::new();
    {
        // Two ranges of the key's index, where `<>` would read the whole table.
        let mut stmt = conn.prepare(
            "SELECT id, source, path, sub, lyrics FROM tracks WHERE source < 'local'
             UNION ALL
             SELECT id, source, path, sub, lyrics FROM tracks WHERE source > 'local'",
        )?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let known: u8 = row.get(4)?;
            let Some(subject) = subject_of(row.get(1)?, row.get(2)?, row.get(3)?) else {
                continue;
            };
            let state = state(&subject, known, &none, &saved, Some(store_dir));
            if state != known {
                changes.push((row.get(0)?, state));
            }
        }
    }

    put(conn, &changes)
}

/// The named tracks, looked up on disk one by one. Answers the ones that changed.
pub fn settle(conn: &mut Connection, ids: &[i64], store_dir: &Path) -> rusqlite::Result<Vec<i64>> {
    let mut changes = Vec::new();
    {
        let mut stmt =
            conn.prepare_cached("SELECT source, path, sub, lyrics FROM tracks WHERE id = ?1")?;
        for &id in ids {
            let mut rows = stmt.query([id])?;
            let Some(row) = rows.next()? else {
                continue;
            };
            let known: u8 = row.get(3)?;
            let Some(subject) = subject_of(row.get(0)?, row.get(1)?, row.get(2)?) else {
                continue;
            };

            let state = if marked_none(&subject, Some(store_dir)) {
                NONE
            } else if sheet_text(&subject, Some(store_dir)).is_some() {
                SHEET
            } else {
                0
            };
            if state != known & !TAG {
                changes.push((id, state));
            }
        }
    }

    put(conn, &changes)?;
    Ok(changes.into_iter().map(|(id, _)| id).collect())
}

/// The library's rows for a lyrics subject: a file's, every cue track of an image included, or
/// the one of a server or a plugin.
pub fn tracks(conn: &Connection, subject: &Subject) -> rusqlite::Result<Vec<i64>> {
    let (source, path, sub) = match subject {
        Subject::File(path) => (crate::cue::LOCAL.into(), path.clone(), None),

        Subject::Remote(id) => {
            let Some(fragment) = id.strip_prefix("track:") else {
                return Ok(Vec::new());
            };
            let key = crate::cue::TrackKey::from_fragment(fragment, |_| false);
            (key.source, key.path, Some(key.sub))
        }
    };

    conn.prepare_cached(
        "SELECT id FROM tracks WHERE source = ?1 AND path = ?2 AND (?3 IS NULL OR sub = ?3)",
    )?
    .query_map(params![source, path.to_string_lossy(), sub], |row| {
        row.get(0)
    })?
    .collect()
}

/// Whether a track shows lyrics, as a projection holds it.
pub fn shown(conn: &Connection, id: i64) -> rusqlite::Result<u8> {
    conn.prepare_cached(&format!("SELECT {SHOWN} FROM tracks WHERE id = ?1"))?
        .query_row([id], |row| row.get(0))
}

/// A local track with no lyrics, with what a lookup asks by.
#[derive(Clone, Debug, PartialEq)]
pub struct Bare {
    pub id: i64,
    pub artist: String,
    pub title: String,
    pub album: String,
    pub duration_ms: u32,
}

/// The local tracks known to have no lyrics that have a title and an artist to look them up by.
/// A cue sheet's tracks are left out: a sheet belongs to the whole image, so one song's lyrics
/// would show for all of them. A track marked as having none reads the same in `SHOWN`, and it's
/// left out too.
pub fn bare(conn: &Connection) -> rusqlite::Result<Vec<Bare>> {
    conn.prepare_cached(&format!("{} ORDER BY path", bare_sql()))?
        .query_map([], read_bare)?
        .collect()
}

/// One of them again, None once it has lyrics or is gone.
pub fn still_bare(conn: &Connection, id: i64) -> rusqlite::Result<Option<Bare>> {
    use rusqlite::OptionalExtension;

    conn.prepare_cached(&format!("{} AND id = ?1", bare_sql()))?
        .query_row([id], read_bare)
        .optional()
}

fn bare_sql() -> String {
    format!(
        "SELECT id, artist, title, album, duration_ms FROM tracks
          WHERE source = 'local' AND sub = 0 AND artist <> '' AND title <> ''
            AND lyrics & 4 = 0 AND {SHOWN} = 0"
    )
}

fn read_bare(row: &rusqlite::Row<'_>) -> rusqlite::Result<Bare> {
    Ok(Bare {
        id: row.get(0)?,
        artist: row.get(1)?,
        title: row.get(2)?,
        album: row.get(3)?,
        duration_ms: row.get(4)?,
    })
}

/// The files a sheet at `path` could belong to: each audio file beside it whose name it has.
pub fn tracks_of(path: &Path) -> Vec<std::path::PathBuf> {
    let Some(dir) = path.parent() else {
        return Vec::new();
    };
    let named = beside(path);

    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| crate::scanner::is_audio(path))
        .filter(|path| beside(path) == named || path.to_string_lossy().to_lowercase() == named)
        .collect()
}

/// Whether a path is named like a lyric sheet.
pub(super) fn is_sheet_name(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| SIDECAR_EXTS.iter().any(|x| ext.eq_ignore_ascii_case(x)))
}

/// A row's lyrics subject. A station's songs have sheets, the station itself has none.
fn subject_of(source: String, path: String, sub: u16) -> Option<Subject> {
    use crate::cue::{Origin, TrackKey};

    match Origin::of(&source) {
        Origin::Local => Some(Subject::File(path.into())),

        Origin::Radio | Origin::Unknown => None,

        Origin::Plugin | Origin::Subsonic => {
            let key = TrackKey {
                source: source.into(),
                path: path.into(),
                sub,
            };
            Some(Subject::remote(&key.to_fragment()))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::exclude::Exclusions;
    use crate::lyrics::{self, Source};
    use crate::{links, scanner, writer};

    struct Library {
        _tmp: tempfile::TempDir,
        root: PathBuf,
        saved: PathBuf,
        conn: Connection,
    }

    impl Library {
        fn new(tracks: &[&str]) -> Library {
            let tmp = tempfile::tempdir().unwrap();
            let root = writer::scratch(&tmp, "music");
            for name in tracks {
                writer::mp3_file(&root, name);
            }
            let saved = tmp.path().join("lyrics");
            std::fs::create_dir_all(&saved).unwrap();
            let conn = store::open(&tmp.path().join("library.db")).unwrap();
            store::init_schema(&conn).unwrap();

            Library {
                _tmp: tmp,
                root,
                saved,
                conn,
            }
        }

        fn scan(&mut self) -> usize {
            scanner::scan_with(
                &mut self.conn,
                &self.root,
                &Exclusions::default(),
                Some(&self.saved),
                |_, _, _| true,
            )
            .unwrap()
            .indexed
        }

        fn subject(&self, name: &str) -> Subject {
            Subject::File(self.root.join(name))
        }

        fn id(&self, name: &str) -> i64 {
            tracks(&self.conn, &self.subject(name)).unwrap()[0]
        }

        /// The tracks said to have lyrics, checked against what a load finds.
        fn with_lyrics(&self) -> Vec<String> {
            let mut names: Vec<String> = std::fs::read_dir(&self.root)
                .unwrap()
                .flatten()
                .map(|entry| entry.file_name().into_string().unwrap())
                .filter(|name| name.ends_with(".mp3"))
                .filter(|name| {
                    let said = self.said(self.id(name)) == Some(true);
                    let loads = lyrics::load(&self.subject(name), Some(&self.saved)).is_some();
                    assert_eq!(said, loads, "{name}");
                    said
                })
                .collect();
            names.sort();
            names
        }

        fn said(&self, id: i64) -> Option<bool> {
            known(shown(&self.conn, id).unwrap())
        }

        fn settle(&mut self, name: &str) -> usize {
            let id = self.id(name);
            settle(&mut self.conn, &[id], &self.saved).unwrap().len()
        }
    }

    #[test]
    fn a_scan_finds_lyrics_wherever_a_load_does() {
        let mut library = Library::new(&[
            "bare.mp3",
            "beside.mp3",
            "blank.mp3",
            "full.mp3",
            "marked.mp3",
            "saved.mp3",
            "tagged.mp3",
        ]);
        let root = library.root.clone();
        std::fs::write(root.join("beside.lrc"), "[00:01.00]One").unwrap();
        std::fs::write(root.join("full.mp3.txt"), "One").unwrap();
        std::fs::write(root.join("blank.txt"), " \n").unwrap();
        std::fs::write(root.join("notes.txt"), "Nothing to do with a track").unwrap();
        std::fs::write(root.join("marked.lrc"), "One").unwrap();
        lyrics::set_marked_none(&library.subject("marked.mp3"), &library.saved, true).unwrap();

        let store = |name: &str, target: Source| {
            lyrics::save(&library.subject(name), &target, "One", Some(&library.saved)).unwrap();
        };
        store("tagged.mp3", Source::Tag);
        let file = store_file(&library.saved, &library.subject("saved.mp3"));
        store("saved.mp3", Source::Store(file));

        library.scan();

        let all = ["beside.mp3", "full.mp3", "saved.mp3", "tagged.mp3"];
        assert_eq!(library.with_lyrics(), all);
        assert_eq!(library.scan(), 0, "nothing read again");
        assert_eq!(library.with_lyrics(), all);
    }

    #[test]
    fn lyrics_in_a_tag_are_found_in_each_format() {
        let mut library = Library::new(&[]);
        let root = library.root.clone();
        let files = [
            writer::mp3_file(&root, "a.mp3"),
            writer::flac_file(&root, "a.flac"),
            writer::opus_file(&root, "a.opus"),
            writer::wavpack_file(&root, "a.wv"),
            writer::ape_file(&root, "a.ape"),
            writer::musepack_file(&root, "a.mpc"),
        ];
        for file in &files {
            let subject = Subject::File(file.clone());
            lyrics::save(&subject, &Source::Tag, "One", None).unwrap();
        }

        library.scan();

        for file in &files {
            let id = tracks(&library.conn, &Subject::File(file.clone())).unwrap()[0];
            assert_eq!(library.said(id), Some(true), "{}", file.display());
        }
    }

    #[test]
    fn a_sheet_that_comes_or_goes_counts_though_its_track_is_unchanged() {
        let mut library = Library::new(&["one.mp3", "two.mp3"]);
        library.scan();
        assert!(library.with_lyrics().is_empty());

        std::fs::write(library.root.join("one.lrc"), "One").unwrap();
        assert_eq!(library.scan(), 0);
        assert_eq!(library.with_lyrics(), ["one.mp3"]);

        std::fs::remove_file(library.root.join("one.lrc")).unwrap();
        assert_eq!(library.scan(), 0);
        assert!(library.with_lyrics().is_empty());
    }

    #[test]
    fn a_track_settles_as_its_lyrics_are_saved_marked_and_deleted() {
        let mut library = Library::new(&["one.mp3"]);
        library.scan();
        let subject = library.subject("one.mp3");
        let saved = library.saved.clone();

        let beside = Source::Sidecar(lyrics::default_sidecar(&library.root.join("one.mp3")));
        lyrics::save(&subject, &beside, "One", Some(&saved)).unwrap();
        assert_eq!(library.settle("one.mp3"), 1);
        assert_eq!(library.with_lyrics(), ["one.mp3"]);
        assert_eq!(library.settle("one.mp3"), 0, "nothing left to change");

        lyrics::set_marked_none(&subject, &saved, true).unwrap();
        library.settle("one.mp3");
        assert!(library.with_lyrics().is_empty());

        lyrics::set_marked_none(&subject, &saved, false).unwrap();
        library.settle("one.mp3");
        assert_eq!(library.with_lyrics(), ["one.mp3"]);

        lyrics::wipe(&subject, Some(&saved)).unwrap();
        library.settle("one.mp3");
        assert!(library.with_lyrics().is_empty());
    }

    #[test]
    fn a_save_into_the_tag_leaves_the_file_owed_a_read() {
        let mut library = Library::new(&["one.mp3"]);
        library.scan();
        let path = library.root.join("one.mp3");
        assert!(!scanner::is_stale(&library.conn, &path));

        let subject = library.subject("one.mp3");
        lyrics::save(&subject, &Source::Tag, &"One\n".repeat(2000), None).unwrap();
        assert!(scanner::is_stale(&library.conn, &path));

        scanner::reindex(&mut library.conn, &[path]).unwrap();
        assert_eq!(library.with_lyrics(), ["one.mp3"]);
    }

    #[test]
    fn a_linked_track_shows_the_others_lyrics_unless_marked() {
        let mut library = Library::new(&["one.mp3", "two.mp3", "three.mp3"]);
        std::fs::write(library.root.join("one.lrc"), "One").unwrap();
        library.scan();
        let (one, two) = (library.id("one.mp3"), library.id("two.mp3"));
        links::link(&mut library.conn, &[one, two]).unwrap();

        assert_eq!(library.said(two), Some(true));
        assert_eq!(library.said(library.id("three.mp3")), Some(false));

        let subject = library.subject("two.mp3");
        lyrics::set_marked_none(&subject, &library.saved, true).unwrap();
        library.settle("two.mp3");
        assert_eq!(library.said(two), Some(false));
        assert_eq!(library.said(one), Some(true));
    }

    #[test]
    fn a_track_with_no_file_has_the_lyrics_rox_saved_for_it() {
        let mut library = Library::new(&[]);
        library
            .conn
            .execute(
                "INSERT INTO tracks (source, path, title, artist, album_artist, album, genre,
                                     year, track_no, duration_ms, size, mtime)
                 VALUES ('plugin:demo', 'a', 'P', '', '', '', '', 0, 0, 0, 0, 600),
                        ('plugin:demo', 'b', 'P', '', '', '', '', 0, 0, 0, 0, 600),
                        ('radio', 'http://x', 'P', '', '', '', '', 0, 0, 0, 0, 0)",
                [],
            )
            .unwrap();
        let subject = Subject::remote("plugin:demo|a");
        let file = store_file(&library.saved, &subject);
        lyrics::save(&subject, &Source::Store(file), "One", Some(&library.saved)).unwrap();

        settle_remote(&mut library.conn, &library.saved).unwrap();
        let ids = tracks(&library.conn, &subject).unwrap();
        assert_eq!(ids.len(), 1);
        assert_eq!(library.said(ids[0]), Some(true));
        let other = tracks(&library.conn, &Subject::remote("plugin:demo|b")).unwrap();
        assert_eq!(library.said(other[0]), None, "its plugin may have some");

        lyrics::wipe(&subject, Some(&library.saved)).unwrap();
        assert_eq!(
            settle(&mut library.conn, &ids, &library.saved).unwrap(),
            ids
        );
        assert_eq!(library.said(ids[0]), None);
    }

    #[test]
    fn a_file_owed_a_read_isnt_said_to_have_none() {
        let mut library = Library::new(&["one.mp3"]);
        library.scan();
        let id = library.id("one.mp3");
        assert_eq!(library.said(id), Some(false));

        library
            .conn
            .execute("UPDATE tracks SET mtime = -mtime", [])
            .unwrap();
        assert_eq!(library.said(id), None);

        library.scan();
        assert_eq!(library.said(id), Some(false));
    }

    #[test]
    fn a_sheets_name_leads_back_to_its_track() {
        let library = Library::new(&["one.mp3", "two.mp3"]);
        let one = [library.root.join("one.mp3")];

        assert_eq!(tracks_of(&library.root.join("one.lrc")), one);
        assert_eq!(tracks_of(&library.root.join("one.mp3.txt")), one);
        assert!(tracks_of(&library.root.join("on.lrc")).is_empty());
    }

    #[test]
    fn a_load_reaches_linked_tracks_by_their_id() {
        let library = Library::new(&[]);
        let plan: Vec<String> = library
            .conn
            .prepare(&format!("EXPLAIN QUERY PLAN SELECT {SHOWN} FROM tracks"))
            .unwrap()
            .query_map([], |row| row.get(3))
            .unwrap()
            .map(Result::unwrap)
            .collect();

        let linked = plan.iter().filter(|step| step.starts_with("SEARCH t "));
        for step in linked.clone() {
            assert!(step.contains("INTEGER PRIMARY KEY"), "{step}");
        }
        assert_eq!(linked.count(), 1, "{plan:?}");
    }
}
