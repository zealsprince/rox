//! The preview tile a workspace is picked from, in Welcome's quick start and in Browse
//! Workspaces.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, App, Div, ImageSource, MouseButton, ObjectFit,
    SharedString, Window, div, img, prelude::*, px, svg,
};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_kit::plate::{self, Baseline, Face};

pub(crate) const FRAME_ASPECT: f32 = 16. / 9.;

/// The body text size the window sets with `text_sm`, in rems.
const CAPTION_SIZE: f32 = 0.875;

const CAPTION: Baseline = Baseline::new(
    1.25,
    &[(Face::Mono, plate::MONO_SIZE), (Face::Body, CAPTION_SIZE)],
);

pub(crate) struct Tile {
    pub index: usize,
    pub title: SharedString,
    pub author: Option<SharedString>,
    /// The picture and its width over its height.
    pub picture: Option<(ImageSource, f32)>,
    pub hovered: bool,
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
            hovered: false,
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
        hovered,
        coloured,
        width,
        tag,
        marked,
        over,
        foot,
    } = tile;

    // The one in use keeps its colour, the rest take theirs under the pointer.
    let lit = hovered || marked || coloured;
    let frame_height = (width / FRAME_ASPECT).round();
    let picture = div()
        .w_full()
        .h(px(frame_height))
        .flex_none()
        .relative()
        .overflow_hidden()
        .bg(palette::bg_control())
        .map(|d| match picture {
            Some((source, aspect)) if width / aspect > frame_height => {
                let height = (width / aspect).round();
                let pan = height - frame_height;
                // Exact aspect, whole pixels: Cover's ratio check jitters while panning.
                let frame = move |offset: f32| {
                    img(source.clone())
                        .absolute()
                        .left(px(0.))
                        .top(px(-offset))
                        .w_full()
                        .h(px(height))
                        .object_fit(ObjectFit::Fill)
                        .grayscale(!lit)
                };
                if hovered && !rox_core::settings::reduce_motion() {
                    let duration = Duration::from_secs_f32((pan / 12.).clamp(4., 16.));
                    d.child(
                        frame(0.).with_animation(
                            "pan",
                            Animation::new(duration)
                                .repeat()
                                .with_easing(|t| 0.5 - 0.5 * (t * std::f32::consts::TAU).cos()),
                            move |el, delta| el.top(px(-(delta * pan).round())),
                        ),
                    )
                } else {
                    d.child(frame(0.))
                }
            }

            Some((source, _)) => d.child(
                img(source)
                    .size_full()
                    .overflow_hidden()
                    .object_fit(ObjectFit::Cover)
                    .grayscale(!lit),
            ),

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
                    // The tile under them applies on a press.
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(over),
            )
        });

    let caption = CAPTION
        .row()
        .gap(tokens::SPACE_SM)
        .child(
            CAPTION.set(
                plate::mono_label()
                    .flex_none()
                    .when(hovered || marked, |d| d.text_color(palette::accent()))
                    .child(plate::number(index)),
                Face::Mono,
                plate::MONO_SIZE,
            ),
        )
        .child(
            CAPTION.set(
                div()
                    .min_w_0()
                    .text_color(if hovered || marked {
                        palette::text_bright()
                    } else {
                        palette::text_muted()
                    })
                    .child(title),
                Face::Body,
                CAPTION_SIZE,
            ),
        )
        .when_some(author, |d, author| {
            d.child(
                CAPTION.set(
                    plate::mono_label()
                        .min_w_0()
                        .text_color(palette::text_faint())
                        .child(rox_i18n::t!("welcome-tile-by", author = author.to_string())),
                    Face::Mono,
                    plate::MONO_SIZE,
                ),
            )
        })
        .when_some(tag, |d, tag| {
            d.child(div().flex_1().min_w(tokens::SPACE_XS)).child(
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
        .hover(|d| d.opacity(0.85))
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

/// How many tiles go across `across` and how wide each is.
pub(crate) fn columns(across: f32, gap: f32) -> (f32, f32) {
    const MIN_TILE_W: f32 = 300.0;
    const MAX_TILE_COLUMNS: f32 = 3.0;
    const MAX_TILE_W: f32 = 900.0;

    let columns = (across / MIN_TILE_W).floor().clamp(1., MAX_TILE_COLUMNS);
    let width = (((across - gap * (columns - 1.)) / columns).min(MAX_TILE_W)).floor();

    (columns, width)
}
