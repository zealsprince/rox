//! The durable side of ADR 5: bundled SQLite in WAL mode. The write path is
//! batched upsert transactions from the scanner; the read path is the
//! projection load, either one reader or one reader per core over disjoint
//! rowid ranges (WAL gives concurrent readers for free).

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

/// The library database's migration ladder (ADR 5). Step 1 is the baseline
/// converge, folding in every historical column probe; new schema changes
/// append a clean forward step here rather than growing another probe. See
/// [`crate::migrate`] for the versioning and downgrade policy.
const MIGRATIONS: &[crate::migrate::Migration] = &[
    // Flagged for the baseline's album artist, codec and disc number probes,
    // all filled from tags. Those used to reset mtime only when they fired;
    // the flag resets on every baseline run instead. On a fresh database
    // that's an empty table, and a pre-ladder file is owed the rescan by
    // stream-format in the same batch regardless.
    crate::migrate::Migration {
        name: "baseline",
        up: baseline,
        rescan: true,
    },
    // Playlist members and listens snapshot the track's path beside its tags,
    // the content key the post-scan reattach matches dangling rows back on
    // when a pruned file returns under a fresh id. Backfilled from the live
    // catalog so existing rows get the durability without a re-add.
    crate::migrate::Migration {
        name: "snapshot-paths",
        up: |conn| {
            crate::playlists::add_path_snapshot(conn)?;
            crate::listens::add_path_snapshot(conn)
        },
        rescan: false,
    },
    // The library's genre opinions (aliases, display, art) beside the
    // tracks they describe, never touching a file's tags.
    crate::migrate::Migration {
        name: "genre-meta",
        up: crate::genre_meta::init_schema,
        rescan: false,
    },
    // The stream's sample rate and bit depth beside the bitrate, so the
    // library can show what a file actually is rather than just its
    // container. Every mtime resets, the same move the codec column made:
    // without it the next scan skips unchanged files and the columns stay
    // empty forever.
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
    // What a file's ReplayGain tags measured (ADR 19), so the player can
    // level a track without reopening it. Nullable rather than defaulted:
    // 0 dB is a real measurement, and a column that cannot tell it from an
    // untagged file would level every untagged track to the reference. The
    // mtime reset again, since these only arrive by re-reading tags.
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
    // Which of the two sources filled the four columns above: the file's
    // tags, or rox's own measurement pass (ADR 19). Nullable and unbackfilled,
    // since NULL reads as tag-sourced and every existing row is.
    // No mtime reset here, unlike the rung above: measuring happens app-side
    // off audio rox already has to decode, so no file is owed a tag re-read
    // for this column.
    crate::migrate::Migration {
        name: "replaygain-source",
        up: |conn| conn.execute_batch("ALTER TABLE tracks ADD COLUMN rg_source INTEGER;"),
        rescan: false,
    },
    // The acoustic feature vectors behind "sounds like this". Its own table
    // rather than columns on tracks: a vector is orders of magnitude wider
    // than any tag, a library may hold more than one model's worth at once,
    // and nothing in the projection reads them.
    crate::migrate::Migration {
        name: "acoustic-embeddings",
        up: crate::embeddings::init_schema,
        rescan: false,
    },
    // Subsong identity: a track is (source, path, sub), where sub is 0 for a
    // plain file and a cue sheet's 1-based TRACK number for a span of an
    // image. That means the old UNIQUE (source, path) has to go, and SQLite
    // cannot alter a constraint in place, so the table is rebuilt around the
    // new one the way playlist_tracks was. Existing rows are all plain files
    // and take sub 0; ids are carried over, so nothing joining on a track id
    // (playlists, listens, embeddings) notices.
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
    // Where a cue track's span is stored. Its own table rather than two
    // nullable columns on tracks: rows exist only for cue tracks, so a library
    // of plain files has an empty table and pays nothing per row. end_ms is
    // NULL on the last track of an image, which runs to the file's own end.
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
    // Smart playlists: a playlist row can hold a saved query instead of
    // member rows. Two columns on playlists rather than a side table,
    // following the favourite flag: every row records which kind it is,
    // and the sidebar keeps reading both kinds in one query.
    crate::migrate::Migration {
        name: "smart-playlists",
        up: crate::playlists::add_smart_columns,
        rescan: false,
    },
    // What a track runs at in beats a minute, beside which of the two
    // sources filled it: the file's own tags, or rox's estimate for a file
    // whose tags said nothing. Nullable like the gains, since no number
    // stands in for an absence here either, and a column that could not
    // tell an unread row from a slow one would have to guess. The mtime
    // reset comes with it, the same move every tag-filled column makes:
    // without it the next scan skips unchanged files and the column stays
    // empty forever.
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
    // The Latin sort names a file's tags carry (TSOP and friends), one
    // column each. Text defaulting to empty rather than nullable, since a
    // missing sort name and an empty one mean the same thing here: fall
    // back to the displayed name. The mtime reset comes with them for the
    // tempo rung's reason: these are filled from file tags, and without it
    // the next scan skips unchanged files and they stay empty forever.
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
    // The tag triple the post-scan reattach matches a dangling playlist
    // member or listen on. Without it both the join and the correlated
    // count that keeps an ambiguous match from guessing read the table end
    // to end, once per row, so a handful of moved files turned into
    // repeated full scans of a ten-million-row table. No mtime reset: this
    // adds no column the scanner fills, so nothing has to be re-read.
    crate::migrate::Migration {
        name: "idx-tracks-tags",
        up: |conn| {
            conn.execute_batch(
                "CREATE INDEX IF NOT EXISTS idx_tracks_tags ON tracks (title, artist, album);",
            )
        },
        rescan: false,
    },
    // The column behind insert_batch's measured-gain question. That probe
    // runs once per batch, and unindexed it walked every local row to answer
    // it: 0.3s per batch at a million tracks, 3.5s at ten million, against a
    // batch of 512 files. One low-cardinality index turns it into a seek.
    crate::migrate::Migration {
        name: "idx-tracks-rg-source",
        up: |conn| {
            conn.execute_batch(
                "CREATE INDEX IF NOT EXISTS idx_tracks_rg_source ON tracks (rg_source);",
            )
        },
        rescan: false,
    },
    // The library's own sort names for artists, filled from MusicBrainz by
    // the background pass and never from a file. Its own table beside the
    // genre one rather than a column on tracks, because a sort name
    // belongs to the artist rather than to each of their tracks. No mtime
    // reset: nothing here is read out of tags, so there's nothing a
    // re-scan would fill and no reason to make every file be read again.
    crate::migrate::Migration {
        name: "artist-meta",
        up: crate::artist_meta::init_schema,
        rescan: false,
    },
    // Sort names for album titles, which no service publishes: the
    // romanization pass reads the characters and writes the answer here.
    // Its own table beside the artist one for the same reason, and no
    // mtime reset for the same reason: nothing here comes out of a tag.
    crate::migrate::Migration {
        name: "album-meta",
        up: crate::album_meta::init_schema,
        rescan: false,
    },
    // The same for track titles, keyed by track id rather than by value,
    // because a title is per row rather than interned. No mtime reset.
    crate::migrate::Migration {
        name: "track-meta",
        up: crate::track_meta::init_schema,
        rescan: false,
    },
    // Playback bookmarks, a saved position inside a track. Keyed by track
    // id with the path snapshotted beside it for the post-scan reattach,
    // the listens shape. No mtime reset: nothing here is read from a tag.
    crate::migrate::Migration {
        name: "bookmarks",
        up: crate::bookmarks::init_schema,
        rescan: false,
    },
    // What a non-local row needs to become a locator again: the stream URL,
    // and whether the stream ever ends. A remote row's `path` holds the
    // source's own id (a Subsonic song id, a station URL), which is the
    // key, not something anything can open. Headers stay out of the
    // database on purpose: they're per-session credentials, so the live
    // source rebuilds them at resolve time.
    // No mtime reset here. Neither column is read out of a file's tags, so
    // no file is owed a re-read and the usual "incremental scans skip
    // unchanged files" trap doesn't apply.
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
    // Where a listen came from: rox watching a play, Last.fm's scrobble
    // history, or the import's own arithmetic filling a count out. Plus the
    // (track_id, played_at) index the scrobble import probes to know it has
    // a play already. Existing rows take the empty default, which reads as
    // "recorded here" and is all the build that wrote them knew.
    crate::migrate::Migration {
        name: "listen-origin",
        up: crate::listens::add_origin,
        rescan: false,
    },
    // Rows by membership for a plugin source (ADR 29): which collections
    // hold each row, so syncing one collection never prunes another's rows.
    // Playlist members snapshot their source beside the path, so a plugin
    // track's entry relinks when its row comes back. No mtime reset: nothing
    // here is read from a tag.
    crate::migrate::Migration {
        name: "plugin-membership",
        up: |conn| {
            crate::members::init_schema(conn)?;
            crate::playlists::add_source_snapshot(conn)
        },
        rescan: false,
    }, // Listens snapshot their source beside the path, so a plugin track or a
    // station relinks its history when its row comes back, and a plugin key
    // that reads like a path on disk never attaches to a local file. No mtime
    // reset: nothing here is read from a tag.
    crate::migrate::Migration {
        name: "listen-source",
        up: crate::listens::add_source_snapshot,
        rescan: false,
    },
    // Single plugin tracks the user added to the library (ADR 29, amended
    // 2026-09-29): a pick alone no longer shows there. No mtime reset:
    // nothing here is read from a tag.
    crate::migrate::Migration {
        name: "plugin-saved",
        up: crate::members::add_saved,
        rescan: false,
    },
    // Go to for kept plugin rows (ADR 30, amended 2026-10-02), and a one-time
    // full sync for the collections kept before it was stored. No mtime
    // reset: nothing here is read from a tag.
    crate::migrate::Migration {
        name: "plugin-go-to",
        up: crate::members::add_go_to,
        rescan: false,
    },
    // Plugin rows stored with an empty album artist take the track artist,
    // the fallback new rows get in members::row_for. No mtime reset: plugin
    // rows have no file to re-read.
    crate::migrate::Migration {
        name: "plugin-album-artist",
        up: crate::members::backfill_album_artist,
        rescan: false,
    },
    // The file's standard comment, which the library column, the `comment:`
    // pin and the filter facet read. Empty rather than nullable, like the sort
    // names: no comment and an empty one mean the same thing. The mtime reset
    // comes with it for the tempo rung's reason: it's filled from file tags,
    // and without it the next scan skips unchanged files and it stays empty
    // forever.
    crate::migrate::Migration {
        name: "comment",
        up: |conn| {
            conn.execute_batch("ALTER TABLE tracks ADD COLUMN comment TEXT NOT NULL DEFAULT '';")
        },
        rescan: true,
    },
    // The month and day of the date tag, for the date column. Zero where the
    // tag stops at the year. The mtime reset is the comment rung's reason:
    // the parts come off file tags, and only a re-read fills them.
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
    // The first cut of the folder compilation rule, which settled without a
    // marker. Its work moved to the rung below; it stays so the ladder's
    // positions hold for a database that already ran it.
    crate::migrate::Migration {
        name: "folder-compilations",
        up: |_| Ok(()),
        rescan: false,
    },
    // Albums with no album artist tag whose tracks credit several artists in
    // one folder take "Various Artists", so a soundtrack stops splitting into
    // one album per artist. The marker lets a folder that stops qualifying
    // hand its rows their own artists back.
    //
    // A row the unmarked rung settled can't be told from a tagged "Various
    // Artists", so every such row is re-read on the next scan, which settles
    // it again with the marker. No full rescan: the rule reads stored columns.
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
    // Cue tracks read differently: a sheet naming no performer leaves the
    // artist to the image's tags, a file the sheet gives one track puts its
    // own tags first, and a track indexed under the next FILE belongs to
    // that file. Only cue rows are re-read, and a plain file some sheet now
    // claims re-cuts on the scan's own sheet check.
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
    // Linked recordings: the links table, and the two ids off the file's
    // tags that link tracks without being asked. The mtime reset is the
    // comment rung's reason.
    crate::migrate::Migration {
        name: "linked-recordings",
        up: crate::links::init_schema,
        rescan: true,
    },
];

pub fn init_schema(conn: &Connection) -> rusqlite::Result<()> {
    run_ladder(conn, MIGRATIONS)
}

/// Run `steps` with the library's rescan hook. Every caller in this crate goes
/// through here rather than [`crate::migrate::run`], which refuses a ladder
/// with flagged steps in it.
fn run_ladder(conn: &Connection, steps: &[crate::migrate::Migration]) -> rusqlite::Result<()> {
    crate::migrate::run_with_rescan(conn, steps, reset_mtimes)
}

/// The library's answer to a step that sets [`crate::migrate::Migration::rescan`].
/// mtime is half the scanner's change key, so zeroing it makes every row look
/// changed against the file it was read from, and the next scan reopens each
/// file and reads its tags again. Only local rows feed that key (see
/// [`local_files`]), so the reset means nothing to a remote row.
fn reset_mtimes(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch("UPDATE tracks SET mtime = 0;")
}

/// Run the ladder up to but not including the named rung, the shape of a
/// database written by the build before that step landed. For a test in
/// another module of this crate; the ones in this module use [`MIGRATIONS`]
/// directly.
#[cfg(test)]
pub(crate) fn run_ladder_before(conn: &Connection, name: &str) -> rusqlite::Result<()> {
    let rung = MIGRATIONS
        .iter()
        .position(|m| m.name == name)
        .unwrap_or_else(|| panic!("{name} is part of the ladder"));
    run_ladder(conn, &MIGRATIONS[..rung])
}

/// The baseline schema: the whole store as it stood before the version ladder,
/// probes and all, so any pre-versioning database converges to this shape on
/// its first run and stamps user_version 1. On a fresh database the CREATEs
/// build the current shape and the probe ALTERs are harmless no-ops. Do not add
/// new columns here; append a step to [`MIGRATIONS`] instead.
fn baseline(conn: &Connection) -> rusqlite::Result<()> {
    // Source-qualified identity per the components contract: local files are
    // the first source, streaming extensions add rows instead of migrations.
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
    // A library from before the album artist column: add it. The column is
    // filled from tags, so the step's rescan flag resets every mtime and the
    // next scan re-reads the files instead of skipping them as unchanged.
    let mut stmt =
        conn.prepare("SELECT 1 FROM pragma_table_info('tracks') WHERE name = 'album_artist'")?;
    if !stmt.exists([])? {
        conn.execute_batch("ALTER TABLE tracks ADD COLUMN album_artist TEXT NOT NULL DEFAULT '';")?;
    }
    // Same move for a library from before codec and bitrate.
    let mut stmt =
        conn.prepare("SELECT 1 FROM pragma_table_info('tracks') WHERE name = 'codec'")?;
    if !stmt.exists([])? {
        conn.execute_batch(
            "ALTER TABLE tracks ADD COLUMN codec TEXT NOT NULL DEFAULT '';
             ALTER TABLE tracks ADD COLUMN bitrate INTEGER NOT NULL DEFAULT 0;",
        )?;
    }
    // And for a library from before the disc number.
    let mut stmt =
        conn.prepare("SELECT 1 FROM pragma_table_info('tracks') WHERE name = 'disc_no'")?;
    if !stmt.exists([])? {
        conn.execute_batch("ALTER TABLE tracks ADD COLUMN disc_no INTEGER NOT NULL DEFAULT 0;")?;
    }
    // And for a library from before ratings. It's the app's own, never read
    // from tags, so it alone wouldn't owe a rescan.
    let mut stmt =
        conn.prepare("SELECT 1 FROM pragma_table_info('tracks') WHERE name = 'rating'")?;
    if !stmt.exists([])? {
        conn.execute_batch("ALTER TABLE tracks ADD COLUMN rating INTEGER NOT NULL DEFAULT 0;")?;
    }
    // And for a library from before the added timestamp: add it and
    // backfill every row to now, so tracks scanned in after the upgrade
    // sort newer while the existing catalog clusters at the upgrade time.
    // No mtime reset: the timestamp is the app's own, never read from tags.
    let mut stmt =
        conn.prepare("SELECT 1 FROM pragma_table_info('tracks') WHERE name = 'added'")?;
    if !stmt.exists([])? {
        conn.execute_batch(
            "ALTER TABLE tracks ADD COLUMN added INTEGER NOT NULL DEFAULT 0;
             UPDATE tracks SET added = CAST(strftime('%s', 'now') AS INTEGER);",
        )?;
    }
    // The listen events use the same database and schema setup (ADR 11).
    crate::listens::init_schema(conn)?;
    // Playlists share the database too (ADR 16).
    crate::playlists::init_schema(conn)?;
    Ok(())
}

