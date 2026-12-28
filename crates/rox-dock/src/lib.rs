// Vendored from gpui-component 0.5.1 src/dock (Apache-2.0), with imports through gpui_component,
// i18n inlined, and action namespaces renamed off gpui_component::init's.

// Upstream source, unlinted, so re-vendoring stays a clean diff.
#![allow(
    clippy::bool_assert_comparison,
    clippy::collapsible_if,
    clippy::get_first,
    clippy::into_iter_on_ref,
    clippy::let_unit_value,
    clippy::module_inception,
    clippy::needless_borrow,
    clippy::needless_return,
    clippy::new_without_default,
    clippy::op_ref,
    clippy::question_mark,
    clippy::redundant_pattern_matching,
    clippy::single_match,
    clippy::type_complexity,
    clippy::unnecessary_map_or,
    clippy::unused_unit,
    clippy::unwrap_or_default
)]

mod arranged;
mod closed;
mod dock;
mod invalid_panel;
mod panel;
mod picking;
mod stack_panel;
mod state;
mod tab_panel;
mod tiles;
mod watch;

pub mod history;
pub mod resizable;
pub mod tab;

use anyhow::Result;
use gpui::{
    AnyElement, AnyView, AnyWeakEntity, App, AppContext, Axis, Bounds, Context, Edges, Entity,
    EntityId, EventEmitter, Global, InteractiveElement as _, IntoElement, MouseButton,
    MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point, Render, SharedString, Styled,
    Subscription, WeakEntity, Window, actions, anchored, canvas, div, point,
    prelude::FluentBuilder, px,
};
use gpui_component::{ActiveTheme, Placement};
use rox_design::palette::deferred;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

pub use arranged::{HeldIn, Reveal, on_arranged};
pub use closed::*;
pub use dock::*;
pub use panel::*;
pub use picking::*;
pub use stack_panel::*;
pub use state::*;
pub use tab_panel::*;
pub use tiles::*;

pub fn init(cx: &mut App) {
    PanelRegistry::init(cx);
    // An observer, not a key listener: gpui-component's Root binds tab, and the action consumes the
    // key before any listener runs. Observers still fire.
    cx.observe_keystrokes(|event, _, cx| {
        if event.keystroke.key != "tab" || focus_visible() {
            return;
        }
        set_focus_visible(true);
        cx.refresh_windows();
    })
    .detach();
    // An interceptor, so a menu, dialog or field that binds escape never sees a drag's escape.
    cx.intercept_keystrokes(|event, window, cx| {
        if event.keystroke.key == "escape" && cancel_panel_drag(window, cx) {
            cx.stop_propagation();
        }
    })
    .detach();
}

/// Ends a panel drag in flight with nothing moved. False when no drag was in flight.
pub fn cancel_panel_drag(window: &mut Window, cx: &mut App) -> bool {
    let middle = DockArea::middle_drag_holder(cx)
        .and_then(|holder| holder.update(cx, |holder, _| holder.middle_drag.take()))
        .is_some();
    let dragged = cx.active_drag_is::<DragPanel>() && cx.stop_active_drag(window);

    if middle {
        window.refresh();
    }
    middle || dragged
}

/// A middle or Alt drag, or a tab dragged with the left button.
pub fn panel_drag_in_flight(cx: &App) -> bool {
    let middle = DockArea::middle_drag_holder(cx)
        .is_some_and(|holder| holder.read(cx).middle_drag.is_some());

    middle || cx.active_drag_is::<DragPanel>()
}

#[derive(Clone, Copy)]
struct Dropped(fn(&mut App));

impl Global for Dropped {}

/// Runs after every drop that moved a panel, in any window.
pub fn on_panel_dropped(cx: &mut App, hook: fn(&mut App)) {
    cx.set_global(Dropped(hook));
}

pub(crate) fn panel_dropped(cx: &mut App) {
    if let Some(Dropped(hook)) = cx.try_global::<Dropped>().copied() {
        hook(cx);
    }
}

actions!(rox_dock, [ToggleZoom, ClosePanel]);

actions!(rox_dock, [NextTab, PrevTab]);

actions!(rox_dock, [OpenPanelSettings]);

static DESIGN_MODE: AtomicBool = AtomicBool::new(true);

pub fn design_mode() -> bool {
    DESIGN_MODE.load(Ordering::Relaxed)
}

pub fn set_design_mode(on: bool) {
    DESIGN_MODE.store(on, Ordering::Relaxed);
}

static RESIZE_LOCK: AtomicBool = AtomicBool::new(false);

pub fn resize_lock() -> bool {
    RESIZE_LOCK.load(Ordering::Relaxed)
}

pub fn set_resize_lock(on: bool) {
    RESIZE_LOCK.store(on, Ordering::Relaxed);
}

pub fn resize_locked() -> bool {
    resize_lock() && !design_mode()
}

static FOCUS_VISIBLE: AtomicBool = AtomicBool::new(false);

pub fn focus_visible() -> bool {
    FOCUS_VISIBLE.load(Ordering::Relaxed)
}

pub fn set_focus_visible(on: bool) {
    FOCUS_VISIBLE.store(on, Ordering::Relaxed);
}

#[derive(Default)]
struct MiddleDragHolder(Option<WeakEntity<DockArea>>);

impl Global for MiddleDragHolder {}

#[derive(Default)]
struct DockHosts(HashSet<EntityId>);

impl Global for DockHosts {}

pub(crate) fn hosts_docks(panel: EntityId, cx: &App) -> bool {
    cx.try_global::<DockHosts>()
        .is_some_and(|hosts| hosts.0.contains(&panel))
}

/// A tab group asks here because its area is mid-update on some paths that empty a group.
#[derive(Default)]
struct NestedAreas(HashMap<EntityId, WeakEntity<DockArea>>);

impl Global for NestedAreas {}

pub(crate) fn is_nested_area(area: EntityId, cx: &App) -> bool {
    cx.try_global::<NestedAreas>()
        .is_some_and(|areas| areas.0.contains_key(&area))
}

pub(crate) fn nested_area_at(panel: EntityId, at: Point<Pixels>, cx: &App) -> bool {
    let Some(areas) = cx.try_global::<NestedAreas>() else {
        return false;
    };

    areas
        .0
        .values()
        .filter_map(WeakEntity::upgrade)
        .any(|area| {
            let area = area.read(cx);
            area.bounds.contains(&at) && lives_inside(panel, area.nested, cx)
        })
}

/// Spots where a panel answers Alt and a left press itself, such as a canvas's resize handles.
/// A tab group's Alt grab leaves a press there alone.
#[derive(Default)]
struct PressClaims(HashMap<EntityId, (AnyWeakEntity, Vec<Bounds<Pixels>>)>);

impl Global for PressClaims {}

/// Window coordinates. An empty list drops the host's claim.
pub fn claim_presses(host: AnyWeakEntity, spots: Vec<Bounds<Pixels>>, cx: &mut App) {
    let id = host.entity_id();
    let unchanged = cx
        .try_global::<PressClaims>()
        .map_or(spots.is_empty(), |claims| match claims.0.get(&id) {
            Some((_, held)) => *held == spots,
            None => spots.is_empty(),
        });
    if unchanged {
        return;
    }

    let claims = &mut cx.default_global::<PressClaims>().0;
    claims.retain(|_, (host, _)| host.is_upgradable());
    if spots.is_empty() {
        claims.remove(&id);
    } else {
        claims.insert(id, (host, spots));
    }
}

/// `area_host` hosts the area the grabbing tab group sits in. A claim holds for a group whose
/// panel holds the claiming host, and for a group that sits inside it, such as a grid drawn
/// under a canvas's handles.
pub(crate) fn claimed_at(
    panel: EntityId,
    area_host: Option<EntityId>,
    at: Point<Pixels>,
    cx: &App,
) -> bool {
    let Some(claims) = cx.try_global::<PressClaims>() else {
        return false;
    };

    claims.0.iter().any(|(id, (host, spots))| {
        host.is_upgradable()
            && spots.iter().any(|spot| spot.contains(&at))
            && (lives_inside(panel, Some(*id), cx) || lives_inside(*id, area_host, cx))
    })
}

