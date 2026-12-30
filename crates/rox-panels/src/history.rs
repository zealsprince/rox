use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{
    AnyElement, App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, KeyDownEvent,
    Modifiers, MouseButton, MouseDownEvent, ScrollStrategy, SharedString, Stateful, Subscription,
    UniformListScrollHandle, WeakEntity, Window, div, prelude::*, px, svg, uniform_list,
};
use gpui_component::button::Button;
use gpui_component::menu::{ContextMenuExt, PopupMenu, PopupMenuItem};
use gpui_component::scroll::Scrollbar;
use gpui_component::tooltip::Tooltip;
use gpui_component::{Icon, Sizable as _};
use rox_core::QUEUE_CAP;
use rox_core::fmt::fmt_ago;
use rox_dock::{Panel, PanelEvent, TabPanel};
use rox_library::cue::TrackKey;
use rox_library::listen_time::Context as ListenContext;
use rox_library::listens::{Cursor, TrackPlays};
use rox_library::order::{Kind, Order};
use rox_library::projection::{FilterSet, SortKey, parse_query};
use rox_panel_api::actions::{FocusSearch, JumpToPlaying, PickOrder};
use rox_panel_api::order::{OrderControl, Ordered};
use rox_panel_api::spin::Spinner;
use rox_panel_kit::config::is_true;
use serde::{Deserialize, Serialize};

use crate::assets::icons;
use crate::catalog::LibraryEvent;
use crate::design::{palette, tokens};
use crate::grid_core;
use crate::group_head::Headers;
use crate::panel::{self, AppState, PageBody, PanelChrome, PanelSettings, Query, Section};
use crate::panel_settings;
use crate::query::search::{SearchBox, SearchEvent};
use crate::query::shared_query::{
    QueryFields, QueryFieldsMut, QueryFilter, QuerySource, SharedQueryEvent,
};
use crate::selection::SelectionEvent;
use crate::thumbs::Thumb;
use crate::track_ui::track_cells;
use crate::track_ui::track_columns::{
    self, Column, ColumnGroup, ColumnHost, GroupTrack, HeadingHost, SourceMark,
};
use crate::unknown_play::{self, Lookup, Picker};
use rox_services::catalog::LocalCopy;
use rox_services::history::HistoryEvent;

mod rows;

use rows::{Ask, Listed, Listing, Page, Reads};

const ROW_H: f32 = 30.;

const ROWS_CAP: usize = 500;

const PAGE_AHEAD: usize = 50;

/// The keys every never-played track has the same value under.
const UNHEARD: &[SortKey] = &[SortKey::LastPlayed, SortKey::Plays];

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HistoryView {
    #[default]
    Recent,
    Most,
    Never,
}

impl HistoryView {
    fn label(self) -> SharedString {
        match self {
            HistoryView::Recent => rox_i18n::t!("history-view-recent"),
            HistoryView::Most => rox_i18n::t!("history-view-most"),
            HistoryView::Never => rox_i18n::t!("history-view-never"),
        }
    }
}

/// The order one of the fixed sorts gave, by the name a config holds it under.
fn named_order(name: &str, descending: bool) -> Order {
    let key = match name {
        "title" => SortKey::Title,

        "artist" => SortKey::Artist,

        "album" => SortKey::Album,

        "year" => SortKey::Year,

        "duration" => SortKey::Duration,

        "rating" => SortKey::Rating,

        "added" => SortKey::Added,

        _ => SortKey::AlbumArtist,
    };

    Order::by(key, descending).settled(Kind::Track)
}

fn views() -> Vec<(SharedString, HistoryView)> {
    vec![
        (
            rox_i18n::t!("history-view-recent-short"),
            HistoryView::Recent,
        ),
        (rox_i18n::t!("history-view-most"), HistoryView::Most),
        (rox_i18n::t!("history-view-never"), HistoryView::Never),
    ]
}

fn columns() -> Vec<Column> {
    vec![
        Column {
            key: "cover",
            label: rox_i18n::t!("columns-cover"),
            default_on: false,
            group: ColumnGroup::Basics,
        },
        Column {
            key: "number",
            label: rox_i18n::t!("columns-number"),
            default_on: false,
            group: ColumnGroup::Basics,
        },
        Column {
            key: "name",
            label: rox_i18n::t!("columns-name"),
            default_on: true,
            group: ColumnGroup::Basics,
        },
        Column {
            key: "artist",
            label: rox_i18n::t!("head-piece-artist"),
            default_on: true,
            group: ColumnGroup::Basics,
        },
        Column {
            key: "album",
            label: rox_i18n::t!("head-piece-album"),
            default_on: false,
            group: ColumnGroup::Basics,
        },
        Column {
            key: "year",
            label: rox_i18n::t!("head-piece-year"),
            default_on: false,
            group: ColumnGroup::Basics,
        },
        Column {
            key: "genre",
            label: rox_i18n::t!("head-piece-genre"),
            default_on: false,
            group: ColumnGroup::Basics,
        },
        Column {
            key: "duration",
            label: rox_i18n::t!("info-item-duration"),
            default_on: false,
            group: ColumnGroup::Basics,
        },
        Column {
            key: "source",
            label: rox_i18n::t!("columns-source"),
            default_on: false,
            group: ColumnGroup::File,
        },
        Column {
            key: "plays",
            label: rox_i18n::t!("status-item-plays"),
            default_on: true,
            group: ColumnGroup::Stats,
        },
        Column {
            key: "lastplayed",
            label: rox_i18n::t!("history-column-last-played"),
            default_on: true,
            group: ColumnGroup::Stats,
        },
        Column {
            key: "rating",
            label: rox_i18n::t!("info-item-rating"),
            default_on: true,
            group: ColumnGroup::Basics,
        },
        Column {
            key: "favourite",
            label: rox_i18n::t!("info-item-favourite"),
            default_on: true,
            group: ColumnGroup::Basics,
        },
    ]
}

enum Row {
    Album(u32),
    AlbumMeta(u32),
    Track(u32),
}

/// The row a track menu opened on, taken whole: the menu's index into `tracks` would point at
/// another listen once a reload or a new page lands under the open menu.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Listened {
    track_id: i64,
    last_played: i64,
}

impl Listened {
    fn of(row: &TrackPlays) -> Listened {
        Listened {
            track_id: row.track_id,
            last_played: row.last_played,
        }
    }

    /// A recent listen is the track at its time. The other views hold one row per track.
    fn find(&self, view: HistoryView, tracks: &[TrackPlays]) -> Option<usize> {
        tracks.iter().position(|row| {
            row.track_id == self.track_id
                && (view != HistoryView::Recent || row.last_played == self.last_played)
        })
    }
}

fn is_unknown(t: &TrackPlays) -> bool {
    unknown_play::is_unknown(&t.source)
}

fn queue_window(len: usize, pos: usize) -> std::ops::Range<usize> {
    let lo = pos
        .saturating_sub(QUEUE_CAP / 2)
        .min(len.saturating_sub(QUEUE_CAP));
    let hi = (lo + QUEUE_CAP).min(len);
    lo..hi
}

/// A song heard twice keeps its first place: continuation resumes after the last id
/// it has seen, so a later repeat would skip the rows between.
fn follow_order(rows: &[i64]) -> Vec<i64> {
    let mut seen = HashSet::new();
    rows.iter().copied().filter(|&id| seen.insert(id)).collect()
}

