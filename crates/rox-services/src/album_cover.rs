//! A front cover for an album that has none: finding one online to suggest, and writing one into
//! the album's files. Nothing here draws. A suggestion is only bytes, and the only thing that
//! writes is [`give`] and the [`commit`] under it, which the cover editor saves through too.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use gpui::{AsyncApp, Entity, SharedString};
use rox_library::art::{self, Cover};
use rox_library::cue::TrackKey;
use rox_library::text_tags::first_name;
use rox_library::writer::{self, Edit, PicChange, PicKind};
use rox_net::providers::{self, ArtCandidate, TrackQuery};

use crate::catalog::Library;
use crate::radio_art::best_match;

/// How long an album has to stay on show before it's searched for, so skipping through tracks
/// asks for nothing.
const SETTLE: Duration = Duration::from_millis(1500);

/// Fetched pictures kept for a return to their album. Each can be up to 20 MB.
const KEPT: usize = 4;

#[derive(Clone, Debug, PartialEq)]
pub struct Album {
    pub artist: String,
    pub title: String,
    /// Local files only, the ones a cover could be written to.
    pub tracks: Vec<TrackKey>,
}

impl Album {
    /// The album a local track is on. Without both names it's that track alone: tracks missing
    /// one are filed together whether or not they belong to the same record.
    pub fn of(library: &Library, key: &TrackKey) -> Option<Self> {
        if !key.is_local() {
            return None;
        }

        let (id, meta) = library.resolve_key(key)?;
        let mut album = Album {
            artist: meta.album_artist,
            title: meta.album,
            tracks: Vec::new(),
        };

        let ids = match album.named() {
            true => library.local_ids(&library.album_ids(id)),
            false => vec![id],
        };
        album.tracks = library.keys_for(&ids).ok()?;

        (!album.tracks.is_empty()).then_some(album)
    }

    /// Whether there's an artist and a title to search by.
    pub fn named(&self) -> bool {
        !self.artist.trim().is_empty() && !self.title.trim().is_empty()
    }

    fn query(&self) -> TrackQuery {
        TrackQuery {
            artist: first_name(&self.artist).to_string(),
            title: String::new(),
            album: self.title.clone(),
            duration_secs: None,
        }
    }

    /// Whether any of the files takes a front cover. Reads the files.
    pub fn takes_cover(&self) -> bool {
        self.tracks
            .iter()
            .any(|track| writer::picture_kinds(&track.path).contains(&PicKind::Front))
    }

    /// Whether any of the files shows a cover, its own or its folder's. One still downloading
    /// counts. Reads the files.
    fn has_cover(&self) -> bool {
        self.tracks
            .iter()
            .any(|track| !matches!(art::cover_art_source(&track.path), Cover::None))
    }
}

#[derive(Debug, PartialEq)]
pub struct Picture {
    pub bytes: Vec<u8>,
    pub mime: String,
}

trait Net: Send + Sync {
    fn online(&self) -> bool;
    fn search(&self, query: &TrackQuery) -> Result<Vec<ArtCandidate>, String>;
    fn fetch(&self, url: &str) -> Result<Vec<u8>, String>;
}

struct Providers;

impl Net for Providers {
    // Read again here because the switch can go off while an album settles.
    fn online(&self) -> bool {
        providers::suggest_covers() && providers::art_online()
    }

    fn search(&self, query: &TrackQuery) -> Result<Vec<ArtCandidate>, String> {
        providers::search_art(query)
    }

    fn fetch(&self, url: &str) -> Result<Vec<u8>, String> {
        providers::fetch_image(url)
    }
}

/// What this session has already asked for, shared by every panel.
struct Finder {
    net: Box<dyn Net>,
    /// Held across a search, so two panels on one album make one request.
    searching: Mutex<()>,
    picks: Mutex<HashMap<(String, String), Option<String>>>,
    pictures: Mutex<VecDeque<(String, Arc<Picture>)>>,
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|e| e.into_inner())
}

impl Finder {
    fn new(net: impl Net + 'static) -> Arc<Self> {
        Arc::new(Finder {
            net: Box::new(net),
            searching: Mutex::default(),
            picks: Mutex::default(),
            pictures: Mutex::default(),
        })
    }

    /// The address of the album's best match. The first answer stands for the session, a failed
    /// search's included.
    fn pick(&self, album: &Album) -> Option<String> {
        let key = (album.artist.clone(), album.title.clone());
        let _one_at_a_time = held(&self.searching);
        if let Some(pick) = held(&self.picks).get(&key) {
            return pick.clone();
        }

        if !self.net.online() {
            return None;
        }

        let query = album.query();
        let pick = match self.net.search(&query) {
            Ok(found) => best_match(&query, &found).map(|best| best.full_url.clone()),
            Err(e) => {
                log::warn!("cover suggestion: search failed: {e}");
                None
            }
        };
        held(&self.picks).insert(key, pick.clone());
        pick
    }

