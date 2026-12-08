pub mod about_window;
#[allow(dead_code)]
pub mod adopt;
pub mod desktop_integration;

#[cfg(any(windows, test))]
pub mod file_types;
pub mod no_window;
pub mod signals;
pub mod single_instance;
pub mod updater;
pub mod updates;
pub mod welcome_window;
