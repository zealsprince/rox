use gpui::{Pixels, SharedString, TextRun, Window, font, px};

use crate::ui::SIDEBAR_W;

/// An entry's text size, in rems: the `text_sm` a settings window sets.
const TEXT: f32 = 0.875;

/// What an entry's width holds besides its label: the sidebar's padding and border, the entry's
/// own padding, its icon and the gap after it.
const CHROME: Pixels = px(8. * 2. + 1. + 12. * 2. + 14. + 8.);

/// A sidebar wide enough for its longest page label, up to half the window. An entry's label
/// stays on one line, and a name like "Рабочее пространство" doesn't fit [`SIDEBAR_W`].
pub fn nav_width(
    labels: &[SharedString],
    family: impl Into<SharedString>,
    window: &Window,
) -> Pixels {
    let font = font(family);
    let size = window.rem_size() * TEXT;

    let longest = labels
        .iter()
        .map(|label| {
            let run = TextRun {
                len: label.len(),
                font: font.clone(),
                color: gpui::black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let line = window
                .text_system()
                .shape_line(label.clone(), size, &[run], None);

            line.width
        })
        .fold(Pixels::ZERO, Pixels::max);

    (longest + CHROME)
        .ceil()
        .min(window.viewport_size().width / 2.)
        .max(SIDEBAR_W)
}
