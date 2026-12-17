//! Every entry is a stranger's text and pictures: text is cleaned and capped, pictures capped.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, AnyWindowHandle, App, Bounds, Context, Div, Entity, EntityId, FocusHandle,
    Focusable as _, Global, KeyDownEvent, ObjectFit, Pixels, RenderImage, Rgba, SharedString,
    Subscription, WeakEntity, Window, div, img, prelude::*, px, relative, size, svg,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::tooltip::Tooltip;
use gpui_component::{Disableable as _, Icon, Sizable as _};
use rox_panel_api::spin::Spinner;

use rox_core::fmt::{fmt_bytes, fmt_count};
use rox_core::settings::Settings;
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_net::sources::addons::{self as wire, Index, Kind, Link, Record, Summary, Tier, is_slug};
use rox_panel_api::panel;
use rox_panel_api::toast::{self, Toast};
use rox_plugins::sandbox::{Support, Unavailable};
use rox_services::backdrop::{NowPlayingArt, WindowBackdrop};

use crate::addons;
use crate::startup::updates::CURRENT;
use rox_package::preview::Preview;
use rox_panel_kit::PlaceholderKey as _;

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

/// A picture narrower than this shares its line, or is cropped to it when it's alone.
const SHAPE_WIDE: f32 = 1.2;
const LINE_MAX: usize = 4;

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
    open_on(None, false, cx);
}

