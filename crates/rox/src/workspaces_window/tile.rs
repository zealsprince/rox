//! The preview tile a workspace is picked from, in Welcome's quick start and in Browse
//! Workspaces.

use std::time::Duration;

use gpui::{
    AnyElement, App, Div, ImageSource, MouseButton, ObjectFit, SharedString, Window, div, img,
    prelude::*, px, relative, rems, svg,
};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_kit::plate::{self, Baseline, Face};

use super::hover::Stand;

pub(crate) const FRAME_ASPECT: f32 = 16. / 9.;

/// The body text size the window sets with `text_sm`, in rems.
const CAPTION_SIZE: f32 = 0.875;

const CAPTION_LINE: f32 = 1.25;

/// The least room the author is shown in, in rems. With less left beside the name it's dropped.
const AUTHOR_MIN: f32 = 4.5;

const CAPTION: Baseline = Baseline::new(
    CAPTION_LINE,
    &[(Face::Mono, plate::MONO_SIZE), (Face::Body, CAPTION_SIZE)],
);

pub(crate) struct Tile {
    pub index: usize,
    pub title: SharedString,
    pub author: Option<SharedString>,
    /// The picture and its width over its height.
    pub picture: Option<(ImageSource, f32)>,
    /// The picture is on its way, so its frame stays empty.
    pub loading: bool,
    pub stand: Stand,
    /// Shows the picture in its colours at rest too.
    pub coloured: bool,
    pub width: f32,
    /// A word at the end of the caption.
    pub tag: Option<SharedString>,
    /// The workspace in use: an accent frame, and the tag in the accent.
    pub marked: bool,
    /// Controls laid over the picture's top right corner. A press on them stays with them.
    pub over: Option<AnyElement>,
    /// Stands in for the caption.
    pub foot: Option<AnyElement>,
}

impl Tile {
    pub(crate) fn new(index: usize, title: SharedString, width: f32) -> Tile {
        Tile {
            index,
            title,
            author: None,
            picture: None,
            loading: false,
            stand: Stand::default(),
            coloured: false,
            width,
            tag: None,
            marked: false,
            over: None,
            foot: None,
        }
    }
}

