use std::collections::HashSet;
use std::sync::Arc;

use gpui::{
    AnyElement, AnyWindowHandle, App, Axis, Bounds, Context, Div, ElementId, Entity, EntityId,
    FocusHandle, Global, MouseExitEvent, Pixels, ScrollHandle, SharedString, Styled, Subscription,
    WeakEntity, Window, WindowHandle, canvas, div, prelude::*, px, size, svg,
};
use gpui_component::Root;
use gpui_component::scroll::Scrollbar;

pub(crate) mod outline;

use outline::{Node, RowKey};

use crate::panel_settings;
use crate::panels::renderer::RendererPanel;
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

const RAIL: Pixels = px(16.);

const SUMMARY_CHARS: usize = 28;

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
        rox_panel_api::windows::on_close(window, cx, |window, _| {
            let frame = window.window_bounds().get_bounds();
            Settings::update(move |s| {
                s.windows.composition = Some(LayoutSize {
                    width: frame.size.width.into(),
                    height: frame.size.height.into(),
                    ..Default::default()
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
    folded: HashSet<EntityId>,
    _dock_changes: Vec<Subscription>,
}

impl CompositionView {
    pub(crate) fn new(
        workspace: WeakEntity<Workspace>,
        workspace_window: AnyWindowHandle,
        dock: &Entity<DockArea>,
        cx: &mut Context<Self>,
    ) -> Self {
        let me = cx.entity_id();
        let _dock_changes = vec![
            cx.subscribe(dock, |_, _, event: &DockEvent, cx| {
                if matches!(event, DockEvent::LayoutChanged) {
                    cx.notify();
                }
            }),
            cx.observe(dock, |_, _, cx| cx.notify()),
            cx.on_release(move |_, cx| outline::hide(me, None, cx)),
        ];

        CompositionView {
            workspace,
            workspace_window,
            focus: cx.focus_handle(),
            folded: HashSet::new(),
            _dock_changes,
        }
    }

    fn tree(&self, workspace: &Entity<Workspace>, cx: &mut Context<Self>) -> Div {
        let dock = workspace.read(cx).dock().clone();
        div().flex().flex_col().children(self.build(&dock, cx).rows)
    }

    fn build(&self, dock: &Entity<DockArea>, cx: &mut Context<Self>) -> Out {
        let out = self.outline_rows(dock, cx);
        self.forget_gone(&out.seen, cx);
        out
    }

    fn hover(&self, key: RowKey, path: Vec<Node>, on: bool, cx: &mut Context<Self>) {
        let owner = cx.entity_id();
        if on {
            outline::show(owner, self.workspace.entity_id(), key, path, cx);
        } else {
            outline::hide(owner, Some(key), cx);
        }
    }

    fn outline_rows(&self, dock: &Entity<DockArea>, cx: &mut Context<Self>) -> Out {
        let root = dock.read(cx).items().view();
        let at = At {
            depth: 0,
            slot: TreeSlot::Root,
            place: None,
            path: vec![Node::Dock(dock.downgrade())],
        };

        let mut out = Out::default();
        self.tree_rows(root, at, &dock.downgrade(), &mut out, cx);
        out
    }

    fn forget_gone(&self, seen: &[RowInfo], cx: &mut Context<Self>) {
        let me = cx.entity_id();
        if let Some((owner, key)) = outline::current(cx)
            && owner == me
            && !seen.iter().any(|row| row.key == key)
        {
            cx.defer(move |cx| outline::hide(me, Some(key), cx));
        }
    }

    fn toggle_fold(&mut self, key: EntityId, cx: &mut Context<Self>) {
        if !self.folded.remove(&key) {
            self.folded.insert(key);
        }
        cx.notify();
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
        at: At,
        dock: &WeakEntity<DockArea>,
        out: &mut Out,
        cx: &mut Context<Self>,
    ) {
        let view = node.view();
        if let Ok(stack) = view.clone().downcast::<StackPanel>() {
            let (axis, children, seams_override) = {
                let stack = stack.read(cx);
                (stack.axis(), stack.panels().to_vec(), stack.seams())
            };
            let mut path = at.path.clone();
            path.push(Node::Stack(stack.downgrade()));

            // A one-child split draws only its child, which takes over its row and arrows.
            if let [only] = children.as_slice() {
                self.tree_rows(only.clone(), At { path, ..at }, dock, out, cx);
                return;
            }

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
                .children(self.move_controls(&at.slot, cx))
                .into_any_element();

            let key = stack.entity_id();
            let folded = self.folded.contains(&key);
            let foldable = !children.is_empty();
            self.push(
                out,
                Row {
                    depth: at.depth,
                    key: RowKey::Entity(key),
                    path: path.clone(),
                    icon: split_icon(axis),
                    name: split_name(axis, at.place),
                    muted: false,
                    fold: foldable.then_some((key, folded)),
                    summary: (foldable && folded)
                        .then(|| summary(&names_under(&node, panel_label, cx))),
                    count: Some(children.len()),
                    controls: Some(controls),
                },
                cx,
            );
            if folded {
                return;
            }

            let len = children.len();
            for (ix, child) in children.into_iter().enumerate() {
                let child_at = At {
                    depth: at.depth + 1,
                    slot: TreeSlot::Stack {
                        stack: stack.clone(),
                        dock: dock.clone(),
                        ix,
                        len,
                    },
                    place: Some((axis, Place::of(ix, len))),
                    path: path.clone(),
                };
                self.tree_rows(child, child_at, dock, out, cx);
            }
            return;
        }

        if let Ok(tabs) = view.downcast::<TabPanel>() {
            let (children, active) = {
                let tabs = tabs.read(cx);
                (tabs.panels().to_vec(), tabs.active_panel(cx))
            };
            let mut path = at.path.clone();
            path.push(Node::Tabs(tabs.downgrade()));

            if let [only] = children.as_slice() {
                self.panel_rows(only.clone(), At { path, ..at }, Some(&tabs), out, cx);
                return;
            }

            let name = match &active {
                Some(active) => rox_i18n::t!(
                    "settings-workspace-tree-tabs-showing",
                    name = panel_label(active, cx).to_string()
                ),
                None => rox_i18n::t!("settings-workspace-tree-tabs"),
            };
            let key = tabs.entity_id();
            let folded = self.folded.contains(&key);
            let foldable = !children.is_empty();
            let controls = self.move_controls(&at.slot, cx);
            self.push(
                out,
                Row {
                    depth: at.depth,
                    key: RowKey::Entity(key),
                    path: path.clone(),
                    icon: icons::PANEL_TOP,
                    name,
                    muted: false,
                    fold: foldable.then_some((key, folded)),
                    summary: (foldable && folded)
                        .then(|| summary(&names_under(&node, panel_label, cx))),
                    count: Some(children.len()),
                    controls,
                },
                cx,
            );
            if folded {
                return;
            }

            let len = children.len();
            for (ix, child) in children.into_iter().enumerate() {
                let mut child_path = path.clone();
                child_path.push(Node::Shown {
                    tabs: tabs.downgrade(),
                    panel: child.view().entity_id(),
                });
                let child_at = At {
                    depth: at.depth + 1,
                    slot: TreeSlot::Tabs {
                        tabs: tabs.clone(),
                        ix,
                        len,
                    },
                    place: None,
                    path: child_path,
                };
                self.panel_rows(child, child_at, Some(&tabs), out, cx);
            }
            return;
        }

        self.panel_rows(node, at, None, out, cx);
    }

    fn panel_rows(
        &self,
        panel: Arc<dyn PanelView>,
        at: At,
        group: Option<&Entity<TabPanel>>,
        out: &mut Out,
        cx: &mut Context<Self>,
    ) {
        let hosted = crate::composite::hosted_children(&panel, cx);
        let grids = crate::composite::hosted_docks(&panel, cx);
        let kids = hosted.as_ref().map_or(0, Vec::len) + grids.as_ref().map_or(0, Vec::len);

        let id = panel.view().entity_id();
        let folded = kids > 0 && self.folded.contains(&id);
        let controls = self.panel_controls(&panel, &at.slot, group, cx);

        // Without a name of its own the label already lists what the panel holds.
        let listed = panel.tab_name(cx).is_none();
        self.push(
            out,
            Row {
                depth: at.depth,
                key: RowKey::Entity(id),
                path: at.path.clone(),
                icon: panel_icon(&panel, cx),
                name: panel_label(&panel, cx),
                muted: false,
                fold: (kids > 0).then_some((id, folded)),
                summary: (folded && !listed).then(|| summary(&hosted_names(&panel, cx))),
                count: (kids > 0).then_some(kids),
                controls: Some(controls),
            },
            cx,
        );
        if folded {
            return;
        }

        for (name, grid) in grids.into_iter().flatten() {
            let root = grid.read(cx).items().view();
            let key = grid.entity_id();
            let grid_folded = self.folded.contains(&key);
            let mut path = at.path.clone();
            path.push(Node::Dock(grid.downgrade()));
            self.push(
                out,
                Row {
                    depth: at.depth + 1,
                    key: RowKey::Entity(key),
                    path: path.clone(),
                    icon: icons::LAYOUT_GRID,
                    name: rox_i18n::t!("canvas-tree-grid", name = name),
                    muted: false,
                    fold: Some((key, grid_folded)),
                    summary: grid_folded.then(|| summary(&names_under(&root, panel_label, cx))),
                    count: None,
                    controls: None,
                },
                cx,
            );
            if grid_folded {
                continue;
            }

            let grid_at = At {
                depth: at.depth + 2,
                slot: TreeSlot::Root,
                place: None,
                path,
            };
            self.tree_rows(root, grid_at, &grid.downgrade(), out, cx);
        }

        for (ix, child) in hosted.into_iter().flatten().enumerate() {
            let mut path = at.path.clone();
            path.push(Node::Cell { host: id, ix });
            match child {
                Some(child) => {
                    let child_at = At {
                        depth: at.depth + 1,
                        slot: TreeSlot::Hosted,
                        place: None,
                        path,
                    };
                    self.panel_rows(child, child_at, None, out, cx);
                }

                None => self.push(
                    out,
                    Row {
                        depth: at.depth + 1,
                        key: RowKey::Slot(id, ix),
                        path,
                        icon: icons::SQUARE_DASHED,
                        name: rox_i18n::t!("settings-workspace-tree-empty-slot"),
                        muted: true,
                        fold: None,
                        summary: None,
                        count: None,
                        controls: None,
                    },
                    cx,
                ),
            }
        }
    }

    fn panel_controls(
        &self,
        panel: &Arc<dyn PanelView>,
        slot: &TreeSlot,
        group: Option<&Entity<TabPanel>>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let hosted = matches!(slot, TreeSlot::Hosted);
        let locked = panel.locked(cx);
        let lock_panel = panel.clone();
        let settings_panel = panel.clone();
        let removable = group
            .filter(|_| panel.closable(cx))
            .map(|group| (panel.clone(), group.downgrade()));

        div()
            .flex()
            .flex_row()
            .items_center()
            .children(self.move_controls(slot, cx))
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
                    panel_settings::open_for_view(&settings_panel, cx);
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
            })
            .into_any_element()
    }

    fn push(&self, out: &mut Out, row: Row, cx: &mut Context<Self>) {
        out.seen.push(RowInfo {
            depth: row.depth,
            key: row.key,
            path: row.path.clone(),
            name: row.name.clone(),
            summary: row.summary.as_ref().map(Summary::text),
            count: row.count,
            folded: row.fold.map(|(_, folded)| folded),
        });
        let ix = out.rows.len();
        out.rows.push(self.row(ix, row, cx));
    }

    fn row(&self, ix: usize, row: Row, cx: &mut Context<Self>) -> AnyElement {
        let key = row.key;
        let path = row.path;
        let folded = row.fold.is_some_and(|(_, folded)| folded);

        let chevron = div()
            .w(RAIL)
            .flex_none()
            .flex()
            .flex_row()
            .justify_center()
            .when(row.fold.is_some(), |d| {
                d.child(
                    svg()
                        .path(if folded {
                            icons::CHEVRON_RIGHT
                        } else {
                            icons::CHEVRON_DOWN
                        })
                        .size_3()
                        .text_color(palette::text_muted()),
                )
            });

        let label = div()
            .min_w_0()
            .truncate()
            .when(row.muted, |d| d.text_color(palette::text_muted()))
            .child(row.name);

        let filler = match row.summary.filter(|_| folded) {
            Some(summary) => div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_row()
                .gap(tokens::SPACE_XS)
                .text_xs()
                .text_color(palette::text_muted())
                .child(div().min_w_0().truncate().child(summary.names))
                .children(summary.more.map(|more| div().flex_none().child(more))),
            None => div().flex_1(),
        };
        let count = row
            .count
            .filter(|_| !folded && row.fold.is_some())
            .map(|count| {
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(palette::text_faint())
                    .child(SharedString::from(count.to_string()))
            });

        let head = div()
            .id("head")
            .flex_1()
            .min_w_0()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .py(px(3.))
            .pr(tokens::SPACE_XS)
            .child(chevron)
            .child(
                svg()
                    .path(row.icon)
                    .size_3p5()
                    .flex_none()
                    .text_color(palette::text_muted()),
            )
            .child(label)
            .children(count)
            .child(filler)
            .when_some(row.fold, |d, (fold_key, _)| {
                d.cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_fold(fold_key, cx)))
            });

        div()
            .id(ElementId::NamedInteger("tree-row".into(), ix as u64))
            .flex()
            .flex_row()
            .rounded(tokens::RADIUS)
            .group(TREE_ROW_GROUP)
            .hover(|style| style.bg(palette::bg_control_hover()))
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                this.hover(key, path.clone(), *hovered, cx);
            }))
            .child(rails(row.depth))
            .child(head)
            .children(row.controls.map(|controls| {
                div()
                    .relative()
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .child(controls)
            }))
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
            // Laid over the end of the label, which keeps their room until the row is hovered. The
            // row's hover fill is translucent, so the page's ground goes under it.
            reveal(div())
                .absolute()
                .right_full()
                .top_0()
                .h_full()
                .bg(palette::bg_elevated_opaque())
                .child(
                    div()
                        .h_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .bg(palette::bg_control_hover())
                        .child(lift)
                        .child(up)
                        .child(down),
                )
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

        // Hover listeners only hear moves, so leaving the window has to clear the outline here.
        let me = cx.entity_id();
        let exit = canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                window.on_mouse_event(move |_: &MouseExitEvent, _, _, cx| {
                    outline::hide(me, None, cx);
                });
            },
        )
        .absolute()
        .size_0();

        let body = div()
            .track_focus(&self.focus)
            .key_context(LAYOUT_TREE_CONTEXT)
            .flex()
            .flex_col()
            .gap(tokens::SPACE_XS)
            .child(exit);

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

