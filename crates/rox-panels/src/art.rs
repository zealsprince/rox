use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    Along, AnyElement, App, Axis, Bounds, BoxShadow, Context, Div, Entity, EventEmitter,
    FocusHandle, Focusable, ImageSource, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ObjectFit, Pixels, RenderImage, ScrollWheelEvent, SharedString, Size,
    Subscription, WeakEntity, Window, canvas, div, hsla, img, point, prelude::*, px, relative,
    size, svg,
};
use gpui_component::button::Button;
use gpui_component::menu::{ContextMenuExt, PopupMenu, PopupMenuItem};
use gpui_component::{Icon, Side};
use image::Frame;
use rox_core::QUEUE_CAP;
use rox_dock::{Panel, PanelEvent, TabPanel};
use rox_library::cue::TrackKey;
use rox_library::order::{Cut, Kind, Order};
use rox_library::projection::{Projection, QUERY_FIELDS, QueryField};
use rox_library::text_tags::names_of;
use rox_panel_api::actions::{FocusSearch, JumpToPlaying, PickOrder, TypeAheadNext, TypeAheadPrev};
use rox_panel_api::library_wait::{self, Face, LibraryWait};
use rox_panel_api::order::{OrderControl, Ordered, by_listens};
use rox_panel_kit::config::{default_true, is_true, is_zero};
use rox_panel_kit::wall::{TILE_DIM_MAX, default_dim};
use serde::{Deserialize, Serialize};

use crate::assets::icons;
use crate::catalog::LibraryEvent;
use crate::design::{palette, tokens};
use crate::discs::{self, DiscCache, DiscShape, DiscStyle};
use crate::grid::LetterSide;
use crate::grid_core;
use crate::panel::{
    self, AppState, FlickState, PanelChrome, PanelSettings, Query, ResumeIdle, ScrubState, Section,
    toggle,
};
use crate::panel_settings;
use crate::preview::{self, Preview};
use crate::query::search::{SearchBox, SearchEvent};
use crate::query::shared_query::{
    QueryFields, QueryFieldsMut, QueryFilter, QuerySource, SharedQueryEvent,
};
use crate::selection::SelectionEvent;
use crate::settings::ui as settings_ui;
use crate::thumbs::Thumb;

mod drawing;
mod geometry;
mod settings_pages;

const TILE_ROUNDING_MAX: f32 = 100.;

const VIS: u8 = 5;
const VIS_MAX: f32 = 16.;

const SHRINK: f32 = 0.86;
const MIN_SCALE: f32 = 0.5;

const SHIFT0: f32 = 56.;
const SHIFT_MIN: f32 = 20.;
const SHIFT_MAX: f32 = 140.;

const STEP: f32 = 30.;
const STEP_MIN: f32 = 5.;
const STEP_MAX: f32 = 100.;

const TURN_SCRIM: f32 = 90. / 255.;

const RECEDE: f32 = 20.;

const EDGE_FADE: f32 = 1.0;

const HIT_OP: f32 = 0.08;

const WARM: i64 = 4;

const LABEL_H: f32 = 40.;

const REFL: f32 = 0.32;
const REFL_OP: f32 = 0.45;
const REFL_GAP: f32 = 2.;

const TILT: f32 = 55.;
const TILT_MAX: f32 = 85.;
const FOCAL: f32 = 2.8;

const WHEEL_STEP: f32 = 40.;

const FALLBACK_W: f32 = 600.;
const FALLBACK_H: f32 = 320.;

#[derive(Clone, Serialize, Deserialize)]
pub struct ArtConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    #[serde(default)]
    pub query: String,

    #[serde(default)]
    pub search: bool,
    #[serde(default)]
    pub query_source: QuerySource,

    #[serde(default, skip_serializing_if = "Order::is_base")]
    pub order: Order,

    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub sort_button: bool,
    #[serde(default)]
    pub vertical: bool,

    #[serde(default)]
    pub fill: bool,
    #[serde(default)]
    pub follow_playing: bool,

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
    #[serde(default = "default_true")]
    pub reflection: bool,
    #[serde(default)]
    pub shadow: bool,
    #[serde(default)]
    pub glow: bool,

    #[serde(default)]
    pub disc_style: DiscStyle,

    #[serde(default = "default_true")]
    pub perspective: bool,

    #[serde(default = "default_tilt")]
    pub tilt: f32,

    #[serde(default = "default_spacing")]
    pub spacing: f32,

    #[serde(default = "default_stride")]
    pub stride: f32,
    #[serde(default = "default_visible")]
    pub visible: u8,

    #[serde(default = "default_recede")]
    pub recede: f32,
    #[serde(default)]
    pub letters: bool,
    #[serde(default)]
    pub letters_compact: bool,
    #[serde(default)]
    pub letters_side: LetterSide,
    #[serde(default)]
    pub label: LabelPos,

    #[serde(default, skip_serializing_if = "Moves::is_always")]
    pub moves: Moves,

    #[serde(default, skip_serializing_if = "is_zero")]
    pub center: usize,
}

