//! The genre grid panel: the catalog's genres as a wall of square tiles, the
//! artist grid's shape over the "; " genre lists. Tiles show a mosaic of album
//! covers from the genre, four when it has them, the first alone when it
//! doesn't.
//!
//! One tile per genre value, the lists split apart: a "Rock; Shoegaze" track
//! belongs to both tiles. That makes this the one grid whose cells are row
//! sets rather than contiguous runs over the view.
//!
//! Clicking a tile writes the genre onto the shared filter, the field the
//! filter panel's Genre column writes. The wall leaves that field out of its
//! own mask, so picking never collapses the wall you picked from.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    Along, AnyElement, App, Axis, Context, Div, Entity, EventEmitter, FocusHandle, Focusable,
    FontWeight, KeyDownEvent, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, ObjectFit,
    Pixels, ScrollStrategy, ScrollWheelEvent, SharedString, Size, Subscription, WeakEntity, Window,
    canvas, div, img, linear_color_stop, linear_gradient, prelude::*, px, size, svg,
};
use gpui_component::button::Button;
use gpui_component::menu::{ContextMenuExt, PopupMenu, PopupMenuItem};
use gpui_component::scroll::Scrollbar;
use gpui_component::{Icon, Side, VirtualListScrollHandle, h_virtual_list, v_virtual_list};
use rox_core::QUEUE_CAP;
use rox_dock::{Panel, PanelEvent, TabPanel};
use rox_library::cue::TrackKey;
use rox_library::projection::{FilterField, FilterSet};
use rox_panel_api::actions::{JumpToPlaying, TypeAheadNext, TypeAheadPrev};
use rox_panel_kit::config::{default_true, is_zero};
use rox_panel_kit::motif;
use rox_panel_kit::wall::{TILE_DIM_MAX, TILE_LABEL_H, WallLayout, default_dim, default_gap};
use serde::{Deserialize, Serialize};

use crate::assets::icons;
use crate::catalog::LibraryEvent;
use crate::design::{palette, tokens};
use crate::grid::{LetterSide, TitleAlign};
use crate::group_head::{MOSAIC, TileFace};
use crate::panel::{
    self, AppState, FlickState, PageBody, PanelChrome, PanelSettings, Query, ResumeIdle,
    ScrubState, Section, toggle,
};
use crate::panel_settings;
use crate::query::search::{SearchBox, SearchEvent};
use crate::query::shared_query::{QueryFilter, QuerySource, SharedQueryEvent};
use crate::selection::SelectionEvent;
use crate::settings::ui as settings_ui;
use crate::thumbs::Thumb;

/// The tile size knob's range, in px, the artist grid's scale.
const TILE_MIN: f32 = 96.;
const TILE_MAX: f32 = 256.;

/// The tile rounding knob's ceiling, in percent of circular.
const TILE_ROUNDING_MAX: f32 = 100.;

/// The tile gap knob's ceiling, the panel frame sliders' scale.
const TILE_GAP_MAX: f32 = 24.;

/// Columns to assume before the first paint has measured a width.
const FALLBACK_COLS: usize = 5;

/// Rows of tiles asked for past each viewport edge, so a scroll reveals loaded art.
const PREFETCH_ROWS: usize = 2;

fn default_tile() -> f32 {
    160.
}

fn default_rounding() -> f32 {
    12.
}

#[derive(Clone, Serialize, Deserialize)]
pub struct GenreGridConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    #[serde(default)]
    pub query: String,
    /// Show the search box; the query only applies while it shows.
    #[serde(default)]
    pub search: bool,
    #[serde(default)]
    pub query_source: QuerySource,
    #[serde(default = "default_true")]
    pub vertical: bool,
    #[serde(default)]
    pub letters: bool,
    /// Keep the rail to one scrolling line instead of wrapping.
    #[serde(default)]
    pub letters_compact: bool,
    #[serde(default)]
    pub letters_side: LetterSide,
    /// The preferred tile edge in px.
    #[serde(default = "default_tile")]
    pub tile: f32,
    /// Picking a genre writes it onto the shared filter.
    #[serde(default = "default_true")]
    pub pick_filters: bool,
    #[serde(default)]
    pub follow_playing: bool,
    /// Slide back to the playing genre once the wall sits idle.
    #[serde(default)]
    pub resume_playing: bool,
    /// Glide there instead of jumping.
    #[serde(default)]
    pub smooth_follow: bool,
    /// Fade every tile but the playing genre's while a track plays.
    #[serde(default)]
    pub dim_playing: bool,
    /// Drain every tile but the playing genre's to grayscale.
    #[serde(default)]
    pub desaturate_playing: bool,
    /// Keep the dim and desaturate effects on even when nothing plays.
    #[serde(default)]
    pub dim_always: bool,
    /// How far the dimmed tiles fade, in percent of fully hidden.
    #[serde(default = "default_dim")]
    pub dim: f32,
    #[serde(default)]
    pub face: TileFace,
    /// Each tile's corner rounding, in percent of circular.
    #[serde(default = "default_rounding")]
    pub rounding: f32,
    /// The space between tiles, in px.
    #[serde(default = "default_gap")]
    pub gap: f32,
    /// Print the genre's name under its tile.
    #[serde(default = "default_true")]
    pub labels: bool,
    #[serde(default)]
    pub label_align: TitleAlign,
    /// The album and track tally under the name.
    #[serde(default = "default_true")]
    pub counts: bool,
    /// The top-left genre at save time. A cell index, so it survives a tile
    /// size or width change.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub scroll: usize,
}

impl Default for GenreGridConfig {
    fn default() -> Self {
        GenreGridConfig {
            chrome: PanelChrome::default(),
            query: String::new(),
            search: false,
            query_source: QuerySource::default(),
            vertical: true,
            letters: false,
            letters_compact: false,
            letters_side: LetterSide::default(),
            tile: default_tile(),
            pick_filters: true,
            follow_playing: false,
            resume_playing: false,
            smooth_follow: false,
            dim_playing: false,
            desaturate_playing: false,
            dim_always: false,
            dim: default_dim(),
            face: TileFace::default(),
            rounding: default_rounding(),
            gap: default_gap(),
            labels: true,
            label_align: TitleAlign::default(),
            counts: true,
            scroll: 0,
        }
    }
}

/// The presets every Genre Grid panel can take, keyed by their i18n name.
/// Chrome stays default: a built-in carries no title, theme or shader.
pub fn builtin_presets() -> Vec<(&'static str, GenreGridConfig)> {
    vec![
        (
            "genre-grid-preset-spotlight",
            GenreGridConfig {
                face: TileFace::Mosaic,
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
                ..GenreGridConfig::default()
            },
        ),
        (
            "genre-grid-preset-compact",
            GenreGridConfig {
                tile: TILE_MIN,
                gap: 2.,
                rounding: 6.,
                labels: false,
                counts: false,
                letters: true,
                letters_compact: true,
                ..GenreGridConfig::default()
            },
        ),
        (
            "genre-grid-preset-browse",
            GenreGridConfig {
                search: true,
                letters: true,
                tile: 128.,
                gap: 12.,
                labels: true,
                counts: true,
                label_align: TitleAlign::Center,
                ..GenreGridConfig::default()
            },
        ),
        (
            "genre-grid-preset-shelf",
            GenreGridConfig {
                vertical: false,
                tile: 128.,
                labels: true,
                counts: false,
                label_align: TitleAlign::Center,
                ..GenreGridConfig::default()
            },
        ),
        // The color card sets the name on the tile itself, so the caption goes.
        (
            "genre-grid-preset-cards",
            GenreGridConfig {
                face: TileFace::Color,
                tile: 128.,
                gap: 12.,
                rounding: 20.,
                labels: false,
                counts: false,
                ..GenreGridConfig::default()
            },
        ),
    ]
}