    fn picture(&self, url: &str) -> Option<Arc<Picture>> {
        if let Some((_, kept)) = held(&self.pictures).iter().find(|(from, _)| from == url) {
            return Some(kept.clone());
        }

        let bytes = match self.net.fetch(url) {
            Ok(bytes) => bytes,
            Err(e) => {
                log::warn!("cover suggestion: fetch failed: {e}");
                return None;
            }
        };
        let mime = image::guess_format(&bytes).ok()?.to_mime_type().to_string();
        let picture = Arc::new(Picture { bytes, mime });

        let mut pictures = held(&self.pictures);
        pictures.push_back((url.to_string(), picture.clone()));
        if pictures.len() > KEPT {
            pictures.pop_front();
        }
        Some(picture)
    }

    async fn suggest(self: Arc<Self>, album: Album, cx: &mut AsyncApp) -> Option<Arc<Picture>> {
        let background = cx.background_executor().clone();
        background.timer(SETTLE).await;

        // Two steps, so a caller that drops this during the search never asks for the picture.
        let finder = self.clone();
        let url = background
            .spawn(async move {
                // Half a name matches too much to show a cover on trust.
                let wanted = album.named() && !album.has_cover();
                wanted.then(|| finder.pick(&album)).flatten()
            })
            .await?;
        background.spawn(async move { self.picture(&url) }).await
    }
}

/// The best online match for an album that has no cover, once the album has been wanted for a
/// moment. Dropping the future drops whatever it hasn't started.
pub async fn suggest(album: Album, cx: &mut AsyncApp) -> Option<Arc<Picture>> {
    static FINDER: OnceLock<Arc<Finder>> = OnceLock::new();
    let finder = FINDER.get_or_init(|| Finder::new(Providers)).clone();

    finder.suggest(album, cx).await
}

/// Cuts the edits down to one a file. A cue track's cover is its image's, shown for every track
/// cut from it, so an image is written only when `picked` holds all of those tracks. Returns
/// whether an image was left out for that.
pub fn whole_images(edits: &mut Vec<Edit>, picked: &[(PathBuf, u16)]) -> bool {
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut partial = false;
    edits.retain(|edit| {
        if !seen.insert(edit.path.clone()) {
            return false;
        }

        let subs: Vec<u16> = picked
            .iter()
            .filter(|(path, sub)| *path == edit.path && *sub != 0)
            .map(|(_, sub)| *sub)
            .collect();
        if subs.is_empty() {
            return true;
        }

        let whole =
            writer::cue_tracks(&edit.path).is_some_and(|all| all.iter().all(|n| subs.contains(n)));
        partial |= !whole;
        whole
    });

    partial
}

/// How a run of writes went.
#[derive(Default)]
pub struct Saved {
    pub committed: Vec<Edit>,
    failures: usize,
    first_error: Option<String>,
}

impl Saved {
    pub fn error(&self) -> Option<SharedString> {
        let error = self.first_error.clone()?;

        Some(match self.failures > 1 {
            true => rox_i18n::t!(
                "cover-editor-save-errors",
                count = self.failures as u64,
                error = error
            ),
            false => error.into(),
        })
    }
}

/// Writes the edits one file at a time and tells the library. `step` runs after each file, and
/// answering false stops there. What was written by then still reaches the library.
pub async fn commit(
    library: &Entity<Library>,
    edits: Vec<Edit>,
    cx: &mut AsyncApp,
    mut step: impl FnMut(&mut AsyncApp) -> bool,
) -> Saved {
    let mut saved = Saved::default();
    for edit in edits {
        // Noted first so its watch batch is suppressed: apply_edits notes too late.
        let noted = library.update(cx, |library, _| {
            library.note_self_write([edit.path.clone()])
        });
        if noted.is_err() {
            return saved;
        }

        let (edit, result) = cx
            .background_executor()
            .spawn(async move {
                let result = writer::commit_with(&edit.path, &edit.changes, &edit.pictures);
                (edit, result)
            })
            .await;
        match result {
            Ok(()) => saved.committed.push(edit),

            Err(e) => {
                saved.failures += 1;
                if saved.first_error.is_none() {
                    let name = edit
                        .path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| edit.path.display().to_string());
                    let reason = crate::tag_errors::describe(&e);
                    saved.first_error = Some(format!("{name}: {reason}"));
                }
            }
        }

        if !step(cx) {
            break;
        }
    }

    if !saved.committed.is_empty() {
        library
            .update(cx, |library, cx| {
                library.apply_edits(&saved.committed, &[], cx)
            })
            .ok();
    }
    saved
}

