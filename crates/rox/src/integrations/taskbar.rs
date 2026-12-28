use std::time::Duration;

use gpui::{App, Entity, Global};

use rox_services::catalog::{Library, LibraryJob};

const TICK: Duration = Duration::from_millis(500);

#[derive(Default)]
struct Taskbar {
    watching: bool,
    pushed: Option<u8>,
    #[cfg(target_os = "linux")]
    unity: Option<async_channel::Sender<Push>>,

    #[cfg(target_os = "windows")]
    list: Option<Option<windows::Win32::UI::Shell::ITaskbarList3>>,
}

impl Global for Taskbar {}

pub(crate) fn watch(cx: &mut App) {
    if cx.default_global::<Taskbar>().watching {
        return;
    }
    cx.default_global::<Taskbar>().watching = true;
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(TICK).await;
            if !matches!(cx.update(sync), Ok(true)) {
                break;
            }
        }
        cx.update(|cx| cx.default_global::<Taskbar>().watching = false)
            .ok();
    })
    .detach();
}

pub(crate) fn follow(library: &Entity<Library>, cx: &mut App) {
    if library.read(cx).scanning() {
        watch(cx);
    }
    App::subscribe(cx, library, |_, event, cx| {
        if matches!(event, LibraryJob::ScanStarted) {
            watch(cx);
        }
    })
    .detach();
}

fn sync(cx: &mut App) -> bool {
    let percent = crate::tasks_window::aggregate(cx).map(|(done, total)| match total {
        0 => 0,
        total => (done * 100 / total).min(100) as u8,
    });
    let state = cx.default_global::<Taskbar>();
    if state.pushed == percent {
        return percent.is_some();
    }
    state.pushed = percent;
    publish(percent, cx);
    percent.is_some()
}

#[cfg(target_os = "linux")]
enum Push {
    Set(Option<u8>),
    Clear(async_channel::Sender<()>),
    Bus(zbus::Connection),
    Lost,
}

#[cfg(target_os = "linux")]
const PATH: &str = "/com/canonical/unity/launcherentry/rox";

#[cfg(target_os = "linux")]
const APP_URI: &str = "application://rox.desktop";

#[cfg(target_os = "linux")]
fn publish(percent: Option<u8>, cx: &mut App) {
    let tx = match cx.default_global::<Taskbar>().unity.clone() {
        Some(tx) => tx,
        None => {
            let (tx, rx) = async_channel::unbounded();
            cx.default_global::<Taskbar>().unity = Some(tx.clone());
            spawn(rx, cx);

            cx.on_app_quit(|cx| {
                let tx = cx.default_global::<Taskbar>().unity.clone();
                async move {
                    let Some(tx) = tx else {
                        return;
                    };
                    let (done, landed) = async_channel::bounded(1);
                    if tx.send(Push::Clear(done)).await.is_ok() {
                        let _ = landed.recv().await;
                    }
                }
            })
            .detach();
            tx
        }
    };
    let _ = tx.try_send(Push::Set(percent));
}

#[cfg(target_os = "linux")]
fn spawn(rx: async_channel::Receiver<Push>, cx: &mut App) {
    use crate::integrations::session_bus::{self, Waiter};

    cx.background_executor().spawn(serve(rx)).detach();

    let push = |push: Push, cx: &mut App| {
        if let Some(tx) = cx.default_global::<Taskbar>().unity.as_ref() {
            let _ = tx.try_send(push);
        }
    };
    session_bus::attach(
        Waiter::Taskbar,
        cx,
        move |conn, cx| push(Push::Bus(conn), cx),
        move |cx| push(Push::Lost, cx),
    );
}

#[cfg(target_os = "linux")]
async fn serve(rx: async_channel::Receiver<Push>) {
    let mut conn = None;
    let mut last = None;
    while let Ok(push) = rx.recv().await {
        let (percent, ack) = match push {
            Push::Set(percent) => (percent, None),
            Push::Clear(ack) => (None, Some(ack)),

            // Catches the launcher up on a scan that started before the bus did.
            Push::Bus(late) => {
                conn = Some(late);
                (last, None)
            }

            Push::Lost => {
                conn = None;
                continue;
            }
        };
        last = percent;

        if let Some(conn) = &conn {
            emit(conn, percent).await;
        }

        if let Some(ack) = ack {
            let _ = ack.send(()).await;
        }
    }
}

#[cfg(target_os = "linux")]
async fn emit(conn: &zbus::Connection, percent: Option<u8>) {
    use zbus::zvariant::Value;
    let props = std::collections::HashMap::from([
        (
            "progress",
            Value::from(f64::from(percent.unwrap_or(0)) / 100.),
        ),
        ("progress-visible", Value::from(percent.is_some())),
    ]);
    let sent = conn
        .emit_signal(
            None::<&str>,
            PATH,
            "com.canonical.Unity.LauncherEntry",
            "Update",
            &(APP_URI, props),
        )
        .await;
    if let Err(err) = sent {
        log::debug!("taskbar: launcher update went nowhere: {err}");
    }
}

#[cfg(target_os = "windows")]
fn publish(percent: Option<u8>, cx: &mut App) {
    use windows::Win32::UI::Shell::{TBPF_NOPROGRESS, TBPF_NORMAL};

    let Some((handle, _)) = rox_panel_api::windows::front_workspace(cx) else {
        return;
    };
    let hwnd = handle
        .update(cx, |_, window, _| window_hwnd(window))
        .ok()
        .flatten();
    let Some(hwnd) = hwnd else {
        return;
    };
    let Some(list) = cx
        .default_global::<Taskbar>()
        .list
        .get_or_insert_with(create_list)
        .clone()
    else {
        return;
    };
    unsafe {
        match percent {
            Some(percent) => {
                let _ = list.SetProgressState(hwnd, TBPF_NORMAL);
                let _ = list.SetProgressValue(hwnd, u64::from(percent), 100);
            }
            None => {
                let _ = list.SetProgressState(hwnd, TBPF_NOPROGRESS);
            }
        }
    }
}

#[cfg(target_os = "windows")]
pub(crate) fn create_list() -> Option<windows::Win32::UI::Shell::ITaskbarList3> {
    use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
    use windows::Win32::UI::Shell::{ITaskbarList3, TaskbarList};

    unsafe {
        let list: ITaskbarList3 = CoCreateInstance(&TaskbarList, None, CLSCTX_ALL)
            .inspect_err(|err| {
                log::warn!("taskbar: no taskbar list, no progress bar or preview buttons: {err}")
            })
            .ok()?;
        // ITaskbarList needs this before any other call.
        list.HrInit().ok()?;
        Some(list)
    }
}

#[cfg(target_os = "windows")]
pub(crate) fn window_hwnd(window: &gpui::Window) -> Option<windows::Win32::Foundation::HWND> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    // gpui's inherent window_handle() shadows the trait method.
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(windows::Win32::Foundation::HWND(
            handle.hwnd.get() as *mut std::ffi::c_void
        )),
        _ => None,
    }
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
fn publish(_percent: Option<u8>, _cx: &mut App) {}
