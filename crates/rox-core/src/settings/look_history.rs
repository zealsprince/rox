use std::io;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::sync::mpsc::{self, Sender};

use chrono::{Local, NaiveDateTime, TimeDelta, TimeZone, Timelike, Utc};

use crate::settings::data_dir;

pub const KEEP: usize = 5;

pub const SPACING: TimeDelta = TimeDelta::minutes(1);

const FOLDER: &str = "workspace-history";
const PREFIX: &str = "workspace-";
const SUFFIX: &str = ".json";
const STAMP: &str = "%Y%m%d-%H%M%S";

pub fn dir() -> PathBuf {
    data_dir().join(FOLDER)
}

pub struct Kept {
    pub path: PathBuf,
    pub at: NaiveDateTime,
}

fn stamp_of(path: &Path) -> Option<NaiveDateTime> {
    let name = path.file_name()?.to_str()?;
    let stamp = name.strip_prefix(PREFIX)?.strip_suffix(SUFFIX)?;

    NaiveDateTime::parse_from_str(stamp, STAMP).ok()
}

/// Newest first. Only names this module writes count, so nothing else in the folder is pruned.
pub fn list_in(dir: &Path) -> Vec<Kept> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut kept: Vec<Kept> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .filter_map(|path| {
            Some(Kept {
                at: stamp_of(&path)?,
                path,
            })
        })
        .collect();

    kept.sort_by_key(|kept| std::cmp::Reverse(kept.at));
    kept
}

pub fn list() -> Vec<Kept> {
    list_in(&dir())
}

// UTC, since local time repeats an hour each autumn and a name must never go backwards.
pub fn now() -> NaiveDateTime {
    Utc::now().naive_utc()
}

pub fn local(at: NaiveDateTime) -> NaiveDateTime {
    Utc.from_utc_datetime(&at)
        .with_timezone(&Local)
        .naive_local()
}

/// `forced` skips the spacing, for a restore that must stay undoable.
pub fn keep_in(
    dir: &Path,
    bytes: &[u8],
    now: NaiveDateTime,
    forced: bool,
) -> io::Result<Option<PathBuf>> {
    let kept = list_in(dir);
    let newest = kept.first();

    if let Some(newest) = newest {
        if std::fs::read(&newest.path).is_ok_and(|held| held == bytes) {
            return Ok(None);
        }

        // A clock set back leaves the newest ahead of now: spacing it would stop every copy.
        let age = now - newest.at;
        if !forced && age >= TimeDelta::zero() && age < SPACING {
            return Ok(None);
        }
    }

    std::fs::create_dir_all(dir)?;

    // Always after the newest, or a copy in the same second would replace it or sort before it.
    let mut at = now.with_nanosecond(0).unwrap_or(now);
    if let Some(newest) = newest
        && at <= newest.at
    {
        at = newest.at + TimeDelta::seconds(1);
    }
    let path = dir.join(format!("{PREFIX}{}{SUFFIX}", at.format(STAMP)));

    let tmp = path.with_extension("json.tmp");
    rox_package::fresh::write(&tmp, bytes)?;
    if let Err(e) = std::fs::rename(&tmp, &path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }

    prune_in(dir);
    Ok(Some(path))
}

fn prune_in(dir: &Path) {
    for old in list_in(dir).into_iter().skip(KEEP) {
        if let Err(e) = std::fs::remove_file(&old.path) {
            log::warn!("look history: removing {}: {e}", old.path.display());
        }
    }
}

struct Job {
    bytes: Vec<u8>,
    forced: bool,
}

/// One thread in order: a restore's forced copy has to land before the save that follows it.
static WORKER: LazyLock<Option<Sender<Job>>> = LazyLock::new(|| {
    let (tx, rx) = mpsc::channel::<Job>();
    let spawned = std::thread::Builder::new()
        .name("rox-look-history".into())
        .spawn(move || {
            for job in rx {
                if let Err(e) = keep_in(&dir(), &job.bytes, now(), job.forced) {
                    log::warn!("look history: keeping a copy: {e}");
                }
            }
        });

    match spawned {
        Ok(_) => Some(tx),
        Err(e) => {
            log::warn!("look history: no thread, no copies are kept: {e}");
            None
        }
    }
});

fn read_shard(shard: &Path) -> Option<Vec<u8>> {
    match std::fs::read(shard) {
        Ok(bytes) => Some(bytes),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => {
            log::warn!("look history: reading {}: {e}", shard.display());
            None
        }
    }
}

/// Reads the file on the caller's thread so the copy is the file before the write replaces it.
pub(crate) fn keep_before_write(shard: &Path) {
    // The copy thread writes into the real data folder, and a test saves in a scratch one.
    if cfg!(test) {
        return;
    }

    queue(shard, false);
}

pub fn keep_now(shard: &Path) {
    queue(shard, true);
}

