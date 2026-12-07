//! A settings file that won't parse at its first read is moved aside before anything can write
//! over it, and one that won't open is held read-only for the session. Either way the window gets
//! one notice, and a save that fails gets one per cause. A file that parsed once keeps its last
//! good text through a bad read, since a program saving in place leaves it half written for a
//! moment, and rox holds its own changes until the file reads again (`pending`).

use std::collections::{HashMap, HashSet};
use std::fmt::Display;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard};

use chrono::{Local, NaiveDateTime, TimeDelta, Timelike};
use gpui::SharedString;
use serde::de::DeserializeOwned;

use super::pending;

/// Copies kept per file, so a file that's broken at every launch can't fill the folder.
pub const KEEP: usize = 3;

const MARK: &str = ".damaged-";
const SUFFIX: &str = ".json";
const STAMP: &str = "%Y%m%d-%H%M%S";

pub(crate) enum Loaded<T> {
    Missing,
    Parsed(T),
    /// Whatever was there can't be used this session: moved aside, or held because it won't open.
    Reset,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Notice {
    Reset {
        file: String,
        copy: PathBuf,
        /// Changes held for it when rox last ran went back on top of the defaults.
        kept: bool,
    },
    Waiting {
        file: String,
    },
    Held {
        file: String,
        reason: String,
    },
    AccountsOff,
    DataDir {
        path: PathBuf,
        reason: String,
    },
    SaveFailed {
        file: String,
        kind: io::ErrorKind,
        reason: String,
    },
}

impl Notice {
    pub fn line(&self) -> SharedString {
        match self {
            Notice::Reset {
                file,
                copy,
                kept: false,
            } => rox_i18n::t!(
                "settings-file-reset",
                file = file.clone(),
                copy = file_name(copy)
            ),
            Notice::Reset {
                file,
                copy,
                kept: true,
            } => rox_i18n::t!(
                "settings-file-reset-kept",
                file = file.clone(),
                copy = file_name(copy)
            ),
            Notice::Waiting { file } => rox_i18n::t!("settings-file-waiting", file = file.clone()),
            Notice::Held { file, reason } => {
                rox_i18n::t!(
                    "settings-file-held",
                    file = file.clone(),
                    reason = reason.clone()
                )
            }
            Notice::AccountsOff => rox_i18n::t!("settings-file-accounts-off"),
            Notice::DataDir { path, reason } => rox_i18n::t!(
                "settings-data-folder-unusable",
                path = path.display().to_string(),
                reason = reason.clone()
            ),
            Notice::SaveFailed { file, reason, .. } => rox_i18n::t!(
                "settings-file-save-failed",
                file = file.clone(),
                reason = reason.clone()
            ),
        }
    }

