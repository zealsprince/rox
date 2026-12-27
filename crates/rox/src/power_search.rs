//! The workbench in the search window: a query, the tracks it matches in a table, and what can
//! be done with all of them.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{
    App, ClickEvent, Context, Div, Entity, FocusHandle, Focusable, KeyDownEvent, MouseButton,
    ScrollHandle, SharedString, Stateful, Subscription, Window, div, prelude::*, px, svg,
};
use gpui_component::menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem};
use gpui_component::scroll::Scrollbar;
use gpui_component::table::{Column, ColumnSort, Table, TableDelegate, TableEvent, TableState};
use gpui_component::{Icon, IconName, Sizable, Size};
use rox_core::QUEUE_CAP;
use rox_core::fmt::{fmt_bytes, fmt_span};
use rox_core::settings::{SearchWindowState, ShuffleMode};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_library::cue::TrackKey;
use rox_library::order::{Order, Sort, descends_first};
use rox_library::playlists::SmartDef;
use rox_library::projection::{FilterSet, Projection, SortKey};
use rox_library::store;
use rox_panel_api::library_wait::{self, Face, LibraryWait};
use rox_panel_api::panel::{self, AppState};
use rox_panel_api::query::search::{SearchBox, SearchEvent};
use rox_panel_api::track_ui::track_cells;
use rox_panel_api::track_ui::track_columns::{self, Choice, SourceMark};
use rox_panel_api::{openers, suggest};
use rox_panel_kit::Tip;
use rox_panel_kit::ui::{menu_button, small_button};
use rox_panels::library::cells;
use rox_panels::library::columns::{self, ColumnSpec};
use rox_playback::continuation::Scope;
use rox_playback::engine::reservoir;
use rox_services::catalog::LibraryEvent;
use rox_services::player::Player;

use crate::query_rules::{RuleEditor, note};

const ROW_H: f32 = 26.;

/// The rules' column.
const SIDE_W: f32 = 340.;

/// The least a filling column draws at.
const FILL_MIN: f32 = 60.;

const PAGE_ROWS: isize = 20;

/// The columns the table opens with, their widths, and whether they share the spare room.
const COLUMNS: &[(&str, f32, bool)] = &[
    ("track", 48., false),
    ("title", 180., true),
    ("artist", 140., true),
    ("album", 140., true),
    ("year", 76., false),
    ("duration", 76., false),
    ("plays", 76., false),
    ("rating", 110., false),
];

/// Tracks picked elsewhere, which the query then searches in.
#[derive(Clone)]
pub struct Seed {
    pub ids: Vec<i64>,
    pub label: SharedString,
}

fn default_columns() -> Vec<ColumnSpec> {
    COLUMNS
        .iter()
        .map(|&(key, width, fill)| ColumnSpec {
            key: key.to_string(),
            width,
            label: None,
            fill,
        })
        .collect()
}

/// The order after a click on the heading that sorts by `key`: its usual direction, then the
/// other one, then off. `add` keeps the sorts that lead it.
fn clicked(order: &Order, key: SortKey, add: bool) -> Order {
    let first = descends_first(key);
    let mut sorts = order.sorts().to_vec();
    let at = sorts.iter().position(|sort| sort.key == key);

    let next = match at.map(|at| sorts[at].descending) {
        None => Some(first),
        Some(descending) if descending == first => Some(!first),
        Some(_) => None,
    }
    .map(|descending| Sort { key, descending });

    if !add {
        return next.into_iter().collect();
    }

    match (at, next) {
        (Some(at), Some(sort)) => sorts[at] = sort,

        (Some(at), None) => {
            sorts.remove(at);
        }

        (None, sort) => sorts.extend(sort),
    }

    sorts.into_iter().collect()
}

fn click_selection(
    selected: &HashSet<usize>,
    anchor: Option<usize>,
    ix: usize,
    shift: bool,
    toggle: bool,
) -> (HashSet<usize>, Option<usize>) {
    if shift {
        let start = anchor.unwrap_or(ix);
        let range = start.min(ix)..=start.max(ix);
        let set = if toggle {
            selected.iter().copied().chain(range).collect()
        } else {
            range.collect()
        };

        return (set, Some(start));
    }

    if !toggle {
        return (HashSet::from([ix]), Some(ix));
    }

    let mut set = selected.clone();
    if !set.remove(&ix) {
        set.insert(ix);
    }

    (set, Some(ix))
}

#[derive(Debug, Default, PartialEq)]
struct Totals {
    tracks: u64,
    albums: u64,
    artists: u64,
    ms: u64,
    bytes: u64,
    plays: u64,
    /// The mean over the rated tracks, 0 when there are none.
    rating: u8,
}

impl Totals {
    fn of(
        projection: &Projection,
        rows: impl IntoIterator<Item = u32>,
        sizes: &HashMap<i64, u64>,
    ) -> Self {
        let mut totals = Totals::default();
        let (mut albums, mut artists, mut files) = (HashSet::new(), HashSet::new(), HashSet::new());
        let (mut rated, mut ratings) = (0u64, 0u64);

        for row in rows {
            let i = row as usize;
            let (artist, album) = (projection.album_artist[i], projection.album[i]);

            totals.tracks += 1;
            totals.ms += u64::from(projection.duration_ms[i]);
            totals.plays += u64::from(projection.plays[i].load(Ordering::Relaxed));

            if !projection.album_artists.strings[artist as usize].is_empty() {
                artists.insert(artist);
            }
            if !projection.albums.strings[album as usize].is_empty() {
                albums.insert((artist, album));
            }

            let rating = projection.rating[i].load(Ordering::Relaxed);
            if rating > 0 {
                rated += 1;
                ratings += u64::from(rating);
            }

            // The tracks of one CUE sheet share a file.
            let name = projection.file_name.get(i);
            if projection.sub[i] == 0 || files.insert((projection.folder[i], name)) {
                totals.bytes += sizes.get(&projection.db_id[i]).copied().unwrap_or(0);
            }
        }

        totals.albums = albums.len() as u64;
        totals.artists = artists.len() as u64;
        totals.rating = ratings
            .checked_add(rated / 2)
            .and_then(|sum| sum.checked_div(rated))
            .unwrap_or(0) as u8;
        totals
    }
}

