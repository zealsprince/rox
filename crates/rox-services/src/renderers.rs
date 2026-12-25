//! A renderer is never a plugin host, and nothing here writes an approval or
//! a switch: that's [`crate::plugins`].

use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::process::{ChildStdin, ChildStdout};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, Weak};
use std::time::{Duration, Instant};

use gpui::App;

use rox_core::settings::{self, PluginRecord, Settings};
use rox_plugins::host::{BACKOFF, CRASH_WINDOW};
use rox_plugins::manifest::{RendererCap, SignalKind, WantedSignal};
use rox_plugins::process::{self, Extra, Lent, Process};
use rox_plugins::renderer_settings::{self, RendererSetting};
use rox_plugins::sandbox::{self, Support, Tier};
use rox_plugins::{Kind, Loaded, manifest};
use rox_viz::signal::{Signal, Source};

pub mod hello;
#[cfg(target_os = "macos")]
mod macos;

#[cfg(target_os = "macos")]
use macos::interpreter_install;
#[cfg(target_os = "macos")]
pub(crate) use macos::plugin_confinement;

use hello::{At, Blocks, Hello};

pub const API: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostKind {
    Panel,
    Target,
    Backdrop,
}

impl HostKind {
    pub fn key(self) -> &'static str {
        match self {
            HostKind::Panel => "panel",
            HostKind::Target => "target",
            HostKind::Backdrop => "backdrop",
        }
    }
}

pub const WIDTHS: std::ops::RangeInclusive<u32> = 16..=3840;
pub const HEIGHTS: std::ops::RangeInclusive<u32> = 16..=2160;

const GRACE: Duration = Duration::from_millis(200);

#[derive(Clone, Debug, PartialEq)]
pub struct Renderer {
    pub id: String,
    pub name: String,
    pub label: String,
    pub approved: bool,
    pub enabled: bool,
    pub signals: Vec<WantedSignal>,
    pub rests: bool,
    pub resizes: bool,
    pub settings: Vec<RendererSetting>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    Missing,
    Broken(String),
    NotRenderer,
    NotApproved,
    Tier,
    Off,
    Stopped,
    NoProgram(Vec<String>),
    Size,
    Start(String),
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refused::Missing => write!(f, "no renderer has that id"),
            Refused::Broken(why) => write!(f, "the package doesn't load: {why}"),
            Refused::NotRenderer => write!(f, "the package isn't a renderer"),
            Refused::NotApproved => write!(f, "the renderer isn't approved"),
            Refused::Tier => write!(
                f,
                "the renderer was approved for another sandbox than this system gives it now"
            ),
            Refused::Off => write!(f, "the renderer is switched off"),
            Refused::Stopped => write!(f, "stopped after repeated exits"),
            Refused::NoProgram(programs) => {
                write!(
                    f,
                    "it needs programs that aren't found: {}",
                    programs.join(", ")
                )
            }
            Refused::Size => write!(
                f,
                "the size is outside {}..={} by {}..={}",
                WIDTHS.start(),
                WIDTHS.end(),
                HEIGHTS.start(),
                HEIGHTS.end()
            ),
            Refused::Start(why) => write!(f, "could not start: {why}"),
        }
    }
}

pub fn all() -> Vec<Renderer> {
    let records = Settings::load().accounts.plugins;

    listed(
        &crate::plugins::loaded(),
        &records,
        &settings::plugin_approved,
    )
}

fn listed(
    folders: &[Loaded],
    records: &[PluginRecord],
    approved: &dyn Fn(Kind, &str, &str) -> bool,
) -> Vec<Renderer> {
    folders
        .iter()
        .filter_map(|folder| {
            let manifest = folder.manifest.as_ref()?;
            let cap = manifest.capabilities.renderer.as_ref()?;

            Some(Renderer {
                id: folder.id.clone(),
                name: manifest.name.clone(),
                label: cap.label.clone(),
                approved: approved(folder.kind, &folder.id, &folder.hash),
                enabled: records
                    .iter()
                    .any(|r| r.is(folder.kind, &folder.id) && r.enabled),
                signals: cap.signals.clone(),
                rests: cap.rests,
                resizes: cap.resizes,
                settings: cap.settings.clone(),
            })
        })
        .collect()
}

pub fn tier(folder: &Loaded, cap: &RendererCap) -> Tier {
    tier_in(folder, cap, &sandbox::support(), data_folder().as_deref())
}

fn tier_in(
    folder: &Loaded,
    cap: &RendererCap,
    support: &Support,
    data: Option<&std::path::Path>,
) -> Tier {
    Tier::of(cap.unconfined, &cap.access, support, || {
        interpreter_install(folder, data)
    })
}

pub fn plugin_tier(folder: &Loaded) -> Option<Tier> {
    plugin_tier_in(folder, &sandbox::support(), data_folder().as_deref())
}

fn plugin_tier_in(
    folder: &Loaded,
    support: &Support,
    data: Option<&std::path::Path>,
) -> Option<Tier> {
    let (unconfined, access) = sandbox::plugin_asks(&folder.manifest.as_ref()?.capabilities)?;

    Some(Tier::of(unconfined, &access, support, || {
        interpreter_install(folder, data)
    }))
}

/// The tier helpers take this as an argument so the tests never touch the real data folder.
fn data_folder() -> Option<std::path::PathBuf> {
    settings::data_dir().canonicalize().ok()
}

pub fn package_tier(folder: &Loaded) -> Option<Tier> {
    package_tier_in(folder, &sandbox::support(), data_folder().as_deref())
}

/// `data` is rox's data folder: a program's install is never granted when it holds that folder
/// or sits inside it. Only a test passes `None`. The app goes through `package_tier`.
pub fn package_tier_in(
    folder: &Loaded,
    support: &Support,
    data: Option<&std::path::Path>,
) -> Option<Tier> {
    match folder
        .manifest
        .as_ref()
        .and_then(|manifest| manifest.capabilities.renderer.as_ref())
    {
        Some(cap) => Some(tier_in(folder, cap, support, data)),
        None => plugin_tier_in(folder, support, data),
    }
}

/// A sandboxed tier on a system that can't apply it now is an error, never an
/// unconfined start. So is a host list on a system that can't hold the proxy.
#[cfg(target_os = "linux")]
pub(crate) fn plugin_confinement(
    folder: &Loaded,
    tier: Option<&Tier>,
    config: &serde_json::Value,
) -> Result<Option<(sandbox::Profile, u32)>, String> {
    let Some(Tier::Sandboxed {
        network,
        hosts,
        folders,
        picked,
        interpreter,
        gaps,
    }) = tier
    else {
        return Ok(None);
    };

    let Support::Sandbox { abi, gaps: now } = sandbox::support() else {
        return Err("the sandbox can't be applied here".into());
    };
    if !hosts.is_empty() && now.hosts && !gaps.hosts {
        return Err("its host list can't be held here".into());
    }

    let home = settings::plugin_home_dir(&folder.id);
    let data = settings::plugin_data_dir(&folder.id);
    let mut reads = read_folders(folders);
    for key in picked {
        let written = config[key.as_str()].as_str().unwrap_or_default();
        match chosen_folder(written) {
            Ok(path) => reads.push(path),
            Err(why) => log::warn!(
                "plugin:{}: not granting the folder in {key}: {why:?}",
                folder.id
            ),
        }
    }

    let profile =
        sandbox::Profile::plugin(&folder.dir, interpreter, &home, &data, &reads, *network);
    let profile = profile.with_store(store_of(folder, gaps));
    let profile = match hosts.is_empty() || gaps.hosts {
        true => profile,
        false => profile.through_proxy(
            rox_plugins::hosts::parse_all(hosts).map_err(|why| format!("its host list {why}"))?,
        ),
    };

    Ok(Some((profile, abi)))
}

/// No folder the package asks for is given here: rox writes no permission on the user's own
/// folders.
#[cfg(windows)]
pub(crate) fn plugin_confinement(
    folder: &Loaded,
    tier: Option<&Tier>,
    _config: &serde_json::Value,
) -> Result<Option<(sandbox::Profile, u32)>, String> {
    let Some(Tier::Sandboxed {
        network,
        hosts,
        interpreter,
        ..
    }) = tier
    else {
        return Ok(None);
    };

    let Support::Sandbox { .. } = sandbox::support() else {
        return Err("the sandbox can't be applied here".into());
    };

    let name = sandbox::windows::profile_name(rox_plugins::Kind::Plugin, &folder.id);
    let home = settings::plugin_home_dir(&folder.id);
    let data = settings::plugin_data_dir(&folder.id);
    let profile =
        sandbox::Profile::plugin(&name, &folder.dir, interpreter, &home, &data, &[], *network);
    let profile = match hosts.is_empty() {
        true => profile,
        false => profile.through_proxy(
            rox_plugins::hosts::parse_all(hosts).map_err(|why| format!("its host list {why}"))?,
        ),
    };

    Ok(Some((profile, 0)))
}