pub fn count(conn: &Connection) -> rusqlite::Result<u64> {
    conn.query_row("SELECT COUNT(*) FROM tracks", [], |r| r.get::<_, i64>(0))
        .map(|n| n as u64)
}

/// The upsert's ReplayGain rule as one SQL condition, spelled into the
/// statement once per column it guards: the stored numbers are rox's own
/// measurement and the file being rescanned brought no gain to replace them
/// with, so the measurement stands. Tags always win where the file has any,
/// and a rescan that finds a tag-sourced gain gone still clears it: a stale
/// number would keep levelling a track by a measurement its file no longer
/// makes. The literal 1 is [`crate::replaygain::Source::Measured`]'s code,
/// which SQL can't reference; `measured_code_matches_the_sql` pins the two.
const KEEPS_MEASURED_GAIN: &str = "rg_source = 1
                    AND excluded.rg_track_gain IS NULL AND excluded.rg_album_gain IS NULL";

/// The same rule for the tempo column, on the same terms: the stored number
/// is rox's own estimate and the file being rescanned brought no tempo tag
/// to replace it with, so the estimate stands. A tag always wins, since the
/// file is the better authority on what it runs at, and a rescan that finds
/// a tag-sourced tempo gone clears it rather than keep a number the file no
/// longer claims. A refusal is kept on the same terms: rox listened and
/// found no beat, and a rescan that brought no tag has nothing to say
/// against that. The literals are [`crate::tempo::Source::Measured`]'s and
/// [`crate::tempo::Source::Refused`]'s codes, which SQL can't reference;
/// `measured_code_matches_the_sql` pins them.
const KEEPS_MEASURED_BPM: &str = "bpm_source IN (1, 2) AND excluded.bpm IS NULL";

/// Insert or refresh one batch of local rows inside a single transaction. An
/// existing (source, path, sub) row keeps its id, so projection db_ids stay
/// valid across a rescan. A re-read file's rating imports like any tag, except
/// a zero keeps the stored one: a rating the writer couldn't write into the
/// file (wav, read-only media) must not vanish because the file changed.
/// ReplayGain follows [`KEEPS_MEASURED_GAIN`]: tags overwrite anything,
/// including a measurement, and a measured row is the only kind kept through
/// a rescan that found no tags. The tempo follows [`KEEPS_MEASURED_BPM`],
/// which is the same rule over one column.
///
/// A row with a [`crate::CueSlice`] writes its span to `cue_tracks` beside
/// the track; a plain row drops any side row left over from when that key was
/// a cue track. Both are skipped outright where the library has no cue rows
/// at all, so a plain library pays one question per batch and nothing per row.
///
/// An album that gains a file it has no gain for loses its measurements, so
/// the next pass meters the record whole again; see [`grew_the_album`].
pub fn insert_batch(conn: &mut Connection, rows: &[TrackRow]) -> rusqlite::Result<()> {
    // The scan time stamps first-seen rows only: the conflict update below
    // leaves `added` alone, so a rescan of an unchanged or edited file keeps
    // the moment it entered the library.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    // Whether any span has to be written or cleared this batch. A library
    // with no cue sheets returns false once and skips the per-row side work.
    let spans_in_play = rows.iter().any(|r| r.cue.is_some()) || {
        conn.query_row("SELECT EXISTS (SELECT 1 FROM cue_tracks)", [], |r| {
            r.get::<_, i64>(0)
        })? == 1
    };
    // Whether any measurement is at stake this batch. A library nobody has
    // measured returns false once and skips the per-row question below, the
    // same deal as the cue check. It rides the `idx-tracks-rg-source` index,
    // which is the only reason it is cheap enough to ask per batch.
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
        // The upsert leaves no id behind on the conflict branch, so a row
        // that owes side work looks its id up. Only cue rows and the batches
        // that follow them ever get here.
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
        // Whether the library already holds this key, asked before the upsert
        // because after it the answer is always yes.
        let mut is_known = tx.prepare_cached(
            "SELECT EXISTS (SELECT 1 FROM tracks
                WHERE source = 'local' AND path = ?1 AND sub = ?2)",
        )?;
        // The albums this batch grows, collected as it goes and cleared once
        // at the end.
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
                // A key that used to be a cue track and is now a plain file
                // (its sheet was deleted) must not keep the old span.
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
                // Every album of the batch in one statement: the table has no
                // album index, so this reads it end to end, and a folder drop
                // that brings in a thousand records should not read it a
                // thousand times.
                //
                // Only rox's own numbers go, which the source filter is doing
                // rather than a comment: a tag-sourced row is the file's, and
                // clearing it would delete something no pass can put back. The
                // codes come off the enum, so there is nothing to keep in step
                // here the way `KEEPS_MEASURED_GAIN` has to.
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

/// How many albums one clearing statement names. SQLite takes far more
/// parameters than this, but the point of batching them is one read of the
/// table per statement rather than per album, and past a few hundred the
/// saving is already had.
const CLEAR_ALBUMS_AT_ONCE: usize = 256;

/// Whether a row arriving in the library is the kind that invalidates its
/// album's measurements, given that it turns out to be new.
///
/// An album gain is metered over the whole record at once, so a record that
/// grows after it was measured holds a figure for a different record than
/// the one on disk. Dropping the album's measured rows puts all of it back on
/// [`albums_missing_replaygain`], where the next pass meters it as a unit.
///
/// Three things keep that from firing where it would only do damage. A file
/// arriving with a track gain of its own is never on the work list, so
/// clearing for it would leave the album permanently short of a whole
/// measurement. A cue subsong isn't measured at all, for the same reason the
/// work list skips it: every track of a rip is one path. And a file with no
/// album tag is its own unit with no record to re-meter.
fn grew_the_album(r: &TrackRow) -> bool {
    r.sub == 0 && !r.album.is_empty() && r.replay_gain.track_db.is_none()
}

/// Drop cue side rows whose track is gone. The table declares ON DELETE
/// CASCADE, but SQLite leaves foreign keys off unless a connection asks for
/// them, and the tests open their own connections, so every delete path
/// sweeps rather than rely on a pragma one caller might not set. Orphans
/// would be worse than untidy: SQLite reuses rowids, so a fresh track could
/// otherwise inherit a dead one's span.
fn sweep_cue_orphans(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute(
        "DELETE FROM cue_tracks WHERE track_id NOT IN (SELECT id FROM tracks)",
        [],
    )?;
    Ok(())
}

/// Keep only these subsongs of one file and drop the rest, the scanner's cue
/// bookkeeping. An image a sheet claims keeps exactly the subs the sheet
/// still produces, which is also what retires the plain sub 0 row it had
/// before the sheet appeared; an image whose sheet is gone keeps only sub 0,
/// which retires the cue rows. Returns how many rows went.
pub fn retain_subs(conn: &Connection, path: &str, keep: &[u16]) -> rusqlite::Result<usize> {
    // No sub is negative, so the empty case deletes every row for the path
    // rather than build a `NOT IN ()` SQLite will not parse.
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

/// Which subsongs of which files are cue tracks right now, so a scan can tell
/// what a sheet used to produce from what it produces this pass. Keyed by
/// image path, subs ascending. Rows exist only for cue tracks, so this reads
/// nothing on a library of plain files.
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

/// Every cue track's span keyed by its track id, what the projection fills
/// its sparse span map from. One query over the side table, so a library
/// without cue sheets reads an empty result and allocates nothing.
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

/// The half-open path range holding exactly the files under `root`: from
/// the root plus a trailing separator up to the separator's successor
/// byte. SQLite compares TEXT bytewise, so the (source, path) index
/// serves range queries directly where a LIKE would not.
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

/// One scope's rollup: how many tracks and distinct albums it holds, what
/// its files weigh on disk, and how many folders hold them.
#[derive(Clone, Copy, Default)]
pub struct Stats {
    pub tracks: u64,
    pub albums: u64,
    pub bytes: u64,
    /// Distinct parent folders of the local tracks: what a recursive
    /// filesystem watch would spend its per-directory watches on, so the
    /// watch ceiling reasons in this. Intermediate folders that hold only
    /// folders are not counted; callers wanting the true watch cost should
    /// leave headroom for them.
    pub dirs: u64,
}

/// The rollup columns behind [`Stats`]. Albums are distinct
/// (album_artist, album) pairs joined on the unit separator so the pair
/// never collides across the boundary; untagged tracks (empty album)
/// count no album, and the CASE's NULL keeps them out of the DISTINCT.
/// Dirs are distinct parents of the local rows: the nested replace empties
/// the path of both separators, and rtrim with that set eats the tail back
/// to the last separator, leaving the folder prefix. Non-local rows have no
/// watchable folder, and the CASE's NULL keeps them out.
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

/// The whole library's rollup. Unknown rows aren't in the library, only the
/// history.
pub fn stats(conn: &Connection) -> rusqlite::Result<Stats> {
    conn.query_row(
        &format!("SELECT {STATS_COLUMNS} FROM tracks WHERE source <> 'unknown'"),
        [],
        stats_row,
    )
}

/// The rollup for the local tracks under one folder.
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

/// The rollup for every row one source filed, a Subsonic server's the way
/// [`stats_under`] is a folder's. Its `dirs` is zero: the column counts
/// local folders only, and a server has none to watch.
pub fn stats_for_source(conn: &Connection, source: &str) -> rusqlite::Result<Stats> {
    conn.query_row(
        &format!("SELECT {STATS_COLUMNS} FROM tracks WHERE source = ?1"),
        [source],
        stats_row,
    )
}

/// The library's ReplayGain coverage split three ways. Every track counts in
/// exactly one bucket, so the three sum to the track count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GainCoverage {
    /// Tracks levelled by numbers from their own file.
    pub tagged: u64,
    /// Tracks levelled by numbers rox measured.
    pub measured: u64,
    /// Tracks with no gain from either source. These play unlevelled, and
    /// they're the work a measurement pass has left.
    pub missing: u64,
}

impl GainCoverage {
    /// Every track counted, whatever its source.
    pub fn total(self) -> u64 {
        self.tagged + self.measured + self.missing
    }

    /// Tracks with something to level by, whichever source wrote it. The
    /// honest answer to what turning leveling on will actually do.
    pub fn covered(self) -> u64 {
        self.tagged + self.measured
    }
}

/// The three-way coverage split, for a UI that distinguishes what a tagger
/// wrote from what rox measured. A row counts as covered on either gain,
/// since the peaks bound a gain rather than being one, and a row marked
/// measured that somehow holds no gain counts as missing: the marker never
/// invents a number to level by.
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

/// The library's tempo coverage split four ways, the [`GainCoverage`] shape
/// over the bpm column with one more bucket. Every track counts in exactly
/// one, so the four sum to the track count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BpmCoverage {
    /// Tracks whose own file said what they run at.
    pub tagged: u64,
    /// Tracks rox estimated from the audio.
    pub measured: u64,
    /// Tracks rox listened to and found no beat in, marked
    /// [`crate::tempo::Source::Refused`]. Not work: a pass leaves them alone
    /// unless it's asked to retry them.
    pub refused: u64,
    /// Tracks with no tempo from either source that nothing has listened to
    /// yet. These are the work an analysis pass has left.
    pub missing: u64,
}

impl BpmCoverage {
    /// Every track counted, whatever its source, the refused ones included:
    /// they were scanned like the rest, they just have nothing to show.
    pub fn total(self) -> u64 {
        self.tagged + self.measured + self.refused + self.missing
    }

    /// Tracks with a tempo at all, whichever source wrote it.
    pub fn covered(self) -> u64 {
        self.tagged + self.measured
    }
}

/// The four-way tempo split, for a UI that distinguishes what a tagger
/// wrote from what rox estimated, and what rox gave up on from what it
/// hasn't reached. A row marked measured that somehow holds no tempo counts
/// as missing: the marker never invents a number. The literal 2 is
/// [`crate::tempo::Source::Refused`]'s code, pinned beside the others.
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

/// The filename extensions the tag writer has a path for, lowercased and
/// without their dot. Mirrors the format matrix in
/// [`crate::writer::file_type`], which is the source of truth: that matcher
/// admits MPEG, FLAC and MP4, and these are the extensions those three
/// containers arrive under. `writable_extensions_match_the_writer` fails if
/// the two ever drift.
///
/// An extension is a guess about a container, not a promise about a file.
/// The writer probes the bytes, and it turns one shape down that no
/// extension can show: a fragmented MP4 whose fragments sit at absolute
/// file offsets is refused at write time even though `.m4a` is on this
/// list. A count built from here reads as "formats rox has a writer for",
/// not "files rox will definitely retag".
pub const WRITABLE_EXTENSIONS: &[&str] = &["flac", "m4a", "m4b", "mp3", "mp4"];

/// A path's lowered filename extension, in SQL. SQLite has no suffix
/// function, so this leans on `rtrim`'s character-set form: `replace(path,
/// '.', '')` is the path's characters minus the dot, and trimming those off
/// the right stops at the last dot, so what's left is the head through that
/// dot and `substr` past it is the extension.
///
/// Two shapes come back empty rather than wrong: a path with no dot at all
/// (the trim eats everything, and the tail comes back as the whole path),
/// and a dot that turns out to be in a directory name rather than the
/// filename (the tail still holds a separator). Both read as "no extension",
/// which is what they are.
const EXT_EXPR: &str = "CASE WHEN tail = path OR instr(tail, '/') > 0 OR instr(tail, '\\') > 0
                             THEN '' ELSE lower(tail) END";

/// The subquery the two extension readouts share: every local track with the
/// candidate tail [`EXT_EXPR`] then judges, `id` carried along for the
/// caller that wants rows rather than counts.
const EXT_ROWS: &str =
    "SELECT id, path, substr(path, length(rtrim(path, replace(path, '.', ''))) + 1)
                        AS tail FROM tracks WHERE source = 'local'";

/// Whether [`WRITABLE_EXTENSIONS`] claims this extension, which arrives
/// lowered from [`extension_breakdown`].
pub fn extension_writable(ext: &str) -> bool {
    WRITABLE_EXTENSIONS.contains(&ext)
}

/// How many local tracks sit in each container, keyed by lowered extension
/// with the empty string for the files that carry none. A full scan of the
/// path column, so it belongs on a background connection rather than the
/// UI-side one.
pub fn extension_breakdown(conn: &Connection) -> rusqlite::Result<Vec<(String, u64)>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {EXT_EXPR} AS ext, COUNT(*) FROM ({EXT_ROWS}) GROUP BY ext"
    ))?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)? as u64))
    })?;
    rows.collect()
}

/// The ids of local tracks whose extension the writer has no path for, up to
/// `limit`. The health window narrows the library view to these, and a pinned
/// id list is matched row by row, so the caller caps what it asks for.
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

/// Where the library database's bytes went, one bucket per thing somebody
/// reading a storage page would recognize. Each bucket includes its tables'
/// own pages plus the pages of every index over them, so a bucket's number is
/// what dropping the thing it names would give back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Storage {
    /// The catalog itself: `tracks` and the cue spans beside it.
    pub catalog: u64,
    /// The acoustic vectors. On a library the analysis pass has been through
    /// this is most of the file, a couple of kilobytes a track against a few
    /// hundred bytes of tags.
    pub acoustic: u64,
    /// Playlists and their members.
    pub playlists: u64,
    /// The play history.
    pub history: u64,
    /// The library's genre opinions.
    pub genres: u64,
    /// SQLite's own schema table and anything no bucket above claims, so a
    /// table added by a later migration still counts toward the total rather
    /// than going missing until this list learns its name.
    pub other: u64,
    /// Pages the file holds and nothing uses, the space a VACUUM would hand
    /// back to the filesystem. A big delete ends up here rather than
    /// shrinking the file: this database has auto_vacuum off and nothing
    /// vacuums it on a schedule.
    pub free: u64,
}

impl Storage {
    /// What the tables are actually using, free pages left out.
    pub fn used(self) -> u64 {
        self.catalog + self.acoustic + self.playlists + self.history + self.genres + self.other
    }

    /// Every page the file holds, used or not, which is its size on disk
    /// give or take whatever the WAL has yet to check in.
    pub fn total(self) -> u64 {
        self.used() + self.free
    }
}

