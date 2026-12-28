use std::collections::{BTreeMap, HashSet, VecDeque};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gpui::{Context, Entity, EventEmitter, SharedString, Subscription};

use rox_library::cue::{Origin, PLUGIN_PREFIX, TrackKey};
use rox_library::listen_time::Context as ListenContext;
use rox_library::store::TrackMeta;
use rox_library::text_tags::{first_name, scrobbled_album_artist};
use rox_playback::IcyTitle;

use rox_core::settings::{self, Lastfm, LastfmSession, PluginRecord, Settings, clamp_threshold};
use rox_plugins::Kind;

use crate::catalog::{Library, LibraryEvent};
use crate::player::Player;
use crate::player_file::{self, OnFile};
use crate::radio::{Radio, TitleChanged, live_tags};

pub use rox_net::lastfm::{ApiError, AuthPhase, call, has_builtin_keys, keys};

/// A sign-in step that failed, worded for the connect line. The reason is the server's or the
/// network's own text. Shared with the other scrobbler, which signs in the same way.
pub(crate) enum AuthStep {
    Token,
    Session,
}

impl AuthStep {
    pub(crate) fn failed(&self, reason: impl std::fmt::Display) -> String {
        let key = match self {
            AuthStep::Token => "settings-integrations-scrobble-failed-token",
            AuthStep::Session => "settings-integrations-scrobble-failed-session",
        };

        rox_i18n::t!(key, reason = reason.to_string()).to_string()
    }
}

/// A sign-in reply that lacks a field the flow needs.
pub(crate) fn reply_missing(field: &str) -> String {
    rox_i18n::t!(
        "settings-integrations-scrobble-reply-missing",
        field = field.to_string()
    )
    .to_string()
}

/// Saves what changed in an account since `on_file`, and brings `on_file` along once the file
/// shows it: a write that failed is tried again by the next.
pub(crate) fn save_account<T: Clone + PartialEq>(
    on_file: &mut T,
    now: &T,
    slot: fn(&mut Settings) -> &mut T,
    lay: fn(&mut T, &T, &T),
) {
    let mut laid = None;
    Settings::update(|s| {
        let file = slot(s);
        lay(file, on_file, now);
        laid = Some(file.clone());
    });

    if laid.as_ref() == Some(&*slot(&mut Settings::load())) {
        on_file.clone_from(now);
    }
}

/// A session taken out of the file by hand stays out: the move to the api key it belongs to
/// would write it back.
fn lay_lastfm(file: &mut Lastfm, was: &Lastfm, now: &Lastfm) {
    let mut now = now.clone();
    let moved = was
        .sessions
        .iter()
        .find(|(key, _)| !now.sessions.contains_key(*key));

    if let Some((key, session)) = moved
        && !file.sessions.contains_key(key)
    {
        now.sessions
            .retain(|key, held| was.sessions.contains_key(key) || held != session);
    }

    settings::lay_changes(file, was, &now);
}

/// A scrobbler that signs in through a browser approval, the flow both scrobblers share.
pub(crate) trait SignIn: Sized + 'static {
    fn phase_mut(&mut self) -> &mut AuthPhase;
}

type Params = BTreeMap<String, String>;

/// Asks for a token, then opens `approve(token)`, the page where the user approves it.
pub(crate) fn begin_sign_in<T: SignIn, E: std::fmt::Display>(
    this: &mut T,
    api_key: String,
    call: impl FnOnce(&str, Params) -> Result<serde_json::Value, E> + Send + 'static,
    approve: impl FnOnce(&str) -> String + 'static,
    label: &'static str,
    cx: &mut Context<T>,
) {
    *this.phase_mut() = AuthPhase::Requesting;
    cx.notify();

    cx.spawn(async move |this, cx| {
        let result = cx
            .background_executor()
            .spawn(async move { request_token(&api_key, call) })
            .await;
        this.update(cx, |this, cx| {
            match result {
                Ok(token) => {
                    rox_core::desktop::open_url(cx, label, &approve(&token));
                    *this.phase_mut() = AuthPhase::Waiting(token);
                }
                Err(e) => *this.phase_mut() = AuthPhase::Failed(AuthStep::Token.failed(e)),
            }
            cx.notify();
        })
        .ok();
    })
    .detach();
}

/// Trades the approved token for a session and hands `connected` its key and user name.
pub(crate) fn finish_sign_in<T: SignIn, E: std::fmt::Display>(
    this: &mut T,
    api_key: String,
    call: impl FnOnce(&str, Params) -> Result<serde_json::Value, E> + Send + 'static,
    connected: impl FnOnce(&mut T, String, String, &mut Context<T>) + 'static,
    cx: &mut Context<T>,
) {
    let AuthPhase::Waiting(token) = this.phase_mut() else {
        return;
    };
    let token = token.clone();

    *this.phase_mut() = AuthPhase::Confirming;
    cx.notify();

    cx.spawn(async move |this, cx| {
        let result = cx
            .background_executor()
            .spawn(async move { request_session(&api_key, token, call) })
            .await;
        this.update(cx, |this, cx| {
            match result {
                Ok((session_key, username)) => {
                    *this.phase_mut() = AuthPhase::Idle;
                    connected(this, session_key, username, cx);
                }
                Err(e) => *this.phase_mut() = AuthPhase::Failed(AuthStep::Session.failed(e)),
            }
            cx.notify();
        })
        .ok();
    })
    .detach();
}

fn request_token<E: std::fmt::Display>(
    api_key: &str,
    call: impl FnOnce(&str, Params) -> Result<serde_json::Value, E>,
) -> Result<String, String> {
    let mut params = BTreeMap::new();
    params.insert("api_key".to_string(), api_key.to_string());

    call("auth.getToken", params)
        .map_err(|e| e.to_string())?
        .get("token")
        .and_then(|t| t.as_str())
        .map(str::to_string)
        .ok_or_else(|| reply_missing("token"))
}

/// The session's key and user name.
fn request_session<E: std::fmt::Display>(
    api_key: &str,
    token: String,
    call: impl FnOnce(&str, Params) -> Result<serde_json::Value, E>,
) -> Result<(String, String), String> {
    let mut params = BTreeMap::new();
    params.insert("api_key".to_string(), api_key.to_string());
    params.insert("token".to_string(), token);

    let value = call("auth.getSession", params).map_err(|e| e.to_string())?;
    let session = value
        .get("session")
        .ok_or_else(|| reply_missing("session"))?;
    let read = |field: &str| {
        session
            .get(field)
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .ok_or_else(|| reply_missing(&format!("session {field}")))
    };

    Ok((read("key")?, read("name")?))
}

const MIN_TRACK_SECS: f64 = 30.0;

const LISTEN_FRACTION: f64 = 0.5;

const LISTEN_CAP_SECS: f64 = 240.0;

