use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension};

use crate::TrackRow;

mod schema;
pub use schema::*;
mod stats;
pub use stats::*;
mod measure;
pub use measure::*;
mod hold;
pub mod peek;
pub use hold::{Settling, is_settling, settled, settling};

/// Every connection to a library file goes through here. While that file's own open checks and
/// upgrades the schema, this refuses as busy, so nothing reads a half-migrated file or races the
/// upgrade for its lock.
pub fn open(path: &Path) -> rusqlite::Result<Connection> {
    if is_settling(path) {
        return Err(hold::still_opening());
    }
    open_unheld(path)
}

/// The settling open itself, the one connection a hold lets through.
pub fn open_settling(settling: &Settling) -> rusqlite::Result<Connection> {
    open_unheld(settling.path())
}

fn open_unheld(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open(path)?;
    conn.busy_handler(Some(poll_busy))?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    Ok(conn)
}

/// Every write transaction opens here. Deferred, one that reads before its first write gets
/// SQLITE_BUSY at the upgrade at once while another connection writes: SQLite never runs the busy
/// handler for it. During a scan that dropped a fifth of the heart toggles and half the playlist
/// adds. Some read first only on some inputs, as `insert_batch` does once a measured gain exists,
/// so none of them is left deferred. Immediate takes the write lock at BEGIN and waits for it.
pub fn write_transaction(conn: &mut Connection) -> rusqlite::Result<rusqlite::Transaction<'_>> {
    conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
}

/// Another connection holding the write lock for `ms`, as a scan's batch does. Returns once the
/// lock is held. The handle yields the moment just before the holder commits: a write that waited
/// on it can't have returned earlier.
#[cfg(test)]
pub(crate) fn hold_write_lock(path: &Path, ms: u64) -> std::thread::JoinHandle<std::time::Instant> {
    let path = path.to_path_buf();
    let (held, ready) = std::sync::mpsc::channel();
    let holder = std::thread::spawn(move || {
        let conn = open(&path).unwrap();
        conn.execute_batch("BEGIN IMMEDIATE").unwrap();
        held.send(()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(ms));

        let releasing = std::time::Instant::now();
        conn.execute_batch("COMMIT").unwrap();
        releasing
    });
    ready.recv().unwrap();
    holder
}

/// A plain local track for tests that need rows to point at.
#[cfg(test)]
pub(crate) fn test_track(conn: &Connection, path: &str) -> i64 {
    conn.execute(
        "INSERT INTO tracks (path, title, artist, album_artist, album, genre, year, disc_no,
                             track_no, duration_ms, codec, bitrate, sample_rate, bit_depth,
                             size, mtime)
         VALUES (?1, 'Yesterday', 'The Beatles', '', ?1, '', 1965, 0, 1, 125000, 'flac', 900,
                 44100, 16, 1, 1)",
        [path],
    )
    .unwrap();
    conn.last_insert_rowid()
}

/// Runs `write` while another connection holds the write lock, and checks it waited for the
/// commit instead of failing.
#[cfg(test)]
pub(crate) fn lands_after_the_holder<T>(
    path: &Path,
    write: impl FnOnce() -> rusqlite::Result<T>,
) -> T {
    let holder = hold_write_lock(path, 150);
    let landed = write();
    let returned = std::time::Instant::now();
    let releasing = holder.join().unwrap();

    let landed = landed.unwrap_or_else(|e| panic!("the write failed instead of waiting: {e}"));
    assert!(
        returned >= releasing,
        "the write returned before the holder let go"
    );
    landed
}

/// Runs `update WHERE condition` only when a read finds a row `FROM rows WHERE condition`. The
/// end-of-scan relinks match nothing on most scans, and a read takes no write lock where the
/// UPDATE would hold it for the whole pass over the table. Both halves take the one condition.
pub(crate) fn update_if_any(
    conn: &Connection,
    rows: &str,
    update: &str,
    condition: &str,
) -> rusqlite::Result<usize> {
    let any: bool = conn.query_row(
        &format!("SELECT EXISTS (SELECT 1 FROM {rows} WHERE {condition})"),
        [],
        |row| row.get(0),
    )?;
    if !any {
        return Ok(0);
    }

    conn.execute(&format!("{update} WHERE {condition}"), [])
}

/// How long a statement waits on another connection's lock before it gives up as busy.
pub const BUSY_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

const BUSY_POLL_MS: u64 = 2;

/// SQLite's own handler sleeps 1, 2, 5 ... 50 ms and then 100 ms at a time after 228 ms, so a write
/// can sit up to 100 ms past the release. A fixed 2 ms poll lands it within a poll of the release.
/// Over a 5 s held lock it costs the waiter about 11 ms of CPU, against 17 at 1 ms. Setting
/// `busy_timeout` on a connection replaces this handler.
///
/// The wait is timed, not counted in polls: Windows rounds a 2 ms sleep up to its timer tick, and
/// 2,500 polls there ran to 79 s. A statement's polls all run on its own thread.
fn poll_busy(retries: i32) -> bool {
    thread_local! {
        static SINCE: std::cell::Cell<std::time::Instant> =
            std::cell::Cell::new(std::time::Instant::now());
    }

    let now = std::time::Instant::now();
    if retries == 0 {
        SINCE.set(now);
    }
    if now.duration_since(SINCE.get()) >= BUSY_WAIT {
        return false;
    }

    std::thread::sleep(std::time::Duration::from_millis(BUSY_POLL_MS));
    true
}

/// Another connection holds the lock. Waiting can fix it; nothing about the file is wrong.
pub fn is_busy(err: &rusqlite::Error) -> bool {
    use rusqlite::ErrorCode::{DatabaseBusy, DatabaseLocked};

    matches!(err.sqlite_error_code(), Some(DatabaseBusy | DatabaseLocked))
}

/// The file isn't a database SQLite can read: garbage, or cut short. A lock, a permission or a
/// missing folder is never this, and setting the file aside wouldn't fix them.
pub fn is_damaged(err: &rusqlite::Error) -> bool {
    use rusqlite::ErrorCode::{DatabaseCorrupt, NotADatabase};

    matches!(
        err.sqlite_error_code(),
        Some(NotADatabase | DatabaseCorrupt)
    )
}

/// Renames the database and its `-wal` and `-shm` to one free name with `stamp` in it. Nothing
/// is deleted, and an earlier set-aside with the same stamp keeps its name.
pub fn set_aside(path: &Path, stamp: &str) -> std::io::Result<PathBuf> {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let dir = path.parent().unwrap_or(Path::new("."));

    let free = |kept: &PathBuf| {
        [kept.clone(), sidecar(kept, "-wal"), sidecar(kept, "-shm")]
            .iter()
            .all(|file| !file.exists())
    };
    let kept = (1..)
        .map(|n| match n {
            1 => dir.join(format!("{stem}-damaged-{stamp}.db")),
            n => dir.join(format!("{stem}-damaged-{stamp}-{n}.db")),
        })
        .find(free)
        .expect("an unbounded range always finds a free name");

    std::fs::rename(path, &kept)?;

    for suffix in ["-wal", "-shm"] {
        let from = sidecar(path, suffix);
        if from.exists() {
            std::fs::rename(&from, sidecar(&kept, suffix))?;
        }
    }
    Ok(kept)
}