/// What each part of the database occupies, off SQLite's own page
/// accounting rather than an estimate from row counts.
///
/// `dbstat` is a virtual table over the btrees, a row per table and per
/// index with the pages it holds; the bundled build compiles it in. Index
/// ownership comes off `sqlite_master` rather than a list of names here, so
/// an index a later migration adds counts against its table without this
/// function ever hearing about it.
///
/// It scans every page, which is around a tenth of a second on a library
/// database of a couple hundred megabytes.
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

/// One album's worth of work for the measurement pass: the files under it
/// with no track gain, grouped so an album gain can be measured over
/// the album as a unit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AlbumToMeasure {
    /// The album's queue group id, the same (album artist, album) hash the
    /// player splices albums by. None for tracks with no album tag, which
    /// come back one entry per file: an untagged file is its own unit and
    /// has no album to average over.
    pub group: Option<u64>,
    pub album_artist: String,
    pub album: String,
    /// The untagged files, in disc and track order so a pass that reports
    /// progress steps through the album the way it plays.
    pub paths: Vec<String>,
    /// How many local tracks the album holds in all, the tagged ones
    /// included. An album gain only means something measured over the whole
    /// album, so a caller with fewer paths than this measures track gains
    /// and leaves the album figures to the files that already have them.
    pub total: usize,
}

/// Every local track with no track gain from either source, grouped into the
/// albums a measurement pass would take one at a time. Ordered by album, then
/// by disc and track within it, so the work comes back in a stable order run
/// to run. A track with only an album gain still counts as missing: album
/// mode has something to level it by, track mode is only borrowing.
///
/// Cue tracks are left out. The pass works in paths, and every track of a
/// whole-disc rip is the same path, so it would measure one image over and
/// over and then write each result onto all of them.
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
        // An untagged file groups with nobody, so it becomes its own entry
        // of one rather than pooling with every other album-less track.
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

/// Write one measurement pass's numbers onto the rows it measured, marked as
/// rox's own so a later rescan knows not to clear them. One transaction for
/// the batch, which is how the pass writes an album: every file in it gets the
/// album figures alongside its own track ones.
///
/// A None field leaves its column alone, so a pass that measured only track
/// gains doesn't wipe an album gain the files already had. Rows that
/// picked up a track gain from tags since [`albums_missing_replaygain`] listed
/// them are skipped: tags win over a measurement that lost the race. Returns
/// how many rows actually took the write.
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

/// One track the tempo pass has yet to describe, what [`bpm_missing`] hands
/// back a list of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BpmToMeasure {
    pub id: i64,
    pub path: String,
    /// How long the track runs, so a pass can size its analysis window
    /// without opening the file to ask.
    pub duration_ms: u32,
    /// Which slice of the file this track is: 0 for a file that is its own
    /// track, higher for a cue subsong. The estimate is per track either
    /// way; what the sub is for is a pass saving to tags, which a shared
    /// file can't take.
    pub sub: u16,
}

/// Every local track with no tempo from either source, in id order. What an
/// analysis pass draws its work from.
///
/// Tracks a pass already listened to and refused stay off the list unless
/// `retry_refused` says otherwise: a beat the estimator couldn't call last
/// time is the beat it can't call this time, and a library with a classical
/// shelf would otherwise decode the whole shelf on every press. The retry is
/// for an estimator that has since improved, which is a decision the caller
/// makes on purpose.
///
/// Zero-duration rows are skipped, and streaming sources with them: the pass
/// opens a path with a decoder, and a row claiming no running time has
/// nothing to count beats over. Cue subsongs are in the list, unlike the
/// ReplayGain work list: a span of an image decodes fine and runs at its own
/// tempo, where an album gain measured per path would be measured once and
/// written onto every track of the disc.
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

/// Mark tracks an analysis pass listened to and found no tempo in, so the
/// next pass leaves them alone (see [`bpm_missing`]). Only rows still
/// holding NULL take the mark: one that picked up a tag or a measurement
/// since the work list was built keeps what it has. Returns how many rows
/// took it.
///
/// No embeddings write is noted, unlike [`set_measured_bpm`]: nothing the
/// acoustic side reads back has changed, since a refused row's tempo was
/// missing before and is missing still.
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

/// Write one analysis pass's tempos onto the tracks it measured, marked as
/// rox's own so a later rescan knows not to clear them. One transaction for
/// the batch, the way [`set_measured_replaygain`] writes an album.
///
/// A row that picked up a tempo tag since [`bpm_missing`] listed it is
/// skipped: the file's own number wins over an estimate that lost the race.
/// Returns how many rows actually took the write.
///
/// Each write is counted against the embeddings write counter, since the
/// acoustic side reads the tempo back as part of what it describes a track
/// by, and a cache built before this pass ran would otherwise keep serving
/// the old numbers.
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

/// Forget every tempo rox measured, putting those tracks back on
/// [`bpm_missing`]'s list. Tag-sourced numbers stay: they're the files' own
/// claim, not an estimate there's any point redoing. Returns how many rows
/// went back on the list.
///
/// This exists because the estimator improves. A pass only ever works rows
/// with nothing on them, so a number a worse estimator wrote would otherwise
/// stand forever, and there is nothing in a stored 100 that says a better
/// pass would have called it 200.
///
/// The cleared rows read back exactly like rows nobody measured, NULL in
/// both columns, which is the shape the work list and the coverage split
/// already understand.
pub fn clear_measured_bpm(conn: &Connection) -> rusqlite::Result<usize> {
    // Refusals go with the measurements: both are the pass's own verdicts,
    // and the clear exists so an improved pass can have another go at
    // everything the old one decided.
    let cleared = conn.execute(
        "UPDATE tracks SET bpm = NULL, bpm_source = NULL
         WHERE source = 'local' AND bpm_source IN (?1, ?2)",
        [
            crate::tempo::Source::Measured.code(),
            crate::tempo::Source::Refused.code(),
        ],
    )?;
    // One bump, not one per row: the acoustic cache only asks whether the
    // counter moved, and it reads the tempos back, so a clear invalidates it
    // the same way a measurement does.
    if cleared > 0 {
        crate::embeddings::note_write(conn);
    }
    Ok(cleared)
}

/// Every local file the library holds, each with the lowest subsong number
/// on it: 0 for a file that is its own track, 1 for a cue image whose tracks
/// are all spans inside it. One row per path rather than per track, which is
/// what a caller working on files rather than tracks wants.
pub fn local_paths(conn: &Connection) -> rusqlite::Result<Vec<(String, u16)>> {
    let mut stmt = conn.prepare(
        "SELECT path, MIN(sub) FROM tracks WHERE source = 'local' GROUP BY path ORDER BY path",
    )?;
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as u16)))?;
    rows.collect()
}

/// Every row with numbers rox measured itself, for [`crate::bake`].
///
/// Tag-sourced rows are left out: those values came off the file's own tags,
/// so writing them back would be a rewrite that changes nothing. Peaks alone
/// don't qualify either: a row with no gain has nothing to level by, and four
/// tags saying so isn't worth a file rewrite.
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

/// Every row with a tempo rox measured itself, for [`crate::bake`]. A
/// tag-sourced tempo came off the file already, and a refused row has none.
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

/// Drop every local track under one folder, for when it leaves the
/// library. The files themselves are untouched.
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

/// Drop the row for one path and, if it was a directory, every row beneath
/// it, for a file or folder the watcher saw deleted. This is the delete that
/// never walks the disk: the vanished path is already the range, so a removed
/// artist folder is one bytewise sweep over the index, not a rescan of what
/// is left. Returns the number of rows removed.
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

/// Move the row for one path and, if it was a directory, every row beneath
/// it, for a file or folder the watcher saw renamed. Ids stay put, so the
/// `added` timestamp, the db-only rating, and the playlist and listen joins
/// all stay with the row instead of dying with the old path and starting
/// fresh on the new one. Like the delete, this never walks the disk: the old
/// path is already the range, so a renamed artist folder is one bytewise
/// prefix rewrite over the index. Returns the number of rows moved.
pub fn rename_within(conn: &mut Connection, from: &Path, to: &Path) -> rusqlite::Result<usize> {
    let from_exact = from.to_string_lossy().into_owned();
    let to_exact = to.to_string_lossy().into_owned();
    let (lo, hi) = path_range(from);
    // The rows to move: the exact path and its subtree, collected first so the
    // rewrite runs off a plain list, not a live cursor over the table.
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
            // Swap the `from` prefix for `to`, bytewise; the exact-path row
            // has no suffix, a subtree row keeps its remainder under the new
            // root.
            let rest = &old[from_exact.len()..];
            let new = format!("{to_exact}{rest}");
            upd.execute(rusqlite::params![id, new])?;
        }
    }
    tx.commit()?;
    Ok(moving.len())
}

/// Drop the local rows under `root` whose path is not in `present`, the files
/// the walk actually found on disk. This is the rescan's delete half: a file
/// removed from disk loses its row so the rebuilt projection drops it. Rows
/// outside `root` are untouched, so scanning one folder never prunes
/// another's. The listen history and playlist entries keep their own snapshot
/// columns and only lose the join back to the track, by design. Returns the
/// number of rows removed.
///
/// `present` is the walk's own list, sorted by each path's
/// `to_string_lossy` form, and it is searched rather than copied into a set:
/// a second owned string per path is a gigabyte and a half at ten million
/// files, and the walk already has to hold the list anyway. The lossy string
/// is what keys a stored row too, so a path that isn't valid UTF-8 compares
/// the same on both sides.
pub fn prune_missing(
    conn: &mut Connection,
    root: &Path,
    present: &[PathBuf],
) -> rusqlite::Result<usize> {
    let (lo, hi) = path_range(root);
    // The stored paths under root the walk didn't find. Collected first so
    // the delete runs off a plain list, not a live cursor over the table.
    let gone: Vec<String> = {
        // DISTINCT because one file can hold several rows: a cue image is one
        // path per track of the disc, and the delete below is path-wide, so
        // the vanished file should be named once.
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
        // A gone image takes every subsong of it, which is right for a
        // whole-disc rip that lost its file.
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

/// Whether the walk found this stored path, over the sorted list
/// [`prune_missing`] takes. The comparison is on the same lossy string a row
/// is keyed with, which is also the order the list is sorted in, so the
/// search and the sort agree.
fn walked(present: &[PathBuf], path: &str) -> bool {
    present
        .binary_search_by(|walked| walked.to_string_lossy().as_ref().cmp(path))
        .is_ok()
}

/// Every local path with its (mtime, size), so a rescan can skip files that
/// have not changed without reading their tags.
pub fn local_files(conn: &Connection) -> rusqlite::Result<HashMap<String, (i64, u64)>> {
    let mut stmt = conn.prepare("SELECT path, mtime, size FROM tracks WHERE source = 'local'")?;
    let mut rows = stmt.query([])?;
    let mut out = HashMap::new();
    while let Some(row) = rows.next()? {
        out.insert(row.get(0)?, (row.get(1)?, row.get::<_, i64>(2)? as u64));
    }
    Ok(out)
}

/// The deepest directory holding every local track, for recovering the scan
/// root from a library indexed before anything recorded it. None on an
/// empty library.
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

/// Apply one file's committed tag changes to its row, so the projection
/// can reload the edit without a rescan. Only the columns the library
/// projects move; composer and custom fields have no column and fall
/// through. The stored mtime stays put: the write already
/// bumped the file's, so the next rescan re-reads it and squares the
/// row with the tag wholesale.
pub fn apply_changes(
    conn: &Connection,
    id: i64,
    changes: &[crate::writer::Change],
) -> rusqlite::Result<()> {
    use crate::writer::Field;
    // The leading digits of a tag value: a "5/12" track fraction reduces to
    // the number the column holds, the scanner's read of the same tag.
    fn leading(value: &str) -> i64 {
        let digits: String = value.chars().take_while(|c| c.is_ascii_digit()).collect();
        // The projection reads these columns back as u16; saturate so an
        // oversized value cannot truncate to garbage.
        digits.parse().unwrap_or(0).min(i64::from(u16::MAX))
    }
    for change in changes {
        let value = change.value.as_deref().unwrap_or("");
        // The scanner trims a comment; a patch that didn't would disagree with
        // the next rescan.
        let value = if change.field == Field::Comment {
            value.trim()
        } else {
            value
        };
        // The rating uses the writer's 0-10 display number, not the
        // column's 0-100; a cleared or unparseable one becomes unrated.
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
            // A cleared album artist falls back to the track artist, the
            // scanner's grouping rule, and the sort name comes with it:
            // the old album_artist_sort sorted a name the row no longer
            // carries.
            conn.execute(
                "UPDATE tracks SET album_artist = artist, album_artist_sort = artist_sort, \
                 album_artist_settled = 0 WHERE id = ?1",
                rusqlite::params![id],
            )?;
        } else if column == "album_artist" {
            // A typed album artist is a tag, never the compilation rule's.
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

/// One track's rating onto its row: the app's 0-100 scale, 0 unrated.
/// Ratings are kept in the library alone, never in the file's tags, so this
/// touches no mtime and owes no rescan.
pub fn set_rating(conn: &Connection, id: i64, rating: u8) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE tracks SET rating = ?2 WHERE id = ?1",
        rusqlite::params![id, rating],
    )?;
    Ok(())
}

/// Resolve projection db_ids back to playable paths, in the order given.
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

/// The same lookup keyed by id, for a caller resolving a whole list at
/// once. [`paths_for`] drops ids it can't find, which is fine when the
/// paths are all that's wanted and wrong when each one has to stay matched
/// to the row it came from; a map records which id a path belongs to and
/// leaves a pruned row without one. A smart playlist materializes through
/// this, so the cost is one statement per refresh rather than per track.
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

/// Where each of these rows plays from: the path for a local one, the
/// source's stored URL for a remote one, and the key for a plugin's, which
/// stores no URL. This is the playback resolve hop, the one [`paths_for`]
/// used to be before a path stopped being the only answer. Ids the library
/// no longer holds are dropped, same as there.
///
/// The headers a remote request needs aren't here and never were in the
/// database: they're per-session credentials, so the caller fills them in
/// from the live source before handing the locator to the engine.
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
            // An Unknown row has nothing to play; it drops like a missing id.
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
                    // A remote row's path is the source's own id, and the
                    // container it serves is whatever the transport reads
                    // off Content-Type.
                    hint: String::new(),
                    live: live != 0,
                })
            });
        }
    }

    Ok(out)
}

/// Insert or refresh one batch of rows belonging to one non-local source.
/// The transaction shape and the conflict key are [`insert_batch`]'s, with
/// `source` bound rather than left to the column default, and without the
/// scanner's business: no cue side rows, no ReplayGain keep rule, since a
/// source hands back a catalog rather than files rox measured.
///
/// `added` stamps a first-seen row and is left alone on a refresh, so a
/// sync that runs nightly doesn't keep resetting when a track joined the
/// library.
pub fn upsert_source_rows(
    conn: &mut Connection,
    source: &str,
    rows: &[TrackRow],
) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    upsert_source_rows_in(&tx, source, rows)?;
    tx.commit()
}

/// [`upsert_source_rows`] inside a transaction the caller already holds, for
/// a write that has to land or fail together with the rows. Opens and
/// commits nothing.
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

/// Drop every row of one source whose path isn't in `keep`, and answer how
/// many went. This is how a sync reconciles: the source lists what it still
/// has, and what it no longer lists stops existing here. Scoped to
/// `source`, so no sync can reach a local row or another server's.
pub fn prune_source(
    conn: &mut Connection,
    source: &str,
    keep: &std::collections::HashSet<String>,
) -> rusqlite::Result<usize> {
    let tx = conn.transaction()?;
    let mut gone = 0;
    {
        // Read the paths first rather than writing a NOT IN over the whole
        // keep set: a catalog of a hundred thousand tracks would blow past
        // SQLite's bound-parameter ceiling, and this stays one statement
        // either way.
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

/// Every source the library holds rows for, with how many rows each one
/// has, ordered by name so the list doesn't reshuffle between reads. What
/// the settings page shows and what a library facet would filter on.
pub fn sources(conn: &Connection) -> rusqlite::Result<Vec<(String, usize)>> {
    let mut stmt =
        conn.prepare("SELECT source, COUNT(*) FROM tracks GROUP BY source ORDER BY source")?;

    let rows = stmt.query_map([], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as usize))
    })?;

    rows.collect()
}

