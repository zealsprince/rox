//! The manifest, v0 (ADR 30): `plugin.json` for a plugin and `renderer.json`
//! for a renderer, one shape for both. An unknown top-level key refuses
//! the plugin, and so does one inside `entry`, since that's how the plugin
//! runs: a manifest a newer host would read differently never half-loads
//! here. Inside `meta` and `capabilities` unknown keys are ignored, so a
//! field added there later stays additive for plugins built against it.
//!
//! The entry resolves to a [`Command`] and nothing else. The paths it names
//! stay inside the plugin folder; an interpreter comes off the search path
//! ([`crate::search`]) through a fixed alias table. A `python3` candidate
//! only counts once it answers `--version` as Python 3.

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

/// The `api` values this host speaks.
pub const SUPPORTED_API: RangeInclusive<u32> = 1..=1;

/// The checks that only one kind reaches name that kind's file.
const PLUGIN: &str = Kind::Plugin.manifest();
const RENDERER: &str = Kind::Renderer.manifest();

/// A manifest is a few hundred bytes; this only stops a huge file being read.
pub(crate) const MAX_BYTES: u64 = 256 * 1024;

/// A logo is a few KiB.
const MAX_ICON_BYTES: u64 = 64 * 1024;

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
    /// Shown to the user as found or missing on the search path; rox
    /// enforces nothing.
    #[serde(default)]
    pub programs: Vec<String>,
    #[serde(default)]
    pub config_schema: serde_json::Value,
}

/// Exactly one kind: serde refuses a map naming both or neither.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Entry {
    Script(Script),
    /// `<os>-<arch>` to a path in the folder.
    Native(BTreeMap<String, String>),
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Script {
    pub path: String,
    pub interpreter: String,
}

/// `WorkspaceMeta`'s card minus its dates.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Meta {
    pub author: String,
    pub description: String,
    pub website: String,
    pub version: String,
    pub license: String,
    /// Screenshots of what it does, each under `previews/` in the folder and
    /// hashed with it. A list that doesn't read costs only itself.
    #[serde(deserialize_with = "rox_package::preview::lenient")]
    pub previews: Vec<rox_package::preview::Preview>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Capabilities {
    pub source: Option<SourceCap>,
    pub panels: Vec<DeclaredPanel>,
    /// Answers `provider.*` for any track in the library, not just its own.
    pub providers: ProvidersCap,
    /// Draws a render target (ADR 37). A package that declares it declares
    /// nothing else, and never runs as a plugin.
    pub renderer: Option<RendererCap>,
    /// A plugin asks to run in the sandbox (ADR 39), with what it reaches
    /// past its package and its data folder. Each ask is a grant the card
    /// names. A renderer asks under `renderer.access` instead.
    pub sandbox: Option<crate::sandbox::Access>,
    /// A plugin asks to run with the user's permissions, outside the
    /// sandbox, and the card says so in stronger words.
    pub unconfined: bool,
}

/// Each field past the label but `gpu`, `rests`, `resizes` and `settings`
/// is a grant: the enable card names it, and rox sends or offers it only to
/// a renderer whose approved manifest asks.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct RendererCap {
    /// What rox lists the renderer as.
    pub label: String,
    /// The signals it follows, which rox offers to add to the user's pool
    /// when a render target for it is placed. Nothing is added unasked.
    #[serde(default)]
    pub signals: Vec<WantedSignal>,
    /// Sent the theme's colours.
    #[serde(default)]
    pub palette: bool,
    /// Sent the playing track's cover as pixels.
    #[serde(default)]
    pub cover: bool,
    /// Sent the music's frequency magnitudes through the spectrum mapping.
    /// Never samples or phase, which would be the audio itself.
    #[serde(default)]
    pub spectrum: bool,
    /// Can draw into a GPU texture rox lends it beside the frame mapping.
    /// Not a grant: it tells the renderer nothing and reaches only the
    /// target's own pixels, which every renderer already draws.
    #[serde(default)]
    pub gpu: bool,
    /// Suggests that a new render target pause it while the music is paused
    /// or stopped. Only the starting value of the target's own setting, so
    /// it isn't a grant either.
    #[serde(default)]
    pub rests: bool,
    /// What it reaches past the sandbox's defaults (ADR 38): the network,
    /// folders to read. Each is a grant.
    #[serde(default)]
    pub access: crate::sandbox::Access,
    /// Runs with the user's permissions, outside the sandbox, and the card
    /// says so in stronger words.
    #[serde(default)]
    pub unconfined: bool,
    /// Reads a size on the wire and draws at it, so rox follows its pane
    /// without a restart. Not a grant: it's the target's own pixels.
    #[serde(default)]
    pub resizes: bool,
    /// What a render target lets the user set for it. Not a grant either:
    /// a value tells the renderer only what the user picked.
    #[serde(default)]
    pub settings: Vec<crate::renderer_settings::RendererSetting>,
}