pub(crate) fn workspace_tile(
    tile: Tile,
    on_click: impl Fn(&gpui::MouseDownEvent, &mut Window, &mut App) + 'static,
) -> Div {
    let Tile {
        index,
        title,
        author,
        picture,
        loading,
        stand,
        coloured,
        width,
        tag,
        marked,
        over,
        foot,
    } = tile;

    // The one in use keeps its colour, the rest take theirs under the pointer.
    let colour = if marked || coloured { 1. } else { stand.glow };
    let bright = if marked { 1. } else { stand.glow };
    let frame_height = frame_height(width);
    let picture = div()
        .w_full()
        .h(px(frame_height))
        .flex_none()
        .relative()
        .overflow_hidden()
        .bg(palette::bg_control())
        .map(|d| match picture {
            Some((source, aspect)) => {
                let (_, height) = drawn(width, aspect);
                let top = -((height - frame_height) * stand.pan).round();
                let layer = |grey: bool| {
                    let picture = img(source.clone()).grayscale(grey);
                    if height > frame_height {
                        // Exact aspect, whole pixels: Cover's ratio check jitters while panning.
                        picture
                            .absolute()
                            .left(px(0.))
                            .top(px(top))
                            .w_full()
                            .h(px(height))
                            .object_fit(ObjectFit::Fill)
                    } else {
                        picture
                            .absolute()
                            .inset_0()
                            .size_full()
                            .overflow_hidden()
                            .object_fit(ObjectFit::Cover)
                    }
                };

                d.when(colour < 1., |d| d.child(layer(true)))
                    .when(colour > 0., |d| d.child(layer(false).opacity(colour)))
            }

            None if loading => d,

            None => d.flex().items_center().justify_center().child(
                svg()
                    .path(icons::APP_WINDOW)
                    .size(px(20.))
                    .text_color(palette::text_faint()),
            ),
        })
        .when(marked, |d| {
            d.child(
                div()
                    .absolute()
                    .inset_0()
                    .border_2()
                    .border_color(palette::accent()),
            )
        })
        .when_some(over, |d, over| {
            d.child(
                div()
                    .absolute()
                    .top(tokens::SPACE_XS)
                    .right(tokens::SPACE_XS)
                    .opacity(stand.glow)
                    // The tile under them applies on a press.
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(over),
            )
        });

    // The name keeps its room and the author takes what's left, so the row stays one line. An
    // author with no room beside the name wraps to a second line, which is cut off.
    let words = div()
        .flex_1()
        .min_w_0()
        .h(rems(CAPTION_LINE))
        .overflow_hidden()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_start()
        .content_start()
        .gap_x(tokens::SPACE_SM)
        .child(
            CAPTION.set(
                div()
                    .flex_none()
                    .max_w(relative(1.))
                    .truncate()
                    .text_color(palette::mix(
                        palette::text_muted(),
                        palette::text_bright(),
                        bright,
                    ))
                    .child(title),
                Face::Body,
                CAPTION_SIZE,
            ),
        )
        .when_some(author, |d, author| {
            d.child(
                CAPTION.set(
                    plate::mono_label()
                        .flex_1()
                        .min_w(rems(AUTHOR_MIN))
                        .truncate()
                        .text_color(palette::text_faint())
                        .child(rox_i18n::t!("welcome-tile-by", author = author.to_string())),
                    Face::Mono,
                    plate::MONO_SIZE,
                ),
            )
        });

    let caption = CAPTION
        .row()
        .gap(tokens::SPACE_SM)
        .child(
            CAPTION.set(
                plate::mono_label()
                    .flex_none()
                    .text_color(palette::mix(
                        palette::text_muted(),
                        palette::accent(),
                        bright,
                    ))
                    .child(plate::number(index)),
                Face::Mono,
                plate::MONO_SIZE,
            ),
        )
        .child(words)
        .when_some(tag, |d, tag| {
            d.child(
                CAPTION.set(
                    plate::mono_label()
                        .flex_none()
                        .text_color(if marked {
                            palette::accent()
                        } else {
                            palette::text_faint()
                        })
                        .child(tag),
                    Face::Mono,
                    plate::MONO_SIZE,
                ),
            )
        });

    div()
        .w(px(width))
        .flex()
        .flex_col()
        .flex_none()
        .gap(tokens::SPACE_XS)
        .cursor_pointer()
        .opacity(1. - 0.15 * stand.glow)
        .on_mouse_down(MouseButton::Left, on_click)
        .child(picture)
        .child(match foot {
            Some(foot) => div()
                .cursor_default()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(foot)
                .into_any_element(),
            None => caption.into_any_element(),
        })
}

fn frame_height(width: f32) -> f32 {
    (width / FRAME_ASPECT).round()
}

/// The size a picture of this aspect is drawn at in a tile this wide: across the frame, or as tall
/// as it where that would leave a gap.
pub(crate) fn drawn(width: f32, aspect: f32) -> (f32, f32) {
    let frame_height = frame_height(width);
    let height = (width / aspect).round();

    if height > frame_height {
        (width, height)
    } else {
        (frame_height * aspect, frame_height)
    }
}

/// One pan down a picture and back, at a pace set by how much of it the frame leaves out.
pub(crate) fn pan_cycle(width: f32, aspect: f32) -> Duration {
    let hidden = drawn(width, aspect).1 - frame_height(width);

    Duration::from_secs_f32((hidden / 12.).clamp(4., 16.))
}

/// How many tiles go across `across` and how wide each is.
pub(crate) fn columns(across: f32, gap: f32) -> (f32, f32) {
    const MIN_TILE_W: f32 = 300.0;
    const MAX_TILE_COLUMNS: f32 = 3.0;
    const MAX_TILE_W: f32 = 900.0;

    let columns = (across / MIN_TILE_W).floor().clamp(1., MAX_TILE_COLUMNS);
    let width = (((across - gap * (columns - 1.)) / columns).min(MAX_TILE_W)).floor();

    (columns, width)
}