struct Matches {
    state: AppState,
    view: gpui::WeakEntity<PowerSearch>,
    rows: Vec<u32>,
    /// The track of each row, which outlives the projection.
    ids: Vec<i64>,
    /// The projection `rows` index into. Another one's rows are other tracks.
    projection_gen: u64,
    columns: Vec<Column>,
    /// The own widths of the columns that fill, by key.
    fill: HashMap<String, f32>,
    locale: &'static str,
    order: Order,
    selected: HashSet<usize>,
    anchor: Option<usize>,
    cursor: Option<usize>,
    playing: Option<i64>,
    favourites: HashSet<i64>,
    covers: HashMap<i64, Option<PathBuf>>,
    sources: HashMap<String, SourceMark>,
    now: i64,
    wait: Entity<LibraryWait>,
}

impl Matches {
    fn projection(&self, cx: &App) -> Option<Arc<Projection>> {
        let library = self.state.library.read(cx);
        if library.projection_gen() != self.projection_gen {
            return None;
        }

        library.projection().cloned()
    }

    /// The selected rows in the table's order, or every row when none are.
    fn chosen(&self) -> Vec<usize> {
        if self.selected.is_empty() {
            return (0..self.rows.len()).collect();
        }

        let mut at: Vec<usize> = self.selected.iter().copied().collect();
        at.sort_unstable();
        at
    }

    fn chosen_ids(&self) -> Vec<i64> {
        self.chosen()
            .into_iter()
            .filter_map(|ix| self.ids.get(ix).copied())
            .collect()
    }

    fn mark_sorts(&mut self) {
        let order = &self.order;
        columns::mark_sorts(&mut self.columns, |column| {
            let sort = columns::sort_key(column)
                .and_then(|key| order.sorts().iter().find(|sort| sort.key == key));

            match sort {
                Some(sort) if sort.descending => ColumnSort::Descending,
                Some(_) => ColumnSort::Ascending,
                None => ColumnSort::Default,
            }
        });
    }

    fn layout(&self) -> Vec<ColumnSpec> {
        self.columns
            .iter()
            .map(|column| {
                let own = self.fill.get(column.key.as_ref()).copied();
                ColumnSpec {
                    key: column.key.to_string(),
                    width: own.unwrap_or(f32::from(column.width)),
                    label: None,
                    fill: own.is_some(),
                }
            })
            .collect()
    }

    fn set_layout(&mut self, layout: &[ColumnSpec]) {
        self.columns = columns::track_columns(layout, &HashMap::new());
        self.fill = columns::fill_widths(layout);
        self.mark_sorts();
    }

    /// Spreads `room` over the columns that fill, and says whether any width moved.
    fn fit(&mut self, room: f32) -> bool {
        let spans: Vec<(f32, bool)> = self
            .columns
            .iter()
            .map(|column| match self.fill.get(column.key.as_ref()) {
                Some(&own) => (own, true),
                None => (f32::from(column.width), false),
            })
            .collect();
        let widths = columns::filled_widths(&spans, room);

        let mut moved = false;
        for (column, width) in self.columns.iter_mut().zip(widths) {
            moved |= (f32::from(column.width) - width).abs() >= 0.5;
            column.width = px(width);
        }

        moved
    }

    fn cover(&mut self, id: i64, cx: &mut Context<TableState<Self>>) -> Div {
        let library = self.state.library.clone();
        let path = self
            .covers
            .entry(id)
            .or_insert_with(|| {
                let paths = library.read(cx).paths_for(&[id]);
                paths.ok().and_then(|mut paths| paths.pop())
            })
            .clone();
        let thumb = track_columns::cover_thumb(&self.state, path.as_deref(), true, cx);

        track_columns::cover_cell(&thumb, ROW_H)
    }
}

impl TableDelegate for Matches {
    fn columns_count(&self, _: &App) -> usize {
        self.columns.len()
    }

    fn rows_count(&self, _: &App) -> usize {
        self.rows.len()
    }

    fn column(&self, ix: usize, _: &App) -> &Column {
        &self.columns[ix]
    }