fn sidecar(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

pub fn count(conn: &Connection) -> rusqlite::Result<u64> {
    conn.query_row("SELECT COUNT(*) FROM tracks", [], |r| r.get::<_, i64>(0))
        .map(|n| n as u64)
}

/// The literal 1 is replaygain::Source::Measured's code, which SQL can't reference.
/// `measured_code_matches_the_sql` pins the two.
const KEEPS_MEASURED_GAIN: &str = "rg_source = 1
                    AND excluded.rg_track_gain IS NULL AND excluded.rg_album_gain IS NULL";

/// tempo::Source's Measured and Refused codes, pinned by `measured_code_matches_the_sql`.
const KEEPS_MEASURED_BPM: &str = "bpm_source IN (1, 2) AND excluded.bpm IS NULL";

/// The columns past insert_batch's numbered ones, in the order `tag_values` gives them.
fn tag_columns() -> Vec<&'static str> {
    let mut columns = vec![
        "original_year",
        "original_month",
        "original_day",
        "compilation",
        "movement_no",
    ];
    columns.extend(crate::text_tags::TextTag::ALL.map(crate::text_tags::TextTag::column));
    columns
}

fn tag_values(r: &TrackRow) -> Vec<&dyn rusqlite::ToSql> {
    let mut values: Vec<&dyn rusqlite::ToSql> = vec![
        &r.original_date.year,
        &r.original_date.month,
        &r.original_date.day,
        &r.compilation,
        &r.movement_no,
    ];
    values.extend(
        r.text_tags
            .values()
            .iter()
            .map(|v| v as &dyn rusqlite::ToSql),
    );
    values
}

pub fn insert_batch(conn: &mut Connection, rows: &[TrackRow]) -> rusqlite::Result<()> {
    insert_dated(conn, rows, &crate::intake::chain())
}

pub(crate) fn insert_dated(
    conn: &mut Connection,
    rows: &[TrackRow],
    chain: &crate::intake::Chain,
) -> rusqlite::Result<()> {
    let now = crate::intake::unix_now();

    // Ahead of the transaction: a creation date is read off the drive, which can be slow.
    let intakes: Vec<i64> = rows
        .iter()
        .map(|r| crate::intake::of_file(chain, &r.path, r.mtime, now))
        .collect();

    let spans_in_play = rows.iter().any(|r| r.cue.is_some()) || {
        conn.query_row("SELECT EXISTS (SELECT 1 FROM cue_tracks)", [], |r| {
            r.get::<_, i64>(0)
        })? == 1
    };

    let measured_in_play = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM tracks WHERE source = 'local' AND rg_source = ?1)",
        [crate::replaygain::Source::Measured.code()],
        |r| r.get::<_, i64>(0),
    )? == 1;
    // The tag columns follow the 36 numbered parameters, each overwritten on a rescan.
    let columns = tag_columns();
    let tag_names = columns.join(", ");
    let tag_params = (37..37 + columns.len())
        .map(|n| format!("?{n}"))
        .collect::<Vec<_>>()
        .join(", ");
    let tag_updates = columns
        .iter()
        .map(|column| format!("{column} = excluded.{column},"))
        .collect::<Vec<_>>()
        .join("\n");

    let tx = write_transaction(conn)?;
    {
        let mut stmt = tx.prepare_cached(&format!(
            "INSERT INTO tracks
             (path, sub, title, artist, album_artist, album, genre, year, disc_no, track_no,
              duration_ms, codec, bitrate, sample_rate, bit_depth, rating, added, size, mtime,
              rg_track_gain, rg_track_peak, rg_album_gain, rg_album_peak, rg_source,
              bpm, bpm_source,
              title_sort, artist_sort, album_artist_sort, album_sort, comment, month, day,
              recording_id, isrc, composer, lyrics, intake, {tag_names})
             VALUES (?1, ?23, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                     ?17, ?18, ?19, ?20, ?21, ?22, 0, ?24, 0, ?25, ?26, ?27, ?28, ?29, ?30, ?31,
                     ?32, ?33, ?34, ?35, ?36, {tag_params})
             ON CONFLICT (source, path, sub) DO UPDATE SET
                {tag_updates}
                title = excluded.title, artist = excluded.artist,
                album_artist = excluded.album_artist, album_artist_settled = 0,
                album = excluded.album, genre = excluded.genre,
                comment = excluded.comment,
                composer = excluded.composer,
                lyrics = (lyrics & ~{tag_lyrics}) | excluded.lyrics,
                recording_id = CASE
                    WHEN excluded.recording_id <> '' THEN excluded.recording_id
                    WHEN recording_source = 1 THEN recording_id
                    ELSE '' END,
                recording_source = CASE
                    WHEN excluded.recording_id = '' AND recording_source = 1 THEN 1
                    ELSE 0 END,
                isrc = excluded.isrc,
                title_sort = excluded.title_sort,
                artist_sort = excluded.artist_sort,
                album_artist_sort = excluded.album_artist_sort,
                album_sort = excluded.album_sort,
                year = excluded.year, month = excluded.month, day = excluded.day,
                disc_no = excluded.disc_no, track_no = excluded.track_no,
                duration_ms = excluded.duration_ms, codec = excluded.codec,
                bitrate = excluded.bitrate,
                sample_rate = excluded.sample_rate, bit_depth = excluded.bit_depth,
                rating = CASE excluded.rating WHEN 0 THEN rating ELSE excluded.rating END,
                rg_track_gain = CASE WHEN {keep} THEN rg_track_gain
                    ELSE excluded.rg_track_gain END,
                rg_track_peak = CASE WHEN {keep} THEN rg_track_peak
                    ELSE excluded.rg_track_peak END,
                rg_album_gain = CASE WHEN {keep} THEN rg_album_gain
                    ELSE excluded.rg_album_gain END,
                rg_album_peak = CASE WHEN {keep} THEN rg_album_peak
                    ELSE excluded.rg_album_peak END,
                rg_source = CASE WHEN {keep} THEN rg_source ELSE 0 END,
                bpm = CASE WHEN {keep_bpm} THEN bpm ELSE excluded.bpm END,
                bpm_source = CASE WHEN {keep_bpm} THEN bpm_source ELSE 0 END,
                shared = shared & ~{from_tags},
                size = excluded.size,
                mtime = excluded.mtime",
            from_tags = crate::links::share::FROM_TAGS,
            keep = KEEPS_MEASURED_GAIN,
            keep_bpm = KEEPS_MEASURED_BPM,
            tag_lyrics = crate::lyrics::held::TAG,
        ))?;

        let mut key_id = tx.prepare_cached(
            "SELECT id FROM tracks WHERE source = 'local' AND path = ?1 AND sub = ?2",
        )?;
        let mut put_span = tx.prepare_cached(
            "INSERT INTO cue_tracks (track_id, cue_path, start_ms, end_ms)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (track_id) DO UPDATE SET
                cue_path = excluded.cue_path,
                start_ms = excluded.start_ms,
                end_ms = excluded.end_ms",
        )?;
        let mut drop_span = tx.prepare_cached("DELETE FROM cue_tracks WHERE track_id = ?1")?;

        let mut is_known = tx.prepare_cached(
            "SELECT EXISTS (SELECT 1 FROM tracks
                WHERE source = 'local' AND path = ?1 AND sub = ?2)",
        )?;

        let mut grown: Vec<(String, String)> = Vec::new();
        for (r, intake) in rows.iter().zip(&intakes) {
            if measured_in_play
                && grew_the_album(r)
                && is_known
                    .query_row(rusqlite::params![r.path, r.sub], |row| row.get::<_, i64>(0))?
                    == 0
            {
                grown.push((r.album_artist.clone(), r.album.clone()));
            }
            let numbered = rusqlite::params![
                r.path,
                r.title,
                r.artist,
                r.album_artist,
                r.album,
                r.genre,
                r.year,
                r.disc_no,
                r.track_no,
                r.duration_ms,
                r.codec,
                r.bitrate_kbps,
                r.sample_rate_hz,
                r.bit_depth,
                r.rating,
                now,
                r.size as i64,
                r.mtime,
                r.replay_gain.track_db,
                r.replay_gain.track_peak,
                r.replay_gain.album_db,
                r.replay_gain.album_peak,
                r.sub,
                r.bpm,
                r.title_sort,
                r.artist_sort,
                r.album_artist_sort,
                r.album_sort,
                r.comment,
                r.month,
                r.day,
                r.recording_id,
                r.isrc,
                r.composer,
                if r.lyrics {
                    crate::lyrics::held::TAG
                } else {
                    0
                },
                intake,
            ];
            stmt.execute(rusqlite::params_from_iter(
                numbered.iter().copied().chain(tag_values(r)),
            ))?;
            let id: i64 = key_id.query_row(rusqlite::params![r.path, r.sub], |row| row.get(0))?;
            crate::extra_tags::store(&tx, id, &r.custom_tags)?;
            if !spans_in_play {
                continue;
            }
            match &r.cue {
                Some(slice) => {
                    put_span.execute(rusqlite::params![
                        id,
                        slice.cue_path,
                        slice.span.start_ms,
                        slice.span.end_ms,
                    ])?;
                }

                None => {
                    drop_span.execute([id])?;
                }
            }
        }
        if !grown.is_empty() {
            grown.sort();
            grown.dedup();
            for chunk in grown.chunks(CLEAR_ALBUMS_AT_ONCE) {
                let list = std::iter::repeat_n("(?, ?)", chunk.len())
                    .collect::<Vec<_>>()
                    .join(", ");
                // Only rox's own numbers go: clearing a tag-sourced row would delete something no
                // pass can put back.
                let mut clear = tx.prepare_cached(&format!(
                    "UPDATE tracks SET
                        rg_track_gain = NULL, rg_track_peak = NULL,
                        rg_album_gain = NULL, rg_album_peak = NULL,
                        rg_source = {tags}
                     WHERE source = 'local' AND rg_source = {measured}
                       AND (album_artist, album) IN (VALUES {list})",
                    tags = crate::replaygain::Source::Tags.code(),
                    measured = crate::replaygain::Source::Measured.code(),
                ))?;
                clear.execute(rusqlite::params_from_iter(
                    chunk.iter().flat_map(|(artist, album)| [artist, album]),
                ))?;
            }
        }
    }
    tx.commit()
}