/// The child each arrangement passes its title suffix up from, keyed by the arrangement.
#[derive(Default)]
struct StripLeads(HashMap<EntityId, (AnyWeakEntity, EntityId)>);

impl Global for StripLeads {}

/// Names the child whose title suffix `host` shows as its own, so a strip that carries `host`
/// carries that child too.
pub fn set_strip_lead(host: AnyWeakEntity, lead: Option<EntityId>, cx: &mut App) {
    let id = host.entity_id();
    let current = cx
        .try_global::<StripLeads>()
        .and_then(|leads| leads.0.get(&id))
        .map(|(_, lead)| *lead);
    if current == lead {
        return;
    }

    let leads = &mut cx.default_global::<StripLeads>().0;
    leads.retain(|_, (host, _)| host.is_upgradable());
    match lead {
        Some(lead) => leads.insert(id, (host, lead)),
        None => leads.remove(&id),
    };
}

pub(crate) fn strip_lead(host: EntityId, cx: &App) -> Option<EntityId> {
    cx.try_global::<StripLeads>()?
        .0
        .get(&host)
        .map(|(_, lead)| *lead)
}

/// The tab group each panel was last added to. Arrangements pass theirs on to their slots.
#[derive(Default)]
struct PanelOwners(HashMap<EntityId, WeakEntity<TabPanel>>);

impl Global for PanelOwners {}

pub(crate) fn note_owner(panel: EntityId, tabs: WeakEntity<TabPanel>, cx: &mut App) {
    let owners = &mut cx.default_global::<PanelOwners>().0;
    owners.retain(|_, tabs| tabs.upgrade().is_some());
    owners.insert(panel, tabs);
}

/// Whether a nested area hosted by `host` lives inside `panel`, however deep.
pub(crate) fn lives_inside(panel: EntityId, mut host: Option<EntityId>, cx: &App) -> bool {
    for _ in 0..64 {
        let Some(at) = host else {
            return false;
        };
        if at == panel {
            return true;
        }

        let Some(owner) = cx
            .try_global::<PanelOwners>()
            .and_then(|owners| owners.0.get(&at))
            .and_then(WeakEntity::upgrade)
        else {
            return false;
        };

        // A group shows only its active panel, so a host that's on screen sits inside that one.
        let owner = owner.read(cx);
        if owner
            .active_panel(cx)
            .is_some_and(|shown| shown.view().entity_id() == panel)
        {
            return true;
        }

        host = owner
            .dock_area
            .upgrade()
            .and_then(|area| area.read(cx).nested);
    }

    false
}

/// Where a tab group's docks top out.
pub enum Home {
    /// A dock that sits straight in a window, like a workspace's.
    Window(gpui::AnyWindowHandle),
    /// A panel hosting a nested dock that no tab group holds, like a popped-out canvas.
    Host(EntityId),
}

/// Walks up from `tabs` through the docks it nests in, read fresh each time so a group that
/// moved windows and hasn't drawn since still answers right. None when the chain breaks.
pub fn home_of(tabs: &Entity<TabPanel>, cx: &App) -> Option<Home> {
    let mut tabs = tabs.clone();
    for _ in 0..64 {
        let area = tabs.read(cx).dock_area.upgrade()?;
        let area = area.read(cx);
        let Some(host) = area.nested else {
            return Some(Home::Window(area.window));
        };

        // The owner is only noted on adding, so it outlives a pop-out. Trust it only while it
        // still holds the host.
        let owner = cx
            .try_global::<PanelOwners>()
            .and_then(|owners| owners.0.get(&host))
            .and_then(WeakEntity::upgrade)
            .filter(|owner| {
                owner
                    .read(cx)
                    .panels
                    .iter()
                    .any(|panel| panel.view().entity_id() == host)
            });

        match owner {
            Some(owner) => tabs = owner,
            None => return Some(Home::Host(host)),
        }
    }

    None
}

/// The outermost tab group in `window` that `area` sits inside, when `area` is nested. Zooming
/// acts on that one: a nested area's own zoom only fills the slot it's drawn in.
///
/// Doesn't read `area` unless it's nested, since a window's own dock can be mid-update here.
pub(crate) fn outer_group(
    area: &WeakEntity<DockArea>,
    window: &Window,
    cx: &App,
) -> Option<Entity<TabPanel>> {
    let mut area = area.clone();
    let mut outer = None;
    for _ in 0..64 {
        if !is_nested_area(area.entity_id(), cx) {
            break;
        }

        let host = area.upgrade()?.read(cx).nested?;
        let owner = cx
            .try_global::<PanelOwners>()
            .and_then(|owners| owners.0.get(&host))
            .and_then(WeakEntity::upgrade);
        let Some(owner) = owner else {
            break;
        };

        // A popped-out host still names the group it left, back in the other window.
        let above = owner.read(cx).dock_area.clone();
        if above.upgrade()?.read(cx).window != window.window_handle() {
            break;
        }

        area = above;
        outer = Some(owner);
    }

    outer
}

pub enum DockEvent {
    LayoutChanged,

    DragDrop(AnyDrag),
}

pub struct DockArea {
    id: SharedString,
    version: Option<usize>,
    pub(crate) bounds: Bounds<Pixels>,

    items: DockItem,

    toggle_button_panels: Edges<Option<EntityId>>,

    toggle_button_visible: bool,
    left_dock: Option<Entity<Dock>>,
    bottom_dock: Option<Entity<Dock>>,
    right_dock: Option<Entity<Dock>>,
    zoom_view: Option<AnyView>,

    pub(crate) active_tab_panel: Option<WeakEntity<TabPanel>>,

    locked: bool,

    pub(crate) panel_style: PanelStyle,

    pub(crate) middle_drag: Option<MiddleDrag>,

    nested: Option<EntityId>,

    /// Where the area was made. Only a nested area moves windows, with its host.
    window: gpui::AnyWindowHandle,

    middle_drag_out: Option<Box<dyn Fn(Arc<dyn PanelView>, Point<Pixels>, &mut Window, &mut App)>>,

    _subscriptions: Vec<Subscription>,
}

/// rox: the `items` lists are build-time only and dropped by `shed`. Walks use the live entities.
#[derive(Clone)]
pub enum DockItem {
    Split {
        axis: Axis,
        size: Option<Pixels>,
        items: Vec<DockItem>,
        sizes: Vec<Option<Pixels>>,
        view: Entity<StackPanel>,
    },
    Tabs {
        size: Option<Pixels>,
        items: Vec<Arc<dyn PanelView>>,
        active_ix: usize,
        view: Entity<TabPanel>,
    },
    Panel {
        size: Option<Pixels>,
        view: Arc<dyn PanelView>,
    },
    Tiles {
        size: Option<Pixels>,
        items: Vec<TileItem>,
        view: Entity<Tiles>,
    },
}

impl std::fmt::Debug for DockItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DockItem::Split {
                axis, items, sizes, ..
            } => f
                .debug_struct("Split")
                .field("axis", axis)
                .field("items", &items.len())
                .field("sizes", sizes)
                .finish(),
            DockItem::Tabs {
                items, active_ix, ..
            } => f
                .debug_struct("Tabs")
                .field("items", &items.len())
                .field("active_ix", active_ix)
                .finish(),
            DockItem::Panel { .. } => f.debug_struct("Panel").finish(),
            DockItem::Tiles { .. } => f.debug_struct("Tiles").finish(),
        }
    }
}

impl DockItem {
    fn get_size(&self) -> Option<Pixels> {
        match self {
            Self::Split { size, .. } => *size,
            Self::Tabs { size, .. } => *size,
            Self::Panel { size, .. } => *size,
            Self::Tiles { size, .. } => *size,
        }
    }

    pub fn size(mut self, new_size: impl Into<Pixels>) -> Self {
        let new_size: Option<Pixels> = Some(new_size.into());
        match self {
            Self::Split { ref mut size, .. } => *size = new_size,
            Self::Tabs { ref mut size, .. } => *size = new_size,
            Self::Tiles { ref mut size, .. } => *size = new_size,
            Self::Panel { ref mut size, .. } => *size = new_size,
        }
        self
    }

