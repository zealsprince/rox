//! The cached copy is rehashed at every scan, so the copy that runs is the copy that was approved.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::SystemTime;

use rox_package::kind::{self, Kind, Wrong};
use rox_package::{Limits, preview};

use crate::hash;
use crate::load_error::LoadError;
use crate::loader::{self, Origin};
use crate::manifest::{self, Manifest};

pub const LIMITS: Limits = Limits {
    max_entries: 20_000,
    max_total: 1 << 30,
    max_ratio: 0,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Peek {
    pub manifest: Manifest,
    pub document: serde_json::Value,
    pub hash: String,
}

type Stamp = (u64, Option<SystemTime>);

static PEEKS: LazyLock<Mutex<HashMap<PathBuf, (Stamp, Peek)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn peek(archive: &Path) -> Result<Peek, LoadError> {
    let kind = Kind::of_path(archive).ok_or(LoadError::NotAPackage)?;
    let meta = std::fs::metadata(archive).map_err(|e| at(archive, e))?;
    let stamp = (meta.len(), meta.modified().ok());

    let remembered = PEEKS
        .lock()
        .ok()
        .and_then(|peeks| peeks.get(archive).cloned());
    if let Some((seen, peek)) = remembered
        && seen == stamp
    {
        return Ok(peek);
    }

    let peek = read_peek(archive, kind)?;
    if let Ok(mut peeks) = PEEKS.lock() {
        peeks.insert(archive.to_path_buf(), (stamp, peek.clone()));
    }

    Ok(peek)
}

fn at(path: &Path, e: impl std::fmt::Display) -> LoadError {
    LoadError::Archive {
        detail: format!("{}: {e}", path.display()),
    }
}

fn read_peek(archive: &Path, kind: Kind) -> Result<Peek, LoadError> {
    let entries = rox_package::list(archive, &LIMITS).map_err(LoadError::archive)?;
    let holds = |name: &str| entries.iter().any(|entry| entry.name == name);

    let file = kind.manifest();
    if !holds(file) {
        let other = kind.other().manifest();
        if holds(other) {
            let declared = read_manifest(archive, other)
                .ok()
                .and_then(|text| kind::declared(&text))
                .unwrap_or(kind.other());
            return Err(wrong_file(declared));
        }
        return Err(no_manifest(&entries, file));
    }

    let text = read_manifest(archive, file)?;
    if let Some(declared) = kind::declared(&text)
        && declared != kind
    {
        return Err(wrong_file(declared));
    }

    let hash = hash::archive_hash(archive).map_err(LoadError::archive)?;
    let manifest = manifest::parse_in(&text, file)?;
    let document = serde_json::from_str(&text).unwrap_or(serde_json::Value::Null);

    Ok(Peek {
        manifest,
        document,
        hash,
    })
}

fn wrong_file(kind: Kind) -> LoadError {
    LoadError::WrongKind {
        kind,
        wrong: Wrong::File,
    }
}

fn read_manifest(archive: &Path, file: &str) -> Result<String, LoadError> {
    let bytes =
        rox_package::read(archive, file, manifest::MAX_BYTES).map_err(LoadError::archive)?;

    String::from_utf8(bytes).map_err(|_| LoadError::NotUtf8 {
        file: file.to_string(),
    })
}

fn no_manifest(entries: &[rox_package::Entry], file: &str) -> LoadError {
    let wrappers: Vec<&str> = entries
        .iter()
        .filter_map(|entry| entry.name.strip_suffix(file)?.strip_suffix('/'))
        .filter(|folder| !folder.contains('/'))
        .collect();

    match wrappers.as_slice() {
        [folder] => LoadError::NotAtTop {
            file: file.to_string(),
            folder: folder.to_string(),
        },
        _ => LoadError::NoManifest {
            file: file.to_string(),
        },
    }
}

/// Where a package's unpacked copies sit under the cache, apart from the other kind's with its id.
pub fn copies_of(cache: &Path, kind: Kind, id: &str) -> PathBuf {
    cache.join(kind.folder()).join(id)
}

pub fn unpack(archive: &Path, cache: &Path) -> Result<PathBuf, LoadError> {
    let peek = peek(archive)?;

    let home = copies_of(cache, peek.manifest.kind(), &peek.manifest.id);
    let target = home.join(&peek.hash[..16]);

    // A link here would run the plugin from wherever it points.
    for held in [home.parent().unwrap_or(&home), home.as_path()] {
        if held.symlink_metadata().is_ok_and(|meta| !meta.is_dir()) {
            clear(held).map_err(|e| at(held, e))?;
        }
    }

    let real_dir = target.symlink_metadata().is_ok_and(|meta| meta.is_dir());
    if real_dir && hash::folder_hash(&target).is_ok_and(|now| now == peek.hash) {
        return Ok(target);
    }

    clear(&target).map_err(|e| at(&target, e))?;
    std::fs::create_dir_all(&home).map_err(|e| at(&home, e))?;
    rox_package::unpack(archive, &target, &LIMITS, true, &|entry| {
        hash::hashed(&entry.name)
    })
    .map_err(LoadError::archive)?;

    // The guard: what landed on disk is what the archive's hash stands for.
    let unpacked = hash::folder_hash(&target);
    if unpacked.as_ref().is_ok_and(|now| *now == peek.hash) {
        return Ok(target);
    }

    let _ = clear(&target);
    Err(LoadError::Archive {
        detail: match unpacked {
            Err(e) => e,
            Ok(_) => "the unpacked copy doesn't match its package".to_string(),
        },
    })
}

pub fn pack(folder: &Path, kind: Kind, archive: &Path) -> Result<Vec<preview::Packed>, String> {
    let id = folder
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| format!("{} has no usable name", folder.display()))?;

    if Kind::of_path(archive) != Some(kind) {
        return Err(kind.wrong(Wrong::File));
    }

    let loaded = loader::load(id.to_string(), folder.to_path_buf(), Origin::Folder, kind);
    if !loaded.runs() {
        return Err(loaded
            .error
            .map_or_else(|| format!("{id} doesn't load"), String::from));
    }

    if inside(archive, folder) {
        return Err(format!("the package can't go inside {id}/"));
    }

    let declared = loaded
        .manifest
        .as_ref()
        .map(|manifest| manifest.meta.previews.as_slice())
        .unwrap_or_default();
    let previews = preview::check_folder(folder, declared)?;

    let mut files = Vec::new();
    hash::walk(folder, "", &mut files)?;
    rox_package::pack(archive, &files)?;

    // A file saved mid-pack would ship bytes nobody approved under this hash.
    let packed = hash::archive_hash(archive);
    if packed.as_ref().is_ok_and(|hash| *hash == loaded.hash) {
        return Ok(previews);
    }

    let _ = std::fs::remove_file(archive);
    Err(match packed {
        Err(e) => e,
        Ok(_) => format!("{id} changed while it was packed"),
    })
}

fn inside(archive: &Path, folder: &Path) -> bool {
    let (Some(parent), Some(name)) = (archive.parent(), archive.file_name()) else {
        return false;
    };
    let parent = match parent.as_os_str().is_empty() {
        true => Path::new("."),
        false => parent,
    };

    match (parent.canonicalize(), folder.canonicalize()) {
        (Ok(parent), Ok(folder)) => parent.join(name).starts_with(folder),
        _ => false,
    }
}

pub(crate) fn clear(path: &Path) -> std::io::Result<()> {
    match path.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
        Ok(meta) if meta.is_dir() => std::fs::remove_dir_all(path),
        // A directory link on Windows only goes with `remove_dir`.
        Ok(_) => std::fs::remove_file(path).or_else(|_| std::fs::remove_dir(path)),
    }
}
