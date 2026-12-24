use gpui::{Pixels, SharedString, TextRun, Window, font, px};

use crate::ui::SIDEBAR_W;

/// An entry's text size, in rems: the `text_sm` a settings window sets.
const TEXT: f32 = 0.875;

/// What an entry's width holds besides its label: the sidebar's padding and border, the entry's
/// own padding, its icon and the gap after it.
const CHROME: Pixels = px(8. * 2. + 1. + 12. * 2. + 14. + 8.);

/// How wide `text` draws on one line, at a size in rems. A line break in it is measured as a space.
pub fn text_width(
    text: impl Into<SharedString>,
    size: f32,
    family: impl Into<SharedString>,
    window: &Window,
) -> Pixels {
    let mut text: SharedString = text.into();
    // gpui shapes one line at a time and asserts on a break.
    if text.contains('\n') {
        text = text.replace('\n', " ").into();
    }

    let run = TextRun {
        len: text.len(),
        font: font(family),
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };

    window
        .text_system()
        .shape_line(text, window.rem_size() * size, &[run], None)
        .width
}

/// A sidebar wide enough for its longest page label, up to half the window. An entry's label
/// stays on one line, and a name like "Рабочее пространство" doesn't fit [`SIDEBAR_W`].
pub fn nav_width(
    labels: &[SharedString],
    family: impl Into<SharedString>,
    window: &Window,
) -> Pixels {
    let family = family.into();

    let longest = labels
        .iter()
        .map(|label| text_width(label.clone(), TEXT, family.clone(), window))
        .fold(Pixels::ZERO, Pixels::max);

    (longest + CHROME)
        .ceil()
        .min(window.viewport_size().width / 2.)
        .max(SIDEBAR_W)
}
