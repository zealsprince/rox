use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use gpui::{App, Global, Window};
use zbus::object_server::SignalEmitter;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, Value};

use super::{MediaCommand, NowPlayingMeta, PlayerOptions};
use crate::integrations::session_bus::{self, Waiter};
use rox_core::APP_ID;
use rox_library::cue::TrackKey;
use rox_library::text_tags::list_parts;
use rox_playback::engine::LoopMode;
use rox_playback::pace;

const PATH: &str = "/org/mpris/MediaPlayer2";
const NO_TRACK: &str = "/org/mpris/MediaPlayer2/TrackList/NoTrack";
const TRACK_PREFIX: &str = "/com/zealsprince/rox/track/";

/// The MPRIS service on the shared session bus connection. It's registered once per connection
/// and outlives any one window's media keys, so a survivor window takes over without the name
/// leaving the bus.
struct Service(Arc<Shared>);

impl Global for Service {}

#[derive(Default)]
struct Shared {
    now: Mutex<Now>,
    options: Mutex<PlayerOptions>,
    /// The session lets rox bring its own window forward.
    raises_windows: bool,
    commands: Mutex<Option<async_channel::Sender<MediaCommand>>>,
    /// The serving task for the current connection. None while there's no bus.
    notices: Mutex<Option<async_channel::Sender<Notice>>>,
}

#[derive(Default)]
struct Now {
    meta: Option<Meta>,
    playing: Option<bool>,
    position: Duration,
    at: Option<Instant>,
}

struct Meta {
    track: OwnedObjectPath,
    title: String,
    artist: String,
    album: String,
    length: Option<Duration>,
    cover: Option<String>,
}

enum Notice {
    Metadata,
    Status,
    Seeked(i64),
    Options(Changed),
}

/// Which of the options moved, so only those go out in PropertiesChanged.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Changed {
    volume: bool,
    rate: bool,
    shuffle: bool,
    loop_status: bool,
    loaded: bool,
    seekable: bool,
    hidden: bool,
}

impl Changed {
    fn between(before: &PlayerOptions, after: &PlayerOptions) -> Changed {
        Changed {
            volume: before.volume != after.volume,
            rate: before.rate != after.rate,
            shuffle: before.shuffle != after.shuffle,
            loop_status: before.loop_mode != after.loop_mode,
            loaded: before.loaded != after.loaded,
            seekable: before.seekable != after.seekable,
            hidden: before.hidden != after.hidden,
        }
    }
}

pub(super) struct Controls {
    shared: Arc<Shared>,
    commands: async_channel::Sender<MediaCommand>,
}

impl Drop for Controls {
    fn drop(&mut self) {
        let mut commands = lock(&self.shared.commands);
        if commands
            .as_ref()
            .is_some_and(|tx| tx.same_channel(&self.commands))
        {
            *commands = None;
        }
    }
}

impl Controls {
    pub(super) fn new(
        _window: &Window,
        commands: async_channel::Sender<MediaCommand>,
        cx: &mut App,
    ) -> Option<Controls> {
        let shared = match cx.try_global::<Service>() {
            Some(service) => service.0.clone(),
            None => start(cx),
        };
        *lock(&shared.commands) = Some(commands.clone());

        Some(Controls { shared, commands })
    }

    pub(super) fn set_metadata(
        &mut self,
        track: Option<(&TrackKey, &NowPlayingMeta)>,
        cover: Option<&str>,
    ) {
        lock(&self.shared.now).meta = track.map(|(key, meta)| Meta {
            track: track_path(key),
            title: meta.title.clone(),
            artist: meta.artist.clone(),
            album: meta.album.clone(),
            length: meta.duration,
            cover: cover.map(str::to_owned),
        });
        self.shared.notify(Notice::Metadata);
    }

    pub(super) fn set_playback(
        &mut self,
        playing: Option<bool>,
        position: Option<Duration>,
        seeked: bool,
    ) {
        let position = position.unwrap_or_default();
        let moved = {
            let mut now = lock(&self.shared.now);
            let moved = now.playing != playing;
            now.playing = playing;
            now.position = position;
            now.at = Some(Instant::now());
            moved
        };

        // Clients run Position on from the last read at the playback rate, so a push that only
        // moves the position needs no signal. A jump goes out as Seeked.
        if moved {
            self.shared.notify(Notice::Status);
        }
        if seeked {
            self.shared.notify(Notice::Seeked(micros(position)));
        }
    }

    pub(super) fn set_options(&mut self, options: PlayerOptions) {
        self.shared.set_options(options);
    }
}

impl Shared {
    fn notify(&self, notice: Notice) {
        if let Some(tx) = lock(&self.notices).as_ref() {
            let _ = tx.try_send(notice);
        }
    }

    /// Hidden to the tray, Raise opens a window again, which every compositor shows.
    fn can_raise(&self) -> bool {
        self.raises_windows || lock(&self.options).hidden
    }

    fn set_options(&self, options: PlayerOptions) {
        let before = std::mem::replace(&mut *lock(&self.options), options);
        let changed = Changed::between(&before, &options);
        if changed != Changed::default() {
            self.notify(Notice::Options(changed));
        }
    }

    fn command(&self, cmd: MediaCommand) {
        if let Some(tx) = lock(&self.commands).as_ref() {
            let _ = tx.try_send(cmd);
        }
    }
}

/// A poisoned lock still holds plain values that are fine to read, and a bus thread mustn't panic.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn start(cx: &mut App) -> Arc<Shared> {
    let shared = Arc::new(Shared {
        raises_windows: raises_windows(cx),
        ..Shared::default()
    });
    cx.set_global(Service(shared.clone()));

    let on_bus = {
        let shared = shared.clone();
        move |conn: zbus::Connection, cx: &mut App| {
            let (tx, rx) = async_channel::unbounded();

            // Replacing the sender ends the task serving the connection before.
            *lock(&shared.notices) = Some(tx);
            cx.background_executor()
                .spawn(serve(conn, shared.clone(), rx))
                .detach();
        }
    };
    let on_lost = {
        let shared = shared.clone();
        move |_: &mut App| *lock(&shared.notices) = None
    };
    session_bus::attach(Waiter::MediaKeys, cx, on_bus, on_lost);

    shared
}

/// gpui's X11 activate sends _NET_ACTIVE_WINDOW. On Wayland it asks for an activation token of
/// its own with no input behind it. In a private `kwin_wayland --virtual` (KWin 6.6.6) that
/// still moved focus to rox from another app's window. Headless sway 1.12 turned it down: the
/// window stayed put and wasn't marked urgent. Other Wayland compositors are untested.
fn raises_windows(cx: &App) -> bool {
    cx.compositor_name() == "X11" || on_kde(std::env::var("XDG_CURRENT_DESKTOP").ok().as_deref())
}

