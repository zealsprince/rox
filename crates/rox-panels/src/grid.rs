use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Instant;

use gpui::{
    Along, AnyElement, AnyView, App, Axis, Bounds, Context, Div, Entity, EventEmitter, FocusHandle,
    Focusable, ImageSource, KeyDownEvent, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent,
    ObjectFit, Pixels, ScrollStrategy, ScrollWheelEvent, SharedString, Size, StyleRefinement,
    Subscription, WeakEntity, Window, canvas, div, img, prelude::*, px, size, svg,
};
use gpui_component::button::Button;
use gpui_component::menu::{ContextMenuExt, PopupMenu, PopupMenuItem};
use gpui_component::scroll::Scrollbar;
use gpui_component::{Icon, Side, h_virtual_list, v_virtual_list};
use rox_core::QUEUE_CAP;
use rox_dock::{Panel, PanelEvent, TabPanel};
use rox_library::order::{Cut, Kind, Order};
use rox_library::projection::{Projection, QUERY_FIELDS, QueryField, SortKey};
use rox_library::text_tags::{first_name, names_of};
use rox_panel_api::actions::{FocusSearch, JumpToPlaying, PickOrder, TypeAheadNext, TypeAheadPrev};
use rox_panel_api::library_wait::{self, Face, LibraryWait};
use rox_panel_api::order::{OrderControl, Ordered, by_listens};
use rox_panel_api::pin::Pin;
use rox_panel_kit::config::{default_true, is_false, is_true, is_zero};
use rox_panel_kit::wall::{TILE_DIM_MAX, WallLayout, default_dim};
use serde::{Deserialize, Deserializer, Serialize};

use crate::assets::icons;
use crate::catalog::LibraryEvent;
use crate::design::{palette, tokens};
use crate::grid_core::{self, GridCore};
use crate::panel::{self, AppState, PageBody, PanelChrome, PanelSettings, Query, Section, toggle};
use crate::panel_settings;
use crate::preview::{self, Preview};
use crate::query::search::{SearchBox, SearchEvent};
use crate::query::shared_query::{
    QueryFields, QueryFieldsMut, QueryFilter, QuerySource, SharedQueryEvent,
};
use crate::selection::SelectionEvent;
use crate::settings::ui as settings_ui;
use crate::thumbs::Thumb;
use crate::track_ui::track_columns::{SourceMark, title_with_source};

mod settings_pages;
mod wall;

use wall::{Spot, Stage, Wall};

/// The top is the stored thumbnail's long side, so scrubbing never upscales.
const TILE_MIN: f32 = 96.;
const TILE_MAX: f32 = 256.;

const TILE_ROUNDING_MAX: f32 = 100.;

const TILE_GAP_MAX: f32 = 24.;

fn default_tile() -> f32 {
    192.
}

const CAPTION_HEADER_H: f32 = 24.;

const CAPTION_ALBUM_H: f32 = 18.;

const CAPTION_ROW_H: f32 = 16.;

fn caption_row(child: impl IntoElement) -> Div {
    div()
        .h(palette::scaled_px(CAPTION_ROW_H))
        .truncate()
        .text_xs()
        .text_color(palette::text_secondary())
        .child(child)
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TitleAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LetterSide {
    Start,
    #[default]
    End,
}

/// Reads an order, or the name of a fixed sort where a config holds one under `sort`.
fn order_or_named<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Order, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Stored {
        Order(Order),
        Named(String),
    }

    Ok(match Stored::deserialize(deserializer)? {
        Stored::Order(order) => order,

        Stored::Named(name) => named_order(&name),
    })
}

fn named_order(name: &str) -> Order {
    match name {
        "album" => Order::by(SortKey::Album, false),

        "year" => Order::by(SortKey::Year, false),

        "added" => Order::by(SortKey::Added, true),

        "plays" => Order::by(SortKey::Plays, true),

        _ => Order::default(),
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct GridConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    #[serde(default)]
    pub query: String,

    #[serde(default)]
    pub search: bool,
    #[serde(default)]
    pub query_source: QuerySource,
    #[serde(default = "default_true")]
    pub vertical: bool,
    #[serde(
        default,
        alias = "sort",
        deserialize_with = "order_or_named",
        skip_serializing_if = "Order::is_base"
    )]
    pub order: Order,

    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub sort_button: bool,

    #[serde(default)]
    pub letters: bool,

    #[serde(default)]
    pub letters_compact: bool,
    #[serde(default)]
    pub letters_side: LetterSide,

    #[serde(default = "default_tile")]
    pub tile: f32,
    #[serde(default)]
    pub follow_playing: bool,

    #[serde(default)]
    pub select_playing: bool,

    #[serde(default)]
    pub resume_playing: bool,

    #[serde(default)]
    pub smooth_follow: bool,

    #[serde(default)]
    pub dim_playing: bool,

    #[serde(default)]
    pub desaturate_playing: bool,

    #[serde(default)]
    pub dim_always: bool,

    #[serde(default = "default_dim")]
    pub dim: f32,

    #[serde(default)]
    pub rounding: f32,

    #[serde(default)]
    pub gap: f32,

    #[serde(default)]
    pub labels: bool,
    #[serde(default)]
    pub label_align: TitleAlign,
    #[serde(default = "default_true")]
    pub label_artist: bool,
    #[serde(default)]
    pub label_genre: bool,
    #[serde(default)]
    pub label_year: bool,
    #[serde(default)]
    pub label_added: bool,
    #[serde(default)]
    pub label_modified: bool,
    #[serde(default)]
    pub label_intake: bool,
    #[serde(default)]
    pub label_last_played: bool,
    #[serde(default)]
    pub label_duration: bool,
    #[serde(default)]
    pub label_tracks: bool,

    #[serde(default, skip_serializing_if = "is_false")]
    pub source_icon: bool,

    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub animated: bool,

    #[serde(default, skip_serializing_if = "is_zero")]
    pub scroll: usize,
}

impl Default for GridConfig {
    fn default() -> Self {
        GridConfig {
            chrome: PanelChrome::default(),
            query: String::new(),
            search: false,
            query_source: QuerySource::default(),
            vertical: true,
            order: Order::default(),
            sort_button: true,
            letters: false,
            letters_compact: false,
            letters_side: LetterSide::default(),
            tile: default_tile(),
            follow_playing: false,
            select_playing: false,
            resume_playing: false,
            smooth_follow: false,
            dim_playing: false,
            desaturate_playing: false,
            dim_always: false,
            dim: default_dim(),
            rounding: 0.,
            gap: 0.,
            labels: false,
            label_align: TitleAlign::default(),
            label_artist: true,
            label_genre: false,
            label_year: false,
            label_added: false,
            label_modified: false,
            label_intake: false,
            label_last_played: false,
            label_duration: false,
            label_tracks: false,
            source_icon: false,
            animated: true,
            scroll: 0,
        }
    }
}

pub fn builtin_presets() -> Vec<(&'static str, GridConfig)> {
    vec![
        (
            "grid-preset-spotlight",
            GridConfig {
                tile: TILE_MAX,
                gap: 0.,
                rounding: 0.,
                labels: false,
                follow_playing: true,
                resume_playing: true,
                smooth_follow: true,
                dim_playing: true,
                desaturate_playing: true,
                dim: 75.,
                ..GridConfig::default()
            },
        ),
        (
            "grid-preset-compact",
            GridConfig {
                tile: TILE_MIN,
                gap: 2.,
                rounding: 6.,
                labels: false,
                letters: true,
                letters_compact: true,
                ..GridConfig::default()
            },
        ),
        (
            "grid-preset-browse",
            GridConfig {
                search: true,
                letters: true,
                tile: 160.,
                gap: 12.,
                rounding: 4.,
                labels: true,
                label_align: TitleAlign::Center,
                label_year: true,
                label_genre: true,
                label_tracks: true,
                label_duration: true,
                ..GridConfig::default()
            },
        ),
        (
            "grid-preset-shelf",
            GridConfig {
                vertical: false,
                tile: 128.,
                gap: 8.,
                rounding: 4.,
                labels: true,
                label_align: TitleAlign::Center,
                ..GridConfig::default()
            },
        ),
        (
            "grid-preset-new-arrivals",
            GridConfig {
                order: Order::by(SortKey::Added, true),
                tile: 160.,
                gap: 12.,
                rounding: 4.,
                labels: true,
                label_added: true,
                ..GridConfig::default()
            },
        ),
    ]
}

impl GridConfig {
    pub fn caption_height(&self) -> f32 {
        if !self.labels {
            return 0.;
        }
        let active = METADATA_FIELDS.iter().filter(|f| (f.get)(self)).count();
        CAPTION_HEADER_H + (active as f32 * CAPTION_ROW_H)
    }
}

#[derive(Clone, Copy)]
struct MetadataField {
    key: &'static str,
    get: fn(&GridConfig) -> bool,
    set: fn(&mut GridConfig, bool),
}

