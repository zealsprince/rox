use std::collections::{HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::UNIX_EPOCH;

use lofty::file::TaggedFile;
use lofty::flac::FlacFile;
use lofty::iff::aiff::AiffFile;
use lofty::iff::wav::WavFile;
use lofty::mpeg::MpegFile;
use lofty::ogg::{OpusFile, VorbisFile};
use lofty::prelude::*;
use rayon::prelude::*;
use rusqlite::Connection;

use crate::TrackRow;
use crate::exclude::Exclusions;
use crate::store;

/// Shared by the scan and external opens. No video containers: a scan must not swallow films.
pub const EXTENSIONS: &[&str] = &[
    "flac", "mp3", "wav", "ogg", "oga", "opus", "m4a", "m4b", "aac", "aif", "aiff", "aifc", "mka",
    "caf", "wv", "ape", "mpc",
];

pub const CUE_EXTENSION: &str = "cue";
const BATCH: usize = 512;

#[derive(Clone, Default)]
pub struct ScanSummary {
    pub indexed: usize,
    pub unchanged: usize,
    pub untagged: usize,
    pub removed: usize,
    pub unreachable: usize,
    pub aborted: bool,
}

/// An unplugged drive or a dropped mount reads as an empty folder to the walk, so nothing gets
/// pruned against a root that doesn't list.
pub fn root_listable(root: &Path) -> bool {
    std::fs::read_dir(root).is_ok()
}

/// An unmounted drive leaves its mount point behind, listable and empty, so a root has to hold
/// something. Reads one entry, never the whole folder.
pub fn root_present(root: &Path) -> bool {
    std::fs::read_dir(root).is_ok_and(|mut entries| entries.next().is_some())
}

/// A root that won't list, or an empty one the library still holds tracks under. A fresh empty
/// folder is just empty.
pub fn root_unreachable(conn: &Connection, root: &Path) -> rusqlite::Result<bool> {
    if !root_listable(root) {
        return Ok(true);
    }

    if root_present(root) {
        return Ok(false);
    }

    Ok(!store::ids_under(conn, root)?.is_empty())
}

pub fn scan(
    conn: &mut Connection,
    root: &Path,
    exclude: &Exclusions,
    progress: impl Fn(usize, usize, &Path) -> bool + Sync,
) -> rusqlite::Result<ScanSummary> {
    scan_with(conn, root, exclude, None, progress)
}

/// `lyrics_dir` is where rox keeps the lyrics it saves away from the files.
///
/// `progress` gets `(done, total, path)` for each file, and `(0, 0, folder)` for each folder while
/// the files are still being listed. Returning false stops the scan at either point.
pub fn scan_with(
    conn: &mut Connection,
    root: &Path,
    exclude: &Exclusions,
    lyrics_dir: Option<&Path>,
    progress: impl Fn(usize, usize, &Path) -> bool + Sync,
) -> rusqlite::Result<ScanSummary> {
    let mut summary = ScanSummary::default();

    // Nothing to walk and nothing a walk could tell apart from a deleted folder, so every row
    // under it stays as it is, cue tracks included.
    if !root_present(root) {
        summary.unreachable = usize::from(root_unreachable(conn, root)?);
        return Ok(summary);
    }

    let mut known = store::local_files(conn)?;
    let unread = store::unread_files(conn)?;

    // Only this root's images: another root's would read as unclaimed and lose their tracks.
    let mut stored_cues = store::cue_subs(conn)?;
    stored_cues.retain(|path, _| Path::new(path).starts_with(root));
    let mut walk = Walk::default();
    let listed = collect(root, root, exclude, &mut walk, &|dir| progress(0, 0, dir));

    // Half a listing can't tell which files are gone.
    if !listed {
        summary.aborted = true;
        return Ok(summary);
    }

    crate::writer::sweep_clones(root, &walk.clones);
    walk.audio
        .extend(crate::writer::restore_hops(root, &walk.clones));

    // Sort by the string form: the prune binary-searches stored path strings, and PathBuf order
    // puts "/m/a/b.mp3" before "/m/a.mp3".
    walk.audio
        .sort_unstable_by(|a, b| a.to_string_lossy().cmp(&b.to_string_lossy()));

    let claimed = claims(&walk.cues, &walk.audio);

    for path in stored_cues.keys() {
        if !claimed.contains_key(Path::new(path)) {
            known.remove(path);
        }
    }

    let files: Vec<&PathBuf> = walk
        .audio
        .iter()
        .filter(|path| !claimed.contains_key(*path))
        .collect();
    let total = files.len() + claimed.len();

    let scanned = AtomicUsize::new(0);
    let cancelled = AtomicBool::new(false);
    for chunk in files.chunks(BATCH) {
        let outcomes: Vec<Outcome> = chunk
            .par_iter()
            .map(|path| {
                // A stop skips the rest of the batch. Nothing is pruned after one.
                if cancelled.load(Ordering::Relaxed) {
                    return Outcome::Missing;
                }

                let outcome = process_file(path, &known, &unread);
                let done = scanned.fetch_add(1, Ordering::Relaxed) + 1;
                if !progress(done, total, path.as_path()) {
                    cancelled.store(true, Ordering::Relaxed);
                }
                outcome
            })
            .collect();

        let mut batch: Vec<TrackRow> = Vec::with_capacity(chunk.len());
        for outcome in outcomes {
            match outcome {
                Outcome::Missing => {}
                Outcome::Unchanged => summary.unchanged += 1,
                Outcome::Indexed { row, untagged } => {
                    if untagged {
                        summary.untagged += 1;
                    }
                    summary.indexed += 1;
                    batch.push(*row);
                }
            }
        }
        if !batch.is_empty() {
            store::insert_batch(conn, &batch)?;
            settle_albums(conn, &batch)?;
        }

        if cancelled.load(Ordering::Relaxed) {
            summary.aborted = true;
            break;
        }
    }

    if !summary.aborted {
        let images: Vec<&PathBuf> = claimed.keys().collect();
        for chunk in images.chunks(BATCH) {
            let outcomes: Vec<(&PathBuf, CueOutcome)> = chunk
                .par_iter()
                .map(|image| {
                    let outcome = process_cue(image, &claimed[*image], &known, &stored_cues);
                    let done = scanned.fetch_add(1, Ordering::Relaxed) + 1;
                    if !progress(done, total, image) {
                        cancelled.store(true, Ordering::Relaxed);
                    }
                    (*image, outcome)
                })
                .collect();

            let mut batch: Vec<TrackRow> = Vec::new();
            for (image, outcome) in outcomes {
                match outcome {
                    CueOutcome::Missing => {}
                    CueOutcome::Unchanged(tracks) => summary.unchanged += tracks,
                    CueOutcome::Indexed(rows) => {
                        summary.indexed += rows.len();
                        batch.extend(rows);
                    }
                }

                let keep: Vec<u16> = claimed[image].tracks.iter().map(|t| t.number).collect();
                store::retain_subs(conn, &image.to_string_lossy(), &keep)?;
            }
            if !batch.is_empty() {
                store::insert_batch(conn, &batch)?;
                settle_albums(conn, &batch)?;
            }
            if cancelled.load(Ordering::Relaxed) {
                summary.aborted = true;
                break;
            }
        }
    }

    // A root that went away during the walk reads as empty too. Never prune after an aborted
    // walk either, which stopped short of files that are still there.
    let present = root_present(root);
    if !present {
        summary.unreachable = 1;
    } else if !summary.aborted {
        for path in stored_cues.keys() {
            if !claimed.contains_key(Path::new(path)) {
                store::retain_subs(conn, path, &[0])?;
            }
        }

        summary.removed = store::prune_missing(conn, root, &walk.audio)?;
        crate::lyrics::held::settle_under(conn, root, &walk.sheets, lyrics_dir)?;
    }

    crate::playlists::reattach(conn)?;
    crate::listens::reattach(conn)?;
    crate::bookmarks::reattach(conn)?;
    crate::links::reattach(conn)?;
    Ok(summary)
}

pub fn reindex(conn: &mut Connection, paths: &[PathBuf]) -> rusqlite::Result<usize> {
    let known = HashMap::new();

    let mut dirs: Vec<&Path> = paths.iter().filter_map(|p| p.parent()).collect();
    dirs.sort();
    dirs.dedup();
    let mut cues: Vec<PathBuf> = paths.iter().filter(|p| is_cue(p)).cloned().collect();
    let mut nearby: Vec<PathBuf> = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if is_cue(&path) {
                cues.push(path);
            } else if is_audio(&path) {
                nearby.push(path);
            }
        }
    }
    cues.sort();
    cues.dedup();
    let claimed = claims(&cues, &nearby);

    let mut targets: Vec<PathBuf> = paths.iter().filter(|p| is_audio(p)).cloned().collect();
    for image in claimed.keys() {
        targets.push(image.clone());
    }
    targets.sort();
    targets.dedup();

    let rows: Vec<TrackRow> = targets
        .par_iter()
        .flat_map(|path| match claimed.get(path) {
            Some(claim) => match process_cue(path, claim, &known, &HashMap::new()) {
                CueOutcome::Indexed(rows) => rows,
                _ => Vec::new(),
            },
            None => match process_file(path, &known, &HashSet::new()) {
                Outcome::Indexed { row, .. } => vec![*row],
                _ => Vec::new(),
            },
        })
        .collect();
    if !rows.is_empty() {
        store::insert_batch(conn, &rows)?;
        settle_albums(conn, &rows)?;

        for (image, claim) in &claimed {
            let keep: Vec<u16> = claim.tracks.iter().map(|t| t.number).collect();
            store::retain_subs(conn, &image.to_string_lossy(), &keep)?;
        }
        for path in targets.iter().filter(|p| !claimed.contains_key(*p)) {
            store::retain_subs(conn, &path.to_string_lossy(), &[0])?;
        }

        crate::playlists::reattach(conn)?;
        crate::listens::reattach(conn)?;
        crate::bookmarks::reattach(conn)?;
        crate::links::reattach(conn)?;
    }
    Ok(rows.len())
}

fn settle_albums(conn: &mut Connection, rows: &[TrackRow]) -> rusqlite::Result<()> {
    let mut dirs: Vec<&Path> = rows
        .iter()
        .filter_map(|row| Path::new(&row.path).parent())
        .collect();
    dirs.sort();
    dirs.dedup();
    crate::compilation::settle_folders(conn, dirs)?;
    Ok(())
}

enum Outcome {
    Missing,
    Unchanged,
    Indexed { row: Box<TrackRow>, untagged: bool },
}

/// `unread` files get another try when they haven't changed, since what a build can read grows.
fn process_file(
    path: &Path,
    known: &HashMap<String, (i64, u64)>,
    unread: &HashSet<String>,
) -> Outcome {
    let Ok(meta) = std::fs::metadata(path) else {
        return Outcome::Missing;
    };

    // The watcher hands paths straight in, so a pipe can get here without the walk.
    if !meta.is_file() {
        return Outcome::Missing;
    }

    let size = meta.len();
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    let path_str = path.to_string_lossy();
    let unchanged = known.get(path_str.as_ref()) == Some(&(mtime, size));
    if unchanged && !unread.contains(path_str.as_ref()) {
        return Outcome::Unchanged;
    }

    let tags = read_tags(path);
    if unchanged && tags.as_ref().is_none_or(|tags| tags.duration_ms == 0) {
        return Outcome::Unchanged;
    }

    let (row, untagged) = match tags {
        Some(tags) => (tags, false),
        None => (fallback_row(path), true),
    };
    Outcome::Indexed {
        row: Box::new(TrackRow {
            path: path_str.into_owned(),
            size,
            mtime,
            ..row
        }),
        untagged,
    }
}

/// Whether a local file is no longer the one the library last read. False for one it doesn't hold.
pub fn is_stale(conn: &Connection, path: &Path) -> bool {
    let known: rusqlite::Result<(i64, i64)> = conn.query_row(
        "SELECT mtime, size FROM tracks WHERE source = 'local' AND path = ?1 LIMIT 1",
        [path.to_string_lossy()],
        |row| Ok((row.get(0)?, row.get(1)?)),
    );
    let (Ok(known), Ok(meta)) = (known, std::fs::metadata(path)) else {
        return false;
    };

    known != (modified_secs(&meta), meta.len() as i64)
}

fn modified_secs(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs() as i64)
}

pub fn read_one(path: &Path) -> Option<TrackRow> {
    let meta = std::fs::metadata(path).ok()?;
    let size = meta.len();
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let row = read_tags(path).unwrap_or_else(|| fallback_row(path));
    Some(TrackRow {
        path: path.to_string_lossy().into_owned(),
        size,
        mtime,
        ..row
    })
}

pub fn audio_files(root: &Path, exclude: &Exclusions) -> Vec<PathBuf> {
    audio_files_in(root, root, exclude)
}

pub fn audio_files_in(root: &Path, dir: &Path, exclude: &Exclusions) -> Vec<PathBuf> {
    let mut walk = Walk::default();
    collect(root, dir, exclude, &mut walk, &|_| true);
    walk.audio
}

pub fn is_audio(path: &Path) -> bool {
    !is_junk(path)
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

pub fn is_junk(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    name == ".DS_Store" || name.starts_with("._")
}

/// `.Trashes` and `$RECYCLE.BIN` would put deleted tracks back in the library.
const JUNK_DIRS: &[&str] = &[
    ".Trashes",
    ".Spotlight-V100",
    ".fseventsd",
    ".TemporaryItems",
    "$RECYCLE.BIN",
    "System Volume Information",
    "@eaDir",
];

pub fn is_junk_dir(path: &Path) -> bool {
    if is_junk(path) {
        return true;
    }

    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|name| JUNK_DIRS.iter().any(|junk| name.eq_ignore_ascii_case(junk)))
}

pub fn is_cue(path: &Path) -> bool {
    !is_junk(path)
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case(CUE_EXTENSION))
}

pub fn is_relevant(path: &Path) -> bool {
    is_audio(path) || is_cue(path)
}

#[derive(Default)]
struct Walk {
    audio: Vec<PathBuf>,
    sheets: Vec<PathBuf>,
    cues: Vec<PathBuf>,
    clones: Vec<PathBuf>,
}

/// Asks `keep_going` at every folder, and returns false when it was stopped.
fn collect(
    root: &Path,
    dir: &Path,
    exclude: &Exclusions,
    out: &mut Walk,
    keep_going: &dyn Fn(&Path) -> bool,
) -> bool {
    let mut seen = HashSet::new();

    if let Ok(canon) = std::fs::canonicalize(dir) {
        seen.insert(canon);
    }
    collect_into(root, dir, exclude, out, &mut seen, keep_going)
}

