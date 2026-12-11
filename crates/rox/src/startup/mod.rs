pub mod about_window;
pub mod adopt;
pub mod consent;
pub mod desktop_integration;

#[cfg(any(windows, test))]
pub mod file_types;
pub mod no_window;
pub mod refusal;
pub mod signals;
pub mod single_instance;
pub mod updater;
pub mod updates;
pub mod welcome_window;
