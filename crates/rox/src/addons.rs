//! The index's sha256 comes from the same origin as the file, so it proves nothing about it.

use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, PoisonError, RwLock};
use std::time::{Duration, SystemTime};

use gpui::{App, Global, Task};
use semver::{Prerelease, Version};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use rox_core::settings::{self, WorkspaceBundle, roxw};
use rox_net::download::{self, Failure, Progress};
use rox_net::sources::addons::{self as wire, Index, Kind, Origin, Record, Summary};
use rox_panel_api::panel;
use rox_panel_api::toast::Toast;
use rox_plugins::package;
use rox_services::plugins as host;

use crate::startup::updates::CURRENT;

pub(crate) const ORIGIN: &str = settings::ADDONS_ORIGIN;

const INDEX_FILE: &str = "index.json";
const INSTALLED_FILE: &str = "installed.json";
const INCOMING: &str = "incoming";
const PREVIEWS: &str = "previews";
const ELSEWHERE: &str = "elsewhere";

#[derive(Debug)]
pub(crate) enum Problem {
    Net(Failure),
    NoIndex,
    NoSuchPackage(String),
    TooNew { need: Version, have: Version },
    NoBuild { here: String, builds: Vec<String> },
    Busy(String),
    Package(String),
    Interrupted(&'static str),
    Other(String),
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Problem::Net(failure) => write!(f, "{failure}"),
            Problem::NoIndex => write!(f, "there's no add-ons index yet"),
            Problem::NoSuchPackage(id) => write!(f, "there's no package {id} in Add-ons"),
            Problem::TooNew { need, have } => {
                write!(
                    f,
                    "this package needs rox {need} or newer, and this is {have}"
                )
            }
            Problem::NoBuild { here, builds } if builds.is_empty() => {
                write!(f, "this package doesn't run on {here}")
            }
            Problem::NoBuild { here, builds } => write!(
                f,
                "this package doesn't run on {here}, only on {}",
                builds.join(", ")
            ),
            Problem::Busy(id) => write!(f, "{id} is still installing"),
            Problem::Package(detail) | Problem::Other(detail) => write!(f, "{detail}"),
            Problem::Interrupted(why) => write!(f, "{why}"),
        }
    }
}

impl From<Failure> for Problem {
    fn from(failure: Failure) -> Self {
        Problem::Net(failure)
    }
}

/// Only the Settings list and settings.json write this, so nothing a package, link or socket
/// sends can move it. It starts at the default, so a process that never sets the listings,
/// like a test, doesn't take the default for a move and reach for the data folder.
static ADDRESSES: LazyLock<RwLock<Vec<String>>> =
    LazyLock::new(|| RwLock::new(vec![ORIGIN.to_string()]));

pub(crate) fn set_addresses(list: &[String]) {
    *ADDRESSES.write().unwrap_or_else(PoisonError::into_inner) = trimmed(list);
    note_unreadable(list);
}

/// The listings moved while rox runs. False when it already read those.
pub(crate) fn readdress(list: &[String], cx: &mut App) -> bool {
    if !swap_addresses(&ADDRESSES, list) {
        return false;
    }

    let hosts: Vec<&str> = list.iter().map(|address| address.trim()).collect();
    log::info!("addons: listings set to [{}]", hosts.join(", "));
    note_unreadable(list);

    moved(cx);
    true
}

fn trimmed(list: &[String]) -> Vec<String> {
    list.iter()
        .map(|address| address.trim().to_string())
        .collect()
}

fn swap_addresses(addresses: &RwLock<Vec<String>>, list: &[String]) -> bool {
    let list = trimmed(list);
    let mut addresses = addresses.write().unwrap_or_else(PoisonError::into_inner);
    if *addresses == list {
        return false;
    }

    *addresses = list;
    true
}

/// Only a hand edit to settings.json gets one past the Settings list. It's left out.
fn note_unreadable(list: &[String]) {
    for address in list
        .iter()
        .filter(|address| origin_for(address.trim()).is_err())
    {
        log::warn!(
            "addons: leaving out {:?}, it isn't an address rox can use",
            address.chars().take(80).collect::<String>()
        );
    }
}

/// The listings in Settings order, each once.
fn origins() -> Vec<Origin> {
    #[cfg(debug_assertions)]
    if let Ok(text) = std::env::var("ROX_ADDONS_ORIGIN") {
        return Origin::new(&text).ok().into_iter().collect();
    }

    let addresses = ADDRESSES
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    origins_for(&addresses)
}

fn origins_for(addresses: &[String]) -> Vec<Origin> {
    let mut origins: Vec<Origin> = Vec::new();

    for origin in addresses
        .iter()
        .filter_map(|address| origin_for(address.trim()).ok())
    {
        if !origins.contains(&origin) {
            origins.push(origin);
        }
    }

    origins
}

fn origin_for(address: &str) -> Result<Origin, Problem> {
    if address.is_empty() {
        return Origin::new(ORIGIN).map_err(Problem::Other);
    }

    Origin::user(address)
        .map_err(|_| Problem::Other("the Add-ons address in Settings isn't one rox can use".into()))
}

/// The address as the list keeps it, or None when it isn't one rox can use.
pub(crate) fn plain_address(address: &str) -> Option<String> {
    origin_for(address.trim())
        .ok()
        .map(|origin| origin.as_str().to_string())
}

pub(crate) fn is_own(address: &str) -> bool {
    plain_address(address).as_deref() == Some(ORIGIN)
}

pub(crate) fn has_listings() -> bool {
    !origins().is_empty()
}

fn origin_key(origin: &Origin) -> String {
    match origin.as_str() == ORIGIN {
        true => String::new(),
        false => origin.as_str().to_string(),
    }
}

/// An entry's key in the window: `<kind>/<id>` for rox's own listing, with the origin after it
/// for another, so two listings carrying the same package stay two entries.
pub(crate) fn entry_key(origin: &str, name: &str) -> String {
    match origin.is_empty() {
        true => name.to_string(),
        false => format!("{name}@{origin}"),
    }
}

/// A listing named by its key, held to the ones in Settings: a key that comes back from the
/// window never reaches an origin the user didn't list.
fn listed_origin(key: &str) -> Result<Origin, Problem> {
    origins()
        .into_iter()
        .find(|origin| origin_key(origin) == key)
        .ok_or_else(|| Problem::Other("that add-ons listing isn't in Settings".into()))
}

/// Each listing's site, where its packages and the steps to add one live, named by its host.
pub(crate) fn websites() -> Vec<(String, String)> {
    origins()
        .iter()
        .map(|origin| (origin.host().to_string(), format!("{}/", origin.as_str())))
        .collect()
}

fn origin_dir(origin: &Origin) -> PathBuf {
    let root = settings::addons_dir();
    match origin.as_str() == ORIGIN {
        true => root,
        false => root.join(ELSEWHERE).join(preview_name(origin.as_str())),
    }
}

fn index_path(origin: &Origin) -> PathBuf {
    origin_dir(origin).join(INDEX_FILE)
}

fn installed_path() -> PathBuf {
    settings::addons_dir().join(INSTALLED_FILE)
}

// ── The index ──

/// One listing's index: the one its origin last served, or the copy kept for it.
#[derive(Clone)]
pub(crate) struct Kept {
    pub origin: Origin,
    /// `origin_key`: empty for rox's own.
    pub key: String,
    pub index: Arc<Index>,
}

impl Kept {
    pub(crate) fn new(origin: Origin, index: Index) -> Kept {
        Kept {
            key: origin_key(&origin),
            origin,
            index: Arc::new(index),
        }
    }

    /// The host an entry names when it isn't from rox's own listing.
    pub(crate) fn host(&self) -> Option<String> {
        (!self.key.is_empty()).then(|| self.origin.host().to_string())
    }
}

fn load_one(origin: &Origin) -> Option<Kept> {
    let text = read_capped(&index_path(origin), wire::INDEX_MAX)?;
    let index = wire::parse_index(&text).ok()?;

    Some(Kept::new(origin.clone(), index))
}

/// Every listing's kept copy, in Settings order. A listing with none is left out.
pub(crate) fn load_all() -> Vec<Kept> {
    let kept: Vec<Kept> = origins().iter().filter_map(load_one).collect();
    *SAVED.write().unwrap_or_else(PoisonError::into_inner) = kept.clone();

    kept
}

static SAVED: RwLock<Vec<Kept>> = RwLock::new(Vec::new());

fn keep(kept: &Kept) {
    let mut saved = SAVED.write().unwrap_or_else(PoisonError::into_inner);
    saved.retain(|other| other.origin != kept.origin);
    saved.push(kept.clone());
}

/// The indexes in memory for the listings in Settings, in Settings order. Reads no file.
pub(crate) fn kept() -> Vec<Kept> {
    let saved = SAVED.read().unwrap_or_else(PoisonError::into_inner);

    origins()
        .iter()
        .filter_map(|origin| saved.iter().find(|kept| kept.origin == *origin).cloned())
        .collect()
}

