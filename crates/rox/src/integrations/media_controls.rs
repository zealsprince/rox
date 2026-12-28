use std::path::Path;
use std::time::{Duration, Instant};

use gpui::{App, AppContext as _, Context, Entity, Subscription, Task, Window};

use crate::integrations::notifications::{self, Announcer, Notice};
use rox_library::cue::TrackKey;
use rox_library::hash::fnv1a;
use rox_panel_api::panel::AppState;
use rox_playback::IcyTitle;
use rox_playback::engine::LoopMode;
use rox_services::player::NowPlaying;

#[cfg(target_os = "linux")]
mod mpris;
#[cfg(target_os = "linux")]
use mpris::Controls;

#[cfg(not(target_os = "linux"))]
mod souvlaki_controls;
#[cfg(not(target_os = "linux"))]
use souvlaki_controls::Controls;

#[cfg(any(target_os = "windows", test))]
mod thumb_bar;

// Some of these only ever come from the MPRIS backend, and only it reads the options.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub enum MediaCommand {
    Toggle,
    Play,
    Pause,
    Next,
    Prev,
    Stop,
    SeekBy(f64),
    SeekTo(f64),
    SetVolume(f64),
    SetRate(f64),
    SetShuffle(bool),
    SetLoop(LoopMode),
    Raise,
    Quit,
}

/// What the bus shows beside the track: the player's settings and what can be asked of rox.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
#[derive(Clone, Copy, PartialEq)]
pub struct PlayerOptions {
    /// rox's own scale: Volume Boost takes it past 1.0. Muted reads as 0.0.
    pub volume: f64,
    /// Track seconds to a played second. A station's is 1.0 whatever the speed is set to.
    pub rate: f64,
    pub shuffle: bool,
    pub loop_mode: LoopMode,
    /// A track is loaded, so play, pause and skip have something to act on.
    pub loaded: bool,
    /// False on a station as well as with nothing loaded.
    pub seekable: bool,
    /// Every window is closed and rox lives on in the tray.
    pub hidden: bool,
}

impl Default for PlayerOptions {
    fn default() -> Self {
        PlayerOptions {
            volume: 1.0,
            rate: 1.0,
            shuffle: false,
            loop_mode: LoopMode::Off,
            loaded: false,
            seekable: false,
            hidden: false,
        }
    }
}

const SEEK_EPSILON: Duration = Duration::from_millis(1000);

pub struct MediaKeys {
    controls: Controls,
    #[cfg(target_os = "windows")]
    buttons: Option<thumb_bar::ThumbBar>,
    events: async_channel::Receiver<MediaCommand>,
    state: Option<bool>,
    force: bool,
    track: Option<TrackKey>,
    meta: Option<NowPlayingMeta>,
    cover: Option<String>,
    /// MPRIS clients extrapolate from the last pushed progress, so a seek has to be pushed.
    pushed_position: Option<Duration>,
    pushed_at: Option<Instant>,
    /// The rate the system's own widget runs the pushed position on at.
    rate: f64,
}

/// Only MPRIS carries a rate. Everywhere else the widget runs on at 1, and a position pushed
/// again when it has drifted is what keeps it right.
fn widget_rate(rate: f64) -> f64 {
    if cfg!(target_os = "linux") { rate } else { 1.0 }
}

pub struct NowPlayingMeta {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: Option<Duration>,
}

impl MediaKeys {
    pub fn new(window: &Window, cx: &mut App) -> Option<MediaKeys> {
        let (sender, events) = async_channel::unbounded();
        #[cfg(target_os = "windows")]
        let buttons = thumb_bar::ThumbBar::new(window, sender.clone(), cx);
        let controls = Controls::new(window, sender, cx)?;

        Some(MediaKeys {
            controls,
            #[cfg(target_os = "windows")]
            buttons,
            events,
            state: None,
            force: false,
            track: None,
            meta: None,
            cover: None,
            pushed_position: None,
            pushed_at: None,
            rate: 1.0,
        })
    }

    pub fn events(&self) -> async_channel::Receiver<MediaCommand> {
        self.events.clone()
    }

    pub fn set_track(&mut self, track: Option<(TrackKey, NowPlayingMeta)>) {
        let (key, meta) = track.unzip();

        // A station's next song, or a track that finished opening, comes in under the same key,
        // and its cover isn't read again.
        if key != self.track {
            self.cover = None;
        }
        (self.track, self.meta) = (key, meta);
        self.emit();
        self.force = true;
    }

    pub fn set_cover(&mut self, url: Option<String>) {
        self.cover = url;
        self.emit();
    }

    fn emit(&mut self) {
        let track = self.track.as_ref().zip(self.meta.as_ref());
        self.controls.set_metadata(track, self.cover.as_deref());
    }

    pub fn set_playing(
        &mut self,
        has_track: bool,
        playing: bool,
        position: Option<Duration>,
        rate: f64,
    ) {
        let state = has_track.then_some(playing);
        let rate = widget_rate(rate);

        // A new rate is pushed like a jump: clients have been running on at the old one.
        let seeked = self.position_jumped(position) || rate != self.rate;
        if !self.force && self.state == state && !seeked {
            return;
        }
        self.force = false;
        self.state = state;
        self.rate = rate;
        self.pushed_position = position;
        self.pushed_at = Some(Instant::now());

        self.controls.set_playback(state, position, seeked);
    }

    /// Pushed on every publish: the backend compares, since a write from the bus can move its
    /// copy ahead of what rox last pushed.
    pub fn set_options(&mut self, options: PlayerOptions) {
        self.controls.set_options(options);
    }