    fn render_th(
        &mut self,
        ix: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let locale = rox_i18n::locale();
        if self.locale != locale {
            self.locale = locale;
            columns::reword(&mut self.columns, &HashMap::new());
        }

        let column = &self.columns[ix];
        let key = columns::sort_key(&column.key);
        let arrow = match column.sort {
            Some(ColumnSort::Ascending) => Some(IconName::SortAscending),
            Some(ColumnSort::Descending) => Some(IconName::SortDescending),
            Some(ColumnSort::Default) | None => None,
        };

        // With more than one sort, each heading says which place its own has.
        let place = self
            .order
            .sorts()
            .iter()
            .position(|sort| Some(sort.key) == key)
            .filter(|_| self.order.sorts().len() > 1);
        let (view, menu_view) = (self.view.clone(), self.view.clone());
        let key_text = column.key.clone();
        let fills = self.fill.contains_key(column.key.as_ref());
        let alone = self.columns.len() == 1;

        div()
            .id(("power-th", ix))
            .size_full()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(column.name.clone()),
            )
            .children(place.map(|place| {
                div()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(SharedString::from((place + 1).to_string()))
            }))
            .children(arrow.map(|icon| Icon::new(icon).size_3().text_color(palette::text_muted())))
            .when_some(key, |d, key| {
                d.cursor_pointer()
                    .on_click(move |event: &ClickEvent, _, cx| {
                        let add = event.modifiers().shift;
                        view.update(cx, |view, cx| view.sort_by(key, add, cx)).ok();
                    })
            })
            .context_menu(move |menu, window, cx| {
                let Some(view) = menu_view.upgrade() else {
                    return menu;
                };
                let (filling, hiding) = (view.clone(), view.clone());
                let (fill_key, hide_key) = (key_text.clone(), key_text.clone());

                menu.item(
                    PopupMenuItem::new(rox_i18n::t!("library-column-fill"))
                        .checked(fills)
                        .on_click(move |_, _, cx| {
                            filling.update(cx, |view, cx| view.toggle_fill(&fill_key, cx));
                        }),
                )
                .item(
                    PopupMenuItem::new(rox_i18n::t!("power-search-hide-column"))
                        .disabled(alone)
                        .on_click(move |_, _, cx| {
                            hiding.update(cx, |view, cx| view.toggle_column(&hide_key, cx));
                        }),
                )
                .separator()
                .submenu(
                    rox_i18n::t!("library-columns"),
                    window,
                    cx,
                    move |menu, window, cx| {
                        let choices = view.read(cx).column_choices(cx);
                        track_columns::group_submenus(menu, choices, &view, window, cx)
                    },
                )
            })
    }

    /// The table calls this before it reorders its own columns.
    fn move_column(
        &mut self,
        from: usize,
        to: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) {
        if from >= self.columns.len() || to >= self.columns.len() {
            return;
        }

        let column = self.columns.remove(from);
        self.columns.insert(to, column);
    }

    fn render_tr(
        &mut self,
        ix: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> Stateful<Div> {
        let selected = self.selected.contains(&ix);
        let playing = self.playing.is_some() && self.ids.get(ix).copied() == self.playing;

        div()
            .group(track_cells::ROW_GROUP)
            .id(("row", ix))
            .cursor_pointer()
            .when(selected, |d| {
                let lit = match self.cursor == Some(ix) && self.selected.len() > 1 {
                    true => 0x3d,
                    false => 0x26,
                };
                d.bg(palette::alpha(palette::accent(), lit))
            })
            .when(playing && !selected, |d| {
                d.bg(palette::alpha(palette::highlight(), 0x12))
            })
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let Some(&row) = self.rows.get(row_ix) else {
            return div();
        };
        let Some(projection) = self.projection(cx) else {
            return div();
        };
        let id = projection.db_id[row as usize];
        let v = projection.resolve(row);
        let readings = rox_core::settings::show_readings();
        let key = self.columns[col_ix].key.clone();

        let cell = match key.as_ref() {
            "cover" => return self.cover(id, cx),

            "title" => div()
                .truncate()
                .when(self.playing == Some(id), |d| {
                    d.text_color(palette::accent())
                })
                .child(panel::named(v.title, v.title_sort, readings)),

            "source" => {
                let mark = self
                    .sources
                    .entry(v.source.to_string())
                    .or_insert_with(|| SourceMark::resolve(v.source));
                track_columns::source_cell(Some(mark))
            }

            "rating" => track_cells::rating(self.state.clone(), id, v.rating),

            "favourite" => {
                track_cells::favourite(self.state.clone(), id, self.favourites.contains(&id))
            }

            key => cells::text_cell(key, row, &projection, self.now, readings)
                .unwrap_or_else(|| div().truncate()),
        };

        // gpui lays the line box from the cell top, so short rows chop descenders.
        div()
            .size_full()
            .flex()
            .flex_row()
            .items_center()
            .child(cell.w_full().min_w_0())
    }

    fn context_menu(
        &mut self,
        ix: usize,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> PopupMenu {
        if ix >= self.rows.len() {
            return menu;
        }
        if !self.selected.contains(&ix) {
            self.selected = HashSet::from([ix]);
            self.anchor = Some(ix);
            self.cursor = Some(ix);
            cx.notify();

            // The menu opens inside the table's own update, and the view reads the table.
            let view = self.view.clone();
            cx.defer(move |cx| {
                view.update(cx, |view, cx| view.selection_moved(cx)).ok();
            });
        }

        let ids = self.chosen_ids();
        let label = match ids.len() {
            0 | 1 => rox_i18n::t!("library-play"),
            count => rox_i18n::t!("library-play-tracks", count = count as u64),
        };
        let extras = panel::Extras {
            pages: true,
            ..panel::Extras::default()
        };
        let view = self.view.clone();

        panel::track_actions_with(
            menu,
            self.state.clone(),
            ids,
            label,
            extras,
            window,
            cx,
            move |_, cx| {
                view.update(cx, |view, cx| view.play_row(ix, cx)).ok();
            },
        )
    }

    fn render_empty(
        &mut self,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let phase = self.state.library.read(cx).phase();
        match library_wait::face(phase, false, true) {
            Face::Wait => library_wait::wait(&self.wait).into_any_element(),

            Face::Unopened => library_wait::unopened(&self.state.library, cx).into_any_element(),

            _ => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(palette::text_muted())
                .child(rox_i18n::t!("picker-no-matches"))
                .into_any_element(),
        }
    }
}

pub struct PowerSearch {
    state: AppState,
    query: Entity<SearchBox>,
    rules: Entity<RuleEditor>,
    show_rules: bool,
    /// The term that keeps the query from showing as rules.
    stuck: Option<SharedString>,
    seed: Option<Seed>,
    table: Entity<TableState<Matches>>,
    totals: Totals,
    /// The length in bytes of each track's file, read off the main thread.
    sizes: HashMap<i64, u64>,
    /// The room the columns were last fitted to.
    room: f32,
    error: Option<SharedString>,
    /// The keys of the columns on show, for the Columns menu.
    shown: HashSet<String>,
    focus: FocusHandle,
    side_scroll: ScrollHandle,
    _query_events: Subscription,
    _table_events: Subscription,
    _library_events: Subscription,
    _player_changed: Subscription,
    _thumbs_changed: Subscription,
}

impl Focusable for PowerSearch {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.query.read(cx).focus_handle(cx)
    }
}

