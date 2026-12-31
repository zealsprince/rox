//! Hands memory rox has finished with back to the system.
//!
//! Two kinds outlive their use. gpui keeps the buffers of the largest frame it has drawn, and
//! glibc keeps pages that were freed between live blocks: building the library's projection on
//! every core leaves 7 MB of them at 10,000 tracks and 31 MB at 60,000. Nothing here drops
//! anything still in use, and no timer runs between the moments listed in `install`.

use std::time::Duration;

use gpui::{App, Global, Task};
use rox_services::catalog::{Library, LibraryEvent};

/// The first pass waits for the burst that set it off to end. The second picks up what the cover
/// sweep freed, which starts five seconds after a load.
const PASSES: [Duration; 2] = [Duration::from_secs(8), Duration::from_secs(80)];

struct Pending(#[allow(dead_code)] Task<()>);

impl Global for Pending {}

/// Releases after a library load or scan, after a window closes, and after one is left for
/// another. Call it before the first window opens.
pub fn install(cx: &mut App) {
    cx.observe_new::<Library>(|_, _, cx| {
        cx.subscribe_self(|library: &mut Library, event: &LibraryEvent, cx| {
            if matches!(event, LibraryEvent::Updated) && library.busy().is_none() {
                release_soon(cx);
            }
        })
        .detach();
    })
    .detach();

    cx.on_window_closed(release_soon).detach();

    cx.observe_new::<gpui_component::Root>(|_, window, cx| {
        let Some(window) = window else {
            return;
        };

        cx.observe_window_activation(window, |_, window, cx| {
            if !window.is_window_active() {
                release_soon(cx);
            }
        })
        .detach();
    })
    .detach();
}

/// A call while one is waiting starts the wait again.
fn release_soon(cx: &mut App) {
    let task = cx.spawn(async move |cx| {
        for wait in PASSES {
            cx.background_executor().timer(wait).await;

            // gpui's buffers go first, so the trim returns the pages they were in too.
            if cx.update(App::release_draw_memory).is_err() {
                return;
            }
            cx.background_executor()
                .spawn(async { return_freed_pages() })
                .await;
        }
    });

    cx.set_global(Pending(task));
}

/// Off the UI thread: glibc walks every arena, holding each one's lock while it does.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn return_freed_pages() {
    let started = std::time::Instant::now();
    // SAFETY: it takes no pointers and locks each arena it touches.
    unsafe { libc::malloc_trim(0) };
    log::debug!("memory: trimmed the heap in {:?}", started.elapsed());
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
fn return_freed_pages() {}