/// One signal a renderer asks for. Matched against the pool by kind and
/// band, never by name, since a name is the user's to change.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct WantedSignal {
    /// `band`, `level`, `onset`, `beat`, `trigger` or `aggregate`. A kind this rox
    /// doesn't know is skipped, so a renderer written for a later rox loads.
    pub kind: String,
    /// The band in Hz, for the kinds that listen to one.
    #[serde(default)]
    pub low: Option<f32>,
    #[serde(default)]
    pub high: Option<f32>,
    /// A name for the signal if it's added. Untrusted text.
    #[serde(default)]
    pub name: String,
    /// The Signals window's Response, 0 to 100, for an added signal.
    #[serde(default)]
    pub response: Option<u8>,
    /// The Signals window's Threshold, 0 to 100, for an added signal.
    #[serde(default)]
    pub threshold: Option<u8>,
    /// An aggregate's input: the index of another entry in this list.
    #[serde(default)]
    pub of: Option<usize>,
    /// An aggregate's rate, above 0 and at most 8.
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
}

impl SignalKind {
    pub fn listens_to_a_band(self) -> bool {
        matches!(self, Self::Band | Self::Onset | Self::Beat | Self::Trigger)
    }
}

impl WantedSignal {
    /// None for a kind this rox doesn't know.
    pub fn kind(&self) -> Option<SignalKind> {
        match self.kind.as_str() {
            "band" => Some(SignalKind::Band),
            "level" => Some(SignalKind::Level),
            "onset" => Some(SignalKind::Onset),
            "beat" => Some(SignalKind::Beat),
            "trigger" => Some(SignalKind::Trigger),
            "aggregate" => Some(SignalKind::Aggregate),
            _ => None,
        }
    }

    /// The name as given, trimmed, or None.
    pub fn given_name(&self) -> Option<&str> {
        let name = self.name.trim();
        (!name.is_empty()).then_some(name)
    }
}

/// The most signals one renderer can ask for.
pub const MAX_WANTED_SIGNALS: usize = 16;

/// The longest name a renderer can give a signal, in characters.
pub const WANTED_NAME_MAX: usize = 32;

/// The band a wanted signal can name, the spectrum the hub hears.
pub const WANTED_HZ: RangeInclusive<f32> = 20.0..=20_000.0;

/// An aggregate's rate ceiling, the pool's own.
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
    /// Off unless the plugin asks: plugin rows don't scrobble by default.
    #[serde(default)]
    pub scrobble: bool,
    /// A square SVG in the plugin's folder, drawn as a mask in the theme's
    /// text colour where the source's name would go. Empty for none.
    #[serde(default)]
    pub icon: String,
    /// Answers `source.radio`: a station seeded from a track or a node,
    /// which Play Similar starts and continuation draws from while its
    /// context plays.
    #[serde(default)]
    pub radio: bool,
    /// Answers `source.link`: the web page of a track or a node, which rox
    /// opens or copies on a click.
    #[serde(default)]
    pub links: bool,
    /// Answers `source.lyrics`: a track's words, which rox only asks for
    /// once the user switches them on for this plugin.
    #[serde(default)]
    pub lyrics: bool,
    /// Answers `source.action`: things the plugin does with its items,
    /// listed in rox's own menus.
    #[serde(default)]
    pub actions: Vec<ActionDecl>,
    /// The track actions that add to and take from the service's own
    /// favourites, which a heart in rox runs while Sync Favourites is on.
    #[serde(default)]
    pub favourites: Option<FavouritesDecl>,
}

