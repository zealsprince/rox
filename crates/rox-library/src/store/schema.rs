use super::*;

/// Where 1.36.5, the last 1.x release, leaves a library: the step 1.36.4 added. rox 2 adopts no
/// older one.
pub const LAST_V1_VERSION: i64 = 31;

/// The first step makes the schema 1.36.4 left at step 31 in one go and is stamped 31. A step
/// appended after it is 32, and so on.
pub(super) const MIGRATIONS: &[crate::migrate::Migration] = &[
    crate::migrate::Migration {
        name: "baseline-1.36.4",
        up: baseline,
        rescan: false,
    },
    crate::migrate::Migration {
        name: "composer",
        up: |conn| {
            conn.execute_batch("ALTER TABLE tracks ADD COLUMN composer TEXT NOT NULL DEFAULT '';")
        },
        rescan: true,
    },
    crate::migrate::Migration {
        name: "source-plays",
        up: |conn| conn.execute_batch(crate::source_plays::SCHEMA),
        rescan: false,
    },
    crate::migrate::Migration {
        name: "source-playlists",
        up: |conn| conn.execute_batch(crate::source_playlists::SCHEMA),
        rescan: false,
    },
    crate::migrate::Migration {
        name: "resume-points",
        up: |conn| conn.execute_batch(crate::resume::SCHEMA),
        rescan: false,
    },
    crate::migrate::Migration {
        name: "listen-time",
        up: |conn| conn.execute_batch(crate::listen_time::SCHEMA),
        rescan: false,
    },
    crate::migrate::Migration {
        name: "more-tags",
        up: |conn| conn.execute_batch(MORE_TAGS),
        rescan: true,
    },
    crate::migrate::Migration {
        name: "playlist-folders",
        up: |conn| conn.execute_batch(crate::playlist_folders::SCHEMA),
        rescan: false,
    },
    crate::migrate::Migration {
        name: "chosen-original",
        up: |conn| {
            conn.execute_batch(
                "ALTER TABLE track_links ADD COLUMN original INTEGER NOT NULL DEFAULT 0;",
            )
        },
        rescan: false,
    },
    crate::migrate::Migration {
        name: "custom-tags",
        up: |conn| conn.execute_batch(crate::extra_tags::SCHEMA),
        rescan: true,
    },
    // They were listed as WAV files without tags.
    crate::migrate::Migration {
        name: "mp3-in-wav",
        up: |_| Ok(()),
        rescan: true,
    },
    // Owes a reread because no earlier scan recorded whether a file's tag holds lyrics.
    crate::migrate::Migration {
        name: "lyrics",
        up: |conn| {
            conn.execute_batch("ALTER TABLE tracks ADD COLUMN lyrics INTEGER NOT NULL DEFAULT 0;")
        },
        rescan: true,
    },
    crate::migrate::Migration {
        name: "intake",
        up: |conn| conn.execute_batch(INTAKE),
        rescan: false,
    },
    // The text of old APE tags was read as if it was all Western.
    crate::migrate::Migration {
        name: "ape-tag-alphabets",
        up: |_| Ok(()),
        rescan: true,
    },
    crate::migrate::Migration {
        name: "shared-fields",
        up: |conn| conn.execute_batch(crate::links::share::SCHEMA),
        rescan: false,
    },
    // No column of its own: the scanner reads every artist a file names.
    crate::migrate::Migration {
        name: "artist-lists",
        up: |_| Ok(()),
        rescan: true,
    },
];

/// The older of the file's modified date and the day it was scanned, as `intake::Chain::default`
/// gives a new track, a date past today left out. Spelled out, never run through the chain, so
/// the step does the same whatever the chain becomes. A file owed a reread has its modified date
/// stored negative, and off a local file mtime isn't one.
const INTAKE: &str = "
     ALTER TABLE tracks ADD COLUMN intake INTEGER NOT NULL DEFAULT 0;
     UPDATE tracks SET intake = COALESCE(
         (SELECT MIN(at) FROM (
              SELECT abs(tracks.mtime) AS at WHERE tracks.source = 'local'
              UNION ALL SELECT tracks.added)
           WHERE at > 0 AND at <= CAST(strftime('%s', 'now') AS INTEGER)),
         0);
";

