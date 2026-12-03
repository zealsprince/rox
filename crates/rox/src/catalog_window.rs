//! Every entry is a stranger's text and pictures: text is cleaned and capped, pictures capped.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, AnyWindowHandle, App, Bounds, Context, Div, Entity, EntityId, FocusHandle,
    Focusable as _, FontWeight, Global, KeyDownEvent, MouseButton, ObjectFit, Pixels, RenderImage,
    Rgba, SharedString, Subscription, WeakEntity, Window, div, img, prelude::*, px, relative, size,
    svg,
};
use gpui_component::button::Button;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::{Disableable as _, Icon, Sizable as _};
use rox_panel_api::spin::Spinner;

use rox_core::fmt::fmt_bytes;
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_net::sources::catalog::{self as wire, Index, Kind, Link, Record, Summary, Tier, is_slug};
use rox_panel_api::panel;
use rox_panel_api::toast::{self, Toast};
use rox_plugins::sandbox::{Support, Unavailable};
use rox_services::backdrop::{NowPlayingArt, WindowBackdrop};

use crate::catalog;
use crate::enable_card::{Reach, Tone, no_sandbox, sandboxed_line};
use crate::startup::updates::CURRENT;
use rox_package::preview::Preview;
use rox_panel_kit::PlaceholderKey as _;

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

struct OpenCatalog {
    window: AnyWindowHandle,
    view: WeakEntity<CatalogWindow>,
}

impl Global for OpenCatalog {}

pub(crate) fn open(cx: &mut App) {
    open_on(None, false, cx);
}

pub(crate) fn open_updates(cx: &mut App) {
    open_on(None, true, cx);
}

