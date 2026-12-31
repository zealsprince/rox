// Release builds use the GUI subsystem so Windows opens no console next to the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod addons;
mod addons_window;
mod album_page;
mod asset_import;
mod autoeq_window;
mod backdrop_renderer;
mod backdrop_visual;
mod bake;
mod bake_dialog;
mod bookmark_dialog;
mod canvas;
mod check;
mod cjk_fonts;
mod command_palette;
mod commands;
mod composite;
mod composition_window;
mod console_window;
mod convert;
mod convert_dialog;
mod documents;
mod duplicates;
mod embeddings;
mod enable_card;
mod eq_presets;
mod eq_window;
mod ffmpeg_setup;
mod goto_dialog;
mod grouping_ask;
mod health_window;
mod hold;
mod icons_window;
mod integrations;
mod keymap;
mod languages;
mod lastfm;
mod listen_play;
mod lyrics;
mod lyrics_job;
#[cfg(test)]
mod menu_aim_tests;
mod menu_hover;
mod milkdrop_picker;
mod milkdrop_shipped;
mod needs;
mod objects;
mod package_card;
mod panel_catalog;
mod panel_presets;
mod panel_settings;
mod panels;
mod pass_prompt;
mod playlist_create;
mod plugin_buttons;
mod power_search;
mod preset_sources;
mod previews;
mod query_rules;
mod quick_play;
mod recap_charts;
mod recap_image;
mod recap_style;
mod recap_window;
mod recordings_job;
mod replaygain_job;
mod romanize_job;
mod search_window;
mod settings;
mod shader_editor;
mod share;
mod signals_window;
mod smart_playlist;
mod sortnames_job;
mod startup;
mod station_directory;
mod stats_window;
mod tasks_window;
mod tempo_job;
mod workspace;
mod workspace_details;
mod workspace_export;
mod workspace_fonts;
mod workspace_icons;
mod workspaces;
mod workspaces_window;

use gpui::{
    App, AppContext, Application, Bounds, SharedString, TitlebarOptions, WindowBounds,
    WindowOptions, point, px, size,
};
use gpui_component::Root;

use rox_core::settings::declared;
use rox_core::settings::{
    MIN_WINDOW_SIZE, Settings, UiScale, WindowState, layouts, note_first_run, note_os_appearance,
    os_decorations, resize_border, seed_os_appearance, set_acoustic_analysis, set_app_font,
    set_app_frame, set_bare_child_windows, set_child_titlebar, set_display_font, set_gain_mode,
    set_language, set_menubar_buttons, set_plugin_favourites, set_plugins_enabled,
    set_tempo_analysis, set_unknown_plugin, split_folders, window_decorations,
};
use rox_core::{APP_ID, logging};
use rox_design::assets::Assets;
use rox_design::palette;
use rox_design::tokens;
use rox_net::providers;
use rox_panel_kit::matching;
use rox_services::acoustic::set_acoustic_model;
use rox_tagging::{cover, genre_tagger, tags};
use workspace::Workspace;

pub(crate) fn window_size_override() -> Option<gpui::Size<gpui::Pixels>> {
    static SIZE: std::sync::OnceLock<Option<(f32, f32)>> = std::sync::OnceLock::new();
    SIZE.get_or_init(|| {
        let mut args = rox_core::settings::flag_args().into_iter();
        while let Some(arg) = args.next() {
            if arg == "--window-size" {
                let value = args.next()?;
                let (w, h) = value.split_once('x')?;
                return Some((w.parse().ok()?, h.parse().ok()?));
            }
        }
        None
    })
    .map(|(w, h)| {
        size(
            px(w).max(MIN_WINDOW_SIZE.width),
            px(h).max(MIN_WINDOW_SIZE.height),
        )
    })
}

pub fn open_workspace(cx: &mut App) {
    open_workspace_with(workspace::WorkspaceStart::Restore, cx);
}

pub fn open_workspace_with(start: workspace::WorkspaceStart, cx: &mut App) {
    open_workspace_window(start, None, None, cx);
}

