use super::*;

pub(crate) fn add_panel_submenu(
    menu: PopupMenu,
    owner: EntityId,
    tab_panel: Option<WeakEntity<TabPanel>>,
    window: &mut Window,
    cx: &mut App,
) -> PopupMenu {
    let Some(tabs) = tab_panel else {
        return menu;
    };
    let handle = window.window_handle();
    let Some(entity) = cx
        .default_global::<WorkspaceWindows>()
        .open
        .iter()
        .find(|w| w.handle == handle)
        .and_then(|w| typed_workspace(&w.workspace))
    else {
        return menu;
    };
    let dock = entity.read(cx).dock.downgrade();
    let workspace = entity.downgrade();
    let submenu = PopupMenu::build(window, cx, move |mut menu, window, cx| {
        let tabs_for_preset = tabs.clone();
        let workspace_for_preset = workspace.clone();
        menu = panel_presets::pick_submenu(
            menu,
            dock.clone(),
            0,
            window,
            cx,
            move |panel, window, cx| {
                add_beside(
                    &workspace_for_preset,
                    owner,
                    &tabs_for_preset,
                    panel,
                    window,
                    cx,
                );
            },
        );
        let tabs_for_plugin = tabs.clone();
        let workspace_for_plugin = workspace.clone();
        let add_plugin_panel = move |panel, window: &mut Window, cx: &mut App| {
            add_beside(
                &workspace_for_plugin,
                owner,
                &tabs_for_plugin,
                panel,
                window,
                cx,
            );
        };
        for section in catalog::sections() {
            match section.group {
                None => {
                    for def in section.panels {
                        menu = add_panel_item(menu, def, workspace.clone(), owner, tabs.clone());
                    }
                }
                Some((label, icon)) => {
                    let workspace = workspace.clone();
                    let tabs = tabs.clone();
                    menu = menu.submenu_with_icon(
                        Some(Icon::default().path(icon)),
                        rox_i18n::t!(label),
                        window,
                        cx,
                        move |mut menu, _, _| {
                            for def in section.panels {
                                menu = add_panel_item(
                                    menu,
                                    def,
                                    workspace.clone(),
                                    owner,
                                    tabs.clone(),
                                );
                            }
                            menu
                        },
                    );
                }
            }
        }
        panel_presets::plugins_submenu(menu, dock.clone(), 0, window, cx, add_plugin_panel)
    });
    menu.separator().item(
        gpui_component::menu::PopupMenuItem::submenu(
            rox_i18n::t!("workspace-context-add-panel"),
            submenu,
        )
        .icon(Icon::default().path(icons::PLUS)),
    )
}