#[derive(Clone)]
struct At {
    depth: usize,
    slot: TreeSlot,
    place: Option<(Axis, Place)>,
    path: Vec<Node>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Place {
    First,
    Middle,
    Nth(usize),
    Last,
}

impl Place {
    fn of(ix: usize, len: usize) -> Place {
        match ix {
            0 => Place::First,
            ix if ix + 1 >= len => Place::Last,
            _ if len == 3 => Place::Middle,
            ix => Place::Nth(ix + 1),
        }
    }
}

struct Row {
    depth: usize,
    key: RowKey,
    path: Vec<Node>,
    icon: &'static str,
    name: SharedString,
    muted: bool,
    fold: Option<(EntityId, bool)>,
    summary: Option<Summary>,
    count: Option<usize>,
    controls: Option<AnyElement>,
}

// The view reads only `key`, to drop a hovered row that went away; the tests read the rest.
#[cfg_attr(not(test), allow(dead_code))]
struct RowInfo {
    depth: usize,
    key: RowKey,
    path: Vec<Node>,
    name: SharedString,
    summary: Option<SharedString>,
    count: Option<usize>,
    folded: Option<bool>,
}

#[derive(Default)]
struct Out {
    rows: Vec<AnyElement>,
    seen: Vec<RowInfo>,
}

fn rails(depth: usize) -> Div {
    div()
        .flex()
        .flex_row()
        .flex_none()
        .children((0..depth).map(|_| {
            div()
                .w(RAIL)
                .flex_none()
                .flex()
                .flex_row()
                .justify_center()
                .child(div().w(px(1.)).bg(palette::border()))
        }))
}

fn split_icon(axis: Axis) -> &'static str {
    match axis {
        Axis::Vertical => icons::ROWS_2,
        Axis::Horizontal => icons::COLUMNS_2,
    }
}

