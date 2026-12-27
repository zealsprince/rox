use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, AnyWindowHandle, App, Bounds, Context, Corner, Div, EventEmitter, FocusHandle,
    Focusable, MouseButton, MouseUpEvent, Pixels, Subscription, WeakEntity, Window, anchored,
    canvas, div, point, prelude::*, px, svg,
};
use gpui_component::menu::PopupMenu;
use gpui_component::tooltip::Tooltip;
use rox_design::palette::deferred;
use rox_dock::{Panel, PanelEvent, TabPanel};
use rox_panel_api::piece_actions::{ActionSlots, PieceActions, PiecePress, PieceSlot, tip_with};
use serde::{Deserialize, Serialize};

use crate::assets::icons;
use crate::design::{palette, tokens};
use crate::panel::{
    self, Align, AppState, DividerStyle, GapLength, PageBody, PanelChrome, PanelSettings, Query,
    ScrubState, Section, align_rows, justify,
};
use crate::panel_settings;
use crate::player::observe_view;

use super::{default_true, transport_panel};

#[derive(Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum PiecePos {
    #[default]
    Left,
    Right,
    Hidden,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VolumeItem {
    Icon,
    Slider,
    Percent,
    Spacer(GapLength),
    Divider(DividerStyle),
}

impl VolumeItem {
    /// How its action is saved.
    fn action_slot(self) -> Option<PieceSlot> {
        match self {
            VolumeItem::Percent => Some(PieceSlot::readout("percent")),

            VolumeItem::Icon => Some(PieceSlot::button("icon")),

            VolumeItem::Slider | VolumeItem::Spacer(_) | VolumeItem::Divider(_) => None,
        }
    }
}

impl panel::ArrangeItem for VolumeItem {
    fn catalog() -> &'static [panel::ArrangeSpec<Self>] {
        ITEMS
    }
}

const ITEMS: &[panel::ArrangeSpec<VolumeItem>] = &[
    panel::ArrangeSpec {
        key: "volume-item-icon",
        icon: Some(icons::VOLUME_2),
        value: VolumeItem::Icon,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "volume-item-slider",
        icon: Some(icons::SLIDERS),
        value: VolumeItem::Slider,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "volume-item-percent",
        icon: None,
        value: VolumeItem::Percent,
        repeats: false,
        variants: &[],
    },
    rox_panel_api::spacer_spec!(VolumeItem::Spacer),
    rox_panel_api::divider_spec!(VolumeItem::Divider),
];

#[derive(Clone, Serialize, Deserialize)]
#[serde(from = "VolumeConfigDump")]
pub struct VolumeConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    pub align: Align,
    pub stretch: bool,
    pub percent_db: bool,
    /// The slider opens as a vertical pop-out from the speaker instead of sitting in the row. It
    /// is never in `items` while this is on.
    pub hover_slider: bool,
    /// Turning the hover on is what took the slider out of the row, so turning it off puts the
    /// slider back. A slider that was already hidden stays hidden.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hover_took_slider: bool,
    #[serde(serialize_with = "panel::serialize_items")]
    pub items: Vec<VolumeItem>,
    /// The command a double-click on each piece runs.
    #[serde(default, skip_serializing_if = "PieceActions::is_empty")]
    pub piece_actions: PieceActions,
}

impl Default for VolumeConfig {
    fn default() -> Self {
        VolumeConfig {
            chrome: PanelChrome::default(),
            align: Align::default(),
            stretch: false,
            percent_db: false,
            hover_slider: false,
            hover_took_slider: false,
            items: vec![VolumeItem::Icon, VolumeItem::Slider, VolumeItem::Percent],
            piece_actions: PieceActions::default(),
        }
    }
}

pub fn builtin_presets() -> Vec<(&'static str, VolumeConfig)> {
    vec![
        (
            "volume-preset-fader",
            VolumeConfig {
                stretch: true,
                percent_db: true,
                items: vec![VolumeItem::Slider, VolumeItem::Percent],
                ..VolumeConfig::default()
            },
        ),
        (
            "volume-preset-icon-only",
            VolumeConfig {
                align: Align::Center,
                items: vec![VolumeItem::Icon],
                ..VolumeConfig::default()
            },
        ),
        (
            "volume-preset-hover",
            VolumeConfig {
                align: Align::Center,
                hover_slider: true,
                items: vec![VolumeItem::Icon],
                ..VolumeConfig::default()
            },
        ),
    ]
}

