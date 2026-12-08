//! Reads a database's `user_version` from its files without SQLite. Opening it, even read-only,
//! can create the `-shm` file or replay the `-wal` into the database, and the launch check that
//! calls this must not change a folder it may refuse.
//!
//! The version can sit in the `-wal`, not yet copied into the database: 1.x leaves it there when
//! it's killed. So the newest committed copy of page 1 in the log wins over the database's own.

use std::io::{self, Read};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Peek {
    /// No file, or an empty one: SQLite reads both as a new database.
    Missing,

    /// Not a database SQLite would open. The library's own open says so and offers a fresh one.
    Damaged,

    /// The stamped version, and whether any table has ever been written (more than one page).
    Version { version: i64, pages: u64 },
}

const MAGIC: &[u8; 16] = b"SQLite format 3\0";
const HEADER: usize = 100;
const WAL_HEADER: usize = 32;
const FRAME_HEADER: usize = 24;

pub fn peek(db: &Path) -> io::Result<Peek> {
    let mut file = match std::fs::File::open(db) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Peek::Missing),
        Err(e) => return Err(e),
    };
    let length = file.metadata()?.len();
    if length == 0 {
        return Ok(Peek::Missing);
    }

    // Only the header: a library runs to hundreds of megabytes, and this runs at every launch.
    let mut header = [0u8; HEADER];
    if length < HEADER as u64 || file.read_exact(&mut header).is_err() || &header[..16] != MAGIC {
        return Ok(Peek::Damaged);
    }

    let page_size = page_size(u16::from_be_bytes([header[16], header[17]]));
    let mut pages = length / u64::from(page_size.max(512));

    if let Some(log) = read_wal(&sidecar(db, "-wal"))? {
        if let Some(committed) = log.page_one {
            header = committed;
        }
        pages = pages.max(log.pages);
    }

    let version = i64::from(i32::from_be_bytes([
        header[60], header[61], header[62], header[63],
    ]));

    Ok(Peek::Version { version, pages })
}

fn page_size(raw: u16) -> u32 {
    match raw {
        1 => 65536,
        n => u32::from(n),
    }
}