fn axis_word(axis: Axis) -> &'static str {
    match axis {
        Axis::Vertical => "rows",
        Axis::Horizontal => "columns",
    }
}

fn split_name(axis: Axis, place: Option<(Axis, Place)>) -> SharedString {
    let Some((parent, place)) = place else {
        return rox_i18n::t!("settings-workspace-tree-split", axis = axis_word(axis));
    };

    let rows = parent == Axis::Vertical;
    let (word, n) = match place {
        Place::First if rows => ("top", 0),
        Place::First => ("left", 0),
        Place::Last if rows => ("bottom", 0),
        Place::Last => ("right", 0),
        Place::Middle => ("middle", 0),
        Place::Nth(n) if rows => ("row", n),
        Place::Nth(n) => ("column", n),
    };
    rox_i18n::t!(
        "settings-workspace-tree-split-placed",
        place = word,
        n = n,
        axis = axis_word(axis)
    )
}

fn panel_label(panel: &Arc<dyn PanelView>, cx: &App) -> SharedString {
    labelled(
        panel::display_name(panel.panel_name(cx)),
        panel.tab_name(cx),
        panel_detail(panel, cx),
    )
}

/// A name the user gave a panel leads, with its type after it. Without one the type leads,
/// followed by what tells this panel from another of its type.
fn labelled(
    type_name: String,
    custom: Option<SharedString>,
    detail: Option<SharedString>,
) -> SharedString {
    match (custom, detail) {
        (Some(custom), _) => format!("{custom} ({type_name})").into(),
        (None, Some(detail)) => format!("{type_name} ({detail})").into(),
        (None, None) => type_name.into(),
    }
}