const METADATA_FIELDS: &[MetadataField] = &[
    MetadataField {
        key: "head-piece-artist",
        get: |c| c.label_artist,
        set: |c, v| c.label_artist = v,
    },
    MetadataField {
        key: "head-piece-genre",
        get: |c| c.label_genre,
        set: |c, v| c.label_genre = v,
    },
    MetadataField {
        key: "head-piece-year",
        get: |c| c.label_year,
        set: |c, v| c.label_year = v,
    },
    MetadataField {
        key: "smart-playlist-sort-added",
        get: |c| c.label_added,
        set: |c, v| c.label_added = v,
    },
    MetadataField {
        key: "order-key-modified",
        get: |c| c.label_modified,
        set: |c, v| c.label_modified = v,
    },
    MetadataField {
        key: "order-key-intake",
        get: |c| c.label_intake,
        set: |c, v| c.label_intake = v,
    },
    MetadataField {
        key: "metadata-field-last-played",
        get: |c| c.label_last_played,
        set: |c, v| c.label_last_played = v,
    },
    MetadataField {
        key: "head-piece-time",
        get: |c| c.label_duration,
        set: |c, v| c.label_duration = v,
    },
    MetadataField {
        key: "head-piece-tracks",
        get: |c| c.label_tracks,
        set: |c, v| c.label_tracks = v,
    },
];

struct Cell {
    /// Which album of the library's index this is.
    unit: u32,
    start: usize,
    len: u32,
    art: Option<Option<PathBuf>>,
    /// The one source all its tracks come from, as the library numbers them.
    source: Option<Option<u32>>,
    dim: Option<f32>,
}

fn cell_at(cells: &[Cell], view_ix: usize) -> Option<usize> {
    grid_core::cell_holding(cells, view_ix, |cell| (cell.start, cell.len))
}

#[derive(Default)]
struct TileLabels {
    album: SharedString,
    album_reading: SharedString,
    artist: SharedString,
    artist_reading: SharedString,
    genre: SharedString,
    year: u16,
    added: i64,
    modified: i64,
    intake: i64,
    last_played: Option<i64>,
    duration_ms: u64,
    tracks: u32,
}

const FALLBACK_COLS: usize = 4;

const PREFETCH_ROWS: usize = 2;

pub struct GridPanel {
    state: AppState,
    config: GridConfig,
    core: GridCore,
    view: Arc<Vec<u32>>,
    cells: Vec<Cell>,
    sources: HashMap<u32, SourceMark>,
    search: Entity<SearchBox>,
    order_control: Entity<OrderControl>,
    focus: FocusHandle,
    wait: Entity<LibraryWait>,
    preview: Entity<Preview>,
    /// The pointer left the window, with `hovered` still on the last tile it crossed.
    pointer_away: bool,
    /// The tile `preview` is aimed at.
    aimed: Option<usize>,
    /// Whether `preview` had a frame to show at the last draw.
    on_show: bool,
    spot: Rc<std::cell::Cell<Option<Spot>>>,
    wall: Entity<Wall>,
    stage: Entity<Stage>,
    _preview_changed: Subscription,
    _library_changed: Subscription,
    _thumbs_changed: Subscription,
    _search_events: Subscription,
    _query_changed: Subscription,
    _selection_changed: Subscription,
    _jumps: Subscription,
    _player_changed: Subscription,
    _type_ahead_blur: Subscription,
}

