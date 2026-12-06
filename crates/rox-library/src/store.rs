use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rusqlite::Connection;

use crate::TrackRow;

pub fn open(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open(path)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    Ok(conn)
}

/// How long a statement waits on another program's lock. rusqlite's own default.
pub const BUSY_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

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

const MIGRATIONS: &[crate::migrate::Migration] = &[
    crate::migrate::Migration {
        name: "baseline",
        up: baseline,
        rescan: true,
    },
    crate::migrate::Migration {
        name: "snapshot-paths",
        up: |conn| {
            crate::playlists::add_path_snapshot(conn)?;
            crate::listens::add_path_snapshot(conn)
        },
        rescan: false,
    },
    crate::migrate::Migration {
        name: "genre-meta",
        up: crate::genre_meta::init_schema,
        rescan: false,
    },
    crate::migrate::Migration {
        name: "stream-format",
        up: |conn| {
            conn.execute_batch(
                "ALTER TABLE tracks ADD COLUMN sample_rate INTEGER NOT NULL DEFAULT 0;
                 ALTER TABLE tracks ADD COLUMN bit_depth INTEGER NOT NULL DEFAULT 0;",
            )
        },
        rescan: true,
    },
    // Nullable: 0 dB is a real measurement, and a default would level every untagged track.
    crate::migrate::Migration {
        name: "replaygain",
        up: |conn| {
            conn.execute_batch(
                "ALTER TABLE tracks ADD COLUMN rg_track_gain REAL;
                 ALTER TABLE tracks ADD COLUMN rg_track_peak REAL;
                 ALTER TABLE tracks ADD COLUMN rg_album_gain REAL;
                 ALTER TABLE tracks ADD COLUMN rg_album_peak REAL;",
            )
        },
        rescan: true,
    },
    crate::migrate::Migration {
        name: "replaygain-source",
        up: |conn| conn.execute_batch("ALTER TABLE tracks ADD COLUMN rg_source INTEGER;"),
        rescan: false,
    },
    crate::migrate::Migration {
        name: "acoustic-embeddings",
        up: crate::embeddings::init_schema,
        rescan: false,
    },
    crate::migrate::Migration {
        name: "track-subsong",
        up: |conn| {
            conn.execute_batch(
                "CREATE TABLE tracks_new (
                    id            INTEGER PRIMARY KEY,
                    source        TEXT NOT NULL DEFAULT 'local',
                    path          TEXT NOT NULL,
                    sub           INTEGER NOT NULL DEFAULT 0,
                    title         TEXT NOT NULL,
                    artist        TEXT NOT NULL,
                    album_artist  TEXT NOT NULL DEFAULT '',
                    album         TEXT NOT NULL,
                    genre         TEXT NOT NULL,
                    year          INTEGER NOT NULL,
                    disc_no       INTEGER NOT NULL DEFAULT 0,
                    track_no      INTEGER NOT NULL,
                    duration_ms   INTEGER NOT NULL,
                    codec         TEXT NOT NULL DEFAULT '',
                    bitrate       INTEGER NOT NULL DEFAULT 0,
                    sample_rate   INTEGER NOT NULL DEFAULT 0,
                    bit_depth     INTEGER NOT NULL DEFAULT 0,
                    rating        INTEGER NOT NULL DEFAULT 0,
                    added         INTEGER NOT NULL DEFAULT 0,
                    size          INTEGER NOT NULL,
                    mtime         INTEGER NOT NULL,
                    rg_track_gain REAL,
                    rg_track_peak REAL,
                    rg_album_gain REAL,
                    rg_album_peak REAL,
                    rg_source     INTEGER,
                    UNIQUE (source, path, sub)
                );
                 INSERT INTO tracks_new
                    (id, source, path, sub, title, artist, album_artist, album, genre, year,
                     disc_no, track_no, duration_ms, codec, bitrate, sample_rate, bit_depth,
                     rating, added, size, mtime,
                     rg_track_gain, rg_track_peak, rg_album_gain, rg_album_peak, rg_source)
                    SELECT id, source, path, 0, title, artist, album_artist, album, genre, year,
                     disc_no, track_no, duration_ms, codec, bitrate, sample_rate, bit_depth,
                     rating, added, size, mtime,
                     rg_track_gain, rg_track_peak, rg_album_gain, rg_album_peak, rg_source
                    FROM tracks;
                 DROP TABLE tracks;
                 ALTER TABLE tracks_new RENAME TO tracks;",
            )
        },
        rescan: false,
    },
    crate::migrate::Migration {
        name: "cue-tracks",
        up: |conn| {
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS cue_tracks (
                    track_id INTEGER PRIMARY KEY REFERENCES tracks(id) ON DELETE CASCADE,
                    cue_path TEXT NOT NULL,
                    start_ms INTEGER NOT NULL,
                    end_ms   INTEGER
                );",
            )
        },
        rescan: false,
    },
    crate::migrate::Migration {
        name: "smart-playlists",
        up: crate::playlists::add_smart_columns,
        rescan: false,
    },
    crate::migrate::Migration {
        name: "tempo",
        up: |conn| {
            conn.execute_batch(
                "ALTER TABLE tracks ADD COLUMN bpm REAL;
                 ALTER TABLE tracks ADD COLUMN bpm_source INTEGER;",
            )
        },
        rescan: true,
    },
    crate::migrate::Migration {
        name: "sort-names",
        up: |conn| {
            conn.execute_batch(
                "ALTER TABLE tracks ADD COLUMN title_sort TEXT NOT NULL DEFAULT '';
                 ALTER TABLE tracks ADD COLUMN artist_sort TEXT NOT NULL DEFAULT '';
                 ALTER TABLE tracks ADD COLUMN album_artist_sort TEXT NOT NULL DEFAULT '';
                 ALTER TABLE tracks ADD COLUMN album_sort TEXT NOT NULL DEFAULT '';",
            )
        },
        rescan: true,
    },
    crate::migrate::Migration {
        name: "idx-tracks-tags",
        up: |conn| {
            conn.execute_batch(
                "CREATE INDEX IF NOT EXISTS idx_tracks_tags ON tracks (title, artist, album);",
            )
        },
        rescan: false,
    },
    crate::migrate::Migration {
        name: "idx-tracks-rg-source",
        up: |conn| {
            conn.execute_batch(
                "CREATE INDEX IF NOT EXISTS idx_tracks_rg_source ON tracks (rg_source);",
            )
        },
        rescan: false,
    },
    crate::migrate::Migration {
        name: "artist-meta",
        up: crate::artist_meta::init_schema,
        rescan: false,
    },
    crate::migrate::Migration {
        name: "album-meta",
        up: crate::album_meta::init_schema,
        rescan: false,
    },
    crate::migrate::Migration {
        name: "track-meta",
        up: crate::track_meta::init_schema,
        rescan: false,
    },
    crate::migrate::Migration {
        name: "bookmarks",
        up: crate::bookmarks::init_schema,
        rescan: false,
    },
    // Headers stay out of the database: they're per-session credentials the live source rebuilds.
    crate::migrate::Migration {
        name: "remote-rows",
        up: |conn| {
            conn.execute_batch(
                "ALTER TABLE tracks ADD COLUMN remote_url TEXT NOT NULL DEFAULT '';
                 ALTER TABLE tracks ADD COLUMN remote_live INTEGER NOT NULL DEFAULT 0;",
            )
        },
        rescan: false,
    },
    crate::migrate::Migration {
        name: "listen-origin",
        up: crate::listens::add_origin,
        rescan: false,
    },
    crate::migrate::Migration {
        name: "plugin-membership",
        up: |conn| {
            crate::members::init_schema(conn)?;
            crate::playlists::add_source_snapshot(conn)
        },
        rescan: false,
    },
    crate::migrate::Migration {
        name: "listen-source",
        up: crate::listens::add_source_snapshot,
        rescan: false,
    },
    crate::migrate::Migration {
        name: "plugin-saved",
        up: crate::members::add_saved,
        rescan: false,
    },
    crate::migrate::Migration {
        name: "plugin-go-to",
        up: crate::members::add_go_to,
        rescan: false,
    },
    crate::migrate::Migration {
        name: "plugin-album-artist",
        up: crate::members::backfill_album_artist,
        rescan: false,
    },
    crate::migrate::Migration {
        name: "comment",
        up: |conn| {
            conn.execute_batch("ALTER TABLE tracks ADD COLUMN comment TEXT NOT NULL DEFAULT '';")
        },
        rescan: true,
    },
    crate::migrate::Migration {
        name: "track-date",
        up: |conn| {
            conn.execute_batch(
                "ALTER TABLE tracks ADD COLUMN month INTEGER NOT NULL DEFAULT 0;
                 ALTER TABLE tracks ADD COLUMN day INTEGER NOT NULL DEFAULT 0;",
            )
        },
        rescan: true,
    },
    // Superseded by the rung below. It stays so the ladder's positions hold.
    crate::migrate::Migration {
        name: "folder-compilations",
        up: |_| Ok(()),
        rescan: false,
    },
    crate::migrate::Migration {
        name: "folder-compilations-marked",
        up: |conn| {
            conn.execute_batch(
                "ALTER TABLE tracks ADD COLUMN album_artist_settled INTEGER NOT NULL DEFAULT 0;",
            )?;
            conn.execute(
                "UPDATE tracks SET mtime = 0 WHERE source = 'local' AND album_artist = ?1",
                [crate::compilation::VARIOUS_ARTISTS],
            )?;
            crate::compilation::settle_all(conn).map(|_| ())
        },
        rescan: false,
    },
    crate::migrate::Migration {
        name: "cue-tags-reread",
        up: |conn| {
            conn.execute(
                "UPDATE tracks SET mtime = 0 WHERE source = 'local' AND sub > 0",
                [],
            )
            .map(|_| ())
        },
        rescan: false,
    },
    crate::migrate::Migration {
        name: "linked-recordings",
        up: crate::links::init_schema,
        rescan: true,
    },
];