fn group_track(t: &TrackPlays) -> GroupTrack<'_> {
    GroupTrack {
        album: &t.album,
        album_artist: &t.album_artist,
        artist: &t.artist,
        year: t.year,
        genre: &t.genre,
        codec: &t.codec,
        bitrate_kbps: t.bitrate_kbps,
        sample_rate_hz: t.sample_rate_hz,
        bit_depth: t.bit_depth,
        duration_ms: t.duration_ms,
        track_id: t.track_id,
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(from = "Stored")]
pub struct HistoryConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    pub view: HistoryView,
    pub headers: Headers,

    /// The order of the never-played list. Recent and Most Played each run their own.
    #[serde(skip_serializing_if = "Order::is_base")]
    pub order: Order,

    #[serde(skip_serializing_if = "is_true")]
    pub sort_button: bool,
    pub columns: Vec<String>,
    pub stripes: bool,
    pub search: bool,
    pub query_source: QuerySource,
    pub query: String,
}

/// A config as it is read. One holding no `order` can name a fixed sort under
/// `never_sort`, with its direction under `never_desc`, and reads as the order that sort
/// gave.
#[derive(Deserialize)]
#[serde(default)]
struct Stored {
    #[serde(flatten)]
    chrome: PanelChrome,
    view: HistoryView,
    headers: Headers,
    order: Option<Order>,
    never_sort: String,
    never_desc: bool,
    sort_button: bool,
    columns: Vec<String>,
    stripes: bool,
    search: bool,
    query_source: QuerySource,
    query: String,
}

impl Default for Stored {
    fn default() -> Self {
        let config = HistoryConfig::default();

        Stored {
            chrome: config.chrome,
            view: config.view,
            headers: config.headers,
            order: None,
            never_sort: String::new(),
            never_desc: false,
            sort_button: config.sort_button,
            columns: config.columns,
            stripes: config.stripes,
            search: config.search,
            query_source: config.query_source,
            query: config.query,
        }
    }
}

impl From<Stored> for HistoryConfig {
    fn from(stored: Stored) -> Self {
        let order = stored
            .order
            .unwrap_or_else(|| named_order(&stored.never_sort, stored.never_desc));

        HistoryConfig {
            chrome: stored.chrome,
            view: stored.view,
            headers: stored.headers,
            order,
            sort_button: stored.sort_button,
            columns: stored.columns,
            stripes: stored.stripes,
            search: stored.search,
            query_source: stored.query_source,
            query: stored.query,
        }
    }
}

// Hand-written so the columns default to the registry set.
impl Default for HistoryConfig {
    fn default() -> Self {
        HistoryConfig {
            chrome: PanelChrome::default(),
            view: HistoryView::default(),
            headers: Headers::Off,
            order: Order::default(),
            sort_button: true,
            columns: track_columns::default_columns(&columns()),
            stripes: true,
            search: false,
            query_source: QuerySource::default(),
            query: String::new(),
        }
    }
}

pub fn builtin_presets() -> Vec<(&'static str, HistoryConfig)> {
    vec![
        (
            "history-preset-timeline",
            HistoryConfig {
                view: HistoryView::Recent,
                headers: Headers::Expanded,
                columns: ["name", "duration", "lastplayed", "rating"]
                    .map(String::from)
                    .into(),
                stripes: false,
                ..HistoryConfig::default()
            },
        ),
        (
            "history-preset-charts",
            HistoryConfig {
                view: HistoryView::Most,
                columns: ["cover", "name", "artist", "album", "plays", "rating"]
                    .map(String::from)
                    .into(),
                ..HistoryConfig::default()
            },
        ),
        (
            "history-preset-discover",
            HistoryConfig {
                view: HistoryView::Never,
                order: Order::by(SortKey::Added, true),
                columns: [
                    "cover", "name", "artist", "album", "year", "genre", "duration",
                ]
                .map(String::from)
                .into(),
                ..HistoryConfig::default()
            },
        ),
    ]
}

pub struct HistoryPanel {
    state: AppState,
    config: HistoryConfig,
    tracks: Vec<TrackPlays>,
    readings: HashMap<i64, rox_services::catalog::SortNames>,
    locals: Vec<Option<LocalCopy>>,
    sources: HashMap<String, SourceMark>,
    search: Entity<SearchBox>,
    resync_box: bool,
    selection_ids: Vec<i64>,
    applied_query: String,
    applied_filter: FilterSet,
    rows: Vec<Row>,
    albums: Vec<track_columns::AlbumGroup>,
    cursor: Option<Cursor>,
    paging: bool,
    reads: Reads,
    order_control: Entity<OrderControl>,
    finding: Option<SharedString>,
    finding_gen: u64,
    seeking: bool,
    picker: Picker,
    favourites: HashSet<i64>,
    selected: HashSet<usize>,
    anchor: Option<usize>,
    nav_cursor: Option<usize>,
    playing_key: Option<TrackKey>,
    playing: Option<i64>,
    menu_row: Option<usize>,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
    tab_panel: Option<WeakEntity<TabPanel>>,
    _history_changed: Subscription,
    _library_changed: Subscription,
    _player_changed: Subscription,
    _thumbs_changed: Subscription,
    _search_events: Subscription,
    _query_changed: Subscription,
    _selection_changed: Subscription,
    _jumps: Subscription,
}

impl Listed for HistoryPanel {
    fn reads(&mut self) -> &mut Reads {
        &mut self.reads
    }

    fn land(&mut self, listing: Listing, cx: &mut Context<Self>) {
        if let Some(favourites) = listing.favourites {
            self.favourites = favourites;
        }
        self.tracks = listing.tracks;
        self.cursor = listing.cursor;
        self.paging = false;

        if let Some(unheard) = listing.unheard {
            self.order_control
                .update(cx, |control, _| control.read_among(unheard));
        }

        self.readings.clear();
        self.locals.clear();
        self.sources.clear();
        self.resolve_rows(0, cx);

        self.selected.clear();
        self.anchor = None;
        self.nav_cursor = None;
        self.menu_row = None;
        self.rebuild_rows();
    }

    fn land_page(&mut self, page: Page, cx: &mut Context<Self>) {
        self.paging = false;

        let start = self.tracks.len();
        self.tracks.extend(page.tracks);
        self.cursor = page.cursor;

        self.resolve_rows(start, cx);
        self.rebuild_rows();
    }

    fn land_favourites(&mut self, favourites: HashSet<i64>, cx: &mut Context<Self>) {
        self.favourites = favourites;
        cx.notify();
    }
}

