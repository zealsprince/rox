use gpui::{
    App, Bounds, Context, Div, EventEmitter, FocusHandle, Focusable, KeyDownEvent, MouseButton,
    MouseDownEvent, Pixels, Point, SharedString, WeakEntity, Window, anchored, canvas, div, point,
    prelude::*, px, svg,
};
use gpui_component::menu::{PopupMenu, SubmenuAim};
use rox_design::palette::deferred;
use rox_dock::{Panel, PanelEvent, TabPanel};
use serde::{Deserialize, Serialize};

use crate::menu_hover::{HoverRow as _, MenuHover};
use crate::panel_catalog::PanelDef;
use crate::workspace::menubar::{
    NavRow, NavSlot, menu_entry_rows, nav_lit, nav_row_at, plugins_group, renderers_group,
    step_index, step_menu, subgroup_rows, submenu_rows,
};
use crate::workspace::{
    ADD_ON_PANELS, BUILT_IN_PANELS, LayoutTarget, MENUS, Menu, MenuEntry, MenuItem, PanelTarget,
    PluginPanel, RendererEntry, SAVED_PANELS, Shown, Workspace, WorkspaceTarget, addons_show,
    bar_menus, first_section, flyout_leftward, flyout_side, kept_look_label, kept_looks_show,
    menu_item_checked, menu_item_display, menu_section, panel_items, panel_menu_item, pitch_items,
    plugin_panels, plugins_show, renderer_entries, renderers_show, restore_kept_look_in_front,
    shortcut_for, signal_marked, speed_items,
};
use rox_core::settings::{self, Settings};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_api::panel::{self, AppState, PageBody, PanelChrome, PanelSettings, Query, Section};
use rox_panel_api::panel_settings;
use rox_panel_kit::{Align, align_rows, bar_control, justify};

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct MenuConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    #[serde(default)]
    pub align: Align,
}

pub struct MenuPanel {
    state: AppState,
    workspace: WeakEntity<Workspace>,
    config: MenuConfig,
    focus: FocusHandle,
    tab_panel: Option<WeakEntity<TabPanel>>,
    open_at: Option<Point<Pixels>>,
    open_top: Option<usize>,
    open_sub: Option<usize>,
    open_subgroup: Option<usize>,
    menu_surfaces: [Option<Bounds<Pixels>>; 3],
    /// Menu aim at the flyout open at each depth.
    aims: [SubmenuAim; 3],
    /// A menu has opened from the root list, so the next one needn't wait as long.
    browsing: bool,
    button_bounds: Option<Bounds<Pixels>>,
    nav_top: Option<usize>,
    nav_slot: Option<NavSlot>,
    nav_sub: Option<usize>,
    nav_group: Option<usize>,
    menu_viewport_w: Pixels,
    /// Read as a flyout opens, so the layouts flyout renders without touching settings.
    layout_names: Vec<String>,
}

impl MenuPanel {
    pub fn new(
        state: AppState,
        workspace: WeakEntity<Workspace>,
        config: MenuConfig,
        cx: &mut Context<Self>,
    ) -> Self {
        MenuPanel {
            state,
            workspace,
            config,
            focus: cx.focus_handle().tab_stop(true),
            tab_panel: None,
            open_at: None,
            open_top: None,
            open_sub: None,
            open_subgroup: None,
            menu_surfaces: [None; 3],
            aims: Default::default(),
            browsing: false,
            button_bounds: None,
            nav_top: None,
            nav_slot: None,
            nav_sub: None,
            nav_group: None,
            menu_viewport_w: Pixels::ZERO,
            layout_names: Vec::new(),
        }
    }

