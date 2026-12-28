use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    AnyWindowHandle, App, Axis, Context, Div, EntityId, EventEmitter, FocusHandle, Focusable,
    MouseButton, SharedString, WeakEntity, Window, canvas, div, prelude::*, px, relative, svg,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use gpui_component::{Icon, Sizable as _};
use rox_dock::{Panel, PanelEvent, PanelView, TabPanel};
use serde::{Deserialize, Serialize};

use crate::composite::{self, DividerState, Slot};
use crate::workspace::Workspace;
use rox_design::assets::icons;
use rox_design::palette;
use rox_design::tokens;
use rox_panel_api::panel::{self, AppState, PanelChrome, PanelSettings};
use rox_panel_api::panel_settings;
use rox_panel_api::piece_actions::{
    ActionFields, ActionSlots, PieceActions, PiecePress, PieceSlot,
};
use rox_panel_kit::ui::{Query, Section, small_button};

const DIVIDER_W: f32 = 5.0;

const TITLE_H: f32 = 40.0;

const SHARE_MIN: f32 = 0.05;

/// A heading's action goes by its slot. The slots past these have headings that can't be clicked.
const HEADINGS: [PieceSlot; 12] = [
    PieceSlot::readout("0"),
    PieceSlot::readout("1"),
    PieceSlot::readout("2"),
    PieceSlot::readout("3"),
    PieceSlot::readout("4"),
    PieceSlot::readout("5"),
    PieceSlot::readout("6"),
    PieceSlot::readout("7"),
    PieceSlot::readout("8"),
    PieceSlot::readout("9"),
    PieceSlot::readout("10"),
    PieceSlot::readout("11"),
];

fn default_ratio() -> f32 {
    0.5
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GroupConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    pub stacked: bool,
    /// Kept in step with `dividers[0]` so older builds still read the split.
    #[serde(default = "default_ratio")]
    pub ratio: f32,
    #[serde(default)]
    pub dividers: Vec<f32>,
    /// Each cell whose panel has a custom title shows it as a heading above the panel.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub titles: bool,
    /// What a click on a heading runs, by the number of its slot.
    #[serde(default, skip_serializing_if = "PieceActions::is_empty")]
    pub title_actions: PieceActions,
    /// A panel that leaves takes its cell along, so the ones left fill the room. A popover's card
    /// splits into one of these.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub closes_up: bool,
}

impl Default for GroupConfig {
    fn default() -> Self {
        Self {
            chrome: PanelChrome::default(),
            stacked: false,
            ratio: default_ratio(),
            dividers: Vec::new(),
            titles: false,
            title_actions: PieceActions::default(),
            closes_up: false,
        }
    }
}

/// Ascending is enforced, so a hand-edited dump can't fold the split over itself.
fn normalized_dividers(config: &GroupConfig, count: usize) -> Vec<f32> {
    let seams = count.saturating_sub(1);
    let mut dividers = config.dividers.clone();
    if dividers.is_empty() && seams == 1 {
        dividers = vec![config.ratio];
    }
    if dividers.len() != seams {
        return (1..count).map(|ix| ix as f32 / count as f32).collect();
    }
    let mut prev = 0.0;
    for seam in dividers.iter_mut() {
        *seam = seam.clamp(prev, 1.0);
        prev = *seam;
    }
    dividers
}

/// Whether a cell takes room. A split that closes up keeps two cells, and the one its panel left
/// takes none.
fn drawn<T>(slots: &[Option<T>], config: &GroupConfig, ix: usize) -> bool {
    if !config.closes_up || slots.len() != 2 || slots[ix].is_some() {
        return true;
    }
    ix == 0 && slots[1].is_none()
}

/// The cells with what goes along with them: where the lines between them sit and what a click on
/// each heading runs.
struct Cells<'a, T> {
    slots: &'a mut Vec<Option<T>>,
    config: &'a mut GroupConfig,
}

/// How much of the split each cell takes. They add up to 1.
fn shares(config: &GroupConfig, count: usize) -> Vec<f32> {
    let seams = normalized_dividers(config, count);
    let ends = seams.iter().copied().chain([1.0]);

    ends.scan(0.0, |start, end| {
        let share = end - *start;
        *start = end;
        Some(share)
    })
    .collect()
}