impl PowerSearch {
    pub fn new(
        state: AppState,
        saved: Option<&SearchWindowState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let query = cx.new(|cx| SearchBox::new("search-placeholder", "", window, cx).icon());
        let rules = cx.new(|_| RuleEditor::new(state.library.clone(), query.clone()));
        let _query_events = cx.subscribe_in(&query, window, Self::on_query_event);

        let layout = saved
            .and_then(|saved| serde_json::from_value::<Vec<ColumnSpec>>(saved.columns.clone()).ok())
            .filter(|layout| !layout.is_empty())
            .unwrap_or_else(default_columns);
        let order = saved
            .and_then(|saved| serde_json::from_value(saved.sort.clone()).ok())
            .unwrap_or_default();

        let mut matches = Matches {
            state: state.clone(),
            view: cx.entity().downgrade(),
            rows: Vec::new(),
            ids: Vec::new(),
            projection_gen: 0,
            columns: Vec::new(),
            fill: HashMap::new(),
            locale: rox_i18n::locale(),
            order,
            selected: HashSet::new(),
            anchor: None,
            cursor: None,
            playing: None,
            favourites: state.library.read(cx).favourite_ids(),
            covers: HashMap::new(),
            sources: HashMap::new(),
            now: 0,
            wait: cx.new(|_| LibraryWait::new(state.library.clone())),
        };
        matches.set_layout(&layout);
        let table = cx.new(|cx| {
            TableState::new(matches, window, cx)
                .sortable(false)
                .col_selectable(false)
        });

        let _table_events = cx.subscribe_in(&table, window, Self::on_table_event);
        let _library_events = cx.subscribe(&state.library, Self::on_library_event);
        let _player_changed = cx.observe(&state.player, |this, _, cx| this.sync_playing(cx));
        let _thumbs_changed = cx.observe(&state.thumbs, |this, _, cx| {
            this.table.update(cx, |_, cx| cx.notify());
        });

        let mut this = PowerSearch {
            state,
            query,
            rules,
            show_rules: saved.is_none_or(|saved| !saved.hide_rules),
            stuck: None,
            seed: None,
            table,
            totals: Totals::default(),
            sizes: HashMap::new(),
            room: 0.,
            error: None,
            shown: keys_of(&layout),
            focus: cx.focus_handle(),
            side_scroll: ScrollHandle::new(),
            _query_events,
            _table_events,
            _library_events,
            _player_changed,
            _thumbs_changed,
        };
        this.attach_suggestions(cx);
        this.load_rules(window, cx);
        this.sync_playing(cx);
        this.requery(cx);
        this.read_sizes(cx);
        this
    }

    /// Puts what the window restores next time in `saved`.
    pub fn save(&self, saved: &mut SearchWindowState, cx: &App) {
        let matches = self.table.read(cx).delegate();
        saved.hide_rules = !self.show_rules;
        saved.columns = serde_json::to_value(matches.layout()).unwrap_or_default();
        saved.sort = serde_json::to_value(&matches.order).unwrap_or_default();
    }

    pub fn set_seed(&mut self, seed: Option<Seed>, cx: &mut Context<Self>) {
        self.seed = seed;
        self.clear_selection(cx);
        self.requery(cx);
    }

    pub fn set_query(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.query
            .update(cx, |query, cx| query.set_value(text, window, cx));
    }

    fn attach_suggestions(&self, cx: &mut Context<Self>) {
        let provider = suggest::query_provider(&self.state.library, cx);
        self.query
            .update(cx, |query, cx| query.set_completions(provider, cx));
    }

