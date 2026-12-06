use gpui::{App, Entity, Global, Subscription};

use crate::integrations::media_controls::MediaSession;
use crate::workspace::Adopted;
use rox_panel_api::panel::AppState;

#[derive(Default)]
struct TrayService {
    hold: Option<Held>,
    #[cfg(target_os = "linux")]
    handle: Option<ksni::blocking::Handle<RoxTray>>,
    #[cfg(target_os = "linux")]
    shown: bool,
    #[cfg(target_os = "linux")]
    bus_watch: Option<notify_debouncer_full::notify::RecommendedWatcher>,
    #[cfg(target_os = "windows")]
    icon: Option<WindowsTray>,

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pushed: Option<(bool, bool)>,
}

impl Global for TrayService {}

struct Held {
    state: AppState,
    media: Option<Entity<MediaSession>>,
    _observer: Subscription,
}

pub(crate) fn supported() -> bool {
    cfg!(any(
        target_os = "linux",
        target_os = "macos",
        target_os = "windows"
    ))
}

#[cfg(target_os = "linux")]
pub(crate) fn resident(cx: &mut App) -> bool {
    let service = cx.default_global::<TrayService>();
    service.handle.is_some() && service.shown
}

#[cfg(target_os = "macos")]
pub(crate) fn resident(_cx: &mut App) -> bool {
    true
}