pub(crate) enum Listed {
    /// The entry, and the key of the listing it's from.
    Entry(Box<Summary>, String),
    Unlisted,
    NoIndex,
}

/// The listing `from` names when it has the package, else the first in Settings order that does.
pub(crate) fn listed(kind: Kind, id: &str, from: Option<&str>) -> Listed {
    listed_in(has_listings(), &kept(), kind, id, from)
}

fn listed_in(listings: bool, kept: &[Kept], kind: Kind, id: &str, from: Option<&str>) -> Listed {
    if !listings {
        return Listed::Unlisted;
    }
    if kept.is_empty() {
        return Listed::NoIndex;
    }

    let has = |kept: &&Kept| kept.index.get(kind, id).is_some();
    let named = from.and_then(|from| kept.iter().filter(has).find(|kept| kept.key == from));

    match named.or_else(|| kept.iter().find(has)) {
        Some(kept) => match kept.index.get(kind, id) {
            Some(summary) => Listed::Entry(Box::new(summary.clone()), kept.key.clone()),
            None => Listed::Unlisted,
        },
        None => Listed::Unlisted,
    }
}

pub(crate) fn prime(cx: &mut App) {
    cx.background_executor()
        .spawn(async move {
            load_all();
        })
        .detach();
}

fn read_capped(path: &Path, cap: u64) -> Option<String> {
    String::from_utf8(read_bytes_capped(path, cap)?).ok()
}

fn read_bytes_capped(path: &Path, cap: u64) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(cap + 1)
        .read_to_end(&mut bytes)
        .ok()?;

    (bytes.len() as u64 <= cap).then_some(bytes)
}

/// A listing that didn't answer, and whether a kept copy lists in its place.
pub(crate) struct Missed {
    pub origin: Origin,
    pub problem: Problem,
    pub saved: bool,
}

#[derive(Default)]
pub(crate) struct Refreshed {
    /// Every listing with an index, fetched or kept, in Settings order.
    pub kept: Vec<Kept>,
    pub missed: Vec<Missed>,
    pub fetched: usize,
    pub listings: usize,
}

pub(crate) fn refresh(cx: &mut App) -> Task<Refreshed> {
    let fetching = cx.background_executor().spawn(async move { refresh_now() });

    cx.spawn(async move |cx| {
        let refreshed = fetching.await;
        if refreshed.fetched > 0 {
            cx.update(landed).ok();
        }

        refreshed
    })
}

/// Each listing is fetched on its own thread and fails on its own.
pub(crate) fn refresh_now() -> Refreshed {
    let origins = origins();
    let fetched: Vec<Result<Kept, Problem>> = std::thread::scope(|scope| {
        let running: Vec<_> = origins
            .iter()
            .map(|origin| scope.spawn(move || fetch_one(origin)))
            .collect();

        running
            .into_iter()
            .map(|thread| {
                thread
                    .join()
                    .unwrap_or_else(|_| Err(Problem::Interrupted("the fetch stopped")))
            })
            .collect()
    });

    let mut refreshed = Refreshed {
        listings: origins.len(),
        ..Refreshed::default()
    };
    for (origin, fetched) in origins.into_iter().zip(fetched) {
        match fetched {
            Ok(kept) => {
                refreshed.fetched += 1;
                refreshed.kept.push(kept);
            }

            Err(problem) => {
                log::warn!("addons: refreshing {}: {problem}", origin.host());

                let saved = load_one(&origin);
                if let Some(saved) = &saved {
                    keep(saved);
                }

                refreshed.missed.push(Missed {
                    origin,
                    problem,
                    saved: saved.is_some(),
                });
                refreshed.kept.extend(saved);
            }
        }
    }

    if refreshed.fetched > 0 {
        edit_installs(|installs| installs.checked_at = crate::startup::updates::now());
    }
    note_updates();

    refreshed
}

fn fetch_one(origin: &Origin) -> Result<Kept, Problem> {
    let text = wire::fetch_index_text(origin)?;
    let index = wire::parse_index(&text).map_err(Failure::Unreadable)?;

    for reason in &index.dropped {
        log::warn!("addons: index {}: {reason}", origin.host());
    }

    write_atomic(&index_path(origin), text.as_bytes()).map_err(Problem::Other)?;
    prune_previews(origin, &index);

    log::info!(
        "addons: {} packages at {}",
        index.packages.len(),
        origin.host()
    );

    let kept = Kept::new(origin.clone(), index);
    keep(&kept);
    Ok(kept)
}

pub(crate) fn moved(cx: &mut App) {
    let reading = cx.background_executor().spawn(async move {
        load_all();
        note_updates();
    });

    cx.spawn(async move |cx| {
        reading.await;
        cx.update(|cx| {
            crate::addons_window::origin_moved(cx);
            cx.refresh_windows();
        })
        .ok();
    })
    .detach();
}

pub(crate) fn landed(cx: &mut App) {
    crate::addons_window::refreshed(cx);
    cx.refresh_windows();
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }

    let tmp = path.with_extension("json.tmp");
    let written = rox_package::fresh::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }

    written.map_err(|e| format!("{}: {e}", path.display()))
}

// ── Records and previews ──

pub(crate) fn fetch_record(
    from: &str,
    kind: Kind,
    id: &str,
    cx: &App,
) -> Task<Result<Record, Problem>> {
    let (from, id) = (from.to_string(), id.to_string());

    cx.background_executor().spawn(async move {
        let record = wire::fetch_record(&listed_origin(&from)?, kind, &id)?;

        // Only reached once the wire has checked the id is a slug.
        for reason in &record.dropped {
            log::warn!("addons: record {}: {reason}", wire::name(kind, &id));
        }

        Ok(record)
    })
}

/// The bytes are still undecoded: the caller decodes under its own pixel cap.
pub(crate) fn preview(from: &str, path: &str) -> Result<Vec<u8>, String> {
    let origin = listed_origin(from).map_err(|e| e.to_string())?;
    let url = origin.resolve(path)?;
    let file = origin_dir(&origin).join(PREVIEWS).join(preview_name(&url));

    if let Some(bytes) = read_bytes_capped(&file, wire::PREVIEW_MAX) {
        let _ = std::fs::File::options()
            .write(true)
            .open(&file)
            .and_then(|kept| kept.set_modified(SystemTime::now()));

        return Ok(bytes);
    }

    let bytes = wire::fetch_preview(&origin, path).map_err(|e| e.to_string())?;
    if let Err(e) = write_atomic(&file, &bytes) {
        log::warn!("addons: keeping a preview: {e}");
    }

    Ok(bytes)
}

/// A hash of the URL, so nothing the index says ever names a file on disk.
fn preview_name(url: &str) -> String {
    Sha256::digest(url.as_bytes())
        .iter()
        .take(16)
        .map(|b| format!("{b:02x}"))
        .collect()
}

const PREVIEW_KEEP: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// Removes only plain files with the cache's name shape, follows no symlink, never recurses.
fn prune_previews(origin: &Origin, index: &Index) {
    let named: HashSet<String> = index
        .packages
        .iter()
        .filter_map(|summary| summary.preview.as_deref())
        .filter_map(|path| origin.resolve(path).ok())
        .map(|url| preview_name(&url))
        .collect();

    let dir = origin_dir(origin).join(PREVIEWS);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };

    let now = SystemTime::now();
    let mut removed = 0;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();

        // DirEntry's type and metadata describe a symlink itself, not its target.
        let plain = entry.file_type().is_ok_and(|kind| kind.is_file());
        let modified = entry.metadata().and_then(|meta| meta.modified()).ok();

        if plain && stale_preview(&name, modified, &named, now) {
            match std::fs::remove_file(entry.path()) {
                Ok(()) => removed += 1,
                Err(e) => log::warn!("addons: pruning a preview: {e}"),
            }
        }
    }

    if removed > 0 {
        log::info!("addons: pruned {removed} cached previews");
    }
}

fn stale_preview(
    name: &str,
    modified: Option<SystemTime>,
    named: &HashSet<String>,
    now: SystemTime,
) -> bool {
    let ours = name.len() == 32
        && name
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if !ours || named.contains(name) {
        return false;
    }

    modified
        .and_then(|at| now.duration_since(at).ok())
        .is_some_and(|age| age > PREVIEW_KEEP)
}