    // `+ use<>`: a 2024 `impl Trait` return captures every lifetime, and these mustn't borrow `cx`.
    fn menu_surface_capture(
        &self,
        level: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let view = cx.entity();
        canvas(
            move |bounds, window, cx| {
                let viewport_w = window.viewport_size().width;
                view.update(cx, |this, _| {
                    this.menu_surfaces[level] = Some(bounds);
                    this.menu_viewport_w = viewport_w;
                })
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    }

    fn flyout_left(&self, level: usize) -> bool {
        flyout_leftward(&self.menu_surfaces, level, self.menu_viewport_w)
    }

    fn open_menu(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.open_at = Some(position);
        self.browsing = false;
        self.open_top = None;
        self.open_sub = None;
        self.open_subgroup = None;
        self.nav_top = None;
        self.nav_slot = None;
        self.nav_sub = None;
        self.nav_group = None;
        window.focus(&self.focus);
        cx.notify();
    }

    fn open_from_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let at = self
            .button_bounds
            .map(|bounds| point(bounds.origin.x, bounds.bottom()))
            .unwrap_or_default();
        self.open_menu(at, window, cx);
        self.nav_top = step_menu(None, 1);
    }

    fn button_capture(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        canvas(
            move |bounds, _, cx| {
                view.update(cx, |this, _| this.button_bounds = Some(bounds));
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.clear_aims();
        self.open_at = None;
        self.open_top = None;
        self.open_sub = None;
        self.open_subgroup = None;
        self.nav_top = None;
        self.nav_slot = None;
        self.nav_sub = None;
        self.nav_group = None;
        cx.notify();
    }

    fn open_top_at(&mut self, index: usize) {
        self.open_top = Some(index);
        self.nav_top = Some(index);
        self.nav_slot = None;
        self.open_flyout(None);
    }

    fn clear_aims(&mut self) {
        for aim in &mut self.aims {
            aim.clear();
        }
    }

    fn open_flyout(&mut self, index: Option<usize>) {
        self.clear_aims();
        self.open_sub = index;
        self.nav_sub = None;
        self.open_subgroup = None;
        self.nav_group = None;

        if index.is_some() {
            self.layout_names = rox_core::settings::layouts::all(&Settings::load())
                .into_iter()
                .map(|preset| preset.name)
                .collect();
        }
    }

    /// An open menu owns the keyboard; bindings beat listeners (see `keymap::PLAYBACK`).
    fn on_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let modifiers = event.keystroke.modifiers;
        if modifiers.control || modifiers.alt || modifiers.platform || modifiers.function {
            return false;
        }
        let key = event.keystroke.key.as_str();
        if self.open_at.is_none() {
            if matches!(key, "enter" | "space" | "down") {
                self.open_from_key(window, cx);
                return true;
            }
            return false;
        }
        // The keys drop a row the pointer had waiting.
        self.clear_aims();
        match key {
            "escape" => self.nav_escape(cx),
            "up" => self.nav_step(-1, cx),
            "down" => self.nav_step(1, cx),
            "left" => self.nav_out(cx),
            "right" => self.nav_in(cx),
            "enter" | "space" => self.nav_enter(window, cx),
            _ => {}
        }
        true
    }

    fn nav_escape(&mut self, cx: &mut Context<Self>) {
        if self.open_subgroup.is_some() {
            self.open_subgroup = None;
            self.nav_group = None;
        } else if self.open_sub.is_some() {
            self.open_flyout(None);
        } else if self.open_top.is_some() {
            self.open_top = None;
            self.nav_slot = None;
        } else {
            self.close(cx);
            return;
        }
        cx.notify();
    }

    fn nav_step(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.open_subgroup.is_some() {
            self.nav_group = step_index(self.nav_group, delta, self.group_rows().len());
        } else if self.open_sub.is_some() {
            self.nav_sub = step_index(self.nav_sub, delta, self.sub_rows().len());
        } else if self.nav_slot.is_some() {
            let rows = self.menu_rows();
            let at = self
                .nav_slot
                .and_then(|slot| rows.iter().position(|(row, _)| *row == slot));
            self.nav_slot = step_index(at, delta, rows.len()).map(|i| rows[i].0);
        } else if let Some(top) = step_menu(self.nav_top, delta) {
            match self.open_top {
                Some(_) => self.open_top_at(top),
                None => self.nav_top = Some(top),
            }
        }
        cx.notify();
    }

    fn nav_out(&mut self, cx: &mut Context<Self>) {
        if self.open_subgroup.is_some() {
            self.open_subgroup = None;
            self.nav_group = None;
        } else if self.open_sub.is_some() {
            self.open_flyout(None);
        } else if self.nav_slot.is_some() {
            self.nav_slot = None;
        } else {
            self.close(cx);
            return;
        }
        cx.notify();
    }

    fn nav_in(&mut self, cx: &mut Context<Self>) {
        if self.open_subgroup.is_some() {
            return;
        }
        if self.open_sub.is_some() {
            if let Some(NavRow::Open(group)) = nav_row_at(self.sub_rows(), self.nav_sub) {
                self.open_subgroup = Some(group);
                self.nav_group = (!self.group_rows().is_empty()).then_some(0);
                cx.notify();
            }
            return;
        }
        if self.nav_slot.is_some() {
            if let Some(NavRow::Open(entry)) = self.current_row() {
                self.open_flyout(Some(entry));
                self.nav_sub = (!self.sub_rows().is_empty()).then_some(0);
                cx.notify();
            }
            return;
        }
        let Some(top) = self.nav_top.or_else(|| step_menu(None, 1)) else {
            return;
        };
        self.open_top_at(top);
        self.nav_slot = self.menu_rows().first().map(|(slot, _)| *slot);
        cx.notify();
    }

    fn nav_enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let row = if self.open_subgroup.is_some() {
            nav_row_at(self.group_rows(), self.nav_group)
        } else if self.open_sub.is_some() {
            nav_row_at(self.sub_rows(), self.nav_sub)
        } else if self.nav_slot.is_some() {
            self.current_row()
        } else {
            self.nav_in(cx);
            return;
        };
        match row {
            Some(NavRow::Run(run)) => {
                self.close(cx);
                let Some(ws) = self.workspace.upgrade() else {
                    return;
                };
                ws.update(cx, |ws, cx| ws.run_nav(run, window, cx));
            }
            Some(NavRow::Open(_)) => self.nav_in(cx),
            None => {}
        }
    }

    fn current_row(&self) -> Option<NavRow> {
        let slot = self.nav_slot?;
        self.menu_rows()
            .into_iter()
            .find(|(row, _)| *row == slot)
            .map(|(_, row)| row)
    }

    fn menu_rows(&self) -> Vec<(NavSlot, NavRow)> {
        self.open_top
            .map(|menu| menu_entry_rows(menu, Shown::live()))
            .unwrap_or_default()
    }

    fn sub_rows(&self) -> Vec<NavRow> {
        match (self.open_top, self.open_sub) {
            (Some(menu), Some(entry)) => submenu_rows(menu, entry),
            _ => Vec::new(),
        }
    }

    fn group_rows(&self) -> Vec<NavRow> {
        self.open_subgroup.map(subgroup_rows).unwrap_or_default()
    }

    fn nav_on(&self, entry: usize, row: Option<usize>) -> bool {
        self.nav_slot == Some((entry, row))
    }

    fn nav_on_sub(&self, row: usize) -> bool {
        self.nav_sub == Some(row)
    }

    fn nav_on_group(&self, group: usize) -> bool {
        matches!(
            nav_row_at(self.sub_rows(), self.nav_sub),
            Some(NavRow::Open(open)) if open == group
        )
    }

    fn nav_in_group(&self, group: usize, row: usize) -> bool {
        self.open_subgroup == Some(group) && self.nav_group == Some(row)
    }

    fn root_menu(&self, cx: &mut Context<Self>) -> Div {
        dropdown(px(160.))
            .child(self.menu_surface_capture(0, cx))
            .children(
                bar_menus()
                    .into_iter()
                    .map(|i| self.top_row(i, &MENUS[i], cx)),
            )
    }

    fn top_row(
        &self,
        index: usize,
        menu: &'static Menu,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let open = self.open_top == Some(index);
        row()
            .hover_if(self.open_top.is_none())
            .id(("menu-top", index))
            .relative()
            .justify_between()
            .when(open || self.nav_top == Some(index), nav_lit)
            .tracks_pointer(0, Some(index), cx)
            .child(rox_i18n::t!(menu.label))
            .child(chevron())
            .when(open, |d| {
                d.child(flyout_side(self.menu_flyout(menu, cx), self.flyout_left(0)).top(px(-5.)))
            })
    }

    fn menu_flyout(&self, menu: &'static Menu, cx: &mut Context<Self>) -> Div {
        dropdown(px(180.))
            .absolute()
            .child(self.menu_surface_capture(1, cx))
            .child(self.aims[0].surface())
            .children(menu.entries.iter().enumerate().map(|(i, entry)| {
                match entry {
                    MenuEntry::Item(item) => self
                        .action_row(*item, self.open_sub.is_none(), cx)
                        .id(("menu-entry", i))
                        .when(self.nav_on(i, None), nav_lit)
                        .tracks_pointer(1, None, cx)
                        .into_any_element(),
                    MenuEntry::AddonSection(_) if !addons_show() => div().into_any_element(),
                    MenuEntry::Section(label) | MenuEntry::AddonSection(label) => {
                        menu_section(label).into_any_element()
                    }
                    MenuEntry::Panels(section) => match crate::panel_catalog::live(section).group {
                        None => div()
                            .flex()
                            .flex_col()
                            .gap(px(1.))
                            .children(
                                crate::panel_catalog::live(section)
                                    .panels
                                    .iter()
                                    .enumerate()
                                    .map(|(j, def)| {
                                        self.action_row(
                                            panel_menu_item(def),
                                            self.open_sub.is_none(),
                                            cx,
                                        )
                                        .id(("panel-entry", j))
                                        .when(self.nav_on(i, Some(j)), nav_lit)
                                        .tracks_pointer(1, None, cx)
                                    }),
                            )
                            .into_any_element(),
                        Some((label, icon)) => self
                            .group_row(
                                i,
                                label,
                                icon,
                                px(160.),
                                panel_items(crate::panel_catalog::live(section).panels),
                                cx,
                            )
                            .into_any_element(),
                    },
                    MenuEntry::SpeedSubmenu { label, icon } => self
                        .group_row(i, label, icon, px(180.), speed_items(), cx)
                        .into_any_element(),
                    MenuEntry::PitchSubmenu { label, icon } => self
                        .group_row(i, label, icon, px(180.), pitch_items(), cx)
                        .into_any_element(),
                    MenuEntry::LayoutsSubmenu {
                        label,
                        icon,
                        target,
                        with_new,
                    } => self
                        .layouts_row(i, label, icon, *target, *with_new, cx)
                        .into_any_element(),
                    MenuEntry::WorkspacesSubmenu {
                        label,
                        icon,
                        target,
                        with_new,
                    } => self
                        .workspaces_row(i, label, icon, *target, *with_new, cx)
                        .into_any_element(),
                    MenuEntry::PresetsSubmenu {
                        label,
                        icon,
                        target,
                    } => self
                        .presets_row(i, label, icon, *target, cx)
                        .into_any_element(),
                    MenuEntry::PanelWindowsSubmenu { label, icon } => self
                        .panel_windows_row(i, label, icon, cx)
                        .into_any_element(),
                    MenuEntry::KeptLooksSubmenu { .. } if !kept_looks_show() => {
                        div().into_any_element()
                    }
                    MenuEntry::KeptLooksSubmenu { label, icon } => {
                        self.kept_looks_row(i, label, icon, cx).into_any_element()
                    }
                    MenuEntry::PluginsSubmenu { .. } if !plugins_show() => div().into_any_element(),
                    MenuEntry::PluginsSubmenu {
                        label,
                        icon,
                        target,
                    } => self
                        .plugins_row(i, label, icon, *target, cx)
                        .into_any_element(),
                    MenuEntry::RenderersSubmenu { .. } if !renderers_show() => {
                        div().into_any_element()
                    }
                    MenuEntry::RenderersSubmenu { label, icon } => {
                        self.renderers_row(i, label, icon, cx).into_any_element()
                    }
                }
            }))
    }

    fn action_row(&self, item: MenuItem, hoverable: bool, cx: &mut Context<Self>) -> Div {
        let action = item.action;

        let player = self.state.player.read(cx);
        let checked = menu_item_checked(action, player);
        let (is_playing, ab) = (player.is_playing(), player.ab_state());
        let sleep = player.sleep_remaining().map(|left| left.as_secs());
        let (label, item_icon) = menu_item_display(item, is_playing, ab, sleep);
        row()
            .hover_if(hoverable)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                    this.close(cx);
                    let Some(ws) = this.workspace.upgrade() else {
                        return;
                    };
                    ws.update(cx, |ws, cx| ws.run(action, window, cx));
                }),
            )
            .child(icon(item_icon))
            .child(label)
            .when_some(shortcut_for(action), |d, keys| {
                d.child(div().flex_1().min_w(px(24.))).child(
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(keys),
                )
            })
            .when(checked, |d| {
                d.child(div().flex_1().min_w(px(24.))).child(
                    svg()
                        .path(icons::CHECK)
                        .size_3()
                        .text_color(palette::text_muted()),
                )
            })
            .when(signal_marked(action), |d| {
                d.child(div().flex_1().min_w(px(24.))).child(
                    svg()
                        .path(icons::AUDIO_WAVEFORM)
                        .size_3()
                        .text_color(palette::text_faint()),
                )
            })
    }

    fn group_row(
        &self,
        index: usize,
        label: &'static str,
        icon_path: &'static str,
        width: Pixels,
        items: Vec<MenuItem>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let open = self.open_sub == Some(index);
        row()
            .hover_if(self.open_sub.is_none())
            .id(("menu-group", index))
            .relative()
            .justify_between()
            .when(open || self.nav_on(index, None), nav_lit)
            .tracks_pointer(1, Some(index), cx)
            .child(label_with_icon(icon_path, label))
            .child(chevron())
            .when(open, |d| {
                d.child(
                    flyout_side(
                        dropdown(width).absolute().child(self.aims[1].surface()),
                        self.flyout_left(1),
                    )
                    .top(px(-5.))
                    .children(items.into_iter().enumerate().map(|(row, item)| {
                        self.action_row(item, true, cx)
                            .when(self.nav_on_sub(row), nav_lit)
                    })),
                )
            })
    }

    fn layouts_row(
        &self,
        index: usize,
        label: &'static str,
        icon_path: &'static str,
        target: LayoutTarget,
        with_new: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let open = self.open_sub == Some(index);
        row()
            .hover_if(self.open_sub.is_none())
            .id(("menu-layouts", index))
            .relative()
            .justify_between()
            .when(open || self.nav_on(index, None), nav_lit)
            .tracks_pointer(1, Some(index), cx)
            .child(label_with_icon(icon_path, label))
            .child(chevron())
            .when(open, |d| {
                let presets = &self.layout_names;
                let mut flyout = flyout_side(
                    dropdown(px(180.)).absolute().child(self.aims[1].surface()),
                    self.flyout_left(1),
                )
                .top(px(-5.));
                if with_new {
                    flyout = flyout.child(self.new_row(cx).when(self.nav_on_sub(0), nav_lit));
                }
                if presets.is_empty() {
                    if !with_new {
                        flyout = flyout.child(
                            div()
                                .px(tokens::SPACE_MD)
                                .py(tokens::SPACE_XS)
                                .text_color(palette::text_muted())
                                .child(rox_i18n::t!("menu-panel-no-layouts")),
                        );
                    }
                } else {
                    flyout = flyout.children(presets.iter().enumerate().map(|(row, name)| {
                        self.preset_row(name.clone(), target, cx)
                            .when(self.nav_on_sub(row + usize::from(with_new)), nav_lit)
                    }));
                }
                d.child(flyout)
            })
    }

    fn new_row(&self, cx: &mut Context<Self>) -> Div {
        row()
            .hover_if(true)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, window, cx| {
                    this.close(cx);
                    let Some(ws) = this.workspace.upgrade() else {
                        return;
                    };
                    ws.update(cx, |ws, cx| ws.open_save_dialog(window, cx));
                }),
            )
            .child(icon(icons::PLUS))
            .child(rox_i18n::t!("menu-panel-new"))
    }

    fn preset_row(&self, name: String, target: LayoutTarget, cx: &mut Context<Self>) -> Div {
        let label = SharedString::from(name.clone());
        row()
            .hover_if(true)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                    this.close(cx);
                    let Some(ws) = this.workspace.upgrade() else {
                        return;
                    };
                    ws.update(cx, |ws, cx| ws.run_layout(name.clone(), target, cx));
                }),
            )
            .child(icon(icons::LAYOUT_DASHBOARD))
            .child(label)
    }

    fn presets_row(
        &self,
        index: usize,
        label: &'static str,
        icon_path: &'static str,
        target: PanelTarget,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let open = self.open_sub == Some(index);
        self.sub_row(index, label, icon_path, open, cx)
            .when(open, |d| {
                let presets = crate::panel_presets::saved();
                let flyout = flyout_side(
                    dropdown(px(180.)).absolute().child(self.aims[1].surface()),
                    self.flyout_left(1),
                )
                .top(px(-5.));
                d.child(if presets.is_empty() {
                    flyout.child(
                        div()
                            .px(tokens::SPACE_MD)
                            .py(tokens::SPACE_XS)
                            .text_color(palette::text_muted())
                            .child(rox_i18n::t!("menu-panel-no-presets")),
                    )
                } else {
                    flyout.children(presets.into_iter().enumerate().map(|(row, preset)| {
                        self.preset_panel_row(preset, target, cx)
                            .when(self.nav_on_sub(row), nav_lit)
                    }))
                })
            })
    }

    fn kept_looks_row(
        &self,
        index: usize,
        label: &'static str,
        icon_path: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let open = self.open_sub == Some(index);
        self.sub_row(index, label, icon_path, open, cx)
            .when(open, |d| {
                let now = settings::look_history::now();
                let flyout = flyout_side(
                    dropdown(px(240.)).absolute().child(self.aims[1].surface()),
                    self.flyout_left(1),
                )
                .top(px(-5.));
                d.child(
                    flyout.children(settings::look_history::list().into_iter().enumerate().map(
                        |(row, kept)| {
                            self.kept_look_row(kept, now, cx)
                                .when(self.nav_on_sub(row), nav_lit)
                        },
                    )),
                )
            })
    }

    fn kept_look_row(
        &self,
        kept: settings::look_history::Kept,
        now: chrono::NaiveDateTime,
        cx: &mut Context<Self>,
    ) -> Div {
        let label = kept_look_label(kept.at, now);
        let path = kept.path;
        row()
            .hover_if(true)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                    this.close(cx);
                    restore_kept_look_in_front(path.clone(), cx);
                }),
            )
            .child(icon(icons::CLOCK))
            .child(label)
    }

    fn plugins_row(
        &self,
        index: usize,
        label: &'static str,
        icon_path: &'static str,
        target: PanelTarget,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let open = self.open_sub == Some(index);
        self.sub_row(index, label, icon_path, open, cx)
            .when(open, |d| {
                let flyout = flyout_side(
                    dropdown(px(200.)).absolute().child(self.aims[1].surface()),
                    self.flyout_left(1),
                )
                .top(px(-5.));
                d.child(flyout.children(plugin_panels().into_iter().enumerate().map(
                    |(row, panel)| {
                        self.plugin_panel_row(panel, target, cx)
                            .when(self.nav_on_sub(row), nav_lit)
                    },
                )))
            })
    }

    fn renderers_row(
        &self,
        index: usize,
        label: &'static str,
        icon_path: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let open = self.open_sub == Some(index);
        self.sub_row(index, label, icon_path, open, cx)
            .when(open, |d| {
                let flyout = flyout_side(
                    dropdown(px(200.)).absolute().child(self.aims[1].surface()),
                    self.flyout_left(1),
                )
                .top(px(-5.));
                d.child(
                    flyout.children(renderer_entries().into_iter().enumerate().map(
                        |(row, entry)| {
                            self.renderer_panel_row(entry, PanelTarget::Open, cx)
                                .when(self.nav_on_sub(row), nav_lit)
                        },
                    )),
                )
            })
    }

    fn renderer_panel_row(
        &self,
        entry: RendererEntry,
        target: PanelTarget,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = entry.id;
        row()
            .hover_if(true)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                    this.close(cx);
                    let Some(ws) = this.workspace.upgrade() else {
                        return;
                    };
                    ws.update(cx, |ws, cx| ws.run_renderer_panel(&id, target, window, cx));
                }),
            )
            .child(icon(crate::panel_catalog::RENDERERS_ICON))
            .child(entry.label)
    }

    fn panel_windows_row(
        &self,
        index: usize,
        label: &'static str,
        icon_path: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let open = self.open_sub == Some(index);
        self.sub_row(index, label, icon_path, open, cx)
            .when(open, |d| {
                let presets = crate::panel_presets::saved();

                let mut flyout = flyout_side(
                    dropdown(px(180.)).absolute().child(self.aims[1].surface()),
                    self.flyout_left(1),
                )
                .top(px(-5.))
                .child(self.menu_surface_capture(2, cx))
                .child(first_section(BUILT_IN_PANELS));

                for (i, section) in crate::panel_catalog::menu_sections().enumerate() {
                    // Rows of the flyout itself close an open group, and wait like
                    // its heads do. Rows inside a group do neither.
                    let loose = section.group.is_none();
                    let hoverable = !loose || self.open_subgroup.is_none();
                    let rows = section
                        .panels
                        .iter()
                        .enumerate()
                        .map(|(row, def)| {
                            self.panel_window_row(def, hoverable, cx)
                                .when(self.nav_in_group(i + 1, row), nav_lit)
                                .when(loose, |d| d.tracks_pointer(2, None, cx))
                        })
                        .collect::<Vec<_>>();
                    flyout = match section.group {
                        None => flyout.children(rows),
                        Some((label, icon_path)) => {
                            flyout.child(self.panel_window_group(i + 1, label, icon_path, rows, cx))
                        }
                    };
                }
                let plugins = plugin_panels();
                let renderers = renderer_entries();
                if !plugins.is_empty() || !renderers.is_empty() {
                    flyout = flyout.child(menu_section(ADD_ON_PANELS));
                }
                if !plugins.is_empty() {
                    let group = plugins_group();
                    let rows = plugins
                        .into_iter()
                        .enumerate()
                        .map(|(row, panel)| {
                            self.plugin_panel_row(panel, PanelTarget::NewWindow, cx)
                                .when(self.nav_in_group(group, row), nav_lit)
                        })
                        .collect();
                    flyout = flyout.child(self.panel_window_group(
                        group,
                        crate::panel_catalog::PLUGINS_LABEL,
                        crate::panel_catalog::PLUGINS_ICON,
                        rows,
                        cx,
                    ));
                }
                if !renderers.is_empty() {
                    let group = renderers_group();
                    let rows = renderers
                        .into_iter()
                        .enumerate()
                        .map(|(row, entry)| {
                            self.renderer_panel_row(entry, PanelTarget::NewWindow, cx)
                                .when(self.nav_in_group(group, row), nav_lit)
                        })
                        .collect();
                    flyout = flyout.child(self.panel_window_group(
                        group,
                        crate::panel_catalog::RENDERERS_LABEL,
                        crate::panel_catalog::RENDERERS_ICON,
                        rows,
                        cx,
                    ));
                }
                if !presets.is_empty() {
                    flyout = flyout.child(menu_section(SAVED_PANELS));
                    let rows = presets
                        .into_iter()
                        .enumerate()
                        .map(|(row, preset)| {
                            self.preset_panel_row(preset, PanelTarget::NewWindow, cx)
                                .when(self.nav_in_group(0, row), nav_lit)
                        })
                        .collect();
                    flyout = flyout.child(self.panel_window_group(
                        0,
                        crate::panel_presets::GROUP_LABEL,
                        crate::panel_presets::GROUP_ICON,
                        rows,
                        cx,
                    ));
                }
                d.child(flyout)
            })
    }

    fn panel_window_group(
        &self,
        index: usize,
        label: &'static str,
        icon_path: &'static str,
        rows: Vec<Div>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let open = self.open_subgroup == Some(index);
        row()
            .hover_if(self.open_subgroup.is_none())
            .id(("panel-window-group", index))
            .relative()
            .justify_between()
            .when(open || self.nav_on_group(index), nav_lit)
            .tracks_pointer(2, Some(index), cx)
            .child(label_with_icon(icon_path, label))
            .child(chevron())
            .when(open, |d| {
                d.child(
                    flyout_side(
                        dropdown(px(160.)).absolute().child(self.aims[2].surface()),
                        self.flyout_left(2),
                    )
                    .top(px(-5.))
                    .children(rows),
                )
            })
    }

    fn panel_window_row(
        &self,
        def: &'static PanelDef,
        hoverable: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        row()
            .hover_if(hoverable)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                    this.close(cx);
                    let Some(ws) = this.workspace.upgrade() else {
                        return;
                    };
                    ws.update(cx, |ws, cx| ws.open_panel_window(def, window, cx));
                }),
            )
            .child(icon(def.icon))
            .child(rox_i18n::t!(def.label))
    }

    fn preset_panel_row(
        &self,
        entry: rox_core::settings::panel_presets::PresetEntry,
        target: PanelTarget,
        cx: &mut Context<Self>,
    ) -> Div {
        let icon_path = crate::panel_presets::icon_for(&entry.preset);
        let label = SharedString::from(entry.preset.name.clone());
        let scope = crate::panel_presets::save_scope(&entry.scope);
        let name = entry.preset.name;
        row()
            .hover_if(true)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                    this.close(cx);
                    let Some(ws) = this.workspace.upgrade() else {
                        return;
                    };
                    let name = name.clone();
                    ws.update(cx, |ws, cx| {
                        ws.run_panel_preset(scope, name, target, window, cx)
                    });
                }),
            )
            .child(icon(icon_path))
            .child(label)
    }

    fn plugin_panel_row(
        &self,
        panel: PluginPanel,
        target: PanelTarget,
        cx: &mut Context<Self>,
    ) -> Div {
        let (plugin, key) = (panel.plugin, panel.key);
        row()
            .hover_if(true)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                    this.close(cx);
                    let Some(ws) = this.workspace.upgrade() else {
                        return;
                    };
                    ws.update(cx, |ws, cx| {
                        ws.run_plugin_panel(&plugin, &key, target, window, cx)
                    });
                }),
            )
            .child(icon(panel.icon))
            .child(div().flex_1().child(panel.label))
            .children(panel.trailing.map(|name| {
                div()
                    .text_xs()
                    .text_color(palette::text_faint())
                    .child(name)
            }))
    }

    fn sub_row(
        &self,
        index: usize,
        label: &'static str,
        icon_path: &'static str,
        open: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        row()
            .hover_if(self.open_sub.is_none())
            .id(("menu-entry", index))
            .relative()
            .justify_between()
            .when(open || self.nav_on(index, None), nav_lit)
            .tracks_pointer(1, Some(index), cx)
            .child(label_with_icon(icon_path, label))
            .child(chevron())
    }

    fn workspaces_row(
        &self,
        index: usize,
        label: &'static str,
        icon_path: &'static str,
        target: WorkspaceTarget,
        with_new: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let open = self.open_sub == Some(index);
        row()
            .hover_if(self.open_sub.is_none())
            .id(("menu-workspaces", index))
            .relative()
            .justify_between()
            .when(open || self.nav_on(index, None), nav_lit)
            .tracks_pointer(1, Some(index), cx)
            .child(label_with_icon(icon_path, label))
            .child(chevron())
            .when(open, |d| {
                let mut entries = crate::workspaces::all();
                if target == WorkspaceTarget::Overwrite {
                    entries.retain(|entry| !entry.builtin);
                }
                let mut flyout = flyout_side(
                    dropdown(px(180.)).absolute().child(self.aims[1].surface()),
                    self.flyout_left(1),
                )
                .top(px(-5.));
                if with_new {
                    flyout =
                        flyout.child(self.new_workspace_row(cx).when(self.nav_on_sub(0), nav_lit));
                }
                if entries.is_empty() {
                    if !with_new {
                        flyout = flyout.child(
                            div()
                                .px(tokens::SPACE_MD)
                                .py(tokens::SPACE_XS)
                                .text_color(palette::text_muted())
                                .child(rox_i18n::t!("menu-panel-no-workspaces")),
                        );
                    }
                } else {
                    flyout =
                        flyout.children(entries.into_iter().enumerate().map(|(row, entry)| {
                            self.workspace_row(entry.name, entry.title, entry.builtin, target, cx)
                                .when(self.nav_on_sub(row + usize::from(with_new)), nav_lit)
                        }));
                }
                d.child(flyout)
            })
    }

    fn new_workspace_row(&self, cx: &mut Context<Self>) -> Div {
        row()
            .hover_if(true)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, window, cx| {
                    this.close(cx);
                    let Some(ws) = this.workspace.upgrade() else {
                        return;
                    };
                    ws.update(cx, |ws, cx| ws.open_save_workspace_dialog(window, cx));
                }),
            )
            .child(icon(icons::PLUS))
            .child(rox_i18n::t!("menu-panel-new"))
    }

    fn workspace_row(
        &self,
        name: String,
        title: gpui::SharedString,
        builtin: bool,
        target: WorkspaceTarget,
        cx: &mut Context<Self>,
    ) -> Div {
        let label = title;
        row()
            .hover_if(true)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                    this.close(cx);
                    let Some(ws) = this.workspace.upgrade() else {
                        return;
                    };
                    ws.update(cx, |ws, cx| ws.run_workspace(name.clone(), target, cx));
                }),
            )
            .child(icon(icons::GALLERY))
            .child(label)
            .when(builtin, |d| {
                d.child(div().flex_1().min_w(px(24.))).child(
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(rox_i18n::t!("menu-panel-built-in")),
                )
            })
    }

    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        panel::chrome_bar(
            div()
                .flex()
                .items_center()
                .map(|d| justify(d, self.config.align))
                .px(tokens::SPACE_MD)
                .child(bar_control(
                    div()
                        .relative()
                        .size(px(24.))
                        .rounded(tokens::RADIUS)
                        .children(rox_panel_kit::ui::control_edge(tokens::RADIUS))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|d| d.bg(palette::bg_control_hover()))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, event: &MouseDownEvent, window, cx| {
                                this.open_menu(event.position, window, cx);
                            }),
                        )
                        .child(self.button_capture(cx))
                        .child(
                            svg()
                                .path(icons::MENU)
                                .size(px(14.))
                                .text_color(palette::text_muted()),
                        ),
                ))
                // Only the root defers: nesting a defer panics.
                .when_some(self.open_at, |d, position| {
                    d.child(
                        deferred(
                            anchored().child(
                                div()
                                    .w(window.bounds().size.width)
                                    .h(window.bounds().size.height)
                                    .occlude()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _: &MouseDownEvent, _, cx| {
                                            this.close(cx)
                                        }),
                                    )
                                    .child(
                                        anchored()
                                            .position(position)
                                            .snap_to_window_with_margin(px(8.))
                                            .child(self.root_menu(cx)),
                                    ),
                            ),
                        )
                        .with_priority(1),
                    )
                }),
        )
    }
}

