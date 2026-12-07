#[cfg(any(target_os = "windows", target_os = "macos"))]
use std::sync::Arc;
#[cfg(any(target_os = "windows", target_os = "macos"))]
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::App;
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
use gpui::Global;

use crate::integrations::media_controls::NowPlayingMeta;

#[cfg(target_os = "macos")]
mod mac;

#[cfg(not(target_os = "macos"))]
pub(crate) fn supported() -> bool {
    cfg!(any(target_os = "linux", target_os = "windows"))
}

#[cfg(target_os = "macos")]
pub(crate) fn supported() -> bool {
    static BUNDLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *BUNDLED.get_or_init(mac::bundled)
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
static BLOCKED: AtomicBool = AtomicBool::new(false);

#[cfg(any(target_os = "windows", target_os = "macos"))]
pub(crate) fn blocked() -> bool {
    BLOCKED.load(Ordering::Relaxed)
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub(crate) fn blocked() -> bool {
    false
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Notice {
    pub summary: String,
    pub body: String,
}

impl Notice {
    pub(crate) fn of(meta: &NowPlayingMeta) -> Notice {
        let summary = match meta.title.trim() {
            "" => "rox".to_string(),
            title => title.to_string(),
        };

        let body = [meta.artist.trim(), meta.album.trim()]
            .into_iter()
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join("\n");

        Notice { summary, body }
    }
}

pub(crate) struct Announcer<K> {
    track: Option<K>,
    shown: bool,
}

impl<K: PartialEq + Clone> Announcer<K> {
    pub(crate) fn new(current: Option<K>) -> Announcer<K> {
        Announcer {
            shown: current.is_some(),
            track: current,
        }
    }

    // now_playing() is None while a session waits on its first segment, so only a stop resets.
    pub(crate) fn due(&mut self, track: Option<&K>, stopped: bool, playing: bool) -> bool {
        if stopped {
            self.track = None;
            self.shown = false;
            return false;
        }

        let Some(track) = track else {
            return false;
        };

        if self.track.as_ref() != Some(track) {
            self.track = Some(track.clone());
            self.shown = false;
        }

        if !playing || self.shown {
            return false;
        }

        self.shown = true;
        true
    }
}

pub(crate) fn wanted(cx: &mut App) -> bool {
    if !supported() || !rox_core::settings::track_notifications() {
        return false;
    }

    let focused = cx.windows().into_iter().any(|window| {
        window
            .update(cx, |_, window, _| window.is_window_active())
            .unwrap_or(false)
    });
    !focused
}

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
#[derive(Default)]
struct Notifier {
    tx: Option<async_channel::Sender<Push>>,
}

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
impl Global for Notifier {}

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
enum Push {
    Show(Notice, Option<String>),
    Close,
    #[cfg(target_os = "linux")]
    Bus(zbus::Connection),
    #[cfg(target_os = "linux")]
    Lost,
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    Enable,
}

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
pub(crate) fn show(notice: Notice, cover: Option<String>, cx: &mut App) {
    if !supported() || !rox_core::settings::track_notifications() {
        return;
    }

    let _ = sender(cx).try_send(Push::Show(notice, cover));
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
pub(crate) fn show(_notice: Notice, _cover: Option<String>, _cx: &mut App) {}

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
fn sender(cx: &mut App) -> async_channel::Sender<Push> {
    if let Some(tx) = cx.default_global::<Notifier>().tx.clone() {
        return tx;
    }

    let (tx, rx) = async_channel::unbounded();
    spawn(rx, cx);
    cx.default_global::<Notifier>().tx = Some(tx.clone());
    tx
}

#[cfg(target_os = "linux")]
fn spawn(rx: async_channel::Receiver<Push>, cx: &mut App) {
    use crate::integrations::session_bus::{self, Waiter};

    cx.spawn(async move |cx| {
        let executor = cx.background_executor().clone();
        let bus = cx
            .background_executor()
            .spawn(async move { session_bus::connect(&executor).await })
            .await;

        match &bus {
            Ok(_) => cx.update(watch_loss).ok(),
            Err(err) => {
                log::warn!("notifications: no session bus, no track notifications: {err}");
                cx.update(|cx| session_bus::when_bus_appears(Waiter::Notifications, cx, retry))
                    .ok()
            }
        };

        let executor = cx.background_executor().clone();
        cx.background_executor()
            .spawn(serve(executor, bus.ok(), rx))
            .detach();
    })
    .detach();
}

#[cfg(target_os = "linux")]
fn watch_loss(cx: &mut App) {
    use crate::integrations::session_bus::{self, Waiter};

    session_bus::when_bus_lost(Waiter::Notifications, cx, |cx| {
        if let Some(tx) = cx.default_global::<Notifier>().tx.as_ref() {
            let _ = tx.try_send(Push::Lost);
        }
        session_bus::when_bus_returns(Waiter::Notifications, cx, retry);
    });
}

#[cfg(target_os = "linux")]
fn retry(cx: &mut App) {
    let Some(tx) = cx.default_global::<Notifier>().tx.clone() else {
        return;
    };

    cx.spawn(async move |cx| {
        let executor = cx.background_executor().clone();
        let bus = cx
            .background_executor()
            .spawn(async move { crate::integrations::session_bus::connect(&executor).await })
            .await;

        match bus {
            Ok(conn) => {
                log::info!("notifications: the session bus appeared, track notifications on");
                let _ = tx.send(Push::Bus(conn)).await;
                cx.update(watch_loss).ok();
            }

            Err(err) => log::warn!("notifications: still no session bus after it appeared: {err}"),
        }
    })
    .detach();
}

#[cfg(target_os = "linux")]
pub(crate) fn sync(cx: &mut App) {
    if rox_core::settings::track_notifications() {
        return;
    }

    if let Some(tx) = cx.default_global::<Notifier>().tx.as_ref() {
        let _ = tx.try_send(Push::Close);
    }
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
pub(crate) fn sync(cx: &mut App) {
    if !supported() {
        return;
    }

    let push = match rox_core::settings::track_notifications() {
        true => Push::Enable,
        false => Push::Close,
    };
    let _ = sender(cx).try_send(push);
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
pub(crate) fn sync(_cx: &mut App) {}

#[cfg(target_os = "linux")]
const DEST: &str = "org.freedesktop.Notifications";

#[cfg(target_os = "linux")]
const PATH: &str = "/org/freedesktop/Notifications";

#[cfg(target_os = "linux")]
async fn serve(
    executor: gpui::BackgroundExecutor,
    mut conn: Option<zbus::Connection>,
    rx: async_channel::Receiver<Push>,
) {
    let mut shown = 0u32;
    let mut markup = None;
    let mut warned = false;
    while let Ok(push) = rx.recv().await {
        // Behind a slow server only the newest notice is worth showing. Pushes that come while
        // there's no bus are dropped.
        let mut newest = None;
        for push in std::iter::once(push).chain(std::iter::from_fn(|| rx.try_recv().ok())) {
            match push {
                Push::Bus(late) => {
                    conn = Some(late);
                    shown = 0;
                    markup = None;
                }

                Push::Lost => conn = None,

                push => newest = Some(push),
            }
        }
        let (Some(conn), Some(push)) = (conn.as_ref(), newest) else {
            continue;
        };

        let sent = match push {
            Push::Show(notice, cover) => {
                // Asked once per server. One that doesn't say gets its body as plain text.
                if markup.is_none() {
                    markup = Some(bounded(&executor, body_markup(conn)).await.unwrap_or(false));
                }

                let body = match markup {
                    Some(true) => escape_markup(&notice.body),
                    _ => notice.body,
                };
                bounded(
                    &executor,
                    notify(conn, shown, &notice.summary, &body, cover.as_deref()),
                )
                .await
                .map(|id| shown = id)
            }

            Push::Close if shown == 0 => Ok(()),

            Push::Close => {
                let id = std::mem::take(&mut shown);
                let close = async {
                    conn.call_method(Some(DEST), PATH, Some(DEST), "CloseNotification", &(id,))
                        .await
                        .map(|_| ())
                };
                bounded(&executor, close).await
            }

            Push::Bus(_) | Push::Lost => Ok(()),
        };

        if let Err(err) = sent {
            if warned {
                log::debug!("notifications: {err}");
            } else {
                log::warn!("notifications: no notification service answered: {err}");
                warned = true;
            }
        }
    }
}

/// A server that never answers would otherwise hold every notice after this one.
#[cfg(target_os = "linux")]
async fn bounded<T>(
    executor: &gpui::BackgroundExecutor,
    call: impl std::future::Future<Output = zbus::Result<T>>,
) -> zbus::Result<T> {
    crate::integrations::session_bus::answered(executor, call)
        .await
        .unwrap_or_else(|| Err(zbus::Error::Failure("no answer in time".into())))
}

#[cfg(target_os = "linux")]
async fn notify(
    conn: &zbus::Connection,
    replaces: u32,
    summary: &str,
    body: &str,
    cover: Option<&str>,
) -> zbus::Result<u32> {
    use zbus::zvariant::Value;

    let mut hints = std::collections::HashMap::from([
        ("transient", Value::from(true)),
        ("suppress-sound", Value::from(true)),
    ]);
    if let Some(cover) = cover {
        hints.insert("image-path", Value::from(cover));
    }

    let reply = conn
        .call_method(
            Some(DEST),
            PATH,
            Some(DEST),
            "Notify",
            &(
                "rox",
                replaces,
                "",
                summary,
                body,
                Vec::<&str>::new(),
                hints,
                -1i32,
            ),
        )
        .await?;
    reply.body().deserialize::<u32>()
}

#[cfg(target_os = "linux")]
async fn body_markup(conn: &zbus::Connection) -> zbus::Result<bool> {
    let reply = conn
        .call_method(Some(DEST), PATH, Some(DEST), "GetCapabilities", &())
        .await?;
    let caps = reply.body().deserialize::<Vec<String>>()?;
    Ok(caps.iter().any(|cap| cap == "body-markup"))
}

/// A server that reads body markup would take "Rock & Roll" for a broken entity.
#[cfg(target_os = "linux")]
fn escape_markup(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
pub(crate) enum Heard {
    Allowed,
    Blocked,
    Failed(String),
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
pub(crate) type Report = Arc<dyn Fn(Heard) + Send + Sync>;

#[cfg(target_os = "macos")]
use mac::Toaster;

#[cfg(any(target_os = "windows", target_os = "macos"))]
fn spawn(rx: async_channel::Receiver<Push>, cx: &mut App) {
    let (heard_tx, heard_rx) = async_channel::unbounded();
    cx.spawn(async move |cx| listen(heard_rx, cx).await)
        .detach();
    let report: Report = Arc::new(move |heard| {
        let _ = heard_tx.try_send(heard);
    });

    // The platform calls block, so they get a thread of their own instead of an executor's.
    let spawned = std::thread::Builder::new()
        .name("notifications".into())
        .spawn(move || {
            let mut toaster = Toaster::new(report);
            while let Ok(push) = rx.recv_blocking() {
                match push {
                    Push::Enable => toaster.enable(),

                    Push::Show(notice, cover) => {
                        let cover =
                            cover.and_then(|url| url::Url::parse(&url).ok()?.to_file_path().ok());
                        toaster.show(&notice.summary, &notice.body, cover.as_deref());
                    }

                    Push::Close => toaster.close(),
                }
            }
        });

    if let Err(err) = spawned {
        log::warn!("notifications: no worker thread, no track notifications: {err}");
    }
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
async fn listen(rx: async_channel::Receiver<Heard>, cx: &mut gpui::AsyncApp) {
    let mut warned = false;
    while let Ok(heard) = rx.recv().await {
        let blocked = match heard {
            Heard::Allowed => false,

            Heard::Blocked => true,

            Heard::Failed(err) => {
                if warned {
                    log::debug!("notifications: {err}");
                } else {
                    log::warn!("notifications: the system refused a notification: {err}");
                    warned = true;
                }
                continue;
            }
        };

        if BLOCKED.swap(blocked, Ordering::Relaxed) == blocked {
            continue;
        }

        if blocked {
            log::warn!("notifications: turned off for rox in the system settings");
        }
        cx.update(|cx| cx.refresh_windows()).ok();
    }
}

#[cfg(target_os = "windows")]
const AUMID: &str = rox_core::install::APP_ID_RDNS;

#[cfg(target_os = "windows")]
const TAG: &str = "now-playing";

#[cfg(target_os = "windows")]
const GROUP: &str = "rox";

#[cfg(target_os = "windows")]
struct Toaster {
    report: Report,
    notifier: Option<windows::UI::Notifications::ToastNotifier>,
    shown: Option<windows::UI::Notifications::ToastNotification>,
    current: Arc<std::sync::atomic::AtomicU64>,
}

#[cfg(target_os = "windows")]
impl Toaster {
    fn new(report: Report) -> Toaster {
        Toaster {
            report,
            notifier: None,
            shown: None,
            current: Arc::default(),
        }
    }

    fn enable(&mut self) {
        if let Err(err) = self.notifier() {
            (self.report)(Heard::Failed(err.message()));
        }
    }

    fn show(&mut self, summary: &str, body: &str, cover: Option<&std::path::Path>) {
        if let Err(err) = self.toast(summary, body, cover) {
            (self.report)(Heard::Failed(err.message()));
        }
    }

    fn close(&mut self) {
        use windows::UI::Notifications::ToastNotificationManager;

        let notifier = self.notifier.take();
        if let (Some(notifier), Some(toast)) = (notifier, self.shown.take()) {
            let _ = notifier.Hide(&toast);
        }
        let _ = ToastNotificationManager::History().and_then(|history| {
            history.RemoveGroupedTagWithId(&TAG.into(), &GROUP.into(), &AUMID.into())
        });

        if let Err(err) = identity::remove() {
            (self.report)(Heard::Failed(err.message()));
        }
    }

    fn notifier(&mut self) -> windows::core::Result<windows::UI::Notifications::ToastNotifier> {
        use windows::UI::Notifications::{NotificationSetting, ToastNotificationManager};

        if let Some(notifier) = &self.notifier {
            return Ok(notifier.clone());
        }

        identity::register()?;
        let notifier = ToastNotificationManager::CreateToastNotifierWithId(&AUMID.into())?;
        let blocked = notifier
            .Setting()
            .is_ok_and(|setting| setting != NotificationSetting::Enabled);
        (self.report)(match blocked {
            true => Heard::Blocked,
            false => Heard::Allowed,
        });

        self.notifier = Some(notifier.clone());
        Ok(notifier)
    }

    fn toast(
        &mut self,
        summary: &str,
        body: &str,
        cover: Option<&std::path::Path>,
    ) -> windows::core::Result<()> {
        use windows::Data::Xml::Dom::XmlDocument;
        use windows::Foundation::TypedEventHandler;
        use windows::UI::Notifications::{
            ToastDismissalReason, ToastDismissedEventArgs, ToastNotification,
            ToastNotificationManager,
        };

        let notifier = self.notifier()?;
        let cover = cover
            .and_then(|path| url::Url::from_file_path(path).ok())
            .map(String::from);

        let doc = XmlDocument::new()?;
        doc.LoadXml(&toast_xml(summary, body, cover.as_deref()).into())?;
        let toast = ToastNotification::CreateToastNotification(&doc)?;
        // The same tag and group replace the toast already up.
        toast.SetTag(&TAG.into())?;
        toast.SetGroup(&GROUP.into())?;

        // A toast that times out would otherwise stay in the notification centre.
        let generation = self.current.fetch_add(1, Ordering::Relaxed) + 1;
        let current = self.current.clone();
        toast.Dismissed(&TypedEventHandler::new(
            move |_, args: windows::core::Ref<'_, ToastDismissedEventArgs>| {
                let timed_out = args.ok()?.Reason()? == ToastDismissalReason::TimedOut;
                if timed_out && current.load(Ordering::Relaxed) == generation {
                    ToastNotificationManager::History()?.RemoveGroupedTagWithId(
                        &TAG.into(),
                        &GROUP.into(),
                        &AUMID.into(),
                    )?;
                }
                Ok(())
            },
        ))?;

        notifier.Show(&toast)?;
        self.shown = Some(toast);
        Ok(())
    }
}

#[cfg(target_os = "windows")]
mod identity {
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RegDeleteTreeW, RegSetKeyValueW,
    };
    use windows::core::{PCWSTR, w};

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    // An unpackaged app's toasts are dropped unless its AppUserModelID is registered here.
    fn key() -> Vec<u16> {
        wide(&format!(
            "Software\\Classes\\AppUserModelId\\{}",
            super::AUMID
        ))
    }

    pub(super) fn register() -> windows::core::Result<()> {
        let key = key();
        let name = wide(rox_core::APP_ID);

        // SAFETY: every pointer is NUL-terminated and outlives the call; the count covers `name`.
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                PCWSTR(key.as_ptr()),
                w!("DisplayName"),
                REG_SZ.0,
                Some(name.as_ptr().cast()),
                (name.len() * 2) as u32,
            )
        }
        .ok()
    }

    pub(super) fn remove() -> windows::core::Result<()> {
        let key = key();

        // SAFETY: the key is NUL-terminated and outlives the call.
        match unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr())) } {
            ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
            status => status.ok(),
        }
    }
}

#[cfg(any(target_os = "windows", test))]
fn toast_xml(summary: &str, body: &str, cover: Option<&str>) -> String {
    // ToastGeneric shows three text lines at most.
    let texts: String = std::iter::once(summary)
        .chain(body.lines().take(2))
        .map(|line| format!("<text>{}</text>", escape_xml(line)))
        .collect();
    let image = cover
        .map(|src| {
            format!(
                r#"<image placement="appLogoOverride" src="{}"/>"#,
                escape_xml(src)
            )
        })
        .unwrap_or_default();

    format!(
        r#"<toast duration="short"><visual><binding template="ToastGeneric">{texts}{image}</binding></visual><audio silent="true"/></toast>"#
    )
}

#[cfg(any(target_os = "windows", test))]
fn escape_xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(title: &str, artist: &str, album: &str) -> NowPlayingMeta {
        NowPlayingMeta {
            title: title.into(),
            artist: artist.into(),
            album: album.into(),
            duration: None,
        }
    }

    #[test]
    fn a_track_reads_title_then_artist_and_album() {
        let notice = Notice::of(&meta("Song", "Artist", "Album"));

        assert_eq!(notice.summary, "Song");
        assert_eq!(notice.body, "Artist\nAlbum");
    }

    #[test]
    fn missing_lines_leave_no_gap() {
        assert_eq!(Notice::of(&meta("Song", "", "Album")).body, "Album");
        assert_eq!(Notice::of(&meta("Song", " ", "")).body, "");
    }

    #[test]
    fn an_untitled_track_still_has_a_summary() {
        assert_eq!(Notice::of(&meta("", "Artist", "")).summary, "rox");
    }

    #[test]
    fn starting_from_stopped_notifies() {
        let mut gate = Announcer::new(None);

        assert!(!gate.due(None, true, false));
        assert!(gate.due(Some(&1), false, true));
    }

    #[test]
    fn a_new_track_while_playing_notifies_once() {
        let mut gate = Announcer::new(None);

        assert!(gate.due(Some(&1), false, true));
        assert!(!gate.due(Some(&1), false, true));
        assert!(gate.due(Some(&2), false, true));
    }

    #[test]
    fn pause_and_resume_stay_quiet() {
        let mut gate = Announcer::new(None);
        gate.due(Some(&1), false, true);

        assert!(!gate.due(Some(&1), false, false));
        assert!(!gate.due(Some(&1), false, true));
    }

    #[test]
    fn a_gap_with_no_audible_track_is_not_a_change() {
        let mut gate = Announcer::new(None);
        gate.due(Some(&1), false, true);

        assert!(!gate.due(None, false, true));
        assert!(!gate.due(Some(&1), false, true));
    }

    #[test]
    fn a_track_skipped_to_while_paused_notifies_when_it_plays() {
        let mut gate = Announcer::new(None);
        gate.due(Some(&1), false, true);

        assert!(!gate.due(Some(&2), false, false));
        assert!(gate.due(Some(&2), false, true));
    }

    #[test]
    fn a_stop_and_replay_of_the_same_track_notifies() {
        let mut gate = Announcer::new(None);
        gate.due(Some(&1), false, true);
        gate.due(None, true, false);

        assert!(gate.due(Some(&1), false, true));
    }

    #[test]
    fn a_new_session_does_not_announce_what_was_already_playing() {
        let mut gate = Announcer::new(Some(1));

        assert!(!gate.due(Some(&1), false, true));
        assert!(gate.due(Some(&2), false, true));
    }

    #[test]
    fn a_toast_escapes_its_text_and_keeps_three_lines() {
        let xml = toast_xml(
            "Rock & <Roll>",
            "Tom \"T\" O'Neil\nAlbum\nExtra",
            Some("file:///C:/a&b.jpg"),
        );

        assert!(xml.contains("<text>Rock &amp; &lt;Roll&gt;</text>"));
        assert!(xml.contains("<text>Tom &quot;T&quot; O&apos;Neil</text><text>Album</text><image"));
        assert!(!xml.contains("Extra"));
        assert!(xml.contains(r#"src="file:///C:/a&amp;b.jpg""#));
        assert!(xml.contains(r#"<audio silent="true"/>"#));
    }

    #[test]
    fn a_toast_without_a_body_or_cover_is_only_its_title() {
        let xml = toast_xml("Song", "", None);

        assert!(xml.contains(r#"<binding template="ToastGeneric"><text>Song</text></binding>"#));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn markup_characters_are_escaped() {
        assert_eq!(escape_markup("Rock & <Roll>"), "Rock &amp; &lt;Roll&gt;");
    }
}
