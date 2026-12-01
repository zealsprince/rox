use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use gpui::{
    Along, App, Axis, Bounds, Context, Div, Entity, EntityId, EventEmitter, FocusHandle, Focusable,
    Global, MouseButton, MouseMoveEvent, MouseUpEvent, Pixels, Point, SharedString, WeakEntity,
    Window, div, prelude::*, px, svg,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_component::{Icon, Sizable as _};
use rox_dock::{DockArea, Panel, PanelEvent, PanelRegistry, PanelState, PanelView, TabPanel};

use crate::panel_catalog::{self as catalog, PanelDef};
use crate::panel_settings;
use crate::workspace::Workspace;
use rox_core::settings;
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_api::panel::{AppState, PanelSettings};

pub type Slot = Option<Arc<dyn PanelView>>;

/// Arrangements nest this many deep in one dock. A canvas grid starts a new dock.
pub const MAX_NESTING: usize = 4;

// "depth" is the overlay's old registry name, which still restores.
const ARRANGEMENTS: &[&str] = &["drawer", "group", "overlay", "depth", "slide", "canvas"];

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

pub fn open_slot_settings<'a, P: PanelSettings>(
    slots: impl IntoIterator<Item = &'a Slot>,
    window: &mut Window,
    cx: &mut Context<P>,
) {
    let focused = slots
        .into_iter()
        .flatten()
        .find(|child| child.focus_handle(cx).contains_focused(window, cx))
        .cloned();
    match focused {
        Some(child) => child.open_settings(window, cx),
        None => rox_panel_api::panel_settings::open(cx.entity(), cx),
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

pub fn menu_routed_slot(
    child: &Arc<dyn PanelView>,
    tab_panel: &Option<WeakEntity<TabPanel>>,
    cx: &App,
) -> Div {
    let body = div().size_full().child(child.view());
    if child.content_context_menu(cx) {
        return body;
    }
    let Some(tabs) = tab_panel.clone() else {
        return body;
    };
    let target = child.clone();
    body.on_mouse_down(
        MouseButton::Right,
        move |event: &gpui::MouseDownEvent, window, cx| {
            let Some(tabs) = tabs.upgrade() else {
                return;
            };
            tabs.update(cx, |tabs, cx| {
                tabs.open_panel_menu(target.clone(), event.position, window, cx)
            });
        },
    )
}

#[derive(Default)]
struct Hosts(HashMap<EntityId, Host>);

impl Global for Hosts {}

type Replace = Rc<dyn Fn(EntityId, Arc<dyn PanelView>, &mut App) -> bool>;

type Remove = Rc<dyn Fn(EntityId, &mut App) -> bool>;

type Source = Rc<dyn Fn(&App) -> Option<(AppState, WeakEntity<Workspace>)>>;

struct Host {
    id: EntityId,
    label: SharedString,
    source: Source,
    open: Rc<dyn Fn(&mut App)>,
    replace: Replace,
    remove: Remove,
}

pub trait Hosting: PanelSettings {
    fn workspace(&self) -> WeakEntity<Workspace>;

    fn replace_child(
        &mut self,
        old: EntityId,
        new: Arc<dyn PanelView>,
        cx: &mut Context<Self>,
    ) -> bool;

    fn remove_child(&mut self, old: EntityId, cx: &mut Context<Self>) -> bool;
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

pub fn report_hosted<'a, P: Hosting>(
    children: impl IntoIterator<Item = &'a Arc<dyn PanelView>>,
    label: &str,
    cx: &mut Context<P>,
) {
    let ids: Vec<EntityId> = children
        .into_iter()
        .map(|child| child.panel_id(cx))
        .collect();
    if ids.is_empty() {
        return;
    }
    let me = cx.entity().entity_id();
    let stale = |hosts: &Hosts| {
        ids.iter()
            .any(|id| hosts.0.get(id).map(|h| h.id) != Some(me))
    };
    if !cx.try_global::<Hosts>().is_none_or(stale) {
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
    let remove: Remove = Rc::new(move |old, cx| {
        weak.upgrade()
            .is_some_and(|host| host.update(cx, |host, cx| host.remove_child(old, cx)))
    });

    let weak = cx.entity().downgrade();
    let source: Source = Rc::new(move |cx| {
        let host = weak.upgrade()?;
        let host = host.read(cx);
        Some((host.state(), host.workspace()))
    });

    let label = SharedString::from(label.to_string());
    let hosts = cx.default_global::<Hosts>();
    for id in ids {
        hosts.0.insert(
            id,
            Host {
                id: me,
                label: label.clone(),
                source: source.clone(),
                open: open.clone(),
                replace: replace.clone(),
                remove: remove.clone(),
            },
        );
    }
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

pub fn remove_hosted(child: EntityId, cx: &mut App) -> bool {
    let remove = cx
        .try_global::<Hosts>()
        .and_then(|hosts| hosts.0.get(&child))
        .map(|host| host.remove.clone());

    let removed = remove.is_some_and(|remove| remove(child, cx));
    if removed {
        forget(child, cx);
    }
    removed
}

/// Built while the hosted panel is leased for its own menu, so nothing here may read it.
pub fn host_items(
    menu: PopupMenu,
    child: EntityId,
    window: &mut Window,
    cx: &mut App,
) -> PopupMenu {
    let Some((label, host_id, source)) = cx
        .try_global::<Hosts>()
        .and_then(|hosts| hosts.0.get(&child))
        .map(|host| (host.label.clone(), host.id, host.source.clone()))
    else {
        return menu;
    };
    let Some((state, workspace)) = source(cx) else {
        return menu;
    };

    let picker = PopupMenu::build(window, cx, move |menu, window, cx| {
        pick_items(
            menu,
            state.clone(),
            workspace.clone(),
            host_id,
            window,
            cx,
            move |panel, _, cx| {
                replace_hosted(child, panel, cx);
            },
        )
    });

    menu.separator()
        .label(label.clone())
        .item(
            PopupMenuItem::submenu(rox_i18n::t!("composite-replace-panel"), picker)
                .icon(Icon::default().path(icons::REFRESH_CW)),
        )
        .item(
            PopupMenuItem::new(rox_i18n::t!(
                "composite-remove-from",
                host = label.to_string()
            ))
            .icon(Icon::default().path(icons::CLOSE))
            .on_click(move |_, _, cx| {
                remove_hosted(child, cx);
            }),
        )
}

pub fn host_settings_item(menu: PopupMenu, child: EntityId, cx: &App) -> PopupMenu {
    let Some(host) = cx
        .try_global::<Hosts>()
        .and_then(|hosts| hosts.0.get(&child))
    else {
        return menu;
    };
    let open = host.open.clone();
    menu.item(
        PopupMenuItem::new(rox_i18n::t!(
            "composite-host-settings",
            host = host.label.to_string()
        ))
        .icon(Icon::default().path(icons::LAYOUT_DASHBOARD))
        .on_click(move |_, _, cx| open(cx)),
    )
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

fn kind_label(kind: &str) -> String {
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
    if let Ok(slide) = view.downcast::<crate::panels::slide::SlidePanel>() {
        return Some(slide.read(cx).slides().iter().cloned().map(Some).collect());
    }
    None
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
    mut menu: PopupMenu,
    state: AppState,
    workspace: WeakEntity<Workspace>,
    host: EntityId,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
    on_pick: impl Fn(Arc<dyn PanelView>, &mut Window, &mut App) + Clone + 'static,
) -> PopupMenu {
    let level = level(host, cx) + 1;
    let dock = workspace.upgrade().map(|ws| ws.read(cx).dock().downgrade());
    if let Some(dock) = dock.clone() {
        menu = crate::panel_presets::pick_submenu(menu, dock, level, window, cx, on_pick.clone());
    }
    for section in catalog::sections() {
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

    if let Some(dock) = dock {
        menu = crate::panel_presets::plugins_submenu(menu, dock, level, window, cx, on_pick);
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

pub fn clamp_to_panel(cell: Div, child: &Slot, cx: &App) -> Div {
    let Some(child) = child else { return cell };
    let (min, max) = (child.min_size(cx), child.max_size(cx));
    cell.min_w(min.width)
        .min_h(min.height)
        .map(|d| {
            if max.width < Pixels::MAX {
                d.max_w(max.width)
            } else {
                d
            }
        })
        .map(|d| {
            if max.height < Pixels::MAX {
                d.max_h(max.height)
            } else {
                d
            }
        })
}

/// Nested arrangements drop their floating controls a row per level, so an outer one's never
/// covers an inner one's in the same corner.
fn nest_offset(level: usize) -> Pixels {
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
    cx: &mut Context<P>,
) -> impl IntoElement {
    let weak = cx.entity().downgrade();
    Button::new("composite-parent")
        .icon(Icon::default().path(icons::LAYOUT_DASHBOARD))
        .small()
        .ghost()
        .tooltip(tooltip)
        .dropdown_menu(move |menu, window, cx| match weak.upgrade() {
            Some(this) => this.update(cx, |this, cx| this.dropdown_menu(menu, window, cx)),
            None => menu,
        })
}

fn child_name(child: &Arc<dyn PanelView>, cx: &App) -> String {
    match child.tab_name(cx) {
        Some(name) => name.to_string(),
        None => kind_label(child.panel_name(cx)),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn slot_button<P: 'static>(
    id: (&'static str, usize),
    child: Arc<dyn PanelView>,
    role: Option<&'static str>,
    state: AppState,
    workspace: WeakEntity<Workspace>,
    replace: impl Fn(&mut P, Arc<dyn PanelView>, &mut Context<P>) + Clone + 'static,
    remove: impl Fn(&mut P, &mut Context<P>) + Clone + 'static,
    refill: impl Fn(&mut P, Arc<dyn PanelView>, &mut Context<P>) -> bool + Clone + 'static,
    extend: impl Fn(PopupMenu, WeakEntity<P>) -> PopupMenu + Clone + 'static,
    cx: &mut Context<P>,
) -> impl IntoElement {
    let weak = cx.entity().downgrade();
    let name = child_name(&child, cx);
    let label: SharedString = match role {
        Some(role) => rox_i18n::t!(role, panel = name).to_string().into(),
        None => name.into(),
    };
    let icon = catalog::def_for(child.panel_name(cx)).map_or(icons::MENU, |def| def.icon);
    Button::new(id)
        .icon(Icon::default().path(icon))
        .small()
        .ghost()
        .tooltip(label.clone())
        .dropdown_menu(move |menu, window, cx| {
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
            let removed_child = child.clone();
            let remove_weak = weak.clone();
            let remove = remove.clone();
            let refill = refill.clone();
            let home = workspace.clone();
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
                        let Some(this) = remove_weak.upgrade() else {
                            return;
                        };
                        let state = removed_child.dump(cx);
                        this.update(cx, |this, cx| remove(this, cx));

                        let Some(home) = home.upgrade() else {
                            return;
                        };
                        let dock = home.read(cx).dock().downgrade();
                        let host = this.downgrade();
                        let refill = refill.clone();
                        let refill: crate::workspace::closed::Refill =
                            Rc::new(move |panel, _, cx| {
                                host.upgrade().is_some_and(|host| {
                                    host.update(cx, |host, cx| refill(host, panel, cx))
                                })
                            });
                        crate::workspace::closed::hosted_removed(
                            state,
                            window.window_handle(),
                            dock,
                            refill,
                            cx,
                        );
                    }),
            )
        })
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

pub fn divider_on_paint(
    divider: &DividerState,
    axis: Axis,
    window: &mut Window,
    apply: impl Fn(f32, &mut App) + 'static,
) {
    if !divider.is_dragging() {
        return;
    }
    window.on_mouse_event({
        let divider = divider.clone();
        move |event: &MouseMoveEvent, phase, _, cx| {
            if !phase.bubble() || !divider.is_dragging() {
                return;
            }
            // A release outside the window never arrives; a buttonless move ends the drag.
            if event.pressed_button != Some(MouseButton::Left) {
                divider.end();
                return;
            }
            if let Some(fraction) = divider.fraction(event.position, axis) {
                apply(fraction, cx);
            }
        }
    });
    window.on_mouse_event({
        let divider = divider.clone();
        move |_: &MouseUpEvent, phase, _, _| {
            if phase.bubble() {
                divider.end();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TestAppContext, VisualTestContext};
    use rox_dock::{PanelInfo, register_panel};
    use serde_json::{Value, json};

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

    /// The four arrangements, each restoring its slots through the real `restore_slots`. Every
    /// other name falls through to the registry's InvalidPanel, which saves back what it read.
    fn window(cx: &mut TestAppContext) -> &mut VisualTestContext {
        let cx = cx.add_empty_window();
        cx.update(|_, cx| {
            for name in ["drawer", "group", "overlay", "slide"] {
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

    const KINDS: [&str; 4] = ["drawer", "group", "overlay", "slide"];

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

    /// The drawer the current build writes, captured from `roxctl panels --json` after making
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
            remove: Rc::new(move |_, _| {
                on_remove.set(on_remove.get() + 10);
                true
            }),
        }
    }

    #[gpui::test]
    fn a_child_reaches_its_host_and_counts_its_level(cx: &mut TestAppContext) {
        cx.update(|cx| {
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

            assert!(remove_hosted(id(&inner), cx));
            assert_eq!(calls.get(), 11);
            assert!(!remove_hosted(id(&inner), cx));
        });
    }
}
