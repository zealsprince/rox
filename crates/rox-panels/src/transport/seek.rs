use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::Instant;

use gpui::{
    AnyElement, AnyWindowHandle, App, Background, Bounds, Context, Corners, Div, Entity,
    EventEmitter, FocusHandle, Focusable, FontFeatures, MouseButton, MouseMoveEvent, Pixels,
    Stateful, Subscription, WeakEntity, Window, canvas, div, fill, linear_color_stop,
    linear_gradient, point, prelude::*, px, relative, size,
};
use gpui_component::menu::{ContextMenuExt, PopupMenu};
use gpui_component::tooltip::Tooltip;
use rox_dock::{Panel, PanelEvent, TabPanel};
use rox_library::bookmarks::Bookmark;
use rox_library::cue::{Origin, TrackKey};
use rox_panel_api::piece_actions::{ActionSlots, PieceActions, PieceSlot};
use rox_panel_api::{cue_ui, position_bound};
use rox_playback::{LiveGap, LiveMark, Shift, StreamState};
use rox_services::cues::{Cue, CuesChanged};
use rox_services::plugins::{self, Chapter};
use serde::{Deserialize, Serialize};

use crate::assets::icons;
use crate::bookmark_ui;
use crate::catalog::LibraryEvent;
use crate::design::{palette, tokens};
use crate::panel::{
    self, AppState, DividerStyle, GapLength, PageBody, PanelChrome, PanelSettings, Query,
    ScrubState, Section, ValueEdit,
};
use crate::panel_settings;
use crate::player::{Player, PlayerView, fmt_time, fmt_time_padded, fmt_time_precise, song_clock};
use crate::settings::ui as settings_ui;

use super::{default_true, transport_panel};

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SeekItem {
    Elapsed,
    Strip,
    Ending,
    Duration,
    Spacer(GapLength),
    Divider(DividerStyle),
    Break,
}

impl SeekItem {
    /// How its action is saved. The strip has none, since every press on it is a seek.
    fn action_slot(self) -> Option<PieceSlot> {
        match self {
            SeekItem::Elapsed => Some(PieceSlot::readout("elapsed")),
            SeekItem::Ending => Some(PieceSlot::readout("ending")),
            SeekItem::Duration => Some(PieceSlot::readout("duration")),

            SeekItem::Strip | SeekItem::Spacer(_) | SeekItem::Divider(_) | SeekItem::Break => None,
        }
    }
}

impl panel::ArrangeItem for SeekItem {
    fn catalog() -> &'static [panel::ArrangeSpec<Self>] {
        ITEMS
    }
}

const ITEMS: &[panel::ArrangeSpec<SeekItem>] = &[
    panel::ArrangeSpec {
        key: "seek-item-elapsed",
        icon: Some(icons::CLOCK),
        value: SeekItem::Elapsed,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "seek-item-strip",
        icon: Some(icons::AUDIO_LINES),
        value: SeekItem::Strip,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "seek-item-ending",
        icon: Some(icons::CLOCK),
        value: SeekItem::Ending,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "seek-item-duration",
        icon: Some(icons::CLOCK),
        value: SeekItem::Duration,
        repeats: false,
        variants: &[],
    },
    rox_panel_api::spacer_spec!(SeekItem::Spacer),
    rox_panel_api::divider_spec!(SeekItem::Divider),
];

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum LeadIn {
    #[default]
    Dashed,
    Faint,
    Hidden,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(from = "SeekConfigDump")]
pub struct SeekConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    pub show_total: bool,
    pub precise: bool,
    pub scrobble_marker: bool,
    pub bookmarks: bool,
    pub thickness: f32,
    pub rounding: f32,
    pub playhead: bool,
    pub playhead_width: f32,
    pub playhead_full: bool,
    pub playhead_max: f32,
    pub live_lead_in: LeadIn,
    pub live_dash_len: f32,
    pub live_sweep: bool,

    #[serde(serialize_with = "panel::serialize_items")]
    pub items: Vec<SeekItem>,
    /// The command a double-click on each piece runs.
    #[serde(default, skip_serializing_if = "PieceActions::is_empty")]
    pub piece_actions: PieceActions,
}

impl Default for SeekConfig {
    fn default() -> Self {
        SeekConfig {
            chrome: PanelChrome::default(),
            show_total: false,
            precise: false,
            scrobble_marker: false,
            bookmarks: true,
            thickness: tokens::SEEK_STRIP_H,
            rounding: 0.0,
            playhead: true,
            playhead_width: tokens::PLAYHEAD_W,
            playhead_full: true,
            playhead_max: 0.0,
            live_lead_in: LeadIn::default(),
            live_dash_len: DASH_LEN_DEFAULT,
            live_sweep: false,
            items: vec![SeekItem::Elapsed, SeekItem::Strip, SeekItem::Ending],
            piece_actions: PieceActions::default(),
        }
    }
}

pub fn builtin_presets() -> Vec<(&'static str, SeekConfig)> {
    vec![
        (
            "seek-preset-hairline",
            SeekConfig {
                thickness: 2.0,
                playhead: false,
                bookmarks: false,
                items: vec![SeekItem::Strip],
                ..SeekConfig::default()
            },
        ),
        (
            "seek-preset-stacked",
            SeekConfig {
                thickness: 4.0,
                rounding: 2.0,
                playhead_full: false,
                playhead_width: 3.0,
                items: vec![
                    SeekItem::Strip,
                    SeekItem::Break,
                    SeekItem::Elapsed,
                    SeekItem::Spacer(GapLength::Stretch),
                    SeekItem::Ending,
                ],
                ..SeekConfig::default()
            },
        ),
        (
            "seek-preset-pill",
            SeekConfig {
                thickness: 12.0,
                rounding: 6.0,
                playhead: false,
                show_total: true,
                ..SeekConfig::default()
            },
        ),
    ]
}

#[derive(Deserialize)]
struct SeekConfigDump {
    #[serde(flatten)]
    chrome: PanelChrome,
    #[serde(default)]
    show_total: bool,
    #[serde(default)]
    precise: bool,
    #[serde(default)]
    scrobble_marker: bool,
    #[serde(default = "default_true")]
    bookmarks: bool,
    #[serde(default = "default_thickness")]
    thickness: f32,
    #[serde(default)]
    rounding: f32,
    #[serde(default = "default_true")]
    playhead: bool,
    #[serde(default = "default_playhead_width")]
    playhead_width: f32,
    #[serde(default = "default_true")]
    playhead_full: bool,
    #[serde(default)]
    playhead_max: f32,
    #[serde(default)]
    live_lead_in: LeadIn,
    #[serde(default = "default_dash_len")]
    live_dash_len: f32,
    #[serde(default)]
    live_sweep: bool,
    #[serde(default)]
    items: Option<Vec<panel::SavedItem<SeekItem>>>,
    #[serde(default)]
    piece_actions: PieceActions,
    #[serde(default = "default_true")]
    timings: bool,
}

fn default_thickness() -> f32 {
    tokens::SEEK_STRIP_H
}

fn default_playhead_width() -> f32 {
    tokens::PLAYHEAD_W
}

const DASH_LEN_DEFAULT: f32 = 4.0;
const DASH_LEN_MIN: f32 = 1.0;
const DASH_LEN_MAX: f32 = 24.0;

fn default_dash_len() -> f32 {
    DASH_LEN_DEFAULT
}

impl From<SeekConfigDump> for SeekConfig {
    fn from(dump: SeekConfigDump) -> Self {
        let items = dump
            .items
            .map(|items| items.into_iter().map(|item| item.0).collect::<Vec<_>>());
        let items = match items {
            Some(items) => items
                .split(|i| matches!(i, SeekItem::Break))
                .map(|row| panel::dedup(ITEMS, row.to_vec()))
                .collect::<Vec<_>>()
                .join(&SeekItem::Break),
            None if dump.timings => {
                vec![SeekItem::Elapsed, SeekItem::Strip, SeekItem::Ending]
            }
            None => vec![SeekItem::Strip],
        };
        SeekConfig {
            chrome: dump.chrome,
            show_total: dump.show_total,
            precise: dump.precise,
            scrobble_marker: dump.scrobble_marker,
            bookmarks: dump.bookmarks,
            thickness: dump.thickness,
            rounding: dump.rounding,
            playhead: dump.playhead,
            playhead_width: dump.playhead_width,
            playhead_full: dump.playhead_full,
            playhead_max: dump.playhead_max,
            live_lead_in: dump.live_lead_in,
            live_dash_len: dump.live_dash_len,
            live_sweep: dump.live_sweep,
            items,
            piece_actions: dump.piece_actions,
        }
    }
}

/// When the strip asks for a draw. The clock ticks far more often than the strip has anything new
/// to show, and it ticks while the strip is off screen too.
struct Ticks<K = StripKey> {
    shown: Option<K>,
    drawn: bool,
}