// ── The record of installs ──

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Installs {
    #[serde(default)]
    checked_at: u64,
    #[serde(default)]
    installed: Vec<Installed>,

    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    dismissed: Vec<Offered>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Offered {
    pub id: String,
    pub kind: Kind,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Installed {
    pub id: String,
    pub kind: Kind,
    pub sha256: String,
    pub file: String,

    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub origin: String,
}

static INSTALLS: Mutex<()> = Mutex::new(());

fn read_installs() -> Installs {
    read_capped(&installed_path(), wire::INDEX_MAX)
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn edit_installs(edit: impl FnOnce(&mut Installs)) {
    let _held = INSTALLS.lock().unwrap_or_else(PoisonError::into_inner);

    let read = read_installs();
    let mut installs = read.clone();
    edit(&mut installs);

    if installs != read {
        settings::write_json(&installed_path(), &installs, "addons installs");
    }
}

pub(crate) fn on_disk(record: &Installed) -> bool {
    settings::data_dir().join(&record.file).is_file()
}

impl Installed {
    pub(crate) fn is(&self, kind: Kind, id: &str) -> bool {
        self.kind == kind && self.id == id
    }

    pub(crate) fn key(&self) -> String {
        wire::name(self.kind, &self.id)
    }
}

fn record(installed: Installed) {
    edit_installs(move |installs| recorded(installs, installed));
}

/// A plugin or a renderer installs over its id's one file, so one record stands for it. A
/// workspace from another listing is a file of its own, and keeps its own record beside the first.
fn recorded(installs: &mut Installs, installed: Installed) {
    installs.installed.retain(|record| {
        let same = record.is(installed.kind, &installed.id)
            && (installed.kind != Kind::Workspace
                || record.origin == installed.origin
                || record.file == installed.file);

        !same
    });
    installs.installed.push(installed);
}

/// Each update, with the key of the listing it comes from.
pub(crate) fn updates() -> Vec<(String, Summary)> {
    updates_from(&kept_or_load())
}

pub(crate) fn updates_from(kept: &[Kept]) -> Vec<(String, Summary)> {
    updates_across(&shelves(kept), &read_installs().installed, CURRENT)
}

type Shelf<'a> = (&'a str, &'a Index);

fn shelves(kept: &[Kept]) -> Vec<Shelf<'_>> {
    kept.iter()
        .map(|kept| (kept.key.as_str(), kept.index.as_ref()))
        .collect()
}

/// The kept indexes when every listing has one in memory, else read again from disk.
fn kept_or_load() -> Vec<Kept> {
    let kept = kept();

    match kept.len() == origins().len() {
        true => kept,
        false => load_all(),
    }
}

/// From one of the listings in Settings. One from a listing taken out gets no update offers.
pub(crate) fn from_a_listing(record: &Installed) -> bool {
    origins()
        .iter()
        .any(|origin| origin_key(origin) == record.origin)
}

/// The listing a file installed from Add-ons came from, from memory.
pub(crate) fn installed_from(path: &Path) -> Option<String> {
    let file = relative_in(&settings::data_dir_unmade(), path);

    FROM.read()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|(kept, _)| *kept == file)
        .map(|(_, origin)| origin.clone())
}

pub(crate) fn installed() -> Vec<Installed> {
    read_installs().installed
}

pub(crate) fn on_record() -> (usize, u64) {
    let installs = read_installs();

    (installs.installed.len(), installs.checked_at)
}

pub(crate) fn forget(path: &Path, cx: &mut App) {
    let file = relative(path);

    let forgetting = cx.background_executor().spawn(async move {
        edit_installs(|installs| forget_in(installs, &file));
        note_updates();
    });

    cx.spawn(async move |cx| {
        forgetting.await;
        cx.update(landed).ok();
    })
    .detach();
}

fn forget_in(installs: &mut Installs, file: &str) {
    installs.installed.retain(|record| record.file != file);
}

// ── How an installed package runs ──

pub(crate) fn installed_tier(kind: Kind, id: &str) -> Option<wire::Tier> {
    let kind = kind.package()?;
    let loaded = host::loaded()
        .into_iter()
        .find(|folder| folder.is(kind, id));
    if let Some(manifest) = loaded.and_then(|folder| folder.manifest) {
        return Some(declared(&manifest.capabilities));
    }

    settings::Settings::load()
        .accounts
        .plugins
        .iter()
        .find(|record| record.is(kind, id) && !record.sandbox.is_empty())
        .map(|record| from_key(&record.sandbox))
}

pub(crate) fn declared(caps: &rox_plugins::manifest::Capabilities) -> wire::Tier {
    let (unconfined, access) = match &caps.renderer {
        Some(cap) => (cap.unconfined, cap.access.clone()),
        None => match rox_plugins::sandbox::plugin_asks(caps) {
            Some(asked) => asked,
            None => return wire::Tier::Unconfined,
        },
    };
    if unconfined {
        return wire::Tier::Unconfined;
    }

    // A manifest that lists hosts says `network` is false, where the index says true beside them.
    let hosts = access.host_list().to_vec();
    let network = access.network || !hosts.is_empty();
    let read = access
        .folders()
        .iter()
        .map(|folder| folder.key().to_string())
        .collect();

    match sandboxed(network, read) {
        wire::Tier::Asks(asks) => wire::Tier::Asks(wire::Asks { hosts, ..asks }),
        tier => tier,
    }
}

fn sandboxed(network: bool, read: Vec<String>) -> wire::Tier {
    match network || !read.is_empty() {
        true => wire::Tier::Asks(wire::Asks {
            network,
            hosts: Vec::new(),
            read,
        }),
        false => wire::Tier::Sandboxed,
    }
}

fn from_key(key: &str) -> wire::Tier {
    let mut words = key.split(' ');

    match words.next() {
        Some("sandboxed") => {}
        Some("unconfined" | "permissions") => return wire::Tier::Unconfined,
        _ => return wire::Tier::Unknown,
    }

    let mut network = false;
    let mut read = Vec::new();
    for word in words.take_while(|word| !word.starts_with("run:") && !word.starts_with("gap:")) {
        match word {
            "network" => network = true,
            word => match word.strip_prefix("read:") {
                Some(folders) => read.extend(folders.split(',').map(str::to_string)),
                None => return wire::Tier::Unknown,
            },
        }
    }

    sandboxed(network, read)
}

pub(crate) fn platform() -> String {
    rox_plugins::manifest::platform()
}

// ── The updates chip ──

static CHIP: RwLock<Vec<Offered>> = RwLock::new(Vec::new());

pub(crate) fn chip_count() -> usize {
    CHIP.read().unwrap_or_else(PoisonError::into_inner).len()
}

static MARKS: RwLock<Vec<(String, bool)>> = RwLock::new(Vec::new());

pub(crate) fn workspace_mark(path: &Path) -> Option<bool> {
    let file = relative(path);

    MARKS
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|(marked, _)| *marked == file)
        .map(|(_, update)| *update)
}

/// Each installed file and the key of the listing it came from.
static FROM: RwLock<Vec<(String, String)>> = RwLock::new(Vec::new());

pub(crate) fn note_updates() {
    let kept = kept_or_load();
    let shelves = shelves(&kept);

    edit_installs(|installs| {
        *MARKS.write().unwrap_or_else(PoisonError::into_inner) =
            marks_in(&installs.installed, &shelves, CURRENT);
        *CHIP.write().unwrap_or_else(PoisonError::into_inner) =
            chip_in(installs, &shelves, CURRENT);
        *FROM.write().unwrap_or_else(PoisonError::into_inner) = installs
            .installed
            .iter()
            .map(|record| (record.file.clone(), record.origin.clone()))
            .collect();
    });
}

fn marks_in(installed: &[Installed], shelves: &[Shelf], current: &str) -> Vec<(String, bool)> {
    let pending: HashSet<String> = updates_across(shelves, installed, current)
        .into_iter()
        .map(|(from, summary)| entry_key(&from, &summary.key()))
        .collect();

    installed
        .iter()
        .filter(|record| record.kind == Kind::Workspace)
        .map(|record| {
            let key = entry_key(&record.origin, &record.key());
            (record.file.clone(), pending.contains(&key))
        })
        .collect()
}

fn chip_in(installs: &mut Installs, shelves: &[Shelf], current: &str) -> Vec<Offered> {
    let pending: Vec<Offered> = updates_across(shelves, &installs.installed, current)
        .into_iter()
        .map(|(_, summary)| Offered {
            id: summary.id,
            kind: summary.kind,
            sha256: summary.latest.sha256,
        })
        .collect();

    installs
        .dismissed
        .retain(|offered| pending.contains(offered));

    pending
        .into_iter()
        .filter(|offered| !installs.dismissed.contains(offered))
        .collect()
}

/// Each listing offers updates only for what was installed from it.
fn updates_across(
    shelves: &[Shelf],
    installed: &[Installed],
    current: &str,
) -> Vec<(String, Summary)> {
    shelves
        .iter()
        .flat_map(|(from, index)| {
            updates_in(index, installed, current, from)
                .into_iter()
                .map(|summary| (from.to_string(), summary))
        })
        .collect()
}

pub(crate) fn dismiss_chip(cx: &mut App) {
    let closed = std::mem::take(&mut *CHIP.write().unwrap_or_else(PoisonError::into_inner));

    cx.background_executor()
        .spawn(async move {
            edit_installs(|installs| {
                for offered in closed {
                    if !installs.dismissed.contains(&offered) {
                        installs.dismissed.push(offered);
                    }
                }
            });
        })
        .detach();
}