pub fn init_schema(conn: &Connection) -> rusqlite::Result<()> {
    run_ladder(conn, MIGRATIONS)
}

/// Every caller goes through here: crate::migrate::run refuses a ladder with flagged steps.
fn run_ladder(conn: &Connection, steps: &[crate::migrate::Migration]) -> rusqlite::Result<()> {
    crate::migrate::run_with_rescan(conn, steps, reset_mtimes)
}

fn reset_mtimes(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch("UPDATE tracks SET mtime = 0;")
}

#[cfg(test)]
pub(crate) fn run_ladder_before(conn: &Connection, name: &str) -> rusqlite::Result<()> {
    let rung = MIGRATIONS
        .iter()
        .position(|m| m.name == name)
        .unwrap_or_else(|| panic!("{name} is part of the ladder"));
    run_ladder(conn, &MIGRATIONS[..rung])
}

/// Do not add new columns here; append a step to MIGRATIONS instead.
fn baseline(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS tracks (
            id           INTEGER PRIMARY KEY,
            source       TEXT NOT NULL DEFAULT 'local',
            path         TEXT NOT NULL,
            title        TEXT NOT NULL,
            artist       TEXT NOT NULL,
            album_artist TEXT NOT NULL DEFAULT '',
            album        TEXT NOT NULL,
            genre        TEXT NOT NULL,
            year         INTEGER NOT NULL,
            disc_no      INTEGER NOT NULL DEFAULT 0,
            track_no     INTEGER NOT NULL,
            duration_ms  INTEGER NOT NULL,
            codec        TEXT NOT NULL DEFAULT '',
            bitrate      INTEGER NOT NULL DEFAULT 0,
            rating       INTEGER NOT NULL DEFAULT 0,
            added        INTEGER NOT NULL DEFAULT 0,
            size         INTEGER NOT NULL,
            mtime        INTEGER NOT NULL,
            UNIQUE (source, path)
        );",
    )?;

    let mut stmt =
        conn.prepare("SELECT 1 FROM pragma_table_info('tracks') WHERE name = 'album_artist'")?;
    if !stmt.exists([])? {
        conn.execute_batch("ALTER TABLE tracks ADD COLUMN album_artist TEXT NOT NULL DEFAULT '';")?;
    }

    let mut stmt =
        conn.prepare("SELECT 1 FROM pragma_table_info('tracks') WHERE name = 'codec'")?;
    if !stmt.exists([])? {
        conn.execute_batch(
            "ALTER TABLE tracks ADD COLUMN codec TEXT NOT NULL DEFAULT '';
             ALTER TABLE tracks ADD COLUMN bitrate INTEGER NOT NULL DEFAULT 0;",
        )?;
    }

    let mut stmt =
        conn.prepare("SELECT 1 FROM pragma_table_info('tracks') WHERE name = 'disc_no'")?;
    if !stmt.exists([])? {
        conn.execute_batch("ALTER TABLE tracks ADD COLUMN disc_no INTEGER NOT NULL DEFAULT 0;")?;
    }

    let mut stmt =
        conn.prepare("SELECT 1 FROM pragma_table_info('tracks') WHERE name = 'rating'")?;
    if !stmt.exists([])? {
        conn.execute_batch("ALTER TABLE tracks ADD COLUMN rating INTEGER NOT NULL DEFAULT 0;")?;
    }

    let mut stmt =
        conn.prepare("SELECT 1 FROM pragma_table_info('tracks') WHERE name = 'added'")?;
    if !stmt.exists([])? {
        conn.execute_batch(
            "ALTER TABLE tracks ADD COLUMN added INTEGER NOT NULL DEFAULT 0;
             UPDATE tracks SET added = CAST(strftime('%s', 'now') AS INTEGER);",
        )?;
    }

    crate::listens::init_schema(conn)?;

    crate::playlists::init_schema(conn)?;
    Ok(())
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

