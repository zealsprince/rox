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
        match hand_off_settled(path, &payload, ANSWER_WAIT, RETRY_PAUSE) {
            HandOff::Taken => return None,
            HandOff::Nobody => {}

            // Starting beside it would put two rox on one data folder, the thing the guard is for.
            HandOff::Silent(pid) => crate::startup::no_window::give_up(|| not_answering(pid)),
            HandOff::Older => crate::startup::refusal::show(
                crate::startup::refusal::Refusal::OlderRunning,
                rox_core::settings::data_dir_unmade(),
            ),
            HandOff::Closed => unreachable!("a settled hand-off never ends closed"),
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

/// How long a launch waits after the socket closed without an answer before it asks again. A rox 2
/// that's quitting has removed its socket by then.
#[cfg(unix)]
const RETRY_PAUSE: std::time::Duration = std::time::Duration::from_millis(300);

/// The running rox's answer once it has taken a launch.
#[cfg(unix)]
const TAKEN: &[u8] = b"ok\n";

/// The answer of a rox 2 that's quitting: it hasn't taken the launch.
#[cfg(unix)]
const LEAVING: &[u8] = b"bye\n";

/// What the retry sends. 1.x adopts whatever it reads, so the files go across once, and a launch
/// with nothing in it only raises its window.
#[cfg(unix)]
const PROBE: &[u8] = br#"{"enqueue":true,"files":[]}"#;

#[cfg(unix)]
#[derive(Debug, PartialEq)]
enum HandOff {
    Taken,

    /// No rox there, or a socket left by one that's gone.
    Nobody,

    /// A rox holds the socket but didn't answer in time, the peer's process id with it when known.
    Silent(Option<u32>),

    /// The socket closed without an answer, or said it's quitting.
    Closed,

    /// Closed on the retry too: a rox from before the answer, most likely 1.x.
    Older,
}

/// One retry after a closed socket, so a rox 2 caught quitting isn't taken for an older one.
#[cfg(unix)]
fn hand_off_settled(
    path: &Path,
    payload: &[u8],
    wait: std::time::Duration,
    pause: std::time::Duration,
) -> HandOff {
    let first = hand_off(path, payload, wait);
    if first != HandOff::Closed {
        return first;
    }

    std::thread::sleep(pause);
    match hand_off(path, PROBE, wait) {
        HandOff::Closed => HandOff::Older,

        // A rox 2 came up in the pause and took the probe, so it still needs the launch.
        HandOff::Taken => match hand_off(path, payload, wait) {
            HandOff::Closed => HandOff::Older,
            answer => answer,
        },
        answer => answer,
    }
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
    // stopped, so only a reply says it's alive. An older rox reads the payload and closes without
    // one, and so does a rox 2 that's going away.
    let _ = stream.set_read_timeout(Some(wait));
    let mut answer = Vec::new();
    let read = (&stream)
        .take(LEAVING.len() as u64)
        .read_to_end(&mut answer);
    match read {
        Err(err) if answer.is_empty() => match err.kind() {
            ErrorKind::WouldBlock | ErrorKind::TimedOut => HandOff::Silent(peer_pid(&stream)),
            _ => HandOff::Nobody,
        },
        _ if answer.is_empty() || answer.starts_with(LEAVING) => HandOff::Closed,
        _ => HandOff::Taken,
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

#[cfg(unix)]
fn bind(path: &Path) -> std::io::Result<Server> {
    let (listener, inode) = rox_ipc::bind_staged(path)?;

    Ok(Server {
        listener: Some(listener),
        path: Some(path.to_path_buf()),
        inode,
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

#[cfg(any(unix, windows))]
pub fn serve(server: Server, cx: &mut App) {
    serve_with(server, adopt, cx);
}

/// While the consent window is up: a second launch raises it and is answered as taken, so it
/// neither waits out a silence nor reaches the folder. Its files are dropped.
#[cfg(any(unix, windows))]
pub fn serve_asking(server: Server, raise: fn(&mut App), cx: &mut App) {
    serve_with(server, move |_, cx| raise(cx), cx);
}

#[cfg(unix)]
fn serve_with(server: Server, take: impl Fn(Launch, &mut App) + 'static, cx: &mut App) {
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
                    if let Err(refused) = tx.send_blocking((launch, stream)) {
                        let (_, mut stream) = refused.into_inner();
                        let _ = stream.write_all(LEAVING);
                        break;
                    }
                }
                Err(err) => log::warn!("single instance: unreadable handoff: {err}"),
            }
        }
    });
    cx.spawn(async move |cx| {
        while let Ok((launch, mut stream)) = launches.recv().await {
            if cx.update(|cx| take(launch, cx)).is_err() {
                let _ = stream.write_all(LEAVING);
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
fn serve_with(server: Server, take: impl Fn(Launch, &mut App) + 'static, cx: &mut App) {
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
            if cx.update(|cx| take(launch, cx)).is_err() {
                break;
            }
        }
    })
    .detach();
}

#[cfg(not(any(unix, windows)))]
pub fn serve(_server: Server, _cx: &mut App) {}

#[cfg(not(any(unix, windows)))]
pub fn serve_asking(_server: Server, _raise: fn(&mut App), _cx: &mut App) {}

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
pub(crate) fn raise(cx: &mut App) {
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
        fn closing_without_an_answer_is_closed() {
            let path = scratch("older");
            let rox = running(&path, false);

            assert_eq!(hand_off(&path, b"{}", SHORT), HandOff::Closed);
            rox.join().unwrap();
            let _ = std::fs::remove_file(&path);
        }

        const PAUSE: Duration = Duration::from_millis(100);

        /// A peer that takes one connection per answer, reads the launch and replies with the
        /// answer (nothing for `None`), then lets go of the socket.
        fn peer(
            path: &Path,
            answers: Vec<Option<&'static [u8]>>,
        ) -> std::thread::JoinHandle<Vec<Vec<u8>>> {
            let listener = UnixListener::bind(path).unwrap();

            std::thread::spawn(move || {
                let mut launches = Vec::new();
                for answer in answers {
                    let (mut stream, _) = listener.accept().unwrap();
                    let mut payload = Vec::new();
                    stream.read_to_end(&mut payload).unwrap();
                    if let Some(answer) = answer {
                        stream.write_all(answer).unwrap();
                    }
                    launches.push(payload);
                }
                launches
            })
        }

        #[test]
        fn no_answer_then_gone_starts_normally() {
            let path = scratch("quitting");
            let rox = peer(&path, vec![None]);

            assert_eq!(
                hand_off_settled(&path, b"{}", SHORT, PAUSE),
                HandOff::Nobody
            );
            assert_eq!(rox.join().unwrap(), [b"{}".to_vec()]);
            let _ = std::fs::remove_file(&path);
        }

        #[test]
        fn no_answer_twice_is_an_older_rox() {
            let path = scratch("v1");
            let rox = peer(&path, vec![None, None]);
            let started = std::time::Instant::now();

            assert_eq!(hand_off_settled(&path, b"{}", SHORT, PAUSE), HandOff::Older);

            // The retry is the only wait: the older rox closes as soon as it has read.
            let took = started.elapsed();
            assert!(took >= PAUSE && took < PAUSE + SHORT, "{took:?}");
            assert_eq!(
                rox.join().unwrap(),
                [b"{}".to_vec(), PROBE.to_vec()],
                "the files go across once"
            );
            let _ = std::fs::remove_file(&path);
        }

        #[test]
        fn bye_then_gone_starts_normally() {
            let path = scratch("bye");
            let rox = peer(&path, vec![Some(LEAVING)]);

            assert_eq!(
                hand_off_settled(&path, b"{}", SHORT, PAUSE),
                HandOff::Nobody
            );
            rox.join().unwrap();
            let _ = std::fs::remove_file(&path);
        }

        #[test]
        fn ok_is_taken_at_once() {
            let path = scratch("ok");
            let rox = peer(&path, vec![Some(TAKEN)]);
            let started = std::time::Instant::now();

            assert_eq!(hand_off_settled(&path, b"{}", SHORT, PAUSE), HandOff::Taken);
            assert!(started.elapsed() < PAUSE);
            assert_eq!(rox.join().unwrap().len(), 1);
            let _ = std::fs::remove_file(&path);
        }

        #[test]
        fn a_hung_peer_is_still_silent() {
            let path = scratch("hung");
            let _listener = UnixListener::bind(&path).unwrap();

            let answer = hand_off_settled(&path, b"{}", SHORT, PAUSE);

            assert!(matches!(answer, HandOff::Silent(_)), "{answer:?}");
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

            // A child another test forked while the listener was open holds it until its exec,
            // and a connect lands in its backlog for that long.
            let gone = std::time::Instant::now() + Duration::from_secs(2);
            while std::os::unix::net::UnixStream::connect(&path).is_ok()
                && std::time::Instant::now() < gone
            {
                std::thread::sleep(Duration::from_millis(5));
            }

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