fn dropdown(min_w: Pixels) -> Div {
    div()
        .min_w(min_w)
        .flex()
        .flex_col()
        // gpui counts both edges of a row as inside it, so rows that touch are both
        // hovered on the line between them.
        .gap(px(1.))
        .py(tokens::SPACE_XS)
        .bg(palette::bg_menu_opaque())
        .border_1()
        .border_color(palette::border_light())
        .shadow_md()
        .occlude()
}

fn row() -> Div {
    div()
        .px(tokens::SPACE_MD)
        .py(tokens::SPACE_XS)
        .cursor_pointer()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_SM)
}

fn icon(path: &'static str) -> impl IntoElement {
    svg()
        .path(path)
        .size_3p5()
        .text_color(palette::text_muted())
}

fn chevron() -> impl IntoElement {
    svg()
        .path(icons::CHEVRON_RIGHT)
        .size_3()
        .text_color(palette::text_muted())
}

fn label_with_icon(icon_path: &'static str, label: &'static str) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_SM)
        .child(icon(icon_path))
        .child(rox_i18n::t!(label))
}

impl PanelSettings for MenuPanel {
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

    fn pages(&self) -> &'static [(&'static str, &'static str)] {
        &[("Layout", icons::ALIGN_LEFT)]
    }

    fn page_body(
        &mut self,
        _page: &'static str,
        q: &Query,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageBody {
        PageBody::new().section(Section::bare(q, |rows| {
            align_rows(
                rows,
                self.config.align,
                |this: &mut Self, align, cx| {
                    this.config.align = align;
                    cx.notify();
                },
                cx,
            )
        }))
    }
}

