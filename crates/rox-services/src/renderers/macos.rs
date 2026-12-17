//! How a package is confined on macOS. The Linux counterparts are in the parent module, and
//! these read the same way on purpose.

use std::path::{Path, PathBuf};

use rox_core::settings::{self, Settings};
use rox_plugins::process::{self, Extra, Process};
use rox_plugins::sandbox::{self, Support, Tier};
use rox_plugins::{Loaded, manifest};

/// A sandboxed tier on a system that can't apply it now is an error, never an unconfined start.
pub(crate) fn plugin_confinement(
    folder: &Loaded,
    tier: Option<&Tier>,
    config: &serde_json::Value,
) -> Result<Option<sandbox::Profile>, String> {
    let Some(Tier::Sandboxed {
        network,
        hosts,
        folders,
        picked,
        interpreter,
        gaps,
    }) = tier
    else {
        return Ok(None);
    };

    let Support::Sandbox { gaps: now, .. } = sandbox::support() else {
        return Err("the sandbox can't be applied here".into());
    };
    if !hosts.is_empty() && now.hosts && !gaps.hosts {
        return Err("its host list can't be held here".into());
    }

    let home = settings::plugin_home_dir(&folder.id);
    let data = settings::plugin_data_dir(&folder.id);
    let mut reads = read_folders(folders);
    for key in picked {
        let written = config[key.as_str()].as_str().unwrap_or_default();
        match super::chosen_folder(written) {
            Ok(path) => reads.push(path),
            Err(why) => log::warn!(
                "plugin:{}: not granting the folder in {key}: {why:?}",
                folder.id
            ),
        }
    }

    let profile =
        sandbox::Profile::plugin(&folder.dir, interpreter, &home, &data, &reads, *network);
    let profile = match hosts.is_empty() || gaps.hosts {
        true => profile,
        false => profile.through_proxy(
            rox_plugins::hosts::parse_all(hosts).map_err(|why| format!("its host list {why}"))?,
        ),
    };

    Ok(Some(profile))
}

/// The Program Folders as a whole are never granted: only the install of each program the
/// manifest names. A program it doesn't declare gets nothing.
pub(super) fn interpreter_install(folder: &Loaded, data: Option<&Path>) -> Vec<PathBuf> {
    let Some(manifest) = folder.manifest.as_ref() else {
        return Vec::new();
    };

    let mut programs = Vec::new();
    if let Ok(command) = manifest::entry_for(manifest, &folder.dir) {
        programs.push(PathBuf::from(command.get_program()));
    }
    programs.extend(
        manifest
            .programs
            .iter()
            .filter_map(|program| manifest::find_program(program, Some(&folder.dir))),
    );

    let home = dirs::home_dir().and_then(|home| home.canonicalize().ok());
    sandbox::program_installs(&programs, &folder.dir, home.as_deref(), data)
}

pub(super) fn spawn_confined(
    folder: &Loaded,
    tier: &Tier,
    cache: &Path,
    command: std::process::Command,
    extra: Extra,
) -> Result<(Process, process::Pipes), String> {
    let Tier::Sandboxed {
        network,
        folders,
        interpreter,
        ..
    } = tier
    else {
        return Err("the sandbox can't be applied here".into());
    };

    if !matches!(sandbox::support(), Support::Sandbox { .. }) {
        return Err("the sandbox can't be applied here".into());
    }

    // The interpreter's install is the one the approval named, so a program that resolved
    // elsewhere since fails to start rather than gaining a grant.
    let reads = read_folders(folders);
    let profile = sandbox::Profile::renderer(&folder.dir, interpreter, cache, &reads, *network);

    process::spawn_confined(
        "renderer",
        &folder.id,
        command,
        &folder.dir,
        extra,
        &profile,
    )
}

/// A profile is fixed when the child starts, so a folder removed from the library stays
/// readable until the next start.
fn read_folders(folders: &[sandbox::Folder]) -> Vec<PathBuf> {
    use sandbox::Folder;

    let home = dirs::home_dir().and_then(|home| home.canonicalize().ok());
    let data = settings::data_dir().canonicalize().ok();

    let mut reads = Vec::new();
    for folder in folders {
        let named: Vec<PathBuf> = match folder {
            Folder::Library => Settings::load().library_roots,
            Folder::Music => dirs::audio_dir().into_iter().collect(),
            Folder::Pictures => dirs::picture_dir().into_iter().collect(),
            Folder::Videos => dirs::video_dir().into_iter().collect(),
            Folder::Documents => dirs::document_dir().into_iter().collect(),
            Folder::Downloads => dirs::download_dir().into_iter().collect(),
        };

        for path in named {
            match sandbox::grantable(&path, home.as_deref(), data.as_deref()) {
                Some(path) => reads.push(path),
                None => log::warn!(
                    "sandbox: not granting {} for {}: it holds the home or rox's data folder",
                    path.display(),
                    folder.key()
                ),
            }
        }
    }

    reads
}