    /// A full disk fails every save the same way, so a failed save is said once per kind of
    /// error, not once per file or per write.
    fn cause(&self) -> String {
        match self {
            Notice::SaveFailed { kind, .. } => format!("save {kind:?}"),
            Notice::DataDir { .. } => DATA_DIR.to_string(),
            other => format!("{other:?}"),
        }
    }
}

const DATA_DIR: &str = "data dir";

#[derive(Default)]
struct State {
    held: HashSet<PathBuf>,
    reset: HashSet<PathBuf>,
    good: HashMap<PathBuf, String>,
    /// Read bad and not yet read good or written since: a save holds its change.
    stale: HashSet<PathBuf>,
    /// Which stretch of staleness each stale file is in, so a late timer can tell it's stale for
    /// a reason that has since passed.
    stretches: HashMap<PathBuf, u64>,
    stretch: u64,
    reads: HashMap<PathBuf, usize>,
    said: HashSet<String>,
    queue: Vec<Notice>,
    wake: Option<Box<dyn Fn() + Send + Sync>>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Mutex::default);

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn say(notice: Notice) {
    let mut state = state();

    // With the folder unusable, every file in it fails too, and the folder's line already says
    // nothing saves.
    let covered = matches!(
        notice,
        Notice::Held { .. }
            | Notice::AccountsOff
            | Notice::SaveFailed { .. }
            | Notice::Waiting { .. }
    );
    if covered && state.said.contains(DATA_DIR) {
        return;
    }
    if !state.said.insert(notice.cause()) {
        return;
    }

    state.queue.push(notice);
    if let Some(wake) = &state.wake {
        wake();
    }
}

/// Everything said since the last take, oldest first.
pub fn take_notices() -> Vec<Notice> {
    std::mem::take(&mut state().queue)
}

/// Runs on whatever thread says something. Settings load before any window, so notices queue
/// until the app takes them.
pub fn on_notice(wake: impl Fn() + Send + Sync + 'static) {
    state().wake = Some(Box::new(wake));
}

pub(crate) fn held(path: &Path) -> bool {
    state().held.contains(path)
}

pub(crate) fn was_reset(path: &Path) -> bool {
    state().reset.contains(path)
}

pub(crate) fn note_accounts_off() {
    say(Notice::AccountsOff);
}

pub(crate) fn data_dir_failed(dir: &Path, e: &io::Error) {
    say(Notice::DataDir {
        path: dir.to_path_buf(),
        reason: e.to_string(),
    });
}

pub(crate) fn save_failed(path: &Path, e: &io::Error) {
    say(Notice::SaveFailed {
        file: file_name(path),
        kind: e.kind(),
        reason: e.to_string(),
    });
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

enum Raw {
    Missing,
    Text(String),
    Bad(Box<dyn Display>),
    Reset,
}

/// A file gone after a reset reads as reset too, so a loader never falls back to the legacy map
/// for it.
fn read_raw(path: &Path, what: &str) -> Raw {
    if held(path) {
        return Raw::Reset;
    }
    *state().reads.entry(path.to_path_buf()).or_default() += 1;

    match std::fs::read(path) {
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(text) => Raw::Text(text),
            Err(e) => Raw::Bad(Box::new(e)),
        },

        // Gone after rox has read or written it: what the session runs on, so a save puts it
        // back with the change instead of writing the defaults for every key.
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            if was_reset(path) {
                return Raw::Reset;
            }

            match state().good.get(path).cloned() {
                Some(good) => Raw::Text(good),
                None => Raw::Missing,
            }
        }

        // Once it has parsed, a failed read is more likely a moment than a lasting state.
        Err(e) if state().good.contains_key(path) => Raw::Bad(Box::new(e)),

        Err(e) => {
            hold(path, what, &e);
            Raw::Reset
        }
    }
}

pub(crate) fn read(path: &Path, what: &str) -> Loaded<String> {
    match read_raw(path, what) {
        Raw::Text(text) => Loaded::Parsed(text),
        Raw::Bad(reason) => match unparsable(path, what, &*reason) {
            Some(good) => Loaded::Parsed(good),
            None => Loaded::Reset,
        },
        Raw::Missing => Loaded::Missing,
        Raw::Reset => Loaded::Reset,
    }
}

/// The text comes back with the value, for a loader that keeps the raw file too.
pub(crate) fn load<T: DeserializeOwned>(path: &Path, what: &str) -> Loaded<(T, String)> {
    let text = match read_raw(path, what) {
        Raw::Text(text) => text,
        Raw::Bad(reason) => return keep_good(path, what, &*reason),
        Raw::Missing => return Loaded::Missing,
        Raw::Reset => return Loaded::Reset,
    };

    match serde_json::from_str(&text) {
        Ok(value) => {
            note_parsed(path, &text);
            Loaded::Parsed((value, text))
        }
        Err(e) => keep_good(path, what, &e),
    }
}

fn keep_good<T: DeserializeOwned>(
    path: &Path,
    what: &str,
    reason: &dyn Display,
) -> Loaded<(T, String)> {
    let Some(good) = unparsable(path, what, reason) else {
        return Loaded::Reset;
    };

    match serde_json::from_str(&good) {
        Ok(value) => Loaded::Parsed((value, good)),
        Err(_) => Loaded::Reset,
    }
}

/// For a loader that parses the text itself.
pub(crate) fn note_parsed(path: &Path, text: &str) {
    let mut state = state();

    // The next stretch says it again.
    if state.stale.remove(path) {
        state.stretches.remove(path);
        let waiting = Notice::Waiting {
            file: file_name(path),
        }
        .cause();
        state.said.remove(&waiting);
    }

    if state.good.get(path).map(String::as_str) != Some(text) {
        state.good.insert(path.to_path_buf(), text.to_string());
    }
}

/// For a loader that keeps its own last good value through a bad read.
pub(crate) fn note_stale(path: &Path) {
    if went_stale(&mut state(), path) {
        wait_then_say(path);
    }
}

