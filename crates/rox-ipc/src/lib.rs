mod events;
mod protocol;
mod server;

pub mod client;
#[cfg(windows)]
pub mod instance;

pub use events::Events;
pub use protocol::{PROTOCOL_VERSION, RpcError};
pub use server::{Cleanup, Request, Responder, Server};

use std::path::{Path, PathBuf};

/// Where the control socket goes when the runtime folder can be used.
pub fn socket_path(data_dir: &Path) -> PathBuf {
    socket_paths(data_dir).swap_remove(0)
}

/// Every place the control socket may be, in the order a server binds and a client looks.
pub fn socket_paths(data_dir: &Path) -> Vec<PathBuf> {
    let hash = data_dir_hash(data_dir);
    if cfg!(windows) {
        return vec![PathBuf::from(format!(r"\\.\pipe\rox-ipc-{hash:016x}"))];
    }
    sockets_in(data_dir, &format!("rox-ipc-{hash:016x}.sock"))
}

/// Never a shared temp dir, where another user could squat the name.
pub fn socket_in(data_dir: &Path, name: &str) -> PathBuf {
    sockets_in(data_dir, name).swap_remove(0)
}

/// The runtime folder first, then beside the data dir. A runtime folder that can't be written
/// still leaves a second place a launch, `rox ctl` and the MCP server all try.
pub fn sockets_in(data_dir: &Path, name: &str) -> Vec<PathBuf> {
    socket_candidates(dirs::runtime_dir(), data_dir, dirs::cache_dir(), name)
}

fn socket_candidates(
    runtime: Option<PathBuf>,
    data_dir: &Path,
    cache: Option<PathBuf>,
    name: &str,
) -> Vec<PathBuf> {
    let first = choose_socket_dir(runtime, data_dir, cache.clone(), name);
    let fallback = choose_socket_dir(None, data_dir, cache, name);

    if fallback == first {
        vec![first]
    } else {
        vec![first, fallback]
    }
}

fn choose_socket_dir(
    runtime: Option<PathBuf>,
    data_dir: &Path,
    cache: Option<PathBuf>,
    name: &str,
) -> PathBuf {
    if let Some(dir) = runtime {
        return dir.join(name);
    }

    let beside = data_dir.join(name);
    if fits(&beside) {
        return beside;
    }

    cache
        .map(|dir| dir.join("rox").join(name))
        .filter(|path| fits(path))
        .unwrap_or(beside)
}

/// `sun_path` is 108 bytes on Linux and 104 on macOS and the BSDs, NUL included.
const SUN_PATH: usize = if cfg!(target_os = "linux") { 108 } else { 104 };

/// Both binds stage under `<name>.<pid>.sock` first: the dot, a pid of up to seven digits, and the
/// NUL.
const STAGING_HEADROOM: usize = 9;

fn fits(path: &Path) -> bool {
    path.as_os_str().len() + STAGING_HEADROOM <= SUN_PATH
}

/// User-only, since the cache dir fallback may not exist yet.
#[cfg(unix)]
pub fn ensure_socket_dir(path: &Path) {
    use std::os::unix::fs::DirBuilderExt as _;

    if let Some(dir) = path.parent() {
        let _ = std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir);
    }
}

/// Binds under `<name>.<pid>.sock` and renames into place, so two racing binds can't delete each
/// other's socket. User-only: the socket drives playback and sends the paths of files to play, and
/// the data dir standing in for a runtime folder isn't private. Hands back the bound inode, so a
/// quitting rox removes the socket only while it's still its own.
#[cfg(unix)]
pub fn bind_staged(
    path: &Path,
) -> std::io::Result<(std::os::unix::net::UnixListener, Option<u64>)> {
    use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};

    ensure_socket_dir(path);
    let staging = path.with_extension(format!("{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&staging);
    let listener = std::os::unix::net::UnixListener::bind(&staging)?;

    let _ = std::fs::set_permissions(&staging, std::fs::Permissions::from_mode(0o600));
    if let Err(err) = std::fs::rename(&staging, path) {
        let _ = std::fs::remove_file(&staging);
        return Err(err);
    }

    Ok((
        listener,
        std::fs::metadata(path).ok().map(|meta| meta.ino()),
    ))
}

fn data_dir_hash(data_dir: &Path) -> u64 {
    use std::hash::{Hash as _, Hasher as _};

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    data_dir.hash(&mut hasher);
    hasher.finish()
}

#[cfg(windows)]
pub(crate) fn pipe_name(path: &Path) -> std::io::Result<interprocess::local_socket::Name<'static>> {
    use interprocess::local_socket::{GenericNamespaced, ToNsName as _};

    let text = path.to_string_lossy();
    let bare = text.strip_prefix(r"\\.\pipe\").unwrap_or(&text).to_owned();
    bare.to_ns_name::<GenericNamespaced>()
}

/// Windows answers a second create of a first-instance pipe name with `ERROR_ACCESS_DENIED`.
#[cfg(windows)]
pub(crate) fn pipe_taken(err: &std::io::Error) -> bool {
    const ERROR_ACCESS_DENIED: i32 = 5;
    const ERROR_PIPE_BUSY: i32 = 231;

    err.kind() == std::io::ErrorKind::AddrInUse
        || matches!(
            err.raw_os_error(),
            Some(ERROR_ACCESS_DENIED | ERROR_PIPE_BUSY)
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAME: &str = "rox-ipc-0123456789abcdef.sock";

    #[test]
    fn the_runtime_dir_wins_whatever_the_data_dir() {
        let path = choose_socket_dir(
            Some("/run/user/1000".into()),
            Path::new("/home/me/.local/share/rox"),
            Some("/home/me/.cache".into()),
            NAME,
        );
        assert_eq!(path, Path::new("/run/user/1000").join(NAME));
    }

    #[test]
    fn a_short_data_dir_keeps_its_socket() {
        let data_dir = Path::new("/Users/me/Library/Application Support/rox");
        let path = choose_socket_dir(
            None,
            data_dir,
            Some("/Users/me/Library/Caches".into()),
            NAME,
        );
        assert_eq!(path, data_dir.join(NAME));
    }

    #[test]
    fn a_data_dir_too_deep_to_bind_moves_to_the_cache_dir() {
        let deep = format!("/private/tmp/{}/rox-data", "x".repeat(80));
        let path = choose_socket_dir(
            None,
            Path::new(&deep),
            Some("/Users/me/Library/Caches".into()),
            NAME,
        );

        assert_eq!(path, Path::new("/Users/me/Library/Caches/rox").join(NAME));
        assert!(fits(&path));
    }

    #[test]
    fn behind_the_runtime_folder_the_data_dir_waits() {
        let data_dir = Path::new("/home/me/.local/share/rox");
        let paths = socket_candidates(
            Some("/run/user/1000".into()),
            data_dir,
            Some("/home/me/.cache".into()),
            NAME,
        );

        assert_eq!(
            paths,
            [Path::new("/run/user/1000").join(NAME), data_dir.join(NAME)]
        );
    }

    #[test]
    fn without_a_runtime_folder_there_is_one_place() {
        let data_dir = Path::new("/home/me/.local/share/rox");
        let paths = socket_candidates(None, data_dir, None, NAME);

        assert_eq!(paths, [data_dir.join(NAME)]);
    }

    #[test]
    fn with_nowhere_shorter_the_data_dir_stays() {
        let deep = PathBuf::from(format!("/private/tmp/{}/rox-data", "x".repeat(80)));
        assert_eq!(choose_socket_dir(None, &deep, None, NAME), deep.join(NAME));
    }
}
