use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationExt as _, AnyElement, AnyWindowHandle, App, Axis, Context, Div, ElementId,
    EventEmitter, FocusHandle, Focusable, KeyDownEvent, Modifiers, MouseButton, MouseDownEvent,
    ObjectFit, Pixels, ScrollStrategy, SharedString, Subscription, Task, WeakEntity, Window,
    canvas, div, ease_out_quint, img, prelude::*, px, size, svg,
};
use gpui_component::button::Button;
use gpui_component::menu::{ContextMenuExt, PopupMenu, PopupMenuItem};
use gpui_component::{Icon, Sizable, VirtualListScrollHandle, v_virtual_list};
use rox_core::QUEUE_CAP;
use rox_core::fmt::fmt_track_no;
use rox_core::settings::SyncedCollection;
use rox_dock::{Panel, PanelEvent, PanelView, TabPanel};
use rox_library::cue::{TrackKey, source_id};
use rox_library::listen_time::Context as ListenContext;
use rox_library::members::{self, PluginTrack};
use rox_library::order::Kind;
use rox_panel_api::actions::{FocusSearch, JumpToPlaying};
use rox_panel_api::library_read::LibraryRead;
use rox_panel_api::order::{OrderControl, Picked};
use rox_panel_api::plugin_actions;
use rox_panel_api::spin::Spinner;
use rox_panel_api::toast::Toast;
use rox_services::catalog::Heard;
use rox_services::library_io;
use rox_services::plugins::{
    self, Entry, Field, FieldKind, FieldValue, GoTo, NodeKind, Notice, NoticeLink, Page, RadioSeed,
    SortLevel, Sortable, SortedNode, Target, Unavailable, Values, View,
};
use serde::{Deserialize, Serialize};

use crate::assets::icons;
use crate::catalog::LibraryEvent;
use crate::design::{palette, tokens};
use crate::panel::{
    self, AppState, FlickState, PageBody, PanelChrome, PanelSettings, Query, Section, Then, Tone,
    WithIds,
};
use crate::panel_settings;
use crate::player::fmt_time;
use crate::playing_bars::{self, PlayingBars};
use crate::query::search::{SearchBox, SearchEvent};
use crate::selection::SelectionEvent;
use crate::settings::ui::{IconButton, SmallButton, icon_button};
use crate::thumbs::Thumb;

mod chrome;
mod menus;
mod ordering;
mod rows;

const ROW_H: Pixels = px(40.);

const TILE: Pixels = px(112.);
const SHELF_H: Pixels = px(172.);

const FALLBACK_COLS: usize = 4;

const ART: Pixels = px(32.);

const NODE_ROW: &str = "source-node-row";

const TRACK_ROW: &str = "source-track-row";

const VEIL: f32 = 0.55;

#[derive(Clone, Copy, PartialEq)]
enum Held {
    Out,
    Saved,
    Kept,
}

const NODE_TILE: &str = "source-node-tile";

#[derive(Clone, Copy, PartialEq)]
enum KeepOn {
    Row,
    Tile,
}

const FIELD_W: Pixels = px(64.);

const TRACK_NO_W: Pixels = px(20.);

const SORT_CAP: usize = 1000;

const UP_NEXT: usize = 3;

const UP_NEXT_LINE_H: Pixels = px(28.);
const UP_NEXT_ART: Pixels = px(20.);

fn play_window(len: usize, at: usize, cap: usize) -> (std::ops::Range<usize>, usize) {
    let lo = at.saturating_sub(cap / 2);
    let hi = (lo + cap).min(len);
    let lo = hi.saturating_sub(cap).min(lo);

    (lo..hi, at - lo)
}

#[derive(Clone, Debug, PartialEq)]
enum Visual {
    Row(usize),
    Shelf(std::ops::Range<usize>),
    Line(std::ops::Range<usize>),
}

fn layout(entries: &[Entry], cols: usize) -> Vec<Visual> {
    let mut out = Vec::new();
    let mut ix = 0;

    while ix < entries.len() {
        out.push(Visual::Row(ix));

        if matches!(entries[ix], Entry::Section { tiles: true, .. }) {
            let start = ix + 1;
            let end = entries[start..]
                .iter()
                .position(|entry| matches!(entry, Entry::Section { .. }))
                .map_or(entries.len(), |at| start + at);

            if end > start {
                out.push(Visual::Shelf(start..end));
            }
            ix = end;
        } else {
            ix += 1;
        }
    }

    if let [Visual::Row(0), Visual::Shelf(run)] = out.as_slice() {
        let run = run.clone();
        let cols = cols.max(1);

        return std::iter::once(Visual::Row(0))
            .chain(
                run.clone()
                    .step_by(cols)
                    .map(|start| Visual::Line(start..(start + cols).min(run.end))),
            )
            .collect();
    }

    out
}

fn visual_of(visuals: &[Visual], ix: usize) -> Option<usize> {
    visuals.iter().position(|visual| match visual {
        Visual::Row(row) => *row == ix,
        Visual::Shelf(range) | Visual::Line(range) => range.contains(&ix),
    })
}

fn shelf_under(visuals: &[Visual], heading: usize) -> Option<std::ops::Range<usize>> {
    visuals.iter().find_map(|visual| match visual {
        Visual::Shelf(run) if run.start == heading + 1 => Some(run.clone()),
        _ => None,
    })
}

fn slide(shelf: &gpui::ScrollHandle, by: Pixels) {
    let mut offset = shelf.offset();
    let reach = shelf.max_offset().width;
    offset.x = (offset.x + by).clamp(-reach, px(0.));
    shelf.set_offset(offset);
}

fn kept_line(subtitle: &str, count: usize) -> SharedString {
    let count = rox_i18n::t!("source-browser-members", count = count as u64);
    match subtitle.is_empty() {
        true => count,
        false => format!("{subtitle}, {count}").into(),
    }
}

pub fn node_glyph(kind: Option<NodeKind>, collection: bool) -> &'static str {
    match (kind, collection) {
        (Some(NodeKind::Album), _) => icons::DISC,
        (Some(NodeKind::Playlist), _) | (None, true) => icons::LIST_MUSIC,
        (Some(NodeKind::Artist), _) => icons::USER,
        (Some(NodeKind::Folder), _) | (None, false) => icons::FOLDER,
    }
}

struct MenuOrigin(WeakEntity<SourceBrowserPanel>);

impl gpui::Global for MenuOrigin {}

pub fn go_to_open(
    state: &AppState,
    source: &str,
    target: &Target,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let origin = cx
        .try_global::<MenuOrigin>()
        .and_then(|origin| origin.0.upgrade())
        .filter(|browser| browser.read(cx).config.source == source);
    if let Some(browser) = origin {
        browser.update(cx, |this, cx| this.open_target(target, cx));

        let tabs = browser
            .read(cx)
            .tab_panel
            .as_ref()
            .and_then(|tabs| tabs.upgrade());
        if let Some(tabs) = tabs {
            let panel: Arc<dyn PanelView> = Arc::new(browser);
            tabs.update(cx, |tabs, cx| tabs.focus_panel(&panel, window, cx));
        }
        return true;
    }

    for tabs in state.tab_hosts.read(cx).groups() {
        let found = tabs.read(cx).panels().iter().find_map(|panel| {
            let browser = panel.view().downcast::<SourceBrowserPanel>().ok()?;
            (browser.read(cx).config.source == source).then(|| (panel.clone(), browser))
        });

        if let Some((panel, browser)) = found {
            browser.update(cx, |this, cx| this.open_target(target, cx));
            tabs.update(cx, |tabs, cx| tabs.focus_panel(&panel, window, cx));
            return true;
        }
    }

    false
}

/// Shows the page of the last node of `path`, a run of nodes from the top of `source` down, in
/// an External Sources panel on the source in this window, with `path` as its trail. Its tab
/// comes forward and the keyboard stays where it was. False when the window has none.
///
/// Every window shares `tab_hosts`, so groups in another window are skipped.
pub fn show_path(
    state: &AppState,
    source: &str,
    path: &[Target],
    window: &mut Window,
    cx: &mut App,
) -> bool {
    if path.is_empty() {
        return false;
    }

    let mut found = None;
    for tabs in state.tab_hosts.read(cx).groups() {
        if !in_window(&tabs, window, cx) {
            continue;
        }

        let hit = tabs.read(cx).panels().iter().find_map(|panel| {
            let browser = panel.view().downcast::<SourceBrowserPanel>().ok()?;
            (browser.read(cx).config.source == source).then(|| (panel.clone(), browser))
        });
        let Some((panel, browser)) = hit else {
            continue;
        };

        // A browser already in front beats one behind another tab.
        let front = tabs.read(cx).active_panel(cx).as_ref() == Some(&panel);
        if front {
            found = Some((tabs, panel, browser, true));
            break;
        }
        found.get_or_insert((tabs, panel, browser, false));
    }

    let Some((tabs, panel, browser, front)) = found else {
        return false;
    };

    browser.update(cx, |this, cx| {
        let place = Place::along(path);
        if *this.listing.target() != place {
            this.go(place, cx);
        }
    });

    if !front {
        let held = window.focused(cx);
        tabs.update(cx, |tabs, cx| tabs.focus_panel(&panel, window, cx));
        if let Some(held) = held {
            window.focus(&held);
        }
    }

    true
}