fn collect_into(
    root: &Path,
    dir: &Path,
    exclude: &Exclusions,
    out: &mut Walk,
    seen: &mut HashSet<PathBuf>,
    keep_going: &dyn Fn(&Path) -> bool,
) -> bool {
    if !keep_going(dir) {
        return false;
    }

    let Ok(entries) = std::fs::read_dir(dir) else {
        return true;
    };
    for entry in entries.flatten() {
        let path = entry.path();

        if exclude.matches(root, &path) {
            continue;
        }

        // A symlink is judged by its target. One that dangles is kept as a name,
        // and the per-file read finds it gone.
        let kind = match entry.file_type() {
            Ok(ft) if !ft.is_symlink() => Some(ft),
            _ => std::fs::metadata(&path).ok().map(|meta| meta.file_type()),
        };
        let is_dir = kind.is_some_and(|kind| kind.is_dir());

        // Pipes, sockets and devices can't be read like a file, and opening a pipe waits
        // for a writer that may never come.
        if !is_dir && kind.is_some_and(|kind| !kind.is_file()) {
            continue;
        }

        if is_dir {
            if is_junk_dir(&path) {
                continue;
            }

            if let Ok(canon) = std::fs::canonicalize(&path)
                && !seen.insert(canon)
            {
                continue;
            }
            if !collect_into(root, &path, exclude, out, seen, keep_going) {
                return false;
            }
        } else if is_audio(&path) {
            out.audio.push(path);
        } else if is_cue(&path) {
            out.cues.push(path);
        } else if crate::lyrics::is_sidecar(&path) {
            out.sheets.push(path);
        } else if crate::writer::is_clone_path(&path) {
            out.clones.push(path);
        }
    }

    true
}

struct Claim {
    cue_path: PathBuf,
    cue_mtime: i64,
    album: String,
    album_artist: String,
    genre: String,
    year: u16,
    tracks: Vec<crate::cue::CueTrack>,
}

fn claims(cues: &[PathBuf], audio: &[PathBuf]) -> HashMap<PathBuf, Claim> {
    if cues.is_empty() {
        return HashMap::new();
    }
    let mut by_dir: HashMap<&Path, Vec<&Path>> = HashMap::new();
    for path in audio {
        if let Some(dir) = path.parent() {
            by_dir.entry(dir).or_default().push(path.as_path());
        }
    }
    let mut out: HashMap<PathBuf, Claim> = HashMap::new();
    for cue_path in cues {
        let Some(dir) = cue_path.parent() else {
            continue;
        };

        if !std::fs::metadata(cue_path).is_ok_and(|meta| meta.is_file()) {
            continue;
        }

        let Ok(bytes) = std::fs::read(cue_path) else {
            continue;
        };
        let Some(sheet) = crate::cue::parse(&bytes) else {
            continue;
        };
        let cue_mtime = std::fs::metadata(cue_path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        for file in sheet.files {
            let Some(image) = resolve_image(dir, &file.path, &by_dir) else {
                continue;
            };
            out.insert(
                image,
                Claim {
                    cue_path: cue_path.clone(),
                    cue_mtime,
                    album: sheet.title.clone(),
                    album_artist: sheet.performer.clone(),
                    genre: sheet.genre.clone(),
                    year: sheet.year,
                    tracks: file.tracks,
                },
            );
        }
    }
    out
}

/// The sheet that claims `image` and the tracks it cuts from it, found the way a reindex of the
/// image's folder finds them.
pub(crate) fn claim_for(image: &Path) -> Option<(PathBuf, Vec<crate::cue::CueTrack>)> {
    let dir = image.parent()?;
    let mut cues = Vec::new();
    let mut nearby = Vec::new();
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        if is_cue(&path) {
            cues.push(path);
        } else if is_audio(&path) {
            nearby.push(path);
        }
    }
    cues.sort();

    let claim = claims(&cues, &nearby).remove(image)?;
    Some((claim.cue_path, claim.tracks))
}

fn resolve_image(
    cue_dir: &Path,
    arg: &str,
    by_dir: &HashMap<&Path, Vec<&Path>>,
) -> Option<PathBuf> {
    let arg = arg.replace('\\', "/");
    let rel = Path::new(&arg);
    let name = rel.file_name()?.to_str()?;
    let dir = match rel.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => cue_dir.join(parent),
        _ => cue_dir.to_path_buf(),
    };
    let siblings = by_dir.get(dir.as_path())?;
    fn named<'a>(path: &&'a Path) -> Option<&'a str> {
        path.file_name().and_then(|n| n.to_str())
    }
    if let Some(hit) = siblings.iter().find(|p| named(p) == Some(name)) {
        return Some(hit.to_path_buf());
    }
    if let Some(hit) = siblings
        .iter()
        .find(|p| named(p).is_some_and(|n| n.eq_ignore_ascii_case(name)))
    {
        return Some(hit.to_path_buf());
    }
    let stem = Path::new(name).file_stem()?.to_str()?;
    siblings
        .iter()
        .find(|p| {
            p.file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.eq_ignore_ascii_case(stem))
        })
        .map(|hit| hit.to_path_buf())
}

enum CueOutcome {
    Missing,
    Unchanged(usize),
    Indexed(Vec<TrackRow>),
}

fn process_cue(
    image: &Path,
    claim: &Claim,
    known: &HashMap<String, (i64, u64)>,
    stored_cues: &HashMap<String, Vec<u16>>,
) -> CueOutcome {
    let Ok(meta) = std::fs::metadata(image) else {
        return CueOutcome::Missing;
    };

    if !meta.is_file() {
        return CueOutcome::Missing;
    }

    let size = meta.len();
    let image_mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    let mtime = image_mtime.max(claim.cue_mtime);
    let path_str = image.to_string_lossy().into_owned();
    let subs: Vec<u16> = claim.tracks.iter().map(|t| t.number).collect();
    if known.get(&path_str) == Some(&(mtime, size)) && stored_cues.get(&path_str) == Some(&subs) {
        return CueOutcome::Unchanged(subs.len());
    }

    let image_tags = read_tags(image).unwrap_or_else(|| fallback_row(image));
    CueOutcome::Indexed(cue_rows(image, claim, &image_tags, size, mtime))
}

fn cue_rows(
    image: &Path,
    claim: &Claim,
    image_tags: &TrackRow,
    size: u64,
    mtime: i64,
) -> Vec<TrackRow> {
    let path = image.to_string_lossy().into_owned();
    let cue_path = claim.cue_path.to_string_lossy().into_owned();
    let tags_lead = claim.tracks.len() == 1;

    let tagged_title = match image_tags.title == filename_title(image) {
        true => "",
        false => image_tags.title.as_str(),
    };
    let pick = |sheet: &str, tag: &str| {
        let (first, second) = match tags_lead {
            true => (tag, sheet),
            false => (sheet, tag),
        };

        match first.is_empty() {
            true => second.to_string(),
            false => first.to_string(),
        }
    };

    claim
        .tracks
        .iter()
        .map(|track| {
            let duration_ms = track
                .span
                .len_ms()
                .unwrap_or_else(|| image_tags.duration_ms.saturating_sub(track.span.start_ms));

            let artist = pick(&track.performer, &image_tags.artist);
            let title = match pick(&track.title, tagged_title) {
                title if title.is_empty() => image_tags.title.clone(),
                title => title,
            };
            let album_artist = if tags_lead && !image_tags.album_artist.is_empty() {
                image_tags.album_artist.clone()
            } else if !claim.album_artist.is_empty() {
                claim.album_artist.clone()
            } else if track.performer.is_empty() {
                image_tags.album_artist.clone()
            } else {
                artist.clone()
            };
            let album = pick(&claim.album, &image_tags.album);

            let dated_by_tags = match tags_lead {
                true => image_tags.year != 0,
                false => claim.year == 0,
            };
            let (year, month, day) = match dated_by_tags {
                true => (image_tags.year, image_tags.month, image_tags.day),
                false => (claim.year, 0, 0),
            };

            let inherit = |value: &str, image_value: &str, image_sort: &str| {
                if value == image_value {
                    image_sort.to_string()
                } else {
                    String::new()
                }
            };
            TrackRow {
                title_sort: inherit(&title, &image_tags.title, &image_tags.title_sort),
                artist_sort: inherit(&artist, &image_tags.artist, &image_tags.artist_sort),
                album_artist_sort: inherit(
                    &album_artist,
                    &image_tags.album_artist,
                    &image_tags.album_artist_sort,
                ),
                album_sort: inherit(&album, &image_tags.album, &image_tags.album_sort),
                path: path.clone(),
                sub: track.number,
                remote_url: String::new(),
                remote_live: false,
                title,
                album_artist,
                artist,
                album,
                genre: pick(&claim.genre, &image_tags.genre),
                comment: image_tags.comment.clone(),
                composer: pick(&track.songwriter, &image_tags.composer),
                recording_id: String::new(),
                isrc: String::new(),
                year,
                month,
                day,
                disc_no: image_tags.disc_no,
                track_no: track.number,
                duration_ms,
                codec: image_tags.codec.clone(),
                bitrate_kbps: image_tags.bitrate_kbps,
                sample_rate_hz: image_tags.sample_rate_hz,
                bit_depth: image_tags.bit_depth,
                rating: match tags_lead {
                    true => image_tags.rating,
                    false => 0,
                },
                replay_gain: match tags_lead {
                    true => image_tags.replay_gain,
                    false => crate::replaygain::ReplayGain {
                        track_db: None,
                        track_peak: None,
                        album_db: image_tags.replay_gain.album_db,
                        album_peak: image_tags.replay_gain.album_peak,
                    },
                },
                bpm: match tags_lead {
                    true => image_tags.bpm,
                    false => None,
                },
                original_date: image_tags.original_date,
                compilation: image_tags.compilation,
                movement_no: image_tags.movement_no,
                text_tags: image_tags.text_tags.clone(),
                custom_tags: image_tags.custom_tags.clone(),
                cue: Some(crate::CueSlice {
                    cue_path: cue_path.clone(),
                    span: track.span,
                }),
                size,
                mtime,
                lyrics: image_tags.lyrics,
            }
        })
        .collect()
}

/// What the format-specific types give that lofty's generic tag loses.
#[derive(Default)]
struct FormatReads {
    rating: Option<u8>,
    /// What an Opus or a Musepack file has instead of a tag's ReplayGain.
    gain: Option<crate::replaygain::ReplayGain>,
    /// MP4 atoms holding several values, which lofty's tag cuts to the first.
    lists: Vec<(lofty::tag::ItemKey, Vec<String>)>,
    raw: crate::text_tags::RawValues,
    /// The text tags rox keeps no field for, as the format's own tag holds them.
    custom: Vec<(String, String)>,
    /// What an MP3 in a WAV envelope is, when the tags are the envelope's.
    mp3: Option<lofty::properties::FileProperties>,
}

/// By content first, so a mislabelled file still reads. The guess settles for the first bytes that
/// look like a frame though, and a cut frame or a second tag's cover can hold some, so when that
/// fails the extension gets a turn.
pub(crate) fn read_tags(path: &Path) -> Option<TrackRow> {
    read_tags_by(path, true).or_else(|| read_tags_by(path, false))
}