fn default_tilt() -> f32 {
    TILT
}

fn default_spacing() -> f32 {
    SHIFT0
}

fn default_stride() -> f32 {
    STEP
}

fn default_visible() -> u8 {
    VIS
}

fn default_recede() -> f32 {
    RECEDE
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LabelPos {
    Top,
    #[default]
    Center,
    Bottom,
    Hidden,
}

/// When an animated cover plays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Moves {
    Off,
    Hover,
    #[default]
    Always,
}

impl Moves {
    fn is_always(&self) -> bool {
        *self == Moves::Always
    }
}

impl Default for ArtConfig {
    fn default() -> Self {
        ArtConfig {
            chrome: PanelChrome::default(),
            query: String::new(),
            search: false,
            query_source: QuerySource::default(),
            order: Order::default(),
            sort_button: true,
            vertical: false,
            fill: false,
            follow_playing: false,
            resume_playing: false,
            smooth_follow: false,
            dim_playing: false,
            desaturate_playing: false,
            dim_always: false,
            dim: default_dim(),
            rounding: 0.,
            reflection: true,
            shadow: false,
            glow: false,
            disc_style: DiscStyle::Off,
            perspective: true,
            tilt: default_tilt(),
            spacing: default_spacing(),
            stride: default_stride(),
            visible: default_visible(),
            recede: default_recede(),
            letters: false,
            letters_compact: false,
            letters_side: LetterSide::default(),
            label: LabelPos::default(),
            moves: Moves::default(),
            center: 0,
        }
    }
}

pub fn builtin_presets() -> Vec<(&'static str, ArtConfig)> {
    vec![
        (
            "art-preset-gallery",
            ArtConfig {
                perspective: false,
                spacing: 105.,
                stride: 90.,
                visible: 3,
                recede: 100.,
                rounding: 6.,
                reflection: false,
                shadow: true,
                ..ArtConfig::default()
            },
        ),
        (
            "art-preset-spotlight",
            ArtConfig {
                fill: true,
                visible: 1,
                spacing: 90.,
                recede: 0.,
                reflection: false,
                glow: true,
                follow_playing: true,
                resume_playing: true,
                smooth_follow: true,
                ..ArtConfig::default()
            },
        ),
        (
            "art-preset-browse",
            ArtConfig {
                search: true,
                letters: true,
                tilt: 75.,
                spacing: 40.,
                stride: 8.,
                visible: 12,
                recede: 10.,
                reflection: false,
                label: LabelPos::Top,
                ..ArtConfig::default()
            },
        ),
        (
            "art-preset-jukebox",
            ArtConfig {
                disc_style: DiscStyle::Vinyl,
                perspective: false,
                spacing: 75.,
                stride: 45.,
                reflection: false,
                shadow: true,
                dim_playing: true,
                desaturate_playing: true,
                follow_playing: true,
                smooth_follow: true,
                ..ArtConfig::default()
            },
        ),
    ]
}

struct Cell {
    unit: u32,
    start: usize,
    len: u32,
    art: Option<Option<PathBuf>>,
    dim: Option<f32>,
}

fn quad_aabb(quad: &[[f32; 2]; 4]) -> (f32, f32, f32, f32) {
    let (mut min_x, mut min_y) = (quad[0][0], quad[0][1]);
    let (mut max_x, mut max_y) = (min_x, min_y);
    for [x, y] in quad {
        min_x = min_x.min(*x);
        min_y = min_y.min(*y);
        max_x = max_x.max(*x);
        max_y = max_y.max(*y);
    }
    (min_x, min_y, max_x - min_x, max_y - min_y)
}

fn inside(quad: &[[f32; 2]; 4], p: [f32; 2]) -> bool {
    let (mut left, mut right) = (false, false);
    for i in 0..4 {
        let a = quad[i];
        let b = quad[(i + 1) % 4];
        let side = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
        left |= side > 0.;
        right |= side < 0.;
    }
    !(left && right)
}

fn square_source(data: &RenderImage) -> Bounds<f32> {
    let size_px = data.size(0);
    let (iw, ih) = (size_px.width.0 as f32, size_px.height.0 as f32);
    if iw <= 0. || ih <= 0. {
        return Bounds {
            origin: point(0., 0.),
            size: size(1., 1.),
        };
    }
    if iw > ih {
        Bounds {
            origin: point((1. - ih / iw) / 2., 0.),
            size: size(ih / iw, 1.),
        }
    } else {
        Bounds {
            origin: point(0., (1. - iw / ih) / 2.),
            size: size(1., iw / ih),
        }
    }
}