impl<K> Default for Ticks<K> {
    fn default() -> Self {
        Ticks {
            shown: None,
            drawn: false,
        }
    }
}

impl<K: PartialEq> Ticks<K> {
    /// `now` is None when every tick draws differently. A strip that hasn't drawn since the last
    /// ask needs no other: its next draw reads the player as it is by then.
    fn wake(&mut self, now: Option<K>) -> bool {
        if !self.drawn || (now.is_some() && now == self.shown) {
            return false;
        }

        self.shown = now;
        self.drawn = false;
        true
    }
}

pub struct SeekStripPanel {
    state: AppState,
    ticks: Ticks,
    config: SeekConfig,
    scrub: ScrubState,
    thickness_scrub: ScrubState,
    rounding_scrub: ScrubState,
    playhead_scrub: ScrubState,
    playhead_max_scrub: ScrubState,
    value_edit: ValueEdit,
    focus: FocusHandle,
    tab_panel: Option<WeakEntity<TabPanel>>,
    marks: Vec<Bookmark>,
    marks_key: Option<TrackKey>,
    hover_mark: Option<i64>,
    cues: Vec<Cue>,
    cues_key: Option<TrackKey>,
    hovered_cue: Option<u64>,
    hovered_song: Option<u64>,
    pointer_at: Option<f32>,
    dash_scrub: ScrubState,
    insert_at_ms: Arc<AtomicU32>,
    epoch: Instant,
    /// The window the panel draws in, since its settings draw in one of their own.
    window: Option<AnyWindowHandle>,
    _player_changed: Subscription,
    _library_changed: Subscription,
    _cues_changed: Subscription,
}

#[derive(PartialEq)]
struct StripKey {
    view: PlayerView,
    elapsed: i64,
    left: i64,
    head: i64,
}

impl SeekStripPanel {
    pub fn new(state: AppState, config: SeekConfig, cx: &mut Context<Self>) -> Self {
        let _player_changed =
            crate::player::observe_clock(&state.player, cx, |this: &mut Self, player, cx| {
                let now = this.strip_key(player.read(cx));
                if this.ticks.wake(now) {
                    cx.notify();
                }
            });

        let _library_changed = cx.subscribe(
            &state.library,
            |this: &mut Self, _, event: &LibraryEvent, cx| {
                if matches!(
                    event,
                    LibraryEvent::BookmarksChanged | LibraryEvent::Updated
                ) {
                    this.marks_key = None;
                    cx.notify();
                }
            },
        );

        let _cues_changed = cx.subscribe(
            &state.cues,
            |this: &mut Self, _, event: &CuesChanged, cx| {
                if this.cues_key.as_ref() == Some(&event.key) {
                    this.cues_key = None;
                    cx.notify();
                }
            },
        );
        SeekStripPanel {
            state,
            ticks: Ticks::default(),
            config,
            scrub: ScrubState::default(),
            thickness_scrub: ScrubState::default(),
            rounding_scrub: ScrubState::default(),
            playhead_scrub: ScrubState::default(),
            playhead_max_scrub: ScrubState::default(),
            value_edit: ValueEdit::default(),
            focus: cx.focus_handle().tab_stop(true),
            tab_panel: None,
            marks: Vec::new(),
            marks_key: None,
            hover_mark: None,
            cues: Vec::new(),
            cues_key: None,
            hovered_cue: None,
            hovered_song: None,
            pointer_at: None,
            dash_scrub: ScrubState::default(),
            insert_at_ms: Arc::new(AtomicU32::new(0)),
            epoch: Instant::now(),
            window: None,
            _player_changed,
            _library_changed,
            _cues_changed,
        }
    }

    fn strip_key(&self, player: &Player) -> Option<StripKey> {
        let now = player.now_playing();
        if now.as_ref().is_some_and(|now| now.live) {
            return None;
        }

        let (elapsed, left, head) = match &now {
            Some(now) => {
                let duration = now.duration_secs.unwrap_or(0.0);
                let progress = if duration > 0.0 {
                    now.position_secs / duration
                } else {
                    0.0
                };
                let width = f64::from(self.scrub.width().unwrap_or(0.0));

                let unit = if self.config.precise { 1000.0 } else { 1.0 };
                (
                    (now.position_secs * unit).floor() as i64,
                    ((duration - now.position_secs).max(0.0) * unit).floor() as i64,
                    (progress * width * 2.0).round() as i64,
                )
            }
            None => (0, 0, 0),
        };

        Some(StripKey {
            view: player.view(),
            elapsed,
            left,
            head,
        })
    }

    fn marks_for(&mut self, key: &TrackKey, cx: &App) -> &[Bookmark] {
        if self.marks_key.as_ref() != Some(key) {
            self.marks = self.state.library.read(cx).bookmarks_for(key);
            self.marks_key = Some(key.clone());
            self.hover_mark = None;
        }
        &self.marks
    }

    fn cues_for(&mut self, key: &TrackKey, cx: &App) -> &[Cue] {
        if self.cues_key.as_ref() != Some(key) {
            self.cues = self.state.cues.read(cx).for_key(key);
            self.cues_key = Some(key.clone());
            self.hovered_cue = None;
        }

        &self.cues
    }

    fn seek_at(&self, fraction: f32, cx: &App) {
        let player = self.state.player.read(cx);
        match player.now_playing().and_then(|now| now.shift) {
            Some(shift) => player.seek_live(shift_behind(fraction, &shift)),

            None => panel::seek_fraction(&self.state.player, fraction, cx),
        }
    }

    fn settle_song_hover(&mut self, marks: &[cue_ui::CueMark]) {
        let Some(id) = self.hovered_song else {
            return;
        };

        let still_on = match (self.pointer_at, self.scrub.width()) {
            (Some(at), Some(width)) if width > 0.0 => marks
                .iter()
                .find(|mark| mark.id == id)
                .is_some_and(|mark| ((at - mark.fraction) * width).abs() <= SONG_HIT_W / 2.0),

            _ => false,
        };

        if !still_on {
            self.hovered_song = None;
        }
    }

    /// The pieces and marks are set on the panel's settings page only.
    fn config_menu(
        &self,
        menu: PopupMenu,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> PopupMenu {
        menu
    }
}

impl PanelSettings for SeekStripPanel {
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
        let playhead = self.config.playhead;
        let playhead_full = self.config.playhead_full;
        let ending = self.config.items.contains(&SeekItem::Ending);
        let dashed = self.config.live_lead_in == LeadIn::Dashed;
        let hidden = self.config.live_lead_in == LeadIn::Hidden;