/// The writes that give an album's files `picture` as their front cover. A file that has a front
/// cover keeps it, and one that can't take a cover is left alone. Reads the files.
fn front_edits(album: &Album, picture: &Picture) -> Result<Vec<Edit>, SharedString> {
    let takes: Vec<&TrackKey> = album
        .tracks
        .iter()
        .filter(|track| writer::picture_kinds(&track.path).contains(&PicKind::Front))
        .collect();
    if takes.is_empty() {
        return Err(rox_i18n::t!("cover-editor-no-slots"));
    }

    let mut edits: Vec<Edit> = takes
        .into_iter()
        .filter(|track| {
            // A file that can't be read goes on to the write, which says why.
            writer::read_pictures(&track.path)
                .map_or(true, |held| held.iter().all(|(k, ..)| *k != PicKind::Front))
        })
        .map(|track| Edit {
            path: track.path.clone(),
            changes: Vec::new(),
            pictures: vec![PicChange {
                kind: PicKind::Front,
                data: Some((picture.bytes.clone(), picture.mime.clone())),
            }],
        })
        .collect();

    let picked: Vec<(PathBuf, u16)> = album
        .tracks
        .iter()
        .map(|track| (track.path.clone(), track.sub))
        .collect();
    let partial = whole_images(&mut edits, &picked);
    if partial && edits.is_empty() {
        return Err(rox_i18n::t!("tag-cue-cover"));
    }

    Ok(edits)
}

