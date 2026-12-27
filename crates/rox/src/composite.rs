use std::cell::Cell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use gpui::{
    Along, AnyElement, AnyWeakView, App, Axis, Bounds, Context, Div, Entity, EntityId,
    EventEmitter, FocusHandle, Focusable, Global, MouseButton, MouseMoveEvent, MouseUpEvent,
    Pixels, Point, SharedString, StyleRefinement, WeakEntity, Window, div, prelude::*, px, svg,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_component::{Icon, Sizable as _};
use rox_dock::{DockArea, Panel, PanelEvent, PanelRegistry, PanelState, PanelView, TabPanel};

use crate::panel_catalog::{self as catalog, PanelDef};
use crate::panel_settings;
use crate::workspace::Workspace;
use crate::workspace::closed::Swapped;
use rox_core::settings;
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_api::panel::{AppState, PanelSettings};
use serde::Serialize;

pub type Slot = Option<Arc<dyn PanelView>>;

/// Arrangements nest this many deep in one dock. A canvas grid starts a new dock.
pub const MAX_NESTING: usize = 4;

// "depth" is the overlay's old registry name, which still restores.
const ARRANGEMENTS: &[&str] = &[
    "drawer",
    "group",
    "overlay",
    "depth",
    "popover",
    "slide",
    "navigation",
    "canvas",
];

pub fn arranges(panel_name: &str) -> bool {
    ARRANGEMENTS.contains(&panel_name)
}

pub fn nests_at(level: usize) -> bool {
    level < MAX_NESTING
}

thread_local! {
    static RESTORING: Cell<usize> = const { Cell::new(0) };
}

/// The level a panel built while this is held sits at, so a preset or a restore deepens from it.
pub struct Nesting(usize);

impl Nesting {
    pub fn enter(level: usize) -> Nesting {
        Nesting(RESTORING.replace(level))
    }
}

impl Drop for Nesting {
    fn drop(&mut self) {
        RESTORING.set(self.0);
    }
}

/// Opens the settings of the panel with focus, or the host's own. A color picked on the host asks
/// for the host's, wherever the focus is.
pub fn open_slot_settings<'a, P: PanelSettings>(
    slots: impl IntoIterator<Item = &'a Slot>,
    window: &mut Window,
    cx: &mut Context<P>,
) {
    let host = cx.entity();
    let focused = slots
        .into_iter()
        .flatten()
        .find(|child| child.focus_handle(cx).contains_focused(window, cx))
        .filter(|_| !rox_panel_api::panel_settings::asked_for(host.entity_id(), cx))
        .cloned();

    match focused {
        Some(child) => child.open_settings(window, cx),

        // Deferred: `open` reads the host, which is being updated here.
        None => cx.defer(move |cx| rox_panel_api::panel_settings::open(host, cx)),
    }
}

/// `on_added_to` only reaches panels the dock holds directly, so the host introduces its own.
pub fn introduce_slots<'a>(
    children: impl IntoIterator<Item = &'a Arc<dyn PanelView>>,
    tab_panel: &Option<WeakEntity<TabPanel>>,
    introduced: &mut bool,
    window: &mut Window,
    cx: &mut App,
) {
    if *introduced {
        return;
    }
    let Some(tabs) = tab_panel else {
        return;
    };
    *introduced = true;
    for child in children {
        child.on_added_to(tabs.clone(), window, cx);
    }
}

/// Names `lead` as the child whose title suffix the arrangement shows as its own, so a strip
/// that carries the arrangement carries the child and the child leaves its own header row out.
/// Called from the arrangement's render, which runs before its children's, so a child reads the
/// lead of the frame it draws in.
pub fn lead_strip<P: 'static>(lead: Option<&Arc<dyn PanelView>>, cx: &mut Context<P>) {
    let lead = lead.map(|lead| lead.view().entity_id());
    rox_dock::set_strip_lead(cx.entity().downgrade().into(), lead, cx);
}

/// A slot whose child replays its last frame until something inside it changes or its bounds
/// move, the way the dock draws a docked panel. Every redraw of the host leaves the child alone.
/// Cinema's drawer at 50k tracks, release build: 15 ms a frame uncached, 5 cached.
pub fn menu_routed_slot(
    child: &Arc<dyn PanelView>,
    tab_panel: &Option<WeakEntity<TabPanel>>,
    window: &Window,
    cx: &mut App,
) -> Div {
    rox_dock::note_shown(child, cx);

    let view = child.view();
    let view = if inherits_as_before(child, tab_panel, window, cx) {
        view.cached(StyleRefinement::default().size_full())
            .into_any_element()
    } else {
        view.into_any_element()
    };

    routed_slot(view, child, tab_panel)
}

/// What a child takes from its host without being notified when it changes, per child, as of the
/// host's last render.
#[derive(Default)]
struct Inherited(HashMap<EntityId, (AnyWeakView, u64)>);

impl Global for Inherited {}

/// False when the host's palette scope, font scale, the strip carrying the child's title, or its
/// nesting changed since the child last drew here. A cached child would replay its old frame
/// through any of those, so it draws uncached for that frame instead. The tint refreshes every
/// window and the text style is part of the cache key, so neither needs a look here.
fn inherits_as_before(
    child: &Arc<dyn PanelView>,
    tab_panel: &Option<WeakEntity<TabPanel>>,
    window: &Window,
    cx: &mut App,
) -> bool {
    let id = child.view().entity_id();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    palette::Held::here().key().hash(&mut hasher);
    f32::from(window.rem_size()).to_bits().hash(&mut hasher);
    rox_panel_api::panel::draws_own_header(tab_panel, id, cx).hash(&mut hasher);
    level(id, cx).hash(&mut hasher);
    let key = hasher.finish();

    let held = cx
        .try_global::<Inherited>()
        .and_then(|inherited| inherited.0.get(&id))
        .map(|(_, key)| *key);
    if held == Some(key) {
        return true;
    }

    let inherited = &mut cx.default_global::<Inherited>().0;
    inherited.retain(|_, (view, _)| view.upgrade().is_some());
    inherited.insert(id, (child.view().downgrade(), key));
    // A child seen for the first time has no frame to replay.
    held.is_none()
}

fn routed_slot(
    view: AnyElement,
    child: &Arc<dyn PanelView>,
    tab_panel: &Option<WeakEntity<TabPanel>>,
) -> Div {
    let body = div().size_full().child(view);
    let Some(tabs) = tab_panel.clone() else {
        return own_menu(body, child);
    };
    let target = child.clone();
    body.on_mouse_down(
        MouseButton::Right,
        move |event: &gpui::MouseDownEvent, window, cx| {
            TabPanel::offer_panel_menu(tabs.clone(), target.clone(), event.position, window, cx);
        },
    )
}

/// A popped-out arrangement has no tab group to raise a child's menu, so the slot raises it.
fn own_menu(body: Div, child: &Arc<dyn PanelView>) -> Div {
    let target = child.clone();
    let id = child.view().entity_id();
    let menu = body.context_menu(move |menu, window, cx| {
        let _hosted = rox_panel_api::panel::HostedMenu::enter(id);
        target.dropdown_menu(menu, window, cx)
    });

    // Keyed by the child: two cells' menus would otherwise share one element state.
    let key = gpui::ElementId::NamedInteger("hosted-menu".into(), id.as_u64());
    div()
        .size_full()
        .child(div().id(key).size_full().child(menu))
}

#[derive(Default)]
struct Hosts(HashMap<EntityId, Host>);

impl Global for Hosts {}

type Replace = Rc<dyn Fn(EntityId, Arc<dyn PanelView>, &mut App) -> bool>;

type Remove = Rc<dyn Fn(EntityId, Leaving, &mut Window, &mut App) -> bool>;

type Source = Rc<dyn Fn(&App) -> Option<(AppState, WeakEntity<Workspace>)>>;

struct Host {
    id: EntityId,
    label: SharedString,
    source: Source,
    open: Rc<dyn Fn(&mut App)>,
    replace: Replace,
    remove: Remove,
    /// Copied from the child on each host render: its own menu is built while it's leased.
    locked: bool,
}

/// How a child leaves its slot. A close is kept for Undo; a move to a pop-out isn't.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Leaving {
    Closed,
    Moved,
}

pub trait Hosting: PanelSettings + Slots {
    fn workspace(&self) -> WeakEntity<Workspace>;

    fn replace_child(
        &mut self,
        old: EntityId,
        new: Arc<dyn PanelView>,
        cx: &mut Context<Self>,
    ) -> bool;
}

pub trait Slots: Sized + 'static {
    /// The slot `old` sat in and the panel itself, or `None` when this host doesn't hold it.
    fn remove_child(
        &mut self,
        old: EntityId,
        cx: &mut Context<Self>,
    ) -> Option<(usize, Arc<dyn PanelView>)>;

    /// Puts a closed child back into the slot it left, or refuses when that slot has been filled.
    fn refill_child(
        &mut self,
        ix: usize,
        panel: Arc<dyn PanelView>,
        cx: &mut Context<Self>,
    ) -> bool;
}

/// The dock never sees a slot change, so the host bounces one off its tab group to arm the save.
pub fn layout_changed(tab_panel: &Option<WeakEntity<TabPanel>>, cx: &mut App) {
    if let Some(tabs) = tab_panel.as_ref().and_then(|tabs| tabs.upgrade()) {
        tabs.update(cx, |_, cx| cx.emit(PanelEvent::LayoutChanged));
    }
}

pub fn edit_config<C: Serialize>(
    config: &mut C,
    tab_panel: &Option<WeakEntity<TabPanel>>,
    cx: &mut App,
    edit: impl FnOnce(&mut C),
) {
    let before = serde_json::to_value(&*config).ok();
    edit(config);

    if serde_json::to_value(&*config).ok() != before {
        layout_changed(tab_panel, cx);
    }
}

fn dock_of<P: Hosting>(host: &Entity<P>, cx: &App) -> Option<WeakEntity<DockArea>> {
    let home = host.read(cx).workspace().upgrade()?;
    Some(home.read(cx).dock().downgrade())
}

/// Takes `child` out of `host`. A close is recorded so Undo puts it back in the same slot.
fn leave<P: Slots>(
    host: &Entity<P>,
    child: EntityId,
    leaving: Leaving,
    dock: Option<WeakEntity<DockArea>>,
    keep: Option<FocusHandle>,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let Some((ix, panel)) = host.update(cx, |host, cx| host.remove_child(child, cx)) else {
        return false;
    };

    forget(child, cx);
    if let Some(keep) = keep {
        keep_focus(keep, panel.focus_handle(cx), window);
    }
    panel.on_removed(window, cx);
    let Some(dock) = dock.filter(|_| leaving == Leaving::Closed) else {
        return true;
    };

    let state = panel.dump(cx);
    let weak = host.downgrade();
    let refill: crate::workspace::closed::Refill = Rc::new(move |panel, _, cx| {
        weak.upgrade()
            .is_some_and(|host| host.update(cx, |host, cx| host.refill_child(ix, panel, cx)))
    });
    crate::workspace::closed::hosted_removed(state, window.window_handle(), dock, refill, cx);
    true
}

/// A child that leaves takes the focus with it, and a pop-out's Undo key then reaches nothing.
fn keep_focus(keep: FocusHandle, gone: FocusHandle, window: &Window) {
    window.on_next_frame(move |window, cx| {
        if window.focused(cx).is_none_or(|now| now == gone) {
            window.focus(&keep);
        }
    });
}

pub fn slot_of(slots: &[Slot], id: EntityId) -> Option<usize> {
    slots.iter().position(|slot| {
        slot.as_ref()
            .is_some_and(|child| child.view().entity_id() == id)
    })
}

pub fn swap_slot(slots: &mut [Slot], old: EntityId, new: Slot) -> bool {
    let Some(ix) = slot_of(slots, old) else {
        return false;
    };

    slots[ix] = new;
    true
}

/// A slide has no empty state, so `None` drops it and pulls `active` back inside the strip.
pub fn swap_slide(
    slides: &mut Vec<Arc<dyn PanelView>>,
    active: &mut usize,
    old: EntityId,
    new: Option<Arc<dyn PanelView>>,
) -> bool {
    let Some(ix) = slides
        .iter()
        .position(|slide| slide.view().entity_id() == old)
    else {
        return false;
    };

    match new {
        Some(new) => slides[ix] = new,
        None => {
            slides.remove(ix);
            *active = (*active).min(slides.len().saturating_sub(1));
        }
    }
    true
}