    fn position_jumped(&self, position: Option<Duration>) -> bool {
        let (Some(pos), Some(base), Some(at)) = (position, self.pushed_position, self.pushed_at)
        else {
            return false;
        };
        let advanced = if self.state == Some(true) {
            at.elapsed().mul_f64(self.rate)
        } else {
            Duration::ZERO
        };
        let expected = base + advanced;
        pos.abs_diff(expected) > SEEK_EPSILON
    }
}

/// What a notice announces. A station keeps one key for as long as it plays, so the song its
/// stream names is part of it.
type Heard = (TrackKey, Option<IcyTitle>);

pub struct MediaSession {
    keys: MediaKeys,
    state: AppState,
    track: Option<TrackKey>,
    live_rev: Option<u64>,
    announcer: Announcer<Heard>,
    notice_cover: Option<Option<String>>,
    notice_waiting: Option<(TrackKey, Notice)>,
    _player: Subscription,
    _events: Task<()>,
}

impl MediaSession {
    pub fn new(state: AppState, window: &Window, cx: &mut App) -> Option<Entity<MediaSession>> {
        let keys = MediaKeys::new(window, cx)?;
        let player = state.player.read(cx);
        let current = player
            .now_playing()
            .map(|now| (now.key, player.live_title()));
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
            session.publish(cx);
            session
        }))
    }

    fn apply(&mut self, cmd: MediaCommand, cx: &mut Context<Self>) {
        match cmd {
            // Deferred: reopening from the tray adopts and refreshes this session, which is
            // mid-update here.
            MediaCommand::Raise => return cx.defer(crate::startup::single_instance::raise),

            // The Quit action, so playback and the workspaces are saved as on any other quit.
            MediaCommand::Quit => return cx.dispatch_action(&crate::workspace::Quit),

            _ => {}
        }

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
            MediaCommand::SetVolume(volume) => player.set_volume(volume as f32, cx),
            MediaCommand::SetRate(rate) => player.set_speed(rate as f32, cx),
            MediaCommand::SetShuffle(on) => {
                if player.shuffle() != on {
                    player.toggle_shuffle(cx);
                }
            }

            // The player only cycles Off, All, One, so any mode is at most two steps away.
            MediaCommand::SetLoop(mode) => {
                for _ in 0..2 {
                    if player.loop_mode() == mode {
                        break;
                    }
                    player.cycle_loop(cx);
                }
                cx.notify();
            }

            MediaCommand::Raise | MediaCommand::Quit => {}
        });
    }

    /// For a change the player doesn't notify, such as the last window closing to the tray.
    pub(crate) fn refresh(&mut self, cx: &mut Context<Self>) {
        self.publish(cx);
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
            let track = now
                .as_ref()
                .map(|now| (now.key.clone(), self.now_playing_meta(now, cx)));
            self.keys.set_track(track);

            if moved {
                self.notice_cover = None;
                self.publish_cover(key.clone(), cx);
            }
        }

        let song = self.state.player.read(cx).live_title();
        let heard = key.clone().map(|key| (key, song));
        if self
            .announcer
            .due(heard.as_ref(), live_rev.is_none(), playing)
        {
            self.announce(now.as_ref(), cx);
        }

        let position = now
            .as_ref()
            .map(|now| Duration::from_secs_f64(now.position_secs.max(0.0)));
        let player = self.state.player.read(cx);
        let rate = match now.as_ref() {
            Some(now) if !now.live => f64::from(player.speed()),
            _ => 1.0,
        };
        self.keys
            .set_playing(key.is_some(), playing, position, rate);

        #[cfg(target_os = "windows")]
        if let Some(buttons) = &self.keys.buttons {
            buttons.set_playing(key.is_some().then_some(playing), cx);
        }

        let volume = if player.muted() {
            0.0
        } else {
            f64::from(player.volume())
        };
        self.keys.set_options(PlayerOptions {
            volume,
            rate,
            shuffle: player.shuffle(),
            loop_mode: player.loop_mode(),
            loaded: now.is_some(),
            seekable: now.as_ref().is_some_and(|now| !now.live),
            hidden: crate::integrations::tray::held_state(cx).is_some(),
        });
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
                if let Some(cover) = &cover {
                    prune_now_playing_art(cover);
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

fn cache_now_playing_art(track: &Path, bytes: &[u8], mime: &str) -> Option<String> {
    let dir = rox_core::settings::data_dir().join("nowplaying");
    std::fs::create_dir_all(&dir).ok()?;
    let name = format!(
        "{:016x}.{}",
        fnv1a(track.as_os_str().as_encoded_bytes()),
        mime_ext(mime)
    );
    let file = dir.join(&name);
    std::fs::write(&file, bytes).ok()?;
    url::Url::from_file_path(&file).ok().map(|u| u.to_string())
}

/// Only for the cover of the track that's playing. Skipping quickly has several covers being
/// written at once, and the last to finish can be an earlier track's.
fn prune_now_playing_art(cover: &str) {
    let Some(file) = url::Url::parse(cover)
        .ok()
        .and_then(|url| url.to_file_path().ok())
    else {
        return;
    };

    for entry in file
        .parent()
        .and_then(|dir| std::fs::read_dir(dir).ok())
        .into_iter()
        .flatten()
        .flatten()
    {
        if entry.path() != file {
            let _ = std::fs::remove_file(entry.path());
        }
    }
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
