use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, AnyWindowHandle, App, AvailableSpace, Bounds, Context, Div, Entity, EntityId,
    EventEmitter, FocusHandle, Focusable, KeyDownEvent, MouseButton, MouseDownEvent, Pixels,
    SharedString, Size, Subscription, WeakEntity, Window, canvas, div, point, prelude::*, px, size,
    svg,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{DropdownMenu as _, PopupMenu};
use gpui_component::{Icon, Sizable as _};
use rox_dock::{OpenPanelSettings, Panel, PanelEvent, PanelView, TabPanel};
use serde::{Deserialize, Serialize};

use crate::composite::{self, Slot};
use crate::panel_catalog as catalog;
use crate::panels::controls::{self, color_for, icon_for};
use crate::panels::drawer::floating_open;
use crate::panels::group::GroupPanel;
use crate::panels::navigation::tabs;
use crate::preset_sources::preset_of;
use crate::workspace::Workspace;
use rox_core::settings::{Frame, PanelPreset};
use rox_design::assets::icons;
use rox_design::palette::{PanelTheme, Sides};
use rox_design::{palette, tokens};
use rox_panel_api::floating::{self, Floating};
use rox_panel_api::panel::{self, AppState, PanelChrome, PanelSettings, Query, Section};
use rox_panel_api::panel_settings;
use rox_panel_kit::ui as settings_ui;
use rox_panel_kit::{Align, ScrubState, icon_picker_or_none, justify, menu_tip, picker};

const GLYPH: Pixels = px(16.);

/// Between the button and the card.
const GAP: Pixels = px(6.);

/// Between the card and the window's edge.
const MARGIN: Pixels = px(8.);

/// A side of the button with less room than this isn't worth opening on, so the card covers the
/// button instead.
const LEAST_ROOM: Pixels = px(80.);

const MIN_WIDTH: f32 = 80.;
const MIN_HEIGHT: f32 = 40.;

/// Room for one row of buttons.
const STRIP_H: f32 = 56.;

/// The strip of controls over the card's content in design mode.
const BAR_H: Pixels = px(32.);

/// The controls need this much width, in a card narrower than that.
const BAR_MIN_W: Pixels = px(120.);

/// From this width on, there's room for Add Panel in words.
const BAR_LABEL_W: f32 = 220.;

/// How far a square corner pokes out of a round one, per pixel of radius: 1 - 1/√2.
const CORNER_INSET: f32 = 0.3;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PopoverConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    /// An icon from the catalog. With no label either, the button takes its panel's icon.
    pub icon: String,
    pub label: String,
    /// A palette role, for the icon and the label.
    pub color: String,
    pub align: Align,
    pub width: f32,
    pub height: f32,
    /// Opens as tall as what's in it, when that has a height of its own, and at `height` otherwise.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub fit: bool,
}

impl Default for PopoverConfig {
    fn default() -> Self {
        PopoverConfig {
            chrome: PanelChrome::default(),
            icon: String::new(),
            label: String::new(),
            color: "text".to_string(),
            align: Align::Center,
            width: 280.,
            height: 160.,
            fit: false,
        }
    }
}

impl PopoverConfig {
    /// One just added. A saved one with no `fit` keeps the height it was given.
    pub fn fresh() -> Self {
        PopoverConfig {
            fit: true,
            ..PopoverConfig::default()
        }
    }

    fn size(&self) -> Size<Pixels> {
        // A layout file isn't checked on the way in, and `max` drops a NaN.
        size(
            px(self.width.max(MIN_WIDTH)),
            px(self.height.max(MIN_HEIGHT)),
        )
    }

    /// The button's cell. The frame settings dress the card, so the cell keeps the app's own.
    fn cell_chrome(&self) -> PanelChrome {
        let mut chrome = self.chrome.clone();
        chrome.shader = None;
        chrome.theme.padding = None;
        chrome.theme.rounding = None;
        chrome.theme.border = None;
        chrome.theme.border_edges = None;
        chrome
    }

    /// The card. `around` holds the colors of the panel the button sits in, since the card draws
    /// outside it.
    fn card_chrome(&self, around: &BTreeMap<String, String>, app: Frame) -> PanelChrome {
        let own = &self.chrome.theme;

        let mut theme = own.clone();
        if own.colors.is_empty() {
            theme.colors = around.clone();
        }

        // Panels fill with `bg_root`, so the card's ground goes in under that name.
        let ground = own
            .colors
            .get("bg_menu")
            .or_else(|| own.colors.get("bg_root"))
            .or_else(|| theme.colors.get("bg_menu"))
            .cloned()
            .unwrap_or_else(|| "bg_menu".to_string());
        theme.colors.insert("bg_root".to_string(), ground);
        theme.surface_opacity.get_or_insert(1.);
        theme.margin = Some(Sides::ZERO);

        if own.border.is_none() && !own.border_sides(app.border).positive().any() {
            theme.border = Some(Sides::all(1.));
            theme.border_edges = None;
        }

        // The panel inside rounds its corners as far as the app does and no further.
        let over = (card_rounding(own, app) - app.rounding).max(0.) * CORNER_INSET;
        if over > 0. {
            let padding = own.padding.unwrap_or(app.padding).positive();
            theme.padding = Some(Sides {
                top: padding.top + over,
                right: padding.right + over,
                bottom: padding.bottom + over,
                left: padding.left + over,
            });
        }

        PanelChrome {
            theme,
            shader: self.chrome.shader.clone(),
            ..PanelChrome::default()
        }
    }
}