/// Every local track's id, artist, and title, for a caller matching outside
/// names against the library. One pass over the table: the loved-tracks
/// import folds this into its own lookup and does thousands of lookups
/// against it, which would be a query each the other way around.
///
/// A track whose album artist differs comes back a second time under it. A
/// guest goes into the artist tag ("Lord Huron, Allison Ponthier") while a
/// service credits the song to the album artist alone.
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

/// Resolve track ids to the artist and title an online service names them
/// by, skipping ids the library no longer holds. A track missing either tag
/// is skipped too: nothing downstream can name it, so an empty pair would
/// only travel to be thrown away.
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

/// What the player reads off a row before handing the path to the engine,
/// which knows nothing but paths: the album group boundaries are decided by
/// (ADR 17) and the ReplayGain the source is levelled with (ADR 19).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct QueueMeta {
    /// The library row this path resolved to, None for a file from outside
    /// the library. Continuation (ADR 17) keeps these so it can tell a
    /// provider what the session has already played, and it comes back from
    /// this lookup rather than its own so queueing a track costs one query
    /// instead of two.
    pub id: Option<i64>,
    pub group: Option<u64>,
    pub replay_gain: crate::replaygain::ReplayGain,
    /// The slice of the file to play, for a cue track; None for a plain
    /// file, which plays whole. Only [`queue_meta_for_key`] can fill this,
    /// since a span belongs to a (path, sub) pair rather than a path.
    pub span: Option<crate::cue::Span>,
}

/// Resolve a playable path to its [`QueueMeta`]. Everything defaults when
/// the path is not in the library, which plays as ungrouped and untagged:
/// a file dropped on the player from outside still plays, it just has
/// nothing to level or splice by. The group is None for a track with no
/// album tag too, since ungrouped entries never claim album adjacency.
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

/// The same for a full (source, path, sub) key, the subsong-aware lookup: a
/// plain file asks with sub 0 and gets exactly what [`queue_meta_for_path`]
/// answers, a cue track asks with its number and gets the span to play
/// besides. An unknown key defaults the same way, so a file from outside the
/// library still plays.
///
/// The source is a parameter rather than a literal in the SQL because a path
/// string stopped being an identity: a source's own ids can collide with a
/// path on disk, and a lookup that silently meant "local" would answer with
/// the wrong row the first time they did.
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

/// The playable key for a library id, the reverse of
/// [`queue_meta_for_key`]: source, path and sub straight off the row. What
/// turns an id handed back by a background task (a continuation pick, say)
/// into something the player can queue. None for an id no longer in the
/// library.
///
/// No source filter: an id is unique across the whole table, so scoping to
/// local would only mean a remote pick came back as if it had been pruned.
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

/// Every local track id in the canonical browse order, the same one
/// [`crate::listens::never_played`] reads in: album artist, album, disc,
/// track. What a continuation provider (ADR 17) draws its pool from.
///
/// The whole column rather than a page, because the providers that want it
/// want all of it: resuming a browse order has to find where the session got
/// to, and tiering by history has to weigh every candidate before it picks.
/// It's eight bytes a track off an index-ordered scan, so a hundred-thousand
/// track library is under a megabyte and a fraction of what one batch of
/// scoring already costs.
pub fn all_ids(conn: &Connection) -> rusqlite::Result<Vec<i64>> {
    let mut stmt = conn.prepare_cached(
        "SELECT id FROM tracks WHERE source = 'local'
         ORDER BY album_artist, album, disc_no, track_no, title",
    )?;
    let rows = stmt.query_map([], |row| row.get(0))?;
    rows.collect()
}

/// Every local track id, cut into albums: [`all_ids`]' order, split wherever
/// the album artist or the album changes. A track with no album is a run of
/// its own, matching [`crate::hash::album_group`], which won't merge them.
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

/// Resolve a playable path to its track id, for marking the playing row.
/// Ok(None) when the path is not in the library. The source is a parameter
/// for [`queue_meta_for_key`]'s reason: a path alone no longer names a row.
pub fn id_for_path(conn: &Connection, source: &str, path: &str) -> rusqlite::Result<Option<i64>> {
    let mut stmt = conn.prepare_cached("SELECT id FROM tracks WHERE source = ?1 AND path = ?2")?;
    let mut rows = stmt.query([source, path])?;
    match rows.next()? {
        Some(row) => Ok(Some(row.get(0)?)),
        None => Ok(None),
    }
}

/// The display tags for one track, what a path-keyed lookup returns.
pub struct TrackMeta {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub track_no: u16,
    /// The album grouping and column metadata, for the queue's headings and
    /// columns; the other callers read only the tags above.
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

/// Resolve a playable path back to its tags, for showing what is playing.
/// Ok(None) when the path is not in the library. Source-scoped, so a remote
/// row whose id happens to read like a path can't answer for a file.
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

/// Resolve a path to its track id and tags in one query, for callers that want
/// both. Ok(None) when the path is not in the library. Saves the round trip of
/// calling [`id_for_path`] and [`meta_for_path`] back to back on the same path.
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

/// One row of the projection load, borrowed straight off the statement.
/// The strings point into SQLite's own buffer for the length of the sink
/// call, so a sink that keeps one copies it; the projection interns or
/// arena-copies every string it takes, so nothing does.
///
/// The field order matches the SELECT in [`scan_range`]: the tags with the
/// sort names beside them, then the codec and stream numbers, the rating and scan time, the two ReplayGain
/// figures, the tempo and where it came from, the subsong number, and last the
/// comment.
/// The path is selected so the projection can derive each track's folder, the
/// source and sub so it can build a TrackKey. Spans aren't: they're sparse,
/// and the projection fills them from [`cue_spans`].
pub struct ScanRow<'a> {
    pub id: i64,
    /// Which source the row belongs to, "local" for a file on disk. Selected
    /// because a path alone stopped being an identity: two sources can hand
    /// back the same string for different music.
    pub source: &'a str,
    pub path: &'a str,
    pub title: &'a str,
    pub artist: &'a str,
    pub album_artist: &'a str,
    pub album: &'a str,
    /// The four sort names, empty where the file's tags carried none.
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
    /// The row's tempo in beats a minute, None where nothing has filled it.
    pub bpm: Option<f32>,
    /// Which of the two filled it. Reads as `Tags` on a row with no tempo
    /// at all, which is the reading nothing acts on.
    pub bpm_source: crate::tempo::Source,
    pub sub: u16,
    pub comment: &'a str,
}

/// Stream the projection columns for one rowid range, in id order, one
/// [`ScanRow`] per row. Unknown rows ([`crate::unknown`]) stay out: only the
/// history reads them, through SQL, and no projection walk should meet one.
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

/// The same columns [`scan_range`] streams, for a handful of ids picked out
/// by name rather than a whole rowid range. This is what an incremental
/// projection patch reads: a watch batch touched twenty files, so the rows to
/// re-read are twenty point lookups on the primary key, not a scan of the
/// table.
///
/// Each id goes through [`scan_range`] as a range of one, which looks like a
/// trick and is a deliberate one: the column list and the per-column
/// extraction stay written down in exactly one place, so a column added to
/// the projection can't land in the full load and miss the patch. An id with
/// no row is silently absent, which is how the caller learns a file it
/// expected is gone.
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

/// The track ids sitting at exactly these paths, cue tracks included. A cue
/// sheet is not a track path, so a sheet that changed is matched through the
/// side table's `cue_path` as well: editing a .cue re-cuts the image beside
/// it, and the rows that change are the image's, under a path the caller
/// never saw an event for.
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

/// The track ids [`remove_subtree`] would delete for this path: the exact
/// row and everything beneath it. Read before the delete, so the projection
/// knows which rows to tombstone once the rows themselves are gone.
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

/// The play count and cue span for a handful of ids, the two columns a
/// freshly appended projection row can't read off its own `tracks` row.
/// [`crate::listens::counts`] and [`cue_spans`] answer the same questions for
/// the whole library at load; a patch only wants the rows it touched, and a
/// full aggregate per watch batch would put the library's size back into work
/// that is supposed to be proportional to what changed.
///
/// A linked track counts its whole group's listens, as
/// [`crate::links::fold_counts`] does for the full load.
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

/// The cue spans for a handful of ids, the sparse half of the same problem.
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
mod tests {
    use super::*;

    fn row(path: &str, album_artist: &str, album: &str, size: u64) -> TrackRow {
        TrackRow {
            remote_url: String::new(),
            remote_live: false,
            title_sort: String::new(),
            artist_sort: String::new(),
            album_artist_sort: String::new(),
            album_sort: String::new(),
            sub: 0,
            cue: None,
            path: path.into(),
            title: String::new(),
            artist: String::new(),
            album_artist: album_artist.into(),
            album: album.into(),
            genre: String::new(),
            comment: String::new(),
            recording_id: String::new(),
            isrc: String::new(),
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
            size,
            mtime: 0,
        }
    }

    /// One track of a cue rip: the image path with a subsong number and the
    /// span that goes in the side table.
    fn cue_row(path: &str, sub: u16, start_ms: u32, end_ms: Option<u32>) -> TrackRow {
        TrackRow {
            sub,
            track_no: sub,
            cue: Some(crate::CueSlice {
                cue_path: "/m/Album/disc.cue".into(),
                span: crate::cue::Span { start_ms, end_ms },
            }),
            ..row(path, "X", "Album", 100)
        }
    }

    #[test]
    fn baseline_converges_an_old_database_and_stamps_the_version() {
        // A tracks table from before the version ladder: the earliest shape,
        // missing album_artist and every column added since, and sitting at
        // user_version 0 the way any pre-versioning file does.
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE tracks (
                id          INTEGER PRIMARY KEY,
                source      TEXT NOT NULL DEFAULT 'local',
                path        TEXT NOT NULL,
                title       TEXT NOT NULL,
                artist      TEXT NOT NULL,
                album       TEXT NOT NULL,
                genre       TEXT NOT NULL,
                year        INTEGER NOT NULL,
                track_no    INTEGER NOT NULL,
                duration_ms INTEGER NOT NULL,
                size        INTEGER NOT NULL,
                mtime       INTEGER NOT NULL,
                UNIQUE (source, path)
            );
            INSERT INTO tracks (path, title, artist, album, genre, year, track_no,
                duration_ms, size, mtime)
                VALUES ('/m/1.mp3', 'One', 'A', 'First', 'rock', 0, 1, 0, 10, 5);",
        )
        .unwrap();

        init_schema(&conn).unwrap();

        // Every column the baseline probes for is present now, the pre-existing
        // row survived, and the file is stamped at the head of the ladder.
        let (album_artist, added, mtime): (String, i64, i64) = conn
            .query_row(
                "SELECT album_artist, added, mtime FROM tracks WHERE path = '/m/1.mp3'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(album_artist, "", "the new album_artist column reads empty");
        assert!(added > 0, "the added backfill stamped the old row");
        assert_eq!(
            mtime, 0,
            "the old row is owed a re-read for its new tag columns"
        );
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        // The head of the ladder, whatever its length: a new rung raises
        // this on its own rather than failing an unrelated test.
        assert_eq!(version, MIGRATIONS.len() as i64);

        // A second open is a no-op: the baseline never re-probes a stamped file.
        init_schema(&conn).unwrap();
        assert_eq!(count(&conn).unwrap(), 1);
    }

    /// The snapshot-paths step backfills the new path columns from the live
    /// catalog, so playlists and history made before the column get the
    /// reattach key without a re-add.
    #[test]
    fn snapshot_paths_backfill_from_the_live_catalog() {
        let conn = Connection::open_in_memory().unwrap();
        // Stop the ladder at the baseline: the pre-step-2 shape, member and
        // listen tables without a path column.
        run_ladder(&conn, &MIGRATIONS[..1]).unwrap();
        // Written as plain SQL against the baseline's own columns, not
        // through insert_batch: that write path targets the head of the
        // ladder, so it would need columns this fixture deliberately
        // stops short of.
        conn.execute(
            "INSERT INTO tracks (path, title, artist, album_artist, album, genre, year,
                track_no, duration_ms, size, mtime)
             VALUES ('/m/a/1.mp3', '', 'X', 'X', 'Album', '', 0, 1, 0, 100, 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO playlists (name, created, updated) VALUES ('Mix', 1, 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO playlist_tracks (playlist_id, track_id, position, title, artist, album)
             VALUES (1, 1, 0, '', 'X', 'Album')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO listens (track_id, played_at, title, artist, album, genre)
             VALUES (1, 100, '', 'X', 'Album', '')",
            [],
        )
        .unwrap();

        init_schema(&conn).unwrap();

        let member: String = conn
            .query_row("SELECT path FROM playlist_tracks", [], |r| r.get(0))
            .unwrap();
        let listen: String = conn
            .query_row("SELECT path FROM listens", [], |r| r.get(0))
            .unwrap();
        assert_eq!(member, "/m/a/1.mp3");
        assert_eq!(listen, "/m/a/1.mp3");
    }

    /// The stream-format step adds the two columns and resets every mtime,
    /// which is the half that matters: without it the next scan skips the
    /// unchanged files and the columns never fill.
    #[test]
    fn stream_format_step_adds_columns_and_asks_for_a_rescan() {
        let conn = Connection::open_in_memory().unwrap();
        // The rung under test, found by name: a later rung that also resets
        // mtime would otherwise quietly take credit for these assertions.
        let rung = MIGRATIONS
            .iter()
            .position(|m| m.name == "stream-format")
            .expect("the stream-format rung is part of the ladder");
        // The ladder up to but not including it, then a row stamped as
        // already scanned.
        run_ladder(&conn, &MIGRATIONS[..rung]).unwrap();
        conn.execute(
            "INSERT INTO tracks (path, title, artist, album_artist, album, genre, year,
                track_no, duration_ms, codec, bitrate, size, mtime)
             VALUES ('/m/1.flac', 'One', 'A', 'A', 'Album', '', 0, 1, 0, 'flac', 1006, 10, 500)",
            [],
        )
        .unwrap();

        // That one rung and nothing after it.
        run_ladder(&conn, &MIGRATIONS[..=rung]).unwrap();

        let (rate, depth, mtime): (i64, i64, i64) = conn
            .query_row(
                "SELECT sample_rate, bit_depth, mtime FROM tracks WHERE path = '/m/1.flac'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!((rate, depth), (0, 0), "the columns default unread");
        assert_eq!(mtime, 0, "the row is owed a re-read");
    }

    #[test]
    fn cue_reread_step_asks_only_cue_rows_for_a_re_read() {
        let conn = Connection::open_in_memory().unwrap();
        let rung = MIGRATIONS
            .iter()
            .position(|m| m.name == "cue-tags-reread")
            .expect("the cue-tags-reread rung is part of the ladder");
        run_ladder(&conn, &MIGRATIONS[..rung]).unwrap();
        for (path, sub) in [("/m/disc.wav", 1), ("/m/disc.wav", 2), ("/m/plain.wav", 0)] {
            conn.execute(
                "INSERT INTO tracks (path, sub, title, artist, album_artist, album, genre, year,
                    track_no, duration_ms, size, mtime)
                 VALUES (?1, ?2, 'One', '', '', 'Album', '', 0, 1, 0, 10, 500)",
                rusqlite::params![path, sub],
            )
            .unwrap();
        }

        run_ladder(&conn, &MIGRATIONS[..=rung]).unwrap();

        let mtimes = |path: &str| -> Vec<i64> {
            let mut stmt = conn
                .prepare("SELECT mtime FROM tracks WHERE path = ?1 ORDER BY sub")
                .unwrap();
            let rows = stmt.query_map([path], |r| r.get(0)).unwrap();
            rows.map(Result::unwrap).collect()
        };
        assert_eq!(mtimes("/m/disc.wav"), [0, 0], "the image is owed a re-read");
        assert_eq!(mtimes("/m/plain.wav"), [500], "a plain file is left alone");
    }

    /// The replaygain-source step adds its column reading as tag-sourced and,
    /// unlike the rungs that add tag columns, leaves every mtime where it is:
    /// nothing about the marker needs a file reopened.
    #[test]
    fn replaygain_source_step_adds_a_column_without_asking_for_a_rescan() {
        let conn = Connection::open_in_memory().unwrap();
        let rung = MIGRATIONS
            .iter()
            .position(|m| m.name == "replaygain-source")
            .expect("the replaygain-source rung is part of the ladder");
        run_ladder(&conn, &MIGRATIONS[..rung]).unwrap();
        conn.execute(
            "INSERT INTO tracks (path, title, artist, album_artist, album, genre, year,
                track_no, duration_ms, codec, bitrate, sample_rate, bit_depth, size, mtime,
                rg_track_gain)
             VALUES ('/m/1.flac', 'One', 'A', 'A', 'Album', '', 0, 1, 0, 'flac', 1006,
                     44100, 16, 10, 500, -7.35)",
            [],
        )
        .unwrap();

