use std::time::{Duration, Instant};

use gpui::{
    AnyElement, AnyWindowHandle, App, Context, DismissEvent, Div, Entity, EventEmitter,
    FocusHandle, Focusable, MouseButton, Pixels, Point, Stateful, Subscription, WeakEntity, Window,
    anchored, canvas, div, prelude::*, px, svg,
};
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use gpui_component::{Icon, Side};
use rox_design::palette::deferred;
use rox_dock::{Panel, PanelEvent, TabPanel};
use rox_panel_api::piece_actions::{ActionSlots, PieceActions, PiecePress, PieceSlot, tip_with};
use rox_panel_api::spin::Spinner;
use serde::{Deserialize, Serialize};

use rox_playback::StreamState;
use rox_playback::engine::LoopMode;
pub use rox_playback::pace::{is_pitch, is_speed};

use crate::assets::icons;
use crate::catalog::LibraryEvent;
use crate::continuation;
use crate::design::{palette, tokens};
use crate::marks::{MarkCache, Marks};
use crate::panel::{
    self, Align, AppState, DividerStyle, GapLength, PageBody, PanelChrome, PanelSettings, Query,
    ScrubState, Section, align_rows, justify,
};
use crate::panel_settings;
use crate::player::{AbState, fmt_time, observe_view};
use crate::rating_ui;
use crate::settings::ShuffleMode;
use crate::source::TrackSource;
use rox_panel_api::actions::{PLAYBACK_TIP_SCOPE, TogglePlayback};
use rox_services::player::Player;
use rox_services::{plugin_favourites, plugins};

use super::{default_true, transport_panel};

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlaybackItem {
    Prev,
    SeekBack,
    Play,
    SeekForward,
    Next,
    Stop,
    Volume,
    Repeat,
    Shuffle,
    Continue,
    Crossfade,
    Speed,
    Random,
    StopAfter,
    AbRepeat,
    Favourite,
    Rating,
    Spacer(GapLength),
    Divider(DividerStyle),
}

impl PlaybackItem {
    /// How its action is saved.
    fn action_slot(self) -> Option<PieceSlot> {
        let name = match self {
            PlaybackItem::Prev => "prev",
            PlaybackItem::SeekBack => "seekback",
            PlaybackItem::Play => "play",
            PlaybackItem::SeekForward => "seekforward",
            PlaybackItem::Next => "next",
            PlaybackItem::Stop => "stop",
            PlaybackItem::Volume => "volume",
            PlaybackItem::Repeat => "repeat",
            PlaybackItem::Shuffle => "shuffle",
            PlaybackItem::Continue => "continue",
            PlaybackItem::Crossfade => "crossfade",
            PlaybackItem::Speed => "speed",
            PlaybackItem::Random => "random",
            PlaybackItem::StopAfter => "stopafter",
            PlaybackItem::AbRepeat => "abrepeat",
            PlaybackItem::Favourite => "favourite",
            PlaybackItem::Rating => "rating",

            PlaybackItem::Spacer(_) | PlaybackItem::Divider(_) => return None,
        };

        Some(PieceSlot::button(name))
    }
}

impl panel::ArrangeItem for PlaybackItem {
    fn catalog() -> &'static [panel::ArrangeSpec<Self>] {
        ITEMS
    }
}

const ITEMS: &[panel::ArrangeSpec<PlaybackItem>] = &[
    panel::ArrangeSpec {
        key: "playback-item-previous",
        icon: Some(icons::SKIP_BACK),
        value: PlaybackItem::Prev,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "playback-item-seek-back",
        icon: Some(icons::REWIND),
        value: PlaybackItem::SeekBack,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "playback-item-play",
        icon: Some(icons::PLAY),
        value: PlaybackItem::Play,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "playback-item-seek-forward",
        icon: Some(icons::FAST_FORWARD),
        value: PlaybackItem::SeekForward,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "playback-item-next",
        icon: Some(icons::SKIP_FORWARD),
        value: PlaybackItem::Next,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "playback-item-stop",
        icon: Some(icons::STOP),
        value: PlaybackItem::Stop,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "playback-item-volume",
        icon: Some(icons::VOLUME_2),
        value: PlaybackItem::Volume,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "playback-item-loop",
        icon: Some(icons::REPEAT),
        value: PlaybackItem::Repeat,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "playback-item-shuffle",
        icon: Some(icons::SHUFFLE),
        value: PlaybackItem::Shuffle,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "playback-item-continue",
        icon: Some(icons::INFINITY),
        value: PlaybackItem::Continue,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "playback-item-crossfade",
        icon: Some(icons::BLEND),
        value: PlaybackItem::Crossfade,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "playback-item-speed",
        icon: Some(icons::GAUGE),
        value: PlaybackItem::Speed,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "playback-item-random",
        icon: Some(icons::DICE),
        value: PlaybackItem::Random,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "playback-item-stop-after",
        icon: Some(icons::SQUARE_DASHED),
        value: PlaybackItem::StopAfter,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "playback-item-ab-repeat",
        icon: Some(icons::MOVE_HORIZONTAL),
        value: PlaybackItem::AbRepeat,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "playback-item-favourite",
        icon: Some(icons::HEART),
        value: PlaybackItem::Favourite,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "playback-item-rating",
        icon: Some(icons::STAR),
        value: PlaybackItem::Rating,
        repeats: false,
        variants: &[],
    },
    rox_panel_api::spacer_spec!(PlaybackItem::Spacer),
    rox_panel_api::divider_spec!(PlaybackItem::Divider),
];

#[derive(Clone, Serialize, Deserialize)]
#[serde(from = "TransportConfigDump")]
pub struct TransportConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    pub align: Align,
    pub play_highlight: PlayHighlight,

    #[serde(serialize_with = "panel::serialize_items")]
    pub items: Vec<PlaybackItem>,
    pub random_mode: RandomMode,
    #[serde(default, skip_serializing_if = "PieceActions::is_empty")]
    pub piece_actions: PieceActions,
}

impl Default for TransportConfig {
    fn default() -> Self {
        TransportConfig {
            chrome: PanelChrome::default(),
            align: Align::default(),
            play_highlight: PlayHighlight::default(),
            items: vec![
                PlaybackItem::Prev,
                PlaybackItem::SeekBack,
                PlaybackItem::Play,
                PlaybackItem::SeekForward,
                PlaybackItem::Next,
                PlaybackItem::Repeat,
                PlaybackItem::Shuffle,
            ],
            random_mode: RandomMode::default(),
            piece_actions: PieceActions::default(),
        }
    }
}

pub fn builtin_presets() -> Vec<(&'static str, TransportConfig)> {
    use PlaybackItem::*;

    vec![
        (
            "playback-preset-minimal",
            TransportConfig {
                align: Align::Center,
                play_highlight: PlayHighlight::None,
                items: vec![Prev, Play, Next],
                ..TransportConfig::default()
            },
        ),
        (
            "playback-preset-practice",
            TransportConfig {
                play_highlight: PlayHighlight::Square,
                items: vec![
                    SeekBack,
                    Play,
                    SeekForward,
                    Divider(DividerStyle::Stretch),
                    AbRepeat,
                    Repeat,
                    StopAfter,
                ],
                ..TransportConfig::default()
            },
        ),
        (
            "playback-preset-discovery",
            TransportConfig {
                random_mode: RandomMode::Similar,
                items: vec![
                    Prev,
                    Play,
                    Next,
                    Spacer(GapLength::Stretch),
                    Random,
                    Continue,
                    Favourite,
                    Rating,
                ],
                ..TransportConfig::default()
            },
        ),
    ]
}

