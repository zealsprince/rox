//! Every entry is a stranger's text and pictures: text is cleaned and capped, pictures capped.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, AnyWindowHandle, App, Bounds, Context, Div, Entity, EntityId, FocusHandle,
    Focusable as _, Global, KeyDownEvent, ObjectFit, Pixels, RenderImage, Rgba, ScrollHandle,
    ScrollWheelEvent, SharedString, Stateful, Subscription, WeakEntity, Window, canvas, div, img,
    prelude::*, px, relative, size, svg,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::tooltip::Tooltip;
use gpui_component::{Disableable as _, Icon, Sizable as _};
use rox_panel_api::spin::Spinner;

use rox_core::fmt::{fmt_bytes, fmt_count};
use rox_core::settings::Settings;
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_net::sources::addons::{self as wire, Kind, Link, Record, Summary, Tier, is_slug};
use rox_panel_api::panel;
use rox_panel_api::toast::{self, Toast};
use rox_plugins::sandbox::{Support, Unavailable};
use rox_plugins::{Loaded, Origin};
use rox_services::backdrop::{NowPlayingArt, WindowBackdrop};
use rox_services::plugins as host;

use crate::addons;
use crate::startup::updates::CURRENT;
use rox_package::preview::Preview;
use rox_panel_kit::PlaceholderKey as _;
use rox_panel_kit::ui::{dialog_button, dialog_card, menu_button, small_button};

mod runs;

use runs::*;

const DEFAULT_SIZE: (f32, f32) = (920., 640.);

const MIN_SIZE: gpui::Size<Pixels> = gpui::Size {
    width: px(640.),
    height: px(420.),
};

const BANNER_SIDE: u32 = 1280;

const RESULT_LIMIT: usize = 200;

const PREVIEW_JOBS: usize = 4;

const RECORD_PREVIEWS: usize = rox_package::preview::MAX_COUNT;

const POLL: Duration = Duration::from_millis(200);

const PAGE_MAX_W: Pixels = px(720.);

/// A picture that hasn't loaded holds the place of a wide one.
const SHAPE_WAITING: f32 = 16. / 9.;

/// The first picture is cropped to this when it's narrower.
const SHAPE_WIDE: f32 = 1.2;
const STRIP_H: f32 = 88.;

/// A cozy row's picture is as tall as its three lines.
const COZY_PICTURE: (f32, f32) = (88., 66.);

/// The first picture's height, as a share of the pane's, so the row and the header under it
/// stay in view. Beside the words it has the pane's height to itself.
const LEAD_TALLEST: f32 = 0.45;
const LEAD_TALLEST_BESIDE: f32 = 0.6;
const STRIP_TALLEST: f32 = 0.22;

/// From this width the pictures sit beside the words, so a wide window isn't half empty.
const BESIDE_FROM: f32 = 800.;
const WORDS_W: (f32, f32) = (340., 520.);
const WORDS_SHARE: f32 = 0.38;
const BESIDE_GAP: f32 = 16.;

/// The widths of the pictures and of the words where the pane has room for both side by side.
fn beside(room_w: f32) -> Option<(f32, f32)> {
    if room_w < BESIDE_FROM {
        return None;
    }

    let words = (room_w * WORDS_SHARE).clamp(WORDS_W.0, WORDS_W.1).floor();
    let pictures = room_w - 2. * f32::from(tokens::SPACE_MD) - BESIDE_GAP - words;

    Some((pictures.floor(), words))
}

/// The height of a row of pictures with these shapes, and whether it has to scroll. A row
/// that fits is grown to fill the width, so two or three pictures don't leave it half empty.
fn strip_height(shapes: &[f32], across: f32, tallest: f32) -> (f32, bool) {
    let gaps = f32::from(tokens::SPACE_SM) * shapes.len().saturating_sub(1) as f32;
    let natural: f32 = shapes.iter().map(|shape| STRIP_H * shape).sum();
    if natural <= 0. || natural + gaps > across {
        return (STRIP_H, true);
    }

    let filled = STRIP_H * (across - gaps) / natural;

    (filled.min(tallest.max(STRIP_H)).floor(), false)
}

const CONFIRM_W: f32 = 320.;

const NAME_MAX: usize = 80;
const AUTHOR_MAX: usize = 60;
const SUMMARY_MAX: usize = 200;
const TAG_MAX: usize = 32;
const TAGS_MAX: usize = 8;
const LICENSE_MAX: usize = 60;
const VERSION_MAX: usize = 40;
const DATE_MAX: usize = 32;
const DESCRIPTION_MAX: usize = 4000;
const DESCRIPTION_LINES: usize = 60;
const NOTES_MAX: usize = 1000;
const NOTES_LINES: usize = 20;
const REASON_MAX: usize = 200;
const SOURCE_MAX: usize = 200;
const PROGRAM_MAX: usize = 64;
const HOST_MAX: usize = 253;

const HOSTS_SHOWN: usize = 3;

// ── Opening ──

struct OpenAddons {
    window: AnyWindowHandle,
    view: WeakEntity<AddonsWindow>,
}

impl Global for OpenAddons {}

pub(crate) fn open(cx: &mut App) {
    open_on(None, None, cx);
}

pub(crate) fn open_updates(cx: &mut App) {
    open_on(None, Some(Tab::Updates), cx);
}

pub(crate) fn open_workspaces(cx: &mut App) {
    open_on(None, Some(Tab::Workspaces), cx);
}

pub(crate) fn refreshed(cx: &mut App) {
    let Some(open) = cx.try_global::<OpenAddons>() else {
        return;
    };
    let (handle, view) = (open.window, open.view.clone());

    let _ = handle.update(cx, |_, window, cx| {
        if let Some(view) = view.upgrade() {
            view.update(cx, |this, cx| this.reload(window, cx));
        }
    });
}

pub(crate) fn origin_moved(cx: &mut App) {
    let Some(open) = cx.try_global::<OpenAddons>() else {
        return;
    };
    let (handle, view) = (open.window, open.view.clone());

    let _ = handle.update(cx, |_, window, cx| {
        if let Some(view) = view.upgrade() {
            view.update(cx, |this, cx| this.start_over(window, cx));
        }
    });
}

pub(crate) fn open_package(name: &str, cx: &mut App) {
    open_listed(name, None, cx);
}

/// `from` is the key of the listing whose entry to select. Without one, or when that listing
/// doesn't carry the package, the first listing in Settings that does.
pub(crate) fn open_listed(name: &str, from: Option<String>, cx: &mut App) {
    let Some((kind, id)) = wire::parse_name(name) else {
        log::warn!("addons: can't open {name:?}, it isn't a <kind>/<id> name");
        return;
    };

    let asked = Asked {
        name: wire::name(kind, id),
        from,
    };
    open_on(Some(asked), None, cx);
}

/// Takes the bare id a canvas or backdrop stores, without the `renderer/` in front.
pub(crate) fn open_renderer(id: &str, cx: &mut App) {
    open_package(&wire::name(Kind::Renderer, id), cx);
}

/// Any web page can make one of these, so a link only selects a package and installs nothing.
pub(crate) fn open_link(link: &str, cx: &mut App) {
    let Some(name) = install_name(link) else {
        let why = match install_rest(link).is_some_and(is_slug) {
            true => "names no kind, so it's the old form",
            false => "isn't one",
        };
        log::info!(
            "addons: dropped a link that {why} of rox://install/<kind>/<id>: {:?}",
            link.chars().take(80).collect::<String>()
        );
        return;
    };

    open_on(Some(Asked { name, from: None }), None, cx);
}

fn install_rest(link: &str) -> Option<&str> {
    let scheme = link.get(..6)?;
    if !scheme.eq_ignore_ascii_case("rox://") {
        return None;
    }

    let rest = link[6..].strip_prefix("install/")?;
    Some(rest.strip_suffix('/').unwrap_or(rest))
}

fn install_name(link: &str) -> Option<String> {
    let (kind, id) = wire::parse_name(install_rest(link)?)?;

    Some(wire::name(kind, id))
}

/// A package a link or a button asked for: its `<kind>/<id>`, and the key of the listing to
/// take it from when one is named.
#[derive(Clone, Debug, PartialEq)]
struct Asked {
    name: String,
    from: Option<String>,
}

/// Deferred: reading the front workspace for the tint mid-update would panic.
fn open_on(select: Option<Asked>, tab: Option<Tab>, cx: &mut App) {
    cx.defer(move |cx| open_now(select, tab, cx));
}

fn open_now(select: Option<Asked>, tab: Option<Tab>, cx: &mut App) {
    if let Some(open) = cx.try_global::<OpenAddons>() {
        let (handle, view) = (open.window, open.view.clone());
        let link = select.clone();

        let raised = handle.update(cx, |_, window, cx| {
            window.activate_window();

            if let (Some(asked), Some(view)) = (link, view.upgrade()) {
                view.update(cx, |this, cx| this.follow_link(asked, window, cx));
            }
            if let (Some(tab), Some(view)) = (tab, view.upgrade()) {
                view.update(cx, |this, cx| this.want_tab(tab, cx));
            }
        });
        if raised.is_ok() {
            return;
        }
    }

    let front = rox_panel_api::windows::front_workspace(cx)
        .map(|(_, state)| (state.player.entity_id(), state.now_art));
    let bounds = Bounds::centered(None, size(px(DEFAULT_SIZE.0), px(DEFAULT_SIZE.1)), cx);

    panel::open_child_window(
        cx,
        || rox_i18n::t!("addons-window-title"),
        bounds,
        Some(MIN_SIZE),
        move |window, cx| cx.new(|cx| AddonsWindow::new(front, select, tab, window, cx)),
    );
}

// ── What the window shows ──

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Tab {
    All,
    Workspaces,
    Renderers,
    Plugins,
    Updates,
}

impl Tab {
    fn of(kind: Kind) -> Option<Tab> {
        match kind {
            Kind::Workspace => Some(Tab::Workspaces),
            Kind::Renderer => Some(Tab::Renderers),
            Kind::Plugin => Some(Tab::Plugins),
            Kind::Unknown => None,
        }
    }

    fn mixed(self) -> bool {
        matches!(self, Tab::All | Tab::Updates)
    }

    fn filtered(self) -> bool {
        matches!(self, Tab::All | Tab::Renderers | Tab::Plugins)
    }

    fn label(self) -> SharedString {
        match self {
            Tab::All => rox_i18n::t!("addons-tab-all"),
            Tab::Workspaces => rox_i18n::t!("addons-tab-workspaces"),
            Tab::Renderers => rox_i18n::t!("addons-tab-renderers"),
            Tab::Plugins => rox_i18n::t!("addons-tab-plugins"),
            Tab::Updates => rox_i18n::t!("addons-tab-updates"),
        }
    }
}

fn tabs(updates: usize) -> Vec<Tab> {
    let mut tabs = vec![Tab::All, Tab::Workspaces, Tab::Renderers, Tab::Plugins];
    if updates > 0 {
        tabs.push(Tab::Updates);
    }

    tabs
}

/// The tab a window asked for `tab` starts on, before it has a listing.
fn first_tab(tab: Option<Tab>) -> Tab {
    tab.filter(|tab| tabs(0).contains(tab)).unwrap_or(Tab::All)
}

#[derive(Clone, Debug)]
struct Entry {
    id: String,
    kind: Kind,
    /// Unique in the window: two listings carrying one package are two entries
    /// (`addons::entry_key`).
    key: String,
    /// `<kind>/<id>`, which a link, a record and a package on disk go by.
    package: String,
    /// The key of the listing it's from, empty for rox's own and for a package on this computer.
    origin: String,
    /// The listing's host, for an entry that isn't from rox's own.
    listing: Option<String>,
    name: String,
    author: String,
    summary: String,
    tags: Vec<String>,
    license: String,
    version: String,
    bytes: u64,
    sha256: String,
    requires: Vec<String>,
    preview: Option<String>,
    tier: Option<Tier>,
    programs: Vec<String>,
    platforms: Option<Vec<String>>,
    /// What goes wrong on each platform it doesn't work well on.
    unstable: BTreeMap<String, String>,
    source: String,
    source_url: Option<Link>,
    downloads: Option<u64>,
    stars: Option<u64>,
    /// Set when the file isn't on the add-ons address itself.
    file_host: Option<String>,
    haystack: String,
    local: Option<Local>,
}

/// A package on this computer that the index doesn't list, read from its own manifest.
#[derive(Clone, Debug)]
struct Local {
    detail: Detail,
    pictures: Option<crate::previews::Set>,
    /// Moves with the package's hash, so a picture kept from an older copy isn't shown.
    stamp: String,
}