const CLEAR_ALBUMS_AT_ONCE: usize = 256;

fn grew_the_album(r: &TrackRow) -> bool {
    r.sub == 0 && !r.album.is_empty() && r.replay_gain.track_db.is_none()
}

/// SQLite leaves foreign keys off unless a connection asks, so the CASCADE can't be relied on, and
/// a reused rowid would inherit a dead track's span.
fn sweep_cue_orphans(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute(
        "DELETE FROM cue_tracks WHERE track_id NOT IN (SELECT id FROM tracks)",
        [],
    )?;
    Ok(())
}

pub fn retain_subs(conn: &Connection, path: &str, keep: &[u16]) -> rusqlite::Result<usize> {
    // An empty keep deletes every row for the path: SQLite won't parse `NOT IN ()`.
    let list = if keep.is_empty() {
        "-1".to_string()
    } else {
        keep.iter()
            .map(|sub| sub.to_string())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let removed = conn.execute(
        &format!(
            "DELETE FROM tracks
             WHERE source = 'local' AND path = ?1 AND sub NOT IN ({list})"
        ),
        [path],
    )?;
    if removed > 0 {
        sweep_cue_orphans(conn)?;
    }
    Ok(removed)
}

pub fn cue_subs(conn: &Connection) -> rusqlite::Result<HashMap<String, Vec<u16>>> {
    let mut stmt = conn.prepare(
        "SELECT t.path, t.sub FROM tracks t JOIN cue_tracks c ON c.track_id = t.id
         WHERE t.source = 'local' ORDER BY t.path, t.sub",
    )?;
    let mut rows = stmt.query([])?;
    let mut out: HashMap<String, Vec<u16>> = HashMap::new();
    while let Some(row) = rows.next()? {
        out.entry(row.get(0)?)
            .or_default()
            .push(row.get::<_, i64>(1)? as u16);
    }
    Ok(out)
}

pub fn cue_spans(conn: &Connection) -> rusqlite::Result<HashMap<i64, crate::cue::Span>> {
    let mut stmt = conn.prepare("SELECT track_id, start_ms, end_ms FROM cue_tracks")?;
    let mut rows = stmt.query([])?;
    let mut out = HashMap::new();
    while let Some(row) = rows.next()? {
        out.insert(
            row.get::<_, i64>(0)?,
            crate::cue::Span {
                start_ms: row.get::<_, i64>(1)? as u32,
                end_ms: row.get::<_, Option<i64>>(2)?.map(|end| end as u32),
            },
        );
    }
    Ok(out)
}

/// SQLite compares TEXT bytewise, so the (source, path) index serves this range; a LIKE wouldn't.
pub(crate) fn path_range(root: &Path) -> (String, String) {
    let mut lo = root.to_string_lossy().into_owned();
    if !lo.ends_with(std::path::MAIN_SEPARATOR) {
        lo.push(std::path::MAIN_SEPARATOR);
    }
    let mut hi = lo.clone();
    hi.pop();
    hi.push((std::path::MAIN_SEPARATOR as u8 + 1) as char);
    (lo, hi)
}

pub fn remove_under(conn: &Connection, root: &Path) -> rusqlite::Result<usize> {
    let (lo, hi) = path_range(root);
    let removed = conn.execute(
        "DELETE FROM tracks WHERE source = 'local' AND path >= ?1 AND path < ?2",
        rusqlite::params![lo, hi],
    )?;
    if removed > 0 {
        sweep_cue_orphans(conn)?;
    }
    Ok(removed)
}

pub fn remove_subtree(conn: &Connection, path: &Path) -> rusqlite::Result<usize> {
    let exact = path.to_string_lossy();
    let (lo, hi) = path_range(path);
    let removed = conn.execute(
        "DELETE FROM tracks
         WHERE source = 'local' AND (path = ?1 OR (path >= ?2 AND path < ?3))",
        rusqlite::params![exact, lo, hi],
    )?;
    if removed > 0 {
        sweep_cue_orphans(conn)?;
    }
    Ok(removed)
}

pub fn rename_within(conn: &mut Connection, from: &Path, to: &Path) -> rusqlite::Result<usize> {
    let from_exact = from.to_string_lossy().into_owned();
    let to_exact = to.to_string_lossy().into_owned();
    let (lo, hi) = path_range(from);

    let moving: Vec<(i64, String)> = {
        let mut stmt = conn.prepare(
            "SELECT id, path FROM tracks
             WHERE source = 'local' AND (path = ?1 OR (path >= ?2 AND path < ?3))",
        )?;
        let rows = stmt.query_map(rusqlite::params![from_exact, lo, hi], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })?;
        rows.filter_map(Result::ok).collect()
    };
    if moving.is_empty() {
        return Ok(0);
    }
    let tx = write_transaction(conn)?;
    {
        let mut upd = tx.prepare_cached("UPDATE tracks SET path = ?2 WHERE id = ?1")?;
        for (id, old) in &moving {
            let rest = &old[from_exact.len()..];
            let new = format!("{to_exact}{rest}");
            upd.execute(rusqlite::params![id, new])?;
        }
    }
    tx.commit()?;
    Ok(moving.len())
}