#[derive(Deserialize)]
#[serde(untagged)]
enum PieceDump {
    Legacy(bool),
    Pos(PiecePos),
}

impl PieceDump {
    fn fold(self, stock: PiecePos) -> PiecePos {
        match self {
            PieceDump::Legacy(true) => stock,
            PieceDump::Legacy(false) => PiecePos::Hidden,
            PieceDump::Pos(pos) => pos,
        }
    }
}

#[derive(Deserialize)]
struct VolumeConfigDump {
    #[serde(flatten)]
    chrome: PanelChrome,
    #[serde(default)]
    align: Align,
    #[serde(default)]
    stretch: bool,
    #[serde(default)]
    percent_db: bool,
    #[serde(default)]
    hover_slider: bool,
    #[serde(default)]
    hover_took_slider: bool,
    #[serde(default)]
    items: Option<Vec<panel::SavedItem<VolumeItem>>>,
    #[serde(default)]
    piece_actions: PieceActions,
    #[serde(default)]
    icon_only: bool,
    #[serde(default = "piece_on")]
    icon: PieceDump,
    #[serde(default = "default_true")]
    slider: bool,
    #[serde(default = "piece_on")]
    percent: PieceDump,
}

fn piece_on() -> PieceDump {
    PieceDump::Legacy(true)
}

impl From<VolumeConfigDump> for VolumeConfig {
    fn from(dump: VolumeConfigDump) -> Self {
        let items = match dump.items {
            Some(items) => panel::dedup(ITEMS, items.into_iter().map(|item| item.0).collect()),
            None => {
                let icon = dump.icon.fold(PiecePos::Left);
                let icon = if dump.icon_only && icon == PiecePos::Hidden {
                    PiecePos::Left
                } else {
                    icon
                };
                let slider = dump.slider && !dump.icon_only;
                let percent = if dump.icon_only {
                    PiecePos::Hidden
                } else {
                    dump.percent.fold(PiecePos::Right)
                };
                let mut items = Vec::new();
                if icon == PiecePos::Left {
                    items.push(VolumeItem::Icon);
                }
                if percent == PiecePos::Left {
                    items.push(VolumeItem::Percent);
                }
                if slider {
                    items.push(VolumeItem::Slider);
                }
                if percent == PiecePos::Right {
                    items.push(VolumeItem::Percent);
                }
                if icon == PiecePos::Right {
                    items.push(VolumeItem::Icon);
                }
                items
            }
        };
        let mut config = VolumeConfig {
            chrome: dump.chrome,
            align: dump.align,
            stretch: dump.stretch,
            percent_db: dump.percent_db,
            hover_slider: false,
            hover_took_slider: false,
            items,
            piece_actions: dump.piece_actions,
        };

        // A saved hover slider can still list the slider in its row: the hover wins.
        if dump.hover_slider {
            config.set_hover_slider(true, &mut None);
            config.hover_took_slider |= dump.hover_took_slider;
        }
        config
    }
}

impl VolumeConfig {
    /// The pieces the pop-out opens from.
    fn has_anchor(&self) -> bool {
        self.items
            .iter()
            .any(|item| matches!(item, VolumeItem::Icon | VolumeItem::Percent))
    }

    /// Hover takes the slider out of the row, and turning it off puts back a slider it took. With
    /// nothing in the row to hover, the speaker comes in to open it from.
    fn set_hover_slider(&mut self, on: bool, stash: &mut Option<Vec<VolumeItem>>) {
        let listed = self.items.contains(&VolumeItem::Slider);
        let moves = match on {
            true => listed,
            false => !listed && self.hover_took_slider,
        };
        if moves {
            self.items = panel::toggled_stashed(ITEMS, &self.items, stash, &[VolumeItem::Slider]);
        }

        if on && !self.has_anchor() {
            self.items = panel::toggled(ITEMS, &self.items, VolumeItem::Icon);
        }

        self.hover_took_slider = on && (listed || (self.hover_slider && self.hover_took_slider));
        self.hover_slider = on;
    }