        PageBody::new()
            .section(Section::bare(q, |rows| {
                let rows = rows.block(
                    "transport-pieces",
                    &["pieces", "order", "layout"],
                    panel::arrange_rows_editor_with_actions(
                        "seek-items",
                        ITEMS,
                        &editor_rows(&self.config.items),
                        None,
                        ActionSlots {
                            slot: SeekItem::action_slot,
                            actions: |this: &mut Self| &mut this.config.piece_actions,
                            window: |this| this.window,
                        },
                        &self.config.piece_actions,
                        |this: &mut Self, rows, cx| {
                            this.config.items = rows.join(&SeekItem::Break);
                            cx.notify();
                        },
                        cx,
                    ),
                );

                let rows = rows.keyed(
                    "seek-thickness",
                    &["height", "thick"],
                    settings_ui::scalar(
                        &self.thickness_scrub,
                        &self.value_edit,
                        self.config.thickness,
                        settings_ui::span(1., 16., " px"),
                        |this: &mut Self, thickness, cx| {
                            this.config.thickness = thickness;
                            cx.notify();
                        },
                        cx,
                    ),
                );

                let rows = rows.keyed(
                    "seek-rounding",
                    &["corner", "radius", "pill"],
                    settings_ui::scalar(
                        &self.rounding_scrub,
                        &self.value_edit,
                        self.config.rounding,
                        settings_ui::span(0., 8., " px"),
                        |this: &mut Self, rounding, cx| {
                            this.config.rounding = rounding;
                            cx.notify();
                        },
                        cx,
                    ),
                );

                let rows = rows.keyed(
                    "seek-playhead",
                    &["cursor", "position", "marker"],
                    panel::choices_shared(
                        &[
                            (rox_i18n::t!("seek-playhead-full"), Some(true)),
                            (rox_i18n::t!("seek-playhead-line"), Some(false)),
                            (rox_i18n::t!("seek-playhead-off"), None),
                        ],
                        self.config.playhead.then_some(self.config.playhead_full),
                        |this: &mut Self, pick, cx| {
                            this.config.playhead = pick.is_some();
                            if let Some(full) = pick {
                                this.config.playhead_full = full;
                            }
                            cx.notify();
                        },
                        cx,
                    ),
                );

                let rows = rows.when(playhead, |rows| {
                    rows.keyed(
                        "seek-playhead-width",
                        &["width"],
                        settings_ui::scalar(
                            &self.playhead_scrub,
                            &self.value_edit,
                            self.config.playhead_width,
                            settings_ui::span(1., 8., " px"),
                            |this: &mut Self, width, cx| {
                                this.config.playhead_width = width;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                });

                let rows = rows.when(playhead && playhead_full, |rows| {
                    rows.keyed(
                        "seek-playhead-max-height",
                        &["height", "cap"],
                        settings_ui::scalar(
                            &self.playhead_max_scrub,
                            &self.value_edit,
                            self.config.playhead_max,
                            settings_ui::span(0., 100., " px"),
                            |this: &mut Self, max, cx| {
                                this.config.playhead_max = max;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                });

                let rows = rows.when(ending, |rows| {
                    rows.keyed(
                        "seek-ending",
                        &["remaining", "total", "countdown"],
                        panel::choices_shared(
                            &[
                                (rox_i18n::t!("seek-ending-remaining"), false),
                                (rox_i18n::t!("seek-ending-total"), true),
                            ],
                            self.config.show_total,
                            |this: &mut Self, show_total, cx| {
                                this.config.show_total = show_total;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                });

                let rows = rows.keyed(
                    "seek-precise",
                    &["milliseconds", "ms", "lyrics", "timing"],
                    panel::toggle(
                        self.config.precise,
                        |this: &mut Self, on, cx| {
                            this.config.precise = on;
                            cx.notify();
                        },
                        cx,
                    ),
                );

                let rows = rows.keyed(
                    "seek-scrobble-marker",
                    &["scrobble", "last.fm"],
                    panel::toggle(
                        self.config.scrobble_marker,
                        |this: &mut Self, on, cx| {
                            this.config.scrobble_marker = on;
                            cx.notify();
                        },
                        cx,
                    ),
                );

                rows.keyed(
                    "seek-bookmarks",
                    &["chevrons", "jump"],
                    panel::toggle(
                        self.config.bookmarks,
                        |this: &mut Self, on, cx| {
                            this.config.bookmarks = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
            }))
            .section(Section::new(
                q,
                icons::RADIO_TOWER,
                rox_i18n::t!("seek-section-live"),
                None,
                |rows| {
                    let rows = rows.keyed(
                        "seek-lead-in",
                        &["buffer", "station", "dashed", "faint", "hidden"],
                        panel::choices_shared(
                            &[
                                (rox_i18n::t!("seek-lead-in-dashed"), LeadIn::Dashed),
                                (rox_i18n::t!("seek-lead-in-faint"), LeadIn::Faint),
                                (rox_i18n::t!("seek-lead-in-hidden"), LeadIn::Hidden),
                            ],
                            self.config.live_lead_in,
                            |this: &mut Self, lead_in, cx| {
                                this.config.live_lead_in = lead_in;
                                cx.notify();
                            },
                            cx,
                        ),
                    );

                    let rows = rows.when(dashed, |rows| {
                        rows.keyed(
                            "seek-dash-length",
                            &["dash", "gap"],
                            settings_ui::scalar(
                                &self.dash_scrub,
                                &self.value_edit,
                                self.config.live_dash_len,
                                settings_ui::span(DASH_LEN_MIN, DASH_LEN_MAX, " px").hard(),
                                |this: &mut Self, len, cx| {
                                    this.config.live_dash_len = len;
                                    cx.notify();
                                },
                                cx,
                            ),
                        )
                    });

                    rows.when(!hidden, |rows| {
                        rows.keyed(
                            "seek-lead-in-sweep",
                            &["gradient", "loading"],
                            panel::toggle(
                                self.config.live_sweep,
                                |this: &mut Self, on, cx| {
                                    this.config.live_sweep = on;
                                    cx.notify();
                                },
                                cx,
                            ),
                        )
                    })
                },
            ))
    }
}

#[derive(Clone, Copy)]
struct StripLook {
    thickness: f32,
    rounding: f32,
    playhead: bool,
    playhead_width: f32,
    playhead_full: bool,
    playhead_max: f32,
    lead_in: LeadIn,
    dash_len: f32,
    sweep: Option<Sweep>,
    dim: bool,
}

impl From<&SeekConfig> for StripLook {
    fn from(config: &SeekConfig) -> Self {
        StripLook {
            thickness: config.thickness,
            rounding: config.rounding,
            playhead: config.playhead,
            playhead_width: config.playhead_width,
            playhead_full: config.playhead_full,
            playhead_max: config.playhead_max,
            lead_in: config.live_lead_in,
            dash_len: config.live_dash_len,
            sweep: None,
            dim: false,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_strip(
    progress: f32,
    buffered: &[(f32, f32)],
    marker: Option<f32>,
    ab: Option<(f32, Option<f32>)>,
    marks: &[bookmark_ui::Mark],
    cues: &[cue_ui::CueMark],
    chapters: &[cue_ui::CueMark],
    look: StripLook,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let w = f32::from(bounds.size.width);
    let h = f32::from(bounds.size.height);
    if w <= 0.0 || h <= 0.0 {
        return;
    }

    let dim = look.dim;
    let head_x = progress.clamp(0.0, 1.0) * w;
    let line_h = look.thickness.clamp(1.0, h);
    let radius = look.rounding.clamp(0.0, line_h / 2.0);
    let line_y = (h - line_h) / 2.0;
    window.paint_quad(
        fill(
            Bounds::new(
                point(bounds.origin.x, bounds.origin.y + px(line_y)),
                size(px(w), px(line_h)),
            ),
            palette::alpha(palette::accent(), if dim { 0x1a } else { 0x33 }),
        )
        .corner_radii(px(radius)),
    );

    for (start, end) in buffered {
        let from = start.clamp(0.0, 1.0) * w;
        let width = end.clamp(0.0, 1.0) * w - from;
        if width <= 0.0 {
            continue;
        }

        window.paint_quad(
            fill(
                Bounds::new(
                    point(bounds.origin.x + px(from), bounds.origin.y + px(line_y)),
                    size(px(width), px(line_h)),
                ),
                palette::alpha(palette::accent(), if dim { 0x2a } else { 0x55 }),
            )
            .corner_radii(px(radius.min(width / 2.0))),
        );
    }
    window.paint_quad(
        fill(
            Bounds::new(
                point(bounds.origin.x, bounds.origin.y + px(line_y)),
                size(px(head_x), px(line_h)),
            ),
            if dim {
                palette::alpha(palette::accent(), 0x80)
            } else {
                palette::accent()
            },
        )
        // gpui doesn't clamp radii to the quad.
        .corner_radii(px(radius.min(head_x / 2.0))),
    );
    if let Some(marker) = marker {
        window.paint_quad(fill(
            Bounds::new(
                point(
                    bounds.origin.x + px(marker.clamp(0.0, 1.0) * w),
                    bounds.origin.y,
                ),
                size(px(1.0), px(h)),
            ),
            palette::alpha(palette::highlight(), 0x80),
        ));
    }
    panel::paint_ab(ab, 1.0, bounds, window);
    bookmark_ui::paint_marks(marks, 1.0, bounds, window);
    cue_ui::paint_marks(chapters, CHAPTER_WEIGHT, bounds, window);
    cue_ui::paint_marks(cues, 1.0, bounds, window);
    paint_playhead(head_x, look, bounds, window);
}

fn buffered_fractions(player: &Player) -> Vec<(f32, f32)> {
    let Some(download) = player.buffered() else {
        return Vec::new();
    };
    let length = download.length().max(1) as f64;

    download
        .ranges()
        .into_iter()
        .map(|(start, end)| ((start as f64 / length) as f32, (end as f64 / length) as f32))
        .collect()
}

fn paint_playhead(head_x: f32, look: StripLook, bounds: Bounds<Pixels>, window: &mut Window) {
    if !look.playhead {
        return;
    }

    let w = f32::from(bounds.size.width);
    let h = f32::from(bounds.size.height);
    let line_h = look.thickness.clamp(1.0, h);
    let head_w = look.playhead_width.clamp(1.0, w);
    let head_h = if !look.playhead_full {
        line_h
    } else if look.playhead_max > 0.0 {
        look.playhead_max.clamp(line_h.min(h), h)
    } else {
        h
    };
    window.paint_quad(
        fill(
            Bounds::new(
                point(
                    bounds.origin.x + px(head_x - head_w / 2.0),
                    bounds.origin.y + px((h - head_h) / 2.0),
                ),
                size(px(head_w), px(head_h)),
            ),
            palette::alpha(palette::highlight(), if look.dim { 0x66 } else { 0xd9 }),
        )
        .corner_radii(px(look.rounding.clamp(0.0, head_w.min(head_h) / 2.0))),
    );
}

fn split_rows(items: &[SeekItem]) -> Vec<Vec<SeekItem>> {
    items
        .split(|i| matches!(i, SeekItem::Break))
        .filter(|row| !row.is_empty())
        .map(|row| row.to_vec())
        .collect()
}

fn editor_rows(items: &[SeekItem]) -> Vec<Vec<SeekItem>> {
    items
        .split(|i| matches!(i, SeekItem::Break))
        .map(|row| row.to_vec())
        .collect()
}

static TNUM: LazyLock<FontFeatures> =
    LazyLock::new(|| FontFeatures(Arc::new(vec![("tnum".into(), 1)])));

fn clock(text: String) -> Div {
    let mut clock = div().flex_none().text_color(palette::text_muted());
    clock
        .text_style()
        .get_or_insert_with(Default::default)
        .font_features = Some(TNUM.clone());
    clock.child(text)
}

const PULSE_SECS: f32 = 1.6;

const HELD_PULSE: f32 = 0.725;

fn pulse(t: f32, still: bool) -> f32 {
    if still {
        return HELD_PULSE;
    }

    let phase = t / PULSE_SECS * std::f32::consts::TAU;
    0.45 + 0.55 * (phase.sin() * 0.5 + 0.5)
}

const SWEEP_SECS: f32 = 2.2;

const SWEEP_BAND: f32 = 0.25;

const SWEEP_GAIN: f32 = 1.6;

const SWEEP_STEP: f32 = 8.0;

#[derive(Clone, Copy)]
struct Sweep(f32);

impl Sweep {
    fn at(phase: f32) -> Self {
        let trip = (phase / SWEEP_SECS).rem_euclid(1.0);
        Sweep(-SWEEP_BAND + trip * (1.0 + 2.0 * SWEEP_BAND))
    }

    fn alpha(self, base: u8, along: f32) -> u8 {
        let reach = ((along - self.0).abs() / SWEEP_BAND).min(1.0);

        let weight = 0.5 * (1.0 + (reach * std::f32::consts::PI).cos());
        (f32::from(base) * (1.0 + SWEEP_GAIN * weight)).min(255.0) as u8
    }
}

const PAUSED_OPACITY: f32 = 0.4;

pub(crate) fn live_tint(stream: Option<StreamState>, paused: bool, t: f32) -> (gpui::Rgba, f32) {
    if paused {
        return (palette::text_muted(), PAUSED_OPACITY);
    }

    match stream {
        Some(StreamState::Opening)
        | Some(StreamState::Reconnecting)
        | Some(StreamState::Waiting) => (
            palette::text_muted(),
            pulse(t, rox_core::settings::reduce_motion()),
        ),

        Some(StreamState::Dropped) => (palette::tone_bad(), 1.0),

        Some(StreamState::Live) | None => (palette::accent(), 1.0),
    }
}

/// An exact compare: the engine snaps the distance to zero at the edge.
fn at_live_edge(behind_secs: f64) -> bool {
    behind_secs <= 0.0
}

pub(crate) fn behind_live(shift: Option<&Shift>) -> bool {
    shift.is_some_and(|shift| !at_live_edge(shift.behind_secs))
}

fn shift_progress(shift: &Shift) -> f32 {
    if shift.cap_secs <= 0.0 {
        return 1.0;
    }

    let behind = shift.behind_secs.clamp(0.0, shift.window_secs);

    (1.0 - behind / shift.cap_secs).clamp(0.0, 1.0) as f32
}

fn shift_held(shift: &Shift) -> f32 {
    if shift.cap_secs <= 0.0 {
        return 1.0;
    }

    (shift.window_secs / shift.cap_secs).clamp(0.0, 1.0) as f32
}

fn shift_behind(fraction: f32, shift: &Shift) -> f64 {
    let behind = (1.0 - fraction.clamp(0.0, 1.0) as f64) * shift.cap_secs.max(0.0);

    behind.min(shift.window_secs.max(0.0))
}

pub(crate) fn insert_position_ms(fraction: f32, duration_secs: f64) -> u32 {
    let secs = fraction.clamp(0.0, 1.0) as f64 * duration_secs.max(0.0);

    (secs * 1000.0).round().clamp(0.0, u32::MAX as f64) as u32
}

/// Registration order matters: the press stores the position for a menu built once the press is
/// dispatched, and goes in before the mark overlays so a chevron's own menu offers first.
pub(crate) fn insert_layer<V: Panel>(
    state: &AppState,
    key: &TrackKey,
    duration_secs: f64,
    scrub: &ScrubState,
    at_ms: &Arc<AtomicU32>,
    cx: &mut Context<V>,
) -> impl IntoElement + use<V> {
    let press_scrub = scrub.clone();
    let press_at = at_ms.clone();
    let menu_state = state.clone();
    let menu_key = key.clone();
    let menu_at = at_ms.clone();
    let menu_panel = cx.entity().downgrade();

    div()
        .absolute()
        .inset_0()
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |_, event: &gpui::MouseDownEvent, _, _| {
                if let Some(fraction) = press_scrub.fraction(event.position.x) {
                    press_at.store(
                        insert_position_ms(fraction, duration_secs),
                        Ordering::Relaxed,
                    );
                }
            }),
        )
        .context_menu(move |menu, window, cx| {
            let menu = cue_ui::insert_menu(
                menu,
                menu_state.clone(),
                menu_key.clone(),
                menu_at.load(Ordering::Relaxed),
                window,
                cx,
            );

            let Some(panel) = menu_panel.upgrade() else {
                return menu;
            };

            panel.update(cx, |panel, cx| {
                panel.dropdown_menu(menu.separator(), window, cx)
            })
        })
}

fn tape_marks(songs: &[LiveMark], shift: &Shift) -> Vec<cue_ui::CueMark> {
    if shift.cap_secs <= 0.0 {
        return Vec::new();
    }

    songs
        .iter()
        .enumerate()
        .map(|(i, song)| cue_ui::CueMark {
            id: i as u64,
            fraction: (1.0 - song.behind_secs / shift.cap_secs).clamp(0.0, 1.0) as f32,
            position_ms: 0,
        })
        .collect()
}

fn tape_gaps(gaps: &[LiveGap], shift: &Shift) -> Vec<f32> {
    if shift.cap_secs <= 0.0 {
        return Vec::new();
    }

    gaps.iter()
        .map(|gap| (1.0 - gap.behind_secs / shift.cap_secs).clamp(0.0, 1.0) as f32)
        .collect()
}

fn behind_clock(shift: Option<&Shift>, digits: usize) -> Option<String> {
    let shift = shift.filter(|shift| !at_live_edge(shift.behind_secs))?;

    Some(format!(
        "-{}",
        fmt_time_padded(shift.behind_secs.floor(), digits)
    ))
}

pub(crate) fn live_mark_tint(
    stream: Option<StreamState>,
    paused: bool,
    behind: bool,
    t: f32,
) -> (gpui::Rgba, f32) {
    let on_air = !paused && matches!(stream, Some(StreamState::Live) | None);
    if behind && on_air {
        return (palette::text_muted(), 1.0);
    }

    live_tint(stream, paused, t)
}

fn live_mark(
    id: &'static str,
    stream: Option<StreamState>,
    paused: bool,
    behind: bool,
    t: f32,
    player: &Entity<Player>,
) -> AnyElement {
    let (color, opacity) = live_mark_tint(stream, paused, behind, t);
    let player = player.clone();
    let mark = clock(rox_i18n::t!("transport-live").to_string())
        .text_color(color)
        .opacity(opacity)
        .id(id)
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
            player.read(cx).go_live();
        });
    let tip = match stream {
        Some(StreamState::Opening) => Some(rox_i18n::t!("transport-live-opening")),
        Some(StreamState::Reconnecting) => Some(rox_i18n::t!("transport-live-reconnecting")),
        Some(StreamState::Waiting) => Some(rox_i18n::t!("transport-waiting-disk")),
        Some(StreamState::Dropped) => Some(rox_i18n::t!("transport-live-dropped")),
        Some(StreamState::Live) | None => behind.then(|| rox_i18n::t!("transport-live-jump")),
    };

    match tip {
        Some(tip) => mark
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .into_any_element(),

        None => mark.into_any_element(),
    }
}

fn behind_mark(text: String, player: &Entity<Player>) -> AnyElement {
    let tip = rox_i18n::t!("transport-live-jump");
    let player = player.clone();

    clock(text)
        .id("transport-behind-clock")
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
            player.read(cx).go_live();
        })
        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
        .into_any_element()
}

const CHAPTER_WEIGHT: f32 = 0.45;

#[derive(Clone, Copy, Debug, PartialEq)]
enum TopSeek {
    Behind(f64),
    At(f64),
}

fn chapter_marks(chapters: &[Chapter], duration: f64) -> Vec<cue_ui::CueMark> {
    if duration <= 0.0 {
        return Vec::new();
    }

    chapters
        .iter()
        .enumerate()
        .filter(|(_, chapter)| chapter.start_secs < duration)
        .map(|(i, chapter)| cue_ui::CueMark {
            id: i as u64,
            fraction: (chapter.start_secs / duration).clamp(0.0, 1.0) as f32,
            position_ms: (chapter.start_secs * 1000.0) as u32,
        })
        .collect()
}

/// The stations panel spells this the same way.
fn song_text(artist: &str, title: &str) -> String {
    if artist.is_empty() {
        return title.to_string();
    }

    format!("{artist} - {title}")
}

fn top_overlay(
    labels: &[(String, TopSeek)],
    marks: &[cue_ui::CueMark],
    hovered: Option<u64>,
    scrub: &ScrubState,
    player: &Entity<Player>,
    cx: &mut Context<SeekStripPanel>,
) -> Div {
    let mut layer = div().absolute().inset_0();

    for mark in marks {
        let id = mark.id;
        let Some((_, seek)) = labels.get(id as usize) else {
            continue;
        };
        let seek = *seek;
        let player = player.clone();
        let hover_scrub = scrub.clone();
        let hit = div()
            .id(("song-mark", id))
            .size_full()
            .cursor_pointer()
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                hover_scrub.set_hover(None);
                this.pointer_at = hover_scrub.fraction(event.position.x);
                cx.stop_propagation();
            }))
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                this.hovered_song = hovered.then_some(id);
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |_, _: &gpui::MouseDownEvent, _, cx| {
                    match seek {
                        TopSeek::Behind(secs) => player.read(cx).seek_live(secs),
                        TopSeek::At(secs) => player.read(cx).seek_to(secs),
                    }
                    cx.stop_propagation();
                }),
            );

        layer = layer.child(
            div()
                .id(("song-slot", id))
                .absolute()
                .top_0()
                .bottom(relative(0.5))
                .left(relative(mark.fraction))
                .w(px(SONG_HIT_W))
                .ml(px(-SONG_HIT_W / 2.0))
                .child(hit),
        );
    }

    if let Some((mark, (text, _))) = hovered.and_then(|id| {
        marks
            .iter()
            .find(|m| m.id == id)
            .zip(labels.get(id as usize))
    }) {
        layer = layer.child(song_readout(mark.fraction, text.clone()));
    }

    layer
}

const SONG_HIT_W: f32 = 16.0;

fn song_readout(fraction: f32, text: String) -> Div {
    div()
        .absolute()
        .bottom(tokens::SPACE_XS)
        .left(relative(fraction))
        .w_0()
        .flex()
        .flex_col()
        .items_center()
        .child(
            div()
                .flex_none()
                .whitespace_nowrap()
                .px(tokens::SPACE_SM)
                .py(px(2.))
                .rounded(tokens::RADIUS)
                .bg(palette::bg_menu_opaque())
                .border_1()
                .border_color(palette::border())
                .text_sm()
                .text_color(palette::text())
                .child(text),
        )
}

fn shift_hover(
    scrub: &ScrubState,
    shift: Shift,
    cx: &mut Context<SeekStripPanel>,
) -> Stateful<Div> {
    let moved = scrub.clone();
    let left = scrub.clone();
    let hover = scrub.hover();
    div()
        .id("shift-hover")
        .absolute()
        .inset_0()
        .cursor_pointer()
        .on_mouse_move(cx.listener(move |_, event: &MouseMoveEvent, _, cx| {
            if moved.set_hover(moved.fraction(event.position.x)) {
                cx.notify();
            }
        }))
        .on_hover(cx.listener(move |_, hovered: &bool, _, cx| {
            if !hovered && left.set_hover(None) {
                cx.notify();
            }
        }))
        .when_some(hover, |d, fraction| {
            d.child(shift_pill(scrub, fraction, shift_behind(fraction, &shift)))
        })
}

fn shift_pill(scrub: &ScrubState, fraction: f32, behind_secs: f64) -> AnyElement {
    let text = if at_live_edge(behind_secs) {
        rox_i18n::t!("transport-live").to_string()
    } else {
        format!("-{}", fmt_time(behind_secs))
    };

    panel::hover_pill(scrub, fraction, text)
}

#[derive(Clone, Copy)]
struct LeadLine {
    left: Pixels,
    top: Pixels,
    height: f32,
    radius: f32,
    span: f32,
    sweep: Option<Sweep>,
}

impl LeadLine {
    fn piece(self, x: f32, width: f32, alpha: u8, window: &mut Window) {
        let radius = self.radius.min(width / 2.0);
        let quad = |x: f32,
                    width: f32,
                    paint: Background,
                    corners: Corners<Pixels>,
                    window: &mut Window| {
            window.paint_quad(
                fill(
                    Bounds::new(
                        point(self.left + px(x), self.top),
                        size(px(width), px(self.height)),
                    ),
                    paint,
                )
                .corner_radii(corners),
            );
        };

        let Some(sweep) = self.sweep else {
            let flat = palette::alpha(palette::accent(), alpha);
            quad(x, width, flat.into(), Corners::all(px(radius)), window);
            return;
        };

        let cuts = (width / SWEEP_STEP).ceil().max(1.0);
        let step = width / cuts;
        let cuts = cuts as usize;
        let span = self.span.max(1.0);
        for cut in 0..cuts {
            let from = x + step * cut as f32;
            let shade = |at: f32| palette::alpha(palette::accent(), sweep.alpha(alpha, at / span));
            let end = |on: bool| px(if on { radius } else { 0.0 });
            let corners = Corners {
                top_left: end(cut == 0),
                bottom_left: end(cut == 0),
                top_right: end(cut + 1 == cuts),
                bottom_right: end(cut + 1 == cuts),
            };
            quad(
                from,
                step,
                linear_gradient(
                    90.,
                    linear_color_stop(shade(from), 0.0),
                    linear_color_stop(shade(from + step), 1.0),
                ),
                corners,
                window,
            );
        }
    }
}

const GAP_BREAK_W: f32 = 5.0;
const GAP_LINE_W: f32 = 1.5;

const GAP_NOTCH_W: f32 = 5.0;
pub(crate) const GAP_NOTCH_H: f32 = 3.0;
const GAP_ALPHA: u8 = 0xcc;

pub(crate) fn paint_gaps(
    gaps: &[f32],
    band: (f32, f32),
    weight: f32,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let w = f32::from(bounds.size.width);
    let (top, height) = band;
    if w <= 0.0 || height <= 0.0 || gaps.is_empty() {
        return;
    }

    let alpha = (GAP_ALPHA as f32 * weight.clamp(0.0, 1.0)) as u8;
    if alpha == 0 {
        return;
    }

    let color = palette::alpha(palette::text_muted(), alpha);

    let notch_h = GAP_NOTCH_H.min(top);
    let quad = |x: f32, w: f32, y: f32, h: f32, color, window: &mut Window| {
        window.paint_quad(fill(
            Bounds::new(
                point(bounds.origin.x + px(x), bounds.origin.y + px(y)),
                size(px(w), px(h)),
            ),
            color,
        ));
    };

    for gap in gaps {
        let x = gap.clamp(0.0, 1.0) * w;

        quad(
            x - GAP_BREAK_W / 2.0,
            GAP_BREAK_W,
            top,
            height,
            palette::bg_root(),
            window,
        );
        quad(x - GAP_LINE_W / 2.0, GAP_LINE_W, top, height, color, window);

        if notch_h > 0.0 {
            quad(
                x - GAP_NOTCH_W / 2.0,
                GAP_NOTCH_W,
                top - notch_h,
                notch_h,
                color,
                window,
            );
        }
    }
}

fn paint_shift_strip(
    shift: &Shift,
    songs: &[cue_ui::CueMark],
    gaps: &[f32],
    look: StripLook,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let w = f32::from(bounds.size.width);
    let h = f32::from(bounds.size.height);
    if w <= 0.0 || h <= 0.0 {
        return;
    }

    let line_h = look.thickness.clamp(1.0, h);
    let radius = look.rounding.clamp(0.0, line_h / 2.0);
    let line_y = bounds.origin.y + px((h - line_h) / 2.0);
    let wash_alpha = if look.dim { 0x1a } else { 0x33 };
    let wash = palette::alpha(palette::accent(), wash_alpha);
    let tape_x = (1.0 - shift_held(shift)) * w;
    let head_x = (shift_progress(shift) * w).max(tape_x);

    let line = LeadLine {
        left: bounds.origin.x,
        top: line_y,
        height: line_h,
        radius,
        span: tape_x,
        sweep: look.sweep,
    };
    let lead = |dash: f32, alpha: u8, window: &mut Window| {
        let step = dash * 2.0;
        let mut x = 0.0;
        while x < tape_x {
            line.piece(x, dash.min(tape_x - x), alpha, window);
            x += step;
        }
    };
    match look.lead_in {
        LeadIn::Dashed => lead(
            look.dash_len.clamp(DASH_LEN_MIN, DASH_LEN_MAX),
            wash_alpha,
            window,
        ),

        LeadIn::Faint => lead(tape_x, if look.dim { 0x0d } else { 0x1a }, window),

        LeadIn::Hidden => {}
    }

    window.paint_quad(
        fill(
            Bounds::new(
                point(bounds.origin.x + px(tape_x), line_y),
                size(px(w - tape_x), px(line_h)),
            ),
            wash,
        )
        .corner_radii(px(radius)),
    );
    let heard = head_x - tape_x;
    window.paint_quad(
        fill(
            Bounds::new(
                point(bounds.origin.x + px(tape_x), line_y),
                size(px(heard), px(line_h)),
            ),
            if look.dim {
                palette::alpha(palette::accent(), 0x80)
            } else {
                palette::accent()
            },
        )
        // gpui doesn't clamp radii to the quad.
        .corner_radii(px(radius.min(heard / 2.0))),
    );

    paint_gaps(
        gaps,
        (f32::from(line_y - bounds.origin.y), line_h),
        if look.dim { 0.5 } else { 1.0 },
        bounds,
        window,
    );

    cue_ui::paint_marks(songs, 1.0, bounds, window);
    paint_playhead(head_x, look, bounds, window);
}

fn paint_live_strip(look: StripLook, bounds: Bounds<Pixels>, window: &mut Window) {
    let w = f32::from(bounds.size.width);
    let h = f32::from(bounds.size.height);
    if w <= 0.0 || h <= 0.0 {
        return;
    }

    let alpha = if look.dim { 0x2a } else { 0x66 };
    let line_h = look.thickness.clamp(1.0, h);
    let radius = look.rounding.clamp(0.0, line_h / 2.0);
    window.paint_quad(
        fill(
            Bounds::new(
                point(bounds.origin.x, bounds.origin.y + px((h - line_h) / 2.0)),
                size(px(w), px(line_h)),
            ),
            palette::alpha(palette::accent(), alpha),
        )
        .corner_radii(px(radius)),
    );
}

impl Render for SeekStripPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.window = Some(window.window_handle());

        let chrome = self.config.chrome.clone();
        let focus = self.focus.clone();
        panel::themed(&chrome, || self.body(window, cx).track_focus(&focus))
    }
}

impl SeekStripPanel {
    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        self.ticks.drawn = true;

