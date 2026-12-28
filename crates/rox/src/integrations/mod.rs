pub mod broadcast;
pub mod drive;
pub(crate) mod frames;
pub(crate) mod global_keys;
pub mod ipc;
#[cfg(debug_assertions)]
mod ipc_addons;
mod ipc_documents;
mod ipc_lyrics;
mod ipc_plugins;
mod ipc_settings;
mod ipc_track;
#[cfg(target_os = "linux")]
mod kwin;
pub mod media_controls;
pub(crate) mod motion;
pub(crate) mod notifications;
mod outbound;
pub mod placement;
#[cfg(target_os = "linux")]
pub(crate) mod session_bus;
pub mod taskbar;
pub mod tray;