/// Each flag says the plugin answers that `provider.*` method. Every one
/// waits on its own switch on the Plugins page; the declaration alone
/// reaches no user.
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

    /// The manifest key and the `changes` diff's name for it.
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

/// Names two of the plugin's own track actions. Rows say they're in the
/// service's favourites with the [`FAVOURITE_FLAG`] flag.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct FavouritesDecl {
    pub add: String,
    pub remove: String,
}

/// The row flag a heart reads for the service's side.
pub const FAVOURITE_FLAG: &str = "favourite";

/// One entry a plugin adds to rox's menus. Nothing in it runs in rox:
/// picking it calls `source.action`, and the work happens in the plugin.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct ActionDecl {
    pub id: String,
    pub label: String,
    /// Where it's offered: `track`, `node`, `source` (no item). A name this
    /// rox doesn't know is skipped, so a later target doesn't refuse the
    /// plugin.
    #[serde(default)]
    pub on: Vec<String>,
    /// The choices rox asks for before the call, as a JSON Schema object in
    /// the config page's subset. Null asks nothing.
    #[serde(default)]
    pub params: serde_json::Value,
    /// An SVG in the plugin's folder, checked like the source icon. Empty
    /// draws the plug.
    #[serde(default)]
    pub icon: String,
    /// A flag the items' rows carry (`favourite`) or lack (`!favourite`) for
    /// the action to be offered. Empty offers it on every row.
    #[serde(default)]
    pub when: String,
}

impl ActionDecl {
    pub fn offered_on(&self, target: &str) -> bool {
        self.on.iter().any(|on| on == target)
    }

    /// Whether a row with these flags can take the action. A row whose
    /// flags are unknown can take any.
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

    /// `(key, schema)` for each param, in key order as serde_json keeps it.
    pub fn param_fields(&self) -> Vec<(String, serde_json::Value)> {
        self.params["properties"]
            .as_object()
            .map(|props| props.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default()
    }
}

/// A menu with more than this many of one plugin's entries stops being a menu.
pub const MAX_ACTIONS: usize = 16;

/// A preset of a core panel kind, listed under the plugin in Add Panel.
/// Nothing in it executes: it's the same dump a saved panel preset holds.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct DeclaredPanel {
    /// The Add Panel entry.
    pub name: String,
    /// A dock `PanelState`: `panel_name`, and `info` as `{ "panel": config }`.
    pub preset: serde_json::Value,
}

impl DeclaredPanel {
    pub fn panel_name(&self) -> Option<&str> {
        self.preset.get("panel_name")?.as_str()
    }
}

/// What a panel's `source` has to be when it names one.
pub const SOURCE_PREFIX: &str = "plugin:";

/// `^[a-z0-9][a-z0-9-]{1,63}$`, spelled out rather than pulling in a regex
/// engine for one pattern.
pub fn valid_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    let plain = |b: &u8| b.is_ascii_lowercase() || b.is_ascii_digit();

    (2..=64).contains(&bytes.len())
        && plain(&bytes[0])
        && bytes[1..].iter().all(|b| plain(b) || *b == b'-')
}

/// Reads and checks the manifest a folder of `kind` holds. A folder that
/// holds the other kind's manifest, or whose manifest declares the other
/// kind, is refused with the line that says where it goes. The error is the
/// reason the settings page shows.
pub fn load(dir: &Path, kind: Kind) -> Result<Manifest, String> {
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
                return Err(declared.wrong(Wrong::Folder));
            }
            return Err(format!("{file}: {e}"));
        }
    };
    if !meta.is_file() {
        return Err(format!("{file} is not a plain file"));
    }
    if meta.len() > MAX_BYTES {
        return Err(format!("{file} is larger than {MAX_BYTES} bytes"));
    }

    let text = read_capped(&path)?;
    if let Some(declared) = kind::declared(&text)
        && declared != kind
    {
        return Err(declared.wrong(Wrong::Folder));
    }

    parse_in(&text, file)
}

fn read_capped(path: &Path) -> Result<String, String> {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut text = String::new();

    std::fs::File::open(path)
        .and_then(|file| file.take(MAX_BYTES + 1).read_to_string(&mut text))
        .map_err(|e| format!("{name}: {e}"))?;

    Ok(text)
}

