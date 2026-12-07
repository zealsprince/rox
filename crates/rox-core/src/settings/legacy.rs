use std::path::Path;

use super::{LookState, Settings, assets, roxw};

pub(super) fn seed_threshold(settings: &mut Settings, core: &serde_json::Value) {
    let legacy = settings.accounts.lastfm.threshold.take();
    if core.get("scrobble_threshold").is_some() {
        return;
    }
    if let Some(threshold) = legacy {
        settings.scrobble_threshold = threshold;
    }
}

pub(super) fn seed_scrobbling(settings: &mut Settings, core: &serde_json::Value) {
    let legacy = settings.accounts.lastfm.scrobbling.take();
    if core.get("scrobbling").is_some() {
        return;
    }
    if let Some(scrobbling) = legacy {
        settings.scrobbling = scrobbling;
    }
}

/// A symlink, dangling or not, is no backup of ours: `fresh` replaces it rather than writing
/// through it.
pub(super) fn backup_wanted(backup: &Path) -> bool {
    match std::fs::symlink_metadata(backup) {
        Ok(meta) => meta.file_type().is_symlink(),
        Err(_) => true,
    }
}

pub(super) fn back_up_presplit(backup: &Path, raw: &str) {
    if backup_wanted(backup)
        && let Err(e) = rox_package::fresh::write(backup, raw)
    {
        log::warn!("settings: backing up to {}: {e}", backup.display());
    }
}

pub(super) fn drain_v1_look_in(
    look: &mut LookState,
    assets_dir: &Path,
    shard: &Path,
    announce: bool,
) -> bool {
    let inline = look
        .bundle
        .shaders
        .iter()
        .flat_map(|shader| &shader.assets)
        .any(|carried| !carried.data.is_empty());
    if !inline {
        return false;
    }

    let backup = shard.with_extension("json.bak-v1");
    if backup_wanted(&backup)
        && shard.exists()
        && let Err(e) = rox_package::fresh::copy(shard, &backup)
    {
        log::warn!("settings: backing up to {}: {e}", backup.display());
        return false;
    }

    let mut bundle = look.bundle.clone();
    let drained = roxw::upgrade(&mut bundle);
    if announce {
        log::info!("settings: moving {} shader images to files", drained.len());
    }

    for (asset, bytes) in &drained {
        let path = assets_dir.join(&asset.file);
        let current = assets::sha256_file(&path).ok();
        if current.is_some_and(|(_, sha256)| sha256 == asset.sha256) {
            continue;
        }

        if let Err(e) = assets::write_file_in(assets_dir, &asset.file, bytes) {
            log::warn!("settings: moving shader images: {e}");
            return false;
        }
    }

    look.bundle = bundle;

    true
}
