use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui::{
    AnyElement, AnyWindowHandle, App, ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle,
    Focusable, KeyDownEvent, ModifiersChangedEvent, MouseButton, ScrollStrategy, ScrollWheelEvent,
    SharedString, Stateful, Subscription, WeakEntity, Window, WindowHandle, canvas, div,
    prelude::*, px, rems, svg,
};
use gpui_component::button::Button;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{ContextMenuExt, PopupMenu, PopupMenuItem};
use gpui_component::table::{Column, ColumnSort, Table, TableDelegate, TableEvent, TableState};
use gpui_component::{Icon, IconName, Root, Side, Sizable, Size};
use rox_dock::{Panel, PanelEvent, PanelInfo, PanelState, TabPanel};
use rox_panel_api::actions::{FocusSearch, JumpToPlaying, PickOrder, TypeAheadNext, TypeAheadPrev};
use rox_panel_api::library_wait::{self, LibraryWait};
use rox_panel_api::order::{
    GROUPS, OrderControl, Ordered, by_listens, group_label, group_lines, kind_group,
};
use rox_panel_api::spin::Spinner;
use rox_panel_api::toast::Toast;

use rox_core::{QUEUE_CAP, SHUFFLE_SEED};
use rox_library::cue::{Origin, TrackKey};
use rox_library::order::{Cut, Kind, Order, Units};
use rox_library::projection::{Projection, QUERY_FIELDS, QueryField};
use rox_library::text_tags::TextTag;
use rox_library::text_tags::names_of;
use rox_library::view::{self, CollapseState, Group, GroupName, Grouping, Row, View, ViewSpec};
use rox_services::backdrop::WindowBackdrop;
use rox_services::whole_pick;

use crate::assets::icons;
use crate::catalog::{LibraryEvent, Phase};
use crate::continuation;
use crate::design::{palette, tokens};
use crate::grid_core::HANDS_ON;
use crate::group_head::{
    self, ArtSide, HeadPiece, Headers, MOSAIC, TileFace, effective_head_lines,
};
use crate::panel::{
    self, AppState, PageBody, PanelChrome, Query, ResumeIdle, ScrubState, Section, Tone,
};
use crate::panel_settings;
use crate::query::search::{SearchBox, SearchEvent};
use crate::query::shared_query::{
    QueryFields, QueryFieldsMut, QueryFilter, QuerySource, SharedQueryEvent,
};
use crate::selection::SelectionEvent;
use crate::settings::ShuffleMode;
use crate::settings::ui as settings_ui;
use crate::thumbs::Thumb;
use crate::track_ui::track_cells;
use crate::track_ui::track_columns::{self, Choice, SourceMark};
use crate::track_ui::track_drag::{PlayDrag, PlayDragPreview};

const ART_ROUNDING_MAX: f32 = 24.;

const PAGE_ROWS: isize = 25;

const CHEVRON_W: f32 = 24.;

const TILE_CHEVRON_INSET: f32 = 4.;
const TILE_CHEVRON_BADGE: f32 = 20.;

const VIEW_DEBOUNCE: Duration = Duration::from_millis(100);

pub mod cells;
pub mod columns;
mod settings_pages;

use columns::*;
pub use columns::{LibraryConfig, builtin_presets};

fn group_quality(group: &Group, projection: &Projection) -> String {
    group_head::quality(
        group.codec_name(projection),
        group.min_kbps,
        group.max_kbps,
        group.bit_depth.unwrap_or(0),
        group.sample_rate_hz.unwrap_or(0),
    )
}

/// The catalog swaps the projection and order `Arc`s whole and never patches them,
/// so a pass in flight stays consistent.
struct ViewInputs {
    projection: Arc<Projection>,
    projection_gen: u64,
    order: Arc<Vec<u32>>,
    query: String,
    filter: rox_library::projection::FilterSet,
    similar: Option<(Arc<HashMap<i64, f32>>, bool)>,
    tracks: Order,
    groups: Option<Groups>,
}

/// The headings of a pass: the units the tracks gather into, the order of those, and how
/// many rows a heading takes.
struct Groups {
    units: Arc<Units>,
    order: Order,
    head_rows: u8,
    collapse: CollapseState,
}

fn compute_rows(inputs: &ViewInputs) -> View {
    let collapse = inputs.groups.as_ref().and_then(|groups| {
        (!groups.collapse.is_default()).then(|| {
            groups
                .collapse
                .keys(groups.units.kind(), &inputs.projection)
        })
    });
    let grouping = inputs.groups.as_ref().map(|groups| Grouping {
        units: &groups.units,
        order: &groups.order,
        head_rows: groups.head_rows,
        collapse: collapse.as_ref(),
    });

    view::view_with_order(
        &inputs.projection,
        inputs.order.clone(),
        &ViewSpec {
            query: &inputs.query,
            filter: &inputs.filter,
            similar: inputs.similar.as_ref().map(|(map, desc)| (&**map, *desc)),
            tracks: &inputs.tracks,
            grouping,
        },
    )
}

fn play_window(len: usize, pos: usize, cap: usize) -> Option<(Range<usize>, usize)> {
    if cap == 0 || pos >= len {
        return None;
    }

    let lo = pos.saturating_sub(cap / 2).min(len.saturating_sub(cap));
    let hi = (lo + cap).min(len);
    Some((lo..hi, pos - lo))
}

fn shuffle_seed(len: usize, pos: Option<usize>, count: usize) -> Vec<usize> {
    let head = pos.filter(|&pos| pos < len);
    let rest = (0..len).filter(|&i| Some(i) != head);
    let mut places = Vec::with_capacity(count + 1);
    places.extend(head);
    places.extend(rox_playback::engine::reservoir(rest, count));
    places
}

fn order_pos(view: &[Row], groups: &[Group], ix: usize) -> Option<usize> {
    if !matches!(view.get(ix)?, Row::Track(_)) {
        return None;
    }
    if groups.is_empty() {
        return Some(ix);
    }

    let mut tracks = 0;
    for i in (0..ix).rev() {
        match view[i] {
            Row::Track(_) => tracks += 1,
            Row::Head(g, _) => {
                let group = groups.get(g as usize)?;

                let base = if group.collapsed {
                    group.members.end
                } else {
                    group.members.start
                };
                return Some(base + tracks);
            }
            Row::Disc(_) => {}
        }
    }
    Some(tracks)
}

/// Each view row's group key, None for a track outside any group.
fn row_keys(view: &[Row], groups: &[Group]) -> Vec<Option<u64>> {
    let mut out = Vec::with_capacity(view.len());
    let (mut key, mut left) = (None, 0);
    for row in view {
        match *row {
            Row::Head(g, line) => {
                if line == 0 {
                    let group = groups.get(g as usize);
                    key = group.map(|group| group.key);
                    left = group.map_or(0, |group| if group.collapsed { 0 } else { group.tracks });
                }
                out.push(key);
            }
            Row::Disc(_) => out.push(key),
            Row::Track(_) if left > 0 => {
                left -= 1;
                out.push(key);
            }
            Row::Track(_) => {
                key = None;
                out.push(None);
            }
        }
    }
    out
}

/// The group key of the track row at `ix`.
fn key_at(view: &[Row], groups: &[Group], ix: usize) -> Option<u64> {
    let mut tracks = 0;
    for i in (0..ix).rev() {
        match view[i] {
            Row::Track(_) => tracks += 1,
            Row::Head(g, _) => {
                let group = groups.get(g as usize)?;
                return (!group.collapsed && tracks < group.tracks).then_some(group.key);
            }
            Row::Disc(_) => {}
        }
    }
    None
}

/// The row showing track `id` inside the group keyed `key`.
/// The album artist a group stands for. Its key names one only in groups built by artist. For a
/// moment after Group By changes the groups are still the old kind's, and an album's key is a
/// hash that indexes nothing.
fn group_artist(projection: &Projection, group: &Group, own: &str) -> String {
    match projection.album_artists.name(group.key as usize) {
        "" => own.to_string(),
        name => name.to_string(),
    }
}

fn placed_index(view: &[Row], groups: &[Group], db_id: &[i64], id: i64, key: u64) -> Option<usize> {
    let g = groups.iter().position(|group| group.key == key)?;
    let group = &groups[g];
    if group.collapsed {
        return None;
    }

    let head = view.iter().position(|row| *row == Row::Head(g as u32, 0))?;
    view[head..]
        .iter()
        .enumerate()
        .filter_map(|(at, row)| match *row {
            Row::Track(r) => Some((head + at, r)),
            _ => None,
        })
        .take(group.tracks as usize)
        .find(|&(_, r)| db_id.get(r as usize) == Some(&id))
        .map(|(ix, _)| ix)
}

/// Where a kept selection lands when a track can sit in several groups: a track is picked
/// again in the groups it was picked in, and only one that left all of them falls back to its
/// first place. Returns the rows and the ids they cover.
fn placed_picks(
    view: &[Row],
    groups: &[Group],
    order: &[u32],
    db_id: &[i64],
    ids: &HashSet<i64>,
    placed: &HashSet<(i64, u64)>,
) -> (HashSet<usize>, HashSet<i64>) {
    let id_of = |row: u32| db_id[row as usize];
    let keys = row_keys(view, groups);
    let mut selected = HashSet::new();
    let mut landed = HashSet::new();
    for (ix, row) in view.iter().enumerate() {
        match *row {
            Row::Track(row) => {
                let id = id_of(row);
                if keys[ix].is_some_and(|key| placed.contains(&(id, key))) {
                    selected.insert(ix);
                    landed.insert(id);
                }
            }
            Row::Head(g, 0) => {
                let Some(group) = groups.get(g as usize).filter(|group| group.collapsed) else {
                    continue;
                };
                let members = order.get(group.members.clone()).unwrap_or(&[]);
                let all = members
                    .iter()
                    .all(|&row| placed.contains(&(id_of(row), group.key)));
                if !members.is_empty() && all {
                    selected.insert(ix);
                    landed.extend(members.iter().map(|&row| id_of(row)));
                }
            }
            _ => {}
        }
    }

    // A tag edit can move a track out of every group it was picked in.
    for (ix, row) in view.iter().enumerate() {
        if let Row::Track(row) = *row {
            let id = id_of(row);
            if ids.contains(&id) && landed.insert(id) {
                selected.insert(ix);
            }
        }
    }
    (selected, landed)
}

/// Keeps each id's first place, for a view where a track sits in several groups.
fn first_places(ids: Vec<i64>) -> Vec<i64> {
    let mut seen = HashSet::new();
    ids.into_iter().filter(|id| seen.insert(*id)).collect()
}

/// Drops repeats from a play window, keeping the clicked copy at `start` and the first place
/// of every other id. Returns the window and where the clicked track now sits.
fn window_once(ids: Vec<i64>, start: usize) -> (Vec<i64>, usize) {
    let clicked = ids.get(start).copied();
    let mut seen: HashSet<i64> = clicked.into_iter().collect();
    let mut out = Vec::with_capacity(ids.len());
    let mut at = 0;
    for (i, id) in ids.into_iter().enumerate() {
        if i == start {
            at = out.len();
            out.push(id);
        } else if seen.insert(id) {
            out.push(id);
        }
    }
    (out, at)
}

#[derive(Clone, Copy)]
enum Mark {
    Track(i64),
    Group(u64),
    /// A track in one of its groups, for a view where it sits in several.
    Placed(i64, u64),
}

struct Kept {
    ids: HashSet<i64>,
    placed: HashSet<(i64, u64)>,
    cursor: Option<Mark>,
    anchor: Option<Mark>,
    top: Option<(usize, Mark)>,
}

fn install_view(
    table: &mut TableState<TrackTable>,
    generation: u64,
    projection_gen: u64,
    view: View,
    keep: bool,
    cx: &mut Context<TableState<TrackTable>>,
) -> bool {
    if table.delegate().view_gen != generation {
        return false;
    }

    if projection_gen != table.delegate().state.library.read(cx).projection_gen() {
        return false;
    }

    let kept = if keep {
        let top = table.visible_range().rows().start;
        table.delegate().kept(projection_gen, top, cx)
    } else {
        None
    };

    let delegate = table.delegate_mut();
    delegate.view = view.rows;
    delegate.groups = view.groups;
    delegate.order = view.order;
    delegate.collapsible = view.collapsible;
    delegate.repeats = view.repeats;
    if delegate.view_projection != projection_gen {
        delegate.source_marks.clear();
        delegate.cover_paths.clear();
    }
    delegate.view_projection = projection_gen;
    delegate.locate_playing(cx);

    let scroll_to = match kept {
        Some(kept) => delegate.restore(kept, cx),
        None => {
            delegate.selected.clear();
            delegate.sel_gen += 1;
            delegate.anchor = None;
            delegate.cursor = None;
            None
        }
    };
    if let Some(row) = scroll_to {
        table
            .vertical_scroll_handle
            .scroll_to_item_strict(row, ScrollStrategy::Top);
    }

    table.clear_selection(cx);
    cx.notify();
    true
}

struct TrackTable {
    state: AppState,
    panel: WeakEntity<LibraryPanel>,
    view: Arc<Vec<Row>>,
    groups: Vec<Group>,
    order: Arc<Vec<u32>>,
    collapsible: bool,
    repeats: bool,
    collapsed: BTreeMap<Kind, CollapseState>,
    headers: Headers,
    group_by: Kind,
    group_search_results: bool,
    /// The order of the tracks, and of the groups under each grouping.
    orders: BTreeMap<Kind, Order>,
    /// The sort by likeness to the playing track, when it's on: `true` with the most alike
    /// first.
    similar_desc: Option<bool>,
    /// Whether the list shows a search's hits.
    searching: bool,
    row_height: f32,
    row_spacing: f32,
    head_height: f32,
    head_text: f32,
    art_rounding: f32,
    art_side: ArtSide,
    art_margin: f32,
    header_gap_above: f32,
    header_gap_below: f32,
    header_art: bool,
    portrait_circle: bool,
    genre_face: TileFace,
    header_flush: bool,
    head_lines: Vec<Vec<HeadPiece>>,
    compact_plays: bool,
    source_icon: bool,
    selected: HashSet<usize>,
    anchor: Option<usize>,
    cursor: Option<usize>,
    columns: Vec<Column>,
    labels: HashMap<String, String>,
    /// The own widths of the columns that fill, by key. Their drawn widths add a share of the
    /// room the columns leave.
    fill: HashMap<String, f32>,
    sort_on_click: bool,
    columns_wording: usize,
    playing_id: Option<i64>,
    playing_row: Option<usize>,
    playing_hidden: Option<u32>,
    opening_id: Option<i64>,
    opening_row: Option<usize>,
    favourites: HashSet<i64>,
    similar: Arc<HashMap<i64, f32>>,
    similar_anchor: Option<(i64, String)>,
    cover_paths: HashMap<i64, Option<PathBuf>>,
    source_marks: HashMap<String, SourceMark>,
    drag_keys: HashMap<i64, Option<TrackKey>>,
    sel_gen: u64,
    view_gen: u64,
    /// A rebuild renumbers every row before the matching view pass lands, so a read past a
    /// shrunk projection panics. Every view row read goes through [`TrackTable::projection`].
    view_projection: u64,
    added_now: i64,
    added_now_at: Instant,
    drag_set: Option<DragSet>,
    wait: Entity<LibraryWait>,
}

type DragSet = (u64, Arc<[TrackKey]>, Arc<[i64]>);

impl TrackTable {
    /// Schedules the pass instead of refreshing through the panel, which would re-enter the
    /// table mid-update.
    fn apply_sort(
        &mut self,
        col_ix: usize,
        sort: ColumnSort,
        _window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) {
        let (query, filter) = self
            .panel
            .upgrade()
            .map(|panel| {
                let panel = panel.read(cx);
                (panel.effective_query(cx), panel.effective_filter(cx))
            })
            .unwrap_or_default();
        self.searching = !query.is_empty();

        let column = self.columns[col_ix].key.clone();
        self.click_sort(&column, sort);

        self.view_gen += 1;
        let generation = self.view_gen;
        let Some(inputs) = self.view_inputs(&query, &filter, cx) else {
            return;
        };
        let projection_gen = inputs.projection_gen;
        let panel = self.panel.clone();
        cx.spawn(async move |table, cx| {
            // The table widget gives the clicked header its arrow and clears every other.
            // Two orders can show an arrow each, so the headers are redrawn from the columns.
            table.update(cx, |table, cx| table.refresh(cx)).ok();

            let view = cx
                .background_executor()
                .spawn(async move { compute_rows(&inputs) })
                .await;
            let installed = table
                .update(cx, |table, cx| {
                    install_view(table, generation, projection_gen, view, false, cx)
                })
                .unwrap_or(false);

            if installed {
                panel
                    .update(cx, |panel, cx| panel.on_view_installed(cx))
                    .ok();
            }
        })
        .detach();
        cx.notify();
    }

    /// What the headings gather by, with the headings on.
    fn group(&self) -> Option<Kind> {
        columns::grouping(self.headers, self.group_by)
    }

    /// What the list is gathered by as it shows.
    fn shown_group(&self) -> Option<Kind> {
        columns::shown_grouping(
            self.group(),
            self.searching,
            self.group_search_results,
            self.similar_desc.is_some(),
        )
    }

    /// The kind whose orders the sort list holds: the groups' while the list shows groups,
    /// the tracks' otherwise.
    fn listed(&self) -> Kind {
        self.shown_group().unwrap_or(Kind::Track)
    }

    fn order_of(&self, kind: Kind) -> Order {
        self.orders.get(&kind).cloned().unwrap_or_default()
    }

    /// Keeps `order` for `kind`. Base order keeps nothing.
    fn keep_order(&mut self, kind: Kind, order: Order) {
        if order.is_base() {
            self.orders.remove(&kind);
        } else {
            self.orders.insert(kind, order);
        }
    }

    /// Keeps `order` for `kind` and sorts by it, which ends a sort by likeness.
    fn set_order(&mut self, kind: Kind, order: Order) {
        self.keep_order(kind, order);
        self.similar_desc = None;
        self.mark_sorts();
    }

    /// A click on a column's header, `sort` being the state the click turns the column to.
    fn click_sort(&mut self, column: &str, sort: ColumnSort) {
        let descending = match sort {
            ColumnSort::Ascending => Some(false),

            ColumnSort::Descending => Some(true),

            ColumnSort::Default => None,
        };

        if column == "similar" {
            self.similar_desc = descending;
            self.mark_sorts();
            return;
        }
        let Some(key) = sort_key(column) else {
            return;
        };

        // The sort by likeness ends first: with it on the list shows no groups, and the
        // click is on the list it leaves behind.
        self.similar_desc = None;
        let (kind, key) = columns::click_target(self.shown_group(), key);
        let order = descending.map_or_else(Order::default, |descending| Order::by(key, descending));
        self.set_order(kind, order);
    }

    /// Drops the sort a column's arrow stands for, when it shows one and no other column
    /// shows the same.
    fn forget_sort(&mut self, column: &str) -> bool {
        if self.column_sort(column) == ColumnSort::Default {
            return false;
        }

        let group = self.shown_group();
        let target = |column: &str| sort_key(column).map(|key| columns::click_target(group, key));
        let own = target(column);
        let shared = own.is_some()
            && self
                .columns
                .iter()
                .any(|other| other.key.as_ref() != column && target(&other.key) == own);
        if shared {
            return false;
        }

        self.click_sort(column, ColumnSort::Default);
        true
    }