/// The cover whose clip plays: the one pointed at, or with Always the one in front. While the
/// shelf moves nothing starts, and only the one it's heading for plays on.
fn meant(
    moves: Moves,
    moving: bool,
    pointed: Option<usize>,
    aimed: Option<usize>,
    front: usize,
) -> Option<usize> {
    match (moves, moving) {
        (Moves::Off, _) | (Moves::Hover, true) => None,
        (Moves::Hover, false) => pointed,
        (Moves::Always, true) => aimed.filter(|&ix| ix == front),
        (Moves::Always, false) => pointed.or(Some(front)),
    }
}

struct Placement {
    left: f32,
    top: f32,
    w: f32,
    h: f32,
    fade: f32,
    recede: f32,
    turn: f32,
}

pub struct ArtPanel {
    state: AppState,
    config: ArtConfig,
    view: Arc<Vec<u32>>,
    cells: Vec<Cell>,
    dimming: HashSet<usize>,
    letters: Vec<(panel::RailLabel, usize)>,
    discs: DiscCache,
    search: Entity<SearchBox>,
    selected: HashSet<usize>,
    hovered: Option<usize>,
    /// The cover the pointer last moved onto. Unlike `hovered` it's let go of when the shelf
    /// moves, which carries that cover out from under the pointer.
    pointed: Option<usize>,
    preview: Entity<Preview>,
    /// The cover `preview` is aimed at.
    aimed: Option<usize>,
    pos: f32,
    goal: f32,
    coasting: bool,
    publish_pending: bool,
    wheel: f32,
    /// The dock caches panels, so a resize repaints without re-rendering.
    size: Size<Pixels>,
    origin: gpui::Point<Pixels>,
    hits: Vec<(usize, [[f32; 2]; 4])>,
    flick: FlickState,
    last_tick: Instant,
    resume_idle: ResumeIdle,
    playing_key: Option<TrackKey>,
    playing_ix: Option<usize>,
    playing: bool,
    centered: Option<usize>,
    rounding_scrub: ScrubState,
    dim_scrub: ScrubState,
    tilt_scrub: ScrubState,
    spacing_scrub: ScrubState,
    stride_scrub: ScrubState,
    visible_scrub: ScrubState,
    recede_scrub: ScrubState,
    value_edit: panel::ValueEdit,
    error: Option<SharedString>,
    resync_box: bool,
    selection_ids: Vec<i64>,
    type_ahead: String,
    type_ahead_at: Option<Instant>,
    focus: FocusHandle,
    tab_panel: Option<WeakEntity<TabPanel>>,
    wait: Entity<LibraryWait>,
    order_control: Entity<OrderControl>,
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

impl ArtPanel {
    pub fn new(
        state: AppState,
        config: ArtConfig,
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
                let was = this.playing_ix;
                this.rebuild(cx);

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

        let start = if config.follow_playing {
            0
        } else {
            config.center
        } as f32;
        let focus = cx.focus_handle().tab_stop(true);
        let panel = cx.weak_entity();
        let _type_ahead_blur = window.on_focus_out(&focus, cx, move |_, _, cx| {
            panel
                .update(cx, |this: &mut ArtPanel, cx| {
                    this.clear_type_ahead(cx);
                })
                .ok();
        });
        let order_control = cx
            .new(|cx| OrderControl::new(Kind::Album, Some(Cut::Album), state.library.clone(), cx));
        rox_panel_api::order::enlist(cx);

        let panel_id = cx.entity_id();
        let library = state.library.clone();
        let preview = cx.new(|cx| Preview::new(panel_id, library, cx));
        // The covers lie over each other, so a frame redraws the shelf rather than one of them.
        let _preview_changed = cx.observe(&preview, |_, _, cx| cx.notify());

        let mut this = ArtPanel {
            state,
            config,
            view: Arc::new(Vec::new()),
            cells: Vec::new(),
            dimming: HashSet::new(),
            letters: Vec::new(),
            discs: DiscCache::default(),
            search,
            selected: HashSet::new(),
            hovered: None,
            pointed: None,
            preview,
            aimed: None,
            pos: start,
            goal: start,
            coasting: false,
            publish_pending: false,
            wheel: 0.,
            size: Size::default(),
            origin: gpui::Point::default(),
            hits: Vec::new(),
            flick: FlickState::default(),
            last_tick: Instant::now(),
            resume_idle: ResumeIdle::default(),
            playing_key: None,
            playing_ix: None,
            playing: false,
            centered: Some(start as usize),
            rounding_scrub: ScrubState::default(),
            dim_scrub: ScrubState::default(),
            tilt_scrub: ScrubState::default(),
            spacing_scrub: ScrubState::default(),
            stride_scrub: ScrubState::default(),
            visible_scrub: ScrubState::default(),
            recede_scrub: ScrubState::default(),
            value_edit: panel::ValueEdit::default(),
            error: None,
            resync_box: false,
            selection_ids,
            type_ahead: String::new(),
            type_ahead_at: None,
            focus,
            tab_panel: None,
            wait,
            order_control,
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
        let (playing, path) = {
            let player = self.state.player.read(cx);
            (player.is_playing(), player.now_playing().map(|now| now.key))
        };
        if playing != self.playing {
            self.playing = playing;
            cx.notify();
        }
        if path == self.playing_key {
            return;
        }
        self.playing_key = path;
        self.playing_ix = self.playing_cell(cx);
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
        grid_core::cell_holding(&self.cells, view_ix, |cell| (cell.start, cell.len))
    }

    fn follow_playing(&mut self, cx: &mut Context<Self>) {
        let Some(cell_ix) = self.playing_ix else {
            return;
        };
        self.goal = cell_ix as f32;
        self.coasting = false;
        if !self.config.smooth_follow {
            self.pos = self.goal;
            self.centered = Some(cell_ix);
        }
        cx.notify();
    }

    fn jump_to_playing(&mut self, cx: &mut Context<Self>) {
        let Some(cell_ix) = self.playing_ix else {
            return;
        };
        self.select_only(cell_ix, cx);
        self.follow_playing(cx);
    }

    fn open_on_playing(&mut self, cx: &mut Context<Self>) {
        self.jump_to_playing(cx);
        self.pos = self.goal;
        self.centered = self.playing_ix;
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

    fn navigate(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.goal = ix as f32;
        self.coasting = false;
        self.publish_pending = true;
        cx.notify();
    }

    fn step_cover(&mut self, delta: i64, cx: &mut Context<Self>) {
        let last = self.max_index() as i64;
        let target = (self.goal.round() as i64 + delta).clamp(0, last) as usize;
        self.center_on(target, cx);
    }

    fn center_on(&mut self, ix: usize, cx: &mut Context<Self>) {
        if ix >= self.cells.len() {
            return;
        }
        self.select_only(ix, cx);
        self.navigate(ix, cx);
    }

    fn on_panel_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        if keystroke.modifiers.control || keystroke.modifiers.platform || keystroke.modifiers.alt {
            return;
        }
        self.touch_resume(cx);
        match keystroke.key.as_str() {
            "left" | "up" => self.step_cover(-1, cx),
            "right" | "down" => self.step_cover(1, cx),
            "pageup" => self.step_cover(-self.visible(), cx),
            "pagedown" => self.step_cover(self.visible(), cx),
            "home" => self.center_on(0, cx),
            "end" => self.center_on(self.cells.len().saturating_sub(1), cx),
            "enter" => {
                let ix = self.goal.round().max(0.) as usize;
                if ix < self.cells.len() {
                    self.play(ix, cx);
                }
            }
            "escape" => {
                self.clear_type_ahead(cx);
            }
            _ => {
                let Some(text) = &keystroke.key_char else {
                    return;
                };
                if text == " " && !panel::type_ahead_live(self.type_ahead_at) {
                    return;
                }
                // Stop here so space doesn't also fire the workspace's TogglePlayback binding.
                cx.stop_propagation();
                self.type_to(text.clone(), cx);
            }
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
        let grown = panel::type_ahead_grow(&mut self.type_ahead, &mut self.type_ahead_at, text);

        panel::type_ahead_fade(cx);
        cx.notify();
        let len = self.cells.len();
        if len == 0 {
            return;
        }
        let needle = self.type_ahead.to_lowercase();
        let pin = Self::type_ahead_pin(&needle);
        let start = match grown.then_some(self.goal.round().max(0.) as usize) {
            Some(ix) => ix,
            None => (self.goal.round().max(0.) as usize + 1).min(len.saturating_sub(1)),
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
            self.center_on(ix, cx);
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
        let len = self.cells.len();
        if len == 0 {
            return;
        }
        cx.notify();
        let needle = self.type_ahead.to_lowercase();
        let pin = Self::type_ahead_pin(&needle);
        let anchor = Some(self.goal.round().max(0.) as usize);
        let hit = {
            let library = self.state.library.read(cx);
            library.projection().and_then(|projection| {
                panel::type_ahead_scan(len, anchor, back)
                    .find(|&ix| self.type_hit(projection, ix, pin, &needle))
            })
        };
        if let Some(ix) = hit {
            self.center_on(ix, cx);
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
        let resolved = projection.resolve(row);
        let album = resolved.album;
        let artist = resolved.album_artist;
        match pin {
            Some((true, rest)) => panel::type_ahead_hit(artist, rest),
            Some((false, rest)) => panel::type_ahead_hit(album, rest),
            None => panel::type_ahead_hit(album, needle) || panel::type_ahead_hit(artist, needle),
        }
    }

    fn set_orientation(&mut self, vertical: bool, cx: &mut Context<Self>) {
        if self.config.vertical == vertical {
            return;
        }
        self.config.vertical = vertical;
        self.size = Size::default();
        cx.notify();
    }

    fn rebuild(&mut self, cx: &mut Context<Self>) {
        self.cells.clear();
        self.dimming.clear();
        self.selected.clear();
        self.letters.clear();

        self.centered = None;
        self.hovered = None;
        self.pointed = None;
        self.view = Arc::new(Vec::new());

        let query = self.effective_query(cx);
        let filter = self.effective_filter(cx);
        let library = self.state.library.read(cx);
        let has_projection = library.projection().is_some();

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
                    dim: None,
                })
                .collect();

            albums.sort_by(projection, &self.config.order, &mut self.cells, |cell| {
                cell.unit
            });
            self.letters = grid_core::rail(
                &albums,
                projection,
                &self.config.order,
                self.cells.iter().map(|cell| cell.unit),
            );
        }

        // Only clamp once the projection is loaded, or a cold start pins the restored center to 0.
        if has_projection {
            let max = self.max_index();
            self.pos = self.pos.clamp(0., max);
            self.goal = self.goal.clamp(0., max);
        }
        self.playing_ix = self.playing_cell(cx);
        cx.notify();
    }

    fn max_index(&self) -> f32 {
        self.cells.len().saturating_sub(1) as f32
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

    fn cell_artist(&self, ix: usize, cx: &App) -> Option<String> {
        let cell = self.cells.get(ix)?;
        let row = *self.view.get(cell.start)?;
        let library = self.state.library.read(cx);
        let projection = library.projection()?;
        Some(projection.resolve(row).artist.to_string())
    }

    fn cell_album(&self, ix: usize, cx: &App) -> Option<String> {
        let cell = self.cells.get(ix)?;
        let row = *self.view.get(cell.start)?;
        let library = self.state.library.read(cx);
        Some(library.projection()?.resolve(row).album.to_string())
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

    fn select_only(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.selected = HashSet::from([ix]);
        self.centered = Some(ix);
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
            [ix] => self.cell_album(ix, cx),
            _ => None,
        };
        let result = self.state.library.read(cx).keys_for(&ids);
        match result {
            Ok(keys) => {
                self.error = None;
                self.state.player.update(cx, |player, cx| {
                    player.play_whole(keys, cx);
                    if let Some(name) = name {
                        player.set_played_from(name);
                    }
                });
            }
            Err(e) => {
                self.error = Some(crate::catalog::read_failed(e));
                cx.notify();
            }
        }
    }

    fn axis(&self) -> Axis {
        if self.config.vertical {
            Axis::Vertical
        } else {
            Axis::Horizontal
        }
    }
}

impl Ordered for ArtPanel {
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
        self.rebuild(cx);
        self.refresh_title_bar(cx);
    }

    fn order_shown(&self) -> bool {
        self.config.sort_button
    }

    fn show_order(&mut self, on: bool, cx: &mut Context<Self>) {
        self.config.sort_button = on;
        self.refresh_title_bar(cx);
        cx.notify();
    }
}

impl QueryFilter for ArtPanel {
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
        self.rebuild(cx);
    }