/// Spelled out, never built from `text_tags::TextTag`: a step runs once, so a tag added to the
/// table later needs a step of its own. `compilation` is NULL where a file carries no flag.
const MORE_TAGS: &str = "
     ALTER TABLE tracks ADD COLUMN original_year INTEGER NOT NULL DEFAULT 0;
     ALTER TABLE tracks ADD COLUMN original_month INTEGER NOT NULL DEFAULT 0;
     ALTER TABLE tracks ADD COLUMN original_day INTEGER NOT NULL DEFAULT 0;
     ALTER TABLE tracks ADD COLUMN compilation INTEGER;
     ALTER TABLE tracks ADD COLUMN movement_no INTEGER NOT NULL DEFAULT 0;
     ALTER TABLE tracks ADD COLUMN release_type TEXT NOT NULL DEFAULT '';
     ALTER TABLE tracks ADD COLUMN release_status TEXT NOT NULL DEFAULT '';
     ALTER TABLE tracks ADD COLUMN label TEXT NOT NULL DEFAULT '';
     ALTER TABLE tracks ADD COLUMN media TEXT NOT NULL DEFAULT '';
     ALTER TABLE tracks ADD COLUMN release_country TEXT NOT NULL DEFAULT '';
     ALTER TABLE tracks ADD COLUMN catalog_number TEXT NOT NULL DEFAULT '';
     ALTER TABLE tracks ADD COLUMN barcode TEXT NOT NULL DEFAULT '';
     ALTER TABLE tracks ADD COLUMN asin TEXT NOT NULL DEFAULT '';
     ALTER TABLE tracks ADD COLUMN disc_subtitle TEXT NOT NULL DEFAULT '';
     ALTER TABLE tracks ADD COLUMN work TEXT NOT NULL DEFAULT '';
     ALTER TABLE tracks ADD COLUMN movement TEXT NOT NULL DEFAULT '';
     ALTER TABLE tracks ADD COLUMN grouping TEXT NOT NULL DEFAULT '';
     ALTER TABLE tracks ADD COLUMN conductor TEXT NOT NULL DEFAULT '';
     ALTER TABLE tracks ADD COLUMN lyricist TEXT NOT NULL DEFAULT '';
     ALTER TABLE tracks ADD COLUMN arranger TEXT NOT NULL DEFAULT '';
     ALTER TABLE tracks ADD COLUMN remixer TEXT NOT NULL DEFAULT '';
     ALTER TABLE tracks ADD COLUMN composer_sort TEXT NOT NULL DEFAULT '';
     ALTER TABLE tracks ADD COLUMN mb_release_id TEXT NOT NULL DEFAULT '';
     ALTER TABLE tracks ADD COLUMN mb_release_group_id TEXT NOT NULL DEFAULT '';
     ALTER TABLE tracks ADD COLUMN mb_artist_id TEXT NOT NULL DEFAULT '';
     ALTER TABLE tracks ADD COLUMN mb_album_artist_id TEXT NOT NULL DEFAULT '';
     ALTER TABLE tracks ADD COLUMN mb_disc_id TEXT NOT NULL DEFAULT '';
";

/// The version this build's ladder ends at. A file past it was written by a newer rox.
pub fn latest_version() -> i64 {
    LAST_V1_VERSION + MIGRATIONS.len() as i64 - 1
}

pub fn init_schema(conn: &Connection) -> rusqlite::Result<()> {
    run_ladder(conn, MIGRATIONS)
}

/// Every caller goes through here: crate::migrate::run refuses a ladder with flagged steps.
pub(super) fn run_ladder(
    conn: &Connection,
    steps: &[crate::migrate::Migration],
) -> rusqlite::Result<()> {
    let current: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;

    // The launch refuses such a folder first. Anything else that opens one gets an error, and the
    // file is left as it was.
    if current > 0 && current < LAST_V1_VERSION {
        return Err(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_MISMATCH),
            Some(format!(
                "library at version {current}, older than the {LAST_V1_VERSION} rox v2 opens"
            )),
        ));
    }

    crate::migrate::run_from_with_rescan(conn, LAST_V1_VERSION, steps, reset_mtimes)
}

/// Local files only. On a plugin row mtime is a pick's age, and a zero one expires the pick.
/// Negative, no file matches it, and the date a track shows is still there to read until the
/// scan gets to the file.
fn reset_mtimes(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch("UPDATE tracks SET mtime = -mtime WHERE source = 'local' AND mtime > 0;")
}

/// The SQL that makes the schema 1.36.4 leaves. Public for tests elsewhere that need a library
/// as 1.36.4 left it, before this build's steps.
pub const SCHEMA_1_36_4: &str = include_str!("baseline.sql");

fn baseline(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(SCHEMA_1_36_4)
}