        let player = self.state.player.read(cx);
        let now = player.now_playing();
        let ab = player.ab_state();

        let root = div()
            .size_full()
            .bg(palette::bg_root())
            .flex()
            .flex_col()
            .justify_center();

        let Some(now) = now else {
            return root;
        };

        let live = now.live;

        let shift = now.shift;

        let stream = now.stream;

        let paused = live && !player.is_playing();
        let waiting = live
            && !paused
            && matches!(
                stream,
                Some(StreamState::Opening) | Some(StreamState::Reconnecting)
            );

        let still = rox_core::settings::reduce_motion();
        let sweeping = !still
            && live
            && !paused
            && self.config.live_sweep
            && self.config.live_lead_in != LeadIn::Hidden
            && shift.as_ref().is_some_and(|shift| shift_held(shift) < 1.0);

        let buffered = match live {
            true => Vec::new(),
            false => buffered_fractions(self.state.player.read(cx)),
        };
        let filling = !buffered.is_empty() && buffered != [(0.0, 1.0)];
        if (waiting && !still) || sweeping || filling {
            window.request_animation_frame();
        }
        let phase = self.epoch.elapsed().as_secs_f32();

        let progress = now
            .duration_secs
            .filter(|d| *d > 0.0)
            .map(|d| (now.position_secs / d) as f32)
            .unwrap_or(0.0);

