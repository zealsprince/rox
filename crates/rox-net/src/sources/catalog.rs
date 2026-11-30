//! The catalog's wire side (ADR 36): the index, a package's record and its
//! previews, read from one origin and parsed into plain data. It never
//! writes a file; the package download is [`crate::download`].
//!
//! Everything here is a stranger's bytes. Every read is capped before it's
//! parsed, no redirect is followed, and no URL the catalog serves is ever
//! fetched as given: a `file` or `preview` is a plain relative path that
//! [`Origin::resolve`] puts under the origin, and anything else costs the
//! entry that carried it. A package id is a plain slug before it reaches a
//! URL, a file name or a log line.
//!
//! What an entry says about how it runs ([`Tier`]) is the catalog's claim,
//! shown as that. The enable card, built from the package's own manifest,
//! is what decides, and nothing here approves anything.

use std::io::Read;
use std::sync::OnceLock;
use std::time::Duration;

use rox_package::preview::Preview;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::download::{Failure, HTTPS_ONLY, is_sha256, refuse_redirect, stated_length};
use crate::providers::USER_AGENT;

/// Placeholders from the catalog contract, to tune once a real index exists.
pub const INDEX_MAX: u64 = 4 << 20;
pub const RECORD_MAX: u64 = 256 << 10;
pub const PREVIEW_MAX: u64 = 2 << 20;

/// The most a package's file may state. An entry or a version stating more
/// is dropped before anything could download it.
pub const PACKAGE_MAX: u64 = 256 << 20;

/// What the contract gives an id. Path components longer than this aren't
/// a slug anyone would type.
const ID_MAX: usize = 64;
const PATH_MAX: usize = 255;

/// The catalog's one host, `https://<host>[:port]` with nothing after it.
/// Only a test or debug build takes plain http, and only to 127.0.0.1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin(String);

impl Origin {
    pub fn new(text: &str) -> Result<Origin, String> {
        let authority = text
            .strip_prefix("https://")
            .or_else(|| loopback(text))
            .ok_or_else(|| format!("{text} isn't an https origin"))?;

        // A host and a port, nothing else: no path, query, fragment or
        // credentials can ride in on the origin itself.
        let plain = !authority.is_empty()
            && authority
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-:".contains(&b));
        if !plain {
            return Err(format!("{text} isn't a bare origin"));
        }

        Ok(Origin(text.to_string()))
    }

    /// An address the user typed for a catalog of their choosing, held to
    /// the rules a catalog's homepage link is: `https://`, a plain ASCII
    /// host of letters, digits, dots and hyphens that doesn't start or end
    /// with a dot or a hyphen, an optional port of digits, and nothing
    /// else. One trailing slash is dropped. No path, query, fragment,
    /// credentials or IP literal in brackets. A debug build also takes
    /// plain http to 127.0.0.1, as [`Origin::new`] does.
    pub fn user(text: &str) -> Result<Origin, String> {
        let text = text.trim();
        let text = text.strip_suffix('/').unwrap_or(text);
        let refused = || format!("{text} isn't a catalog address rox can use");

        if let Some(authority) = loopback(text) {
            return Origin::new(&format!("http://{authority}")).map_err(|_| refused());
        }

        let authority = text.strip_prefix("https://").ok_or_else(refused)?;
        let (host, port) = match authority.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        };

        if !plain_host(host) || !plain_port(port) {
            return Err(refused());
        }

        Origin::new(&format!("https://{}", authority.to_ascii_lowercase())).map_err(|_| refused())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The host and any port, as a person would read where the catalog is.
    pub fn host(&self) -> &str {
        self.0
            .split_once("://")
            .map_or(self.0.as_str(), |(_, authority)| authority)
    }

    /// The URL for a path under `/v1/`, checked every time so nothing the
    /// index carries is ever fetched as given.
    pub fn resolve(&self, path: &str) -> Result<String, String> {
        if !plain_path(path) {
            return Err("the catalog named a path that isn't a plain relative one".into());
        }

        Ok(format!("{}/v1/{path}", self.0))
    }
}

#[cfg(any(test, debug_assertions))]
fn loopback(text: &str) -> Option<&str> {
    let authority = text.strip_prefix("http://")?;
    (authority == "127.0.0.1" || authority.starts_with("127.0.0.1:")).then_some(authority)
}

#[cfg(not(any(test, debug_assertions)))]
fn loopback(_: &str) -> Option<&str> {
    None
}

/// An ASCII host of letters, digits, dots and hyphens that doesn't start or
/// end with a dot or a hyphen: no IP literal in brackets, no credentials,
/// nothing a lookalike character could hide in.
pub fn plain_host(host: &str) -> bool {
    (1..=HOST_MAX).contains(&host.len())
        && !host.starts_with(['.', '-'])
        && !host.ends_with(['.', '-'])
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}

fn plain_port(port: Option<&str>) -> bool {
    port.is_none_or(|port| {
        (1..=5).contains(&port.len()) && port.bytes().all(|b| b.is_ascii_digit())
    })
}

const HOST_MAX: usize = 253;

/// A link a catalog gives for people to follow, a homepage or a source
/// repository, labelled with the host it goes to so where a click lands is
/// never text the catalog chose.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Link {
    pub url: String,
    pub host: String,
}

pub const LINK_MAX: usize = 300;

/// Only an `https://` link opens, to a plain ASCII host with an optional
/// port. Refused: any other scheme, credentials before the host, an IP
/// literal in brackets, a non-ASCII host, and a space, a control character
/// or anything non-ASCII anywhere in the link.
pub fn link(text: &str) -> Option<Link> {
    if text.len() > LINK_MAX || !text.bytes().all(|b| b.is_ascii_graphic()) {
        return None;
    }

    let rest = text.strip_prefix("https://")?;
    let authority = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    let (host, port) = match authority.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (authority, None),
    };
    if !plain_host(host) || !plain_port(port) {
        return None;
    }

    Some(Link {
        url: text.to_string(),
        host: host.to_ascii_lowercase(),
    })
}

/// `[a-z0-9-]`, 1 to 64 characters, starting with a letter or digit. Safe as
/// one URL path segment, one file name and one log token on every platform.
pub fn is_slug(id: &str) -> bool {
    (1..=ID_MAX).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !id.starts_with('-')
}

