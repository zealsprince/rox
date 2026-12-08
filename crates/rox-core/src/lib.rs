pub mod acoustic;
pub mod continuation;
pub mod desktop;
pub mod fmt;
pub mod install;
pub mod logging;
pub mod pace;
pub mod pattern;
pub mod release;
pub mod settings;

/// Wayland ignores xdg-activation between windows that don't share an app id.
pub const APP_ID: &str = "rox";

pub const QUEUE_CAP: usize = 1000;

pub const SHUFFLE_SEED: usize = 100;