pub fn take_slot(slots: &mut [Slot], old: EntityId) -> Option<(usize, Arc<dyn PanelView>)> {
    let ix = slot_of(slots, old)?;
    slots[ix].take().map(|child| (ix, child))
}

/// Only an empty slot takes a panel back: one filled since keeps what it holds.
pub fn refill_slot(slots: &mut [Slot], ix: usize, panel: Arc<dyn PanelView>) -> bool {
    match slots.get_mut(ix) {
        Some(slot @ None) => {
            *slot = Some(panel);
            true
        }
        _ => false,
    }
}

pub fn take_slide(
    slides: &mut Vec<Arc<dyn PanelView>>,
    active: &mut usize,
    old: EntityId,
) -> Option<(usize, Arc<dyn PanelView>)> {
    let ix = slides
        .iter()
        .position(|slide| slide.view().entity_id() == old)?;
    let child = slides[ix].clone();
    swap_slide(slides, active, old, None);
    Some((ix, child))
}

/// A slide goes back where it was in the strip, or at its end when the strip has shrunk past it.
pub fn refill_slide(
    slides: &mut Vec<Arc<dyn PanelView>>,
    active: &mut usize,
    ix: usize,
    panel: Arc<dyn PanelView>,
) {
    let ix = ix.min(slides.len());
    slides.insert(ix, panel);
    *active = ix;
}

pub fn report_hosted<'a, P: Hosting>(
    children: impl IntoIterator<Item = &'a Arc<dyn PanelView>>,
    label: &str,
    cx: &mut Context<P>,
) {
    let kids: Vec<(EntityId, bool)> = children
        .into_iter()
        .map(|child| (child.panel_id(cx), child.locked(cx)))
        .collect();
    if kids.is_empty() {
        return;
    }
    let me = cx.entity().entity_id();
    // A renamed host is stale too: its menu section is headed with the label.
    let stale = |hosts: &Hosts| {
        kids.iter().any(|(id, _)| {
            hosts
                .0
                .get(id)
                .is_none_or(|h| h.id != me || h.label.as_str() != label)
        })
    };
    if !cx.try_global::<Hosts>().is_none_or(stale) {
        note_locks(&kids, cx);
        return;
    }

    let weak = cx.entity().downgrade();
    let open: Rc<dyn Fn(&mut App)> = Rc::new(move |cx| {
        if let Some(host) = weak.upgrade() {
            rox_panel_api::panel_settings::open(host, cx);
        }
    });
    let weak = cx.entity().downgrade();
    let replace: Replace = Rc::new(move |old, new, cx| {
        weak.upgrade()
            .is_some_and(|host| host.update(cx, |host, cx| host.replace_child(old, new, cx)))
    });
    let weak = cx.entity().downgrade();
    let remove: Remove = Rc::new(move |old, leaving, window, cx| {
        let Some(host) = weak.upgrade() else {
            return false;
        };
        let dock = dock_of(&host, cx);
        let keep = host.read(cx).focus_handle(cx);
        leave(&host, old, leaving, dock, Some(keep), window, cx)
    });

    let weak = cx.entity().downgrade();
    let source: Source = Rc::new(move |cx| {
        let host = weak.upgrade()?;
        let host = host.read(cx);
        Some((host.state(), host.workspace()))
    });

    let label = SharedString::from(label.to_string());
    let hosts = cx.default_global::<Hosts>();
    for (id, locked) in kids {
        hosts.0.insert(
            id,
            Host {
                id: me,
                label: label.clone(),
                source: source.clone(),
                open: open.clone(),
                replace: replace.clone(),
                remove: remove.clone(),
                locked,
            },
        );
    }
}

fn note_locks(kids: &[(EntityId, bool)], cx: &mut App) {
    let changed = |hosts: &Hosts| {
        kids.iter()
            .any(|(id, locked)| hosts.0.get(id).is_some_and(|host| host.locked != *locked))
    };
    if !cx.try_global::<Hosts>().is_some_and(changed) {
        return;
    }

    let hosts = cx.global_mut::<Hosts>();
    for (id, locked) in kids {
        if let Some(host) = hosts.0.get_mut(id) {
            host.locked = *locked;
        }
    }
}

/// A locked child keeps its slot, so its own menu offers no way out of it.
fn movable_host(child: EntityId, cx: &App) -> Option<(SharedString, EntityId, Source)> {
    let host = cx.try_global::<Hosts>()?.0.get(&child)?;
    (!host.locked).then(|| (host.label.clone(), host.id, host.source.clone()))
}

pub fn hosts(child: EntityId, cx: &App) -> bool {
    cx.try_global::<Hosts>()
        .is_some_and(|hosts| hosts.0.contains_key(&child))
}

/// How many arrangements hold `id`, counted up to the dock or canvas grid it sits in.
pub fn level(id: EntityId, cx: &App) -> usize {
    let Some(hosts) = cx.try_global::<Hosts>() else {
        return 0;
    };

    let mut at = id;
    let mut level = 0;
    // Bounded, so a stale entry pointing back down can't spin.
    while let Some(host) = hosts.0.get(&at)
        && level < 64
    {
        level += 1;
        at = host.id;
    }
    level
}

/// Whether `id` is `host` or sits in it, however deep. Read off the reports, so a menu can ask with
/// its panel mid-update.
pub fn sits_in(id: EntityId, host: EntityId, cx: &App) -> bool {
    let hosts = cx.try_global::<Hosts>();
    std::iter::successors(Some(id), |at| Some(hosts?.0.get(at)?.id))
        .take(64)
        .any(|at| at == host)
}

fn forget(child: EntityId, cx: &mut App) {
    if let Some(hosts) = cx.try_global::<Hosts>()
        && hosts.0.contains_key(&child)
    {
        cx.global_mut::<Hosts>().0.remove(&child);
    }
}

pub fn replace_hosted(child: EntityId, new: Arc<dyn PanelView>, cx: &mut App) -> bool {
    let replace = cx
        .try_global::<Hosts>()
        .and_then(|hosts| hosts.0.get(&child))
        .map(|host| host.replace.clone());

    let replaced = replace.is_some_and(|replace| replace(child, new, cx));
    if replaced {
        forget(child, cx);
    }
    replaced
}

/// Swaps `old` for `new` in its slot or at its tab, and keeps `old` so Undo swaps it back.
pub fn replace_in_place(
    old: &Arc<dyn PanelView>,
    new: Arc<dyn PanelView>,
    tab_panel: Option<&WeakEntity<TabPanel>>,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let (id, by) = (old.view().entity_id(), new.view().entity_id());
    let handle = window.window_handle();

    let swapped = if hosts(id, cx) {
        let state = old.dump(cx);
        let dock = movable_host(id, cx)
            .and_then(|(_, _, source)| source(cx))
            .and_then(|(_, workspace)| workspace.upgrade())
            .map(|workspace| workspace.read(cx).dock().downgrade())
            .unwrap_or_else(WeakEntity::new_invalid);
        if !replace_hosted(id, new, cx) {
            return false;
        }
        Swapped::Hosted(state, dock)
    } else {
        let Some(tabs) = tab_panel.and_then(|tabs| tabs.upgrade()) else {
            return false;
        };
        let weak = tabs.downgrade();
        let Some(closed) = tabs.update(cx, |tabs, cx| tabs.replace_panel(id, new, window, cx))
        else {
            return false;
        };
        Swapped::Tab(weak, closed)
    };

    crate::workspace::closed::replaced(by, handle, swapped, cx);
    true
}

pub fn remove_hosted(child: EntityId, leaving: Leaving, window: &mut Window, cx: &mut App) -> bool {
    let remove = cx
        .try_global::<Hosts>()
        .and_then(|hosts| hosts.0.get(&child))
        .map(|host| host.remove.clone());

    remove.is_some_and(|remove| remove(child, leaving, window, cx))
}

pub fn close_hosted(child: EntityId, window: &mut Window, cx: &mut App) -> bool {
    remove_hosted(child, Leaving::Closed, window, cx)
}

/// [`close_hosted`] for a host closing its own child from inside its own update: the close reads
/// and updates the host, so it runs once that update has ended. `unhosted` runs instead when
/// nothing hosts `child` by then.
pub fn close_hosted_later(
    child: EntityId,
    window: &mut Window,
    cx: &mut App,
    unhosted: impl FnOnce(&mut Window, &mut App) + 'static,
) {
    window.defer(cx, move |window, cx| {
        if !close_hosted(child, window, cx) {
            unhosted(window, cx);
        }
    });
}

pub fn release_hosted(child: EntityId, window: &mut Window, cx: &mut App) -> bool {
    remove_hosted(child, Leaving::Moved, window, cx)
}

/// The host's section of a hosted panel's menu. Built while the hosted panel is leased for its
/// own menu, so nothing here may read it.
pub fn host_items(
    menu: PopupMenu,
    child: EntityId,
    _window: &mut Window,
    cx: &mut App,
) -> PopupMenu {
    let Some(host) = cx
        .try_global::<Hosts>()
        .and_then(|hosts| hosts.0.get(&child))
    else {
        return menu;
    };
    let label = host.label.clone();
    host_rows(menu.separator().label(label), child, cx)
}

fn host_rows(menu: PopupMenu, child: EntityId, cx: &App) -> PopupMenu {
    let Some(host) = cx
        .try_global::<Hosts>()
        .and_then(|hosts| hosts.0.get(&child))
    else {
        return menu;
    };
    let (label, open, locked) = (host.label.clone(), host.open.clone(), host.locked);

    let menu = menu.item(
        PopupMenuItem::new(rox_i18n::t!(
            "composite-host-settings",
            host = label.to_string()
        ))
        .icon(Icon::default().path(icons::LAYOUT_DASHBOARD))
        .on_click(move |_, _, cx| open(cx)),
    );
    if !settings::design_mode() || locked {
        return menu;
    }

    menu.item(
        PopupMenuItem::new(rox_i18n::t!(
            "composite-remove-from",
            host = label.to_string()
        ))
        .icon(Icon::default().path(icons::CLOSE))
        .on_click(move |_, window, cx| {
            close_hosted(child, window, cx);
        }),
    )
}

/// The host's rows of a hosted panel's menu under one row named for the host, or the menu as it
/// was when nothing hosts `child`.
pub fn host_submenu(
    menu: PopupMenu,
    child: EntityId,
    window: &mut Window,
    cx: &mut App,
) -> PopupMenu {
    let Some(label) = cx
        .try_global::<Hosts>()
        .and_then(|hosts| hosts.0.get(&child))
        .map(|host| host.label.clone())
    else {
        return menu;
    };

    let rows = PopupMenu::build(window, cx, move |menu, _, cx| host_rows(menu, child, cx));
    menu.item(
        PopupMenuItem::submenu(label, rows).icon(Icon::default().path(icons::LAYOUT_DASHBOARD)),
    )
}

/// Replace in a panel's own section: swaps the panel for a pick, in its slot or at its tab.
/// Built while the panel is leased for its own menu, so nothing here may read it.
pub fn replace_item(
    menu: PopupMenu,
    panel: Arc<dyn PanelView>,
    locked: bool,
    tab_panel: Option<WeakEntity<TabPanel>>,
    window: &mut Window,
    cx: &mut App,
) -> PopupMenu {
    let label = rox_i18n::t!("composite-replace");
    replace_item_as(menu, label, panel, locked, tab_panel, window, cx)
}

