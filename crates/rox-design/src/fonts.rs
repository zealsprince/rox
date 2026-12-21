//! The typefaces rox ships, and the family every window's root text takes. Every face is static,
//! so each weight is a face of its own on every platform rather than an instance of a variable
//! font. Registering them with gpui is the app's job, beside the fonts a workspace bundles.

use std::borrow::Cow;
use std::sync::RwLock;

use gpui::{App, SharedString};
use gpui_component::Theme;

use crate::assets::Assets;

/// The family rox ships, there on every machine for a look that names it.
pub const INTER: &str = "Inter";

/// rox.music's display face, for headings. One weight only: gpui draws a variable font at its
/// default instance whatever weight it's asked for, so this is a static instance.
pub const MARTIAN_GROTESK: &str = "Martian Grotesk";

/// The weight the bundled Martian Grotesk faces are cut at. rox.music sets 720. cosmic-text's
/// script fallback takes a face only at the exact weight, and 700 is one CJK families ship, so
/// a Japanese or Chinese heading can find its face there before the search over every face.
pub const MARTIAN_GROTESK_WEIGHT: f32 = 700.;

/// rox.music's mono face, for small labels. A static instance at 500.
pub const MARTIAN_MONO: &str = "Martian Mono";

/// The weight the bundled Martian Mono face is cut at.
pub const MARTIAN_MONO_WEIGHT: f32 = 500.;

/// gpui's name for the OS interface font, which rox draws in when the app font setting is left at
/// its default: San Francisco on macOS, the system UI font on Windows, and on Linux gpui's own
/// pick, falling back through its stack of common desktop families.
pub const SYSTEM: &str = ".SystemUIFont";

/// The weights and styles rox's own text draws in. A weight between two of these takes the
/// nearer face.
const FACES: &[&str] = &[
    "fonts/Inter-Regular.ttf",
    "fonts/Inter-Italic.ttf",
    "fonts/Inter-Medium.ttf",
    "fonts/Inter-SemiBold.ttf",
    "fonts/Inter-Bold.ttf",
    "fonts/MartianGrotesk-Bold.ttf",
    "fonts/MartianGrotesk-BoldItalic.ttf",
    "fonts/MartianMono-Medium.ttf",
];

static CHOSEN: RwLock<Option<SharedString>> = RwLock::new(None);

static DISPLAY_CHOSEN: RwLock<Option<SharedString>> = RwLock::new(None);

/// Every shipped face, by its path in the build. A path missing from the build has no bytes.
pub fn faces() -> impl Iterator<Item = (&'static str, Option<Cow<'static, [u8]>>)> {
    FACES
        .iter()
        .map(|path| (*path, Assets::get(path).map(|file| file.data)))
}

/// The family the app font setting picked, None when it's left at the default.
pub fn chosen() -> Option<SharedString> {
    CHOSEN.read().unwrap().clone()
}

/// The family rox's text draws in: the setting's pick, or the OS interface font.
pub fn family() -> SharedString {
    chosen().unwrap_or_else(|| SharedString::new_static(SYSTEM))
}

pub fn set_chosen(font: Option<SharedString>, cx: &mut App) {
    *CHOSEN.write().unwrap() = font;
    publish(cx);
    cx.refresh_windows();
}

/// The family the display font setting picked, None when it's left at the default.
pub fn display_chosen() -> Option<SharedString> {
    DISPLAY_CHOSEN.read().unwrap().clone()
}

/// The family large headings and numbers draw in: the display font setting's pick, or
/// Martian Grotesk.
pub fn display_family() -> SharedString {
    display_chosen().unwrap_or_else(|| SharedString::new_static(MARTIAN_GROTESK))
}

pub fn set_display_chosen(font: Option<SharedString>, cx: &mut App) {
    *DISPLAY_CHOSEN.write().unwrap() = font;
    cx.refresh_windows();
}

/// Hands the family to the two places text takes it from without asking rox: gpui-component's
/// theme, which its root, menus and tooltips read, and gpui's default, which text drawn outside
/// any root takes, as a tooltip view's does. A theme switch resets the theme's, so the palette
/// sets it again on every switch.
pub fn publish(cx: &mut App) {
    gpui::set_default_font_family(Some(family()));
    if cx.has_global::<Theme>() {
        Theme::global_mut(cx).font_family = family();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shipped_face_is_in_the_build() {
        let faces: Vec<_> = faces().collect();
        assert_eq!(faces.len(), FACES.len());
        for (path, bytes) in faces {
            let bytes = bytes.unwrap_or_else(|| panic!("{path} isn't embedded"));
            assert_eq!(&bytes[..4], &[0, 1, 0, 0], "{path} is a TrueType face");
        }
    }

    #[test]
    fn the_default_family_is_the_os_font() {
        assert_eq!(chosen(), None);
        assert_eq!(family().as_ref(), SYSTEM);
    }

    #[test]
    fn the_default_display_family_is_martian_grotesk() {
        assert_eq!(display_chosen(), None);
        assert_eq!(display_family().as_ref(), MARTIAN_GROTESK);
    }
}