fn entry(summary: &Summary) -> Entry {
    let name = match line(&summary.name, NAME_MAX) {
        name if name.is_empty() => summary.id.clone(),
        name => name,
    };
    let author = line(&summary.author, AUTHOR_MAX);
    let text = line(&summary.summary, SUMMARY_MAX);
    let tags: Vec<String> = summary
        .tags
        .iter()
        .map(|tag| line(tag, TAG_MAX))
        .filter(|tag| !tag.is_empty())
        .take(TAGS_MAX)
        .collect();

    let platforms: Option<Vec<String>> = summary
        .platforms
        .as_ref()
        .map(|keys| keys.iter().map(|key| line(key, TAG_MAX)).collect());

    let haystack = haystack(
        [&name, &author, &text]
            .into_iter()
            .chain(&tags)
            .map(String::as_str),
        platforms.as_deref().unwrap_or_default(),
    );

    Entry {
        id: summary.id.clone(),
        kind: summary.kind,
        key: summary.key(),
        package: summary.key(),
        origin: String::new(),
        listing: None,
        name,
        author,
        summary: text,
        tags,
        license: line(&summary.license, LICENSE_MAX),
        version: line(&summary.latest.version, VERSION_MAX),
        bytes: summary.latest.bytes,
        sha256: summary.latest.sha256.clone(),
        requires: summary.latest.requires.clone(),
        preview: summary.preview.clone(),
        tier: summary.tier.clone().map(plain_tier),
        programs: summary
            .programs
            .iter()
            .map(|program| line(program, PROGRAM_MAX))
            .collect(),
        platforms,
        unstable: summary
            .unstable
            .iter()
            .map(|(key, note)| (key.clone(), line(note, SUMMARY_MAX)))
            .collect(),
        source: line(&summary.source, SOURCE_MAX),
        source_url: summary.source_url.clone(),
        downloads: summary.downloads,
        stars: summary.stars,
        file_host: wire::file_host(&summary.latest.file).map(str::to_string),
        haystack,
        local: None,
    }
}

fn haystack<'a>(words: impl IntoIterator<Item = &'a str>, platforms: &'a [String]) -> String {
    words
        .into_iter()
        .chain(systems(platforms).into_iter().map(system_name))
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Its manifest is a stranger's too: every word goes through the caps an index entry's do.
fn local_entry(folder: &Loaded) -> Option<Entry> {
    let manifest = folder.manifest.as_ref()?;
    let kind = wire_kind(folder.kind);

    let meta = &manifest.meta;
    let name = match line(&manifest.name, NAME_MAX) {
        name if name.is_empty() => folder.id.clone(),
        name => name,
    };
    let author = line(&meta.author, AUTHOR_MAX);
    let text = line(&meta.description, SUMMARY_MAX);
    let platforms: Option<Vec<String>> = match &manifest.entry {
        rox_plugins::manifest::Entry::Native(builds) => {
            Some(builds.keys().map(|key| line(key, TAG_MAX)).collect())
        }
        rox_plugins::manifest::Entry::Script(_) => None,
    };
    let bytes = match &folder.origin {
        Origin::Package(file) => std::fs::metadata(file).map_or(0, |meta| meta.len()),
        Origin::Folder => 0,
    };

    let pictures = crate::previews::Set::of_plugin(folder);
    let detail = Detail {
        description: block(&meta.description, DESCRIPTION_MAX, DESCRIPTION_LINES),
        homepage: wire::link(&meta.website),
        previews: pictures
            .as_ref()
            .map(|set| set.list().to_vec())
            .unwrap_or_default(),
        published: String::new(),
        notes: String::new(),
    };

    let key = wire::name(kind, &folder.id);
    let haystack = haystack(
        [name.as_str(), &author, &text],
        platforms.as_deref().unwrap_or_default(),
    );

    Some(Entry {
        id: folder.id.clone(),
        kind,
        local: Some(Local {
            detail,
            pictures,
            stamp: format!("{key}@{}", folder.hash),
        }),
        package: key.clone(),
        origin: String::new(),
        listing: None,
        key,
        name,
        author,
        summary: text,
        tags: Vec::new(),
        license: line(&meta.license, LICENSE_MAX),
        version: line(&manifest.version, VERSION_MAX),
        bytes,
        sha256: String::new(),
        requires: Vec::new(),
        preview: None,
        tier: Some(plain_tier(addons::declared(&manifest.capabilities))),
        programs: manifest
            .programs
            .iter()
            .map(|program| line(program, PROGRAM_MAX))
            .collect(),
        platforms,
        unstable: BTreeMap::new(),
        source: String::new(),
        source_url: None,
        downloads: None,
        stars: None,
        file_host: None,
        haystack,
    })
}

/// What's on this computer and in no listing lists beside the listings' own entries.
fn add_local(entries: &mut Vec<Entry>, folders: &[Loaded]) {
    let mut listed: HashSet<String> = entries.iter().map(|entry| entry.package.clone()).collect();

    for entry in folders.iter().filter_map(local_entry) {
        if listed.insert(entry.package.clone()) {
            entries.push(entry);
        }
    }
}

fn wire_kind(kind: rox_plugins::Kind) -> Kind {
    match kind {
        rox_plugins::Kind::Renderer => Kind::Renderer,
        rox_plugins::Kind::Plugin => Kind::Plugin,
    }
}

/// Where a package sits on this computer: its file, or its folder when it's a loose one.
#[derive(Clone, Debug, PartialEq)]
struct Disk {
    kind: rox_plugins::Kind,
    path: PathBuf,
    package: bool,
}

fn disk_paths(folders: &[Loaded]) -> HashMap<String, Disk> {
    folders
        .iter()
        .map(|folder| {
            let (path, package) = match &folder.origin {
                Origin::Package(file) => (file.clone(), true),
                Origin::Folder => (folder.dir.clone(), false),
            };
            let disk = Disk {
                kind: folder.kind,
                path,
                package,
            };

            (wire::name(wire_kind(folder.kind), &folder.id), disk)
        })
        .collect()
}

/// Where a picture comes from, and the key it's kept under.
#[derive(Clone)]
enum Picture {
    Addons {
        from: String,
        path: String,
        key: String,
    },
    Local {
        key: String,
        set: crate::previews::Set,
        index: usize,
    },
}

impl Picture {
    /// Two listings may serve the same path, so another listing's picture is kept under both.
    fn addons(from: &str, path: &str) -> Picture {
        let key = match from.is_empty() {
            true => path.to_string(),
            false => format!("{from} {path}"),
        };

        Picture::Addons {
            from: from.to_string(),
            path: path.to_string(),
            key,
        }
    }

    fn key(&self) -> &str {
        match self {
            Picture::Addons { key, .. } | Picture::Local { key, .. } => key,
        }
    }

    fn read(&self) -> Result<Vec<u8>, String> {
        match self {
            Picture::Addons { from, path, .. } => addons::preview(from, path),
            Picture::Local { set, index, .. } => set.read(*index),
        }
    }
}

fn picture_of(entry: &Entry, index: usize, file: &str) -> Option<Picture> {
    let Some(local) = &entry.local else {
        return Some(Picture::addons(&entry.origin, file));
    };

    // A package on this computer never has a picture fetched from Add-ons.
    Some(Picture::Local {
        key: format!("{}#{file}", local.stamp),
        set: local.pictures.clone()?,
        index,
    })
}

fn thumb_of(entry: &Entry) -> Option<Picture> {
    match entry.local.as_ref() {
        Some(local) => {
            let set = local.pictures.as_ref()?;
            let index = set.first();
            picture_of(entry, index, &set.list().get(index)?.file)
        }
        None => entry
            .preview
            .as_deref()
            .map(|path| Picture::addons(&entry.origin, path)),
    }
}

fn plain_tier(tier: Tier) -> Tier {
    match tier {
        Tier::Asks(asks) => Tier::Asks(wire::Asks {
            network: asks.network,
            hosts: asks.hosts.iter().map(|host| line(host, HOST_MAX)).collect(),
            read: asks
                .read
                .iter()
                .map(|folder| line(folder, TAG_MAX))
                .collect(),
        }),
        tier => tier,
    }
}

fn loose(entry: &Entry, sandbox_here: bool) -> bool {
    entry
        .tier
        .as_ref()
        .is_some_and(|tier| !(tier.sandboxed() && sandbox_here))
}

fn builds_here(entry: &Entry, platform: &str) -> bool {
    addons::built_for(entry.platforms.as_deref(), platform)
}

fn matches(entry: &Entry, query: &str) -> bool {
    query
        .split_whitespace()
        .all(|word| entry.haystack.contains(&word.to_lowercase()))
}

fn in_tab(entry: &Entry, tab: Tab, updates: &HashSet<String>) -> bool {
    match tab {
        Tab::All => true,
        Tab::Updates => updates.contains(&entry.key),
        tab => Tab::of(entry.kind) == Some(tab),
    }
}

fn selection_in_tab(listing: &Listing, selected: Option<&str>, tab: Tab) -> bool {
    selected
        .and_then(|key| listing.entries.iter().find(|entry| entry.key == key))
        .is_some_and(|entry| in_tab(entry, tab, &listing.updates))
}

#[derive(Default)]
struct Listing {
    /// Off when no index has been read, so the list holds only what's on this computer.
    catalogue: bool,
    /// Settings lists no listing at all.
    unset: bool,
    entries: Vec<Entry>,
    /// By `<kind>/<id>`: the name of a package only a newer rox can install.
    too_new: HashMap<String, String>,
    installed: HashSet<String>,
    updates: HashSet<String>,
    from_file: HashSet<String>,
    unavailable: Option<Unavailable>,
    hosts_unheld: bool,
    platform: String,
    found: HashSet<String>,
    was: HashMap<String, Option<Tier>>,
    on_disk: HashMap<String, Disk>,
    /// The host's plugin generation the packages on this computer were read at.
    host: u64,
}

fn from_a_file(entry: &Entry) -> bool {
    use sha2::{Digest, Sha256};

    let Some(kind) = entry.kind.package() else {
        return false;
    };

    let path = rox_core::settings::package_dir(kind).join(format!("{}.{}", entry.id, kind.ext()));
    let sized = std::fs::symlink_metadata(&path)
        .is_ok_and(|meta| meta.is_file() && meta.len() == entry.bytes);
    if !sized {
        return false;
    }

    let Ok(mut file) = std::fs::File::open(&path) else {
        return false;
    };
    let mut hasher = Sha256::new();
    if std::io::copy(&mut file, &mut hasher).is_err() {
        return false;
    }

    let hex: String = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    hex == entry.sha256
}

/// Each listing's entries in Settings order, so the first that carries a package comes first.
fn entries_of(kept: &[addons::Kept]) -> (Vec<Entry>, HashMap<String, String>) {
    let mut entries = Vec::new();
    let mut too_new = HashMap::new();

    for listed in kept {
        let listing = listed.host();

        for summary in &listed.index.packages {
            let entry = entry(summary);
            let entry = Entry {
                key: addons::entry_key(&listed.key, &entry.package),
                origin: listed.key.clone(),
                listing: listing.clone(),
                ..entry
            };

            if addons::runs_here(&summary.latest.min_rox, CURRENT).is_err() {
                too_new.entry(entry.package).or_insert(entry.name);
                continue;
            }

            entries.push(entry);
        }
    }

    (entries, too_new)
}

fn listing(kept: &[addons::Kept]) -> Listing {
    let (entries, too_new) = entries_of(kept);
    let mut listing = Listing {
        catalogue: !kept.is_empty(),
        unset: !addons::has_listings(),
        entries,
        too_new,
        ..Listing::default()
    };

    // Read before the folders, so a scan that lands between the two lists again.
    listing.host = host::generation();
    let folders = host::loaded();
    add_local(&mut listing.entries, &folders);
    listing.on_disk = disk_paths(&folders);

    let records: Vec<_> = addons::installed()
        .into_iter()
        .filter(|record| addons::from_a_listing(record) && addons::on_disk(record))
        .collect();
    listing.installed = records
        .iter()
        .map(|record| addons::entry_key(&record.origin, &record.key()))
        .collect();

    // Another listing's install of the same package matches its file too, and isn't from a file.
    let recorded: HashSet<String> = records.iter().map(|record| record.key()).collect();
    listing.from_file = listing
        .entries
        .iter()
        .filter(|entry| entry.local.is_none() && !recorded.contains(&entry.package))
        .filter(|entry| from_a_file(entry))
        .map(|entry| entry.key.clone())
        .collect();

    let updates = addons::updates_from(kept);
    listing.was = updates
        .iter()
        .filter(|(_, summary)| summary.tier.is_some())
        .map(|(from, summary)| {
            let tier = addons::installed_tier(summary.kind, &summary.id);
            (addons::entry_key(from, &summary.key()), tier)
        })
        .collect();
    listing.updates = updates
        .iter()
        .map(|(from, summary)| addons::entry_key(from, &summary.key()))
        .collect();

    (listing.unavailable, listing.hosts_unheld) = match rox_plugins::sandbox::support() {
        Support::Sandbox { gaps, .. } => (None, gaps.hosts),
        Support::Unavailable(why) => (Some(why), false),
    };
    listing.platform = addons::platform();

    listing.found = listing
        .entries
        .iter()
        .flat_map(|entry| &entry.programs)
        .filter(|program| rox_plugins::manifest::find_program(program, None).is_some())
        .cloned()
        .collect();

    listing
}