    pub fn active_index(mut self, new_active_ix: usize, cx: &mut App) -> Self {
        debug_assert!(
            matches!(self, Self::Tabs { .. }),
            "active_ix can only be set for DockItem::Tabs"
        );

        if let Self::Tabs {
            ref mut active_ix,
            ref view,
            ..
        } = self
        {
            *active_ix = new_active_ix;
            view.update(cx, |tab_panel, _| {
                if new_active_ix < tab_panel.panels.len() {
                    tab_panel.active_ix = new_active_ix;
                }
            });
        }
        self
    }

    pub fn split(
        axis: Axis,
        items: Vec<DockItem>,
        dock_area: &WeakEntity<DockArea>,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let sizes = items.iter().map(|item| item.get_size()).collect();
        Self::split_with_sizes(axis, items, sizes, dock_area, window, cx)
    }

    pub fn v_split(
        items: Vec<DockItem>,
        dock_area: &WeakEntity<DockArea>,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        Self::split(Axis::Vertical, items, dock_area, window, cx)
    }

    pub fn h_split(
        items: Vec<DockItem>,
        dock_area: &WeakEntity<DockArea>,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        Self::split(Axis::Horizontal, items, dock_area, window, cx)
    }

    pub fn split_with_sizes(
        axis: Axis,
        items: Vec<DockItem>,
        sizes: Vec<Option<Pixels>>,
        dock_area: &WeakEntity<DockArea>,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        // Upstream 0.5.1 ran this loop twice and added every panel twice.
        let stack_panel = cx.new(|cx| {
            let mut stack_panel = StackPanel::new(axis, window, cx);
            for (i, item) in items.iter().enumerate() {
                let view = item.view();
                let size = sizes.get(i).copied().flatten();
                stack_panel.add_panel(view.clone(), size, dock_area.clone(), window, cx)
            }

            stack_panel
        });

        window.defer(cx, {
            let stack_panel = stack_panel.clone();
            let dock_area = dock_area.clone();
            move |window, cx| {
                _ = dock_area.update(cx, |this, cx| {
                    this.subscribe_panel(&stack_panel, window, cx);
                });
            }
        });

        Self::Split {
            axis,
            size: None,
            items,
            sizes,
            view: stack_panel,
        }
    }

    pub fn panel(panel: Arc<dyn PanelView>) -> Self {
        Self::Panel {
            size: None,
            view: panel,
        }
    }

    pub fn tiles(
        items: Vec<DockItem>,
        metas: Vec<impl Into<TileMeta> + Copy>,
        dock_area: &WeakEntity<DockArea>,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        assert!(items.len() == metas.len());

        let tile_panel = cx.new(|cx| {
            let mut tiles = Tiles::new(window, cx);
            for (ix, item) in items.clone().into_iter().enumerate() {
                match item {
                    DockItem::Tabs { view, .. } => {
                        let meta: TileMeta = metas[ix].into();
                        let tile_item =
                            TileItem::new(Arc::new(view), meta.bounds).z_index(meta.z_index);
                        tiles.add_item(tile_item, dock_area, window, cx);
                    }
                    DockItem::Panel { view, .. } => {
                        let meta: TileMeta = metas[ix].into();
                        let tile_item =
                            TileItem::new(view.clone(), meta.bounds).z_index(meta.z_index);
                        tiles.add_item(tile_item, dock_area, window, cx);
                    }
                    _ => {}
                }
            }
            tiles
        });

        window.defer(cx, {
            let tile_panel = tile_panel.clone();
            let dock_area = dock_area.clone();
            move |window, cx| {
                _ = dock_area.update(cx, |this, cx| {
                    this.subscribe_panel(&tile_panel, window, cx);
                    this.subscribe_tiles_item_drop(&tile_panel, window, cx);
                });
            }
        });

        Self::Tiles {
            size: None,
            items: tile_panel.read(cx).panels.clone(),
            view: tile_panel,
        }
    }

    pub fn tabs(
        items: Vec<Arc<dyn PanelView>>,
        dock_area: &WeakEntity<DockArea>,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let mut new_items: Vec<Arc<dyn PanelView>> = vec![];
        for item in items.into_iter() {
            new_items.push(item)
        }
        Self::new_tabs(new_items, None, dock_area, window, cx)
    }

    pub fn tab<P: Panel>(
        item: Entity<P>,
        dock_area: &WeakEntity<DockArea>,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        Self::new_tabs(vec![Arc::new(item.clone())], None, dock_area, window, cx)
    }

    fn new_tabs(
        items: Vec<Arc<dyn PanelView>>,
        active_ix: Option<usize>,
        dock_area: &WeakEntity<DockArea>,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let active_ix = active_ix.unwrap_or(0);

        // rox: each add focuses its panel, and focus on a hidden tab reaches nothing (Alt wouldn't
        // bring back a hidden menubar). Building a group leaves focus where it was.
        let prior = window.focused(cx);
        let tab_panel = cx.new(|cx| {
            let mut tab_panel = TabPanel::new(None, dock_area.clone(), window, cx);
            for item in items.iter() {
                tab_panel.add_panel(item.clone(), window, cx)
            }
            tab_panel.active_ix = active_ix;
            tab_panel
        });
        match prior {
            Some(prior) => prior.focus(window),
            None => window.blur(),
        }

        Self::Tabs {
            size: None,
            items,
            active_ix,
            view: tab_panel,
        }
    }

    pub fn view(&self) -> Arc<dyn PanelView> {
        match self {
            Self::Split { view, .. } => Arc::new(view.clone()),
            Self::Tabs { view, .. } => Arc::new(view.clone()),
            Self::Tiles { view, .. } => Arc::new(view.clone()),
            Self::Panel { view, .. } => view.clone(),
        }
    }

    pub(crate) fn shed(self) -> Self {
        match self {
            Self::Split {
                axis,
                size,
                sizes,
                view,
                ..
            } => Self::Split {
                axis,
                size,
                items: Vec::new(),
                sizes,
                view,
            },
            Self::Tabs {
                size,
                active_ix,
                view,
                ..
            } => Self::Tabs {
                size,
                items: Vec::new(),
                active_ix,
                view,
            },
            Self::Tiles { size, view, .. } => Self::Tiles {
                size,
                items: Vec::new(),
                view,
            },
            Self::Panel { .. } => self,
        }
    }

    fn live(view: Arc<dyn PanelView>, cx: &App) -> Self {
        let any = view.view();
        if let Ok(stack) = any.clone().downcast::<StackPanel>() {
            return Self::Split {
                axis: stack.read(cx).axis,
                size: None,
                items: Vec::new(),
                sizes: Vec::new(),
                view: stack,
            };
        }
        if let Ok(tabs) = any.clone().downcast::<TabPanel>() {
            return Self::Tabs {
                size: None,
                items: Vec::new(),
                active_ix: tabs.read(cx).active_ix,
                view: tabs,
            };
        }
        if let Ok(tiles) = any.downcast::<Tiles>() {
            return Self::Tiles {
                size: None,
                items: Vec::new(),
                view: tiles,
            };
        }
        Self::Panel { size: None, view }
    }

    fn live_children(stack: &Entity<StackPanel>, cx: &App) -> Vec<DockItem> {
        stack
            .read(cx)
            .panels
            .iter()
            .map(|child| Self::live(child.clone(), cx))
            .collect()
    }

    pub fn find_panel(&self, panel: Arc<dyn PanelView>, cx: &App) -> Option<Arc<dyn PanelView>> {
        match self {
            Self::Split { view, .. } => Self::live_children(view, cx)
                .iter()
                .find_map(|item| item.find_panel(panel.clone(), cx)),
            Self::Tabs { view, .. } => view
                .read(cx)
                .panels
                .iter()
                .find(|item| *item == &panel)
                .cloned(),
            Self::Panel { view, .. } => Some(view.clone()),
            Self::Tiles { view, .. } => view.read(cx).panels.iter().find_map(|item| {
                if &item.panel == &panel {
                    Some(item.panel.clone())
                } else {
                    None
                }
            }),
        }
    }