pub(crate) fn builtin_presets() -> Vec<PanelPreset> {
    let config = PopoverConfig {
        icon: icons::SLIDERS.to_string(),
        width: 260.,
        ..PopoverConfig::fresh()
    };
    let mut menu = preset_of("popover", "popover-preset-playback-menu", &config);
    let list = preset_of(
        "custom controls",
        "panel-title-custom-controls",
        &controls::playback_menu(),
    );
    menu.panel["children"] = serde_json::json!([list.panel]);
    vec![menu]
}

/// The room a panel with no height of its own gets when it's added to a card `width` wide.
fn newcomer_height(name: &str, width: f32) -> f32 {
    match name {
        "cover art" => width.max(MIN_WIDTH),
        "custom controls" => STRIP_H,
        _ => PopoverConfig::default().height,
    }
}

fn card_rounding(theme: &PanelTheme, app: Frame) -> f32 {
    theme.rounding.unwrap_or(app.rounding).max(0.)
}

/// Where the card goes: under the button when it fits there, else over it, else on the side with
/// more room, cut to that room. It centers on the button and stays inside `window`.
fn place(button: Bounds<Pixels>, wanted: Size<Pixels>, window: Bounds<Pixels>) -> Bounds<Pixels> {
    let room = size(
        (window.size.width - MARGIN * 2.).max(px(0.)),
        (window.size.height - MARGIN * 2.).max(px(0.)),
    );
    let (left, top) = (window.left() + MARGIN, window.top() + MARGIN);
    let width = wanted.width.min(room.width);

    let under = window.bottom() - MARGIN - (button.bottom() + GAP);
    let over = button.top() - GAP - top;
    let widest = under.max(over);

    let (y, height) = if wanted.height <= under {
        (button.bottom() + GAP, wanted.height)
    } else if wanted.height <= over {
        (button.top() - GAP - wanted.height, wanted.height)
    } else if widest < LEAST_ROOM.min(room.height) {
        (button.bottom() + GAP, wanted.height)
    } else if over > under {
        (top, over)
    } else {
        (button.bottom() + GAP, under)
    };

    // The button itself can be clipped by the window's edge.
    let height = height.min(room.height);
    let y = y.min(top + room.height - height).max(top);
    let x = (button.center().x - width / 2.)
        .min(left + room.width - width)
        .max(left);

    Bounds::new(point(x, y), size(width, height))
}

/// The card as the window's floating layer draws it. The panel can't be that view itself, since
/// it's already drawing its button in the dock.
struct Card {
    panel: WeakEntity<PopoverPanel>,
    _changed: Subscription,
}

impl Render for Card {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match self.panel.upgrade() {
            Some(panel) => panel.update(cx, |panel, cx| panel.float(window, cx)),
            None => div().into_any_element(),
        }
    }
}

/// The label's field, in the settings window it was made for.
struct LabelField {
    window: AnyWindowHandle,
    input: Entity<InputState>,
    _typed: Subscription,
}

pub struct PopoverPanel {
    state: AppState,
    workspace: WeakEntity<Workspace>,
    config: PopoverConfig,
    slots: [Slot; 1],
    introduced: bool,
    open: bool,
    /// The card has yet to take the focus.
    focus_in: bool,
    /// A panel put in while the card is up has yet to hear that it shows.
    wake_child: bool,
    /// What had the focus when the card opened.
    focused_before: Option<FocusHandle>,
    card: Option<Entity<Card>>,
    card_focus: FocusHandle,
    /// The button, as it was last laid out.
    at: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// The colors of the panel around the button, as of its last draw.
    around: BTreeMap<String, String>,
    label_field: Option<LabelField>,
    width_scrub: ScrubState,
    height_scrub: ScrubState,
    value_edit: panel::ValueEdit,
    focus: FocusHandle,
    tab_panel: Option<WeakEntity<TabPanel>>,
    _released: Subscription,
}

impl PopoverPanel {
    pub fn new(
        state: AppState,
        workspace: WeakEntity<Workspace>,
        config: PopoverConfig,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::restore(state, workspace, config, Vec::new(), cx)
    }

    pub fn restore(
        state: AppState,
        workspace: WeakEntity<Workspace>,
        config: PopoverConfig,
        slots: Vec<Slot>,
        cx: &mut Context<Self>,
    ) -> Self {
        // A layout switch drops the panel with its card still up.
        let me = cx.entity_id();
        let _released = cx.on_release(move |_, cx| {
            floating::hide(me, cx);
            cx.refresh_windows();
        });

        PopoverPanel {
            state,
            workspace,
            config,
            slots: [slots.into_iter().next().flatten()],
            introduced: false,
            open: false,
            focus_in: false,
            wake_child: false,
            focused_before: None,
            card: None,
            card_focus: cx.focus_handle(),
            at: Rc::default(),
            around: BTreeMap::new(),
            label_field: None,
            width_scrub: ScrubState::default(),
            height_scrub: ScrubState::default(),
            value_edit: panel::ValueEdit::default(),
            focus: cx.focus_handle(),
            tab_panel: None,
            _released,
        }
    }