fn updates_in(index: &Index, installed: &[Installed], current: &str, from: &str) -> Vec<Summary> {
    installed
        .iter()
        .filter(|record| record.origin == from)
        .filter_map(|record| {
            let summary = index.get(record.kind, &record.id)?;
            let moved = summary.latest.sha256 != record.sha256;

            (moved && runs_here(&summary.latest.min_rox, current).is_ok()).then(|| summary.clone())
        })
        .collect()
}

pub(crate) fn runs_here(min_rox: &str, current: &str) -> Result<(), Problem> {
    let need = Version::parse(min_rox).map_err(|_| {
        Problem::Other("this package's minimum rox version doesn't read".to_string())
    })?;
    let have = Version::parse(current)
        .map_err(|_| Problem::Other(format!("this build's version {current} doesn't read")))?;

    // Semver puts 2.0.0-rc.1 before 2.0.0, and a candidate has to run what its release will.
    let release = Version {
        pre: Prerelease::EMPTY,
        ..have.clone()
    };

    if need > release {
        return Err(Problem::TooNew { need, have });
    }

    Ok(())
}

/// An entry that names no platforms fits them all: a workspace, or an index that doesn't say.
pub(crate) fn built_for(platforms: Option<&[String]>, here: &str) -> bool {
    platforms.is_none_or(|keys| keys.iter().any(|key| key == here))
}

fn builds_here(summary: &Summary, here: &str) -> Result<(), Problem> {
    if built_for(summary.platforms.as_deref(), here) {
        return Ok(());
    }

    Err(Problem::NoBuild {
        here: here.to_string(),
        builds: summary.platforms.clone().unwrap_or_default(),
    })
}

// ── Install ──

#[derive(Default)]
struct Running(Option<(String, Arc<Progress>)>);

impl Global for Running {}

pub(crate) fn running(cx: &App) -> Option<(String, Arc<Progress>)> {
    cx.try_global::<Running>()
        .and_then(|running| running.0.clone())
}

pub(crate) fn cancel(cx: &mut App) {
    if let Some((_, progress)) = running(cx) {
        progress.cancel();
    }
}

enum Stored {
    Workspace(Box<WorkspaceBundle>, Option<Update>),
    Plugin(String, rox_plugins::Kind),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Update {
    pub from: String,
    pub to: String,
    pub notes: String,
}

const NOTES_MAX: usize = 1000;

/// `from` is the key of the listing to install from. Without one, the first listing in
/// Settings that has the package.
pub(crate) fn install(
    name: &str,
    from: Option<String>,
    cx: &mut App,
) -> Task<Result<Installed, Problem>> {
    match start(name, from, cx) {
        Ok(answer) => cx.background_executor().spawn(async move {
            answer
                .recv()
                .await
                .unwrap_or_else(|_| Err(Problem::Interrupted("the install was dropped")))
        }),
        Err(e) => Task::ready(Err(e)),
    }
}

fn start(
    name: &str,
    from: Option<String>,
    cx: &mut App,
) -> Result<async_channel::Receiver<Result<Installed, Problem>>, Problem> {
    // The name may come from a link or a script: checked before it's looked up, logged or pathed.
    let Some((kind, id)) = wire::parse_name(name) else {
        return Err(Problem::Other("that isn't an add-on id".into()));
    };
    let name = wire::name(kind, id);

    if let Some((other, _)) = running(cx) {
        return Err(Problem::Busy(other));
    }

    let from = from.or_else(|| match listed(kind, id, None) {
        Listed::Entry(_, key) => Some(key),
        Listed::Unlisted | Listed::NoIndex => None,
    });
    let key = entry_key(from.as_deref().unwrap_or_default(), &name);

    let progress = Arc::new(Progress::new());
    cx.set_global(Running(Some((key, progress.clone()))));

    cx.on_app_quit({
        let progress = progress.clone();
        move |_| {
            progress.cancel();
            async {}
        }
    })
    .detach();

    let (tx, rx) = async_channel::bounded(1);

    let id = id.to_string();
    cx.spawn(async move |cx| {
        let fetched = cx
            .background_executor()
            .spawn({
                let id = id.clone();
                async move {
                    let kept = kept_or_load();
                    let fetched = fetch_and_store(&kept, kind, &id, from.as_deref(), &progress);
                    let needs = match &fetched {
                        Ok((installed, Stored::Workspace(bundle, _))) => {
                            fetch_needs(&kept, bundle, &installed.origin, &progress)
                        }
                        _ => 0,
                    };

                    fetched.map(|(installed, stored)| (installed, stored, needs))
                }
            })
            .await;

        let outcome = cx
            .update(|cx| {
                cx.set_global(Running(None));

                match fetched {
                    Ok((installed, stored, needs)) => {
                        log::info!("addons: installed {}", installed.key());

                        // The apply card reads what's installed once, so it waits for the scan.
                        match needs {
                            0 => offer(stored, cx),
                            _ => host::rescan_then(cx, move |cx| offer(stored, cx)),
                        }

                        landed(cx);
                        Ok(installed)
                    }
                    Err(e) => {
                        log::warn!("addons: installing {name}: {e}");
                        Err(e)
                    }
                }
            })
            .unwrap_or_else(|_| Err(Problem::Interrupted("rox closed during the install")));

        let _ = tx.send(outcome).await;
    })
    .detach();

    Ok(rx)
}

static NEXT: AtomicU64 = AtomicU64::new(0);

fn incoming_dir() -> PathBuf {
    settings::addons_dir().join(INCOMING)
}

/// The listing an install reads, and its entry. A listing that's named has to carry the package
/// itself, so a workspace's needs never come from a listing it wasn't installed from.
fn pick<'a>(
    kept: &'a [Kept],
    kind: Kind,
    id: &str,
    from: Option<&str>,
) -> Result<(&'a Kept, &'a Summary), Problem> {
    let listing = match from {
        Some(from) => kept.iter().find(|kept| kept.key == from),
        None => kept
            .iter()
            .find(|kept| kept.index.get(kind, id).is_some())
            .or(kept.first()),
    };
    let listing = listing.ok_or(Problem::NoIndex)?;

    let summary = listing
        .index
        .get(kind, id)
        .ok_or_else(|| Problem::NoSuchPackage(wire::name(kind, id)))?;

    Ok((listing, summary))
}

fn fetch_and_store(
    kept: &[Kept],
    kind: Kind,
    id: &str,
    from: Option<&str>,
    progress: &Progress,
) -> Result<(Installed, Stored), Problem> {
    if let Some(from) = from {
        listed_origin(from)?;
    }

    let (listing, summary) = pick(kept, kind, id, from)?;
    runs_here(&summary.latest.min_rox, CURRENT)?;
    builds_here(summary, &platform())?;

    let origin = &listing.origin;
    let source = origin
        .package(&summary.latest.file)
        .map_err(Problem::Other)?;

    let Some(ext) = summary.kind.ext() else {
        return Err(Problem::Package(
            "that kind of package doesn't install".into(),
        ));
    };

    let dir = incoming_dir();
    rox_package::fresh::dir(&dir).map_err(|e| Problem::Other(format!("{}: {e}", dir.display())))?;

    // The name is rox's own. Nothing from the index names a file on disk.
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let file = dir.join(format!("download-{n}.{ext}"));

    download::to_file(
        &source,
        &file,
        summary.latest.bytes,
        &summary.latest.sha256,
        progress,
    )?;

    let earlier = installed()
        .into_iter()
        .find(|record| record.is(summary.kind, &summary.id) && record.origin == listing.key);
    let into = written_over(&settings::data_dir(), summary, earlier.as_ref());

    let moved = earlier
        .as_ref()
        .is_some_and(|record| record.sha256 != summary.latest.sha256);
    let update = match (summary.kind, into.as_deref()) {
        (Kind::Workspace, Some(into)) if moved => Some(update_of(origin, summary, into)),
        _ => None,
    };

    let stored = store(summary, &file, into.as_deref(), update);
    let _ = std::fs::remove_dir_all(&dir);
    let (stored, path) = stored.map_err(Problem::Package)?;

    let installed = Installed {
        id: summary.id.clone(),
        kind: summary.kind,
        sha256: summary.latest.sha256.clone(),
        file: relative(&path),
        origin: listing.key.clone(),
    };
    record(installed.clone());
    note_updates();

    Ok((installed, stored))
}