#[derive(Deserialize)]
struct TransportConfigDump {
    #[serde(flatten)]
    chrome: PanelChrome,
    #[serde(default)]
    align: Align,
    #[serde(default)]
    play_highlight: PlayHighlight,
    #[serde(default)]
    items: Option<Vec<panel::SavedItem<PlaybackItem>>>,
    #[serde(default)]
    random_mode: RandomMode,
    #[serde(default)]
    piece_actions: PieceActions,
    #[serde(default = "default_true")]
    prev: bool,
    #[serde(default = "default_true")]
    play: bool,
    #[serde(default = "default_true")]
    next: bool,
    #[serde(default = "default_true")]
    seek: bool,
    #[serde(default = "default_true")]
    repeat: bool,
    #[serde(default = "default_true")]
    shuffle: bool,
    #[serde(default)]
    stop: bool,
    #[serde(default)]
    random: bool,
}

impl From<TransportConfigDump> for TransportConfig {
    fn from(dump: TransportConfigDump) -> Self {
        let items = match dump.items {
            Some(items) => panel::dedup(ITEMS, items.into_iter().map(|item| item.0).collect()),
            None => {
                let mut items = Vec::new();
                let mut on = |on, item| {
                    if on {
                        items.push(item)
                    }
                };
                on(dump.prev, PlaybackItem::Prev);
                on(dump.seek, PlaybackItem::SeekBack);
                on(dump.play, PlaybackItem::Play);
                on(dump.seek, PlaybackItem::SeekForward);
                on(dump.next, PlaybackItem::Next);
                on(dump.stop, PlaybackItem::Stop);
                on(dump.repeat, PlaybackItem::Repeat);
                on(dump.shuffle, PlaybackItem::Shuffle);

                on(dump.random, PlaybackItem::Random);
                items
            }
        };
        TransportConfig {
            chrome: dump.chrome,
            align: dump.align,
            play_highlight: dump.play_highlight,
            items,
            random_mode: dump.random_mode,
            piece_actions: dump.piece_actions,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RandomMode {
    #[default]
    Random,
    Similar,
}

impl RandomMode {
    fn label(self) -> &'static str {
        match self {
            RandomMode::Random => rox_i18n::t_static("playback-item-random"),
            RandomMode::Similar => rox_i18n::t_static("library-play-similar"),
        }
    }

    const ALL: [RandomMode; 2] = [RandomMode::Random, RandomMode::Similar];
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlayHighlight {
    #[default]
    Circle,
    Square,
    None,
}

pub struct TransportPanel {
    state: AppState,
    config: TransportConfig,
    focus: FocusHandle,
    tab_panel: Option<WeakEntity<TabPanel>>,
    last_fade: Option<crate::player::FadeView>,
    outro: Option<(Instant, bool)>,
    ab_waiting: Option<Instant>,
    press_seq: u64,
    press: Option<ModePress>,
    /// A gpui-component context menu only opens on right-click.
    mode_menu: Option<(Point<Pixels>, Entity<PopupMenu>, Subscription)>,
    volume_at: Option<Point<Pixels>>,
    volume_scrub: ScrubState,
    marks: MarkCache,
    window: Option<AnyWindowHandle>,
    _player_changed: Subscription,
    _library_changed: Subscription,
}

#[derive(Clone, Copy, PartialEq)]
enum ModeButton {
    Shuffle,
    Crossfade,
    Speed,
    Random,
}

struct ModePress {
    seq: u64,
    button: ModeButton,
    opened: bool,
}

pub(crate) fn shuffle_label(mode: ShuffleMode) -> gpui::SharedString {
    match mode {
        ShuffleMode::Random => rox_i18n::t!("settings-playback-shuffle-random"),
        ShuffleMode::Similar => rox_i18n::t!("settings-playback-shuffle-similar"),
        ShuffleMode::Albums => rox_i18n::t!("settings-playback-shuffle-albums"),
    }
}

/// The shuffle that's on, as a phrase.
pub(crate) fn shuffle_on(mode: ShuffleMode) -> gpui::SharedString {
    match mode {
        ShuffleMode::Random => rox_i18n::t!("playback-shuffle-random"),
        ShuffleMode::Similar => rox_i18n::t!("playback-shuffle-similar"),
        ShuffleMode::Albums => rox_i18n::t!("playback-shuffle-albums"),
    }
}

pub(crate) fn mode_icon(mode: ShuffleMode) -> &'static str {
    match mode {
        ShuffleMode::Random => icons::SHUFFLE,
        ShuffleMode::Similar => icons::RADIO,
        ShuffleMode::Albums => icons::DISC,
    }
}

fn draw_icon(mode: RandomMode) -> &'static str {
    match mode {
        RandomMode::Random => icons::DICE,
        RandomMode::Similar => icons::AUDIO_WAVEFORM,
    }
}

const CROSSFADE_LENGTHS: [f32; 5] = [0.0, 2.0, 4.0, 6.0, 10.0];

fn is_length(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.05
}

fn length_label(secs: f32) -> String {
    if secs <= 0.0 {
        rox_i18n::t!("panel-size-off").to_string()
    } else if is_length(secs, secs.round()) {
        format!("{} s", rox_i18n::format::format_int(secs.round() as i64))
    } else {
        format!("{} s", rox_i18n::format::format_float(f64::from(secs), 1))
    }
}

pub const SPEEDS: [f32; 7] = [0.5, 0.75, 0.85, 1.0, 1.25, 1.5, 2.0];

/// The pitch shifts on offer, in semitones, as the Set Pitch command's argument holds them.
pub const PITCHES: [&str; 15] = [
    "-12", "-7", "-5", "-4", "-3", "-2", "-1", "0", "1", "2", "3", "4", "5", "7", "12",
];

/// A shift in semitones with its sign, and a tenth only when it has one: +3, 0, -1.5.
pub fn pitch_label(semitones: f32) -> String {
    let places = u8::from(!is_pitch(semitones, semitones.round()));
    let number = rox_i18n::format::format_float(f64::from(semitones), places);

    match semitones > 0.0 {
        true => format!("+{number}"),
        false => number,
    }
}

/// As few decimals as say it: 1x, 1.5x, 0.85x.
pub fn speed_label(speed: f32) -> String {
    let speed = f64::from(speed);
    let places = (0..2u8)
        .find(|places| {
            let unit = 10f64.powi(i32::from(*places));
            ((speed * unit).round() / unit - speed).abs() < 0.005
        })
        .unwrap_or(2);

    let speed = rox_i18n::format::fraction(speed, places);
    rox_i18n::t!("playback-speed-value", speed = speed).to_string()
}

fn pitch_rows(mut menu: PopupMenu, current: f32, player: &Entity<Player>) -> PopupMenu {
    let mut shifts: Vec<f32> = PITCHES
        .iter()
        .filter_map(|held| held.parse().ok())
        .collect();
    if !shifts.iter().any(|shift| is_pitch(*shift, current)) {
        shifts.push(current);
        shifts.sort_by(f32::total_cmp);
    }

    menu = menu.check_side(Side::Right);
    for shift in shifts {
        let player = player.clone();
        menu = menu.item(
            PopupMenuItem::new(pitch_label(shift))
                .icon(Icon::default().path(icons::MUSIC))
                .checked(is_pitch(shift, current))
                .on_click(move |_, _, cx| {
                    player.update(cx, |player, cx| player.set_pitch(shift, cx));
                }),
        );
    }

    menu
}

const SHUFFLE_HOLD: Duration = Duration::from_millis(350);

const VOLUME_POP_W: Pixels = px(120.);

const OUTRO_FROM: f32 = 0.85;

const AB_PULSE_SECS: f32 = 1.6;

const AB_PULSE_FLOOR: f32 = 0.35;
const AB_DOT: Pixels = px(5.);

fn overlay_layer(window: &Window) -> Div {
    div()
        .w(window.bounds().size.width)
        .h(window.bounds().size.height)
        .occlude()
}

impl TransportPanel {
    pub fn new(state: AppState, config: TransportConfig, cx: &mut Context<Self>) -> Self {
        let _player_changed = observe_view(&state.player, cx);
        let _library_changed = cx.subscribe(
            &state.library,
            |this: &mut Self, library, event: &LibraryEvent, cx| {
                if this.marks.apply(event, library.read(cx)) {
                    cx.notify();
                }
            },
        );
        TransportPanel {
            state,
            config,
            focus: cx.focus_handle().tab_stop(true),
            tab_panel: None,
            last_fade: None,
            outro: None,
            ab_waiting: None,
            press: None,
            mode_menu: None,
            volume_at: None,
            volume_scrub: ScrubState::default(),
            marks: MarkCache::default(),
            window: None,
            press_seq: 0,
            _player_changed,
            _library_changed,
        }
    }