struct Cell {
    /// The caption and the filter pick both. Empty is the untagged bucket.
    name: String,
    lower: String,
    /// In view (canonical) order.
    rows: Vec<u32>,
    albums: u32,
    /// The mosaic's cover paths once a paint resolved them; empty for a genre
    /// with nothing to show.
    art: Option<Vec<PathBuf>>,
    /// The eased opacity under the dim mode. None until first paint, which
    /// starts at the target.
    dim: Option<f32>,
}

pub struct GenreGridPanel {
    state: AppState,
    config: GenreGridConfig,
    /// Alphabetical by folded name.
    cells: Vec<Cell>,
    /// Each distinct initial and the cell its group starts at.
    letters: Vec<(SharedString, usize)>,
    /// The just-clicked rail letter, held until a scroll or another jump.
    letter_hold: Option<usize>,
    search: Entity<SearchBox>,
    /// While `pick_filters` is on this mirrors the filter, so a chip cleared in
    /// the search bar lifts the outline here too.
    selected: HashSet<usize>,
    /// Where a shift-extend grows from: the last plain or toggle click.
    anchor: Option<usize>,
    /// The tile the arrow keys move and a shift-extend runs to. A click sets it too.
    cursor: Option<usize>,
    hovered: Option<usize>,
    /// The cross extent last laid out for; the list closure notifies on drift.
    cross: Pixels,
    /// The font scale the captions last laid out at, caught in `body` where the
    /// panel's own scale is in scope, so the event paths share its pitch.
    caption_scale: f32,
    scroll: VirtualListScrollHandle,
    flick: FlickState,
    glide_to: Option<usize>,
    /// The saved top-left genre, pending restore. A user drag clears it.
    restore: Option<usize>,
    last_tick: Instant,
    resume_idle: ResumeIdle,
    playing_key: Option<TrackKey>,
    /// The playing track's first cell. A multi-genre track belongs to several;
    /// the follow and the dim mode use the first.
    playing_ix: Option<usize>,
    playing: bool,
    dim_fading: bool,
    tile_scrub: ScrubState,
    rounding_scrub: ScrubState,
    gap_scrub: ScrubState,
    dim_scrub: ScrubState,
    value_edit: panel::ValueEdit,
    error: Option<SharedString>,
    /// A pending box reset, applied on the next render where a window exists.
    resync_box: bool,
    selection_ids: Vec<i64>,
    type_ahead: String,
    type_ahead_at: Option<Instant>,
    focus: FocusHandle,
    tab_panel: Option<WeakEntity<TabPanel>>,
    _library_changed: Subscription,
    _thumbs_changed: Subscription,
    _search_events: Subscription,
    _query_changed: Subscription,
    _selection_changed: Subscription,
    _jumps: Subscription,
    _player_changed: Subscription,
    /// Drops the phrase on blur, so tab goes back to walking panels.
    _type_ahead_blur: Subscription,
}