pub fn prune_missing(
    conn: &mut Connection,
    root: &Path,
    present: &[PathBuf],
) -> rusqlite::Result<usize> {
    let (lo, hi) = path_range(root);

    let gone: Vec<String> = {
        let mut stmt = conn.prepare(
            "SELECT DISTINCT path FROM tracks
             WHERE source = 'local' AND path >= ?1 AND path < ?2",
        )?;
        let rows = stmt.query_map(rusqlite::params![lo, hi], |r| r.get::<_, String>(0))?;
        rows.filter_map(Result::ok)
            .filter(|path| !walked(present, path))
            .collect()
    };
    if gone.is_empty() {
        return Ok(0);
    }
    let mut removed = 0;
    let tx = write_transaction(conn)?;
    {
        let mut del =
            tx.prepare_cached("DELETE FROM tracks WHERE source = 'local' AND path = ?1")?;
        for path in &gone {
            removed += del.execute([path])?;
        }
    }
    tx.commit()?;
    sweep_cue_orphans(conn)?;
    Ok(removed)
}

fn walked(present: &[PathBuf], path: &str) -> bool {
    present
        .binary_search_by(|walked| walked.to_string_lossy().as_ref().cmp(path))
        .is_ok()
}

pub fn local_files(conn: &Connection) -> rusqlite::Result<HashMap<String, (i64, u64)>> {
    let mut stmt = conn.prepare("SELECT path, mtime, size FROM tracks WHERE source = 'local'")?;
    let mut rows = stmt.query([])?;
    let mut out = HashMap::new();
    while let Some(row) = rows.next()? {
        out.insert(row.get(0)?, (row.get(1)?, row.get::<_, i64>(2)? as u64));
    }
    Ok(out)
}

/// The length in bytes of each local track's file. The tracks of one CUE sheet each have the
/// whole file's.
pub fn file_sizes(conn: &Connection) -> rusqlite::Result<HashMap<i64, u64>> {
    conn.prepare("SELECT id, size FROM tracks WHERE source = 'local'")?
        .query_map([], |row| Ok((row.get(0)?, row.get::<_, i64>(1)? as u64)))?
        .collect()
}

/// Local files stored without a length, which is how one whose tags didn't read is kept.
pub fn unread_files(conn: &Connection) -> rusqlite::Result<HashSet<String>> {
    conn.prepare("SELECT path FROM tracks WHERE source = 'local' AND sub = 0 AND duration_ms = 0")?
        .query_map([], |row| row.get(0))?
        .collect()
}

pub fn common_root(conn: &Connection) -> rusqlite::Result<Option<PathBuf>> {
    let mut stmt = conn.prepare("SELECT path FROM tracks WHERE source = 'local'")?;
    let mut rows = stmt.query([])?;
    let mut root: Option<PathBuf> = None;
    while let Some(row) = rows.next()? {
        let path: String = row.get(0)?;
        let Some(dir) = Path::new(&path).parent() else {
            continue;
        };
        root = Some(match root {
            None => dir.to_path_buf(),
            Some(root) => root
                .components()
                .zip(dir.components())
                .take_while(|(a, b)| a == b)
                .map(|(a, _)| a)
                .collect(),
        });
    }
    Ok(root.filter(|root| root.parent().is_some()))
}

pub fn apply_changes(
    conn: &Connection,
    id: i64,
    changes: &[crate::writer::Change],
) -> rusqlite::Result<()> {
    use crate::writer::Field;

    fn leading(value: &str) -> i64 {
        let digits: String = value.chars().take_while(|c| c.is_ascii_digit()).collect();

        digits.parse().unwrap_or(0).min(i64::from(u16::MAX))
    }
    for change in changes {
        let value = change.value.as_deref().unwrap_or("");

        let value = if change.field == Field::Comment {
            value.trim()
        } else {
            value
        };

        // Stored the way the scanner joins the values a save writes.
        let names = crate::writer::list_values(&change.field, value)
            .map(|names| crate::text_tags::join(names.into_iter()));
        let value = names.as_deref().unwrap_or(value);

        if change.field == Field::Composer {
            conn.execute(
                "UPDATE tracks SET composer = ?2 WHERE id = ?1",
                rusqlite::params![id, value.trim()],
            )?;
            continue;
        }

        if let Field::Text(tag) = change.field {
            conn.execute(
                &format!("UPDATE tracks SET {} = ?2 WHERE id = ?1", tag.column()),
                rusqlite::params![id, crate::text_tags::join(std::iter::once(value))],
            )?;
            continue;
        }

        if change.field == Field::Rating {
            let rating = crate::rating::parse_display(value).unwrap_or(0);
            conn.execute(
                "UPDATE tracks SET rating = ?2 WHERE id = ?1",
                rusqlite::params![id, rating],
            )?;
            continue;
        }
        let (column, number) = match &change.field {
            Field::Title => ("title", false),
            Field::Artist => ("artist", false),
            Field::Album => ("album", false),
            Field::AlbumArtist => ("album_artist", false),
            Field::Genre => ("genre", false),
            Field::Comment => ("comment", false),
            Field::TitleSort => ("title_sort", false),
            Field::ArtistSort => ("artist_sort", false),
            Field::AlbumArtistSort => ("album_artist_sort", false),
            Field::AlbumSort => ("album_sort", false),
            Field::Year => ("year", true),
            Field::OriginalDate => ("original_year", true),
            Field::TrackNo => ("track_no", true),
            Field::DiscNo => ("disc_no", true),
            _ => continue,
        };
        if change.field == Field::OriginalDate {
            let date = crate::year::parse_date(value);
            conn.execute(
                "UPDATE tracks SET original_year = ?2, original_month = ?3, original_day = ?4 \
                 WHERE id = ?1",
                rusqlite::params![id, date.year, date.month, date.day],
            )?;
        } else if change.field == Field::Year {
            let date = crate::year::parse_date(value);
            conn.execute(
                "UPDATE tracks SET year = ?2, month = ?3, day = ?4 WHERE id = ?1",
                rusqlite::params![id, date.year, date.month, date.day],
            )?;
        } else if number {
            conn.execute(
                &format!("UPDATE tracks SET {column} = ?2 WHERE id = ?1"),
                rusqlite::params![id, leading(value)],
            )?;
        } else if column == "album_artist" && value.is_empty() {
            conn.execute(
                "UPDATE tracks SET album_artist = artist, album_artist_sort = artist_sort, \
                 album_artist_settled = 0 WHERE id = ?1",
                rusqlite::params![id],
            )?;
        } else if column == "album_artist" {
            conn.execute(
                "UPDATE tracks SET album_artist = ?2, album_artist_settled = 0 WHERE id = ?1",
                rusqlite::params![id, value],
            )?;
        } else {
            conn.execute(
                &format!("UPDATE tracks SET {column} = ?2 WHERE id = ?1"),
                rusqlite::params![id, value],
            )?;
        }
    }
    Ok(())
}

