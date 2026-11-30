//! Renderers out of the plugins folder. A renderer ships as a `.roxr` with a
//! `renderer.json` and lives in the renderers folder (ADR 37 as amended
//! 2026-11-29). One installed before that sits in the plugins folder, as a
//! folder or a `.roxp` whose `plugin.json` declares a renderer, and this
//! moves it across at startup with its manifest renamed.
//!
//! The folder hash covers every file's name, so the rename is a new hash and
//! the old approval doesn't stand for it: the renderer comes up switched off
//! as changed on disk, and the user's switch approves it again. Nothing here
//! approves or switches anything on. What can't be moved stays where it is,
//! and the scan refuses it with the line that says where it goes.

use std::path::{Path, PathBuf};

use rox_package::kind::{self, Kind};

use crate::{hash, manifest, package};

/// One renderer moved, from its place in the plugins folder to its place in
/// the renderers folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moved {
    pub from: PathBuf,
    pub to: PathBuf,
}

/// Moves every renderer the plugins folder holds into `renderers`. `cache`
/// is the plugin cache, where a package is unpacked to be packed again; the
/// scan sweeps whatever a failed move leaves there. Blocking.
pub fn renderers(plugins: &Path, renderers: &Path, cache: &Path) -> Vec<Moved> {
    let mut moved = Vec::new();

    for entry in std::fs::read_dir(plugins).into_iter().flatten().flatten() {
        let path = entry.path();

        // A link is the scan's to refuse, never followed here.
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let attempt = if file_type.is_dir() {
            move_folder(&path, renderers)
        } else if file_type.is_file() && Kind::of_path(&path) == Some(Kind::Plugin) {
            move_package(&path, renderers, cache)
        } else {
            continue;
        };

        match attempt {
            Ok(Some(to)) => {
                log::info!(
                    "plugins: moved renderer {} to {}",
                    path.display(),
                    to.display()
                );
                moved.push(Moved { from: path, to });
            }
            Ok(None) => {}
            Err(e) => log::warn!("plugins: left renderer {} where it is: {e}", path.display()),
        }
    }

    moved
}

/// The id a `plugin.json` that declares a renderer gives, or None for any
/// other manifest.
fn renderer_id(text: &str) -> Option<String> {
    if kind::declared(text) != Some(Kind::Renderer) {
        return None;
    }

    let document: serde_json::Value = serde_json::from_str(text).ok()?;
    let id = document["id"].as_str()?;

    manifest::valid_id(id).then(|| id.to_string())
}

fn move_folder(folder: &Path, renderers: &Path) -> Result<Option<PathBuf>, String> {
    let old = folder.join(Kind::Plugin.manifest());
    let new_name = Kind::Renderer.manifest();

    let plain = old.symlink_metadata().is_ok_and(|meta| meta.is_file());
    if !plain || folder.join(new_name).symlink_metadata().is_ok() {
        return Ok(None);
    }

    let text = read_capped(&old)?;
    if kind::declared(&text) != Some(Kind::Renderer) {
        return Ok(None);
    }

    let name = folder.file_name().ok_or("the folder has no name")?;
    let to = renderers.join(name);
    if to.symlink_metadata().is_ok() {
        return Err(format!("{} is already there", to.display()));
    }

    std::fs::create_dir_all(renderers).map_err(|e| format!("{}: {e}", renderers.display()))?;

    // The manifest first, in place, so a folder that won't take the rename
    // (copied read-only out of a nix store, say) stays whole where it was.
    let renamed = folder.join(new_name);
    std::fs::rename(&old, &renamed).map_err(|e| format!("{}: {e}", renamed.display()))?;

    if let Err(e) = std::fs::rename(folder, &to) {
        let _ = std::fs::rename(&renamed, &old);
        return Err(format!("{}: {e}", to.display()));
    }

    Ok(Some(to))
}

fn move_package(archive: &Path, renderers: &Path, cache: &Path) -> Result<Option<PathBuf>, String> {
    let old_name = Kind::Plugin.manifest();
    let new_name = Kind::Renderer.manifest();

    let entries = rox_package::list(archive, &package::LIMITS)?;
    let holds = |name: &str| entries.iter().any(|entry| entry.name == name);
    if !holds(old_name) || holds(new_name) {
        return Ok(None);
    }

    let bytes = rox_package::read(archive, old_name, manifest::MAX_BYTES)?;
    let text = String::from_utf8(bytes).map_err(|_| format!("{old_name} isn't UTF-8"))?;
    let Some(id) = renderer_id(&text) else {
        return Ok(None);
    };

    let to = renderers.join(format!("{id}.{}", Kind::Renderer.ext()));
    if to.symlink_metadata().is_ok() {
        return Err(format!("{} is already there", to.display()));
    }

    // The id passed `valid_id`, so the scratch folder is one plain name
    // inside the cache, which the next scan sweeps.
    let scratch = cache.join(format!("moving-{id}"));
    let _ = package::clear(&scratch);
    std::fs::create_dir_all(cache).map_err(|e| format!("{}: {e}", cache.display()))?;
    std::fs::create_dir_all(renderers).map_err(|e| format!("{}: {e}", renderers.display()))?;

    let repacked = repack(archive, &scratch, &to);
    let _ = package::clear(&scratch);
    if let Err(e) = repacked {
        let _ = std::fs::remove_file(&to);
        return Err(e);
    }

    // The new file is whole and checked, so the old one can go. One that
    // won't is refused by the scan beside the new one.
    if let Err(e) = std::fs::remove_file(archive) {
        log::warn!("plugins: couldn't remove {}: {e}", archive.display());
    }

    Ok(Some(to))
}

/// Unpacked, the manifest renamed, packed again as `to`, then held to what
/// was unpacked: the new file has to read as a renderer and hash as the
/// renamed folder does.
fn repack(archive: &Path, scratch: &Path, to: &Path) -> Result<(), String> {
    rox_package::unpack(archive, scratch, &package::LIMITS, true, &|entry| {
        hash::hashed(&entry.name)
    })?;
    std::fs::rename(
        scratch.join(Kind::Plugin.manifest()),
        scratch.join(Kind::Renderer.manifest()),
    )
    .map_err(|e| e.to_string())?;

    let mut files = Vec::new();
    hash::walk(scratch, "", &mut files)?;
    rox_package::pack(to, &files)?;

    let peek = package::peek(to)?;
    let unpacked = hash::folder_hash(scratch)?;
    if !peek.manifest.is_renderer() || peek.hash != unpacked {
        return Err("the repacked file doesn't match what was unpacked".into());
    }

    Ok(())
}

fn read_capped(path: &Path) -> Result<String, String> {
    use std::io::Read;

    let mut text = String::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(manifest::MAX_BYTES).read_to_string(&mut text))
        .map_err(|e| format!("{}: {e}", path.display()))?;

    Ok(text)
}