    pub fn add_panel(
        &mut self,
        panel: Arc<dyn PanelView>,
        dock_area: &WeakEntity<DockArea>,
        bounds: Option<Bounds<Pixels>>,
        window: &mut Window,
        cx: &mut App,
    ) {
        match self {
            Self::Tabs { view, .. } => {
                view.update(cx, |tab_panel, cx| {
                    tab_panel.add_panel(panel, window, cx);
                });
            }
            Self::Split { view, .. } => {
                for item in Self::live_children(view, cx) {
                    if let DockItem::Tabs { view, .. } = item {
                        view.update(cx, |tab_panel, cx| {
                            tab_panel.add_panel(panel.clone(), window, cx);
                        });
                        return;
                    }
                }

                let new_item = Self::tabs(vec![panel.clone()], dock_area, window, cx);
                view.update(cx, |stack_panel, cx| {
                    stack_panel.add_panel(new_item.view(), None, dock_area.clone(), window, cx);
                });
            }
            Self::Tiles { view, .. } => {
                let tile_item = TileItem::new(
                    Arc::new(cx.new(|cx| {
                        let mut tab_panel = TabPanel::new(None, dock_area.clone(), window, cx);
                        tab_panel.add_panel(panel.clone(), window, cx);
                        tab_panel
                    })),
                    bounds.unwrap_or_else(|| TileMeta::default().bounds),
                );

                view.update(cx, |tiles, cx| {
                    tiles.add_item(tile_item, dock_area, window, cx);
                });
            }
            Self::Panel { .. } => {}
        }
    }

    pub fn remove_panel(&self, panel: Arc<dyn PanelView>, window: &mut Window, cx: &mut App) {
        match self {
            DockItem::Tabs { view, .. } => {
                // rox: only the group holding it. Removing collapses an empty group, so the others
                // must stay untouched.
                let holds = view.read(cx).panels.iter().any(|p| p == &panel);
                if !holds {
                    return;
                }

                view.update(cx, |tab_panel, cx| {
                    tab_panel.remove_panel(panel, window, cx);
                });
            }
            DockItem::Split { view, .. } => {
                for item in Self::live_children(view, cx) {
                    item.remove_panel(panel.clone(), window, cx);
                }
                view.update(cx, |split, cx| {
                    split.remove_panel(panel, window, cx);
                });
            }
            DockItem::Tiles { view, .. } => {
                view.update(cx, |tiles, cx| {
                    tiles.remove(panel, window, cx);
                });
            }
            DockItem::Panel { .. } => {}
        }
    }

    pub fn set_collapsed(&self, collapsed: bool, window: &mut Window, cx: &mut App) {
        match self {
            DockItem::Tabs { view, .. } => {
                view.update(cx, |tab_panel, cx| {
                    tab_panel.set_collapsed(collapsed, window, cx);
                });
            }
            DockItem::Split { view, .. } => {
                for item in Self::live_children(view, cx) {
                    item.set_collapsed(collapsed, window, cx);
                }
            }
            DockItem::Tiles { .. } => {}
            DockItem::Panel { view, .. } => view.set_active(!collapsed, window, cx),
        }
    }

    fn panel_at(&self, position: Point<Pixels>, cx: &App) -> Option<Arc<dyn PanelView>> {
        match self {
            DockItem::Split { view, .. } => Self::live_children(view, cx)
                .iter()
                .find_map(|item| item.panel_at(position, cx)),

            DockItem::Tabs { view, .. } => tab_panel_at(view, position, cx),

            // Tiles paint bottom up, so the last tile under the pointer is on top. Tile body bounds
            // are in window coordinates, so the container's origin and scroll don't apply.
            DockItem::Tiles { view, .. } => {
                view.read(cx).sorted_panels().iter().rev().find_map(|item| {
                    let tabs = item.panel.view().downcast::<TabPanel>().ok()?;

                    tab_panel_at(&tabs, position, cx)
                })
            }

            DockItem::Panel { .. } => None,
        }
    }

    pub(crate) fn left_top_tab_panel(&self, cx: &App) -> Option<Entity<TabPanel>> {
        match self {
            DockItem::Tabs { view, .. } => Some(view.clone()),
            DockItem::Split { view, .. } => view.read(cx).left_top_tab_panel(true, cx),
            DockItem::Tiles { .. } => None,
            DockItem::Panel { .. } => None,
        }
    }

    pub(crate) fn right_top_tab_panel(&self, cx: &App) -> Option<Entity<TabPanel>> {
        match self {
            DockItem::Tabs { view, .. } => Some(view.clone()),
            DockItem::Split { view, .. } => view.read(cx).right_top_tab_panel(true, cx),
            DockItem::Tiles { .. } => None,
            DockItem::Panel { .. } => None,
        }
    }
}

fn tab_panel_at(
    view: &Entity<TabPanel>,
    position: Point<Pixels>,
    cx: &App,
) -> Option<Arc<dyn PanelView>> {
    let tabs = view.read(cx);
    if !tabs.content_bounds().contains(&position) {
        return None;
    }

    tabs.active_panel(cx)
}

impl DockArea {
    pub fn new(
        id: impl Into<SharedString>,
        version: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let stack_panel = cx.new(|cx| StackPanel::new(Axis::Horizontal, window, cx));

        let dock_item = DockItem::Split {
            axis: Axis::Horizontal,
            size: None,
            items: vec![],
            sizes: vec![],
            view: stack_panel.clone(),
        };

        let mut this = Self {
            id: id.into(),
            version,
            bounds: Bounds::default(),
            items: dock_item,
            zoom_view: None,
            active_tab_panel: None,
            toggle_button_panels: Edges::default(),
            toggle_button_visible: true,
            left_dock: None,
            right_dock: None,
            bottom_dock: None,
            locked: false,
            panel_style: PanelStyle::default(),
            middle_drag: None,
            nested: None,
            window: window.window_handle(),
            middle_drag_out: None,
            _subscriptions: vec![],
        };

        this.subscribe_panel(&stack_panel, window, cx);

        this
    }

    pub fn bounds(&self) -> Bounds<Pixels> {
        self.bounds
    }

    pub fn set_nested(&mut self, host: EntityId, cx: &mut Context<Self>) {
        self.nested = Some(host);
        cx.default_global::<DockHosts>().0.insert(host);
        let area = cx.entity();
        cx.default_global::<NestedAreas>()
            .0
            .insert(area.entity_id(), area.downgrade());
    }

    pub fn is_nested(&self) -> bool {
        self.nested.is_some()
    }

    pub(crate) fn middle_drag_holder(cx: &App) -> Option<Entity<DockArea>> {
        cx.try_global::<MiddleDragHolder>()?.0.as_ref()?.upgrade()
    }

    pub(crate) fn start_middle_drag(&mut self, drag: MiddleDrag, cx: &mut Context<Self>) {
        if let Some(previous) = Self::middle_drag_holder(cx)
            && previous != cx.entity()
        {
            previous.update(cx, |area, _| area.middle_drag = None);
        }

        self.middle_drag = Some(drag);
        let holder = cx.entity().downgrade();
        cx.set_global(MiddleDragHolder(Some(holder)));
    }

    /// When the holder is this area, its entity is mid-update and only `self` can read the slot.
    fn take_middle_drag(
        &mut self,
        button: MouseButton,
        cx: &mut Context<Self>,
    ) -> Option<MiddleDrag> {
        let take = |slot: &mut Option<MiddleDrag>| {
            if slot.as_ref().map(|drag| drag.button) != Some(button) {
                return None;
            }
            slot.take()
        };

        let holder = Self::middle_drag_holder(cx)?;
        if holder == cx.entity() {
            return take(&mut self.middle_drag);
        }

        holder.update(cx, |holder, _| take(&mut holder.middle_drag))
    }

    pub fn on_middle_drag_out(
        &mut self,
        handler: impl Fn(Arc<dyn PanelView>, Point<Pixels>, &mut Window, &mut App) + 'static,
    ) {
        self.middle_drag_out = Some(Box::new(handler));
    }

    pub(crate) fn edge_placement(&self, position: Point<Pixels>) -> Option<Placement> {
        let band = px(20.);
        let bounds = self.bounds;

        if self.nested.is_some() {
            if !bounds.contains(&position) {
                return None;
            }
            if position.y < bounds.top() + band {
                return Some(Placement::Top);
            }
            if position.y > bounds.bottom() - band {
                return Some(Placement::Bottom);
            }
            return None;
        }

        if position.y < bounds.top() + band {
            Some(Placement::Top)
        } else if position.y > bounds.bottom() - band {
            Some(Placement::Bottom)
        } else {
            None
        }
    }