impl<T> Cells<'_, T> {
    /// Cuts the cells to `shares`, whatever they add up to.
    fn cut(&mut self, shares: &[f32]) {
        let whole: f32 = shares.iter().sum();
        if shares.len() != self.slots.len() || whole <= 0. {
            return;
        }

        let mut end = 0.0;
        self.config.dividers = shares[..shares.len() - 1]
            .iter()
            .map(|share| {
                end += share / whole;
                end
            })
            .collect();
        self.sync_ratio();
    }

    /// The shares of the cells with a panel in them, by slot. One on its own has it all.
    fn filled(&self) -> Vec<(usize, f32)> {
        let shares = shares(self.config, self.slots.len());
        let mut filled: Vec<(usize, f32)> = shares
            .into_iter()
            .enumerate()
            .filter(|(ix, _)| self.slots[*ix].is_some())
            .collect();
        if let [(_, share)] = filled.as_mut_slice() {
            *share = 1.0;
        }
        filled
    }

    /// Takes the panel at `ix` out and closes up, the others keeping their sizes against each
    /// other. Returns the share it had, or None when it was the only one.
    fn close_up(&mut self, ix: usize) -> Option<f32> {
        let filled = self.filled();
        let share = filled.iter().find(|(at, _)| *at == ix)?.1;
        self.slots[ix] = None;
        if filled.len() < 2 {
            return None;
        }

        self.drop_empty(ix);
        let left: Vec<f32> = filled
            .iter()
            .filter(|(at, _)| *at != ix)
            .map(|(_, share)| *share)
            .collect();
        self.cut(&left);
        Some(share)
    }

    /// Makes an empty cell at `ix` with `share` of the split, taken from the others evenly.
    fn open_up(&mut self, ix: usize, share: f32) {
        let mut shares: Vec<f32> = self
            .filled()
            .into_iter()
            .map(|(_, held)| held * (1. - share))
            .collect();
        self.make_room(ix);

        shares.insert(ix.min(shares.len()), share);
        self.cut(&shares);
    }

    /// Two neighbours trade places and keep their sizes.
    fn trade(&mut self, ix: usize, other: usize) {
        if ix >= self.slots.len() || other >= self.slots.len() {
            return;
        }

        let mut shares = shares(self.config, self.slots.len());
        shares.swap(ix, other);
        self.swap(ix, other);
        self.cut(&shares);
    }

    fn sync_ratio(&mut self) {
        if let Some(first) = self.config.dividers.first() {
            self.config.ratio = *first;
        }
    }

    fn push(&mut self) {
        let last = self.config.dividers.last().copied().unwrap_or(0.0);
        self.config.dividers.push((last + 1.0) / 2.0);
        self.slots.push(None);
    }

    fn drop_empty(&mut self, ix: usize) {
        if self.slots.len() <= 2 || ix >= self.slots.len() || self.slots[ix].is_some() {
            return;
        }
        self.slots.remove(ix);

        // The empty slot had no heading. Each one after it moves up a place.
        for pair in HEADINGS.windows(2).skip(ix) {
            self.config.title_actions.swap(pair[0], pair[1]);
        }

        let seam = ix.min(self.config.dividers.len() - 1);
        self.config.dividers.remove(seam);
        self.sync_ratio();
    }

    fn swap(&mut self, ix: usize, other: usize) {
        if ix >= self.slots.len() || other >= self.slots.len() {
            return;
        }
        self.slots.swap(ix, other);

        if let (Some(&a), Some(&b)) = (HEADINGS.get(ix), HEADINGS.get(other)) {
            self.config.title_actions.swap(a, b);
        }
    }

    /// An empty cell after every filled one, made if there is none.
    fn free_last(&mut self) -> usize {
        // The one cell a split that closes up shows with nothing in it is its first.
        if self.config.closes_up && self.slots.iter().all(|slot| slot.is_none()) {
            return 0;
        }

        let len = self.slots.len();
        if self.config.closes_up && len == 2 && self.slots[0].is_none() {
            self.swap(0, 1);
        }
        if self.slots.last().is_none_or(|slot| slot.is_some()) {
            self.push();
        }
        self.slots.len() - 1
    }

    /// Empties the cell at `ix` for a panel that left a split which closed up behind it, moving
    /// what's there along.
    fn make_room(&mut self, ix: usize) {
        let ix = ix.min(self.slots.len());
        if self.slots.get(ix).is_some_and(|slot| slot.is_none()) {
            return;
        }

        let mut at = match self.slots.iter().position(|slot| slot.is_none()) {
            Some(empty) => empty,
            None => {
                self.push();
                self.slots.len() - 1
            }
        };
        while at < ix {
            self.swap(at, at + 1);
            at += 1;
        }
        while at > ix {
            self.swap(at, at - 1);
            at -= 1;
        }
    }
}

pub struct GroupPanel {
    state: AppState,
    workspace: WeakEntity<Workspace>,
    config: GroupConfig,
    slots: Vec<Slot>,
    dividers: Vec<DividerState>,
    focus: FocusHandle,
    tab_panel: Option<WeakEntity<TabPanel>>,
    introduced: bool,
    /// The window the panel draws in, since its settings draw in one of their own.
    window: Option<AnyWindowHandle>,
    /// Headings folded or unfolded by hand in the settings, by the panel under them.
    unfolded: HashMap<EntityId, bool>,
    /// The popover whose card this fills, as the card last drew it.
    card: Option<Card>,
    /// How much of its height the card has yet to give up or take back, for panels that left or
    /// came back since it was last drawn.
    rescale: f32,
    /// The slot, the panel and the share of each one that left a stack, for Undo to give back. By
    /// name, since a reopened panel is a new one.
    left: Vec<(usize, &'static str, f32)>,
}

#[derive(Clone, Copy)]
struct Card {
    /// Set when the card is as tall as the panels in it: each cell is as tall as its panel, and one
    /// whose panel has no height of its own is this tall.
    fits: Option<gpui::Pixels>,
}

impl GroupPanel {
    pub fn new(
        state: AppState,
        workspace: WeakEntity<Workspace>,
        config: GroupConfig,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::restore(state, workspace, config, Vec::new(), cx)
    }

    pub fn restore(
        state: AppState,
        workspace: WeakEntity<Workspace>,
        mut config: GroupConfig,
        mut slots: Vec<Slot>,
        cx: &mut Context<Self>,
    ) -> Self {
        if slots.len() < 2 {
            slots.resize_with(2, || None);
        }
        config.dividers = normalized_dividers(&config, slots.len());
        let dividers = (1..slots.len()).map(|_| DividerState::default()).collect();
        GroupPanel {
            state,
            workspace,
            config,
            slots,
            dividers,
            focus: cx.focus_handle(),
            tab_panel: None,
            introduced: false,
            window: None,
            unfolded: HashMap::new(),
            card: None,
            rescale: 1.,
            left: Vec::new(),
        }
    }

    /// Two panels, one under the other, in a split that closes up again. The first one gets `kept`
    /// of it.
    pub fn stack(
        state: AppState,
        workspace: WeakEntity<Workspace>,
        panels: [Arc<dyn PanelView>; 2],
        kept: f32,
        cx: &mut Context<Self>,
    ) -> Self {
        let config = GroupConfig {
            stacked: true,
            closes_up: true,
            ratio: kept,
            dividers: vec![kept],
            ..GroupConfig::default()
        };
        Self::restore(state, workspace, config, panels.map(Some).into(), cx)
    }

    pub fn closes_up(&self) -> bool {
        self.config.closes_up
    }

