//! AppKit never re-reads the native bar, so anything that changes a label calls [`rebuild`] again.

use super::*;

#[cfg(target_os = "macos")]
static MENU_PLAYING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(target_os = "macos")]
pub(crate) fn sync_playback(playing: bool, cx: &mut App) {
    if MENU_PLAYING.swap(playing, std::sync::atomic::Ordering::Relaxed) != playing {
        rebuild(cx);
    }
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn sync_playback(_playing: bool, _cx: &mut App) {}

#[cfg(target_os = "macos")]
pub(crate) fn rebuild(cx: &mut App) {
    let playing = MENU_PLAYING.load(std::sync::atomic::Ordering::Relaxed);
    let menus = MENUS
        .iter()
        .enumerate()
        .map(|(i, menu)| gpui::Menu {
            name: rox_i18n::t!(menu.label),
            items: if menu_shows(i) {
                menu.entries
                    .iter()
                    .flat_map(|entry| entry_items(entry, playing))
                    .collect()
            } else {
                gated_items(menu, playing)
            },
        })
        .collect();
    cx.set_menus(menus);
}

#[cfg(target_os = "macos")]
fn gated_items(menu: &'static Menu, playing: bool) -> Vec<gpui::MenuItem> {
    let switch = MenuItem {
        label: "menu-design-mode",
        icon: icons::LAYOUT_DASHBOARD,
        action: MenuAction::ToggleDesignMode,
    };

    menu.entries
        .iter()
        .filter_map(|entry| match entry {
            MenuEntry::Item(item) if !matches!(item.action, MenuAction::PickColor) => {
                Some(item_group(*item, playing))
            }
            _ => None,
        })
        .flatten()
        .chain([gpui::MenuItem::separator()])
        .chain(action_item(switch, playing))
        .collect()
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn rebuild(_cx: &mut App) {}

#[cfg(target_os = "macos")]
fn entry_items(entry: &'static MenuEntry, playing: bool) -> Vec<gpui::MenuItem> {
    match entry {
        MenuEntry::Item(item) => item_group(*item, playing),
        MenuEntry::AddonSection(_) if !addons_show() => Vec::new(),
        MenuEntry::Section(_) | MenuEntry::AddonSection(_) => vec![gpui::MenuItem::separator()],
        MenuEntry::Panels(section) => match section.group {
            None => catalog::live(section)
                .panels
                .iter()
                .filter_map(|def| action_item(panel_menu_item(def), playing))
                .collect(),
            Some((label, _)) => vec![gpui::MenuItem::submenu(gpui::Menu {
                name: rox_i18n::t!(label),
                items: catalog::live(section)
                    .panels
                    .iter()
                    .filter_map(|def| action_item(panel_menu_item(def), playing))
                    .collect(),
            })],
        },
        MenuEntry::LayoutsSubmenu {
            label,
            target,
            with_new,
            ..
        } => vec![gpui::MenuItem::submenu(gpui::Menu {
            name: rox_i18n::t!(*label),
            items: layout_items(*target, *with_new),
        })],
        MenuEntry::WorkspacesSubmenu {
            label,
            target,
            with_new,
            ..
        } => vec![gpui::MenuItem::submenu(gpui::Menu {
            name: rox_i18n::t!(*label),
            items: workspace_items(*target, *with_new),
        })],
        MenuEntry::PresetsSubmenu { label, target, .. } => {
            vec![gpui::MenuItem::submenu(gpui::Menu {
                name: rox_i18n::t!(*label),
                items: preset_items(*target),
            })]
        }
        MenuEntry::PanelWindowsSubmenu { label, .. } => {
            vec![gpui::MenuItem::submenu(gpui::Menu {
                name: rox_i18n::t!(*label),
                items: panel_window_items(),
            })]
        }
        MenuEntry::SpeedSubmenu { label, .. } => vec![gpui::MenuItem::submenu(gpui::Menu {
            name: rox_i18n::t!(*label),
            items: speed_items()
                .into_iter()
                .filter_map(|item| action_item(item, playing))
                .collect(),
        })],
        MenuEntry::PitchSubmenu { label, .. } => vec![gpui::MenuItem::submenu(gpui::Menu {
            name: rox_i18n::t!(*label),
            items: pitch_items()
                .into_iter()
                .filter_map(|item| action_item(item, playing))
                .collect(),
        })],
        MenuEntry::KeptLooksSubmenu { .. } if !kept_looks_show() => Vec::new(),
        MenuEntry::KeptLooksSubmenu { label, .. } => vec![gpui::MenuItem::submenu(gpui::Menu {
            name: rox_i18n::t!(*label),
            items: kept_look_items(),
        })],
        MenuEntry::PluginsSubmenu { .. } if !plugins_show() => Vec::new(),
        MenuEntry::PluginsSubmenu { label, target, .. } => {
            vec![gpui::MenuItem::submenu(gpui::Menu {
                name: rox_i18n::t!(*label),
                items: plugin_items(*target),
            })]
        }
        MenuEntry::RenderersSubmenu { .. } if !renderers_show() => Vec::new(),
        MenuEntry::RenderersSubmenu { label, .. } => vec![gpui::MenuItem::submenu(gpui::Menu {
            name: rox_i18n::t!(*label),
            items: renderer_items(PanelTarget::Open),
        })],
    }
}

/// Hide belongs above Quit in every Mac app's menu. No other system has it, so MENUS doesn't.
#[cfg(target_os = "macos")]
fn item_group(item: MenuItem, playing: bool) -> Vec<gpui::MenuItem> {
    let mut items = Vec::new();
    if matches!(item.action, MenuAction::Quit) {
        let label = rox_i18n::t!("native-menu-hide", what = "rox");
        items.push(gpui::MenuItem::action(label, HideApp));
        items.push(gpui::MenuItem::separator());
    }

    items.extend(action_item(item, playing));
    items
}

#[cfg(target_os = "macos")]
fn action_item(item: MenuItem, playing: bool) -> Option<gpui::MenuItem> {
    let label = native_label(item, playing);
    let native = match item.action {
        MenuAction::TogglePlayback => gpui::MenuItem::action(label, TogglePlayback),
        MenuAction::OpenSettings => gpui::MenuItem::action(label, OpenSettings),
        MenuAction::OpenStats => gpui::MenuItem::action(label, OpenStats),
        MenuAction::OpenRecap => gpui::MenuItem::action(label, OpenRecap),
        MenuAction::Quit => gpui::MenuItem::action(label, Quit),
        action => gpui::MenuItem::action(
            label,
            MenuCommand {
                command: action.command_id()?,
            },
        ),
    };
    Some(native)
}

#[cfg(target_os = "macos")]
fn native_label(item: MenuItem, playing: bool) -> String {
    match item.action {
        MenuAction::TogglePlayback => {
            if playing {
                rox_i18n::t!("menu-pause").to_string()
            } else {
                rox_i18n::t!("playback-item-play").to_string()
            }
        }
        MenuAction::ToggleMenubar => match settings::hide_menubar() {
            false => rox_i18n::t!("menu-hide-menubar").to_string(),
            true => rox_i18n::t!("menu-show-menubar").to_string(),
        },
        MenuAction::ToggleDecorations => showing(
            settings::os_decorations(),
            rox_i18n::t!("menu-os-decorations"),
        ),
        MenuAction::ToggleDesignMode => {
            switching(settings::design_mode(), rox_i18n::t!("menu-design-mode"))
        }
        MenuAction::ToggleArtTheming => {
            switching(palette::art_theming(), rox_i18n::t!("menu-song-theming"))
        }
        MenuAction::TogglePostShader => switching(
            settings::post_shader_on(),
            rox_i18n::t!("menu-overlay-shader"),
        ),
        MenuAction::ToggleQuitToTray => switching(
            settings::quit_to_tray(),
            rox_i18n::t!("menu-remain-in-tray"),
        ),
        MenuAction::Speed(percent) => rox_panels::transport::speed_label(f32::from(percent) / 100.),
        MenuAction::Pitch(semitones) => pitch_row_label(semitones),
        _ => rox_i18n::t_static(item.label).into(),
    }
}

#[cfg(target_os = "macos")]
fn showing(on: bool, what: SharedString) -> String {
    let what = what.to_string();
    if on {
        rox_i18n::t!("native-menu-hide", what = what).to_string()
    } else {
        rox_i18n::t!("native-menu-show", what = what).to_string()
    }
}

#[cfg(target_os = "macos")]
fn switching(on: bool, what: SharedString) -> String {
    let what = what.to_string();
    if on {
        rox_i18n::t!("native-menu-turn-off", what = what).to_string()
    } else {
        rox_i18n::t!("native-menu-turn-on", what = what).to_string()
    }
}

#[cfg(target_os = "macos")]
fn layout_items(target: LayoutTarget, with_new: bool) -> Vec<gpui::MenuItem> {
    let kind = match target {
        LayoutTarget::NewWindow => "layout-new",
        LayoutTarget::Overwrite => "layout-save",
        LayoutTarget::Apply => "layout-apply",
    };
    let presets = rox_core::settings::layouts::all(&Settings::load());
    let mut items = Vec::new();
    if with_new {
        items.push(gpui::MenuItem::action(
            rox_i18n::t!("menu-new-ellipsis"),
            MenuCommand {
                command: "layout-save-new".into(),
            },
        ));
    }
    if presets.is_empty() {
        if !with_new {
            items.push(placeholder(rox_i18n::t!("menu-no-layouts")));
        }
    } else {
        items.extend(presets.into_iter().map(|preset| {
            gpui::MenuItem::action(
                preset.name.clone(),
                MenuCommand {
                    command: format!("{kind}:{}", preset.name),
                },
            )
        }));
    }
    items
}

#[cfg(target_os = "macos")]
fn workspace_items(target: WorkspaceTarget, with_new: bool) -> Vec<gpui::MenuItem> {
    let kind = match target {
        WorkspaceTarget::Apply => "workspace-apply",
        WorkspaceTarget::Overwrite => "workspace-save",
    };
    let mut entries = crate::workspaces::all();
    if target == WorkspaceTarget::Overwrite {
        entries.retain(|entry| !entry.builtin);
    }
    let mut items = Vec::new();
    if with_new {
        items.push(gpui::MenuItem::action(
            rox_i18n::t!("menu-new-ellipsis"),
            MenuCommand {
                command: "workspace-save-new".into(),
            },
        ));
    }
    if entries.is_empty() {
        if !with_new {
            items.push(placeholder(rox_i18n::t!("menu-no-workspaces")));
        }
    } else {
        items.extend(entries.into_iter().map(|entry| {
            let label = if entry.builtin {
                format!(
                    "{} ({})",
                    entry.title,
                    rox_i18n::t!("menu-workspace-builtin-tag")
                )
            } else {
                entry.title.to_string()
            };
            gpui::MenuItem::action(
                label,
                MenuCommand {
                    command: format!("{kind}:{}", entry.name),
                },
            )
        }));
    }
    items
}

#[cfg(target_os = "macos")]
fn kept_look_items() -> Vec<gpui::MenuItem> {
    let now = rox_core::settings::look_history::now();

    rox_core::settings::look_history::list()
        .into_iter()
        .filter_map(|kept| {
            let file = kept.path.file_name()?.to_str()?.to_string();
            Some(gpui::MenuItem::action(
                kept_look_label(kept.at, now),
                MenuCommand {
                    command: format!("kept-look:{file}"),
                },
            ))
        })
        .collect()
}

#[cfg(target_os = "macos")]
fn plugin_items(target: PanelTarget) -> Vec<gpui::MenuItem> {
    let kind = match target {
        PanelTarget::Open => "plugin-panel",
        PanelTarget::NewWindow => "plugin-panel-window",
    };
    catalog::plugin_sections()
        .into_iter()
        .map(|section| {
            let plugin = section.plugin.clone();
            let command = |preset: &rox_core::settings::PanelPreset| MenuCommand {
                command: format!("{kind}:{plugin}/{}", preset.name),
            };

            if section.single() {
                return gpui::MenuItem::action(section.label.clone(), command(&section.presets[0]));
            }
            gpui::MenuItem::submenu(gpui::Menu {
                name: section.label.clone(),
                items: section
                    .presets
                    .iter()
                    .map(|preset| {
                        gpui::MenuItem::action(catalog::entry_label(preset), command(preset))
                    })
                    .collect(),
            })
        })
        .collect()
}

#[cfg(target_os = "macos")]
fn renderer_items(target: PanelTarget) -> Vec<gpui::MenuItem> {
    let kind = match target {
        PanelTarget::Open => "renderer-panel",
        PanelTarget::NewWindow => "renderer-panel-window",
    };
    renderer_entries()
        .into_iter()
        .map(|entry| {
            let command = format!("{kind}:{}", entry.id);
            gpui::MenuItem::action(entry.label, MenuCommand { command })
        })
        .collect()
}

#[cfg(target_os = "macos")]
fn preset_items(target: PanelTarget) -> Vec<gpui::MenuItem> {
    let presets = crate::panel_presets::saved();
    if presets.is_empty() {
        return vec![placeholder(rox_i18n::t!("menu-no-presets"))];
    }
    presets
        .into_iter()
        .map(|entry| {
            let kind = match (crate::panel_presets::save_scope(&entry.scope), target) {
                (SaveScope::Workspace, PanelTarget::Open) => "panel-preset",
                (SaveScope::Workspace, PanelTarget::NewWindow) => "panel-preset-window",
                (SaveScope::Global, PanelTarget::Open) => "panel-preset-global",
                (SaveScope::Global, PanelTarget::NewWindow) => "panel-preset-global-window",
            };
            gpui::MenuItem::action(
                entry.preset.name.clone(),
                MenuCommand {
                    command: format!("{kind}:{}", entry.preset.name),
                },
            )
        })
        .collect()
}

#[cfg(target_os = "macos")]
fn panel_window_items() -> Vec<gpui::MenuItem> {
    let mut items = Vec::new();
    for section in catalog::menu_sections() {
        let rows: Vec<gpui::MenuItem> = section
            .panels
            .iter()
            .map(|def| {
                gpui::MenuItem::action(
                    rox_i18n::t!(def.label),
                    MenuCommand {
                        command: format!("panel-window:{}", def.name),
                    },
                )
            })
            .collect();
        match section.group {
            None => items.extend(rows),
            Some((label, _)) => items.push(gpui::MenuItem::submenu(gpui::Menu {
                name: rox_i18n::t!(label),
                items: rows,
            })),
        }
    }
    let (plugins, renderers) = (plugins_show(), renderers_show());
    if plugins || renderers {
        items.push(gpui::MenuItem::separator());
    }
    if plugins {
        items.push(gpui::MenuItem::submenu(gpui::Menu {
            name: rox_i18n::t!(catalog::PLUGINS_LABEL),
            items: plugin_items(PanelTarget::NewWindow),
        }));
    }
    if renderers {
        items.push(gpui::MenuItem::submenu(gpui::Menu {
            name: rox_i18n::t!(catalog::RENDERERS_LABEL),
            items: renderer_items(PanelTarget::NewWindow),
        }));
    }

    if !crate::panel_presets::saved().is_empty() {
        items.push(gpui::MenuItem::separator());
        items.push(gpui::MenuItem::submenu(gpui::Menu {
            name: rox_i18n::t!(crate::panel_presets::GROUP_LABEL),
            items: preset_items(PanelTarget::NewWindow),
        }));
    }
    items
}

#[cfg(target_os = "macos")]
fn placeholder(label: impl Into<SharedString>) -> gpui::MenuItem {
    gpui::MenuItem::action(
        label,
        MenuCommand {
            command: "none".into(),
        },
    )
}

#[cfg(test)]
mod tests {
    use gpui::{App, TestAppContext};
    use rox_core::settings::{self, MenuStates, declared};

    fn moves(cx: &mut App, set: impl FnOnce(&mut App)) -> bool {
        let before = cx.default_global::<MenuStates>().0;
        set(cx);

        cx.default_global::<MenuStates>().0 > before
    }

    #[gpui::test]
    fn every_toggle_the_bar_shows_moves_the_menu_states(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let (menubar, design) = (settings::hide_menubar(), settings::design_mode());
            let tray = settings::quit_to_tray();

            assert!(moves(cx, |cx| declared::HIDE_MENUBAR.apply(menubar, cx)));
            assert!(moves(cx, |cx| declared::DESIGN_MODE.apply(design, cx)));
            assert!(moves(cx, |cx| declared::QUIT_TO_TRAY.apply(tray, cx)));
        });
    }
}