    /// A slider placed in the row turns the hover off. So does losing the last piece the pop-out
    /// opens from, which brings the slider back so it stays reachable.
    fn set_items(&mut self, items: Vec<VolumeItem>, stash: &mut Option<Vec<VolumeItem>>) {
        self.items = items;
        if !self.hover_slider {
            return;
        }

        if self.items.contains(&VolumeItem::Slider) {
            self.hover_slider = false;
            self.hover_took_slider = false;
        } else if !self.has_anchor() {
            // With nothing left to hover, the row is the only place the slider can be reached.
            self.hover_took_slider = true;
            self.set_hover_slider(false, stash);
        }
    }
}

/// How long the pop-out stays once the pointer has left the pieces it opens from and the pop-out.
const POP_LINGER: Duration = Duration::from_millis(300);

const POP_SLIDER_H: f32 = 120.0;

/// The pop-out's height past its slider: padding and the gap, then the readout when it has one.
const POP_CHROME_H: f32 = 24.0;

const POP_READOUT_H: f32 = 28.0;

#[derive(Clone, Copy)]
enum PopPart {
    Icon,
    Level,
    Card,
}

#[derive(Default)]
struct PopOut {
    open: bool,
    over_icon: bool,
    over_level: bool,
    over_card: bool,
    /// Bumped on every hover change, so a pending close that finds it moved stands down.
    generation: u64,
    scrub: ScrubState,
    /// The speaker's bounds, or the percent's when the row has no speaker.
    anchor: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl PopOut {
    fn held(&self) -> bool {
        self.over_icon || self.over_level || self.over_card || self.scrub.is_dragging()
    }
}

pub struct VolumePanel {
    state: AppState,
    config: VolumeConfig,
    scrub: ScrubState,
    pop: PopOut,
    focus: FocusHandle,
    tab_panel: Option<WeakEntity<TabPanel>>,
    items_stash: Option<Vec<VolumeItem>>,
    /// The window the panel draws in, since its settings draw in one of their own.
    window: Option<AnyWindowHandle>,
    _player_changed: Subscription,
}

impl VolumePanel {
    pub fn new(state: AppState, config: VolumeConfig, cx: &mut Context<Self>) -> Self {
        let _player_changed = observe_view(&state.player, cx);
        VolumePanel {
            state,
            config,
            scrub: ScrubState::default(),
            pop: PopOut::default(),
            focus: cx.focus_handle().tab_stop(true),
            tab_panel: None,
            items_stash: None,
            window: None,
            _player_changed,
        }
    }

    fn pop_hover(&mut self, part: PopPart, hovered: bool, cx: &mut Context<Self>) {
        match part {
            PopPart::Icon => self.pop.over_icon = hovered,
            PopPart::Level => self.pop.over_level = hovered,
            PopPart::Card => self.pop.over_card = hovered,
        }

        if !hovered {
            self.pop_linger(cx);
            return;
        }

        self.pop.generation += 1;
        if !self.pop.open {
            self.pop.open = true;
            cx.notify();
        }
    }

