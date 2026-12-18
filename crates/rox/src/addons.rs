//! The index's sha256 comes from the same origin as the file, so it proves nothing about it.

use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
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

pub(crate) const ORIGIN: &str = "https://addons.rox.music";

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

/// Only the Settings field and settings.json write this, so nothing a package, link or socket
/// sends can move it.
static ADDRESS: RwLock<String> = RwLock::new(String::new());

pub(crate) fn set_address(text: &str) {
    *ADDRESS.write().unwrap_or_else(PoisonError::into_inner) = text.trim().to_string();
}

/// The address moved while rox runs. False when it already used that one.
pub(crate) fn readdress(text: &str, cx: &mut App) -> bool {
    let text = text.trim();
    if !swap_address(&ADDRESS, text) {
        return false;
    }

    log::info!(
        "addons: address set to {}",
        match text.is_empty() {
            true => "rox's own",
            false => text,
        }
    );
    moved(cx);
    true
}

fn swap_address(address: &RwLock<String>, text: &str) -> bool {
    let mut address = address.write().unwrap_or_else(PoisonError::into_inner);
    if *address == text {
        return false;
    }

    *address = text.to_string();
    true
}

fn origin() -> Result<Origin, Problem> {
    #[cfg(debug_assertions)]
    if let Ok(text) = std::env::var("ROX_ADDONS_ORIGIN") {
        return Origin::new(&text).map_err(Problem::Other);
    }

    let address = ADDRESS
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    origin_for(&address)
}

fn origin_for(address: &str) -> Result<Origin, Problem> {
    if address.is_empty() {
        return Origin::new(ORIGIN).map_err(Problem::Other);
    }

    Origin::user(address)
        .map_err(|_| Problem::Other("the Add-ons address in Settings isn't one rox can use".into()))
}

fn origin_key(origin: &Origin) -> String {
    match origin.as_str() == ORIGIN {
        true => String::new(),
        false => origin.as_str().to_string(),
    }
}

pub(crate) fn elsewhere() -> Option<String> {
    let origin = origin().ok()?;
    (origin.as_str() != ORIGIN).then(|| origin.host().to_string())
}

fn origin_dir() -> PathBuf {
    let root = settings::addons_dir();
    match origin() {
        Ok(origin) if origin.as_str() != ORIGIN => {
            root.join(ELSEWHERE).join(preview_name(origin.as_str()))
        }
        _ => root,
    }
}

fn index_path() -> PathBuf {
    origin_dir().join(INDEX_FILE)
}

fn installed_path() -> PathBuf {
    settings::addons_dir().join(INSTALLED_FILE)
}

// ── The index ──

pub(crate) fn load() -> Option<Index> {
    let text = read_capped(&index_path(), wire::INDEX_MAX)?;
    let index = wire::parse_index(&text).ok()?;
    keep(&index);

    Some(index)
}

static SAVED: RwLock<Option<(String, Arc<Index>)>> = RwLock::new(None);

fn keep(index: &Index) {
    let Ok(origin) = origin() else {
        return;
    };

    *SAVED.write().unwrap_or_else(PoisonError::into_inner) =
        Some((origin.as_str().to_string(), Arc::new(index.clone())));
}

pub(crate) enum Listed {
    Entry(Box<Summary>),
    Unlisted,
    NoIndex,
}

pub(crate) fn listed(kind: Kind, id: &str) -> Listed {
    let Ok(origin) = origin() else {
        return Listed::NoIndex;
    };
    let saved = SAVED.read().unwrap_or_else(PoisonError::into_inner);

    match saved.as_ref() {
        Some((from, index)) if *from == origin.as_str() => match index.get(kind, id) {
            Some(summary) => Listed::Entry(Box::new(summary.clone())),
            None => Listed::Unlisted,
        },
        _ => Listed::NoIndex,
    }
}

