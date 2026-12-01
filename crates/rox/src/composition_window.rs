use std::sync::Arc;

use gpui::{
    AnyElement, AnyWindowHandle, App, Axis, Bounds, Context, Div, ElementId, Entity, FocusHandle,
    Global, Pixels, ScrollHandle, SharedString, Styled, Subscription, WeakEntity, Window,
    WindowHandle, div, prelude::*, px, size,
};
use gpui_component::Root;
use gpui_component::scroll::Scrollbar;

use crate::panel_settings;
use crate::workspace::Workspace;
use rox_core::settings::{self, LayoutSize, Settings};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_dock::{DockArea, DockEvent, PanelView, StackPanel, TabPanel};
use rox_panel_api::panel::{self, AppState};
use rox_panel_kit::ui::{icon_button, small_button};

const MIN: gpui::Size<Pixels> = gpui::Size {
    width: px(420.),
    height: px(360.),
};

const TREE_ROW_GROUP: &str = "tree-row";

/// Undo's binding reaches the tree through this, since neither window around it is a workspace.
pub(crate) const LAYOUT_TREE_CONTEXT: &str = "LayoutTree";

struct OpenComposition {
    handle: WindowHandle<Root>,
    workspace: WeakEntity<Workspace>,
}

impl Global for OpenComposition {}

pub fn open(
    state: AppState,
    workspace: WeakEntity<Workspace>,
    workspace_window: AnyWindowHandle,
    dock: Entity<DockArea>,
    cx: &mut App,
) {
    cx.defer(move |cx| open_now(state, workspace, workspace_window, dock, cx));
}

fn open_now(
    state: AppState,
    workspace: WeakEntity<Workspace>,
    workspace_window: AnyWindowHandle,
    dock: Entity<DockArea>,
    cx: &mut App,
) {
    if let Some(open) = cx.try_global::<OpenComposition>() {
        let (handle, same) = (open.handle, open.workspace == workspace);
        let reached = handle.update(cx, |_, window, _| {
            if same {
                window.activate_window();
            } else {
                window.remove_window();
            }
        });
        if same && reached.is_ok() {
            return;
        }
    }

    let (width, height) = Settings::load()
        .windows
        .composition
        .filter(|s| s.width >= f32::from(MIN.width) && s.height >= f32::from(MIN.height))
        .map(|s| (s.width, s.height))
        .unwrap_or((520., 560.));
    let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
    let player = state.player.entity_id();
    let target = workspace.clone();
    let handle = panel::open_child_window(
        cx,
        || rox_i18n::t!("composition-window-title"),
        bounds,
        Some(MIN),
        move |window, cx| {
            cx.new(|cx| CompositionWindow::new(player, target, workspace_window, dock, window, cx))
        },
    );
    cx.set_global(OpenComposition { handle, workspace });
}

struct CompositionWindow {
    player: gpui::EntityId,
    view: Entity<CompositionView>,
    scroll: ScrollHandle,
}

impl CompositionWindow {
    fn new(
        player: gpui::EntityId,
        workspace: WeakEntity<Workspace>,
        workspace_window: AnyWindowHandle,
        dock: Entity<DockArea>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // The OS close button never runs remove_window.
        window.on_window_should_close(cx, |window, _| {
            let frame = window.window_bounds().get_bounds();
            Settings::update(move |s| {
                s.windows.composition = Some(LayoutSize {
                    width: frame.size.width.into(),
                    height: frame.size.height.into(),
                });
            });
            true
        });

        let view = cx.new(|cx| CompositionView::new(workspace, workspace_window, &dock, cx));
        CompositionWindow {
            player,
            view,
            scroll: ScrollHandle::new(),
        }
    }
}

impl Render for CompositionWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        palette::note_focus(self.player, window.is_window_active(), cx);

        // Built inside the closure, or it reads the palette before the tint.
        panel::window_body(self.player, || {
            div()
                .size_full()
                .relative()
                .bg(palette::bg_elevated())
                .text_color(palette::text_bright())
                .text_sm()
                .child(
                    div()
                        .id("composition")
                        .size_full()
                        .p(tokens::SPACE_MD)
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll)
                        .child(self.view.clone()),
                )
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .child(Scrollbar::vertical(&self.scroll)),
                )
                .into_any_element()
        })
    }
}

pub(crate) struct CompositionView {
    workspace: WeakEntity<Workspace>,
    workspace_window: AnyWindowHandle,
    focus: FocusHandle,
    _dock_changes: Vec<Subscription>,
}

