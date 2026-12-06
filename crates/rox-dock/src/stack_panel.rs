use std::sync::Arc;

use crate::PanelInfo;
use crate::resizable::{
    PANEL_MIN_SIZE, ResizablePanelEvent, ResizablePanelGroup, ResizablePanelState, ResizableState,
    Shares, resizable_panel,
};
use crate::watch::{Watch, Watched};
use gpui_component::{ActiveTheme, AxisExt as _, Placement, h_flex};

use super::{DockArea, Panel, PanelEvent, PanelState, PanelView, TabPanel};
use gpui::{
    Along, App, AppContext as _, Axis, Bounds, Context, DismissEvent, Entity, EventEmitter,
    FocusHandle, Focusable, IntoElement, ParentElement, Pixels, Render, Size, StyleRefinement,
    Styled, Subscription, WeakEntity, Window, prelude::FluentBuilder as _,
};
use smallvec::SmallVec;

pub struct StackPanel {
    pub(super) parent: Option<WeakEntity<StackPanel>>,
    pub(super) axis: Axis,
    focus_handle: FocusHandle,
    pub(crate) panels: SmallVec<[Arc<dyn PanelView>; 2]>,
    state: Entity<ResizableState>,
    seams: Option<bool>,
    _subscriptions: Vec<Subscription>,
    watch: Watch,
}

impl Panel for StackPanel {
    fn panel_name(&self) -> &'static str {
        "StackPanel"
    }

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        "StackPanel"
    }

    fn set_active(&mut self, active: bool, window: &mut Window, cx: &mut Context<Self>) {
        for panel in &self.panels {
            panel.set_active(active, window, cx);
        }
    }

    fn min_size(&self, cx: &App) -> Size<Pixels> {
        let mut min: Size<Pixels> = Size::default();
        for panel in self.panels.iter().filter(|p| p.visible(cx)) {
            let m = panel.min_size(cx);
            match self.axis {
                Axis::Horizontal => {
                    min.width += m.width;
                    min.height = min.height.max(m.height);
                }
                Axis::Vertical => {
                    min.height += m.height;
                    min.width = min.width.max(m.width);
                }
            }
        }
        min
    }

    fn max_size(&self, cx: &App) -> Size<Pixels> {
        let mut max: Size<Pixels> = Size::default();
        let mut any = false;
        for panel in self.panels.iter().filter(|p| p.visible(cx)) {
            any = true;
            let m = panel.max_size(cx);
            match self.axis {
                Axis::Horizontal => {
                    max.width = (max.width + m.width).min(Pixels::MAX);
                    max.height = max.height.max(m.height);
                }
                Axis::Vertical => {
                    max.height = (max.height + m.height).min(Pixels::MAX);
                    max.width = max.width.max(m.width);
                }
            }
        }
        if any {
            max
        } else {
            gpui::size(Pixels::MAX, Pixels::MAX)
        }
    }

    fn dump(&self, cx: &App) -> PanelState {
        let sizes = self.state.read(cx).weights();
        let mut state = PanelState::new(self);
        // Set up front: an empty stack left on the `Panel(Null)` default restores as an
        // InvalidPanel.
        state.info = PanelInfo::stack_with_seams(sizes, self.axis, self.seams);
        for panel in &self.panels {
            state.add_child(panel.dump(cx));
        }
        state
    }
}

impl StackPanel {
    pub fn new(axis: Axis, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let state = cx.new(|_| ResizableState::default());

        let _subscriptions = vec![cx.subscribe(&state, |_, _, _: &ResizablePanelEvent, cx| {
            cx.emit(PanelEvent::LayoutChanged)
        })];

        Self {
            axis,
            parent: None,
            focus_handle: cx.focus_handle(),
            panels: SmallVec::new(),
            state,
            seams: None,
            _subscriptions,
            watch: Watch::default(),
        }
    }

    fn is_root(&self) -> bool {
        self.parent.is_none()
    }

    pub(super) fn is_last_panel(&self, cx: &App) -> bool {
        if self.panels.len() > 1 {
            return false;
        }

        if let Some(parent) = &self.parent {
            if let Some(parent) = parent.upgrade() {
                return parent.read(cx).is_last_panel(cx);
            }
        }

        true
    }

    pub(super) fn panels_len(&self) -> usize {
        self.panels.len()
    }