    /// The buttons are set on the panel's settings page only.
    fn config_menu(
        &self,
        menu: PopupMenu,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> PopupMenu {
        menu
    }

    /// Not [`panel::icon_control`]: that fires on mouse down, and a hold has to swallow the click
    /// it started.
    fn mode_control(
        &self,
        button: ModeButton,
        icon: &'static str,
        color: gpui::Rgba,
        tip: String,
        press: Option<&PiecePress>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let key = match button {
            ModeButton::Shuffle => "shuffle",
            ModeButton::Crossfade => "crossfade",
            ModeButton::Speed => "speed",
            ModeButton::Random => "random",
        };

        if button == ModeButton::Random && !crate::player::similar_ready() {
            return panel::icon_control(
                icon,
                color,
                panel::Tip::keyed(key, tip_with(tip, press)),
                |this: &mut Self, cx| this.play_draw(cx),
                cx,
            );
        }

        let tip = panel::Tip::keyed(
            key,
            tip_with(
                match button {
                    ModeButton::Shuffle => {
                        rox_i18n::t!("playback-hold-order", tip = tip).to_string()
                    }
                    ModeButton::Crossfade => {
                        rox_i18n::t!("playback-hold-length", tip = tip).to_string()
                    }
                    ModeButton::Speed => rox_i18n::t!("playback-hold-speed", tip = tip).to_string(),
                    ModeButton::Random => rox_i18n::t!("playback-hold-draw", tip = tip).to_string(),
                },
                press,
            ),
        );
        tip.apply(
            div()
                .relative()
                .p(tokens::ICON_PAD)
                .rounded(tokens::RADIUS)
                .children(rox_panel_kit::ui::control_edge(tokens::RADIUS))
                .hover(|d| d.bg(palette::bg_control()))
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                        this.press_mode(button, event.position, window, cx)
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| this.release_mode(cx)),
                )
                .child(svg().path(icon).size(px(16.)).text_color(color))
                .child(
                    div().absolute().top(px(0.)).right(px(0.)).child(
                        svg()
                            .path(icons::CHEVRON_DOWN)
                            .size(px(7.))
                            .text_color(palette::text_faint()),
                    ),
                ),
        )
    }