pub fn insert_batch(conn: &mut Connection, rows: &[TrackRow]) -> rusqlite::Result<()> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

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
    let tx = conn.transaction()?;
    {
        let mut stmt = tx.prepare_cached(&format!(
            "INSERT INTO tracks
             (path, sub, title, artist, album_artist, album, genre, year, disc_no, track_no,
              duration_ms, codec, bitrate, sample_rate, bit_depth, rating, added, size, mtime,
              rg_track_gain, rg_track_peak, rg_album_gain, rg_album_peak, rg_source,
              bpm, bpm_source,
              title_sort, artist_sort, album_artist_sort, album_sort, comment, month, day,
              recording_id, isrc)
             VALUES (?1, ?23, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                     ?17, ?18, ?19, ?20, ?21, ?22, 0, ?24, 0, ?25, ?26, ?27, ?28, ?29, ?30, ?31,
                     ?32, ?33)
             ON CONFLICT (source, path, sub) DO UPDATE SET
                title = excluded.title, artist = excluded.artist,
                album_artist = excluded.album_artist, album_artist_settled = 0,
                album = excluded.album, genre = excluded.genre,
                comment = excluded.comment,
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
                size = excluded.size,
                mtime = excluded.mtime",
            keep = KEEPS_MEASURED_GAIN,
            keep_bpm = KEEPS_MEASURED_BPM,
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
        for r in rows {
            if measured_in_play
                && grew_the_album(r)
                && is_known
                    .query_row(rusqlite::params![r.path, r.sub], |row| row.get::<_, i64>(0))?
                    == 0
            {
                grown.push((r.album_artist.clone(), r.album.clone()));
            }
            stmt.execute(rusqlite::params![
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
            ])?;
            if !spans_in_play {
                continue;
            }
            let id: i64 = key_id.query_row(rusqlite::params![r.path, r.sub], |row| row.get(0))?;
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

#[derive(Clone, Copy, Default)]
pub struct Stats {
    pub tracks: u64,
    pub albums: u64,
    pub bytes: u64,
    pub dirs: u64,
}

const STATS_COLUMNS: &str = "COUNT(*),
     COUNT(DISTINCT CASE WHEN album <> '' THEN album_artist || char(31) || album END),
     COALESCE(SUM(size), 0),
     COUNT(DISTINCT CASE WHEN source = 'local'
         THEN rtrim(path, replace(replace(path, '/', ''), '\\', '')) END)";

fn stats_row(r: &rusqlite::Row) -> rusqlite::Result<Stats> {
    Ok(Stats {
        tracks: r.get::<_, i64>(0)? as u64,
        albums: r.get::<_, i64>(1)? as u64,
        bytes: r.get::<_, i64>(2)? as u64,
        dirs: r.get::<_, i64>(3)? as u64,
    })
}

pub fn stats(conn: &Connection) -> rusqlite::Result<Stats> {
    conn.query_row(
        &format!("SELECT {STATS_COLUMNS} FROM tracks WHERE source <> 'unknown'"),
        [],
        stats_row,
    )
}

pub fn stats_under(conn: &Connection, root: &Path) -> rusqlite::Result<Stats> {
    let (lo, hi) = path_range(root);
    conn.query_row(
        &format!(
            "SELECT {STATS_COLUMNS} FROM tracks
             WHERE source = 'local' AND path >= ?1 AND path < ?2"
        ),
        rusqlite::params![lo, hi],
        stats_row,
    )
}

pub fn stats_for_source(conn: &Connection, source: &str) -> rusqlite::Result<Stats> {
    conn.query_row(
        &format!("SELECT {STATS_COLUMNS} FROM tracks WHERE source = ?1"),
        [source],
        stats_row,
    )
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GainCoverage {
    pub tagged: u64,
    pub measured: u64,
    pub missing: u64,
}

impl GainCoverage {
    pub fn total(self) -> u64 {
        self.tagged + self.measured + self.missing
    }

    pub fn covered(self) -> u64 {
        self.tagged + self.measured
    }
}

pub fn replaygain_breakdown(conn: &Connection) -> rusqlite::Result<GainCoverage> {
    conn.query_row(
        "SELECT COUNT(CASE WHEN (rg_track_gain IS NOT NULL OR rg_album_gain IS NOT NULL)
                    AND COALESCE(rg_source, 0) <> 1 THEN 1 END),
                COUNT(CASE WHEN (rg_track_gain IS NOT NULL OR rg_album_gain IS NOT NULL)
                    AND COALESCE(rg_source, 0) = 1 THEN 1 END),
                COUNT(CASE WHEN rg_track_gain IS NULL AND rg_album_gain IS NULL THEN 1 END)
         FROM tracks",
        [],
        |row| {
            Ok(GainCoverage {
                tagged: row.get::<_, i64>(0)? as u64,
                measured: row.get::<_, i64>(1)? as u64,
                missing: row.get::<_, i64>(2)? as u64,
            })
        },
    )
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BpmCoverage {
    pub tagged: u64,
    pub measured: u64,
    pub refused: u64,
    pub missing: u64,
}

impl BpmCoverage {
    pub fn total(self) -> u64 {
        self.tagged + self.measured + self.refused + self.missing
    }

    pub fn covered(self) -> u64 {
        self.tagged + self.measured
    }
}

pub fn bpm_breakdown(conn: &Connection) -> rusqlite::Result<BpmCoverage> {
    conn.query_row(
        "SELECT COUNT(CASE WHEN bpm IS NOT NULL AND COALESCE(bpm_source, 0) <> 1 THEN 1 END),
                COUNT(CASE WHEN bpm IS NOT NULL AND COALESCE(bpm_source, 0) = 1 THEN 1 END),
                COUNT(CASE WHEN bpm IS NULL AND COALESCE(bpm_source, 0) = 2 THEN 1 END),
                COUNT(CASE WHEN bpm IS NULL AND COALESCE(bpm_source, 0) <> 2 THEN 1 END)
         FROM tracks",
        [],
        |row| {
            Ok(BpmCoverage {
                tagged: row.get::<_, i64>(0)? as u64,
                measured: row.get::<_, i64>(1)? as u64,
                refused: row.get::<_, i64>(2)? as u64,
                missing: row.get::<_, i64>(3)? as u64,
            })
        },
    )
}

pub const WRITABLE_EXTENSIONS: &[&str] = &["flac", "m4a", "m4b", "mp3", "mp4", "opus"];

const EXT_EXPR: &str = "CASE WHEN tail = path OR instr(tail, '/') > 0 OR instr(tail, '\\') > 0
                             THEN '' ELSE lower(tail) END";

const EXT_ROWS: &str =
    "SELECT id, path, substr(path, length(rtrim(path, replace(path, '.', ''))) + 1)
                        AS tail FROM tracks WHERE source = 'local'";

pub fn extension_writable(ext: &str) -> bool {
    WRITABLE_EXTENSIONS.contains(&ext)
}

pub fn extension_breakdown(conn: &Connection) -> rusqlite::Result<Vec<(String, u64)>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {EXT_EXPR} AS ext, COUNT(*) FROM ({EXT_ROWS}) GROUP BY ext"
    ))?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)? as u64))
    })?;
    rows.collect()
}

