pub mod notices;
pub mod shader_confirm;
pub mod window;

/// Bumped each time the settings file is read back after a change on disk, rox's own saves
/// included. An open settings window puts the file's values in the fields nobody is typing into.
#[derive(Default)]
pub(crate) struct SettingsEdited(pub(crate) u64);

impl gpui::Global for SettingsEdited {}
