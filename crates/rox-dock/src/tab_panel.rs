use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use crate::PanelInfo;
use crate::tab::{Tab, TabBar};
use crate::watch::{Watch, Watched};
use gpui::{
    App, AppContext, Bounds, Context, Corner, DismissEvent, Div, DragMoveEvent, Empty, Entity,
    EventEmitter, FocusHandle, Focusable, InteractiveElement as _, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Point, Render,
    ScrollHandle, SharedString, Size, StatefulInteractiveElement, StyleRefinement, Styled,
    Subscription, WeakEntity, Window, anchored, canvas, deferred, div, prelude::FluentBuilder, px,
    relative, rems,
};
use gpui_component::{
    ActiveTheme, AxisExt, IconName, Placement, Selectable, Sizable,
    button::{Button, ButtonVariants as _},
    h_flex,
    menu::{DropdownMenu, PopupMenu, PopupMenuItem},
    v_flex,
};

use super::{
    ClosePanel, DockArea, DockPlacement, NextTab, OpenPanelSettings, Panel, PanelControl,
    PanelEvent, PanelState, PanelStyle, PanelView, PrevTab, StackPanel, ToggleZoom,
};

#[derive(Clone)]
struct TabState {
    zoomable: Option<PanelControl>,
    draggable: bool,
    droppable: bool,
    active_panel: Option<Arc<dyn PanelView>>,
}

pub(crate) struct MiddleDrag {
    pub(crate) panel: Arc<dyn PanelView>,
    pub(crate) source: WeakEntity<TabPanel>,
    pub(crate) chip: Entity<DragPanel>,
    pub(crate) position: Point<Pixels>,
    pub(crate) button: MouseButton,
}

/// Same value as gpui's private DRAG_THRESHOLD.
const MIDDLE_DRAG_THRESHOLD: f64 = 2.;

#[derive(Clone)]
pub(crate) struct DragPanel {
    pub(crate) panel: Arc<dyn PanelView>,
    pub(crate) tab_panel: Entity<TabPanel>,
}

impl DragPanel {
    pub(crate) fn new(panel: Arc<dyn PanelView>, tab_panel: Entity<TabPanel>) -> Self {
        Self { panel, tab_panel }
    }
}

impl Render for DragPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("drag-panel")
            .cursor_grab()
            .py_1()
            .px_3()
            .w_24()
            .overflow_hidden()
            .whitespace_nowrap()
            .border_1()
            .border_color(cx.theme().border)
            .rounded(cx.theme().radius)
            .text_color(cx.theme().tab_foreground)
            .bg(cx.theme().tab_active)
            .opacity(0.75)
            .child(self.panel.title(window, cx))
    }
}

pub struct TabPanel {
    focus_handle: FocusHandle,
    pub(crate) dock_area: WeakEntity<DockArea>,
    stack_panel: Option<WeakEntity<StackPanel>>,
    pub(crate) panels: Vec<Arc<dyn PanelView>>,
    pub(crate) active_ix: usize,
    pub(crate) closable: bool,

    tab_bar_scroll_handle: ScrollHandle,
    zoomed: bool,
    collapsed: bool,
    will_split_placement: Option<Placement>,
    in_tiles: bool,
    context_menu: Option<(Point<Pixels>, Entity<PopupMenu>, Subscription)>,
    pending_middle_drag: Option<(Point<Pixels>, Arc<dyn PanelView>, MouseButton)>,
    /// Recorded at paint: mouse events carry no element bounds, unlike DragMoveEvent.
    content_bounds: Rc<Cell<Bounds<Pixels>>>,
    watch: Watch,
}

impl Panel for TabPanel {
    fn panel_name(&self) -> &'static str {
        "TabPanel"
    }

    fn title(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.active_panel(cx)
            .map(|panel| panel.title(window, cx))
            .unwrap_or(rox_i18n::t!("dock-empty-tab").into_any_element())
    }

    fn closable(&self, cx: &App) -> bool {
        self.active_panel(cx)
            .map(|panel| self.can_close_panel(&panel, cx))
            .unwrap_or(false)
    }

    fn zoomable(&self, cx: &App) -> Option<PanelControl> {
        self.active_panel(cx).and_then(|panel| panel.zoomable(cx))
    }

    fn visible(&self, cx: &App) -> bool {
        self.visible_panels(cx).next().is_some()
    }

    fn min_size(&self, cx: &App) -> Size<Pixels> {
        self.visible_panels(cx)
            .fold(gpui::size(px(0.), px(0.)), |acc, panel| {
                let min = panel.min_size(cx);
                gpui::size(acc.width.max(min.width), acc.height.max(min.height))
            })
    }

    fn max_size(&self, cx: &App) -> Size<Pixels> {
        let mut any = false;
        let max = self
            .visible_panels(cx)
            .fold(gpui::size(px(0.), px(0.)), |acc, panel| {
                any = true;
                let m = panel.max_size(cx);
                gpui::size(acc.width.max(m.width), acc.height.max(m.height))
            });
        if any {
            max
        } else {
            gpui::size(Pixels::MAX, Pixels::MAX)
        }
    }

    fn dropdown_menu(
        &mut self,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        if let Some(panel) = self.active_panel(cx) {
            panel.dropdown_menu(menu, window, cx)
        } else {
            menu
        }
    }

    fn toolbar_buttons(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Vec<Button>> {
        self.active_panel(cx)
            .and_then(|panel| panel.toolbar_buttons(window, cx))
    }

    fn dump(&self, cx: &App) -> PanelState {
        let mut state = PanelState::new(self);
        // Set up front: an empty tab panel left on the `Panel(Null)` default restores as
        // InvalidPanel.
        state.info = PanelInfo::tabs(self.active_ix);
        for panel in self.panels.iter() {
            state.add_child(panel.dump(cx));
        }
        state
    }

    fn inner_padding(&self, cx: &App) -> bool {
        self.active_panel(cx)
            .map_or(true, |panel| panel.inner_padding(cx))
    }
}