/// Whether `tabs` sits in `window`, asked of the docks it nests in when called.
pub fn in_window(tabs: &gpui::Entity<TabPanel>, window: &Window, cx: &App) -> bool {
    let here = window.window_handle();
    match rox_dock::home_of(tabs, cx) {
        Some(rox_dock::Home::Window(home)) => home == here,

        Some(rox_dock::Home::Host(host)) => {
            rox_panel_api::panel::popout_window(host, cx) == Some(here.window_id().as_u64())
        }

        None => false,
    }
}

pub fn opened_at(
    state: AppState,
    source: String,
    target: &Target,
    window: &mut Window,
    cx: &mut App,
) -> gpui::Entity<SourceBrowserPanel> {
    let config = SourceBrowserConfig {
        source,
        ..SourceBrowserConfig::default()
    };
    let browser = cx.new(|cx| SourceBrowserPanel::new(state, config, window, cx));
    browser.update(cx, |this, cx| this.open_target(target, cx));
    browser
}

/// Makes an External Sources panel on `source` at the last node of `path`, with `path` as its
/// trail.
pub fn opened_along(
    state: AppState,
    source: String,
    path: &[Target],
    window: &mut Window,
    cx: &mut App,
) -> gpui::Entity<SourceBrowserPanel> {
    let config = SourceBrowserConfig {
        source,
        ..SourceBrowserConfig::default()
    };
    let browser = cx.new(|cx| SourceBrowserPanel::new(state, config, window, cx));
    browser.update(cx, |this, cx| this.go(Place::along(path), cx));
    browser
}

fn go_to_item(
    label: SharedString,
    target: Target,
    panel: WeakEntity<SourceBrowserPanel>,
) -> PopupMenuItem {
    PopupMenuItem::new(label)
        .icon(Icon::default().path(node_glyph(target.kind, target.collection)))
        .on_click(move |_, _, cx| {
            panel
                .update(cx, |this, cx| this.go(this.gone_to(&target), cx))
                .ok();
        })
}

#[derive(Clone, Copy)]
enum NodePlay {
    Play,
    Next,
    Queue,
}

const PAGE_AHEAD: usize = 20;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SourceBrowserConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    pub source: String,
    pub home: bool,
    pub notice: bool,
    /// The order each place was last sorted by, oldest first.
    #[serde(
        deserialize_with = "ordering::lenient",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub orders: Vec<ordering::PlaceOrder>,
}

