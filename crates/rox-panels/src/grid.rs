//! The album grid panel: the catalog as a wall of square cover tiles in the
//! library's canonical order, the lanes splitting the panel's cross extent
//! evenly. Scrolls vertically by default, horizontally by a setting. Lines
//! virtualize through a virtual_list, so a huge library costs only the tiles
//! on screen.
//! Deliberately not the library's table: per the workspace rule, browsing
//! surfaces are panels of their own, never library view modes.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    Along, AnyElement, App, Axis, Context, Div, Entity, EventEmitter, FocusHandle, Focusable,
    KeyDownEvent, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, ObjectFit, Pixels,
    ScrollStrategy, ScrollWheelEvent, SharedString, Size, Subscription, WeakEntity, Window, canvas,
    div, img, prelude::*, px, size, svg,
};
use gpui_component::button::Button;
use gpui_component::menu::{ContextMenuExt, PopupMenu, PopupMenuItem};
use gpui_component::scroll::Scrollbar;
use gpui_component::{Icon, Side, VirtualListScrollHandle, h_virtual_list, v_virtual_list};
use rox_core::QUEUE_CAP;
use rox_dock::{Panel, PanelEvent, TabPanel};
use rox_library::cue::TrackKey;
use rox_library::projection::{Projection, QUERY_FIELDS, QueryField};
use rox_library::sort::natural_cmp;
use rox_panel_api::actions::{JumpToPlaying, TypeAheadNext, TypeAheadPrev};
use rox_panel_kit::config::{default_true, is_zero};
use rox_panel_kit::wall::{TILE_DIM_MAX, WallLayout, default_dim};
use serde::{Deserialize, Serialize};

use crate::assets::icons;
use crate::catalog::LibraryEvent;
use crate::design::{palette, tokens};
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

/// The tile size knob's range, in px. The top is the stored thumbnail's long
/// side, so scrubbing never upscales past what the store keeps.
const TILE_MIN: f32 = 96.;
const TILE_MAX: f32 = 256.;

/// The tile rounding knob's ceiling, in percent of circular.
const TILE_ROUNDING_MAX: f32 = 100.;

/// The tile gap knob's ceiling, the panel frame sliders' scale.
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

/// Which edge the letter rail's gutter hangs on: Start is top or left, End is
/// bottom or right.
#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LetterSide {
    Start,
    #[default]
    End,
}

/// Tile order. Every sort but Artist breaks ties by canonical artist order, so
/// equal keys never shuffle.
#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GridSort {
    #[default]
    Artist,
    Album,
    /// Oldest first, the unknown years at the end.
    Year,
    /// Newest arrival first, by the album's most recently added track.
    Added,
    /// Most played first, the album's tracks summed.
    Plays,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct GridConfig {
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
    pub sort: GridSort,
    /// The letter index rail. Only shows under the artist and album sorts.
    #[serde(default)]
    pub letters: bool,
    /// Keep the rail to one scrolling line instead of wrapping.
    #[serde(default)]
    pub letters_compact: bool,
    #[serde(default)]
    pub letters_side: LetterSide,
    /// The preferred tile edge in px. The strip picks inside
    /// [`TILE_MIN`]..[`TILE_MAX`]; a typed size can go past the top.
    #[serde(default = "default_tile")]
    pub tile: f32,
    #[serde(default)]
    pub follow_playing: bool,
    /// Slide back to the playing album once the wall sits idle.
    #[serde(default)]
    pub resume_playing: bool,
    /// Glide there instead of jumping.
    #[serde(default)]
    pub smooth_follow: bool,
    /// Fade every cover but the playing album's while a track plays.
    #[serde(default)]
    pub dim_playing: bool,
    /// Drain every cover but the playing album's to grayscale while a track plays.
    #[serde(default)]
    pub desaturate_playing: bool,
    /// Keep the dim and desaturate effects on even when nothing plays.
    #[serde(default)]
    pub dim_always: bool,
    /// How far the dimmed covers fade, in percent of fully hidden.
    #[serde(default = "default_dim")]
    pub dim: f32,
    /// Corner rounding, in percent of circular.
    #[serde(default)]
    pub rounding: f32,
    /// Space between tiles, in px.
    #[serde(default)]
    pub gap: f32,
    /// Show the caption under every cover, not only on hover.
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
    pub label_last_played: bool,
    #[serde(default)]
    pub label_duration: bool,
    #[serde(default)]
    pub label_tracks: bool,
    /// The top-left album at save time. A cell index, so it survives a tile
    /// size or width change.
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
            sort: GridSort::default(),
            letters: false,
            letters_compact: false,
            letters_side: LetterSide::default(),
            tile: default_tile(),
            follow_playing: false,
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
            label_last_played: false,
            label_duration: false,
            label_tracks: false,
            scroll: 0,
        }
    }
}