    fn dock_at_root(
        &mut self,
        drag: MiddleDrag,
        placement: Placement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let DockItem::Split { view: root, .. } = &self.items else {
            return;
        };
        let root = root.clone();
        if root.read(cx).axis != placement.axis() {
            return;
        }
        if lives_inside(drag.panel.view().entity_id(), self.nested, cx) {
            return;
        }
        let Some(source) = drag.source.upgrade() else {
            return;
        };
        source.update(cx, |tabs, cx| {
            tabs.move_panel_out(drag.panel.clone(), window, cx);
        });

        let weak_dock = cx.entity().downgrade();
        let new_tabs = cx.new(|cx| TabPanel::new(None, weak_dock.clone(), window, cx));
        new_tabs.update(cx, |tabs, cx| tabs.add_panel(drag.panel, window, cx));
        let new_tabs: Arc<dyn PanelView> = Arc::new(new_tabs);
        root.update(cx, |stack, cx| match placement {
            Placement::Top => stack.insert_panel_before(new_tabs, 0, None, weak_dock, window, cx),
            Placement::Bottom => stack.add_panel(new_tabs, None, weak_dock, window, cx),
            _ => {}
        });

        source.update(cx, |tabs, cx| tabs.remove_self_if_empty(window, cx));
        panel_dropped(cx);
    }

    fn on_unclaimed_release(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.take_middle_drag(event.button, cx).is_none() {
            return;
        }
        window.refresh();
    }

    fn on_foreign_release_out(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.nested.is_some() {
            return;
        }
        if Self::middle_drag_holder(cx).is_none_or(|holder| holder == cx.entity()) {
            return;
        }

        let win_size = window.viewport_size();
        let position = event.position;
        if position.x < px(0.)
            || position.y < px(0.)
            || position.x > win_size.width
            || position.y > win_size.height
        {
            return;
        }
        let Some(placement) = self.edge_placement(position) else {
            return;
        };
        let Some(drag) = self.take_middle_drag(event.button, cx) else {
            return;
        };

        cx.stop_propagation();
        self.dock_at_root(drag, placement, window, cx);
        window.refresh();
    }

    fn on_overlay_release(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.middle_drag.as_ref().map(|drag| drag.button) != Some(event.button) {
            return;
        }
        let Some(placement) = self.edge_placement(event.position) else {
            return;
        };
        let Some(drag) = self.middle_drag.take() else {
            return;
        };
        cx.stop_propagation();
        self.dock_at_root(drag, placement, window, cx);
        window.refresh();
    }

    fn on_overlay_release_out(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.middle_drag.as_ref().map(|drag| drag.button) != Some(event.button) {
            return;
        }
        let Some(drag) = self.middle_drag.take() else {
            return;
        };
        window.refresh();
        let Some(handler) = self.middle_drag_out.as_ref() else {
            return;
        };
        let Some(source) = drag.source.upgrade() else {
            return;
        };
        source.update(cx, |tabs, cx| {
            tabs.move_panel_out(drag.panel.clone(), window, cx);
        });
        handler(drag.panel, event.position, window, cx);
        panel_dropped(cx);
    }

    pub fn items(&self) -> &DockItem {
        &self.items
    }

    /// The group in the center whose panel covers the most of the window, or none before the
    /// first paint. The first on a tie.
    pub fn largest_group(&self, cx: &App) -> Option<Entity<TabPanel>> {
        fn groups(node: &Arc<dyn PanelView>, cx: &App, out: &mut Vec<Entity<TabPanel>>) {
            let view = node.view();
            if let Ok(tabs) = view.clone().downcast::<TabPanel>() {
                out.push(tabs);
            } else if let Ok(stack) = view.downcast::<StackPanel>() {
                for child in stack.read(cx).panels() {
                    groups(child, cx, out);
                }
            }
        }

        let mut found = Vec::new();
        groups(&self.items.view(), cx, &mut found);

        TabPanel::largest(found, cx)
    }

    pub fn accepts_drop_at(&self, position: Point<Pixels>, cx: &App) -> bool {
        self.panel_at(position, cx)
            .is_some_and(|panel| panel.accepts_drop(cx))
    }

    fn panel_at(&self, position: Point<Pixels>, cx: &App) -> Option<Arc<dyn PanelView>> {
        if let Some(zoomed) = self.zoom_view.clone() {
            let tabs = zoomed.downcast::<TabPanel>().ok()?;

            return tab_panel_at(&tabs, position, cx);
        }

        if let Some(panel) = self.items.panel_at(position, cx) {
            return Some(panel);
        }

        [&self.left_dock, &self.right_dock, &self.bottom_dock]
            .into_iter()
            .flatten()
            .find_map(|dock| {
                let dock = dock.read(cx);
                if !dock.is_open() {
                    return None;
                }

                dock.panel.panel_at(position, cx)
            })
    }

    fn subscribe_tiles_item_drop(
        &mut self,
        tile_panel: &Entity<Tiles>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self._subscriptions
            .push(cx.subscribe(tile_panel, move |_, _, evt: &DragDrop, cx| {
                let item = evt.0.clone();
                cx.emit(DockEvent::DragDrop(item));
            }));
    }

    pub fn panel_style(mut self, style: PanelStyle) -> Self {
        self.panel_style = style;
        self
    }

    pub fn set_version(&mut self, version: usize, _: &mut Window, cx: &mut Context<Self>) {
        self.version = Some(version);
        cx.notify();
    }

    #[deprecated(note = "Use `set_center` instead")]
    pub fn set_root(&mut self, item: DockItem, window: &mut Window, cx: &mut Context<Self>) {
        self.set_center(item, window, cx);
    }

    pub fn set_center(&mut self, item: DockItem, window: &mut Window, cx: &mut Context<Self>) {
        // Drop the zoom first or the discarded view stays painted over the new layout.
        self.zoom_out(window, cx);
        self.subscribe_item(&item, window, cx);
        self.items = item.shed();
        self.update_toggle_button_tab_panels(window, cx);
        cx.notify();
    }

    pub fn set_left_dock(
        &mut self,
        panel: DockItem,
        size: Option<Pixels>,
        open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.subscribe_item(&panel, window, cx);
        let weak_self = cx.entity().downgrade();
        self.left_dock = Some(cx.new(|cx| {
            let mut dock = Dock::left(weak_self.clone(), window, cx);
            if let Some(size) = size {
                dock.set_size(size, window, cx);
            }
            dock.set_panel(panel, window, cx);
            dock.set_open(open, window, cx);
            dock
        }));
        self.update_toggle_button_tab_panels(window, cx);
    }

    pub fn set_bottom_dock(
        &mut self,
        panel: DockItem,
        size: Option<Pixels>,
        open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.subscribe_item(&panel, window, cx);
        let weak_self = cx.entity().downgrade();
        self.bottom_dock = Some(cx.new(|cx| {
            let mut dock = Dock::bottom(weak_self.clone(), window, cx);
            if let Some(size) = size {
                dock.set_size(size, window, cx);
            }
            dock.set_panel(panel, window, cx);
            dock.set_open(open, window, cx);
            dock
        }));
        self.update_toggle_button_tab_panels(window, cx);
    }

    pub fn set_right_dock(
        &mut self,
        panel: DockItem,
        size: Option<Pixels>,
        open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.subscribe_item(&panel, window, cx);
        let weak_self = cx.entity().downgrade();
        self.right_dock = Some(cx.new(|cx| {
            let mut dock = Dock::right(weak_self.clone(), window, cx);
            if let Some(size) = size {
                dock.set_size(size, window, cx);
            }
            dock.set_panel(panel, window, cx);
            dock.set_open(open, window, cx);
            dock
        }));
        self.update_toggle_button_tab_panels(window, cx);
    }

    pub fn set_locked(&mut self, locked: bool, _window: &mut Window, _cx: &mut App) {
        self.locked = locked;
    }

    #[inline]
    pub fn is_locked(&self) -> bool {
        self.locked
    }

