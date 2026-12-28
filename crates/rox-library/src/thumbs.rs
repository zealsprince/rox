use std::path::Path;
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

use rusqlite::{Connection, OptionalExtension};

use crate::art;

pub const SIZE: u32 = 256;

const QUALITY: u8 = 85;

pub fn open(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open(path)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    init_schema(&conn)?;

    drop_orphans(&conn)?;
    Ok(conn)
}

/// A DELETE with the same condition walks the images themselves, a page read apart for each:
/// 8,500 reads and 1.3 s on 8,000 covers with a cold cache, before the window is up. The names
/// alone come off the index.
const ORPHANS: &str = "SELECT hash FROM images WHERE hash NOT IN
     (SELECT art_hash FROM thumbs WHERE art_hash <> 0)";

fn drop_orphans(conn: &Connection) -> rusqlite::Result<()> {
    let orphans: Vec<i64> = conn
        .prepare(ORPHANS)?
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    if orphans.is_empty() {
        return Ok(());
    }

    let tx = conn.unchecked_transaction()?;
    {
        let mut delete = tx.prepare("DELETE FROM images WHERE hash = ?1")?;
        for hash in orphans {
            delete.execute([hash])?;
        }
    }
    tx.commit()
}

/// Where 1.36.5, the last 1.x release, leaves thumbs.db.
const LAST_V1_VERSION: i64 = 2;

/// The first step makes the schema 1.36.4 left at step 2 in one go and is stamped 2.
const MIGRATIONS: &[crate::migrate::Migration] = &[
    crate::migrate::Migration {
        name: "baseline-1.36.4",
        up: |conn| conn.execute_batch(SCHEMA_1_36_4),
        rescan: false,
    },
    // A row holds while the file or folder it names is unchanged. These name one that can resolve
    // to another picture: a folder with only a GIF, and a moving picture beside a still.
    crate::migrate::Migration {
        name: "stills-beside-moving-covers",
        up: |conn| {
            conn.execute_batch(
                "DELETE FROM thumbs WHERE art_path <> '' AND (art_hash = 0
                     OR art_path LIKE '%.webp' OR art_path LIKE '%.png');",
            )
        },
        rescan: false,
    },
    crate::migrate::Migration {
        name: "images-by-name",
        up: |conn| conn.execute_batch("CREATE INDEX images_hash ON images(hash);"),
        rescan: false,
    },
];

const SCHEMA_1_36_4: &str = "
    CREATE TABLE thumbs (
        path      TEXT PRIMARY KEY,
        mtime     INTEGER NOT NULL,
        size      INTEGER NOT NULL,
        art_path  TEXT NOT NULL DEFAULT '',
        art_mtime INTEGER NOT NULL DEFAULT 0,
        art_size  INTEGER NOT NULL DEFAULT 0,
        art_hash  INTEGER NOT NULL DEFAULT 0
    );
    CREATE TABLE images (
        hash  INTEGER PRIMARY KEY,
        image BLOB NOT NULL
    );";

/// A file past the last step is a newer rox's, read with the columns this build knows.
fn init_schema(conn: &Connection) -> rusqlite::Result<()> {
    let current: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    let tables: i64 = conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table'",
        [],
        |row| row.get(0),
    )?;

    // An older 1.x cache has no steps left to climb, and every row in it can be made again.
    let stale = current < LAST_V1_VERSION && (current > 0 || tables > 0);
    if stale {
        log::info!("thumbs: version {current} is older than {LAST_V1_VERSION}, starting over");

        let tx = conn.unchecked_transaction()?;
        tx.execute_batch("DROP TABLE IF EXISTS thumbs; DROP TABLE IF EXISTS images;")?;
        tx.pragma_update(None, "user_version", 0)?;
        tx.commit()?;
    }

    crate::migrate::run_from_with_rescan(conn, LAST_V1_VERSION, MIGRATIONS, |_| Ok(()))?;

    if stale {
        conn.execute_batch("VACUUM;")?;
    }
    Ok(())
}

fn content_hash(bytes: &[u8]) -> i64 {
    match crate::hash::fnv1a(bytes) {
        0 => 1,
        hash => hash as i64,
    }
}