impl CompositionView {
    pub(crate) fn new(
        workspace: WeakEntity<Workspace>,
        workspace_window: AnyWindowHandle,
        dock: &Entity<DockArea>,
        cx: &mut Context<Self>,
    ) -> Self {
        let _dock_changes = vec![
            cx.subscribe(dock, |_, _, event: &DockEvent, cx| {
                if matches!(event, DockEvent::LayoutChanged) {
                    cx.notify();
                }
            }),
            cx.observe(dock, |_, _, cx| cx.notify()),
        ];

        CompositionView {
            workspace,
            workspace_window,
            focus: cx.focus_handle(),
            _dock_changes,
        }
    }

    fn tree(&self, workspace: &Entity<Workspace>, cx: &mut Context<Self>) -> Div {
        let dock = workspace.read(cx).dock().clone();
        let root = dock.read(cx).items().view();

        let mut rows = Vec::new();
        self.tree_rows(root, 0, TreeSlot::Root, &dock.downgrade(), &mut rows, cx);
        div().flex().flex_col().children(rows)
    }

    fn convert_row(&self, workspace: &Entity<Workspace>, cx: &mut Context<Self>) -> Div {
        let (canvas, empty) = {
            let ws = workspace.read(cx);
            (ws.dock_is_one_canvas(cx), ws.dock_is_empty(cx))
        };
        let note = |text: SharedString| {
            div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(text)
        };

        let row = div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_XS)
            .pb(tokens::SPACE_MD)
            .mb(tokens::SPACE_SM)
            .border_b_1()
            .border_color(palette::border())
            .child(div().child(rox_i18n::t!("composition-convert-title")));

        if canvas {
            return row.child(note(rox_i18n::t!("composition-convert-done")));
        }

        let row = row.child(note(rox_i18n::t!("composition-convert-body")));
        if empty {
            return row.child(note(rox_i18n::t!("composition-convert-empty")));
        }