/// Isolated per file: a parser error or panic costs that file its tags, never the scan.
fn read_tags_by(path: &Path, content: bool) -> Option<TrackRow> {
    use crate::text_tags::{raw_ape, raw_id3v2, raw_ilst, raw_vorbis};
    use crate::writer::{custom_ape, custom_id3v2, custom_ilst, custom_vorbis};

    let source = crate::tag_source::open(path).ok()?;
    let (file, reads) = catch_unwind(AssertUnwindSafe(move || {
        // Buffered and with a type from the extension, as `Probe::open` does. The guess gives up
        // 1024 bytes behind an ID3 tag, and an MP3 may start later than that.
        let mut probe = lofty::probe::Probe::new(std::io::BufReader::new(source));
        if let Some(kind) = lofty::file::FileType::from_path(path) {
            probe = probe.set_file_type(kind);
        }
        if content {
            probe = probe.guess_file_type().ok()?;
        }
        // A row holds nothing of the pictures, and they're most of what a tagged file's head weighs.
        let opts = crate::parse_opts().read_cover_art(false);
        let probe = probe.options(opts);

        let kind = probe
            .file_type()
            .map(|kind| crate::tag_source::settled(path, kind));

        match kind {
            Some(lofty::file::FileType::Mpeg) => {
                let mut reader = probe.into_inner();
                let mpeg = MpegFile::read_from(&mut reader, opts).ok()?;
                let reads = FormatReads {
                    rating: mpeg.id3v2().and_then(crate::rating::from_id3v2),
                    raw: mpeg.id3v2().map(raw_id3v2).unwrap_or_default(),
                    custom: mpeg.id3v2().map(custom_id3v2).unwrap_or_default(),
                    ..FormatReads::default()
                };
                Some((TaggedFile::from(mpeg), reads))
            }

            Some(lofty::file::FileType::Flac) => {
                let mut reader = probe.into_inner();
                let flac = FlacFile::read_from(&mut reader, opts).ok()?;
                let reads = FormatReads {
                    rating: flac.vorbis_comments().and_then(crate::rating::from_vorbis),
                    raw: flac.vorbis_comments().map(raw_vorbis).unwrap_or_default(),
                    custom: flac
                        .vorbis_comments()
                        .map(custom_vorbis)
                        .unwrap_or_default(),
                    ..FormatReads::default()
                };
                Some((TaggedFile::from(flac), reads))
            }

            Some(lofty::file::FileType::Opus) => {
                let mut reader = probe.into_inner();
                let opus = OpusFile::read_from(&mut reader, opts).ok()?;
                let comments = opus.vorbis_comments();
                let reads = FormatReads {
                    rating: crate::rating::from_vorbis(comments),
                    gain: crate::replaygain::read_r128(comments),
                    raw: raw_vorbis(comments),
                    custom: custom_vorbis(comments),
                    ..FormatReads::default()
                };
                Some((TaggedFile::from(opus), reads))
            }

            Some(lofty::file::FileType::Vorbis) => {
                let mut reader = probe.into_inner();
                let vorbis = VorbisFile::read_from(&mut reader, opts).ok()?;
                let reads = FormatReads {
                    raw: raw_vorbis(vorbis.vorbis_comments()),
                    custom: custom_vorbis(vorbis.vorbis_comments()),
                    ..FormatReads::default()
                };
                Some((TaggedFile::from(vorbis), reads))
            }

            Some(lofty::file::FileType::Mp4) => {
                let mut reader = probe.into_inner();
                let mp4 = lofty::mp4::Mp4File::read_from(&mut reader, opts).ok()?;

                // lofty's generic tag keeps only the first value of `©gen`.
                let reads = FormatReads {
                    rating: mp4.ilst().and_then(crate::rating::from_ilst),
                    lists: mp4.ilst().map(crate::writer::mp4_lists).unwrap_or_default(),
                    raw: mp4.ilst().map(raw_ilst).unwrap_or_default(),
                    custom: mp4.ilst().map(custom_ilst).unwrap_or_default(),
                    ..FormatReads::default()
                };
                Some((TaggedFile::from(mp4), reads))
            }

            Some(
                kind @ (lofty::file::FileType::WavPack
                | lofty::file::FileType::Ape
                | lofty::file::FileType::Mpc),
            ) => {
                let mut reader = probe.into_inner();
                let (file, tag) = crate::ape::read_file(&mut reader, kind, opts).ok()?;
                let reads = FormatReads {
                    rating: tag.as_ref().and_then(crate::rating::from_ape),
                    gain: crate::ape::musepack_gain(&mut reader),
                    raw: tag.as_ref().map(raw_ape).unwrap_or_default(),
                    custom: tag.as_ref().map(custom_ape).unwrap_or_default(),
                    ..FormatReads::default()
                };
                Some((file, reads))
            }

            Some(lofty::file::FileType::Wav) => {
                let mut reader = probe.into_inner();
                let mp3 = crate::tag_source::read_mp3_in_wave(&mut reader, opts);

                // lofty refuses a compressed one it finds no length for, and the MP3 has its own.
                let mut opts = opts;
                opts.read_properties(mp3.is_none());
                match (WavFile::read_from(&mut reader, opts), mp3) {
                    // The envelope's tags go before those behind the MP3.
                    (Ok(wav), mp3) if mp3.is_none() || wav.contains_tag() => {
                        let reads = FormatReads {
                            raw: wav.id3v2().map(raw_id3v2).unwrap_or_default(),
                            custom: wav.id3v2().map(custom_id3v2).unwrap_or_default(),
                            mp3: mp3.map(|mp3| mp3.properties().clone()),
                            ..FormatReads::default()
                        };
                        Some((TaggedFile::from(wav), reads))
                    }
                    (_, mp3) => mp3.map(|mp3| (mp3, FormatReads::default())),
                }
            }

            Some(lofty::file::FileType::Aiff) => {
                let mut reader = probe.into_inner();
                let aiff = AiffFile::read_from(&mut reader, opts).ok()?;
                let reads = FormatReads {
                    raw: aiff.id3v2().map(raw_id3v2).unwrap_or_default(),
                    custom: aiff.id3v2().map(custom_id3v2).unwrap_or_default(),
                    ..FormatReads::default()
                };
                Some((TaggedFile::from(aiff), reads))
            }

            _ => probe.read().ok().map(|file| (file, FormatReads::default())),
        }
    }))
    .ok()??;
    let mut row = fallback_row(path);
    let properties = reads.mp3.as_ref().unwrap_or_else(|| file.properties());
    row.duration_ms = properties.duration().as_millis() as u32;
    // A fragmented MP4 has empty sample tables, so lofty says zero; read the movie header instead.
    if row.duration_ms == 0
        && let Some(secs) = crate::mp4::fragment_duration_secs(path)
    {
        row.duration_ms = (secs * 1000.0).round() as u32;
    }
    if let Some(codec) = match file.file_type() {
        _ if reads.mp3.is_some() => Some("mp3"),
        lofty::file::FileType::Flac => Some("flac"),
        lofty::file::FileType::Mpeg => Some("mp3"),
        lofty::file::FileType::Wav => Some("wav"),
        lofty::file::FileType::Vorbis => Some("vorbis"),
        lofty::file::FileType::Opus => Some("opus"),
        lofty::file::FileType::Aiff => Some("aiff"),
        lofty::file::FileType::Aac => Some("aac"),
        lofty::file::FileType::WavPack => Some("wavpack"),
        lofty::file::FileType::Ape => Some("ape"),
        lofty::file::FileType::Mpc => Some("musepack"),
        _ => None,
    } {
        row.codec = codec.to_string();
    }
    row.bitrate_kbps = properties
        .audio_bitrate()
        .or_else(|| properties.overall_bitrate())
        .unwrap_or(0) as u16;
    row.sample_rate_hz = properties.sample_rate().unwrap_or(0);

    row.bit_depth = properties.bit_depth().unwrap_or(0);
    // Cloned only for an MP4 with a list atom, since a clone copies the cover art too.
    let primary = file.primary_tag().or_else(|| file.first_tag()).map(|tag| {
        if reads.lists.is_empty() {
            return std::borrow::Cow::Borrowed(tag);
        }

        let mut tag = tag.clone();
        crate::writer::restore_lists(&mut tag, &reads.lists);
        std::borrow::Cow::Owned(tag)
    });
    if let Some(tag) = primary.as_deref() {
        let text =
            |v: Option<std::borrow::Cow<'_, str>>| v.map(|s| s.into_owned()).unwrap_or_default();
        if let Some(t) = tag.title().filter(|t| !t.is_empty()) {
            row.title = t.into_owned();
        }
        // A file can hold several artists, each with a sort name of its own.
        let listed = |key| crate::text_tags::whole_or_joined(tag.get_strings(key));
        row.artist = crate::writer::artist_text(tag, lofty::tag::ItemKey::TrackArtist);

        row.album_artist = match crate::writer::artist_text(tag, lofty::tag::ItemKey::AlbumArtist) {
            none if none.is_empty() => row.artist.clone(),
            named => named,
        };
        row.album = text(tag.album());

        row.title_sort = tag
            .get_string(lofty::tag::ItemKey::TrackTitleSortOrder)
            .unwrap_or_default()
            .to_string();
        row.artist_sort = listed(lofty::tag::ItemKey::TrackArtistSortOrder);
        row.album_artist_sort = listed(lofty::tag::ItemKey::AlbumArtistSortOrder);

        if row.album_artist_sort.is_empty() && row.album_artist == row.artist {
            row.album_artist_sort = row.artist_sort.clone();
        }
        row.album_sort = tag
            .get_string(lofty::tag::ItemKey::AlbumTitleSortOrder)
            .unwrap_or_default()
            .to_string();

        row.genre = crate::genre::join(tag.get_strings(lofty::tag::ItemKey::Genre));
        // lofty hands every COMM frame over as a comment, iTunNORM included. Only the bare one is
        // the comment a person wrote.
        row.comment = tag
            .get_items(lofty::tag::ItemKey::Comment)
            .filter(|item| item.description().is_empty())
            .find_map(|item| item.value().text())
            .unwrap_or_default()
            .trim()
            .to_string();
        row.composer = crate::text_tags::join(tag.get_strings(lofty::tag::ItemKey::Composer));
        row.recording_id = tag
            .get_string(lofty::tag::ItemKey::MusicBrainzRecordingId)
            .map(crate::links::recording_id)
            .unwrap_or_default();
        row.isrc = tag
            .get_string(lofty::tag::ItemKey::Isrc)
            .map(crate::links::isrc)
            .unwrap_or_default();
        let date = crate::year::read(tag);
        row.year = date.year;
        row.month = date.month;
        row.day = date.day;
        row.original_date = crate::year::read_original(tag);
        row.compilation = crate::text_tags::compilation(tag);
        row.movement_no = crate::text_tags::movement_number(tag);
        row.disc_no = tag.disk().unwrap_or(0) as u16;
        row.track_no = tag
            .track()
            .or_else(|| number_before_slash(tag.get_string(lofty::tag::ItemKey::TrackNumber)?))
            .unwrap_or(0) as u16;
        row.bpm = crate::tempo::read(tag);
    }
    row.text_tags = crate::text_tags::read(primary.as_deref(), &reads.raw);
    row.custom_tags = crate::extra_tags::gathered(reads.custom);

    // Read across every tag: mp3gain writes to an APEv2 tag beside an ID3v2 primary that has none.
    row.replay_gain = replay_gain_across_tags(&file);

    if let Some(gain) = reads.gain
        && !row.replay_gain.any()
    {
        row.replay_gain = gain;
    }
    row.rating = reads.rating.unwrap_or(0);
    row.lyrics = crate::writer::holds_lyrics(&file);
    Some(row)
}

/// RIFF INFO has no track total, so taggers write "1/13", which lofty's accessor won't parse.
fn number_before_slash(text: &str) -> Option<u32> {
    let (number, _) = text.split_once('/')?;

    number.trim().parse().ok()
}

fn replay_gain_across_tags(file: &TaggedFile) -> crate::replaygain::ReplayGain {
    let mut rg = crate::replaygain::ReplayGain::default();
    let primary = file.primary_tag();
    for tag in primary.into_iter().chain(file.tags()) {
        if rg.track_db.is_some()
            && rg.track_peak.is_some()
            && rg.album_db.is_some()
            && rg.album_peak.is_some()
        {
            break;
        }
        let found = crate::replaygain::read(tag);
        rg.track_db = rg.track_db.or(found.track_db);
        rg.track_peak = rg.track_peak.or(found.track_peak);
        rg.album_db = rg.album_db.or(found.album_db);
        rg.album_peak = rg.album_peak.or(found.album_peak);
    }
    rg
}

fn fallback_row(path: &Path) -> TrackRow {
    TrackRow {
        title_sort: String::new(),
        artist_sort: String::new(),
        album_artist_sort: String::new(),
        album_sort: String::new(),
        path: String::new(),
        sub: 0,
        cue: None,
        remote_url: String::new(),
        remote_live: false,
        title: filename_title(path),
        artist: String::new(),
        album_artist: String::new(),
        album: String::new(),
        genre: String::new(),
        comment: String::new(),
        composer: String::new(),
        recording_id: String::new(),
        isrc: String::new(),
        month: 0,
        day: 0,
        year: 0,
        disc_no: 0,
        track_no: 0,
        duration_ms: 0,
        codec: path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_lowercase)
            .unwrap_or_default(),
        bitrate_kbps: 0,
        sample_rate_hz: 0,
        bit_depth: 0,
        rating: 0,
        replay_gain: crate::replaygain::ReplayGain::default(),
        bpm: None,
        size: 0,
        mtime: 0,
        ..TrackRow::default()
    }
}