    fn after_query_change(&mut self, cx: &mut Context<Self>) {
        self.refresh_title_bar(cx);
    }
}

impl EventEmitter<PanelEvent> for ArtPanel {}

impl Focusable for ArtPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for ArtPanel {
    fn panel_name(&self) -> &'static str {
        "art view"
    }

    rox_panel_api::opens_settings!();

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        panel::title_text(
            self.config.chrome.title.as_deref(),
            rox_i18n::t!("art-title"),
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
        config.center = self.goal.round().max(0.) as usize;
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
        let weak_f = cx.entity().downgrade();
        let follow = self.config.follow_playing;

        let menu = menu
            .check_side(Side::Right)
            .item(
                PopupMenuItem::new(rox_i18n::t!("panel-jump-to-playing"))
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

        let menu = menu.separator().label(rox_i18n::t!("panel-menu-display"));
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
            rox_i18n::t!("art-letter-rail"),
            Some(icons::PANEL_RIGHT),
            |this: &Self| this.config.letters,
            |this, cx| {
                this.config.letters = !this.config.letters;
                cx.notify();
            },
            &cx.entity(),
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
                    (panel.state.clone(), panel.config.clone())
                };
                ArtPanel::new(state, config, window, cx)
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

impl Render for ArtPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = self.config.chrome.clone();
        panel::themed(&chrome, || self.body(window, cx))
    }
}