        let marker = (!live && self.config.scrobble_marker)
            .then(|| self.state.scrobble_marker(cx))
            .flatten();

        let ab = (!live)
            .then(|| panel::ab_fractions(ab, now.duration_secs))
            .flatten();

        let positional = !live && position_bound::allowed(&self.state, cx);
        let marks = if self.config.bookmarks && positional {
            bookmark_ui::marks(self.marks_for(&now.key, cx), now.duration_secs)
        } else {
            Vec::new()
        };
        let hover_mark = self.hover_mark;
        let cues = if positional {
            cue_ui::marks(self.cues_for(&now.key, cx), now.duration_secs)
        } else {
            Vec::new()
        };
        let hovered_cue = self.hovered_cue;

        let songs = if shift.is_some() {
            self.state.player.read(cx).live_marks()
        } else {
            Vec::new()
        };
        let chapters = match (&shift, now.key.origin()) {
            (None, Origin::Plugin) if !live => {
                plugins::chapters(now.key.source.as_ref(), &now.key.path.to_string_lossy())
            }

            _ => Arc::from([]),
        };
        let chapter_marks = now
            .duration_secs
            .map(|duration| chapter_marks(&chapters, duration))
            .unwrap_or_default();
        let song_marks = shift
            .as_ref()
            .map(|shift| tape_marks(&songs, shift))
            .unwrap_or_default();