    fn press_mode(
        &mut self,
        button: ModeButton,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.press_seq = self.press_seq.wrapping_add(1);
        let seq = self.press_seq;
        self.press = Some(ModePress {
            seq,
            button,
            opened: false,
        });
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(SHUFFLE_HOLD).await;
            this.update_in(cx, |this, window, cx| {
                let held = this
                    .press
                    .as_ref()
                    .is_some_and(|press| press.seq == seq && !press.opened);
                if !held {
                    return;
                }
                if let Some(press) = this.press.as_mut() {
                    press.opened = true;
                }
                this.open_mode_menu(button, at, window, cx);
            })
            .ok();
        })
        .detach();
    }

    fn release_mode(&mut self, cx: &mut Context<Self>) {
        let Some(press) = self.press.take() else {
            return;
        };
        if press.opened {
            return;
        }
        match press.button {
            ModeButton::Shuffle => self
                .state
                .player
                .update(cx, |player, cx| player.toggle_shuffle(cx)),
            ModeButton::Crossfade => self
                .state
                .player
                .update(cx, |player, cx| player.toggle_crossfade(cx)),
            ModeButton::Speed => self
                .state
                .player
                .update(cx, |player, cx| player.toggle_speed(cx)),
            ModeButton::Random => self.play_draw(cx),
        }
    }

    fn open_mode_menu(
        &mut self,
        button: ModeButton,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let menu = match button {
            ModeButton::Shuffle => self.shuffle_menu(window, cx),
            ModeButton::Crossfade => self.crossfade_menu(window, cx),
            ModeButton::Speed => self.speed_menu(window, cx),
            ModeButton::Random => self.random_menu(window, cx),
        };
        menu.focus_handle(cx).focus(window);
        let subscription = cx.subscribe(&menu, |this, _, _: &DismissEvent, cx| {
            this.mode_menu = None;
            cx.notify();
        });
        self.mode_menu = Some((at, menu, subscription));
        cx.notify();
    }

    fn shuffle_menu(&self, window: &mut Window, cx: &mut Context<Self>) -> Entity<PopupMenu> {
        let current = self.state.player.read(cx).shuffle_mode();
        let groupings = self.state.player.read(cx).keep_groupings();
        let player = self.state.player.clone();
        PopupMenu::build(window, cx, move |menu, _, _| {
            // A left check replaces the row's icon instead of joining it.
            let mut menu = menu.check_side(Side::Right);

            let similar = crate::player::similar_ready();
            for mode in ShuffleMode::ALL {
                if mode == ShuffleMode::Similar && !similar {
                    continue;
                }

                let player = player.clone();
                menu = menu.item(
                    PopupMenuItem::new(shuffle_label(mode))
                        .icon(Icon::default().path(mode_icon(mode)))
                        .checked(mode == current)
                        .on_click(move |_, _, cx| {
                            player.update(cx, |player, cx| player.set_shuffle_mode(mode, cx));
                        }),
                );
            }

            let player = player.clone();
            menu.separator().item(
                PopupMenuItem::element(move |_, _| {
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(tokens::SPACE_MD)
                        .w_full()
                        .child(rox_i18n::t!("settings-playback-keep-groupings"))
                        .child(panel::toggle_face(groupings))
                })
                .on_click(move |_, _, cx| {
                    player.update(cx, |player, cx| player.set_keep_groupings(!groupings, cx));
                }),
            )
        })
    }

    fn random_menu(&self, window: &mut Window, cx: &mut Context<Self>) -> Entity<PopupMenu> {
        let current = self.random_mode();
        let weak = cx.entity().downgrade();
        PopupMenu::build(window, cx, move |menu, _, _| {
            let mut menu = menu.check_side(Side::Right);
            for mode in RandomMode::ALL {
                let weak = weak.clone();
                menu = menu.item(
                    PopupMenuItem::new(mode.label())
                        .icon(Icon::default().path(draw_icon(mode)))
                        .checked(mode == current)
                        .on_click(move |_, _, cx| {
                            let Some(this) = weak.upgrade() else { return };
                            this.update(cx, |this, cx| {
                                this.config.random_mode = mode;
                                cx.notify();
                            });
                        }),
                );
            }
            menu
        })
    }

    fn crossfade_menu(&self, window: &mut Window, cx: &mut Context<Self>) -> Entity<PopupMenu> {
        let player = self.state.player.read(cx);
        let current = player.crossfade_secs();
        let albums = player.crossfade_albums();
        let entity = self.state.player.clone();

        let mut lengths = CROSSFADE_LENGTHS.to_vec();
        if !lengths.iter().any(|secs| is_length(*secs, current)) {
            lengths.push(current);
            lengths.sort_by(f32::total_cmp);
        }
        PopupMenu::build(window, cx, move |menu, _, _| {
            let mut menu = menu.check_side(Side::Right);
            for secs in lengths.iter().copied() {
                let player = entity.clone();
                menu = menu.item(
                    PopupMenuItem::new(length_label(secs))
                        .icon(Icon::default().path(icons::BLEND))
                        .checked(is_length(secs, current))
                        .on_click(move |_, _, cx| {
                            player.update(cx, |player, cx| player.set_crossfade_secs(secs, cx));
                        }),
                );
            }

            if current <= 0.0 {
                return menu;
            }
            let player = entity.clone();
            menu.separator().item(
                PopupMenuItem::element(move |_, _| {
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(tokens::SPACE_MD)
                        .w_full()
                        .child(rox_i18n::t!("playback-crossfade-inside-albums"))
                        .child(panel::toggle_face(albums))
                })
                .on_click(move |_, _, cx| {
                    player.update(cx, |player, cx| player.set_crossfade_albums(!albums, cx));
                }),
            )
        })
    }

    fn speed_menu(&self, window: &mut Window, cx: &mut Context<Self>) -> Entity<PopupMenu> {
        let player = self.state.player.read(cx);
        let current = player.speed();
        let keep_pitch = player.keep_pitch();
        let pitch = player.pitch();
        let entity = self.state.player.clone();

        let mut speeds = SPEEDS.to_vec();
        if !speeds.iter().any(|speed| is_speed(*speed, current)) {
            speeds.push(current);
            speeds.sort_by(f32::total_cmp);
        }

        PopupMenu::build(window, cx, move |menu, window, cx| {
            let mut menu = menu.check_side(Side::Right);
            for speed in speeds.iter().copied() {
                let player = entity.clone();
                menu = menu.item(
                    PopupMenuItem::new(speed_label(speed))
                        .icon(Icon::default().path(icons::GAUGE))
                        .checked(is_speed(speed, current))
                        .on_click(move |_, _, cx| {
                            player.update(cx, |player, cx| player.set_speed(speed, cx));
                        }),
                );
            }

            let player = entity.clone();
            menu.separator()
                .item(
                    PopupMenuItem::element(move |_, _| {
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(tokens::SPACE_MD)
                            .w_full()
                            .child(rox_i18n::t!("playback-speed-keep-pitch"))
                            .child(panel::toggle_face(keep_pitch))
                    })
                    .on_click(move |_, _, cx| {
                        player.update(cx, |player, cx| player.set_keep_pitch(!keep_pitch, cx));
                    }),
                )
                .submenu(
                    rox_i18n::t!("playback-pitch", pitch = pitch_label(pitch)),
                    window,
                    cx,
                    move |menu, _, _| pitch_rows(menu, pitch, &entity),
                )
        })
    }

    fn volume_control(
        &self,
        volume: f32,
        muted: bool,
        press: Option<&PiecePress>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (speaker, color) = if muted {
            (icons::VOLUME_X, palette::text_faint())
        } else if volume <= 0.5 {
            (icons::VOLUME_1, palette::text())
        } else {
            (icons::VOLUME_2, palette::text())
        };

        let percent = (volume * 100.0).round() as u64;
        let tip = if muted {
            rox_i18n::t!("playback-volume-tip-muted", percent = percent).to_string()
        } else {
            rox_i18n::t!("playback-volume-tip-unmuted", percent = percent).to_string()
        };
        panel::Tip::keyed("volume", tip_with(tip, press)).apply(
            div()
                .flex_none()
                .p(tokens::ICON_PAD)
                .rounded(tokens::RADIUS)
                .children(rox_panel_kit::ui::control_edge(tokens::RADIUS))
                .hover(|d| d.bg(palette::bg_control()))
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this: &mut Self, _, _, cx| {
                        this.state
                            .player
                            .update(cx, |player, cx| player.toggle_mute(cx));
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this: &mut Self, event: &gpui::MouseDownEvent, _, cx| {
                        // The tab panel opens its dropdown on a body right-click; swallow this or
                        // the slider opens under a menu.
                        cx.stop_propagation();
                        this.volume_at = Some(event.position);
                        cx.notify();
                    }),
                )
                .on_scroll_wheel(cx.listener(
                    |this: &mut Self, event: &gpui::ScrollWheelEvent, _, cx| {
                        super::volume_wheel(&this.state.player, event, cx);
                    },
                ))
                .child(svg().path(speaker).size(px(16.)).text_color(color)),
        )
    }

    fn volume_slider(
        &self,
        at: Point<Pixels>,
        volume: f32,
        muted: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let scrub = self.volume_scrub.clone();
        let player = self.state.player.clone();
        let look = tokens::slider_look();
        let ceiling = rox_core::settings::volume_ceiling();
        let card = div()
            .occlude()
            .flex()
            .items_center()
            .gap(tokens::SPACE_SM)
            .p(tokens::SPACE_SM)
            .rounded(tokens::RADIUS)
            .bg(palette::bg_menu_opaque())
            .border_1()
            .border_color(palette::border())
            .shadow_md()
            .child(
                div()
                    .w(VOLUME_POP_W)
                    .flex_none()
                    .h(tokens::CONTROL_H)
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(
                            move |this: &mut Self, event: &gpui::MouseDownEvent, _, cx| {
                                this.volume_scrub.begin();
                                if let Some(fraction) = this.volume_scrub.fraction(event.position.x)
                                {
                                    let volume = panel::fraction_volume(fraction, ceiling);
                                    this.state
                                        .player
                                        .update(cx, |player, cx| player.set_volume(volume, cx));
                                }
                                cx.notify();
                            },
                        ),
                    )
                    .child(
                        canvas(
                            {
                                let scrub = scrub.clone();
                                move |bounds, _, _| scrub.set_bounds(bounds)
                            },
                            move |bounds, _, window, _| {
                                panel::paint_volume_slider(
                                    volume, ceiling, muted, look, bounds, window,
                                );
                                panel::scrub_on_paint(&scrub, window, {
                                    let player = player.clone();
                                    move |fraction, cx| {
                                        let volume = panel::fraction_volume(fraction, ceiling);
                                        player
                                            .update(cx, |player, cx| player.set_volume(volume, cx))
                                    }
                                });
                            },
                        )
                        .size_full(),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .whitespace_nowrap()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::format::format_percent(
                        (volume * 100.0).round() as f64
                    )),
            );
        deferred(
            anchored().child(
                overlay_layer(window)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this: &mut Self, _, _, cx| this.close_volume(cx)),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this: &mut Self, _, _, cx| this.close_volume(cx)),
                    )
                    .child(
                        anchored()
                            .position(at)
                            .snap_to_window_with_margin(px(8.))
                            .child(card),
                    ),
            ),
        )
        .with_priority(1)
        .into_any_element()
    }

    fn close_volume(&mut self, cx: &mut Context<Self>) {
        self.volume_at = None;
        self.volume_scrub.end();
        cx.notify();
    }

    fn current_marks(&mut self, cx: &App) -> Marks {
        let Some(key) = TrackSource::Playing.resolve(&self.state, cx) else {
            self.marks.clear();
            return Marks::default();
        };

        self.marks.resolve(&key, self.state.library.read(cx))
    }

    fn press(&self, item: PlaybackItem) -> Option<PiecePress> {
        self.config.piece_actions.press(item.action_slot()?)
    }

    fn random_mode(&self) -> RandomMode {
        if self.config.random_mode == RandomMode::Similar && !crate::player::similar_ready() {
            return RandomMode::Random;
        }
        self.config.random_mode
    }

    fn play_draw(&mut self, cx: &mut Context<Self>) {
        let library = self.state.library.clone();
        let mut mode = self.random_mode();

        if mode == RandomMode::Similar {
            let player = self.state.player.clone();
            if let Some(task) = plugins::play_similar_to_playing(library.clone(), player, cx) {
                cx.background_executor()
                    .spawn(async move {
                        if let Err(e) = task.await {
                            log::warn!("play similar: {e}");
                        }
                    })
                    .detach();
                return;
            }

            if !crate::settings::similarity_ready() {
                mode = RandomMode::Random;
            }
        }

        self.state.player.update(cx, |player, cx| match mode {
            RandomMode::Random => player.play_random(&library, cx),
            RandomMode::Similar => player.play_similar(&library, cx),
        });
    }
}

