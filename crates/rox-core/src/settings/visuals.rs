//! The limits an animated visual draws under: the application's frame rate, the lower rate while
//! no rox window is in front, and whether a picture draws at the display's full density. Interface
//! motion, such as a fade, a scroll or the seek bar, never reads them.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use gpui::App;

use super::declared;

pub const FPS_MIN: u32 = 10;
pub const FPS_MAX: u32 = 240;

pub const MAX_FPS: u32 = 60;
pub const BACKGROUND_FPS: u32 = 15;

/// Which limit holds a visual's frame rate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holder {
    /// The visual's own Maximum Frame Rate.
    Panel,
    /// The application's Maximum Frame Rate.
    App,
    /// Lower in the Background, while no rox window is in front.
    Background,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cap {
    pub fps: u32,
    pub by: Holder,
}

/// The lowest of the three, and which one it is. On a tie the visual's own holds, then the
/// application's, so a note only names a limit that is lower than the one the user set here.
pub fn lowest(panel: Option<u32>, app: Option<u32>, background: Option<u32>) -> Option<Cap> {
    [
        (panel, Holder::Panel),
        (app, Holder::App),
        (background, Holder::Background),
    ]
    .into_iter()
    .filter_map(|(fps, by)| {
        fps.map(|fps| Cap {
            fps: fps.max(1),
            by,
        })
    })
    .reduce(|held, next| if next.fps < held.fps { next } else { held })
}

/// The application's Maximum Frame Rate, or None while it's off.
pub fn app_limit() -> Option<u32> {
    declared::LIMIT_FRAME_RATE
        .now()
        .then(|| declared::MAX_FPS.now())
}

/// The rate Lower in the Background drops to, or None while it's off. It holds only while rox is
/// in the background.
pub fn background_limit() -> Option<u32> {
    declared::LOWER_IN_BACKGROUND
        .now()
        .then(|| declared::BACKGROUND_FPS.now())
}

/// A visual's limit as things stand. None means it draws as fast as it would with no limits at all.
pub fn frame_cap(panel: Option<u32>) -> Option<Cap> {
    let background = background_limit().filter(|_| in_background());
    lowest(panel, app_limit(), background)
}

static BACKGROUND: AtomicBool = AtomicBool::new(false);

/// True while no rox window is active.
pub fn in_background() -> bool {
    BACKGROUND.load(Ordering::Relaxed)
}

/// The background rate, while it's in force and below the application's own limit.
pub fn lowered() -> Option<u32> {
    if !in_background() {
        return None;
    }

    frame_cap(None)
        .filter(|cap| cap.by == Holder::Background)
        .map(|cap| cap.fps)
}

pub fn set_in_background(behind: bool, cx: &mut App) {
    if BACKGROUND.swap(behind, Ordering::Relaxed) == behind {
        return;
    }

    if background_limit().is_some() {
        cx.refresh_windows();
    }
}

static DRAWN: Mutex<Option<Instant>> = Mutex::new(None);

/// How long a visual that asked for a frame still counts as on screen.
const ON_SCREEN: Duration = Duration::from_secs(2);

/// Called by a visual each time it asks for a frame, so the app can tell one is on screen. Only
/// the background limit reads it, so with that off it records nothing.
pub fn note_drawn() {
    if !declared::LOWER_IN_BACKGROUND.now() {
        return;
    }

    *DRAWN.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
}

pub fn drawn_lately() -> bool {
    DRAWN
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_some_and(|at| at.elapsed() < ON_SCREEN)
}

/// 1.0 as bits.
static SCALE_SEEN: AtomicU32 = AtomicU32::new(0x3f80_0000);

/// The pixels per logical pixel a visual draws at on a display with this scale factor.
pub fn density(scale_factor: f32) -> f32 {
    SCALE_SEEN.store(scale_factor.to_bits(), Ordering::Relaxed);
    density_of(scale_factor, declared::HIGH_DPI.now())
}

/// With High DPI off a display past 1x gets logical pixels, scaled up to the box.
pub fn density_of(scale_factor: f32, high_dpi: bool) -> f32 {
    if !high_dpi && scale_factor > 1.0 {
        1.0
    } else {
        scale_factor
    }
}

/// The scale factor of the display a visual last drew on.
pub fn scale_seen() -> f32 {
    f32::from_bits(SCALE_SEEN.load(Ordering::Relaxed))
}

/// That scale factor, while a picture draws below it.
pub fn drawn_below() -> Option<f32> {
    let seen = scale_seen();
    (density_of(seen, declared::HIGH_DPI.now()) < seen).then_some(seen)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_no_limit_set_there_is_no_cap() {
        assert_eq!(lowest(None, None, None), None);
    }

    #[test]
    fn the_lowest_limit_holds_and_says_which_it_is() {
        let cap = |fps, by| Some(Cap { fps, by });

        assert_eq!(lowest(Some(60), None, None), cap(60, Holder::Panel));
        assert_eq!(lowest(Some(120), Some(30), None), cap(30, Holder::App));
        assert_eq!(lowest(None, Some(30), None), cap(30, Holder::App));
        assert_eq!(
            lowest(Some(60), Some(30), Some(15)),
            cap(15, Holder::Background)
        );
        assert_eq!(lowest(Some(10), Some(30), Some(15)), cap(10, Holder::Panel));
        assert_eq!(lowest(None, None, Some(15)), cap(15, Holder::Background));
    }

    #[test]
    fn a_panel_set_above_the_application_keeps_its_setting_and_the_lower_wins() {
        let cap = lowest(Some(144), Some(60), None).unwrap();
        assert_eq!((cap.fps, cap.by), (60, Holder::App));
    }

    #[test]
    fn a_tie_goes_to_the_panel_then_the_application() {
        assert_eq!(
            lowest(Some(30), Some(30), Some(30)).unwrap().by,
            Holder::Panel
        );
        assert_eq!(lowest(None, Some(15), Some(15)).unwrap().by, Holder::App);
    }

    #[test]
    fn a_zero_rate_still_lets_a_frame_through() {
        assert_eq!(lowest(Some(0), None, None).unwrap().fps, 1);
    }

    #[test]
    fn high_dpi_off_draws_a_dense_display_at_logical_pixels() {
        assert_eq!(density_of(2.0, false), 1.0);
        assert_eq!(density_of(1.5, false), 1.0);
        assert_eq!(density_of(2.0, true), 2.0);
    }

    #[test]
    fn a_display_at_1x_or_below_is_left_alone() {
        assert_eq!(density_of(1.0, false), 1.0);
        assert_eq!(density_of(0.75, false), 0.75);
        assert_eq!(density_of(1.0, true), 1.0);
    }
}