/// [`replace_item`] under a row named for where it sits.
pub fn replace_item_as(
    menu: PopupMenu,
    label: SharedString,
    panel: Arc<dyn PanelView>,
    locked: bool,
    tab_panel: Option<WeakEntity<TabPanel>>,
    window: &mut Window,
    cx: &mut App,
) -> PopupMenu {
    if locked {
        return menu;
    }

    let id = panel.view().entity_id();
    let hosted = hosts(id, cx);
    let found = if hosted {
        movable_host(id, cx).and_then(|(_, _, source)| source(cx))
    } else {
        // A lone pop-out has no tab group, so there's no place to swap into.
        tab_panel.as_ref().and_then(|_| {
            let workspace = crate::workspace::workspace_for_window(window, cx)?;
            let state = workspace.upgrade()?.read(cx).app_state().clone();
            Some((state, workspace))
        })
    };
    let Some((state, workspace)) = found else {
        return menu;
    };

    let old = panel.clone();
    let swap = move |new: Arc<dyn PanelView>, window: &mut Window, cx: &mut App| {
        replace_in_place(&old, new, tab_panel.as_ref(), window, cx);
    };
    let on_pick = move |new: Arc<dyn PanelView>, window: &mut Window, cx: &mut App| {
        let held = held_count(&panel, cx);
        if held == 0 {
            swap(new, window, cx);
            return;
        }

        let handle = window.window_handle();
        let swap = swap.clone();
        let name = panel
            .tab_name(cx)
            .unwrap_or_else(|| rox_panel_kit::display_name(panel.panel_name(cx)).into());
        rox_panel_api::openers::confirm(
            rox_panel_api::openers::Confirm {
                title: rox_i18n::t!("composite-replace-title", panel = name.to_string()),
                body: rox_i18n::t!("composite-replace-body", count = held),
                yes: rox_i18n::t!("composite-replace"),
                // Deferred: the confirm runs inside its own window's update.
                run: Box::new(move |cx| {
                    cx.defer(move |cx| {
                        let _ = handle.update(cx, |_, window, cx| swap(new, window, cx));
                    });
                }),
            },
            cx,
        );
    };

    let level = level(id, cx);
    let picker = PopupMenu::build(window, cx, move |menu, window, cx| {
        pick_items_at(
            menu,
            state.clone(),
            workspace.clone(),
            level,
            window,
            cx,
            on_pick.clone(),
        )
    });
    menu.item(PopupMenuItem::submenu(label, picker).icon(Icon::default().path(icons::REFRESH_CW)))
}

/// Every panel inside `panel`, down through its arrangements and a canvas's grids.
fn held_count(panel: &Arc<dyn PanelView>, cx: &App) -> usize {
    fn under(node: &Arc<dyn PanelView>, cx: &App) -> usize {
        let view = node.view();
        if let Ok(stack) = view.clone().downcast::<rox_dock::StackPanel>() {
            return stack
                .read(cx)
                .panels()
                .iter()
                .map(|child| under(child, cx))
                .sum();
        }
        if let Ok(tabs) = view.downcast::<TabPanel>() {
            return tabs
                .read(cx)
                .panels()
                .iter()
                .map(|child| under(child, cx))
                .sum();
        }
        1 + held_count(node, cx)
    }

    let in_slots: usize = hosted_children(panel, cx)
        .into_iter()
        .flatten()
        .flatten()
        .map(|child| 1 + held_count(&child, cx))
        .sum();
    let on_grids: usize = hosted_docks(panel, cx)
        .into_iter()
        .flatten()
        .map(|(_, dock)| under(&dock.read(cx).items().view(), cx))
        .sum();
    in_slots + on_grids
}

pub fn dump_slots(slots: &[Slot], cx: &App) -> Vec<PanelState> {
    slots
        .iter()
        .map(|slot| match slot {
            Some(child) => child.dump(cx),
            None => PanelState::default(),
        })
        .collect()
}

pub fn restore_slots(
    dock_area: &WeakEntity<DockArea>,
    state: &PanelState,
    window: &mut Window,
    cx: &mut App,
) -> Vec<Slot> {
    let level = RESTORING.get() + 1;
    state
        .children
        .iter()
        .map(|child| {
            if child.panel_name.is_empty() {
                return None;
            }
            if arranges(&child.panel_name) && !nests_at(level) {
                log::warn!(
                    "composite: {} nests past {MAX_NESTING} arrangements, keeping it as saved",
                    child.panel_name
                );
                let kept: Arc<dyn PanelView> = Arc::new(cx.new(|cx| Kept::new(child.clone(), cx)));
                return Some(kept);
            }

            let _nesting = Nesting::enter(level);
            let view = PanelRegistry::build_panel(
                &child.panel_name,
                dock_area.clone(),
                child,
                &child.info,
                window,
                cx,
            );
            Some(Arc::from(view))
        })
        .collect()
}

pub(crate) fn kind_label(kind: &str) -> String {
    match catalog::def_for(kind) {
        Some(def) => rox_i18n::t!(def.label).to_string(),
        None => rox_panel_kit::display_name(kind),
    }
}

/// An arrangement past [`MAX_NESTING`]: shown as a note, saved back exactly as it was read.
pub struct Kept {
    saved: PanelState,
    kind: &'static str,
    focus: FocusHandle,
}

impl Kept {
    fn new(saved: PanelState, cx: &mut Context<Self>) -> Self {
        let kind = ARRANGEMENTS
            .iter()
            .copied()
            .find(|name| *name == saved.panel_name)
            .unwrap_or("group");
        Kept {
            saved,
            kind,
            focus: cx.focus_handle(),
        }
    }
}

impl EventEmitter<PanelEvent> for Kept {}

impl Focusable for Kept {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for Kept {
    fn panel_name(&self) -> &'static str {
        self.kind
    }

    fn dump(&self, _cx: &App) -> PanelState {
        self.saved.clone()
    }
}

impl Render for Kept {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(tokens::SPACE_SM)
            .p(tokens::SPACE_MD)
            .text_sm()
            .text_color(palette::text_muted())
            .child(
                svg()
                    .path(icons::SQUARE_DASHED)
                    .size(px(28.))
                    .text_color(palette::text_faint()),
            )
            .child(rox_i18n::t!(
                "composite-kept",
                panel = kind_label(self.kind),
                limit = MAX_NESTING
            ))
    }
}

/// Tells the dock what each arrangement holds and how it brings one up, so a search by name
/// reaches inside them.
pub fn init(cx: &mut App) {
    rox_dock::on_arranged(cx, held_in, reveal);
}

fn held_in(panel: &Arc<dyn PanelView>, cx: &App) -> Vec<Arc<dyn PanelView>> {
    hosted_children(panel, cx)
        .into_iter()
        .flatten()
        .flatten()
        .collect()
}

/// A Group and an Overlay draw every child, so only the arrangements that hide some move.
pub(crate) fn reveal(
    host: &Arc<dyn PanelView>,
    child: &Arc<dyn PanelView>,
    window: &mut Window,
    cx: &mut App,
) {
    let id = child.view().entity_id();
    let view = host.view();
    if let Ok(navigation) = view
        .clone()
        .downcast::<crate::panels::navigation::NavigationPanel>()
    {
        navigation.update(cx, |navigation, cx| navigation.reveal(id, window, cx));
        return;
    }
    if let Ok(slide) = view.clone().downcast::<crate::panels::slide::SlidePanel>() {
        slide.update(cx, |slide, cx| slide.reveal(id, window, cx));
        return;
    }
    if let Ok(popover) = view
        .clone()
        .downcast::<crate::panels::popover::PopoverPanel>()
    {
        popover.update(cx, |popover, cx| popover.reveal(id, window, cx));
        return;
    }
    if let Ok(drawer) = view.downcast::<crate::panels::drawer::DrawerPanel>() {
        drawer.update(cx, |drawer, cx| drawer.reveal(id, window, cx));
    }
}

/// Whether `panel` is `id` or holds it, however deep in arrangements and canvas grids.
pub(crate) fn holds(panel: &Arc<dyn PanelView>, id: EntityId, cx: &App) -> bool {
    fn under(node: &Arc<dyn PanelView>, id: EntityId, cx: &App) -> bool {
        let view = node.view();
        if let Ok(stack) = view.clone().downcast::<rox_dock::StackPanel>() {
            return stack
                .read(cx)
                .panels()
                .iter()
                .any(|child| under(child, id, cx));
        }

        match view.downcast::<TabPanel>() {
            Ok(tabs) => tabs
                .read(cx)
                .panels()
                .iter()
                .any(|panel| holds(panel, id, cx)),

            Err(_) => holds(node, id, cx),
        }
    }

    panel.view().entity_id() == id
        || hosted_children(panel, cx)
            .into_iter()
            .flatten()
            .flatten()
            .any(|child| holds(&child, id, cx))
        || hosted_docks(panel, cx)
            .into_iter()
            .flatten()
            .any(|(_, dock)| under(&dock.read(cx).items().view(), id, cx))
}

/// Whether `child` is the one `host` has up, or None for an arrangement that draws it always.
pub(crate) fn shows(
    host: &Arc<dyn PanelView>,
    child: &Arc<dyn PanelView>,
    cx: &App,
) -> Option<bool> {
    let id = child.view().entity_id();
    let view = host.view();
    if let Ok(navigation) = view
        .clone()
        .downcast::<crate::panels::navigation::NavigationPanel>()
    {
        return navigation.read(cx).shows(id);
    }
    if let Ok(slide) = view.clone().downcast::<crate::panels::slide::SlidePanel>() {
        return slide.read(cx).shows(id);
    }
    if let Ok(popover) = view
        .clone()
        .downcast::<crate::panels::popover::PopoverPanel>()
    {
        return popover.read(cx).shows(id);
    }
    if let Ok(drawer) = view.downcast::<crate::panels::drawer::DrawerPanel>() {
        return drawer.read(cx).shows(id);
    }
    None
}

pub fn hosted_children(panel: &Arc<dyn PanelView>, cx: &App) -> Option<Vec<Slot>> {
    let view = panel.view();
    if let Ok(group) = view.clone().downcast::<crate::panels::group::GroupPanel>() {
        return Some(group.read(cx).slots().to_vec());
    }
    if let Ok(overlay) = view
        .clone()
        .downcast::<crate::panels::overlay::OverlayPanel>()
    {
        return Some(overlay.read(cx).slots().to_vec());
    }
    if let Ok(drawer) = view
        .clone()
        .downcast::<crate::panels::drawer::DrawerPanel>()
    {
        return Some(drawer.read(cx).slots().to_vec());
    }
    if let Ok(popover) = view
        .clone()
        .downcast::<crate::panels::popover::PopoverPanel>()
    {
        return Some(popover.read(cx).slots().to_vec());
    }
    if let Ok(slide) = view.clone().downcast::<crate::panels::slide::SlidePanel>() {
        return Some(slide.read(cx).slides().iter().cloned().map(Some).collect());
    }
    if let Ok(navigation) = view.downcast::<crate::panels::navigation::NavigationPanel>() {
        return Some(navigation.read(cx).children());
    }
    None
}

/// How tall `panel` is with everything in it in sight, for one that has a height of its own.
pub fn natural_height(panel: &Arc<dyn PanelView>, cx: &App) -> Option<Pixels> {
    let controls = panel
        .view()
        .downcast::<crate::panels::controls::ControlsPanel>()
        .ok()?;
    controls.read(cx).natural_height()
}

/// How many arrangements deep `panel` goes, itself included.
pub fn depth(panel: &Arc<dyn PanelView>, cx: &App) -> usize {
    if !arranges(panel.panel_name(cx)) {
        return 0;
    }

    let inner = hosted_children(panel, cx)
        .into_iter()
        .flatten()
        .flatten()
        .map(|child| depth(&child, cx))
        .max();
    1 + inner.unwrap_or(0)
}

pub fn hosted_docks(
    panel: &Arc<dyn PanelView>,
    cx: &App,
) -> Option<Vec<(String, Entity<DockArea>)>> {
    let canvas = panel
        .view()
        .downcast::<crate::panels::canvas::CanvasPanel>()
        .ok()?;
    let canvas = canvas.read(cx);

    Some(
        canvas
            .grid_names()
            .into_iter()
            .zip(canvas.grids())
            .collect(),
    )
}

pub fn pick_items(
    menu: PopupMenu,
    state: AppState,
    workspace: WeakEntity<Workspace>,
    host: EntityId,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
    on_pick: impl Fn(Arc<dyn PanelView>, &mut Window, &mut App) + Clone + 'static,
) -> PopupMenu {
    let level = level(host, cx) + 1;
    pick_items_at(menu, state, workspace, level, window, cx, on_pick)
}