pub struct Listened {
    pub key: TrackKey,
    pub track_id: Option<i64>,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub started: u64,
    pub duration_secs: Option<f64>,
}

/// Time played of one watch inside one hour, filed when the hour ends and when the watch does.
pub struct TimeSpent {
    pub key: TrackKey,
    pub track_id: Option<i64>,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub hour: i64,
    pub ms: u64,
    pub context: ListenContext,
}

pub struct Crossed {
    pub key: TrackKey,
    pub title: String,
    pub artist: String,
    pub album_artist: String,
    pub artist_ids: String,
    pub album: String,
    pub started: u64,
    pub duration_secs: Option<f64>,
}

pub struct Started {
    pub key: TrackKey,
    pub title: String,
    pub artist: String,
    pub album_artist: String,
    pub artist_ids: String,
    pub album: String,
    pub duration_secs: Option<f64>,
}

fn started_event(
    key: &TrackKey,
    meta: Option<&TrackMeta>,
    artist_ids: &str,
    duration: Option<f64>,
) -> Option<Started> {
    let meta = meta?;
    Some(Started {
        key: key.clone(),
        title: meta.title.clone(),
        artist: meta.artist.clone(),
        album_artist: meta.album_artist.clone(),
        artist_ids: artist_ids.to_string(),
        album: meta.album.clone(),
        duration_secs: duration,
    })
}

fn listened_event(watch: &Watch) -> Listened {
    Listened {
        key: watch.key.clone(),
        track_id: watch.id,
        title: watch.tag(|m| &m.title),
        artist: watch.tag(|m| &m.artist),
        album: watch.tag(|m| &m.album),
        genre: watch.tag(|m| &m.genre),
        started: watch.started,
        duration_secs: watch.duration,
    }
}

/// A station's time is its own whether or not a song is on, so an untitled stretch files the
/// station's name as the album and no song, the way a titled one does.
fn spent_event(watch: &Watch, ms: u64) -> TimeSpent {
    let untitled = watch.key.origin() == Origin::Radio && watch.live_title.is_none();
    let (title, artist, album) = if untitled {
        (String::new(), String::new(), watch.tag(|m| &m.title))
    } else {
        (
            watch.tag(|m| &m.title),
            watch.tag(|m| &m.artist),
            watch.tag(|m| &m.album),
        )
    };

    TimeSpent {
        key: watch.key.clone(),
        track_id: watch.id,
        title,
        artist,
        album,
        genre: watch.tag(|m| &m.genre),
        hour: watch.hour,
        ms,
        context: watch.context.clone(),
    }
}

/// What the watch holds for its hour, emptied so it's filed once.
fn take_spent(watch: &mut Watch) -> Option<TimeSpent> {
    let ms = (watch.unfiled * 1000.0).round() as u64;
    watch.unfiled = 0.0;

    (ms > 0).then(|| spent_event(watch, ms))
}

/// Counts `delta` toward the hour `now` falls in. When that's a later hour than the watch's,
/// what it held for the hour that ended comes back to be filed.
fn accrue(watch: &mut Watch, delta: f64, now: i64) -> Option<TimeSpent> {
    let hour = rox_library::listen_time::hour_of(now);
    let ended = if hour == watch.hour {
        None
    } else {
        take_spent(watch)
    };

    watch.hour = hour;
    watch.unfiled += delta;
    ended
}

fn crossed_event(watch: &Watch) -> Crossed {
    Crossed {
        key: watch.key.clone(),
        title: watch.tag(|m| &m.title),
        artist: watch.tag(|m| &m.artist),
        album_artist: watch.tag(|m| &m.album_artist),
        artist_ids: watch.artist_ids.clone(),
        album: watch.tag(|m| &m.album),
        started: watch.started,
        duration_secs: watch.duration,
    }
}

const FILED_SONGS: usize = 16;

fn closes_on_turnover(watch: &Watch) -> bool {
    watch.duration.is_none() && watch.played >= MIN_TRACK_SECS
}

fn already_filed(filed: &VecDeque<(TrackKey, IcyTitle)>, key: &TrackKey, title: &IcyTitle) -> bool {
    filed
        .iter()
        .any(|(station, song)| station == key && song == title)
}

fn remember_filed(filed: &mut VecDeque<(TrackKey, IcyTitle)>, song: (TrackKey, IcyTitle)) {
    if already_filed(filed, &song.0, &song.1) {
        return;
    }

    if filed.len() >= FILED_SONGS {
        filed.pop_front();
    }

    filed.push_back(song);
}

fn may_scrobble(key: &TrackKey) -> bool {
    if key.origin() != Origin::Plugin {
        return true;
    }

    plugin_scrobbles(&Settings::load().accounts.plugins, &key.source)
        && crate::plugins::declares_scrobble(&key.source)
}