/// Writes `picture` into the album's files that have no front cover. The error is a line to show.
pub async fn give(
    library: &Entity<Library>,
    album: Album,
    picture: Arc<Picture>,
    cx: &mut AsyncApp,
) -> Result<(), SharedString> {
    let edits = cx
        .background_executor()
        .spawn(async move { front_edits(&album, &picture) })
        .await?;

    match commit(library, edits, cx, |_| true).await.error() {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use gpui::TestAppContext;
    use rox_library::{rusqlite, store};

    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nnot much of a picture";

    #[derive(Default)]
    struct Log {
        off: AtomicBool,
        fails: AtomicBool,
        searches: AtomicUsize,
        fetches: AtomicUsize,
    }

    impl Log {
        fn counts(&self) -> (usize, usize) {
            (
                self.searches.load(Ordering::SeqCst),
                self.fetches.load(Ordering::SeqCst),
            )
        }
    }

    struct Fake(Arc<Log>, Vec<ArtCandidate>);

    impl Net for Fake {
        fn online(&self) -> bool {
            !self.0.off.load(Ordering::SeqCst)
        }

        fn search(&self, _: &TrackQuery) -> Result<Vec<ArtCandidate>, String> {
            self.0.searches.fetch_add(1, Ordering::SeqCst);
            match self.0.fails.load(Ordering::SeqCst) {
                true => Err("no connection".to_string()),
                false => Ok(self.1.clone()),
            }
        }

        fn fetch(&self, url: &str) -> Result<Vec<u8>, String> {
            self.0.fetches.fetch_add(1, Ordering::SeqCst);
            Ok([PNG, url.as_bytes()].concat())
        }
    }

    fn candidate(artist: &str, album: &str, side: u32) -> ArtCandidate {
        ArtCandidate {
            provider: "test",
            album: album.to_string(),
            artist: artist.to_string(),
            thumb_url: String::new(),
            full_url: format!("{artist}/{album}/{side}"),
            width: side,
            height: side,
        }
    }

    fn finder(found: Vec<ArtCandidate>) -> (Arc<Log>, Arc<Finder>) {
        let log = Arc::new(Log::default());
        (log.clone(), Finder::new(Fake(log, found)))
    }

    fn album(title: &str, files: &[&Path]) -> Album {
        Album {
            artist: "Air".to_string(),
            title: title.to_string(),
            tracks: files
                .iter()
                .map(|path| TrackKey::from(path.to_path_buf()))
                .collect(),
        }
    }

    fn opus(dir: &Path, name: &str) -> PathBuf {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../rox-playback/tests/fixtures/tone-440.opus");
        let path = dir.join(name);
        std::fs::copy(fixture, &path).unwrap();
        path
    }

    fn picture(tail: &str) -> Picture {
        Picture {
            bytes: [PNG, tail.as_bytes()].concat(),
            mime: "image/png".to_string(),
        }
    }

    fn write(edits: Vec<Edit>) {
        for edit in edits {
            writer::commit_with(&edit.path, &edit.changes, &edit.pictures).unwrap();
        }
    }

    fn front(path: &Path) -> Option<Vec<u8>> {
        writer::read_pictures(path)
            .unwrap()
            .into_iter()
            .find(|(kind, ..)| *kind == PicKind::Front)
            .map(|(_, bytes, _)| bytes)
    }

    #[test]
    fn the_closest_match_is_picked_over_the_largest() {
        let (_, finder) = finder(vec![
            candidate("Somebody Else", "Another Record", 3000),
            candidate("Air", "Moon Safari", 600),
        ]);

        let pick = finder.pick(&album("Moon Safari", &[]));
        assert_eq!(pick.as_deref(), Some("Air/Moon Safari/600"));
    }

    #[test]
    fn nothing_close_enough_is_no_suggestion() {
        let (_, finder) = finder(vec![candidate("Somebody Else", "Another Record", 3000)]);
        assert_eq!(finder.pick(&album("Moon Safari", &[])), None);
    }

    #[test]
    fn an_album_is_searched_once_a_session_even_when_the_search_fails() {
        let (log, finder) = finder(vec![candidate("Air", "Moon Safari", 600)]);
        log.fails.store(true, Ordering::SeqCst);

        assert_eq!(finder.pick(&album("Moon Safari", &[])), None);
        log.fails.store(false, Ordering::SeqCst);
        assert_eq!(finder.pick(&album("Moon Safari", &[])), None);
        assert_eq!(log.counts().0, 1);

        finder.pick(&album("Talkie Walkie", &[]));
        assert_eq!(log.counts().0, 2, "another album is its own search");
    }

    #[test]
    fn providers_switched_off_search_nothing_and_use_up_nothing() {
        let (log, finder) = finder(vec![candidate("Air", "Moon Safari", 600)]);
        log.off.store(true, Ordering::SeqCst);
        assert_eq!(finder.pick(&album("Moon Safari", &[])), None);
        assert_eq!(log.counts().0, 0);

        log.off.store(false, Ordering::SeqCst);
        assert!(finder.pick(&album("Moon Safari", &[])).is_some());
    }

    #[test]
    fn a_picture_is_fetched_once_while_it_is_kept() {
        let (log, finder) = finder(Vec::new());
        let first = finder.picture("a").unwrap();
        assert_eq!(first.mime, "image/png");
        assert!(Arc::ptr_eq(&first, &finder.picture("a").unwrap()));
        assert_eq!(log.counts().1, 1);

        for url in ["b", "c", "d", "e"] {
            finder.picture(url);
        }
        finder.picture("a");
        assert_eq!(log.counts().1, 6, "only the last few are kept");
    }

    #[gpui::test]
    async fn an_album_skipped_past_is_never_searched(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let file = opus(tmp.path(), "a.opus");
        let (log, finder) = finder(vec![candidate("Air", "Moon Safari", 600)]);

        let start = |cx: &mut TestAppContext| {
            let (finder, album) = (finder.clone(), album("Moon Safari", &[&file]));
            cx.spawn(async move |mut cx| finder.suggest(album, &mut cx).await)
        };

        let skipped = start(cx);
        cx.executor().advance_clock(SETTLE / 2);
        cx.run_until_parked();
        drop(skipped);
        cx.executor().advance_clock(SETTLE * 2);
        cx.run_until_parked();
        assert_eq!(log.counts(), (0, 0));

        let stayed = start(cx);
        cx.executor().advance_clock(SETTLE);
        cx.run_until_parked();
        assert!(stayed.await.is_some());
        assert_eq!(log.counts(), (1, 1));
        assert_eq!(front(&file), None, "a suggestion writes nothing");
    }

    #[gpui::test]
    async fn an_album_with_a_cover_on_another_track_is_not_searched(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let (bare, covered) = (opus(tmp.path(), "a.opus"), opus(tmp.path(), "b.opus"));
        write(front_edits(&album("Moon Safari", &[&covered]), &picture("own")).unwrap());

        let (log, finder) = finder(vec![candidate("Air", "Moon Safari", 600)]);
        let album = album("Moon Safari", &[&bare, &covered]);
        let asked = cx.spawn(async move |mut cx| finder.suggest(album, &mut cx).await);
        cx.executor().advance_clock(SETTLE);
        cx.run_until_parked();

        assert!(asked.await.is_none());
        assert_eq!(log.counts(), (0, 0));
    }

    #[test]
    fn a_confirmed_cover_goes_into_the_bare_files_and_no_others() {
        let tmp = tempfile::tempdir().unwrap();
        let (bare, covered) = (opus(tmp.path(), "a.opus"), opus(tmp.path(), "b.opus"));
        let text = tmp.path().join("c.txt");
        std::fs::write(&text, "not audio").unwrap();
        write(front_edits(&album("Moon Safari", &[&covered]), &picture("own")).unwrap());

        let whole = album("Moon Safari", &[&bare, &covered, &text]);
        assert!(whole.takes_cover());
        let edits = front_edits(&whole, &picture("found")).unwrap();
        let paths: Vec<_> = edits.iter().map(|edit| edit.path.clone()).collect();
        assert_eq!(paths, std::slice::from_ref(&bare));

        write(edits);
        assert_eq!(front(&bare), Some(picture("found").bytes));
        assert_eq!(front(&covered), Some(picture("own").bytes));
        assert!(front_edits(&whole, &picture("again")).unwrap().is_empty());
    }

    #[test]
    fn an_album_of_files_that_take_no_cover_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let text = tmp.path().join("c.txt");
        std::fs::write(&text, "not audio").unwrap();

        let album = album("Moon Safari", &[&text]);
        assert!(!album.takes_cover());
        assert!(front_edits(&album, &picture("found")).is_err());
    }

    #[test]
    fn a_cue_image_is_written_once_and_only_whole() {
        let tmp = tempfile::tempdir().unwrap();
        let image = opus(tmp.path(), "album.opus");
        let sheet = "TITLE \"Moon Safari\"\nPERFORMER \"Air\"\nFILE \"album.opus\" WAVE\n  \
                     TRACK 01 AUDIO\n    TITLE \"One\"\n    INDEX 01 00:00:00\n  \
                     TRACK 02 AUDIO\n    TITLE \"Two\"\n    INDEX 01 00:00:20\n";
        std::fs::write(tmp.path().join("album.cue"), sheet).unwrap();
        assert_eq!(writer::cue_tracks(&image), Some(vec![1, 2]));

        let mut cut = album("Moon Safari", &[&image, &image]);
        cut.tracks[0].sub = 1;
        cut.tracks[1].sub = 2;
        assert_eq!(front_edits(&cut, &picture("found")).unwrap().len(), 1);

        cut.tracks.pop();
        assert!(front_edits(&cut, &picture("found")).is_err());
    }

    #[test]
    fn an_album_is_its_local_tracks_and_a_track_missing_a_name_stands_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        let conn = store::open(&db).unwrap();
        store::init_schema(&conn).unwrap();
        for (path, artist, title) in [
            ("/m/1.flac", "Air", "Moon Safari"),
            ("/m/2.flac", "Air", "Moon Safari"),
            ("/m/3.flac", "Air", "Talkie Walkie"),
            ("/m/4.flac", "", "Moon Safari"),
            ("/m/5.flac", "Air", ""),
        ] {
            conn.execute(
                "INSERT INTO tracks (path, title, artist, album_artist, album, genre, year,
                                     disc_no, track_no, duration_ms, codec, bitrate,
                                     sample_rate, bit_depth, size, mtime)
                 VALUES (?1, 'Song', ?2, ?2, ?3, '', 1998, 1, 1, 1000, 'flac', 900,
                         44100, 16, 1, 1)",
                rusqlite::params![path, artist, title],
            )
            .unwrap();
        }

        let library = Library::loaded_at(db);
        let of = |path: &str| Album::of(&library, &TrackKey::from(PathBuf::from(path)));

        let found = of("/m/2.flac").unwrap();
        assert_eq!((&*found.artist, &*found.title), ("Air", "Moon Safari"));
        let mut paths: Vec<_> = found.tracks.iter().map(|key| key.path.clone()).collect();
        paths.sort();
        assert_eq!(
            paths,
            [PathBuf::from("/m/1.flac"), PathBuf::from("/m/2.flac")]
        );

        for (path, artist, title) in [("/m/4.flac", "", "Moon Safari"), ("/m/5.flac", "Air", "")] {
            let alone = of(path).unwrap();
            assert_eq!((&*alone.artist, &*alone.title), (artist, title));
            assert!(!alone.named());

            let paths: Vec<_> = alone.tracks.iter().map(|key| key.path.clone()).collect();
            assert_eq!(paths, [PathBuf::from(path)]);
        }

        assert!(found.named());
        assert_eq!(of("/m/missing.flac"), None);

        let elsewhere = TrackKey {
            source: rox_library::cue::source_id("plugin:somewhere"),
            path: PathBuf::from("/m/1.flac"),
            sub: 0,
        };
        assert_eq!(Album::of(&library, &elsewhere), None);
    }
}