        let (top_marks, top_labels): (Vec<cue_ui::CueMark>, Vec<(String, TopSeek)>) =
            match shift.is_some() {
                true => (
                    song_marks.clone(),
                    songs
                        .iter()
                        .map(|song| {
                            (
                                song_text(&song.artist, &song.title),
                                TopSeek::Behind(song.behind_secs),
                            )
                        })
                        .collect(),
                ),

                false => (
                    chapter_marks.clone(),
                    chapters
                        .iter()
                        .map(|chapter| (chapter.title.clone(), TopSeek::At(chapter.start_secs)))
                        .collect(),
                ),
            };
        self.settle_song_hover(&top_marks);
        let hovered_song = self.hovered_song;

        let gap_marks = shift
            .as_ref()
            .map(|shift| tape_gaps(&self.state.player.read(cx).live_gaps(), shift))
            .unwrap_or_default();

        let hover_duration = now.duration_secs.filter(|d| *d > 0.0 && !live);

        let seekable = !live || shift.is_some();

        let insert = now
            .duration_secs
            .filter(|_| positional)
            .filter(|d| *d > 0.0)
            .map(|duration| {
                insert_layer(
                    &self.state,
                    &now.key,
                    duration,
                    &self.scrub,
                    &self.insert_at_ms,
                    cx,
                )
            });
        let scrub = self.scrub.clone();
        let player = self.state.player.clone();
        let look = StripLook {
            dim: paused,
            sweep: sweeping.then(|| Sweep::at(phase)),
            ..StripLook::from(&self.config)
        };
        let track = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .relative()
            .when(seekable, |d| {
                d.cursor_pointer().on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                        this.scrub.begin();
                        if let Some(fraction) = this.scrub.fraction(event.position.x) {
                            this.seek_at(fraction, cx);
                        }
                        cx.notify();
                    }),
                )
            })
            // Before the canvas and both overlays: last in line for a right click. See
            // `insert_layer`.
            .children(insert)
            .child(
                canvas(
                    {
                        let scrub = scrub.clone();
                        move |bounds, _, _| scrub.set_bounds(bounds)
                    },
                    {
                        let marks = marks.clone();
                        let cues = cues.clone();
                        let songs = song_marks.clone();
                        let gaps = gap_marks.clone();
                        let chapters = chapter_marks.clone();
                        let buffered = buffered.clone();
                        move |bounds, _, window, _| {
                            if live && shift.is_none() {
                                paint_live_strip(look, bounds, window);
                                return;
                            }

                            match &shift {
                                Some(shift) => {
                                    paint_shift_strip(shift, &songs, &gaps, look, bounds, window)
                                }

                                None => paint_strip(
                                    progress, &buffered, marker, ab, &marks, &cues, &chapters,
                                    look, bounds, window,
                                ),
                            }

                            panel::scrub_on_paint(&scrub, window, {
                                let player = player.clone();
                                move |fraction, cx| match &shift {
                                    Some(shift) => {
                                        player.read(cx).seek_live(shift_behind(fraction, shift))
                                    }

                                    None => panel::seek_fraction(&player, fraction, cx),
                                }
                            });
                        }
                    },
                )
                .size_full(),
            )
            .when_some(hover_duration, |d, duration| {
                d.child(panel::seek_hover(&self.scrub, duration, cx))
            })
            .when_some(shift, |d, shift| {
                d.child(shift_hover(&self.scrub, shift, cx))
            })
            .when(!marks.is_empty(), |d| {
                d.child(bookmark_ui::overlay(
                    &self.state,
                    &now.key,
                    &marks,
                    hover_mark,
                    &self.scrub,
                    |this: &mut Self, id, _| this.hover_mark = id,
                    cx,
                ))
            })
            .when(!cues.is_empty(), |d| {
                d.child(cue_ui::overlay(
                    &self.state,
                    &now.key,
                    &cues,
                    hovered_cue,
                    &self.scrub,
                    |this: &mut Self, id, _| this.hovered_cue = id,
                    cx,
                ))
            })
            .when(!top_marks.is_empty(), |d| {
                d.child(top_overlay(
                    &top_labels,
                    &top_marks,
                    hovered_song,
                    &self.scrub,
                    &self.state.player,
                    cx,
                ))
            });

        let digits = now
            .duration_secs
            .map(|d| (d as u64 / 60).to_string().len())
            .unwrap_or(1);

        let elapsed = song_clock(now.position_secs, now.song_start_secs);
        let fmt_clock = if self.config.precise {
            fmt_time_precise
        } else {
            fmt_time_padded
        };
        let ending = match now.duration_secs {
            Some(d) if self.config.show_total => fmt_clock(d, digits),
            Some(d) => format!("-{}", fmt_clock((d - now.position_secs).max(0.0), digits)),
            None => "-:--".into(),
        };

        let behind = behind_clock(shift.as_ref(), digits);

        let reading = |item: SeekItem, text: String| {
            let press = item
                .action_slot()
                .and_then(|slot| Some((slot.name, self.config.piece_actions.press(slot)?)));

            match press {
                Some((name, press)) => press.apply(name, clock(text)),
                None => clock(text).into_any_element(),
            }
        };

        let mut track = Some(track);
        let mut piece = |item: &SeekItem| -> Option<AnyElement> {
            match item {
                SeekItem::Elapsed => Some(reading(*item, fmt_clock(elapsed, digits))),
                SeekItem::Strip => track.take().map(|t| t.into_any_element()),
                SeekItem::Ending if live => Some(match &behind {
                    Some(behind) => behind_mark(behind.clone(), &self.state.player),

                    None => live_mark(
                        "transport-live-ending",
                        stream,
                        paused,
                        false,
                        phase,
                        &self.state.player,
                    ),
                }),
                SeekItem::Duration if live => Some(live_mark(
                    "transport-live-duration",
                    stream,
                    paused,
                    behind.is_some(),
                    phase,
                    &self.state.player,
                )),
                SeekItem::Ending => Some(reading(*item, ending.clone())),
                SeekItem::Duration => Some(reading(
                    *item,
                    match now.duration_secs {
                        Some(d) => fmt_clock(d, digits),
                        None => "-:--".into(),
                    },
                )),
                SeekItem::Spacer(length) => Some(panel::spacer(*length).into_any_element()),
                SeekItem::Divider(style) => {
                    Some(panel::divider(*style, panel::bar_height(1.0)).into_any_element())
                }
                SeekItem::Break => None,
            }
        };
        let rows: Vec<Div> = split_rows(&self.config.items)
            .into_iter()
            .map(|items| {
                let has_clock = items.iter().any(|i| {
                    matches!(i, SeekItem::Elapsed | SeekItem::Ending | SeekItem::Duration)
                });
                let stretch = items.contains(&SeekItem::Strip);
                div()
                    .flex()
                    .items_center()
                    .w_full()
                    .map(|d| {
                        if stretch {
                            d.flex_1().min_h_0()
                        } else {
                            d.flex_none()
                        }
                    })
                    .when(has_clock, |d| d.gap(tokens::SPACE_SM).px(tokens::SPACE_SM))
                    .children(items.iter().filter_map(&mut piece))
            })
            .collect();
        root.children(rows)
    }
}