/// Checks a manifest's text, wherever it was read from, so a package's
/// manifest is held to the same rules as a folder's. Its errors name the
/// file the kind it declares keeps its manifest in.
pub fn parse(text: &str) -> Result<Manifest, String> {
    let kind = kind::declared(text).unwrap_or(Kind::Plugin);

    parse_in(text, kind.manifest())
}

/// [`parse`], its errors naming `file`, the file the text was read from.
pub(crate) fn parse_in(text: &str, file: &str) -> Result<Manifest, String> {
    if text.len() as u64 > MAX_BYTES {
        return Err(format!("{file} is larger than {MAX_BYTES} bytes"));
    }

    let manifest: Manifest = serde_json::from_str(text).map_err(|e| format!("{file}: {e}"))?;

    if !valid_id(&manifest.id) {
        return Err(format!(
            "{file}: id {:?} is not a valid {} id",
            manifest.id,
            manifest.kind().noun()
        ));
    }
    if !SUPPORTED_API.contains(&manifest.api) {
        return Err(format!(
            "{file}: api {} is outside what this rox supports ({}..={})",
            manifest.api,
            SUPPORTED_API.start(),
            SUPPORTED_API.end()
        ));
    }
    check_renderer(&manifest)?;
    check_confinement(&manifest)?;
    check_panels(&manifest)?;
    check_actions(&manifest)?;

    Ok(manifest)
}

/// One package, one job. A renderer that was also a source or a provider
/// would get a host, and with it the plugin wire, which a renderer never
/// speaks.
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

    // Outside the sandbox it reaches everything, so an ask would be a card
    // line that means nothing.
    let access = &renderer.access;
    if renderer.unconfined && (access.network || !access.read.is_empty()) {
        return Err(format!(
            "{RENDERER}: a renderer that runs unconfined asks for nothing under access"
        ));
    }
    // Hosts are held by a proxy only a plugin's host runs, and a renderer
    // has no config to pick a folder in.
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

/// A plugin's sandbox asks. Outside the sandbox it reaches everything, so
/// an ask beside `unconfined` would be a card line that means nothing, and
/// a renderer's asks have one place, under `renderer.access`.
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

    // A picked folder is a config field the user fills with a path, so
    // the card can name the field and the page can show the path.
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

/// The signals a renderer asks for. Each one lands in the user's pool if
/// they say yes, and its name shows on the card and in the canvas editor,
/// so the numbers have to be ones the pool can hold and the name plain
/// text of a size those can show.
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
        // A control or direction character in a name could hide or reorder
        // what the card and the prompt show around it.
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

/// Two entries of one kind that would match the same pool signal.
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

/// The shape a declared panel can take. Whether its kind exists is the
/// app's call, since only the app has the catalog: a kind this rox doesn't
/// know is skipped there, not refused here, so a plugin written for a
/// later rox still runs.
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

        // One panel, not an arrangement: a container would carry panels of
        // any kind inside it, past the check below.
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
        if kind == "source browser" {
            let own = format!("{SOURCE_PREFIX}{}", manifest.id);
            if config.get("source").and_then(|s| s.as_str()) != Some(own.as_str()) {
                return refuse(&format!("has to name its own source, {own}"));
            }
        }
    }

    Ok(())
}

/// The key a native entry is looked up under, `<os>-<arch>`. Rust's own
/// names for the three are the contract's.
pub fn platform() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

/// The command that starts this plugin: its own binary, or the interpreter
/// with the script as its first argument. Nothing about cwd, pipes or
/// environment; the process module sets those.
pub fn entry_for(manifest: &Manifest, dir: &Path) -> Result<Command, String> {
    let path = crate::search::search_path(Some(dir));
    entry_with(manifest, dir, &platform(), &path, &probed)
}

/// Whether a candidate interpreter, run with its args, is the one it claims.
type Probe<'a> = &'a dyn Fn(&Path, &[&str]) -> bool;

