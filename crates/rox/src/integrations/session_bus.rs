use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gpui::{App, Global};
use notify_debouncer_full::notify::{self, EventKind, RecommendedWatcher, RecursiveMode};

/// Who gave up on the session bus at launch and wants one more try when it appears.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Waiter {
    Tray,
    MediaKeys,
}

type Retry = Box<dyn FnOnce(&mut App)>;

#[derive(Default)]
struct BusWatch {
    watcher: Option<RecommendedWatcher>,
    waiting: HashMap<Waiter, Retry>,
    said_unwatchable: bool,
}

impl Global for BusWatch {}

/// Runs `retry` once, the first time the session bus socket appears. A socket that's already
/// there, or an address with no socket file, means nothing will run.
pub(crate) fn when_bus_appears(
    waiter: Waiter,
    cx: &mut App,
    retry: impl FnOnce(&mut App) + 'static,
) {
    let armed = cx.default_global::<BusWatch>().watcher.is_some();
    if !armed && !arm(cx) {
        return;
    }

    cx.default_global::<BusWatch>()
        .waiting
        .insert(waiter, Box::new(retry));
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

fn arm(cx: &mut App) -> bool {
    use notify::Watcher as _;

    let address = std::env::var("DBUS_SESSION_BUS_ADDRESS").ok();
    let runtime_dir = std::env::var("XDG_RUNTIME_DIR").ok();
    // SAFETY: geteuid takes nothing and can't fail.
    let uid = unsafe { libc::geteuid() };

    let Some(socket) = bus_socket(address.as_deref(), runtime_dir.as_deref(), uid) else {
        let watch = cx.default_global::<BusWatch>();
        if !watch.said_unwatchable {
            watch.said_unwatchable = true;
            log::info!(
                "session bus: the address names no socket file, so no retry when it appears"
            );
        }
        return false;
    };

    // The socket is there, so whatever failed did so for some other reason.
    let Some(dir) = socket.parent().filter(|_| !socket.exists()) else {
        return false;
    };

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
            return false;
        }
    };

    if let Err(err) = watcher.watch(dir, RecursiveMode::NonRecursive) {
        log::warn!("session bus: can't watch {}: {err}", dir.display());
        return false;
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

    true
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
    use super::*;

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
