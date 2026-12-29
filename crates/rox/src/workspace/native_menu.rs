//! AppKit never re-reads the native bar, so anything that changes a label calls [`rebuild`] again.

use super::*;

/// What the bar shows of the player. It holds the presets and whole minutes the rows can show, so
/// a slider or a running timer rebuilds the bar only when a row changes.
#[cfg(any(target_os = "macos", test))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Playback {
    playing: bool,
    ab: AbState,
    sleep_minutes: Option<u64>,
    speed: Option<u16>,
    pitch: Option<&'static str>,
    keep_pitch: bool,
}

#[cfg(any(target_os = "macos", test))]
impl Playback {
    #[cfg(target_os = "macos")]
    fn of(player: &Player) -> Self {
        let ticked = |items: Vec<MenuItem>| {
            items
                .into_iter()
                .map(|item| item.action)
                .find(|action| menu_item_checked(*action, player))
        };

        Self {
            playing: player.is_playing(),
            ab: player.ab_state(),
            sleep_minutes: sleep_minutes_left(player.sleep_remaining().map(|left| left.as_secs())),
            speed: match ticked(speed_items()) {
                Some(MenuAction::Speed(percent)) => Some(percent),
                _ => None,
            },
            pitch: match ticked(pitch_items()) {
                Some(MenuAction::Pitch(semitones)) => Some(semitones),
                _ => None,
            },
            keep_pitch: player.keep_pitch(),
        }
    }

    /// Whether a row has a tick. The other switches say what a click does in their label.
    fn ticks(&self, action: MenuAction) -> bool {
        match action {
            MenuAction::Speed(percent) => self.speed == Some(percent),
            MenuAction::Pitch(semitones) => self.pitch == Some(semitones),
            MenuAction::ToggleKeepPitch => self.keep_pitch,
            MenuAction::ToggleArtTint => palette::art_tint() == palette::ArtTint::Surfaces,
            _ => false,
        }
    }
}

#[cfg(target_os = "macos")]
static SHOWN: std::sync::Mutex<Option<Playback>> = std::sync::Mutex::new(None);