    pub fn slots(&self) -> &[Slot] {
        &self.slots
    }

    fn child(&self) -> Option<&Arc<dyn PanelView>> {
        self.slots[0].as_ref()
    }

    fn is_child(&self, id: EntityId) -> bool {
        self.child()
            .is_some_and(|child| child.view().entity_id() == id)
    }

    /// Whether `child` shows, when it's the panel in the popover.
    pub fn shows(&self, child: EntityId) -> Option<bool> {
        self.is_child(child).then_some(self.open)
    }

    /// Opens the popover when `child` is the panel in it.
    pub fn reveal(&mut self, child: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_child(child) {
            self.set_open(true, window, cx);
        }
    }

    // ── Opening and closing ──

    fn set_open(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.open == open {
            return;
        }

        self.open = open;
        if open {
            self.put_up(window, cx);
        }
        if let Some(child) = self.child() {
            child.set_active(open, window, cx);
        }

        // After the child: a popover inside it closes first and hands the focus back to this one.
        if !open {
            self.take_down(window, cx);
        }
        tabs::refresh(cx);
        window.refresh();
        cx.notify();
    }

    fn put_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focused_before = window.focused(cx);
        self.focus_in = true;

        let panel = cx.entity();
        let card = self
            .card
            .get_or_insert_with(|| {
                cx.new(|cx| Card {
                    panel: panel.downgrade(),
                    _changed: cx.observe(&panel, |_, _, cx| cx.notify()),
                })
            })
            .clone();

        let weak = panel.downgrade();
        let owner = panel.entity_id();
        floating::show(
            Floating {
                owner,
                view: card.into(),
                close: Rc::new(move |window, cx| {
                    weak.update(cx, |this, cx| this.set_open(false, window, cx))
                        .ok();
                }),
            },
            window,
            cx,
        );