/// The renderer a renderer panel runs, or the panels a panel holds.
fn panel_detail(panel: &Arc<dyn PanelView>, cx: &App) -> Option<SharedString> {
    if let Ok(renderer) = panel.view().downcast::<RendererPanel>() {
        return renderer.read(cx).renderer_name().map(SharedString::from);
    }

    let held = hosted_names(panel, cx);
    (!held.is_empty()).then(|| summary(&held).text())
}

/// A panel's name inside another panel's brackets, where its own would nest.
fn short_name(panel: &Arc<dyn PanelView>, cx: &App) -> SharedString {
    panel
        .tab_name(cx)
        .unwrap_or_else(|| panel::display_name(panel.panel_name(cx)).into())
}

fn panel_icon(panel: &Arc<dyn PanelView>, cx: &App) -> &'static str {
    crate::panel_catalog::def_for(panel.panel_name(cx))
        .map(|def| def.icon)
        .unwrap_or(icons::APP_WINDOW)
}

type NameOf = fn(&Arc<dyn PanelView>, &App) -> SharedString;

fn names_under(node: &Arc<dyn PanelView>, name: NameOf, cx: &App) -> Vec<SharedString> {
    let view = node.view();
    if let Ok(stack) = view.clone().downcast::<StackPanel>() {
        return stack
            .read(cx)
            .panels()
            .iter()
            .flat_map(|child| names_under(child, name, cx))
            .collect();
    }
    if let Ok(tabs) = view.downcast::<TabPanel>() {
        return tabs
            .read(cx)
            .panels()
            .iter()
            .map(|panel| name(panel, cx))
            .collect();
    }
    vec![name(node, cx)]
}