        let workspace = workspace.downgrade();
        let workspace_window = self.workspace_window;
        row.child(note(rox_i18n::t!("composition-convert-undo")))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .pt(tokens::SPACE_XS)
                    .child(small_button(
                        rox_i18n::t!("composition-convert-button"),
                        icons::LAYERS,
                        false,
                        move |_, _, cx| {
                            let workspace = workspace.clone();
                            workspace_window
                                .update(cx, |_, window, cx| {
                                    workspace
                                        .update(cx, |ws, cx| {
                                            ws.convert_layout_to_canvas(window, cx)
                                        })
                                        .ok();
                                })
                                .ok();
                        },
                    )),
            )
    }

    fn tree_rows(
        &self,
        node: Arc<dyn PanelView>,
        depth: usize,
        slot: TreeSlot,
        dock: &WeakEntity<DockArea>,
        rows: &mut Vec<AnyElement>,
        cx: &mut Context<Self>,
    ) {
        let view = node.view();
        if let Ok(stack) = view.clone().downcast::<StackPanel>() {
            let (axis, children, seams_override) = {
                let stack = stack.read(cx);
                (stack.axis(), stack.panels().to_vec(), stack.seams())
            };

            let effective = seams_override.unwrap_or_else(settings::seams);
            let seams_stack = stack.clone();
            let seams_button = icon_button(
                if effective {
                    icons::COLUMNS_2
                } else {
                    icons::SQUARE_DASHED
                },
                false,
                cx.listener(move |_, _, _, cx| {
                    let next = !effective;
                    let value = (next != settings::seams()).then_some(next);
                    seams_stack.update(cx, |stack, cx| stack.set_seams(value, cx));
                    cx.notify();
                }),
            );
            let controls = div()
                .flex()
                .flex_row()
                .items_center()
                .child(if seams_override.is_some() {
                    seams_button
                } else {
                    reveal(seams_button)
                })
                .children(self.move_controls(&slot, cx))
                .into_any_element();
            rows.push(chrome_row(
                rows.len(),
                depth,
                match axis {
                    Axis::Horizontal => rox_i18n::t_static("settings-workspace-tree-split-row"),
                    Axis::Vertical => rox_i18n::t_static("settings-workspace-tree-split-column"),
                },
                Some(controls),
            ));
            let len = children.len();
            for (ix, child) in children.into_iter().enumerate() {
                let child_slot = TreeSlot::Stack {
                    stack: stack.clone(),
                    dock: dock.clone(),
                    ix,
                    len,
                };
                self.tree_rows(child, depth + 1, child_slot, dock, rows, cx);
            }
            return;
        }
        if let Ok(tabs) = view.downcast::<TabPanel>() {
            let children = tabs.read(cx).panels().to_vec();

            if let [only] = children.as_slice() {
                self.panel_rows(only.clone(), depth, slot, Some(&tabs), rows, cx);
                return;
            }
            rows.push(chrome_row(
                rows.len(),
                depth,
                rox_i18n::t_static("settings-workspace-tree-tabs"),
                self.move_controls(&slot, cx),
            ));
            let len = children.len();
            for (ix, child) in children.into_iter().enumerate() {
                let child_slot = TreeSlot::Tabs {
                    tabs: tabs.clone(),
                    ix,
                    len,
                };
                self.panel_rows(child, depth + 1, child_slot, Some(&tabs), rows, cx);
            }
            return;
        }
        self.panel_rows(node, depth, slot, None, rows, cx);
    }

    fn panel_rows(
        &self,
        panel: Arc<dyn PanelView>,
        depth: usize,
        slot: TreeSlot,
        group: Option<&Entity<TabPanel>>,
        rows: &mut Vec<AnyElement>,
        cx: &mut Context<Self>,
    ) {
        let children = crate::composite::hosted_children(&panel, cx);
        let grids = crate::composite::hosted_docks(&panel, cx);
        rows.push(self.panel_row(rows.len(), panel, depth, slot, group, cx));

        for (name, grid) in grids.into_iter().flatten() {
            rows.push(chrome_row(
                rows.len(),
                depth + 1,
                rox_i18n::t!("canvas-tree-grid", name = name),
                None,
            ));
            let root = grid.read(cx).items().view();
            self.tree_rows(root, depth + 2, TreeSlot::Root, &grid.downgrade(), rows, cx);
        }
        if let Some(children) = children {
            for child in children {
                match child {
                    Some(child) => {
                        self.panel_rows(child, depth + 1, TreeSlot::Hosted, None, rows, cx)
                    }
                    None => rows.push(chrome_row(
                        rows.len(),
                        depth + 1,
                        rox_i18n::t_static("settings-workspace-tree-empty-slot"),
                        None,
                    )),
                }
            }
        }
    }

    fn panel_row(
        &self,
        ix: usize,
        panel: Arc<dyn PanelView>,
        depth: usize,
        slot: TreeSlot,
        group: Option<&Entity<TabPanel>>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let type_name = panel::display_name(panel.panel_name(cx));
        let name: SharedString = match panel.tab_name(cx) {
            Some(custom) => format!("{custom} ({type_name})").into(),
            None => type_name.into(),
        };
        let hosted = matches!(slot, TreeSlot::Hosted);
        let locked = panel.locked(cx);
        let lock_panel = panel.clone();
        let removable = group
            .filter(|_| panel.closable(cx))
            .map(|group| (panel.clone(), group.downgrade()));
        div()
            .id(ElementId::NamedInteger("tree-row".into(), ix as u64))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(tokens::SPACE_MD)
            .pl(indent(depth))
            .group(TREE_ROW_GROUP)
            .child(div().min_w_0().truncate().child(name))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .children(self.move_controls(&slot, cx))
                    .when(!hosted, |d| {
                        let button = icon_button(
                            if locked {
                                icons::LOCK
                            } else {
                                icons::LOCK_OPEN
                            },
                            false,
                            cx.listener(move |_, _, _, cx| {
                                panel_settings::toggle_locked_for_view(&lock_panel, cx);
                                cx.notify();
                            }),
                        );

                        d.child(if locked { button } else { reveal(button) })
                    })
                    .child(reveal(icon_button(
                        icons::SETTINGS,
                        false,
                        move |_, _, cx| {
                            panel_settings::open_for_view(&panel, cx);
                        },
                    )))
                    .when_some(removable, |d, (panel, group)| {
                        d.child(reveal(icon_button(
                            icons::CLOSE,
                            false,
                            cx.listener(move |this, _, window, cx| {
                                this.focus.focus(window);
                                this.remove(panel.clone(), group.clone(), cx);
                            }),
                        )))
                    }),
            )
            .into_any_element()
    }

    /// The same close a tab's menu runs, so a locked panel still asks first.
    fn remove(
        &self,
        panel: Arc<dyn PanelView>,
        group: WeakEntity<TabPanel>,
        cx: &mut Context<Self>,
    ) {
        self.workspace_window
            .update(cx, |_, window, cx| remove_row(panel, group, window, cx))
            .ok();
        cx.notify();
    }

    fn move_controls(&self, slot: &TreeSlot, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (ix, len) = match slot {
            TreeSlot::Stack { ix, len, .. } | TreeSlot::Tabs { ix, len, .. } => (*ix, *len),
            TreeSlot::Root | TreeSlot::Hosted => return None,
        };
        let lift = self.lift_button(slot, cx);
        let up = self.move_button(slot, icons::ARROW_UP, ix == 0, ix.wrapping_sub(1), cx);
        let down = self.move_button(slot, icons::ARROW_DOWN, ix + 1 >= len, ix + 1, cx);
        Some(
            reveal(div())
                .flex()
                .flex_row()
                .items_center()
                .child(lift)
                .child(up)
                .child(down)
                .into_any_element(),
        )
    }

    fn lift_button(&self, slot: &TreeSlot, cx: &mut Context<Self>) -> AnyElement {
        match slot {
            TreeSlot::Stack {
                stack, dock, ix, ..
            } => {
                let dock = dock.upgrade().map(|dock| dock.downgrade());
                let inert = dock.is_none() || stack.read(cx).parent().is_none();
                let stack = stack.clone();
                let from = *ix;
                icon_button(
                    icons::ARROW_LEFT,
                    inert,
                    cx.listener(move |this, _, _, cx| {
                        let Some(dock) = dock.clone() else {
                            return;
                        };
                        this.workspace_window
                            .update(cx, |_, window, cx| {
                                stack.update(cx, |stack, cx| {
                                    stack.lift_panel(from, dock, window, cx)
                                });
                            })
                            .ok();
                        cx.notify();
                    }),
                )
                .into_any_element()
            }
            TreeSlot::Tabs { tabs, ix, .. } => {
                let tabs = tabs.clone();
                let from = *ix;
                icon_button(
                    icons::ARROW_LEFT,
                    false,
                    cx.listener(move |this, _, _, cx| {
                        this.workspace_window
                            .update(cx, |_, window, cx| {
                                tabs.update(cx, |tabs, cx| tabs.lift_panel(from, window, cx));
                            })
                            .ok();
                        cx.notify();
                    }),
                )
                .into_any_element()
            }
            TreeSlot::Root | TreeSlot::Hosted => div().into_any_element(),
        }
    }

    fn move_button(
        &self,
        slot: &TreeSlot,
        icon: &'static str,
        inert: bool,
        to_ix: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match slot {
            TreeSlot::Stack { stack, ix, .. } => {
                let stack = stack.clone();
                let from = *ix;
                icon_button(
                    icon,
                    inert,
                    cx.listener(move |_, _, _, cx| {
                        stack.update(cx, |stack, cx| stack.move_panel(from, to_ix, cx));
                        cx.notify();
                    }),
                )
                .into_any_element()
            }
            TreeSlot::Tabs { tabs, ix, .. } => {
                let tabs = tabs.clone();
                let from = *ix;
                icon_button(
                    icon,
                    inert,
                    cx.listener(move |_, _, _, cx| {
                        tabs.update(cx, |tabs, cx| tabs.move_panel(from, to_ix, cx));
                        cx.notify();
                    }),
                )
                .into_any_element()
            }
            TreeSlot::Root | TreeSlot::Hosted => div().into_any_element(),
        }
    }
}

