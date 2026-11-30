use std::sync::Arc;

use gpui::{App, Global};

use rox_romanize::dictionary::{Dictionary, Progress, fetch};

#[derive(Default)]
struct Running(Option<Arc<Progress>>);

impl Global for Running {}

#[derive(Default)]
struct LastFailure(Option<(String, String)>);

impl Global for LastFailure {}

pub fn progress(cx: &App) -> Option<Arc<Progress>> {
    cx.try_global::<Running>().and_then(|r| r.0.clone())
}

pub fn last_failure(cx: &App) -> Option<(String, String)> {
    cx.try_global::<LastFailure>().and_then(|f| f.0.clone())
}

pub fn stop(cx: &mut App) {
    if let Some(progress) = progress(cx) {
        progress.cancel();
    }
}

pub fn start(dictionary: &'static Dictionary, cx: &mut App) {
    if progress(cx).is_some() {
        return;
    }
    let progress = Arc::new(Progress::new(dictionary));
    cx.set_global(Running(Some(progress.clone())));
    cx.set_global(LastFailure(None));

    cx.on_app_quit({
        let progress = progress.clone();
        move |_| {
            progress.cancel();
            async {}
        }
    })
    .detach();
    cx.spawn(async move |cx| {
        let outcome = cx
            .background_executor()
            .spawn({
                let progress = progress.clone();
                async move { fetch(dictionary, &progress) }
            })
            .await;
        cx.update(|cx| {
            if let Err(reason) = outcome {
                log::error!("dictionary download: {}: {reason}", dictionary.id);
                cx.set_global(LastFailure(Some((dictionary.id.to_string(), reason))));
            } else {
                log::info!("dictionary download: {} installed", dictionary.id);

                rox_romanize::reload();
            }
            cx.set_global(Running(None));
        })
        .ok();
    })
    .detach();
}
