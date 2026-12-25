//! A sync is scoped to its source string, so it can never reach a local row.
//! Credentials never go in SQLite.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui::{App, Entity, EventEmitter, Global, Task};
use serde::{Deserialize, Serialize};

use rox_core::settings::{AccountsState, PluginRecord, Settings, SubsonicAccount};
use rox_library::TrackRow;
use rox_library::cue::{Origin, PLUGIN_PREFIX};
use rox_library::members;
use rox_library::playlists;
use rox_library::replaygain::ReplayGain;
use rox_library::rusqlite::{self, Connection};
use rox_library::stations::{self, Station};
use rox_library::store;
use rox_net::sources::subsonic::{Server, ServerInfo};
use rox_net::sources::{SourceStation, SourceTrack};
use rox_plugins::Kind;

use crate::catalog::{Library, LibraryEvent};
use crate::lastfm::{Crossed, Scrobbler, Started};
use crate::sources_registry;

const COVER_SIZE: u32 = 512;

const FULL_COVER_SIZE: u32 = 1280;

const RETRY_AFTER: Duration = Duration::from_secs(5 * 60);

const MISSES_SWEEP: usize = 4096;

const SOURCE_PREFIX: &str = "subsonic:";

const MARKS_FILE: &str = "subsonic-marks.json";

const PUSH_BACKOFF: [Duration; 3] = [
    Duration::from_secs(5),
    Duration::from_secs(30),
    Duration::from_secs(120),
];

struct Progress {
    running: AtomicBool,
    done: AtomicUsize,
    total: AtomicUsize,
}