pub(crate) fn apply_panel_preset(
    old: Arc<dyn PanelView>,
    apply: PresetApply,
    state: AppState,
    rebuilt: Rebuilt,
    cx: &mut App,
) {
    let PresetApply {
        state: preset,
        named,
    } = apply;
    let old_id = old.view().entity_id();
    let tab_slot = state
        .tab_hosts
        .read(cx)
        .groups()
        .into_iter()
        .find_map(|tabs| {
            let ix = tabs
                .read(cx)
                .panels()
                .iter()
                .position(|hosted| hosted.view().entity_id() == old_id)?;
            Some((tabs, ix))
        });
    if tab_slot.is_none() && !composite::hosts(old_id, cx) {
        log::debug!(
            "panel presets: nothing holds {} to apply {} into",
            old.panel_name(cx),
            preset.name
        );
        return;
    }

    let level = composite::level(old_id, cx);
    let hosts = state.tab_hosts.entity_id();
    let host = cx
        .default_global::<WorkspaceWindows>()
        .open
        .iter()
        .find(|w| w.state.tab_hosts.entity_id() == hosts)
        .map(|w| (w.handle, w.workspace.clone()));
    let Some((handle, workspace)) = host else {
        log::debug!("panel presets: no workspace hosts {}", preset.name);
        return;
    };

    cx.defer(move |cx| {
        let _ = handle.update(cx, |_, window, cx| {
            let Some(workspace) = typed_workspace(&workspace) else {
                return;
            };
            let dock = workspace.read(cx).dock.downgrade();
            let built = {
                let _nesting = composite::Nesting::enter(level);
                panel_presets::build(&preset, dock, window, cx)
            };
            let Some(new) = built else {
                return;
            };

            let swapped = match &tab_slot {
                // Insert before remove: a group emptied even for a moment leaves its stack.
                Some((tabs, ix)) => tabs.update(cx, |tabs, cx| {
                    tabs.insert_panel_at(new.clone(), *ix, window, cx);
                    let old = tabs
                        .panels()
                        .iter()
                        .find(|hosted| hosted.view().entity_id() == old_id)
                        .cloned();
                    match old {
                        Some(old) => {
                            rox_dock::unrecorded(|| tabs.remove_panel(old, window, cx));
                            true
                        }
                        None => false,
                    }
                }),
                None => composite::replace_hosted(old_id, new.clone(), cx),
            };
            if !swapped {
                log::debug!(
                    "panel presets: {} left its slot before {} applied",
                    old_id,
                    preset.name
                );
                return;
            }

            let named = named.map(|preset| PanelPreset {
                panel: serde_json::to_value(new.dump(cx)).unwrap_or(preset.panel),
                ..preset
            });
            rox_panel_api::panel_settings::note_preset_apply(
                old_id,
                new.view().entity_id(),
                named,
                cx,
            );
            rebuilt(new, cx);
        });
    });
}

fn add_panel_item(
    menu: PopupMenu,
    def: &'static PanelDef,
    workspace: WeakEntity<Workspace>,
    owner: EntityId,
    tabs: WeakEntity<TabPanel>,
) -> PopupMenu {
    let item = if catalog::supports_signals(def) {
        gpui_component::menu::PopupMenuItem::element(move |_, _| {
            div()
                .flex()
                .flex_1()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_SM)
                .child(div().flex_1().child(rox_i18n::t!(def.label)))
                .child(
                    svg()
                        .path(icons::AUDIO_WAVEFORM)
                        .size_3()
                        .text_color(palette::text_faint()),
                )
        })
    } else {
        gpui_component::menu::PopupMenuItem::new(rox_i18n::t!(def.label))
    };
    menu.item(
        item.icon(Icon::default().path(def.icon))
            .on_click(move |_, window, cx| {
                let Some(ws) = workspace.upgrade() else {
                    return;
                };
                let state = ws.read(cx).state.clone();
                let panel = (def.build)(&state, workspace.clone(), window, cx);
                add_beside(&workspace, owner, &tabs, panel, window, cx);
            }),
    )
}

/// Only the active canvas's own menu fills its picked empty grid. Any other panel's adds beside it.
fn add_beside(
    workspace: &WeakEntity<Workspace>,
    owner: EntityId,
    tabs: &WeakEntity<TabPanel>,
    panel: Arc<dyn PanelView>,
    window: &mut Window,
    cx: &mut App,
) {
    let panel = match workspace.upgrade() {
        Some(ws) if crate::panels::canvas::is_active(owner) => {
            ws.update(cx, |ws, cx| ws.add_to_selected_grid(panel, window, cx))
        }
        _ => Some(panel),
    };

    if let (Some(panel), Some(tabs)) = (panel, tabs.upgrade()) {
        tabs.update(cx, |tabs, cx| tabs.add_panel(panel, window, cx));
    }
}

impl Workspace {
    pub(crate) fn run_panel_preset(
        &mut self,
        scope: SaveScope,
        name: String,
        target: PanelTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(preset) =
            rox_core::settings::panel_presets::resolve_in(&Settings::load(), scope, &name)
        else {
            return;
        };
        self.place_preset(&preset, target, window, cx);
    }

