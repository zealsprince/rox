use std::path::Path;
use std::time::{Duration, Instant};

use gpui::{App, AppContext as _, Context, Entity, Subscription, Task, Window};
use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
    SeekDirection,
};

use crate::integrations::notifications::{self, Announcer, Notice};
use rox_core::APP_ID;
use rox_library::cue::TrackKey;
use rox_library::hash::fnv1a;
use rox_panel_api::panel::AppState;
use rox_services::player::NowPlaying;

pub enum MediaCommand {
    Toggle,
    Play,
    Pause,
    Next,
    Prev,
    Stop,
    SeekBy(f64),
    SeekTo(f64),
}

const SEEK_STEP: f64 = 5.0;

const SEEK_EPSILON: Duration = Duration::from_millis(1000);

pub struct MediaKeys {
    /// Only None while it's dropped, so the drop can hand it to another thread.
    controls: Option<MediaControls>,
    sender: async_channel::Sender<MediaCommand>,
    events: async_channel::Receiver<MediaCommand>,
    state: Option<bool>,
    force: bool,
    meta: Option<NowPlayingMeta>,
    cover: Option<String>,
    /// MPRIS clients extrapolate from the last pushed progress, so a seek has to be pushed.
    pushed_position: Option<Duration>,
    pushed_at: Option<Instant>,
}

impl Drop for MediaKeys {
    fn drop(&mut self) {
        // souvlaki's drop joins its MPRIS thread, which waits out every bus call it's in: quit
        // took 16 s behind a bus answering every 3 s. Joined on a thread of its own, quit goes on
        // and the process ending takes that thread along.
        #[cfg(target_os = "linux")]
        if let Some(controls) = self.controls.take() {
            let _ = std::thread::Builder::new()
                .name("mpris-close".into())
                .spawn(move || drop(controls));
        }
    }
}

pub struct NowPlayingMeta {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: Option<Duration>,
}

impl MediaKeys {
    pub fn new(window: &Window) -> Option<MediaKeys> {
        let hwnd = window_hwnd(window);
        // souvlaki's SMTC backend panics without an HWND.
        #[cfg(target_os = "windows")]
        if hwnd.is_none() {
            return None;
        }
        // souvlaki's zbus thread unwraps the name request, so a shared name panics with NameTaken.
        let dbus_name = format!("{APP_ID}.instance{}", std::process::id());
        let config = PlatformConfig {
            dbus_name: &dbus_name,
            display_name: "rox",
            hwnd,
        };
        let controls = MediaControls::new(config).ok()?;
        let (sender, events) = async_channel::unbounded();
        let mut keys = MediaKeys {
            controls: Some(controls),
            sender,
            events,
            state: None,
            force: false,
            meta: None,
            cover: None,
            pushed_position: None,
            pushed_at: None,
        };

        if !cfg!(target_os = "linux") && !keys.attach() {
            return None;
        }

        Some(keys)
    }

    /// Ends a thread left by a bus that went away. souvlaki's attach won't start a new one while
    /// the old one's panic is still unjoined.
    fn reset(&mut self) {
        if let Some(controls) = self.controls.as_mut() {
            let _ = controls.detach();
        }
    }

    /// souvlaki's MPRIS thread unwraps its connection and panics without a session bus.
    fn attach(&mut self) -> bool {
        let Some(controls) = self.controls.as_mut() else {
            return false;
        };

        let tx = self.sender.clone();
        controls
            .attach(move |event| {
                if let Some(cmd) = interpret(event) {
                    let _ = tx.try_send(cmd);
                }
            })
            .is_ok()
    }

    pub fn events(&self) -> async_channel::Receiver<MediaCommand> {
        self.events.clone()
    }

    pub fn set_track(&mut self, meta: Option<NowPlayingMeta>) {
        self.meta = meta;
        self.cover = None;
        self.emit();
        self.force = true;
    }

    pub fn set_cover(&mut self, url: Option<String>) {
        self.cover = url.map(souvlaki_cover_url);
        self.emit();
    }

    fn emit(&mut self) {
        let Some(controls) = self.controls.as_mut() else {
            return;
        };

        let _ = controls.set_metadata(match &self.meta {
            Some(m) => MediaMetadata {
                title: Some(&m.title),
                artist: Some(&m.artist),
                album: Some(&m.album),
                duration: m.duration,
                cover_url: self.cover.as_deref(),
            },
            None => MediaMetadata::default(),
        });
    }

