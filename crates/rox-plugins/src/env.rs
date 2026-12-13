//! rox's own environment can hold tokens and keys, so a package gets a fixed list and nothing else.

use std::ffi::{OsStr, OsString};
use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;

use crate::search;

pub const ALLOWED: &[&str] = &[
    // Without HOME, programs that keep a cache or config under it fail.
    "HOME",
    "USER",
    "LOGNAME",
    "LANG",
    "LANGUAGE",
    // A Nix-built program reads locales from /run/current-system, which only NixOS has.
    "LOCALE_ARCHIVE",
    "TZ",
    // On macOS TMPDIR is the user's private folder; without it temp files land in the shared /tmp.
    "TMPDIR",
    "TEMP",
    "TMP",
    // XDG_RUNTIME_DIR holds the Wayland and session bus sockets.
    "XDG_RUNTIME_DIR",
    "XDG_DATA_HOME",
    "XDG_CONFIG_HOME",
    "XDG_CACHE_HOME",
    "XDG_DATA_DIRS",
    "XDG_CONFIG_DIRS",
    "WAYLAND_DISPLAY",
    "DISPLAY",
    "XAUTHORITY",
    "XDG_SESSION_TYPE",
    "XDG_CURRENT_DESKTOP",
    "DBUS_SESSION_BUS_ADDRESS",
    // A GPU renderer opens libvulkan.so.1 by name, which no default library path holds on NixOS.
    "LD_LIBRARY_PATH",
    // Without them a texture rox made on one GPU can't be imported on another.
    "VK_ICD_FILENAMES",
    "VK_DRIVER_FILES",
    "VK_ADD_DRIVER_FILES",
    "VK_LAYER_PATH",
    "VK_ADD_LAYER_PATH",
    "__EGL_VENDOR_LIBRARY_FILENAMES",
    "__EGL_VENDOR_LIBRARY_DIRS",
    "LIBGL_DRIVERS_PATH",
    "DRI_PRIME",
    "MESA_VK_DEVICE_SELECT",
    "__NV_PRIME_RENDER_OFFLOAD",
    "__VK_LAYER_NV_optimus",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "NO_PROXY",
    "ALL_PROXY",
    "http_proxy",
    "https_proxy",
    "no_proxy",
    "all_proxy",
    // A Nix-built program off NixOS reads NIX_SSL_CERT_FILE, and without it every TLS connection
    // fails.
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
    "NIX_SSL_CERT_FILE",
    // Without SystemRoot a process can't load Winsock or the crypto provider.
    "SystemRoot",
    "SystemDrive",
    "windir",
    "ComSpec",
    "PATHEXT",
    "USERPROFILE",
    "USERNAME",
    "HOMEDRIVE",
    "HOMEPATH",
    "APPDATA",
    "LOCALAPPDATA",
    "ProgramData",
    "ProgramFiles",
    "ProgramFiles(x86)",
    "ProgramW6432",
    "CommonProgramFiles",
    "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE",
    "OS",
    // CoreFoundation reads the user's text encoding for every string it converts.
    "__CF_USER_TEXT_ENCODING",
];

pub const ESCAPE: &str = "ROX_PLUGIN_ENV";

pub fn escape() -> &'static [String] {
    static NAMES: OnceLock<Vec<String>> = OnceLock::new();

    NAMES.get_or_init(|| {
        std::env::var(ESCAPE)
            .map(|list| parse_escape(&list))
            .unwrap_or_default()
    })
}

pub fn announce() {
    let names = escape();
    if !names.is_empty() {
        log::info!("{ESCAPE} is set: packages also get {}", names.join(", "));
    }
}

fn parse_escape(list: &str) -> Vec<String> {
    list.split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .collect()
}

pub fn prepare(command: &mut Command, dir: Option<&Path>) {
    prepare_from(command, dir, std::env::vars_os(), escape());
}

