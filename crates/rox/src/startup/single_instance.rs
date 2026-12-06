use std::path::{Path, PathBuf};

use gpui::App;
use rox_library::open_files::{Document, LaunchArgs, LaunchMode};
use serde::{Deserialize, Serialize};

/// The files are made absolute: the running instance has its own working directory.
#[derive(Serialize, Deserialize)]
struct Launch {
    enqueue: bool,
    files: Vec<PathBuf>,

    #[serde(default)]
    documents: Vec<String>,
}

impl Launch {
    fn new(args: &LaunchArgs) -> Launch {
        let documents = args
            .documents
            .iter()
            .filter_map(|document| match document {
                Document::Link(link) => Some(link.clone()),
                Document::Workspace(path) | Document::Package(path) | Document::Object(path) => {
                    absolute(path).to_str().map(str::to_owned)
                }
            })
            .collect();

        Launch {
            enqueue: args.mode == LaunchMode::Enqueue,
            files: args.files.iter().map(|p| absolute(p)).collect(),
            documents,
        }
    }
}

/// Windows only joins: canonicalize there hands back the `\\?\` form the library doesn't hold.
#[cfg(unix)]
fn absolute(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

#[cfg(windows)]
fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

pub struct Server {
    #[cfg(unix)]
    listener: Option<std::os::unix::net::UnixListener>,

    #[cfg(unix)]
    path: Option<PathBuf>,

    #[cfg(unix)]
    inode: Option<u64>,
    #[cfg(windows)]
    listener: Option<rox_ipc::instance::Listener>,

    #[cfg(any(unix, windows))]
    unguarded: Option<String>,
}

#[cfg(unix)]
pub fn claim(args: &LaunchArgs) -> Option<Server> {
    let unguarded = |reason: Option<String>| {
        Some(Server {
            listener: None,
            path: None,
            inode: None,
            unguarded: reason,
        })
    };
    if rox_core::settings::launch_flag("--new-instance") {
        return unguarded(None);
    }

    // A running rox may have fallen back past the runtime folder, so every place gets asked.
    let paths = socket_paths();
    let payload = serde_json::to_vec(&Launch::new(args)).unwrap_or_default();
    for path in &paths {
        match hand_off(path, &payload, ANSWER_WAIT) {
            HandOff::Taken => return None,
            HandOff::Nobody => {}

            // Starting beside it would put two rox on one data folder, the thing the guard is for.
            HandOff::Silent(pid) => crate::startup::no_window::give_up(|| not_answering(pid)),
        }
    }

    let mut failed = Vec::new();
    for path in &paths {
        match bind(path) {
            Ok(server) => return Some(server),
            Err(err) => failed.push(format!("{}: {err}", path.display())),
        }
    }

    unguarded(Some(failed.join("; ")))
}

/// How long a launch waits for the running rox to take its files. A rox still starting answers
/// once its first window is up, which takes under a second.
#[cfg(unix)]
const ANSWER_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

/// The running rox's answer once it has taken a launch.
#[cfg(unix)]
const TAKEN: &[u8] = b"ok\n";

#[cfg(unix)]
#[derive(Debug, PartialEq)]
enum HandOff {
    Taken,

    /// No rox there, or a socket left by one that's gone.
    Nobody,

    /// A rox holds the socket but didn't answer in time, the peer's process id with it when known.
    Silent(Option<u32>),
}

#[cfg(unix)]
fn hand_off(path: &Path, payload: &[u8], wait: std::time::Duration) -> HandOff {
    use std::io::{ErrorKind, Read as _, Write as _};

    let Ok(mut stream) = std::os::unix::net::UnixStream::connect(path) else {
        return HandOff::Nobody;
    };

    // Closing our half tells the running rox the payload is whole.
    let sent =
        stream.write_all(payload).is_ok() && stream.shutdown(std::net::Shutdown::Write).is_ok();
    if !sent {
        return HandOff::Nobody;
    }

    // A connect and a write both land in the socket's backlog even when the rox behind it is
    // stopped, so only a reply says it's alive. A build from before the reply reads the payload
    // and closes without one, which arrives as an empty read and counts as taken.
    let _ = stream.set_read_timeout(Some(wait));
    let mut answer = [0; TAKEN.len()];
    match stream.read(&mut answer) {
        Ok(_) => HandOff::Taken,
        Err(err) if matches!(err.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
            HandOff::Silent(peer_pid(&stream))
        }
        Err(_) => HandOff::Nobody,
    }
}

#[cfg(target_os = "linux")]
fn peer_pid(stream: &std::os::unix::net::UnixStream) -> Option<u32> {
    use std::os::fd::AsRawFd as _;

    let mut cred = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: the fd is open for the stream's lifetime, and cred and len are sized for
    // SO_PEERCRED.
    let read = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&raw mut cred).cast(),
            &mut len,
        )
    };

    (read == 0 && cred.pid > 0).then_some(cred.pid as u32)
}

#[cfg(all(unix, not(target_os = "linux")))]
fn peer_pid(_stream: &std::os::unix::net::UnixStream) -> Option<u32> {
    None
}

