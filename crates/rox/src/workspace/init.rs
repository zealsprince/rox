use super::*;
use rox_core::settings::declared;
use rox_panel_api::actions::PickColor;

actions!(
    rox,
    [
        OpenSettings,
        OpenAddons,
        BrowseWorkspaces,
        OpenStats,
        OpenRecap,
        ExportListens,
        OpenHealth,
        OpenPowerSearch,
        OpenQuickPlay,
        OpenCommandPalette,
        IncreaseFontSize,
        DecreaseFontSize,
        ResetFontSize,
        TogglePostShader,
        HideApp,
        HideOthers,
        ShowAll,
        CheckForUpdates,
        Quit,
        NewWindow,
        OpenConsole,
        OpenTasks,
        RescanLibrary,
        MeasureReplayGain,
        AnalyzeTempo,
        BuildAcoustic,
        FillSortNames,
        RomanizeLibrary,
        DownloadLyrics,
        FindDuplicates,
        TagGenres,
        OpenWelcome,
        OpenAbout,
        OpenEqualizer,
        OpenPresetPicker,
        NextTrack,
        PreviousTrack,
        StopPlayback,
        StepBackward,
        StepForward,
        OpenGoTo,
        AbRepeat,
        AddBookmark,
        AddNamedBookmark,
        PrevBookmark,
        NextBookmark,
        Cue,
        CuePrev,
        CueNext,
        CueClear,
        PlayRandom,
        ToggleMute,
        ToggleShuffle,
        CycleLoop,
        ToggleStopAfter,
        VolumeUp,
        VolumeDown,
        OpenSignals,
        OpenComposition,
        NewEmptyWindow,
        ImportWorkspace,
        ConvertLayoutToCanvas,
        ToggleQuitToTray,
        ToggleMenubar,
        ToggleDecorations,
        ToggleDesignMode,
        ToggleResizeLock,
        ToggleArtTheming,
        ToggleArtTint,
        ToggleTheme,
        ClosePanelAction,
        ToggleContinuation,
        ToggleCrossfade,
        ToggleCrossfadeAlbums,
        ToggleKeepGroupings,
        ToggleKeepPitch,
        ToggleSpeed,
        SpeedUp,
        SpeedDown,
        SleepOff,
        PlaySimilar,
        ClearQueue,
        AbClear,
        CycleShuffleMode,
        ToggleEq,
        FlattenEq,
        ToggleExclusiveOutput,
        CycleReplayGainMode,
        ToggleFavourite,
        RenameTrack,
        TrashSelection,
        EditTags,
        PlayNext,
        AddToQueue,
        AbortScan,
        ToggleSeams,
        ToggleDoubleSize,
        ToggleReadings,
        ToggleScrobbling,
        ToggleDiscord,
        ToggleBroadcast,
        ToggleCapture,
        ToggleMilkdropBackdrop,
        ToggleMilkdropHardCuts,
        RandomMilkdropPreset,
        ToggleMilkdropLock,
        ToggleBackdropShader,
        ToggleBackdropAllWindows,
        ToggleWatchFolders,
        ToggleMini,
        SaveLayout,
        SaveWorkspace,
        ReportIssue,
        OpenChat,
        OpenDiscord
    ]
);

/// Switches to the layout named, or back to the primary when it's the one showing.
#[derive(Clone, Default, PartialEq, Eq, gpui::Action)]
#[action(namespace = rox, no_json)]
pub(crate) struct SwitchLayout {
    pub(crate) name: String,
}

/// Plays at the speed named, as a multiple of normal.
#[derive(Clone, Default, PartialEq, Eq, gpui::Action)]
#[action(namespace = rox, no_json)]
pub(crate) struct SetSpeed {
    pub(crate) speed: String,
}

/// Runs a plugin's action by `<plugin>/<action>`, as a button or a key holds it.
#[derive(Clone, Default, PartialEq, Eq, gpui::Action)]
#[action(namespace = rox, no_json)]
pub(crate) struct RunPluginAction {
    pub(crate) name: String,
}