impl TabPanel {
    pub fn new(
        stack_panel: Option<WeakEntity<StackPanel>>,
        dock_area: WeakEntity<DockArea>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            dock_area,
            stack_panel,
            panels: Vec::new(),
            active_ix: 0,
            tab_bar_scroll_handle: ScrollHandle::new(),
            will_split_placement: None,
            zoomed: false,
            collapsed: false,
            closable: true,
            in_tiles: false,
            context_menu: None,
            pending_middle_drag: None,
            content_bounds: Rc::new(Cell::new(Bounds::default())),
            watch: Watch::default(),
        }
    }

    pub(super) fn set_in_tiles(&mut self, in_tiles: bool) {
        self.in_tiles = in_tiles;
    }

    pub(super) fn set_parent(&mut self, view: WeakEntity<StackPanel>) {
        self.stack_panel = Some(view);
    }

    pub fn active_panel(&self, cx: &App) -> Option<Arc<dyn PanelView>> {
        let panel = self.panels.get(self.active_ix);

        if let Some(panel) = panel {
            if panel.visible(cx) {
                Some(panel.clone())
            } else {
                self.visible_panels(cx).next()
            }
        } else {
            None
        }
    }

    pub fn content_bounds(&self) -> Bounds<Pixels> {
        self.content_bounds.get()
    }

    pub fn focus_panel(
        &mut self,
        panel: &Arc<dyn PanelView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(ix) = self.panels.iter().position(|p| p == panel) else {
            return false;
        };

        self.set_active_ix(ix, window, cx);
        panel.focus_handle(cx).focus(window);
        true
    }

    fn set_active_ix(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if ix == self.active_ix {
            return;
        }

        let last_active_ix = self.active_ix;

        self.active_ix = ix;
        self.tab_bar_scroll_handle.scroll_to_item(ix);
        self.focus_active_panel(window, cx);

        cx.spawn_in(window, async move |view, cx| {
            _ = cx.update(|window, cx| {
                _ = view.update(cx, |view, cx| {
                    if let Some(last_active) = view.panels.get(last_active_ix) {
                        last_active.set_active(false, window, cx);
                    }
                    if let Some(active) = view.panels.get(view.active_ix) {
                        active.set_active(true, window, cx);
                    }
                });
            });
        })
        .detach();

        cx.emit(PanelEvent::LayoutChanged);
        cx.notify();
    }

    pub fn add_panel(
        &mut self,
        panel: Arc<dyn PanelView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.add_panel_with_active(panel, true, window, cx);
    }

    fn add_panel_with_active(
        &mut self,
        panel: Arc<dyn PanelView>,
        active: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        assert_ne!(
            panel.panel_name(cx),
            "StackPanel",
            "can not allows add `StackPanel` to `TabPanel`"
        );

        if self
            .panels
            .iter()
            .any(|p| p.view().entity_id() == panel.view().entity_id())
        {
            return;
        }

        panel.on_added_to(cx.entity().downgrade(), window, cx);
        self.panels.push(panel);

        if active {
            self.set_active_ix(self.panels.len() - 1, window, cx);
        }
        cx.emit(PanelEvent::LayoutChanged);
        cx.notify();
    }

    pub fn add_panel_at(
        &mut self,
        panel: Arc<dyn PanelView>,
        placement: Placement,
        size: Option<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |view, cx| {
            cx.update(|window, cx| {
                view.update(cx, |view, cx| {
                    view.will_split_placement = Some(placement);
                    view.split_panel(panel, placement, size, window, cx)
                })
                .ok()
            })
            .ok()
        })
        .detach();
        cx.emit(PanelEvent::LayoutChanged);
        cx.notify();
    }

    pub fn insert_panel_at(
        &mut self,
        panel: Arc<dyn PanelView>,
        ix: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .panels
            .iter()
            .any(|p| p.view().entity_id() == panel.view().entity_id())
        {
            return;
        }

        panel.on_added_to(cx.entity().downgrade(), window, cx);
        self.panels.insert(ix, panel);
        self.set_active_ix(ix, window, cx);
        cx.emit(PanelEvent::LayoutChanged);
        cx.notify();
    }

    /// Looser than upstream, which refused a section's last panel: the View menu recovers an empty
    /// center.
    fn can_close_panel(&self, panel: &Arc<dyn PanelView>, cx: &App) -> bool {
        if !self.closable {
            return false;
        }

        if !crate::design_mode() {
            return false;
        }

        if self.is_locked(cx) && !self.in_tiles {
            return false;
        }

        panel.closable(cx)
    }

    pub fn move_panel(&mut self, from_ix: usize, to_ix: usize, cx: &mut Context<Self>) {
        if from_ix == to_ix || from_ix >= self.panels.len() || to_ix >= self.panels.len() {
            return;
        }
        let panel = self.panels.remove(from_ix);
        self.panels.insert(to_ix, panel);
        if self.active_ix == from_ix {
            self.active_ix = to_ix;
        } else if from_ix < self.active_ix && to_ix >= self.active_ix {
            self.active_ix -= 1;
        } else if from_ix > self.active_ix && to_ix <= self.active_ix {
            self.active_ix += 1;
        }
        cx.emit(PanelEvent::LayoutChanged);
        cx.notify();
    }

    pub fn lift_panel(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.panels.len() <= 1 {
            return;
        }
        let Some(panel) = self.panels.get(ix).cloned() else {
            return;
        };
        let Some(stack) = self.stack_panel.as_ref().and_then(|stack| stack.upgrade()) else {
            return;
        };
        let this: Arc<dyn PanelView> = Arc::new(cx.entity().clone());
        let Some(stack_ix) = stack.read(cx).index_of_panel(this) else {
            return;
        };
        let dock_area = self.dock_area.clone();
        self.detach_panel(panel.clone(), window, cx);
        let new_tabs = cx.new(|cx| Self::new(None, dock_area.clone(), window, cx));
        new_tabs.update(cx, |tabs, cx| tabs.add_panel(panel, window, cx));
        stack.update(cx, |stack, cx| {
            stack.insert_panel_after(Arc::new(new_tabs), stack_ix, None, dock_area, window, cx);
        });
        cx.emit(PanelEvent::LayoutChanged);
        cx.notify();
    }

    pub fn move_panel_out(
        &mut self,
        panel: Arc<dyn PanelView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        while_moving(|| self.remove_panel(panel, window, cx));
    }

    pub fn remove_panel(
        &mut self,
        panel: Arc<dyn PanelView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let closed = crate::closed::recording()
            .then(|| self.capture_close(&panel, cx.entity().downgrade(), window, cx))
            .flatten();
        let had_focus = !panel_moving() && panel.focus_handle(cx).contains_focused(window, cx);

        self.detach_panel(panel, window, cx);
        self.remove_self_if_empty(window, cx);

        // A closed panel can't keep the focus: the shown tab takes it, or the app takes it back.
        if had_focus {
            match self.panels.is_empty() {
                true => window.blur(),
                false => self.focus_active_panel(window, cx),
            }
        }

        // Only unzoom when this group holds the zoom, or DockArea drops another group's zoomed
        // view. The flag has to follow the event or the zoom menu label lags a click behind.
        if self.zoomed {
            self.zoomed = false;
            cx.emit(PanelEvent::ZoomOut);
        }
        cx.emit(PanelEvent::LayoutChanged);

        cx.notify();

        if let Some(closed) = closed {
            crate::closed::report(closed, cx);
        }
    }

    pub(crate) fn dock_area(&self) -> WeakEntity<DockArea> {
        self.dock_area.clone()
    }

    pub(crate) fn parent_stack(&self) -> Option<Entity<StackPanel>> {
        self.stack_panel.as_ref().and_then(|stack| stack.upgrade())
    }

    fn detach_panel(
        &mut self,
        panel: Arc<dyn PanelView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        panel.on_removed(window, cx);
        let panel_view = panel.view();
        let removed_ix = self.panels.iter().position(|p| p.view() == panel_view);
        self.panels.retain(|p| p.view() != panel_view);

        if let Some(removed_ix) = removed_ix {
            if removed_ix < self.active_ix {
                self.active_ix -= 1;
            }
        }
        if self.active_ix >= self.panels.len() {
            self.set_active_ix(self.panels.len().saturating_sub(1), window, cx)
        }
    }

    pub(crate) fn remove_self_if_empty(&self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.panels.is_empty() {
            return;
        }

        if self.keeps_place(cx) {
            return;
        }

        let tab_view = cx.entity().clone();
        if let Some(stack_panel) = self.stack_panel.as_ref() {
            _ = stack_panel.update(cx, |view, cx| {
                view.remove_panel(Arc::new(tab_view), window, cx);
            });
        }
    }

    pub(super) fn set_collapsed(
        &mut self,
        collapsed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.collapsed = collapsed;
        if let Some(panel) = self.panels.get(self.active_ix) {
            panel.set_active(!collapsed, window, cx);
        }
        cx.notify();
    }

    fn is_locked(&self, cx: &App) -> bool {
        if !crate::design_mode() {
            return true;
        }

        let Some(dock_area) = self.dock_area.upgrade() else {
            return true;
        };

        if dock_area.read(cx).is_locked() {
            return true;
        }

        if self.zoomed {
            return true;
        }

        if self.panels.iter().any(|panel| panel.locked(cx)) {
            return true;
        }

        self.stack_panel.is_none()
    }

    pub(crate) fn is_last_panel(&self, cx: &App) -> bool {
        if let Some(parent) = &self.stack_panel {
            if let Some(stack_panel) = parent.upgrade() {
                if !stack_panel.read(cx).is_last_panel(cx) {
                    return false;
                }
            }
        }

        self.panels.len() <= 1
    }

    pub fn keeps_place(&self, cx: &App) -> bool {
        self.empty_in_nested_area(cx) && self.is_last_panel(cx)
    }

    pub(crate) fn empty_in_nested_area(&self, cx: &App) -> bool {
        self.panels.is_empty() && self.in_nested_area(cx)
    }

    pub(crate) fn in_nested_area(&self, cx: &App) -> bool {
        crate::is_nested_area(self.dock_area.entity_id(), cx)
    }

    /// The raw count: a visibility filter reads every panel entity, and a panel asking from its own
    /// render would deadlock on itself.
    pub fn panels_count(&self) -> usize {
        self.panels.len()
    }

    pub fn panels(&self) -> &[Arc<dyn PanelView>] {
        &self.panels
    }

    pub fn active_index(&self) -> usize {
        self.active_ix
    }

    fn visible_panels<'a>(&'a self, cx: &'a App) -> impl Iterator<Item = Arc<dyn PanelView>> + 'a {
        self.panels.iter().filter_map(|panel| {
            if panel.visible(cx) {
                Some(panel.clone())
            } else {
                None
            }
        })
    }

    fn draggable(&self, cx: &App) -> bool {
        let nested = self
            .dock_area
            .upgrade()
            .is_some_and(|dock| dock.read(cx).is_nested());

        !self.is_locked(cx) && (nested || !self.is_last_panel(cx))
    }

    fn droppable(&self, cx: &App) -> bool {
        !self.is_locked(cx)
    }

    pub fn open_panel_menu(
        &mut self,
        panel: Arc<dyn PanelView>,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let view = cx.entity().clone();
        let zoomed = self.zoomed;
        let zoomable = self.zoomable(cx).map_or(false, |v| v.menu_visible());

        let focus_handle = self.focus_handle(cx);

        let menu = PopupMenu::build(window, cx, move |menu, window, cx| {
            panel
                .dropdown_menu(menu.action_context(focus_handle), window, cx)
                .separator()
                .item(
                    PopupMenuItem::new(if zoomed {
                        rox_i18n::t!("dock-zoom-out")
                    } else {
                        rox_i18n::t!("dock-zoom-in")
                    })
                    .disabled(!zoomable)
                    // Set only so the row shows its chord: a menu item with a handler ignores the
                    // action on click.
                    .action(Box::new(ToggleZoom))
                    .on_click({
                        let view = view.clone();
                        move |_, window, cx| {
                            view.update(cx, |this, cx| {
                                this.on_action_toggle_zoom(&ToggleZoom, window, cx)
                            });
                        }
                    }),
                )
        });

        menu.focus_handle(cx).focus(window);
        let subscription = cx.subscribe(&menu, |this, _, _: &DismissEvent, cx| {
            this.context_menu = None;
            cx.notify();
        });
        self.context_menu = Some((position, menu, subscription));
        cx.notify();
    }

    /// Offers `panel`'s menu for a right press, so a menu inside the panel that takes the press
    /// opens instead of it.
    pub fn offer_panel_menu(
        tabs: WeakEntity<TabPanel>,
        panel: Arc<dyn PanelView>,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        gpui_component::menu::offer_menu(window, cx, move |window, cx| {
            tabs.update(cx, |tabs, cx| {
                tabs.open_panel_menu(panel, position, window, cx)
            })
            .is_ok()
        });
    }

    fn dismiss_context_menu(
        &mut self,
        _: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.context_menu.take().is_some() {
            window.focus(&self.focus_handle(cx));
            cx.notify();
        }
    }

    fn render_toolbar(
        &mut self,
        state: &TabState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        if self.collapsed {
            return div();
        }

        let zoomed = self.zoomed;
        let view = cx.entity().clone();
        let zoomable_toolbar_visible = state.zoomable.map_or(false, |v| v.toolbar_visible());

        h_flex()
            .gap_1()
            .occlude()
            .capture_any_mouse_down(cx.listener(|this, _, window, cx| {
                this.note_press(true, window, cx);
            }))
            .when_some(self.toolbar_buttons(window, cx), |this, buttons| {
                this.children(
                    buttons
                        .into_iter()
                        .map(|btn| btn.xsmall().ghost().tab_stop(false)),
                )
            })
            .map(|this| {
                let value = if zoomed {
                    Some((
                        "zoom-out",
                        IconName::Minimize,
                        rox_i18n::t!("dock-zoom-out"),
                    ))
                } else if zoomable_toolbar_visible {
                    Some(("zoom-in", IconName::Maximize, rox_i18n::t!("dock-zoom-in")))
                } else {
                    None
                };

                if let Some((id, icon, tooltip)) = value {
                    this.child(
                        Button::new(id)
                            .icon(icon)
                            .xsmall()
                            .ghost()
                            .tab_stop(false)
                            .tooltip_with_action(tooltip, &ToggleZoom, None)
                            .when(zoomed, |this| this.selected(true))
                            .on_click(cx.listener(|view, _, window, cx| {
                                view.on_action_toggle_zoom(&ToggleZoom, window, cx)
                            })),
                    )
                } else {
                    this
                }
            })
            .child(
                Button::new("menu")
                    .icon(IconName::Ellipsis)
                    .xsmall()
                    .ghost()
                    .tab_stop(false)
                    .dropdown_menu({
                        let zoomable = state.zoomable.map_or(false, |v| v.menu_visible());

                        move |menu, window, cx| {
                            view.update(cx, |this, cx| {
                                let focus_handle = this.focus_handle(cx);
                                this.dropdown_menu(menu.action_context(focus_handle), window, cx)
                                    .separator()
                                    .menu_with_disabled(
                                        if zoomed {
                                            rox_i18n::t!("dock-zoom-out")
                                        } else {
                                            rox_i18n::t!("dock-zoom-in")
                                        },
                                        Box::new(ToggleZoom),
                                        !zoomable,
                                    )
                            })
                        }
                    })
                    .anchor(Corner::TopRight),
            )
    }

    fn render_dock_toggle_button(
        &self,
        placement: DockPlacement,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Button> {
        if self.zoomed {
            return None;
        }

        let dock_area = self.dock_area.upgrade()?.read(cx);
        if !dock_area.toggle_button_visible {
            return None;
        }
        if !dock_area.is_dock_collapsible(placement, cx) {
            return None;
        }

        let view_entity_id = cx.entity().entity_id();
        let toggle_button_panels = dock_area.toggle_button_panels;

        if !match placement {
            DockPlacement::Left => {
                dock_area.left_dock.is_some() && toggle_button_panels.left == Some(view_entity_id)
            }
            DockPlacement::Right => {
                dock_area.right_dock.is_some() && toggle_button_panels.right == Some(view_entity_id)
            }
            DockPlacement::Bottom => {
                dock_area.bottom_dock.is_some()
                    && toggle_button_panels.bottom == Some(view_entity_id)
            }
            DockPlacement::Center => unreachable!(),
        } {
            return None;
        }

        let is_open = dock_area.is_dock_open(placement, cx);

        let icon = match placement {
            DockPlacement::Left => {
                if is_open {
                    IconName::PanelLeft
                } else {
                    IconName::PanelLeftOpen
                }
            }
            DockPlacement::Right => {
                if is_open {
                    IconName::PanelRight
                } else {
                    IconName::PanelRightOpen
                }
            }
            DockPlacement::Bottom => {
                if is_open {
                    IconName::PanelBottom
                } else {
                    IconName::PanelBottomOpen
                }
            }
            DockPlacement::Center => unreachable!(),
        };

        Some(
            Button::new(SharedString::from(format!("toggle-dock:{:?}", placement)))
                .icon(icon)
                .xsmall()
                .ghost()
                .tab_stop(false)
                .tooltip(match is_open {
                    true => rox_i18n::t!("dock-collapse"),
                    false => rox_i18n::t!("dock-expand"),
                })
                .on_click(cx.listener({
                    let dock_area = self.dock_area.clone();
                    move |_, _, window, cx| {
                        _ = dock_area.update(cx, |dock_area, cx| {
                            dock_area.toggle_dock(placement, window, cx);
                        });
                    }
                })),
        )
    }

    fn render_title_bar(
        &mut self,
        state: &TabState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let view = cx.entity().clone();

        let Some(dock_area) = self.dock_area.upgrade() else {
            return div().into_any_element();
        };

        if self.keeps_place(cx) {
            return div().into_any_element();
        }

        let left_dock_button = self.render_dock_toggle_button(DockPlacement::Left, window, cx);
        let bottom_dock_button = self.render_dock_toggle_button(DockPlacement::Bottom, window, cx);
        let right_dock_button = self.render_dock_toggle_button(DockPlacement::Right, window, cx);
        let has_extend_dock_button = left_dock_button.is_some() || bottom_dock_button.is_some();

        let is_bottom_dock = bottom_dock_button.is_some();

        let panel_style = dock_area.read(cx).panel_style;
        let visible_panels = self.visible_panels(cx).collect::<Vec<_>>();

        if visible_panels.len() == 1 && panel_style == PanelStyle::default() {
            let panel = visible_panels.get(0).unwrap();

            if !panel.visible(cx) {
                return div().into_any_element();
            }

            if !has_extend_dock_button && right_dock_button.is_none() {
                return div().into_any_element();
            }

            let title_suffix = panel.title_suffix(window, cx);
            let title_style = panel.title_style(cx);

            return h_flex()
                .justify_between()
                .line_height(rems(1.0))
                .h(px(30.))
                .py_2()
                .pl_3()
                .pr_2()
                .when(left_dock_button.is_some(), |this| this.pl_2())
                .when(right_dock_button.is_some(), |this| this.pr_2())
                .when_some(title_style, |this, theme| {
                    this.bg(theme.background).text_color(theme.foreground)
                })
                .when(has_extend_dock_button, |this| {
                    this.child(
                        h_flex()
                            .flex_shrink_0()
                            .mr_1()
                            .gap_1()
                            .children(left_dock_button)
                            .children(bottom_dock_button),
                    )
                })
                .child(
                    div()
                        .id("tab")
                        .flex_1()
                        .min_w_16()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .child(panel.title(window, cx))
                        .when(state.draggable, |this| {
                            this.on_drag(
                                DragPanel {
                                    panel: panel.clone(),
                                    tab_panel: view,
                                },
                                |drag, _, _, cx| {
                                    cx.stop_propagation();
                                    cx.new(|_| drag.clone())
                                },
                            )
                        })
                        .when(state.droppable, |this| {
                            this.drag_over::<DragPanel>(|this, _, _, cx| {
                                this.bg(cx.theme().drop_target)
                            })
                            .on_drop(cx.listener(
                                move |this, drag: &DragPanel, window, cx| {
                                    this.will_split_placement = None;
                                    this.on_drop(drag, None, true, window, cx)
                                },
                            ))
                        })
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener({
                                let panel = panel.clone();
                                move |this, event: &MouseDownEvent, window, cx| {
                                    this.open_panel_menu(panel.clone(), event.position, window, cx);
                                }
                            }),
                        )
                        .when(state.droppable, |this| {
                            this.on_mouse_down(
                                MouseButton::Middle,
                                cx.listener({
                                    let panel = panel.clone();
                                    move |this, event: &MouseDownEvent, _, cx| {
                                        cx.stop_propagation();
                                        this.arm_move(
                                            event.position,
                                            panel.clone(),
                                            MouseButton::Middle,
                                            cx,
                                        );
                                    }
                                }),
                            )
                            .when(!state.draggable, |this| {
                                this.on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener({
                                        let panel = panel.clone();
                                        move |this, event: &MouseDownEvent, _, cx| {
                                            if !event.modifiers.alt {
                                                return;
                                            }
                                            this.arm_move(
                                                event.position,
                                                panel.clone(),
                                                MouseButton::Left,
                                                cx,
                                            );
                                        }
                                    }),
                                )
                            })
                        }),
                )
                .children(title_suffix)
                .children(right_dock_button)
                .into_any_element();
        }

        let tabs_count = self.panels.len();

        TabBar::new("tab-bar")
            .tab_item_top_offset(-px(1.))
            .track_scroll(&self.tab_bar_scroll_handle)
            .when(has_extend_dock_button, |this| {
                this.prefix(
                    h_flex()
                        .items_center()
                        .top_0()
                        .right(-px(1.))
                        .border_r_1()
                        .border_b_1()
                        .h_full()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().tab_bar)
                        .px_2()
                        .children(left_dock_button)
                        .children(bottom_dock_button),
                )
            })
            .children(self.panels.iter().enumerate().filter_map(|(ix, panel)| {
                let mut active = state.active_panel.as_ref() == Some(panel);
                let droppable = self.collapsed;

                if !panel.visible(cx) {
                    return None;
                }

                if self.collapsed {
                    active = false;
                }

                Some(
                    Tab::default()
                        .when(!has_extend_dock_button && ix == 0, |this| {
                            this.right(px(1.))
                        })
                        .map(|this| {
                            if let Some(tab_name) = panel.tab_name(cx) {
                                this.child(tab_name)
                            } else {
                                this.child(panel.title(window, cx))
                            }
                        })
                        .selected(active)
                        .on_mouse_down(
                            MouseButton::Middle,
                            cx.listener({
                                let panel = panel.clone();
                                move |this, event: &MouseDownEvent, _, cx| {
                                    cx.stop_propagation();
                                    this.arm_move(
                                        event.position,
                                        panel.clone(),
                                        MouseButton::Middle,
                                        cx,
                                    );
                                }
                            }),
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener({
                                let panel = panel.clone();
                                let is_collapsed = self.collapsed;
                                let is_draggable = state.draggable;
                                let dock_area = self.dock_area.clone();
                                move |view, event: &MouseDownEvent, window, cx| {
                                    if event.modifiers.alt && (is_collapsed || !is_draggable) {
                                        view.arm_move(
                                            event.position,
                                            panel.clone(),
                                            MouseButton::Left,
                                            cx,
                                        );
                                        return;
                                    }
                                    view.set_active_ix(ix, window, cx);
                                    if is_bottom_dock && is_collapsed {
                                        _ = dock_area.update(cx, |dock_area, cx| {
                                            dock_area.toggle_dock(
                                                DockPlacement::Bottom,
                                                window,
                                                cx,
                                            );
                                        });
                                    }
                                }
                            }),
                        )
                        .on_mouse_up(
                            MouseButton::Middle,
                            cx.listener({
                                let panel = panel.clone();
                                move |this, _: &MouseUpEvent, window, cx| {
                                    let Some((_, pending, button)) =
                                        this.pending_middle_drag.take()
                                    else {
                                        return;
                                    };

                                    if button != MouseButton::Middle {
                                        return;
                                    }
                                    if pending.view() != panel.view() {
                                        return;
                                    }
                                    if this.can_close_panel(&panel, cx) {
                                        this.remove_panel(panel.clone(), window, cx);
                                    }
                                }
                            }),
                        )
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener({
                                let panel = panel.clone();
                                move |this, event: &MouseDownEvent, window, cx| {
                                    this.open_panel_menu(panel.clone(), event.position, window, cx);
                                }
                            }),
                        )
                        .when(!droppable, |this| {
                            this.when(state.draggable, |this| {
                                this.on_drag(
                                    DragPanel::new(panel.clone(), view.clone()),
                                    |drag, _, _, cx| {
                                        cx.stop_propagation();
                                        cx.new(|_| drag.clone())
                                    },
                                )
                            })
                            .when(state.droppable, |this| {
                                this.drag_over::<DragPanel>(|this, _, _, cx| {
                                    this.rounded_l_none()
                                        .border_l_2()
                                        .border_r_0()
                                        .border_color(cx.theme().drag_border)
                                })
                                .on_drop(cx.listener(
                                    move |this, drag: &DragPanel, window, cx| {
                                        this.will_split_placement = None;
                                        this.on_drop(drag, Some(ix), true, window, cx)
                                    },
                                ))
                            })
                        }),
                )
            }))
            .last_empty_space(
                div()
                    .id("tab-bar-empty-space")
                    .h_full()
                    .flex_grow()
                    .min_w_16()
                    .when(state.droppable, |this| {
                        this.drag_over::<DragPanel>(|this, _, _, cx| {
                            this.bg(cx.theme().drop_target)
                        })
                        .on_drop(cx.listener(
                            move |this, drag: &DragPanel, window, cx| {
                                this.will_split_placement = None;

                                let ix = if drag.tab_panel == view {
                                    Some(tabs_count - 1)
                                } else {
                                    None
                                };

                                this.on_drop(drag, ix, false, window, cx)
                            },
                        ))
                    }),
            )
            .when(!self.collapsed, |this| {
                this.suffix(
                    h_flex()
                        .items_center()
                        .top_0()
                        .right_0()
                        .border_l_1()
                        .border_b_1()
                        .h_full()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().tab_bar)
                        .px_2()
                        .gap_1()
                        .children(
                            self.active_panel(cx)
                                .and_then(|panel| panel.title_suffix(window, cx)),
                        )
                        .child(self.render_toolbar(state, window, cx))
                        .when_some(right_dock_button, |this, btn| this.child(btn)),
                )
            })
            .into_any_element()
    }

    fn render_active_panel(
        &self,
        state: &TabState,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        if self.collapsed {
            return Empty {}.into_any_element();
        }

        let Some(active_panel) = state.active_panel.as_ref() else {
            if self.keeps_place(cx) {
                return self.render_kept_place(state, cx);
            }
            return Empty {}.into_any_element();
        };

        let is_render_in_tabs = self.panels.len() > 1 && self.inner_padding(cx);

        let droppable = state.droppable && !crate::hosts_docks(active_panel.view().entity_id(), cx);

        let middle_target = DockArea::middle_drag_holder(cx).and_then(|dock| {
            let dock = dock.read(cx);
            let drag = dock.middle_drag.as_ref()?;
            if dock.edge_placement(drag.position).is_some() {
                return None;
            }
            let bounds = self.content_bounds.get();
            bounds
                .contains(&drag.position)
                .then(|| Self::placement_for(drag.position, bounds))
        });
        let preview_placement = middle_target.unwrap_or(self.will_split_placement);

        v_flex()
            .id("active-panel")
            .group("")
            .flex_1()
            .child({
                let content_bounds = self.content_bounds.clone();
                canvas(
                    move |bounds, _, _| content_bounds.set(bounds),
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full()
            })
            .on_mouse_down(MouseButton::Right, {
                let (tabs, panel) = (cx.entity().downgrade(), active_panel.clone());
                move |event: &MouseDownEvent, window, cx| {
                    Self::offer_panel_menu(tabs.clone(), panel.clone(), event.position, window, cx);
                }
            })
            .when(is_render_in_tabs, |this| this.pt_2())
            .child(
                div()
                    .id("tab-content")
                    .overflow_y_scroll()
                    .overflow_x_hidden()
                    .flex_1()
                    .child(
                        active_panel
                            .view()
                            .cached(StyleRefinement::default().absolute().size_full()),
                    ),
            )
            .when(droppable, |this| {
                this.on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(|this, event: &MouseDownEvent, _, cx| {
                        // Bubble runs innermost first, so an outer group holding this one stays put.
                        cx.stop_propagation();
                        if let Some(panel) = this.active_panel(cx) {
                            this.arm_move(event.position, panel, MouseButton::Middle, cx);
                        }
                    }),
                )
                // Capture phase: panel content must not react to a grab, and without the down event
                // no click fires on release.
                .capture_any_mouse_down({
                    let this = cx.entity().downgrade();
                    move |event: &MouseDownEvent, _, cx| {
                        if event.button != MouseButton::Left || !event.modifiers.alt {
                            return;
                        }
                        let Some(this) = this.upgrade() else {
                            return;
                        };
                        let Some(panel) = this.read(cx).active_panel(cx) else {
                            return;
                        };

                        // Capture runs outermost first: a grid inside this panel takes its own grab.
                        if crate::nested_area_at(panel.view().entity_id(), event.position, cx) {
                            return;
                        }

                        cx.stop_propagation();
                        this.update(cx, |this, cx| {
                            this.arm_move(event.position, panel, MouseButton::Left, cx)
                        });
                    }
                })
            })
            .when(droppable, |this| {
                this.on_drag_move(cx.listener(Self::on_panel_drag_move))
                    .on_mouse_up(MouseButton::Middle, cx.listener(Self::on_move_release))
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::on_move_release))
                    .on_drop(cx.listener(|this, drag: &DragPanel, window, cx| {
                        this.on_drop(drag, None, true, window, cx)
                    }))
                    .child(
                        div()
                            .invisible()
                            .absolute()
                            .bg(cx.theme().drop_target)
                            .map(|this| match preview_placement {
                                Some(placement) => {
                                    let size = relative(0.5);
                                    match placement {
                                        Placement::Left => this.left_0().top_0().bottom_0().w(size),
                                        Placement::Right => {
                                            this.right_0().top_0().bottom_0().w(size)
                                        }
                                        Placement::Top => this.top_0().left_0().right_0().h(size),
                                        Placement::Bottom => {
                                            this.bottom_0().left_0().right_0().h(size)
                                        }
                                    }
                                }
                                None => this.top_0().left_0().size_full(),
                            })
                            .group_drag_over::<DragPanel>("", |this| this.visible())
                            .when(middle_target.is_some(), |this| this.visible()),
                    )
            })
            .into_any_element()
    }

    fn render_kept_place(&self, state: &TabState, cx: &mut Context<Self>) -> gpui::AnyElement {
        let middle_over = DockArea::middle_drag_holder(cx).is_some_and(|dock| {
            let dock = dock.read(cx);
            dock.middle_drag.as_ref().is_some_and(|drag| {
                dock.edge_placement(drag.position).is_none()
                    && self.content_bounds.get().contains(&drag.position)
            })
        });
        let content_bounds = self.content_bounds.clone();

        // drag_over, not the body's group_drag_over: a cached group repaints on the hover change it
        // reports.
        v_flex()
            .id("active-panel")
            .flex_1()
            .child(
                canvas(
                    move |bounds, _, _| content_bounds.set(bounds),
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .when(state.droppable, |this| {
                this.on_mouse_up(MouseButton::Middle, cx.listener(Self::on_move_release))
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::on_move_release))
                    .drag_over::<DragPanel>(|this, _, _, cx| this.bg(cx.theme().drop_target))
                    .on_drop(cx.listener(|this, drag: &DragPanel, window, cx| {
                        this.on_drop(drag, None, true, window, cx)
                    }))
                    .when(middle_over, |this| this.bg(cx.theme().drop_target))
            })
            .into_any_element()
    }

    fn placement_for(position: Point<Pixels>, bounds: Bounds<Pixels>) -> Option<Placement> {
        if bounds.size.width <= px(0.) || bounds.size.height <= px(0.) {
            return None;
        }
        if !bounds.contains(&position) {
            return None;
        }
        let x = position.x - bounds.left();
        let y = position.y - bounds.top();
        let fx = x / bounds.size.width;
        let fy = y / bounds.size.height;

        let quarter = bounds.size.height * 0.25;
        let band = if quarter < px(64.) { quarter } else { px(64.) };
        if y < band {
            return Some(Placement::Top);
        }
        if bounds.size.height - y < band {
            return Some(Placement::Bottom);
        }

        if (0.35..0.65).contains(&fx) && (0.35..0.65).contains(&fy) {
            return None;
        }
        Some(if fx < 0.5 {
            Placement::Left
        } else {
            Placement::Right
        })
    }

    fn on_panel_drag_move(
        &mut self,
        drag: &DragMoveEvent<DragPanel>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let new_placement = Self::placement_for(drag.event.position, drag.bounds);
        if self.will_split_placement != new_placement {
            self.will_split_placement = new_placement;
            cx.notify();
        }
    }

    fn arm_move(
        &mut self,
        at: Point<Pixels>,
        panel: Arc<dyn PanelView>,
        button: MouseButton,
        cx: &mut Context<Self>,
    ) {
        self.pending_middle_drag = Some((at, panel, button));
        cx.notify();
    }

    fn disarm_move(&mut self, cx: &mut Context<Self>) {
        if self.pending_middle_drag.take().is_some() {
            cx.notify();
        }
    }

    fn armed_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some((start, _, button)) = self.pending_middle_drag.as_ref() else {
            return;
        };
        if event.pressed_button != Some(*button) {
            self.disarm_move(cx);
            return;
        }
        if (event.position - *start).magnitude() <= MIDDLE_DRAG_THRESHOLD {
            return;
        }

        if self.is_locked(cx) {
            self.disarm_move(cx);
            return;
        }
        let Some(dock) = self.dock_area.upgrade() else {
            return;
        };
        let Some((_, panel, button)) = self.pending_middle_drag.take() else {
            return;
        };
        let tabs = cx.entity();
        let chip = cx.new(|_| DragPanel::new(panel.clone(), tabs.clone()));
        let drag = MiddleDrag {
            panel,
            source: tabs.downgrade(),
            chip,
            position: event.position,
            button,
        };
        dock.update(cx, |dock, cx| dock.start_middle_drag(drag, cx));
        window.refresh();
    }

    fn on_move_release(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pending_middle_drag = None;

        let Some(dock) = DockArea::middle_drag_holder(cx) else {
            return;
        };
        let Some(drag) = dock.update(cx, |dock, _| {
            if dock.middle_drag.as_ref().map(|drag| drag.button) != Some(event.button) {
                return None;
            }
            dock.middle_drag.take()
        }) else {
            return;
        };
        cx.stop_propagation();
        self.on_middle_drop(drag, event.position, window, cx);
    }

    fn on_middle_drop(
        &mut self,
        drag: MiddleDrag,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(source) = drag.source.upgrade() else {
            return;
        };
        self.will_split_placement = Self::placement_for(position, self.content_bounds.get());
        let drag = DragPanel::new(drag.panel, source);
        self.on_drop(&drag, None, true, window, cx);
    }

    fn on_drop(
        &mut self,
        drag: &DragPanel,
        ix: Option<usize>,
        active: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let panel = drag.panel.clone();
        let is_same_tab = drag.tab_panel == cx.entity();

        // A panel dropped into a group inside itself is held only by itself, and leaves the layout.
        let host = self
            .dock_area
            .upgrade()
            .and_then(|area| area.read(cx).nested);
        if crate::lives_inside(panel.view().entity_id(), host, cx) {
            return;
        }

        if is_same_tab
            && ix.is_none()
            && (self.will_split_placement.is_none() || self.panels.len() == 1)
        {
            return;
        }

        if self.panels.is_empty() {
            self.will_split_placement = None;
        }

        // Split from remove_panel, or gpui panics: TabPanel is already being updated. `ix` predates
        // the detach shifting the vec, so capture the panel's index first.
        let same_tab_from_ix = if is_same_tab {
            let panel_view = panel.view();
            self.panels.iter().position(|p| p.view() == panel_view)
        } else {
            None
        };
        if is_same_tab {
            self.detach_panel(panel.clone(), window, cx);
        } else {
            let _ = drag.tab_panel.update(cx, |view, cx| {
                view.detach_panel(panel.clone(), window, cx);
                view.remove_self_if_empty(window, cx);

                cx.emit(PanelEvent::LayoutChanged);
                cx.notify();
            });
        }

        if let Some(placement) = self.will_split_placement {
            self.split_panel(panel.clone(), placement, None, window, cx);
            panel.focus_handle(cx).focus(window);
        } else if let Some(mut ix) = ix {
            if same_tab_from_ix.is_some_and(|from_ix| from_ix < ix) {
                ix -= 1;
            }
            self.insert_panel_at(panel, ix, window, cx);

            self.focus_active_panel(window, cx);
        } else {
            self.add_panel_with_active(panel, active, window, cx);

            self.focus_active_panel(window, cx);
        }

        self.remove_self_if_empty(window, cx);
        cx.emit(PanelEvent::LayoutChanged);
    }

    fn split_panel(
        &self,
        panel: Arc<dyn PanelView>,
        placement: Placement,
        size: Option<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dock_area = self.dock_area.clone();

        let new_tab_panel = cx.new(|cx| Self::new(None, dock_area.clone(), window, cx));
        new_tab_panel.update(cx, |view, cx| {
            view.add_panel(panel, window, cx);
        });

        let stack_panel = match self.stack_panel.as_ref().and_then(|panel| panel.upgrade()) {
            Some(panel) => panel,
            None => return,
        };

        let parent_axis = stack_panel.read(cx).axis;

        let ix = stack_panel
            .read(cx)
            .index_of_panel(Arc::new(cx.entity().clone()))
            .unwrap_or_default();

        if parent_axis.is_vertical() && placement.is_vertical() {
            stack_panel.update(cx, |view, cx| {
                view.insert_panel_at(
                    Arc::new(new_tab_panel),
                    ix,
                    placement,
                    size,
                    dock_area.clone(),
                    window,
                    cx,
                );
            });
        } else if parent_axis.is_horizontal() && placement.is_horizontal() {
            stack_panel.update(cx, |view, cx| {
                view.insert_panel_at(
                    Arc::new(new_tab_panel),
                    ix,
                    placement,
                    size,
                    dock_area.clone(),
                    window,
                    cx,
                );
            });
        } else {
            let tab_panel = cx.entity().clone();

            let new_stack_panel = if stack_panel.read(cx).panels_len() <= 1 {
                stack_panel.update(cx, |view, cx| {
                    view.remove_all_panels(window, cx);
                    view.set_axis(placement.axis(), window, cx);
                });
                stack_panel.clone()
            } else {
                cx.new(|cx| {
                    let mut panel = StackPanel::new(placement.axis(), window, cx);
                    panel.parent = Some(stack_panel.downgrade());
                    panel
                })
            };

            new_stack_panel.update(cx, |view, cx| match placement {
                Placement::Left | Placement::Top => {
                    view.add_panel(Arc::new(new_tab_panel), size, dock_area.clone(), window, cx);
                    view.add_panel(
                        Arc::new(tab_panel.clone()),
                        None,
                        dock_area.clone(),
                        window,
                        cx,
                    );
                }
                Placement::Right | Placement::Bottom => {
                    view.add_panel(
                        Arc::new(tab_panel.clone()),
                        None,
                        dock_area.clone(),
                        window,
                        cx,
                    );
                    view.add_panel(Arc::new(new_tab_panel), size, dock_area.clone(), window, cx);
                }
            });

            if stack_panel != new_stack_panel {
                stack_panel.update(cx, |view, cx| {
                    view.replace_panel(
                        Arc::new(tab_panel.clone()),
                        new_stack_panel.clone(),
                        window,
                        cx,
                    );
                });
            }

            cx.spawn_in(window, async move |_, cx| {
                cx.update(|window, cx| {
                    tab_panel.update(cx, |view, cx| view.remove_self_if_empty(window, cx))
                })
            })
            .detach()
        }

        cx.emit(PanelEvent::LayoutChanged);
    }

    fn focus_active_panel(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(active_panel) = self.active_panel(cx) {
            active_panel.focus_handle(cx).focus(window);
        }
    }

    /// Buttons refuse focus on press, so a press on the chrome focuses the shown panel here.
    fn note_press(&mut self, chrome: bool, window: &mut Window, cx: &mut Context<Self>) {
        if crate::focus_visible() {
            crate::set_focus_visible(false);
            cx.refresh_windows();
        }

        let weak = cx.entity().downgrade();
        _ = self
            .dock_area
            .update(cx, |dock, _| dock.active_tab_panel = Some(weak));

        if chrome {
            self.focus_active_panel(window, cx);
        }
    }

    pub(crate) fn toggle_zoom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.on_action_toggle_zoom(&ToggleZoom, window, cx);
    }

    pub(crate) fn zoom_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.zoomed {
            self.on_action_toggle_zoom(&ToggleZoom, window, cx);
        }
    }

    fn on_action_toggle_zoom(
        &mut self,
        _: &ToggleZoom,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.zoomable(cx).is_none() {
            return;
        }

        if !self.zoomed {
            cx.emit(PanelEvent::ZoomIn)
        } else {
            cx.emit(PanelEvent::ZoomOut)
        }
        self.zoomed = !self.zoomed;

        cx.spawn_in(window, {
            let zoomed = self.zoomed;
            async move |view, cx| {
                _ = cx.update(|window, cx| {
                    _ = view.update(cx, |view, cx| {
                        view.set_zoomed(zoomed, window, cx);
                    });
                });
            }
        })
        .detach();
    }

    fn cycle_tab(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        let shown: Vec<usize> = (0..self.panels.len())
            .filter(|&ix| self.panels[ix].visible(cx))
            .collect();
        if shown.len() < 2 {
            return;
        }

        let at = shown
            .iter()
            .position(|&ix| ix == self.active_ix)
            .unwrap_or(0);
        let next = (at as isize + step).rem_euclid(shown.len() as isize) as usize;
        self.set_active_ix(shown[next], window, cx);
    }

    fn on_action_next_tab(&mut self, _: &NextTab, window: &mut Window, cx: &mut Context<Self>) {
        self.cycle_tab(1, window, cx);
    }

    fn on_action_prev_tab(&mut self, _: &PrevTab, window: &mut Window, cx: &mut Context<Self>) {
        self.cycle_tab(-1, window, cx);
    }

    fn on_action_panel_settings(
        &mut self,
        _: &OpenPanelSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(panel) = self.active_panel(cx) {
            panel.open_settings(window, cx);
        }
    }

    fn on_action_close_panel(
        &mut self,
        _: &ClosePanel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.closable(cx) {
            return;
        }
        if let Some(panel) = self.active_panel(cx) {
            self.remove_panel(panel, window, cx);
        }

        if self.panels.is_empty() && self.in_tiles {
            let tab_panel = Arc::new(cx.entity());
            window.defer(cx, {
                let dock_area = self.dock_area.clone();
                move |window, cx| {
                    _ = dock_area.update(cx, |this, cx| {
                        this.remove_panel_from_all_docks(tab_panel, window, cx);
                    });
                }
            });
        }
    }

    // ToggleZoom isn't bound here: the dock's toggle_zoom_active handles the chord, and a second
    // handler double-toggles it.
    fn bind_actions(&self, cx: &mut Context<Self>) -> Div {
        v_flex().when(!self.collapsed, |this| {
            this.on_action(cx.listener(Self::on_action_close_panel))
                .on_action(cx.listener(Self::on_action_next_tab))
                .on_action(cx.listener(Self::on_action_prev_tab))
                .on_action(cx.listener(Self::on_action_panel_settings))
        })
    }
}