/// The folders a sandboxed package lists and opens through rox, named as its card names them.
/// The same on every system, so a request outside them is refused everywhere. Nothing here
/// touches the disk: they're resolved at the package's first request, off this thread.
pub fn handover(
    tier: Option<&Tier>,
    config: &serde_json::Value,
) -> Option<rox_plugins::files::Handover> {
    use rox_plugins::files::{Handover, Root};
    use sandbox::Folder;

    let Some(Tier::Sandboxed {
        folders, picked, ..
    }) = tier
    else {
        return None;
    };
    if folders.is_empty() && picked.is_empty() {
        return None;
    }

    let mut roots = Vec::new();
    for folder in folders {
        let named: Vec<std::path::PathBuf> = match folder {
            Folder::Library => Settings::load().library_roots,
            Folder::Music => dirs::audio_dir().into_iter().collect(),
            Folder::Pictures => dirs::picture_dir().into_iter().collect(),
            Folder::Videos => dirs::video_dir().into_iter().collect(),
            Folder::Documents => dirs::document_dir().into_iter().collect(),
            Folder::Downloads => dirs::download_dir().into_iter().collect(),
        };
        roots.extend(named.into_iter().map(|path| Root {
            name: folder.key().to_string(),
            path,
        }));
    }

    for key in picked {
        let written = config[key.as_str()].as_str().unwrap_or_default().trim();
        if !written.is_empty() {
            roots.push(Root {
                name: format!("config:{key}"),
                path: written.into(),
            });
        }
    }

    Some(Handover::new(
        roots,
        dirs::home_dir(),
        Some(settings::data_dir()),
    ))
}

pub fn chosen_folder(written: &str) -> Result<std::path::PathBuf, sandbox::NotGranted> {
    let home = dirs::home_dir().and_then(|home| home.canonicalize().ok());
    let data = settings::data_dir().canonicalize().ok();

    sandbox::chosen_folder(written, home.as_deref(), data.as_deref())
}

/// The Program Folders as a whole are never granted: only the install of each
/// program the manifest names. A program it doesn't declare gets nothing.
#[cfg(any(target_os = "linux", windows))]
fn interpreter_install(folder: &Loaded, data: Option<&std::path::Path>) -> Vec<std::path::PathBuf> {
    let Some(manifest) = folder.manifest.as_ref() else {
        return Vec::new();
    };

    let mut programs = Vec::new();
    if let Ok(command) = manifest::entry_for(manifest, &folder.dir) {
        programs.push(std::path::PathBuf::from(command.get_program()));
    }
    programs.extend(declared_programs(folder));

    let home = dirs::home_dir().and_then(|home| home.canonicalize().ok());
    sandbox::program_installs(&programs, &folder.dir, home.as_deref(), data)
}

#[cfg(any(target_os = "linux", windows))]
fn declared_programs(folder: &Loaded) -> Vec<std::path::PathBuf> {
    let programs = folder
        .manifest
        .iter()
        .flat_map(|manifest| &manifest.programs);

    programs
        .filter_map(|program| manifest::find_program(program, Some(&folder.dir)))
        .collect()
}

/// `gaps` is the approved tier's, so the whole Nix store is open only where the card said it is.
#[cfg(target_os = "linux")]
fn store_of(folder: &Loaded, gaps: &sandbox::Gaps) -> sandbox::Store {
    match gaps.store {
        true => sandbox::Store::Whole,
        false => sandbox::Store::Programs(declared_programs(folder)),
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn interpreter_install(
    _folder: &Loaded,
    _data: Option<&std::path::Path>,
) -> Vec<std::path::PathBuf> {
    Vec::new()
}

fn sandbox_holds(
    record: &PluginRecord,
    folder: &Loaded,
    cap: &RendererCap,
    support: &Support,
    data: Option<&std::path::Path>,
) -> bool {
    holds(record, &tier_in(folder, cap, support, data))
}

pub fn sandbox_approved(folder: &Loaded, record: Option<&PluginRecord>) -> bool {
    let Some(cap) = folder
        .manifest
        .as_ref()
        .and_then(|m| m.capabilities.renderer.as_ref())
    else {
        return record.is_none_or(|record| {
            plugin_holds(
                record,
                plugin_tier_in(folder, &sandbox::support(), data_folder().as_deref()).as_ref(),
            )
        });
    };

    record.is_none_or(|record| {
        sandbox_holds(
            record,
            folder,
            cap,
            &sandbox::support(),
            data_folder().as_deref(),
        )
    })
}

pub(crate) fn plugin_holds(record: &PluginRecord, tier: Option<&Tier>) -> bool {
    match tier {
        Some(tier) => holds(record, tier),
        None => record.sandbox.is_empty(),
    }
}

/// An approval from before it kept a tier holds for any, except one with the whole Nix store open:
/// nobody was told of that.
fn holds(record: &PluginRecord, tier: &Tier) -> bool {
    let whole_store = matches!(tier, Tier::Sandboxed { gaps, .. } if gaps.store);

    match record.sandbox.is_empty() {
        true => !whole_store,
        false => tier.covered_by(&record.sandbox),
    }
}

/// Every start passes through it, and so does every running session when the
/// plugins apply.
fn check<'a>(
    id: &str,
    folders: &'a [Loaded],
    records: &[PluginRecord],
    approved: &dyn Fn(Kind, &str, &str) -> bool,
    support: &Support,
    data: Option<&std::path::Path>,
) -> Result<&'a Loaded, Refused> {
    let folder = folders
        .iter()
        .find(|folder| folder.is(Kind::Renderer, id))
        .ok_or(Refused::Missing)?;

    let Some(manifest) = folder.manifest.as_ref().filter(|_| folder.runs()) else {
        let why = folder
            .error
            .as_ref()
            .map(ToString::to_string)
            .unwrap_or_default();
        return Err(Refused::Broken(why));
    };
    let Some(cap) = manifest.capabilities.renderer.as_ref() else {
        return Err(Refused::NotRenderer);
    };

    if !approved(Kind::Renderer, &folder.id, &folder.hash) {
        return Err(Refused::NotApproved);
    }
    let Some(record) = records
        .iter()
        .find(|r| r.is(Kind::Renderer, id) && r.enabled)
    else {
        return Err(Refused::Off);
    };

    if !sandbox_holds(record, folder, cap, support, data) {
        return Err(Refused::Tier);
    }

    Ok(folder)
}

pub fn refusal(id: &str) -> Option<Refused> {
    let folders = crate::plugins::loaded();
    let records = Settings::load().accounts.plugins;
    let gate = check(
        id,
        &folders,
        &records,
        &settings::plugin_approved,
        &sandbox::support(),
        data_folder().as_deref(),
    );

    match gate {
        Err(refused) => Some(refused),
        Ok(folder) => match missing_programs(folder) {
            missing if !missing.is_empty() => Some(Refused::NoProgram(missing)),
            _ if due(id).is_none() => Some(Refused::Stopped),
            _ => None,
        },
    }
}

pub fn missing_programs(folder: &Loaded) -> Vec<String> {
    let Some(manifest) = folder.manifest.as_ref() else {
        return Vec::new();
    };

    manifest
        .programs
        .iter()
        .filter(|program| !manifest::program_found(program, &folder.dir))
        .cloned()
        .collect()
}

pub fn last_words(id: &str) -> Vec<String> {
    WORDS
        .lock()
        .ok()
        .and_then(|words| words.get(id).cloned())
        .unwrap_or_default()
}

pub fn note_words(id: &str, said: Vec<String>) {
    if said.is_empty() {
        return;
    }

    if let Ok(mut words) = WORDS.lock() {
        words.insert(id.to_string(), said);
    }
}

pub fn exits(id: &str) -> usize {
    let mut exits = EXITS.lock().unwrap_or_else(|e| e.into_inner());
    let times = exits.entry(id.to_string()).or_default();
    let now = Instant::now();
    times.retain(|at| now.duration_since(*at) < CRASH_WINDOW);

    times.len()
}

pub fn never_approved(id: &str) -> bool {
    never_approved_in(id, &Settings::load().accounts.plugins)
}

fn never_approved_in(id: &str, records: &[PluginRecord]) -> bool {
    records
        .iter()
        .find(|record| record.is(Kind::Renderer, id))
        .is_none_or(|record| record.hash.is_empty() && record.approved_manifest.is_null())
}

pub fn forgive(id: &str) {
    forget_exits(&|kept| kept != id);
}

pub fn asks(id: &str) -> Option<RendererCap> {
    let folders = crate::plugins::loaded();
    let records = Settings::load().accounts.plugins;
    let folder = check(
        id,
        &folders,
        &records,
        &settings::plugin_approved,
        &sandbox::support(),
        data_folder().as_deref(),
    )
    .ok()?;

    folder.manifest.as_ref()?.capabilities.renderer.clone()
}

pub struct Session {
    id: String,
    asks: RendererCap,
    sizes: Sizes,
    settings: serde_json::Map<String, serde_json::Value>,
    pub stdin: Option<ChildStdin>,
    pub stdout: Option<ChildStdout>,
    run: Arc<Run>,
    files: Option<Arc<rox_plugins::files::Handover>>,
}

struct Run {
    id: String,
    process: Mutex<Process>,
    stopped: AtomicBool,
}

impl Run {
    fn halt(&self) {
        self.stopped.store(true, Ordering::Release);

        if let Ok(mut process) = self.process.lock() {
            process.kill();
        }
    }
}

static LIVE: Mutex<Vec<Weak<Run>>> = Mutex::new(Vec::new());

static EXITS: LazyLock<Mutex<HashMap<String, VecDeque<Instant>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

static WORDS: LazyLock<Mutex<HashMap<String, Vec<String>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sizes {
    pub draw: [u32; 2],
    pub frames: [u32; 2],
}

impl Sizes {
    pub fn fixed(width: u32, height: u32) -> Sizes {
        Sizes {
            draw: [width, height],
            frames: [width, height],
        }
    }

    fn fits(&self) -> bool {
        let inside = |[w, h]: [u32; 2]| WIDTHS.contains(&w) && HEIGHTS.contains(&h);
        inside(self.draw)
            && inside(self.frames)
            && self.draw[0] <= self.frames[0]
            && self.draw[1] <= self.frames[1]
    }
}

