//! The plugin host (ADR 30): a plugin is a folder with a `plugin.json`, or a
//! `.roxp` package of one (ADR 32), run as a subprocess speaking JSON-RPC
//! over its stdin and stdout. A renderer (ADR 37) is the same format under
//! its own names, a `renderer.json` and a `.roxr`. This crate loads the
//! manifest, hashes and unpacks packages, spawns and supervises the process,
//! and reads its streams. It knows nothing of the library, the player or the
//! UI; `rox-services` turns a host into an opener and a sync.
//!
//! A plugin runs in the sandbox unless its manifest asks to run unconfined
//! (ADR 39). Either way the host only runs what the user switched on, never
//! trusts a byte the plugin sends, and leaves nothing it started running.

pub mod env;
pub mod hash;
pub mod host;
pub use rox_package::hosts;
pub mod loader;
pub mod manifest;
pub mod package;
pub mod process;
#[cfg(target_os = "linux")]
pub mod proxy;
pub mod relocate;
pub mod renderer_settings;
pub mod sandbox;
pub mod search;
pub mod shown;
pub mod stream;
pub mod wire;

pub use host::{Host, HostConfig, Status, Timeouts};
pub use loader::{Loaded, Origin};
pub use manifest::Manifest;
pub use rox_package::kind::{self, Kind};
pub use stream::{Options, Stats, Stream};