pub(crate) fn refreshed(cx: &mut App) {
    let Some(open) = cx.try_global::<OpenCatalog>() else {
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
    let Some(open) = cx.try_global::<OpenCatalog>() else {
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
            "catalog: dropped a link that {why} of rox://install/<kind>/<id>: {:?}",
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
    if let Some(open) = cx.try_global::<OpenCatalog>() {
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
        || rox_i18n::t!("catalog-window-title"),
        bounds,
        Some(MIN_SIZE),
        move |window, cx| cx.new(|cx| CatalogWindow::new(front, select, updates, window, cx)),
    );
}

// ── What the window shows ──

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Tab {
    Workspaces,
    Renderers,
    Plugins,
    Objects,
    Updates,
}

impl Tab {
    fn of(kind: Kind) -> Option<Tab> {
        match kind {
            Kind::Workspace => Some(Tab::Workspaces),
            Kind::Renderer => Some(Tab::Renderers),
            Kind::Plugin => Some(Tab::Plugins),
            Kind::Object => Some(Tab::Objects),
            Kind::Unknown => None,
        }
    }

    fn label(self) -> SharedString {
        match self {
            Tab::Workspaces => rox_i18n::t!("catalog-tab-workspaces"),
            Tab::Renderers => rox_i18n::t!("catalog-tab-renderers"),
            Tab::Plugins => rox_i18n::t!("catalog-tab-plugins"),
            Tab::Objects => rox_i18n::t!("catalog-tab-objects"),
            Tab::Updates => rox_i18n::t!("catalog-tab-updates"),
        }
    }
}

fn tabs(updates: usize) -> Vec<Tab> {
    let mut tabs = vec![Tab::Workspaces, Tab::Renderers, Tab::Plugins, Tab::Objects];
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

    let haystack = [&name, &author, &text]
        .into_iter()
        .chain(&tags)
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
        platforms: summary
            .platforms
            .as_ref()
            .map(|keys| keys.iter().map(|key| line(key, TAG_MAX)).collect()),
        source: line(&summary.source, SOURCE_MAX),
        source_url: summary.source_url.clone(),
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
    entry
        .platforms
        .as_ref()
        .is_none_or(|keys| keys.iter().any(|key| key == platform))
}

fn matches(entry: &Entry, query: &str) -> bool {
    query
        .split_whitespace()
        .all(|word| entry.haystack.contains(&word.to_lowercase()))
}

fn in_tab(entry: &Entry, tab: Tab, updates: &HashSet<String>) -> bool {
    match tab {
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
    asking: HashSet<String>,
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
        if catalog::runs_here(&summary.latest.min_rox, CURRENT).is_err() {
            listing.too_new.insert(entry.key, entry.name);
            continue;
        }

        listing.entries.push(entry);
    }

    listing.installed = catalog::installed()
        .into_iter()
        .filter(|record| catalog::from_here(record) && catalog::on_disk(record))
        .map(|installed| installed.key())
        .collect();
    listing.from_file = listing
        .entries
        .iter()
        .filter(|entry| !listing.installed.contains(&entry.key) && from_a_file(entry))
        .map(|entry| entry.key.clone())
        .collect();
    let updates = catalog::updates();
    listing.asking = catalog::asking(&updates);
    listing.was = updates
        .iter()
        .filter(|summary| summary.tier.is_some())
        .map(|summary| {
            let tier = catalog::installed_tier(summary.kind, &summary.id);
            (summary.key(), tier)
        })
        .collect();
    listing.updates = updates.iter().map(Summary::key).collect();

    (listing.unavailable, listing.hosts_unheld) = match rox_plugins::sandbox::support() {
        Support::Sandbox { gaps, .. } => (None, gaps.hosts),
        Support::Unavailable(why) => (Some(why), false),
    };
    listing.platform = catalog::platform();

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
    held: usize,
    loose: usize,
    no_build: usize,
}

fn view(
    listing: &Listing,
    tab: Tab,
    query: &str,
    show_loose: bool,
    selected: Option<&str>,
) -> View {
    let filtered = matches!(tab, Tab::Renderers | Tab::Plugins);
    let sandbox_here = listing.unavailable.is_none();
    let mut view = View::default();
    let mut hits = Vec::new();

    for (ix, entry) in listing.entries.iter().enumerate() {
        if !in_tab(entry, tab, &listing.updates) {
            continue;
        }

        let loose = filtered && loose(entry, sandbox_here);
        view.loose += usize::from(loose);
        if !matches(entry, query) {
            continue;
        }

        let asked = selected == Some(entry.key.as_str());
        if loose && !show_loose && !asked {
            view.held += 1;
            continue;
        }

        let unbuilt = !builds_here(entry, &listing.platform);
        view.no_build += usize::from(unbuilt);
        hits.push((unbuilt, loose, ix));
    }

    hits.sort_by_key(|(unbuilt, loose, _)| (*unbuilt, *loose));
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

fn why(problem: &catalog::Problem) -> SharedString {
    use catalog::Problem;
    use rox_net::download::Failure;

    let detail = |text: &str| line(text, REASON_MAX);
    match problem {
        Problem::Net(failure) => match failure {
            Failure::NoConnection => rox_i18n::t!("catalog-why-no-connection"),
            Failure::TimedOut => rox_i18n::t!("catalog-why-timed-out"),
            Failure::Refused(status) => {
                rox_i18n::t!("catalog-why-refused", status = u64::from(*status))
            }
            Failure::Redirected(_) => rox_i18n::t!("catalog-why-redirected"),
            Failure::OverCap(_) => rox_i18n::t!("catalog-why-too-large"),
            Failure::SizeOffered { .. } | Failure::RanPast(_) | Failure::Short { .. } => {
                rox_i18n::t!("catalog-why-wrong-size")
            }
            Failure::WrongChecksum { .. } => rox_i18n::t!("catalog-why-wrong-checksum"),
            Failure::Cancelled => rox_i18n::t!("catalog-why-cancelled"),
            Failure::Unreadable(text) => {
                rox_i18n::t!("catalog-why-unreadable", detail = detail(text))
            }
            Failure::BadChecksum | Failure::Other(_) => detail(&failure.to_string()).into(),
        },
        Problem::NoIndex => rox_i18n::t!("catalog-why-no-index"),
        Problem::NoSuchPackage(id) => rox_i18n::t!("catalog-why-no-package", id = id.clone()),
        Problem::TooNew { need, .. } => {
            rox_i18n::t!("catalog-why-too-new", version = need.to_string())
        }
        Problem::Busy(_) => rox_i18n::t!("catalog-why-busy"),
        Problem::Package(text) if text == rox_package::NOT_A_PACKAGE => {
            rox_i18n::t!("catalog-why-not-a-package")
        }
        Problem::Package(text) if rox_plugins::kind::refused(text).is_some() => {
            crate::documents::package_reason(text)
        }
        Problem::Package(text) => rox_i18n::t!("catalog-why-not-package", detail = detail(text)),
        Problem::Interrupted(_) => rox_i18n::t!("catalog-why-interrupted"),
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
        Kind::Object | Kind::Unknown => icons::LAYERS,
    }
}

pub(crate) fn kind_label(kind: Kind) -> SharedString {
    match kind {
        Kind::Workspace => rox_i18n::t!("catalog-kind-workspace"),
        Kind::Renderer => rox_i18n::t!("catalog-kind-renderer"),
        Kind::Plugin => rox_i18n::t!("catalog-kind-plugin"),
        Kind::Object | Kind::Unknown => rox_i18n::t!("catalog-kind-object"),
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
    ObjectUpdated,
}

// ── The window ──

struct CatalogWindow {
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
    show_loose: HashSet<Tab>,
    held: usize,
    loose: usize,
    no_build: usize,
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

impl CatalogWindow {
    fn new(
        front: Option<(EntityId, Entity<NowPlayingArt>)>,
        link: Option<String>,
        updates_wanted: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let find = cx.new(|cx| {
            InputState::new(window, cx).placeholder_key("catalog-placeholder", window, cx)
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
        cx.set_global(OpenCatalog {
            window: window.window_handle(),
            view,
        });

        let mut this = CatalogWindow {
            player,
            art,
            backdrop: WindowBackdrop::default(),
            find,
            listing: None,
            fresh: false,
            refreshing: false,
            generation: 0,
            failed: None,
            tab: Tab::Workspaces,
            query: String::new(),
            shown: Vec::new(),
            matched: 0,
            show_loose: HashSet::new(),
            held: 0,
            loose: 0,
            no_build: 0,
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
            elsewhere: catalog::elsewhere(),
            focus: cx.focus_handle(),
            _find_events,
            _art_changed,
        };

        this.load_saved(window, cx);
        this.refresh(window, cx);

        if catalog::running(cx).is_some() {
            this.poll_install(cx);
        }

        this
    }

    // ── Loading ──

    fn load_saved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let saved = cx
                .background_executor()
                .spawn(async move { catalog::load().map(listing) })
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

        let refreshing = catalog::refresh(cx);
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
                        log::warn!("catalog: refreshing: {reason}");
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
                .spawn(async move { catalog::load().map(listing) })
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
        self.elsewhere = catalog::elsewhere();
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
            if let Some(tab) = Tab::of(kind) {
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
            Some(name) => rox_i18n::t!("catalog-link-too-new", name = name.clone()),
            None => rox_i18n::t!("catalog-link-unknown", id = key),
        };
        Toast::new(panel::Tone::Info, message).show(window, cx);
    }

    fn refilter(&mut self, cx: &mut Context<Self>) {
        self.query = self.find.read(cx).value().trim().to_string();

        let Some(listing) = &self.listing else {
            self.shown.clear();
            self.matched = 0;
            self.held = 0;
            self.loose = 0;
            self.no_build = 0;
            cx.notify();
            return;
        };

        let view = view(
            listing,
            self.tab,
            &self.query,
            self.show_loose.contains(&self.tab),
            self.selected.as_deref(),
        );
        self.matched = view.hits.len();
        self.shown = view.hits.into_iter().take(RESULT_LIMIT).collect();
        self.held = view.held;
        self.loose = view.loose;
        self.no_build = view.no_build;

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

    fn toggle_loose(&mut self, cx: &mut Context<Self>) {
        if !self.show_loose.remove(&self.tab) {
            self.show_loose.insert(self.tab);
        }

        self.refilter(cx);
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
            false => self.pick_tab(Tab::Workspaces, cx),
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
        let fetching = catalog::fetch_record(kind, &package, cx);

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
                        log::warn!("catalog: record {id}: {reason}");
                        Card::Failed(rox_i18n::t!(
                            "catalog-record-failed",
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
                            catalog::preview(&path).and_then(|bytes| {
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
                            log::info!("catalog: preview {path}: {e}");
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

    fn install(&mut self, id: String, choice: catalog::Choice, cx: &mut Context<Self>) {
        self.outcome = None;
        self.cancelled = None;

        let object_update = self
            .entry(&id)
            .is_some_and(|entry| entry.kind == Kind::Object)
            && self
                .listing
                .as_ref()
                .is_some_and(|listing| listing.updates.contains(&id));

        let installing = catalog::install(&id, choice, cx);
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

                        if let Some(said) = settled(object_update, quiet) {
                            this.outcome = Some((id, said));
                        }
                    }

                    Err(_) if this.cancelled.as_deref() == Some(id.as_str()) => {}

                    Err(reason) => {
                        let reason = why(&reason).to_string();
                        let said = match choice {
                            catalog::Choice::Replace => {
                                rox_i18n::t!("catalog-replace-failed", reason = reason)
                            }
                            catalog::Choice::KeepBoth => match &this.elsewhere {
                                Some(host) => rox_i18n::t!(
                                    "catalog-install-failed-from",
                                    host = host.as_str(),
                                    reason = reason
                                ),
                                None => rox_i18n::t!("catalog-install-failed", reason = reason),
                            },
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
        if let Some((id, _)) = catalog::running(cx) {
            self.cancelled = Some(id);
        }

        catalog::cancel(cx);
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
                    catalog::running(cx).is_some()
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

    fn search_row(&self) -> Div {
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_XS)
            .p(tokens::SPACE_SM)
            .border_b_1()
            .border_color(palette::border())
            .child(div().w_full().min_w_0().child(Input::new(&self.find)))
            .children(self.elsewhere.as_ref().map(|host| {
                div()
                    .flex()
                    .items_center()
                    .gap(tokens::SPACE_XS)
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(Icon::default().path(icons::GLOBE).xsmall())
                    .child(rox_i18n::t!("catalog-elsewhere", host = host.clone()))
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
            .items_center()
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
                        .child(rox_i18n::t!("catalog-saved-copy")),
                )
                .child(self.retry_button(cx)),
        )
    }

    fn retry_button(&self, cx: &mut Context<Self>) -> Button {
        Button::new("catalog-retry")
            .icon(Icon::default().path(icons::REFRESH_CW))
            .label(rox_i18n::t!("catalog-retry"))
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
            return Self::centered(rox_i18n::t!("catalog-unreachable"))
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
            .child(rox_i18n::t!("catalog-loading"))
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

        let column = column.children(self.loose_control(cx));

        if self.shown.is_empty() {
            let said = match (self.query.is_empty(), self.loose > 0) {
                (true, false) => rox_i18n::t!("catalog-empty"),
                (true, true) => rox_i18n::t!("catalog-loose-only"),
                (false, false) => rox_i18n::t!("catalog-none", text = self.query.clone()),
                (false, true) => rox_i18n::t!("catalog-none-sandboxed", text = self.query.clone()),
            };
            let mut empty = Self::centered(said);
            if self.loose > 0 && listing.unavailable.is_some() {
                empty = empty.child(
                    div()
                        .max_w(px(320.))
                        .text_xs()
                        .text_color(palette::text_faint())
                        .child(rox_i18n::t!("catalog-no-sandbox-here")),
                );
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
                "catalog-more",
                shown = self.shown.len()
            )));
        }
        if self.no_build > 0 {
            rows.push(footnote(rox_i18n::t!(
                "catalog-no-build-count",
                count = self.no_build
            )));
        }

        column.child(
            div()
                .id("catalog-list")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .children(rows),
        )
    }

    fn loose_control(&self, cx: &mut Context<Self>) -> Option<Div> {
        if self.loose == 0 {
            return None;
        }

        let showing = self.show_loose.contains(&self.tab);
        let (said, label, icon) = match showing {
            true => (
                rox_i18n::t!("catalog-loose-shown", count = self.loose),
                rox_i18n::t!("catalog-loose-hide"),
                icons::EYE_OFF,
            ),
            false if !self.query.is_empty() && self.held > 0 => (
                rox_i18n::t!("catalog-loose-held", count = self.held),
                rox_i18n::t!("catalog-loose-show"),
                icons::EYE,
            ),
            false => (
                rox_i18n::t!("catalog-loose-count", count = self.loose),
                rox_i18n::t!("catalog-loose-show"),
                icons::EYE,
            ),
        };

        Some(
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(tokens::SPACE_SM)
                .px(tokens::SPACE_SM)
                .py(tokens::SPACE_XS)
                .border_b_1()
                .border_color(palette::border())
                .child(
                    svg()
                        .path(icons::SHIELD_OFF)
                        .size(px(14.))
                        .flex_none()
                        .text_color(palette::tone_warn()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(said),
                )
                .child(
                    Button::new("catalog-loose")
                        .icon(Icon::default().path(icon))
                        .label(label)
                        .xsmall()
                        .outline()
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_loose(cx))),
                ),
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

        div()
            .id(("catalog-row", ix))
            .flex()
            .items_center()
            .gap(tokens::SPACE_SM)
            .px(tokens::SPACE_SM)
            .py(tokens::SPACE_XS)
            .w_full()
            .min_w_0()
            .cursor_pointer()
            .when(selected, |row| {
                row.bg(palette::alpha(palette::accent(), 0x22))
            })
            .when(!selected, |row| {
                row.hover(|row| row.bg(palette::bg_control_hover()))
            })
            .on_click(cx.listener(move |this, _, _, cx| this.select(id.clone(), cx)))
            .child(
                self.picture(entry.preview.as_deref(), entry.kind, ObjectFit::Cover)
                    .w(px(56.))
                    .h(px(42.)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(tokens::SPACE_XS)
                            .min_w_0()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_sm()
                                    .text_color(palette::text_bright())
                                    .child(SharedString::from(entry.name.clone())),
                            )
                            .map(|d| {
                                if listing.updates.contains(&entry.key) {
                                    d.child(update_mark())
                                } else if listing.installed.contains(&entry.key) {
                                    d.child(installed_mark())
                                } else {
                                    d
                                }
                            }),
                    )
                    .when(!entry.author.is_empty(), |d| {
                        d.child(
                            div()
                                .truncate()
                                .text_xs()
                                .text_color(palette::text_muted())
                                .child(rox_i18n::t!("catalog-by", author = entry.author.clone())),
                        )
                    })
                    .child(
                        div()
                            .truncate()
                            .text_xs()
                            .text_color(palette::text_faint())
                            .child(SharedString::from(entry.summary.clone())),
                    )
                    .children(row_marks(entry, listing)),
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
            Some(Shot::Ready(image)) => frame.child(img(image.clone()).size_full().object_fit(fit)),
            _ => frame.child(
                svg()
                    .path(kind_icon(kind))
                    .size(px(18.))
                    .text_color(palette::text_faint()),
            ),
        }
    }

    fn detail_pane(&self, cx: &mut Context<Self>) -> AnyElement {
        let pane = div().flex_1().min_w_0().h_full().flex().flex_col();

        let Some(entry) = self.selected.as_deref().and_then(|id| self.entry(id)) else {
            return pane
                .child(Self::centered(rox_i18n::t!("catalog-pick")))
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
            .child(
                div()
                    .text_lg()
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
                        d.child(rox_i18n::t!("catalog-by", author = entry.author.clone()))
                    }),
            )
            .child(self.action(entry, cx));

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
                    .child(rox_i18n::t!("catalog-record-loading")),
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
                        .child(rox_i18n::t!("catalog-notes")),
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
                .id("catalog-detail")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(page),
        )
        .into_any_element()
    }

    fn banner(&self, previews: &[Preview], entry: &Entry) -> Option<Div> {
        let set = crate::previews::Set::of_catalog(&entry.name, previews)?;
        let first = set.first();
        let kind = entry.kind;

        let clickable = |index: usize, picture: Div| {
            let set = set.clone();
            div()
                .id(("catalog-preview", index))
                .cursor_pointer()
                .child(picture)
                .on_click(move |_, _, cx| crate::previews::open(set.clone(), index, cx))
        };

        let caption = previews
            .get(first)
            .map(|preview| line(&preview.caption, rox_package::preview::CAPTION_MAX))
            .filter(|caption| !caption.is_empty());

        let mut banner = div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_XS)
            .child(
                div()
                    .text_xs()
                    .text_color(palette::text_faint())
                    .child(rox_i18n::t!(
                        "previews-from",
                        name = line(&entry.name, NAME_MAX)
                    )),
            )
            .child(clickable(
                first,
                self.picture(Some(&previews[first].file), kind, ObjectFit::Contain)
                    .w_full()
                    .h(px(200.)),
            ))
            .children(caption.map(|caption| {
                div()
                    .text_xs()
                    .italic()
                    .text_color(palette::text_muted())
                    .child(SharedString::from(caption))
            }));

        let rest: Vec<usize> = (0..previews.len()).filter(|ix| *ix != first).collect();
        if !rest.is_empty() {
            banner = banner.child(div().flex().flex_wrap().gap(tokens::SPACE_XS).children(
                rest.into_iter().map(|ix| {
                    clickable(
                        ix,
                        self.picture(Some(&previews[ix].file), kind, ObjectFit::Cover)
                            .w(px(96.))
                            .h(px(72.)),
                    )
                }),
            ));
        }

        Some(banner)
    }

    fn action(&self, entry: &Entry, cx: &mut Context<Self>) -> Div {
        let mut column = div().flex().flex_col().gap(tokens::SPACE_XS);
        let listing = self.listing.as_ref();
        let installed = listing.is_some_and(|listing| listing.installed.contains(&entry.key));
        let update = listing.is_some_and(|listing| listing.updates.contains(&entry.key));
        let asking = listing.is_some_and(|listing| listing.asking.contains(&entry.key));
        let running = catalog::running(cx);

        match &running {
            Some((key, progress)) if *key == entry.key => {
                let stopping = progress.stopping();
                column = column.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(tokens::SPACE_SM)
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(80.))
                                .child(bar(progress.fraction())),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_xs()
                                .text_color(palette::text_muted())
                                .child(match &self.elsewhere {
                                    Some(host) => rox_i18n::t!(
                                        "catalog-downloading-from",
                                        done = fmt_bytes(progress.done()),
                                        total = fmt_bytes(progress.total()),
                                        host = host.as_str()
                                    ),
                                    None => rox_i18n::t!(
                                        "catalog-downloading",
                                        done = fmt_bytes(progress.done()),
                                        total = fmt_bytes(progress.total())
                                    ),
                                }),
                        )
                        .child(
                            Button::new("catalog-cancel")
                                .icon(Icon::default().path(icons::STOP))
                                .label(rox_i18n::t!("catalog-cancel"))
                                .small()
                                .outline()
                                .disabled(stopping)
                                .on_click(cx.listener(|this, _, _, cx| this.cancel(cx))),
                        ),
                );
            }

            _ if installed && !update => {
                column = column.child(div().flex().child(installed_mark()));
            }

            _ if update && asking => {
                let busy = running.is_some();
                let button = |id: &'static str, icon: &'static str, label, choice| {
                    let package = entry.key.clone();

                    Button::new(id)
                        .icon(Icon::default().path(icon))
                        .label(label)
                        .small()
                        .outline()
                        .disabled(busy)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.install(package.clone(), choice, cx)
                        }))
                };

                let explained = match entry.kind {
                    Kind::Object => rox_i18n::t!("catalog-update-choice-object"),
                    _ => rox_i18n::t!("catalog-update-choice-workspace"),
                };

                column = column
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(tokens::SPACE_XS)
                            .child(button(
                                "catalog-replace",
                                icons::REFRESH_CW,
                                rox_i18n::t!("catalog-replace"),
                                catalog::Choice::Replace,
                            ))
                            .child(button(
                                "catalog-keep-both",
                                icons::COPY,
                                rox_i18n::t!("catalog-keep-both"),
                                catalog::Choice::KeepBoth,
                            )),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette::text_muted())
                            .child(explained),
                    );
                column = self.busy_line(column, running.as_ref().map(|(id, _)| id.as_str()));
            }

            _ => {
                let label = if update {
                    rox_i18n::t!("catalog-update")
                } else {
                    rox_i18n::t!("catalog-install")
                };
                let id = entry.key.clone();
                let unbuilt = listing.filter(|listing| !builds_here(entry, &listing.platform));

                column = column.child(
                    div().flex().child(
                        Button::new("catalog-install")
                            .icon(Icon::default().path(icons::DOWNLOAD))
                            .label(label)
                            .small()
                            .outline()
                            .disabled(running.is_some() || unbuilt.is_some())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.install(id.clone(), catalog::Choice::KeepBoth, cx)
                            })),
                    ),
                );
                column = self.busy_line(column, running.as_ref().map(|(id, _)| id.as_str()));

                if let Some(listing) = unbuilt {
                    let builds = entry
                        .platforms
                        .iter()
                        .flatten()
                        .map(|key| platform_name(key))
                        .collect::<Vec<_>>();
                    let said = match builds.is_empty() {
                        true => rox_i18n::t!(
                            "catalog-no-build-none",
                            platform = platform_name(&listing.platform)
                        ),
                        false => rox_i18n::t!(
                            "catalog-no-build-why",
                            platform = platform_name(&listing.platform),
                            platforms = builds.join(", ")
                        ),
                    };
                    column = column.child(
                        div()
                            .text_xs()
                            .text_color(palette::text_muted())
                            .child(said),
                    );
                }

                let from_file =
                    listing.is_some_and(|listing| listing.from_file.contains(&entry.key));
                if from_file && !update {
                    column = column.child(
                        div()
                            .text_xs()
                            .text_color(palette::text_muted())
                            .child(rox_i18n::t!("catalog-installed-from-file")),
                    );
                }
            }
        }

        match &self.outcome {
            Some((key, Outcome::Failed(line))) if *key == entry.key => column.child(
                div()
                    .text_xs()
                    .text_color(palette::tone_bad())
                    .child(line.clone()),
            ),
            Some((key, Outcome::Quiet)) if *key == entry.key => column.child(
                div()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("catalog-installed-quiet")),
            ),
            Some((key, Outcome::ObjectUpdated)) if *key == entry.key => column.child(
                div()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("catalog-object-updated")),
            ),
            _ => column,
        }
    }

    fn busy_line(&self, column: Div, running: Option<&str>) -> Div {
        match running.and_then(|id| self.entry(id)) {
            Some(other) => column.child(
                div()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("catalog-busy", name = other.name.clone())),
            ),
            None => column,
        }
    }

    fn needed(&self, id: &str, cx: &mut Context<Self>) -> AnyElement {
        let listed = self.entry(id).cloned();
        let need = crate::needs::for_catalog(id);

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
            (Some(crate::needs::Act::Catalog(_)), Some(listed)) => {
                let package = listed.key.clone();
                let unbuilt = self
                    .listing
                    .as_ref()
                    .is_some_and(|listing| !builds_here(listed, &listing.platform));
                Some(
                    Button::new(SharedString::from(format!("catalog-need-{package}")))
                        .icon(Icon::default().path(icons::DOWNLOAD))
                        .label(rox_i18n::t!("catalog-install"))
                        .xsmall()
                        .outline()
                        .disabled(catalog::running(cx).is_some() || unbuilt)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.install(package.clone(), catalog::Choice::KeepBoth, cx)
                        }))
                        .into_any_element(),
                )
            }

            (Some(crate::needs::Act::Catalog(_)), None) | (None, _) => None,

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
                Button::new("catalog-copy-source")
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
        let text = |value: String| SharedString::from(value).into_any_element();
        let mut facts: Vec<(SharedString, AnyElement)> = Vec::new();

        if !entry.version.is_empty() {
            facts.push((rox_i18n::t!("catalog-version"), text(entry.version.clone())));
        }
        if let Some(published) = detail.map(|d| &d.published).filter(|p| !p.is_empty()) {
            facts.push((rox_i18n::t!("catalog-published"), text(published.clone())));
        }
        if !entry.license.is_empty() {
            facts.push((rox_i18n::t!("catalog-license"), text(entry.license.clone())));
        }
        facts.push((rox_i18n::t!("catalog-size"), text(fmt_bytes(entry.bytes))));
        if !entry.tags.is_empty() {
            facts.push((rox_i18n::t!("catalog-tags"), text(entry.tags.join(", "))));
        }

        if !entry.requires.is_empty() {
            let needs: Vec<AnyElement> = entry
                .requires
                .iter()
                .map(|id| self.needed(id, cx))
                .collect();
            facts.push((
                rox_i18n::t!("catalog-needs"),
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
            facts.push((rox_i18n::t!("catalog-source"), self.source(entry, cx)));
        }

        if let Some(homepage) = detail.and_then(|d| d.homepage.clone()) {
            facts.push((rox_i18n::t!("catalog-homepage"), link_view(homepage)));
        }

        div()
            .flex()
            .flex_col()
            .gap(px(2.))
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

fn settled(object_update: bool, quiet: bool) -> Option<Outcome> {
    if quiet {
        Some(Outcome::Quiet)
    } else if object_update {
        Some(Outcome::ObjectUpdated)
    } else {
        None
    }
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
    row_mark(icons::CHECK, rox_i18n::t!("catalog-installed"))
}

fn update_mark() -> Div {
    row_mark(icons::ARROW_UP, rox_i18n::t!("catalog-update-available"))
        .px(tokens::SPACE_XS)
        .rounded_full()
        .bg(palette::accent())
        .text_color(palette::text_on_accent())
}

// ── How an entry runs ──

fn tier_tone(tier: &Tier, sandbox_here: bool) -> Tone {
    match tier {
        Tier::Sandboxed | Tier::Asks(_) if !sandbox_here => Tone::Strong,
        Tier::Sandboxed => Tone::Calm,
        Tier::Asks(_) => Tone::Caution,
        Tier::Unconfined | Tier::Unknown => Tone::Strong,
    }
}

fn tier_words(tier: &Tier, sandbox_here: bool) -> (&'static str, SharedString, Rgba) {
    let said = match tier {
        Tier::Sandboxed | Tier::Asks(_) if !sandbox_here => rox_i18n::t!("catalog-tier-here"),
        Tier::Sandboxed => rox_i18n::t!("catalog-tier-sandboxed"),
        Tier::Asks(asks) => match (asks.network, asks.read.is_empty()) {
            (true, false) => rox_i18n::t!("catalog-tier-network-folders"),
            (true, true) => rox_i18n::t!("catalog-tier-network"),
            (false, _) => rox_i18n::t!("catalog-tier-folders"),
        },
        Tier::Unconfined => rox_i18n::t!("catalog-tier-unconfined"),
        Tier::Unknown => rox_i18n::t!("catalog-tier-unknown"),
    };
    let tone = tier_tone(tier, sandbox_here);

    (tone.icon(), said, tone.color())
}

fn mark(icon: &'static str, said: SharedString, color: Rgba) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(3.))
        .min_w_0()
        .text_xs()
        .text_color(color)
        .child(svg().path(icon).size(px(12.)).flex_none().text_color(color))
        .child(div().truncate().child(said))
}

fn row_marks(entry: &Entry, listing: &Listing) -> Option<Div> {
    let tier = entry.tier.as_ref()?;
    let (icon, said, color) = tier_words(tier, listing.unavailable.is_none());

    let mut marks = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(tokens::SPACE_SM)
        .child(mark(icon, said, color));

    if !builds_here(entry, &listing.platform) {
        marks = marks.child(mark(
            icons::INFO,
            rox_i18n::t!("catalog-no-build"),
            palette::text_muted(),
        ));
    }
    if matches!(moved(entry, listing), Some(Moved::Wider(_))) {
        marks = marks.child(mark(
            icons::ALERT,
            rox_i18n::t!("catalog-update-wider-mark"),
            palette::tone_warn(),
        ));
    }

    Some(marks)
}

enum Moved {
    Wider(Vec<wire::Wider>),
    Changed(Tier),
    Unknown,
}

fn moved(entry: &Entry, listing: &Listing) -> Option<Moved> {
    if !listing.updates.contains(&entry.key) {
        return None;
    }
    let now = entry.tier.as_ref()?;

    let Some(Some(was)) = listing.was.get(&entry.key) else {
        return Some(Moved::Unknown);
    };
    match wire::wider(was, now) {
        Some(wider) if !wider.is_empty() => Some(Moved::Wider(wider)),
        Some(_) if was != now => Some(Moved::Changed(was.clone())),
        Some(_) => None,
        None => Some(Moved::Unknown),
    }
}

fn folder_name(key: &str) -> SharedString {
    match key {
        "music" => rox_i18n::t!("settings-plugins-folder-music"),
        "pictures" => rox_i18n::t!("settings-plugins-folder-pictures"),
        "videos" => rox_i18n::t!("settings-plugins-folder-videos"),
        "documents" => rox_i18n::t!("settings-plugins-folder-documents"),
        "downloads" => rox_i18n::t!("settings-plugins-folder-downloads"),
        key => SharedString::from(key.to_string()),
    }
}

fn ask_rows(asks: &wire::Asks) -> Vec<(&'static str, SharedString, SharedString)> {
    let mut rows = Vec::new();

    if asks.network {
        let note = match asks.hosts.len() {
            0 => rox_i18n::t!("settings-plugins-card-ask-network-note"),
            count => {
                let mut hosts = asks.hosts[..count.min(HOSTS_SHOWN)].join(", ");
                if count > HOSTS_SHOWN {
                    hosts = rox_i18n::t!(
                        "catalog-hosts-more",
                        hosts = hosts,
                        more = count - HOSTS_SHOWN
                    )
                    .to_string();
                }
                rox_i18n::t!("catalog-hosts", count = count, hosts = hosts)
            }
        };
        rows.push((
            icons::GLOBE,
            rox_i18n::t!("settings-plugins-card-ask-network"),
            note,
        ));
    }

    let read_only = || rox_i18n::t!("settings-plugins-card-ask-read-note");
    if asks.read.iter().any(|folder| folder == "library") {
        rows.push((
            icons::MUSIC,
            rox_i18n::t!("settings-plugins-card-ask-library"),
            read_only(),
        ));
    }

    let folders: Vec<String> = asks
        .read
        .iter()
        .filter(|folder| *folder != "library")
        .map(|folder| folder_name(folder).to_string())
        .collect();
    if !folders.is_empty() {
        rows.push((
            icons::FOLDER,
            rox_i18n::t!(
                "settings-plugins-card-ask-folders",
                folders = folders.join(", ")
            ),
            read_only(),
        ));
    }

    rows
}

fn ask_row(icon: &'static str, text: SharedString, note: SharedString, tint: Rgba) -> Div {
    div()
        .flex()
        .items_start()
        .gap(tokens::SPACE_SM)
        .child(
            svg()
                .path(icon)
                .size(px(14.))
                .mt(px(1.))
                .flex_none()
                .text_color(tint),
        )
        .child(
            div()
                .min_w_0()
                .flex_1()
                .flex()
                .flex_col()
                .child(div().text_xs().text_color(palette::text()).child(text))
                .child(
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(note),
                ),
        )
}

fn asks_line(asks: &wire::Asks, hosts_unheld: bool) -> SharedString {
    let reach = match (asks.network, asks.hosts.is_empty()) {
        (false, _) => None,
        (true, false) if !hosts_unheld => Some(Reach::Listed),
        (true, _) => Some(Reach::Any),
    };

    sandboxed_line(!asks.read.is_empty(), reach)
}

fn runs_block(entry: &Entry, listing: &Listing) -> Option<Div> {
    let tier = entry.tier.as_ref()?;
    let renderer = entry.kind == Kind::Renderer;
    let unavailable = listing.unavailable.as_ref();

    let (icon, _, color) = tier_words(tier, unavailable.is_none());
    let strong = tier_tone(tier, unavailable.is_none()) == Tone::Strong;

    let uses = || match renderer {
        true => rox_i18n::t!("settings-plugins-card-sandboxed-uses"),
        false => rox_i18n::t!("settings-plugins-card-sandboxed-uses-plugin"),
    };
    let lines: Vec<SharedString> = match (tier, unavailable) {
        (Tier::Sandboxed | Tier::Asks(_), Some(why)) => vec![
            rox_i18n::t!("settings-plugins-card-not-sandboxed"),
            no_sandbox(why, renderer),
        ],
        (Tier::Sandboxed, None) => vec![rox_i18n::t!("settings-plugins-card-sandboxed"), uses()],
        (Tier::Asks(asks), None) => vec![asks_line(asks, listing.hosts_unheld), uses()],
        (Tier::Unconfined, _) => vec![rox_i18n::t!("settings-plugins-card-not-sandboxed")],
        (Tier::Unknown, _) => vec![rox_i18n::t!("catalog-runs-unknown")],
    };
    let mut lines = lines.into_iter();

    let sentence = div()
        .flex()
        .items_start()
        .gap(tokens::SPACE_SM)
        .child(
            svg()
                .path(icon)
                .size(px(16.))
                .mt(px(1.))
                .flex_none()
                .text_color(color),
        )
        .child(
            div()
                .min_w_0()
                .flex_1()
                .flex()
                .flex_col()
                .gap(tokens::SPACE_XS)
                .children(lines.next().map(|line| {
                    div()
                        .text_sm()
                        .text_color(palette::text_bright())
                        .when(strong, |d| d.font_weight(FontWeight::SEMIBOLD))
                        .child(line)
                }))
                .children(
                    lines.map(|line| div().text_xs().text_color(palette::text()).child(line)),
                ),
        );

    let mut block = div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .p(tokens::SPACE_SM)
        .pl(tokens::SPACE_MD)
        .rounded(tokens::RADIUS)
        .bg(palette::alpha(color, if strong { 0x30 } else { 0x1c }))
        .map(|d| match strong {
            true => d.border_1().border_color(color),
            false => d.border_l(px(2.)).border_color(color),
        })
        .child(sentence);

    if let (Some(asks), None) = (tier.asks(), unavailable) {
        block = block
            .child(
                div()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("settings-plugins-card-asks")),
            )
            .children(
                ask_rows(asks)
                    .into_iter()
                    .map(|(icon, text, note)| ask_row(icon, text, note, color)),
            );
    }

    Some(
        div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_XS)
            .pt(tokens::SPACE_XS)
            .child(
                div()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("catalog-runs")),
            )
            .child(block)
            .child(
                div()
                    .text_xs()
                    .text_color(palette::text_faint())
                    .child(rox_i18n::t!("catalog-runs-card")),
            ),
    )
}