impl GridPanel {
    pub fn new(
        state: AppState,
        config: GridConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let wait = cx.new(|_| LibraryWait::new(state.library.clone()));
        let _library_changed = cx.subscribe(
            &state.library,
            |this: &mut Self, _, event: &LibraryEvent, cx| match event {
                LibraryEvent::Updated => {
                    let was = this.core.playing_ix;
                    this.rebuild(cx);

                    if this.config.follow_playing && this.core.playing_ix != was {
                        this.follow_playing(cx);
                    }
                }
                LibraryEvent::Played if this.config.labels && this.config.label_last_played => {
                    cx.notify();
                }

                LibraryEvent::PlaysReloaded => {
                    if by_listens(&this.config.order) {
                        this.resort_keeping_picks(cx);
                    }
                    cx.notify();
                }
                _ => {}
            },
        );
        let _thumbs_changed = cx.observe(&state.thumbs, |_, _, cx| cx.notify());
        let initial = match config.query_source {
            QuerySource::Global => state.query.read(cx).text().to_string(),
            QuerySource::Local | QuerySource::Selection => config.query.clone(),
        };
        let search = cx.new(|cx| SearchBox::new("query-search", &initial, window, cx).small());
        let _search_events = cx.subscribe_in(&search, window, Self::on_search_event);
        let _query_changed = cx.subscribe(
            &state.query,
            |this: &mut Self, _, _: &SharedQueryEvent, cx| {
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
        let _player_changed = cx.observe(&state.player, |this: &mut Self, _, cx| {
            this.sync_playing(cx)
        });

        let restore = (!config.follow_playing && !config.select_playing && config.scroll > 0)
            .then_some(config.scroll);
        let focus = cx.focus_handle().tab_stop(true);
        let panel = cx.weak_entity();
        let _type_ahead_blur = window.on_focus_out(&focus, cx, move |_, _, cx| {
            panel
                .update(cx, |this: &mut GridPanel, cx| {
                    this.core.clear_type_ahead(cx);
                })
                .ok();
        });
        let order_control = cx
            .new(|cx| OrderControl::new(Kind::Album, Some(Cut::Album), state.library.clone(), cx));
        rox_panel_api::order::enlist(cx);

        let panel_id = cx.entity_id();
        let library = state.library.clone();
        let preview = cx.new(|cx| Preview::new(panel_id, library, cx));
        // The wall gives the tile up when the clip has something to show, and takes it back.
        let _preview_changed = cx.observe(&preview, |this: &mut Self, preview, cx| {
            if preview.read(cx).frame().is_some() != this.on_show {
                cx.notify();
            }
        });
        let grid = cx.entity();
        let wall = cx.new(|cx| Wall::new(&grid, cx));
        let stage = cx.new(|cx| Stage::new(grid.downgrade(), &preview, cx));

        let mut this = GridPanel {
            state,
            config,
            core: GridCore::new(cx.entity_id(), restore, selection_ids),
            view: Arc::new(Vec::new()),
            cells: Vec::new(),
            sources: HashMap::new(),
            search,
            order_control,
            focus,
            wait,
            preview,
            pointer_away: false,
            aimed: None,
            on_show: false,
            spot: Rc::default(),
            wall,
            stage,
            _preview_changed,
            _library_changed,
            _thumbs_changed,
            _search_events,
            _query_changed,
            _selection_changed,
            _jumps,
            _player_changed,
            _type_ahead_blur,
        };
        this.rebuild(cx);

        this.sync_playing(cx);
        this
    }

    fn sync_playing(&mut self, cx: &mut Context<Self>) {
        if !self.core.sync_playing(&self.state.player, cx) {
            return;
        }
        self.core.playing_ix = self.playing_cell(cx);
        if self.config.follow_playing {
            self.follow_playing(cx);
        }
        if self.config.select_playing {
            self.core.select_due = true;
        }
        cx.notify();
    }

    fn playing_cell(&self, cx: &App) -> Option<usize> {
        let key = self.core.playing_key.as_ref()?;
        let library = self.state.library.read(cx);
        let id = library.id_for_key(key)?;
        let projection = library.projection()?;
        let view_ix = self
            .view
            .iter()
            .position(|&row| projection.db_id[row as usize] == id)?;
        cell_at(&self.cells, view_ix)
    }

    fn follow_playing(&mut self, cx: &mut Context<Self>) {
        let lanes = self.lanes();
        self.core.follow(lanes, cx);
    }

    fn jump_to_playing(&mut self, cx: &mut Context<Self>) {
        let Some(cell_ix) = self.core.playing_ix else {
            return;
        };
        self.core.select_only(cell_ix);
        self.publish_selection(cx);
        self.follow_playing(cx);
    }

    fn open_on_playing(&mut self, cx: &mut Context<Self>) {
        self.jump_to_playing(cx);
        self.core.open_on_playing();
    }

    /// Picks the playing album when Select Playing has one due. Runs from a render, so a grid
    /// that isn't showing catches up when it's shown.
    fn select_playing(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.core.pick_playing() {
            return false;
        }

        self.publish_selection(cx);
        cx.notify();
        true
    }

    /// Hands the grid's pick to the shared selection again, picking the playing album first
    /// when one is due.
    pub fn restate_selection(&mut self, cx: &mut Context<Self>) {
        if !self.select_playing(cx) {
            self.publish_selection(cx);
        }
    }

    fn toggle_select_playing(&mut self, cx: &mut Context<Self>) {
        self.config.select_playing = !self.config.select_playing;
        self.core.select_due = self.config.select_playing;
        cx.notify();
    }

    fn touch_resume(&mut self, cx: &mut Context<Self>) {
        self.core.touch();
        if self.config.resume_playing {
            self.core.resume_idle.touch(cx, Self::resume_to_playing);
        }
    }

    fn resume_to_playing(&mut self, cx: &mut Context<Self>) {
        if self.config.resume_playing {
            self.follow_playing(cx);
        }
    }

    fn toggle_follow_playing(&mut self, cx: &mut Context<Self>) {
        self.config.follow_playing = !self.config.follow_playing;
        if self.config.follow_playing {
            self.follow_playing(cx);
        }
        cx.notify();
    }

    fn set_orientation(&mut self, vertical: bool, cx: &mut Context<Self>) {
        if self.config.vertical == vertical {
            return;
        }
        self.config.vertical = vertical;
        self.core.reshape();
        cx.notify();
    }

    fn rebuild(&mut self, cx: &mut Context<Self>) {
        self.cells.clear();
        self.sources.clear();
        self.core.selected.clear();
        self.core.anchor = None;
        self.core.cursor = None;
        self.core.hovered = None;
        let query = self.effective_query(cx);
        let filter = self.effective_filter(cx);
        let library = self.state.library.read(cx);

        self.view = Arc::new(Vec::new());
        if let (Some(projection), Some(albums)) = (library.projection(), library.units(Cut::Album))
        {
            let hit = grid_core::hits(projection, &query, &filter);
            let (view, runs) = albums.cut_rows(hit.as_deref());
            self.view = view;
            self.cells = runs
                .into_iter()
                .map(|run| Cell {
                    unit: run.unit,
                    start: run.start,
                    len: run.len,
                    art: None,
                    source: None,
                    dim: None,
                })
                .collect();
        }
        self.sort_cells(cx);
        self.fill_letters(cx);

        self.core.playing_ix = self.playing_cell(cx);
        cx.notify();
    }

    fn letter_rail(&self, cx: &mut Context<Self>) -> Option<Div> {
        if !self.config.letters {
            return None;
        }
        let first = self.core.letter_hold.unwrap_or_else(|| self.first_cell());
        let active = self.core.letter_active(first);
        let horizontal = self.axis() == Axis::Horizontal;
        let start = self.config.letters_side == LetterSide::Start;
        let rail = panel::letter_rail(
            &self.core.letters,
            active,
            horizontal,
            self.config.letters_compact,
            |this: &mut Self, first, cx| {
                this.touch_resume(cx);
                this.core.scroll_to_letter(first, this.lanes(), cx);
            },
            cx,
        )?;
        Some(grid_core::rail_frame(rail, horizontal, start))
    }

    fn sort_cells(&mut self, cx: &App) {
        if self.config.order.is_base() || self.cells.is_empty() {
            return;
        }
        let library = self.state.library.read(cx);
        let (Some(projection), Some(albums)) = (library.projection(), library.units(Cut::Album))
        else {
            return;
        };

        albums.sort_by(projection, &self.config.order, &mut self.cells, |cell| {
            cell.unit
        });
    }

    fn fill_letters(&mut self, cx: &App) {
        let library = self.state.library.read(cx);

        self.core.letters = match (library.projection(), library.units(Cut::Album)) {
            (Some(projection), Some(albums)) => grid_core::rail(
                &albums,
                projection,
                &self.config.order,
                self.cells.iter().map(|cell| cell.unit),
            ),

            _ => Vec::new(),
        };
    }

    fn resort_keeping_picks(&mut self, cx: &mut Context<Self>) {
        let start_of = |cells: &[Cell], ix: usize| cells.get(ix).map(|c| c.start);
        let selected: Vec<usize> = self
            .core
            .selected
            .iter()
            .filter_map(|&ix| start_of(&self.cells, ix))
            .collect();
        let anchor = self.core.anchor.and_then(|ix| start_of(&self.cells, ix));
        let cursor = self.core.cursor.and_then(|ix| start_of(&self.cells, ix));
        let hovered = self.core.hovered.and_then(|ix| start_of(&self.cells, ix));
        let playing = self
            .core
            .playing_ix
            .and_then(|ix| start_of(&self.cells, ix));

        self.sort_cells(cx);
        self.fill_letters(cx);

        let by_start: HashMap<usize, usize> = self
            .cells
            .iter()
            .enumerate()
            .map(|(ix, cell)| (cell.start, ix))
            .collect();
        self.core.selected = selected
            .iter()
            .filter_map(|start| by_start.get(start).copied())
            .collect();
        self.core.anchor = anchor.and_then(|start| by_start.get(&start).copied());
        self.core.cursor = cursor.and_then(|start| by_start.get(&start).copied());
        self.core.hovered = hovered.and_then(|start| by_start.get(&start).copied());
        self.core.playing_ix = playing.and_then(|start| by_start.get(&start).copied());
    }

    /// The title row only repaints when the tab panel is notified.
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
                self.core.refresh_title_bar(cx);
            }

            SearchEvent::Dismissed => {
                window.focus(&self.focus);
                cx.notify();
                self.core.refresh_title_bar(cx);
            }
            SearchEvent::Submitted => {}
        }
    }

    fn ids_for(&self, ix: usize, cx: &App) -> Vec<i64> {
        let Some(cell) = self.cells.get(ix) else {
            return Vec::new();
        };
        let library = self.state.library.read(cx);
        let Some(projection) = library.projection() else {
            return Vec::new();
        };
        self.view[cell.start..]
            .iter()
            .take((cell.len as usize).min(QUEUE_CAP))
            .map(|&row| projection.db_id[row as usize])
            .collect()
    }

    fn cell_artist(&self, ix: usize, cx: &App) -> Option<String> {
        let cell = self.cells.get(ix)?;
        let row = *self.view.get(cell.start)?;
        let library = self.state.library.read(cx);
        let projection = library.projection()?;
        Some(projection.resolve(row).artist.to_string())
    }

    /// The album artist, empty for an album with none, and the title of the album at `ix`.
    fn cell_album(&self, ix: usize, cx: &App) -> Option<(String, String)> {
        let cell = self.cells.get(ix)?;
        let row = *self.view.get(cell.start)?;
        let library = self.state.library.read(cx);
        let view = library.projection()?.resolve(row);
        Some((view.album_artist.to_string(), view.album.to_string()))
    }

    /// Selects the album by `artist` called `title` and scrolls to it, as a click on its tile
    /// would. False when the grid doesn't show it.
    pub fn reveal_album(&mut self, artist: &str, title: &str, cx: &mut Context<Self>) -> bool {
        // An older pin holds the first of several album artists alone.
        let find = |by: &dyn Fn(&str) -> bool| {
            (0..self.cells.len()).find(|&ix| {
                self.cell_album(ix, cx)
                    .is_some_and(|(held, t)| t == title && by(&held))
            })
        };
        let found =
            find(&|held| held == artist).or_else(|| find(&|held| first_name(held) == artist));
        let Some(ix) = found else {
            return false;
        };

        // A pin's pick holds until the next track change.
        self.core.select_due = false;
        self.core.follow_cell = None;
        self.core.select_only(ix);
        self.publish_selection(cx);
        self.core.scroll_to_cell(ix, self.lanes(), cx);
        cx.notify();
        true
    }

    /// The track an album's cover comes from. None for tracks that only share a missing album.
    fn art_id(&self, ix: usize, cx: &App) -> Option<i64> {
        let cell = self.cells.get(ix)?;
        let row = *self.view.get(cell.start)?;
        let projection = self.state.library.read(cx).projection()?;

        projection
            .resolve(row)
            .wears_art(cell.len as usize)
            .then(|| projection.db_id[row as usize])
    }

    fn art_path(&mut self, ix: usize, cx: &Context<Self>) -> Option<PathBuf> {
        if let Some(art) = self.cells.get(ix).and_then(|cell| cell.art.clone()) {
            return art;
        }
        let path = self.art_id(ix, cx).and_then(|id| {
            let library = self.state.library.read(cx);
            library.paths_for(&[id]).ok()?.pop()
        });
        if let Some(cell) = self.cells.get_mut(ix) {
            cell.art = Some(path.clone());
        }
        path
    }

    /// Finds the source `source_mark` shows for the album at `ix`.
    fn resolve_source(&mut self, ix: usize, cx: &App) {
        let Some(cell) = self.cells.get_mut(ix).filter(|cell| cell.source.is_none()) else {
            return;
        };
        let library = self.state.library.read(cx);
        let Some(projection) = library.projection() else {
            return;
        };

        let rows = &self.view[cell.start..cell.start + cell.len as usize];
        let source = grid_core::only_source(&projection.source, rows);
        cell.source = Some(source);

        if let Some(source) = source {
            self.sources.entry(source).or_insert_with(|| {
                SourceMark::resolve(&projection.sources.strings[source as usize])
            });
        }
    }

    fn source_mark(&self, ix: usize) -> Option<&SourceMark> {
        if !self.config.source_icon {
            return None;
        }

        self.sources.get(&self.cells.get(ix)?.source??)
    }

    fn select(&mut self, ix: usize, modifiers: Modifiers, cx: &mut Context<Self>) {
        self.core.select(ix, modifiers, false);
        self.publish_selection(cx);
        cx.notify();
    }

    /// Hands the tiles picked here to the shared selection, the same ones again when nothing
    /// changed, so a list following the selection shows them.
    pub fn publish_selection(&mut self, cx: &mut Context<Self>) {
        let ixs = self.core.sorted_selection();
        let ids: Vec<i64> = ixs.iter().flat_map(|&ix| self.ids_for(ix, cx)).collect();
        let source = cx.entity_id();
        self.state
            .selection
            .update(cx, |selection, cx| selection.set(ids, source, cx));
    }

    fn on_panel_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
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
        let key = keystroke.key.as_str();
        if let Some(delta) = self.wall().step(key) {
            self.move_cursor(delta, shift, cx);
            return;
        }
        match key {
            "escape" => {
                if !self.core.clear_type_ahead(cx) {
                    self.deselect(cx);
                }
            }
            "pageup" => self.move_cursor(-self.wall().page_step(), shift, cx),
            "pagedown" => self.move_cursor(self.wall().page_step(), shift, cx),
            "home" => self.set_cursor(0, shift, cx),
            "end" => {
                let last = self.cells.len().saturating_sub(1);
                self.set_cursor(last, shift, cx);
            }
            "enter" => self.play_cursor(cx),
            _ => {
                let Some(text) = &keystroke.key_char else {
                    return;
                };
                if text == " " && !panel::type_ahead_live(self.core.type_ahead_at) {
                    return;
                }
                // Stop here so the text doesn't also fire the workspace's space-bound TogglePlayback.
                cx.stop_propagation();
                self.type_to(text.clone(), cx);
            }
        }
    }

    fn play_cursor(&mut self, cx: &mut Context<Self>) {
        let ixs = self.core.cursor_targets();
        if !ixs.is_empty() {
            self.play_many(ixs, cx);
        }
    }

    fn set_cursor(&mut self, ix: usize, extend: bool, cx: &mut Context<Self>) {
        if !self.core.set_cursor(ix, extend, self.cells.len()) {
            return;
        }
        self.publish_selection(cx);
        self.core.scroll_to_cell(ix, self.lanes(), cx);
    }

    fn move_cursor(&mut self, delta: isize, extend: bool, cx: &mut Context<Self>) {
        if let Some(target) = self.core.cursor_step(delta, self.cells.len()) {
            self.set_cursor(target, extend, cx);
        }
    }

    fn select_all(&mut self, cx: &mut Context<Self>) {
        if self.cells.is_empty() {
            return;
        }
        self.core.selected = (0..self.cells.len()).collect();
        self.core.anchor = Some(0);
        self.publish_selection(cx);
        cx.notify();
    }

    fn deselect(&mut self, cx: &mut Context<Self>) {
        if self.core.deselect() {
            self.publish_selection(cx);
            cx.notify();
        }
    }

    fn type_ahead_pin(phrase: &str) -> Option<(bool, &str)> {
        let (name, rest) = phrase.split_once(':')?;
        let (_, field) = QUERY_FIELDS
            .iter()
            .find(|(known, _)| known.eq_ignore_ascii_case(name))?;
        match field {
            QueryField::Album | QueryField::Title => Some((false, rest)),
            QueryField::Artist | QueryField::AlbumArtist => Some((true, rest)),
            _ => None,
        }
    }

    fn type_to(&mut self, text: String, cx: &mut Context<Self>) {
        let grown = panel::type_ahead_grow(
            &mut self.core.type_ahead,
            &mut self.core.type_ahead_at,
            text,
        );

        panel::type_ahead_fade(cx);
        cx.notify();
        let len = self.cells.len();
        if len == 0 {
            return;
        }
        let needle = self.core.type_ahead.to_lowercase();
        let pin = Self::type_ahead_pin(&needle);
        let anchor = self.core.type_anchor();
        let start = match anchor {
            Some(ix) if grown => ix,
            Some(ix) => ix + 1,
            None => 0,
        };
        let hit = {
            let library = self.state.library.read(cx);
            library.projection().and_then(|projection| {
                (0..len)
                    .map(|off| (start + off) % len)
                    .find(|&ix| self.type_hit(projection, ix, pin, &needle))
            })
        };
        if let Some(ix) = hit {
            self.core.select_only(ix);
            self.publish_selection(cx);
            self.core.scroll_to_cell(ix, self.lanes(), cx);
        }
    }

    fn type_step(&mut self, back: bool, cx: &mut Context<Self>) {
        if self.core.type_ahead.is_empty() {
            return;
        }
        let len = self.cells.len();
        if len == 0 {
            return;
        }
        cx.notify();
        let needle = self.core.type_ahead.to_lowercase();
        let pin = Self::type_ahead_pin(&needle);
        let anchor = self.core.type_anchor();
        let hit = {
            let library = self.state.library.read(cx);
            library.projection().and_then(|projection| {
                panel::type_ahead_scan(len, anchor, back)
                    .find(|&ix| self.type_hit(projection, ix, pin, &needle))
            })
        };
        if let Some(ix) = hit {
            self.core.select_only(ix);
            self.publish_selection(cx);
            self.core.scroll_to_cell(ix, self.lanes(), cx);
        }
    }

    fn type_hit(
        &self,
        projection: &Projection,
        ix: usize,
        pin: Option<(bool, &str)>,
        needle: &str,
    ) -> bool {
        let Some(&row) = self
            .cells
            .get(ix)
            .and_then(|cell| self.view.get(cell.start))
        else {
            return false;
        };
        let i = row as usize;
        let album = projection.albums.lower.get(projection.album[i] as usize);
        let artist = projection
            .album_artists
            .lower
            .get(projection.album_artist[i] as usize);
        match pin {
            Some((true, rest)) => artist.is_some_and(|text| panel::type_ahead_hit(text, rest)),
            Some((false, rest)) => album.is_some_and(|text| panel::type_ahead_hit(text, rest)),
            None => [album, artist]
                .iter()
                .any(|text| text.is_some_and(|text| panel::type_ahead_hit(text, needle))),
        }
    }

    fn play(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.play_many(vec![ix], cx);
    }

    fn play_many(&mut self, ixs: Vec<usize>, cx: &mut Context<Self>) {
        let ids: Vec<i64> = ixs
            .iter()
            .flat_map(|&ix| self.ids_for(ix, cx))
            .take(QUEUE_CAP)
            .collect();
        let name = match ixs[..] {
            [ix] => self.cell_album(ix, cx).map(|(_, album)| album),
            _ => None,
        };
        self.core.play_ids(&ids, name, &self.state, cx);
    }

    fn caption_height(&self) -> f32 {
        self.config.caption_height() * self.core.caption_scale
    }

    fn wall(&self) -> WallLayout {
        WallLayout {
            cross: self.core.cross,
            tile: self.config.tile,
            gap: self.config.gap,
            labels: self.config.labels,
            vertical: self.config.vertical,
            dim: self.config.dim,
            dim_playing: self.config.dim_playing,
            dim_always: self.config.dim_always,
            desaturate_playing: self.config.desaturate_playing,
            hovered: self.core.hovered,
            playing_ix: self.core.playing_ix,
            playing: self.core.playing,
            fallback_lanes: FALLBACK_COLS,
            label_h: Some(self.caption_height()),
        }
    }

    fn lanes(&self) -> usize {
        self.wall().lanes()
    }

    fn label_height(&self) -> f32 {
        self.wall().label_height()
    }

    fn axis(&self) -> Axis {
        self.wall().axis()
    }

    fn first_cell(&self) -> usize {
        self.wall().first_cell(
            self.core.restore,
            self.core.scroll.base_handle().offset(),
            self.cells.len(),
        )
    }

    fn tile_side(&self) -> Pixels {
        self.wall().tile_side()
    }

    fn dim_target(&self, ix: usize) -> f32 {
        self.wall().dim_target(ix)
    }

    fn desaturated(&self, ix: usize) -> bool {
        self.wall().desaturated(ix)
    }

    fn tile(&mut self, ix: usize, side: Pixels, cx: &mut Context<Self>) -> AnyElement {
        let dim = match self.cells.get(ix).and_then(|cell| cell.dim) {
            Some(dim) => dim,
            None => {
                let target = self.dim_target(ix);
                if let Some(cell) = self.cells.get_mut(ix) {
                    cell.dim = Some(target);
                }
                target
            }
        };
        if self.config.source_icon {
            self.resolve_source(ix, cx);
        }
        let path = self.art_path(ix, cx);
        let thumb = match path {
            Some(path) => self
                .state
                .thumbs
                .update(cx, |thumbs, cx| thumbs.get(&path, cx)),
            None => Thumb::Missing,
        };
        let labels = self.config.labels;
        let cover = match self.moves(ix) {
            true => div().size(side),
            false => {
                let art = match thumb {
                    Thumb::Ready(image) => Some(image.into()),
                    _ => None,
                };
                self.cover(ix, side, art, cx)
            }
        };
        let cover = cover.children(self.spot_probe(ix));
        div()
            .id(ix)
            .w(side)
            .flex()
            .flex_col()
            .when(dim < 1., |d| d.opacity(dim))
            .cursor_pointer()
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                let target = hovered.then_some(ix);
                if this.core.hovered != target && (this.core.hovered == Some(ix) || *hovered) {
                    this.core.hovered = target;

                    this.core.dim_fading = true;
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseUpEvent, window, cx| {
                    if this.core.flick.scrolled() {
                        return;
                    }
                    this.focus.focus(window);
                    if event.click_count > 1 {
                        this.play(ix, cx);
                    } else {
                        this.select(ix, event.modifiers, cx);
                    }
                }),
            )
            .child(cover)
            .when(labels, |d| d.child(self.caption(ix, side, cx)))
            .into_any_element()
    }

    /// The tile's square: the art, or a stand-in for none, with what's marked over it.
    fn cover(&self, ix: usize, side: Pixels, art: Option<ImageSource>, cx: &App) -> Div {
        // Round the image itself, not just the tile: gpui content masks stay rectangular.
        let radius = side * (self.config.rounding / 200.);
        let content: AnyElement = match art {
            Some(image) => img(image)
                .size_full()
                .overflow_hidden()
                .object_fit(ObjectFit::Cover)
                .grayscale(self.desaturated(ix))
                .rounded(radius)
                .into_any_element(),
            None => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    svg()
                        .path(icons::MUSIC)
                        .size(px(24.))
                        .text_color(palette::text_faint()),
                )
                .into_any_element(),
        };

        div()
            .w(side)
            .h(side)
            .relative()
            .overflow_hidden()
            .rounded(radius)
            .bg(palette::bg_elevated())
            .child(content)
            .when(!self.config.labels && self.core.hovered == Some(ix), |d| {
                d.child(self.label(ix, cx))
            })
            .when(self.core.selected.contains(&ix), |d| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .border_2()
                        .rounded(radius)
                        .border_color(palette::accent()),
                )
            })
    }

    fn cell_labels(&self, ix: usize, cx: &App) -> TileLabels {
        let library = self.state.library.read(cx);
        match (self.cells.get(ix), library.projection()) {
            (Some(cell), Some(projection)) => {
                let rows = &self.view[cell.start..cell.start + cell.len as usize];
                if rows.is_empty() {
                    return TileLabels::default();
                }
                let first_row = rows[0];
                let v = projection.resolve(first_row);

                let (artist, artist_reading) = if v.album_artist.is_empty() {
                    (v.artist, v.artist_sort)
                } else {
                    (v.album_artist, v.album_artist_sort)
                };

                let genre = if self.config.label_genre {
                    rows.iter()
                        .map(|&r| &projection.genres.strings[projection.genre[r as usize] as usize])
                        .find(|g| !g.is_empty())
                        .map(|g| SharedString::from(g.to_string()))
                        .unwrap_or_default()
                } else {
                    SharedString::default()
                };

                let year = if self.config.label_year {
                    rows.iter()
                        .map(|&r| projection.year[r as usize])
                        .find(|&y| y > 0)
                        .unwrap_or(0)
                } else {
                    0
                };

                let added = if self.config.label_added {
                    rows.iter()
                        .map(|&r| projection.added[r as usize])
                        .max()
                        .unwrap_or(0)
                } else {
                    0
                };

                let modified = if self.config.label_modified {
                    rows.iter()
                        .map(|&r| projection.modified[r as usize])
                        .max()
                        .map_or(0, i64::from)
                } else {
                    0
                };

                let intake = if self.config.label_intake {
                    rows.iter()
                        .map(|&r| projection.intake[r as usize])
                        .max()
                        .map_or(0, i64::from)
                } else {
                    0
                };

                let duration_ms = if self.config.label_duration {
                    rows.iter()
                        .map(|&r| projection.duration_ms[r as usize] as u64)
                        .sum()
                } else {
                    0
                };

                let last_played = if self.config.label_last_played {
                    rows.iter()
                        .map(|&r| projection.last_played[r as usize].load(Ordering::Relaxed))
                        .max()
                        .filter(|&at| at > 0)
                        .map(i64::from)
                } else {
                    None
                };

                TileLabels {
                    album: SharedString::from(v.album.to_string()),
                    album_reading: SharedString::from(v.album_sort.to_string()),
                    artist: SharedString::from(artist.to_string()),
                    artist_reading: SharedString::from(artist_reading.to_string()),
                    genre,
                    year,
                    added,
                    modified,
                    intake,
                    last_played,
                    duration_ms,
                    tracks: cell.len,
                }
            }
            _ => TileLabels::default(),
        }
    }

    fn label(&self, ix: usize, cx: &App) -> Div {
        let TileLabels {
            album,
            album_reading,
            artist,
            artist_reading,
            ..
        } = self.cell_labels(ix, cx);
        let readings = crate::settings::show_readings();
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .px(tokens::SPACE_SM)
            .py(tokens::SPACE_XS)
            .bg(palette::alpha(palette::bg_root(), 0xCC))
            .flex()
            .flex_col()
            .when(!album.is_empty(), |d| {
                d.child(title_with_source(
                    div()
                        .truncate()
                        .text_color(palette::text_bright())
                        .child(panel::named(&album, &album_reading, readings)),
                    self.source_mark(ix),
                ))
            })
            .when(!artist.is_empty(), |d| {
                d.child(
                    div()
                        .truncate()
                        .text_xs()
                        .text_color(palette::text_secondary())
                        .child(panel::named(&artist, &artist_reading, readings)),
                )
            })
    }

    fn caption(&self, ix: usize, side: Pixels, cx: &App) -> Div {
        let TileLabels {
            album,
            album_reading,
            artist,
            artist_reading,
            genre,
            year,
            added,
            modified,
            intake,
            last_played,
            duration_ms,
            tracks,
        } = self.cell_labels(ix, cx);
        let readings = crate::settings::show_readings();
        let mut base = div()
            .w(side)
            .h(px(self.caption_height()))
            .pt(tokens::SPACE_XS)
            .flex()
            .flex_col()
            .overflow_hidden();
        base = match self.config.label_align {
            TitleAlign::Left => base.text_left(),
            TitleAlign::Center => base.text_center(),
            TitleAlign::Right => base.text_right(),
        };
        let title = title_with_source(
            div()
                .truncate()
                .text_sm()
                .text_color(palette::text_bright())
                .child(panel::named(&album, &album_reading, readings)),
            self.source_mark(ix),
        );

        // A line of text is taller than its box, so the box cuts it and the icon centres on the
        // whole line.
        base = base.child(
            div()
                .h(palette::scaled_px(CAPTION_ALBUM_H))
                .overflow_hidden()
                .child(match self.config.label_align {
                    TitleAlign::Left => title,
                    TitleAlign::Center => title.justify_center(),
                    TitleAlign::Right => title.justify_end(),
                }),
        );
        if self.config.label_artist {
            base = base.child(
                div()
                    .h(palette::scaled_px(CAPTION_ROW_H))
                    .truncate()
                    .text_xs()
                    .text_color(palette::text_secondary())
                    .when(!artist.is_empty(), |d| {
                        d.child(panel::named(&artist, &artist_reading, readings))
                    }),
            );
        }
        if self.config.label_genre {
            base = base.child(caption_row(genre));
        }
        if self.config.label_year {
            base = base.child(caption_row(if year > 0 {
                year.to_string()
            } else {
                String::new()
            }));
        }
        if self.config.label_added {
            base = base.child(caption_row(rox_core::fmt::fmt_datetime(added)));
        }
        if self.config.label_modified {
            base = base.child(caption_row(rox_core::fmt::fmt_datetime(modified)));
        }
        if self.config.label_intake {
            base = base.child(caption_row(rox_core::fmt::fmt_datetime(intake)));
        }
        if self.config.label_last_played {
            base = base.child(caption_row(
                last_played
                    .map(rox_core::fmt::fmt_datetime)
                    .unwrap_or_default(),
            ));
        }
        if self.config.label_duration {
            base = base.child(caption_row(if duration_ms > 0 {
                rox_core::fmt::fmt_total(duration_ms)
            } else {
                String::new()
            }));
        }
        if self.config.label_tracks {
            base = base.child(caption_row(
                rox_i18n::t!("status-count-tracks", count = tracks as u64).to_string(),
            ));
        }
        base
    }

    fn list(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let axis = self.axis();
        let side = self.tile_side();
        let line_count = self.cells.len().div_ceil(self.lanes());
        let line_extent = match axis {
            Axis::Vertical => side + px(self.label_height()),
            Axis::Horizontal => side,
        };
        let item_sizes: Rc<Vec<Size<Pixels>>> = Rc::new(vec![size(side, line_extent); line_count]);
        let entity = cx.entity();

        match axis {
            Axis::Vertical => {
                v_virtual_list(entity, "album-grid", item_sizes, |this, range, _, cx| {
                    this.lines(range, cx)
                })
            }
            Axis::Horizontal => {
                h_virtual_list(entity, "album-grid", item_sizes, |this, range, _, cx| {
                    this.lines(range, cx)
                })
            }
        }
        .track_scroll(&self.core.scroll)
        .gap(px(self.config.gap))
        .size_full()
    }

    fn lines(&mut self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<Div> {
        let axis = self.axis();
        // The list spaced its lines by the last cross, so the tiles keep it until the redraw
        // the new one asks for, or they overlap for a frame.
        let lanes = self.lanes();
        let side = self.tile_side();

        let measured = self
            .core
            .scroll
            .base_handle()
            .bounds()
            .size
            .along(axis.invert());
        if measured > px(0.) && measured != self.core.cross {
            self.core.cross = measured;
            // Past this draw: a notify made during one redraws nothing and reaches no observer.
            let grid = cx.entity_id();
            cx.defer(move |cx| cx.notify(grid));
        }
        let gap = px(self.config.gap);
        let vertical = self.config.vertical;
        let lines = range
            .clone()
            .map(|line| {
                let mut lane = if vertical {
                    div().flex().flex_row().gap(gap)
                } else {
                    div().flex().flex_col().gap(gap)
                };
                for ix in (line * lanes)..((line + 1) * lanes).min(self.cells.len()) {
                    lane = lane.child(self.tile(ix, side, cx));
                }
                lane
            })
            .collect();

        let above =
            (range.start * lanes).saturating_sub(PREFETCH_ROWS * lanes)..range.start * lanes;
        let below = range.end * lanes..((range.end + PREFETCH_ROWS) * lanes).min(self.cells.len());
        for ix in above.chain(below) {
            if let Some(path) = self.art_path(ix, cx) {
                self.state.thumbs.update(cx, |thumbs, cx| {
                    thumbs.get(&path, cx);
                });
            }
        }
        lines
    }
}