impl HistoryPanel {
    pub fn new(
        state: AppState,
        config: HistoryConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let _history_changed = cx.subscribe(
            &state.history,
            |this: &mut Self, _, _: &HistoryEvent, cx| this.refresh(cx),
        );
        let _thumbs_changed = cx.observe(&state.thumbs, |_: &mut Self, _, cx| cx.notify());

        let _library_changed = cx.subscribe(
            &state.library,
            |this: &mut Self, _, event: &LibraryEvent, cx| {
                if matches!(event, LibraryEvent::Rated) {
                    this.patch_ratings(cx);
                    return;
                }
                match event {
                    LibraryEvent::Updated | LibraryEvent::PlaysReloaded => this.refresh(cx),
                    LibraryEvent::PlaylistsChanged => {
                        let library = this.state.library.clone();
                        this.reads.hearts(&library, cx);
                    }
                    _ => {}
                }
            },
        );
        let _player_changed = cx.observe(&state.player, |this: &mut Self, _, cx| {
            this.sync_playing(cx)
        });
        let initial = match config.query_source {
            QuerySource::Global => state.query.read(cx).text().to_string(),
            QuerySource::Local | QuerySource::Selection => config.query.clone(),
        };
        let search = cx.new(|cx| SearchBox::new("query-search", &initial, window, cx).small());
        let _search_events = cx.subscribe_in(&search, window, Self::on_search_event);
        let _query_changed = cx.subscribe(
            &state.query,
            |this: &mut Self, _, _: &SharedQueryEvent, cx| this.on_shared_query_changed(cx),
        );
        let selection_ids = state.selection.read(cx).tracks().to_vec();
        let _jumps = panel::follow_jumps(&state, Self::jump_to_playing, cx);
        let _selection_changed = cx.subscribe(
            &state.selection,
            |this: &mut Self, _, event: &SelectionEvent, cx| {
                this.on_selection_changed(event.source, cx);
            },
        );
        let order_control = cx.new(|cx| {
            OrderControl::new(Kind::Track, None, state.library.clone(), cx).leaving_out(UNHEARD)
        });
        rox_panel_api::order::enlist(cx);

        let mut this = HistoryPanel {
            state,
            config,
            tracks: Vec::new(),
            readings: HashMap::new(),
            locals: Vec::new(),
            sources: HashMap::new(),
            search,
            resync_box: false,
            selection_ids,
            applied_query: String::new(),
            applied_filter: FilterSet::default(),
            rows: Vec::new(),
            albums: Vec::new(),
            cursor: None,
            paging: false,
            reads: Reads::default(),
            order_control,
            finding: None,
            finding_gen: 0,
            seeking: false,
            picker: Picker::default(),
            favourites: HashSet::new(),
            selected: HashSet::new(),
            anchor: None,
            nav_cursor: None,
            playing_key: None,
            playing: None,
            menu_row: None,
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle().tab_stop(true),
            tab_panel: None,
            _history_changed,
            _library_changed,
            _player_changed,
            _thumbs_changed,
            _search_events,
            _query_changed,
            _selection_changed,
            _jumps,
        };
        this.refresh(cx);

        this.sync_playing(cx);
        this
    }

    fn sync_playing(&mut self, cx: &mut Context<Self>) {
        let path = self.state.player.read(cx).now_playing().map(|now| now.key);
        if path == self.playing_key {
            return;
        }
        self.playing_key = path;
        self.playing = self
            .playing_key
            .as_ref()
            .and_then(|key| self.state.library.read(cx).id_for_key(key));
        cx.notify();
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        // As deep as the list already reached, so a new listen doesn't drop the reader back to
        // the first page.
        self.read_rows(self.tracks.len().max(ROWS_CAP), cx);
    }

    /// Reads the view again from its first page, for a change that makes the rows already
    /// read meaningless. They stay on show until the new ones land.
    fn reread(&mut self, cx: &mut Context<Self>) {
        self.read_rows(ROWS_CAP, cx);
    }

    fn read_rows(&mut self, depth: usize, cx: &mut Context<Self>) {
        // The Recent view filters as it reads, so the query goes first.
        self.refresh_query(cx);

        let ask = self.ask(depth, cx);
        let library = self.state.library.clone();
        self.reads.refresh(&library, ask, cx);
    }

    fn ask(&self, depth: usize, cx: &App) -> Ask {
        let library = self.state.library.read(cx);

        Ask {
            view: self.config.view,
            query: self.applied_query.clone(),
            filter: self.applied_filter.clone(),
            fold: crate::settings::fold_case(),
            depth,
            order: self.config.order.clone(),
            projection: library.projection().cloned(),
            generation: library.projection_gen(),
        }
    }

    fn load_more(&mut self, cx: &mut Context<Self>) {
        let Some(after) = self.cursor else {
            self.paging = false;
            return;
        };

        let ask = self.ask(ROWS_CAP, cx);
        let library = self.state.library.clone();
        self.reads.more(&library, ask, after, cx);
    }

    fn resolve_rows(&mut self, start: usize, cx: &Context<Self>) {
        let library = self.state.library.read(cx);
        let fresh = &self.tracks[start..];

        self.readings.extend(
            fresh
                .iter()
                .map(|t| (t.track_id, library.sort_names_for_id(t.track_id)))
                .filter(|(_, sort)| {
                    !sort.title.is_empty() || !sort.artist.is_empty() || !sort.album.is_empty()
                }),
        );

        let names: Vec<(&str, &str)> = fresh
            .iter()
            .map(|t| match t.live {
                true => (t.artist.as_str(), t.title.as_str()),
                false => ("", ""),
            })
            .collect();
        self.locals.extend(library.local_copies(&names));

        for t in fresh {
            if t.source.is_empty() || self.sources.contains_key(&t.source) {
                continue;
            }

            self.sources
                .insert(t.source.clone(), SourceMark::resolve(&t.source));
        }
    }

    fn patch_ratings(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<i64> = self.tracks.iter().map(|t| t.track_id).collect();
        let ratings = self.state.library.read(cx).ratings_for(&ids);
        for t in &mut self.tracks {
            if let Some(&r) = ratings.get(&t.track_id) {
                t.rating = r;
            }
        }
        cx.notify();
    }

    fn refresh_query(&mut self, cx: &Context<Self>) {
        self.applied_query = self.effective_query(cx);
        self.applied_filter = self.effective_filter(cx);
    }

    fn matches(&self, terms: &[rox_library::projection::Term], t: &TrackPlays) -> bool {
        rows::fits(terms, &self.applied_filter, crate::settings::fold_case(), t)
    }

    fn grouping(&self) -> bool {
        self.config.view == HistoryView::Recent && self.config.headers != Headers::Off
    }

    fn rebuild_rows(&mut self) {
        let terms = parse_query(&self.applied_query);

        let recent = self.config.view == HistoryView::Recent;
        let visible: Vec<u32> = (0..self.tracks.len() as u32)
            .filter(|&i| recent || self.matches(&terms, &self.tracks[i as usize]))
            .collect();
        let mut rows = Vec::new();
        let mut albums = Vec::new();
        if !self.grouping() {
            rows.extend(visible.into_iter().map(Row::Track));
            self.rows = rows;
            self.albums = albums;
            return;
        }
        let mut i = 0;
        while i < visible.len() {
            let mut j = i + 1;
            let head = &self.tracks[visible[i] as usize];
            while j < visible.len()
                && self.tracks[visible[j] as usize].album == head.album
                && self.tracks[visible[j] as usize].album_artist == head.album_artist
            {
                j += 1;
            }
            let group: Vec<GroupTrack> = visible[i..j]
                .iter()
                .map(|&ti| group_track(&self.tracks[ti as usize]))
                .collect();
            albums.push(track_columns::album_group(&group));
            let g = (albums.len() - 1) as u32;
            rows.push(Row::Album(g));
            if self.config.headers == Headers::Expanded {
                rows.push(Row::AlbumMeta(g));
            }
            rows.extend(visible[i..j].iter().copied().map(Row::Track));
            i = j;
        }
        self.rows = rows;
        self.albums = albums;
    }

