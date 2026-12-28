use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SleepPick {
    Off,
    Min15,
    Min30,
    Min60,
    Min90,
}

impl SleepPick {
    pub(super) fn minutes(self) -> Option<u64> {
        match self {
            SleepPick::Off => None,
            SleepPick::Min15 => Some(15),
            SleepPick::Min30 => Some(30),
            SleepPick::Min60 => Some(60),
            SleepPick::Min90 => Some(90),
        }
    }

    #[cfg(any(target_os = "macos", test))]
    fn id(self) -> &'static str {
        match self {
            SleepPick::Off => "off",
            SleepPick::Min15 => "15",
            SleepPick::Min30 => "30",
            SleepPick::Min60 => "60",
            SleepPick::Min90 => "90",
        }
    }

    fn from_id(id: &str) -> Option<SleepPick> {
        Some(match id {
            "off" => SleepPick::Off,
            "15" => SleepPick::Min15,
            "30" => SleepPick::Min30,
            "60" => SleepPick::Min60,
            "90" => SleepPick::Min90,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy)]
pub(crate) enum MenuAction {
    NewWindow,
    EmptyWindow,
    TogglePlayback,
    Stop,
    AbRepeat,
    GoToTime,
    Sleep(SleepPick),
    /// A speed in hundredths, so 150 is one and a half times.
    Speed(u16),
    /// A pitch shift, as the Set Pitch command's argument holds it.
    Pitch(&'static str),
    ToggleKeepPitch,
    Next,
    Previous,
    OpenSettings,
    OpenAddons,
    BrowseWorkspaces,
    OpenStats,
    OpenRecap,
    OpenHealth,
    OpenPowerSearch,
    OpenQuickPlay,
    OpenCommandPalette,
    OpenConsole,
    OpenTasks,
    OpenEqualizer,
    RescanLibrary,
    MeasureReplayGain,
    AnalyzeTempo,
    BuildAcoustic,
    FillSortNames,
    RomanizeLibrary,
    DownloadLyrics,
    FindDuplicates,
    TagGenres,
    OpenSignals,
    OpenComposition,
    OpenWelcome,
    OpenAbout,
    ReportIssue,
    OpenChat,
    OpenDiscord,
    ToggleMenubar,
    ToggleDecorations,
    ToggleDesignMode,
    PickColor,
    ToggleArtTheming,
    ToggleArtTint,
    TogglePostShader,
    ImportWorkspace,
    ExportWorkspace,
    ConvertLayoutToCanvas,
    OpenPanel(&'static PanelDef),
    ToggleQuitToTray,
    CloseWindow,
    Quit,
}

#[derive(Clone, Copy)]
pub(crate) struct MenuItem {
    pub(crate) label: &'static str,
    pub(crate) icon: &'static str,
    pub(crate) action: MenuAction,
}

#[derive(Clone, PartialEq, Eq, gpui::Action)]
#[action(namespace = rox, no_json)]
pub(crate) struct MenuCommand {
    pub(crate) command: String,
}

impl MenuAction {
    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn command_id(self) -> Option<String> {
        let id = match self {
            MenuAction::TogglePlayback
            | MenuAction::OpenSettings
            | MenuAction::OpenStats
            | MenuAction::OpenRecap
            | MenuAction::Quit => return None,
            MenuAction::NewWindow => "new-window".into(),
            MenuAction::EmptyWindow => "empty-window".into(),
            MenuAction::Stop => "stop".into(),
            MenuAction::AbRepeat => "ab-repeat".into(),
            MenuAction::GoToTime => "go-to-time".into(),
            MenuAction::Sleep(pick) => format!("sleep:{}", pick.id()),
            MenuAction::Speed(percent) => format!("speed:{percent}"),
            MenuAction::Pitch(semitones) => format!("pitch:{semitones}"),
            MenuAction::ToggleKeepPitch => "toggle-keep-pitch".into(),
            MenuAction::Next => "next".into(),
            MenuAction::Previous => "previous".into(),
            MenuAction::OpenHealth => "health".into(),
            MenuAction::OpenPowerSearch => "power-search".into(),
            MenuAction::OpenQuickPlay => "quick-play".into(),
            MenuAction::OpenCommandPalette => "command-palette".into(),
            MenuAction::OpenConsole => "console".into(),
            MenuAction::OpenTasks => "tasks".into(),
            MenuAction::OpenAddons => "addons".into(),
            MenuAction::BrowseWorkspaces => "browse-workspaces".into(),
            MenuAction::OpenEqualizer => "equalizer".into(),
            MenuAction::RescanLibrary => "rescan-library".into(),
            MenuAction::MeasureReplayGain => "measure-replaygain".into(),
            MenuAction::AnalyzeTempo => "analyze-tempo".into(),
            MenuAction::BuildAcoustic => "build-acoustic".into(),
            MenuAction::FillSortNames => "fill-sort-names".into(),
            MenuAction::RomanizeLibrary => "romanize-library".into(),
            MenuAction::DownloadLyrics => "download-lyrics".into(),
            MenuAction::FindDuplicates => "find-duplicates".into(),
            MenuAction::TagGenres => "tag-genres".into(),
            MenuAction::OpenSignals => "signals".into(),
            MenuAction::OpenComposition => "composition".into(),
            MenuAction::OpenWelcome => "welcome".into(),
            MenuAction::OpenAbout => "about".into(),
            MenuAction::ReportIssue => "report-issue".into(),
            MenuAction::OpenChat => "chat".into(),
            MenuAction::OpenDiscord => "discord".into(),
            MenuAction::ToggleMenubar => "toggle-menubar".into(),
            MenuAction::ToggleDecorations => "toggle-decorations".into(),
            MenuAction::ToggleDesignMode => "toggle-design-mode".into(),
            MenuAction::PickColor => "pick-color".into(),
            MenuAction::ToggleArtTheming => "toggle-art-theming".into(),
            MenuAction::ToggleArtTint => "toggle-art-tint".into(),
            MenuAction::TogglePostShader => "toggle-post-shader".into(),
            MenuAction::ImportWorkspace => "import-workspace".into(),
            MenuAction::ExportWorkspace => "export-workspace".into(),
            MenuAction::ConvertLayoutToCanvas => "layout-to-canvas".into(),
            MenuAction::ToggleQuitToTray => "toggle-quit-to-tray".into(),
            MenuAction::CloseWindow => "close-window".into(),
            // Keyed by registry name: a translator rewording the label would break the round trip.
            MenuAction::OpenPanel(def) => format!("panel:{}", def.name),
        };
        Some(id)
    }

    pub(super) fn from_command_id(id: &str) -> Option<MenuAction> {
        if let Some(pick) = id.strip_prefix("sleep:") {
            return SleepPick::from_id(pick).map(MenuAction::Sleep);
        }
        if let Some(percent) = id.strip_prefix("speed:") {
            return speed_items()
                .into_iter()
                .map(|item| item.action)
                .find(|action| matches!(action, MenuAction::Speed(p) if p.to_string() == percent));
        }
        if let Some(semitones) = id.strip_prefix("pitch:") {
            return pitch_items()
                .into_iter()
                .map(|item| item.action)
                .find(|action| matches!(action, MenuAction::Pitch(held) if *held == semitones));
        }
        if let Some(name) = id.strip_prefix("panel:") {
            return catalog::sections()
                .flat_map(|section| section.panels.iter())
                .find(|def| def.name == name)
                .map(MenuAction::OpenPanel);
        }
        Some(match id {
            "new-window" => MenuAction::NewWindow,
            "empty-window" => MenuAction::EmptyWindow,
            "stop" => MenuAction::Stop,
            "toggle-keep-pitch" => MenuAction::ToggleKeepPitch,
            "ab-repeat" => MenuAction::AbRepeat,
            "go-to-time" => MenuAction::GoToTime,
            "next" => MenuAction::Next,
            "previous" => MenuAction::Previous,
            "health" => MenuAction::OpenHealth,
            "power-search" => MenuAction::OpenPowerSearch,
            "quick-play" => MenuAction::OpenQuickPlay,
            "command-palette" => MenuAction::OpenCommandPalette,
            "console" => MenuAction::OpenConsole,
            "tasks" => MenuAction::OpenTasks,
            "addons" => MenuAction::OpenAddons,
            "browse-workspaces" => MenuAction::BrowseWorkspaces,
            "equalizer" => MenuAction::OpenEqualizer,
            "rescan-library" => MenuAction::RescanLibrary,
            "measure-replaygain" => MenuAction::MeasureReplayGain,
            "analyze-tempo" => MenuAction::AnalyzeTempo,
            "build-acoustic" => MenuAction::BuildAcoustic,
            "fill-sort-names" => MenuAction::FillSortNames,
            "romanize-library" => MenuAction::RomanizeLibrary,
            "download-lyrics" => MenuAction::DownloadLyrics,
            "find-duplicates" => MenuAction::FindDuplicates,
            "tag-genres" => MenuAction::TagGenres,
            "signals" => MenuAction::OpenSignals,
            "composition" => MenuAction::OpenComposition,
            "welcome" => MenuAction::OpenWelcome,
            "about" => MenuAction::OpenAbout,
            "report-issue" => MenuAction::ReportIssue,
            "chat" => MenuAction::OpenChat,
            "discord" => MenuAction::OpenDiscord,
            "toggle-menubar" => MenuAction::ToggleMenubar,
            "toggle-decorations" => MenuAction::ToggleDecorations,
            "toggle-design-mode" => MenuAction::ToggleDesignMode,
            "pick-color" => MenuAction::PickColor,
            "toggle-art-theming" => MenuAction::ToggleArtTheming,
            "toggle-art-tint" => MenuAction::ToggleArtTint,
            "toggle-post-shader" => MenuAction::TogglePostShader,
            "import-workspace" => MenuAction::ImportWorkspace,
            "export-workspace" => MenuAction::ExportWorkspace,
            "layout-to-canvas" => MenuAction::ConvertLayoutToCanvas,
            "toggle-quit-to-tray" => MenuAction::ToggleQuitToTray,
            "close-window" => MenuAction::CloseWindow,
            _ => return None,
        })
    }
}

fn front_workspace_entity(cx: &mut App) -> Option<(AnyWindowHandle, Entity<Workspace>)> {
    cx.default_global::<WorkspaceWindows>()
        .open
        .iter()
        .find_map(|w| Some((w.handle, typed_workspace(&w.workspace)?)))
}

/// The workspace of the window `asked`, or for a window without one the workspace that has
/// `state`'s player, or the front one when that's closed.
pub(crate) fn workspace_playing(
    asked: AnyWindowHandle,
    state: &AppState,
    cx: &mut App,
) -> Option<(AnyWindowHandle, Entity<Workspace>)> {
    let open: Vec<_> = cx
        .default_global::<WorkspaceWindows>()
        .open
        .iter()
        .filter_map(|w| Some((w.handle, typed_workspace(&w.workspace)?)))
        .collect();

    open.iter()
        .find(|(handle, _)| *handle == asked)
        .or_else(|| {
            open.iter()
                .find(|(_, workspace)| workspace.read(cx).state.player == state.player)
        })
        .or(open.first())
        .cloned()
}

/// Deferred: updating a window already on the update stack is refused.
pub(crate) fn with_front_workspace(
    cx: &mut App,
    f: impl FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static,
) {
    cx.defer(move |cx| {
        let Some((handle, workspace)) = front_workspace_entity(cx) else {
            return;
        };
        let _ = handle.update(cx, |_, window, cx| {
            workspace.update(cx, |ws, cx| f(ws, window, cx));
        });
    });
}

pub(crate) fn dock_back_home(panel: Arc<dyn PanelView>, cx: &mut App) {
    with_front_workspace(cx, move |ws, window, cx| {
        let placement = catalog::def_for(panel.panel_name(cx))
            .map(|def| def.placement)
            .unwrap_or(PanelPlacement::Center);

        match placement {
            PanelPlacement::Center => ws.add_center(panel, window, cx),
            PanelPlacement::Bottom => ws.add_bottom(panel, window, cx),
            PanelPlacement::Top => ws.add_top(panel, window, cx),
        }
    });
}

pub(crate) fn trash_tracks(state: AppState, ids: Vec<i64>, cx: &mut App) {
    with_front_workspace(cx, move |ws, window, cx| {
        ws.confirm_trash(state, ids, window, cx)
    });
}

pub(crate) fn confirm_delete(ask: rox_panel_api::openers::Confirm, cx: &mut App) {
    with_front_workspace(cx, move |ws, window, cx| {
        ws.raise_confirm(LayoutDialog::ConfirmDelete(ask), window, cx);
    });
}

/// A library file that isn't a database gets one offer to start over, once the open has said
/// so. It never moves unasked.
pub(super) fn offer_fresh_library(
    library: &Entity<Library>,
    player: &Entity<Player>,
    cx: &mut App,
) {
    let player = player.clone();
    cx.subscribe(library, move |library, event, cx| {
        if matches!(event, LibraryEvent::OpenFailed) && library.read(cx).damaged() {
            ask_fresh_library(library, player.clone(), cx);
        }
    })
    .detach();
}

/// The status line words a failed write, but a hidden menubar takes the status line with it.
/// The setting is global, so it holds for every workspace window: the toast goes to the front
/// one, keyed so a new failure replaces the last instead of stacking.
pub(super) fn toast_failed_writes(library: &Entity<Library>, cx: &mut App) {
    cx.subscribe(library, |_, event, cx| {
        let LibraryEvent::WriteFailed(line) = event else {
            return;
        };
        if !settings::hide_menubar() {
            return;
        }

        let line = line.clone();
        with_front_workspace(cx, move |_, window, cx| {
            rox_panel_api::toast::Toast::new(panel::Tone::Bad, line)
                .key("library-write-failed")
                .show(window, cx);
        });
    })
    .detach();
}

/// Keyed, so a run of skips, or the stop after them, replaces the toast before it.
pub(super) fn toast_play_failures(player: &Entity<Player>, cx: &mut App) {
    use rox_playback::failure::Failure;
    use rox_services::player::{PlayFailed, failure_lines};

    cx.subscribe(player, |player, PlayFailed(failure), cx| {
        let (title, body) = failure_lines(failure);
        let tone = match failure {
            Failure::Skipped { .. } => panel::Tone::Warn,
            Failure::Run { .. } | Failure::Folder { .. } => panel::Tone::Bad,
        };
        let retries = matches!(failure, Failure::Folder { .. });
        let player = player.downgrade();

        with_front_workspace(cx, move |_, window, cx| {
            let mut toast = rox_panel_api::toast::Toast::new(tone, body)
                .title(title)
                .key("play-failed");

            if retries {
                toast = toast.action(
                    rox_i18n::t!("player-failed-retry"),
                    icons::REFRESH_CW,
                    move |_, cx| {
                        player.update(cx, |player, _| player.retry()).ok();
                    },
                );
            }

            toast.show(window, cx);
        });
    })
    .detach();
}

/// The engine checks a missing file's library folder, so it hears of every change to the list.
pub(super) fn follow_library_roots(
    library: &Entity<Library>,
    player: &Entity<Player>,
    cx: &mut App,
) {
    let roots = library.read(cx).roots();
    player.update(cx, |player, _| player.set_library_roots(roots));

    let player = player.downgrade();
    cx.observe(library, move |library, cx| {
        let roots = library.read(cx).roots();
        player
            .update(cx, |player, _| player.set_library_roots(roots))
            .ok();
    })
    .detach();
}

fn ask_fresh_library(library: Entity<Library>, player: Entity<Player>, cx: &mut App) {
    let ask = rox_panel_api::openers::Confirm {
        title: rox_i18n::t!("library-damaged-title"),
        body: rox_i18n::t!("library-damaged-body"),
        yes: rox_i18n::t!("library-damaged-yes"),
        run: Box::new(move |cx| {
            library.update(cx, |library, cx| library.start_fresh(cx));

            // The saved session's ids named rows in the file just set aside.
            if !library.read(cx).damaged() {
                player.update(cx, |player, cx| player.forget_restore(cx));
            }
        }),
    };
    confirm_delete(ask, cx);
}

pub(crate) fn go_to_source(
    state: AppState,
    source: String,
    target: rox_services::plugins::Target,
    window: &mut Window,
    cx: &mut App,
) {
    if source_browser::go_to_open(&state, &source, &target, window, cx) {
        return;
    }

    with_front_workspace(cx, move |ws, window, cx| {
        let browser = source_browser::opened_at(ws.state.clone(), source, &target, window, cx);
        ws.add_center(Arc::new(browser), window, cx);
    });
}

/// Brings up the panel already on `source` in the front window, in a Navigation, a tab or
/// anywhere else it sits, and leaves it on the place it's at.
pub(crate) fn open_source(source: String, cx: &mut App) {
    cx.defer(move |cx| {
        let Some((handle, _)) = rox_panel_api::windows::front_workspace(cx) else {
            return;
        };

        let shown = handle.update(cx, |_, window, cx| {
            let browses = |panel: &Arc<dyn PanelView>, cx: &App| {
                panel
                    .view()
                    .downcast::<SourceBrowserPanel>()
                    .is_ok_and(|browser| browser.read(cx).source() == source)
            };
            if crate::panels::navigation::tabs::raise_where(browses, window, cx) {
                window.activate_window();
                return true;
            }

            if rox_services::plugins::unavailable(&source).is_some() {
                rox_panel_api::panel_settings::open_app_page(
                    crate::needs::PLUGINS_PAGE,
                    window,
                    cx,
                );
                return true;
            }

            false
        });
        if !matches!(shown, Ok(false)) {
            return;
        }

        with_front_workspace(cx, move |ws, window, cx| {
            let config = SourceBrowserConfig {
                source,
                ..SourceBrowserConfig::default()
            };
            let state = ws.state.clone();
            let browser = cx.new(|cx| SourceBrowserPanel::new(state, config, window, cx));

            ws.add_center(Arc::new(browser), window, cx);
            window.activate_window();
        });
    });
}

pub(super) fn run_menu_command(command: &str, cx: &mut App) {
    let Some((kind, name)) = command.split_once(':') else {
        match command {
            "workspace-save-new" => {
                with_front_workspace(cx, |ws, window, cx| {
                    ws.open_save_workspace_dialog(window, cx)
                });
            }
            "layout-save-new" => {
                with_front_workspace(cx, |ws, window, cx| ws.open_save_dialog(window, cx));
            }
            _ => {
                if let Some(action) = MenuAction::from_command_id(command) {
                    with_front_workspace(cx, move |ws, window, cx| ws.run(action, window, cx));
                }
            }
        }
        return;
    };
    let name = name.to_string();
    match kind {
        "workspace-apply" => with_front_workspace(cx, move |ws, _, cx| {
            ws.run_workspace(name, WorkspaceTarget::Apply, cx)
        }),
        "workspace-save" => with_front_workspace(cx, move |ws, _, cx| {
            ws.run_workspace(name, WorkspaceTarget::Overwrite, cx)
        }),
        "layout-new" => with_front_workspace(cx, move |ws, _, cx| {
            ws.run_layout(name, LayoutTarget::NewWindow, cx)
        }),
        "layout-save" => with_front_workspace(cx, move |ws, _, cx| {
            ws.run_layout(name, LayoutTarget::Overwrite, cx)
        }),
        "layout-apply" => with_front_workspace(cx, move |ws, _, cx| {
            ws.run_layout(name, LayoutTarget::Apply, cx)
        }),
        "kept-look" => {
            if let Some(kept) = settings::look_history::list()
                .into_iter()
                .find(|kept| kept.path.file_name().is_some_and(|file| *file == *name))
            {
                restore_kept_look_in_front(kept.path, cx);
            }
        }
        "panel-preset"
        | "panel-preset-window"
        | "panel-preset-global"
        | "panel-preset-global-window" => {
            let (scope, target) = match kind {
                "panel-preset" => (SaveScope::Workspace, PanelTarget::Open),
                "panel-preset-window" => (SaveScope::Workspace, PanelTarget::NewWindow),
                "panel-preset-global" => (SaveScope::Global, PanelTarget::Open),
                _ => (SaveScope::Global, PanelTarget::NewWindow),
            };
            with_front_workspace(cx, move |ws, window, cx| {
                ws.run_panel_preset(scope, name, target, window, cx)
            })
        }
        // "<plugin>/<entry>": a plugin id has no slash, an entry name may.
        "plugin-panel" | "plugin-panel-window" => {
            let target = match kind {
                "plugin-panel" => PanelTarget::Open,
                _ => PanelTarget::NewWindow,
            };
            if let Some((plugin, entry)) = name.split_once('/') {
                let (plugin, entry) = (plugin.to_string(), entry.to_string());
                with_front_workspace(cx, move |ws, window, cx| {
                    ws.run_plugin_panel(&plugin, &entry, target, window, cx)
                });
            }
        }

        "renderer-panel" | "renderer-panel-window" => {
            let target = match kind {
                "renderer-panel" => PanelTarget::Open,
                _ => PanelTarget::NewWindow,
            };
            with_front_workspace(cx, move |ws, window, cx| {
                ws.run_renderer_panel(&name, target, window, cx)
            });
        }

        "panel-window" => {
            if let Some(def) = catalog::sections()
                .flat_map(|section| section.panels.iter())
                .find(|def| def.name == name)
            {
                with_front_workspace(cx, move |ws, window, cx| {
                    ws.open_panel_window(def, window, cx)
                });
            }
        }

        _ => {
            if let Some(action) = MenuAction::from_command_id(command) {
                with_front_workspace(cx, move |ws, window, cx| ws.run(action, window, cx));
            }
        }
    }
}

pub(crate) fn panel_items(panels: &'static [PanelDef]) -> Vec<MenuItem> {
    panels.iter().map(panel_menu_item).collect()
}

pub(crate) fn panel_menu_item(def: &'static PanelDef) -> MenuItem {
    MenuItem {
        label: def.label,
        icon: def.icon,
        action: MenuAction::OpenPanel(def),
    }
}

pub(crate) const VOLUME_STEP: f32 = 0.05;

pub(super) fn nudge_volume(delta: f32, cx: &mut App) {
    with_front_workspace(cx, move |ws, _, cx| {
        ws.state
            .player
            .update(cx, |player, cx| player.nudge_volume(delta, cx));
    });
}

pub(super) fn step_speed(steps: f64, cx: &mut App) {
    with_front_workspace(cx, move |ws, _, cx| {
        ws.state
            .player
            .update(cx, |player, cx| player.step_speed(steps, cx));
    });
}

pub(super) fn run_menu_action(action: MenuAction, cx: &mut App) {
    with_front_workspace(cx, move |ws, window, cx| ws.run(action, window, cx));
}

pub(super) fn nudge_font_size(delta: f32, cx: &mut App) {
    set_font_size(palette::app_font_size() + delta, cx);
}

pub(super) fn set_font_size(size: f32, cx: &mut App) {
    let size = size.clamp(palette::FONT_SIZE_MIN, palette::FONT_SIZE_MAX);
    rox_core::settings::declared::APP_FONT_SIZE.set(size, cx);
}