pub fn unwritable_ids(conn: &Connection, limit: usize) -> rusqlite::Result<Vec<i64>> {
    let list = WRITABLE_EXTENSIONS
        .iter()
        .map(|ext| format!("'{ext}'"))
        .collect::<Vec<_>>()
        .join(", ");
    let mut stmt = conn.prepare(&format!(
        "SELECT id FROM ({EXT_ROWS}) WHERE {EXT_EXPR} NOT IN ({list}) LIMIT ?1"
    ))?;
    let rows = stmt.query_map([limit as i64], |row| row.get::<_, i64>(0))?;
    rows.collect()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Storage {
    pub catalog: u64,
    pub acoustic: u64,
    pub playlists: u64,
    pub history: u64,
    pub genres: u64,
    pub other: u64,
    pub free: u64,
}

impl Storage {
    pub fn used(self) -> u64 {
        self.catalog + self.acoustic + self.playlists + self.history + self.genres + self.other
    }

    pub fn total(self) -> u64 {
        self.used() + self.free
    }
}

pub fn storage_breakdown(conn: &Connection) -> rusqlite::Result<Storage> {
    let mut out = Storage::default();
    let mut stmt = conn.prepare(
        "SELECT COALESCE(m.tbl_name, s.name), SUM(s.pgsize)
         FROM dbstat('main', 1) s
         LEFT JOIN sqlite_master m ON m.type = 'index' AND m.name = s.name
         GROUP BY 1",
    )?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let name: String = row.get(0)?;
        let bytes = row.get::<_, i64>(1)?.max(0) as u64;
        let bucket = match name.as_str() {
            "tracks" | "cue_tracks" => &mut out.catalog,
            "embeddings" => &mut out.acoustic,
            "playlists" | "playlist_tracks" => &mut out.playlists,
            "listens" => &mut out.history,
            "genre_meta" => &mut out.genres,
            _ => &mut out.other,
        };
        *bucket += bytes;
    }
    let page: i64 = conn.pragma_query_value(None, "page_size", |r| r.get(0))?;
    let free: i64 = conn.pragma_query_value(None, "freelist_count", |r| r.get(0))?;
    out.free = (page.max(0) * free.max(0)) as u64;
    Ok(out)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AlbumToMeasure {
    pub group: Option<u64>,
    pub album_artist: String,
    pub album: String,
    pub paths: Vec<String>,
    pub total: usize,
}

pub fn albums_missing_replaygain(conn: &Connection) -> rusqlite::Result<Vec<AlbumToMeasure>> {
    let mut stmt = conn.prepare(
        "SELECT t.album_artist, t.album, t.path, g.total
         FROM tracks t
         JOIN (SELECT album_artist, album, COUNT(*) AS total FROM tracks
               WHERE source = 'local' GROUP BY album_artist, album) g
           ON g.album_artist = t.album_artist AND g.album = t.album
         WHERE t.source = 'local' AND t.rg_track_gain IS NULL AND t.sub = 0
         ORDER BY t.album_artist, t.album, t.disc_no, t.track_no, t.path",
    )?;
    let mut rows = stmt.query([])?;
    let mut out: Vec<AlbumToMeasure> = Vec::new();
    while let Some(row) = rows.next()? {
        let album_artist: String = row.get(0)?;
        let album: String = row.get(1)?;
        let path: String = row.get(2)?;
        let total = row.get::<_, i64>(3)? as usize;
        let group = crate::hash::album_group(&album_artist, &album);

        let append = group.is_some()
            && out
                .last()
                .is_some_and(|last| last.album_artist == album_artist && last.album == album);
        if append {
            let last = out.last_mut().expect("append implies a last entry");
            last.paths.push(path);
        } else {
            out.push(AlbumToMeasure {
                group,
                album_artist,
                album,
                paths: vec![path],
                total: if group.is_some() { total } else { 1 },
            });
        }
    }
    Ok(out)
}

pub fn set_measured_replaygain(
    conn: &mut Connection,
    measured: &[(&str, crate::replaygain::ReplayGain)],
) -> rusqlite::Result<usize> {
    let tx = conn.transaction()?;
    let mut written = 0;
    {
        let mut stmt = tx.prepare_cached(
            "UPDATE tracks SET
                rg_track_gain = COALESCE(?2, rg_track_gain),
                rg_track_peak = COALESCE(?3, rg_track_peak),
                rg_album_gain = COALESCE(?4, rg_album_gain),
                rg_album_peak = COALESCE(?5, rg_album_peak),
                rg_source = ?6
             WHERE source = 'local' AND path = ?1 AND sub = 0
               AND (rg_source = ?6 OR rg_track_gain IS NULL)",
        )?;
        for (path, gain) in measured {
            written += stmt.execute(rusqlite::params![
                path,
                gain.track_db,
                gain.track_peak,
                gain.album_db,
                gain.album_peak,
                crate::replaygain::Source::Measured.code(),
            ])?;
        }
    }
    tx.commit()?;
    Ok(written)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BpmToMeasure {
    pub id: i64,
    pub path: String,
    pub duration_ms: u32,
    pub sub: u16,
}

pub fn bpm_missing(conn: &Connection, retry_refused: bool) -> rusqlite::Result<Vec<BpmToMeasure>> {
    let mut stmt = conn.prepare(
        "SELECT id, path, duration_ms, sub FROM tracks
         WHERE bpm IS NULL AND source = 'local' AND duration_ms > 0
           AND (?1 OR COALESCE(bpm_source, 0) <> ?2)
         ORDER BY id",
    )?;
    let rows = stmt.query_map(
        rusqlite::params![retry_refused, crate::tempo::Source::Refused.code()],
        |r| {
            Ok(BpmToMeasure {
                id: r.get(0)?,
                path: r.get(1)?,
                duration_ms: r.get::<_, i64>(2)? as u32,
                sub: r.get::<_, i64>(3)? as u16,
            })
        },
    )?;
    rows.collect()
}

pub fn set_refused_bpm(conn: &mut Connection, refused: &[(&str, u16)]) -> rusqlite::Result<usize> {
    let tx = conn.transaction()?;
    let mut written = 0;
    {
        let mut stmt = tx.prepare_cached(
            "UPDATE tracks SET bpm_source = ?3
             WHERE source = 'local' AND path = ?1 AND sub = ?2 AND bpm IS NULL",
        )?;
        for (path, sub) in refused {
            written += stmt.execute(rusqlite::params![
                path,
                sub,
                crate::tempo::Source::Refused.code()
            ])?;
        }
    }
    tx.commit()?;
    Ok(written)
}

pub fn set_measured_bpm(
    conn: &mut Connection,
    measured: &[(&str, u16, f32)],
) -> rusqlite::Result<usize> {
    let tx = conn.transaction()?;
    let mut written = 0;
    {
        let mut stmt = tx.prepare_cached(
            "UPDATE tracks SET bpm = ?3, bpm_source = ?4
             WHERE source = 'local' AND path = ?1 AND sub = ?2
               AND (bpm_source = ?4 OR bpm IS NULL)",
        )?;
        for (path, sub, bpm) in measured {
            let took = stmt.execute(rusqlite::params![
                path,
                sub,
                bpm,
                crate::tempo::Source::Measured.code(),
            ])?;
            if took > 0 {
                crate::embeddings::note_write(&tx);
                written += took;
            }
        }
    }
    tx.commit()?;
    Ok(written)
}

pub fn clear_measured_bpm(conn: &Connection) -> rusqlite::Result<usize> {
    let cleared = conn.execute(
        "UPDATE tracks SET bpm = NULL, bpm_source = NULL
         WHERE source = 'local' AND bpm_source IN (?1, ?2)",
        [
            crate::tempo::Source::Measured.code(),
            crate::tempo::Source::Refused.code(),
        ],
    )?;

    if cleared > 0 {
        crate::embeddings::note_write(conn);
    }
    Ok(cleared)
}

pub fn local_paths(conn: &Connection) -> rusqlite::Result<Vec<(String, u16)>> {
    let mut stmt = conn.prepare(
        "SELECT path, MIN(sub) FROM tracks WHERE source = 'local' GROUP BY path ORDER BY path",
    )?;
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as u16)))?;
    rows.collect()
}

