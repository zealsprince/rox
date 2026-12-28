use super::*;
use crate::panels::popover;

thread_local! {
    static GRID_MENU: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Held while a canvas builds the menu of a panel on one of its grids. That panel gets its
/// neighbours through the canvas's Add Tab and Add to Canvas, which name and place the grid.
pub(crate) struct GridMenu(bool);

impl GridMenu {
    pub(crate) fn enter() -> GridMenu {
        GridMenu(GRID_MENU.replace(true))
    }
}

impl Drop for GridMenu {
    fn drop(&mut self) {
        GRID_MENU.set(self.0);
    }
}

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

    // Asked through a flag, since a tab group builds its menu mid-update and can't be read here.
    if GRID_MENU.get() {
        return menu;
    }

    // An open card has an Add Panel of its own. This one would put a tab beside the card's button.
    let carded = rox_panel_api::floating::cards(window, cx)
        .iter()
        .any(|card| composite::sits_in(owner, card.owner, cx));
    if carded {
        return menu;
    }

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
        let tabs_for_pick = tabs.clone();
        let add_picked = move |panel, window: &mut Window, cx: &mut App| {
            add_beside(&tabs_for_pick, panel, window, cx);
        };

        menu = panel_presets::built_in_heading(menu);
        for section in catalog::menu_sections() {
            match section.group {
                None => {
                    for def in section.panels {
                        menu = add_panel_item(menu, def, workspace.clone(), tabs.clone());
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
                                menu = add_panel_item(menu, def, workspace.clone(), tabs.clone());
                            }
                            menu
                        },
                    );
                }
            }
        }
        panel_presets::add_ons_and_saved(menu, dock.clone(), 0, window, cx, add_picked)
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

            let carded = popover::is_open(&old, cx);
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
            if carded {
                popover::open(&new, window, cx);
            }
            rebuilt(new, cx);
        });
    });
}

fn add_panel_item(
    menu: PopupMenu,
    def: &'static PanelDef,
    workspace: WeakEntity<Workspace>,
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
                add_beside(&tabs, panel, window, cx);
            }),
    )
}