    fn column_sort(&self, column: &str) -> ColumnSort {
        columns::column_sort(column, self.shown_group(), &self.orders, self.similar_desc)
    }

    fn mark_sorts(&mut self) {
        let group = self.shown_group();
        let (orders, similar) = (&self.orders, self.similar_desc);

        columns::mark_sorts(&mut self.columns, |column| {
            columns::column_sort(column, group, orders, similar)
        });
    }

    /// Whether any order the list runs reads a play count or a listen's time.
    fn sorts_by_listens(&self) -> bool {
        let tracks = self.orders.get(&Kind::Track);
        let groups = self.shown_group().and_then(|kind| self.orders.get(&kind));

        self.similar_desc.is_none() && tracks.into_iter().chain(groups).any(by_listens)
    }

    fn reword_columns(&mut self) {
        let wording = rox_i18n::wording();
        if self.columns_wording == wording {
            return;
        }
        self.columns_wording = wording;
        columns::reword(&mut self.columns, &self.labels);
    }

    fn added_now(&mut self) -> i64 {
        if self.added_now_at.elapsed() >= Duration::from_secs(30) {
            self.added_now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(self.added_now);
            self.added_now_at = Instant::now();
        }
        self.added_now
    }

    fn projection<'a>(&self, cx: &'a App) -> Option<&'a Arc<Projection>> {
        let library = self.state.library.read(cx);
        if library.projection_gen() != self.view_projection {
            return None;
        }

        library.projection()
    }

    fn track_at(&self, ix: usize) -> Option<u32> {
        match self.view.get(ix) {
            Some(&Row::Track(row)) => Some(row),
            _ => None,
        }
    }

    fn similar_item(&self, row_ix: usize, cx: &App) -> Option<PopupMenuItem> {
        let row = self.track_at(row_ix)?;
        let projection = self.projection(cx)?;
        let id = *projection.db_id.get(row as usize)?;
        let title = projection.resolve(row).title.to_string();

        let library = self.state.library.read(cx);
        let key = library.keys_for(&[id]).ok()?.into_iter().next()?;
        let answers = match key.origin() {
            Origin::Plugin => rox_services::plugins::has_radio(&key.source),
            _ => {
                let acoustic = rox_services::acoustic::acoustic_source();
                crate::settings::similarity_ready() && library.described(id, acoustic.id())
            }
        };
        if !answers {
            return None;
        }

        let panel = self.panel.clone();
        Some(
            PopupMenuItem::new(rox_i18n::t!("library-play-similar"))
                .icon(Icon::default().path(icons::RADIO))
                .on_click(move |_, window, cx| {
                    let Some(panel) = panel.upgrade() else {
                        return;
                    };
                    let (title, origin) = (title.clone(), window.window_handle());
                    panel.update(cx, |panel, cx| panel.play_similar(id, title, origin, cx));
                }),
        )
    }

    fn drag_payload(&mut self, ix: usize, cx: &App) -> Option<PlayDrag> {
        let projection = self.projection(cx).cloned()?;
        let title = self
            .track_at(ix)
            .map(|row| projection.resolve(row).title.to_string())
            .unwrap_or_default();
        let (keys, ids): (Arc<[TrackKey]>, Arc<[i64]>) = if self.selected.len() > 1
            && self.selected.contains(&ix)
        {
            if self.drag_set.as_ref().map(|(generation, ..)| *generation) != Some(self.sel_gen) {
                let rows = self.selected_rows();
                let (set, ids) = self.resolve_drag_keys(&rows, &projection, cx);
                self.drag_set = Some((self.sel_gen, set.into(), ids.into()));
            }
            self.drag_set
                .as_ref()
                .map(|(_, set, ids)| (set.clone(), ids.clone()))?
        } else {
            let rows: Vec<u32> = self.track_at(ix).into_iter().collect();
            let (set, ids) = self.resolve_drag_keys(&rows, &projection, cx);
            (set.into(), ids.into())
        };
        if keys.is_empty() {
            return None;
        }
        Some(PlayDrag {
            keys,
            ids,
            title: title.into(),
        })
    }

    fn resolve_drag_keys(
        &mut self,
        rows: &[u32],
        projection: &Projection,
        cx: &App,
    ) -> (Vec<TrackKey>, Vec<i64>) {
        let ids: Vec<i64> = rows
            .iter()
            .map(|&row| projection.db_id[row as usize])
            .collect();
        let mut keys = Vec::with_capacity(ids.len());
        for &id in &ids {
            let key = match self.drag_keys.get(&id) {
                Some(key) => key.clone(),
                None => {
                    let key = self
                        .state
                        .library
                        .read(cx)
                        .keys_for(&[id])
                        .ok()
                        .and_then(|mut keys| keys.pop());
                    self.drag_keys.insert(id, key.clone());
                    key
                }
            };
            if let Some(key) = key {
                keys.push(key);
            }
        }

        (keys, ids)
    }

    fn stop_at(&self, ix: usize) -> Option<usize> {
        match self.view.get(ix)? {
            Row::Track(_) => Some(ix),
            Row::Head(_, line) => Some(ix - *line as usize),
            Row::Disc(_) => None,
        }
    }

    fn snap_to_stop(&self, ix: usize, forward: bool) -> Option<usize> {
        let len = self.view.len();
        if len == 0 {
            return None;
        }
        let ix = ix.min(len - 1);
        let stop = |i: usize| matches!(self.view[i], Row::Track(_) | Row::Head(_, 0));
        let ahead = || (ix..len).find(|&i| stop(i));
        let behind = || (0..=ix).rev().find(|&i| stop(i));
        if forward {
            ahead().or_else(behind)
        } else {
            behind().or_else(ahead)
        }
    }

    fn head_group(&self, ix: usize) -> Option<u32> {
        match self.view.get(ix) {
            Some(&Row::Head(g, _)) => Some(g),
            _ => None,
        }
    }

    fn is_collapsed_head(&self, ix: usize) -> bool {
        self.head_group(ix)
            .and_then(|g| self.groups.get(g as usize))
            .is_some_and(|group| group.collapsed)
    }

    fn selectable(&self, ix: usize) -> bool {
        match self.view.get(ix) {
            Some(Row::Track(_)) => true,
            Some(Row::Head(_, 0)) => self.is_collapsed_head(ix),
            _ => false,
        }
    }

    fn rows_at(&self, ix: usize) -> &[u32] {
        match self.view.get(ix) {
            Some(Row::Track(row)) => std::slice::from_ref(row),
            Some(&Row::Head(g, _)) => match self.groups.get(g as usize) {
                Some(group) if group.collapsed => self.group_members(g),
                _ => &[],
            },
            _ => &[],
        }
    }

    fn group_members(&self, g: u32) -> &[u32] {
        self.groups
            .get(g as usize)
            .and_then(|group| self.order.get(group.members.clone()))
            .unwrap_or(&[])
    }

    fn selected_rows(&self) -> Vec<u32> {
        let mut ixs: Vec<usize> = self.selected.iter().copied().collect();
        ixs.sort_unstable();
        let mut rows: Vec<u32> = ixs
            .into_iter()
            .flat_map(|ix| self.rows_at(ix).iter().copied())
            .collect();

        if self.repeats {
            let mut seen = HashSet::new();
            rows.retain(|&row| seen.insert(row));
        }
        rows
    }

    /// Whether the row at `ix` shows the track `id`, the one marked at `row` in a view where
    /// every track has one place.
    fn shows(&self, ix: usize, row: Option<usize>, id: Option<i64>, cx: &App) -> bool {
        if !self.repeats {
            return row == Some(ix);
        }

        let shown = self
            .track_at(ix)
            .and_then(|row| self.projection(cx)?.db_id.get(row as usize).copied());
        id.is_some() && shown == id
    }

    fn head_name(&self, g: u32, cx: &App) -> Option<String> {
        let group = self.groups.get(g as usize)?;
        match view::group_name(self.group_by, self.projection(cx)?, group.key) {
            GroupName::Album(_, album) => Some(album),

            // The key of a group with no year.
            GroupName::Name(_)
                if group.key == 0 && matches!(self.group_by, Kind::Year | Kind::OriginalYear) =>
            {
                None
            }

            GroupName::Name(name) => Some(name),
        }
    }

    fn ids_of(&self, rows: &[u32], cx: &App) -> Vec<i64> {
        let Some(projection) = self.projection(cx) else {
            return Vec::new();
        };

        rows.iter()
            .filter_map(|&row| projection.db_id.get(row as usize).copied())
            .collect()
    }

    fn order_pos(&self, ix: usize) -> Option<usize> {
        order_pos(&self.view, &self.groups, ix)
    }

    fn group_track_rows(&self, ix: usize) -> Option<Vec<usize>> {
        let g = self.head_group(ix)?;
        if self.is_collapsed_head(ix) {
            return Some(self.stop_at(ix).into_iter().collect());
        }

        let rows = (ix + 1..self.view.len())
            .take_while(|&i| !matches!(self.view.get(i), Some(&Row::Head(h, _)) if h != g))
            .filter(|&i| self.track_at(i).is_some())
            .collect();
        Some(rows)
    }

    fn head_index(&self, g: u32) -> Option<usize> {
        self.view.iter().position(|row| *row == Row::Head(g, 0))
    }

    fn hidden_group(&self, id: i64, projection: &Projection) -> Option<u32> {
        if !self.groups.iter().any(|group| group.collapsed) {
            return None;
        }

        let pos = self
            .order
            .iter()
            .position(|&row| projection.db_id[row as usize] == id)?;
        let g = self
            .groups
            .partition_point(|group| group.members.end <= pos);
        self.groups
            .get(g)
            .filter(|group| group.collapsed && group.members.contains(&pos))
            .map(|_| g as u32)
    }

    fn mark_at(&self, ix: usize, projection: &Projection) -> Option<Mark> {
        match *self.view.get(ix)? {
            Row::Track(row) if self.repeats => {
                let id = projection.db_id[row as usize];
                Some(match key_at(&self.view, &self.groups, ix) {
                    Some(key) => Mark::Placed(id, key),
                    None => Mark::Track(id),
                })
            }
            Row::Track(row) => Some(Mark::Track(projection.db_id[row as usize])),
            Row::Head(g, _) => Some(Mark::Group(self.groups.get(g as usize)?.key)),
            Row::Disc(_) => None,
        }
    }

    fn index_of(&self, mark: Mark, projection: &Projection) -> Option<usize> {
        match mark {
            Mark::Group(key) => {
                let g = self.groups.iter().position(|group| group.key == key)?;
                self.head_index(g as u32)
            }
            Mark::Track(id) => self
                .view
                .iter()
                .position(|&row| matches!(row, Row::Track(r) if projection.db_id[r as usize] == id))
                .or_else(|| self.head_index(self.hidden_group(id, projection)?)),
            Mark::Placed(id, key) => {
                placed_index(&self.view, &self.groups, &projection.db_id, id, key)
                    .or_else(|| self.index_of(Mark::Track(id), projection))
            }
        }
    }

    fn kept(&self, projection_gen: u64, top: usize, cx: &App) -> Option<Kept> {
        let projection = self.projection(cx)?;

        let same_build = self.view_projection == projection_gen;
        let mark = |ix: usize| {
            self.mark_at(ix, projection)
                .filter(|mark| same_build || matches!(mark, Mark::Track(_) | Mark::Placed(..)))
        };
        let top =
            (top..self.view.len().min(top + 2)).find_map(|ix| mark(ix).map(|mark| (ix, mark)));
        let placed = if self.repeats {
            let keys = row_keys(&self.view, &self.groups);
            self.selected
                .iter()
                .flat_map(|&ix| {
                    let key = match self.view.get(ix) {
                        Some(&Row::Head(g, _)) => self.groups.get(g as usize).map(|g| g.key),
                        _ => keys.get(ix).copied().flatten(),
                    };
                    key.into_iter().flat_map(move |key| {
                        let rows = self.rows_at(ix).iter();
                        rows.map(move |&row| (projection.db_id[row as usize], key))
                    })
                })
                .collect()
        } else {
            HashSet::new()
        };

        Some(Kept {
            ids: self
                .selected_rows()
                .into_iter()
                .map(|row| projection.db_id[row as usize])
                .collect(),
            placed,
            cursor: self.cursor.and_then(mark),
            anchor: self.anchor.and_then(mark),
            top,
        })
    }

    fn restore(&mut self, kept: Kept, cx: &mut App) -> Option<usize> {
        let projection = self.projection(cx)?.clone();
        let mut selected = HashSet::new();
        let mut covered = 0;
        if self.repeats {
            let (picked, landed) = placed_picks(
                &self.view,
                &self.groups,
                &self.order,
                &projection.db_id,
                &kept.ids,
                &kept.placed,
            );
            selected = picked;
            covered = landed.len();
        } else if !kept.ids.is_empty() {
            let picked = |row: u32| kept.ids.contains(&projection.db_id[row as usize]);
            for (ix, row) in self.view.iter().enumerate() {
                match *row {
                    Row::Track(row) if picked(row) => {
                        selected.insert(ix);
                        covered += 1;
                    }
                    Row::Head(g, 0) if self.is_collapsed_head(ix) => {
                        let members = self.group_members(g);
                        if !members.is_empty() && members.iter().all(|&row| picked(row)) {
                            selected.insert(ix);
                            covered += members.len();
                        }
                    }
                    _ => {}
                }
            }
        }

        self.selected = selected;
        self.sel_gen += 1;
        self.cursor = kept
            .cursor
            .and_then(|mark| self.index_of(mark, &projection));
        self.anchor = kept
            .anchor
            .and_then(|mark| self.index_of(mark, &projection))
            .or(self.cursor);

        if covered != kept.ids.len() {
            self.publish_selection(cx);
        }

        let (was, mark) = kept.top?;
        self.index_of(mark, &projection).filter(|&now| now != was)
    }

    fn line_px(&self) -> gpui::Pixels {
        px(self.head_height) * palette::row_scale()
    }

    fn gap_above_px(&self) -> gpui::Pixels {
        px(self.header_gap_above) * palette::row_scale()
    }

    fn gap_below_px(&self) -> gpui::Pixels {
        px(self.header_gap_below) * palette::row_scale()
    }

    fn art_margin_px(&self) -> gpui::Pixels {
        px(self.art_margin) * palette::row_scale()
    }

    fn row_font_scale(&self) -> f32 {
        (self.row_height / ROW_HEIGHT_STOCK).clamp(0.8, 1.8)
    }

    fn head_font_scale(&self) -> f32 {
        self.head_text / HEAD_TEXT_STOCK
    }

    fn head_rows(&self) -> u8 {
        self.head_lines.len().clamp(1, u8::MAX as usize) as u8
    }

    fn tile_side(&self) -> gpui::Pixels {
        let side = self.line_px() * self.head_lines.len() as f32 - self.art_margin_px() * 2.;
        if side < px(0.) { px(0.) } else { side }
    }

    fn circled(&self) -> bool {
        self.group_by == Kind::Artist && self.portrait_circle
    }

    fn tile_rounding(&self) -> f32 {
        if self.circled() {
            f32::from(self.tile_side()) / 2.
        } else {
            self.art_rounding
        }
    }

    fn head_look(&self) -> group_head::HeadLook {
        group_head::HeadLook {
            tile_side: self.tile_side(),
            show_art: self.header_art,
            show_year: true,
            show_details: true,
            line_px: self.line_px(),
            art_side: self.art_side,
            art_margin: self.art_margin_px(),
            art_rounding: if self.circled() {
                f32::from(self.line_px() - tokens::SPACE_XS * 2.) / 2.
            } else {
                self.art_rounding
            },
            font_scale: self.head_font_scale(),
            album_leads: group_head::album_leads(self.head_lines.iter().map(Vec::as_slice)),
        }
    }

    fn group_tile(
        &mut self,
        g: u32,
        lift: gpui::Pixels,
        cx: &mut Context<TableState<Self>>,
    ) -> AnyElement {
        if self.group_by == Kind::Genre {
            let paths = if self.genre_face.is_card() {
                Vec::new()
            } else {
                self.group_art_paths(g, cx)
            };
            let thumbs: Vec<Thumb> = paths
                .iter()
                .map(|path| {
                    self.state
                        .thumbs
                        .update(cx, |thumbs, cx| thumbs.get(path, cx))
                })
                .collect();
            let name = {
                let projection = self.projection(cx);
                self.groups
                    .get(g as usize)
                    .zip(projection)
                    .map(|(group, projection)| projection.resolve(group.first).genre.to_string())
                    .unwrap_or_default()
            };
            return group_head::genre_tile(
                self.genre_face,
                &thumbs,
                &name,
                self.tile_side(),
                self.art_rounding,
                lift,
                self.art_side,
                self.art_margin_px(),
            );
        }
        if self.group_by == Kind::Composer {
            let thumbs: Vec<Thumb> = self
                .group_art_paths(g, cx)
                .iter()
                .map(|path| {
                    self.state
                        .thumbs
                        .update(cx, |thumbs, cx| thumbs.get(path, cx))
                })
                .collect();
            return group_head::mosaic_tile(
                &thumbs,
                self.tile_side(),
                self.tile_rounding(),
                lift,
                self.art_side,
                self.art_margin_px(),
            );
        }
        let thumb = self.group_thumb(g, cx);
        group_head::tile(
            thumb,
            self.tile_side(),
            self.tile_rounding(),
            lift,
            self.art_side,
            self.art_margin_px(),
        )
    }

    fn group_thumb(&mut self, g: u32, cx: &mut Context<TableState<Self>>) -> Thumb {
        if let Some(portrait) = self.group_portrait(g, cx) {
            return portrait;
        }
        let paths = self.group_art_paths(g, cx);
        match paths.first() {
            Some(path) => self
                .state
                .thumbs
                .update(cx, |thumbs, cx| thumbs.get(path, cx)),
            None => Thumb::Missing,
        }
    }

    fn group_portrait(&mut self, g: u32, cx: &mut Context<TableState<Self>>) -> Option<Thumb> {
        if self.group_by != Kind::Artist {
            return None;
        }
        let name = {
            let projection = self.projection(cx)?;
            let group = self.groups.get(g as usize)?;
            let v = projection.resolve(group.first);
            if v.album_artist.is_empty() {
                v.artist.to_string()
            } else {
                group_artist(projection, group, v.album_artist)
            }
        };
        self.state
            .portraits
            .update(cx, |portraits, cx| portraits.get(&name, cx))
            .map(Thumb::Ready)
    }

    fn group_art_paths(&mut self, g: u32, cx: &mut Context<TableState<Self>>) -> Vec<PathBuf> {
        if let Some(paths) = self
            .groups
            .get(g as usize)
            .and_then(|group| group.art.clone())
        {
            return paths;
        }
        let paths = {
            let projection = self.projection(cx);
            let ids: Vec<i64> = self
                .groups
                .get(g as usize)
                .zip(projection)
                .map(|(group, projection)| {
                    let v = projection.resolve(group.first);
                    match self.group_by {
                        Kind::Album if v.wears_art(group.members.len()) => {
                            vec![projection.db_id[group.first as usize]]
                        }
                        Kind::Artist if !v.album_artist.is_empty() => {
                            vec![projection.db_id[group.first as usize]]
                        }
                        Kind::Genre if !v.genre.is_empty() => self.mosaic_ids(g, projection),
                        Kind::Composer => self.mosaic_ids(g, projection),
                        _ => Vec::new(),
                    }
                })
                .unwrap_or_default();
            self.state
                .library
                .read(cx)
                .paths_for(&ids)
                .unwrap_or_default()
        };
        if let Some(group) = self.groups.get_mut(g as usize) {
            group.art = Some(paths.clone());
        }
        paths
    }

    fn mosaic_ids(&self, g: u32, projection: &Projection) -> Vec<i64> {
        let mut seen = HashSet::new();
        let mut ids = Vec::new();
        for &r in self.group_members(g) {
            if projection.resolve(r).album.is_empty() {
                continue;
            }
            if seen.insert(projection.album[r as usize]) {
                ids.push(projection.db_id[r as usize]);
                if ids.len() == MOSAIC {
                    break;
                }
            }
        }
        ids
    }

    fn render_head_row(
        &mut self,
        row_ix: usize,
        g: u32,
        line: u8,
        cx: &mut Context<TableState<Self>>,
    ) -> Stateful<Div> {
        let expanded = self.headers == Headers::Expanded;
        let by_album = self.group_by == Kind::Album;
        let with_art = !matches!(self.group_by, Kind::Year | Kind::OriginalYear);
        let has_tile = expanded && with_art && self.header_art;
        let lines = self.head_lines.len().max(1);
        let first = line == 0;
        let last = line as usize + 1 >= lines;
        let line_px = self.line_px();
        let gap_above = if first { self.gap_above_px() } else { px(0.) };
        let gap_below = if last { self.gap_below_px() } else { px(0.) };

        let lift = if first {
            -self.gap_above_px()
        } else {
            line_px * line as f32
        };
        let tile = has_tile.then(|| self.group_tile(g, lift, cx));

        let inline_art = with_art && self.head_lines.iter().any(|l| l.contains(&HeadPiece::Art));
        let mut head = match (self.groups.get(g as usize), self.projection(cx)) {
            (Some(group), Some(projection)) => {
                let v = projection.resolve(group.first);
                let name = match self.group_by {
                    // A track by several is under each, so its own tag can't name the group.
                    Kind::Artist if !v.album_artist.is_empty() => {
                        group_artist(projection, group, v.album_artist)
                    }
                    Kind::Album | Kind::Artist => {
                        if v.album_artist.is_empty() {
                            v.artist.to_string()
                        } else {
                            v.album_artist.to_string()
                        }
                    }
                    Kind::Genre => v.genre.to_string(),
                    Kind::Year => {
                        if v.year == 0 {
                            String::new()
                        } else {
                            v.year.to_string()
                        }
                    }
                    Kind::OriginalYear => match projection.original_or_own(group.first as usize) {
                        date if date.year == 0 => String::new(),
                        date => date.year.to_string(),
                    },
                    Kind::Composer | rox_library::text_kinds!() => {
                        match view::group_name(self.group_by, projection, group.key) {
                            GroupName::Name(name) => name,

                            GroupName::Album(..) => String::new(),
                        }
                    }
                    Kind::Track | Kind::Extra(_) => String::new(),
                };

                let name_reading = match self.group_by {
                    Kind::Artist if !v.album_artist.is_empty() => {
                        projection.album_artists.sort_name(group.key as usize)
                    }
                    Kind::Album | Kind::Artist => {
                        if v.album_artist.is_empty() {
                            v.artist_sort
                        } else {
                            v.album_artist_sort
                        }
                    }
                    Kind::Genre
                    | Kind::Year
                    | Kind::OriginalYear
                    | Kind::Composer
                    | rox_library::text_kinds!()
                    | Kind::Extra(_)
                    | Kind::Track => "",
                };
                group_head::GroupHead {
                    name: SharedString::from(name),
                    name_reading: SharedString::from(name_reading.to_string()),
                    album: if by_album {
                        SharedString::from(v.album.to_string())
                    } else {
                        SharedString::default()
                    },
                    album_reading: if by_album {
                        SharedString::from(v.album_sort.to_string())
                    } else {
                        SharedString::default()
                    },
                    year: if by_album { v.year } else { 0 },
                    genre: if by_album {
                        SharedString::from(v.genre.to_string())
                    } else {
                        SharedString::default()
                    },
                    quality: if by_album {
                        SharedString::from(group_quality(group, projection))
                    } else {
                        SharedString::default()
                    },
                    tracks: group.tracks,
                    total_ms: group.total_ms,
                    tiled: with_art,
                    thumb: None,
                }
            }
            _ => group_head::GroupHead {
                tiled: with_art,
                ..Default::default()
            },
        };
        if inline_art {
            head.thumb = Some(self.group_thumb(g, cx));
        }
        let look = self.head_look();
        let bg = if self.header_flush {
            palette::bg_root()
        } else {
            palette::bg_header()
        };

        let tinted = bg != palette::bg_root();

        let strip = self
            .head_lines
            .get(line as usize)
            .map(|pieces| group_head::line_content(pieces, &head, &look, expanded));

        let picked = self.selected.contains(&(row_ix - line as usize));

        let chevron_w =
            (self.collapsible && !has_tile).then(|| px(CHEVRON_W) * palette::row_scale());
        let chevron: Option<AnyElement> = if !self.collapsible {
            None
        } else if has_tile {
            Some(self.tile_chevron(g, row_ix, lift).into_any_element())
        } else {
            chevron_w.filter(|_| first).map(|w| {
                self.chevron(g, row_ix, w, gap_above, line_px)
                    .into_any_element()
            })
        };
        div()
            .id(("row", row_ix))
            .cursor_pointer()
            .when(!last, |d| d.border_color(gpui::transparent_black()))
            .map(|d| {
                if !tinted {
                    d
                } else if gap_above <= px(0.) && gap_below <= px(0.) {
                    d.bg(bg)
                } else {
                    d.child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .top(gap_above)
                            .h(line_px)
                            .bg(bg),
                    )
                }
            })
            .when(picked, |d| {
                d.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(gap_above)
                        .h(line_px)
                        .bg(palette::alpha(palette::accent(), 0x26)),
                )
            })
            .when_some(tile, |d, tile| d.child(tile))
            .when_some(strip, |d, strip| {
                d.child(
                    div()
                        .absolute()
                        .map(|d| match chevron_w {
                            Some(w) => d.left(w).right_0(),
                            None => d.left_0().right_0(),
                        })
                        .top(gap_above)
                        .h(line_px)
                        .child(strip),
                )
            })
            .when_some(chevron, |d, chevron| d.child(chevron))
    }

    fn is_collapsed(&self, g: u32) -> bool {
        self.groups
            .get(g as usize)
            .is_some_and(|group| group.collapsed)
    }

    /// Stopped on the press: the row arms its click on the same press, and that click
    /// would select the group.
    fn fold_press(
        &self,
        g: u32,
    ) -> impl Fn(&gpui::MouseDownEvent, &mut Window, &mut App) + 'static {
        let panel = self.panel.clone();
        move |_, window, cx| {
            cx.stop_propagation();
            panel
                .update(cx, |panel, cx| {
                    window.focus(&panel.focus);
                    panel.set_group_collapsed(g, None, cx);
                })
                .ok();
        }
    }

    fn fold_icon(&self, g: u32) -> &'static str {
        if self.is_collapsed(g) {
            icons::CHEVRON_RIGHT
        } else {
            icons::CHEVRON_DOWN
        }
    }

    fn chevron(
        &self,
        g: u32,
        row_ix: usize,
        width: gpui::Pixels,
        top: gpui::Pixels,
        height: gpui::Pixels,
    ) -> Stateful<Div> {
        div()
            .id(("fold", row_ix))
            .absolute()
            .top(top)
            .left_0()
            .h(height)
            .w(width)
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .group("library-fold")
            .on_mouse_down(MouseButton::Left, self.fold_press(g))
            .child(
                svg()
                    .path(self.fold_icon(g))
                    .size(px(12.))
                    .flex_none()
                    .text_color(palette::text_muted())
                    .group_hover("library-fold", |s| s.text_color(palette::text())),
            )
    }

    fn tile_chevron(&self, g: u32, row_ix: usize, lift: gpui::Pixels) -> Stateful<Div> {
        let side = self.tile_side();
        let margin = self.art_margin_px();
        let inset = px(TILE_CHEVRON_INSET) * palette::row_scale();
        let badge = (px(TILE_CHEVRON_BADGE) * palette::row_scale()).min(side);
        div()
            .id(("fold", row_ix))
            .absolute()
            .top(margin - lift)
            .map(|d| match self.art_side {
                ArtSide::Left => d.left(margin),
                ArtSide::Right => d.right(margin),
            })
            .size(side)
            .cursor_pointer()
            .opacity(0.)
            .hover(|d| d.opacity(1.))
            .on_mouse_down(MouseButton::Left, self.fold_press(g))
            .child(
                div()
                    .absolute()
                    .top(inset)
                    .right(inset)
                    .size(badge)
                    .rounded_full()
                    .bg(palette::alpha(palette::bg_root_opaque(), 0xA6))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        svg()
                            .path(self.fold_icon(g))
                            .size(px(12.))
                            .flex_none()
                            .text_color(palette::text_bright()),
                    ),
            )
    }

    fn render_disc_row(&mut self, row_ix: usize, disc: u16) -> Stateful<Div> {
        div().id(("row", row_ix)).child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .flex_row()
                .items_center()
                .px(tokens::SPACE_SM)
                .text_color(palette::text_muted())
                .child(rox_i18n::t!("library-disc", number = disc as u64)),
        )
    }

    fn type_ahead_pin(phrase: &str) -> Option<(&'static str, &str)> {
        let (name, rest) = phrase.split_once(':')?;
        let (_, field) = QUERY_FIELDS
            .iter()
            .find(|(known, _)| known.eq_ignore_ascii_case(name))?;
        let key = match field {
            QueryField::Title => "title",
            QueryField::Artist => "artist",
            QueryField::AlbumArtist => "album_artist",
            QueryField::Album => "album",
            QueryField::Genre => "genre",
            QueryField::Codec => "codec",
            QueryField::Source => "source",
            QueryField::Comment => "comment",
            QueryField::Composer => "composer",
            QueryField::Text(tag) if tag.slot().is_some() => tag.column(),
            QueryField::Text(_)
            | QueryField::Custom(_)
            | QueryField::TrackNo
            | QueryField::DiscNo
            | QueryField::Length
            | QueryField::Bitrate
            | QueryField::SampleRate
            | QueryField::BitDepth
            | QueryField::Bpm
            | QueryField::FileName => return None,
            QueryField::Year
            | QueryField::OriginalYear
            | QueryField::Folder
            | QueryField::Rating
            | QueryField::Plays
            | QueryField::LastPlayed
            | QueryField::Added
            | QueryField::Modified
            | QueryField::Intake
            | QueryField::Lyrics => return None,
        };
        Some((key, rest))
    }

    fn find_prefix(&self, prefix: &str, include_current: bool, cx: &App) -> Option<usize> {
        let len = self.view.len();
        if len == 0 {
            return None;
        }
        let start = match self.cursor {
            Some(cursor) if include_current => cursor,
            Some(cursor) => cursor + 1,
            None => 0,
        };
        self.find_in((0..len).map(move |i| (start + i) % len), prefix, cx)
    }

    fn find_step(&self, prefix: &str, back: bool, cx: &App) -> Option<usize> {
        self.find_in(
            panel::type_ahead_scan(self.view.len(), self.cursor, back),
            prefix,
            cx,
        )
    }

    fn find_in(&self, order: impl Iterator<Item = usize>, prefix: &str, cx: &App) -> Option<usize> {
        let projection = self.projection(cx)?;
        let pin = Self::type_ahead_pin(prefix);
        order.into_iter().find(|&ix| {
            let Some(row) = self.track_at(ix) else {
                return false;
            };
            let v = projection.resolve(row);
            match pin {
                Some((field, needle)) => {
                    let source;
                    let text = match field {
                        "title" => v.title,
                        "artist" => v.artist,
                        "album_artist" => v.album_artist,
                        "album" => v.album,
                        "genre" => v.genre,
                        "comment" => v.comment,
                        "composer" => v.composer,
                        key if let Some(at) = cells::text_slot(key) => v.texts[at],
                        "source" => {
                            source = rox_library::cue::source_label(v.source);
                            source.as_str()
                        }
                        _ => v.codec,
                    };
                    panel::type_ahead_hit(text, needle)
                }
                None => [v.title, v.artist, v.album_artist, v.album]
                    .iter()
                    .any(|text| panel::type_ahead_hit(text, prefix)),
            }
        })
    }

    fn locate_playing(&mut self, cx: &App) {
        self.playing_row = self.row_of(self.playing_id, cx);
        self.opening_row = self.row_of(self.opening_id, cx);
        self.playing_hidden = match (self.playing_row, self.playing_id, self.projection(cx)) {
            (None, Some(id), Some(projection)) => self.hidden_group(id, projection),
            _ => None,
        };
    }

    fn row_of(&self, id: Option<i64>, cx: &App) -> Option<usize> {
        let id = id?;
        let projection = self.projection(cx)?;

        self.view
            .iter()
            .position(|&row| matches!(row, Row::Track(r) if projection.db_id[r as usize] == id))
    }

    fn view_inputs(
        &self,
        query: &str,
        filter: &rox_library::projection::FilterSet,
        cx: &App,
    ) -> Option<ViewInputs> {
        let library = self.state.library.read(cx);
        let projection = library.projection()?.clone();
        Some(ViewInputs {
            projection,
            projection_gen: library.projection_gen(),
            order: library.order(),
            query: query.to_string(),
            filter: filter.clone(),
            similar: self.similar_desc.map(|desc| (self.similar.clone(), desc)),
            tracks: self.order_of(Kind::Track),
            groups: columns::shown_grouping(
                self.group(),
                !query.is_empty(),
                self.group_search_results,
                self.similar_desc.is_some(),
            )
            .and_then(|kind| {
                Some(Groups {
                    units: library.units(Cut::of(kind)?)?,
                    order: self.order_of(kind),
                    head_rows: self.head_rows(),
                    collapse: self.collapsed.get(&kind).cloned().unwrap_or_default(),
                })
            }),
        })
    }

    /// Runs mid table update, so the panel's `dropdown_menu` must not read the table entity
    /// at build time. Its click handlers may.
    fn panel_menu(&self, menu: PopupMenu, window: &mut Window, cx: &mut App) -> PopupMenu {
        let Some(panel) = self.panel.upgrade() else {
            return menu;
        };
        panel.update(cx, |panel, cx| panel.dropdown_menu(menu, window, cx))
    }

    fn publish_selection(&self, cx: &mut App) {
        if self.projection(cx).is_none() {
            return;
        }
        let ids = self.ids_of(&self.selected_rows(), cx);

        let source = self.panel.entity_id();
        self.state
            .selection
            .update(cx, |selection, cx| selection.set(ids, source, cx));
    }
}