impl EventEmitter<PanelEvent> for GridPanel {}

impl Focusable for GridPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Ordered for GridPanel {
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
        self.core.glide_to = None;
        self.core.restore = None;
        self.rebuild(cx);
        panel::refresh_tab_panel(&self.core.tab_panel, cx);
    }

    fn order_shown(&self) -> bool {
        self.config.sort_button
    }

    fn show_order(&mut self, on: bool, cx: &mut Context<Self>) {
        self.config.sort_button = on;
        self.core.refresh_title_bar(cx);
        cx.notify();
    }
}

impl QueryFilter for GridPanel {
    fn query_fields(&self) -> QueryFields<'_> {
        QueryFields {
            shared: &self.state.query,
            selection: &self.state.selection,
            query_box: &self.search,
            source: self.config.query_source,
            query: &self.config.query,
            box_shown: self.config.search,
            selection_ids: &self.core.selection_ids,
        }
    }

    fn query_fields_mut(&mut self) -> QueryFieldsMut<'_> {
        QueryFieldsMut {
            source: &mut self.config.query_source,
            query: &mut self.config.query,
            box_shown: &mut self.config.search,
            resync: &mut self.core.resync_box,
            selection_ids: &mut self.core.selection_ids,
        }
    }

    fn rebuild_query_view(&mut self, cx: &mut Context<Self>) {
        self.rebuild(cx);
    }

    fn after_query_change(&mut self, cx: &mut Context<Self>) {
        self.core.refresh_title_bar(cx);
    }
}