    /// Whether [`Self::add_last`] puts a panel where one added under the others belongs.
    pub fn takes_more(&self) -> bool {
        self.config.stacked || self.config.closes_up
    }

    pub fn stacked(&self) -> bool {
        self.config.stacked
    }

    /// What the card's height has to be multiplied by, since the last time this was asked.
    pub fn take_rescale(&mut self) -> f32 {
        std::mem::replace(&mut self.rescale, 1.)
    }

    /// Puts `panel` after the others, in the last cell when that one is empty. With `kept`, the
    /// others share that much of the split and the new one gets the rest.
    pub fn add_last(
        &mut self,
        panel: Arc<dyn PanelView>,
        kept: Option<f32>,
        cx: &mut Context<Self>,
    ) {
        let mut last = 0;
        self.recut(cx, |cells| {
            let held: Vec<f32> = cells.filled().iter().map(|(_, share)| *share).collect();
            last = cells.free_last();

            if let Some(kept) = kept {
                let shares: Vec<f32> = held
                    .iter()
                    .map(|share| share * kept)
                    .chain([1. - kept])
                    .collect();
                cells.cut(&shares);
            }
        });
        self.set_slot(last, Some(panel), cx);
    }

    fn drawn(&self, ix: usize) -> bool {
        drawn(&self.slots, &self.config, ix)
    }

    /// The card this fills draws its panels' buttons, so the split draws none of its own.
    pub fn draw_in_card(&mut self, fits: Option<gpui::Pixels>) {
        self.card = Some(Card { fits });
    }

    fn fits(&self) -> Option<gpui::Pixels> {
        self.card.and_then(|card| card.fits)
    }

    /// The buttons of the panels in here, for the card around them.
    pub fn slot_buttons(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<gpui::AnyElement> {
        (0..self.slots.len())
            .filter_map(|ix| {
                let child = self.slots[ix].clone()?;
                Some(self.slot_button(ix, child, window, cx))
            })
            .collect()
    }

    /// How tall a card's split is with everything in it in sight, a panel with no height of its own
    /// counting for `other`. None when no panel in it has one.
    pub fn natural_height(&self, other: gpui::Pixels, cx: &App) -> Option<gpui::Pixels> {
        if !self.config.closes_up || !self.config.stacked {
            return None;
        }

        let cells: Vec<Option<gpui::Pixels>> = (0..self.slots.len())
            .filter(|ix| self.drawn(*ix))
            .map(|ix| self.cell_height(ix, cx))
            .collect();
        if cells.iter().all(|cell| cell.is_none()) {
            return None;
        }

        let lines = px(DIVIDER_W) * cells.len().saturating_sub(1) as f32;
        Some(panel::framed_height(&self.config.chrome, || {
            cells
                .into_iter()
                .fold(lines, |height, cell| height + cell.unwrap_or(other))
        }))
    }

    fn cell_height(&self, ix: usize, cx: &App) -> Option<gpui::Pixels> {
        let height = composite::natural_height(self.slots[ix].as_ref()?, cx)?;
        let heading = self.heading(ix, cx).map_or(0., |_| TITLE_H);
        Some(height + px(heading))
    }

    pub fn slots(&self) -> &[Slot] {
        &self.slots
    }

    fn strip_lead(&self) -> Option<&Arc<dyn PanelView>> {
        self.slots.iter().flatten().next()
    }

    fn axis(&self) -> Axis {
        if self.config.stacked {
            Axis::Vertical
        } else {
            Axis::Horizontal
        }
    }

    fn set_slot(&mut self, ix: usize, slot: Slot, cx: &mut Context<Self>) {
        if slot.is_none()
            && let Some(&heading) = HEADINGS.get(ix)
        {
            self.config.title_actions.set_action(heading, String::new());
        }
        self.slots[ix] = slot;
        self.slots_changed(cx);
    }

    fn slots_changed(&mut self, cx: &mut Context<Self>) {
        self.introduced = false;
        composite::layout_changed(&self.tab_panel, cx);
        cx.notify();
    }

    fn swap(&mut self, old: EntityId, slot: Slot, cx: &mut Context<Self>) -> bool {
        if !composite::swap_slot(&mut self.slots, old, slot) {
            return false;
        }

        self.slots_changed(cx);
        true
    }

    fn cells(&mut self) -> Cells<'_, Arc<dyn PanelView>> {
        Cells {
            slots: &mut self.slots,
            config: &mut self.config,
        }
    }

    /// Runs `edit` on the cells and tells the layout.
    fn recut(
        &mut self,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut Cells<'_, Arc<dyn PanelView>>),
    ) {
        edit(&mut self.cells());

        let seams = self.slots.len() - 1;
        self.dividers.resize_with(seams, DividerState::default);
        composite::layout_changed(&self.tab_panel, cx);
        cx.notify();
    }

    fn add_slot(&mut self, cx: &mut Context<Self>) {
        self.recut(cx, |cells| cells.push());
    }

    fn remove_slot(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.recut(cx, |cells| cells.drop_empty(ix));
    }

    fn shift(&mut self, ix: usize, forward: bool, cx: &mut Context<Self>) {
        let other = if forward { ix + 1 } else { ix.wrapping_sub(1) };
        let closes_up = self.config.closes_up;
        self.recut(cx, |cells| match closes_up {
            true => cells.trade(ix, other),
            false => cells.swap(ix, other),
        });
    }

    fn drag_seam(&mut self, ix: usize, fraction: f32, cx: &mut Context<Self>) {
        let seams = self.config.dividers.len();
        if ix >= seams {
            return;
        }
        let lo = if ix == 0 {
            0.0
        } else {
            self.config.dividers[ix - 1]
        } + SHARE_MIN;
        let hi = if ix + 1 == seams {
            1.0
        } else {
            self.config.dividers[ix + 1]
        } - SHARE_MIN;
        self.config.dividers[ix] = fraction.clamp(lo, hi.max(lo));
        self.cells().sync_ratio();
        cx.notify();
    }