pub fn open_workspace_adopting(adopt: workspace::Adopted, cx: &mut App) {
    open_workspace_window(workspace::WorkspaceStart::Restore, Some(adopt), None, cx);
}

fn open_workspace_window(
    start: workspace::WorkspaceStart,
    adopt: Option<workspace::Adopted>,
    open: Option<(rox_library::open_files::LaunchMode, Vec<std::path::PathBuf>)>,
    cx: &mut App,
) {
    let settings = Settings::load();
    let saved = settings.windows.main;
    let mut window_bounds = match saved {
        Some(w) => {
            let bounds = Bounds {
                origin: point(px(w.x), px(w.y)),
                size: size(px(w.width), px(w.height)),
            };
            if w.maximized {
                WindowBounds::Maximized(bounds)
            } else {
                WindowBounds::Windowed(bounds)
            }
        }

        None => WindowBounds::Windowed(Bounds::centered(None, size(px(1280.), px(720.)), cx)),
    };
    if let workspace::WorkspaceStart::Preset(name) = &start
        && let Some(s) = layouts::resolve(&settings, name).and_then(|p| p.size)
    {
        window_bounds = WindowBounds::Windowed(Bounds {
            origin: window_bounds.get_bounds().origin,
            size: workspace::outer_size(s),
        });
    }
    // Saved and layout sizes are in the window's own pixels. The flag below is in the display's.
    let scale = rox_core::settings::ui_scale();
    let shown = window_bounds
        .get_bounds()
        .size
        .map(|side| (side * scale).round());
    window_bounds = with_size(window_bounds, shown);

    if let Some(s) = window_size_override() {
        window_bounds = WindowBounds::Windowed(Bounds {
            origin: window_bounds.get_bounds().origin,
            size: s,
        });
    }

    // Any of the sizes above can be past what a display or the GPU surface holds.
    let asked = window_bounds.get_bounds().size;
    let fitted = rox_panel_api::windows::fit_to_displays(asked, cx);
    if fitted != asked {
        log::warn!(
            "main window: {} by {} won't fit any display, opening at {} by {}",
            f32::from(asked.width),
            f32::from(asked.height),
            f32::from(fitted.width),
            f32::from(fitted.height),
        );
        window_bounds = with_size(window_bounds, fitted);
    }
    let place = saved.and_then(|saved| {
        rox_panel_api::windows::saved_place(window_bounds.get_bounds(), saved.display, cx)
    });
    if let Some((_, origin)) = place {
        window_bounds = with_origin(window_bounds, origin);
    } else if let WindowBounds::Windowed(bounds) = &mut window_bounds
        && let Some(origin) = rox_panel_api::windows::pulled_into_view(*bounds, cx)
    {
        bounds.origin = origin;
    }

    // The move once it's open goes to the place chosen here, or it would undo it.
    let origin = window_bounds.get_bounds().origin;
    let saved = saved.map(|saved| WindowState {
        x: origin.x.into(),
        y: origin.y.into(),
        ..saved
    });

    let options = WindowOptions {
        window_bounds: Some(window_bounds),
        display_id: place.map(|(display, _)| display),
        // The platform keeps the minimum it opened with, so it has to hold at every scale.
        window_min_size: Some(MIN_WINDOW_SIZE.map(|side| side * UiScale::SMALLEST.factor())),
        window_decorations: Some(window_decorations()),
        titlebar: Some(TitlebarOptions {
            title: Some(SharedString::from("rox")),
            // Windows and macOS read the caption from this flag, not window_decorations.
            appears_transparent: cfg!(any(target_os = "windows", target_os = "macos"))
                && !os_decorations(),
            ..Default::default()
        }),
        app_id: Some(APP_ID.into()),
        ..Default::default()
    };
    let opened = cx.open_window(options, move |window, cx| {
        // Wayland ignores the creation-time title.
        rox_panel_api::windows::set_window_title(window, "rox");

        window.set_scale_boost(rox_core::settings::ui_scale());
        window.activate_window();
        window.set_resize_border(resize_border());
        window.set_background_appearance(palette::window_appearance(true));
        // The platform's appearance read borrows the Wayland client, already borrowed here.
        note_os_appearance(window.appearance(), cx);
        window
            .observe_window_appearance(|window, cx| {
                note_os_appearance(window.appearance(), cx);
            })
            .detach();
        let workspace = cx.new(|cx| Workspace::new(start, adopt, window, cx));
        // X11 window managers tend to ignore the creation-time position, and Wayland has none.
        workspace.update(cx, |ws, cx| ws.restore_placement(saved, window, cx));

        if let Some((mode, paths)) = open {
            workspace.update(cx, |ws, cx| ws.open_paths(mode, paths, cx));
        }

        documents::drain(cx);
        cx.new(|cx| Root::new(workspace, window, cx))
    });

    if let Err(err) = opened {
        log::error!("main window: couldn't open: {err:#}");

        // A later workspace window failing leaves the ones already open to carry on.
        if rox_panel_api::windows::front_workspace(cx).is_none() {
            startup::no_window::give_up(|| startup::no_window::window_failed(&format!("{err:#}")));
        }
    }
}