impl Render for MenuPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = self.config.chrome.clone();

        let focus = self.focus.clone();
        // Carve-outs the bare playback chords respect: without them space plays and arrows seek.
        let context = if self.open_at.is_some() {
            "MenuNav"
        } else {
            rox_panel_kit::ui::CONTROL_CONTEXT
        };
        panel::themed_bar(&chrome, || {
            self.body(window, cx)
                .track_focus(&focus)
                .key_context(context)
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if this.on_key(event, window, cx) {
                        cx.stop_propagation();
                    }
                }))
        })
    }
}

impl EventEmitter<PanelEvent> for MenuPanel {}

impl Focusable for MenuPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for MenuPanel {
    fn panel_name(&self) -> &'static str {
        "menu"
    }

    rox_panel_api::opens_settings!();

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        panel::title_text(
            self.config.chrome.title.as_deref(),
            rox_i18n::t!("menu-panel-title"),
        )
    }

    rox_panel_api::chrome_panel!();

    fn inner_padding(&self, _cx: &App) -> bool {
        false
    }

    fn min_size(&self, _cx: &App) -> gpui::Size<Pixels> {
        rox_panel_api::panel::chrome_min_size(
            &self.config.chrome,
            gpui::size(px(48.), rox_dock::resizable::PANEL_MIN_SIZE),
        )
    }

    fn on_added_to(
        &mut self,
        tab_panel: WeakEntity<TabPanel>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tab_panel = Some(tab_panel.clone());
        self.state
            .tab_hosts
            .update(cx, |hosts, _| hosts.report(tab_panel));
    }

    fn on_removed(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        self.tab_panel = None;
    }

    fn dropdown_menu(
        &mut self,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        let menu = panel_settings::rename_item(
            menu,
            &cx.entity(),
            self,
            self.tab_panel.clone(),
            window,
            cx,
        );
        let menu = panel_settings::settings_item(menu, &cx.entity(), cx);
        let menu = panel::duplicate_item(
            menu,
            &cx.entity(),
            self.tab_panel.clone(),
            |this, _window, cx| {
                let (state, workspace, config) = {
                    let panel = this.read(cx);
                    (
                        panel.state.clone(),
                        panel.workspace.clone(),
                        panel.config.clone(),
                    )
                };
                MenuPanel::new(state, workspace, config, cx)
            },
        );
        panel::popout_item(
            menu,
            &cx.entity(),
            self.tab_panel.clone(),
            self.state.clone(),
            window,
        )
    }
}

impl MenuHover for MenuPanel {
    fn aim(&mut self, depth: usize) -> &mut SubmenuAim {
        &mut self.aims[depth]
    }

    fn open_row(&self, depth: usize) -> Option<usize> {
        match depth {
            0 => self.open_top,
            1 => self.open_sub,
            _ => self.open_subgroup,
        }
    }

    fn set_open_row(&mut self, depth: usize, row: Option<usize>) {
        match (depth, row) {
            (0, Some(top)) => self.open_top_at(top),
            (0, None) => {
                self.open_flyout(None);
                self.open_top = None;
                // Or the row it left stays lit.
                self.nav_top = None;
                self.nav_slot = None;
            }
            (1, _) => self.open_flyout(row),
            _ => {
                self.clear_aims();
                self.open_subgroup = row;
                self.nav_group = None;
            }
        }
    }

    fn switching(&mut self, depth: usize, _: Option<usize>) {
        self.browsing |= depth == 0 && self.open_top.is_some();
    }

    fn first_open(&self, depth: usize) -> bool {
        depth == 0 && !self.browsing
    }
}