/// XDG_CURRENT_DESKTOP is a colon-separated list, and Plasma puts KDE in it.
fn on_kde(desktop: Option<&str>) -> bool {
    desktop.is_some_and(|names| {
        names
            .split(':')
            .any(|name| name.eq_ignore_ascii_case("KDE"))
    })
}

/// The plain name scripts and desktop settings key on.
fn bus_name() -> String {
    format!("org.mpris.MediaPlayer2.{APP_ID}")
}

/// A second instance on another data folder takes this one and shows up as a second player.
/// Clients such as playerctl group it under the plain name.
fn instance_name() -> String {
    format!("{}.instance{}", bus_name(), std::process::id())
}

/// Serves until the connection fails or a new one replaces it.
async fn serve(
    conn: zbus::Connection,
    shared: Arc<Shared>,
    notices: async_channel::Receiver<Notice>,
) {
    if let Err(err) = register(&conn, &shared).await {
        log::warn!("media keys: no MPRIS player: {err}");

        // The connection is shared and stays, so the objects mustn't.
        let server = conn.object_server();
        let _ = server.remove::<Root, _>(PATH).await;
        let _ = server.remove::<Player, _>(PATH).await;
        return;
    }

    while let Ok(notice) = notices.recv().await {
        if let Err(err) = emit(&conn, notice).await {
            log::debug!("media keys: signal not sent: {err}");
            return;
        }
    }
}

async fn register(conn: &zbus::Connection, shared: &Arc<Shared>) -> zbus::Result<()> {
    let server = conn.object_server();
    server
        .at(
            PATH,
            Root {
                shared: shared.clone(),
            },
        )
        .await?;
    server
        .at(
            PATH,
            Player {
                shared: shared.clone(),
            },
        )
        .await?;

    let flags = zbus::fdo::RequestNameFlags::DoNotQueue;
    match conn.request_name_with_flags(bus_name(), flags.into()).await {
        Ok(_) => Ok(()),

        Err(zbus::Error::NameTaken) => {
            let name = instance_name();
            log::info!("media keys: {} is taken, serving as {name}", bus_name());
            conn.request_name_with_flags(name, flags.into()).await?;
            Ok(())
        }

        Err(err) => Err(err),
    }
}

async fn emit(conn: &zbus::Connection, notice: Notice) -> zbus::Result<()> {
    let player = conn.object_server().interface::<_, Player>(PATH).await?;
    let emitter = player.signal_emitter();

    match notice {
        Notice::Metadata => player.get().await.metadata_changed(emitter).await,
        Notice::Status => player.get().await.playback_status_changed(emitter).await,
        Notice::Seeked(position) => Player::seeked(emitter, position).await,
        Notice::Options(changed) => {
            let player = player.get().await;
            if changed.volume {
                player.volume_changed(emitter).await?;
            }
            if changed.rate {
                player.rate_changed(emitter).await?;
            }
            if changed.shuffle {
                player.shuffle_changed(emitter).await?;
            }
            if changed.loop_status {
                player.loop_status_changed(emitter).await?;
            }
            if changed.loaded {
                player.can_play_changed(emitter).await?;
                player.can_pause_changed(emitter).await?;
                player.can_go_next_changed(emitter).await?;
                player.can_go_previous_changed(emitter).await?;
            }
            if changed.seekable {
                player.can_seek_changed(emitter).await?;
            }
            if changed.hidden {
                let root = conn.object_server().interface::<_, Root>(PATH).await?;
                root.get()
                    .await
                    .can_raise_changed(root.signal_emitter())
                    .await?;
            }
            Ok(())
        }
    }
}

fn micros(d: Duration) -> i64 {
    i64::try_from(d.as_micros()).unwrap_or(i64::MAX)
}

fn track_path(key: &TrackKey) -> OwnedObjectPath {
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    let path = format!("{TRACK_PREFIX}{:016x}", hasher.finish());
    OwnedObjectPath::try_from(path).unwrap_or_else(|_| no_track())
}

fn no_track() -> OwnedObjectPath {
    OwnedObjectPath::from(ObjectPath::from_static_str_unchecked(NO_TRACK))
}

fn loop_status(mode: LoopMode) -> &'static str {
    match mode {
        LoopMode::Off => "None",
        LoopMode::One => "Track",
        LoopMode::All => "Playlist",
    }
}

fn loop_mode(status: &str) -> Option<LoopMode> {
    match status {
        "None" => Some(LoopMode::Off),
        "Track" => Some(LoopMode::One),
        "Playlist" => Some(LoopMode::All),
        _ => None,
    }
}

fn status(playing: Option<bool>) -> &'static str {
    match playing {
        None => "Stopped",
        Some(true) => "Playing",
        Some(false) => "Paused",
    }
}

/// Where playback is at `at`, run on from the last push at `rate` while playing.
fn position(now: &Now, rate: f64, at: Instant) -> Duration {
    if now.playing.is_none() {
        return Duration::ZERO;
    }

    let ran = match (now.playing, now.at) {
        (Some(true), Some(pushed)) => at.saturating_duration_since(pushed).mul_f64(rate),
        _ => Duration::ZERO,
    };
    let position = now.position + ran;
    match now.meta.as_ref().and_then(|meta| meta.length) {
        Some(length) => position.min(length),
        None => position,
    }
}

fn metadata(meta: Option<&Meta>) -> HashMap<String, Value<'static>> {
    let mut dict = HashMap::new();
    let Some(meta) = meta else {
        dict.insert("mpris:trackid".into(), Value::from(no_track()));
        return dict;
    };

    dict.insert("mpris:trackid".into(), Value::from(meta.track.clone()));
    if let Some(length) = meta.length {
        dict.insert("mpris:length".into(), Value::from(micros(length)));
    }
    if let Some(cover) = &meta.cover {
        dict.insert("mpris:artUrl".into(), Value::from(cover.clone()));
    }
    dict.insert("xesam:title".into(), Value::from(meta.title.clone()));
    let artists: Vec<String> = match meta.artist.contains(';') {
        true => list_parts(&meta.artist)
            .into_iter()
            .map(str::to_string)
            .collect(),
        false => vec![meta.artist.clone()],
    };
    dict.insert("xesam:artist".into(), Value::from(artists));
    dict.insert("xesam:album".into(), Value::from(meta.album.clone()));
    dict
}

struct Root {
    shared: Arc<Shared>,
}

