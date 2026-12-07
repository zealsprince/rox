//! The windows that write a track's tags and pictures into its file: the tag editor and its
//! tools, the cover editor, and the genre tagger. The app reaches them through the openers and
//! at their old paths, which it re-exports.

// The shared helpers these windows reach as `crate::matching`, the path they had in the app.
use rox_panel_kit::matching;

pub mod cover;
pub mod genre_tagger;
pub mod tags;