    pub(crate) fn run_plugin_panel(
        &mut self,
        plugin: &str,
        name: &str,
        target: PanelTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(preset) = catalog::plugin_preset(plugin, name) else {
            return;
        };
        self.place_preset(&preset, target, window, cx);
    }

    fn place_preset(
        &mut self,
        preset: &rox_core::settings::PanelPreset,
        target: PanelTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dock = self.dock.downgrade();
        let Some(panel) = panel_presets::build(preset, dock, window, cx) else {
            return;
        };

        match target {
            PanelTarget::Open => match panel_presets::placement_for(preset) {
                PanelPlacement::Center => self.add_center(panel, window, cx),
                PanelPlacement::Bottom => self.add_bottom(panel, window, cx),
                PanelPlacement::Top => self.add_top(panel, window, cx),
            },
            PanelTarget::NewWindow => panel::open_panel_window(panel, self.state.clone(), cx),
        }
    }

    pub(crate) fn open_panel_window(
        &mut self,
        def: &'static PanelDef,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let panel = (def.build)(&self.state, cx.entity().downgrade(), window, cx);
        panel::open_panel_window(panel, self.state.clone(), cx);
    }
}

impl Workspace {
    fn add_to_selected_grid(
        &self,
        panel: Arc<dyn PanelView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Arc<dyn PanelView>> {
        let Some(tabs) = crate::panels::canvas::selected_empty_grid(self, cx) else {
            return Some(panel);
        };

        tabs.update(cx, |tabs, cx| tabs.add_panel(panel, window, cx));
        None
    }

    pub(super) fn add_center(
        &mut self,
        panel: Arc<dyn PanelView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(panel) = self.add_to_selected_grid(panel, window, cx) else {
            return;
        };

        let tabs = if let Some(tabs) = self.canvas_tabs(cx) {
            tabs
        } else if self.center_tabs.read(cx).visible(cx) {
            self.center_tabs.clone()
        } else {
            match self.state.tab_hosts.read(cx).last_live(cx) {
                Some(tabs) => tabs,
                _ => {
                    let tabs_view: Arc<dyn PanelView> = Arc::new(self.center_tabs.clone());
                    let weak_dock = self.dock.downgrade();
                    self.stack.update(cx, |stack, cx| {
                        stack.insert_panel_before(tabs_view, 0, None, weak_dock, window, cx);
                    });
                    self.center_tabs.clone()
                }
            }
        };
        tabs.update(cx, |tabs, cx| tabs.add_panel(panel, window, cx));
    }

    pub(super) fn add_bottom(
        &mut self,
        panel: Arc<dyn PanelView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(panel) = self.add_to_selected_grid(panel, window, cx) else {
            return;
        };

        let weak_dock = self.dock.downgrade();

        let row: Arc<dyn PanelView> = Arc::new(self.bottom_stack.clone());
        self.stack.update(cx, |stack, cx| {
            stack.add_panel(
                row,
                Some(px(TRANSPORT_ROW_H)),
                weak_dock.clone(),
                window,
                cx,
            );
        });
        let (_, tabs) = tabs_item(vec![panel], &weak_dock, window, cx);
        self.bottom_stack.update(cx, |stack, cx| {
            stack.add_panel(Arc::new(tabs), None, weak_dock, window, cx);
        });
    }

    pub(super) fn add_top(
        &mut self,
        panel: Arc<dyn PanelView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(panel) = self.add_to_selected_grid(panel, window, cx) else {
            return;
        };

        let weak_dock = self.dock.downgrade();
        let (_, tabs) = tabs_item(vec![panel], &weak_dock, window, cx);
        self.stack.update(cx, |stack, cx| {
            stack.insert_panel_before(
                Arc::new(tabs),
                0,
                Some(px(SEARCH_BAR_H)),
                weak_dock,
                window,
                cx,
            );
        });
    }
}