impl PanelSettings for TransportPanel {
    fn state(&self) -> AppState {
        self.state.clone()
    }

    fn has_slider(&self) -> bool {
        true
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
        let has_play = self.config.items.contains(&PlaybackItem::Play);
        let has_random = self.config.items.contains(&PlaybackItem::Random);
        let draws = RandomMode::ALL.map(|mode| (gpui::SharedString::from(mode.label()), mode));

        PageBody::new().section(Section::bare(q, |rows| {
            align_rows(
                rows,
                self.config.align,
                |this: &mut Self, align, cx| {
                    this.config.align = align;
                    cx.notify();
                },
                cx,
            )
            .block(
                "playback-buttons",
                &["order", "reorder", "hide", "show"],
                panel::arrange_editor_with_actions(
                    "playback-items",
                    ITEMS,
                    &self.config.items,
                    ActionSlots {
                        slot: PlaybackItem::action_slot,
                        actions: |this: &mut Self| &mut this.config.piece_actions,
                        window: |this| this.window,
                    },
                    &self.config.piece_actions,
                    |this: &mut Self, items, cx| {
                        this.config.items = items;
                        cx.notify();
                    },
                    cx,
                ),
            )
            .when(has_random, |rows| {
                rows.keyed(
                    "playback-random-draws",
                    &["shuffle", "similar", "dice"],
                    panel::choices_shared(
                        &draws,
                        self.random_mode(),
                        |this: &mut Self, mode, cx| {
                            this.config.random_mode = mode;
                            cx.notify();
                        },
                        cx,
                    ),
                )
            })
            .when(has_play, |rows| {
                rows.keyed(
                    "playback-play-highlight",
                    &["accent", "circle", "square", "fill"],
                    panel::choices_shared(
                        &[
                            (
                                rox_i18n::t!("playback-highlight-circle"),
                                PlayHighlight::Circle,
                            ),
                            (
                                rox_i18n::t!("playback-highlight-square"),
                                PlayHighlight::Square,
                            ),
                            (rox_i18n::t!("shader-pick-none"), PlayHighlight::None),
                        ],
                        self.config.play_highlight,
                        |this: &mut Self, highlight, cx| {
                            this.config.play_highlight = highlight;
                            cx.notify();
                        },
                        cx,
                    ),
                )
            })
        }))
    }
}

impl Render for TransportPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.window = Some(window.window_handle());
        let chrome = self.config.chrome.clone();
        let focus = self.focus.clone();
        let body = panel::themed(&chrome, || self.body(window, cx).track_focus(&focus));

        let pulses = ab_pulses(
            self.ab_waiting.is_some(),
            &self.config.items,
            rox_core::settings::reduce_motion(),
        );
        if self.outro.is_some() || pulses {
            window.request_animation_frame();
        }
        body
    }
}

// A strip without the A-B button has no dot to pulse, so it asks for no frames.
fn ab_pulses(waiting: bool, items: &[PlaybackItem], still: bool) -> bool {
    waiting && !still && items.contains(&PlaybackItem::AbRepeat)
}