pub(crate) fn prime(cx: &mut App) {
    cx.background_executor()
        .spawn(async move {
            if load().is_none() {
                *SAVED.write().unwrap_or_else(PoisonError::into_inner) = None;
            }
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

pub(crate) fn refresh(cx: &mut App) -> Task<Result<Index, Problem>> {
    let fetching = cx.background_executor().spawn(async move { refresh_now() });

    cx.spawn(async move |cx| {
        let fetched = fetching.await;
        if fetched.is_ok() {
            cx.update(landed).ok();
        }

        fetched
    })
}

pub(crate) fn refresh_now() -> Result<Index, Problem> {
    let text = wire::fetch_index_text(&origin()?)?;
    let index = wire::parse_index(&text).map_err(Failure::Unreadable)?;

    for reason in &index.dropped {
        log::warn!("addons: index {reason}");
    }

    write_atomic(&index_path(), text.as_bytes()).map_err(Problem::Other)?;
    keep(&index);
    edit_installs(|installs| installs.checked_at = crate::startup::updates::now());
    note_updates();
    prune_previews(&index);

    log::info!("addons: {} packages", index.packages.len());
    Ok(index)
}

pub(crate) fn moved(cx: &mut App) {
    let reading = cx.background_executor().spawn(async move {
        if load().is_none() {
            *SAVED.write().unwrap_or_else(PoisonError::into_inner) = None;
        }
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

pub(crate) fn fetch_record(kind: Kind, id: &str, cx: &App) -> Task<Result<Record, Problem>> {
    let id = id.to_string();

    cx.background_executor().spawn(async move {
        let record = wire::fetch_record(&origin()?, kind, &id)?;

        // Only reached once the wire has checked the id is a slug.
        for reason in &record.dropped {
            log::warn!("addons: record {}: {reason}", wire::name(kind, &id));
        }

        Ok(record)
    })
}

/// The bytes are still undecoded: the caller decodes under its own pixel cap.
pub(crate) fn preview(path: &str) -> Result<Vec<u8>, String> {
    let origin = origin().map_err(|e| e.to_string())?;
    let url = origin.resolve(path)?;
    let file = origin_dir().join(PREVIEWS).join(preview_name(&url));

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
fn prune_previews(index: &Index) {
    let Ok(origin) = origin() else {
        return;
    };
    let named: HashSet<String> = index
        .packages
        .iter()
        .filter_map(|summary| summary.preview.as_deref())
        .filter_map(|path| origin.resolve(path).ok())
        .map(|url| preview_name(&url))
        .collect();

    let dir = origin_dir().join(PREVIEWS);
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

fn recorded(installs: &mut Installs, installed: Installed) {
    installs
        .installed
        .retain(|record| !record.is(installed.kind, &installed.id));
    installs.installed.push(installed);
}

pub(crate) fn updates() -> Vec<Summary> {
    let Some(index) = load() else {
        return Vec::new();
    };

    updates_in(&index, &read_installs().installed, CURRENT, &here())
}

fn here() -> String {
    origin()
        .map(|origin| origin_key(&origin))
        .unwrap_or_default()
}

pub(crate) fn from_here(record: &Installed) -> bool {
    record.origin == here()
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

pub(crate) fn note_updates() {
    let index = load();
    let from = here();

    edit_installs(|installs| {
        *MARKS.write().unwrap_or_else(PoisonError::into_inner) =
            marks_in(&installs.installed, index.as_ref(), CURRENT, &from);
        *CHIP.write().unwrap_or_else(PoisonError::into_inner) =
            chip_in(installs, index.as_ref(), CURRENT, &from);
    });
}

fn marks_in(
    installed: &[Installed],
    index: Option<&Index>,
    current: &str,
    from: &str,
) -> Vec<(String, bool)> {
    let pending: HashSet<String> = index
        .map(|index| updates_in(index, installed, current, from))
        .unwrap_or_default()
        .into_iter()
        .map(|summary| summary.key())
        .collect();

    installed
        .iter()
        .filter(|record| record.kind == Kind::Workspace)
        .map(|record| (record.file.clone(), pending.contains(&record.key())))
        .collect()
}

fn chip_in(
    installs: &mut Installs,
    index: Option<&Index>,
    current: &str,
    from: &str,
) -> Vec<Offered> {
    let pending: Vec<Offered> = index
        .map(|index| updates_in(index, &installs.installed, current, from))
        .unwrap_or_default()
        .into_iter()
        .map(|summary| Offered {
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

pub(crate) fn install(name: &str, cx: &mut App) -> Task<Result<Installed, Problem>> {
    match start(name, cx) {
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

    let progress = Arc::new(Progress::new());
    cx.set_global(Running(Some((name.clone(), progress.clone()))));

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
                async move { fetch_and_store(kind, &id, &progress) }
            })
            .await;

        let outcome = cx
            .update(|cx| {
                cx.set_global(Running(None));

                match fetched {
                    Ok((installed, stored)) => {
                        log::info!("addons: installed {}", installed.key());
                        offer(stored, cx);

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

fn fetch_and_store(
    kind: Kind,
    id: &str,
    progress: &Progress,
) -> Result<(Installed, Stored), Problem> {
    let index = load().ok_or(Problem::NoIndex)?;
    let summary = index
        .get(kind, id)
        .ok_or_else(|| Problem::NoSuchPackage(wire::name(kind, id)))?;
    runs_here(&summary.latest.min_rox, CURRENT)?;
    builds_here(summary, &platform())?;

    let origin = origin()?;
    let from = origin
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
        &from,
        &file,
        summary.latest.bytes,
        &summary.latest.sha256,
        progress,
    )?;

    let earlier = installed()
        .into_iter()
        .find(|record| record.is(summary.kind, &summary.id) && from_here(record));
    let into = written_over(&settings::data_dir(), summary, earlier.as_ref());

    let moved = earlier
        .as_ref()
        .is_some_and(|record| record.sha256 != summary.latest.sha256);
    let update = match (summary.kind, into.as_deref()) {
        (Kind::Workspace, Some(into)) if moved => Some(update_of(summary, into)),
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
        origin: origin_key(&origin),
    };
    record(installed.clone());
    note_updates();

    Ok((installed, stored))
}

fn update_of(summary: &Summary, into: &Path) -> Update {
    let from = roxw::read_bundle(into)
        .map(|saved| saved.meta.version)
        .unwrap_or_default();

    let notes = origin()
        .ok()
        .and_then(|origin| wire::fetch_record(&origin, summary.kind, &summary.id).ok())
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
            chip_in(&mut installs, Some(&index), CURRENT, elsewhere),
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
            chip_in(&mut installs, Some(&index), CURRENT, ""),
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
            chip_in(&mut installs, Some(&index), CURRENT, ""),
            vec![offered("aurora", NEW)]
        );

        installs.dismissed.push(offered("aurora", NEW));
        for _ in 0..2 {
            assert!(chip_in(&mut installs, Some(&index), CURRENT, "").is_empty());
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
            chip_in(&mut installs, Some(&moved), CURRENT, ""),
            vec![offered("aurora", NEWER), offered("lamp", NEW)]
        );
        assert!(installs.dismissed.is_empty());

        let mut installs = Installs {
            installed: vec![installed("aurora", NEW)],
            dismissed: vec![offered("aurora", NEW)],
            ..Installs::default()
        };
        let current = index(&[("aurora", NEW, "1.0.0")]);
        assert!(chip_in(&mut installs, Some(&current), CURRENT, "").is_empty());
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
            chip_in(&mut installs, Some(&index), CURRENT, ""),
            std::slice::from_ref(&offer)
        );
        installs.dismissed.push(Offered {
            kind: Kind::Renderer,
            ..offer.clone()
        });
        assert_eq!(
            chip_in(&mut installs, Some(&index), CURRENT, ""),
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
            marks_in(&installed, Some(&index), CURRENT, ""),
            vec![
                ("workspaces/moved.roxw".to_string(), true),
                ("workspaces/same.roxw".to_string(), false),
            ]
        );

        assert_eq!(
            marks_in(&installed, None, CURRENT, ""),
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
            chip_in(&mut installs, Some(&index), CURRENT, ""),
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
    fn an_address_moves_only_when_it_differs() {
        let address = RwLock::new(String::new());

        assert!(!swap_address(&address, ""));
        assert!(swap_address(&address, "https://example.org"));
        assert!(!swap_address(&address, "https://example.org"));
        assert!(swap_address(&address, ""));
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
}
