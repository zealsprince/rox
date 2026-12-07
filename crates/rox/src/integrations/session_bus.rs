use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::Poll;
use std::time::Duration;

use gpui::{App, BackgroundExecutor, Global};
use notify_debouncer_full::notify::{self, EventKind, RecommendedWatcher, RecursiveMode};

/// Who gave up on the session bus at launch and wants one more try when it appears.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Waiter {
    Tray,
    MediaKeys,
    Notifications,
    Taskbar,
    Kwin,
    Appearance,
}

type Retry = Box<dyn FnOnce(&mut App)>;

/// How long a connect waits on the bus. A socket that takes the connection and never speaks would
/// hold it forever otherwise.
const ANSWER: Duration = Duration::from_secs(10);

// Set once a socket has taken a connection and said nothing. The file is already there, so the
// watch has nothing to see, and a retry would only wait out the same silence.
static WENT_QUIET: AtomicBool = AtomicBool::new(false);

#[derive(Default)]
struct BusWatch {
    watcher: Option<RecommendedWatcher>,
    waiting: HashMap<Waiter, Retry>,
    said_unwatchable: bool,
}

impl Global for BusWatch {}

/// Who holds something on the session bus that it must drop and redo if the bus goes away.
#[derive(Default)]
struct Loss {
    watching: bool,
    lost: HashMap<Waiter, Retry>,
    returning: bool,
    back: HashMap<Waiter, Retry>,
}

impl Global for Loss {}

enum Armed {
    Watching,
    AlreadyUp,
    Unwatchable,
}

/// Runs `retry` once, the first time the session bus socket appears. A socket that's already
/// there runs it once straight away. An address with no socket file means nothing will run.
pub(crate) fn when_bus_appears(
    waiter: Waiter,
    cx: &mut App,
    retry: impl FnOnce(&mut App) + 'static,
) {
    if WENT_QUIET.load(Ordering::Relaxed) {
        return;
    }

    let socket = session_socket();
    wait_for(socket, waiter, cx, retry);
}

/// The session bus, or an error once it has taken `ANSWER` without finishing the handshake.
pub(crate) async fn connect(executor: &BackgroundExecutor) -> zbus::Result<zbus::Connection> {
    answered(executor, zbus::Connection::session())
        .await
        .unwrap_or_else(|| Err(no_answer()))
}

/// `work`'s output, or None once `ANSWER` has passed without it.
pub(crate) async fn answered<T>(
    executor: &BackgroundExecutor,
    work: impl Future<Output = T>,
) -> Option<T> {
    let mut work = pin!(work);
    let mut timer = pin!(executor.timer(ANSWER));

    std::future::poll_fn(|cx| {
        if let Poll::Ready(out) = work.as_mut().poll(cx) {
            return Poll::Ready(Some(out));
        }

        if timer.as_mut().poll(cx).is_ready() {
            return Poll::Ready(None);
        }
        Poll::Pending
    })
    .await
}

pub(crate) fn went_quiet() -> bool {
    WENT_QUIET.load(Ordering::Relaxed)
}

/// The error for a socket that said nothing, which also stops anyone waiting on it from now on.
fn no_answer() -> zbus::Error {
    WENT_QUIET.store(true, Ordering::Relaxed);
    zbus::Error::Failure(format!(
        "the socket took the connection and said nothing for {} s",
        ANSWER.as_secs()
    ))
}

/// Runs `lost` once if the session bus goes away after this, such as a bus that crashed or was
/// restarted. One connection of its own watches for every caller.
pub(crate) fn when_bus_lost(waiter: Waiter, cx: &mut App, lost: impl FnOnce(&mut App) + 'static) {
    let loss = cx.default_global::<Loss>();
    loss.lost.insert(waiter, Box::new(lost));
    if loss.watching {
        return;
    }
    loss.watching = true;

    cx.spawn(async move |cx| {
        let executor = cx.background_executor().clone();
        let watched = cx
            .background_executor()
            .spawn(async move {
                let conn = answered(&executor, zbus::Connection::session())
                    .await?
                    .ok()?;
                let mut stream = zbus::MessageStream::from(&conn);

                // The stream yields an error once the socket is gone, and ends after it.
                std::future::poll_fn(|task| {
                    loop {
                        use zbus::export::futures_core::Stream as _;

                        match std::pin::Pin::new(&mut stream).poll_next(task) {
                            Poll::Ready(Some(Ok(_))) => continue,
                            Poll::Ready(_) => return Poll::Ready(Some(())),
                            Poll::Pending => return Poll::Pending,
                        }
                    }
                })
                .await
            })
            .await;

        cx.update(|cx| {
            let loss = cx.default_global::<Loss>();
            loss.watching = false;

            // No connection to watch, so the callers stay registered for the next try.
            if watched.is_none() {
                return;
            }

            log::warn!("session bus: it went away, waiting for it to come back");
            let lost: Vec<Retry> = loss.lost.drain().map(|(_, lost)| lost).collect();
            for lost in lost {
                lost(cx);
            }
        })
        .ok();
    })
    .detach();
}