fn hosted_names(panel: &Arc<dyn PanelView>, cx: &App) -> Vec<SharedString> {
    let mut names = Vec::new();
    for (_, grid) in crate::composite::hosted_docks(panel, cx)
        .into_iter()
        .flatten()
    {
        names.extend(names_under(&grid.read(cx).items().view(), short_name, cx));
    }
    for slot in crate::composite::hosted_children(panel, cx)
        .into_iter()
        .flatten()
    {
        names.push(match slot {
            Some(child) => short_name(&child, cx),
            None => rox_i18n::t!("settings-workspace-tree-empty-slot"),
        });
    }
    names
}

fn summary(names: &[SharedString]) -> Summary {
    let mut shown: Option<SharedString> = None;
    let mut chars = 0;
    let mut taken = 0;
    for name in names {
        let len = name.chars().count();
        if taken > 0 && chars + len > SUMMARY_CHARS {
            break;
        }

        chars += len + 2;
        taken += 1;
        shown = Some(match shown {
            None => name.clone(),
            Some(before) => rox_i18n::t!(
                "settings-workspace-tree-summary-join",
                before = before.to_string(),
                after = name.to_string()
            ),
        });
    }

    let rest = names.len() - taken;
    Summary {
        names: shown.unwrap_or_default(),
        more: (rest > 0)
            .then(|| rox_i18n::t!("settings-workspace-tree-summary-more", count = rest)),
    }
}