/// `cover`, `spectrum` and `texture` are lent only when the approved manifest
/// asks for them. Never on the UI thread: it may probe an interpreter.
#[allow(clippy::too_many_arguments)]
pub fn start(
    id: &str,
    handle: Lent<'_>,
    cover: Option<Lent<'_>>,
    spectrum: Option<Lent<'_>>,
    texture: Option<&gpui::ExternalTexture>,
    sizes: Sizes,
    stored: &serde_json::Value,
    host: HostKind,
    max_fps: Option<u32>,
) -> Result<Session, Refused> {
    if !sizes.fits() {
        return Err(Refused::Size);
    }

    let folders = crate::plugins::loaded();
    let records = Settings::load().accounts.plugins;
    let support = sandbox::support();
    let data = data_folder();
    let folder = check(
        id,
        &folders,
        &records,
        &settings::plugin_approved,
        &support,
        data.as_deref(),
    )?;

    let missing = missing_programs(folder);
    if !missing.is_empty() {
        return Err(Refused::NoProgram(missing));
    }

    if due(id).is_none() {
        return Err(Refused::Stopped);
    }

    // The grants are the manifest's the gate just passed, so a session never
    // gets what the approved files don't ask for.
    let mut asks = folder
        .manifest
        .as_ref()
        .and_then(|manifest| manifest.capabilities.renderer.clone())
        .unwrap_or_default();
    let cover = cover.filter(|_| asks.cover);
    asks.cover = cover.is_some();
    let spectrum = spectrum.filter(|_| asks.spectrum);
    asks.spectrum = spectrum.is_some();
    let texture = texture.filter(|_| asks.gpu);
    asks.gpu = texture.is_some();

    let sizes = match asks.resizes {
        true => sizes,
        false => Sizes::fixed(sizes.frames[0], sizes.frames[1]),
    };

    let (settings, dropped) = renderer_settings::values(&asks.settings, stored);
    if !dropped.is_empty() {
        log::info!(
            "renderer {id}: set aside settings its manifest doesn't take: {}",
            dropped.join(", ")
        );
    }

    let tier = tier_in(folder, &asks, &support, data.as_deref());
    let hello = Hello {
        sizes,
        resizes: asks.resizes,
        settings: (!asks.settings.is_empty()).then_some(&settings),
        host,
        locale: rox_i18n::locale(),
        max_fps,
    };
    let cache = settings::renderer_cache_dir(&folder.id);
    let started = launch(
        folder, &tier, &cache, handle, cover, spectrum, texture, &hello,
    );
    if started.is_err() {
        note_exit(id);
    }

    let (process, stdin, stdout) = started.map_err(Refused::Start)?;

    let run = Arc::new(Run {
        id: id.to_string(),
        process: Mutex::new(process),
        stopped: AtomicBool::new(false),
    });
    if let Ok(mut live) = LIVE.lock() {
        live.retain(|run| run.strong_count() > 0);
        live.push(Arc::downgrade(&run));
    }

    let lent = match asks.gpu {
        true => ", lent a texture",
        false => "",
    };
    let [width, height] = sizes.draw;
    let room = match asks.resizes {
        true => format!(", resizes up to {}x{}", sizes.frames[0], sizes.frames[1]),
        false => String::new(),
    };
    log::info!(
        "renderer {id}: started at {width}x{height}{room}{lent}, {}",
        tier.key()
    );

    Ok(Session {
        id: id.to_string(),
        asks,
        sizes,
        settings,
        stdin: Some(stdin),
        stdout: Some(stdout),
        run,
        files: handover(Some(&tier), &serde_json::Value::Null).map(Arc::new),
    })
}

type Launched = (Process, ChildStdin, ChildStdout);

#[allow(clippy::too_many_arguments)]
fn launch(
    folder: &Loaded,
    tier: &Tier,
    cache: &std::path::Path,
    handle: Lent,
    cover: Option<Lent>,
    spectrum: Option<Lent>,
    texture: Option<&gpui::ExternalTexture>,
    said: &Hello,
) -> Result<Launched, String> {
    let Some(manifest) = folder.manifest.as_ref() else {
        return Err("no manifest".into());
    };

    let mut command = manifest::entry_for(manifest, &folder.dir)?;

    std::fs::create_dir_all(cache).map_err(|e| format!("cache folder: {e}"))?;

    let [frames_w, frames_h] = said.sizes.frames;
    command
        .env("ROX_CACHE_DIR", cache)
        .env("ROX_RENDER_API", API.to_string())
        .env("ROX_FRAMES_WIDTH", frames_w.to_string())
        .env("ROX_FRAMES_HEIGHT", frames_h.to_string());

    // A native renderer opens libvulkan.so.1 by name, and NixOS has it on no default path. The
    // packaged rox finds its own through a runpath a renderer doesn't share, so the one folder
    // rox opened it from is handed on. The sandbox's rules are unchanged by it.
    #[cfg(target_os = "linux")]
    if let manifest::Entry::Native(_) = &manifest.entry
        && let Some(path) = rox_plugins::env::renderer_library_path()
    {
        command.env("LD_LIBRARY_PATH", path);
    }

    // The frames first, always: they're the fallback a renderer that can't
    // import the texture draws into.
    let texture_fd = texture.and_then(lent_texture);
    let fds = places(cover.is_some(), texture_fd.is_some(), spectrum.is_some());
    let lent = in_order(handle, cover, texture_fd, spectrum);

    #[cfg(unix)]
    {
        command.env("ROX_FRAMES_FD", fds.frames.to_string());
        if let Some(fd) = fds.cover {
            command.env("ROX_COVER_FD", fd.to_string());
        }
        if let Some(fd) = fds.texture {
            command.env("ROX_TEXTURE_FD", fd.to_string());
        }
        if let Some(fd) = fds.spectrum {
            command.env("ROX_SPECTRUM_FD", fd.to_string());
        }
    }

    let (mut process, pipes) = spawn(folder, tier, cache, command, Extra::Handles(lent))?;
    let mut stdin = pipes.stdin;

    let hello = hello::hello(
        said,
        &Blocks {
            frames: placed(&process, fds.frames),
            cover: fds.cover.map(|place| placed(&process, place)),
            texture: texture
                .zip(fds.texture)
                .map(|(texture, place)| described(texture, placed(&process, place))),
            spectrum: fds.spectrum.map(|place| placed(&process, place)),
        },
    );
    let line = format!("{hello}\n");
    if let Err(e) = stdin.write_all(line.as_bytes()).and_then(|_| stdin.flush()) {
        process.kill();
        return Err(format!("hello: {e}"));
    }

    Ok((process, stdin, pipes.stdout))
}

/// A sandboxed tier is never started any other way.
#[cfg(target_os = "linux")]
fn spawn(
    folder: &Loaded,
    tier: &Tier,
    cache: &std::path::Path,
    command: std::process::Command,
    extra: Extra,
) -> Result<(Process, process::Pipes), String> {
    let Tier::Sandboxed {
        network,
        folders,
        interpreter,
        gaps,
        ..
    } = tier
    else {
        return process::spawn_with("renderer", &folder.id, command, &folder.dir, extra);
    };

    let Support::Sandbox { abi, .. } = sandbox::support() else {
        return Err("the sandbox can't be applied here".into());
    };

    // The interpreter's install is the one the approval named, so a program
    // that resolved elsewhere since fails to start rather than gaining a grant.
    let reads = read_folders(folders);
    let profile = sandbox::Profile::renderer(&folder.dir, interpreter, cache, &reads, *network)
        .with_store(store_of(folder, gaps));

    process::spawn_confined(
        "renderer",
        &folder.id,
        command,
        &folder.dir,
        extra,
        &profile,
        abi,
    )
}

#[cfg(windows)]
fn spawn(
    folder: &Loaded,
    tier: &Tier,
    cache: &std::path::Path,
    command: std::process::Command,
    extra: Extra,
) -> Result<(Process, process::Pipes), String> {
    let Tier::Sandboxed {
        network,
        interpreter,
        ..
    } = tier
    else {
        return process::spawn_with("renderer", &folder.id, command, &folder.dir, extra);
    };

    let Support::Sandbox { .. } = sandbox::support() else {
        return Err("the sandbox can't be applied here".into());
    };

    let name = sandbox::windows::profile_name(rox_plugins::Kind::Renderer, &folder.id);
    let profile = sandbox::Profile::renderer(&name, &folder.dir, interpreter, cache, &[], *network);

    process::spawn_confined(
        "renderer",
        &folder.id,
        command,
        &folder.dir,
        extra,
        &profile,
        None,
    )
}