fn plugin_scrobbles(records: &[PluginRecord], source: &str) -> bool {
    let Some(id) = source.strip_prefix(PLUGIN_PREFIX) else {
        return false;
    };

    records
        .iter()
        .any(|record| record.is(Kind::Plugin, id) && record.scrobble)
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

const LOVE_BACKOFF: [Duration; 3] = [
    Duration::from_secs(5),
    Duration::from_secs(30),
    Duration::from_secs(120),
];

struct Watch {
    key: TrackKey,
    id: Option<i64>,
    meta: Option<TrackMeta>,
    /// The file's own, so blank while a stream's title stands in for the tags.
    artist_ids: String,
    duration: Option<f64>,
    started: u64,
    played: f64,
    /// Played seconds not yet filed as time, all inside `hour`.
    unfiled: f64,
    hour: i64,
    /// What the playing entry was queued from, fixed when the watch begins.
    context: ListenContext,
    last_pos: f64,
    now_playing_sent: bool,
    may_scrobble: bool,
    listened: bool,
    crossed: bool,
    scrobbled: bool,
    live_title: Option<IcyTitle>,
    scrobble_at: Option<f32>,
}

impl Watch {
    fn tag(&self, pick: fn(&TrackMeta) -> &String) -> String {
        self.meta.as_ref().map(pick).cloned().unwrap_or_default()
    }

    fn marker(&self, threshold: f32) -> Option<f32> {
        if let Some(at) = self.scrobble_at {
            return Some(at);
        }
        let Some(duration) = self.duration.filter(|d| *d > 0.0) else {
            return Some(threshold);
        };
        let owed = (duration * threshold as f64 - self.played).max(0.0);
        let at = ((self.last_pos + owed) / duration) as f32;
        (at <= 1.0).then_some(at)
    }
}

struct Love {
    on: bool,
    tries: usize,
}

#[derive(Default)]
struct LoveQueue(BTreeMap<(String, String), Love>);

impl LoveQueue {
    fn push(&mut self, key: (String, String), on: bool) {
        self.0.insert(key, Love { on, tries: 0 });
    }

    fn take(&mut self) -> Option<((String, String), Love)> {
        let key = self.0.keys().next().cloned()?;
        let love = self.0.remove(&key)?;
        Some((key, love))
    }

    fn retry(&mut self, key: (String, String), love: Love) {
        self.0.entry(key).or_insert(love);
    }

    fn len(&self) -> usize {
        self.0.len()
    }

    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn clear(&mut self) {
        self.0.clear();
    }
}

struct LoveSend {
    key: (String, String),
    love: Love,
    method: &'static str,
    secret: String,
    params: BTreeMap<String, String>,
}

impl SignIn for Scrobbler {
    fn phase_mut(&mut self) -> &mut AuthPhase {
        &mut self.phase
    }
}

pub struct Scrobbler {
    library: Entity<Library>,
    config: Lastfm,
    config_on_file: Lastfm,
    scrobbling: bool,
    threshold: f32,
    on_file: OnFile,
    phase: AuthPhase,
    watch: Option<Watch>,
    filed: VecDeque<(TrackKey, IcyTitle)>,
    favourites: Option<HashSet<i64>>,
    loves: LoveQueue,
    sending: bool,
    love_error: Option<SharedString>,
    radio: Entity<Radio>,
    _player_changed: Subscription,
    _library_changed: Subscription,
    _radio_changed: Subscription,
}

pub fn pro_refused_note() -> Option<SharedString> {
    if !rox_net::lastfm::pro_refused() {
        return None;
    }

    Some(if rox_net::lastfm::has_builtin_keys() {
        rox_i18n::t!("lastfm-pro-required-builtin")
    } else {
        rox_i18n::t!("lastfm-pro-required-own")
    })
}

impl EventEmitter<Listened> for Scrobbler {}
impl EventEmitter<Started> for Scrobbler {}
impl EventEmitter<Crossed> for Scrobbler {}
impl EventEmitter<TimeSpent> for Scrobbler {}

impl Scrobbler {
    pub fn new(
        player: &Entity<Player>,
        library: &Entity<Library>,
        radio: &Entity<Radio>,
        cx: &mut Context<Self>,
    ) -> Self {
        let _player_changed =
            crate::player::observe_clock(player, cx, |this: &mut Self, player, cx| {
                this.tick(&player, cx);
            });

        let _library_changed = cx.subscribe(
            library,
            |this: &mut Self, _, event: &LibraryEvent, cx| match event {
                LibraryEvent::PlaylistsChanged => this.mirror_favourites(cx),
                LibraryEvent::Updated => this.seed_favourites(cx),
                _ => {}
            },
        );

        let _radio_changed = cx.subscribe(radio, |this: &mut Self, _, event: &TitleChanged, cx| {
            this.on_turnover(&event.key, &event.title, cx);
        });

        let settings = Settings::load();
        Scrobbler {
            library: library.clone(),
            on_file: OnFile::new(player_file::SCROBBLING, &settings),
            config_on_file: settings.accounts.lastfm.clone(),
            config: settings.accounts.lastfm,
            scrobbling: settings.scrobbling,
            threshold: settings.scrobble_threshold,
            phase: AuthPhase::Idle,
            watch: None,
            filed: VecDeque::new(),
            favourites: None,
            loves: LoveQueue::default(),
            sending: false,
            love_error: None,
            radio: radio.clone(),
            _player_changed,
            _library_changed,
            _radio_changed,
        }
    }

    pub fn radio(&self) -> &Entity<Radio> {
        &self.radio
    }

    pub fn config(&self) -> &Lastfm {
        &self.config
    }

    pub fn phase(&self) -> &AuthPhase {
        &self.phase
    }

    pub fn scrobbling(&self) -> bool {
        self.scrobbling
    }

    pub fn threshold(&self) -> f32 {
        self.threshold
    }

    pub fn loves_pending(&self) -> usize {
        self.loves.len()
    }

    pub fn love_error(&self) -> Option<SharedString> {
        self.love_error.clone()
    }

    pub fn marker(&self) -> Option<f32> {
        match &self.watch {
            Some(watch) if !watch.may_scrobble => None,
            Some(watch) => watch.marker(self.threshold),
            None => Some(self.threshold),
        }
    }

    fn api_key(&self) -> &str {
        if self.config.api_key.is_empty() {
            keys::API_KEY
        } else {
            &self.config.api_key
        }
    }

    fn api_secret(&self) -> &str {
        if self.config.api_secret.is_empty() {
            keys::API_SECRET
        } else {
            &self.config.api_secret
        }
    }

    fn session(&self) -> Option<&LastfmSession> {
        self.config.session(self.api_key())
    }

    fn session_key(&self) -> String {
        self.session().map(|s| s.key.clone()).unwrap_or_default()
    }

    pub fn username(&self) -> &str {
        self.config.username(self.api_key())
    }

    pub fn connected_elsewhere(&self) -> bool {
        self.config.connected_elsewhere(self.api_key())
    }

    pub fn connected(&self) -> bool {
        self.session().is_some() && !self.api_secret().is_empty()
    }

    pub fn armed(&self) -> bool {
        self.scrobbling && self.connected()
    }

    fn loves_armed(&self) -> bool {
        self.config.love_favourites && self.connected()
    }

    fn persist_account(&mut self) {
        save_account(
            &mut self.config_on_file,
            &self.config,
            |s| &mut s.accounts.lastfm,
            lay_lastfm,
        );
    }

    fn persist_scrobbling(&mut self) {
        let mut running = Settings::default();
        running.scrobbling = self.scrobbling;
        running.scrobble_threshold = self.threshold;
        self.on_file.save(&running);
    }

    /// Applies what a hand edit to the settings file changed here, and names it.
    pub fn reseed(
        &mut self,
        before: &Settings,
        edited: &Settings,
        cx: &mut Context<Self>,
    ) -> Vec<&'static str> {
        let mut applied = Vec::new();

        if before.scrobbling != edited.scrobbling {
            self.scrobbling = edited.scrobbling;
            applied.push("scrobbling");
        }

        if before.scrobble_threshold != edited.scrobble_threshold {
            self.threshold = clamp_threshold(edited.scrobble_threshold);
            applied.push("scrobble_threshold");
        }

        self.on_file.took(edited);
        if !applied.is_empty() {
            cx.notify();
        }
        applied
    }

    fn persist_scrobbling_soon(&self, cx: &mut Context<Self>) {
        static GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let mine = GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(200))
                .await;
            if GEN.load(std::sync::atomic::Ordering::Relaxed) != mine {
                return;
            }
            this.update(cx, |this, _| this.persist_scrobbling()).ok();
        })
        .detach();
    }

    pub fn set_api_key(&mut self, key: String, cx: &mut Context<Self>) {
        self.config.api_key = key;
        self.persist_account();
        cx.notify();
    }

    pub fn set_api_secret(&mut self, secret: String, cx: &mut Context<Self>) {
        self.config.api_secret = secret;
        self.persist_account();
        cx.notify();
    }

    pub fn set_scrobbling(&mut self, on: bool, cx: &mut Context<Self>) {
        self.scrobbling = on;
        self.persist_scrobbling();
        cx.notify();
    }

    pub fn set_love_favourites(&mut self, on: bool, cx: &mut Context<Self>) {
        self.config.love_favourites = on;
        self.persist_account();
        if on {
            self.seed_favourites(cx);
        } else {
            self.favourites = None;
            self.loves.clear();
            self.love_error = None;
        }
        cx.notify();
    }

    pub fn set_threshold(&mut self, threshold: f32, cx: &mut Context<Self>) {
        self.threshold = clamp_threshold(threshold);

        self.persist_scrobbling_soon(cx);
        cx.notify();
    }

    pub fn begin_auth(&mut self, cx: &mut Context<Self>) {
        if self.api_key().is_empty() || self.api_secret().is_empty() {
            self.phase = AuthPhase::Failed(rox_i18n::t!("lastfm-auth-needs-key").to_string());
            cx.notify();
            return;
        }
        let api_key = self.api_key().to_string();
        let key = api_key.clone();
        let secret = self.api_secret().to_string();
        let approve =
            move |token: &str| format!("https://www.Last.fm/api/auth/?api_key={key}&token={token}");
        begin_sign_in(
            self,
            api_key,
            move |method, params| call(method, &secret, params),
            approve,
            "lastfm: sign in",
            cx,
        );
    }

    pub fn finish_auth(&mut self, cx: &mut Context<Self>) {
        let api_key = self.api_key().to_string();
        let secret = self.api_secret().to_string();
        finish_sign_in(
            self,
            api_key,
            move |method, params| call(method, &secret, params),
            |this, session_key, username, cx| {
                let api_key = this.api_key().to_string();
                this.config.connect(&api_key, session_key, username);
                this.persist_account();

                this.seed_favourites(cx);
            },
            cx,
        );
    }

    pub fn disconnect(&mut self, cx: &mut Context<Self>) {
        self.drop_session(AuthPhase::Idle, cx);
    }

    fn session_rejected(&mut self, cx: &mut Context<Self>) {
        log::warn!("lastfm: the session was rejected, reconnecting is the fix");
        self.drop_session(AuthPhase::Rejected, cx);
    }

    fn drop_session(&mut self, phase: AuthPhase, cx: &mut Context<Self>) {
        let api_key = self.api_key().to_string();
        self.config.clear_session(&api_key);
        self.phase = phase;

        self.favourites = None;
        self.loves.clear();
        self.love_error = None;
        self.persist_account();
        cx.notify();
    }

    fn call_landed(&mut self, cx: &mut Context<Self>) {
        let api_key = self.api_key().to_string();
        if self.config.attribute(&api_key) {
            self.persist_account();
            cx.notify();
        }
    }

    pub fn absorb_favourites(&mut self, cx: &mut Context<Self>) {
        self.seed_favourites(cx);
    }

    fn seed_favourites(&mut self, cx: &mut Context<Self>) {
        if !self.loves_armed() {
            self.favourites = None;
            return;
        }
        let ids = self.library.read(cx).favourite_ids();
        self.favourites = Some(ids);
    }

    fn mirror_favourites(&mut self, cx: &mut Context<Self>) {
        if !self.loves_armed() {
            self.favourites = None;
            return;
        }
        let now = self.library.read(cx).favourite_ids();
        let Some(before) = self.favourites.replace(now.clone()) else {
            return;
        };
        let loved: Vec<i64> = now.difference(&before).copied().collect();
        let unloved: Vec<i64> = before.difference(&now).copied().collect();
        if loved.is_empty() && unloved.is_empty() {
            return;
        }

        let (loved, unloved) = {
            let library = self.library.read(cx);
            (library.names_for(&loved), library.names_for(&unloved))
        };
        for key in loved {
            self.loves.push(key, true);
        }
        for key in unloved {
            self.loves.push(key, false);
        }
        self.drain_loves(cx);
        cx.notify();
    }

    fn next_love(&mut self) -> Option<LoveSend> {
        if !self.loves_armed() {
            self.loves.clear();
            return None;
        }
        let (key, love) = self.loves.take()?;
        let mut params = BTreeMap::new();
        params.insert("api_key".to_string(), self.api_key().to_string());
        params.insert("sk".to_string(), self.session_key());
        params.insert("artist".to_string(), first_name(&key.0).to_string());
        params.insert("track".to_string(), key.1.clone());
        Some(LoveSend {
            method: if love.on {
                "track.love"
            } else {
                "track.unlove"
            },
            secret: self.api_secret().to_string(),
            params,
            key,
            love,
        })
    }

    fn love_result(
        &mut self,
        send: LoveSend,
        result: Result<serde_json::Value, ApiError>,
        cx: &mut Context<Self>,
    ) -> Option<Duration> {
        let error = match result {
            Ok(_) => {
                self.love_error = None;
                self.call_landed(cx);
                cx.notify();
                return None;
            }
            Err(error) => error,
        };

        if error.session_rejected() {
            self.session_rejected(cx);
            return None;
        }
        let wait = error
            .retryable()
            .then(|| LOVE_BACKOFF.get(send.love.tries).copied())
            .flatten();
        cx.notify();
        match wait {
            Some(wait) => {
                self.loves.retry(
                    send.key,
                    Love {
                        on: send.love.on,
                        tries: send.love.tries + 1,
                    },
                );
                Some(wait)
            }
            None => {
                log::warn!("lastfm: {}: {error}", send.method);
                self.love_error = Some(error.to_string().into());
                None
            }
        }
    }

    fn drain_loves(&mut self, cx: &mut Context<Self>) {
        if self.sending || self.loves.is_empty() {
            return;
        }
        self.sending = true;
        cx.spawn(async move |this, cx| {
            loop {
                let Ok(Some(send)) = this.update(cx, |this, _| this.next_love()) else {
                    break;
                };
                let (method, secret, params) =
                    (send.method, send.secret.clone(), send.params.clone());
                let result = cx
                    .background_executor()
                    .spawn(async move { call(method, &secret, params) })
                    .await;
                match this.update(cx, |this, cx| this.love_result(send, result, cx)) {
                    Ok(Some(wait)) => cx.background_executor().timer(wait).await,
                    Ok(None) => {}
                    Err(_) => break,
                }
            }
            this.update(cx, |this, _| this.sending = false).ok();
        })
        .detach();
    }

    fn tick(&mut self, player: &Entity<Player>, cx: &mut Context<Self>) {
        let player = player.read(cx);
        let Some(now) = player.now_playing() else {
            self.end_watch(cx);
            self.watch = None;
            return;
        };
        let playing = player.is_playing();
        let speed = player.heard_speed();
        let context = player.entry_from(now.audible_idx).heard;

        let changed = self
            .watch
            .as_ref()
            .map(|watch| watch.key != now.key)
            .unwrap_or(true);
        if changed {
            self.begin_watch(
                now.key.clone(),
                now.duration_secs,
                now.position_secs,
                None,
                context.clone(),
                cx,
            );
        } else {
            let watch = self.watch.as_mut().expect("watch exists when unchanged");
            if now.duration_secs.is_some() {
                watch.duration = now.duration_secs;
            }
            // How far the track moved, and how long that took to hear. The thresholds are a share
            // of the track. Time spent is time on the clock.
            let delta = now.position_secs - watch.last_pos;
            let heard = delta / speed;
            if counts_as_listening(playing, heard) {
                watch.played += delta;

                if let Some(spent) = accrue(watch, heard, unix_now() as i64) {
                    cx.emit(spent);
                }
            } else if watch.listened && back_to_the_top(delta, now.position_secs, watch.duration) {
                self.begin_watch(
                    now.key.clone(),
                    now.duration_secs,
                    now.position_secs,
                    None,
                    context.clone(),
                    cx,
                );
                return;
            }
            watch.last_pos = now.position_secs;
        }

        // Stamp the start when audio first moves: a restored track starts paused, and
        // Last.fm reads this as when it started playing.
        if let Some(watch) = self.watch.as_mut()
            && watch.started == 0
            && playing
        {
            watch.started = unix_now();
        }

        let listens = self.watch.as_ref().is_some_and(Self::qualifies_listen);
        let scrobbles = self
            .watch
            .as_ref()
            .is_some_and(|w| w.may_scrobble && self.qualifies_scrobble(w));

        let scrobbling = self.scrobbling;
        if let Some(watch) = self.watch.as_mut() {
            if listens && !watch.listened {
                watch.listened = true;
                let event = listened_event(watch);
                cx.emit(event);
            }

            if scrobbles && watch.scrobble_at.is_none() {
                watch.scrobble_at = watch
                    .duration
                    .filter(|d| *d > 0.0)
                    .map(|d| (watch.last_pos / d).clamp(0.0, 1.0) as f32);
            }

            if scrobbles && !watch.crossed {
                watch.crossed = true;
                if scrobbling {
                    let event = crossed_event(watch);
                    cx.emit(event);
                }
            }
        }

        let outward = self.watch.as_ref().is_some_and(|w| w.may_scrobble);
        if !self.armed() || !outward {
            return;
        }

        let Some(watch) = self.watch.as_mut() else {
            return;
        };

        if !watch.now_playing_sent && playing {
            watch.now_playing_sent = true;
            self.submit("track.updateNowPlaying", cx);
            return;
        }
        let Some(watch) = self.watch.as_mut() else {
            return;
        };
        if !watch.scrobbled && scrobbles {
            watch.scrobbled = true;
            self.submit("track.scrobble", cx);
        }
    }

    fn qualifies_listen(watch: &Watch) -> bool {
        watch
            .duration
            .filter(|d| *d > 0.0)
            .is_some_and(|d| watch.played >= (d * LISTEN_FRACTION).min(LISTEN_CAP_SECS))
    }

    fn qualifies_scrobble(&self, watch: &Watch) -> bool {
        watch
            .duration
            .filter(|d| *d > MIN_TRACK_SECS)
            .is_some_and(|d| watch.played >= d * self.threshold as f64)
    }

    fn begin_watch(
        &mut self,
        key: TrackKey,
        duration: Option<f64>,
        position: f64,
        live: Option<&IcyTitle>,
        context: ListenContext,
        cx: &mut Context<Self>,
    ) {
        self.end_watch(cx);

        let refiled = live.is_some_and(|title| already_filed(&self.filed, &key, title));
        let resolved = self.library.read(cx).resolve_key(&key);
        let (id, meta) = match resolved {
            Some((id, meta)) => (Some(id), Some(meta)),
            None => (None, None),
        };

        let artist_ids = match (id, live) {
            (Some(id), None) if self.scrobbling => self.library.read(cx).artist_ids(id),
            _ => String::new(),
        };

        let meta = match live {
            Some(title) => Some(live_tags(meta, title)),

            None => meta,
        };
        let may_scrobble = may_scrobble(&key);

        if self.scrobbling
            && may_scrobble
            && let Some(event) = started_event(&key, meta.as_ref(), &artist_ids, duration)
        {
            cx.emit(event);
        }
        self.watch = Some(Watch {
            key,
            id,
            meta,
            artist_ids,
            duration,
            started: 0,
            played: 0.0,
            unfiled: 0.0,
            hour: 0,
            context,
            last_pos: position,
            now_playing_sent: false,
            may_scrobble,
            listened: refiled,
            crossed: refiled,
            scrobbled: refiled,
            scrobble_at: None,
            live_title: live.cloned(),
        });
    }

    fn end_watch(&mut self, cx: &mut Context<Self>) {
        if let Some(spent) = self.watch.as_mut().and_then(take_spent) {
            cx.emit(spent);
        }
    }

    /// The open watch's unfiled time, for a quit to write itself: an event emitted this late
    /// lands after the app has stopped running the writes it would start.
    pub fn take_unfiled(&mut self) -> Option<TimeSpent> {
        self.watch.as_mut().and_then(take_spent)
    }

    fn on_turnover(&mut self, key: &TrackKey, title: &IcyTitle, cx: &mut Context<Self>) {
        let Some(watch) = self.watch.as_ref() else {
            return;
        };
        if &watch.key != key {
            return;
        }

        // The same entry plays on, so the song keeps the entry's context.
        let (position, context) = (watch.last_pos, watch.context.clone());
        self.close_stream_watch(cx);
        self.begin_watch(key.clone(), None, position, Some(title), context, cx);
    }

    fn close_stream_watch(&mut self, cx: &mut Context<Self>) {
        let scrobbling = self.scrobbling;
        let armed = self.armed();

        let Some(watch) = self.watch.as_mut() else {
            return;
        };

        if !closes_on_turnover(watch) {
            return;
        }

        let listen = (!watch.listened).then(|| {
            watch.listened = true;
            listened_event(watch)
        });
        let crossed = (!watch.crossed && scrobbling && watch.may_scrobble).then(|| {
            watch.crossed = true;
            crossed_event(watch)
        });
        let scrobble = armed && watch.may_scrobble && !watch.scrobbled;
        if scrobble {
            watch.scrobbled = true;
        }

        let filed = listen.is_some() || crossed.is_some() || scrobble;
        let song = watch
            .live_title
            .clone()
            .map(|title| (watch.key.clone(), title));

        if let Some(listen) = listen {
            cx.emit(listen);
        }
        if let Some(crossed) = crossed {
            cx.emit(crossed);
        }
        if scrobble {
            self.submit("track.scrobble", cx);
        }

        if let Some(song) = song.filter(|_| filed) {
            remember_filed(&mut self.filed, song);
        }
    }

    fn submit(&self, method: &'static str, cx: &mut Context<Self>) {
        let Some(watch) = &self.watch else {
            return;
        };
        let Some(meta) = &watch.meta else {
            return;
        };
        if meta.artist.is_empty() || meta.title.is_empty() {
            return;
        }
        let mut params = BTreeMap::new();
        params.insert("api_key".to_string(), self.api_key().to_string());
        params.insert("sk".to_string(), self.session_key());
        params.insert("artist".to_string(), first_name(&meta.artist).to_string());
        params.insert("track".to_string(), meta.title.clone());
        if !meta.album.is_empty() {
            params.insert("album".to_string(), meta.album.clone());
        }
        if let Some(name) = scrobbled_album_artist(&meta.artist, &meta.album_artist) {
            params.insert("albumArtist".to_string(), name.to_string());
        }
        if let Some(duration) = watch.duration {
            params.insert(
                "duration".to_string(),
                (duration.round() as u64).to_string(),
            );
        }
        if method == "track.scrobble" {
            params.insert("timestamp".to_string(), watch.started.to_string());
        }
        let secret = self.api_secret().to_string();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { call(method, &secret, params) })
                .await;
            this.update(cx, |this, cx| match result {
                Ok(_) => this.call_landed(cx),
                Err(e) if e.session_rejected() => this.session_rejected(cx),
                Err(e) => log::warn!("lastfm: {method}: {e}"),
            })
            .ok();
        })
        .detach();
    }
}