pub fn set_rating(conn: &Connection, id: i64, rating: u8) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE tracks SET rating = ?2 WHERE id = ?1",
        rusqlite::params![id, rating],
    )?;
    Ok(())
}

pub fn paths_for(conn: &Connection, ids: &[i64]) -> rusqlite::Result<Vec<String>> {
    let mut stmt = conn.prepare_cached("SELECT path FROM tracks WHERE id = ?1")?;
    let mut out = Vec::with_capacity(ids.len());
    for &id in ids {
        if let Ok(path) = stmt.query_row([id], |r| r.get::<_, String>(0)) {
            out.push(path);
        }
    }
    Ok(out)
}

/// A local track's file with the mtime and size the library last read it at. None for a track
/// from a server or a plugin.
pub fn local_file(conn: &Connection, id: i64) -> rusqlite::Result<Option<(String, i64, i64)>> {
    conn.prepare_cached("SELECT path, mtime, size FROM tracks WHERE id = ?1 AND source = 'local'")?
        .query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .optional()
}

/// One statement over the whole set: a query per id took 22 ms on 5,000. The ids go in as one
/// JSON array, so no count runs into SQLite's bound-parameter limit. Ids with no row are left out.
pub fn paths_by_id(conn: &Connection, ids: &[i64]) -> rusqlite::Result<HashMap<i64, String>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }

    let picked = format!(
        "[{}]",
        ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
    );
    let mut stmt = conn.prepare_cached(
        "SELECT t.id, t.path FROM json_each(?1) AS picked JOIN tracks t ON t.id = picked.value",
    )?;
    let rows = stmt.query_map([picked], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
    })?;
    rows.collect()
}

/// Request headers are per-session credentials and never stored; the live source fills them in.
pub fn locators_for(
    conn: &Connection,
    ids: &[i64],
) -> rusqlite::Result<Vec<crate::locator::Locator>> {
    let mut stmt = conn.prepare_cached(
        "SELECT source, path, remote_url, remote_live, duration_ms FROM tracks WHERE id = ?1",
    )?;

    let mut out = Vec::with_capacity(ids.len());
    for &id in ids {
        let row = stmt.query_row([id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, i64>(4)?,
            ))
        });

        if let Ok((source, path, url, live, duration_ms)) = row {
            if source == crate::unknown::SOURCE {
                continue;
            }

            out.push(if source == crate::cue::LOCAL {
                crate::locator::Locator::Local(PathBuf::from(path))
            } else if source.starts_with(crate::cue::PLUGIN_PREFIX) {
                crate::locator::Locator::Plugin(crate::locator::PluginStream {
                    source,
                    key: path,
                    live: live != 0,
                    duration_ms: u32::try_from(duration_ms).ok().filter(|ms| *ms > 0),
                })
            } else {
                crate::locator::Locator::Remote(crate::locator::Remote {
                    url,
                    headers: Vec::new(),
                    hint: String::new(),
                    live: live != 0,
                })
            });
        }
    }

    Ok(out)
}

pub fn upsert_source_rows(
    conn: &mut Connection,
    source: &str,
    rows: &[TrackRow],
) -> rusqlite::Result<()> {
    let tx = write_transaction(conn)?;
    upsert_source_rows_in(&tx, source, rows)?;
    tx.commit()
}

/// An empty sort name, sample rate or bit depth keeps the row's, like a 0 rating: a plugin
/// that leaves one out keeps what an earlier listing gave. A kept value holds only while what
/// it describes is unchanged: a sort name its name, a sample rate and bit depth the codec, and
/// a month and day the year.
pub(crate) fn upsert_source_rows_in(
    conn: &Connection,
    source: &str,
    rows: &[TrackRow],
) -> rusqlite::Result<()> {
    let now = crate::intake::unix_now();
    let intake = crate::intake::of_no_file(now);

    {
        let mut stmt = conn.prepare_cached(
            "INSERT INTO tracks
             (source, path, sub, title, artist, album_artist, album, genre, year,
              disc_no, track_no, duration_ms, codec, bitrate, sample_rate, bit_depth,
              rating, added, size, mtime, remote_url, remote_live,
              title_sort, artist_sort, album_artist_sort, album_sort, intake)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                     ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27)
             ON CONFLICT (source, path, sub) DO UPDATE SET
                title = excluded.title, artist = excluded.artist,
                album_artist = excluded.album_artist,
                album = excluded.album, genre = excluded.genre,
                title_sort = CASE WHEN excluded.title_sort <> '' THEN excluded.title_sort
                    WHEN excluded.title = title THEN title_sort ELSE '' END,
                artist_sort = CASE WHEN excluded.artist_sort <> '' THEN excluded.artist_sort
                    WHEN excluded.artist = artist THEN artist_sort ELSE '' END,
                album_artist_sort = CASE
                    WHEN excluded.album_artist_sort <> '' THEN excluded.album_artist_sort
                    WHEN excluded.album_artist = album_artist THEN album_artist_sort
                    ELSE '' END,
                album_sort = CASE WHEN excluded.album_sort <> '' THEN excluded.album_sort
                    WHEN excluded.album = album THEN album_sort ELSE '' END,
                month = CASE WHEN excluded.year = year THEN month ELSE 0 END,
                day = CASE WHEN excluded.year = year THEN day ELSE 0 END,
                year = excluded.year, disc_no = excluded.disc_no,
                track_no = excluded.track_no,
                duration_ms = excluded.duration_ms, codec = excluded.codec,
                bitrate = excluded.bitrate,
                sample_rate = CASE WHEN excluded.sample_rate <> 0 THEN excluded.sample_rate
                    WHEN excluded.codec = codec THEN sample_rate ELSE 0 END,
                bit_depth = CASE WHEN excluded.bit_depth <> 0 THEN excluded.bit_depth
                    WHEN excluded.codec = codec THEN bit_depth ELSE 0 END,
                rating = CASE excluded.rating WHEN 0 THEN rating ELSE excluded.rating END,
                size = excluded.size, mtime = excluded.mtime,
                remote_url = excluded.remote_url,
                remote_live = excluded.remote_live",
        )?;

        for r in rows {
            stmt.execute(rusqlite::params![
                source,
                r.path,
                r.sub,
                r.title,
                r.artist,
                r.album_artist,
                r.album,
                r.genre,
                r.year,
                r.disc_no,
                r.track_no,
                r.duration_ms,
                r.codec,
                r.bitrate_kbps,
                r.sample_rate_hz,
                r.bit_depth,
                r.rating,
                now,
                r.size as i64,
                r.mtime,
                r.remote_url,
                r.remote_live as i64,
                r.title_sort,
                r.artist_sort,
                r.album_artist_sort,
                r.album_sort,
                intake,
            ])?;
        }
    }

    Ok(())
}

