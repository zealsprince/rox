use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::settings::{LookState, guard};

const OWN_WRITE_WINDOW: Duration = Duration::from_secs(5);

struct Record {
    written: Vec<(u64, Instant)>,
    good: Option<String>,
    parsed: bool,
}

static RECORD: Mutex<Record> = Mutex::new(Record {
    written: Vec::new(),
    good: None,
    parsed: false,
});

fn hash(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

impl Record {
    fn note_written(&mut self, text: &str, now: Instant) {
        self.written
            .retain(|(_, at)| now.duration_since(*at) < OWN_WRITE_WINDOW);
        self.written.push((hash(text), now));
        self.note_good(text);
    }

    fn is_own(&self, text: &str, now: Instant) -> bool {
        let hash = hash(text);
        let newest = self.written.last().is_some_and(|(h, _)| *h == hash);

        newest
            || self
                .written
                .iter()
                .any(|(h, at)| *h == hash && now.duration_since(*at) < OWN_WRITE_WINDOW)
    }

    fn note_good(&mut self, text: &str) {
        if self.good.as_deref() != Some(text) {
            self.good = Some(text.to_string());
        }
    }

    fn read(&mut self, text: &str, path: &Path) -> LookState {
        let e = match serde_json::from_str(text) {
            Ok(look) => {
                self.parsed = true;
                self.note_good(text);
                guard::note_parsed(path, text);
                return look;
            }
            Err(e) => e,
        };
        self.parsed = false;

        // A hand edit mid-session keeps the look it broke, and the next save copies the edit
        // first. With nothing to keep, the file moves aside before the defaults land on it.
        match self.good_look() {
            Some(look) => {
                guard::note_stale(path);
                log::warn!(
                    "look: {} doesn't parse, keeping the last look that did: {e}",
                    path.display()
                );
                look
            }
            None if guard::first_read(path) => {
                guard::set_aside(path, "look", &e);
                LookState::default()
            }

            None => {
                guard::note_stale(path);
                log::warn!("look: {} doesn't parse yet: {e}", path.display());
                LookState::default()
            }
        }
    }

    fn good_look(&self) -> Option<LookState> {
        serde_json::from_str(self.good.as_deref()?).ok()
    }

    fn fall_back(&mut self) -> LookState {
        self.parsed = false;
        self.good_look().unwrap_or_default()
    }
}

/// Called before the write lands, so the watch can never read the new text ahead of the record.
pub(crate) fn note_written(text: &str) {
    RECORD.lock().unwrap().note_written(text, Instant::now());
}

/// After our own look write lands: the file now holds text that parses, which is what the next
/// read would have found.
pub(crate) fn note_own_look() {
    RECORD.lock().unwrap().parsed = true;
}

pub fn loaded_from_file() -> bool {
    RECORD.lock().unwrap().parsed
}

pub fn is_own_write(text: &str) -> bool {
    RECORD.lock().unwrap().is_own(text, Instant::now())
}

pub fn forget_own_writes() {
    RECORD.lock().unwrap().written.clear();
}

/// Falls back to the last text that parsed: a write built on a defaulted look would save the
/// defaults over everything.
pub(crate) fn load(path: &Path, legacy: &serde_json::Value) -> LookState {
    match guard::read(path, "look") {
        guard::Loaded::Parsed(text) => RECORD.lock().unwrap().read(&text, path),
        guard::Loaded::Missing => {
            RECORD.lock().unwrap().parsed = false;
            LookState::from_legacy(legacy)
        }
        guard::Loaded::Reset => RECORD.lock().unwrap().fall_back(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record() -> Record {
        Record {
            written: Vec::new(),
            good: None,
            parsed: false,
        }
    }

    #[test]
    fn its_own_writes_are_recognized_and_an_edit_is_not() {
        let mut record = record();
        let now = Instant::now();
        record.note_written(r#"{"active_layout":"A"}"#, now);
        record.note_written(r#"{"active_layout":"B"}"#, now);

        assert!(record.is_own(r#"{"active_layout":"A"}"#, now));
        assert!(record.is_own(r#"{"active_layout":"B"}"#, now));
        assert!(!record.is_own(r#"{"active_layout":"C"}"#, now));
    }

    #[test]
    fn an_older_write_expires_and_the_newest_never_does() {
        let mut record = record();
        let then = Instant::now();
        record.note_written("old", then);
        record.note_written("new", then);

        let later = then + OWN_WRITE_WINDOW * 2;
        assert!(!record.is_own("old", later));
        assert!(record.is_own("new", later));
    }

    #[test]
    fn a_broken_file_keeps_the_last_look_that_parsed() {
        let mut record = record();
        let path = Path::new("workspace.json");
        let good = r#"{"bundle":{"name":"Critters"},"active_layout":"Main"}"#;

        let first = record.read(good, path);
        assert_eq!(first.bundle.name, "Critters");

        let broken = record.read(r#"{"bundle":{"name":"Crit"#, path);
        assert_eq!(broken.bundle.name, "Critters");
        assert_eq!(broken.active_layout.as_deref(), Some("Main"));
    }

    #[test]
    fn only_a_file_that_parsed_counts_as_loaded_from_it() {
        let mut record = record();
        let path = Path::new("workspace.json");

        record.read(r#"{"bundle":{"name":"Critters"}}"#, path);
        assert!(record.parsed);

        record.read("{", path);
        assert!(!record.parsed);
    }

    #[test]
    fn a_broken_file_with_nothing_before_it_resets_and_moves_aside() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("workspace.json");
        std::fs::write(&path, "{").unwrap();

        let mut record = record();
        let look = record.read("{", &path);

        assert!(look.bundle.name.is_empty());
        assert!(record.good.is_none());
        assert!(!path.exists());

        let copies = guard::copies_in(tmp.path(), "workspace.damaged-");
        assert_eq!(std::fs::read_to_string(&copies[0]).unwrap(), "{");
    }
}