pub(crate) fn open_updates(cx: &mut App) {
    open_on(None, true, cx);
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
    if let Some((kind, id)) = wire::parse_name(name) {
        open_on(Some(wire::name(kind, id)), false, cx);
    }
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

    open_on(Some(name), false, cx);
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

/// Deferred: reading the front workspace for the tint mid-update would panic.
fn open_on(select: Option<String>, updates: bool, cx: &mut App) {
    cx.defer(move |cx| open_now(select, updates, cx));
}

fn open_now(select: Option<String>, updates: bool, cx: &mut App) {
    if let Some(open) = cx.try_global::<OpenAddons>() {
        let (handle, view) = (open.window, open.view.clone());
        let link = select.clone();

        let raised = handle.update(cx, |_, window, cx| {
            window.activate_window();

            if let (Some(id), Some(view)) = (link, view.upgrade()) {
                view.update(cx, |this, cx| this.follow_link(id, window, cx));
            }
            if updates && let Some(view) = view.upgrade() {
                view.update(cx, |this, cx| this.want_updates(cx));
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
        move |window, cx| cx.new(|cx| AddonsWindow::new(front, select, updates, window, cx)),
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

#[derive(Clone, Debug)]
struct Entry {
    id: String,
    kind: Kind,
    key: String,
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
    source: String,
    source_url: Option<Link>,
    downloads: Option<u64>,
    stars: Option<u64>,
    /// Set when the file isn't on the add-ons address itself.
    file_host: Option<String>,
    haystack: String,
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
    let systems: Vec<String> = systems(platforms.as_deref().unwrap_or_default())
        .into_iter()
        .map(|system| system_name(system).to_string())
        .collect();

    let haystack = [&name, &author, &text]
        .into_iter()
        .chain(&tags)
        .chain(&systems)
        .map(|field| field.to_lowercase())
        .collect::<Vec<_>>()
        .join("\n");

    Entry {
        id: summary.id.clone(),
        kind: summary.kind,
        key: summary.key(),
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
        source: line(&summary.source, SOURCE_MAX),
        source_url: summary.source_url.clone(),
        downloads: summary.downloads,
        stars: summary.stars,
        file_host: wire::file_host(&summary.latest.file).map(str::to_string),
        haystack,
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
    entries: Vec<Entry>,
    too_new: HashMap<String, String>,
    installed: HashSet<String>,
    updates: HashSet<String>,
    from_file: HashSet<String>,
    unavailable: Option<Unavailable>,
    hosts_unheld: bool,
    platform: String,
    found: HashSet<String>,
    was: HashMap<String, Option<Tier>>,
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

fn listing(index: Index) -> Listing {
    let mut listing = Listing::default();

    for summary in &index.packages {
        let entry = entry(summary);
        if addons::runs_here(&summary.latest.min_rox, CURRENT).is_err() {
            listing.too_new.insert(entry.key, entry.name);
            continue;
        }

        listing.entries.push(entry);
    }

    listing.installed = addons::installed()
        .into_iter()
        .filter(|record| addons::from_here(record) && addons::on_disk(record))
        .map(|installed| installed.key())
        .collect();
    listing.from_file = listing
        .entries
        .iter()
        .filter(|entry| !listing.installed.contains(&entry.key) && from_a_file(entry))
        .map(|entry| entry.key.clone())
        .collect();
    let updates = addons::updates();
    listing.was = updates
        .iter()
        .filter(|summary| summary.tier.is_some())
        .map(|summary| {
            let tier = addons::installed_tier(summary.kind, &summary.id);
            (summary.key(), tier)
        })
        .collect();
    listing.updates = updates.iter().map(Summary::key).collect();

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

/// What the Renderers and Plugins tabs list besides what's sandboxed and runs here.
#[derive(Clone, Copy, Default)]
struct Shows {
    unsandboxed: bool,
    other_systems: bool,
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

        let left_out = (loose && !unsandboxed) || (filtered && unbuilt && !shows.other_systems);
        if left_out && selected != Some(entry.key.as_str()) {
            view.hidden += 1;
            continue;
        }

        hits.push((unbuilt, loose, ix));
    }

    // The index groups its entries by kind, which would put one kind first here.
    hits.sort_by_cached_key(|(unbuilt, loose, ix)| {
        let name = (tab == Tab::All).then(|| listing.entries[*ix].name.to_lowercase());
        (*unbuilt, *loose, name)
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
    failed: Option<SharedString>,
    tab: Tab,
    query: String,
    shown: Vec<usize>,
    matched: usize,
    shows: Shows,
    hidden: usize,
    compact: bool,
    selected: Option<String>,
    link: Option<String>,
    updates_wanted: bool,
    cards: HashMap<String, Card>,
    previews: HashMap<String, Shot>,
    queue: VecDeque<String>,
    fetching: usize,
    outcome: Option<(String, Outcome)>,
    cancelled: Option<String>,
    polling: bool,
    elsewhere: Option<String>,
    focus: FocusHandle,
    _find_events: Subscription,
    _art_changed: Option<Subscription>,
}

impl AddonsWindow {
    fn new(
        front: Option<(EntityId, Entity<NowPlayingArt>)>,
        link: Option<String>,
        updates_wanted: bool,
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
            failed: None,
            tab: Tab::All,
            query: String::new(),
            shown: Vec::new(),
            matched: 0,
            shows: Shows::default(),
            hidden: 0,
            compact: Settings::load().addons_compact,
            selected: None,
            link,
            updates_wanted,
            cards: HashMap::new(),
            previews: HashMap::new(),
            queue: VecDeque::new(),
            fetching: 0,
            outcome: None,
            cancelled: None,
            polling: false,
            elsewhere: addons::elsewhere(),
            focus: cx.focus_handle(),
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
                .spawn(async move { addons::load().map(listing) })
                .await;

            this.update_in(cx, |this, window, cx| {
                if this.fresh {
                    return;
                }

                if let Some(saved) = saved {
                    this.take(saved, false, window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        self.refreshing = true;
        self.failed = None;
        cx.notify();

        let refreshing = addons::refresh(cx);
        cx.spawn_in(window, async move |this, cx| {
            let fetched = refreshing.await;
            let fetched = cx
                .background_executor()
                .spawn(async move { fetched.map(listing) })
                .await;

            this.update_in(cx, |this, window, cx| {
                if this.generation != generation {
                    return;
                }

                this.refreshing = false;
                match fetched {
                    Ok(fresh) => {
                        this.fresh = true;

                        this.cards
                            .retain(|_, card| !matches!(card, Card::Failed(_)));
                        this.take(fresh, true, window, cx);
                        if let Some(id) = this.selected.clone() {
                            this.select(id, cx);
                        }
                    }
                    Err(reason) => {
                        log::warn!("addons: refreshing: {reason}");
                        this.failed = Some(why(&reason));
                        this.settle_link(true, window, cx);
                    }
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
                .spawn(async move { addons::load().map(listing) })
                .await;

            this.update_in(cx, |this, window, cx| {
                let Some(saved) = saved.filter(|_| !this.refreshing) else {
                    return;
                };

                this.fresh = true;
                this.failed = None;
                this.take(saved, true, window, cx);
            })
            .ok();
        })
        .detach();
    }

    fn start_over(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.listing = None;
        self.fresh = false;
        self.selected = None;
        self.cards.clear();
        self.previews.clear();
        self.queue.clear();
        self.outcome = None;
        self.elsewhere = addons::elsewhere();
        self.refilter(cx);
        self.load_saved(window, cx);
        self.refresh(window, cx);
    }

    fn want_updates(&mut self, cx: &mut Context<Self>) {
        self.updates_wanted = true;

        if self.tabs().contains(&Tab::Updates) {
            self.updates_wanted = false;
            self.pick_tab(Tab::Updates, cx);
        }
    }

    fn tabs(&self) -> Vec<Tab> {
        tabs(
            self.listing
                .as_ref()
                .map_or(0, |listing| listing.updates.len()),
        )
    }

    fn follow_link(&mut self, key: String, window: &mut Window, cx: &mut Context<Self>) {
        self.link = Some(key);
        self.settle_link(false, window, cx);
        self.refresh(window, cx);
    }

    fn settle_link(&mut self, settled: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.link.clone() else {
            return;
        };
        let Some(listing) = &self.listing else {
            return;
        };

        if let Some(kind) = listing
            .entries
            .iter()
            .find(|e| e.key == key)
            .map(|e| e.kind)
        {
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
        let message = match listing.too_new.get(&key) {
            Some(name) => rox_i18n::t!("addons-link-too-new", name = name.clone()),
            None => rox_i18n::t!("addons-link-unknown", id = key),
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

        let wanted: Vec<String> = self
            .shown
            .iter()
            .filter_map(|&ix| listing.entries[ix].preview.clone())
            .collect();
        for path in wanted {
            self.want_preview(path, cx);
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
        cx.notify();

        if matches!(
            self.cards.get(&id),
            Some(Card::Loading) | Some(Card::Ready(_))
        ) {
            return;
        }
        let Some((sha256, kind, package)) = self
            .entry(&id)
            .map(|entry| (entry.sha256.clone(), entry.kind, entry.id.clone()))
        else {
            return;
        };

        self.cards.insert(id.clone(), Card::Loading);
        let fetching = addons::fetch_record(kind, &package, cx);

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
                            this.want_preview(preview.file.clone(), cx);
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

    fn want_preview(&mut self, path: String, cx: &mut Context<Self>) {
        if self.previews.contains_key(&path) {
            return;
        }

        self.previews.insert(path.clone(), Shot::Loading);
        self.queue.push_back(path);
        self.pump(cx);
    }

    fn pump(&mut self, cx: &mut Context<Self>) {
        while self.fetching < PREVIEW_JOBS {
            let Some(path) = self.queue.pop_front() else {
                break;
            };
            self.fetching += 1;

            cx.spawn(async move |this, cx| {
                let decoded = cx
                    .background_executor()
                    .spawn({
                        let path = path.clone();
                        async move {
                            addons::preview(&path).and_then(|bytes| {
                                crate::previews::render_image(&bytes, Some(BANNER_SIDE))
                            })
                        }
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
        self.outcome = None;
        self.cancelled = None;

        let installing = addons::install(&id, cx);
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
                        if let Some(listing) = &mut this.listing {
                            listing.updates.remove(&installed.key());
                            listing.installed.insert(installed.key());
                        }
                        this.keep_tab(cx);

                        if quiet {
                            this.outcome = Some((id, Outcome::Quiet));
                        }
                    }

                    Err(_) if this.cancelled.as_deref() == Some(id.as_str()) => {}

                    Err(reason) => {
                        let reason = why(&reason).to_string();
                        let linked = this
                            .listing
                            .as_ref()
                            .and_then(|listing| listing.entries.iter().find(|e| e.key == id))
                            .and_then(|entry| entry.file_host.as_ref());
                        let said = match linked.or(this.elsewhere.as_ref()) {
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
            .flex_col()
            .gap(tokens::SPACE_XS)
            .p(tokens::SPACE_SM)
            .border_b_1()
            .border_color(palette::border())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .child(div().flex_1().min_w_0().child(Input::new(&self.find)))
                    .child(rows),
            )
            .children(self.elsewhere.as_ref().map(|host| {
                div()
                    .flex()
                    .items_center()
                    .gap(tokens::SPACE_XS)
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(Icon::default().path(icons::GLOBE).xsmall())
                    .child(rox_i18n::t!("addons-elsewhere", host = host.clone()))
            }))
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
            .when(self.tab.filtered(), |d| d.child(self.filters(cx)))
    }

    fn filters(&self, cx: &mut Context<Self>) -> Div {
        let mut switch = |label: SharedString, on: bool, show: fn(&mut Shows) -> &mut bool| {
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(tokens::SPACE_SM)
                .text_xs()
                .text_color(palette::text_muted())
                .child(label)
                .child(panel::toggle(
                    on,
                    move |this: &mut Self, on, cx| {
                        *show(&mut this.shows) = !on;
                        this.refilter(cx);
                    },
                    cx,
                ))
        };

        let sandboxed = switch(
            rox_i18n::t!("addons-sandboxed-only"),
            !self.shows.unsandboxed,
            |shows| &mut shows.unsandboxed,
        );
        let compatible = switch(
            rox_i18n::t!("addons-compatible"),
            !self.shows.other_systems,
            |shows| &mut shows.other_systems,
        );

        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(tokens::SPACE_MD)
            .gap_y(tokens::SPACE_XS)
            .when(!self.listing.as_ref().is_some_and(never_sandboxes), |d| {
                d.child(sandboxed)
            })
            .child(compatible)
    }

    fn status_row(&self, cx: &mut Context<Self>) -> Option<Div> {
        self.failed.as_ref()?;
        self.listing.as_ref()?;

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
                        .text_xs()
                        .text_color(palette::text())
                        .child(rox_i18n::t!("addons-saved-copy")),
                )
                .child(self.retry_button(cx)),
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
        if let Some(reason) = self.failed.clone() {
            return Self::centered(rox_i18n::t!("addons-unreachable"))
                .child(
                    div()
                        .max_w(px(420.))
                        .text_xs()
                        .text_color(palette::text_faint())
                        .child(reason),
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
            Some(update_mark())
        } else if listing.installed.contains(&entry.key) {
            Some(installed_mark())
        } else {
            None
        };
        let marks = row_marks(ix, entry, listing);

        let line = || div().flex().items_center().gap(tokens::SPACE_SM).min_w_0();
        let words = div().flex_1().min_w_0().flex().flex_col();
        let downloads = entry.downloads.map(|count| {
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(3.))
                .text_xs()
                .text_color(palette::text_faint())
                .child(
                    svg()
                        .path(icons::DOWNLOAD)
                        .size(px(12.))
                        .text_color(palette::text_faint()),
                )
                .child(SharedString::from(fmt_count(count)))
        });
        let picture = self.picture(entry.preview.as_deref(), entry.kind, ObjectFit::Cover);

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
            .child(picture.w(px(88.)).h(px(66.)))
            .child(
                words
                    .gap(px(3.))
                    .child(
                        line()
                            .child(name.flex_1())
                            .children(downloads)
                            .children(standing),
                    )
                    .child(line().child(summary.text_color(palette::text_muted())))
                    .child(line().child(author).children(marks)),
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
        let pane = div().flex_1().min_w_0().h_full().flex().flex_col();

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

        let mut page = div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .p(tokens::SPACE_MD)
            .children(self.banner(&previews, entry))
            .child(self.header(entry, cx))
            .children(self.standing(entry, cx))
            .child(stats(entry, detail));

        let listing = self.listing.as_ref();
        if let Some(moved) = listing.and_then(|listing| moved(entry, listing)) {
            page = page.child(moved_block(moved));
        }

        if !entry.summary.is_empty() {
            page = page.child(
                div()
                    .text_sm()
                    .text_color(palette::text())
                    .child(SharedString::from(entry.summary.clone())),
            );
        }

        page = match card {
            Some(Card::Ready(detail)) if !detail.description.is_empty() => page.child(
                div()
                    .text_sm()
                    .text_color(palette::text_muted())
                    .child(SharedString::from(detail.description.clone())),
            ),
            Some(Card::Loading) => page.child(
                div()
                    .flex()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(Spinner::new())
                    .child(rox_i18n::t!("addons-record-loading")),
            ),
            Some(Card::Failed(line)) => page.child(
                div()
                    .text_xs()
                    .text_color(palette::tone_bad())
                    .child(line.clone()),
            ),
            _ => page,
        };

        page = page.children(listing.and_then(|listing| runs_block(entry, listing)));
        page = page.child(self.facts(entry, detail, cx));

        if let Some(detail) = detail.filter(|detail| !detail.notes.is_empty()) {
            page = page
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

        pane.child(
            div()
                .id("addons-detail")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(page.w_full().max_w(PAGE_MAX_W)),
        )
        .into_any_element()
    }

    /// Pictures in lines that each fill the width, a line's pictures sharing one height.
    fn banner(&self, previews: &[Preview], entry: &Entry) -> Option<Div> {
        let set = crate::previews::Set::of_addons(&entry.name, previews)?;
        let first = set.first();

        let order: Vec<usize> = std::iter::once(first)
            .chain((0..previews.len()).filter(|ix| *ix != first))
            .collect();
        let shapes: Vec<f32> = order
            .iter()
            .map(|ix| self.shape(&previews[*ix].file))
            .collect();

        let mut at = 0;
        let lines = picture_lines(&shapes).into_iter().map(|count| {
            let line = at..at + count;
            at += count;

            let whole = match count {
                1 => shapes[line.start].max(SHAPE_WIDE),
                _ => shapes[line.clone()].iter().sum(),
            };
            let mut row = div().w_full().flex().gap(tokens::SPACE_SM);
            row.style().aspect_ratio = Some(whole);

            row.children(line.map(|n| {
                let (index, set) = (order[n], set.clone());
                let mut cell = div()
                    .id(("addons-preview", index))
                    .h_full()
                    .min_w_0()
                    .flex_basis(px(0.))
                    .cursor_pointer()
                    .child(
                        self.picture(Some(&previews[index].file), entry.kind, ObjectFit::Cover)
                            .size_full(),
                    )
                    .on_click(move |_, _, cx| crate::previews::open(set.clone(), index, cx));
                cell.style().flex_grow = Some(shapes[n]);
                cell
            }))
        });

        let caption = previews
            .get(first)
            .map(|preview| line(&preview.caption, rox_package::preview::CAPTION_MAX))
            .filter(|caption| !caption.is_empty());

        Some(
            div()
                .flex()
                .flex_col()
                .gap(tokens::SPACE_SM)
                .children(lines)
                .children(caption.map(|caption| {
                    div()
                        .text_xs()
                        .italic()
                        .text_color(palette::text_muted())
                        .child(SharedString::from(caption))
                })),
        )
    }

    fn header(&self, entry: &Entry, cx: &mut Context<Self>) -> Div {
        let size = fmt_bytes(entry.bytes);
        let size = match &entry.file_host {
            Some(host) => rox_i18n::t!("addons-size-from", size = size, host = host.as_str()),
            None => size.into(),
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
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .items_end()
                    .gap(tokens::SPACE_XS)
                    .child(self.action(entry, cx))
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette::text_faint())
                            .child(size),
                    ),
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
            return installed_mark().into_any_element();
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
                if has(|listing| &listing.from_file) && !update {
                    lines.push(said(rox_i18n::t!("addons-installed-from-file"), muted));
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

    fn needed(&self, id: &str, cx: &mut Context<Self>) -> AnyElement {
        let listed = self.entry(id).cloned();
        let need = crate::needs::for_addons(id);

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
            (Some(crate::needs::Act::Addons(_)), Some(listed)) => {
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

            (Some(crate::needs::Act::Addons(_)), None) | (None, _) => None,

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
                .map(|id| self.needed(id, cx))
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

/// How many pictures go on each line. The first leads on its own when it's wide, two share
/// a line, and the rest are split so no line is left with a straggler.
fn picture_lines(shapes: &[f32]) -> Vec<usize> {
    let lead = match shapes {
        [] => return Vec::new(),
        [_] | [_, _] => return vec![shapes.len()],
        [first, ..] if *first >= SHAPE_WIDE => 1,
        [_, _, _] => 3,
        _ => 2,
    };

    let rest = shapes.len() - lead;
    let lines = rest.div_ceil(LINE_MAX);
    let mut counts = vec![lead];
    counts.extend((0..lines).map(|n| rest / lines + usize::from(n < rest % lines)));

    counts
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

fn installed_mark() -> Div {
    row_mark(icons::CHECK, rox_i18n::t!("addons-installed"))
}

fn update_mark() -> Div {
    row_mark(icons::ARROW_UP, rox_i18n::t!("addons-update-available"))
        .px(tokens::SPACE_XS)
        .rounded_full()
        .bg(palette::accent())
        .text_color(palette::text_on_accent())
}

impl Render for AddonsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let player = self.player.unwrap_or_else(|| cx.entity().entity_id());
        palette::note_focus(player, window.is_window_active(), cx);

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
                .size_full()
                .flex()
                .flex_col()
                .bg(palette::bg_elevated())
                .text_color(palette::text())
                .text_sm()
                .children(backdrop)
                .track_focus(&self.focus)
                .on_key_down(cx.listener(|_, event: &KeyDownEvent, window, _| {
                    if event.keystroke.key == "escape" {
                        window.remove_window();
                    }
                }))
                .child(self.search_row(cx))
                .when(self.listing.is_some(), |d| d.child(self.tab_row(cx)))
                .children(self.status_row(cx))
                .child(body)
                .into_any_element()
        })
    }
}

#[cfg(test)]
mod tests;