    pub fn set_playing(&mut self, has_track: bool, playing: bool, position: Option<Duration>) {
        let state = has_track.then_some(playing);

        let seeked = self.position_jumped(position);
        if !self.force && self.state == state && !seeked {
            return;
        }
        self.force = false;
        self.state = state;
        self.pushed_position = position;
        self.pushed_at = Some(Instant::now());
        let progress = position.map(MediaPosition);
        let Some(controls) = self.controls.as_mut() else {
            return;
        };

        let _ = controls.set_playback(match state {
            None => MediaPlayback::Stopped,
            Some(true) => MediaPlayback::Playing { progress },
            Some(false) => MediaPlayback::Paused { progress },
        });
    }

    fn position_jumped(&self, position: Option<Duration>) -> bool {
        let (Some(pos), Some(base), Some(at)) = (position, self.pushed_position, self.pushed_at)
        else {
            return false;
        };
        let advanced = if self.state == Some(true) {
            at.elapsed()
        } else {
            Duration::ZERO
        };
        let expected = base + advanced;
        pos.abs_diff(expected) > SEEK_EPSILON
    }
}

pub struct MediaSession {
    keys: MediaKeys,
    state: AppState,
    track: Option<TrackKey>,
    live_rev: Option<u64>,
    announcer: Announcer<TrackKey>,
    notice_cover: Option<Option<String>>,
    notice_waiting: Option<(TrackKey, Notice)>,
    _player: Subscription,
    _events: Task<()>,
}

impl MediaSession {
    pub fn new(state: AppState, window: &Window, cx: &mut App) -> Option<Entity<MediaSession>> {
        let keys = MediaKeys::new(window)?;
        let current = state.player.read(cx).now_playing().map(|now| now.key);
        Some(cx.new(|cx| {
            let events = keys.events();
            let mut session = MediaSession {
                keys,
                _player: rox_services::player::observe_clock(
                    &state.player,
                    cx,
                    |this: &mut MediaSession, _, cx| this.publish(cx),
                ),
                _events: cx.spawn(async move |this, cx| {
                    while let Ok(cmd) = events.recv().await {
                        let applied = this.update(cx, |this, cx| {
                            this.apply(cmd, cx);
                            this.publish(cx);
                        });
                        if applied.is_err() {
                            break;
                        }
                    }
                }),
                state,
                track: None,
                live_rev: None,
                announcer: Announcer::new(current),
                notice_cover: None,
                notice_waiting: None,
            };
            #[cfg(target_os = "linux")]
            session.attach_when_bus_answers(false, cx);

            session.publish(cx);
            session
        }))
    }

    #[cfg(target_os = "linux")]
    fn attach_when_bus_answers(&self, retried: bool, cx: &mut Context<Self>) {
        use crate::integrations::session_bus::{self, Waiter};

        cx.spawn(async move |this, cx| {
            let executor = cx.background_executor().clone();
            let bus = cx
                .background_executor()
                .spawn(async move { session_bus::connect(&executor).await })
                .await;
            if let Err(err) = bus {
                if retried {
                    log::warn!(
                        "media controls: still no media keys after the session bus appeared: {err}"
                    );
                    return;
                }

                log::warn!("media controls: no session bus, no media keys: {err}");
                cx.update(|cx| {
                    session_bus::when_bus_appears(Waiter::MediaKeys, cx, move |cx| {
                        this.update(cx, |this, cx| this.attach_when_bus_answers(true, cx))
                            .ok();
                    });
                })
                .ok();
                return;
            }

            let weak = this.clone();
            this.update(cx, |this, cx| {
                if !this.keys.attach() {
                    return;
                }

                if retried {
                    log::info!("media controls: the session bus appeared, media keys attached");
                }

                session_bus::when_bus_lost(Waiter::MediaKeys, cx, move |cx| {
                    session_bus::when_bus_returns(Waiter::MediaKeys, cx, move |cx| {
                        weak.update(cx, |this, cx| {
                            this.keys.reset();
                            this.attach_when_bus_answers(true, cx);
                        })
                        .ok();
                    });
                });

                this.track = None;
                this.live_rev = None;
                this.keys.force = true;
                this.publish(cx);
            })
            .ok();
        })
        .detach();
    }

    fn apply(&mut self, cmd: MediaCommand, cx: &mut Context<Self>) {
        self.state.player.update(cx, |player, cx| match cmd {
            MediaCommand::Toggle => player.toggle_pause(),
            MediaCommand::Play => {
                if !player.is_playing() {
                    player.toggle_pause();
                }
            }
            MediaCommand::Pause => {
                if player.is_playing() {
                    player.toggle_pause();
                }
            }
            MediaCommand::Next => player.next(cx),
            MediaCommand::Prev => player.prev(cx),
            MediaCommand::Stop => player.stop(cx),
            MediaCommand::SeekBy(delta) => player.seek_by(delta),
            MediaCommand::SeekTo(secs) => player.seek_to(secs),
        });
    }