fn filename_title(path: &Path) -> String {
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    name.into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writer::{self, Change, Field};

    fn aged(path: &Path, days: u64) {
        let then = std::time::SystemTime::now() - std::time::Duration::from_secs(days * 86_400);
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(then)
            .unwrap();
    }

    #[test]
    fn a_scan_sweeps_the_clones_a_crashed_write_left_and_nothing_else() {
        let tmp = tempfile::tempdir().unwrap();
        let root = writer::scratch(&tmp, "sweep");
        let track = writer::mp3_file(&root, "track.mp3");

        // A crash mid-commit leaves a clone beside the track it was copied from.
        let stale = writer::tmp_path(&track);
        std::fs::write(&stale, b"half a copy").unwrap();
        aged(&stale, 2);

        // One still being written, by this rox or another one.
        let other = writer::mp3_file(&root, "other.mp3");
        let fresh = writer::tmp_path(&other);
        std::fs::write(&fresh, b"in progress").unwrap();

        // A case-only rename's hop: the track itself, with nothing beside it.
        let hop = root.join("moved.mp3.rox-write");
        std::fs::write(&hop, b"the only copy").unwrap();
        aged(&hop, 2);

        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        scan(&mut conn, &root, &Exclusions::default(), |_, _, _| true).unwrap();

        assert!(!stale.exists(), "the stale clone is swept");
        assert!(fresh.exists(), "a recent clone may still be in use");
        assert!(
            hop.exists(),
            "a clone with nothing beside it may be the only copy"
        );
    }

    fn intakes(conn: &Connection) -> Vec<(String, u16, i64)> {
        conn.prepare("SELECT path, sub, intake FROM tracks ORDER BY path, sub")
            .unwrap()
            .query_map([], |r| {
                let path: String = r.get(0)?;
                let name = Path::new(&path).file_name().unwrap();
                Ok((name.to_string_lossy().into_owned(), r.get(1)?, r.get(2)?))
            })
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    #[test]
    fn a_track_keeps_its_intake_through_whatever_happens_to_its_file() {
        let tmp = tempfile::tempdir().unwrap();
        let root = writer::scratch(&tmp, "intake");
        let track = writer::mp3_file(&root, "track.mp3");
        aged(&track, 100);
        let taken = modified_secs(&std::fs::metadata(&track).unwrap());

        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        let rescan = |conn: &mut Connection| {
            scan(conn, &root, &Exclusions::default(), |_, _, _| true).unwrap()
        };
        rescan(&mut conn);
        assert_eq!(intakes(&conn), [("track.mp3".into(), 0, taken)]);

        // Tagged, so the file is newer than the day it came in.
        let title = Change {
            field: Field::Title,
            value: Some("Another".into()),
        };
        writer::commit(&track, &[title]).unwrap();
        assert!(modified_secs(&std::fs::metadata(&track).unwrap()) > taken);
        assert_eq!(rescan(&mut conn).indexed, 1);
        assert_eq!(intakes(&conn), [("track.mp3".into(), 0, taken)]);

        // Changed again, and read by the watcher's path.
        aged(&track, 2);
        reindex(&mut conn, std::slice::from_ref(&track)).unwrap();
        assert_eq!(intakes(&conn), [("track.mp3".into(), 0, taken)]);

        // Moved to another folder under another name.
        std::fs::create_dir(root.join("Album")).unwrap();
        let moved = root.join("Album").join("moved.mp3");
        std::fs::rename(&track, &moved).unwrap();
        store::rename_within(&mut conn, &track, &moved).unwrap();
        rescan(&mut conn);
        assert_eq!(intakes(&conn), [("moved.mp3".into(), 0, taken)]);

        // Another file in its place, older than the first.
        std::fs::remove_file(&moved).unwrap();
        std::fs::rename(writer::mp3_file(&root, "other.mp3"), &moved).unwrap();
        aged(&moved, 900);
        assert_eq!(rescan(&mut conn).indexed, 1);
        assert_eq!(intakes(&conn), [("moved.mp3".into(), 0, taken)]);
    }

    #[test]
    fn a_new_file_is_dated_by_the_chain_and_never_ahead_of_today() {
        use crate::intake::{Chain, Rule, Source};

        let dated = |mtime: i64, chain: &Chain| {
            let mut conn = Connection::open_in_memory().unwrap();
            store::init_schema(&conn).unwrap();
            let path = Path::new("/nowhere/a.mp3");
            let row = TrackRow {
                mtime,
                path: path.to_string_lossy().into_owned(),
                ..fallback_row(path)
            };
            store::insert_dated(&mut conn, &[row], chain).unwrap();
            conn.query_row("SELECT intake, added FROM tracks", [], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
            })
            .unwrap()
        };

        let oldest = Chain::default();
        assert_eq!(dated(500, &oldest).0, 500);
        for bad in [0, 9_000_000_000] {
            let (intake, added) = dated(bad, &oldest);
            assert_eq!(intake, added, "{bad}");
        }

        let first = Chain {
            rule: Rule::First,
            sources: vec![Source::Created, Source::Scanned, Source::Modified],
        };
        let (intake, added) = dated(500, &first);
        assert_eq!(intake, added, "no file to ask, so the scan's day is next");
    }

    #[test]
    fn a_plugins_track_is_dated_by_the_day_it_came_and_keeps_that() {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        let picked = || TrackRow {
            mtime: 500,
            path: "picked".into(),
            ..fallback_row(Path::new("picked"))
        };
        store::upsert_source_rows(&mut conn, "plugin:demo", &[picked()]).unwrap();
        let read = |conn: &Connection| -> (i64, i64) {
            conn.query_row("SELECT intake, added FROM tracks", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap()
        };
        let (intake, added) = read(&conn);
        assert_eq!(intake, added, "its mtime is the pick's age");

        conn.execute("UPDATE tracks SET intake = 77", []).unwrap();
        store::upsert_source_rows(&mut conn, "plugin:demo", &[picked()]).unwrap();
        assert_eq!(read(&conn).0, 77);
    }

    #[test]
    fn a_cue_sheets_tracks_each_get_a_date_and_keep_it() {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, mut conn) = cue_fixture(&tmp, "rox-scanner-cue-intake");
        let cue = dir.join("disc.cue");
        std::fs::write(&cue, SHEET).unwrap();
        aged(&dir.join("disc.wav"), 30);
        aged(&cue, 20);

        let taken = modified_secs(&std::fs::metadata(&cue).unwrap());
        let expected = [1, 2, 3].map(|sub| ("disc.wav".to_string(), sub, taken));
        scan(&mut conn, &dir, &Exclusions::default(), |_, _, _| true).unwrap();
        assert_eq!(intakes(&conn), expected);

        std::fs::write(&cue, SHEET.replace("\"Two\"", "\"Second\"")).unwrap();
        touch_ahead(&cue);
        let summary = scan(&mut conn, &dir, &Exclusions::default(), |_, _, _| true).unwrap();
        assert_eq!(summary.indexed, 3);
        assert_eq!(intakes(&conn), expected);
    }

    #[test]
    fn a_scan_puts_back_the_file_a_crashed_rename_left_parked() {
        let tmp = tempfile::tempdir().unwrap();
        let root = writer::scratch(&tmp, "hops");
        let park = |name: &str| {
            let track = writer::mp3_file(&root, name);
            let hop = writer::hop_path(&track);
            std::fs::rename(&track, &hop).unwrap();
            (track, hop)
        };

        // A crash between the two renames: the hop is the only copy.
        let (lost, lost_hop) = park("lost.mp3");
        let bytes = std::fs::read(&lost_hop).unwrap();

        // Something took the old name since, so putting it back would replace that.
        let (taken, taken_hop) = park("taken.mp3");
        std::fs::write(&taken, b"someone else's").unwrap();

        // A name that isn't an audio file's, and a hop a rename here still holds.
        let notes = root.join("notes.txt.rox-move");
        std::fs::write(&notes, b"not ours").unwrap();
        let (_, busy_hop) = park("busy.mp3");
        let held = writer::hold(&busy_hop);

        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        scan(&mut conn, &root, &Exclusions::default(), |_, _, _| true).unwrap();
        drop(held);

        assert_eq!(
            std::fs::read(&lost).unwrap(),
            bytes,
            "back under its old name"
        );
        assert!(!lost_hop.exists());
        let paths = store::local_files(&conn).unwrap();
        assert!(
            paths.contains_key(lost.to_str().unwrap()),
            "and indexed by the same scan"
        );

        assert_eq!(std::fs::read(&taken).unwrap(), b"someone else's");
        assert!(taken_hop.exists());
        assert!(notes.exists());
        assert!(busy_hop.exists());
    }

    #[test]
    fn os_junk_is_neither_audio_nor_a_cue() {
        for name in [".DS_Store", "._track.mp3", "._album.cue", "._cover.jpg"] {
            let path = Path::new("/m/Album").join(name);
            assert!(is_junk(&path), "{name} is OS junk");
            assert!(!is_audio(&path), "{name} must not become a row");
            assert!(!is_cue(&path), "{name} must not cut an image");
            assert!(!is_relevant(&path), "{name} is not worth reindexing");
        }

        let track = Path::new("/m/Album/track.mp3");
        assert!(!is_junk(track));
        assert!(is_audio(track));
        assert!(!is_cue(track));

        let sheet = Path::new("/m/Album/album.cue");
        assert!(!is_junk(sheet));
        assert!(!is_audio(sheet));
        assert!(is_cue(sheet));

        assert!(is_junk_dir(Path::new("/m/.Trashes")));
        assert!(is_junk_dir(Path::new("/m/.spotlight-v100")));
        assert!(is_junk_dir(Path::new("/m/$RECYCLE.BIN")));
        assert!(is_junk_dir(Path::new("/m/System Volume Information")));
        assert!(is_junk_dir(Path::new("/m/@eaDir")));
        assert!(!is_junk_dir(Path::new("/m/Album")));
    }

    #[test]
    fn the_walk_yields_only_real_audio() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp
            .path()
            .join(format!("rox-scanner-junk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for sub in ["Album", ".Trashes/501", "@eaDir"] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
        }
        for name in [
            "Album/a.flac",
            "Album/._a.flac",
            "Album/.DS_Store",
            "Album/album.cue",
            "Album/._album.cue",
            ".DS_Store",
            ".Trashes/501/deleted.mp3",
            "@eaDir/thumb.mp3",
        ] {
            std::fs::write(dir.join(name), b"").unwrap();
        }

        let mut walk = Walk::default();
        collect(&dir, &dir, &Exclusions::default(), &mut walk, &|_| true);

        assert_eq!(
            walk.audio,
            vec![dir.join("Album/a.flac")],
            "sidecars, .DS_Store, and the junk folders all stay out"
        );
        assert_eq!(
            walk.cues,
            vec![dir.join("Album/album.cue")],
            "the sidecar of a sheet is not a sheet"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_excluded_folder_leaves_and_returns_with_its_pattern() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp
            .path()
            .join(format!("rox-scanner-exclude-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for sub in ["Album", "Live/2019"] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
        }
        for name in ["Album/a.mp3", "Album/b.tmp.mp3", "Live/2019/set.mp3"] {
            std::fs::write(dir.join(name), b"not audio").unwrap();
        }

        let mut conn = store::open(&dir.join("library.db")).unwrap();
        store::init_schema(&conn).unwrap();
        let everything = Exclusions::default();
        let patterns = Exclusions::new(&["live".to_string(), "*.tmp.*".to_string()]);

        let s = scan(&mut conn, &dir, &everything, |_, _, _| true).unwrap();
        assert_eq!(s.indexed, 3);

        let s = scan(&mut conn, &dir, &patterns, |_, _, _| true).unwrap();
        assert_eq!(s.removed, 2, "the Live folder and the temp file go");
        assert_eq!(store::count(&conn).unwrap(), 1);
        assert!(dir.join("Live/2019/set.mp3").exists());

        let s = scan(&mut conn, &dir, &everything, |_, _, _| true).unwrap();
        assert_eq!(s.indexed, 2, "and come back once the patterns do");
        assert_eq!(store::count(&conn).unwrap(), 3);

        let anchored = Exclusions::new(&["Live/2019".to_string()]);
        let walked = audio_files_in(&dir, &dir.join("Live"), &anchored);
        assert!(
            walked.is_empty(),
            "a walk from inside still anchors at the root"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_vanished_root_keeps_its_rows_and_says_so() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp
            .path()
            .join(format!("rox-scanner-vanished-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root = dir.join("Music");
        std::fs::create_dir_all(root.join("Album")).unwrap();
        std::fs::write(root.join("Album/a.mp3"), b"not audio").unwrap();

        let mut conn = store::open(&dir.join("library.db")).unwrap();
        store::init_schema(&conn).unwrap();
        let s = scan(&mut conn, &root, &Exclusions::default(), |_, _, _| true).unwrap();
        assert_eq!((s.indexed, s.unreachable), (1, 0));

        std::fs::remove_dir_all(&root).unwrap();
        let s = scan(&mut conn, &root, &Exclusions::default(), |_, _, _| true).unwrap();
        assert_eq!(
            s.removed, 0,
            "an unlistable root reads as empty, not as deleted"
        );
        assert_eq!(s.unreachable, 1);
        assert_eq!(store::count(&conn).unwrap(), 1);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_empty_mount_point_keeps_its_rows_and_says_so() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Media");
        std::fs::create_dir_all(root.join("Album")).unwrap();
        std::fs::write(root.join("Album/a.mp3"), b"not audio").unwrap();

        let mut conn = store::open(&tmp.path().join("library.db")).unwrap();
        store::init_schema(&conn).unwrap();
        scan(&mut conn, &root, &Exclusions::default(), |_, _, _| true).unwrap();

        // What an unmounted drive leaves behind: the mount point, listable and empty.
        std::fs::remove_dir_all(root.join("Album")).unwrap();
        let s = scan(&mut conn, &root, &Exclusions::default(), |_, _, _| true).unwrap();

        assert_eq!(s.removed, 0, "an empty root reads as unmounted");
        assert_eq!(s.unreachable, 1);
        assert_eq!(store::count(&conn).unwrap(), 1);
    }

    #[test]
    fn an_empty_root_with_nothing_in_the_library_is_just_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Fresh");
        std::fs::create_dir_all(&root).unwrap();

        let mut conn = store::open(&tmp.path().join("library.db")).unwrap();
        store::init_schema(&conn).unwrap();
        let s = scan(&mut conn, &root, &Exclusions::default(), |_, _, _| true).unwrap();

        assert_eq!((s.indexed, s.removed, s.unreachable), (0, 0, 0));
    }

    #[test]
    fn a_missing_or_empty_root_keeps_its_cue_tracks() {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, mut conn) = cue_fixture(&tmp, "rox-scanner-cue-unmounted");
        let root = dir.join("Media");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::rename(dir.join("disc.wav"), root.join("disc.wav")).unwrap();
        std::fs::write(root.join("disc.cue"), SHEET).unwrap();
        scan(&mut conn, &root, &Exclusions::default(), |_, _, _| true).unwrap();
        assert_eq!(store::count(&conn).unwrap(), 3);

        let parked = dir.join("parked");
        std::fs::rename(&root, &parked).unwrap();
        std::fs::create_dir_all(&root).unwrap();
        let s = scan(&mut conn, &root, &Exclusions::default(), |_, _, _| true).unwrap();
        assert_eq!(s.unreachable, 1);
        assert_eq!(store::count(&conn).unwrap(), 3, "an empty root keeps them");

        std::fs::remove_dir_all(&root).unwrap();
        let s = scan(&mut conn, &root, &Exclusions::default(), |_, _, _| true).unwrap();
        assert_eq!(s.unreachable, 1);
        assert_eq!(store::count(&conn).unwrap(), 3, "a missing root keeps them");
        assert_eq!(store::cue_spans(&conn).unwrap().len(), 3);
    }

    #[test]
    fn scanning_one_root_leaves_another_roots_cue_tracks_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, mut conn) = cue_fixture(&tmp, "rox-scanner-cue-two-roots");
        let (a, b) = (dir.join("A"), dir.join("B"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        std::fs::rename(dir.join("disc.wav"), a.join("disc.wav")).unwrap();
        std::fs::write(a.join("disc.cue"), SHEET).unwrap();
        std::fs::write(b.join("tone.wav"), pcm_wav(44100, 16, 2, 1)).unwrap();

        scan(&mut conn, &a, &Exclusions::default(), |_, _, _| true).unwrap();
        let ids_in_a = |conn: &Connection| {
            let mut ids = store::ids_under(conn, &a).unwrap();
            ids.sort_unstable();
            ids
        };
        let ids = ids_in_a(&conn);
        assert_eq!(ids.len(), 3);

        scan(&mut conn, &b, &Exclusions::default(), |_, _, _| true).unwrap();

        assert_eq!(ids_in_a(&conn), ids, "same rows, same ids");
        assert_eq!(store::count(&conn).unwrap(), 4);
    }

    #[test]
    fn reindex_rereads_named_files() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("rox-scanner-reindex");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut audio = Vec::new();
        for frame in 0..3u32 {
            audio.extend([0xFF, 0xFB, 0x90, 0x00]);
            audio.extend((0..413u32).map(|i| ((frame * 413 + i) * 7 % 251) as u8));
        }
        let path = dir.join("track.mp3");
        std::fs::write(&path, &audio).unwrap();

        let mut conn = store::open(&dir.join("library.db")).unwrap();
        store::init_schema(&conn).unwrap();

        let title = |conn: &Connection| {
            store::meta_for_path(conn, crate::cue::LOCAL, path.to_str().unwrap())
                .unwrap()
                .unwrap()
                .title
        };
        let retitle = |value: &str| {
            writer::commit(
                &path,
                &[Change {
                    field: Field::Title,
                    value: Some(value.to_string()),
                }],
            )
            .unwrap();
        };

        retitle("First");
        assert_eq!(reindex(&mut conn, std::slice::from_ref(&path)).unwrap(), 1);
        assert_eq!(title(&conn), "First");

        retitle("Second");
        assert_eq!(reindex(&mut conn, std::slice::from_ref(&path)).unwrap(), 1);
        assert_eq!(title(&conn), "Second");

        writer::commit(
            &path,
            &[Change {
                field: Field::Rating,
                value: Some("7.5".into()),
            }],
        )
        .unwrap();
        assert_eq!(reindex(&mut conn, std::slice::from_ref(&path)).unwrap(), 1);
        let rating: i64 = conn
            .query_row(
                "SELECT rating FROM tracks WHERE path = ?1",
                [path.to_str().unwrap()],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rating, 75);
    }

    #[test]
    fn reindex_reads_sort_names() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("rox-scanner-sortnames");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut audio = Vec::new();
        for frame in 0..3u32 {
            audio.extend([0xFF, 0xFB, 0x90, 0x00]);
            audio.extend((0..413u32).map(|i| ((frame * 413 + i) * 7 % 251) as u8));
        }
        let path = dir.join("track.mp3");
        std::fs::write(&path, &audio).unwrap();

        let mut conn = store::open(&dir.join("library.db")).unwrap();
        store::init_schema(&conn).unwrap();

        let sorts = |conn: &Connection| {
            conn.query_row(
                "SELECT title_sort, artist_sort, album_artist_sort, album_sort
                 FROM tracks WHERE path = ?1",
                [path.to_str().unwrap()],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                    ))
                },
            )
            .unwrap()
        };

        writer::commit(
            &path,
            &[Change {
                field: Field::Title,
                value: Some("Lemon".into()),
            }],
        )
        .unwrap();
        assert_eq!(reindex(&mut conn, std::slice::from_ref(&path)).unwrap(), 1);
        assert_eq!(
            sorts(&conn),
            (String::new(), String::new(), String::new(), String::new())
        );

        writer::commit(
            &path,
            &[
                Change {
                    field: Field::TitleSort,
                    value: Some("Lemon".into()),
                },
                Change {
                    field: Field::ArtistSort,
                    value: Some("Yonezu, Kenshi".into()),
                },
                Change {
                    field: Field::AlbumArtistSort,
                    value: Some("Yonezu, Kenshi".into()),
                },
                Change {
                    field: Field::AlbumSort,
                    value: Some("Bootleg".into()),
                },
            ],
        )
        .unwrap();
        assert_eq!(reindex(&mut conn, std::slice::from_ref(&path)).unwrap(), 1);
        assert_eq!(
            sorts(&conn),
            (
                "Lemon".to_string(),
                "Yonezu, Kenshi".to_string(),
                "Yonezu, Kenshi".to_string(),
                "Bootleg".to_string(),
            )
        );
    }

    #[test]
    fn a_borrowed_album_artist_borrows_its_sort_name() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("rox-scanner-borrowed-sort");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut audio = Vec::new();
        for frame in 0..3u32 {
            audio.extend([0xFF, 0xFB, 0x90, 0x00]);
            audio.extend((0..413u32).map(|i| ((frame * 413 + i) * 7 % 251) as u8));
        }
        let path = dir.join("track.mp3");
        std::fs::write(&path, &audio).unwrap();
        writer::commit(
            &path,
            &[
                Change {
                    field: Field::Artist,
                    value: Some("米津玄師".into()),
                },
                Change {
                    field: Field::ArtistSort,
                    value: Some("Yonezu, Kenshi".into()),
                },
            ],
        )
        .unwrap();

        let row = read_one(&path).unwrap();
        assert_eq!(row.album_artist, "米津玄師");
        assert_eq!(row.album_artist_sort, "Yonezu, Kenshi");

        writer::commit(
            &path,
            &[Change {
                field: Field::AlbumArtist,
                value: Some("Various Artists".into()),
            }],
        )
        .unwrap();
        let row = read_one(&path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(row.album_artist, "Various Artists");
        assert_eq!(row.album_artist_sort, "");
    }

    #[test]
    fn a_folder_of_credited_artists_scans_as_one_album() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("rox-scanner-folder-compilation");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut audio = Vec::new();
        for frame in 0..3u32 {
            audio.extend([0xFF, 0xFB, 0x90, 0x00]);
            audio.extend((0..413u32).map(|i| ((frame * 413 + i) * 7 % 251) as u8));
        }
        let tag = |name: &str, artist: &str| {
            let path = dir.join(name);
            std::fs::write(&path, &audio).unwrap();
            writer::commit(
                &path,
                &[
                    Change {
                        field: Field::Artist,
                        value: Some(artist.into()),
                    },
                    Change {
                        field: Field::Album,
                        value: Some("Hannah Montana The Movie".into()),
                    },
                ],
            )
            .unwrap();
            path
        };
        tag("01.mp3", "Hannah Montana");
        let edited = tag("02.mp3", "Steve Rushton");
        tag("03.mp3", "Taylor Swift");

        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        scan(&mut conn, &dir, &Exclusions::default(), |_, _, _| true).unwrap();
        let album_artists = |conn: &Connection| -> Vec<String> {
            let mut stmt = conn
                .prepare("SELECT album_artist FROM tracks ORDER BY path")
                .unwrap();
            stmt.query_map([], |r| r.get(0))
                .unwrap()
                .map(Result::unwrap)
                .collect()
        };
        assert_eq!(
            album_artists(&conn),
            [crate::compilation::VARIOUS_ARTISTS; 3]
        );

        writer::commit(
            &edited,
            &[Change {
                field: Field::Artist,
                value: Some("Steve Rushton & Friends".into()),
            }],
        )
        .unwrap();
        reindex(&mut conn, std::slice::from_ref(&edited)).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(
            album_artists(&conn),
            [crate::compilation::VARIOUS_ARTISTS; 3]
        );
    }

    #[test]
    fn rating_matches_across_read_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("rox-scanner-rating-parity");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut audio = Vec::new();
        for frame in 0..3u32 {
            audio.extend([0xFF, 0xFB, 0x90, 0x00]);
            audio.extend((0..413u32).map(|i| ((frame * 413 + i) * 7 % 251) as u8));
        }
        let path = dir.join("track.mp3");
        std::fs::write(&path, &audio).unwrap();
        writer::commit(
            &path,
            &[Change {
                field: Field::Rating,
                value: Some("7.5".into()),
            }],
        )
        .unwrap();

        let combined = read_one(&path).unwrap().rating;
        let standalone = crate::rating::read_path(&path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(combined, 75);
        assert_eq!(standalone, 75);
        assert_eq!(combined, standalone);
    }

    #[test]
    fn opus_rating_matches_across_read_paths() {
        use lofty::config::{ParseOptions, WriteOptions};
        use lofty::file::AudioFile;

        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp
            .path()
            .join(format!("rox-scanner-opus-rating-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tone.opus");
        std::fs::copy(opus_fixture(), &path).unwrap();

        let mut file = std::fs::File::open(&path).unwrap();
        let mut opus = OpusFile::read_from(&mut file, ParseOptions::new()).unwrap();
        opus.vorbis_comments_mut()
            .push(crate::rating::FMPS_KEY.to_string(), "0.75".to_string());
        opus.save_to_path(&path, WriteOptions::default()).unwrap();

        let combined = read_one(&path).unwrap().rating;
        let standalone = crate::rating::read_path(&path);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(combined, 75);
        assert_eq!(standalone, Some(75));
    }

    #[test]
    fn multi_genre_scans_joined() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("rox-scanner-multi-genre");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut audio = Vec::new();
        for frame in 0..3u32 {
            audio.extend([0xFF, 0xFB, 0x90, 0x00]);
            audio.extend((0..413u32).map(|i| ((frame * 413 + i) * 7 % 251) as u8));
        }
        let path = dir.join("track.mp3");
        std::fs::write(&path, &audio).unwrap();
        writer::commit(
            &path,
            &[Change {
                field: Field::Genre,
                value: Some("Electronic; Ambient".into()),
            }],
        )
        .unwrap();

        let row = read_one(&path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(row.genre, "Electronic; Ambient");
    }

    #[test]
    fn the_bare_comment_scans_trimmed() {
        use lofty::config::WriteOptions;
        use lofty::id3::v2::{CommentFrame, Frame, Id3v2Tag};
        use lofty::prelude::TagExt;

        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("rox-scanner-comment");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut audio = Vec::new();
        for frame in 0..3u32 {
            audio.extend([0xFF, 0xFB, 0x90, 0x00]);
            audio.extend((0..413u32).map(|i| ((frame * 413 + i) * 7 % 251) as u8));
        }
        let path = dir.join("track.mp3");
        std::fs::write(&path, &audio).unwrap();

        let mut tag = Id3v2Tag::new();
        tag.insert(Frame::Comment(CommentFrame::new(
            lofty::TextEncoding::UTF8,
            *b"eng",
            "iTunNORM",
            " 00000A3B 00000A3B",
        )));
        tag.insert(Frame::Comment(CommentFrame::new(
            lofty::TextEncoding::UTF8,
            *b"eng",
            "",
            "  P_dnb, P_chill \n",
        )));
        tag.save_to_path(&path, WriteOptions::default()).unwrap();
        let tagged = read_one(&path).unwrap();

        writer::commit(
            &path,
            &[Change {
                field: Field::Comment,
                value: Some("Ripped from vinyl".into()),
            }],
        )
        .unwrap();
        let edited = read_one(&path).unwrap();

        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(tagged.comment, "P_dnb, P_chill");
        assert_eq!(edited.comment, "Ripped from vinyl");
    }

    #[test]
    fn composers_scan_from_flac_mp3_and_m4a() {
        use lofty::config::WriteOptions;
        use lofty::prelude::TagExt;

        let tmp = tempfile::tempdir().unwrap();
        let flac = writer::flac_file(tmp.path(), "a.flac");
        let mut comments = lofty::ogg::VorbisComments::default();
        for name in [" Lennon ", "McCartney", "Lennon"] {
            comments.push("COMPOSER".to_string(), name.to_string());
        }
        comments
            .save_to_path(&flac, WriteOptions::default())
            .unwrap();

        let composed = |path: &Path, name: &str| {
            let change = Change {
                field: Field::Composer,
                value: Some(name.into()),
            };
            writer::commit(path, &[change]).unwrap();
        };
        let mp3 = writer::mp3_file(tmp.path(), "b.mp3");
        composed(&mp3, "J. S. Bach");

        assert_eq!(read_one(&flac).unwrap().composer, "Lennon; McCartney");
        assert_eq!(read_one(&mp3).unwrap().composer, "J. S. Bach");

        // The test M4A has no audio track, so the scanner won't parse it. The scan reads an MP4
        // through this same conversion.
        let mut ilst = lofty::mp4::Ilst::new();
        ilst.insert(lofty::mp4::Atom::new(
            lofty::mp4::AtomIdent::Fourcc(*b"\xa9wrt"),
            lofty::mp4::AtomData::UTF8("W. A. Mozart".into()),
        ));
        let tag: lofty::tag::Tag = ilst.into();
        let mapped = crate::text_tags::join(tag.get_strings(lofty::tag::ItemKey::Composer));
        assert_eq!(mapped, "W. A. Mozart");
    }

    #[test]
    fn a_cue_tracks_composer_is_its_songwriter_before_the_images() {
        let image_tags = TrackRow {
            composer: "Image Composer".into(),
            ..fallback_row(Path::new("/music/disc.flac"))
        };
        let track = |number: u16, songwriter: &str| crate::cue::CueTrack {
            number,
            title: format!("Track {number}"),
            performer: "Artist".into(),
            songwriter: songwriter.into(),
            span: crate::cue::Span {
                start_ms: u32::from(number) * 1_000,
                end_ms: None,
            },
        };
        let claim = Claim {
            cue_path: PathBuf::from("/music/disc.cue"),
            cue_mtime: 0,
            album: String::new(),
            album_artist: String::new(),
            genre: String::new(),
            year: 0,
            tracks: vec![track(1, "Sheet Writer"), track(2, "")],
        };

        let rows = cue_rows(Path::new("/music/disc.flac"), &claim, &image_tags, 0, 0);

        assert_eq!(rows[0].composer, "Sheet Writer");
        assert_eq!(rows[1].composer, "Image Composer");
    }

    #[test]
    fn replaygain_scans_off_the_tags() {
        use lofty::config::WriteOptions;
        use lofty::prelude::TagExt;
        use lofty::tag::{ItemKey, Tag, TagType};

        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("rox-scanner-replaygain");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut audio = Vec::new();
        for frame in 0..3u32 {
            audio.extend([0xFF, 0xFB, 0x90, 0x00]);
            audio.extend((0..413u32).map(|i| ((frame * 413 + i) * 7 % 251) as u8));
        }
        let path = dir.join("track.mp3");
        std::fs::write(&path, &audio).unwrap();

        let mut tag = Tag::new(TagType::Id3v2);
        tag.insert_text(ItemKey::ReplayGainTrackGain, "-7.35 dB".into());
        tag.insert_text(ItemKey::ReplayGainTrackPeak, "0.987654".into());
        tag.insert_text(ItemKey::ReplayGainAlbumGain, "-8.10 dB".into());
        tag.save_to_path(&path, WriteOptions::default()).unwrap();

        let row = read_one(&path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(row.replay_gain.track_db, Some(-7.35));
        assert_eq!(row.replay_gain.track_peak, Some(0.987654));
        assert_eq!(row.replay_gain.album_db, Some(-8.10));
        assert_eq!(row.replay_gain.album_peak, None);
    }

    /// LAME keeps an empty first frame for its info tag, which some programs never fill in: at
    /// 320 kbps it's 1044 zeros. Other files carry two tags.
    #[test]
    fn an_mp3_whose_audio_starts_late_keeps_its_tags_and_length() {
        let frame = |id: &[u8; 4], body: &[u8]| {
            let size = (body.len() as u32).to_be_bytes();
            [&id[..], &size, &[0, 0], body].concat()
        };
        let tagged = |frames: &[u8]| {
            let size = crate::art::synchsafe_encode(frames.len() as u32);
            [&b"ID3\x03\x00\x00"[..], &size, frames].concat()
        };
        let title = |title: &str| frame(b"TIT2", &[&[3], title.as_bytes()].concat());
        let tag = |name: &str| tagged(&title(name));
        // Two bytes of it pass for an AAC frame.
        let cover = frame(
            b"APIC",
            b"\x00image/jpeg\x00\x03\x00\xFF\xD8\xFF\xF1\x00\x00",
        );
        let audio = [&[0xFF, 0xFB, 0xE0, 0x00][..], &[0x55; 1040]]
            .concat()
            .repeat(40);

        let tmp = tempfile::tempdir().unwrap();
        // lofty adds the frames of a second tag to the first, so its title replaces the other.
        for (name, gap, title) in [
            ("none", Vec::new(), "First"),
            ("empty frame", vec![0; 1044], "First"),
            ("padding", vec![0; 4 << 20], "First"),
            (
                "second tag",
                [tag("Second"), vec![0; 100_000]].concat(),
                "Second",
            ),
            (
                "second tag with a cover",
                tagged(&[title("Second"), cover].concat()),
                "Second",
            ),
        ] {
            let path = tmp.path().join(format!("{name}.mp3"));
            std::fs::write(&path, [tag("First"), gap, audio.clone()].concat()).unwrap();

            let row = read_one(&path).unwrap();
            assert_eq!(row.title, title, "{name}");
            assert!(
                (1_000..1_100).contains(&row.duration_ms),
                "{name}: {}",
                row.duration_ms
            );
        }
    }

    /// The name of a WAV file's chunk and what it holds.
    type Chunk<'a> = (&'a [u8], &'a [u8]);

    /// A WAV file of those chunks, with something behind it.
    fn wave(chunks: &[Chunk<'_>], behind: &[u8]) -> Vec<u8> {
        let mut out = b"RIFF\0\0\0\0WAVE".to_vec();
        for (id, body) in chunks {
            out.extend(*id);
            out.extend((body.len() as u32).to_le_bytes());
            out.extend(*body);
            out.resize(out.len().next_multiple_of(2), 0);
        }
        let len = out.len() as u32 - 8;
        out[4..8].copy_from_slice(&len.to_le_bytes());
        [&out, behind].concat()
    }

    #[test]
    fn an_mp3_in_a_wav_envelope_reads_as_the_mp3_it_is() {
        let audio = [&[0xFF, 0xFB, 0x90, 0x00][..], &[0x55; 413]]
            .concat()
            .repeat(40);
        let mut id3v1 = b"TAGLa paloma".to_vec();
        id3v1.resize(33, 0);
        id3v1.extend(b"Serrat");
        id3v1.resize(128, 0);

        // The format chunk MP3 has in a WAV file: code 0x55, stereo, 44.1 kHz, 128 kbit/s.
        let mut format = vec![0x55, 0, 2, 0];
        format.extend(44_100u32.to_le_bytes());
        format.extend(16_000u32.to_le_bytes());
        format.extend([1, 0, 0, 0]);
        // With the number of samples, lofty takes the file for a WAV.
        let samples = 46_080u32.to_le_bytes();
        let info = b"INFOINAM\x06\0\0\0Hello\0IART\x08\0\0\0Someone\0";
        let text = |id: &[u8], text: &[u8]| {
            let len = (text.len() as u32 + 1).to_be_bytes();
            [id, &len, &[0; 3], text].concat()
        };
        let frames = [text(b"TIT2", b"Hello"), text(b"TPE1", b"Someone")].concat();
        let id3v2 = [b"ID3\x03\0\0\0\0\0", &[frames.len() as u8][..], &frames].concat();

        let tmp = tempfile::tempdir().unwrap();
        let read = |name: &str, chunks: &[Chunk<'_>]| {
            let path = tmp.path().join(name);
            std::fs::write(&path, wave(chunks, &id3v1)).unwrap();
            read_one(&path).unwrap()
        };
        let fmt: Chunk<'_> = (b"fmt ", &format);
        let fact: Chunk<'_> = (b"fact", &samples);
        let data: Chunk<'_> = (b"data", &audio);
        for name in ["track.mp3", "track.wav"] {
            for (own, chunks) in [
                (false, &[fmt, fact, data][..]),
                (false, &[fmt, data]),
                (true, &[fmt, fact, (b"LIST", info), data]),
                (true, &[fmt, (b"LIST", info), data]),
                (true, &[fmt, fact, data, (b"id3 ", &id3v2)]),
            ] {
                let row = read(name, chunks);
                let tags = match own {
                    true => ("Hello", "Someone"),
                    false => ("La paloma", "Serrat"),
                };
                assert_eq!((row.title.as_str(), row.artist.as_str()), tags);
                assert_eq!((row.codec.as_str(), row.sample_rate_hz), ("mp3", 44_100));
                assert!(
                    (1_000..1_100).contains(&row.duration_ms),
                    "{}",
                    row.duration_ms
                );
            }
        }

        // Plain samples stay a WAV, whatever the name says.
        let mut plain = format.clone();
        plain[0] = 1;
        plain[12..].copy_from_slice(&[4, 0, 16, 0]);
        let row = read("plain.mp3", &[(b"fmt ", &plain), data]);
        assert_eq!(row.codec, "wav");
    }

    #[test]
    fn replaygain_reads_out_of_an_ape_tag_beside_id3v2() {
        use lofty::config::WriteOptions;
        use lofty::prelude::TagExt;
        use lofty::tag::{ItemKey, Tag, TagType};

        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("rox-scanner-replaygain-ape");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut audio = Vec::new();
        for frame in 0..3u32 {
            audio.extend([0xFF, 0xFB, 0x90, 0x00]);
            audio.extend((0..413u32).map(|i| ((frame * 413 + i) * 7 % 251) as u8));
        }
        let path = dir.join("track.mp3");
        std::fs::write(&path, &audio).unwrap();

        let mut id3 = Tag::new(TagType::Id3v2);
        id3.insert_text(ItemKey::TrackTitle, "Levelled".into());
        id3.save_to_path(&path, WriteOptions::default()).unwrap();

        let mut ape = Tag::new(TagType::Ape);
        ape.insert_text(ItemKey::ReplayGainTrackGain, "-4.20 dB".into());
        ape.insert_text(ItemKey::ReplayGainTrackPeak, "0.912".into());
        ape.save_to_path(&path, WriteOptions::default()).unwrap();

        let row = read_one(&path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(row.title, "Levelled", "the primary tag still fills the row");
        assert_eq!(row.replay_gain.track_db, Some(-4.20));
        assert_eq!(row.replay_gain.track_peak, Some(0.912));
        assert_eq!(row.replay_gain.album_db, None);
    }

    /// Opening a pipe waits for a writer, so a scan that tried would never come back.
    #[cfg(unix)]
    #[test]
    fn a_pipe_named_like_audio_is_skipped_and_symlinks_still_count() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("music");
        std::fs::create_dir_all(dir.join("album")).unwrap();
        std::fs::create_dir_all(tmp.path().join("elsewhere")).unwrap();
        for name in ["album/1.mp3", "album/2.mp3"] {
            std::fs::write(dir.join(name), b"not audio").unwrap();
        }
        std::fs::write(tmp.path().join("elsewhere/3.mp3"), b"not audio").unwrap();

        // A linked file and a linked folder, both counted.
        std::os::unix::fs::symlink(dir.join("album/1.mp3"), dir.join("linked.mp3")).unwrap();
        std::os::unix::fs::symlink(tmp.path().join("elsewhere"), dir.join("linked")).unwrap();

        let made = std::process::Command::new("mkfifo")
            .arg(dir.join("album/hold.wav"))
            .status()
            .unwrap();
        assert!(made.success());

        let db = tmp.path().join("library.db");
        let root = dir.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut conn = store::open(&db).unwrap();
            store::init_schema(&conn).unwrap();
            let s = scan(&mut conn, &root, &Exclusions::default(), |_, _, _| true).unwrap();
            let _ = tx.send((s.indexed, store::count(&conn).unwrap()));
        });

        // Fails here instead of hanging the run if the scan opened the pipe.
        let outcome = rx.recv_timeout(std::time::Duration::from_secs(20));
        assert_eq!(outcome.expect("the scan finished"), (4, 4));
    }

    /// The watcher hands changed paths to reindex without a walk.
    #[cfg(unix)]
    #[test]
    fn a_pipe_handed_to_reindex_is_skipped() {
        let tmp = tempfile::tempdir().unwrap();
        let pipe = tmp.path().join("hold.flac");
        let made = std::process::Command::new("mkfifo")
            .arg(&pipe)
            .status()
            .unwrap();
        assert!(made.success());

        let db = tmp.path().join("library.db");
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut conn = store::open(&db).unwrap();
            store::init_schema(&conn).unwrap();
            let _ = tx.send(reindex(&mut conn, &[pipe]).unwrap());
        });

        let outcome = rx.recv_timeout(std::time::Duration::from_secs(20));
        assert_eq!(outcome.expect("the reindex finished"), 0);
    }

    #[test]
    fn a_rescan_reads_a_file_stored_without_a_length_again() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("music");
        std::fs::create_dir_all(&dir).unwrap();
        let path = crate::writer::mp3_file(&dir, "track.mp3");

        let mut conn = store::open(&tmp.path().join("library.db")).unwrap();
        store::init_schema(&conn).unwrap();
        let rescan = |conn: &mut Connection| {
            scan(conn, &dir, &Exclusions::default(), |_, _, _| true)
                .unwrap()
                .indexed
        };

        rescan(&mut conn);
        assert_eq!(rescan(&mut conn), 0, "an unchanged file is skipped");

        conn.execute("UPDATE tracks SET duration_ms = 0", [])
            .unwrap();
        assert_eq!(rescan(&mut conn), 1);
        let length: i64 = conn
            .query_row(
                "SELECT duration_ms FROM tracks WHERE path = ?1",
                [path.to_str().unwrap()],
                |row| row.get(0),
            )
            .unwrap();
        assert!(length > 0);
    }

    #[test]
    fn rescan_prunes_deleted_files() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("rox-scanner-prune");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("a")).unwrap();
        std::fs::create_dir_all(dir.join("b")).unwrap();
        let files = ["a/1.mp3", "a/2.mp3", "b/1.mp3"];
        for name in files {
            std::fs::write(dir.join(name), b"not audio").unwrap();
        }

        let mut conn = store::open(&tmp.path().join("library.db")).unwrap();
        store::init_schema(&conn).unwrap();
        let scan = |conn: &mut Connection| {
            scan(conn, &dir, &Exclusions::default(), |_, _, _| true).unwrap()
        };

        let s = scan(&mut conn);
        assert_eq!(s.indexed, 3);
        assert_eq!(s.removed, 0);
        assert_eq!(store::count(&conn).unwrap(), 3);

        std::fs::remove_file(dir.join("a/2.mp3")).unwrap();
        let s = scan(&mut conn);
        assert_eq!(s.removed, 1);
        assert_eq!(store::count(&conn).unwrap(), 2);
        assert!(
            store::id_for_path(
                &conn,
                crate::cue::LOCAL,
                dir.join("a").join("2.mp3").to_str().unwrap()
            )
            .unwrap()
            .is_none()
        );
        assert!(
            store::id_for_path(
                &conn,
                crate::cue::LOCAL,
                dir.join("a").join("1.mp3").to_str().unwrap()
            )
            .unwrap()
            .is_some()
        );

        std::fs::remove_dir_all(&dir).unwrap();
        let s = scan(&mut conn);
        assert_eq!(s.removed, 0);
        assert_eq!(store::count(&conn).unwrap(), 2);
    }

    #[test]
    fn a_rescan_keeps_files_whose_names_straddle_a_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("rox-scanner-prune-order");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("a")).unwrap();
        std::fs::create_dir_all(dir.join("a b")).unwrap();
        let files = [
            "a.mp3",
            "a b.mp3",
            "a-b.mp3",
            "a/1.mp3",
            "a/2.mp3",
            "a b/1.mp3",
        ];
        for name in files {
            std::fs::write(dir.join(name), b"not audio").unwrap();
        }
        let mut conn = store::open(&dir.join("library.db")).unwrap();
        store::init_schema(&conn).unwrap();
        assert_eq!(
            scan(&mut conn, &dir, &Exclusions::default(), |_, _, _| true)
                .unwrap()
                .indexed,
            files.len()
        );

        let s = scan(&mut conn, &dir, &Exclusions::default(), |_, _, _| true).unwrap();
        assert_eq!(s.removed, 0);
        assert_eq!(s.unchanged, files.len());
        assert_eq!(store::count(&conn).unwrap(), files.len() as u64);

        std::fs::remove_file(dir.join("a/1.mp3")).unwrap();
        let s = scan(&mut conn, &dir, &Exclusions::default(), |_, _, _| true).unwrap();
        assert_eq!(s.removed, 1);
        assert!(
            store::id_for_path(
                &conn,
                crate::cue::LOCAL,
                dir.join("a.mp3").to_str().unwrap()
            )
            .unwrap()
            .is_some(),
            "the file next to the folder is untouched"
        );
    }

    #[test]
    fn an_aborted_scan_prunes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("rox-scanner-prune-aborted");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["1.mp3", "2.mp3", "3.mp3"] {
            std::fs::write(dir.join(name), b"not audio").unwrap();
        }
        let mut conn = store::open(&dir.join("library.db")).unwrap();
        store::init_schema(&conn).unwrap();
        assert_eq!(
            scan(&mut conn, &dir, &Exclusions::default(), |_, _, _| true)
                .unwrap()
                .indexed,
            3
        );

        std::fs::remove_file(dir.join("2.mp3")).unwrap();
        let s = scan(&mut conn, &dir, &Exclusions::default(), |_, _, _| false).unwrap();
        assert!(s.aborted, "the progress callback said stop");
        assert_eq!(s.removed, 0);
        assert_eq!(store::count(&conn).unwrap(), 3);

        let s = scan(&mut conn, &dir, &Exclusions::default(), |_, _, _| true).unwrap();
        assert_eq!(s.removed, 1);
        assert_eq!(store::count(&conn).unwrap(), 2);
    }

    #[test]
    fn a_stop_while_listing_folders_ends_the_scan_there() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("music");
        for album in ["a", "b", "c"] {
            std::fs::create_dir_all(dir.join(album)).unwrap();
            std::fs::write(dir.join(album).join("1.mp3"), b"not audio").unwrap();
        }
        let mut conn = store::open(&tmp.path().join("library.db")).unwrap();
        store::init_schema(&conn).unwrap();
        scan(&mut conn, &dir, &Exclusions::default(), |_, _, _| true).unwrap();
        std::fs::remove_file(dir.join("a/1.mp3")).unwrap();

        let calls = AtomicUsize::new(0);
        let s = scan(&mut conn, &dir, &Exclusions::default(), |_, total, _| {
            assert_eq!(total, 0, "no file is read after the stop");
            calls.fetch_add(1, Ordering::Relaxed) < 1
        })
        .unwrap();

        assert!(s.aborted);
        assert_eq!(
            calls.load(Ordering::Relaxed),
            2,
            "no folder after the stop is opened"
        );
        assert_eq!(store::count(&conn).unwrap(), 3, "nothing is pruned");
    }

    #[test]
    fn read_one_fills_path_on_loose_file() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("rox-scanner-read-one");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("loose track.mp3");
        std::fs::write(&path, b"not audio").unwrap();

        let row = read_one(&path).unwrap();
        assert_eq!(row.path, path.to_string_lossy());
        assert_eq!(row.title, "loose track");
        assert_eq!(row.codec, "mp3");
        assert_eq!(row.size, 9);
        assert!(row.mtime > 0);

        assert!(read_one(&dir.join("missing.mp3")).is_none());
    }

    #[test]
    fn read_one_reads_sample_rate_and_depth() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("rox-scanner-properties");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tone.wav");
        std::fs::write(&path, pcm_wav(44100, 16, 2, 1)).unwrap();

        let row = read_one(&path).unwrap();
        assert_eq!(row.codec, "wav");
        assert_eq!(row.sample_rate_hz, 44100);
        assert_eq!(row.bit_depth, 16);
    }

    const SHEET: &str = r#"REM GENRE "Post Rock"