fn sidecar(db: &Path, suffix: &str) -> std::path::PathBuf {
    let mut name = db.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

struct Log {
    page_one: Option<[u8; HEADER]>,
    pages: u64,
}

/// Walks the log the way SQLite's recovery does: frames count while their salts match the
/// header and the running checksum holds, and only frames up to the last commit are real.
fn read_wal(path: &Path) -> io::Result<Option<Log>> {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let mut log_file = io::BufReader::new(file);

    let mut head = [0u8; WAL_HEADER];
    if log_file.read_exact(&mut head).is_err() {
        return Ok(None);
    }

    let word = |bytes: &[u8], at: usize| {
        u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
    };
    let magic = word(&head, 0);
    if magic & !1 != 0x377f_0682 {
        return Ok(None);
    }
    let big_endian = magic & 1 == 1;
    let page_size = word(&head, 8) as usize;
    if !(512..=65536).contains(&page_size) || !page_size.is_power_of_two() {
        return Ok(None);
    }

    let salts = (word(&head, 16), word(&head, 20));
    let mut sum = checksum(&head[..24], (0, 0), big_endian);
    if sum != (word(&head, 24), word(&head, 28)) {
        return Ok(None);
    }

    let mut log = Log {
        page_one: None,
        pages: 0,
    };
    let mut pending: Option<[u8; HEADER]> = None;
    let mut frame = vec![0u8; FRAME_HEADER + page_size];

    while log_file.read_exact(&mut frame).is_ok() {
        let page_no = word(&frame, 0);
        let commit_size = word(&frame, 4);
        if (word(&frame, 8), word(&frame, 12)) != salts {
            break;
        }

        sum = checksum(&frame[..8], sum, big_endian);
        let data = &frame[FRAME_HEADER..];
        sum = checksum(data, sum, big_endian);
        if sum != (word(&frame, 16), word(&frame, 20)) {
            break;
        }

        if page_no == 1 {
            pending = Some(
                data[..HEADER]
                    .try_into()
                    .expect("a page is longer than the header"),
            );
        }
        if commit_size != 0 {
            if pending.is_some() {
                log.page_one = pending;
            }
            log.pages = u64::from(commit_size);
        }
    }

    Ok(Some(log))
}

fn checksum(data: &[u8], (mut s0, mut s1): (u32, u32), big_endian: bool) -> (u32, u32) {
    let read = |raw: [u8; 4]| {
        if big_endian {
            u32::from_be_bytes(raw)
        } else {
            u32::from_le_bytes(raw)
        }
    };

    let (words, _) = data.as_chunks::<4>();
    let (pairs, _) = words.as_chunks::<2>();
    for [first, second] in pairs {
        s0 = s0.wrapping_add(read(*first)).wrapping_add(s1);
        s1 = s1.wrapping_add(read(*second)).wrapping_add(s0);
    }

    (s0, s1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    fn files(dir: &Path) -> Vec<(String, Vec<u8>)> {
        let mut found: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                (name, std::fs::read(entry.path()).unwrap())
            })
            .collect();
        found.sort();
        found
    }

    #[test]
    fn a_missing_or_empty_file_is_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        assert_eq!(peek(&db).unwrap(), Peek::Missing);

        std::fs::write(&db, b"").unwrap();
        assert_eq!(peek(&db).unwrap(), Peek::Missing);
    }

    #[test]
    fn garbage_is_damaged() {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        std::fs::write(&db, vec![7u8; 4096]).unwrap();
        assert_eq!(peek(&db).unwrap(), Peek::Damaged);
    }

    #[test]
    fn a_checkpointed_database_reads_from_its_header() {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        {
            let conn = Connection::open(&db).unwrap();
            conn.execute_batch("CREATE TABLE t (x); PRAGMA user_version = 31;")
                .unwrap();
        }

        let Peek::Version { version, pages } = peek(&db).unwrap() else {
            panic!("a version");
        };
        assert_eq!(version, 31);
        assert!(pages > 1);
    }

    /// A process killed with its writes still in the log: the copy is what it leaves behind.
    #[test]
    fn a_version_still_in_the_log_is_read_and_nothing_is_written() {
        let tmp = tempfile::tempdir().unwrap();
        let live = tmp.path().join("live");
        let left = tmp.path().join("left");
        std::fs::create_dir_all(&live).unwrap();
        std::fs::create_dir_all(&left).unwrap();

        let conn = Connection::open(live.join("library.db")).unwrap();
        conn.pragma_update(None, "journal_mode", "WAL").unwrap();
        conn.pragma_update(None, "wal_autocheckpoint", 0).unwrap();
        conn.execute_batch("CREATE TABLE t (x); PRAGMA user_version = 30;")
            .unwrap();
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .unwrap();
        conn.execute_batch("INSERT INTO t VALUES (1); PRAGMA user_version = 31;")
            .unwrap();
        for name in ["library.db", "library.db-wal"] {
            std::fs::copy(live.join(name), left.join(name)).unwrap();
        }
        drop(conn);

        let db = left.join("library.db");
        let header = std::fs::read(&db).unwrap();
        assert_eq!(
            &header[60..64],
            &30i32.to_be_bytes(),
            "the database itself is behind"
        );

        let before = files(&left);
        let Peek::Version { version, .. } = peek(&db).unwrap() else {
            panic!("a version");
        };
        assert_eq!(version, 31);
        assert_eq!(files(&left), before, "no -shm made, nothing replayed");
    }

    #[test]
    fn an_uncommitted_or_torn_tail_is_ignored() {
        let tmp = tempfile::tempdir().unwrap();
        let live = tmp.path().join("live");
        let left = tmp.path().join("left");
        std::fs::create_dir_all(&live).unwrap();
        std::fs::create_dir_all(&left).unwrap();

        let conn = Connection::open(live.join("library.db")).unwrap();
        conn.pragma_update(None, "journal_mode", "WAL").unwrap();
        conn.pragma_update(None, "wal_autocheckpoint", 0).unwrap();
        conn.execute_batch("CREATE TABLE t (x); PRAGMA user_version = 30;")
            .unwrap();
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .unwrap();
        conn.execute_batch("PRAGMA user_version = 31;").unwrap();
        for name in ["library.db", "library.db-wal"] {
            std::fs::copy(live.join(name), left.join(name)).unwrap();
        }
        drop(conn);

        // Flip a byte in the last frame's page: its checksum fails, so its commit never happened.
        let wal = left.join("library.db-wal");
        let mut log = std::fs::read(&wal).unwrap();
        let last = log.len() - 1;
        log[last] ^= 0xff;
        std::fs::write(&wal, &log).unwrap();

        let Peek::Version { version, .. } = peek(&left.join("library.db")).unwrap() else {
            panic!("a version");
        };
        assert_eq!(version, 30);
    }
}