/// A sandboxed tier is never started any other way.
#[cfg(target_os = "macos")]
fn spawn(
    folder: &Loaded,
    tier: &Tier,
    cache: &std::path::Path,
    command: std::process::Command,
    extra: Extra,
) -> Result<(Process, process::Pipes), String> {
    match tier.sandboxed() {
        true => macos::spawn_confined(folder, tier, cache, command, extra),
        false => process::spawn_with("renderer", &folder.id, command, &folder.dir, extra),
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
fn spawn(
    folder: &Loaded,
    tier: &Tier,
    _cache: &std::path::Path,
    command: std::process::Command,
    extra: Extra,
) -> Result<(Process, process::Pipes), String> {
    if tier.sandboxed() {
        return Err("the sandbox can't be applied here".into());
    }

    process::spawn_with("renderer", &folder.id, command, &folder.dir, extra)
}

/// Landlock adds rules and never takes one back, so a folder removed from the
/// library stays readable until the next start.
#[cfg(target_os = "linux")]
fn read_folders(folders: &[sandbox::Folder]) -> Vec<std::path::PathBuf> {
    use sandbox::Folder;

    let home = dirs::home_dir().and_then(|home| home.canonicalize().ok());
    let data = settings::data_dir().canonicalize().ok();

    let mut reads = Vec::new();
    for folder in folders {
        let named: Vec<std::path::PathBuf> = match folder {
            Folder::Library => Settings::load().library_roots,
            Folder::Music => dirs::audio_dir().into_iter().collect(),
            Folder::Pictures => dirs::picture_dir().into_iter().collect(),
            Folder::Videos => dirs::video_dir().into_iter().collect(),
            Folder::Documents => dirs::document_dir().into_iter().collect(),
            Folder::Downloads => dirs::download_dir().into_iter().collect(),
        };

        for path in named {
            match sandbox::grantable(&path, home.as_deref(), data.as_deref()) {
                Some(path) => reads.push(path),
                None => log::warn!(
                    "sandbox: not granting {} for {}: it holds the home or rox's data folder",
                    path.display(),
                    folder.key()
                ),
            }
        }
    }

    reads
}

/// The order is fixed: the frames, then the cover, texture and spectrum when
/// lent. Each is named in the environment and in `hello`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Places {
    #[cfg_attr(windows, allow(dead_code))]
    frames: u32,
    cover: Option<u32>,
    texture: Option<u32>,
    spectrum: Option<u32>,
}

const FIRST_FD: u32 = 3;

/// The handles in the order `places` numbers them. On Windows a handle's
/// place less `FIRST_FD` is its index among the process's lent handles.
fn in_order<T>(frames: T, cover: Option<T>, texture: Option<T>, spectrum: Option<T>) -> Vec<T> {
    let mut lent = vec![frames];
    lent.extend(cover);
    lent.extend(texture);
    lent.extend(spectrum);
    lent
}

fn places(cover: bool, texture: bool, spectrum: bool) -> Places {
    let cover = cover.then_some(FIRST_FD + 1);
    let texture = texture.then_some(FIRST_FD + 1 + u32::from(cover.is_some()));
    let spectrum = spectrum
        .then_some(FIRST_FD + 1 + u32::from(cover.is_some()) + u32::from(texture.is_some()));

    Places {
        frames: FIRST_FD,
        cover,
        texture,
        spectrum,
    }
}

/// `rox_frames::cover::SIZE`, which this crate doesn't link. A test in the
/// render target pins the two equal.
pub const COVER_SIDE: u32 = 256;

/// The constants of `rox_frames::spectrum`, which this crate doesn't link. A
/// test in the render target pins them equal.
pub const SPECTRUM_BYTES: u32 = 4096;
pub const SPECTRUM_LOG_BINS: u32 = 128;
pub const SPECTRUM_LINEAR_BINS: u32 = 512;
pub const SPECTRUM_RATE: f32 = 62.5;

#[cfg(unix)]
fn lent_texture(texture: &gpui::ExternalTexture) -> Option<Lent<'_>> {
    use std::os::fd::AsFd;

    Some(texture.fd.as_fd())
}

/// The renderer gets the rights the handle was made with, nothing past them.
#[cfg(windows)]
fn lent_texture(texture: &gpui::ExternalTexture) -> Option<Lent<'_>> {
    use std::os::windows::io::AsHandle;

    Some(Lent {
        handle: texture.handle.as_handle(),
        access: texture.access,
    })
}

#[cfg(unix)]
fn placed(_process: &Process, place: u32) -> At {
    At::Fd(place)
}

#[cfg(windows)]
fn placed(process: &Process, place: u32) -> At {
    let at = (place - FIRST_FD) as usize;

    At::Handle(process.handles().get(at).copied().unwrap_or(0))
}

#[cfg(unix)]
fn described(texture: &gpui::ExternalTexture, at: At) -> hello::Texture {
    hello::Texture::Vulkan {
        fd: match at {
            At::Fd(fd) => fd,
            At::Handle(_) => 0,
        },
        width: texture.width,
        height: texture.height,
        allocation_size: texture.allocation_size,
        memory_type: texture.memory_type,
        format: texture.format,
        view_formats: texture.view_formats.clone(),
        flags: texture.flags,
        usage: texture.usage,
        tiling: texture.tiling,
        layout: texture.layout,
        device_uuid: texture.device_uuid,
        driver_uuid: texture.driver_uuid,
    }
}

#[cfg(windows)]
fn described(texture: &gpui::ExternalTexture, at: At) -> hello::Texture {
    hello::Texture::Direct3d11 {
        handle: match at {
            At::Handle(handle) => handle,
            At::Fd(_) => 0,
        },
        width: texture.width,
        height: texture.height,
        format: texture.format,
        view_formats: texture.view_formats.clone(),
        bind_flags: texture.bind_flags,
        misc_flags: texture.misc_flags,
        adapter_luid: texture.adapter_luid,
    }
}

impl Session {
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn asks(&self) -> &RendererCap {
        &self.asks
    }

    pub fn sizes(&self) -> Sizes {
        self.sizes
    }

    pub fn settings(&self) -> &serde_json::Map<String, serde_json::Value> {
        &self.settings
    }

    pub fn pid(&self) -> Option<u32> {
        self.run.process.lock().ok().map(|process| process.pid())
    }

    /// The folders it lists and opens through rox, when its card names any.
    pub fn files(&self) -> Option<Arc<rox_plugins::files::Handover>> {
        self.files.clone()
    }

    pub fn exited(&self) -> bool {
        self.run
            .process
            .lock()
            .is_ok_and(|mut process| process.exited().is_some())
    }

    pub fn last_words(&self) -> Vec<String> {
        self.run
            .process
            .lock()
            .map(|process| process.last_words(GRACE))
            .unwrap_or_default()
    }

    pub fn stopped(&self) -> bool {
        self.run.stopped.load(Ordering::Acquire)
    }