/// After the bus went away, runs `retry` once a connection to it goes through again.
///
/// The socket file can outlive a bus that died, so this tries a connection instead of watching
/// for the file. The tries back off from 1 s to 30 s and hold no thread.
pub(crate) fn when_bus_returns(
    waiter: Waiter,
    cx: &mut App,
    retry: impl FnOnce(&mut App) + 'static,
) {
    let loss = cx.default_global::<Loss>();
    loss.back.insert(waiter, Box::new(retry));
    if loss.returning {
        return;
    }
    loss.returning = true;

    cx.spawn(async move |cx| {
        let mut wait = Duration::from_secs(1);
        loop {
            cx.background_executor().timer(wait).await;
            wait = (wait * 2).min(Duration::from_secs(30));

            let executor = cx.background_executor().clone();
            let back = cx
                .background_executor()
                .spawn(async move {
                    matches!(
                        answered(&executor, zbus::Connection::session()).await,
                        Some(Ok(_))
                    )
                })
                .await;
            if back {
                break;
            }
        }

        cx.update(|cx| {
            log::info!("session bus: it's back");
            let loss = cx.default_global::<Loss>();
            loss.returning = false;
            let back: Vec<Retry> = loss.back.drain().map(|(_, retry)| retry).collect();
            for retry in back {
                retry(cx);
            }
        })
        .ok();
    })
    .detach();
}

fn wait_for(
    socket: Option<PathBuf>,
    waiter: Waiter,
    cx: &mut App,
    retry: impl FnOnce(&mut App) + 'static,
) {
    let armed = if cx.default_global::<BusWatch>().watcher.is_some() {
        Armed::Watching
    } else {
        arm(socket, cx)
    };

    match armed {
        Armed::Watching => {
            cx.default_global::<BusWatch>()
                .waiting
                .insert(waiter, Box::new(retry));
        }

        // Retries never come back here, so this runs once and can't loop.
        Armed::AlreadyUp => cx.defer(retry),

        Armed::Unwatchable => {}
    }
}

/// The watch ends once nobody is waiting on it.
pub(crate) fn stop_waiting(waiter: Waiter, cx: &mut App) {
    let watch = cx.default_global::<BusWatch>();
    watch.waiting.remove(&waiter);

    // Dropping the watcher closes its channel, which ends the task in `arm`.
    if watch.waiting.is_empty() {
        watch.watcher = None;
    }
}

fn session_socket() -> Option<PathBuf> {
    let address = std::env::var("DBUS_SESSION_BUS_ADDRESS").ok();
    let runtime_dir = std::env::var("XDG_RUNTIME_DIR").ok();
    // SAFETY: geteuid takes nothing and can't fail.
    let uid = unsafe { libc::geteuid() };

    bus_socket(address.as_deref(), runtime_dir.as_deref(), uid)
}

fn arm(socket: Option<PathBuf>, cx: &mut App) -> Armed {
    use notify::Watcher as _;

    let Some(socket) = socket else {
        let watch = cx.default_global::<BusWatch>();
        if !watch.said_unwatchable {
            watch.said_unwatchable = true;
            log::info!(
                "session bus: the address names no socket file, so no retry when it appears"
            );
        }
        return Armed::Unwatchable;
    };

    let Some(dir) = socket.parent() else {
        return Armed::Unwatchable;
    };

    // It came up after the failed connection, so no event is coming for it.
    if socket.exists() {
        log::info!(
            "session bus: {} is there now, one more try",
            socket.display()
        );
        return Armed::AlreadyUp;
    }

    // Only the socket's own arrival counts. Other files come and go in a runtime folder.
    let (tx, appeared) = async_channel::bounded::<()>(1);
    let wanted = socket.clone();
    let seen = tx.clone();
    let watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let Ok(event) = event else { return };
        if matches!(event.kind, EventKind::Create(_)) && event.paths.contains(&wanted) {
            let _ = seen.try_send(());
        }
    });
    let mut watcher = match watcher {
        Ok(watcher) => watcher,
        Err(err) => {
            log::warn!("session bus: can't watch for it: {err}");
            return Armed::Unwatchable;
        }
    };

    if let Err(err) = watcher.watch(dir, RecursiveMode::NonRecursive) {
        log::warn!("session bus: can't watch {}: {err}", dir.display());
        return Armed::Unwatchable;
    }

    // It may have come up between the failed connection and the watch.
    if socket.exists() {
        let _ = tx.try_send(());
    }
    drop(tx);

    log::info!("session bus: none yet, watching for {}", socket.display());
    cx.default_global::<BusWatch>().watcher = Some(watcher);

    cx.spawn(async move |cx| {
        // Errs when the watch is dropped because nobody waits on it any more.
        if appeared.recv().await.is_err() {
            return;
        }

        cx.update(|cx| {
            let watch = cx.default_global::<BusWatch>();
            watch.watcher = None;
            let waiting: Vec<Retry> = watch.waiting.drain().map(|(_, retry)| retry).collect();

            for retry in waiting {
                retry(cx);
            }
        })
        .ok();
    })
    .detach();

    Armed::Watching
}