#[derive(Clone)]
struct Summary {
    names: SharedString,
    /// Apart from the names, so cutting them short at a narrow width never cuts the count.
    more: Option<SharedString>,
}

impl Summary {
    fn text(&self) -> SharedString {
        match &self.more {
            Some(more) => format!("{} {more}", self.names).into(),
            None => self.names.clone(),
        }
    }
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

    fn stub(n: u32, cx: &mut App) -> Arc<dyn PanelView> {
        Arc::new(cx.new(|cx| Stub(cx.focus_handle(), n)))
    }

    fn register(cx: &mut App) {
        crate::workspace::closed::init(cx);
        register_panel(cx, "TreeStub", |_, _, info, _, cx| {
            let n = match info {
                PanelInfo::Panel(value) => value.as_u64().unwrap_or(0) as u32,
                _ => 0,
            };
            Box::new(cx.new(|cx| Stub(cx.focus_handle(), n)))
        });
    }

    struct Fixture {
        area: Entity<DockArea>,
        view: Entity<CompositionView>,
        root: Entity<StackPanel>,
        inner: Entity<StackPanel>,
        last: Entity<TabPanel>,
    }

    fn fixture(cx: &mut TestAppContext) -> (WindowHandle<Host>, Fixture) {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let window = cx.add_window(|_, _| Host);
        let (area, view, last) = window
            .update(cx, |_, window, cx| {
                register(cx);

                let area = cx.new(|cx| DockArea::new("tree", None, window, cx));
                let weak = area.downgrade();
                let first = vec![stub(1, cx)];
                let first = DockItem::tabs(first, &weak, window, cx);
                let left = vec![stub(2, cx)];
                let left = DockItem::tabs(left, &weak, window, cx);
                let right = vec![stub(3, cx)];
                let right = DockItem::tabs(right, &weak, window, cx);
                let pair = vec![stub(4, cx), stub(5, cx)];
                let last = DockItem::tabs(pair, &weak, window, cx);
                let DockItem::Tabs {
                    view: last_view, ..
                } = &last
                else {
                    unreachable!();
                };
                let last_view = last_view.clone();

                let inner = DockItem::split(Axis::Horizontal, vec![left, right], &weak, window, cx);
                let center =
                    DockItem::split(Axis::Vertical, vec![first, inner, last], &weak, window, cx);
                area.update(cx, |area, cx| area.set_center(center, window, cx));

                let handle = window.window_handle();
                let view =
                    cx.new(|cx| CompositionView::new(WeakEntity::new_invalid(), handle, &area, cx));
                (area, view, last_view)
            })
            .unwrap();
        cx.run_until_parked();

        let (root, inner) = window
            .update(cx, |_, _, cx| {
                let root = area
                    .read(cx)
                    .items()
                    .view()
                    .view()
                    .downcast::<StackPanel>()
                    .unwrap();
                let inner = root.read(cx).panels()[1]
                    .view()
                    .downcast::<StackPanel>()
                    .unwrap();
                (root, inner)
            })
            .unwrap();

        let fixture = Fixture {
            area,
            view,
            root,
            inner,
            last,
        };
        (window, fixture)
    }