/// Scoped to `source`, so no sync can reach a local row or another server's.
pub fn prune_source(
    conn: &mut Connection,
    source: &str,
    keep: &std::collections::HashSet<String>,
) -> rusqlite::Result<usize> {
    let tx = write_transaction(conn)?;
    let mut gone = 0;
    {
        let mut have = tx.prepare("SELECT path FROM tracks WHERE source = ?1")?;
        let paths: Vec<String> = have
            .query_map([source], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<_>>()?;

        let mut drop = tx.prepare_cached("DELETE FROM tracks WHERE source = ?1 AND path = ?2")?;
        for path in paths {
            if !keep.contains(&path) {
                gone += drop.execute(rusqlite::params![source, path])?;
            }
        }
    }

    tx.commit()?;
    Ok(gone)
}

pub fn sources(conn: &Connection) -> rusqlite::Result<Vec<(String, usize)>> {
    let mut stmt =
        conn.prepare("SELECT source, COUNT(*) FROM tracks GROUP BY source ORDER BY source")?;

    let rows = stmt.query_map([], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as usize))
    })?;

    rows.collect()
}

pub fn name_index(conn: &Connection) -> rusqlite::Result<Vec<(i64, String, String)>> {
    let mut stmt = conn.prepare(
        "SELECT id, artist, title FROM tracks
          WHERE source = 'local' AND artist <> '' AND title <> ''
         UNION ALL
         SELECT id, album_artist, title FROM tracks
          WHERE source = 'local' AND album_artist <> '' AND album_artist <> artist
            AND title <> ''",
    )?;
    let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
    rows.collect()
}

pub fn names_for(conn: &Connection, ids: &[i64]) -> rusqlite::Result<Vec<(String, String)>> {
    let mut stmt = conn.prepare_cached("SELECT artist, title FROM tracks WHERE id = ?1")?;
    let mut out = Vec::with_capacity(ids.len());
    for &id in ids {
        let row = stmt.query_row([id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        });

        if let Ok((artist, title)) = row
            && !artist.is_empty()
            && !title.is_empty()
        {
            out.push((artist, title));
        }
    }
    Ok(out)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct QueueMeta {
    pub id: Option<i64>,
    pub group: Option<u64>,
    pub medley: Option<crate::medley::Medley>,
    pub replay_gain: crate::replaygain::ReplayGain,
    pub span: Option<crate::cue::Span>,
}

/// Off a row with the grouping at `at`, then the disc and the track number, and the id at 6.
fn medley_at(
    row: &rusqlite::Row,
    album: (&str, &str),
    at: usize,
) -> rusqlite::Result<Option<crate::medley::Medley>> {
    let grouping: String = row.get(at)?;
    let number = (row.get(at + 1)?, row.get(at + 2)?);

    Ok(crate::medley::Medley::of(
        album,
        &grouping,
        number,
        row.get(6)?,
    ))
}

pub fn queue_meta_for_path(conn: &Connection, path: &str) -> rusqlite::Result<QueueMeta> {
    let mut stmt = conn.prepare_cached(
        "SELECT album_artist, album, rg_track_gain, rg_track_peak, rg_album_gain, rg_album_peak, id,
                grouping, disc_no, track_no
         FROM tracks WHERE source = 'local' AND path = ?1 AND sub = 0",
    )?;
    let mut rows = stmt.query([path])?;
    match rows.next()? {
        Some(row) => {
            let album_artist: String = row.get(0)?;
            let album: String = row.get(1)?;
            Ok(QueueMeta {
                id: row.get(6)?,
                group: crate::hash::album_group(&album_artist, &album),
                medley: medley_at(row, (&album_artist, &album), 7)?,
                replay_gain: crate::replaygain::ReplayGain {
                    track_db: row.get(2)?,
                    track_peak: row.get(3)?,
                    album_db: row.get(4)?,
                    album_peak: row.get(5)?,
                },
                span: None,
            })
        }
        None => Ok(QueueMeta::default()),
    }
}

pub fn queue_meta_for_key(
    conn: &Connection,
    source: &str,
    path: &str,
    sub: u16,
) -> rusqlite::Result<QueueMeta> {
    let mut stmt = conn.prepare_cached(
        "SELECT t.album_artist, t.album, t.rg_track_gain, t.rg_track_peak,
                t.rg_album_gain, t.rg_album_peak, t.id, c.start_ms, c.end_ms,
                t.grouping, t.disc_no, t.track_no
         FROM tracks t LEFT JOIN cue_tracks c ON c.track_id = t.id
         WHERE t.source = ?1 AND t.path = ?2 AND t.sub = ?3",
    )?;
    let mut rows = stmt.query(rusqlite::params![source, path, sub])?;
    match rows.next()? {
        Some(row) => {
            let album_artist: String = row.get(0)?;
            let album: String = row.get(1)?;
            let start_ms: Option<i64> = row.get(7)?;
            Ok(QueueMeta {
                id: row.get(6)?,
                group: crate::hash::album_group(&album_artist, &album),
                medley: medley_at(row, (&album_artist, &album), 9)?,
                replay_gain: crate::replaygain::ReplayGain {
                    track_db: row.get(2)?,
                    track_peak: row.get(3)?,
                    album_db: row.get(4)?,
                    album_peak: row.get(5)?,
                },
                span: start_ms.map(|start_ms| crate::cue::Span {
                    start_ms: start_ms as u32,
                    end_ms: row
                        .get::<_, Option<i64>>(8)
                        .ok()
                        .flatten()
                        .map(|e| e as u32),
                }),
            })
        }
        None => Ok(QueueMeta::default()),
    }
}

/// What a track's row holds of the tags the library keeps but never shows as columns.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StoredTags {
    /// Only the tags with a value, in `TextTag::STORED`'s order.
    pub texts: Vec<(crate::text_tags::TextTag, String)>,
    /// 0 where the file names none.
    pub movement_no: u16,
    /// None where the file carries no flag.
    pub compilation: Option<bool>,
}

impl StoredTags {
    pub fn is_empty(&self) -> bool {
        self.texts.is_empty() && self.movement_no == 0 && self.compilation.is_none()
    }
}

/// One query for one track's stored tags. None when no row has the id.
pub fn stored_tags(conn: &Connection, id: i64) -> rusqlite::Result<Option<StoredTags>> {
    use crate::text_tags::TextTag;

    static SQL: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let sql = SQL.get_or_init(|| {
        let texts: Vec<&str> = TextTag::STORED.iter().map(|tag| tag.column()).collect();
        format!(
            "SELECT movement_no, compilation, {} FROM tracks WHERE id = ?1",
            texts.join(", ")
        )
    });

    let mut stmt = conn.prepare_cached(sql)?;
    let mut rows = stmt.query([id])?;
    let Some(row) = rows.next()? else {
        return Ok(None);
    };

    let mut texts = Vec::new();
    for (at, tag) in TextTag::STORED.into_iter().enumerate() {
        let value: String = row.get(2 + at)?;
        if !value.trim().is_empty() {
            texts.push((tag, value));
        }
    }

    Ok(Some(StoredTags {
        texts,
        movement_no: row.get(0)?,
        compilation: row.get::<_, Option<i64>>(1)?.map(|flag| flag != 0),
    }))
}

pub fn key_for_id(conn: &Connection, id: i64) -> rusqlite::Result<Option<crate::cue::TrackKey>> {
    let mut stmt = conn.prepare_cached("SELECT source, path, sub FROM tracks WHERE id = ?1")?;
    let mut rows = stmt.query([id])?;
    match rows.next()? {
        Some(row) => Ok(Some(crate::cue::TrackKey {
            source: crate::cue::source_id(&row.get::<_, String>(0)?),
            path: std::path::PathBuf::from(row.get::<_, String>(1)?),
            sub: row.get::<_, u16>(2)?,
        })),
        None => Ok(None),
    }
}