#[cfg(target_os = "windows")]
pub(crate) fn resident(cx: &mut App) -> bool {
    cx.default_global::<TrayService>().icon.is_some()
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
pub(crate) fn resident(_cx: &mut App) -> bool {
    false
}

pub(crate) fn closing_quits(last: bool, remain_in_tray: bool, resident: bool) -> bool {
    last && !(remain_in_tray && resident)
}

pub(crate) fn hold(state: AppState, media: Option<Entity<MediaSession>>, cx: &mut App) {
    let observer = cx.observe(&state.player, |player, cx| {
        let (has_track, playing) = {
            let player = player.read(cx);
            (player.now_playing().is_some(), player.is_playing())
        };
        set_playing(has_track, playing, cx);
    });
    cx.default_global::<TrayService>().hold = Some(Held {
        state,
        media,
        _observer: observer,
    });
}

pub(crate) fn reopen(cx: &mut App) {
    let held = cx.default_global::<TrayService>().hold.take();
    match held {
        Some(held) => crate::open_workspace_adopting(
            Adopted {
                state: held.state,
                media: held.media,
            },
            cx,
        ),
        None => crate::open_workspace(cx),
    }
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
enum TrayCommand {
    Open,
    Toggle,
    Quit,
    #[cfg(target_os = "linux")]
    WatcherOnline,
    #[cfg(target_os = "linux")]
    WatcherOffline(String),
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
static ICON: std::sync::LazyLock<(u32, u32, Vec<u8>)> = std::sync::LazyLock::new(|| {
    let img = image::load_from_memory(include_bytes!("../../assets/app/rox.png"))
        .expect("bundled icon decodes")
        .thumbnail(64, 64);
    let (width, height) = (img.width(), img.height());
    (width, height, img.into_rgba8().into_vec())
});

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn drain(events: async_channel::Receiver<TrayCommand>, cx: &mut App) {
    cx.spawn(async move |cx| {
        while let Ok(command) = events.recv().await {
            let quit = cx.update(|cx| apply(command, cx)).unwrap_or(true);
            if quit {
                break;
            }
        }
    })
    .detach();
}

#[cfg(target_os = "linux")]
struct RoxTray {
    has_track: bool,
    playing: bool,
    tx: async_channel::Sender<TrayCommand>,
}

#[cfg(target_os = "linux")]
impl ksni::Tray for RoxTray {
    fn id(&self) -> String {
        rox_core::APP_ID.into()
    }

    fn title(&self) -> String {
        "rox".into()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        static PIXMAP: std::sync::LazyLock<ksni::Icon> = std::sync::LazyLock::new(|| {
            let (width, height, mut data) = ICON.clone();
            // RGBA to the spec's ARGB32 network byte order.
            for pixel in data.as_chunks_mut::<4>().0 {
                pixel.rotate_right(1);
            }
            ksni::Icon {
                width: width as i32,
                height: height as i32,
                data,
            }
        });
        vec![PIXMAP.clone()]
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        let _ = self.tx.try_send(TrayCommand::Open);
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::StandardItem;
        vec![
            StandardItem {
                label: rox_i18n::t!("tray-open").to_string(),
                activate: Box::new(|this: &mut Self| {
                    let _ = this.tx.try_send(TrayCommand::Open);
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: if self.playing {
                    rox_i18n::t!("tray-pause")
                } else {
                    rox_i18n::t!("tray-play")
                }
                .to_string(),
                enabled: self.has_track,
                activate: Box::new(|this: &mut Self| {
                    let _ = this.tx.try_send(TrayCommand::Toggle);
                }),
                ..Default::default()
            }
            .into(),
            ksni::MenuItem::Separator,
            StandardItem {
                label: rox_i18n::t!("tray-quit").to_string(),
                activate: Box::new(|this: &mut Self| {
                    let _ = this.tx.try_send(TrayCommand::Quit);
                }),
                ..Default::default()
            }
            .into(),
        ]
    }

    fn watcher_online(&self) {
        let _ = self.tx.try_send(TrayCommand::WatcherOnline);
    }

    fn watcher_offline(&self, reason: ksni::OfflineReason) -> bool {
        let why = match reason {
            ksni::OfflineReason::Error(err) => err.to_string(),
            _ => "the watcher left the bus".into(),
        };
        let _ = self.tx.try_send(TrayCommand::WatcherOffline(why));
        true
    }
}

#[cfg(target_os = "linux")]
type Spawned = (
    Result<ksni::blocking::Handle<RoxTray>, ksni::Error>,
    async_channel::Receiver<TrayCommand>,
);

#[cfg(target_os = "linux")]
fn launch() -> Spawned {
    use ksni::blocking::TrayMethods as _;

    let (tx, events) = async_channel::unbounded();
    let tray = RoxTray {
        has_track: false,
        playing: false,
        tx,
    };

    // ksni then keeps the item alive with no watcher and re-registers when one appears.
    (tray.assume_sni_available(true).spawn(), events)
}

#[cfg(target_os = "linux")]
fn install(
    handle: ksni::blocking::Handle<RoxTray>,
    events: async_channel::Receiver<TrayCommand>,
    cx: &mut App,
) {
    let service = cx.default_global::<TrayService>();
    service.handle = Some(handle);
    service.shown = true;
    service.pushed = None;
    drain(events, cx);
}

#[cfg(target_os = "linux")]
pub(crate) fn sync(cx: &mut App) {
    let on = rox_core::settings::quit_to_tray();
    if !on {
        cx.default_global::<TrayService>().bus_watch = None;
    }

    let has = cx.default_global::<TrayService>().handle.is_some();
    if on && !has {
        let (spawned, events) = launch();
        match spawned {
            Ok(handle) => install(handle, events, cx),
            Err(err) => {
                log::warn!("tray: no status notifier host, staying window-bound: {err}");
                if matches!(err, ksni::Error::Dbus(_)) {
                    watch_for_bus(cx);
                }
            }
        }
    } else if !on && has {
        let service = cx.default_global::<TrayService>();
        service.pushed = None;
        if let Some(handle) = service.handle.take() {
            let _ = handle.shutdown();
        }
    }
}

/// The socket a session bus address names, when it's a form whose arrival a file watch can see.
#[cfg(target_os = "linux")]
fn bus_socket(
    address: Option<&str>,
    runtime_dir: Option<&str>,
    uid: u32,
) -> Option<std::path::PathBuf> {
    // zbus's own fallback when the address is unset.
    let Some(address) = address else {
        let dir = runtime_dir.map_or_else(|| format!("/run/user/{uid}"), str::to_owned);
        return Some(std::path::Path::new(&dir).join("bus"));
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

#[cfg(target_os = "linux")]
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

#[cfg(target_os = "linux")]
fn watch_for_bus(cx: &mut App) {
    use notify_debouncer_full::notify::{self, EventKind, RecursiveMode, Watcher as _};

    let address = std::env::var("DBUS_SESSION_BUS_ADDRESS").ok();
    let runtime_dir = std::env::var("XDG_RUNTIME_DIR").ok();
    // SAFETY: geteuid takes nothing and can't fail.
    let uid = unsafe { libc::geteuid() };

    let Some(socket) = bus_socket(address.as_deref(), runtime_dir.as_deref(), uid) else {
        log::info!(
            "tray: the session bus address names no socket file, so no retry when it appears"
        );
        return;
    };

    // The socket is there, so the spawn failed for some other reason.
    let Some(dir) = socket.parent().filter(|_| !socket.exists()) else {
        return;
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
            log::warn!("tray: can't watch for the session bus: {err}");
            return;
        }
    };

    if let Err(err) = watcher.watch(dir, RecursiveMode::NonRecursive) {
        log::warn!(
            "tray: can't watch {} for the session bus: {err}",
            dir.display()
        );
        return;
    }

    // It may have come up between the failed spawn and the watch.
    if socket.exists() {
        let _ = tx.try_send(());
    }
    drop(tx);

    log::info!(
        "tray: no session bus yet, watching for {}",
        socket.display()
    );

    // Dropping the watcher closes the channel, which ends the task below.
    cx.default_global::<TrayService>().bus_watch = Some(watcher);

    cx.spawn(async move |cx| {
        // Errs when the watch is dropped, which turning Remain in Tray off does.
        if appeared.recv().await.is_err() {
            return;
        }

        let armed = cx
            .update(|cx| {
                cx.default_global::<TrayService>()
                    .bus_watch
                    .take()
                    .is_some()
            })
            .unwrap_or(false);
        if !armed {
            return;
        }

        // The spawn connects to the bus and blocks until it has, so it stays off the UI thread.
        let (spawned, events) = cx.background_executor().spawn(async { launch() }).await;

        cx.update(|cx| {
            // The setting may have gone off, or another sync started a tray, while that ran.
            let wanted = rox_core::settings::quit_to_tray()
                && cx.default_global::<TrayService>().handle.is_none();
            match spawned {
                Ok(handle) if wanted => {
                    log::info!("tray: the session bus appeared, tray started");
                    install(handle, events, cx);
                    cx.refresh_windows();
                }

                Ok(handle) => {
                    let _ = handle.shutdown();
                }

                Err(err) => log::warn!("tray: still no tray after the session bus appeared: {err}"),
            }
        })
        .ok();
    })
    .detach();
}

#[cfg(target_os = "windows")]
struct WindowsTray {
    thread: u32,
    join: std::thread::JoinHandle<()>,
}

#[cfg(target_os = "windows")]
const WM_ROX_TRAY_STATE: u32 = windows_sys::Win32::UI::WindowsAndMessaging::WM_APP + 1;
#[cfg(target_os = "windows")]
const WM_ROX_TRAY_QUIT: u32 = windows_sys::Win32::UI::WindowsAndMessaging::WM_APP + 2;

#[cfg(target_os = "windows")]
impl WindowsTray {
    fn post(&self, message: u32, wparam: usize) {
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::PostThreadMessageW(
                self.thread,
                message,
                wparam,
                0,
            );
        }
    }

    fn shutdown(self) {
        self.post(WM_ROX_TRAY_QUIT, 0);
        let _ = self.join.join();
    }
}

#[cfg(target_os = "windows")]
fn spawn_windows_tray(tx: async_channel::Sender<TrayCommand>) -> Option<WindowsTray> {
    let (ready, up) = std::sync::mpsc::channel();
    let join = std::thread::Builder::new()
        .name("rox-tray".into())
        .spawn(move || windows_tray_thread(tx, ready))
        .ok()?;
    match up.recv() {
        Ok(Some(thread)) => Some(WindowsTray { thread, join }),
        _ => {
            let _ = join.join();
            None
        }
    }
}

#[cfg(target_os = "windows")]
fn windows_tray_thread(
    tx: async_channel::Sender<TrayCommand>,
    ready: std::sync::mpsc::Sender<Option<u32>>,
) {
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, TranslateMessage, WM_USER,
    };

    // PostThreadMessage drops messages for a thread with no queue yet, so force one first.
    let mut probe = MSG::default();
    unsafe {
        PeekMessageW(
            &mut probe,
            std::ptr::null_mut(),
            WM_USER,
            WM_USER,
            PM_NOREMOVE,
        )
    };

    let icon = match Icon::from_rgba(ICON.2.clone(), ICON.0, ICON.1) {
        Ok(icon) => icon,
        Err(err) => {
            log::warn!("tray: icon rejected, staying window-bound: {err}");
            let _ = ready.send(None);
            return;
        }
    };

    let open = MenuItem::with_id("open", rox_i18n::t!("tray-open"), true, None);
    let toggle = MenuItem::with_id("toggle", rox_i18n::t!("tray-play"), false, None);
    let quit = MenuItem::with_id("quit", rox_i18n::t!("tray-quit"), true, None);
    let menu = Menu::new();
    if let Err(err) = menu.append_items(&[&open, &toggle, &PredefinedMenuItem::separator(), &quit])
    {
        log::warn!("tray: menu would not build, staying window-bound: {err}");
        let _ = ready.send(None);
        return;
    }

    let built = TrayIconBuilder::new()
        .with_id(rox_core::APP_ID)
        .with_title("rox")
        .with_tooltip("rox")
        .with_icon(icon)
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build();
    let _tray = match built {
        Ok(tray) => tray,
        Err(err) => {
            log::warn!("tray: no notification area icon, staying window-bound: {err}");
            let _ = ready.send(None);
            return;
        }
    };

    // Both crates use process-wide channels, so a previous icon's clicks may still be queued.
    while TrayIconEvent::receiver().try_recv().is_ok() {}
    while MenuEvent::receiver().try_recv().is_ok() {}

    if ready.send(Some(unsafe { GetCurrentThreadId() })).is_err() {
        return;
    }

    loop {
        let mut msg = MSG::default();
        if unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } <= 0 {
            break;
        }
        if msg.hwnd.is_null() {
            match msg.message {
                WM_ROX_TRAY_STATE => {
                    open.set_text(rox_i18n::t!("tray-open"));
                    quit.set_text(rox_i18n::t!("tray-quit"));
                    toggle.set_text(if msg.wParam & 2 != 0 {
                        rox_i18n::t!("tray-pause")
                    } else {
                        rox_i18n::t!("tray-play")
                    });
                    toggle.set_enabled(msg.wParam & 1 != 0);
                    continue;
                }
                WM_ROX_TRAY_QUIT => break,
                _ => {}
            }
        }
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        for event in TrayIconEvent::receiver().try_iter() {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                let _ = tx.try_send(TrayCommand::Open);
            }
        }
        for event in MenuEvent::receiver().try_iter() {
            let command = match event.id.0.as_str() {
                "open" => TrayCommand::Open,
                "toggle" => TrayCommand::Toggle,
                "quit" => TrayCommand::Quit,
                _ => continue,
            };
            let _ = tx.try_send(command);
        }
    }
}

#[cfg(target_os = "windows")]
pub(crate) fn sync(cx: &mut App) {
    let on = rox_core::settings::quit_to_tray();
    let has = cx.default_global::<TrayService>().icon.is_some();
    if on && !has {
        let (tx, events) = async_channel::unbounded();
        let Some(icon) = spawn_windows_tray(tx) else {
            return;
        };
        let service = cx.default_global::<TrayService>();
        service.icon = Some(icon);
        service.pushed = None;
        drain(events, cx);
    } else if !on && has {
        let service = cx.default_global::<TrayService>();
        service.pushed = None;
        if let Some(icon) = service.icon.take() {
            icon.shutdown();
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
pub(crate) fn sync(_cx: &mut App) {}

#[cfg(target_os = "linux")]
fn shutdown(cx: &mut App) {
    if let Some(handle) = cx.default_global::<TrayService>().handle.take() {
        handle.shutdown().wait();
    }
}

#[cfg(target_os = "windows")]
fn shutdown(cx: &mut App) {
    if let Some(icon) = cx.default_global::<TrayService>().icon.take() {
        icon.shutdown();
    }
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn apply(command: TrayCommand, cx: &mut App) -> bool {
    match command {
        TrayCommand::Open => {
            match rox_panel_api::windows::front_workspace(cx) {
                Some((window, _)) => {
                    window
                        .update(cx, |_, window, _| window.activate_window())
                        .ok();
                }
                _ => {
                    reopen(cx);
                }
            }
            false
        }
        TrayCommand::Toggle => {
            let state = rox_panel_api::windows::front_workspace(cx)
                .map(|(_, state)| state)
                .or_else(|| {
                    cx.default_global::<TrayService>()
                        .hold
                        .as_ref()
                        .map(|held| held.state.clone())
                });
            if let Some(state) = state {
                state.player.update(cx, |player, cx| {
                    player.toggle_pause();
                    cx.notify();
                });
                let (has_track, playing) = {
                    let player = state.player.read(cx);
                    (player.now_playing().is_some(), player.is_playing())
                };
                set_playing(has_track, playing, cx);
            }
            false
        }
        TrayCommand::Quit => {
            shutdown(cx);
            cx.quit();
            true
        }

        #[cfg(target_os = "linux")]
        TrayCommand::WatcherOnline => {
            watcher_moved(None, cx);
            false
        }

        #[cfg(target_os = "linux")]
        TrayCommand::WatcherOffline(why) => {
            watcher_moved(Some(why), cx);
            false
        }
    }
}

/// Whether the tray's state flips, and whether a window comes back since nothing else leads in.
#[cfg(target_os = "linux")]
fn watcher_change(shown: bool, online: bool, window_open: bool) -> (bool, bool) {
    let flips = shown != online;
    (flips, flips && !online && !window_open)
}

#[cfg(target_os = "linux")]
fn watcher_moved(offline: Option<String>, cx: &mut App) {
    let window_open = rox_panel_api::windows::front_workspace(cx).is_some();
    let service = cx.default_global::<TrayService>();
    if service.handle.is_none() {
        return;
    }

    let online = offline.is_none();
    let (flips, reopens) = watcher_change(service.shown, online, window_open);
    if !flips {
        return;
    }
    service.shown = online;

    match offline {
        Some(why) => log::warn!("tray: no status notifier host, staying window-bound: {why}"),
        None => log::info!("tray: status notifier host appeared, icon registered"),
    }

    if reopens {
        reopen(cx);
    }
    cx.refresh_windows();
}

#[cfg(target_os = "linux")]
pub(crate) fn set_playing(has_track: bool, playing: bool, cx: &mut App) {
    let service = cx.default_global::<TrayService>();
    let Some(handle) = service.handle.clone() else {
        return;
    };
    if service.pushed == Some((has_track, playing)) {
        return;
    }
    service.pushed = Some((has_track, playing));
    handle.update(|tray| {
        tray.has_track = has_track;
        tray.playing = playing;
    });
}

#[cfg(target_os = "windows")]
pub(crate) fn set_playing(has_track: bool, playing: bool, cx: &mut App) {
    let service = cx.default_global::<TrayService>();
    if service.pushed == Some((has_track, playing)) {
        return;
    }
    let Some(icon) = service.icon.as_ref() else {
        return;
    };
    icon.post(
        WM_ROX_TRAY_STATE,
        usize::from(has_track) | usize::from(playing) << 1,
    );
    service.pushed = Some((has_track, playing));
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
pub(crate) fn set_playing(_has_track: bool, _playing: bool, _cx: &mut App) {}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn relabel(cx: &mut App) {
    let (has_track, playing) = cx
        .default_global::<TrayService>()
        .pushed
        .take()
        .unwrap_or((false, false));
    set_playing(has_track, playing, cx);
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
pub(crate) fn relabel(_cx: &mut App) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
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

    #[test]
    fn closing_the_last_window_stays_only_with_a_tray_showing() {
        assert!(!closing_quits(true, true, true));
        assert!(closing_quits(true, true, false));
        assert!(closing_quits(true, false, true));
        assert!(!closing_quits(false, true, false));
        assert!(!closing_quits(false, false, false));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn losing_the_tray_brings_a_window_back_only_when_none_is_open() {
        assert_eq!(watcher_change(true, false, false), (true, true));
        assert_eq!(watcher_change(true, false, true), (true, false));
        assert_eq!(watcher_change(false, false, false), (false, false));
        assert_eq!(watcher_change(false, true, false), (true, false));
        assert_eq!(watcher_change(true, true, false), (false, false));
    }
}