    fn on_query_event(
        &mut self,
        _: &Entity<SearchBox>,
        event: &SearchEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            SearchEvent::Changed => {
                self.clear_selection(cx);
                self.load_rules(window, cx);
                self.requery(cx);
                self.table.update(cx, |table, cx| {
                    if !table.delegate().rows.is_empty() {
                        table.scroll_to_row(0, cx);
                    }
                });
            }

            SearchEvent::Submitted | SearchEvent::Dismissed => window.focus(&self.focus),

            SearchEvent::FocusChanged => {}
        }
    }

    /// Turns the text into rules, unless the rules are what wrote it.
    fn load_rules(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.query.read(cx).query().to_string();
        if self.stuck.is_none() && self.rules.read(cx).says(&text, cx) {
            return;
        }

        self.stuck = self
            .rules
            .update(cx, |rules, cx| rules.load(window, cx))
            .err();
        cx.notify();
    }

    fn on_library_event(
        &mut self,
        _: Entity<rox_services::catalog::Library>,
        event: &LibraryEvent,
        cx: &mut Context<Self>,
    ) {
        match event {
            LibraryEvent::Opened | LibraryEvent::Updated => {
                self.attach_suggestions(cx);
                self.table
                    .update(cx, |table, _| table.delegate_mut().covers.clear());
                self.requery(cx);
                self.read_sizes(cx);
            }

            LibraryEvent::PlaysReloaded => self.requery(cx),

            // The rows stay where they are, so rating one doesn't pull it from under the pointer.
            LibraryEvent::Rated | LibraryEvent::Played => self.selection_moved(cx),

            LibraryEvent::PlaylistsChanged => {
                let favourites = self.state.library.read(cx).favourite_ids();
                self.table.update(cx, |table, cx| {
                    table.delegate_mut().favourites = favourites;
                    cx.notify();
                });
            }

            _ => {}
        }
    }

    fn read_sizes(&self, cx: &mut Context<Self>) {
        let db = self.state.library.read(cx).db_path();

        cx.spawn(async move |this, cx| {
            let read = cx
                .background_executor()
                .spawn(async move { store::file_sizes(&store::open(&db)?) })
                .await;

            match read {
                Ok(sizes) => this
                    .update(cx, |this, cx| {
                        this.sizes = sizes;
                        this.selection_moved(cx);
                    })
                    .ok(),

                Err(e) => {
                    log::warn!("power search: the file sizes couldn't be read: {e}");
                    None
                }
            }
        })
        .detach();
    }

    fn sync_playing(&mut self, cx: &mut Context<Self>) {
        let key = self.state.player.read(cx).now_playing().map(|now| now.key);
        let id = key.and_then(|key| self.state.library.read(cx).id_for_key(&key));
        if self.table.read(cx).delegate().playing == id {
            return;
        }

        self.table.update(cx, |table, cx| {
            table.delegate_mut().playing = id;
            cx.notify();
        });
    }

    fn definition(&self, cx: &App) -> SmartDef {
        SmartDef {
            query: self.query.read(cx).query().to_string(),
            filter: match &self.seed {
                Some(seed) => FilterSet::with_ids(seed.ids.clone()),
                None => FilterSet::default(),
            },
            sort: self.table.read(cx).delegate().order.clone(),
            ..SmartDef::default()
        }
    }

    /// Reads the matching tracks again, keeping the selected ones that still match.
    fn requery(&mut self, cx: &mut Context<Self>) {
        let def = self.definition(cx);
        let library = self.state.library.read(cx);
        let rows = library.smart_rows(&def);
        let projection_gen = library.projection_gen();
        let ids: Vec<i64> = library.projection().map_or_else(Vec::new, |projection| {
            rows.iter()
                .map(|&row| projection.db_id[row as usize])
                .collect()
        });
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs() as i64);

        self.table.update(cx, |table, cx| {
            let matches = table.delegate_mut();
            let picked: HashSet<i64> = match matches.selected.is_empty() {
                true => HashSet::new(),
                false => matches.chosen_ids().into_iter().collect(),
            };
            matches.selected = ids
                .iter()
                .enumerate()
                .filter(|(_, id)| picked.contains(id))
                .map(|(ix, _)| ix)
                .collect();
            matches.anchor = None;
            matches.cursor = matches.selected.iter().copied().min();

            matches.rows = rows;
            matches.ids = ids;
            matches.projection_gen = projection_gen;
            matches.now = now;
            matches.mark_sorts();
            table.refresh(cx);
        });
        self.selection_moved(cx);
    }

    fn sort_by(&mut self, key: SortKey, add: bool, cx: &mut Context<Self>) {
        self.table.update(cx, |table, _| {
            let matches = table.delegate_mut();
            matches.order = clicked(&matches.order, key, add);
        });
        self.requery(cx);
    }

    fn selection_moved(&mut self, cx: &mut Context<Self>) {
        let matches = self.table.read(cx).delegate();
        self.totals = match matches.projection(cx) {
            Some(projection) => {
                let rows = matches.chosen().into_iter().map(|ix| matches.rows[ix]);
                Totals::of(&projection, rows, &self.sizes)
            }

            None => Totals::default(),
        };

        self.table.update(cx, |_, cx| cx.notify());
        cx.notify();
    }

    fn clear_selection(&mut self, cx: &mut Context<Self>) {
        self.table.update(cx, |table, cx| {
            let matches = table.delegate_mut();
            matches.selected.clear();
            matches.anchor = None;
            matches.cursor = None;
            table.clear_selection(cx);
        });
        self.selection_moved(cx);
    }

    fn select(&mut self, ix: usize, shift: bool, toggle: bool, cx: &mut Context<Self>) {
        self.table.update(cx, |table, _| {
            let matches = table.delegate_mut();
            let (selected, anchor) =
                click_selection(&matches.selected, matches.anchor, ix, shift, toggle);

            matches.selected = selected;
            matches.anchor = anchor;
            matches.cursor = Some(ix);
        });
        self.selection_moved(cx);
    }

    fn on_table_event(
        &mut self,
        _: &Entity<TableState<Matches>>,
        event: &TableEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TableEvent::SelectRow(ix) => {
                window.focus(&self.focus);
                let modifiers = window.modifiers();
                self.select(*ix, modifiers.shift, modifiers.secondary(), cx);
            }

            TableEvent::DoubleClickedRow(ix) => self.play_from(*ix, cx),

            TableEvent::ColumnWidthsChanged(widths) => {
                let widths = widths.clone();
                self.table.update(cx, |table, _| {
                    let matches = table.delegate_mut();
                    for (column, width) in matches.columns.iter_mut().zip(widths) {
                        // A drag moves a filling column's own width by as much as it moved the
                        // drawn one.
                        if let Some(own) = matches.fill.get_mut(column.key.as_ref()) {
                            *own = (*own + f32::from(width - column.width)).max(FILL_MIN);
                        }
                        column.width = width;
                    }
                });
            }

            _ => {}
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let modifiers = event.keystroke.modifiers;
        let (len, cursor, selected) = {
            let matches = self.table.read(cx).delegate();
            let some = !matches.selected.is_empty();
            (matches.rows.len(), matches.cursor, some)
        };

        let step = match event.keystroke.key.as_str() {
            "up" => -1,
            "down" => 1,
            "pageup" => -PAGE_ROWS,
            "pagedown" => PAGE_ROWS,
            "home" => isize::MIN,
            "end" => isize::MAX,

            "escape" if selected => {
                self.clear_selection(cx);
                cx.stop_propagation();
                return;
            }

            "enter" => {
                if let Some(ix) = cursor {
                    self.play_from(ix, cx);
                    cx.stop_propagation();
                }
                return;
            }

            "a" if modifiers.secondary() => {
                self.table.update(cx, |table, _| {
                    let matches = table.delegate_mut();
                    matches.selected = (0..len).collect();
                    matches.anchor = Some(0);
                });
                self.selection_moved(cx);
                cx.stop_propagation();
                return;
            }

            _ => return,
        };
        if len == 0 {
            return;
        }

        // Up from the first row goes back to the query.
        if step == -1 && !modifiers.shift && matches!(cursor, None | Some(0)) {
            window.focus(&self.query.read(cx).focus_handle(cx));
            cx.stop_propagation();
            return;
        }

        let ix = match cursor {
            Some(at) => (at as isize)
                .saturating_add(step)
                .clamp(0, len as isize - 1) as usize,
            None => 0,
        };
        self.select(ix, modifiers.shift, false, cx);
        self.table
            .update(cx, |table, cx| table.scroll_to_row(ix, cx));
        cx.stop_propagation();
    }

    fn chosen_ids(&self, cx: &App) -> Vec<i64> {
        self.table.read(cx).delegate().chosen_ids()
    }

    /// Plays the row alone from a menu, or the selection it's part of.
    fn play_row(&mut self, ix: usize, cx: &mut Context<Self>) {
        if self.table.read(cx).delegate().selected.len() > 1 {
            self.play_chosen(cx);
        } else {
            self.play_from(ix, cx);
        }
    }

    fn play_chosen(&mut self, cx: &mut Context<Self>) {
        let ids = self.chosen_ids(cx);
        self.play(ids, cx, |player, keys, cx| player.play_whole(keys, cx));
    }

    /// Plays on through the matches from the one at `ix`, or shuffled with it first.
    fn play_from(&mut self, ix: usize, cx: &mut Context<Self>) {
        let player = self.state.player.read(cx);
        let shuffled = player.shuffle() && player.shuffle_mode() != ShuffleMode::Albums;
        let matches = self.table.read(cx).delegate();
        let len = matches.rows.len();
        if ix >= len {
            return;
        }

        let (ids, start): (Vec<i64>, usize) = if shuffled {
            let rest = reservoir((0..len).filter(|&at| at != ix), QUEUE_CAP - 1);
            let ids = std::iter::once(ix)
                .chain(rest)
                .map(|at| matches.ids[at])
                .collect();
            (ids, 0)
        } else {
            let from = ix
                .saturating_sub(QUEUE_CAP / 2)
                .min(len.saturating_sub(QUEUE_CAP));
            let to = (from + QUEUE_CAP).min(len);
            (matches.ids[from..to].to_vec(), ix - from)
        };

        let all = matches.ids.clone();
        self.play(ids, cx, move |player, keys, cx| {
            player.play_at(keys, start, cx);
            player.set_scope(Scope::View(all.into()));
        });
    }

    fn play(
        &mut self,
        ids: Vec<i64>,
        cx: &mut Context<Self>,
        play: impl FnOnce(&mut Player, Vec<TrackKey>, &mut Context<Player>),
    ) {
        if ids.is_empty() {
            return;
        }

        let read = self.state.library.read(cx).keys_for(&ids);
        self.error = match read {
            Ok(keys) => {
                self.state.player.update(cx, |player, cx| {
                    play(player, keys, cx);
                    player.set_played_from(rox_i18n::t!("menu-power-search"));
                });
                None
            }

            Err(e) => Some(rox_services::catalog::read_failed(e)),
        };
        cx.notify();
    }

    fn toggle_column(&mut self, key: &str, cx: &mut Context<Self>) {
        self.shown = self.table.update(cx, |table, cx| {
            let matches = table.delegate_mut();
            let mut layout = matches.layout();
            match layout.iter().position(|spec| spec.key == key) {
                // The last one stays, or there's no heading left to get the others back from.
                Some(_) if layout.len() == 1 => return keys_of(&layout),

                Some(at) => {
                    layout.remove(at);
                }

                None => layout.extend(columns::column_def(key).map(|def| {
                    let stock = COLUMNS.iter().find(|(stock, ..)| *stock == key);
                    ColumnSpec {
                        key: key.to_string(),
                        width: stock.map_or(def.default_width, |&(_, width, _)| width),
                        label: None,
                        fill: stock.is_some_and(|&(.., fill)| fill),
                    }
                })),
            }

            matches.set_layout(&layout);
            table.refresh(cx);
            keys_of(&layout)
        });

        self.room = 0.;
        cx.notify();
    }

    fn toggle_fill(&mut self, key: &str, cx: &mut Context<Self>) {
        self.table.update(cx, |table, cx| {
            let matches = table.delegate_mut();
            let mut layout = matches.layout();
            if let Some(spec) = layout.iter_mut().find(|spec| spec.key == key) {
                spec.fill = !spec.fill;
            }

            matches.set_layout(&layout);
            table.refresh(cx);
        });

        self.room = 0.;
        cx.notify();
    }

    fn column_choices(&self, cx: &App) -> Vec<Choice<Self>> {
        let library = self.state.library.read(cx);
        let extra = library
            .projection()
            .into_iter()
            .flat_map(|projection| columns::extra_columns(projection));

        columns::offered()
            .chain(extra)
            .filter(|def| def.key != "similar")
            .map(|def| {
                let key = def.key;
                Choice {
                    label: def.label.into(),
                    group: def.group,
                    is_on: Rc::new(move |this: &Self| this.shown.contains(key)),
                    toggle: Rc::new(move |this: &mut Self, cx: &mut Context<Self>| {
                        this.toggle_column(key, cx)
                    }),
                }
            })
            .collect()
    }

    fn save_menu(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity().downgrade();

        menu_button("power-save", rox_i18n::t!("power-search-save"), icons::PLUS).dropdown_menu(
            move |menu, window, cx| {
                let Some(this) = view.upgrade() else {
                    return menu;
                };
                let (state, ids, def, seeded) = {
                    let this = this.read(cx);
                    let ids = this.chosen_ids(cx);
                    (
                        this.state.clone(),
                        ids,
                        this.definition(cx),
                        this.seed.is_some(),
                    )
                };

                let menu = menu.when(!ids.is_empty(), |menu| {
                    panel::playlist_item(menu, state.clone(), ids, window, cx)
                });
                // A smart playlist holds rules, and the seed is a list of tracks.
                if seeded {
                    return menu;
                }

                menu.item(
                    PopupMenuItem::new(rox_i18n::t!("smart-playlist-new-title"))
                        .icon(Icon::default().path(icons::SPARKLES))
                        .on_click(move |_, _, cx| {
                            crate::smart_playlist::open_with(state.clone(), def.clone(), cx)
                        }),
                )
            },
        )
    }

    fn actions(&self, cx: &mut Context<Self>) -> Div {
        let empty = self.table.read(cx).delegate().rows.is_empty();
        let files = !empty;
        let (next, queue) = (self.state.clone(), self.state.clone());
        let (tags, convert) = (self.state.clone(), self.state.clone());
        let ids = cx.entity().downgrade();
        let chosen = Rc::new(move |cx: &App| {
            ids.upgrade()
                .map(|view| view.read(cx).chosen_ids(cx))
                .unwrap_or_default()
        });
        let local = {
            let (state, chosen) = (self.state.clone(), chosen.clone());
            Rc::new(move |cx: &App| state.library.read(cx).local_ids(&chosen(cx)))
        };

        let columns = {
            let view = cx.entity();
            menu_button(
                "power-columns",
                rox_i18n::t!("library-columns"),
                icons::COLUMNS_2,
            )
            .dropdown_menu(move |menu, window, cx| {
                let choices = view.read(cx).column_choices(cx);
                track_columns::group_submenus(menu, choices, &view, window, cx)
            })
        };

        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .flex_none()
            .items_center()
            .gap(tokens::SPACE_XS)
            .p(tokens::SPACE_SM)
            .border_b_1()
            .border_color(palette::border())
            .child(small_button(
                rox_i18n::t!("library-play"),
                icons::PLAY,
                empty,
                cx.listener(|this, _, _, cx| this.play_chosen(cx)),
            ))
            .child({
                let chosen = chosen.clone();
                small_button(
                    rox_i18n::t!("panel-play-next"),
                    icons::SKIP_FORWARD,
                    empty,
                    move |_, _, cx| panel::queue_tracks(&next, &chosen(cx), true, cx),
                )
            })
            .child(small_button(
                rox_i18n::t!("panel-add-to-queue"),
                icons::LIST_MUSIC,
                empty,
                move |_, _, cx| panel::queue_tracks(&queue, &chosen(cx), false, cx),
            ))
            .child({
                let local = local.clone();
                small_button(
                    rox_i18n::t!("panel-edit-tags"),
                    icons::PENCIL,
                    !files,
                    move |_, _, cx| {
                        let ids = local(cx);
                        if !ids.is_empty() {
                            openers::tags_editor(tags.clone(), ids, cx);
                        }
                    },
                )
            })
            .when(openers::convert_available(), |d| {
                d.child(small_button(
                    rox_i18n::t!("panel-convert"),
                    icons::AUDIO_LINES,
                    !files,
                    move |_, _, cx| {
                        let ids = local(cx);
                        if !ids.is_empty() {
                            openers::convert_dialog(convert.clone(), ids, cx);
                        }
                    },
                ))
            })
            .child(self.save_menu(cx))
            .children(
                self.seed
                    .as_ref()
                    .map(|seed| seed.label.clone())
                    .map(|label| self.seed_chip(label, cx)),
            )
            .child(div().flex_1())
            .child(columns)
    }

    fn seed_chip(&self, label: SharedString, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .items_center()
            .gap(tokens::SPACE_XS)
            .px(tokens::SPACE_XS)
            .py(px(1.))
            .rounded(tokens::RADIUS)
            .bg(palette::alpha(palette::accent(), 0x26))
            .text_xs()
            .child(label)
            .child(
                div()
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| this.set_seed(None, cx)),
                    )
                    .child(
                        svg()
                            .path(icons::CLOSE)
                            .size(px(10.))
                            .text_color(palette::text_muted()),
                    ),
            )
    }

    fn side(&self) -> Div {
        let body = match &self.stuck {
            None => self.rules.clone().into_any_element(),

            Some(term) => note(
                rox_i18n::t!("smart-playlist-no-rule", term = term.to_string()),
                palette::text_muted(),
            )
            .into_any_element(),
        };

        div()
            .flex_none()
            .w(palette::scaled_px(SIDE_W))
            .min_h_0()
            .relative()
            .border_r_1()
            .border_color(palette::border())
            .bg(palette::bg_panel())
            .child(
                div()
                    .id("power-rules")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.side_scroll)
                    .flex()
                    .flex_col()
                    .gap(tokens::SPACE_SM)
                    .p(tokens::SPACE_MD)
                    .child(rox_i18n::t!("smart-playlist-find-by"))
                    .child(body),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(Scrollbar::vertical(&self.side_scroll)),
            )
    }

    fn footer(&self, cx: &mut Context<Self>) -> Div {
        let totals = &self.totals;
        let selected = !self.table.read(cx).delegate().selected.is_empty();

        let mut parts = vec![
            rox_i18n::t!("status-count-tracks", count = totals.tracks),
            rox_i18n::t!("status-count-albums", count = totals.albums),
            rox_i18n::t!("status-count-artists", count = totals.artists),
            SharedString::from(fmt_span(totals.ms / 1000)),
        ];
        if totals.bytes > 0 {
            parts.push(SharedString::from(fmt_bytes(totals.bytes)));
        }
        parts.push(rox_i18n::t!("status-count-plays", count = totals.plays));

        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .flex_none()
            .items_center()
            .gap_x(tokens::SPACE_MD)
            .px(tokens::SPACE_MD)
            .py(tokens::SPACE_SM)
            .border_t_1()
            .border_color(palette::border())
            .bg(palette::bg_panel())
            .text_xs()
            .text_color(palette::text_secondary())
            .when(selected, |d| {
                let clear = div()
                    .flex()
                    .items_center()
                    .p(px(3.))
                    .rounded(tokens::RADIUS)
                    .cursor_pointer()
                    .hover(|d| d.bg(palette::bg_control()))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| this.clear_selection(cx)),
                    )
                    .child(
                        svg()
                            .path(icons::CLOSE)
                            .size(px(10.))
                            .text_color(palette::accent()),
                    );
                let tip = rox_i18n::t!("filter-clear-selection");

                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(2.))
                        .text_color(palette::accent())
                        .child(rox_i18n::t!("query-source-selection"))
                        .child(Tip::keyed("power-clear-selection", tip).apply(clear)),
                )
            })
            .children(parts.into_iter().map(|part| div().child(part)))
            .when(totals.rating > 0, |d| {
                d.child(rox_panel_api::rating_ui::shown(totals.rating))
            })
            .children(
                self.error
                    .clone()
                    .map(|error| div().text_color(palette::tone_warn()).child(error)),
            )
    }

    fn query_row(&self, cx: &mut Context<Self>) -> Div {
        let toggle = small_button(
            rox_i18n::t!("smart-playlist-face-rules"),
            icons::SLIDERS,
            false,
            cx.listener(|this, _, _, cx| {
                this.show_rules = !this.show_rules;
                cx.notify();
            }),
        )
        .keyed("power-rules-toggle")
        .text_sm()
        .when(self.show_rules, |button| {
            button.bg(palette::bg_control_active())
        });
        let slip = crate::smart_playlist::query_note(self.query.read(cx).query())
            .map(|text| note(text, palette::tone_warn()));

        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(tokens::SPACE_XS)
            .p(tokens::SPACE_SM)
            .border_b_1()
            .border_color(palette::border())
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(tokens::SPACE_SM)
                    .child(toggle)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(self.query.update(cx, |query, cx| query.element(cx))),
                    ),
            )
            .children(slip)
    }

    /// Fits the columns to the window, less the rules' column.
    fn fit(&mut self, window: &Window, cx: &mut Context<Self>) {
        let side = match self.show_rules {
            true => palette::scaled_px(SIDE_W),
            false => px(0.),
        };
        // A hair under the width, or rounding brings up a sideways scrollbar.
        let room = f32::from(window.viewport_size().width - side) - 2.;
        if (self.room - room).abs() < 0.5 {
            return;
        }

        self.room = room;
        self.table.update(cx, |table, cx| {
            if table.delegate_mut().fit(room) {
                table.refresh(cx);
            }
        });
    }
}