impl Default for SourceBrowserConfig {
    fn default() -> Self {
        SourceBrowserConfig {
            chrome: PanelChrome::default(),
            source: String::new(),
            home: true,
            notice: true,
            orders: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Crumb {
    id: String,
    title: String,
    query: Option<String>,
    collection: bool,
    kind: Option<NodeKind>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Place {
    trail: Vec<Crumb>,
    query: Option<String>,
    view: Option<String>,
    library: bool,
}

/// A playlist's listing played as a whole or from one of its tracks files under the playlist.
/// A search inside it, or any other node, files under nothing.
fn heard_from(source: &str, place: &Place) -> ListenContext {
    match place.node() {
        Some(crumb) if crumb.kind == Some(NodeKind::Playlist) => ListenContext::SourcePlaylist {
            source: source.to_string(),
            remote: crumb.id.clone(),
            name: crumb.title.clone(),
        },

        _ => ListenContext::None,
    }
}

impl Place {
    fn library() -> Place {
        Place {
            library: true,
            ..Place::default()
        }
    }

    fn along(path: &[Target]) -> Place {
        let trail = path
            .iter()
            .map(|node| Crumb {
                id: node.id.clone(),
                title: node.title.clone(),
                query: None,
                collection: node.collection,
                kind: node.kind,
            })
            .collect();

        Place {
            trail,
            ..Place::default()
        }
    }

    fn node(&self) -> Option<&Crumb> {
        match self.query {
            Some(_) => None,
            None => self.trail.last().filter(|crumb| crumb.query.is_none()),
        }
    }

    fn is_root(&self) -> bool {
        self.trail.is_empty() && self.query.is_none() && !self.library
    }

    fn going_to(mut self, target: &Target) -> Place {
        if let Some(at) = self
            .trail
            .iter()
            .position(|crumb| crumb.query.is_none() && crumb.id == target.id)
        {
            self.trail.truncate(at + 1);
            self.query = None;
            self.view = None;
            return self;
        }

        if self
            .node()
            .is_some_and(|crumb| matches!(crumb.kind, Some(NodeKind::Album | NodeKind::Artist)))
        {
            self.trail.pop();
        }

        self.opening(Crumb {
            id: target.id.clone(),
            title: target.title.clone(),
            query: None,
            collection: target.collection,
            kind: target.kind,
        })
    }

    fn opening(mut self, crumb: Crumb) -> Place {
        self.view = None;

        if let Some(query) = self.query.take() {
            self.trail.push(Crumb {
                id: String::new(),
                title: query.clone(),
                query: Some(query),
                collection: false,
                kind: None,
            });
        }

        self.trail.push(crumb);
        self
    }
}

#[derive(Debug, PartialEq)]
enum Landed {
    Stale,
    Replaced {
        moved: bool,
    },
    Appended,
    /// A later page sorted otherwise than the first, so the place is listed again.
    Drifted,
    Failed,
}

struct PlayedFrom {
    place: Place,
    keys: HashSet<String>,
}

struct Pending {
    generation: u64,
    place: Option<Place>,
    home: bool,
    /// The order asked of the place.
    order: Vec<ordering::Level>,
    /// Whether this is the second ask of a place, made with an order the first page said
    /// the place takes.
    again: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
enum Home {
    #[default]
    None,
    Next(String),
    Paging(String),
}

/// A node read to be played: as its service lists it, or for an order the panel finishes.
enum NodeRead {
    Listed(Task<Result<Vec<PluginTrack>, String>>),
    Sorted(Task<Result<SortedNode, String>>, Vec<ordering::Level>),
}

/// The rows of `entries` to sort, with what the library holds of their tracks.
fn order_rows<'a>(
    entries: &'a [Entry],
    values: &'a [Values],
    heard: &'a HashMap<String, Heard>,
) -> Vec<ordering::Row<'a>> {
    entries
        .iter()
        .zip(values)
        .map(|(entry, values)| ordering::Row {
            entry,
            values,
            heard: match entry {
                Entry::Track(track) => heard.get(&track.key),

                Entry::Node { .. } | Entry::Section { .. } => None,
            },
        })
        .collect()
}

/// The tracks of `read` in the order the node shows in, sorted by the levels of `order` the
/// service didn't apply, up to the cap.
fn tracks_in_order(
    read: &SortedNode,
    order: &[ordering::Level],
    heard: &HashMap<String, Heard>,
) -> Vec<PluginTrack> {
    let rows = order_rows(&read.entries, &read.values, heard);
    let rest = order.get(read.sorted.len()..).unwrap_or_default();

    ordering::finished(&rows, &read.sorted, rest)
        .into_iter()
        .filter_map(|ix| match &read.entries[ix] {
            Entry::Track(track) => Some(track.clone()),

            Entry::Node { .. } | Entry::Section { .. } => None,
        })
        .take(SORT_CAP)
        .collect()
}

#[derive(Default)]
struct Listing {
    place: Place,
    entries: Vec<Entry>,
    cursor: Option<String>,
    error: Option<String>,
    unavailable: Option<Unavailable>,
    notice: Option<Notice>,
    views: Vec<View>,
    view: Option<String>,
    fields: Vec<Field>,
    values: Vec<Values>,
    go_to: HashMap<String, GoTo>,
    flags: HashMap<String, Vec<String>>,
    /// The order the place is sorted by. Empty lists it as its source does.
    order: Vec<ordering::Level>,
    sortable: Sortable,
    /// The levels of `order` the service sorted by, as the first page said.
    applied: Vec<SortLevel>,
    /// A later page drifted once already, so a second drift is sorted here instead.
    drifted: bool,
    /// The first page of a place asked for again, shown if the second ask fails.
    held: Option<(u64, Page)>,
    home: Home,
    pending: Option<Pending>,
    generation: u64,
}

impl Listing {
    fn begin(&mut self, place: Option<Place>) -> u64 {
        self.begin_page(place, false)
    }

    fn begin_page(&mut self, place: Option<Place>, home: bool) -> u64 {
        self.generation += 1;
        self.held = None;
        self.pending = Some(Pending {
            generation: self.generation,
            place,
            home,
            order: Vec::new(),
            again: false,
        });

        self.generation
    }

    fn begin_sorted(
        &mut self,
        place: Option<Place>,
        order: Vec<ordering::Level>,
        again: bool,
    ) -> u64 {
        let generation = self.begin(place);
        if let Some(pending) = self.pending.as_mut() {
            pending.order = order;
            pending.again = again;
        }

        generation
    }

    /// Whether the first page of a place took fewer levels of its order than the page says
    /// the place can, which happens when rox didn't know yet what the place takes.
    fn short(&self, generation: u64, page: &Page) -> bool {
        self.pending.as_ref().is_some_and(|pending| {
            pending.generation == generation
                && pending.place.is_some()
                && !pending.again
                && page.sorted.len()
                    < page
                        .sortable
                        .sendable(&ordering::wire(&pending.order))
                        .len()
        })
    }

    fn take_held(&mut self, generation: u64) -> Option<Page> {
        self.held
            .take_if(|(held, _)| *held == generation)
            .map(|(_, page)| page)
    }

    /// The levels of the order rox sorts by itself.
    fn rest(&self) -> &[ordering::Level] {
        self.order.get(self.applied.len()..).unwrap_or_default()
    }

    /// Whether rox sorts by the whole order, which takes every row up to the cap.
    fn sorts_all_here(&self) -> bool {
        self.applied.is_empty() && !self.order.is_empty()
    }

    fn reorder(&mut self, order: Vec<usize>) {
        let mut entries: Vec<Option<Entry>> = std::mem::take(&mut self.entries)
            .into_iter()
            .map(Some)
            .collect();
        let mut values: Vec<Option<Values>> = std::mem::take(&mut self.values)
            .into_iter()
            .map(Some)
            .collect();

        for ix in order {
            if let (Some(entry), Some(values_at)) = (entries[ix].take(), values[ix].take()) {
                self.entries.push(entry);
                self.values.push(values_at);
            }
        }
    }

    fn follow_home(&mut self) {
        let Some(at) = self
            .entries
            .iter()
            .position(|entry| matches!(entry, Entry::Node { home: true, .. }))
        else {
            return;
        };

        if let Entry::Node { id, .. } = self.entries.remove(at) {
            self.values.remove(at);
            self.home = Home::Next(id);
        }
    }

    fn next_page(&self) -> (Option<String>, Option<String>, bool) {
        match (&self.cursor, &self.home) {
            (None, Home::Next(id)) => (Some(id.clone()), None, true),
            (cursor, Home::Paging(id)) => (Some(id.clone()), cursor.clone(), false),
            (cursor, _) => (None, cursor.clone(), false),
        }
    }

    fn land(&mut self, generation: u64, result: Result<Page, String>) -> Landed {
        let Some(pending) = self.pending.take_if(|p| p.generation == generation) else {
            return Landed::Stale;
        };

        let page = match result {
            Ok(page) => page,

            Err(e) => {
                self.error = Some(e);
                return Landed::Failed;
            }
        };

        // Rows sorted otherwise than the ones above them can't be shown under them. Past
        // one drift the service's order isn't trusted and rox sorts the whole place.
        if pending.place.is_none() && !pending.home && page.sorted != self.applied {
            if !self.drifted {
                return Landed::Drifted;
            }
            self.applied.clear();
        }

        self.cursor = page.cursor;
        self.error = None;
        self.unavailable = None;

        match pending.place {
            Some(place) => {
                let moved = place != self.place;
                if moved {
                    self.drifted = false;
                }
                self.place = place;
                self.entries = page.entries;
                self.notice = page.notice;
                self.views = page.views;
                self.view = page.view;
                self.fields = page.fields;
                self.values = page.values;
                self.values.resize(self.entries.len(), Values::new());
                self.go_to = page.go_to;
                self.flags = page.flags;
                self.order = pending.order;
                self.sortable = page.sortable;
                self.applied = page.sorted;
                self.home = Home::None;
                Landed::Replaced { moved }
            }

            None => {
                if pending.home
                    && let Home::Next(id) = &self.home
                {
                    self.home = Home::Paging(id.clone());
                }

                self.entries.extend(page.entries);
                self.values.extend(page.values);
                self.values.resize(self.entries.len(), Values::new());
                self.go_to.extend(page.go_to);
                self.flags.extend(page.flags);
                Landed::Appended
            }
        }
    }

    fn wants_more(&self) -> bool {
        self.pending.is_none() && self.error.is_none() && self.unread()
    }

    fn unread(&self) -> bool {
        self.cursor.is_some() || matches!(self.home, Home::Next(_))
    }

    fn loading(&self) -> bool {
        self.pending.is_some()
    }

    fn navigating(&self) -> Option<u64> {
        self.pending
            .as_ref()
            .filter(|pending| pending.place.is_some())
            .map(|pending| pending.generation)
    }

    fn target(&self) -> &Place {
        self.pending
            .as_ref()
            .and_then(|pending| pending.place.as_ref())
            .unwrap_or(&self.place)
    }
}

pub struct SourceBrowserPanel {
    state: AppState,
    config: SourceBrowserConfig,
    label: SharedString,
    synced: Vec<SyncedCollection>,
    members: HashMap<String, usize>,
    members_read: LibraryRead,
    listing: Listing,
    // A library page asked for while the library opens, gone to again once it lands.
    owed_page: bool,
    ids: HashMap<String, i64>,
    syncing: HashSet<String>,
    flags_seen: u64,
    picking: HashSet<String>,
    playing: Option<TrackKey>,
    opening: Option<TrackKey>,
    audible: bool,
    bars: Rc<RefCell<PlayingBars>>,
    played_from: Option<PlayedFrom>,
    reveal_playing: bool,
    fresh: Option<(usize, Instant)>,
    up_next: Vec<(u64, TrackKey)>,
    up_next_open: bool,
    queue_rev: Option<u64>,
    queue_picked: Option<u64>,
    queue_menu: Option<(u64, TrackKey)>,
    failure: Option<(SharedString, String)>,
    selected: HashSet<usize>,
    anchor: Option<usize>,
    cursor: Option<usize>,
    menu_row: Option<usize>,
    search: gpui::Entity<SearchBox>,
    order_control: gpui::Entity<OrderControl>,
    scroll: VirtualListScrollHandle,
    shelves: HashMap<usize, gpui::ScrollHandle>,
    width: Pixels,
    flick: FlickState,
    flicking: Option<usize>,
    flick_tick: Instant,
    searched_from: Option<Place>,
    focus: FocusHandle,
    tab_panel: Option<WeakEntity<TabPanel>>,
    _library_changed: Subscription,
    _player_changed: Subscription,
    _selection_changed: Subscription,
    _jumps: Subscription,
    _thumbs_changed: Subscription,
    _search_events: Subscription,
}

impl SourceBrowserPanel {
    pub fn new(
        state: AppState,
        config: SourceBrowserConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let _library_changed = cx.subscribe(
            &state.library,
            |this: &mut Self, _, event: &LibraryEvent, cx| {
                if matches!(event, LibraryEvent::Updated) {
                    this.library_changed(cx);
                }
            },
        );

        let _player_changed = cx.observe(&state.player, |this: &mut Self, player, cx| {
            let player = player.read(cx);
            let playing = player.now_playing().map(|now| now.key);
            let opening = player.opening();
            let queue_rev = player.queue_rev();
            let audible = player.is_playing();

            if this.playing == playing
                && this.opening == opening
                && this.queue_rev == queue_rev
                && this.audible == audible
            {
                return;
            }

            if this.playing != playing || this.queue_rev != queue_rev {
                this.up_next = player.up_next(UP_NEXT);

                let picked = this.queue_picked;
                let now = player.playing_entry();
                if !picked.is_some_and(|picked| {
                    Some(picked) == now || this.up_next.iter().any(|(entry, _)| *entry == picked)
                }) {
                    this.queue_picked = None;
                }
            }

            this.playing = playing;
            this.opening = opening;
            this.queue_rev = queue_rev;
            this.audible = audible;
            cx.notify();
        });

        let _jumps = panel::follow_jumps(&state, Self::jump_to_playing, cx);
        let _selection_changed = cx.subscribe(
            &state.selection,
            |this: &mut Self, _, event: &SelectionEvent, cx| {
                if event.source == cx.entity().entity_id() || this.selected.is_empty() {
                    return;
                }

                this.clear_marks();
                cx.notify();
            },
        );

        let _thumbs_changed = cx.observe(&state.thumbs, |_: &mut Self, _, cx| cx.notify());

        let search = cx.new(|cx| {
            let mut search = SearchBox::new("source-browser-search", "", window, cx)
                .small()
                .icon();
            search.set_completions(Some(rox_panel_api::suggest::criteria_provider()), cx);
            search
        });
        let _search_events = cx.subscribe_in(&search, window, Self::on_search_event);

        let library = state.library.clone();
        let order_control =
            cx.new(|cx| OrderControl::new(Kind::Track, None, library, cx).without_preview());

        let (playing, opening, audible) = {
            let player = state.player.read(cx);
            (
                player.now_playing().map(|now| now.key),
                player.opening(),
                player.is_playing(),
            )
        };

        let mut panel = SourceBrowserPanel {
            state,
            config,
            label: SharedString::default(),
            synced: Vec::new(),
            members: HashMap::new(),
            members_read: LibraryRead::default(),
            owed_page: false,
            listing: Listing::default(),
            ids: HashMap::new(),
            syncing: HashSet::new(),
            flags_seen: 0,
            picking: HashSet::new(),
            playing,
            opening,
            audible,
            bars: PlayingBars::shared(),
            played_from: None,
            reveal_playing: false,
            fresh: None,
            up_next: Vec::new(),
            up_next_open: false,
            queue_rev: None,
            queue_picked: None,
            queue_menu: None,
            failure: None,
            selected: HashSet::new(),
            anchor: None,
            cursor: None,
            menu_row: None,
            search,
            order_control,
            scroll: VirtualListScrollHandle::new(),
            shelves: HashMap::new(),
            width: px(0.),
            flick: FlickState::default(),
            flicking: None,
            flick_tick: Instant::now(),
            searched_from: None,
            focus: cx.focus_handle().tab_stop(true),
            tab_panel: None,
            _library_changed,
            _player_changed,
            _selection_changed,
            _jumps,
            _thumbs_changed,
            _search_events,
        };

        if !panel.config.source.is_empty() {
            panel.read_record(cx);
            panel.go(Place::default(), cx);
        }

        panel
    }

    pub fn source(&self) -> &str {
        &self.config.source
    }

    fn choose(&mut self, source: String, cx: &mut Context<Self>) {
        self.config.source = source;
        self.listing = Listing::default();
        self.failure = None;
        self.clear_marks();

        self.read_record(cx);
        self.go(Place::default(), cx);
        panel::refresh_tab_panel(&self.tab_panel, cx);
    }

    fn read_record(&mut self, cx: &mut Context<Self>) {
        let record = plugins::record_for(self.source());

        self.label = labelled(self.source(), record.as_ref()).into();
        self.synced = record.map(|record| record.synced).unwrap_or_default();

        let source = self.source().to_string();
        let ids: Vec<String> = self.synced.iter().map(|c| c.id.clone()).collect();
        let library = self.state.library.clone();
        self.members_read.read(
            &library,
            "source browser",
            cx,
            |this| &mut this.members_read,
            move |conn| {
                let counts = ids.into_iter().map(|id| {
                    let rows = members::list(conn, &source, &id).map_or(0, |k| k.len());
                    (id, rows)
                });
                Ok(counts.collect())
            },
            |this, members, _| this.members = members,
        );
    }

    fn is_synced(&self, node: &str) -> bool {
        self.synced.iter().any(|c| c.id == node)
    }

    fn kept_look(&self, ix: usize) -> Option<SyncedCollection> {
        let Some(Entry::Node {
            id,
            title,
            subtitle,
            kind,
            art,
            ..
        }) = self.listing.entries.get(ix)
        else {
            return None;
        };

        Some(SyncedCollection {
            id: id.clone(),
            title: title.clone(),
            subtitle: subtitle.clone(),
            kind: kind.map(NodeKind::name).unwrap_or_default().to_string(),
            art: art.clone(),
            token: String::new(),
        })
    }

    fn restyle_kept(&mut self) {
        let seen: Vec<SyncedCollection> = (0..self.listing.entries.len())
            .filter_map(|ix| self.kept_look(ix))
            .filter(|look| {
                self.synced.iter().any(|kept| {
                    kept.id == look.id
                        && (&kept.title, &kept.subtitle, &kept.kind, &kept.art)
                            != (&look.title, &look.subtitle, &look.kind, &look.art)
                })
            })
            .collect();

        if seen.is_empty() {
            return;
        }

        for kept in self.synced.iter_mut() {
            if let Some(look) = seen.iter().find(|look| look.id == kept.id) {
                kept.title = look.title.clone();
                kept.subtitle = look.subtitle.clone();
                kept.kind = look.kind.clone();
                kept.art = look.art.clone();
            }
        }

        plugins::restyle_synced(self.source(), seen);
    }

    fn key_for(&self, key: &str) -> TrackKey {
        TrackKey {
            source: source_id(self.source()),
            path: key.into(),
            sub: 0,
        }
    }

    fn go(&mut self, mut place: Place, cx: &mut Context<Self>) {
        if place.library && place.node().is_some_and(|node| !self.is_synced(&node.id)) {
            place.library = false;
        }

        let order = self.recalled(&place);
        let generation = self
            .listing
            .begin_sorted(Some(place.clone()), order.clone(), false);
        self.owed_page = false;

        if place.library && place.trail.is_empty() && place.query.is_none() {
            self.read_library_page(generation, None, cx);
            return;
        }

        if let Some(node) = place.node()
            && self.is_synced(&node.id)
        {
            let node = node.id.clone();
            self.read_library_page(generation, Some(node), cx);
            return;
        }

        self.ask(&place, order, generation, cx);
        cx.notify();
    }

    /// Asks the service for the first page of `place` sorted by `order`.
    fn ask(
        &mut self,
        place: &Place,
        order: Vec<ordering::Level>,
        generation: u64,
        cx: &mut Context<Self>,
    ) {
        let view = place.view.clone();
        let order = ordering::wire(&order);
        let task = match &place.query {
            Some(query) => plugins::search(self.source(), query.clone(), view, None, order, cx),

            None => plugins::browse(
                self.source(),
                place.node().map(|node| node.id.clone()),
                view,
                None,
                order,
                cx,
            ),
        };

        self.await_page(generation, task, place.is_root(), cx);
    }

    /// Asks for the place again with its order, holding the first page it gave without it.
    fn ask_again(&mut self, first: Page, cx: &mut Context<Self>) {
        let Some(pending) = self.listing.pending.as_ref() else {
            return;
        };
        let Some(place) = pending.place.clone() else {
            return;
        };
        let order = pending.order.clone();

        let generation = self
            .listing
            .begin_sorted(Some(place.clone()), order.clone(), true);
        self.listing.held = Some((generation, first));
        self.ask(&place, order, generation, cx);
    }

    /// Whether the panel keeps an order for `place`. Home gathers several listings, and the
    /// library's own pages aren't the service's.
    fn holds_order(&self, place: &Place) -> bool {
        !place.library && !(place.is_root() && self.config.home)
    }

    fn recalled(&self, place: &Place) -> Vec<ordering::Level> {
        match self.holds_order(place) {
            true => ordering::recall(&self.config.orders, self.source(), place),

            false => Vec::new(),
        }
    }

    fn load_more(&mut self, cx: &mut Context<Self>) {
        if !self.listing.wants_more() {
            return;
        }

        let (home, cursor, home_first) = self.listing.next_page();
        let place = self.listing.place.clone();
        let generation = self.listing.begin_page(None, home_first);

        let view = match home {
            Some(_) => None,
            None => place.view.clone(),
        };
        let order = ordering::wire(&self.listing.order);
        let task = match (&place.query, home) {
            (Some(query), _) => {
                plugins::search(self.source(), query.clone(), view, cursor, order, cx)
            }

            // Home's sections take no order from rox.
            (None, Some(home)) => {
                plugins::browse(self.source(), Some(home), view, cursor, Vec::new(), cx)
            }

            (None, None) => plugins::browse(
                self.source(),
                place.node().map(|node| node.id.clone()),
                view,
                cursor,
                order,
                cx,
            ),
        };

        self.await_page(generation, task, false, cx);
        cx.notify();
    }

    fn await_page(
        &mut self,
        generation: u64,
        task: Task<Result<Page, String>>,
        root: bool,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| this.landed(generation, result, root, cx))
                .ok();
        })
        .detach();
    }