impl ArtPanel {
    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.resync_box {
            self.resync_box = false;
            self.sync_query_box(window, cx);
        }
        let max = self.max_index();
        let step = self.step_px();

        let dt = self.last_tick.elapsed().as_secs_f32().min(0.05);
        self.last_tick = Instant::now();
        let mut moving = false;
        let still = rox_core::settings::reduce_motion();
        if self.flick.is_dragging() {
            moving = true;
        } else if let Some(dx) = self.flick.coast(dt, still) {
            self.pos = (self.pos - dx / step).clamp(0., max);
            moving = true;
        } else {
            if self.coasting {
                self.goal = self.pos.round().clamp(0., max);
                self.coasting = false;
            }
            let diff = self.goal - self.pos;
            if diff.abs() > 0.001 && !still {
                let ease = 1.0 - (0.08_f32).powf(dt * 10.0);
                self.pos += diff * ease.clamp(0., 1.);
                moving = true;
            } else {
                self.pos = self.goal;
            }
        }

        if !moving {
            let c = self.pos.round().max(0.) as usize;
            if self.publish_pending && self.centered != Some(c) {
                self.select_only(c, cx);
            }
            self.publish_pending = false;
        }

        self.aim(moving, window, cx);
        self.warm_discs(cx);

        let dim_step = if still {
            1.0
        } else {
            1.0 - (0.08_f32).powf(dt * 10.0)
        };
        let last = self.cells.len().saturating_sub(1) as i64;
        let lo = (self.pos.floor() as i64 - self.visible()).clamp(0, last);
        let hi = (self.pos.ceil() as i64 + self.visible()).clamp(0, last);
        for ix in lo..=hi {
            self.dimming.insert(ix as usize);
        }
        let mut dimming = std::mem::take(&mut self.dimming);
        dimming.retain(|&ix| {
            let target = self.dim_target(ix);
            let Some(cell) = self.cells.get_mut(ix) else {
                return false;
            };
            let Some(current) = cell.dim else {
                return false;
            };
            let d = target - current;
            if d.abs() < 0.005 {
                cell.dim = Some(target);
                false
            } else {
                cell.dim = Some(current + d * dim_step);
                moving = true;
                true
            }
        });
        self.dimming = dimming;
        if moving {
            window.request_animation_frame();
        }

