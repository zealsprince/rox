use super::*;

impl TabPanel {
    pub(super) fn placement_for(
        position: Point<Pixels>,
        bounds: Bounds<Pixels>,
    ) -> Option<Placement> {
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

    pub(super) fn on_panel_drag_move(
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

    pub(super) fn arm_move(
        &mut self,
        at: Point<Pixels>,
        panel: Arc<dyn PanelView>,
        button: MouseButton,
        cx: &mut Context<Self>,
    ) {
        self.pending_middle_drag = Some((at, panel, button));
        cx.notify();
    }

    pub(super) fn disarm_move(&mut self, cx: &mut Context<Self>) {
        if self.pending_middle_drag.take().is_some() {
            cx.notify();
        }
    }

    pub(super) fn armed_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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

    pub(super) fn on_move_release(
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

    pub(super) fn on_drop(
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
        crate::panel_dropped(cx);
    }

    pub(super) fn split_panel(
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
}