    fn landed(
        &mut self,
        generation: u64,
        result: Result<Page, String>,
        root: bool,
        cx: &mut Context<Self>,
    ) {
        if let Ok(page) = &result
            && self.listing.short(generation, page)
        {
            if let Ok(first) = result {
                self.ask_again(first, cx);
            }
            return;
        }

        let before = self.listing.entries.len();
        let failed = result.is_err();
        let held = self.listing.take_held(generation);
        let landed = match result {
            Err(e) if held.is_some() => {
                let landed = self.listing.land(generation, Ok(held.unwrap_or_default()));
                if landed != Landed::Stale {
                    self.listing.error = Some(e);
                }
                landed
            }

            Err(e) if root => {
                let fallback = self.synced_page();
                let landed = self.listing.land(generation, Ok(fallback));
                if landed != Landed::Stale {
                    self.listing.error = Some(e);
                }
                landed
            }

            result => self.listing.land(generation, result),
        };

        if landed == Landed::Stale {
            return;
        }

        if landed == Landed::Drifted {
            self.listing.drifted = true;
            let place = self.listing.place.clone();
            self.go(place, cx);
            return;
        }

        match landed {
            Landed::Replaced { moved: true } => self.fresh = Some((0, Instant::now())),
            Landed::Appended => self.fresh = Some((before, Instant::now())),
            _ => {}
        }

        if failed {
            self.listing.unavailable = plugins::unavailable(self.source());
        } else {
            self.restyle_kept();
        }

        if matches!(landed, Landed::Replaced { .. })
            && !failed
            && self.config.home
            && self.listing.place.is_root()
        {
            self.listing.follow_home();
        }

        if landed == (Landed::Replaced { moved: true }) {
            self.clear_marks();
            self.shelves.clear();
            self.flicking = None;
            self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }

        self.resolve_ids(cx);
        if matches!(landed, Landed::Replaced { .. } | Landed::Appended) {
            self.finish_order(cx);
            if self.listing.sorts_all_here() {
                self.read_rest_for_sort(cx);
            }
        }
        self.offer_order(cx);

        if std::mem::take(&mut self.reveal_playing) && !failed {
            self.jump_to_playing(cx);
        }

        if !failed && !self.listing.place.library {
            self.keep_listed_go_to(cx);
        }
        cx.notify();
    }

