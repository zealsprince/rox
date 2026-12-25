//! An unknown key at the top or in `entry` refuses the plugin, so a newer manifest never
//! half-loads.

use std::collections::{BTreeMap, HashMap};
use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::ops::RangeInclusive;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant};

use rox_package::kind::{self, Kind, Wrong};
use serde::Deserialize;

use crate::load_error::{LoadError, Part};

pub const SUPPORTED_API: RangeInclusive<u32> = 1..=1;

const PLUGIN: &str = Kind::Plugin.manifest();
const RENDERER: &str = Kind::Renderer.manifest();

pub(crate) const MAX_BYTES: u64 = 256 * 1024;

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub api: u32,
    pub entry: Entry,
    #[serde(default)]
    pub meta: Meta,
    #[serde(default)]
    pub capabilities: Capabilities,
    #[serde(default)]
    pub programs: Vec<String>,
    #[serde(default)]
    pub config_schema: serde_json::Value,
    #[serde(default)]
    pub translations: serde_json::Value,
    #[serde(skip)]
    pub translated: crate::translations::Translations,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Entry {
    Script(Script),
    Native(BTreeMap<String, String>),
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Script {
    pub path: String,
    pub interpreter: String,
    /// Passed to the interpreter ahead of the entry's path, and shown on the card as they run.
    #[serde(default)]
    pub args: Vec<String>,
}

pub const ARGS_MAX: usize = 32;

pub const ARG_MAX: usize = 256;

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Meta {
    pub author: String,
    pub description: String,
    pub website: String,
    pub version: String,
    pub license: String,
    #[serde(deserialize_with = "rox_package::preview::lenient")]
    pub previews: Vec<rox_package::preview::Preview>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Capabilities {
    pub source: Option<SourceCap>,
    pub panels: Vec<DeclaredPanel>,
    pub providers: ProvidersCap,
    /// A package that declares it declares nothing else, and never runs as a plugin.
    pub renderer: Option<RendererCap>,
    pub sandbox: Option<crate::sandbox::Access>,
    pub unconfined: bool,
}

/// Each field but `gpu`, `rests`, `resizes` and `settings` is a grant the card names.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct RendererCap {
    pub label: String,
    #[serde(default)]
    pub signals: Vec<WantedSignal>,
    #[serde(default)]
    pub palette: bool,
    #[serde(default)]
    pub cover: bool,
    /// Never samples or phase, which would be the audio itself.
    #[serde(default)]
    pub spectrum: bool,
    /// Never the path, the key or any id: those locate a file or name an account.
    #[serde(default)]
    pub tags: bool,
    #[serde(default)]
    pub gpu: bool,
    #[serde(default)]
    pub rests: bool,
    #[serde(default)]
    pub access: crate::sandbox::Access,
    #[serde(default)]
    pub unconfined: bool,
    #[serde(default)]
    pub resizes: bool,
    #[serde(default)]
    pub settings: Vec<crate::renderer_settings::RendererSetting>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct WantedSignal {
    pub kind: String,
    #[serde(default)]
    pub low: Option<f32>,
    #[serde(default)]
    pub high: Option<f32>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub response: Option<u8>,
    #[serde(default)]
    pub threshold: Option<u8>,
    #[serde(default)]
    pub of: Option<usize>,
    #[serde(default)]
    pub rate: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignalKind {
    Band,
    Level,
    Onset,
    Beat,
    Trigger,
    Aggregate,
    Track,
}

impl SignalKind {
    pub fn listens_to_a_band(self) -> bool {
        matches!(self, Self::Band | Self::Onset | Self::Beat | Self::Trigger)
    }
}

impl WantedSignal {
    pub fn kind(&self) -> Option<SignalKind> {
        match self.kind.as_str() {
            "band" => Some(SignalKind::Band),
            "level" => Some(SignalKind::Level),
            "onset" => Some(SignalKind::Onset),
            "beat" => Some(SignalKind::Beat),
            "trigger" => Some(SignalKind::Trigger),
            "aggregate" => Some(SignalKind::Aggregate),
            "track" => Some(SignalKind::Track),
            _ => None,
        }
    }

    pub fn given_name(&self) -> Option<&str> {
        let name = self.name.trim();
        (!name.is_empty()).then_some(name)
    }
}

pub const MAX_WANTED_SIGNALS: usize = 16;

pub const WANTED_NAME_MAX: usize = 32;

pub const WANTED_HZ: RangeInclusive<f32> = 20.0..=20_000.0;

pub const WANTED_RATE_MAX: f32 = 8.0;

impl Manifest {
    pub fn is_renderer(&self) -> bool {
        self.capabilities.renderer.is_some()
    }

    pub fn kind(&self) -> Kind {
        match self.is_renderer() {
            true => Kind::Renderer,
            false => Kind::Plugin,
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct SourceCap {
    pub label: String,
    #[serde(default)]
    pub scrobble: bool,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub radio: bool,
    #[serde(default)]
    pub links: bool,
    #[serde(default)]
    pub lyrics: bool,
    #[serde(default)]
    pub actions: Vec<ActionDecl>,
    #[serde(default)]
    pub favourites: Option<FavouritesDecl>,
    #[serde(default)]
    pub ratings: bool,
    #[serde(default)]
    pub plays: bool,
    #[serde(default)]
    pub play_counts: bool,
    #[serde(default)]
    pub playlists: Option<PlaylistsDecl>,
}

/// The service's playlists show in rox. Each switch lets rox make that edit there, and the
/// object with none on mirrors them read-only.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct PlaylistsDecl {
    pub create: bool,
    pub rename: bool,
    pub delete: bool,
    pub items: bool,
}

/// Each waits on its own switch on the Plugins page; the declaration alone reaches no user.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct ProvidersCap {
    pub lyrics: bool,
    pub metadata: bool,
    pub artist: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderDomain {
    Lyrics,
    Metadata,
    Artist,
}

impl ProviderDomain {
    pub const ALL: [ProviderDomain; 3] = [Self::Lyrics, Self::Metadata, Self::Artist];

    pub fn key(self) -> &'static str {
        match self {
            Self::Lyrics => "lyrics",
            Self::Metadata => "metadata",
            Self::Artist => "artist",
        }
    }
}

impl ProvidersCap {
    pub fn has(self, domain: ProviderDomain) -> bool {
        match domain {
            ProviderDomain::Lyrics => self.lyrics,
            ProviderDomain::Metadata => self.metadata,
            ProviderDomain::Artist => self.artist,
        }
    }

    pub fn any(self) -> bool {
        ProviderDomain::ALL
            .into_iter()
            .any(|domain| self.has(domain))
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct FavouritesDecl {
    pub add: String,
    pub remove: String,
}

pub const FAVOURITE_FLAG: &str = "favourite";

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ActionDecl {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub on: Vec<String>,
    #[serde(default)]
    pub params: serde_json::Value,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub when: String,
    #[serde(skip)]
    pub labels: crate::translations::Translated,
    #[serde(skip)]
    pub fields: BTreeMap<String, crate::translations::FieldText>,
}

impl ActionDecl {
    pub fn offered_on(&self, target: &str) -> bool {
        self.on.iter().any(|on| on == target)
    }

    pub fn applies_to(&self, flags: Option<&[String]>) -> bool {
        let Some(flags) = flags else {
            return true;
        };

        match self.when.strip_prefix('!') {
            _ if self.when.is_empty() => true,
            Some(flag) => !flags.iter().any(|f| f == flag),
            None => flags.contains(&self.when),
        }
    }

    pub fn param_fields(&self) -> Vec<(String, serde_json::Value)> {
        self.params["properties"]
            .as_object()
            .map(|props| props.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default()
    }
}

pub const MAX_ACTIONS: usize = 16;

/// Nothing in it executes: it's the same dump a saved panel preset holds.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct DeclaredPanel {
    pub name: String,
    pub preset: serde_json::Value,
}

impl DeclaredPanel {
    pub fn panel_name(&self) -> Option<&str> {
        self.preset.get("panel_name")?.as_str()
    }
}

pub const SOURCE_PREFIX: &str = "plugin:";

pub fn valid_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    let plain = |b: &u8| b.is_ascii_lowercase() || b.is_ascii_digit();

    (2..=64).contains(&bytes.len())
        && plain(&bytes[0])
        && bytes[1..].iter().all(|b| plain(b) || *b == b'-')
}

pub fn load(dir: &Path, kind: Kind) -> Result<Manifest, LoadError> {
    let file = kind.manifest();
    let path = dir.join(file);

    let meta = match std::fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(e) => {
            let other = dir.join(kind.other().manifest());
            if other.is_file() {
                let declared = read_capped(&other)
                    .ok()
                    .and_then(|text| kind::declared(&text))
                    .unwrap_or(kind.other());
                return Err(wrong_folder(declared));
            }
            return Err(LoadError::Unreadable {
                file: file.to_string(),
                reason: e.to_string(),
            });
        }
    };
    if !meta.is_file() {
        return Err(LoadError::NotPlainFile {
            file: file.to_string(),
        });
    }
    if meta.len() > MAX_BYTES {
        return Err(too_large(file));
    }

    let text = read_capped(&path)?;
    if let Some(declared) = kind::declared(&text)
        && declared != kind
    {
        return Err(wrong_folder(declared));
    }

    parse_in(&text, file)
}

fn wrong_folder(kind: Kind) -> LoadError {
    LoadError::WrongKind {
        kind,
        wrong: Wrong::Folder,
    }
}

fn too_large(file: &str) -> LoadError {
    LoadError::TooLarge {
        file: file.to_string(),
        max: MAX_BYTES,
    }
}

fn read_capped(path: &Path) -> Result<String, LoadError> {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut text = String::new();

    std::fs::File::open(path)
        .and_then(|file| file.take(MAX_BYTES + 1).read_to_string(&mut text))
        .map_err(|e| LoadError::Unreadable {
            file: name,
            reason: e.to_string(),
        })?;

    Ok(text)
}

pub fn parse(text: &str) -> Result<Manifest, LoadError> {
    let kind = kind::declared(text).unwrap_or(Kind::Plugin);

    parse_in(text, kind.manifest())
}

pub(crate) fn parse_in(text: &str, file: &str) -> Result<Manifest, LoadError> {
    if text.len() as u64 > MAX_BYTES {
        return Err(too_large(file));
    }

    let mut manifest: Manifest = serde_json::from_str(text).map_err(|e| LoadError::Json {
        file: file.to_string(),
        detail: e.to_string(),
    })?;

    if !valid_id(&manifest.id) {
        return Err(LoadError::BadId {
            file: file.to_string(),
            id: manifest.id.clone(),
            kind: manifest.kind(),
        });
    }
    if !SUPPORTED_API.contains(&manifest.api) {
        return Err(LoadError::Api {
            file: file.to_string(),
            api: manifest.api,
            min: *SUPPORTED_API.start(),
            max: *SUPPORTED_API.end(),
        });
    }

    let rule = |detail| LoadError::Rule { detail };
    check_entry(&manifest).map_err(rule)?;
    check_args(&manifest).map_err(rule)?;
    check_renderer(&manifest).map_err(rule)?;
    check_confinement(&manifest).map_err(rule)?;
    check_panels(&manifest).map_err(rule)?;
    check_actions(&manifest).map_err(rule)?;

    crate::translations::spread(&mut manifest);

    Ok(manifest)
}

/// The hash leaves these files out, so an entry can't be one.
fn check_entry(manifest: &Manifest) -> Result<(), String> {
    let mut named: Vec<&String> = match &manifest.entry {
        Entry::Script(script) => vec![&script.path, &script.interpreter],
        Entry::Native(builds) => builds.values().collect(),
    };
    named.retain(|name| crate::hash::names_skipped(name));

    match named.first() {
        Some(name) => Err(format!(
            "entry names {name:?}, a file the system writes and the hash leaves out"
        )),
        None => Ok(()),
    }
}

/// The card shows every argument whole, so one it would have to cut or clean is refused here.
fn check_args(manifest: &Manifest) -> Result<(), String> {
    let Entry::Script(script) = &manifest.entry else {
        return Ok(());
    };

    if script.args.len() > ARGS_MAX {
        return Err(format!(
            "entry.script.args holds {} arguments, past the {ARGS_MAX} allowed",
            script.args.len()
        ));
    }

    for arg in &script.args {
        if arg.chars().count() > ARG_MAX {
            return Err(format!(
                "an argument in entry.script.args is past {ARG_MAX} characters"
            ));
        }
        if arg.chars().any(|c| c.is_control() || misleads(c)) {
            return Err(format!(
                "the argument {arg:?} in entry.script.args holds a character the card can't show"
            ));
        }
    }

    Ok(())
}

/// A renderer that was also a source or provider would get a host and the plugin wire.
fn check_renderer(manifest: &Manifest) -> Result<(), String> {
    let Some(renderer) = &manifest.capabilities.renderer else {
        return Ok(());
    };

    if renderer.label.trim().is_empty() {
        return Err(format!("{RENDERER}: the renderer has no label"));
    }

    let caps = &manifest.capabilities;
    let also: Vec<&str> = [
        ("source", caps.source.is_some()),
        ("panels", !caps.panels.is_empty()),
        ("providers", caps.providers.any()),
    ]
    .into_iter()
    .filter(|(_, declared)| *declared)
    .map(|(name, _)| name)
    .collect();

    if !also.is_empty() {
        return Err(format!(
            "{RENDERER}: a renderer declares nothing else, and this one declares {}",
            also.join(", ")
        ));
    }

    let access = &renderer.access;
    if renderer.unconfined && (access.network || !access.read.is_empty()) {
        return Err(format!(
            "{RENDERER}: a renderer that runs unconfined asks for nothing under access"
        ));
    }

    if access.hosts.is_some() {
        return Err(format!(
            "{RENDERER}: a renderer's network is true or false, never a list of hosts"
        ));
    }
    if !access.picked().is_empty() {
        return Err(format!(
            "{RENDERER}: a renderer reads no folder from config"
        ));
    }

    check_wanted(&renderer.signals)?;
    crate::renderer_settings::check(&renderer.settings)
}

fn check_confinement(manifest: &Manifest) -> Result<(), String> {
    let caps = &manifest.capabilities;
    let asks = caps.sandbox.is_some() || caps.unconfined;

    if caps.renderer.is_some() && asks {
        return Err(format!(
            "{RENDERER}: a renderer asks under capabilities.renderer, not capabilities.sandbox or capabilities.unconfined"
        ));
    }
    if caps.sandbox.is_some() && caps.unconfined {
        return Err(format!(
            "{PLUGIN}: a plugin that runs unconfined declares no sandbox"
        ));
    }

    let Some(access) = &caps.sandbox else {
        return Ok(());
    };

    if let Some(hosts) = &access.hosts {
        crate::hosts::parse_all(hosts).map_err(|why| format!("{PLUGIN}: sandbox.network {why}"))?;
    }

    for key in access.picked() {
        let property = &manifest.config_schema["properties"][key.as_str()];
        if property["type"] != "string" || property["format"] != "folder" {
            return Err(format!(
                "{PLUGIN}: sandbox.read names config:{key}, which isn't a string property with \"format\": \"folder\" in config_schema"
            ));
        }
    }

    Ok(())
}

fn check_wanted(signals: &[WantedSignal]) -> Result<(), String> {
    if signals.len() > MAX_WANTED_SIGNALS {
        return Err(format!(
            "{RENDERER}: a renderer asks for more than {MAX_WANTED_SIGNALS} signals"
        ));
    }

    for (at, signal) in signals.iter().enumerate() {
        let refuse = |why: &str| Err(format!("{RENDERER}: signal {at} {why}"));

        if signal.name.trim().chars().count() > WANTED_NAME_MAX {
            return refuse(&format!("has a name over {WANTED_NAME_MAX} characters"));
        }
        // A control or direction character in a name could hide or reorder what the card shows.
        if signal.name.chars().any(misleads) {
            return refuse("has a control or direction character in its name");
        }
        if signal.response.is_some_and(|n| n > 100) {
            return refuse("has a response over 100");
        }
        if signal.threshold.is_some_and(|n| n > 100) {
            return refuse("has a threshold over 100");
        }

        let Some(kind) = signal.kind() else {
            continue;
        };

        let band = (signal.low, signal.high);
        if kind.listens_to_a_band() {
            let (Some(low), Some(high)) = band else {
                return refuse("needs a low and a high in Hz");
            };
            let inside = |hz: f32| hz.is_finite() && WANTED_HZ.contains(&hz);
            if !inside(low) || !inside(high) || low >= high {
                return refuse("has a band that isn't low below high, inside 20 to 20000 Hz");
            }
        } else if band != (None, None) {
            return refuse("names a band its kind doesn't listen to");
        }

        match kind {
            SignalKind::Aggregate => {
                let Some(of) = signal.of else {
                    return refuse("is an aggregate with no `of`");
                };
                if of == at || of >= signals.len() {
                    return refuse("adds up an entry that isn't another in the list");
                }
                if signals[of].kind() == Some(SignalKind::Aggregate) {
                    return refuse("adds up another aggregate");
                }
                if signal
                    .rate
                    .is_some_and(|rate| !(rate > 0.0 && rate <= WANTED_RATE_MAX))
                {
                    return refuse("has a rate outside 0 to 8");
                }
            }
            _ if signal.of.is_some() || signal.rate.is_some() => {
                return refuse("has an `of` or a `rate`, which only an aggregate takes");
            }
            _ => {}
        }

        let same = signals[..at]
            .iter()
            .any(|earlier| earlier.kind() == Some(kind) && same_ask(earlier, signal));
        if same {
            return refuse("asks for the same signal as one before it");
        }
    }

    Ok(())
}

pub use rox_package::text::misleads;

fn same_ask(a: &WantedSignal, b: &WantedSignal) -> bool {
    let hz = |v: Option<f32>| v.map(|v| v.round() as u32);

    hz(a.low) == hz(b.low) && hz(a.high) == hz(b.high) && a.of == b.of
}

fn check_actions(manifest: &Manifest) -> Result<(), String> {
    let Some(source) = &manifest.capabilities.source else {
        return Ok(());
    };

    if source.actions.len() > MAX_ACTIONS {
        return Err(format!("{PLUGIN}: more than {MAX_ACTIONS} actions"));
    }

    let mut ids = std::collections::HashSet::new();
    for action in &source.actions {
        let refuse = |why: &str| Err(format!("{PLUGIN}: action {:?} {why}", action.id));

        if action.id.is_empty() || action.id.len() > 64 {
            return Err(format!(
                "{PLUGIN}: an action's id is empty or over 64 bytes"
            ));
        }
        if !ids.insert(action.id.as_str()) {
            return refuse("is declared twice");
        }
        if action.label.trim().is_empty() {
            return refuse("has no label");
        }
        if action.on.is_empty() {
            return refuse("is offered nowhere; `on` is empty");
        }
        if !action.when.is_empty() && !flag_name(action.when.trim_start_matches('!')) {
            return refuse("has a `when` that isn't a flag name or one negated with `!`");
        }

        let params_ok = match &action.params {
            serde_json::Value::Null => true,
            serde_json::Value::Object(schema) => schema
                .get("properties")
                .is_none_or(|props| props.is_object()),
            _ => false,
        };
        if !params_ok {
            return refuse("has params that aren't a JSON Schema object");
        }
    }

    let Some(favourites) = &source.favourites else {
        return Ok(());
    };

    for id in [&favourites.add, &favourites.remove] {
        let declared = source.actions.iter().find(|action| action.id == *id);
        if !declared.is_some_and(|action| action.offered_on("track")) {
            return Err(format!(
                "{PLUGIN}: favourites names {id:?}, which isn't an action on tracks"
            ));
        }
    }
    if favourites.add == favourites.remove {
        return Err(format!(
            "{PLUGIN}: favourites adds and removes with one action"
        ));
    }

    Ok(())
}

fn check_panels(manifest: &Manifest) -> Result<(), String> {
    let mut names = std::collections::HashSet::new();
    for panel in &manifest.capabilities.panels {
        let refuse = |why: &str| Err(format!("{PLUGIN}: panel {:?} {why}", panel.name));

        if panel.name.trim().is_empty() {
            return Err(format!("{PLUGIN}: a declared panel has no name"));
        }
        if !names.insert(panel.name.as_str()) {
            return refuse("is declared twice");
        }

        let Some(kind) = panel.panel_name().filter(|kind| !kind.is_empty()) else {
            return refuse("has no panel_name");
        };

        // One panel, not an arrangement: a container would carry panels of any kind past the check
        // below.
        let no_children = match panel.preset.get("children") {
            None => true,
            Some(children) => children.as_array().is_some_and(|c| c.is_empty()),
        };
        if !no_children {
            return refuse("has children; a declared panel is a single panel");
        }

        let info = panel.preset.get("info").and_then(|info| info.as_object());
        let config = match info {
            Some(info) if info.len() == 1 => info.get("panel").and_then(|c| c.as_object()),
            _ => None,
        };
        let Some(config) = config else {
            return refuse("needs info as { \"panel\": { ... } }");
        };

        // A plugin's panel shows its own source, never another plugin's.
        if kind == "source browser" || kind == "source tree" {
            let own = format!("{SOURCE_PREFIX}{}", manifest.id);
            if config.get("source").and_then(|s| s.as_str()) != Some(own.as_str()) {
                return refuse(&format!("has to name its own source, {own}"));
            }
        }

        // A button or canvas item in the panel could run another plugin's action as the user.
        if let Some(other) = foreign_action(&panel.preset, &manifest.id) {
            return refuse(&format!(
                "runs {other:?}; a declared panel runs only {RUN_PLUGIN_ACTION}:{}/<action>",
                manifest.id
            ));
        }
    }

    Ok(())
}

/// The command a button, canvas item or key runs a plugin's action with, as
/// `run_plugin_action:<plugin>/<action>`.
pub const RUN_PLUGIN_ACTION: &str = "run_plugin_action";

/// The first `run_plugin_action` anywhere in `value`, key or string, that names a plugin other
/// than `own`. The walk reads every string so it holds for any panel's config shape.
fn foreign_action(value: &serde_json::Value, own: &str) -> Option<String> {
    let foreign = |text: &str| {
        let (command, arg) = text.split_once(':')?;
        if command.trim() != RUN_PLUGIN_ACTION {
            return None;
        }

        let plugin = arg.split_once('/').map(|(plugin, _)| plugin);
        (plugin != Some(own)).then(|| text.to_string())
    };

    match value {
        serde_json::Value::String(text) => foreign(text),
        serde_json::Value::Array(items) => items.iter().find_map(|item| foreign_action(item, own)),
        serde_json::Value::Object(map) => map
            .iter()
            .find_map(|(key, item)| foreign(key).or_else(|| foreign_action(item, own))),
        _ => None,
    }
}

pub fn platform() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

pub fn entry_for(manifest: &Manifest, dir: &Path) -> Result<Command, LoadError> {
    let path = crate::search::search_path(Some(dir));
    entry_with(manifest, dir, &platform(), &path, &probed)
}

type Probe<'a> = &'a dyn Fn(&Path, &[&str]) -> bool;

/// Asks a launcher which interpreter it would run.
type Locate<'a> = &'a dyn Fn(&Path, &[&str]) -> Option<PathBuf>;

fn entry_with(
    manifest: &Manifest,
    dir: &Path,
    platform: &str,
    path_var: &OsStr,
    probe: Probe,
) -> Result<Command, LoadError> {
    match &manifest.entry {
        Entry::Script(script) => {
            let file = inside(dir, &script.path, Part::Entry)?;
            let (program, args) = interpreter(&script.interpreter, dir, path_var, probe, &located)
                .ok_or_else(|| LoadError::NoInterpreter {
                    interpreter: script.interpreter.clone(),
                })?;

            let mut command = Command::new(program);
            command.args(args).args(&script.args).arg(file);

            Ok(command)
        }

        Entry::Native(builds) => {
            let rel = builds.get(platform).ok_or_else(|| LoadError::NoBuild {
                platform: platform.to_string(),
            })?;

            Ok(Command::new(inside(dir, rel, Part::Entry)?))
        }
    }
}

/// Whether the package holds every entry its manifest names, whatever this machine could run:
/// the script, or each platform's build.
pub fn entries_present(manifest: &Manifest, dir: &Path) -> Result<(), LoadError> {
    match &manifest.entry {
        Entry::Script(script) => inside(dir, &script.path, Part::Entry).map(drop),

        Entry::Native(builds) => builds
            .values()
            .try_for_each(|rel| inside(dir, rel, Part::Entry).map(drop)),
    }
}

fn inside(dir: &Path, rel: &str, part: Part) -> Result<PathBuf, LoadError> {
    let rel_path = Path::new(rel);
    let plain = rel_path
        .components()
        .all(|c| matches!(c, Component::Normal(_)));
    let path = rel.to_string();
    if rel.is_empty() || !plain {
        return Err(LoadError::Leaves { part, path });
    }

    let full = dir.join(rel_path);
    if !full.is_file() {
        return Err(LoadError::Missing { part, path });
    }

    Ok(full)
}

pub fn icon_for(manifest: &Manifest, dir: &Path) -> Result<Option<Vec<u8>>, LoadError> {
    let Some(rel) = manifest
        .capabilities
        .source
        .as_ref()
        .map(|cap| cap.icon.as_str())
        .filter(|rel| !rel.is_empty())
    else {
        return Ok(None);
    };

    svg_in(dir, rel).map(Some)
}

pub fn action_icons_for(
    manifest: &Manifest,
    dir: &Path,
) -> Result<Vec<(String, Vec<u8>)>, LoadError> {
    let Some(source) = manifest.capabilities.source.as_ref() else {
        return Ok(Vec::new());
    };

    source
        .actions
        .iter()
        .filter(|action| !action.icon.is_empty())
        .map(|action| {
            svg_in(dir, &action.icon)
                .map(|bytes| (action.id.clone(), bytes))
                .map_err(|e| LoadError::ActionIcon {
                    action: action.id.clone(),
                    error: Box::new(e),
                })
        })
        .collect()
}

fn svg_in(dir: &Path, rel: &str) -> Result<Vec<u8>, LoadError> {
    let named = || rel.to_string();
    if !rox_package::svg::named_svg(rel) {
        return Err(LoadError::IconNotSvg { path: named() });
    }

    let unreadable = |e: std::io::Error| LoadError::IconUnreadable {
        path: named(),
        reason: e.to_string(),
    };
    let path = inside(dir, rel, Part::Icon)?;
    let size = std::fs::metadata(&path).map_err(unreadable)?.len();
    if size > rox_package::svg::MAX_BYTES {
        return Err(LoadError::IconTooLarge {
            path: named(),
            kib: rox_package::svg::MAX_BYTES / 1024,
        });
    }

    let bytes = std::fs::read(&path).map_err(unreadable)?;

    if rox_package::svg::reads_files(&bytes) {
        return Err(LoadError::IconEmbedsImage { path: named() });
    }

    Ok(bytes)
}

fn flag_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

fn aliases(name: &str) -> Vec<(&str, &'static [&'static str])> {
    match name {
        // `python3` and `python` on Windows are often the Store stub, and `python` can be Python 2
        // anywhere.
        "python3" => {
            let mut tries: Vec<(&str, &'static [&'static str])> = Vec::new();
            if cfg!(windows) {
                tries.push((LAUNCHER, &["-3"]));
            }
            tries.extend([("python3", &[] as &[&str]), ("python", &[])]);

            tries
        }

        "node" => vec![("node", &[])],

        other => vec![(other, &[])],
    }
}

pub fn find_program(program: &str, plugin_dir: Option<&Path>) -> Option<PathBuf> {
    on_path(program, &crate::search::search_path(plugin_dir))
}

pub fn program_found(program: &str, plugin_dir: &Path) -> bool {
    find_program(program, Some(plugin_dir)).is_some()
}

/// The Windows `py` launcher runs Python as a child of its own. rox asks it which Python it would
/// run and starts that one, so the interpreter that's probed is the one that runs.
const LAUNCHER: &str = "py";

fn interpreter(
    name: &str,
    dir: &Path,
    path_var: &OsStr,
    probe: Probe,
    locate: Locate,
) -> Option<(PathBuf, Vec<&'static str>)> {
    let checked = name == "python3";

    aliases(name).into_iter().find_map(|(program, args)| {
        let found = on_path(program, path_var)?;
        let launcher = cfg!(windows) && program == LAUNCHER;

        usable(found, args, dir, checked, launcher, probe, locate)
    })
}

/// A probe runs before anyone has approved the package, so one it ships is never run here: not a
/// candidate in its folder, and not a launcher there either, since asking one runs it.
fn usable(
    found: PathBuf,
    args: &'static [&'static str],
    dir: &Path,
    checked: bool,
    launcher: bool,
    probe: Probe,
    locate: Locate,
) -> Option<(PathBuf, Vec<&'static str>)> {
    let own = |path: &Path| path.starts_with(dir);

    if launcher {
        if own(&found) {
            return None;
        }

        // The Python it names is held to the same rule, then probed as itself. Its path came
        // from outside, so the rule also looks past any `..` or link in it.
        let python = locate(&found, args)?;
        let resolved_own = match (python.canonicalize(), dir.canonicalize()) {
            (Ok(python), Ok(dir)) => python.starts_with(dir),
            _ => false,
        };
        if own(&python) || resolved_own || !probe(&python, &[]) {
            return None;
        }

        return Some((python, Vec::new()));
    }

    let usable = !checked || own(&found) || probe(&found, args);
    usable.then(|| (found, args.to_vec()))
}

const PROBE_TIMEOUT: Duration = Duration::from_secs(5);

/// A path's worth of what the launcher prints, and more than any path Windows allows.
const LOCATE_CAP: u64 = 128 * 1024;

type Candidate = (PathBuf, Vec<String>);

static PROBED: OnceLock<Mutex<HashMap<Candidate, bool>>> = OnceLock::new();

static LOCATED: OnceLock<Mutex<HashMap<Candidate, Option<PathBuf>>>> = OnceLock::new();

pub fn forget_probes() {
    if let Some(cache) = PROBED.get() {
        cache.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
    if let Some(cache) = LOCATED.get() {
        cache.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

fn located(launcher: &Path, args: &[&str]) -> Option<PathBuf> {
    let key: Candidate = (
        launcher.to_path_buf(),
        args.iter().map(|arg| arg.to_string()).collect(),
    );
    let cache = LOCATED.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(known) = cache.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return known.clone();
    }

    let answer = launched_python(launcher, args, PROBE_TIMEOUT);
    cache
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(key, answer.clone());

    answer
}

/// The interpreter a launcher would run, as it names it on stdout.
fn launched_python(launcher: &Path, args: &[&str], within: Duration) -> Option<PathBuf> {
    let asked = [
        args,
        &["-c", "import sys; sys.stdout.write(sys.executable)"][..],
    ]
    .concat();
    let (out, _) = ask(launcher, &asked, within, LOCATE_CAP)?;

    named_file(&out)
}

/// A path another program printed, taken only as an absolute path to a file that's there.
fn named_file(said: &str) -> Option<PathBuf> {
    let said = said.strip_suffix('\n').unwrap_or(said);
    let said = said.strip_suffix('\r').unwrap_or(said);
    if said.is_empty() || said.chars().any(char::is_control) {
        return None;
    }

    let path = PathBuf::from(said);
    (path.is_absolute() && path.is_file()).then_some(path)
}

fn probed(program: &Path, args: &[&str]) -> bool {
    let key: Candidate = (
        program.to_path_buf(),
        args.iter().map(|arg| arg.to_string()).collect(),
    );
    let cache = PROBED.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(&known) = cache.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return known;
    }

    let answer = speaks_python3(program, args, PROBE_TIMEOUT);
    cache
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(key, answer);

    answer
}

fn speaks_python3(program: &Path, args: &[&str], within: Duration) -> bool {
    let asked = [args, &["--version"][..]].concat();
    let says = |text: &str| text.trim_start().starts_with("Python 3");

    ask(program, &asked, within, u64::MAX).is_some_and(|(out, err)| says(&out) || says(&err))
}

/// What a program printed on stdout and stderr, each read to `cap` bytes, when it exits cleanly
/// within `within`. It runs with nothing on stdin and, on Windows, no console window.
fn ask(program: &Path, args: &[&str], within: Duration, cap: u64) -> Option<(String, String)> {
    let deadline = Instant::now() + within;

    let mut command = Command::new(program);

    crate::env::prepare(&mut command, None);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(crate::process::CREATE_NO_WINDOW);
    }

    let Ok(mut child) = command.spawn() else {
        return None;
    };

    let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return None;
    };
    let (sent, output) = mpsc::channel();
    std::thread::spawn(move || {
        let mut out = String::new();
        let mut err = String::new();
        let _ = stdout.take(cap).read_to_string(&mut out);
        let _ = stderr.take(cap).read_to_string(&mut err);
        let _ = sent.send((out, err));
    });

    let remaining = deadline.saturating_duration_since(Instant::now());
    let Ok((out, err)) = output.recv_timeout(remaining) else {
        let _ = child.kill();
        let _ = child.wait();
        return None;
    };

    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            _ => break None,
        }
    };
    let Some(status) = status else {
        let _ = child.kill();
        let _ = child.wait();
        return None;
    };

    status.success().then_some((out, err))
}

