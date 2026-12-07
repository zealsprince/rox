use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::Poll;
use std::time::Duration;

use gpui::{App, BackgroundExecutor, Global};
use notify_debouncer_full::notify::{self, EventKind, RecommendedWatcher, RecursiveMode};

/// Who waits on the session bus: the shared connection's users, and the tray and media keys,
/// which keep connections of their own.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Waiter {
    Tray,
    MediaKeys,
    Notifications,
    Taskbar,
    Kwin,
    Appearance,
    Shared,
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

type OnBus = Rc<dyn Fn(zbus::Connection, &mut App)>;
type OnLost = Rc<dyn Fn(&mut App)>;

/// The one connection notifications, the taskbar, KWin placement and the desktop settings share,
/// and who to tell when it comes and goes.
#[derive(Default)]
struct Shared {
    conn: Option<zbus::Connection>,
    /// Counts connections, so a loss reported for an old one is ignored.
    generation: u64,
    connecting: bool,
    missed: bool,
    users: HashMap<Waiter, (OnBus, OnLost)>,
    lost: HashMap<Waiter, Retry>,
    back: HashMap<Waiter, Retry>,
}

impl Global for Shared {}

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
    answered(executor, build())
        .await
        .unwrap_or_else(|| Err(no_answer()))
}

/// Every method call on the connection gives up after `ANSWER`, so a peer that never answers
/// holds only its own call.
async fn build() -> zbus::Result<zbus::Connection> {
    zbus::connection::Builder::session()?
        .method_timeout(ANSWER)
        .build()
        .await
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

/// Calls `on_bus` with the shared connection, before this returns if it's up and again for each
/// new one after the bus went away, and `on_lost` each time it goes.
pub(crate) fn attach(
    waiter: Waiter,
    cx: &mut App,
    on_bus: impl Fn(zbus::Connection, &mut App) + 'static,
    on_lost: impl Fn(&mut App) + 'static,
) {
    let on_bus: OnBus = Rc::new(on_bus);
    let shared = cx.default_global::<Shared>();
    shared
        .users
        .insert(waiter, (on_bus.clone(), Rc::new(on_lost)));

    match shared.conn.clone() {
        Some(conn) => on_bus(conn, cx),
        None => open(cx),
    }
}

/// The shared connection, if it's up.
pub(crate) fn current(cx: &App) -> Option<zbus::Connection> {
    cx.try_global::<Shared>()?.conn.clone()
}

/// Whether the launch found no session bus.
pub(crate) fn missed_at_launch(cx: &App) -> bool {
    cx.try_global::<Shared>()
        .is_some_and(|shared| shared.missed)
}

/// Runs `lost` once if the session bus goes away after this, such as a bus that crashed or was
/// restarted. It's for the tray and media keys, whose connections are their own.
pub(crate) fn when_bus_lost(waiter: Waiter, cx: &mut App, lost: impl FnOnce(&mut App) + 'static) {
    cx.default_global::<Shared>()
        .lost
        .insert(waiter, Box::new(lost));
    open(cx);
}

/// After the bus went away, runs `retry` once the shared connection is back.
pub(crate) fn when_bus_returns(
    waiter: Waiter,
    cx: &mut App,
    retry: impl FnOnce(&mut App) + 'static,
) {
    let shared = cx.default_global::<Shared>();
    if shared.conn.is_some() {
        cx.defer(retry);
    } else {
        shared.back.insert(waiter, Box::new(retry));
    }
}

/// One try at launch and one more when the socket appears, as for each user before they shared.
fn open(cx: &mut App) {
    let shared = cx.default_global::<Shared>();
    if shared.conn.is_some() || shared.connecting || went_quiet() {
        return;
    }
    shared.connecting = true;

    cx.spawn(async move |cx| {
        let executor = cx.background_executor().clone();
        let bus = cx
            .background_executor()
            .spawn(async move { connect(&executor).await })
            .await;

        cx.update(|cx| {
            let shared = cx.default_global::<Shared>();
            shared.connecting = false;

            match bus {
                Ok(conn) => install(conn, cx),

                Err(err) if shared.missed => {
                    log::warn!("session bus: still none after it appeared: {err}");
                }

                Err(err) => {
                    shared.missed = true;
                    log::warn!(
                        "session bus: none, so no notifications, launcher progress, window \
                         placement or desktop settings yet: {err}"
                    );
                    when_bus_appears(Waiter::Shared, cx, open);
                }
            }
        })
        .ok();
    })
    .detach();
}

fn install(conn: zbus::Connection, cx: &mut App) {
    let shared = cx.default_global::<Shared>();
    shared.conn = Some(conn.clone());
    shared.generation += 1;
    let generation = shared.generation;
    let users: Vec<OnBus> = shared
        .users
        .values()
        .map(|(on_bus, _)| on_bus.clone())
        .collect();
    let back: Vec<Retry> = shared.back.drain().map(|(_, retry)| retry).collect();

    let watched = conn.clone();
    cx.spawn(async move |cx| {
        cx.background_executor().spawn(gone(watched)).await;
        cx.update(|cx| lost(generation, cx)).ok();
    })
    .detach();

    for on_bus in users {
        on_bus(conn.clone(), cx);
    }
    for retry in back {
        retry(cx);
    }
}

/// Returns once the connection has failed.
///
/// zbus hands the socket's error to every stream on the connection before it ends them. A stream
/// for messages that never come queues nothing, so it can't hold up replies to the other users. A
/// method call rule also needs no AddMatch round trip to the bus.
async fn gone(conn: zbus::Connection) {
    use zbus::export::futures_core::Stream as _;

    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::MethodCall)
        .path("/com/zealsprince/rox/never")
        .map(|rule| rule.build());
    let Ok(rule) = rule else {
        return;
    };
    let Ok(mut stream) = zbus::MessageStream::for_match_rule(rule, &conn, Some(1)).await else {
        return;
    };

    std::future::poll_fn(|task| {
        loop {
            match std::pin::Pin::new(&mut stream).poll_next(task) {
                Poll::Ready(Some(Ok(_))) => continue,
                Poll::Ready(_) => return Poll::Ready(()),
                Poll::Pending => return Poll::Pending,
            }
        }
    })
    .await
}

fn lost(generation: u64, cx: &mut App) {
    let shared = cx.default_global::<Shared>();
    if shared.generation != generation || shared.conn.is_none() {
        return;
    }

    shared.conn = None;
    let users: Vec<OnLost> = shared
        .users
        .values()
        .map(|(_, on_lost)| on_lost.clone())
        .collect();
    let lost: Vec<Retry> = shared.lost.drain().map(|(_, lost)| lost).collect();
    log::warn!("session bus: it went away, waiting for it to come back");

    for on_lost in users {
        on_lost(cx);
    }
    for lost in lost {
        lost(cx);
    }
    come_back(cx);
}

/// The socket file can outlive a bus that died, so this tries connections instead of watching
/// for the file. The tries back off from 1 s to 30 s and hold no thread.
fn come_back(cx: &mut App) {
    cx.spawn(async move |cx| {
        let mut wait = Duration::from_secs(1);
        let conn = loop {
            cx.background_executor().timer(wait).await;
            wait = (wait * 2).min(Duration::from_secs(30));

            let executor = cx.background_executor().clone();
            let tried = cx
                .background_executor()
                .spawn(async move { answered(&executor, build()).await })
                .await;
            if let Some(Ok(conn)) = tried {
                break conn;
            }
        };

        cx.update(|cx| {
            log::info!("session bus: it's back");
            install(conn, cx);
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