fn counts_as_listening(playing: bool, delta: f64) -> bool {
    playing && delta > 0.0 && delta <= 1.0
}

fn back_to_the_top(delta: f64, position: f64, duration: Option<f64>) -> bool {
    let top = duration
        .filter(|d| *d > 0.0)
        .map_or(5.0, |d| (d * 0.5).min(5.0));

    delta < -top && position < top
}

#[cfg(test)]
mod tests {
    use super::{Lastfm, lay_lastfm};

    fn signed_in(api_key: &str) -> Lastfm {
        let mut account = Lastfm {
            api_key: "app-key".into(),
            api_secret: "app-secret".into(),
            ..Lastfm::default()
        };
        account.connect(api_key, "session".into(), "listener".into());
        account
    }

    #[test]
    fn a_save_leaves_what_the_file_gained_alone() {
        let was = signed_in("app-key");
        let mut now = was.clone();
        now.love_favourites = true;

        let mut file = was.clone();
        file.api_secret = "edited".into();
        file.note_import("listener", 42);
        file.connect("other-key", "other".into(), "other".into());
        let mut expected = file.clone();

        lay_lastfm(&mut file, &was, &now);
        expected.love_favourites = true;
        assert_eq!(file, expected);
    }

    #[test]
    fn an_account_removed_from_the_file_stays_removed() {
        let was = signed_in("app-key");
        let mut now = was.clone();
        now.love_favourites = true;

        let mut file = Lastfm::default();
        lay_lastfm(&mut file, &was, &now);
        assert!(file.sessions.is_empty() && file.love_favourites);

        // A landed call moves a session with no api key to the key it answered for.
        let was = signed_in("");
        let mut now = was.clone();
        assert!(now.attribute("app-key"));

        let mut file = Lastfm::default();
        lay_lastfm(&mut file, &was, &now);
        assert!(file.sessions.is_empty());
    }

