//! The plain lines a launch prints when it can't get a window up, in place of a panic.

pub fn window_failed(reason: &str) -> String {
    rox_i18n::t!("launch-window-failed", reason = reason.to_owned()).to_string()
}
