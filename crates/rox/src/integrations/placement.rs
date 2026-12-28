#![cfg_attr(not(target_os = "linux"), allow(unused_variables))]

use gpui::{App, Bounds, Pixels, Point, Size, Window};

#[cfg(target_os = "linux")]
use super::kwin;

#[derive(Clone, Copy, PartialEq)]
enum Backend {
    Native,
    #[cfg(target_os = "linux")]
    Kwin,

    #[cfg(target_os = "linux")]
    None,
}

fn backend() -> Backend {
    #[cfg(target_os = "linux")]
    if gpui::guess_compositor() == "Wayland" {
        return match rox_core::install::kind() {
            rox_core::install::Kind::Flatpak => Backend::None,
            _ => Backend::Kwin,
        };
    }
    Backend::Native
}

pub(crate) fn start(cx: &mut App) {
    #[cfg(target_os = "linux")]
    if backend() == Backend::Kwin {
        kwin::start(cx);
    }
}

pub(crate) fn available(cx: &App) -> bool {
    match backend() {
        Backend::Native => true,
        #[cfg(target_os = "linux")]
        Backend::Kwin => kwin::live(cx),
        #[cfg(target_os = "linux")]
        Backend::None => false,
    }
}

pub(crate) fn bounds_have_origin() -> bool {
    backend() == Backend::Native
}

/// Windows parks a minimized window at -32000, so an origin on no display isn't one.
pub(crate) fn origin(window: &Window, cx: &App) -> Option<Point<Pixels>> {
    match backend() {
        Backend::Native => window
            .screen_origin()
            .filter(|&origin| on_a_display(origin, shown_size(window), cx)),
        #[cfg(target_os = "linux")]
        Backend::Kwin => kwin::origin(window, cx),
        #[cfg(target_os = "linux")]
        Backend::None => None,
    }
}

pub(crate) fn pinned(window: &Window, cx: &App) -> Option<bool> {
    match backend() {
        Backend::Native => None,
        #[cfg(target_os = "linux")]
        Backend::Kwin => kwin::above(window, cx),
        #[cfg(target_os = "linux")]
        Backend::None => None,
    }
}

pub(crate) fn set_pinned(window: &mut Window, pinned: bool, cx: &App) {
    match backend() {
        Backend::Native => window.set_keep_above(pinned),
        #[cfg(target_os = "linux")]
        Backend::Kwin => kwin::place(window, None, None, Some(pinned), cx),
        #[cfg(target_os = "linux")]
        Backend::None => {}
    }
}

pub(crate) fn move_to(
    window: &mut Window,
    origin: Point<Pixels>,
    size: Option<Size<Pixels>>,
    cx: &App,
) {
    if window.is_maximized() || window.is_fullscreen() {
        return;
    }

    match backend() {
        Backend::Native => {
            if on_a_display(origin, shown_size(window), cx) {
                window.move_to(origin);
            }
        }
        #[cfg(target_os = "linux")]
        Backend::Kwin => {
            let size = size.map(|size| window.display_size(size));
            kwin::place(window, Some(origin), size, None, cx)
        }
        #[cfg(target_os = "linux")]
        Backend::None => {}
    }
}

pub(crate) fn restore(
    window: &mut Window,
    origin: Option<Point<Pixels>>,
    pinned: bool,
    cx: &mut App,
) {
    let origin = origin.filter(|_| !window.is_maximized() && !window.is_fullscreen());
    match backend() {
        // An X11 window manager can ignore a move for a window it hasn't taken on yet.
        Backend::Native => {
            window.on_next_frame(move |window, cx| {
                if let Some(origin) = origin
                    && on_a_display(origin, shown_size(window), cx)
                {
                    window.move_to(origin);
                }
                if pinned {
                    window.set_keep_above(true);
                }
            });
        }
        #[cfg(target_os = "linux")]
        Backend::Kwin => kwin::bind(window, origin, pinned.then_some(true), cx),
        #[cfg(target_os = "linux")]
        Backend::None => {}
    }
}

pub(crate) fn forget(window: &Window, cx: &mut App) {
    #[cfg(target_os = "linux")]
    if backend() == Backend::Kwin {
        kwin::forget(window, cx);
    }
}

/// The window's size as the display measures it, which UI Scale sets apart from its own.
fn shown_size(window: &Window) -> Size<Pixels> {
    window.display_size(window.bounds().size)
}

fn on_a_display(origin: Point<Pixels>, size: Size<Pixels>, cx: &App) -> bool {
    let displays: Vec<Bounds<Pixels>> = cx.displays().iter().map(|d| d.bounds()).collect();
    centered_on_any(origin, size, &displays)
}

fn centered_on_any(origin: Point<Pixels>, size: Size<Pixels>, displays: &[Bounds<Pixels>]) -> bool {
    let center = Bounds { origin, size }.center();
    displays.iter().any(|display| display.contains(&center))
}

#[cfg(test)]
mod tests {
    use gpui::{point, px, size};

    use super::*;

    fn screen() -> Bounds<Pixels> {
        Bounds {
            origin: point(px(0.), px(0.)),
            size: size(px(1920.), px(1080.)),
        }
    }

    #[test]
    fn a_minimized_windows_parking_spot_is_on_no_display() {
        let parked = point(px(-21326.), px(-21345.334));

        assert!(!centered_on_any(
            parked,
            size(px(1536.), px(864.)),
            &[screen()]
        ));
    }

    #[test]
    fn a_window_hanging_off_an_edge_still_counts() {
        let origin = point(px(-400.), px(100.));

        assert!(centered_on_any(
            origin,
            size(px(1280.), px(720.)),
            &[screen()]
        ));
    }

    #[test]
    fn a_monitor_left_of_the_primary_counts() {
        let left = Bounds {
            origin: point(px(-2560.), px(0.)),
            size: size(px(2560.), px(1440.)),
        };

        assert!(centered_on_any(
            point(px(-2000.), px(200.)),
            size(px(1280.), px(720.)),
            &[screen(), left]
        ));
    }
}