    fn heading(&self, ix: usize, cx: &App) -> Option<SharedString> {
        if !self.config.titles {
            return None;
        }
        let child = self.slots[ix].as_ref()?;

        // A panel folded away to nothing takes its heading with it.
        if child.max_size(cx).height <= gpui::px(0.) {
            return None;
        }
        child.tab_name(cx)
    }

    /// A child's own bounds, grown by the heading above it.
    fn cell_bounds(
        &self,
        ix: usize,
        cx: &App,
    ) -> Option<(gpui::Size<gpui::Pixels>, gpui::Size<gpui::Pixels>)> {
        let child = self.slots[ix].as_ref()?;
        let (mut min, mut max) = (child.min_size(cx), child.max_size(cx));
        if self.heading(ix, cx).is_some() {
            min.height += px(TITLE_H);
            if max.height < gpui::Pixels::MAX {
                max.height += px(TITLE_H);
            }
        }
        if self.fits().is_some()
            && let Some(height) = self.cell_height(ix, cx)
        {
            max.height = height;
            min.height = min.height.min(height);
        }
        Some((min, max))
    }

    fn slot_button(
        &self,
        ix: usize,
        child: Arc<dyn PanelView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let count = self.slots.len();
        let stacked = self.config.stacked;
        let moves = count > 2 || self.config.closes_up && self.slots.iter().all(|s| s.is_some());

        composite::slot_button(
            ("group-slot", ix),
            child,
            None,
            self.state.clone(),
            self.workspace.clone(),
            move |this: &mut Self, panel, cx| this.set_slot(ix, Some(panel), cx),
            move |menu, weak| {
                if !moves {
                    return menu;
                }
                let (back_label, back_icon) = if stacked {
                    (rox_i18n::t!("group-panel-move-up"), icons::ARROW_UP)
                } else {
                    (rox_i18n::t!("composite-move-left"), icons::CHEVRON_LEFT)
                };
                let (fwd_label, fwd_icon) = if stacked {
                    (rox_i18n::t!("group-panel-move-down"), icons::ARROW_DOWN)
                } else {
                    (rox_i18n::t!("composite-move-right"), icons::CHEVRON_RIGHT)
                };
                let back = weak.clone();
                let forward = weak;
                menu.item(
                    PopupMenuItem::new(back_label)
                        .icon(Icon::default().path(back_icon))
                        .disabled(ix == 0)
                        .on_click(move |_, _, cx| {
                            if let Some(this) = back.upgrade() {
                                this.update(cx, |this, cx| this.shift(ix, false, cx));
                            }
                        }),
                )
                .item(
                    PopupMenuItem::new(fwd_label)
                        .icon(Icon::default().path(fwd_icon))
                        .disabled(ix + 1 >= count)
                        .on_click(move |_, _, cx| {
                            if let Some(this) = forward.upgrade() {
                                this.update(cx, |this, cx| this.shift(ix, true, cx));
                            }
                        }),
                )
                .separator()
            },
            window,
            cx,
        )
        .into_any_element()
    }

    fn cell(&self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let content = match &self.slots[ix] {
            Some(child) => {
                let slot = composite::menu_routed_slot(child, &self.tab_panel, window, cx);
                match self.heading(ix, cx) {
                    Some(title) => {
                        let press = HEADINGS
                            .get(ix)
                            .and_then(|&heading| self.config.title_actions.press(heading));
                        titled(ix, title, press, slot)
                    }
                    None => slot,
                }
            }
            None => {
                let weak = cx.entity().downgrade();
                composite::empty_slot(
                    ("group-add", ix),
                    self.state.clone(),
                    self.workspace.clone(),
                    cx.entity_id(),
                    move |panel, _, cx| {
                        if let Some(this) = weak.upgrade() {
                            this.update(cx, |this, cx| this.set_slot(ix, Some(panel), cx));
                        }
                    },
                )
            }
        };

        let level = composite::level(cx.entity_id(), cx);
        let controls = if self.card.is_some() || self.config.chrome.controls_hidden() {
            None
        } else {
            match self.slots[ix].clone() {
                Some(child) => Some(
                    composite::corner_controls(level)
                        .child(self.slot_button(ix, child, window, cx)),
                ),
                _ => {
                    if self.slots.len() > 2 {
                        let weak = cx.entity().downgrade();
                        Some(
                            composite::corner_controls(level).child(
                                Button::new(("group-drop", ix))
                                    .icon(Icon::default().path(icons::CLOSE))
                                    .small()
                                    .ghost()
                                    .tooltip(rox_i18n::t!("group-panel-remove-slot"))
                                    .on_click(move |_, _, cx| {
                                        if let Some(this) = weak.upgrade() {
                                            this.update(cx, |this, cx| this.remove_slot(ix, cx));
                                        }
                                    }),
                            ),
                        )
                    } else {
                        None
                    }
                }
            }
        };
        let cell = div()
            .relative()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .child(content)
            .children(controls)
            .children(crate::composition_window::outline::probe(
                cx.entity_id(),
                ix,
                cx,
            ));

        let Some((min, max)) = self.cell_bounds(ix, cx) else {
            return cell;
        };
        cell.min_w(min.width)
            .min_h(min.height)
            .when(max.width < gpui::Pixels::MAX, |d| d.max_w(max.width))
            .when(max.height < gpui::Pixels::MAX, |d| d.max_h(max.height))
    }

    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let group_title = rox_i18n::t!("group-panel-title");
        composite::report_hosted(
            self.slots.iter().flatten(),
            self.config.chrome.title.as_deref().unwrap_or(&group_title),
            cx,
        );

        let axis = self.axis();
        let seams = self.config.dividers.clone();
        let weak = cx.entity().downgrade();