        run_ladder(&conn, &MIGRATIONS[..=rung]).unwrap();

        let (source, mtime): (Option<i64>, i64) = conn
            .query_row(
                "SELECT rg_source, mtime FROM tracks WHERE path = '/m/1.flac'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(source, None, "an existing row's gain came off its tags");
        assert_eq!(
            crate::replaygain::Source::from_code(source),
            crate::replaygain::Source::Tags
        );
        assert_eq!(mtime, 500, "no file is owed a re-read for this column");
    }

    /// The tempo step adds its two columns, reading as an unfilled tempo
    /// from tags, and resets every mtime: the number arrives by re-reading a
    /// file's tags, so without the reset the next scan skips the files it
    /// already knows and the column never fills.
    #[test]
    fn tempo_step_adds_the_columns_and_asks_for_a_rescan() {
        let conn = Connection::open_in_memory().unwrap();
        let rung = MIGRATIONS
            .iter()
            .position(|m| m.name == "tempo")
            .expect("the tempo rung is part of the ladder");
        run_ladder(&conn, &MIGRATIONS[..rung]).unwrap();
        conn.execute(
            "INSERT INTO tracks (path, sub, title, artist, album_artist, album, genre, year,
                track_no, duration_ms, codec, bitrate, sample_rate, bit_depth, size, mtime)
             VALUES ('/m/1.flac', 0, 'One', 'A', 'A', 'Album', '', 0, 1, 0, 'flac', 1006,
                     44100, 16, 10, 500)",
            [],
        )
        .unwrap();

        run_ladder(&conn, &MIGRATIONS[..=rung]).unwrap();

        let (bpm, source, mtime): (Option<f32>, Option<i64>, i64) = conn
            .query_row(
                "SELECT bpm, bpm_source, mtime FROM tracks WHERE path = '/m/1.flac'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(bpm, None, "the column defaults unread, not zero");
        assert_eq!(
            crate::tempo::Source::from_code(source),
            crate::tempo::Source::Tags,
            "an unset marker reads as the file's own"
        );
        assert_eq!(mtime, 0, "the row is owed a re-read");
    }

    #[test]
    fn comment_step_adds_the_column_and_asks_for_a_rescan() {
        let conn = Connection::open_in_memory().unwrap();
        let rung = MIGRATIONS
            .iter()
            .position(|m| m.name == "comment")
            .expect("the comment rung is part of the ladder");
        run_ladder(&conn, &MIGRATIONS[..rung]).unwrap();
        conn.execute(
            "INSERT INTO tracks (path, sub, title, artist, album_artist, album, genre, year,
                track_no, duration_ms, codec, bitrate, sample_rate, bit_depth, size, mtime)
             VALUES ('/m/1.flac', 0, 'One', 'A', 'A', 'Album', '', 0, 1, 0, 'flac', 1006,
                     44100, 16, 10, 500)",
            [],
        )
        .unwrap();

        run_ladder(&conn, &MIGRATIONS[..=rung]).unwrap();

        let (comment, mtime): (String, i64) = conn
            .query_row(
                "SELECT comment, mtime FROM tracks WHERE path = '/m/1.flac'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(comment, "");
        assert_eq!(mtime, 0, "the row is owed a re-read");
    }

    /// The subsong step rebuilds the tracks table around (source, path, sub).
    /// The rebuild is the risky half: ids have to be preserved through it or
    /// every join in the database (playlists, listens, embeddings) points at
    /// nothing.
    #[test]
    fn track_subsong_step_rebuilds_the_table_around_the_new_key() {
        let conn = Connection::open_in_memory().unwrap();
        let rung = MIGRATIONS
            .iter()
            .position(|m| m.name == "track-subsong")
            .expect("the track-subsong rung is part of the ladder");
        run_ladder(&conn, &MIGRATIONS[..rung]).unwrap();
        conn.execute(
            "INSERT INTO tracks (path, title, artist, album_artist, album, genre, year,
                disc_no, track_no, duration_ms, codec, bitrate, sample_rate, bit_depth,
                rating, added, size, mtime, rg_track_gain)
             VALUES ('/m/disc.flac', 'One', 'A', 'A', 'Album', 'rock', 1997, 1, 1, 600000,
                     'flac', 1006, 44100, 16, 60, 123, 4096, 500, -7.35)",
            [],
        )
        .unwrap();
        let before: i64 = conn
            .query_row("SELECT id FROM tracks", [], |r| r.get(0))
            .unwrap();

        run_ladder(&conn, &MIGRATIONS[..=rung]).unwrap();

