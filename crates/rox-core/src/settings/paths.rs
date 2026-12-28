use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use rox_package::kind::Kind;

use super::guard;
use crate::install;

fn exe_dir() -> Option<PathBuf> {
    if let Some(dir) = install::appimage().and_then(Path::parent) {
        return Some(dir.to_path_buf());
    }

    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
}

pub fn portable_marker() -> Option<PathBuf> {
    exe_dir().map(|dir| dir.join("portable"))
}

pub(super) const PORTABLE_DATA: &str = "rox-data";

pub fn portable_data_dir() -> Option<PathBuf> {
    exe_dir().map(|dir| dir.join(PORTABLE_DATA))
}

/// On Windows a link arrives as `"%1"`, so a crafted one can carry arguments after it.
pub fn flag_args() -> Vec<String> {
    flags_before_link(std::env::args().skip(1))
}

pub(super) fn flags_before_link(args: impl IntoIterator<Item = String>) -> Vec<String> {
    args.into_iter()
        .take_while(|arg| {
            !arg.get(..6)
                .is_some_and(|head| head.eq_ignore_ascii_case("rox://"))
        })
        .collect()
}

pub fn launch_flag(flag: &str) -> bool {
    flag_args().iter().any(|arg| arg == flag)
}

static DATA_DIR: OnceLock<(PathBuf, bool)> = OnceLock::new();

fn resolve_data_dir() -> (PathBuf, bool) {
    if cfg!(debug_assertions) && launch_flag("--fresh") {
        let dir = std::env::temp_dir().join("rox-fresh");
        let _ = std::fs::remove_dir_all(&dir);
        return (dir, false);
    }

    let portable =
        launch_flag("--portable") || portable_marker().is_some_and(|marker| marker.exists());
    choose_data_dir(portable, exe_dir().as_deref())
}

pub(super) fn choose_data_dir(portable: bool, exe_dir: Option<&Path>) -> (PathBuf, bool) {
    if portable {
        match exe_dir {
            Some(dir) if dir_writable(dir) => return (dir.join(PORTABLE_DATA), true),
            Some(dir) => log::warn!(
                "portable mode requested, but {} takes no writes; using the OS data dir",
                dir.display()
            ),
            None => log::warn!(
                "portable mode requested, but the executable's folder is unknown; using the OS data dir"
            ),
        }
    }

    let dir = dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("rox");
    (dir, false)
}

pub fn use_data_dir(dir: PathBuf) -> bool {
    DATA_DIR.set((dir, false)).is_ok()
}

static DATA_DIR_MADE: AtomicBool = AtomicBool::new(false);

/// Made until it's there once. A writer makes its own parent, so a folder removed mid-session
/// comes back with the next save rather than with the next path lookup.
pub fn data_dir() -> PathBuf {
    let (dir, _) = DATA_DIR.get_or_init(resolve_data_dir);
    make_once(dir, &DATA_DIR_MADE);
    dir.clone()
}

pub(super) fn make_once(dir: &Path, made: &AtomicBool) {
    if made.load(Ordering::Relaxed) {
        return;
    }

    match std::fs::create_dir_all(dir) {
        Ok(()) => made.store(true, Ordering::Relaxed),
        Err(e) => guard::data_dir_failed(dir, &e),
    }
}

/// Names the folder without making it, for a default that only points inside it. Whatever
/// writes there makes the folder itself.
pub fn data_dir_unmade() -> PathBuf {
    DATA_DIR.get_or_init(resolve_data_dir).0.clone()
}

pub fn portable() -> bool {
    DATA_DIR.get_or_init(resolve_data_dir).1
}

pub fn portable_available() -> bool {
    exe_dir().is_some_and(|dir| dir_writable(&dir))
}

pub(super) fn dir_writable(dir: &Path) -> bool {
    let probe = dir.join(".rox-write-probe");

    match std::fs::write(&probe, b"") {
        Ok(()) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

static FIRST_RUN: AtomicBool = AtomicBool::new(false);

pub fn note_first_run() {
    FIRST_RUN.store(!settings_path().exists(), Ordering::Relaxed);
}

pub fn first_run() -> bool {
    FIRST_RUN.load(Ordering::Relaxed)
}

pub fn settings_path() -> PathBuf {
    data_dir().join("settings.json")
}

pub fn look_path() -> PathBuf {
    data_dir().join("workspace.json")
}

pub fn windows_path() -> PathBuf {
    data_dir().join("windows.json")
}

pub fn session_path() -> PathBuf {
    data_dir().join("session.json")
}

/// Its own file, so the settings file people hand around holds no credentials.
pub fn accounts_path() -> PathBuf {
    data_dir().join("accounts.json")
}

pub fn presets_path() -> PathBuf {
    data_dir().join("presets.json")
}

pub fn workspaces_dir() -> PathBuf {
    data_dir().join("workspaces")
}

pub fn shaders_dir() -> PathBuf {
    data_dir().join("shaders")
}

pub fn milkdrop_dir() -> PathBuf {
    data_dir().join("milkdrop")
}

pub fn package_dir(kind: Kind) -> PathBuf {
    data_dir_unmade().join(kind.folder())
}

/// Outside the plugin's folder: a write inside it would change the folder hash.
pub fn plugin_data_dir(id: &str) -> PathBuf {
    data_dir().join("plugin-data").join(id)
}

pub fn renderer_cache_dir(id: &str) -> PathBuf {
    data_dir_unmade().join("renderer-cache").join(id)
}

pub fn plugin_home_dir(id: &str) -> PathBuf {
    data_dir_unmade().join("plugin-home").join(id)
}

pub fn plugin_cache_dir() -> PathBuf {
    data_dir_unmade().join("plugin-cache")
}

pub fn addons_dir() -> PathBuf {
    data_dir().join("addons")
}

pub fn shader_eject_path(workspace: &str, shader: &str) -> PathBuf {
    shader_eject_path_in(&shaders_dir(), workspace, shader)
}

pub fn shader_eject_path_in(root: &Path, workspace: &str, shader: &str) -> PathBuf {
    root.join(safe_file_stem(workspace, "_local"))
        .join(format!("{}.wgsl", safe_file_stem(shader, "shader")))
}

pub fn safe_file_stem(name: &str, fallback: &str) -> String {
    let folded: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let stem = folded.trim().trim_matches('.').trim();
    if stem.is_empty() {
        fallback.to_string()
    } else {
        stem.to_string()
    }
}