        // One popover at a time, bar the ones this one sits in. Deferred: the walk reads panels
        // that may be mid-update here.
        window.defer(cx, move |window, cx| {
            let keep: Vec<EntityId> = floating::cards(window, cx)
                .iter()
                .filter(|card| card.owner == owner || holds(card, owner, cx))
                .map(|card| card.owner)
                .collect();
            floating::close_except(&keep, window, cx);
        });
    }

    fn take_down(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        floating::hide(cx.entity_id(), cx);
        self.focus_in = false;

        // Focus that has already gone elsewhere stays there.
        let before = self.focused_before.take();
        let left = window.focused(cx).is_some() && !self.card_focus.contains_focused(window, cx);
        if left {
            return;
        }
        before.unwrap_or_else(|| self.focus.clone()).focus(window);
    }

    /// A panel that never puts its handle in the tree, such as Custom Controls, leaves the focus to
    /// the card, or Escape wouldn't reach it.
    fn focus_card(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.open || self.card_focus.contains_focused(window, cx) {
            return;
        }

        let inner = self
            .child()
            .map(|child| child.focus_handle(cx))
            .filter(|inner| self.card_focus.contains(inner, window));
        inner
            .unwrap_or_else(|| self.card_focus.clone())
            .focus(window);
    }

    /// Whether a menu or a dropdown opened from inside the card is up. It takes the focus, and its
    /// key context comes after the card's own.
    fn menu_open(&self, window: &Window, cx: &App) -> bool {
        self.card_focus.contains_focused(window, cx)
            && window
                .context_stack()
                .iter()
                .filter(|context| floating_open(std::slice::from_ref(context)))
                .count()
                > 1
    }

    /// A press off the card, which with a menu up only closes that. The button toggles itself, and
    /// this would close what it then opens again.
    fn press_outside(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let on_button = event.button == MouseButton::Left
            && self
                .at
                .get()
                .is_some_and(|button| button.contains(&event.position));
        // Arranging the window means pressing all over it with the card up.
        if !on_button && !rox_core::settings::design_mode() && !self.menu_open(window, cx) {
            self.set_open(false, window, cx);
        }
    }

    // ── Slot ──

    /// The split in the card, when it holds one that a panel can be added to.
    fn split(&self, cx: &App) -> Option<Entity<GroupPanel>> {
        let group = self.child()?.view().downcast::<GroupPanel>().ok()?;
        group.read(cx).takes_more().then_some(group)
    }

    /// The panel in the card, or the first one in the split it holds.
    fn lead(&self, cx: &App) -> Option<Arc<dyn PanelView>> {
        let split = self.split(cx).filter(|split| split.read(cx).closes_up());
        match split {
            Some(split) => split.read(cx).slots().iter().flatten().next().cloned(),
            None => self.child().cloned(),
        }
    }

    /// Whether another panel fits under what's there without nesting past the cap.
    fn takes_more(&self, cx: &Context<Self>) -> bool {
        let Some(child) = self.child().filter(|_| self.split(cx).is_none()) else {
            return true;
        };
        let level = composite::level(cx.entity_id(), cx) + 1;
        composite::nests_at(level + composite::depth(child, cx))
    }

    /// Puts `panel` in the card, under what's already there.
    fn add(&mut self, panel: Arc<dyn PanelView>, cx: &mut Context<Self>) {
        let Some(first) = self.child().cloned() else {
            self.set_child(Some(panel), cx);
            return;
        };

        let split = self.split(cx);
        let kept = split
            .as_ref()
            .is_none_or(|split| split.read(cx).stacked())
            .then(|| self.grow_for(&panel, cx))
            .flatten();

        if let Some(split) = split {
            split.update(cx, |split, cx| split.add_last(panel, kept, cx));
            self.wake_child = true;
            cx.notify();
            return;
        }

        let (state, workspace) = (self.state.clone(), self.workspace.clone());
        let split = cx
            .new(|cx| GroupPanel::stack(state, workspace, [first, panel], kept.unwrap_or(0.5), cx));
        self.set_child(Some(Arc::new(split)), cx);
    }

    /// Makes a card with a height of its own taller by what `panel` needs, so the ones in it stay
    /// the size they are. Returns how much of the card they keep.
    fn grow_for(&mut self, panel: &Arc<dyn PanelView>, cx: &App) -> Option<f32> {
        if self.config.fit {
            return None;
        }

        let kept = f32::from(self.config.size().height);
        let room = composite::natural_height(panel, cx)
            .map(f32::from)
            .unwrap_or_else(|| newcomer_height(panel.panel_name(cx), self.config.width));
        self.config.height = kept + room;
        Some(kept / self.config.height)
    }

    fn set_child(&mut self, slot: Slot, cx: &mut Context<Self>) {
        self.slots[0] = slot;
        self.slots_changed(cx);
    }

    fn slots_changed(&mut self, cx: &mut Context<Self>) {
        self.introduced = false;
        self.wake_child = true;
        composite::layout_changed(&self.tab_panel, cx);
        cx.notify();
    }

    fn edit(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut PopoverConfig)) {
        composite::edit_config(&mut self.config, &self.tab_panel, cx, edit);
        cx.notify();
    }

    // ── Drawing ──

    fn tip(&self, cx: &App) -> SharedString {
        let config = &self.config;
        if let Some(title) = &config.chrome.title {
            return title.clone().into();
        }
        if !config.label.is_empty() {
            return config.label.clone().into();
        }

        match self.lead(cx) {
            Some(child) => composite::child_name(&child, cx).into(),
            None => rox_i18n::t!("popover-title"),
        }
    }

    /// The button's icon, and never nothing: without a label there has to be something to press.
    fn glyph(&self, cx: &App) -> Option<&'static str> {
        if !self.config.icon.is_empty() {
            return Some(icon_for(&self.config.icon));
        }
        if !self.config.label.is_empty() {
            return None;
        }

        let held = self
            .lead(cx)
            .and_then(|child| catalog::def_for(child.panel_name(cx)));
        Some(held.map_or(icons::BRING_TO_FRONT, |def| def.icon))
    }

    fn button(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let color = color_for(&self.config.color);
        let label = self.config.label.clone();
        let at = self.at.clone();

        // No `track_focus`, so a press doesn't pull the focus out of a search box.
        let button = div()
            .relative()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .p(tokens::ICON_PAD)
            .rounded(tokens::RADIUS)
            .children(settings_ui::control_edge(tokens::RADIUS))
            .when(self.open, |d| d.bg(palette::bg_control()))
            .hover(|d| d.bg(palette::bg_control()))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.set_open(!this.open, window, cx)),
            )
            .children(
                self.glyph(cx)
                    .map(|icon| svg().path(icon).size(GLYPH).flex_none().text_color(color)),
            )
            .when(!label.is_empty(), |d| {
                d.child(
                    div()
                        .text_sm()
                        .whitespace_nowrap()
                        .text_color(color)
                        .child(label),
                )
            })
            .child(
                canvas(move |bounds, _, _| at.set(Some(bounds)), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            );

        let id = SharedString::from(format!("popover-button-{}", cx.entity_id()));
        menu_tip(id, self.tip(cx), button, window, cx)
    }

    fn cell(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let title = rox_i18n::t!("popover-title");
        composite::report_hosted(
            self.slots.iter().flatten(),
            self.config.chrome.title.as_deref().unwrap_or(&title),
            cx,
        );

        div()
            .size_full()
            .bg(palette::bg_root())
            .overflow_hidden()
            .flex()
            .items_center()
            .map(|d| justify(d, self.config.align))
            .px(tokens::SPACE_SM)
            .child(self.button(window, cx))
    }

    fn float(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if !self.open || panel::under_inspector(cx.entity_id()) {
            return div().into_any_element();
        }

        if std::mem::take(&mut self.focus_in) {
            // Not here: the card isn't in the tree until this frame has drawn.
            cx.defer_in(window, |this, window, cx| this.focus_card(window, cx));
        }
        if std::mem::take(&mut self.wake_child) {
            cx.defer_in(window, |this, window, cx| {
                if let Some(child) = this.child() {
                    child.set_active(this.open, window, cx);
                }
            });
        }

        let app = rox_core::settings::app_frame();
        let chrome = self.config.card_chrome(&self.around, app);
        let wanted = self.card_size(&chrome, cx);
        let mut card = div()
            .id("popover-card")
            .size_full()
            .rounded(px(card_rounding(&self.config.chrome.theme, app)))
            .shadow_md()
            .track_focus(&self.card_focus)
            // The toolkit's own context: Escape is bound in it, and a drawer or a canvas around the
            // button reads it as something open and stays up.
            .key_context("Popover")
            .occlude()
            .on_mouse_move(|_, _, cx| cx.stop_propagation())
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.set_open(false, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &OpenPanelSettings, window, cx| {
                this.open_settings(window, cx);
            }))
            .child(panel::themed(&chrome, || self.card_body(window, cx)))
            .into_any_element();

        let at = self.at.clone();
        div()
            .absolute()
            .inset_0()
            // The layer blocks nothing, so the press that closes the card still lands on what's
            // under it, another popover's button included. A card, a menu or a dialog blocks the
            // layer, so a press on one never gets here.
            // Captured, so it runs while a menu that the same press closes still has the focus.
            .capture_any_mouse_down(cx.listener(Self::press_outside))
            .child(
                // Placed as it's prepainted: the dock comes first in the frame, so the button is
                // already where this frame draws it.
                canvas(
                    move |window_bounds, window, cx| {
                        let spot = place(at.get()?, wanted, window_bounds);
                        card.prepaint_as_root(
                            spot.origin,
                            spot.size.map(AvailableSpace::Definite),
                            window,
                            cx,
                        );
                        Some(card)
                    },
                    |_, card, window, cx| {
                        if let Some(mut card) = card {
                            card.paint(window, cx);
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .into_any_element()
    }

    fn barred(&self) -> bool {
        !self.config.chrome.controls_hidden()
    }

    /// The card's size, and with it whether a split inside shares out its panels' own heights.
    fn card_size(&mut self, chrome: &PanelChrome, cx: &mut Context<Self>) -> Size<Pixels> {
        let rescale = self.split(cx).map_or(1., |split| {
            split.update(cx, |split, _| split.take_rescale())
        });
        if rescale != 1. && !self.config.fit {
            self.edit(cx, |config| {
                config.height = (config.height * rescale).round()
            });
        }

        let mut wanted = self.config.size();

        let other = wanted.height;
        let natural = self.child().filter(|_| self.config.fit).and_then(|child| {
            match child.view().downcast::<GroupPanel>() {
                Ok(split) => split.read(cx).natural_height(other, cx),
                Err(_) => composite::natural_height(child, cx),
            }
        });
        if let Some(height) = natural {
            wanted.height = panel::framed_height(chrome, || height);
        }
        if let Some(split) = self.split(cx).filter(|split| split.read(cx).closes_up()) {
            split.update(cx, |split, _| split.draw_in_card(natural.map(|_| other)));
        }

        // On top, so the panels in the card are the size they'll be without the bar.
        if self.barred() {
            wanted.height += BAR_H;
            wanted.width = wanted.width.max(BAR_MIN_W);
        }
        wanted
    }

    fn card_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let content = match self.child() {
            Some(child) => composite::menu_routed_slot(child, &self.tab_panel, window, cx),

            None if !rox_core::settings::design_mode() => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .p(tokens::SPACE_MD)
                .text_sm()
                .text_center()
                .text_color(palette::text_muted())
                .child(rox_i18n::t!("popover-empty")),

            None => {
                let weak = cx.entity().downgrade();
                composite::empty_slot(
                    "popover-add",
                    self.state.clone(),
                    self.workspace.clone(),
                    cx.entity_id(),
                    move |panel, _, cx| {
                        weak.update(cx, |this, cx| this.set_child(Some(panel), cx))
                            .ok();
                    },
                )
            }
        };

        // On the card, since the cell is often no bigger than its button. Above the content, since a
        // card can be a single row tall.
        let bar = self.barred().then(|| self.bar(window, cx));
        div()
            .size_full()
            .overflow_hidden()
            .bg(palette::bg_root())
            .flex()
            .flex_col()
            .children(bar)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .children(crate::composition_window::outline::probe(
                        cx.entity_id(),
                        0,
                        cx,
                    ))
                    .child(content),
            )
    }

    fn bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let split = self.split(cx).filter(|split| split.read(cx).closes_up());
        let slots = match split {
            Some(split) => split.update(cx, |split, cx| split.slot_buttons(window, cx)),
            None => self.child_button(window, cx).into_iter().collect(),
        };

        // An empty card has its Add Panel in the middle.
        let add = self.lead(cx).is_some().then(|| self.add_button(window, cx));
        let parent = composite::parent_button(rox_i18n::t!("popover-title"), window, cx);

        div()
            .flex_none()
            .w_full()
            .h(BAR_H)
            .px(tokens::SPACE_XS)
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .border_b_1()
            .border_color(palette::border())
            .child(parent)
            .child(
                div()
                    .id("popover-slots")
                    .flex_1()
                    .min_w_0()
                    .overflow_x_scroll()
                    .flex()
                    .flex_row()
                    .gap(tokens::SPACE_XS)
                    .children(slots),
            )
            .children(add)
    }

    fn add_button(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let weak = cx.entity().downgrade();
        let (state, workspace) = (self.state.clone(), self.workspace.clone());
        // The card, the split in it, then the panel.
        let level = composite::level(cx.entity_id(), cx) + 2;
        let fits = self.takes_more(cx);

        let roomy = self.config.width >= BAR_LABEL_W * palette::row_scale();

        let button = Button::new("popover-add-under")
            .icon(Icon::default().path(icons::PLUS))
            .when(roomy, |button| {
                button.label(rox_i18n::t!("composite-add-panel"))
            })
            .small()
            .ghost()
            .dropdown_menu(move |menu, window, cx| {
                if !fits {
                    return composite::too_deep_note(menu);
                }

                let weak = weak.clone();
                composite::pick_items_at(
                    menu,
                    state.clone(),
                    workspace.clone(),
                    level,
                    window,
                    cx,
                    move |panel, _, cx| {
                        weak.update(cx, |this, cx| this.add(panel, cx)).ok();
                    },
                )
            });
        let tip = SharedString::from(format!("popover-add-tip-{}", cx.entity_id()));
        menu_tip(tip, rox_i18n::t!("composite-add-panel"), button, window, cx).into_any_element()
    }

    fn child_button(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let child = self.child()?.clone();
        Some(
            composite::slot_button(
                ("popover-slot", 0),
                child,
                Some("popover-slot-panel"),
                self.state.clone(),
                self.workspace.clone(),
                |this: &mut Self, panel, cx| this.set_child(Some(panel), cx),
                |menu, _| menu,
                window,
                cx,
            )
            .into_any_element(),
        )
    }

    // ── Settings ──

    fn label_input(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        let own = window.window_handle();
        if let Some(field) = &self.label_field
            && field.window == own
        {
            return field.input.clone();
        }

        let input =
            cx.new(|cx| InputState::new(window, cx).default_value(self.config.label.clone()));
        let _typed = cx.subscribe(&input, |this: &mut Self, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let label = input.read(cx).value().trim().to_string();
                this.edit(cx, |config| config.label = label);
            }
        });
        self.label_field = Some(LabelField {
            window: own,
            input: input.clone(),
            _typed,
        });
        input
    }
}

