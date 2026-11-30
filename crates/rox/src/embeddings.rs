pub mod models;

use std::sync::Arc;

use gpui::{App, Entity, Global};

use rox_acoustic::Progress;
use rox_core::settings::Settings;
use rox_services::catalog::{Library, LibraryJob};

#[derive(Default)]
struct Running(Option<Arc<Progress>>);

impl Global for Running {}

#[derive(Default)]
struct LastFailure(Option<String>);

impl Global for LastFailure {}

pub fn progress(cx: &App) -> Option<Arc<Progress>> {
    cx.try_global::<Running>().and_then(|r| r.0.clone())
}

pub fn last_failure(cx: &App) -> Option<String> {
    cx.try_global::<LastFailure>().and_then(|f| f.0.clone())
}

pub fn stop(cx: &mut App) {
    if let Some(progress) = progress(cx) {
        progress.cancel();
    }
}

/// The model is resolved here: the similarity queries read the same pick.
pub fn start(library: Entity<Library>, cx: &mut App) {
    let settings = Settings::load();
    if progress(cx).is_some() || !settings.acoustic_analysis {
        return;
    }

    let workers = settings.acoustic_workers.max(1);
    let save = settings.acoustic_save;
    let source = rox_services::acoustic::acoustic_source();
    let progress = Arc::new(Progress::new(source.id()));
    cx.set_global(Running(Some(progress.clone())));
    cx.set_global(LastFailure(None));

    crate::tasks_window::repaint_while_running(cx);

    cx.on_app_quit({
        let progress = progress.clone();
        move |_| {
            progress.cancel();
            async {}
        }
    })
    .detach();
    cx.spawn(async move |cx| {
        let name = source.id().to_string();

        let Ok(db_path) = cx.update(|cx| library.read(cx).db_path()) else {
            return;
        };
        let result = cx
            .background_executor()
            .spawn({
                let progress = progress.clone();
                async move { rox_acoustic::run(&source, &db_path, workers, save, &progress) }
            })
            .await;
        cx.update(|cx| {
            cx.set_global(Running(None));

            if progress.done() >= rox_acoustic::PACE_FLOOR
                && let Some(per) = progress.secs_per_track()
            {
                let pace = (per * workers as f64) as f32;
                let id = name.clone();
                Settings::update(move |s| {
                    s.session.acoustic_pace.insert(id, pace);
                });
            }
            match result {
                Ok(analyzed) => {
                    if analyzed.described > 0 {
                        rox_core::settings::set_acoustic_described(true, cx);
                    }
                    log::info!(
                        "acoustic: {} tracks analyzed with {name}, {} tagged",
                        analyzed.described,
                        analyzed.tagged.len()
                    );
                    library.update(cx, |library, cx| {
                        library.reindex_written(analyzed.tagged, cx)
                    });
                }
                Err(e) => {
                    log::error!("acoustic: {e}");
                    cx.set_global(LastFailure(Some(e)));
                }
            }
        })
        .ok();
    })
    .detach();
}

pub fn follow(library: &Entity<Library>, cx: &mut App) {
    App::subscribe(cx, library, |library, event, cx| {
        if matches!(event, LibraryJob::WatchSettled) && Settings::load().acoustic_auto {
            start(library, cx);
        }
    })
    .detach();
}