/// Each id's key, read as many ids at a time as the connection binds in one statement. Ids with
/// no row are missing from the map, and a repeated id is read once.
pub fn keys_for_ids(
    conn: &Connection,
    ids: &[i64],
) -> rusqlite::Result<HashMap<i64, crate::cue::TrackKey>> {
    use rusqlite::limits::Limit;

    let mut unique = ids.to_vec();
    unique.sort_unstable();
    unique.dedup();

    let chunk = conn.limit(Limit::SQLITE_LIMIT_VARIABLE_NUMBER)?.max(1) as usize;
    let mut keys = HashMap::with_capacity(unique.len());
    for ids in unique.chunks(chunk) {
        let marks = vec!["?"; ids.len()].join(",");
        let mut stmt = conn.prepare(&format!(
            "SELECT id, source, path, sub FROM tracks WHERE id IN ({marks})"
        ))?;
        let mut rows = stmt.query(rusqlite::params_from_iter(ids))?;
        while let Some(row) = rows.next()? {
            let key = crate::cue::TrackKey {
                source: crate::cue::source_id(&row.get::<_, String>(1)?),
                path: PathBuf::from(row.get::<_, String>(2)?),
                sub: row.get::<_, u16>(3)?,
            };
            keys.insert(row.get(0)?, key);
        }
    }
    Ok(keys)
}

pub fn all_ids(conn: &Connection) -> rusqlite::Result<Vec<i64>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id FROM tracks WHERE source = 'local'
         ORDER BY album_artist, album, disc_no, track_no, title",
    )?;
    let rows = stmt.query_map([], |row| row.get(0))?;
    rows.collect()
}

pub fn album_runs(conn: &Connection) -> rusqlite::Result<Vec<Vec<i64>>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, album_artist, album FROM tracks WHERE source = 'local'
         ORDER BY album_artist, album, disc_no, track_no, title",
    )?;
    let mut rows = stmt.query([])?;
    let mut runs: Vec<Vec<i64>> = Vec::new();
    let mut last: Option<(String, String)> = None;

    while let Some(row) = rows.next()? {
        let id: i64 = row.get(0)?;
        let album: (String, String) = (row.get(1)?, row.get(2)?);
        let joins = !album.1.is_empty() && last.as_ref() == Some(&album);

        match (joins, runs.last_mut()) {
            (true, Some(run)) => run.push(id),
            _ => runs.push(vec![id]),
        }
        last = Some(album);
    }

    Ok(runs)
}

pub fn id_for_path(conn: &Connection, source: &str, path: &str) -> rusqlite::Result<Option<i64>> {
    let mut stmt = conn.prepare_cached("SELECT id FROM tracks WHERE source = ?1 AND path = ?2")?;
    let mut rows = stmt.query([source, path])?;
    match rows.next()? {
        Some(row) => Ok(Some(row.get(0)?)),
        None => Ok(None),
    }
}

pub struct TrackMeta {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub track_no: u16,
    pub album_artist: String,
    pub year: u16,
    pub genre: String,
    pub duration_ms: u32,
    pub codec: String,
    pub bitrate_kbps: u16,
    pub sample_rate_hz: u32,
    pub bit_depth: u8,
    pub rating: u8,
}

/// The MusicBrainz artist ids in a track's tags, joined the way its artists are.
pub fn artist_ids(conn: &Connection, id: i64) -> rusqlite::Result<String> {
    conn.prepare_cached("SELECT mb_artist_id FROM tracks WHERE id = ?1")?
        .query_row([id], |row| row.get(0))
}

/// Source-scoped, so a remote row whose id reads like a path can't answer for a file.
pub fn meta_for_path(
    conn: &Connection,
    source: &str,
    path: &str,
) -> rusqlite::Result<Option<TrackMeta>> {
    let mut stmt = conn.prepare_cached(
        "SELECT title, artist, album, track_no,
                album_artist, year, genre, duration_ms, codec, bitrate,
                sample_rate, bit_depth, rating
         FROM tracks
         WHERE source = ?1 AND path = ?2",
    )?;
    let mut rows = stmt.query([source, path])?;
    match rows.next()? {
        Some(row) => Ok(Some(TrackMeta {
            title: row.get(0)?,
            artist: row.get(1)?,
            album: row.get(2)?,
            track_no: row.get::<_, i64>(3)? as u16,
            album_artist: row.get(4)?,
            year: row.get(5)?,
            genre: row.get(6)?,
            duration_ms: row.get(7)?,
            codec: row.get(8)?,
            bitrate_kbps: row.get(9)?,
            sample_rate_hz: row.get(10)?,
            bit_depth: row.get(11)?,
            rating: row.get(12)?,
        })),
        None => Ok(None),
    }
}

pub fn meta_row_for_path(
    conn: &Connection,
    source: &str,
    path: &str,
) -> rusqlite::Result<Option<(i64, TrackMeta)>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, title, artist, album, track_no,
                album_artist, year, genre, duration_ms, codec, bitrate,
                sample_rate, bit_depth, rating
         FROM tracks
         WHERE source = ?1 AND path = ?2",
    )?;
    let mut rows = stmt.query([source, path])?;
    match rows.next()? {
        Some(row) => Ok(Some((
            row.get(0)?,
            TrackMeta {
                title: row.get(1)?,
                artist: row.get(2)?,
                album: row.get(3)?,
                track_no: row.get::<_, i64>(4)? as u16,
                album_artist: row.get(5)?,
                year: row.get(6)?,
                genre: row.get(7)?,
                duration_ms: row.get(8)?,
                codec: row.get(9)?,
                bitrate_kbps: row.get(10)?,
                sample_rate_hz: row.get(11)?,
                bit_depth: row.get(12)?,
                rating: row.get(13)?,
            },
        ))),
        None => Ok(None),
    }
}

pub fn max_rowid(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row("SELECT COALESCE(MAX(id), 0) FROM tracks", [], |r| r.get(0))
}

pub struct ScanRow<'a> {
    pub id: i64,
    pub source: &'a str,
    pub path: &'a str,
    pub title: &'a str,
    pub artist: &'a str,
    pub album_artist: &'a str,
    pub album: &'a str,
    pub title_sort: &'a str,
    pub artist_sort: &'a str,
    pub album_artist_sort: &'a str,
    pub album_sort: &'a str,
    pub genre: &'a str,
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub disc_no: u16,
    pub track_no: u16,
    pub duration_ms: u32,
    pub codec: &'a str,
    pub bitrate_kbps: u16,
    pub sample_rate_hz: u32,
    pub bit_depth: u8,
    pub rating: u8,
    pub added: i64,
    /// Unix seconds, 0 off a local file.
    pub modified: u32,
    /// Unix seconds, 0 for a track with none.
    pub intake: u32,
    pub lyrics: u8,
    pub track_gain_db: Option<f32>,
    pub album_gain_db: Option<f32>,
    pub bpm: Option<f32>,
    pub bpm_source: crate::tempo::Source,
    pub sub: u16,
    pub comment: &'a str,
    pub composer: &'a str,
    pub original_date: crate::year::Date,
    /// In `TextTag::SHOWN`'s order.
    pub texts: [&'a str; crate::text_tags::SHOWN],
}

