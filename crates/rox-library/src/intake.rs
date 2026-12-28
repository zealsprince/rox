//! The day a track came to someone, set once when its row is made and then left alone: a rescan,
//! a tag edit or a new file under the same path never moves it. A chain of sources says what it's
//! made from. 0 is a track none of them had a date for.

use std::path::Path;
use std::sync::{LazyLock, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use rayon::prelude::*;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// The file's modified date.
    Modified,
    /// The day rox first saw the track.
    Scanned,
    /// When the file was made on this drive. A copy is a new file, and not every file system
    /// keeps the date.
    Created,
}

impl Source {
    pub const ALL: [Source; 3] = [Source::Modified, Source::Scanned, Source::Created];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rule {
    #[default]
    Oldest,
    First,
}

/// `sources` holds the ones in use, in order. The order counts for `Rule::First` alone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Chain {
    pub rule: Rule,
    pub sources: Vec<Source>,
}

impl Default for Chain {
    fn default() -> Self {
        Chain {
            rule: Rule::Oldest,
            sources: vec![Source::Modified, Source::Scanned],
        }
    }
}

/// Unix seconds, 0 for one a track doesn't have.
#[derive(Clone, Copy, Debug, Default)]
pub struct Dates {
    pub modified: i64,
    pub scanned: i64,
    pub created: i64,
}

impl Chain {
    pub fn uses(&self, source: Source) -> bool {
        self.sources.contains(&source)
    }

    /// The track's date, or 0. A date before 1970 or past `now` is no date, and the next source
    /// has its turn.
    pub fn date(&self, dates: Dates, now: i64) -> i64 {
        let mut known = self
            .sources
            .iter()
            .map(|source| match source {
                Source::Modified => dates.modified,
                Source::Scanned => dates.scanned,
                Source::Created => dates.created,
            })
            .filter(|&at| at > 0 && at <= now);

        match self.rule {
            Rule::Oldest => known.min(),
            Rule::First => known.next(),
        }
        .unwrap_or(0)
    }
}

static CHAIN: LazyLock<RwLock<Chain>> = LazyLock::new(RwLock::default);

/// What tracks new to the library are dated by.
pub fn chain() -> Chain {
    CHAIN.read().unwrap().clone()
}

pub fn set_chain(chain: Chain) {
    *CHAIN.write().unwrap() = chain;
}

pub(crate) fn unix_now() -> i64 {
    seconds(SystemTime::now())
}

fn seconds(at: SystemTime) -> i64 {
    at.duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64)
}

/// 0 where the file system keeps none.
fn created(meta: &std::fs::Metadata) -> i64 {
    meta.created().map_or(0, seconds)
}

/// A new local track's date. The file is only asked for its creation date when the chain has it.
pub(crate) fn of_file(chain: &Chain, path: &str, mtime: i64, now: i64) -> i64 {
    let created = match chain.uses(Source::Created) {
        true => std::fs::metadata(path).map_or(0, |meta| created(&meta)),
        false => 0,
    };

    chain.date(
        Dates {
            modified: mtime,
            scanned: now,
            created,
        },
        now,
    )
}

/// A new track's date where it has no file.
pub(crate) fn of_no_file(now: i64) -> i64 {
    let dates = Dates {
        scanned: now,
        ..Dates::default()
    };

    chain().date(dates, now)
}

struct Row {
    id: i64,
    local: bool,
    path: String,
    mtime: i64,
    added: i64,
    intake: i64,
}