/// A workspace's renderers and plugins go in beside it, switched off like any other install,
/// and only from the listing the workspace came from. Each one's own switch-on card still asks
/// first. One that fails leaves the workspace installed, and its apply card still names that
/// package as missing.
fn fetch_needs(kept: &[Kept], bundle: &WorkspaceBundle, from: &str, progress: &Progress) -> usize {
    let here = host::loaded();
    let mut fetched = 0;

    for name in crate::workspaces::required(bundle) {
        let Some((kind, id)) = wire::parse_name(&name) else {
            continue;
        };
        let Some(package) = kind.package() else {
            continue;
        };

        // One installed from a file stays as it is.
        if here.iter().any(|folder| folder.is(package, id)) {
            continue;
        }

        match fetch_and_store(kept, kind, id, Some(from), progress) {
            Ok((installed, _)) => {
                log::info!(
                    "addons: installed {} for {:?}",
                    installed.key(),
                    bundle.name
                );
                fetched += 1;
            }
            Err(e) => log::warn!("addons: {:?} needs {name}: {e}", bundle.name),
        }
    }

    fetched
}

fn update_of(origin: &Origin, summary: &Summary, into: &Path) -> Update {
    let from = roxw::read_bundle(into)
        .map(|saved| saved.meta.version)
        .unwrap_or_default();

    let notes = wire::fetch_record(origin, summary.kind, &summary.id)
        .ok()
        .and_then(|record| record.versions.into_iter().next())
        .filter(|newest| newest.sha256 == summary.latest.sha256)
        .map(|newest| newest.notes)
        .unwrap_or_default();

    Update {
        from: rox_package::text::plain(&from, rox_package::text::TITLE_MAX, false),
        to: rox_package::text::plain(&summary.latest.version, rox_package::text::TITLE_MAX, false),
        notes: rox_package::text::plain(&notes, NOTES_MAX, true),
    }
}

/// A workspace update goes over the file it was installed as. A plugin or a renderer
/// installs by its id, so it has no file to name here.
fn written_over(data: &Path, summary: &Summary, earlier: Option<&Installed>) -> Option<PathBuf> {
    let record = earlier.filter(|_| summary.kind == Kind::Workspace)?;

    match replaceable_in(data, record) {
        Ok(path) => Some(path),
        Err(why) => {
            log::warn!(
                "addons: {}: not replacing {:?}, keeping both: {why}",
                summary.key(),
                record.file
            );
            None
        }
    }
}

fn store(
    summary: &Summary,
    file: &Path,
    into: Option<&Path>,
    update: Option<Update>,
) -> Result<(Stored, PathBuf), String> {
    match summary.kind {
        Kind::Workspace => {
            if let Some(into) = into {
                let bundle = crate::workspaces::replace_file(file, into)?;
                log::info!("addons: replaced {}", into.display());

                return Ok((
                    Stored::Workspace(Box::new(bundle), update),
                    into.to_path_buf(),
                ));
            }

            let bundle = crate::workspaces::import_file(file)?;
            let path = crate::workspaces::path_for(&bundle.name);

            Ok((Stored::Workspace(Box::new(bundle), None), path))
        }

        Kind::Plugin | Kind::Renderer => {
            let peek = package::peek(file)?;
            if peek.manifest.id != summary.id {
                return Err(format!(
                    "the package holds another {} than {}",
                    peek.manifest.kind().noun(),
                    summary.id
                ));
            }

            let id = host::install_file(file)?;
            let kind = peek.manifest.kind();
            let path = settings::package_dir(kind).join(format!("{id}.{}", kind.ext()));

            Ok((
                Stored::Plugin(
                    rox_plugins::shown::plain(
                        &peek.manifest.name,
                        rox_plugins::shown::NAME_MAX,
                        false,
                    ),
                    kind,
                ),
                path,
            ))
        }

        Kind::Unknown => Err("that kind of package doesn't install".into()),
    }
}

/// `installed.json` is a file anyone can edit, so its path is checked like any outside path.
fn replaceable_in(data: &Path, record: &Installed) -> Result<PathBuf, String> {
    let (folder, ext) = ("workspaces", roxw::EXT);

    let Some((dir, name)) = record.file.split_once('/') else {
        return Err(format!("the record's file isn't in {folder}/"));
    };
    if dir != folder {
        return Err(format!("the record's file isn't in {folder}/"));
    }

    let ours = settings::assets::flat_name(name)
        && !name.starts_with('.')
        && Path::new(name)
            .extension()
            .is_some_and(|found| found.eq_ignore_ascii_case(ext));
    if !ours {
        return Err("the record's file isn't a plain file name".into());
    }

    let path = data.join(folder).join(name);

    // symlink_metadata describes a link itself, so one is never followed.
    let meta = std::fs::symlink_metadata(&path).map_err(|e| format!("the record's file: {e}"))?;
    if meta.file_type().is_symlink() {
        return Err("the record's file is a symlink".into());
    }
    if !meta.is_file() {
        return Err("the record's file isn't a regular file".into());
    }

    Ok(path)
}

fn relative(path: &Path) -> String {
    relative_in(&settings::data_dir(), path)
}