    fn rows(window: WindowHandle<Host>, f: &Fixture, cx: &mut TestAppContext) -> Vec<RowInfo> {
        let rows = window
            .update(cx, |_, _, cx| {
                f.view.update(cx, |view, cx| view.build(&f.area, cx).seen)
            })
            .unwrap();
        cx.run_until_parked();
        rows
    }

    fn row(rows: &[RowInfo], key: EntityId) -> &RowInfo {
        rows.iter()
            .find(|row| row.key == RowKey::Entity(key))
            .expect("the node has a row")
    }

    fn stub_name() -> SharedString {
        panel::display_name("TreeStub").into()
    }

    #[gpui::test]
    fn a_fold_survives_a_reorder_and_a_removal(cx: &mut TestAppContext) {
        let (window, f) = fixture(cx);
        let inner = f.inner.entity_id();

        window
            .update(cx, |_, _, cx| {
                f.view.update(cx, |view, cx| view.toggle_fold(inner, cx))
            })
            .unwrap();
        let folded = rows(window, &f, cx);
        assert_eq!(row(&folded, inner).folded, Some(true));
        assert_eq!(folded.len(), 6, "the folded split's two groups drop out");

        window
            .update(cx, |_, _, cx| {
                f.root.update(cx, |root, cx| root.move_panel(1, 0, cx))
            })
            .unwrap();
        let moved = rows(window, &f, cx);
        assert_eq!(row(&moved, inner).folded, Some(true));
        assert_eq!(row(&moved, inner).name.as_ref(), "Top: columns");

        window
            .update(cx, |_, window, cx| {
                let fifth = f.last.read(cx).panels()[1].clone();
                remove_row(fifth, f.last.downgrade(), window, cx);
            })
            .unwrap();
        let removed = rows(window, &f, cx);
        assert_eq!(row(&removed, inner).folded, Some(true));
    }

    #[gpui::test]
    fn a_folded_row_names_what_it_holds(cx: &mut TestAppContext) {
        let (window, f) = fixture(cx);
        let inner = f.inner.entity_id();
        let open = rows(window, &f, cx);
        assert_eq!(row(&open, inner).count, Some(2));

        window
            .update(cx, |_, _, cx| {
                f.view.update(cx, |view, cx| view.toggle_fold(inner, cx))
            })
            .unwrap();
        let folded = rows(window, &f, cx);
        let name = stub_name();
        assert_eq!(
            row(&folded, inner).summary.as_ref().map(|s| s.as_ref()),
            Some(format!("{name}, {name}").as_str())
        );

        let widgets: Vec<SharedString> = (0..10).map(|_| "Stats Widget".into()).collect();
        assert_eq!(
            summary(&widgets).text().as_ref(),
            "Stats Widget, Stats Widget +8"
        );
        let few: Vec<SharedString> = vec!["Menu".into(), "Cover Art".into()];
        assert_eq!(summary(&few).text().as_ref(), "Menu, Cover Art");
    }

    #[test]
    fn a_panel_is_told_apart_by_its_name_or_by_what_it_runs_or_holds() {
        let label = |custom: Option<&'static str>, detail: Option<&'static str>| {
            labelled(
                "Group".into(),
                custom.map(Into::into),
                detail.map(Into::into),
            )
        };

        assert_eq!(label(None, None).as_ref(), "Group");
        assert_eq!(
            label(None, Some("Filter, Library")).as_ref(),
            "Group (Filter, Library)"
        );
        assert_eq!(
            label(Some("Sidebar"), Some("Filter, Library")).as_ref(),
            "Sidebar (Group)"
        );
    }

