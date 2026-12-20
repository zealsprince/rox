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
];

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
fn reset_mtimes(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch("UPDATE tracks SET mtime = 0 WHERE source = 'local';")
}

/// The SQL that makes the schema 1.36.4 leaves. Public for tests elsewhere that need a library
/// as 1.36.4 left it, before this build's steps.
pub const SCHEMA_1_36_4: &str = include_str!("baseline.sql");

fn baseline(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(SCHEMA_1_36_4)
}