#[derive(Debug, Default, PartialEq)]
struct View {
    hits: Vec<usize>,
    /// Matches the switches leave out.
    hidden: usize,
}

/// rox has no sandbox to offer on this system, so holding back what isn't sandboxed would hold
/// back every package that runs code. What each one can do stays on its row and its card.
fn never_sandboxes(listing: &Listing) -> bool {
    listing.unavailable == Some(Unavailable::Platform)
}

/// The orders the view menu offers. The two counts put the most first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Sort {
    #[default]
    Name,
    Downloads,
    Stars,
}

impl Sort {
    const ALL: [Sort; 3] = [Sort::Name, Sort::Downloads, Sort::Stars];

    fn label(self) -> SharedString {
        match self {
            Sort::Name => rox_i18n::t!("addons-sort-name"),
            Sort::Downloads => rox_i18n::t!("addons-downloads"),
            Sort::Stars => rox_i18n::t!("addons-stars"),
        }
    }

    fn count(self, entry: &Entry) -> Option<u64> {
        match self {
            Sort::Name => None,
            Sort::Downloads => entry.downloads,
            Sort::Stars => entry.stars,
        }
    }

    /// The way a sort runs when it's picked: names from A, counts from the most.
    fn descends_first(self) -> bool {
        self != Sort::Name
    }

    fn stored(self) -> &'static str {
        match self {
            Sort::Name => "name",
            Sort::Downloads => "downloads",
            Sort::Stars => "stars",
        }
    }

    /// A spelling this build doesn't know orders by name.
    fn from_stored(stored: &str) -> Sort {
        Sort::ALL
            .into_iter()
            .find(|sort| sort.stored() == stored)
            .unwrap_or_default()
    }
}

/// What the view menu picks: the order, and what the filtered tabs list besides what's
/// sandboxed and runs here.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Shows {
    unsandboxed: bool,
    other_systems: bool,
    /// Packages on this computer that the index doesn't list.
    only_here: bool,
    sort: Sort,
    descending: bool,
}

/// No filter is on until the user picks one.
impl Default for Shows {
    fn default() -> Self {
        Shows {
            unsandboxed: true,
            other_systems: true,
            only_here: true,
            sort: Sort::Name,
            descending: false,
        }
    }
}

impl Shows {
    fn saved(settings: &Settings) -> Shows {
        Shows {
            unsandboxed: !settings.addons_sandboxed_only,
            other_systems: !settings.addons_runs_here_only,
            only_here: !settings.addons_hide_local,
            sort: Sort::from_stored(&settings.addons_sort),
            descending: settings.addons_descending,
        }
    }

    /// Only what the pick changed from `was` goes in, so the file keeps an edit to the others
    /// made since the window opened.
    fn put(self, was: Shows, file: &mut Settings) {
        if self.unsandboxed != was.unsandboxed {
            file.addons_sandboxed_only = !self.unsandboxed;
        }

        if self.other_systems != was.other_systems {
            file.addons_runs_here_only = !self.other_systems;
        }

        if self.only_here != was.only_here {
            file.addons_hide_local = !self.only_here;
        }

        if self.sort != was.sort {
            file.addons_sort = self.sort.stored().into();
        }

        if self.descending != was.descending {
            file.addons_descending = self.descending;
        }
    }

    fn filtered(self) -> bool {
        !(self.unsandboxed && self.other_systems && self.only_here)
    }
}

fn view(listing: &Listing, tab: Tab, query: &str, shows: Shows, selected: Option<&str>) -> View {
    let filtered = tab.filtered();
    let sandbox_here = listing.unavailable.is_none();
    let unsandboxed = shows.unsandboxed || never_sandboxes(listing);
    let mut view = View::default();
    let mut hits = Vec::new();

    for (ix, entry) in listing.entries.iter().enumerate() {
        if !in_tab(entry, tab, &listing.updates) || !matches(entry, query) {
            continue;
        }

        let loose = filtered && loose(entry, sandbox_here);
        let unbuilt = !builds_here(entry, &listing.platform);
        let only_here = filtered && entry.local.is_some();

        let left_out = (loose && !unsandboxed)
            || (filtered && unbuilt && !shows.other_systems)
            || (only_here && !shows.only_here);
        if left_out && selected != Some(entry.key.as_str()) {
            view.hidden += 1;
            continue;
        }

        hits.push((unbuilt, loose, ix));
    }

    let names: Vec<String> = listing
        .entries
        .iter()
        .map(|entry| entry.name.to_lowercase())
        .collect();
    let turn = |order: std::cmp::Ordering| match shows.descending {
        true => order.reverse(),
        false => order,
    };

    hits.sort_by(|a, b| {
        let by_name = names[a.2].cmp(&names[b.2]);

        match shows.sort {
            // The index groups its entries by kind, which would put one kind first under
            // All. What a filter let through stays after the rest either way round.
            Sort::Name => {
                let rank = match tab {
                    Tab::All => by_name,
                    _ => a.2.cmp(&b.2),
                };
                (a.0, a.1).cmp(&(b.0, b.1)).then(turn(rank))
            }

            // A count ranks on its own, and what has none goes last either way round.
            sort => {
                let count = |hit: &(bool, bool, usize)| sort.count(&listing.entries[hit.2]);
                let (one, other) = (count(a), count(b));

                (one.is_none().cmp(&other.is_none()))
                    .then(turn(one.cmp(&other)))
                    .then(by_name)
            }
        }
    });
    view.hits = hits.into_iter().map(|(_, _, ix)| ix).collect();

    view
}

#[derive(Clone, Debug)]
struct Detail {
    description: String,
    homepage: Option<Link>,
    previews: Vec<Preview>,
    published: String,
    notes: String,
}

fn detail(record: Record, sha256: &str) -> Detail {
    let latest = record
        .versions
        .iter()
        .find(|version| version.sha256 == sha256);

    Detail {
        description: block(&record.description, DESCRIPTION_MAX, DESCRIPTION_LINES),
        homepage: wire::link(&record.homepage),
        previews: record.previews.into_iter().take(RECORD_PREVIEWS).collect(),
        published: latest
            .map(|version| line(&version.published, DATE_MAX))
            .unwrap_or_default(),
        notes: latest
            .map(|version| block(&version.notes, NOTES_MAX, NOTES_LINES))
            .unwrap_or_default(),
    }
}

fn line(text: &str, max: usize) -> String {
    rox_package::text::plain(text, max, false)
}

fn why(problem: &addons::Problem) -> SharedString {
    use addons::Problem;
    use rox_net::download::Failure;

    let detail = |text: &str| line(text, REASON_MAX);
    match problem {
        Problem::Net(failure) => match failure {
            Failure::NoConnection => rox_i18n::t!("addons-why-no-connection"),
            Failure::TimedOut => rox_i18n::t!("addons-why-timed-out"),
            Failure::Refused(status) => {
                rox_i18n::t!("addons-why-refused", status = u64::from(*status))
            }
            Failure::Redirected(_) => rox_i18n::t!("addons-why-redirected"),
            Failure::OverCap(_) => rox_i18n::t!("addons-why-too-large"),
            Failure::SizeOffered { .. } | Failure::RanPast(_) | Failure::Short { .. } => {
                rox_i18n::t!("addons-why-wrong-size")
            }
            Failure::WrongChecksum { .. } => rox_i18n::t!("addons-why-wrong-checksum"),
            Failure::Cancelled => rox_i18n::t!("addons-why-cancelled"),
            Failure::Unreadable(text) => {
                rox_i18n::t!("addons-why-unreadable", detail = detail(text))
            }
            Failure::BadChecksum | Failure::Other(_) => detail(&failure.to_string()).into(),
        },
        Problem::NoIndex => rox_i18n::t!("addons-why-no-index"),
        Problem::NoSuchPackage(id) => rox_i18n::t!("addons-why-no-package", id = id.clone()),
        Problem::TooNew { need, .. } => {
            rox_i18n::t!("addons-why-too-new", version = need.to_string())
        }
        Problem::NoBuild { here, builds } => no_build_words(here, builds),
        Problem::Busy(_) => rox_i18n::t!("addons-why-busy"),
        Problem::Package(text) if text == rox_package::NOT_A_PACKAGE => {
            rox_i18n::t!("addons-why-not-a-package")
        }
        Problem::Package(text) if rox_plugins::kind::refused(text).is_some() => {
            crate::documents::package_reason(text)
        }
        Problem::Package(text) => rox_i18n::t!("addons-why-not-package", detail = detail(text)),
        Problem::Interrupted(_) => rox_i18n::t!("addons-why-interrupted"),
        Problem::Other(text) => detail(text).into(),
    }
}

fn block(text: &str, max: usize, max_lines: usize) -> String {
    let text = rox_package::text::plain(text, max, true);
    let mut lines: Vec<&str> = text.lines().collect();
    if lines.len() > max_lines {
        lines.truncate(max_lines);
        lines.push("...");
    }

    rox_package::text::plain(&lines.join("\n"), max, true)
}

fn kind_icon(kind: Kind) -> &'static str {
    match kind {
        Kind::Workspace => icons::APP_WINDOW,
        Kind::Renderer => icons::MONITOR_PLAY,
        Kind::Plugin => icons::PLUG,
        Kind::Unknown => icons::LAYERS,
    }
}

pub(crate) fn kind_label(kind: Kind) -> SharedString {
    match kind {
        Kind::Workspace => rox_i18n::t!("addons-kind-workspace"),
        Kind::Renderer => rox_i18n::t!("addons-kind-renderer"),
        Kind::Plugin => rox_i18n::t!("addons-kind-plugin"),
        // The index drops a kind this build doesn't know, so no listed entry has one.
        Kind::Unknown => SharedString::default(),
    }
}

enum Shot {
    Loading,
    Ready(Arc<RenderImage>),
    Failed,
}

enum Card {
    Loading,
    Ready(Detail),
    Failed(SharedString),
}

enum Outcome {
    Failed(SharedString),
    Quiet,
}

/// A listing that didn't answer the last refresh.
struct Missed {
    host: String,
    why: SharedString,
    /// Its last saved list is shown in its place.
    saved: bool,
}

/// A package waiting on the Remove confirm, or on its move to the trash.
#[derive(Clone)]
struct Removal {
    key: String,
    id: String,
    name: String,
    disk: Disk,
}

// ── The window ──

struct AddonsWindow {
    player: Option<EntityId>,
    art: Option<Entity<NowPlayingArt>>,
    backdrop: WindowBackdrop,
    find: Entity<InputState>,
    listing: Option<Listing>,
    fresh: bool,
    refreshing: bool,
    generation: u64,
    host_seen: u64,
    relisting: bool,
    failed: Vec<Missed>,
    /// Each listing that answered the last refresh, with how many packages it lists.
    answered: Vec<(String, usize)>,
    /// Some listing answered the last refresh.
    reached: bool,
    tab: Tab,
    query: String,
    shown: Vec<usize>,
    matched: usize,
    shows: Shows,
    hidden: usize,
    compact: bool,
    selected: Option<String>,
    link: Option<Asked>,
    updates_wanted: bool,
    cards: HashMap<String, Card>,
    previews: HashMap<String, Shot>,
    queue: VecDeque<Picture>,
    fetching: usize,
    outcome: Option<(String, Outcome)>,
    cancelled: Option<String>,
    polling: bool,
    removal: Option<Removal>,
    removing: Option<String>,
    /// The detail pane's size, measured the frame before.
    room: Option<(f32, f32)>,
    strip: ScrollHandle,
    focus: FocusHandle,
    confirm_focus: FocusHandle,
    _find_events: Subscription,
    _art_changed: Option<Subscription>,
}

