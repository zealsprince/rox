use std::sync::{Arc, Mutex};
use std::time::Instant;

use gpui::{
    Along, App, Axis, Bounds, Context, Div, Entity, EntityId, EventEmitter, FocusHandle, Focusable,
    KeyContext, MouseButton, MouseMoveEvent, Pixels, SharedString, Subscription, WeakEntity,
    Window, canvas, div, point, prelude::*, px, size,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::menu::{DropdownMenu as _, PopupMenu};
use gpui_component::{Icon, Sizable as _};
use rox_dock::{Panel, PanelEvent, PanelView, TabPanel};
use serde::{Deserialize, Serialize};

use crate::composite::{self, Slot};
use crate::panels::navigation::tabs;
use crate::workspace::Workspace;
use rox_design::assets::icons;
use rox_design::palette::Sides;
use rox_design::{palette, tokens};
use rox_panel_api::panel::{self, AppState, PanelChrome, PanelSettings, Query, Section};
use rox_panel_api::panel_settings;
use rox_panel_kit::ui as settings_ui;
use rox_panel_kit::{ScrubState, choices_shared};
use rox_services::selection::SelectionEvent;

const HANDLE: Pixels = px(18.);
const BORDER: f32 = 1.;

const MIN_REVEAL: f32 = 0.15;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DrawerEdge {
    Top,
    #[default]
    Bottom,
    Left,
    Right,
}

impl DrawerEdge {
    fn axis(self) -> Axis {
        match self {
            DrawerEdge::Top | DrawerEdge::Bottom => Axis::Vertical,
            DrawerEdge::Left | DrawerEdge::Right => Axis::Horizontal,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DrawerTrigger {
    #[default]
    Hover,
    Selection,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DrawerScope {
    #[default]
    Main,
    Any,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DrawerConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    pub edge: DrawerEdge,
    pub reveal: f32,
    pub dim: f32,
    pub open_on: DrawerTrigger,
    pub scope: DrawerScope,
    pub hide_handle: bool,
}

impl Default for DrawerConfig {
    fn default() -> Self {
        DrawerConfig {
            chrome: PanelChrome::default(),
            edge: DrawerEdge::default(),
            reveal: 1.0,
            dim: 0.0,
            open_on: DrawerTrigger::default(),
            scope: DrawerScope::default(),
            hide_handle: false,
        }
    }
}

impl DrawerConfig {
    fn handle_hidden(&self) -> bool {
        self.hide_handle && self.open_on == DrawerTrigger::Selection
    }
}

fn handle_dropped(config: &DrawerConfig, primed: bool) -> bool {
    config.handle_hidden() && !primed
}

pub struct DrawerPanel {
    state: AppState,
    workspace: WeakEntity<Workspace>,
    config: DrawerConfig,
    slots: [Slot; 2],
    introduced: bool,
    active: bool,
    open: bool,
    pinned: bool,
    entered: bool,
    held_shut: bool,
    pending_open: Option<bool>,
    primed: bool,
    from: f32,
    open_at: Instant,
    bounds: Arc<Mutex<Option<Bounds<Pixels>>>>,
    reveal_scrub: ScrubState,
    dim_scrub: ScrubState,
    value_edit: panel::ValueEdit,
    focus: FocusHandle,
    tab_panel: Option<WeakEntity<TabPanel>>,
    _selection: Subscription,
}

impl DrawerPanel {
    pub fn new(
        state: AppState,
        workspace: WeakEntity<Workspace>,
        config: DrawerConfig,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::restore(state, workspace, config, Vec::new(), cx)
    }

    pub fn restore(
        state: AppState,
        workspace: WeakEntity<Workspace>,
        config: DrawerConfig,
        slots: Vec<Slot>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut fixed: [Slot; 2] = [None, None];
        for (slot, restored) in fixed.iter_mut().zip(slots) {
            *slot = restored;
        }
        let _selection = cx.subscribe(
            &state.selection.clone(),
            |this: &mut Self, selection, event: &SelectionEvent, cx| {
                this.on_selection(&selection, event.source, cx);
            },
        );
        DrawerPanel {
            state,
            workspace,
            config,
            slots: fixed,
            active: false,
            open: false,
            pinned: false,
            entered: false,
            held_shut: false,
            pending_open: None,
            primed: false,
            from: 0.0,
            open_at: Instant::now() - std::time::Duration::from_secs_f32(tokens::EASE_SECS),
            bounds: Arc::default(),
            reveal_scrub: ScrubState::default(),
            dim_scrub: ScrubState::default(),
            value_edit: panel::ValueEdit::default(),
            focus: cx.focus_handle(),
            tab_panel: None,
            introduced: false,
            _selection,
        }
    }

    pub fn slots(&self) -> &[Slot] {
        &self.slots
    }

    fn strip_lead(&self) -> Option<&Arc<dyn PanelView>> {
        self.slots[0].as_ref()
    }

    fn openness(&self) -> f32 {
        let u = rox_core::settings::motion_progress(self.open_at, tokens::EASE_SECS);
        let u = u * u * (3.0 - 2.0 * u);
        let target = if self.open { 1.0 } else { 0.0 };
        self.from + (target - self.from) * u
    }

    fn set_open(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.open == open {
            return;
        }
        self.from = self.openness();
        self.open = open;
        self.open_at = Instant::now();
        if let Some(drawer) = &self.slots[1] {
            drawer.set_active(self.active && open, window, cx);
        }
        tabs::refresh(cx);
        cx.notify();
    }

    /// Whether `child` shows, when it's the panel in the drawer.
    pub fn shows(&self, child: EntityId) -> Option<bool> {
        self.slots[1]
            .as_ref()
            .filter(|drawer| drawer.view().entity_id() == child)
            .map(|_| self.open)
    }

    /// Opens the drawer when `child` is the panel in it.
    pub fn reveal(&mut self, child: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        if self.slots[1]
            .as_ref()
            .is_some_and(|drawer| drawer.view().entity_id() == child)
        {
            self.set_open(true, window, cx);
        }
    }

    fn on_selection(
        &mut self,
        selection: &Entity<rox_services::selection::Selection>,
        source: EntityId,
        cx: &mut Context<Self>,
    ) {
        if self.config.open_on != DrawerTrigger::Selection || self.slots[1].is_none() {
            return;
        }

        match self.config.scope {
            DrawerScope::Main => {
                if !self.slot_holds(0, source, cx) {
                    return;
                }
            }

            DrawerScope::Any => {
                if self.slot_holds(0, source, cx) || self.slot_holds(1, source, cx) {
                    return;
                }
            }
        }
        let picked = !selection.read(cx).tracks().is_empty();
        self.primed = picked;
        self.pending_open = Some(picked);
        cx.notify();
    }

    fn slot_holds(&self, ix: usize, id: EntityId, cx: &App) -> bool {
        fn walk(slot: &Slot, id: EntityId, cx: &App) -> bool {
            let Some(panel) = slot else {
                return false;
            };
            if panel.panel_id(cx) == id {
                return true;
            }
            composite::hosted_children(panel, cx)
                .is_some_and(|kids| kids.iter().any(|kid| walk(kid, id, cx)))
        }
        walk(&self.slots[ix], id, cx)
    }

    fn toggle_pin(&mut self, cx: &mut Context<Self>) {
        self.pinned = !self.pinned;
        cx.notify();
    }

    fn set_slot(&mut self, ix: usize, slot: Slot, cx: &mut Context<Self>) {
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

    fn slot_control(
        &self,
        ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let child = self.slots[ix].clone()?;
        let role = if ix == 0 {
            "composite-slot-main"
        } else {
            "drawer-slot-drawer"
        };
        Some(
            composite::slot_button(
                ("drawer-slot", ix),
                child,
                Some(role),
                self.state.clone(),
                self.workspace.clone(),
                move |this: &mut Self, panel, cx| this.set_slot(ix, Some(panel), cx),
                |menu, _| menu,
                window,
                cx,
            )
            .into_any_element(),
        )
    }

    fn edit(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut DrawerConfig)) {
        composite::edit_config(&mut self.config, &self.tab_panel, cx, edit);
        cx.notify();
    }

    fn set_reveal(&mut self, reveal: f32, cx: &mut Context<Self>) {
        self.edit(cx, |config| config.reveal = reveal);
    }

    fn set_dim(&mut self, fraction: f32, cx: &mut Context<Self>) {
        self.edit(cx, |config| config.dim = fraction);
    }

    fn main_content(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        match &self.slots[0] {
            Some(child) => composite::menu_routed_slot(child, &self.tab_panel, window, cx),
            None => {
                let weak = cx.entity().downgrade();
                composite::empty_slot(
                    "drawer-add-main",
                    self.state.clone(),
                    self.workspace.clone(),
                    cx.entity_id(),
                    move |panel, _, cx| {
                        if let Some(this) = weak.upgrade() {
                            this.update(cx, |this, cx| this.set_slot(0, Some(panel), cx));
                        }
                    },
                )
            }
        }
    }

    fn drawer_box(
        &self,
        child: Arc<dyn PanelView>,
        u: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let edge = self.config.edge;
        let axis = edge.axis();
        let extent = px(self.extent(u));

        let name = child
            .tab_name(cx)
            .unwrap_or_else(|| SharedString::from(panel::display_name(child.panel_name(cx))));
        let grip = div()
            .rounded_full()
            .bg(if self.pinned {
                palette::accent()
            } else {
                palette::text_faint()
            })
            .map(|d| match axis {
                Axis::Vertical => d.w(px(32.)).h(px(4.)),
                Axis::Horizontal => d.w(px(4.)).h(px(32.)),
            });
        let handle = div()
            .id("drawer-handle")
            .flex_none()
            .map(|d| match axis {
                Axis::Vertical => d.h(HANDLE).w_full().flex_row(),
                Axis::Horizontal => d.w(HANDLE).h_full().flex_col(),
            })
            .flex()
            .items_center()
            .justify_center()
            .gap(tokens::SPACE_SM)
            .bg(palette::alpha(palette::bg_control(), 0xa0))
            .hover(|d| d.bg(palette::bg_control()))
            .on_mouse_move(cx.listener(|this, _: &MouseMoveEvent, window, cx| {
                // A click closed it under the pointer, so resting there mustn't reopen it.
                if this.held_shut {
                    return;
                }

                this.entered = true;
                this.set_open(true, window, cx);
            }))
            .on_hover(cx.listener(|this, hovered: &bool, _, _| {
                if !*hovered {
                    this.held_shut = false;
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    if this.open {
                        this.pinned = false;
                        this.held_shut = true;
                        this.set_open(false, window, cx);
                    } else {
                        this.held_shut = false;
                        this.entered = true;
                        this.set_open(true, window, cx);
                    }
                }),
            )
            .child(grip)
            .when(axis == Axis::Vertical, |d| {
                d.child(
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(name),
                )
            });

        // Laid out at the size it has once open and cut off until then, so nothing reflows on the
        // way. Its near side stays at the handle.
        let full = px((self.extent(1.0) - self.home() - BORDER).max(0.0));
        let inside = div().absolute().map(|d| match edge {
            DrawerEdge::Top => d.left_0().right_0().bottom_0().h(full),
            DrawerEdge::Bottom => d.left_0().right_0().top_0().h(full),
            DrawerEdge::Left => d.top_0().bottom_0().right_0().w(full),
            DrawerEdge::Right => d.top_0().bottom_0().left_0().w(full),
        });

        let content = div()
            .relative()
            .flex_1()
            .min_h_0()
            .children(
                crate::composition_window::outline::probe(cx.entity_id(), 1, cx)
                    .filter(|_| u > 0.001),
            )
            .min_w_0()
            .overflow_hidden()
            .when(u > 0.001, |d| {
                d.child(inside.child(composite::menu_routed_slot(
                    &child,
                    &self.tab_panel,
                    window,
                    cx,
                )))
            });

        let boxed = div()
            .absolute()
            .flex()
            .map(|d| match edge {
                DrawerEdge::Top => d.left_0().right_0().top_0().h(extent).flex_col(),
                DrawerEdge::Bottom => d.left_0().right_0().bottom_0().h(extent).flex_col(),
                DrawerEdge::Left => d.top_0().bottom_0().left_0().w(extent).flex_row(),
                DrawerEdge::Right => d.top_0().bottom_0().right_0().w(extent).flex_row(),
            })
            .border_color(palette::border())
            .map(|d| match edge {
                DrawerEdge::Top => d.border_b_1(),
                DrawerEdge::Bottom => d.border_t_1(),
                DrawerEdge::Left => d.border_r_1(),
                DrawerEdge::Right => d.border_l_1(),
            })
            .shadow_md()
            // Without occlusion, clicks land on the covered main too.
            .occlude();

        let handle = (!handle_dropped(&self.config, self.primed)).then_some(handle);
        let boxed = match edge {
            DrawerEdge::Bottom | DrawerEdge::Right => boxed.children(handle).child(content),
            DrawerEdge::Top | DrawerEdge::Left => boxed.child(content).children(handle),
        };
        // Last child, so the screen pass samples the rest already drawn.
        let surface = panel::shader::PanelSurface::build(&self.config.chrome, Sides::default());
        boxed.when_some(surface, |boxed, surface| {
            boxed.child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, cx| surface.paint(bounds, window, cx),
                )
                .absolute()
                .size_full(),
            )
        })
    }

    fn extent(&self, u: f32) -> f32 {
        let axis = self.config.edge.axis();
        let slot = self
            .bounds
            .lock()
            .unwrap()
            .map(|bounds| f32::from(bounds.size.along(axis)))
            .unwrap_or(0.0);
        let reveal = self.config.reveal.clamp(MIN_REVEAL, 1.0);
        let home = self.home();
        let reveal_px = (reveal * slot).max(home);
        home + u * (reveal_px - home)
    }

    /// The size of the closed drawer: its handle, or nothing when that's hidden.
    fn home(&self) -> f32 {
        if handle_dropped(&self.config, self.primed) {
            0.0
        } else {
            f32::from(HANDLE)
        }
    }

    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let drawer_title = rox_i18n::t!("drawer-title");
        composite::report_hosted(
            self.slots.iter().flatten(),
            self.config.chrome.title.as_deref().unwrap_or(&drawer_title),
            cx,
        );

        if let Some(open) = self.pending_open.take() {
            if open {
                self.entered = false;
            } else {
                self.pinned = false;
            }
            self.set_open(open, window, cx);
        }

        let u = self.openness();
        let settled = if self.open { 1.0 } else { 0.0 };
        if (u - settled).abs() > 0.001 {
            window.request_animation_frame();
        }

        let root = div()
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(palette::bg_root())
            .track_focus(&self.focus)
            .child({
                let edge = self.config.edge;

                let has_drawer = self.slots[1].is_some();
                div()
                    .absolute()
                    .inset_0()
                    .when(has_drawer, |d| match edge {
                        DrawerEdge::Top => d.top(HANDLE),
                        DrawerEdge::Bottom => d.bottom(HANDLE),
                        DrawerEdge::Left => d.left(HANDLE),
                        DrawerEdge::Right => d.right(HANDLE),
                    })
                    .overflow_hidden()
                    .children(crate::composition_window::outline::probe(
                        cx.entity_id(),
                        0,
                        cx,
                    ))
                    .child(self.main_content(window, cx))
            });

        let dim = self.config.dim.clamp(0.0, 1.0) * u;
        let root = if dim > 0.001 && self.slots[1].is_some() {
            root.child(div().absolute().inset_0().bg(palette::alpha(
                palette::bg_root_opaque(),
                (dim * 255.0).round() as u8,
            )))
        } else {
            root
        };

        let root = if self.slots[1].is_some() {
            let bounds_store = self.bounds.clone();
            let weak = cx.entity().downgrade();
            let armed = (self.open || u > 0.001) && !self.pinned;
            let entered = self.entered;
            let edge = self.config.edge;
            let extent = px(self.extent(u));
            root.child(
                canvas(
                    move |bounds, _, _| {
                        *bounds_store.lock().unwrap() = Some(bounds);
                    },
                    move |bounds, _, window, _| {
                        if !armed {
                            return;
                        }
                        let region = drawer_region(edge, extent, bounds);
                        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                            if !phase.bubble() {
                                return;
                            }

                            if event.pressed_button.is_some() {
                                return;
                            }

                            let inside = region.contains(&event.position);
                            let floating =
                                !inside && entered && floating_open(&window.context_stack());
                            let Some(this) = weak.upgrade() else {
                                return;
                            };

                            match pointer_move(inside, entered, floating) {
                                Move::Enter => this.update(cx, |this, cx| {
                                    this.entered = true;
                                    cx.notify();
                                }),

                                Move::Leave => {
                                    this.update(cx, |this, cx| this.set_open(false, window, cx))
                                }

                                Move::Stay => {}
                            }
                        });
                    },
                )
                .absolute()
                .inset_0(),
            )
        } else {
            root
        };

        let root = match self.slots[1].clone() {
            Some(_) if handle_dropped(&self.config, self.primed) && u <= 0.001 => root,
            Some(drawer) => root.child(self.drawer_box(drawer, u, window, cx)),
            None => root,
        };

        if self.config.chrome.controls_hidden() {
            return root;
        }

        let level = composite::level(cx.entity_id(), cx);
        let controls = composite::corner_controls(level)
            .when(self.slots[1].is_none(), |d| {
                let add_weak = cx.entity().downgrade();
                let state = self.state.clone();
                let workspace = self.workspace.clone();
                let host = cx.entity_id();
                let button = Button::new("drawer-add")
                    .icon(Icon::default().path(icons::PANEL_BOTTOM))
                    .small()
                    .ghost()
                    .dropdown_menu(move |menu, window, cx| {
                        let add_weak = add_weak.clone();
                        composite::pick_items(
                            menu,
                            state.clone(),
                            workspace.clone(),
                            host,
                            window,
                            cx,
                            move |panel, _, cx| {
                                if let Some(this) = add_weak.upgrade() {
                                    this.update(cx, |this, cx| this.set_slot(1, Some(panel), cx));
                                }
                            },
                        )
                    });
                let tip = SharedString::from(format!("drawer-add-tip-{host}"));
                d.child(rox_panel_kit::menu_tip(
                    tip,
                    rox_i18n::t!("drawer-add-tooltip"),
                    button,
                    window,
                    cx,
                ))
            })
            .children(self.slot_control(1, window, cx))
            .children(self.slot_control(0, window, cx));
        let parent = composite::parent_button(rox_i18n::t!("drawer-title"), window, cx);
        root.child(controls)
            .child(composite::parent_controls(level).child(parent))
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Move {
    Enter,
    Leave,
    Stay,
}

/// What a pointer move with no button held does to an open, unpinned drawer.
fn pointer_move(inside: bool, entered: bool, floating: bool) -> Move {
    match (inside, entered) {
        (true, false) => Move::Enter,
        (false, true) if !floating => Move::Leave,
        _ => Move::Stay,
    }
}

/// Whether focus sits in an open menu or popover, matched by gpui-component's key contexts.
/// Both take focus when they open. A pointer crossing between a menu and its submenu can pass
/// over neither, so while one is open a move outside the drawer isn't read as leaving it.
pub(crate) fn floating_open(contexts: &[KeyContext]) -> bool {
    contexts
        .iter()
        .any(|context| context.contains("PopupMenu") || context.contains("Popover"))
}

fn drawer_region(edge: DrawerEdge, extent: Pixels, bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    match edge {
        DrawerEdge::Top => Bounds::new(bounds.origin, size(bounds.size.width, extent)),
        DrawerEdge::Bottom => Bounds::new(
            point(
                bounds.origin.x,
                bounds.origin.y + bounds.size.height - extent,
            ),
            size(bounds.size.width, extent),
        ),
        DrawerEdge::Left => Bounds::new(bounds.origin, size(extent, bounds.size.height)),
        DrawerEdge::Right => Bounds::new(
            point(
                bounds.origin.x + bounds.size.width - extent,
                bounds.origin.y,
            ),
            size(extent, bounds.size.height),
        ),
    }
}

impl PanelSettings for DrawerPanel {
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
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Section> {
        let reveal = self.config.reveal.clamp(MIN_REVEAL, 1.0);
        let with_handle = self.config.open_on == DrawerTrigger::Selection;
        vec![Section::bare(q, |rows| {
            rows.keyed(
                "drawer-edge",
                &["top", "bottom", "left", "right", "side"],
                choices_shared(
                    &[
                        (rox_i18n::t!("drawer-edge-top"), DrawerEdge::Top),
                        (rox_i18n::t!("drawer-edge-bottom"), DrawerEdge::Bottom),
                        (rox_i18n::t!("side-left"), DrawerEdge::Left),
                        (rox_i18n::t!("side-right"), DrawerEdge::Right),
                    ],
                    self.config.edge,
                    |this: &mut Self, edge, cx| this.edit(cx, |config| config.edge = edge),
                    cx,
                ),
            )
            .keyed(
                "drawer-open-on",
                &["hover", "selection", "trigger"],
                choices_shared(
                    &[
                        (rox_i18n::t!("drawer-trigger-hover"), DrawerTrigger::Hover),
                        (
                            rox_i18n::t!("drawer-trigger-selection"),
                            DrawerTrigger::Selection,
                        ),
                    ],
                    self.config.open_on,
                    |this: &mut Self, trigger, cx| this.edit(cx, |config| config.open_on = trigger),
                    cx,
                ),
            )
            .when(with_handle, |rows| {
                rows.keyed(
                    "drawer-handle",
                    &["grip", "show", "hide"],
                    panel::toggle(
                        !self.config.hide_handle,
                        |this: &mut Self, shown, cx| {
                            this.edit(cx, |config| config.hide_handle = !shown)
                        },
                        cx,
                    ),
                )
                .keyed(
                    "drawer-answers",
                    &["main", "elsewhere", "pick", "scope"],
                    choices_shared(
                        &[
                            (rox_i18n::t!("drawer-scope-main"), DrawerScope::Main),
                            (rox_i18n::t!("drawer-scope-elsewhere"), DrawerScope::Any),
                        ],
                        self.config.scope,
                        |this: &mut Self, scope, cx| this.edit(cx, |config| config.scope = scope),
                        cx,
                    ),
                )
            })
            .keyed(
                "drawer-reveal",
                &["cover", "percent", "size"],
                settings_ui::scalar(
                    &self.reveal_scrub,
                    &self.value_edit,
                    reveal * 100.0,
                    settings_ui::span(MIN_REVEAL * 100., 100., "%").hard(),
                    |this: &mut Self, percent, cx| this.set_reveal(percent / 100.0, cx),
                    cx,
                ),
            )
            .keyed(
                "drawer-dim",
                &["darken", "percent"],
                settings_ui::scalar(
                    &self.dim_scrub,
                    &self.value_edit,
                    self.config.dim.clamp(0.0, 1.0) * 100.0,
                    settings_ui::span(0., 100., "%").hard(),
                    |this: &mut Self, percent, cx| this.set_dim(percent / 100.0, cx),
                    cx,
                ),
            )
        })]
    }
}

impl composite::Slots for DrawerPanel {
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

impl composite::Hosting for DrawerPanel {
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

impl EventEmitter<PanelEvent> for DrawerPanel {}

impl Focusable for DrawerPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for DrawerPanel {
    fn panel_name(&self) -> &'static str {
        "drawer"
    }

    fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        composite::open_slot_settings(&self.slots, window, cx);
    }

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        panel::title_text(
            self.config.chrome.title.as_deref(),
            rox_i18n::t!("drawer-title"),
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
        self.active = active;
        if let Some(main) = &self.slots[0] {
            main.set_active(active, window, cx);
        }
        if let Some(drawer) = &self.slots[1] {
            drawer.set_active(active && self.open, window, cx);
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
        let menu = menu.item(panel::check_row(
            rox_i18n::t!("drawer-pin-open"),
            Some(icons::PIN),
            |this: &Self| this.pinned,
            |this, cx| this.toggle_pin(cx),
            &cx.entity(),
        ));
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

impl Render for DrawerPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        composite::introduce_slots(
            self.slots.iter().flatten(),
            &self.tab_panel,
            &mut self.introduced,
            window,
            cx,
        );
        composite::lead_strip(self.strip_lead(), cx);

        let mut chrome = self.config.chrome.clone();
        chrome.shader = None;
        panel::themed(&chrome, || self.body(window, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_dumps_load_as_hover_drawers() {
        let dump = serde_json::json!({
            "edge": "right",
            "reveal": 0.4,
            "dim": 0.0,
        });
        let config: DrawerConfig = serde_json::from_value(dump).unwrap();
        assert_eq!(config.edge, DrawerEdge::Right);
        assert_eq!(config.open_on, DrawerTrigger::Hover);
        assert_eq!(config.scope, DrawerScope::Main);
        assert!(!config.hide_handle);
    }

    #[test]
    fn a_dropped_handle_needs_a_pick_to_replace_it() {
        let hidden = DrawerConfig {
            open_on: DrawerTrigger::Selection,
            hide_handle: true,
            ..DrawerConfig::default()
        };
        assert!(hidden.handle_hidden());

        let no_way_in = DrawerConfig {
            open_on: DrawerTrigger::Hover,
            hide_handle: true,
            ..DrawerConfig::default()
        };
        assert!(!no_way_in.handle_hidden());

        assert!(!DrawerConfig::default().handle_hidden());
    }

    #[test]
    fn a_pick_brings_the_dropped_handle_back() {
        let config = DrawerConfig {
            open_on: DrawerTrigger::Selection,
            hide_handle: true,
            ..DrawerConfig::default()
        };
        assert!(handle_dropped(&config, false));
        assert!(!handle_dropped(&config, true));

        let plain = DrawerConfig {
            open_on: DrawerTrigger::Selection,
            ..DrawerConfig::default()
        };
        assert!(!handle_dropped(&plain, false));
        assert!(!handle_dropped(&plain, true));
    }

    #[test]
    fn trigger_knobs_round_trip() {
        let config = DrawerConfig {
            edge: DrawerEdge::Left,
            open_on: DrawerTrigger::Selection,
            scope: DrawerScope::Any,
            hide_handle: true,
            ..DrawerConfig::default()
        };
        let value = serde_json::to_value(config).unwrap();
        assert_eq!(value["open_on"], "selection");
        assert_eq!(value["scope"], "any");
        assert_eq!(value["hide_handle"], true);

        let back: DrawerConfig = serde_json::from_value(value).unwrap();
        assert_eq!(back.open_on, DrawerTrigger::Selection);
        assert_eq!(back.scope, DrawerScope::Any);
        assert_eq!(back.edge, DrawerEdge::Left);
        assert!(back.hide_handle);
    }

    #[test]
    fn metro_ships_a_working_selection_drawer() {
        let doc: serde_json::Value =
            serde_json::from_str(include_str!("../../assets/workspaces/Metro.json")).unwrap();

        fn collect<'a>(node: &'a serde_json::Value, out: &mut Vec<&'a serde_json::Value>) {
            if node["panel_name"] == "drawer" {
                out.push(node);
            }
            for kid in node["children"].as_array().into_iter().flatten() {
                collect(kid, out);
            }
        }

        let mut drawers = Vec::new();
        collect(&doc["layouts"][0]["dump"]["center"], &mut drawers);

        assert_eq!(drawers.len(), 6);

        let mut titles = Vec::new();
        for outer in drawers
            .iter()
            .filter(|d| !d["info"]["panel"]["title"].is_null())
        {
            let config: DrawerConfig =
                serde_json::from_value(outer["info"]["panel"].clone()).unwrap();
            assert_eq!(config.open_on, DrawerTrigger::Hover);
            assert_eq!(config.edge, DrawerEdge::Right);
            titles.push(config.chrome.title.clone().expect("the tab is named"));
            assert_eq!(outer["children"][1]["panel_name"], "queue");
            assert!(config.chrome.hide_controls);

            let inner = &outer["children"][0];
            let inner_config: DrawerConfig =
                serde_json::from_value(inner["info"]["panel"].clone()).unwrap();
            assert_eq!(inner_config.open_on, DrawerTrigger::Selection);
            assert_eq!(inner_config.scope, DrawerScope::Main);
            assert_eq!(inner_config.edge, DrawerEdge::Left);
            assert!(inner_config.chrome.hide_controls);
            assert!(inner_config.handle_hidden());
            assert!(!config.handle_hidden());

            assert!(
                inner["children"][0]["panel_name"]
                    .as_str()
                    .is_some_and(|name| name.ends_with("grid"))
            );
            let slid_out = &inner["children"][1];
            assert_eq!(slid_out["panel_name"], "library");
            assert_eq!(slid_out["info"]["panel"]["query_source"], "selection");
        }
        assert_eq!(titles, ["Albums", "Artists", "Genres"]);
    }

    #[test]
    fn a_move_out_closes_only_without_a_menu_up() {
        assert_eq!(pointer_move(true, false, false), Move::Enter);
        assert_eq!(pointer_move(true, true, false), Move::Stay);
        assert_eq!(pointer_move(true, true, true), Move::Stay);

        // Opened by a pick, the drawer waits for the pointer to come in first.
        assert_eq!(pointer_move(false, false, false), Move::Stay);

        assert_eq!(pointer_move(false, true, false), Move::Leave);
        assert_eq!(pointer_move(false, true, true), Move::Stay);
    }

    struct Floating {
        menu: Entity<PopupMenu>,
        inside_popover: FocusHandle,
        host: FocusHandle,
    }

    impl Render for Floating {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let inside = self.inside_popover.clone();
            div()
                .track_focus(&self.host)
                .size_full()
                .child(self.menu.clone())
                .child(
                    gpui_component::popover::Popover::new("popover")
                        .default_open(true)
                        .track_focus(&self.inside_popover)
                        .trigger(Button::new("trigger").label("Open"))
                        .content(move |_, _, _| div().track_focus(&inside).child("Inside")),
                )
        }
    }

    #[gpui::test]
    fn a_focused_menu_or_popover_reads_as_floating(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let window = cx.add_window(|window, cx| Floating {
            menu: PopupMenu::build(window, cx, |menu, _, _| menu.label("Row")),
            inside_popover: cx.focus_handle(),
            host: cx.focus_handle(),
        });
        cx.run_until_parked();

        let floating_with = |focus: fn(&Floating, &App) -> FocusHandle,
                             cx: &mut gpui::TestAppContext| {
            window
                .update(cx, |this, window, cx| {
                    focus(this, cx).focus(window);
                    window.refresh();
                })
                .unwrap();
            cx.run_until_parked();
            window
                .update(cx, |_, window, _| floating_open(&window.context_stack()))
                .unwrap()
        };

        assert!(floating_with(|this, cx| this.menu.focus_handle(cx), cx));
        assert!(floating_with(|this, _| this.inside_popover.clone(), cx));
        assert!(!floating_with(|this, _| this.host.clone(), cx));
    }

    #[test]
    fn selection_query_source_round_trips() {
        use rox_panel_api::query::shared_query::QuerySource;
        let value = serde_json::to_value(QuerySource::Selection).unwrap();
        assert_eq!(value, "selection");
        let back: QuerySource = serde_json::from_value(value).unwrap();
        assert!(back == QuerySource::Selection);
    }
}