/// Whether `panel` is a popover with its card up.
pub(crate) fn is_open(panel: &Arc<dyn PanelView>, cx: &App) -> bool {
    panel
        .view()
        .downcast::<PopoverPanel>()
        .is_ok_and(|popover| popover.read(cx).open)
}

pub(crate) fn open(panel: &Arc<dyn PanelView>, window: &mut Window, cx: &mut App) {
    if let Ok(popover) = panel.view().downcast::<PopoverPanel>() {
        popover.update(cx, |popover, cx| popover.set_open(true, window, cx));
    }
}

/// Whether `inner` sits somewhere in the panel this card shows.
fn holds(card: &Floating, inner: EntityId, cx: &App) -> bool {
    card.view
        .clone()
        .downcast::<Card>()
        .ok()
        .and_then(|card| card.read(cx).panel.upgrade())
        .and_then(|panel| panel.read(cx).child().cloned())
        .is_some_and(|child| composite::holds(&child, inner, cx))
}

impl PanelSettings for PopoverPanel {
    fn composite(&self) -> bool {
        true
    }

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
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Section> {
        let label = self.label_input(window, cx);
        let roles: Vec<(String, SharedString)> = palette::ROLES
            .iter()
            .map(|role| (role.name.to_string(), settings_ui::role_label(role.name)))
            .collect();

        vec![Section::bare(q, |rows| {
            let rows = rows
                .keyed(
                    "popover-icon",
                    &["glyph", "button"],
                    icon_picker_or_none(
                        "popover-icon",
                        &self.config.icon,
                        |this: &mut Self, icon: SharedString, cx| {
                            this.edit(cx, |config| config.icon = icon.to_string())
                        },
                        cx,
                    ),
                )
                .keyed(
                    "popover-label",
                    &["text", "name", "button"],
                    div().w(px(180.)).child(Input::new(&label).small()),
                )
                .keyed(
                    "popover-color",
                    &["icon", "label", "button"],
                    picker(
                        "popover-color",
                        self.config.color.clone(),
                        roles,
                        false,
                        |this: &mut Self, role: String, cx| {
                            this.edit(cx, |config| config.color = role)
                        },
                        cx,
                    ),
                );

            panel::align_rows(
                rows,
                self.config.align,
                |this: &mut Self, align, cx| this.edit(cx, |config| config.align = align),
                cx,
            )
            .keyed(
                "popover-width",
                &["size"],
                settings_ui::scalar(
                    &self.width_scrub,
                    &self.value_edit,
                    self.config.width,
                    settings_ui::span(MIN_WIDTH, 800., " px"),
                    |this: &mut Self, width, cx| {
                        this.edit(cx, |config| config.width = width.round())
                    },
                    cx,
                ),
            )
            .keyed(
                "popover-fit",
                &["size", "height", "list", "content"],
                panel::toggle(
                    self.config.fit,
                    |this: &mut Self, fit, cx| this.edit(cx, |config| config.fit = fit),
                    cx,
                ),
            )
            .keyed(
                "popover-height",
                &["size"],
                settings_ui::scalar(
                    &self.height_scrub,
                    &self.value_edit,
                    self.config.height,
                    settings_ui::span(MIN_HEIGHT, 800., " px"),
                    |this: &mut Self, height, cx| {
                        this.edit(cx, |config| config.height = height.round())
                    },
                    cx,
                ),
            )
        })]
    }
}