fn entry_with(
    manifest: &Manifest,
    dir: &Path,
    platform: &str,
    path_var: &OsStr,
    probe: Probe,
) -> Result<Command, String> {
    match &manifest.entry {
        Entry::Script(script) => {
            let file = inside(dir, &script.path, "entry")?;
            let (program, args) = interpreter(&script.interpreter, dir, path_var, probe)
                .ok_or_else(|| format!("interpreter {} not found", script.interpreter))?;

            let mut command = Command::new(program);
            command.args(args).arg(file);

            Ok(command)
        }

        Entry::Native(builds) => {
            let rel = builds
                .get(platform)
                .ok_or_else(|| format!("no build for {platform}"))?;

            Ok(Command::new(inside(dir, rel, "entry")?))
        }
    }
}

/// A plugin's own path, refused if it could name anything outside its folder.
fn inside(dir: &Path, rel: &str, what: &str) -> Result<PathBuf, String> {
    let rel_path = Path::new(rel);
    let plain = rel_path
        .components()
        .all(|c| matches!(c, Component::Normal(_)));
    if rel.is_empty() || !plain {
        return Err(format!("{what} path {rel:?} leaves the plugin folder"));
    }

    let full = dir.join(rel_path);
    if !full.is_file() {
        return Err(format!("{what} {rel} is missing"));
    }

    Ok(full)
}

/// The source icon's bytes, None when the manifest names none.
pub fn icon_for(manifest: &Manifest, dir: &Path) -> Result<Option<Vec<u8>>, String> {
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

/// Each action's icon by action id, for the actions that name one.
pub fn action_icons_for(manifest: &Manifest, dir: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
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
                .map_err(|e| format!("action {:?}: {e}", action.id))
        })
        .collect()
}

/// An icon's bytes: an SVG inside the folder, small, drawing nothing from
/// outside itself.
fn svg_in(dir: &Path, rel: &str) -> Result<Vec<u8>, String> {
    if !rel.to_ascii_lowercase().ends_with(".svg") {
        return Err(format!("icon {rel} isn't an .svg file"));
    }

    let path = inside(dir, rel, "icon")?;
    let size = std::fs::metadata(&path)
        .map_err(|e| format!("icon {rel}: {e}"))?
        .len();
    if size > MAX_ICON_BYTES {
        return Err(format!("icon {rel} is over {} KiB", MAX_ICON_BYTES / 1024));
    }

    let bytes = std::fs::read(&path).map_err(|e| format!("icon {rel}: {e}"))?;

    // The SVG renderer reads an image an <image> or <feImage> names from
    // disk, so an icon that holds one could draw any file the user can read.
    let text = String::from_utf8_lossy(&bytes).to_ascii_lowercase();
    if ["<image", "<feimage", "<foreignobject"]
        .iter()
        .any(|tag| text.contains(tag))
    {
        return Err(format!("icon {rel} embeds an image, which an icon can't"));
    }

    Ok(bytes)
}

/// What a row flag and an action's `when` may be named.
fn flag_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// What to try, in order, for an interpreter name. Any other name is looked
/// up as written.
fn aliases(name: &str) -> Vec<(&str, &'static [&'static str])> {
    match name {
        // The py launcher first on Windows: `python3` and `python` there are
        // often the Store stub, and `python` can be Python 2 anywhere.
        "python3" => {
            let mut tries: Vec<(&str, &'static [&'static str])> = Vec::new();
            if cfg!(windows) {
                tries.push(("py", &["-3"]));
            }
            tries.extend([("python3", &[] as &[&str]), ("python", &[])]);

            tries
        }

        "node" => vec![("node", &[])],

        other => vec![(other, &[])],
    }
}

/// A program's full path, looked up the way a plugin's PATH is built: the
/// plugin's `bin/` when there's a plugin, the user's extra folders, then PATH.
pub fn find_program(program: &str, plugin_dir: Option<&Path>) -> Option<PathBuf> {
    on_path(program, &crate::search::search_path(plugin_dir))
}

/// Whether a program the manifest lists is on the plugin's search path.
/// Information for the Plugins page; nothing is enforced with it.
pub fn program_found(program: &str, plugin_dir: &Path) -> bool {
    find_program(program, Some(plugin_dir)).is_some()
}

