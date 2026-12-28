use std::time::Duration;

use gpui::{App, Window};
use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
    SeekDirection,
};

use super::{MediaCommand, NowPlayingMeta, PlayerOptions};
use rox_core::APP_ID;
use rox_library::cue::TrackKey;
use rox_library::text_tags::credit_line;

const SEEK_STEP: f64 = 5.0;

pub(super) struct Controls {
    controls: MediaControls,
}

impl Controls {
    pub(super) fn new(
        window: &Window,
        commands: async_channel::Sender<MediaCommand>,
        _cx: &mut App,
    ) -> Option<Controls> {
        let hwnd = window_hwnd(window);
        // souvlaki's SMTC backend panics without an HWND.
        #[cfg(target_os = "windows")]
        hwnd?;
        // souvlaki's zbus thread unwraps the name request, so a shared name panics with NameTaken.
        let dbus_name = format!("{APP_ID}.instance{}", std::process::id());
        let config = PlatformConfig {
            dbus_name: &dbus_name,
            display_name: "rox",
            hwnd,
        };
        let mut controls = MediaControls::new(config).ok()?;
        controls
            .attach(move |event| {
                if let Some(cmd) = interpret(event) {
                    let _ = commands.try_send(cmd);
                }
            })
            .ok()?;

        Some(Controls { controls })
    }

    pub(super) fn set_metadata(
        &mut self,
        track: Option<(&TrackKey, &NowPlayingMeta)>,
        cover: Option<&str>,
    ) {
        let cover = cover.map(souvlaki_cover_url);
        let artist = track.map(|(_, m)| credit_line(&m.artist));
        let _ = self.controls.set_metadata(match track {
            Some((_, m)) => MediaMetadata {
                title: Some(&m.title),
                artist: artist.as_deref(),
                album: Some(&m.album),
                duration: m.duration,
                cover_url: cover.as_deref(),
            },
            None => MediaMetadata::default(),
        });
    }

    pub(super) fn set_playback(
        &mut self,
        playing: Option<bool>,
        position: Option<Duration>,
        _seeked: bool,
    ) {
        let progress = position.map(MediaPosition);
        let _ = self.controls.set_playback(match playing {
            None => MediaPlayback::Stopped,
            Some(true) => MediaPlayback::Playing { progress },
            Some(false) => MediaPlayback::Paused { progress },
        });
    }

    /// souvlaki 0.8 has no setter for these on Windows or macOS.
    pub(super) fn set_options(&mut self, _options: PlayerOptions) {}
}

fn interpret(event: MediaControlEvent) -> Option<MediaCommand> {
    Some(match event {
        MediaControlEvent::Play => MediaCommand::Play,
        MediaControlEvent::Pause => MediaCommand::Pause,
        MediaControlEvent::Toggle => MediaCommand::Toggle,
        MediaControlEvent::Next => MediaCommand::Next,
        MediaControlEvent::Previous => MediaCommand::Prev,
        MediaControlEvent::Stop => MediaCommand::Stop,
        MediaControlEvent::Seek(dir) => MediaCommand::SeekBy(signed(dir, SEEK_STEP)),
        MediaControlEvent::SeekBy(dir, by) => MediaCommand::SeekBy(signed(dir, by.as_secs_f64())),
        MediaControlEvent::SetPosition(pos) => MediaCommand::SeekTo(pos.0.as_secs_f64()),
        _ => return None,
    })
}

fn signed(dir: SeekDirection, secs: f64) -> f64 {
    match dir {
        SeekDirection::Forward => secs,
        SeekDirection::Backward => -secs,
    }
}

#[cfg(target_os = "windows")]
fn window_hwnd(window: &Window) -> Option<*mut std::ffi::c_void> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    // gpui's inherent window_handle() shadows the trait method.
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get() as *mut std::ffi::c_void),
        _ => None,
    }
}

#[cfg(not(target_os = "windows"))]
fn window_hwnd(_window: &Window) -> Option<*mut std::ffi::c_void> {
    None
}

/// souvlaki's SMTC backend strips `file://` and `GetFileFromPathAsync` rejects `/C:/...`,
/// so it gets the native path.
#[cfg(target_os = "windows")]
fn souvlaki_cover_url(url: &str) -> String {
    let path = url::Url::parse(url)
        .ok()
        .and_then(|u| u.to_file_path().ok());
    match path {
        Some(path) => format!("file://{}", path.display()),
        None => url.to_owned(),
    }
}

#[cfg(not(target_os = "windows"))]
fn souvlaki_cover_url(url: &str) -> String {
    url.to_owned()
}