    pub fn axis(&self) -> Axis {
        self.axis
    }

    pub fn seams(&self) -> Option<bool> {
        self.seams
    }

    pub fn set_seams(&mut self, seams: Option<bool>, cx: &mut Context<Self>) {
        self.seams = seams;
        cx.notify();
    }

    pub fn parent(&self) -> Option<Entity<StackPanel>> {
        self.parent.as_ref().and_then(|parent| parent.upgrade())
    }

    pub fn panels(&self) -> &[Arc<dyn PanelView>] {
        &self.panels
    }

    /// Window coordinates from the last paint.
    pub fn bounds(&self, cx: &App) -> Bounds<Pixels> {
        self.state.read(cx).bounds()
    }

    /// The cell holding `panel`, in window coordinates from the last paint.
    pub fn cell_bounds(&self, panel: &Arc<dyn PanelView>, cx: &App) -> Option<Bounds<Pixels>> {
        let ix = self.panels.iter().position(|p| p == panel)?;
        self.state.read(cx).panel_bounds(ix)
    }

    fn in_nested_area(&self, cx: &App) -> bool {
        self.panels.iter().any(|panel| {
            let view = panel.view();
            if let Ok(tabs) = view.clone().downcast::<TabPanel>() {
                return tabs.read(cx).in_nested_area(cx);
            }
            view.downcast::<StackPanel>()
                .is_ok_and(|stack| stack.read(cx).in_nested_area(cx))
        })
    }

    /// What the last paint drew each child at along the axis. A child the split doesn't draw
    /// is 0, whatever weight it still holds.
    pub fn solved_sizes(&self, cx: &App) -> Vec<Pixels> {
        let lone = self.is_last_panel(cx);
        let state = self.state.read(cx);

        self.panels
            .iter()
            .enumerate()
            .map(|(ix, panel)| {
                if !self.shows(panel, lone, cx) {
                    return Pixels::ZERO;
                }

                // Before a first paint there are no bounds, so the stored size stands in.
                state
                    .panel_bounds(ix)
                    .map(|bounds| bounds.size.along(self.axis))
                    .filter(|size| *size > Pixels::ZERO)
                    .or_else(|| state.sizes().get(ix).copied())
                    .unwrap_or(Pixels::ZERO)
            })
            .collect()
    }

    /// An empty group is drawn at no size, except the lone one in a nested area, which stays
    /// as the place to fill.
    fn shows(&self, panel: &Arc<dyn PanelView>, lone: bool, cx: &App) -> bool {
        panel.visible(cx)
            || lone
                && panel
                    .view()
                    .downcast::<TabPanel>()
                    .is_ok_and(|tabs| tabs.read(cx).empty_in_nested_area(cx))
    }

    pub fn shares(&self, cx: &App) -> Shares {
        self.state.read(cx).shares()
    }

    pub fn restore_shares(&mut self, shares: &Shares, cx: &mut Context<Self>) -> bool {
        self.state.update(cx, |state, cx| state.restore(shares, cx))
    }

    pub(crate) fn index_of_panel(&self, panel: Arc<dyn PanelView>) -> Option<usize> {
        self.panels.iter().position(|p| p == &panel)
    }

    fn assert_panel_is_valid(&self, panel: &Arc<dyn PanelView>) {
        assert!(
            panel.view().downcast::<TabPanel>().is_ok()
                || panel.view().downcast::<StackPanel>().is_ok(),
            "Panel must be a `TabPanel` or `StackPanel`"
        );
    }

    pub fn add_panel(
        &mut self,
        panel: Arc<dyn PanelView>,
        size: Option<Pixels>,
        dock_area: WeakEntity<DockArea>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.insert_panel(panel, self.panels.len(), size, dock_area, window, cx);
    }

