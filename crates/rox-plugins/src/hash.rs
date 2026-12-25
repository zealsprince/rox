//! A symlink refuses the plugin: following one would let the approved hash stand for bytes outside
//! the folder.

use std::io::{self, Read};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// `__pycache__` isn't here: Python runs a planted `.pyc`.
const SKIPPED: [&str; 3] = [".DS_Store", "Thumbs.db", "desktop.ini"];

const DS_STORE_MAGIC: &[u8] = b"\0\0\0\x01Bud1";
const THUMBS_MAGIC: &[u8] = b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1";
const DESKTOP_INI_MAX: u64 = 64 * 1024;

/// Matched without case, since a case-folding volume would open `_ROX/` as the same folder.
pub(crate) const RESERVED: &str = "_rox";

pub fn folder_hash(dir: &Path) -> Result<String, String> {
    let mut files = Vec::new();
    walk(dir, "", &mut files)?;

    files.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));

    let mut hasher = Sha256::new();
    for (rel, path) in &files {
        let bytes = std::fs::read(path).map_err(|e| format!("{rel}: {e}"))?;
        feed(&mut hasher, rel, &bytes);
    }

    Ok(hex(hasher))
}

/// The same framing, order and skipped names as `folder_hash`.
pub fn archive_hash(archive: &Path) -> Result<String, String> {
    let mut entries: Vec<rox_package::Entry> = rox_package::list(archive, &crate::package::LIMITS)?
        .into_iter()
        .filter(|entry| hashed(&entry.name))
        .collect();

    entries.sort_by(|a, b| a.name.as_bytes().cmp(b.name.as_bytes()));

    let mut hasher = Sha256::new();
    for entry in &entries {
        let bytes = rox_package::read(archive, &entry.name, entry.bytes)?;
        feed(&mut hasher, &entry.name, &bytes);
    }

    Ok(hex(hasher))
}

/// Anything this drops never reaches the folder plugin code runs from.
pub(crate) fn hashed(name: &str) -> bool {
    let last = name.rsplit('/').next().unwrap_or(name);

    !SKIPPED.contains(&last) && !reserved(name)
}

/// Without case, since a case-folding volume opens `thumbs.DB` as the skipped file.
pub(crate) fn names_skipped(path: &str) -> bool {
    let path = path.to_ascii_lowercase();

    SKIPPED
        .iter()
        .any(|name| path.contains(&name.to_ascii_lowercase()))
}

/// The hash leaves these files out, so one holding anything but what a file manager writes would
/// be code nobody approved.
fn check_skipped(name: &str, path: &Path) -> Result<(), String> {
    match system_wrote(name, path) {
        Ok(true) => Ok(()),
        Ok(false) => Err("isn't what the system keeps under that name: delete it".into()),
        // The file manager takes its own files away at any time.
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        // Explorer can hold Thumbs.db open unshared: a sharing or a lock violation.
        Err(e) if cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33)) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

fn system_wrote(name: &str, path: &Path) -> io::Result<bool> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(DESKTOP_INI_MAX + 1)
        .read_to_end(&mut bytes)?;

    if bytes.is_empty() {
        return Ok(true);
    }

    Ok(match name {
        ".DS_Store" => bytes.starts_with(DS_STORE_MAGIC),
        "Thumbs.db" => bytes.starts_with(THUMBS_MAGIC),
        _ => bytes.len() as u64 <= DESKTOP_INI_MAX && ini_only(&bytes),
    })
}

/// Explorer writes desktop.ini in UTF-16 or the system's code page.
fn ini_only(bytes: &[u8]) -> bool {
    let text = match bytes {
        [0xff, 0xfe, wide @ ..] => {
            let units: Vec<u16> = wide
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_le_bytes(*pair))
                .collect();
            String::from_utf16_lossy(&units)
        }
        _ => String::from_utf8_lossy(bytes).into_owned(),
    };

    let mut in_section = false;
    for line in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
        if line.is_empty() || line.starts_with(';') {
            continue;
        }

        if line.starts_with('[') && line.ends_with(']') {
            in_section = true;
            continue;
        }

        if !in_section || !line.contains('=') {
            return false;
        }
    }

    true
}