/// The picks for a panel that sits `level` arrangements deep.
pub fn pick_items_at(
    mut menu: PopupMenu,
    state: AppState,
    workspace: WeakEntity<Workspace>,
    level: usize,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
    on_pick: impl Fn(Arc<dyn PanelView>, &mut Window, &mut App) + Clone + 'static,
) -> PopupMenu {
    let dock = workspace.upgrade().map(|ws| ws.read(cx).dock().downgrade());
    menu = built_in_items(menu, state, workspace, level, window, cx, on_pick.clone());

    if let Some(dock) = dock {
        menu = crate::panel_presets::add_ons_and_saved(menu, dock, level, window, cx, on_pick);
    }
    menu
}

/// A picker's Built-in Panels section, heading and all.
pub fn built_in_items(
    mut menu: PopupMenu,
    state: AppState,
    workspace: WeakEntity<Workspace>,
    level: usize,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
    on_pick: impl Fn(Arc<dyn PanelView>, &mut Window, &mut App) + Clone + 'static,
) -> PopupMenu {
    menu = crate::panel_presets::built_in_heading(menu);
    for section in catalog::menu_sections() {
        let disabled = catalog::is_arrangement(section) && !nests_at(level);
        match section.group {
            None => {
                for def in section.panels {
                    menu = pick_item(
                        menu,
                        def,
                        state.clone(),
                        workspace.clone(),
                        disabled,
                        on_pick.clone(),
                    );
                }
            }
            Some((label, icon)) => {
                let state = state.clone();
                let workspace = workspace.clone();
                let on_pick = on_pick.clone();
                menu = menu.submenu_with_icon(
                    Some(Icon::default().path(icon)),
                    rox_i18n::t!(label),
                    window,
                    cx,
                    move |mut menu, _, _| {
                        for def in section.panels {
                            menu = pick_item(
                                menu,
                                def,
                                state.clone(),
                                workspace.clone(),
                                disabled,
                                on_pick.clone(),
                            );
                        }
                        if disabled {
                            menu = too_deep_note(menu);
                        }
                        menu
                    },
                );
            }
        }
    }
    menu
}

pub fn too_deep_note(menu: PopupMenu) -> PopupMenu {
    menu.separator()
        .label(rox_i18n::t!("composite-nesting-limit", limit = MAX_NESTING))
}

fn pick_item(
    menu: PopupMenu,
    def: &'static PanelDef,
    state: AppState,
    workspace: WeakEntity<Workspace>,
    disabled: bool,
    on_pick: impl Fn(Arc<dyn PanelView>, &mut Window, &mut App) + Clone + 'static,
) -> PopupMenu {
    let item = PopupMenuItem::new(rox_i18n::t!(def.label)).icon(Icon::default().path(def.icon));
    if disabled {
        return menu.item(item.disabled(true));
    }
    menu.item(item.on_click(move |_, window, cx| {
        let panel = (def.build)(&state, workspace.clone(), window, cx);
        on_pick(panel, window, cx);
    }))
}

pub fn empty_slot(
    id: impl Into<gpui::ElementId>,
    state: AppState,
    workspace: WeakEntity<Workspace>,
    host: EntityId,
    on_pick: impl Fn(Arc<dyn PanelView>, &mut Window, &mut App) + Clone + 'static,
) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(tokens::SPACE_SM)
        .child(
            svg()
                .path(icons::SQUARE_DASHED)
                .size(px(28.))
                .text_color(palette::text_faint()),
        )
        .when(settings::design_mode(), |this| {
            this.child(
                Button::new(id)
                    .icon(Icon::default().path(icons::PLUS))
                    .label(rox_i18n::t!("composite-add-panel"))
                    .small()
                    .outline()
                    .dropdown_menu(move |menu, window, cx| {
                        pick_items(
                            menu,
                            state.clone(),
                            workspace.clone(),
                            host,
                            window,
                            cx,
                            on_pick.clone(),
                        )
                    }),
            )
        })
}

/// Nested arrangements drop their floating controls a row per level, so an outer one's never
/// covers an inner one's in the same corner.
pub(crate) fn nest_offset(level: usize) -> Pixels {
    tokens::SPACE_XS + px(28.) * level as f32
}

pub fn corner_controls(level: usize) -> Div {
    div()
        .absolute()
        .top(nest_offset(level))
        .right(tokens::SPACE_XS)
        .flex()
        .flex_row()
        .gap(tokens::SPACE_XS)
        .opacity(0.4)
        .hover(|style| style.opacity(1.))
}

pub fn parent_controls(level: usize) -> Div {
    div()
        .absolute()
        .top(nest_offset(level))
        .left(tokens::SPACE_XS)
        .opacity(0.4)
        .hover(|style| style.opacity(1.))
}

pub fn parent_button<P: Panel>(
    tooltip: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut Context<P>,
) -> impl IntoElement {
    let weak = cx.entity().downgrade();
    let tip = SharedString::from(format!("composite-parent-tip-{}", cx.entity_id()));
    let button = Button::new("composite-parent")
        .icon(Icon::default().path(icons::LAYOUT_DASHBOARD))
        .small()
        .ghost()
        .dropdown_menu(move |menu, window, cx| {
            let Some(this) = weak.upgrade() else {
                return menu;
            };
            let id = this.entity_id();
            let _hosted = hosts(id, cx).then(|| rox_panel_api::panel::HostedMenu::enter(id));
            this.update(cx, |this, cx| this.dropdown_menu(menu, window, cx))
        });
    rox_panel_kit::menu_tip(tip, tooltip, button, window, cx)
}