    pub fn has_dock(&self, placement: DockPlacement) -> bool {
        match placement {
            DockPlacement::Left => self.left_dock.is_some(),
            DockPlacement::Bottom => self.bottom_dock.is_some(),
            DockPlacement::Right => self.right_dock.is_some(),
            DockPlacement::Center => false,
        }
    }

    pub fn is_dock_open(&self, placement: DockPlacement, cx: &App) -> bool {
        match placement {
            DockPlacement::Left => self
                .left_dock
                .as_ref()
                .map(|dock| dock.read(cx).is_open())
                .unwrap_or(false),
            DockPlacement::Bottom => self
                .bottom_dock
                .as_ref()
                .map(|dock| dock.read(cx).is_open())
                .unwrap_or(false),
            DockPlacement::Right => self
                .right_dock
                .as_ref()
                .map(|dock| dock.read(cx).is_open())
                .unwrap_or(false),
            DockPlacement::Center => false,
        }
    }

    pub fn set_dock_collapsible(
        &mut self,
        collapsible_edges: Edges<bool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(left_dock) = self.left_dock.as_ref() {
            left_dock.update(cx, |dock, cx| {
                dock.set_collapsible(collapsible_edges.left, window, cx);
            });
        }

        if let Some(bottom_dock) = self.bottom_dock.as_ref() {
            bottom_dock.update(cx, |dock, cx| {
                dock.set_collapsible(collapsible_edges.bottom, window, cx);
            });
        }

        if let Some(right_dock) = self.right_dock.as_ref() {
            right_dock.update(cx, |dock, cx| {
                dock.set_collapsible(collapsible_edges.right, window, cx);
            });
        }
    }

    pub fn is_dock_collapsible(&self, placement: DockPlacement, cx: &App) -> bool {
        match placement {
            DockPlacement::Left => self
                .left_dock
                .as_ref()
                .map(|dock| dock.read(cx).collapsible)
                .unwrap_or(false),
            DockPlacement::Bottom => self
                .bottom_dock
                .as_ref()
                .map(|dock| dock.read(cx).collapsible)
                .unwrap_or(false),
            DockPlacement::Right => self
                .right_dock
                .as_ref()
                .map(|dock| dock.read(cx).collapsible)
                .unwrap_or(false),
            DockPlacement::Center => false,
        }
    }

    pub fn toggle_dock(
        &self,
        placement: DockPlacement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dock = match placement {
            DockPlacement::Left => &self.left_dock,
            DockPlacement::Bottom => &self.bottom_dock,
            DockPlacement::Right => &self.right_dock,
            DockPlacement::Center => return,
        };

        if let Some(dock) = dock {
            dock.update(cx, |view, cx| {
                view.toggle_open(window, cx);
            })
        }
    }

    pub fn set_toggle_button_visible(&mut self, visible: bool, _: &mut Context<Self>) {
        self.toggle_button_visible = visible;
    }

    pub fn add_panel(
        &mut self,
        panel: Arc<dyn PanelView>,
        placement: DockPlacement,
        bounds: Option<Bounds<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let weak_self = cx.entity().downgrade();
        match placement {
            DockPlacement::Left => {
                if let Some(dock) = self.left_dock.as_ref() {
                    dock.update(cx, |dock, cx| dock.add_panel(panel, window, cx))
                } else {
                    self.set_left_dock(
                        DockItem::tabs(vec![panel], &weak_self, window, cx),
                        None,
                        true,
                        window,
                        cx,
                    );
                }
            }
            DockPlacement::Bottom => {
                if let Some(dock) = self.bottom_dock.as_ref() {
                    dock.update(cx, |dock, cx| dock.add_panel(panel, window, cx))
                } else {
                    self.set_bottom_dock(
                        DockItem::tabs(vec![panel], &weak_self, window, cx),
                        None,
                        true,
                        window,
                        cx,
                    );
                }
            }
            DockPlacement::Right => {
                if let Some(dock) = self.right_dock.as_ref() {
                    dock.update(cx, |dock, cx| dock.add_panel(panel, window, cx))
                } else {
                    self.set_right_dock(
                        DockItem::tabs(vec![panel], &weak_self, window, cx),
                        None,
                        true,
                        window,
                        cx,
                    );
                }
            }
            DockPlacement::Center => {
                self.items
                    .add_panel(panel, &cx.entity().downgrade(), bounds, window, cx);
            }
        }
    }

    pub fn remove_panel(
        &mut self,
        panel: Arc<dyn PanelView>,
        placement: DockPlacement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match placement {
            DockPlacement::Left => {
                if let Some(dock) = self.left_dock.as_mut() {
                    dock.update(cx, |dock, cx| {
                        dock.remove_panel(panel, window, cx);
                    });
                }
            }
            DockPlacement::Right => {
                if let Some(dock) = self.right_dock.as_mut() {
                    dock.update(cx, |dock, cx| {
                        dock.remove_panel(panel, window, cx);
                    });
                }
            }
            DockPlacement::Bottom => {
                if let Some(dock) = self.bottom_dock.as_mut() {
                    dock.update(cx, |dock, cx| {
                        dock.remove_panel(panel, window, cx);
                    });
                }
            }
            DockPlacement::Center => {
                self.items.remove_panel(panel, window, cx);
            }
        }
        cx.notify();
    }

    pub fn remove_panel_from_all_docks(
        &mut self,
        panel: Arc<dyn PanelView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.remove_panel(panel.clone(), DockPlacement::Center, window, cx);
        self.remove_panel(panel.clone(), DockPlacement::Left, window, cx);
        self.remove_panel(panel.clone(), DockPlacement::Right, window, cx);
        self.remove_panel(panel.clone(), DockPlacement::Bottom, window, cx);
    }

    /// Whether [`Self::focus_panel_named`] has a panel by that name to go to.
    pub fn holds_panel_named(&self, name: &str, cx: &App) -> bool {
        let mut roots = vec![self.items.view()];
        for dock in [&self.left_dock, &self.bottom_dock, &self.right_dock]
            .into_iter()
            .flatten()
        {
            roots.push(dock.read(cx).panel.view());
        }

        roots.iter().any(|root| {
            Self::find_panel_named(root, name, cx).is_some()
                || Self::find_arranged(root, name, cx).is_some()
        })
    }

    pub fn focus_panel_named(
        &self,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let mut roots = vec![self.items.view()];
        for dock in [&self.left_dock, &self.bottom_dock, &self.right_dock]
            .into_iter()
            .flatten()
        {
            roots.push(dock.read(cx).panel.view());
        }
        for root in &roots {
            if let Some((tabs, panel)) = Self::find_panel_named(root, name, cx) {
                tabs.update(cx, |tabs, cx| tabs.focus_panel(&panel, window, cx));
                return true;
            }
        }
        for root in &roots {
            if let Some((tabs, path)) = Self::find_arranged(root, name, cx) {
                tabs.update(cx, |tabs, cx| tabs.focus_panel(&path[0], window, cx));
                arranged::reveal_path(&path, window, cx);
                if let Some(found) = path.last() {
                    found.focus_handle(cx).focus(window);
                }
                return true;
            }
        }
        false
    }

    pub fn panel_named(&self, name: &str, cx: &App) -> Option<Arc<dyn PanelView>> {
        let mut roots = vec![self.items.view()];
        for dock in [&self.left_dock, &self.bottom_dock, &self.right_dock]
            .into_iter()
            .flatten()
        {
            roots.push(dock.read(cx).panel.view());
        }
        roots
            .iter()
            .find_map(|root| Self::find_panel_named(root, name, cx).map(|(_, panel)| panel))
            .or_else(|| {
                roots.iter().find_map(|root| {
                    Self::find_arranged(root, name, cx).and_then(|(_, path)| path.last().cloned())
                })
            })
    }

    fn find_panel_named(
        view: &Arc<dyn PanelView>,
        name: &str,
        cx: &App,
    ) -> Option<(Entity<TabPanel>, Arc<dyn PanelView>)> {
        let any = view.view();
        if let Ok(stack) = any.clone().downcast::<StackPanel>() {
            return stack
                .read(cx)
                .panels()
                .iter()
                .find_map(|child| Self::find_panel_named(child, name, cx));
        }
        if let Ok(tabs) = any.clone().downcast::<TabPanel>() {
            return tabs
                .read(cx)
                .panels()
                .iter()
                .find(|panel| panel.panel_name(cx) == name)
                .map(|panel| (tabs.clone(), panel.clone()));
        }
        if let Ok(tiles) = any.downcast::<Tiles>() {
            return tiles
                .read(cx)
                .panels()
                .iter()
                .find_map(|item| Self::find_panel_named(&item.panel, name, cx));
        }
        None
    }

