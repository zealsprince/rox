use super::*;

#[derive(Clone, Copy)]
pub(crate) enum LayoutTarget {
    NewWindow,
    Overwrite,
    Apply,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PanelTarget {
    Open,
    NewWindow,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum WorkspaceTarget {
    Overwrite,
    Apply,
}

pub(crate) enum MenuEntry {
    Item(MenuItem),
    Section(&'static str),
    Panels(&'static PanelSection),
    LayoutsSubmenu {
        label: &'static str,
        icon: &'static str,
        target: LayoutTarget,
        with_new: bool,
    },
    PresetsSubmenu {
        label: &'static str,
        icon: &'static str,
        target: PanelTarget,
    },
    PanelWindowsSubmenu {
        label: &'static str,
        icon: &'static str,
    },
    PluginsSubmenu {
        label: &'static str,
        icon: &'static str,
        target: PanelTarget,
    },
    WorkspacesSubmenu {
        label: &'static str,
        icon: &'static str,
        target: WorkspaceTarget,
        with_new: bool,
    },
    KeptLooksSubmenu {
        label: &'static str,
        icon: &'static str,
    },
}

pub(crate) struct Menu {
    pub(crate) label: &'static str,
    pub(crate) entries: &'static [MenuEntry],
}

pub(crate) const MENUS: &[Menu] = &[
    Menu {
        label: "menu-application",
        entries: &[
            MenuEntry::Item(MenuItem {
                label: "menu-settings",
                icon: icons::SETTINGS,
                action: MenuAction::OpenSettings,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-catalog",
                icon: icons::GALLERY,
                action: MenuAction::OpenCatalog,
            }),
            MenuEntry::Section("menu-section-tuning"),
            MenuEntry::Item(MenuItem {
                label: "menu-equalizer",
                icon: icons::AUDIO_LINES,
                action: MenuAction::OpenEqualizer,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-signals",
                icon: icons::AUDIO_WAVEFORM,
                action: MenuAction::OpenSignals,
            }),
            MenuEntry::Section("menu-section-app"),
            MenuEntry::Item(MenuItem {
                label: "menu-tasks",
                icon: icons::LIST_CHECKS,
                action: MenuAction::OpenTasks,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-console",
                icon: icons::FILE_TEXT,
                action: MenuAction::OpenConsole,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-report-issue",
                icon: icons::BUG,
                action: MenuAction::ReportIssue,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-discussions",
                icon: icons::MESSAGES,
                action: MenuAction::OpenDiscussions,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-chat",
                icon: icons::HASH,
                action: MenuAction::OpenChat,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-welcome",
                icon: icons::INFO,
                action: MenuAction::OpenWelcome,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-about",
                icon: icons::LOGO,
                action: MenuAction::OpenAbout,
            }),
            MenuEntry::Section("menu-section-session"),
            MenuEntry::Item(MenuItem {
                label: "menu-exit",
                icon: icons::CLOSE,
                action: MenuAction::Quit,
            }),
        ],
    },
    Menu {
        label: "menu-library",
        entries: &[
            MenuEntry::Item(MenuItem {
                label: "menu-health",
                icon: icons::ACTIVITY,
                action: MenuAction::OpenHealth,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-power-search",
                icon: icons::SEARCH,
                action: MenuAction::OpenPowerSearch,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-quick-play",
                icon: icons::KEYBOARD,
                action: MenuAction::OpenQuickPlay,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-rescan-library",
                icon: icons::REFRESH_CW,
                action: MenuAction::RescanLibrary,
            }),
            MenuEntry::Section("menu-section-analyze"),
            MenuEntry::Item(MenuItem {
                label: "menu-measure-replaygain",
                icon: icons::GAUGE,
                action: MenuAction::MeasureReplayGain,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-analyze-tempo",
                icon: icons::ACTIVITY,
                action: MenuAction::AnalyzeTempo,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-build-acoustic",
                icon: icons::AUDIO_WAVEFORM,
                action: MenuAction::BuildAcoustic,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-fill-sort-names",
                icon: icons::ALIGN_LEFT,
                action: MenuAction::FillSortNames,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-romanize-library",
                icon: icons::GLOBE,
                action: MenuAction::RomanizeLibrary,
            }),
            MenuEntry::Section("menu-section-maintain"),
            MenuEntry::Item(MenuItem {
                label: "menu-find-duplicates",
                icon: icons::COPY,
                action: MenuAction::FindDuplicates,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-tag-genres",
                icon: icons::TAG,
                action: MenuAction::TagGenres,
            }),
        ],
    },
    Menu {
        label: "menu-playback",
        entries: &[
            MenuEntry::Item(MenuItem {
                label: "playback-item-play",
                icon: icons::PLAY,
                action: MenuAction::TogglePlayback,
            }),
            MenuEntry::Item(MenuItem {
                label: "playback-item-stop",
                icon: icons::STOP,
                action: MenuAction::Stop,
            }),
            MenuEntry::Item(MenuItem {
                label: "playback-item-ab-repeat",
                icon: icons::MOVE_HORIZONTAL,
                action: MenuAction::AbRepeat,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-go-to-time",
                icon: icons::CLOCK,
                action: MenuAction::GoToTime,
            }),
            MenuEntry::Section("menu-section-sleep"),
            MenuEntry::Item(MenuItem {
                label: "playback-sleep-15",
                icon: icons::MOON,
                action: MenuAction::Sleep(SleepPick::Min15),
            }),
            MenuEntry::Item(MenuItem {
                label: "playback-sleep-30",
                icon: icons::MOON,
                action: MenuAction::Sleep(SleepPick::Min30),
            }),
            MenuEntry::Item(MenuItem {
                label: "playback-sleep-60",
                icon: icons::MOON,
                action: MenuAction::Sleep(SleepPick::Min60),
            }),
            MenuEntry::Item(MenuItem {
                label: "playback-sleep-90",
                icon: icons::MOON,
                action: MenuAction::Sleep(SleepPick::Min90),
            }),
            MenuEntry::Item(MenuItem {
                label: "playback-sleep-off",
                icon: icons::CLOCK,
                action: MenuAction::Sleep(SleepPick::Off),
            }),
            MenuEntry::Section("menu-section-track"),
            MenuEntry::Item(MenuItem {
                label: "playback-item-next",
                icon: icons::SKIP_FORWARD,
                action: MenuAction::Next,
            }),
            MenuEntry::Item(MenuItem {
                label: "playback-item-previous",
                icon: icons::SKIP_BACK,
                action: MenuAction::Previous,
            }),
            MenuEntry::Section("menu-section-listening"),
            MenuEntry::Item(MenuItem {
                label: "menu-stats",
                icon: icons::CHART_PIE,
                action: MenuAction::OpenStats,
            }),
        ],
    },
    Menu {
        label: "menu-window",
        entries: &[
            MenuEntry::Item(MenuItem {
                label: "menu-new-window",
                icon: icons::PLUS,
                action: MenuAction::NewWindow,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-empty-window",
                icon: icons::SQUARE_DASHED,
                action: MenuAction::EmptyWindow,
            }),
            MenuEntry::PanelWindowsSubmenu {
                label: "menu-new-window-from-panel",
                icon: icons::EXTERNAL_LINK,
            },
            MenuEntry::Section("menu-section-interface"),
            MenuEntry::Item(MenuItem {
                label: "menu-design-mode",
                icon: icons::LAYOUT_DASHBOARD,
                action: MenuAction::ToggleDesignMode,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-hide-menubar",
                icon: icons::EYE,
                action: MenuAction::ToggleMenubar,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-os-decorations",
                icon: icons::APP_WINDOW,
                action: MenuAction::ToggleDecorations,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-song-theming",
                icon: icons::DISC,
                action: MenuAction::ToggleArtTheming,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-overlay-shader",
                icon: icons::BLEND,
                action: MenuAction::TogglePostShader,
            }),
            MenuEntry::Section("menu-section-session"),
            MenuEntry::Item(MenuItem {
                label: "menu-remain-in-tray",
                icon: icons::MINIMIZE,
                action: MenuAction::ToggleQuitToTray,
            }),
            MenuEntry::Item(MenuItem {
                label: "menu-close",
                icon: icons::CLOSE,
                action: MenuAction::CloseWindow,
            }),
        ],
    },
    Menu {
        label: "menu-workspace",
        entries: &[
            MenuEntry::WorkspacesSubmenu {
                label: "menu-apply-workspace",
                icon: icons::GALLERY,
                target: WorkspaceTarget::Apply,
                with_new: false,
            },
            MenuEntry::WorkspacesSubmenu {
                label: "menu-save-workspace",
                icon: icons::DOWNLOAD,
                target: WorkspaceTarget::Overwrite,
                with_new: true,
            },
            MenuEntry::Item(MenuItem {
                label: "menu-import-workspace",
                icon: icons::UPLOAD,
                action: MenuAction::ImportWorkspace,
            }),
            MenuEntry::KeptLooksSubmenu {
                label: "menu-restore-earlier-layout",
                icon: icons::ITERATION_CCW,
            },
            MenuEntry::Section("menu-section-layouts"),
            MenuEntry::LayoutsSubmenu {
                label: "menu-new-window-from-layout",
                icon: icons::LAYOUT_DASHBOARD,
                target: LayoutTarget::NewWindow,
                with_new: false,
            },
            MenuEntry::LayoutsSubmenu {
                label: "menu-save-layout",
                icon: icons::FOLDER_PLUS,
                target: LayoutTarget::Overwrite,
                with_new: true,
            },
            MenuEntry::LayoutsSubmenu {
                label: "menu-apply-layout",
                icon: icons::DOWNLOAD,
                target: LayoutTarget::Apply,
                with_new: false,
            },
        ],
    },
    Menu {
        label: "menu-panels",
        entries: &[
            MenuEntry::Item(MenuItem {
                label: "menu-composition",
                icon: icons::LAYERS,
                action: MenuAction::OpenComposition,
            }),
            MenuEntry::PresetsSubmenu {
                label: "menu-panels-presets",
                icon: icons::COPY,
                target: PanelTarget::Open,
            },
            MenuEntry::Panels(&catalog::APPLICATION),
            MenuEntry::Panels(&catalog::ARRANGEMENT),
            MenuEntry::Panels(&catalog::CONTROLS),
            MenuEntry::Panels(&catalog::CATALOGUE),
            MenuEntry::Panels(&catalog::DETAILS),
            MenuEntry::Panels(&catalog::VISUALIZERS),
            MenuEntry::Panels(&catalog::WIDGETS),
            MenuEntry::PluginsSubmenu {
                label: catalog::PLUGINS_LABEL,
                icon: catalog::PLUGINS_ICON,
                target: PanelTarget::Open,
            },
        ],
    },
];

pub(crate) fn plugins_show() -> bool {
    !catalog::plugin_sections().is_empty()
}

pub(crate) fn kept_looks_show() -> bool {
    !settings::look_history::list().is_empty()
}

pub(crate) fn kept_look_label(at: chrono::NaiveDateTime, now: chrono::NaiveDateTime) -> String {
    use chrono::{Datelike, Timelike};

    let shown = settings::look_history::local(at);
    let when = rox_i18n::format::format_datetime_seconds(
        shown.year(),
        shown.month() as u8,
        shown.day() as u8,
        shown.hour() as u8,
        shown.minute() as u8,
        shown.second() as u8,
    );
    let ago = rox_core::fmt::fmt_ago((now - at).num_seconds());

    rox_i18n::t!("menu-earlier-layout", when = when, ago = ago).to_string()
}

pub(crate) fn restore_kept_look_in_front(path: PathBuf, cx: &mut App) {
    with_front_workspace(cx, move |ws, window, cx| {
        ws.restore_kept_look(path, window, cx)
    });
}

pub(crate) const PANELS_MENU: usize = 5;

pub(crate) fn menu_shows(menu: usize) -> bool {
    menu != PANELS_MENU || settings::design_mode()
}

pub(crate) fn bar_menus() -> Vec<usize> {
    (0..MENUS.len()).filter(|&i| menu_shows(i)).collect()
}

pub(crate) struct PluginPanel {
    pub(crate) plugin: String,
    pub(crate) key: String,
    pub(crate) label: SharedString,
    pub(crate) trailing: Option<SharedString>,
    pub(crate) icon: &'static str,
}

pub(crate) fn plugin_panels() -> Vec<PluginPanel> {
    catalog::plugin_sections()
        .into_iter()
        .flat_map(|section| {
            let single = section.single();
            let (plugin, plugin_label) = (section.plugin, section.label);

            section.presets.into_iter().map(move |preset| {
                let (label, trailing, icon) = if single {
                    (plugin_label.clone(), None, catalog::PLUGINS_ICON)
                } else {
                    (
                        catalog::entry_label(&preset),
                        Some(plugin_label.clone()),
                        panel_presets::icon_for(&preset),
                    )
                };

                PluginPanel {
                    plugin: plugin.clone(),
                    key: preset.name,
                    label,
                    trailing,
                    icon,
                }
            })
        })
        .collect()
}

pub(crate) fn menu_item_display(
    item: MenuItem,
    is_playing: bool,
    ab: AbState,
    sleep_remaining_secs: Option<u64>,
) -> (SharedString, &'static str) {
    match item.action {
        MenuAction::TogglePlayback if is_playing => {
            (rox_i18n::t_static("menu-pause").into(), icons::PAUSE)
        }

        MenuAction::AbRepeat => {
            let label = match ab {
                AbState::Off => "playback-ab-set-a",
                AbState::ASet(_) => "playback-ab-set-b",
                AbState::Looping(..) => "playback-ab-clear",
            };
            (rox_i18n::t_static(label).into(), item.icon)
        }

        MenuAction::Sleep(SleepPick::Off) => (sleep_off_label(sleep_remaining_secs), item.icon),
        _ => (rox_i18n::t_static(item.label).into(), item.icon),
    }
}

pub(crate) fn sleep_off_label(sleep_remaining_secs: Option<u64>) -> SharedString {
    match sleep_minutes_left(sleep_remaining_secs) {
        Some(minutes) => rox_i18n::t!("playback-sleep-off-remaining", minutes = minutes),
        None => rox_i18n::t_static("playback-sleep-off").into(),
    }
}

pub(crate) fn sleep_minutes_left(sleep_remaining_secs: Option<u64>) -> Option<u64> {
    sleep_remaining_secs.map(|secs| secs.div_ceil(60).max(1))
}

pub(crate) fn signal_marked(action: MenuAction) -> bool {
    matches!(action, MenuAction::OpenPanel(def) if catalog::supports_signals(def))
}

pub(crate) fn shortcut_for(action: MenuAction) -> Option<SharedString> {
    crate::keymap::shortcut(keymap_command(action)?).map(SharedString::from)
}

pub(super) fn keymap_command(action: MenuAction) -> Option<&'static str> {
    Some(match action {
        MenuAction::TogglePlayback => "toggle_playback",
        MenuAction::Stop => "stop_playback",
        MenuAction::AbRepeat => "ab_repeat",
        MenuAction::GoToTime => "go_to_time",
        MenuAction::Next => "next_track",
        MenuAction::Previous => "previous_track",
        MenuAction::NewWindow => "new_window",
        MenuAction::EmptyWindow => "new_empty_window",
        MenuAction::OpenSignals => "open_signals",
        MenuAction::OpenComposition => "open_composition",
        MenuAction::ImportWorkspace => "import_workspace",
        MenuAction::ToggleQuitToTray => "toggle_quit_to_tray",
        MenuAction::ToggleMenubar => "toggle_menubar",
        MenuAction::ToggleDecorations => "toggle_decorations",
        MenuAction::ToggleDesignMode => "toggle_design_mode",
        MenuAction::ToggleArtTheming => "toggle_art_theming",
        MenuAction::OpenSettings => "open_settings",
        MenuAction::OpenStats => "open_stats",
        MenuAction::OpenHealth => "open_health",
        MenuAction::OpenPowerSearch => "open_power_search",
        MenuAction::OpenQuickPlay => "open_quick_play",
        MenuAction::OpenTasks => "open_tasks",
        MenuAction::OpenCatalog => "open_catalog",
        MenuAction::OpenEqualizer => "open_equalizer",
        MenuAction::RescanLibrary => "rescan_library",
        MenuAction::MeasureReplayGain => "measure_replaygain",
        MenuAction::AnalyzeTempo => "analyze_tempo",
        MenuAction::BuildAcoustic => "build_acoustic",
        MenuAction::FillSortNames => "fill_sort_names",
        MenuAction::RomanizeLibrary => "romanize_library",
        MenuAction::FindDuplicates => "find_duplicates",
        MenuAction::TagGenres => "tag_genres",
        MenuAction::OpenConsole => "open_console",
        MenuAction::OpenWelcome => "open_welcome",
        MenuAction::OpenAbout => "open_about",
        MenuAction::CloseWindow => "close_window",
        MenuAction::Quit => "quit",
        MenuAction::TogglePostShader => "toggle_post_shader",
        MenuAction::Sleep(SleepPick::Off) => "sleep_off",
        MenuAction::ReportIssue => "report_issue",
        MenuAction::OpenDiscussions => "open_discussions",
        MenuAction::OpenChat => "open_chat",
        _ => return None,
    })
}