fn moved_block(moved: Moved) -> Div {
    let warn = palette::tone_warn();
    let line = |said: SharedString| div().text_xs().text_color(palette::text()).child(said);

    match moved {
        Moved::Wider(wider) => {
            let rows = wider.into_iter().map(|wider| {
                let (icon, said) = match wider {
                    wire::Wider::Unconfined => {
                        (icons::SHIELD_OFF, rox_i18n::t!("catalog-tier-unconfined"))
                    }
                    wire::Wider::Network => (
                        icons::GLOBE,
                        rox_i18n::t!("settings-plugins-card-ask-network"),
                    ),
                    wire::Wider::Hosts => (icons::GLOBE, rox_i18n::t!("catalog-wider-hosts")),
                    wire::Wider::Read(folder) if folder == "library" => (
                        icons::MUSIC,
                        rox_i18n::t!("settings-plugins-card-ask-library"),
                    ),
                    wire::Wider::Read(folder) => (
                        icons::FOLDER,
                        rox_i18n::t!(
                            "settings-plugins-card-ask-folders",
                            folders = folder_name(&folder).to_string()
                        ),
                    ),
                };
                mark(icon, said, warn)
            });

            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(tokens::SPACE_XS)
                        .text_xs()
                        .text_color(warn)
                        .child(svg().path(icons::ALERT).size(px(12.)).text_color(warn))
                        .child(rox_i18n::t!("catalog-update-wider")),
                )
                .children(rows.map(|row| row.pl(tokens::SPACE_MD)))
        }

        Moved::Changed(was) => {
            let (_, was, _) = tier_words(&was, true);
            div().child(line(rox_i18n::t!(
                "catalog-update-changed",
                was = was.to_string()
            )))
        }

        Moved::Unknown => div().child(line(rox_i18n::t!("catalog-update-uncompared"))),
    }
}