pub fn measured_replaygain(
    conn: &Connection,
) -> rusqlite::Result<Vec<(String, u16, crate::replaygain::ReplayGain)>> {
    let mut stmt = conn.prepare(
        "SELECT path, sub, rg_track_gain, rg_track_peak, rg_album_gain, rg_album_peak
         FROM tracks
         WHERE source = 'local' AND rg_source = ?1
           AND (rg_track_gain IS NOT NULL OR rg_album_gain IS NOT NULL)
         ORDER BY path",
    )?;
    let rows = stmt.query_map([crate::replaygain::Source::Measured.code()], |r| {
        Ok((
            r.get(0)?,
            r.get::<_, i64>(1)? as u16,
            crate::replaygain::ReplayGain {
                track_db: r.get(2)?,
                track_peak: r.get(3)?,
                album_db: r.get(4)?,
                album_peak: r.get(5)?,
            },
        ))
    })?;
    rows.collect()
}

pub fn measured_bpm(conn: &Connection) -> rusqlite::Result<Vec<(String, u16, f32)>> {
    let mut stmt = conn.prepare(
        "SELECT path, sub, bpm
         FROM tracks
         WHERE source = 'local' AND bpm_source = ?1 AND bpm IS NOT NULL
         ORDER BY path",
    )?;
    let rows = stmt.query_map([crate::tempo::Source::Measured.code()], |r| {
        Ok((
            r.get(0)?,
            r.get::<_, i64>(1)? as u16,
            r.get::<_, f64>(2)? as f32,
        ))
    })?;
    rows.collect()
}

