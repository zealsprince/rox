//! With no row hovered there is no global: the cost is one lookup per workspace render and per arrangement cell.

use std::collections::HashMap;

use gpui::{
    AnyElement, App, BorderStyle, Bounds, EntityId, Global, Hsla, Pixels, WeakEntity, canvas,
    prelude::*, px, quad,
};
use rox_design::{palette, tokens};
use rox_dock::{DockArea, PanelView, StackPanel, TabPanel};

#[derive(Clone)]
pub(crate) enum Node {
    Dock(WeakEntity<DockArea>),
    Stack(WeakEntity<StackPanel>),
    Tabs(WeakEntity<TabPanel>),
    Shown {
        tabs: WeakEntity<TabPanel>,
        panel: EntityId,
    },
    /// Measured by [`probe`], which each arrangement places in its cells.
    Cell {
        host: EntityId,
        ix: usize,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum RowKey {
    Entity(EntityId),
    Slot(EntityId, usize),
}

pub(crate) struct Highlight {
    pub(crate) owner: EntityId,
    pub(crate) workspace: EntityId,
    pub(crate) key: RowKey,
    pub(crate) path: Vec<Node>,
    probed: HashMap<(EntityId, usize), Bounds<Pixels>>,
}

impl Global for Highlight {}

fn hosts(path: &[Node]) -> impl Iterator<Item = EntityId> + '_ {
    path.iter().filter_map(|node| match node {
        Node::Cell { host, .. } => Some(*host),
        _ => None,
    })
}

fn wake(workspace: EntityId, path: &[Node], cx: &mut App) {
    for host in hosts(path) {
        cx.notify(host);
    }
    cx.notify(workspace);
}

pub(crate) fn show(
    owner: EntityId,
    workspace: EntityId,
    key: RowKey,
    path: Vec<Node>,
    cx: &mut App,
) {
    let old = cx
        .try_global::<Highlight>()
        .map(|h| (h.workspace, h.path.clone()));
    wake(workspace, &path, cx);
    cx.set_global(Highlight {
        owner,
        workspace,
        key,
        path,
        probed: HashMap::new(),
    });

    if let Some((workspace, path)) = old {
        wake(workspace, &path, cx);
    }
}

pub(crate) fn hide(owner: EntityId, key: Option<RowKey>, cx: &mut App) {
    let Some(h) = cx.try_global::<Highlight>() else {
        return;
    };
    if h.owner != owner || key.is_some_and(|key| key != h.key) {
        return;
    }

    let (workspace, path) = (h.workspace, h.path.clone());
    cx.remove_global::<Highlight>();
    wake(workspace, &path, cx);
}

pub(crate) fn current(cx: &App) -> Option<(EntityId, RowKey)> {
    cx.try_global::<Highlight>().map(|h| (h.owner, h.key))
}

pub(crate) fn probe(host: EntityId, ix: usize, cx: &App) -> Option<AnyElement> {
    let h = cx.try_global::<Highlight>()?;
    let wanted = h
        .path
        .iter()
        .any(|node| matches!(node, Node::Cell { host: h, ix: i } if *h == host && *i == ix));
    if !wanted {
        return None;
    }

    Some(
        canvas(
            move |bounds, _, cx| {
                if cx.has_global::<Highlight>() {
                    cx.global_mut::<Highlight>()
                        .probed
                        .insert((host, ix), bounds);
                }
            },
            |_, _, _, _| {},
        )
        // Pinned: a bare absolute child of a block cell lands below the cell's content.
        .absolute()
        .inset_0()
        .into_any_element(),
    )
}

pub(crate) fn layer(workspace: EntityId, cx: &App) -> Option<AnyElement> {
    let h = cx.try_global::<Highlight>()?;
    if h.workspace != workspace {
        return None;
    }

    let accent: Hsla = palette::accent().into();
    let tint: Hsla = palette::alpha(palette::accent(), 0x26).into();
    Some(
        canvas(
            |_, _, _| {},
            move |_, _, window, cx| {
                let Some(bounds) = cx
                    .try_global::<Highlight>()
                    .and_then(|h| resolve(&h.path, &h.probed, cx))
                else {
                    return;
                };
                window.paint_quad(quad(
                    bounds,
                    tokens::RADIUS,
                    tint,
                    px(2.),
                    accent,
                    BorderStyle::Solid,
                ));
            },
        )
        .absolute()
        .size_full()
        .into_any_element(),
    )
}

/// Stops at the first step not showing, so an inactive tab or a closed drawer outlines its holder.
pub(crate) fn resolve(
    path: &[Node],
    probed: &HashMap<(EntityId, usize), Bounds<Pixels>>,
    cx: &App,
) -> Option<Bounds<Pixels>> {
    let mut best = None;
    let mut parent = None;
    for node in path {
        let (found, stack) = match node {
            Node::Dock(dock) => (dock.upgrade().map(|dock| dock.read(cx).bounds()), None),

            Node::Stack(stack) => match stack.upgrade() {
                Some(stack) => (Some(stack.read(cx).bounds(cx)), Some(stack)),
                None => (None, None),
            },

            Node::Tabs(tabs) => (tabs_bounds(tabs, parent.as_ref(), cx), None),

            Node::Shown { tabs, panel } => {
                let tabs = tabs.upgrade();
                let shown = tabs.as_ref().filter(|tabs| {
                    tabs.read(cx)
                        .active_panel(cx)
                        .is_some_and(|active| active.view().entity_id() == *panel)
                });
                (shown.map(|tabs| tabs.read(cx).content_bounds()), None)
            }

            Node::Cell { host, ix } => (probed.get(&(*host, *ix)).copied(), None),
        };

        match found.filter(|b| b.size.width > px(0.) && b.size.height > px(0.)) {
            Some(bounds) => best = Some(bounds),
            None => break,
        }
        parent = stack;
    }
    best
}

fn tabs_bounds(
    tabs: &WeakEntity<TabPanel>,
    parent: Option<&gpui::Entity<StackPanel>>,
    cx: &App,
) -> Option<Bounds<Pixels>> {
    let tabs = tabs.upgrade()?;
    if !PanelView::visible(&tabs, cx) {
        return None;
    }

    let me: std::sync::Arc<dyn PanelView> = std::sync::Arc::new(tabs.clone());
    parent
        .and_then(|stack| stack.read(cx).cell_bounds(&me, cx))
        .or_else(|| Some(tabs.read(cx).content_bounds()))
}