pub(crate) fn child_name(child: &Arc<dyn PanelView>, cx: &App) -> String {
    match child.tab_name(cx) {
        Some(name) => name.to_string(),
        None => kind_label(child.panel_name(cx)),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn slot_button<P: Hosting>(
    id: (&'static str, usize),
    child: Arc<dyn PanelView>,
    role: Option<&'static str>,
    state: AppState,
    workspace: WeakEntity<Workspace>,
    replace: impl Fn(&mut P, Arc<dyn PanelView>, &mut Context<P>) + Clone + 'static,
    extend: impl Fn(PopupMenu, WeakEntity<P>) -> PopupMenu + Clone + 'static,
    window: &mut Window,
    cx: &mut Context<P>,
) -> impl IntoElement {
    let weak = cx.entity().downgrade();
    let tip = SharedString::from(format!("{}-tip-{}-{}", id.0, id.1, cx.entity_id()));
    let name = child_name(&child, cx);
    let label: SharedString = match role {
        Some(role) => rox_i18n::t!(role, panel = name).to_string().into(),
        None => name.into(),
    };
    let icon = catalog::def_for(child.panel_name(cx)).map_or(icons::MENU, |def| def.icon);
    let button = Button::new(id)
        .icon(Icon::default().path(icon))
        .small()
        .ghost()
        .dropdown_menu({
            let label = label.clone();
            move |menu, window, cx| {
                let menu = extend(menu.label(label.clone()), weak.clone());
                let pick_weak = weak.clone();
                let replace = replace.clone();
                let locked = child.locked(cx);
                let host = weak.entity_id();
                let submenu = PopupMenu::build(window, cx, {
                    let state = state.clone();
                    let workspace = workspace.clone();
                    move |menu, window, cx| {
                        pick_items(
                            menu,
                            state,
                            workspace,
                            host,
                            window,
                            cx,
                            move |panel, _, cx| {
                                if let Some(this) = pick_weak.upgrade() {
                                    this.update(cx, |this, cx| replace(this, panel, cx));
                                }
                            },
                        )
                    }
                });
                let settings_child = child.clone();
                let removed = child.view().entity_id();
                let remove_weak = weak.clone();
                let menu = if locked {
                    menu
                } else {
                    menu.item(
                        PopupMenuItem::submenu(rox_i18n::t!("composite-replace"), submenu)
                            .icon(Icon::default().path(icons::REFRESH_CW)),
                    )
                };
                let menu = menu.item(
                    PopupMenuItem::new(rox_i18n::t!("panel-settings"))
                        .icon(Icon::default().path(icons::SETTINGS))
                        .on_click(move |_, _, cx| {
                            panel_settings::open_for_view(&settings_child, cx);
                        }),
                );
                if locked {
                    return menu;
                }
                menu.item(
                    PopupMenuItem::new(rox_i18n::t!("composite-remove"))
                        .icon(Icon::default().path(icons::CLOSE))
                        .on_click(move |_, window, cx| {
                            if let Some(this) = remove_weak.upgrade() {
                                let dock = dock_of(&this, cx);
                                let keep = this.read(cx).focus_handle(cx);
                                leave(
                                    &this,
                                    removed,
                                    Leaving::Closed,
                                    dock,
                                    Some(keep),
                                    window,
                                    cx,
                                );
                            }
                        }),
                )
            }
        });
    rox_panel_kit::menu_tip(tip, label, button, window, cx)
}

#[derive(Clone, Default)]
pub struct DividerState {
    bounds: Arc<Mutex<Option<Bounds<Pixels>>>>,
    dragging: Arc<AtomicBool>,
}

impl DividerState {
    pub fn set_bounds(&self, bounds: Bounds<Pixels>) {
        *self.bounds.lock().unwrap() = Some(bounds);
    }

    pub fn begin(&self) {
        self.dragging.store(true, Ordering::Relaxed);
    }

    pub fn end(&self) {
        self.dragging.store(false, Ordering::Relaxed);
    }

    pub fn is_dragging(&self) -> bool {
        self.dragging.load(Ordering::Relaxed)
    }

    fn fraction(&self, position: Point<Pixels>, axis: Axis) -> Option<f32> {
        let bounds = (*self.bounds.lock().unwrap())?;
        let extent = f32::from(bounds.size.along(axis));
        if extent <= 0.0 {
            return None;
        }
        let offset = f32::from(position.along(axis) - bounds.origin.along(axis));
        Some((offset / extent).clamp(0.0, 1.0))
    }
}

/// `settle` runs once when the drag ends: arming the save from `apply` would save on every pixel.
pub fn divider_on_paint(
    divider: &DividerState,
    axis: Axis,
    window: &mut Window,
    apply: impl Fn(f32, &mut App) + 'static,
    settle: impl Fn(&mut App) + 'static,
) {
    if !divider.is_dragging() {
        return;
    }
    let settle = Rc::new(settle);
    window.on_mouse_event({
        let divider = divider.clone();
        let settle = settle.clone();
        move |event: &MouseMoveEvent, phase, _, cx| {
            if !phase.bubble() || !divider.is_dragging() {
                return;
            }
            // A release outside the window never arrives; a buttonless move ends the drag.
            if event.pressed_button != Some(MouseButton::Left) {
                divider.end();
                settle(cx);
                return;
            }
            if let Some(fraction) = divider.fraction(event.position, axis) {
                apply(fraction, cx);
            }
        }
    });
    window.on_mouse_event({
        let divider = divider.clone();
        move |_: &MouseUpEvent, phase, _, cx| {
            if phase.bubble() && divider.is_dragging() {
                divider.end();
                settle(cx);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TestAppContext, VisualTestContext};
    use rox_dock::{DockEvent, DockItem, PanelInfo, register_panel};
    use serde_json::{Value, json};
    use std::cell::RefCell;

    struct Fake {
        name: &'static str,
        info: PanelInfo,
        slots: Vec<Slot>,
        focus: FocusHandle,
    }

    impl EventEmitter<PanelEvent> for Fake {}

    impl Focusable for Fake {
        fn focus_handle(&self, _cx: &App) -> FocusHandle {
            self.focus.clone()
        }
    }

    impl Panel for Fake {
        fn panel_name(&self) -> &'static str {
            self.name
        }

        fn dump(&self, cx: &App) -> PanelState {
            PanelState {
                panel_name: self.name.to_string(),
                children: dump_slots(&self.slots, cx),
                info: self.info.clone(),
            }
        }
    }

    impl Render for Fake {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    fn leaf(name: &'static str, cx: &mut App) -> Arc<dyn PanelView> {
        Arc::new(cx.new(|cx| Fake {
            name,
            info: PanelInfo::Panel(Value::Null),
            slots: Vec::new(),
            focus: cx.focus_handle(),
        }))
    }

    /// The five arrangements, each restoring its slots through the real `restore_slots`. Every
    /// other name falls through to the registry's InvalidPanel, which saves back what it read.
    fn window(cx: &mut TestAppContext) -> &mut VisualTestContext {
        let cx = cx.add_empty_window();
        cx.update(|_, cx| {
            for name in KINDS {
                register_panel(cx, name, move |dock, state, info, window, cx| {
                    let slots = restore_slots(&dock, state, window, cx);
                    Box::new(cx.new(|cx| Fake {
                        name,
                        info: info.clone(),
                        slots,
                        focus: cx.focus_handle(),
                    }))
                });
            }
        });
        cx
    }

    fn build(dump: &Value, window: &mut Window, cx: &mut App) -> Arc<dyn PanelView> {
        let state: PanelState = serde_json::from_value(dump.clone()).expect("a panel dump");
        Arc::from(PanelRegistry::build_panel(
            &state.panel_name,
            WeakEntity::new_invalid(),
            &state,
            &state.info,
            window,
            cx,
        ))
    }

    fn dumped(panel: &Arc<dyn PanelView>, cx: &App) -> Value {
        serde_json::to_value(panel.dump(cx)).expect("a dump serializes")
    }

    fn node(name: &str, children: Vec<Value>) -> Value {
        json!({ "panel_name": name, "children": children, "info": { "panel": { "title": name } } })
    }

    fn slots_of(panel: &Arc<dyn PanelView>, cx: &App) -> Vec<Slot> {
        let fake = panel.view().downcast::<Fake>().expect("built, not kept");
        fake.read(cx).slots.clone()
    }

    fn kept(slot: &Slot) -> bool {
        slot.as_ref()
            .is_some_and(|panel| panel.view().downcast::<Kept>().is_ok())
    }

    const KINDS: [&str; 6] = [
        "drawer",
        "group",
        "overlay",
        "popover",
        "slide",
        "navigation",
    ];

    #[gpui::test]
    fn every_pair_of_arrangements_nests_and_round_trips(cx: &mut TestAppContext) {
        let cx = window(cx);
        for outer in KINDS {
            for inner in KINDS.into_iter().chain(["canvas"]) {
                let dump = node(
                    outer,
                    vec![
                        node("volume", vec![]),
                        node(inner, vec![node("queue", vec![]), node("library", vec![])]),
                    ],
                );
                cx.update(|window, cx| {
                    let panel = build(&dump, window, cx);
                    let slots = slots_of(&panel, cx);
                    assert!(!kept(&slots[1]), "{inner} in {outer} builds");
                    assert_eq!(dumped(&panel, cx), dump, "{inner} in {outer}");
                });
            }
        }
    }

    #[gpui::test]
    fn a_saved_layout_past_the_cap_is_kept_as_saved(cx: &mut TestAppContext) {
        let cx = window(cx);
        let deep = (0..MAX_NESTING + 2).fold(node("volume", vec![]), |inner, ix| {
            node(KINDS[ix % KINDS.len()], vec![inner])
        });

        cx.update(|window, cx| {
            let top = build(&deep, window, cx);
            let mut at = top.clone();
            for level in 1..MAX_NESTING {
                let slot = slots_of(&at, cx)[0].clone();
                assert!(!kept(&slot), "level {level} builds");
                at = slot.expect("filled");
            }

            let past = slots_of(&at, cx)[0].clone();
            assert!(kept(&past), "level {MAX_NESTING} is kept, not built");
            assert_eq!(
                dumped(&top, cx),
                deep,
                "and the whole tree saves back unchanged"
            );
        });
    }

    #[gpui::test]
    fn a_canvas_past_the_cap_is_kept_too(cx: &mut TestAppContext) {
        let cx = window(cx);
        let deep = (0..MAX_NESTING).fold(node("canvas", vec![]), |inner, _| {
            node("drawer", vec![inner])
        });

        cx.update(|window, cx| {
            let top = build(&deep, window, cx);
            let mut at = top.clone();
            for _ in 1..MAX_NESTING {
                at = slots_of(&at, cx)[0].clone().expect("filled");
            }
            assert!(kept(&slots_of(&at, cx)[0]));
            assert_eq!(dumped(&top, cx), deep);
        });
    }

    #[gpui::test]
    fn a_preset_deepens_from_the_slot_it_lands_in(cx: &mut TestAppContext) {
        let cx = window(cx);
        let preset = node("group", vec![node("drawer", vec![node("volume", vec![])])]);

        cx.update(|window, cx| {
            let at_top = build(&preset, window, cx);
            assert!(!kept(&slots_of(&at_top, cx)[0]));

            let _nesting = Nesting::enter(MAX_NESTING - 1);
            let deep = build(&preset, window, cx);
            assert!(
                kept(&slots_of(&deep, cx)[0]),
                "its drawer would sit past the cap"
            );
            assert_eq!(dumped(&deep, cx), preset);
        });

        let saved = |panel: &Value| rox_core::settings::PanelPreset {
            name: "Split".into(),
            panel: panel.clone(),
        };
        let arrangement = saved(&preset);
        let plain = saved(&node("volume", vec![]));
        assert!(crate::panel_presets::fits(&arrangement, MAX_NESTING - 1));
        assert!(!crate::panel_presets::fits(&arrangement, MAX_NESTING));
        assert!(crate::panel_presets::fits(&plain, MAX_NESTING));
    }

    #[test]
    fn every_arrangement_counts_against_the_cap() {
        for name in KINDS.into_iter().chain(["canvas", "depth"]) {
            assert!(arranges(name), "{name}");
            assert!(
                catalog::def_for(name).is_none_or(|def| {
                    catalog::section_for(def.name).is_some_and(catalog::is_arrangement)
                }),
                "{name} is listed under Arrangement"
            );
        }
        assert!(!arranges("volume"));
        assert!(nests_at(MAX_NESTING - 1));
        assert!(!nests_at(MAX_NESTING));
    }

    /// The drawer the current build writes, captured from `rox ctl panels --json` after making
    /// one in a running rox: Track Info in the main slot, Volume in the drawer.
    fn drawer_as_written() -> Value {
        json!({
            "panel_name": "drawer",
            "children": [
                {
                    "panel_name": "track info",
                    "children": [],
                    "info": { "panel": {
                        "align": "left", "marquee": "off", "marquee_speed": 30.0,
                        "marquee_delay": 2.0, "swap": false, "swap_secs": 4.0,
                        "output_tint": true,
                        "items": ["trackno", "title", "duration", "artist", "album", "spacer", "output"],
                    } },
                },
                {
                    "panel_name": "volume",
                    "children": [],
                    "info": { "panel": {
                        "align": "left", "stretch": false, "percent_db": false,
                        "items": ["icon", "slider", "percent"],
                    } },
                },
            ],
            "info": { "panel": {
                "edge": "bottom", "reveal": 1.0, "dim": 0.0, "open_on": "hover",
                "scope": "main", "hide_handle": false,
            } },
        })
    }

    #[gpui::test]
    fn a_drawer_saved_today_loads_as_it_did(cx: &mut TestAppContext) {
        let written = drawer_as_written();
        let config: crate::panels::drawer::DrawerConfig =
            serde_json::from_value(written["info"]["panel"].clone()).expect("the config reads");
        assert_eq!(config.edge, crate::panels::drawer::DrawerEdge::Bottom);
        assert_eq!(config.reveal, 1.0);

        let cx = window(cx);
        cx.update(|window, cx| {
            let drawer = build(&written, window, cx);
            let slots = slots_of(&drawer, cx);
            assert_eq!(slots.len(), 2);
            assert!(slots.iter().all(|slot| slot.is_some() && !kept(slot)));
            assert_eq!(dumped(&drawer, cx), written);
        });
    }

    #[gpui::test]
    fn the_shipped_nested_drawers_still_build(cx: &mut TestAppContext) {
        let doc: Value =
            serde_json::from_str(include_str!("../assets/workspaces/Metro.json")).unwrap();

        fn outermost<'a>(node: &'a Value, out: &mut Vec<&'a Value>) {
            if node["panel_name"] == "drawer" {
                out.push(node);
                return;
            }
            for kid in node["children"].as_array().into_iter().flatten() {
                outermost(kid, out);
            }
        }
        let mut drawers = Vec::new();
        outermost(&doc["layouts"][0]["dump"]["center"], &mut drawers);
        assert!(!drawers.is_empty());

        fn any_kept(panel: &Arc<dyn PanelView>, cx: &App) -> bool {
            let Ok(fake) = panel.view().downcast::<Fake>() else {
                return panel.view().downcast::<Kept>().is_ok();
            };
            fake.read(cx)
                .slots
                .iter()
                .flatten()
                .any(|child| any_kept(child, cx))
        }

        let cx = window(cx);
        for dump in drawers {
            cx.update(|window, cx| {
                let drawer = build(dump, window, cx);
                assert!(!any_kept(&drawer, cx));
                assert_eq!(&dumped(&drawer, cx), dump);
            });
        }
    }

    #[gpui::test]
    fn each_arrangement_swaps_and_removes_a_child(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let id = |panel: &Arc<dyn PanelView>| panel.view().entity_id();
            let names = |slots: &[Slot], cx: &App| -> Vec<Option<&'static str>> {
                slots
                    .iter()
                    .map(|slot| slot.as_ref().map(|panel| panel.panel_name(cx)))
                    .collect()
            };

            // Drawer and overlay: a main slot and a second one, either may stand empty.
            for _ in ["drawer", "overlay"] {
                let (main, second) = (leaf("track info", cx), leaf("volume", cx));
                let mut slots: [Slot; 2] = [Some(main.clone()), Some(second.clone())];

                assert!(swap_slot(&mut slots, id(&main), Some(leaf("lyrics", cx))));
                assert_eq!(names(&slots, cx), [Some("lyrics"), Some("volume")]);

                assert!(swap_slot(&mut slots, id(&second), None));
                assert_eq!(names(&slots, cx), [Some("lyrics"), None]);
                assert!(!swap_slot(&mut slots, id(&second), None), "already gone");
            }

            // Group: removing a child leaves its cell, so the split keeps its seams.
            let cells: Vec<Arc<dyn PanelView>> = ["queue", "library", "volume"]
                .map(|name| leaf(name, cx))
                .into();
            let mut group: Vec<Slot> = cells.iter().cloned().map(Some).collect();
            assert!(swap_slot(&mut group, id(&cells[1]), None));
            assert!(swap_slot(
                &mut group,
                id(&cells[2]),
                Some(leaf("lyrics", cx))
            ));
            assert_eq!(names(&group, cx), [Some("queue"), None, Some("lyrics")]);

            // Slide: a removed slide leaves the strip and the active one stays inside it.
            let shown: Vec<Arc<dyn PanelView>> = ["queue", "library", "volume"]
                .map(|name| leaf(name, cx))
                .into();
            let mut slides = shown.clone();
            let mut active = 2;
            assert!(swap_slide(
                &mut slides,
                &mut active,
                id(&shown[0]),
                Some(leaf("lyrics", cx))
            ));
            assert_eq!(slides[0].panel_name(cx), "lyrics");
            assert!(swap_slide(&mut slides, &mut active, id(&shown[2]), None));
            assert_eq!(slides.len(), 2);
            assert_eq!(active, 1);
        });
    }

    fn host_entry(id: EntityId, swapped: Rc<Cell<u8>>) -> Host {
        let (on_replace, on_remove) = (swapped.clone(), swapped);
        Host {
            id,
            label: "Drawer".into(),
            source: Rc::new(|_| None),
            open: Rc::new(|_| {}),
            replace: Rc::new(move |_, _, _| {
                on_replace.set(on_replace.get() + 1);
                true
            }),
            remove: Rc::new(move |_, _, _, _| {
                on_remove.set(on_remove.get() + 10);
                true
            }),
            locked: false,
        }
    }

    #[gpui::test]
    fn a_child_reaches_its_host_and_counts_its_level(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        cx.update(|window, cx| {
            let (outer, inner, child) = (leaf("drawer", cx), leaf("group", cx), leaf("queue", cx));
            let id = |panel: &Arc<dyn PanelView>| panel.view().entity_id();
            let calls = Rc::new(Cell::new(0));

            let table = &mut cx.default_global::<Hosts>().0;
            table.insert(id(&inner), host_entry(id(&outer), calls.clone()));
            table.insert(id(&child), host_entry(id(&inner), calls.clone()));

            assert_eq!(level(id(&outer), cx), 0);
            assert_eq!(level(id(&inner), cx), 1);
            assert_eq!(level(id(&child), cx), 2);

            assert!(replace_hosted(id(&child), leaf("lyrics", cx), cx));
            assert_eq!(calls.get(), 1);
            assert!(
                !hosts(id(&child), cx),
                "the swapped-out child no longer routes"
            );

            assert!(close_hosted(id(&inner), window, cx));
            assert_eq!(calls.get(), 11);
        });
    }

    /// The shape each arrangement keeps its children in, behind the same calls the real ones make.
    struct Holder {
        slide: bool,
        slots: Vec<Slot>,
        slides: Vec<Arc<dyn PanelView>>,
        active: usize,
    }

    impl Slots for Holder {
        fn remove_child(
            &mut self,
            old: EntityId,
            _cx: &mut Context<Self>,
        ) -> Option<(usize, Arc<dyn PanelView>)> {
            match self.slide {
                true => take_slide(&mut self.slides, &mut self.active, old),
                false => take_slot(&mut self.slots, old),
            }
        }

        fn refill_child(
            &mut self,
            ix: usize,
            panel: Arc<dyn PanelView>,
            _cx: &mut Context<Self>,
        ) -> bool {
            match self.slide {
                true => {
                    refill_slide(&mut self.slides, &mut self.active, ix, panel);
                    true
                }
                false => refill_slot(&mut self.slots, ix, panel),
            }
        }
    }

    /// A drawer and an overlay hold two slots, a group a row of cells, a slide and a navigation
    /// a strip.
    fn holder(kind: &str, kids: &[Arc<dyn PanelView>], cx: &mut App) -> Entity<Holder> {
        let slide = matches!(kind, "slide" | "navigation");
        let mut slots: Vec<Slot> = kids.iter().cloned().map(Some).collect();
        if kind == "group" {
            slots.push(None);
        }

        let holder = cx.new(|_| Holder {
            slide,
            slots: if slide { Vec::new() } else { slots },
            slides: if slide { kids.to_vec() } else { Vec::new() },
            active: 0,
        });

        let weak = holder.downgrade();
        let remove: Remove = Rc::new(move |old, leaving, window, cx| {
            weak.upgrade().is_some_and(|holder| {
                leave(
                    &holder,
                    old,
                    leaving,
                    Some(WeakEntity::new_invalid()),
                    None,
                    window,
                    cx,
                )
            })
        });
        let table = &mut cx.default_global::<Hosts>().0;
        for kid in kids {
            let mut entry = host_entry(holder.entity_id(), Rc::default());
            entry.remove = remove.clone();
            table.insert(kid.view().entity_id(), entry);
        }
        holder
    }

    fn held(holder: &Entity<Holder>, cx: &App) -> Vec<Option<&'static str>> {
        let holder = holder.read(cx);
        if holder.slide {
            return holder
                .slides
                .iter()
                .map(|slide| Some(slide.panel_name(cx)))
                .collect();
        }
        holder
            .slots
            .iter()
            .map(|slot| slot.as_ref().map(|panel| panel.panel_name(cx)))
            .collect()
    }

    fn register_volume(cx: &mut App) {
        register_panel(cx, "volume", |_, _, _, _, cx| {
            Box::new(cx.new(|cx| Fake {
                name: "volume",
                info: PanelInfo::Panel(Value::Null),
                slots: Vec::new(),
                focus: cx.focus_handle(),
            }))
        });
    }

    #[gpui::test]
    fn each_arrangement_takes_a_child_out_and_refills_its_slot(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let id = |panel: &Arc<dyn PanelView>| panel.view().entity_id();

            let (main, second) = (leaf("track info", cx), leaf("volume", cx));
            let mut pair: Vec<Slot> = vec![Some(main.clone()), Some(second.clone())];
            let (ix, taken) = take_slot(&mut pair, id(&second)).expect("held");
            assert_eq!((ix, id(&taken)), (1, id(&second)));
            assert!(pair[1].is_none());
            assert!(
                !refill_slot(&mut pair, 0, taken.clone()),
                "a filled slot refuses"
            );
            assert!(refill_slot(&mut pair, 1, taken));
            assert!(take_slot(&mut pair, id(&leaf("lyrics", cx))).is_none());

            let mut slides: Vec<Arc<dyn PanelView>> = ["queue", "library", "volume"]
                .map(|name| leaf(name, cx))
                .into();
            let library = slides[1].clone();
            let mut active = 2;
            let (ix, _) = take_slide(&mut slides, &mut active, id(&library)).expect("held");
            assert_eq!((ix, slides.len(), active), (1, 2, 1));
            refill_slide(&mut slides, &mut active, ix, library.clone());
            assert_eq!(id(&slides[1]), id(&library));
            assert_eq!(active, 1, "the slide that comes back is the one shown");
        });
    }

    #[gpui::test]
    fn a_host_closes_its_own_child_from_inside_its_update(cx: &mut TestAppContext) {
        let cx = window(cx);

        let (holder, volume, unhosted) = cx.update(|window, cx| {
            let kids = [leaf("queue", cx), leaf("volume", cx)];
            let holder = holder("navigation", &kids, cx);
            let volume = kids[1].view().entity_id();
            let unhosted = Rc::new(Cell::new(false));

            let fell_back = unhosted.clone();
            holder.update(cx, |_, cx| {
                close_hosted_later(volume, window, cx, move |_, _| fell_back.set(true));
            });
            (holder, volume, unhosted)
        });
        cx.run_until_parked();

        cx.update(|_, cx| {
            assert!(!hosts(volume, cx));
            assert_eq!(held(&holder, cx), [Some("queue")]);
            assert!(!unhosted.get(), "a hosted child never takes the fallback");
        });

        let ran = cx.update(|window, cx| {
            let ran = Rc::new(Cell::new(false));
            let set = ran.clone();
            close_hosted_later(volume, window, cx, move |_, _| set.set(true));
            ran
        });
        cx.run_until_parked();
        assert!(ran.get(), "a child nothing hosts goes through the fallback");
    }

    #[gpui::test]
    fn a_child_closed_in_any_arrangement_comes_back_with_undo(cx: &mut TestAppContext) {
        let cx = window(cx);
        cx.update(|_, cx| register_volume(cx));

        for kind in KINDS {
            let (holder, volume) = cx.update(|window, cx| {
                let kids = [leaf("queue", cx), leaf("volume", cx)];
                let holder = holder(kind, &kids, cx);
                let volume = kids[1].view().entity_id();
                assert!(close_hosted(volume, window, cx), "{kind}");
                (holder, volume)
            });

            cx.update(|_, cx| {
                assert!(!hosts(volume, cx), "{kind}: no longer routes to its host");
                assert_eq!(
                    crate::workspace::closed::len(cx),
                    1,
                    "{kind}: kept for Undo"
                );
                let left = held(&holder, cx);
                assert!(left.len() == 1 || left[1].is_none(), "{kind}: {left:?}");
            });

            cx.cx.update(crate::workspace::closed::reopen_last);
            cx.update(|_, cx| {
                assert_eq!(crate::workspace::closed::len(cx), 0);
                assert_eq!(
                    held(&holder, cx)[1],
                    Some("volume"),
                    "{kind}: back in its slot"
                );
            });
        }
    }

    #[gpui::test]
    fn a_child_popped_out_of_any_arrangement_leaves_nothing_to_undo(cx: &mut TestAppContext) {
        let cx = window(cx);
        for kind in KINDS {
            cx.update(|window, cx| {
                let kids = [leaf("queue", cx), leaf("volume", cx)];
                let holder = holder(kind, &kids, cx);
                let volume = kids[1].view().entity_id();

                assert!(release_hosted(volume, window, cx), "{kind}");
                assert!(!hosts(volume, cx));
                assert_eq!(crate::workspace::closed::len(cx), 0, "{kind}: a move");
                assert!(!held(&holder, cx).contains(&Some("volume")), "{kind}");
                assert!(!release_hosted(volume, window, cx), "{kind}: already out");
            });
        }
    }

    #[gpui::test]
    fn a_locked_child_offers_no_way_out_of_its_slot(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let (host, child) = (leaf("group", cx), leaf("volume", cx));
            let child = child.view().entity_id();
            cx.default_global::<Hosts>()
                .0
                .insert(child, host_entry(host.view().entity_id(), Rc::default()));
            assert!(movable_host(child, cx).is_some());

            note_locks(&[(child, true)], cx);
            assert!(movable_host(child, cx).is_none(), "locked");
            assert!(
                hosts(child, cx),
                "still hosted, so Close still finds its slot"
            );

            note_locks(&[(child, false)], cx);
            assert!(movable_host(child, cx).is_some(), "unlocked again");
        });
    }

    fn tab_names(tabs: &Entity<TabPanel>, cx: &App) -> Vec<&'static str> {
        tabs.read(cx)
            .panels()
            .iter()
            .map(|panel| panel.panel_name(cx))
            .collect()
    }

    #[gpui::test]
    fn undo_swaps_a_replaced_tab_back_into_its_place(cx: &mut TestAppContext) {
        let cx = window(cx);
        let (_area, tabs) = cx.update(|window, cx| {
            register_volume(cx);
            let area = cx.new(|cx| DockArea::new("area", None, window, cx));
            let weak = area.downgrade();
            let tabs = DockItem::tabs(
                vec![leaf("volume", cx), leaf("queue", cx)],
                &weak,
                window,
                cx,
            );
            let DockItem::Tabs { view, .. } = &tabs else {
                unreachable!("tabs builds a tab group");
            };
            let view = view.clone();
            let center = DockItem::split(Axis::Vertical, vec![tabs], &weak, window, cx);
            area.update(cx, |area, cx| area.set_center(center, window, cx));
            (area, view)
        });
        cx.run_until_parked();

        cx.update(|window, cx| {
            let volume = tabs.read(cx).panels()[0].clone();
            let weak = tabs.downgrade();
            assert!(replace_in_place(
                &volume,
                leaf("lyrics", cx),
                Some(&weak),
                window,
                cx
            ));
            assert_eq!(tab_names(&tabs, cx), ["lyrics", "queue"]);
            assert_eq!(crate::workspace::closed::len(cx), 1, "kept for Undo");
        });

        cx.cx.update(crate::workspace::closed::reopen_last);
        cx.update(|_, cx| {
            assert_eq!(tab_names(&tabs, cx), ["volume", "queue"], "swapped back");
            assert_eq!(
                crate::workspace::closed::len(cx),
                0,
                "the replacement isn't kept"
            );
        });

        // With the replacement gone from its tab, the old panel comes back at its own index.
        cx.update(|window, cx| {
            let volume = tabs.read(cx).panels()[0].clone();
            let weak = tabs.downgrade();
            let lyrics = leaf("lyrics", cx);
            assert!(replace_in_place(
                &volume,
                lyrics.clone(),
                Some(&weak),
                window,
                cx
            ));
            tabs.update(cx, |tabs, cx| {
                rox_dock::unrecorded(|| tabs.remove_panel(lyrics, window, cx))
            });
        });
        cx.cx.update(crate::workspace::closed::reopen_last);
        cx.update(|_, cx| assert_eq!(tab_names(&tabs, cx), ["volume", "queue"]));
    }

    #[gpui::test]
    fn undo_swaps_a_replaced_child_back_into_its_slot(cx: &mut TestAppContext) {
        let cx = window(cx);
        cx.update(|_, cx| register_volume(cx));

        let (holder, lyrics) = cx.update(|window, cx| {
            let kids = [leaf("queue", cx), leaf("volume", cx)];
            let holder = holder("drawer", &kids, cx);

            // The host's own render registers whatever fills a slot; this stands in for it.
            let weak = holder.downgrade();
            let replace: Replace = Rc::new(move |old, new, cx| {
                weak.upgrade().is_some_and(|holder| {
                    holder.update(cx, |holder, _| swap_slot(&mut holder.slots, old, Some(new)))
                })
            });
            let table = &mut cx.default_global::<Hosts>().0;
            for kid in &kids {
                if let Some(entry) = table.get_mut(&kid.view().entity_id()) {
                    entry.replace = replace.clone();
                }
            }

            let lyrics = leaf("lyrics", cx);
            assert!(replace_in_place(&kids[1], lyrics.clone(), None, window, cx));
            let mut entry = host_entry(holder.entity_id(), Rc::default());
            entry.replace = replace;
            cx.default_global::<Hosts>()
                .0
                .insert(lyrics.view().entity_id(), entry);
            (holder, lyrics)
        });

        cx.update(|_, cx| {
            assert_eq!(held(&holder, cx), [Some("queue"), Some("lyrics")]);
            assert_eq!(crate::workspace::closed::len(cx), 1, "kept for Undo");
        });

        cx.cx.update(crate::workspace::closed::reopen_last);
        cx.update(|_, cx| {
            assert_eq!(
                held(&holder, cx),
                [Some("queue"), Some("volume")],
                "swapped back"
            );
            assert!(
                !hosts(lyrics.view().entity_id(), cx),
                "the replacement is gone"
            );
            assert_eq!(crate::workspace::closed::len(cx), 0);
        });
    }

    #[gpui::test]
    fn a_slot_change_arms_the_layout_save(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        let (area, tabs) = docked_tabs(cx);
        let (seen, _watch) = watch_saves(&area, cx);

        cx.update(|_, cx| layout_changed(&Some(tabs.downgrade()), cx));
        cx.run_until_parked();
        assert!(seen.get() > 0, "the dock never heard of the slot change");
    }

    fn watch_saves(
        area: &Entity<DockArea>,
        cx: &mut VisualTestContext,
    ) -> (Rc<Cell<u32>>, gpui::Subscription) {
        let seen = Rc::new(Cell::new(0));
        let watch = cx.update(|_, cx| {
            let seen = seen.clone();
            cx.subscribe(area, move |_, event: &DockEvent, _| {
                if matches!(event, DockEvent::LayoutChanged) {
                    seen.set(seen.get() + 1);
                }
            })
        });
        (seen, watch)
    }

    fn docked_tabs(cx: &mut VisualTestContext) -> (Entity<DockArea>, Entity<TabPanel>) {
        let docked = cx.update(|window, cx| {
            let area = cx.new(|cx| DockArea::new("area", None, window, cx));
            let weak = area.downgrade();
            let tabs = DockItem::tabs(vec![leaf("drawer", cx)], &weak, window, cx);
            let DockItem::Tabs { view, .. } = &tabs else {
                unreachable!("tabs builds a tab group");
            };
            let view = view.clone();
            let center = DockItem::split(Axis::Vertical, vec![tabs], &weak, window, cx);
            area.update(cx, |area, cx| area.set_center(center, window, cx));
            (area, view)
        });
        cx.run_until_parked();
        docked
    }

    #[derive(serde::Serialize)]
    struct Knobs {
        edge: &'static str,
        dim: f32,
    }

    #[gpui::test]
    fn an_arrangements_own_setting_arms_the_save_when_it_changes(cx: &mut TestAppContext) {
        let cx = cx.add_empty_window();
        let (area, tabs) = docked_tabs(cx);
        let (seen, _watch) = watch_saves(&area, cx);
        let tab_panel = Some(tabs.downgrade());
        let mut knobs = Knobs {
            edge: "bottom",
            dim: 0.0,
        };

        cx.update(|_, cx| edit_config(&mut knobs, &tab_panel, cx, |k| k.edge = "top"));
        cx.run_until_parked();
        assert!(seen.get() > 0, "a new edge never reached the dock");

        let after_edge = seen.get();
        cx.update(|_, cx| edit_config(&mut knobs, &tab_panel, cx, |k| k.dim = 0.0));
        cx.run_until_parked();
        assert_eq!(
            seen.get(),
            after_edge,
            "an edit that changed nothing saves nothing"
        );
        assert_eq!(knobs.edge, "top");
    }

    struct Seam {
        divider: DividerState,
        moves: Rc<Cell<u32>>,
        settles: Rc<Cell<u32>>,
    }

    impl Render for Seam {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let (bounds, painted) = (self.divider.clone(), self.divider.clone());
            let (moves, settles) = (self.moves.clone(), self.settles.clone());
            let weak = cx.entity().downgrade();
            gpui::canvas(
                move |area, _, _| bounds.set_bounds(area),
                move |_, _, window, _| {
                    let (moves, settles, weak) = (moves.clone(), settles.clone(), weak.clone());
                    divider_on_paint(
                        &painted,
                        Axis::Horizontal,
                        window,
                        move |_, cx| {
                            moves.set(moves.get() + 1);
                            weak.update(cx, |_, cx| cx.notify()).ok();
                        },
                        move |_| settles.set(settles.get() + 1),
                    );
                },
            )
            .size_full()
        }
    }

    #[gpui::test]
    fn a_divider_drag_settles_once_when_it_ends(cx: &mut TestAppContext) {
        let (moves, settles) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let divider = DividerState::default();
        let (seam, cx) = cx.add_window_view(|_, _| Seam {
            divider: divider.clone(),
            moves: moves.clone(),
            settles: settles.clone(),
        });
        let none = gpui::Modifiers::none();

        divider.begin();
        cx.update(|window, cx| {
            seam.update(cx, |_, cx| cx.notify());
            window.refresh();
        });
        cx.run_until_parked();

        for x in [100., 120., 140., 160.] {
            cx.simulate_mouse_move(gpui::point(px(x), px(50.)), MouseButton::Left, none);
        }
        assert_eq!(moves.get(), 4, "every move lands");
        assert_eq!(settles.get(), 0, "and none of them saves");

        cx.simulate_mouse_up(gpui::point(px(160.), px(50.)), MouseButton::Left, none);
        cx.simulate_mouse_up(gpui::point(px(160.), px(50.)), MouseButton::Left, none);
        assert_eq!(settles.get(), 1, "the drop saves, once");
        assert!(!divider.is_dragging());

        divider.begin();
        cx.update(|window, cx| {
            seam.update(cx, |_, cx| cx.notify());
            window.refresh();
        });
        cx.run_until_parked();
        cx.simulate_mouse_move(gpui::point(px(90.), px(50.)), None, none);
        assert_eq!(settles.get(), 2, "a release outside the window ends it too");
    }

    struct Probe {
        asked: Rc<Cell<u32>>,
        focus: FocusHandle,
    }

    impl EventEmitter<PanelEvent> for Probe {}

    impl Focusable for Probe {
        fn focus_handle(&self, _cx: &App) -> FocusHandle {
            self.focus.clone()
        }
    }

    impl Panel for Probe {
        fn panel_name(&self) -> &'static str {
            "volume"
        }

        fn dropdown_menu(
            &mut self,
            menu: PopupMenu,
            _window: &mut Window,
            _cx: &mut Context<Self>,
        ) -> PopupMenu {
            self.asked.set(self.asked.get() + 1);
            menu
        }
    }

    impl Render for Probe {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            div().size_full()
        }
    }

    struct PoppedOut {
        child: Arc<dyn PanelView>,
    }

    impl Render for PoppedOut {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .child(menu_routed_slot(&self.child, &None, window, cx))
        }
    }

    #[gpui::test]
    fn a_child_outside_any_tab_group_still_raises_its_own_menu(cx: &mut TestAppContext) {
        let asked = Rc::new(Cell::new(0));
        let (_, cx) = cx.add_window_view(|_, cx| {
            let child: Arc<dyn PanelView> = Arc::new(cx.new(|cx| Probe {
                asked: asked.clone(),
                focus: cx.focus_handle(),
            }));
            PoppedOut { child }
        });
        cx.run_until_parked();

        let at = gpui::point(px(40.), px(40.));
        let none = gpui::Modifiers::none();
        cx.simulate_mouse_move(at, None, none);
        cx.simulate_mouse_down(at, MouseButton::Right, none);
        assert_eq!(
            asked.get(),
            1,
            "a right-click in a pop-out built the child's menu"
        );
    }

    fn probe(asked: &Rc<Cell<u32>>, cx: &mut App) -> Arc<dyn PanelView> {
        let asked = asked.clone();
        Arc::new(cx.new(|cx| Probe {
            asked,
            focus: cx.focus_handle(),
        }))
    }

    /// An arrangement with one filled cell and one empty one, both 200px wide.
    struct Pair {
        child: Arc<dyn PanelView>,
        tab_panel: Option<WeakEntity<TabPanel>>,
        asked: Rc<Cell<u32>>,
        focus: FocusHandle,
    }

    impl EventEmitter<PanelEvent> for Pair {}

    impl Focusable for Pair {
        fn focus_handle(&self, _cx: &App) -> FocusHandle {
            self.focus.clone()
        }
    }

    impl Panel for Pair {
        fn panel_name(&self) -> &'static str {
            "group"
        }

        fn on_added_to(
            &mut self,
            tabs: WeakEntity<TabPanel>,
            _: &mut Window,
            _: &mut Context<Self>,
        ) {
            self.tab_panel = Some(tabs);
        }

        fn dropdown_menu(
            &mut self,
            menu: PopupMenu,
            _window: &mut Window,
            _cx: &mut Context<Self>,
        ) -> PopupMenu {
            self.asked.set(self.asked.get() + 1);
            menu
        }
    }

    impl Render for Pair {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .flex()
                .child(div().w(px(200.)).h_full().child(menu_routed_slot(
                    &self.child,
                    &self.tab_panel,
                    window,
                    cx,
                )))
                .child(
                    div()
                        .w(px(200.))
                        .h_full()
                        .child(svg().path(icons::SQUARE_DASHED).size(px(28.))),
                )
        }
    }

    /// The library table's shape: one menu over the whole body that only has items for a row,
    /// a row 30px tall at the top, and a header cell inside it with its own menu.
    struct Rows {
        pressed: Rc<Cell<bool>>,
        row_menus: Rc<Cell<u32>>,
        header_menus: Rc<Cell<u32>>,
        asked: Rc<Cell<u32>>,
        focus: FocusHandle,
    }

    impl EventEmitter<PanelEvent> for Rows {}

    impl Focusable for Rows {
        fn focus_handle(&self, _cx: &App) -> FocusHandle {
            self.focus.clone()
        }
    }

    impl Panel for Rows {
        fn panel_name(&self) -> &'static str {
            "library"
        }

        fn dropdown_menu(
            &mut self,
            menu: PopupMenu,
            _window: &mut Window,
            _cx: &mut Context<Self>,
        ) -> PopupMenu {
            self.asked.set(self.asked.get() + 1);
            menu
        }
    }

    impl Render for Rows {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let (reset, press) = (self.pressed.clone(), self.pressed.clone());
            let (pressed, row_menus) = (self.pressed.clone(), self.row_menus.clone());
            let header_menus = self.header_menus.clone();

            let header = div()
                .w(px(100.))
                .h(px(30.))
                .context_menu(move |menu, _, _| {
                    header_menus.set(header_menus.get() + 1);
                    menu.label("header")
                });
            let row = div()
                .h(px(30.))
                .flex()
                .child(header)
                .on_mouse_down(MouseButton::Right, move |_, _, _| press.set(true));

            div()
                .size_full()
                .capture_any_mouse_down(move |_, _, _| reset.set(false))
                .child(row)
                .context_menu(move |menu, _, _| {
                    if !pressed.get() {
                        return menu;
                    }
                    row_menus.set(row_menus.get() + 1);
                    menu.label("row")
                })
        }
    }

    struct Shown {
        area: Entity<DockArea>,
    }

    impl Render for Shown {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(self.area.clone())
        }
    }

    fn docked(
        cx: &mut TestAppContext,
        panel: impl FnOnce(&mut App) -> Arc<dyn PanelView>,
    ) -> &mut VisualTestContext {
        cx.update(gpui_component::init);
        let (_, cx) = cx.add_window_view(|window, cx| {
            let area = cx.new(|cx| DockArea::new("area", None, window, cx));
            let weak = area.downgrade();
            let tabs = DockItem::tabs(vec![panel(cx)], &weak, window, cx);
            let center = DockItem::split(Axis::Vertical, vec![tabs], &weak, window, cx);
            area.update(cx, |area, cx| area.set_center(center, window, cx));
            Shown { area }
        });
        cx.run_until_parked();
        cx
    }

    fn right_click(cx: &mut VisualTestContext, x: f32, y: f32) {
        let at = gpui::point(px(x), px(y));
        let none = gpui::Modifiers::none();
        cx.simulate_mouse_move(at, None, none);
        cx.simulate_mouse_down(at, MouseButton::Right, none);
        cx.simulate_mouse_up(at, MouseButton::Right, none);
        cx.run_until_parked();

        // An open menu's layer takes the next press to close it, so shut it here.
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
    }

    #[gpui::test]
    fn an_empty_slot_raises_its_arrangements_menu(cx: &mut TestAppContext) {
        let (host, child) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let cx = docked(cx, |cx| {
            let child = probe(&child, cx);
            Arc::new(cx.new(|cx| Pair {
                child,
                tab_panel: None,
                asked: host.clone(),
                focus: cx.focus_handle(),
            }))
        });

        right_click(cx, 300., 100.);
        assert_eq!(
            host.get(),
            1,
            "the empty slot raised the arrangement's menu"
        );
        assert_eq!(child.get(), 0, "and not the other slot's");
    }

    #[gpui::test]
    fn a_filled_slot_raises_only_its_childs_menu(cx: &mut TestAppContext) {
        let (host, child) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let cx = docked(cx, |cx| {
            let child = probe(&child, cx);
            Arc::new(cx.new(|cx| Pair {
                child,
                tab_panel: None,
                asked: host.clone(),
                focus: cx.focus_handle(),
            }))
        });

        right_click(cx, 100., 100.);
        assert_eq!(child.get(), 1, "the filled slot raised its child's menu");
        assert_eq!(host.get(), 0, "and the arrangement's stayed shut");
    }

    fn rows(cx: &mut TestAppContext) -> (&mut VisualTestContext, [Rc<Cell<u32>>; 3]) {
        let counts = [
            Rc::new(Cell::new(0)),
            Rc::new(Cell::new(0)),
            Rc::new(Cell::new(0)),
        ];
        let [asked, row_menus, header_menus] = counts.clone();
        let cx = docked(cx, move |cx| {
            Arc::new(cx.new(|cx| Rows {
                pressed: Rc::new(Cell::new(false)),
                row_menus,
                header_menus,
                asked,
                focus: cx.focus_handle(),
            }))
        });
        (cx, counts)
    }

    #[gpui::test]
    fn a_panel_body_with_no_row_raises_the_panel_menu(cx: &mut TestAppContext) {
        let (cx, [asked, row_menus, _]) = rows(cx);

        right_click(cx, 50., 200.);
        assert_eq!(
            asked.get(),
            1,
            "the space under the rows raised the panel's menu"
        );
        assert_eq!(row_menus.get(), 0);
    }

    #[gpui::test]
    fn one_right_click_opens_one_menu(cx: &mut TestAppContext) {
        let (cx, [asked, row_menus, header_menus]) = rows(cx);

        right_click(cx, 200., 15.);
        assert_eq!(row_menus.get(), 1, "a row raised its own menu");
        assert_eq!(asked.get(), 0, "and the panel's stayed shut");

        right_click(cx, 50., 15.);
        assert_eq!(header_menus.get(), 1, "the innermost menu took the click");
        assert_eq!(row_menus.get(), 1, "so the row's around it wasn't built");
        assert_eq!(asked.get(), 0);

        right_click(cx, 50., 200.);
        assert_eq!(asked.get(), 1, "a press off the rows forgot the last row");
        assert_eq!(row_menus.get(), 1);
    }

    struct Counted {
        renders: Rc<Cell<u32>>,
        focus: FocusHandle,
    }

    impl EventEmitter<PanelEvent> for Counted {}

    impl Focusable for Counted {
        fn focus_handle(&self, _cx: &App) -> FocusHandle {
            self.focus.clone()
        }
    }

    impl Panel for Counted {
        fn panel_name(&self) -> &'static str {
            "library"
        }
    }

    impl Render for Counted {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            self.renders.set(self.renders.get() + 1);
            div().size_full()
        }
    }

    /// A drawer's shape: a main slot and a slid-out one, side by side, under the host's theme.
    struct TwoSlots {
        main: Arc<dyn PanelView>,
        drawer: Arc<dyn PanelView>,
        theme: palette::PanelTheme,
    }

    impl Render for TwoSlots {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let cells = |window: &mut Window, cx: &mut Context<Self>| {
                [&self.main, &self.drawer].map(|child| {
                    div()
                        .w(px(200.))
                        .h_full()
                        .child(menu_routed_slot(child, &None, window, cx))
                })
            };
            let cells = match self.theme.scope() {
                Some(scope) => palette::scoped(&scope, || cells(window, cx)),
                None => cells(window, cx),
            };
            div()
                .size_full()
                .flex()
                .when_some(self.theme.letter_case, |d, case| {
                    d.text_case(case.text_case())
                })
                .children(cells)
        }
    }

    /// A panel with one line of text drawn through its own theme, and a line shaped straight
    /// through the text system the way an input draws what's typed in it.
    struct Says {
        theme: palette::PanelTheme,
        renders: Rc<Cell<u32>>,
        drawn: Rc<RefCell<Option<gpui::TextLayout>>>,
        typed: Rc<RefCell<Option<(gpui::TextCase, SharedString)>>>,
        focus: FocusHandle,
    }

    impl EventEmitter<PanelEvent> for Says {}

    impl Focusable for Says {
        fn focus_handle(&self, _cx: &App) -> FocusHandle {
            self.focus.clone()
        }
    }

    impl Panel for Says {
        fn panel_name(&self) -> &'static str {
            "library"
        }
    }

    impl Render for Says {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            self.renders.set(self.renders.get() + 1);

            let text = gpui::StyledText::new("Straße playing");
            *self.drawn.borrow_mut() = Some(text.layout().clone());

            let typed = self.typed.clone();
            let shaped = gpui::canvas(
                |_, _, _| (),
                move |_, _, window, _| {
                    let style = window.text_style();
                    let run = style.to_run("typed here".len());
                    let line =
                        window
                            .text_system()
                            .shape_line("typed here".into(), px(14.), &[run], None);
                    *typed.borrow_mut() = Some((style.text_case, line.text.clone()));
                },
            )
            .size(px(10.));

            let chrome = rox_panel_api::panel::PanelChrome {
                theme: self.theme.clone(),
                ..Default::default()
            };
            rox_panel_api::panel::themed(&chrome, move || {
                div().size_full().child(text).child(shaped)
            })
        }
    }

    fn says(theme: palette::PanelTheme, cx: &mut TestAppContext) -> (Entity<Says>, Rc<Cell<u32>>) {
        let renders = Rc::new(Cell::new(0));
        let view = cx.update(|cx| {
            let renders = renders.clone();
            cx.new(|cx| Says {
                theme,
                renders,
                drawn: Rc::default(),
                typed: Rc::default(),
                focus: cx.focus_handle(),
            })
        });
        (view, renders)
    }

    fn drawn(view: &Entity<Says>, cx: &mut VisualTestContext) -> String {
        view.read_with(cx, |view, _| {
            view.drawn
                .borrow()
                .as_ref()
                .map(|layout| layout.text())
                .unwrap()
        })
    }

    #[gpui::test]
    fn a_busy_slot_leaves_the_other_slot_alone(cx: &mut TestAppContext) {
        let (main_renders, drawer_renders) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let counted = |renders: &Rc<Cell<u32>>, cx: &mut App| {
            let renders = renders.clone();
            cx.new(|cx| Counted {
                renders,
                focus: cx.focus_handle(),
            })
        };
        let main = cx.update(|cx| counted(&main_renders, cx));
        let drawer = cx.update(|cx| counted(&drawer_renders, cx));
        let (host, cx) = cx.add_window_view(|_, _| TwoSlots {
            main: Arc::new(main.clone()),
            drawer: Arc::new(drawer.clone()),
            theme: palette::PanelTheme::default(),
        });
        cx.run_until_parked();
        assert_eq!((main_renders.get(), drawer_renders.get()), (1, 1));

        // A visualizer or a seek bar in the main slot redraws it every frame while music plays.
        for _ in 0..5 {
            main.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
        }
        assert_eq!(main_renders.get(), 6, "each notify drew the main slot");
        assert_eq!(
            drawer_renders.get(),
            1,
            "the open drawer replayed its frame"
        );

        // The host redraws on its own for its animation frames and pointer crossings.
        for _ in 0..5 {
            host.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
        }
        assert_eq!((main_renders.get(), drawer_renders.get()), (6, 1));

        drawer.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        assert_eq!((main_renders.get(), drawer_renders.get()), (6, 2));
    }

    #[gpui::test]
    fn a_groups_case_reaches_its_children_and_a_child_can_keep_its_own(cx: &mut TestAppContext) {
        let (inherits, _) = says(palette::PanelTheme::default(), cx);
        let (keeps, _) = says(
            palette::PanelTheme {
                letter_case: Some(palette::LetterCase::AsWritten),
                ..Default::default()
            },
            cx,
        );
        let (host, cx) = cx.add_window_view(|_, _| TwoSlots {
            main: Arc::new(inherits.clone()),
            drawer: Arc::new(keeps.clone()),
            theme: palette::PanelTheme::default(),
        });
        cx.run_until_parked();
        assert_eq!(drawn(&inherits, cx), "Straße playing");

        host.update(cx, |host, cx| {
            host.theme.letter_case = Some(palette::LetterCase::Upper);
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(
            drawn(&inherits, cx),
            "STRASSE PLAYING",
            "the child took the group's case"
        );
        assert_eq!(
            drawn(&keeps, cx),
            "Straße playing",
            "a child's own case wins over its group's"
        );

        // An input shapes what's typed straight through the text system, which leaves it alone.
        let typed = inherits.read_with(cx, |view, _| view.typed.borrow().clone());
        assert_eq!(
            typed,
            Some((gpui::TextCase::Upper, SharedString::from("typed here")))
        );
    }

    #[gpui::test]
    fn a_slot_redraws_under_its_hosts_new_case(cx: &mut TestAppContext) {
        let (child, renders) = says(palette::PanelTheme::default(), cx);
        let (other, _) = says(palette::PanelTheme::default(), cx);
        let (host, cx) = cx.add_window_view(|_, _| TwoSlots {
            main: Arc::new(child.clone()),
            drawer: Arc::new(other),
            theme: palette::PanelTheme::default(),
        });
        cx.run_until_parked();
        assert_eq!(renders.get(), 1);

        // Nothing notifies the child: its cached frame is keyed on the text style it drew under.
        host.update(cx, |host, cx| {
            host.theme.letter_case = Some(palette::LetterCase::Upper);
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(renders.get(), 2, "the child drew under the new case");
        assert_eq!(drawn(&child, cx), "STRASSE PLAYING");

        for _ in 0..3 {
            host.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
        }
        assert_eq!(
            renders.get(),
            2,
            "the host's redraws leave the cached child alone"
        );
    }

    #[gpui::test]
    fn a_slot_redraws_under_its_hosts_new_colours(cx: &mut TestAppContext) {
        let renders = Rc::new(Cell::new(0));
        let child = cx.update(|cx| {
            let renders = renders.clone();
            cx.new(|cx| Counted {
                renders,
                focus: cx.focus_handle(),
            })
        });
        let other = cx.update(|cx| {
            cx.new(|cx| Counted {
                renders: Rc::new(Cell::new(0)),
                focus: cx.focus_handle(),
            })
        });
        let (host, cx) = cx.add_window_view(|_, _| TwoSlots {
            main: Arc::new(child.clone()),
            drawer: Arc::new(other),
            theme: palette::PanelTheme::default(),
        });
        cx.run_until_parked();
        assert_eq!(renders.get(), 1);

        // A group's own colours cascade into its children's palette, which nothing notifies.
        host.update(cx, |host, cx| {
            host.theme.set_color("accent", Some(gpui::rgb(0x336699)));
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(renders.get(), 2, "the child drew under the new scope");

        // The next frame rebuilds the cache, and from there the host's redraws leave it alone.
        for _ in 0..3 {
            host.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
        }
        assert_eq!(renders.get(), 3);
    }
}