        let share = |cell: Div,
                     basis: gpui::DefiniteLength,
                     cap: Option<gpui::Size<gpui::Pixels>>,
                     grow: bool| {
            cell.map(|d| match axis {
                Axis::Horizontal => d.h_full(),
                Axis::Vertical => d.w_full(),
            })
            .when_some(cap, |d, cap| {
                let along = match axis {
                    Axis::Horizontal => cap.width,
                    Axis::Vertical => cap.height,
                };
                if along < gpui::Pixels::MAX {
                    match axis {
                        Axis::Horizontal => d.max_w(along),
                        Axis::Vertical => d.max_h(along),
                    }
                } else {
                    d
                }
            })
            .flex_basis(basis)
            .when(grow, |d| d.flex_grow())
            .flex_shrink()
        };

        let split = self
            .config
            .chrome
            .theme
            .border_sides(rox_core::settings::app_frame().border)
            .max()
            .clamp(1.0, DIVIDER_W);
        // Cells as tall as their panels leave a line between them nothing to move.
        let fits = self.fits();
        let live = !rox_dock::resize_locked() && fits.is_none();

        let count = self.slots.len();

        // A cell free to grow leaves no room to center, so the alignment only decides where
        // cells that can't fit go. Off the far end, the column keeps its top.
        let unbounded = |ix: usize| {
            self.cell_bounds(ix, cx).is_none_or(|(_, max)| match axis {
                Axis::Horizontal => max.width >= gpui::Pixels::MAX,
                Axis::Vertical => max.height >= gpui::Pixels::MAX,
            })
        };
        let open = (0..count).any(|ix| self.drawn(ix) && unbounded(ix));

        // A spacer takes only the room no panel can use. Growing beside an open panel, it would
        // split the leftover with it.
        let spacers: Vec<bool> = self
            .slots
            .iter()
            .map(|slot| {
                slot.as_ref()
                    .is_some_and(|child| child.panel_name(cx) == "spacer")
            })
            .collect();
        let panel_open = (0..count).any(|ix| self.drawn(ix) && !spacers[ix] && unbounded(ix));

        let drawn: Vec<usize> = (0..count).filter(|ix| self.drawn(*ix)).collect();
        let alone = drawn.len() == 1;

        let mut row = div()
            .size_full()
            .flex()
            .when(open, |d| d.justify_start())
            .when(!open, |d| d.justify_center())
            .map(|d| match axis {
                Axis::Horizontal => d.flex_row(),
                Axis::Vertical => d.flex_col(),
            });
        for ix in drawn {
            let start = if ix == 0 { 0.0 } else { seams[ix - 1] };
            let end = if ix + 1 == count { 1.0 } else { seams[ix] };
            let cap = self.cell_bounds(ix, cx).map(|(_, max)| max);
            let basis: gpui::DefiniteLength = match fits {
                Some(other) => self.cell_height(ix, cx).unwrap_or(other).into(),
                None if alone => relative(1.0),
                None => relative((end - start).max(0.0)),
            };
            row = row.child(share(
                self.cell(ix, window, cx),
                basis,
                cap,
                !(panel_open && spacers[ix]),
            ));
            if ix + 1 < count && !alone {
                let line = div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .map(|d| match axis {
                        Axis::Horizontal => d.w(px(DIVIDER_W)).h_full(),
                        Axis::Vertical => d.h(px(DIVIDER_W)).w_full(),
                    })
                    .when(live, |d| {
                        d.map(|d| match axis {
                            Axis::Horizontal => d.cursor_col_resize(),
                            Axis::Vertical => d.cursor_row_resize(),
                        })
                        .on_mouse_down(
                            gpui::MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                if let Some(seam) = this.dividers.get(ix) {
                                    seam.begin();
                                }
                                cx.notify();
                            }),
                        )
                    })
                    .child(
                        div()
                            .when(rox_core::settings::seams(), |d| d.bg(palette::border()))
                            .map(|d| match axis {
                                Axis::Horizontal => d.w(px(split)).h_full(),
                                Axis::Vertical => d.h(px(split)).w_full(),
                            }),
                    );
                row = row.child(line);
            }
        }

        let level = composite::level(cx.entity_id(), cx);
        let controls = self.card.is_none() && !self.config.chrome.controls_hidden();
        let parent = controls.then(|| {
            composite::parent_controls(level).child(composite::parent_button(
                rox_i18n::t!("group-panel-title"),
                window,
                cx,
            ))
        });
        div()
            .size_full()
            .relative()
            .bg(palette::bg_root())
            .track_focus(&self.focus)
            .child(
                canvas(
                    {
                        let states = self.dividers.clone();
                        move |bounds, _, _| {
                            for seam in &states {
                                seam.set_bounds(bounds);
                            }
                        }
                    },
                    {
                        let states = self.dividers.clone();
                        move |_, _, window, _| {
                            for (ix, seam) in states.iter().enumerate() {
                                let (dragged, dropped) = (weak.clone(), weak.clone());
                                composite::divider_on_paint(
                                    seam,
                                    axis,
                                    window,
                                    move |fraction, cx| {
                                        if let Some(this) = dragged.upgrade() {
                                            this.update(cx, |this, cx| {
                                                this.drag_seam(ix, fraction, cx)
                                            });
                                        }
                                    },
                                    move |cx| {
                                        if let Some(this) = dropped.upgrade() {
                                            this.update(cx, |this, cx| {
                                                composite::layout_changed(&this.tab_panel, cx)
                                            });
                                        }
                                    },
                                );
                            }
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .child(row)
            .children(parent)
    }
}

/// Sits on the panel's own inset, so the heading lines up with what the panel draws under it.
fn titled(ix: usize, title: gpui::SharedString, press: Option<PiecePress>, slot: Div) -> Div {
    let inset = rox_core::settings::app_frame().margin.positive().left;
    let title = div().truncate().child(title);
    let title = match press {
        Some(press) => press.apply(("group-heading", ix), title),
        None => title.into_any_element(),
    };

    div()
        .size_full()
        .flex()
        .flex_col()
        .child(
            div()
                .flex_none()
                .h(px(TITLE_H))
                .flex()
                .items_end()
                .pb(tokens::SPACE_XS)
                .pl(px(inset) + tokens::SPACE_SM)
                .pr(tokens::SPACE_SM)
                .text_lg()
                .font_weight(gpui::FontWeight::BOLD)
                .text_color(palette::text_bright())
                .child(title),
        )
        .child(div().flex_1().min_h_0().child(slot))
}

/// One heading's fold in the settings.
struct HeadingFold {
    ix: usize,
    title: SharedString,
    child: Arc<dyn PanelView>,
    open: bool,
    /// What a click on the heading runs, shown while the fold is shut.
    runs: Option<SharedString>,
}

/// The line a heading folds under: its name, the panel it's on, and a way to that panel's
/// settings.
fn heading_line(fold: HeadingFold, cx: &mut Context<GroupPanel>) -> Div {
    let HeadingFold {
        ix,
        title,
        child,
        open,
        runs,
    } = fold;
    let name = child.panel_name(cx);
    let id = child.view().entity_id();

    let chevron = match open {
        true => icons::CHEVRON_DOWN,
        false => icons::CHEVRON_RIGHT,
    };
    let icon = crate::panel_catalog::def_for(name).map_or(icons::APP_WINDOW, |def| def.icon);
    let kind = div()
        .text_xs()
        .text_color(palette::text_muted())
        .flex()
        .flex_row()
        .flex_none()
        .items_center()
        .gap(tokens::SPACE_XS)
        .child(Icon::default().path(icon).xsmall())
        .child(panel::display_name(name));

    // Margins rather than gaps, which come out short beside a cut-off title.
    let named = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_row()
        .items_center()
        .cursor_pointer()
        .child(
            svg()
                .path(chevron)
                .size(px(12.))
                .flex_none()
                .mr(tokens::SPACE_XS)
                .text_color(palette::text_muted()),
        )
        .child(div().min_w_0().mr(tokens::SPACE_SM).truncate().child(title))
        .child(kind)
        .when_some(runs.filter(|_| !open), |line, runs| {
            line.child(
                muted_line(runs)
                    .flex_1()
                    .min_w_0()
                    .ml(tokens::SPACE_SM)
                    .text_right()
                    .truncate(),
            )
        })
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, _, cx| {
                this.unfolded.insert(id, !open);
                cx.notify();
            }),
        );

    let settings = small_button(
        rox_i18n::t!("panel-settings"),
        icons::SETTINGS,
        false,
        move |_, _, cx| crate::panel_settings::open_for_view(&child, cx),
    )
    .keyed(("group-heading-settings", ix));

    rox_panel_kit::ui::block_header(named, settings)
}