impl TransportPanel {
    fn body(&mut self, window: &Window, cx: &mut Context<Self>) -> Div {
        let player = self.state.player.read(cx);
        let playing = player.is_playing();
        let active = player.is_active();

        let waiting = player.stream_state().filter(|state| {
            matches!(
                state,
                StreamState::Opening | StreamState::Reconnecting | StreamState::Waiting
            )
        });

        let opening = player.opening().is_some();
        let volume = player.volume();
        let muted = player.muted();

        let (loop_icon, loop_color, loop_tip) = match player.loop_mode() {
            LoopMode::Off => (
                icons::REPEAT,
                palette::text_faint(),
                rox_i18n::t!("playback-loop-off"),
            ),
            LoopMode::All => (
                icons::REPEAT,
                palette::accent(),
                rox_i18n::t!("playback-loop-queue"),
            ),
            LoopMode::One => (
                icons::REPEAT_1,
                palette::accent(),
                rox_i18n::t!("playback-loop-track"),
            ),
        };

        let shuffle_mode = player.shuffle_mode();
        let shuffle_color = if player.shuffle() {
            palette::accent()
        } else {
            palette::text_faint()
        };
        let shuffle_tip = if player.shuffle() {
            shuffle_on(shuffle_mode).to_string()
        } else {
            rox_i18n::t!("playback-shuffle-off").to_string()
        };
        let continue_color = if player.continuation_mode() == continuation::Mode::Off {
            palette::text_faint()
        } else {
            palette::accent()
        };

        let continue_tip = match player.continuation_mode() {
            continuation::Mode::Off => rox_i18n::t!("playback-continue-off"),
            continuation::Mode::Continue => rox_i18n::t!("playback-continue-down-list"),
            continuation::Mode::Weighted => rox_i18n::t!("playback-continue-weighted"),
        };
        let crossfade_secs = player.crossfade_secs();
        let crossfade_color = if crossfade_secs > 0.0 {
            palette::accent()
        } else {
            palette::text_faint()
        };
        let crossfade_tip = if crossfade_secs > 0.0 {
            rox_i18n::t!(
                "playback-crossfade-tip",
                length = length_label(crossfade_secs)
            )
            .to_string()
        } else {
            rox_i18n::t!("playback-crossfade-off").to_string()
        };

        let (speed, pitch) = (player.speed(), player.pitch());
        let speed_tip = match (speed == 1.0, pitch == 0.0) {
            (true, true) => rox_i18n::t!("playback-speed-normal"),
            (false, true) => rox_i18n::t!("playback-speed-tip", speed = speed_label(speed)),
            (true, false) => rox_i18n::t!("playback-pitch", pitch = pitch_label(pitch)),
            (false, false) => rox_i18n::t!(
                "playback-speed-pitch-tip",
                speed = speed_label(speed),
                pitch = pitch_label(pitch)
            ),
        }
        .to_string();
        let speed_color = match speed == 1.0 && pitch == 0.0 {
            true => palette::text_faint(),
            false => palette::accent(),
        };

        let random_mode = self.random_mode();
        let random_tip = match random_mode {
            RandomMode::Random => rox_i18n::t!("playback-random-tip-random"),
            RandomMode::Similar => rox_i18n::t!("playback-random-tip-similar"),
        };
        let stop_after_color = if player.stop_after() {
            palette::accent()
        } else {
            palette::text_faint()
        };
        let stop_after_tip = if player.stop_after() {
            rox_i18n::t!("playback-stop-after-armed")
        } else {
            rox_i18n::t!("playback-stop-after-tip")
        };

        let ab = player.ab_state();
        let ab_color = match ab {
            AbState::Off => palette::text_faint(),
            AbState::ASet(_) => palette::text(),
            AbState::Looping(..) => palette::accent(),
        };

        match ab {
            AbState::ASet(_) => {
                if self.ab_waiting.is_none() {
                    self.ab_waiting = Some(Instant::now());
                }
            }
            _ => self.ab_waiting = None,
        }
        let still = rox_core::settings::reduce_motion();
        let ab_pulse = self.ab_waiting.map(|since| {
            if still {
                return 1.0;
            }

            let phase = since.elapsed().as_secs_f32() * std::f32::consts::TAU / AB_PULSE_SECS;
            AB_PULSE_FLOOR + (1.0 - AB_PULSE_FLOOR) * (0.5 + 0.5 * phase.cos())
        });
        let ab_tip = match ab {
            AbState::Off => rox_i18n::t!("playback-ab-tip-off").to_string(),
            AbState::ASet(a) => rox_i18n::t!("playback-ab-tip-a", a = fmt_time(a)).to_string(),
            AbState::Looping(a, b) => {
                rox_i18n::t!("playback-ab-tip-looping", a = fmt_time(a), b = fmt_time(b))
                    .to_string()
            }
        };

        let fade = player.crossfade();

        if fade.is_some() {
            self.outro = None;
            self.last_fade = fade;
        } else if let Some(last) = self.last_fade.take()
            && last.progress() >= OUTRO_FROM
        {
            self.outro = Some((Instant::now(), last.back));
        }

        let outro = self.outro.and_then(|(at, back)| {
            let t = rox_core::settings::motion_progress(at, tokens::EASE_SECS);
            (t < 1.0).then_some((back, (1.0 - t) * (1.0 - t)))
        });
        if outro.is_none() {
            self.outro = None;
        }

        let heart = if self.config.items.contains(&PlaybackItem::Favourite) {
            self.current_marks(cx)
        } else {
            Marks::default()
        };
        let (rating_id, rating_value) = if self.config.items.contains(&PlaybackItem::Rating) {
            let marks = self.current_marks(cx);
            (marks.id, marks.rating)
        } else {
            (None, 0)
        };

        let highlight = self.config.play_highlight;
        let play_ink = if highlight == PlayHighlight::None {
            palette::text()
        } else {
            palette::text_on_accent()
        };
        let mut controls: Vec<AnyElement> = Vec::new();
        for item in self.config.items.clone() {
            let press = self.press(item);
            let press = press.as_ref();
            let control = match item {
                PlaybackItem::Prev => panel::icon_control_fading(
                    icons::SKIP_BACK,
                    palette::text(),
                    panel::Tip::keyed(
                        "prev",
                        tip_with(rox_i18n::t!("playback-item-previous"), press),
                    ),
                    fade.filter(|fade| fade.back),
                    outro
                        .filter(|(back, _)| *back)
                        .map(|(_, strength)| strength),
                    |this: &mut Self, cx| this.state.player.update(cx, |p, cx| p.prev(cx)),
                    cx,
                )
                .into_any_element(),
                PlaybackItem::SeekBack => panel::icon_control(
                    icons::REWIND,
                    palette::text(),
                    panel::Tip::keyed(
                        "seek-back",
                        tip_with(rox_i18n::t!("playback-seek-back-tip"), press),
                    ),
                    |this: &mut Self, cx| this.state.player.update(cx, |p, _| p.seek_by(-10.0)),
                    cx,
                )
                .into_any_element(),
                PlaybackItem::Play => panel::Tip::keyed(
                    "play",
                    tip_with(
                        match waiting {
                            Some(StreamState::Reconnecting) => {
                                rox_i18n::t!("transport-live-reconnecting")
                            }
                            Some(StreamState::Waiting) => rox_i18n::t!("transport-waiting-disk"),
                            Some(_) => rox_i18n::t!("transport-live-opening"),
                            None if opening => rox_i18n::t!("transport-opening-track"),
                            None if playing => rox_i18n::t!("playback-pause"),
                            None => rox_i18n::t!("playback-item-play"),
                        },
                        press,
                    ),
                )
                .action(&TogglePlayback, PLAYBACK_TIP_SCOPE)
                .apply(
                    div()
                        .size(tokens::PLAY_SIZE)
                        .flex_none()
                        .map(|d| match highlight {
                            PlayHighlight::Circle => d
                                .rounded_full()
                                .bg(palette::accent())
                                .hover(|d| d.bg(palette::accent_hover())),
                            PlayHighlight::Square => d
                                .rounded(tokens::RADIUS)
                                .bg(palette::accent())
                                .hover(|d| d.bg(palette::accent_hover())),
                            PlayHighlight::None => d
                                .rounded(tokens::RADIUS)
                                .children(rox_panel_kit::ui::control_edge(tokens::RADIUS))
                                .hover(|d| d.bg(palette::bg_control())),
                        })
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this: &mut Self, _, _, cx| {
                                this.state.player.update(cx, |p, _| p.toggle_pause())
                            }),
                        )
                        .child(match waiting.is_some() || opening {
                            true => Spinner::new().color(play_ink.into()).into_any_element(),

                            false => svg()
                                .path(if playing { icons::PAUSE } else { icons::PLAY })
                                .size_4()
                                .text_color(play_ink)
                                .into_any_element(),
                        }),
                )
                .into_any_element(),
                PlaybackItem::SeekForward => panel::icon_control(
                    icons::FAST_FORWARD,
                    palette::text(),
                    panel::Tip::keyed(
                        "seek-forward",
                        tip_with(rox_i18n::t!("playback-seek-forward-tip"), press),
                    ),
                    |this: &mut Self, cx| this.state.player.update(cx, |p, _| p.seek_by(10.0)),
                    cx,
                )
                .into_any_element(),
                PlaybackItem::Next => panel::icon_control_fading(
                    icons::SKIP_FORWARD,
                    palette::text(),
                    panel::Tip::keyed("next", tip_with(rox_i18n::t!("playback-item-next"), press)),
                    fade.filter(|fade| !fade.back),
                    outro
                        .filter(|(back, _)| !*back)
                        .map(|(_, strength)| strength),
                    |this: &mut Self, cx| this.state.player.update(cx, |p, cx| p.next(cx)),
                    cx,
                )
                .into_any_element(),
                PlaybackItem::Stop => panel::icon_control(
                    icons::STOP,
                    if active {
                        palette::text()
                    } else {
                        palette::text_faint()
                    },
                    panel::Tip::keyed("stop", tip_with(rox_i18n::t!("playback-stop-tip"), press)),
                    |this: &mut Self, cx| this.state.player.update(cx, |p, cx| p.stop(cx)),
                    cx,
                )
                .into_any_element(),
                PlaybackItem::Volume => self
                    .volume_control(volume, muted, press, cx)
                    .into_any_element(),
                PlaybackItem::Repeat => panel::icon_control(
                    loop_icon,
                    loop_color,
                    panel::Tip::keyed("loop", tip_with(loop_tip.clone(), press)),
                    |this: &mut Self, cx| this.state.player.update(cx, |p, cx| p.cycle_loop(cx)),
                    cx,
                )
                .into_any_element(),
                PlaybackItem::Shuffle => self
                    .mode_control(
                        ModeButton::Shuffle,
                        mode_icon(shuffle_mode),
                        shuffle_color,
                        shuffle_tip.clone(),
                        press,
                        cx,
                    )
                    .into_any_element(),
                PlaybackItem::Continue => panel::icon_control(
                    icons::INFINITY,
                    continue_color,
                    panel::Tip::keyed("continue", tip_with(continue_tip.clone(), press)),
                    |this: &mut Self, cx| {
                        this.state
                            .player
                            .update(cx, |p, cx| p.toggle_continuation(cx))
                    },
                    cx,
                )
                .into_any_element(),
                PlaybackItem::Crossfade => self
                    .mode_control(
                        ModeButton::Crossfade,
                        icons::BLEND,
                        crossfade_color,
                        crossfade_tip.clone(),
                        press,
                        cx,
                    )
                    .into_any_element(),
                PlaybackItem::Speed => self
                    .mode_control(
                        ModeButton::Speed,
                        icons::GAUGE,
                        speed_color,
                        speed_tip.clone(),
                        press,
                        cx,
                    )
                    .into_any_element(),
                PlaybackItem::Random => self
                    .mode_control(
                        ModeButton::Random,
                        draw_icon(random_mode),
                        palette::text(),
                        random_tip.to_string(),
                        press,
                        cx,
                    )
                    .into_any_element(),
                PlaybackItem::StopAfter => panel::icon_control(
                    icons::SQUARE_DASHED,
                    stop_after_color,
                    panel::Tip::keyed("stop-after", tip_with(stop_after_tip.clone(), press)),
                    |this: &mut Self, cx| {
                        this.state
                            .player
                            .update(cx, |p, cx| p.toggle_stop_after(cx))
                    },
                    cx,
                )
                .into_any_element(),
                PlaybackItem::AbRepeat => panel::icon_control(
                    icons::MOVE_HORIZONTAL,
                    ab_color,
                    panel::Tip::keyed("ab-repeat", tip_with(ab_tip.clone(), press)),
                    |this: &mut Self, cx| this.state.player.update(cx, |p, cx| p.ab_mark(cx)),
                    cx,
                )
                .when_some(ab_pulse, |d, strength| {
                    d.child(
                        div()
                            .absolute()
                            .top(px(2.))
                            .right(px(2.))
                            .size(AB_DOT)
                            .rounded_full()
                            .bg(palette::alpha(
                                palette::accent(),
                                (0xff as f32 * strength) as u8,
                            )),
                    )
                })
                .into_any_element(),
                PlaybackItem::Favourite => {
                    let (glyph, lit) = heart.heart();
                    panel::Tip::keyed("favourite", tip_with(heart.heart_tip(), press))
                        .apply(
                            div()
                                .flex_none()
                                .p(tokens::ICON_PAD)
                                .rounded(tokens::RADIUS)
                                .children(rox_panel_kit::ui::control_edge(tokens::RADIUS))
                                .child(svg().path(glyph).size(px(16.)).text_color(if lit {
                                    palette::accent()
                                } else {
                                    palette::text_faint()
                                }))
                                .when(heart.id.is_none(), |d| d.opacity(0.4))
                                .when_some(heart.id, |d, id| {
                                    d.cursor_pointer()
                                        .hover(|d| d.bg(palette::bg_control()))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this: &mut Self, _, _, cx| {
                                                plugin_favourites::toggle(
                                                    &this.state.library,
                                                    id,
                                                    cx,
                                                );
                                            }),
                                        )
                                }),
                        )
                        .into_any_element()
                }
                PlaybackItem::Rating => {
                    let state = self.state.clone();

                    let key = rating_id.unwrap_or(-1) as u64;
                    let control = rating_ui::control(key, rating_value, move |rating, _, cx| {
                        let Some(id) = rating_id else { return };
                        state
                            .library
                            .update(cx, |library, cx| library.rate(id, rating, cx));
                    });
                    let stars = div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .p(tokens::ICON_PAD)
                        .when(rating_id.is_none(), |d| d.opacity(0.4))
                        .child(control);

                    match press {
                        Some(press) => panel::Tip::keyed("rating", press.tip.clone())
                            .apply(stars)
                            .into_any_element(),
                        None => stars.into_any_element(),
                    }
                }
                PlaybackItem::Spacer(length) => panel::spacer(length).into_any_element(),
                PlaybackItem::Divider(style) => {
                    panel::divider(style, panel::bar_height(1.0)).into_any_element()
                }
            };

            controls.push(match press {
                Some(press) => press
                    .listen(
                        div()
                            .id(("pressed", controls.len()))
                            .flex_none()
                            .child(control),
                    )
                    .into_any_element(),
                None => control,
            });
        }

        div()
            .size_full()
            .bg(palette::bg_root())
            .flex()
            .items_center()
            .map(|d| justify(d, self.config.align))
            .gap(tokens::SPACE_XS)
            .px(tokens::SPACE_SM)
            .children(controls)
            .when_some(self.mode_menu.as_ref(), |strip, (at, menu, _)| {
                strip.child(
                    deferred(
                        anchored().child(
                            overlay_layer(window).child(
                                anchored()
                                    .position(*at)
                                    .snap_to_window_with_margin(px(8.))
                                    .child(menu.clone()),
                            ),
                        ),
                    )
                    .with_priority(1),
                )
            })
            .when_some(self.volume_at, |strip, at| {
                strip.child(self.volume_slider(at, volume, muted, window, cx))
            })
    }
}