/// The socket a session bus address names, when it's a form whose arrival a file watch can see.
fn bus_socket(address: Option<&str>, runtime_dir: Option<&str>, uid: u32) -> Option<PathBuf> {
    // zbus's own fallback when the address is unset.
    let Some(address) = address else {
        let dir = runtime_dir.map_or_else(|| format!("/run/user/{uid}"), str::to_owned);
        return Some(Path::new(&dir).join("bus"));
    };

    let (transport, params) = address.split(';').next()?.split_once(':')?;
    if transport != "unix" {
        return None;
    }

    params
        .split(',')
        .find_map(|pair| pair.strip_prefix("path="))
        .map(|path| unescape_address_value(path).into())
}

fn unescape_address_value(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let escaped = (bytes[i] == b'%')
            .then(|| value.get(i + 1..i + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match escaped {
            Some(byte) => {
                out.push(byte);
                i += 3;
            }

            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;

    fn counter() -> (Rc<Cell<u32>>, impl FnOnce(&mut App) + 'static) {
        let runs = Rc::new(Cell::new(0));
        let counted = runs.clone();
        (runs, move |_: &mut App| counted.set(counted.get() + 1))
    }

    #[gpui::test]
    fn a_socket_already_there_gets_one_try_straight_away(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("bus");
        std::fs::write(&socket, "").unwrap();

        let (runs, retry) = counter();
        cx.update(|cx| wait_for(Some(socket), Waiter::Tray, cx, retry));
        cx.run_until_parked();

        assert_eq!(runs.get(), 1);
        cx.update(|cx| assert!(cx.default_global::<BusWatch>().watcher.is_none()));
    }

    #[gpui::test]
    fn a_missing_socket_is_watched_until_nobody_waits(cx: &mut gpui::TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("bus");

        let (runs, retry) = counter();
        let (_, other) = counter();
        cx.update(|cx| {
            wait_for(Some(socket.clone()), Waiter::Tray, cx, retry);
            wait_for(Some(socket), Waiter::Taskbar, cx, other);
        });
        cx.run_until_parked();

        assert_eq!(runs.get(), 0);
        cx.update(|cx| {
            assert_eq!(cx.default_global::<BusWatch>().waiting.len(), 2);
            stop_waiting(Waiter::Tray, cx);
            assert!(cx.default_global::<BusWatch>().watcher.is_some());
            stop_waiting(Waiter::Taskbar, cx);
            assert!(cx.default_global::<BusWatch>().watcher.is_none());
        });
    }

    #[test]
    fn a_socket_path_address_is_watched_and_others_are_not() {
        let path = |address| bus_socket(address, Some("/run/user/7"), 7);

        assert_eq!(path(None), Some("/run/user/7/bus".into()));
        assert_eq!(
            bus_socket(None, None, 1000),
            Some("/run/user/1000/bus".into())
        );
        assert_eq!(
            path(Some("unix:path=/tmp/dbus-x,guid=abc")),
            Some("/tmp/dbus-x".into())
        );
        assert_eq!(
            path(Some("unix:guid=abc,path=/tmp/a%20b")),
            Some("/tmp/a b".into())
        );
        assert_eq!(
            path(Some("unix:path=/first;unix:path=/second")),
            Some("/first".into())
        );
        assert_eq!(path(Some("unix:abstract=/tmp/dbus-x")), None);
        assert_eq!(path(Some("unix:tmpdir=/tmp")), None);
        assert_eq!(path(Some("tcp:host=localhost,port=4000")), None);
        assert_eq!(path(Some("")), None);
    }
}