REM DATE 2003
PERFORMER "The Band"
TITLE "The Album"
FILE "disc.wav" WAVE
  TRACK 01 AUDIO
    TITLE "One"
    INDEX 01 00:00:00
  TRACK 02 AUDIO
    TITLE "Two"
    PERFORMER "Guest"
    INDEX 01 00:03:00
  TRACK 03 AUDIO
    TITLE "Three"
    INDEX 01 00:06:00
"#;

    fn cue_fixture(tmp: &tempfile::TempDir, name: &str) -> (PathBuf, Connection) {
        let dir = tmp.path().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("disc.wav"), pcm_wav(44100, 16, 2, 12)).unwrap();
        let conn = store::open(&tmp.path().join("library.db")).unwrap();
        store::init_schema(&conn).unwrap();
        (dir, conn)
    }

    #[allow(clippy::type_complexity)]
    fn subsongs(conn: &Connection, image: &Path) -> Vec<(u16, String, String, u32)> {
        let mut stmt = conn
            .prepare(
                "SELECT sub, title, artist, duration_ms FROM tracks
                 WHERE path = ?1 ORDER BY sub",
            )
            .unwrap();
        let rows = stmt
            .query_map([image.to_str().unwrap()], |r| {
                Ok((
                    r.get::<_, i64>(0)? as u16,
                    r.get(1)?,
                    r.get(2)?,
                    r.get::<_, i64>(3)? as u32,
                ))
            })
            .unwrap();
        rows.map(Result::unwrap).collect()
    }

    fn touch_ahead(path: &Path) {
        let ahead = std::time::SystemTime::now() + std::time::Duration::from_secs(120);
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(ahead)
            .unwrap();
    }

    #[test]
    fn a_cue_sheet_splits_its_image_into_tracks() {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, mut conn) = cue_fixture(&tmp, "rox-scanner-cue-split");
        let image = dir.join("disc.wav");
        std::fs::write(dir.join("disc.cue"), SHEET).unwrap();

        let summary = scan(&mut conn, &dir, &Exclusions::default(), |_, _, _| true).unwrap();
        assert_eq!(summary.indexed, 3, "one row per cue track");
        assert_eq!(store::count(&conn).unwrap(), 3, "and no plain image row");

        let rows = subsongs(&conn, &image);
        assert_eq!(
            rows,
            [
                (1, "One".to_string(), "The Band".to_string(), 3_000),
                (2, "Two".to_string(), "Guest".to_string(), 3_000),
                (3, "Three".to_string(), "The Band".to_string(), 6_000),
            ]
        );

        let (album, album_artist, genre, year, codec, rate, depth): (
            String,
            String,
            String,
            u16,
            String,
            u32,
            u8,
        ) = conn
            .query_row(
                "SELECT album, album_artist, genre, year, codec, sample_rate, bit_depth
                 FROM tracks WHERE sub = 2",
                [],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                        r.get(6)?,
                    ))
                },
            )
            .unwrap();
        assert_eq!(album, "The Album");
        assert_eq!(album_artist, "The Band");
        assert_eq!(genre, "Post Rock");
        assert_eq!(year, 2003);
        assert_eq!((codec, rate, depth), ("wav".to_string(), 44100, 16));

        let path = image.to_str().unwrap();
        assert_eq!(
            store::queue_meta_for_key(&conn, crate::cue::LOCAL, path, 2)
                .unwrap()
                .span,
            Some(crate::cue::Span {
                start_ms: 3_000,
                end_ms: Some(6_000)
            })
        );
        assert_eq!(
            store::queue_meta_for_key(&conn, crate::cue::LOCAL, path, 3)
                .unwrap()
                .span,
            Some(crate::cue::Span {
                start_ms: 6_000,
                end_ms: None
            })
        );

        let summary = scan(&mut conn, &dir, &Exclusions::default(), |_, _, _| true).unwrap();
        assert_eq!((summary.indexed, summary.unchanged), (0, 3));
        assert_eq!(summary.removed, 0, "a claimed image is not a missing file");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_cue_sheet_resolves_its_image_by_stem() {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, mut conn) = cue_fixture(&tmp, "rox-scanner-cue-stem");
        std::fs::write(dir.join("disc.cue"), SHEET.replace("disc.wav", "DISC.aiff")).unwrap();

        scan(&mut conn, &dir, &Exclusions::default(), |_, _, _| true).unwrap();
        assert_eq!(subsongs(&conn, &dir.join("disc.wav")).len(), 3);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_deleted_cue_sheet_gives_the_image_back_whole() {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, mut conn) = cue_fixture(&tmp, "rox-scanner-cue-deleted");
        let image = dir.join("disc.wav");
        std::fs::write(dir.join("disc.cue"), SHEET).unwrap();
        scan(&mut conn, &dir, &Exclusions::default(), |_, _, _| true).unwrap();
        assert_eq!(store::count(&conn).unwrap(), 3);

        std::fs::remove_file(dir.join("disc.cue")).unwrap();
        scan(&mut conn, &dir, &Exclusions::default(), |_, _, _| true).unwrap();

        assert_eq!(
            subsongs(&conn, &image),
            [(0, "disc".to_string(), String::new(), 12_000)],
            "one row for the whole image, titled off its filename"
        );
        assert!(store::cue_spans(&conn).unwrap().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_new_cue_sheet_replaces_the_plain_row() {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, mut conn) = cue_fixture(&tmp, "rox-scanner-cue-added");
        let image = dir.join("disc.wav");
        scan(&mut conn, &dir, &Exclusions::default(), |_, _, _| true).unwrap();
        assert_eq!(subsongs(&conn, &image).len(), 1, "one plain row to start");

        std::fs::write(dir.join("disc.cue"), SHEET).unwrap();
        scan(&mut conn, &dir, &Exclusions::default(), |_, _, _| true).unwrap();

        let subs: Vec<u16> = subsongs(&conn, &image).iter().map(|r| r.0).collect();
        assert_eq!(subs, [1, 2, 3], "the plain row gave way to the tracks");
        assert_eq!(store::cue_spans(&conn).unwrap().len(), 3);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn editing_a_cue_sheet_reindexes_the_image() {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, mut conn) = cue_fixture(&tmp, "rox-scanner-cue-edited");
        let image = dir.join("disc.wav");
        let cue = dir.join("disc.cue");
        std::fs::write(&cue, SHEET).unwrap();
        scan(&mut conn, &dir, &Exclusions::default(), |_, _, _| true).unwrap();

        std::fs::write(&cue, SHEET.replace("\"Two\"", "\"Second\"")).unwrap();
        touch_ahead(&cue);
        let summary = scan(&mut conn, &dir, &Exclusions::default(), |_, _, _| true).unwrap();

        assert_eq!((summary.indexed, summary.unchanged), (3, 0));
        assert_eq!(subsongs(&conn, &image)[1].1, "Second");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_shortened_cue_sheet_drops_the_track_it_no_longer_lists() {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, mut conn) = cue_fixture(&tmp, "rox-scanner-cue-shortened");
        let image = dir.join("disc.wav");
        let cue = dir.join("disc.cue");
        std::fs::write(&cue, SHEET).unwrap();
        scan(&mut conn, &dir, &Exclusions::default(), |_, _, _| true).unwrap();

        let shorter = SHEET
            .split("  TRACK 03")
            .next()
            .expect("the sheet splits at its last track")
            .to_string();
        std::fs::write(&cue, shorter).unwrap();
        touch_ahead(&cue);
        scan(&mut conn, &dir, &Exclusions::default(), |_, _, _| true).unwrap();

        let rows = subsongs(&conn, &image);
        assert_eq!(rows.iter().map(|r| r.0).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(
            rows[1].3, 9_000,
            "track two now runs to the end of the file"
        );
        assert_eq!(store::cue_spans(&conn).unwrap().len(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reindex_takes_a_cue_sheet_as_a_re_cut() {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, mut conn) = cue_fixture(&tmp, "rox-scanner-cue-reindex");
        let image = dir.join("disc.wav");
        scan(&mut conn, &dir, &Exclusions::default(), |_, _, _| true).unwrap();
        assert_eq!(subsongs(&conn, &image).len(), 1);

        let cue = dir.join("disc.cue");
        std::fs::write(&cue, SHEET).unwrap();
        assert_eq!(reindex(&mut conn, std::slice::from_ref(&cue)).unwrap(), 3);

        let subs: Vec<u16> = subsongs(&conn, &image).iter().map(|r| r.0).collect();
        assert_eq!(subs, [1, 2, 3]);
        assert_eq!(
            store::count(&conn).unwrap(),
            3,
            "the sheet itself never becomes a row"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn pcm_wav(rate: u32, bits: u16, channels: u16, seconds: u32) -> Vec<u8> {
        let block_align = channels * bits / 8;
        let byte_rate = rate * block_align as u32;
        let data = vec![0u8; (byte_rate * seconds) as usize];
        let mut out = Vec::with_capacity(data.len() + 44);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&channels.to_le_bytes());
        out.extend_from_slice(&rate.to_le_bytes());
        out.extend_from_slice(&byte_rate.to_le_bytes());
        out.extend_from_slice(&block_align.to_le_bytes());
        out.extend_from_slice(&bits.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&data);
        out
    }

    #[test]
    fn cue_tracks_inherit_the_sort_names_of_the_values_they_keep() {
        let image = fallback_row(Path::new("/music/disc.flac"));
        let image_tags = TrackRow {
            title: "Disc".into(),
            title_sort: "Disc, The".into(),
            artist: "米津玄師".into(),
            artist_sort: "Yonezu, Kenshi".into(),
            album_artist: "米津玄師".into(),
            album_artist_sort: "Yonezu, Kenshi".into(),
            album: "STRAY SHEEP".into(),
            album_sort: "Stray Sheep".into(),
            ..image
        };
        let track = |number: u16, title: &str, performer: &str| crate::cue::CueTrack {
            number,
            title: title.into(),
            performer: performer.into(),
            songwriter: String::new(),
            span: crate::cue::Span {
                start_ms: u32::from(number) * 1_000,
                end_ms: None,
            },
        };
        let claim = Claim {
            cue_path: PathBuf::from("/music/disc.cue"),
            cue_mtime: 0,
            album: String::new(),
            album_artist: String::new(),
            genre: String::new(),
            year: 0,
            tracks: vec![track(1, "One", "米津玄師"), track(2, "Two", "Guest")],
        };

        let rows = cue_rows(Path::new("/music/disc.flac"), &claim, &image_tags, 0, 0);
        let sorts = |row: &TrackRow| {
            (
                row.title_sort.clone(),
                row.artist_sort.clone(),
                row.album_artist_sort.clone(),
                row.album_sort.clone(),
            )
        };
        assert_eq!(
            sorts(&rows[0]),
            (
                String::new(),
                "Yonezu, Kenshi".to_string(),
                "Yonezu, Kenshi".to_string(),
                "Stray Sheep".to_string()
            )
        );
        assert_eq!(
            sorts(&rows[1]),
            (
                String::new(),
                String::new(),
                String::new(),
                "Stray Sheep".to_string()
            )
        );
    }

    #[test]
    fn a_sheet_naming_no_performer_keeps_the_images_artists() {
        let image = fallback_row(Path::new("/music/01.wav"));
        let image_tags = TrackRow {
            artist: "toe feat. Toki Asako".into(),
            artist_sort: "toe".into(),
            album_artist: "toe".into(),
            album_artist_sort: "toe".into(),
            ..image
        };
        let claim = Claim {
            cue_path: PathBuf::from("/music/album.cue"),
            cue_mtime: 0,
            album: String::new(),
            album_artist: String::new(),
            genre: String::new(),
            year: 0,
            tracks: vec![crate::cue::CueTrack {
                number: 1,
                title: String::new(),
                performer: String::new(),
                songwriter: String::new(),
                span: crate::cue::Span {
                    start_ms: 0,
                    end_ms: None,
                },
            }],
        };

        let rows = cue_rows(Path::new("/music/01.wav"), &claim, &image_tags, 0, 0);
        assert_eq!(rows[0].artist, "toe feat. Toki Asako");
        assert_eq!(rows[0].artist_sort, "toe");
        assert_eq!(rows[0].album_artist, "toe");
        assert_eq!(rows[0].album_artist_sort, "toe");
    }

    #[test]
    fn a_file_the_sheet_gives_one_track_keeps_its_own_tags() {
        let image = fallback_row(Path::new("/music/01.wav"));
        let image_tags = TrackRow {
            title: "反逆する風景".into(),
            artist: "toe".into(),
            album_artist: "toe".into(),
            album: "the book about my idle plot on a vague anxiety".into(),
            year: 2005,
            month: 8,
            day: 31,
            rating: 80,
            bpm: Some(92.0),
            replay_gain: crate::replaygain::ReplayGain {
                track_db: Some(-6.5),
                ..Default::default()
            },
            ..image
        };
        let claim = Claim {
            cue_path: PathBuf::from("/music/album.cue"),
            cue_mtime: 0,
            album: "Unknown Title".into(),
            album_artist: "Unknown Artist".into(),
            genre: "Post-Rock".into(),
            year: 1999,
            tracks: vec![crate::cue::CueTrack {
                number: 1,
                title: "Track01".into(),
                performer: "Unknown Artist".into(),
                songwriter: String::new(),
                span: crate::cue::Span {
                    start_ms: 0,
                    end_ms: None,
                },
            }],
        };

        let rows = cue_rows(Path::new("/music/01.wav"), &claim, &image_tags, 0, 0);
        let row = &rows[0];
        assert_eq!(row.title, "反逆する風景");
        assert_eq!(row.artist, "toe");
        assert_eq!(row.album_artist, "toe");
        assert_eq!(row.album, "the book about my idle plot on a vague anxiety");
        assert_eq!((row.year, row.month, row.day), (2005, 8, 31));
        assert_eq!(row.genre, "Post-Rock", "the sheet fills what no tag names");
        assert_eq!(row.rating, 80);
        assert_eq!(row.bpm, Some(92.0));
        assert_eq!(row.replay_gain.track_db, Some(-6.5));
    }

    #[test]
    fn an_untagged_file_takes_the_sheets_title_over_its_file_name() {
        let image_tags = fallback_row(Path::new("/music/01.wav"));
        let claim = Claim {
            cue_path: PathBuf::from("/music/album.cue"),
            cue_mtime: 0,
            album: String::new(),
            album_artist: String::new(),
            genre: String::new(),
            year: 0,
            tracks: vec![crate::cue::CueTrack {
                number: 1,
                title: "One".into(),
                performer: String::new(),
                songwriter: String::new(),
                span: crate::cue::Span {
                    start_ms: 0,
                    end_ms: None,
                },
            }],
        };

        let rows = cue_rows(Path::new("/music/01.wav"), &claim, &image_tags, 0, 0);
        assert_eq!(rows[0].title, "One");
    }

    #[test]
    fn a_riff_track_number_reads_past_its_total() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("rox-scanner-riff-track");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut wav = pcm_wav(44100, 16, 2, 1);
        let mut info = b"INFO".to_vec();
        for (id, text) in [(b"INAM", "One"), (b"IPRT", "1/13")] {
            let mut value = text.as_bytes().to_vec();
            value.push(0);
            info.extend_from_slice(id);
            info.extend_from_slice(&(value.len() as u32).to_le_bytes());
            info.extend_from_slice(&value);
            if value.len() % 2 == 1 {
                info.push(0);
            }
        }
        wav.extend_from_slice(b"LIST");
        wav.extend_from_slice(&(info.len() as u32).to_le_bytes());
        wav.extend_from_slice(&info);
        let riff_len = (wav.len() - 8) as u32;
        wav[4..8].copy_from_slice(&riff_len.to_le_bytes());
        let path = dir.join("01.wav");
        std::fs::write(&path, &wav).unwrap();

        let row = read_one(&path).expect("the file reads");
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(row.title, "One");
        assert_eq!(row.track_no, 1);
    }

    fn opus_fixture() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../rox-playback/tests/fixtures/tone-440.opus")
    }

    #[test]
    fn read_one_indexes_an_opus_file() {
        let row = read_one(&opus_fixture()).expect("the fixture is readable");
        assert_eq!(row.codec, "opus");
        assert!(
            row.duration_ms.abs_diff(1000) <= 10,
            "one second within 10 ms, got {} ms",
            row.duration_ms
        );

        assert_eq!(row.sample_rate_hz, 48_000);
        assert!(
            row.replay_gain.track_db.is_none(),
            "the fixture is untagged"
        );
    }

    #[test]
    fn read_one_converts_an_opus_r128_gain_to_replaygain() {
        use lofty::config::{ParseOptions, WriteOptions};
        use lofty::file::AudioFile;

        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp
            .path()
            .join(format!("rox-scanner-opus-r128-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tone.opus");
        std::fs::copy(opus_fixture(), &path).unwrap();

        let mut file = std::fs::File::open(&path).unwrap();
        let mut opus = OpusFile::read_from(&mut file, ParseOptions::new()).unwrap();
        opus.vorbis_comments_mut()
            .push("R128_TRACK_GAIN".to_string(), "-1280".to_string());
        opus.save_to_path(&path, WriteOptions::default()).unwrap();

        let row = read_one(&path).unwrap();
        assert_eq!(row.replay_gain.track_db, Some(0.0));
        assert_eq!(
            row.replay_gain.album_db, None,
            "only the track key was written"
        );
        assert_eq!(
            row.replay_gain.track_peak, None,
            "the R128 scheme has no peaks to read"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_day_first_date_scans_as_its_year() {
        use lofty::config::{ParseOptions, WriteOptions};
        use lofty::file::AudioFile;

        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp
            .path()
            .join(format!("rox-scanner-date-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tone.opus");
        std::fs::copy(opus_fixture(), &path).unwrap();

        let mut file = std::fs::File::open(&path).unwrap();
        let mut opus = OpusFile::read_from(&mut file, ParseOptions::new()).unwrap();
        opus.vorbis_comments_mut()
            .push("DATE".to_string(), "12.06.2007".to_string());
        opus.save_to_path(&path, WriteOptions::default()).unwrap();

        let row = read_one(&path).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(row.year, 2007);
        assert_eq!((row.month, row.day), (6, 12));
    }

    /// Every tag the table carries, as each test file writes it.
    fn every_text_tag() -> Vec<(crate::text_tags::TextTag, &'static str)> {
        use crate::text_tags::TextTag as T;

        let want = vec![
            (T::ReleaseType, "album; live"),
            (T::ReleaseStatus, "official"),
            (T::Label, "Label"),
            (T::Media, "CD"),
            (T::ReleaseCountry, "GB"),
            (T::CatalogNumber, "CAT 1"),
            (T::Barcode, "0123456789012"),
            (T::Asin, "B000002UB2"),
            (T::DiscSubtitle, "Disc Subtitle"),
            (T::Work, "Work"),
            (T::Movement, "Allegro"),
            (T::Grouping, "Grouping"),
            (T::Conductor, "Conductor"),
            (T::Lyricist, "Lyricist"),
            (T::Arranger, "Arranger"),
            (T::Remixer, "Remixer"),
            (T::ComposerSort, "Bach, Johann Sebastian"),
            (T::ReleaseId, "release-id"),
            (T::ReleaseGroupId, "release-group-id"),
            (T::ArtistId, "artist-id-1; artist-id-2"),
            (T::AlbumArtistId, "album-artist-id"),
            (T::DiscId, "disc-id"),
        ];
        assert_eq!(want.len(), crate::text_tags::TextTag::COUNT);
        want
    }

    fn assert_every_text_tag(row: &TrackRow) {
        for (tag, value) in every_text_tag() {
            assert_eq!(row.text_tags.get(tag), value, "{tag:?}");
        }
    }

    #[test]
    fn a_flac_reads_every_stored_tag_and_both_original_keys() {
        use lofty::config::WriteOptions;
        use lofty::prelude::TagExt;

        let tmp = tempfile::tempdir().unwrap();
        let flac = writer::flac_file(tmp.path(), "a.flac");
        let mut comments = lofty::ogg::VorbisComments::default();
        for (key, value) in [
            ("ORIGINALYEAR", "1995"),
            ("ORIGINALDATE", "1995-10-01"),
            ("COMPILATION", "1"),
            ("MOVEMENT", "2"),
            ("RELEASETYPE", "album"),
            ("RELEASETYPE", "live"),
            ("RELEASESTATUS", "official"),
            ("LABEL", "Label"),
            ("MEDIA", "CD"),
            ("RELEASECOUNTRY", "GB"),
            ("CATALOGNUMBER", "CAT 1"),
            ("BARCODE", "0123456789012"),
            ("ASIN", "B000002UB2"),
            ("DISCSUBTITLE", "Disc Subtitle"),
            ("WORK", "Work"),
            ("MOVEMENTNAME", "Allegro"),
            ("GROUPING", "Grouping"),
            ("CONDUCTOR", "Conductor"),
            ("LYRICIST", "Lyricist"),
            ("ARRANGER", "Arranger"),
            ("REMIXER", "Remixer"),
            ("COMPOSERSORT", "Bach, Johann Sebastian"),
            ("MUSICBRAINZ_ALBUMID", "release-id"),
            ("MUSICBRAINZ_RELEASEGROUPID", "release-group-id"),
            ("MUSICBRAINZ_ARTISTID", "artist-id-1"),
            ("MUSICBRAINZ_ARTISTID", "artist-id-2"),
            ("MUSICBRAINZ_ALBUMARTISTID", "album-artist-id"),
            ("MUSICBRAINZ_DISCID", "disc-id"),
        ] {
            comments.push(key.to_string(), value.to_string());
        }
        comments
            .save_to_path(&flac, WriteOptions::default())
            .unwrap();

        let row = read_one(&flac).unwrap();
        assert_eq!(
            row.original_date,
            crate::year::Date {
                year: 1995,
                month: 10,
                day: 1
            },
            "the full date wins over the year listed first"
        );

        assert_eq!(row.compilation, Some(true));
        assert_eq!(row.movement_no, 2);
        assert_every_text_tag(&row);
    }

    #[test]
    fn an_mp3_reads_every_stored_tag_out_of_its_frames() {
        use lofty::config::WriteOptions;
        use lofty::id3::v2::{Frame, FrameId, Id3v2Tag, KeyValueFrame, TextInformationFrame};
        use lofty::prelude::TagExt;
        use lofty::tag::{ItemKey, Tag, TagType};

        let tmp = tempfile::tempdir().unwrap();
        let mp3 = writer::mp3_file(tmp.path(), "a.mp3");

        let mut generic = Tag::new(TagType::Id3v2);
        for (key, value) in [
            (ItemKey::OriginalReleaseDate, "1995-10-01"),
            (ItemKey::FlagCompilation, "0"),
            (ItemKey::Publisher, "Label"),
            (ItemKey::OriginalMediaType, "CD"),
            (ItemKey::SetSubtitle, "Disc Subtitle"),
            (ItemKey::Movement, "Allegro"),
            (ItemKey::ContentGroup, "Grouping"),
            (ItemKey::Conductor, "Conductor"),
            (ItemKey::Lyricist, "Lyricist"),
            (ItemKey::Remixer, "Remixer"),
            (ItemKey::ComposerSortOrder, "Bach, Johann Sebastian"),
        ] {
            assert!(generic.insert_text(key, value.into()), "{key:?}");
        }

        let mut id3: Id3v2Tag = generic.into();
        id3.insert(Frame::Text(TextInformationFrame::new(
            FrameId::Valid("MVIN".into()),
            lofty::TextEncoding::UTF8,
            "2/4",
        )));
        id3.insert(Frame::KeyValue(KeyValueFrame::new(
            FrameId::Valid("TIPL".into()),
            lofty::TextEncoding::UTF8,
            vec![("arranger".into(), "Arranger".into())],
        )));
        // What Picard writes as TXXX frames, by its descriptions.
        for (description, value) in [
            ("MusicBrainz Album Type", "album\0live"),
            ("MusicBrainz Album Release Country", "GB"),
            ("CATALOGNUMBER", "CAT 1"),
            ("BARCODE", "0123456789012"),
            ("WORK", "Work"),
            ("MusicBrainz Album Id", "release-id"),
            ("MusicBrainz Release Group Id", "release-group-id"),
            ("MusicBrainz Album Artist Id", "album-artist-id"),
            ("MusicBrainz Album Status", "official"),
            ("ASIN", "B000002UB2"),
            ("MusicBrainz Artist Id", "artist-id-1\0artist-id-2"),
            ("MusicBrainz Disc Id", "disc-id"),
        ] {
            id3.insert_user_text(description.into(), value.into());
        }
        id3.save_to_path(&mp3, WriteOptions::default()).unwrap();

        let row = read_one(&mp3).unwrap();
        assert_eq!(
            row.original_date,
            crate::year::Date {
                year: 1995,
                month: 10,
                day: 1
            }
        );

        assert_eq!(row.compilation, Some(false));
        assert_eq!(row.movement_no, 2);
        assert_every_text_tag(&row);
    }

    /// Written through the tag editor's own path, so what it adds is what the library lists.
    #[test]
    fn every_format_gives_a_custom_tag_the_same_name() {
        use crate::writer::{
            Change, Field, ape_file, commit, flac_file, m4a_file, mp3_file, opus_file,
        };

        let tmp = tempfile::tempdir().unwrap();
        for path in [
            mp3_file(tmp.path(), "one.mp3"),
            flac_file(tmp.path(), "one.flac"),
            opus_file(tmp.path(), "one.opus"),
            ape_file(tmp.path(), "one.ape"),
        ] {
            let change = |name: &str, value: &str| Change {
                field: Field::Custom(name.to_string()),
                value: Some(value.to_string()),
            };
            let changes = [change("Shelf", "Top"), change("REPLAYGAIN_REFERENCE", "89")];
            commit(&path, &changes).unwrap();

            let row = read_one(&path).unwrap();
            let shelf = row
                .custom_tags
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case("shelf"));
            assert_eq!(
                shelf.map(|(_, value)| value.as_str()),
                Some("Top"),
                "{path:?}"
            );
            assert!(
                !row.custom_tags
                    .iter()
                    .any(|(name, _)| name.starts_with("REPLAY")),
                "{path:?}"
            );
        }
        // The MP4 fixture has no audio track, so its tag is read by itself.
        let path = m4a_file(tmp.path(), "one.m4a");
        let shelf = Change {
            field: Field::Custom("Shelf".to_string()),
            value: Some("Top".to_string()),
        };
        commit(&path, &[shelf]).unwrap();

        let mut file = std::fs::File::open(&path).unwrap();
        let opts = crate::parse_opts().read_properties(false);
        let mp4 = <lofty::mp4::Mp4File as lofty::file::AudioFile>::read_from(&mut file, opts);
        assert_eq!(
            crate::writer::custom_ilst(mp4.unwrap().ilst().unwrap()),
            [("Shelf".to_string(), "Top".to_string())]
        );
    }

    #[test]
    fn an_ogg_vorbis_file_gets_the_raw_reads_too() {
        use crate::text_tags::TextTag;
        use lofty::config::{ParseOptions, WriteOptions};
        use lofty::file::AudioFile;

        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("silence.ogg");
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/silence.ogg");
        std::fs::copy(fixture, &path).unwrap();

        let mut file = std::fs::File::open(&path).unwrap();
        let mut vorbis = VorbisFile::read_from(&mut file, ParseOptions::new()).unwrap();
        for (key, value) in [
            ("MUSICBRAINZ_ALBUMSTATUS", "official"),
            ("COMPOSERSORT", "Bach, Johann Sebastian"),
            ("ORIGINALDATE", "1995-10"),
        ] {
            vorbis
                .vorbis_comments_mut()
                .push(key.to_string(), value.to_string());
        }
        vorbis.save_to_path(&path, WriteOptions::default()).unwrap();

        let row = read_one(&path).unwrap();
        assert_eq!(row.codec, "vorbis");
        assert_eq!(row.text_tags.get(TextTag::ReleaseStatus), "official");
        assert_eq!(
            row.text_tags.get(TextTag::ComposerSort),
            "Bach, Johann Sebastian"
        );
        assert_eq!(
            (row.original_date.year, row.original_date.month),
            (1995, 10)
        );
        assert_eq!(row.compilation, None);
    }

    #[test]
    fn a_wav_reads_the_raw_frames_of_its_id3_chunk() {
        use crate::text_tags::TextTag;
        use lofty::config::WriteOptions;
        use lofty::id3::v2::Id3v2Tag;
        use lofty::prelude::TagExt;

        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("one.wav");
        std::fs::write(&path, pcm_wav(8000, 16, 1, 1)).unwrap();

        let mut id3 = Id3v2Tag::new();
        id3.insert_user_text("ASIN".into(), "B000002UB2".into());
        id3.insert_user_text("MusicBrainz Disc Id".into(), "disc-id".into());
        id3.save_to_path(&path, WriteOptions::default()).unwrap();

        let row = read_one(&path).unwrap();
        assert_eq!(row.text_tags.get(TextTag::Asin), "B000002UB2");
        assert_eq!(row.text_tags.get(TextTag::DiscId), "disc-id");
    }

    #[test]
    fn cue_tracks_carry_the_images_further_tags() {
        use crate::text_tags::TextTag;

        let mut image_tags = fallback_row(Path::new("/music/disc.flac"));
        image_tags.original_date = crate::year::Date {
            year: 1971,
            month: 0,
            day: 0,
        };
        image_tags.compilation = Some(false);
        image_tags.text_tags.set(TextTag::Label, "Label");

        let claim = Claim {
            cue_path: PathBuf::from("/music/disc.cue"),
            cue_mtime: 0,
            album: String::new(),
            album_artist: String::new(),
            genre: String::new(),
            year: 0,
            tracks: vec![crate::cue::CueTrack {
                number: 1,
                title: "One".into(),
                performer: String::new(),
                songwriter: String::new(),
                span: crate::cue::Span {
                    start_ms: 0,
                    end_ms: None,
                },
            }],
        };

        let rows = cue_rows(Path::new("/music/disc.flac"), &claim, &image_tags, 0, 0);
        assert_eq!(rows[0].original_date.year, 1971);
        assert_eq!(rows[0].compilation, Some(false));
        assert_eq!(rows[0].text_tags.get(TextTag::Label), "Label");
    }
}