pub fn init(cx: &mut App) {
    closed::init(cx);
    rox_dock::on_panel_dropped(cx, launcher::panel_dropped);
    crate::composite::init(cx);
    crate::panels::navigation::steer::init(cx);
    crate::commands::init(cx);
    cx.on_action(|_: &HideApp, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &Quit, cx| cx.quit());

    cx.on_app_quit(|cx| {
        persist_open_workspaces(cx);
        async {}
    })
    .detach();
    cx.on_action(|_: &CloseWindow, cx| close_active_window(cx));

    cx.on_action(|command: &MenuCommand, cx| run_menu_command(&command.command, cx));

    cx.on_action(|_: &TogglePlayback, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state
                .player
                .update(cx, |player, _| player.toggle_pause());
        });
    });
    // No double fire: gpui only reaches global listeners when no element listener stopped
    // propagation (`dispatch_action_on_node`).
    cx.on_action(|_: &SeekBackward, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.player.update(cx, |player, _| player.seek_by(-5.0));
        });
    });

    cx.on_action(|_: &SeekForward, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.player.update(cx, |player, _| player.seek_by(5.0));
        });
    });

    cx.on_action(|_: &StepBackward, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.player.read(cx).step_by(true);
        });
    });

    cx.on_action(|_: &StepForward, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.player.read(cx).step_by(false);
        });
    });

    cx.on_action(|_: &OpenGoTo, cx| {
        with_front_workspace(cx, |ws, window, cx| ws.toggle_goto(window, cx));
    });

    cx.on_action(|_: &OpenQuickPlay, cx| {
        with_front_workspace(cx, |ws, window, cx| ws.toggle_quick_play(window, cx));
    });

    cx.on_action(|_: &OpenCommandPalette, cx| {
        with_front_workspace(cx, |ws, window, cx| ws.toggle_palette(window, cx));
    });

    cx.on_action(|_: &FocusSearch, cx| {
        with_front_workspace(cx, |ws, window, cx| {
            ws.dock.update(cx, |dock, cx| {
                dock.focus_panel_named("search", window, cx);
            });
        });
    });
    cx.on_action(|_: &OpenSettings, cx| {
        with_front_workspace(cx, |ws, window, cx| {
            crate::settings::window::open(
                ws.state.clone(),
                cx.entity().downgrade(),
                window.window_handle(),
                ws.dock.clone(),
                cx,
            );
        });
    });
    cx.on_action(|_: &OpenStats, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            crate::stats_window::open(ws.state.clone(), cx);
        });
    });
    cx.on_action(|_: &OpenRecap, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            crate::stats_window::open_recap(ws.state.clone(), cx);
        });
    });
    cx.on_action(|_: &ExportListens, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            crate::stats_window::export(ws.state.clone(), cx);
        });
    });
    cx.on_action(|_: &OpenHealth, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            crate::health_window::open(ws.state.clone(), cx);
        });
    });
    cx.on_action(|_: &OpenPowerSearch, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            crate::search_window::open(ws.state.clone(), cx);
        });
    });

    cx.on_action(|_: &RescanLibrary, cx| {
        with_front_workspace(cx, |ws, _, cx| ws.rescan_library(cx));
    });
    cx.on_action(|_: &MeasureReplayGain, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.start_pass_prompt(pass_prompt::Pass::ReplayGain, cx);
        });
    });
    cx.on_action(|_: &AnalyzeTempo, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.start_pass_prompt(
                pass_prompt::Pass::Tempo {
                    retry_refused: false,
                },
                cx,
            );
        });
    });
    cx.on_action(|_: &BuildAcoustic, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.start_pass_prompt(pass_prompt::Pass::Acoustic, cx);
        });
    });
    cx.on_action(|_: &FillSortNames, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.start_pass_prompt(
                pass_prompt::Pass::SortNames {
                    scope: crate::sortnames_job::Scope::default(),
                },
                cx,
            );
        });
    });
    cx.on_action(|_: &RomanizeLibrary, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.start_pass_prompt(pass_prompt::Pass::Romanize, cx);
        });
    });
    cx.on_action(|_: &DownloadLyrics, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.start_pass_prompt(pass_prompt::Pass::Lyrics, cx);
        });
    });
    cx.on_action(|_: &FindDuplicates, cx| {
        with_front_workspace(cx, |ws, _, cx| ws.open_duplicates(cx));
    });
    cx.on_action(|_: &TagGenres, cx| {
        with_front_workspace(cx, |ws, _, cx| ws.open_genre_tagger(cx));
    });

    cx.on_action(|_: &IncreaseFontSize, cx| nudge_font_size(1.0, cx));
    cx.on_action(|_: &DecreaseFontSize, cx| nudge_font_size(-1.0, cx));
    cx.on_action(|_: &ResetFontSize, cx| set_font_size(palette::FONT_SIZE_DEFAULT, cx));

    cx.on_action(|_: &TogglePostShader, cx| toggle_post_shader(cx));

    cx.on_action(|_: &NewWindow, cx| crate::open_workspace(cx));
    cx.on_action(|_: &OpenConsole, cx| crate::console_window::open(cx));
    cx.on_action(|_: &OpenTasks, cx| crate::tasks_window::open(cx));
    cx.on_action(|_: &OpenAddons, cx| crate::addons_window::open(cx));
    cx.on_action(|_: &BrowseWorkspaces, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            crate::workspaces_window::open(ws.state.clone(), cx);
        });
    });
    cx.on_action(|_: &OpenEqualizer, cx| crate::eq_window::open(cx));
    cx.on_action(|_: &OpenPresetPicker, cx| {
        crate::milkdrop_picker::open(Box::new(crate::backdrop_visual::BackdropHost), cx)
    });
    cx.on_action(|_: &OpenWelcome, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            crate::startup::welcome_window::open(ws.state.clone(), cx);
        });
    });
    cx.on_action(|_: &OpenAbout, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            crate::startup::about_window::open(ws.state.clone(), cx);
        });
    });
    cx.on_action(|_: &CheckForUpdates, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            crate::startup::about_window::open_and_check(ws.state.clone(), cx);
        });
    });
    cx.on_action(|_: &NextTrack, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.player.update(cx, |player, cx| player.next(cx));
        });
    });
    cx.on_action(|_: &PreviousTrack, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.player.update(cx, |player, cx| player.prev(cx));
        });
    });
    cx.on_action(|_: &StopPlayback, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.player.update(cx, |player, cx| player.stop(cx));
        });
    });

    cx.on_action(|_: &AbRepeat, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            if !rox_panel_api::position_bound::allowed(&ws.state, cx) {
                return;
            }

            ws.state.player.update(cx, |player, cx| player.ab_mark(cx));
        });
    });

    cx.on_action(|_: &AddBookmark, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            if !rox_panel_api::position_bound::allowed(&ws.state, cx) {
                return;
            }

            crate::bookmark_dialog::drop_here(ws.state.clone(), false, cx);
        });
    });
    cx.on_action(|_: &AddNamedBookmark, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            if !rox_panel_api::position_bound::allowed(&ws.state, cx) {
                return;
            }

            crate::bookmark_dialog::drop_here(ws.state.clone(), true, cx);
        });
    });

    cx.on_action(|_: &PrevBookmark, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            rox_panel_api::bookmark_ui::step(&ws.state, false, cx);
        });
    });
    cx.on_action(|_: &NextBookmark, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            rox_panel_api::bookmark_ui::step(&ws.state, true, cx);
        });
    });

    cx.on_action(|_: &Cue, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            if !rox_panel_api::position_bound::allowed(&ws.state, cx) {
                return;
            }
            let Some(now) = ws.state.player.read(cx).now_playing() else {
                return;
            };

            let position_ms = (now.position_secs.max(0.0) * 1000.0).round() as u32;
            ws.state.cues.update(cx, |cues, cx| {
                cues.add(&now.key, position_ms, cx);
            });
        });
    });
    cx.on_action(|_: &CuePrev, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            rox_panel_api::cue_ui::step(&ws.state, false, cx);
        });
    });
    cx.on_action(|_: &CueNext, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            rox_panel_api::cue_ui::step(&ws.state, true, cx);
        });
    });

    cx.on_action(|_: &CueClear, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            rox_panel_api::cue_ui::clear(&ws.state, cx);
        });
    });

    cx.on_action(|_: &PlayRandom, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            let library = ws.state.library.clone();
            ws.state
                .player
                .update(cx, |player, cx| player.play_random(&library, cx));
        });
    });

    cx.on_action(|_: &ToggleMute, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state
                .player
                .update(cx, |player, cx| player.toggle_mute(cx));
        });
    });
    cx.on_action(|_: &ToggleShuffle, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state
                .player
                .update(cx, |player, cx| player.toggle_shuffle(cx));
        });
    });
    cx.on_action(|_: &CycleLoop, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.player.update(cx, |player, cx| {
                player.cycle_loop(cx);
                cx.notify();
            });
        });
    });
    cx.on_action(|_: &ToggleStopAfter, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state
                .player
                .update(cx, |player, cx| player.toggle_stop_after(cx));
        });
    });

    cx.on_action(|_: &ToggleContinuation, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state
                .player
                .update(cx, |player, cx| player.toggle_continuation(cx));
        });
    });

    cx.on_action(|_: &SleepOff, cx| run_menu_action(MenuAction::Sleep(SleepPick::Off), cx));

    cx.on_action(|_: &ClearQueue, cx| {
        with_front_workspace(cx, |ws, _, cx| ws.state.player.read(cx).clear_queue());
    });

    cx.on_action(|_: &AbClear, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.player.update(cx, |player, cx| player.ab_clear(cx));
        });
    });

    cx.on_action(|_: &PlaySimilar, cx| {
        if !settings::similarity_ready() {
            return;
        }

        with_front_workspace(cx, |ws, _, cx| {
            let library = ws.state.library.clone();
            ws.state
                .player
                .update(cx, |player, cx| player.play_similar(&library, cx));
        });
    });

    cx.on_action(|_: &CycleShuffleMode, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.player.update(cx, |player, cx| {
                let similar = rox_services::player::similar_ready();
                let modes: Vec<ShuffleMode> = ShuffleMode::ALL
                    .into_iter()
                    .filter(|mode| similar || *mode != ShuffleMode::Similar)
                    .collect();
                let at = modes
                    .iter()
                    .position(|mode| *mode == player.shuffle_mode())
                    .unwrap_or(0);

                player.set_shuffle_mode(modes[(at + 1) % modes.len()], cx);
            });
        });
    });

    cx.on_action(|_: &ToggleKeepGroupings, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.player.update(cx, |player, cx| {
                let on = !player.keep_groupings();
                player.set_keep_groupings(on, cx);
            });
        });
    });

    cx.on_action(|_: &ToggleCrossfade, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state
                .player
                .update(cx, |player, cx| player.toggle_crossfade(cx));
        });
    });

    cx.on_action(|_: &ToggleSpeed, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state
                .player
                .update(cx, |player, cx| player.toggle_speed(cx));
        });
    });

    cx.on_action(|_: &SpeedUp, cx| step_speed(1.0, cx));
    cx.on_action(|_: &SpeedDown, cx| step_speed(-1.0, cx));

    cx.on_action(|set: &SetSpeed, cx| {
        let Some(speed) = rox_panel_api::buttons::speed_arg(&set.speed) else {
            return;
        };

        with_front_workspace(cx, move |ws, _, cx| {
            ws.state
                .player
                .update(cx, |player, cx| player.glide_speed(speed, cx));
        });
    });

    cx.on_action(|_: &ToggleKeepPitch, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.player.update(cx, |player, cx| {
                let on = !player.keep_pitch();
                player.set_keep_pitch(on, cx);
            });
        });
    });

    cx.on_action(|_: &ToggleCrossfadeAlbums, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.player.update(cx, |player, cx| {
                let on = !player.crossfade_albums();
                player.set_crossfade_albums(on, cx);
            });
        });
    });

    cx.on_action(|_: &CycleReplayGainMode, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.player.update(cx, |player, cx| {
                let next = match player.replay_gain().mode {
                    GainModeSetting::Off => GainModeSetting::Track,
                    GainModeSetting::Track => GainModeSetting::Album,
                    GainModeSetting::Album => GainModeSetting::Off,
                };
                player.set_replay_gain_mode(next, cx);
            });
        });
    });

    cx.on_action(|_: &ToggleExclusiveOutput, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.player.update(cx, |player, cx| {
                let on = !player.exclusive_output();
                player.set_exclusive_output(on, cx);
            });
        });
    });

    cx.on_action(|_: &ToggleEq, cx| {
        rox_services::player::set_eq_enabled(!rox_services::player::eq_enabled(), cx);
    });

    cx.on_action(|_: &FlattenEq, cx| rox_services::player::flatten_eq(cx));

    cx.on_action(|_: &ToggleFavourite, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            let Some(key) = ws.state.player.read(cx).now_playing().map(|now| now.key) else {
                return;
            };

            let Some(id) = ws.state.library.read(cx).id_for_key(&key) else {
                return;
            };

            rox_services::plugin_favourites::toggle(&ws.state.library, id, cx);
        });
    });

    cx.on_action(|_: &RenameTrack, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            let Some(&id) = ws.state.selection.read(cx).tracks().first() else {
                return;
            };

            crate::tags::title::open(ws.state.clone(), id, cx);
        });
    });

    cx.on_action(|_: &TrashSelection, cx| {
        with_front_workspace(cx, |ws, window, cx| {
            let ids = ws.state.selection.read(cx).tracks().to_vec();
            ws.confirm_trash(ws.state.clone(), ids, window, cx);
        });
    });

    cx.on_action(|_: &EditTags, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            let ids = ws.state.selection.read(cx).tracks().to_vec();
            let files = ws.state.library.read(cx).local_ids(&ids);
            if files.is_empty() {
                return;
            }

            crate::tags::editor::open(ws.state.clone(), files, cx);
        });
    });

    cx.on_action(|_: &PlayNext, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            let ids = ws.state.selection.read(cx).tracks().to_vec();
            panel::queue_tracks(&ws.state, &ids, true, cx);
        });
    });

    cx.on_action(|_: &AddToQueue, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            let ids = ws.state.selection.read(cx).tracks().to_vec();
            panel::queue_tracks(&ws.state, &ids, false, cx);
        });
    });

    // Reached only when the focused panel has no jump of its own.
    cx.on_action(|_: &JumpToPlaying, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.jumps.update(cx, |jumps, cx| jumps.jump(cx));
        });
    });

    cx.on_action(|_: &AbortScan, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state
                .library
                .update(cx, |library, cx| library.abort_scan(cx));
        });
    });
    cx.on_action(|_: &VolumeUp, cx| nudge_volume(VOLUME_STEP, cx));
    cx.on_action(|_: &VolumeDown, cx| nudge_volume(-VOLUME_STEP, cx));

    cx.on_action(|_: &OpenSignals, cx| run_menu_action(MenuAction::OpenSignals, cx));
    cx.on_action(|_: &OpenComposition, cx| run_menu_action(MenuAction::OpenComposition, cx));
    cx.on_action(|_: &NewEmptyWindow, cx| run_menu_action(MenuAction::EmptyWindow, cx));
    cx.on_action(|_: &ImportWorkspace, cx| run_menu_action(MenuAction::ImportWorkspace, cx));
    cx.on_action(|_: &ConvertLayoutToCanvas, cx| {
        run_menu_action(MenuAction::ConvertLayoutToCanvas, cx)
    });
    cx.on_action(|_: &ToggleQuitToTray, cx| run_menu_action(MenuAction::ToggleQuitToTray, cx));
    cx.on_action(|_: &ToggleMenubar, cx| run_menu_action(MenuAction::ToggleMenubar, cx));
    cx.on_action(|_: &ToggleDecorations, cx| run_menu_action(MenuAction::ToggleDecorations, cx));
    cx.on_action(|_: &PickColor, cx| run_menu_action(MenuAction::PickColor, cx));
    cx.on_action(|_: &ToggleDesignMode, cx| run_menu_action(MenuAction::ToggleDesignMode, cx));
    cx.on_action(|_: &ToggleArtTheming, cx| run_menu_action(MenuAction::ToggleArtTheming, cx));
    cx.on_action(|_: &ToggleArtTint, cx| run_menu_action(MenuAction::ToggleArtTint, cx));

    cx.on_action(|_: &ToggleTheme, cx| {
        let next = match palette::mode() {
            palette::Mode::Dark => settings::Theme::Light,
            palette::Mode::Light => settings::Theme::Dark,
        };
        declared::THEME.set(next, cx);
    });

    cx.on_action(|_: &ToggleResizeLock, cx| {
        declared::RESIZE_LOCK.set(!settings::resize_lock(), cx);
    });

    cx.on_action(|_: &ToggleDoubleSize, cx| {
        declared::UI_SCALE.set(settings::double_size_flipped(), cx);
    });

    cx.on_action(|_: &ToggleSeams, cx| {
        declared::SEAMS.set(!settings::seams(), cx);
    });

    cx.on_action(|_: &ToggleReadings, cx| {
        declared::SHOW_READINGS.set(!settings::show_readings(), cx);
    });

    cx.on_action(|_: &ToggleScrobbling, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            ws.state.scrobbler.update(cx, |scrobbler, cx| {
                let on = !scrobbler.scrobbling();
                scrobbler.set_scrobbling(on, cx);
            });
            refresh_all_windows(cx);
        });
    });

    cx.on_action(|_: &ToggleDiscord, cx| {
        with_front_workspace(cx, |ws, _, cx| {
            let on = !ws.state.discord.read(cx).enabled();
            Settings::update(move |s| s.accounts.discord.enabled = on);
            ws.state
                .discord
                .update(cx, |discord, cx| discord.reload_config(cx));
            refresh_all_windows(cx);
        });
    });

    cx.on_action(|_: &ToggleBroadcast, cx| {
        let on = !rox_playback::broadcast::enabled();
        Settings::update(move |s| s.broadcast.enabled = on);
        crate::integrations::broadcast::apply();
        refresh_all_windows(cx);
    });

    cx.on_action(|_: &ToggleCapture, cx| {
        let on = !rox_playback::icy::capturing();
        Settings::update(move |s| s.capture.enabled = on);
        rox_services::capture::apply();
        refresh_all_windows(cx);
    });

    cx.on_action(|_: &ToggleMilkdropBackdrop, cx| {
        let mut config = settings::backdrop_visual();
        config.enabled = !config.enabled;
        crate::backdrop_visual::switch(config, cx);
    });

    cx.on_action(|_: &ToggleMilkdropHardCuts, cx| {
        let mut config = settings::backdrop_visual();
        config.hard_cuts = !config.hard_cuts;
        crate::backdrop_visual::switch(config, cx);
    });

    cx.on_action(|_: &RandomMilkdropPreset, cx| crate::backdrop_visual::random_preset(cx));

    cx.on_action(|_: &ToggleBackdropShader, cx| {
        let mut config = backdrop_shader_config();
        config.enabled = !config.enabled;
        write_backdrop_shader(config, cx);
    });

    cx.on_action(|_: &ToggleBackdropAllWindows, cx| {
        set_backdrop_all_windows(!rox_design::palette::backdrop_all_windows(), cx);
    });

    cx.on_action(|_: &ToggleWatchFolders, cx| {
        let Some((_, state)) = rox_panel_api::windows::front_workspace(cx) else {
            return;
        };

        state
            .library
            .update(cx, |library, cx| library.set_watch(!library.watch_on(), cx));
    });

    cx.on_action(|_: &ToggleMilkdropLock, cx| {
        crate::backdrop_visual::set_locked(!settings::backdrop_visual().locked, cx);
    });

    cx.on_action(|_: &ToggleMini, cx| {
        with_front_workspace(cx, |ws, window, cx| ws.toggle_mini(window, cx));
    });

    cx.on_action(|switch: &SwitchLayout, cx| {
        let name = switch.name.clone();
        with_front_workspace(cx, move |ws, window, cx| {
            ws.switch_layout(&name, window, cx)
        });
    });

    cx.on_action(|run: &RunPluginAction, cx| {
        let name = run.name.clone();
        with_front_workspace(cx, move |ws, window, cx| {
            crate::plugin_buttons::run(&name, &ws.state, window, cx)
        });
    });

    cx.on_action(|_: &SaveLayout, cx| {
        with_front_workspace(cx, |ws, window, cx| ws.open_save_dialog(window, cx));
    });

    cx.on_action(|_: &SaveWorkspace, cx| {
        with_front_workspace(cx, |ws, window, cx| {
            ws.open_save_workspace_dialog(window, cx)
        });
    });

    cx.on_action(|_: &ReportIssue, cx| run_menu_action(MenuAction::ReportIssue, cx));
    cx.on_action(|_: &OpenChat, cx| run_menu_action(MenuAction::OpenChat, cx));
    cx.on_action(|_: &OpenDiscord, cx| run_menu_action(MenuAction::OpenDiscord, cx));

    cx.on_action(|_: &ClosePanelAction, cx| {
        with_front_workspace(cx, |_, window, cx| {
            window.dispatch_action(Box::new(rox_dock::ClosePanel), cx);
        });
    });
}