/// Whether a file as the library last read it has its answer stored, a cover or none. Looks at
/// nothing outside the database, so a cover beside the file that changed since isn't noticed:
/// `thumbnail` checks that when the cover is shown.
pub fn is_stored(conn: &Mutex<Connection>, path: &str, mtime: i64, size: i64) -> bool {
    let conn = conn.lock().unwrap();

    conn.prepare_cached("SELECT 1 FROM thumbs WHERE path = ?1 AND mtime = ?2 AND size = ?3")
        .and_then(|mut stmt| stmt.exists(rusqlite::params![path, mtime, size]))
        .unwrap_or(false)
}

pub fn thumbnail(conn: &Mutex<Connection>, path: &Path) -> Option<Vec<u8>> {
    let Ok(meta) = std::fs::metadata(path) else {
        return stored(conn, &path.to_string_lossy());
    };

    let size = meta.len() as i64;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let key = path.to_string_lossy();
    {
        let conn = conn.lock().unwrap();
        let cached: Option<(String, i64, i64, Option<Vec<u8>>)> = conn
            .prepare_cached(
                "SELECT t.art_path, t.art_mtime, t.art_size, i.image
                 FROM thumbs t LEFT JOIN images i ON i.hash = t.art_hash
                 WHERE t.path = ?1 AND t.mtime = ?2 AND t.size = ?3",
            )
            .ok()?
            .query_row(rusqlite::params![key, mtime, size], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .optional()
            .ok()?;
        if let Some((art_path, art_mtime, art_size, image)) = cached
            && (art_path.is_empty() || art::identity(Path::new(&art_path)) == (art_mtime, art_size))
        {
            return image.filter(|bytes| !bytes.is_empty());
        }
    }

    let (dir, dir_mtime, dir_size) = no_art_identity(path);
    let (art_hash, thumb, art_path, art_mtime, art_size, whole) = match art::cover_art_source(path)
    {
        art::Cover::Found { bytes, source, .. } => {
            let hash = content_hash(&bytes);

            let (art_path, art_mtime, art_size) = source_identity(&source);
            let written = if art_path.is_empty() {
                mtime
            } else {
                art_mtime
            };
            let whole = art::complete(&bytes) || settled(written);
            let pooled: Option<Vec<u8>> = {
                let conn = conn.lock().unwrap();

                conn.prepare_cached("SELECT image FROM images WHERE hash = ?1")
                    .ok()?
                    .query_row([hash], |r| r.get(0))
                    .optional()
                    .ok()?
            };
            let thumb = match pooled {
                Some(image) => image,
                None => {
                    let encoded = encode(&bytes, false).unwrap_or_default();
                    if whole {
                        let conn = conn.lock().unwrap();
                        conn.prepare_cached(
                            "INSERT OR IGNORE INTO images (hash, image) VALUES (?1, ?2)",
                        )
                        .ok()?
                        .execute(rusqlite::params![hash, encoded])
                        .ok()?;
                    }
                    encoded
                }
            };
            (hash, thumb, art_path, art_mtime, art_size, whole)
        }
        // A preallocated download: the folder mtime won't move again when the bytes land, so a
        // negative entry now would stick forever.
        art::Cover::Settling => (0, Vec::new(), dir, dir_mtime, dir_size, false),
        art::Cover::None => (0, Vec::new(), dir, dir_mtime, dir_size, true),
    };
    if whole {
        let conn = conn.lock().unwrap();
        conn.prepare_cached(
            "INSERT OR REPLACE INTO thumbs \
             (path, mtime, size, art_path, art_mtime, art_size, art_hash) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )
        .ok()?
        .execute(rusqlite::params![
            key, mtime, size, art_path, art_mtime, art_size, art_hash
        ])
        .ok()?;
    }
    (!thumb.is_empty()).then_some(thumb)
}

fn stored(conn: &Mutex<Connection>, key: &str) -> Option<Vec<u8>> {
    let conn = conn.lock().unwrap();

    let image: Vec<u8> = conn
        .prepare_cached(
            "SELECT i.image FROM thumbs t JOIN images i ON i.hash = t.art_hash
             WHERE t.path = ?1",
        )
        .ok()?
        .query_row([key], |r| r.get(0))
        .optional()
        .ok()??;

    (!image.is_empty()).then_some(image)
}

pub fn store_bytes(conn: &Connection, bytes: &[u8], key: &str) -> Option<Vec<u8>> {
    store(conn, bytes, key, false)
}

/// gpui clips to rectangles, so a picture that isn't square can't keep a tile's rounded corners.
pub fn store_square(conn: &Connection, bytes: &[u8], key: &str) -> Option<Vec<u8>> {
    store(conn, bytes, key, true)
}

const SQUARE: i64 = 0x5351_5541_5245_0000;

fn store(conn: &Connection, bytes: &[u8], key: &str, square: bool) -> Option<Vec<u8>> {
    let hash = match square {
        true => match content_hash(bytes) ^ SQUARE {
            0 => 1,
            hash => hash,
        },
        false => content_hash(bytes),
    };

    let pooled: Option<Vec<u8>> = conn
        .prepare_cached("SELECT image FROM images WHERE hash = ?1")
        .ok()?
        .query_row([hash], |r| r.get(0))
        .optional()
        .ok()?;

    let thumb = match pooled {
        Some(image) => image,

        None => {
            let encoded = encode(bytes, square).unwrap_or_default();
            conn.prepare_cached("INSERT OR IGNORE INTO images (hash, image) VALUES (?1, ?2)")
                .ok()?
                .execute(rusqlite::params![hash, encoded])
                .ok()?;

            encoded
        }
    };

    conn.prepare_cached(
        "INSERT OR REPLACE INTO thumbs \
         (path, mtime, size, art_path, art_mtime, art_size, art_hash) \
         VALUES (?1, 0, 0, '', 0, 0, ?2)",
    )
    .ok()?
    .execute(rusqlite::params![key, hash])
    .ok()?;

    (!thumb.is_empty()).then_some(thumb)
}

pub fn clear(conn: &Mutex<Connection>) {
    let conn = conn.lock().unwrap();
    let _ = conn.execute("DELETE FROM thumbs", []);
    let _ = conn.execute("DELETE FROM images", []);
    let _ = conn.execute_batch("VACUUM;");
}

/// How long a cover's file goes unwritten before it's taken as it is.
const SETTLED_SECS: i64 = 60;

/// Some whole covers don't end the way their format says, and a broken one never will. Without
/// this they'd be decoded again on every sweep. A write after this changes the file's identity,
/// so the cover is read again.
fn settled(written: i64) -> bool {
    let now = std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64);
    now - written > SETTLED_SECS
}

fn source_identity(source: &art::ArtSource) -> (String, i64, i64) {
    match source {
        art::ArtSource::Embedded => (String::new(), 0, 0),
        art::ArtSource::Folder { file, mtime, size } => {
            (file.to_string_lossy().into_owned(), *mtime, *size)
        }
    }
}

fn no_art_identity(path: &Path) -> (String, i64, i64) {
    match path.parent() {
        Some(dir) => {
            let (mtime, size) = art::identity(dir);
            (dir.to_string_lossy().into_owned(), mtime, size)
        }
        None => (String::new(), 0, 0),
    }
}

fn encode(bytes: &[u8], square: bool) -> Option<Vec<u8>> {
    let mut cover = image::load_from_memory(bytes).ok()?;
    if square {
        let side = cover.width().min(cover.height());
        cover = cover.crop_imm(
            (cover.width() - side) / 2,
            (cover.height() - side) / 2,
            side,
            side,
        );
    }

    let small = cover.thumbnail(SIZE, SIZE).into_rgb8();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, QUALITY)
        .encode(
            small.as_raw(),
            small.width(),
            small.height(),
            image::ExtendedColorType::Rgb8,
        )
        .ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(conn: &Mutex<Connection>, table: &str) -> i64 {
        conn.lock()
            .unwrap()
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    }

    fn jpeg(side: u32, seed: u8) -> Vec<u8> {
        let pixels: Vec<u8> = (0..side * side * 3)
            .map(|i| (i as u8).wrapping_mul(7).wrapping_add(seed))
            .collect();
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90)
            .encode(&pixels, side, side, image::ExtendedColorType::Rgb8)
            .unwrap();
        out
    }

    /// 1.36.4's own two steps, as it ran them.
    const STEPS_1_36_4: &[crate::migrate::Migration] = &[
        crate::migrate::Migration {
            name: "baseline",
            up: step_1,
            rescan: false,
        },
        crate::migrate::Migration {
            name: "dedup-images",
            up: step_2,
            rescan: false,
        },
    ];

    fn step_1(conn: &Connection) -> rusqlite::Result<()> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS thumbs (
                path      TEXT PRIMARY KEY,
                mtime     INTEGER NOT NULL,
                size      INTEGER NOT NULL,
                art_path  TEXT NOT NULL DEFAULT '',
                art_mtime INTEGER NOT NULL DEFAULT 0,
                art_size  INTEGER NOT NULL DEFAULT 0,
                image     BLOB NOT NULL
            );",
        )?;

        for column in [
            "ALTER TABLE thumbs ADD COLUMN art_path TEXT NOT NULL DEFAULT ''",
            "ALTER TABLE thumbs ADD COLUMN art_mtime INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE thumbs ADD COLUMN art_size INTEGER NOT NULL DEFAULT 0",
        ] {
            let _ = conn.execute(column, []);
        }
        Ok(())
    }

    fn step_2(conn: &Connection) -> rusqlite::Result<()> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS images (
                hash  INTEGER PRIMARY KEY,
                image BLOB NOT NULL
            );
            ALTER TABLE thumbs ADD COLUMN art_hash INTEGER NOT NULL DEFAULT 0;",
        )?;

        let mut keyed: Vec<(String, i64)> = Vec::new();
        {
            let mut read =
                conn.prepare("SELECT path, image FROM thumbs WHERE length(image) > 0")?;
            let mut pool =
                conn.prepare("INSERT OR IGNORE INTO images (hash, image) VALUES (?1, ?2)")?;
            let mut rows = read.query([])?;
            while let Some(row) = rows.next()? {
                let path: String = row.get(0)?;
                let blob: Vec<u8> = row.get(1)?;
                let hash = content_hash(&blob);
                pool.execute(rusqlite::params![hash, blob])?;
                keyed.push((path, hash));
            }
        }
        {
            let mut set = conn.prepare("UPDATE thumbs SET art_hash = ?2 WHERE path = ?1")?;
            for (path, hash) in keyed {
                set.execute(rusqlite::params![path, hash])?;
            }
        }
        conn.execute_batch("ALTER TABLE thumbs DROP COLUMN image;")?;
        Ok(())
    }

    /// sqlite_master with each statement's spacing evened out, every table's and index's columns,
    /// and the version. SQLite edits a table's text in place on ALTER, which leaves 1.36.4's
    /// spaced differently from the baseline's.
    fn schema_of(conn: &Connection) -> Vec<String> {
        let mut out = vec![format!(
            "version {}",
            conn.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
                .unwrap()
        )];

        let master: Vec<(String, String, Option<String>)> = conn
            .prepare("SELECT type, name, sql FROM sqlite_master ORDER BY rowid")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();

        for (kind, name, sql) in master {
            let sql = sql.map(|sql| {
                let spaced = sql.split_whitespace().collect::<Vec<_>>().join(" ");
                spaced.replace("( ", "(").replace(" )", ")")
            });
            out.push(format!("{kind} {name} {sql:?}"));

            let pragma = if kind == "table" {
                "table_xinfo"
            } else {
                "index_xinfo"
            };
            let mut columns = conn
                .prepare(&format!("PRAGMA {pragma}(\"{name}\")"))
                .unwrap();
            let width = columns.column_count();
            let rows = columns
                .query_map([], |row| {
                    let cells = (0..width).map(|i| row.get::<_, rusqlite::types::Value>(i));
                    Ok(format!(
                        "  {:?}",
                        cells.collect::<rusqlite::Result<Vec<_>>>()?
                    ))
                })
                .unwrap();
            out.extend(rows.map(Result::unwrap));
        }
        out
    }

    fn left_by_1_36_4(db: &Path) -> Connection {
        let conn = Connection::open(db).unwrap();
        crate::migrate::run(&conn, STEPS_1_36_4).unwrap();
        conn
    }

    fn version(conn: &Connection) -> i64 {
        conn.pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap()
    }

    #[test]
    fn the_baseline_builds_what_1_36_4_left_at_step_2() {
        let tmp = tempfile::tempdir().unwrap();
        let old = left_by_1_36_4(&tmp.path().join("old.db"));

        let fresh = Connection::open(tmp.path().join("fresh.db")).unwrap();
        crate::migrate::run_from_with_rescan(&fresh, LAST_V1_VERSION, &MIGRATIONS[..1], |_| Ok(()))
            .unwrap();

        assert_eq!(version(&old), 2);
        assert_eq!(schema_of(&fresh), schema_of(&old));
    }

    #[test]
    fn a_cache_1_36_4_left_gains_the_later_steps_and_keeps_its_rows() {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("thumbs.db");
        let reference = Connection::open_in_memory().unwrap();
        init_schema(&reference).unwrap();
        {
            let conn = left_by_1_36_4(&db);
            conn.execute_batch(
                "INSERT INTO images (hash, image) VALUES (7, x'0102');
                 INSERT INTO thumbs (path, mtime, size, art_hash) VALUES ('sg-1', 0, 0, 7);",
            )
            .unwrap();
        }

        let conn = Mutex::new(open(&db).unwrap());

        assert_eq!(schema_of(&conn.lock().unwrap()), schema_of(&reference));
        assert_eq!(thumbnail(&conn, Path::new("sg-1")), Some(vec![1, 2]));
    }

    #[test]
    fn a_row_that_can_resolve_to_another_picture_is_looked_up_again() {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("thumbs.db");
        left_by_1_36_4(&db)
            .execute_batch(
                "INSERT INTO thumbs (path, mtime, size, art_path, art_hash) VALUES
                     ('no-cover', 1, 1, '/m/a', 0), ('moving', 1, 1, '/m/b/cover.webp', 7),
                     ('jpeg', 1, 1, '/m/c/cover.jpg', 7), ('embedded', 1, 1, '', 7),
                     ('bare-server-row', 0, 0, '', 0);",
            )
            .unwrap();

        let conn = open(&db).unwrap();
        let left: Vec<String> = conn
            .prepare("SELECT path FROM thumbs ORDER BY path")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();

        assert_eq!(left, ["bare-server-row", "embedded", "jpeg"]);
    }

    #[test]
    fn an_older_cache_is_replaced_by_an_empty_one_that_works() {
        let tmp = tempfile::tempdir().unwrap();
        let reference = Connection::open(tmp.path().join("reference.db")).unwrap();
        init_schema(&reference).unwrap();

        // Step 1 only, as 1.3.x left it, and a cache from before the steps, at version 0.
        for (name, stepped) in [("at-1.db", true), ("at-0.db", false)] {
            let db = tmp.path().join(name);
            {
                let conn = Connection::open(&db).unwrap();
                if stepped {
                    crate::migrate::run(&conn, &STEPS_1_36_4[..1]).unwrap();
                } else {
                    conn.execute_batch(
                        "CREATE TABLE thumbs (path TEXT PRIMARY KEY, mtime INTEGER NOT NULL,
                                              size INTEGER NOT NULL, image BLOB NOT NULL);",
                    )
                    .unwrap();
                }
                conn.execute(
                    "INSERT INTO thumbs (path, mtime, size, image) VALUES ('sg-1', 0, 0, x'01')",
                    [],
                )
                .unwrap();
                assert_eq!(version(&conn), i64::from(stepped));
            }

            let conn = open(&db).unwrap();
            assert_eq!(schema_of(&conn), schema_of(&reference), "{name}");

            let conn = Mutex::new(conn);
            assert_eq!(count(&conn, "thumbs"), 0, "{name}");
            assert!(store_bytes(&conn.lock().unwrap(), &jpeg(8, 1), "sg-2").is_some());
            assert!(thumbnail(&conn, Path::new("sg-2")).is_some(), "{name}");
        }
    }

    #[test]
    fn a_newer_roxs_cache_is_read_as_it_stands() {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("thumbs.db");
        let before = {
            let conn = Connection::open(&db).unwrap();
            init_schema(&conn).unwrap();
            conn.execute_batch(
                "ALTER TABLE thumbs ADD COLUMN later TEXT NOT NULL DEFAULT '';
                 PRAGMA user_version = 5;
                 INSERT INTO images (hash, image) VALUES (7, x'0102');
                 INSERT INTO thumbs (path, mtime, size, art_hash) VALUES ('sg-1', 0, 0, 7);",
            )
            .unwrap();
            schema_of(&conn)
        };

        let conn = Mutex::new(open(&db).unwrap());

        assert_eq!(schema_of(&conn.lock().unwrap()), before);
        assert_eq!(thumbnail(&conn, Path::new("sg-1")), Some(vec![1, 2]));
    }

    #[test]
    fn the_orphan_check_reads_no_images() {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();

        let plan: Vec<String> = conn
            .prepare(&format!("EXPLAIN QUERY PLAN {ORPHANS}"))
            .unwrap()
            .query_map([], |row| row.get(3))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        let on_images: Vec<&String> = plan.iter().filter(|line| line.contains("images")).collect();

        assert_eq!(on_images, ["SCAN images USING COVERING INDEX images_hash"]);
    }

    #[test]
    fn a_stored_answer_stands_until_the_library_reads_the_file_again() {
        let tmp = tempfile::tempdir().unwrap();
        let track = tmp.path().join("1.mp3");
        std::fs::write(&track, b"not audio").unwrap();
        let key = track.to_string_lossy();
        let meta = std::fs::metadata(&track).unwrap();
        let mtime = meta.modified().unwrap().duration_since(UNIX_EPOCH);
        let (mtime, size) = (mtime.unwrap().as_secs() as i64, meta.len() as i64);

        let conn = Mutex::new(open(&tmp.path().join("thumbs.db")).unwrap());
        assert!(!is_stored(&conn, &key, mtime, size));

        assert!(thumbnail(&conn, &track).is_none());
        assert!(is_stored(&conn, &key, mtime, size), "no art is an answer");
        assert!(!is_stored(&conn, &key, mtime + 1, size));
        assert!(!is_stored(&conn, &key, mtime, size + 1));
    }

    #[test]
    fn identical_covers_pool_one_image() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("rox-thumbs-pool");
        let _ = std::fs::remove_dir_all(&dir);
        let (a, b) = (dir.join("a"), dir.join("b"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let cover = jpeg(8, 1);
        std::fs::write(a.join("cover.jpg"), &cover).unwrap();
        std::fs::write(b.join("cover.jpg"), &cover).unwrap();
        for track in [a.join("1.mp3"), a.join("2.mp3"), b.join("1.mp3")] {
            std::fs::write(track, b"not audio").unwrap();
        }

        let conn = Mutex::new(open(&dir.join("thumbs.db")).unwrap());
        let first = thumbnail(&conn, &a.join("1.mp3")).expect("a thumbnail");
        assert_eq!(thumbnail(&conn, &a.join("2.mp3")).as_ref(), Some(&first));
        assert_eq!(thumbnail(&conn, &b.join("1.mp3")).as_ref(), Some(&first));
        assert_eq!(count(&conn, "thumbs"), 3, "each track keeps its own row");
        assert_eq!(
            count(&conn, "images"),
            1,
            "one pooled image serves all three"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_half_written_cover_caches_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("rox-thumbs-partial");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let track = dir.join("1.mp3");
        std::fs::write(&track, b"not audio").unwrap();
        let cover = jpeg(64, 1);
        std::fs::write(dir.join("cover.jpg"), &cover[..cover.len() / 2]).unwrap();

        let conn = Mutex::new(open(&dir.join("thumbs.db")).unwrap());
        thumbnail(&conn, &track);
        assert_eq!(count(&conn, "thumbs"), 0, "the partial cover keys nothing");
        assert_eq!(count(&conn, "images"), 0, "and pools nothing");

        std::fs::write(dir.join("cover.jpg"), &cover).unwrap();
        let whole = thumbnail(&conn, &track).expect("a thumbnail");
        assert_eq!(count(&conn, "thumbs"), 1);
        assert_eq!(thumbnail(&conn, &track).as_ref(), Some(&whole));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unusual_ending_is_cached_once_its_file_settles() {
        let tmp = tempfile::tempdir().unwrap();
        let track = tmp.path().join("1.mp3");
        std::fs::write(&track, b"a").unwrap();

        let cover = tmp.path().join("cover.jpg");
        let mut bytes = jpeg(32, 9);
        bytes.extend([0; 200]);
        std::fs::write(&cover, &bytes).unwrap();

        let conn = Mutex::new(open(&tmp.path().join("thumbs.db")).unwrap());
        assert!(thumbnail(&conn, &track).is_some());
        assert_eq!(count(&conn, "thumbs"), 0, "it may still be on its way");

        let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        std::fs::File::options()
            .write(true)
            .open(&cover)
            .unwrap()
            .set_modified(hour_ago)
            .unwrap();
        let saved = thumbnail(&conn, &track).expect("a thumbnail");
        assert_eq!(count(&conn, "thumbs"), 1);

        std::fs::write(&cover, jpeg(48, 3)).unwrap();
        assert_ne!(thumbnail(&conn, &track), Some(saved), "a later write shows");
    }

    #[test]
    fn a_cover_with_no_image_bytes_yet_caches_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("rox-thumbs-preallocated");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let track = dir.join("1.mp3");
        std::fs::write(&track, b"not audio").unwrap();
        std::fs::write(dir.join("cover.jpg"), [0u8; 64]).unwrap();

        let conn = Mutex::new(open(&dir.join("thumbs.db")).unwrap());
        assert!(thumbnail(&conn, &track).is_none());
        assert_eq!(count(&conn, "thumbs"), 0, "the unfilled cover keys nothing");

        std::fs::write(dir.join("cover.jpg"), jpeg(8, 1)).unwrap();
        assert!(thumbnail(&conn, &track).is_some(), "the cover lands");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_artless_folder_caches_its_answer() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("rox-thumbs-artless");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let track = dir.join("1.mp3");
        std::fs::write(&track, b"not audio").unwrap();

        let conn = Mutex::new(open(&dir.join("thumbs.db")).unwrap());
        assert!(thumbnail(&conn, &track).is_none());
        assert_eq!(count(&conn, "thumbs"), 1, "the no-art answer is stored");
        assert_eq!(count(&conn, "images"), 0, "and references no image");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_non_file_key_reads_back_what_was_stored() {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();

        let stored = store_bytes(&conn, &jpeg(8, 1), "https://host/jazz").expect("a thumbnail");

        let conn = Mutex::new(conn);
        assert_eq!(
            thumbnail(&conn, Path::new("https://host/jazz")).as_ref(),
            Some(&stored),
            "the station's own key serves its picture"
        );
        assert!(
            thumbnail(&conn, Path::new("https://host/nothing")).is_none(),
            "a key nothing was stored under stays blank"
        );
    }

    #[test]
    fn a_square_crop_is_square_and_pools_apart_from_the_whole_picture() {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();

        let mut wide = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut wide, 90)
            .encode(&[128; 8 * 4 * 3], 8, 4, image::ExtendedColorType::Rgb8)
            .unwrap();

        let whole = store_bytes(&conn, &wide, "whole").expect("a thumbnail");
        let square = store_square(&conn, &wide, "square").expect("a thumbnail");

        let dims = |bytes: &[u8]| {
            let decoded = image::load_from_memory(bytes).unwrap();
            (decoded.width(), decoded.height())
        };
        assert_eq!(
            dims(&whole),
            (SIZE, SIZE / 2),
            "store_bytes keeps the picture's shape"
        );
        assert_eq!(
            dims(&square),
            (SIZE, SIZE),
            "store_square crops it to its centre"
        );
        assert_eq!(
            count(&Mutex::new(conn), "images"),
            2,
            "the crop and the whole pool apart"
        );
    }

    #[test]
    fn a_non_file_key_with_undecodable_bytes_reads_as_no_art() {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();

        assert!(store_bytes(&conn, b"not an image", "sg-1").is_none());

        let conn = Mutex::new(conn);
        assert!(thumbnail(&conn, Path::new("sg-1")).is_none());
    }

    #[test]
    fn changed_cover_regenerates_and_open_sweeps_orphans() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("rox-thumbs-sweep");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("thumbs.db");
        std::fs::write(dir.join("cover.jpg"), jpeg(8, 1)).unwrap();
        let track = dir.join("1.mp3");
        std::fs::write(&track, b"not audio").unwrap();

        let conn = Mutex::new(open(&db).unwrap());
        let old = thumbnail(&conn, &track).expect("a thumbnail");

        std::fs::write(dir.join("cover.jpg"), jpeg(16, 2)).unwrap();
        let new = thumbnail(&conn, &track).expect("a regenerated thumbnail");
        assert_ne!(old, new);
        assert_eq!(count(&conn, "images"), 2, "the old image lingers orphaned");

        drop(conn);
        let conn = Mutex::new(open(&db).unwrap());
        assert_eq!(count(&conn, "images"), 1, "reopening sweeps the orphan");
        assert_eq!(
            thumbnail(&conn, &track).as_ref(),
            Some(&new),
            "the live row still serves"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