/// True until a file's second read. Only a file that's broken when rox first reads it moves aside:
/// one that breaks later is someone's save in progress.
pub(crate) fn first_read(path: &Path) -> bool {
    state().reads.get(path).is_none_or(|reads| *reads <= 1)
}

/// Read or written in this process, so a missing file isn't a first run.
pub(crate) fn known(path: &Path) -> bool {
    state().good.contains_key(path)
}

/// The last good text when the file has parsed before in this process, after one log line.
/// Otherwise the file moves aside on its first read and reads as reset after that.
fn unparsable(path: &Path, what: &str, reason: &dyn Display) -> Option<String> {
    let kept = {
        let mut state = state();
        let good = state.good.get(path).cloned();
        let fresh = good.is_some() && went_stale(&mut state, path);
        good.map(|good| (good, fresh))
    };

    match kept {
        Some((good, fresh)) => {
            if fresh {
                wait_then_say(path);
                log::warn!(
                    "{what}: {} doesn't read, keeping the last text that did: {reason}",
                    path.display()
                );
            }
            Some(good)
        }

        None if first_read(path) => {
            set_aside(path, what, reason);
            None
        }

        None => {
            if went_stale(&mut state(), path) {
                wait_then_say(path);
                log::warn!("{what}: {} doesn't read yet: {reason}", path.display());
            }
            None
        }
    }
}

/// Long past an editor's half-written save, which is gone within the watcher's 500 ms batch,
/// and soon enough to still be about the change someone just made.
const WAITING_AFTER: std::time::Duration = std::time::Duration::from_secs(5);

fn went_stale(state: &mut State, path: &Path) -> bool {
    if !state.stale.insert(path.to_path_buf()) {
        return false;
    }

    state.stretch += 1;
    let stretch = state.stretch;
    state.stretches.insert(path.to_path_buf(), stretch);
    true
}

fn wait_then_say(path: &Path) {
    let Some(stretch) = state().stretches.get(path).copied() else {
        return;
    };

    // Tests say it themselves, without the wait.
    if cfg!(test) {
        return;
    }

    let name = file_name(path);
    let path = path.to_path_buf();
    let spawned = std::thread::Builder::new()
        .name("settings-waiting".into())
        .spawn(move || {
            std::thread::sleep(WAITING_AFTER);
            say_waiting(&path, stretch);
        });
    if let Err(e) = spawned {
        log::warn!("settings: no thread to say {name} is waiting: {e}");
    }
}

/// Only while the file is still in the stretch the timer started in.
pub(crate) fn say_waiting(path: &Path, stretch: u64) {
    let current = state().stretches.get(path).copied();
    if current != Some(stretch) {
        return;
    }

    say(Notice::Waiting {
        file: file_name(path),
    });
}

#[cfg(test)]
pub(crate) fn stretch_of(path: &Path) -> Option<u64> {
    state().stretches.get(path).copied()
}

/// The text the file last parsed with, in this process.
pub(crate) fn good_text(path: &Path) -> Option<String> {
    state().good.get(path).cloned()
}

pub(crate) fn set_aside_now(path: &Path) -> io::Result<PathBuf> {
    set_aside_at(path, stamp_now())
}

/// Read bad since its last good read or write. A save holds its change rather than write over it.
pub(crate) fn stale(path: &Path) -> bool {
    state().stale.contains(path)
}

pub(crate) fn set_aside(path: &Path, what: &str, reason: &dyn Display) {
    log::warn!("{what}: {} doesn't parse: {reason}", path.display());

    match set_aside_at(path, stamp_now()) {
        Ok(copy) => {
            log::warn!("{what}: moved it to {} and reset it", copy.display());
            state().reset.insert(path.to_path_buf());
            say(Notice::Reset {
                file: file_name(path),
                copy,
                kept: pending::sidecar(path).exists(),
            });
        }

        // Another load on another thread moved it first.
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}

        // Unmoved, so the only safe thing left is never writing over it.
        Err(e) => hold(path, what, &e),
    }
}

pub(crate) fn hold(path: &Path, what: &str, e: &io::Error) {
    log::warn!(
        "{what}: can't use {}, holding it for this session: {e}",
        path.display()
    );

    let fresh = {
        let mut state = state();
        state.reset.insert(path.to_path_buf());
        state.held.insert(path.to_path_buf())
    };
    if fresh {
        say(Notice::Held {
            file: file_name(path),
            reason: e.to_string(),
        });
    }
}