transport_panel!(
    TransportPanel,
    "playback",
    rox_i18n::t!("panel-title-playback"),
    min_w = |_: &TransportPanel| rox_dock::resizable::PANEL_MIN_SIZE
);

#[cfg(test)]
mod tests {
    use rox_panel_api::piece_actions::PieceSlot;

    use super::{
        CROSSFADE_LENGTHS, DividerStyle, GapLength, PlaybackItem, RandomMode, SPEEDS,
        TransportConfig, ab_pulses, is_length, is_speed, length_label, pitch_label, speed_label,
    };

    #[test]
    fn a_button_saves_its_action_under_its_own_name() {
        for spec in super::ITEMS {
            if let Some(slot) = spec.value.action_slot() {
                let saved = serde_json::to_value(spec.value).unwrap();
                assert_eq!(saved.as_str(), Some(slot.name));
            }
        }

        let mut config: TransportConfig = serde_json::from_str("{}").unwrap();
        let saved = serde_json::to_value(&config).unwrap();
        assert!(saved.get("piece_actions").is_none());

        config
            .piece_actions
            .set_action(PieceSlot::button("next"), "stop".into());
        let saved = serde_json::to_value(&config).unwrap();
        let back: TransportConfig = serde_json::from_value(saved).unwrap();
        assert!(back.piece_actions == config.piece_actions);
    }