    fn publish(&mut self, cx: &mut Context<Self>) {
        let now = self.state.player.read(cx).now_playing();
        let playing = self.state.player.read(cx).is_playing();
        let live_rev = self.state.player.read(cx).title_rev();

        let key = now.as_ref().map(|now| now.key.clone());
        if key != self.track || live_rev != self.live_rev {
            let moved = key != self.track;
            self.track = key.clone();
            self.live_rev = live_rev;
            let meta = now.as_ref().map(|now| self.now_playing_meta(now, cx));
            self.keys.set_track(meta);

            if moved {
                self.notice_cover = None;
                self.publish_cover(key.clone(), cx);
            }
        }

        if self
            .announcer
            .due(key.as_ref(), live_rev.is_none(), playing)
        {
            self.announce(now.as_ref(), cx);
        }

        let position = now
            .as_ref()
            .map(|now| Duration::from_secs_f64(now.position_secs.max(0.0)));
        self.keys.set_playing(key.is_some(), playing, position);
    }

    fn publish_cover(&mut self, track: Option<TrackKey>, cx: &mut Context<Self>) {
        let Some(track) = track else {
            return;
        };
        let remote = !track.is_local();
        let thumbs = remote
            .then(|| self.state.thumbs.read(cx).store_conn())
            .flatten();
        cx.spawn(async move |this, cx| {
            let resolved = track.path.clone();
            let cover = cx
                .background_executor()
                .spawn(async move {
                    let art = match thumbs {
                        Some(thumbs) => {
                            rox_services::sources::art(&thumbs, &resolved.to_string_lossy())
                                .map(|bytes| (bytes, "image/jpeg".to_string()))
                        }
                        None if remote => None,
                        None => rox_library::art::cover_art(&resolved),
                    };
                    art.and_then(|(bytes, mime)| cache_now_playing_art(&resolved, &bytes, &mime))
                })
                .await;
            this.update(cx, |this, cx| {
                if this.track.as_ref() != Some(&track) {
                    return;
                }
                this.keys.set_cover(cover.clone());

                this.notice_cover = Some(cover.clone());
                if let Some((_, notice)) = this.notice_waiting.take_if(|(key, _)| *key == track) {
                    notifications::show(notice, cover, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn announce(&mut self, now: Option<&NowPlaying>, cx: &mut Context<Self>) {
        let Some(now) = now else {
            return;
        };
        if !notifications::wanted(cx) {
            return;
        }

        let notice = Notice::of(&self.now_playing_meta(now, cx));
        match self.notice_cover.clone() {
            Some(cover) => notifications::show(notice, cover, cx),
            None => self.notice_waiting = Some((now.key.clone(), notice)),
        }
    }

    fn now_playing_meta(&self, now: &NowPlaying, cx: &App) -> NowPlayingMeta {
        let player = self.state.player.read(cx);
        let tags = player.live_over(self.state.library.read(cx).meta_for_key(&now.key));
        let title = tags
            .as_ref()
            .map(|m| m.title.clone())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| {
                now.path()
                    .and_then(|path| path.file_stem())
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default()
            });
        NowPlayingMeta {
            title,
            artist: tags.as_ref().map(|m| m.artist.clone()).unwrap_or_default(),
            album: tags.map(|m| m.album).unwrap_or_default(),
            duration: now
                .duration_secs
                .filter(|d| *d > 0.0)
                .map(Duration::from_secs_f64),
        }
        .outbound()
    }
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
fn souvlaki_cover_url(url: String) -> String {
    let path = url::Url::parse(&url)
        .ok()
        .and_then(|u| u.to_file_path().ok());
    match path {
        Some(path) => format!("file://{}", path.display()),
        None => url,
    }
}

#[cfg(not(target_os = "windows"))]
fn souvlaki_cover_url(url: String) -> String {
    url
}

pub fn cache_now_playing_art(track: &Path, bytes: &[u8], mime: &str) -> Option<String> {
    let dir = rox_core::settings::data_dir().join("nowplaying");
    std::fs::create_dir_all(&dir).ok()?;
    let name = format!(
        "{:016x}.{}",
        fnv1a(track.as_os_str().as_encoded_bytes()),
        mime_ext(mime)
    );
    let file = dir.join(&name);
    std::fs::write(&file, bytes).ok()?;
    for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        if entry.path() != file {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    url::Url::from_file_path(&file).ok().map(|u| u.to_string())
}

fn mime_ext(mime: &str) -> &'static str {
    match mime {
        "image/jpeg" | "image/jpg" => "jpg",
        "image/png" => "png",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "image/bmp" => "bmp",
        _ => "img",
    }
}