impl TableDelegate for TrackTable {
    fn columns_count(&self, _: &App) -> usize {
        self.columns.len()
    }

    fn rows_count(&self, _: &App) -> usize {
        self.view.len()
    }

    fn plain_row(&self, row_ix: usize) -> bool {
        self.track_at(row_ix).is_some()
    }

    fn row_height(&self, row_ix: usize) -> Option<gpui::Pixels> {
        match self.view.get(row_ix) {
            Some(&Row::Head(_, line)) => {
                let mut h = self.line_px();
                if line == 0 {
                    h += self.gap_above_px();
                }
                if line as usize + 1 >= self.head_lines.len().max(1) {
                    h += self.gap_below_px();
                }
                Some(h)
            }
            _ => None,
        }
    }

    fn row_heights_version(&self) -> u64 {
        let mut h: u64 = 0;
        for v in [
            self.head_height,
            self.header_gap_above,
            self.header_gap_below,
            palette::row_scale(),
        ] {
            h = h
                .wrapping_mul(0x100000001b3)
                .wrapping_add(v.to_bits() as u64);
        }
        h = h
            .wrapping_mul(0x100000001b3)
            .wrapping_add(self.head_lines.len() as u64);
        h ^ (Arc::as_ptr(&self.view) as u64)
    }

    fn column(&self, col_ix: usize, _: &App) -> &Column {
        &self.columns[col_ix]
    }

    /// The sort cycle runs here with click-to-sort on because the widget's `perform_sort` is private.
    fn render_th(
        &mut self,
        col_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        self.reword_columns();
        let panel = self.panel.clone();
        let key = self.columns[col_ix].key.to_string();
        let renamed = self.labels.contains_key(&key);
        let fills = self.fill.contains_key(&key);
        let sorts = self.sort_on_click && columns::sortable(&key);
        let arrow =
            sorts
                .then(|| self.columns[col_ix].sort)
                .flatten()
                .and_then(|sort| match sort {
                    ColumnSort::Ascending => Some(IconName::SortAscending),
                    ColumnSort::Descending => Some(IconName::SortDescending),
                    ColumnSort::Default => None,
                });
        div()
            .size_full()
            .id(("th", col_ix))
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .child(div().flex_1().child(self.column(col_ix, cx).name.clone()))
            .children(arrow.map(|icon| {
                Icon::new(icon)
                    .size_3()
                    .text_color(palette::text_muted())
                    .into_any_element()
            }))
            .when(sorts, |d| {
                d.cursor_pointer().on_click(cx.listener(
                    move |table, event: &ClickEvent, window, cx| {
                        if event.modifiers().alt {
                            return;
                        }
                        let next = match table.delegate().columns.get(col_ix).and_then(|c| c.sort) {
                            Some(ColumnSort::Descending) => ColumnSort::Ascending,
                            Some(ColumnSort::Ascending) => ColumnSort::Default,
                            _ => ColumnSort::Descending,
                        };
                        table.delegate_mut().apply_sort(col_ix, next, window, cx);
                    },
                ))
            })
            .context_menu(move |mut menu, window, cx| {
                let renaming = panel.clone();
                let key_for_rename = key.clone();
                menu = menu.item(
                    PopupMenuItem::new(rox_i18n::t!("library-column-rename"))
                        .icon(Icon::default().path(icons::PENCIL))
                        .on_click(move |_, _, cx| {
                            if let Some(panel) = renaming.upgrade() {
                                let key = key_for_rename.clone();
                                panel.update(cx, |panel, cx| panel.open_column_rename(key, cx));
                            }
                        }),
                );
                if renamed {
                    let resetting = panel.clone();
                    let key_for_reset = key.clone();
                    menu = menu.item(
                        PopupMenuItem::new(rox_i18n::t!("library-column-rename-reset"))
                            .icon(Icon::default().path(icons::REFRESH_CW))
                            .on_click(move |_, _, cx| {
                                if let Some(panel) = resetting.upgrade() {
                                    let key = key_for_reset.clone();
                                    panel.update(cx, |panel, cx| {
                                        panel.set_column_label(key, None, cx)
                                    });
                                }
                            }),
                    );
                }
                let filling = panel.clone();
                let key_for_fill = key.clone();
                menu = menu.item(
                    PopupMenuItem::new(rox_i18n::t!("library-column-fill"))
                        .checked(fills)
                        .on_click(move |_, _, cx| {
                            if let Some(panel) = filling.upgrade() {
                                let key = key_for_fill.clone();
                                panel.update(cx, |panel, cx| panel.toggle_fill(key, cx));
                            }
                        }),
                );
                menu = menu.separator();
                if let Some(panel) = panel.upgrade() {
                    menu = menu.submenu(
                        rox_i18n::t!("library-columns"),
                        window,
                        cx,
                        move |submenu, window, cx| {
                            track_columns::group_submenus(
                                submenu,
                                panel.read(cx).column_choices(cx),
                                &panel,
                                window,
                                cx,
                            )
                        },
                    );
                }
                menu
            })
    }