impl Panel for GridPanel {
    fn panel_name(&self) -> &'static str {
        "album grid"
    }

    rox_panel_api::opens_settings!();

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        panel::title_text(
            self.config.chrome.title.as_deref(),
            rox_i18n::t!("panel-title-album-grid"),
        )
    }

    rox_panel_api::chrome_panel!(own dump);

    fn title_suffix(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        let order = self.order_button(window, cx);
        grid_core::header_suffix(self.config.search, &self.search, order, cx)
    }

    fn inner_padding(&self, _cx: &App) -> bool {
        false
    }

    fn min_size(&self, _cx: &App) -> gpui::Size<Pixels> {
        crate::panel::chrome_min_size(
            &self.config.chrome,
            gpui::size(
                rox_dock::resizable::PANEL_MIN_SIZE,
                rox_dock::resizable::PANEL_MIN_SIZE,
            ),
        )
    }

    fn dump(&self, _cx: &App) -> rox_dock::PanelState {
        let mut state = rox_dock::PanelState::new(self);
        let mut config = self.config.clone();
        config.scroll = self.first_cell();
        state.info = rox_dock::PanelInfo::panel(
            serde_json::to_value(config).unwrap_or(serde_json::Value::Null),
        );
        state
    }

    fn on_added_to(
        &mut self,
        tab_panel: WeakEntity<TabPanel>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.core.tab_panel = Some(tab_panel.clone());
        self.state
            .tab_hosts
            .update(cx, |hosts, _| hosts.report(tab_panel));
    }

    fn on_removed(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        self.core.tab_panel = None;
    }

    fn toolbar_buttons(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Vec<Button>> {
        Some(vec![panel::jump_button(
            rox_i18n::t!("grid-jump-to-playing"),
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
        let follow = self.config.follow_playing;
        let select = self.config.select_playing;

        let menu = menu
            .check_side(Side::Right)
            .item(
                PopupMenuItem::new(rox_i18n::t!("grid-jump-to-playing"))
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

        let menu = menu.separator().label(rox_i18n::t!("library-menu-display"));
        let panel = cx.entity();
        let submenu = PopupMenu::build(window, cx, move |mut submenu, _, cx| {
            panel::follow_panel(&panel, cx);
            submenu = submenu.check_side(Side::Right);
            for (name, icon, is_vertical) in [
                (
                    rox_i18n::t!("grid-vertical-scroll"),
                    icons::MOVE_VERTICAL,
                    true,
                ),
                (
                    rox_i18n::t!("grid-horizontal-scroll"),
                    icons::MOVE_HORIZONTAL,
                    false,
                ),
            ] {
                submenu = submenu.item(panel::check_row(
                    name,
                    Some(icon),
                    move |this: &Self| this.config.vertical == is_vertical,
                    move |this, cx| this.set_orientation(is_vertical, cx),
                    &panel,
                ));
            }
            submenu
        });
        let menu = menu.item(PopupMenuItem::submenu(
            rox_i18n::t!("grid-menu-scroll"),
            submenu,
        ));
        let menu = menu.item(panel::check_row(
            rox_i18n::t!("grid-letter-rail"),
            Some(icons::PANEL_RIGHT),
            |this: &Self| this.config.letters,
            |this, cx| {
                this.config.letters = !this.config.letters;
                cx.notify();
            },
            &cx.entity(),
        ));
        let menu = menu.item(panel::check_row(
            rox_i18n::t!("grid-show-titles"),
            Some(icons::ALIGN_LEFT),
            |this: &Self| this.config.labels,
            |this, cx| {
                this.config.labels = !this.config.labels;
                cx.notify();
            },
            &cx.entity(),
        ));
        let menu = if self.config.labels {
            let panel = cx.entity();
            let meta_submenu = PopupMenu::build(window, cx, move |mut submenu, _, cx| {
                panel::follow_panel(&panel, cx);
                submenu = submenu.check_side(Side::Right);
                for field in METADATA_FIELDS {
                    let field = *field;
                    submenu = submenu.item(panel::check_row(
                        rox_i18n::t!(field.key),
                        None,
                        move |this: &Self| (field.get)(&this.config),
                        move |this, cx| {
                            let new_val = !(field.get)(&this.config);
                            (field.set)(&mut this.config, new_val);
                            cx.notify();
                        },
                        &panel,
                    ));
                }
                submenu
            });
            menu.item(
                PopupMenuItem::submenu(rox_i18n::t!("panel-catalog-metadata"), meta_submenu)
                    .icon(Icon::default().path(icons::TAG)),
            )
        } else {
            menu
        };
        let menu = crate::query::shared_query::search_flyout(
            menu,
            |this: &Self| this.config.query_source,
            |this: &Self| this.config.search,
            &cx.entity(),
            |this, source, cx| this.pick_query_source(source, cx),
            |this, on, cx| {
                this.config.search = on;
                this.rebuild(cx);
                this.core.refresh_title_bar(cx);
            },
            window,
            cx,
        );
        let menu = rox_panel_api::order::shown_item(menu, &cx.entity());
        let menu = panel_settings::rename_item(
            menu,
            &cx.entity(),
            self,
            self.core.tab_panel.clone(),
            window,
            cx,
        );
        let menu = panel_settings::settings_item(menu, &cx.entity(), cx);
        let menu = panel::duplicate_item(
            menu,
            &cx.entity(),
            self.core.tab_panel.clone(),
            |this, window, cx| {
                let (state, config) = {
                    let panel = this.read(cx);
                    (panel.state.clone(), panel.config.clone())
                };
                GridPanel::new(state, config, window, cx)
            },
        );
        panel::popout_item(
            menu,
            &cx.entity(),
            self.core.tab_panel.clone(),
            self.state.clone(),
            window,
        )
    }
}

impl Render for GridPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = self.config.chrome.clone();
        panel::themed(&chrome, || self.body(window, cx))
    }
}

impl GridPanel {
    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.core.resync_box {
            self.core.resync_box = false;
            self.sync_query_box(window, cx);
        }

        if self.core.select_due {
            cx.defer_in(window, |this, _, cx| {
                this.select_playing(cx);
            });
        }

        self.aim(cx);

        self.core.caption_scale = palette::row_scale();
        let axis = self.axis();
        let lanes = self.lanes();
        let line_count = self.cells.len().div_ceil(lanes);
        self.core.settle_follow(lanes);

        let dt = self.core.last_tick.elapsed().as_secs_f32().min(0.05);
        self.core.last_tick = Instant::now();
        let still = rox_core::settings::reduce_motion();
        if let Some(d) = self.core.flick.coast(dt, still) {
            let base = self.core.scroll.base_handle().clone();
            let offset = base.offset().apply_along(axis, |v| v + px(d));
            base.set_offset(offset);
            window.request_animation_frame();
        }
        if let Some(line) = self.core.glide_to {
            let handle = self.core.scroll.base_handle().clone();
            let arrived = match panel::glide_target_axis(&handle, axis, line, line_count) {
                Some(target) if self.config.smooth_follow && !still => {
                    !panel::glide_step_axis(&handle, axis, target, dt)
                }
                Some(target) => panel::glide_snap_axis(&handle, axis, target),
                None => false,
            };
            if arrived {
                self.core.glide_to = None;
            } else {
                window.request_animation_frame();
            }
        }

        if let Some(cell) = self.core.restore
            && self.core.glide_to.is_none()
            && !self.cells.is_empty()
            && self.core.cross > px(0.)
        {
            let line = (cell / lanes).min(line_count.saturating_sub(1));
            self.core.scroll.scroll_to_item(line, ScrollStrategy::Top);
            self.core.restore = None;
        }

        if self.core.dim_fading {
            let step = if still {
                1.0
            } else {
                1.0 - (0.08_f32).powf(dt * 10.0)
            };
            let mut fading = false;
            for ix in 0..self.cells.len() {
                let Some(current) = self.cells[ix].dim else {
                    continue;
                };
                let target = self.dim_target(ix);
                let diff = target - current;
                self.cells[ix].dim = Some(if diff.abs() < 0.005 {
                    target
                } else {
                    fading = true;
                    current + diff * step
                });
            }
            self.core.dim_fading = fading;
            // A frame of the clip can take the last step, and the wall doesn't draw for one.
            if fading || self.aimed.is_some() {
                window.request_animation_frame();
            }
        }

        let own_header = panel::draws_own_header(&self.core.tab_panel, cx.entity_id(), cx);
        let order = own_header.then(|| self.order_button(window, cx)).flatten();
        let order_anchor = self.order_anchor(window, cx);

        let root = div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(palette::bg_root())
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &FocusSearch, window, cx| {
                crate::query::search::focus_own(this.config.search, &this.search, window, cx)
            }))
            .key_context(panel::panel_nav_context(
                &self.core.type_ahead,
                self.core.type_ahead_at,
            ))
            .capture_any_mouse_down(cx.listener(|this, _, _, cx| {
                this.core.clear_type_ahead(cx);
            }))
            .on_action(cx.listener(|this, _: &TypeAheadNext, _, cx| this.type_step(false, cx)))
            .on_action(cx.listener(|this, _: &TypeAheadPrev, _, cx| this.type_step(true, cx)))
            .on_action(cx.listener(|this, _: &JumpToPlaying, _, cx| this.jump_to_playing(cx)))
            .on_action(cx.listener(|this, _: &PickOrder, window, cx| {
                this.pick_order(window, cx);
                panel::refresh_tab_panel(&this.core.tab_panel, cx);
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.focus.is_focused(window) {
                    this.on_panel_key(event, cx);
                }
            }))
            .children(grid_core::header_row(
                self.config.search,
                &self.core.tab_panel,
                cx.entity_id(),
                &self.search,
                order,
                cx,
            ))
            .children(order_anchor);

        let phase = self.state.library.read(cx).phase();
        let searching =
            !self.effective_query(cx).is_empty() || !self.effective_filter(cx).is_empty();
        let face = library_wait::face(phase, !self.cells.is_empty(), searching);
        let content: AnyElement = if face == Face::Wait {
            library_wait::shared_wait(&self.wait).into_any_element()
        } else if let Face::Prompt { folders } = face {
            library_wait::prompt(folders, &self.state.library).into_any_element()
        } else if face == Face::Unopened {
            library_wait::unopened(&self.state.library, cx).into_any_element()
        } else if face != Face::Rows {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .p(tokens::SPACE_MD)
                .text_center()
                .text_color(palette::text_muted())
                .child(if face == Face::Bare {
                    rox_i18n::t!("grid-library-empty")
                } else {
                    rox_i18n::t!("picker-no-matches")
                })
                .into_any_element()
        } else {
            let scrollbar = match axis {
                Axis::Vertical => Scrollbar::vertical(&self.core.scroll),
                Axis::Horizontal => Scrollbar::horizontal(&self.core.scroll),
            };
            div()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .relative()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        window.focus(&this.focus);
                        this.core.glide_to = None;
                        this.core.restore = None;
                        this.core.letter_hold = None;
                        this.core.flick.begin(event.position.along(axis));
                        this.touch_resume(cx);
                        cx.notify();
                    }),
                )
                .on_scroll_wheel(cx.listener(|this, _: &ScrollWheelEvent, _, cx| {
                    this.core.letter_hold = None;
                    this.touch_resume(cx);
                }))
                // gpui never cross-maps a plain wheel's y onto x while both overflow axes are Scroll.
                // A trackpad's real x deltas stay with the list's own handler.
                .when(axis == Axis::Horizontal, |d| {
                    d.on_scroll_wheel(cx.listener(|this, event: &ScrollWheelEvent, window, cx| {
                        let delta = event.delta.pixel_delta(window.line_height());
                        if delta.x != px(0.) || delta.y == px(0.) {
                            return;
                        }
                        this.core.glide_to = None;
                        this.core.restore = None;
                        this.core.letter_hold = None;
                        let base = this.core.scroll.base_handle().clone();
                        let offset = base.offset().apply_along(Axis::Horizontal, |x| x + delta.y);
                        base.set_offset(offset);
                        cx.notify();
                    }))
                })
                .child(
                    AnyView::from(self.wall.clone()).cached(StyleRefinement::default().size_full()),
                )
                .child(panel::scroll_fades(self.core.scroll.base_handle(), axis))
                .when(self.aimed.is_some(), |d| {
                    d.child(
                        div()
                            .absolute()
                            .inset_0()
                            .overflow_hidden()
                            .child(self.stage.clone()),
                    )
                })
                // The drag-scroll's window handlers arm in a paint pass. The lines closure can't arm
                // them, since it also runs during layout.
                .child(
                    canvas(|_, _, _| (), {
                        let flick = self.core.flick.clone();
                        let scroll = self.core.scroll.clone();
                        let weak = cx.entity().downgrade();
                        move |_, _, window, _| {
                            let scroll = scroll.clone();
                            preview::watch_pointer(
                                weak.clone(),
                                window,
                                |this: &mut Self, here, cx| {
                                    if this.pointer_away == here {
                                        this.pointer_away = !here;
                                        cx.notify();
                                    }
                                },
                            );

                            let weak = weak.clone();
                            panel::flick_on_paint_axis(&flick, axis, window, move |d, cx| {
                                let base = scroll.base_handle().clone();
                                let offset = base.offset().apply_along(axis, |v| v + px(d));
                                base.set_offset(offset);
                                if let Some(this) = weak.upgrade() {
                                    this.update(cx, |_, cx| cx.notify());
                                }
                            });
                        }
                    })
                    .absolute()
                    .size_full(),
                )
                .child(div().absolute().inset_0().child(scrollbar))
                .children(panel::type_ahead_overlay(
                    &self.core.type_ahead,
                    self.core.type_ahead_at,
                ))
                .context_menu({
                    let weak = cx.entity().downgrade();
                    move |menu, window, cx| {
                        let Some(this) = weak.upgrade() else {
                            return menu;
                        };
                        let Some(ix) = this.read(cx).core.hovered else {
                            return this
                                .update(cx, |this, cx| this.dropdown_menu(menu, window, cx));
                        };
                        let ixs = this.update(cx, |this, cx| {
                            if !this.core.selected.contains(&ix) {
                                this.core.selected = HashSet::from([ix]);
                                this.core.anchor = Some(ix);
                                this.publish_selection(cx);
                                cx.notify();
                            }
                            this.core.sorted_selection()
                        });
                        let single_tile = ixs.len() == 1;
                        let label = if ixs.len() > 1 {
                            rox_i18n::t!("grid-play-albums", count = ixs.len() as u64).to_string()
                        } else {
                            rox_i18n::t!("library-play").to_string()
                        };
                        let ids: Vec<i64> = this.update(cx, |this, cx| {
                            ixs.iter().flat_map(|&ix| this.ids_for(ix, cx)).collect()
                        });
                        let panel = weak.clone();
                        let state = this.read(cx).state.clone();
                        let menu = panel::track_actions(
                            menu,
                            state,
                            ids,
                            label,
                            window,
                            cx,
                            move |_, cx| {
                                if let Some(this) = panel.upgrade() {
                                    this.update(cx, |this, cx| this.play_many(ixs.clone(), cx));
                                }
                            },
                        );

                        let menu = match this
                            .read(cx)
                            .cell_artist(ix, cx)
                            .filter(|_| single_tile)
                            .filter(|artist| !artist.is_empty())
                        {
                            Some(artist) => {
                                let artist_panel = weak.clone();
                                panel::names_item(
                                    menu.separator(),
                                    rox_i18n::t!("library-filter-by-artist"),
                                    icons::MIC,
                                    names_of(&artist).into_iter().map(str::to_string).collect(),
                                    move |artist, _, cx| {
                                        let Some(this) = artist_panel.upgrade() else {
                                            return;
                                        };
                                        this.update(cx, |this, cx| {
                                            this.jump_to_query("artist", artist, cx)
                                        });
                                    },
                                    window,
                                    cx,
                                )
                            }
                            None => menu,
                        };
                        let album = this
                            .read(cx)
                            .cell_album(ix, cx)
                            .filter(|_| single_tile)
                            .filter(|(_, title)| !title.is_empty());
                        let menu = match album {
                            Some((artist, title)) => rox_panel_api::openers::pin_item(
                                menu.separator(),
                                Pin::Album { artist, title },
                                window,
                                cx,
                            ),
                            None => menu,
                        };
                        this.update(cx, |this, cx| {
                            this.dropdown_menu(menu.separator(), window, cx)
                        })
                    }
                })
                .into_any_element()
        };
        let content = match self.letter_rail(cx) {
            Some(gutter) => {
                let row = self.axis() == Axis::Vertical;
                let start = self.config.letters_side == LetterSide::Start;
                let base = div()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .flex()
                    .map(|d| if row { d.flex_row() } else { d.flex_col() });
                let wall = div().flex_1().min_w_0().min_h_0().flex().child(content);
                if start {
                    base.child(gutter).child(wall)
                } else {
                    base.child(wall).child(gutter)
                }
                .into_any_element()
            }
            None => content,
        };
        root.child(content)
            .when_some(self.core.error.clone(), |d, error| {
                d.child(
                    div()
                        .px(tokens::SPACE_SM)
                        .py(tokens::SPACE_XS)
                        .border_t_1()
                        .border_color(palette::border())
                        .text_color(palette::text_muted())
                        .child(error),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(start: usize, len: u32) -> Cell {
        Cell {
            unit: 0,
            start,
            len,
            art: None,
            source: None,
            dim: None,
        }
    }

    #[test]
    fn cell_at_finds_the_run_in_view_order() {
        let cells = [run(0, 3), run(3, 2), run(5, 4)];
        assert_eq!(cell_at(&cells, 0), Some(0));
        assert_eq!(cell_at(&cells, 4), Some(1));
        assert_eq!(cell_at(&cells, 8), Some(2));
        assert_eq!(cell_at(&cells, 9), None);
    }

    #[test]
    fn cell_at_finds_the_run_after_a_resort() {
        let cells = [run(5, 4), run(0, 3), run(3, 2)];
        assert_eq!(cell_at(&cells, 6), Some(0));
        assert_eq!(cell_at(&cells, 1), Some(1));
        assert_eq!(cell_at(&cells, 3), Some(2));
    }

    #[test]
    fn a_saved_grid_shows_no_source_icon_and_says_nothing_of_it() {
        let old: GridConfig =
            serde_json::from_value(serde_json::json!({ "labels": true })).unwrap();
        assert!(!old.source_icon);

        let saved = serde_json::to_value(&old).unwrap();
        assert!(saved.get("source_icon").is_none());

        let shown = GridConfig {
            source_icon: true,
            ..old
        };
        let back: GridConfig =
            serde_json::from_value(serde_json::to_value(&shown).unwrap()).unwrap();
        assert!(back.source_icon);
    }

    #[test]
    fn caption_header_fits_album_line_and_padding() {
        assert!(
            f32::from(tokens::SPACE_XS) + CAPTION_ALBUM_H <= CAPTION_HEADER_H,
            "album line plus top padding must fit within CAPTION_HEADER_H"
        );
    }

    #[test]
    fn caption_height_disabled_when_labels_off() {
        let config = GridConfig {
            labels: false,
            label_artist: true,
            label_genre: true,
            ..Default::default()
        };
        assert_eq!(config.caption_height(), 0.);
    }

    #[test]
    fn caption_height_default_matches_legacy_tile_label_h() {
        let config = GridConfig {
            labels: true,
            ..Default::default()
        };

        assert_eq!(config.caption_height(), 40.);
        assert_eq!(config.caption_height(), rox_panel_kit::wall::TILE_LABEL_H);
    }

    #[test]
    fn caption_height_scales_with_active_fields() {
        let mut config = GridConfig {
            labels: true,
            label_artist: false,
            ..Default::default()
        };
        assert_eq!(config.caption_height(), CAPTION_HEADER_H);

        for (i, field) in METADATA_FIELDS.iter().enumerate() {
            (field.set)(&mut config, true);
            let expected = CAPTION_HEADER_H + ((i + 1) as f32 * CAPTION_ROW_H);
            assert_eq!(config.caption_height(), expected);
        }

        assert_eq!(config.caption_height(), 168.);
    }

    #[test]
    fn a_named_sort_reads_as_the_order_it_gave() {
        let order = |config: &str| serde_json::from_str::<GridConfig>(config).unwrap().order;

        assert_eq!(order(r#"{"sort": "artist"}"#), Order::default());
        assert_eq!(
            order(r#"{"sort": "album"}"#),
            Order::by(SortKey::Album, false)
        );
        assert_eq!(
            order(r#"{"sort": "year"}"#),
            Order::by(SortKey::Year, false)
        );
        assert_eq!(
            order(r#"{"sort": "added"}"#),
            Order::by(SortKey::Added, true)
        );
        assert_eq!(
            order(r#"{"sort": "plays"}"#),
            Order::by(SortKey::Plays, true)
        );
        assert_eq!(order("{}"), Order::default());
        assert_eq!(order(r#"{"sort": "mood"}"#), Order::default());
    }

    #[test]
    fn a_written_order_reads_back_and_base_order_writes_nothing() {
        let by_release = Order::of(&rox_library::order::choices(Kind::Album)[1]);
        let config = GridConfig {
            order: by_release.flipped(Kind::Album),
            ..GridConfig::default()
        };

        let saved = serde_json::to_value(&config).unwrap();
        assert_eq!(
            saved["order"],
            serde_json::json!([
                {"key": "AlbumArtist", "descending": true},
                {"key": "Year"},
            ])
        );
        assert!(saved.get("sort").is_none());

        let back: GridConfig = panel::config_from_info(&rox_dock::PanelInfo::panel(saved));
        assert_eq!(back.order, config.order);

        let base = serde_json::to_value(GridConfig::default()).unwrap();
        assert!(base.get("order").is_none());
        assert!(base.get("sort").is_none());
    }

    #[test]
    fn select_playing_is_off_unless_a_layout_asks() {
        let older: GridConfig =
            panel::config_from_info(&rox_dock::PanelInfo::panel(serde_json::json!({})));
        assert!(!older.select_playing);

        let on: GridConfig = panel::config_from_info(&rox_dock::PanelInfo::panel(
            serde_json::json!({ "select_playing": true }),
        ));
        assert!(on.select_playing);
        let saved = serde_json::to_value(&on).unwrap();
        assert_eq!(saved["select_playing"], serde_json::json!(true));
    }

    #[test]
    fn a_grid_saved_without_the_animated_setting_has_it_on() {
        let load = |value: serde_json::Value| -> GridConfig {
            panel::config_from_info(&rox_dock::PanelInfo::panel(value))
        };
        assert!(load(serde_json::json!({ "tile": 128.0 })).animated);

        let saved = serde_json::to_value(GridConfig::default()).unwrap();
        assert!(
            saved.get("animated").is_none(),
            "a saved grid reads as it was"
        );

        let off = GridConfig {
            animated: false,
            ..GridConfig::default()
        };
        assert!(!load(serde_json::to_value(&off).unwrap()).animated);
    }

    #[test]
    fn builtin_presets_round_trip_through_the_dump() {
        let presets = builtin_presets();
        let keys: HashSet<&str> = presets.iter().map(|(key, _)| *key).collect();
        assert_eq!(keys.len(), presets.len(), "preset keys must be unique");

        for (key, config) in presets {
            let info = rox_dock::PanelInfo::panel(serde_json::to_value(&config).unwrap());
            let back: GridConfig = panel::config_from_info(&info);

            assert_eq!(back.vertical, config.vertical, "{key}");
            assert_eq!(back.search, config.search, "{key}");
            assert_eq!(back.letters, config.letters, "{key}");
            assert_eq!(back.letters_compact, config.letters_compact, "{key}");
            assert_eq!(back.tile, config.tile, "{key}");
            assert_eq!(back.follow_playing, config.follow_playing, "{key}");
            assert_eq!(back.resume_playing, config.resume_playing, "{key}");
            assert_eq!(back.smooth_follow, config.smooth_follow, "{key}");
            assert_eq!(back.dim_playing, config.dim_playing, "{key}");
            assert_eq!(back.desaturate_playing, config.desaturate_playing, "{key}");
            assert_eq!(back.dim, config.dim, "{key}");
            assert_eq!(back.rounding, config.rounding, "{key}");
            assert_eq!(back.gap, config.gap, "{key}");
            assert_eq!(back.labels, config.labels, "{key}");
            assert_eq!(back.label_artist, config.label_artist, "{key}");
            assert_eq!(back.label_genre, config.label_genre, "{key}");
            assert_eq!(back.label_year, config.label_year, "{key}");
            assert_eq!(back.label_added, config.label_added, "{key}");
            assert_eq!(back.label_modified, config.label_modified, "{key}");
            assert_eq!(back.label_intake, config.label_intake, "{key}");
            assert_eq!(back.label_duration, config.label_duration, "{key}");
            assert_eq!(back.label_tracks, config.label_tracks, "{key}");
            assert_eq!(back.order, config.order, "{key}");
            assert_eq!(back.animated, config.animated, "{key}");
            assert!(back.label_align == config.label_align, "{key}");
            assert!(back.chrome.title.is_none(), "{key}");
        }
    }
}
