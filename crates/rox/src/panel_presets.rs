use std::sync::Arc;

use gpui::{App, Context, WeakEntity, Window};
use gpui_component::Icon;
use gpui_component::menu::{PopupMenu, PopupMenuItem};

use rox_core::settings::panel_presets::{PresetEntry, PresetScope, SaveScope};
use rox_core::settings::{PanelPreset, Settings};
use rox_design::assets::icons;
use rox_dock::{DockArea, PanelInfo, PanelRegistry, PanelState, PanelView};

use crate::composite;
use crate::panel_catalog::{self as catalog, PanelPlacement};

pub(crate) const GROUP_LABEL: &str = "menu-panels-presets";
pub(crate) const GROUP_ICON: &str = icons::COPY;

pub(crate) fn saved() -> Vec<PresetEntry> {
    rox_core::settings::panel_presets::listed(&Settings::load())
}

pub(crate) fn save_scope(scope: &PresetScope) -> SaveScope {
    match scope {
        PresetScope::Global => SaveScope::Global,
        _ => SaveScope::Workspace,
    }
}

pub(crate) fn icon_for(preset: &PanelPreset) -> &'static str {
    preset
        .panel_name()
        .and_then(catalog::def_for)
        .map(|def| def.icon)
        .unwrap_or(GROUP_ICON)
}

pub(crate) fn placement_for(preset: &PanelPreset) -> PanelPlacement {
    preset
        .panel_name()
        .and_then(catalog::def_for)
        .map(|def| def.placement)
        .unwrap_or(PanelPlacement::Center)
}

pub(crate) fn is_arrangement(preset: &PanelPreset) -> bool {
    preset
        .panel_name()
        .and_then(catalog::section_for)
        .is_some_and(catalog::is_arrangement)
}

/// `crate::composite::Nesting` held around this decides how deep an arrangement preset can go.
pub(crate) fn build(
    preset: &PanelPreset,
    dock: WeakEntity<DockArea>,
    window: &mut Window,
    cx: &mut App,
) -> Option<Arc<dyn PanelView>> {
    let state: PanelState = match serde_json::from_value(preset.panel.clone()) {
        Ok(state) => state,
        Err(e) => {
            log::warn!("panel presets: {} did not parse: {e}", preset.name);
            return None;
        }
    };
    let info = state.info.clone();

    if !matches!(info, PanelInfo::Panel(_)) {
        log::warn!(
            "panel presets: {} holds a container, not a panel",
            preset.name
        );
        return None;
    }
    Some(PanelRegistry::build_panel(&state.panel_name, dock, &state, &info, window, cx).into())
}

pub(crate) fn build_named(
    scope: SaveScope,
    name: &str,
    dock: WeakEntity<DockArea>,
    level: usize,
    window: &mut Window,
    cx: &mut App,
) -> Option<Arc<dyn PanelView>> {
    let preset = rox_core::settings::panel_presets::resolve_in(&Settings::load(), scope, name)?;
    let _nesting = composite::Nesting::enter(level);
    build(&preset, dock, window, cx)
}

/// Whether a preset can land at `level`: an arrangement can't sit past the nesting cap.
pub(crate) fn fits(preset: &PanelPreset, level: usize) -> bool {
    !is_arrangement(preset) || composite::nests_at(level)
}

/// A picker opens on Built-in Panels like the Panels menu. Composition is a window, so a picker
/// that places a panel has no row for it.
pub(crate) fn built_in_heading(menu: PopupMenu) -> PopupMenu {
    crate::workspace::popup_section(menu, crate::workspace::BUILT_IN_PANELS)
}

/// The rest of a picker in the Panels menu's order: Add-on Panels over Plugins and Renderers,
/// then Saved over Presets, each heading only when something sits under it.
pub(crate) fn add_ons_and_saved(
    menu: PopupMenu,
    dock: WeakEntity<DockArea>,
    level: usize,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
    on_pick: impl Fn(Arc<dyn PanelView>, &mut Window, &mut App) + Clone + 'static,
) -> PopupMenu {
    let mut menu = add_ons(menu, dock.clone(), level, window, cx, on_pick.clone());

    if !saved().is_empty() {
        menu = crate::workspace::popup_section(menu, crate::workspace::SAVED_PANELS);
    }
    pick_submenu(menu, dock, level, window, cx, on_pick)
}