impl Focusable for TabPanel {
    fn focus_handle(&self, cx: &App) -> gpui::FocusHandle {
        if let Some(active_panel) = self.active_panel(cx) {
            active_panel.focus_handle(cx)
        } else {
            self.focus_handle.clone()
        }
    }
}
impl EventEmitter<DismissEvent> for TabPanel {}
impl EventEmitter<PanelEvent> for TabPanel {}
impl Render for TabPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        let dock_area = self.dock_area.upgrade();
        let stack_panel = self.stack_panel.as_ref().and_then(|stack| stack.upgrade());
        let mut watched: Vec<&dyn Watched> =
            self.panels.iter().map(|p| p as &dyn Watched).collect();
        watched.extend(dock_area.as_ref().map(|dock| dock as &dyn Watched));
        watched.extend(stack_panel.as_ref().map(|stack| stack as &dyn Watched));
        self.watch.sync(cx.entity_id(), &watched, cx);

        let focus_handle = self.focus_handle(cx);
        let active_panel = self.active_panel(cx);
        let state = TabState {
            draggable: self.draggable(cx),
            droppable: self.droppable(cx),
            zoomable: self.zoomable(cx),
            active_panel,
        };

        self.bind_actions(cx)
            .id("tab-panel")
            .track_focus(&focus_handle)
            .tab_group()
            .size_full()
            .overflow_hidden()
            // A canvas grid draws over other items: each panel's own surface decides what shows.
            .when(!self.in_nested_area(cx), |d| d.bg(cx.theme().background))
            .capture_any_mouse_down(cx.listener(|this, event: &MouseDownEvent, window, cx| {
                let chrome = !this.content_bounds.get().contains(&event.position);
                this.note_press(chrome, window, cx);
            }))
            .on_mouse_move(cx.listener(Self::armed_move))
            .when(self.pending_middle_drag.is_some(), |this| {
                let tabs = cx.entity();
                this.child(
                    canvas(
                        |_, _, _| {},
                        move |_, _, window, _| {
                            window.on_mouse_event(
                                move |event: &MouseMoveEvent, phase, window, cx| {
                                    if !phase.bubble() {
                                        return;
                                    }
                                    tabs.update(cx, |this, cx| this.armed_move(event, window, cx));
                                },
                            );
                        },
                    )
                    .absolute()
                    .size_0(),
                )
            })
            .on_mouse_up(
                MouseButton::Middle,
                cx.listener(|this, _: &MouseUpEvent, _, cx| {
                    this.disarm_move(cx);
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| {
                    this.disarm_move(cx);
                }),
            )
            .child(self.render_title_bar(&state, window, cx))
            .child(self.render_active_panel(&state, window, cx))
            .when(
                crate::focus_visible() && focus_handle.contains_focused(window, cx),
                |this| {
                    this.child(
                        div()
                            .absolute()
                            .inset_0()
                            .border_2()
                            .border_color(rox_design::palette::accent())
                            .rounded(cx.theme().radius),
                    )
                },
            )
            // The layer dismisses on its own press: on_mouse_down_out is unreliable through the
            // deferred overlay, and the root menu skips its dismiss while a submenu is open.
            .when_some(self.context_menu.as_ref(), |this, (position, menu, _)| {
                this.child(
                    deferred(
                        anchored().child(
                            div()
                                .w(window.bounds().size.width)
                                .h(window.bounds().size.height)
                                .occlude()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(Self::dismiss_context_menu),
                                )
                                .on_mouse_down(
                                    MouseButton::Right,
                                    cx.listener(Self::dismiss_context_menu),
                                )
                                .on_mouse_down(
                                    MouseButton::Middle,
                                    cx.listener(Self::dismiss_context_menu),
                                )
                                .child(
                                    anchored()
                                        .position(*position)
                                        .snap_to_window_with_margin(px(8.))
                                        .child(menu.clone()),
                                ),
                        ),
                    )
                    .with_priority(1),
                )
            })
    }
}