    fn pop_linger(&mut self, cx: &mut Context<Self>) {
        self.pop.generation += 1;
        let generation = self.pop.generation;

        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(POP_LINGER).await;
            this.update(cx, |this, cx| {
                if this.pop.generation != generation {
                    return;
                }

                // A drag released outside the window sends no release, so keep checking until
                // the scrub notices it ended.
                if this.pop.held() {
                    if this.pop.scrub.is_dragging() {
                        this.pop_linger(cx);
                    }
                    return;
                }

                this.pop.open = false;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The pieces and the hover slider are set on the panel's settings page only.
    fn config_menu(
        &self,
        menu: PopupMenu,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> PopupMenu {
        menu
    }
}

impl PanelSettings for VolumePanel {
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
        let stretch = self.config.items.contains(&VolumeItem::Slider);
        let readout = self.config.items.contains(&VolumeItem::Percent);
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
                "volume-pieces",
                &["order", "reorder", "hide", "show"],
                panel::arrange_editor_with_actions(
                    "volume-items",
                    ITEMS,
                    &self.config.items,
                    ActionSlots {
                        slot: VolumeItem::action_slot,
                        actions: |this: &mut Self| &mut this.config.piece_actions,
                        window: |this| this.window,
                    },
                    &self.config.piece_actions,
                    |this: &mut Self, items, cx| {
                        this.config.set_items(items, &mut this.items_stash);
                        cx.notify();
                    },
                    cx,
                ),
            )
            .keyed(
                "volume-hover-slider",
                &["hover", "pop", "popup", "vertical", "slider"],
                panel::toggle(
                    self.config.hover_slider,
                    |this: &mut Self, hover_slider, cx| {
                        this.config
                            .set_hover_slider(hover_slider, &mut this.items_stash);
                        cx.notify();
                    },
                    cx,
                ),
            )
            .when(stretch, |rows| {
                rows.keyed(
                    "volume-stretch",
                    &["fill", "width", "slider"],
                    panel::toggle(
                        self.config.stretch,
                        |this: &mut Self, stretch, cx| {
                            this.config.stretch = stretch;
                            cx.notify();
                        },
                        cx,
                    ),
                )
            })
            .when(readout, |rows| {
                rows.keyed(
                    "volume-readout",
                    &["percent", "decibels", "level"],
                    panel::choices_shared(
                        &[
                            (rox_i18n::t!("volume-readout-percent"), false),
                            (rox_i18n::t!("volume-readout-decibels"), true),
                        ],
                        self.config.percent_db,
                        |this: &mut Self, percent_db, cx| {
                            this.config.percent_db = percent_db;
                            cx.notify();
                        },
                        cx,
                    ),
                )
            })
        }))
    }
}

fn fmt_db(volume: f32) -> String {
    if volume <= 0.0 {
        "-inf dB".into()
    } else {
        rox_i18n::format::format_unit((20.0 * volume.log10()) as f64, 1, "dB")
    }
}

fn volume_scroll(
    this: &mut VolumePanel,
    event: &gpui::ScrollWheelEvent,
    _window: &mut Window,
    cx: &mut Context<VolumePanel>,
) {
    super::volume_wheel(&this.state.player, event, cx);
}

impl Render for VolumePanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.window = Some(window.window_handle());

        let chrome = self.config.chrome.clone();
        let focus = self.focus.clone();
        panel::themed(&chrome, || self.body(window, cx).track_focus(&focus))
    }
}