    #[test]
    fn signing_in_and_out_reach_the_file() {
        let was = signed_in("");
        let mut now = was.clone();
        assert!(now.attribute("app-key"));
        let mut file = was.clone();
        lay_lastfm(&mut file, &was, &now);
        assert_eq!(file, now);

        let was = now.clone();
        now.clear_session("app-key");
        lay_lastfm(&mut file, &was, &now);
        assert!(file.session("app-key").is_none());

        // Signing in again after the entry was taken out by hand.
        let was = now.clone();
        now.connect("app-key", "second".into(), "listener".into());
        file.sessions.clear();
        lay_lastfm(&mut file, &was, &now);
        assert_eq!(file.session("app-key").unwrap().key, "second");
    }

    #[test]
    fn sign_in_failures_read_as_localised_lines() {
        rox_i18n::pin_thread_locale("en-CA");
        let reason = "Invalid API key";

        for step in [super::AuthStep::Token, super::AuthStep::Session] {
            let line = step.failed(reason);

            // A missing key comes back bracketed, so this also proves the key exists.
            assert!(!line.contains('\u{27e6}'), "{line}");
            assert!(
                line.ends_with(reason) && line.len() > reason.len() + 2,
                "{line}"
            );
        }

        let missing = super::reply_missing("session key");
        assert!(
            missing.contains("session key") && !missing.contains('\u{27e6}'),
            "{missing}"
        );
    }