pub(crate) fn prepare_from(
    command: &mut Command,
    dir: Option<&Path>,
    parent: impl IntoIterator<Item = (OsString, OsString)>,
    escape: &[String],
) {
    // env_clear drops what was set on the command too, so it's kept aside and put back after.
    let own: Vec<(OsString, Option<OsString>)> = command
        .get_envs()
        .map(|(name, value)| (name.to_os_string(), value.map(OsStr::to_os_string)))
        .collect();

    command.env_clear();
    command.envs(parent.into_iter().filter(|(name, _)| passes(name, escape)));

    command
        .env("PATH", search::search_path(dir))
        // A Python plugin's first import would write `__pycache__` into its own folder and change
        // its hash.
        .env("PYTHONDONTWRITEBYTECODE", "1")
        // A piped stdout is block-buffered, so answers would sit unsent.
        .env("PYTHONUNBUFFERED", "1")
        // Windows reads piped text in the ANSI code page, not UTF-8.
        .env("PYTHONUTF8", "1");

    for (name, value) in own {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
}

/// Folders the dynamic linker searches without being told, where a renderer finds the loader on
/// its own.
#[cfg(any(target_os = "linux", all(test, unix)))]
const SYSTEM_LIBRARIES: &[&str] = &["/usr", "/lib", "/lib64", "/lib32", "/libx32"];

/// The library path a native renderer gets: the folder of the Vulkan loader rox itself opened,
/// ahead of what rox inherited. None leaves the inherited value as it is.
#[cfg(target_os = "linux")]
pub fn renderer_library_path() -> Option<OsString> {
    let maps = std::fs::read_to_string("/proc/self/maps").ok()?;
    let loader = vulkan_loader_dir(&maps)?;

    library_path_with(&loader, std::env::var_os("LD_LIBRARY_PATH").as_deref())
}

#[cfg(any(target_os = "linux", all(test, unix)))]
fn vulkan_loader_dir(maps: &str) -> Option<std::path::PathBuf> {
    let loader = maps.lines().find_map(|line| {
        let path = Path::new(line.get(line.find('/')?..)?);
        let name = path.file_name()?.to_str()?;

        name.starts_with("libvulkan.so").then_some(path)
    })?;

    let dir = loader.parent()?;
    if SYSTEM_LIBRARIES
        .iter()
        .any(|system| dir.starts_with(system))
    {
        return None;
    }

    Some(dir.to_path_buf())
}

#[cfg(any(target_os = "linux", all(test, unix)))]
fn library_path_with(dir: &Path, inherited: Option<&OsStr>) -> Option<OsString> {
    let mut dirs: Vec<std::path::PathBuf> = inherited
        .map(|path| std::env::split_paths(path).collect())
        .unwrap_or_default();
    if dirs.iter().any(|known| known == dir) {
        return None;
    }

    dirs.insert(0, dir.to_path_buf());
    std::env::join_paths(dirs).ok()
}

fn passes(name: &OsStr, escape: &[String]) -> bool {
    let Some(name) = name.to_str() else {
        return false;
    };

    // Windows names are case-insensitive: `Path` and `PATH` are one.
    let same = |a: &str, b: &str| match cfg!(windows) {
        true => a.eq_ignore_ascii_case(b),
        false => a == b,
    };

    name.starts_with("LC_")
        || ALLOWED.iter().any(|allowed| same(allowed, name))
        || escape.iter().any(|extra| same(extra, name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stand_in_passes_the_same_names() {
        let source = include_str!("../../../examples/renderers/standin.py");
        let start = source
            .find("\nALLOWED = [")
            .expect("standin.py lists ALLOWED");
        let list = &source[start..];
        let list = &list[..list.find(']').expect("the list ends")];

        let names: Vec<&str> = list.split('"').skip(1).step_by(2).collect();
        assert_eq!(names, ALLOWED);
    }

    #[test]
    fn the_escape_splits_on_commas_and_drops_blanks() {
        assert_eq!(
            parse_escape(" RUST_BACKTRACE, ,MY_KEY,"),
            ["RUST_BACKTRACE", "MY_KEY"]
        );
        assert!(parse_escape("").is_empty());
    }

    #[test]
    fn only_listed_names_and_locale_categories_pass() {
        let none: &[String] = &[];

        for name in ["HOME", "LANG", "LC_ALL", "LC_TIME", "XDG_RUNTIME_DIR"] {
            assert!(passes(OsStr::new(name), none), "{name}");
        }
        for name in [
            "SECRET_TOKEN",
            "AWS_SECRET_ACCESS_KEY",
            "PYTHONPATH",
            "ROX_DEBUG",
        ] {
            assert!(!passes(OsStr::new(name), none), "{name}");
        }

        assert!(passes(OsStr::new("MY_KEY"), &["MY_KEY".to_string()]));
    }

    #[test]
    fn what_the_caller_set_survives_the_clear() {
        let mut command = Command::new("true");
        command.env("ROX_RENDER_API", "1").env("HOME", "/caller");

        let parent = [
            (OsString::from("HOME"), OsString::from("/parent")),
            (OsString::from("SECRET_TOKEN"), OsString::from("s3cret")),
        ];
        prepare_from(&mut command, None, parent, &[]);

        let envs: Vec<(String, Option<String>)> = command
            .get_envs()
            .map(|(k, v)| {
                (
                    k.to_string_lossy().into_owned(),
                    v.map(|v| v.to_string_lossy().into_owned()),
                )
            })
            .collect();

        let get = |name: &str| {
            envs.iter()
                .find(|(k, _)| k == name)
                .and_then(|(_, v)| v.clone())
        };
        assert_eq!(get("ROX_RENDER_API").as_deref(), Some("1"));
        assert_eq!(get("HOME").as_deref(), Some("/caller"));
        assert_eq!(get("SECRET_TOKEN"), None);
    }

    #[cfg(unix)]
    const NIX_LOADER: &str = "/nix/store/abc-vulkan-loader-1.4.341/lib";

    #[cfg(unix)]
    fn maps_with(loader: &str) -> String {
        format!(
            "7f00-7f10 r--p 00000000 00:1f 123 /nix/store/def-glibc-2.42/lib/libc.so.6\n\
             7f10-7f20 rw-p 00000000 00:00 0 \n\
             7f20-7f30 r--p 00000000 00:00 0 [heap]\n\
             7f30-7f40 r-xp 00001000 00:1f 456 {loader}/libvulkan.so.1.4.341\n"
        )
    }

    #[cfg(unix)]
    #[test]
    fn the_loader_rox_opened_names_its_folder() {
        assert_eq!(
            vulkan_loader_dir(&maps_with(NIX_LOADER)).as_deref(),
            Some(Path::new(NIX_LOADER))
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_loader_on_the_systems_own_path_adds_nothing() {
        for dir in [
            "/usr/lib/x86_64-linux-gnu",
            "/usr/lib64",
            "/lib/x86_64-linux-gnu",
        ] {
            assert_eq!(vulkan_loader_dir(&maps_with(dir)), None, "{dir}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn no_loader_opened_adds_nothing() {
        let maps = "7f00-7f10 r--p 00000000 00:1f 123 /usr/lib/libc.so.6\n";
        assert_eq!(vulkan_loader_dir(maps), None);
    }

    #[cfg(unix)]
    #[test]
    fn the_loader_goes_ahead_of_what_rox_inherited() {
        let dir = Path::new(NIX_LOADER);

        assert_eq!(
            library_path_with(dir, None),
            Some(OsString::from(NIX_LOADER))
        );
        assert_eq!(
            library_path_with(dir, Some(OsStr::new("/opt/a:/opt/b"))),
            Some(OsString::from(format!("{NIX_LOADER}:/opt/a:/opt/b")))
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_loader_already_on_the_inherited_path_leaves_it_alone() {
        let inherited = format!("/opt/a:{NIX_LOADER}");

        assert_eq!(
            library_path_with(Path::new(NIX_LOADER), Some(OsStr::new(&inherited))),
            None
        );
    }
}
