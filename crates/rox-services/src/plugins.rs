//! A plugin gets a host only when switched on and approved for its folder's
//! exact hash. Switching a changed folder back on is the approving act.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, LazyLock, Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};

use gpui::{App, Entity, Global, Task};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use rox_core::settings::{self, PluginRecord, Settings, ShuffleMode, SyncedCollection};
use rox_library::cue::{PLUGIN_PREFIX, TrackKey};
use rox_library::locator::{Locator, PluginStream};
use rox_library::members::{self, PluginTrack};
use rox_library::rusqlite::Connection;
use rox_library::store;
use rox_net::providers::{LyricsCandidate, MetadataCandidate, TrackQuery};
use rox_playback::continuation::{self, Pick};
use rox_playback::plugin::{Opened, ReadAt};
use rox_plugins::load_error::Holder;
use rox_plugins::manifest::{Capabilities, Manifest, ProviderDomain, RendererCap, SourceCap};
use rox_plugins::sandbox::{Access, Folder};
use rox_plugins::{
    Host, HostConfig, Kind, LoadError, Loaded, Options, Origin, Status, Stream, loader, package,
    wire,
};

use crate::catalog::Library;
use crate::player::Player;
use crate::plugin_criteria::Criteria;

const NO_HOST: &str = "no plugin host";

const PREOPEN_KEEP: Duration = Duration::from_secs(60);

const PREOPEN_AHEAD: usize = 2;

const PREOPEN_SETTLE: Duration = Duration::from_secs(2);

/// Cold opens measured up to 3.8 s; with the longest fade it still lands
/// well inside [`PREOPEN_KEEP`].
const PREOPEN_LEAD: Duration = Duration::from_secs(20);

const MAX_SYNC_PAGES: usize = 2000;

const CRITERIA_PAGES: usize = 4;

const FIRST_APPLY_WAIT: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub entries: Vec<Entry>,
    pub cursor: Option<String>,
    pub notice: Option<Notice>,
    pub views: Vec<View>,
    pub view: Option<String>,
    pub fields: Vec<Field>,
    pub values: Vec<Values>,
    pub go_to: HashMap<String, GoTo>,
    pub flags: HashMap<String, Vec<String>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoTo {
    pub album: Option<Target>,
    pub artists: Vec<Target>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    pub id: String,
    pub title: String,
    pub collection: bool,
    pub kind: Option<NodeKind>,
}