    pub fn add_panel_at(
        &mut self,
        panel: Arc<dyn PanelView>,
        placement: Placement,
        size: Option<Pixels>,
        dock_area: WeakEntity<DockArea>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.insert_panel_at(
            panel,
            self.panels_len(),
            placement,
            size,
            dock_area,
            window,
            cx,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn insert_panel_at(
        &mut self,
        panel: Arc<dyn PanelView>,
        ix: usize,
        placement: Placement,
        size: Option<Pixels>,
        dock_area: WeakEntity<DockArea>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match placement {
            Placement::Top | Placement::Left => {
                self.insert_panel_before(panel, ix, size, dock_area, window, cx)
            }
            Placement::Right | Placement::Bottom => {
                self.insert_panel_after(panel, ix, size, dock_area, window, cx)
            }
        }
    }

    pub fn insert_panel_before(
        &mut self,
        panel: Arc<dyn PanelView>,
        ix: usize,
        size: Option<Pixels>,
        dock_area: WeakEntity<DockArea>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.insert_panel(panel, ix, size, dock_area, window, cx);
    }

    pub fn insert_panel_after(
        &mut self,
        panel: Arc<dyn PanelView>,
        ix: usize,
        size: Option<Pixels>,
        dock_area: WeakEntity<DockArea>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.insert_panel(panel, ix + 1, size, dock_area, window, cx);
    }

    fn insert_panel(
        &mut self,
        panel: Arc<dyn PanelView>,
        ix: usize,
        size: Option<Pixels>,
        dock_area: WeakEntity<DockArea>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.assert_panel_is_valid(&panel);

        if let Some(_) = self.index_of_panel(panel.clone()) {
            return;
        }

        let view = cx.entity().clone();
        window.defer(cx, {
            let panel = panel.clone();

            move |window, cx| {
                if let Ok(tab_panel) = panel.view().downcast::<TabPanel>() {
                    tab_panel.update(cx, |tab_panel, _| tab_panel.set_parent(view.downgrade()));
                } else if let Ok(stack_panel) = panel.view().downcast::<Self>() {
                    stack_panel.update(cx, |stack_panel, _| {
                        stack_panel.parent = Some(view.downgrade())
                    });
                }

                _ = dock_area.update(cx, |this, cx| {
                    if let Ok(tab_panel) = panel.view().downcast::<TabPanel>() {
                        this.subscribe_panel(&tab_panel, window, cx);
                    } else if let Ok(stack_panel) = panel.view().downcast::<Self>() {
                        this.subscribe_panel(&stack_panel, window, cx);
                    }
                });
            }
        });

        let ix = if ix > self.panels.len() {
            self.panels.len()
        } else {
            ix
        };

        let size = match size {
            Some(size) => size,
            None => {
                let state = self.state.read(cx);
                (state.container_size() / (state.sizes().len() + 1) as f32).max(PANEL_MIN_SIZE)
            }
        };

        self.panels.insert(ix, panel.clone());
        self.state.update(cx, |state, cx| {
            state.insert_panel(Some(size), Some(ix), cx);
        });
        cx.emit(PanelEvent::LayoutChanged);
        cx.notify();
    }

    pub fn move_panel(&mut self, from_ix: usize, to_ix: usize, cx: &mut Context<Self>) {
        if from_ix == to_ix || from_ix >= self.panels.len() || to_ix >= self.panels.len() {
            return;
        }
        let panel = self.panels.remove(from_ix);
        self.panels.insert(to_ix, panel);
        self.state.update(cx, |state, cx| {
            state.move_panel(from_ix, to_ix, cx);
        });
        cx.emit(PanelEvent::LayoutChanged);
        cx.notify();
    }

    pub fn lift_panel(
        &mut self,
        ix: usize,
        dock_area: WeakEntity<DockArea>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(parent) = self.parent() else {
            return;
        };
        let Some(panel) = self.panels.get(ix).cloned() else {
            return;
        };
        let this: Arc<dyn PanelView> = Arc::new(cx.entity().clone());
        let Some(parent_ix) = parent.read(cx).index_of_panel(this) else {
            return;
        };
        self.panels.remove(ix);
        self.state
            .update(cx, |state, cx| state.remove_panel(ix, cx));

        parent.update(cx, |parent, cx| {
            parent.insert_panel_after(panel, parent_ix, None, dock_area, window, cx);
        });
        cx.emit(PanelEvent::LayoutChanged);
        self.remove_self_if_empty(window, cx);
        cx.notify();
    }

    pub fn remove_panel(
        &mut self,
        panel: Arc<dyn PanelView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ix) = self.index_of_panel(panel.clone()) else {
            return;
        };

        self.panels.remove(ix);
        self.state.update(cx, |state, cx| {
            state.remove_panel(ix, cx);
        });

        cx.emit(PanelEvent::LayoutChanged);
        self.remove_self_if_empty(window, cx);
    }

    pub(super) fn replace_panel(
        &mut self,
        old_panel: Arc<dyn PanelView>,
        new_panel: Entity<StackPanel>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(ix) = self.index_of_panel(old_panel.clone()) {
            self.panels[ix] = Arc::new(new_panel.clone());

            let panel_state = ResizablePanelState::default();
            self.state.update(cx, |state, cx| {
                state.replace_panel(ix, panel_state, cx);
            });
            cx.emit(PanelEvent::LayoutChanged);
        }
    }

    pub(crate) fn remove_self_if_empty(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_root() {
            return;
        }

        if !self.panels.is_empty() {
            return;
        }

        let view = cx.entity().clone();
        if let Some(parent) = self.parent.as_ref() {
            _ = parent.update(cx, |parent, cx| {
                parent.remove_panel(Arc::new(view.clone()), window, cx);
            });
        }

        cx.emit(PanelEvent::LayoutChanged);
        cx.notify();
    }

    pub(super) fn left_top_tab_panel(
        &self,
        check_parent: bool,
        cx: &App,
    ) -> Option<Entity<TabPanel>> {
        if check_parent {
            if let Some(parent) = self.parent.as_ref().and_then(|parent| parent.upgrade()) {
                if let Some(panel) = parent.read(cx).left_top_tab_panel(true, cx) {
                    return Some(panel);
                }
            }
        }

        let first_panel = self.panels.first();
        if let Some(view) = first_panel {
            if let Ok(tab_panel) = view.view().downcast::<TabPanel>() {
                Some(tab_panel)
            } else if let Ok(stack_panel) = view.view().downcast::<StackPanel>() {
                stack_panel.read(cx).left_top_tab_panel(false, cx)
            } else {
                None
            }
        } else {
            None
        }
    }

    pub(super) fn right_top_tab_panel(
        &self,
        check_parent: bool,
        cx: &App,
    ) -> Option<Entity<TabPanel>> {
        if check_parent {
            if let Some(parent) = self.parent.as_ref().and_then(|parent| parent.upgrade()) {
                if let Some(panel) = parent.read(cx).right_top_tab_panel(true, cx) {
                    return Some(panel);
                }
            }
        }

        let panel = if self.axis.is_vertical() {
            self.panels.first()
        } else {
            self.panels.last()
        };

        if let Some(view) = panel {
            if let Ok(tab_panel) = view.view().downcast::<TabPanel>() {
                Some(tab_panel)
            } else if let Ok(stack_panel) = view.view().downcast::<StackPanel>() {
                stack_panel.read(cx).right_top_tab_panel(false, cx)
            } else {
                None
            }
        } else {
            None
        }
    }

    pub(super) fn remove_all_panels(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.panels.clear();
        self.state.update(cx, |state, cx| {
            state.clear();
            cx.notify();
        });
    }

    pub(super) fn set_axis(&mut self, axis: Axis, _: &mut Window, cx: &mut Context<Self>) {
        self.axis = axis;
        cx.notify();
    }
}

impl Focusable for StackPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}
impl EventEmitter<PanelEvent> for StackPanel {}
impl EventEmitter<DismissEvent> for StackPanel {}
impl Render for StackPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let parent = self.parent.as_ref().and_then(|parent| parent.upgrade());
        let watched: Vec<&dyn Watched> = parent.iter().map(|p| p as &dyn Watched).collect();
        self.watch.sync(cx.entity_id(), &watched, cx);

        let lone = self.is_last_panel(cx);

        h_flex()
            .size_full()
            .overflow_hidden()
            // `background`, not `tab_bar`: the palette drops it when surfaces go translucent.
            .when(!self.in_nested_area(cx), |d| d.bg(cx.theme().background))
            .child(
                ResizablePanelGroup::new("stack-panel-group")
                    .with_state(&self.state)
                    .axis(self.axis)
                    .seams_override(self.seams)
                    .children(self.panels.clone().into_iter().map(|panel| {
                        resizable_panel()
                            .size_range(
                                panel.min_size(cx).along(self.axis)
                                    ..panel.max_size(cx).along(self.axis),
                            )
                            .child(
                                panel
                                    .view()
                                    .cached(StyleRefinement::default().absolute().size_full()),
                            )
                            .visible(self.shows(&panel, lone, cx))
                    })),
            )
    }
}