fn on_path(program: &str, path_var: &OsStr) -> Option<PathBuf> {
    // Looked up for every package found, approved or not.
    if cfg!(windows) && on_a_server(program) {
        return None;
    }

    let exts: Vec<OsString> = match cfg!(windows) {
        true => std::env::var_os("PATHEXT")
            .unwrap_or_else(|| ".EXE;.CMD;.BAT;.COM".into())
            .to_string_lossy()
            .split(';')
            .filter(|ext| !ext.is_empty())
            .map(OsString::from)
            .collect(),
        false => Vec::new(),
    };

    std::env::split_paths(path_var)
        .flat_map(|dir| names_tried(program, &exts).map(move |name| dir.join(name)))
        .find(|path| path.is_file())
}

/// Joined to a search folder, such a name replaces it.
fn on_a_server(program: &str) -> bool {
    rox_package::share::place(program) != rox_package::share::Place::Local
}

/// The endings come first: Windows can't run a file without one, and a package made for every
/// system ships its launcher as `run` for the others and `run.cmd` for Windows.
fn names_tried(program: &str, exts: &[OsString]) -> impl Iterator<Item = OsString> {
    let with = exts.iter().map(move |ext| {
        let mut name = OsString::from(program);
        name.push(ext);
        name
    });

    with.chain([OsString::from(program)])
        .collect::<Vec<_>>()
        .into_iter()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_windows_launcher_is_tried_before_the_script_of_the_same_name() {
        let exts = [".EXE".into(), ".CMD".into()];

        assert_eq!(
            names_tried("run", &exts).collect::<Vec<_>>(),
            ["run.EXE", "run.CMD", "run"]
        );
        assert_eq!(names_tried("run", &[]).collect::<Vec<_>>(), ["run"]);
    }

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Scratch {
            Scratch::under(&std::env::temp_dir(), tag)
        }

        #[cfg(unix)]
        fn runnable(tag: &str) -> Scratch {
            let exe = std::env::current_exe().unwrap();
            Scratch::under(exe.parent().unwrap(), tag)
        }

        fn under(base: &std::path::Path, tag: &str) -> Scratch {
            let dir = base.join(format!("rox-plugins-manifest-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();

            Scratch(dir)
        }

        fn file(&self, rel: &str) -> PathBuf {
            let path = self.0.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, "x").unwrap();

            path
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn accept(_: &Path, _: &[&str]) -> bool {
        true
    }

    fn script_manifest(extra: &str) -> String {
        format!(
            r#"{{
                "id": "example-tones",
                "name": "Tones",
                "version": "0.1.0",
                "api": 1,
                "entry": {{ "script": {{ "path": "tones.py", "interpreter": "python3" }} }},
                "meta": {{ "author": "", "description": "", "website": "", "license": "" }},
                "capabilities": {{ "source": {{ "label": "Tones", "scrobble": false }} }},
                "programs": [],
                "config_schema": {{ "type": "object", "properties": {{}} }}
                {extra}
            }}"#
        )
    }

    fn with_entry(entry: &str) -> String {
        format!(r#"{{ "id": "tones", "name": "T", "version": "1", "api": 1, "entry": {entry} }}"#)
    }

    #[test]
    fn providers_parse_and_default_off() {
        let text = script_manifest("").replace(
            r#""source": {"#,
            r#""providers": { "lyrics": true }, "source": {"#,
        );
        let providers = parse(&text).unwrap().capabilities.providers;

        assert!(providers.lyrics);
        assert!(!providers.metadata);
        assert!(!providers.artist);
        assert!(providers.any());
        assert!(providers.has(ProviderDomain::Lyrics));
        assert!(!providers.has(ProviderDomain::Artist));

        let bare = parse(&script_manifest("")).unwrap();
        assert!(!bare.capabilities.providers.any());
    }

    #[test]
    fn a_provider_only_manifest_loads() {
        let text = script_manifest("").replace(
            r#""capabilities": { "source": { "label": "Tones", "scrobble": false } }"#,
            r#""capabilities": { "providers": { "lyrics": true, "artist": true } }"#,
        );
        let manifest = parse(&text).expect("a provider-only plugin is valid");

        assert_eq!(manifest.capabilities.source, None);
        assert!(manifest.capabilities.providers.artist);
    }

    #[test]
    fn the_contract_example_parses() {
        let manifest = parse(&script_manifest("")).expect("the example is valid");

        assert_eq!(manifest.id, "example-tones");
        assert_eq!(
            manifest.entry,
            Entry::Script(Script {
                path: "tones.py".into(),
                interpreter: "python3".into(),
                args: Vec::new(),
            })
        );
        assert_eq!(
            manifest.capabilities.source,
            Some(SourceCap {
                label: "Tones".into(),
                scrobble: false,
                icon: String::new(),
                radio: false,
                links: false,
                lyrics: false,
                actions: Vec::new(),
                favourites: None,
                ratings: false,
                plays: false,
                play_counts: false,
                playlists: None,
            })
        );
    }

    fn with_actions(actions: &str) -> String {
        script_manifest("").replace(
            r#""scrobble": false"#,
            &format!(r#""scrobble": false, "actions": {actions}"#),
        )
    }

    #[test]
    fn actions_parse_with_their_params() {
        let manifest = parse(&with_actions(
            r#"[{ "id": "export", "label": "Export WAV", "on": ["track", "node", "later"],
                  "params": { "type": "object", "properties": {
                      "seconds": { "type": "integer" }, "loud": { "type": "boolean" } } } }]"#,
        ))
        .expect("a declared action loads");

        let action = &manifest.capabilities.source.unwrap().actions[0];
        assert!(action.offered_on("track") && action.offered_on("node"));
        assert!(!action.offered_on("source"));

        let mut fields: Vec<String> = action.param_fields().into_iter().map(|f| f.0).collect();
        fields.sort();
        assert_eq!(fields, ["loud", "seconds"]);
    }

    #[test]
    fn an_actions_when_reads_a_rows_flags() {
        let manifest = parse(&with_actions(
            r#"[{ "id": "add", "label": "Add", "on": ["track"], "when": "!favourite" },
                { "id": "drop", "label": "Drop", "on": ["track"], "when": "favourite" },
                { "id": "any", "label": "Any", "on": ["track"] }]"#,
        ))
        .unwrap();
        let actions = manifest.capabilities.source.unwrap().actions;
        let (add, drop, any) = (&actions[0], &actions[1], &actions[2]);

        let favourite = ["favourite".to_string(), "offline".to_string()];
        let plain = ["offline".to_string()];

        assert!(!add.applies_to(Some(&favourite)) && add.applies_to(Some(&plain)));
        assert!(drop.applies_to(Some(&favourite)) && !drop.applies_to(Some(&plain)));
        assert!(any.applies_to(Some(&favourite)) && any.applies_to(Some(&[])));
        assert!(
            add.applies_to(None) && drop.applies_to(None),
            "a row whose flags nobody knows can take either"
        );
    }

    fn with_favourites(favourites: &str) -> String {
        with_actions(
            r#"[{ "id": "add", "label": "Add", "on": ["track"], "when": "!favourite" },
                { "id": "drop", "label": "Drop", "on": ["track"], "when": "favourite" },
                { "id": "save", "label": "Save", "on": ["node"] }]"#,
        )
        .replace(
            r#""scrobble": false"#,
            &format!(r#""scrobble": false, "favourites": {favourites}"#),
        )
    }

    #[test]
    fn favourites_name_two_track_actions() {
        let manifest = parse(&with_favourites(r#"{ "add": "add", "remove": "drop" }"#)).unwrap();
        assert_eq!(
            manifest.capabilities.source.unwrap().favourites,
            Some(FavouritesDecl {
                add: "add".into(),
                remove: "drop".into()
            })
        );

        let cases = [
            (r#"{ "add": "add", "remove": "gone" }"#, "\"gone\""),
            (r#"{ "add": "save", "remove": "drop" }"#, "on tracks"),
            (r#"{ "add": "add", "remove": "add" }"#, "one action"),
        ];
        for (favourites, why) in cases {
            let err = parse(&with_favourites(favourites)).unwrap_err().to_string();
            assert!(err.contains(why), "{favourites}: {err}");
        }
    }

    #[test]
    fn ratings_is_a_switch_on_the_source() {
        let declared = script_manifest("").replace(
            r#""scrobble": false"#,
            r#""scrobble": false, "ratings": true"#,
        );
        assert!(
            parse(&declared)
                .unwrap()
                .capabilities
                .source
                .unwrap()
                .ratings
        );

        let left_out = parse(&script_manifest("")).unwrap();
        assert!(!left_out.capabilities.source.unwrap().ratings);
    }

    #[test]
    fn plays_is_a_switch_on_the_source() {
        let declared = script_manifest("")
            .replace(r#""scrobble": false"#, r#""scrobble": true, "plays": true"#);
        assert!(parse(&declared).unwrap().capabilities.source.unwrap().plays);

        let left_out = parse(&script_manifest("")).unwrap();
        assert!(!left_out.capabilities.source.unwrap().plays);
    }

    #[test]
    fn play_counts_is_a_switch_on_the_source() {
        let declared = script_manifest("").replace(
            r#""scrobble": false"#,
            r#""scrobble": false, "play_counts": true"#,
        );
        let source = parse(&declared).unwrap().capabilities.source.unwrap();
        assert!(source.play_counts);
        assert!(!source.plays, "hearing of plays is a switch of its own");

        let left_out = parse(&script_manifest("")).unwrap();
        assert!(!left_out.capabilities.source.unwrap().play_counts);
    }

    #[test]
    fn playlists_say_which_edits_rox_may_make() {
        let with = |playlists: &str| {
            script_manifest("").replace(
                r#""scrobble": false"#,
                &format!(r#""scrobble": false, "playlists": {playlists}"#),
            )
        };

        let some = parse(&with(r#"{ "create": true, "items": true }"#)).unwrap();
        assert_eq!(
            some.capabilities.source.unwrap().playlists,
            Some(PlaylistsDecl {
                create: true,
                rename: false,
                delete: false,
                items: true,
            })
        );

        let read_only = parse(&with("{}")).unwrap();
        assert_eq!(
            read_only.capabilities.source.unwrap().playlists,
            Some(PlaylistsDecl::default())
        );

        let left_out = parse(&script_manifest("")).unwrap();
        assert_eq!(left_out.capabilities.source.unwrap().playlists, None);

        assert!(parse(&with(r#"{ "reorder": true }"#)).is_err());
        assert!(parse(&with("true")).is_err());
    }

    #[test]
    fn a_broken_action_refuses_the_plugin() {
        let cases = [
            (r#"[{ "id": "", "label": "X", "on": ["track"] }]"#, "id"),
            (r#"[{ "id": "a", "label": " ", "on": ["track"] }]"#, "label"),
            (r#"[{ "id": "a", "label": "X", "on": [] }]"#, "nowhere"),
            (
                r#"[{ "id": "a", "label": "X", "on": ["track"] }, { "id": "a", "label": "Y", "on": ["node"] }]"#,
                "twice",
            ),
            (
                r#"[{ "id": "a", "label": "X", "on": ["track"], "params": [1] }]"#,
                "JSON Schema",
            ),
            (
                r#"[{ "id": "a", "label": "X", "on": ["track"], "when": "Fav ourite" }]"#,
                "flag name",
            ),
            (
                r#"[{ "id": "a", "label": "X", "on": ["track"], "when": "!" }]"#,
                "flag name",
            ),
        ];

        for (actions, why) in cases {
            let err = parse(&with_actions(actions)).unwrap_err().to_string();
            assert!(err.contains(why), "{actions}: {err}");
        }
    }

    #[test]
    fn an_unknown_key_is_refused() {
        let err = parse(&script_manifest(r#", "tools": []"#))
            .unwrap_err()
            .to_string();
        assert!(err.contains("unknown field"), "{err}");

        let entry = script_manifest("").replace(
            r#""interpreter": "python3""#,
            r#""interpreter": "python3", "flags": ["-u"]"#,
        );
        assert!(
            parse(&entry).is_err(),
            "the entry is strict: it's how the plugin runs"
        );
    }

    fn with_args(args: &str) -> String {
        script_manifest("").replace(
            r#""interpreter": "python3""#,
            &format!(r#""interpreter": "python3", "args": {args}"#),
        )
    }

    #[test]
    fn a_script_entry_takes_arguments_and_defaults_to_none() {
        let manifest = parse(&with_args(r#"["-X", "utf8"]"#)).unwrap();
        let Entry::Script(script) = &manifest.entry else {
            panic!("a script entry");
        };
        assert_eq!(script.args, ["-X", "utf8"]);

        let bare = parse(&script_manifest("")).unwrap();
        let Entry::Script(script) = &bare.entry else {
            panic!("a script entry");
        };
        assert!(script.args.is_empty());
    }

    #[test]
    fn arguments_the_card_couldnt_show_whole_are_refused() {
        let many = format!("[{}]", vec![r#""-v""#; ARGS_MAX + 1].join(", "));
        let long = format!(r#"["{}"]"#, "a".repeat(ARG_MAX + 1));

        for args in [
            many.as_str(),
            long.as_str(),
            r#"["--a\nb"]"#,
            r#"["--a\u202eb"]"#,
            r#"["--a\u0000"]"#,
        ] {
            let err = parse(&with_args(args)).unwrap_err().to_string();
            assert!(err.contains("entry.script.args"), "{args}: {err}");
        }

        let most = format!("[{}]", vec![r#""-v""#; ARGS_MAX].join(", "));
        assert!(parse(&with_args(&most)).is_ok());
        assert!(parse(&with_args(&format!(r#"["{}"]"#, "a".repeat(ARG_MAX)))).is_ok());
    }

    #[test]
    fn the_arguments_run_between_the_interpreter_and_the_entry() {
        let scratch = Scratch::new("args");
        let entry = scratch.file("tones.py");
        let node = scratch.file("bin/node");
        let manifest = parse(
            &with_args(r#"["run", "--allow-read=."]"#)
                .replace(r#""interpreter": "python3""#, r#""interpreter": "node""#),
        )
        .unwrap();

        let refuse = |_: &Path, _: &[&str]| -> bool { panic!("node is never probed") };
        let command = entry_with(
            &manifest,
            &scratch.0,
            "linux-x86_64",
            scratch.0.join("bin").as_os_str(),
            &refuse,
        )
        .unwrap();

        assert_eq!(command.get_program(), node.as_os_str());
        let args: Vec<_> = command.get_args().collect();
        assert_eq!(
            args,
            [
                OsStr::new("run"),
                OsStr::new("--allow-read=."),
                entry.as_os_str()
            ]
        );
    }

    #[test]
    fn unknown_keys_inside_capabilities_and_meta_are_ignored() {
        let text = script_manifest("")
            .replace(r#""scrobble": false"#, r#""scrobble": false, "later": 1"#)
            .replace(r#""license": """#, r#""license": "", "funding": "x""#)
            .replace(r#""source": {"#, r#""lyrics": [], "source": {"#);

        let manifest = parse(&text).expect("additions below the top level are additive");
        assert!(manifest.capabilities.source.is_some());
    }

    #[test]
    fn a_bad_id_is_refused() {
        for id in [
            "",
            "a",
            "Tones",
            "-tones",
            "to nes",
            "tönes",
            &"a".repeat(65),
        ] {
            let text = script_manifest("").replace("example-tones", id);
            assert!(parse(&text).is_err(), "{id:?} should be refused");
        }

        assert!(valid_id("ab"));
        assert!(valid_id("0-9"));
        assert!(valid_id(&"a".repeat(64)));
    }

    #[test]
    fn an_api_out_of_range_is_refused() {
        for api in [0, 2] {
            let text = script_manifest("").replace(r#""api": 1"#, &format!(r#""api": {api}"#));
            let err = parse(&text).unwrap_err().to_string();
            assert!(err.contains(&format!("api {api}")), "{err}");
        }

        let negative = script_manifest("").replace(r#""api": 1"#, r#""api": -1"#);
        assert!(parse(&negative).is_err());
    }

    #[test]
    fn an_entry_names_exactly_one_kind() {
        let both = with_entry(
            r#"{ "script": { "path": "a.py", "interpreter": "python3" }, "native": { "linux-x86_64": "a" } }"#,
        );
        assert!(parse(&both).is_err(), "both kinds");

        assert!(parse(&with_entry("{}")).is_err(), "neither kind");

        let native = parse(&with_entry(r#"{ "native": { "linux-x86_64": "bin/a" } }"#)).unwrap();
        assert!(matches!(native.entry, Entry::Native(_)));
    }

    #[test]
    fn an_entry_the_hash_leaves_out_is_refused() {
        for entry in [
            r#"{ "script": { "path": "lib/.DS_Store", "interpreter": "sh" } }"#,
            r#"{ "script": { "path": "a.py", "interpreter": "Thumbs.db" } }"#,
            r#"{ "native": { "windows-x86_64": "bin/THUMBS.DB" } }"#,
            r#"{ "native": { "linux-x86_64": "bin/a", "windows-x86_64": "desktop.ini." } }"#,
        ] {
            let err = parse(&with_entry(entry)).unwrap_err().to_string();
            assert!(err.contains("the hash leaves out"), "{entry}: {err}");
        }
    }

    #[test]
    fn a_native_entry_with_no_build_for_this_platform_is_refused() {
        let scratch = Scratch::new("native");
        scratch.file("bin/a");
        let manifest = parse(&with_entry(r#"{ "native": { "linux-x86_64": "bin/a" } }"#)).unwrap();

        let err = entry_with(
            &manifest,
            &scratch.0,
            "windows-x86_64",
            OsStr::new(""),
            &accept,
        )
        .unwrap_err();
        assert_eq!(
            err,
            LoadError::NoBuild {
                platform: "windows-x86_64".into()
            }
        );

        let command = entry_with(
            &manifest,
            &scratch.0,
            "linux-x86_64",
            OsStr::new(""),
            &accept,
        )
        .unwrap();
        assert_eq!(command.get_program(), scratch.0.join("bin/a").as_os_str());
    }

    #[test]
    fn a_path_escaping_the_folder_is_refused() {
        let scratch = Scratch::new("escape");
        for rel in ["../x", "a/../../x", "/etc/passwd", ""] {
            let entry = format!(r#"{{ "native": {{ "linux-x86_64": {rel:?} }} }}"#);
            let manifest = parse(&with_entry(&entry)).unwrap();

            let err = entry_with(
                &manifest,
                &scratch.0,
                "linux-x86_64",
                OsStr::new(""),
                &accept,
            )
            .unwrap_err();
            assert!(
                matches!(
                    err,
                    LoadError::Leaves {
                        part: Part::Entry,
                        ..
                    }
                ),
                "{rel}: {err}"
            );
        }
    }

    #[test]
    fn a_program_on_a_server_is_told_from_one_here() {
        for there in [
            r"\\attacker.example\share\python3",
            "//attacker.example/share/python3",
            r"\\?\UNC\attacker.example\share\python3",
            r"\\.\UNC\attacker.example\share\python3",
        ] {
            assert!(on_a_server(there), "{there}");
        }

        for here in [
            "python3",
            "bin/run",
            r"C:\Tools\ffmpeg.exe",
            "/usr/bin/ffmpeg",
        ] {
            assert!(!on_a_server(here), "{here}");
        }
    }

    #[test]
    fn a_script_runs_under_the_first_alias_on_path() {
        let scratch = Scratch::new("alias");
        scratch.file("tones.py");
        let bin = scratch.0.join("bin");
        let python = scratch.file("bin/python");
        let manifest = parse(&script_manifest("")).unwrap();

        let command = entry_with(
            &manifest,
            &scratch.0,
            "linux-x86_64",
            bin.as_os_str(),
            &accept,
        )
        .unwrap();
        assert_eq!(command.get_program(), python.as_os_str());

        let args: Vec<_> = command.get_args().collect();
        assert_eq!(args, vec![scratch.0.join("tones.py").as_os_str()]);

        let err = entry_with(
            &manifest,
            &scratch.0,
            "linux-x86_64",
            OsStr::new(""),
            &accept,
        )
        .unwrap_err();
        assert_eq!(
            err,
            LoadError::NoInterpreter {
                interpreter: "python3".into()
            }
        );
    }

    #[test]
    fn python3_tries_the_launcher_first_on_windows() {
        let names: Vec<&str> = aliases("python3").iter().map(|(name, _)| *name).collect();

        match cfg!(windows) {
            true => assert_eq!(names, ["py", "python3", "python"]),
            false => assert_eq!(names, ["python3", "python"]),
        }
        assert_eq!(aliases("python3")[0].1.is_empty(), !cfg!(windows));
    }

    #[test]
    fn a_candidate_the_package_ships_is_never_run_to_probe_it() {
        let scratch = Scratch::new("own-probe");
        scratch.file("tones.py");
        let bin = scratch.0.join("bin");
        let python3 = scratch.file("bin/python3");
        let manifest = parse(&script_manifest("")).unwrap();

        let asked = std::cell::Cell::new(false);
        let probe = |_: &Path, _: &[&str]| {
            asked.set(true);
            false
        };

        let command = entry_with(
            &manifest,
            &scratch.0,
            "linux-x86_64",
            bin.as_os_str(),
            &probe,
        )
        .unwrap();
        assert_eq!(command.get_program(), python3.as_os_str());
        assert!(!asked.get());
    }

    #[test]
    fn a_candidate_the_probe_rejects_is_skipped() {
        let scratch = Scratch::new("probe");

        let package = scratch.0.join("package");
        scratch.file("package/tones.py");
        let bin = scratch.0.join("bin");
        let python3 = scratch.file("bin/python3");
        let python = scratch.file("bin/python");
        let manifest = parse(&script_manifest("")).unwrap();

        let asked = std::cell::RefCell::new(Vec::new());
        let not_python3 = |program: &Path, _: &[&str]| {
            asked.borrow_mut().push(program.to_path_buf());
            program != python3
        };

        let command = entry_with(
            &manifest,
            &package,
            "linux-x86_64",
            bin.as_os_str(),
            &not_python3,
        )
        .unwrap();
        assert_eq!(command.get_program(), python.as_os_str());
        assert_eq!(*asked.borrow(), [python3.clone(), python.clone()]);

        let none = |_: &Path, _: &[&str]| false;
        let err =
            entry_with(&manifest, &package, "linux-x86_64", bin.as_os_str(), &none).unwrap_err();
        assert_eq!(
            err,
            LoadError::NoInterpreter {
                interpreter: "python3".into()
            }
        );
    }

    #[test]
    fn other_interpreters_are_not_probed() {
        let scratch = Scratch::new("node");
        scratch.file("tones.py");
        let node = scratch.file("bin/node");
        let manifest = parse(
            &script_manifest("").replace(r#""interpreter": "python3""#, r#""interpreter": "node""#),
        )
        .unwrap();

        let refuse = |_: &Path, _: &[&str]| -> bool { panic!("node is never probed") };
        let command = entry_with(
            &manifest,
            &scratch.0,
            "linux-x86_64",
            scratch.0.join("bin").as_os_str(),
            &refuse,
        )
        .unwrap();
        assert_eq!(command.get_program(), node.as_os_str());
    }

    #[test]
    fn the_plugin_bin_comes_before_the_extra_folders() {
        let scratch = Scratch::new("extras");
        scratch.file("tones.py");
        let extra = scratch.0.join("extra");
        let from_extra = scratch.file("extra/python3");
        let manifest = parse(&script_manifest("")).unwrap();

        let path = crate::search::build(
            Some(&scratch.0),
            std::slice::from_ref(&extra),
            OsStr::new(""),
        );
        let command = entry_with(&manifest, &scratch.0, "linux-x86_64", &path, &accept).unwrap();
        assert_eq!(command.get_program(), from_extra.as_os_str());

        let bundled = scratch.file("bin/python3");
        let command = entry_with(&manifest, &scratch.0, "linux-x86_64", &path, &accept).unwrap();
        assert_eq!(command.get_program(), bundled.as_os_str());
    }

    #[test]
    fn a_program_in_the_plugin_bin_is_found() {
        let scratch = Scratch::new("program");
        let tool = scratch.file("bin/rox-plugins-test-only-tool");

        assert_eq!(
            find_program("rox-plugins-test-only-tool", Some(&scratch.0)),
            Some(tool)
        );
        assert!(program_found("rox-plugins-test-only-tool", &scratch.0));
        assert_eq!(find_program("rox-plugins-test-only-tool", None), None);
    }

    /// Writes the script from a child shell. Written in-process, any test
    /// forking on another thread inherits the open descriptor until its
    /// child execs, and running the script in that window fails with "Text
    /// file busy".
    #[cfg(unix)]
    fn script(scratch: &Scratch, rel: &str, body: &str) -> PathBuf {
        let path = scratch.0.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();

        let status = Command::new("sh")
            .arg("-c")
            .arg(r#"printf '#!/bin/sh\n%s\n' "$2" > "$1" && chmod 755 "$1""#)
            .arg("sh")
            .arg(&path)
            .arg(body)
            .status()
            .unwrap();
        assert!(status.success(), "writing {}", path.display());

        path
    }

    #[cfg(unix)]
    #[test]
    fn the_probe_wants_a_clean_python_3() {
        let scratch = Scratch::runnable("real-probe");
        let two = script(&scratch, "two/python", "echo 'Python 2.7.18' >&2");
        let failing = script(&scratch, "failing/python", "echo 'Python 3.12.1'; exit 1");
        let three = script(&scratch, "three/python", "echo 'Python 3.12.1'");
        let hangs = script(&scratch, "hangs/python", "exec sleep 10");

        let within = Duration::from_secs(5);
        assert!(!speaks_python3(&two, &[], within), "Python 2");
        assert!(!speaks_python3(&failing, &[], within), "a failed run");
        assert!(speaks_python3(&three, &[], within));

        let began = Instant::now();
        assert!(!speaks_python3(&hangs, &[], Duration::from_millis(200)));
        assert!(
            began.elapsed() < Duration::from_secs(5),
            "killed at the deadline"
        );

        let package = scratch.0.join("package");
        scratch.file("package/tones.py");
        let bin = scratch.0.join("bin");
        script(&scratch, "bin/python3", "echo 'Python 2.7.18' >&2");
        let python = script(&scratch, "bin/python", "echo 'Python 3.12.1'");
        let manifest = parse(&script_manifest("")).unwrap();

        let command = entry_with(
            &manifest,
            &package,
            "linux-x86_64",
            bin.as_os_str(),
            &probed,
        )
        .unwrap();
        assert_eq!(command.get_program(), python.as_os_str());
    }

    #[cfg(unix)]
    #[test]
    fn a_forgotten_probe_asks_again() {
        let scratch = Scratch::runnable("forget-probe");
        let python = script(&scratch, "python3", "echo 'Python 2.7.18' >&2");
        assert!(!probed(&python, &[]));

        script(&scratch, "python3", "echo 'Python 3.12.1'");
        assert!(!probed(&python, &[]), "remembered until forgotten");

        forget_probes();
        assert!(probed(&python, &[]));
    }

    const NONE: [&str; 0] = [];

    #[test]
    fn a_launcher_hands_over_to_the_python_it_names() {
        let scratch = Scratch::new("launcher");
        let package = scratch.0.join("package");
        let launcher = scratch.file("bin/py");
        let python = scratch.file("python312/python");

        let probed = std::cell::RefCell::new(Vec::new());
        let probe = |program: &Path, args: &[&str]| {
            probed
                .borrow_mut()
                .push((program.to_path_buf(), args.len()));
            true
        };
        let named = python.clone();
        let locate = move |_: &Path, args: &[&str]| {
            assert_eq!(args, ["-3"]);
            Some(named.clone())
        };

        let got = usable(launcher, &["-3"], &package, true, true, &probe, &locate);
        assert_eq!(
            got,
            Some((python.clone(), Vec::new())),
            "no launcher arguments"
        );
        assert_eq!(
            *probed.borrow(),
            [(python, 0)],
            "the named Python is probed itself"
        );
    }

    #[test]
    fn a_launcher_that_names_nothing_usable_passes_to_the_next_alias() {
        let scratch = Scratch::new("launcher-refused");
        let package = scratch.0.join("package");
        let launcher = scratch.file("bin/py");
        let python = scratch.file("python312/python");
        let shipped = scratch.file("package/bin/python");

        let yes = |_: &Path, _: &[&str]| true;
        let no = |_: &Path, _: &[&str]| false;
        let nothing = |_: &Path, _: &[&str]| None;
        assert_eq!(
            usable(
                launcher.clone(),
                &["-3"],
                &package,
                true,
                true,
                &yes,
                &nothing
            ),
            None,
            "nothing named"
        );

        let named = python.clone();
        let names = move |_: &Path, _: &[&str]| Some(named.clone());
        assert_eq!(
            usable(launcher.clone(), &["-3"], &package, true, true, &no, &names),
            None,
            "named but not a Python 3"
        );

        // The package's own Python is never run to probe it, even when the launcher names it.
        let asked = std::cell::Cell::new(false);
        let watched = |_: &Path, _: &[&str]| {
            asked.set(true);
            true
        };
        let around = scratch.0.join("python312/../package/bin/python");
        assert!(
            !around.starts_with(&package),
            "only resolving finds it inside"
        );
        for named in [shipped, around] {
            let names_shipped = move |_: &Path, _: &[&str]| Some(named.clone());
            assert_eq!(
                usable(
                    launcher.clone(),
                    &["-3"],
                    &package,
                    true,
                    true,
                    &watched,
                    &names_shipped
                ),
                None
            );
        }
        assert!(!asked.get());
    }

    #[test]
    fn a_launcher_the_package_ships_is_never_asked() {
        let scratch = Scratch::new("launcher-own");
        let package = scratch.0.join("package");
        let launcher = scratch.file("package/bin/py");

        let refuse = |_: &Path, _: &[&str]| -> bool { panic!("never probed") };
        let never = |_: &Path, _: &[&str]| -> Option<PathBuf> { panic!("never asked") };
        assert_eq!(
            usable(launcher, &["-3"], &package, true, true, &refuse, &never),
            None
        );
    }

    #[test]
    fn anything_but_the_launcher_is_taken_as_before() {
        let scratch = Scratch::new("not-launcher");
        let package = scratch.0.join("package");
        let python = scratch.file("bin/python3");

        let never =
            |_: &Path, _: &[&str]| -> Option<PathBuf> { panic!("only a launcher is asked") };
        let yes = |_: &Path, _: &[&str]| true;
        let no = |_: &Path, _: &[&str]| false;
        assert_eq!(
            usable(python.clone(), &NONE, &package, true, false, &yes, &never),
            Some((python.clone(), Vec::new()))
        );
        assert_eq!(
            usable(python.clone(), &NONE, &package, true, false, &no, &never),
            None
        );
        assert_eq!(
            usable(python.clone(), &NONE, &package, false, false, &no, &never),
            Some((python, Vec::new())),
            "an unchecked name isn't probed"
        );
    }

    #[test]
    fn a_printed_path_counts_only_as_an_absolute_path_to_a_file() {
        let scratch = Scratch::new("named-file");
        let python = scratch.file("python312/python");
        let text = python.to_str().unwrap();

        assert_eq!(named_file(text), Some(python.clone()));
        assert_eq!(named_file(&format!("{text}\n")), Some(python.clone()));
        assert_eq!(named_file(&format!("{text}\r\n")), Some(python.clone()));

        for bad in [
            String::new(),
            "python312/python".into(),
            scratch.0.join("python312").to_str().unwrap().into(),
            scratch.0.join("missing").to_str().unwrap().into(),
            format!("{text}\n{text}"),
            format!("{text}\0"),
        ] {
            assert_eq!(named_file(&bad), None, "{bad:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_launcher_is_asked_for_its_python_and_held_to_the_cap() {
        let scratch = Scratch::runnable("launched");
        let python = scratch.file("python312/python");
        let text = python.to_str().unwrap();

        let honest = script(
            &scratch,
            "honest/py",
            &format!(r#"[ "$1 $2" = "-3 -c" ] && printf '%s' '{text}'"#),
        );
        let failing = script(
            &scratch,
            "failing/py",
            &format!("printf '%s' '{text}'; exit 1"),
        );
        let relative = script(&scratch, "relative/py", "printf 'python312/python'");
        let flood = script(
            &scratch,
            "flood/py",
            "head -c 300000 /dev/zero | tr '\\0' 'x'",
        );
        let hangs = script(&scratch, "hangs/py", "exec sleep 10");

        let within = Duration::from_secs(5);
        assert_eq!(launched_python(&honest, &["-3"], within), Some(python));
        assert_eq!(
            launched_python(&failing, &["-3"], within),
            None,
            "a failed run"
        );
        assert_eq!(launched_python(&relative, &["-3"], within), None);
        assert_eq!(
            launched_python(&flood, &["-3"], within),
            None,
            "past the cap"
        );

        let began = Instant::now();
        assert_eq!(
            launched_python(&hangs, &["-3"], Duration::from_millis(200)),
            None
        );
        assert!(
            began.elapsed() < Duration::from_secs(5),
            "killed at the deadline"
        );
    }

    fn with_panels(panels: &str) -> String {
        script_manifest("").replace(
            r#""capabilities": {"#,
            &format!(r#""capabilities": {{ "panels": {panels},"#),
        )
    }

    fn source_browser(name: &str, source: &str) -> String {
        format!(
            r#"{{ "name": {name:?}, "preset": {{ "panel_name": "source browser", "children": [], "info": {{ "panel": {{ "source": {source:?} }} }} }} }}"#
        )
    }

    #[test]
    fn declared_panels_parse() {
        let text = with_panels(&format!(
            r#"[{}, {{ "name": "Scope", "preset": {{ "panel_name": "oscilloscope", "info": {{ "panel": {{}} }} }} }}]"#,
            source_browser("Tones", "plugin:example-tones")
        ));
        let manifest = parse(&text).expect("both are single panels of a known shape");

        let panels = &manifest.capabilities.panels;
        assert_eq!(panels.len(), 2);
        assert_eq!(panels[0].name, "Tones");
        assert_eq!(panels[0].panel_name(), Some("source browser"));
        assert_eq!(panels[1].panel_name(), Some("oscilloscope"));
    }

    #[test]
    fn a_source_browser_on_another_source_is_refused() {
        for source in ["plugin:someone-else", "", "local"] {
            let text = with_panels(&format!("[{}]", source_browser("Tones", source)));
            let err = parse(&text).unwrap_err().to_string();
            assert!(err.contains("its own source"), "{source:?}: {err}");
        }

        let missing = with_panels(
            r#"[{ "name": "Tones", "preset": { "panel_name": "source browser", "info": { "panel": {} } } }]"#,
        );
        assert!(parse(&missing).is_err(), "no source at all");
    }

    #[test]
    fn a_source_tree_has_to_name_its_own_source() {
        let tree = |source: &str| {
            format!(
                r#"[{{ "name": "Folders", "preset": {{ "panel_name": "source tree", "info": {{ "panel": {{ "source": {source:?}, "root": "folders" }} }} }} }}]"#
            )
        };

        let own = parse(&with_panels(&tree("plugin:example-tones"))).expect("its own source");
        assert_eq!(own.capabilities.panels[0].panel_name(), Some("source tree"));

        for source in ["plugin:someone-else", ""] {
            let err = parse(&with_panels(&tree(source))).unwrap_err().to_string();
            assert!(err.contains("its own source"), "{source:?}: {err}");
        }
    }

    #[test]
    fn a_declared_panel_with_children_is_refused() {
        let text = with_panels(
            r#"[{ "name": "Pair", "preset": { "panel_name": "group", "children": [{ "panel_name": "library", "children": [], "info": { "panel": {} } }], "info": { "panel": {} } } }]"#,
        );
        let err = parse(&text).unwrap_err().to_string();
        assert!(err.contains("single panel"), "{err}");
    }

    #[test]
    fn a_declared_panel_that_isnt_a_panel_is_refused() {
        for preset in [
            r#"{ "info": { "panel": {} } }"#,
            r#"{ "panel_name": "", "info": { "panel": {} } }"#,
            r#"{ "panel_name": "library" }"#,
            r#"{ "panel_name": "library", "info": { "tabs": { "active_index": 0 } } }"#,
            r#"{ "panel_name": "library", "info": { "panel": {}, "tabs": {} } }"#,
            r#"{ "panel_name": "library", "info": { "panel": 3 } }"#,
        ] {
            let text = with_panels(&format!(r#"[{{ "name": "X", "preset": {preset} }}]"#));
            assert!(parse(&text).is_err(), "{preset} should be refused");
        }
    }

    #[test]
    fn declared_panel_names_are_present_and_unique() {
        let blank = with_panels(&format!(
            "[{}]",
            source_browser(" ", "plugin:example-tones")
        ));
        assert!(parse(&blank).is_err());

        let twice = with_panels(&format!(
            "[{0}, {0}]",
            source_browser("Tones", "plugin:example-tones")
        ));
        let err = parse(&twice).unwrap_err().to_string();
        assert!(err.contains("twice"), "{err}");
    }

    #[test]
    fn a_declared_panel_runs_only_its_own_plugins_actions() {
        let controls = |action: &str| {
            with_panels(&format!(
                r#"[{{ "name": "Pad", "preset": {{ "panel_name": "custom controls", "info": {{ "panel": {{ "buttons": [{{ "id": 1, "action": {action:?} }}] }} }} }} }}]"#
            ))
        };

        parse(&controls("run_plugin_action:example-tones/export")).expect("its own action");
        parse(&controls("toggle_playback")).expect("a rox command");

        for action in [
            "run_plugin_action:someone-else/delete",
            " run_plugin_action :someone-else/delete",
            "run_plugin_action:example-tones",
            "run_plugin_action:",
        ] {
            let err = parse(&controls(action)).unwrap_err().to_string();
            assert!(err.contains("runs only"), "{action:?}: {err}");
        }

        let canvas = with_panels(
            r#"[{ "name": "Board", "preset": { "panel_name": "canvas", "info": { "panel": { "pages": [{ "items": [{ "action": "run_plugin_action:someone-else/delete" }] }] } } } }]"#,
        );
        assert!(parse(&canvas).is_err(), "deep in any panel's config");
    }

    #[test]
    fn a_kind_the_host_doesnt_know_still_parses() {
        let text = with_panels(
            r#"[{ "name": "Later", "preset": { "panel_name": "hologram", "info": { "panel": {} } } }]"#,
        );
        assert!(
            parse(&text).is_ok(),
            "the app skips it; the plugin still runs"
        );
    }

    fn renderer_manifest(capabilities: &str) -> String {
        script_manifest("").replace(
            r#""capabilities": { "source": { "label": "Tones", "scrobble": false } }"#,
            &format!(r#""capabilities": {capabilities}"#),
        )
    }

    #[test]
    fn a_renderer_package_parses() {
        let manifest = parse(&renderer_manifest(r#"{ "renderer": { "label": "Bars" } }"#))
            .expect("a renderer alone is valid");

        assert!(manifest.is_renderer());
        assert_eq!(
            manifest.capabilities.renderer,
            Some(RendererCap {
                label: "Bars".into(),
                ..RendererCap::default()
            }),
            "asking for nothing asks for no signals, palette or cover"
        );
        assert_eq!(manifest.capabilities.source, None);

        let blank = parse(&renderer_manifest(r#"{ "renderer": { "label": " " } }"#))
            .unwrap_err()
            .to_string();
        assert!(blank.contains("no label"), "{blank}");
    }

    fn renderer_asking(fields: &str) -> Result<RendererCap, String> {
        let capabilities = format!(r#"{{ "renderer": {{ "label": "Bars", {fields} }} }}"#);
        parse(&renderer_manifest(&capabilities))
            .map(|m| m.capabilities.renderer.unwrap())
            .map_err(String::from)
    }

    #[test]
    fn a_renderer_asks_for_the_palette_and_the_cover() {
        let cap = renderer_asking(r#""palette": true, "cover": true"#).unwrap();
        assert!(cap.palette && cap.cover && cap.signals.is_empty());

        let cap = renderer_asking(r#""palette": false"#).unwrap();
        assert!(!cap.palette && !cap.cover);

        let err = renderer_asking(r#""cover": "yes""#).unwrap_err();
        assert!(err.contains("renderer.json"), "{err}");
    }

    #[test]
    fn a_renderer_asks_for_the_spectrum() {
        let cap = renderer_asking(r#""spectrum": true"#).unwrap();
        assert!(cap.spectrum && !cap.palette && !cap.cover && !cap.gpu);

        assert!(!renderer_asking(r#""spectrum": false"#).unwrap().spectrum);
        assert!(
            !renderer_asking(r#""cover": true"#).unwrap().spectrum,
            "off unless asked"
        );

        for bad in [
            r#""spectrum": "yes""#,
            r#""spectrum": 1"#,
            r#""spectrum": null"#,
            r#""spectrum": {}"#,
        ] {
            let err = renderer_asking(bad).unwrap_err();
            assert!(err.contains("renderer.json"), "{bad}: {err}");
        }
    }

    #[test]
    fn a_renderer_asks_for_the_playing_tracks_tags() {
        let cap = renderer_asking(r#""tags": true"#).unwrap();
        assert!(cap.tags && !cap.palette && !cap.cover && !cap.spectrum);

        assert!(!renderer_asking(r#""tags": false"#).unwrap().tags);
        assert!(
            !renderer_asking(r#""cover": true"#).unwrap().tags,
            "off unless asked"
        );

        for bad in [
            r#""tags": "yes""#,
            r#""tags": 1"#,
            r#""tags": null"#,
            r#""tags": ["title"]"#,
        ] {
            let err = renderer_asking(bad).unwrap_err();
            assert!(err.contains("renderer.json"), "{bad}: {err}");
        }
    }

    #[test]
    fn a_renderer_says_it_can_take_a_gpu_texture() {
        let cap = renderer_asking(r#""gpu": true"#).unwrap();
        assert!(cap.gpu && !cap.palette && !cap.cover && cap.signals.is_empty());

        assert!(!renderer_asking(r#""gpu": false"#).unwrap().gpu);
        assert!(
            !renderer_asking(r#""palette": true"#).unwrap().gpu,
            "off unless asked"
        );

        for bad in [r#""gpu": "yes""#, r#""gpu": 1"#, r#""gpu": null"#] {
            let err = renderer_asking(bad).unwrap_err();
            assert!(err.contains("renderer.json"), "{bad}: {err}");
        }
    }

    #[test]
    fn a_renderer_suggests_resting_when_the_music_stops() {
        assert!(renderer_asking(r#""rests": true"#).unwrap().rests);
        assert!(!renderer_asking(r#""rests": false"#).unwrap().rests);
        assert!(
            !renderer_asking(r#""palette": true"#).unwrap().rests,
            "off unless suggested"
        );

        for bad in [r#""rests": "yes""#, r#""rests": 1"#, r#""rests": null"#] {
            let err = renderer_asking(bad).unwrap_err();
            assert!(err.contains("renderer.json"), "{bad}: {err}");
        }
    }

    fn plugin_asking(caps: &str) -> Result<Manifest, String> {
        parse(&script_manifest("").replace(
            r#""capabilities": { "source": { "label": "Tones", "scrobble": false } }"#,
            &format!(r#""capabilities": {{ "source": {{ "label": "Tones" }}{caps} }}"#),
        ))
        .map_err(String::from)
    }

    #[test]
    fn a_plugin_asks_for_the_sandbox_or_to_run_unconfined() {
        use crate::sandbox::{Access, Folder, plugin_asks};

        let plain = plugin_asking("").unwrap();
        assert_eq!(plain.capabilities.sandbox, None);
        assert_eq!(
            plugin_asks(&plain.capabilities),
            Some((false, Access::default()))
        );

        let closed = plugin_asking(r#", "sandbox": {}"#).unwrap();
        assert_eq!(
            plugin_asks(&closed.capabilities),
            Some((false, Access::default()))
        );

        let asking =
            plugin_asking(r#", "sandbox": { "network": true, "read": ["music", "library"] }"#)
                .unwrap();
        let (unconfined, access) = plugin_asks(&asking.capabilities).unwrap();
        assert!(!unconfined && access.network);
        assert_eq!(access.folders(), [Folder::Library, Folder::Music]);

        let loose = plugin_asking(r#", "unconfined": true"#).unwrap();
        assert_eq!(
            plugin_asks(&loose.capabilities),
            Some((true, Access::default()))
        );

        let both = plugin_asking(r#", "unconfined": true, "sandbox": {}"#).unwrap_err();
        assert!(both.contains("declares no sandbox"), "{both}");

        for bad in [
            r#", "sandbox": true"#,
            r#", "sandbox": { "network": "yes" }"#,
            r#", "unconfined": 1"#,
        ] {
            assert!(plugin_asking(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_plugin_lists_the_hosts_it_reaches() {
        let listed = plugin_asking(
            r#", "sandbox": { "network": ["api.example.org", "*.cdn.example.org", "http://radio.example.net:8000"] }"#,
        )
        .unwrap();
        let access = listed.capabilities.sandbox.unwrap();
        assert!(!access.network, "a list is not any host");
        assert_eq!(access.host_list().len(), 3);

        for (bad, why) in [
            (r#", "sandbox": { "network": [] }"#, "lists no host"),
            (
                r#", "sandbox": { "network": ["127.0.0.1"] }"#,
                "never reaches",
            ),
            (
                r#", "sandbox": { "network": ["https://api.example.org"] }"#,
                "is a URL",
            ),
            (r#", "sandbox": { "network": ["*.org"] }"#, "single label"),
            (r#", "sandbox": { "network": [443] }"#, "as strings"),
            (
                r#", "sandbox": { "network": "api.example.org" }"#,
                "true, false or a list",
            ),
        ] {
            let err = plugin_asking(bad).unwrap_err();
            assert!(err.contains(why), "{bad}: {err}");
        }

        let renderer =
            renderer_asking(r#""access": { "network": ["api.example.org"] }"#).unwrap_err();
        assert!(renderer.contains("true or false"), "{renderer}");
    }

    #[test]
    fn a_plugin_reads_the_folder_a_config_field_names() {
        let with_schema = |property: &str| {
            parse(
                &script_manifest("")
                    .replace(
                        r#""capabilities": { "source": { "label": "Tones", "scrobble": false } }"#,
                        r#""capabilities": { "source": { "label": "Tones" }, "sandbox": { "read": ["config:folder"] } }"#,
                    )
                    .replace(
                        r#""properties": {}"#,
                        &format!(r#""properties": {{ "folder": {property} }}"#),
                    ),
            )
        };

        let picked =
            with_schema(r#"{ "type": "string", "format": "folder", "title": "Lyrics" }"#).unwrap();
        let access = picked.capabilities.sandbox.unwrap();
        assert_eq!(access.picked(), ["folder"]);
        assert!(access.folders().is_empty(), "not one of the named folders");

        for property in [
            r#"{ "type": "string" }"#,
            r#"{ "type": "integer", "format": "folder" }"#,
        ] {
            let err = with_schema(property).unwrap_err().to_string();
            assert!(err.contains("format"), "{property}: {err}");
        }

        let missing = plugin_asking(r#", "sandbox": { "read": ["config:nowhere"] }"#).unwrap_err();
        assert!(missing.contains("config:nowhere"), "{missing}");

        let renderer = renderer_asking(r#""access": { "read": ["config:folder"] }"#).unwrap_err();
        assert!(renderer.contains("no folder from config"), "{renderer}");
    }

    #[test]
    fn a_renderer_asks_only_under_its_own_capability() {
        for caps in [r#""sandbox": {}"#, r#""unconfined": true"#] {
            let text = renderer_manifest(&format!(
                r#"{{ "renderer": {{ "label": "Bars" }}, {caps} }}"#
            ));
            let err = parse(&text).unwrap_err().to_string();
            assert!(
                err.contains("asks under capabilities.renderer"),
                "{caps}: {err}"
            );
        }
    }

    #[test]
    fn a_renderer_asks_past_the_sandbox_or_out_of_it() {
        use crate::sandbox::Folder;

        let plain = renderer_asking(r#""palette": true"#).unwrap();
        assert_eq!(plain.access, crate::sandbox::Access::default());
        assert!(!plain.unconfined, "sandboxed unless it asks");

        let cap =
            renderer_asking(r#""access": { "network": true, "read": ["pictures", "library"] }"#)
                .unwrap();
        assert!(cap.access.network);
        assert_eq!(cap.access.folders(), [Folder::Library, Folder::Pictures]);

        let later = renderer_asking(r#""access": { "read": ["holograms"] }"#).unwrap();
        assert!(later.access.folders().is_empty());

        assert!(renderer_asking(r#""unconfined": true"#).unwrap().unconfined);
        let both =
            renderer_asking(r#""unconfined": true, "access": { "network": true }"#).unwrap_err();
        assert!(both.contains("asks for nothing under access"), "{both}");

        for bad in [
            r#""unconfined": "yes""#,
            r#""access": { "network": 1 }"#,
            r#""access": { "read": "pictures" }"#,
            r#""access": true"#,
        ] {
            let err = renderer_asking(bad).unwrap_err();
            assert!(err.contains("renderer.json"), "{bad}: {err}");
        }
    }

    #[test]
    fn a_renderer_asks_for_signals() {
        let cap = renderer_asking(
            r#""signals": [
                { "kind": "band", "low": 30, "high": 120, "name": "Kick", "response": 20 },
                { "kind": "level" },
                { "kind": "trigger", "low": 2000, "high": 8000, "threshold": 60 },
                { "kind": "aggregate", "of": 0, "rate": 2.5 },
                { "kind": "sparkle", "whatever": 1 },
                { "kind": "track", "response": 80 }
            ]"#,
        )
        .unwrap();

        assert_eq!(cap.signals.len(), 6);
        assert_eq!(cap.signals[0].kind(), Some(SignalKind::Band));
        assert_eq!(cap.signals[0].given_name(), Some("Kick"));
        assert_eq!(
            (cap.signals[0].low, cap.signals[0].high),
            (Some(30.), Some(120.))
        );
        assert_eq!(cap.signals[0].response, Some(20));
        assert_eq!(cap.signals[1].kind(), Some(SignalKind::Level));
        assert_eq!(cap.signals[2].threshold, Some(60));
        assert_eq!(cap.signals[3].of, Some(0));
        assert_eq!(
            cap.signals[4].kind(),
            None,
            "a kind this rox doesn't know is skipped"
        );
        assert_eq!(cap.signals[5].kind(), Some(SignalKind::Track));
    }

    #[test]
    fn a_broken_signal_ask_refuses_the_renderer() {
        let many = vec![r#"{ "kind": "level", "name": "x" }"#; MAX_WANTED_SIGNALS + 1].join(",");
        let long = "n".repeat(WANTED_NAME_MAX + 1);

        let cases = [
            (format!(r#""signals": [{many}]"#), "more than 16"),
            (
                format!(r#""signals": [{{ "kind": "level", "name": "{long}" }}]"#),
                "over 32 characters",
            ),
            (
                r#""signals": [{ "kind": "level", "name": "a\u202eb" }]"#.into(),
                "direction character",
            ),
            (
                r#""signals": [{ "kind": "level", "name": "a\nb" }]"#.into(),
                "control or direction",
            ),
            (r#""signals": [{ "kind": "band" }]"#.into(), "needs a low"),
            (
                r#""signals": [{ "kind": "band", "low": 120, "high": 30 }]"#.into(),
                "low below high",
            ),
            (
                r#""signals": [{ "kind": "onset", "low": 10, "high": 30 }]"#.into(),
                "inside 20 to 20000",
            ),
            (
                r#""signals": [{ "kind": "trigger", "low": 30, "high": 30000 }]"#.into(),
                "inside 20 to 20000",
            ),
            (
                r#""signals": [{ "kind": "level", "low": 30, "high": 120 }]"#.into(),
                "doesn't listen to",
            ),
            (
                r#""signals": [{ "kind": "level", "response": 101 }]"#.into(),
                "response over 100",
            ),
            (
                r#""signals": [{ "kind": "level", "threshold": 200 }]"#.into(),
                "threshold over 100",
            ),
            (r#""signals": [{ "kind": "aggregate" }]"#.into(), "no `of`"),
            (
                r#""signals": [{ "kind": "aggregate", "of": 0 }]"#.into(),
                "isn't another",
            ),
            (
                r#""signals": [{ "kind": "level" }, { "kind": "aggregate", "of": 5 }]"#.into(),
                "isn't another",
            ),
            (
                r#""signals": [{ "kind": "level" }, { "kind": "aggregate", "of": 0, "rate": 9 }]"#
                    .into(),
                "rate outside",
            ),
            (
                r#""signals": [{ "kind": "level" }, { "kind": "aggregate", "of": 0, "rate": 0 }]"#
                    .into(),
                "rate outside",
            ),
            (
                r#""signals": [{ "kind": "level", "of": 0 }]"#.into(),
                "only an aggregate",
            ),
            (
                r#""signals": [{ "kind": "level" }, { "kind": "aggregate", "of": 0 }, { "kind": "aggregate", "of": 1 }]"#
                    .into(),
                "another aggregate",
            ),
            (
                r#""signals": [{ "kind": "band", "low": 30, "high": 120 }, { "kind": "band", "low": 30.2, "high": 120 }]"#
                    .into(),
                "same signal",
            ),
            (
                r#""signals": [{ "kind": "level" }, { "kind": "level", "name": "Again" }]"#.into(),
                "same signal",
            ),
        ];

        for (fields, why) in cases {
            let err = renderer_asking(&fields).unwrap_err();
            assert!(err.contains(why), "{fields}: {err}");
        }

        assert!(
            renderer_asking(
                r#""signals": [{ "kind": "band", "low": 30, "high": 120 }, { "kind": "onset", "low": 30, "high": 120 }]"#
            )
            .is_ok()
        );

        assert!(renderer_asking(r#""signals": [{ "kind": "level", "response": -1 }]"#).is_err());
    }

    #[test]
    fn a_renderer_that_is_also_a_source_is_refused() {
        let cases = [
            (
                r#"{ "renderer": { "label": "Bars" }, "source": { "label": "Tones" } }"#,
                "source",
            ),
            (
                r#"{ "renderer": { "label": "Bars" }, "providers": { "lyrics": true } }"#,
                "providers",
            ),
            (
                r#"{ "renderer": { "label": "Bars" }, "panels": [{ "name": "Scope", "preset": { "panel_name": "oscilloscope", "info": { "panel": {} } } }] }"#,
                "panels",
            ),
        ];

        for (capabilities, named) in cases {
            let err = parse(&renderer_manifest(capabilities))
                .unwrap_err()
                .to_string();
            assert!(
                err.contains("a renderer declares nothing else") && err.contains(named),
                "{capabilities}: {err}"
            );
        }

        let declared_off =
            r#"{ "renderer": { "label": "Bars" }, "providers": { "lyrics": false } }"#;
        assert!(
            parse(&renderer_manifest(declared_off)).is_ok(),
            "a provider block that offers nothing offers nothing"
        );
    }

    #[test]
    fn an_older_shape_without_the_capability_still_parses() {
        let manifest = parse(&script_manifest("")).unwrap();
        assert!(!manifest.is_renderer());
        assert_eq!(manifest.capabilities.renderer, None);
        assert!(manifest.capabilities.source.is_some());

        let bare = parse(&with_entry(r#"{ "native": { "linux-x86_64": "bin/a" } }"#)).unwrap();
        assert!(!bare.is_renderer(), "no capabilities at all is no renderer");
    }

    #[test]
    fn a_missing_script_is_refused() {
        let scratch = Scratch::new("missing");
        let manifest = parse(&script_manifest("")).unwrap();

        let err = entry_with(
            &manifest,
            &scratch.0,
            "linux-x86_64",
            OsStr::new(""),
            &accept,
        )
        .unwrap_err();
        assert_eq!(
            err,
            LoadError::Missing {
                part: Part::Entry,
                path: "tones.py".into()
            }
        );
    }
}