fn with_origin(bounds: WindowBounds, origin: gpui::Point<gpui::Pixels>) -> WindowBounds {
    match bounds {
        WindowBounds::Windowed(b) => WindowBounds::Windowed(Bounds { origin, ..b }),
        WindowBounds::Maximized(b) => WindowBounds::Maximized(Bounds { origin, ..b }),
        WindowBounds::Fullscreen(b) => WindowBounds::Fullscreen(Bounds { origin, ..b }),
    }
}

fn with_size(bounds: WindowBounds, size: gpui::Size<gpui::Pixels>) -> WindowBounds {
    match bounds {
        WindowBounds::Windowed(b) => WindowBounds::Windowed(Bounds { size, ..b }),
        WindowBounds::Maximized(b) => WindowBounds::Maximized(Bounds { size, ..b }),
        WindowBounds::Fullscreen(b) => WindowBounds::Fullscreen(Bounds { size, ..b }),
    }
}

fn install_openers() {
    rox_panel_api::openers::install(rox_panel_api::openers::Openers {
        tags_editor: tags::editor::open,
        tags_matcher: tags::matcher::open,
        cover_editor: cover::editor::open,
        cover_matcher: cover::matcher::open,
        rename_dialog: tags::rename::open,
        convert_dialog: convert_dialog::open,
        trash_tracks: workspace::trash_tracks,
        confirm: workspace::confirm_delete,
        grouping_ask: grouping_ask::open,
        ffmpeg_setup: ffmpeg_setup::open,
        playlist_create: playlist_create::open,
        playlist_rename: playlist_create::open_rename,
        playlist_create_in: playlist_create::open_in,
        playlist_folder_create: playlist_create::open_folder,
        playlist_folder_rename: playlist_create::open_folder_rename,
        bookmark_new: bookmark_dialog::open_new,
        bookmark_edit: bookmark_dialog::open_edit,
        smart_playlist: smart_playlist::open,
        eq_window: eq_window::open,
        stats_window: stats_window::open,
        health_window: health_window::open,
        station_directory: station_directory::open,
        signals_window: signals_window::open,
        shader_editor: shader_editor::open,
        milkdrop_picker: milkdrop_picker::open,
        console_notice: console_window::notice,
        lyrics_watch: watch_lyrics_panel,
        lyrics_edit: lyrics::edit::open,
        lyrics_matcher: lyrics::matcher::open,
        lyrics_saved: lyrics::saved,
        lyrics_preview: lyrics::preview,
        add_panel_submenu: workspace::add_panel_submenu,
        preset_sources: preset_sources::for_kind,
        apply_panel_preset: workspace::apply_panel_preset,
        host_items: composite::host_items,
        replace_item: composite::replace_item,
        hosted_by_composite: composite::hosts,
        close_hosted: composite::close_hosted,
        release_hosted: composite::release_hosted,
        confirm_close_locked,
        task_started: tasks_window::repaint_while_running,
        go_to_source: workspace::go_to_source,
        open_source: workspace::open_source,
        dock_back_home: workspace::dock_back_home,
        panel_window_closed: workspace::closed::window_closed,
        pin_item: panels::navigation::pins::pin_item,
        quick_play: workspace::open_quick_play,
        show_page: album_page::show,
        show_genre: album_page::show_genre,
        power_search: search_window::open_with_query,
        command_rows: panels::controls::click_rows,
        command_label: |action| keymap::dispatches(action).then(|| keymap::action_label(action)),
        command_argument: |action, own, cx| {
            commands::prepare(action, cx);
            panels::controls::argument(action, || {
                panels::navigation::steer::view_names(own, cx, None)
            })
        },
        run_command: keymap::dispatch,
    });
}