    fn set_view(&mut self, view: HistoryView, cx: &mut Context<Self>) {
        if self.config.view == view {
            return;
        }
        self.config.view = view;
        self.reread(cx);
        panel::refresh_tab_panel(&self.tab_panel, cx);
    }

    /// Whether the list on show is the one the order sorts. Recent and Most Played each
    /// run their own.
    fn shows_order(&self) -> bool {
        self.config.view == HistoryView::Never
    }

    fn shown_order_button(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        self.shows_order()
            .then(|| self.order_button(window, cx))
            .flatten()
    }

    fn playing_row(&self) -> Option<(usize, usize)> {
        let playing = self.playing?;
        self.rows
            .iter()
            .enumerate()
            .find_map(|(ix, row)| match row {
                Row::Track(ti) if self.tracks[*ti as usize].track_id == playing => {
                    Some((ix, *ti as usize))
                }
                _ => None,
            })
    }

    fn jump_to_playing(&mut self, cx: &mut Context<Self>) {
        let Some((ix, ti)) = self.playing_row() else {
            return;
        };
        self.select(ti, Modifiers::default(), cx);
        self.scroll.scroll_to_item(ix, ScrollStrategy::Center);
        cx.notify();
    }

    fn on_search_event(
        &mut self,
        _search: &Entity<SearchBox>,
        event: &SearchEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            SearchEvent::Changed => self.on_query_box_changed(cx),
            SearchEvent::FocusChanged => {
                cx.notify();
                panel::refresh_tab_panel(&self.tab_panel, cx);
            }
            SearchEvent::Dismissed => {
                window.focus(&self.focus);
                cx.notify();
                panel::refresh_tab_panel(&self.tab_panel, cx);
            }
            SearchEvent::Submitted => {}
        }
    }

    fn set_search(&mut self, on: bool, cx: &mut Context<Self>) {
        self.config.search = on;
        self.rebuild_query_view(cx);
        panel::refresh_tab_panel(&self.tab_panel, cx);
    }

    fn select(&mut self, ti: usize, modifiers: Modifiers, cx: &mut Context<Self>) {
        if ti >= self.tracks.len() {
            return;
        }
        if modifiers.shift {
            let pos_of = |t: usize| {
                self.rows
                    .iter()
                    .position(|row| matches!(row, Row::Track(i) if *i as usize == t))
            };
            let Some(ix) = pos_of(ti) else {
                return;
            };
            let anchor_ix = self.anchor.and_then(pos_of).unwrap_or(ix);
            let (lo, hi) = (anchor_ix.min(ix), anchor_ix.max(ix));
            let range: Vec<usize> = self.rows[lo..=hi]
                .iter()
                .filter_map(|row| match row {
                    Row::Track(i) => Some(*i as usize),
                    _ => None,
                })
                .collect();
            if modifiers.secondary() {
                self.selected.extend(range);
            } else {
                self.selected = range.into_iter().collect();
            }
            if self.anchor.is_none() {
                self.anchor = Some(ti);
            }
        } else if modifiers.secondary() {
            if !self.selected.insert(ti) {
                self.selected.remove(&ti);
            }
            self.anchor = Some(ti);
        } else {
            self.selected = HashSet::from([ti]);
            self.anchor = Some(ti);
        }
        self.nav_cursor = Some(ti);
        self.publish_selection(cx);
        cx.notify();
    }

    fn select_all(&mut self, cx: &mut Context<Self>) {
        let tracks: Vec<usize> = self
            .rows
            .iter()
            .filter_map(|row| match row {
                Row::Track(ti) => Some(*ti as usize),
                _ => None,
            })
            .collect();
        if tracks.is_empty() {
            return;
        }
        self.anchor = tracks.first().copied();
        self.nav_cursor = self.anchor;
        self.selected = tracks.into_iter().collect();
        self.publish_selection(cx);
        cx.notify();
    }

    fn playable_ids(&self) -> Vec<i64> {
        let unknown: HashSet<i64> = self
            .selected
            .iter()
            .filter_map(|&ti| self.tracks.get(ti))
            .filter(|t| is_unknown(t))
            .map(|t| t.track_id)
            .collect();

        self.selected_track_ids()
            .into_iter()
            .filter(|id| !unknown.contains(id))
            .collect()
    }

    fn play_from_menu(
        &self,
        menu: PopupMenu,
        listened: Listened,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        unknown_play::play_from_menu(
            menu,
            cx.entity(),
            move |this, source, cx| {
                if let Some(ti) = this.find(listened) {
                    this.play_unknown(ti, Some(source), None, cx);
                }
            },
            window,
            cx,
        )
    }

    /// Where a row a menu opened on sits now, after any reload under the open menu.
    fn find(&self, listened: Listened) -> Option<usize> {
        listened.find(self.config.view, &self.tracks)
    }

    fn selected_track_ids(&self) -> Vec<i64> {
        let mut seen = HashSet::new();
        self.rows
            .iter()
            .filter_map(|row| match row {
                Row::Track(ti) => {
                    let ti = *ti as usize;
                    self.selected
                        .contains(&ti)
                        .then(|| self.tracks[ti].track_id)
                }
                _ => None,
            })
            .filter(|&id| seen.insert(id))
            .collect()
    }

    /// The selected rows' songs as their listens recorded them, or `ti`'s alone when it isn't
    /// selected.
    fn copy_texts(&self, ti: usize) -> Vec<panel::CopyText> {
        let mut seen = HashSet::new();
        let picked: Vec<usize> = self
            .rows
            .iter()
            .filter_map(|row| match row {
                Row::Track(ti) => Some(*ti as usize),
                _ => None,
            })
            .filter(|ti| self.selected.contains(ti) && seen.insert(*ti))
            .collect();

        let rows = match picked.contains(&ti) {
            true => picked,
            false => vec![ti],
        };

        rows.into_iter()
            .filter_map(|ti| self.tracks.get(ti))
            .map(panel::CopyText::from_listen)
            .collect()
    }

    fn publish_selection(&self, cx: &mut Context<Self>) {
        let ids = self.selected_track_ids();
        if ids.is_empty() {
            return;
        }
        let source = cx.entity_id();
        self.state
            .selection
            .update(cx, |selection, cx| selection.set(ids, source, cx));
    }

    fn deselect(&mut self, cx: &mut Context<Self>) {
        if self.selected.is_empty() {
            return;
        }
        self.selected.clear();
        self.anchor = None;
        self.nav_cursor = None;
        let source = cx.entity_id();
        self.state
            .selection
            .update(cx, |selection, cx| selection.set(Vec::new(), source, cx));
        cx.notify();
    }

    fn on_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let modifiers = &event.keystroke.modifiers;
        let key = event.keystroke.key.as_str();

        let track_at = |ix: usize| match self.rows.get(ix) {
            Some(Row::Track(ti)) => Some(*ti as usize),
            _ => None,
        };
        let cursor = self.nav_cursor.and_then(|ti| {
            self.rows
                .iter()
                .position(|row| matches!(row, Row::Track(i) if *i as usize == ti))
        });
        let nav = panel::list_nav(&event.keystroke, cursor, self.rows.len(), |ix| {
            track_at(ix).is_some()
        });
        if let Some((ix, ti)) = nav.and_then(|ix| Some((ix, track_at(ix)?))) {
            let extend = Modifiers {
                shift: modifiers.shift,
                ..Modifiers::default()
            };
            self.select(ti, extend, cx);
            self.scroll.scroll_to_item(ix, ScrollStrategy::Top);
            return;
        }

        if modifiers.secondary() && key == "a" {
            self.select_all(cx);
        } else if key == "escape" {
            self.deselect(cx);
        }
    }

    fn play_unknown(
        &mut self,
        ti: usize,
        picked: Option<String>,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(t) = self.tracks.get(ti) else {
            return;
        };
        let (unknown_id, artist, title) = (t.track_id, t.artist.clone(), t.title.clone());

        let Some(spot) = self.spot(ti) else {
            return;
        };

        let (source, label) = match (unknown_play::lookup(picked), window) {
            (Lookup::Ready(source, label), _) => (source, label),

            (Lookup::Ask, Some(window)) => {
                let pick = move |this: &mut Self, source, cx: &mut Context<Self>| {
                    this.play_unknown(ti, Some(source), None, cx);
                };
                Picker::ask(|this: &mut Self| &mut this.picker, pick, self, window, cx);
                return;
            }

            (Lookup::Ask, None) => {
                self.finding = Some(rox_i18n::t!("history-pick-plugin"));
                self.seeking = false;
                cx.notify();
                return;
            }

            (Lookup::Missing, _) => {
                self.finding = Some(rox_i18n::t!("history-no-plugins"));
                self.seeking = false;
                cx.notify();
                return;
            }
        };

        self.finding_gen += 1;
        let generation = self.finding_gen;
        self.finding = Some(unknown_play::finding_line(&label, &title));
        self.seeking = true;
        cx.notify();

        let found = unknown_play::find(&self.state, &source, artist, title.clone(), cx);
        cx.spawn(async move |this, cx| {
            let found = found.await;
            this.update(cx, |this, cx| {
                if this.finding_gen != generation {
                    return;
                }

                this.seeking = false;
                this.finding = unknown_play::found(
                    &this.state,
                    unknown_id,
                    spot,
                    found,
                    (source, label),
                    title,
                    cx,
                );
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn play_from(&mut self, ti: usize, window: Option<&mut Window>, cx: &mut Context<Self>) {
        if self.tracks.get(ti).is_some_and(is_unknown) {
            self.play_unknown(ti, None, window, cx);
            return;
        }

        let Some(spot) = self.spot(ti) else {
            return;
        };

        let resolved = {
            let library = self.state.library.read(cx);
            let resolve = |ids: &[i64]| library.queue_keys_for(ids).unwrap_or_default();
            let Some(key) = resolve(&spot.ids[spot.at..=spot.at]).pop() else {
                return;
            };
            let (before, after) = unknown_play::around(&spot.ids, spot.at, resolve);
            (before, key, after)
        };
        let (before, key, after) = resolved;

        let source = unknown_play::session_source();
        unknown_play::play_between(&self.state, before, key, after, spot.view, source, cx);
    }

    fn spot(&self, ti: usize) -> Option<unknown_play::Spot> {
        // The visible rows, not `self.tracks`, or query-hidden tracks join the queue.
        let visible: Vec<usize> = self
            .rows
            .iter()
            .filter_map(|row| match row {
                Row::Track(i) => Some(*i as usize),
                _ => None,
            })
            .collect();
        let pos = visible.iter().position(|&i| i == ti)?;
        let visible: Vec<i64> = visible.into_iter().map(|i| self.play_id(i)).collect();

        let window = queue_window(visible.len(), pos);
        Some(unknown_play::Spot {
            ids: visible[window.clone()].to_vec(),
            at: pos - window.start,
            view: Some(follow_order(&visible)),
            heard: ListenContext::None,
        })
    }

    fn play_id(&self, ti: usize) -> i64 {
        match self.locals.get(ti).and_then(|local| local.as_ref()) {
            Some(local) => local.track_id,
            None => self.tracks[ti].track_id,
        }
    }

    fn list_rows(
        &mut self,
        range: std::ops::Range<usize>,
        cx: &mut Context<Self>,
    ) -> Vec<Stateful<Div>> {
        if range.end + PAGE_AHEAD >= self.rows.len() && self.cursor.is_some() && !self.paging {
            self.paging = true;
            cx.spawn(async move |this, cx| this.update(cx, |this, cx| this.load_more(cx)))
                .detach();
        }

        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        range
            .filter_map(|ix| {
                Some(match self.rows.get(ix)? {
                    Row::Album(g) => {
                        let g = *g;
                        let headers = self.config.headers;
                        track_columns::album_name_row(
                            ix,
                            &mut self.albums[g as usize],
                            headers,
                            &track_columns::HeadSlot::stock(
                                &track_columns::stock_name_pieces(headers),
                                &track_columns::stock_head_look(),
                            ),
                            &self.state,
                            cx,
                        )
                    }
                    Row::AlbumMeta(g) => {
                        let g = *g;
                        track_columns::album_meta_row(
                            ix,
                            &mut self.albums[g as usize],
                            &track_columns::HeadSlot::stock(
                                &crate::group_head::stock_meta_line(),
                                &track_columns::stock_head_look(),
                            ),
                            &self.state,
                            cx,
                        )
                    }
                    Row::Track(ti) => {
                        let ti = *ti as usize;
                        self.track_row(ix, ti, now, cx)
                    }
                })
            })
            .collect()
    }

    fn track_row(&self, ix: usize, ti: usize, now: i64, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = &self.tracks[ti];
        let playing = self.playing == Some(t.track_id);
        let selected = self.selected.contains(&ti);
        let favourite = self.favourites.contains(&t.track_id);
        let mut row = div()
            .id(("history-row", ix))
            .group(track_cells::ROW_GROUP)
            .w_full()
            .h(palette::scaled_px(ROW_H))
            .px(tokens::SPACE_SM)
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .cursor_pointer()
            .when(self.config.stripes && !ix.is_multiple_of(2), |d| {
                d.bg(palette::alpha(palette::bg_elevated(), 0x80))
            })
            .when(selected, |d| d.bg(palette::alpha(palette::accent(), 0x26)))
            .when(playing && !selected, |d| {
                d.bg(palette::alpha(palette::highlight(), 0x12))
            })
            .hover(|d| d.bg(palette::bg_control_hover()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus);
                    if event.click_count > 1 {
                        this.play_from(ti, Some(window), cx);
                    } else {
                        this.select(ti, event.modifiers, cx);
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                    this.menu_row = Some(ti);
                    if !this.selected.contains(&ti) {
                        this.select(ti, Modifiers::default(), cx);
                    }
                }),
            );

        let local = self.locals.get(ti).and_then(|local| local.as_ref());
        if t.live {
            let text = match local.is_some() {
                true => rox_i18n::t!("history-live-plays-file"),
                false => rox_i18n::t!("history-live-plays-station"),
            };
            row = row.tooltip(move |window, cx| Tooltip::new(text.clone()).build(window, cx));
        }

        let unknown = is_unknown(t);
        if unknown {
            row = row.tooltip(|window, cx| {
                Tooltip::new(rox_i18n::t!("history-unknown-row")).build(window, cx)
            });
        }

        let shown = self.column_shown("cover");
        let station = (!t.path.is_empty() && !unknown).then(|| std::path::Path::new(&t.path));
        let own = local.map(|local| local.path.as_path());
        let mut cover = track_columns::cover_thumb(&self.state, own.or(station), shown, cx);
        if own.is_some() && matches!(cover, Some(Thumb::Missing)) {
            cover = track_columns::cover_thumb(&self.state, station, shown, cx);
        }

        let blank_cover = t.live && !matches!(cover, Some(Thumb::Ready(_)));

        let sort = self.readings.get(&t.track_id);
        let cell = track_columns::Cell {
            pos: (ti + 1) as u32,
            title: &t.title,
            artist: &t.artist,
            album: &t.album,
            title_reading: sort.map(|s| s.title.as_str()).unwrap_or(""),
            artist_reading: sort.map(|s| s.artist.as_str()).unwrap_or(""),
            album_reading: sort.map(|s| s.album.as_str()).unwrap_or(""),
            year: t.year,
            genre: &t.genre,
            duration_ms: t.duration_ms,
            rating: t.rating,
            track_id: t.track_id,
            favourite,
            playing,
            plays: t.plays as u32,
            cover,
        };
        for col in columns() {
            if !self.column_shown(col.key) {
                continue;
            }
            if col.key == "cover" && blank_cover {
                let side = palette::scaled_px(ROW_H - 6.);
                row = row.child(div().flex_none().w(side).h(side));
                continue;
            }
            let c = match track_columns::cell(col.key, &cell, &self.state, ROW_H, false) {
                Some(c) => c,
                None => match col.key {
                    "source" => self.source_cell(&t.source),
                    "lastplayed" => track_columns::numeric_cell(
                        track_columns::LAST_PLAYED_WIDTH,
                        palette::text_muted(),
                        if t.last_played == 0 {
                            String::new()
                        } else {
                            fmt_ago(now - t.last_played)
                        },
                    ),
                    _ => continue,
                },
            };

            let c = match col.key == "name" && t.live {
                true => div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(4.))
                    .child(c.flex_initial())
                    .child(
                        svg()
                            .path(icons::RADIO)
                            .size(px(12.))
                            .flex_none()
                            .text_color(palette::text_muted()),
                    ),
                false => c,
            };
            row = row.child(c);
        }
        row
    }

    fn source_cell(&self, source: &str) -> Div {
        track_columns::source_cell(self.sources.get(source))
            .flex_none()
            .w(palette::scaled_px(track_columns::SOURCE_WIDTH))
    }

    fn config_menu(
        &self,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        let panel = cx.entity();
        let view = PopupMenu::build(window, cx, move |mut submenu, _, cx| {
            panel::follow_panel(&panel, cx);
            for view in [HistoryView::Recent, HistoryView::Most, HistoryView::Never] {
                submenu = submenu.item(panel::check_row(
                    view.label(),
                    None,
                    move |this: &Self| this.config.view == view,
                    move |this, cx| this.set_view(view, cx),
                    &panel,
                ));
            }
            submenu
        });
        let menu = menu
            .label(rox_i18n::t!("panel-menu-display"))
            .item(PopupMenuItem::submenu(
                rox_i18n::t!("panel-page-view"),
                view,
            ))
            .item(PopupMenuItem::submenu(
                rox_i18n::t!("library-columns"),
                track_columns::columns_submenu(columns(), window, cx),
            ));
        match self.config.view {
            HistoryView::Recent => menu.item(PopupMenuItem::submenu(
                rox_i18n::t!("panel-headings"),
                track_columns::headings_submenu(window, cx),
            )),

            HistoryView::Never => rox_panel_api::order::shown_item(menu, &cx.entity()),

            HistoryView::Most => menu,
        }
    }
}

impl ColumnHost for HistoryPanel {
    fn column_shown(&self, key: &str) -> bool {
        self.config.columns.iter().any(|k| k == key)
    }

    fn set_column(&mut self, key: &'static str, on: bool, cx: &mut Context<Self>) {
        let has = self.column_shown(key);
        if on && !has {
            self.config.columns.push(key.to_string());
        } else if !on {
            self.config.columns.retain(|k| k != key);
        }
        cx.notify();
    }
}

impl HeadingHost for HistoryPanel {
    fn headers(&self) -> Headers {
        self.config.headers
    }

    fn set_headers(&mut self, headers: Headers, cx: &mut Context<Self>) {
        if self.config.headers == headers {
            return;
        }
        self.config.headers = headers;
        self.rebuild_rows();
        cx.notify();
    }
}

impl QueryFilter for HistoryPanel {
    fn query_fields(&self) -> QueryFields<'_> {
        QueryFields {
            shared: &self.state.query,
            selection: &self.state.selection,
            query_box: &self.search,
            source: self.config.query_source,
            query: &self.config.query,
            box_shown: self.config.search,
            selection_ids: &self.selection_ids,
        }
    }

    fn query_fields_mut(&mut self) -> QueryFieldsMut<'_> {
        QueryFieldsMut {
            source: &mut self.config.query_source,
            query: &mut self.config.query,
            box_shown: &mut self.config.search,
            resync: &mut self.resync_box,
            selection_ids: &mut self.selection_ids,
        }
    }

    fn rebuild_query_view(&mut self, cx: &mut Context<Self>) {
        if self.config.view == HistoryView::Recent {
            self.reread(cx);
            return;
        }

        self.refresh_query(cx);
        self.rebuild_rows();
        cx.notify();
    }

    fn after_query_change(&mut self, cx: &mut Context<Self>) {
        panel::refresh_tab_panel(&self.tab_panel, cx);
    }
}