fn copy_prefix(path: &Path) -> Option<String> {
    let stem = path.file_stem()?.to_str()?;
    Some(format!("{stem}{MARK}"))
}

/// Local, like the library database's set-aside name, so the two read alike in the folder.
fn stamp_now() -> NaiveDateTime {
    Local::now().naive_local()
}

/// A sibling named for the time.
fn copy_name(path: &Path, now: NaiveDateTime) -> io::Result<(PathBuf, String)> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let prefix = copy_prefix(path).ok_or_else(|| io::Error::other("no file name"))?;

    // Never over another copy: a second damage in the same second takes the next free name.
    let mut at = now.with_nanosecond(0).unwrap_or(now);
    loop {
        let copy = dir.join(format!("{prefix}{}{SUFFIX}", at.format(STAMP)));
        if std::fs::symlink_metadata(&copy).is_err() {
            return Ok((copy, prefix));
        }
        at += TimeDelta::seconds(1);
    }
}

pub(crate) fn set_aside_at(path: &Path, now: NaiveDateTime) -> io::Result<PathBuf> {
    let (copy, prefix) = copy_name(path, now)?;

    std::fs::rename(path, &copy)?;
    prune(path.parent().unwrap_or(Path::new(".")), &prefix, &copy);

    Ok(copy)
}

pub(crate) fn copies_in(dir: &Path, prefix: &str) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };

    let mut copies: Vec<(NaiveDateTime, PathBuf)> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter_map(|path| {
            let name = path.file_name()?.to_str()?;
            let stamp = name.strip_prefix(prefix)?.strip_suffix(SUFFIX)?;
            let at = NaiveDateTime::parse_from_str(stamp, STAMP).ok()?;
            Some((at, path))
        })
        .collect();

    copies.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    copies.into_iter().map(|(_, path)| path).collect()
}