fn watch_lyrics_panel(panel: gpui::AnyWeakEntity, cx: &mut App) {
    let Some(panel) = panel
        .upgrade()
        .and_then(|panel| panel.downcast::<rox_panels::lyrics::LyricsPanel>().ok())
    else {
        return;
    };
    lyrics::watch(panel.downgrade(), cx);
}

fn confirm_close_locked(
    panel: std::sync::Arc<dyn rox_dock::PanelView>,
    tabs: gpui::WeakEntity<rox_dock::TabPanel>,
    window: &mut gpui::Window,
    cx: &mut App,
) {
    let Some(ws) = workspace::workspace_for_window(window, cx).and_then(|ws| ws.upgrade()) else {
        // A pop-out holds no workspace to ask in, so the main window asks.
        workspace::with_front_workspace(cx, move |ws, window, cx| {
            window.activate_window();
            ws.confirm_close_locked(panel, tabs, window, cx);
        });
        return;
    };
    ws.update(cx, |ws, cx| {
        ws.confirm_close_locked(panel, tabs, window, cx);
    });
}

/// Four arenas and 1 MB trim/mmap thresholds measured idle 234 -> 182 MB, and thirty
/// workspace applies flatten at ~230 MB instead of climbing ~8 MB each.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn tune_allocator() {
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, 4);
        libc::mallopt(libc::M_TRIM_THRESHOLD, 1 << 20);
        libc::mallopt(libc::M_MMAP_THRESHOLD, 1 << 20);
    }
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
fn tune_allocator() {}

/// A suspend/resume can lose the Vulkan device on NVIDIA under X11. The uptime gate stops a loop.
#[cfg(unix)]
fn install_gpu_lost_restart() {
    let booted = std::time::Instant::now();
    gpui::set_gpu_device_lost_handler(move || {
        use std::os::unix::process::CommandExt as _;
        if booted.elapsed() < std::time::Duration::from_secs(60) {
            log::error!("the GPU was lost right after launch, not restarting into it again");
            return;
        }
        let Ok(exe) = std::env::current_exe() else {
            log::error!("can't locate the running executable, not restarting");
            return;
        };
        log::error!("restarting to get a fresh GPU device");
        // Each renderer leads its own process group, so the exec would leave it running.
        rox_services::renderers::stop_all();
        log::logger().flush();

        let args = std::env::args_os()
            .skip(1)
            .filter(|arg| !rox_library::open_files::is_document_arg(arg));
        let err = std::process::Command::new(exe).args(args).exec();
        log::error!("restart failed: {err}");
    });
}

#[cfg(not(unix))]
fn install_gpu_lost_restart() {}

#[cfg(target_os = "macos")]
fn serve_open_urls(urls: async_channel::Receiver<Vec<String>>, cx: &mut App) {
    use rox_library::open_files;

    cx.spawn(async move |cx| {
        while let Ok(urls) = urls.recv().await {
            let paths = urls
                .into_iter()
                .map(|url| open_files::from_file_url(url.into()));
            let (documents, rest) = open_files::split_documents(paths);
            let files = open_files::resolve_audio_paths(rest);

            let received = cx.update(|cx| {
                startup::single_instance::receive(
                    open_files::LaunchMode::Play,
                    files,
                    documents,
                    cx,
                );
            });
            if received.is_err() {
                break;
            }
        }
    })
    .detach();
}