impl PanelSettings for HistoryPanel {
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

    fn pages(&self) -> &'static [(&'static str, &'static str)] {
        &[("Content", icons::CLOCK)]
    }

    fn page_body(
        &mut self,
        _page: &'static str,
        q: &Query,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageBody {
        let recent = self.config.view == HistoryView::Recent;
        PageBody::new().section(Section::bare(q, |rows| {
            rows.keyed(
                "history-view-row",
                &["recent", "most played", "never played", "listens"],
                panel::choices_shared(
                    &views(),
                    self.config.view,
                    |this: &mut Self, view, cx| this.set_view(view, cx),
                    cx,
                ),
            )
            .described(
                &rox_i18n::t!("library-columns"),
                &rox_i18n::t!("panel-columns-description"),
                &["columns", "fields"],
                || {
                    panel::setting_block(
                        rox_i18n::t!("library-columns"),
                        Some(rox_i18n::t!("panel-columns-description")),
                        None,
                        track_columns::checklist(&columns(), self, cx),
                    )
                    .into_any_element()
                },
            )
            .when(recent, |rows| {
                rows.row(
                    rox_i18n::t!("panel-headings"),
                    Some(rox_i18n::t!("history-headings")),
                    panel::choices_shared(
                        &[
                            (rox_i18n::t!("headers-off"), Headers::Off),
                            (rox_i18n::t!("headers-compact"), Headers::Compact),
                            (rox_i18n::t!("headers-expanded"), Headers::Expanded),
                        ],
                        self.config.headers,
                        |this: &mut Self, headers, cx| this.set_headers(headers, cx),
                        cx,
                    ),
                )
            })
            .keyed(
                "library-stripes",
                &["zebra", "stripes", "rows"],
                panel::toggle(
                    self.config.stripes,
                    |this: &mut Self, on, cx| {
                        this.config.stripes = on;
                        cx.notify();
                    },
                    cx,
                ),
            )
        }))
    }

    fn behavior_section(
        &mut self,
        q: &Query,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Section> {
        let search = Section::new(
            q,
            icons::SEARCH,
            rox_i18n::t!("query-search"),
            None,
            |rows| {
                crate::query::shared_query::search_rows(
                    rows,
                    self.config.search,
                    |this: &mut Self, on, cx| this.set_search(on, cx),
                    self.config.query_source,
                    |this: &mut Self, source, cx| this.pick_query_source(source, cx),
                    cx,
                )
            },
        );
        if !self.shows_order() {
            return vec![search];
        }

        vec![search, rox_panel_api::order::section(self, q, window, cx)]
    }
}

impl Ordered for HistoryPanel {
    fn order(&self, _: &App) -> Order {
        self.config.order.clone()
    }

    fn order_control(&self) -> &Entity<OrderControl> {
        &self.order_control
    }

    fn set_order(&mut self, order: Order, cx: &mut Context<Self>) {
        if self.config.order == order {
            return;
        }

        self.config.order = order;
        panel::refresh_tab_panel(&self.tab_panel, cx);
        cx.notify();

        if self.shows_order() {
            self.scroll.scroll_to_item(0, ScrollStrategy::Top);
            self.reread(cx);
        }
    }

    fn order_shown(&self) -> bool {
        self.config.sort_button
    }

    fn show_order(&mut self, on: bool, cx: &mut Context<Self>) {
        self.config.sort_button = on;
        panel::refresh_tab_panel(&self.tab_panel, cx);
        cx.notify();
    }
}

impl EventEmitter<PanelEvent> for HistoryPanel {}

impl Focusable for HistoryPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for HistoryPanel {
    fn panel_name(&self) -> &'static str {
        "history"
    }

    rox_panel_api::opens_settings!();

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        panel::title_text(
            self.config.chrome.title.as_deref(),
            rox_i18n::t!("history-title"),
        )
    }

    rox_panel_api::chrome_panel!();

    fn title_suffix(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        let order = self.shown_order_button(window, cx);
        grid_core::header_suffix(self.config.search, &self.search, order, cx)
    }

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
            rox_i18n::t!("panel-jump-to-playing"),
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
        let weak = cx.entity().downgrade();
        let menu = match self.playing_row() {
            Some(_) => menu.item(
                PopupMenuItem::new(rox_i18n::t!("panel-jump-to-playing"))
                    .icon(Icon::default().path(icons::DISC))
                    .on_click(move |_, _, cx| {
                        if let Some(this) = weak.upgrade() {
                            this.update(cx, |this, cx| this.jump_to_playing(cx));
                        }
                    }),
            ),
            None => menu,
        };
        let menu = self.config_menu(menu, window, cx);
        let menu = crate::query::shared_query::search_flyout(
            menu,
            |this: &Self| this.config.query_source,
            |this: &Self| this.config.search,
            &cx.entity(),
            |this: &mut Self, source, cx| this.pick_query_source(source, cx),
            |this: &mut Self, on, cx| this.set_search(on, cx),
            window,
            cx,
        );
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
                HistoryPanel::new(state, config, window, cx)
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