        let own_header = panel::draws_own_header(&self.tab_panel, cx.entity_id(), cx);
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
                &self.type_ahead,
                self.type_ahead_at,
            ))
            .on_action(cx.listener(|this, _: &TypeAheadNext, _, cx| this.type_step(false, cx)))
            .on_action(cx.listener(|this, _: &TypeAheadPrev, _, cx| this.type_step(true, cx)))
            .on_action(cx.listener(|this, _: &JumpToPlaying, _, cx| this.jump_to_playing(cx)))
            .on_action(cx.listener(|this, _: &PickOrder, window, cx| {
                this.pick_order(window, cx);
                this.refresh_title_bar(cx);
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.focus.is_focused(window) {
                    this.on_panel_key(event, cx);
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
            let (w, h) = self.frame();
            let hero = self.hero_side();
            let axis = self.axis();

            let refl_shift = if self.config.reflection && axis == Axis::Horizontal {
                (hero * REFL + REFL_GAP) / 2.0
            } else {
                0.0
            };
            let (cx_px, cy_px) = (w / 2.0, (h - LABEL_H) / 2.0 - refl_shift);
            let center = self.pos.round().max(0.) as usize;

            let lo = (self.pos.floor() as i64 - self.visible()).max(0);
            let hi = (self.pos.ceil() as i64 + self.visible()).min(self.cells.len() as i64 - 1);
            let mut order: Vec<i64> = (lo..=hi).collect();
            order.sort_by(|a, b| {
                let da = (*b as f32 - self.pos).abs();
                let db = (*a as f32 - self.pos).abs();
                da.partial_cmp(&db).unwrap()
            });

            self.hits = order
                .iter()
                .rev()
                .filter_map(|&ix| {
                    let d = ix as f32 - self.pos;
                    (self.edge_fade(d.abs()) >= HIT_OP)
                        .then(|| (ix as usize, self.outline(d, hero, cx_px, cy_px)))
                })
                .collect();

            let mut shelf = div()
                .id("art-shelf")
                .relative()
                .flex_1()
                .min_h_0()
                .overflow_hidden();
            if self.config.glow {
                shelf = shelf.child(self.glow(hero, cx_px, cy_px));
            }
            // Every mirror paints under every cover, or a near mirror and a far cover fight over pixels.
            if self.config.reflection {
                for &ix in &order {
                    let d = ix as f32 - self.pos;
                    if let Some(mirror) = self.reflection(ix as usize, d, hero, cx_px, cy_px, cx) {
                        shelf = shelf.child(mirror);
                    }
                }
            }
            for ix in order {
                let d = ix as f32 - self.pos;
                shelf = shelf.child(self.cover(ix as usize, d, hero, cx_px, cy_px, cx));
            }
            let rail_active =
                self.config.letters && self.letters.len() >= 2 && axis == Axis::Horizontal;
            let rail_start = self.config.letters_side == LetterSide::Start;
            let rail_edge = match self.config.label {
                LabelPos::Top => rail_active && rail_start,
                LabelPos::Bottom | LabelPos::Hidden => rail_active && !rail_start,
                LabelPos::Center => false,
            };
            let shelf = if self.config.label == LabelPos::Hidden {
                shelf
            } else {
                shelf.child(self.label(
                    center,
                    self.config.label,
                    cy_px + hero / 2.0 + 8.,
                    rail_edge,
                    cx,
                ))
            };
            shelf
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        this.clear_type_ahead(cx);
                        this.flick.begin(event.position.along(axis));
                        this.coasting = true;
                        this.publish_pending = true;
                        this.touch_resume(cx);
                        cx.notify();
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseUpEvent, window, cx| {
                        if this.flick.scrolled() {
                            return;
                        }
                        let Some(ix) = this.hit(event.position) else {
                            return;
                        };
                        this.focus.focus(window);
                        if event.click_count > 1 {
                            this.play(ix, cx);
                            this.navigate(ix, cx);
                        } else {
                            this.select_only(ix, cx);
                            this.navigate(ix, cx);
                        }
                    }),
                )
                .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                    let target = this.hit(event.position);
                    if this.pointed != target {
                        this.pointed = target;
                        cx.notify();
                    }
                    if this.hovered != target {
                        this.hovered = target;
                        cx.notify();
                    }
                }))
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                    if !*hovered && this.hovered.is_some() {
                        this.hovered = None;
                        this.pointed = None;
                        cx.notify();
                    }
                }))
                .on_scroll_wheel(cx.listener(move |this, event: &ScrollWheelEvent, _, cx| {
                    this.touch_resume(cx);
                    // A notch arrives as 3 lines, so one notch moves one cover.
                    let delta = event.delta.pixel_delta(px(WHEEL_STEP / 3.0));
                    let along = f32::from(delta.along(axis));
                    let cross = f32::from(delta.along(axis.invert()));
                    let d = if along.abs() >= cross.abs() {
                        along
                    } else {
                        cross
                    };
                    this.wheel += d;
                    let mut goal = this.goal;
                    while this.wheel >= WHEEL_STEP {
                        goal += 1.;
                        this.wheel -= WHEEL_STEP;
                    }
                    while this.wheel <= -WHEEL_STEP {
                        goal -= 1.;
                        this.wheel += WHEEL_STEP;
                    }
                    let goal = goal.clamp(0., this.max_index());
                    if goal != this.goal {
                        this.goal = goal;
                        this.coasting = false;
                        this.publish_pending = true;
                        cx.notify();
                    }
                }))
                .child(
                    canvas(
                        {
                            let weak = cx.entity().downgrade();
                            move |bounds: Bounds<Pixels>, _, cx| {
                                if let Some(this) = weak.upgrade() {
                                    this.update(cx, |this, cx| {
                                        this.origin = bounds.origin;
                                        if this.size != bounds.size {
                                            this.size = bounds.size;
                                            cx.notify();
                                        }
                                    });
                                }
                            }
                        },
                        {
                            let flick = self.flick.clone();
                            let weak = cx.entity().downgrade();
                            move |_, _, window, _| {
                                preview::watch_pointer(
                                    weak.clone(),
                                    window,
                                    |this: &mut Self, here, cx| {
                                        if !here && this.pointed.take().is_some() {
                                            cx.notify();
                                        }
                                    },
                                );

                                let weak = weak.clone();
                                panel::flick_on_paint_axis(&flick, axis, window, move |dx, cx| {
                                    if let Some(this) = weak.upgrade() {
                                        this.update(cx, |this, cx| {
                                            let max = this.max_index();
                                            let step = this.step_px();
                                            this.pos = (this.pos - dx / step).clamp(0., max);
                                            cx.notify();
                                        });
                                    }
                                });
                            }
                        },
                    )
                    .absolute()
                    .size_full(),
                )
                .children(self.letter_rail(axis, cx))
                .children(panel::type_ahead_overlay(
                    &self.type_ahead,
                    self.type_ahead_at,
                ))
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
                        this.update(cx, |this, cx| {
                            if !this.selected.contains(&ix) {
                                this.select_only(ix, cx);
                            }
                        });
                        let ids: Vec<i64> = this.update(cx, |this, cx| this.ids_for(ix, cx));
                        let panel = weak.clone();
                        let state = this.read(cx).state.clone();
                        let menu = panel::track_actions(
                            menu,
                            state,
                            ids,
                            rox_i18n::t!("library-play"),
                            window,
                            cx,
                            move |_, cx| {
                                if let Some(this) = panel.upgrade() {
                                    this.update(cx, |this, cx| this.play(ix, cx));
                                }
                            },
                        );
                        let menu = match this
                            .read(cx)
                            .cell_artist(ix, cx)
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
                        this.update(cx, |this, cx| {
                            this.dropdown_menu(menu.separator(), window, cx)
                        })
                    }
                })
                .into_any_element()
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
    fn a_carousel_saved_without_the_animated_setting_always_plays() {
        let load = |value: serde_json::Value| -> ArtConfig {
            panel::config_from_info(&rox_dock::PanelInfo::panel(value))
        };
        assert_eq!(
            load(serde_json::json!({ "fill": true })).moves,
            Moves::Always
        );

        let saved = serde_json::to_value(ArtConfig::default()).unwrap();
        assert!(saved.get("moves").is_none(), "a saved one reads as it was");

        for moves in [Moves::Off, Moves::Hover] {
            let config = ArtConfig {
                moves,
                ..ArtConfig::default()
            };
            assert_eq!(load(serde_json::to_value(&config).unwrap()).moves, moves);
        }
    }

    #[test]
    fn what_plays_is_the_cover_pointed_at_or_the_one_in_front() {
        let always = Moves::Always;
        assert_eq!(meant(always, false, None, Some(7), 4), Some(4));
        assert_eq!(meant(always, false, Some(2), Some(4), 4), Some(2));

        assert_eq!(
            meant(always, true, None, Some(4), 5),
            None,
            "nothing starts mid-move"
        );
        assert_eq!(
            meant(always, true, None, Some(4), 4),
            Some(4),
            "one on its way to the front plays on"
        );
    }

    #[test]
    fn on_hover_only_the_cover_pointed_at_plays() {
        let hover = Moves::Hover;
        assert_eq!(meant(hover, false, Some(2), None, 4), Some(2));
        assert_eq!(meant(hover, false, None, Some(4), 4), None);
        assert_eq!(meant(hover, true, None, Some(4), 4), None);

        assert_eq!(meant(Moves::Off, false, Some(2), Some(2), 2), None);
    }

    #[test]
    fn builtin_presets_round_trip_through_the_dump() {
        let presets = builtin_presets();
        let keys: HashSet<_> = presets.iter().map(|(key, _)| *key).collect();
        assert_eq!(keys.len(), presets.len());

        for (key, config) in presets {
            let info = rox_dock::PanelInfo::panel(serde_json::to_value(&config).unwrap());
            let back: ArtConfig = panel::config_from_info(&info);

            assert_eq!(back.search, config.search, "{key}");
            assert_eq!(back.fill, config.fill, "{key}");
            assert_eq!(back.follow_playing, config.follow_playing, "{key}");
            assert_eq!(back.resume_playing, config.resume_playing, "{key}");
            assert_eq!(back.smooth_follow, config.smooth_follow, "{key}");
            assert_eq!(back.dim_playing, config.dim_playing, "{key}");
            assert_eq!(back.desaturate_playing, config.desaturate_playing, "{key}");
            assert_eq!(back.rounding, config.rounding, "{key}");
            assert_eq!(back.reflection, config.reflection, "{key}");
            assert_eq!(back.shadow, config.shadow, "{key}");
            assert_eq!(back.moves, config.moves, "{key}");
            assert_eq!(back.glow, config.glow, "{key}");
            assert!(back.disc_style == config.disc_style, "{key}");
            assert_eq!(back.perspective, config.perspective, "{key}");
            assert_eq!(back.tilt, config.tilt, "{key}");
            assert_eq!(back.spacing, config.spacing, "{key}");
            assert_eq!(back.stride, config.stride, "{key}");
            assert_eq!(back.visible, config.visible, "{key}");
            assert_eq!(back.recede, config.recede, "{key}");
            assert_eq!(back.letters, config.letters, "{key}");
            assert!(back.label == config.label, "{key}");
            assert_eq!(back.order, config.order, "{key}");
            assert_eq!(back.sort_button, config.sort_button, "{key}");
            assert!(back.chrome.title.is_none(), "{key}");
        }
    }
}