    /// Sorts the place by `order`, keeping it for the place where the panel holds one. A
    /// level the service can take that it isn't sorting by lists the place again with it,
    /// and so does as listed. Otherwise rox sorts what it has.
    fn sort_place(&mut self, order: Vec<ordering::Level>, cx: &mut Context<Self>) {
        let place = self.listing.place.clone();
        let holds = self.holds_order(&place);
        if holds {
            let source = self.config.source.clone();
            ordering::remember(&mut self.config.orders, &source, &place, order.clone());
        }

        let sent = self.listing.sortable.sendable(&ordering::wire(&order));
        if order.is_empty() || (holds && sent != self.listing.applied) {
            self.go(place, cx);
            return;
        }

        self.listing.order = order;
        self.finish_order(cx);
        self.clear_marks();
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        if self.listing.sorts_all_here() {
            self.read_rest_for_sort(cx);
        }
        self.offer_order(cx);
        cx.notify();
    }

    fn picked_order(&mut self, picked: Picked, cx: &mut Context<Self>) {
        let order = match picked {
            Picked::Order(order) => ordering::levels_of(&order),

            Picked::Field { id, descending } => vec![ordering::Level::field(id, descending)],

            _ => return,
        };

        self.sort_place(order, cx);
    }

    /// What the library holds of the listed tracks it has rows for, by track key.
    fn heard(&self, cx: &App) -> HashMap<String, Heard> {
        self.heard_by(&self.ids, cx)
    }

    fn heard_by(&self, ids: &HashMap<String, i64>, cx: &App) -> HashMap<String, Heard> {
        let rows: Vec<i64> = ids.values().copied().collect();
        let heard = self.state.library.read(cx).heard_for(&rows);

        ids.iter()
            .filter_map(|(key, id)| Some((key.clone(), *heard.get(id)?)))
            .collect()
    }

    fn sort_rows<'a>(&'a self, heard: &'a HashMap<String, Heard>) -> Vec<ordering::Row<'a>> {
        order_rows(&self.listing.entries, &self.listing.values, heard)
    }

    /// Sorts by the levels of the order the service didn't.
    fn finish_order(&mut self, cx: &App) {
        if self.listing.rest().is_empty() {
            return;
        }

        let heard = self.heard(cx);
        let order = {
            let rows = self.sort_rows(&heard);

            ordering::finished(&rows, &self.listing.applied, self.listing.rest())
        };

        self.listing.reorder(order);
    }

    /// Tells the order control what this place offers.
    fn offer_order(&mut self, cx: &mut Context<Self>) {
        let heard = self.heard(cx);
        let offer = {
            let rows = self.sort_rows(&heard);
            let local = ordering::answerable(&rows);

            ordering::offer(&self.listing.sortable, &local, &self.listing.fields)
        };

        self.order_control
            .update(cx, |control, _| control.offer(offer));
    }

    fn read_rest_for_sort(&mut self, cx: &mut Context<Self>) {
        if self.listing.entries.len() < SORT_CAP {
            self.load_more(cx);
        }
    }