impl Render for HistoryPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = self.config.chrome.clone();
        panel::themed(&chrome, || self.body(window, cx))
    }
}

impl HistoryPanel {
    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.resync_box {
            self.resync_box = false;
            self.sync_query_box(window, cx);
        }

        let own_header = panel::draws_own_header(&self.tab_panel, cx.entity_id(), cx);
        let order = own_header
            .then(|| self.shown_order_button(window, cx))
            .flatten();
        let order_anchor = self
            .shows_order()
            .then(|| self.order_anchor(window, cx))
            .flatten();

        let root = div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(palette::bg_root())
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &FocusSearch, window, cx| {
                crate::query::search::focus_own(this.config.search, &this.search, window, cx)
            }))
            .on_action(cx.listener(|this, _: &JumpToPlaying, _, cx| this.jump_to_playing(cx)))
            .on_action(cx.listener(|this, _: &PickOrder, window, cx| {
                if this.shows_order() {
                    this.pick_order(window, cx);
                    panel::refresh_tab_panel(&this.tab_panel, cx);
                }
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if !this.search.read(cx).is_focused(window, cx) {
                    this.on_key(event, cx);
                }
            }))
            .children(grid_core::header_row(
                self.config.search,
                &self.tab_panel,
                cx.entity_id(),
                &self.search,
                order,
                cx,
            ))
            .children(order_anchor);
        let content = if self.rows.is_empty() && !self.reads.landed() {
            div().flex_1()
        } else if self.rows.is_empty() {
            let searched = self.config.view == HistoryView::Recent
                && (!self.applied_query.trim().is_empty() || !self.applied_filter.is_empty());
            let message = if !self.tracks.is_empty() || searched {
                rox_i18n::t!("picker-no-matches")
            } else {
                match self.config.view {
                    HistoryView::Never => rox_i18n::t!("history-empty-never"),
                    _ => rox_i18n::t!("history-empty-recent"),
                }
            };
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_color(palette::text_faint())
                .child(message)
        } else {
            let this = cx.entity().downgrade();
            div()
                .flex_1()
                .min_h_0()
                .relative()
                .child(
                    uniform_list("history-rows", self.rows.len(), move |range, _, cx| {
                        this.upgrade()
                            .map(|this| this.update(cx, |this, cx| this.list_rows(range, cx)))
                            .unwrap_or_default()
                    })
                    .track_scroll(self.scroll.clone())
                    .size_full(),
                )
                .child(crate::panel::list_fades(&self.scroll))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .child(Scrollbar::vertical(&self.scroll)),
                )
        };

        let bar = div()
            .flex_none()
            .flex()
            .flex_row()
            .px(tokens::SPACE_SM)
            .py(tokens::SPACE_XS)
            .border_b_1()
            .border_color(palette::border())
            .text_xs()
            .items_center()
            .gap(tokens::SPACE_SM)
            .child(panel::choices_shared(
                &views(),
                self.config.view,
                |this: &mut Self, view, cx| this.set_view(view, cx),
                cx,
            ))
            .children(self.finding.clone().map(|finding| {
                let line = div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_right()
                    .text_color(palette::text_muted());

                match self.seeking {
                    true => line
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap(tokens::SPACE_XS)
                        .child(Spinner::new().xsmall())
                        .child(div().min_w_0().truncate().child(finding)),
                    false => line.child(finding),
                }
            }));
        let content = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(bar)
            .child(content);

        let content =
            content.capture_any_mouse_down(cx.listener(|this, event: &MouseDownEvent, _, _| {
                if event.button == MouseButton::Right {
                    this.menu_row = None;
                }
            }));

        let weak = cx.entity().downgrade();
        let picker = self.picker.overlay(window);
        root.children(picker)
            .child(content.context_menu(move |menu, window, cx| {
                let Some(this) = weak.upgrade() else {
                    return menu;
                };
                let target = {
                    let panel = this.read(cx);
                    panel
                        .menu_row
                        .filter(|ti| *ti < panel.tracks.len())
                        .map(|ti| (ti, is_unknown(&panel.tracks[ti]), panel.playable_ids()))
                };
                let Some((ti, unknown, ids)) = target else {
                    return this.update(cx, |this, cx| this.dropdown_menu(menu, window, cx));
                };

                let texts = this.read(cx).copy_texts(ti);
                let listened = Listened::of(&this.read(cx).tracks[ti]);

                if unknown {
                    return this.update(cx, |this, cx| {
                        let menu = this.play_from_menu(menu, listened, window, cx);
                        let menu = panel::copy_texts_submenu(menu, window, cx, texts);
                        this.dropdown_menu(menu.separator(), window, cx)
                    });
                }

                let state = this.read(cx).state.clone();
                let panel = weak.clone();

                let menu = panel::track_actions_with(
                    menu,
                    state,
                    ids,
                    rox_i18n::t!("library-play"),
                    panel::Extras {
                        copy: Some(texts),
                        ..panel::Extras::default()
                    },
                    window,
                    cx,
                    move |_, cx| {
                        if let Some(this) = panel.upgrade() {
                            this.update(cx, |this, cx| {
                                if let Some(ti) = this.find(listened) {
                                    this.play_from(ti, None, cx);
                                }
                            });
                        }
                    },
                );
                this.update(cx, |this, cx| {
                    this.dropdown_menu(menu.separator(), window, cx)
                })
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listen(track_id: i64, last_played: i64) -> TrackPlays {
        TrackPlays {
            track_id,
            plays: 1,
            last_played,
            title: String::new(),
            artist: String::new(),
            album: String::new(),
            album_artist: String::new(),
            year: 0,
            genre: String::new(),
            duration_ms: 0,
            codec: String::new(),
            bitrate_kbps: 0,
            sample_rate_hz: 0,
            bit_depth: 0,
            rating: 0,
            path: String::new(),
            live: false,
            source: "local".into(),
        }
    }

    #[test]
    fn a_row_menu_follows_its_listen_through_a_reload() {
        let tracks = [listen(1, 300), listen(2, 200)];
        let opened = Listened::of(&tracks[1]);

        // A new listen lands on top while the menu is open.
        let reloaded = vec![listen(5, 400), listen(1, 300), listen(2, 200)];
        assert_eq!(opened.find(HistoryView::Recent, &reloaded), Some(2));

        let again = vec![listen(2, 500), listen(1, 300)];
        assert_eq!(
            opened.find(HistoryView::Recent, &again),
            None,
            "a later listen of the same track is another row"
        );
        assert_eq!(opened.find(HistoryView::Most, &again), Some(0));
    }

    #[test]
    fn queue_window_centres_on_the_click_and_holds_at_the_ends() {
        assert!(queue_window(10, 4) == (0..10));
        assert!(
            queue_window(QUEUE_CAP * 3, QUEUE_CAP + 7)
                == (QUEUE_CAP / 2 + 7..QUEUE_CAP * 3 / 2 + 7)
        );
        assert!(queue_window(QUEUE_CAP * 3, 3) == (0..QUEUE_CAP));
        assert!(queue_window(QUEUE_CAP * 3, QUEUE_CAP * 3 - 1) == (QUEUE_CAP * 2..QUEUE_CAP * 3));
    }

    #[test]
    fn follow_order_keeps_unknown_rows_and_drops_later_repeats() {
        let (unknown, repeat) = (9, 1);
        let rows = [1, unknown, 2, repeat, 3];
        assert!(follow_order(&rows) == vec![1, unknown, 2, 3]);
    }

    #[test]
    fn stripes_default_on_and_round_trip() {
        let old: HistoryConfig = serde_json::from_str(r#"{"view":"most"}"#).unwrap();
        assert!(old.stripes);

        let config = HistoryConfig {
            stripes: false,
            ..old
        };
        let saved = serde_json::to_string(&config).unwrap();
        let restored: HistoryConfig = serde_json::from_str(&saved).unwrap();
        assert!(!restored.stripes);
        assert!(restored.view == HistoryView::Most);
    }

    #[test]
    fn builtin_presets_round_trip_through_the_dump() {
        let presets = builtin_presets();
        let mut keys: Vec<&str> = presets.iter().map(|(key, _)| *key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), presets.len(), "duplicate preset key");

        let known: Vec<&str> = columns().iter().map(|c| c.key).collect();
        for (key, config) in presets {
            let info = rox_dock::PanelInfo::panel(serde_json::to_value(&config).unwrap());
            let back: HistoryConfig = panel::config_from_info(&info);

            for column in &config.columns {
                assert!(known.contains(&column.as_str()), "{key}: {column}");
            }
            assert_eq!(back.columns, config.columns, "{key}");
            assert!(back.view == config.view, "{key}");
            assert!(back.headers == config.headers, "{key}");
            assert_eq!(back.order, config.order, "{key}");
            assert_eq!(back.sort_button, config.sort_button, "{key}");
            assert_eq!(back.stripes, config.stripes, "{key}");
            assert!(back.chrome.title.is_none(), "{key}");
        }
    }

    #[test]
    fn a_fixed_sort_reads_as_the_order_it_gave() {
        let read = |config: serde_json::Value| -> Order {
            serde_json::from_value::<HistoryConfig>(config)
                .unwrap()
                .order
        };

        let names = [
            ("title", SortKey::Title),
            ("artist", SortKey::Artist),
            ("album", SortKey::Album),
            ("year", SortKey::Year),
            ("duration", SortKey::Duration),
            ("rating", SortKey::Rating),
            ("added", SortKey::Added),
        ];
        for (name, key) in names {
            assert_eq!(
                read(serde_json::json!({ "never_sort": name })),
                Order::by(key, false),
                "{name}"
            );
            assert_eq!(
                read(serde_json::json!({ "never_sort": name, "never_desc": true })),
                Order::by(key, true),
                "{name}, descending"
            );
        }

        assert!(read(serde_json::json!({ "never_sort": "browse" })).is_base());
        assert!(read(serde_json::json!({})).is_base());
        assert_eq!(
            read(serde_json::json!({ "never_sort": "browse", "never_desc": true })),
            Order::by(SortKey::AlbumArtist, true),
            "browse order backwards runs the album artists backwards"
        );

        let newest = serde_json::json!([{ "key": "Added", "descending": true }]);
        assert_eq!(
            read(serde_json::json!({ "order": newest, "never_sort": "title" })),
            Order::by(SortKey::Added, true),
            "an order is read ahead of a fixed sort"
        );
    }

    #[test]
    fn the_order_is_written_and_no_fixed_sort() {
        let config: HistoryConfig = serde_json::from_value(serde_json::json!({
            "view": "never",
            "never_sort": "added",
            "never_desc": true,
        }))
        .unwrap();
        let written = serde_json::to_value(&config).unwrap();

        assert_eq!(
            written["order"],
            serde_json::json!([{ "key": "Added", "descending": true }])
        );
        assert!(written.get("never_sort").is_none());
        assert!(written.get("never_desc").is_none());

        let base = serde_json::to_value(HistoryConfig::default()).unwrap();
        assert!(base.get("order").is_none(), "base order writes nothing");
        assert!(base.get("sort_button").is_none());
    }
}