/// The presets every Album Grid panel can take, keyed by their i18n name.
/// Chrome stays default: a built-in carries no title, theme or shader.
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
                sort: GridSort::Added,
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
    is_last_played: bool,
}

const METADATA_FIELDS: &[MetadataField] = &[
    MetadataField {
        key: "head-piece-artist",
        get: |c| c.label_artist,
        set: |c, v| c.label_artist = v,
        is_last_played: false,
    },
    MetadataField {
        key: "head-piece-genre",
        get: |c| c.label_genre,
        set: |c, v| c.label_genre = v,
        is_last_played: false,
    },
    MetadataField {
        key: "head-piece-year",
        get: |c| c.label_year,
        set: |c, v| c.label_year = v,
        is_last_played: false,
    },
    MetadataField {
        key: "smart-playlist-sort-added",
        get: |c| c.label_added,
        set: |c, v| c.label_added = v,
        is_last_played: false,
    },
    MetadataField {
        key: "metadata-field-last-played",
        get: |c| c.label_last_played,
        set: |c, v| c.label_last_played = v,
        is_last_played: true,
    },
    MetadataField {
        key: "head-piece-time",
        get: |c| c.label_duration,
        set: |c, v| c.label_duration = v,
        is_last_played: false,
    },
    MetadataField {
        key: "head-piece-tracks",
        get: |c| c.label_tracks,
        set: |c, v| c.label_tracks = v,
        is_last_played: false,
    },
];

/// One album's run in the current view. `art` is the first track's path once
/// a paint resolved it; the inner None is a track the store no longer knows.
struct Cell {
    start: usize,
    len: u32,
    art: Option<Option<PathBuf>>,
    /// The eased opacity under the dim mode. None until first paint, which
    /// starts at the target, so a tile scrolled into a dimmed wall arrives dimmed.
    dim: Option<f32>,
}

/// The tile whose run holds a view position. A scan, not a binary search on
/// `start`: every sort but Artist reorders the tiles away from view order.
fn cell_at(cells: &[Cell], view_ix: usize) -> Option<usize> {
    cells
        .iter()
        .position(|cell| (cell.start..cell.start + cell.len as usize).contains(&view_ix))
}

/// A tile's caption. The `_reading` fields are sort names drawn after each.
#[derive(Default)]
struct TileLabels {
    album: SharedString,
    album_reading: SharedString,
    artist: SharedString,
    artist_reading: SharedString,
    genre: SharedString,
    year: u16,
    added: i64,
    last_played: Option<i64>,
    duration_ms: u64,
    tracks: u32,
}

/// Columns to assume before the first paint has measured a width.
const FALLBACK_COLS: usize = 4;

/// Rows of covers asked for past each viewport edge, so a scroll reveals loaded tiles.
const PREFETCH_ROWS: usize = 2;