#[cfg(unix)]
fn not_answering(pid: Option<u32>) -> String {
    let line = rox_i18n::t!("launch-not-answering");

    // As text, so the id isn't grouped like a count.
    match pid {
        Some(pid) => format!(
            "{line} {}",
            rox_i18n::t!("launch-not-answering-pid", pid = pid.to_string())
        ),
        None => line.to_string(),
    }
}

/// Binds under our own name and renames into place, so two cold launches can't unlink each other.
#[cfg(unix)]
fn bind(path: &Path) -> std::io::Result<Server> {
    use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};

    rox_ipc::ensure_socket_dir(path);
    let staging = path.with_extension(format!("{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&staging);
    let listener = std::os::unix::net::UnixListener::bind(&staging)?;

    // The data dir isn't guaranteed private, and this socket sends the paths of files to play.
    let _ = std::fs::set_permissions(&staging, std::fs::Permissions::from_mode(0o600));
    if let Err(err) = std::fs::rename(&staging, path) {
        let _ = std::fs::remove_file(&staging);
        return Err(err);
    }

    Ok(Server {
        listener: Some(listener),
        path: Some(path.to_path_buf()),
        inode: std::fs::metadata(path).ok().map(|meta| meta.ino()),
        unguarded: None,
    })
}

#[cfg(windows)]
pub fn claim(args: &LaunchArgs) -> Option<Server> {
    use rox_ipc::instance::Claim;

    let unguarded = |reason: Option<String>| {
        Some(Server {
            listener: None,
            unguarded: reason,
        })
    };
    if rox_core::settings::launch_flag("--new-instance") {
        return unguarded(None);
    }

    let payload = serde_json::to_vec(&Launch::new(args)).unwrap_or_default();
    match rox_ipc::instance::claim(&rox_core::settings::data_dir(), &payload) {
        Claim::Owner(listener) => Some(Server {
            listener: Some(listener),
            unguarded: None,
        }),
        Claim::HandedOff => None,
        Claim::Unguarded(reason) => unguarded(Some(reason)),
    }
}

#[cfg(not(any(unix, windows)))]
pub fn claim(_args: &LaunchArgs) -> Option<Server> {
    Some(Server {})
}

#[cfg(unix)]
pub fn serve(server: Server, cx: &mut App) {
    use std::io::{Read as _, Write as _};
    use std::os::unix::fs::MetadataExt as _;

    if let Some(reason) = server.unguarded {
        log::warn!("single instance: running without the guard: {reason}");
    }
    let (Some(listener), Some(path)) = (server.listener, server.path) else {
        return;
    };
    let inode = server.inode;
    let (tx, launches) = async_channel::unbounded();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };

            let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(2)));
            let mut payload = Vec::new();
            if stream.read_to_end(&mut payload).is_err() {
                continue;
            }
            match serde_json::from_slice::<Launch>(&payload) {
                Ok(launch) => {
                    if tx.send_blocking((launch, stream)).is_err() {
                        break;
                    }
                }
                Err(err) => log::warn!("single instance: unreadable handoff: {err}"),
            }
        }
    });
    cx.spawn(async move |cx| {
        while let Ok((launch, mut stream)) = launches.recv().await {
            if cx.update(|cx| adopt(launch, cx)).is_err() {
                break;
            }

            // Answered once the launch is adopted, so a rox whose window thread is stuck stays
            // silent and the waiting launch says so.
            let _ = stream.write_all(TAKEN);
        }
    })
    .detach();
    cx.on_app_quit(move |_| {
        let path = path.clone();
        async move {
            // Only if it's still ours: taking a racing launch's would leave a rox nobody can reach.
            let live = std::fs::metadata(&path).ok().map(|meta| meta.ino());
            if inode.is_some() && live == inode {
                let _ = std::fs::remove_file(path);
            }
        }
    })
    .detach();
}

#[cfg(windows)]
pub fn serve(server: Server, cx: &mut App) {
    if let Some(reason) = server.unguarded {
        log::warn!("single instance: running without the guard: {reason}");
    }
    let Some(listener) = server.listener else {
        return;
    };

    let handoffs = listener.spawn();
    cx.spawn(async move |cx| {
        while let Ok(payload) = handoffs.recv().await {
            let launch = match serde_json::from_slice::<Launch>(&payload) {
                Ok(launch) => launch,
                Err(err) => {
                    log::warn!("single instance: unreadable handoff: {err}");
                    continue;
                }
            };
            if cx.update(|cx| adopt(launch, cx)).is_err() {
                break;
            }
        }
    })
    .detach();
}

#[cfg(not(any(unix, windows)))]
pub fn serve(_server: Server, _cx: &mut App) {}

/// Filtered again here: what arrives is only as trustworthy as the socket.
#[cfg(any(unix, windows))]
fn adopt(launch: Launch, cx: &mut App) {
    let mode = if launch.enqueue {
        LaunchMode::Enqueue
    } else {
        LaunchMode::Play
    };
    let (documents, _) = rox_library::open_files::split_documents(launch.documents);
    let paths = rox_library::open_files::resolve_audio_paths(launch.files);

    receive(mode, paths, documents, cx);
}