fn interpreter(
    name: &str,
    dir: &Path,
    path_var: &OsStr,
    probe: Probe,
) -> Option<(PathBuf, Vec<&'static str>)> {
    // Only the python3 aliases have known impostors (the Store stub, Python
    // 2); anything else is taken as found.
    let checked = name == "python3";

    aliases(name).into_iter().find_map(|(program, args)| {
        let found = on_path(program, path_var)?;

        // A probe runs the candidate, and resolving happens on every scan,
        // before anyone has approved the package. One the package ships in
        // its own folder is taken as found and never run here.
        let own = found.starts_with(dir);
        let usable = !checked || own || probe(&found, args);

        usable.then(|| (found, args.to_vec()))
    })
}

/// A hung candidate is as good as a missing one.
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);

/// A candidate: the program found and the args it runs with.
type Candidate = (PathBuf, Vec<String>);

/// One probe per candidate per session.
static PROBED: OnceLock<Mutex<HashMap<Candidate, bool>>> = OnceLock::new();

/// Drops every remembered answer, so the next resolve probes again. The
/// Plugins page's Rescan calls this, which is how a Python installed while
/// rox runs gets found.
pub fn forget_probes() {
    if let Some(cache) = PROBED.get() {
        cache.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

/// [`speaks_python3`], remembered.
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

/// Runs `<program> <args> --version` and wants a clean exit and a "Python 3"
/// on stdout or stderr (Python 2 prints its version to stderr). That rules
/// out the Store stub and a `python` that's Python 2.
fn speaks_python3(program: &Path, args: &[&str], within: Duration) -> bool {
    let deadline = Instant::now() + within;

    let mut command = Command::new(program);
    // The environment a plugin gets, so a Python that only starts with
    // something rox has set fails here as it would at the start.
    crate::env::prepare(&mut command, None);
    command
        .args(args)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(crate::process::CREATE_NO_WINDOW);
    }

    let Ok(mut child) = command.spawn() else {
        return false;
    };

    // Read off-thread so a candidate that never closes its pipes can't hold
    // the scan past the deadline.
    let (Some(mut stdout), Some(mut stderr)) = (child.stdout.take(), child.stderr.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return false;
    };
    let (sent, output) = mpsc::channel();
    std::thread::spawn(move || {
        let mut out = String::new();
        let mut err = String::new();
        let _ = stdout.read_to_string(&mut out);
        let _ = stderr.read_to_string(&mut err);
        let _ = sent.send((out, err));
    });

    let remaining = deadline.saturating_duration_since(Instant::now());
    let Ok((out, err)) = output.recv_timeout(remaining) else {
        let _ = child.kill();
        let _ = child.wait();
        return false;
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
        return false;
    };

    let says = |text: &str| text.trim_start().starts_with("Python 3");
    status.success() && (says(&out) || says(&err))
}

/// The first `PATH` entry holding `program`, trying Windows' executable
/// extensions after the bare name.
fn on_path(program: &str, path_var: &OsStr) -> Option<PathBuf> {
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

    for dir in std::env::split_paths(path_var) {
        let bare = dir.join(program);
        if bare.is_file() {
            return Some(bare);
        }

        for ext in &exts {
            let mut name = OsString::from(program);
            name.push(ext);

            let with = dir.join(name);
            if with.is_file() {
                return Some(with);
            }
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Scratch {
            Scratch::under(&std::env::temp_dir(), tag)
        }

        /// For the scripts a test runs. Beside the test binary, which ran
        /// from there, since the temp dir may be mounted noexec.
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
            let path = self.0.join(rel);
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
                interpreter: "python3".into()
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
            let err = parse(&with_favourites(favourites)).unwrap_err();
            assert!(err.contains(why), "{favourites}: {err}");
        }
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
            let err = parse(&with_actions(actions)).unwrap_err();
            assert!(err.contains(why), "{actions}: {err}");
        }
    }

    #[test]
    fn an_unknown_key_is_refused() {
        let err = parse(&script_manifest(r#", "tools": []"#)).unwrap_err();
        assert!(err.contains("unknown field"), "{err}");

        let entry = script_manifest("").replace(
            r#""interpreter": "python3""#,
            r#""interpreter": "python3", "args": ["-u"]"#,
        );
        assert!(
            parse(&entry).is_err(),
            "the entry is strict: it's how the plugin runs"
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
        // The prototype's version is refused too, now that version 1 is fixed.
        for api in [0, 2] {
            let text = script_manifest("").replace(r#""api": 1"#, &format!(r#""api": {api}"#));
            let err = parse(&text).unwrap_err();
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
        assert_eq!(err, "no build for windows-x86_64");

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
            assert!(err.contains("leaves the plugin folder"), "{rel}: {err}");
        }
    }

    #[test]
    fn a_script_runs_under_the_first_alias_on_path() {
        let scratch = Scratch::new("alias");
        scratch.file("tones.py");
        let bin = scratch.0.join("bin");
        let python = scratch.file("bin/python");
        let manifest = parse(&script_manifest("")).unwrap();

        // No python3 on this PATH, so the table falls through to python.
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
        assert_eq!(err, "interpreter python3 not found");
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

        // Resolving runs on every scan, before the package is approved.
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
        // The package sits beside the folder the candidates are in: one
        // it shipped itself would never be probed.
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
        assert_eq!(err, "interpreter python3 not found");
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

    #[cfg(unix)]
    fn script(scratch: &Scratch, rel: &str, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;

        let path = scratch.file(rel);
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();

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

        // Through the cached probe: python3 here is Python 2, so python wins.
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

        // Python 3 installed at the same path while rox runs.
        script(&scratch, "python3", "echo 'Python 3.12.1'");
        assert!(!probed(&python, &[]), "remembered until forgotten");

        forget_probes();
        assert!(probed(&python, &[]));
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
            let err = parse(&text).unwrap_err();
            assert!(err.contains("its own source"), "{source:?}: {err}");
        }

        let missing = with_panels(
            r#"[{ "name": "Tones", "preset": { "panel_name": "source browser", "info": { "panel": {} } } }]"#,
        );
        assert!(parse(&missing).is_err(), "no source at all");
    }

    #[test]
    fn a_declared_panel_with_children_is_refused() {
        let text = with_panels(
            r#"[{ "name": "Pair", "preset": { "panel_name": "group", "children": [{ "panel_name": "library", "children": [], "info": { "panel": {} } }], "info": { "panel": {} } } }]"#,
        );
        let err = parse(&text).unwrap_err();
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
        let err = parse(&twice).unwrap_err();
        assert!(err.contains("twice"), "{err}");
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

        let blank = parse(&renderer_manifest(r#"{ "renderer": { "label": " " } }"#)).unwrap_err();
        assert!(blank.contains("no label"), "{blank}");
    }

    fn renderer_asking(fields: &str) -> Result<RendererCap, String> {
        let capabilities = format!(r#"{{ "renderer": {{ "label": "Bars", {fields} }} }}"#);
        parse(&renderer_manifest(&capabilities)).map(|m| m.capabilities.renderer.unwrap())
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

    /// A plugin manifest with these capabilities beside its source.
    fn plugin_asking(caps: &str) -> Result<Manifest, String> {
        parse(&script_manifest("").replace(
            r#""capabilities": { "source": { "label": "Tones", "scrobble": false } }"#,
            &format!(r#""capabilities": {{ "source": {{ "label": "Tones" }}{caps} }}"#),
        ))
    }

    #[test]
    fn a_plugin_asks_for_the_sandbox_or_to_run_unconfined() {
        use crate::sandbox::{Access, Folder, plugin_asks};

        // Asking for neither runs it sandboxed with no asks (ADR 39).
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
            let err = with_schema(property).unwrap_err();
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
            let err = parse(&text).unwrap_err();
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

        // A folder a later rox may know loads here, granted nothing.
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
                { "kind": "sparkle", "whatever": 1 }
            ]"#,
        )
        .unwrap();

        assert_eq!(cap.signals.len(), 5);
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

        // The same band as another kind is another signal.
        assert!(
            renderer_asking(
                r#""signals": [{ "kind": "band", "low": 30, "high": 120 }, { "kind": "onset", "low": 30, "high": 120 }]"#
            )
            .is_ok()
        );
        // A response that isn't a whole number from 0 to 255 fails the parse.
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
            let err = parse(&renderer_manifest(capabilities)).unwrap_err();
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
        assert_eq!(err, "entry tones.py is missing");
    }
}