impl Render for PowerSearch {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.fit(window, cx);

        let table = Table::new(&self.table)
            .bordered(false)
            // The widget's own ring marks one row, and the rows draw the whole selection.
            .row_selection_style(false)
            .with_size(Size::Size(palette::scaled_px(ROW_H)));

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(self.query_row(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_row()
                    .when(self.show_rules, |d| d.child(self.side()))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .child(self.actions(cx))
                            .child(
                                div()
                                    .flex_1()
                                    .min_h_0()
                                    .track_focus(&self.focus)
                                    .on_key_down(cx.listener(Self::on_key))
                                    .child(table),
                            )
                            .child(self.footer(cx)),
                    ),
            )
    }
}

fn keys_of(layout: &[ColumnSpec]) -> HashSet<String> {
    layout.iter().map(|spec| spec.key.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rox_library::TrackRow;
    use rox_library::rusqlite::Connection;

    fn track(path: &str, album_artist: &str, album: &str) -> TrackRow {
        TrackRow {
            remote_url: String::new(),
            remote_live: false,
            path: path.into(),
            sub: 0,
            cue: None,
            title: "Song".into(),
            artist: album_artist.into(),
            album_artist: album_artist.into(),
            album: album.into(),
            title_sort: String::new(),
            artist_sort: String::new(),
            album_artist_sort: String::new(),
            album_sort: String::new(),
            genre: String::new(),
            comment: String::new(),
            composer: String::new(),
            recording_id: String::new(),
            isrc: String::new(),
            month: 0,
            day: 0,
            year: 0,
            disc_no: 1,
            track_no: 1,
            duration_ms: 200_000,
            codec: "mp3".into(),
            bitrate_kbps: 320,
            sample_rate_hz: 44100,
            bit_depth: 0,
            rating: 0,
            replay_gain: Default::default(),
            bpm: None,
            size: 0,
            mtime: 0,
            ..Default::default()
        }
    }

    fn projection(rows: &[TrackRow]) -> Projection {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(&mut conn, rows).unwrap();
        Projection::load_serial(&conn, false).unwrap()
    }

    fn sorts(order: &Order) -> Vec<(SortKey, bool)> {
        order
            .sorts()
            .iter()
            .map(|sort| (sort.key, sort.descending))
            .collect()
    }

    #[test]
    fn a_heading_sorts_its_usual_way_then_the_other_then_not() {
        let order = clicked(&Order::default(), SortKey::Title, false);
        assert_eq!(sorts(&order), [(SortKey::Title, false)]);

        let order = clicked(&order, SortKey::Title, false);
        assert_eq!(sorts(&order), [(SortKey::Title, true)]);
        assert!(clicked(&order, SortKey::Title, false).is_base());

        let order = clicked(&Order::default(), SortKey::Plays, false);
        assert_eq!(sorts(&order), [(SortKey::Plays, true)]);
    }

    #[test]
    fn a_shifted_heading_sorts_behind_the_ones_before_it() {
        let order = clicked(&Order::default(), SortKey::Artist, false);
        let order = clicked(&order, SortKey::Year, true);
        assert_eq!(
            sorts(&order),
            [(SortKey::Artist, false), (SortKey::Year, false)]
        );

        // The leading one turns round in place, and goes on its own.
        let order = clicked(&order, SortKey::Artist, true);
        assert_eq!(
            sorts(&order),
            [(SortKey::Artist, true), (SortKey::Year, false)]
        );
        let order = clicked(&order, SortKey::Artist, true);
        assert_eq!(sorts(&order), [(SortKey::Year, false)]);

        // Unshifted, the clicked one is all there is.
        let order = clicked(&order, SortKey::Album, false);
        assert_eq!(sorts(&order), [(SortKey::Album, false)]);
    }

    #[test]
    fn every_opening_column_exists() {
        let made = columns::track_columns(&default_columns(), &HashMap::new());
        assert_eq!(made.len(), COLUMNS.len());
    }

    #[test]
    fn a_click_takes_a_row_a_toggle_or_a_range() {
        let (set, anchor) = click_selection(&HashSet::new(), None, 3, false, false);
        assert_eq!(set, HashSet::from([3]));
        assert_eq!(anchor, Some(3));

        let (set, anchor) = click_selection(&set, anchor, 5, false, true);
        assert_eq!(set, HashSet::from([3, 5]));
        assert_eq!(anchor, Some(5));
        let (off, _) = click_selection(&set, anchor, 5, false, true);
        assert_eq!(off, HashSet::from([3]));

        let (set, anchor) = click_selection(&set, Some(2), 4, true, false);
        assert_eq!(set, HashSet::from([2, 3, 4]));
        assert_eq!(anchor, Some(2));
        let (set, anchor) = click_selection(&set, anchor, 0, true, false);
        assert_eq!(set, HashSet::from([0, 1, 2]));
        assert_eq!(anchor, Some(2));

        let (set, anchor) = click_selection(&HashSet::new(), None, 7, true, false);
        assert_eq!(set, HashSet::from([7]));
        assert_eq!(anchor, Some(7));

        let (set, anchor) = click_selection(&HashSet::from([0, 1]), Some(5), 7, true, true);
        assert_eq!(set, HashSet::from([0, 1, 5, 6, 7]));
        assert_eq!(anchor, Some(5));
    }

    #[test]
    fn the_totals_count_a_cue_sheets_file_once() {
        let sheet = |sub: u16| TrackRow {
            sub,
            ..track("/m/b/sheet.flac", "Out", "Third")
        };
        let p = projection(&[
            track("/m/a/1.mp3", "In", "First"),
            track("/m/a/2.mp3", "In", "First"),
            sheet(1),
            sheet(2),
        ]);
        let sizes = p.db_id.iter().map(|&id| (id, 100)).collect();
        p.rating[0].store(80, Ordering::Relaxed);
        p.rating[1].store(60, Ordering::Relaxed);

        let totals = Totals::of(&p, 0..p.len() as u32, &sizes);
        assert_eq!(
            totals,
            Totals {
                tracks: 4,
                albums: 2,
                artists: 2,
                ms: 800_000,
                bytes: 300,
                plays: 0,
                rating: 70,
            }
        );
        assert_eq!(Totals::of(&p, [], &sizes), Totals::default());
    }
}