fn relative_in(data: &Path, path: &Path) -> String {
    let inside = path.strip_prefix(data).unwrap_or(path);

    inside
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn offer(stored: Stored, cx: &mut App) {
    match stored {
        Stored::Workspace(bundle, update) => {
            crate::workspace::with_front_workspace(cx, move |ws, window, cx| {
                match update {
                    Some(update) => ws.offer_update(&bundle, update, cx),
                    None => ws.offer_imported(&bundle, cx),
                }
                window.activate_window();
            });
        }

        Stored::Plugin(name, kind) => {
            host::rescan(cx);
            crate::workspace::with_front_workspace(cx, move |_, window, cx| {
                let page = crate::documents::installed_page(kind);
                rox_panel_api::panel_settings::open_app_page(page, window, cx);
                Toast::new(
                    panel::Tone::Good,
                    rox_i18n::t!("settings-plugins-installed", name = name),
                )
                .show(window, cx);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: &str = "0000000000000000000000000000000000000000000000000000000000000000";
    const NEW: &str = "1111111111111111111111111111111111111111111111111111111111111111";

    fn index(entries: &[(&str, &str, &str)]) -> Index {
        let packages: Vec<serde_json::Value> = entries
            .iter()
            .map(|(id, sha256, min_rox)| {
                serde_json::json!({
                    "id": id,
                    "kind": "workspace",
                    "name": id,
                    "author": "someone",
                    "summary": "One line.",
                    "latest": {
                        "version": "1",
                        "file": format!("files/{id}.roxw"),
                        "bytes": 10,
                        "sha256": sha256,
                        "min_rox": min_rox,
                    },
                })
            })
            .collect();

        wire::parse_index(&serde_json::json!({ "version": 1, "packages": packages }).to_string())
            .unwrap()
    }

    fn installed(id: &str, sha256: &str) -> Installed {
        Installed {
            id: id.to_string(),
            kind: Kind::Workspace,
            sha256: sha256.to_string(),
            file: format!("workspaces/{id}.roxw"),
            origin: String::new(),
        }
    }

    fn ids(summaries: &[Summary]) -> Vec<&str> {
        summaries
            .iter()
            .map(|summary| summary.id.as_str())
            .collect()
    }

    fn newer_than_this_build() -> String {
        let have = Version::parse(CURRENT).unwrap();
        format!("{}.0.0", have.major + 1)
    }

    #[test]
    fn an_update_is_a_changed_hash() {
        let index = index(&[
            ("same", OLD, "1.0.0"),
            ("moved", NEW, "1.0.0"),
            ("unlisted-here", NEW, "1.0.0"),
        ]);
        let records = [
            installed("same", OLD),
            installed("moved", OLD),
            installed("gone-from-index", OLD),
        ];

        assert_eq!(
            ids(&updates_in(&index, &records, CURRENT, "")),
            vec!["moved"]
        );
    }

    #[test]
    fn an_empty_address_is_rox_s_own_addons() {
        let own = origin_for("").unwrap();
        assert_eq!(own.as_str(), ORIGIN);
        assert_eq!(origin_key(&own), "");

        let other = origin_for("https://addons.example").unwrap();
        assert_eq!(origin_key(&other), "https://addons.example");

        assert!(origin_for("http://addons.example").is_err());
        assert!(origin_for("https://addons.example/v1").is_err());
    }

    #[test]
    fn only_the_addons_origin_a_package_came_from_offers_its_update() {
        let index = index(&[("look", NEW, "1.0.0"), ("lamp", NEW, "1.0.0")]);
        let elsewhere = "https://addons.example";
        let records = [
            installed("look", OLD),
            Installed {
                origin: elsewhere.to_string(),
                ..installed("lamp", OLD)
            },
        ];

        assert_eq!(
            ids(&updates_in(&index, &records, CURRENT, "")),
            vec!["look"]
        );
        assert_eq!(
            ids(&updates_in(&index, &records, CURRENT, elsewhere)),
            vec!["lamp"]
        );

        let mut installs = Installs {
            installed: records.to_vec(),
            ..Installs::default()
        };
        assert_eq!(
            chip_in(&mut installs, &[(elsewhere, &index)], CURRENT),
            vec![offered("lamp", NEW)]
        );

        let old: Installed = serde_json::from_str(
            r#"{"id": "look", "kind": "workspace", "sha256": "00", "file": "workspaces/Look.roxw"}"#,
        )
        .unwrap();
        assert_eq!(old.origin, "");
        assert!(!serde_json::to_string(&old).unwrap().contains("origin"));
    }

    #[test]
    fn a_deleted_file_with_a_newer_hash_is_still_an_update() {
        let index = index(&[("kept", NEW, "1.0.0"), ("deleted", NEW, "1.0.0")]);
        let records = [installed("kept", OLD), installed("deleted", OLD)];

        assert_eq!(
            ids(&updates_in(&index, &records, CURRENT, "")),
            vec!["kept", "deleted"]
        );
    }

    #[test]
    fn a_deleted_file_counts_on_the_chip_like_the_updates_tab() {
        let index = index(&[("deleted", NEW, "1.0.0"), ("same", OLD, "1.0.0")]);
        let mut installs = Installs {
            installed: vec![installed("deleted", OLD), installed("same", OLD)],
            ..Installs::default()
        };

        assert_eq!(
            chip_in(&mut installs, &[("", &index)], CURRENT),
            vec![offered("deleted", NEW)]
        );
        assert_eq!(installs.installed.len(), 2);
    }

    #[test]
    fn rox_removing_a_file_forgets_only_its_record() {
        let mut installs = Installs {
            installed: vec![installed("look", OLD), installed("other", OLD)],
            ..Installs::default()
        };

        forget_in(&mut installs, "workspaces/look.roxw");
        assert_eq!(installs.installed, vec![installed("other", OLD)]);

        forget_in(&mut installs, "workspaces/look.roxw");
        assert_eq!(installs.installed.len(), 1);
    }

    #[test]
    fn a_newer_min_rox_is_refused_with_a_reason() {
        let newer = newer_than_this_build();

        let e = runs_here(&newer, CURRENT).unwrap_err();
        assert!(matches!(e, Problem::TooNew { .. }), "{e}");
        let e = e.to_string();
        assert!(e.contains(&newer) && e.contains(CURRENT), "{e}");

        assert!(runs_here(CURRENT, CURRENT).is_ok());
        assert!(runs_here("1.0.0", CURRENT).is_ok());

        let e = runs_here("2.0\nforged log line", CURRENT).unwrap_err();
        assert!(!e.to_string().contains("forged"), "{e}");

        let index = index(&[("ahead", NEW, &newer)]);
        assert!(updates_in(&index, &[installed("ahead", OLD)], CURRENT, "").is_empty());
    }

    #[test]
    fn an_install_for_another_platform_is_refused_with_the_ones_it_has() {
        let mut summary = package("glow", "renderer", NEW);
        assert!(builds_here(&summary, "linux-x86_64").is_ok());

        summary.platforms = Some(vec!["macos-aarch64".into(), "windows-x86_64".into()]);
        assert!(builds_here(&summary, "windows-x86_64").is_ok());

        let e = builds_here(&summary, "linux-x86_64").unwrap_err();
        assert!(matches!(e, Problem::NoBuild { .. }), "{e}");
        let e = e.to_string();
        assert!(
            e.contains("linux-x86_64") && e.contains("macos-aarch64"),
            "{e}"
        );

        summary.platforms = Some(Vec::new());
        assert!(builds_here(&summary, "linux-x86_64").is_err());
    }

    #[test]
    fn a_candidate_runs_what_its_release_will() {
        assert!(runs_here("2.0.0", "2.0.0-rc.1").is_ok());
        assert!(runs_here("1.9.0", "2.0.0-rc.1").is_ok());

        for newer in ["2.0.1", "2.1.0", "3.0.0"] {
            let e = runs_here(newer, "2.0.0-rc.1").unwrap_err().to_string();
            assert!(e.contains(newer) && e.contains("2.0.0-rc.1"), "{e}");
        }
    }

    fn offered(id: &str, sha256: &str) -> Offered {
        Offered {
            id: id.to_string(),
            kind: Kind::Workspace,
            sha256: sha256.to_string(),
        }
    }

    const NEWER: &str = "2222222222222222222222222222222222222222222222222222222222222222";

    #[test]
    fn a_dismissed_update_stays_dismissed() {
        let index = index(&[("aurora", NEW, "1.0.0")]);
        let mut installs = Installs {
            installed: vec![installed("aurora", OLD)],
            ..Installs::default()
        };

        assert_eq!(
            chip_in(&mut installs, &[("", &index)], CURRENT),
            vec![offered("aurora", NEW)]
        );

        installs.dismissed.push(offered("aurora", NEW));
        for _ in 0..2 {
            assert!(chip_in(&mut installs, &[("", &index)], CURRENT).is_empty());
            assert_eq!(installs.dismissed, vec![offered("aurora", NEW)]);
        }

        assert_eq!(
            ids(&updates_in(&index, &installs.installed, CURRENT, "")),
            vec!["aurora"]
        );
    }

    #[test]
    fn a_new_update_brings_the_chip_back() {
        let mut installs = Installs {
            installed: vec![installed("aurora", OLD), installed("lamp", OLD)],
            dismissed: vec![offered("aurora", NEW)],
            ..Installs::default()
        };

        let moved = index(&[("aurora", NEWER, "1.0.0"), ("lamp", NEW, "1.0.0")]);
        assert_eq!(
            chip_in(&mut installs, &[("", &moved)], CURRENT),
            vec![offered("aurora", NEWER), offered("lamp", NEW)]
        );
        assert!(installs.dismissed.is_empty());

        let mut installs = Installs {
            installed: vec![installed("aurora", NEW)],
            dismissed: vec![offered("aurora", NEW)],
            ..Installs::default()
        };
        let current = index(&[("aurora", NEW, "1.0.0")]);
        assert!(chip_in(&mut installs, &[("", &current)], CURRENT).is_empty());
        assert!(installs.dismissed.is_empty());
    }

    #[test]
    fn a_dismissal_is_kept_in_the_record() {
        let installs = Installs {
            checked_at: 7,
            installed: vec![installed("aurora", OLD)],
            dismissed: vec![offered("aurora", NEW)],
        };

        let text = serde_json::to_string(&installs).unwrap();
        assert_eq!(serde_json::from_str::<Installs>(&text).unwrap(), installs);

        let old: Installs = serde_json::from_str(r#"{"checked_at": 7, "installed": []}"#).unwrap();
        assert!(old.dismissed.is_empty());
        assert!(!serde_json::to_string(&old).unwrap().contains("dismissed"));
    }

    #[test]
    fn a_preview_is_kept_under_a_name_rox_makes() {
        let name = preview_name("https://addons.example/v1/previews/../../a b.png");

        assert_eq!(name.len(), 32);
        assert!(name.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_ne!(
            name,
            preview_name("https://addons.example/v1/previews/b.png")
        );
    }

    #[test]
    fn a_preview_is_pruned_only_when_unnamed_and_unused() {
        let now = SystemTime::now();
        let old = Some(now - PREVIEW_KEEP - Duration::from_secs(60));
        let recent = Some(now - Duration::from_secs(60));

        let named_one = preview_name("https://addons.example/v1/previews/a.webp");
        let unnamed = preview_name("https://addons.example/v1/previews/gone.webp");
        let named: HashSet<String> = [named_one.clone()].into();

        assert!(!stale_preview(&named_one, old, &named, now));

        assert!(!stale_preview(&unnamed, recent, &named, now));
        assert!(stale_preview(&unnamed, old, &named, now));

        assert!(!stale_preview(&unnamed, None, &named, now));
        let ahead = Some(now + Duration::from_secs(3600));
        assert!(!stale_preview(&unnamed, ahead, &named, now));

        for foreign in [
            "notes.txt",
            "index.json",
            &format!("{unnamed}.json.tmp"),
            &unnamed.to_uppercase(),
            &unnamed[..31],
            &format!("{unnamed}0"),
        ] {
            assert!(!stale_preview(foreign, old, &named, now), "{foreign}");
        }
    }

    fn scratch(tmp: &tempfile::TempDir, tag: &str) -> PathBuf {
        let dir = tmp
            .path()
            .join(format!("rox-addons-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("workspaces")).unwrap();
        std::fs::create_dir_all(dir.join("objects")).unwrap();
        dir
    }

    fn package(id: &str, kind: &str, sha256: &str) -> Summary {
        let ext = serde_json::from_value::<Kind>(serde_json::json!(kind))
            .unwrap()
            .ext()
            .unwrap();
        let packages = serde_json::json!([{
            "id": id,
            "kind": kind,
            "name": id,
            "author": "someone",
            "summary": "One line.",
            "latest": {
                "version": "1",
                "file": format!("files/{id}.{ext}"),
                "bytes": 10,
                "sha256": sha256,
                "min_rox": "1.0.0",
            },
        }]);
        let text = serde_json::json!({ "version": 1, "packages": packages }).to_string();

        wire::parse_index(&text).unwrap().packages.remove(0)
    }

    fn record(id: &str, kind: Kind, file: &str) -> Installed {
        Installed {
            id: id.to_string(),
            kind,
            sha256: OLD.to_string(),
            file: file.to_string(),
            origin: String::new(),
        }
    }

    #[test]
    fn a_workspace_and_a_renderer_sharing_an_id_keep_their_own_records() {
        let index = Index {
            packages: vec![
                package("zealsprince-aero", "workspace", NEW),
                package("zealsprince-aero", "renderer", OLD),
            ],
            ..Index::default()
        };
        let renderer = record(
            "zealsprince-aero",
            Kind::Renderer,
            "renderers/zealsprince-aero.roxr",
        );
        let mut installs = Installs {
            installed: vec![renderer.clone()],
            ..Installs::default()
        };

        assert!(
            updates_in(&index, &installs.installed, CURRENT, "").is_empty(),
            "the renderer is current, and the workspace was never installed"
        );

        let look = Installed {
            id: "zealsprince-aero".into(),
            kind: Kind::Workspace,
            sha256: OLD.into(),
            file: "workspaces/Aero.roxw".into(),
            origin: String::new(),
        };
        installs.installed.push(look.clone());
        let updates = updates_in(&index, &installs.installed, CURRENT, "");
        assert_eq!(
            updates.iter().map(Summary::key).collect::<Vec<_>>(),
            ["workspace/zealsprince-aero"]
        );

        let offer = Offered {
            id: "zealsprince-aero".into(),
            kind: Kind::Workspace,
            sha256: NEW.into(),
        };
        assert_eq!(
            chip_in(&mut installs, &[("", &index)], CURRENT),
            std::slice::from_ref(&offer)
        );
        installs.dismissed.push(Offered {
            kind: Kind::Renderer,
            ..offer.clone()
        });
        assert_eq!(
            chip_in(&mut installs, &[("", &index)], CURRENT),
            [offer],
            "dismissing the renderer's id doesn't dismiss the workspace's update"
        );

        let mut kept = Installs {
            installed: vec![renderer.clone(), look],
            ..Installs::default()
        };
        let again = Installed {
            sha256: NEW.into(),
            ..renderer
        };
        recorded(&mut kept, again);
        assert_eq!(
            kept.installed
                .iter()
                .map(|record| (record.key(), record.sha256.as_str()))
                .collect::<Vec<_>>(),
            [
                ("workspace/zealsprince-aero".to_string(), OLD),
                ("renderer/zealsprince-aero".to_string(), NEW),
            ]
        );
    }

    #[test]
    fn a_workspace_update_goes_over_its_earlier_file() {
        let tmp = tempfile::tempdir().unwrap();
        let data = scratch(&tmp, "written-over");
        std::fs::write(data.join("workspaces/Look.roxw"), b"saved").unwrap();

        let look = record("look", Kind::Workspace, "workspaces/Look.roxw");
        assert_eq!(
            written_over(&data, &package("look", "workspace", NEW), Some(&look)),
            Some(data.join("workspaces/Look.roxw"))
        );
        assert_eq!(
            written_over(&data, &package("look", "workspace", NEW), None),
            None
        );

        let gone = record("gone", Kind::Workspace, "workspaces/Gone.roxw");
        assert_eq!(
            written_over(&data, &package("gone", "workspace", NEW), Some(&gone)),
            None,
            "a record whose file is gone keeps both"
        );

        let hello = record("hello", Kind::Plugin, "plugins/hello.roxp");
        assert_eq!(
            written_over(&data, &package("hello", "plugin", NEW), Some(&hello)),
            None
        );

        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn the_page_marks_each_installed_workspace_and_its_pending_update() {
        let index = index(&[("moved", NEW, "1.0.0"), ("same", OLD, "1.0.0")]);
        let hello = record("hello", Kind::Plugin, "plugins/hello.roxp");
        let installed = [installed("moved", OLD), installed("same", OLD), hello];

        assert_eq!(
            marks_in(&installed, &[("", &index)], CURRENT),
            vec![
                ("workspaces/moved.roxw".to_string(), true),
                ("workspaces/same.roxw".to_string(), false),
            ]
        );

        assert_eq!(
            marks_in(&installed, &[], CURRENT),
            vec![
                ("workspaces/moved.roxw".to_string(), false),
                ("workspaces/same.roxw".to_string(), false),
            ]
        );
    }

    #[test]
    fn an_object_on_record_from_before_still_lets_the_record_load() {
        let text = format!(
            r#"{{"checked_at": 7, "installed": [
                {{"id": "lamp", "kind": "object", "sha256": "{OLD}", "file": "objects/Lamp.roxo"}},
                {{"id": "look", "kind": "workspace", "sha256": "{OLD}", "file": "workspaces/look.roxw"}}
            ], "dismissed": [{{"id": "lamp", "kind": "object", "sha256": "{NEW}"}}]}}"#
        );
        let mut installs: Installs = serde_json::from_str(&text).unwrap();

        assert_eq!(installs.installed.len(), 2);
        assert_eq!(installs.installed[0].kind, Kind::Unknown);
        assert_eq!(installs.installed[1], installed("look", OLD));

        let index = index(&[("lamp", NEW, "1.0.0"), ("look", NEW, "1.0.0")]);
        assert_eq!(
            ids(&updates_in(&index, &installs.installed, CURRENT, "")),
            vec!["look"]
        );
        assert_eq!(
            chip_in(&mut installs, &[("", &index)], CURRENT),
            vec![offered("look", NEW)]
        );
        assert!(installs.dismissed.is_empty());
    }

    #[test]
    fn a_replace_writes_only_a_plain_file_in_its_kinds_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let data = scratch(&tmp, "replaceable");
        std::fs::write(data.join("workspaces/Look.roxw"), b"saved").unwrap();
        std::fs::write(data.join("objects/Lamp.roxo"), b"saved").unwrap();
        std::fs::write(data.join("settings.json"), b"{}").unwrap();
        std::fs::create_dir_all(data.join("workspaces/Folder.roxw")).unwrap();

        assert_eq!(
            replaceable_in(
                &data,
                &record("look", Kind::Workspace, "workspaces/Look.roxw")
            ),
            Ok(data.join("workspaces/Look.roxw"))
        );

        let outside = data.join("settings.json").display().to_string();
        let refused = [
            "../settings.json",
            "settings.json",
            outside.as_str(),
            "workspaces/../settings.json",
            "workspaces/sub/Look.roxw",
            "workspaces\\Look.roxw",
            "workspaces/",
            "workspaces/.Look.roxw",
            "workspaces/Look.json",
            "objects/Lamp.roxo",
            "workspaces/Missing.roxw",
            "workspaces/Folder.roxw",
        ];
        for file in refused {
            let record = record("look", Kind::Workspace, file);
            assert!(replaceable_in(&data, &record).is_err(), "{file}");
        }

        let _ = std::fs::remove_dir_all(&data);
    }

    #[cfg(unix)]
    #[test]
    fn a_replace_never_follows_a_symlink() {
        let tmp = tempfile::tempdir().unwrap();
        let data = scratch(&tmp, "symlink");
        std::fs::write(data.join("settings.json"), b"{}").unwrap();
        std::os::unix::fs::symlink(
            data.join("settings.json"),
            data.join("workspaces/Look.roxw"),
        )
        .unwrap();

        let record = record("look", Kind::Workspace, "workspaces/Look.roxw");
        let refused = replaceable_in(&data, &record).unwrap_err();
        assert!(refused.contains("symlink"), "{refused}");

        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn the_listings_move_only_when_they_differ() {
        let addresses = RwLock::new(Vec::new());
        let list =
            |items: &[&str]| -> Vec<String> { items.iter().map(|s| s.to_string()).collect() };

        assert!(!swap_addresses(&addresses, &[]));
        assert!(swap_addresses(&addresses, &list(&["https://example.org"])));
        assert!(!swap_addresses(
            &addresses,
            &list(&[" https://example.org "])
        ));
        assert!(swap_addresses(
            &addresses,
            &list(&["https://example.org", ORIGIN])
        ));
        assert!(swap_addresses(&addresses, &[]));
    }

    #[test]
    fn a_record_lives_under_the_data_dir() {
        let data = Path::new("/data/rox");
        let path = data.join("workspaces").join("Aurora.roxw");
        assert_eq!(relative_in(data, &path), "workspaces/Aurora.roxw");
    }

    #[test]
    fn an_approvals_tier_reads_in_the_indexs_terms() {
        assert_eq!(from_key("sandboxed"), wire::Tier::Sandboxed);
        assert_eq!(
            from_key("sandboxed network read:music,library run:/home/a b/network gap:signals"),
            wire::Tier::Asks(wire::Asks {
                network: true,
                hosts: Vec::new(),
                read: vec!["music".into(), "library".into()],
            })
        );

        assert_eq!(
            from_key("sandboxed run:/opt/x network gap:truncate"),
            wire::Tier::Sandboxed
        );

        assert_eq!(from_key("unconfined"), wire::Tier::Unconfined);
        assert_eq!(from_key("permissions"), wire::Tier::Unconfined);
        assert_eq!(from_key("sandboxed sideways"), wire::Tier::Unknown);
        assert_eq!(from_key(""), wire::Tier::Unknown);
    }

    #[test]
    fn a_manifests_asks_read_as_the_check_reports_them() {
        let caps = |json: serde_json::Value| -> rox_plugins::manifest::Capabilities {
            serde_json::from_value(json).unwrap()
        };

        assert_eq!(
            declared(&caps(
                serde_json::json!({ "renderer": { "label": "Bars" } })
            )),
            wire::Tier::Sandboxed
        );
        assert_eq!(
            declared(&caps(serde_json::json!({
                "renderer": { "label": "Bars", "access": { "network": true, "read": ["music"] } }
            }))),
            wire::Tier::Asks(wire::Asks {
                network: true,
                hosts: Vec::new(),
                read: vec!["music".into()],
            })
        );
        assert_eq!(
            declared(&caps(
                serde_json::json!({ "renderer": { "label": "Bars", "unconfined": true } })
            )),
            wire::Tier::Unconfined
        );
        assert_eq!(
            declared(&caps(serde_json::json!({
                "sandbox": { "network": ["api.example.org"] }
            }))),
            wire::Tier::Asks(wire::Asks {
                network: true,
                hosts: vec!["api.example.org".into()],
                read: Vec::new(),
            })
        );
        assert!(declared(&caps(serde_json::json!({ "sandbox": { "network": true } }))).sandboxed());
        assert_eq!(
            declared(&caps(serde_json::json!({ "unconfined": true }))),
            wire::Tier::Unconfined
        );

        let neither = declared(&caps(serde_json::json!({})));
        assert_eq!(
            neither.sandboxed(),
            rox_plugins::sandbox::PLUGINS_SANDBOXED_BY_DEFAULT
        );
    }

    const ELSEWHERE_ORIGIN: &str = "https://addons.example";

    fn shelf(origin: &str, packages: Vec<Summary>) -> Kept {
        Kept::new(
            Origin::new(origin).unwrap(),
            Index {
                packages,
                ..Index::default()
            },
        )
    }

    #[test]
    fn rox_s_own_address_typed_back_in_is_rox_s_own() {
        let typed = origins_for(&["https://Addons.Rox.Music/".to_string()]);
        assert_eq!(typed.len(), 1);
        assert_eq!(typed[0].as_str(), ORIGIN);
        assert_eq!(origin_key(&typed[0]), "");
        assert!(is_own(" https://addons.rox.music/ "));
        assert!(!is_own(ELSEWHERE_ORIGIN));

        let both = origins_for(&[
            ELSEWHERE_ORIGIN.to_string(),
            "https://addons.rox.music/".to_string(),
            ORIGIN.to_string(),
            "http://addons.example".to_string(),
        ]);
        let order: Vec<&str> = both.iter().map(Origin::as_str).collect();
        assert_eq!(order, [ELSEWHERE_ORIGIN, ORIGIN]);
    }

    #[test]
    fn no_listings_list_nothing_and_install_nothing() {
        assert!(origins_for(&[]).is_empty());
        assert!(matches!(
            listed_in(false, &[], Kind::Renderer, "bars", None),
            Listed::Unlisted
        ));
        assert!(matches!(
            listed_in(true, &[], Kind::Renderer, "bars", None),
            Listed::NoIndex
        ));
        assert!(matches!(
            pick(&[], Kind::Renderer, "bars", None),
            Err(Problem::NoIndex)
        ));
        assert!(updates_across(&[], &[installed("look", OLD)], CURRENT).is_empty());
    }

    #[test]
    fn two_listings_carrying_one_package_each_offer_their_own() {
        let own = shelf(ORIGIN, vec![package("bars", "renderer", OLD)]);
        let other = shelf(ELSEWHERE_ORIGIN, vec![package("bars", "renderer", NEW)]);
        let kept = [own, other];

        let from = |listed: Listed| match listed {
            Listed::Entry(summary, key) => (key, summary.latest.sha256),
            _ => panic!("not listed"),
        };
        assert_eq!(
            from(listed_in(true, &kept, Kind::Renderer, "bars", None)),
            (String::new(), OLD.to_string())
        );
        assert_eq!(
            from(listed_in(
                true,
                &kept,
                Kind::Renderer,
                "bars",
                Some(ELSEWHERE_ORIGIN)
            )),
            (ELSEWHERE_ORIGIN.to_string(), NEW.to_string())
        );
        assert_eq!(
            from(listed_in(
                true,
                &kept,
                Kind::Renderer,
                "bars",
                Some("https://gone.example")
            ))
            .0,
            "",
            "a listing taken out of Settings falls back to the first in order"
        );

        assert_eq!(entry_key("", "renderer/bars"), "renderer/bars");
        assert_eq!(
            entry_key(ELSEWHERE_ORIGIN, "renderer/bars"),
            "renderer/bars@https://addons.example"
        );
    }

    #[test]
    fn an_update_comes_only_from_the_listing_an_install_came_from() {
        let own = index(&[("look", NEW, "1.0.0"), ("lamp", NEW, "1.0.0")]);
        let other = index(&[("look", NEWER, "1.0.0"), ("lamp", NEWER, "1.0.0")]);
        let shelves: [Shelf; 2] = [("", &own), (ELSEWHERE_ORIGIN, &other)];
        let records = [
            installed("look", OLD),
            Installed {
                origin: ELSEWHERE_ORIGIN.to_string(),
                ..installed("lamp", OLD)
            },
            Installed {
                origin: "https://removed.example".to_string(),
                ..installed("gone", OLD)
            },
        ];

        let offered: Vec<(String, String, String)> = updates_across(&shelves, &records, CURRENT)
            .into_iter()
            .map(|(from, summary)| (from, summary.id, summary.latest.sha256))
            .collect();
        assert_eq!(
            offered,
            [
                ("".to_string(), "look".to_string(), NEW.to_string()),
                (
                    ELSEWHERE_ORIGIN.to_string(),
                    "lamp".to_string(),
                    NEWER.to_string()
                ),
            ]
        );

        let marks = marks_in(&records, &shelves, CURRENT);
        assert_eq!(
            marks,
            [
                ("workspaces/look.roxw".to_string(), true),
                ("workspaces/lamp.roxw".to_string(), true),
                ("workspaces/gone.roxw".to_string(), false),
            ]
        );
    }

    #[test]
    fn a_workspace_from_another_listing_keeps_its_own_record() {
        let mut installs = Installs::default();
        let other = Installed {
            origin: ELSEWHERE_ORIGIN.to_string(),
            file: "workspaces/look (2).roxw".to_string(),
            ..installed("look", NEW)
        };

        recorded(&mut installs, installed("look", OLD));
        recorded(&mut installs, other.clone());
        assert_eq!(installs.installed, [installed("look", OLD), other.clone()]);

        let again = Installed {
            sha256: NEWER.to_string(),
            ..other
        };
        recorded(&mut installs, again.clone());
        assert_eq!(installs.installed, [installed("look", OLD), again]);

        let renderer = |origin: &str| Installed {
            origin: origin.to_string(),
            ..record("bars", Kind::Renderer, "renderers/bars.roxr")
        };
        let mut installs = Installs::default();
        recorded(&mut installs, renderer(""));
        recorded(&mut installs, renderer(ELSEWHERE_ORIGIN));
        assert_eq!(installs.installed, [renderer(ELSEWHERE_ORIGIN)]);
    }

    #[test]
    fn a_workspaces_needs_come_from_the_listing_it_came_from() {
        let kept = [
            shelf(
                ORIGIN,
                vec![
                    package("bars", "renderer", OLD),
                    package("tones", "plugin", OLD),
                ],
            ),
            shelf(ELSEWHERE_ORIGIN, vec![package("bars", "renderer", NEW)]),
        ];

        let (listing, summary) =
            pick(&kept, Kind::Renderer, "bars", Some(ELSEWHERE_ORIGIN)).unwrap();
        assert_eq!(listing.key, ELSEWHERE_ORIGIN);
        assert_eq!(summary.latest.sha256, NEW);

        let missing = pick(&kept, Kind::Plugin, "tones", Some(ELSEWHERE_ORIGIN));
        assert!(
            matches!(missing, Err(Problem::NoSuchPackage(_))),
            "rox's own listing has it, and still isn't asked"
        );

        let (listing, _) = pick(&kept, Kind::Plugin, "tones", None).unwrap();
        assert_eq!(listing.key, "");
        let (listing, summary) = pick(&kept, Kind::Renderer, "bars", None).unwrap();
        assert_eq!(
            (listing.key.as_str(), summary.latest.sha256.as_str()),
            ("", OLD)
        );
    }
}
