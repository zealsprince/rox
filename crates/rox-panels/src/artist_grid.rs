use std::collections::HashSet;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    Along, AnyElement, App, Axis, Context, Div, DragMoveEvent, Entity, EventEmitter, FocusHandle,
    Focusable, Image, KeyDownEvent, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent,
    ObjectFit, Pixels, ScrollStrategy, ScrollWheelEvent, SharedString, Size, Stateful,
    Subscription, WeakEntity, Window, canvas, div, img, prelude::*, px, size, svg,
};
use gpui_component::button::Button;
use gpui_component::menu::{ContextMenuExt, PopupMenu, PopupMenuItem};
use gpui_component::scroll::Scrollbar;
use gpui_component::{Icon, Side, h_virtual_list, v_virtual_list};
use rox_core::QUEUE_CAP;
use rox_core::settings::orders;
use rox_dock::{Panel, PanelEvent, TabPanel};
use rox_library::order::{Cut, Kind, Order};
use rox_library::projection::{FilterField, FilterSet, Projection, SymTable};
use rox_panel_api::actions::{FocusSearch, JumpToPlaying, PickOrder, TypeAheadNext, TypeAheadPrev};
use rox_panel_api::library_wait::{self, Face, LibraryWait};
use rox_panel_api::order::{OrderControl, Ordered, by_listens};
use rox_panel_api::pin::Pin;
use rox_panel_kit::EdgeScroll;
use rox_panel_kit::config::{default_true, is_true, is_zero};
use rox_panel_kit::wall::{TILE_DIM_MAX, TILE_LABEL_H, WallLayout, default_dim, default_gap};
use serde::{Deserialize, Serialize};

use crate::assets::icons;
use crate::catalog::LibraryEvent;
use crate::design::{palette, tokens};
use crate::grid::{LetterSide, TitleAlign};
use crate::grid_core::{self, GridCore};
use crate::panel::{self, AppState, PageBody, PanelChrome, PanelSettings, Query, Section, toggle};
use crate::panel_settings;
use crate::query::search::{SearchBox, SearchEvent};
use crate::query::shared_query::{
    QueryFields, QueryFieldsMut, QueryFilter, QuerySource, SharedQueryEvent,
};
use crate::selection::SelectionEvent;
use crate::settings::ui as settings_ui;
use crate::thumbs::Thumb;

mod settings_pages;

/// The top is the stored thumbnail's long side, so scrubbing never upscales.
const TILE_MIN: f32 = 96.;
const TILE_MAX: f32 = 256.;

const TILE_ROUNDING_MAX: f32 = 100.;

const TILE_GAP_MAX: f32 = 24.;

const FALLBACK_COLS: usize = 5;

const PREFETCH_ROWS: usize = 2;

fn default_tile() -> f32 {
    160.
}