    fn perform_sort(
        &mut self,
        col_ix: usize,
        sort: ColumnSort,
        window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) {
        self.apply_sort(col_ix, sort, window, cx);
    }

    fn render_tr(
        &mut self,
        row_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> Stateful<Div> {
        match self.view.get(row_ix).copied() {
            Some(Row::Head(g, line)) => return self.render_head_row(row_ix, g, line, cx),
            Some(Row::Disc(disc)) => return self.render_disc_row(row_ix, disc),
            _ => {}
        }

        let selected = self.selected.contains(&row_ix);
        let drag = self.drag_payload(row_ix, cx);
        div()
            .group(track_cells::ROW_GROUP)
            .id(("row", row_ix))
            .text_size(rems(self.row_font_scale()))
            .cursor_pointer()
            .when(selected, |d| d.bg(palette::alpha(palette::accent(), 0x26)))
            .when(
                self.shows(row_ix, self.playing_row, self.playing_id, cx) && !selected,
                |d| d.bg(palette::alpha(palette::highlight(), 0x12)),
            )
            .when_some(drag, |d, drag| {
                d.on_drag(drag, |drag, _pos, _window, cx| {
                    cx.new(|_| PlayDragPreview {
                        title: drag.title.clone(),
                        extra: drag.len().saturating_sub(1),
                    })
                })
            })
    }

    fn context_menu(
        &mut self,
        row_ix: usize,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> PopupMenu {
        let album = self.group_track_rows(row_ix);
        if self.track_at(row_ix).is_none() && album.is_none() {
            return self.panel_menu(menu, window, cx);
        }
        if let Some(rows) = &album {
            self.selected = rows.iter().copied().collect();
            self.sel_gen += 1;
            self.anchor = rows.first().copied();
            self.cursor = self.stop_at(row_ix);
            self.publish_selection(cx);
            cx.notify();
        } else if !self.selected.contains(&row_ix) {
            self.selected = HashSet::from([row_ix]);
            self.sel_gen += 1;
            self.anchor = Some(row_ix);
            self.publish_selection(cx);
            cx.notify();
        }
        let rows = self.selected.len();

        let ids = self.ids_of(&self.selected_rows(), cx);
        let panel = self.panel.clone();
        let label = if album.is_some() {
            if self.group_by == Kind::Album {
                rox_i18n::t!("library-play-album").to_string()
            } else {
                rox_i18n::t!("library-play-group").to_string()
            }
        } else if ids.len() > 1 {
            rox_i18n::t!("library-play-tracks", count = ids.len() as u64).to_string()
        } else {
            rox_i18n::t!("library-play").to_string()
        };

        let single_row = album.is_none() && rows <= 1;
        let from_row = single_row.then_some(row_ix);
        let play_panel = panel.clone();
        let play_ids = ids.clone();
        let head_name = self.head_group(row_ix).and_then(|g| self.head_name(g, cx));
        let extras = panel::Extras {
            after_next: single_row.then(|| self.similar_item(row_ix, cx)).flatten(),
            ..panel::Extras::default()
        };
        let menu = panel::track_actions_with(
            menu,
            self.state.clone(),
            ids,
            label,
            extras,
            window,
            cx,
            move |_, cx| {
                let Some(panel) = play_panel.upgrade() else {
                    return;
                };
                panel.update(cx, |panel, cx| match from_row {
                    Some(ix) => panel.play_from(ix, cx),
                    None => panel.play_ids(play_ids.clone(), head_name.clone(), cx),
                });
            },
        );

        let menu = if album.is_none() && rows == 1 {
            let (jump_album, jump_artist) = self
                .projection(cx)
                .and_then(|projection| {
                    self.track_at(row_ix).map(|row| {
                        let v = projection.resolve(row);
                        (v.album.to_string(), v.artist.to_string())
                    })
                })
                .unwrap_or_default();
            let mut menu = menu;
            if !jump_album.is_empty() || !jump_artist.is_empty() {
                menu = menu.separator();
            }
            if !jump_album.is_empty() {
                let album_panel = panel.clone();
                menu = menu.item(
                    PopupMenuItem::new(rox_i18n::t!("library-filter-by-album"))
                        .icon(Icon::default().path(icons::DISC))
                        .on_click(move |_, _, cx| {
                            let Some(panel) = album_panel.upgrade() else {
                                return;
                            };
                            let album = jump_album.clone();
                            panel.update(cx, |panel, cx| panel.jump_to_query("album", &album, cx));
                        }),
                );
            }
            if !jump_artist.is_empty() {
                let artist_panel = panel.clone();
                menu = panel::names_item(
                    menu,
                    rox_i18n::t!("library-filter-by-artist"),
                    icons::MIC,
                    names_of(&jump_artist)
                        .into_iter()
                        .map(str::to_string)
                        .collect(),
                    move |artist, _, cx| {
                        let Some(panel) = artist_panel.upgrade() else {
                            return;
                        };
                        panel.update(cx, |panel, cx| panel.jump_to_query("artist", artist, cx));
                    },
                    window,
                    cx,
                );
            }
            menu
        } else {
            menu
        };
        self.panel_menu(menu.separator(), window, cx)
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let Some(row) = self.track_at(row_ix) else {
            return div().into_any_element();
        };
        let Some(projection) = self.projection(cx).cloned() else {
            return div().into_any_element();
        };
        let v = projection.resolve(row);
        let playing = self.shows(row_ix, self.playing_row, self.playing_id, cx);
        let opening = self.shows(row_ix, self.opening_row, self.opening_id, cx);
        let readings = crate::settings::show_readings();
        let cell = div().truncate();
        let key = self.columns[col_ix].key.clone();
        if key.as_ref() == "cover" {
            let id = projection.db_id[row as usize];
            let path = match self.cover_paths.get(&id) {
                Some(path) => path.clone(),
                None => {
                    let path = self
                        .state
                        .library
                        .read(cx)
                        .paths_for(&[id])
                        .ok()
                        .and_then(|mut paths| paths.pop());
                    self.cover_paths.insert(id, path.clone());
                    path
                }
            };
            let thumb =
                crate::track_ui::track_columns::cover_thumb(&self.state, path.as_deref(), true, cx);

            return crate::track_ui::track_columns::cover_cell(&thumb, self.row_height)
                .into_any_element();
        }
        let cell = match key.as_ref() {
            "title" => {
                let title = cell
                    .when(playing, |d| d.text_color(palette::accent()))
                    .when(opening, |d| {
                        d.flex()
                            .items_center()
                            .gap_1()
                            .child(Spinner::new().xsmall().color(palette::accent().into()))
                    })
                    .child(panel::named(v.title, v.title_sort, readings));

                if self.source_icon && !self.source_marks.contains_key(v.source) {
                    let mark = SourceMark::resolve(v.source);
                    self.source_marks.insert(v.source.to_string(), mark);
                }
                let mark = self.source_marks.get(v.source).filter(|_| self.source_icon);

                track_columns::title_with_source(title, mark)
            }

            "source" => {
                if !self.source_marks.contains_key(v.source) {
                    let mark = SourceMark::resolve(v.source);
                    self.source_marks.insert(v.source.to_string(), mark);
                }

                crate::track_ui::track_columns::source_cell(self.source_marks.get(v.source))
            }

            "rating" => {
                track_cells::rating(self.state.clone(), projection.db_id[row as usize], v.rating)
            }
            "favourite" => {
                let id = projection.db_id[row as usize];
                track_cells::favourite(self.state.clone(), id, self.favourites.contains(&id))
            }

            "similar" => match self.similar.get(&projection.db_id[row as usize]) {
                Some(score) => cell
                    .text_color(palette::text_muted())
                    .child(SharedString::from(rox_i18n::format::format_float(
                        f64::from(*score),
                        2,
                    ))),
                None => cell,
            },

            "plays" if self.compact_plays => cell
                .flex()
                .flex_row()
                .items_center()
                .justify_end()
                .gap(px(1.))
                .when(v.plays > 0, |d| {
                    d.child(div().text_xs().text_color(palette::text_muted()).child(
                        SharedString::from(rox_i18n::format::format_int(v.plays as i64)),
                    ))
                    .child(div().text_xs().text_color(palette::text_faint()).child("|"))
                }),

            key => cells::text_cell(key, row, &projection, self.added_now(), readings)
                .unwrap_or_else(|| div().truncate()),
        };
        // gpui lays the line box from the cell top, so short rows chop descenders.
        div()
            .size_full()
            .flex()
            .flex_row()
            .items_center()
            .child(cell.w_full().min_w_0())
            .into_any_element()
    }

    /// The table calls this before reordering its own col_groups.
    fn move_column(
        &mut self,
        col_ix: usize,
        to_ix: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) {
        if col_ix >= self.columns.len() || to_ix >= self.columns.len() {
            return;
        }
        let column = self.columns.remove(col_ix);
        self.columns.insert(to_ix, column);
    }

    fn render_empty(
        &mut self,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        library_wait::shared_wait(&self.wait)
    }
}

fn nothing_selected() -> impl IntoElement {
    div()
        .flex_1()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(tokens::SPACE_XS)
        .p(tokens::SPACE_MD)
        .text_center()
        .child(
            div()
                .text_color(palette::text())
                .child(rox_i18n::t!("library-selection-empty")),
        )
        .child(
            div()
                .text_sm()
                .text_color(palette::text_muted())
                .child(rox_i18n::t!("library-selection-empty-note")),
        )
}

/// The narrowest a filling column's own width drags down to.
const FILL_MIN: f32 = 40.;

pub struct LibraryPanel {
    state: AppState,
    table: Entity<TableState<TrackTable>>,
    query: String,
    focus: FocusHandle,
    search: Entity<SearchBox>,
    show_search: bool,
    query_source: QuerySource,
    resync_box: bool,
    selection_ids: Vec<i64>,
    error: Option<SharedString>,
    playing_key: Option<TrackKey>,
    opening_key: Option<TrackKey>,
    type_ahead: String,
    type_ahead_at: Option<std::time::Instant>,
    restore_scroll: Option<usize>,
    follow_playing: bool,
    select_playing: bool,
    /// The track changed under Select Playing and the list hasn't picked the new row yet.
    select_due: bool,
    /// When the user last scrolled, pressed or typed in the list.
    handled_at: Option<Instant>,
    smooth_follow: bool,
    followed_row: Option<usize>,
    follow_on_view: bool,
    scroll_on_view: bool,
    jump_on_view: bool,
    folds: Option<(bool, bool)>,
    resume_playing: bool,
    resume_idle: ResumeIdle,
    glide_to: Option<usize>,
    glide_tick: Instant,
    row_height: f32,
    head_height: f32,
    row_spacing: f32,
    head_text: f32,
    row_scrub: ScrubState,
    head_scrub: ScrubState,
    row_spacing_scrub: ScrubState,
    head_text_scrub: ScrubState,
    headers: Headers,
    /// The style the headings take when a grouping turns them on.
    head_style: Headers,
    group_by: Kind,
    group_search_results: bool,
    sort_button: bool,
    order_control: Entity<OrderControl>,
    columns_shown: HashSet<String>,
    similar_watch: (String, bool),
    art_rounding: f32,
    art_scrub: ScrubState,
    art_side: ArtSide,
    art_margin: f32,
    art_margin_scrub: ScrubState,
    header_gap_above: f32,
    header_gap_above_scrub: ScrubState,
    header_gap_below: f32,
    header_gap_below_scrub: ScrubState,
    value_edit: panel::ValueEdit,
    header_art: bool,
    portrait_circle: bool,
    genre_face: TileFace,
    header_flush: bool,
    header_compact: Vec<HeadPiece>,
    header_lines: Vec<Vec<HeadPiece>>,
    header_lines_shown: usize,
    compact_plays: bool,
    source_icon: bool,
    stripes: bool,
    row_borders: bool,
    column_headers: bool,
    sort_on_click: bool,
    column_rename: Option<(String, WindowHandle<Root>)>,
    /// The panel's width as last laid out, which the filling columns share out.
    width: Rc<Cell<f32>>,
    chrome: PanelChrome,
    tab_panel: Option<WeakEntity<TabPanel>>,
    _tabs_changed: Option<Subscription>,
    _library_changed: Subscription,
    _table_events: Subscription,
    _search_events: Subscription,
    _query_changed: Subscription,
    _selection_changed: Subscription,
    _jumps: Subscription,
    _player_changed: Subscription,
    _thumbs_changed: Subscription,
    _portraits_changed: Subscription,
    _type_ahead_blur: Subscription,
}

impl LibraryPanel {
    pub fn new(
        state: AppState,
        config: LibraryConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let _library_changed = cx.subscribe(
            &state.library,
            |this: &mut LibraryPanel, _, event: &LibraryEvent, cx| {
                if matches!(event, LibraryEvent::Rated | LibraryEvent::Played) {
                    this.table.update(cx, |_, cx| cx.notify());
                    return;
                }

                if matches!(event, LibraryEvent::PlaysReloaded) {
                    let sorted_on_plays = this.table.read(cx).delegate().sorts_by_listens();
                    if sorted_on_plays {
                        this.refresh_view(cx);
                    } else {
                        this.table.update(cx, |_, cx| cx.notify());
                    }
                    return;
                }
                if matches!(event, LibraryEvent::PlaylistsChanged) {
                    this.reload_favourites(cx);
                    return;
                }
                this.error = None;

                this.follow_on_view = true;
                this.refresh_view(cx);
                cx.notify();
                this.refresh_title_bar(cx);
            },
        );
        let (header_compact, header_lines) = fold_head_lines(&config);
        let header_lines_shown = header_lines
            .iter()
            .rposition(|line| !line.is_empty())
            .map_or(1, |last| last + 1);
        let (row_height, head_height) = fold_row_heights(&config);
        let art_margin = fold_margin(config.art_margin, ART_MARGIN_MAX);
        let header_gap_above = fold_margin(config.header_gap_above, HEAD_GAP_MAX);
        let header_gap_below = fold_margin(config.header_gap_below, HEAD_GAP_MAX);

        let head_style = match config.headers {
            Headers::Off => Headers::default(),

            style => style,
        };
        let config = config.folded();
        let labels = columns::label_overrides(&config.column_layout);
        let mut delegate = TrackTable {
            state: state.clone(),
            panel: cx.weak_entity(),
            view: Arc::new(Vec::new()),
            groups: Vec::new(),
            order: Arc::new(Vec::new()),
            collapsible: false,
            repeats: false,
            collapsed: config.collapsed,
            headers: config.headers,
            group_by: config.group_by,
            group_search_results: config.group_search_results,
            orders: config.orders,
            similar_desc: config.similar,
            searching: false,
            row_height,
            row_spacing: fold_margin(config.row_spacing, ROW_SPACING_MAX),
            head_height,
            head_text: fold_head_text(config.head_text),
            art_rounding: config.art_rounding,
            art_side: config.art_side,
            art_margin,
            header_gap_above,
            header_gap_below,
            header_art: config.header_art,
            portrait_circle: config.portrait_circle,
            genre_face: config.genre_face,
            header_flush: config.header_flush,
            head_lines: effective_head_lines(config.headers, &header_compact, &header_lines),
            compact_plays: config.compact_plays,
            source_icon: config.source_icon,
            selected: HashSet::new(),
            anchor: None,
            cursor: None,
            columns: track_columns(&config.column_layout, &labels),
            fill: fill_widths(&config.column_layout),
            labels,
            sort_on_click: config.sort_on_click,
            columns_wording: rox_i18n::wording(),
            playing_id: None,
            playing_row: None,
            playing_hidden: None,
            opening_id: None,
            opening_row: None,
            favourites: state.library.read(cx).favourite_ids(),
            similar: Arc::new(HashMap::new()),
            similar_anchor: None,
            cover_paths: HashMap::new(),
            source_marks: HashMap::new(),
            drag_keys: HashMap::new(),
            sel_gen: 0,
            view_gen: 0,
            view_projection: state.library.read(cx).projection_gen(),
            added_now: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0),
            added_now_at: Instant::now(),
            drag_set: None,
            wait: cx.new(|_| LibraryWait::new(state.library.clone())),
        };
        delegate.mark_sorts();

        let listed = delegate.listed();
        let order_control =
            cx.new(|cx| OrderControl::new(listed, Cut::of(listed), state.library.clone(), cx));
        rox_panel_api::order::enlist(cx);

        let table = cx.new(|cx| {
            TableState::new(delegate, window, cx)
                .col_movable(!config.sort_on_click)
                .sortable(!config.sort_on_click)
                .col_selectable(false)
        });
        let _table_events = cx.subscribe_in(&table, window, Self::on_table_event);
        let initial = match config.query_source {
            QuerySource::Global => state.query.read(cx).text().to_string(),
            QuerySource::Local | QuerySource::Selection => config.query.clone(),
        };
        let search = cx.new(|cx| SearchBox::new("query-search", &initial, window, cx).small());
        let _search_events = cx.subscribe_in(&search, window, Self::on_search_event);
        let _query_changed = cx.subscribe(
            &state.query,
            |this: &mut LibraryPanel, _, _: &SharedQueryEvent, cx| {
                this.on_shared_query_changed(cx);
            },
        );

        let selection_ids = state.selection.read(cx).tracks().to_vec();
        let _jumps =
            panel::follow_jumps_opening(&state, Self::jump_to_playing, Self::open_on_playing, cx);
        let _selection_changed = cx.subscribe(
            &state.selection,
            |this: &mut Self, _, event: &SelectionEvent, cx| {
                this.on_selection_changed(event.source, cx);
            },
        );
        let _player_changed = cx.observe(&state.player, |this: &mut LibraryPanel, _, cx| {
            this.sync_playing(cx)
        });
        let _thumbs_changed = cx.observe(&state.thumbs, |this: &mut LibraryPanel, _, cx| {
            this.table.update(cx, |_, cx| cx.notify());
        });
        let _portraits_changed = cx.observe(&state.portraits, |this: &mut LibraryPanel, _, cx| {
            this.table.update(cx, |_, cx| cx.notify());
        });
        let focus = cx.focus_handle().tab_stop(true);
        let panel = cx.weak_entity();
        let _type_ahead_blur = window.on_focus_out(&focus, cx, move |_, _, cx| {
            panel
                .update(cx, |this: &mut LibraryPanel, cx| {
                    this.clear_type_ahead(cx);
                })
                .ok();
        });
        let mut this = LibraryPanel {
            state,
            table,
            query: config.query,
            focus,
            search,
            show_search: config.search,
            query_source: config.query_source,
            resync_box: false,
            width: Rc::new(Cell::new(0.)),
            selection_ids,
            error: None,
            playing_key: None,
            opening_key: None,
            type_ahead: String::new(),
            type_ahead_at: None,
            restore_scroll: (config.scroll_row > 0).then_some(config.scroll_row),
            follow_playing: config.follow_playing,
            select_playing: config.select_playing,
            select_due: false,
            handled_at: None,
            smooth_follow: config.smooth_follow,
            followed_row: None,
            follow_on_view: false,
            scroll_on_view: false,
            jump_on_view: false,
            folds: None,
            resume_playing: config.resume_playing,
            resume_idle: ResumeIdle::default(),
            glide_to: None,
            glide_tick: Instant::now(),
            row_height,
            head_height,
            row_spacing: fold_margin(config.row_spacing, ROW_SPACING_MAX),
            head_text: fold_head_text(config.head_text),
            row_scrub: ScrubState::default(),
            head_scrub: ScrubState::default(),
            row_spacing_scrub: ScrubState::default(),
            head_text_scrub: ScrubState::default(),
            headers: config.headers,
            head_style,
            group_by: config.group_by,
            group_search_results: config.group_search_results,
            sort_button: config.sort_button,
            order_control,
            columns_shown: HashSet::new(),
            similar_watch: (
                crate::settings::acoustic_source().id().to_string(),
                crate::settings::similarity_ready(),
            ),
            art_rounding: config.art_rounding,
            art_scrub: ScrubState::default(),
            art_side: config.art_side,
            art_margin,
            art_margin_scrub: ScrubState::default(),
            header_gap_above,
            header_gap_above_scrub: ScrubState::default(),
            header_gap_below,
            header_gap_below_scrub: ScrubState::default(),
            value_edit: panel::ValueEdit::default(),
            header_art: config.header_art,
            portrait_circle: config.portrait_circle,
            genre_face: config.genre_face,
            header_flush: config.header_flush,
            header_compact,
            header_lines,
            header_lines_shown,
            compact_plays: config.compact_plays,
            source_icon: config.source_icon,
            stripes: config.stripes,
            row_borders: config.row_borders,
            column_headers: config.column_headers,
            sort_on_click: config.sort_on_click,
            column_rename: None,
            chrome: config.chrome,
            tab_panel: None,
            _tabs_changed: None,
            _library_changed,
            _table_events,
            _search_events,
            _query_changed,
            _selection_changed,
            _jumps,
            _player_changed,
            _thumbs_changed,
            _portraits_changed,
            _type_ahead_blur,
        };
        this.refresh_view(cx);
        this.columns_shown = this.shown_columns(cx);

        this.sync_playing(cx);
        this
    }

    fn sync_playing(&mut self, cx: &mut Context<Self>) {
        let player = self.state.player.read(cx);
        let path = player.now_playing().map(|now| now.key);
        let opening = player.opening();
        if path == self.playing_key && opening == self.opening_key {
            return;
        }

        let moved = path != self.playing_key;
        self.playing_key = path;
        self.opening_key = opening;

        let library = self.state.library.read(cx);
        let id = self
            .playing_key
            .as_ref()
            .and_then(|key| library.id_for_key(key));
        let opening_id = self
            .opening_key
            .as_ref()
            .and_then(|key| library.id_for_key(key));
        self.table.update(cx, |table, cx| {
            let delegate = table.delegate_mut();
            delegate.playing_id = id;
            delegate.opening_id = opening_id;
            delegate.locate_playing(cx);
            cx.notify();
        });
        if !moved {
            return;
        }
        if self.select_playing {
            self.select_due = true;
        }
        if self.follow_playing {
            self.follow_playing(cx);
        }
        self.refresh_similarity(cx);
    }

    fn watch_similarity(&mut self, cx: &mut Context<Self>) {
        let model = crate::settings::acoustic_source();
        let ready = crate::settings::similarity_ready();
        if self.similar_watch.0 == model.id() && self.similar_watch.1 == ready {
            return;
        }
        self.similar_watch = (model.id().to_string(), ready);
        self.refresh_similarity(cx);
    }

    fn refresh_similarity(&mut self, cx: &mut Context<Self>) {
        if !self.shown_columns(cx).contains("similar") {
            return;
        }

        let model = crate::settings::acoustic_source().id().to_string();
        let delegate = self.table.read(cx).delegate();
        let anchor = delegate.playing_id;
        if delegate
            .similar_anchor
            .as_ref()
            .is_some_and(|(id, under)| Some(*id) == anchor && *under == model)
        {
            return;
        }
        let Some(anchor) = anchor else {
            self.table.update(cx, |table, cx| {
                let delegate = table.delegate_mut();
                if delegate.similar.is_empty() {
                    return;
                }
                delegate.similar = Arc::new(HashMap::new());
                delegate.similar_anchor = None;
                cx.notify();
            });
            return;
        };
        let db_path = self.state.library.read(cx).db_path();
        let scoring = model.clone();
        cx.spawn(async move |this, cx| {
            let scored = cx
                .background_executor()
                .spawn(async move {
                    let conn = rox_library::store::open(&db_path).ok()?;
                    rox_library::embeddings::scores(&conn, anchor, &scoring).ok()
                })
                .await;
            let Some(scored) = scored else { return };
            this.update(cx, |this, cx| {
                this.table.update(cx, |table, cx| {
                    let delegate = table.delegate_mut();

                    delegate.similar_anchor = (!scored.is_empty()).then_some((anchor, model));
                    delegate.similar = Arc::new(scored.into_iter().collect());
                    cx.notify();
                });

                let sorted_by_similarity = this.table.read(cx).delegate().similar_desc.is_some();
                if sorted_by_similarity {
                    this.refresh_view(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn follow_playing(&mut self, cx: &mut Context<Self>) {
        if self.reveal_playing(cx) {
            self.scroll_on_view = true;
            return;
        }

        self.scroll_to_playing(cx);
    }

    fn scroll_to_playing(&mut self, cx: &mut Context<Self>) {
        self.followed_row = self.table.read(cx).delegate().playing_row;
        if self.smooth_follow && !rox_core::settings::reduce_motion() {
            if let Some(row) = self.table.read(cx).delegate().playing_row {
                self.glide_to = Some(row);
                cx.notify();
            }
        } else {
            self.table.update(cx, |table, cx| {
                if let Some(row) = table.delegate().playing_row {
                    table.scroll_to_row(row, cx);
                }
            });
        }
    }

    /// Picks the playing row when Select Playing has one due. Runs from a render, so a list
    /// that isn't showing catches up when it's shown. It scrolls to the row unless the user had
    /// their hands on the list within [`HANDS_ON`]. Nothing playing leaves the selection alone,
    /// and a row the view hasn't placed yet keeps the pick due.
    fn select_playing(&mut self, cx: &mut Context<Self>) {
        if !self.select_due {
            return;
        }
        if self.playing_key.is_none() {
            self.select_due = false;
            return;
        }
        // A folded group opens first, and the pick lands once the view is rebuilt.
        if self.reveal_playing(cx) {
            return;
        }
        let Some(row) = self.table.read(cx).delegate().playing_row else {
            return;
        };

        self.select_due = false;
        self.place_cursor(row, false, false, cx);
        let hands_on = self.handled_at.is_some_and(|at| at.elapsed() < HANDS_ON);
        if !hands_on {
            self.scroll_to_playing(cx);
        }
    }

    fn toggle_select_playing(&mut self, cx: &mut Context<Self>) {
        self.select_playing = !self.select_playing;
        self.select_due = self.select_playing;
        cx.notify();
    }

    fn touch_resume(&mut self, cx: &mut Context<Self>) {
        // The user picks freely until the next track change.
        self.handled_at = Some(Instant::now());
        self.select_due = false;
        if self.resume_playing {
            self.resume_idle.touch(cx, Self::resume_to_playing);
        }
    }

    fn resume_to_playing(&mut self, cx: &mut Context<Self>) {
        if self.resume_playing {
            self.follow_playing(cx);
        }
    }

    fn on_panel_key(&mut self, event: &KeyDownEvent, window: &Window, cx: &mut Context<Self>) {
        if self.search.read(cx).is_focused(window, cx) {
            return;
        }
        let keystroke = &event.keystroke;

        if keystroke.modifiers.secondary() && keystroke.key.as_str() == "a" {
            self.select_all(cx);
            return;
        }
        if keystroke.modifiers.control || keystroke.modifiers.platform || keystroke.modifiers.alt {
            return;
        }
        self.touch_resume(cx);
        let shift = keystroke.modifiers.shift;
        match keystroke.key.as_str() {
            "escape" => {
                if !self.clear_type_ahead(cx) {
                    self.deselect(cx);
                }
            }
            "up" => self.move_cursor(-1, shift, cx),
            "down" => self.move_cursor(1, shift, cx),
            "pageup" => self.move_cursor(-PAGE_ROWS, shift, cx),
            "pagedown" => self.move_cursor(PAGE_ROWS, shift, cx),
            "home" => {
                if let Some(ix) = self.table.read(cx).delegate().snap_to_stop(0, true) {
                    self.set_cursor(ix, shift, cx);
                }
            }
            "end" => {
                let target = {
                    let delegate = self.table.read(cx).delegate();
                    delegate.snap_to_stop(delegate.view.len().saturating_sub(1), false)
                };
                if let Some(ix) = target {
                    self.set_cursor(ix, shift, cx);
                }
            }

            "left" | "right" => {
                let fold = keystroke.key.as_str() == "left";
                let g = {
                    let delegate = self.table.read(cx).delegate();
                    delegate.cursor.and_then(|ix| delegate.head_group(ix))
                };
                if let Some(g) = g {
                    self.set_group_collapsed(g, Some(fold), cx);
                }
            }
            "enter" => self.play_selection(cx),
            _ => {
                let Some(text) = &keystroke.key_char else {
                    return;
                };

                if text == " " && !panel::type_ahead_live(self.type_ahead_at) {
                    return;
                }
                // Stop it here, or it also fires the workspace's space-bound TogglePlayback.
                cx.stop_propagation();
                self.type_to(text.clone(), cx);
            }
        }
    }

    fn type_to(&mut self, text: String, cx: &mut Context<Self>) {
        let grown = panel::type_ahead_grow(&mut self.type_ahead, &mut self.type_ahead_at, text);

        panel::type_ahead_fade(cx);
        cx.notify();
        let target = {
            let delegate = self.table.read(cx).delegate();
            delegate.find_prefix(&self.type_ahead, grown, cx)
        };
        if let Some(ix) = target {
            self.set_cursor(ix, false, cx);
        }
    }

    fn clear_type_ahead(&mut self, cx: &mut Context<Self>) -> bool {
        if self.type_ahead.is_empty() {
            return false;
        }
        self.type_ahead.clear();
        self.type_ahead_at = None;
        cx.notify();
        true
    }

    fn type_step(&mut self, back: bool, cx: &mut Context<Self>) {
        if self.type_ahead.is_empty() {
            return;
        }
        cx.notify();
        let target = {
            let delegate = self.table.read(cx).delegate();
            delegate.find_step(&self.type_ahead, back, cx)
        };
        if let Some(ix) = target {
            self.set_cursor(ix, false, cx);
        }
    }

    fn type_ahead_display(&self) -> String {
        if let Some((field, needle)) = TrackTable::type_ahead_pin(&self.type_ahead)
            && let Some(column) = columns::columns().iter().find(|c| c.key == field)
        {
            return format!("({}) {}", column.label, needle);
        }
        self.type_ahead.clone()
    }

    fn select_all(&mut self, cx: &mut Context<Self>) {
        self.table.update(cx, |table, cx| {
            let delegate = table.delegate_mut();
            let all: HashSet<usize> = (0..delegate.view.len())
                .filter(|&i| delegate.selectable(i))
                .collect();
            if all.is_empty() {
                return;
            }
            delegate.anchor = all.iter().copied().min();
            delegate.selected = all;
            delegate.sel_gen += 1;
            table.delegate().publish_selection(cx);
            cx.notify();
        });
    }

    fn deselect(&mut self, cx: &mut Context<Self>) {
        self.table.update(cx, |table, cx| {
            table.clear_selection(cx);
            let delegate = table.delegate_mut();
            if delegate.selected.is_empty() {
                return;
            }
            delegate.selected.clear();
            delegate.anchor = None;
            delegate.cursor = None;
            delegate.sel_gen += 1;
            table.delegate().publish_selection(cx);
            cx.notify();
        });
    }

    fn set_cursor(&mut self, ix: usize, extend: bool, cx: &mut Context<Self>) {
        self.place_cursor(ix, extend, true, cx);
    }

    fn place_cursor(&mut self, ix: usize, extend: bool, scroll: bool, cx: &mut Context<Self>) {
        self.pick_row(ix, extend, scroll, true, cx);
    }

    fn pick_row(
        &mut self,
        ix: usize,
        extend: bool,
        scroll: bool,
        publish: bool,
        cx: &mut Context<Self>,
    ) {
        self.table.update(cx, |table, cx| {
            let delegate = table.delegate_mut();
            let Some(ix) = delegate.stop_at(ix) else {
                return;
            };
            delegate.cursor = Some(ix);
            if extend {
                let anchor = delegate.anchor.unwrap_or(ix);
                let (lo, hi) = (anchor.min(ix), anchor.max(ix));
                let range = (lo..=hi).filter(|&i| delegate.selectable(i)).collect();
                delegate.selected = range;
                if delegate.anchor.is_none() {
                    delegate.anchor = Some(anchor);
                }
            } else {
                delegate.selected = match delegate.group_track_rows(ix) {
                    Some(rows) => rows.into_iter().collect(),
                    None => HashSet::from([ix]),
                };
                delegate.anchor = Some(ix);
            }
            delegate.sel_gen += 1;
            if publish {
                table.delegate().publish_selection(cx);
            }
            if scroll {
                table.scroll_to_row(ix, cx);
            }
            cx.notify();
        });

        cx.notify();
    }

    /// Selects the rows showing `ids` and scrolls to the first, or to the folded head that
    /// hides them. False when the list shows none of them.
    pub fn reveal_tracks(&mut self, ids: &[i64], cx: &mut Context<Self>) -> bool {
        // A pin's pick holds until the next track change.
        self.select_due = false;
        let wanted: HashSet<i64> = ids.iter().copied().collect();
        let (shown, hidden) = {
            let delegate = self.table.read(cx).delegate();
            let Some(projection) = delegate.projection(cx) else {
                return false;
            };

            let shown: HashSet<usize> = (0..delegate.view.len())
                .filter(|&ix| {
                    delegate
                        .track_at(ix)
                        .is_some_and(|row| wanted.contains(&projection.db_id[row as usize]))
                })
                .collect();
            let hidden = ids
                .first()
                .and_then(|&id| delegate.hidden_group(id, projection))
                .and_then(|g| delegate.head_index(g));
            (shown, hidden)
        };

        let Some(first) = shown.iter().min().copied() else {
            return match hidden {
                Some(head) => {
                    self.set_cursor(head, false, cx);
                    true
                }
                None => false,
            };
        };

        self.table.update(cx, |table, cx| {
            let delegate = table.delegate_mut();
            delegate.cursor = Some(first);
            delegate.anchor = Some(first);
            delegate.selected = shown;
            delegate.sel_gen += 1;
            table.delegate().publish_selection(cx);
            table.scroll_to_row(first, cx);
            cx.notify();
        });
        cx.notify();
        true
    }

    fn move_cursor(&mut self, delta: isize, extend: bool, cx: &mut Context<Self>) {
        let target = {
            let delegate = self.table.read(cx).delegate();
            let len = delegate.view.len();
            if len == 0 {
                return;
            }
            let raw = match delegate.cursor {
                None if delta >= 0 => 0,
                None => len - 1,
                Some(cursor) => (cursor as isize + delta).clamp(0, len as isize - 1) as usize,
            };
            delegate.snap_to_stop(raw, delta >= 0)
        };
        if let Some(target) = target {
            self.set_cursor(target, extend, cx);
        }
    }

    fn play_selection(&mut self, cx: &mut Context<Self>) {
        enum Play {
            Ids(Vec<i64>, Option<String>),
            From(usize),
        }

        let play = {
            let delegate = self.table.read(cx).delegate();
            let first = delegate.selected.iter().min().copied();
            let folded = delegate
                .selected
                .iter()
                .any(|&ix| delegate.is_collapsed_head(ix));
            let cursor = delegate.cursor.or(first);
            if delegate.selected.len() > 1 || folded {
                let ids = delegate.ids_of(&delegate.selected_rows(), cx);
                // One folded header selected is still that group.
                let one = (delegate.selected.len() == 1).then_some(first).flatten();
                let name = one
                    .and_then(|ix| delegate.head_group(ix))
                    .and_then(|g| delegate.head_name(g, cx));
                Some(Play::Ids(ids, name))
            } else if let Some(g) = cursor.and_then(|ix| delegate.head_group(ix)) {
                Some(Play::Ids(
                    delegate.ids_of(delegate.group_members(g), cx),
                    delegate.head_name(g, cx),
                ))
            } else {
                cursor.map(Play::From)
            }
        };
        match play {
            Some(Play::Ids(ids, name)) => self.play_ids(ids, name, cx),
            Some(Play::From(ix)) => self.play_from(ix, cx),
            None => {}
        }
    }

    fn jump_to_playing(&mut self, cx: &mut Context<Self>) {
        if self.reveal_playing(cx) {
            self.jump_on_view = true;
            return;
        }

        let row = self.table.read(cx).delegate().playing_row;
        if row.is_some_and(|row| self.row_in_sight(row, cx)) {
            self.pick_playing_row(cx);
        } else {
            self.center_on_playing(cx);
        }
    }

    fn open_on_playing(&mut self, cx: &mut Context<Self>) {
        if self.reveal_playing(cx) {
            self.jump_on_view = true;
            return;
        }

        self.center_on_playing(cx);
    }

    fn pick_playing_row(&mut self, cx: &mut Context<Self>) -> Option<usize> {
        let row = self.table.read(cx).delegate().playing_row?;
        // The jump makes Select Playing's pick, which would glide to the row once more.
        self.select_due = false;
        self.glide_to = None;

        // A list of what's selected lists the album a grid beside it picks in the same jump.
        // Its own pick published over that would leave it holding one track.
        let publish = self.query_source != QuerySource::Selection;
        self.pick_row(row, false, false, publish, cx);
        Some(row)
    }

    /// Selects the playing row in the middle of the list.
    fn center_on_playing(&mut self, cx: &mut Context<Self>) {
        let Some(row) = self.pick_playing_row(cx) else {
            return;
        };

        self.table
            .read(cx)
            .vertical_scroll_handle
            .scroll_to_item_strict(row, ScrollStrategy::Center);
    }

    /// Whether the whole row shows, by the last frame's layout.
    fn row_in_sight(&self, row: usize, cx: &App) -> bool {
        let table = self.table.read(cx);
        let Some((y, height)) = table.row_bounds(row) else {
            return false;
        };

        let handle = table.vertical_scroll_handle.base_handle();
        let top = -handle.offset().y;
        y >= top && y + height <= top + handle.bounds().size.height
    }

    fn reveal_playing(&mut self, cx: &mut Context<Self>) -> bool {
        let hidden = self.table.read(cx).delegate().playing_hidden;
        match hidden {
            Some(g) => self.set_group_collapsed(g, Some(false), cx),
            None => false,
        }
    }

    fn set_group_collapsed(
        &mut self,
        g: u32,
        collapse: Option<bool>,
        cx: &mut Context<Self>,
    ) -> bool {
        let changed = self.table.update(cx, |table, cx| {
            let delegate = table.delegate();
            if !delegate.collapsible {
                return false;
            }
            let Some(group) = delegate.groups.get(g as usize) else {
                return false;
            };
            if collapse.is_some_and(|collapse| collapse == group.collapsed) {
                return false;
            }
            let Some(projection) = delegate.projection(cx) else {
                return false;
            };

            let group_by = delegate.group_by;
            let name = view::group_name(group_by, projection, group.key);
            let collapsed = &mut table.delegate_mut().collapsed;
            let state = collapsed.entry(group_by).or_default();
            state.flip(name);
            if state.is_default() {
                collapsed.remove(&group_by);
            }
            true
        });
        if changed {
            self.schedule_view(false, true, cx);
            self.request_layout_save(cx);
        }
        changed
    }

    fn set_all_collapsed(&mut self, collapse: bool, cx: &mut Context<Self>) {
        self.table.update(cx, |table, _| {
            let delegate = table.delegate_mut();
            let group_by = delegate.group_by;
            if collapse {
                delegate.collapsed.insert(
                    group_by,
                    CollapseState {
                        all: true,
                        except: Vec::new(),
                    },
                );
            } else {
                delegate.collapsed.remove(&group_by);
            }
        });
        self.schedule_view(false, true, cx);
        self.request_layout_save(cx);
    }

    fn toggle_follow_playing(&mut self, cx: &mut Context<Self>) {
        self.follow_playing = !self.follow_playing;
        if self.follow_playing {
            self.follow_playing(cx);
        }
        cx.notify();
    }

    fn reload_favourites(&mut self, cx: &mut Context<Self>) {
        let favourites = self.state.library.read(cx).favourite_ids();
        self.table.update(cx, |table, cx| {
            table.delegate_mut().favourites = favourites;
            cx.notify();
        });
    }

    fn refresh_view(&mut self, cx: &mut Context<Self>) {
        self.schedule_view(false, false, cx);
    }

    fn refresh_view_debounced(&mut self, cx: &mut Context<Self>) {
        self.schedule_view(true, false, cx);
    }

    fn schedule_view(&mut self, debounce: bool, keep: bool, cx: &mut Context<Self>) {
        let query = self.effective_query(cx);
        let filter = self.effective_filter(cx);
        let searching = !query.is_empty();
        let generation = self.table.update(cx, |table, cx| {
            // A search can take the list out of its groups, which moves the arrows to the
            // columns the tracks' order has.
            if table.delegate().searching != searching {
                let delegate = table.delegate_mut();
                delegate.searching = searching;
                delegate.mark_sorts();
                table.refresh(cx);
            }

            let delegate = table.delegate_mut();
            delegate.view_gen += 1;
            delegate.view_gen
        });
        let inputs = self
            .table
            .read(cx)
            .delegate()
            .view_inputs(&query, &filter, cx);
        let Some(inputs) = inputs else {
            let live = self.state.library.read(cx).projection_gen();
            self.table.update(cx, |table, cx| {
                let empty = View {
                    rows: Arc::new(Vec::new()),
                    groups: Vec::new(),
                    order: Arc::new(Vec::new()),
                    collapsible: false,
                    repeats: false,
                };
                install_view(table, generation, live, empty, false, cx);
            });
            self.on_view_installed(cx);
            return;
        };
        let projection_gen = inputs.projection_gen;
        cx.spawn(async move |this, cx| {
            if debounce {
                cx.background_executor().timer(VIEW_DEBOUNCE).await;

                let live = this
                    .update(cx, |this, cx| {
                        this.table.read(cx).delegate().view_gen == generation
                    })
                    .unwrap_or(false);
                if !live {
                    return;
                }
            }
            let view = cx
                .background_executor()
                .spawn(async move { compute_rows(&inputs) })
                .await;
            this.update(cx, |this, cx| {
                let installed = this.table.update(cx, |table, cx| {
                    install_view(table, generation, projection_gen, view, keep, cx)
                });
                if installed {
                    this.on_view_installed(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn on_view_installed(&mut self, cx: &mut Context<Self>) {
        // A pick waiting on the playing row lands on the next render.
        if self.select_due {
            cx.notify();
        }
        let (len, folds, playing_row, hidden) = {
            let delegate = self.table.read(cx).delegate();
            let folds = (delegate.collapsible && !delegate.groups.is_empty()).then(|| {
                (
                    delegate.groups.iter().any(|g| g.collapsed),
                    delegate.groups.iter().all(|g| g.collapsed),
                )
            });
            (
                delegate.view.len(),
                folds,
                delegate.playing_row,
                delegate.playing_hidden.is_some(),
            )
        };
        if self.folds != folds {
            self.folds = folds;
            cx.notify();
        }
        self.sync_order_control(cx);

        if let Some(row) = self.restore_scroll
            && len > 0
        {
            self.restore_scroll = None;
            self.table
                .read(cx)
                .vertical_scroll_handle
                .scroll_to_item_strict(row.min(len - 1), ScrollStrategy::Top);
        }

        if std::mem::take(&mut self.scroll_on_view) {
            self.scroll_to_playing(cx);
        }
        if std::mem::take(&mut self.jump_on_view) {
            self.center_on_playing(cx);
        }

        if std::mem::take(&mut self.follow_on_view)
            && self.follow_playing
            && (playing_row != self.followed_row || hidden)
        {
            self.follow_playing(cx);
        }
    }

    fn on_table_event(
        &mut self,
        _: &Entity<TableState<TrackTable>>,
        event: &TableEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TableEvent::SelectRow(ix) => {
                window.focus(&self.focus);
                let ix = *ix;

                if self.table.read(cx).delegate().track_at(ix).is_none() {
                    let modifiers = window.modifiers();
                    self.table.update(cx, |table, cx| {
                        table.clear_selection(cx);
                        let Some(rows) = table.delegate().group_track_rows(ix) else {
                            return;
                        };
                        let (Some(&first), Some(&last)) = (rows.first(), rows.last()) else {
                            return;
                        };
                        let delegate = table.delegate_mut();
                        if modifiers.shift {
                            let anchor = delegate.anchor.unwrap_or(first);
                            let (lo, hi) = (anchor.min(first), anchor.max(last));
                            let range: Vec<usize> =
                                (lo..=hi).filter(|&i| delegate.selectable(i)).collect();
                            if modifiers.secondary() {
                                delegate.selected.extend(range);
                            } else {
                                delegate.selected = range.into_iter().collect();
                            }
                            if delegate.anchor.is_none() {
                                delegate.anchor = Some(anchor);
                            }
                        } else if modifiers.secondary() {
                            if rows.iter().all(|r| delegate.selected.contains(r)) {
                                for r in &rows {
                                    delegate.selected.remove(r);
                                }
                            } else {
                                delegate.selected.extend(rows.iter().copied());
                            }
                            delegate.anchor = Some(first);
                        } else {
                            delegate.selected = rows.into_iter().collect();
                            delegate.anchor = Some(first);
                        }

                        delegate.cursor = delegate.stop_at(ix);
                        delegate.sel_gen += 1;
                        table.delegate().publish_selection(cx);
                        cx.notify();
                    });
                    cx.notify();
                    return;
                }
                let modifiers = window.modifiers();
                self.table.update(cx, |table, cx| {
                    let delegate = table.delegate_mut();
                    if modifiers.shift {
                        let anchor = delegate.anchor.unwrap_or(ix);
                        let (lo, hi) = (anchor.min(ix), anchor.max(ix));
                        let range: Vec<usize> =
                            (lo..=hi).filter(|&i| delegate.selectable(i)).collect();

                        if modifiers.secondary() {
                            delegate.selected.extend(range);
                        } else {
                            delegate.selected = range.into_iter().collect();
                        }
                        if delegate.anchor.is_none() {
                            delegate.anchor = Some(anchor);
                        }
                    } else if modifiers.secondary() {
                        if !delegate.selected.insert(ix) {
                            delegate.selected.remove(&ix);

                            table.clear_selection(cx);
                        }
                        table.delegate_mut().anchor = Some(ix);
                    } else {
                        delegate.selected = HashSet::from([ix]);
                        delegate.anchor = Some(ix);
                    }
                    table.delegate_mut().cursor = Some(ix);
                    table.delegate_mut().sel_gen += 1;
                    table.delegate().publish_selection(cx);
                    cx.notify();
                });
                cx.notify();
            }

            TableEvent::DoubleClickedRow(ix) => {
                let ix = *ix;
                let (is_track, album, name) = {
                    let delegate = self.table.read(cx).delegate();
                    let album = delegate
                        .head_group(ix)
                        .map(|g| delegate.ids_of(delegate.group_members(g), cx))
                        .unwrap_or_default();
                    let name = delegate
                        .head_group(ix)
                        .and_then(|g| delegate.head_name(g, cx));
                    (delegate.track_at(ix).is_some(), album, name)
                };
                if is_track {
                    self.play_from(ix, cx);
                } else if !album.is_empty() {
                    self.play_ids(album, name, cx);
                }
            }
            TableEvent::ColumnWidthsChanged(widths) => {
                let widths = widths.clone();
                self.table.update(cx, |table, _| {
                    let delegate = table.delegate_mut();
                    for (column, width) in delegate.columns.iter_mut().zip(widths) {
                        // A drag moves a filling column's own width by as much as it moved the
                        // drawn one.
                        if let Some(own) = delegate.fill.get_mut(column.key.as_ref()) {
                            *own = (*own + f32::from(width - column.width)).max(FILL_MIN);
                        }
                        column.width = width;
                    }
                });
                self.request_layout_save(cx);
            }

            TableEvent::MoveColumn(..) => self.request_layout_save(cx),
            _ => {}
        }
    }

    fn column_specs(&self, cx: &App) -> Vec<ColumnSpec> {
        let delegate = self.table.read(cx).delegate();
        delegate
            .columns
            .iter()
            .map(|column| {
                let own = delegate.fill.get(column.key.as_ref()).copied();
                ColumnSpec {
                    key: column.key.to_string(),
                    width: own.unwrap_or(f32::from(column.width)),
                    label: delegate.labels.get(column.key.as_ref()).cloned(),
                    fill: own.is_some(),
                }
            })
            .collect()
    }

    fn config(&self, cx: &App) -> LibraryConfig {
        let delegate = self.table.read(cx).delegate();
        let orders = delegate.orders.clone();
        let similar = delegate.similar_desc;
        let collapsed = delegate.collapsed.clone();
        LibraryConfig {
            chrome: self.chrome.clone(),
            query: self.query.clone(),
            search: self.show_search,
            query_source: self.query_source,
            row_height: Some(self.row_height),
            head_height: Some(self.head_height),
            row_spacing: self.row_spacing,
            head_text: self.head_text,
            density: None,
            headers: self.headers,
            group_by: self.group_by,
            group_search_results: self.group_search_results,
            collapsed,
            column_layout: self.column_specs(cx),
            orders,
            similar,
            sort_key: None,
            sort_desc: false,
            sort_button: self.sort_button,
            scroll_row: self.scroll_row(cx),
            follow_playing: self.follow_playing,
            select_playing: self.select_playing,
            resume_playing: self.resume_playing,
            smooth_follow: self.smooth_follow,
            art_rounding: self.art_rounding,
            art_side: self.art_side,
            art_margin: self.art_margin,
            header_gap_above: self.header_gap_above,
            header_gap_below: self.header_gap_below,
            header_art: self.header_art,
            portrait_circle: self.portrait_circle,
            genre_face: self.genre_face,
            header_flush: self.header_flush,
            header_compact: self.header_compact.clone(),
            header_lines: self.header_lines.clone(),
            header_year: None,
            header_details: None,
            compact_plays: self.compact_plays,
            source_icon: self.source_icon,
            stripes: self.stripes,
            row_borders: self.row_borders,
            column_headers: self.column_headers,
            sort_on_click: self.sort_on_click,
        }
    }

    /// The list never reports child bounds to its base handle, so this walks the pixel
    /// offset over the rows' own heights.
    fn scroll_row(&self, cx: &App) -> usize {
        if let Some(row) = self.restore_scroll {
            return row;
        }
        let table = self.table.read(cx);
        if let Some(ix) = table.vertical_scroll_handle.deferred_item_index() {
            return ix;
        }
        let offset = -table.vertical_scroll_handle.base_handle().offset().y;
        if offset <= px(0.) {
            return 0;
        }
        // A dump save runs outside the render, so the thread-local panel scale isn't set.
        let panel_scale = self
            .chrome
            .theme
            .font_scale
            .map(|s| s.clamp(palette::PANEL_FONT_SCALE_MIN, palette::PANEL_FONT_SCALE_MAX))
            .unwrap_or(1.0);
        let scale = palette::font_scale() * panel_scale;
        if scale <= 0. {
            return 0;
        }

        let delegate = table.delegate();
        let lines = delegate.head_lines.len().max(1);
        let stride = px(self.row_height + self.row_spacing) * scale;
        let mut y = px(0.);
        for (ix, row) in delegate.view.iter().enumerate() {
            y += match *row {
                Row::Head(_, line) => {
                    let mut h = self.head_height;
                    if line == 0 {
                        h += self.header_gap_above;
                    }
                    if line as usize + 1 >= lines {
                        h += self.header_gap_below;
                    }
                    px(h) * scale
                }
                _ => stride,
            };
            if y > offset {
                return ix;
            }
        }
        delegate.view.len().saturating_sub(1)
    }

    fn toggle_column(&mut self, key: &'static str, cx: &mut Context<Self>) {
        let Some(def) = column_def(key) else { return };
        let mut sort_cleared = false;
        self.table.update(cx, |table, cx| {
            let delegate = table.delegate_mut();
            if let Some(ix) = delegate.columns.iter().position(|c| c.key.as_ref() == key) {
                // Never drop the last column: an empty table has no header to bring one back from.
                if delegate.columns.len() > 1 {
                    delegate.columns.remove(ix);
                    delegate.fill.remove(key);

                    // A sort with no header left to show it or to end it goes with the column.
                    sort_cleared = delegate.forget_sort(key);
                }
            } else {
                let label: SharedString = match delegate.labels.get(def.key) {
                    Some(label) => label.clone().into(),
                    None => def.label.into(),
                };
                let column = Column::new(def.key, label).width(px(def.default_width));

                let column = if columns::sortable(def.key) {
                    column.sort(ColumnSort::Default)
                } else {
                    column
                };
                delegate.columns.push(if def.right {
                    column.text_right()
                } else {
                    column
                });
                delegate.mark_sorts();
            }
            table.refresh(cx);
        });
        if sort_cleared {
            self.refresh_view(cx);
        }
        self.columns_shown = self.shown_columns(cx);

        self.refresh_similarity(cx);
        self.refresh_title_bar(cx);
        self.request_layout_save(cx);
    }

    fn set_column_label(&mut self, key: String, label: Option<String>, cx: &mut Context<Self>) {
        self.table.update(cx, |table, cx| {
            let delegate = table.delegate_mut();
            match label.clone() {
                Some(label) => delegate.labels.insert(key.clone(), label),
                None => delegate.labels.remove(&key),
            };

            if let Some(column) = delegate.columns.iter_mut().find(|c| c.key.as_ref() == key) {
                column.name = match label.clone() {
                    Some(label) => label.into(),
                    None => column_def(&key)
                        .map_or_else(SharedString::default, |def| SharedString::from(def.label)),
                };
            }
            table.refresh(cx);
        });
        self.request_layout_save(cx);
    }

    fn column_label(&self, key: &str, cx: &App) -> Option<String> {
        self.table.read(cx).delegate().labels.get(key).cloned()
    }

    fn open_column_rename(&mut self, key: String, cx: &mut Context<Self>) {
        if let Some((open_key, handle)) = self.column_rename.take() {
            if open_key == key {
                if handle
                    .update(cx, |_, window, _| window.activate_window())
                    .is_ok()
                {
                    self.column_rename = Some((open_key, handle));
                    return;
                }
            } else {
                handle
                    .update(cx, |_, window, _| window.remove_window())
                    .ok();
            }
        }
        let Some(def) = column_def(&key) else { return };
        let current = self.column_label(&key, cx).unwrap_or_default();
        let title = {
            let key = key.clone();
            move || {
                let column = column_def(&key).map_or("", |def| def.label);
                rox_i18n::t!("library-column-rename-window-title", column = column)
            }
        };
        let bounds = gpui::Bounds::centered(None, gpui::size(px(380.), px(205.)), cx);
        let state = self.state.clone();
        let panel = cx.weak_entity();
        let handle = panel::open_child_window(cx, title, bounds, None, {
            let key = key.clone();
            move |window, cx| {
                cx.new(|cx| {
                    ColumnRenameWindow::new(panel, state, key, def.label, current, window, cx)
                })
            }
        });
        self.column_rename = Some((key, handle));
    }

    fn set_sort_on_click(&mut self, on: bool, cx: &mut Context<Self>) {
        self.sort_on_click = on;
        self.table.update(cx, |table, cx| {
            table.sortable = !on;

            table.col_movable = !on;
            table.delegate_mut().sort_on_click = on;

            table.refresh(cx);
        });
        cx.notify();
        self.request_layout_save(cx);
    }

    /// gpui can't gate `on_drag` on a modifier, so the column drag only arms while Alt is held.
    fn set_alt(&mut self, alt: bool, cx: &mut Context<Self>) {
        if !self.sort_on_click {
            return;
        }
        self.table.update(cx, |table, cx| {
            if table.col_movable == alt {
                return;
            }
            table.col_movable = alt;
            cx.notify();
        });
    }

    fn shown_columns(&self, cx: &App) -> HashSet<String> {
        self.table
            .read(cx)
            .delegate()
            .columns
            .iter()
            .map(|c| c.key.to_string())
            .collect()
    }

    fn column_defs(&self, cx: &App) -> Vec<&'static ColumnDef> {
        let library = self.state.library.read(cx);
        let shown = self.columns_shown.iter().map(|key| key.as_ref());

        columns::listed(library.projection().map(|p| &**p), shown)
    }

    fn column_choices(&self, cx: &App) -> Vec<Choice<Self>> {
        choices_of(self.column_defs(cx))
    }

    fn column_checklist(&self, cx: &mut Context<Self>) -> Div {
        let shown = self.shown_columns(cx);
        let entries = self.column_defs(cx).into_iter().map(|def| {
            let key = def.key;
            let on = shown.contains(key);
            let toggle = cx
                .listener(move |this, _: &gpui::MouseDownEvent, _, cx| this.toggle_column(key, cx));
            (
                def.group,
                (track_columns::check_line(def.label.into(), on, toggle), on),
            )
        });

        track_columns::grouped_checklist(entries)
    }

    fn reset_columns(&mut self, cx: &mut Context<Self>) {
        self.table.update(cx, |table, cx| {
            let delegate = table.delegate_mut();

            delegate.columns = track_columns(&[], &delegate.labels);
            delegate.fill.clear();
            delegate.mark_sorts();
            table.refresh(cx);
        });
        self.columns_shown = self.shown_columns(cx);
        self.refresh_title_bar(cx);
        self.request_layout_save(cx);
    }

    /// The dock never sees column changes, so bounce a LayoutChanged for the debounced save.
    fn request_layout_save(&self, cx: &mut Context<Self>) {
        if let Some(tabs) = self.tab_panel.as_ref().and_then(|w| w.upgrade()) {
            tabs.update(cx, |_, cx| cx.emit(PanelEvent::LayoutChanged));
        }
    }

    /// The title bar only repaints when the tab panel is notified.
    fn refresh_title_bar(&self, cx: &mut App) {
        if let Some(tabs) = self.tab_panel.as_ref().and_then(|tabs| tabs.upgrade()) {
            tabs.update(cx, |_, cx| cx.notify());
        }
    }

    fn play_from(&mut self, ix: usize, cx: &mut Context<Self>) {
        let player = self.state.player.read(cx);
        if player.shuffle() && player.shuffle_mode() != ShuffleMode::Albums {
            self.play_shuffled_from(ix, cx);
            return;
        }
        let window = {
            let delegate = self.table.read(cx).delegate();
            delegate.order_pos(ix).and_then(|pos| {
                let (range, start) = play_window(delegate.order.len(), pos, QUEUE_CAP)?;
                let ids = delegate.ids_of(&delegate.order[range], cx);
                Some(if delegate.repeats {
                    window_once(ids, start)
                } else {
                    (ids, start)
                })
            })
        };
        let Some((ids, start)) = window else { return };
        self.play_ids_at(ids, start, cx);
    }

    /// Plays exactly `ids`: a header's group by its `name`, or a selection.
    fn play_ids(&mut self, ids: Vec<i64>, name: Option<String>, cx: &mut Context<Self>) {
        self.play_scoped(ids, None, name, cx);
    }

    fn play_ids_at(&mut self, ids: Vec<i64>, start: usize, cx: &mut Context<Self>) {
        let name = rox_i18n::t!("panel-title-library").to_string();
        self.play_scoped(ids, Some(start), Some(name), cx);
    }

    /// Plays all of `ids`, or from the track at `start`, and follows on through the view.
    fn play_scoped(
        &mut self,
        ids: Vec<i64>,
        start: Option<usize>,
        name: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let (result, scope) = {
            let delegate = self.table.read(cx).delegate();
            let Some(projection) = delegate.projection(cx) else {
                return;
            };

            let order: Vec<i64> = delegate
                .order
                .iter()
                .map(|&row| projection.db_id[row as usize])
                .collect();
            let order = if delegate.repeats {
                first_places(order)
            } else {
                order
            };
            (
                self.state.library.read(cx).keys_for(&ids),
                continuation::Scope::View(order.into()),
            )
        };
        match result {
            Ok(keys) => self.state.player.update(cx, |player, cx| {
                match start {
                    Some(start) => player.play_at(keys, start, cx),
                    None => player.play_whole(keys, cx),
                }

                player.set_scope(scope);
                if let Some(name) = name {
                    player.set_played_from(name);
                }
            }),
            Err(e) => {
                self.error = Some(crate::catalog::read_failed(e));
                cx.notify();
                self.refresh_title_bar(cx);
            }
        }
    }

    fn play_similar(
        &mut self,
        id: i64,
        title: String,
        origin: AnyWindowHandle,
        cx: &mut Context<Self>,
    ) {
        let (library, player) = (self.state.library.clone(), self.state.player.clone());
        let key = library
            .read(cx)
            .keys_for(&[id])
            .ok()
            .and_then(|keys| keys.into_iter().next());
        let station = key.and_then(|key| {
            rox_services::plugins::play_similar_to_key(library.clone(), player.clone(), &key, cx)
        });

        let Some(task) = station else {
            player.update(cx, |player, cx| player.play_similar_to(id, &library, cx));
            return;
        };

        cx.spawn(async move |_, cx| {
            let Err(e) = task.await else {
                return;
            };

            cx.update(|cx| {
                Toast::new(Tone::Bad, e)
                    .title(rox_i18n::t!("source-browser-similar-failed", title = title))
                    .post(origin, cx);
            })
            .ok();
        })
        .detach();
    }

    fn play_shuffled(&mut self, mut ids: Vec<i64>, cx: &mut Context<Self>) {
        ids.truncate(QUEUE_CAP);
        self.state
            .player
            .update(cx, |player, _| player.set_shuffle(true));
        self.play_ids_at(ids, 0, cx);
    }

    fn play_shuffled_from(&mut self, ix: usize, cx: &mut Context<Self>) {
        let ids = {
            let delegate = self.table.read(cx).delegate();
            let order = &delegate.order;
            let picked = delegate.order_pos(ix);
            let medleys = self.state.player.read(cx).keep_groupings();
            let rows: Vec<u32> = match delegate.projection(cx).filter(|_| medleys) {
                Some(projection) => {
                    // Listed twice, a track would split the medley it's in.
                    let mut seen = HashSet::new();
                    let once: Vec<u32> = order
                        .iter()
                        .copied()
                        .filter(|&row| !delegate.repeats || seen.insert(row))
                        .collect();
                    let picked = picked
                        .and_then(|pos| order.get(pos))
                        .and_then(|row| once.iter().position(|held| held == row));

                    whole_pick::shuffled(projection, &once, picked, SHUFFLE_SEED + 1)
                }
                None => shuffle_seed(order.len(), picked, SHUFFLE_SEED)
                    .into_iter()
                    .map(|pos| order[pos])
                    .collect(),
            };
            let ids = delegate.ids_of(&rows, cx);
            if delegate.repeats {
                first_places(ids)
            } else {
                ids
            }
        };
        self.play_shuffled(ids, cx);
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
                self.refresh_title_bar(cx);
            }

            SearchEvent::Dismissed => {
                window.focus(&self.focus);
                cx.notify();
                self.refresh_title_bar(cx);
            }
            SearchEvent::Submitted => {}
        }
    }

    fn search_box(&self, _window: &Window, cx: &mut Context<Self>) -> Div {
        self.search.update(cx, |search, cx| search.element(cx))
    }

    fn toolbar(
        &self,
        order: Option<AnyElement>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        div()
            .flex_none()
            .h(px(36.))
            .px(tokens::SPACE_SM)
            .gap(tokens::SPACE_SM)
            .flex()
            .flex_row()
            .items_center()
            .bg(palette::bg_toolbar())
            .border_b_1()
            .border_color(palette::border())
            .when(self.show_search, |d| {
                d.child(self.search_box(window, cx).flex_1())
            })
            .when_some(self.error.clone(), |d, error| {
                d.child(
                    div()
                        .flex_none()
                        .text_color(palette::text_muted())
                        .child(error),
                )
            })
            .when(order.is_some() && !self.show_search, |d| {
                d.child(div().flex_1())
            })
            .children(order)
    }

    /// Whether this list follows the selection and nothing is selected.
    fn awaits_selection(&self) -> bool {
        self.query_source == QuerySource::Selection && self.selection_ids.is_empty()
    }

    /// Whether this list shows what the selection holds, for an arrangement deciding whether
    /// to hand it a selection again.
    pub fn follows_selection(&self) -> bool {
        self.query_source == QuerySource::Selection
    }

    fn track_list(&self) -> impl IntoElement + use<> {
        Table::new(&self.table)
            .stripe(self.stripes)
            .row_borders(self.row_borders)
            .header_visible(self.column_headers)
            .bordered(false)
            // The widget's overlay would swap the bottom hairline for a ring the row clip eats
            // (vendor patch).
            .row_selection_style(false)
            .row_spacing(px(self.row_spacing))
            // A custom size is the row height itself (vendor patch).
            .with_size(Size::Size(px(self.row_height)))
    }

    fn set_row_height(&mut self, height: f32, cx: &mut Context<Self>) {
        if self.row_height == height {
            return;
        }
        self.row_height = height;
        self.table
            .update(cx, |table, _| table.delegate_mut().row_height = height);
        self.refresh_view(cx);
        cx.notify();
        self.refresh_title_bar(cx);
    }

    fn set_row_spacing(&mut self, spacing: f32, cx: &mut Context<Self>) {
        if self.row_spacing == spacing {
            return;
        }
        self.row_spacing = spacing;
        self.table
            .update(cx, |table, _| table.delegate_mut().row_spacing = spacing);
        self.refresh_view(cx);
        cx.notify();
    }

    fn set_head_text(&mut self, size: f32, cx: &mut Context<Self>) {
        if self.head_text == size {
            return;
        }
        self.head_text = size;
        self.table
            .update(cx, |table, _| table.delegate_mut().head_text = size);
        cx.notify();
    }

    fn set_head_height(&mut self, height: f32, cx: &mut Context<Self>) {
        if self.head_height == height {
            return;
        }
        self.head_height = height;
        self.table
            .update(cx, |table, _| table.delegate_mut().head_height = height);
        cx.notify();
    }

    fn set_header_gap_above(&mut self, gap: f32, cx: &mut Context<Self>) {
        if self.header_gap_above == gap {
            return;
        }
        self.header_gap_above = gap;
        self.table
            .update(cx, |table, _| table.delegate_mut().header_gap_above = gap);
        cx.notify();
    }

    fn set_header_gap_below(&mut self, gap: f32, cx: &mut Context<Self>) {
        if self.header_gap_below == gap {
            return;
        }
        self.header_gap_below = gap;
        self.table
            .update(cx, |table, _| table.delegate_mut().header_gap_below = gap);
        cx.notify();
    }

    fn set_art_side(&mut self, side: ArtSide, cx: &mut Context<Self>) {
        if self.art_side == side {
            return;
        }
        self.art_side = side;
        self.table.update(cx, |table, cx| {
            table.delegate_mut().art_side = side;
            cx.notify();
        });
        cx.notify();
    }

    fn set_art_margin(&mut self, margin: f32, cx: &mut Context<Self>) {
        if self.art_margin == margin {
            return;
        }
        self.art_margin = margin;
        self.table.update(cx, |table, cx| {
            table.delegate_mut().art_margin = margin;
            cx.notify();
        });
        cx.notify();
    }

    fn set_headers(&mut self, headers: Headers, cx: &mut Context<Self>) {
        if self.headers == headers {
            return;
        }
        self.headers = headers;
        if headers != Headers::Off {
            self.head_style = headers;
        }
        let lines = effective_head_lines(headers, &self.header_compact, &self.header_lines);
        self.table.update(cx, |table, cx| {
            let delegate = table.delegate_mut();
            delegate.headers = headers;
            delegate.head_lines = lines;
            delegate.mark_sorts();
            table.refresh(cx);
        });
        self.sync_order_control(cx);
        self.refresh_view(cx);
        cx.notify();
        self.refresh_title_bar(cx);
    }

    fn set_head_lines(&mut self, rows: Vec<Vec<HeadPiece>>, cx: &mut Context<Self>) {
        self.header_lines_shown = rows.len().clamp(1, HEAD_LINE_SLOTS);
        for slot in 0..HEAD_LINE_SLOTS {
            if let Some(line) = self.header_lines.get_mut(slot) {
                *line = rows.get(slot).cloned().unwrap_or_default();
            }
        }
        self.sync_head_lines(cx);
    }

    fn set_head_compact(&mut self, items: Vec<HeadPiece>, cx: &mut Context<Self>) {
        self.header_compact = items;
        self.sync_head_lines(cx);
    }

    fn sync_head_lines(&mut self, cx: &mut Context<Self>) {
        let lines = effective_head_lines(self.headers, &self.header_compact, &self.header_lines);
        self.table
            .update(cx, |table, _| table.delegate_mut().head_lines = lines);
        self.refresh_view(cx);
        cx.notify();
    }

    fn set_compact_plays(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.compact_plays == on {
            return;
        }
        self.compact_plays = on;
        self.table.update(cx, |table, cx| {
            table.delegate_mut().compact_plays = on;
            cx.notify();
        });
        cx.notify();
    }

    fn set_source_icon(&mut self, on: bool, cx: &mut Context<Self>) {
        self.source_icon = on;
        self.table.update(cx, |table, cx| {
            table.delegate_mut().source_icon = on;
            cx.notify();
        });
        cx.notify();
    }

    fn set_group_by(&mut self, group_by: Kind, cx: &mut Context<Self>) {
        if self.group_by == group_by {
            return;
        }
        self.group_by = group_by;
        self.table.update(cx, |table, cx| {
            let delegate = table.delegate_mut();
            delegate.group_by = group_by;
            delegate.mark_sorts();
            table.refresh(cx);
        });
        self.sync_order_control(cx);
        self.refresh_view(cx);
        cx.notify();
        self.refresh_title_bar(cx);
    }

    /// Has the sort list hold the orders of what the list shows: its groups', or its
    /// tracks' when it shows none.
    /// Shows the table under the orders its delegate holds, and has the layout saved.
    fn order_changed(&mut self, cx: &mut Context<Self>) {
        self.sync_order_control(cx);
        self.refresh_view(cx);
        cx.notify();
        self.refresh_title_bar(cx);
        self.request_layout_save(cx);
    }

    fn sync_order_control(&mut self, cx: &mut Context<Self>) {
        let delegate = self.table.read(cx).delegate();
        let listed = delegate.listed();
        if self.order_control.read(cx).kind() == listed {
            return;
        }

        let order = delegate.order_of(listed);
        self.order_control.update(cx, |control, cx| {
            control.relist(listed, Cut::of(listed), &order, cx);
        });
        cx.notify();
        self.refresh_title_bar(cx);
    }

    fn set_group_search_results(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.group_search_results == on {
            return;
        }
        self.group_search_results = on;
        self.table.update(cx, |table, cx| {
            let delegate = table.delegate_mut();
            delegate.group_search_results = on;
            delegate.mark_sorts();
            table.refresh(cx);
        });
        self.sync_order_control(cx);
        self.refresh_view(cx);
        cx.notify();
    }

    fn layout_section(&mut self, q: &Query, cx: &mut Context<Self>) -> Section {
        let header_mode = self.headers;
        Section::bare(q, |rows| {
            let rows = rows.keyed(
                "library-headers",
                &["off", "compact", "expanded"],
                panel::choices_shared(
                    &[
                        (rox_i18n::t!("headers-off"), Headers::Off),
                        (rox_i18n::t!("headers-compact"), Headers::Compact),
                        (rox_i18n::t!("headers-expanded"), Headers::Expanded),
                    ],
                    header_mode,
                    |this: &mut Self, headers, cx| this.set_headers(headers, cx),
                    cx,
                ),
            );

            let rows = rows.when(header_mode != Headers::Off, |rows| {
                let named = [
                    "album",
                    "artist",
                    "genre",
                    "year",
                    "original year",
                    "composer",
                ];
                let texts = TextTag::SHOWN.map(|tag| tag.column().replace('_', " "));
                let keywords: Vec<&str> = named
                    .into_iter()
                    .chain(texts.iter().map(String::as_str))
                    .collect();

                // A line of choices per column group, since one row of them all overflows.
                let lines = group_lines().into_iter().map(|(column_group, entries)| {
                    let options: Vec<_> = entries
                        .into_iter()
                        .filter_map(|(_, kind)| kind)
                        .map(|kind| (group_label(Some(kind)), kind))
                        .collect();

                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(tokens::SPACE_SM)
                        .child(
                            div()
                                .w(px(84.))
                                .flex_none()
                                .text_xs()
                                .text_color(palette::text_muted())
                                .child(column_group.label()),
                        )
                        .child(panel::choices_shared(
                            &options,
                            self.group_by,
                            |this: &mut Self, group_by, cx| this.set_group_by(group_by, cx),
                            cx,
                        ))
                });

                // A block, as Header Lines is. Beside its label the lines sit against the row's
                // far edge, and the group names hang loose in the middle.
                rows.block(
                    "library-group-by",
                    &keywords,
                    div()
                        .flex()
                        .flex_col()
                        .gap(tokens::SPACE_XS)
                        .children(lines),
                )
            });

            let rows = rows.when(header_mode == Headers::Compact, |rows| {
                rows.block(
                    "library-header-row",
                    &["pieces", "order"],
                    panel::arrange_editor(
                        "library-head-compact",
                        group_head::PIECES,
                        &self.header_compact,
                        |this: &mut Self, items, cx| this.set_head_compact(items, cx),
                        cx,
                    ),
                )
            });

            rows.when(header_mode == Headers::Expanded, |rows| {
                let open = self.header_lines_shown.clamp(1, HEAD_LINE_SLOTS);
                rows.block(
                    "library-header-lines",
                    &["pieces", "order"],
                    panel::arrange_rows_editor(
                        "library-head-lines",
                        group_head::PIECES,
                        &self.header_lines[..open],
                        Some(HEAD_LINE_SLOTS),
                        |this: &mut Self, rows, cx| this.set_head_lines(rows, cx),
                        cx,
                    ),
                )
            })
        })
    }
}

impl EventEmitter<PanelEvent> for LibraryPanel {}

impl Focusable for LibraryPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl QueryFilter for LibraryPanel {
    fn query_fields(&self) -> QueryFields<'_> {
        QueryFields {
            shared: &self.state.query,
            selection: &self.state.selection,
            query_box: &self.search,
            source: self.query_source,
            query: &self.query,
            box_shown: self.show_search,
            selection_ids: &self.selection_ids,
        }
    }

    fn query_fields_mut(&mut self) -> QueryFieldsMut<'_> {
        QueryFieldsMut {
            source: &mut self.query_source,
            query: &mut self.query,
            box_shown: &mut self.show_search,
            resync: &mut self.resync_box,
            selection_ids: &mut self.selection_ids,
        }
    }

    fn rebuild_query_view(&mut self, cx: &mut Context<Self>) {
        self.refresh_view_debounced(cx);
    }

    fn after_query_change(&mut self, cx: &mut Context<Self>) {
        self.refresh_title_bar(cx);
    }
}

impl Panel for LibraryPanel {
    fn panel_name(&self) -> &'static str {
        "library"
    }

    rox_panel_api::opens_settings!();

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        panel::title_text(
            self.chrome.title.as_deref(),
            rox_i18n::t!("panel-title-library"),
        )
    }

    fn tab_name(&self, _cx: &App) -> Option<SharedString> {
        self.chrome.title.clone().map(SharedString::from)
    }

    fn title_suffix(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        let order = self.order_button(window, cx);
        if !self.show_search && self.error.is_none() && order.is_none() {
            return None;
        }
        Some(
            div()
                .flex()
                .flex_row()
                .items_center()
                .flex_none()
                .gap(tokens::SPACE_SM)
                .when(self.show_search, |d| {
                    d.child(self.search_box(window, cx).w(px(180.)))
                })
                .when_some(self.error.clone(), |d, error| {
                    d.child(
                        div()
                            .max_w(px(240.))
                            .truncate()
                            .text_color(palette::text_muted())
                            .child(error),
                    )
                })
                .children(order),
        )
    }

    fn locked(&self, _cx: &App) -> bool {
        self.chrome.locked
    }

    fn inner_padding(&self, _cx: &App) -> bool {
        false
    }

    fn min_size(&self, _cx: &App) -> gpui::Size<gpui::Pixels> {
        crate::panel::chrome_min_size(
            &self.chrome,
            gpui::size(
                rox_dock::resizable::PANEL_MIN_SIZE,
                rox_dock::resizable::PANEL_MIN_SIZE,
            ),
        )
    }

    fn max_size(&self, cx: &App) -> gpui::Size<gpui::Pixels> {
        crate::panel::chrome_max_size(&self.chrome, self.min_size(cx))
    }

    fn dump(&self, cx: &App) -> PanelState {
        let config = self.config(cx);
        let mut state = PanelState::new(self);
        state.info =
            PanelInfo::panel(serde_json::to_value(config).unwrap_or(serde_json::Value::Null));
        state
    }

    fn on_added_to(
        &mut self,
        tab_panel: WeakEntity<TabPanel>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tab_panel = Some(tab_panel.clone());
        self._tabs_changed = tab_panel
            .upgrade()
            .map(|tabs| cx.observe(&tabs, |_, _, cx| cx.notify()));
        self.state
            .tab_hosts
            .update(cx, |hosts, _| hosts.report(tab_panel));
    }

    fn on_removed(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        self.tab_panel = None;
        self._tabs_changed = None;
    }

    fn toolbar_buttons(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Vec<Button>> {
        Some(vec![panel::jump_button(
            rox_i18n::t!("library-jump-to-playing"),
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
        let weak_f = cx.entity().downgrade();
        let weak_s = cx.entity().downgrade();
        let follow = self.follow_playing;
        let select = self.select_playing;

        let menu = menu
            .check_side(Side::Right)
            .item(
                PopupMenuItem::new(rox_i18n::t!("library-jump-to-playing"))
                    .icon(Icon::default().path(icons::DISC))
                    .on_click(move |_, _, cx| {
                        if let Some(this) = weak.upgrade() {
                            this.update(cx, |this, cx| this.jump_to_playing(cx));
                        }
                    }),
            )
            .item(
                PopupMenuItem::new(rox_i18n::t!("tracking-follow"))
                    .icon(Icon::default().path(icons::LOCATE))
                    .checked(follow)
                    .on_click(move |_, _, cx| {
                        if let Some(this) = weak_f.upgrade() {
                            this.update(cx, |this, cx| this.toggle_follow_playing(cx));
                        }
                    }),
            )
            .item(
                PopupMenuItem::new(rox_i18n::t!("tracking-select"))
                    .icon(Icon::default().path(icons::LIST_CHECKS))
                    .checked(select)
                    .on_click(move |_, _, cx| {
                        if let Some(this) = weak_s.upgrade() {
                            this.update(cx, |this, cx| this.toggle_select_playing(cx));
                        }
                    }),
            );

        // The flyouts build off the panel's copies, never the table: this menu also builds
        // inside the row context menu, mid-table-update.
        let menu = menu.separator().label(rox_i18n::t!("library-menu-display"));

        let panel = cx.entity();
        let choices = self.column_choices(cx);
        let submenu = PopupMenu::build(window, cx, move |submenu, window, cx| {
            track_columns::group_submenus(submenu, choices, &panel, window, cx)
        });
        let menu = menu.item(PopupMenuItem::submenu(
            rox_i18n::t!("library-columns"),
            submenu,
        ));

        let weak_h = cx.entity().downgrade();
        let menu = menu.item(
            PopupMenuItem::new(rox_i18n::t!("library-column-headers"))
                .checked(self.column_headers)
                .on_click(move |_, _, cx| {
                    if let Some(this) = weak_h.upgrade() {
                        this.update(cx, |this, cx| {
                            this.column_headers = !this.column_headers;
                            cx.notify();
                        });
                    }
                }),
        );

        let panel = cx.entity();
        let submenu = PopupMenu::build(window, cx, move |submenu, _, cx| {
            panel::follow_panel(&panel, cx);
            let mut submenu = submenu.check_side(Side::Right);
            for (headers, name) in [
                (Headers::Off, rox_i18n::t!("headers-off")),
                (Headers::Compact, rox_i18n::t!("headers-compact")),
                (Headers::Expanded, rox_i18n::t!("headers-expanded")),
            ] {
                submenu = submenu.item(panel::check_row(
                    name,
                    None,
                    move |this: &Self| this.headers == headers,
                    move |this, cx| this.set_headers(headers, cx),
                    &panel,
                ));
            }
            submenu
        });
        let mut menu = menu.item(PopupMenuItem::submenu(
            rox_i18n::t!("library-headers"),
            submenu,
        ));

        if self.headers != Headers::Off {
            let panel = cx.entity();
            let submenu = PopupMenu::build(window, cx, move |submenu, window, cx| {
                let choices = GROUPS
                    .iter()
                    .flatten()
                    .map(|&group_by| Choice {
                        label: group_label(Some(group_by)),
                        group: kind_group(Some(group_by)),
                        is_on: Rc::new(move |this: &Self| this.group_by == group_by),
                        toggle: Rc::new(move |this: &mut Self, cx: &mut Context<Self>| {
                            this.set_group_by(group_by, cx)
                        }),
                    })
                    .collect();

                track_columns::group_submenus(submenu, choices, &panel, window, cx)
            });
            menu = menu.item(PopupMenuItem::submenu(
                rox_i18n::t!("library-group-by"),
                submenu,
            ));
        }

        if let Some((any, all)) = self.folds {
            let weak = cx.entity().downgrade();
            let weak_e = cx.entity().downgrade();
            menu = menu
                .item(
                    PopupMenuItem::new(rox_i18n::t!("library-collapse-all"))
                        .icon(Icon::default().path(icons::MINIMIZE))
                        .disabled(all)
                        .on_click(move |_, _, cx| {
                            if let Some(this) = weak.upgrade() {
                                this.update(cx, |this, cx| this.set_all_collapsed(true, cx));
                            }
                        }),
                )
                .item(
                    PopupMenuItem::new(rox_i18n::t!("library-expand-all"))
                        .icon(Icon::default().path(icons::MAXIMIZE))
                        .disabled(!any)
                        .on_click(move |_, _, cx| {
                            if let Some(this) = weak_e.upgrade() {
                                this.update(cx, |this, cx| this.set_all_collapsed(false, cx));
                            }
                        }),
                );
        }

        let menu = crate::query::shared_query::search_flyout(
            menu,
            |this: &Self| this.query_source,
            |this: &Self| this.show_search,
            &cx.entity(),
            |this: &mut Self, source, cx| this.pick_query_source(source, cx),
            |this: &mut Self, on, cx| {
                this.show_search = on;
                this.refresh_view(cx);
                cx.notify();
                this.refresh_title_bar(cx);
            },
            window,
            cx,
        );

        let menu = rox_panel_api::order::shown_item(menu, &cx.entity());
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
                    (panel.state.clone(), panel.config(cx))
                };
                LibraryPanel::new(state, config, window, cx)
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

impl Render for LibraryPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = self.chrome.clone();
        panel::themed(&chrome, || self.body(window, cx))
    }
}

impl LibraryPanel {
    fn key_context(&self, cx: &App) -> Option<&'static str> {
        let delegate = self.table.read(cx).delegate();
        let on_head = delegate.collapsible
            && delegate
                .cursor
                .and_then(|ix| delegate.head_group(ix))
                .is_some();
        if on_head {
            return Some(panel::panel_nav_context(
                &self.type_ahead,
                self.type_ahead_at,
            ));
        }

        panel::type_ahead_context(&self.type_ahead, self.type_ahead_at)
    }

    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.resync_box {
            self.resync_box = false;
            self.sync_query_box(window, cx);
        }
        if self.select_due {
            cx.defer_in(window, |this, _, cx| this.select_playing(cx));
        }
        self.watch_similarity(cx);
        self.fit_columns(cx);

        let dt = self.glide_tick.elapsed().as_secs_f32().min(0.05);
        self.glide_tick = Instant::now();
        if let Some(row) = self.glide_to {
            let (handle, target, in_view) = {
                let table = self.table.read(cx);

                let target = table.row_bounds(row).and_then(|(y, h)| {
                    panel::glide_target_at(
                        table.vertical_scroll_handle.base_handle(),
                        gpui::Axis::Vertical,
                        y,
                        h,
                    )
                });
                (
                    table.vertical_scroll_handle.clone(),
                    target,
                    row < table.delegate().view.len(),
                )
            };
            match target {
                _ if !in_view => self.glide_to = None,
                Some(target)
                    if !panel::glide_step_axis(
                        handle.base_handle(),
                        gpui::Axis::Vertical,
                        target,
                        dt,
                    ) =>
                {
                    self.glide_to = None
                }

                _ => window.request_animation_frame(),
            }
        }

        let body = match self.state.library.read(cx).phase() {
            Phase::Empty { folders } => {
                library_wait::prompt(folders, &self.state.library).into_any_element()
            }

            Phase::Unopened => library_wait::unopened(&self.state.library, cx).into_any_element(),

            // A list that follows the selection is blank until something's picked, which reads
            // as broken beside the grid it follows.
            Phase::Filled if self.awaits_selection() => nothing_selected().into_any_element(),

            _ => self.track_list().into_any_element(),
        };

        let headerless = panel::draws_own_header(&self.tab_panel, cx.entity_id(), cx);
        let order = headerless.then(|| self.order_button(window, cx)).flatten();
        let order_anchor = self.order_anchor(window, cx);
        // The dock lays the panel out as a cached absolute root, where flex_1 has no flex parent.
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(palette::bg_panel())
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &FocusSearch, window, cx| {
                crate::query::search::focus_own(this.show_search, &this.search, window, cx)
            }))
            .when_some(self.key_context(cx), |d, context| d.key_context(context))
            .capture_any_mouse_down(cx.listener(|this, _, _, cx| {
                this.clear_type_ahead(cx);
            }))
            .on_action(cx.listener(|this, _: &TypeAheadNext, _, cx| this.type_step(false, cx)))
            .on_action(cx.listener(|this, _: &TypeAheadPrev, _, cx| this.type_step(true, cx)))
            .on_action(cx.listener(|this, _: &JumpToPlaying, _, cx| this.jump_to_playing(cx)))
            .on_action(cx.listener(|this, _: &PickOrder, window, cx| {
                this.pick_order(window, cx);
                this.refresh_title_bar(cx);
            }))
            .on_key_down(
                cx.listener(|this, event, window, cx| this.on_panel_key(event, window, cx)),
            )
            .on_modifiers_changed(cx.listener(|this, event: &ModifiersChangedEvent, _, cx| {
                this.set_alt(event.modifiers.alt, cx);
            }))
            .on_scroll_wheel(cx.listener(|this, _: &ScrollWheelEvent, _, cx| {
                this.touch_resume(cx);
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.touch_resume(cx)),
            )
            .when(
                headerless && (self.show_search || self.error.is_some() || order.is_some()),
                |d| d.child(self.toolbar(order, window, cx)),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .child(body)
                    // The table paints the root color over the panel's own.
                    .child(panel::scroll_fades(
                        self.table.read(cx).vertical_scroll_handle.base_handle(),
                        gpui::Axis::Vertical,
                    ))
                    .children(panel::type_ahead_overlay(
                        &self.type_ahead_display(),
                        self.type_ahead_at,
                    ))
                    .child(self.width_probe(cx)),
            )
            .children(order_anchor)
    }

    /// Notes the width the list lays out at, and draws again when it moved while a column
    /// fills.
    fn width_probe(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let width = self.width.clone();
        let filling = !self.table.read(cx).delegate().fill.is_empty();
        let weak = cx.entity().downgrade();
        canvas(
            move |bounds, window, _| {
                let now = f32::from(bounds.size.width);
                if (width.get() - now).abs() < 0.5 {
                    return;
                }
                width.set(now);
                if filling {
                    window.on_next_frame(move |_, cx| {
                        weak.update(cx, |_, cx| cx.notify()).ok();
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }

    /// Shares the room the columns leave between the ones that fill.
    fn fit_columns(&mut self, cx: &mut Context<Self>) {
        // A hair under the width, or rounding brings up a sideways scrollbar.
        let room = self.width.get() - 2.;
        if room <= 0. {
            return;
        }

        self.table.update(cx, |table, cx| {
            let delegate = table.delegate_mut();
            if delegate.fill.is_empty() {
                return;
            }

            let spans: Vec<(f32, bool)> = delegate
                .columns
                .iter()
                .map(|column| match delegate.fill.get(column.key.as_ref()) {
                    Some(own) => (*own, true),
                    None => (f32::from(column.width), false),
                })
                .collect();
            let widths = filled_widths(&spans, room);
            let moved = delegate
                .columns
                .iter()
                .zip(&widths)
                .any(|(column, width)| (f32::from(column.width) - width).abs() >= 0.5);
            if !moved {
                return;
            }

            for (column, width) in delegate.columns.iter_mut().zip(widths) {
                column.width = px(width);
            }
            table.refresh(cx);
        });
    }

    fn toggle_fill(&mut self, key: String, cx: &mut Context<Self>) {
        self.table.update(cx, |table, cx| {
            let delegate = table.delegate_mut();
            let Some(column) = delegate.columns.iter_mut().find(|c| c.key.as_ref() == key) else {
                return;
            };

            match delegate.fill.remove(&key) {
                Some(own) => column.width = px(own),
                None => {
                    delegate.fill.insert(key, f32::from(column.width));
                }
            }
            table.refresh(cx);
        });
        self.request_layout_save(cx);
        cx.notify();
    }
}

impl Ordered for LibraryPanel {
    fn order(&self, cx: &App) -> Order {
        let delegate = self.table.read(cx).delegate();

        delegate.order_of(delegate.listed())
    }

    fn order_control(&self) -> &Entity<OrderControl> {
        &self.order_control
    }

    fn set_order(&mut self, order: Order, cx: &mut Context<Self>) {
        self.table.update(cx, |table, cx| {
            let delegate = table.delegate_mut();
            // Picking an order ends a sort by likeness, and the list goes back into its
            // groups. The order is theirs then.
            delegate.similar_desc = None;
            let listed = delegate.listed();
            delegate.set_order(listed, order);
            table.refresh(cx);
        });
        self.order_changed(cx);
    }

    fn keeps(&self, _: Kind, _: &App) -> bool {
        true
    }

    fn keep_order(&mut self, kind: Kind, order: Order, cx: &mut Context<Self>) {
        // An order for what the headings gather ends a sort by likeness, as picking one
        // in the panel does. Any other is kept for when the table lists that kind.
        let grouped = columns::grouping(self.headers, self.group_by).unwrap_or(Kind::Track);

        self.table.update(cx, |table, cx| {
            let delegate = table.delegate_mut();
            if kind == grouped {
                delegate.similar_desc = None;
            }
            delegate.keep_order(kind, order);
            delegate.mark_sorts();
            table.refresh(cx);
        });
        self.order_changed(cx);
    }

    fn order_shown(&self) -> bool {
        self.sort_button
    }

    fn show_order(&mut self, on: bool, cx: &mut Context<Self>) {
        self.sort_button = on;
        cx.notify();
        self.refresh_title_bar(cx);
        self.request_layout_save(cx);
    }

    fn grouping(&self, _: &App) -> Option<Option<Kind>> {
        Some(columns::grouping(self.headers, self.group_by))
    }

    fn set_grouping(&mut self, group: Option<Kind>, cx: &mut Context<Self>) {
        match group {
            Some(kind) => {
                self.set_group_by(kind, cx);

                if self.headers == Headers::Off {
                    self.set_headers(self.head_style, cx);
                }
            }

            None => self.set_headers(Headers::Off, cx),
        }
        self.request_layout_save(cx);
    }

    fn sort_outside(&self, cx: &App) -> Option<(SharedString, bool)> {
        let descending = self.table.read(cx).delegate().similar_desc?;

        Some((rox_i18n::t!("columns-similar"), descending))
    }

    fn turn_outside(&mut self, cx: &mut Context<Self>) {
        self.table.update(cx, |table, cx| {
            let delegate = table.delegate_mut();
            delegate.similar_desc = delegate.similar_desc.map(|descending| !descending);
            delegate.mark_sorts();
            table.refresh(cx);
        });
        self.order_changed(cx);
    }
}

struct ColumnRenameWindow {
    panel: WeakEntity<LibraryPanel>,
    input: Entity<InputState>,
    state: AppState,
    backdrop: WindowBackdrop,
    _input_events: Subscription,
    _backdrop_changed: Subscription,
}

impl ColumnRenameWindow {
    fn new(
        panel: WeakEntity<LibraryPanel>,
        state: AppState,
        key: String,
        placeholder: &'static str,
        current: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(placeholder)
                .default_value(current)
        });

        let _input_events = cx.subscribe_in(
            &input,
            window,
            move |this: &mut Self, input, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    let raw = input.read(cx).value().to_string();
                    let label = (!raw.is_empty()).then(|| raw.trim().to_string());
                    this.panel
                        .update(cx, |panel, cx| {
                            panel.set_column_label(key.clone(), label, cx)
                        })
                        .ok();
                }
                InputEvent::PressEnter { .. } => window.remove_window(),
                _ => {}
            },
        );
        let _backdrop_changed = cx.observe(&state.now_art, |_, _, cx| cx.notify());
        window.focus(&input.read(cx).focus_handle(cx));
        ColumnRenameWindow {
            panel,
            input,
            state,
            backdrop: WindowBackdrop::default(),
            _input_events,
            _backdrop_changed,
        }
    }
}

impl Render for ColumnRenameWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(palette::bg_elevated())
            .text_color(palette::text_bright())
            .text_sm()
            .on_key_down(cx.listener(|_, event: &KeyDownEvent, window, _| {
                if event.keystroke.key == "escape" {
                    window.remove_window();
                }
            }))
            .children(self.backdrop.layer(&self.state.now_art, window, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .bg(palette::bg_elevated())
                    .p(tokens::SPACE_MD)
                    .child(settings_ui::section(
                        rox_i18n::t!("library-column-rename-name"),
                        None,
                        div()
                            .flex()
                            .flex_col()
                            .gap(tokens::SPACE_XS)
                            .child(Input::new(&self.input).w_full())
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(palette::text_muted())
                                    .child(rox_i18n::t!("library-column-rename-note")),
                            ),
                    )),
            )
    }
}

/// `defs` as grouped menu checks, read off the panel's own copy of what's shown.
fn choices_of(defs: Vec<&'static ColumnDef>) -> Vec<Choice<LibraryPanel>> {
    defs.into_iter()
        .map(|def| {
            let key = def.key;
            Choice {
                label: def.label.into(),
                group: def.group,
                is_on: Rc::new(move |this: &LibraryPanel| this.columns_shown.contains(key)),
                toggle: Rc::new(
                    move |this: &mut LibraryPanel, cx: &mut Context<LibraryPanel>| {
                        this.toggle_column(key, cx)
                    },
                ),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests;