/// Add-on Panels over Plugins and Renderers, the heading only when something sits under it.
pub(crate) fn add_ons(
    mut menu: PopupMenu,
    dock: WeakEntity<DockArea>,
    level: usize,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
    on_pick: impl Fn(Arc<dyn PanelView>, &mut Window, &mut App) + Clone + 'static,
) -> PopupMenu {
    if crate::workspace::addons_show() {
        menu = crate::workspace::popup_section(menu, crate::workspace::ADD_ON_PANELS);
    }
    menu = plugins_submenu(menu, dock.clone(), level, window, cx, on_pick.clone());
    renderers_submenu(menu, dock, level, window, cx, on_pick)
}

pub(crate) fn pick_submenu(
    menu: PopupMenu,
    dock: WeakEntity<DockArea>,
    level: usize,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
    on_pick: impl Fn(Arc<dyn PanelView>, &mut Window, &mut App) + Clone + 'static,
) -> PopupMenu {
    let presets = saved();
    if presets.is_empty() {
        return menu;
    }
    menu.submenu_with_icon(
        Some(Icon::default().path(GROUP_ICON)),
        rox_i18n::t!(GROUP_LABEL),
        window,
        cx,
        move |mut menu, _, _| {
            let mut too_deep = false;
            for PresetEntry { scope, preset } in &presets {
                let item = PopupMenuItem::new(preset.name.clone())
                    .icon(Icon::default().path(icon_for(preset)));
                if !fits(preset, level) {
                    too_deep = true;
                    menu = menu.item(item.disabled(true));
                    continue;
                }
                let (scope, name) = (save_scope(scope), preset.name.clone());
                let dock = dock.clone();
                let on_pick = on_pick.clone();
                menu = menu.item(item.on_click(move |_, window, cx| {
                    if let Some(panel) = build_named(scope, &name, dock.clone(), level, window, cx)
                    {
                        on_pick(panel, window, cx);
                    }
                }));
            }
            if too_deep {
                menu = composite::too_deep_note(menu);
            }
            menu
        },
    )
}

pub(crate) fn plugins_submenu(
    menu: PopupMenu,
    dock: WeakEntity<DockArea>,
    level: usize,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
    on_pick: impl Fn(Arc<dyn PanelView>, &mut Window, &mut App) + Clone + 'static,
) -> PopupMenu {
    let sections = catalog::plugin_sections();
    if sections.is_empty() {
        return menu;
    }

    menu.submenu_with_icon(
        Some(Icon::default().path(catalog::PLUGINS_ICON)),
        rox_i18n::t!(catalog::PLUGINS_LABEL),
        window,
        cx,
        move |mut menu, window, cx| {
            let too_deep = sections
                .iter()
                .any(|section| section.single() && !fits(&section.presets[0], level));
            for section in &sections {
                if section.single() {
                    let item = PopupMenuItem::new(section.label.clone())
                        .icon(Icon::default().path(catalog::PLUGINS_ICON));
                    menu = plugin_entry(
                        menu,
                        item,
                        &section.plugin,
                        &section.presets[0],
                        dock.clone(),
                        level,
                        on_pick.clone(),
                    );
                    continue;
                }

                let plugin = section.plugin.clone();
                let presets = section.presets.clone();
                let dock = dock.clone();
                let on_pick = on_pick.clone();
                menu = menu.submenu_with_icon(
                    Some(Icon::default().path(catalog::PLUGINS_ICON)),
                    section.label.clone(),
                    window,
                    cx,
                    move |mut menu, _, _| {
                        for preset in &presets {
                            let item = PopupMenuItem::new(catalog::entry_label(preset))
                                .icon(Icon::default().path(icon_for(preset)));
                            menu = plugin_entry(
                                menu,
                                item,
                                &plugin,
                                preset,
                                dock.clone(),
                                level,
                                on_pick.clone(),
                            );
                        }
                        if presets.iter().any(|preset| !fits(preset, level)) {
                            menu = composite::too_deep_note(menu);
                        }
                        menu
                    },
                );
            }
            if too_deep {
                menu = composite::too_deep_note(menu);
            }
            menu
        },
    )
}