/// Names sort by local time, which repeats an hour each autumn and jumps with the clock, so the
/// copy just made can sort oldest. It's never the one pruned.
fn prune(dir: &Path, prefix: &str, newest: &Path) {
    let older = copies_in(dir, prefix)
        .into_iter()
        .filter(|copy| copy != newest);
    for old in older.skip(KEEP - 1) {
        if let Err(e) = std::fs::remove_file(&old) {
            log::warn!("settings: removing {}: {e}", old.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(stamp: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(stamp, STAMP).unwrap()
    }

    #[test]
    fn a_damaged_file_moves_aside_with_its_text() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        std::fs::write(&path, "{ \"library_roots\": [").unwrap();

        let copy = set_aside_at(&path, at("20261206-101500")).unwrap();

        assert!(!path.exists());
        assert_eq!(
            copy,
            tmp.path().join("settings.damaged-20261206-101500.json")
        );
        assert_eq!(
            std::fs::read_to_string(&copy).unwrap(),
            "{ \"library_roots\": ["
        );
    }

    #[test]
    fn copies_in_the_same_second_take_the_next_name() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("session.json");

        std::fs::write(&path, "first").unwrap();
        let first = set_aside_at(&path, at("20261206-101500")).unwrap();
        std::fs::write(&path, "second").unwrap();
        let second = set_aside_at(&path, at("20261206-101500")).unwrap();

        assert_ne!(first, second);
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "first");
        assert_eq!(std::fs::read_to_string(&second).unwrap(), "second");
    }

    #[test]
    fn only_the_newest_copies_of_a_file_are_kept() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("accounts.json");
        let other = tmp.path().join("session.damaged-20200101-000000.json");
        std::fs::write(&other, "not this file's").unwrap();

        for minute in 0..KEEP + 2 {
            std::fs::write(&path, format!("launch {minute}")).unwrap();
            set_aside_at(&path, at(&format!("20261206-10{minute:02}00"))).unwrap();
        }

        let kept = copies_in(tmp.path(), "accounts.damaged-");
        assert_eq!(kept.len(), KEEP);
        assert_eq!(
            std::fs::read_to_string(&kept[0]).unwrap(),
            format!("launch {}", KEEP + 1)
        );
        assert!(other.exists());
    }

    #[test]
    fn a_copy_named_before_the_others_after_a_clock_change_is_kept() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("windows.json");

        for minute in 0..KEEP {
            std::fs::write(&path, format!("launch {minute}")).unwrap();
            set_aside_at(&path, at(&format!("20261025-02{minute:02}00"))).unwrap();
        }

        // The autumn hour again: the newest copy gets the oldest name.
        std::fs::write(&path, "after the fold").unwrap();
        let newest = set_aside_at(&path, at("20261025-015900")).unwrap();

        let kept = copies_in(tmp.path(), "windows.damaged-");
        assert_eq!(kept.len(), KEEP);
        assert!(kept.contains(&newest));
        assert!(
            !kept
                .iter()
                .any(|copy| copy.ends_with("windows.damaged-20261025-020000.json"))
        );
    }

    #[test]
    fn a_missing_file_is_a_clean_first_run() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("windows.json");

        assert!(matches!(read(&path, "windows"), Loaded::Missing));
        assert!(!held(&path));
        assert!(!was_reset(&path));
    }

    #[test]
    fn a_file_that_will_not_parse_reads_as_reset_and_stays_reset() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("presets.json");
        std::fs::write(&path, "").unwrap();

        assert!(matches!(
            load::<serde_json::Value>(&path, "presets"),
            Loaded::Reset
        ));
        assert!(!path.exists());
        assert_eq!(copies_in(tmp.path(), "presets.damaged-").len(), 1);

        // Gone after the move, and still not a first run.
        assert!(matches!(read(&path, "presets"), Loaded::Reset));
    }

    #[test]
    fn text_that_is_not_utf8_is_set_aside() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("session.json");
        std::fs::write(&path, [0xff, 0xfe, b'{']).unwrap();

        assert!(matches!(read(&path, "session"), Loaded::Reset));
        let copies = copies_in(tmp.path(), "session.damaged-");
        assert_eq!(std::fs::read(&copies[0]).unwrap(), [0xff, 0xfe, b'{']);
    }

    // A folder at the file's path fails to read for root too, which a mode 000 file doesn't.
    #[test]
    fn a_file_that_will_not_open_is_held() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("accounts.json");
        std::fs::create_dir(&path).unwrap();

        assert!(matches!(read(&path, "accounts"), Loaded::Reset));
        assert!(held(&path));
        assert!(path.is_dir());
    }

    fn value(path: &Path) -> Option<serde_json::Value> {
        match load::<serde_json::Value>(path, "test") {
            Loaded::Parsed((value, _)) => Some(value),
            _ => None,
        }
    }

    #[test]
    fn a_file_that_parsed_keeps_its_last_good_value_through_a_bad_read() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("settings.json");
        std::fs::write(&path, r#"{ "a": 1 }"#).unwrap();
        assert_eq!(value(&path).unwrap()["a"], 1);

        // Half written by a program that saves in place.
        std::fs::write(&path, r#"{ "a": "#).unwrap();
        assert_eq!(value(&path).unwrap()["a"], 1);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), r#"{ "a": "#);
        assert!(copies_in(tmp.path(), "settings.damaged-").is_empty());
        assert!(!was_reset(&path));
    }

    #[test]
    fn a_file_repaired_after_a_bad_read_reads_the_repair() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("session.json");
        std::fs::write(&path, r#"{ "a": 1 }"#).unwrap();
        value(&path);

        std::fs::write(&path, "").unwrap();
        value(&path);
        std::fs::write(&path, r#"{ "a": 2 }"#).unwrap();

        assert_eq!(value(&path).unwrap()["a"], 2);
    }

    #[test]
    fn a_bad_read_after_a_good_one_is_stale_until_one_parses() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("windows.json");
        std::fs::write(&path, r#"{ "a": 1 }"#).unwrap();
        value(&path);

        std::fs::write(&path, r#"{ "a": 1, "b": "#).unwrap();
        value(&path);
        assert!(stale(&path));
        assert!(copies_in(tmp.path(), "windows.damaged-").is_empty());

        std::fs::write(&path, r#"{ "a": 3 }"#).unwrap();
        value(&path);
        assert!(!stale(&path));
    }

    #[test]
    fn a_file_that_parsed_is_not_held_on_a_failed_read() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("accounts.json");
        std::fs::write(&path, r#"{ "a": 1 }"#).unwrap();
        value(&path);

        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        assert_eq!(value(&path).unwrap()["a"], 1);
        assert!(!held(&path));

        std::fs::remove_dir(&path).unwrap();
        std::fs::write(&path, r#"{ "a": 4 }"#).unwrap();
        assert_eq!(value(&path).unwrap()["a"], 4);
    }

    #[test]
    fn a_failed_save_is_said_once_per_kind_of_error() {
        let full = |file: &str| Notice::SaveFailed {
            file: file.into(),
            kind: io::ErrorKind::StorageFull,
            reason: "No space left on device".into(),
        };
        let denied = Notice::SaveFailed {
            file: "settings.json".into(),
            kind: io::ErrorKind::PermissionDenied,
            reason: "Permission denied".into(),
        };

        assert_eq!(full("settings.json").cause(), full("session.json").cause());
        assert_ne!(full("settings.json").cause(), denied.cause());
    }

    #[test]
    fn every_notice_has_a_line() {
        rox_i18n::pin_thread_locale("en-CA");
        let notices = [
            Notice::Reset {
                file: "settings.json".into(),
                copy: PathBuf::from("/data/settings.damaged-20261206-101500.json"),
                kept: false,
            },
            Notice::Reset {
                file: "settings.json".into(),
                copy: PathBuf::from("/data/settings.damaged-20261206-101500.json"),
                kept: true,
            },
            Notice::Waiting {
                file: "settings.json".into(),
            },
            Notice::Held {
                file: "accounts.json".into(),
                reason: "Is a directory".into(),
            },
            Notice::AccountsOff,
            Notice::DataDir {
                path: PathBuf::from("/data/rox"),
                reason: "File exists".into(),
            },
            Notice::SaveFailed {
                file: "settings.json".into(),
                kind: io::ErrorKind::StorageFull,
                reason: "No space left on device".into(),
            },
        ];

        for notice in notices {
            let line = notice.line();
            assert!(!line.contains('\u{27e6}'), "{line}");
            assert!(line.len() > 20, "{line}");
        }

        let reset = Notice::Reset {
            file: "settings.json".into(),
            copy: PathBuf::from("/data/settings.damaged-20261206-101500.json"),
            kept: false,
        };
        let line = reset.line();
        assert!(line.contains("settings.json"));
        assert!(line.contains("settings.damaged-20261206-101500.json"));

        // The copy sits beside the file, so the folder stays out of a line that has to fit a toast.
        assert!(!line.contains("/data/"), "{line}");
    }

    // Notices are one queue per process, so the tests that drain it take turns.
    static NOTICES: Mutex<()> = Mutex::new(());

    fn notices_turn() -> MutexGuard<'static, ()> {
        NOTICES.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn read_json(path: &Path) {
        let _: Loaded<(serde_json::Value, String)> = load(path, "test");
    }

    fn waiting_for(name: &str) -> usize {
        take_notices()
            .into_iter()
            .filter(|notice| matches!(notice, Notice::Waiting { file } if file == name))
            .count()
    }

    #[test]
    fn waiting_is_said_once_per_stretch_and_only_inside_it() {
        let _turn = notices_turn();
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("waiting-stretch.json");
        std::fs::write(&path, "{}").unwrap();
        read_json(&path);

        std::fs::write(&path, "{").unwrap();
        read_json(&path);
        let first = stretch_of(&path).unwrap();
        say_waiting(&path, first);
        say_waiting(&path, first);
        assert_eq!(waiting_for("waiting-stretch.json"), 1);

        // Parses again: a timer from that stretch says nothing.
        std::fs::write(&path, "{}").unwrap();
        read_json(&path);
        assert!(!stale(&path));
        say_waiting(&path, first);
        assert_eq!(waiting_for("waiting-stretch.json"), 0);

        std::fs::write(&path, "{").unwrap();
        read_json(&path);
        let second = stretch_of(&path).unwrap();
        assert_ne!(first, second);
        say_waiting(&path, second);
        assert_eq!(waiting_for("waiting-stretch.json"), 1);
    }

    #[test]
    fn a_reset_with_changes_held_for_it_says_they_came_back() {
        let _turn = notices_turn();
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("kept-reset.json");

        let mut kept = Vec::new();
        for held in [false, true] {
            std::fs::write(&path, "{").unwrap();
            if held {
                std::fs::write(pending::sidecar(&path), "{}").unwrap();
            }

            set_aside(&path, "test", &"broken");
            kept.extend(
                take_notices()
                    .into_iter()
                    .filter_map(|notice| match notice {
                        Notice::Reset { file, kept, .. } if file == "kept-reset.json" => Some(kept),
                        _ => None,
                    }),
            );
        }

        assert_eq!(kept, [false, true]);
    }
}
