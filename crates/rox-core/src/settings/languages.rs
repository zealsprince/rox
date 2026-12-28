//! The languages the user imported, one file each in the data folder. A file that no longer
//! loads is skipped, never deleted, and listed so it can be removed.

use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use rox_i18n::import::{self, Checked, Refusal};

use super::data_dir;

/// More than anyone keeps, and few enough that a folder of junk can't hold up the start.
const MAX_FILES: usize = 64;

/// A file in the folder, as it was last read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stored {
    pub file: String,
    pub state: Result<Loaded, Refusal>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loaded {
    pub id: &'static str,
    pub name: String,
    pub strings: usize,
    pub total: usize,
}

/// What an import brought in.
pub struct Added {
    pub language: Loaded,
    pub left_out: Vec<import::LeftOut>,
}

static STORED: Mutex<Vec<Stored>> = Mutex::new(Vec::new());

/// The folder's name in the data folder.
pub const DIR: &str = "languages";

pub fn dir() -> PathBuf {
    data_dir().join(DIR)
}

pub fn stored() -> Vec<Stored> {
    held().clone()
}

fn held() -> std::sync::MutexGuard<'static, Vec<Stored>> {
    STORED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Lists every stored file as a language. Before the first `rox_i18n::set_locale`, which can only
/// pick from what's listed.
pub fn load() {
    load_from(&dir());
}

/// `load` for a data folder that isn't the one in use.
pub fn load_from(dir: &Path) {
    let mut stored: Vec<Stored> = Vec::new();

    for file in files_in(dir) {
        let state = read(&dir.join(&file)).and_then(|bytes| import::check(&bytes, &file));
        let state = match state {
            Ok(checked) if holds(&stored, &checked.id) => {
                log::warn!("languages: {file}: {} is loaded already", checked.id);
                continue;
            }

            Ok(checked) => {
                let (loaded, _) = list(checked, &file);
                Ok(loaded)
            }

            Err(refusal) => {
                log::warn!("languages: skipped {}", refusal.describe(&file));
                Err(refusal)
            }
        };

        stored.push(Stored { file, state });
    }

    *held() = stored;
}

fn holds(stored: &[Stored], id: &str) -> bool {
    stored
        .iter()
        .any(|held| held.state.as_ref().is_ok_and(|loaded| loaded.id == id))
}

fn files_in(dir: &Path) -> Vec<String> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Vec::new(),
        Err(e) => {
            log::warn!("languages: couldn't list {}: {e}", dir.display());
            return Vec::new();
        }
    };

    let mut files: Vec<String> = entries
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| {
            Path::new(name)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("ftl"))
        })
        .collect();
    files.sort();
    files.truncate(MAX_FILES);
    files
}

fn list(checked: Checked, file: &str) -> (Loaded, Vec<import::LeftOut>) {
    const LOGGED: usize = 100;

    for left in checked.left_out.iter().take(LOGGED) {
        log::warn!(
            "languages: {file}: line {}: left out {}: {}",
            left.line,
            left.key,
            left.why.describe()
        );
    }

    let (name, strings, total) = (checked.name.clone(), checked.strings, checked.total);
    let left_out = checked.left_out.clone();
    let loaded = Loaded {
        id: rox_i18n::add_import(checked),
        name,
        strings,
        total,
    };
    (loaded, left_out)
}

/// The file's bytes, read no further than one past the cap. Only a regular file is opened: a pipe
/// would block the start for good.
pub fn read(path: &Path) -> Result<Vec<u8>, Refusal> {
    let unreadable = |e: io::Error| Refusal::Unreadable(e.to_string());

    if !std::fs::metadata(path).map_err(unreadable)?.is_file() {
        return Err(Refusal::NotText);
    }

    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(unreadable)?
        .take(import::MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(unreadable)?;

    Ok(bytes)
}

/// Checks a file the user picked, keeps a copy and lists it. The checked bytes are the ones
/// stored, so the file can't change in between.
pub fn import(path: &Path) -> Result<Added, Refusal> {
    import_in(&dir(), path)
}

fn import_in(dir: &Path, path: &Path) -> Result<Added, Refusal> {
    let bytes = read(path)?;
    let picked = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let checked = import::check(&bytes, &picked)?;

    // The id is the one part of the name that comes from the file, and the check leaves it
    // letters, digits and dashes. The prefix keeps `con` and `aux` off Windows's device names.
    let file = format!("rox-{}.ftl", checked.id);
    keep(dir, &file, &bytes).map_err(|e| Refusal::Unsaved(e.to_string()))?;

    let (language, left_out) = list(checked, &file);

    let mut held = held();
    let replaced = |held: &Stored| {
        held.file == file
            || held
                .state
                .as_ref()
                .is_ok_and(|loaded| loaded.id == language.id)
    };
    for old in held.iter().filter(|held| replaced(held)) {
        if old.file != file {
            let _ = std::fs::remove_file(dir.join(&old.file));
        }
    }
    held.retain(|held| !replaced(held));
    held.push(Stored {
        file,
        state: Ok(language.clone()),
    });
    held.sort_by(|a, b| a.file.cmp(&b.file));

    Ok(Added { language, left_out })
}

fn keep(dir: &Path, file: &str, bytes: &[u8]) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;

    let staged = dir.join(format!("{file}.tmp"));
    rox_package::fresh::write_synced(&staged, bytes)?;
    std::fs::rename(&staged, dir.join(file)).inspect_err(|_| {
        let _ = std::fs::remove_file(&staged);
    })
}