/// Renderers as the Panels menu lists them: one entry per ready renderer, opening a panel
/// already set to it.
pub(crate) fn renderers_submenu(
    menu: PopupMenu,
    dock: WeakEntity<DockArea>,
    level: usize,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
    on_pick: impl Fn(Arc<dyn PanelView>, &mut Window, &mut App) + Clone + 'static,
) -> PopupMenu {
    let renderers = crate::workspace::renderer_entries();
    if renderers.is_empty() {
        return menu;
    }

    menu.submenu_with_icon(
        Some(Icon::default().path(catalog::RENDERERS_ICON)),
        rox_i18n::t!(catalog::RENDERERS_LABEL),
        window,
        cx,
        move |mut menu, _, _| {
            for entry in &renderers {
                let item = PopupMenuItem::new(entry.label.clone())
                    .icon(Icon::default().path(catalog::RENDERERS_ICON));
                let (id, dock, on_pick) = (entry.id.clone(), dock.clone(), on_pick.clone());

                menu = menu.item(item.on_click(move |_, window, cx| {
                    let _nesting = composite::Nesting::enter(level);
                    let preset = catalog::renderer_preset(&id);
                    if let Some(panel) = build(&preset, dock.clone(), window, cx) {
                        on_pick(panel, window, cx);
                    }
                }));
            }
            menu
        },
    )
}

fn plugin_entry(
    menu: PopupMenu,
    item: PopupMenuItem,
    plugin: &str,
    preset: &PanelPreset,
    dock: WeakEntity<DockArea>,
    level: usize,
    on_pick: impl Fn(Arc<dyn PanelView>, &mut Window, &mut App) + 'static,
) -> PopupMenu {
    if !fits(preset, level) {
        return menu.item(item.disabled(true));
    }

    let (plugin, key) = (plugin.to_string(), preset.name.clone());
    menu.item(item.on_click(move |_, window, cx| {
        let Some(preset) = catalog::plugin_preset(&plugin, &key) else {
            return;
        };
        let _nesting = composite::Nesting::enter(level);
        if let Some(panel) = build(&preset, dock.clone(), window, cx) {
            on_pick(panel, window, cx);
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_group_label_is_a_message_key() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        assert!(rox_i18n::try_translate(GROUP_LABEL).is_some());
        assert!(rox_i18n::try_translate(catalog::PLUGINS_LABEL).is_some());
    }

    #[test]
    fn a_dump_round_trips_through_a_preset() {
        let dump = PanelState {
            panel_name: "spectrum".into(),
            children: Vec::new(),
            info: PanelInfo::Panel(serde_json::json!({ "bars": 64 })),
        };
        let preset = PanelPreset {
            name: "Scope".into(),
            panel: serde_json::to_value(&dump).expect("a dump serializes"),
        };
        assert_eq!(preset.panel_name(), Some("spectrum"));
        assert_eq!(icon_for(&preset), icons::AUDIO_LINES);
        assert!(matches!(placement_for(&preset), PanelPlacement::Bottom));
        assert!(!is_arrangement(&preset));

        let back: PanelState = serde_json::from_value(preset.panel).expect("and parses back");
        assert_eq!(back.panel_name, "spectrum");
        assert_eq!(
            back.info,
            PanelInfo::Panel(serde_json::json!({ "bars": 64 }))
        );
    }

    #[test]
    fn a_composite_preset_reads_as_one() {
        let preset = PanelPreset {
            name: "Split".into(),
            panel: serde_json::json!({ "panel_name": "group" }),
        };
        assert!(is_arrangement(&preset));
    }
}
