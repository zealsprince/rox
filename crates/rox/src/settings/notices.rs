use gpui::{AnyWindowHandle, App};
use rox_core::settings::guard;
use rox_panel_api::panel::Tone;
use rox_panel_api::toast::Toast;

/// One toast per thing the settings files couldn't do, from launch on. They load before any
/// window exists, so the first batch is waiting here.
pub fn follow(origin: AnyWindowHandle, cx: &mut App) {
    let (tx, rx) = async_channel::unbounded::<()>();
    guard::on_notice(move || {
        let _ = tx.try_send(());
    });

    // From a task, since the window is still being built here and a toast posted to it now
    // would be dropped.
    cx.spawn(async move |cx| {
        if cx.update(|cx| show(origin, cx)).is_err() {
            return;
        }
        cx.update(|cx| crate::languages::report_skipped(origin, cx))
            .ok();

        while rx.recv().await.is_ok() {
            if cx.update(|cx| show(origin, cx)).is_err() {
                break;
            }
        }
    })
    .detach();
}

fn show(origin: AnyWindowHandle, cx: &mut App) {
    for notice in guard::take_notices() {
        Toast::new(Tone::Bad, notice.line()).post(origin, cx);
    }
}