fn default_rounding() -> f32 {
    100.
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtistGroup {
    #[default]
    AlbumArtist,
    Artist,
}

impl ArtistGroup {
    fn label(self) -> SharedString {
        match self {
            ArtistGroup::AlbumArtist => rox_i18n::t!("filter-field-album-artist"),
            ArtistGroup::Artist => rox_i18n::t!("artist-grid-track-artist"),
        }
    }

    fn field(self) -> FilterField {
        match self {
            ArtistGroup::AlbumArtist => FilterField::AlbumArtist,
            ArtistGroup::Artist => FilterField::Artist,
        }
    }

    fn names(self, projection: &Projection) -> &SymTable {
        match self {
            ArtistGroup::AlbumArtist => &projection.album_artists,
            ArtistGroup::Artist => &projection.artists,
        }
    }

    fn cut(self) -> Cut {
        match self {
            ArtistGroup::AlbumArtist => Cut::Artist,
            ArtistGroup::Artist => Cut::TrackArtist,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ArtistGridConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    #[serde(default)]
    pub query: String,

    #[serde(default)]
    pub search: bool,
    #[serde(default)]
    pub query_source: QuerySource,
    #[serde(default)]
    pub group: ArtistGroup,

    #[serde(default, skip_serializing_if = "Order::is_base")]
    pub order: Order,
    /// The saved order by hand the grid is on, by its name. The names it puts first are
    /// read from the saved orders, and `order` is base order beside it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by_hand: Option<String>,

    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub sort_button: bool,
    #[serde(default = "default_true")]
    pub vertical: bool,
    #[serde(default)]
    pub letters: bool,
    #[serde(default)]
    pub letters_compact: bool,
    #[serde(default)]
    pub letters_side: LetterSide,

    #[serde(default = "default_tile")]
    pub tile: f32,

    #[serde(default = "default_true")]
    pub pick_filters: bool,
    /// Off by default, so a big wall doesn't reach for the network unasked.
    #[serde(default)]
    pub portraits: bool,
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

    #[serde(default = "default_rounding")]
    pub rounding: f32,
    #[serde(default = "default_gap")]
    pub gap: f32,
    #[serde(default = "default_true")]
    pub labels: bool,
    #[serde(default)]
    pub label_align: TitleAlign,
    #[serde(default = "default_true")]
    pub counts: bool,

    #[serde(default, skip_serializing_if = "is_zero")]
    pub scroll: usize,
}

impl Default for ArtistGridConfig {
    fn default() -> Self {
        ArtistGridConfig {
            chrome: PanelChrome::default(),
            query: String::new(),
            search: false,
            query_source: QuerySource::default(),
            group: ArtistGroup::default(),
            order: Order::default(),
            by_hand: None,
            sort_button: true,
            vertical: true,
            letters: false,
            letters_compact: false,
            letters_side: LetterSide::default(),
            tile: default_tile(),
            pick_filters: true,
            portraits: false,
            follow_playing: false,
            select_playing: false,
            resume_playing: false,
            smooth_follow: false,
            dim_playing: false,
            desaturate_playing: false,
            dim_always: false,
            dim: default_dim(),
            rounding: default_rounding(),
            gap: default_gap(),
            labels: true,
            label_align: TitleAlign::default(),
            counts: true,
            scroll: 0,
        }
    }
}

pub fn builtin_presets() -> Vec<(&'static str, ArtistGridConfig)> {
    vec![
        (
            "artist-grid-preset-spotlight",
            ArtistGridConfig {
                tile: TILE_MAX,
                gap: 0.,
                rounding: 0.,
                labels: false,
                counts: false,
                follow_playing: true,
                resume_playing: true,
                smooth_follow: true,
                dim_playing: true,
                desaturate_playing: true,
                dim: 75.,
                ..ArtistGridConfig::default()
            },
        ),
        (
            "artist-grid-preset-compact",
            ArtistGridConfig {
                tile: TILE_MIN,
                gap: 2.,
                labels: false,
                counts: false,
                letters: true,
                letters_compact: true,
                ..ArtistGridConfig::default()
            },
        ),
        (
            "artist-grid-preset-browse",
            ArtistGridConfig {
                search: true,
                letters: true,
                tile: 128.,
                gap: 12.,
                labels: true,
                counts: true,
                label_align: TitleAlign::Center,
                ..ArtistGridConfig::default()
            },
        ),
        (
            "artist-grid-preset-shelf",
            ArtistGridConfig {
                vertical: false,
                tile: 128.,
                labels: true,
                counts: false,
                label_align: TitleAlign::Center,
                ..ArtistGridConfig::default()
            },
        ),
        (
            "artist-grid-preset-portraits",
            ArtistGridConfig {
                portraits: true,
                tile: 192.,
                gap: 16.,
                labels: true,
                counts: false,
                label_align: TitleAlign::Center,
                ..ArtistGridConfig::default()
            },
        ),
    ]
}

/// An artist's tile on its way to another place in an order by hand.
#[derive(Clone)]
struct ArtistDrag {
    name: SharedString,
}

struct ArtistDragPreview {
    name: SharedString,
}

impl Render for ArtistDragPreview {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(tokens::SPACE_SM)
            .py(tokens::SPACE_XS)
            .rounded(tokens::RADIUS)
            .bg(palette::bg_control())
            .text_color(palette::text())
            .child(self.name.clone())
    }
}

struct Cell {
    unit: u32,
    sym: u32,
    start: usize,
    len: u32,
    albums: u32,
    art: Option<Option<PathBuf>>,
    dim: Option<f32>,
    face: Option<f32>,
    faced: bool,
}

pub struct ArtistGridPanel {
    state: AppState,
    config: ArtistGridConfig,
    core: GridCore,
    view: Arc<Vec<u32>>,
    cells: Vec<Cell>,
    /// How many of the first cells the order by hand places. The rest follow in base order.
    placed: usize,
    /// Whether the press being handled landed on a tile that can be dragged to a place.
    tile_pressed: bool,
    /// Scrolls the grid under a tile held near the edge.
    edge_scroll: EdgeScroll,
    /// The artist a drop placed, kept until the grid has the new order and can bring the
    /// tile into view.
    dropped: Option<String>,
    search: Entity<SearchBox>,
    order_control: Entity<OrderControl>,
    face_fading: bool,
    focus: FocusHandle,
    wait: Entity<LibraryWait>,
    _library_changed: Subscription,
    _orders_changed: Subscription,
    _thumbs_changed: Subscription,
    _portraits_changed: Subscription,
    _search_events: Subscription,
    _query_changed: Subscription,
    _selection_changed: Subscription,
    _jumps: Subscription,
    _player_changed: Subscription,
    _type_ahead_blur: Subscription,
}

impl ArtistGridPanel {
    pub fn new(
        state: AppState,
        config: ArtistGridConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let wait = cx.new(|_| LibraryWait::new(state.library.clone()));
        let _library_changed = cx.subscribe(
            &state.library,
            |this: &mut Self, _, event: &LibraryEvent, cx| {
                let reordered =
                    matches!(event, LibraryEvent::PlaysReloaded) && by_listens(&this.config.order);
                if !matches!(event, LibraryEvent::Updated) && !reordered {
                    return;
                }
                let was = this.core.playing_ix;
                this.rebuild(cx);

                if this.config.follow_playing && this.core.playing_ix != was {
                    this.follow_playing(cx);
                }
            },
        );
        let _orders_changed = cx.observe_global::<orders::SavedChanged>(|this: &mut Self, cx| {
            if this.config.by_hand.is_some() {
                this.rebuild(cx);
                this.show_dropped(cx);
                this.core.refresh_title_bar(cx);
            }
        });
        let _thumbs_changed = cx.observe(&state.thumbs, |_, _, cx| cx.notify());
        let _portraits_changed = cx.observe(&state.portraits, |_, _, cx| cx.notify());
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
                .update(cx, |this: &mut ArtistGridPanel, cx| {
                    this.core.clear_type_ahead(cx);
                })
                .ok();
        });
        let order_control = cx.new(|cx| {
            let cut = config.group.cut();
            OrderControl::new(Kind::Artist, Some(cut), state.library.clone(), cx).offering_by_hand()
        });
        rox_panel_api::order::enlist(cx);

        let mut this = ArtistGridPanel {
            state,
            config,
            core: GridCore::new(cx.entity_id(), restore, selection_ids),
            view: Arc::new(Vec::new()),
            cells: Vec::new(),
            placed: 0,
            tile_pressed: false,
            edge_scroll: EdgeScroll::default(),
            dropped: None,
            search,
            order_control,
            face_fading: false,
            focus,
            wait,
            _library_changed,
            _orders_changed,
            _thumbs_changed,
            _portraits_changed,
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
        grid_core::cell_holding(&self.cells, view_ix, |cell| (cell.start, cell.len))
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
        self.publish(cx);
        self.follow_playing(cx);
    }

    fn open_on_playing(&mut self, cx: &mut Context<Self>) {
        self.jump_to_playing(cx);
        self.core.open_on_playing();
    }

    /// Picks the playing artist when Select Playing has one due. Runs from a render, so a grid
    /// that isn't showing catches up when it's shown. It leaves the shared query alone, as a
    /// pin does, so a track change never refilters the views beside it.
    fn select_playing(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.core.pick_playing() {
            return false;
        }

        self.publish_selection(cx);
        cx.notify();
        true
    }

    /// Hands the grid's pick to the shared selection again, picking the playing artist first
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

    /// Leaves out the wall's own field, or a pick would collapse the wall to that one tile.
    fn browse_filter(&self, cx: &App) -> FilterSet {
        let mut filter = self.effective_filter(cx);
        filter.clear(self.config.group.field());
        filter
    }

    fn set_group(&mut self, group: ArtistGroup, cx: &mut Context<Self>) {
        if self.config.group == group {
            return;
        }
        self.drop_artist_filter(cx);
        self.config.group = group;

        let order = self.config.order.clone();
        self.order_control.update(cx, |control, cx| {
            control.relist(Kind::Artist, Some(group.cut()), &order, cx)
        });
        self.rebuild(cx);
    }

    /// The names the saved order by hand the grid is on puts first. With no order by hand
    /// saved under that name the grid is taken off it.
    fn hand_names(&mut self) -> Option<Vec<String>> {
        let names = orders::by_hand(Kind::Artist, self.config.by_hand.as_deref()?);
        if names.is_none() {
            self.config.by_hand = None;
        }

        names
    }

    fn rebuild(&mut self, cx: &mut Context<Self>) {
        self.cells.clear();
        self.placed = 0;
        self.core.selected.clear();
        self.core.letters.clear();
        self.view = Arc::new(Vec::new());

        let by_hand = self.hand_names();

        let query = self.effective_query(cx);
        let filter = self.browse_filter(cx);
        let library = self.state.library.read(cx);
        let cut = self.config.group.cut();

        if let (Some(projection), Some(artists)) = (library.projection(), library.units(cut)) {
            let hit = grid_core::hits(projection, &query, &filter);
            let (view, runs) = artists.cut_rows(hit.as_deref());

            self.cells = runs
                .into_iter()
                .map(|run| {
                    let shown = &view[run.start..run.start + run.len as usize];

                    Cell {
                        unit: run.unit,
                        sym: artists.key(run.unit) as u32,
                        start: run.start,
                        len: run.len,
                        albums: grid_core::albums_among(projection, shown),
                        art: None,
                        dim: None,
                        face: None,
                        faced: false,
                    }
                })
                .collect();
            self.view = view;

            match &by_hand {
                Some(names) => {
                    self.placed =
                        artists.sort_by_hand(projection, names, &mut self.cells, |cell| cell.unit);
                }

                None => artists.sort_by(projection, &self.config.order, &mut self.cells, |cell| {
                    cell.unit
                }),
            }

            // An order by hand has no scale for a rail to mark.
            if by_hand.is_none() {
                self.core.letters = grid_core::rail(
                    &artists,
                    projection,
                    &self.config.order,
                    self.cells.iter().map(|cell| cell.unit),
                );
            }
        }

        self.core.anchor = self.core.anchor.filter(|&ix| ix < self.cells.len());
        self.core.cursor = self.core.cursor.filter(|&ix| ix < self.cells.len());
        self.core.hovered = self.core.hovered.filter(|&ix| ix < self.cells.len());
        self.sync_picks(cx);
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

    fn sync_picks(&mut self, cx: &App) {
        if !self.config.pick_filters {
            return;
        }
        let picks = self
            .state
            .query
            .read(cx)
            .filter()
            .values(self.config.group.field())
            .to_vec();
        if picks.is_empty() {
            return;
        }
        let library = self.state.library.read(cx);
        let Some(projection) = library.projection() else {
            return;
        };
        let table = self.config.group.names(projection);
        self.core.selected = self
            .cells
            .iter()
            .enumerate()
            .filter(|(_, cell)| {
                let name = &table.strings[cell.sym as usize];
                picks.iter().any(|pick| pick == name)
            })
            .map(|(ix, _)| ix)
            .collect();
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

    fn cell_name(&self, ix: usize, cx: &App) -> String {
        let Some(cell) = self.cells.get(ix) else {
            return String::new();
        };
        let library = self.state.library.read(cx);
        match library.projection() {
            Some(projection) => {
                self.config.group.names(projection).strings[cell.sym as usize].clone()
            }
            None => String::new(),
        }
    }

    /// Puts the artist called `name` in the place of the tile at `onto` in the order by
    /// hand the grid is on, the tile and all after it moving one along. Onto a tile the
    /// order doesn't place, or onto none, it goes after the last one placed.
    fn place(&mut self, name: &str, onto: Option<usize>, cx: &mut Context<Self>) {
        let Some(order) = self.config.by_hand.clone() else {
            return;
        };

        let before = onto
            .filter(|&ix| ix < self.placed)
            .map(|ix| self.cell_name(ix, cx));
        if before
            .as_deref()
            .is_some_and(|before| orders::same_name(before, name))
        {
            return;
        }

        let was = orders::by_hand(Kind::Artist, &order);
        orders::edit_by_hand(
            Kind::Artist,
            &order,
            |names| orders::placed(names, name, before.as_deref()),
            cx,
        );

        // A drop that changes nothing rebuilds nothing, and a name kept from it would
        // scroll the grid at the next change to the saved orders.
        if orders::by_hand(Kind::Artist, &order) != was {
            self.dropped = Some(name.to_string());
        }
    }

    /// Brings the tile a drop placed into view when it landed outside it, the way the
    /// grid goes to the playing artist. A drop onto a tile the order doesn't place lands
    /// after the last one placed, which can be far from the pointer.
    fn show_dropped(&mut self, cx: &mut Context<Self>) {
        let Some(name) = self.dropped.take() else {
            return;
        };
        let Some(ix) =
            (0..self.placed).find(|&ix| orders::same_name(&self.cell_name(ix, cx), &name))
        else {
            return;
        };

        let lanes = self.lanes();
        let lines = self.cells.len().div_ceil(lanes);
        let handle = self.core.scroll.base_handle();
        if panel::item_in_view(handle, self.axis(), ix / lanes, lines) {
            return;
        }

        self.core.glide_to_cell(ix, lanes, cx);
    }

    /// Takes the artists of the tiles at `ixs` out of the order by hand the grid is on.
    /// They go back among the rest, in base order.
    fn unplace(&mut self, ixs: &[usize], cx: &mut Context<Self>) {
        let Some(order) = self.config.by_hand.clone() else {
            return;
        };
        let gone: Vec<String> = ixs.iter().map(|&ix| self.cell_name(ix, cx)).collect();

        orders::edit_by_hand(
            Kind::Artist,
            &order,
            |names| {
                gone.iter()
                    .fold(names.to_vec(), |names, name| orders::without(&names, name))
            },
            cx,
        );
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

    fn art_path(&mut self, ix: usize, cx: &Context<Self>) -> Option<PathBuf> {
        if let Some(art) = self.cells.get(ix).and_then(|cell| cell.art.clone()) {
            return art;
        }
        let path = {
            let library = self.state.library.read(cx);
            let id = self.cells.get(ix).and_then(|cell| {
                let projection = library.projection()?;
                let run = self.view.get(cell.start..cell.start + cell.len as usize)?;
                let row = run
                    .iter()
                    .copied()
                    .find(|&row| !projection.resolve(row).album.is_empty())
                    .or_else(|| run.first().copied())
                    .filter(|&row| !projection.resolve(row).untagged())?;

                Some(projection.db_id[row as usize])
            });
            id.and_then(|id| library.paths_for(&[id]).ok())
                .and_then(|mut paths| paths.pop())
        };
        if let Some(cell) = self.cells.get_mut(ix) {
            cell.art = Some(path.clone());
        }
        path
    }

    /// Selects the artist called `name` and scrolls to it. False when the grid doesn't show one
    /// by that name. A click on the tile would also filter the views sharing the query by the
    /// artist, and those filters would outlast the visit, so this leaves the query alone.
    pub fn reveal_artist(&mut self, name: &str, cx: &mut Context<Self>) -> bool {
        let Some(ix) = (0..self.cells.len()).find(|&ix| self.cell_name(ix, cx) == name) else {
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

    fn portrait(&mut self, ix: usize, cx: &mut Context<Self>) -> Option<Arc<Image>> {
        let name = self.cell_name(ix, cx);
        let portraits = self.state.portraits.clone();
        portraits.update(cx, |portraits, cx| portraits.get(&name, cx))
    }

    fn select(&mut self, ix: usize, modifiers: Modifiers, cx: &mut Context<Self>) {
        self.core.select(ix, modifiers, true);
        self.publish(cx);
        cx.notify();
    }

    fn set_cursor(&mut self, ix: usize, extend: bool, cx: &mut Context<Self>) {
        if !self.core.set_cursor(ix, extend, self.cells.len()) {
            return;
        }
        self.publish(cx);
        self.core.scroll_to_cell(ix, self.lanes(), cx);
    }

    fn move_cursor(&mut self, delta: isize, extend: bool, cx: &mut Context<Self>) {
        if let Some(target) = self.core.cursor_step(delta, self.cells.len()) {
            self.set_cursor(target, extend, cx);
        }
    }

    fn publish(&mut self, cx: &mut Context<Self>) {
        self.publish_selection(cx);
        self.publish_picks(cx);
    }

    /// Hands the tiles picked here to the shared selection, the same ones again when nothing
    /// changed, so a list following the selection shows them.
    pub fn publish_selection(&mut self, cx: &mut Context<Self>) {
        let ixs = self.core.sorted_selection();
        let ids: Vec<i64> = ixs
            .iter()
            .flat_map(|&ix| self.ids_for(ix, cx))
            .take(QUEUE_CAP)
            .collect();
        let source = cx.entity_id();
        self.state
            .selection
            .update(cx, |selection, cx| selection.set(ids, source, cx));
    }

    fn publish_picks(&mut self, cx: &mut Context<Self>) {
        if !self.config.pick_filters {
            return;
        }
        let ixs = self.core.sorted_selection();
        let names: Vec<String> = ixs.iter().map(|&ix| self.cell_name(ix, cx)).collect();
        let field = self.config.group.field();
        self.state.query.clone().update(cx, |query, cx| {
            let mut filter = query.filter().clone();
            filter.clear(field);
            for name in names {
                filter.toggle(field, &name);
            }
            query.set_filter(filter, cx);
        });
    }

    fn clear_picks(&mut self, cx: &mut Context<Self>) {
        self.core.selected.clear();
        self.core.anchor = None;
        self.core.cursor = None;
        self.publish_selection(cx);
        self.drop_artist_filter(cx);
        cx.notify();
    }

    fn drop_artist_filter(&mut self, cx: &mut Context<Self>) {
        let field = self.config.group.field();
        self.state.query.clone().update(cx, |query, cx| {
            let mut filter = query.filter().clone();
            filter.clear(field);
            query.set_filter(filter, cx);
        });
    }

    fn on_panel_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        if keystroke.modifiers.control || keystroke.modifiers.platform || keystroke.modifiers.alt {
            return;
        }
        // No select-all: it would pour every name into the shared filter.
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
                // Stop here so space doesn't also fire the workspace's TogglePlayback binding.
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

    fn deselect(&mut self, cx: &mut Context<Self>) {
        if self.core.deselect() {
            self.publish(cx);
            cx.notify();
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
        let anchor = self.core.type_anchor();
        let start = match anchor {
            Some(ix) if grown => ix,
            Some(ix) => ix + 1,
            None => 0,
        };
        let hit = {
            let library = self.state.library.read(cx);
            library.projection().and_then(|projection| {
                let table = self.config.group.names(projection);
                (0..len).map(|off| (start + off) % len).find(|&ix| {
                    self.cells.get(ix).is_some_and(|cell| {
                        panel::type_ahead_hit(&table.lower[cell.sym as usize], &needle)
                    })
                })
            })
        };
        if let Some(ix) = hit {
            self.core.select_only(ix);
            self.publish(cx);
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
        let anchor = self.core.type_anchor();
        let hit = {
            let library = self.state.library.read(cx);
            library.projection().and_then(|projection| {
                let table = self.config.group.names(projection);
                panel::type_ahead_scan(len, anchor, back).find(|&ix| {
                    self.cells.get(ix).is_some_and(|cell| {
                        panel::type_ahead_hit(&table.lower[cell.sym as usize], &needle)
                    })
                })
            })
        };
        if let Some(ix) = hit {
            self.core.select_only(ix);
            self.publish(cx);
            self.core.scroll_to_cell(ix, self.lanes(), cx);
        }
    }

    fn play(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.play_many(vec![ix], cx);
    }

    fn play_many(&mut self, ixs: Vec<usize>, cx: &mut Context<Self>) {
        let rows: Vec<u32> = ixs
            .iter()
            .filter_map(|&ix| self.cells.get(ix))
            .flat_map(|cell| &self.view[cell.start..cell.start + cell.len as usize])
            .copied()
            .collect();
        let ids = panel::whole_ids(&self.state, &rows, cx);
        let name = match ixs[..] {
            [ix] => Some(self.cell_name(ix, cx)),
            _ => None,
        };
        self.core.play_ids(&ids, name, &self.state, cx);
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
            label_h: Some(TILE_LABEL_H * self.core.caption_scale),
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
        let face = self
            .config
            .portraits
            .then(|| self.portrait(ix, cx))
            .flatten();

        let faced = face.is_some();
        let target = if faced { 1. } else { 0. };
        let faded = match self.cells.get(ix).and_then(|cell| cell.face) {
            Some(faded) => faded,
            None => {
                if let Some(cell) = self.cells.get_mut(ix) {
                    cell.face = Some(target);
                }
                target
            }
        };

        if let Some(cell) = self.cells.get_mut(ix) {
            cell.faced = faced;
        }
        if faded != target && !self.face_fading {
            self.face_fading = true;
            cx.notify();
        }

        let show_cover = !faced || faded < 1.;
        let cover = show_cover
            .then(|| match self.art_path(ix, cx) {
                Some(path) => self
                    .state
                    .thumbs
                    .update(cx, |thumbs, cx| thumbs.get(&path, cx)),
                None => Thumb::Missing,
            })
            .and_then(|thumb| match thumb {
                Thumb::Ready(image) => Some(image),
                _ => None,
            });
        // Round the image itself too: gpui content masks stay rectangular.
        let radius = side * (self.config.rounding / 200.);
        let desaturated = self.desaturated(ix);
        let layer = |image: Arc<Image>| {
            img(image)
                .size_full()
                .overflow_hidden()
                .object_fit(ObjectFit::Cover)
                .grayscale(desaturated)
                .rounded(radius)
        };
        let mut content = div().size_full().relative();
        if show_cover {
            content = match cover {
                Some(image) => content.child(layer(image)),
                None => content.child(
                    div()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            svg()
                                .path(icons::USER)
                                .size(px(24.))
                                .text_color(palette::text_faint()),
                        ),
                ),
            };
        }
        if let Some(image) = face {
            content = content.child(
                div()
                    .absolute()
                    .inset_0()
                    .when(faded < 1., |d| d.opacity(faded))
                    .child(layer(image)),
            );
        }
        let content = content.into_any_element();
        let labels = self.config.labels;
        let picked = self.core.selected.contains(&ix);
        let by_hand = self.config.by_hand.is_some();
        let place = (ix < self.placed).then(|| place_badge(ix + 1));
        let face_square = div()
            .w(side)
            .h(side)
            .relative()
            .overflow_hidden()
            .rounded(radius)
            .bg(palette::bg_elevated())
            .child(content)
            .when(!labels && self.core.hovered == Some(ix), |d| {
                d.child(self.label(ix, cx))
            })
            .when(picked, |d| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .border_2()
                        .rounded(radius)
                        .border_color(palette::accent()),
                )
            });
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
                    // A tile let go of anywhere but on a place is still being dragged here.
                    if this.core.flick.scrolled() || cx.has_active_drag() {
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
            .when(by_hand, |d| self.placeable(d, ix, cx))
            .child(div().relative().child(face_square).children(place))
            .when(labels, |d| d.child(self.caption(ix, side, picked, cx)))
            .into_any_element()
    }

    /// A tile of a grid on an order by hand: it drags to another tile to take that one's
    /// place. A press on it is kept from the drag that scrolls the grid.
    fn placeable(&self, tile: Stateful<Div>, ix: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let name: SharedString = self.cell_name(ix, cx).into();
        if name.is_empty() {
            return tile;
        }

        let lead = palette::accent();
        let rows = self.config.vertical;
        let places = ix <= self.placed;

        tile.on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, _| this.tile_pressed = true),
        )
        .on_drag(ArtistDrag { name }, |drag, _, _, cx| {
            cx.new(|_| ArtistDragPreview {
                name: drag.name.clone(),
            })
        })
        // The bar is on the side the dragged tile lands on. A tile past the first one the
        // order doesn't place has no such side, since the tile lands before all of those.
        .drag_over::<ArtistDrag>(move |style, _, _, _| match (places, rows) {
            (true, true) => style.border_l_2().border_color(lead),

            (true, false) => style.border_t_2().border_color(lead),

            (false, _) => style.bg(palette::alpha(lead, 0x1a)),
        })
        .on_drop(cx.listener(move |this, drag: &ArtistDrag, _, cx| {
            this.place(&drag.name, Some(ix), cx);
        }))
    }

    /// The line over a grid on an order by hand that places nothing, saying how to place.
    fn hand_hint(&self) -> Option<Div> {
        let empty = self.config.by_hand.is_some() && self.placed == 0 && !self.cells.is_empty();

        empty.then(|| {
            div()
                .flex_none()
                .px(tokens::SPACE_SM)
                .py(tokens::SPACE_XS)
                .text_xs()
                .text_color(palette::text_muted())
                .child(rox_i18n::t!("order-by-hand-hint"))
        })
    }

    fn cell_labels(&self, ix: usize, cx: &App) -> (SharedString, SharedString, SharedString) {
        let Some(cell) = self.cells.get(ix) else {
            return Default::default();
        };
        let name = self.cell_name(ix, cx);

        let reading = if name.is_empty() {
            String::new()
        } else {
            self.state
                .library
                .read(cx)
                .projection()
                .map(|projection| {
                    self.config
                        .group
                        .names(projection)
                        .sort_name(cell.sym as usize)
                        .to_string()
                })
                .unwrap_or_default()
        };

        let name = if name.is_empty() {
            rox_i18n::t!("filter-unknown").to_string()
        } else {
            name
        };
        let tally = if self.config.counts {
            rox_i18n::t!(
                "artist-grid-tally",
                albums = cell.albums as u64,
                tracks = cell.len as u64
            )
            .to_string()
        } else {
            String::new()
        };
        (
            SharedString::from(name),
            SharedString::from(reading),
            SharedString::from(tally),
        )
    }

    fn label(&self, ix: usize, cx: &App) -> Div {
        let (name, reading, tally) = self.cell_labels(ix, cx);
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
            .child(
                div()
                    .truncate()
                    .text_color(palette::text_bright())
                    .child(panel::named(&name, &reading, readings)),
            )
            .when(!tally.is_empty(), |d| {
                d.child(
                    div()
                        .truncate()
                        .text_xs()
                        .text_color(palette::text_secondary())
                        .child(tally),
                )
            })
    }

    fn caption(&self, ix: usize, side: Pixels, picked: bool, cx: &App) -> Div {
        let (name, reading, tally) = self.cell_labels(ix, cx);
        let readings = crate::settings::show_readings();
        let base = div()
            .w(side)
            .h(px(TILE_LABEL_H * self.core.caption_scale))
            .pt(tokens::SPACE_XS)
            .flex()
            .flex_col()
            .overflow_hidden();
        match self.config.label_align {
            TitleAlign::Left => base.text_left(),
            TitleAlign::Center => base.text_center(),
            TitleAlign::Right => base.text_right(),
        }
        .child(
            div()
                .truncate()
                .text_sm()
                .text_color(if picked {
                    palette::accent()
                } else {
                    palette::text_bright()
                })
                .child(panel::named(&name, &reading, readings)),
        )
        .when(!tally.is_empty(), |d| {
            d.child(
                div()
                    .truncate()
                    .text_xs()
                    .text_color(palette::text_secondary())
                    .child(tally),
            )
        })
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
            cx.notify();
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

impl EventEmitter<PanelEvent> for ArtistGridPanel {}

impl Focusable for ArtistGridPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Ordered for ArtistGridPanel {
    fn order(&self, _: &App) -> Order {
        self.config.order.clone()
    }

    fn order_control(&self) -> &Entity<OrderControl> {
        &self.order_control
    }

    fn set_order(&mut self, order: Order, cx: &mut Context<Self>) {
        if self.config.order == order && self.config.by_hand.is_none() {
            return;
        }

        self.config.order = order;
        self.config.by_hand = None;
        self.core.glide_to = None;
        self.core.restore = None;
        self.rebuild(cx);
        self.core.refresh_title_bar(cx);
    }

    fn by_hand(&self, _: &App) -> Option<String> {
        self.config
            .by_hand
            .clone()
            .filter(|name| orders::by_hand(Kind::Artist, name).is_some())
    }

    fn set_by_hand(&mut self, name: String, cx: &mut Context<Self>) {
        if self.config.by_hand.as_deref() == Some(name.as_str()) {
            return;
        }

        self.config.by_hand = Some(name);
        self.config.order = Order::default();
        self.core.glide_to = None;
        self.core.restore = None;
        self.rebuild(cx);
        self.core.refresh_title_bar(cx);
    }

    fn by_hand_renamed(&mut self, from: &str, to: &str, _: &mut Context<Self>) {
        if self.config.by_hand.as_deref() == Some(from) {
            self.config.by_hand = Some(to.to_string());
        }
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

impl QueryFilter for ArtistGridPanel {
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

impl Panel for ArtistGridPanel {
    fn panel_name(&self) -> &'static str {
        "artist grid"
    }

    rox_panel_api::opens_settings!();

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        panel::title_text(
            self.config.chrome.title.as_deref(),
            rox_i18n::t!("panel-title-artists"),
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
        let weak_c = cx.entity().downgrade();
        let weak_s = cx.entity().downgrade();
        let follow = self.config.follow_playing;
        let select = self.config.select_playing;
        let picked = !self.core.selected.is_empty();

        let menu = menu
            .check_side(Side::Right)
            .item(
                PopupMenuItem::new(rox_i18n::t!("artist-grid-clear-picked"))
                    .icon(Icon::default().path(icons::CLOSE))
                    .disabled(!picked)
                    .on_click(move |_, _, cx| {
                        if let Some(this) = weak_c.upgrade() {
                            this.update(cx, |this, cx| this.clear_picks(cx));
                        }
                    }),
            )
            .separator()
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
        let panel = cx.entity();
        let submenu = PopupMenu::build(window, cx, move |mut submenu, _, cx| {
            panel::follow_panel(&panel, cx);
            submenu = submenu.check_side(Side::Right);
            for group in [ArtistGroup::AlbumArtist, ArtistGroup::Artist] {
                submenu = submenu.item(panel::check_row(
                    group.label(),
                    None,
                    move |this: &Self| this.config.group == group,
                    move |this, cx| this.set_group(group, cx),
                    &panel,
                ));
            }
            submenu
        });
        let menu = menu.item(PopupMenuItem::submenu(
            rox_i18n::t!("artist-grid-group-mode"),
            submenu,
        ));
        let panel = cx.entity();
        let menu = menu.item(panel::check_row(
            rox_i18n::t!("artist-grid-portraits"),
            Some(icons::USER),
            |this: &Self| this.config.portraits,
            |this, cx| {
                this.config.portraits = !this.config.portraits;
                cx.notify();
            },
            &panel,
        ));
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
                ArtistGridPanel::new(state, config, window, cx)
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

impl Render for ArtistGridPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = self.config.chrome.clone();
        panel::themed(&chrome, || self.body(window, cx))
    }
}

impl ArtistGridPanel {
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

        self.core.caption_scale = palette::row_scale();
        let axis = self.axis();
        let lanes = self.lanes();
        let line_count = self.cells.len().div_ceil(lanes);
        let side = self.tile_side();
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

        let placing = cx.active_drag_is::<ArtistDrag>();
        let base = self.core.scroll.base_handle();
        if self.edge_scroll.step(base, axis, placing) {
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

        if self.core.dim_fading || self.face_fading {
            let step = if still {
                1.0
            } else {
                1.0 - (0.08_f32).powf(dt * 10.0)
            };
            let (dim_on, face_on) = (self.core.dim_fading, self.face_fading);
            let (mut dimming, mut fading) = (false, false);

            let settle = |current: f32, target: f32, moving: &mut bool| {
                let diff = target - current;
                if diff.abs() < 0.005 {
                    target
                } else {
                    *moving = true;
                    current + diff * step
                }
            };
            for ix in 0..self.cells.len() {
                if dim_on && let Some(current) = self.cells[ix].dim {
                    let target = self.dim_target(ix);
                    self.cells[ix].dim = Some(settle(current, target, &mut dimming));
                }
                if face_on && let Some(current) = self.cells[ix].face {
                    let target = if self.cells[ix].faced { 1. } else { 0. };
                    self.cells[ix].face = Some(settle(current, target, &mut fading));
                }
            }
            self.core.dim_fading = dimming;
            self.face_fading = fading;
            if dimming || fading {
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
                this.core.refresh_title_bar(cx);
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
        let searching = !self.effective_query(cx).is_empty() || !self.browse_filter(cx).is_empty();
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
            let entity = cx.entity();

            let line_extent = if self.config.vertical {
                side + px(self.label_height())
            } else {
                side
            };
            let item_sizes: Rc<Vec<Size<Pixels>>> =
                Rc::new(vec![size(side, line_extent); line_count]);
            let list = match axis {
                Axis::Vertical => {
                    v_virtual_list(entity, "artist-grid", item_sizes, |this, range, _, cx| {
                        this.lines(range, cx)
                    })
                }
                Axis::Horizontal => {
                    h_virtual_list(entity, "artist-grid", item_sizes, |this, range, _, cx| {
                        this.lines(range, cx)
                    })
                }
            }
            .track_scroll(&self.core.scroll)
            .gap(px(self.config.gap))
            .size_full();
            let fades = crate::panel::scroll_fades(self.core.scroll.base_handle(), axis);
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
                        // A tile's own handler ran first. A drag from one moves the tile.
                        if !std::mem::take(&mut this.tile_pressed) {
                            this.core.flick.begin(event.position.along(axis));
                        }
                        this.touch_resume(cx);
                        cx.notify();
                    }),
                )
                .when(self.config.by_hand.is_some(), |d| {
                    d.on_drop(cx.listener(|this, drag: &ArtistDrag, _, cx| {
                        this.place(&drag.name, None, cx);
                    }))
                    .on_drag_move(cx.listener(
                        move |this, moved: &DragMoveEvent<ArtistDrag>, _, cx| {
                            let at = moved.event.position;
                            if this.edge_scroll.aim(at, moved.bounds, axis) {
                                cx.notify();
                            }
                        },
                    ))
                })
                .on_scroll_wheel(cx.listener(|this, _: &ScrollWheelEvent, _, cx| {
                    this.core.letter_hold = None;
                    this.touch_resume(cx);
                }))
                // gpui never cross-maps a plain wheel's y onto a horizontal list. Trackpad x deltas
                // stay with the list's handler, so nothing applies twice.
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
                .child(list)
                // The drag-scroll's window handlers arm in paint, since the lines closure also runs in layout.
                .child(
                    canvas(|_, _, _| (), {
                        let flick = self.core.flick.clone();
                        let scroll = self.core.scroll.clone();
                        let weak = cx.entity().downgrade();
                        move |_, _, window, _| {
                            let scroll = scroll.clone();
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
                .child(fades)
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
                                this.publish(cx);
                                cx.notify();
                            }
                            this.core.sorted_selection()
                        });
                        let single = ixs.len() == 1;
                        let label = if ixs.len() > 1 {
                            rox_i18n::t!("artist-grid-play-artists", count = ixs.len() as u64)
                                .to_string()
                        } else {
                            rox_i18n::t!("library-play").to_string()
                        };
                        let ids: Vec<i64> = this.update(cx, |this, cx| {
                            ixs.iter()
                                .flat_map(|&ix| this.ids_for(ix, cx))
                                .take(QUEUE_CAP)
                                .collect()
                        });
                        let panel = weak.clone();
                        let state = this.read(cx).state.clone();
                        let played = ixs.clone();
                        let extras = panel::Extras {
                            artist: single.then(|| this.read(cx).cell_name(ix, cx)),
                            ..panel::Extras::default()
                        };
                        let menu = panel::track_actions_with(
                            menu,
                            state,
                            ids,
                            label,
                            extras,
                            window,
                            cx,
                            move |_, cx| {
                                if let Some(this) = panel.upgrade() {
                                    this.update(cx, |this, cx| this.play_many(played.clone(), cx));
                                }
                            },
                        );

                        let grid = this.read(cx);
                        let placed: Vec<usize> =
                            ixs.into_iter().filter(|&ix| ix < grid.placed).collect();
                        let menu = match grid.config.by_hand.clone() {
                            Some(order) if !placed.is_empty() => {
                                let panel = weak.clone();

                                menu.separator().item(
                                    PopupMenuItem::new(rox_i18n::t!(
                                        "order-by-hand-take-out",
                                        order = order
                                    ))
                                    .on_click(
                                        move |_, _, cx| {
                                            if let Some(this) = panel.upgrade() {
                                                this.update(cx, |this, cx| {
                                                    this.unplace(&placed, cx)
                                                });
                                            }
                                        },
                                    ),
                                )
                            }

                            _ => menu,
                        };

                        let name = this.read(cx).cell_name(ix, cx);
                        let menu = if single && !name.is_empty() {
                            rox_panel_api::openers::pin_item(
                                menu.separator(),
                                Pin::Artist(name),
                                window,
                                cx,
                            )
                        } else {
                            menu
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
        root.children(self.hand_hint()).child(content).when_some(
            self.core.error.clone(),
            |d, error| {
                d.child(
                    div()
                        .px(tokens::SPACE_SM)
                        .py(tokens::SPACE_XS)
                        .border_t_1()
                        .border_color(palette::border())
                        .text_color(palette::text_muted())
                        .child(error),
                )
            },
        )
    }
}

/// Where a tile comes in an order by hand, in its corner.
fn place_badge(place: usize) -> Div {
    div()
        .absolute()
        .top(px(2.))
        .left(px(2.))
        .min_w(px(16.))
        .h(px(16.))
        .px(px(4.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.))
        .bg(palette::bg_menu_opaque())
        .text_xs()
        .text_color(palette::text_muted())
        .child(place.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_presets_round_trip_through_the_dump() {
        let presets = builtin_presets();
        let keys: HashSet<&str> = presets.iter().map(|(key, _)| *key).collect();
        assert_eq!(keys.len(), presets.len(), "preset keys must be unique");

        for (key, config) in presets {
            let info = rox_dock::PanelInfo::panel(serde_json::to_value(&config).unwrap());
            let back: ArtistGridConfig = panel::config_from_info(&info);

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
            assert_eq!(back.counts, config.counts, "{key}");
            assert_eq!(back.portraits, config.portraits, "{key}");
            assert_eq!(back.pick_filters, config.pick_filters, "{key}");
            assert!(back.label_align == config.label_align, "{key}");
            assert!(back.group == config.group, "{key}");
            assert_eq!(back.order, config.order, "{key}");
            assert_eq!(back.sort_button, config.sort_button, "{key}");
            assert!(back.chrome.title.is_none(), "{key}");
        }
    }
}
