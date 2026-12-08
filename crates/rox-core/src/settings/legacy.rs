use std::path::Path;

use super::{LookState, assets, backup, roxw};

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

    if let (Some(data), Some(name)) = (shard.parent(), shard.file_name())
        && shard.exists()
        && let Err(e) = backup::keep(data, Path::new(name))
    {
        log::warn!("settings: backing up the look to {}: {e}", backup::V1);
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