fn reserved(name: &str) -> bool {
    name.split_once('/')
        .is_some_and(|(first, _)| first.eq_ignore_ascii_case(RESERVED))
}

fn feed(hasher: &mut Sha256, rel: &str, bytes: &[u8]) {
    hasher.update(rel.as_bytes());
    hasher.update([0u8]);
    hasher.update((bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}

fn hex(hasher: Sha256) -> String {
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub(crate) fn walk(
    dir: &Path,
    prefix: &str,
    out: &mut Vec<(String, PathBuf)>,
) -> Result<(), String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;

    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name();

        // A name that isn't UTF-8 can't hash the same on every OS.
        let name = name
            .to_str()
            .ok_or_else(|| format!("{prefix}{}: not a UTF-8 name", name.to_string_lossy()))?;
        let rel = format!("{prefix}{name}");

        let kind = entry.file_type().map_err(|e| format!("{rel}: {e}"))?;
        if kind.is_symlink() {
            return Err(format!("{rel} is a symlink"));
        }

        if kind.is_dir() {
            walk(&entry.path(), &format!("{rel}/"), out)?;
            continue;
        }

        if SKIPPED.contains(&name) {
            // A pipe under the name would block the read.
            if !kind.is_file() {
                return Err(format!("{rel} isn't a plain file"));
            }

            check_skipped(name, &entry.path()).map_err(|e| format!("{rel} {e}"))?;
            continue;
        }

        out.push((rel, entry.path()));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Scratch {
            let dir =
                std::env::temp_dir().join(format!("rox-plugins-hash-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();

            let scratch = Scratch(dir);
            scratch.write("plugin.json", "{}");
            scratch.write("lib/tones.py", "print('hi')");

            scratch
        }

        fn write(&self, rel: &str, text: impl AsRef<[u8]>) {
            let path = self.0.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }

        fn hash(&self) -> String {
            folder_hash(&self.0).expect("the folder hashes")
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_hash_is_stable_across_runs() {
        let scratch = Scratch::new("stable");

        let first = scratch.hash();
        assert_eq!(first.len(), 64);
        assert_eq!(scratch.hash(), first);
    }

    #[test]
    fn the_hash_matches_the_contract_layout() {
        let scratch = Scratch::new("layout");

        let mut hasher = Sha256::new();
        for (rel, text) in [("lib/tones.py", "print('hi')"), ("plugin.json", "{}")] {
            hasher.update(rel.as_bytes());
            hasher.update([0u8]);
            hasher.update((text.len() as u64).to_le_bytes());
            hasher.update(text.as_bytes());
        }
        let expected: String = hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();

        assert_eq!(scratch.hash(), expected);
    }

    #[test]
    fn a_renamed_manifest_changes_the_hash() {
        let scratch = Scratch::new("manifest-renamed");
        let before = scratch.hash();

        std::fs::rename(
            scratch.0.join("plugin.json"),
            scratch.0.join("renderer.json"),
        )
        .unwrap();
        assert_ne!(scratch.hash(), before);
    }

    #[test]
    fn a_changed_byte_changes_the_hash() {
        let scratch = Scratch::new("byte");
        let before = scratch.hash();

        scratch.write("lib/tones.py", "print('ho')");
        assert_ne!(scratch.hash(), before);
    }

    // The approval is this hash, so an argument added after approval asks again.
    #[test]
    fn changed_arguments_change_the_hash() {
        let scratch = Scratch::new("args");
        let entry = |args: &str| {
            format!(
                r#"{{ "entry": {{ "script": {{ "path": "lib/tones.py", "interpreter": "python3", "args": {args} }} }} }}"#
            )
        };

        scratch.write("plugin.json", entry(r#"["-u"]"#));
        let before = scratch.hash();

        scratch.write("plugin.json", entry(r#"["-u", "-X", "dev"]"#));
        assert_ne!(scratch.hash(), before);
    }

    #[test]
    fn an_added_file_changes_the_hash() {
        let scratch = Scratch::new("added");
        let before = scratch.hash();

        scratch.write("lib/__pycache__/tones.cpython-312.pyc", "planted");
        assert_ne!(scratch.hash(), before, "a planted .pyc counts");
    }

    #[test]
    fn a_renamed_file_changes_the_hash() {
        let scratch = Scratch::new("renamed");
        let before = scratch.hash();

        std::fs::rename(
            scratch.0.join("lib/tones.py"),
            scratch.0.join("lib/tunes.py"),
        )
        .unwrap();
        assert_ne!(scratch.hash(), before);
    }

    #[test]
    fn os_litter_leaves_the_hash_alone() {
        let scratch = Scratch::new("litter");
        let before = scratch.hash();

        scratch.write(".DS_Store", b"\0\0\0\x01Bud1\0\0\x10\0");
        scratch.write("lib/.DS_Store", "");
        scratch.write("lib/Thumbs.db", b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1\0\0");
        scratch.write(
            "desktop.ini",
            "\r\n[.ShellClassInfo]\r\nIconResource=C:\\x.dll,-3\r\n; note\r\n",
        );
        assert_eq!(scratch.hash(), before);

        let wide: Vec<u8> = "\u{feff}[ViewState]\r\nMode=\r\nFolderType=Music\r\n"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        scratch.write("lib/desktop.ini", wide);
        assert_eq!(scratch.hash(), before);
    }

    #[test]
    fn code_under_a_litter_name_refuses_the_folder() {
        let scratch = Scratch::new("planted");

        for (rel, text) in [
            (".DS_Store", "#!/bin/sh\necho planted\n"),
            ("lib/Thumbs.db", "print('planted')"),
            ("lib/Thumbs.db", "\x7fELF"),
            ("desktop.ini", "echo planted\n"),
            ("desktop.ini", "a=1\n"),
            ("desktop.ini", "[.ShellClassInfo]\necho planted\n"),
        ] {
            scratch.write(rel, text);

            let err = folder_hash(&scratch.0).unwrap_err();
            assert_eq!(
                err,
                format!("{rel} isn't what the system keeps under that name: delete it"),
                "{text:?}"
            );
            std::fs::remove_file(scratch.0.join(rel)).unwrap();
        }

        folder_hash(&scratch.0).expect("deleting them clears it");
    }

    #[test]
    fn an_archive_skips_what_a_folder_skips() {
        let scratch = Scratch::new("archive");
        let before = scratch.hash();

        let mut files = Vec::new();
        for (name, text) in [
            ("plugin.json", "{}"),
            ("lib/tones.py", "print('hi')"),
            (".DS_Store", "finder"),
            ("lib/Thumbs.db", "explorer"),
            ("_rox/signature", "sig"),
            ("_ROX/signature.old", "sig"),
        ] {
            let source = scratch.0.with_extension(format!("src-{}", files.len()));
            std::fs::write(&source, text).unwrap();
            files.push((name.to_string(), source));
        }

        let archive = scratch.0.with_extension("roxp");
        rox_package::pack(&archive, &files).unwrap();
        let packed = archive_hash(&archive);

        for (_, source) in &files {
            let _ = std::fs::remove_file(source);
        }
        let _ = std::fs::remove_file(&archive);

        assert_eq!(packed.unwrap(), before);
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_refuses_the_folder() {
        let scratch = Scratch::new("symlink");
        std::os::unix::fs::symlink("/etc/hosts", scratch.0.join("lib/hosts")).unwrap();

        let err = folder_hash(&scratch.0).unwrap_err();
        assert_eq!(err, "lib/hosts is a symlink");
    }
}