    #[test]
    fn a_token_request_carries_the_key_and_reads_the_token() {
        let token = super::request_token("key", |method, params| {
            assert_eq!(method, "auth.getToken");
            assert_eq!(params.get("api_key").map(String::as_str), Some("key"));
            assert_eq!(params.len(), 1);
            Ok::<_, String>(serde_json::json!({ "token": "t1" }))
        });
        assert_eq!(token, Ok("t1".to_string()));
    }

    #[test]
    fn a_token_request_fails_on_an_error_or_a_reply_without_a_token() {
        rox_i18n::pin_thread_locale("en-CA");

        let refused = super::request_token("key", |_, _| Err("Invalid API key"));
        assert_eq!(refused, Err("Invalid API key".to_string()));

        let empty = super::request_token("key", |_, _| Ok::<_, String>(serde_json::json!({})));
        assert_eq!(empty, Err(super::reply_missing("token")));
    }

    #[test]
    fn a_session_request_sends_the_token_and_reads_key_and_name() {
        let session = super::request_session("key", "t1".to_string(), |method, params| {
            assert_eq!(method, "auth.getSession");
            assert_eq!(params.get("api_key").map(String::as_str), Some("key"));
            assert_eq!(params.get("token").map(String::as_str), Some("t1"));
            Ok::<_, String>(serde_json::json!({ "session": { "key": "sk", "name": "listener" } }))
        });
        assert_eq!(session, Ok(("sk".to_string(), "listener".to_string())));
    }