fn platform_name(key: &str) -> String {
    let (os, arch) = key.split_once('-').unwrap_or((key, ""));
    let os = match os {
        "linux" => "Linux",
        "macos" => "macOS",
        "windows" => "Windows",
        os => os,
    };
    let arch = match arch {
        "x86_64" => "x86-64",
        "aarch64" => "ARM",
        arch => arch,
    };

    match arch.is_empty() {
        true => os.to_string(),
        false => format!("{os} ({arch})"),
    }
}

fn bar(fraction: f32) -> Div {
    div()
        .h(px(4.))
        .w_full()
        .rounded(px(2.))
        .bg(palette::bg_root())
        .child(
            div()
                .h_full()
                .rounded(px(2.))
                .w(relative(fraction.clamp(0.0, 1.0)))
                .bg(palette::accent()),
        )
}

fn link_view(link: Link) -> AnyElement {
    let url = link.url;

    div()
        .flex()
        .items_center()
        .gap(px(2.))
        .text_color(palette::accent())
        .underline()
        .cursor_pointer()
        .hover(|d| d.text_color(palette::accent_hover()))
        .on_mouse_down(MouseButton::Left, move |_, _, cx: &mut App| {
            rox_core::desktop::open_url(cx, "catalog: open link", &url)
        })
        .child(SharedString::from(link.host))
        .child(Icon::default().path(icons::EXTERNAL_LINK).xsmall())
        .into_any_element()
}