        let (id, sub, rating, added, gain): (i64, i64, i64, i64, f64) = conn
            .query_row(
                "SELECT id, sub, rating, added, rg_track_gain FROM tracks",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(id, before, "the rebuild carries ids, so every join holds");
        assert_eq!(sub, 0, "an existing row is a plain file");
        assert_eq!((rating, added), (60, 123), "app-owned columns came across");
        assert!((gain - -7.35).abs() < 1e-6, "the gains came across");

        // The old UNIQUE (source, path) had to go: two subsongs of one image
        // are now legal.
        let insert = |sub: u16| {
            conn.execute(
                "INSERT INTO tracks (path, sub, title, artist, album_artist, album, genre,
                    year, track_no, duration_ms, size, mtime)
                 VALUES ('/m/disc.flac', ?1, 'Two', 'A', 'A', 'Album', '', 1997, 2, 0, 4096, 500)",
                [sub],
            )
        };
        insert(2).expect("a second subsong of the same image");
        assert!(insert(2).is_err(), "the new key still forbids a repeat");
    }

    /// The cue step adds the side table and nothing else. NULL end_ms is the
    /// point of it: the last track of an image runs to the file's own end.
    #[test]
    fn cue_tracks_step_adds_the_span_table() {
        let conn = Connection::open_in_memory().unwrap();
        let rung = MIGRATIONS
            .iter()
            .position(|m| m.name == "cue-tracks")
            .expect("the cue-tracks rung is part of the ladder");
        run_ladder(&conn, &MIGRATIONS[..rung]).unwrap();
        assert!(
            conn.prepare("SELECT 1 FROM cue_tracks").is_err(),
            "the table arrives with its own rung, not before"
        );

        run_ladder(&conn, &MIGRATIONS[..=rung]).unwrap();
        conn.execute(
            "INSERT INTO tracks (id, path, sub, title, artist, album_artist, album, genre,
                year, track_no, duration_ms, size, mtime)
             VALUES (7, '/m/disc.flac', 3, 'Three', 'A', 'A', 'Album', '', 0, 3, 0, 4096, 500)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO cue_tracks (track_id, cue_path, start_ms, end_ms)
             VALUES (7, '/m/disc.cue', 620146, NULL)",
            [],
        )
        .unwrap();
        let (start, end): (i64, Option<i64>) = conn
            .query_row("SELECT start_ms, end_ms FROM cue_tracks", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!((start, end), (620_146, None));
    }

    /// The SQL in [`KEEPS_MEASURED_GAIN`] and the upsert spells the measured
    /// code as a literal, since a CASE cannot call a method. This is the pin.
    /// [`KEEPS_MEASURED_BPM`] borrows the same two literals off its own enum,
    /// so both are pinned here.
    #[test]
    fn measured_code_matches_the_sql() {
        use crate::replaygain::Source;
        assert_eq!(Source::Measured.code(), 1);
        assert_eq!(Source::Tags.code(), 0);
        assert_eq!(crate::tempo::Source::Measured.code(), 1);
        assert_eq!(crate::tempo::Source::Refused.code(), 2);
        assert_eq!(crate::tempo::Source::Tags.code(), 0);
    }

    #[test]
    fn stats_roll_up_tracks_albums_and_bytes() {
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        insert_batch(
            &mut conn,
            &[
                // One album twice, the same title under another artist,
                // an untagged track, and one outside the folder.
                row("/m/a/1.mp3", "X", "Album", 100),
                row("/m/a/2.mp3", "X", "Album", 200),
                row("/m/b/1.mp3", "Y", "Album", 300),
                row("/m/c/1.mp3", "Z", "", 50),
                row("/n/d/1.mp3", "W", "Other", 400),
            ],
        )
        .unwrap();

        let whole = stats(&conn).unwrap();
        assert_eq!(
            (whole.tracks, whole.albums, whole.bytes, whole.dirs),
            (5, 3, 1050, 4),
            "an empty album tag counts no album; two tracks share one folder"
        );

        let under = stats_under(&conn, Path::new("/m")).unwrap();
        assert_eq!(
            (under.tracks, under.albums, under.bytes, under.dirs),
            (4, 2, 650, 3)
        );

        // A server's rows roll up by source and count no folders; the local
        // rows are none of its business.
        let mut remote = row("sg-1", "V", "Remote", 700);
        remote.remote_url = "https://host/stream/1".into();
        upsert_source_rows(&mut conn, "subsonic:home", &[remote]).unwrap();

        let server = stats_for_source(&conn, "subsonic:home").unwrap();
        assert_eq!(
            (server.tracks, server.albums, server.bytes, server.dirs),
            (1, 1, 700, 0)
        );
    }

    /// A rating is written to the row and a rescan's upsert leaves it alone,
    /// since ratings are the app's own and never come back from tags.
    #[test]
    fn ratings_survive_a_rescan() {
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        let track = || row("/m/a/1.mp3", "X", "Album", 100);
        insert_batch(&mut conn, &[track()]).unwrap();
        let id = id_for_path(&conn, crate::cue::LOCAL, "/m/a/1.mp3")
            .unwrap()
            .unwrap();

        set_rating(&conn, id, 75).unwrap();
        insert_batch(&mut conn, &[track()]).unwrap();

        let p = crate::projection::Projection::load_serial(&conn, false).unwrap();
        assert_eq!(p.resolve(0).rating, 75);
    }

    /// ReplayGain is stored on the row and comes back through the one lookup
    /// the player makes per queued path, with an untagged file's fields still
    /// None rather than zero: the two mean different things at play time.
    #[test]
    fn replaygain_round_trips_to_the_queue_lookup() {
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        let rg = crate::replaygain::ReplayGain {
            track_db: Some(-7.35),
            track_peak: Some(0.98),
            album_db: Some(-8.1),
            album_peak: None,
        };
        let tagged = || {
            let mut row = row("/m/a/1.mp3", "X", "Album", 100);
            row.replay_gain = rg;
            row
        };
        insert_batch(&mut conn, &[tagged(), row("/m/a/2.mp3", "X", "Album", 100)]).unwrap();

        let meta = queue_meta_for_path(&conn, "/m/a/1.mp3").unwrap();
        assert_eq!(meta.replay_gain, rg);
        assert_eq!(meta.group, crate::hash::album_group("X", "Album"));
        // Same album, no tags of its own: nothing invented for it.
        let untagged = queue_meta_for_path(&conn, "/m/a/2.mp3").unwrap();
        assert_eq!(untagged.replay_gain, Default::default());
        assert_eq!(untagged.group, meta.group);
        // A path the library has never seen plays ungrouped and unlevelled.
        assert_eq!(
            queue_meta_for_path(&conn, "/elsewhere/3.mp3").unwrap(),
            QueueMeta::default()
        );

        // Coverage counts the one tagged file of the two.
        let split = replaygain_breakdown(&conn).unwrap();
        assert_eq!((split.covered(), split.total()), (1, 2));

        // A rescan that finds the tags gone clears them: a stale gain would
        // keep levelling a track by a measurement the file no longer makes.
        insert_batch(&mut conn, &[row("/m/a/1.mp3", "X", "Album", 100)]).unwrap();
        let cleared = queue_meta_for_path(&conn, "/m/a/1.mp3").unwrap();
        assert_eq!(cleared.replay_gain, Default::default());
        let split = replaygain_breakdown(&conn).unwrap();
        assert_eq!((split.covered(), split.total()), (0, 2));
    }

    /// A file with only an album gain still counts as covered: album
    /// mode has something to level it by, and track mode falls back to it.
    #[test]
    fn coverage_counts_an_album_only_tagging() {
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        let mut album_only = row("/m/a/1.mp3", "X", "Album", 100);
        album_only.replay_gain = crate::replaygain::ReplayGain {
            album_db: Some(-8.1),
            ..Default::default()
        };
        insert_batch(&mut conn, &[album_only]).unwrap();
        let split = replaygain_breakdown(&conn).unwrap();
        assert_eq!((split.covered(), split.total()), (1, 1));
    }

    /// What the store says a row's gain came from.
    fn gain_source(conn: &Connection, path: &str) -> crate::replaygain::Source {
        let code: Option<i64> = conn
            .query_row(
                "SELECT rg_source FROM tracks WHERE path = ?1",
                [path],
                |r| r.get(0),
            )
            .unwrap();
        crate::replaygain::Source::from_code(code)
    }

    /// The measurement pass writes its numbers onto the rows it measured and
    /// a rescan that finds the files still untagged leaves them alone. The
    /// tag-sourced half of the rule is unchanged: those still clear.
    #[test]
    fn a_rescan_without_tags_keeps_a_measured_gain() {
        use crate::replaygain::{ReplayGain, Source};
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        let untagged = || row("/m/a/1.mp3", "X", "Album", 100);
        let tagged = || {
            let mut r = row("/m/a/2.mp3", "X", "Album", 100);
            r.replay_gain = ReplayGain {
                track_db: Some(-4.0),
                ..Default::default()
            };
            r
        };
        insert_batch(&mut conn, &[untagged(), tagged()]).unwrap();

        let measured = ReplayGain {
            track_db: Some(-6.5),
            track_peak: Some(0.91),
            album_db: Some(-6.0),
            album_peak: Some(0.99),
        };
        assert_eq!(
            set_measured_replaygain(&mut conn, &[("/m/a/1.mp3", measured)]).unwrap(),
            1
        );
        assert_eq!(
            queue_meta_for_path(&conn, "/m/a/1.mp3")
                .unwrap()
                .replay_gain,
            measured
        );
        assert_eq!(gain_source(&conn, "/m/a/1.mp3"), Source::Measured);

        // The rescan: neither file gained tags, and the second one lost the
        // tags it had.
        insert_batch(
            &mut conn,
            &[untagged(), row("/m/a/2.mp3", "X", "Album", 100)],
        )
        .unwrap();
        assert_eq!(
            queue_meta_for_path(&conn, "/m/a/1.mp3")
                .unwrap()
                .replay_gain,
            measured,
            "a measurement is rox's own, not the file's to clear"
        );
        assert_eq!(gain_source(&conn, "/m/a/1.mp3"), Source::Measured);
        assert_eq!(
            queue_meta_for_path(&conn, "/m/a/2.mp3")
                .unwrap()
                .replay_gain,
            ReplayGain::default(),
            "a tag-sourced gain still clears when the tags go"
        );
    }

    /// The other direction: a rescan that finds real tags overwrites a
    /// measurement and hands the row back to the tags, marker and all.
    #[test]
    fn tags_overwrite_a_measured_gain() {
        use crate::replaygain::{ReplayGain, Source};
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        insert_batch(&mut conn, &[row("/m/a/1.mp3", "X", "Album", 100)]).unwrap();
        set_measured_replaygain(
            &mut conn,
            &[(
                "/m/a/1.mp3",
                ReplayGain {
                    track_db: Some(-6.5),
                    track_peak: Some(0.91),
                    album_db: Some(-6.0),
                    album_peak: Some(0.99),
                },
            )],
        )
        .unwrap();

        // Somebody tagged the file and the rescan read it: only a track gain
        // and peak, so the measured album figures go with the rest.
        let from_tags = ReplayGain {
            track_db: Some(-8.25),
            track_peak: Some(1.01),
            ..Default::default()
        };
        let mut rescanned = row("/m/a/1.mp3", "X", "Album", 100);
        rescanned.replay_gain = from_tags;
        insert_batch(&mut conn, &[rescanned]).unwrap();

        assert_eq!(
            queue_meta_for_path(&conn, "/m/a/1.mp3")
                .unwrap()
                .replay_gain,
            from_tags,
            "tags win outright, measured leftovers included"
        );
        assert_eq!(gain_source(&conn, "/m/a/1.mp3"), Source::Tags);

        // And the measurement pass no longer writes over them.
        assert_eq!(
            set_measured_replaygain(
                &mut conn,
                &[(
                    "/m/a/1.mp3",
                    ReplayGain {
                        track_db: Some(-3.0),
                        ..Default::default()
                    }
                )]
            )
            .unwrap(),
            0,
            "a row the tags reached first is left to them"
        );
        assert_eq!(
            queue_meta_for_path(&conn, "/m/a/1.mp3")
                .unwrap()
                .replay_gain,
            from_tags
        );
    }

    /// The work list: untagged files grouped into their albums, in disc and
    /// track order, with the album's full size beside them so a caller knows
    /// whether it can measure an album gain at all. Album-less files come
    /// back one entry each.
    #[test]
    fn albums_missing_replaygain_groups_the_work_by_album() {
        use crate::replaygain::ReplayGain;
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        let track = |path: &str, album: &str, no: u16| {
            let mut r = row(path, "X", album, 100);
            r.track_no = no;
            r
        };
        let tagged = |path: &str, album: &str, no: u16| {
            let mut r = track(path, album, no);
            r.replay_gain = ReplayGain {
                track_db: Some(-7.0),
                ..Default::default()
            };
            r
        };
        insert_batch(
            &mut conn,
            &[
                // A part-tagged album: two files to measure out of three.
                track("/m/a/2.mp3", "Album", 2),
                tagged("/m/a/1.mp3", "Album", 1),
                track("/m/a/3.mp3", "Album", 3),
                // A fully tagged album, which is no work at all.
                tagged("/m/b/1.mp3", "Done", 1),
                // Two files with no album tag, each its own unit.
                track("/m/c/1.mp3", "", 0),
                track("/m/c/2.mp3", "", 0),
            ],
        )
        .unwrap();

        let work = albums_missing_replaygain(&conn).unwrap();
        assert_eq!(work.len(), 3, "one album plus the two loose files");
        let album = work
            .iter()
            .find(|a| a.album == "Album")
            .expect("the part-tagged album is work");
        assert_eq!(album.group, crate::hash::album_group("X", "Album"));
        assert_eq!(
            album.paths,
            ["/m/a/2.mp3", "/m/a/3.mp3"],
            "the tagged track is not work, and the rest come in track order"
        );
        assert_eq!(
            album.total, 3,
            "the album is bigger than the work, so no album gain to measure"
        );
        assert!(!work.iter().any(|a| a.album == "Done"));
        for entry in work.iter().filter(|a| a.album.is_empty()) {
            assert_eq!(entry.group, None);
            assert_eq!(entry.paths.len(), 1);
            assert_eq!(entry.total, 1, "an untagged file is an album of one");
        }

        // Measuring the album's remaining files takes them off the list.
        let measured = ReplayGain {
            track_db: Some(-5.0),
            ..Default::default()
        };
        assert_eq!(
            set_measured_replaygain(
                &mut conn,
                &[("/m/a/2.mp3", measured), ("/m/a/3.mp3", measured)]
            )
            .unwrap(),
            2
        );
        let work = albums_missing_replaygain(&conn).unwrap();
        assert!(!work.iter().any(|a| a.album == "Album"));
    }

    /// An album that grows after it was measured goes back on the work list
    /// whole. Its album gain was metered over the tracks that were there, so
    /// the record on disk now has never been measured as one.
    #[test]
    fn a_grown_album_loses_its_measurements() {
        use crate::replaygain::{ReplayGain, Source};
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        let track = |path: &str, no: u16| {
            let mut r = row(path, "X", "Album", 100);
            r.track_no = no;
            r
        };
        insert_batch(&mut conn, &[track("/m/a/1.mp3", 1), track("/m/a/2.mp3", 2)]).unwrap();
        let measured = ReplayGain {
            track_db: Some(-6.5),
            track_peak: Some(0.91),
            album_db: Some(-6.0),
            album_peak: Some(0.99),
        };
        set_measured_replaygain(
            &mut conn,
            &[("/m/a/1.mp3", measured), ("/m/a/2.mp3", measured)],
        )
        .unwrap();
        assert!(albums_missing_replaygain(&conn).unwrap().is_empty());

        // The third track shows up, through a watch sync or a later scan.
        insert_batch(&mut conn, &[track("/m/a/3.mp3", 3)]).unwrap();

        let work = albums_missing_replaygain(&conn).unwrap();
        assert_eq!(work.len(), 1);
        assert_eq!(
            work[0].paths,
            ["/m/a/1.mp3", "/m/a/2.mp3", "/m/a/3.mp3"],
            "the whole album is work again, not just the new file"
        );
        assert_eq!(
            work[0].total, 3,
            "and the work covers it, so the next pass earns an album gain"
        );
        assert_eq!(
            queue_meta_for_path(&conn, "/m/a/1.mp3")
                .unwrap()
                .replay_gain,
            ReplayGain::default()
        );
        assert_eq!(gain_source(&conn, "/m/a/1.mp3"), Source::Tags);

        // A rescan of the same three files is not growth: nothing is new, so
        // what the pass writes next stays put.
        set_measured_replaygain(
            &mut conn,
            &[
                ("/m/a/1.mp3", measured),
                ("/m/a/2.mp3", measured),
                ("/m/a/3.mp3", measured),
            ],
        )
        .unwrap();
        insert_batch(&mut conn, &[track("/m/a/1.mp3", 1), track("/m/a/3.mp3", 3)]).unwrap();
        assert!(albums_missing_replaygain(&conn).unwrap().is_empty());
    }

    /// The same growth leaves a tagger's numbers alone. Those are the file's,
    /// and no pass can put them back.
    #[test]
    fn a_grown_album_keeps_its_tagged_gains() {
        use crate::replaygain::{ReplayGain, Source};
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        let tagged = ReplayGain {
            track_db: Some(-7.0),
            track_peak: Some(0.98),
            album_db: Some(-7.5),
            album_peak: Some(1.0),
        };
        let track = |path: &str, no: u16, gain: ReplayGain| {
            let mut r = row(path, "X", "Album", 100);
            r.track_no = no;
            r.replay_gain = gain;
            r
        };
        insert_batch(
            &mut conn,
            &[
                track("/m/a/1.mp3", 1, tagged),
                track("/m/a/2.mp3", 2, tagged),
                // One measured row in another album, so the batch below has
                // something at stake and takes the per-row question.
                row("/m/b/1.mp3", "Y", "Other", 100),
            ],
        )
        .unwrap();
        set_measured_replaygain(
            &mut conn,
            &[(
                "/m/b/1.mp3",
                ReplayGain {
                    track_db: Some(-5.0),
                    ..Default::default()
                },
            )],
        )
        .unwrap();

        insert_batch(&mut conn, &[track("/m/a/3.mp3", 3, ReplayGain::default())]).unwrap();

        for path in ["/m/a/1.mp3", "/m/a/2.mp3"] {
            assert_eq!(
                queue_meta_for_path(&conn, path).unwrap().replay_gain,
                tagged,
                "a tag-sourced gain is the file's, not the pass's to clear"
            );
            assert_eq!(gain_source(&conn, path), Source::Tags);
        }
        let work = albums_missing_replaygain(&conn).unwrap();
        assert_eq!(
            work.iter().map(|a| a.paths.len()).sum::<usize>(),
            1,
            "only the new file is work"
        );
        assert_eq!(work[0].paths, ["/m/a/3.mp3"]);
    }

    /// The three-way split the settings page reads: what a tagger wrote,
    /// what rox measured, and what nothing levels yet.
    #[test]
    fn coverage_splits_tagged_from_measured() {
        use crate::replaygain::ReplayGain;
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        let mut from_tags = row("/m/a/1.mp3", "X", "Album", 100);
        from_tags.replay_gain = ReplayGain {
            track_db: Some(-7.0),
            ..Default::default()
        };
        insert_batch(
            &mut conn,
            &[
                from_tags,
                row("/m/a/2.mp3", "X", "Album", 100),
                row("/m/a/3.mp3", "X", "Album", 100),
            ],
        )
        .unwrap();
        assert_eq!(
            replaygain_breakdown(&conn).unwrap(),
            GainCoverage {
                tagged: 1,
                measured: 0,
                missing: 2
            }
        );

        set_measured_replaygain(
            &mut conn,
            &[(
                "/m/a/2.mp3",
                ReplayGain {
                    track_db: Some(-5.0),
                    ..Default::default()
                },
            )],
        )
        .unwrap();
        let split = replaygain_breakdown(&conn).unwrap();
        assert_eq!(
            split,
            GainCoverage {
                tagged: 1,
                measured: 1,
                missing: 1
            }
        );
        // Both sources count as covered; only the missing row doesn't.
        assert_eq!((split.covered(), split.total()), (2, 3));
    }

    /// A tempo off a file's tags is stored on the row, and the estimate
    /// written over an untagged one is kept through a rescan that still finds
    /// no tag. The
    /// tag half of the rule is the other way round: a file that grows a
    /// tempo tag takes it back off the estimate, and one that loses the tag
    /// it had is cleared rather than left claiming a number.
    #[test]
    fn tag_and_estimate_take_turns_on_the_tempo_column() {
        use crate::tempo::Source;
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        let untagged = || row("/m/a/1.mp3", "X", "Album", 100);
        let tagged = || {
            let mut r = row("/m/a/2.mp3", "X", "Album", 100);
            r.bpm = Some(174.0);
            r
        };
        insert_batch(&mut conn, &[untagged(), tagged()]).unwrap();
        assert_eq!(stored_bpm(&conn, "/m/a/1.mp3"), (None, Source::Tags));
        assert_eq!(
            stored_bpm(&conn, "/m/a/2.mp3"),
            (Some(174.0), Source::Tags),
            "a tempo the file carried is the file's"
        );

        // The pass fills the untagged one and declines the tagged one, which
        // it was never offered but might race onto.
        assert_eq!(
            set_measured_bpm(
                &mut conn,
                &[("/m/a/1.mp3", 0, 128.5), ("/m/a/2.mp3", 0, 92.0)]
            )
            .unwrap(),
            1
        );
        assert_eq!(
            stored_bpm(&conn, "/m/a/1.mp3"),
            (Some(128.5), Source::Measured)
        );
        assert_eq!(
            stored_bpm(&conn, "/m/a/2.mp3"),
            (Some(174.0), Source::Tags),
            "an estimate never overwrites what the file itself claims"
        );
        assert_eq!(
            bpm_breakdown(&conn).unwrap(),
            BpmCoverage {
                tagged: 1,
                measured: 1,
                refused: 0,
                missing: 0
            }
        );

        // The rescan: the first file still has no tempo tag, the second
        // has lost the one it had, and the third arrives with one.
        let mut grew_a_tag = row("/m/a/3.mp3", "X", "Album", 100);
        grew_a_tag.bpm = Some(96.0);
        insert_batch(
            &mut conn,
            &[untagged(), row("/m/a/2.mp3", "X", "Album", 100), grew_a_tag],
        )
        .unwrap();
        assert_eq!(
            stored_bpm(&conn, "/m/a/1.mp3"),
            (Some(128.5), Source::Measured),
            "nothing arrived to replace the estimate, so it stands"
        );
        assert_eq!(
            stored_bpm(&conn, "/m/a/2.mp3"),
            (None, Source::Tags),
            "a tag-sourced tempo goes when the file stops claiming it"
        );
        assert_eq!(stored_bpm(&conn, "/m/a/3.mp3"), (Some(96.0), Source::Tags));

        // And a rescan of the estimated file that does find a tag takes it:
        // the file is the better authority on what it runs at.
        let mut retagged = untagged();
        retagged.bpm = Some(64.0);
        insert_batch(&mut conn, &[retagged]).unwrap();
        assert_eq!(stored_bpm(&conn, "/m/a/1.mp3"), (Some(64.0), Source::Tags));

        let split = bpm_breakdown(&conn).unwrap();
        assert_eq!((split.covered(), split.total()), (2, 3));
    }

    /// What the store holds for one path's tempo, and where it says it came
    /// from.
    fn stored_bpm(conn: &Connection, path: &str) -> (Option<f32>, crate::tempo::Source) {
        conn.query_row(
            "SELECT bpm, bpm_source FROM tracks WHERE path = ?1",
            [path],
            |r| {
                Ok((
                    r.get::<_, Option<f32>>(0)?,
                    crate::tempo::Source::from_code(r.get(1)?),
                ))
            },
        )
        .unwrap()
    }

    /// The tempo pass's work list: every local row with no tempo yet, cue
    /// subsongs included, and nothing that has one or has no running time to
    /// count beats over.
    #[test]
    fn bpm_missing_lists_what_has_no_tempo_yet() {
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        let timed = |path: &str, ms: u32| {
            let mut r = row(path, "X", "Album", 100);
            r.duration_ms = ms;
            r
        };
        let mut has_a_tag = timed("/m/a/2.mp3", 200_000);
        has_a_tag.bpm = Some(120.0);
        let mut disc = cue_row("/m/a/disc.flac", 1, 0, Some(180_000));
        disc.duration_ms = 180_000;
        insert_batch(
            &mut conn,
            &[
                timed("/m/a/1.mp3", 200_000),
                has_a_tag,
                // No running time, so there is nothing to count over.
                timed("/m/a/3.mp3", 0),
                disc,
            ],
        )
        .unwrap();

        let work = bpm_missing(&conn, false).unwrap();
        assert_eq!(
            work.iter().map(|w| w.path.as_str()).collect::<Vec<_>>(),
            ["/m/a/1.mp3", "/m/a/disc.flac"]
        );
        assert_eq!(work[0].duration_ms, 200_000);
        assert_eq!(work[0].sub, 0);
        assert_eq!(work[1].sub, 1, "a cue subsong is measured like anything");
        assert_eq!(
            work[0].id,
            id_for_path(&conn, crate::cue::LOCAL, "/m/a/1.mp3")
                .unwrap()
                .unwrap()
        );

        // Measuring the two takes them off the list, and the subsong's write
        // goes to its own row rather than to the image's path at large.
        set_measured_bpm(
            &mut conn,
            &[("/m/a/1.mp3", 0, 128.0), ("/m/a/disc.flac", 1, 174.0)],
        )
        .unwrap();
        assert!(bpm_missing(&conn, false).unwrap().is_empty());

        // Forgetting what rox measured puts exactly those two back on the
        // list; the tagged row's number is the file's and stays.
        assert_eq!(clear_measured_bpm(&conn).unwrap(), 2);
        let again = bpm_missing(&conn, false).unwrap();
        assert_eq!(
            again.iter().map(|w| w.path.as_str()).collect::<Vec<_>>(),
            ["/m/a/1.mp3", "/m/a/disc.flac"]
        );
        assert_eq!(
            stored_bpm(&conn, "/m/a/2.mp3"),
            (Some(120.0), crate::tempo::Source::Tags),
            "a tag-sourced tempo survives the clear"
        );
        // Nothing measured left, so a second clear is a no-op.
        assert_eq!(clear_measured_bpm(&conn).unwrap(), 0);
    }

    /// A track the pass listened to and got nothing from is marked rather
    /// than left looking untouched: off the ordinary list, on the retry
    /// list, counted on its own in the split, kept through a rescan that
    /// brings no tag, and cleared with the measurements so an improved
    /// pass gets another go.
    #[test]
    fn a_refused_tempo_stays_off_the_list_until_asked_for() {
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        let timed = |path: &str| {
            let mut r = row(path, "X", "Album", 100);
            r.duration_ms = 200_000;
            r
        };
        insert_batch(&mut conn, &[timed("/m/a/1.mp3"), timed("/m/a/2.mp3")]).unwrap();
        assert_eq!(set_refused_bpm(&mut conn, &[("/m/a/1.mp3", 0)]).unwrap(), 1);
        assert_eq!(
            stored_bpm(&conn, "/m/a/1.mp3"),
            (None, crate::tempo::Source::Refused)
        );

        let paths =
            |work: Vec<BpmToMeasure>| -> Vec<String> { work.into_iter().map(|w| w.path).collect() };
        assert_eq!(paths(bpm_missing(&conn, false).unwrap()), ["/m/a/2.mp3"]);
        assert_eq!(
            paths(bpm_missing(&conn, true).unwrap()),
            ["/m/a/1.mp3", "/m/a/2.mp3"]
        );
        let split = bpm_breakdown(&conn).unwrap();
        assert_eq!((split.refused, split.missing), (1, 1));

        // A rescan that brings no tag keeps the refusal, the way it keeps a
        // measurement; one that brings a tag replaces it.
        insert_batch(&mut conn, &[timed("/m/a/1.mp3")]).unwrap();
        assert_eq!(
            stored_bpm(&conn, "/m/a/1.mp3"),
            (None, crate::tempo::Source::Refused)
        );
        let mut tagged = timed("/m/a/1.mp3");
        tagged.bpm = Some(96.0);
        insert_batch(&mut conn, &[tagged]).unwrap();
        assert_eq!(
            stored_bpm(&conn, "/m/a/1.mp3"),
            (Some(96.0), crate::tempo::Source::Tags)
        );

        // A refusal never lands on a row that has a number by now.
        assert_eq!(set_refused_bpm(&mut conn, &[("/m/a/1.mp3", 0)]).unwrap(), 0);

        // The clear takes refusals with the measurements.
        set_refused_bpm(&mut conn, &[("/m/a/2.mp3", 0)]).unwrap();
        assert_eq!(clear_measured_bpm(&conn).unwrap(), 1);
        assert_eq!(paths(bpm_missing(&conn, false).unwrap()), ["/m/a/2.mp3"]);
    }

    /// The container split every path lands in exactly one bucket of, and
    /// the two shapes that have no extension to speak of: a bare filename,
    /// and a dot that belongs to a directory rather than the file.
    #[test]
    fn extension_breakdown_buckets_by_lowered_suffix() {
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        insert_batch(
            &mut conn,
            &[
                row("/m/a/1.mp3", "X", "Album", 100),
                row("/m/a/2.MP3", "X", "Album", 100),
                row("/m/a/3.flac", "X", "Album", 100),
                row("/m/a/4.wav", "X", "Album", 100),
                row("/m/a/nameless", "X", "Album", 100),
                row("/m/a.b/5", "X", "Album", 100),
            ],
        )
        .unwrap();

        let split: HashMap<String, u64> = extension_breakdown(&conn).unwrap().into_iter().collect();
        assert_eq!(split.get("mp3"), Some(&2), "casing folds into one bucket");
        assert_eq!(split.get("flac"), Some(&1));
        assert_eq!(split.get("wav"), Some(&1));
        assert_eq!(
            split.get(""),
            Some(&2),
            "a bare name and a dotted folder both read as no extension"
        );
        assert_eq!(split.values().sum::<u64>(), 6, "every row counted once");

        // The ids behind the tile's "rox can't retag these" number: the wav
        // and the two extensionless rows, and nothing the writer has a path
        // for.
        let unwritable = unwritable_ids(&conn, 100).unwrap();
        let mut paths = paths_for(&conn, &unwritable).unwrap();
        paths.sort();
        assert_eq!(paths, ["/m/a.b/5", "/m/a/4.wav", "/m/a/nameless"]);
        assert_eq!(
            unwritable_ids(&conn, 2).unwrap().len(),
            2,
            "the cap is honoured, since a pinned id list is matched row by row"
        );
    }

    /// [`WRITABLE_EXTENSIONS`] is a mirror of the writer's format matrix, and
    /// this is the mirror check: a real file of each claimed container, under
    /// that extension, comes back supported. A format dropped from
    /// [`crate::writer::file_type`] fails here rather than quietly turning a
    /// health count into a lie.
    #[test]
    fn writable_extensions_match_the_writer() {
        let dir = crate::writer::scratch("store-writable-extensions");
        for ext in WRITABLE_EXTENSIONS {
            let path = match *ext {
                "mp3" => crate::writer::mp3_file(&dir, &format!("track.{ext}")),
                "flac" => crate::writer::flac_file(&dir, &format!("track.{ext}")),
                _ => crate::writer::m4a_file(&dir, &format!("track.{ext}")),
            };
            assert!(
                crate::writer::supported(&path),
                "the writer no longer takes {ext}, which this list still claims"
            );
            assert!(
                extension_writable(ext),
                "{ext} has to answer its own membership"
            );
        }
        // The other side of the matrix: a container the writer has no path
        // for stays off the list, whatever its extension says.
        assert!(!extension_writable("wav"));
        assert!(!extension_writable("ogg"));
        assert!(!extension_writable(""));
        assert!(
            !extension_writable("MP3"),
            "the breakdown lowers before it asks"
        );
    }

    /// The scan timestamp stamps a row on its first insert and a rescan's
    /// upsert leaves it alone, so a re-read file keeps the moment it
    /// entered the library.
    #[test]
    fn added_stamps_once_and_survives_a_rescan() {
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        let track = || row("/m/a/1.mp3", "X", "Album", 100);
        insert_batch(&mut conn, &[track()]).unwrap();
        let id = id_for_path(&conn, crate::cue::LOCAL, "/m/a/1.mp3")
            .unwrap()
            .unwrap();

        let added: i64 = conn
            .query_row("SELECT added FROM tracks WHERE id = ?1", [id], |r| r.get(0))
            .unwrap();
        assert!(added > 0, "a first insert stamps the scan time");

        // Pin it to a known past value, then rescan: the upsert must not
        // move it.
        conn.execute("UPDATE tracks SET added = 123 WHERE id = ?1", [id])
            .unwrap();
        insert_batch(&mut conn, &[track()]).unwrap();
        let after: i64 = conn
            .query_row("SELECT added FROM tracks WHERE id = ?1", [id], |r| r.get(0))
            .unwrap();
        assert_eq!(after, 123, "a rescan keeps the first-seen scan time");

        let p = crate::projection::Projection::load_serial(&conn, false).unwrap();
        assert_eq!(p.resolve(0).added, 123, "the projection carries it through");
    }

    /// Pruning drops the stored rows under a root that the walk no longer
    /// found, leaves the ones it did, and never touches another root.
    #[test]
    fn prune_removes_only_missing_rows_under_root() {
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        insert_batch(
            &mut conn,
            &[
                row("/m/a/1.mp3", "X", "Album", 100),
                row("/m/a/2.mp3", "X", "Album", 200),
                row("/m/b/1.mp3", "Y", "Album", 300),
                row("/n/d/1.mp3", "W", "Other", 400),
            ],
        )
        .unwrap();

        // The walk under /m found only a/1; a/2 and b/1 are gone. /n is a
        // different root and out of range, so it stays regardless.
        let present = walk_list(["/m/a/1.mp3"]);
        let removed = prune_missing(&mut conn, Path::new("/m"), &present).unwrap();
        assert_eq!(removed, 2);

        let mut paths: Vec<String> = local_files(&conn).unwrap().into_keys().collect();
        paths.sort();
        assert_eq!(paths, ["/m/a/1.mp3", "/n/d/1.mp3"]);

        // A pass that found everything removes nothing.
        let present = walk_list(["/m/a/1.mp3", "/n/d/1.mp3"]);
        assert_eq!(
            prune_missing(&mut conn, Path::new("/m"), &present).unwrap(),
            0
        );
    }

    /// A walk's list as the scanner leaves it: paths sorted by the string
    /// form a stored row is keyed with, which is the order the prune's
    /// binary search reads it in.
    fn walk_list<'a>(paths: impl IntoIterator<Item = &'a str>) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
        out.sort_unstable_by(|a, b| a.to_string_lossy().cmp(&b.to_string_lossy()));
        out
    }

    /// Searching the walk's sorted list answers exactly what the owned set
    /// of every path used to answer. The paths here are the ones where the
    /// two orders disagree: PathBuf sorts component by component, so
    /// "/m/a/b.mp3" lands before "/m/a.mp3" while the strings run the other
    /// way, and a list sorted the wrong way would silently fail to find
    /// files that are right there and prune them.
    #[test]
    fn prune_search_matches_the_old_set() {
        let paths = [
            "/m/a.mp3",
            "/m/a/b.mp3",
            "/m/a/c.mp3",
            "/m/a b.mp3",
            "/m/a-b.mp3",
            "/m/b.mp3",
            "/m/z/y/x.mp3",
        ];
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        let rows: Vec<crate::TrackRow> = paths
            .iter()
            .enumerate()
            .map(|(i, p)| row(p, "X", "Album", 100 + i as u64))
            .collect();
        insert_batch(&mut conn, &rows).unwrap();
        // Two files vanished; everything else is still on disk.
        let found: Vec<&str> = paths
            .iter()
            .copied()
            .filter(|p| *p != "/m/a/b.mp3" && *p != "/m/b.mp3")
            .collect();

        let present = walk_list(found.iter().copied());
        let set: std::collections::HashSet<String> = found.iter().map(|p| p.to_string()).collect();
        let stored: Vec<String> = local_files(&conn).unwrap().into_keys().collect();
        for path in &stored {
            assert_eq!(
                walked(&present, path),
                set.contains(path),
                "the search and the set disagree about {path}"
            );
        }

        let removed = prune_missing(&mut conn, Path::new("/m"), &present).unwrap();
        assert_eq!(removed, 2);
        let mut left: Vec<String> = local_files(&conn).unwrap().into_keys().collect();
        left.sort();
        let mut want: Vec<String> = found.iter().map(|p| p.to_string()).collect();
        want.sort();
        assert_eq!(left, want);
    }

    /// A deleted file drops just its row; a deleted folder drops the whole
    /// subtree, and a sibling folder that shares a name prefix is left alone.
    #[test]
    fn remove_subtree_drops_a_file_or_a_whole_folder() {
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        insert_batch(
            &mut conn,
            &[
                row("/m/Artist/Album/1.mp3", "Artist", "Album", 100),
                row("/m/Artist/Album/2.mp3", "Artist", "Album", 200),
                row("/m/Artist/Live/1.mp3", "Artist", "Live", 300),
                // A sibling whose name is a prefix of "Album": the range must
                // not extend across the separator into it.
                row("/m/Artist/Album Two/1.mp3", "Artist", "Album Two", 400),
            ],
        )
        .unwrap();

        // One deleted file: just its row.
        assert_eq!(
            remove_subtree(&conn, Path::new("/m/Artist/Album/2.mp3")).unwrap(),
            1
        );
        assert_eq!(count(&conn).unwrap(), 3);

        // The deleted album folder: its remaining track, and nothing from the
        // "Album Two" sibling or the "Live" folder.
        assert_eq!(
            remove_subtree(&conn, Path::new("/m/Artist/Album")).unwrap(),
            1
        );
        let mut paths: Vec<String> = local_files(&conn).unwrap().into_keys().collect();
        paths.sort();
        assert_eq!(paths, ["/m/Artist/Album Two/1.mp3", "/m/Artist/Live/1.mp3"]);
    }

    /// A renamed file and a renamed folder both keep their ids, so the
    /// `added` stamp, rating, and joins are kept across the move; a sibling
    /// folder that shares a name prefix is left where it was.
    #[test]
    fn rename_within_moves_the_subtree_and_keeps_ids() {
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        insert_batch(
            &mut conn,
            &[
                row("/m/Artist/Album/1.mp3", "Artist", "Album", 100),
                row("/m/Artist/Album/2.mp3", "Artist", "Album", 200),
                // A sibling whose name is a prefix of "Album": the range must
                // not extend across the separator into it.
                row("/m/Artist/Album Two/1.mp3", "Artist", "Album Two", 400),
            ],
        )
        .unwrap();

        // A single file rename keeps the row's id.
        let file_id = id_for_path(&conn, crate::cue::LOCAL, "/m/Artist/Album/1.mp3")
            .unwrap()
            .unwrap();
        assert_eq!(
            rename_within(
                &mut conn,
                Path::new("/m/Artist/Album/1.mp3"),
                Path::new("/m/Artist/Album/one.mp3"),
            )
            .unwrap(),
            1
        );
        assert!(
            id_for_path(&conn, crate::cue::LOCAL, "/m/Artist/Album/1.mp3")
                .unwrap()
                .is_none()
        );
        assert_eq!(
            id_for_path(&conn, crate::cue::LOCAL, "/m/Artist/Album/one.mp3").unwrap(),
            Some(file_id),
            "a renamed file keeps its id"
        );

        // A folder rename moves the whole subtree, each row keeping its id,
        // and leaves the prefix-sibling folder untouched.
        let sibling_id = id_for_path(&conn, crate::cue::LOCAL, "/m/Artist/Album Two/1.mp3")
            .unwrap()
            .unwrap();
        let two_id = id_for_path(&conn, crate::cue::LOCAL, "/m/Artist/Album/2.mp3")
            .unwrap()
            .unwrap();
        assert_eq!(
            rename_within(
                &mut conn,
                Path::new("/m/Artist/Album"),
                Path::new("/m/Artist/Record")
            )
            .unwrap(),
            2
        );
        assert_eq!(
            id_for_path(&conn, crate::cue::LOCAL, "/m/Artist/Record/one.mp3").unwrap(),
            Some(file_id)
        );
        assert_eq!(
            id_for_path(&conn, crate::cue::LOCAL, "/m/Artist/Record/2.mp3").unwrap(),
            Some(two_id)
        );
        assert_eq!(
            id_for_path(&conn, crate::cue::LOCAL, "/m/Artist/Album Two/1.mp3").unwrap(),
            Some(sibling_id),
            "a name-prefix sibling folder is not swept up"
        );
    }

    /// The db-only columns stay on the row through a move. Keeping the id is
    /// what makes that true, but the rename dialog moves whole albums on a
    /// pattern, so the thing a user would actually notice going missing
    /// gets asserted rather than implied.
    #[test]
    fn a_renamed_folder_keeps_its_ratings_and_added_stamps() {
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        insert_batch(
            &mut conn,
            &[
                row("/m/Artist/Album/1.mp3", "Artist", "Album", 100),
                row("/m/Artist/Album/2.mp3", "Artist", "Album", 200),
            ],
        )
        .unwrap();
        let one = id_for_path(&conn, crate::cue::LOCAL, "/m/Artist/Album/1.mp3")
            .unwrap()
            .unwrap();
        set_rating(&conn, one, 9).unwrap();
        let added: i64 = conn
            .query_row("SELECT added FROM tracks WHERE id = ?1", [one], |r| {
                r.get(0)
            })
            .unwrap();

        rename_within(
            &mut conn,
            Path::new("/m/Artist/Album"),
            Path::new("/m/Boards/Geogaddi"),
        )
        .unwrap();

        let moved = id_for_path(&conn, crate::cue::LOCAL, "/m/Boards/Geogaddi/1.mp3")
            .unwrap()
            .unwrap();
        assert_eq!(moved, one, "the row is the same row");
        let (rating, stamp): (u8, i64) = conn
            .query_row(
                "SELECT rating, added FROM tracks WHERE id = ?1",
                [one],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(rating, 9, "the db-only rating rode along");
        assert_eq!(stamp, added, "and so did the added stamp");
    }

    /// One image, several rows: the cue tracks share a path, keep their own
    /// spans, and answer the key-addressed lookup the player will use.
    #[test]
    fn cue_rows_share_an_image_and_carry_their_spans() {
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        let image = "/m/Album/disc.flac";
        insert_batch(
            &mut conn,
            &[
                cue_row(image, 1, 0, Some(180_000)),
                cue_row(image, 2, 180_000, Some(400_000)),
                cue_row(image, 3, 400_000, None),
                row("/m/Album/loose.mp3", "X", "Album", 100),
            ],
        )
        .unwrap();
        assert_eq!(count(&conn).unwrap(), 4);

        let second = queue_meta_for_key(&conn, crate::cue::LOCAL, image, 2).unwrap();
        assert_eq!(
            second.span,
            Some(crate::cue::Span {
                start_ms: 180_000,
                end_ms: Some(400_000)
            })
        );
        assert_eq!(second.group, crate::hash::album_group("X", "Album"));
        let last = queue_meta_for_key(&conn, crate::cue::LOCAL, image, 3).unwrap();
        assert_eq!(
            last.span,
            Some(crate::cue::Span {
                start_ms: 400_000,
                end_ms: None
            }),
            "the last track runs to the file's own end"
        );
        // A plain file answers the same lookup with no span at all.
        assert_eq!(
            queue_meta_for_key(&conn, crate::cue::LOCAL, "/m/Album/loose.mp3", 0)
                .unwrap()
                .span,
            None
        );
        // The path-only lookup speaks for sub 0, and the image has no such
        // row, so it defaults rather than guess a track.
        assert_eq!(
            queue_meta_for_path(&conn, image).unwrap(),
            QueueMeta::default()
        );

        assert_eq!(cue_subs(&conn).unwrap().get(image), Some(&vec![1, 2, 3]));
        assert_eq!(cue_spans(&conn).unwrap().len(), 3);
    }

    /// The two transitions the scanner leans on: a sheet dropping a track,
    /// and an image going back to being one plain file. Both run through
    /// retain_subs, and both have to take the side rows with them.
    #[test]
    fn retain_subs_prunes_the_rows_and_their_spans() {
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        let image = "/m/Album/disc.flac";
        let all = || {
            vec![
                cue_row(image, 1, 0, Some(180_000)),
                cue_row(image, 2, 180_000, Some(400_000)),
                cue_row(image, 3, 400_000, None),
            ]
        };
        insert_batch(&mut conn, &all()).unwrap();

        // A re-edited sheet that no longer lists track 3.
        assert_eq!(retain_subs(&conn, image, &[1, 2]).unwrap(), 1);
        assert_eq!(count(&conn).unwrap(), 2);
        assert_eq!(
            cue_spans(&conn).unwrap().len(),
            2,
            "the dead track's span went with it"
        );

        // The sheet deleted: the image is one plain file again. The scan
        // upserts sub 0 first, then the cue rows go.
        insert_batch(&mut conn, &[row(image, "X", "Album", 100)]).unwrap();
        assert_eq!(retain_subs(&conn, image, &[0]).unwrap(), 2);
        assert_eq!(count(&conn).unwrap(), 1);
        assert!(
            cue_spans(&conn).unwrap().is_empty(),
            "no span outlives its track, or a reused rowid would inherit it"
        );

        // And back the other way: the plain row's key becoming a cue track
        // again clears nothing it shouldn't, and a plain upsert over a key
        // that was a cue track drops the stale span.
        insert_batch(&mut conn, &[cue_row(image, 0, 5_000, Some(9_000))]).unwrap();
        assert_eq!(cue_spans(&conn).unwrap().len(), 1);
        insert_batch(&mut conn, &[row(image, "X", "Album", 100)]).unwrap();
        assert!(cue_spans(&conn).unwrap().is_empty());
    }

    /// A vanished image takes every subsong of it, spans included.
    #[test]
    fn removing_an_image_takes_all_its_subsongs() {
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        let image = "/m/Album/disc.flac";
        insert_batch(
            &mut conn,
            &[
                cue_row(image, 1, 0, Some(180_000)),
                cue_row(image, 2, 180_000, None),
                row("/m/Album/loose.mp3", "X", "Album", 100),
            ],
        )
        .unwrap();

        assert_eq!(remove_subtree(&conn, Path::new(image)).unwrap(), 2);
        assert_eq!(count(&conn).unwrap(), 1);
        assert!(cue_spans(&conn).unwrap().is_empty());
    }

    /// The projection stores the subsong number densely and the spans
    /// sparsely, so a library of plain files holds an empty map.
    #[test]
    fn the_projection_carries_subs_dense_and_spans_sparse() {
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        let image = "/m/Album/disc.flac";
        insert_batch(
            &mut conn,
            &[
                row("/m/Album/loose.mp3", "X", "Album", 100),
                cue_row(image, 1, 0, Some(180_000)),
                cue_row(image, 2, 180_000, None),
            ],
        )
        .unwrap();

        let p = crate::projection::Projection::load_serial(&conn, false).unwrap();
        assert_eq!(p.sub, [0, 1, 2]);
        assert_eq!(p.resolve(2).sub, 2);
        assert_eq!(p.spans.len(), 2, "only the cue rows hold a span");
        assert_eq!(p.span(0), None, "a plain file is not in the map");
        assert_eq!(
            p.span(1),
            Some(crate::cue::Span {
                start_ms: 0,
                end_ms: Some(180_000)
            })
        );
    }

    /// The edit path's landing half: committed changes move exactly their
    /// columns, the reloaded projection shows them, and everything else
    /// holds still.
    #[test]
    fn apply_changes_moves_only_named_columns() {
        use crate::writer::{Change, Field};
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        let mut before = row("/m/a/1.mp3", "X", "Album", 100);
        before.title = "Before".into();
        before.artist = "Someone".into();
        before.year = 1999;
        insert_batch(&mut conn, &[before]).unwrap();
        let id = id_for_path(&conn, crate::cue::LOCAL, "/m/a/1.mp3")
            .unwrap()
            .unwrap();

        apply_changes(
            &conn,
            id,
            &[
                Change {
                    field: Field::Title,
                    value: Some("After".into()),
                },
                Change {
                    field: Field::Year,
                    value: Some("01.05.2020".into()),
                },
                Change {
                    field: Field::TrackNo,
                    value: Some("5/12".into()),
                },
                Change {
                    field: Field::AlbumArtist,
                    value: None,
                },
                Change {
                    field: Field::Composer,
                    value: Some("no column".into()),
                },
            ],
        )
        .unwrap();

        let p = crate::projection::Projection::load_serial(&conn, false).unwrap();
        let v = p.resolve(0);
        assert_eq!(v.title, "After");
        assert_eq!(v.year, 2020, "a day-first date lands as its year");
        assert_eq!(v.track_no, 5, "a track fraction lands as its number");
        assert_eq!(
            v.album_artist, "Someone",
            "a cleared album artist falls back to the artist"
        );
        assert_eq!(
            (v.artist, v.album),
            ("Someone", "Album"),
            "untouched columns hold"
        );
    }

    #[test]
    fn apply_changes_lands_a_comment_without_a_rescan() {
        use crate::writer::{Change, Field};
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        let mut before = row("/m/a/1.mp3", "X", "Album", 100);
        before.comment = "P_chill".into();
        insert_batch(&mut conn, &[before]).unwrap();
        let id = id_for_path(&conn, crate::cue::LOCAL, "/m/a/1.mp3")
            .unwrap()
            .unwrap();

        let p = crate::projection::Projection::load_serial(&conn, false).unwrap();
        assert_eq!(p.resolve(0).comment, "P_chill", "the insert carries it");

        apply_changes(
            &conn,
            id,
            &[Change {
                field: Field::Comment,
                value: Some("  P_dnb, P_chill \n".into()),
            }],
        )
        .unwrap();
        let p = crate::projection::Projection::load_serial(&conn, false).unwrap();
        assert_eq!(
            p.resolve(0).comment,
            "P_dnb, P_chill",
            "trimmed like a scan"
        );

        apply_changes(
            &conn,
            id,
            &[Change {
                field: Field::Comment,
                value: None,
            }],
        )
        .unwrap();
        let p = crate::projection::Projection::load_serial(&conn, false).unwrap();
        assert_eq!(p.resolve(0).comment, "");
    }

    /// A cleared album artist falls back to the track artist, and the sort
    /// name has to follow it: leaving the compilation's sort name behind
    /// would file the row under a name it no longer carries.
    #[test]
    fn clearing_the_album_artist_takes_its_sort_name_too() {
        use crate::writer::{Change, Field};
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        let mut before = row("/m/a/1.mp3", "Various Artists", "Album", 100);
        before.artist = "Kenshi Yonezu".into();
        before.artist_sort = "Yonezu, Kenshi".into();
        before.album_artist_sort = "Various Artists".into();
        insert_batch(&mut conn, &[before]).unwrap();
        let id = id_for_path(&conn, crate::cue::LOCAL, "/m/a/1.mp3")
            .unwrap()
            .unwrap();

        apply_changes(
            &conn,
            id,
            &[Change {
                field: Field::AlbumArtist,
                value: None,
            }],
        )
        .unwrap();

        let (album_artist, sort): (String, String) = conn
            .query_row(
                "SELECT album_artist, album_artist_sort FROM tracks WHERE id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(album_artist, "Kenshi Yonezu");
        assert_eq!(sort, "Yonezu, Kenshi");
    }

    /// The storage page's numbers: every btree charged to the thing it
    /// belongs to, indexes counted against the table they cover, and the
    /// buckets plus the free pages accounting for the whole file. That last
    /// part keeps the readout honest: a table no bucket claims would
    /// otherwise just go missing from the total.
    #[test]
    fn the_storage_breakdown_accounts_for_every_page() {
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        // Enough rows that a table is more than the one page it starts on,
        // and vectors as wide as the model rox ships, so the acoustic bucket
        // dwarfs the catalog the way it does on a real library.
        let rows: Vec<TrackRow> = (0..200)
            .map(|i| row(&format!("/m/{i}.mp3"), "A", "Album", 100))
            .collect();
        insert_batch(&mut conn, &rows).unwrap();
        let ids = all_ids(&conn).unwrap();
        for id in &ids {
            crate::embeddings::upsert(&conn, *id, "m", &vec![0.5; 512]).unwrap();
        }
        let list = crate::playlists::create(&conn, "Mix", 1).unwrap();
        crate::playlists::add(&mut conn, list, &ids, 1).unwrap();
        for id in &ids {
            crate::listens::append(
                &conn,
                &crate::listens::Listen {
                    track_id: *id,
                    played_at: 1,
                    title: "T".into(),
                    artist: "A".into(),
                    album: "Album".into(),
                    genre: "g".into(),
                    path: format!("/m/{id}.mp3"),
                },
            )
            .unwrap();
        }
        crate::genre_meta::set_alias(&conn, "Rock", "rock").unwrap();

        let page_size: u64 = conn
            .pragma_query_value(None, "page_size", |r| r.get::<_, i64>(0))
            .unwrap() as u64;
        let file = |conn: &Connection| -> u64 {
            conn.pragma_query_value(None, "page_count", |r| r.get::<_, i64>(0))
                .unwrap() as u64
                * page_size
        };

        let used = storage_breakdown(&conn).unwrap();
        assert_eq!(used.total(), file(&conn), "every page lands in some bucket");
        assert_eq!(used.free, 0, "a database nothing has deleted from");
        assert!(
            used.acoustic > used.catalog,
            "512 floats a track outweighs the tags, got {} against {}",
            used.acoustic,
            used.catalog
        );
        for (name, bytes) in [
            ("catalog", used.catalog),
            ("playlists", used.playlists),
            ("history", used.history),
            ("genres", used.genres),
        ] {
            assert!(bytes > 0, "{name} holds rows and so holds pages");
        }
        // The catalog's own unique index is charged to the catalog rather
        // than to a bucket of its own: the page comes back when the tracks
        // are dropped.
        let index: i64 = conn
            .query_row(
                "SELECT SUM(pgsize) FROM dbstat('main', 1)
                 WHERE name = 'sqlite_autoindex_tracks_1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(index > 0, "the unique index over tracks holds pages");
        assert!(used.catalog > index as u64);

        // A delete without a vacuum moves pages from a bucket to the free
        // list and leaves the file exactly as big, which is the case the
        // free number exists to explain.
        let before = file(&conn);
        conn.execute("DELETE FROM embeddings", []).unwrap();
        let after = storage_breakdown(&conn).unwrap();
        assert_eq!(after.total(), before, "the file kept every page");
        assert!(after.acoustic < used.acoustic / 2);
        assert!(
            after.free > used.acoustic / 2,
            "the vectors' pages are free"
        );
    }

    /// A remote row whose path string reads exactly like a scanned file's
    /// is a second row, not a collision. The unique key is (source, path,
    /// sub), so this is the whole reason the source is on the key.
    #[test]
    fn a_remote_row_and_a_local_one_can_share_a_path() {
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();

        insert_batch(&mut conn, &[row("/m/a/1.mp3", "A", "Album", 10)]).unwrap();

        let mut remote = row("/m/a/1.mp3", "A", "Album", 0);
        remote.remote_url = "https://host/stream/1".into();
        upsert_source_rows(&mut conn, "subsonic:home", &[remote]).unwrap();

        let rows: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM tracks WHERE path = '/m/a/1.mp3'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rows, 2, "one row per source");

        assert_eq!(
            sources(&conn).unwrap(),
            vec![("local".to_string(), 1), ("subsonic:home".to_string(), 1)]
        );
    }

    /// A sync reconciles by listing what it still has. What it stopped
    /// listing goes, and nothing outside its own source moves.
    #[test]
    fn prune_source_only_touches_its_own_rows() {
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();

        insert_batch(&mut conn, &[row("/m/a/1.mp3", "A", "Album", 10)]).unwrap();
        upsert_source_rows(
            &mut conn,
            "subsonic:home",
            &[
                row("keep-1", "A", "Album", 0),
                row("drop-1", "A", "Album", 0),
            ],
        )
        .unwrap();
        upsert_source_rows(&mut conn, "radio", &[row("station-1", "A", "Album", 0)]).unwrap();

        let keep = std::collections::HashSet::from(["keep-1".to_string()]);
        assert_eq!(prune_source(&mut conn, "subsonic:home", &keep).unwrap(), 1);

        assert_eq!(
            sources(&conn).unwrap(),
            vec![
                ("local".to_string(), 1),
                ("radio".to_string(), 1),
                ("subsonic:home".to_string(), 1),
            ]
        );
    }

    /// The whole identity hop in one walk: two rows sharing a path string,
    /// a projection over both that resolves each row to its own source, and
    /// `locators_for` handing back a file for one and a URL for the other.
    #[test]
    fn locators_for_answers_per_row() {
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();

        insert_batch(&mut conn, &[row("/m/a/1.mp3", "A", "Album", 10)]).unwrap();

        let mut station = row("/m/a/1.mp3", "A", "Album", 0);
        station.remote_url = "https://host/stream/1".into();
        station.remote_live = true;
        upsert_source_rows(&mut conn, "radio", &[station]).unwrap();

        let local_id = id_for_path(&conn, crate::cue::LOCAL, "/m/a/1.mp3")
            .unwrap()
            .unwrap();
        let remote_id = id_for_path(&conn, "radio", "/m/a/1.mp3").unwrap().unwrap();
        assert_ne!(local_id, remote_id);

        // The projection knows which is which without going back to SQLite.
        let p = crate::projection::Projection::load_serial(&conn, false).unwrap();
        let source_of = |id: i64| {
            let row = p.db_id.iter().position(|&d| d == id).unwrap();
            p.resolve(row as u32).source.to_string()
        };
        assert_eq!(source_of(local_id), "local");
        assert_eq!(source_of(remote_id), "radio");

        let locators = locators_for(&conn, &[local_id, remote_id]).unwrap();
        assert_eq!(
            locators[0],
            crate::locator::Locator::Local(PathBuf::from("/m/a/1.mp3"))
        );
        assert_eq!(
            locators[1],
            crate::locator::Locator::Remote(crate::locator::Remote {
                url: "https://host/stream/1".into(),
                headers: Vec::new(),
                hint: String::new(),
                live: true,
            })
        );

        // The key off an id carries the source the same way round.
        assert_eq!(
            &*key_for_id(&conn, remote_id).unwrap().unwrap().source,
            "radio"
        );
    }

    #[test]
    fn locators_for_answers_a_plugin_row_by_its_key() {
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();

        let mut served = row("tr-7", "A", "Album", 0);
        served.remote_url = "https://srv/rest/stream.view?id=tr-7".into();
        upsert_source_rows(&mut conn, "subsonic:home", &[served]).unwrap();

        let mut station = row("jazz", "A", "Album", 0);
        station.remote_url = "https://host/jazz".into();
        station.remote_live = true;
        upsert_source_rows(&mut conn, "radio", &[station]).unwrap();

        // A plugin row never carries a URL; the live flag is all it keeps.
        let mut stream = row("album/a.flac", "A", "Album", 0);
        stream.remote_live = true;
        upsert_source_rows(&mut conn, "plugin:demo", &[stream]).unwrap();

        let id = |source: &str, path: &str| id_for_path(&conn, source, path).unwrap().unwrap();
        let ids = [
            id("subsonic:home", "tr-7"),
            id("radio", "jazz"),
            id("plugin:demo", "album/a.flac"),
        ];

        let locators = locators_for(&conn, &ids).unwrap();
        assert_eq!(
            locators[0],
            crate::locator::Locator::Remote(crate::locator::Remote {
                url: "https://srv/rest/stream.view?id=tr-7".into(),
                headers: Vec::new(),
                hint: String::new(),
                live: false,
            })
        );
        assert_eq!(
            locators[1],
            crate::locator::Locator::Remote(crate::locator::Remote {
                url: "https://host/jazz".into(),
                headers: Vec::new(),
                hint: String::new(),
                live: true,
            })
        );
        assert_eq!(
            locators[2],
            crate::locator::Locator::Plugin(crate::locator::PluginStream {
                source: "plugin:demo".into(),
                key: "album/a.flac".into(),
                live: true,
                duration_ms: None,
            })
        );
    }
}