    #[test]
    fn splits_are_named_by_direction_and_place() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let (rows, columns) = (Axis::Vertical, Axis::Horizontal);

        assert_eq!(split_name(rows, None).as_ref(), "Rows");
        assert_eq!(split_name(columns, None).as_ref(), "Columns");

        let named = |parent, ix, len, axis| split_name(axis, Some((parent, Place::of(ix, len))));
        assert_eq!(named(rows, 0, 2, columns).as_ref(), "Top: columns");
        assert_eq!(named(rows, 1, 2, columns).as_ref(), "Bottom: columns");
        assert_eq!(named(rows, 1, 3, columns).as_ref(), "Middle: columns");
        assert_eq!(named(rows, 1, 4, columns).as_ref(), "Row 2: columns");
        assert_eq!(named(rows, 2, 4, columns).as_ref(), "Row 3: columns");
        assert_eq!(named(rows, 3, 4, columns).as_ref(), "Bottom: columns");
        assert_eq!(named(columns, 0, 2, rows).as_ref(), "Left: rows");
        assert_eq!(named(columns, 1, 3, rows).as_ref(), "Middle: rows");
        assert_eq!(named(columns, 2, 3, rows).as_ref(), "Right: rows");
        assert_eq!(named(columns, 2, 5, rows).as_ref(), "Column 3: rows");
    }

    #[gpui::test]
    fn a_split_holding_one_child_shows_the_child_in_its_place(cx: &mut TestAppContext) {
        let (window, f) = fixture(cx);
        let inner = f.inner.entity_id();

        window
            .update(cx, |_, window, cx| {
                let right = f.inner.read(cx).panels()[1]
                    .view()
                    .downcast::<TabPanel>()
                    .unwrap();
                let third = right.read(cx).panels()[0].clone();
                right.update(cx, |tabs, cx| tabs.remove_panel(third, window, cx));
            })
            .unwrap();
        cx.run_until_parked();

        let rows = rows(window, &f, cx);
        assert_eq!(f.inner.read_with(cx, |inner, _| inner.panels().len()), 1);
        assert!(
            rows.iter().all(|row| row.key != RowKey::Entity(inner)),
            "the one-child split has no row of its own"
        );
        assert_eq!(rows[0].name.as_ref(), "Rows");
        assert_eq!(rows[2].depth, 1, "its child stands at the split's depth");
    }

    #[gpui::test]
    fn a_hovered_row_is_outlined_until_left_or_removed(cx: &mut TestAppContext) {
        let (window, f) = fixture(cx);
        let me = f.view.entity_id();
        let fifth = window
            .update(cx, |_, _, cx| {
                f.last.read(cx).panels()[1].view().entity_id()
            })
            .unwrap();
        let hovered = rows(window, &f, cx)
            .into_iter()
            .find(|row| row.key == RowKey::Entity(fifth))
            .expect("the tab has a row");
        let hover = |on: bool, cx: &mut TestAppContext| {
            let (key, path) = (hovered.key, hovered.path.clone());
            window
                .update(cx, |_, _, cx| {
                    f.view.update(cx, |view, cx| view.hover(key, path, on, cx))
                })
                .unwrap();
        };

        hover(true, cx);
        assert_eq!(
            cx.update(|cx| outline::current(cx)),
            Some((me, hovered.key))
        );
        hover(false, cx);
        assert_eq!(cx.update(|cx| outline::current(cx)), None);

        hover(true, cx);
        window
            .update(cx, |_, window, cx| {
                let panel = f.last.read(cx).panels()[1].clone();
                remove_row(panel, f.last.downgrade(), window, cx);
            })
            .unwrap();
        rows(window, &f, cx);
        assert_eq!(cx.update(|cx| outline::current(cx)), None);
    }
}