    #[test]
    fn a_speed_reads_as_a_multiple_and_one_between_presets_as_itself() {
        rox_i18n::pin_thread_locale("en-CA");
        assert_eq!(speed_label(1.0), "1x");
        assert_eq!(speed_label(2.0), "2x");
        assert_eq!(speed_label(0.85), "0.85x");
        assert_eq!(speed_label(1.5), "1.5x");
        assert_eq!(speed_label(1.1), "1.1x");

        assert_eq!(pitch_label(3.0), "+3");
        assert_eq!(pitch_label(0.0), "0");
        assert_eq!(pitch_label(-1.5), "-1.5");

        assert!(SPEEDS.iter().any(|preset| is_speed(*preset, 1.0)));
        assert!(!SPEEDS.iter().any(|preset| is_speed(*preset, 1.1)));

        rox_i18n::pin_thread_locale("de");
        assert_eq!(speed_label(1.25), "1,25x");
    }

    #[test]
    fn the_a_b_dot_pulses_only_where_it_is_drawn_and_motion_is_on() {
        let stock = TransportConfig::default().items;
        let mut with_ab = stock.clone();
        with_ab.push(PlaybackItem::AbRepeat);

        assert!(ab_pulses(true, &with_ab, false));
        assert!(!ab_pulses(true, &stock, false), "no button, no frames");
        assert!(!ab_pulses(true, &with_ab, true), "Reduce Motion holds it");
        assert!(!ab_pulses(false, &with_ab, false), "nothing to wait for");
    }

    #[test]
    fn a_length_between_the_presets_reads_as_itself() {
        assert_eq!(length_label(0.0), "Off");
        assert_eq!(length_label(4.0), "4 s");
        assert_eq!(length_label(10.0), "10 s");
        assert_eq!(length_label(4.3), "4.3 s");

        assert_eq!(length_label(3.999), "4 s");

        assert!(is_length(4.0, 4.0));
        assert!(!is_length(4.0, 4.3));
        assert!(
            !CROSSFADE_LENGTHS
                .iter()
                .any(|preset| is_length(*preset, 4.3))
        );
    }

    #[test]
    fn missing_toggles_default_to_the_stock_strip() {
        let config: TransportConfig = serde_json::from_str("{}").unwrap();
        assert!(config.items == TransportConfig::default().items);
    }

    #[test]
    fn legacy_toggles_fold_in_render_order() {
        let config: TransportConfig =
            serde_json::from_str(r#"{"seek": false, "shuffle": false, "stop": true}"#).unwrap();
        assert!(
            config.items
                == vec![
                    PlaybackItem::Prev,
                    PlaybackItem::Play,
                    PlaybackItem::Next,
                    PlaybackItem::Stop,
                    PlaybackItem::Repeat,
                ]
        );
    }

    #[test]
    fn continue_and_crossfade_are_opt_in() {
        let stock = TransportConfig::default();
        assert!(!stock.items.contains(&PlaybackItem::Continue));
        assert!(!stock.items.contains(&PlaybackItem::Crossfade));

        let legacy: TransportConfig = serde_json::from_str(r#"{"shuffle": true}"#).unwrap();
        assert!(!legacy.items.contains(&PlaybackItem::Continue));
        assert!(!legacy.items.contains(&PlaybackItem::Crossfade));

        let picked: TransportConfig =
            serde_json::from_str(r#"{"items": ["play", "continue", "crossfade"]}"#).unwrap();
        assert!(
            picked.items
                == vec![
                    PlaybackItem::Play,
                    PlaybackItem::Continue,
                    PlaybackItem::Crossfade
                ]
        );
    }

    #[test]
    fn volume_and_favourite_are_opt_in() {
        let stock = TransportConfig::default();
        assert!(!stock.items.contains(&PlaybackItem::Volume));
        assert!(!stock.items.contains(&PlaybackItem::Favourite));

        let legacy: TransportConfig =
            serde_json::from_str(r#"{"stop": true, "random": true}"#).unwrap();
        assert!(!legacy.items.contains(&PlaybackItem::Volume));
        assert!(!legacy.items.contains(&PlaybackItem::Favourite));

        let picked: TransportConfig =
            serde_json::from_str(r#"{"items": ["volume", "play", "favourite"]}"#).unwrap();
        assert!(
            picked.items
                == vec![
                    PlaybackItem::Volume,
                    PlaybackItem::Play,
                    PlaybackItem::Favourite
                ]
        );

        let saved = serde_json::to_value(&picked).unwrap();
        let back: TransportConfig = serde_json::from_value(saved).unwrap();
        assert!(back.items == picked.items);
    }

    #[test]
    fn the_draw_mode_defaults_to_random_and_round_trips() {
        assert!(TransportConfig::default().random_mode == RandomMode::Random);

        let legacy: TransportConfig = serde_json::from_str(r#"{"random": true}"#).unwrap();
        assert!(legacy.random_mode == RandomMode::Random);

        let picked: TransportConfig =
            serde_json::from_str(r#"{"items": ["random"], "random_mode": "similar"}"#).unwrap();
        assert!(picked.random_mode == RandomMode::Similar);

        let saved = serde_json::to_value(&picked).unwrap();
        let back: TransportConfig = serde_json::from_value(saved).unwrap();
        assert!(back.random_mode == RandomMode::Similar);
    }

    #[test]
    fn item_lists_read_ordered_and_deduped() {
        let config: TransportConfig =
            serde_json::from_str(r#"{"items": ["shuffle", "play", "shuffle"]}"#).unwrap();
        assert!(config.items == vec![PlaybackItem::Shuffle, PlaybackItem::Play]);

        let saved = serde_json::to_value(&config).unwrap();
        let back: TransportConfig = serde_json::from_value(saved).unwrap();
        assert!(back.items == config.items);
    }

    #[test]
    fn dividers_repeat_and_round_trip() {
        let config: TransportConfig =
            serde_json::from_str(r#"{"items": ["prev", "divider", "play", "divider", "next"]}"#)
                .unwrap();
        assert!(
            config.items
                == vec![
                    PlaybackItem::Prev,
                    PlaybackItem::Divider(DividerStyle::Stretch),
                    PlaybackItem::Play,
                    PlaybackItem::Divider(DividerStyle::Stretch),
                    PlaybackItem::Next,
                ]
        );

        let saved = serde_json::to_value(&config).unwrap();
        assert!(saved["items"][1] == "divider");

        let back: TransportConfig = serde_json::from_value(saved).unwrap();
        assert!(back.items == config.items);
    }

    #[test]
    fn builtin_presets_round_trip_through_the_dump() {
        let presets = super::builtin_presets();
        let keys: std::collections::HashSet<_> = presets.iter().map(|(key, _)| *key).collect();
        assert_eq!(keys.len(), presets.len());

        for (key, config) in presets {
            let info = rox_dock::PanelInfo::panel(serde_json::to_value(&config).unwrap());
            let back: TransportConfig = crate::panel::config_from_info(&info);

            assert!(back.align == config.align, "{key}");
            assert!(back.play_highlight == config.play_highlight, "{key}");
            assert!(back.random_mode == config.random_mode, "{key}");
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
        let config: TransportConfig =
            serde_json::from_value(serde_json::json!({ "items": saved.clone() })).unwrap();
        assert!(
            config.items
                == vec![
                    PlaybackItem::Spacer(GapLength::Stretch),
                    PlaybackItem::Spacer(GapLength::Small),
                    PlaybackItem::Divider(DividerStyle::Stretch),
                    PlaybackItem::Divider(DividerStyle::Large),
                    PlaybackItem::Divider(DividerStyle::Bar),
                ]
        );
        assert_eq!(serde_json::to_value(&config).unwrap()["items"], saved);
    }
}