fn queue(shard: &Path, forced: bool) {
    let Some(bytes) = read_shard(shard) else {
        return;
    };

    if let Some(tx) = WORKER.as_ref()
        && tx.send(Job { bytes, forced }).is_err()
    {
        log::warn!("look history: the copy thread is gone");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Scratch {
            let dir =
                std::env::temp_dir().join(format!("rox-look-history-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();

            Scratch(dir)
        }

        fn history(&self) -> PathBuf {
            self.0.join(FOLDER)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn at(minute: u32, second: u32) -> NaiveDateTime {
        chrono::NaiveDate::from_ymd_opt(2026, 12, 5)
            .unwrap()
            .and_hms_opt(23, minute, second)
            .unwrap()
    }

    fn held(dir: &Path) -> Vec<String> {
        list_in(dir)
            .iter()
            .map(|kept| std::fs::read_to_string(&kept.path).unwrap())
            .collect()
    }

    #[test]
    fn the_first_save_keeps_a_copy() {
        let scratch = Scratch::new("first");
        let dir = scratch.history();

        let kept = keep_in(&dir, b"one", at(0, 0), false).unwrap();

        assert_eq!(
            kept.unwrap().file_name().unwrap(),
            "workspace-20261205-230000.json"
        );
        assert_eq!(held(&dir), ["one"]);
    }

    #[test]
    fn a_burst_inside_the_minute_keeps_the_copy_from_before_it() {
        let scratch = Scratch::new("burst");
        let dir = scratch.history();

        keep_in(&dir, b"before", at(0, 0), false).unwrap();
        let second = keep_in(&dir, b"middle", at(0, 59), false).unwrap();

        assert!(second.is_none());
        assert_eq!(held(&dir), ["before"]);
    }

    #[test]
    fn a_save_past_the_minute_keeps_a_second_copy() {
        let scratch = Scratch::new("spaced");
        let dir = scratch.history();

        keep_in(&dir, b"one", at(0, 0), false).unwrap();
        keep_in(&dir, b"two", at(1, 0), false).unwrap();

        assert_eq!(held(&dir), ["two", "one"]);
    }

    #[test]
    fn the_sixth_copy_prunes_the_oldest() {
        let scratch = Scratch::new("prune");
        let dir = scratch.history();

        for minute in 0..6 {
            let text = format!("copy {minute}");
            keep_in(&dir, text.as_bytes(), at(minute * 2, 0), false).unwrap();
        }

        assert_eq!(
            held(&dir),
            ["copy 5", "copy 4", "copy 3", "copy 2", "copy 1"]
        );
    }

    #[test]
    fn a_stray_file_in_the_folder_is_never_pruned() {
        let scratch = Scratch::new("stray");
        let dir = scratch.history();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("notes.txt"), b"mine").unwrap();

        for minute in 0..6 {
            let text = format!("copy {minute}");
            keep_in(&dir, text.as_bytes(), at(minute * 2, 0), false).unwrap();
        }

        assert!(dir.join("notes.txt").exists());
        assert_eq!(list_in(&dir).len(), KEEP);
    }

    #[test]
    fn identical_content_is_skipped() {
        let scratch = Scratch::new("same");
        let dir = scratch.history();

        keep_in(&dir, b"same", at(0, 0), false).unwrap();
        let again = keep_in(&dir, b"same", at(5, 0), true).unwrap();

        assert!(again.is_none());
        assert_eq!(held(&dir), ["same"]);
    }

    #[test]
    fn no_file_yet_keeps_nothing() {
        let scratch = Scratch::new("none");

        assert!(read_shard(&scratch.0.join("workspace.json")).is_none());
    }

    #[test]
    fn a_restore_keeps_the_current_state_inside_the_minute() {
        let scratch = Scratch::new("restore");
        let dir = scratch.history();

        keep_in(&dir, b"before", at(0, 0), false).unwrap();
        let forced = keep_in(&dir, b"current", at(0, 0), true).unwrap();

        assert_eq!(
            forced.unwrap().file_name().unwrap(),
            "workspace-20261205-230001.json"
        );
        assert_eq!(held(&dir), ["current", "before"]);
    }

    #[test]
    fn a_clock_set_back_still_keeps_copies_in_order() {
        let scratch = Scratch::new("clock");
        let dir = scratch.history();

        keep_in(&dir, b"later", at(30, 0), false).unwrap();
        keep_in(&dir, b"earlier", at(10, 0), false).unwrap();

        assert_eq!(held(&dir), ["earlier", "later"]);
    }

    #[test]
    fn a_copy_that_fails_does_not_fail_the_save() {
        let scratch = Scratch::new("fails");
        let shard = scratch.0.join("workspace.json");
        let blocked = scratch.history();
        std::fs::write(&shard, b"old").unwrap();
        std::fs::write(&blocked, b"a file where the folder goes").unwrap();

        let print = |text: &str| Some(text.to_string());
        let mut failed = false;
        crate::settings::write_shard_noted(
            shard.clone(),
            "look",
            &print("old"),
            &print("new"),
            false,
            &"new",
            |_| {
                let bytes = read_shard(&shard).unwrap();
                failed = keep_in(&blocked, &bytes, at(0, 0), false).is_err();
            },
        );

        assert!(failed);
        assert_eq!(std::fs::read_to_string(&shard).unwrap(), "\"new\"");
    }
}