impl Render for CompositionView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hint = div()
            .text_xs()
            .text_color(palette::text_muted())
            .child(rox_i18n::t!("settings-workspace-composition-hint"));
        let body = div()
            .track_focus(&self.focus)
            .key_context(LAYOUT_TREE_CONTEXT)
            .flex()
            .flex_col()
            .gap(tokens::SPACE_XS);

        match self.workspace.upgrade() {
            Some(workspace) => body
                .child(self.convert_row(&workspace, cx))
                .child(hint)
                .child(self.tree(&workspace, cx)),
            None => body.child(hint).child(
                div()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("settings-workspace-composition-closed")),
            ),
        }
    }
}

fn remove_row(
    panel: Arc<dyn PanelView>,
    group: WeakEntity<TabPanel>,
    window: &mut Window,
    cx: &mut App,
) {
    if panel.locked(cx) {
        rox_panel_api::openers::confirm_close_locked(panel, group, window, cx);
        return;
    }

    if let Some(group) = group.upgrade() {
        group.update(cx, |group, cx| group.remove_panel(panel, window, cx));
    }
}

fn reveal<E: Styled + InteractiveElement>(control: E) -> E {
    control
        .opacity(0.)
        .group_hover(TREE_ROW_GROUP, |style| style.opacity(1.))
}