impl VolumePanel {
    fn body(&mut self, window: &Window, cx: &mut Context<Self>) -> Div {
        let player = self.state.player.read(cx);
        let volume = player.volume();
        let muted = player.muted();
        let level = if self.config.percent_db {
            fmt_db(volume)
        } else {
            rox_i18n::format::format_percent((volume * 100.0).round() as f64)
        };

        let (speaker, speaker_color) = if muted {
            (icons::VOLUME_X, palette::text_faint())
        } else if volume <= 0.5 {
            (icons::VOLUME_1, palette::text())
        } else {
            (icons::VOLUME_2, palette::text())
        };

        let tip = match (muted, self.config.items.contains(&VolumeItem::Percent)) {
            (true, true) => rox_i18n::t!("volume-tip-unmute").to_string(),
            (true, false) => {
                rox_i18n::t!("volume-tip-unmute-level", level = level.clone()).to_string()
            }
            (false, true) => rox_i18n::t!("volume-tip-mute").to_string(),
            (false, false) => {
                rox_i18n::t!("volume-tip-mute-level", level = level.clone()).to_string()
            }
        };
        let icon = div()
            .p(tokens::ICON_PAD)
            .rounded(tokens::RADIUS)
            .children(rox_panel_kit::ui::control_edge(tokens::RADIUS))
            .hover(|d| d.bg(palette::bg_control()))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.state
                        .player
                        .update(cx, |player, cx| player.toggle_mute(cx));
                }),
            )
            .child(svg().path(speaker).size(px(16.)).text_color(speaker_color));

        let hover = self.config.hover_slider;
        let anchor = self.pop.anchor.clone();
        let anchor_on_icon = self.config.items.contains(&VolumeItem::Icon);

        // Records where a piece the pop-out opens from was laid out.
        let mark = move |on: bool| {
            let anchor = anchor.clone();
            (hover && on).then(|| {
                canvas(
                    move |bounds, _, _| anchor.set(Some(bounds)),
                    |_, _, _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full()
            })
        };

        let icon_press = self.press(VolumeItem::Icon);

        // A tooltip would sit over the pop-out the hover opens.
        let icon = if hover {
            icon.id("volume-icon")
                .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                    this.pop_hover(PopPart::Icon, *hovered, cx);
                }))
                .children(mark(anchor_on_icon))
        } else {
            panel::Tip::keyed("volume-icon", tip_with(tip, icon_press.as_ref())).apply(icon)
        };
        let icon = match &icon_press {
            Some(press) => press.listen(icon),
            None => icon,
        };

        let scrub = self.scrub.clone();
        let player = self.state.player.clone();
        let look = tokens::slider_look();
        let ceiling = rox_core::settings::volume_ceiling();
        let slider = div()
            .flex_1()
            .min_w(tokens::SLIDER_MIN_W)
            .when(!self.config.stretch, |d| d.max_w(tokens::SLIDER_MAX_W))
            .h(tokens::CONTROL_H)
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                    this.scrub.begin();
                    if let Some(fraction) = this.scrub.fraction(event.position.x) {
                        let volume = panel::fraction_volume(fraction, ceiling);
                        this.state
                            .player
                            .update(cx, |player, cx| player.set_volume(volume, cx));
                    }
                    cx.notify();
                }),
            )
            .child(
                canvas(
                    {
                        let scrub = scrub.clone();
                        move |bounds, _, _| scrub.set_bounds(bounds)
                    },
                    move |bounds, _, window, _| {
                        panel::paint_volume_slider(volume, ceiling, muted, look, bounds, window);
                        panel::scrub_on_paint(&scrub, window, {
                            let player = player.clone();
                            move |fraction, cx| {
                                let volume = panel::fraction_volume(fraction, ceiling);
                                player.update(cx, |player, cx| player.set_volume(volume, cx))
                            }
                        });
                    },
                )
                .size_full(),
            );

        let press = self.press(VolumeItem::Percent);
        let readout = div()
            .id("volume-level")
            .w(px(if self.config.percent_db { 64. } else { 40. }) * palette::row_scale())
            .flex_none()
            .whitespace_nowrap()
            .text_center()
            .text_color(palette::text_muted())
            .child(level.clone())
            .when(hover, |d| {
                d.on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                    this.pop_hover(PopPart::Level, *hovered, cx);
                }))
            })
            .children(mark(!anchor_on_icon))
            .map(|level| match &press {
                Some(press) => press.listen(level),
                None => level,
            });

        // The level opens the pop-out too, so its tip goes the same way as the speaker's.
        let readout = match press.filter(|_| !hover) {
            Some(press) => {
                readout.tooltip(move |window, cx| Tooltip::new(press.tip.clone()).build(window, cx))
            }
            None => readout,
        };

        let mut icon = Some(icon);
        let mut slider = Some(slider);
        let mut readout = Some(readout);
        let pieces: Vec<AnyElement> = self
            .config
            .items
            .iter()
            .filter_map(|item| match item {
                VolumeItem::Icon => icon.take().map(|e| e.into_any_element()),
                VolumeItem::Slider => slider.take().map(|e| e.into_any_element()),
                VolumeItem::Percent => readout.take().map(|e| e.into_any_element()),
                VolumeItem::Spacer(length) => Some(panel::spacer(*length).into_any_element()),
                VolumeItem::Divider(style) => {
                    Some(panel::divider(*style, panel::bar_height(1.0)).into_any_element())
                }
            })
            .collect();

        let pop_out = (hover && self.pop.open)
            .then(|| self.pop_out(volume, muted, level, window, cx))
            .flatten();

        div()
            .size_full()
            .bg(palette::bg_root())
            .flex()
            .items_center()
            .map(|d| justify(d, self.config.align))
            .gap(tokens::SPACE_SM)
            .px(tokens::SPACE_MD)
            .on_scroll_wheel(cx.listener(volume_scroll))
            .children(pieces)
            .children(pop_out)
    }

    fn press(&self, item: VolumeItem) -> Option<PiecePress> {
        self.config.piece_actions.press(item.action_slot()?)
    }

    /// The vertical slider, with the level when the row doesn't show it, opening from the
    /// speaker.
    fn pop_out(
        &self,
        volume: f32,
        muted: bool,
        level: String,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        // A deferred draw would paint over an open inspector.
        if panel::under_inspector(cx.entity_id()) {
            return None;
        }

        let anchor = self.pop.anchor.get()?;
        let scale = palette::row_scale();
        let readout = !self.config.items.contains(&VolumeItem::Percent);
        let inner_w = if readout {
            px(if self.config.percent_db { 64. } else { 40. }) * scale
        } else {
            tokens::CONTROL_H
        };
        let card_w = inner_w + tokens::SPACE_SM * 2.;

        // Under the speaker when it fits there, otherwise over it, and on whichever side has more
        // room when it fits on neither.
        let chrome = if readout {
            POP_CHROME_H + POP_READOUT_H
        } else {
            POP_CHROME_H
        };
        let need = px((POP_SLIDER_H + chrome) * scale);
        let room_below = window.viewport_size().height - anchor.bottom();
        let below = room_below >= need || room_below >= anchor.top();
        let (corner, y) = if below {
            (Corner::TopLeft, anchor.bottom())
        } else {
            (Corner::BottomLeft, anchor.top())
        };
        let at = point(anchor.center().x - card_w / 2., y);

        let scrub = self.pop.scrub.clone();
        let player = self.state.player.clone();
        let look = tokens::slider_look();
        let ceiling = rox_core::settings::volume_ceiling();
        let weak = cx.entity().downgrade();

        let slider = div()
            .w(tokens::CONTROL_H)
            .h(px(POP_SLIDER_H) * scale)
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                    this.pop.scrub.begin();
                    if let Some(fraction) = this.pop.scrub.fraction_vertical(event.position.y) {
                        let volume = panel::fraction_volume(fraction, ceiling);
                        this.state
                            .player
                            .update(cx, |player, cx| player.set_volume(volume, cx));
                    }
                    cx.notify();
                }),
            )
            .child(
                canvas(
                    {
                        let scrub = scrub.clone();
                        move |bounds, _, _| scrub.set_bounds(bounds)
                    },
                    move |bounds, _, window, _| {
                        panel::paint_volume_slider_vertical(
                            volume, ceiling, muted, look, bounds, window,
                        );
                        panel::scrub_on_paint_vertical(&scrub, window, {
                            let player = player.clone();
                            move |fraction, cx| {
                                let volume = panel::fraction_volume(fraction, ceiling);
                                player.update(cx, |player, cx| player.set_volume(volume, cx))
                            }
                        });

                        if !scrub.is_dragging() {
                            return;
                        }

                        // A release away from the panel and the pop-out has to start the close
                        // itself, since no hover change follows it.
                        window.on_mouse_event({
                            let scrub = scrub.clone();
                            let weak = weak.clone();
                            move |_: &MouseUpEvent, phase, _, cx| {
                                if !phase.bubble() {
                                    return;
                                }

                                scrub.end();
                                weak.update(cx, |this, cx| {
                                    if !this.pop.held() {
                                        this.pop_linger(cx);
                                    }
                                })
                                .ok();
                            }
                        });
                    },
                )
                .size_full(),
            );

        let card = div()
            .w(card_w)
            .flex()
            .flex_col()
            .items_center()
            .gap(tokens::SPACE_XS)
            .p(tokens::SPACE_SM)
            .rounded(tokens::RADIUS)
            .bg(palette::bg_menu_opaque())
            .border_1()
            .border_color(palette::border())
            .shadow_md()
            .child(slider)
            .when(readout, |card| {
                card.child(
                    div()
                        .whitespace_nowrap()
                        .text_color(palette::text_muted())
                        .child(level),
                )
            });

        // The gap between the speaker and the card belongs to the pop-out, so crossing it keeps
        // the pop-out open.
        let hold = div()
            .id("volume-pop-out")
            .occlude()
            .map(|d| {
                if below {
                    d.pt(tokens::SPACE_XS)
                } else {
                    d.pb(tokens::SPACE_XS)
                }
            })
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                this.pop_hover(PopPart::Card, *hovered, cx);
            }))
            .on_scroll_wheel(cx.listener(volume_scroll))
            .child(card);

        Some(
            deferred(
                anchored()
                    .anchor(corner)
                    .position(at)
                    .snap_to_window_with_margin(px(8.))
                    .child(hold),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }
}

