use gpui::App;
#[cfg(target_os = "linux")]
use gpui::Global;

use crate::integrations::media_controls::NowPlayingMeta;

pub(crate) fn supported() -> bool {
    cfg!(target_os = "linux")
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

#[cfg(target_os = "linux")]
#[derive(Default)]
struct Notifier {
    tx: Option<async_channel::Sender<Push>>,
}

#[cfg(target_os = "linux")]
impl Global for Notifier {}

#[cfg(target_os = "linux")]
enum Push {
    Show(Notice, Option<String>),
    Close,
}

#[cfg(target_os = "linux")]
pub(crate) fn show(notice: Notice, cover: Option<String>, cx: &mut App) {
    if !rox_core::settings::track_notifications() {
        return;
    }

    let tx = match cx.default_global::<Notifier>().tx.clone() {
        Some(tx) => tx,
        None => {
            let (tx, rx) = async_channel::unbounded();
            cx.background_executor().spawn(serve(rx)).detach();
            cx.default_global::<Notifier>().tx = Some(tx.clone());
            tx
        }
    };
    let _ = tx.try_send(Push::Show(notice, cover));
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn show(_notice: Notice, _cover: Option<String>, _cx: &mut App) {}

#[cfg(target_os = "linux")]
pub(crate) fn sync(cx: &mut App) {
    if rox_core::settings::track_notifications() {
        return;
    }

    if let Some(tx) = cx.default_global::<Notifier>().tx.as_ref() {
        let _ = tx.try_send(Push::Close);
    }
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn sync(_cx: &mut App) {}

#[cfg(target_os = "linux")]
const DEST: &str = "org.freedesktop.Notifications";

#[cfg(target_os = "linux")]
const PATH: &str = "/org/freedesktop/Notifications";

#[cfg(target_os = "linux")]
async fn serve(rx: async_channel::Receiver<Push>) {
    let conn = match zbus::Connection::session().await {
        Ok(conn) => conn,
        Err(err) => {
            log::warn!("notifications: no session bus, no track notifications: {err}");
            while rx.recv().await.is_ok() {}
            return;
        }
    };

    let mut shown = 0u32;
    let mut markup = None;
    let mut warned = false;
    while let Ok(push) = rx.recv().await {
        let sent = match push {
            Push::Show(notice, cover) => {
                if markup.is_none() {
                    markup = body_markup(&conn).await;
                }

                let body = match markup {
                    Some(true) => escape_markup(&notice.body),
                    _ => notice.body,
                };
                notify(&conn, shown, &notice.summary, &body, cover.as_deref())
                    .await
                    .map(|id| shown = id)
            }

            Push::Close if shown == 0 => Ok(()),

            Push::Close => {
                let id = std::mem::take(&mut shown);
                conn.call_method(Some(DEST), PATH, Some(DEST), "CloseNotification", &(id,))
                    .await
                    .map(|_| ())
            }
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
async fn body_markup(conn: &zbus::Connection) -> Option<bool> {
    let reply = conn
        .call_method(Some(DEST), PATH, Some(DEST), "GetCapabilities", &())
        .await
        .ok()?;
    let caps = reply.body().deserialize::<Vec<String>>().ok()?;
    Some(caps.iter().any(|cap| cap == "body-markup"))
}

/// A server that reads body markup would take "Rock & Roll" for a broken entity.
#[cfg(target_os = "linux")]
fn escape_markup(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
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

    #[cfg(target_os = "linux")]
    #[test]
    fn markup_characters_are_escaped() {
        assert_eq!(escape_markup("Rock & <Roll>"), "Rock &amp; &lt;Roll&gt;");
    }
}