fn indent(depth: usize) -> Pixels {
    px(14. * depth as f32)
}

#[derive(Clone)]
enum TreeSlot {
    Root,
    Stack {
        stack: Entity<StackPanel>,
        dock: WeakEntity<DockArea>,
        ix: usize,
        len: usize,
    },
    Tabs {
        tabs: Entity<TabPanel>,
        ix: usize,
        len: usize,
    },
    Hosted,
}

fn chrome_row(
    ix: usize,
    depth: usize,
    label: impl Into<SharedString>,
    controls: Option<AnyElement>,
) -> AnyElement {
    div()
        .id(ElementId::NamedInteger("tree-row".into(), ix as u64))
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(tokens::SPACE_MD)
        .py(tokens::SPACE_XS)
        .pl(indent(depth))
        .group(TREE_ROW_GROUP)
        .text_xs()
        .text_color(palette::text_muted())
        .child(label.into())
        .when_some(controls, |d, controls| d.child(controls))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    use gpui::{EventEmitter, FocusHandle, Focusable, TestAppContext};
    use rox_dock::{DockItem, Panel, PanelEvent, PanelInfo, PanelState, register_panel};

    struct Stub(FocusHandle, u32);

    impl EventEmitter<PanelEvent> for Stub {}

    impl Focusable for Stub {
        fn focus_handle(&self, _: &App) -> FocusHandle {
            self.0.clone()
        }
    }

    impl Render for Stub {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    impl Panel for Stub {
        fn panel_name(&self) -> &'static str {
            "TreeStub"
        }

        fn dump(&self, _: &App) -> PanelState {
            let mut state = PanelState::new(self);
            state.info = PanelInfo::panel(serde_json::json!(self.1));
            state
        }
    }

    struct Host;

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    fn stubs(group: &Entity<TabPanel>, cx: &App) -> Vec<u32> {
        group
            .read(cx)
            .panels()
            .iter()
            .filter_map(|panel| panel.view().downcast::<Stub>().ok())
            .map(|stub| stub.read(cx).1)
            .collect()
    }

    #[gpui::test]
    fn a_row_removed_from_the_tree_comes_back_on_undo(cx: &mut TestAppContext) {
        let window = cx.add_window(|_, _| Host);
        let (_area, group) = window
            .update(cx, |_, window, cx| {
                crate::workspace::closed::init(cx);
                register_panel(cx, "TreeStub", |_, _, info, _, cx| {
                    let n = match info {
                        PanelInfo::Panel(value) => value.as_u64().unwrap_or(0) as u32,
                        _ => 0,
                    };
                    Box::new(cx.new(|cx| Stub(cx.focus_handle(), n)))
                });

                let area = cx.new(|cx| DockArea::new("tree", None, window, cx));
                let weak = area.downgrade();
                let panels: Vec<Arc<dyn PanelView>> = (1..=3)
                    .map(|n| {
                        Arc::new(cx.new(|cx| Stub(cx.focus_handle(), n))) as Arc<dyn PanelView>
                    })
                    .collect();
                let tabs = DockItem::tabs(panels, &weak, window, cx);
                let DockItem::Tabs { view, .. } = &tabs else {
                    unreachable!();
                };
                let group = view.clone();
                let center = DockItem::split(Axis::Vertical, vec![tabs], &weak, window, cx);
                area.update(cx, |area, cx| area.set_center(center, window, cx));
                (area, group)
            })
            .unwrap();
        cx.run_until_parked();

        window
            .update(cx, |_, window, cx| {
                let second = group.read(cx).panels()[1].clone();
                remove_row(second, group.downgrade(), window, cx);
                assert_eq!(stubs(&group, cx), [1, 3]);
                assert_eq!(crate::workspace::closed::len(cx), 1);
            })
            .unwrap();

        cx.update(crate::workspace::closed::reopen_last);
        cx.run_until_parked();

        window
            .update(cx, |_, _, cx| {
                assert_eq!(stubs(&group, cx), [1, 2, 3]);
                assert_eq!(crate::workspace::closed::len(cx), 0);
            })
            .unwrap();
    }
}
