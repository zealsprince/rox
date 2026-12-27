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
        }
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

    fn sync_ratio(&mut self) {
        if let Some(first) = self.config.dividers.first() {
            self.config.ratio = *first;
        }
    }

    fn add_slot(&mut self, cx: &mut Context<Self>) {
        let last = self.config.dividers.last().copied().unwrap_or(0.0);
        self.config.dividers.push((last + 1.0) / 2.0);
        self.slots.push(None);
        self.dividers.push(DividerState::default());
        composite::layout_changed(&self.tab_panel, cx);
        cx.notify();
    }

    fn remove_slot(&mut self, ix: usize, cx: &mut Context<Self>) {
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
        self.dividers.pop();
        self.sync_ratio();
        composite::layout_changed(&self.tab_panel, cx);
        cx.notify();
    }

    fn shift(&mut self, ix: usize, forward: bool, cx: &mut Context<Self>) {
        let other = if forward { ix + 1 } else { ix.wrapping_sub(1) };
        if ix >= self.slots.len() || other >= self.slots.len() {
            return;
        }
        self.slots.swap(ix, other);
        if let (Some(&a), Some(&b)) = (HEADINGS.get(ix), HEADINGS.get(other)) {
            self.config.title_actions.swap(a, b);
        }
        composite::layout_changed(&self.tab_panel, cx);
        cx.notify();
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
        self.sync_ratio();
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
        Some((min, max))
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
        let controls = if self.config.chrome.controls_hidden() {
            None
        } else {
            match self.slots[ix].clone() {
                Some(child) => {
                    let count = self.slots.len();
                    let stacked = self.config.stacked;
                    Some(
                        composite::corner_controls(level).child(composite::slot_button(
                            ("group-slot", ix),
                            child,
                            None,
                            self.state.clone(),
                            self.workspace.clone(),
                            move |this: &mut Self, panel, cx| this.set_slot(ix, Some(panel), cx),
                            move |menu, weak| {
                                if count <= 2 {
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
                                                this.update(cx, |this, cx| {
                                                    this.shift(ix, false, cx)
                                                });
                                            }
                                        }),
                                )
                                .item(
                                    PopupMenuItem::new(fwd_label)
                                        .icon(Icon::default().path(fwd_icon))
                                        .disabled(ix + 1 >= count)
                                        .on_click(move |_, _, cx| {
                                            if let Some(this) = forward.upgrade() {
                                                this.update(cx, |this, cx| {
                                                    this.shift(ix, true, cx)
                                                });
                                            }
                                        }),
                                )
                                .separator()
                            },
                            window,
                            cx,
                        )),
                    )
                }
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

        let share = |cell: Div, basis: f32, cap: Option<gpui::Size<gpui::Pixels>>, grow: bool| {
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
            .flex_basis(relative(basis))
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
        let live = !rox_dock::resize_locked();

        let count = self.slots.len();

        // A cell free to grow leaves no room to center, so the alignment only decides where
        // cells that can't fit go. Off the far end, the column keeps its top.
        let unbounded = |ix: usize| {
            self.cell_bounds(ix, cx).is_none_or(|(_, max)| match axis {
                Axis::Horizontal => max.width >= gpui::Pixels::MAX,
                Axis::Vertical => max.height >= gpui::Pixels::MAX,
            })
        };
        let open = (0..count).any(unbounded);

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
        let panel_open = (0..count).any(|ix| !spacers[ix] && unbounded(ix));

        let mut row = div()
            .size_full()
            .flex()
            .when(open, |d| d.justify_start())
            .when(!open, |d| d.justify_center())
            .map(|d| match axis {
                Axis::Horizontal => d.flex_row(),
                Axis::Vertical => d.flex_col(),
            });
        for ix in 0..count {
            let start = if ix == 0 { 0.0 } else { seams[ix - 1] };
            let end = if ix + 1 == count { 1.0 } else { seams[ix] };
            let cap = self.cell_bounds(ix, cx).map(|(_, max)| max);
            row = row.child(share(
                self.cell(ix, window, cx),
                (end - start).max(0.0),
                cap,
                !(panel_open && spacers[ix]),
            ));
            if ix + 1 < count {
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
        let parent = (!self.config.chrome.controls_hidden()).then(|| {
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
    use super::{GroupConfig, HEADINGS, reshapes};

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