impl composite::Slots for PopoverPanel {
    fn remove_child(
        &mut self,
        old: EntityId,
        cx: &mut Context<Self>,
    ) -> Option<(usize, Arc<dyn PanelView>)> {
        let taken = composite::take_slot(&mut self.slots, old)?;
        self.slots_changed(cx);
        Some(taken)
    }

    fn refill_child(
        &mut self,
        ix: usize,
        panel: Arc<dyn PanelView>,
        cx: &mut Context<Self>,
    ) -> bool {
        let refilled = composite::refill_slot(&mut self.slots, ix, panel);
        if refilled {
            self.slots_changed(cx);
        }
        refilled
    }
}

impl composite::Hosting for PopoverPanel {
    fn workspace(&self) -> WeakEntity<Workspace> {
        self.workspace.clone()
    }

    fn replace_child(
        &mut self,
        old: EntityId,
        new: Arc<dyn PanelView>,
        cx: &mut Context<Self>,
    ) -> bool {
        let swapped = composite::swap_slot(&mut self.slots, old, Some(new));
        if swapped {
            self.slots_changed(cx);
        }
        swapped
    }
}

impl EventEmitter<PanelEvent> for PopoverPanel {}

impl Focusable for PopoverPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for PopoverPanel {
    fn panel_name(&self) -> &'static str {
        "popover"
    }

    fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        composite::open_slot_settings(&self.slots, window, cx);
    }

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        panel::title_text(
            self.config.chrome.title.as_deref(),
            rox_i18n::t!("popover-title"),
        )
    }

    rox_panel_api::chrome_panel!(own dump);

    fn inner_padding(&self, _cx: &App) -> bool {
        false
    }

    /// The button going out of sight takes its card along.
    fn set_active(&mut self, active: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !active {
            self.set_open(false, window, cx);
        }
    }

    fn min_size(&self, _cx: &App) -> Size<Pixels> {
        panel::chrome_min_size(
            &self.config.chrome,
            size(
                rox_dock::resizable::PANEL_MIN_SIZE,
                rox_dock::resizable::PANEL_MIN_SIZE,
            ),
        )
    }

    fn dump(&self, cx: &App) -> rox_dock::PanelState {
        let mut state = rox_dock::PanelState::new(self);
        state.info = rox_dock::PanelInfo::panel(
            serde_json::to_value(&self.config).unwrap_or(serde_json::Value::Null),
        );
        state.children = composite::dump_slots(&self.slots, cx);
        state
    }

    fn on_added_to(
        &mut self,
        tab_panel: WeakEntity<TabPanel>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tab_panel = Some(tab_panel.clone());
        self.introduced = false;
        self.state
            .tab_hosts
            .update(cx, |hosts, _| hosts.report(tab_panel));
    }

    fn on_removed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_open(false, window, cx);
        self.tab_panel = None;
        self.introduced = false;
        for child in self.slots.iter().flatten() {
            child.on_removed(window, cx);
        }
    }

    fn dropdown_menu(
        &mut self,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        let menu = panel_settings::rename_item(
            menu,
            &cx.entity(),
            self,
            self.tab_panel.clone(),
            window,
            cx,
        );
        let menu = panel_settings::settings_item(menu, &cx.entity(), cx);
        panel::popout_item(
            menu,
            &cx.entity(),
            self.tab_panel.clone(),
            self.state.clone(),
            window,
        )
    }
}