fn muted_line(text: SharedString) -> Div {
    div()
        .text_xs()
        .text_color(palette::text_muted())
        .child(text)
}

impl PanelSettings for GroupPanel {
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

    fn behavior_section(
        &mut self,
        q: &Query,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Section> {
        let headings: Vec<_> = (0..self.slots.len())
            .filter_map(|ix| {
                let name = self.heading(ix, cx)?;
                let child = self.slots[ix].clone()?;
                Some((ix, *HEADINGS.get(ix)?, name, child))
            })
            .collect();
        let only_one = headings.len() == 1;
        let unnamed = self.config.titles
            && self
                .slots
                .iter()
                .flatten()
                .any(|child| child.tab_name(cx).is_none());

        let panel = cx.entity().downgrade();
        let slots = ActionSlots {
            slot: |ix: usize| HEADINGS.get(ix).copied(),
            actions: |this: &mut Self| &mut this.config.title_actions,
            window: |this| this.window,
        };

        vec![Section::bare(q, |rows| {
            let rows = rows
                .keyed(
                    "group-panel-split",
                    &["stacked", "side", "row", "column", "direction"],
                    panel::choices_shared(
                        &[
                            (rox_i18n::t!("group-panel-side-by-side"), false),
                            (rox_i18n::t!("group-panel-stacked"), true),
                        ],
                        self.config.stacked,
                        |this: &mut Self, stacked, cx| {
                            composite::edit_config(
                                &mut this.config,
                                &this.tab_panel,
                                cx,
                                |config| config.stacked = stacked,
                            );
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "group-panel-show-titles",
                    &["heading", "name"],
                    panel::toggle(
                        self.config.titles,
                        |this: &mut Self, on, cx| {
                            composite::edit_config(
                                &mut this.config,
                                &this.tab_panel,
                                cx,
                                |config| config.titles = on,
                            );
                            cx.notify();
                        },
                        cx,
                    ),
                );

            let rows = headings
                .into_iter()
                .fold(rows, |rows, (ix, heading, title, child)| {
                    let kind = panel::display_name(child.panel_name(cx));
                    let id = child.view().entity_id();
                    // A search shows the fields it may have matched.
                    let open = q.active() || self.unfolded.get(&id).copied().unwrap_or(only_one);

                    rows.labelled(&title.clone(), &["heading", "click", &kind], || {
                        let action = self.config.title_actions.action(heading);
                        let fold = HeadingFold {
                            ix,
                            title,
                            child,
                            open,
                            runs: rox_panel_api::openers::command_label(action),
                        };
                        let block = div()
                            .flex()
                            .flex_col()
                            .gap(tokens::SPACE_SM)
                            .child(heading_line(fold, cx));
                        if !open {
                            return block.into_any_element();
                        }

                        let fields = ActionFields {
                            slots,
                            panel: panel.clone(),
                            piece: heading,
                        };
                        let body = div()
                            .flex()
                            .flex_col()
                            .gap(tokens::SPACE_XS)
                            .child(muted_line(rox_i18n::t!("group-panel-title-action")))
                            .child(div().id(("group-heading-action", ix)).child(fields));

                        block
                            .child(rox_panel_kit::ui::nested(body))
                            .into_any_element()
                    })
                });
            if !unnamed {
                return rows;
            }

            let note = rox_i18n::t!("group-panel-titles-note");
            rows.labelled(&note.clone(), &["heading", "name"], || {
                muted_line(note).into_any_element()
            })
        })]
    }

    fn set_custom_title(&mut self, title: Option<String>, cx: &mut Context<Self>) {
        self.config.chrome.title = title;
        panel::refresh_tab_panel(&self.tab_panel, cx);
        cx.notify();
    }
}

impl composite::Slots for GroupPanel {
    fn remove_child(
        &mut self,
        old: EntityId,
        cx: &mut Context<Self>,
    ) -> Option<(usize, Arc<dyn PanelView>)> {
        if !self.config.closes_up {
            let taken = composite::take_slot(&mut self.slots, old)?;
            self.slots_changed(cx);
            return Some(taken);
        }

        let ix = self
            .slots
            .iter()
            .position(|slot| slot.as_ref().is_some_and(|p| p.view().entity_id() == old))?;
        let panel = self.slots[ix].clone()?;
        let mut share = None;
        self.recut(cx, |cells| share = cells.close_up(ix));
        if let Some(share) = share.filter(|_| self.config.stacked) {
            self.rescale *= 1. - share;
            self.left.push((ix, panel.panel_name(cx), share));
        }
        let taken = (ix, panel);
        self.slots_changed(cx);
        Some(taken)
    }

    fn refill_child(
        &mut self,
        ix: usize,
        panel: Arc<dyn PanelView>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.config.closes_up {
            let name = panel.panel_name(cx);
            let share = self
                .left
                .iter()
                .rposition(|(at, left, _)| *at == ix && *left == name)
                .map(|at| self.left.remove(at).2);
            self.recut(cx, |cells| match share {
                Some(share) => cells.open_up(ix, share),
                None => cells.make_room(ix),
            });
            if let Some(share) = share {
                self.rescale /= 1. - share;
            }
        }

        let refilled = composite::refill_slot(&mut self.slots, ix, panel);
        if refilled {
            self.slots_changed(cx);
        }
        refilled
    }
}

impl composite::Hosting for GroupPanel {
    fn workspace(&self) -> WeakEntity<Workspace> {
        self.workspace.clone()
    }

    fn replace_child(
        &mut self,
        old: EntityId,
        new: Arc<dyn PanelView>,
        cx: &mut Context<Self>,
    ) -> bool {
        self.swap(old, Some(new), cx)
    }
}

impl EventEmitter<PanelEvent> for GroupPanel {}

impl Focusable for GroupPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for GroupPanel {
    fn panel_name(&self) -> &'static str {
        "group"
    }

    fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        composite::open_slot_settings(&self.slots, window, cx);
    }

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        panel::title_text(
            self.config.chrome.title.as_deref(),
            rox_i18n::t!("group-panel-title"),
        )
    }