    fn play_node(&mut self, node: String, how: NodePlay, cx: &mut Context<Self>) {
        self.failure = None;
        self.picking.insert(node.clone());
        cx.notify();

        let from = match self.listing.place.node() {
            Some(crumb) if crumb.id == node => Some(self.listing.place.clone()),
            _ => self
                .listing
                .entries
                .iter()
                .position(|entry| matches!(entry, Entry::Node { id, .. } if *id == node))
                .and_then(|ix| self.opened(ix)),
        }
        .unwrap_or_else(|| self.listing.place.clone());

        // The node plays in the order it would open in.
        let order = match from.node() {
            Some(crumb) if crumb.id == node => self.recalled(&from),

            _ => Vec::new(),
        };
        let read = match order.is_empty() {
            true => NodeRead::Listed(plugins::node_tracks(self.source(), &node, cx)),

            false => NodeRead::Sorted(
                plugins::node_sorted(
                    self.source(),
                    &node,
                    from.view.clone(),
                    ordering::wire(&order),
                    SORT_CAP,
                    cx,
                ),
                order,
            ),
        };

        cx.spawn(async move |this, cx| {
            let result = match read {
                NodeRead::Listed(task) => task.await,

                NodeRead::Sorted(task, order) => {
                    let read = task.await;
                    let finished = this.update(cx, |this, cx| {
                        read.map(|read| this.in_order(&read, &order, cx))
                    });
                    let Ok(result) = finished else {
                        return;
                    };
                    result
                }
            };

            this.update(cx, |this, cx| {
                this.picking.remove(&node);

                match result {
                    Ok(tracks) if !tracks.is_empty() => match how {
                        NodePlay::Play => this.play(tracks, None, from, cx),
                        NodePlay::Next => this.queue(tracks, true, cx),
                        NodePlay::Queue => this.queue(tracks, false, cx),
                    },

                    Ok(_) => {
                        this.failure = Some((
                            rox_i18n::t!("source-browser-pick-failed"),
                            rox_i18n::t!("source-browser-node-empty").to_string(),
                        ));
                    }

                    Err(e) => this.failure = Some((rox_i18n::t!("source-browser-pick-failed"), e)),
                }

                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The tracks of a node read for `order`, as the panel would show them.
    fn in_order(&self, read: &SortedNode, order: &[ordering::Level], cx: &App) -> Vec<PluginTrack> {
        let ids = self.ids_in(&read.entries, cx);
        let heard = self.heard_by(&ids, cx);

        tracks_in_order(read, order, &heard)
    }

    fn play_similar(
        &mut self,
        seed: RadioSeed,
        busy: String,
        title: String,
        origin: AnyWindowHandle,
        cx: &mut Context<Self>,
    ) {
        self.picking.insert(busy.clone());
        cx.notify();

        let task = plugins::play_similar(
            self.state.library.clone(),
            self.state.player.clone(),
            self.source(),
            seed,
            cx,
        );

        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.picking.remove(&busy);
                if let Err(e) = result {
                    Toast::new(Tone::Bad, e)
                        .title(rox_i18n::t!("source-browser-similar-failed", title = title))
                        .post(origin, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn synced_page(&self) -> Page {
        let entries = self
            .synced
            .iter()
            .map(|c| Entry::Node {
                id: c.id.clone(),
                title: c.title.clone(),
                subtitle: c.subtitle.clone(),
                collection: true,
                kind: NodeKind::named(&c.kind),
                art: c.art.clone(),
                home: false,
            })
            .collect();

        Page {
            entries,
            ..Page::default()
        }
    }

    /// The kept collection's page with `node`, or the saved tracks with none. While the library
    /// opens the listing stays loading, and `library_changed` goes to the place again.
    fn read_library_page(&mut self, generation: u64, node: Option<String>, cx: &mut Context<Self>) {
        let source = self.source().to_string();
        let home = node.is_none();
        let read = library_io::read(&self.state.library, cx, move |conn| {
            let keys = match &node {
                Some(node) => members::list(conn, &source, node)?,
                None => members::saved(conn, &source)?,
            };
            let paths: Vec<String> = keys
                .iter()
                .map(|key| key.path.to_string_lossy().into_owned())
                .collect();
            let go_to = members::go_to(conn, &source, &paths)?;
            Ok((keys, go_to))
        });
        let Some(read) = read else {
            self.owed_page = true;
            cx.notify();
            return;
        };

        cx.spawn(async move |this, cx| {
            let (keys, go_to) = read.await.unwrap_or_else(|e| {
                log::warn!("source browser: reading its library rows failed: {e}");
                Default::default()
            });
            this.update(cx, |this, cx| {
                let go_to = go_to
                    .into_iter()
                    .filter_map(|(key, stored)| Some((key, plugins::go_to_from(&stored)?)))
                    .collect();
                let page = match home {
                    true => this.library_home(&keys, go_to, cx),
                    false => Page {
                        entries: this.track_entries(&keys, cx),
                        go_to,
                        ..Page::default()
                    },
                };
                this.landed(generation, Ok(page), false, cx);
            })
            .ok();
        })
        .detach();
    }

    fn library_home(&self, saved: &[TrackKey], go_to: HashMap<String, GoTo>, cx: &App) -> Page {
        let mut entries = Vec::new();

        if !self.synced.is_empty() {
            entries.push(Entry::Section {
                title: rox_i18n::t!("source-browser-library-kept").to_string(),
                tiles: false,
            });
            entries.extend(self.synced_page().entries);
        }

        let tracks = self.track_entries(saved, cx);
        if !tracks.is_empty() {
            entries.push(Entry::Section {
                title: rox_i18n::t!("source-browser-library-added").to_string(),
                tiles: false,
            });
            entries.extend(tracks);
        }

        let notice = entries.is_empty().then(|| Notice {
            text: rox_i18n::t!(
                "source-browser-library-empty",
                source = self.label.to_string()
            )
            .to_string(),
            setup: false,
            link: None,
        });

        Page {
            entries,
            notice,
            go_to,
            ..Page::default()
        }
    }

    fn track_entries(&self, keys: &[TrackKey], cx: &App) -> Vec<Entry> {
        let library = self.state.library.read(cx);

        keys.iter()
            .filter_map(|key| {
                let (_, meta) = library.resolve_key(key)?;
                Some(Entry::Track(PluginTrack {
                    key: key.path.to_string_lossy().into_owned(),
                    title: meta.title,
                    artist: meta.artist,
                    album_artist: meta.album_artist,
                    album: meta.album,
                    genre: meta.genre,
                    year: meta.year,
                    track_no: meta.track_no,
                    duration_ms: meta.duration_ms,
                    codec: meta.codec,
                    bitrate_kbps: meta.bitrate_kbps,
                    ..PluginTrack::default()
                }))
            })
            .collect()
    }

    fn resolve_ids(&mut self, cx: &App) {
        self.ids = self.ids_in(&self.listing.entries, cx);
    }

    /// The library rows of the tracks in `entries`, by track key.
    fn ids_in(&self, entries: &[Entry], cx: &App) -> HashMap<String, i64> {
        let library = self.state.library.read(cx);
        let source = source_id(self.source());

        entries
            .iter()
            .filter_map(|entry| match entry {
                Entry::Track(track) => {
                    let key = TrackKey {
                        source: source.clone(),
                        path: track.key.clone().into(),
                        sub: 0,
                    };
                    library.id_for_key(&key).map(|id| (track.key.clone(), id))
                }

                Entry::Node { .. } | Entry::Section { .. } => None,
            })
            .collect()
    }

    fn library_changed(&mut self, cx: &mut Context<Self>) {
        if self.source().is_empty() {
            return;
        }

        self.read_record(cx);
        self.resolve_ids(cx);
        if self.retry_if_back(cx) {
            cx.notify();
            return;
        }

        let place = self.listing.place.clone();
        let shows_synced = place.node().is_some_and(|node| self.is_synced(&node.id));
        if goes_again(
            shows_synced || place.library,
            self.listing.loading(),
            self.owed_page,
        ) {
            self.go(place, cx);
        }

        cx.notify();
    }

    fn retry_if_back(&mut self, cx: &mut Context<Self>) -> bool {
        let back = self.listing.unavailable.is_some()
            && !self.listing.loading()
            && plugins::answers(self.source());
        if !back {
            return false;
        }

        let place = self.listing.place.clone();
        self.go(place, cx);

        true
    }

    fn set_synced(&mut self, kept: SyncedCollection, on: bool, cx: &mut Context<Self>) {
        let (node, title) = (kept.id.clone(), kept.title.clone());
        let task = plugins::set_synced(self.state.library.clone(), self.source(), kept, on, cx);

        self.read_record(cx);
        self.syncing.insert(node.clone());
        self.failure = None;
        cx.notify();

        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.syncing.remove(&node);

                if let Err(e) = result {
                    this.failure =
                        Some((rox_i18n::t!("source-browser-sync-failed", title = title), e));
                }

                this.read_record(cx);

                let place = this.listing.place.clone();
                if place.node().is_some_and(|crumb| crumb.id == node) {
                    this.go(place, cx);
                }

                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn with_picked(
        &mut self,
        tracks: Vec<PluginTrack>,
        busy: Option<String>,
        then: impl FnOnce(Vec<TrackKey>, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) {
        let keys: Vec<TrackKey> = tracks.iter().map(|t| self.key_for(&t.key)).collect();
        let unpicked: Vec<PluginTrack> = tracks
            .into_iter()
            .filter(|t| !self.ids.contains_key(&t.key))
            .collect();

        if unpicked.is_empty() {
            then(keys, cx);
            return;
        }

        let marked: Vec<String> = match busy {
            Some(key) => vec![key],
            None => unpicked.iter().map(|t| t.key.clone()).collect(),
        };
        self.picking.extend(marked.iter().cloned());
        self.failure = None;
        cx.notify();

        let task = plugins::pick(self.state.library.clone(), self.source(), unpicked, cx);
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                for key in &marked {
                    this.picking.remove(key);
                }

                match result {
                    Ok(_) => {
                        this.resolve_ids(cx);
                        then(keys, cx);
                    }

                    Err(e) => {
                        this.failure = Some((rox_i18n::t!("source-browser-pick-failed"), e));
                    }
                }

                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Plays all of `tracks`, or from the one at `start`.
    fn play(
        &mut self,
        tracks: Vec<PluginTrack>,
        start: Option<usize>,
        from: Place,
        cx: &mut Context<Self>,
    ) {
        let name = from.node().map(|crumb| crumb.title.clone());
        self.played_from = Some(PlayedFrom {
            place: from,
            keys: tracks.iter().map(|track| track.key.clone()).collect(),
        });

        let player = self.state.player.clone();
        let source = self.source().to_string();
        let heard = heard_from(&source, &self.played_from.as_ref().expect("just set").place);
        let busy = tracks
            .get(start.unwrap_or(0))
            .map(|track| track.key.clone());
        self.with_picked(
            tracks,
            busy,
            move |keys, cx| {
                let follow = plugins::follow_on(&source, cx);
                player.update(cx, |player, cx| {
                    match start {
                        Some(start) => player.play_at(keys, start, cx),
                        None => player.play_whole(keys, cx),
                    }
                    // After the play: starting a session clears the scope and the context.
                    if let Some(scope) = follow {
                        player.set_scope(scope);
                    }
                    player.set_context(heard);
                    if let Some(name) = name {
                        player.set_played_from(name);
                    }
                })
            },
            cx,
        );
    }

    fn play_place(&mut self, how: NodePlay, cx: &mut Context<Self>) {
        let Some(node) = self.listing.place.node().map(|node| node.id.clone()) else {
            return;
        };

        if self.listing.unread() {
            self.play_node(node, how, cx);
            return;
        }

        let rows: Vec<usize> = (0..self.listing.entries.len()).collect();
        let tracks = self.tracks_at(&rows);
        match how {
            NodePlay::Play => self.play(tracks, None, self.listing.place.clone(), cx),
            NodePlay::Next => self.queue(tracks, true, cx),
            NodePlay::Queue => self.queue(tracks, false, cx),
        }
    }

    fn place_actions(&self, cx: &mut Context<Self>) -> Option<Div> {
        let node = self.listing.place.node()?;
        if !self
            .listing
            .entries
            .iter()
            .any(|entry| matches!(entry, Entry::Track(_)))
        {
            return None;
        }

        let busy = self.picking.contains(&node.id);
        let panel = cx.entity().downgrade();
        let button = |label: SharedString, icon: &'static str, how: NodePlay| {
            let panel = panel.clone();
            crate::settings::ui::small_button(label, icon, busy, move |_, _, cx| {
                panel.update(cx, |this, cx| this.play_place(how, cx)).ok();
            })
        };

        let keep = node.collection.then(|| self.keep_action(node, cx));

        Some(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(tokens::SPACE_XS)
                .child(button(
                    rox_i18n::t!("source-browser-play"),
                    icons::PLAY,
                    NodePlay::Play,
                ))
                .child(button(
                    rox_i18n::t!("panel-play-next"),
                    icons::SKIP_FORWARD,
                    NodePlay::Next,
                ))
                .child(button(
                    rox_i18n::t!("panel-add-to-queue"),
                    icons::LIST_MUSIC,
                    NodePlay::Queue,
                ))
                .children(keep),
        )
    }

    fn playing_row(&self) -> Option<usize> {
        let playing = self.playing.as_ref()?;
        if playing.source.as_ref() != self.source() {
            return None;
        }

        self.listing.entries.iter().position(|entry| {
            matches!(entry, Entry::Track(track) if playing.path.as_os_str() == track.key.as_str())
        })
    }

    fn jump_to_playing(&mut self, cx: &mut Context<Self>) {
        let Some(row) = self.playing_row() else {
            return;
        };

        self.select(row, Modifiers::default(), cx);
        if let Some(item) = visual_of(&layout(&self.listing.entries, self.columns()), row) {
            self.scroll.scroll_to_item(item, ScrollStrategy::Center);
        }
        cx.notify();
    }

    fn back_to_playing(&mut self, cx: &mut Context<Self>) {
        let Some(from) = self.played_from.as_ref() else {
            return;
        };

        self.reveal_playing = true;
        self.go(from.place.clone(), cx);
    }

    fn keep_action(&self, node: &Crumb, cx: &mut Context<Self>) -> SmallButton {
        let synced = self.is_synced(&node.id);
        let busy = self.syncing.contains(&node.id);

        let (label, icon) = match synced {
            true => (
                rox_i18n::t!("source-browser-remove-from-library"),
                icons::MINUS,
            ),
            false => (rox_i18n::t!("source-browser-add-to-library"), icons::PLUS),
        };

        let kept = SyncedCollection {
            id: node.id.clone(),
            title: node.title.clone(),
            kind: node
                .kind
                .map(NodeKind::name)
                .unwrap_or_default()
                .to_string(),
            ..SyncedCollection::default()
        };

        let panel = cx.entity().downgrade();
        crate::settings::ui::small_button(label, icon, busy, move |_, _, cx| {
            let kept = kept.clone();
            panel
                .update(cx, |this, cx| {
                    if !this.syncing.contains(&kept.id) {
                        this.set_synced(kept, !synced, cx);
                    }
                })
                .ok();
        })
    }

    fn play_from(&mut self, ix: usize, cx: &mut Context<Self>) {
        let rows: Vec<usize> = (0..self.listing.entries.len())
            .filter(|&row| self.track_at(row).is_some())
            .collect();
        let Some(at) = rows.iter().position(|&row| row == ix) else {
            return;
        };

        let (window, start) = play_window(rows.len(), at, QUEUE_CAP);
        let tracks = self.tracks_at(&rows[window]);
        self.play(tracks, Some(start), self.listing.place.clone(), cx);
    }

    fn queue(&mut self, tracks: Vec<PluginTrack>, next: bool, cx: &mut Context<Self>) {
        let player = self.state.player.clone();
        self.with_picked(
            tracks,
            None,
            move |keys, cx| {
                player.update(cx, |player, cx| match next {
                    true => player.play_next(keys, cx),
                    false => player.enqueue(keys, cx),
                })
            },
            cx,
        );
    }

    fn track_at(&self, ix: usize) -> Option<&PluginTrack> {
        match self.listing.entries.get(ix)? {
            Entry::Track(track) => Some(track),
            Entry::Node { .. } | Entry::Section { .. } => None,
        }
    }

    fn tracks_at(&self, rows: &[usize]) -> Vec<PluginTrack> {
        rows.iter()
            .filter_map(|&ix| self.track_at(ix).cloned())
            .collect()
    }

    fn selected_rows(&self) -> Vec<usize> {
        let mut rows: Vec<usize> = self.selected.iter().copied().collect();
        rows.sort_unstable();
        rows
    }

    fn activate(&mut self, ix: usize, cx: &mut Context<Self>) {
        match self.listing.entries.get(ix) {
            Some(Entry::Node { .. }) => {
                if let Some(place) = self.opened(ix) {
                    self.go(place, cx);
                }
            }

            Some(Entry::Track(_)) => self.play_from(ix, cx),

            Some(Entry::Section { .. }) | None => {}
        }
    }

    fn opened(&self, ix: usize) -> Option<Place> {
        let Some(Entry::Node {
            id,
            title,
            collection,
            kind,
            ..
        }) = self.listing.entries.get(ix)
        else {
            return None;
        };

        Some(self.listing.place.clone().opening(Crumb {
            id: id.clone(),
            title: title.clone(),
            query: None,
            collection: *collection,
            kind: *kind,
        }))
    }

    fn gone_to(&self, target: &Target) -> Place {
        self.listing.place.clone().going_to(target)
    }

    pub fn open_target(&mut self, target: &Target, cx: &mut Context<Self>) {
        let place = self.gone_to(target);
        self.go(place, cx);
    }

    fn go_up(&mut self, depth: usize, cx: &mut Context<Self>) {
        let mut trail = self.listing.place.trail.clone();
        trail.truncate(depth);

        let query = match trail.last().is_some_and(|crumb| crumb.query.is_some()) {
            true => trail.pop().and_then(|crumb| crumb.query),
            false => None,
        };

        let library = self.listing.place.library;
        self.go(
            Place {
                trail,
                query,
                view: None,
                library,
            },
            cx,
        );
    }

    fn on_search_event(
        &mut self,
        search: &gpui::Entity<SearchBox>,
        event: &SearchEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            SearchEvent::Submitted => {
                let query = search.read(cx).query().trim().to_string();
                if query.is_empty() || self.source().is_empty() {
                    return;
                }

                let from = self.listing.target().clone();
                if from.query.is_none() {
                    self.searched_from = Some(from);
                }

                self.go(
                    Place {
                        query: Some(query),
                        ..Place::default()
                    },
                    cx,
                );
            }

            SearchEvent::Changed => {
                let cleared = search.read(cx).query().trim().is_empty();
                if cleared && self.listing.target().query.is_some() {
                    let back = self.searched_from.take().unwrap_or_default();
                    self.go(back, cx);
                }
            }

            SearchEvent::Dismissed => window.focus(&self.focus),

            SearchEvent::FocusChanged => cx.notify(),
        }
    }

    fn clear_marks(&mut self) {
        self.selected.clear();
        self.anchor = None;
        self.cursor = None;
    }

    fn select(&mut self, ix: usize, modifiers: Modifiers, cx: &mut Context<Self>) {
        if ix >= self.listing.entries.len() {
            return;
        }

        self.queue_picked = None;

        if modifiers.shift {
            let anchor = self.anchor.unwrap_or(ix);
            let range = anchor.min(ix)..=anchor.max(ix);

            if modifiers.secondary() {
                self.selected.extend(range);
            } else {
                self.selected = range.collect();
            }
            if self.anchor.is_none() {
                self.anchor = Some(ix);
            }
        } else if modifiers.secondary() {
            if !self.selected.insert(ix) {
                self.selected.remove(&ix);
            }
            self.anchor = Some(ix);
        } else {
            self.selected = HashSet::from([ix]);
            self.anchor = Some(ix);
        }

        self.cursor = Some(ix);
        self.publish_selection(cx);
        cx.notify();
    }

    fn publish_selection(&self, cx: &mut Context<Self>) {
        let ids: Vec<i64> = self
            .selected_rows()
            .into_iter()
            .filter_map(|ix| self.track_at(ix))
            .filter_map(|track| self.ids.get(&track.key).copied())
            .collect();
        let source = cx.entity_id();

        self.state
            .selection
            .update(cx, |selection, cx| selection.set(ids, source, cx));
    }

    fn step(&mut self, delta: isize, extend: bool, cx: &mut Context<Self>) {
        let len = self.listing.entries.len();
        if len == 0 {
            return;
        }

        let target = match self.cursor {
            Some(ix) => ix.saturating_add_signed(delta).min(len - 1),
            None => 0,
        };

        self.select(
            target,
            Modifiers {
                shift: extend,
                ..Modifiers::default()
            },
            cx,
        );
        if let Some(item) = visual_of(&layout(&self.listing.entries, self.columns()), target) {
            self.scroll.scroll_to_item(item, ScrollStrategy::Center);
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &Window, cx: &mut Context<Self>) {
        if self.search.read(cx).is_focused(window, cx) {
            return;
        }

        let modifiers = &event.keystroke.modifiers;
        let key = event.keystroke.key.as_str();

        if modifiers.secondary() && key == "a" {
            self.selected = (0..self.listing.entries.len()).collect();
            self.anchor = Some(0);
            self.cursor = Some(0);
            self.publish_selection(cx);
            cx.notify();
            return;
        }

        match key {
            "up" => self.step(-1, modifiers.shift, cx),

            "down" => self.step(1, modifiers.shift, cx),

            "enter" => {
                let rows = self.selected_rows();
                match rows.as_slice() {
                    [ix] => self.activate(*ix, cx),

                    rows => {
                        let tracks = self.tracks_at(rows);
                        if !tracks.is_empty() {
                            self.play(tracks, None, self.listing.place.clone(), cx);
                        }
                    }
                }
            }

            "escape" if !self.selected.is_empty() => {
                self.clear_marks();
                self.publish_selection(cx);
                cx.notify();
            }

            _ => {}
        }
    }
}

impl PanelSettings for SourceBrowserPanel {
    fn state(&self) -> AppState {
        self.state.clone()
    }

    fn chrome(&self) -> &PanelChrome {
        &self.config.chrome
    }

    fn chrome_mut(&mut self) -> &mut PanelChrome {
        &mut self.config.chrome
    }

    fn set_custom_title(&mut self, title: Option<String>, cx: &mut Context<Self>) {
        self.config.chrome.title = title;
        panel::refresh_tab_panel(&self.tab_panel, cx);
        cx.notify();
    }

    fn default_title(&self) -> Option<SharedString> {
        (!self.label.is_empty()).then(|| self.label.clone())
    }

    fn pages(&self) -> &'static [(&'static str, &'static str)] {
        &[("Content", icons::LAYOUT_DASHBOARD)]
    }

    fn page_body(
        &mut self,
        _page: &'static str,
        q: &Query,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageBody {
        PageBody::new().section(Section::bare(q, |rows| {
            rows.keyed(
                "source-browser-show-home",
                &["home", "roots"],
                panel::toggle(
                    self.config.home,
                    |this: &mut Self, on, cx| {
                        this.config.home = on;

                        if this.listing.place.is_root() {
                            this.go(Place::default(), cx);
                        }
                        cx.notify();
                    },
                    cx,
                ),
            )
            .keyed(
                "source-browser-show-notice",
                &["notice", "banner", "message"],
                panel::toggle(
                    self.config.notice,
                    |this: &mut Self, on, cx| {
                        this.config.notice = on;
                        cx.notify();
                    },
                    cx,
                ),
            )
        }))
    }
}

impl EventEmitter<PanelEvent> for SourceBrowserPanel {}

impl Focusable for SourceBrowserPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for SourceBrowserPanel {
    fn panel_name(&self) -> &'static str {
        "source browser"
    }

    rox_panel_api::opens_settings!();

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let default = match self.label.is_empty() {
            true => rox_i18n::t!("source-browser-title"),
            false => self.label.clone(),
        };

        panel::title_text(self.config.chrome.title.as_deref(), default)
    }

    rox_panel_api::chrome_panel!();

    fn inner_padding(&self, _cx: &App) -> bool {
        false
    }

    fn min_size(&self, _cx: &App) -> gpui::Size<gpui::Pixels> {
        crate::panel::chrome_min_size(
            &self.config.chrome,
            gpui::size(
                rox_dock::resizable::PANEL_MIN_SIZE,
                rox_dock::resizable::PANEL_MIN_SIZE,
            ),
        )
    }

    fn on_added_to(
        &mut self,
        tab_panel: WeakEntity<TabPanel>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tab_panel = Some(tab_panel.clone());
        self.state
            .tab_hosts
            .update(cx, |hosts, _| hosts.report(tab_panel));
    }

    fn on_removed(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        self.tab_panel = None;
    }

    fn toolbar_buttons(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Vec<Button>> {
        Some(vec![panel::jump_button(
            rox_i18n::t!("source-browser-jump-to-playing"),
            Self::jump_to_playing,
            cx,
        )])
    }

    fn dropdown_menu(
        &mut self,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        let menu = match self.playing_row() {
            Some(_) => {
                let panel = cx.entity().downgrade();
                menu.item(
                    PopupMenuItem::new(rox_i18n::t!("source-browser-jump-to-playing"))
                        .icon(Icon::default().path(icons::LOCATE))
                        .on_click(move |_, _, cx| {
                            panel.update(cx, |this, cx| this.jump_to_playing(cx)).ok();
                        }),
                )
                .separator()
            }

            None => menu,
        };

        let menu = match plugin_actions::offers(self.source(), "source") {
            true => {
                let menu = menu.separator();
                plugin_actions::offer(menu, self.source(), "source", Vec::new(), &HashMap::new())
                    .separator()
            }
            false => menu,
        };

        let menu = panel_settings::rename_item(
            menu,
            &cx.entity(),
            self,
            self.tab_panel.clone(),
            window,
            cx,
        );
        let menu = panel_settings::settings_item(menu, &cx.entity(), cx);
        let menu = panel::duplicate_item(
            menu,
            &cx.entity(),
            self.tab_panel.clone(),
            |this, window, cx| {
                let (state, config) = {
                    let panel = this.read(cx);
                    (panel.state.clone(), panel.config.clone())
                };
                SourceBrowserPanel::new(state, config, window, cx)
            },
        );
        panel::popout_item(
            menu,
            &cx.entity(),
            self.tab_panel.clone(),
            self.state.clone(),
            window,
        )
    }
}

impl gpui::Render for SourceBrowserPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.coast(window);

        if self.fading() {
            window.request_animation_frame();
        }

        let chrome = self.config.chrome.clone();
        panel::themed(&chrome, || self.body(window, cx))
    }
}

const PLUGINS_PAGE: &str = "settings-page-plugins";

fn value_of<'a>(row: &'a Values, id: &str) -> Option<&'a FieldValue> {
    row.iter()
        .find(|(field, _)| field == id)
        .map(|(_, value)| value)
}

fn fmt_field(kind: FieldKind, value: &FieldValue) -> String {
    match (kind, value) {
        (FieldKind::Percent, FieldValue::Number(n)) => rox_i18n::format::format_percent(n.round()),
        (FieldKind::Count, FieldValue::Number(n)) => fmt_count(*n),
        (_, FieldValue::Number(n)) => format!("{n}"),
        (_, FieldValue::Text(text)) => text.clone(),
    }
}

fn fmt_count(n: f64) -> String {
    let short = |v: f64, suffix: &str| {
        let text = match v >= 100.0 {
            true => format!("{v:.0}"),
            false => format!("{v:.1}"),
        };
        format!("{}{suffix}", text.trim_end_matches(".0"))
    };

    match n.abs() {
        v if v < 1e3 => format!("{}", n.round() as i64),
        v if v < 1e6 => short(n / 1e3, "k"),
        v if v < 1e9 => short(n / 1e6, "M"),
        _ => short(n / 1e9, "B"),
    }
}

fn open_plugins_button() -> SmallButton {
    crate::settings::ui::small_button(
        rox_i18n::t!("source-browser-open-plugins"),
        icons::PLUG,
        false,
        |_, window, cx| panel_settings::open_app_page(PLUGINS_PAGE, window, cx),
    )
}

/// The name `source` goes by: its running plugin's, else the one it last ran under, else its id.
pub fn source_label(source: &str) -> String {
    labelled(source, plugins::record_for(source).as_ref())
}

fn labelled(source: &str, record: Option<&rox_core::settings::PluginRecord>) -> String {
    let live = plugins::live_sources()
        .into_iter()
        .find(|(live, _)| live == source)
        .map(|(_, label)| label);

    live.or_else(|| record.map(|record| record.label.clone()))
        .filter(|label| !label.is_empty())
        .unwrap_or_else(|| source.to_string())
}

/// Why `source`, by its label, can't answer, with a way to the Plugins page.
pub fn unavailable_banner(reason: Unavailable, source: &str) -> Div {
    let source = source.to_string();
    let headline = match reason {
        Unavailable::PluginsOff => rox_i18n::t!("source-browser-plugins-off"),
        Unavailable::SwitchedOff => rox_i18n::t!("source-browser-switched-off", source = source),
        Unavailable::Changed => rox_i18n::t!("source-browser-changed", source = source),
        Unavailable::Missing => rox_i18n::t!("source-browser-missing", source = source),
        Unavailable::Failed => rox_i18n::t!("source-browser-cant-load", source = source),
        Unavailable::Stopped => rox_i18n::t!("source-browser-stopped", source = source),
    };

    panel::banner(Tone::Warn, headline, Vec::new()).child(open_plugins_button())
}

fn open_link_button(link: NoticeLink) -> SmallButton {
    let label: SharedString = match link.label.trim().is_empty() {
        true => rox_i18n::t!("source-browser-open-link"),
        false => link.label.into(),
    };

    crate::settings::ui::small_button(label, icons::EXTERNAL_LINK, false, move |_, _, cx| {
        rox_core::desktop::open_url(cx, "external sources: open link", &link.url)
    })
}

fn notice_banner(notice: &Notice, hide: Option<SmallButton>) -> Div {
    let tone = match notice.setup {
        true => Tone::Warn,
        false => Tone::Info,
    };
    let banner = panel::banner(tone, notice.text.clone(), Vec::new());

    let mut buttons: Vec<SmallButton> = Vec::new();
    if notice.setup {
        buttons.push(open_plugins_button());
    }
    buttons.extend(notice.link.clone().map(open_link_button));
    buttons.extend(hide);

    if buttons.len() < 2 {
        return banner.children(buttons);
    }

    banner.child(
        div()
            .flex()
            .flex_row()
            .gap(tokens::SPACE_XS)
            .children(buttons.into_iter().map(|button| button.flex_1())),
    )
}

/// A library page goes again on every landing, unless a page is already on its way. One owed
/// from while the library opened has nothing on its way, only the wait.
fn goes_again(library_page: bool, loading: bool, owed: bool) -> bool {
    library_page && (!loading || owed)
}

#[cfg(test)]
mod tests;