/// Not a measured tempo for a subsong past its image's start: `tempo::estimate` reads the image's top.
pub fn tempo_for_key(
    conn: &Connection,
    source: &str,
    path: &str,
    sub: u16,
) -> rusqlite::Result<Option<f32>> {
    use rusqlite::OptionalExtension as _;

    let found = conn
        .prepare_cached(
            "SELECT t.bpm, t.bpm_source, c.start_ms
             FROM tracks t LEFT JOIN cue_tracks c ON c.track_id = t.id
             WHERE t.source = ?1 AND t.path = ?2 AND t.sub = ?3",
        )?
        .query_row(rusqlite::params![source, path, sub], |r| {
            Ok((
                r.get::<_, Option<f64>>(0)?,
                crate::tempo::Source::from_code(r.get(1)?),
                r.get::<_, Option<i64>>(2)?,
            ))
        })
        .optional()?;
    let Some((Some(bpm), from, start_ms)) = found else {
        return Ok(None);
    };

    let inside_an_image = start_ms.is_some_and(|start| start > 0);
    let trusted = match from {
        crate::tempo::Source::Tags => true,
        crate::tempo::Source::Measured => !inside_an_image,
        crate::tempo::Source::Refused => false,
    };
    let bpm = bpm as f32;

    Ok((trusted
        && bpm.is_finite()
        && (crate::tempo::SLOWEST..=crate::tempo::FASTEST).contains(&bpm))
    .then_some(bpm))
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
    let tx = conn.transaction()?;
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
    let tx = conn.transaction()?;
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
            Field::TrackNo => ("track_no", true),
            Field::DiscNo => ("disc_no", true),
            _ => continue,
        };
        if change.field == Field::Year {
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

pub fn paths_by_id(conn: &Connection, ids: &[i64]) -> rusqlite::Result<HashMap<i64, String>> {
    let mut stmt = conn.prepare_cached("SELECT path FROM tracks WHERE id = ?1")?;
    let mut out = HashMap::with_capacity(ids.len());
    for &id in ids {
        if let Ok(path) = stmt.query_row([id], |r| r.get::<_, String>(0)) {
            out.insert(id, path);
        }
    }
    Ok(out)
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
    let tx = conn.transaction()?;
    upsert_source_rows_in(&tx, source, rows)?;
    tx.commit()
}

pub(crate) fn upsert_source_rows_in(
    conn: &Connection,
    source: &str,
    rows: &[TrackRow],
) -> rusqlite::Result<()> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    {
        let mut stmt = conn.prepare_cached(
            "INSERT INTO tracks
             (source, path, sub, title, artist, album_artist, album, genre, year,
              disc_no, track_no, duration_ms, codec, bitrate, sample_rate, bit_depth,
              rating, added, size, mtime, remote_url, remote_live,
              title_sort, artist_sort, album_artist_sort, album_sort)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                     ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26)
             ON CONFLICT (source, path, sub) DO UPDATE SET
                title = excluded.title, artist = excluded.artist,
                album_artist = excluded.album_artist,
                album = excluded.album, genre = excluded.genre,
                title_sort = excluded.title_sort,
                artist_sort = excluded.artist_sort,
                album_artist_sort = excluded.album_artist_sort,
                album_sort = excluded.album_sort,
                year = excluded.year, disc_no = excluded.disc_no,
                track_no = excluded.track_no,
                duration_ms = excluded.duration_ms, codec = excluded.codec,
                bitrate = excluded.bitrate,
                sample_rate = excluded.sample_rate, bit_depth = excluded.bit_depth,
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
    let tx = conn.transaction()?;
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
    pub replay_gain: crate::replaygain::ReplayGain,
    pub span: Option<crate::cue::Span>,
}

pub fn queue_meta_for_path(conn: &Connection, path: &str) -> rusqlite::Result<QueueMeta> {
    let mut stmt = conn.prepare_cached(
        "SELECT album_artist, album, rg_track_gain, rg_track_peak, rg_album_gain, rg_album_peak, id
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
                t.rg_album_gain, t.rg_album_peak, t.id, c.start_ms, c.end_ms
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
    pub track_gain_db: Option<f32>,
    pub album_gain_db: Option<f32>,
    pub bpm: Option<f32>,
    pub bpm_source: crate::tempo::Source,
    pub sub: u16,
    pub comment: &'a str,
}

pub fn scan_range(
    conn: &Connection,
    lo: i64,
    hi: i64,
    mut sink: impl FnMut(ScanRow<'_>),
) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(
        "SELECT id, source, path, title, artist, album_artist, album,
                title_sort, artist_sort, album_artist_sort, album_sort,
                genre, year, disc_no, track_no,
                duration_ms, codec, bitrate, sample_rate, bit_depth, rating, added,
                rg_track_gain, rg_album_gain, bpm, bpm_source, sub, comment, month, day
         FROM tracks WHERE id > ?1 AND id <= ?2 AND source <> 'unknown' ORDER BY id",
    )?;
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
            track_gain_db: row.get(22)?,
            album_gain_db: row.get(23)?,
            bpm: row.get(24)?,
            bpm_source: crate::tempo::Source::from_code(row.get(25)?),
            sub: row.get::<_, i64>(26)? as u16,
            comment: row.get_ref(27)?.as_str().unwrap_or(""),
            month: row.get::<_, i64>(28)? as u8,
            day: row.get::<_, i64>(29)? as u8,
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

pub fn plays_for_ids(conn: &Connection, ids: &[i64]) -> rusqlite::Result<HashMap<i64, u32>> {
    let mut stmt = conn.prepare_cached(
        "SELECT COUNT(*) FROM listens
          WHERE track_id = ?1
             OR track_id IN (
                SELECT m.track_id FROM track_links l
                  JOIN track_links m ON m.group_id = l.group_id
                 WHERE l.track_id = ?1 AND l.group_id <> 0)",
    )?;
    let mut out = HashMap::new();
    for &id in ids {
        let n: i64 = stmt.query_row([id], |r| r.get(0))?;
        if n > 0 {
            out.insert(id, n as u32);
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