    pub fn stop(&mut self) {
        let asked = self.stdin.take().is_some();

        if asked
            && !self.stopped()
            && let Ok(mut process) = self.run.process.lock()
        {
            process.wait_for(GRACE);
        }

        self.run.halt();
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn due(id: &str) -> Option<Duration> {
    let mut exits = EXITS.lock().unwrap_or_else(|e| e.into_inner());
    let times = exits.entry(id.to_string()).or_default();

    wait_after(times, Instant::now())
}

pub fn note_exit(id: &str) {
    let mut exits = EXITS.lock().unwrap_or_else(|e| e.into_inner());
    let times = exits.entry(id.to_string()).or_default();
    let now = Instant::now();

    times.push_back(now);
    times.retain(|at| now.duration_since(*at) < CRASH_WINDOW);

    if times.len() > BACKOFF.len() {
        log::warn!(
            "renderer {id}: {} exits in ten minutes, stopping it",
            times.len()
        );
    }
}

fn forget_exits(passes: &dyn Fn(&str) -> bool) {
    if let Ok(mut exits) = EXITS.lock() {
        exits.retain(|id, _| passes(id));
    }
    if let Ok(mut words) = WORDS.lock() {
        words.retain(|id, _| passes(id));
    }
}

fn wait_after(times: &mut VecDeque<Instant>, now: Instant) -> Option<Duration> {
    times.retain(|at| now.duration_since(*at) < CRASH_WINDOW);

    match times.len() {
        0 => Some(Duration::ZERO),
        n if n > BACKOFF.len() => None,
        n => Some(BACKOFF[n - 1]),
    }
}

pub(crate) fn enforce(cx: &mut App) {
    let folders = crate::plugins::loaded();
    let records = Settings::load().accounts.plugins;
    let support = sandbox::support();
    let data = data_folder();
    let passes = |id: &str| {
        check(
            id,
            &folders,
            &records,
            &settings::plugin_approved,
            &support,
            data.as_deref(),
        )
        .is_ok()
    };

    forget_exits(&passes);

    let ending: Vec<Arc<Run>> = match LIVE.lock() {
        Ok(mut live) => {
            live.retain(|run| run.strong_count() > 0);
            live.iter()
                .filter_map(Weak::upgrade)
                .filter(|run| !passes(&run.id))
                .collect()
        }
        Err(_) => Vec::new(),
    };

    if ending.is_empty() {
        return;
    }

    cx.background_executor()
        .spawn(async move {
            for run in ending {
                log::info!("renderer {}: stopped, no longer switched on", run.id);
                run.halt();
            }
        })
        .detach();
}

/// Kills each of the renderer's sessions before it returns, where `enforce` sends them off.
pub(crate) fn halt_now(id: &str) {
    let running: Vec<Arc<Run>> = LIVE
        .lock()
        .map(|live| {
            live.iter()
                .filter_map(Weak::upgrade)
                .filter(|run| run.id == id)
                .collect()
        })
        .unwrap_or_default();

    for run in running {
        run.halt();
    }
}

pub fn stop_all() {
    let running: Vec<Arc<Run>> = LIVE
        .lock()
        .map(|live| live.iter().filter_map(Weak::upgrade).collect())
        .unwrap_or_default();

    for run in running {
        run.halt();
    }
}

// ── The signals a renderer asks for ──

fn wanted_source(wanted: &WantedSignal) -> Option<Source> {
    let band = || Some((wanted.low?, wanted.high?));

    match wanted.kind()? {
        SignalKind::Band => band().map(|(lo, hi)| Source::Band { lo, hi }),
        SignalKind::Onset => band().map(|(lo, hi)| Source::Onset { lo, hi }),
        SignalKind::Beat => band().map(|(lo, hi)| Source::Beat { lo, hi }),
        SignalKind::Trigger => band().map(|(lo, hi)| Source::Trigger { lo, hi }),
        SignalKind::Level => Some(Source::Level),
        SignalKind::Track => Some(Source::Track),
        SignalKind::Aggregate => None,
    }
}

fn heard(source: &Source) -> (std::mem::Discriminant<Source>, Option<(u32, u32)>) {
    let band = source
        .band()
        .map(|(lo, hi)| (lo.round() as u32, hi.round() as u32));

    (std::mem::discriminant(source), band)
}

fn answered(wanted: &[WantedSignal], pool: &[Signal]) -> Vec<Option<u64>> {
    let mut found: Vec<Option<u64>> = wanted
        .iter()
        .map(|want| {
            let source = wanted_source(want)?;
            pool.iter()
                .find(|signal| heard(&signal.source) == heard(&source))
                .map(|signal| signal.id)
        })
        .collect();

    for (at, want) in wanted.iter().enumerate() {
        if want.kind() != Some(SignalKind::Aggregate) {
            continue;
        }

        let input = want.of.and_then(|of| found.get(of).copied().flatten());
        found[at] = input.and_then(|input| {
            pool.iter()
                .find(|signal| matches!(signal.source, Source::Aggregate { of, .. } if of == input))
                .map(|signal| signal.id)
        });
    }

    found
}

fn addable(wanted: &[WantedSignal], at: usize) -> bool {
    let Some(want) = wanted.get(at) else {
        return false;
    };

    match want.kind() {
        Some(SignalKind::Aggregate) => want
            .of
            .filter(|&of| of != at)
            .and_then(|of| wanted.get(of))
            .is_some_and(|input| wanted_source(input).is_some()),
        Some(_) => wanted_source(want).is_some(),
        None => false,
    }
}

pub fn missing_signals(wanted: &[WantedSignal], pool: &[Signal]) -> Vec<usize> {
    answered(wanted, pool)
        .into_iter()
        .enumerate()
        .filter(|&(at, found)| found.is_none() && addable(wanted, at))
        .map(|(at, _)| at)
        .collect()
}

pub fn signals_to_add(wanted: &[WantedSignal], pool: &[Signal]) -> Vec<Signal> {
    let found = answered(wanted, pool);
    let missing = missing_signals(wanted, pool);
    let base = pool.iter().map(|signal| signal.id).max().unwrap_or(0) + 1;
    let local = |at: usize| base + at as u64;

    missing
        .iter()
        .filter_map(|&at| {
            let want = &wanted[at];
            let source = match want.kind()? {
                SignalKind::Aggregate => {
                    let of = want.of?;
                    Source::Aggregate {
                        of: found[of].unwrap_or(local(of)),
                        rate: want.rate.unwrap_or(1.0),
                    }
                }
                _ => wanted_source(want)?,
            };

            let defaults = Signal::default();

            let threshold = match (want.threshold, source) {
                (Some(n), _) => f32::from(n) / 100.,
                (None, Source::Trigger { .. }) => TRIGGER_SEED,
                (None, _) => defaults.threshold,
            };

            Some(Signal {
                id: local(at),
                name: want.given_name().unwrap_or_default().to_string(),
                source,
                smooth: want
                    .response
                    .map_or(defaults.smooth, |n| f32::from(n) / 100.),
                threshold,
                ..defaults
            })
        })
        .collect()
}

const TRIGGER_SEED: f32 = 0.5;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn stand_in(name: &str) -> u64 {
        let source = include_str!("../../../examples/renderers/standin.py");
        source
            .lines()
            .find_map(|line| line.strip_prefix(&format!("{name} = ")))
            .and_then(|value| value.split_whitespace().next())
            .and_then(|value| value.parse().ok())
            .unwrap_or_else(|| panic!("standin.py has no {name}"))
    }

    #[test]
    fn the_stand_in_starts_a_renderer_as_rox_does() {
        assert_eq!(stand_in("API"), u64::from(API));
        assert_eq!(stand_in("FIRST_FD"), u64::from(FIRST_FD));
        assert_eq!(stand_in("GRACE_MS"), GRACE.as_millis() as u64);

        let source = include_str!("../../../examples/renderers/standin.py");
        let hosts: Vec<String> = source
            .lines()
            .find_map(|line| line.strip_prefix("HOSTS = "))
            .and_then(|value| value.split("  #").next())
            .and_then(|list| serde_json::from_str(list).ok())
            .expect("standin.py has no HOSTS");
        let words = [HostKind::Panel, HostKind::Target, HostKind::Backdrop].map(HostKind::key);
        assert_eq!(hosts, words);
    }

    use rox_plugins::Origin;

    fn package(id: &str, capabilities: serde_json::Value) -> Loaded {
        let document = json!({
            "id": id,
            "name": id.to_uppercase(),
            "version": "1",
            "api": 1,
            "entry": { "script": { "path": "draw.sh", "interpreter": "sh" } },
            "capabilities": capabilities,
        });
        let manifest = manifest::parse(&document.to_string()).unwrap();

        Loaded {
            id: id.into(),
            dir: std::path::PathBuf::from(id),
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

    fn renderer(id: &str) -> Loaded {
        package(id, json!({ "renderer": { "label": "Bars" } }))
    }

    #[test]
    fn a_declared_program_that_isnt_found_is_named_and_one_that_is_isnt() {
        let mut folder = renderer("needs-tools");
        let everywhere = if cfg!(windows) { "cmd" } else { "sh" };
        if let Some(manifest) = folder.manifest.as_mut() {
            manifest.programs = vec![everywhere.into(), "rox-no-such-program-k1".into()];
        }

        assert_eq!(missing_programs(&folder), ["rox-no-such-program-k1"]);
        assert!(missing_programs(&renderer("plain")).is_empty());
        assert!(
            Refused::NoProgram(missing_programs(&folder))
                .to_string()
                .contains("rox-no-such-program-k1")
        );
    }

    #[test]
    fn what_a_renderer_said_on_its_way_out_is_kept_until_it_starts_fresh() {
        note_words("words-k1", vec!["sh: 1: tool: not found".into()]);
        assert_eq!(last_words("words-k1"), ["sh: 1: tool: not found"]);

        note_words("words-k1", Vec::new());
        assert_eq!(last_words("words-k1"), ["sh: 1: tool: not found"]);

        forgive("words-k1");
        assert!(last_words("words-k1").is_empty());
    }

    #[test]
    fn a_renderer_never_switched_on_is_told_from_a_changed_one() {
        let changed = PluginRecord {
            hash: "old".into(),
            ..record("bars", false)
        };
        let bare = PluginRecord {
            hash: String::new(),
            approved_manifest: serde_json::Value::Null,
            ..record("bars", false)
        };

        assert!(never_approved_in("bars", &[]));
        assert!(never_approved_in("bars", &[bare]));
        assert!(!never_approved_in("bars", std::slice::from_ref(&changed)));
        assert!(never_approved_in("plasma", &[changed]));
    }

    fn record(id: &str, enabled: bool) -> PluginRecord {
        PluginRecord {
            id: id.into(),
            kind: Kind::Renderer,
            enabled,
            hash: format!("{id}-hash"),
            ..Default::default()
        }
    }

    fn all_approved(_: Kind, _: &str, _: &str) -> bool {
        true
    }

    fn none_approved(_: Kind, _: &str, _: &str) -> bool {
        false
    }

    use rox_plugins::sandbox::{Gaps, Unavailable};

    fn full() -> Support {
        Support::Sandbox {
            abi: 7,
            gaps: Gaps::default(),
        }
    }

    #[test]
    fn a_plugins_tier_follows_its_asks_and_its_approval_holds_it() {
        let plugin = |extra: serde_json::Value| {
            let mut caps = json!({ "source": { "label": "Tones" } });
            for (key, value) in extra.as_object().unwrap() {
                caps[key] = value.clone();
            }
            package("tones", caps)
        };
        let key = |extra| plugin_tier_in(&plugin(extra), &full(), None).map(|tier| tier.key());

        assert_eq!(
            key(json!({})).as_deref(),
            Some("sandboxed"),
            "a plugin that asks for neither"
        );
        assert_eq!(key(json!({ "sandbox": {} })).as_deref(), Some("sandboxed"));
        assert_eq!(
            key(json!({ "sandbox": { "network": true } })).as_deref(),
            Some("sandboxed network")
        );
        assert_eq!(
            key(json!({ "sandbox": { "network": true, "read": ["music"] } })).as_deref(),
            Some("sandboxed network read:music")
        );
        assert_eq!(
            key(json!({ "unconfined": true })).as_deref(),
            Some("unconfined")
        );

        let lost = Support::Unavailable(Unavailable::NoLandlock);
        let without = plugin_tier_in(&plugin(json!({ "sandbox": {} })), &lost, None);
        assert_eq!(without, Some(Tier::Permissions(Unavailable::NoLandlock)));

        assert_eq!(plugin_tier_in(&renderer("bars"), &full(), None), None);

        let approved_as = |sandbox: &str| PluginRecord {
            id: "tones".into(),
            sandbox: sandbox.into(),
            ..Default::default()
        };
        let closed = plugin_tier_in(&plugin(json!({ "sandbox": {} })), &full(), None);
        let open = plugin_tier_in(
            &plugin(json!({ "sandbox": { "network": true } })),
            &full(),
            None,
        );

        assert!(
            plugin_holds(&approved_as(""), None),
            "a plugin as it always was"
        );
        assert!(
            plugin_holds(&approved_as(""), closed.as_ref()),
            "approved before it asked"
        );
        assert!(plugin_holds(&approved_as("sandboxed"), closed.as_ref()));
        assert!(
            !plugin_holds(&approved_as("sandboxed"), open.as_ref()),
            "asks for more"
        );
        assert!(
            !plugin_holds(&approved_as("sandboxed"), without.as_ref()),
            "the sandbox went"
        );
        assert!(!plugin_holds(&approved_as("sandboxed"), None));
    }

    #[test]
    fn an_approval_holds_for_the_tier_it_was_given() {
        let folders = [renderer("bars")];
        let approved_as = |sandbox: &str| PluginRecord {
            sandbox: sandbox.into(),
            ..record("bars", true)
        };
        let gate = |record: PluginRecord, support: &Support| {
            check("bars", &folders, &[record], &all_approved, support, None).map(|_| ())
        };
        let lost = Support::Unavailable(Unavailable::NoLandlock);
        let failed = Support::Unavailable(Unavailable::Failed("EPERM".into()));
        let older = Support::Sandbox {
            abi: 3,
            gaps: Gaps::of_abi(3),
        };

        assert_eq!(gate(approved_as("sandboxed"), &full()), Ok(()));

        assert_eq!(gate(approved_as("sandboxed"), &lost), Err(Refused::Tier));
        assert_eq!(gate(approved_as("sandboxed"), &failed), Err(Refused::Tier));

        assert_eq!(gate(approved_as("sandboxed"), &older), Err(Refused::Tier));
        assert_eq!(
            gate(approved_as("permissions"), &full()),
            Err(Refused::Tier)
        );
        assert_eq!(gate(approved_as("permissions"), &lost), Ok(()));

        for support in [full(), lost, older] {
            assert_eq!(gate(approved_as(""), &support), Ok(()));
        }
    }

    #[test]
    fn the_whole_nix_store_is_open_only_to_an_approval_that_says_so() {
        let folders = [renderer("bars")];
        let approved_as = |sandbox: &str| PluginRecord {
            sandbox: sandbox.into(),
            ..record("bars", true)
        };
        let gate = |sandbox: &str, support: &Support| {
            let record = approved_as(sandbox);
            check("bars", &folders, &[record], &all_approved, support, None).map(|_| ())
        };
        let unasked = Support::Sandbox {
            abi: 7,
            gaps: Gaps {
                store: true,
                ..Gaps::default()
            },
        };

        assert_eq!(gate("sandboxed", &unasked), Err(Refused::Tier));
        assert_eq!(gate("", &unasked), Err(Refused::Tier), "before any tier");
        assert_eq!(gate("sandboxed gap:store", &unasked), Ok(()));

        assert_eq!(
            gate("sandboxed gap:store", &full()),
            Ok(()),
            "Nix answers again, and the sandbox is only tighter"
        );
        assert_eq!(
            gate("sandboxed network gap:store", &full()),
            Err(Refused::Tier)
        );
    }

    /// What Windows gives: the registry and FAT drives are always gaps.
    #[test]
    fn a_windows_approval_given_without_the_sandbox_asks_again() {
        let folders = [renderer("bars")];
        let windows = Support::Sandbox {
            abi: 0,
            gaps: Gaps {
                registry: true,
                drives: true,
                ..Gaps::default()
            },
        };
        let tier = tier_in(&folders[0], &RendererCap::default(), &windows, None);
        assert_eq!(tier.key(), "sandboxed gap:registry gap:drives");

        let approved_as = |sandbox: &str| PluginRecord {
            sandbox: sandbox.into(),
            ..record("bars", true)
        };
        let gate = |record: PluginRecord| {
            check("bars", &folders, &[record], &all_approved, &windows, None).map(|_| ())
        };

        assert_eq!(
            gate(approved_as("permissions")),
            Err(Refused::Tier),
            "approved while Windows had no sandbox: never widened, asked again"
        );
        assert_eq!(
            gate(approved_as("sandboxed gap:registry gap:drives")),
            Ok(())
        );
        assert_eq!(gate(approved_as("sandboxed")), Err(Refused::Tier));
        assert_eq!(gate(approved_as("")), Ok(()), "approved before any tier");

        let reading = package(
            "bars",
            json!({ "renderer": { "label": "Bars", "access": { "read": ["music"] } } }),
        );
        let cap = reading
            .manifest
            .as_ref()
            .unwrap()
            .capabilities
            .renderer
            .clone()
            .unwrap();
        assert_eq!(
            tier_in(&reading, &cap, &windows, None).key(),
            "sandboxed read:music gap:registry gap:drives"
        );
    }

    #[test]
    fn a_manifest_that_asks_more_is_another_tier() {
        let asking = package(
            "bars",
            json!({ "renderer": { "label": "Bars", "access": { "network": true } } }),
        );
        let loose = package(
            "bars",
            json!({ "renderer": { "label": "Bars", "unconfined": true } }),
        );
        let sandboxed = PluginRecord {
            sandbox: "sandboxed".into(),
            ..record("bars", true)
        };

        for folder in [asking, loose] {
            assert_eq!(
                check(
                    "bars",
                    &[folder],
                    std::slice::from_ref(&sandboxed),
                    &all_approved,
                    &full(),
                    None
                )
                .map(|_| ()),
                Err(Refused::Tier)
            );
        }
    }

    #[test]
    fn only_renderer_packages_are_listed() {
        let folders = [
            renderer("bars"),
            package("tones", json!({ "source": { "label": "Tones" } })),
            package("words", json!({ "providers": { "lyrics": true } })),
        ];
        let records = [record("bars", true), record("tones", true)];

        assert_eq!(
            listed(&folders, &records, &all_approved),
            [Renderer {
                id: "bars".into(),
                name: "BARS".into(),
                label: "Bars".into(),
                approved: true,
                enabled: true,
                signals: Vec::new(),
                rests: false,
                resizes: false,
                settings: Vec::new(),
            }]
        );

        let unapproved = listed(&folders, &[], &none_approved);
        assert!(!unapproved[0].approved && !unapproved[0].enabled);
    }

    #[test]
    fn a_plugins_approval_and_switch_never_count_for_a_renderer_with_its_id() {
        let folders = [
            package("bars", json!({ "source": { "label": "Bars" } })),
            renderer("bars"),
        ];
        let plugin_on = PluginRecord {
            kind: Kind::Plugin,
            ..record("bars", true)
        };
        let plugin_only = |kind: Kind, _: &str, _: &str| kind == Kind::Plugin;
        let renderer_only = |kind: Kind, _: &str, _: &str| kind == Kind::Renderer;

        assert_eq!(
            check(
                "bars",
                &folders,
                std::slice::from_ref(&plugin_on),
                &plugin_only,
                &full(),
                None
            )
            .map(|_| ()),
            Err(Refused::NotApproved)
        );
        assert_eq!(
            check(
                "bars",
                &folders,
                std::slice::from_ref(&plugin_on),
                &renderer_only,
                &full(),
                None
            )
            .map(|_| ()),
            Err(Refused::Off),
            "the plugin's record doesn't switch the renderer on"
        );
        assert_eq!(
            check(
                "bars",
                &folders,
                &[record("bars", true)],
                &renderer_only,
                &full(),
                None
            )
            .map(|folder| folder.kind),
            Ok(Kind::Renderer)
        );

        let listed = listed(&folders, std::slice::from_ref(&plugin_on), &plugin_only);
        assert_eq!(listed.len(), 1);
        assert!(!listed[0].approved && !listed[0].enabled);
        assert!(never_approved_in("bars", &[plugin_on]));
    }

    #[test]
    fn a_renderer_switched_off_wont_start() {
        let folders = [
            renderer("bars"),
            package("tones", json!({ "source": { "label": "Tones" } })),
        ];
        let on = [record("bars", true), record("tones", true)];
        let off = [record("bars", false)];

        let gate = |id, records: &[PluginRecord], approved: &dyn Fn(Kind, &str, &str) -> bool| {
            check(id, &folders, records, approved, &full(), None).map(|folder| folder.id.clone())
        };

        assert_eq!(gate("bars", &on, &all_approved), Ok("bars".into()));
        assert_eq!(gate("bars", &off, &all_approved), Err(Refused::Off));
        assert_eq!(gate("bars", &[], &all_approved), Err(Refused::Off));
        assert_eq!(
            gate("bars", &on, &none_approved),
            Err(Refused::NotApproved),
            "switched on but not approved for this folder is a changed one"
        );

        assert_eq!(
            gate("tones", &on, &all_approved),
            Err(Refused::Missing),
            "a plugin switched on and approved is no renderer"
        );
        assert_eq!(gate("gone", &on, &all_approved), Err(Refused::Missing));

        let other_hash = |_: Kind, _: &str, hash: &str| hash == "an-older-hash";
        assert_eq!(gate("bars", &on, &other_hash), Err(Refused::NotApproved));

        let mut broken = renderer("bars");
        broken.error = Some(rox_plugins::LoadError::Missing {
            part: rox_plugins::load_error::Part::Entry,
            path: "draw.sh".into(),
        });
        assert_eq!(
            check("bars", &[broken], &on, &all_approved, &full(), None).map(|_| ()),
            Err(Refused::Broken("entry draw.sh is missing".into()))
        );
    }

    #[test]
    fn a_renderer_starts_with_plugins_off() {
        assert!(
            !crate::plugins::allowed(),
            "the tests run with Enable Plugins off"
        );

        let folders = [renderer("bars")];
        let on = [record("bars", true)];
        assert_eq!(
            check("bars", &folders, &on, &all_approved, &full(), None)
                .map(|folder| folder.id.as_str()),
            Ok("bars"),
            "its own switch and its approval are the whole gate"
        );

        assert_eq!(
            check("bars", &folders, &on, &none_approved, &full(), None).map(|_| ()),
            Err(Refused::NotApproved)
        );
        assert_eq!(
            check(
                "bars",
                &folders,
                &[record("bars", false)],
                &all_approved,
                &full(),
                None
            )
            .map(|_| ()),
            Err(Refused::Off)
        );
    }

    #[test]
    fn a_package_cant_be_a_renderer_and_a_plugin() {
        let document = |capabilities: serde_json::Value| {
            json!({
                "id": "both",
                "name": "Both",
                "version": "1",
                "api": 1,
                "entry": { "script": { "path": "draw.sh", "interpreter": "sh" } },
                "capabilities": capabilities,
            })
            .to_string()
        };

        for also in [
            json!({ "source": { "label": "Both" } }),
            json!({ "providers": { "lyrics": true } }),
            json!({ "panels": [{ "name": "P", "preset": { "panel_name": "library", "info": { "panel": {} } } }] }),
        ] {
            let mut capabilities = also.clone();
            capabilities["renderer"] = json!({ "label": "Both" });

            let refused = manifest::parse(&document(capabilities))
                .unwrap_err()
                .to_string();
            assert!(
                refused.contains("declares nothing else"),
                "{also}: {refused}"
            );
        }
    }

    #[test]
    fn a_renderer_suggests_resting_and_the_list_says_so() {
        let folders = [package(
            "calm",
            json!({ "renderer": { "label": "Calm", "rests": true } }),
        )];

        assert!(listed(&folders, &[], &none_approved)[0].rests);
        assert!(!listed(&[renderer("bars")], &[], &none_approved)[0].rests);
    }

    #[test]
    fn the_fifth_exit_stops_it() {
        let mut times = VecDeque::new();
        let now = Instant::now();
        assert_eq!(wait_after(&mut times, now), Some(Duration::ZERO));

        let mut waits = Vec::new();
        for _ in 0..4 {
            times.push_back(now);
            waits.push(wait_after(&mut times, now));
        }
        assert_eq!(waits, BACKOFF.map(Some), "the host's schedule");

        times.push_back(now);
        assert_eq!(wait_after(&mut times, now), None, "the fifth exit");

        let later = now + CRASH_WINDOW;
        assert_eq!(
            wait_after(&mut times, later),
            Some(Duration::ZERO),
            "exits past ten minutes don't count"
        );

        for _ in 0..5 {
            note_exit("renderers-test-fifth");
        }
        assert_eq!(due("renderers-test-fifth"), None);
    }

    #[test]
    fn switching_it_on_again_clears_the_count() {
        let id = "renderers-test-again";
        for _ in 0..5 {
            note_exit(id);
        }
        assert_eq!(due(id), None);

        let folders = [renderer(id)];
        let on = [record(id, true)];
        let off = [record(id, false)];
        let passes = |kept: &str, records: &[PluginRecord]| {
            kept != id || check(kept, &folders, records, &all_approved, &full(), None).is_ok()
        };

        forget_exits(&|kept| passes(kept, &on));
        assert_eq!(due(id), None, "still on, still stopped");

        forget_exits(&|kept| passes(kept, &off));
        assert_eq!(due(id), Some(Duration::ZERO));
    }

    fn wanted(json: serde_json::Value) -> Vec<WantedSignal> {
        serde_json::from_value(json).unwrap()
    }

    fn pool_signal(id: u64, source: Source) -> Signal {
        Signal {
            id,
            source,
            ..Signal::default()
        }
    }

    #[test]
    fn a_wanted_signal_matches_by_kind_and_band_not_name() {
        let asks = wanted(json!([
            { "kind": "band", "low": 30, "high": 120, "name": "Kick" },
            { "kind": "level" },
            { "kind": "onset", "low": 30, "high": 120 },
            { "kind": "aggregate", "of": 0, "rate": 2 },
            { "kind": "sparkle" },
        ]));

        let mut bass = pool_signal(
            4,
            Source::Band {
                lo: 30.2,
                hi: 119.8,
            },
        );
        bass.name = "Something else".into();
        let pool = vec![bass.clone(), pool_signal(9, Source::Level)];
        assert_eq!(
            missing_signals(&asks, &pool),
            [2, 3],
            "the onset and the total are missing; an unknown kind never is"
        );

        let only_band = vec![pool_signal(1, Source::Onset { lo: 30., hi: 121. })];
        assert_eq!(missing_signals(&asks, &only_band), [0, 1, 2, 3]);

        let all = vec![
            bass,
            pool_signal(9, Source::Level),
            pool_signal(11, Source::Onset { lo: 30., hi: 120. }),
            pool_signal(12, Source::Aggregate { of: 4, rate: 7. }),
        ];
        assert!(missing_signals(&asks, &all).is_empty());

        let other_total = vec![
            all[0].clone(),
            all[1].clone(),
            all[2].clone(),
            pool_signal(12, Source::Aggregate { of: 9, rate: 2. }),
        ];
        assert_eq!(missing_signals(&asks, &other_total), [3]);
    }

    #[test]
    fn the_signals_added_carry_the_renderers_suggestions() {
        let asks = wanted(json!([
            { "kind": "band", "low": 40, "high": 90, "name": " Kick ", "response": 20 },
            { "kind": "trigger", "low": 2000, "high": 8000 },
            { "kind": "aggregate", "of": 0 },
            { "kind": "level", "threshold": 25 },
        ]));
        let pool = vec![pool_signal(7, Source::Level)];

        let added = signals_to_add(&asks, &pool);
        assert_eq!(added.len(), 3, "the level is already there");

        assert_eq!(added[0].id, 8, "numbered past the pool");
        assert_eq!(added[0].name, "Kick");
        assert!(matches!(added[0].source, Source::Band { lo: 40., hi: 90. }));
        assert_eq!(added[0].smooth, 0.2);

        assert_eq!(added[1].threshold, TRIGGER_SEED, "a trigger that can fire");
        assert_eq!(added[1].smooth, Signal::default().smooth);

        assert!(
            matches!(added[2].source, Source::Aggregate { of: 8, rate: 1. }),
            "a total over the band added with it"
        );

        let with_band = vec![pool_signal(3, Source::Band { lo: 40., hi: 90. })];
        let added = signals_to_add(&asks, &with_band);
        assert!(
            added
                .iter()
                .any(|s| matches!(s.source, Source::Aggregate { of: 3, .. }))
        );
        assert!(signals_to_add(&[], &pool).is_empty());
    }

    #[cfg(unix)]
    fn external(path: &std::path::Path) -> gpui::ExternalTexture {
        gpui::ExternalTexture {
            fd: std::fs::File::open(path).unwrap().into(),
            width: 1920,
            height: 1080,
            allocation_size: 8_355_840,
            memory_type: 7,
            format: 37,
            view_formats: vec![43, 37],
            flags: 8,
            usage: 0x1f,
            tiling: 0,
            layout: 1,
            device_uuid: [0xab; 16],
            driver_uuid: *b"0123456789abcdef",
        }
    }

    #[test]
    fn the_handles_land_in_a_fixed_order() {
        let at = |cover, texture, spectrum| {
            let places = places(cover, texture, spectrum);
            (places.frames, places.cover, places.texture, places.spectrum)
        };

        assert_eq!(at(false, false, false), (3, None, None, None));
        assert_eq!(at(true, false, false), (3, Some(4), None, None));
        assert_eq!(at(false, true, false), (3, None, Some(4), None));
        assert_eq!(at(true, true, false), (3, Some(4), Some(5), None));

        assert_eq!(at(false, false, true), (3, None, None, Some(4)));
        assert_eq!(at(true, false, true), (3, Some(4), None, Some(5)));
        assert_eq!(at(false, true, true), (3, None, Some(4), Some(5)));
        assert_eq!(at(true, true, true), (3, Some(4), Some(5), Some(6)));
    }

    // Windows names each handle by its index in the lent list, which only
    // holds while `in_order` and `places` agree.
    #[test]
    fn every_place_indexes_its_own_handle() {
        for bits in 0..8u8 {
            let (cover, texture, spectrum) = (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
            let places = places(cover, texture, spectrum);
            let lent = in_order(
                "frames",
                cover.then_some("cover"),
                texture.then_some("texture"),
                spectrum.then_some("spectrum"),
            );
            let at = |place: u32| lent[(place - FIRST_FD) as usize];

            assert_eq!(at(places.frames), "frames");
            assert_eq!(places.cover.map(at), cover.then_some("cover"));
            assert_eq!(places.texture.map(at), texture.then_some("texture"));
            assert_eq!(places.spectrum.map(at), spectrum.then_some("spectrum"));
            assert_eq!(lent.len(), 1 + bits.count_ones() as usize);
        }
    }

    #[cfg(unix)]
    fn spawned(
        tag: &str,
        cover: bool,
        texture: bool,
        spectrum: bool,
    ) -> (serde_json::Value, String, String) {
        let fixed = Hello {
            sizes: Sizes::fixed(64, 32),
            resizes: false,
            settings: None,
            host: HostKind::Panel,
            locale: "en-CA",
            max_fps: None,
        };
        spawned_with(tag, cover, texture, spectrum, &fixed)
    }

    #[cfg(unix)]
    fn spawned_with(
        tag: &str,
        cover: bool,
        texture: bool,
        spectrum: bool,
        said: &Hello,
    ) -> (serde_json::Value, String, String) {
        use std::io::Read as _;
        use std::os::fd::AsFd;

        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp
            .path()
            .join(format!("rox-renderers-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("draw.sh"),
            r#"read hello
printf '%s\n' "$hello"
printf '%s|%s|%s|%s|%sx%s\n' "$ROX_FRAMES_FD" "${ROX_COVER_FD-}" "${ROX_TEXTURE_FD-}" "${ROX_SPECTRUM_FD-unset}" "$ROX_FRAMES_WIDTH" "$ROX_FRAMES_HEIGHT"
# Checked from a child process: dash's builtins also see dash's own fds at 10 and up.
n=3; while [ $n -le 24 ]; do
  if env test -e /dev/fd/$n; then printf '%s=' $n; cat /dev/fd/$n; fi
  n=$((n+1))
done
"#,
        )
        .unwrap();

        let file = |name: &str| {
            let path = dir.join(name);
            std::fs::write(&path, format!("{name}\n")).unwrap();
            std::fs::File::open(&path).unwrap()
        };
        let frames = file("frames");
        let cover_file = file("cover");
        let spectrum_file = file("spectrum");
        drop(file("texture"));
        let memory = texture.then(|| external(&dir.join("texture")));

        let mut folder = package(tag, json!({ "renderer": { "label": "Probe" } }));
        folder.dir = dir.clone();
        let (mut process, stdin, mut stdout) = launch(
            &folder,
            &Tier::Unconfined,
            &dir.join("cache"),
            frames.as_fd(),
            cover.then(|| cover_file.as_fd()),
            spectrum.then(|| spectrum_file.as_fd()),
            memory.as_ref(),
            said,
        )
        .unwrap();

        let mut out = String::new();
        stdout.read_to_string(&mut out).unwrap();
        drop(stdin);
        process.wait_for(Duration::from_secs(5));
        let _ = std::fs::remove_dir_all(&dir);

        let mut lines = out.splitn(3, '\n');
        let hello = serde_json::from_str(lines.next().unwrap()).unwrap();
        let vars = lines.next().unwrap();
        let vars = vars
            .rsplit_once('|')
            .filter(|(_, size)| *size == "64x32")
            .map_or(vars, |(fds, _)| fds)
            .to_string();
        let held = lines.next().unwrap_or_default().to_string();
        (hello, vars, held)
    }

    /// What `LD_LIBRARY_PATH` a renderer with this entry sees, through rox's own launch.
    #[cfg(target_os = "linux")]
    fn library_path_seen(tag: &str, entry: serde_json::Value) -> String {
        use std::io::Read as _;
        use std::os::fd::AsFd;
        use std::os::unix::fs::PermissionsExt as _;

        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_path_buf();
        let stub = dir.join("draw.sh");
        std::fs::write(
            &stub,
            "#!/bin/sh\nread hello\nprintf '%s' \"${LD_LIBRARY_PATH-unset}\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
        let frames = std::fs::File::create(dir.join("frames")).unwrap();

        let document = json!({
            "id": tag, "name": tag, "version": "1", "api": 1,
            "entry": entry,
            "capabilities": { "renderer": { "label": "Probe" } },
        });
        let mut folder = package(tag, json!({ "renderer": { "label": "Probe" } }));
        folder.manifest = Some(manifest::parse(&document.to_string()).unwrap());
        folder.dir = dir.clone();

        let fixed = Hello {
            sizes: Sizes::fixed(64, 32),
            resizes: false,
            settings: None,
            host: HostKind::Panel,
            locale: "en-CA",
            max_fps: None,
        };
        let (mut process, stdin, mut stdout) = launch(
            &folder,
            &Tier::Unconfined,
            &dir.join("cache"),
            frames.as_fd(),
            None,
            None,
            None,
            &fixed,
        )
        .unwrap();

        let mut out = String::new();
        stdout.read_to_string(&mut out).unwrap();
        drop(stdin);
        process.wait_for(Duration::from_secs(5));
        out
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn only_a_native_renderer_is_handed_the_loader_rox_opened() {
        let inherited = std::env::var("LD_LIBRARY_PATH").unwrap_or_else(|_| "unset".into());
        let handed = rox_plugins::env::renderer_library_path()
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_else(|| inherited.clone());

        let native = json!({ "native": { manifest::platform(): "draw.sh" } });
        assert_eq!(library_path_seen("native-loader", native), handed);

        let script = json!({ "script": { "path": "draw.sh", "interpreter": "sh" } });
        assert_eq!(library_path_seen("script-loader", script), inherited);
    }

    #[cfg(unix)]
    #[test]
    fn each_handle_is_named_where_it_lands() {
        let cases = [
            (false, false, false, "3|||unset", "3=frames\n"),
            (true, false, false, "3|4||unset", "3=frames\n4=cover\n"),
            (false, true, false, "3||4|unset", "3=frames\n4=texture\n"),
            (
                true,
                true,
                false,
                "3|4|5|unset",
                "3=frames\n4=cover\n5=texture\n",
            ),
            (false, false, true, "3|||4", "3=frames\n4=spectrum\n"),
            (
                true,
                false,
                true,
                "3|4||5",
                "3=frames\n4=cover\n5=spectrum\n",
            ),
            (
                false,
                true,
                true,
                "3||4|5",
                "3=frames\n4=texture\n5=spectrum\n",
            ),
            (
                true,
                true,
                true,
                "3|4|5|6",
                "3=frames\n4=cover\n5=texture\n6=spectrum\n",
            ),
        ];

        for (n, (cover, texture, spectrum, vars, held)) in cases.into_iter().enumerate() {
            let (hello, got_vars, got_held) =
                spawned(&format!("order-{n}"), cover, texture, spectrum);
            let case = format!("cover {cover}, texture {texture}, spectrum {spectrum}");

            assert_eq!(got_vars, vars, "{case}");
            assert_eq!(got_held, held, "{case}: nothing else is inherited");
            assert_eq!(hello["hello"], API, "{case}");
            assert_eq!(
                (hello["width"].clone(), hello["height"].clone()),
                (json!(64), json!(32))
            );

            let cover_fd = hello.get("cover").map(|cover| cover["fd"].clone());
            assert_eq!(cover_fd, cover.then(|| json!(4)), "{case}");

            let texture_fd = hello.get("texture").map(|texture| texture["fd"].clone());
            let expected = texture.then(|| json!(if cover { 5 } else { 4 }));
            assert_eq!(texture_fd, expected, "{case}: hello names the texture's fd");

            let spectrum_fd = hello.get("spectrum").map(|spectrum| spectrum["fd"].clone());
            let expected = spectrum.then(|| json!(4 + u32::from(cover) + u32::from(texture)));
            assert_eq!(
                spectrum_fd, expected,
                "{case}: hello names the spectrum's fd"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_renderer_that_asks_for_nothing_is_lent_no_spectrum() {
        let (hello, vars, held) = spawned("no-spectrum", false, false, false);

        assert_eq!(held, "3=frames\n", "no fd past the frames");
        assert!(vars.ends_with("|unset"), "no ROX_SPECTRUM_FD: {vars}");
        assert_eq!(
            hello,
            json!({ "hello": API, "width": 64, "height": 32, "handle": 0, "host": "panel", "locale": "en-CA" }),
            "hello holds the sizes, the handle, the host and the language, and no grant"
        );

        let (hello, _, _) = spawned("spectrum-hello", false, false, true);
        assert_eq!(
            hello["spectrum"],
            json!({ "fd": 4, "bytes": 4096, "log_bins": 128, "linear_bins": 512, "rate": 62.5 })
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_renderer_that_resizes_hears_both_sizes_and_its_settings() {
        let settings = serde_json::Map::from_iter([("look".to_string(), json!("ice"))]);
        let said = Hello {
            sizes: Sizes {
                draw: [640, 360],
                frames: [1920, 1080],
            },
            resizes: true,
            settings: Some(&settings),
            host: HostKind::Target,
            locale: "pt-BR",
            max_fps: None,
        };
        let (hello, vars, _) = spawned_with("resizes", false, false, false, &said);

        assert_eq!(
            hello,
            json!({
                "hello": API,
                "width": 640,
                "height": 360,
                "handle": 0,
                "host": "target",
                "locale": "pt-BR",
                "frames": { "width": 1920, "height": 1080 },
                "settings": { "look": "ice" },
            })
        );
        assert!(
            vars.ends_with("|1920x1080"),
            "the environment names the mapping's size: {vars}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn hello_says_where_the_picture_is_shown() {
        let hosts = [
            (HostKind::Panel, "panel"),
            (HostKind::Target, "target"),
            (HostKind::Backdrop, "backdrop"),
        ];

        for (host, word) in hosts {
            let said = Hello {
                sizes: Sizes::fixed(64, 32),
                resizes: false,
                settings: None,
                host,
                locale: "de",
                max_fps: None,
            };
            let (hello, _, _) = spawned_with(&format!("host-{word}"), false, false, false, &said);
            assert_eq!(hello["host"], word);
            assert_eq!(hello["locale"], "de");
        }
    }

    #[test]
    fn a_size_has_to_fit_inside_the_mapping() {
        assert!(Sizes::fixed(1280, 720).fits());
        assert!(
            Sizes {
                draw: [640, 360],
                frames: [3840, 2160]
            }
            .fits()
        );
        assert!(
            !Sizes {
                draw: [1920, 1080],
                frames: [1280, 720]
            }
            .fits()
        );
        assert!(!Sizes::fixed(8, 720).fits());
    }

    #[test]
    fn start_again_forgets_only_its_own_exits() {
        let (mine, other) = ("renderers-test-mine", "renderers-test-other");
        for _ in 0..5 {
            note_exit(mine);
            note_exit(other);
        }

        forgive(mine);
        assert_eq!(due(mine), Some(Duration::ZERO));
        assert_eq!(due(other), None, "another renderer's count stands");
    }

    #[test]
    fn a_renderer_that_asks_for_a_new_track_gets_the_pools_or_its_own() {
        let wanted: Vec<WantedSignal> =
            serde_json::from_value(json!([{ "kind": "track", "response": 90 }])).unwrap();

        let has = [Signal {
            id: 3,
            source: Source::Track,
            ..Signal::default()
        }];
        assert!(missing_signals(&wanted, &has).is_empty());

        let level = [Signal {
            id: 3,
            source: Source::Level,
            ..Signal::default()
        }];
        let added = signals_to_add(&wanted, &level);
        assert_eq!(added.len(), 1);
        assert!(matches!(added[0].source, Source::Track));
        assert_eq!((added[0].id, added[0].smooth), (4, 0.9));
    }
}