thread_local! {
    static MOVING: Cell<bool> = const { Cell::new(false) };
}

pub fn panel_moving() -> bool {
    MOVING.with(Cell::get)
}

fn while_moving<R>(f: impl FnOnce() -> R) -> R {
    let was = MOVING.with(|moving| moving.replace(true));
    let out = f();
    MOVING.with(|moving| moving.set(was));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DockEvent, DockItem, register_panel};
    use gpui::{Axis, point, size};

    #[test]
    fn a_move_is_flagged_only_while_it_runs() {
        assert!(!panel_moving());
        let inside = while_moving(|| while_moving(panel_moving) && panel_moving());
        assert!(inside, "set inside, nested or not");
        assert!(!panel_moving(), "cleared after");
    }

    fn bounds(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds {
            origin: point(px(x), px(y)),
            size: size(px(w), px(h)),
        }
    }

    #[test]
    fn placement_center_merges_into_tabs() {
        let b = bounds(0., 0., 400., 400.);

        assert_eq!(TabPanel::placement_for(point(px(200.), px(200.)), b), None);
    }

    #[test]
    fn placement_edges_pick_their_side() {
        let b = bounds(0., 0., 400., 400.);

        assert_eq!(
            TabPanel::placement_for(point(px(20.), px(200.)), b),
            Some(Placement::Left)
        );
        assert_eq!(
            TabPanel::placement_for(point(px(380.), px(200.)), b),
            Some(Placement::Right)
        );

        assert_eq!(
            TabPanel::placement_for(point(px(200.), px(5.)), b),
            Some(Placement::Top)
        );
        assert_eq!(
            TabPanel::placement_for(point(px(200.), px(395.)), b),
            Some(Placement::Bottom)
        );
    }

    #[test]
    fn placement_band_is_capped_on_tall_panels() {
        let b = bounds(0., 0., 400., 2000.);
        let p = TabPanel::placement_for(point(px(200.), px(100.)), b);
        assert!(p == Some(Placement::Left) || p == Some(Placement::Right));

        assert_eq!(
            TabPanel::placement_for(point(px(200.), px(30.)), b),
            Some(Placement::Top)
        );
    }

    #[test]
    fn placement_uses_a_quarter_band_on_short_panels() {
        let b = bounds(0., 0., 400., 120.);
        assert_eq!(
            TabPanel::placement_for(point(px(200.), px(10.)), b),
            Some(Placement::Top)
        );
    }

    #[test]
    fn placement_degenerate_bounds_never_split() {
        assert_eq!(
            TabPanel::placement_for(point(px(0.), px(0.)), bounds(0., 0., 0., 0.)),
            None
        );
        assert_eq!(
            TabPanel::placement_for(point(px(0.), px(0.)), bounds(0., 0., 400., 0.)),
            None
        );
    }

    struct Leaf(FocusHandle);

    impl EventEmitter<PanelEvent> for Leaf {}

    impl Focusable for Leaf {
        fn focus_handle(&self, _: &App) -> FocusHandle {
            self.0.clone()
        }
    }

    impl Render for Leaf {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    impl Panel for Leaf {
        fn panel_name(&self) -> &'static str {
            "Leaf"
        }
    }

    struct Host;

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    fn area_of(
        leaves: usize,
        window: &mut Window,
        cx: &mut App,
    ) -> (Entity<DockArea>, Entity<TabPanel>) {
        let (area, mut groups) = area_with(&[leaves], window, cx);
        (area, groups.remove(0))
    }

    fn area_with(
        counts: &[usize],
        window: &mut Window,
        cx: &mut App,
    ) -> (Entity<DockArea>, Vec<Entity<TabPanel>>) {
        let area = cx.new(|cx| DockArea::new("area", None, window, cx));
        let weak = area.downgrade();
        let mut items = Vec::new();
        let mut groups = Vec::new();

        for &leaves in counts {
            let panels = (0..leaves)
                .map(|_| Arc::new(cx.new(|cx| Leaf(cx.focus_handle()))) as Arc<dyn PanelView>)
                .collect();
            let tabs = DockItem::tabs(panels, &weak, window, cx);
            let DockItem::Tabs { view, .. } = &tabs else {
                unreachable!();
            };
            groups.push(view.clone());
            items.push(tabs);
        }

        let center = DockItem::split(Axis::Vertical, items, &weak, window, cx);
        area.update(cx, |area, cx| area.set_center(center, window, cx));
        (area, groups)
    }

    fn nest(area: &Entity<DockArea>, cx: &mut App) {
        let host = cx.new(|_| Host).entity_id();
        area.update(cx, |area, cx| area.set_nested(host, cx));
    }

    fn root_children(area: &Entity<DockArea>, cx: &App) -> Vec<Arc<dyn PanelView>> {
        let DockItem::Split { view, .. } = area.read(cx).items() else {
            unreachable!("the test areas have a split at the root");
        };
        view.read(cx).panels.to_vec()
    }

    fn holds(children: &[Arc<dyn PanelView>], group: &Entity<TabPanel>) -> bool {
        children
            .iter()
            .any(|child| child.view().entity_id() == group.entity_id())
    }

    #[gpui::test]
    fn a_nested_area_keeps_its_last_group_when_the_last_tab_leaves(cx: &mut gpui::TestAppContext) {
        let window = cx.add_window(|_, _| Host);
        let (_areas, grid, from, to) = window
            .update(cx, |_, window, cx| {
                let (grid, from) = area_of(1, window, cx);
                nest(&grid, cx);
                let (other, to) = area_of(1, window, cx);
                ((grid.clone(), other), grid, from, to)
            })
            .unwrap();
        cx.run_until_parked();

        window
            .update(cx, |_, window, cx| {
                let panel = from.read(cx).panels[0].clone();
                let drag = DragPanel::new(panel, from.clone());
                to.update(cx, |to, cx| to.on_drop(&drag, None, true, window, cx));
            })
            .unwrap();
        cx.run_until_parked();

        window
            .update(cx, |_, _, cx| {
                assert!(from.read(cx).panels.is_empty());
                assert!(from.read(cx).keeps_place(cx));
                assert!(holds(&root_children(&grid, cx), &from));
                assert_eq!(to.read(cx).panels.len(), 2);

                let dump = grid.read(cx).dump(cx);
                assert!(matches!(dump.center.info, PanelInfo::Stack { .. }));
                assert_eq!(dump.center.children.len(), 1);
                let group = &dump.center.children[0];
                assert!(matches!(group.info, PanelInfo::Tabs { .. }));
                assert!(group.children.is_empty());
            })
            .unwrap();
    }

    #[gpui::test]
    fn a_tab_dropped_on_a_kept_group_fills_it_and_can_leave_again(cx: &mut gpui::TestAppContext) {
        let window = cx.add_window(|_, _| Host);
        let (_areas, grid, kept, other) = window
            .update(cx, |_, window, cx| {
                let (grid, kept) = area_of(0, window, cx);
                nest(&grid, cx);
                let (outside, other) = area_of(2, window, cx);
                ((grid.clone(), outside), grid, kept, other)
            })
            .unwrap();
        cx.run_until_parked();

        window
            .update(cx, |_, window, cx| {
                let panel = other.read(cx).panels[0].clone();
                let drag = DragPanel::new(panel, other.clone());
                kept.update(cx, |kept, cx| {
                    kept.will_split_placement = Some(Placement::Left);
                    kept.on_drop(&drag, None, true, window, cx);
                });
            })
            .unwrap();
        cx.run_until_parked();

        window
            .update(cx, |_, _, cx| {
                assert_eq!(kept.read(cx).panels.len(), 1);
                assert_eq!(root_children(&grid, cx).len(), 1);
                assert!(holds(&root_children(&grid, cx), &kept));
            })
            .unwrap();

        window
            .update(cx, |_, window, cx| {
                let panel = kept.read(cx).panels[0].clone();
                let drag = DragPanel::new(panel, kept.clone());
                other.update(cx, |other, cx| other.on_drop(&drag, None, true, window, cx));
            })
            .unwrap();
        cx.run_until_parked();

        window
            .update(cx, |_, _, cx| {
                assert!(kept.read(cx).keeps_place(cx));
                assert!(holds(&root_children(&grid, cx), &kept));
                assert_eq!(other.read(cx).panels.len(), 2);
            })
            .unwrap();
    }

    #[gpui::test]
    fn a_nested_area_drops_an_emptied_group_that_has_a_sibling(cx: &mut gpui::TestAppContext) {
        let window = cx.add_window(|_, _| Host);
        let (grid, groups) = window
            .update(cx, |_, window, cx| {
                let (grid, groups) = area_with(&[1, 1], window, cx);
                nest(&grid, cx);
                (grid, groups)
            })
            .unwrap();
        cx.run_until_parked();

        window
            .update(cx, |_, window, cx| {
                let panel = groups[0].read(cx).panels[0].clone();
                let drag = DragPanel::new(panel, groups[0].clone());
                groups[1].update(cx, |to, cx| to.on_drop(&drag, None, true, window, cx));
            })
            .unwrap();
        cx.run_until_parked();

        window
            .update(cx, |_, _, cx| {
                let children = root_children(&grid, cx);
                assert_eq!(children.len(), 1);
                assert!(holds(&children, &groups[1]));
                assert_eq!(groups[1].read(cx).panels.len(), 2);
            })
            .unwrap();
    }

    #[gpui::test]
    fn a_window_area_still_drops_its_group_when_the_last_tab_closes(cx: &mut gpui::TestAppContext) {
        let window = cx.add_window(|_, _| Host);
        let (area, group) = window
            .update(cx, |_, window, cx| area_of(1, window, cx))
            .unwrap();
        cx.run_until_parked();

        window
            .update(cx, |_, window, cx| {
                let panel = group.read(cx).panels[0].clone();
                group.update(cx, |group, cx| group.remove_panel(panel, window, cx));
            })
            .unwrap();
        cx.run_until_parked();

        window
            .update(cx, |_, _, cx| {
                assert!(!group.read(cx).keeps_place(cx));
                assert!(root_children(&area, cx).is_empty());
            })
            .unwrap();
    }

    #[gpui::test]
    fn a_nested_area_docking_its_last_tab_at_its_edge_keeps_one_group(
        cx: &mut gpui::TestAppContext,
    ) {
        let window = cx.add_window(|_, _| Host);
        let (grid, group) = window
            .update(cx, |_, window, cx| {
                let (grid, group) = area_of(1, window, cx);
                nest(&grid, cx);
                (grid, group)
            })
            .unwrap();
        cx.run_until_parked();

        window
            .update(cx, |_, window, cx| {
                let panel = group.read(cx).panels[0].clone();
                let chip = cx.new(|_| DragPanel::new(panel.clone(), group.clone()));
                let drag = MiddleDrag {
                    panel,
                    source: group.downgrade(),
                    chip,
                    position: point(px(0.), px(0.)),
                    button: MouseButton::Middle,
                };
                grid.update(cx, |grid, cx| {
                    grid.dock_at_root(drag, Placement::Top, window, cx)
                });
            })
            .unwrap();
        cx.run_until_parked();

        window
            .update(cx, |_, _, cx| {
                let children = root_children(&grid, cx);
                assert_eq!(children.len(), 1);
                assert!(!holds(&children, &group));
            })
            .unwrap();
    }

    #[gpui::test]
    fn an_empty_nested_dump_restores_to_a_group_that_keeps_its_place(
        cx: &mut gpui::TestAppContext,
    ) {
        let window = cx.add_window(|_, _| Host);
        let (_areas, restored) = window
            .update(cx, |_, window, cx| {
                let (saved, _) = area_of(0, window, cx);
                nest(&saved, cx);
                let dump = saved.read(cx).dump(cx);

                let restored = cx.new(|cx| DockArea::new("restored", None, window, cx));
                nest(&restored, cx);
                let center = dump.center.to_item(restored.downgrade(), window, cx);
                restored.update(cx, |area, cx| area.set_center(center, window, cx));
                ((saved, restored.clone()), restored)
            })
            .unwrap();
        cx.run_until_parked();

        window
            .update(cx, |_, _, cx| {
                let children = root_children(&restored, cx);
                assert_eq!(children.len(), 1);
                let group = children[0]
                    .view()
                    .downcast::<TabPanel>()
                    .expect("the root holds a tab group");
                assert!(group.read(cx).keeps_place(cx));
            })
            .unwrap();
    }

    #[gpui::test]
    fn a_tab_dropped_into_another_area_is_reported_by_both(cx: &mut gpui::TestAppContext) {
        use std::cell::RefCell;

        let window = cx.add_window(|_, _| Host);
        let seen: Rc<RefCell<Vec<&'static str>>> = Rc::default();

        let (_areas, from, to, _subscriptions) = window
            .update(cx, |_, window, cx| {
                let (a, from) = area_of(2, window, cx);
                let (b, to) = area_of(1, window, cx);
                let subscriptions = [(&a, "a"), (&b, "b")].map(|(area, name)| {
                    let seen = seen.clone();
                    cx.subscribe(area, move |_, _, event: &DockEvent, _| {
                        if matches!(event, DockEvent::LayoutChanged) {
                            seen.borrow_mut().push(name);
                        }
                    })
                });
                ((a, b), from, to, subscriptions)
            })
            .unwrap();
        cx.run_until_parked();
        seen.borrow_mut().clear();

        window
            .update(cx, |_, window, cx| {
                let panel = from.read(cx).panels[1].clone();
                let drag = DragPanel::new(panel, from.clone());
                to.update(cx, |to, cx| to.on_drop(&drag, None, true, window, cx));
            })
            .unwrap();
        cx.run_until_parked();

        window
            .update(cx, |_, _, cx| {
                assert_eq!(from.read(cx).panels.len(), 1);
                assert_eq!(to.read(cx).panels.len(), 2);
            })
            .unwrap();
        let seen = seen.borrow();
        assert!(
            seen.contains(&"a"),
            "the source area never reported: {seen:?}"
        );
        assert!(
            seen.contains(&"b"),
            "the target area never reported: {seen:?}"
        );
    }

    #[gpui::test]
    fn a_panel_the_tree_was_built_with_is_dropped_when_it_closes(cx: &mut gpui::TestAppContext) {
        let window = cx.add_window(|_, _| Host);
        let (area, groups) = window
            .update(cx, |_, window, cx| area_with(&[2, 1], window, cx))
            .unwrap();
        cx.run_until_parked();
        let mut groups = groups.into_iter();
        let (from, to) = (groups.next().unwrap(), groups.next().unwrap());

        let (closed, moved) = window
            .update(cx, |_, window, cx| {
                let closed = from.read(cx).panels[0].clone();
                let weak = closed.view().downgrade();
                from.update(cx, |from, cx| from.remove_panel(closed, window, cx));
                (weak, from.read(cx).panels[0].view().downgrade())
            })
            .unwrap();
        cx.run_until_parked();
        assert!(closed.upgrade().is_none(), "a closed panel is still alive");

        window
            .update(cx, |_, window, cx| {
                let panel = from.read(cx).panels[0].clone();
                let drag = DragPanel::new(panel, from.clone());
                to.update(cx, |to, cx| to.on_drop(&drag, None, true, window, cx));
            })
            .unwrap();
        let emptied = from.downgrade();
        drop(from);
        cx.run_until_parked();

        window
            .update(cx, |_, _, cx| {
                assert!(moved.upgrade().is_some());
                assert_eq!(to.read(cx).panels.len(), 2);
                assert_eq!(root_children(&area, cx).len(), 1);
            })
            .unwrap();
        assert!(
            emptied.upgrade().is_none(),
            "an emptied group is still alive"
        );
    }

    #[gpui::test]
    fn a_restored_panel_is_dropped_when_it_closes(cx: &mut gpui::TestAppContext) {
        let window = cx.add_window(|_, _| Host);
        let (_areas, group) = window
            .update(cx, |_, window, cx| {
                register_panel(cx, "Leaf", |_, _, _, _, cx| {
                    Box::new(cx.new(|cx| Leaf(cx.focus_handle())))
                });
                let (saved, _) = area_with(&[2, 1], window, cx);
                let dump = saved.read(cx).dump(cx);

                let restored = cx.new(|cx| DockArea::new("restored", None, window, cx));
                restored
                    .update(cx, |area, cx| area.load(dump, window, cx))
                    .unwrap();
                let group = root_children(&restored, cx)[0]
                    .view()
                    .downcast::<TabPanel>()
                    .expect("the root holds tab groups");
                ((saved, restored), group)
            })
            .unwrap();
        cx.run_until_parked();

        let closed = window
            .update(cx, |_, window, cx| {
                assert_eq!(group.read(cx).panels.len(), 2);
                let closed = group.read(cx).panels[0].clone();
                let weak = closed.view().downgrade();
                group.update(cx, |group, cx| group.remove_panel(closed, window, cx));
                weak
            })
            .unwrap();
        cx.run_until_parked();
        assert!(
            closed.upgrade().is_none(),
            "a closed restored panel is still alive"
        );
    }

    struct Note(FocusHandle, u32);

    impl EventEmitter<PanelEvent> for Note {}

    impl Focusable for Note {
        fn focus_handle(&self, _: &App) -> FocusHandle {
            self.0.clone()
        }
    }

    impl Render for Note {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    impl Panel for Note {
        fn panel_name(&self) -> &'static str {
            "Note"
        }

        fn dump(&self, _: &App) -> PanelState {
            let mut state = PanelState::new(self);
            state.info = PanelInfo::panel(serde_json::json!(self.1));
            state
        }
    }

    fn note(n: u32, cx: &mut App) -> Arc<dyn PanelView> {
        Arc::new(cx.new(|cx| Note(cx.focus_handle(), n)))
    }

    fn note_of(panel: &Arc<dyn PanelView>, cx: &App) -> Option<u32> {
        let note = panel.view().downcast::<Note>().ok()?;
        Some(note.read(cx).1)
    }

    fn notes(group: &Entity<TabPanel>, cx: &App) -> Vec<Option<u32>> {
        group
            .read(cx)
            .panels
            .iter()
            .map(|panel| note_of(panel, cx))
            .collect()
    }

    type Log = std::rc::Rc<std::cell::RefCell<Vec<crate::Closed>>>;

    fn record_closes(cx: &mut App) -> Log {
        register_panel(cx, "Note", |_, _, info, _, cx| {
            let n = match info {
                PanelInfo::Panel(value) => value.as_u64().unwrap_or(0) as u32,
                _ => 0,
            };
            Box::new(cx.new(|cx| Note(cx.focus_handle(), n)))
        });
        let log = Log::default();
        let sink = log.clone();
        crate::on_panel_closed(cx, move |closed, _| sink.borrow_mut().push(closed));
        log
    }

    fn note_area(
        counts: &[usize],
        window: &mut Window,
        cx: &mut App,
    ) -> (Entity<DockArea>, Vec<Entity<TabPanel>>) {
        let area = cx.new(|cx| DockArea::new("notes", None, window, cx));
        let weak = area.downgrade();
        let mut items = Vec::new();
        let mut groups = Vec::new();
        let mut n = 0;

        for &count in counts {
            let panels = (0..count)
                .map(|_| {
                    n += 1;
                    note(n, cx)
                })
                .collect();
            let tabs = DockItem::tabs(panels, &weak, window, cx);
            let DockItem::Tabs { view, .. } = &tabs else {
                unreachable!();
            };
            groups.push(view.clone());
            items.push(tabs);
        }

        let center = DockItem::split(Axis::Vertical, items, &weak, window, cx);
        area.update(cx, |area, cx| area.set_center(center, window, cx));
        (area, groups)
    }

    fn root_split(area: &Entity<DockArea>, cx: &App) -> Entity<StackPanel> {
        let DockItem::Split { view, .. } = area.read(cx).items() else {
            unreachable!("the test areas have a split at the root");
        };
        view.clone()
    }

    #[gpui::test]
    fn a_closed_tab_comes_back_at_its_index_with_its_config(cx: &mut gpui::TestAppContext) {
        let window = cx.add_window(|_, _| Host);
        let (log, _area, group) = window
            .update(cx, |_, window, cx| {
                let log = record_closes(cx);
                let (area, mut groups) = note_area(&[3], window, cx);
                (log, area, groups.remove(0))
            })
            .unwrap();
        cx.run_until_parked();

        window
            .update(cx, |_, window, cx| {
                let middle = group.read(cx).panels[1].clone();
                group.update(cx, |group, cx| group.remove_panel(middle, window, cx));
            })
            .unwrap();
        cx.run_until_parked();

        let closed = log.borrow_mut().pop().expect("the close was recorded");
        assert_eq!(closed.panel_name(), "Note");

        window
            .update(cx, |_, window, cx| {
                assert_eq!(notes(&group, cx), [Some(1), Some(3)]);
                let placed = closed.restore(window, cx).ok();
                assert_eq!(placed, Some(crate::Placed::Exact));
                assert_eq!(notes(&group, cx), [Some(1), Some(2), Some(3)]);
                assert_eq!(
                    group.read(cx).active_ix,
                    1,
                    "the restored tab is the shown one"
                );
            })
            .unwrap();
    }

    #[gpui::test]
    fn the_close_panel_action_records_like_any_close(cx: &mut gpui::TestAppContext) {
        let window = cx.add_window(|_, _| Host);
        let (log, _area, group) = window
            .update(cx, |_, window, cx| {
                let log = record_closes(cx);
                let (area, mut groups) = note_area(&[2], window, cx);
                (log, area, groups.remove(0))
            })
            .unwrap();
        cx.run_until_parked();

        window
            .update(cx, |_, window, cx| {
                group.update(cx, |group, cx| {
                    group.set_active_ix(0, window, cx);
                    group.on_action_close_panel(&ClosePanel, window, cx)
                });
            })
            .unwrap();
        cx.run_until_parked();

        let closed = log
            .borrow_mut()
            .pop()
            .expect("the action's close was recorded");
        window
            .update(cx, |_, window, cx| {
                assert_eq!(notes(&group, cx), [Some(2)]);
                closed.restore(window, cx).ok();
                assert_eq!(notes(&group, cx), [Some(1), Some(2)]);
            })
            .unwrap();
    }

    #[gpui::test]
    fn a_last_tab_brings_back_its_group_and_the_split_shares(cx: &mut gpui::TestAppContext) {
        let window = cx.add_window(|_, _| Host);
        let (log, area, groups) = window
            .update(cx, |_, window, cx| {
                let log = record_closes(cx);
                let (area, groups) = note_area(&[1, 1, 1], window, cx);
                (log, area, groups)
            })
            .unwrap();
        cx.run_until_parked();

        let shares = window
            .update(cx, |_, window, cx| {
                let split = root_split(&area, cx);
                let set = crate::resizable::Shares::of(&[px(100.), px(250.), px(400.)]);
                split.update(cx, |split, cx| split.restore_shares(&set, cx));
                let shares = split.read(cx).shares(cx);

                let only = groups[1].read(cx).panels[0].clone();
                groups[1].update(cx, |group, cx| group.remove_panel(only, window, cx));
                shares
            })
            .unwrap();
        cx.run_until_parked();

        let closed = log.borrow_mut().pop().expect("the close was recorded");
        window
            .update(cx, |_, window, cx| {
                assert_eq!(root_children(&area, cx).len(), 2, "the emptied group left");
                assert_eq!(closed.restore(window, cx).ok(), Some(crate::Placed::Exact));

                let children = root_children(&area, cx);
                assert_eq!(children.len(), 3);
                let back = children[1].view().downcast::<TabPanel>().unwrap();
                assert_eq!(notes(&back, cx), [Some(2)]);
                assert_eq!(root_split(&area, cx).read(cx).shares(cx), shares);
            })
            .unwrap();
    }

    #[gpui::test]
    fn splits_that_emptied_with_the_panel_come_back_too(cx: &mut gpui::TestAppContext) {
        let window = cx.add_window(|_, _| Host);
        let (log, area, inner_group) = window
            .update(cx, |_, window, cx| {
                let log = record_closes(cx);
                let area = cx.new(|cx| DockArea::new("nested", None, window, cx));
                let weak = area.downgrade();
                let top = DockItem::tabs(vec![note(1, cx)], &weak, window, cx);
                let inner = DockItem::tabs(vec![note(2, cx)], &weak, window, cx);
                let DockItem::Tabs {
                    view: inner_group, ..
                } = &inner
                else {
                    unreachable!();
                };
                let inner_group = inner_group.clone();
                let row = DockItem::split(Axis::Horizontal, vec![inner], &weak, window, cx);
                let center = DockItem::split(Axis::Vertical, vec![top, row], &weak, window, cx);
                area.update(cx, |area, cx| area.set_center(center, window, cx));
                (log, area, inner_group)
            })
            .unwrap();
        cx.run_until_parked();

        window
            .update(cx, |_, window, cx| {
                let only = inner_group.read(cx).panels[0].clone();
                inner_group.update(cx, |group, cx| group.remove_panel(only, window, cx));
            })
            .unwrap();
        cx.run_until_parked();

        let closed = log.borrow_mut().pop().expect("the close was recorded");
        window
            .update(cx, |_, window, cx| {
                assert_eq!(
                    root_children(&area, cx).len(),
                    1,
                    "the row went with its group"
                );
                assert_eq!(closed.restore(window, cx).ok(), Some(crate::Placed::Exact));
            })
            .unwrap();
        cx.run_until_parked();

        window
            .update(cx, |_, _, cx| {
                let children = root_children(&area, cx);
                assert_eq!(children.len(), 2);
                let row = children[1]
                    .view()
                    .downcast::<StackPanel>()
                    .expect("a split");
                assert_eq!(row.read(cx).axis, Axis::Horizontal);
                let group = row.read(cx).panels[0]
                    .view()
                    .downcast::<TabPanel>()
                    .unwrap();
                assert_eq!(notes(&group, cx), [Some(2)]);
            })
            .unwrap();
    }

    #[gpui::test]
    fn a_restore_after_the_layout_changed_goes_near_or_hands_it_back(
        cx: &mut gpui::TestAppContext,
    ) {
        let window = cx.add_window(|_, _| Host);
        let (log, area, group) = window
            .update(cx, |_, window, cx| {
                let log = record_closes(cx);
                let (area, mut groups) = note_area(&[3], window, cx);
                (log, area, groups.remove(0))
            })
            .unwrap();
        cx.run_until_parked();

        window
            .update(cx, |_, window, cx| {
                for ix in [2, 0] {
                    let panel = group.read(cx).panels[ix].clone();
                    group.update(cx, |group, cx| group.remove_panel(panel, window, cx));
                }
            })
            .unwrap();
        cx.run_until_parked();

        let (first, second) = {
            let mut log = log.borrow_mut();
            (log.remove(0), log.remove(0))
        };
        window
            .update(cx, |_, window, cx| {
                assert_eq!(first.restore(window, cx).ok(), Some(crate::Placed::Nearby));
                assert_eq!(notes(&group, cx), [Some(2), Some(3)]);

                let center = DockItem::tabs(vec![note(9, cx)], &area.downgrade(), window, cx);
                area.update(cx, |area, cx| area.set_center(center, window, cx));

                match second.restore(window, cx) {
                    Err(panel) => assert_eq!(note_of(&panel, cx), Some(1)),
                    Ok(placed) => panic!("placed {placed:?} into a tree it no longer has"),
                }
            })
            .unwrap();
    }

    #[gpui::test]
    fn moves_and_swaps_record_nothing(cx: &mut gpui::TestAppContext) {
        let window = cx.add_window(|_, _| Host);
        let (log, _area, group) = window
            .update(cx, |_, window, cx| {
                let log = record_closes(cx);
                let (area, mut groups) = note_area(&[3], window, cx);
                (log, area, groups.remove(0))
            })
            .unwrap();
        cx.run_until_parked();

        window
            .update(cx, |_, window, cx| {
                let moved = group.read(cx).panels[0].clone();
                group.update(cx, |group, cx| group.move_panel_out(moved, window, cx));
                let swapped = group.read(cx).panels[0].clone();
                crate::unrecorded(|| {
                    group.update(cx, |group, cx| group.remove_panel(swapped, window, cx))
                });
            })
            .unwrap();
        cx.run_until_parked();

        assert!(log.borrow().is_empty());
    }

    gpui::actions!(dock_test, [EscapeReached]);

    fn in_flight(
        area: &Entity<DockArea>,
        from: &Entity<TabPanel>,
        button: MouseButton,
        cx: &mut App,
    ) {
        let panel = from.read(cx).panels[0].clone();
        let chip = cx.new(|_| DragPanel::new(panel.clone(), from.clone()));
        let drag = MiddleDrag {
            panel,
            source: from.downgrade(),
            chip,
            position: point(px(10.), px(10.)),
            button,
        };
        area.update(cx, |area, cx| area.start_middle_drag(drag, cx));
    }

    #[gpui::test]
    fn escape_ends_a_middle_or_alt_drag_and_moves_nothing(cx: &mut gpui::TestAppContext) {
        let reached = Rc::new(Cell::new(0));
        cx.update(|cx| {
            crate::init(cx);
            cx.bind_keys([gpui::KeyBinding::new("escape", EscapeReached, None)]);
            let reached = reached.clone();
            cx.on_action(move |_: &EscapeReached, _| reached.set(reached.get() + 1));
        });

        let window = cx.add_window(|_, _| Host);
        let (log, area, groups) = window
            .update(cx, |_, window, cx| {
                let log = record_closes(cx);
                let (area, groups) = note_area(&[2, 1], window, cx);
                (log, area, groups)
            })
            .unwrap();
        cx.run_until_parked();
        let before = window
            .update(cx, |_, _, cx| {
                serde_json::to_value(area.read(cx).dump(cx)).unwrap()
            })
            .unwrap();

        // An Alt drag is a left-button drag with Alt still held when Escape lands.
        for (button, keys) in [
            (MouseButton::Middle, "escape"),
            (MouseButton::Left, "alt-escape"),
        ] {
            window
                .update(cx, |_, _, cx| in_flight(&area, &groups[0], button, cx))
                .unwrap();
            cx.simulate_keystrokes(window.into(), keys);
            cx.run_until_parked();

            window
                .update(cx, |_, _, cx| {
                    assert!(
                        area.read(cx).middle_drag.is_none(),
                        "{button:?}: still in flight"
                    );
                    assert!(
                        DockArea::middle_drag_holder(cx)
                            .is_none_or(|holder| holder.read(cx).middle_drag.is_none())
                    );
                })
                .unwrap();
        }
        assert_eq!(reached.get(), 0, "the drag's escape went on to the binding");

        let after = window
            .update(cx, |_, _, cx| {
                serde_json::to_value(area.read(cx).dump(cx)).unwrap()
            })
            .unwrap();
        assert_eq!(after, before, "a cancelled drag moved something");
        assert!(log.borrow().is_empty(), "a cancelled drag recorded a close");

        cx.simulate_keystrokes(window.into(), "escape");
        assert_eq!(reached.get(), 1, "with no drag, escape does what it did");
    }

    #[gpui::test]
    fn cancelling_with_no_drag_in_flight_is_a_no_op(cx: &mut gpui::TestAppContext) {
        let window = cx.add_window(|_, _| Host);
        window
            .update(cx, |_, window, cx| {
                let _ = area_of(1, window, cx);
                assert!(!crate::cancel_panel_drag(window, cx));
            })
            .unwrap();
    }

    /// An outer group showing an arrangement at 0 beside a sibling at 1, a grid hosted from the
    /// arrangement's slot, and a second grid hosted by the first grid's panel.
    struct SelfDrop {
        root: Entity<DockArea>,
        outer: Entity<TabPanel>,
        grids: [Entity<DockArea>; 2],
        inner: Entity<TabPanel>,
        deep: Entity<TabPanel>,
    }

    fn self_drop(window: &mut Window, cx: &mut App) -> SelfDrop {
        let (root, outer) = area_of(2, window, cx);
        outer.update(cx, |outer, cx| outer.set_active_ix(0, window, cx));

        // A slot child learns the arrangement's group, as composite::introduce_slots tells it.
        let host: Arc<dyn PanelView> = Arc::new(cx.new(|cx| Leaf(cx.focus_handle())));
        host.on_added_to(outer.downgrade(), window, cx);
        let (grid, inner) = area_of(1, window, cx);
        grid.update(cx, |grid, cx| grid.set_nested(host.view().entity_id(), cx));

        let deep_host = inner.read(cx).panels[0].view().entity_id();
        let (deeper, deep) = area_of(1, window, cx);
        deeper.update(cx, |deeper, cx| deeper.set_nested(deep_host, cx));

        SelfDrop {
            root,
            outer,
            grids: [grid, deeper],
            inner,
            deep,
        }
    }

    #[gpui::test]
    fn a_panel_never_drops_into_a_group_inside_itself(cx: &mut gpui::TestAppContext) {
        let window = cx.add_window(|_, _| Host);

        for route in 0..6 {
            window
                .update(cx, |_, window, cx| {
                    let at = self_drop(window, cx);
                    let arrangement = at.outer.read(cx).panels[0].clone();
                    let drag = DragPanel::new(arrangement.clone(), at.outer.clone());
                    let chip = cx.new(|_| drag.clone());
                    let middle = MiddleDrag {
                        panel: arrangement.clone(),
                        source: at.outer.downgrade(),
                        chip,
                        position: point(px(10.), px(10.)),
                        button: MouseButton::Middle,
                    };

                    match route {
                        0 => at
                            .inner
                            .update(cx, |to, cx| to.on_drop(&drag, None, true, window, cx)),

                        1 => at.inner.update(cx, |to, cx| {
                            to.will_split_placement = Some(Placement::Left);
                            to.on_drop(&drag, None, true, window, cx);
                        }),

                        2 => at
                            .deep
                            .update(cx, |to, cx| to.on_drop(&drag, None, true, window, cx)),

                        3 => at.deep.update(cx, |to, cx| {
                            to.will_split_placement = Some(Placement::Right);
                            to.on_drop(&drag, None, true, window, cx);
                        }),

                        4 => at.grids[0].update(cx, |grid, cx| {
                            grid.dock_at_root(middle, Placement::Top, window, cx)
                        }),

                        _ => at.grids[1].update(cx, |grid, cx| {
                            grid.dock_at_root(middle, Placement::Bottom, window, cx)
                        }),
                    }
                    cx.refresh_windows();

                    let id = arrangement.view().entity_id();
                    let outer = at.outer.read(cx);
                    assert!(
                        outer.panels.iter().any(|p| p.view().entity_id() == id),
                        "route {route}: the arrangement left its group"
                    );
                    assert!(
                        holds(&root_children(&at.root, cx), &at.outer),
                        "route {route}"
                    );
                    for grid in &at.grids {
                        let held = grid.read(cx).dump(cx).center.children.len();
                        assert_eq!(held, 1, "route {route}: a grid gained a group");
                    }
                    assert_eq!(at.inner.read(cx).panels.len(), 1, "route {route}");
                    assert_eq!(at.deep.read(cx).panels.len(), 1, "route {route}");
                })
                .unwrap();
            cx.run_until_parked();
        }
    }

    #[gpui::test]
    fn a_sibling_still_drops_into_a_nested_group(cx: &mut gpui::TestAppContext) {
        let window = cx.add_window(|_, _| Host);
        let at = window
            .update(cx, |_, window, cx| self_drop(window, cx))
            .unwrap();
        cx.run_until_parked();

        window
            .update(cx, |_, window, cx| {
                let sibling = at.outer.read(cx).panels[1].clone();
                let drag = DragPanel::new(sibling, at.outer.clone());
                at.deep
                    .update(cx, |to, cx| to.on_drop(&drag, None, true, window, cx));
            })
            .unwrap();
        cx.run_until_parked();

        window
            .update(cx, |_, _, cx| {
                assert_eq!(at.outer.read(cx).panels.len(), 1);
                assert_eq!(at.deep.read(cx).panels.len(), 2);
            })
            .unwrap();
    }

    struct Shell {
        area: Entity<DockArea>,
        focus: FocusHandle,
    }

    impl EventEmitter<PanelEvent> for Shell {}

    impl Focusable for Shell {
        fn focus_handle(&self, _: &App) -> FocusHandle {
            self.focus.clone()
        }
    }

    impl Render for Shell {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(self.area.clone())
        }
    }

    impl Panel for Shell {
        fn panel_name(&self) -> &'static str {
            "Shell"
        }
    }

    struct Shown {
        root: Entity<DockArea>,
        grid: Entity<DockArea>,
        inner: Entity<TabPanel>,
    }

    impl Render for Shown {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(self.root.clone())
        }
    }

    #[gpui::test]
    fn one_press_arms_one_move_of_the_innermost_group(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_component::init);
        let alt = gpui::Modifiers {
            alt: true,
            ..Default::default()
        };

        for (button, modifiers) in [
            (MouseButton::Middle, gpui::Modifiers::none()),
            (MouseButton::Left, alt),
        ] {
            let (shown, cx) = cx.add_window_view(|window, cx| {
                let (grid, inner) = area_of(1, window, cx);
                let shell: Arc<dyn PanelView> = Arc::new(cx.new(|cx| Shell {
                    area: grid.clone(),
                    focus: cx.focus_handle(),
                }));

                let root = cx.new(|cx| DockArea::new("root", None, window, cx));
                let weak = root.downgrade();
                let tabs = DockItem::tabs(vec![shell], &weak, window, cx);
                let DockItem::Tabs { view: outer, .. } = &tabs else {
                    unreachable!();
                };

                // The grid's host sits in the shell's slot, so the shell isn't a dock host itself.
                let host: Arc<dyn PanelView> = Arc::new(cx.new(|cx| Leaf(cx.focus_handle())));
                host.on_added_to(outer.downgrade(), window, cx);
                grid.update(cx, |grid, cx| grid.set_nested(host.view().entity_id(), cx));

                let center = DockItem::split(Axis::Vertical, vec![tabs], &weak, window, cx);
                root.update(cx, |root, cx| root.set_center(center, window, cx));
                Shown { root, grid, inner }
            });
            cx.run_until_parked();

            let (root, grid, inner) = cx.update(|_, cx| {
                let shown = shown.read(cx);
                (shown.root.clone(), shown.grid.clone(), shown.inner.clone())
            });
            // The groups first render before set_center gives them a stack, locked until notified.
            cx.update(|_, cx| {
                let outer = root_children(&root, cx)[0].view().entity_id();
                cx.notify(outer);
                cx.notify(inner.entity_id());
            });
            cx.run_until_parked();

            let at = cx.update(|_, cx| grid.read(cx).bounds.center());
            cx.simulate_mouse_move(at, None, modifiers);
            cx.simulate_mouse_down(at, button, modifiers);
            cx.simulate_mouse_move(at + point(px(40.), px(0.)), button, modifiers);

            cx.update(|_, cx| {
                let holder = DockArea::middle_drag_holder(cx).expect("the press started a move");
                assert_eq!(holder, grid, "{button:?}: the move went to an outer area");

                let moving = holder.read(cx).middle_drag.as_ref().unwrap();
                let leaf = inner.read(cx).panels[0].view().entity_id();
                assert_eq!(moving.panel.view().entity_id(), leaf, "{button:?}");
                assert!(root.read(cx).middle_drag.is_none(), "{button:?}: two moves");
            });

            cx.simulate_mouse_up(at, button, modifiers);
        }
    }
}
