use super::*;

pub(super) const MIGRATIONS: &[crate::migrate::Migration] = &[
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

/// Where 1.36.4, the last 1.x release, leaves a library. rox 2 adopts no older one.
pub const LAST_V1_VERSION: i64 = 31;

/// The version this build's ladder ends at. A file past it was written by a newer rox.
pub fn latest_version() -> i64 {
    MIGRATIONS.len() as i64
}

pub fn init_schema(conn: &Connection) -> rusqlite::Result<()> {
    run_ladder(conn, MIGRATIONS)
}

/// Every caller goes through here: crate::migrate::run refuses a ladder with flagged steps.
pub(super) fn run_ladder(
    conn: &Connection,
    steps: &[crate::migrate::Migration],
) -> rusqlite::Result<()> {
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