    fn title_suffix(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        self.strip_lead()?.clone().title_suffix(window, cx)
    }

    rox_panel_api::chrome_panel!(own dump);

    fn inner_padding(&self, _cx: &App) -> bool {
        false
    }

    fn set_active(&mut self, active: bool, window: &mut Window, cx: &mut Context<Self>) {
        for slot in self.slots.iter().flatten() {
            slot.set_active(active, window, cx);
        }
    }

    fn min_size(&self, _cx: &App) -> gpui::Size<gpui::Pixels> {
        rox_panel_api::panel::chrome_min_size(
            &self.config.chrome,
            gpui::size(
                rox_dock::resizable::PANEL_MIN_SIZE,
                rox_dock::resizable::PANEL_MIN_SIZE,
            ),
        )
    }

    fn dump(&self, cx: &App) -> rox_dock::PanelState {
        let mut state = rox_dock::PanelState::new(self);
        state.info = rox_dock::PanelInfo::panel(
            serde_json::to_value(self.config.clone()).unwrap_or(serde_json::Value::Null),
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
        self.tab_panel = None;
        self.card = None;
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
        let menu = if reshapes(rox_dock::design_mode(), self.config.chrome.locked) {
            self.arrangement_items(menu, cx)
        } else {
            menu
        };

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

// A right-click on an empty slot reaches this menu even with the layout locked.
fn reshapes(design_mode: bool, locked: bool) -> bool {
    design_mode && !locked
}

impl GroupPanel {
    fn arrangement_items(&self, menu: PopupMenu, cx: &mut Context<Self>) -> PopupMenu {
        let (flip_label, flip_icon) = if self.config.stacked {
            (
                rox_i18n::t!("group-panel-split-side-by-side"),
                icons::MOVE_HORIZONTAL,
            )
        } else {
            (
                rox_i18n::t!("group-panel-split-stacked"),
                icons::MOVE_VERTICAL,
            )
        };
        let flip = cx.entity().downgrade();
        let add = cx.entity().downgrade();
        let menu = menu
            .item(
                PopupMenuItem::new(flip_label)
                    .icon(Icon::default().path(flip_icon))
                    .on_click(move |_, _, cx| {
                        if let Some(this) = flip.upgrade() {
                            this.update(cx, |this, cx| {
                                composite::edit_config(
                                    &mut this.config,
                                    &this.tab_panel,
                                    cx,
                                    |c| c.stacked = !c.stacked,
                                );
                                cx.notify();
                            });
                        }
                    }),
            )
            .item(
                PopupMenuItem::new(rox_i18n::t!("group-panel-add-slot"))
                    .icon(Icon::default().path(icons::PLUS))
                    .on_click(move |_, _, cx| {
                        if let Some(this) = add.upgrade() {
                            this.update(cx, |this, cx| this.add_slot(cx));
                        }
                    }),
            );
        let titles = cx.entity().downgrade();
        let menu = menu.item(
            PopupMenuItem::new(rox_i18n::t!("group-panel-show-titles"))
                .checked(self.config.titles)
                .on_click(move |_, _, cx| {
                    if let Some(this) = titles.upgrade() {
                        this.update(cx, |this, cx| {
                            composite::edit_config(&mut this.config, &this.tab_panel, cx, |c| {
                                c.titles = !c.titles
                            });
                            cx.notify();
                        });
                    }
                }),
        );
        if self.slots.len() != 2 {
            return menu;
        }

        let swap = cx.entity().downgrade();
        menu.item(
            PopupMenuItem::new(rox_i18n::t!("group-panel-swap-panels"))
                .icon(Icon::default().path(icons::REFRESH_CW))
                .on_click(move |_, _, cx| {
                    if let Some(this) = swap.upgrade() {
                        this.update(cx, |this, cx| this.shift(0, true, cx));
                    }
                }),
        )
    }
}

impl Render for GroupPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        composite::introduce_slots(
            self.slots.iter().flatten(),
            &self.tab_panel,
            &mut self.introduced,
            window,
            cx,
        );
        composite::lead_strip(self.strip_lead(), cx);

        self.window = Some(window.window_handle());

        let chrome = self.config.chrome.clone();
        panel::themed(&chrome, || self.body(window, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::{Cells, GroupConfig, HEADINGS, drawn, reshapes, shares};

    fn stack() -> GroupConfig {
        GroupConfig {
            stacked: true,
            closes_up: true,
            dividers: vec![0.5],
            ..GroupConfig::default()
        }
    }

    #[test]
    fn a_split_saved_before_it_could_close_up_reads_and_writes_the_same() {
        let saved = serde_json::to_value(GroupConfig::default()).unwrap();
        assert!(saved.get("closes_up").is_none());
        let back: GroupConfig = serde_json::from_value(saved).unwrap();
        assert!(!back.closes_up);

        let saved = serde_json::to_value(stack()).unwrap();
        assert_eq!(saved["closes_up"], true);
        assert!(
            serde_json::from_value::<GroupConfig>(saved)
                .unwrap()
                .closes_up
        );
    }

    #[test]
    fn a_stack_grows_at_its_end_and_closes_up_behind_what_leaves() {
        let mut config = stack();
        let mut slots = vec![Some("list"), Some("volume")];

        let mut cells = Cells {
            slots: &mut slots,
            config: &mut config,
        };
        let last = cells.free_last();
        cells.slots[last] = Some("cover");
        assert_eq!(slots, [Some("list"), Some("volume"), Some("cover")]);
        assert_eq!(config.dividers, [0.5, 0.75]);

        // The middle one leaves, and Undo brings it back where it was.
        slots[1] = None;
        let mut cells = Cells {
            slots: &mut slots,
            config: &mut config,
        };
        cells.drop_empty(1);
        assert_eq!(*cells.slots, [Some("list"), Some("cover")]);
        assert_eq!(cells.config.dividers.len(), 1);

        cells.make_room(1);
        assert_eq!(*cells.slots, [Some("list"), None, Some("cover")]);
        assert_eq!(cells.config.dividers.len(), 2);
    }

    #[test]
    fn panels_in_a_stack_keep_their_sizes() {
        let near = |config: &GroupConfig, count: usize, wanted: &[f32]| {
            let got = shares(config, count);
            assert!(
                got.len() == wanted.len()
                    && got.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 0.001),
                "{got:?} {wanted:?}"
            );
        };

        let mut config = stack();
        let mut slots = vec![Some("strip"), Some("volume"), Some("cover")];
        let mut cells = Cells {
            slots: &mut slots,
            config: &mut config,
        };
        cells.cut(&[1., 1., 6.]);
        near(cells.config, 3, &[0.125, 0.125, 0.75]);

        cells.trade(1, 2);
        assert_eq!(*cells.slots, [Some("strip"), Some("cover"), Some("volume")]);
        near(cells.config, 3, &[0.125, 0.75, 0.125]);

        let share = cells.close_up(1).unwrap();
        assert_eq!(*cells.slots, [Some("strip"), Some("volume")]);
        near(cells.config, 2, &[0.5, 0.5]);

        cells.open_up(1, share);
        assert_eq!(*cells.slots, [Some("strip"), None, Some("volume")]);
        near(cells.config, 3, &[0.125, 0.75, 0.125]);

        // Down to one, and back to two.
        cells.close_up(0);
        cells.slots[0] = Some("cover");
        let share = cells.close_up(1).unwrap();
        assert!(cells.close_up(0).is_none(), "the last one leaves no gap");
        cells.slots[0] = Some("cover");
        cells.open_up(1, share);
        assert_eq!(*cells.slots, [Some("cover"), None]);
        near(cells.config, 2, &[1. - share, share]);
    }

    #[test]
    fn one_panel_left_in_a_stack_has_all_the_room() {
        let mut config = stack();
        let mut slots = vec![None, Some("volume")];
        assert!(!drawn(&slots, &config, 0));
        assert!(drawn(&slots, &config, 1));

        let last = Cells {
            slots: &mut slots,
            config: &mut config,
        }
        .free_last();
        assert_eq!((last, slots), (1, vec![Some("volume"), None]));

        let empty: Vec<Option<&str>> = vec![None, None];
        assert!(drawn(&empty, &config, 0) && !drawn(&empty, &config, 1));

        let group = GroupConfig::default();
        assert!(
            drawn(&[None, Some("volume")], &group, 0),
            "a group keeps it"
        );
    }

    #[test]
    fn headings_that_trade_places_keep_their_actions() {
        let mut config = GroupConfig::default();
        let actions = &mut config.title_actions;
        actions.set_action(HEADINGS[1], "show_view:Queue".into());
        actions.swap(HEADINGS[1], HEADINGS[2]);

        assert_eq!(actions.action(HEADINGS[1]), "");
        assert_eq!(actions.action(HEADINGS[2]), "show_view:Queue");

        for (ix, heading) in HEADINGS.iter().enumerate() {
            assert_eq!(serde_json::json!(ix).to_string(), heading.name);
        }
    }

    #[test]
    fn a_locked_layout_or_group_offers_no_arrangement_edits() {
        assert!(reshapes(true, false));
        assert!(!reshapes(false, false), "layout locked");
        assert!(!reshapes(true, true), "group locked");
    }
}