static PROGRESS: Progress = Progress {
    running: AtomicBool::new(false),
    done: AtomicUsize::new(0),
    total: AtomicUsize::new(0),
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SyncOutcome {
    pub tracks: usize,
    pub pruned: usize,
    pub departed: usize,
    pub playlists: usize,
    pub stations: usize,
}

static SYNCING: Mutex<Option<String>> = Mutex::new(None);

static LAUNCH_SYNC: AtomicBool = AtomicBool::new(false);

/// Every sync that ran says how it ended, so an open Settings window can show it.
#[derive(Clone, Debug)]
pub struct SourceSynced {
    pub source: String,
    pub error: Option<String>,
}

impl EventEmitter<SourceSynced> for Library {}

static SYNC_FAILURES: LazyLock<Mutex<HashMap<String, String>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn progress() -> Option<(usize, usize)> {
    if !PROGRESS.running.load(Ordering::Relaxed) {
        return None;
    }

    Some((
        PROGRESS.done.load(Ordering::Relaxed),
        PROGRESS.total.load(Ordering::Relaxed),
    ))
}

pub fn syncing() -> bool {
    PROGRESS.running.load(Ordering::Relaxed)
}

pub fn syncing_source() -> Option<String> {
    SYNCING.lock().ok()?.clone()
}

fn accounts() -> Vec<SubsonicAccount> {
    accounts_state().subsonic_servers
}

#[cfg(not(test))]
fn accounts_state() -> AccountsState {
    Settings::load().accounts
}

/// A test has no accounts. Loading settings here would read the ones on the machine running the
/// suite, and a first load makes the data folder, which CI fails a test for leaving behind.
#[cfg(test)]
fn accounts_state() -> AccountsState {
    AccountsState::default()
}

/// A renderer's record shares the list and may share an id, but it's never a library source.
pub fn is_source(record: &PluginRecord) -> bool {
    record.kind == Kind::Plugin
}

fn plugin_records(records: &[PluginRecord]) -> impl Iterator<Item = &PluginRecord> {
    records.iter().filter(|record| is_source(record))
}

pub fn plugin_source(record: &PluginRecord) -> String {
    format!("{PLUGIN_PREFIX}{}", record.id)
}

fn server_of(account: &SubsonicAccount) -> Option<Server> {
    if account.url.trim().is_empty() {
        return None;
    }

    Some(Server::new(&account.url, &account.user, &account.password))
}

pub fn source_of(account: &SubsonicAccount) -> Option<String> {
    server_of(account).map(|server| server.source_id())
}

pub fn server(index: usize) -> Option<Server> {
    server_of(accounts().get(index)?)
}

/// Everything that reaches a server on the library's behalf goes through
/// here, so a switched-off server is never used.
fn live_servers() -> Vec<Server> {
    accounts()
        .iter()
        .filter(|account| account.enabled)
        .filter_map(server_of)
        .collect()
}

fn live_server(source: &str) -> Option<Server> {
    live_servers()
        .into_iter()
        .find(|server| server.source_id() == source)
}

pub fn publish_labels(accounts: &AccountsState) {
    rox_library::cue::set_source_labels(labels(accounts));
}

fn labels(accounts: &AccountsState) -> HashMap<String, String> {
    let mut labels = HashMap::new();
    labels.insert(
        rox_library::cue::LOCAL.to_string(),
        rox_i18n::t!("metadata-source-local").to_string(),
    );
    labels.insert(
        stations::SOURCE.to_string(),
        rox_i18n::t!("metadata-source-radio").to_string(),
    );
    labels.insert(
        rox_library::unknown::SOURCE.to_string(),
        rox_i18n::t!("metadata-source-unknown").to_string(),
    );

    for account in &accounts.subsonic_servers {
        let Some(source) = source_of(account) else {
            continue;
        };

        let label = account.label();
        if !label.is_empty() {
            labels.insert(source, label);
        }
    }

    for record in plugin_records(&accounts.plugins) {
        if !record.label.is_empty() {
            labels.insert(plugin_source(record), record.label.clone());
        }
    }

    labels
}

pub fn install_registry() {
    for server in accounts().iter().filter_map(server_of) {
        let source = server.source_id();
        let mine = source.clone();

        sources_registry::install(
            &source,
            // Only a switched-on account with this very id signs.
            Box::new(move |remote| {
                let Some(server) = live_server(&mine) else {
                    return;
                };

                remote.headers = server.stream_headers();
                // The salt is fresh per request, so the token only ever goes
                // on here, never into the stored URL.
                remote.url = server.sign(&remote.url);
            }),
        );
    }
}

fn live_in_order(accounts: &AccountsState, present: &dyn Fn(&str) -> bool) -> Vec<String> {
    let servers = accounts
        .subsonic_servers
        .iter()
        .filter(|account| account.enabled)
        .filter_map(source_of);

    let plugins = plugin_records(&accounts.plugins)
        .filter(|record| record.enabled && present(&record.id))
        .map(plugin_source);

    servers.chain(plugins).collect()
}

/// The servers and plugins that are switched on, in their saved order.
pub fn streams() -> Vec<String> {
    live_in_order(&accounts_now(), &crate::plugins::present)
}

pub fn live_ids(accounts: &AccountsState) -> HashSet<String> {
    live_ids_in(accounts, &crate::plugins::present)
}

fn live_ids_in(accounts: &AccountsState, present: &dyn Fn(&str) -> bool) -> HashSet<String> {
    live_in_order(accounts, present).into_iter().collect()
}

struct Kept {
    subsonic: Option<HashSet<String>>,
    plugins: Option<HashSet<String>>,
}

impl Kept {
    fn departs(&self, source: &str) -> bool {
        let kept = if source.starts_with(SOURCE_PREFIX) {
            &self.subsonic
        } else if source.starts_with(PLUGIN_PREFIX) {
            &self.plugins
        } else {
            return false;
        };

        kept.as_ref().is_some_and(|kept| !kept.contains(source))
    }
}

fn kept_ids(accounts: &AccountsState) -> Kept {
    let servers = &accounts.subsonic_servers;
    let subsonic = match servers.is_empty() {
        true => None,
        false => servers.iter().map(source_of).collect(),
    };

    Kept {
        subsonic,
        plugins: kept_plugins(&accounts.plugins),
    }
}

fn kept_plugins(records: &[PluginRecord]) -> Option<HashSet<String>> {
    plugin_records(records).next()?;

    Some(plugin_records(records).map(plugin_source).collect())
}

/// Stops at the first failure, so a lock reaches the caller instead of passing for "none left".
fn drop_departed(conn: &mut Connection, kept: &Kept) -> rusqlite::Result<usize> {
    let departed: Vec<String> = store::sources(conn)?
        .into_iter()
        .map(|(source, _)| source)
        .filter(|source| kept.departs(source))
        .collect();

    let nothing = HashSet::new();
    let mut gone = 0;
    for source in &departed {
        gone += if source.starts_with(PLUGIN_PREFIX) {
            members::remove_source(conn, source)?
        } else {
            store::prune_source(conn, source, &nothing)?
        };
    }
    Ok(gone)
}

fn prune_for(conn: &mut Connection, accounts: &AccountsState) -> usize {
    drop_departed_or_warn(conn, &kept_ids(accounts))
}

fn drop_departed_or_warn(conn: &mut Connection, kept: &Kept) -> usize {
    drop_departed(conn, kept).unwrap_or_else(|e| {
        log::warn!("sources: removing departed rows failed: {e}");
        0
    })
}

/// The rows a launch removed for sources that have left. Runs until one attempt lands, so a
/// lock at launch leaves it for the retry instead of for the next launch.
pub fn depart_at_startup(
    conn: &mut Connection,
    accounts: &AccountsState,
) -> rusqlite::Result<usize> {
    static DONE: AtomicBool = AtomicBool::new(false);

    depart_once(conn, accounts, &DONE)
}

/// The accounts as settings.json has them now, for a retry that runs long after the launch.
pub fn accounts_now() -> AccountsState {
    accounts_state()
}

fn depart_once(
    conn: &mut Connection,
    accounts: &AccountsState,
    done: &AtomicBool,
) -> rusqlite::Result<usize> {
    if syncing() || done.load(Ordering::Relaxed) {
        return Ok(0);
    }

    let gone = drop_departed(conn, &kept_ids(accounts))?;
    done.store(true, Ordering::Relaxed);
    if gone > 0 {
        log::info!("sources: {gone} rows of departed sources removed at startup");
    }

    Ok(gone)
}

pub fn follow_accounts(library: Entity<Library>, cx: &mut App) -> Task<usize> {
    if syncing() {
        return Task::ready(0);
    }

    let accounts = accounts_state();
    let db_path = library.read(cx).db_path();

    cx.spawn(async move |cx| {
        let gone = cx
            .background_executor()
            .spawn(async move {
                match store::open(&db_path) {
                    Ok(mut conn) => prune_for(&mut conn, &accounts),
                    Err(e) => {
                        log::warn!("subsonic: pruning departed rows failed: {e}");
                        0
                    }
                }
            })
            .await;

        library
            .update(cx, |library, cx| library.reload_projection(cx))
            .ok();

        gone
    })
}

pub fn remove(index: usize, library: Entity<Library>, cx: &mut App) -> Task<usize> {
    if syncing() {
        return Task::ready(0);
    }

    let mut accounts = accounts_state();
    if index >= accounts.subsonic_servers.len() {
        return Task::ready(0);
    }

    let removed = accounts.subsonic_servers.remove(index);
    let gone_source = source_of(&removed);

    if let Some(source) = &gone_source {
        sources_registry::forget(source);
    }

    Settings::update(move |s| {
        if index < s.accounts.subsonic_servers.len() {
            s.accounts.subsonic_servers.remove(index);
        }
    });

    let db_path = library.read(cx).db_path();

    cx.spawn(async move |cx| {
        let gone = cx
            .background_executor()
            .spawn(async move {
                let mut conn = match store::open(&db_path) {
                    Ok(conn) => conn,
                    Err(e) => {
                        log::warn!("subsonic: removing a server's rows failed: {e}");
                        return 0;
                    }
                };

                if let Some(source) = &gone_source {
                    forget_marks(source);
                }

                remove_rows(&mut conn, gone_source.as_deref(), &accounts)
            })
            .await;

        library
            .update(cx, |library, cx| library.reload_projection(cx))
            .ok();

        gone
    })
}

fn remove_rows(conn: &mut Connection, source: Option<&str>, left: &AccountsState) -> usize {
    let nothing = HashSet::new();
    let own = source
        .and_then(|source| store::prune_source(conn, source, &nothing).ok())
        .unwrap_or(0);

    let kept = Kept {
        subsonic: left.subsonic_servers.iter().map(source_of).collect(),
        plugins: kept_plugins(&left.plugins),
    };
    let departed = drop_departed_or_warn(conn, &kept);

    own + departed
}

/// The scrobbler only emits these while the shared scrobble switch is on.
pub fn follow_plays(scrobbler: &Entity<Scrobbler>, cx: &mut App) {
    App::subscribe(cx, scrobbler, |_, event: &Started, cx| {
        report_play(&event.key.source, event.key.path.to_str(), None, cx);
    })
    .detach();

    App::subscribe(cx, scrobbler, |_, event: &Crossed, cx| {
        report_play(
            &event.key.source,
            event.key.path.to_str(),
            Some(event.started),
            cx,
        );
    })
    .detach();
}

fn report_play(source: &str, song_id: Option<&str>, played_at: Option<u64>, cx: &mut App) {
    if Origin::of(source) == Origin::Plugin {
        let play = match played_at {
            Some(started) => crate::plugin_plays::Play::Counted { started },
            None => crate::plugin_plays::Play::Started,
        };
        if let Some(key) = song_id {
            crate::plugin_plays::report(source, key, play, cx);
        }

        return;
    }

    let Some(server) = reporter(&accounts_state(), source) else {
        return;
    };

    let Some(song_id) = song_id.map(str::to_string) else {
        return;
    };

    cx.background_executor()
        .spawn(async move {
            if let Err(e) = server.scrobble(&song_id, played_at) {
                log::warn!("subsonic: reporting a play failed: {e}");
            }
        })
        .detach();
}

/// Only the server the track came from hears about it, and only while it's on.
fn reporter(accounts: &AccountsState, source: &str) -> Option<Server> {
    accounts
        .subsonic_servers
        .iter()
        .filter(|account| account.enabled && account.report_plays)
        .filter_map(server_of)
        .find(|server| server.source_id() == source)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Mark {
    starred: bool,
    stars: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Change {
    Star(bool),
    Rate(u8),
}

#[derive(Debug, PartialEq)]
enum Merge<T> {
    Keep,
    Take(T),
    Push(T),
}

/// Whichever side moved since the last sync wins, and rox wins when both did.
fn merge<T: PartialEq + Copy>(server: T, local: T, base: T) -> Merge<T> {
    if server == local {
        Merge::Keep
    } else if local == base {
        Merge::Take(server)
    } else {
        Merge::Push(local)
    }
}

/// With no baseline yet, a mark the server holds counts as the one rox last saw, so the server's wins.
fn first_base(remote: Mark, local: Mark) -> Mark {
    Mark {
        starred: if remote.starred { local.starred } else { false },
        stars: if remote.stars > 0 { local.stars } else { 0 },
    }
}

struct Marked {
    id: i64,
    source: String,
    path: String,
    mark: Mark,
}

fn subsonic_marks(conn: &Connection) -> Vec<Marked> {
    let favourites: HashSet<i64> = playlists::favourite_track_ids(conn)
        .unwrap_or_default()
        .into_iter()
        .collect();

    let Ok(mut stmt) = conn.prepare(
        "SELECT id, source, path, rating FROM tracks WHERE source LIKE 'subsonic:%' AND sub = 0",
    ) else {
        return Vec::new();
    };

    let rows = stmt.query_map([], |row| {
        let id: i64 = row.get(0)?;
        let rating: i64 = row.get(3)?;

        Ok(Marked {
            id,
            source: row.get(1)?,
            path: row.get(2)?,
            mark: Mark {
                starred: favourites.contains(&id),
                stars: rox_library::rating::stars(rating.clamp(0, 100) as u8),
            },
        })
    });

    rows.map(|rows| rows.flatten().collect())
        .unwrap_or_default()
}

/// Returns what the server holds afterwards, which is the next sync's baseline.
/// `was` is `None` on a first sync; an empty map is a baseline with nothing marked.
fn sync_marks(
    conn: &mut Connection,
    source: &str,
    tracks: &[SourceTrack],
    was: Option<&HashMap<String, Mark>>,
    now: i64,
    mut push: impl FnMut(&str, Change) -> Result<(), String>,
) -> HashMap<String, Mark> {
    let local: HashMap<String, Marked> = subsonic_marks(conn)
        .into_iter()
        .filter(|row| row.source == source)
        .map(|row| (row.path.clone(), row))
        .collect();

    let mut settled = HashMap::new();

    for track in tracks {
        let Some(row) = local.get(&track.id) else {
            continue;
        };

        let remote = Mark {
            starred: track.starred,
            stars: track.rating,
        };
        let base = match was {
            Some(was) => was.get(&track.id).copied().unwrap_or_default(),
            None => first_base(remote, row.mark),
        };
        let mut after = remote;

        match merge(remote.starred, row.mark.starred, base.starred) {
            Merge::Keep => {}

            Merge::Take(on) => {
                if let Err(e) = playlists::set_favourite(conn, row.id, on, now) {
                    log::warn!("subsonic: taking a star failed: {e}");
                }
            }

            Merge::Push(on) => match push(&track.id, Change::Star(on)) {
                Ok(()) => after.starred = on,
                Err(e) => {
                    log::warn!("subsonic: sending a star failed: {e}");
                    after.starred = base.starred;
                }
            },
        }

        match merge(remote.stars, row.mark.stars, base.stars) {
            Merge::Keep => {}

            Merge::Take(stars) => {
                if let Err(e) = store::set_rating(conn, row.id, stars * 20) {
                    log::warn!("subsonic: taking a rating failed: {e}");
                }
            }

            Merge::Push(stars) => match push(&track.id, Change::Rate(stars)) {
                Ok(()) => after.stars = stars,
                Err(e) => {
                    log::warn!("subsonic: sending a rating failed: {e}");
                    after.stars = base.stars;
                }
            },
        }

        if after != Mark::default() {
            settled.insert(track.id.clone(), after);
        }
    }

    settled
}

fn push(server: &Server, song_id: &str, change: Change) -> Result<(), String> {
    match change {
        Change::Star(on) => server.star(song_id, on),
        Change::Rate(stars) => server.set_rating(song_id, stars),
    }
}

type Baselines = HashMap<String, HashMap<String, Mark>>;

/// What each server last said, per song; only starred or rated songs are kept.
fn load_marks() -> Baselines {
    std::fs::read(rox_core::settings::data_dir().join(MARKS_FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn save_marks(all: &Baselines) {
    let path = rox_core::settings::data_dir().join(MARKS_FILE);

    let written = serde_json::to_vec(all)
        .map_err(|e| e.to_string())
        .and_then(|bytes| std::fs::write(&path, bytes).map_err(|e| e.to_string()));

    if let Err(e) = written {
        log::warn!("subsonic: saving {MARKS_FILE} failed: {e}");
    }
}

fn forget_marks(source: &str) {
    let mut all = load_marks();

    if all.remove(source).is_some() {
        save_marks(&all);
    }
}

static SEEN: Mutex<Option<HashMap<i64, Marked>>> = Mutex::new(None);

pub fn follow_library(library: &Entity<Library>, cx: &mut App) {
    App::subscribe(cx, library, |library, event, cx| match event {
        LibraryEvent::Updated => watch_marks(&library, false, cx),

        LibraryEvent::Rated | LibraryEvent::PlaylistsChanged => watch_marks(&library, true, cx),

        _ => {}
    })
    .detach();
}

/// A reload only reseeds: what a sync wrote came from the server already.
fn watch_marks(library: &Entity<Library>, send: bool, cx: &mut App) {
    let db_path = library.read(cx).db_path();

    let changes = cx.background_executor().spawn(async move {
        // The read below is every Subsonic row, on every library event.
        if !accounts().iter().any(|account| account.enabled) {
            return None;
        }

        let conn = store::open(&db_path).ok()?;
        let now: HashMap<i64, Marked> = subsonic_marks(&conn)
            .into_iter()
            .map(|row| (row.id, row))
            .collect();

        let mut seen = SEEN.lock().ok()?;
        let before = seen.replace(now)?;
        if !send {
            return None;
        }

        Some(changed_marks(&before, seen.as_ref()?))
    });

    cx.spawn(async move |cx| {
        let Some(changes) = changes.await else {
            return;
        };

        cx.update(|cx| queue_pushes(changes, cx)).ok();
    })
    .detach();
}

fn changed_marks(
    before: &HashMap<i64, Marked>,
    now: &HashMap<i64, Marked>,
) -> Vec<(String, String, Change)> {
    let mut changes = Vec::new();

    for (id, row) in now {
        let Some(old) = before.get(id).filter(|old| old.path == row.path) else {
            continue;
        };

        if old.mark.starred != row.mark.starred {
            changes.push((
                row.source.clone(),
                row.path.clone(),
                Change::Star(row.mark.starred),
            ));
        }

        if old.mark.stars != row.mark.stars {
            changes.push((
                row.source.clone(),
                row.path.clone(),
                Change::Rate(row.mark.stars),
            ));
        }
    }

    changes
}

#[derive(Default)]
struct Pushes {
    queue: BTreeMap<(String, String, bool), (Change, usize)>,
    sending: bool,
}

impl Global for Pushes {}

/// Keyed per song and field, so only the latest change to each is ever sent.
fn queue_pushes(changes: Vec<(String, String, Change)>, cx: &mut App) {
    let pushes = cx.default_global::<Pushes>();

    for (source, song_id, change) in changes {
        let field = matches!(change, Change::Star(_));
        pushes.queue.insert((source, song_id, field), (change, 0));
    }

    drain_pushes(cx);
}

fn drain_pushes(cx: &mut App) {
    let pushes = cx.default_global::<Pushes>();
    if pushes.sending {
        return;
    }

    let Some((key, (change, tries))) = pushes.queue.pop_first() else {
        return;
    };
    pushes.sending = true;

    let server = live_server(&key.0);

    cx.spawn(async move |cx| {
        let song_id = key.1.clone();
        let result = match server {
            Some(server) => {
                cx.background_executor()
                    .spawn(async move { push(&server, &song_id, change) })
                    .await
            }

            None => Ok(()),
        };

        let wait = match result {
            Ok(()) => None,

            Err(e) => match PUSH_BACKOFF.get(tries) {
                Some(wait) => {
                    let requeue = (key, (change, tries + 1));
                    cx.update(|cx| {
                        let queue = &mut cx.default_global::<Pushes>().queue;
                        queue.entry(requeue.0).or_insert(requeue.1);
                    })
                    .ok();

                    Some(*wait)
                }

                None => {
                    log::warn!("subsonic: sending {change:?} gave up: {e}");
                    None
                }
            },
        };

        if let Some(wait) = wait {
            cx.background_executor().timer(wait).await;
        }

        cx.update(|cx| {
            cx.default_global::<Pushes>().sending = false;
            drain_pushes(cx);
        })
        .ok();
    })
    .detach();
}

/// Names a switched-on server for the lyrics it holds; a local track never gets here.
pub fn lyrics_label(source: &str) -> Option<String> {
    accounts()
        .iter()
        .filter(|account| account.enabled)
        .find(|account| source_of(account).as_deref() == Some(source))
        .map(SubsonicAccount::label)
}

static STRUCTURED_LYRICS: LazyLock<Mutex<HashMap<String, bool>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn lyrics(
    source: &str,
    song_id: &str,
    artist: &str,
    title: &str,
) -> Result<Option<(String, bool)>, String> {
    let Some(server) = live_server(source) else {
        return Ok(None);
    };

    if structured_lyrics(&server) {
        return server.lyrics(song_id);
    }

    if artist.is_empty() || title.is_empty() {
        return Ok(None);
    }

    Ok(server
        .lyrics_by_name(artist, title)?
        .map(|text| (text, false)))
}

/// Asked once per server per launch: the answer only changes with a server upgrade.
fn structured_lyrics(server: &Server) -> bool {
    let source = server.source_id();

    let cached = STRUCTURED_LYRICS
        .lock()
        .ok()
        .and_then(|seen| seen.get(&source).copied());
    if let Some(known) = cached {
        return known;
    }

    // Only a server that says it speaks OpenSubsonic is asked for its extensions.
    let answer = match server.ping() {
        Ok(info) if !info.open_subsonic => Some(false),
        Ok(_) => server
            .extensions()
            .ok()
            .map(|names| names.iter().any(|name| name == "songLyrics")),
        Err(_) => None,
    };

    if let (Some(answer), Ok(mut seen)) = (answer, STRUCTURED_LYRICS.lock()) {
        seen.insert(source, answer);
    }

    answer.unwrap_or(false)
}

pub fn hidden_sources(accounts: &AccountsState) -> impl Fn(&str) -> bool {
    let live = live_ids(accounts);

    move |source| hides(&live, source)
}

fn hides(live: &HashSet<String>, source: &str) -> bool {
    let switchable = source.starts_with(SOURCE_PREFIX) || source.starts_with(PLUGIN_PREFIX);

    switchable && !live.contains(source)
}

pub fn ping(index: usize, cx: &App) -> Task<Result<ServerInfo, String>> {
    let server = server(index);

    cx.background_executor().spawn(async move {
        let server = server.ok_or_else(|| rox_i18n::t!("sources-error-no-server").to_string())?;

        server.ping()
    })
}

pub fn sync(
    index: usize,
    library: Entity<Library>,
    cx: &mut App,
) -> Task<Result<SyncOutcome, String>> {
    let Some(server) = server(index) else {
        return Task::ready(Err(rox_i18n::t!("sources-error-no-server").to_string()));
    };

    if PROGRESS.running.swap(true, Ordering::SeqCst) {
        return Task::ready(Err(rox_i18n::t!("sources-error-sync-running").to_string()));
    }

    PROGRESS.done.store(0, Ordering::Relaxed);
    PROGRESS.total.store(0, Ordering::Relaxed);

    let source = server.source_id();
    if let Ok(mut syncing) = SYNCING.lock() {
        *syncing = Some(source.clone());
    }

    // Install the registry first: a re-pointed account's new rows would
    // otherwise have no authorizer until the next launch.
    install_registry();

    let db_path = library.read(cx).db_path();
    let accounts = accounts_state();

    cx.spawn(async move |cx| {
        let outcome = cx
            .background_executor()
            .spawn(async move {
                let mut conn = store::open(&db_path).map_err(|e| e.to_string())?;

                run(&server, &accounts, &mut conn)
            })
            .await;

        PROGRESS.running.store(false, Ordering::Relaxed);
        if let Ok(mut syncing) = SYNCING.lock() {
            *syncing = None;
        }

        let synced_source = source.clone();
        if let Ok(mut failures) = SYNC_FAILURES.lock() {
            match &outcome {
                Ok(_) => failures.remove(&source),
                Err(e) => failures.insert(source.clone(), e.clone()),
            };
        }

        if outcome.is_ok() {
            let now = now_secs();
            Settings::update(move |s| {
                if let Some(account) = s
                    .accounts
                    .subsonic_servers
                    .iter_mut()
                    .find(|account| source_of(account).as_deref() == Some(source.as_str()))
                {
                    account.last_sync = now;
                }
            });

            library
                .update(cx, |library, cx| library.reload_projection(cx))
                .ok();
        }

        // Last, so a row redrawn on this already reads the new sync time.
        let synced = SourceSynced {
            source: synced_source,
            error: outcome.as_ref().err().cloned(),
        };
        library.update(cx, |_, cx| cx.emit(synced)).ok();

        outcome
    })
}

/// The last sync of this server failed with this, until one succeeds.
pub fn sync_failure(account: &SubsonicAccount) -> Option<String> {
    let source = source_of(account)?;

    SYNC_FAILURES.lock().ok()?.get(&source).cloned()
}

/// Once per launch, after the library's first load so the walk doesn't compete with it.
pub fn sync_at_launch(library: &Entity<Library>, cx: &mut App) {
    cx.subscribe(library, |library, event, cx| {
        if !matches!(event, LibraryEvent::Updated) {
            return;
        }

        let loaded = {
            let catalog = library.read(cx);
            catalog.projection().is_some() && catalog.busy().is_none()
        };
        if !loaded || LAUNCH_SYNC.swap(true, Ordering::SeqCst) {
            return;
        }

        sync_all(library, cx);
    })
    .detach();
}

fn sync_all(library: Entity<Library>, cx: &mut App) {
    let due: Vec<(usize, String)> = accounts()
        .iter()
        .enumerate()
        .filter(|(_, account)| account.enabled && account.sync_at_launch)
        .filter(|(_, account)| server_of(account).is_some())
        .map(|(index, account)| (index, account.label()))
        .collect();

    cx.spawn(async move |cx| {
        for (index, label) in due {
            // Sync Now may have the one sync slot; take this server after it.
            while syncing() {
                cx.background_executor().timer(Duration::from_secs(1)).await;
            }

            let Ok(task) = cx.update(|cx| sync(index, library.clone(), cx)) else {
                return;
            };

            let Err(e) = task.await else {
                continue;
            };

            log::warn!("subsonic: syncing {label} at launch failed: {e}");

            let line = rox_i18n::t!("settings-integrations-subsonic-sync-failed", error = e);
            library
                .update(cx, |library, cx| {
                    library.show_status(format!("{label}: {line}"), cx)
                })
                .ok();
        }
    })
    .detach();
}

fn run(
    server: &Server,
    accounts: &AccountsState,
    conn: &mut Connection,
) -> Result<SyncOutcome, String> {
    let source = server.source_id();

    let tracks = server.catalog(|done, total| {
        PROGRESS.done.store(done, Ordering::Relaxed);
        PROGRESS.total.store(total, Ordering::Relaxed);
    })?;

    let now = now_secs();
    let rows: Vec<TrackRow> = tracks.iter().map(|track| row_for(track, now)).collect();

    let keep: HashSet<String> = tracks.iter().map(|track| track.id.clone()).collect();
    let (pruned, departed) = reconcile(conn, &source, &rows, &keep, accounts)?;

    let mut all_marks = load_marks();
    let was = all_marks.remove(&source);
    let settled = sync_marks(conn, &source, &tracks, was.as_ref(), now, |id, change| {
        push(server, id, change)
    });
    all_marks.insert(source.clone(), settled);
    save_marks(&all_marks);

    let playlists = sync_playlists(server, conn, &source, now);
    let stations = sync_stations(server, conn);

    Ok(SyncOutcome {
        tracks: rows.len(),
        pruned,
        departed,
        playlists,
        stations,
    })
}

fn reconcile(
    conn: &mut Connection,
    source: &str,
    rows: &[TrackRow],
    keep: &HashSet<String>,
    accounts: &AccountsState,
) -> Result<(usize, usize), String> {
    store::upsert_source_rows(conn, source, rows).map_err(|e| e.to_string())?;

    let pruned = store::prune_source(conn, source, keep).map_err(|e| e.to_string())?;
    let departed = prune_for(conn, accounts);

    Ok((pruned, departed))
}

fn sync_playlists(server: &Server, conn: &mut Connection, source: &str, now: i64) -> usize {
    let Ok(remote) = server.playlists() else {
        return 0;
    };

    let existing: HashSet<String> = playlists::list(conn)
        .unwrap_or_default()
        .into_iter()
        .map(|playlist| playlist.name)
        .collect();

    let mut created = 0;
    for list in remote {
        if list.name.is_empty() || existing.contains(&list.name) {
            continue;
        }

        let track_ids: Vec<i64> = list
            .track_ids
            .iter()
            .filter_map(|id| store::id_for_path(conn, source, id).ok().flatten())
            .collect();

        if track_ids.is_empty() {
            continue;
        }

        let Ok(playlist_id) = playlists::create(conn, &list.name, now) else {
            continue;
        };

        if playlists::add(conn, playlist_id, &track_ids, now).is_ok() {
            created += 1;
        }
    }

    created
}

fn sync_stations(server: &Server, conn: &mut Connection) -> usize {
    let Ok(remote) = server.radio_stations() else {
        return 0;
    };

    let found: Vec<Station> = remote.iter().map(station_for).collect();
    if found.is_empty() {
        return 0;
    }

    match stations::put(conn, &found) {
        Ok(()) => found.len(),
        Err(e) => {
            log::warn!("subsonic: writing {} stations failed: {e}", found.len());
            0
        }
    }
}

fn station_for(station: &SourceStation) -> Station {
    Station {
        url: station.stream_url.clone(),
        name: station.name.clone(),
        genre: String::new(),
    }
}

pub fn art(thumbs: &Mutex<Connection>, key: &str) -> Option<Vec<u8>> {
    rox_library::thumbs::thumbnail(thumbs, Path::new(key)).or_else(|| cover(thumbs, key))
}

/// Only a key a switched-on server has a row under reaches a server: never
/// hand one a local path as a song id.
pub fn cover(thumbs: &Mutex<Connection>, key: &str) -> Option<Vec<u8>> {
    if std::fs::metadata(key).is_ok() {
        return None;
    }

    let now = Instant::now();
    if MISSES.lock().ok()?.recent(key, now) {
        return None;
    }

    let found = fetch_cover(thumbs, key);

    if let Ok(mut misses) = MISSES.lock() {
        match found {
            Some(_) => misses.forget(key),
            None => misses.note(key, now),
        }
    }

    found
}

fn fetch_cover(thumbs: &Mutex<Connection>, key: &str) -> Option<Vec<u8>> {
    let accounts = accounts_state();
    let live = live_in_order(&accounts, &crate::plugins::present);
    if live.is_empty() {
        return None;
    }

    let library = store::open(&rox_core::settings::data_dir().join("library.db")).ok()?;
    let source = live
        .into_iter()
        .find(|source| matches!(store::id_for_path(&library, source, key), Ok(Some(_))))?;

    match Origin::of(&source) {
        Origin::Subsonic => {
            let bytes = subsonic_cover(&accounts, &source, key, COVER_SIZE)?;
            let thumbs = thumbs.lock().ok()?;

            rox_library::thumbs::store_bytes(&thumbs, &bytes, key)
        }

        Origin::Plugin => plugin_thumb(thumbs, &source, key),

        Origin::Local | Origin::Radio | Origin::Unknown => None,
    }
}

fn subsonic_cover(accounts: &AccountsState, source: &str, key: &str, size: u32) -> Option<Vec<u8>> {
    let server = accounts
        .subsonic_servers
        .iter()
        .filter_map(server_of)
        .find(|server| server.source_id() == source)?;

    let cover_id = server.cover_id(key).ok()?;
    if cover_id.is_empty() {
        return None;
    }

    server.cover(&cover_id, size).ok()
}

pub fn full_cover(source: &str, key: &str) -> Option<Vec<u8>> {
    let accounts = accounts_state();
    let live = live_in_order(&accounts, &crate::plugins::present);
    if !live.iter().any(|id| id == source) {
        return None;
    }

    let miss = format!("{}|full", plugin_thumb_key(source, key));
    let now = Instant::now();
    if MISSES.lock().ok()?.recent(&miss, now) {
        return None;
    }

    let found = match Origin::of(source) {
        Origin::Subsonic => subsonic_cover(&accounts, source, key, FULL_COVER_SIZE),
        Origin::Plugin => crate::plugins::cover(source, key, FULL_COVER_SIZE),
        Origin::Local | Origin::Radio | Origin::Unknown => None,
    };

    if let Ok(mut misses) = MISSES.lock() {
        match found {
            Some(_) => misses.forget(&miss),
            None => misses.note(&miss, now),
        }
    }

    found
}

fn plugin_thumb(thumbs: &Mutex<Connection>, source: &str, key: &str) -> Option<Vec<u8>> {
    let thumb = plugin_thumb_key(source, key);

    if let Some(stored) = rox_library::thumbs::thumbnail(thumbs, Path::new(&thumb)) {
        return Some(stored);
    }

    let bytes = crate::plugins::cover(source, key, COVER_SIZE)?;
    let thumbs = thumbs.lock().ok()?;

    rox_library::thumbs::store_square(&thumbs, &bytes, &thumb)
}

pub fn plugin_thumb_key(source: &str, key: &str) -> String {
    format!("{source}|{key}")
}

pub fn plugin_cover(thumbs: &Mutex<Connection>, source: &str, key: &str) -> Option<Vec<u8>> {
    let thumb = plugin_thumb_key(source, key);
    let now = Instant::now();
    if MISSES.lock().ok()?.recent(&thumb, now) {
        return None;
    }

    let found = plugin_thumb(thumbs, source, key);

    if let Ok(mut misses) = MISSES.lock() {
        match found {
            Some(_) => misses.forget(&thumb),
            None => misses.note(&thumb, now),
        }
    }

    found
}

struct Misses(HashMap<String, Instant>);

static MISSES: LazyLock<Mutex<Misses>> = LazyLock::new(|| Mutex::new(Misses(HashMap::new())));

impl Misses {
    fn recent(&self, key: &str, now: Instant) -> bool {
        self.0
            .get(key)
            .is_some_and(|at| now.saturating_duration_since(*at) < RETRY_AFTER)
    }

    fn note(&mut self, key: &str, now: Instant) {
        if self.0.len() >= MISSES_SWEEP {
            self.0
                .retain(|_, at| now.saturating_duration_since(*at) < RETRY_AFTER);
        }

        self.0.insert(key.to_string(), now);
    }

    fn forget(&mut self, key: &str) {
        self.0.remove(key);
    }
}

fn row_for(track: &SourceTrack, now: i64) -> TrackRow {
    TrackRow {
        path: track.id.clone(),
        sub: 0,
        cue: None,
        remote_url: track.stream_url.clone(),
        remote_live: false,
        title: track.title.clone(),
        artist: track.artist.clone(),
        album_artist: track.album_artist.clone(),
        album: track.album.clone(),
        title_sort: String::new(),
        artist_sort: String::new(),
        album_artist_sort: String::new(),
        album_sort: String::new(),
        genre: track.genre.clone(),
        comment: String::new(),
        composer: String::new(),
        recording_id: String::new(),
        isrc: String::new(),
        month: 0,
        day: 0,
        year: track.year,
        disc_no: track.disc_no,
        track_no: track.track_no,
        duration_ms: track.duration_ms,
        codec: track.codec.clone(),
        bitrate_kbps: track.bitrate_kbps,
        sample_rate_hz: 0,
        bit_depth: 0,
        rating: 0,
        replay_gain: ReplayGain::default(),
        bpm: None,
        size: track.size.max(0) as u64,
        mtime: now,
        ..Default::default()
    }
}

pub fn row_count(conn: &Connection, source: &str) -> usize {
    store::sources(conn)
        .unwrap_or_default()
        .into_iter()
        .find(|(name, _)| name == source)
        .map(|(_, count)| count)
        .unwrap_or(0)
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track() -> SourceTrack {
        SourceTrack {
            id: "sg-1".into(),
            title: "Jynweythek".into(),
            artist: "Aphex Twin".into(),
            album_artist: "Aphex Twin".into(),
            album: "Drukqs".into(),
            genre: "Electronic".into(),
            year: 2001,
            disc_no: 1,
            track_no: 1,
            duration_ms: 109_000,
            codec: "flac".into(),
            bitrate_kbps: 533,
            size: 7_261_184,
            stream_url: "https://music.example.com/rest/stream.view?id=sg-1&format=raw".into(),
            cover_id: "al-1".into(),
            starred: false,
            rating: 0,
        }
    }

    #[test]
    fn a_song_becomes_a_row_keyed_on_its_server_id() {
        let row = row_for(&track(), 1_700_000_000);

        assert_eq!(row.path, "sg-1");
        assert_eq!(row.sub, 0);
        assert_eq!(row.title, "Jynweythek");
        assert_eq!(row.album_artist, "Aphex Twin");
        assert_eq!(row.year, 2001);
        assert_eq!(row.disc_no, 1);
        assert_eq!(row.duration_ms, 109_000);
        assert_eq!(row.codec, "flac");
        assert_eq!(row.size, 7_261_184);
        assert_eq!(row.mtime, 1_700_000_000);

        assert_eq!(
            row.remote_url,
            "https://music.example.com/rest/stream.view?id=sg-1&format=raw"
        );
        assert!(!row.remote_url.contains("&t="));
        assert!(!row.remote_live);
    }

    #[test]
    fn a_sparse_song_maps_the_way_an_untagged_file_would() {
        let mut sparse = track();
        sparse.year = 0;
        sparse.disc_no = 0;
        sparse.genre = String::new();
        sparse.bitrate_kbps = 0;

        let row = row_for(&sparse, 0);

        assert_eq!(row.year, 0);
        assert_eq!(row.disc_no, 0);
        assert_eq!(row.genre, "");
        assert_eq!(row.bitrate_kbps, 0);

        assert!(!row.replay_gain.any());
        assert!(row.bpm.is_none());
        assert_eq!(row.sample_rate_hz, 0);
        assert_eq!(row.bit_depth, 0);
        assert!(row.cue.is_none());
    }

    #[test]
    fn a_server_station_keeps_its_url_as_the_identity() {
        let station = station_for(&SourceStation {
            id: "ir-2".into(),
            name: "HBR1.com - Dream Factory".into(),
            stream_url: "http://ubuntu.hbr1.com:19800/ambient.aac".into(),
            home_page: "http://www.hbr1.com/".into(),
        });

        assert_eq!(station.url, "http://ubuntu.hbr1.com:19800/ambient.aac");
        assert_eq!(station.name, "HBR1.com - Dream Factory");
        assert!(station.genre.is_empty());
    }

    #[test]
    fn a_negative_size_reads_as_nothing_rather_than_wrapping() {
        let mut odd = track();
        odd.size = -1;

        assert_eq!(row_for(&odd, 0).size, 0);
    }

    #[test]
    fn the_prefix_is_the_one_a_server_files_under() {
        let server = Server::new("https://music.example.com", "andrew", "pw");

        assert!(server.source_id().starts_with(SOURCE_PREFIX));
    }

    fn account(enabled: bool, url: &str) -> SubsonicAccount {
        SubsonicAccount {
            enabled,
            url: url.to_string(),
            user: "andrew".into(),
            password: "pw".into(),
            ..SubsonicAccount::default()
        }
    }

    fn id(url: &str) -> String {
        source_of(&account(true, url)).expect("an address")
    }

    fn plugin(id: &str, enabled: bool) -> PluginRecord {
        PluginRecord {
            id: id.to_string(),
            enabled,
            label: "Demo".into(),
            ..PluginRecord::default()
        }
    }

    fn state(servers: &[SubsonicAccount], plugins: &[PluginRecord]) -> AccountsState {
        AccountsState {
            subsonic_servers: servers.to_vec(),
            plugins: plugins.to_vec(),
            ..AccountsState::default()
        }
    }

    fn servers(servers: &[SubsonicAccount]) -> AccountsState {
        state(servers, &[])
    }

    const HOME: &str = "https://home.example.com";
    const WORK: &str = "https://work.example.com";

    fn library(sources: &[&str]) -> Connection {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();

        let now = 1_700_000_000;
        let mut local = row_for(&track(), now);
        local.path = "/music/aphex/01.flac".into();
        local.remote_url = String::new();
        store::upsert_source_rows(&mut conn, "local", &[local]).unwrap();

        for source in sources {
            let rows = ["sg-1", "sg-2"].map(|id| {
                let mut song = track();
                song.id = id.into();
                row_for(&song, now)
            });
            store::upsert_source_rows(&mut conn, source, &rows).unwrap();
        }

        conn
    }

    fn count(conn: &Connection, source: &str) -> usize {
        row_count(conn, source)
    }

    #[test]
    fn a_sync_drops_the_rows_the_old_address_left_behind() {
        let home = id(HOME);
        let mut conn = library(&[&home, "subsonic:old"]);

        let mut kept = track();
        kept.id = "sg-1".into();
        let rows = [row_for(&kept, 1_700_000_100)];
        let keep = HashSet::from(["sg-1".to_string()]);

        let (pruned, departed) = reconcile(
            &mut conn,
            &home,
            &rows,
            &keep,
            &servers(&[account(true, HOME)]),
        )
        .unwrap();

        assert_eq!(pruned, 1, "the song the server stopped listing");
        assert_eq!(departed, 2, "both rows of the address the account left");

        assert_eq!(count(&conn, &home), 1);
        assert_eq!(count(&conn, "subsonic:old"), 0);
        assert_eq!(count(&conn, "local"), 1, "a sync never reaches a local row");
    }

    #[test]
    fn a_sync_leaves_the_other_servers_alone() {
        let (home, work) = (id(HOME), id(WORK));
        let mut conn = library(&[&home, &work]);
        let accounts = servers(&[account(true, HOME), account(false, WORK)]);

        let rows = [row_for(&track(), 1_700_000_100)];
        let keep = HashSet::from(["sg-1".to_string()]);
        let (_, departed) = reconcile(&mut conn, &home, &rows, &keep, &accounts).unwrap();

        assert_eq!(departed, 0);
        assert_eq!(count(&conn, &work), 2);
    }

    #[test]
    fn another_source_is_left_alone() {
        let home = id(HOME);
        let mut conn = library(&[&home, "subsonic:old"]);
        let mut station = track();
        station.id = "ir-1".into();
        store::upsert_source_rows(&mut conn, "radio", &[row_for(&station, 0)]).unwrap();

        let kept = Kept {
            subsonic: Some(HashSet::from([home.clone()])),
            plugins: None,
        };
        assert_eq!(drop_departed(&mut conn, &kept).unwrap(), 2);

        assert_eq!(count(&conn, "radio"), 1);
        assert_eq!(count(&conn, "local"), 1);
        assert_eq!(count(&conn, &home), 2);
    }

    #[test]
    fn a_switched_off_server_keeps_its_rows() {
        let home = id(HOME);
        let mut conn = library(&[&home, "subsonic:old"]);

        assert_eq!(prune_for(&mut conn, &servers(&[account(false, HOME)])), 2);

        assert_eq!(count(&conn, &home), 2);
        assert_eq!(count(&conn, "subsonic:old"), 0);
    }

    #[test]
    fn an_unsure_list_prunes_nothing() {
        let mut conn = library(&[&id(HOME), "subsonic:old"]);

        assert_eq!(
            prune_for(
                &mut conn,
                &servers(&[account(true, HOME), account(true, "   ")])
            ),
            0
        );
        assert_eq!(prune_for(&mut conn, &servers(&[])), 0);

        assert_eq!(count(&conn, "subsonic:old"), 2);
    }

    #[test]
    fn removing_a_server_takes_its_rows_and_only_its() {
        let (home, work) = (id(HOME), id(WORK));
        let mut conn = library(&[&home, &work, "subsonic:old"]);

        let gone = remove_rows(&mut conn, Some(&home), &servers(&[account(false, WORK)]));

        assert_eq!(gone, 4, "its own two and the two nobody names");
        assert_eq!(count(&conn, &home), 0);
        assert_eq!(count(&conn, "subsonic:old"), 0);
        assert_eq!(count(&conn, &work), 2);
        assert_eq!(count(&conn, "local"), 1);
    }

    #[test]
    fn removing_the_last_server_takes_every_subsonic_row() {
        let home = id(HOME);
        let mut conn = library(&[&home, "subsonic:old"]);

        assert_eq!(remove_rows(&mut conn, Some(&home), &servers(&[])), 4);

        assert_eq!(count(&conn, &home), 0);
        assert_eq!(count(&conn, "subsonic:old"), 0);
        assert_eq!(count(&conn, "local"), 1);
    }

    #[test]
    fn only_switched_on_servers_browse() {
        let (home, work) = (id(HOME), id(WORK));
        let live = live_ids_in(
            &servers(&[account(true, HOME), account(false, WORK)]),
            &|_| true,
        );

        assert!(!hides(&live, &home));
        assert!(hides(&live, &work));
        assert!(hides(&live, "subsonic:old"));

        for source in ["local", "radio"] {
            assert!(!hides(&live, source));
            assert!(!hides(&HashSet::new(), source));
        }
    }

    #[test]
    fn the_side_that_moved_since_the_last_sync_wins() {
        assert_eq!(merge(4, 4, 0), Merge::Keep);
        assert_eq!(merge(4, 0, 0), Merge::Take(4), "only the server moved");
        assert_eq!(merge(0, 3, 0), Merge::Push(3), "only rox moved");
        assert_eq!(merge(4, 3, 2), Merge::Push(3), "both moved, rox wins");
        assert_eq!(
            merge(false, true, true),
            Merge::Take(false),
            "unstarred elsewhere"
        );
    }

    fn remote(id: &str, starred: bool, rating: u8) -> SourceTrack {
        SourceTrack {
            id: id.into(),
            starred,
            rating,
            ..track()
        }
    }

    fn marks_of(conn: &Connection, source: &str) -> HashMap<String, Mark> {
        subsonic_marks(conn)
            .into_iter()
            .filter(|row| row.source == source)
            .map(|row| (row.path, row.mark))
            .collect()
    }

    fn mark(starred: bool, stars: u8) -> Mark {
        Mark { starred, stars }
    }

    /// sg-1 is marked only in rox; sg-2 is starred and rated 5 on the server, rated 2 in rox.
    fn conflicted() -> (Connection, String) {
        let home = id(HOME);
        let mut conn = library(&[&home]);
        let ids: Vec<i64> = ["sg-1", "sg-2"]
            .map(|path| store::id_for_path(&conn, &home, path).unwrap().unwrap())
            .into();

        playlists::set_favourite(&mut conn, ids[0], true, 0).unwrap();
        store::set_rating(&conn, ids[0], 60).unwrap();
        store::set_rating(&conn, ids[1], 40).unwrap();

        (conn, home)
    }

    fn conflicted_server() -> [SourceTrack; 2] {
        [remote("sg-1", false, 0), remote("sg-2", true, 5)]
    }

    #[test]
    fn a_first_sync_lets_the_server_win_a_conflict_and_sends_rox_s_own() {
        let (mut conn, home) = conflicted();

        let mut sent = Vec::new();
        let settled = sync_marks(
            &mut conn,
            &home,
            &conflicted_server(),
            None,
            0,
            |id, change| {
                sent.push((id.to_string(), change));
                Ok(())
            },
        );

        assert_eq!(
            sent,
            vec![
                ("sg-1".to_string(), Change::Star(true)),
                ("sg-1".to_string(), Change::Rate(3)),
            ],
            "only marks the server doesn't hold go out"
        );

        let local = marks_of(&conn, &home);
        assert_eq!(local["sg-1"], mark(true, 3));
        assert_eq!(
            local["sg-2"],
            mark(true, 5),
            "the server's star and rating replace rox's"
        );

        assert_eq!(settled["sg-1"], mark(true, 3));
        assert_eq!(settled["sg-2"], mark(true, 5));
    }

    #[test]
    fn an_empty_baseline_still_lets_rox_win_a_conflict() {
        let (mut conn, home) = conflicted();

        let mut sent = Vec::new();
        let was = HashMap::new();
        sync_marks(
            &mut conn,
            &home,
            &conflicted_server(),
            Some(&was),
            0,
            |id, change| {
                sent.push((id.to_string(), change));
                Ok(())
            },
        );

        assert!(sent.contains(&("sg-2".to_string(), Change::Rate(2))));
        assert_eq!(
            marks_of(&conn, &home)["sg-2"],
            mark(true, 2),
            "rox keeps its rating"
        );
    }

    #[test]
    fn a_change_the_server_never_got_is_sent_again_next_sync() {
        let home = id(HOME);
        let mut conn = library(&[&home]);
        let id = store::id_for_path(&conn, &home, "sg-1").unwrap().unwrap();
        store::set_rating(&conn, id, 80).unwrap();

        let server = [remote("sg-1", false, 2)];
        let was = HashMap::from([("sg-1".to_string(), mark(false, 2))]);

        let settled = sync_marks(&mut conn, &home, &server, Some(&was), 0, |_, _| {
            Err("no connection".into())
        });
        assert_eq!(settled["sg-1"], mark(false, 2), "the baseline stays put");
        assert_eq!(
            marks_of(&conn, &home)["sg-1"],
            mark(false, 4),
            "rox keeps its own"
        );

        let mut sent = Vec::new();
        sync_marks(
            &mut conn,
            &home,
            &server,
            Some(&settled),
            0,
            |id, change| {
                sent.push((id.to_string(), change));
                Ok(())
            },
        );
        assert_eq!(sent, vec![("sg-1".to_string(), Change::Rate(4))]);
    }

    #[test]
    fn an_unstar_on_the_server_reaches_rox() {
        let home = id(HOME);
        let mut conn = library(&[&home]);
        let id = store::id_for_path(&conn, &home, "sg-1").unwrap().unwrap();
        playlists::set_favourite(&mut conn, id, true, 0).unwrap();

        let was = HashMap::from([("sg-1".to_string(), mark(true, 0))]);
        let settled = sync_marks(
            &mut conn,
            &home,
            &[remote("sg-1", false, 0)],
            Some(&was),
            0,
            |_, _| panic!("nothing to send"),
        );

        assert_eq!(marks_of(&conn, &home)["sg-1"], mark(false, 0));
        assert!(settled.is_empty(), "an unmarked song isn't kept");
    }

    #[test]
    fn only_a_mark_that_moved_is_pushed_live() {
        let row = |id: i64, starred: bool, stars: u8| {
            (
                id,
                Marked {
                    id,
                    source: "subsonic:a".into(),
                    path: format!("sg-{id}"),
                    mark: mark(starred, stars),
                },
            )
        };

        let before = HashMap::from([row(1, false, 0), row(2, true, 3)]);
        let now = HashMap::from([row(1, true, 0), row(2, true, 3), row(3, true, 5)]);

        assert_eq!(
            changed_marks(&before, &now),
            vec![(
                "subsonic:a".to_string(),
                "sg-1".to_string(),
                Change::Star(true)
            )],
            "a row that wasn't there before came from a sync"
        );
    }

    #[test]
    fn a_play_goes_only_to_the_server_it_came_from() {
        let (home, work) = (id(HOME), id(WORK));
        let mut quiet = account(true, WORK);
        quiet.report_plays = false;

        let accounts = servers(&[account(true, HOME), quiet]);

        let heard = reporter(&accounts, &home).map(|server| server.source_id());
        assert_eq!(heard, Some(home));

        assert!(reporter(&accounts, &work).is_none(), "its reporting is off");
        assert!(reporter(&accounts, "local").is_none());
        assert!(reporter(&accounts, "subsonic:old").is_none());

        let off = servers(&[account(false, HOME)]);
        assert!(reporter(&off, &id(HOME)).is_none(), "a switched-off server");
    }

    #[test]
    fn a_switched_off_plugin_hides_its_rows_and_keeps_them() {
        let mut conn = library(&["plugin:demo"]);

        let off = state(&[], &[plugin("demo", false)]);
        assert!(hides(&live_ids_in(&off, &|_| true), "plugin:demo"));

        assert_eq!(prune_for(&mut conn, &off), 0);
        assert_eq!(count(&conn, "plugin:demo"), 2);

        let on = state(&[], &[plugin("demo", true)]);
        assert!(!hides(&live_ids_in(&on, &|_| true), "plugin:demo"));
    }

    #[test]
    fn a_plugin_with_no_record_hides_and_departs() {
        let mut conn = library(&["plugin:demo", "plugin:other"]);
        let left = state(&[], &[plugin("other", true)]);

        assert!(hides(&live_ids_in(&left, &|_| true), "plugin:demo"));

        assert_eq!(prune_for(&mut conn, &left), 2);
        assert_eq!(count(&conn, "plugin:demo"), 0);
        assert_eq!(count(&conn, "plugin:other"), 2);
        assert_eq!(count(&conn, "local"), 1);
    }

    #[test]
    fn a_missing_plugins_rows_hide_and_stay() {
        let mut conn = library(&["plugin:demo"]);
        let on = state(&[], &[plugin("demo", true)]);

        assert!(hides(&live_ids_in(&on, &|_| false), "plugin:demo"));
        assert!(!hides(&live_ids_in(&on, &|id| id == "demo"), "plugin:demo"));

        assert_eq!(prune_for(&mut conn, &on), 0);
        assert_eq!(
            depart_once(&mut conn, &on, &AtomicBool::new(false)).unwrap(),
            0,
            "deleting the folder is how many people update a plugin"
        );
        assert_eq!(count(&conn, "plugin:demo"), 2);
    }

    #[test]
    fn a_departing_plugin_takes_its_membership_with_its_rows() {
        let mut conn = library(&[]);
        let tracks: Vec<members::PluginTrack> = ["a", "b"]
            .map(|key| members::PluginTrack {
                key: key.into(),
                title: key.into(),
                ..Default::default()
            })
            .into();
        members::set_collection(&mut conn, "plugin:demo", "liked", &tracks).unwrap();
        members::pick(&mut conn, "plugin:demo", &tracks[..1]).unwrap();
        members::pick(&mut conn, "plugin:other", &tracks[..1]).unwrap();

        let left = state(&[], &[plugin("other", true)]);
        assert_eq!(prune_for(&mut conn, &left), 2);

        assert_eq!(count(&conn, "plugin:demo"), 0);
        assert!(
            members::collections(&conn, "plugin:demo")
                .unwrap()
                .is_empty()
        );
        assert_eq!(count(&conn, "plugin:other"), 1);
        assert_eq!(
            members::collections(&conn, "plugin:other").unwrap().len(),
            1
        );
    }

    #[test]
    fn a_record_removed_while_closed_departs_on_the_next_start() {
        let mut conn = library(&["plugin:demo", "plugin:other"]);
        let done = AtomicBool::new(false);

        assert_eq!(
            depart_once(&mut conn, &state(&[], &[plugin("other", true)]), &done).unwrap(),
            2
        );
        assert_eq!(count(&conn, "plugin:demo"), 0);
        assert_eq!(count(&conn, "plugin:other"), 2);

        let mut again = library(&["plugin:demo"]);
        assert_eq!(
            depart_once(&mut again, &state(&[], &[plugin("other", true)]), &done).unwrap(),
            0
        );
        assert_eq!(count(&again, "plugin:demo"), 2);
    }

    #[test]
    fn no_records_at_all_departs_nothing_under_plugins() {
        let mut conn = library(&["plugin:demo"]);

        assert_eq!(
            depart_once(&mut conn, &state(&[], &[]), &AtomicBool::new(false)).unwrap(),
            0
        );
        assert_eq!(count(&conn, "plugin:demo"), 2);
    }

    #[test]
    fn a_disabled_records_rows_stay_through_the_start() {
        let mut conn = library(&["plugin:demo"]);

        let left = state(&[], &[plugin("demo", false)]);
        assert_eq!(
            depart_once(&mut conn, &left, &AtomicBool::new(false)).unwrap(),
            0
        );
        assert_eq!(count(&conn, "plugin:demo"), 2);
    }

    #[test]
    fn a_failed_startup_prune_runs_again_until_one_lands() {
        let done = AtomicBool::new(false);
        let left = state(&[], &[plugin("other", true)]);

        // No tracks table stands in for a lock: the read fails, so nothing is marked done.
        let mut unreadable = Connection::open_in_memory().unwrap();
        assert!(depart_once(&mut unreadable, &left, &done).is_err());
        assert!(!done.load(Ordering::Relaxed));

        let mut conn = library(&["plugin:demo"]);
        assert_eq!(depart_once(&mut conn, &left, &done).unwrap(), 2);
        assert!(done.load(Ordering::Relaxed));
        assert_eq!(count(&conn, "plugin:demo"), 0);
    }

    #[test]
    fn no_plugin_records_prunes_no_plugin_rows() {
        let home = id(HOME);
        let mut conn = library(&[&home, "plugin:demo"]);

        assert_eq!(prune_for(&mut conn, &servers(&[account(true, HOME)])), 0);
        assert_eq!(remove_rows(&mut conn, Some(&home), &servers(&[])), 2);

        assert_eq!(count(&conn, "plugin:demo"), 2);
    }

    #[test]
    fn plugin_records_leave_subsonic_rows_to_the_accounts() {
        let mut conn = library(&["subsonic:old", "plugin:demo"]);

        assert_eq!(
            prune_for(&mut conn, &state(&[], &[plugin("demo", true)])),
            0
        );

        assert_eq!(count(&conn, "subsonic:old"), 2);
    }

    #[test]
    fn every_plugin_record_names_its_rows() {
        let named = labels(&state(&[], &[plugin("demo", true), plugin("off", false)]));

        assert_eq!(named.get("plugin:demo").map(String::as_str), Some("Demo"));
        assert_eq!(named.get("plugin:off").map(String::as_str), Some("Demo"));
        assert!(!named.contains_key("plugin:gone"));
    }

    #[test]
    fn a_missed_cover_waits_out_the_retry_window() {
        let mut misses = Misses(HashMap::new());
        let then = Instant::now();

        assert!(!misses.recent("sg-1", then));

        misses.note("sg-1", then);

        assert!(misses.recent("sg-1", then + Duration::from_secs(30)));
        assert!(!misses.recent("sg-2", then));

        assert!(!misses.recent("sg-1", then + RETRY_AFTER));

        misses.forget("sg-1");
        assert!(!misses.recent("sg-1", then));
    }

    #[test]
    fn a_crowded_miss_list_sheds_only_what_expired() {
        let mut misses = Misses(HashMap::new());
        let then = Instant::now();

        for n in 0..MISSES_SWEEP {
            misses.note(&format!("old-{n}"), then);
        }

        let later = then + RETRY_AFTER;
        misses.note("fresh", later);

        assert_eq!(misses.0.len(), 1);
        assert!(misses.recent("fresh", later));
    }
}