#[cfg(any(unix, windows))]
pub(crate) fn receive(
    mode: LaunchMode,
    paths: Vec<PathBuf>,
    documents: Vec<Document>,
    cx: &mut App,
) {
    raise(cx);
    crate::documents::open(documents, cx);
    if let Some((_, state)) = rox_panel_api::windows::front_workspace(cx) {
        crate::workspace::play_launch_paths(&state, mode, paths, cx);
    }
}

#[cfg(any(unix, windows))]
fn raise(cx: &mut App) {
    match rox_panel_api::windows::front_workspace(cx) {
        Some((window, _)) => {
            window
                .update(cx, |_, window, _| window.activate_window())
                .ok();
        }
        None => crate::integrations::tray::reopen(cx),
    }
}

#[cfg(unix)]
fn socket_paths() -> Vec<PathBuf> {
    use std::hash::{Hash as _, Hasher as _};

    let data_dir = rox_core::settings::data_dir();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    data_dir.hash(&mut hasher);

    rox_ipc::sockets_in(&data_dir, &format!("rox-{:016x}.sock", hasher.finish()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_launch_without_documents_still_reads() {
        let payload = br#"{"enqueue": true, "files": ["/m/one.flac"]}"#;

        let launch: Launch = serde_json::from_slice(payload).unwrap();

        assert!(launch.enqueue);
        assert_eq!(launch.files, [PathBuf::from("/m/one.flac")]);
        assert!(launch.documents.is_empty());
    }

    #[test]
    fn a_link_crosses_as_written() {
        let args = LaunchArgs {
            mode: LaunchMode::Play,
            files: Vec::new(),
            documents: vec![Document::Link("rox://install/x".into())],
        };

        assert_eq!(Launch::new(&args).documents, ["rox://install/x"]);
    }

    #[cfg(unix)]
    mod hand_off {
        use super::super::*;
        use std::io::{Read as _, Write as _};
        use std::os::unix::net::UnixListener;
        use std::time::Duration;

        const SHORT: Duration = Duration::from_millis(300);

        fn scratch(name: &str) -> PathBuf {
            let path =
                std::env::temp_dir().join(format!("rox-si-{name}-{}.sock", std::process::id()));
            let _ = std::fs::remove_file(&path);
            path
        }

        /// A running rox that reads the whole launch, then answers or (an older build) doesn't.
        fn running(path: &Path, answer: bool) -> std::thread::JoinHandle<Vec<u8>> {
            let listener = UnixListener::bind(path).unwrap();

            std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let mut payload = Vec::new();
                stream.read_to_end(&mut payload).unwrap();
                if answer {
                    stream.write_all(TAKEN).unwrap();
                }
                payload
            })
        }

        #[test]
        fn an_answer_means_the_launch_was_taken() {
            let path = scratch("answer");
            let rox = running(&path, true);

            assert_eq!(hand_off(&path, b"{}", SHORT), HandOff::Taken);
            assert_eq!(rox.join().unwrap(), b"{}");
            let _ = std::fs::remove_file(&path);
        }

        #[test]
        fn an_older_rox_closing_without_an_answer_still_took_it() {
            let path = scratch("older");
            let rox = running(&path, false);

            assert_eq!(hand_off(&path, b"{}", SHORT), HandOff::Taken);
            rox.join().unwrap();
            let _ = std::fs::remove_file(&path);
        }

        #[test]
        fn a_rox_that_never_reads_is_silent() {
            let path = scratch("stopped");
            // Bound and listening but never accepting, the way a stopped process looks.
            let _listener = UnixListener::bind(&path).unwrap();

            let answer = hand_off(&path, b"{}", SHORT);

            assert!(matches!(answer, HandOff::Silent(_)), "{answer:?}");
            let _ = std::fs::remove_file(&path);
        }

        #[test]
        fn a_socket_nobody_holds_is_nobody() {
            let path = scratch("stale");
            drop(UnixListener::bind(&path).unwrap());

            assert_eq!(hand_off(&path, b"{}", SHORT), HandOff::Nobody);
            let _ = std::fs::remove_file(&path);
        }

        #[cfg(target_os = "linux")]
        #[test]
        fn the_silent_peer_names_its_process() {
            let path = scratch("pid");
            let _listener = UnixListener::bind(&path).unwrap();

            let answer = hand_off(&path, b"{}", SHORT);

            assert_eq!(answer, HandOff::Silent(Some(std::process::id())));
            let _ = std::fs::remove_file(&path);
        }

        #[test]
        fn a_place_that_cant_hold_a_socket_wont_bind() {
            let blocker = scratch("blocker");
            std::fs::write(&blocker, b"").unwrap();

            assert!(bind(&blocker.join("rox.sock")).is_err());
            let _ = std::fs::remove_file(&blocker);
        }
    }
}