    /// A panel named `name` held inside an arrangement in a tab group, with the way down to it:
    /// the tab group's own panel first and the found panel last.
    fn find_arranged(
        view: &Arc<dyn PanelView>,
        name: &str,
        cx: &App,
    ) -> Option<(Entity<TabPanel>, Vec<Arc<dyn PanelView>>)> {
        let any = view.view();
        if let Ok(stack) = any.clone().downcast::<StackPanel>() {
            return stack
                .read(cx)
                .panels()
                .iter()
                .find_map(|child| Self::find_arranged(child, name, cx));
        }
        if let Ok(tabs) = any.clone().downcast::<TabPanel>() {
            return tabs.read(cx).panels().iter().find_map(|panel| {
                let mut path = arranged::path_to(panel, name, cx)?;
                path.insert(0, panel.clone());
                Some((tabs.clone(), path))
            });
        }
        if let Ok(tiles) = any.downcast::<Tiles>() {
            return tiles
                .read(cx)
                .panels()
                .iter()
                .find_map(|item| Self::find_arranged(&item.panel, name, cx));
        }
        None
    }

    pub fn load(
        &mut self,
        state: DockAreaState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        // Drop the zoom first or the discarded view stays painted over the new layout.
        self.zoom_out(window, cx);
        self.version = state.version;
        let weak_self = cx.entity().downgrade();

        if let Some(left_dock_state) = state.left_dock {
            self.left_dock = Some(left_dock_state.to_dock(weak_self.clone(), window, cx));
        }

        if let Some(right_dock_state) = state.right_dock {
            self.right_dock = Some(right_dock_state.to_dock(weak_self.clone(), window, cx));
        }

        if let Some(bottom_dock_state) = state.bottom_dock {
            self.bottom_dock = Some(bottom_dock_state.to_dock(weak_self.clone(), window, cx));
        }

        self.items = state.center.to_item(weak_self, window, cx).shed();
        self.update_toggle_button_tab_panels(window, cx);
        Ok(())
    }

    pub fn dump(&self, cx: &App) -> DockAreaState {
        let root = self.items.view();
        let center = root.dump(cx);

        let left_dock = self
            .left_dock
            .as_ref()
            .map(|dock| DockState::new(dock.clone(), cx));
        let right_dock = self
            .right_dock
            .as_ref()
            .map(|dock| DockState::new(dock.clone(), cx));
        let bottom_dock = self
            .bottom_dock
            .as_ref()
            .map(|dock| DockState::new(dock.clone(), cx));

        DockAreaState {
            version: self.version,
            center,
            left_dock,
            right_dock,
            bottom_dock,
        }
    }

    #[allow(clippy::only_used_in_recursion)]
    fn subscribe_item(&mut self, item: &DockItem, window: &mut Window, cx: &mut Context<Self>) {
        match item {
            DockItem::Split { items, .. } => {
                for item in items {
                    self.subscribe_item(item, window, cx);
                }

                // The deferred subscribe_panel in split_with_sizes already subscribes this; twice
                // double-fires.
            }
            DockItem::Tabs { .. } => {}
            DockItem::Tiles { .. } => {}
            DockItem::Panel { .. } => {}
        }
    }

    pub(crate) fn subscribe_panel<P: Panel>(
        &mut self,
        view: &Entity<P>,
        window: &mut Window,
        cx: &mut Context<DockArea>,
    ) {
        let subscription =
            cx.subscribe_in(
                view,
                window,
                move |_, panel, event, window, cx| match event {
                    PanelEvent::ZoomIn => {
                        let panel = panel.clone();
                        cx.spawn_in(window, async move |view, window| {
                            _ = view.update_in(window, |view, window, cx| {
                                view.set_zoomed_in(panel, window, cx);
                                cx.notify();
                            });
                        })
                        .detach();
                    }
                    PanelEvent::ZoomOut => cx
                        .spawn_in(window, async move |view, window| {
                            _ = view.update_in(window, |view, window, cx| {
                                view.set_zoomed_out(window, cx);
                            });
                        })
                        .detach(),
                    PanelEvent::LayoutChanged => {
                        cx.spawn_in(window, async move |view, window| {
                            _ = view.update_in(window, |view, window, cx| {
                                view.update_toggle_button_tab_panels(window, cx)
                            });
                        })
                        .detach();
                        cx.emit(DockEvent::LayoutChanged);
                    }
                },
            );

        self._subscriptions.push(subscription);
    }

    pub fn id(&self) -> SharedString {
        self.id.clone()
    }

    pub fn set_zoomed_in<P: Panel>(
        &mut self,
        panel: Entity<P>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.zoom_view = Some(panel.into());
        cx.notify();
    }

    pub fn set_zoomed_out(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.zoom_view = None;
        cx.notify();
    }

    pub fn toggle_zoom_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.zoom_view.is_some() {
            self.zoom_out(window, cx);
            return;
        }
        let Some(tab_panel) = self.active_tab_panel.as_ref().and_then(|p| p.upgrade()) else {
            return;
        };
        tab_panel.update(cx, |panel, cx| panel.toggle_zoom(window, cx));
    }

    pub fn zoom_out(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(view) = self.zoom_view.clone() else {
            return false;
        };
        if let Ok(tab_panel) = view.downcast::<TabPanel>() {
            tab_panel.update(cx, |panel, cx| panel.zoom_out(window, cx));
        }

        self.set_zoomed_out(window, cx);
        true
    }

    fn render_items(&self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        match &self.items {
            DockItem::Split { view, .. } => view.clone().into_any_element(),
            DockItem::Tabs { view, .. } => view.clone().into_any_element(),
            DockItem::Tiles { view, .. } => view.clone().into_any_element(),
            DockItem::Panel { view, .. } => {
                note_shown(view, cx);
                view.view().into_any_element()
            }
        }
    }

    pub fn update_toggle_button_tab_panels(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.toggle_button_panels.left = self
            .items
            .left_top_tab_panel(cx)
            .map(|view| view.entity_id());

        self.toggle_button_panels.right = self
            .items
            .right_top_tab_panel(cx)
            .map(|view| view.entity_id());

        self.toggle_button_panels.bottom = self
            .bottom_dock
            .as_ref()
            .and_then(|dock| dock.read(cx).panel.left_top_tab_panel(cx))
            .map(|view| view.entity_id());
    }
}

fn edge_strip(dock_bounds: Bounds<Pixels>, placement: Placement, cx: &App) -> gpui::Div {
    let h = dock_bounds.size.height * 0.25;
    div()
        .absolute()
        .left(dock_bounds.left())
        .w(dock_bounds.size.width)
        .bg(cx.theme().drop_target)
        .map(|this| match placement {
            Placement::Top => this.top(dock_bounds.top()).h(h),
            _ => this.top(dock_bounds.bottom() - h).h(h),
        })
}

impl EventEmitter<DockEvent> for DockArea {}
impl Render for DockArea {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity().clone();

        let win_size = window.viewport_size();
        let foreign_edge = Self::middle_drag_holder(cx)
            .filter(|holder| self.nested.is_none() && *holder != cx.entity())
            .and_then(|holder| {
                holder
                    .read(cx)
                    .middle_drag
                    .as_ref()
                    .map(|drag| drag.position)
            })
            .filter(|position| {
                !self.bounds.contains(position)
                    && position.x >= px(0.)
                    && position.y >= px(0.)
                    && position.x <= win_size.width
                    && position.y <= win_size.height
            })
            .and_then(|position| self.edge_placement(position));
        let dock_bounds = self.bounds;