    #[test]
    fn a_session_reply_missing_a_field_names_it() {
        rox_i18n::pin_thread_locale("en-CA");

        let reply = |value: serde_json::Value| {
            super::request_session("key", "t1".to_string(), move |_, _| Ok::<_, String>(value))
        };
        assert_eq!(
            reply(serde_json::json!({})),
            Err(super::reply_missing("session"))
        );
        assert_eq!(
            reply(serde_json::json!({ "session": { "key": "sk" } })),
            Err(super::reply_missing("session name"))
        );
        assert_eq!(
            reply(serde_json::json!({ "session": { "name": "listener" } })),
            Err(super::reply_missing("session key"))
        );
    }

    use super::*;

    fn track(title: &str) -> (String, String) {
        ("Boards of Canada".to_string(), title.to_string())
    }

    fn watch(duration: f64, played: f64, pos: f64) -> Watch {
        Watch {
            key: TrackKey::from(std::path::PathBuf::from("/music/track.flac")),
            id: None,
            meta: None,
            artist_ids: String::new(),
            duration: Some(duration),
            started: 0,
            played,
            unfiled: 0.0,
            hour: 0,
            context: ListenContext::None,
            last_pos: pos,
            now_playing_sent: false,
            may_scrobble: true,
            listened: false,
            crossed: false,
            scrobbled: false,
            scrobble_at: None,
            live_title: None,
        }
    }

    #[test]
    fn a_song_filed_once_is_not_filed_again_on_the_way_back_through() {
        let station = TrackKey::from(std::path::PathBuf::from("http://example.invalid/live"));
        let other = TrackKey::from(std::path::PathBuf::from("http://example.invalid/other"));
        let song = |name: &str| IcyTitle {
            artist: "Boards of Canada".into(),
            title: name.into(),
        };

        let mut filed = VecDeque::new();
        remember_filed(&mut filed, (station.clone(), song("Roygbiv")));

        assert!(already_filed(&filed, &station, &song("Roygbiv")));
        assert!(!already_filed(&filed, &station, &song("Olson")));
        assert!(
            !already_filed(&filed, &other, &song("Roygbiv")),
            "another station's song is its own"
        );

        remember_filed(&mut filed, (station.clone(), song("Roygbiv")));
        assert_eq!(filed.len(), 1);

        for n in 0..FILED_SONGS {
            remember_filed(&mut filed, (station.clone(), song(&format!("track {n}"))));
        }
        assert_eq!(filed.len(), FILED_SONGS);
        assert!(!already_filed(&filed, &station, &song("Roygbiv")));
    }

    #[test]
    fn a_short_track_counts_as_a_listen_at_half() {
        assert!(Scrobbler::qualifies_listen(&watch(20.0, 10.0, 10.0)));
        assert!(!Scrobbler::qualifies_listen(&watch(20.0, 9.0, 9.0)));
        assert!(
            !Scrobbler::qualifies_listen(&watch(0.0, 5.0, 5.0)),
            "a zero length is unknown, not instant"
        );
    }

    #[test]
    fn a_loop_of_a_short_track_is_back_at_the_top() {
        assert!(
            back_to_the_top(-2.9, 0.05, Some(3.0)),
            "a 3s repeat-one loop"
        );
        assert!(!back_to_the_top(-1.0, 1.0, Some(3.0)), "a nudge back");
        assert!(back_to_the_top(-180.0, 0.2, Some(200.0)));
        assert!(
            !back_to_the_top(-4.0, 0.2, Some(200.0)),
            "a long track keeps the five second window"
        );
        assert!(back_to_the_top(-30.0, 1.0, None));
    }

    #[test]
    fn a_tick_of_playback_counts_and_a_seek_doesnt() {
        assert!(counts_as_listening(true, 0.016));
        assert!(counts_as_listening(true, 1.0));
        assert!(!counts_as_listening(true, 5.0), "a seek forward");
        assert!(!counts_as_listening(true, -0.5), "a seek back");
        assert!(!counts_as_listening(true, 0.0), "nothing moved");
    }

    #[test]
    fn a_paused_step_and_its_blip_dont_count() {
        assert!(!counts_as_listening(false, 0.025));
        assert!(!counts_as_listening(false, 0.1));
    }

    #[test]
    fn the_marker_sits_at_the_threshold_on_a_straight_play() {
        assert_eq!(watch(200.0, 50.0, 50.0).marker(0.5), Some(0.5));
    }

    #[test]
    fn a_seek_forward_pushes_the_crossing_out() {
        assert_eq!(watch(200.0, 50.0, 120.0).marker(0.5), Some(0.85));
    }

    #[test]
    fn a_seek_back_pulls_the_crossing_in() {
        assert_eq!(watch(200.0, 80.0, 30.0).marker(0.5), Some(0.25));
    }

    #[test]
    fn seeked_past_reach_the_marker_disappears() {
        assert_eq!(watch(200.0, 10.0, 150.0).marker(0.5), None);
    }

    #[test]
    fn a_crossed_threshold_pins_the_line() {
        let mut w = watch(200.0, 100.0, 100.0);
        w.scrobble_at = Some(0.5);
        w.last_pos = 180.0;
        assert_eq!(w.marker(0.5), Some(0.5));
    }

    #[test]
    fn no_duration_falls_back_to_the_knob() {
        let mut w = watch(200.0, 0.0, 0.0);
        w.duration = None;
        assert_eq!(w.marker(0.5), Some(0.5));
    }

    #[test]
    fn a_heart_flipped_twice_sends_once() {
        let mut queue = LoveQueue::default();
        queue.push(track("Roygbiv"), true);
        queue.push(track("Roygbiv"), false);
        assert_eq!(queue.len(), 1, "one track, one pending push");
        let (_, love) = queue.take().unwrap();
        assert!(!love.on, "and it carries where the heart ended up");
        assert!(queue.is_empty());
    }

    #[test]
    fn a_retry_never_lands_on_top_of_a_newer_heart() {
        let mut queue = LoveQueue::default();
        queue.push(track("Olson"), true);
        let (key, love) = queue.take().unwrap();
        queue.push(track("Olson"), false);
        queue.retry(
            key,
            Love {
                on: love.on,
                tries: love.tries + 1,
            },
        );
        let (_, pending) = queue.take().unwrap();
        assert!(!pending.on, "the newer heart survives the retry");
        assert_eq!(pending.tries, 0, "and keeps its own full run of attempts");
    }

    #[test]
    fn a_failed_push_climbs_the_backoff_then_stops() {
        let mut queue = LoveQueue::default();
        queue.push(track("Dayvan Cowboy"), true);
        let mut waits = Vec::new();
        while let Some((key, love)) = queue.take() {
            let Some(wait) = LOVE_BACKOFF.get(love.tries).copied() else {
                break;
            };
            waits.push(wait);
            queue.retry(
                key,
                Love {
                    on: love.on,
                    tries: love.tries + 1,
                },
            );
        }
        assert_eq!(waits, LOVE_BACKOFF, "every wait, in order, once each");
        assert!(
            queue.is_empty(),
            "and the push is dropped, not retried forever"
        );
    }