impl AddonsWindow {
    fn new(
        front: Option<(EntityId, Entity<NowPlayingArt>)>,
        link: Option<Asked>,
        tab: Option<Tab>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let find = cx.new(|cx| {
            InputState::new(window, cx).placeholder_key("addons-placeholder", window, cx)
        });
        window.focus(&find.focus_handle(cx));

        let _find_events = cx.subscribe_in(
            &find,
            window,
            |this: &mut Self, _, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change | InputEvent::PressEnter { .. }) {
                    this.refilter(cx);
                }
            },
        );

        let (player, art) = front.unzip();
        let _art_changed = art
            .as_ref()
            .map(|art| cx.observe(art, |_, _, cx| cx.notify()));

        let view = cx.weak_entity();
        cx.set_global(OpenAddons {
            window: window.window_handle(),
            view,
        });

        let mut this = AddonsWindow {
            player,
            art,
            backdrop: WindowBackdrop::default(),
            find,
            listing: None,
            fresh: false,
            refreshing: false,
            generation: 0,
            host_seen: host::generation(),
            relisting: false,
            failed: Vec::new(),
            answered: Vec::new(),
            reached: false,
            tab: first_tab(tab),
            query: String::new(),
            shown: Vec::new(),
            matched: 0,
            shows: Shows::saved(&Settings::load()),
            hidden: 0,
            compact: Settings::load().addons_compact,
            selected: None,
            link,
            updates_wanted: tab == Some(Tab::Updates),
            cards: HashMap::new(),
            previews: HashMap::new(),
            queue: VecDeque::new(),
            fetching: 0,
            outcome: None,
            cancelled: None,
            polling: false,
            removal: None,
            removing: None,
            room: None,
            strip: ScrollHandle::new(),
            focus: cx.focus_handle(),
            confirm_focus: cx.focus_handle(),
            _find_events,
            _art_changed,
        };

        this.load_saved(window, cx);
        this.refresh(window, cx);

        if addons::running(cx).is_some() {
            this.poll_install(cx);
        }

        this
    }

    // ── Loading ──

    fn load_saved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let saved = cx
                .background_executor()
                .spawn(async move {
                    let saved = listing(&addons::load_all());
                    let host = saved.host;
                    let shown = saved.catalogue || saved.unset || !saved.entries.is_empty();

                    (host, shown.then_some(saved))
                })
                .await;

            this.update_in(cx, |this, window, cx| {
                if this.fresh {
                    return;
                }

                let (host, saved) = saved;
                this.host_seen = host;

                if let Some(saved) = saved {
                    this.take(saved, false, window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The scan only reads the folders. A change it finds moves the host's generation,
        // which lists this window again.
        host::rescan(cx);

        self.generation += 1;
        let generation = self.generation;
        self.refreshing = true;
        self.failed.clear();
        cx.notify();

        let refreshing = addons::refresh(cx);
        cx.spawn_in(window, async move |this, cx| {
            let refreshed = refreshing.await;
            let (refreshed, fresh) = cx
                .background_executor()
                .spawn(async move {
                    let fresh = listing(&refreshed.kept);
                    (refreshed, fresh)
                })
                .await;

            this.update_in(cx, |this, window, cx| {
                if this.generation != generation {
                    return;
                }

                this.refreshing = false;
                this.reached = refreshed.fetched > 0;
                this.failed = refreshed
                    .missed
                    .iter()
                    .map(|missed| Missed {
                        host: missed.origin.host().to_string(),
                        why: why(&missed.problem),
                        saved: missed.saved,
                    })
                    .collect();

                // A missed listing's saved list is in `kept` too, so it's left out here.
                this.answered = refreshed
                    .kept
                    .iter()
                    .filter(|kept| {
                        !refreshed
                            .missed
                            .iter()
                            .any(|missed| missed.origin.host() == kept.origin.host())
                    })
                    .map(|kept| (kept.origin.host().to_string(), kept.index.packages.len()))
                    .collect();

                // With every listing failing, what was shown stays.
                match this.reached || refreshed.listings == 0 {
                    true => {
                        this.fresh = true;

                        this.cards
                            .retain(|_, card| !matches!(card, Card::Failed(_)));
                        this.take(fresh, true, window, cx);
                        if let Some(id) = this.selected.clone() {
                            this.select(id, cx);
                        }
                    }
                    false => this.settle_link(true, window, cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn take(
        &mut self,
        listing: Listing,
        settled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.host_seen = listing.host;
        self.listing = Some(listing);

        if self.updates_wanted && self.tabs().contains(&Tab::Updates) {
            self.updates_wanted = false;
            self.tab = Tab::Updates;
        } else if settled {
            self.updates_wanted = false;
        }

        self.keep_tab(cx);
        self.settle_link(settled, window, cx);
    }

    fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.refreshing {
            return;
        }

        cx.spawn_in(window, async move |this, cx| {
            let saved = cx
                .background_executor()
                .spawn(async move {
                    let kept = addons::load_all();
                    (!kept.is_empty()).then(|| listing(&kept))
                })
                .await;

            this.update_in(cx, |this, window, cx| {
                let Some(saved) = saved.filter(|_| !this.refreshing) else {
                    return;
                };

                this.fresh = true;
                this.take(saved, true, window, cx);
            })
            .ok();
        })
        .detach();
    }

    /// Lists again when a package lands on or leaves this computer, the way Settings learns of it.
    fn relist(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.relisting = true;

        cx.spawn_in(window, async move |this, cx| {
            let relisted = cx
                .background_executor()
                .spawn(async move { listing(&addons::load_all()) })
                .await;

            this.update_in(cx, |this, window, cx| {
                this.relisting = false;

                // A refresh under way lists the folders when it lands.
                if this.refreshing {
                    return;
                }

                let nothing = !relisted.catalogue && !relisted.unset && relisted.entries.is_empty();
                if nothing && this.listing.is_none() {
                    this.host_seen = relisted.host;
                    return;
                }

                this.take(relisted, false, window, cx);
                this.reselect(cx);
            })
            .ok();
        })
        .detach();
    }

    /// A package that left takes the selection with it. One still here is read again, since a
    /// copy of it from this computer may have changed.
    fn reselect(&mut self, cx: &mut Context<Self>) {
        let Some(key) = self.selected.clone() else {
            return;
        };

        match self.entry(&key).map(|entry| entry.local.is_some()) {
            None => {
                self.selected = None;
                self.refilter(cx);
            }

            Some(true) => self.select(key, cx),

            Some(false) => {}
        }
    }

    fn start_over(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.listing = None;
        self.fresh = false;
        self.selected = None;
        self.cards.clear();
        self.previews.clear();
        self.queue.clear();
        self.outcome = None;
        self.failed.clear();
        self.reached = false;
        self.refilter(cx);
        self.load_saved(window, cx);
        self.refresh(window, cx);
    }

    /// The Updates tab waits until the listing has some.
    fn want_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.updates_wanted = !self.tabs().contains(&tab);

        if !self.updates_wanted {
            self.pick_tab(tab, cx);
        }
    }

    fn tabs(&self) -> Vec<Tab> {
        tabs(
            self.listing
                .as_ref()
                .map_or(0, |listing| listing.updates.len()),
        )
    }

    fn follow_link(&mut self, asked: Asked, window: &mut Window, cx: &mut Context<Self>) {
        self.link = Some(asked);
        self.settle_link(false, window, cx);
        self.refresh(window, cx);
    }

    fn settle_link(&mut self, settled: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(asked) = self.link.clone() else {
            return;
        };
        let Some(listing) = &self.listing else {
            return;
        };

        // A named listing that hasn't answered yet gets until the refresh settles before another
        // listing's entry stands in.
        let named = |entry: &&Entry| asked.from.as_ref().is_none_or(|from| entry.origin == *from);
        let carries = |entry: &&Entry| entry.package == asked.name;
        let found = listing
            .entries
            .iter()
            .filter(carries)
            .find(named)
            .or_else(|| {
                (settled || asked.from.is_none())
                    .then(|| listing.entries.iter().find(carries))
                    .flatten()
            })
            .map(|entry| (entry.key.clone(), entry.kind));

        if let Some((key, kind)) = found {
            self.link = None;
            if let Some(tab) = Tab::of(kind)
                && self.tab != Tab::All
            {
                self.tab = tab;
            }

            self.selected = Some(key.clone());
            self.find
                .update(cx, |find, cx| find.set_value("", window, cx));
            self.refilter(cx);
            self.select(key, cx);
            return;
        }

        if !settled {
            return;
        }

        self.link = None;
        let message = match listing.too_new.get(&asked.name) {
            Some(name) => rox_i18n::t!("addons-link-too-new", name = name.clone()),
            None => rox_i18n::t!("addons-link-unknown", id = asked.name),
        };
        Toast::new(panel::Tone::Info, message).show(window, cx);
    }

    fn refilter(&mut self, cx: &mut Context<Self>) {
        self.query = self.find.read(cx).value().trim().to_string();

        let Some(listing) = &self.listing else {
            self.shown.clear();
            self.matched = 0;
            self.hidden = 0;
            cx.notify();
            return;
        };

        let view = view(
            listing,
            self.tab,
            &self.query,
            self.shows,
            self.selected.as_deref(),
        );
        self.matched = view.hits.len();
        self.shown = view.hits.into_iter().take(RESULT_LIMIT).collect();
        self.hidden = view.hidden;

        let wanted: Vec<Picture> = self
            .shown
            .iter()
            .filter_map(|&ix| thumb_of(&listing.entries[ix]))
            .collect();
        for picture in wanted {
            self.want_preview(picture, cx);
        }

        cx.notify();
    }

    fn set_compact(&mut self, compact: bool, cx: &mut Context<Self>) {
        self.compact = compact;
        Settings::update(move |s| s.addons_compact = compact);
        cx.notify();
    }

    fn pick_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.tab = tab;

        let kept = self
            .listing
            .as_ref()
            .is_some_and(|listing| selection_in_tab(listing, self.selected.as_deref(), tab));
        if !kept {
            self.selected = None;
        }

        self.refilter(cx);
    }

    fn keep_tab(&mut self, cx: &mut Context<Self>) {
        match self.tabs().contains(&self.tab) {
            true => self.refilter(cx),
            false => self.pick_tab(Tab::All, cx),
        }
    }

    fn entry(&self, key: &str) -> Option<&Entry> {
        self.listing
            .as_ref()?
            .entries
            .iter()
            .find(|entry| entry.key == key)
    }

    fn select(&mut self, id: String, cx: &mut Context<Self>) {
        self.selected = Some(id.clone());
        self.strip.set_offset(gpui::point(px(0.), px(0.)));
        cx.notify();

        // A package on this computer was read when the listing was built, so nothing is fetched.
        let local = self
            .entry(&id)
            .and_then(|entry| Some((entry.clone(), entry.local.as_ref()?.detail.clone())));
        if let Some((entry, detail)) = local {
            let pictures = detail.previews.iter().enumerate();
            for picture in
                pictures.filter_map(|(ix, preview)| picture_of(&entry, ix, &preview.file))
            {
                self.want_preview(picture, cx);
            }

            self.cards.insert(id, Card::Ready(detail));
            return;
        }

        if matches!(
            self.cards.get(&id),
            Some(Card::Loading) | Some(Card::Ready(_))
        ) {
            return;
        }
        let Some((sha256, kind, package, from)) = self.entry(&id).map(|entry| {
            (
                entry.sha256.clone(),
                entry.kind,
                entry.id.clone(),
                entry.origin.clone(),
            )
        }) else {
            return;
        };

        self.cards.insert(id.clone(), Card::Loading);
        let fetching = addons::fetch_record(&from, kind, &package, cx);

        cx.spawn(async move |this, cx| {
            let fetched = fetching.await;
            let card = cx
                .background_executor()
                .spawn(async move { fetched.map(|record| detail(record, &sha256)) })
                .await;

            this.update(cx, |this, cx| {
                let card = match card {
                    Ok(detail) => {
                        for preview in &detail.previews {
                            this.want_preview(Picture::addons(&from, &preview.file), cx);
                        }
                        Card::Ready(detail)
                    }
                    Err(reason) => {
                        log::warn!("addons: record {id}: {reason}");
                        Card::Failed(rox_i18n::t!(
                            "addons-record-failed",
                            reason = why(&reason).to_string()
                        ))
                    }
                };
                this.cards.insert(id, card);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    // ── Previews ──

    fn want_preview(&mut self, picture: Picture, cx: &mut Context<Self>) {
        if self.previews.contains_key(picture.key()) {
            return;
        }

        self.previews
            .insert(picture.key().to_string(), Shot::Loading);
        self.queue.push_back(picture);
        self.pump(cx);
    }

    fn pump(&mut self, cx: &mut Context<Self>) {
        while self.fetching < PREVIEW_JOBS {
            let Some(picture) = self.queue.pop_front() else {
                break;
            };
            let path = picture.key().to_string();
            self.fetching += 1;

            cx.spawn(async move |this, cx| {
                let decoded = cx
                    .background_executor()
                    .spawn(async move {
                        picture.read().and_then(|bytes| {
                            crate::previews::render_image(&bytes, Some(BANNER_SIDE))
                        })
                    })
                    .await;

                this.update(cx, |this, cx| {
                    this.fetching -= 1;

                    let shot = match decoded {
                        Ok(image) => Shot::Ready(image),
                        Err(e) => {
                            log::info!("addons: preview {path}: {e}");
                            Shot::Failed
                        }
                    };
                    this.previews.insert(path, shot);

                    this.pump(cx);
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
    }

    // ── Install ──

    fn install(&mut self, id: String, cx: &mut Context<Self>) {
        let Some((package, from)) = self
            .entry(&id)
            .map(|entry| (entry.package.clone(), entry.origin.clone()))
        else {
            return;
        };

        self.outcome = None;
        self.cancelled = None;

        let installing = addons::install(&package, Some(from), cx);
        self.poll_install(cx);
        cx.notify();

        cx.spawn(async move |this, cx| {
            let outcome = installing.await;
            let quiet = cx
                .update(|cx| rox_panel_api::windows::front_workspace(cx).is_none())
                .unwrap_or(false);

            this.update(cx, |this, cx| {
                match outcome {
                    Ok(installed) => {
                        let key = addons::entry_key(&installed.origin, &installed.key());
                        if let Some(listing) = &mut this.listing {
                            listing.updates.remove(&key);
                            listing.installed.insert(key);
                        }
                        this.keep_tab(cx);

                        if quiet {
                            this.outcome = Some((id, Outcome::Quiet));
                        }
                    }

                    Err(_) if this.cancelled.as_deref() == Some(id.as_str()) => {}

                    Err(reason) => {
                        let reason = why(&reason).to_string();
                        let entry = this.entry(&id);
                        let linked = entry.and_then(|entry| entry.file_host.as_ref());
                        let listing = entry.and_then(|entry| entry.listing.as_ref());
                        let said = match linked.or(listing) {
                            Some(host) => rox_i18n::t!(
                                "addons-install-failed-from",
                                host = host.as_str(),
                                reason = reason
                            ),
                            None => rox_i18n::t!("addons-install-failed", reason = reason),
                        };
                        this.outcome = Some((id, Outcome::Failed(said)));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        if let Some((id, _)) = addons::running(cx) {
            self.cancelled = Some(id);
        }

        addons::cancel(cx);
        cx.notify();
    }

    fn poll_install(&mut self, cx: &mut Context<Self>) {
        if self.polling {
            return;
        }
        self.polling = true;

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL).await;

                let live = this.update(cx, |_, cx| {
                    cx.notify();
                    addons::running(cx).is_some()
                });
                if !matches!(live, Ok(true)) {
                    break;
                }
            }

            this.update(cx, |this, _| this.polling = false).ok();
        })
        .detach();
    }

    // ── Remove ──

    fn ask_remove(&mut self, entry: &Entry, cx: &mut Context<Self>) {
        let disk = self
            .listing
            .as_ref()
            .and_then(|listing| listing.on_disk.get(&entry.package));
        let Some(disk) = disk.cloned() else {
            return;
        };

        self.removal = Some(Removal {
            key: entry.key.clone(),
            id: entry.id.clone(),
            name: entry.name.clone(),
            disk,
        });
        cx.notify();
    }

    /// The way Settings uninstalls: switched off, stopped, its file or folder to the system
    /// trash, then its record, approval, cache and library rows go.
    fn remove(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(removal) = self.removal.take() else {
            return;
        };
        self.refocus(window, cx);

        let (kind, id, key) = (removal.disk.kind, removal.id, removal.key);
        let removing = host::uninstall(kind, &id, crate::duplicates::to_trash, cx);
        self.removing = Some(key.clone());
        self.outcome = None;
        cx.notify();

        cx.spawn(async move |this, cx| {
            let outcome = removing.await;

            this.update(cx, |this, cx| {
                this.removing = None;

                match outcome {
                    Ok(()) => {
                        let stored = rox_core::settings::package_dir(kind)
                            .join(format!("{id}.{}", kind.ext()));
                        addons::forget(&stored, cx);

                        this.cards.remove(&key);
                        if this.selected.as_deref() == Some(key.as_str()) {
                            this.selected = None;
                        }
                    }

                    Err(e) => {
                        let failed = rox_i18n::t!("settings-plugins-uninstall-failed");
                        let said = SharedString::from(format!("{failed}: {e}"));
                        this.outcome = Some((key, Outcome::Failed(said)));
                    }
                }

                this.refilter(cx);
            })
            .ok();
        })
        .detach();
    }

    fn keep(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.removal = None;
        self.refocus(window, cx);
        cx.notify();
    }

    /// Back to the search field, where the window opens. Deferred, since the pressed button
    /// takes focus as the click ends and leaves with the confirm.
    fn refocus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.defer_in(window, |this, window, cx| {
            window.focus(&this.find.focus_handle(cx));
        });
    }

    // ── Drawing ──

    fn search_row(&self, cx: &mut Context<Self>) -> Div {
        let rows = div()
            .id("addons-rows")
            .flex_none()
            .child(panel::icon_choices(
                &[(icons::ROWS_2, false), (icons::ROWS_3, true)],
                self.compact,
                |this: &mut Self, compact, cx| this.set_compact(compact, cx),
                cx,
            ))
            .tooltip(|window, cx| Tooltip::new(rox_i18n::t!("addons-rows-tip")).build(window, cx));

        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(tokens::SPACE_SM)
            .p(tokens::SPACE_SM)
            .border_b_1()
            .border_color(palette::border())
            .child(self.refresh_button(cx))
            .child(div().flex_1().min_w_0().child(Input::new(&self.find)))
            .child(rows)
            .children(websites(addons::websites()))
    }

    /// Refreshes every listing. Its tooltip names each one and how the last refresh went, and a
    /// dot marks a listing that didn't answer: amber when its saved list stands in, red when
    /// nothing does.
    fn refresh_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let dot = match self.failed.iter().any(|missed| !missed.saved) {
            _ if self.refreshing => None,
            true => Some(palette::tone_bad()),
            false => (!self.failed.is_empty()).then(palette::tone_warn),
        };
        let lines = self.refresh_lines();

        div()
            .id("addons-refresh")
            .flex_none()
            .relative()
            .child(
                rox_panel_kit::ui::icon_button(
                    icons::REFRESH_CW,
                    self.refreshing,
                    cx.listener(|this, _, window, cx| {
                        if !this.refreshing {
                            this.refresh(window, cx);
                        }
                    }),
                )
                .keyed("addons-refresh-button"),
            )
            .children(dot.map(|color| {
                div()
                    .absolute()
                    .top(px(1.))
                    .right(px(1.))
                    .size(px(7.))
                    .rounded_full()
                    .border_1()
                    .border_color(palette::bg_elevated())
                    .bg(color)
            }))
            .tooltip(move |window, cx| {
                let lines = lines.clone();

                // A set width and a block per line, or wrapped text measures one line tall.
                Tooltip::element(move |_, _| {
                    div()
                        .w(px(320.))
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .children(lines.iter().map(|(line, faint)| {
                            div()
                                .when(*faint, |line| line.text_color(palette::text_faint()))
                                .child(line.clone())
                        }))
                })
                .build(window, cx)
            })
    }

    /// The refresh button's tooltip, a line per listing. True marks a line to read fainter.
    fn refresh_lines(&self) -> Vec<(SharedString, bool)> {
        if self.refreshing {
            return vec![(rox_i18n::t!("addons-refresh-running"), false)];
        }

        let mut lines = vec![(rox_i18n::t!("addons-refresh-tip"), false)];

        if self.listing.as_ref().is_some_and(|listing| listing.unset) {
            lines.push((rox_i18n::t!("addons-no-listings"), true));
            return lines;
        }

        for (host, count) in &self.answered {
            lines.push((
                rox_i18n::t!(
                    "addons-refresh-fetched",
                    host = host.clone(),
                    count = *count
                ),
                true,
            ));
        }

        for missed in &self.failed {
            let host = missed.host.clone();
            lines.push((
                match missed.saved {
                    true => rox_i18n::t!("addons-unreached-saved", host = host),
                    false => rox_i18n::t!("addons-unreached-missing", host = host),
                },
                false,
            ));
            lines.push((missed.why.clone(), true));
        }

        lines
    }

    fn tab_row(&self, cx: &mut Context<Self>) -> Div {
        let options: Vec<(SharedString, Tab)> = self
            .tabs()
            .into_iter()
            .map(|tab| (tab.label(), tab))
            .collect();

        div()
            .flex_none()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_x(tokens::SPACE_MD)
            .gap_y(tokens::SPACE_XS)
            .px(tokens::SPACE_SM)
            .py(tokens::SPACE_XS)
            .border_b_1()
            .border_color(palette::border())
            .child(panel::choices_shared(
                &options,
                self.tab,
                |this: &mut Self, tab, cx| this.pick_tab(tab, cx),
                cx,
            ))
            .child(self.view_menu(cx))
    }

    /// The sort and the filters in one menu. Its button names the order, and says so when a
    /// filter is off its default.
    fn view_menu(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity().downgrade();
        let shows = self.shows;
        let filtered = self.tab.filtered();
        let sandboxes = !self.listing.as_ref().is_some_and(never_sandboxes);

        let label = match filtered && shows.filtered() {
            true => rox_i18n::t!(
                "addons-view-filtered",
                sort = shows.sort.label().to_string()
            ),
            false => shows.sort.label(),
        };

        menu_button("addons-view", label, icons::LIST_ORDERED).dropdown_menu(
            move |mut menu, _, _| {
                menu = menu.label(rox_i18n::t!("addons-sort"));
                for sort in Sort::ALL {
                    let change = move |shows: &mut Shows| {
                        shows.sort = sort;
                        shows.descending = sort.descends_first();
                    };
                    menu = menu.item(pick(
                        &this,
                        sort.label(),
                        shows.sort == sort,
                        Box::new(change),
                    ));
                }

                menu = menu.separator();
                for (label, descending) in [
                    (rox_i18n::t!("order-ascending"), false),
                    (rox_i18n::t!("order-descending"), true),
                ] {
                    menu = menu.item(pick(
                        &this,
                        label,
                        shows.descending == descending,
                        Box::new(move |shows| shows.descending = descending),
                    ));
                }

                if !filtered {
                    return menu;
                }

                menu = menu.separator().label(rox_i18n::t!("addons-filters"));
                if sandboxes {
                    menu = menu.item(pick(
                        &this,
                        rox_i18n::t!("addons-sandboxed-only"),
                        !shows.unsandboxed,
                        Box::new(|shows| shows.unsandboxed = !shows.unsandboxed),
                    ));
                }
                menu.item(pick(
                    &this,
                    rox_i18n::t!("addons-compatible"),
                    !shows.other_systems,
                    Box::new(|shows| shows.other_systems = !shows.other_systems),
                ))
                .item(pick(
                    &this,
                    rox_i18n::t!("addons-hide-local"),
                    !shows.only_here,
                    Box::new(|shows| shows.only_here = !shows.only_here),
                ))
            },
        )
    }

    fn status_row(&self, cx: &mut Context<Self>) -> Option<Div> {
        let listing = self.listing.as_ref()?;

        // With others listed, each listing that didn't answer is named.
        let lines: Vec<SharedString> = if listing.unset {
            vec![rox_i18n::t!("addons-no-listings")]
        } else if self.failed.is_empty() {
            return None;
        } else if !self.reached {
            vec![match listing.catalogue {
                true => rox_i18n::t!("addons-saved-copy"),
                false => rox_i18n::t!("addons-local-only"),
            }]
        } else {
            self.failed
                .iter()
                .map(|missed| {
                    let host = missed.host.clone();
                    match missed.saved {
                        true => rox_i18n::t!("addons-unreached-saved", host = host),
                        false => rox_i18n::t!("addons-unreached-missing", host = host),
                    }
                })
                .collect()
        };

        Some(
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(tokens::SPACE_SM)
                .px(tokens::SPACE_SM)
                .py(tokens::SPACE_XS)
                .bg(palette::alpha(palette::tone_warn(), 0x18))
                .border_b_1()
                .border_color(palette::border())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .text_xs()
                        .text_color(palette::text())
                        .children(lines),
                )
                .when(!self.failed.is_empty(), |row| {
                    row.child(self.retry_button(cx))
                }),
        )
    }

    fn retry_button(&self, cx: &mut Context<Self>) -> Button {
        Button::new("addons-retry")
            .icon(Icon::default().path(icons::REFRESH_CW))
            .label(rox_i18n::t!("addons-retry"))
            .small()
            .outline()
            .disabled(self.refreshing)
            .on_click(cx.listener(|this, _, window, cx| this.refresh(window, cx)))
    }

    fn centered(line: SharedString) -> Div {
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(tokens::SPACE_SM)
            .p(tokens::SPACE_MD)
            .text_sm()
            .text_center()
            .text_color(palette::text_muted())
            .child(line)
    }

    fn nothing_yet(&self, cx: &mut Context<Self>) -> Div {
        if !self.failed.is_empty() {
            let reasons: Vec<SharedString> = match self.failed.as_slice() {
                [missed] => vec![missed.why.clone()],
                failed => failed
                    .iter()
                    .map(|missed| {
                        rox_i18n::t!(
                            "addons-unreached-why",
                            host = missed.host.clone(),
                            reason = missed.why.to_string()
                        )
                    })
                    .collect(),
            };

            return Self::centered(rox_i18n::t!("addons-unreachable"))
                .child(
                    div()
                        .max_w(px(420.))
                        .flex()
                        .flex_col()
                        .text_xs()
                        .text_color(palette::text_faint())
                        .children(reasons),
                )
                .child(self.retry_button(cx));
        }

        div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .gap(tokens::SPACE_SM)
            .text_sm()
            .text_color(palette::text_muted())
            .child(Spinner::new())
            .child(rox_i18n::t!("addons-loading"))
    }

    fn list(&self, listing: &Listing, cx: &mut Context<Self>) -> Div {
        let column = div()
            .flex_none()
            .w(relative(0.42))
            .min_w(px(260.))
            .max_w(px(400.))
            .h_full()
            .flex()
            .flex_col()
            .border_r_1()
            .border_color(palette::border());

        let hidden = || rox_i18n::t!("addons-hidden", count = self.hidden);

        if self.shown.is_empty() {
            let said = match (self.query.is_empty(), self.hidden > 0) {
                (true, false) => rox_i18n::t!("addons-empty"),
                (true, true) => rox_i18n::t!("addons-filtered"),
                (false, _) => rox_i18n::t!("addons-none", text = self.query.clone()),
            };
            let note = |said: SharedString| {
                div()
                    .max_w(px(320.))
                    .text_xs()
                    .text_color(palette::text_faint())
                    .child(said)
            };

            let mut empty = Self::centered(said);
            if self.hidden > 0 {
                empty = empty.child(note(hidden()));
            }
            if self.hidden > 0 && !self.shows.unsandboxed && listing.unavailable.is_some() {
                empty = empty.child(note(rox_i18n::t!("addons-no-sandbox-here")));
            }

            return column.child(empty);
        }

        let mut rows: Vec<AnyElement> = self
            .shown
            .iter()
            .map(|&ix| self.row(ix, &listing.entries[ix], listing, cx))
            .collect();

        let footnote = |said: SharedString| {
            div()
                .p(tokens::SPACE_SM)
                .text_xs()
                .text_color(palette::text_faint())
                .child(said)
                .into_any_element()
        };
        if self.matched > self.shown.len() {
            rows.push(footnote(rox_i18n::t!(
                "addons-more",
                shown = self.shown.len()
            )));
        }
        if self.hidden > 0 {
            rows.push(footnote(hidden()));
        }

        column.child(
            div()
                .id("addons-list")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .when(!self.compact, |d| {
                    d.p(tokens::SPACE_SM).gap(tokens::SPACE_SM)
                })
                .children(rows),
        )
    }

    fn row(
        &self,
        ix: usize,
        entry: &Entry,
        listing: &Listing,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected = self.selected.as_deref() == Some(entry.key.as_str());
        let id = entry.key.clone();

        let name = div()
            .min_w_0()
            .truncate()
            .text_sm()
            .text_color(palette::text_bright())
            .child(SharedString::from(entry.name.clone()));
        // Where kinds mix, each row says which one it is.
        let kind = self.tab.mixed().then(|| kind_label(entry.kind).to_string());
        let by = (!entry.author.is_empty())
            .then(|| rox_i18n::t!("addons-by", author = entry.author.clone()).to_string());
        let byline = SharedString::from(kind.into_iter().chain(by).collect::<Vec<_>>().join(" "));
        let author = div()
            .flex_1()
            .min_w_0()
            .truncate()
            .text_xs()
            .text_color(palette::text_muted())
            .child(byline);
        let summary = div()
            .flex_1()
            .min_w_0()
            .truncate()
            .text_xs()
            .child(SharedString::from(entry.summary.clone()));
        let standing = if listing.updates.contains(&entry.key) {
            Some(update_mark().into_any_element())
        } else if listing.installed.contains(&entry.key) {
            Some(installed_mark(ix, rox_i18n::t!("addons-installed")).into_any_element())
        } else if entry.local.is_some() {
            let said = rox_i18n::t!("addons-installed-from-file");
            Some(installed_mark(ix, said).into_any_element())
        } else {
            None
        };
        let marks = row_marks(ix, entry, listing);

        let line = || div().flex().items_center().gap(tokens::SPACE_SM).min_w_0();
        let words = div().flex_1().min_w_0().flex().flex_col();
        let count = |icon: &'static str, count: u64| {
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(3.))
                .text_xs()
                .text_color(palette::text_faint())
                .child(
                    svg()
                        .path(icon)
                        .size(px(12.))
                        .text_color(palette::text_faint()),
                )
                .child(SharedString::from(fmt_count(count)))
        };
        let counts = [
            entry.downloads.map(|n| count(icons::DOWNLOAD, n)),
            entry.stars.map(|n| count(icons::STAR, n)),
        ];
        let thumb = thumb_of(entry);
        let picture = self.picture(
            thumb.as_ref().map(Picture::key),
            entry.kind,
            ObjectFit::Cover,
        );

        let row = div()
            .id(("addons-row", ix))
            .flex_none()
            .flex()
            .items_center()
            .w_full()
            .min_w_0()
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| this.select(id.clone(), cx)));

        if self.compact {
            return row
                .gap(tokens::SPACE_SM)
                .px(tokens::SPACE_SM)
                .py(tokens::SPACE_XS)
                .map(|row| match selected {
                    true => row.bg(palette::alpha(palette::accent(), 0x22)),
                    false => row.hover(|row| row.bg(palette::bg_control_hover())),
                })
                .child(picture.w(px(48.)).h(px(36.)))
                .child(
                    words
                        .gap(px(1.))
                        .child(line().child(name).child(author).children(standing))
                        .child(
                            line()
                                .child(summary.text_color(palette::text_faint()))
                                .children(
                                    entry
                                        .listing
                                        .as_deref()
                                        .map(|host| listing_line(host).flex_none().max_w(px(140.))),
                                )
                                .children(marks),
                        ),
                )
                .into_any_element();
        }

        row.gap(tokens::SPACE_MD)
            .p(tokens::SPACE_SM)
            .rounded(tokens::RADIUS)
            .border_1()
            .map(|row| match selected {
                true => row
                    .bg(palette::alpha(palette::accent(), 0x22))
                    .border_color(palette::accent()),
                false => row
                    .bg(palette::alpha(palette::bg_control(), 0x80))
                    .border_color(palette::border())
                    .hover(|row| row.bg(palette::bg_control_hover())),
            })
            .child(picture.w(px(COZY_PICTURE.0)).h(px(COZY_PICTURE.1)))
            .child(
                // The picture's height, with the name at its top edge and the marks at its
                // bottom one. Another listing's line makes the card a line taller.
                words
                    .min_h(px(COZY_PICTURE.1))
                    .justify_between()
                    .child(
                        line()
                            .child(name.flex_1())
                            .children(counts.into_iter().flatten()),
                    )
                    .child(line().child(summary.text_color(palette::text_muted())))
                    .child(
                        line().child(author).child(
                            div()
                                .flex_none()
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .children(standing)
                                .children(marks),
                        ),
                    )
                    .children(entry.listing.as_deref().map(listing_line)),
            )
            .into_any_element()
    }

    fn picture(&self, path: Option<&str>, kind: Kind, fit: ObjectFit) -> Div {
        let frame = div()
            .flex_none()
            .rounded(tokens::RADIUS)
            .overflow_hidden()
            .bg(palette::bg_control())
            .flex()
            .items_center()
            .justify_center();

        match path.and_then(|path| self.previews.get(path)) {
            Some(Shot::Ready(image)) => frame.child(
                img(image.clone())
                    .size_full()
                    .object_fit(fit)
                    .rounded(tokens::RADIUS),
            ),
            _ => frame.child(
                svg()
                    .path(kind_icon(kind))
                    .size(px(18.))
                    .text_color(palette::text_faint()),
            ),
        }
    }

    fn shape(&self, path: &str) -> f32 {
        let Some(Shot::Ready(image)) = self.previews.get(path) else {
            return SHAPE_WAITING;
        };
        let size = image.size(0);

        (size.width.0.max(1) as f32 / size.height.0.max(1) as f32).clamp(0.4, 4.)
    }

    fn detail_pane(&self, cx: &mut Context<Self>) -> AnyElement {
        let pane = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(self.room_probe(cx));

        let Some(entry) = self.selected.as_deref().and_then(|id| self.entry(id)) else {
            return pane
                .child(Self::centered(rox_i18n::t!("addons-pick")))
                .into_any_element();
        };
        let card = self.cards.get(&entry.key);
        let detail = match card {
            Some(Card::Ready(detail)) => Some(detail),
            _ => None,
        };

        let previews: Vec<Preview> = match detail {
            Some(detail) if !detail.previews.is_empty() => detail.previews.clone(),
            _ => entry
                .preview
                .iter()
                .map(|file| Preview {
                    file: file.clone(),
                    ..Preview::default()
                })
                .collect(),
        };

        // The pictures sit beside the words where the pane is wide enough for both.
        let padding = 2. * f32::from(tokens::SPACE_MD);
        let columns = self.room.and_then(|(room_w, _)| beside(room_w));
        let pictures = self.room.and_then(|(room_w, room_h)| {
            let (across, tallest) = match columns {
                Some((across, _)) => (across, room_h * LEAD_TALLEST_BESIDE),
                None => (room_w - padding, room_h * LEAD_TALLEST),
            };
            let strip = room_h * STRIP_TALLEST;

            self.banner(&previews, entry, cx.entity_id(), (across, tallest, strip))
        });

        let mut words = div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .min_w_0()
            .child(self.header(entry, cx))
            .children(self.standing(entry, cx))
            .child(stats(entry, detail));

        let listing = self.listing.as_ref();
        if let Some(moved) = listing.and_then(|listing| moved(entry, listing)) {
            words = words.child(moved_block(moved));
        }

        if !entry.summary.is_empty() && entry.local.is_none() {
            words = words.child(
                div()
                    .text_sm()
                    .text_color(palette::text())
                    .child(SharedString::from(entry.summary.clone())),
            );
        }

        words = match card {
            Some(Card::Ready(detail)) if !detail.description.is_empty() => words.child(
                div()
                    .text_sm()
                    .text_color(palette::text_muted())
                    .child(SharedString::from(detail.description.clone())),
            ),
            Some(Card::Loading) => words.child(
                div()
                    .flex()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(Spinner::new())
                    .child(rox_i18n::t!("addons-record-loading")),
            ),
            Some(Card::Failed(line)) => words.child(
                div()
                    .text_xs()
                    .text_color(palette::tone_bad())
                    .child(line.clone()),
            ),
            _ => words,
        };

        words = words.children(listing.and_then(|listing| runs_block(entry, listing)));
        words = words.child(self.facts(entry, detail, cx));

        if let Some(detail) = detail.filter(|detail| !detail.notes.is_empty()) {
            words = words
                .child(
                    div()
                        .pt(tokens::SPACE_SM)
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(rox_i18n::t!("addons-notes")),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(palette::text())
                        .child(SharedString::from(detail.notes.clone())),
                );
        }

        // Widths are in pixels where the pane is measured: under `max_w` a paragraph was laid
        // out for the pane's width and drawn at the cap, a line taller than its box. Words
        // with no pictures keep to a width that reads.
        let page = div().p(tokens::SPACE_MD);
        let page = match (pictures, columns, self.room) {
            (Some(pictures), Some((across, beside)), _) => page
                .flex()
                .items_start()
                .gap(px(BESIDE_GAP))
                .child(pictures.flex_none().w(px(across)))
                .child(words.flex_none().w(px(beside))),
            (pictures, _, room) => {
                let page = page.flex().flex_col().gap(tokens::SPACE_SM);
                let page = match (room, pictures.is_some()) {
                    (Some((room_w, _)), true) => page.w(px(room_w)),
                    (Some((room_w, _)), false) => page.w(px(room_w.min(f32::from(PAGE_MAX_W)))),
                    (None, _) => page.w_full().max_w(PAGE_MAX_W),
                };

                page.children(pictures).child(words)
            }
        };
        let mut scrolled = div()
            .id("addons-detail")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(page);
        scrolled.style().restrict_scroll_to_axis = Some(true);

        pane.child(scrolled).into_any_element()
    }

    /// A notify made while the window draws is dropped, so the size lands after the frame.
    fn room_probe(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity().downgrade();
        let room = self.room;

        canvas(
            move |bounds, _, cx| {
                let measured = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                if room == Some(measured) {
                    return;
                }

                let this = this.clone();
                cx.defer(move |cx| {
                    this.update(cx, |this, cx| {
                        this.room = Some(measured);
                        cx.notify();
                    })
                    .ok();
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }

    /// A package's pictures in `across` pixels: one fills the width, two share it, and from
    /// three the first leads a row of the rest. `tallest` bounds the first and `strip` the row.
    fn banner(
        &self,
        previews: &[Preview],
        entry: &Entry,
        view: EntityId,
        (across, tallest, strip): (f32, f32, f32),
    ) -> Option<Div> {
        let set = match &entry.local {
            Some(local) => local.pictures.clone()?,
            None => crate::previews::Set::of_addons(&entry.name, &entry.origin, previews)?,
        };
        let first = set.first();
        let key = |ix: usize| {
            picture_of(entry, ix, &previews[ix].file)
                .map(|picture| picture.key().to_string())
                .unwrap_or_default()
        };

        let order: Vec<usize> = std::iter::once(first)
            .chain((0..previews.len()).filter(|ix| *ix != first))
            .collect();
        let shapes: Vec<f32> = order.iter().map(|ix| self.shape(&key(*ix))).collect();

        let shot = |n: usize| {
            let (index, set) = (order[n], set.clone());

            div()
                .id(("addons-preview", index))
                .cursor_pointer()
                .child(
                    self.picture(Some(&key(index)), entry.kind, ObjectFit::Cover)
                        .size_full(),
                )
                .on_click(move |_, _, cx| crate::previews::open(set.clone(), index, cx))
        };
        let gap = f32::from(tokens::SPACE_SM);
        let banner = div().flex().flex_col().gap(tokens::SPACE_SM);

        // Heights are in pixels from the measured pane. One from `aspect_ratio` in this
        // scrolled page drew no picture at some window sizes. A pane too short for a
        // picture's shape crops it.
        let shape = shapes[0].max(SHAPE_WIDE);
        let tall = |across: f32| (across / shape).min(tallest).max(0.).floor();

        // Two pictures share the width. One under the other as a lone thumbnail read as a
        // mistake.
        if order.len() == 2 {
            let tall = tall((across - gap) / 2.);
            let pair = div()
                .flex()
                .gap(tokens::SPACE_SM)
                .children((0..2).map(|n| shot(n).flex_1().min_w_0().h(px(tall))));

            return Some(banner.child(pair));
        }

        let lead = shot(0).w_full().h(px(tall(across)));
        if order.len() == 1 {
            return Some(banner.child(lead));
        }

        let (strip_h, scrolls) = strip_height(&shapes[1..], across, strip);
        let cells = (1..order.len()).map(|n| {
            let wide = px((STRIP_H * shapes[n]).round());
            let cell = shot(n).h(px(strip_h));

            match scrolls {
                true => cell.flex_none().w(wide),
                false => cell.flex_grow().flex_shrink().flex_basis(wide).min_w_0(),
            }
        });
        let row = div().w_full().flex().gap(tokens::SPACE_SM).children(cells);
        if !scrolls {
            return Some(banner.child(lead).child(row));
        }

        // A wheel over the row moves it sideways, and moves the page once the row is at its
        // end. Left to gpui, the row and the page each take the other's axis and both move.
        let sideways = self.strip.clone();
        let mut row = row
            .id("addons-previews")
            .overflow_x_scroll()
            .track_scroll(&self.strip)
            .on_scroll_wheel(move |event: &ScrollWheelEvent, _, cx| {
                let delta = event.delta.pixel_delta(px(20.));
                if delta.x != px(0.) {
                    return;
                }

                let was = sideways.offset();
                let reach = sideways.max_offset().width;
                let x = (was.x + delta.y).clamp(-reach, px(0.));
                if x == was.x {
                    return;
                }

                sideways.set_offset(gpui::point(x, was.y));
                cx.stop_propagation();
                cx.notify(view);
            });
        row.style().restrict_scroll_to_axis = Some(true);

        Some(banner.child(lead).child(row))
    }

    fn header(&self, entry: &Entry, cx: &mut Context<Self>) -> Div {
        let size = fmt_bytes(entry.bytes);
        let size: Option<SharedString> = match &entry.file_host {
            Some(host) => Some(rox_i18n::t!(
                "addons-size-from",
                size = size,
                host = host.as_str()
            )),
            // A folder has no one file to measure.
            None if entry.local.is_some() && entry.bytes == 0 => None,
            None => Some(size.into()),
        };

        div()
            .flex()
            .items_start()
            .gap(tokens::SPACE_MD)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_xl()
                            .text_color(palette::text_bright())
                            .child(SharedString::from(entry.name.clone())),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(tokens::SPACE_XS)
                            .text_xs()
                            .text_color(palette::text_muted())
                            .child(kind_label(entry.kind))
                            .when(!entry.author.is_empty(), |d| {
                                d.child(rox_i18n::t!("addons-by", author = entry.author.clone()))
                            }),
                    )
                    .children(entry.listing.as_deref().map(listing_line)),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .items_end()
                    .gap(tokens::SPACE_XS)
                    .child(self.action(entry, cx))
                    .children(size.map(|size| {
                        div()
                            .text_xs()
                            .text_color(palette::text_faint())
                            .child(size)
                    })),
            )
    }

    fn action(&self, entry: &Entry, cx: &mut Context<Self>) -> AnyElement {
        let listing = self.listing.as_ref();
        let installed = listing.is_some_and(|listing| listing.installed.contains(&entry.key));
        let update = listing.is_some_and(|listing| listing.updates.contains(&entry.key));
        let unbuilt = listing.is_some_and(|listing| !builds_here(entry, &listing.platform));
        let running = addons::running(cx);

        if let Some((key, progress)) = &running
            && *key == entry.key
        {
            return Button::new("addons-cancel")
                .icon(Icon::default().path(icons::STOP))
                .label(rox_i18n::t!("addons-cancel"))
                .outline()
                .disabled(progress.stopping())
                .on_click(cx.listener(|this, _, _, cx| this.cancel(cx)))
                .into_any_element();
        }

        if installed && !update {
            let said = rox_i18n::t!("addons-installed");
            return row_mark(icons::CHECK, said).into_any_element();
        }

        // Nothing here installs it: its Settings page is where it's switched on or removed.
        if entry.local.is_some() {
            let page = match entry.kind {
                Kind::Renderer => crate::panels::canvas::RENDERERS_PAGE,
                _ => crate::needs::PLUGINS_PAGE,
            };
            return crate::needs::button(&crate::needs::Act::Page(page), &entry.key);
        }

        let label = match update {
            true => rox_i18n::t!("addons-update"),
            false => rox_i18n::t!("addons-install"),
        };
        let id = entry.key.clone();

        Button::new("addons-install")
            .icon(Icon::default().path(icons::DOWNLOAD))
            .label(label)
            .primary()
            .disabled(running.is_some() || unbuilt)
            .on_click(cx.listener(move |this, _, _, cx| this.install(id.clone(), cx)))
            .into_any_element()
    }

    /// What the button can't say: how far a download is, why it's off, how the last try went.
    fn standing(&self, entry: &Entry, cx: &mut Context<Self>) -> Option<Div> {
        let listing = self.listing.as_ref();
        let has = |keys: fn(&Listing) -> &HashSet<String>| {
            listing.is_some_and(|listing| keys(listing).contains(&entry.key))
        };
        let update = has(|listing| &listing.updates);
        let settled = has(|listing| &listing.installed) && !update;
        let running = addons::running(cx);

        let said = |text: SharedString, color: Rgba| {
            div()
                .text_xs()
                .text_color(color)
                .child(text)
                .into_any_element()
        };
        let muted = palette::text_muted();
        let mut lines: Vec<AnyElement> = Vec::new();

        if let Some(words) = listing.and_then(|l| unstable_words(entry, &l.platform)) {
            lines.push(said(words, palette::tone_warn()));
        }

        match &running {
            Some((key, progress)) if *key == entry.key => {
                let done = fmt_bytes(progress.done());
                let total = fmt_bytes(progress.total());
                let far = rox_i18n::t!("addons-downloading", done = done, total = total);

                lines.push(
                    div()
                        .flex()
                        .items_center()
                        .gap(tokens::SPACE_SM)
                        .child(div().flex_1().min_w_0().child(bar(progress.fraction())))
                        .child(div().flex_none().child(said(far, muted)))
                        .into_any_element(),
                );
            }

            _ if settled => {}

            _ => {
                if let Some(other) = running.as_ref().and_then(|(key, _)| self.entry(key)) {
                    lines.push(said(
                        rox_i18n::t!("addons-busy", name = other.name.clone()),
                        muted,
                    ));
                }
                if let Some(listing) = listing.filter(|l| !builds_here(entry, &l.platform)) {
                    let builds = entry.platforms.as_deref().unwrap_or_default();
                    lines.push(said(no_build_words(&listing.platform, builds), muted));
                }
                let local = entry.local.is_some();
                if (local || has(|listing| &listing.from_file)) && !update {
                    lines.push(self.file_line(entry, cx));
                }
            }
        }

        match &self.outcome {
            Some((key, Outcome::Failed(line))) if *key == entry.key => {
                lines.push(said(line.clone(), palette::tone_bad()));
            }
            Some((key, Outcome::Quiet)) if *key == entry.key => {
                lines.push(said(rox_i18n::t!("addons-installed-quiet"), muted));
            }
            _ => {}
        }

        (!lines.is_empty()).then(|| {
            div()
                .flex()
                .flex_col()
                .gap(tokens::SPACE_XS)
                .children(lines)
        })
    }

    fn file_line(&self, entry: &Entry, cx: &mut Context<Self>) -> AnyElement {
        let disk = self
            .listing
            .as_ref()
            .and_then(|listing| listing.on_disk.get(&entry.package));
        let removing = self.removing.as_deref() == Some(entry.key.as_str());

        let controls = disk.map(|disk| {
            let path = disk.path.clone();
            let key = entry.key.clone();

            div()
                .flex()
                .items_center()
                .gap(tokens::SPACE_XS)
                .child(small_button(
                    rox_i18n::t!("settings-common-reveal"),
                    icons::FOLDER,
                    false,
                    move |_, _, cx| {
                        rox_core::desktop::reveal_path(cx, "addons: reveal package", &path);
                    },
                ))
                .child(small_button(
                    rox_i18n::t!("settings-common-remove"),
                    icons::TRASH,
                    removing,
                    cx.listener(move |this, _, _, cx| {
                        if let Some(entry) = this.entry(&key).cloned() {
                            this.ask_remove(&entry, cx);
                        }
                    }),
                ))
        });

        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(tokens::SPACE_SM)
            .text_xs()
            .text_color(palette::text_muted())
            .child(rox_i18n::t!("addons-installed-from-file"))
            .children(controls)
            .into_any_element()
    }

    fn confirm_overlay(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let removal = self.removal.as_ref()?;

        // Take focus unless it's already inside, so Escape and Enter reach the confirm.
        if !self.confirm_focus.contains_focused(window, cx) {
            window.focus(&self.confirm_focus);
        }

        let body = match (removal.disk.kind, removal.disk.package) {
            (rox_plugins::Kind::Renderer, true) => {
                rox_i18n::t!("settings-plugins-uninstall-renderer-package-body")
            }
            (rox_plugins::Kind::Renderer, false) => {
                rox_i18n::t!("settings-plugins-uninstall-renderer-body")
            }
            (rox_plugins::Kind::Plugin, true) => {
                rox_i18n::t!("settings-plugins-uninstall-package-body")
            }
            (rox_plugins::Kind::Plugin, false) => rox_i18n::t!("settings-plugins-uninstall-body"),
        };
        let data = rox_core::settings::plugin_data_dir(&removal.id);
        let kept = (removal.disk.kind == rox_plugins::Kind::Plugin && data.is_dir()).then(|| {
            let path = data.to_string_lossy().into_owned();
            rox_i18n::t!("settings-plugins-uninstall-data", path = path)
        });
        let line = |text: SharedString| {
            div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(text)
        };

        let card = dialog_card(
            "addons-remove-confirm",
            div()
                .flex()
                .flex_col()
                .gap(tokens::SPACE_MD)
                .child(div().child(rox_i18n::t!(
                    "settings-plugins-remove-title",
                    name = removal.name.clone()
                )))
                .child(line(body))
                .children(kept.map(line)),
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .justify_end()
                .gap(tokens::SPACE_SM)
                .child(dialog_button(
                    rox_i18n::t!("workspace-dialog-cancel"),
                    true,
                    cx.listener(|this, _, window, cx| this.keep(window, cx)),
                ))
                .child(dialog_button(
                    rox_i18n::t!("settings-common-remove"),
                    false,
                    cx.listener(|this, _, window, cx| this.remove(window, cx)),
                )),
        )
        .w(px(CONFIRM_W));

        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .p(tokens::SPACE_MD)
                .bg(gpui::rgba(0x00000066))
                .track_focus(&self.confirm_focus)
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    // Enter on a remove means no, as it does on Settings' confirms.
                    if matches!(event.keystroke.key.as_str(), "escape" | "enter") {
                        this.keep(window, cx);
                        cx.stop_propagation();
                    }
                }))
                .child(card),
        )
    }

    /// The listing `from` names first, else the first that carries it.
    fn carried(&self, package: &str, from: &str) -> Option<&Entry> {
        let entries = &self.listing.as_ref()?.entries;
        let carries = |entry: &&Entry| entry.package == package;

        entries
            .iter()
            .filter(carries)
            .find(|entry| entry.origin == from)
            .or_else(|| entries.iter().find(carries))
    }

    fn needed(&self, id: &str, from: &str, cx: &mut Context<Self>) -> AnyElement {
        let listed = self.carried(id, from).cloned();
        let need = crate::needs::for_addons(id, from);

        let Some(need) = need else {
            let name = match &listed {
                Some(entry) => rox_i18n::t!(
                    "need-ready",
                    name = entry.name.clone(),
                    kind = kind_label(entry.kind).to_string()
                ),
                None => rox_i18n::t!("need-ready-bare", id = id),
            };
            return div().child(name).into_any_element();
        };

        let button = match (&need.act, &listed) {
            (Some(crate::needs::Act::Addons(..)), Some(listed)) => {
                let package = listed.key.clone();
                let unbuilt = self
                    .listing
                    .as_ref()
                    .is_some_and(|listing| !builds_here(listed, &listing.platform));
                Some(
                    Button::new(SharedString::from(format!("addons-need-{package}")))
                        .icon(Icon::default().path(icons::DOWNLOAD))
                        .label(rox_i18n::t!("addons-install"))
                        .xsmall()
                        .outline()
                        .disabled(addons::running(cx).is_some() || unbuilt)
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.install(package.clone(), cx)),
                        )
                        .into_any_element(),
                )
            }

            (Some(crate::needs::Act::Addons(..)), None) | (None, _) => None,

            (Some(act), _) => Some(crate::needs::button(act, id)),
        };

        let sandbox_here = self
            .listing
            .as_ref()
            .is_some_and(|listing| listing.unavailable.is_none());
        let tier = listed
            .as_ref()
            .filter(|entry| loose(entry, sandbox_here))
            .and_then(|entry| entry.tier.as_ref())
            .map(|tier| {
                let (icon, said, color) = tier_words(tier, sandbox_here);
                mark(icon, said, color)
            });

        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(tokens::SPACE_SM)
            .child(div().child(need.words.clone()))
            .children(tier)
            .children(button)
            .into_any_element()
    }

    fn source(&self, entry: &Entry, cx: &mut Context<Self>) -> AnyElement {
        let copied = entry.source.clone();

        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(tokens::SPACE_SM)
            .child(SharedString::from(entry.source.clone()))
            .child(
                Button::new("addons-copy-source")
                    .icon(Icon::default().path(icons::COPY))
                    .label(rox_i18n::t!("settings-common-copy"))
                    .xsmall()
                    .outline()
                    .on_click(
                        cx.listener(move |_, _, window, cx| {
                            toast::copy(copied.clone(), window, cx)
                        }),
                    ),
            )
            .children(entry.source_url.clone().map(link_view))
            .into_any_element()
    }

    fn facts(&self, entry: &Entry, detail: Option<&Detail>, cx: &mut Context<Self>) -> Div {
        let mut facts: Vec<(SharedString, AnyElement)> = Vec::new();

        if let Some(platforms) = entry.platforms.as_ref().filter(|keys| !keys.is_empty()) {
            facts.push((
                rox_i18n::t!("addons-platforms"),
                platform_list(platforms).into_any_element(),
            ));
        }
        if !entry.tags.is_empty() {
            facts.push((
                rox_i18n::t!("addons-tags"),
                div()
                    .flex()
                    .flex_wrap()
                    .gap(tokens::SPACE_XS)
                    .children(entry.tags.iter().map(|tag| {
                        div()
                            .px(tokens::SPACE_SM)
                            .rounded_full()
                            .bg(palette::bg_control())
                            .child(SharedString::from(tag.clone()))
                    }))
                    .into_any_element(),
            ));
        }
        if !entry.license.is_empty() {
            facts.push((
                rox_i18n::t!("addons-license"),
                SharedString::from(entry.license.clone()).into_any_element(),
            ));
        }

        if !entry.requires.is_empty() {
            let needs: Vec<AnyElement> = entry
                .requires
                .iter()
                .map(|id| self.needed(id, &entry.origin, cx))
                .collect();
            facts.push((
                rox_i18n::t!("addons-needs"),
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .children(needs)
                    .into_any_element(),
            ));
        }

        if !entry.programs.is_empty() {
            let found = self.listing.as_ref().map(|listing| &listing.found);
            let rows = entry.programs.iter().map(|program| {
                let status = match found.is_some_and(|found| found.contains(program)) {
                    true => rox_i18n::t!("settings-plugins-card-program-found"),
                    false => rox_i18n::t!("settings-plugins-card-program-missing"),
                };

                div()
                    .flex()
                    .flex_wrap()
                    .gap(tokens::SPACE_XS)
                    .child(SharedString::from(program.clone()))
                    .child(div().text_color(palette::text_muted()).child(status))
            });
            facts.push((
                rox_i18n::t!("settings-plugins-card-programs"),
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .children(rows)
                    .into_any_element(),
            ));
        }

        if !entry.source.is_empty() {
            facts.push((rox_i18n::t!("addons-source"), self.source(entry, cx)));
        }

        if let Some(homepage) = detail.and_then(|d| d.homepage.clone()) {
            facts.push((rox_i18n::t!("addons-homepage"), link_view(homepage)));
        }

        div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_XS)
            .pt(tokens::SPACE_SM)
            .text_xs()
            .children(facts.into_iter().map(|(label, value)| {
                div()
                    .flex()
                    .items_start()
                    .gap(tokens::SPACE_SM)
                    .child(
                        div()
                            .flex_none()
                            .w(px(96.))
                            .text_color(palette::text_muted())
                            .child(label),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_color(palette::text())
                            .child(value),
                    )
            }))
    }
}

fn stats(entry: &Entry, detail: Option<&Detail>) -> Div {
    let published = detail.map(|d| d.published.clone()).unwrap_or_default();
    let stats = [
        (rox_i18n::t!("addons-version"), Some(entry.version.clone())),
        (rox_i18n::t!("addons-published"), Some(published)),
        (
            rox_i18n::t!("addons-downloads"),
            entry.downloads.map(fmt_count),
        ),
        (rox_i18n::t!("addons-stars"), entry.stars.map(fmt_count)),
    ];
    let shown = stats
        .into_iter()
        .filter_map(|(label, value)| Some((label, value.filter(|value| !value.is_empty())?)));

    div()
        .flex()
        .flex_wrap()
        .gap(tokens::SPACE_XS)
        .children(shown.map(|(label, value)| {
            div()
                .flex_auto()
                .flex()
                .flex_col()
                .px(tokens::SPACE_SM)
                .py(tokens::SPACE_XS)
                .rounded(tokens::RADIUS)
                .bg(palette::alpha(palette::bg_control(), 0x80))
                .child(
                    div()
                        .truncate()
                        .text_sm()
                        .text_color(palette::text_bright())
                        .child(SharedString::from(value)),
                )
                .child(
                    div()
                        .truncate()
                        .text_xs()
                        .text_color(palette::text_faint())
                        .child(label),
                )
        }))
}

/// One listing's site opens from the globe. Several are named in a menu under it.
fn websites(sites: Vec<(String, String)>) -> Option<AnyElement> {
    let tip = |window: &mut Window, cx: &mut App| {
        Tooltip::new(rox_i18n::t!("addons-website-tip")).build(window, cx)
    };

    if let [(_, url)] = sites.as_slice() {
        let url = url.clone();
        let button = div()
            .id("addons-website")
            .flex_none()
            .child(
                rox_panel_kit::ui::icon_button(icons::GLOBE, false, move |_, _, cx| {
                    rox_core::desktop::open_url(cx, "addons: open the website", &url)
                })
                .keyed("addons-website-button"),
            )
            .tooltip(tip);

        return Some(button.into_any_element());
    }

    if sites.is_empty() {
        return None;
    }

    let menu = menu_button("addons-websites", SharedString::default(), icons::GLOBE)
        .tooltip(tip)
        .dropdown_menu(move |mut menu, _, _| {
            for (host, url) in &sites {
                let url = url.clone();
                menu = menu.item(
                    PopupMenuItem::new(SharedString::from(host.clone())).on_click(
                        move |_, _, cx| {
                            rox_core::desktop::open_url(cx, "addons: open a website", &url)
                        },
                    ),
                );
            }

            menu
        });

    Some(menu.into_any_element())
}

/// The listing an entry comes from, where it isn't rox's own.
fn listing_line(host: &str) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(3.))
        .min_w_0()
        .text_xs()
        .text_color(palette::text_faint())
        .child(Icon::default().path(icons::GLOBE).xsmall())
        .child(
            div()
                .min_w_0()
                .truncate()
                .child(SharedString::from(host.to_string())),
        )
}

fn row_mark(icon: &'static str, label: SharedString) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(2.))
        .text_xs()
        .text_color(palette::accent())
        .child(Icon::default().path(icon).xsmall())
        .child(label)
}

/// A check that says on hover how the package got here.
fn installed_mark(ix: usize, said: SharedString) -> Stateful<Div> {
    icon_mark(
        ("addons-installed", ix),
        icons::CHECK,
        palette::accent(),
        move |window, cx| Tooltip::new(said.clone()).build(window, cx),
    )
}

fn update_mark() -> Div {
    row_mark(icons::ARROW_UP, rox_i18n::t!("addons-update-available"))
        .px(tokens::SPACE_XS)
        .rounded_full()
        .bg(palette::accent())
        .text_color(palette::text_on_accent())
}

type Change = Box<dyn Fn(&mut Shows)>;

fn pick(
    this: &WeakEntity<AddonsWindow>,
    label: SharedString,
    checked: bool,
    change: Change,
) -> PopupMenuItem {
    let this = this.clone();

    PopupMenuItem::new(label)
        .checked(checked)
        .on_click(move |_, _, cx| {
            this.update(cx, |this, cx| {
                let was = this.shows;
                change(&mut this.shows);
                let shows = this.shows;
                Settings::update(move |s| shows.put(was, s));
                this.refilter(cx);
            })
            .ok();
        })
}

impl Render for AddonsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let player = self.player.unwrap_or_else(|| cx.entity().entity_id());
        palette::note_focus(player, window.is_window_active(), cx);

        // Settings learns of an install or removal from the same number.
        if self.host_seen != host::generation() && !self.relisting && !self.refreshing {
            self.relist(window, cx);
        }

        // Build inside the closure: anything built outside paints untinted.
        panel::window_body(player, || {
            let backdrop = match &self.art {
                Some(art) => self.backdrop.layer(art, window, cx),
                None => None,
            };
            let body: AnyElement = match &self.listing {
                Some(listing) => div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_row()
                    .child(self.list(listing, cx))
                    .child(self.detail_pane(cx))
                    .into_any_element(),
                None => self.nothing_yet(cx).into_any_element(),
            };

            div()
                .relative()
                .size_full()
                .flex()
                .flex_col()
                .bg(palette::bg_elevated())
                .text_color(palette::text())
                .text_sm()
                .children(backdrop)
                .track_focus(&self.focus)
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key != "escape" {
                        return;
                    }

                    match this.removal.is_some() {
                        true => this.keep(window, cx),
                        false => window.remove_window(),
                    }
                }))
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .flex()
                        .flex_col()
                        .bg(palette::bg_elevated())
                        .child(self.search_row(cx))
                        .when(self.listing.is_some(), |d| d.child(self.tab_row(cx)))
                        .children(self.status_row(cx))
                        .child(body),
                )
                .children(self.confirm_overlay(window, cx))
                .into_any_element()
        })
    }
}

#[cfg(test)]
mod tests;
