use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use gpui::{DispatchPhase, MouseExitEvent, MouseMoveEvent, Pixels, Point, Window, WindowId};

pub const CURSOR_HOLD: Duration = Duration::from_millis(1500);

pub const CURSOR_FADE: Duration = Duration::from_millis(1000);

pub const CURSOR_RISE: Duration = Duration::from_millis(250);

const WATCH_TTL: Duration = Duration::from_secs(600);

struct Watch {
    position: Point<Pixels>,
    at: Instant,
    gone: bool,
    rose: Instant,
    from: f32,
    touched: Instant,
}

static WATCHED: LazyLock<Mutex<HashMap<WindowId, Watch>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn cursor_presence(window: &Window) -> f32 {
    let now = Instant::now();
    let position = window.mouse_position();
    let id = window.window_handle().window_id();
    let mut watched = WATCHED.lock().unwrap();
    let watch = watched.entry(id).or_insert(Watch {
        position,
        at: now,
        gone: false,
        rose: now,
        from: 1.0,
        touched: now,
    });
    watch.touched = now;
    if watch.position != position {
        let idle = now.saturating_duration_since(watch.at);
        if watch.gone || idle > CURSOR_HOLD {
            watch.from = level(
                idle,
                watch.gone,
                now.saturating_duration_since(watch.rose),
                watch.from,
            );
            watch.rose = now;
        }
        watch.position = position;
        watch.at = now;
        watch.gone = false;
    }
    level(
        now.saturating_duration_since(watch.at),
        watch.gone,
        now.saturating_duration_since(watch.rose),
        watch.from,
    )
}

fn level(idle: Duration, gone: bool, since_rise: Duration, from: f32) -> f32 {
    let up = (since_rise.as_secs_f32() / CURSOR_RISE.as_secs_f32()).clamp(0.0, 1.0);
    let rise = from + (1.0 - from) * (up * up * (3.0 - 2.0 * up));
    ease(idle, gone).min(rise)
}

fn ease(idle: Duration, gone: bool) -> f32 {
    let falling = match gone {
        true => idle,
        false => idle.saturating_sub(CURSOR_HOLD),
    };
    let t = (falling.as_secs_f32() / CURSOR_FADE.as_secs_f32()).clamp(0.0, 1.0);
    1.0 - t * t * (3.0 - 2.0 * t)
}

/// The exit half is Linux and macOS only: Windows tracks the leave but never emits it.
pub fn watch_cursor(window: &mut Window) {
    let view = window.current_view();
    let id = window.window_handle().window_id();
    window.on_mouse_event(move |_: &MouseMoveEvent, phase, _, cx| {
        if phase == DispatchPhase::Bubble {
            cx.notify(view);
        }
    });
    window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
        if phase == DispatchPhase::Bubble {
            left(id);
            cx.notify(view);
        }
    });
}

fn left(id: WindowId) {
    let now = Instant::now();
    let mut watched = WATCHED.lock().unwrap();
    let Some(watch) = watched.get_mut(&id) else {
        return;
    };
    if !watch.gone {
        watch.gone = true;
        watch.at = now;
    }
}

/// Reads wide: a false yes costs seconds of frames, a false no never fades. `user_meta[1].w` is the
/// content shape, not the pointer.
pub fn reads_cursor(source: &str) -> bool {
    source.contains("mouse")
        || source
            .match_indices("user_meta[1]")
            .any(|(at, key)| !source[at + key.len()..].starts_with(".w"))
}

pub(super) fn sweep_cursor() {
    let mut watched = WATCHED.lock().unwrap();
    if watched.len() > 32 {
        let now = Instant::now();
        watched.retain(|_, watch| now.saturating_duration_since(watch.touched) < WATCH_TTL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presence_holds_then_fades() {
        assert_eq!(ease(Duration::ZERO, false), 1.0);
        assert_eq!(ease(CURSOR_HOLD, false), 1.0);
        let half = ease(CURSOR_HOLD + CURSOR_FADE / 2, false);
        assert!((half - 0.5).abs() < 0.01, "{half}");
        assert_eq!(ease(CURSOR_HOLD + CURSOR_FADE, false), 0.0);
        assert_eq!(ease(CURSOR_HOLD + CURSOR_FADE * 4, false), 0.0);
    }

    #[test]
    fn a_pointer_that_left_skips_the_hold() {
        assert!(ease(CURSOR_FADE / 2, true) < 0.6);
        assert_eq!(ease(CURSOR_FADE, true), 0.0);
    }

    #[test]
    fn a_returning_pointer_eases_back_in() {
        assert_eq!(level(Duration::ZERO, false, Duration::ZERO, 0.0), 0.0);
        let mid = level(Duration::ZERO, false, CURSOR_RISE / 2, 0.0);
        assert!((mid - 0.5).abs() < 0.01, "{mid}");
        assert_eq!(level(Duration::ZERO, false, CURSOR_RISE, 0.0), 1.0);

        let caught = level(Duration::ZERO, false, Duration::ZERO, 0.4);
        assert!((caught - 0.4).abs() < 0.001, "{caught}");

        assert_eq!(
            level(CURSOR_HOLD + CURSOR_FADE, false, CURSOR_RISE, 0.0),
            0.0
        );
    }

    #[test]
    fn only_a_cursor_reader_pays_for_the_fade() {
        assert!(reads_cursor("let c = params.mouse.xy;"));
        assert!(reads_cursor("let here = params.user_meta[1].z;"));
        assert!(reads_cursor("let m = params.user_meta[1];"));
        assert!(!reads_cursor(
            "fn fs_user(uv: vec2<f32>) -> vec4<f32> { return vec4<f32>(params.time); }"
        ));
        assert!(!reads_cursor("let shape = params.user_meta[1].w;"));
        assert!(reads_cursor(
            "let shape = params.user_meta[1].w;\nlet here = params.user_meta[1].z;"
        ));
    }
}