pub struct GridPanel {
    state: AppState,
    config: GridConfig,
    /// Canonical order while the query is empty, otherwise the hits re-ordered
    /// canonically so an album's tracks stay one contiguous run.
    view: Arc<Vec<u32>>,
    cells: Vec<Cell>,
    /// Each initial under the active sort and its first cell. Empty under the
    /// year, added, and plays sorts.
    letters: Vec<(SharedString, usize)>,
    search: Entity<SearchBox>,
    selected: HashSet<usize>,
    /// Where a shift-extend grows from: the last plain or toggle click.
    anchor: Option<usize>,
    /// The tile the arrow keys move and a shift-extend runs to. A click sets it too.
    cursor: Option<usize>,
    hovered: Option<usize>,
    /// The cross extent last laid out for. The dock caches panels, so a resize
    /// repaints without re-rendering; the list closure notifies on drift.
    cross: Pixels,
    /// The font scale the captions last laid out at, caught in `body` where the
    /// panel's own scale is in scope, so the event paths share its pitch.
    caption_scale: f32,
    scroll: VirtualListScrollHandle,
    /// Drag-to-scroll. A drag past its dead zone swallows the tile click.
    flick: FlickState,
    glide_to: Option<usize>,
    /// The saved top-left cell, applied once in `body` when the wall has albums
    /// and a measured width. A user drag clears it.
    restore: Option<usize>,
    /// The just-clicked rail letter, held until a scroll or another jump.
    /// `first_cell` alone can name the letter above when the target is too
    /// short to reach the viewport top.
    letter_hold: Option<usize>,
    last_tick: Instant,
    resume_idle: ResumeIdle,
    playing_key: Option<TrackKey>,
    /// Kept fresh by `sync_playing` and `rebuild` so per-frame dimming never rescans.
    playing_ix: Option<usize>,
    playing: bool,
    /// A dim fade is in flight. Cleared once every tile settles, so idle
    /// renders skip the per-frame cell scan.
    dim_fading: bool,
    tile_scrub: ScrubState,
    rounding_scrub: ScrubState,
    gap_scrub: ScrubState,
    dim_scrub: ScrubState,
    value_edit: panel::ValueEdit,
    error: Option<SharedString>,
    /// A pending box reset, applied on the next render where a window exists.
    resync_box: bool,
    /// The tracks pinned while following the selection. Runtime only.
    selection_ids: Vec<i64>,
    /// The type-ahead phrase and its last keystroke, so a quick run of keys
    /// grows one phrase instead of restarting.
    type_ahead: String,
    type_ahead_at: Option<Instant>,
    focus: FocusHandle,
    tab_panel: Option<WeakEntity<TabPanel>>,
    /// Latest listen per track id, loaded outside the paint path while the
    /// last-played label is on.
    last_played: Option<HashMap<i64, i64>>,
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

impl GridPanel {
    pub fn new(
        state: AppState,
        config: GridConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let _library_changed = cx.subscribe(
            &state.library,
            |this: &mut Self, _, event: &LibraryEvent, cx| {
                match event {
                    LibraryEvent::Updated => {
                        if this.config.labels && this.config.label_last_played {
                            this.warm_last_played(cx);
                        } else {
                            this.last_played = None;
                        }
                        let was = this.playing_ix;
                        this.rebuild(cx);
                        // The catalog loads after a restored track starts, so the launch's
                        // follow waits for this first rebuild. One that leaves the playing
                        // tile in place doesn't re-follow, so an add can't yank the view.
                        if this.config.follow_playing && this.playing_ix != was {
                            this.follow_playing(cx);
                        }
                    }
                    LibraryEvent::Played if this.config.labels && this.config.label_last_played => {
                        this.warm_last_played(cx);
                        cx.notify();
                    }
                    // Plays move the order and labels but not the album runs:
                    // re-sort in place and keep the picks, which `rebuild` clears.
                    LibraryEvent::PlaysReloaded => {
                        if this.config.labels && this.config.label_last_played {
                            this.warm_last_played(cx);
                        }
                        if this.config.sort == GridSort::Plays {
                            this.resort_keeping_picks(cx);
                        }
                        cx.notify();
                    }
                    _ => {}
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
        // Follow-playing owns the launch position, so it skips the saved scroll.
        let restore = (!config.follow_playing && config.scroll > 0).then_some(config.scroll);
        let focus = cx.focus_handle().tab_stop(true);
        let panel = cx.weak_entity();
        let _type_ahead_blur = window.on_focus_out(&focus, cx, move |_, _, cx| {
            panel
                .update(cx, |this: &mut GridPanel, cx| {
                    this.clear_type_ahead(cx);
                })
                .ok();
        });
        let mut this = GridPanel {
            state,
            config,
            view: Arc::new(Vec::new()),
            cells: Vec::new(),
            letters: Vec::new(),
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
            letter_hold: None,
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
            last_played: None,
            _library_changed,
            _thumbs_changed,
            _search_events,
            _query_changed,
            _selection_changed,
            _jumps,
            _player_changed,
            _type_ahead_blur,
        };
        if this.config.labels && this.config.label_last_played {
            this.warm_last_played(cx);
        }
        this.rebuild(cx);
        // A duplicate opens with a track already playing.
        this.sync_playing(cx);
        this
    }

    /// Cheap on purpose: the player notifies this observer every pump.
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

    fn playing_cell(&self, cx: &App) -> Option<usize> {
        let key = self.playing_key.as_ref()?;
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
        let Some(cell_ix) = self.playing_ix else {
            return;
        };
        self.letter_hold = None;
        // Both modes step toward the line in `body`. Its offset can still be
        // settling on launch, so even the jump re-pins until the target holds.
        self.glide_to = Some(cell_ix / self.lanes());
        cx.notify();
    }

    /// Unlike the automatic follow, the menu's jump also selects the album.
    fn jump_to_playing(&mut self, cx: &mut Context<Self>) {
        let Some(cell_ix) = self.playing_ix else {
            return;
        };
        self.selected = HashSet::from([cell_ix]);
        self.anchor = Some(cell_ix);
        self.cursor = Some(cell_ix);
        self.publish_selection(cx);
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

    /// Lanes and tile edge key off the cross extent, so drop the measured one
    /// for the next paint to re-measure.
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

    /// Search hits come back in row order, so they filter the canonical order;
    /// iterated directly they'd split an album into duplicate tiles. Runs break
    /// on the album artist so a compilation stays one tile.
    fn rebuild(&mut self, cx: &mut Context<Self>) {
        self.cells.clear();
        self.selected.clear();
        self.anchor = None;
        self.cursor = None;
        self.hovered = None;
        self.view = {
            let query = self.effective_query(cx);
            let filter = self.effective_filter(cx);
            let library = self.state.library.read(cx);
            match library.projection() {
                Some(projection) => {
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
                }
                None => Arc::new(Vec::new()),
            }
        };
        if let Some(projection) = self.state.library.read(cx).projection() {
            let mut last = None;
            for (i, &row) in self.view.iter().enumerate() {
                let key = (
                    projection.album_artist[row as usize],
                    projection.album[row as usize],
                );
                if last != Some(key) {
                    self.cells.push(Cell {
                        start: i,
                        len: 0,
                        art: None,
                        dim: None,
                    });
                    last = Some(key);
                }
                self.cells.last_mut().unwrap().len += 1;
            }
        }
        self.sort_cells(cx);
        // Only the artist and album sorts order by folded name, so only they
        // have grouped initials to index.
        self.letters.clear();
        if let Some(projection) = self.state.library.read(cx).projection() {
            let table = match self.config.sort {
                GridSort::Artist => Some((&projection.album_artist, &projection.album_artists)),
                GridSort::Album => Some((&projection.album, &projection.albums)),
                GridSort::Year | GridSort::Added | GridSort::Plays => None,
            };
            if let Some((column, table)) = table {
                for (ix, cell) in self.cells.iter().enumerate() {
                    let row = self.view[cell.start] as usize;
                    // The same key the ordering runs on, so a sort-tagged
                    // name lands under the letter the rail names.
                    let name = table.sort_key(column[row] as usize);
                    let letter = panel::letter_initial(name);
                    if self.letters.last().map(|(l, _)| l.as_ref()) != Some(letter.as_str()) {
                        self.letters.push((SharedString::from(letter), ix));
                    }
                }
            }
        }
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

    /// Reorder the tiles, not the view's runs, so an album never splits.
    /// Stable sorts, so ties keep canonical order.
    fn sort_cells(&mut self, cx: &App) {
        if self.config.sort == GridSort::Artist || self.cells.is_empty() {
            return;
        }
        let library = self.state.library.read(cx);
        let Some(projection) = library.projection() else {
            return;
        };
        let first = |cell: &Cell| self.view[cell.start] as usize;
        match self.config.sort {
            GridSort::Artist => {}
            GridSort::Album => {
                // The interner's pre-lowered names, so no per-comparison allocation.
                let lower = &projection.albums.lower;
                self.cells.sort_by(|a, b| {
                    let name = |cell: &Cell| {
                        lower
                            .get(projection.album[self.view[cell.start] as usize] as usize)
                            .map(String::as_str)
                            .unwrap_or("")
                    };
                    natural_cmp(name(a), name(b))
                });
            }
            GridSort::Year => {
                self.cells.sort_by_key(|cell| {
                    let year = projection.year[first(cell)];
                    (year == 0, year)
                });
            }
            GridSort::Added => {
                // The album's newest track stamps the album, so a fresh
                // rip surfaces even when older tracks share the tag.
                self.cells.sort_by_key(|cell| {
                    let rows = &self.view[cell.start..cell.start + cell.len as usize];
                    let added = rows
                        .iter()
                        .map(|&row| projection.added[row as usize])
                        .max()
                        .unwrap_or(0);
                    std::cmp::Reverse(added)
                });
            }
            GridSort::Plays => {
                self.cells.sort_by_key(|cell| {
                    let rows = &self.view[cell.start..cell.start + cell.len as usize];
                    let plays: u64 = rows
                        .iter()
                        .map(|&row| {
                            projection.plays[row as usize]
                                .load(std::sync::atomic::Ordering::Relaxed)
                                as u64
                        })
                        .sum();
                    std::cmp::Reverse(plays)
                });
            }
        }
    }

    /// Re-sort the built tiles and carry the picks across. Only tiles move, so
    /// a cell's `start` is a stable identity to map the old indices through.
    fn resort_keeping_picks(&mut self, cx: &mut Context<Self>) {
        let start_of = |cells: &[Cell], ix: usize| cells.get(ix).map(|c| c.start);
        let selected: Vec<usize> = self
            .selected
            .iter()
            .filter_map(|&ix| start_of(&self.cells, ix))
            .collect();
        let anchor = self.anchor.and_then(|ix| start_of(&self.cells, ix));
        let cursor = self.cursor.and_then(|ix| start_of(&self.cells, ix));
        let hovered = self.hovered.and_then(|ix| start_of(&self.cells, ix));
        let playing = self.playing_ix.and_then(|ix| start_of(&self.cells, ix));

        self.sort_cells(cx);

        // One map rather than a scan per pick, which goes quadratic on select-all.
        let by_start: HashMap<usize, usize> = self
            .cells
            .iter()
            .enumerate()
            .map(|(ix, cell)| (cell.start, ix))
            .collect();
        self.selected = selected
            .iter()
            .filter_map(|start| by_start.get(start).copied())
            .collect();
        self.anchor = anchor.and_then(|start| by_start.get(&start).copied());
        self.cursor = cursor.and_then(|start| by_start.get(&start).copied());
        self.hovered = hovered.and_then(|start| by_start.get(&start).copied());
        self.playing_ix = playing.and_then(|start| by_start.get(&start).copied());
    }

    fn set_sort(&mut self, sort: GridSort, cx: &mut Context<Self>) {
        if self.config.sort == sort {
            return;
        }
        self.config.sort = sort;
        self.glide_to = None;
        self.restore = None;
        self.rebuild(cx);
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
                self.refresh_title_bar(cx);
            }
            // Escape on an empty query leaves the box, which hands the
            // playback keys back to the workspace.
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
        self.view[cell.start..]
            .iter()
            .take((cell.len as usize).min(QUEUE_CAP))
            .map(|&row| projection.db_id[row as usize])
            .collect()
    }

    /// A tile's first track's artist, the grid's stand-in for the album's shelf.
    fn cell_artist(&self, ix: usize, cx: &App) -> Option<String> {
        let cell = self.cells.get(ix)?;
        let row = *self.view.get(cell.start)?;
        let library = self.state.library.read(cx);
        let projection = library.projection()?;
        Some(projection.resolve(row).artist.to_string())
    }

    fn art_path(&mut self, ix: usize, cx: &Context<Self>) -> Option<PathBuf> {
        if let Some(art) = self.cells.get(ix).and_then(|cell| cell.art.clone()) {
            return art;
        }
        let path = {
            let library = self.state.library.read(cx);
            let id = self.cells.get(ix).and_then(|cell| {
                let projection = library.projection()?;
                let row = *self.view.get(cell.start)?;
                // No album tag is the unknown bucket: keep the placeholder over
                // whichever loose track's art comes back first.
                if projection.resolve(row).album.is_empty() {
                    return None;
                }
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
            self.selected = HashSet::from([ix]);
            self.anchor = Some(ix);
        }
        self.publish_selection(cx);
        cx.notify();
    }

    fn publish_selection(&mut self, cx: &mut Context<Self>) {
        let mut ixs: Vec<usize> = self.selected.iter().copied().collect();
        ixs.sort_unstable();
        let ids: Vec<i64> = ixs.iter().flat_map(|&ix| self.ids_for(ix, cx)).collect();
        let source = cx.entity_id();
        self.state
            .selection
            .update(cx, |selection, cx| selection.set(ids, source, cx));
    }

    /// Modifiers pass through so the workspace keeps its shortcuts, and a
    /// leading space stays play/pause.
    fn on_panel_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        // Before the modifier bail, since select-all uses the platform chord.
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
                // space-bound TogglePlayback, which the grid inherits unscoped.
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
        self.publish_selection(cx);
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

    fn select_all(&mut self, cx: &mut Context<Self>) {
        if self.cells.is_empty() {
            return;
        }
        self.selected = (0..self.cells.len()).collect();
        self.anchor = Some(0);
        self.publish_selection(cx);
        cx.notify();
    }

    fn deselect(&mut self, cx: &mut Context<Self>) {
        if self.selected.is_empty() {
            return;
        }
        self.selected.clear();
        self.anchor = None;
        self.cursor = None;
        self.publish_selection(cx);
        cx.notify();
    }

    /// Split a leading `field:` pin off the phrase. True means the artist; a
    /// field with no text on a tile gives None and the phrase reads literally.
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

    /// A fresh phrase starts past the selection so the same letter steps to the
    /// next match; a grown one re-tests the current album so refining stays put.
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
        let pin = Self::type_ahead_pin(&needle);
        let anchor = self.selected.iter().copied().min().or(self.anchor);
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
            self.selected = HashSet::from([ix]);
            self.anchor = Some(ix);
            self.cursor = Some(ix);
            self.publish_selection(cx);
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
        let pin = Self::type_ahead_pin(&needle);
        let anchor = self.selected.iter().copied().min().or(self.anchor);
        let hit = {
            let library = self.state.library.read(cx);
            library.projection().and_then(|projection| {
                panel::type_ahead_scan(len, anchor, back)
                    .find(|&ix| self.type_hit(projection, ix, pin, &needle))
            })
        };
        if let Some(ix) = hit {
            self.selected = HashSet::from([ix]);
            self.anchor = Some(ix);
            self.cursor = Some(ix);
            self.publish_selection(cx);
            self.scroll_to_cell(ix, cx);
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

    fn scroll_to_cell(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.letter_hold = None;
        self.scroll_to_cell_with(ix, ScrollStrategy::Center, cx);
    }

    /// Top-aligned, since centering a short letter would leave the previous
    /// letter's tiles filling the top.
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

    fn caption_height(&self) -> f32 {
        self.config.caption_height() * self.caption_scale
    }

    fn warm_last_played(&mut self, cx: &App) {
        self.last_played = Some(self.state.library.read(cx).last_played());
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

    /// Pending and missing art share one placeholder, so an arriving cover
    /// fills the tile without a flash.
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
        let path = self.art_path(ix, cx);
        let thumb = match path {
            Some(path) => self
                .state
                .thumbs
                .update(cx, |thumbs, cx| thumbs.get(&path, cx)),
            None => Thumb::Missing,
        };
        // Round the image itself, not just the tile: gpui content masks stay
        // rectangular, so a square image would paint over rounded corners.
        let radius = side * (self.config.rounding / 200.);
        let desaturated = self.desaturated(ix);
        let content: AnyElement = match thumb {
            Thumb::Ready(image) => img(image)
                .size_full()
                .overflow_hidden()
                .object_fit(ObjectFit::Cover)
                .grayscale(desaturated)
                .rounded(radius)
                .into_any_element(),
            _ => div()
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
        let labels = self.config.labels;
        let cover = div()
            .w(side)
            .h(side)
            .relative()
            .overflow_hidden()
            .rounded(radius)
            .bg(palette::bg_elevated())
            .child(content)
            .when(!labels && self.hovered == Some(ix), |d| {
                d.child(self.label(ix, cx))
            })
            .when(self.selected.contains(&ix), |d| {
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
                    // Re-arm the ease loop so the hovered tile fades back up.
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
            .child(cover)
            .when(labels, |d| d.child(self.caption(ix, side, cx)))
            .into_any_element()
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
                // Rows from before the album artist column have an
                // empty one; the first track's artist stands in.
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

                let duration_ms = if self.config.label_duration {
                    rows.iter()
                        .map(|&r| projection.duration_ms[r as usize] as u64)
                        .sum()
                } else {
                    0
                };

                let last_played = if self.config.label_last_played {
                    self.last_played.as_ref().and_then(|lp| {
                        rows.iter()
                            .filter_map(|&r| {
                                let id = projection.db_id.get(r as usize).copied()?;
                                lp.get(&id).copied()
                            })
                            .max()
                    })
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
                d.child(
                    div()
                        .truncate()
                        .text_color(palette::text_bright())
                        .child(panel::named(&album, &album_reading, readings)),
                )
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

    /// A fixed-height block, so tile height stays predictable for the virtual list.
    fn caption(&self, ix: usize, side: Pixels, cx: &App) -> Div {
        let TileLabels {
            album,
            album_reading,
            artist,
            artist_reading,
            genre,
            year,
            added,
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
        base = base.child(
            div()
                .h(palette::scaled_px(CAPTION_ALBUM_H))
                .truncate()
                .text_sm()
                .text_color(palette::text_bright())
                .child(panel::named(&album, &album_reading, readings)),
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

    /// Also where the painted extent reconciles with `cross`, since a cached
    /// panel's resize repaints this closure without re-running render.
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
                // The cross gap goes between tiles; the list's own spacing
                // puts the scroll gap between lines.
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
        // Prefetch past both edges. Asked after the visible tiles, which keeps
        // those first in line for the load pool.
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

impl PanelSettings for GridPanel {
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
                &["orientation", "column", "row"],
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
        let dim_playing = self.config.dim_playing;
        let desaturate_playing = self.config.desaturate_playing;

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
                        // The box keeps its text; the view snaps to the full
                        // catalog while hidden.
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
                    rox_i18n::t!("grid-follow-description"),
                    |this: &mut Self, on, cx| {
                        this.config.follow_playing = on;
                        if on {
                            this.follow_playing(cx);
                        }
                        cx.notify();
                    },
                    self.config.resume_playing,
                    rox_i18n::t!("grid-resume-description"),
                    |this: &mut Self, on, cx| {
                        this.config.resume_playing = on;
                        cx.notify();
                    },
                    self.config.smooth_follow,
                    rox_i18n::t!("grid-smooth-description"),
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
                    "grid-dim-while-playing",
                    &["dim", "fade"],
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
                .when(dim_playing, |rows| {
                    rows.keyed(
                        "grid-dim-amount",
                        &["brightness"],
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
                    "grid-desaturate",
                    &["grayscale", "color"],
                    toggle(
                        self.config.desaturate_playing,
                        |this: &mut Self, on, cx| {
                            this.config.desaturate_playing = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .when(dim_playing || desaturate_playing, |rows| {
                    rows.keyed(
                        "grid-always",
                        &["idle", "nothing playing"],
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
                })
            },
        );

        vec![search, tracking, dimming]
    }

    /// Tile knobs live on the config rather than the theme because they shape
    /// the covers, not the panel frame.
    fn appearance_section(
        &mut self,
        q: &Query,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Section> {
        let rounding = self.config.rounding;
        let letters = self.config.letters;
        let labels = self.config.labels;
        let axis = self.axis();
        vec![Section::new(
            q,
            icons::LAYOUT_GRID,
            rox_i18n::t!("grid-section-tiles"),
            None,
            |rows| {
                rows.keyed(
                    "grid-show-titles",
                    &["label", "caption"],
                    toggle(
                        self.config.labels,
                        |this: &mut Self, on, cx| {
                            this.config.labels = on;
                            if this.config.labels && this.config.label_last_played {
                                this.warm_last_played(cx);
                            } else {
                                this.last_played = None;
                            }
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "grid-letter-rail",
                    &["alphabet", "index", "jump"],
                    toggle(
                        self.config.letters,
                        |this: &mut Self, on, cx| {
                            this.config.letters = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .when(letters, |rows| {
                    let side_icons: &'static [(&'static str, LetterSide)] =
                        if axis == Axis::Horizontal {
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
                        &["small", "narrow"],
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
                        &["left", "right", "top", "bottom"],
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
                .when(labels, |rows| {
                    let rows = rows.keyed(
                        "grid-title-alignment",
                        &["left", "center", "right"],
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
                    );
                    // Each field toggles its own caption line, keyed on its own
                    // i18n key so a search for "genre" or "duration" finds it.
                    METADATA_FIELDS.iter().fold(rows, |rows, field| {
                        let field = *field;
                        let on = (field.get)(&self.config);
                        rows.keyed(
                            field.key,
                            &[],
                            toggle(
                                on,
                                move |this: &mut Self, on, cx| {
                                    (field.set)(&mut this.config, on);
                                    if field.is_last_played {
                                        if this.config.labels && on {
                                            this.warm_last_played(cx);
                                        } else {
                                            this.last_played = None;
                                        }
                                    }
                                    cx.notify();
                                },
                                cx,
                            ),
                        )
                    })
                })
                .keyed(
                    "grid-tile-size",
                    &["size"],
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
                    "grid-gap",
                    &["spacing"],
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
                .row(
                    rox_i18n::t!("library-art-rounding"),
                    Some(rox_i18n::t!("grid-art-rounding-description")),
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

impl EventEmitter<PanelEvent> for GridPanel {}

impl Focusable for GridPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl QueryFilter for GridPanel {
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
        let follow = self.config.follow_playing;
        // Checks on the right, or the orientation pair's icons get swapped out
        // for the checkmark.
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
            for (name, sort) in [
                (rox_i18n::t!("grid-sort-artist"), GridSort::Artist),
                (rox_i18n::t!("grid-sort-album"), GridSort::Album),
                (rox_i18n::t!("grid-sort-year"), GridSort::Year),
                (rox_i18n::t!("grid-sort-added"), GridSort::Added),
                (rox_i18n::t!("grid-sort-plays"), GridSort::Plays),
            ] {
                submenu = submenu.item(panel::check_row(
                    name,
                    None,
                    move |this: &Self| this.config.sort == sort,
                    move |this, cx| this.set_sort(sort, cx),
                    &panel,
                ));
            }
            submenu
        });
        let menu = menu.item(PopupMenuItem::submenu(
            rox_i18n::t!("grid-menu-sort"),
            submenu,
        ));
        // The icon puts the tick on the right, like every other top-level check row.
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
                if this.config.labels && this.config.label_last_played {
                    this.warm_last_played(cx);
                } else {
                    this.last_played = None;
                }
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
                            if field.is_last_played {
                                if this.config.labels && new_val {
                                    this.warm_last_played(cx);
                                } else {
                                    this.last_played = None;
                                }
                            }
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
                GridPanel::new(state, config, window, cx)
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

impl Render for GridPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = self.config.chrome.clone();
        panel::themed(&chrome, || self.body(window, cx))
    }
}

impl GridPanel {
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

        // The flick coast and follow glide step here in render, requesting a
        // frame only while something still moves.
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
                // Not laid out yet; wait for the list's first paint.
                None => false,
            };
            if arrived {
                self.glide_to = None;
            } else {
                window.request_animation_frame();
            }
        }
        // Restore only once the lanes are measured: the cell -> line map
        // depends on them, so any earlier aims at the fallback grid. A running
        // glide owns the position.
        if let Some(cell) = self.restore
            && self.glide_to.is_none()
            && !self.cells.is_empty()
            && self.cross > px(0.)
        {
            let line = (cell / lanes).min(line_count.saturating_sub(1));
            self.scroll.scroll_to_item(line, ScrollStrategy::Top);
            self.restore = None;
        }
        // Gated on `dim_fading` so a settled wall skips the full-cell scan on
        // idle renders.
        if self.dim_fading {
            let step = 1.0 - (0.08_f32).powf(dt * 10.0);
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
            self.dim_fading = fading;
            if fading {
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
            // The guard keeps it off while the search box is focused, whose
            // keys bubble up through the toolbar child.
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.focus.is_focused(window) {
                    this.on_panel_key(event, cx);
                }
            }))
            .when(headerless && self.config.search, |d| {
                d.child(self.toolbar(cx))
            });
        // Keyed off the loaded projection, never the view: a query hiding every
        // album isn't an empty catalog.
        let busy = self.state.library.read(cx).busy().is_some();
        let catalog_empty = self
            .state
            .library
            .read(cx)
            .projection()
            .is_some_and(|p| p.is_empty());
        let content: AnyElement = if catalog_empty && !busy {
            div()
                .id("grid-empty")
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
                    if self.effective_query(cx).is_empty() && self.effective_filter(cx).is_empty() {
                        rox_i18n::t!("grid-library-empty")
                    } else {
                        rox_i18n::t!("picker-no-matches")
                    },
                )
                .into_any_element()
        } else {
            let entity = cx.entity();
            // A vertical wall's caption trails into the scroll; a horizontal one
            // stacks it in the cross extent, so its pitch stays the bare cover.
            let line_extent = if self.config.vertical {
                side + px(self.label_height())
            } else {
                side
            };
            let item_sizes: Rc<Vec<Size<Pixels>>> =
                Rc::new(vec![size(side, line_extent); line_count]);
            let list = match axis {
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
                // Only restarts the idle clock. The list and the gap-filler
                // below do the scrolling, so nothing scrolls twice.
                .on_scroll_wheel(cx.listener(|this, _: &ScrollWheelEvent, _, cx| {
                    this.letter_hold = None;
                    this.touch_resume(cx);
                }))
                // A plain wheel only sends y, and gpui never cross-maps y onto x
                // while both overflow axes are Scroll. Fill that gap; a trackpad's
                // real x deltas stay with the list's own handler.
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
                // The drag-scroll's window handlers arm in a paint pass, and
                // this canvas is the paint hook. The lines closure can't arm
                // them, since it also runs during layout.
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
                // A click outside the selection reselects that tile first.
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
                                this.publish_selection(cx);
                                cx.notify();
                            }
                            let mut ixs: Vec<usize> = this.selected.iter().copied().collect();
                            ixs.sort_unstable();
                            ixs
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
                        // Only a single tile has one artist to pin.
                        let menu = match this
                            .read(cx)
                            .cell_artist(ix, cx)
                            .filter(|_| single_tile)
                            .filter(|artist| !artist.is_empty())
                        {
                            Some(artist) => {
                                let artist_panel = weak.clone();
                                menu.separator().item(
                                    PopupMenuItem::new(rox_i18n::t!("library-filter-by-artist"))
                                        .icon(Icon::default().path(icons::MIC))
                                        .on_click(move |_, _, cx| {
                                            let Some(this) = artist_panel.upgrade() else {
                                                return;
                                            };
                                            let artist = artist.clone();
                                            this.update(cx, |this, cx| {
                                                this.jump_to_query("artist", &artist, cx)
                                            });
                                        }),
                                )
                            }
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

    fn run(start: usize, len: u32) -> Cell {
        Cell {
            start,
            len,
            art: None,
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
        // An added or plays sort leaves the starts out of order.
        let cells = [run(5, 4), run(0, 3), run(3, 2)];
        assert_eq!(cell_at(&cells, 6), Some(0));
        assert_eq!(cell_at(&cells, 1), Some(1));
        assert_eq!(cell_at(&cells, 3), Some(2));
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
        // Default has only label_artist on: 24. + 16. = 40.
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

        // All 7 fields enabled: 24 + 7 * 16 = 136
        assert_eq!(config.caption_height(), 136.);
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
            assert_eq!(back.label_duration, config.label_duration, "{key}");
            assert_eq!(back.label_tracks, config.label_tracks, "{key}");
            assert!(back.sort == config.sort, "{key}");
            assert!(back.label_align == config.label_align, "{key}");
            assert!(back.chrome.title.is_none(), "{key}");
        }
    }
}