pub fn scan_range(
    conn: &Connection,
    lo: i64,
    hi: i64,
    mut sink: impl FnMut(ScanRow<'_>),
) -> rusqlite::Result<()> {
    static SQL: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let sql = SQL.get_or_init(|| {
        let texts = crate::text_tags::TextTag::SHOWN.map(crate::text_tags::TextTag::column);

        format!(
            "SELECT id, source, path, title, artist, album_artist, album,
                    title_sort, artist_sort, album_artist_sort, album_sort,
                    genre, year, disc_no, track_no,
                    duration_ms, codec, bitrate, sample_rate, bit_depth, rating, added,
                    rg_track_gain, rg_album_gain, bpm, bpm_source, sub, comment, month, day,
                    composer, original_year, original_month, original_day,
                    CASE source WHEN 'local' THEN abs(mtime) ELSE 0 END, {}, intake, {}
             FROM tracks WHERE id > ?1 AND id <= ?2 AND source <> 'unknown' ORDER BY id",
            crate::lyrics::held::SHOWN,
            texts.join(", ")
        )
    });
    let mut stmt = conn.prepare_cached(sql)?;
    let mut rows = stmt.query(rusqlite::params![lo, hi])?;
    while let Some(row) = rows.next()? {
        sink(ScanRow {
            id: row.get(0)?,
            source: row.get_ref(1)?.as_str().unwrap_or(""),
            path: row.get_ref(2)?.as_str().unwrap_or(""),
            title: row.get_ref(3)?.as_str().unwrap_or(""),
            artist: row.get_ref(4)?.as_str().unwrap_or(""),
            album_artist: row.get_ref(5)?.as_str().unwrap_or(""),
            album: row.get_ref(6)?.as_str().unwrap_or(""),
            title_sort: row.get_ref(7)?.as_str().unwrap_or(""),
            artist_sort: row.get_ref(8)?.as_str().unwrap_or(""),
            album_artist_sort: row.get_ref(9)?.as_str().unwrap_or(""),
            album_sort: row.get_ref(10)?.as_str().unwrap_or(""),
            genre: row.get_ref(11)?.as_str().unwrap_or(""),
            year: row.get::<_, i64>(12)? as u16,
            disc_no: row.get::<_, i64>(13)? as u16,
            track_no: row.get::<_, i64>(14)? as u16,
            duration_ms: row.get::<_, i64>(15)? as u32,
            codec: row.get_ref(16)?.as_str().unwrap_or(""),
            bitrate_kbps: row.get::<_, i64>(17)? as u16,
            sample_rate_hz: row.get::<_, i64>(18)? as u32,
            bit_depth: row.get::<_, i64>(19)? as u8,
            rating: row.get::<_, i64>(20)? as u8,
            added: row.get::<_, i64>(21)?,
            modified: row.get::<_, i64>(34)?.clamp(0, u32::MAX.into()) as u32,
            lyrics: row.get(35)?,
            intake: row.get::<_, i64>(36)?.clamp(0, u32::MAX.into()) as u32,
            track_gain_db: row.get(22)?,
            album_gain_db: row.get(23)?,
            bpm: row.get(24)?,
            bpm_source: crate::tempo::Source::from_code(row.get(25)?),
            sub: row.get::<_, i64>(26)? as u16,
            comment: row.get_ref(27)?.as_str().unwrap_or(""),
            month: row.get::<_, i64>(28)? as u8,
            day: row.get::<_, i64>(29)? as u8,
            composer: row.get_ref(30)?.as_str().unwrap_or(""),
            original_date: crate::year::Date {
                year: row.get::<_, i64>(31)? as u16,
                month: row.get::<_, i64>(32)? as u8,
                day: row.get::<_, i64>(33)? as u8,
            },
            texts: std::array::from_fn(|at| {
                row.get_ref(37 + at)
                    .ok()
                    .and_then(|value| value.as_str().ok())
                    .unwrap_or("")
            }),
        });
    }
    Ok(())
}

pub fn rows_for_ids(
    conn: &Connection,
    ids: &[i64],
    mut sink: impl FnMut(ScanRow<'_>),
) -> rusqlite::Result<()> {
    for &id in ids {
        scan_range(conn, id - 1, id, &mut sink)?;
    }
    Ok(())
}

pub fn ids_for_paths(conn: &Connection, paths: &[PathBuf]) -> rusqlite::Result<Vec<i64>> {
    let mut out = Vec::new();
    let mut by_path =
        conn.prepare_cached("SELECT id FROM tracks WHERE source = 'local' AND path = ?1")?;
    let mut by_sheet =
        conn.prepare_cached("SELECT track_id FROM cue_tracks WHERE cue_path = ?1")?;
    for path in paths {
        let path = path.to_string_lossy();
        for id in by_path.query_map([path.as_ref()], |r| r.get::<_, i64>(0))? {
            out.push(id?);
        }
        for id in by_sheet.query_map([path.as_ref()], |r| r.get::<_, i64>(0))? {
            out.push(id?);
        }
    }
    Ok(out)
}

pub fn ids_under(conn: &Connection, path: &Path) -> rusqlite::Result<Vec<i64>> {
    let exact = path.to_string_lossy();
    let (lo, hi) = path_range(path);
    let mut stmt = conn.prepare_cached(
        "SELECT id FROM tracks
         WHERE source = 'local' AND (path = ?1 OR (path >= ?2 AND path < ?3))",
    )?;
    let rows = stmt.query_map(rusqlite::params![exact, lo, hi], |r| r.get::<_, i64>(0))?;
    rows.collect()
}

pub fn plays_for_ids(
    conn: &Connection,
    ids: &[i64],
) -> rusqlite::Result<HashMap<i64, crate::listens::Played>> {
    let mut stmt = conn.prepare_cached(
        "SELECT COUNT(*), MAX(played_at) FROM listens
          WHERE track_id = ?1
             OR track_id IN (
                SELECT m.track_id FROM track_links l
                  JOIN track_links m ON m.group_id = l.group_id
                 WHERE l.track_id = ?1 AND l.group_id <> 0)",
    )?;
    let mut out = HashMap::new();
    for &id in ids {
        let (n, last): (i64, Option<i64>) = stmt.query_row([id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        let own = (n > 0).then(|| crate::listens::Played {
            count: n as u32,
            last: crate::listens::stamp(last.unwrap_or(0)),
        });

        if let Some(played) = crate::source_plays::over(conn, id, own)? {
            out.insert(id, played);
        }
    }
    Ok(out)
}

pub fn cue_spans_for_ids(
    conn: &Connection,
    ids: &[i64],
) -> rusqlite::Result<HashMap<i64, crate::cue::Span>> {
    let mut stmt =
        conn.prepare_cached("SELECT start_ms, end_ms FROM cue_tracks WHERE track_id = ?1")?;
    let mut out = HashMap::new();
    for &id in ids {
        let mut rows = stmt.query_map([id], |r| {
            Ok(crate::cue::Span {
                start_ms: r.get::<_, i64>(0)? as u32,
                end_ms: r.get::<_, Option<i64>>(1)?.map(|end| end as u32),
            })
        })?;
        if let Some(span) = rows.next().transpose()? {
            out.insert(id, span);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