/// Relative, forward slashes, each component `[A-Za-z0-9._-]` and neither
/// `.` nor `..`. That refuses a scheme, a leading slash, `//`, a backslash,
/// a query and percent-encoding in one rule.
pub fn plain_path(path: &str) -> bool {
    (1..=PATH_MAX).contains(&path.len())
        && path.split('/').all(|part| {
            !part.is_empty()
                && part != "."
                && part != ".."
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Workspace,
    /// A `.roxr`, whose manifest declares `renderer`. The kind, the file's
    /// extension and what the package holds have to agree.
    Renderer,
    Plugin,
    Object,
    /// A kind this build doesn't know. The index drops these entries.
    #[serde(other)]
    Unknown,
}

impl Kind {
    /// The extension the kind's file carries, and the one a download of it is
    /// stored under. None for a kind this build doesn't know.
    pub fn ext(self) -> Option<&'static str> {
        use rox_core::settings::{roxo, roxw};
        use rox_package::kind::Kind as Package;

        match self {
            Kind::Workspace => Some(roxw::EXT),
            Kind::Renderer => Some(Package::Renderer.ext()),
            Kind::Plugin => Some(Package::Plugin.ext()),
            Kind::Object => Some(roxo::EXT),
            Kind::Unknown => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Index {
    pub version: u32,
    pub generated: String,
    pub packages: Vec<Summary>,
    /// Why each refused entry, or field of an entry, was refused, for the
    /// log and for `rox --check-catalog`. Ids are only named when they're
    /// slugs.
    #[serde(skip)]
    pub dropped: Vec<String>,
}

impl Index {
    pub fn get(&self, id: &str) -> Option<&Summary> {
        self.packages.iter().find(|summary| summary.id == id)
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Summary {
    pub id: String,
    pub kind: Kind,
    pub name: String,
    pub author: String,
    pub summary: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub preview: Option<String>,
    pub latest: Latest,
    /// The fields below are read from the entry after the rest, by
    /// [`extras`], so one that doesn't read costs only itself.
    ///
    /// For a renderer or a plugin, how it runs as the index lists it. None
    /// for a workspace or an object, which run nothing of their own.
    #[serde(skip_deserializing)]
    pub tier: Option<Tier>,
    /// Programs it needs installed, as plain file names.
    #[serde(skip_deserializing)]
    pub programs: Vec<String>,
    /// The platform keys a native package has builds for. None for a
    /// package that names none, which runs wherever its interpreter does.
    #[serde(skip_deserializing)]
    pub platforms: Option<Vec<String>>,
    /// `<forge>:<owner>/<repo>`, shown as text. Empty when the index gives
    /// none or one of another shape.
    #[serde(skip_deserializing)]
    pub source: String,
    #[serde(skip_deserializing)]
    pub source_url: Option<Link>,
}

/// How a package that runs code runs, as the index says. That's the
/// catalog's word for it. What the package gets on this computer is its
/// own enable card's, built from its manifest when it's installed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Tier {
    /// In rox's sandbox, asking for nothing past it.
    Sandboxed,
    /// In rox's sandbox, with what it asks for past it.
    Asks(Asks),
    /// With the user's permissions.
    Unconfined,
    /// The index says nothing, or nothing this build reads. Listed with the
    /// unconfined ones: a catalog that says nothing gets no benefit of the
    /// doubt.
    Unknown,
}

impl Tier {
    pub fn sandboxed(&self) -> bool {
        matches!(self, Tier::Sandboxed | Tier::Asks(_))
    }

    pub fn asks(&self) -> Option<&Asks> {
        match self {
            Tier::Asks(asks) => Some(asks),
            _ => None,
        }
    }
}

/// What a sandboxed package asks for past the sandbox.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Asks {
    pub network: bool,
    /// The hosts it says it reaches, when the index lists them. Empty with
    /// `network` means any host.
    pub hosts: Vec<String>,
    /// The folders it reads, by the manifest's names for them.
    pub read: Vec<String>,
}

impl Asks {
    fn any(&self) -> bool {
        self.network || !self.hosts.is_empty() || !self.read.is_empty()
    }
}

/// What one listing of a package reaches that another didn't.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wider {
    /// It leaves the sandbox.
    Unconfined,
    Network,
    /// It had the network for named hosts and now names more, or any.
    Hosts,
    Read(String),
}

/// How `after` differs from `before`. None when either is
/// [`Tier::Unknown`], which can't be compared. An empty list for a change
/// that reaches nothing new, as one into the sandbox does.
pub fn wider(before: &Tier, after: &Tier) -> Option<Vec<Wider>> {
    if matches!(before, Tier::Unknown) || matches!(after, Tier::Unknown) {
        return None;
    }

    let asks = |tier: &Tier| tier.asks().cloned().unwrap_or_default();

    // Outside the sandbox it already reaches everything, so nothing after
    // reaches more. The caller tells a change from none by comparing.
    let (before_asks, after_asks) = match (before.sandboxed(), after.sandboxed()) {
        (true, false) => return Some(vec![Wider::Unconfined]),
        (false, _) => return Some(Vec::new()),
        (true, true) => (asks(before), asks(after)),
    };

    let mut wider = Vec::new();
    if after_asks.network && !before_asks.network {
        wider.push(Wider::Network);
    } else if after_asks.network && !before_asks.hosts.is_empty() {
        let more = after_asks.hosts.is_empty()
            || after_asks
                .hosts
                .iter()
                .any(|host| !before_asks.hosts.contains(host));
        if more {
            wider.push(Wider::Hosts);
        }
    }

    wider.extend(
        after_asks
            .read
            .iter()
            .filter(|folder| !before_asks.read.contains(folder))
            .map(|folder| Wider::Read(folder.clone())),
    );

    Some(wider)
}

/// Whether the package has a build for the platform key `here`. One that
/// names no platforms runs anywhere its interpreter does.
pub fn builds_for(summary: &Summary, here: &str) -> bool {
    summary
        .platforms
        .as_ref()
        .is_none_or(|platforms| platforms.iter().any(|key| key == here))
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Latest {
    /// The author's own string, shown and never compared.
    pub version: String,
    pub file: String,
    pub bytes: u64,
    pub sha256: String,
    pub min_rox: String,
    #[serde(default)]
    pub requires: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Record {
    pub id: String,
    pub description: String,
    pub homepage: String,
    /// In the card's shape (`rox_package::preview`), with `file` a plain
    /// path on the origin.
    pub previews: Vec<Preview>,
    pub versions: Vec<Version>,
    #[serde(skip)]
    pub dropped: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Version {
    pub version: String,
    #[serde(default)]
    pub published: String,
    pub file: String,
    pub bytes: u64,
    pub sha256: String,
    pub min_rox: String,
    #[serde(default)]
    pub notes: String,
}

/// The contract's `/v1/` index is version 1. Anything else is a layout this
/// build can't read.
const INDEX_VERSION: u32 = 1;

#[derive(Deserialize)]
struct RawIndex {
    version: u32,
    #[serde(default)]
    generated: String,
    #[serde(default)]
    packages: Vec<Value>,
}

#[derive(Deserialize)]
struct RawRecord {
    id: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    homepage: String,
    #[serde(default)]
    previews: Vec<Value>,
    #[serde(default)]
    versions: Vec<Value>,
}

/// A malformed entry costs that entry only; the rest still load.
pub fn parse_index(text: &str) -> Result<Index, String> {
    let raw: RawIndex =
        serde_json::from_str(text).map_err(|e| format!("the catalog index doesn't read: {e}"))?;
    if raw.version != INDEX_VERSION {
        return Err(format!(
            "the catalog index is version {}, not {INDEX_VERSION}",
            raw.version
        ));
    }

    let mut index = Index {
        version: raw.version,
        generated: raw.generated,
        ..Index::default()
    };

    for (n, entry) in raw.packages.into_iter().enumerate() {
        let mut summary = match Summary::deserialize(&entry) {
            Ok(summary) => summary,
            Err(e) => {
                index.dropped.push(format!("entry {n}: {e}"));
                continue;
            }
        };

        if let Err(reason) = check_summary(&summary) {
            index.dropped.push(format!("entry {n}: {reason}"));
            continue;
        }

        if index.get(&summary.id).is_some() {
            index
                .dropped
                .push(format!("entry {n}: {} is listed twice", summary.id));
            continue;
        }

        let mut notes = Vec::new();
        extras(&entry, &mut summary, &mut notes);
        index.dropped.extend(
            notes
                .into_iter()
                .map(|note| format!("entry {n}: {}'s {note}", summary.id)),
        );

        index.packages.push(summary);
    }

    Ok(index)
}

fn check_summary(summary: &Summary) -> Result<(), String> {
    if !is_slug(&summary.id) {
        return Err("its id isn't a plain slug".into());
    }

    let id = &summary.id;
    if summary.kind == Kind::Unknown {
        return Err(format!("{id} is a kind this build doesn't know"));
    }

    if summary
        .preview
        .as_deref()
        .is_some_and(|preview| !plain_path(preview))
    {
        return Err(format!("{id}'s preview isn't a plain relative path"));
    }

    if summary.latest.requires.iter().any(|id| !is_slug(id)) {
        return Err(format!("{id} requires something that isn't a plain id"));
    }

    check_file(
        &summary.latest.file,
        summary.latest.bytes,
        &summary.latest.sha256,
    )
    .map_err(|reason| format!("{id}: {reason}"))?;

    // A file named as another kind would download as one thing and install
    // as another.
    let named = summary
        .latest
        .file
        .rsplit_once('.')
        .map(|(_, ext)| ext)
        .unwrap_or_default();
    match summary.kind.ext() {
        Some(ext) if named.eq_ignore_ascii_case(ext) => Ok(()),
        Some(ext) => Err(format!(
            "{id}'s file isn't a .{ext}, which its kind ships as"
        )),
        None => Ok(()),
    }
}

const SOURCE_MAX: usize = 200;
const PROGRAM_MAX: usize = 64;
const PROGRAMS_MAX: usize = 32;
const PLATFORMS_MAX: usize = 16;

/// The fields that say how a package runs, where it comes from and where it
/// has builds. Each is read on its own: one that doesn't read is left out
/// with a note, never guessed at, and the entry still lists. A tier that
/// doesn't read is [`Tier::Unknown`], which lists with the unconfined ones.
fn extras(entry: &Value, summary: &mut Summary, notes: &mut Vec<String>) {
    match entry.get("source") {
        None => {}
        Some(Value::String(source)) if is_source(source) => summary.source = source.clone(),
        Some(_) => notes.push("source isn't <forge>:<owner>/<repo>".into()),
    }

    match entry.get("source_url") {
        None => {}
        Some(Value::String(url)) if link(url).is_some() => summary.source_url = link(url),
        Some(_) => notes.push("source_url isn't an https link to a plain host".into()),
    }

    if !matches!(summary.kind, Kind::Renderer | Kind::Plugin) {
        return;
    }

    summary.tier = Some(tier(entry, notes));

    if let Some(listed) = entry.get("programs") {
        summary.programs = names(listed, PROGRAMS_MAX, is_program).unwrap_or_else(|| {
            notes.push("programs aren't a list of plain program names".into());
            Vec::new()
        });
    }

    if let Some(listed) = entry.get("platforms") {
        // Without a readable list there's no saying it runs here, so it's
        // shown as having no build for this computer rather than offered.
        summary.platforms = Some(
            names(listed, PLATFORMS_MAX, is_platform).unwrap_or_else(|| {
                notes.push("platforms aren't a list of platform keys".into());
                Vec::new()
            }),
        );
    }
}

fn tier(entry: &Value, notes: &mut Vec<String>) -> Tier {
    let said = match entry.get("sandbox") {
        None => return Tier::Unknown,
        Some(said) => said.as_str(),
    };

    match said {
        Some("unconfined") => Tier::Unconfined,
        Some("sandboxed") => match entry.get("asks").map(asks) {
            None => Tier::Sandboxed,
            Some(Some(asks)) if asks.any() => Tier::Asks(asks),
            Some(Some(_)) => Tier::Sandboxed,
            Some(None) => {
                notes.push("asks don't read, so how it runs isn't known".into());
                Tier::Unknown
            }
        },
        _ => {
            notes.push("sandbox isn't sandboxed or unconfined".into());
            Tier::Unknown
        }
    }
}

/// None for anything that doesn't read whole: a host or a folder dropped
/// would make the entry look as if it reached less than it says.
fn asks(value: &Value) -> Option<Asks> {
    let object = value.as_object()?;

    let network = match object.get("network") {
        None => false,
        Some(network) => network.as_bool()?,
    };
    let hosts = match object.get("hosts") {
        None => Vec::new(),
        // The manifest's own grammar, so a host a package may declare is one
        // the catalog may list.
        Some(hosts) => names(hosts, rox_package::hosts::MAX_HOSTS, |host| {
            rox_package::hosts::Target::parse(host).is_ok()
        })?,
    };
    let read = match object.get("read") {
        None => Vec::new(),
        Some(read) => names(read, ID_MAX, is_slug)?,
    };

    // Hosts are where it reaches the network, so they mean nothing without it.
    if !network && !hosts.is_empty() {
        return None;
    }

    Some(Asks {
        network,
        hosts: hosts
            .into_iter()
            .map(|host| host.to_ascii_lowercase())
            .collect(),
        read,
    })
}

/// A list of strings that each pass `plain`, at most `max` of them, once
/// each in their order. None when any doesn't.
fn names(value: &Value, max: usize, plain: impl Fn(&str) -> bool) -> Option<Vec<String>> {
    let listed = value.as_array()?;
    if listed.len() > max {
        return None;
    }

    let mut names: Vec<String> = Vec::new();
    for name in listed {
        let name = name.as_str().filter(|name| plain(name))?;
        if !names.iter().any(|kept| kept == name) {
            names.push(name.to_string());
        }
    }

    Some(names)
}

/// `<forge>:<owner>/<repo>`: a slug for the forge, and an owner and a
/// repository of letters, digits, dots, hyphens and underscores.
fn is_source(source: &str) -> bool {
    let part = |text: &str| {
        !text.is_empty()
            && text != "."
            && text != ".."
            && text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    };

    let Some((forge, path)) = source.split_once(':') else {
        return false;
    };
    let Some((owner, repo)) = path.split_once('/') else {
        return false;
    };

    source.len() <= SOURCE_MAX && is_slug(forge) && part(owner) && part(repo)
}

/// A program is looked up by name on the search path, so a path or
/// anything that could climb out of a folder is refused.
fn is_program(name: &str) -> bool {
    (1..=PROGRAM_MAX).contains(&name.len())
        && !name.starts_with(['.', '-'])
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._+-".contains(&b))
}

/// `<os>-<arch>`, Rust's own names for both, as rox looks a build up.
fn is_platform(key: &str) -> bool {
    let part = |text: &str| {
        !text.is_empty()
            && text
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    };

    key.len() <= ID_MAX
        && key
            .split_once('-')
            .is_some_and(|(os, arch)| part(os) && part(arch))
}

fn check_file(file: &str, bytes: u64, sha256: &str) -> Result<(), String> {
    if !plain_path(file) {
        return Err("its file isn't a plain relative path".into());
    }

    if bytes == 0 {
        return Err("its file is stated as empty".into());
    }

    if bytes > PACKAGE_MAX {
        return Err(format!(
            "its file is stated as {bytes} bytes, over the {PACKAGE_MAX} byte ceiling"
        ));
    }

    if !is_sha256(sha256) {
        return Err("its sha256 isn't 64 lowercase hex characters".into());
    }

    Ok(())
}

/// The record for `id`. One whose own id differs is refused whole; a bad
/// version or preview costs only itself.
pub fn parse_record(id: &str, text: &str) -> Result<Record, String> {
    let raw: RawRecord =
        serde_json::from_str(text).map_err(|e| format!("the record for {id} doesn't read: {e}"))?;
    if raw.id != id {
        return Err(format!(
            "the record fetched for {id} is for another package"
        ));
    }

    let mut record = Record {
        id: raw.id,
        description: raw.description,
        homepage: raw.homepage,
        ..Record::default()
    };

    // A path alone, or the card's shape with a caption and a theme. A theme
    // or caption that doesn't read costs only itself.
    for entry in raw.previews {
        let preview = match entry {
            Value::String(file) => Some(Preview {
                file,
                ..Preview::default()
            }),
            entry => serde_json::from_value::<Preview>(entry).ok(),
        };

        match preview {
            Some(preview) if plain_path(&preview.file) => record.previews.push(preview),
            Some(_) => record
                .dropped
                .push("a preview that isn't a plain relative path".into()),
            None => record.dropped.push("a preview that doesn't read".into()),
        }
    }

    for (n, entry) in raw.versions.into_iter().enumerate() {
        let checked = serde_json::from_value::<Version>(entry)
            .map_err(|e| e.to_string())
            .and_then(|version| {
                check_file(&version.file, version.bytes, &version.sha256).map(|()| version)
            });
        match checked {
            Ok(version) => record.versions.push(version),
            Err(reason) => record.dropped.push(format!("version {n}: {reason}")),
        }
    }

    Ok(record)
}

/// Ten seconds for the whole request, like [`crate::providers::agent`], and
/// no redirect followed: the contract says the site never redirects off its
/// origin, so rox follows none.
fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::AgentBuilder::new()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(10))
            .redirects(0)
            .https_only(HTTPS_ONLY)
            .build()
    })
}

fn get(url: &str, cap: u64) -> Result<(String, Vec<u8>), Failure> {
    let response = agent()
        .get(url)
        .call()
        .map_err(|e| Failure::from_ureq(&e))?;
    read_capped(response, cap)
}

/// The body and its content type, refused past `cap` without reading more
/// than one byte over it. ureq's own string limit isn't the guard.
fn read_capped(response: ureq::Response, cap: u64) -> Result<(String, Vec<u8>), Failure> {
    refuse_redirect(&response)?;

    if stated_length(&response).is_some_and(|stated| stated > cap) {
        return Err(Failure::OverCap(cap));
    }

    let content_type = response.content_type().to_string();
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(cap + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| Failure::from_io(&e))?;
    if bytes.len() as u64 > cap {
        return Err(Failure::OverCap(cap));
    }

    Ok((content_type, bytes))
}

fn text((_, bytes): (String, Vec<u8>)) -> Result<String, Failure> {
    String::from_utf8(bytes)
        .map_err(|_| Failure::Unreadable("the catalog's answer isn't UTF-8".into()))
}

/// A path the catalog named that isn't one rox fetches.
fn resolved(origin: &Origin, path: &str) -> Result<String, Failure> {
    origin.resolve(path).map_err(Failure::Other)
}

/// The index exactly as served, for a cache that keeps its bytes.
pub fn fetch_index_text(origin: &Origin) -> Result<String, Failure> {
    text(get(&resolved(origin, "index.json")?, INDEX_MAX)?)
}

pub fn fetch_index(origin: &Origin) -> Result<Index, Failure> {
    parse_index(&fetch_index_text(origin)?).map_err(Failure::Unreadable)
}

pub fn fetch_record(origin: &Origin, id: &str) -> Result<Record, Failure> {
    if !is_slug(id) {
        return Err(Failure::Other("that isn't a catalog id".into()));
    }

    let url = resolved(origin, &format!("packages/{id}.json"))?;
    parse_record(id, &text(get(&url, RECORD_MAX)?)?).map_err(Failure::Unreadable)
}

/// A preview's bytes, only when the server calls them an image. Decoding
/// them is the caller's, under its own pixel cap.
pub fn fetch_preview(origin: &Origin, path: &str) -> Result<Vec<u8>, Failure> {
    image(get(&resolved(origin, path)?, PREVIEW_MAX)?)
}

fn image((content_type, bytes): (String, Vec<u8>)) -> Result<Vec<u8>, Failure> {
    if !content_type.starts_with("image/") {
        return Err(Failure::Unreadable(
            "the catalog served a preview that isn't an image".into(),
        ));
    }

    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::download::canned;
    use rox_package::preview::Theme;

    const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn entry(id: &str, kind: &str, file: &str) -> Value {
        serde_json::json!({
            "id": id,
            "kind": kind,
            "name": "A name",
            "author": "someone",
            "summary": "One line.",
            "latest": {
                "version": "1.0",
                "file": file,
                "bytes": 10,
                "sha256": SHA,
                "min_rox": "2.0.0",
            },
        })
    }

    fn index(entries: Vec<Value>) -> String {
        serde_json::json!({ "version": 1, "generated": "2026-11-14T12:00:00Z", "packages": entries })
            .to_string()
    }

    fn ids(index: &Index) -> Vec<&str> {
        index
            .packages
            .iter()
            .map(|summary| summary.id.as_str())
            .collect()
    }

    #[test]
    fn an_index_reads() {
        let mut full = entry("aurora", "workspace", "files/aurora-1.2.0.roxw");
        full["tags"] = serde_json::json!(["dark", "minimal"]);
        full["license"] = "CC-BY-4.0".into();
        full["preview"] = "previews/aurora.webp".into();
        full["latest"]["requires"] = serde_json::json!(["some-plugin-id"]);

        let read = parse_index(&index(vec![
            full,
            entry("tones", "plugin", "files/tones-1.roxp"),
            entry("bars", "renderer", "files/bars-1.roxr"),
            entry("lamp", "object", "files/lamp.roxo"),
        ]))
        .unwrap();

        assert_eq!(ids(&read), vec!["aurora", "tones", "bars", "lamp"]);
        assert_eq!(read.get("bars").unwrap().kind, Kind::Renderer);
        assert!(read.dropped.is_empty(), "{:?}", read.dropped);

        let aurora = read.get("aurora").unwrap();
        assert_eq!(aurora.kind, Kind::Workspace);
        assert_eq!(aurora.tags, vec!["dark", "minimal"]);
        assert_eq!(aurora.preview.as_deref(), Some("previews/aurora.webp"));
        assert_eq!(aurora.latest.requires, vec!["some-plugin-id"]);

        // The optional fields default.
        let tones = read.get("tones").unwrap();
        assert!(tones.tags.is_empty() && tones.license.is_empty() && tones.preview.is_none());
    }

    #[test]
    fn an_unknown_kind_is_dropped_and_the_rest_load() {
        let mut missing = entry("half", "plugin", "files/half.roxp");
        missing["latest"].as_object_mut().unwrap().remove("sha256");

        let read = parse_index(&index(vec![
            entry("aurora", "workspace", "files/aurora.roxw"),
            entry("strange", "theme-pack", "files/strange.zip"),
            missing,
            entry("lamp", "object", "files/lamp.roxo"),
            entry("lamp", "object", "files/lamp-again.roxo"),
        ]))
        .unwrap();

        assert_eq!(ids(&read), vec!["aurora", "lamp"]);
        assert_eq!(read.dropped.len(), 3, "{:?}", read.dropped);
        assert_eq!(read.get("lamp").unwrap().latest.file, "files/lamp.roxo");
    }

    #[test]
    fn a_file_named_as_another_kind_drops_its_entry() {
        let read = parse_index(&index(vec![
            entry("bars", "renderer", "files/bars.roxp"),
            entry("tones", "plugin", "files/tones.roxr"),
            entry("aurora", "workspace", "files/aurora.zip"),
            entry("glow", "renderer", "files/glow-1.0.ROXR"),
        ]))
        .unwrap();

        assert_eq!(ids(&read), vec!["glow"]);
        assert_eq!(
            read.dropped,
            [
                "entry 0: bars's file isn't a .roxr, which its kind ships as",
                "entry 1: tones's file isn't a .roxp, which its kind ships as",
                "entry 2: aurora's file isn't a .roxw, which its kind ships as",
            ]
        );
    }

    #[test]
    fn an_absolute_file_url_costs_that_entry() {
        let mut preview = entry("pic", "object", "files/pic.roxo");
        preview["preview"] = "https://elsewhere.example/p.webp".into();

        let read = parse_index(&index(vec![
            entry("far", "workspace", "https://elsewhere.example/far.roxw"),
            entry("near", "workspace", "/v1/files/near.roxw"),
            entry("sneaky", "workspace", "//elsewhere.example/s.roxw"),
            entry("quoted", "workspace", "files/%2e%2e/q.roxw"),
            preview,
            entry("fine", "workspace", "files/fine.roxw"),
        ]))
        .unwrap();

        assert_eq!(ids(&read), vec!["fine"]);
        assert_eq!(read.dropped.len(), 5);
    }

    #[test]
    fn a_package_over_the_ceiling_costs_that_entry() {
        let mut over = entry("huge", "workspace", "files/huge.roxw");
        over["latest"]["bytes"] = (PACKAGE_MAX + 1).into();
        let mut at = entry("big", "workspace", "files/big.roxw");
        at["latest"]["bytes"] = PACKAGE_MAX.into();

        let read = parse_index(&index(vec![
            over,
            at,
            entry("fine", "workspace", "files/fine.roxw"),
        ]))
        .unwrap();

        assert_eq!(ids(&read), vec!["big", "fine"]);
        assert_eq!(read.dropped.len(), 1);
        assert!(read.dropped[0].contains("ceiling"), "{:?}", read.dropped);

        // A record's version is held to the same ceiling.
        let text = serde_json::json!({
            "id": "big",
            "versions": [
                { "version": "2", "file": "files/big-2.roxw", "bytes": PACKAGE_MAX + 1, "sha256": SHA, "min_rox": "2.0.0" },
                { "version": "1", "file": "files/big-1.roxw", "bytes": PACKAGE_MAX, "sha256": SHA, "min_rox": "2.0.0" },
            ],
        })
        .to_string();
        let record = parse_record("big", &text).unwrap();
        assert_eq!(record.versions.len(), 1);
        assert_eq!(record.versions[0].version, "1");
        assert_eq!(record.dropped.len(), 1);
    }

    #[test]
    fn a_parent_path_costs_that_entry() {
        let read = parse_index(&index(vec![
            entry("up", "workspace", "files/../../etc/passwd"),
            entry("dot", "workspace", "./files/dot.roxw"),
            entry("back", "workspace", "files\\back.roxw"),
            entry("fine", "workspace", "files/fine.roxw"),
        ]))
        .unwrap();

        assert_eq!(ids(&read), vec!["fine"]);
    }

    #[test]
    fn an_id_is_a_plain_slug() {
        for good in ["aurora", "a", "tones-2", "0day", &"a".repeat(64)] {
            assert!(is_slug(good), "{good}");
        }

        for bad in [
            "",
            "-flag",
            "Aurora",
            "a_b",
            "a.b",
            "a/b",
            "..",
            "a b",
            "über",
            "a\n",
            &"a".repeat(65),
        ] {
            assert!(!is_slug(bad), "{bad:?}");
        }

        // A bad id costs its entry and isn't echoed into the reason.
        let read = parse_index(&index(vec![entry(
            "../../x\nfake log",
            "plugin",
            "files/x.roxp",
        )]))
        .unwrap();
        assert!(read.packages.is_empty());
        assert!(!read.dropped[0].contains("fake log"), "{:?}", read.dropped);

        let origin = Origin::new("https://catalog.example").unwrap();
        assert!(fetch_record(&origin, "../index").is_err());
    }

    #[test]
    fn an_origin_is_a_bare_https_host() {
        assert!(Origin::new("https://catalog.example").is_ok());
        assert!(Origin::new("https://catalog.example:8443").is_ok());

        for bad in [
            "http://catalog.example",
            "https://catalog.example/",
            "https://catalog.example/v1",
            "https://user@catalog.example",
            "https://catalog.example?x",
            "ftp://catalog.example",
            "https://",
            "http://localhost:8000",
            "http://127.0.0.1.example",
        ] {
            assert!(Origin::new(bad).is_err(), "{bad}");
        }

        let origin = Origin::new("https://catalog.example").unwrap();
        assert_eq!(
            origin.resolve("files/a.roxw").unwrap(),
            "https://catalog.example/v1/files/a.roxw"
        );
        assert!(origin.resolve("https://elsewhere.example/a").is_err());
    }

    #[test]
    fn a_users_address_is_a_plain_https_host() {
        for (typed, origin) in [
            ("https://catalog.example", "https://catalog.example"),
            ("https://catalog.example/", "https://catalog.example"),
            (
                "  https://Catalog.Example:8443 ",
                "https://catalog.example:8443",
            ),
            ("https://my-host.example.org", "https://my-host.example.org"),
        ] {
            let read = Origin::user(typed).unwrap();
            assert_eq!(read.as_str(), origin, "{typed}");
        }
        assert_eq!(
            Origin::user("https://catalog.example:8443").unwrap().host(),
            "catalog.example:8443"
        );

        for refused in [
            "",
            "catalog.example",
            "http://catalog.example",
            "ftp://catalog.example",
            "HTTPS://catalog.example",
            "https://",
            "https://catalog.example/v1",
            "https://catalog.example//",
            "https://catalog.example/?x",
            "https://catalog.example#top",
            "https://user@catalog.example",
            "https://user:pw@catalog.example",
            "https://[::1]",
            "https://exämple.org",
            "https://.catalog.example",
            "https://catalog.example-",
            "https://catalog.example:port",
            "https://catalog.example:123456",
            "https://catalog.example:80:80",
            "https://catalog example",
            "https://catalog.example\u{202E}",
            "http://localhost:8000",
            "http://127.0.0.1.example",
        ] {
            assert!(Origin::user(refused).is_err(), "{refused:?}");
        }

        // A test or debug build reads plain http to loopback, as the
        // override does. A release build never compiles that in.
        assert_eq!(
            Origin::user("http://127.0.0.1:8765").unwrap().as_str(),
            "http://127.0.0.1:8765"
        );
    }

    #[test]
    fn a_newer_layout_is_refused() {
        let text = serde_json::json!({ "version": 2, "packages": [] }).to_string();
        assert!(parse_index(&text).is_err());
    }

    #[test]
    fn a_record_for_another_id_is_refused() {
        let text = serde_json::json!({
            "id": "other",
            "versions": [],
        })
        .to_string();
        assert!(parse_record("aurora", &text).is_err());

        let text = serde_json::json!({
            "id": "aurora",
            "description": "Plain text.",
            "previews": ["previews/a.webp", "https://elsewhere.example/b.webp"],
            "versions": [
                { "version": "1.2.0", "file": "files/a-1.2.0.roxw", "bytes": 5, "sha256": SHA, "min_rox": "2.0.0" },
                { "version": "1.1.0", "file": "../a.roxw", "bytes": 5, "sha256": SHA, "min_rox": "2.0.0" },
            ],
        })
        .to_string();
        let record = parse_record("aurora", &text).unwrap();
        let files: Vec<&str> = record.previews.iter().map(|p| p.file.as_str()).collect();
        assert_eq!(files, vec!["previews/a.webp"]);
        assert_eq!(record.versions.len(), 1);
        assert_eq!(record.dropped.len(), 2);
    }

    #[test]
    fn a_record_preview_takes_the_cards_shape() {
        let text = serde_json::json!({
            "id": "aurora",
            "previews": [
                "previews/plain.webp",
                { "file": "previews/dark.png", "caption": "At night", "theme": "dark" },
                { "file": "previews/odd.png", "theme": "sepia" },
                { "file": "../out.png" },
                { "caption": "no file" },
            ],
            "versions": [],
        })
        .to_string();

        let record = parse_record("aurora", &text).unwrap();
        assert_eq!(record.previews.len(), 3);
        assert_eq!(record.previews[1].caption, "At night");
        assert_eq!(record.previews[1].theme, Some(Theme::Dark));
        assert_eq!(record.previews[2].theme, None);
        assert_eq!(record.dropped.len(), 2);
    }

    #[test]
    fn an_index_past_its_cap_is_refused() {
        let body = " ".repeat(INDEX_MAX as usize + 1);

        // Refused on the stated length, and on the count when there is none.
        for served in [canned::ok(&body), canned::open_ended(&body)] {
            let e = read_capped(canned::answer(&served), INDEX_MAX).unwrap_err();
            assert_eq!(e, Failure::OverCap(INDEX_MAX));
        }

        let fits = " ".repeat(INDEX_MAX as usize);
        assert!(read_capped(canned::answer(&canned::open_ended(&fits)), INDEX_MAX).is_ok());
    }

    #[test]
    fn a_redirected_index_is_refused() {
        let e = read_capped(
            canned::answer(&canned::redirect("http://127.0.0.1:9/v1/index.json")),
            INDEX_MAX,
        )
        .unwrap_err();
        assert!(matches!(e, Failure::Redirected(_)), "{e}");

        assert!(format!("{:?}", agent()).contains("redirects: 0"));
    }

    fn one(entry: Value) -> (Summary, Vec<String>) {
        let read = parse_index(&index(vec![entry])).unwrap();
        (read.packages[0].clone(), read.dropped)
    }

    fn with(mut entry: Value, fields: Value) -> Value {
        for (key, field) in fields.as_object().unwrap() {
            entry[key] = field.clone();
        }
        entry
    }

    #[test]
    fn a_tier_reads_from_sandbox_and_asks() {
        let plugin = || entry("tones", "plugin", "files/tones.roxp");

        let (read, dropped) = one(with(
            plugin(),
            serde_json::json!({ "sandbox": "sandboxed" }),
        ));
        assert_eq!(read.tier, Some(Tier::Sandboxed));
        assert!(dropped.is_empty(), "{dropped:?}");

        let (read, dropped) = one(with(
            plugin(),
            serde_json::json!({
                "sandbox": "sandboxed",
                "asks": { "network": true, "hosts": ["api.example.org"], "read": ["music", "music"] },
            }),
        ));
        assert_eq!(
            read.tier,
            Some(Tier::Asks(Asks {
                network: true,
                hosts: vec!["api.example.org".into()],
                read: vec!["music".into()],
            }))
        );
        assert!(dropped.is_empty(), "{dropped:?}");

        // An empty asks is no ask.
        let (read, _) = one(with(
            plugin(),
            serde_json::json!({ "sandbox": "sandboxed", "asks": {} }),
        ));
        assert_eq!(read.tier, Some(Tier::Sandboxed));

        let (read, _) = one(with(
            plugin(),
            serde_json::json!({ "sandbox": "unconfined" }),
        ));
        assert_eq!(read.tier, Some(Tier::Unconfined));
    }

    #[test]
    fn a_tier_that_says_nothing_or_doesnt_read_is_unknown() {
        let renderer = || entry("bars", "renderer", "files/bars.roxr");

        // Nothing said is no claim, and no complaint either.
        let (read, dropped) = one(renderer());
        assert_eq!(read.tier, Some(Tier::Unknown));
        assert!(dropped.is_empty(), "{dropped:?}");

        for fields in [
            serde_json::json!({ "sandbox": "sandboxed network" }),
            serde_json::json!({ "sandbox": true }),
            serde_json::json!({ "sandbox": "sandboxed", "asks": "network" }),
            serde_json::json!({ "sandbox": "sandboxed", "asks": { "network": "yes" } }),
            serde_json::json!({ "sandbox": "sandboxed", "asks": { "network": true, "hosts": ["a b"] } }),
            serde_json::json!({ "sandbox": "sandboxed", "asks": { "network": true, "hosts": ["https://x.org"] } }),
            serde_json::json!({ "sandbox": "sandboxed", "asks": { "hosts": ["x.org"] } }),
            serde_json::json!({ "sandbox": "sandboxed", "asks": { "read": ["../home"] } }),
        ] {
            let (read, dropped) = one(with(renderer(), fields.clone()));
            assert_eq!(read.tier, Some(Tier::Unknown), "{fields}");
            assert_eq!(dropped.len(), 1, "{fields}: {dropped:?}");
            assert!(dropped[0].starts_with("entry 0: bars's "), "{dropped:?}");
        }
    }

    #[test]
    fn only_a_package_that_runs_code_has_a_tier() {
        let (read, _) = one(with(
            entry("aurora", "workspace", "files/aurora.roxw"),
            serde_json::json!({ "sandbox": "unconfined", "programs": ["ffmpeg"], "platforms": ["linux-x86_64"] }),
        ));
        assert_eq!(read.tier, None);
        assert!(read.programs.is_empty() && read.platforms.is_none());
    }

    #[test]
    fn programs_and_platforms_are_plain_names() {
        let plugin = || entry("tones", "plugin", "files/tones.roxp");

        let (read, dropped) = one(with(
            plugin(),
            serde_json::json!({ "programs": ["ffmpeg", "yt-dlp", "g++"], "platforms": ["linux-x86_64", "macos-aarch64"] }),
        ));
        assert_eq!(read.programs, vec!["ffmpeg", "yt-dlp", "g++"]);
        assert_eq!(
            read.platforms,
            Some(vec!["linux-x86_64".into(), "macos-aarch64".into()])
        );
        assert!(dropped.is_empty(), "{dropped:?}");
        assert!(builds_for(&read, "linux-x86_64"));
        assert!(!builds_for(&read, "windows-x86_64"));

        // A path isn't a program name, and a list that doesn't read is
        // no build anywhere rather than a build everywhere.
        let (read, dropped) = one(with(
            plugin(),
            serde_json::json!({ "programs": ["/bin/sh"], "platforms": ["Linux x86"] }),
        ));
        assert!(read.programs.is_empty());
        assert_eq!(read.platforms, Some(Vec::new()));
        assert!(!builds_for(&read, "linux-x86_64"));
        assert_eq!(dropped.len(), 2, "{dropped:?}");

        // A script package names none and runs anywhere.
        let (read, _) = one(plugin());
        assert!(builds_for(&read, "windows-aarch64"));
    }

    #[test]
    fn a_source_is_text_and_its_url_a_checked_link() {
        let (read, dropped) = one(with(
            entry("tones", "plugin", "files/tones.roxp"),
            serde_json::json!({
                "source": "forge:some-one/tones.rox",
                "source_url": "https://forge.example/some-one/tones.rox",
            }),
        ));
        assert_eq!(read.source, "forge:some-one/tones.rox");
        assert_eq!(read.source_url.unwrap().host, "forge.example");
        assert!(dropped.is_empty(), "{dropped:?}");

        for (source, url) in [
            ("forge:owner", "http://forge.example/x"),
            ("Forge:o/r", "https://user@forge.example/x"),
            ("forge:o/r/extra", "javascript:alert(1)"),
            ("forge:../r", "https://[::1]/x"),
        ] {
            let (read, dropped) = one(with(
                entry("aurora", "workspace", "files/aurora.roxw"),
                serde_json::json!({ "source": source, "source_url": url }),
            ));
            assert_eq!(read.source, "", "{source}");
            assert_eq!(read.source_url, None, "{url}");
            assert_eq!(dropped.len(), 2, "{dropped:?}");
        }
    }

    #[test]
    fn a_link_opens_only_as_https_to_a_plain_host() {
        assert_eq!(
            link("https://example.org/aurora?x=1"),
            Some(Link {
                url: "https://example.org/aurora?x=1".into(),
                host: "example.org".into(),
            })
        );
        assert_eq!(
            link("https://Example.org:8443").map(|h| h.host),
            Some("example.org".into())
        );

        for refused in [
            "",
            "http://example.org",
            "javascript:alert(1)",
            "file:///etc/passwd",
            "HTTPS://example.org",
            "https://",
            "https://user:pw@example.org",
            "https://good.example@evil.example",
            "https://[::1]/",
            "https://exämple.org",
            "https://example.org/a b",
            "https://example.org:port",
            "https://.example.org",
            "https://example.org\u{202E}/",
            &format!("https://example.org/{}", "a".repeat(400)),
        ] {
            assert_eq!(link(refused), None, "{refused:?}");
        }
    }

    #[test]
    fn a_change_of_tier_says_what_it_reaches_that_it_didnt() {
        let asks = |network: bool, hosts: &[&str], read: &[&str]| {
            Tier::Asks(Asks {
                network,
                hosts: hosts.iter().map(|h| h.to_string()).collect(),
                read: read.iter().map(|r| r.to_string()).collect(),
            })
        };

        assert_eq!(wider(&Tier::Sandboxed, &Tier::Sandboxed), Some(vec![]));
        assert_eq!(
            wider(&Tier::Sandboxed, &Tier::Unconfined),
            Some(vec![Wider::Unconfined])
        );
        assert_eq!(
            wider(&Tier::Sandboxed, &asks(true, &[], &["music"])),
            Some(vec![Wider::Network, Wider::Read("music".into())])
        );
        assert_eq!(
            wider(&asks(true, &["a.org"], &[]), &asks(true, &[], &[])),
            Some(vec![Wider::Hosts])
        );
        assert_eq!(
            wider(
                &asks(true, &["a.org"], &[]),
                &asks(true, &["a.org", "b.org"], &[])
            ),
            Some(vec![Wider::Hosts])
        );
        assert_eq!(
            wider(&asks(true, &[], &[]), &asks(true, &["a.org"], &[])),
            Some(vec![])
        );

        // Into the sandbox reaches nothing new; unknown can't be compared.
        assert_eq!(wider(&Tier::Unconfined, &Tier::Sandboxed), Some(vec![]));
        assert_eq!(wider(&Tier::Unknown, &Tier::Sandboxed), None);
        assert_eq!(wider(&Tier::Sandboxed, &Tier::Unknown), None);
    }

    #[test]
    fn a_preview_has_to_be_an_image() {
        let read = |served: String| image(read_capped(canned::answer(&served), PREVIEW_MAX)?);

        assert!(read(canned::typed("text/html", "<html></html>")).is_err());
        assert_eq!(read(canned::typed("image/png", "PNG")).unwrap(), b"PNG");
    }
    #[test]
    fn a_listed_host_reads_by_the_manifests_own_grammar() {
        let asks = |hosts: &[&str]| asks(&serde_json::json!({ "network": true, "hosts": hosts }));

        // Each a form a plugin's manifest may write.
        let written = [
            "api.example.org",
            "api.example.org:8443",
            "*.cdn.example.org",
            "http://radio.example.net:8000",
            "192.168.1.20:8000",
            "[2001:4860::8888]",
        ];
        assert_eq!(asks(&written).unwrap().hosts, written);

        // One the manifest would refuse makes the whole tier unreadable, so
        // an entry never looks as if it reaches less than it says.
        for bad in [
            "localhost",
            "https://api.example.org",
            "*.org",
            "a b.example.org",
        ] {
            assert!(asks(&[bad]).is_none(), "{bad}");
        }
    }
}