impl Render for PopoverPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        composite::introduce_slots(
            self.slots.iter().flatten(),
            &self.tab_panel,
            &mut self.introduced,
            window,
            cx,
        );
        composite::lead_strip(None, cx);

        self.around = palette::scope_colors();
        let chrome = self.config.cell_chrome();
        panel::themed(&chrome, || self.cell(window, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(width), px(height)))
    }

    fn placed(button: Bounds<Pixels>, wanted: (f32, f32), window: (f32, f32)) -> Bounds<Pixels> {
        place(
            button,
            size(px(wanted.0), px(wanted.1)),
            at(0., 0., window.0, window.1),
        )
    }

    #[test]
    fn a_card_opens_under_its_button_and_centered_on_it() {
        let card = placed(at(386., 100., 28., 28.), (200., 150.), (800., 600.));
        assert_eq!(card, at(300., 134., 200., 150.));
    }

    #[test]
    fn a_card_flips_over_a_button_at_the_bottom() {
        let card = placed(at(386., 560., 28., 28.), (200., 150.), (800., 600.));
        assert_eq!(card, at(300., 404., 200., 150.));
    }

    #[test]
    fn a_card_shifts_back_inside_at_the_sides() {
        let left = placed(at(4., 100., 28., 28.), (200., 150.), (800., 600.));
        assert_eq!(left.left(), MARGIN);

        let right = placed(at(768., 100., 28., 28.), (200., 150.), (800., 600.));
        assert_eq!(right.right(), px(800.) - MARGIN);
    }

    #[test]
    fn a_card_too_tall_for_either_side_takes_the_roomier_one() {
        let up = placed(at(100., 300., 28., 28.), (200., 900.), (800., 500.));
        assert_eq!((up.top(), up.bottom()), (MARGIN, px(294.)));

        let down = placed(at(100., 100., 28., 28.), (200., 900.), (800., 500.));
        assert_eq!((down.top(), down.bottom()), (px(134.), px(492.)));
    }

    #[test]
    fn a_card_stays_inside_any_window() {
        for window in [(800., 600.), (300., 200.), (120., 100.), (40., 30.)] {
            for button in [(0., 0.), (0.5, 0.5), (1., 0.), (0., 1.), (1., 1.)] {
                let button = at(button.0 * window.0, button.1 * window.1, 28., 28.);
                let card = placed(button, (280., 160.), window);
                let case = format!("{window:?} {button:?} {card:?}");

                assert!(card.left() >= MARGIN && card.top() >= MARGIN, "{case}");
                assert!(card.right() <= px(window.0) - MARGIN, "{case}");
                assert!(card.bottom() <= px(window.1) - MARGIN, "{case}");
                assert!(card.size.height > px(0.), "{case}");
            }
        }
    }

    #[test]
    fn a_saved_popover_reads_back() {
        let config = PopoverConfig {
            icon: icons::GAUGE.to_string(),
            label: "Speed".to_string(),
            color: "text_muted".to_string(),
            align: Align::Right,
            width: 300.,
            height: 56.,
            ..PopoverConfig::default()
        };
        let back: PopoverConfig =
            serde_json::from_value(serde_json::to_value(&config).unwrap()).unwrap();
        assert_eq!(back.icon, config.icon);
        assert_eq!(back.label, config.label);
        assert_eq!(back.color, config.color);
        assert!(back.align == Align::Right);
        assert_eq!((back.width, back.height), (300., 56.));

        let bare: PopoverConfig = serde_json::from_value(serde_json::json!({})).unwrap();
        assert_eq!((bare.width, bare.height), (280., 160.));
        assert_eq!(bare.color, "text");
    }

    #[test]
    fn only_a_new_popover_fits_its_contents() {
        let saved = serde_json::to_value(PopoverConfig::default()).unwrap();
        assert!(saved.get("fit").is_none());
        let old: PopoverConfig = serde_json::from_value(saved).unwrap();
        assert!(!old.fit);

        let fresh = serde_json::to_value(PopoverConfig::fresh()).unwrap();
        assert!(serde_json::from_value::<PopoverConfig>(fresh).unwrap().fit);
    }

    #[test]
    fn the_playback_menu_holds_a_list() {
        let presets = builtin_presets();
        let panel = &presets[0].panel;
        let popover: PopoverConfig =
            serde_json::from_value(panel["info"]["panel"].clone()).unwrap();
        assert!(popover.fit);

        let child = &panel["children"][0];
        assert_eq!(child["panel_name"], "custom controls");
        assert_eq!(child["info"]["panel"]["layout"], "list");
    }

    #[test]
    fn a_bad_size_in_a_layout_still_leaves_a_card() {
        let config = PopoverConfig {
            width: f32::NAN,
            height: -5.,
            ..PopoverConfig::default()
        };
        assert_eq!(config.size(), size(px(MIN_WIDTH), px(MIN_HEIGHT)));
    }

    #[test]
    fn the_card_takes_a_menus_ground_unless_it_has_its_own() {
        let app = Frame::DEFAULT;
        let ground = |config: &PopoverConfig, around: &BTreeMap<String, String>| {
            config.card_chrome(around, app).theme.colors["bg_root"].clone()
        };
        let color = |role: &str, hex: &str| BTreeMap::from([(role.to_string(), hex.to_string())]);

        let plain = PopoverConfig::default();
        assert_eq!(ground(&plain, &BTreeMap::new()), "bg_menu");
        assert_eq!(
            ground(&plain, &color("bg_root", "#112233")),
            "bg_menu",
            "a host's ground is what the card floats over"
        );
        assert_eq!(ground(&plain, &color("bg_menu", "#112233")), "#112233");

        let mut own = PopoverConfig::default();
        own.chrome.theme.colors = color("bg_root", "#445566");
        assert_eq!(ground(&own, &color("bg_menu", "#112233")), "#445566");
    }

    #[test]
    fn the_card_always_has_an_edge_unless_told_otherwise() {
        let app = Frame::DEFAULT;
        let none = BTreeMap::new();

        let plain = PopoverConfig::default().card_chrome(&none, app);
        assert!(plain.theme.border_sides(app.border).any());

        let mut bare = PopoverConfig::default();
        bare.chrome.theme.border = Some(Sides::ZERO);
        let bare = bare.card_chrome(&none, app);
        assert!(!bare.theme.border_sides(app.border).any());
    }
}