#[zbus::interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    /// The spec has Raise do nothing while CanRaise is false.
    fn raise(&self) {
        if self.shared.can_raise() {
            self.shared.command(MediaCommand::Raise);
        }
    }

    fn quit(&self) {
        self.shared.command(MediaCommand::Quit);
    }

    #[zbus(property)]
    fn can_quit(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn can_raise(&self) -> bool {
        self.shared.can_raise()
    }

    #[zbus(property)]
    fn has_track_list(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn identity(&self) -> &str {
        APP_ID
    }

    #[zbus(property)]
    fn supported_uri_schemes(&self) -> Vec<String> {
        Vec::new()
    }

    #[zbus(property)]
    fn supported_mime_types(&self) -> Vec<String> {
        Vec::new()
    }
}

struct Player {
    shared: Arc<Shared>,
}

#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    fn next(&self) {
        self.shared.command(MediaCommand::Next);
    }

    fn previous(&self) {
        self.shared.command(MediaCommand::Prev);
    }

    fn pause(&self) {
        self.shared.command(MediaCommand::Pause);
    }

    fn play_pause(&self) {
        self.shared.command(MediaCommand::Toggle);
    }

    fn stop(&self) {
        self.shared.command(MediaCommand::Stop);
    }

    fn play(&self) {
        self.shared.command(MediaCommand::Play);
    }

    /// The spec has Seek and SetPosition do nothing while CanSeek is false. On a station that
    /// gives up stepping through the time-shift buffer from the bus.
    fn seek(&self, offset: i64) {
        if !lock(&self.shared.options).seekable {
            return;
        }
        self.shared
            .command(MediaCommand::SeekBy(offset as f64 / 1_000_000.0));
    }

    /// The spec ignores a stale track id, a negative position and one past the end.
    fn set_position(&self, track_id: ObjectPath<'_>, position: i64) {
        let Ok(position) = u64::try_from(position) else {
            return;
        };
        let position = Duration::from_micros(position);
        if !lock(&self.shared.options).seekable {
            return;
        }

        {
            let now = lock(&self.shared.now);
            let Some(meta) = now.meta.as_ref() else {
                return;
            };
            if *meta.track != track_id || meta.length.is_some_and(|length| position > length) {
                return;
            }
        }

        self.shared
            .command(MediaCommand::SeekTo(position.as_secs_f64()));
    }

    fn open_uri(&self, _uri: String) {}

    #[zbus(signal)]
    async fn seeked(emitter: &SignalEmitter<'_>, position: i64) -> zbus::Result<()>;

    #[zbus(property)]
    fn playback_status(&self) -> &'static str {
        status(lock(&self.shared.now).playing)
    }

    #[zbus(property)]
    fn rate(&self) -> f64 {
        lock(&self.shared.options).rate
    }

    /// Zero is a pause, as the spec asks, and a rate outside the range lands on its nearest end.
    #[zbus(property)]
    fn set_rate(&self, rate: f64) -> zbus::fdo::Result<()> {
        if !rate.is_finite() {
            return Err(zbus::fdo::Error::InvalidArgs(format!("rate {rate}")));
        }
        if rate == 0.0 {
            self.shared.command(MediaCommand::Pause);
            return Ok(());
        }
        let rate = pace::clamp_speed(rate);

        // As with the volume, the copy moves first so the signal carries the new value.
        lock(&self.shared.options).rate = rate;
        self.shared.command(MediaCommand::SetRate(rate));
        Ok(())
    }

    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, Value<'static>> {
        metadata(lock(&self.shared.now).meta.as_ref())
    }

    #[zbus(property)]
    fn volume(&self) -> f64 {
        lock(&self.shared.options).volume
    }

    /// A negative volume reads as 0.0, as the spec asks, and one past Volume Boost's ceiling
    /// as the ceiling, as rox's own setter does.
    #[zbus(property)]
    fn set_volume(&self, volume: f64) -> zbus::fdo::Result<()> {
        if !volume.is_finite() {
            return Err(zbus::fdo::Error::InvalidArgs(format!("volume {volume}")));
        }
        let volume = f64::from((volume as f32).clamp(0.0, rox_core::settings::volume_ceiling()));

        // zbus sends PropertiesChanged as soon as this returns, before rox has applied the write,
        // so the copy moves first and the signal carries the new value.
        lock(&self.shared.options).volume = volume;
        self.shared.command(MediaCommand::SetVolume(volume));
        Ok(())
    }

    #[zbus(property)]
    fn shuffle(&self) -> bool {
        lock(&self.shared.options).shuffle
    }

    /// Turning shuffle on uses the shuffle mode chosen in rox.
    #[zbus(property)]
    fn set_shuffle(&self, on: bool) {
        lock(&self.shared.options).shuffle = on;
        self.shared.command(MediaCommand::SetShuffle(on));
    }

    #[zbus(property)]
    fn loop_status(&self) -> &'static str {
        loop_status(lock(&self.shared.options).loop_mode)
    }

    #[zbus(property)]
    fn set_loop_status(&self, status: String) -> zbus::fdo::Result<()> {
        let mode = loop_mode(&status)
            .ok_or_else(|| zbus::fdo::Error::InvalidArgs(format!("loop status {status}")))?;
        lock(&self.shared.options).loop_mode = mode;
        self.shared.command(MediaCommand::SetLoop(mode));
        Ok(())
    }

    #[zbus(property(emits_changed_signal = "false"))]
    fn position(&self) -> i64 {
        let rate = lock(&self.shared.options).rate;
        micros(position(&lock(&self.shared.now), rate, Instant::now()))
    }

    #[zbus(property)]
    fn minimum_rate(&self) -> f64 {
        pace::SPEED_MIN
    }

    #[zbus(property)]
    fn maximum_rate(&self) -> f64 {
        pace::SPEED_MAX
    }

    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        lock(&self.shared.options).loaded
    }

    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        lock(&self.shared.options).loaded
    }

    #[zbus(property)]
    fn can_play(&self) -> bool {
        lock(&self.shared.options).loaded
    }

    #[zbus(property)]
    fn can_pause(&self) -> bool {
        lock(&self.shared.options).loaded
    }

    #[zbus(property)]
    fn can_seek(&self) -> bool {
        lock(&self.shared.options).seekable
    }

    /// False tells clients nothing here can be set or called, Volume and Shuffle included, so
    /// it stays true with nothing loaded.
    #[zbus(property)]
    fn can_control(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::pin::Pin;
    use std::process::{Child, Command, Stdio};
    use std::task::Poll;

    use zbus::export::futures_core::Stream;
    use zbus::zvariant::OwnedValue;

    fn key(path: &str) -> TrackKey {
        TrackKey::from(PathBuf::from(path))
    }

    fn meta(length: Option<u64>) -> NowPlayingMeta {
        NowPlayingMeta {
            title: "Song".into(),
            artist: "Band".into(),
            album: "Record".into(),
            duration: length.map(Duration::from_secs),
        }
    }

    fn now(playing: Option<bool>, position: u64, length: Option<u64>, at: Instant) -> Now {
        Now {
            meta: Some(Meta {
                track: track_path(&key("/music/a.flac")),
                title: String::new(),
                artist: String::new(),
                album: String::new(),
                length: length.map(Duration::from_secs),
                cover: None,
            }),
            playing,
            position: Duration::from_secs(position),
            at: Some(at),
        }
    }

    #[test]
    fn status_strings_follow_the_spec() {
        assert_eq!(status(None), "Stopped");
        assert_eq!(status(Some(true)), "Playing");
        assert_eq!(status(Some(false)), "Paused");
    }

    #[test]
    fn loop_status_names_every_repeat_mode_and_reads_back() {
        for (mode, name) in [
            (LoopMode::Off, "None"),
            (LoopMode::One, "Track"),
            (LoopMode::All, "Playlist"),
        ] {
            assert_eq!(loop_status(mode), name);
            assert!(loop_mode(name) == Some(mode), "{name}");
        }
        assert!(loop_mode("playlist").is_none());
        assert!(loop_mode("").is_none());
    }

    #[test]
    fn position_is_in_microseconds_and_runs_on_only_while_playing() {
        let pushed = Instant::now();
        let later = pushed + Duration::from_millis(1500);

        let playing = now(Some(true), 30, None, pushed);
        assert_eq!(micros(position(&playing, 1.0, pushed)), 30_000_000);
        assert_eq!(micros(position(&playing, 1.0, later)), 31_500_000);
        assert_eq!(micros(position(&playing, 2.0, later)), 33_000_000);
        assert_eq!(micros(position(&playing, 0.5, later)), 30_750_000);

        let paused = now(Some(false), 30, None, pushed);
        assert_eq!(micros(position(&paused, 2.0, later)), 30_000_000);

        let stopped = now(None, 30, None, pushed);
        assert_eq!(micros(position(&stopped, 1.0, later)), 0);
    }

    #[test]
    fn position_stops_at_the_track_length() {
        let pushed = Instant::now();
        let playing = now(Some(true), 179, Some(180), pushed);
        assert_eq!(
            micros(position(&playing, 1.0, pushed + Duration::from_secs(5))),
            180_000_000
        );
    }

    #[test]
    fn track_ids_are_object_paths_stable_per_track() {
        let a = track_path(&key("/music/a.flac"));
        assert!(a.as_str().starts_with(TRACK_PREFIX));
        assert_eq!(a, track_path(&key("/music/a.flac")));
        assert_ne!(a, track_path(&key("/music/b.flac")));

        let mut sub = key("/music/a.cue");
        sub.sub = 2;
        assert_ne!(track_path(&key("/music/a.cue")), track_path(&sub));
        assert_eq!(no_track().as_str(), NO_TRACK);
    }

    #[test]
    fn metadata_carries_the_mpris_and_xesam_fields() {
        let track = track_path(&key("/music/a.flac"));
        let meta = Meta {
            track: track.clone(),
            title: "Song".into(),
            artist: "Band".into(),
            album: "Record".into(),
            length: Some(Duration::from_millis(183_500)),
            cover: Some("file:///covers/a.jpg".into()),
        };
        let dict = metadata(Some(&meta));

        assert_eq!(dict["mpris:trackid"], Value::from(track));
        assert_eq!(dict["mpris:length"], Value::from(183_500_000i64));
        assert_eq!(dict["mpris:artUrl"], Value::from("file:///covers/a.jpg"));
        assert_eq!(dict["xesam:title"], Value::from("Song"));
        assert_eq!(dict["xesam:artist"], Value::from(vec!["Band".to_string()]));
        assert_eq!(dict["xesam:album"], Value::from("Record"));
        assert_eq!(dict.len(), 6);
    }

    #[test]
    fn metadata_leaves_out_what_it_does_not_know() {
        let meta = Meta {
            track: track_path(&key("/radio/stream")),
            title: "Live".into(),
            artist: String::new(),
            album: String::new(),
            length: None,
            cover: None,
        };
        let dict = metadata(Some(&meta));
        assert!(!dict.contains_key("mpris:length"));
        assert!(!dict.contains_key("mpris:artUrl"));

        let empty = metadata(None);
        assert_eq!(empty.len(), 1);
        assert_eq!(empty["mpris:trackid"], Value::from(no_track()));
    }

    fn controls() -> (Controls, async_channel::Receiver<MediaCommand>) {
        controls_raising(true)
    }

    fn controls_raising(raises_windows: bool) -> (Controls, async_channel::Receiver<MediaCommand>) {
        let (tx, rx) = async_channel::unbounded();
        let shared = Arc::new(Shared {
            raises_windows,
            ..Shared::default()
        });
        *lock(&shared.commands) = Some(tx.clone());
        (
            Controls {
                shared,
                commands: tx,
            },
            rx,
        )
    }

    #[test]
    fn pushes_with_no_bus_only_keep_the_state() {
        let (mut controls, _rx) = controls();
        let key = key("/music/a.flac");
        controls.set_metadata(Some((&key, &meta(Some(200)))), None);
        controls.set_playback(Some(true), Some(Duration::from_secs(3)), true);

        let now = lock(&controls.shared.now);
        assert_eq!(now.playing, Some(true));
        assert_eq!(now.position, Duration::from_secs(3));
        assert!(now.meta.is_some());
    }

    #[test]
    fn a_dropped_window_lets_go_of_the_commands_only_if_still_its_own() {
        let (old, _rx) = controls();
        let shared = old.shared.clone();
        let (newer, _) = async_channel::unbounded();
        *lock(&shared.commands) = Some(newer.clone());

        drop(old);
        assert!(
            lock(&shared.commands)
                .as_ref()
                .is_some_and(|tx| tx.same_channel(&newer))
        );
    }

    // ── Private bus ──
    //
    // These start their own dbus-daemon on a socket in a scratch folder, so they need the binary
    // on PATH and never see the desktop's bus.

    struct Bus {
        daemon: Child,
        address: String,
        _dir: tempfile::TempDir,
    }

    impl Bus {
        fn start() -> Bus {
            let dir = tempfile::tempdir().expect("scratch folder");
            let socket = dir.path().join("bus");
            let config = dir.path().join("bus.conf");
            std::fs::write(
                &config,
                format!(
                    "<!DOCTYPE busconfig PUBLIC \"-//freedesktop//DTD D-Bus Bus Configuration \
                     1.0//EN\" \"http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd\">\
                     <busconfig><type>session</type><listen>unix:path={}</listen>\
                     <auth>EXTERNAL</auth><policy context=\"default\">\
                     <allow send_destination=\"*\" eavesdrop=\"true\"/>\
                     <allow eavesdrop=\"true\"/><allow own=\"*\"/></policy></busconfig>",
                    socket.display()
                ),
            )
            .expect("bus config");

            let daemon = Command::new("dbus-daemon")
                .arg(format!("--config-file={}", config.display()))
                .arg("--nofork")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .spawn()
                .expect("dbus-daemon on PATH");

            let deadline = Instant::now() + Duration::from_secs(5);
            while !socket.exists() {
                assert!(Instant::now() < deadline, "dbus-daemon made no socket");
                std::thread::sleep(Duration::from_millis(20));
            }

            Bus {
                daemon,
                address: format!("unix:path={}", socket.display()),
                _dir: dir,
            }
        }

        fn connect(&self) -> zbus::Connection {
            async_io::block_on(async {
                zbus::connection::Builder::address(self.address.as_str())?
                    .method_timeout(Duration::from_secs(5))
                    .build()
                    .await
            })
            .expect("a connection to the private bus")
        }

        fn kill(&mut self) {
            let _ = self.daemon.kill();
            let _ = self.daemon.wait();
        }
    }

    impl Drop for Bus {
        fn drop(&mut self) {
            self.kill();
        }
    }

    struct Served {
        controls: Controls,
        commands: async_channel::Receiver<MediaCommand>,
        done: std::sync::mpsc::Receiver<()>,
        unique: String,
    }

    fn serve_on(bus: &Bus) -> Served {
        serve_raising(bus, true)
    }

    fn serve_raising(bus: &Bus, raises_windows: bool) -> Served {
        let (controls, commands) = controls_raising(raises_windows);
        let (tx, rx) = async_channel::unbounded();
        *lock(&controls.shared.notices) = Some(tx);

        let conn = bus.connect();
        let unique = conn.unique_name().expect("a unique name").to_string();
        let shared = controls.shared.clone();
        let (finished, done) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            async_io::block_on(serve(conn, shared, rx));
            let _ = finished.send(());
        });

        Served {
            controls,
            commands,
            done,
            unique,
        }
    }

    async fn within<T>(secs: u64, work: impl std::future::Future<Output = T>) -> Option<T> {
        let mut work = std::pin::pin!(work);
        let mut timer = async_io::Timer::after(Duration::from_secs(secs));
        std::future::poll_fn(|cx| {
            if let Poll::Ready(out) = work.as_mut().poll(cx) {
                return Poll::Ready(Some(out));
            }
            if Pin::new(&mut timer).poll(cx).is_ready() {
                return Poll::Ready(None);
            }
            Poll::Pending
        })
        .await
    }

    async fn next(stream: &mut zbus::MessageStream) -> zbus::Message {
        let message = within(
            5,
            std::future::poll_fn(|cx| Pin::new(&mut *stream).poll_next(cx)),
        );
        match message.await {
            Some(Some(Ok(message))) => message,
            other => panic!("no signal: {:?}", other.map(|m| m.map(|r| r.is_ok()))),
        }
    }

    async fn wait_for_owner(client: &zbus::Connection, name: &str) {
        let dbus = zbus::fdo::DBusProxy::new(client).await.expect("bus proxy");
        let name = zbus::names::BusName::try_from(name.to_owned()).expect("a bus name");
        let deadline = Instant::now() + Duration::from_secs(5);
        while !dbus
            .name_has_owner(name.clone())
            .await
            .expect("NameHasOwner")
        {
            assert!(Instant::now() < deadline, "{name} never showed up");
            async_io::Timer::after(Duration::from_millis(20)).await;
        }
    }

    async fn call(
        client: &zbus::Connection,
        name: &str,
        iface: &str,
        method: &str,
        body: &(impl serde::Serialize + zbus::zvariant::DynamicType),
    ) -> zbus::Result<zbus::Message> {
        client
            .call_method(Some(name), PATH, Some(iface), method, body)
            .await
    }

    fn describe(cmd: MediaCommand) -> String {
        match cmd {
            MediaCommand::Toggle => "toggle".into(),
            MediaCommand::Play => "play".into(),
            MediaCommand::Pause => "pause".into(),
            MediaCommand::Next => "next".into(),
            MediaCommand::Prev => "prev".into(),
            MediaCommand::Stop => "stop".into(),
            MediaCommand::SeekBy(secs) => format!("seek-by {secs}"),
            MediaCommand::SeekTo(secs) => format!("seek-to {secs}"),
            MediaCommand::SetVolume(volume) => format!("volume {volume}"),
            MediaCommand::SetRate(rate) => format!("rate {rate}"),
            MediaCommand::SetShuffle(on) => format!("shuffle {on}"),
            MediaCommand::SetLoop(mode) => format!("loop {}", loop_status(mode)),
            MediaCommand::Raise => "raise".into(),
            MediaCommand::Quit => "quit".into(),
        }
    }

    fn at_volume(volume: f64) -> PlayerOptions {
        PlayerOptions {
            volume,
            ..PlayerOptions::default()
        }
    }

    fn drain(commands: &async_channel::Receiver<MediaCommand>) -> Vec<String> {
        std::iter::from_fn(|| commands.try_recv().ok())
            .map(describe)
            .collect()
    }

    async fn signals(client: &zbus::Connection) -> zbus::MessageStream {
        let rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .path(PATH)
            .expect("path")
            .build();
        zbus::MessageStream::for_match_rule(rule, client, None)
            .await
            .expect("signal stream")
    }

    /// The properties in the next PropertiesChanged, keyed by name.
    async fn changed(stream: &mut zbus::MessageStream) -> HashMap<String, OwnedValue> {
        changed_on(stream, PLAYER).await
    }

    async fn changed_on(
        stream: &mut zbus::MessageStream,
        interface: &str,
    ) -> HashMap<String, OwnedValue> {
        let message = next(stream).await;
        assert_eq!(
            message.header().member().unwrap().as_str(),
            "PropertiesChanged"
        );
        let (iface, props, _): (String, HashMap<String, OwnedValue>, Vec<String>) = message
            .body()
            .deserialize()
            .expect("PropertiesChanged body");
        assert_eq!(iface, interface);
        props
    }

    /// A metadata push as a marker: when it's the next signal, nothing went out before it.
    async fn nothing_else(controls: &mut Controls, stream: &mut zbus::MessageStream) {
        controls.set_metadata(None, None);
        let props = changed(stream).await;
        assert_eq!(props.keys().collect::<Vec<_>>(), ["Metadata"]);
    }

    fn properties(client: &zbus::Connection, name: &str) -> zbus::fdo::PropertiesProxy<'static> {
        async_io::block_on(
            zbus::fdo::PropertiesProxy::builder(client)
                .destination(name.to_owned())
                .expect("destination")
                .path(PATH)
                .expect("path")
                .build(),
        )
        .expect("properties proxy")
    }

    async fn get(props: &zbus::fdo::PropertiesProxy<'_>, key: &str) -> OwnedValue {
        props
            .get(
                zbus::names::InterfaceName::from_static_str_unchecked(PLAYER),
                key,
            )
            .await
            .expect(key)
    }

    async fn set(
        props: &zbus::fdo::PropertiesProxy<'_>,
        key: &str,
        value: Value<'_>,
    ) -> zbus::fdo::Result<()> {
        props
            .set(
                zbus::names::InterfaceName::from_static_str_unchecked(PLAYER),
                key,
                value,
            )
            .await
    }

    const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
    const ROOT: &str = "org.mpris.MediaPlayer2";

    #[test]
    #[ignore = "starts a dbus-daemon"]
    fn serves_every_method_property_and_signal() {
        let bus = Bus::start();
        let Served {
            mut controls,
            commands,
            done: _done,
            unique: _,
        } = serve_on(&bus);
        *lock(&controls.shared.options) = PlayerOptions {
            loaded: true,
            seekable: true,
            ..PlayerOptions::default()
        };
        let client = bus.connect();
        let name = bus_name();

        async_io::block_on(async {
            wait_for_owner(&client, &name).await;

            let rule = zbus::MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .path(PATH)
                .expect("path")
                .build();
            let mut signals = zbus::MessageStream::for_match_rule(rule, &client, None)
                .await
                .expect("signal stream");

            let track = key("/music/a.flac");
            controls.set_metadata(Some((&track, &meta(Some(200)))), Some("file:///c.jpg"));
            controls.set_playback(Some(true), Some(Duration::from_secs(30)), true);

            let changed = next(&mut signals).await;
            assert_eq!(
                changed.header().member().unwrap().as_str(),
                "PropertiesChanged"
            );
            let (iface, props, _): (String, HashMap<String, OwnedValue>, Vec<String>) = changed
                .body()
                .deserialize()
                .expect("PropertiesChanged body");
            assert_eq!(iface, PLAYER);
            assert!(props.contains_key("Metadata"));

            let changed = next(&mut signals).await;
            let (_, props, _): (String, HashMap<String, OwnedValue>, Vec<String>) = changed
                .body()
                .deserialize()
                .expect("PropertiesChanged body");
            assert_eq!(
                props["PlaybackStatus"],
                OwnedValue::from(zbus::zvariant::Str::from("Playing"))
            );

            let seeked = next(&mut signals).await;
            assert_eq!(seeked.header().member().unwrap().as_str(), "Seeked");
            assert_eq!(
                seeked.body().deserialize::<i64>().expect("Seeked body"),
                30_000_000
            );

            let props = zbus::fdo::PropertiesProxy::builder(&client)
                .destination(name.as_str())
                .expect("destination")
                .path(PATH)
                .expect("path")
                .build()
                .await
                .expect("properties proxy");

            let player = props
                .get_all(zbus::names::InterfaceName::from_static_str_unchecked(
                    PLAYER,
                ))
                .await
                .expect("player properties");
            let text = |key: &str| String::try_from(player[key].try_clone().unwrap()).unwrap();
            let flag = |key: &str| bool::try_from(&player[key]).unwrap();
            let number = |key: &str| f64::try_from(&player[key]).unwrap();
            assert_eq!(text("PlaybackStatus"), "Playing");
            for key in [
                "CanGoNext",
                "CanGoPrevious",
                "CanPlay",
                "CanPause",
                "CanSeek",
                "CanControl",
            ] {
                assert!(flag(key), "{key}");
            }
            for key in ["Rate", "Volume"] {
                assert_eq!(number(key), 1.0, "{key}");
            }
            assert_eq!(number("MinimumRate"), 0.5);
            assert_eq!(number("MaximumRate"), 2.0);
            let position = i64::try_from(&player["Position"]).unwrap();
            assert!((30_000_000..32_000_000).contains(&position), "{position}");

            let metadata: HashMap<String, OwnedValue> =
                player["Metadata"].try_clone().unwrap().try_into().unwrap();
            let track_id = ObjectPath::try_from(metadata["mpris:trackid"].try_clone().unwrap())
                .unwrap()
                .into_owned();
            assert_eq!(track_id, *track_path(&track));
            assert_eq!(
                i64::try_from(&metadata["mpris:length"]).unwrap(),
                200_000_000
            );
            assert_eq!(
                String::try_from(metadata["xesam:title"].try_clone().unwrap()).unwrap(),
                "Song"
            );
            assert_eq!(
                String::try_from(metadata["mpris:artUrl"].try_clone().unwrap()).unwrap(),
                "file:///c.jpg"
            );

            let root = props
                .get_all(zbus::names::InterfaceName::from_static_str_unchecked(ROOT))
                .await
                .expect("root properties");
            assert_eq!(
                String::try_from(root["Identity"].try_clone().unwrap()).unwrap(),
                "rox"
            );
            assert!(bool::try_from(&root["CanQuit"]).unwrap());
            assert!(bool::try_from(&root["CanRaise"]).unwrap());
            assert!(!bool::try_from(&root["HasTrackList"]).unwrap());

            for method in ["Next", "Previous", "Pause", "PlayPause", "Stop", "Play"] {
                call(&client, &name, PLAYER, method, &())
                    .await
                    .expect(method);
            }
            call(&client, &name, PLAYER, "Seek", &(5_000_000i64,))
                .await
                .expect("Seek");
            call(&client, &name, PLAYER, "Seek", &(-2_500_000i64,))
                .await
                .expect("Seek back");

            let here = track_path(&track);
            let elsewhere = track_path(&key("/music/b.flac"));
            for (track, at) in [
                (&here, 10_000_000i64),
                (&elsewhere, 20_000_000),
                (&here, -1),
                (&here, 201_000_000),
            ] {
                call(&client, &name, PLAYER, "SetPosition", &(track.as_ref(), at))
                    .await
                    .expect("SetPosition");
            }
            call(&client, &name, PLAYER, "OpenUri", &("file:///x.flac",))
                .await
                .expect("OpenUri");
            call(&client, &name, ROOT, "Raise", &())
                .await
                .expect("Raise");
            call(&client, &name, ROOT, "Quit", &()).await.expect("Quit");
            props
                .set(
                    zbus::names::InterfaceName::from_static_str_unchecked(PLAYER),
                    "Volume",
                    Value::from(0.5),
                )
                .await
                .expect("Volume");
            for rate in [1.5, 9.0, 0.0] {
                props
                    .set(
                        zbus::names::InterfaceName::from_static_str_unchecked(PLAYER),
                        "Rate",
                        Value::from(rate),
                    )
                    .await
                    .expect("Rate");
            }
        });

        let seen: Vec<String> = std::iter::from_fn(|| commands.try_recv().ok())
            .map(describe)
            .collect();
        assert_eq!(
            seen,
            [
                "next",
                "prev",
                "pause",
                "toggle",
                "stop",
                "play",
                "seek-by 5",
                "seek-by -2.5",
                "seek-to 10",
                "raise",
                "quit",
                "volume 0.5",
                "rate 1.5",
                "rate 2",
                "pause"
            ]
        );
    }

    #[test]
    #[ignore = "starts a dbus-daemon"]
    fn a_taken_plain_name_falls_back_to_the_instance_name() {
        let bus = Bus::start();
        let squatter = bus.connect();
        async_io::block_on(squatter.request_name(bus_name())).expect("the plain name");

        let served = serve_on(&bus);
        let client = bus.connect();
        async_io::block_on(async {
            wait_for_owner(&client, &instance_name()).await;

            let dbus = zbus::fdo::DBusProxy::new(&client).await.expect("bus proxy");
            let owner = |name: String| {
                let dbus = &dbus;
                async move {
                    let name = zbus::names::BusName::try_from(name).expect("a bus name");
                    dbus.get_name_owner(name)
                        .await
                        .expect("an owner")
                        .to_string()
                }
            };
            assert_eq!(owner(instance_name()).await, served.unique);
            assert_ne!(owner(bus_name()).await, served.unique);

            call(&client, &instance_name(), PLAYER, "Play", &())
                .await
                .expect("Play on the instance name");
        });

        assert!(matches!(served.commands.try_recv(), Ok(MediaCommand::Play)));
    }

    #[test]
    #[ignore = "starts a dbus-daemon"]
    fn a_taken_name_leaves_the_objects_off() {
        let bus = Bus::start();
        let squatter = bus.connect();
        async_io::block_on(async {
            squatter.request_name(bus_name()).await?;
            squatter.request_name(instance_name()).await
        })
        .expect("both names");

        let served = serve_on(&bus);
        served
            .done
            .recv_timeout(Duration::from_secs(5))
            .expect("serve gave up on the taken name");

        let client = bus.connect();
        let answer = async_io::block_on(call(&client, &served.unique, PLAYER, "Play", &()));
        assert!(answer.is_err(), "the player object should be gone");
        assert!(served.commands.try_recv().is_err());
    }

    #[test]
    #[ignore = "starts a dbus-daemon"]
    fn a_bus_that_dies_ends_the_service_without_a_panic() {
        let mut bus = Bus::start();
        let mut served = serve_on(&bus);
        let client = bus.connect();
        async_io::block_on(wait_for_owner(&client, &bus_name()));

        bus.kill();

        // The first push may still leave before zbus has seen the socket close.
        for _ in 0..50 {
            served
                .controls
                .set_playback(Some(true), Some(Duration::from_secs(1)), true);
            if served.done.recv_timeout(Duration::from_millis(100)).is_ok() {
                return;
            }
        }
        panic!("serve kept running on a dead bus");
    }

    #[test]
    #[ignore = "starts a dbus-daemon"]
    fn rate_reads_writes_and_signals_both_ways() {
        let bus = Bus::start();
        let mut served = serve_on(&bus);
        let client = bus.connect();
        let props = properties(&client, &bus_name());
        let at_rate = |rate: f64| PlayerOptions {
            rate,
            ..PlayerOptions::default()
        };

        async_io::block_on(async {
            wait_for_owner(&client, &bus_name()).await;
            let mut stream = signals(&client).await;
            assert_eq!(f64::try_from(&get(&props, "Rate").await).unwrap(), 1.0);

            // A change inside rox.
            served.controls.set_options(at_rate(1.25));
            let props_changed = changed(&mut stream).await;
            assert_eq!(f64::try_from(&props_changed["Rate"]).unwrap(), 1.25);
            assert_eq!(f64::try_from(&get(&props, "Rate").await).unwrap(), 1.25);

            // A write reaches rox, held to the range rox plays at.
            set(&props, "Rate", Value::from(0.75)).await.expect("Rate");
            let props_changed = changed(&mut stream).await;
            assert_eq!(f64::try_from(&props_changed["Rate"]).unwrap(), 0.75);

            set(&props, "Rate", Value::from(0.1)).await.expect("slow");
            assert!(set(&props, "Rate", Value::from(f64::NAN)).await.is_err());
            assert_eq!(drain(&served.commands), ["rate 0.75", "rate 0.5"]);
        });
    }

    #[test]
    #[ignore = "starts a dbus-daemon"]
    fn volume_reads_writes_and_signals_both_ways() {
        let bus = Bus::start();
        let mut served = serve_on(&bus);
        let client = bus.connect();
        let props = properties(&client, &bus_name());

        async_io::block_on(async {
            wait_for_owner(&client, &bus_name()).await;
            let mut stream = signals(&client).await;
            assert_eq!(f64::try_from(&get(&props, "Volume").await).unwrap(), 1.0);

            // A change inside rox, Volume Boost's range included.
            served.controls.set_options(at_volume(1.5));
            let props_changed = changed(&mut stream).await;
            assert_eq!(f64::try_from(&props_changed["Volume"]).unwrap(), 1.5);
            assert_eq!(f64::try_from(&get(&props, "Volume").await).unwrap(), 1.5);

            served.controls.set_options(at_volume(1.5));
            nothing_else(&mut served.controls, &mut stream).await;

            // A write reaches rox, and its one PropertiesChanged already holds the new value.
            set(&props, "Volume", Value::from(0.25))
                .await
                .expect("Volume");
            let props_changed = changed(&mut stream).await;
            assert_eq!(f64::try_from(&props_changed["Volume"]).unwrap(), 0.25);
            assert_eq!(drain(&served.commands), ["volume 0.25"]);

            // rox applying it pushes the same value, which says nothing new.
            served.controls.set_options(at_volume(0.25));
            nothing_else(&mut served.controls, &mut stream).await;

            set(&props, "Volume", Value::from(-0.5))
                .await
                .expect("negative");
            set(&props, "Volume", Value::from(7.0))
                .await
                .expect("too loud");
            assert!(set(&props, "Volume", Value::from(f64::NAN)).await.is_err());
            assert_eq!(drain(&served.commands), ["volume 0", "volume 1"]);
        });
    }

    #[test]
    #[ignore = "starts a dbus-daemon"]
    fn shuffle_and_loop_status_read_write_and_signal() {
        let bus = Bus::start();
        let mut served = serve_on(&bus);
        let client = bus.connect();
        let props = properties(&client, &bus_name());
        let text = |value: OwnedValue| String::try_from(value).unwrap();

        async_io::block_on(async {
            wait_for_owner(&client, &bus_name()).await;
            let mut stream = signals(&client).await;
            assert!(!bool::try_from(&get(&props, "Shuffle").await).unwrap());
            assert_eq!(text(get(&props, "LoopStatus").await), "None");

            let options = PlayerOptions {
                shuffle: true,
                loop_mode: LoopMode::All,
                ..PlayerOptions::default()
            };
            served.controls.set_options(options);
            let first = changed(&mut stream).await;
            let second = changed(&mut stream).await;
            assert!(bool::try_from(&first["Shuffle"]).unwrap());
            assert_eq!(text(second["LoopStatus"].try_clone().unwrap()), "Playlist");
            assert_eq!(text(get(&props, "LoopStatus").await), "Playlist");

            set(&props, "Shuffle", Value::from(false))
                .await
                .expect("Shuffle");
            assert!(!bool::try_from(&changed(&mut stream).await["Shuffle"]).unwrap());
            set(&props, "LoopStatus", Value::from("Track"))
                .await
                .expect("LoopStatus");
            let looped = changed(&mut stream).await;
            assert_eq!(text(looped["LoopStatus"].try_clone().unwrap()), "Track");
            assert!(
                set(&props, "LoopStatus", Value::from("Forever"))
                    .await
                    .is_err()
            );
            assert_eq!(drain(&served.commands), ["shuffle false", "loop Track"]);

            served.controls.set_options(PlayerOptions {
                loop_mode: LoopMode::One,
                ..PlayerOptions::default()
            });
            nothing_else(&mut served.controls, &mut stream).await;
        });
    }

    #[test]
    #[ignore = "starts a dbus-daemon"]
    fn can_flags_follow_what_is_loaded_and_a_station_refuses_seeks() {
        let bus = Bus::start();
        let mut served = serve_on(&bus);
        let client = bus.connect();
        let props = properties(&client, &bus_name());
        const LOADED: [&str; 4] = ["CanPlay", "CanPause", "CanGoNext", "CanGoPrevious"];

        async_io::block_on(async {
            wait_for_owner(&client, &bus_name()).await;
            let mut stream = signals(&client).await;
            for key in LOADED.into_iter().chain(["CanSeek"]) {
                assert!(!bool::try_from(&get(&props, key).await).unwrap(), "{key}");
            }
            assert!(bool::try_from(&get(&props, "CanControl").await).unwrap());

            // A file loads: every flag goes up, each with its own PropertiesChanged.
            let file = PlayerOptions {
                loaded: true,
                seekable: true,
                ..PlayerOptions::default()
            };
            served.controls.set_options(file);
            let mut seen = Vec::new();
            for _ in 0..5 {
                let props_changed = changed(&mut stream).await;
                for (key, value) in props_changed {
                    assert!(bool::try_from(&value).unwrap(), "{key}");
                    seen.push(key);
                }
            }
            seen.sort();
            let mut want: Vec<_> = LOADED.into_iter().chain(["CanSeek"]).collect();
            want.sort();
            assert_eq!(seen, want);

            // A station: only CanSeek drops, and both kinds of seek are refused.
            let station = key("/radio/stream");
            served
                .controls
                .set_metadata(Some((&station, &meta(None))), None);
            assert!(changed(&mut stream).await.contains_key("Metadata"));
            served.controls.set_options(PlayerOptions {
                seekable: false,
                ..file
            });
            let props_changed = changed(&mut stream).await;
            assert_eq!(props_changed.keys().collect::<Vec<_>>(), ["CanSeek"]);
            assert!(!bool::try_from(&props_changed["CanSeek"]).unwrap());

            call(&client, &bus_name(), PLAYER, "Seek", &(5_000_000i64,))
                .await
                .expect("Seek");
            let here = track_path(&station);
            call(
                &client,
                &bus_name(),
                PLAYER,
                "SetPosition",
                &(here.as_ref(), 1_000_000i64),
            )
            .await
            .expect("SetPosition");
            call(&client, &bus_name(), PLAYER, "Pause", &())
                .await
                .expect("Pause");
            assert_eq!(drain(&served.commands), ["pause"]);

            // Nothing loaded: the four go back down.
            served.controls.set_options(PlayerOptions::default());
            let mut dropped = 0;
            for _ in 0..4 {
                for (key, value) in changed(&mut stream).await {
                    assert!(LOADED.contains(&key.as_str()), "{key}");
                    assert!(!bool::try_from(&value).unwrap(), "{key}");
                    dropped += 1;
                }
            }
            assert_eq!(dropped, 4);
            nothing_else(&mut served.controls, &mut stream).await;
        });
    }

    #[test]
    #[ignore = "starts a dbus-daemon"]
    fn raise_waits_on_can_raise_and_quit_always_reaches_rox() {
        let bus = Bus::start();
        let mut served = serve_raising(&bus, false);
        let client = bus.connect();
        let props = properties(&client, &bus_name());

        async_io::block_on(async {
            wait_for_owner(&client, &bus_name()).await;
            let root = props
                .get_all(zbus::names::InterfaceName::from_static_str_unchecked(ROOT))
                .await
                .expect("root properties");
            assert!(!bool::try_from(&root["CanRaise"]).unwrap());
            assert!(bool::try_from(&root["CanQuit"]).unwrap());

            call(&client, &bus_name(), ROOT, "Raise", &())
                .await
                .expect("Raise");
            call(&client, &bus_name(), ROOT, "Quit", &())
                .await
                .expect("Quit");
            assert_eq!(drain(&served.commands), ["quit"]);

            // Hidden to the tray, Raise reopens a window on any compositor.
            let mut stream = signals(&client).await;
            served.controls.set_options(PlayerOptions {
                hidden: true,
                ..PlayerOptions::default()
            });
            let props_changed = changed_on(&mut stream, ROOT).await;
            assert!(bool::try_from(&props_changed["CanRaise"]).unwrap());
            call(&client, &bus_name(), ROOT, "Raise", &())
                .await
                .expect("Raise while hidden");
            assert_eq!(drain(&served.commands), ["raise"]);

            served.controls.set_options(PlayerOptions::default());
            let props_changed = changed_on(&mut stream, ROOT).await;
            assert!(!bool::try_from(&props_changed["CanRaise"]).unwrap());
        });
    }

    #[test]
    fn kde_is_found_anywhere_in_the_desktop_list() {
        assert!(on_kde(Some("KDE")));
        assert!(on_kde(Some("ubuntu:KDE")));
        assert!(on_kde(Some("kde")));
        assert!(!on_kde(Some("GNOME")));
        assert!(!on_kde(Some("KDEish")));
        assert!(!on_kde(Some("")));
        assert!(!on_kde(None));
    }

    #[test]
    #[ignore = "starts a dbus-daemon"]
    fn steady_playback_sends_one_status_and_seeks_only_on_a_jump() {
        let bus = Bus::start();
        let mut served = serve_on(&bus);
        let client = bus.connect();

        async_io::block_on(async {
            wait_for_owner(&client, &bus_name()).await;
            let mut stream = signals(&client).await;

            // Twenty pushes of steady playing, the way the clock ticks them.
            for tick in 0..20 {
                let position = Duration::from_millis(250 * tick);
                served
                    .controls
                    .set_playback(Some(true), Some(position), false);
            }
            let props_changed = changed(&mut stream).await;
            assert_eq!(
                props_changed["PlaybackStatus"],
                OwnedValue::from(zbus::zvariant::Str::from("Playing"))
            );
            nothing_else(&mut served.controls, &mut stream).await;

            // A jump is a Seeked and nothing more.
            served
                .controls
                .set_playback(Some(true), Some(Duration::from_secs(90)), true);
            let seeked = next(&mut stream).await;
            assert_eq!(seeked.header().member().unwrap().as_str(), "Seeked");
            nothing_else(&mut served.controls, &mut stream).await;

            served
                .controls
                .set_playback(Some(false), Some(Duration::from_secs(90)), false);
            let props_changed = changed(&mut stream).await;
            assert_eq!(
                props_changed["PlaybackStatus"],
                OwnedValue::from(zbus::zvariant::Str::from("Paused"))
            );
        });
    }
}