impl GenreGridPanel {
    pub fn new(
        state: AppState,
        config: GenreGridConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let _library_changed = cx.subscribe(
            &state.library,
            |this: &mut Self, _, event: &LibraryEvent, cx| {
                if !matches!(event, LibraryEvent::Updated) {
                    return;
                }
                let was = this.playing_ix;
                this.rebuild(cx);
                // The catalog loads after a restored track starts, so the launch's
                // follow waits for this first rebuild. One that leaves the playing
                // tile in place doesn't re-follow, so an add can't yank the view.
                if this.config.follow_playing && this.playing_ix != was {
                    this.follow_playing(cx);
                }
            },
        );
        let _thumbs_changed = cx.observe(&state.thumbs, |_, _, cx| cx.notify());
        let initial = match config.query_source {
            QuerySource::Global => state.query.read(cx).text().to_string(),
            QuerySource::Local | QuerySource::Selection => config.query.clone(),
        };
        let search =
            cx.new(|cx| SearchBox::new(rox_i18n::t!("query-search"), &initial, window, cx).small());
        let _search_events = cx.subscribe_in(&search, window, Self::on_search_event);
        let _query_changed = cx.subscribe(
            &state.query,
            |this: &mut Self, _, _: &SharedQueryEvent, cx| {
                this.on_shared_query_changed(cx);
            },
        );
        let selection_ids = state.selection.read(cx).tracks().to_vec();
        let _jumps = panel::follow_jumps(&state, Self::jump_to_playing, cx);
        let _selection_changed = cx.subscribe(
            &state.selection,
            |this: &mut Self, _, event: &SelectionEvent, cx| {
                this.on_selection_changed(event.source, cx);
            },
        );
        let _player_changed = cx.observe(&state.player, |this: &mut Self, _, cx| {
            this.sync_playing(cx)
        });
        let restore = (!config.follow_playing && config.scroll > 0).then_some(config.scroll);
        let focus = cx.focus_handle().tab_stop(true);
        let panel = cx.weak_entity();
        let _type_ahead_blur = window.on_focus_out(&focus, cx, move |_, _, cx| {
            panel
                .update(cx, |this: &mut GenreGridPanel, cx| {
                    this.clear_type_ahead(cx);
                })
                .ok();
        });
        let mut this = GenreGridPanel {
            state,
            config,
            cells: Vec::new(),
            letters: Vec::new(),
            letter_hold: None,
            search,
            selected: HashSet::new(),
            anchor: None,
            cursor: None,
            hovered: None,
            cross: px(0.),
            caption_scale: 1.,
            scroll: VirtualListScrollHandle::new(),
            flick: FlickState::default(),
            glide_to: None,
            restore,
            last_tick: Instant::now(),
            resume_idle: ResumeIdle::default(),
            playing_key: None,
            playing_ix: None,
            playing: false,
            dim_fading: false,
            tile_scrub: ScrubState::default(),
            rounding_scrub: ScrubState::default(),
            gap_scrub: ScrubState::default(),
            dim_scrub: ScrubState::default(),
            value_edit: panel::ValueEdit::default(),
            error: None,
            resync_box: false,
            selection_ids,
            type_ahead: String::new(),
            type_ahead_at: None,
            focus,
            tab_panel: None,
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
        let (playing, path) = {
            let player = self.state.player.read(cx);
            (player.is_playing(), player.now_playing().map(|now| now.key))
        };
        if playing != self.playing {
            self.playing = playing;
            self.dim_fading = true;
            cx.notify();
        }
        if path == self.playing_key {
            return;
        }
        self.playing_key = path;
        self.playing_ix = self.playing_cell(cx);
        self.dim_fading = true;
        if self.config.follow_playing {
            self.follow_playing(cx);
        }
        cx.notify();
    }

    /// The membership scan is per cell, but only runs on a track change.
    fn playing_cell(&self, cx: &App) -> Option<usize> {
        let key = self.playing_key.as_ref()?;
        let library = self.state.library.read(cx);
        let id = library.id_for_key(key)?;
        let projection = library.projection()?;
        self.cells.iter().position(|cell| {
            cell.rows
                .iter()
                .any(|&row| projection.db_id[row as usize] == id)
        })
    }

    fn follow_playing(&mut self, cx: &mut Context<Self>) {
        let Some(cell_ix) = self.playing_ix else {
            return;
        };
        self.letter_hold = None;
        self.glide_to = Some(cell_ix / self.lanes());
        cx.notify();
    }

    fn jump_to_playing(&mut self, cx: &mut Context<Self>) {
        let Some(cell_ix) = self.playing_ix else {
            return;
        };
        self.selected = HashSet::from([cell_ix]);
        self.anchor = Some(cell_ix);
        self.cursor = Some(cell_ix);
        self.publish(cx);
        self.follow_playing(cx);
    }

    fn touch_resume(&mut self, cx: &mut Context<Self>) {
        if self.config.resume_playing {
            self.resume_idle.touch(cx, Self::resume_to_playing);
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
        self.glide_to = None;
        self.restore = None;
        self.cross = px(0.);
        cx.notify();
    }

    /// The shared picks minus the genre field, the filter panel's column rule.
    fn browse_filter(&self, cx: &App) -> FilterSet {
        let mut filter = self.effective_filter(cx);
        filter.clear(FilterField::Genre);
        filter
    }

    /// Each genre symbol's list splits once, then every view row goes into each
    /// of its values' cells. Cells sort by folded name, the untagged bucket
    /// first.
    fn rebuild(&mut self, cx: &mut Context<Self>) {
        self.cells.clear();
        self.selected.clear();
        let query = self.effective_query(cx);
        let filter = self.browse_filter(cx);
        let library = self.state.library.read(cx);
        if let Some(projection) = library.projection() {
            let fold = projection.fold;
            let view: Arc<Vec<u32>> = {
                let mask = projection.filter_mask(&filter);
                if query.is_empty() && mask.is_none() {
                    library.order()
                } else {
                    let mut hit = vec![query.is_empty(); projection.len()];
                    if !query.is_empty() {
                        for row in projection.search(&query) {
                            hit[row as usize] = true;
                        }
                    }
                    if let Some(mask) = mask {
                        for (hit, ok) in hit.iter_mut().zip(&mask) {
                            *hit = *hit && *ok;
                        }
                    }
                    Arc::new(
                        library
                            .order()
                            .iter()
                            .copied()
                            .filter(|&row| hit[row as usize])
                            .collect(),
                    )
                }
            };
            // Each genre symbol resolves to its cells once, so the row loop only
            // pushes. A cell keeps the first casing seen in view order.
            let mut cell_of: HashMap<String, usize> = HashMap::new();
            let mut cells: Vec<Cell> = Vec::new();
            let mut last_album: Vec<Option<u32>> = Vec::new();
            let mut sym_cells: Vec<Option<Vec<usize>>> =
                vec![None; projection.genres.strings.len()];
            for &row in view.iter() {
                let sym = projection.genre[row as usize] as usize;
                if sym_cells[sym].is_none() {
                    let value = &projection.genres.strings[sym];
                    // Aliases first, then dedup, so a list naming both a
                    // merged value and its target tiles once.
                    let mut parts: Vec<String> = rox_library::genre::split(value)
                        .map(rox_library::genre::resolve)
                        .collect();
                    if fold {
                        parts.sort_unstable_by_key(|p| p.to_lowercase());
                        parts.dedup_by(|a, b| a.to_lowercase() == b.to_lowercase());
                    } else {
                        parts.sort_unstable();
                        parts.dedup();
                    }
                    if parts.is_empty() {
                        parts.push(String::new());
                    }
                    let ixs = parts
                        .into_iter()
                        .map(|part| {
                            let key = if fold {
                                part.to_lowercase()
                            } else {
                                part.clone()
                            };
                            *cell_of.entry(key).or_insert_with(|| {
                                cells.push(Cell {
                                    lower: part.to_lowercase(),
                                    name: part,
                                    rows: Vec::new(),
                                    albums: 0,
                                    art: None,
                                    dim: None,
                                });
                                last_album.push(None);
                                cells.len() - 1
                            })
                        })
                        .collect();
                    sym_cells[sym] = Some(ixs);
                }
                let album = projection.album[row as usize];
                for &ix in sym_cells[sym].as_ref().expect("filled above") {
                    let cell = &mut cells[ix];
                    cell.rows.push(row);
                    // The view is canonically ordered, so an album's rows stay
                    // together within a cell and an album change is a new record.
                    if last_album[ix] != Some(album) {
                        cell.albums += 1;
                        last_album[ix] = Some(album);
                    }
                }
            }
            cells.sort_by(|a, b| a.lower.cmp(&b.lower).then_with(|| a.name.cmp(&b.name)));
            self.cells = cells;
        }
        self.anchor = self.anchor.filter(|&ix| ix < self.cells.len());
        self.cursor = self.cursor.filter(|&ix| ix < self.cells.len());
        self.hovered = self.hovered.filter(|&ix| ix < self.cells.len());
        // The cells already sort by folded name, so the initials arrive grouped.
        self.letters.clear();
        for (ix, cell) in self.cells.iter().enumerate() {
            let letter = panel::letter_initial(&cell.lower);
            if self.letters.last().map(|(l, _)| l.as_ref()) != Some(letter.as_str()) {
                self.letters.push((SharedString::from(letter), ix));
            }
        }
        self.sync_picks(cx);
        self.playing_ix = self.playing_cell(cx);
        cx.notify();
    }

    /// A strip beside the wall rather than an overlay, so letters never cover art.
    fn letter_rail(&self, cx: &mut Context<Self>) -> Option<Div> {
        if !self.config.letters {
            return None;
        }
        let first = self.letter_hold.unwrap_or_else(|| self.first_cell());
        let active = self
            .letters
            .iter()
            .rposition(|&(_, ix)| ix <= first)
            .unwrap_or(0);
        let horizontal = self.axis() == Axis::Horizontal;
        let start = self.config.letters_side == LetterSide::Start;
        let rail = panel::letter_rail(
            &self.letters,
            active,
            horizontal,
            self.config.letters_compact,
            |this: &mut Self, first, cx| {
                this.touch_resume(cx);
                this.scroll_to_letter(first, cx);
            },
            cx,
        )?;
        Some(if horizontal {
            div()
                .flex_none()
                .w_full()
                .py(px(2.))
                .map(|d| {
                    if start {
                        d.border_b_1()
                    } else {
                        d.border_t_1()
                    }
                })
                .border_color(palette::border())
                .child(rail)
        } else {
            div()
                .flex_none()
                .h_full()
                .px(px(2.))
                .map(|d| {
                    if start {
                        d.border_r_1()
                    } else {
                        d.border_l_1()
                    }
                })
                .border_color(palette::border())
                .child(rail)
        })
    }

    /// Re-derive the outlines from the shared filter's genre picks, so clearing
    /// a pick elsewhere lifts the outline here.
    fn sync_picks(&mut self, cx: &App) {
        if !self.config.pick_filters {
            return;
        }
        let picks = self
            .state
            .query
            .read(cx)
            .filter()
            .values(FilterField::Genre)
            .to_vec();
        if picks.is_empty() {
            return;
        }
        let fold = self
            .state
            .library
            .read(cx)
            .projection()
            .is_some_and(|p| p.fold);
        // Picks read through the alias map, so a pick made before a merge
        // still outlines the tile it now belongs to.
        self.selected = self
            .cells
            .iter()
            .enumerate()
            .filter(|(_, cell)| {
                picks.iter().any(|pick| {
                    rox_library::value_eq(&rox_library::genre::resolve(pick), &cell.name, fold)
                })
            })
            .map(|(ix, _)| ix)
            .collect();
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

    fn refresh_title_bar(&self, cx: &mut App) {
        if let Some(tabs) = self.tab_panel.as_ref().and_then(|tabs| tabs.upgrade()) {
            tabs.update(cx, |_, cx| cx.notify());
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
        cell.rows
            .iter()
            .take(QUEUE_CAP)
            .map(|&row| projection.db_id[row as usize])
            .collect()
    }

    /// Covers off the first [`MOSAIC`] distinct tagged albums, resolved once on
    /// the tile's first paint.
    fn art_paths(&mut self, ix: usize, cx: &Context<Self>) -> Vec<PathBuf> {
        if let Some(paths) = self.cells.get(ix).and_then(|cell| cell.art.clone()) {
            return paths;
        }
        let paths = {
            let library = self.state.library.read(cx);
            let ids: Vec<i64> = self
                .cells
                .get(ix)
                .zip(library.projection())
                .map(|(cell, projection)| {
                    let mut seen = HashSet::new();
                    let mut ids = Vec::new();
                    for &row in &cell.rows {
                        if projection.resolve(row).album.is_empty() {
                            continue;
                        }
                        if seen.insert(projection.album[row as usize]) {
                            ids.push(projection.db_id[row as usize]);
                            if ids.len() == MOSAIC {
                                break;
                            }
                        }
                    }
                    ids
                })
                .unwrap_or_default();
            library.paths_for(&ids).unwrap_or_default()
        };
        if let Some(cell) = self.cells.get_mut(ix) {
            cell.art = Some(paths.clone());
        }
        paths
    }

    /// The library's click rules, per tile.
    fn select(&mut self, ix: usize, modifiers: Modifiers, cx: &mut Context<Self>) {
        self.cursor = Some(ix);
        if modifiers.shift {
            let anchor = self.anchor.unwrap_or(ix);
            let (lo, hi) = (anchor.min(ix), anchor.max(ix));
            if modifiers.secondary() {
                self.selected.extend(lo..=hi);
            } else {
                self.selected = (lo..=hi).collect();
            }
            if self.anchor.is_none() {
                self.anchor = Some(anchor);
            }
        } else if modifiers.secondary() {
            if !self.selected.insert(ix) {
                self.selected.remove(&ix);
            }
            self.anchor = Some(ix);
        } else {
            // A second plain click on the only picked genre drops the
            // pick, so the wall is its own way back to the whole catalog.
            if self.selected.len() == 1 && self.selected.contains(&ix) {
                self.selected.clear();
            } else {
                self.selected = HashSet::from([ix]);
            }
            self.anchor = Some(ix);
        }
        self.publish(cx);
        cx.notify();
    }

    fn set_cursor(&mut self, ix: usize, extend: bool, cx: &mut Context<Self>) {
        if ix >= self.cells.len() {
            return;
        }
        self.cursor = Some(ix);
        if extend {
            let anchor = self.anchor.unwrap_or(ix);
            let (lo, hi) = (anchor.min(ix), anchor.max(ix));
            self.selected = (lo..=hi).collect();
            self.anchor = Some(anchor);
        } else {
            self.selected = HashSet::from([ix]);
            self.anchor = Some(ix);
        }
        self.publish(cx);
        self.scroll_to_cell(ix, cx);
    }

    /// With no cursor, the first press lands on the edge the step heads toward.
    fn move_cursor(&mut self, delta: isize, extend: bool, cx: &mut Context<Self>) {
        let len = self.cells.len();
        if len == 0 {
            return;
        }
        let target = match self.cursor {
            None if delta >= 0 => 0,
            None => len - 1,
            Some(cursor) => (cursor as isize + delta).clamp(0, len as isize - 1) as usize,
        };
        self.set_cursor(target, extend, cx);
    }

    fn publish(&mut self, cx: &mut Context<Self>) {
        self.publish_selection(cx);
        self.publish_picks(cx);
    }

    fn publish_selection(&mut self, cx: &mut Context<Self>) {
        let mut ixs: Vec<usize> = self.selected.iter().copied().collect();
        ixs.sort_unstable();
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
        let mut ixs: Vec<usize> = self.selected.iter().copied().collect();
        ixs.sort_unstable();
        let names: Vec<String> = ixs
            .iter()
            .filter_map(|&ix| self.cells.get(ix).map(|cell| cell.name.clone()))
            .collect();
        self.state.query.clone().update(cx, |query, cx| {
            let mut filter = query.filter().clone();
            filter.clear(FilterField::Genre);
            for name in names {
                filter.toggle(FilterField::Genre, &name);
            }
            query.set_filter(filter, cx);
        });
    }

    fn clear_picks(&mut self, cx: &mut Context<Self>) {
        self.selected.clear();
        self.anchor = None;
        self.cursor = None;
        self.publish_selection(cx);
        self.drop_genre_filter(cx);
        cx.notify();
    }

    /// Unconditional, unlike [`Self::publish_picks`]: turning picking off has to
    /// lift a filter the wall can no longer reach.
    fn drop_genre_filter(&mut self, cx: &mut Context<Self>) {
        self.state.query.clone().update(cx, |query, cx| {
            let mut filter = query.filter().clone();
            filter.clear(FilterField::Genre);
            query.set_filter(filter, cx);
        });
    }

    fn on_panel_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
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
            // A phrase drops first, since it's holding tab, then the selection.
            "escape" => {
                if !self.clear_type_ahead(cx) {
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
                if text == " " && !panel::type_ahead_live(self.type_ahead_at) {
                    return;
                }
                // Stop here so the text doesn't also fire the workspace's
                // space-bound TogglePlayback, which the wall inherits unscoped.
                cx.stop_propagation();
                self.type_to(text.clone(), cx);
            }
        }
    }

    fn play_cursor(&mut self, cx: &mut Context<Self>) {
        let mut ixs: Vec<usize> = self.selected.iter().copied().collect();
        ixs.sort_unstable();
        if ixs.len() > 1 {
            self.play_many(ixs, cx);
        } else if let Some(ix) = self.cursor.or_else(|| ixs.first().copied()) {
            self.play(ix, cx);
        }
    }

    fn deselect(&mut self, cx: &mut Context<Self>) {
        if self.selected.is_empty() {
            return;
        }
        self.selected.clear();
        self.anchor = None;
        self.cursor = None;
        self.publish(cx);
        cx.notify();
    }

    fn type_to(&mut self, text: String, cx: &mut Context<Self>) {
        let grown = panel::type_ahead_grow(&mut self.type_ahead, &mut self.type_ahead_at, text);
        // A miss still updated the badge, so repaint either way.
        panel::type_ahead_fade(cx);
        cx.notify();
        let len = self.cells.len();
        if len == 0 {
            return;
        }
        let needle = self.type_ahead.to_lowercase();
        let anchor = self.selected.iter().copied().min().or(self.anchor);
        let start = match anchor {
            Some(ix) if grown => ix,
            Some(ix) => ix + 1,
            None => 0,
        };
        let hit = (0..len).map(|off| (start + off) % len).find(|&ix| {
            self.cells
                .get(ix)
                .is_some_and(|cell| panel::type_ahead_hit(&cell.lower, &needle))
        });
        if let Some(ix) = hit {
            self.selected = HashSet::from([ix]);
            self.anchor = Some(ix);
            self.cursor = Some(ix);
            self.publish(cx);
            self.scroll_to_cell(ix, cx);
        }
    }

    /// True when there was a phrase, for the escape ladder.
    fn clear_type_ahead(&mut self, cx: &mut Context<Self>) -> bool {
        if self.type_ahead.is_empty() {
            return false;
        }
        self.type_ahead.clear();
        self.type_ahead_at = None;
        cx.notify();
        true
    }

    /// Tab's cycle. Leaves the window stamp alone so a run of tabs doesn't
    /// revive the badge.
    fn type_step(&mut self, back: bool, cx: &mut Context<Self>) {
        if self.type_ahead.is_empty() {
            return;
        }
        let len = self.cells.len();
        if len == 0 {
            return;
        }
        cx.notify();
        let needle = self.type_ahead.to_lowercase();
        let anchor = self.selected.iter().copied().min().or(self.anchor);
        let hit = panel::type_ahead_scan(len, anchor, back).find(|&ix| {
            self.cells
                .get(ix)
                .is_some_and(|cell| panel::type_ahead_hit(&cell.lower, &needle))
        });
        if let Some(ix) = hit {
            self.selected = HashSet::from([ix]);
            self.anchor = Some(ix);
            self.cursor = Some(ix);
            self.publish(cx);
            self.scroll_to_cell(ix, cx);
        }
    }

    fn scroll_to_cell(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.letter_hold = None;
        self.scroll_to_cell_with(ix, ScrollStrategy::Center, cx);
    }

    fn scroll_to_letter(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.letter_hold = Some(ix);
        self.scroll_to_cell_with(ix, ScrollStrategy::Top, cx);
    }

    fn scroll_to_cell_with(&mut self, ix: usize, strategy: ScrollStrategy, cx: &mut Context<Self>) {
        self.glide_to = None;
        self.restore = None;
        let line = ix / self.lanes();
        self.scroll.scroll_to_item(line, strategy);
        cx.notify();
    }

    fn play(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.play_many(vec![ix], cx);
    }

    /// Plays as context like every other track list, so the queue keeps what
    /// was hand-picked (ADR 16).
    fn play_many(&mut self, ixs: Vec<usize>, cx: &mut Context<Self>) {
        let ids: Vec<i64> = ixs
            .iter()
            .flat_map(|&ix| self.ids_for(ix, cx))
            .take(QUEUE_CAP)
            .collect();
        let result = self.state.library.read(cx).keys_for(&ids);
        match result {
            Ok(keys) => {
                self.error = None;
                self.state
                    .player
                    .update(cx, |player, cx| player.play(keys, cx));
            }
            Err(e) => {
                self.error = Some(format!("library: {e}").into());
                cx.notify();
            }
        }
    }

    fn wall(&self) -> WallLayout {
        WallLayout {
            cross: self.cross,
            tile: self.config.tile,
            gap: self.config.gap,
            labels: self.config.labels,
            vertical: self.config.vertical,
            dim: self.config.dim,
            dim_playing: self.config.dim_playing,
            dim_always: self.config.dim_always,
            desaturate_playing: self.config.desaturate_playing,
            hovered: self.hovered,
            playing_ix: self.playing_ix,
            playing: self.playing,
            fallback_lanes: FALLBACK_COLS,
            label_h: Some(TILE_LABEL_H * self.caption_scale),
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
            self.restore,
            self.scroll.base_handle().offset(),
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

    /// The genre color is deterministic off the name, so every surface that
    /// adopts it matches this wall.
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
        let face = self.config.face;
        let name = self
            .cells
            .get(ix)
            .map(|cell| cell.name.clone())
            .unwrap_or_default();
        let desaturated = self.desaturated(ix);
        // Grayed when the tile recedes, so the card faces keep pace with the
        // covers' desaturate mode.
        let gray = |color: gpui::Rgba| {
            let v = 0.2126 * color.r + 0.7152 * color.g + 0.0722 * color.b;
            gpui::Rgba {
                r: v,
                g: v,
                b: v,
                a: color.a,
            }
        };
        let (color, partner) = {
            let (a, b) = palette::genre_color_pair(&name);
            if desaturated {
                (gray(a), gray(b))
            } else {
                (a, b)
            }
        };
        let paths = if face.is_card() {
            Vec::new()
        } else {
            self.art_paths(ix, cx)
        };
        let thumbs: Vec<Option<Arc<gpui::Image>>> = paths
            .iter()
            .map(|path| {
                match self
                    .state
                    .thumbs
                    .update(cx, |thumbs, cx| thumbs.get(path, cx))
                {
                    Thumb::Ready(image) => Some(image),
                    _ => None,
                }
            })
            .collect();
        // Round the images themselves: gpui content masks stay rectangular.
        // Mosaic quadrants round only their outer corner.
        let radius = side * (self.config.rounding / 200.);
        let tinted = matches!(face, TileFace::Tinted);
        let grayed = desaturated || tinted;
        // Quadrants by corner: 0 top-left through 3 bottom-right.
        let quarter = |image: Option<Arc<gpui::Image>>, corner: usize| {
            let round = |element: gpui::Img| match corner {
                0 => element.rounded_tl(radius),
                1 => element.rounded_tr(radius),
                2 => element.rounded_bl(radius),
                _ => element.rounded_br(radius),
            };
            match image {
                Some(image) => round(
                    img(image)
                        .size_full()
                        .overflow_hidden()
                        .object_fit(ObjectFit::Cover)
                        .grayscale(grayed),
                )
                .into_any_element(),
                None => div()
                    .size_full()
                    .bg(palette::bg_elevated())
                    .into_any_element(),
            }
        };
        // The card faces' body, and the tinted face's stand-in for a genre with
        // no covers. `base` is the stop the text and ink read contrast off.
        let seed = palette::genre_seed(&name);
        let card = |background: gpui::Background, base: gpui::Rgba| {
            let title = if name.is_empty() {
                rox_i18n::t!("filter-unknown")
            } else {
                SharedString::from(name.clone())
            };
            div()
                .size_full()
                .relative()
                .rounded(radius)
                .bg(background)
                .child(motif(seed, palette::text_on(base)))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            div()
                                .px(tokens::SPACE_SM)
                                .max_w_full()
                                .truncate()
                                .text_center()
                                .text_size(px((f32::from(side) * 0.12).clamp(13., 26.)))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette::text_on(base))
                                .child(title),
                        ),
                )
                .into_any_element()
        };
        let covers: Option<AnyElement> = if face.is_card() {
            None
        } else if thumbs.len() >= MOSAIC {
            let mut it = thumbs.into_iter();
            let (a, b, c, d) = (
                it.next().flatten(),
                it.next().flatten(),
                it.next().flatten(),
                it.next().flatten(),
            );
            Some(
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_row()
                            .min_h_0()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .child(quarter(a, 0)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .child(quarter(b, 1)),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_row()
                            .min_h_0()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .child(quarter(c, 2)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .child(quarter(d, 3)),
                            ),
                    )
                    .into_any_element(),
            )
        } else if let Some(image) = thumbs.into_iter().next().flatten() {
            Some(
                img(image)
                    .size_full()
                    .overflow_hidden()
                    .object_fit(ObjectFit::Cover)
                    .grayscale(grayed)
                    .rounded(radius)
                    .into_any_element(),
            )
        } else if tinted && !name.is_empty() {
            Some(card(color.into(), color))
        } else {
            None
        };
        let content: AnyElement = match (face, covers) {
            (TileFace::Color, _) => card(color.into(), color),
            // Angle off the seed, so neighbors sharing a hue family still tilt apart.
            (TileFace::Gradient, _) => card(
                linear_gradient(
                    ((seed >> 45) % 360) as f32,
                    linear_color_stop(color, 0.0),
                    linear_color_stop(partner, 1.0),
                ),
                color,
            ),
            (TileFace::Tinted, Some(covers)) => div()
                .size_full()
                .relative()
                .child(covers)
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(radius)
                        .bg(palette::alpha(color, 0x73)),
                )
                .into_any_element(),
            (_, Some(covers)) => covers,
            (_, None) => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    svg()
                        .path(icons::TAG)
                        .size(px(24.))
                        .text_color(palette::text_faint()),
                )
                .into_any_element(),
        };
        let labels = self.config.labels;
        let picked = self.selected.contains(&ix);
        let face_square = div()
            .w(side)
            .h(side)
            .relative()
            .overflow_hidden()
            .rounded(radius)
            .bg(palette::bg_elevated())
            .child(content)
            .when(!labels && self.hovered == Some(ix), |d| {
                d.child(self.label(ix))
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
                if this.hovered != target && (this.hovered == Some(ix) || *hovered) {
                    this.hovered = target;
                    this.dim_fading = true;
                    cx.notify();
                }
            }))
            // Actions run on release, not press: a press might be the
            // start of a drag-scroll, and one that traveled isn't a click.
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseUpEvent, window, cx| {
                    if this.flick.scrolled() {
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
            .child(face_square)
            .when(labels, |d| d.child(self.caption(ix, side, picked)))
            .into_any_element()
    }

    fn cell_labels(&self, ix: usize) -> (SharedString, SharedString) {
        let Some(cell) = self.cells.get(ix) else {
            return Default::default();
        };
        // Untagged reads as Unknown, while the pick it writes stays the real
        // empty string.
        let name = if cell.name.is_empty() {
            rox_i18n::t!("filter-unknown").to_string()
        } else {
            cell.name.clone()
        };
        let tally = if self.config.counts {
            rox_i18n::t!(
                "genre-grid-tally",
                albums = cell.albums as u64,
                tracks = cell.rows.len() as u64
            )
            .to_string()
        } else {
            String::new()
        };
        (SharedString::from(name), SharedString::from(tally))
    }

    fn label(&self, ix: usize) -> Div {
        let (name, tally) = self.cell_labels(ix);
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
                    .child(name),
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

    /// A fixed-height block, so tile height stays predictable for the virtual list.
    fn caption(&self, ix: usize, side: Pixels, picked: bool) -> Div {
        let (name, tally) = self.cell_labels(ix);
        let base = div()
            .w(side)
            .h(px(TILE_LABEL_H * self.caption_scale))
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
                .child(name),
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

    /// Solo or popped out there's no title bar to host the search, so it gets
    /// a toolbar row.
    fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .flex_none()
            .h(px(36.))
            .px(tokens::SPACE_SM)
            .flex()
            .flex_row()
            .items_center()
            .bg(palette::bg_toolbar())
            .border_b_1()
            .border_color(palette::border())
            .child(
                self.search
                    .update(cx, |search, cx| search.element(cx))
                    .flex_1(),
            )
    }

    /// Also where the painted extent reconciles with `cross`.
    fn lines(&mut self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<Div> {
        let axis = self.axis();
        let measured = self.scroll.base_handle().bounds().size.along(axis.invert());
        if measured > px(0.) && measured != self.cross {
            self.cross = measured;
            cx.notify();
        }
        let lanes = self.lanes();
        let side = self.tile_side();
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
        // Prefetch the covers just past both edges.
        if !self.config.face.is_card() {
            let above =
                (range.start * lanes).saturating_sub(PREFETCH_ROWS * lanes)..range.start * lanes;
            let below =
                range.end * lanes..((range.end + PREFETCH_ROWS) * lanes).min(self.cells.len());
            for ix in above.chain(below) {
                for path in self.art_paths(ix, cx) {
                    self.state.thumbs.update(cx, |thumbs, cx| {
                        thumbs.get(&path, cx);
                    });
                }
            }
        }
        lines
    }
}

impl PanelSettings for GenreGridPanel {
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
        &[("Layout", icons::ALIGN_LEFT)]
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
                "grid-vertical-layout",
                &[],
                toggle(
                    self.config.vertical,
                    |this: &mut Self, on, cx| {
                        this.set_orientation(on, cx);
                    },
                    cx,
                ),
            )
        }))
    }

    fn behavior_section(
        &mut self,
        q: &Query,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Section> {
        let picking = Section::new(
            q,
            icons::FUNNEL,
            rox_i18n::t!("wall-section-picking"),
            None,
            |rows| {
                rows.keyed(
                    "genre-grid-pick-filters",
                    &[],
                    toggle(
                        self.config.pick_filters,
                        |this: &mut Self, on, cx| {
                            this.config.pick_filters = on;
                            if on {
                                this.publish_picks(cx);
                            } else {
                                this.drop_genre_filter(cx);
                            }
                            this.rebuild(cx);
                        },
                        cx,
                    ),
                )
            },
        );

        let search = Section::new(
            q,
            icons::SEARCH,
            rox_i18n::t!("query-search"),
            None,
            |rows| {
                crate::query::shared_query::search_rows(
                    rows,
                    self.config.search,
                    |this: &mut Self, on, cx| {
                        this.config.search = on;
                        this.rebuild(cx);
                        this.refresh_title_bar(cx);
                    },
                    self.config.query_source,
                    |this: &mut Self, source, cx| this.pick_query_source(source, cx),
                    cx,
                )
            },
        );

        let tracking = Section::new(
            q,
            icons::LOCATE,
            rox_i18n::t!("tracking-title"),
            None,
            |rows| {
                panel::tracking_rows(
                    rows,
                    self.config.follow_playing,
                    rox_i18n::t!("genre-grid-follow-description"),
                    |this: &mut Self, on, cx| {
                        this.config.follow_playing = on;
                        if on {
                            this.follow_playing(cx);
                        }
                        cx.notify();
                    },
                    self.config.resume_playing,
                    rox_i18n::t!("genre-grid-resume-description"),
                    |this: &mut Self, on, cx| {
                        this.config.resume_playing = on;
                        cx.notify();
                    },
                    self.config.smooth_follow,
                    rox_i18n::t!("genre-grid-smooth-description"),
                    |this: &mut Self, on, cx| {
                        this.config.smooth_follow = on;
                        cx.notify();
                    },
                    cx,
                )
            },
        );

        let dimming = Section::new(
            q,
            icons::CONTRAST,
            rox_i18n::t!("grid-section-dimming"),
            None,
            |rows| {
                rows.keyed(
                    "genre-grid-dim-while-playing",
                    &[],
                    toggle(
                        self.config.dim_playing,
                        |this: &mut Self, on, cx| {
                            this.config.dim_playing = on;
                            this.dim_fading = true;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .when(self.config.dim_playing, |rows| {
                    rows.keyed(
                        "wall-dim-amount",
                        &[],
                        settings_ui::scalar(
                            &self.dim_scrub,
                            &self.value_edit,
                            self.config.dim,
                            settings_ui::span(0., TILE_DIM_MAX, "%").hard(),
                            |this: &mut Self, value, cx| {
                                this.config.dim = value;
                                this.dim_fading = true;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                })
                .keyed(
                    "genre-grid-desaturate",
                    &[],
                    toggle(
                        self.config.desaturate_playing,
                        |this: &mut Self, on, cx| {
                            this.config.desaturate_playing = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .when(
                    self.config.dim_playing || self.config.desaturate_playing,
                    |rows| {
                        rows.keyed(
                            "wall-dim-always",
                            &[],
                            toggle(
                                self.config.dim_always,
                                |this: &mut Self, on, cx| {
                                    this.config.dim_always = on;
                                    this.dim_fading = true;
                                    cx.notify();
                                },
                                cx,
                            ),
                        )
                    },
                )
            },
        );

        vec![picking, search, tracking, dimming]
    }

    fn appearance_section(
        &mut self,
        q: &Query,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Section> {
        let rounding = self.config.rounding;
        vec![Section::new(
            q,
            icons::LAYOUT_GRID,
            rox_i18n::t!("grid-section-tiles"),
            None,
            |rows| {
                rows.keyed(
                    "genre-grid-tile-face",
                    &[],
                    panel::choices_shared(
                        &[
                            (rox_i18n::t!("genre-face-mosaic"), TileFace::Mosaic),
                            (rox_i18n::t!("genre-face-tinted"), TileFace::Tinted),
                            (rox_i18n::t!("genre-face-gradient"), TileFace::Gradient),
                            (rox_i18n::t!("genre-face-color"), TileFace::Color),
                        ],
                        self.config.face,
                        |this: &mut Self, face, cx| {
                            this.config.face = face;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "genre-grid-show-names",
                    &[],
                    toggle(
                        self.config.labels,
                        |this: &mut Self, on, cx| {
                            this.config.labels = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .when(self.config.labels, |rows| {
                    rows.keyed(
                        "wall-name-alignment",
                        &[],
                        panel::icon_choices(
                            &[
                                (icons::ALIGN_LEFT, TitleAlign::Left),
                                (icons::ALIGN_CENTER, TitleAlign::Center),
                                (icons::ALIGN_RIGHT, TitleAlign::Right),
                            ],
                            self.config.label_align,
                            |this: &mut Self, align, cx| {
                                this.config.label_align = align;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                })
                .keyed(
                    "wall-show-counts",
                    &[],
                    toggle(
                        self.config.counts,
                        |this: &mut Self, on, cx| {
                            this.config.counts = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "grid-letter-rail",
                    &[],
                    toggle(
                        self.config.letters,
                        |this: &mut Self, on, cx| {
                            this.config.letters = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .when(self.config.letters, |rows| {
                    let side_icons: &'static [(&'static str, LetterSide)] =
                        if self.axis() == Axis::Horizontal {
                            &[
                                (icons::PANEL_TOP, LetterSide::Start),
                                (icons::PANEL_BOTTOM, LetterSide::End),
                            ]
                        } else {
                            &[
                                (icons::PANEL_LEFT, LetterSide::Start),
                                (icons::PANEL_RIGHT, LetterSide::End),
                            ]
                        };
                    rows.keyed(
                        "letter-rail-compact",
                        &[],
                        toggle(
                            self.config.letters_compact,
                            |this: &mut Self, on, cx| {
                                this.config.letters_compact = on;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                    .keyed(
                        "letter-rail-side",
                        &[],
                        panel::icon_choices(
                            side_icons,
                            self.config.letters_side,
                            |this: &mut Self, side, cx| {
                                this.config.letters_side = side;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                })
                .keyed(
                    "wall-tile-size",
                    &[],
                    settings_ui::scalar(
                        &self.tile_scrub,
                        &self.value_edit,
                        self.config.tile,
                        settings_ui::span(TILE_MIN, TILE_MAX, " px"),
                        |this: &mut Self, value, cx| {
                            this.config.tile = value;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "wall-gap",
                    &[],
                    settings_ui::scalar(
                        &self.gap_scrub,
                        &self.value_edit,
                        self.config.gap,
                        settings_ui::span(0., TILE_GAP_MAX, " px"),
                        |this: &mut Self, value, cx| {
                            this.config.gap = value;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "wall-rounding",
                    &[],
                    settings_ui::scalar(
                        &self.rounding_scrub,
                        &self.value_edit,
                        rounding,
                        settings_ui::span(0., TILE_ROUNDING_MAX, "%").hard(),
                        |this: &mut Self, value, cx| {
                            this.config.rounding = value;
                            cx.notify();
                        },
                        cx,
                    ),
                )
            },
        )]
    }
}

impl EventEmitter<PanelEvent> for GenreGridPanel {}

impl Focusable for GenreGridPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl QueryFilter for GenreGridPanel {
    fn shared_query(&self) -> &Entity<crate::query::shared_query::SharedQuery> {
        &self.state.query
    }
    fn query_box(&self) -> &Entity<SearchBox> {
        &self.search
    }
    fn query_source(&self) -> QuerySource {
        self.config.query_source
    }
    fn set_query_source_value(&mut self, source: QuerySource) {
        self.config.query_source = source;
    }
    fn local_query(&self) -> String {
        self.config.query.clone()
    }
    fn set_local_query(&mut self, query: String) {
        self.config.query = query;
    }
    fn query_box_shown(&self) -> bool {
        self.config.search
    }
    fn set_query_box_shown(&mut self, shown: bool) {
        self.config.search = shown;
    }
    fn rebuild_query_view(&mut self, cx: &mut Context<Self>) {
        self.rebuild(cx);
    }
    fn set_query_resync(&mut self, pending: bool) {
        self.resync_box = pending;
    }
    fn selection(&self) -> &Entity<crate::selection::Selection> {
        &self.state.selection
    }
    fn selection_ids(&self) -> &[i64] {
        &self.selection_ids
    }
    fn set_selection_ids(&mut self, ids: Vec<i64>) {
        self.selection_ids = ids;
    }
    fn after_query_change(&mut self, cx: &mut Context<Self>) {
        self.refresh_title_bar(cx);
    }
}

impl Panel for GenreGridPanel {
    fn panel_name(&self) -> &'static str {
        "genre grid"
    }

    rox_panel_api::opens_settings!();

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        panel::title_text(
            self.config.chrome.title.as_deref(),
            rox_i18n::t!("panel-title-genres"),
        )
    }

    fn tab_name(&self, _cx: &App) -> Option<SharedString> {
        self.config.chrome.title.clone().map(SharedString::from)
    }

    fn title_suffix(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        if !self.config.search {
            return None;
        }
        Some(
            self.search
                .update(cx, |search, cx| search.element(cx))
                .w(px(180.)),
        )
    }

    fn locked(&self, _cx: &App) -> bool {
        self.config.chrome.locked
    }

    fn inner_padding(&self, _cx: &App) -> bool {
        false
    }

    /// The wall serves its own context menus over the whole body.
    fn content_context_menu(&self, _cx: &App) -> bool {
        true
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

    fn max_size(&self, cx: &App) -> gpui::Size<Pixels> {
        crate::panel::chrome_max_size(&self.config.chrome, self.min_size(cx))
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
        let follow = self.config.follow_playing;
        let picked = !self.selected.is_empty();
        let menu = menu
            .check_side(Side::Right)
            .item(
                PopupMenuItem::new(rox_i18n::t!("genre-grid-clear-picked"))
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
            for face in [
                TileFace::Mosaic,
                TileFace::Tinted,
                TileFace::Gradient,
                TileFace::Color,
            ] {
                submenu = submenu.item(panel::check_row(
                    face.label(),
                    None,
                    move |this: &Self| this.config.face == face,
                    move |this, cx| {
                        this.config.face = face;
                        cx.notify();
                    },
                    &panel,
                ));
            }
            submenu
        });
        let menu = menu.item(PopupMenuItem::submenu(
            rox_i18n::t!("genre-grid-tile-face"),
            submenu,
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
                this.refresh_title_bar(cx);
            },
            window,
            cx,
        );
        let menu =
            panel_settings::rename_item(menu, &cx.entity(), self.tab_panel.clone(), window, cx);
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
                GenreGridPanel::new(state, config, window, cx)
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

impl Render for GenreGridPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = self.config.chrome.clone();
        panel::themed(&chrome, || self.body(window, cx))
    }
}

impl GenreGridPanel {
    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.resync_box {
            self.resync_box = false;
            self.sync_query_box(window, cx);
        }

        // The caption text is rem sized, so its px block has to grow with it.
        self.caption_scale = palette::row_scale();
        let axis = self.axis();
        let lanes = self.lanes();
        let line_count = self.cells.len().div_ceil(lanes);
        let side = self.tile_side();

        let dt = self.last_tick.elapsed().as_secs_f32().min(0.05);
        self.last_tick = Instant::now();
        if let Some(d) = self.flick.coast(dt) {
            let base = self.scroll.base_handle().clone();
            let offset = base.offset().apply_along(axis, |v| v + px(d));
            base.set_offset(offset);
            window.request_animation_frame();
        }
        if let Some(line) = self.glide_to {
            let handle = self.scroll.base_handle().clone();
            let arrived = match panel::glide_target_axis(&handle, axis, line, line_count) {
                Some(target) if self.config.smooth_follow => {
                    !panel::glide_step_axis(&handle, axis, target, dt)
                }
                Some(target) => panel::glide_snap_axis(&handle, axis, target),
                None => false,
            };
            if arrived {
                self.glide_to = None;
            } else {
                window.request_animation_frame();
            }
        }
        if let Some(cell) = self.restore
            && self.glide_to.is_none()
            && !self.cells.is_empty()
            && self.cross > px(0.)
        {
            let line = (cell / lanes).min(line_count.saturating_sub(1));
            self.scroll.scroll_to_item(line, ScrollStrategy::Top);
            self.restore = None;
        }
        // Gated so a settled wall skips the scan on idle renders.
        if self.dim_fading {
            let step = 1.0 - (0.08_f32).powf(dt * 10.0);
            let mut dimming = false;
            for ix in 0..self.cells.len() {
                if let Some(current) = self.cells[ix].dim {
                    let target = self.dim_target(ix);
                    let diff = target - current;
                    self.cells[ix].dim = Some(if diff.abs() < 0.005 {
                        target
                    } else {
                        dimming = true;
                        current + diff * step
                    });
                }
            }
            self.dim_fading = dimming;
            if dimming {
                window.request_animation_frame();
            }
        }

        let headerless = self
            .tab_panel
            .as_ref()
            .and_then(|tabs| tabs.upgrade())
            .is_none_or(|tabs| tabs.read(cx).panels_count() < 2);
        let root = div()
            .flex()
            .flex_col()
            .size_full()
            .bg(palette::bg_root())
            .track_focus(&self.focus)
            // Bindings win over key listeners, so a workspace-bound key never
            // reaches on_panel_key unless a context scopes it out. PanelNav takes
            // back left and right from seek; the type-ahead pair takes back space
            // while the phrase absorbs keystrokes, and tab while there's a phrase.
            .key_context(panel::panel_nav_context(
                &self.type_ahead,
                self.type_ahead_at,
            ))
            // Any press ends the phrase. Capture phase, so rows and tiles that
            // stop the press can't hide it.
            .capture_any_mouse_down(cx.listener(|this, _, _, cx| {
                this.clear_type_ahead(cx);
            }))
            .on_action(cx.listener(|this, _: &TypeAheadNext, _, cx| this.type_step(false, cx)))
            .on_action(cx.listener(|this, _: &TypeAheadPrev, _, cx| this.type_step(true, cx)))
            .on_action(cx.listener(|this, _: &JumpToPlaying, _, cx| this.jump_to_playing(cx)))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.focus.is_focused(window) {
                    this.on_panel_key(event, cx);
                }
            }))
            .when(headerless && self.config.search, |d| {
                d.child(self.toolbar(cx))
            });
        let busy = self.state.library.read(cx).busy().is_some();
        let catalog_empty = self
            .state
            .library
            .read(cx)
            .projection()
            .is_some_and(|p| p.is_empty());
        let content: AnyElement = if catalog_empty && !busy {
            div()
                .id("genre-grid-empty")
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(tokens::SPACE_SM)
                .p(tokens::SPACE_MD)
                .text_center()
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    crate::catalog::browse(&this.state.library, cx);
                }))
                .child(div().text_lg().child(rox_i18n::t!("library-empty-title")))
                .child(
                    div()
                        .text_color(palette::text_muted())
                        .child(rox_i18n::t!("library-empty-note")),
                )
                .into_any_element()
        } else if self.cells.is_empty() {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .p(tokens::SPACE_MD)
                .text_center()
                .text_color(palette::text_muted())
                .child(
                    if self.effective_query(cx).is_empty() && self.browse_filter(cx).is_empty() {
                        rox_i18n::t!("grid-library-empty")
                    } else {
                        rox_i18n::t!("picker-no-matches")
                    },
                )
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
                    v_virtual_list(entity, "genre-grid", item_sizes, |this, range, _, cx| {
                        this.lines(range, cx)
                    })
                }
                Axis::Horizontal => {
                    h_virtual_list(entity, "genre-grid", item_sizes, |this, range, _, cx| {
                        this.lines(range, cx)
                    })
                }
            }
            .track_scroll(&self.scroll)
            .gap(px(self.config.gap))
            .size_full();
            let scrollbar = match axis {
                Axis::Vertical => Scrollbar::vertical(&self.scroll),
                Axis::Horizontal => Scrollbar::horizontal(&self.scroll),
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
                        this.glide_to = None;
                        this.restore = None;
                        this.letter_hold = None;
                        this.flick.begin(event.position.along(axis));
                        this.touch_resume(cx);
                        cx.notify();
                    }),
                )
                .on_scroll_wheel(cx.listener(|this, _: &ScrollWheelEvent, _, cx| {
                    this.letter_hold = None;
                    this.touch_resume(cx);
                }))
                // A plain wheel only sends y; map it onto the horizontal scroll.
                .when(axis == Axis::Horizontal, |d| {
                    d.on_scroll_wheel(cx.listener(|this, event: &ScrollWheelEvent, window, cx| {
                        let delta = event.delta.pixel_delta(window.line_height());
                        if delta.x != px(0.) || delta.y == px(0.) {
                            return;
                        }
                        this.glide_to = None;
                        this.restore = None;
                        this.letter_hold = None;
                        let base = this.scroll.base_handle().clone();
                        let offset = base.offset().apply_along(Axis::Horizontal, |x| x + delta.y);
                        base.set_offset(offset);
                        cx.notify();
                    }))
                })
                .child(list)
                .child(
                    canvas(|_, _, _| (), {
                        let flick = self.flick.clone();
                        let scroll = self.scroll.clone();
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
                .child(div().absolute().inset_0().child(scrollbar))
                .children(panel::type_ahead_overlay(
                    &self.type_ahead,
                    self.type_ahead_at,
                ))
                // Keyed off the hovered tile since the builder gets no position.
                // A click outside the picks repicks that tile first.
                .context_menu({
                    let weak = cx.entity().downgrade();
                    move |menu, window, cx| {
                        let Some(this) = weak.upgrade() else {
                            return menu;
                        };
                        let Some(ix) = this.read(cx).hovered else {
                            return this
                                .update(cx, |this, cx| this.dropdown_menu(menu, window, cx));
                        };
                        let ixs = this.update(cx, |this, cx| {
                            if !this.selected.contains(&ix) {
                                this.selected = HashSet::from([ix]);
                                this.anchor = Some(ix);
                                this.publish(cx);
                                cx.notify();
                            }
                            let mut ixs: Vec<usize> = this.selected.iter().copied().collect();
                            ixs.sort_unstable();
                            ixs
                        });
                        let label = if ixs.len() > 1 {
                            rox_i18n::t!("genre-grid-play-genres", count = ixs.len() as u64)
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
                        // The maintenance rows' facts, gathered before the
                        // play closure takes the pick list.
                        let hovered_name = this
                            .read(cx)
                            .cells
                            .get(ix)
                            .map(|cell| cell.name.clone())
                            .unwrap_or_default();
                        let sources: Vec<String> = ixs
                            .iter()
                            .filter(|&&picked| picked != ix)
                            .filter_map(|&picked| {
                                this.read(cx)
                                    .cells
                                    .get(picked)
                                    .map(|cell| cell.name.clone())
                            })
                            .filter(|name| !name.is_empty())
                            .collect();
                        let folded = if hovered_name.is_empty() {
                            Vec::new()
                        } else {
                            this.read(cx)
                                .state
                                .library
                                .read(cx)
                                .genre_aliases_into(&hovered_name)
                        };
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
                        // Merge the other picks into the right-clicked genre, or
                        // take a merge apart. Library opinions only; the files
                        // keep their tags.
                        let can_merge = !hovered_name.is_empty() && !sources.is_empty();
                        let mut menu = if can_merge || !folded.is_empty() {
                            menu.separator()
                        } else {
                            menu
                        };
                        if can_merge {
                            let library = this.read(cx).state.library.clone();
                            let target = hovered_name.clone();
                            let label = if sources.len() == 1 {
                                rox_i18n::t!(
                                    "genre-grid-merge-one",
                                    source = sources[0].clone(),
                                    target = target.clone()
                                )
                                .to_string()
                            } else {
                                rox_i18n::t!(
                                    "genre-grid-merge-many",
                                    count = sources.len() as u64,
                                    target = target.clone()
                                )
                                .to_string()
                            };
                            menu = menu.item(
                                PopupMenuItem::new(label)
                                    .icon(Icon::default().path(icons::TAG))
                                    .on_click(move |_, _, cx| {
                                        library.update(cx, |library, cx| {
                                            library.merge_genres(&sources, &target, cx)
                                        });
                                    }),
                            );
                        }
                        if !folded.is_empty() {
                            let library = this.read(cx).state.library.clone();
                            let target = hovered_name.clone();
                            let label =
                                rox_i18n::t!("genre-grid-unmerge", count = folded.len() as u64)
                                    .to_string();
                            menu = menu.item(
                                PopupMenuItem::new(label)
                                    .icon(Icon::default().path(icons::CLOSE))
                                    .on_click(move |_, _, cx| {
                                        library.update(cx, |library, cx| {
                                            library.unmerge_genre(&target, cx)
                                        });
                                    }),
                            );
                        }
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
            .when_some(self.error.clone(), |d, error| {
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

    #[test]
    fn builtin_presets_round_trip_through_the_dump() {
        let presets = builtin_presets();
        let keys: HashSet<&str> = presets.iter().map(|(key, _)| *key).collect();
        assert_eq!(keys.len(), presets.len(), "preset keys must be unique");

        for (key, config) in presets {
            let info = rox_dock::PanelInfo::panel(serde_json::to_value(&config).unwrap());
            let back: GenreGridConfig = panel::config_from_info(&info);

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
            assert_eq!(back.pick_filters, config.pick_filters, "{key}");
            assert!(back.label_align == config.label_align, "{key}");
            assert!(back.face == config.face, "{key}");
            assert!(back.chrome.title.is_none(), "{key}");
        }
    }
}
