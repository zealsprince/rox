//! The plain lines a launch prints when it can't get a window up, in place of a panic.

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
use std::ffi::OsString;
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
use std::path::{Path, PathBuf};

/// What a Linux launch is missing before gpui is asked for a window.
#[derive(Debug, PartialEq)]
#[cfg_attr(not(any(target_os = "linux", target_os = "freebsd")), allow(dead_code))]
pub enum Missing {
    /// Neither WAYLAND_DISPLAY nor DISPLAY is set, so gpui would start without a window system.
    Display,

    /// WAYLAND_DISPLAY names a socket nothing answers on. gpui picks Wayland whenever the
    /// variable is set, so a DISPLAY beside it would never be tried.
    Wayland { socket: String, x11: bool },
}

impl Missing {
    pub fn line(&self) -> String {
        match self {
            Missing::Display => rox_i18n::t!("launch-no-display").to_string(),

            Missing::Wayland { socket, x11 } => {
                let line = rox_i18n::t!("launch-no-wayland", socket = socket.clone());
                if *x11 {
                    format!("{line} {}", rox_i18n::t!("launch-no-wayland-x11"))
                } else {
                    line.to_string()
                }
            }
        }
    }
}

/// Follows gpui's own choice of window system, then checks the one it would pick is there.
/// X11 isn't probed here: its connection has auth to get through, so its failure is caught as
/// gpui reports it.
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
pub fn check() -> Option<Missing> {
    let var = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());

    match gpui::guess_compositor() {
        "Wayland" => {
            // A socket handed over as a file descriptor is the launcher's to vouch for.
            if var("WAYLAND_SOCKET").is_some() {
                return None;
            }

            let display = var("WAYLAND_DISPLAY")?;
            let socket = wayland_socket(&display, var("XDG_RUNTIME_DIR"));
            let reachable = socket
                .as_deref()
                .is_some_and(|path| std::os::unix::net::UnixStream::connect(path).is_ok());

            (!reachable).then(|| Missing::Wayland {
                socket: socket
                    .unwrap_or_else(|| PathBuf::from(&display))
                    .display()
                    .to_string(),
                x11: var("DISPLAY").is_some(),
            })
        }

        // ZED_HEADLESS is gpui's own switch for running without a window.
        "Headless" if var("ZED_HEADLESS").is_none() => Some(Missing::Display),
        _ => None,
    }
}

#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
pub fn check() -> Option<Missing> {
    None
}

/// Where libwayland looks: an absolute name as it stands, a bare one inside the runtime folder,
/// and nowhere at all without one.
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn wayland_socket(display: &OsString, runtime_dir: Option<OsString>) -> Option<PathBuf> {
    let display = Path::new(display);
    if display.is_absolute() {
        return Some(display.to_path_buf());
    }

    runtime_dir.map(|dir| Path::new(&dir).join(display))
}

/// Runs gpui's platform start, turning a panic in it into one plain line and an exit. Set
/// RUST_BACKTRACE to keep the panic's own report as well.
pub fn start_platform<T>(start: impl FnOnce() -> T) -> T {
    let quiet = std::env::var_os("RUST_BACKTRACE").is_none();
    let hook = quiet.then(std::panic::take_hook);
    if quiet {
        std::panic::set_hook(Box::new(|_| {}));
    }

    let started = std::panic::catch_unwind(std::panic::AssertUnwindSafe(start));
    if let Some(hook) = hook {
        std::panic::set_hook(hook);
    }

    match started {
        Ok(platform) => platform,
        Err(payload) => {
            let reason = payload
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| payload.downcast_ref::<&str>().copied())
                .unwrap_or("unknown");
            give_up(|| platform_failed(reason))
        }
    }
}

/// Prints the line in the saved language and exits. Runs before the settings are applied, so
/// the language is read here.
pub fn give_up(line: impl FnOnce() -> String) -> ! {
    rox_core::settings::languages::load();
    rox_i18n::set_locale(rox_core::settings::Settings::load().language.as_deref());
    eprintln!("{}", line());
    std::process::exit(1);
}

/// Matched on the texts of the vendored gpui's own panics, which only change with a gpui bump.
fn platform_failed(reason: &str) -> String {
    // An unwrap's panic leads with its own wording and spreads the cause over several lines.
    let reason = reason.trim_start_matches("called `Result::unwrap()` on an `Err` value: ");
    let reason = reason.split_whitespace().collect::<Vec<_>>().join(" ");
    let reason = reason.as_str();

    if reason.contains("GPU context") {
        return rox_i18n::t!("launch-no-gpu", reason = reason.to_owned()).to_string();
    }

    if reason.contains("X11") {
        let display = std::env::var("DISPLAY").unwrap_or_default();
        let reason = reason.to_owned();
        return rox_i18n::t!("launch-no-x11", display = display, reason = reason).to_string();
    }

    window_failed(reason)
}

pub fn window_failed(reason: &str) -> String {
    rox_i18n::t!("launch-window-failed", reason = reason.to_owned()).to_string()
}

#[cfg(all(test, any(target_os = "linux", target_os = "freebsd")))]
mod tests {
    use super::*;

    #[test]
    fn a_bare_display_name_lives_in_the_runtime_folder() {
        let socket = wayland_socket(&"wayland-1".into(), Some("/run/user/1000".into()));

        assert_eq!(socket, Some(PathBuf::from("/run/user/1000/wayland-1")));
    }

    #[test]
    fn an_absolute_display_name_stands_on_its_own() {
        let socket = wayland_socket(&"/tmp/w/wayland-9".into(), None);

        assert_eq!(socket, Some(PathBuf::from("/tmp/w/wayland-9")));
    }

    #[test]
    fn a_bare_name_without_a_runtime_folder_points_nowhere() {
        assert_eq!(wayland_socket(&"wayland-0".into(), None), None);
    }

    #[test]
    fn the_gpu_and_x11_panics_get_their_own_lines() {
        let gpu = platform_failed("Unable to init GPU context: NoSupportedDeviceFound");
        let x11 = platform_failed("Failed to initialize X11 client.");
        let other = platform_failed("something else");

        assert!(gpu.contains("NoSupportedDeviceFound"), "{gpu}");
        assert_ne!(
            gpu,
            window_failed("Unable to init GPU context: NoSupportedDeviceFound")
        );
        assert_ne!(x11, window_failed("Failed to initialize X11 client."));
        assert_eq!(other, window_failed("something else"));
    }

    #[test]
    fn an_unwrapped_cause_reads_as_one_line() {
        let line = platform_failed(
            "called `Result::unwrap()` on an `Err` value: Failed to initialize X11 client.\n\n\
             Caused by:\n    Unknown connection error",
        );

        assert!(!line.contains('\n'), "{line}");
        assert!(!line.contains("unwrap"), "{line}");
        assert!(
            line.contains("X11 client. Caused by: Unknown connection error"),
            "{line}"
        );
    }
}