transport_panel!(
    SeekStripPanel,
    "seek",
    rox_i18n::t!("panel-title-seek"),
    min_w = 160.
);

#[cfg(test)]
mod tests {
    use super::{
        Chapter, DividerStyle, GapLength, LeadIn, LiveMark, SeekConfig, SeekItem, Shift, Sweep,
        Ticks, behind_clock, chapter_marks, editor_rows, insert_position_ms, shift_behind,
        shift_held, shift_progress, split_rows, tape_marks,
    };

    fn tape(behind_secs: f64, window_secs: f64, cap_secs: f64) -> Shift {
        Shift {
            behind_secs,
            window_secs,
            cap_secs,
            bytes_per_sec: 16_000.0,
            song_secs: None,
            song_len_secs: None,
        }
    }

    #[test]
    fn a_strip_that_never_draws_never_asks() {
        let mut ticks = Ticks::<i64>::default();

        for head in 0..5 {
            assert!(!ticks.wake(Some(head)));
            assert!(!ticks.wake(None));
        }
    }

    #[test]
    fn a_strip_on_screen_asks_when_it_moves() {
        let mut ticks = Ticks {
            shown: Some(3),
            drawn: true,
        };

        assert!(!ticks.wake(Some(3)));
        assert!(ticks.wake(Some(4)));
        assert!(
            !ticks.wake(Some(5)),
            "the draw it asked for is still to come"
        );

        ticks.drawn = true;
        assert!(ticks.wake(Some(5)));
    }

    #[test]
    fn a_live_strip_asks_once_a_draw() {
        let mut ticks = Ticks::<i64>::default();

        for _ in 0..3 {
            ticks.drawn = true;
            assert!(ticks.wake(None));
            assert!(!ticks.wake(None));
        }
    }

    #[test]
    fn a_right_click_lands_at_its_fraction_of_the_track() {
        assert_eq!(insert_position_ms(0.0, 120.0), 0);
        assert_eq!(insert_position_ms(0.5, 120.0), 60_000);
        assert_eq!(insert_position_ms(1.0, 120.0), 120_000);

        assert_eq!(insert_position_ms(0.5, 0.001), 1);

        assert_eq!(insert_position_ms(-0.5, 120.0), 0);
        assert_eq!(insert_position_ms(1.5, 120.0), 120_000);
        assert_eq!(insert_position_ms(0.5, 0.0), 0);
        assert_eq!(insert_position_ms(0.5, -30.0), 0);

        assert_eq!(insert_position_ms(1.0, 1.0e12), u32::MAX);
    }

    #[test]
    fn the_playhead_sits_where_the_tape_has_been_heard() {
        assert!(shift_progress(&tape(0.0, 600.0, 600.0)) == 1.0);
        assert!(shift_progress(&tape(150.0, 600.0, 600.0)) == 0.75);
        assert!(shift_progress(&tape(600.0, 600.0, 600.0)) == 0.0);

        assert!(shift_progress(&tape(0.0, 300.0, 600.0)) == 1.0);
        assert!(shift_progress(&tape(300.0, 300.0, 600.0)) == 0.5);
        assert!(shift_progress(&tape(400.0, 300.0, 600.0)) == 0.5);

        assert!(shift_progress(&tape(0.0, 0.0, 0.0)) == 1.0);
    }

    #[test]
    fn the_tape_fills_the_bar_rather_than_growing_it() {
        assert!(shift_held(&tape(0.0, 0.0, 600.0)) == 0.0);
        assert!(shift_held(&tape(0.0, 300.0, 600.0)) == 0.5);
        assert!(shift_held(&tape(0.0, 600.0, 600.0)) == 1.0);
        assert!(shift_held(&tape(0.0, 0.0, 0.0)) == 1.0);
    }

    #[test]
    fn a_fraction_maps_back_to_a_distance_from_live() {
        let full = tape(0.0, 600.0, 600.0);
        assert!(shift_behind(1.0, &full) == 0.0);
        assert!(shift_behind(0.5, &full) == 300.0);
        assert!(shift_behind(0.0, &full) == 600.0);

        assert!(shift_behind(1.5, &full) == 0.0);
        assert!(shift_behind(-0.5, &full) == 600.0);

        let half = tape(0.0, 300.0, 600.0);
        assert!(shift_behind(0.5, &half) == 300.0);
        assert!(shift_behind(0.25, &half) == 300.0);
        assert!(shift_behind(0.0, &half) == 300.0);
    }

    #[test]
    fn the_ending_slot_counts_back_only_once_it_is_behind() {
        assert!(behind_clock(None, 1).is_none());
        assert!(behind_clock(Some(&tape(0.0, 600.0, 600.0)), 1).is_none());

        assert!(behind_clock(Some(&tape(0.4, 600.0, 600.0)), 1).as_deref() == Some("-0:00"));

        assert!(behind_clock(Some(&tape(65.9, 600.0, 600.0)), 1).as_deref() == Some("-1:05"));
        assert!(behind_clock(Some(&tape(65.0, 600.0, 600.0)), 2).as_deref() == Some("-01:05"));
    }

    fn song(behind_secs: f64) -> LiveMark {
        LiveMark {
            behind_secs,
            artist: "Artist".into(),
            title: "Title".into(),
        }
    }

    #[test]
    fn chapters_sit_at_their_start_and_past_the_end_drop() {
        let chapter = |start_secs: f64| Chapter {
            start_secs,
            title: "x".into(),
        };
        let marks = chapter_marks(&[chapter(0.0), chapter(50.0), chapter(120.0)], 100.0);

        assert_eq!(marks.len(), 2);
        assert_eq!(marks[1].fraction, 0.5);
        assert_eq!(marks[1].position_ms, 50_000);
        assert!(
            chapter_marks(&[chapter(0.0)], 0.0).is_empty(),
            "no length yet"
        );
    }