/// Dates the whole library by `chain`, over the dates it has. Returns how many tracks changed.
///
/// A track keeps its date where the chain finds none, and where the creation date is asked for
/// and the file can't be reached: an unplugged drive must not cost its tracks their dates.
pub fn set_again(conn: &mut Connection, chain: &Chain) -> rusqlite::Result<usize> {
    let now = unix_now();

    // A file owed a reread has its modified date stored negative.
    let rows: Vec<Row> = conn
        .prepare("SELECT id, source = 'local', path, abs(mtime), added, intake FROM tracks")?
        .query_map([], |row| {
            Ok(Row {
                id: row.get(0)?,
                local: row.get(1)?,
                path: row.get(2)?,
                mtime: row.get(3)?,
                added: row.get(4)?,
                intake: row.get(5)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;

    let ask = chain.uses(Source::Created);
    let changed: Vec<(i64, i64)> = rows
        .par_iter()
        .filter_map(|row| {
            let mut dates = Dates {
                scanned: row.added,
                ..Dates::default()
            };
            if row.local {
                dates.modified = row.mtime;
                if ask {
                    dates.created = created(&std::fs::metadata(Path::new(&row.path)).ok()?);
                }
            }

            let date = chain.date(dates, now);
            (date > 0 && date != row.intake).then_some((row.id, date))
        })
        .collect();

    let tx = crate::store::write_transaction(conn)?;
    {
        let mut set = tx.prepare_cached("UPDATE tracks SET intake = ?2 WHERE id = ?1")?;
        for (id, date) in &changed {
            set.execute([id, date])?;
        }
    }
    tx.commit()?;

    Ok(changed.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;

    fn ruled(rule: Rule, sources: &[Source]) -> Chain {
        Chain {
            rule,
            sources: sources.to_vec(),
        }
    }

    #[test]
    fn the_oldest_wins_whatever_the_order_and_the_first_wins_by_it() {
        use Source::*;

        let dates = Dates {
            modified: 500,
            scanned: 900,
            created: 700,
        };

        assert_eq!(Chain::default().date(dates, NOW), 500);
        assert_eq!(
            ruled(Rule::Oldest, &[Scanned, Created]).date(dates, NOW),
            700
        );
        assert_eq!(
            ruled(Rule::First, &[Scanned, Modified]).date(dates, NOW),
            900
        );
        assert_eq!(
            ruled(Rule::First, &[Created, Modified]).date(dates, NOW),
            700
        );
        assert_eq!(ruled(Rule::Oldest, &[]).date(dates, NOW), 0);
    }

    #[test]
    fn a_date_that_cant_be_true_gives_the_next_source_its_turn() {
        use Source::*;

        for bad in [0, -1, -5_000_000, NOW + 1] {
            let dates = Dates {
                modified: bad,
                scanned: 900,
                created: 0,
            };

            assert_eq!(Chain::default().date(dates, NOW), 900, "{bad}");
            assert_eq!(
                ruled(Rule::First, &[Modified, Created, Scanned]).date(dates, NOW),
                900,
                "{bad}"
            );
            assert_eq!(
                ruled(Rule::First, &[Modified, Created]).date(dates, NOW),
                0,
                "{bad}"
            );
        }
    }

    #[test]
    fn a_saved_chain_reads_back() {
        let saved = r#"{"rule":"first","sources":["created","scanned"]}"#;
        let read: Chain = serde_json::from_str(saved).unwrap();

        assert_eq!(
            read,
            ruled(Rule::First, &[Source::Created, Source::Scanned])
        );
        assert_eq!(serde_json::to_string(&read).unwrap(), saved);
        assert_eq!(
            serde_json::from_str::<Chain>("{}").unwrap(),
            Chain::default()
        );
    }

    #[test]
    fn setting_the_dates_again_keeps_the_ones_it_cant_replace() {
        let tmp = tempfile::tempdir().unwrap();
        let there = tmp.path().join("there.mp3");
        std::fs::write(&there, b"x").unwrap();

        let mut conn = Connection::open_in_memory().unwrap();
        crate::store::init_schema(&conn).unwrap();
        let put = |source: &str, path: &str, mtime: i64, added: i64| {
            conn.execute(
                "INSERT INTO tracks (source, path, title, artist, album_artist, album, genre, year,
                                     track_no, duration_ms, size, mtime, added, intake)
                 VALUES (?1, ?2, 'T', 'A', 'A', 'B', '', 0, 0, 0, 1, ?3, ?4, 77)",
                rusqlite::params![source, path, mtime, added],
            )
            .unwrap();
        };
        put("local", &there.to_string_lossy(), 500, 900);
        put("local", "/nowhere/gone.mp3", -400, 900);
        put("plugin:demo", "p", 300, 800);

        let dates = |conn: &Connection| -> Vec<i64> {
            conn.prepare("SELECT intake FROM tracks ORDER BY id")
                .unwrap()
                .query_map([], |row| row.get(0))
                .unwrap()
                .map(Result::unwrap)
                .collect()
        };

        // The plugin's own number isn't a file's modified date.
        assert_eq!(set_again(&mut conn, &Chain::default()).unwrap(), 3);
        assert_eq!(dates(&conn), [500, 400, 800]);
        assert_eq!(set_again(&mut conn, &Chain::default()).unwrap(), 0);

        let empty = ruled(Rule::First, &[]);
        assert_eq!(set_again(&mut conn, &empty).unwrap(), 0);
        assert_eq!(dates(&conn), [500, 400, 800]);

        let made = ruled(Rule::First, &[Source::Created, Source::Scanned]);
        set_again(&mut conn, &made).unwrap();
        let after = dates(&conn);
        assert_eq!(after[1], 400, "a file out of reach keeps its date");
        assert!(
            after[0] >= 900,
            "the file's own, or the scan's where the drive keeps none"
        );
        assert_eq!(after[2], 800);
    }
}
