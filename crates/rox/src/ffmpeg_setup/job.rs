use std::sync::Arc;
use std::time::Duration;

use gpui::{App, Global};

use rox_core::settings::Settings;
use rox_net::download::Progress;
use rox_services::ffmpeg;
use rox_services::ffmpeg::download::{Build, Failed, install};

const TICK: Duration = Duration::from_millis(250);

#[derive(Default)]
struct Running(Option<Arc<Progress>>);

impl Global for Running {}

#[derive(Default)]
struct LastFailure(Option<Failed>);

impl Global for LastFailure {}

pub fn progress(cx: &App) -> Option<Arc<Progress>> {
    cx.try_global::<Running>().and_then(|r| r.0.clone())
}

pub fn last_failure(cx: &App) -> Option<Failed> {
    cx.try_global::<LastFailure>().and_then(|f| f.0.clone())
}

pub fn forget_failure(cx: &mut App) {
    cx.set_global(LastFailure(None));
}

pub fn stop(cx: &mut App) {
    if let Some(progress) = progress(cx) {
        progress.cancel();
    }
}

pub fn start(build: &'static Build, cx: &mut App) {
    if progress(cx).is_some() {
        return;
    }
    let progress = Arc::new(Progress::new());
    cx.set_global(Running(Some(progress.clone())));
    forget_failure(cx);

    cx.on_app_quit({
        let progress = progress.clone();
        move |_| {
            progress.cancel();
            async {}
        }
    })
    .detach();
    repaint_while_running(cx);

    cx.spawn(async move |cx| {
        let outcome = cx
            .background_executor()
            .spawn(async move {
                install(build, &progress)?;
                Ok(ffmpeg::available())
            })
            .await;

        cx.update(|cx| {
            match outcome {
                Ok(available) => {
                    log::info!("ffmpeg download: {} installed", build.version);

                    // A path set by hand that doesn't run would keep hiding this one.
                    if !available {
                        Settings::update(|s| s.convert.ffmpeg.clear());
                    }
                }

                Err(Failed::Cancelled) => log::info!("ffmpeg download: stopped"),

                Err(failed) => {
                    log::error!("ffmpeg download: {failed:?}");
                    cx.set_global(LastFailure(Some(failed)));
                }
            }

            cx.set_global(Running(None));
            cx.refresh_windows();
        })
        .ok();
    })
    .detach();
}

/// The setup window, the settings and a cover waiting on ffmpeg all show how it stands.
fn repaint_while_running(cx: &mut App) {
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(TICK).await;
            let live = cx.update(|cx| {
                cx.refresh_windows();
                progress(cx).is_some()
            });
            if !matches!(live, Ok(true)) {
                break;
            }
        }
    })
    .detach();
}