#[cfg(target_os = "macos")]
pub(crate) fn sync_playback(player: &Entity<Player>, cx: &mut App) {
    let playback = Playback::of(player.read(cx));
    let before = SHOWN.lock().unwrap().replace(playback);

    if before != Some(playback) {
        rebuild(cx);
    }
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn sync_playback(_player: &Entity<Player>, _cx: &mut App) {}

#[cfg(target_os = "macos")]
pub(crate) fn rebuild(cx: &mut App) {
    let playback = SHOWN.lock().unwrap().unwrap_or_default();
    let playback = &playback;
    let menus = MENUS
        .iter()
        .enumerate()
        .map(|(i, menu)| gpui::Menu {
            name: rox_i18n::t!(menu.label),
            items: match i {
                0 => app_items(menu, playback),
                _ if !menu_shows(i) => gated_items(menu, playback),
                _ => menu_items(menu, playback),
            },
        })
        .collect();
    cx.set_menus(menus);
}

#[cfg(target_os = "macos")]
fn menu_items(menu: &'static Menu, playback: &Playback) -> Vec<gpui::MenuItem> {
    menu.entries
        .iter()
        .filter(|entry| !in_app_menu(entry))
        .flat_map(|entry| entry_items(entry, playback))
        .collect()
}

/// Every Mac app has About at the top of the menu with its name, so [`app_items`] puts it there and
/// Help leaves it out. The other systems keep it in Help.
#[cfg(any(target_os = "macos", test))]
fn in_app_menu(entry: &MenuEntry) -> bool {
    matches!(entry, MenuEntry::Item(item) if matches!(item.action, MenuAction::OpenAbout))
}

/// The first menu, which macOS titles with the app's name.
#[cfg(target_os = "macos")]
fn app_items(menu: &'static Menu, playback: &Playback) -> Vec<gpui::MenuItem> {
    let about = rox_i18n::t!("native-menu-about", what = "rox");
    let mut items = vec![
        gpui::MenuItem::action(about, OpenAbout),
        gpui::MenuItem::action(rox_i18n::t!("native-menu-check-updates"), CheckForUpdates),
        gpui::MenuItem::separator(),
    ];

    items.extend(menu_items(menu, playback));
    items
}

#[cfg(target_os = "macos")]
fn gated_items(menu: &'static Menu, playback: &Playback) -> Vec<gpui::MenuItem> {
    let switch = MenuItem {
        label: "menu-design-mode",
        icon: icons::LAYOUT_DASHBOARD,
        action: MenuAction::ToggleDesignMode,
    };

    menu.entries
        .iter()
        .filter_map(|entry| match entry {
            MenuEntry::Item(item) if !matches!(item.action, MenuAction::PickColor) => {
                Some(item_group(*item, playback))
            }
            _ => None,
        })
        .flatten()
        .chain([gpui::MenuItem::separator()])
        .chain(action_item(switch, playback))
        .collect()
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn rebuild(_cx: &mut App) {}

#[cfg(target_os = "macos")]
fn entry_items(entry: &'static MenuEntry, playback: &Playback) -> Vec<gpui::MenuItem> {
    match entry {
        MenuEntry::Item(item) => item_group(*item, playback),
        MenuEntry::AddonSection(_) if !addons_show() => Vec::new(),
        MenuEntry::Section(_) | MenuEntry::AddonSection(_) => vec![gpui::MenuItem::separator()],
        MenuEntry::Panels(section) => match section.group {
            None => catalog::live(section)
                .panels
                .iter()
                .filter_map(|def| action_item(panel_menu_item(def), playback))
                .collect(),
            Some((label, _)) => vec![gpui::MenuItem::submenu(gpui::Menu {
                name: rox_i18n::t!(label),
                items: catalog::live(section)
                    .panels
                    .iter()
                    .filter_map(|def| action_item(panel_menu_item(def), playback))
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
                .filter_map(|item| action_item(item, playback))
                .collect(),
        })],
        MenuEntry::PitchSubmenu { label, .. } => vec![gpui::MenuItem::submenu(gpui::Menu {
            name: rox_i18n::t!(*label),
            items: pitch_items()
                .into_iter()
                .filter_map(|item| action_item(item, playback))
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

/// The Hide rows belong above Quit in every Mac app's menu. No other system has them, so MENUS
/// doesn't.
#[cfg(target_os = "macos")]
fn item_group(item: MenuItem, playback: &Playback) -> Vec<gpui::MenuItem> {
    let mut items = Vec::new();
    if matches!(item.action, MenuAction::Quit) {
        let label = rox_i18n::t!("native-menu-hide", what = "rox");
        items.push(gpui::MenuItem::action(label, HideApp));
        items.push(gpui::MenuItem::action(
            rox_i18n::t!("keymap-hide-others"),
            HideOthers,
        ));
        items.push(gpui::MenuItem::action(
            rox_i18n::t!("native-menu-show-all"),
            ShowAll,
        ));
        items.push(gpui::MenuItem::separator());
    }

    items.extend(action_item(item, playback));
    items
}

#[cfg(target_os = "macos")]
fn action_item(item: MenuItem, playback: &Playback) -> Option<gpui::MenuItem> {
    let label = native_label(item, playback);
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
    Some(native.checked(playback.ticks(item.action)))
}

#[cfg(target_os = "macos")]
fn native_label(item: MenuItem, playback: &Playback) -> String {
    match item.action {
        MenuAction::TogglePlayback => {
            if playback.playing {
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
        _ => {
            let sleep = playback.sleep_minutes.map(|minutes| minutes * 60);
            let (label, _) = menu_item_display(item, playback.playing, playback.ab, sleep);
            label.to_string()
        }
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

    use super::{Playback, in_app_menu, pitch_items, speed_items};
    use crate::workspace::{MENUS, MenuAction};

    #[test]
    fn about_is_the_one_row_that_moves_to_the_app_menu() {
        let moved: Vec<&str> = MENUS
            .iter()
            .flat_map(|menu| menu.entries.iter().map(move |entry| (menu.label, entry)))
            .filter(|(_, entry)| in_app_menu(entry))
            .map(|(menu, _)| menu)
            .collect();

        assert_eq!(moved, ["menu-help"]);
        assert_eq!(MENUS[0].label, "menu-application");
    }

    #[test]
    fn a_tick_marks_the_speed_the_pitch_and_keep_pitch() {
        let playback = Playback {
            speed: Some(125),
            pitch: Some("-3"),
            keep_pitch: true,
            ..Playback::default()
        };
        let ticked: Vec<String> = speed_items()
            .into_iter()
            .chain(pitch_items())
            .filter(|item| playback.ticks(item.action))
            .map(|item| match item.action {
                MenuAction::Speed(percent) => format!("{percent}%"),
                MenuAction::Pitch(semitones) => semitones.to_string(),
                _ => "keep pitch".to_string(),
            })
            .collect();

        assert_eq!(ticked, ["125%", "keep pitch", "-3"]);
    }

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