/// Deletes a stored file and takes its language off the list. Gives the language it held.
pub fn remove(file: &str) -> io::Result<Option<&'static str>> {
    remove_in(&dir(), file)
}

fn remove_in(dir: &Path, file: &str) -> io::Result<Option<&'static str>> {
    let mut held = held();
    let Some(at) = held.iter().position(|held| held.file == file) else {
        return Ok(None);
    };

    match std::fs::remove_file(dir.join(&held[at].file)) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }

    let id = held.remove(at).state.ok().map(|loaded| loaded.id);
    if let Some(id) = id {
        rox_i18n::remove_import(id);
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The list and the languages are the process's own, so the tests that change them take turns.
    fn alone() -> std::sync::MutexGuard<'static, ()> {
        static TURN: Mutex<()> = Mutex::new(());
        TURN.lock().unwrap_or_else(PoisonError::into_inner)
    }

    const CORNISH: &str =
        "language-code = kw\nlanguage-name = Kernewek\nsettings-language = Yeth\n";

    fn listed(id: &str) -> bool {
        rox_i18n::languages()
            .iter()
            .any(|language| language.id == id && language.imported)
    }

    #[test]
    fn an_import_is_kept_loaded_again_and_removed() {
        let _turn = alone();
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path().join("languages");
        let picked = tmp.path().join("whatever I called it.ftl");
        std::fs::write(&picked, CORNISH).unwrap();

        let added = import_in(&folder, &picked).unwrap();
        assert_eq!((added.language.id, added.language.strings), ("kw", 1));
        assert!(listed("kw"));
        assert_eq!(
            std::fs::read_to_string(folder.join("rox-kw.ftl")).unwrap(),
            CORNISH
        );
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);

        rox_i18n::remove_import("kw");
        assert!(!listed("kw"));
        load_from(&folder);
        assert!(listed("kw"), "the next start finds it");

        assert_eq!(remove_in(&folder, "rox-kw.ftl").unwrap(), Some("kw"));
        assert!(!listed("kw"));
        assert!(stored().is_empty());
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
        assert!(picked.exists(), "the file picked is the user's");
    }

    #[test]
    fn a_refused_file_leaves_the_import_before_it() {
        let _turn = alone();
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path().join("languages");
        let picked = tmp.path().join("kw.ftl");
        std::fs::write(&picked, CORNISH).unwrap();
        import_in(&folder, &picked).unwrap();

        std::fs::write(&picked, format!("{CORNISH}toast-copied = {{ $oh\n")).unwrap();
        assert!(matches!(
            import_in(&folder, &picked),
            Err(Refusal::Syntax { .. })
        ));
        assert!(listed("kw"));
        assert_eq!(
            std::fs::read_to_string(folder.join("rox-kw.ftl")).unwrap(),
            CORNISH
        );

        remove_in(&folder, "rox-kw.ftl").unwrap();
    }

    #[test]
    fn a_stored_file_that_broke_is_listed_and_can_be_removed() {
        let _turn = alone();
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path();
        std::fs::write(folder.join("rox-br.ftl"), b"\xff\xfe\x00").unwrap();
        std::fs::write(folder.join("rox-kw.ftl"), CORNISH).unwrap();
        std::fs::write(folder.join("notes.txt"), "mine").unwrap();
        std::fs::create_dir(folder.join("rox-cy.ftl")).unwrap();

        load_from(folder);
        assert!(listed("kw") && !listed("br"));
        let broken: Vec<String> = stored()
            .into_iter()
            .filter(|held| held.state.is_err())
            .map(|held| held.file)
            .collect();
        assert_eq!(broken, ["rox-br.ftl", "rox-cy.ftl"]);

        assert_eq!(remove_in(folder, "rox-br.ftl").unwrap(), None);
        assert!(!folder.join("rox-br.ftl").exists());
        assert!(remove_in(folder, "../notes.txt").unwrap().is_none());
        assert!(folder.join("notes.txt").exists());

        remove_in(folder, "rox-kw.ftl").unwrap();
        load_from(&folder.join("nowhere"));
        assert!(stored().is_empty());
    }
}