    #[test]
    fn song_marks_sit_where_the_tape_put_them() {
        let shift = tape(0.0, 300.0, 600.0);
        let marks = tape_marks(&[song(0.0), song(150.0), song(300.0)], &shift);
        assert!(marks.len() == 3);
        assert!(marks[0].fraction == 1.0);
        assert!(marks[1].fraction == 0.75);
        assert!(marks[2].fraction == 0.5);

        assert!(marks[2].id == 2);

        assert!(tape_marks(&[song(0.0)], &tape(0.0, 0.0, 0.0)).is_empty());
    }

    #[test]
    fn the_lead_in_defaults_to_dashes_and_round_trips() {
        let config: SeekConfig = serde_json::from_str("{}").unwrap();
        assert!(config.live_lead_in == LeadIn::Dashed);
        assert!(config.live_dash_len == super::DASH_LEN_DEFAULT);
        assert!(!config.live_sweep);

        let config: SeekConfig = serde_json::from_str(
            r#"{"live_lead_in": "hidden", "live_dash_len": 9.0, "live_sweep": true}"#,
        )
        .unwrap();
        assert!(config.live_lead_in == LeadIn::Hidden);
        assert!(config.live_dash_len == 9.0);
        assert!(config.live_sweep);

        let saved = serde_json::to_value(&config).unwrap();
        let back: SeekConfig = serde_json::from_value(saved).unwrap();
        assert!(back.live_lead_in == LeadIn::Hidden);
        assert!(back.live_dash_len == 9.0);
        assert!(back.live_sweep);
    }

    #[test]
    fn reduce_motion_holds_the_waiting_pulse_still() {
        let held = super::pulse(0.0, true);
        for t in [0.3, 0.8, 1.6, 100.0] {
            assert_eq!(super::pulse(t, true), held);
        }
        assert!(super::pulse(0.0, false) != super::pulse(0.4, false));
    }

    #[test]
    fn the_sweep_walks_the_lead_in_and_starts_over() {
        let base = 0x33;
        let start = Sweep::at(0.0);
        assert!(start.alpha(base, 0.5) == base);
        assert!(start.alpha(base, 1.0) == base);
        let middle = Sweep::at(super::SWEEP_SECS / 2.0);
        assert!(middle.alpha(base, 0.5) > base);
        assert!(middle.alpha(base, 0.0) == base);
        let crest = f32::from(base) * (1.0 + super::SWEEP_GAIN);
        assert!(middle.alpha(base, 0.5) == crest as u8);
        assert!(Sweep::at(super::SWEEP_SECS).alpha(base, 0.5) == start.alpha(base, 0.5));
    }

    #[test]
    fn legacy_timings_folds_into_the_item_list() {
        let config: SeekConfig = serde_json::from_str("{}").unwrap();
        assert!(config.items == SeekConfig::default().items);

        let config: SeekConfig = serde_json::from_str(r#"{"timings": false}"#).unwrap();
        assert!(config.items == vec![SeekItem::Strip]);
    }

    #[test]
    fn item_lists_read_ordered_and_deduped() {
        let config: SeekConfig =
            serde_json::from_str(r#"{"items": ["strip", "elapsed", "strip"]}"#).unwrap();
        assert!(config.items == vec![SeekItem::Strip, SeekItem::Elapsed]);

        let config: SeekConfig =
            serde_json::from_str(r#"{"items": ["elapsed", "break", "elapsed"]}"#).unwrap();
        assert!(config.items == vec![SeekItem::Elapsed, SeekItem::Break, SeekItem::Elapsed]);

        let saved = serde_json::to_value(&config).unwrap();
        let back: SeekConfig = serde_json::from_value(saved).unwrap();
        assert!(back.items == config.items);
    }

    #[test]
    fn a_gap_saves_bare_until_it_leaves_stretch() {
        let config: SeekConfig = serde_json::from_str(
            r#"{"items": ["elapsed", "spacer", "strip", "divider", "ending"]}"#,
        )
        .unwrap();
        assert!(
            config.items
                == vec![
                    SeekItem::Elapsed,
                    SeekItem::Spacer(GapLength::Stretch),
                    SeekItem::Strip,
                    SeekItem::Divider(DividerStyle::Stretch),
                    SeekItem::Ending,
                ]
        );

        let saved = serde_json::to_value(&config).unwrap();
        assert_eq!(
            saved["items"],
            serde_json::json!(["elapsed", "spacer", "strip", "divider", "ending"])
        );
    }

    #[test]
    fn each_gap_in_a_row_keeps_its_own_length() {
        let config = SeekConfig {
            items: vec![
                SeekItem::Elapsed,
                SeekItem::Strip,
                SeekItem::Spacer(GapLength::Small),
                SeekItem::Ending,
                SeekItem::Spacer(GapLength::Stretch),
                SeekItem::Divider(DividerStyle::Large),
                SeekItem::Duration,
            ],
            ..SeekConfig::default()
        };
        let saved = serde_json::to_value(&config).unwrap();
        assert_eq!(
            saved["items"],
            serde_json::json!([
                "elapsed",
                "strip",
                { "item": "spacer", "variant": "small" },
                "ending",
                "spacer",
                { "item": "divider", "variant": "large" },
                "duration",
            ])
        );

        let back: SeekConfig = serde_json::from_value(saved).unwrap();
        assert!(back.items == config.items);
    }

    #[test]
    fn an_unknown_gap_length_fails_the_load() {
        let loaded = serde_json::from_str::<SeekConfig>(
            r#"{"items": [{ "item": "spacer", "variant": "huge" }]}"#,
        );
        assert!(loaded.is_err());
    }

    #[test]
    fn break_cuts_the_list_into_rows() {
        let config: SeekConfig =
            serde_json::from_str(r#"{"items": ["strip", "break", "elapsed", "ending"]}"#).unwrap();
        let rows = split_rows(&config.items);
        assert!(
            rows == vec![
                vec![SeekItem::Strip],
                vec![SeekItem::Elapsed, SeekItem::Ending]
            ]
        );

        let rows = split_rows(&[SeekItem::Break, SeekItem::Strip]);
        assert!(rows == vec![vec![SeekItem::Strip]]);

        let rows = split_rows(&SeekConfig::default().items);
        assert!(rows == vec![SeekConfig::default().items]);
    }

    #[test]
    fn editor_rows_keep_empties_and_rejoin() {
        let items = vec![SeekItem::Strip, SeekItem::Break];
        let rows = editor_rows(&items);
        assert!(rows == vec![vec![SeekItem::Strip], vec![]]);
        assert!(rows.join(&SeekItem::Break) == items);
    }

    #[test]
    fn builtin_presets_round_trip_through_the_dump() {
        let presets = super::builtin_presets();
        let keys: std::collections::HashSet<_> = presets.iter().map(|(key, _)| *key).collect();
        assert_eq!(keys.len(), presets.len());

        for (key, config) in presets {
            let info = rox_dock::PanelInfo::panel(serde_json::to_value(&config).unwrap());
            let back: SeekConfig = crate::panel::config_from_info(&info);

            assert_eq!(back.thickness, config.thickness, "{key}");
            assert_eq!(back.rounding, config.rounding, "{key}");
            assert_eq!(back.playhead, config.playhead, "{key}");
            assert_eq!(back.playhead_full, config.playhead_full, "{key}");
            assert_eq!(back.playhead_width, config.playhead_width, "{key}");
            assert_eq!(back.show_total, config.show_total, "{key}");
            assert_eq!(back.bookmarks, config.bookmarks, "{key}");
            assert!(back.items == config.items, "{key}");
            assert!(back.chrome.title.is_none(), "{key}");
        }
    }

    #[test]
    fn spacers_and_dividers_load_every_saved_form() {
        let saved = serde_json::json!([
            "spacer",
            { "item": "spacer", "variant": "small" },
            "divider",
            { "item": "divider", "variant": "large" },
            { "item": "divider", "variant": "bar" },
        ]);
        let config: SeekConfig =
            serde_json::from_value(serde_json::json!({ "items": saved.clone() })).unwrap();
        assert!(
            config.items
                == vec![
                    SeekItem::Spacer(GapLength::Stretch),
                    SeekItem::Spacer(GapLength::Small),
                    SeekItem::Divider(DividerStyle::Stretch),
                    SeekItem::Divider(DividerStyle::Large),
                    SeekItem::Divider(DividerStyle::Bar),
                ]
        );
        assert_eq!(serde_json::to_value(&config).unwrap()["items"], saved);
    }

    #[test]
    fn a_piece_saves_its_action_under_its_own_name() {
        for spec in super::ITEMS {
            if let Some(slot) = spec.value.action_slot() {
                let saved = serde_json::to_value(spec.value).unwrap();
                assert_eq!(saved.as_str(), Some(slot.name));
            }
        }
    }
}