impl Render for CatalogWindow {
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
                .child(self.search_row())
                .when(self.listing.is_some(), |d| d.child(self.tab_row(cx)))
                .children(self.status_row(cx))
                .child(body)
                .into_any_element()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_object_update_says_it_was_offered_like_an_install() {
        assert!(matches!(settled(true, false), Some(Outcome::ObjectUpdated)));

        assert!(settled(false, false).is_none());

        assert!(matches!(settled(true, true), Some(Outcome::Quiet)));
        assert!(matches!(settled(false, true), Some(Outcome::Quiet)));
    }

    fn summary(id: &str, kind: &str, fields: serde_json::Value) -> Summary {
        let mut value = serde_json::json!({
            "id": id,
            "kind": kind,
            "name": id,
            "author": "someone",
            "summary": "One line.",
            "latest": {
                "version": "1.0",
                "file": format!("files/{id}.roxw"),
                "bytes": 10,
                "sha256": "0".repeat(64),
                "min_rox": "2.0.0",
            },
        });
        for (key, field) in fields.as_object().unwrap() {
            value[key] = field.clone();
        }

        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn search_matches_name_author_summary_and_tags() {
        let aurora = entry(&summary(
            "aurora",
            "workspace",
            serde_json::json!({
                "name": "Aurora Borealis",
                "author": "Night Owl",
                "summary": "Green ribbons over a dark sky.",
                "tags": ["minimal", "Dark"],
            }),
        ));

        for query in [
            "aurora", "BOREALIS", "owl", "ribbons", "minimal", "dark", "",
        ] {
            assert!(matches(&aurora, query), "{query:?}");
        }

        assert!(matches(&aurora, "owl minimal"));
        assert!(!matches(&aurora, "owl sunrise"));

        assert!(!matches(&aurora, "roxw"));
    }

    #[test]
    fn the_updates_tab_hides_when_there_are_none() {
        assert!(!tabs(0).contains(&Tab::Updates));
        assert_eq!(
            tabs(0),
            vec![Tab::Workspaces, Tab::Renderers, Tab::Plugins, Tab::Objects]
        );
        assert_eq!(tabs(2).last(), Some(&Tab::Updates));

        let lamp = entry(&summary("lamp", "object", serde_json::json!({})));
        let updates: HashSet<String> = ["object/lamp".to_string()].into();
        assert!(in_tab(&lamp, Tab::Updates, &updates));
        assert!(in_tab(&lamp, Tab::Objects, &updates));
        assert!(!in_tab(&lamp, Tab::Updates, &HashSet::new()));
    }

    fn named(link: &str) -> Option<String> {
        install_name(link)
    }

    #[test]
    fn a_link_opens_on_its_kind_and_id() {
        assert_eq!(
            named("rox://install/workspace/aurora").as_deref(),
            Some("workspace/aurora")
        );
        assert_eq!(
            named("ROX://install/plugin/tones-2").as_deref(),
            Some("plugin/tones-2")
        );
        assert_eq!(
            named("rox://install/renderer/zealsprince-aero").as_deref(),
            Some("renderer/zealsprince-aero")
        );
        assert_eq!(
            named("rox://install/object/lamp").as_deref(),
            Some("object/lamp")
        );
    }

    #[test]
    fn a_link_with_one_trailing_slash_opens_on_its_kind_and_id() {
        assert_eq!(
            named("rox://install/workspace/aurora/").as_deref(),
            Some("workspace/aurora")
        );
        assert_eq!(
            named("ROX://install/plugin/tones-2/").as_deref(),
            Some("plugin/tones-2")
        );
    }

    #[test]
    fn a_link_in_the_old_form_opens_nothing() {
        for link in ["rox://install/aurora", "rox://install/zealsprince-aero/"] {
            assert_eq!(named(link), None, "{link}");
            assert!(install_rest(link).is_some_and(is_slug), "{link}");
        }
    }

    #[test]
    fn a_link_with_more_after_the_slash_is_dropped() {
        for link in [
            "rox://install/workspace/aurora//",
            "rox://install/workspace/aurora/x",
            "rox://install/workspace/aurora/?",
            "rox://install/workspace/aurora/#now",
            "rox://install/workspace//",
            "rox://install//aurora",
            "rox://install//workspace/aurora",
        ] {
            assert_eq!(named(link), None, "{link}");
        }
    }

    #[test]
    fn a_link_with_a_query_is_dropped() {
        for link in [
            "rox://install/workspace/aurora?file=https://elsewhere.example/a.roxw",
            "rox://install/workspace/aurora?",
            "rox://install/workspace/aurora?/",
            "rox://install/workspace/aurora#now",
            "rox://install/workspace/aurora#/",
            "rox://install/workspace/aurora/files/x.roxw",
        ] {
            assert_eq!(named(link), None, "{link}");
        }
    }

    #[test]
    fn a_link_with_a_bad_kind_or_id_is_dropped() {
        for link in [
            "rox://install/",
            "rox://install/renderer/",
            "rox://install/renderer/Aurora",
            "rox://install/renderer/-flag",
            "rox://install/renderer/../index",
            "rox://install/renderer/aur%6Fra",
            "rox://install/renderer/a b",
            "rox://install/renderer/aurora\n",
            "rox://install/renderer/über",
            "rox://install/theme/aurora",
            "rox://install/unknown/aurora",
            "rox://install/Renderer/aurora",
            &format!("rox://install/renderer/{}", "a".repeat(65)),
        ] {
            assert_eq!(named(link), None, "{link:?}");
        }

        assert_eq!(
            named(&format!("rox://install/plugin/{}", "a".repeat(64))).map(|name| name.len()),
            Some("plugin/".len() + 64)
        );
    }

    #[test]
    fn a_link_to_another_action_is_dropped() {
        for link in [
            "rox://open/workspace/aurora",
            "rox://INSTALL/workspace/aurora",
            "rox://install-now/workspace/aurora",
            "rox:install/workspace/aurora",
            "rox:///install/workspace/aurora",
            "https://install/workspace/aurora",
            "rox://",
            "rox",
            "",
        ] {
            assert_eq!(named(link), None, "{link}");
        }
    }

    #[test]
    fn catalog_text_is_plain_and_bounded() {
        assert_eq!(
            line("A\u{202E}gnp.exe\u{202C}\tname\r\nhere\u{0007}", 80),
            "Agnp.exe name here"
        );
        assert_eq!(line("  \u{200B}  ", 80), "");

        assert_eq!(line("<b>bold</b> **x**", 80), "<b>bold</b> **x**");

        assert_eq!(line(&"ü".repeat(100), 10), format!("{}...", "ü".repeat(7)));

        assert_eq!(
            block("one\n\n\n\ntwo\r\nthree\n\n", 100, 10),
            "one\n\ntwo\nthree"
        );
        assert_eq!(block(&"x\n".repeat(50), 1000, 3), "x\nx\nx\n...");

        let bare = entry(&summary(
            "bare",
            "plugin",
            serde_json::json!({ "name": "\u{202E}" }),
        ));
        assert_eq!(bare.name, "bare");
    }

    #[test]
    fn a_selection_from_another_tab_does_not_stay_open() {
        let listing = Listing {
            entries: vec![
                entry(&summary("aero", "workspace", serde_json::json!({}))),
                entry(&summary("roxr-aero", "plugin", serde_json::json!({}))),
            ],
            updates: ["workspace/aero".to_string()].into(),
            ..Listing::default()
        };

        assert!(selection_in_tab(
            &listing,
            Some("workspace/aero"),
            Tab::Workspaces
        ));
        assert!(!selection_in_tab(
            &listing,
            Some("workspace/aero"),
            Tab::Plugins
        ));
        assert!(selection_in_tab(
            &listing,
            Some("plugin/roxr-aero"),
            Tab::Plugins
        ));

        assert!(selection_in_tab(
            &listing,
            Some("workspace/aero"),
            Tab::Updates
        ));
        assert!(!selection_in_tab(
            &listing,
            Some("plugin/roxr-aero"),
            Tab::Updates
        ));

        assert!(!selection_in_tab(&listing, None, Tab::Workspaces));
        assert!(!selection_in_tab(&listing, Some("gone"), Tab::Workspaces));
    }

    #[test]
    fn a_renderer_lists_under_renderers_whatever_its_name() {
        let bars = entry(&summary("bars", "renderer", serde_json::json!({})));
        let none = HashSet::new();

        assert!(in_tab(&bars, Tab::Renderers, &none));
        assert!(!in_tab(&bars, Tab::Plugins, &none));
        assert_eq!(Tab::of(Kind::Renderer), Some(Tab::Renderers));
        assert_eq!(
            kind_label(Kind::Renderer),
            rox_i18n::t!("catalog-kind-renderer")
        );
    }

    #[test]
    fn a_card_shows_every_preview_a_package_may_carry() {
        let pictures = |n: usize| -> Vec<Preview> {
            (0..n)
                .map(|ix| Preview {
                    file: format!("previews/{ix}.png"),
                    ..Preview::default()
                })
                .collect()
        };
        let card = |n: usize| {
            detail(
                Record {
                    id: "aero".into(),
                    previews: pictures(n),
                    ..Record::default()
                },
                "",
            )
        };

        let most = rox_package::preview::MAX_COUNT;
        assert_eq!(card(most).previews.len(), most);
        assert_eq!(card(most + 1).previews.len(), most);
    }

    fn listed(fields: &[(&str, &str, serde_json::Value)]) -> Listing {
        let packages: Vec<serde_json::Value> = fields
            .iter()
            .map(|(id, kind, extra)| {
                let mut value = serde_json::json!({
                    "id": id,
                    "kind": kind,
                    "name": id,
                    "author": "someone",
                    "summary": "One line.",
                    "latest": {
                        "version": "1.0",
                        "file": format!("files/{id}.{}", rox_net::sources::catalog::Kind::ext(
                            serde_json::from_value(serde_json::json!(kind)).unwrap(),
                        )
                        .unwrap_or("zip")),
                        "bytes": 10,
                        "sha256": "0".repeat(64),
                        "min_rox": "2.0.0",
                    },
                });
                for (key, field) in extra.as_object().unwrap() {
                    value[key] = field.clone();
                }
                value
            })
            .collect();
        let text = serde_json::json!({ "version": 1, "packages": packages }).to_string();

        Listing {
            entries: wire::parse_index(&text)
                .unwrap()
                .packages
                .iter()
                .map(entry)
                .collect(),
            platform: "linux-x86_64".into(),
            ..Listing::default()
        }
    }

    fn ids(listing: &Listing, view: &View) -> Vec<String> {
        view.hits
            .iter()
            .map(|&ix| listing.entries[ix].id.clone())
            .collect()
    }

    fn mixed() -> Listing {
        use serde_json::json;

        listed(&[
            ("loose", "plugin", json!({ "sandbox": "unconfined" })),
            ("silent", "plugin", json!({})),
            ("tones", "plugin", json!({ "sandbox": "sandboxed" })),
            (
                "far",
                "plugin",
                json!({ "sandbox": "sandboxed", "platforms": ["macos-aarch64"] }),
            ),
            (
                "radio",
                "plugin",
                json!({ "sandbox": "sandboxed", "asks": { "network": true } }),
            ),
            ("bars", "renderer", json!({ "sandbox": "unconfined" })),
        ])
    }

    #[test]
    fn the_default_view_lists_the_sandboxed_and_counts_the_rest() {
        let listing = mixed();

        let shown = view(&listing, Tab::Plugins, "", false, None);
        assert_eq!(ids(&listing, &shown), vec!["tones", "radio", "far"]);
        assert_eq!((shown.held, shown.loose, shown.no_build), (2, 2, 1));

        assert!(listing.entries[1].tier == Some(Tier::Unknown));

        let all = view(&listing, Tab::Plugins, "", true, None);
        assert_eq!(
            ids(&listing, &all),
            vec!["tones", "radio", "loose", "silent", "far"]
        );
        assert_eq!((all.held, all.loose), (0, 2));

        let renderers = view(&listing, Tab::Renderers, "", false, None);
        assert!(renderers.hits.is_empty());
        assert_eq!((renderers.held, renderers.loose), (1, 1));
    }

    #[test]
    fn a_search_says_what_the_filter_holds_back() {
        let listing = mixed();

        let searched = view(&listing, Tab::Plugins, "loose", false, None);
        assert!(searched.hits.is_empty());
        assert_eq!((searched.held, searched.loose), (1, 2));

        let missed = view(&listing, Tab::Plugins, "nothing", false, None);
        assert_eq!((missed.held, missed.loose), (0, 2));
    }

    #[test]
    fn an_entry_asked_for_by_name_lists_whatever_the_filter_says() {
        let listing = mixed();

        let linked = view(&listing, Tab::Plugins, "", false, Some("plugin/loose"));
        assert_eq!(
            ids(&listing, &linked),
            vec!["tones", "radio", "loose", "far"]
        );
        assert_eq!(linked.held, 1);
    }

    #[test]
    fn updates_hold_nothing_back() {
        let mut listing = mixed();
        listing.updates = ["plugin/loose".to_string(), "renderer/bars".to_string()].into();

        let updates = view(&listing, Tab::Updates, "", false, None);
        assert_eq!(ids(&listing, &updates), vec!["loose", "bars"]);
        assert_eq!((updates.held, updates.loose), (0, 0));
    }

    #[test]
    fn without_a_sandbox_here_everything_that_runs_code_is_held_back() {
        let mut listing = mixed();
        listing.unavailable = Some(Unavailable::Platform);

        let shown = view(&listing, Tab::Plugins, "", false, None);
        assert!(shown.hits.is_empty());
        assert_eq!(shown.loose, 5);

        let looks = listed(&[("aurora", "workspace", serde_json::json!({}))]);
        assert!(!loose(&looks.entries[0], false));
    }

    #[test]
    fn an_update_says_what_it_reaches_that_the_installed_one_doesnt() {
        let mut listing = mixed();
        listing.updates = [
            "plugin/radio".to_string(),
            "plugin/tones".to_string(),
            "plugin/loose".to_string(),
        ]
        .into();
        listing
            .was
            .insert("plugin/radio".into(), Some(Tier::Sandboxed));
        listing
            .was
            .insert("plugin/tones".into(), Some(Tier::Sandboxed));
        listing.was.insert("plugin/loose".into(), None);

        let by_id = |id: &str| listing.entries.iter().find(|e| e.id == id).unwrap();
        assert!(matches!(
            moved(by_id("radio"), &listing),
            Some(Moved::Wider(wider)) if wider == vec![wire::Wider::Network]
        ));
        assert!(moved(by_id("tones"), &listing).is_none());
        assert!(matches!(
            moved(by_id("loose"), &listing),
            Some(Moved::Unknown)
        ));
        assert!(moved(by_id("far"), &listing).is_none());
    }

    #[test]
    fn a_plugin_and_a_renderer_sharing_an_id_list_and_select_apart() {
        use serde_json::json;

        let mut listing = listed(&[
            ("aero", "plugin", json!({ "sandbox": "sandboxed" })),
            ("aero", "renderer", json!({ "sandbox": "sandboxed" })),
        ]);
        listing.installed = ["renderer/aero".to_string()].into();

        let plugins = view(&listing, Tab::Plugins, "", false, Some("renderer/aero"));
        let renderers = view(&listing, Tab::Renderers, "", false, None);
        assert_eq!(plugins.hits, [0]);
        assert_eq!(renderers.hits, [1]);
        assert!(!selection_in_tab(
            &listing,
            Some("renderer/aero"),
            Tab::Plugins
        ));
        assert!(selection_in_tab(
            &listing,
            Some("renderer/aero"),
            Tab::Renderers
        ));

        let installed: Vec<bool> = listing
            .entries
            .iter()
            .map(|entry| listing.installed.contains(&entry.key))
            .collect();
        assert_eq!(installed, [false, true]);
    }

    #[test]
    fn a_catalog_entrys_headline_is_the_one_its_card_will_show() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let asks = |network: bool, hosts: &[&str], read: &[&str]| wire::Asks {
            network,
            hosts: hosts.iter().map(|host| host.to_string()).collect(),
            read: read.iter().map(|folder| folder.to_string()).collect(),
        };
        let key = |asks: wire::Asks, unheld: bool| asks_line(&asks, unheld);

        assert_eq!(
            key(asks(true, &[], &[]), false),
            rox_i18n::t!("settings-plugins-card-sandboxed-network")
        );
        assert_eq!(
            key(asks(true, &["example.org"], &[]), false),
            rox_i18n::t!("settings-plugins-card-sandboxed-hosts")
        );
        assert_eq!(
            key(asks(true, &["example.org"], &[]), true),
            rox_i18n::t!("settings-plugins-card-sandboxed-network")
        );
        assert_eq!(
            key(asks(false, &[], &["music"]), false),
            rox_i18n::t!("settings-plugins-card-sandboxed-folders")
        );
        assert_eq!(
            key(asks(true, &["example.org"], &["library"]), false),
            rox_i18n::t!("settings-plugins-card-sandboxed-folders-hosts")
        );
        assert_eq!(
            key(asks(true, &[], &["music"]), false),
            rox_i18n::t!("settings-plugins-card-sandboxed-folders-network")
        );
    }

    #[test]
    fn a_platform_reads_as_its_systems_name() {
        assert_eq!(platform_name("linux-x86_64"), "Linux (x86-64)");
        assert_eq!(platform_name("macos-aarch64"), "macOS (ARM)");
        assert_eq!(platform_name("plan9-mips"), "plan9 (mips)");
    }
}
