//! The Milkdrop presets rox ships, copied into the user's own presets folder so every browser,
//! rotation and favourite treats them as the files they are.
//!
//! The folder is the user's. A preset lands there once, and from then on rox only replaces a copy
//! that still matches what it wrote: one that was edited or deleted stays that way.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rox_core::settings;
use rox_design::assets;

const STAMP: &str = "shipped.json";

/// What rox last wrote under each file name, as the sha256 of the bytes.
type Stamp = BTreeMap<String, String>;

pub(crate) fn seed() {
    let dir = settings::milkdrop_dir();
    let shipped = assets::shipped_milkdrop();

    seed_in(
        &settings::milkdrop_shipped_dir(),
        &dir.join(STAMP),
        &shipped,
    );
}

fn seed_in<B: AsRef<[u8]>>(folder: &Path, stamp_path: &Path, shipped: &[(String, B)]) {
    let was = read_stamp(stamp_path);
    let mut now = Stamp::new();

    for (name, bytes) in shipped {
        let bytes = bytes.as_ref();
        let hash = settings::assets::sha256_hex(bytes);
        let path = folder.join(name);

        let write = match was.get(name) {
            // This version's copy went out before. Whatever happened to it since is the user's.
            Some(wrote) if *wrote == hash => false,

            // The preset changed in this build: only an untouched copy follows it.
            Some(wrote) => hash_of(&path).as_deref() == Some(wrote.as_str()),

            // A file of the user's under the same name stays.
            None => !path.exists(),
        };

        if write && let Err(e) = write_preset(&path, bytes) {
            // Not stamped, so the next start tries again.
            log::warn!("milkdrop: writing {}: {e}", path.display());
            continue;
        }

        now.insert(name.clone(), hash);
    }

    // A preset this build no longer ships goes, when its copy is still the one rox wrote.
    for (name, wrote) in &was {
        if now.contains_key(name) {
            continue;
        }

        let path = folder.join(name);
        if hash_of(&path).as_deref() == Some(wrote.as_str()) {
            let _ = std::fs::remove_file(&path);
        }
    }

    if now != was {
        settings::write_json(stamp_path, &now, "milkdrop: shipped presets");
    }
}

fn read_stamp(path: &Path) -> Stamp {
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn hash_of(path: &Path) -> Option<String> {
    std::fs::read(path)
        .ok()
        .map(|bytes| settings::assets::sha256_hex(&bytes))
}

fn write_preset(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }

    // Written beside and renamed, so a scan never lists half a preset.
    let tmp = tmp_path(path);
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// A dot name, which the preset scan passes over.
fn tmp_path(path: &Path) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy();

    path.with_file_name(format!(".{name}.tmp"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(presets: &[(&str, &str)]) -> Vec<(String, Vec<u8>)> {
        presets
            .iter()
            .map(|(name, text)| (name.to_string(), text.as_bytes().to_vec()))
            .collect()
    }

    fn folder() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path().join("presets").join(settings::MILKDROP_SHIPPED);
        let stamp = tmp.path().join(STAMP);

        (tmp, folder, stamp)
    }

    fn text(path: &Path) -> Option<String> {
        std::fs::read_to_string(path).ok()
    }

    #[test]
    fn the_first_start_writes_every_preset() {
        let (_tmp, folder, stamp) = folder();

        seed_in(
            &folder,
            &stamp,
            &set(&[("a.milk", "one"), ("b.milk", "two")]),
        );

        assert_eq!(text(&folder.join("a.milk")).as_deref(), Some("one"));
        assert_eq!(text(&folder.join("b.milk")).as_deref(), Some("two"));
        assert!(
            std::fs::read_dir(&folder).unwrap().count() == 2,
            "no temp file is left"
        );
    }

    #[test]
    fn a_deleted_preset_stays_deleted() {
        let (_tmp, folder, stamp) = folder();
        let shipped = set(&[("a.milk", "one")]);

        seed_in(&folder, &stamp, &shipped);
        std::fs::remove_file(folder.join("a.milk")).unwrap();
        seed_in(&folder, &stamp, &shipped);

        assert_eq!(text(&folder.join("a.milk")), None);

        // And through a build that changes it.
        seed_in(&folder, &stamp, &set(&[("a.milk", "one, reworked")]));
        assert_eq!(text(&folder.join("a.milk")), None);
    }

    #[test]
    fn an_edited_preset_keeps_its_edit() {
        let (_tmp, folder, stamp) = folder();

        seed_in(&folder, &stamp, &set(&[("a.milk", "one")]));
        std::fs::write(folder.join("a.milk"), "mine").unwrap();

        seed_in(&folder, &stamp, &set(&[("a.milk", "one")]));
        assert_eq!(text(&folder.join("a.milk")).as_deref(), Some("mine"));

        seed_in(&folder, &stamp, &set(&[("a.milk", "one, reworked")]));
        assert_eq!(text(&folder.join("a.milk")).as_deref(), Some("mine"));
    }

    #[test]
    fn an_untouched_preset_follows_the_build() {
        let (_tmp, folder, stamp) = folder();

        seed_in(&folder, &stamp, &set(&[("a.milk", "one")]));
        seed_in(&folder, &stamp, &set(&[("a.milk", "one, reworked")]));

        assert_eq!(
            text(&folder.join("a.milk")).as_deref(),
            Some("one, reworked")
        );
    }

    #[test]
    fn a_file_of_the_users_under_a_shipped_name_stays() {
        let (_tmp, folder, stamp) = folder();
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("a.milk"), "mine").unwrap();

        seed_in(&folder, &stamp, &set(&[("a.milk", "one")]));

        assert_eq!(text(&folder.join("a.milk")).as_deref(), Some("mine"));
    }

    #[test]
    fn a_preset_dropped_from_the_build_goes_unless_it_was_edited() {
        let (_tmp, folder, stamp) = folder();

        seed_in(
            &folder,
            &stamp,
            &set(&[("a.milk", "one"), ("b.milk", "two")]),
        );
        std::fs::write(folder.join("b.milk"), "mine").unwrap();
        seed_in(&folder, &stamp, &set(&[]));

        assert_eq!(text(&folder.join("a.milk")), None);
        assert_eq!(text(&folder.join("b.milk")).as_deref(), Some("mine"));
    }

    #[test]
    fn every_shipped_preset_is_a_milk_file_in_no_folder() {
        for (name, bytes) in assets::shipped_milkdrop() {
            assert!(name.ends_with(".milk"), "{name}");
            assert!(!name.contains(['/', '\\']), "{name}");
            assert!(!bytes.is_empty(), "{name}");
        }
    }
}