impl From<wire::Node> for Target {
    fn from(node: wire::Node) -> Self {
        Target {
            id: node.id,
            title: node.title,
            collection: node.collection,
            kind: node.kind,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub id: String,
    pub label: String,
    pub kind: FieldKind,
}

pub use rox_plugins::wire::{FieldKind, MAX_FIELDS};

#[derive(Clone, Debug, PartialEq)]
pub enum FieldValue {
    Number(f64),
    Text(String),
}

pub type Values = Vec<(String, FieldValue)>;

fn values_of(wire: wire::Values) -> Values {
    wire.into_iter()
        .filter_map(|(id, value)| match value {
            Value::Number(n) => n.as_f64().map(|n| (id, FieldValue::Number(n))),
            Value::String(text) => Some((id, FieldValue::Text(text))),
            _ => None,
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    pub id: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub text: String,
    pub setup: bool,
    pub link: Option<NoticeLink>,
}

/// A web page a notice offers to open. The host has checked it's http or https.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoticeLink {
    pub url: String,
    pub label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unavailable {
    PluginsOff,
    SwitchedOff,
    Changed,
    Missing,
    Failed,
    Stopped,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    Node {
        id: String,
        title: String,
        subtitle: String,
        collection: bool,
        kind: Option<NodeKind>,
        art: String,
        home: bool,
    },
    Track(PluginTrack),
    Section {
        title: String,
        tiles: bool,
    },
}

pub use rox_plugins::wire::NodeKind;

pub(crate) struct Running {
    pub(crate) host: Host,
    pub(crate) label: String,
    hash: String,
    config: Value,
}

static HOSTS: LazyLock<RwLock<HashMap<String, Arc<Running>>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

static FOLDERS: LazyLock<RwLock<Vec<Loaded>>> = LazyLock::new(|| RwLock::new(scan()));

static AFTER_APPLY: OnceLock<fn(&mut App)> = OnceLock::new();

static LIVE: Mutex<Option<HashSet<String>>> = Mutex::new(None);

static GENERATION: AtomicU64 = AtomicU64::new(0);

static FIRST_APPLY: Gate = Gate::new();

static STARTED: AtomicBool = AtomicBool::new(false);

struct Gate {
    open: Mutex<bool>,
    opened: Condvar,
}

impl Gate {
    const fn new() -> Self {
        Gate {
            open: Mutex::new(false),
            opened: Condvar::new(),
        }
    }

    fn open(&self) {
        if let Ok(mut open) = self.open.lock() {
            *open = true;
        }
        self.opened.notify_all();
    }

    fn is_open(&self) -> bool {
        self.open.lock().is_ok_and(|open| *open)
    }

    /// Blocks for at most `limit`. Never on the UI thread: that's where the
    /// first apply runs, so it would wait out the whole limit.
    fn wait(&self, limit: Duration) -> bool {
        let Ok(open) = self.open.lock() else {
            return false;
        };

        self.opened
            .wait_timeout_while(open, limit, |open| !*open)
            .is_ok_and(|(open, _)| *open)
    }
}

struct Wiring {
    library: Entity<Library>,
    watch: Option<Arc<loader::Watch>>,
}

impl Global for Wiring {}

pub(crate) fn running(source: &str) -> Option<Arc<Running>> {
    HOSTS.read().ok()?.get(source).cloned()
}

pub(crate) fn host_for(source: &str) -> Result<Host, String> {
    running(source)
        .map(|running| running.host.clone())
        .ok_or_else(|| NO_HOST.to_string())
}

fn record_id(source: &str) -> Option<&str> {
    source.strip_prefix(PLUGIN_PREFIX)
}

fn source_of(id: &str) -> String {
    format!("{PLUGIN_PREFIX}{id}")
}

pub fn loaded() -> Vec<Loaded> {
    FOLDERS
        .read()
        .map(|folders| folders.clone())
        .unwrap_or_default()
}

pub fn present(id: &str) -> bool {
    FOLDERS.read().is_ok_and(|folders| {
        folders
            .iter()
            .any(|folder| folder.is(Kind::Plugin, id) && folder.manifest.is_some())
    })
}

pub fn generation() -> u64 {
    GENERATION.load(Ordering::Relaxed) + rox_plugins::hosts::refusals_generation()
}

fn bump() {
    GENERATION.fetch_add(1, Ordering::Relaxed);
}

pub fn status(id: &str) -> Option<Status> {
    running(&source_of(id)).map(|running| running.host.status())
}

pub fn refused(id: &str) -> Vec<rox_plugins::hosts::Refusal> {
    running(&source_of(id))
        .map(|running| running.host.refused())
        .unwrap_or_default()
}

pub fn start(library: Entity<Library>, player: Entity<Player>, cx: &mut App) {
    if STARTED.swap(true, Ordering::Relaxed) {
        return;
    }

    expire_picks(&library, cx);
    crate::unknown_resolver::follow(library.clone(), player.clone(), cx);
    cx.set_global(Wiring {
        library,
        watch: None,
    });
    crate::openers::install(Arc::new(open));
    follow(player, cx);

    // Not on the pool either: cover fetches there wait for the apply after it,
    // and on a fixed-size pool they could hold every thread.
    let (scanned, scan) = async_channel::bounded::<()>(1);
    let spawned = std::thread::Builder::new()
        .name("plugin-scan".into())
        .spawn(move || {
            drop(loaded());
            let _ = scanned.try_send(());
        });
    if let Err(e) = spawned {
        log::warn!("plugins: scanning on the UI thread, no scan thread: {e}");
    }

    cx.spawn(async move |cx| {
        let _ = scan.recv().await;
        cx.update(apply).ok();
    })
    .detach();

    cx.on_app_quit(|cx| {
        let hosts: Vec<Host> = HOSTS
            .read()
            .map(|table| table.values().map(|running| running.host.clone()).collect())
            .unwrap_or_default();

        cx.background_executor().spawn(async move {
            crate::renderers::stop_all();

            for host in hosts {
                host.hang_up_now("rox quit");
            }
        })
    })
    .detach();
}

pub fn allowed() -> bool {
    settings::plugins_enabled()
}

fn expire_picks(library: &Entity<Library>, cx: &mut App) {
    let db_path = library.read(cx).db_path();
    let expired = cx.background_executor().spawn(async move {
        let session = Settings::load().session;
        let keep: HashSet<i64> = session
            .last_queue
            .iter()
            .flat_map(|queue| queue.entries.iter().map(|entry| entry.id))
            .chain(session.last_track.map(|track| track.id))
            .collect();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);

        let expired = store::open(&db_path).and_then(|mut conn| {
            members::expire_picks(&mut conn, now - members::PICK_KEEP_SECS, &keep)
        });
        match expired {
            Ok(count) => count,
            Err(e) => {
                log::warn!("plugins: expiring old picks failed: {e}");
                0
            }
        }
    });

    let library = library.clone();
    cx.spawn(async move |cx| {
        let count = expired.await;
        if count > 0 {
            log::info!("plugins: {count} played but never added tracks expired");
            library
                .update(cx, |library, cx| library.reload_projection(cx))
                .ok();
        }
    })
    .detach();
}

pub fn apply(cx: &mut App) {
    let Some(library) = cx.try_global::<Wiring>().map(|w| w.library.clone()) else {
        return;
    };
    let on = allowed();
    let folders = loaded();

    if on || folders.iter().any(is_renderer) {
        let _ = watch(cx);
    }

    let folder = |record: &PluginRecord| folders.iter().find(|f| f.is(record.kind, &record.id));

    let mut records = Settings::load().accounts.plugins;
    if redevelop(&records, &folders) {
        records = Settings::load().accounts.plugins;
    }

    // A renderer approved as another tier than it runs as now goes off too: the
    // sandbox it was approved for isn't there or its manifest asks for more.
    let changed: Vec<String> = records
        .iter()
        .filter(|record| record.enabled)
        .filter(|record| {
            folder(record).is_some_and(|folder| {
                let moved = !settings::plugin_approved(record.kind, &record.id, &folder.hash)
                    && !(developing(record.kind, &record.id) && !folder.runs());
                moved || !crate::renderers::sandbox_approved(folder, Some(record))
            })
        })
        .map(|record| record.kind.name(&record.id))
        .collect();

    if !changed.is_empty() {
        log::info!("plugins: switched off, changed since approval: {changed:?}");
        let off = changed.clone();
        Settings::update(move |s| {
            for record in &mut s.accounts.plugins {
                if off.contains(&record.kind.name(&record.id)) {
                    record.enabled = false;
                }
            }
        });
    }

    let wanted = hosted(records, &folders, &changed, on);

    let (stopping, fresh) = reconcile(wanted);

    if !stopping.is_empty() {
        cx.background_executor()
            .spawn(async move {
                for host in stopping {
                    host.stop("switched off");
                }
            })
            .detach();
    }

    for source in fresh {
        let sync = sync_now(library.clone(), &source, cx);
        cx.spawn(async move |_| {
            if let Err(e) = sync.await {
                log::warn!("{source}: the first sync failed: {e}");
            }
        })
        .detach();
    }

    if live_moved() || !changed.is_empty() {
        library.update(cx, |library, cx| library.reload_projection(cx));
    }

    crate::renderers::enforce(cx);

    FIRST_APPLY.open();
    bump();

    if let Some(hook) = AFTER_APPLY.get() {
        hook(cx);
    }
}

fn hosted(
    records: Vec<PluginRecord>,
    folders: &[Loaded],
    changed: &[String],
    on: bool,
) -> HashMap<String, (Loaded, PluginRecord)> {
    records
        .into_iter()
        .filter(|_| on)
        .filter(|record| record.enabled && !changed.contains(&record.kind.name(&record.id)))
        .filter(|record| record.kind == Kind::Plugin)
        .filter_map(|record| {
            let folder = folders.iter().find(|f| f.is(record.kind, &record.id))?;

            hosts(folder).then(|| (source_of(&record.id), (folder.clone(), record)))
        })
        .collect()
}

pub fn watch_folder(cx: &mut App) {
    if watch(cx) {
        rescan(cx);
    }
}

fn hosts(folder: &Loaded) -> bool {
    folder.runs()
        && folder.manifest.as_ref().is_some_and(|m| {
            !m.is_renderer() && (m.capabilities.source.is_some() || m.capabilities.providers.any())
        })
}

pub fn is_renderer(folder: &Loaded) -> bool {
    folder.manifest.as_ref().is_some_and(|m| m.is_renderer())
}

pub fn after_apply(hook: fn(&mut App)) {
    let _ = AFTER_APPLY.set(hook);
}

fn reconcile(wanted: HashMap<String, (Loaded, PluginRecord)>) -> (Vec<Host>, Vec<String>) {
    let Ok(mut table) = HOSTS.write() else {
        return (Vec::new(), Vec::new());
    };

    let mut stopping = Vec::new();
    table.retain(|source, running| {
        let keep = wanted.get(source).is_some_and(|(folder, record)| {
            running.hash == folder.hash && running.config == record.config
        });
        if !keep {
            stopping.push(running.host.clone());
        }

        keep
    });

    let mut fresh = Vec::new();
    for (source, (folder, record)) in wanted {
        if table.contains_key(&source) {
            continue;
        }

        let Some(manifest) = folder.manifest.clone() else {
            continue;
        };
        let label = match (record.label.is_empty(), &manifest.capabilities.source) {
            (false, _) => {
                rox_plugins::shown::plain(&record.label, rox_plugins::shown::NAME_MAX, false)
            }
            (true, Some(cap)) => cap.label.clone(),
            (true, None) => manifest.name.clone(),
        };

        let tier = crate::renderers::plugin_tier(&folder);
        #[cfg(target_os = "linux")]
        let confine =
            match crate::renderers::plugin_confinement(&folder, tier.as_ref(), &record.config) {
                Ok(confine) => confine,
                Err(e) => {
                    log::warn!("{source}: not started, {e}");
                    continue;
                }
            };
        #[cfg(not(target_os = "linux"))]
        if tier.as_ref().is_some_and(|tier| tier.sandboxed()) {
            log::warn!("{source}: not started, the sandbox can't be applied here");
            continue;
        }

        log::info!("{source}: loaded, folder hash {}", folder.hash);
        if let Some(tier) = &tier {
            log::info!("{source}: runs {}", tier.key());
        }
        let mut config = HostConfig::new(
            folder.dir.clone(),
            manifest,
            record.config.clone(),
            settings::plugin_data_dir(&record.id),
        );

        config.locale = rox_i18n::locale().to_string();
        #[cfg(target_os = "linux")]
        {
            config.confine = confine;
        }
        table.insert(
            source.clone(),
            Arc::new(Running {
                host: Host::new(config),
                label,
                hash: folder.hash.clone(),
                config: record.config.clone(),
            }),
        );
        fresh.push(source);
    }

    (stopping, fresh)
}

fn live_moved() -> bool {
    let live = crate::sources::live_ids(&Settings::load().accounts);
    let Ok(mut last) = LIVE.lock() else {
        return false;
    };

    let moved = last.as_ref().is_some_and(|last| *last != live);
    *last = Some(live);

    moved
}

pub fn rescan(cx: &mut App) {
    cx.spawn(async move |cx| {
        let found = cx
            .background_executor()
            .spawn(async move {
                rox_plugins::manifest::forget_probes();
                scan()
            })
            .await;

        let moved = match FOLDERS.write() {
            Ok(mut folders) if *folders != found => {
                *folders = found;
                true
            }
            _ => false,
        };

        if moved {
            cx.update(|cx| {
                apply(cx);
                cx.refresh_windows();
            })
            .ok();
        }
    })
    .detach();
}

fn roots() -> [(Kind, PathBuf); 2] {
    Kind::ALL.map(|kind| (kind, settings::package_dir(kind)))
}

fn scan() -> Vec<Loaded> {
    let roots = roots();
    let roots: Vec<(Kind, &Path)> = roots
        .iter()
        .map(|(kind, dir)| (*kind, dir.as_path()))
        .collect();

    loader::scan(&roots, &settings::plugin_cache_dir())
}

pub fn install(archive: &Path, cx: &mut App) -> Result<String, String> {
    let id = install_file(archive)?;
    rescan(cx);

    Ok(id)
}

pub fn install_file(archive: &Path) -> Result<String, LoadError> {
    install_into(archive, &settings::data_dir())
}

pub fn install_file_as(archive: &Path, kind: Kind) -> Result<String, String> {
    let peek = package::peek(archive)?;
    if peek.manifest.kind() != kind {
        return Err(not_this_verb(peek.manifest.kind()));
    }

    Ok(install_file(archive)?)
}

fn not_this_verb(kind: Kind) -> String {
    format!(
        "this is a {}: {}.install and {}.pack take it",
        kind.noun(),
        kind.folder(),
        kind.folder()
    )
}

fn install_into(archive: &Path, data: &Path) -> Result<String, LoadError> {
    let peek = package::peek(archive)?;
    let id = peek.manifest.id.clone();
    let kind = peek.manifest.kind();
    let into = data.join(kind.folder());

    let folder = into.join(&id);
    if folder.symlink_metadata().is_ok_and(|meta| !meta.is_file()) {
        return Err(LoadError::Held {
            holder: Holder::Folder(format!("{}/{id}", kind.folder())),
            kind,
            id,
        });
    }

    let target = into.join(format!("{id}.{}", kind.ext()));
    if let Some(other) = other_package(data, &target, kind, &id) {
        return Err(other);
    }

    let same = |a: &Path, b: &Path| matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b);
    if same(archive, &target) {
        return Ok(id);
    }

    let at = |path: &Path, e: std::io::Error| LoadError::Archive {
        detail: format!("{}: {e}", path.display()),
    };
    std::fs::create_dir_all(&into).map_err(|e| at(&into, e))?;

    let tmp = into.join(format!("{id}.{}.tmp", kind.ext()));
    let copied = rox_package::fresh::copy(archive, &tmp)
        .and_then(|_| std::fs::rename(&tmp, &target))
        .map_err(|e| at(&target, e));
    if copied.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }

    copied.map(|()| id)
}

fn other_package(data: &Path, target: &Path, kind: Kind, id: &str) -> Option<LoadError> {
    Kind::ALL
        .into_iter()
        .flat_map(|kind| {
            std::fs::read_dir(data.join(kind.folder()))
                .into_iter()
                .flatten()
                .flatten()
        })
        .map(|entry| entry.path())
        .filter(|path| path != target && Kind::of_path(path).is_some())
        .find_map(|path| {
            let peek = package::peek(&path)
                .ok()
                .filter(|peek| peek.manifest.kind() == kind && peek.manifest.id == id)?;
            let name = path.file_name()?.to_string_lossy().into_owned();

            Some(LoadError::Held {
                holder: Holder::Package(name),
                kind: peek.manifest.kind(),
                id: id.to_string(),
            })
        })
}

pub fn pack(kind: Kind, id: &str, out: &Path) -> Result<Vec<rox_package::preview::Packed>, String> {
    let mut folders = loaded();
    if !folders.iter().any(|folder| folder.is(kind, id)) {
        folders = scan();
    }

    let folder = folders
        .iter()
        .find(|folder| folder.is(kind, id))
        .ok_or_else(|| format!("no {} {id}", kind.noun()))?;

    if folder.origin != Origin::Folder {
        return Err(format!("{id} is already a package"));
    }

    package::pack(&folder.dir, folder.kind, out)
}

fn watch(cx: &mut App) -> bool {
    let Some(wiring) = cx.try_global::<Wiring>() else {
        return false;
    };
    if wiring.watch.is_some() {
        return false;
    }

    let (tx, events) = async_channel::unbounded::<()>();
    let dirs = roots().map(|(_, dir)| dir);
    let watch = match loader::Watch::new(&dirs, move || {
        let _ = tx.try_send(());
    }) {
        Ok(watch) => Arc::new(watch),
        Err(e) => {
            log::warn!("plugins: not watching the plugins and renderers folders: {e}");
            return false;
        }
    };

    cx.global_mut::<Wiring>().watch = Some(Arc::clone(&watch));

    cx.spawn(async move |cx| {
        while events.recv().await.is_ok() {
            watch.arm();
            if cx.update(rescan).is_err() {
                break;
            }
        }
    })
    .detach();

    true
}

/// Switching on is the approving act: the folder's hash goes in the machine's
/// approvals.
pub fn approve(folder: &Loaded, cx: &mut App) {
    record_approval(folder, None);
    apply(cx);
}

/// Records the renderer's tier as the card read it out, so the yes stands for
/// exactly what it said.
pub fn approve_as(folder: &Loaded, sandbox: Option<String>, cx: &mut App) {
    record_approval(folder, sandbox);
    apply(cx);
}

fn record_approval(folder: &Loaded, sandbox: Option<String>) {
    let Some(manifest) = folder.manifest.as_ref() else {
        return;
    };
    let sandbox = match &manifest.capabilities.renderer {
        Some(cap) => sandbox.unwrap_or_else(|| crate::renderers::tier(folder, cap).key()),
        None => sandbox
            .or_else(|| crate::renderers::plugin_tier(folder).map(|tier| tier.key()))
            .unwrap_or_default(),
    };

    settings::approve_plugin(folder.kind, &folder.id, &folder.hash);

    let (kind, id) = (folder.kind, folder.id.clone());
    let hash = folder.hash.clone();
    let document = folder.document.clone();
    let caps = &manifest.capabilities;
    let label = match (&caps.source, &caps.renderer) {
        (Some(cap), _) => cap.label.clone(),
        (None, Some(cap)) => cap.label.clone(),
        (None, None) => String::new(),
    };
    Settings::update(move |s| {
        let records = &mut s.accounts.plugins;
        let at = match records.iter().position(|record| record.is(kind, &id)) {
            Some(at) => at,
            None => {
                records.push(PluginRecord {
                    id: id.clone(),
                    kind,
                    ..Default::default()
                });
                records.len() - 1
            }
        };

        let record = &mut records[at];

        if declares_scrobble_in(&document) && !declares_scrobble_in(&record.approved_manifest) {
            record.scrobble = true;
        }
        record.enabled = true;
        record.label = label;
        record.hash = hash;
        record.approved_manifest = document;
        record.sandbox = sandbox;
    });
}

fn redevelop(records: &[PluginRecord], folders: &[Loaded]) -> bool {
    let mut approved = false;
    for record in records
        .iter()
        .filter(|r| r.enabled && developing(r.kind, &r.id))
    {
        let Some(folder) = folders
            .iter()
            .find(|f| f.is(record.kind, &record.id) && f.origin == Origin::Folder)
        else {
            continue;
        };
        if !folder.runs() || settings::plugin_approved(record.kind, &record.id, &folder.hash) {
            continue;
        }

        if !crate::renderers::sandbox_approved(folder, Some(record)) {
            continue;
        }

        if !redevelops(&since(
            &record.approved_manifest,
            &record.hash,
            &folder.document,
            &folder.hash,
        )) {
            continue;
        }

        log::info!(
            "{}: developer mode approved {}",
            record.kind.name(&record.id),
            folder.hash
        );
        record_approval(folder, None);
        approved = true;
    }

    approved
}

/// Developer mode approves a change on its own only when the manifest is
/// exactly the one last approved.
fn redevelops(since: &Since) -> bool {
    matches!(since, Since::Files)
}

/// Plugins in Developer mode, by `<kind>/<id>`. Never saved, so it ends with the session.
static DEVELOPING: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

pub fn developing(kind: Kind, id: &str) -> bool {
    DEVELOPING
        .lock()
        .is_ok_and(|developing| developing.contains(&kind.name(id)))
}

pub fn set_developing(kind: Kind, id: &str, on: bool) {
    if let Ok(mut developing) = DEVELOPING.lock() {
        match on {
            true => developing.insert(kind.name(id)),
            false => developing.remove(&kind.name(id)),
        };
    }

    bump();
}

fn declares_scrobble_in(document: &Value) -> bool {
    document["capabilities"]["source"]["scrobble"]
        .as_bool()
        .unwrap_or(false)
}

/// Switching one on here approves nothing: a folder that isn't the approved
/// one goes straight back off in [`apply`].
pub fn set_enabled(kind: Kind, id: &str, on: bool, cx: &mut App) {
    if !on {
        set_developing(kind, id, false);
    }

    edit(kind, id, move |record| record.enabled = on);
    apply(cx);
}

pub fn set_scrobble(id: &str, on: bool) {
    edit(Kind::Plugin, id, move |record| record.scrobble = on);
}

pub fn set_lyrics(id: &str, on: bool) {
    edit(Kind::Plugin, id, move |record| record.lyrics = on);
}

pub fn set_metadata(id: &str, on: bool) {
    edit(Kind::Plugin, id, move |record| record.metadata = on);
}

pub fn set_artist(id: &str, on: bool) {
    edit(Kind::Plugin, id, move |record| record.artist = on);
}

pub fn hide_sandbox_note(kind: Kind, id: &str) {
    edit(kind, id, |record| record.sandbox_note_hidden = true);
}

pub fn set_config(kind: Kind, id: &str, key: &str, value: Value) {
    let key = key.to_string();
    edit(kind, id, move |record| {
        if !record.config.is_object() {
            record.config = json!({});
        }
        if let Some(config) = record.config.as_object_mut() {
            config.insert(key, value);
        }
    });
}

fn edit(kind: Kind, id: &str, change: impl FnOnce(&mut PluginRecord) + Send + 'static) {
    let id = id.to_string();
    Settings::update(move |s| {
        if let Some(record) = s.accounts.plugins.iter_mut().find(|r| r.is(kind, &id)) {
            change(record);
        }
    });
}

/// rox's record of it, its approval, its cache and what it put in the library go. Its
/// files stay where they are.
pub fn remove(kind: Kind, id: &str, cx: &mut App) -> Task<Result<usize, String>> {
    let Some(library) = cx.try_global::<Wiring>().map(|w| w.library.clone()) else {
        return Task::ready(Err(NO_HOST.to_string()));
    };

    let caches = caches_of(kind, id);
    let source = source_of(id);
    let stopping = take_host(kind, id);

    settings::forget_plugin(kind, id);
    set_developing(kind, id, false);

    live_moved();
    bump();
    crate::renderers::enforce(cx);

    write(library, cx, move |db_path| {
        if let Some(running) = stopping {
            running.host.stop("removed");
        }

        for cache in &caches {
            remove_cache(cache);
        }

        if kind == Kind::Renderer {
            return Ok(0);
        }

        let mut conn = store::open(&db_path).map_err(|e| e.to_string())?;
        members::remove_source(&mut conn, &source).map_err(|e| e.to_string())
    })
}

/// Moves its package file or folder to the trash, then does everything [`remove`] does. When
/// the move fails, it's left switched off with its record and approval, and the reason comes back.
pub fn uninstall(
    kind: Kind,
    id: &str,
    trash: fn(&Path) -> Result<(), String>,
    cx: &mut App,
) -> Task<Result<(), String>> {
    let Some(folder) = loaded().into_iter().find(|folder| folder.is(kind, id)) else {
        return Task::ready(Err(format!("no {} {id}", kind.noun())));
    };

    let entry = match &folder.origin {
        Origin::Package(archive) => archive.clone(),
        Origin::Folder => folder.dir.clone(),
    };
    let roots = roots().map(|(_, dir)| dir);

    let copies = rox_plugins::manifest::valid_id(id)
        .then(|| package::copies_of(&settings::plugin_cache_dir(), kind, id));
    let stopping = take_host(kind, id);

    set_enabled(kind, id, false, cx);

    let gone = id.to_string();
    let trashing = cx.background_executor().spawn(async move {
        if let Some(running) = stopping {
            running.host.stop("uninstalled");
        }
        if kind == Kind::Renderer {
            crate::renderers::halt_now(&gone);
        }

        // After the stop, since Windows won't move a running program's files.
        trash_entry(&entry, &roots, trash)?;
        log::info!(
            "{}: moved {} to the trash",
            kind.name(&gone),
            entry.display()
        );

        if let Some(copies) = &copies {
            remove_cache(copies);
        }

        Ok(())
    });

    let id = id.to_string();
    cx.spawn(async move |cx| {
        if let Err(e) = trashing.await {
            log::warn!("{}: not uninstalled: {e}", kind.name(&id));
            cx.update(rescan).ok();
            return Err(e);
        }

        let removing = cx
            .update(|cx| {
                let removing = remove(kind, &id, cx);
                rescan(cx);
                removing
            })
            .map_err(|e| e.to_string())?;

        if let Err(e) = removing.await {
            log::warn!("{}: removing its rows failed: {e}", kind.name(&id));
        }

        Ok(())
    })
}

fn take_host(kind: Kind, id: &str) -> Option<Arc<Running>> {
    match kind {
        Kind::Plugin => HOSTS
            .write()
            .ok()
            .and_then(|mut table| table.remove(&source_of(id))),
        Kind::Renderer => None,
    }
}

fn caches_of(kind: Kind, id: &str) -> Vec<PathBuf> {
    // The plain-name check keeps each delete in its own folder, the kind off the other kind's.
    match (rox_plugins::manifest::valid_id(id), kind) {
        (false, _) => Vec::new(),
        (true, Kind::Renderer) => vec![settings::renderer_cache_dir(id)],
        (true, Kind::Plugin) => vec![settings::plugin_home_dir(id)],
    }
}

fn trash_entry(
    entry: &Path,
    roots: &[PathBuf],
    trash: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let entry = inside_package_dirs(entry, roots)?;
    trash(&entry)
}

/// Trust boundary: only an entry directly in a kind's folder is trashed, its parent resolved
/// and the entry not, so a link goes as the link and never what it points at.
fn inside_package_dirs(entry: &Path, roots: &[PathBuf]) -> Result<PathBuf, String> {
    let refused = || {
        format!(
            "{} isn't in the plugins or renderers folder",
            entry.display()
        )
    };

    let name = entry
        .file_name()
        .filter(|name| !name.is_empty() && *name != "." && *name != "..")
        .ok_or_else(refused)?;
    let parent = entry
        .parent()
        .and_then(|parent| parent.canonicalize().ok())
        .ok_or_else(refused)?;

    let inside = roots
        .iter()
        .filter_map(|root| root.canonicalize().ok())
        .any(|root| root == parent);
    if !inside {
        return Err(refused());
    }

    let entry = parent.join(name);
    entry
        .symlink_metadata()
        .map_err(|e| format!("{}: {e}", entry.display()))?;

    Ok(entry)
}

fn remove_cache(cache: &Path) {
    match std::fs::remove_dir_all(cache) {
        Ok(()) => log::info!("plugins: removed {}", cache.display()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => log::warn!("plugins: couldn't remove {}: {e}", cache.display()),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grant {
    MusicSignals,
    Pointer,
    WantedSignals,
    Palette,
    Cover,
    Spectrum,
    /// TCP and UDP, never a unix socket.
    Network,
    Hosts,
    ReadLibrary,
    ReadFolders,
    PickedFolder,
}

pub fn grants(manifest: &Manifest) -> Vec<Grant> {
    let caps = &manifest.capabilities;
    match &caps.renderer {
        Some(cap) => renderer_grants(cap),
        None => plugin_grants(caps),
    }
}

fn renderer_grants(cap: &RendererCap) -> Vec<Grant> {
    let asks_signals = cap.signals.iter().any(|signal| signal.kind().is_some());
    let folders = cap.access.folders();
    let library = folders.contains(&Folder::Library);
    let named = folders.iter().any(|folder| *folder != Folder::Library);

    [
        (Grant::MusicSignals, true),
        (Grant::Pointer, true),
        (Grant::WantedSignals, asks_signals),
        (Grant::Palette, cap.palette),
        (Grant::Cover, cap.cover),
        (Grant::Spectrum, cap.spectrum),
        (Grant::Network, cap.access.network),
        (Grant::ReadLibrary, library),
        (Grant::ReadFolders, named),
    ]
    .into_iter()
    .filter(|(_, asked)| *asked)
    .map(|(grant, _)| grant)
    .collect()
}

fn plugin_grants(caps: &Capabilities) -> Vec<Grant> {
    let Some((false, access)) = rox_plugins::sandbox::plugin_asks(caps) else {
        return Vec::new();
    };

    let folders = access.folders();
    [
        (Grant::Network, access.network),
        (Grant::Hosts, !access.host_list().is_empty()),
        (Grant::ReadLibrary, folders.contains(&Folder::Library)),
        (
            Grant::ReadFolders,
            folders.iter().any(|folder| *folder != Folder::Library),
        ),
        (Grant::PickedFolder, !access.picked().is_empty()),
    ]
    .into_iter()
    .filter(|(_, asked)| *asked)
    .map(|(grant, _)| grant)
    .collect()
}

fn plugin_caps(doc: &Value) -> Option<Capabilities> {
    serde_json::from_value::<Capabilities>(doc["capabilities"].clone())
        .ok()
        .filter(|caps| caps.renderer.is_none())
}

fn runs_outside(caps: &Capabilities) -> bool {
    !matches!(rox_plugins::sandbox::plugin_asks(caps), Some((false, _)))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    CapabilityAdded(String),
    CapabilityRemoved(String),
    ProgramAdded(String),
    Scrobble(bool),
    Entry,
    ActionAdded(String),
    ActionChanged(String),
    ProviderAdded(ProviderDomain),
    Grant(Grant),
    Unconfined(bool),
}

/// Compares the manifests as written, so a capability this build doesn't
/// know yet still shows.
pub fn changes(approved: &Value, now: &Value) -> Vec<Change> {
    let keys = |doc: &Value| -> Vec<String> {
        doc["capabilities"]
            .as_object()
            .map(|caps| {
                caps.keys()
                    .filter(|key| *key != "sandbox" && *key != "unconfined")
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    };
    let programs = |doc: &Value| -> Vec<String> {
        doc["programs"]
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(|p| p.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    };

    let (was, is) = (keys(approved), keys(now));
    let mut found: Vec<Change> = is
        .iter()
        .filter(|key| !was.contains(key))
        .map(|key| Change::CapabilityAdded(key.clone()))
        .collect();
    found.extend(
        was.iter()
            .filter(|key| !is.contains(key))
            .map(|key| Change::CapabilityRemoved(key.clone())),
    );

    let features = |doc: &Value| -> Vec<String> {
        doc["capabilities"]["source"]
            .as_object()
            .map(|source| {
                source
                    .iter()
                    .filter(|(key, value)| {
                        *key != "scrobble" && (value.as_bool() == Some(true) || value.is_object())
                    })
                    .map(|(key, _)| key.clone())
                    .collect()
            })
            .unwrap_or_default()
    };
    if approved["capabilities"]["source"].is_object() {
        let had = features(approved);
        found.extend(
            features(now)
                .into_iter()
                .filter(|feature| !had.contains(feature))
                .map(Change::CapabilityAdded),
        );
    }

    let offers = |doc: &Value, domain: ProviderDomain| {
        doc["capabilities"]["providers"][domain.key()].as_bool() == Some(true)
    };
    found.extend(
        ProviderDomain::ALL
            .into_iter()
            .filter(|&domain| offers(now, domain) && !offers(approved, domain))
            .map(Change::ProviderAdded),
    );

    let actions = |doc: &Value| -> Vec<(String, Value)> {
        doc["capabilities"]["source"]["actions"]
            .as_array()
            .map(|list| {
                list.iter()
                    .map(|action| {
                        (
                            action["id"].as_str().unwrap_or("").to_string(),
                            action.clone(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let had = actions(approved);
    for (id, action) in actions(now) {
        let label = action["label"].as_str().unwrap_or(&id).to_string();

        match had.iter().find(|(old, _)| *old == id) {
            None => found.push(Change::ActionAdded(label)),
            Some((_, old)) if *old != action => found.push(Change::ActionChanged(label)),
            Some(_) => {}
        }
    }

    let before = programs(approved);
    found.extend(
        programs(now)
            .into_iter()
            .filter(|program| !before.contains(program))
            .map(Change::ProgramAdded),
    );

    let scrobbles = declares_scrobble_in(now);
    if scrobbles != declares_scrobble_in(approved) {
        found.push(Change::Scrobble(scrobbles));
    }

    if approved["entry"] != now["entry"] {
        found.push(Change::Entry);
    }

    let renderer = |doc: &Value| {
        serde_json::from_value::<RendererCap>(doc["capabilities"]["renderer"].clone()).ok()
    };
    if let (Some(was), Some(is)) = (renderer(approved), renderer(now)) {
        let had = renderer_grants(&was);
        found.extend(
            renderer_grants(&is)
                .into_iter()
                .filter(|grant| match grant {
                    Grant::WantedSignals => !had.contains(grant) || was.signals != is.signals,
                    Grant::ReadFolders => {
                        !had.contains(grant) || was.access.folders() != is.access.folders()
                    }
                    _ => !had.contains(grant),
                })
                .map(Change::Grant),
        );

        if was.unconfined != is.unconfined {
            found.push(Change::Unconfined(is.unconfined));
        }
    }

    if let (Some(was), Some(is)) = (plugin_caps(approved), plugin_caps(now)) {
        let had = plugin_grants(&was);
        let folders = |caps: &Capabilities| caps.sandbox.as_ref().map(Access::folders);
        let hosts = |caps: &Capabilities| caps.sandbox.as_ref().map(|a| a.host_list().to_vec());
        let picked = |caps: &Capabilities| caps.sandbox.as_ref().map(Access::picked);
        found.extend(
            plugin_grants(&is)
                .into_iter()
                .filter(|grant| match grant {
                    Grant::ReadFolders => !had.contains(grant) || folders(&was) != folders(&is),
                    Grant::Hosts => !had.contains(grant) || hosts(&was) != hosts(&is),
                    Grant::PickedFolder => !had.contains(grant) || picked(&was) != picked(&is),
                    _ => !had.contains(grant),
                })
                .map(Change::Grant),
        );

        if runs_outside(&was) != runs_outside(&is) {
            found.push(Change::Unconfined(runs_outside(&is)));
        }
    }

    found
}

pub fn dropped(approved: &Value, now: &Value) -> Vec<Grant> {
    let has = grants_in(now);
    grants_in(approved)
        .into_iter()
        .filter(|grant| !has.contains(grant))
        .collect()
}

pub fn grants_in(doc: &Value) -> Vec<Grant> {
    if let Some(caps) = plugin_caps(doc) {
        return plugin_grants(&caps);
    }

    serde_json::from_value::<RendererCap>(doc["capabilities"]["renderer"].clone())
        .map(|cap| renderer_grants(&cap))
        .unwrap_or_default()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Since {
    Declared(Vec<Change>),
    Manifest,
    Files,
    Nothing,
}

pub fn since(approved: &Value, approved_hash: &str, now: &Value, hash: &str) -> Since {
    let declared = changes(approved, now);
    if !declared.is_empty() {
        return Since::Declared(declared);
    }

    match (approved == now, approved_hash == hash) {
        (false, _) => Since::Manifest,
        (true, false) => Since::Files,
        (true, true) => Since::Nothing,
    }
}

struct Reader {
    stream: Option<Stream>,
    host: Host,
    source: String,
    key: String,
    asked: AtomicBool,
}

const FLAGS_AFTER_CLOSE: Duration = Duration::from_secs(10);

impl Reader {
    fn new(stream: Stream, host: Host, source: &str, key: &str) -> Reader {
        Reader {
            stream: Some(stream),
            host,
            source: source.to_string(),
            key: key.to_string(),
            asked: AtomicBool::new(false),
        }
    }

    fn ask_flags(&self, after: Duration) {
        if !asks_flags(&self.host) {
            return;
        }

        let (host, source, key) = (self.host.clone(), self.source.clone(), self.key.clone());
        let spawned = std::thread::Builder::new()
            .name("plugin-row-flags".into())
            .spawn(move || {
                std::thread::sleep(after);

                let params = json!({ "items": [key] });
                let answer = host
                    .call("source.flags", params, host.timeouts().listing)
                    .and_then(wire::decode::<wire::FlagsAnswer>);
                match answer {
                    Ok(answer) => crate::plugin_actions::report(&source, answer.flags),
                    Err(e) => log::debug!("{source}: flags for {key}: {e}"),
                }
            });

        if let Err(e) = spawned {
            log::warn!(
                "{}: couldn't ask for {}'s flags: {e}",
                self.source,
                self.key
            );
        }
    }
}

impl ReadAt for Reader {
    fn read_at(&self, offset: u64, len: usize) -> Result<Vec<u8>, String> {
        let Some(stream) = &self.stream else {
            return Ok(Vec::new());
        };
        let data = stream.read_at(offset, len)?;

        let end = offset + data.len() as u64;
        let whole = stream.length.is_some_and(|length| end >= length);
        if whole && !self.asked.swap(true, Ordering::Relaxed) {
            self.ask_flags(Duration::ZERO);
        }

        Ok(data)
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        drop(self.stream.take());
        self.ask_flags(FLAGS_AFTER_CLOSE);
    }
}

fn asks_flags(host: &Host) -> bool {
    host.manifest()
        .capabilities
        .source
        .as_ref()
        .is_some_and(|cap| cap.actions.iter().any(|action| !action.when.is_empty()))
}

static OPENED_WARM: AtomicU64 = AtomicU64::new(0);
static OPENED_JOINED: AtomicU64 = AtomicU64::new(0);
static OPENED_COLD: AtomicU64 = AtomicU64::new(0);

pub(crate) fn applied() -> bool {
    FIRST_APPLY.is_open() || !STARTED.load(Ordering::Relaxed)
}

pub(crate) fn await_first_apply(source: &str) {
    if applied() {
        return;
    }

    let began = Instant::now();
    let ready = FIRST_APPLY.wait(FIRST_APPLY_WAIT);
    log::info!(
        "{source}: waited {:.0} ms for the first apply{}",
        began.elapsed().as_secs_f64() * 1000.0,
        if ready { "" } else { ", and gave up" }
    );
}

#[derive(Clone, Debug, PartialEq)]
pub struct Chapter {
    pub start_secs: f64,
    pub title: String,
}

static CHAPTERS: Mutex<Vec<(SourceKey, Arc<[Chapter]>)>> = Mutex::new(Vec::new());
type SourceKey = (String, String);
const CHAPTERS_KEPT: usize = 8;

fn tidy_chapters(sent: &[wire::Chapter]) -> Vec<Chapter> {
    let mut chapters: Vec<Chapter> = sent
        .iter()
        .filter(|chapter| !chapter.title.trim().is_empty())
        .map(|chapter| Chapter {
            start_secs: chapter.start_ms as f64 / 1000.0,
            title: chapter.title.trim().to_string(),
        })
        .collect();

    chapters.sort_by(|a, b| a.start_secs.total_cmp(&b.start_secs));
    chapters.dedup_by(|later, earlier| later.start_secs == earlier.start_secs);
    chapters
}

fn note_chapters(source: &str, key: &str, sent: &[wire::Chapter]) {
    let id = (source.to_string(), key.to_string());
    let mut kept = CHAPTERS.lock().unwrap_or_else(|e| e.into_inner());
    kept.retain(|(at, _)| *at != id);

    let chapters = tidy_chapters(sent);
    if chapters.is_empty() {
        return;
    }

    kept.push((id, chapters.into()));
    if kept.len() > CHAPTERS_KEPT {
        kept.remove(0);
    }
}

pub fn chapters(source: &str, key: &str) -> Arc<[Chapter]> {
    CHAPTERS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|((s, k), _)| s == source && k == key)
        .map(|(_, chapters)| chapters.clone())
        .unwrap_or_else(|| Arc::from([]))
}

fn open(stream: &PluginStream) -> Result<Opened, String> {
    await_first_apply(&stream.source);

    let host = host_for(&stream.source)?;
    let began = Instant::now();

    let (opened, how) = match take_preopened(&stream.source, &stream.key, host.timeouts().open) {
        Some((opened, joined)) => {
            let counter = if joined { &OPENED_JOINED } else { &OPENED_WARM };
            counter.fetch_add(1, Ordering::Relaxed);
            (
                opened,
                if joined {
                    "joined a pre-open"
                } else {
                    "pre-opened"
                },
            )
        }
        None => {
            OPENED_COLD.fetch_add(1, Ordering::Relaxed);
            (
                Stream::open(&host, &stream.key, Options::default())?,
                "cold",
            )
        }
    };

    log::info!(
        "{}: open {} {how} in {:.0} ms (pre-opened {}, joined {}, cold {} this run)",
        stream.source,
        stream.key,
        began.elapsed().as_secs_f64() * 1000.0,
        OPENED_WARM.load(Ordering::Relaxed),
        OPENED_JOINED.load(Ordering::Relaxed),
        OPENED_COLD.load(Ordering::Relaxed),
    );

    if !stream.live {
        note_chapters(&stream.source, &stream.key, &opened.chapters);
    }

    Ok(Opened {
        hint: opened.hint.clone(),
        length: opened.length,
        seekable: opened.seekable,
        buffer_whole: opened.buffer_whole,
        duration_ms: opened.duration_ms,
        reader: Box::new(Reader::new(
            opened,
            host.clone(),
            &stream.source,
            &stream.key,
        )),
    })
}

type Slot = Arc<(Mutex<Option<Result<Stream, String>>>, Condvar)>;

struct Preopen {
    since: Instant,
    slot: Slot,
}

static PREOPENED: LazyLock<Mutex<HashMap<(String, String), Preopen>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn take_preopened(source: &str, key: &str, wait: Duration) -> Option<(Stream, bool)> {
    let pending = PREOPENED
        .lock()
        .ok()?
        .remove(&(source.to_string(), key.to_string()))?;

    let (lock, ready) = &*pending.slot;
    let guard = lock.lock().ok()?;
    let joined = guard.is_none();
    let (mut guard, _) = ready
        .wait_timeout_while(guard, wait, |result| result.is_none())
        .ok()?;

    match guard.take()? {
        Ok(stream) if stream.alive() => Some((stream, joined)),
        Ok(_) => None,
        Err(e) => {
            log::info!("{source}: the pre-open of {key} failed: {e}");
            None
        }
    }
}

fn preopen(stream: PluginStream, cx: &App) {
    let Ok(host) = host_for(&stream.source) else {
        return;
    };

    let slot: Slot = Arc::new((Mutex::new(None), Condvar::new()));
    {
        let Ok(mut table) = PREOPENED.lock() else {
            return;
        };
        let id = (stream.source.clone(), stream.key.clone());
        if table.contains_key(&id) {
            return;
        }
        table.insert(
            id,
            Preopen {
                since: Instant::now(),
                slot: Arc::clone(&slot),
            },
        );
    }

    cx.background_executor()
        .spawn(async move {
            let began = Instant::now();
            let result = Stream::open(&host, &stream.key, Options::default());
            log::debug!(
                "{}: pre-opened {} in {:.0} ms",
                stream.source,
                stream.key,
                began.elapsed().as_secs_f64() * 1000.0
            );

            let (lock, ready) = &*slot;
            if let Ok(mut filled) = lock.lock() {
                *filled = Some(result);
            }
            ready.notify_all();
        })
        .detach();
}

fn sweep() {
    if let Ok(mut table) = PREOPENED.lock() {
        table.retain(|_, preopen| preopen.since.elapsed() < PREOPEN_KEEP);
    }
}

fn follow(player: Entity<Player>, cx: &mut App) {
    let mut audible: Option<usize> = None;
    let mut since = Instant::now();
    let mut opened = false;

    crate::player::observe_clock_app(&player, cx, move |player, cx| {
        let player = player.read(cx);
        let now = player.now_playing();

        let idx = now.as_ref().map(|now| now.audible_idx);
        if idx != audible {
            audible = idx;
            since = Instant::now();
            opened = false;
            sweep();
        }

        let Some(now) = now else {
            return;
        };

        let left = now
            .duration_secs
            .map(|total| (total - now.position_secs).max(0.0));

        if !preopen_due(since.elapsed(), left, player.crossfade_secs()) {
            opened = false;
            return;
        }

        if opened {
            return;
        }
        opened = true;

        for stream in worth_preopening(player.upcoming_locators(PREOPEN_AHEAD), left) {
            preopen(stream, cx);
        }
    });

    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(PREOPEN_KEEP / 2).await;
            sweep();
        }
    })
    .detach();
}

fn preopen_due(held: Duration, left: Option<f64>, fade_secs: f32) -> bool {
    if held < PREOPEN_SETTLE {
        return false;
    }

    let lead = fade_secs.max(0.0) as f64 + PREOPEN_LEAD.as_secs_f64();
    left.is_none_or(|left| left <= lead)
}

fn worth_preopening(upcoming: Vec<Locator>, left: Option<f64>) -> Vec<PluginStream> {
    let keep = PREOPEN_KEEP.as_secs_f64();
    let mut starts_in = left;
    let mut streams = Vec::new();

    for (i, locator) in upcoming.into_iter().enumerate() {
        if i > 0 && starts_in.is_none_or(|secs| secs >= keep) {
            break;
        }

        let Locator::Plugin(stream) = locator else {
            break;
        };

        starts_in = starts_in
            .zip(stream.duration_ms)
            .map(|(secs, ms)| secs + ms as f64 / 1000.0);

        if !stream.live {
            streams.push(stream);
        }
    }

    streams
}

fn track(mut wire: wire::Track) -> PluginTrack {
    let go_to = wire
        .go_to
        .take()
        .map(|nodes| go_to_json(&go_to_of(*nodes)))
        .unwrap_or_default();

    PluginTrack {
        key: wire.key,
        title: wire.title,
        artist: wire.artist,
        album_artist: wire.album_artist,
        album: wire.album,
        genre: wire.genre,
        year: wire.year,
        disc_no: wire.disc_no,
        track_no: wire.track_no,
        duration_ms: wire.duration_ms,
        codec: wire.codec,
        bitrate_kbps: wire.bitrate_kbps,
        live: wire.live,
        go_to,
    }
}

fn page(wire: wire::Page) -> Page {
    let mut go_to = HashMap::new();
    let mut flags = HashMap::new();

    let (entries, values) = wire
        .entries
        .into_iter()
        .map(|entry| match entry {
            wire::Entry::Node(mut node) => {
                if let Some(known) = node.flags.take() {
                    flags.insert(node.id.clone(), known);
                }

                (
                    Entry::Node {
                        id: node.id,
                        title: node.title,
                        subtitle: node.subtitle,
                        collection: node.collection,
                        kind: node.kind,
                        art: node.art,
                        home: node.home,
                    },
                    values_of(node.values),
                )
            }
            wire::Entry::Track(mut t) => {
                let values = values_of(std::mem::take(&mut t.values));
                if let Some(known) = t.flags.take() {
                    flags.insert(t.key.clone(), known);
                }
                if let Some(nodes) = &t.go_to {
                    go_to.insert(t.key.clone(), go_to_of((**nodes).clone()));
                }

                (Entry::Track(track(t)), values)
            }
            wire::Entry::Section(section) => (
                Entry::Section {
                    title: section.title,
                    tiles: section.layout == wire::Layout::Tiles,
                },
                Values::new(),
            ),
        })
        .unzip();

    Page {
        entries,
        cursor: wire.cursor,
        notice: wire.notice.map(|notice| Notice {
            text: notice.text,
            setup: notice.kind == wire::NoticeKind::Setup,
            link: notice.link.map(|link| NoticeLink {
                url: link.url,
                label: link.label,
            }),
        }),
        views: wire
            .views
            .into_iter()
            .map(|view| View {
                id: view.id,
                label: view.label,
            })
            .collect(),
        view: wire.view,
        fields: wire
            .fields
            .into_iter()
            .map(|field| Field {
                id: field.id,
                label: field.label,
                kind: field.kind,
            })
            .collect(),
        values,
        go_to,
        flags,
    }
}

fn go_to_json(go_to: &GoTo) -> String {
    serde_json::to_string(go_to).unwrap_or_default()
}

pub fn keep_go_to(db_path: &Path, source: &str, listed: &HashMap<String, GoTo>) {
    let found: Vec<(String, String)> = listed
        .iter()
        .map(|(key, go_to)| (key.clone(), go_to_json(go_to)))
        .collect();
    if found.is_empty() {
        return;
    }

    let wrote =
        store::open(db_path).and_then(|mut conn| members::keep_go_to(&mut conn, source, &found));
    if let Err(e) = wrote {
        log::warn!("{source}: keeping Go to from a listing: {e}");
    }
}

pub fn stored_go_to(db_path: &Path, source: &str, key: &str) -> Option<GoTo> {
    let conn = store::open(db_path).ok()?;
    let mut stored = members::go_to(&conn, source, &[key.to_string()]).ok()?;

    go_to_from(&stored.remove(key)?)
}

pub fn go_to_from(stored: &str) -> Option<GoTo> {
    serde_json::from_str(stored).ok()
}

fn go_to_of(wire: wire::GoTo) -> GoTo {
    GoTo {
        album: wire.album.map(Target::from),
        artists: wire.artists.into_iter().map(Target::from).collect(),
    }
}

fn listing(
    source: &str,
    method: &'static str,
    params: Value,
    cx: &App,
) -> Task<Result<Page, String>> {
    let source = source.to_string();

    cx.background_executor().spawn(async move {
        await_first_apply(&source);
        let host = host_for(&source)?;

        let timeout = host.timeouts().listing;
        let listed = host
            .call(method, params, timeout)
            .and_then(wire::decode::<wire::Page>)
            .map(page)?;

        crate::plugin_actions::note(&source, &listed.flags);
        Ok(listed)
    })
}

pub fn browse(
    source: &str,
    node: Option<String>,
    view: Option<String>,
    cursor: Option<String>,
    cx: &App,
) -> Task<Result<Page, String>> {
    let mut params = json!({ "node": node, "cursor": cursor });
    with_view(&mut params, view);

    listing(source, "source.browse", params, cx)
}

pub fn search(
    source: &str,
    typed: String,
    view: Option<String>,
    cursor: Option<String>,
    cx: &App,
) -> Task<Result<Page, String>> {
    let criteria = Criteria::parse(&typed);
    let source = source.to_string();

    cx.background_executor().spawn(async move {
        await_first_apply(&source);
        let host = host_for(&source)?;
        let timeout = host.timeouts().listing;

        let ask = |cursor: Option<String>| {
            let mut params = json!({ "query": criteria.text, "cursor": cursor });
            with_view(&mut params, view.clone());
            if let (Some(wire), Some(params)) = (criteria.wire(), params.as_object_mut()) {
                params.insert("criteria".into(), wire);
            }

            host.call("source.search", params, timeout)
                .and_then(wire::decode::<wire::Page>)
        };

        let mut first = ask(cursor)?;
        first.entries = criteria.keep(first.entries);
        let mut walked = 1;
        while !Criteria::any_rows(&first.entries)
            && first.cursor.is_some()
            && walked < CRITERIA_PAGES
        {
            let next = ask(first.cursor.take())?;
            first.entries = criteria.keep(next.entries);
            first.cursor = next.cursor;
            walked += 1;
        }

        let listed = page(first);
        crate::plugin_actions::note(&source, &listed.flags);
        Ok(listed)
    })
}

fn search_text(source: &str, query: String, cx: &App) -> Task<Result<Page, String>> {
    let params = json!({ "query": query, "cursor": null });

    listing(source, "source.search", params, cx)
}

fn with_view(params: &mut Value, view: Option<String>) {
    if let (Some(view), Some(params)) = (view, params.as_object_mut()) {
        params.insert("view".into(), Value::String(view));
    }
}

pub fn has_radio(source: &str) -> bool {
    offers(source, |cap| cap.radio)
}

pub fn any_radio() -> bool {
    if !allowed() {
        return false;
    }

    HOSTS.read().is_ok_and(|table| {
        table.values().any(|running| {
            running
                .host
                .manifest()
                .capabilities
                .source
                .as_ref()
                .is_some_and(|cap| cap.radio)
        })
    })
}

pub fn has_links(source: &str) -> bool {
    offers(source, |cap| cap.links)
}

fn offers(source: &str, what: impl Fn(&SourceCap) -> bool) -> bool {
    running(source).is_some_and(|running| {
        running
            .host
            .manifest()
            .capabilities
            .source
            .as_ref()
            .is_some_and(what)
    })
}

pub fn link(source: &str, item: String, cx: &App) -> Task<Result<Option<String>, String>> {
    let source = source.to_string();

    cx.background_executor().spawn(async move {
        await_first_apply(&source);
        let host = host_for(&source)?;

        let answer = host.call(
            "source.link",
            json!({ "item": item }),
            host.timeouts().listing,
        )?;
        if answer.is_null() {
            return Ok(None);
        }

        wire::decode::<wire::Link>(answer).map(|link| Some(link.url))
    })
}

pub fn lyrics_from(source: &str) -> Option<String> {
    let id = source.strip_prefix(PLUGIN_PREFIX)?;
    let on = Settings::load()
        .accounts
        .plugins
        .iter()
        .any(|record| record.is(Kind::Plugin, id) && record.lyrics);
    if !on {
        return None;
    }

    let running = running(source)?;
    let cap = running.host.manifest().capabilities.source.as_ref()?;

    cap.lyrics.then(|| cap.label.clone())
}

#[derive(Clone, Debug, PartialEq)]
pub struct PluginProvider {
    pub source: String,
    pub label: String,
}

/// Sorted, since rox-net keys its session cache on the order.
pub fn providers_on(domain: ProviderDomain) -> Vec<PluginProvider> {
    let mut on: Vec<PluginProvider> = Settings::load()
        .accounts
        .plugins
        .iter()
        .filter(|record| record.kind == Kind::Plugin)
        .filter(|record| match domain {
            ProviderDomain::Lyrics => record.lyrics,
            ProviderDomain::Metadata => record.metadata,
            ProviderDomain::Artist => record.artist,
        })
        .filter_map(|record| {
            let source = source_of(&record.id);
            let running = running(&source)?;
            let manifest = running.host.manifest();

            manifest
                .capabilities
                .providers
                .has(domain)
                .then(|| PluginProvider {
                    label: manifest.name.clone(),
                    source,
                })
        })
        .collect();
    on.sort_by(|a, b| a.label.cmp(&b.label).then_with(|| a.source.cmp(&b.source)));

    on
}

pub fn lyrics(source: &str, key: &str) -> Result<Option<(String, bool)>, String> {
    await_first_apply(source);
    let host = host_for(source)?;

    let answer = host.call(
        "source.lyrics",
        json!({ "key": key }),
        host.timeouts().listing,
    )?;
    if answer.is_null() {
        return Ok(None);
    }

    wire::decode::<wire::LyricsAnswer>(answer).map(|sheet| Some((sheet.text, sheet.synced)))
}

pub fn provider_lyrics(source: &str, query: &TrackQuery) -> Result<Vec<LyricsCandidate>, String> {
    let Some((label, answer)) = ask_provider(source, ProviderDomain::Lyrics, track_params(query))?
    else {
        return Ok(Vec::new());
    };
    let found = wire::decode::<wire::LyricsCandidates>(answer)?;

    Ok(found
        .candidates
        .into_iter()
        .map(|hit| LyricsCandidate {
            provider: Cow::Owned(label.clone()),
            artist: hit.artist,
            title: hit.title,
            album: hit.album,
            duration_secs: hit.duration_secs,
            synced: hit.synced,
            text: hit.text,
            confidence: 0.0,
            hint: hit.confidence,
        })
        .collect())
}

pub fn provider_metadata(
    source: &str,
    query: &TrackQuery,
) -> Result<Vec<MetadataCandidate>, String> {
    let Some((label, answer)) =
        ask_provider(source, ProviderDomain::Metadata, track_params(query))?
    else {
        return Ok(Vec::new());
    };
    let found = wire::decode::<wire::MetadataCandidates>(answer)?;

    Ok(found
        .candidates
        .into_iter()
        .map(|hit| MetadataCandidate {
            provider: Cow::Owned(label.clone()),
            title: hit.title,
            artist: hit.artist,
            album: hit.album,
            album_artist: hit.album_artist,
            artist_sort: hit.artist_sort,
            album_artist_sort: hit.album_artist_sort,
            year: hit.year,
            track_no: hit.track_no,
            disc_no: hit.disc_no,
            duration_secs: hit.duration_secs,
            confidence: 0.0,
            hint: hit.confidence,
        })
        .collect())
}

pub fn provider_artist(
    source: &str,
    name: &str,
    lang: &str,
) -> Result<Option<wire::ArtistSheet>, String> {
    let params = json!({ "name": name, "lang": lang });
    let Some((_, answer)) = ask_provider(source, ProviderDomain::Artist, params)? else {
        return Ok(None);
    };

    wire::decode::<wire::ArtistSheet>(answer).map(Some)
}

/// A plugin is never sent a domain its manifest doesn't declare.
fn ask_provider(
    source: &str,
    domain: ProviderDomain,
    params: Value,
) -> Result<Option<(String, Value)>, String> {
    await_first_apply(source);
    let running = running(source).ok_or_else(|| NO_HOST.to_string())?;
    let manifest = running.host.manifest();
    if !manifest.capabilities.providers.has(domain) {
        return Err(format!("{source} doesn't offer {}", domain.key()));
    }

    let method = match domain {
        ProviderDomain::Lyrics => "provider.lyrics",
        ProviderDomain::Metadata => "provider.metadata",
        ProviderDomain::Artist => "provider.artist",
    };
    let host = &running.host;
    let answer = host.call(method, params, host.timeouts().listing)?;

    Ok((!answer.is_null()).then(|| (manifest.name.clone(), answer)))
}

fn track_params(query: &TrackQuery) -> Value {
    json!({
        "artist": query.artist,
        "title": query.title,
        "album": query.album,
        "duration_secs": query.duration_secs,
    })
}

fn radio_page(
    source: &str,
    seed: &str,
    cursor: Option<String>,
) -> Result<(Vec<PluginTrack>, Option<String>), String> {
    await_first_apply(source);
    let host = host_for(source)?;

    let params = json!({ "seed": seed, "cursor": cursor, "count": continuation::BATCH });
    let page = host
        .call("source.radio", params, host.timeouts().listing)
        .and_then(wire::decode::<wire::RadioPage>)?;

    Ok((page.tracks.into_iter().map(track).collect(), page.cursor))
}

struct Station {
    source: String,
    db_path: PathBuf,
    at: Mutex<(String, Option<String>)>,
    skip: Option<String>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct SavedStation {
    source: String,
    seed: String,
    cursor: Option<String>,
    #[serde(default)]
    skip: Option<String>,
}

fn station_db(cx: &App) -> Option<PathBuf> {
    Some(cx.try_global::<Wiring>()?.library.read(cx).db_path())
}

pub fn follow_on(source: &str, cx: &App) -> Option<continuation::Scope> {
    if !has_radio(source) {
        return None;
    }

    let station = Station {
        source: source.to_string(),
        db_path: station_db(cx)?,
        at: Mutex::new((String::new(), None)),
        skip: None,
    };

    Some(continuation::Scope::Provided(Arc::new(station)))
}

pub fn station_from(saved: &str, cx: &App) -> Option<continuation::Scope> {
    let saved: SavedStation = serde_json::from_str(saved).ok()?;
    if !saved.source.starts_with(PLUGIN_PREFIX) {
        return None;
    }

    let station = Station {
        source: saved.source,
        db_path: station_db(cx)?,
        at: Mutex::new((saved.seed, saved.cursor)),
        skip: saved.skip,
    };

    Some(continuation::Scope::Provided(Arc::new(station)))
}

const STATION_TRIES: usize = 3;

impl continuation::Provider for Station {
    fn saved(&self) -> Option<String> {
        let (seed, cursor) = self.at.lock().ok()?.clone();
        let saved = SavedStation {
            source: self.source.clone(),
            seed,
            cursor,
            skip: self.skip.clone(),
        };

        serde_json::to_string(&saved).ok()
    }

    fn next(&self, conn: &Connection, seed: &continuation::Seed) -> Vec<Pick> {
        let seen: HashSet<i64> = seed.recent.iter().copied().collect();

        for _ in 0..STATION_TRIES {
            let Ok(mut at) = self.at.lock() else {
                return Vec::new();
            };
            let (station, cursor) = at.clone();

            let station = match station.is_empty() {
                true => match self.last_heard(conn, seed) {
                    Some(heard) => heard,
                    None => return Vec::new(),
                },
                false => station,
            };

            let (tracks, next) = match radio_page(&self.source, &station, cursor) {
                Ok(page) => page,
                Err(e) => {
                    log::warn!("{}: radio from {station}: {e}", self.source);
                    return Vec::new();
                }
            };

            *at = match next {
                Some(next) => (station, Some(next)),
                None => (self.last_heard(conn, seed).unwrap_or(station), None),
            };
            drop(at);

            let picks = self.pick(&tracks, &seen, seed.count);
            if !picks.is_empty() {
                return picks;
            }
        }

        Vec::new()
    }
}

impl Station {
    fn last_heard(&self, conn: &Connection, seed: &continuation::Seed) -> Option<String> {
        seed.recent.iter().rev().find_map(|&id| {
            let key = store::key_for_id(conn, id).ok().flatten()?;
            (key.source.as_ref() == self.source).then(|| key.path.to_string_lossy().into_owned())
        })
    }

    fn pick(&self, tracks: &[PluginTrack], seen: &HashSet<i64>, count: usize) -> Vec<Pick> {
        let tracks: Vec<PluginTrack> = tracks
            .iter()
            .filter(|track| self.skip.as_ref() != Some(&track.key))
            .cloned()
            .collect();

        let write = || -> Result<Vec<i64>, String> {
            let mut conn = store::open(&self.db_path).map_err(|e| e.to_string())?;
            let keys =
                members::pick(&mut conn, &self.source, &tracks).map_err(|e| e.to_string())?;

            Ok(keys
                .iter()
                .filter_map(|key| {
                    let path = key.path.to_string_lossy();
                    store::id_for_path(&conn, &self.source, &path)
                        .ok()
                        .flatten()
                })
                .collect())
        };

        let ids = match write() {
            Ok(ids) => ids,
            Err(e) => {
                log::warn!("{}: radio rows: {e}", self.source);
                return Vec::new();
            }
        };

        let mut kept = HashSet::new();
        ids.into_iter()
            .filter(|id| !seen.contains(id) && kept.insert(*id))
            .take(count)
            .map(|id| Pick { id, group: None })
            .collect()
    }
}

const NODE_TRACKS: usize = 1000;

const NODE_PAGES: usize = 50;

fn list_node(source: &str, node: &str) -> Result<Vec<PluginTrack>, String> {
    await_first_apply(source);
    let host = host_for(source)?;
    let timeout = host.timeouts().listing;

    let mut tracks = Vec::new();
    let mut cursor: Option<String> = None;

    for _ in 0..NODE_PAGES {
        let params = json!({ "node": node, "cursor": cursor });
        let page = host
            .call("source.browse", params, timeout)
            .and_then(wire::decode::<wire::Page>)?;

        tracks.extend(page.entries.into_iter().filter_map(|entry| match entry {
            wire::Entry::Track(t) => Some(track(t)),
            _ => None,
        }));

        cursor = page.cursor;
        if cursor.is_none() || tracks.len() >= NODE_TRACKS {
            break;
        }
    }

    tracks.truncate(NODE_TRACKS);
    Ok(tracks)
}

pub fn node_tracks(source: &str, node: &str, cx: &App) -> Task<Result<Vec<PluginTrack>, String>> {
    let (source, node) = (source.to_string(), node.to_string());
    cx.background_executor()
        .spawn(async move { list_node(&source, &node) })
}

pub enum RadioSeed {
    Track(PluginTrack),
    Node(String),
}

pub fn play_similar(
    library: Entity<Library>,
    player: Entity<Player>,
    source: &str,
    seed: RadioSeed,
    cx: &mut App,
) -> Task<Result<(), String>> {
    let source = source.to_string();
    let db_path = library.read(cx).db_path();

    cx.spawn(async move |cx| {
        let asked = source.clone();
        let (seed, lead, skip, (batch, cursor)) = cx
            .background_executor()
            .spawn(async move {
                let (seed, lead, skip) = match seed {
                    RadioSeed::Track(track) => (track.key.clone(), Vec::new(), Some(track.key)),
                    RadioSeed::Node(node) => {
                        let lead = list_node(&asked, &node)?;
                        (node, lead, None)
                    }
                };

                let first = radio_page(&asked, &seed, None)?;
                Ok::<_, String>((seed, lead, skip, first))
            })
            .await?;

        let mut tracks = lead;
        let mut listed: HashSet<String> = tracks.iter().map(|t| t.key.clone()).collect();
        listed.extend(skip.clone());
        tracks.extend(batch.into_iter().filter(|t| listed.insert(t.key.clone())));

        if tracks.is_empty() {
            return Err(rox_i18n::t!("plugin-radio-empty").to_string());
        }

        let picked = cx
            .update(|cx| pick(library, &source, tracks, cx))
            .map_err(|e| e.to_string())?;
        let keys = picked.await?;

        let station = Station {
            source,
            db_path,
            at: Mutex::new((seed, cursor)),
            skip,
        };

        player
            .update(cx, |player, cx| {
                player.play_at(keys, 0, cx);

                player.set_scope(continuation::Scope::Provided(Arc::new(station)));
                player.shuffle_in_mode(ShuffleMode::Similar, cx);
            })
            .map_err(|e| e.to_string())
    })
}

pub fn play_similar_to_playing(
    library: Entity<Library>,
    player: Entity<Player>,
    cx: &mut App,
) -> Option<Task<Result<(), String>>> {
    let key = player.read(cx).now_playing()?.key;
    play_similar_to_key(library, player, &key, cx)
}

pub fn play_similar_to_key(
    library: Entity<Library>,
    player: Entity<Player>,
    key: &TrackKey,
    cx: &mut App,
) -> Option<Task<Result<(), String>>> {
    if key.origin() != rox_library::cue::Origin::Plugin {
        return None;
    }

    let source = key.source.to_string();
    if !has_radio(&source) {
        return None;
    }

    let conn = store::open(&library.read(cx).db_path()).ok()?;
    let item = key.path.to_string_lossy();
    let track = members::track(&conn, &source, &item).ok().flatten()?;

    Some(play_similar(
        library,
        player,
        &source,
        RadioSeed::Track(track),
        cx,
    ))
}

pub fn reload_library(cx: &mut App) {
    let Some(wiring) = cx.try_global::<Wiring>() else {
        return;
    };

    let library = wiring.library.clone();
    library.update(cx, |library, cx| library.reload_projection(cx));
}

pub fn action_icon(source: &str, action: &str) -> Option<gpui::SharedString> {
    let id = source.strip_prefix(PLUGIN_PREFIX)?;
    let folders = FOLDERS.read().ok()?;
    let folder = folders
        .iter()
        .find(|folder| folder.is(Kind::Plugin, id) && folder.runs())?;
    let (_, bytes) = folder
        .action_icons
        .iter()
        .find(|(name, _)| name == action)?;

    Some(rox_design::assets::plugin_icon(
        &format!("{id}.action.{action}"),
        &folder.hash,
        bytes,
    ))
}

pub fn icon(source: &str) -> Option<gpui::SharedString> {
    let id = source.strip_prefix(PLUGIN_PREFIX)?;
    let folders = FOLDERS.read().ok()?;
    let folder = folders
        .iter()
        .find(|folder| folder.is(Kind::Plugin, id) && folder.runs())?;
    let bytes = folder.icon.as_deref()?;

    Some(rox_design::assets::plugin_icon(id, &folder.hash, bytes))
}

fn refresh_flags(host: &Host, db_path: &Path, source: &str) {
    if !asks_flags(host) {
        return;
    }

    let keys = match store::open(db_path).and_then(|conn| members::keys(&conn, source)) {
        Ok(keys) => keys,
        Err(e) => {
            log::warn!("{source}: reading rows for their flags: {e}");
            return;
        }
    };

    for chunk in keys.chunks(wire::MAX_ENTRIES) {
        let params = json!({ "items": chunk });
        let answer = host
            .call("source.flags", params, host.timeouts().listing)
            .and_then(wire::decode::<wire::FlagsAnswer>);

        match answer {
            Ok(answer) => crate::plugin_actions::note(source, &answer.flags),
            Err(e) => {
                log::info!("{source}: no flags for its library rows: {e}");
                return;
            }
        }
    }
}

fn fetch_collection(
    host: &Host,
    collection: &str,
    token: &str,
) -> Result<Option<(Vec<PluginTrack>, String)>, String> {
    let timeouts = host.timeouts();
    let mut tracks = Vec::new();
    let mut cursor: Option<String> = None;

    for page in 0..MAX_SYNC_PAGES {
        let first = page == 0;
        let timeout = match first {
            true => timeouts.sync_first,
            false => timeouts.listing,
        };

        let sent = (first && !token.is_empty()).then_some(token);
        let params = json!({ "collection": collection, "token": sent, "cursor": cursor });
        let answer: wire::SyncPage = wire::decode(host.call("source.sync", params, timeout)?)?;

        if first && answer.unchanged {
            return Ok(None);
        }

        tracks.extend(answer.tracks.into_iter().map(track));

        match answer.cursor {
            Some(next) => cursor = Some(next),
            None => return Ok(Some((tracks, answer.token.unwrap_or_default()))),
        }
    }

    Err(rox_i18n::t!(
        "plugin-sync-still-paging",
        collection = collection.to_string(),
        pages = MAX_SYNC_PAGES.to_string()
    )
    .to_string())
}

fn sync_collection(
    host: &Host,
    db_path: &Path,
    source: &str,
    synced: &SyncedCollection,
) -> Result<Option<usize>, String> {
    let began = Instant::now();

    let resync = store::open(db_path)
        .and_then(|conn| members::needs_resync(&conn, source, &synced.id))
        .unwrap_or(false);
    let token = match resync {
        true => "",
        false => synced.token.as_str(),
    };

    let Some((tracks, token)) = fetch_collection(host, &synced.id, token)? else {
        log::info!("{source}: {} unchanged", synced.id);
        return Ok(None);
    };

    let mut conn = store::open(db_path).map_err(|e| e.to_string())?;
    members::set_collection(&mut conn, source, &synced.id, &tracks).map_err(|e| e.to_string())?;

    log::info!(
        "{source}: synced {} ({} tracks) in {:.1} s",
        synced.id,
        tracks.len(),
        began.elapsed().as_secs_f64()
    );

    let (id, collection) = (
        record_id(source).unwrap_or_default().to_string(),
        synced.id.clone(),
    );
    Settings::update(move |s| {
        let found = s
            .accounts
            .plugins
            .iter_mut()
            .find(|record| record.is(Kind::Plugin, &id))
            .and_then(|record| record.synced.iter_mut().find(|c| c.id == collection));
        if let Some(stored) = found {
            stored.token = token;
        }
    });
    bump();

    Ok(Some(tracks.len()))
}

pub fn record_for(source: &str) -> Option<PluginRecord> {
    let id = record_id(source)?;

    Settings::load()
        .accounts
        .plugins
        .into_iter()
        .find(|record| record.is(Kind::Plugin, id))
}

fn synced_of(source: &str) -> Vec<SyncedCollection> {
    record_for(source)
        .map(|record| record.synced)
        .unwrap_or_default()
}

fn write<T: Send + 'static>(
    library: Entity<Library>,
    cx: &mut App,
    work: impl FnOnce(PathBuf) -> Result<T, String> + Send + 'static,
) -> Task<Result<T, String>> {
    write_if(library, cx, move |db_path| (work(db_path), true))
}

fn write_if<T: Send + 'static>(
    library: Entity<Library>,
    cx: &mut App,
    work: impl FnOnce(PathBuf) -> (Result<T, String>, bool) + Send + 'static,
) -> Task<Result<T, String>> {
    let db_path = library.read(cx).db_path();

    cx.spawn(async move |cx| {
        let (result, wrote) = cx
            .background_executor()
            .spawn(async move { work(db_path) })
            .await;

        if wrote {
            library
                .update(cx, |library, cx| library.reload_projection(cx))
                .ok();
        }

        result
    })
}

pub fn set_synced(
    library: Entity<Library>,
    source: &str,
    collection: SyncedCollection,
    on: bool,
    cx: &mut App,
) -> Task<Result<usize, String>> {
    let Some(id) = record_id(source).map(str::to_string) else {
        return Task::ready(Err(NO_HOST.to_string()));
    };

    let host = match on {
        true => match host_for(source) {
            Ok(host) => Some(host),
            Err(e) => return Task::ready(Err(e)),
        },
        false => None,
    };

    let collection = SyncedCollection {
        token: String::new(),
        ..collection
    };
    let stored = collection.clone();
    Settings::update(move |s| {
        let Some(record) = s
            .accounts
            .plugins
            .iter_mut()
            .find(|r| r.is(Kind::Plugin, &id))
        else {
            return;
        };

        record.synced.retain(|c| c.id != stored.id);
        if on {
            record.synced.push(stored);
        }
    });
    bump();

    let source = source.to_string();
    write(library, cx, move |db_path| match host {
        Some(host) => {
            let synced = sync_collection(&host, &db_path, &source, &collection);
            refresh_flags(&host, &db_path, &source);
            synced.map(|rows| rows.unwrap_or(0))
        }

        None => {
            let mut conn = store::open(&db_path).map_err(|e| e.to_string())?;
            members::drop_collection(&mut conn, &source, &collection.id)
                .map(|_| 0)
                .map_err(|e| e.to_string())
        }
    })
}

pub fn restyle_synced(source: &str, seen: Vec<SyncedCollection>) {
    let Some(id) = record_id(source).map(str::to_string) else {
        return;
    };

    Settings::update(move |s| {
        let Some(record) = s
            .accounts
            .plugins
            .iter_mut()
            .find(|r| r.is(Kind::Plugin, &id))
        else {
            return;
        };

        for kept in record.synced.iter_mut() {
            if let Some(look) = seen.iter().find(|look| look.id == kept.id) {
                kept.title = look.title.clone();
                kept.subtitle = look.subtitle.clone();
                kept.kind = look.kind.clone();
                kept.art = look.art.clone();
            }
        }
    });
}

pub fn sync_now(
    library: Entity<Library>,
    source: &str,
    cx: &mut App,
) -> Task<Result<usize, String>> {
    let host = match host_for(source) {
        Ok(host) => host,
        Err(e) => return Task::ready(Err(e)),
    };

    let source = source.to_string();
    let collections = synced_of(&source);

    write_if(library, cx, move |db_path| {
        if let Err(e) = host.ensure() {
            return (Err(e), false);
        }

        let (mut written, mut wrote) = (0, false);
        for collection in &collections {
            match sync_collection(&host, &db_path, &source, collection) {
                Ok(Some(rows)) => (written, wrote) = (written + rows, true),
                Ok(None) => {}
                Err(e) => log::warn!("{source}: syncing {} failed: {e}", collection.id),
            }
        }

        refresh_flags(&host, &db_path, &source);
        (Ok(written), wrote)
    })
}

pub fn pick(
    library: Entity<Library>,
    source: &str,
    tracks: Vec<PluginTrack>,
    cx: &mut App,
) -> Task<Result<Vec<TrackKey>, String>> {
    if running(source).is_none() {
        return Task::ready(Err(NO_HOST.to_string()));
    }

    let source = source.to_string();
    write(library, cx, move |db_path| {
        let mut conn = store::open(&db_path).map_err(|e| e.to_string())?;
        members::pick(&mut conn, &source, &tracks).map_err(|e| e.to_string())
    })
}

pub fn save(
    library: Entity<Library>,
    source: &str,
    tracks: Vec<PluginTrack>,
    cx: &mut App,
) -> Task<Result<Vec<TrackKey>, String>> {
    let source = source.to_string();
    write(library, cx, move |db_path| {
        let mut conn = store::open(&db_path).map_err(|e| e.to_string())?;
        members::save(&mut conn, &source, &tracks).map_err(|e| e.to_string())
    })
}

pub fn unsave(
    library: Entity<Library>,
    source: &str,
    paths: Vec<String>,
    cx: &mut App,
) -> Task<Result<usize, String>> {
    let source = source.to_string();
    write(library, cx, move |db_path| {
        let mut conn = store::open(&db_path).map_err(|e| e.to_string())?;
        members::unsave(&mut conn, &source, &paths).map_err(|e| e.to_string())
    })
}

pub fn cover(source: &str, key: &str) -> Option<Vec<u8>> {
    await_first_apply(source);

    let host = host_for(source).ok()?;
    let answer = host
        .call("source.cover", json!({ "key": key }), host.timeouts().cover)
        .inspect_err(|e| log::debug!("{source}: cover for {key}: {e}"))
        .ok()?;

    if answer.is_null() {
        return None;
    }

    let cover: wire::Cover = wire::decode(answer).ok()?;
    cover.bytes().ok().filter(|bytes| !bytes.is_empty())
}

pub fn declares_scrobble(source: &str) -> bool {
    running(source).is_some_and(|running| {
        running
            .host
            .manifest()
            .capabilities
            .source
            .as_ref()
            .is_some_and(|cap| cap.scrobble)
    })
}

#[derive(Clone, Debug)]
pub struct RunningPlugin {
    pub id: String,
    pub name: String,
    pub panels: Vec<rox_plugins::manifest::DeclaredPanel>,
}

pub fn running_plugins() -> Vec<RunningPlugin> {
    if !allowed() {
        return Vec::new();
    }
    let Ok(table) = HOSTS.read() else {
        return Vec::new();
    };

    let mut plugins: Vec<RunningPlugin> = table
        .iter()
        .filter_map(|(source, running)| {
            let manifest = running.host.manifest();

            manifest.capabilities.source.as_ref()?;

            Some(RunningPlugin {
                id: record_id(source)?.to_string(),
                name: manifest.name.clone(),
                panels: manifest.capabilities.panels.clone(),
            })
        })
        .collect();
    plugins.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));

    plugins
}

pub fn answers(source: &str) -> bool {
    allowed()
        && running(source)
            .is_some_and(|running| !matches!(running.host.status(), Status::Stopped(_)))
}

pub fn unavailable(source: &str) -> Option<Unavailable> {
    if !allowed() {
        return Some(Unavailable::PluginsOff);
    }

    if let Some(running) = running(source) {
        return match running.host.status() {
            Status::Stopped(_) => Some(Unavailable::Stopped),
            _ => None,
        };
    }

    let id = record_id(source)?;
    let folders = loaded();
    let Some(folder) = folders.iter().find(|folder| folder.is(Kind::Plugin, id)) else {
        return Some(Unavailable::Missing);
    };
    if !folder.runs() {
        return Some(Unavailable::Failed);
    }

    let record = Settings::load()
        .accounts
        .plugins
        .into_iter()
        .find(|record| record.is(Kind::Plugin, id));
    let approved_before = record.as_ref().is_some_and(|r| !r.hash.is_empty());
    if approved_before && !settings::plugin_approved(Kind::Plugin, id, &folder.hash) {
        return Some(Unavailable::Changed);
    }

    Some(Unavailable::SwitchedOff)
}

pub fn is_running(id: &str) -> bool {
    running(&source_of(id)).is_some()
}

pub fn live_sources() -> Vec<(String, String)> {
    let Ok(table) = HOSTS.read() else {
        return Vec::new();
    };

    let mut live: Vec<(String, String)> = table
        .iter()
        .filter(|(_, running)| running.host.manifest().capabilities.source.is_some())
        .filter(|(_, running)| !matches!(running.host.status(), Status::Stopped(_)))
        .map(|(source, running)| (source.clone(), running.label.clone()))
        .collect();
    live.sort();

    live
}

pub fn searchable_sources() -> Vec<(String, String)> {
    if !allowed() {
        return Vec::new();
    }

    live_sources()
}

pub fn find_track(
    library: Entity<Library>,
    source: &str,
    artist: String,
    title: String,
    cx: &mut App,
) -> Task<Result<Option<TrackKey>, String>> {
    let source = source.to_string();
    let searched = search_text(&source, format!("{artist} {title}"), cx);

    cx.spawn(async move |cx| {
        let page = searched.await?;
        let mut tracks: Vec<PluginTrack> = page
            .entries
            .into_iter()
            .filter_map(|entry| match entry {
                Entry::Track(track) => Some(track),
                _ => None,
            })
            .collect();

        let Some(at) = same_song(&tracks, &artist, &title) else {
            return Ok(None);
        };

        let track = tracks.swap_remove(at);
        let picked = cx
            .update(|cx| pick(library, &source, vec![track], cx))
            .map_err(|e| e.to_string())?;

        Ok(picked.await?.into_iter().next())
    })
}

fn same_song(tracks: &[PluginTrack], artist: &str, title: &str) -> Option<usize> {
    let rows = tracks
        .iter()
        .enumerate()
        .flat_map(|(at, track)| {
            let album_artist = (!track.album_artist.is_empty()
                && track.album_artist != track.artist)
                .then(|| (at as i64, track.album_artist.clone(), track.title.clone()));
            std::iter::once((at as i64, track.artist.clone(), track.title.clone()))
                .chain(album_artist)
        })
        .collect();

    let found = crate::names::Index::build(rows).resolve(artist, title);
    found.into_iter().min().map(|at| at as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sent(start_ms: u64, title: &str) -> wire::Chapter {
        wire::Chapter {
            start_ms,
            title: title.into(),
        }
    }

    fn plugin_row(key: &str, duration_ms: Option<u32>) -> Locator {
        Locator::Plugin(PluginStream {
            source: "plugin:example".into(),
            key: key.into(),
            live: false,
            duration_ms,
        })
    }

    fn keys(streams: &[PluginStream]) -> Vec<&str> {
        streams.iter().map(|s| s.key.as_str()).collect()
    }

    #[test]
    fn a_long_track_opens_whats_next_only_near_its_crossfade() {
        let held = Duration::from_secs(30);

        assert!(!preopen_due(held, Some(200.0), 6.0));
        assert!(preopen_due(held, Some(25.0), 6.0));
        assert!(
            !preopen_due(held, Some(25.0), 0.0),
            "no fade, a shorter lead"
        );
        assert!(
            !preopen_due(Duration::from_secs(1), Some(5.0), 6.0),
            "skipping through opens nothing"
        );
        assert!(preopen_due(held, None, 6.0), "no length, opens once held");
    }

    #[test]
    fn the_second_entry_opens_only_when_it_plays_before_the_sweep() {
        let short_next = vec![
            plugin_row("a", Some(20_000)),
            plugin_row("b", Some(200_000)),
        ];
        assert_eq!(keys(&worth_preopening(short_next, Some(15.0))), ["a", "b"]);

        let long_next = vec![
            plugin_row("a", Some(200_000)),
            plugin_row("b", Some(200_000)),
        ];
        assert_eq!(keys(&worth_preopening(long_next, Some(15.0))), ["a"]);

        let unknown_next = vec![plugin_row("a", None), plugin_row("b", None)];
        assert_eq!(keys(&worth_preopening(unknown_next, Some(15.0))), ["a"]);
    }

    #[test]
    fn chapters_come_sorted_with_the_blank_and_doubled_dropped() {
        let tidy = tidy_chapters(&[
            sent(271_000, " Story "),
            sent(0, "Intro"),
            sent(90_000, "  "),
            sent(271_000, "Again"),
        ]);

        assert_eq!(
            tidy,
            vec![
                Chapter {
                    start_secs: 0.0,
                    title: "Intro".into()
                },
                Chapter {
                    start_secs: 271.0,
                    title: "Story".into()
                },
            ]
        );
    }

    #[test]
    fn a_reopen_with_no_chapters_forgets_the_old_ones() {
        let (source, key) = ("plugin:test-chapters", "reopened");
        note_chapters(source, key, &[sent(0, "Intro")]);
        assert_eq!(chapters(source, key).len(), 1);

        note_chapters(source, key, &[]);
        assert!(chapters(source, key).is_empty());
        assert!(chapters(source, "never-opened").is_empty());
    }

    #[test]
    fn a_station_saves_where_it_got_to() {
        let station = Station {
            source: "plugin:example".into(),
            db_path: PathBuf::from("/nowhere/library.db"),
            at: Mutex::new(("t1".into(), Some("40".into()))),
            skip: Some("t1".into()),
        };

        let saved = continuation::Provider::saved(&station).expect("a station saves");
        let back: SavedStation = serde_json::from_str(&saved).unwrap();
        assert_eq!(
            (
                back.source.as_str(),
                back.seed.as_str(),
                back.cursor.as_deref()
            ),
            ("plugin:example", "t1", Some("40"))
        );
        assert_eq!(back.skip.as_deref(), Some("t1"), "the seed stays skipped");

        let following = Station {
            at: Mutex::new((String::new(), None)),
            ..station
        };
        let saved = continuation::Provider::saved(&following).unwrap();
        let back: SavedStation = serde_json::from_str(&saved).unwrap();
        assert!(
            back.seed.is_empty(),
            "a follow-on station still seeds itself after a restart"
        );
    }

    #[test]
    fn the_gate_wakes_a_waiter_when_it_opens() {
        let gate = Arc::new(Gate::new());
        let opener = Arc::clone(&gate);
        let thread = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            opener.open();
        });

        assert!(gate.wait(Duration::from_secs(10)));
        assert!(gate.is_open());
        thread.join().unwrap();
    }

    #[test]
    fn a_gate_nobody_opens_gives_up_at_its_limit() {
        let gate = Gate::new();
        let began = Instant::now();

        assert!(!gate.wait(Duration::from_millis(50)));
        assert!(began.elapsed() >= Duration::from_millis(50));
    }

    #[test]
    fn a_plugin_that_isnt_loaded_declares_nothing() {
        assert!(!declares_scrobble("plugin:never-loaded"));
        assert!(!declares_scrobble("subsonic:abc"));
    }

    fn folder_of(id: &str, caps: Value) -> Loaded {
        let document = json!({
            "id": id,
            "name": id,
            "version": "1",
            "api": 1,
            "entry": { "script": { "path": "run.sh", "interpreter": "sh" } },
            "capabilities": caps,
        });

        let manifest = rox_plugins::manifest::parse(&document.to_string()).unwrap();

        Loaded {
            id: id.into(),
            dir: PathBuf::from(id),
            origin: Origin::Folder,
            kind: manifest.kind(),
            manifest: Some(manifest),
            document,
            hash: format!("{id}-hash"),
            programs: Vec::new(),
            error: None,
            icon: None,
            action_icons: Vec::new(),
        }
    }

    #[test]
    fn a_renderer_is_not_started_with_the_plugins() {
        let renderer = folder_of("bars", json!({ "renderer": { "label": "Bars" } }));
        let source = folder_of("tones", json!({ "source": { "label": "Tones" } }));
        let provider = folder_of("words", json!({ "providers": { "lyrics": true } }));

        assert!(!hosts(&renderer), "a renderer gets no host");
        assert!(hosts(&source) && hosts(&provider));

        assert!(is_renderer(&renderer));
        assert!(!is_renderer(&source) && !is_renderer(&provider));

        let manifest = renderer.manifest.as_ref().unwrap();
        assert_eq!(grants(manifest), [Grant::MusicSignals, Grant::Pointer]);
        assert!(grants(source.manifest.as_ref().unwrap()).is_empty());

        assert_eq!(
            changes(&source.document, &renderer.document),
            [
                Change::CapabilityAdded("renderer".into()),
                Change::CapabilityRemoved("source".into()),
            ]
        );
    }

    #[test]
    fn plugins_off_stops_plugins_and_never_hosts_a_renderer() {
        let folders = [
            folder_of("bars", json!({ "renderer": { "label": "Bars" } })),
            folder_of("tones", json!({ "source": { "label": "Tones" } })),
        ];
        let on = |kind: Kind, id: &str| PluginRecord {
            id: id.into(),
            kind,
            enabled: true,
            ..Default::default()
        };
        let records = || vec![on(Kind::Renderer, "bars"), on(Kind::Plugin, "tones")];

        let with_plugins: Vec<String> =
            hosted(records(), &folders, &[], true).into_keys().collect();
        assert_eq!(with_plugins, ["plugin:tones"], "never the renderer");

        assert!(
            hosted(records(), &folders, &[], false).is_empty(),
            "a plugin switched on gets no host while plugins are off"
        );
        assert!(
            hosted(records(), &folders, &["plugin/tones".into()], true).is_empty(),
            "nor one changed since its approval"
        );
    }

    #[test]
    fn a_renderer_is_granted_what_its_manifest_asks_and_nothing_more() {
        let grants_of = |renderer: Value| {
            let folder = folder_of("bars", json!({ "renderer": renderer }));
            grants(folder.manifest.as_ref().unwrap())
        };
        let band = json!([{ "kind": "band", "low": 30, "high": 120 }]);
        use Grant::*;

        let cases = [
            (json!({ "label": "B" }), vec![MusicSignals, Pointer]),
            (
                json!({ "label": "B", "palette": true }),
                vec![MusicSignals, Pointer, Palette],
            ),
            (
                json!({ "label": "B", "cover": true }),
                vec![MusicSignals, Pointer, Cover],
            ),
            (
                json!({ "label": "B", "signals": band }),
                vec![MusicSignals, Pointer, WantedSignals],
            ),
            (
                json!({ "label": "B", "signals": band, "palette": true, "cover": true }),
                vec![MusicSignals, Pointer, WantedSignals, Palette, Cover],
            ),
            (
                json!({ "label": "B", "palette": false, "cover": false, "signals": [] }),
                vec![MusicSignals, Pointer],
            ),
            (
                json!({ "label": "B", "signals": [{ "kind": "sparkle" }] }),
                vec![MusicSignals, Pointer],
            ),
            (
                json!({ "label": "B", "gpu": true }),
                vec![MusicSignals, Pointer],
            ),
            (
                json!({ "label": "B", "spectrum": true }),
                vec![MusicSignals, Pointer, Spectrum],
            ),
            (
                json!({ "label": "B", "spectrum": false }),
                vec![MusicSignals, Pointer],
            ),
            (
                json!({ "label": "B", "signals": band, "palette": true, "cover": true, "spectrum": true }),
                vec![
                    MusicSignals,
                    Pointer,
                    WantedSignals,
                    Palette,
                    Cover,
                    Spectrum,
                ],
            ),
        ];

        for (renderer, want) in cases {
            assert_eq!(grants_of(renderer.clone()), want, "{renderer}");
        }
    }

    #[test]
    fn a_sandboxed_renderers_asks_are_grants_and_unconfined_a_change() {
        let doc = |renderer: Value| folder_of("bars", json!({ "renderer": renderer })).document;
        let bare = doc(json!({ "label": "B" }));
        let pictures = doc(json!({ "label": "B", "access": { "read": ["pictures"] } }));

        assert_eq!(
            changes(
                &bare,
                &doc(json!({ "label": "B", "access": { "network": true, "read": ["library"] } }))
            ),
            [
                Change::Grant(Grant::Network),
                Change::Grant(Grant::ReadLibrary)
            ]
        );
        assert_eq!(
            changes(&bare, &pictures),
            [Change::Grant(Grant::ReadFolders)]
        );

        let more = doc(json!({ "label": "B", "access": { "read": ["pictures", "videos"] } }));
        assert_eq!(
            changes(&pictures, &more),
            [Change::Grant(Grant::ReadFolders)]
        );
        let unknown = doc(json!({ "label": "B", "access": { "read": ["pictures", "holograms"] } }));
        assert!(changes(&pictures, &unknown).is_empty());

        let loose = doc(json!({ "label": "B", "unconfined": true }));
        assert_eq!(changes(&bare, &loose), [Change::Unconfined(true)]);
        assert_eq!(changes(&loose, &bare), [Change::Unconfined(false)]);
    }

    #[test]
    fn a_plugins_sandbox_asks_are_grants_and_leaving_it_a_change() {
        let doc = |extra: Value| {
            let mut caps = json!({ "source": { "label": "T" } });
            for (key, value) in extra.as_object().unwrap() {
                caps[key] = value.clone();
            }
            folder_of("tones", caps).document
        };
        let plain = doc(json!({}));
        let closed = doc(json!({ "sandbox": {} }));
        let open = doc(json!({ "sandbox": { "network": true, "read": ["library"] } }));

        assert!(changes(&plain, &closed).is_empty());
        assert!(changes(&closed, &plain).is_empty());
        assert_eq!(
            changes(&closed, &open),
            [
                Change::Grant(Grant::Network),
                Change::Grant(Grant::ReadLibrary)
            ]
        );
        assert_eq!(
            dropped(&open, &closed),
            [Grant::Network, Grant::ReadLibrary]
        );

        let loose = doc(json!({ "unconfined": true }));
        assert_eq!(changes(&closed, &loose), [Change::Unconfined(true)]);
        assert_eq!(changes(&plain, &loose), [Change::Unconfined(true)]);
        assert_eq!(changes(&loose, &plain), [Change::Unconfined(false)]);

        assert!(grants_in(&plain).is_empty());
        assert!(grants_in(&loose).is_empty(), "no asks outside the sandbox");
        assert_eq!(grants_in(&open), [Grant::Network, Grant::ReadLibrary]);
    }

    #[test]
    fn another_host_list_or_picked_field_is_a_change_to_approve() {
        let doc = |sandbox: Value| {
            json!({
                "id": "p", "name": "P", "version": "1", "api": 1,
                "entry": { "native": { "linux-x86_64": "a" } },
                "capabilities": { "source": { "label": "P" }, "sandbox": sandbox },
            })
        };

        let one = doc(json!({ "network": ["api.example.org"] }));
        let two = doc(json!({ "network": ["api.example.org", "*.cdn.example.org"] }));
        assert_eq!(changes(&one, &two), [Change::Grant(Grant::Hosts)]);
        assert!(changes(&one, &one).is_empty());
        assert_eq!(dropped(&two, &doc(json!({}))), [Grant::Hosts]);

        let any = doc(json!({ "network": true }));
        assert_eq!(changes(&any, &one), [Change::Grant(Grant::Hosts)]);
        assert_eq!(dropped(&any, &one), [Grant::Network]);

        let picked = doc(json!({ "read": ["config:folder"] }));
        let other = doc(json!({ "read": ["config:elsewhere"] }));
        assert_eq!(
            changes(&doc(json!({})), &picked),
            [Change::Grant(Grant::PickedFolder)]
        );
        assert_eq!(
            changes(&picked, &other),
            [Change::Grant(Grant::PickedFolder)]
        );
    }

    #[test]
    fn a_renderer_that_asks_for_more_shows_it_on_the_card() {
        let doc = |renderer: Value| folder_of("bars", json!({ "renderer": renderer })).document;
        let bare = doc(json!({ "label": "B" }));
        let band = json!([{ "kind": "band", "low": 30, "high": 120 }]);

        assert_eq!(
            changes(
                &bare,
                &doc(json!({ "label": "B", "palette": true, "cover": true }))
            ),
            [Change::Grant(Grant::Palette), Change::Grant(Grant::Cover)]
        );
        assert_eq!(
            changes(&bare, &doc(json!({ "label": "B", "signals": band }))),
            [Change::Grant(Grant::WantedSignals)]
        );

        let two = json!([
            { "kind": "band", "low": 30, "high": 120 },
            { "kind": "level" },
        ]);
        let with_band = doc(json!({ "label": "B", "signals": band, "cover": true }));
        assert_eq!(
            changes(
                &with_band,
                &doc(json!({ "label": "B", "signals": two, "cover": true }))
            ),
            [Change::Grant(Grant::WantedSignals)]
        );
        assert!(changes(&with_band, &bare).is_empty());
        assert!(changes(&with_band, &with_band).is_empty());

        let with_spectrum =
            doc(json!({ "label": "B", "signals": band, "cover": true, "spectrum": true }));
        assert_eq!(
            changes(&with_band, &with_spectrum),
            [Change::Grant(Grant::Spectrum)]
        );
        assert_eq!(
            since(&with_band, "a", &with_spectrum, "b"),
            Since::Declared(vec![Change::Grant(Grant::Spectrum)])
        );
        assert!(
            changes(&with_spectrum, &with_band).is_empty(),
            "asking for less"
        );

        let gpu = doc(json!({ "label": "B", "gpu": true }));
        assert!(changes(&bare, &gpu).is_empty());
        assert_eq!(since(&bare, "a", &gpu, "b"), Since::Manifest);

        assert_eq!(
            since(&with_band, "a", &bare, "b"),
            Since::Manifest,
            "dropping a grant is a manifest change"
        );
        assert_eq!(
            dropped(&with_band, &bare),
            [Grant::WantedSignals, Grant::Cover]
        );
        assert!(dropped(&bare, &with_band).is_empty());
    }

    #[test]
    fn developer_mode_approves_only_an_unchanged_manifest() {
        let approved = folder_of("bars", json!({ "renderer": { "label": "B" } })).document;
        let mut relabelled = approved.clone();
        relabelled["capabilities"]["renderer"]["label"] = json!("Bars");
        let mut redescribed = approved.clone();
        redescribed["meta"] = json!({ "description": "Louder." });
        let mut asking = approved.clone();
        asking["capabilities"]["renderer"]["palette"] = json!(true);

        assert!(redevelops(&since(&approved, "old", &approved, "new")));

        for now in [&relabelled, &redescribed, &asking] {
            assert!(!redevelops(&since(&approved, "old", now, "new")), "{now}");
        }
        assert!(matches!(
            since(&approved, "old", &asking, "new"),
            Since::Declared(_)
        ));
        assert_eq!(since(&approved, "old", &relabelled, "new"), Since::Manifest);

        assert!(!redevelops(&since(&approved, "same", &approved, "same")));
    }

    fn manifest(caps: Value, programs: Value, entry: &str) -> Value {
        json!({
            "id": "tones",
            "entry": { "script": { "path": entry, "interpreter": "python3" } },
            "capabilities": caps,
            "programs": programs,
        })
    }

    #[test]
    fn an_unchanged_manifest_has_no_changes() {
        let doc = manifest(json!({ "source": { "label": "T" } }), json!(["a"]), "t.py");
        assert!(changes(&doc, &doc).is_empty());
    }

    #[test]
    fn a_new_provider_domain_shows_on_the_card() {
        let before = manifest(
            json!({ "providers": { "lyrics": true } }),
            json!([]),
            "t.py",
        );
        let after = manifest(
            json!({ "providers": { "lyrics": true, "metadata": true } }),
            json!([]),
            "t.py",
        );
        assert_eq!(
            changes(&before, &after),
            vec![Change::ProviderAdded(ProviderDomain::Metadata)]
        );

        let bare = manifest(json!({}), json!([]), "t.py");
        let both = manifest(
            json!({ "providers": { "lyrics": true, "artist": true, "metadata": false } }),
            json!([]),
            "t.py",
        );
        assert_eq!(
            changes(&bare, &both),
            vec![
                Change::CapabilityAdded("providers".into()),
                Change::ProviderAdded(ProviderDomain::Lyrics),
                Change::ProviderAdded(ProviderDomain::Artist),
            ]
        );
    }

    #[test]
    fn the_diff_names_what_an_approval_would_grant() {
        let before = manifest(
            json!({ "source": { "label": "T" } }),
            json!(["a", "b"]),
            "t.py",
        );
        let after = manifest(
            json!({ "source": { "label": "T", "scrobble": true }, "panels": [] }),
            json!(["b", "c"]),
            "u.py",
        );

        assert_eq!(
            changes(&before, &after),
            vec![
                Change::CapabilityAdded("panels".into()),
                Change::ProgramAdded("c".into()),
                Change::Scrobble(true),
                Change::Entry,
            ]
        );

        let dropped = manifest(json!({}), json!(["b"]), "t.py");
        assert_eq!(
            changes(&before, &dropped),
            vec![Change::CapabilityRemoved("source".into())]
        );
    }

    #[test]
    fn features_and_actions_inside_a_source_show_too() {
        let export = json!({ "id": "export", "label": "Export", "on": ["track"] });
        let before = manifest(
            json!({ "source": { "label": "T", "radio": true, "actions": [export] } }),
            json!([]),
            "t.py",
        );

        let changed = json!({ "id": "export", "label": "Export", "on": ["track", "node"] });
        let download = json!({ "id": "download", "label": "Download", "on": ["track"] });
        let after = manifest(
            json!({ "source": { "label": "T", "radio": true, "links": true,
                                "actions": [changed, download] } }),
            json!([]),
            "t.py",
        );

        assert_eq!(
            changes(&before, &after),
            vec![
                Change::CapabilityAdded("links".into()),
                Change::ActionChanged("Export".into()),
                Change::ActionAdded("Download".into()),
            ]
        );
    }

    #[test]
    fn declaring_favourites_shows_as_a_new_capability() {
        let add = json!({ "id": "add", "label": "Add", "on": ["track"] });
        let drop = json!({ "id": "drop", "label": "Drop", "on": ["track"] });
        let before = manifest(
            json!({ "source": { "label": "T", "actions": [add.clone(), drop.clone()] } }),
            json!([]),
            "t.py",
        );
        let after = manifest(
            json!({ "source": { "label": "T", "actions": [add, drop],
                                "favourites": { "add": "add", "remove": "drop" } } }),
            json!([]),
            "t.py",
        );

        assert_eq!(
            changes(&before, &after),
            vec![Change::CapabilityAdded("favourites".into())]
        );
    }

    #[test]
    fn a_reapproval_claims_only_what_it_compared() {
        let mut approved = manifest(json!({ "source": { "label": "T" } }), json!([]), "t.py");
        approved["version"] = json!("1.0.0");
        approved["meta"] = json!({ "description": "Tones." });

        let mut meta = approved.clone();
        meta["meta"]["description"] = json!("Tones, louder.");
        assert_eq!(since(&approved, "old", &meta, "new"), Since::Manifest);

        assert_eq!(since(&approved, "old", &approved, "new"), Since::Files);

        let mut caps = approved.clone();
        caps["capabilities"]["panels"] = json!([]);
        let declared = Since::Declared(vec![Change::CapabilityAdded("panels".into())]);
        assert_eq!(since(&approved, "old", &caps, "new"), declared);

        let mut both = caps.clone();
        both["meta"]["description"] = json!("Tones, louder.");
        assert_eq!(since(&approved, "old", &both, "new"), declared);

        assert_eq!(since(&approved, "old", &approved, "old"), Since::Nothing);
    }

    #[test]
    fn a_first_approval_diffs_against_nothing() {
        let doc = manifest(json!({ "source": { "label": "T" } }), json!([]), "t.py");
        assert_eq!(
            changes(&Value::Null, &doc),
            vec![Change::CapabilityAdded("source".into()), Change::Entry]
        );
    }

    fn results(found: &[(&str, &str)]) -> Vec<PluginTrack> {
        found
            .iter()
            .map(|&(artist, title)| PluginTrack {
                key: format!("{artist}/{title}"),
                artist: artist.into(),
                title: title.into(),
                ..Default::default()
            })
            .collect()
    }

    #[test]
    fn the_same_song_wins_over_a_result_ranked_above_it() {
        let found = results(&[
            ("Air", "Sexy Boy (Karaoke Version)"),
            ("Air", "Kelly Watch the Stars"),
            ("Air", "Sexy Boy"),
            ("Air", "Sexy Boy"),
        ]);
        assert_eq!(same_song(&found, "air", "Sexy Boy"), Some(2));
    }

    #[test]
    fn a_bracketed_qualifier_on_either_side_is_still_the_song() {
        let found = results(&[("Boards of Canada", "Olson (2013 Remaster)")]);
        assert_eq!(same_song(&found, "Boards of Canada", "Olson"), Some(0));

        let found = results(&[("Boards of Canada", "Olson")]);
        assert_eq!(
            same_song(&found, "Boards of Canada", "Olson (Remastered)"),
            Some(0)
        );
    }

    #[test]
    fn a_cover_by_another_artist_is_not_the_song() {
        let found = results(&[("Some Covers Band", "Roygbiv")]);
        assert_eq!(same_song(&found, "Boards of Canada", "Roygbiv"), None);
    }

    #[test]
    fn two_takes_that_differ_only_by_qualifier_settle_nothing() {
        let found = results(&[("Air", "Sexy Boy (Live)"), ("Air", "Sexy Boy (Demo)")]);
        assert_eq!(same_song(&found, "Air", "Sexy Boy"), None);
    }

    #[test]
    fn a_credit_list_or_an_album_artist_finds_the_lead() {
        let found = results(&[("Lemaitre, Sofiloud", "Trip Sitter")]);
        assert_eq!(same_song(&found, "Lemaitre", "Trip Sitter"), Some(0));

        let mut found = results(&[("Sofiloud & Lemaitre", "Trip Sitter")]);
        found[0].album_artist = "Lemaitre".into();
        assert_eq!(same_song(&found, "Lemaitre", "Trip Sitter"), Some(0));
    }

    #[test]
    fn no_results_find_nothing() {
        assert_eq!(same_song(&[], "Air", "Sexy Boy"), None);
    }

    struct Installing(PathBuf);

    impl Installing {
        fn new(tag: &str) -> Installing {
            let root = std::env::temp_dir()
                .join(format!("rox-services-install-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);

            let folder = root.join("src/tones");
            std::fs::create_dir_all(folder.join("bin")).unwrap();
            std::fs::write(folder.join("bin/tones"), "binary").unwrap();
            let manifest = format!(
                r#"{{ "id": "tones", "name": "Tones", "version": "1", "api": 1,
                     "entry": {{ "native": {{ "{}": "bin/tones" }} }} }}"#,
                rox_plugins::manifest::platform()
            );
            std::fs::write(folder.join("plugin.json"), manifest).unwrap();
            package::pack(&folder, Kind::Plugin, &root.join("tones-1.0.roxp")).unwrap();

            Installing(root)
        }

        fn archive(&self) -> PathBuf {
            self.0.join("tones-1.0.roxp")
        }

        fn plugins(&self) -> PathBuf {
            self.0.join("plugins")
        }

        fn renderer(&self) -> PathBuf {
            let folder = self.0.join("src/glow");
            std::fs::create_dir_all(folder.join("bin")).unwrap();
            std::fs::write(folder.join("bin/glow"), "binary").unwrap();
            let manifest = format!(
                r#"{{ "id": "glow", "name": "Glow", "version": "1", "api": 1,
                     "entry": {{ "native": {{ "{}": "bin/glow" }} }},
                     "capabilities": {{ "renderer": {{ "label": "Glow" }} }} }}"#,
                rox_plugins::manifest::platform()
            );
            std::fs::write(folder.join("renderer.json"), manifest).unwrap();

            let archive = self.0.join("glow-1.0.roxr");
            package::pack(&folder, Kind::Renderer, &archive).unwrap();
            archive
        }
    }

    impl Drop for Installing {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn install_copies_the_package_under_its_id() {
        let scratch = Installing::new("copies");

        let id = install_into(&scratch.archive(), &scratch.0).unwrap();
        assert_eq!(id, "tones");

        let names: Vec<String> = std::fs::read_dir(scratch.plugins())
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["tones.roxp"]);
        assert_eq!(
            std::fs::read(scratch.plugins().join("tones.roxp")).unwrap(),
            std::fs::read(scratch.archive()).unwrap()
        );

        assert_eq!(
            install_into(&scratch.archive(), &scratch.0).unwrap(),
            "tones"
        );
    }

    #[test]
    fn a_renderer_installs_into_the_renderers_folder() {
        let scratch = Installing::new("renderer");
        let archive = scratch.renderer();

        assert_eq!(install_into(&archive, &scratch.0).unwrap(), "glow");
        assert!(scratch.0.join("renderers/glow.roxr").is_file());
        assert!(
            !scratch.plugins().exists(),
            "nothing lands among the plugins"
        );

        assert_eq!(
            install_file_as(&archive, Kind::Plugin).unwrap_err(),
            "this is a renderer: renderers.install and renderers.pack take it"
        );
    }

    #[test]
    fn a_plugin_and_a_renderer_with_one_id_both_install() {
        let scratch = Installing::new("one-id");
        std::fs::create_dir_all(scratch.0.join("renderers/tones")).unwrap();
        assert_eq!(
            install_into(&scratch.archive(), &scratch.0).unwrap(),
            "tones"
        );

        let folder = scratch.0.join("src/glow");
        let renderer = scratch.renderer();
        let manifest = std::fs::read_to_string(folder.join("renderer.json"))
            .unwrap()
            .replace(r#""id": "glow""#, r#""id": "tones""#);
        std::fs::write(folder.join("renderer.json"), manifest).unwrap();
        std::fs::remove_file(&renderer).unwrap();
        std::fs::remove_dir_all(scratch.0.join("renderers/tones")).unwrap();
        let renamed = scratch.0.join("src/renderer/tones");
        std::fs::create_dir_all(renamed.parent().unwrap()).unwrap();
        std::fs::rename(&folder, &renamed).unwrap();
        let named = scratch.0.join("tones.roxr");
        package::pack(&renamed, Kind::Renderer, &named).unwrap();

        assert_eq!(install_into(&named, &scratch.0).unwrap(), "tones");
        assert!(scratch.plugins().join("tones.roxp").is_file());
        assert!(scratch.0.join("renderers/tones.roxr").is_file());
    }

    #[test]
    fn install_refuses_an_id_a_folder_holds() {
        let scratch = Installing::new("folder");
        std::fs::create_dir_all(scratch.plugins().join("tones")).unwrap();

        let err = install_into(&scratch.archive(), &scratch.0).unwrap_err();
        assert_eq!(
            err,
            LoadError::Held {
                holder: Holder::Folder("plugins/tones".into()),
                kind: Kind::Plugin,
                id: "tones".into()
            }
        );
        assert!(!scratch.plugins().join("tones.roxp").exists());
    }

    #[test]
    fn install_refuses_an_id_another_package_holds() {
        let scratch = Installing::new("package");
        std::fs::create_dir_all(scratch.plugins()).unwrap();
        std::fs::copy(scratch.archive(), scratch.plugins().join("old.roxp")).unwrap();

        let err = install_into(&scratch.archive(), &scratch.0).unwrap_err();
        assert_eq!(err.to_string(), "old.roxp already holds plugin tones");
        assert!(!scratch.plugins().join("tones.roxp").exists());
    }

    /// A data folder with both kinds' folders, a folder elsewhere, and a stand-in trash
    /// that only ever moves into its own scratch folder.
    struct Trashing(PathBuf);

    impl Trashing {
        fn new(tag: &str) -> Trashing {
            let root = std::env::temp_dir()
                .join(format!("rox-services-trash-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);

            for dir in ["data/plugins", "data/renderers", "elsewhere/work", "trash"] {
                std::fs::create_dir_all(root.join(dir)).unwrap();
            }
            std::fs::write(root.join("elsewhere/work/renderer.json"), "{}").unwrap();

            Trashing(root)
        }

        fn roots(&self) -> Vec<PathBuf> {
            vec![self.0.join("data/plugins"), self.0.join("data/renderers")]
        }

        fn renderers(&self) -> PathBuf {
            self.0.join("data/renderers")
        }

        fn trashed(&self) -> Vec<String> {
            std::fs::read_dir(self.0.join("trash"))
                .unwrap()
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        }

        fn trash(&self) -> impl FnOnce(&Path) -> Result<(), String> + '_ {
            move |entry: &Path| {
                let name = entry.file_name().unwrap();
                std::fs::rename(entry, self.0.join("trash").join(name)).map_err(|e| e.to_string())
            }
        }
    }

    impl Drop for Trashing {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn uninstall_trashes_a_folder_or_a_package_in_its_kinds_folder() {
        let scratch = Trashing::new("both");
        let folder = scratch.renderers().join("glow");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("renderer.json"), "{}").unwrap();
        let archive = scratch.0.join("data/plugins/tones.roxp");
        std::fs::write(&archive, "zip").unwrap();

        trash_entry(&folder, &scratch.roots(), scratch.trash()).unwrap();
        trash_entry(&archive, &scratch.roots(), scratch.trash()).unwrap();

        let mut trashed = scratch.trashed();
        trashed.sort();
        assert_eq!(trashed, ["glow", "tones.roxp"]);
        assert!(!folder.exists() && !archive.exists());
    }

    #[cfg(unix)]
    #[test]
    fn uninstall_trashes_a_linked_folder_as_the_link() {
        let scratch = Trashing::new("link");
        let link = scratch.renderers().join("work");
        std::os::unix::fs::symlink(scratch.0.join("elsewhere/work"), &link).unwrap();

        trash_entry(&link, &scratch.roots(), scratch.trash()).unwrap();

        assert_eq!(scratch.trashed(), ["work"]);
        assert!(link.symlink_metadata().is_err());
        assert!(
            scratch.0.join("elsewhere/work/renderer.json").is_file(),
            "what the link pointed at stays"
        );
    }

    #[test]
    fn uninstall_refuses_a_path_that_escapes_the_kinds_folders() {
        let scratch = Trashing::new("escape");
        std::fs::create_dir_all(scratch.renderers().join("glow")).unwrap();

        for path in [
            scratch.0.join("elsewhere/work"),
            scratch.renderers().join("glow/../../../elsewhere/work"),
            scratch.renderers().join(".."),
            scratch.renderers(),
            scratch.renderers().join("glow/inner"),
        ] {
            let mut called = false;
            let err = trash_entry(&path, &scratch.roots(), |_| {
                called = true;
                Ok(())
            })
            .unwrap_err();

            assert!(
                err.contains("isn't in the plugins or renderers folder"),
                "{err}"
            );
            assert!(!called, "{} reached the trash", path.display());
        }
        assert!(scratch.0.join("elsewhere/work/renderer.json").is_file());
    }

    #[cfg(unix)]
    #[test]
    fn uninstall_refuses_a_kinds_folder_reached_through_a_link() {
        let scratch = Trashing::new("linked-parent");
        let into = scratch.renderers().join("into");
        std::os::unix::fs::symlink(scratch.0.join("elsewhere"), &into).unwrap();

        let err = trash_entry(&into.join("work"), &scratch.roots(), scratch.trash()).unwrap_err();

        assert!(
            err.contains("isn't in the plugins or renderers folder"),
            "{err}"
        );
        assert!(scratch.0.join("elsewhere/work/renderer.json").is_file());
    }

    #[test]
    fn a_failed_trash_leaves_the_files_and_says_why() {
        let scratch = Trashing::new("fails");
        let folder = scratch.renderers().join("glow");
        std::fs::create_dir_all(&folder).unwrap();

        let err = trash_entry(&folder, &scratch.roots(), |_| {
            Err("no trash on this volume".to_string())
        })
        .unwrap_err();

        assert_eq!(err, "no trash on this volume");
        assert!(folder.is_dir());
    }
}