fn main() {
    // rox's binary also starts sandboxed packages and carries their host lists. Run that way it
    // touches nothing else of rox's.
    #[cfg(windows)]
    if let Some(code) = rox_plugins::process::helper_main() {
        std::process::exit(code);
    }

    if let Some(code) = check::from_args() {
        std::process::exit(code);
    }

    // Answered before anything of rox starts, so a script that asks never gets a window or
    // has this build open the library.
    if matches!(std::env::args().nth(1).as_deref(), Some("--version" | "-V")) {
        rox_cli::console::attach();
        println!("rox {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    // Only as the first argument, so a file called help still plays as ./help.
    if matches!(
        std::env::args().nth(1).as_deref(),
        Some("--help" | "-h" | "help")
    ) {
        rox_cli::console::attach();
        rox_cli::help();
        return;
    }

    // A socket client only: no window, audio, instance claim, log or data folder of its own.
    if std::env::args().nth(1).as_deref() == Some("ctl") {
        std::process::exit(rox_cli::ctl(std::env::args().skip(2).collect()));
    }

    // First: mallopt decides arena policy as threads first contend.
    tune_allocator();
    install_gpu_lost_restart();

    install_openers();

    rox_library::open_files::set_library(Settings::library_roots_on_disk);
    let launch = rox_library::open_files::from_args();
    // Before the instance claim and the log, the first things that write in the folder, so a
    // refused folder, or one still waiting on its question, is left exactly as it was.
    let folder = rox_core::settings::data_dir_unmade();
    let shape = startup::adopt::classify(&folder);
    if let Some(refusal) = startup::refusal::Refusal::of(&shape) {
        startup::refusal::show(refusal, folder);
    }
    if startup::consent::asks(&shape) {
        startup::consent::ask(&launch, folder);
    }
    // One rox per data directory, decided before a compositor connection opens.
    let Some(instance) = startup::single_instance::claim(&launch) else {
        return;
    };

    // After the claim, so a launch handed to a running rox copies nothing, and before the stamp
    // and the library's open change what the earlier release left.
    let kept = match startup::adopt::keep_release(&shape, &folder) {
        Ok(kept) => kept,
        Err(failed) => {
            drop(instance);
            startup::refusal::show(failed.into(), folder);
        }
    };

    // The library's open below writes in the folder long before `finish`. A first launch that
    // dies in between would leave a library and no stamp, and that reads as an older rox's.
    startup::adopt::mark(&shape, &folder);

    // The library's open and first load start here, beside the platform's and the window's
    // construction. What the job reads from process state is set first: its log lines, the
    // source labels' language, and whether the projection folds case.
    logging::init();
    if let Some(set) = &kept {
        log::info!(
            "data folder: kept the last release's files in {}",
            set.display()
        );
    }
    // Before anything can write settings.json.
    note_first_run();
    let early = Settings::load();
    rox_core::settings::languages::load();
    rox_i18n::set_locale(early.language.as_deref());
    declared::FOLD_CASE.prime(early.fold_case);
    declared::NAMELESS_LAST.prime(early.nameless_last);
    rox_core::settings::orders::prime(&early.saved_orders);
    rox_library::intake::set_chain(early.intake.clone());
    rox_services::catalog::prestart(early);

    // After the claim, so a launch that only hands files to a running rox needs no display.
    if let Some(missing) = startup::no_window::check() {
        startup::no_window::give_up(|| missing.line());
    }
    let app = startup::no_window::start_platform(Application::new).with_assets(Assets);

    app.on_reopen(|cx| {
        if rox_panel_api::windows::front_workspace(cx).is_none() {
            integrations::tray::reopen(cx);
        }
    });

    #[cfg(target_os = "macos")]
    let opened = {
        let (tx, rx) = async_channel::unbounded::<Vec<String>>();
        app.on_open_urls(move |urls| {
            let _ = tx.send_blocking(urls);
        });
        rx
    };
    app.run(move |cx: &mut App| {
        // First, so every quit path runs it and whatever writes later lands on a file that reads.
        cx.on_app_quit(|_| {
            Settings::restore_stale();
            async {}
        })
        .detach();

        startup::signals::install(cx);
        rox_core::desktop::init();

        startup::single_instance::serve(instance, cx);
        #[cfg(target_os = "macos")]
        serve_open_urls(opened, cx);

        rox_core::settings::note_loaded(&Settings::load());

        workspaces::migrate_v1_files();
        // Before any window opens, so the first one opens on the layouts it takes in.
        workspaces::refresh_shipped();
        startup::adopt::finish(&shape);

        // Before any window opens, or a shipped look's first frame paints bare.
        workspaces::trust_shipped_shaders();
        // Before any window opens, so the first preset scan lists them.
        milkdrop_shipped::seed();
        workspace::install_backdrop_shade();
        // Or the backdrop's thread keeps issuing GL calls while glibc runs Mesa's exit handlers.
        cx.on_app_quit(|_| {
            let engine = backdrop_visual::take_engine();
            let at = std::time::Instant::now();
            if let Some(engine) = engine.as_ref() {
                engine.stop();
            }
            async move {
                let Some(engine) = engine else {
                    return;
                };
                if engine.wait() {
                    log::info!(
                        "backdrop visual: engine stood down {} us after the hang-up",
                        at.elapsed().as_micros()
                    );
                } else {
                    log::warn!("backdrop visual: engine still up at quit");
                }
            }
        })
        .detach();
        gpui_component::init(cx);
        workspace_fonts::register_shipped(cx);
        rox_panel_kit::ui::init(cx);
        rox_panel_api::windows::follow_foreground(cx);
        rox_panel_api::windows::follow_displays(cx);
        startup::memory::install(cx);
        rox_dock::init(cx);
        workspace::init(cx);
        share::init(cx);
        let settings = Settings::load();

        set_language(settings.language.as_deref(), cx);

        cx.observe_global::<rox_core::settings::LanguageSwitch>(|cx| {
            rox_panel_api::windows::retitle(cx);
            rox_panel_kit::reword_placeholders(cx);
            workspace::native_menu::rebuild(cx);
            integrations::tray::relabel(cx);
        })
        .detach();
        cx.observe_global::<rox_core::settings::MenuStates>(workspace::native_menu::rebuild)
            .detach();

        keymap::init(cx);
        palette::set_palettes(settings.palette_dark(), settings.palette_light(), cx);
        seed_os_appearance(cx);
        declared::seed_early(&settings, cx);
        integrations::motion::reread(cx);
        palette::set_scalars(
            settings.look.bundle.appearance.surface_opacity,
            settings.look.bundle.appearance.backdrop_strength,
            cx,
        );
        palette::set_backdrop_all_windows(settings.look.bundle.appearance.backdrop_all_windows, cx);
        set_app_frame(settings.look.bundle.appearance.frame, cx);
        palette::set_keep_theme(settings.look.bundle.appearance.keep_theme, cx);
        declared::seed_look(&settings.look.bundle.appearance, cx);
        palette::set_theme_ease(settings.look.bundle.appearance.theme_ease);

        workspace_fonts::register(cx);
        rox_design::assets::install_icon_resolver();
        workspace_icons::show(&settings.look.bundle.icons, cx);
        set_app_font(settings.look.bundle.appearance.app_font.clone(), cx);
        set_display_font(settings.look.bundle.appearance.display_font.clone(), cx);
        tokens::set_slider_look(settings.look.bundle.appearance.slider, cx);
        set_menubar_buttons(settings.look.bundle.appearance.menubar_buttons, cx);
        set_bare_child_windows(settings.look.bundle.appearance.bare_child_windows);
        set_child_titlebar(settings.look.bundle.appearance.child_titlebar);
        lend_settings();
        declared::seed_core(&settings, cx);
        hook_settings();
        set_plugins_enabled(settings.plugins_enabled, cx);
        set_plugin_favourites(settings.plugin_favourites, cx);
        set_unknown_plugin(settings.unknown_plugin.clone());
        rox_plugins::search::set_extra_dirs(split_folders(&settings.program_folders));
        addons::set_addresses(&settings.addons_listings);
        addons::prime(cx);
        rox_plugins::env::announce();
        set_acoustic_analysis(settings.acoustic_analysis, cx);
        set_tempo_analysis(settings.tempo_analysis, cx);
        set_gain_mode(settings.replay_gain.mode, cx);
        set_acoustic_model(&settings.acoustic_model, cx);
        integrations::tray::sync(cx);
        integrations::global_keys::sync(cx);
        if settings.track_notifications {
            integrations::notifications::sync(cx);
        }
        providers::set_lyrics_online(settings.accounts.providers.lrclib);
        providers::set_lyrics_on_start(settings.accounts.providers.lyrics_on_start);
        providers::set_metadata_online(settings.accounts.providers.musicbrainz);
        providers::set_acoustid_online(settings.accounts.providers.acoustid);
        providers::set_itunes_online(settings.accounts.providers.itunes);
        providers::set_deezer_online(settings.accounts.providers.deezer);
        providers::set_lastfm_art_online(settings.accounts.providers.lastfm_art);
        providers::set_suggest_covers(settings.accounts.providers.suggest_covers);
        providers::set_artist_online(settings.accounts.providers.artist);
        rox_services::sources::install_registry();

        startup::desktop_integration::heal();
        #[cfg(windows)]
        startup::file_types::heal();
        // Inline: the update check below may start a download this sweep must not race.
        startup::updater::clean_leftovers();
        // Before anything imports: a sweep between a file landing and its table entry deletes it.
        rox_core::settings::assets::sweep();
        startup::updates::check_on_launch(cx);

        integrations::placement::start(cx);
        let open = (!launch.files.is_empty()).then_some((launch.mode, launch.files));
        open_workspace_window(workspace::WorkspaceStart::Restore, None, open, cx);
        documents::set_object_handler(documents::open_object);
        documents::set_link_handler(addons_window::open_link);
        documents::open(launch.documents, cx);

        workspace::native_menu::rebuild(cx);
        cx.activate(true);
    });
}

/// Running copies that live in crates rox-core can't reach. Before the seed, which writes them.
fn lend_settings() {
    use rox_library::{genre, writer};

    declared::SPLIT_GENRE_COMPOUNDS.lend(genre::split_compounds, genre::set_split_compounds);
    declared::BREAK_HARD_LINKS.lend(writer::break_hard_links, writer::set_break_hard_links);
}

/// The app's part of a declared setting's change, which rox-core can't name. A seed never runs it.
fn hook_settings() {
    declared::OS_DECORATIONS.on_change(workspace::apply_decorations);
    declared::RESIZE_BORDER.on_change(workspace::apply_resize_border);
    declared::WINDOW_BACKGROUND.on_change(workspace::apply_window_background);
    // The palette repaints through each window's handle, which misses a window mid-update. On the
    // hook, not in `after`, so the page's scrub doesn't refresh every window on every tick.
    declared::UI_SCALE.on_change(workspace::apply_ui_scale);
    declared::DEFAULT_UI_SCALE.on_change(workspace::apply_ui_scale);
    declared::APP_FONT_SIZE.on_change(|cx| cx.refresh_windows());
    declared::ART_THEMING.on_change(workspace::native_menu::rebuild);
    declared::ART_TINT.on_change(workspace::native_menu::rebuild);
    declared::CHROME_STYLE.on_change(workspace::refresh_all_windows);
    declared::CHROME_SIDE.on_change(workspace::refresh_all_windows);
    declared::TRACK_NOTIFICATIONS.on_change(|cx| {
        integrations::notifications::sync(cx);
        cx.refresh_windows();
    });
    declared::VOLUME_BOOST.on_change(|cx| {
        for state in workspace::running_states(cx) {
            state.player.update(cx, |player, cx| player.fit_volume(cx));
        }
    });
    declared::QUIT_TO_TRAY.on_change(|cx| {
        integrations::tray::sync(cx);
        cx.refresh_windows();
    });
}