/// A canvas puts a panel on its stage through its own Add to Canvas, so Add Panel always adds
/// beside, as a tab.
fn add_beside(
    tabs: &WeakEntity<TabPanel>,
    panel: Arc<dyn PanelView>,
    window: &mut Window,
    cx: &mut App,
) {
    if let Some(tabs) = tabs.upgrade() {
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

    pub(crate) fn run_renderer_panel(
        &mut self,
        id: &str,
        target: PanelTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.place_preset(&catalog::renderer_preset(id), target, window, cx);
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

        // The saved layout's first group can be a strip as thin as a search bar, where a new panel
        // is too short to see.
        let tabs = if let Some(tabs) = self.canvas_tabs(cx) {
            tabs
        } else if let Some(tabs) = self.dock.read(cx).largest_group(cx) {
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

pub(crate) fn register_panels(state: &AppState, workspace: WeakEntity<Workspace>, cx: &mut App) {
    let s = state.clone();
    register_panel(cx, "library", move |_, _, info, window, cx| {
        let config: LibraryConfig = panel::config_from_info(info);
        Box::new(cx.new(|cx| LibraryPanel::new(s.clone(), config, window, cx)))
    });

    macro_rules! configured {
        ($name:literal, $panel:ty) => {{
            let s = state.clone();
            register_panel(cx, $name, move |_, _, info, _, cx| {
                let config = panel::config_from_info(info);
                Box::new(cx.new(|cx| <$panel>::new(s.clone(), config, cx)))
            });
        }};
    }

    macro_rules! configured_windowed {
        ($name:literal, $panel:ty) => {{
            let s = state.clone();
            register_panel(cx, $name, move |_, _, info, window, cx| {
                let config = panel::config_from_info(info);
                Box::new(cx.new(|cx| <$panel>::new(s.clone(), config, window, cx)))
            });
        }};
    }

    let s = state.clone();
    register_panel(cx, "filter", move |_, _, info, window, cx| {
        let config: FilterConfig = panel::config_from_info(info);
        Box::new(cx.new(|cx| FilterPanel::new(s.clone(), config, window, cx)))
    });

    let s = state.clone();
    register_panel(cx, "folder tree", move |_, _, info, window, cx| {
        let config = panel::config_from_info(info);
        Box::new(cx.new(|cx| FolderTreePanel::new(s.clone(), config, window, cx)))
    });
    configured!("seek", SeekStripPanel);
    configured!("track info", TrackInfoPanel);
    configured!("status", StatusPanel);
    configured!("cover art", CoverArtPanel);
    configured!("metadata", MetadataPanel);
    configured!("lyrics", LyricsPanel);
    configured!("biography", BiographyPanel);
    configured!("output", OutputPanel);
    configured_windowed!("history", HistoryPanel);
    configured!("bookmarks", BookmarksPanel);

    configured_windowed!("stations", StationsPanel);
    configured_windowed!("source browser", SourceBrowserPanel);
    configured_windowed!("source tree", SourceTreePanel);
    configured_windowed!("queue", QueuePanel);
    configured!("queue widget", QueueWidgetPanel);
    configured!("custom controls", ControlsPanel);
    configured!("eq widget", EqWidgetPanel);
    configured!("stats widget", StatsWidgetPanel);
    configured!("health widget", HealthWidgetPanel);
    configured!("greeting", GreetingPanel);
    // The retired rating and favourite panels restore as track info cards. [compat]
    for (name, piece) in [
        ("rating", rox_panels::transport::InfoPiece::Rating),
        ("favourite", rox_panels::transport::InfoPiece::Favourite),
    ] {
        let s = state.clone();
        register_panel(cx, name, move |_, _, info, _, cx| {
            let mut config: rox_panels::transport::TrackInfoConfig = panel::config_from_info(info);
            config.items = vec![piece];
            Box::new(cx.new(|cx| TrackInfoPanel::new(s.clone(), config, cx)))
        });
    }
    configured_windowed!("playlists", PlaylistsPanel);

    macro_rules! composite {
        ($name:literal, $panel:ty) => {{
            let s = state.clone();
            let ws = workspace.clone();
            register_panel(
                cx,
                $name,
                move |dock_area, panel_state, info, window, cx| {
                    let config = panel::config_from_info(info);
                    let slots = composite::restore_slots(&dock_area, panel_state, window, cx);
                    Box::new(
                        cx.new(|cx| <$panel>::restore(s.clone(), ws.clone(), config, slots, cx)),
                    )
                },
            );
        }};
    }
    composite!("drawer", DrawerPanel);
    composite!("group", GroupPanel);
    composite!("overlay", OverlayPanel);
    // "depth" was this panel's old name; saved layouts still use it.
    composite!("depth", OverlayPanel);
    composite!("popover", PopoverPanel);
    composite!("slide", SlidePanel);
    composite!("navigation", NavigationPanel);

    let s = state.clone();
    let ws = workspace.clone();
    register_panel(cx, "canvas", move |_, _, info, window, cx| {
        let config = panel::config_from_info(info);
        Box::new(cx.new(|cx| CanvasPanel::restore(s.clone(), ws.clone(), config, window, cx)))
    });

    let s = state.clone();
    register_panel(cx, "album grid", move |_, _, info, window, cx| {
        let config: GridConfig = panel::config_from_info(info);
        Box::new(cx.new(|cx| GridPanel::new(s.clone(), config, window, cx)))
    });

    let s = state.clone();
    register_panel(cx, "artist grid", move |_, _, info, window, cx| {
        let config: ArtistGridConfig = panel::config_from_info(info);
        Box::new(cx.new(|cx| ArtistGridPanel::new(s.clone(), config, window, cx)))
    });

    let s = state.clone();
    register_panel(cx, "genre grid", move |_, _, info, window, cx| {
        let config: GenreGridConfig = panel::config_from_info(info);
        Box::new(cx.new(|cx| GenreGridPanel::new(s.clone(), config, window, cx)))
    });

    let s = state.clone();
    register_panel(cx, "art view", move |_, _, info, window, cx| {
        let config: ArtConfig = panel::config_from_info(info);
        Box::new(cx.new(|cx| ArtPanel::new(s.clone(), config, window, cx)))
    });

    let s = state.clone();
    register_panel(cx, "search", move |_, _, info, window, cx| {
        let config: SearchConfig = panel::config_from_info(info);
        Box::new(cx.new(|cx| SearchPanel::new(s.clone(), config, window, cx)))
    });
    configured!("playback", TransportPanel);
    configured!("volume", VolumePanel);
    configured!("spectrum", SpectrumPanel);
    configured!("spectrogram", SpectrogramPanel);
    configured!("oscilloscope", OscilloscopePanel);
    configured!("waveform", WaveformPanel);
    configured!("vu meter", VuPanel);

    configured!("shader", ShaderPanel);
    configured!("milkdrop", MilkdropPanel);
    configured!("renderer", crate::panels::renderer::RendererPanel);
    configured!("drag anchor", DragAnchorPanel);
    configured!("spacer", SpacerPanel);
    configured!("theme toggle", ThemeTogglePanel);

    let s = state.clone();
    let ws = workspace.clone();
    register_panel(cx, "window controls", move |_, _, info, _, cx| {
        let config: WindowControlsConfig = panel::config_from_info(info);
        Box::new(cx.new(|cx| WindowControlsPanel::new(s.clone(), ws.clone(), config, cx)))
    });
    // The retired mini toggle panel restores as window controls. [compat]
    let s = state.clone();
    let ws = workspace.clone();
    register_panel(cx, "mini toggle", move |_, _, info, _, cx| {
        let mut config: WindowControlsConfig = panel::config_from_info(info);
        config.items = vec![ControlItem::Mini];
        Box::new(cx.new(|cx| WindowControlsPanel::new(s.clone(), ws.clone(), config, cx)))
    });
    let s = state.clone();
    register_panel(cx, "menu", move |_, _, info, _, cx| {
        let config: MenuConfig = panel::config_from_info(info);
        Box::new(cx.new(|cx| MenuPanel::new(s.clone(), workspace.clone(), config, cx)))
    });
}