transport_panel!(
    VolumePanel,
    "volume",
    rox_i18n::t!("panel-title-volume"),
    min_w = |_: &VolumePanel| rox_dock::resizable::PANEL_MIN_SIZE
);

#[cfg(test)]
mod tests {
    use super::{DividerStyle, GapLength, VolumeConfig, VolumeItem};

    #[test]
    fn icon_only_folds_into_the_item_list() {
        let config: VolumeConfig = serde_json::from_str(r#"{"icon_only": true}"#).unwrap();
        assert!(config.items == vec![VolumeItem::Icon]);
    }

    #[test]
    fn missing_toggles_default_on() {
        let config: VolumeConfig = serde_json::from_str("{}").unwrap();
        assert!(config.items == VolumeConfig::default().items);
    }

    #[test]
    fn a_saved_hover_slider_takes_the_slider_out_of_its_row() {
        let config: VolumeConfig = serde_json::from_str(
            r#"{"hover_slider": true, "items": ["icon", "slider", "percent"]}"#,
        )
        .unwrap();
        assert!(config.hover_slider);
        assert!(config.items == vec![VolumeItem::Icon, VolumeItem::Percent]);

        // With nothing to hover, the speaker comes in to open it from.
        let config: VolumeConfig =
            serde_json::from_str(r#"{"hover_slider": true, "items": ["slider"]}"#).unwrap();
        assert!(config.hover_slider);
        assert!(config.items == vec![VolumeItem::Icon]);
    }

    #[test]
    fn hover_and_the_row_take_turns_with_the_slider() {
        let mut stash = None;
        let mut config = VolumeConfig {
            items: vec![VolumeItem::Percent, VolumeItem::Slider, VolumeItem::Icon],
            ..VolumeConfig::default()
        };

        config.set_hover_slider(true, &mut stash);
        assert!(config.items == vec![VolumeItem::Percent, VolumeItem::Icon]);

        // Turning the hover off puts the slider back where it sat.
        config.set_hover_slider(false, &mut stash);
        assert!(!config.hover_slider);
        assert!(config.items == vec![VolumeItem::Percent, VolumeItem::Slider, VolumeItem::Icon]);

        // Placing the slider in the row turns the hover off.
        config.set_hover_slider(true, &mut stash);
        config.set_items(
            vec![VolumeItem::Slider, VolumeItem::Percent, VolumeItem::Icon],
            &mut stash,
        );
        assert!(!config.hover_slider);

        // Losing the last piece to hover brings the slider back instead.
        config.set_hover_slider(true, &mut stash);
        config.set_items(vec![VolumeItem::Percent], &mut stash);
        assert!(config.hover_slider);
        config.set_items(vec![], &mut stash);
        assert!(!config.hover_slider);
        assert!(config.items == vec![VolumeItem::Slider]);

        // The slider can still leave the row with the hover off.
        config.set_items(vec![VolumeItem::Icon], &mut stash);
        assert!(!config.hover_slider);
        assert!(config.items == vec![VolumeItem::Icon]);
    }

    #[test]
    fn a_slider_hidden_before_the_hover_stays_hidden_after_it() {
        let mut stash = None;
        let mut config = VolumeConfig {
            items: vec![VolumeItem::Icon, VolumeItem::Percent],
            ..VolumeConfig::default()
        };

        config.set_hover_slider(true, &mut stash);
        config.set_hover_slider(false, &mut stash);
        assert!(config.items == vec![VolumeItem::Icon, VolumeItem::Percent]);

        // Across a save too: the hover that took the slider still puts it back.
        let mut config = VolumeConfig::default();
        config.set_hover_slider(true, &mut stash);
        let mut back: VolumeConfig =
            serde_json::from_value(serde_json::to_value(&config).unwrap()).unwrap();
        back.set_hover_slider(false, &mut None);
        assert!(back.items.contains(&VolumeItem::Slider));

        let mut kept: VolumeConfig =
            serde_json::from_str(r#"{"hover_slider": true, "items": ["icon"]}"#).unwrap();
        kept.set_hover_slider(false, &mut None);
        assert!(kept.items == vec![VolumeItem::Icon]);
    }

    #[test]
    fn builtin_presets_keep_the_slider_out_of_a_hover_row() {
        for (key, config) in super::builtin_presets() {
            assert!(
                !(config.hover_slider && config.items.contains(&VolumeItem::Slider)),
                "{key}"
            );
        }
    }

    #[test]
    fn a_config_without_the_hover_slider_keeps_the_slider_in_the_row() {
        let config: VolumeConfig =
            serde_json::from_str(r#"{"align": "left", "items": ["icon", "slider"]}"#).unwrap();
        assert!(!config.hover_slider);

        let config: VolumeConfig =
            serde_json::from_str(r#"{"hover_slider": true, "items": ["icon"]}"#).unwrap();
        assert!(config.hover_slider);
    }

    #[test]
    fn legacy_forms_fold_into_the_item_list() {
        let config: VolumeConfig =
            serde_json::from_str(r#"{"icon": false, "percent": true}"#).unwrap();
        assert!(config.items == vec![VolumeItem::Slider, VolumeItem::Percent]);

        let config: VolumeConfig =
            serde_json::from_str(r#"{"icon": "right", "percent": "hidden"}"#).unwrap();
        assert!(config.items == vec![VolumeItem::Slider, VolumeItem::Icon]);

        let config: VolumeConfig =
            serde_json::from_str(r#"{"icon": "right", "percent": "left"}"#).unwrap();
        assert!(config.items == vec![VolumeItem::Percent, VolumeItem::Slider, VolumeItem::Icon]);
    }

    #[test]
    fn item_lists_read_ordered_and_deduped() {
        let config: VolumeConfig =
            serde_json::from_str(r#"{"items": ["percent", "icon", "percent"]}"#).unwrap();
        assert!(config.items == vec![VolumeItem::Percent, VolumeItem::Icon]);

        let saved = serde_json::to_value(&config).unwrap();
        let back: VolumeConfig = serde_json::from_value(saved).unwrap();
        assert!(back.items == config.items);
    }

    #[test]
    fn builtin_presets_round_trip_through_the_dump() {
        let presets = super::builtin_presets();
        let keys: std::collections::HashSet<_> = presets.iter().map(|(key, _)| *key).collect();
        assert_eq!(keys.len(), presets.len());

        for (key, config) in presets {
            let info = rox_dock::PanelInfo::panel(serde_json::to_value(&config).unwrap());
            let back: VolumeConfig = crate::panel::config_from_info(&info);

            assert!(back.align == config.align, "{key}");
            assert_eq!(back.stretch, config.stretch, "{key}");
            assert_eq!(back.percent_db, config.percent_db, "{key}");
            assert_eq!(back.hover_slider, config.hover_slider, "{key}");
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
        let config: VolumeConfig =
            serde_json::from_value(serde_json::json!({ "items": saved.clone() })).unwrap();
        assert!(
            config.items
                == vec![
                    VolumeItem::Spacer(GapLength::Stretch),
                    VolumeItem::Spacer(GapLength::Small),
                    VolumeItem::Divider(DividerStyle::Stretch),
                    VolumeItem::Divider(DividerStyle::Large),
                    VolumeItem::Divider(DividerStyle::Bar),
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
