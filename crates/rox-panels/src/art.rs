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
use rox_library::projection::{Projection, QUERY_FIELDS, QueryField};
use rox_panel_api::actions::{JumpToPlaying, TypeAheadNext, TypeAheadPrev};
use rox_panel_api::library_wait::{self, Face, LibraryWait};
use rox_panel_kit::config::{default_true, is_zero};
use rox_panel_kit::wall::{TILE_DIM_MAX, default_dim};
use serde::{Deserialize, Serialize};

use crate::assets::icons;
use crate::catalog::LibraryEvent;
use crate::design::{palette, tokens};
use crate::discs::{self, DiscCache, DiscShape, DiscStyle};
use crate::grid::LetterSide;
use crate::panel::{
    self, AppState, FlickState, PanelChrome, PanelSettings, Query, ResumeIdle, ScrubState, Section,
    toggle,
};
use crate::panel_settings;
use crate::query::search::{SearchBox, SearchEvent};
use crate::query::shared_query::{QueryFilter, QuerySource, SharedQueryEvent};
use crate::selection::SelectionEvent;
use crate::settings::ui as settings_ui;
use crate::thumbs::Thumb;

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

impl Default for ArtConfig {
    fn default() -> Self {
        ArtConfig {
            chrome: PanelChrome::default(),
            query: String::new(),
            search: false,
            query_source: QuerySource::default(),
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
    letters: Vec<(SharedString, usize)>,
    discs: DiscCache,
    search: Entity<SearchBox>,
    selected: HashSet<usize>,
    hovered: Option<usize>,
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
                if !matches!(event, LibraryEvent::Updated) {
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
        Some(
            self.cells
                .partition_point(|cell| cell.start <= view_ix)
                .saturating_sub(1),
        )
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

    /// Iterating the hits instead would split an album's scattered rows into duplicate covers.
    fn rebuild(&mut self, cx: &mut Context<Self>) {
        self.cells.clear();
        self.dimming.clear();
        self.selected.clear();

        self.centered = None;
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
        let has_projection = self.state.library.read(cx).projection().is_some();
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
        self.letters.clear();
        if let Some(projection) = self.state.library.read(cx).projection() {
            for (ix, cell) in self.cells.iter().enumerate() {
                let row = self.view[cell.start] as usize;

                let name = projection
                    .album_artists
                    .sort_key(projection.album_artist[row] as usize);
                let letter = panel::letter_initial(name);
                if self.letters.last().map(|(l, _)| l.as_ref()) != Some(letter.as_str()) {
                    self.letters.push((SharedString::from(letter), ix));
                }
            }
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

    fn art_path(&mut self, ix: usize, cx: &Context<Self>) -> Option<PathBuf> {
        if let Some(art) = self.cells.get(ix).and_then(|cell| cell.art.clone()) {
            return art;
        }
        let path = {
            let library = self.state.library.read(cx);
            let id = self.cells.get(ix).and_then(|cell| {
                let projection = library.projection()?;
                let row = *self.view.get(cell.start)?;

                if projection.resolve(row).untagged() {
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

    fn axis(&self) -> Axis {
        if self.config.vertical {
            Axis::Vertical
        } else {
            Axis::Horizontal
        }
    }

    fn frame(&self) -> (f32, f32) {
        let w = f32::from(self.size.width);
        let h = f32::from(self.size.height);
        if w <= 0. || h <= 0. {
            (FALLBACK_W, FALLBACK_H)
        } else {
            (w, h)
        }
    }

    fn hero_side(&self) -> f32 {
        let (w, h) = self.frame();
        let avail_h = h - LABEL_H;

        let (floor, sides) = if self.config.reflection {
            (1.0 + REFL, 1.0 + 2.0 * REFL)
        } else {
            (1.0, 1.0)
        };

        let cap = if self.config.fill {
            1.0
        } else {
            (0.42 * SHIFT0 / self.config.spacing.max(1.)).min(1.0)
        };
        match self.axis() {
            Axis::Horizontal => (avail_h * 0.9 / floor).min(w * cap),
            Axis::Vertical => (w * 0.86 / sides).min(avail_h * cap),
        }
        .max(48.)
    }

    fn step_px(&self) -> f32 {
        (self.hero_side() * self.config.stride / 100.).max(1.)
    }

    fn visible(&self) -> i64 {
        self.config.visible.max(1) as i64
    }

    fn receded(&self, ix: usize) -> bool {
        if self.hovered == Some(ix) || self.playing_ix == Some(ix) {
            return false;
        }
        self.config.dim_always || self.playing
    }

    fn dim_target(&self, ix: usize) -> f32 {
        if self.config.dim_playing && self.receded(ix) {
            1.0 - self.config.dim / TILE_DIM_MAX
        } else {
            1.0
        }
    }

    fn desaturated(&self, ix: usize) -> bool {
        self.config.desaturate_playing && self.receded(ix)
    }

    fn disc_of(
        &mut self,
        path: PathBuf,
        image: Arc<gpui::Image>,
        cx: &mut Context<Self>,
    ) -> Option<Arc<RenderImage>> {
        if let Some(disc) = self.discs.ready(&path) {
            return Some(disc);
        }
        let shape = match self.config.disc_style {
            DiscStyle::Cd => DiscShape::Cd,
            DiscStyle::Vinyl => DiscShape::Vinyl,
            DiscStyle::Off => return None,
        };
        if !self.discs.begin(&path) {
            return None;
        }
        cx.spawn(async move |this, cx| {
            let baked = cx
                .background_executor()
                .spawn(async move {
                    discs::bake_disc(&image.bytes, shape)
                        .map(|disc| Arc::new(RenderImage::new(vec![Frame::new(disc)])))
                })
                .await;
            this.update(cx, |this, cx| {
                this.discs.finish(&path, baked);
                cx.notify();
            })
            .ok();
        })
        .detach();
        None
    }

    fn quad_canvas(
        quad: [[f32; 2]; 4],
        image: Option<Arc<gpui::Image>>,
        bake: Option<Arc<RenderImage>>,
        grayscale: bool,
        fade: [f32; 4],
        wash: gpui::Hsla,
        flip: Option<Axis>,
    ) -> AnyElement {
        canvas(
            |_, _, _| (),
            move |bounds: Bounds<Pixels>, _, window, cx| {
                let full = Bounds {
                    origin: point(0., 0.),
                    size: size(1., 1.),
                };
                let data = match &bake {
                    Some(bake) => Some((bake.clone(), full)),
                    None => image.as_ref().and_then(|image| {
                        ImageSource::from(image.clone())
                            .use_data(None, window, cx)
                            .and_then(|result| result.ok())
                            .map(|data| {
                                let source = square_source(&data);
                                (data, source)
                            })
                    }),
                };
                let Some((data, mut source)) = data else {
                    return;
                };

                match flip {
                    Some(Axis::Horizontal) => {
                        source.origin.y += source.size.height;
                        source.size.height = -source.size.height;
                    }
                    Some(Axis::Vertical) => {
                        source.origin.x += source.size.width;
                        source.size.width = -source.size.width;
                    }
                    None => {}
                }
                let corners = quad
                    .map(|[x, y]| gpui::point(bounds.origin.x + px(x), bounds.origin.y + px(y)));
                let _ = window.paint_image_quad(corners, source, data, 0, grayscale, fade, wash);
            },
        )
        .absolute()
        .size_full()
        .into_any_element()
    }

    fn warm_discs(&mut self, cx: &mut Context<Self>) {
        if self.config.disc_style == DiscStyle::Off {
            return;
        }
        let last = self.cells.len().saturating_sub(1) as i64;
        let reach = self.visible() + WARM;
        let center = self.pos.round() as i64;
        let lo = (center - reach).clamp(0, last);
        let hi = (center + reach).clamp(0, last);

        let mut window: Vec<i64> = (lo..=hi).collect();
        window.sort_by_key(|ix| (ix - center).abs());
        for ix in window {
            let ix = ix as usize;
            let Some(path) = self.art_path(ix, cx) else {
                continue;
            };
            let Thumb::Ready(image) = self
                .state
                .thumbs
                .update(cx, |thumbs, cx| thumbs.get(&path, cx))
            else {
                continue;
            };
            self.disc_of(path, image, cx);
        }
    }

    fn set_disc_style(&mut self, style: DiscStyle, cx: &mut Context<Self>) {
        if self.config.disc_style != style {
            self.config.disc_style = style;
            self.discs.clear();
        }
        cx.notify();
    }

    fn edge_fade(&self, a: f32) -> f32 {
        let depth = self.visible() as f32;
        ((depth + EDGE_FADE - a) / EDGE_FADE).clamp(0., 1.)
    }

    fn recede(&self, a: f32) -> f32 {
        let depth = self.visible() as f32;
        let back = (self.config.recede / 100.).clamp(0., 1.);
        1.0 - (1.0 - (1.0 - back) * (a / depth)).clamp(back, 1.0)
    }

    fn outline(&self, d: f32, hero: f32, cx_px: f32, cy_px: f32) -> [[f32; 2]; 4] {
        if self.config.perspective {
            return self.quad(d, hero, cx_px, cy_px);
        }
        let p = self.placement(d, hero, cx_px, cy_px);
        [
            [p.left, p.top],
            [p.left + p.w, p.top],
            [p.left + p.w, p.top + p.h],
            [p.left, p.top + p.h],
        ]
    }

    fn hit(&self, at: gpui::Point<Pixels>) -> Option<usize> {
        let p = [
            f32::from(at.x - self.origin.x),
            f32::from(at.y - self.origin.y),
        ];
        self.hits
            .iter()
            .find(|(_, quad)| inside(quad, p))
            .map(|(ix, _)| *ix)
    }

    fn placement(&self, d: f32, hero: f32, cx_px: f32, cy_px: f32) -> Placement {
        let a = d.abs();
        let scale = SHRINK.powf(a).max(MIN_SCALE);

        let turn = if self.config.perspective {
            a.clamp(0., 1.)
        } else {
            0.
        };
        let side = hero * scale;
        let off = self.offset_units(d) * hero;
        let (cover_x, cover_y, w, h) = match self.axis() {
            Axis::Horizontal => (cx_px + off, cy_px, side, side),
            Axis::Vertical => (cx_px, cy_px + off, side, side),
        };
        Placement {
            left: cover_x - w / 2.0,
            top: cover_y - h / 2.0,
            w,
            h,
            fade: self.edge_fade(a),
            recede: self.recede(a),
            turn,
        }
    }

    fn quad(&self, d: f32, hero: f32, cx_px: f32, cy_px: f32) -> [[f32; 2]; 4] {
        let a = d.abs();
        let scale = SHRINK.powf(a).max(MIN_SCALE);
        let half = hero * scale / 2.0;
        let theta = self.config.tilt.to_radians() * a.clamp(0., 1.) * d.signum();
        let (sin, cos) = theta.sin_cos();
        let focal = hero * FOCAL;
        let off = self.offset_units(d) * hero;

        let edge = |u: f32| {
            let s = focal / (focal + u * sin);

            let s = s.min(hero / 2.0 / half);
            (u * cos * s, half * s)
        };
        let (near, near_half) = edge(-half);
        let (far, far_half) = edge(half);
        match self.axis() {
            Axis::Horizontal => {
                let cx0 = cx_px + off;
                [
                    [cx0 + near, cy_px - near_half],
                    [cx0 + far, cy_px - far_half],
                    [cx0 + far, cy_px + far_half],
                    [cx0 + near, cy_px + near_half],
                ]
            }
            Axis::Vertical => {
                let cy0 = cy_px + off;
                [
                    [cx_px - near_half, cy0 + near],
                    [cx_px + near_half, cy0 + near],
                    [cx_px + far_half, cy0 + far],
                    [cx_px - far_half, cy0 + far],
                ]
            }
        }
    }

    fn offset_units(&self, d: f32) -> f32 {
        let s = d.signum();
        let a = d.abs();
        let shift = self.config.spacing / 100.;
        if a <= 1.0 {
            s * shift * a
        } else {
            s * (shift + self.config.stride / 100. * (a - 1.0))
        }
    }

    fn placeholder() -> AnyElement {
        div()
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
            .into_any_element()
    }

    fn cover(
        &mut self,
        ix: usize,
        d: f32,
        hero: f32,
        cx_px: f32,
        cy_px: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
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
        let Placement {
            left: flat_left,
            top: flat_top,
            w: flat_w,
            h: flat_h,
            fade,
            recede,
            turn,
        } = self.placement(d, hero, cx_px, cy_px);
        let opacity = fade * dim;

        let scrim = 1.0 - (1.0 - turn * TURN_SCRIM) * (1.0 - recede);
        let wash = palette::alpha(palette::bg_root(), (scrim * 255.) as u8);
        let disc_on = self.config.disc_style != DiscStyle::Off;
        let persp = self.config.perspective;

        let quad = persp.then(|| self.quad(d, hero, cx_px, cy_px));
        let (left, top, w, h) = match &quad {
            Some(quad) => quad_aabb(quad),
            None => (flat_left, flat_top, flat_w, flat_h),
        };

        let radius = if persp {
            px(0.)
        } else if disc_on {
            px(w.min(h) / 2.)
        } else {
            px(w.min(h) * (self.config.rounding / 200.))
        };
        let is_hero = d.abs() < 0.5;

        let path = self.art_path(ix, cx);
        let thumb = match &path {
            Some(path) => self
                .state
                .thumbs
                .update(cx, |thumbs, cx| thumbs.get(path, cx)),
            None => Thumb::Missing,
        };

        let baked = if disc_on {
            match (&thumb, &path) {
                (Thumb::Ready(image), Some(path)) => self.disc_of(path.clone(), image.clone(), cx),
                _ => None,
            }
            .or_else(|| discs::blank_disc(self.config.disc_style))
        } else {
            None
        };
        let fit = ObjectFit::Cover;
        let desaturated = self.desaturated(ix);
        let disc_shown = baked.is_some();

        let has_content = disc_shown || matches!(thumb, Thumb::Ready(_));
        let quad_painted = quad.is_some() && has_content;
        let content: AnyElement = match (quad, thumb, baked) {
            (Some(quad), _, Some(bake)) => {
                let rel = quad.map(|[x, y]| [x - left, y - top]);
                Self::quad_canvas(
                    rel,
                    None,
                    Some(bake),
                    desaturated,
                    [1.; 4],
                    wash.into(),
                    None,
                )
            }
            (Some(quad), Thumb::Ready(image), None) => {
                let rel = quad.map(|[x, y]| [x - left, y - top]);
                Self::quad_canvas(
                    rel,
                    Some(image),
                    None,
                    desaturated,
                    [1.; 4],
                    wash.into(),
                    None,
                )
            }

            (None, _, Some(disc)) => img(disc)
                .size_full()
                .object_fit(ObjectFit::Fill)
                .grayscale(desaturated)
                .into_any_element(),
            (None, Thumb::Ready(image), None) => img(image)
                .size_full()
                .overflow_hidden()
                .object_fit(fit)
                .grayscale(desaturated)
                .rounded(radius)
                .into_any_element(),
            _ => Self::placeholder(),
        };
        div()
            .id(ix)
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(w))
            .h(px(h))
            .overflow_hidden()
            .rounded(radius)
            .when(!disc_shown && !quad_painted, |el| {
                el.bg(palette::bg_elevated())
            })
            .opacity(opacity)
            .when(self.config.shadow, |el| {
                el.shadow(vec![BoxShadow {
                    color: hsla(0., 0., 0., 0.35),
                    offset: point(px(0.), px(h * 0.05)),
                    blur_radius: px(h * 0.10),
                    spread_radius: px(0.),
                }])
            })
            // gpui hands a turned cover's whole box the pointer, so the shelf tests outlines instead.
            .cursor_pointer()
            .child(content)
            .when(!quad_painted && has_content && scrim > 0.008, |d| {
                d.child(div().absolute().inset_0().rounded(radius).bg(wash))
            })
            .when(is_hero && self.selected.contains(&ix), |d| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .border_2()
                        .rounded(radius)
                        .border_color(palette::accent()),
                )
            })
            .into_any_element()
    }

    fn reflection(
        &mut self,
        ix: usize,
        d: f32,
        hero: f32,
        cx_px: f32,
        cy_px: f32,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let path = self.art_path(ix, cx)?;
        let thumb = self
            .state
            .thumbs
            .update(cx, |thumbs, cx| thumbs.get(&path, cx));
        let image = match thumb {
            Thumb::Ready(image) => Some(image),
            _ => None,
        };
        let Placement {
            left,
            top,
            w,
            h,
            fade,
            recede,
            turn: _,
        } = self.placement(d, hero, cx_px, cy_px);

        let wash = palette::alpha(palette::bg_root(), (recede * 255.) as u8).into();

        let dim = self
            .cells
            .get(ix)
            .and_then(|cell| cell.dim)
            .unwrap_or_else(|| self.dim_target(ix));

        let disc_on = self.config.disc_style != DiscStyle::Off;
        let baked = if disc_on {
            self.discs
                .ready(&path)
                .or_else(|| discs::blank_disc(self.config.disc_style))
        } else {
            None
        };
        if baked.is_none() && image.is_none() {
            return None;
        }
        let quad = if self.config.perspective {
            self.quad(d, hero, cx_px, cy_px)
        } else {
            [
                [left, top],
                [left + w, top],
                [left + w, top + h],
                [left, top + h],
            ]
        };

        let spent = 1.0 - 1.0 / REFL;
        let desaturated = self.desaturated(ix);

        let axis = self.axis();
        let (clip_lo, clip_hi) = if d.abs() > 0.5 {
            let occluder = self.quad(d - d.signum(), hero, cx_px, cy_px);
            let (ol, ot, ow, oh) = quad_aabb(&occluder);
            match axis {
                Axis::Horizontal if d > 0. => (ol + ow, f32::INFINITY),
                Axis::Horizontal => (f32::NEG_INFINITY, ol),
                Axis::Vertical if d > 0. => (ot + oh, f32::INFINITY),
                Axis::Vertical => (f32::NEG_INFINITY, ot),
            }
        } else {
            (f32::NEG_INFINITY, f32::INFINITY)
        };

        let mirror_el = |mirror: [[f32; 2]; 4], fade_corners: [f32; 4]| {
            let (rl, rt, rw, rh) = quad_aabb(&mirror);
            let (mut cl, mut ct, mut cw, mut ch) = (rl, rt, rw, rh);
            match axis {
                Axis::Horizontal => {
                    let left = rl.max(clip_lo);
                    let right = (rl + rw).min(clip_hi);
                    cl = left;
                    cw = right - left;
                }
                Axis::Vertical => {
                    let top = rt.max(clip_lo);
                    let bottom = (rt + rh).min(clip_hi);
                    ct = top;
                    ch = bottom - top;
                }
            }
            if cw <= 0. || ch <= 0. {
                return None;
            }
            let rel = mirror.map(|[x, y]| [x - cl, y - ct]);
            Some(
                div()
                    .absolute()
                    .left(px(cl))
                    .top(px(ct))
                    .w(px(cw))
                    .h(px(ch))
                    .overflow_hidden()
                    .child(Self::quad_canvas(
                        rel,
                        image.clone(),
                        baked.clone(),
                        desaturated,
                        fade_corners,
                        wash,
                        Some(axis),
                    )),
            )
        };
        let element = match axis {
            Axis::Horizontal => mirror_el(
                [
                    [quad[3][0], quad[3][1] + REFL_GAP],
                    [quad[2][0], quad[2][1] + REFL_GAP],
                    [quad[2][0], 2. * quad[2][1] - quad[1][1] + REFL_GAP],
                    [quad[3][0], 2. * quad[3][1] - quad[0][1] + REFL_GAP],
                ],
                [1., 1., spent, spent],
            )
            .map(|el| el.into_any_element()),
            Axis::Vertical => {
                let left = mirror_el(
                    [
                        [2. * quad[0][0] - quad[1][0] - REFL_GAP, quad[0][1]],
                        [quad[0][0] - REFL_GAP, quad[0][1]],
                        [quad[3][0] - REFL_GAP, quad[3][1]],
                        [2. * quad[3][0] - quad[2][0] - REFL_GAP, quad[3][1]],
                    ],
                    [spent, 1., 1., spent],
                );
                let right = mirror_el(
                    [
                        [quad[1][0] + REFL_GAP, quad[1][1]],
                        [2. * quad[1][0] - quad[0][0] + REFL_GAP, quad[1][1]],
                        [2. * quad[2][0] - quad[3][0] + REFL_GAP, quad[2][1]],
                        [quad[2][0] + REFL_GAP, quad[2][1]],
                    ],
                    [1., spent, spent, 1.],
                );
                if left.is_none() && right.is_none() {
                    None
                } else {
                    Some(
                        div()
                            .absolute()
                            .inset_0()
                            .when_some(left, |el, mirror| el.child(mirror))
                            .when_some(right, |el, mirror| el.child(mirror))
                            .into_any_element(),
                    )
                }
            }
        };
        let element = element?;
        Some(
            div()
                .absolute()
                .inset_0()
                .opacity(fade * dim * REFL_OP)
                .child(element)
                .into_any_element(),
        )
    }

    fn glow(&self, hero: f32, cx_px: f32, cy_px: f32) -> AnyElement {
        let side = hero * 0.9;
        div()
            .absolute()
            .left(px(cx_px - side / 2.))
            .top(px(cy_px - side / 2.))
            .w(px(side))
            .h(px(side))
            .rounded_full()
            .shadow(vec![BoxShadow {
                color: palette::alpha(palette::accent(), 0x40).into(),
                offset: point(px(0.), px(0.)),
                blur_radius: px(hero * 0.45),
                spread_radius: px(hero * 0.08),
            }])
            .into_any_element()
    }

    fn label(&self, ix: usize, pos: LabelPos, below: f32, rail: bool, cx: &App) -> Div {
        let (album, album_reading, artist, artist_reading) = {
            let library = self.state.library.read(cx);
            match (self.cells.get(ix), library.projection()) {
                (Some(cell), Some(projection)) => self
                    .view
                    .get(cell.start)
                    .map(|&row| {
                        let v = projection.resolve(row);

                        let (artist, artist_sort) = if v.album_artist.is_empty() {
                            (v.artist, v.artist_sort)
                        } else {
                            (v.album_artist, v.album_artist_sort)
                        };
                        (
                            SharedString::from(v.album.to_string()),
                            SharedString::from(v.album_sort.to_string()),
                            SharedString::from(artist.to_string()),
                            SharedString::from(artist_sort.to_string()),
                        )
                    })
                    .unwrap_or_default(),
                _ => Default::default(),
            }
        };
        let readings = crate::settings::show_readings();
        let has_text = !album.is_empty() || !artist.is_empty();
        let anchor = div().absolute().left_0().right_0();
        let anchor = match pos {
            LabelPos::Top => anchor.top(px(if rail { 22. } else { 6. })),
            LabelPos::Center => anchor.top(px(below)),
            LabelPos::Bottom | LabelPos::Hidden => anchor.bottom(px(if rail { 22. } else { 6. })),
        };
        anchor.flex().flex_col().items_center().when(has_text, |d| {
            d.child(
                div()
                    .max_w(relative(0.9))
                    .px(tokens::SPACE_SM)
                    .py(tokens::SPACE_XS)
                    .rounded(tokens::RADIUS)
                    .bg(palette::alpha(palette::bg_root(), 0xB0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .when(!album.is_empty(), |d| {
                        d.child(
                            div()
                                .max_w(relative(1.0))
                                .truncate()
                                .text_color(palette::text_bright())
                                .child(panel::named(&album, &album_reading, readings)),
                        )
                    })
                    .when(!artist.is_empty(), |d| {
                        d.child(
                            div()
                                .max_w(relative(1.0))
                                .truncate()
                                .text_xs()
                                .text_color(palette::text_secondary())
                                .child(panel::named(&artist, &artist_reading, readings)),
                        )
                    }),
            )
        })
    }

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

    fn letter_rail(&self, axis: Axis, cx: &mut Context<Self>) -> Option<Div> {
        if !self.config.letters {
            return None;
        }
        let center = self.pos.round().max(0.) as usize;
        let active = self
            .letters
            .iter()
            .rposition(|&(_, ix)| ix <= center)
            .unwrap_or(0);
        let start = self.config.letters_side == LetterSide::Start;
        let rail = panel::letter_rail(
            &self.letters,
            active,
            axis == Axis::Horizontal,
            self.config.letters_compact,
            |this: &mut Self, first, cx| {
                this.touch_resume(cx);
                this.navigate(first, cx);
            },
            cx,
        )?;
        Some(if axis == Axis::Horizontal {
            let rail = div().absolute().left_0().right_0().child(rail);
            if start {
                rail.top(tokens::SPACE_XS)
            } else {
                rail.bottom(tokens::SPACE_XS)
            }
        } else {
            let rail = div().absolute().top_0().bottom_0().child(rail);
            if start {
                rail.left(tokens::SPACE_XS)
            } else {
                rail.right(tokens::SPACE_XS)
            }
        })
    }
}

impl PanelSettings for ArtPanel {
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

    fn behavior_section(
        &mut self,
        q: &Query,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Section> {
        let dim_playing = self.config.dim_playing;
        let desaturate_playing = self.config.desaturate_playing;

        let layout = Section::new(
            q,
            icons::COLUMNS_2,
            rox_i18n::t!("art-layout-section"),
            None,
            |rows| {
                rows.keyed(
                    "art-vertical-layout",
                    &["orientation", "column", "row"],
                    toggle(
                        self.config.vertical,
                        |this: &mut Self, on, cx| this.set_orientation(on, cx),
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
                    rox_i18n::t!("art-follow-description"),
                    |this: &mut Self, on, cx| {
                        this.config.follow_playing = on;
                        if on {
                            this.follow_playing(cx);
                        }
                        cx.notify();
                    },
                    self.config.resume_playing,
                    rox_i18n::t!("art-resume-description"),
                    |this: &mut Self, on, cx| {
                        this.config.resume_playing = on;
                        cx.notify();
                    },
                    self.config.smooth_follow,
                    rox_i18n::t!("art-smooth-description"),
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
                rows.row(
                    rox_i18n::t!("grid-dim-while-playing"),
                    Some(rox_i18n::t!("art-dim-while-playing")),
                    toggle(
                        self.config.dim_playing,
                        |this: &mut Self, on, cx| {
                            this.config.dim_playing = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .when(dim_playing, |rows| {
                    rows.keyed(
                        "grid-dim-amount",
                        &["fade", "brightness"],
                        settings_ui::scalar(
                            &self.dim_scrub,
                            &self.value_edit,
                            self.config.dim,
                            settings_ui::span(0., TILE_DIM_MAX, "%").hard(),
                            |this: &mut Self, value, cx| {
                                this.config.dim = value;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                })
                .row(
                    rox_i18n::t!("grid-desaturate"),
                    Some(rox_i18n::t!("art-desaturate")),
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
                    rows.row(
                        rox_i18n::t!("grid-always"),
                        Some(rox_i18n::t!("art-always")),
                        toggle(
                            self.config.dim_always,
                            |this: &mut Self, on, cx| {
                                this.config.dim_always = on;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                })
            },
        );

        vec![layout, search, tracking, dimming]
    }

    fn appearance_section(
        &mut self,
        q: &Query,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Section> {
        let rounding = self.config.rounding;
        let perspective = self.config.perspective;
        let disc_style = self.config.disc_style;
        let letters = self.config.letters;
        let axis = self.axis();
        vec![Section::new(
            q,
            icons::IMAGE,
            rox_i18n::t!("art-covers-section"),
            None,
            |rows| {
                rows.keyed(
                    "art-perspective",
                    &["3d", "tilt", "flat"],
                    toggle(
                        self.config.perspective,
                        |this: &mut Self, on, cx| {
                            this.config.perspective = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .when(perspective, |rows| {
                    rows.keyed(
                        "art-tilt",
                        &["angle", "turn", "degrees"],
                        settings_ui::scalar(
                            &self.tilt_scrub,
                            &self.value_edit,
                            self.config.tilt,
                            settings_ui::span(-TILT_MAX, TILT_MAX, "°").hard(),
                            |this: &mut Self, value, cx| {
                                this.config.tilt = value;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                })
                .keyed(
                    "art-fill-panel",
                    &["stretch", "edge", "clip"],
                    toggle(
                        self.config.fill,
                        |this: &mut Self, on, cx| {
                            this.config.fill = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "art-spacing",
                    &["gap", "shelf", "distance"],
                    settings_ui::scalar(
                        &self.spacing_scrub,
                        &self.value_edit,
                        self.config.spacing,
                        settings_ui::span(SHIFT_MIN, SHIFT_MAX, "%").hard(),
                        |this: &mut Self, value, cx| {
                            this.config.spacing = value;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "art-stride",
                    &["step", "gap", "shelf"],
                    settings_ui::scalar(
                        &self.stride_scrub,
                        &self.value_edit,
                        self.config.stride,
                        settings_ui::span(STEP_MIN, STEP_MAX, "%").hard(),
                        |this: &mut Self, value, cx| {
                            this.config.stride = value;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "art-recede",
                    &["depth", "fade", "distance"],
                    settings_ui::scalar(
                        &self.recede_scrub,
                        &self.value_edit,
                        self.config.recede,
                        settings_ui::span(0., 100., "%").hard(),
                        |this: &mut Self, value, cx| {
                            this.config.recede = value;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "art-visible",
                    &["count", "shelf", "neighbors"],
                    settings_ui::scalar(
                        &self.visible_scrub,
                        &self.value_edit,
                        self.config.visible as f32,
                        settings_ui::span(1., VIS_MAX, "").hard(),
                        |this: &mut Self, value, cx| {
                            this.config.visible = value.round().clamp(1., VIS_MAX) as u8;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed("art-disc-style", &["cd", "vinyl", "disc"], {
                    let styles: Vec<_> = discs::DISC_STYLES
                        .iter()
                        .map(|(key, style)| (rox_i18n::t!(*key), *style))
                        .collect();
                    panel::choices_shared(
                        &styles,
                        self.config.disc_style,
                        |this: &mut Self, style, cx| this.set_disc_style(style, cx),
                        cx,
                    )
                })
                .when(disc_style == DiscStyle::Off && !perspective, |rows| {
                    rows.row(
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
                })
                .keyed(
                    "art-reflections",
                    &["mirror", "floor"],
                    toggle(
                        self.config.reflection,
                        |this: &mut Self, on, cx| {
                            this.config.reflection = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "art-shadows",
                    &["drop shadow"],
                    toggle(
                        self.config.shadow,
                        |this: &mut Self, on, cx| {
                            this.config.shadow = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "art-glow",
                    &["highlight", "bloom"],
                    toggle(
                        self.config.glow,
                        |this: &mut Self, on, cx| {
                            this.config.glow = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "art-label-position",
                    &["caption", "title", "name"],
                    panel::choices_shared(
                        &[
                            (rox_i18n::t!("valign-top"), LabelPos::Top),
                            (rox_i18n::t!("valign-middle"), LabelPos::Center),
                            (rox_i18n::t!("valign-bottom"), LabelPos::Bottom),
                            (rox_i18n::t!("arrange-hidden"), LabelPos::Hidden),
                        ],
                        self.config.label,
                        |this: &mut Self, pos, cx| {
                            this.config.label = pos;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "art-letter-rail",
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
            },
        )]
    }
}

impl QueryFilter for ArtPanel {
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
            .key_context(panel::panel_nav_context(
                &self.type_ahead,
                self.type_ahead_at,
            ))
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
        let phase = self.state.library.read(cx).phase();
        let searching =
            !self.effective_query(cx).is_empty() || !self.effective_filter(cx).is_empty();
        let face = library_wait::face(phase, !self.cells.is_empty(), searching);
        let content: AnyElement = if face == Face::Wait {
            library_wait::wait(&self.wait).into_any_element()
        } else if let Face::Prompt { folders } = face {
            library_wait::prompt(folders, &self.state.library).into_any_element()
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
                    if this.hovered != target {
                        this.hovered = target;
                        cx.notify();
                    }
                }))
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                    if !*hovered && this.hovered.is_some() {
                        this.hovered = None;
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
                        let menu = menu.item(
                            PopupMenuItem::new(rox_i18n::t!("library-play"))
                                .icon(Icon::default().path(icons::PLAY))
                                .on_click(move |_, _, cx| {
                                    if let Some(this) = panel.upgrade() {
                                        this.update(cx, |this, cx| this.play(ix, cx));
                                    }
                                }),
                        );

                        let state = this.read(cx).state.clone();
                        let copy_ids = ids.clone();
                        let files = state.library.read(cx).local_ids(&ids);
                        let has_files = !files.is_empty();
                        let reveal = files.first().copied();
                        let convert_state = state.clone();
                        let convert_ids = files.clone();
                        let menu = menu.when(has_files, |menu| {
                            menu.item(
                                PopupMenuItem::new(rox_i18n::t!("art-edit-tags"))
                                    .icon(Icon::default().path(icons::PENCIL))
                                    .on_click(move |_, _, cx| {
                                        rox_panel_api::openers::tags_editor(
                                            state.clone(),
                                            files.clone(),
                                            cx,
                                        );
                                    }),
                            )
                        });

                        let menu = if has_files && rox_panel_api::openers::convert_available() {
                            menu.item(
                                PopupMenuItem::new(rox_i18n::t!("art-convert"))
                                    .icon(Icon::default().path(icons::AUDIO_LINES))
                                    .on_click(move |_, _, cx| {
                                        rox_panel_api::openers::convert_dialog(
                                            convert_state.clone(),
                                            convert_ids.clone(),
                                            cx,
                                        );
                                    }),
                            )
                        } else {
                            menu
                        };
                        let menu = panel::copy_ids_submenu(
                            menu,
                            this.read(cx).state.clone(),
                            copy_ids,
                            window,
                            cx,
                        );
                        let menu = panel::reveal_item(menu, this.read(cx).state.clone(), reveal);
                        let menu = match this
                            .read(cx)
                            .cell_artist(ix, cx)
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
            assert!(back.chrome.title.is_none(), "{key}");
        }
    }
}