        div()
            .id("dock-area")
            .relative()
            .size_full()
            .overflow_hidden()
            .child(
                canvas(
                    move |bounds, _, cx| view.update(cx, |r, _| r.bounds = bounds),
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            // Runs after the tab panels' handlers: bubble goes children first.
            .on_mouse_up(MouseButton::Middle, cx.listener(Self::on_unclaimed_release))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_unclaimed_release))
            .on_mouse_up_out(
                MouseButton::Middle,
                cx.listener(Self::on_foreign_release_out),
            )
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_foreign_release_out))
            .when_some(foreign_edge, |this, placement| {
                this.child(
                    deferred(anchored().position(point(px(0.), px(0.))).child(
                        div().w(win_size.width).h(win_size.height).child(edge_strip(
                            dock_bounds,
                            placement,
                            cx,
                        )),
                    ))
                    .with_priority(1),
                )
            })
            // Painted last so its handlers run first in the bubble.
            .when_some(self.middle_drag.as_ref(), |this, drag| {
                // The viewport, not window.bounds(), which includes window chrome.
                let win_size = window.viewport_size();
                let outside = drag.position.x < px(0.)
                    || drag.position.y < px(0.)
                    || drag.position.x > win_size.width
                    || drag.position.y > win_size.height;

                let edge_preview = if outside {
                    None
                } else {
                    self.edge_placement(drag.position)
                };
                this.child(
                    deferred(
                        // Without an explicit position it anchors at the dock area's origin, below
                        // the menu bar.
                        anchored().position(point(px(0.), px(0.))).child(
                            div()
                                .id("middle-drag-overlay")
                                .w(win_size.width)
                                .h(win_size.height)
                                .when(outside, |this| {
                                    this.border_2().border_color(cx.theme().drag_border)
                                })
                                .child({
                                    // Window-level: the button grab reports coordinates past the
                                    // window edges, which hover-gated listeners never see.
                                    let dock = cx.entity();
                                    canvas(
                                        |_, _, _| {},
                                        move |_, _, window, _| {
                                            window.on_mouse_event(
                                                move |event: &MouseMoveEvent, phase, window, cx| {
                                                    if !phase.bubble() {
                                                        return;
                                                    }
                                                    dock.update(cx, |this, _| {
                                                        let Some(drag) = this.middle_drag.as_mut()
                                                        else {
                                                            return;
                                                        };
                                                        if event.pressed_button == Some(drag.button)
                                                        {
                                                            drag.position = event.position;
                                                        } else {
                                                            this.middle_drag = None;
                                                        }
                                                    });
                                                    window.refresh();
                                                },
                                            );
                                        },
                                    )
                                    .absolute()
                                    .size_full()
                                })
                                .on_mouse_up(
                                    MouseButton::Middle,
                                    cx.listener(Self::on_overlay_release),
                                )
                                .on_mouse_up(
                                    MouseButton::Left,
                                    cx.listener(Self::on_overlay_release),
                                )
                                .on_mouse_up_out(
                                    MouseButton::Middle,
                                    cx.listener(Self::on_overlay_release_out),
                                )
                                .on_mouse_up_out(
                                    MouseButton::Left,
                                    cx.listener(Self::on_overlay_release_out),
                                )
                                .when_some(edge_preview, |this, placement| {
                                    this.child(edge_strip(dock_bounds, placement, cx))
                                })
                                .child(
                                    anchored()
                                        .position(drag.position + point(px(8.), px(8.)))
                                        .snap_to_window()
                                        .child(drag.chip.clone()),
                                ),
                        ),
                    )
                    .with_priority(2),
                )
            })
            .map(|this| {
                if let Some(zoom_view) = self.zoom_view.clone() {
                    this.child(zoom_view)
                } else {
                    match &self.items {
                        DockItem::Tiles { view, .. } => this.child(view.clone()),
                        _ => this.child(
                            div()
                                .flex()
                                .flex_row()
                                .h_full()
                                .when_some(self.left_dock.clone(), |this, dock| {
                                    this.child(div().flex().flex_none().child(dock))
                                })
                                .child(
                                    div()
                                        .flex()
                                        .flex_1()
                                        .flex_col()
                                        .overflow_hidden()
                                        .child(
                                            div()
                                                .flex_1()
                                                .overflow_hidden()
                                                .child(self.render_items(window, cx)),
                                        )
                                        .when_some(self.bottom_dock.clone(), |this, dock| {
                                            this.child(dock)
                                        }),
                                )
                                .when_some(self.right_dock.clone(), |this, dock| {
                                    this.child(div().flex().flex_none().child(dock))
                                }),
                        ),
                    }
                }
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Context, FocusHandle, Focusable, TestAppContext, div};

    struct Probe {
        focus: FocusHandle,
    }

    impl EventEmitter<PanelEvent> for Probe {}

    impl Focusable for Probe {
        fn focus_handle(&self, _: &App) -> FocusHandle {
            self.focus.clone()
        }
    }

    impl Render for Probe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    impl Panel for Probe {
        fn panel_name(&self) -> &'static str {
            "probe"
        }
    }

    struct Host {
        focus: FocusHandle,
    }

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().track_focus(&self.focus)
        }
    }

    #[gpui::test]
    fn building_a_tab_group_leaves_focus_where_it_was(cx: &mut TestAppContext) {
        let window = cx.add_window(|_, cx| Host {
            focus: cx.focus_handle(),
        });

        window
            .update(cx, |host, window, cx| {
                let before = host.focus.clone();
                window.focus(&before);

                let panels: Vec<Arc<dyn PanelView>> = (0..3)
                    .map(|_| {
                        let probe = cx.new(|cx| Probe {
                            focus: cx.focus_handle(),
                        });
                        Arc::new(probe) as Arc<dyn PanelView>
                    })
                    .collect();
                let _tabs = DockItem::tabs(panels, &WeakEntity::new_invalid(), window, cx);

                assert_eq!(window.focused(cx), Some(before));
            })
            .unwrap();
    }

    #[gpui::test]
    fn a_saved_particles_panel_restores_as_a_placeholder(cx: &mut TestAppContext) {
        // The shape the particles panel saved before rox dropped it.
        let particles = PanelState {
            panel_name: "particles".to_string(),
            children: Vec::new(),
            info: PanelInfo::panel(serde_json::json!({
                "emitters": [{ "id": 1, "enabled": true, "rate": 40.0, "shape": "point" }],
                "routes": [],
                "scene": { "gravity": 0.0, "drag": 0.4, "round": true, "glow": false },
                "forces": { "turbulence": 280.0, "turbulence_scale": 220.0 },
            })),
        };
        let layout = PanelState {
            panel_name: "TabPanel".to_string(),
            children: vec![particles.clone()],
            info: PanelInfo::tabs(0),
        };

        let window = cx.add_window(|_, cx| Host {
            focus: cx.focus_handle(),
        });

        window
            .update(cx, |_, window, cx| {
                cx.set_global(PanelRegistry::new());

                let item = layout.to_item(WeakEntity::new_invalid(), window, cx);
                let DockItem::Tabs { items, .. } = &item else {
                    panic!("the layout restores as a tab group");
                };

                assert_eq!(items.len(), 1);
                assert_eq!(items[0].panel_name(cx), "InvalidPanel");
                assert_eq!(items[0].dump(cx), particles);
            })
            .unwrap();
    }

    #[gpui::test]
    fn a_press_claim_holds_for_a_tab_group_inside_its_host(cx: &mut TestAppContext) {
        let window = cx.add_window(|_, cx| Host {
            focus: cx.focus_handle(),
        });

        window
            .update(cx, |_, _, cx| {
                let canvas = cx.new(|cx| Probe {
                    focus: cx.focus_handle(),
                });
                let gridded = cx.new(|cx| Probe {
                    focus: cx.focus_handle(),
                });
                let spot = Bounds::new(point(px(100.), px(100.)), gpui::size(px(10.), px(10.)));
                claim_presses(canvas.downgrade().into(), vec![spot], cx);

                let on = point(px(105.), px(105.));
                let off = point(px(150.), px(105.));
                let (panel, host) = (gridded.entity_id(), Some(canvas.entity_id()));

                assert!(claimed_at(panel, host, on, cx));
                assert!(!claimed_at(panel, host, off, cx));
                assert!(
                    !claimed_at(panel, None, on, cx),
                    "a group outside the host keeps its grab"
                );

                claim_presses(canvas.downgrade().into(), Vec::new(), cx);
                assert!(!claimed_at(panel, host, on, cx));
            })
            .unwrap();
    }
}