    #[test]
    fn a_watch_only_announces_a_start_when_it_has_tags() {
        let key = TrackKey::from(std::path::PathBuf::from("/music/track.flac"));
        let meta = TrackMeta {
            title: "Roygbiv".into(),
            artist: "Boards of Canada".into(),
            album: "Music Has the Right to Children".into(),
            track_no: 8,
            album_artist: "Boards of Canada".into(),
            year: 1998,
            genre: "Electronic".into(),
            duration_ms: 151_000,
            codec: "flac".into(),
            bitrate_kbps: 900,
            sample_rate_hz: 44_100,
            bit_depth: 16,
            rating: 0,
        };
        let event = started_event(&key, Some(&meta), "", Some(151.0)).expect("tags in hand");
        assert_eq!(event.artist, "Boards of Canada");
        assert_eq!(event.album_artist, "Boards of Canada");
        assert_eq!(event.title, "Roygbiv");
        assert_eq!(event.duration_secs, Some(151.0));
        assert!(started_event(&key, None, "", Some(151.0)).is_none());
    }

    fn station_row(name: &str) -> TrackMeta {
        TrackMeta {
            title: name.into(),
            artist: String::new(),
            album: String::new(),
            track_no: 0,
            album_artist: String::new(),
            year: 0,
            genre: "Jazz".into(),
            duration_ms: 0,
            codec: String::new(),
            bitrate_kbps: 0,
            sample_rate_hz: 0,
            bit_depth: 0,
            rating: 0,
        }
    }

    fn stream_watch(played: f64) -> Watch {
        let mut watch = watch(0.0, played, played);
        watch.duration = None;
        watch
    }

    #[test]
    fn a_plugin_row_scrobbles_only_when_its_record_says_so() {
        let record = |id: &str, scrobble: bool| PluginRecord {
            id: id.into(),
            enabled: true,
            scrobble,
            ..PluginRecord::default()
        };
        let records = [record("loud", true), record("quiet", false)];

        assert!(plugin_scrobbles(&records, "plugin:loud"));
        assert!(!plugin_scrobbles(&records, "plugin:quiet"));

        assert!(!plugin_scrobbles(&records, "plugin:gone"), "no record");
        assert!(!plugin_scrobbles(&[], "plugin:loud"));
    }

    #[test]
    fn only_a_plugin_row_is_asked() {
        for source in ["local", "radio", "subsonic:9f2a1c"] {
            let key = TrackKey {
                source: rox_library::cue::source_id(source),
                path: "sg-1".into(),
                sub: 0,
            };

            assert!(may_scrobble(&key), "{source} scrobbles as before");
        }
    }

    #[test]
    fn a_turnover_files_a_stream_that_played_long_enough() {
        assert!(closes_on_turnover(&stream_watch(60.0)));

        assert!(!closes_on_turnover(&stream_watch(10.0)));

        assert!(!closes_on_turnover(&watch(200.0, 60.0, 60.0)));
    }

    #[test]
    fn a_turnover_files_the_song_against_the_stations_row() {
        let mut watch = stream_watch(60.0);
        watch.id = Some(42);
        watch.meta = Some(live_tags(
            Some(station_row("Jazz Forever")),
            &IcyTitle {
                artist: "Miles Davis".into(),
                title: "So What".into(),
            },
        ));

        let listen = listened_event(&watch);
        assert_eq!(listen.track_id, Some(42), "the station's row played");
        assert_eq!(listen.title, "So What");
        assert_eq!(listen.artist, "Miles Davis");
        assert_eq!(listen.album, "Jazz Forever", "the station stands in");
        assert_eq!(listen.genre, "Jazz", "off the row, not the stream");
        assert_eq!(listen.duration_secs, None, "a stream still has no length");

        let crossed = crossed_event(&watch);
        assert_eq!(crossed.title, "So What");
        assert_eq!(crossed.artist, "Miles Davis");
    }

    const HOUR: i64 = 1_765_000_800;

    #[test]
    fn a_watch_across_an_hour_files_the_hour_that_ended_and_carries_on() {
        let mut watch = watch(600.0, 0.0, 0.0);

        assert!(accrue(&mut watch, 0.5, HOUR + 3_598).is_none());
        assert!(accrue(&mut watch, 1.0, HOUR + 3_599).is_none());

        let ended = accrue(&mut watch, 1.0, HOUR + 3_600).expect("the hour ended");
        assert_eq!((ended.hour, ended.ms), (HOUR, 1_500));

        assert!(accrue(&mut watch, 0.25, HOUR + 3_601).is_none());
        let rest = take_spent(&mut watch).expect("the watch still holds time");
        assert_eq!((rest.hour, rest.ms), (HOUR + 3_600, 1_250));
        assert!(take_spent(&mut watch).is_none(), "filed once");
    }

    #[test]
    fn a_play_short_of_a_listen_still_files_its_time() {
        let mut watch = watch(300.0, 0.0, 0.0);
        for second in 0..20 {
            watch.played += 1.0;
            assert!(accrue(&mut watch, 1.0, HOUR + second).is_none());
        }

        assert!(!Scrobbler::qualifies_listen(&watch));
        let spent = take_spent(&mut watch).expect("time without a listen");
        assert_eq!((spent.hour, spent.ms), (HOUR, 20_000));
    }

    #[test]
    fn a_station_files_its_time_with_or_without_a_song() {
        let station = TrackKey {
            source: rox_library::cue::source_id(rox_library::stations::SOURCE),
            path: "https://host/jazz".into(),
            sub: 0,
        };
        let mut untitled = stream_watch(0.0);
        untitled.key = station.clone();
        untitled.id = Some(42);
        untitled.meta = Some(station_row("Jazz Forever"));
        accrue(&mut untitled, 1.0, HOUR);

        let spent = take_spent(&mut untitled).expect("no titles, still time");
        assert_eq!(spent.track_id, Some(42));
        assert_eq!(
            spent.album, "Jazz Forever",
            "the station stands as the album"
        );
        assert_eq!((spent.title.as_str(), spent.artist.as_str()), ("", ""));
        assert_eq!(spent.ms, 1_000);

        let song = IcyTitle {
            artist: "Miles Davis".into(),
            title: "So What".into(),
        };
        let mut titled = stream_watch(0.0);
        titled.key = station;
        titled.id = Some(42);
        titled.meta = Some(live_tags(Some(station_row("Jazz Forever")), &song));
        titled.live_title = Some(song);
        accrue(&mut titled, 1.0, HOUR);

        let spent = take_spent(&mut titled).expect("a song's time");
        assert_eq!(spent.track_id, Some(42), "still the station's row");
        assert_eq!(spent.album, "Jazz Forever");
        assert_eq!(spent.title, "So What");
        assert_eq!(spent.artist, "Miles Davis");
    }
}
