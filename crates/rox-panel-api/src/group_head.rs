use gpui::{
    AnyElement, Div, ObjectFit, Pixels, SharedString, div, img, linear_color_stop, linear_gradient,
    prelude::*, px, rems, svg,
};
use serde::{Deserialize, Serialize};

use crate::panel::{ArrangeItem, ArrangeSpec, DividerStyle, GapLength};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_kit::motif;
use rox_services::thumbs::Thumb;

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Headers {
    Off,
    Compact,
    #[default]
    Expanded,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HeadPiece {
    Artist,
    Album,
    Year,
    Genre,
    Quality,
    Tracks,
    Time,
    Spacer(GapLength),
    Divider(DividerStyle),
    Art,
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArtSide {
    #[default]
    Left,
    Right,
}

pub const MOSAIC: usize = 4;

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TileFace {
    Mosaic,
    #[default]
    Tinted,
    Gradient,
    Color,
}

impl TileFace {
    pub fn label(self) -> gpui::SharedString {
        match self {
            TileFace::Mosaic => rox_i18n::t!("tile-face-mosaic"),
            TileFace::Tinted => rox_i18n::t!("tile-face-tinted"),
            TileFace::Gradient => rox_i18n::t!("tile-face-gradient"),
            TileFace::Color => rox_i18n::t!("tile-face-color"),
        }
    }

    pub fn is_card(self) -> bool {
        matches!(self, TileFace::Gradient | TileFace::Color)
    }
}

impl ArrangeItem for HeadPiece {
    fn catalog() -> &'static [ArrangeSpec<Self>] {
        PIECES
    }
}

pub const PIECES: &[ArrangeSpec<HeadPiece>] = &[
    ArrangeSpec {
        key: "head-piece-artist",
        icon: Some(icons::MIC),
        value: HeadPiece::Artist,
        repeats: false,
        variants: &[],
    },
    ArrangeSpec {
        key: "head-piece-album",
        icon: Some(icons::DISC),
        value: HeadPiece::Album,
        repeats: false,
        variants: &[],
    },
    ArrangeSpec {
        key: "head-piece-year",
        icon: Some(icons::CALENDAR),
        value: HeadPiece::Year,
        repeats: false,
        variants: &[],
    },
    ArrangeSpec {
        key: "head-piece-genre",
        icon: Some(icons::TAG),
        value: HeadPiece::Genre,
        repeats: false,
        variants: &[],
    },
    ArrangeSpec {
        key: "head-piece-quality",
        icon: Some(icons::AUDIO_WAVEFORM),
        value: HeadPiece::Quality,
        repeats: false,
        variants: &[],
    },
    ArrangeSpec {
        key: "head-piece-tracks",
        icon: Some(icons::LIST_MUSIC),
        value: HeadPiece::Tracks,
        repeats: false,
        variants: &[],
    },
    ArrangeSpec {
        key: "head-piece-time",
        icon: Some(icons::CLOCK),
        value: HeadPiece::Time,
        repeats: false,
        variants: &[],
    },
    crate::spacer_spec!(HeadPiece::Spacer),
    crate::divider_spec!(HeadPiece::Divider),
    ArrangeSpec {
        key: "head-piece-art",
        icon: Some(icons::IMAGE),
        value: HeadPiece::Art,
        repeats: false,
        variants: &[],
    },
];

pub fn stock_compact() -> Vec<HeadPiece> {
    vec![
        HeadPiece::Artist,
        HeadPiece::Album,
        HeadPiece::Spacer(GapLength::Stretch),
        HeadPiece::Year,
    ]
}

pub fn stock_name_line() -> Vec<HeadPiece> {
    vec![
        HeadPiece::Artist,
        HeadPiece::Spacer(GapLength::Stretch),
        HeadPiece::Year,
    ]
}

pub fn stock_meta_line() -> Vec<HeadPiece> {
    vec![
        HeadPiece::Album,
        HeadPiece::Spacer(GapLength::Stretch),
        HeadPiece::Genre,
        HeadPiece::Quality,
        HeadPiece::Tracks,
        HeadPiece::Time,
    ]
}

#[derive(Default)]
pub struct GroupHead {
    pub name: SharedString,
    pub name_reading: SharedString,
    pub album: SharedString,
    pub album_reading: SharedString,
    pub year: u16,
    pub genre: SharedString,
    pub quality: SharedString,
    pub tracks: u32,
    pub total_ms: u64,
    pub tiled: bool,
    pub thumb: Option<Thumb>,
}

pub struct HeadLook {
    pub tile_side: Pixels,
    pub show_art: bool,
    pub show_year: bool,
    pub show_details: bool,
    pub line_px: Pixels,
    pub art_side: ArtSide,
    pub art_margin: Pixels,
    pub art_rounding: f32,
    pub font_scale: f32,
    /// The album name comes before the artist, so it takes the bright, larger face.
    pub album_leads: bool,
}

/// Whether the album comes before the artist in reading order across `lines`.
pub fn album_leads<'a>(lines: impl IntoIterator<Item = &'a [HeadPiece]>) -> bool {
    lines
        .into_iter()
        .flatten()
        .find(|piece| matches!(piece, HeadPiece::Artist | HeadPiece::Album))
        == Some(&HeadPiece::Album)
}

pub fn khz(hz: u32) -> String {
    if hz == 0 {
        return String::new();
    }
    // Integer hundredths: 22050 through an f32 divide comes out at 22.04999.
    let hundredths = (hz + 5) / 10;

    let places = match hundredths % 100 {
        0 => 0,
        rest if rest % 10 == 0 => 1,
        _ => 2,
    };
    rox_i18n::format::format_float(f64::from(hundredths) / 100.0, places)
}

pub fn stream_format(bit_depth: u8, sample_rate_hz: u32) -> String {
    match (bit_depth, khz(sample_rate_hz)) {
        (0, rate) if rate.is_empty() => String::new(),
        (0, rate) => format!("{rate} {}", rox_i18n::t!("unit-khz")),
        (bits, rate) if rate.is_empty() => format!("{bits} bit"),
        (bits, rate) => format!("{bits}/{rate} {}", rox_i18n::t!("unit-khz")),
    }
}

pub fn effective_head_lines(
    headers: Headers,
    compact: &[HeadPiece],
    lines: &[Vec<HeadPiece>],
) -> Vec<Vec<HeadPiece>> {
    let lines: Vec<Vec<HeadPiece>> = match headers {
        Headers::Expanded => lines.iter().filter(|l| !l.is_empty()).cloned().collect(),
        _ => vec![compact.to_vec()],
    };
    if lines.is_empty() {
        vec![Vec::new()]
    } else {
        lines
    }
}

pub fn quality(
    codec: Option<&str>,
    min_kbps: u16,
    max_kbps: u16,
    bit_depth: u8,
    sample_rate_hz: u32,
) -> String {
    let kbps = match (min_kbps, max_kbps) {
        (0, _) => String::new(),
        (min, max) if min == max => format!("{min} kbps"),
        (min, max) => format!("{min}-{max} kbps"),
    };
    let format = stream_format(bit_depth, sample_rate_hz);
    [codec.unwrap_or(""), format.as_str(), kbps.as_str()]
        .iter()
        .filter(|p| !p.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Every row paints the whole block-tall square: a slice per row leaves seams on fractional pixels.
/// The radius goes on the cover, since gpui content masks stay rectangular.
pub fn tile(
    thumb: Thumb,
    side: Pixels,
    rounding: f32,
    lift: Pixels,
    art_side: ArtSide,
    margin: Pixels,
) -> AnyElement {
    tile_frame(
        art_content(thumb, rounding, 16., false),
        side,
        lift,
        art_side,
        margin,
    )
}

/// Up to four album covers, or the one there is, with no face of its own.
pub fn mosaic_tile(
    thumbs: &[Thumb],
    side: Pixels,
    rounding: f32,
    lift: Pixels,
    art_side: ArtSide,
    margin: Pixels,
) -> AnyElement {
    let content = if thumbs.len() >= MOSAIC {
        mosaic_content(thumbs, rounding, false)
    } else {
        let first = thumbs.first().cloned().unwrap_or(Thumb::Missing);
        art_content(first, rounding, 16., false)
    };
    tile_frame(content, side, lift, art_side, margin)
}

#[allow(clippy::too_many_arguments)]
pub fn genre_tile(
    face: TileFace,
    thumbs: &[Thumb],
    name: &str,
    side: Pixels,
    rounding: f32,
    lift: Pixels,
    art_side: ArtSide,
    margin: Pixels,
) -> AnyElement {
    let (color, partner) = palette::genre_color_pair(name);
    let seed = palette::genre_seed(name);
    let card = |background: gpui::Background, base: gpui::Rgba| -> AnyElement {
        div()
            .size_full()
            .relative()
            .overflow_hidden()
            .rounded(px(rounding))
            .bg(background)
            .child(motif(seed, palette::text_on(base)))
            .into_any_element()
    };
    let grayed = face == TileFace::Tinted;
    let covers: Option<AnyElement> = if face.is_card() || thumbs.is_empty() {
        None
    } else if thumbs.len() >= MOSAIC {
        Some(mosaic_content(thumbs, rounding, grayed))
    } else {
        Some(art_content(thumbs[0].clone(), rounding, 16., grayed))
    };
    let content: AnyElement = match (face, covers) {
        (TileFace::Color, _) => card(color.into(), color),
        // The grid's angle rule, so neighbours in a hue family still tilt apart.
        (TileFace::Gradient, _) => card(
            linear_gradient(
                ((seed >> 45) % 360) as f32,
                linear_color_stop(color, 0.0),
                linear_color_stop(partner, 1.0),
            ),
            color,
        ),
        (TileFace::Tinted, Some(covers)) => div()
            .size_full()
            .relative()
            .child(covers)
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(rounding))
                    .bg(palette::alpha(color, 0x73)),
            )
            .into_any_element(),
        (TileFace::Tinted, None) if !name.is_empty() => card(color.into(), color),
        (_, Some(covers)) => covers,
        (_, None) => art_content(Thumb::Missing, rounding, 16., false),
    };
    tile_frame(content, side, lift, art_side, margin)
}

fn mosaic_content(thumbs: &[Thumb], rounding: f32, grayed: bool) -> AnyElement {
    let quarter = |thumb: &Thumb, corner: usize| -> AnyElement {
        match thumb {
            Thumb::Ready(image) => {
                let image = img(image.clone())
                    .size_full()
                    .overflow_hidden()
                    .object_fit(ObjectFit::Cover)
                    .grayscale(grayed);
                match corner {
                    0 => image.rounded_tl(px(rounding)),
                    1 => image.rounded_tr(px(rounding)),
                    2 => image.rounded_bl(px(rounding)),
                    _ => image.rounded_br(px(rounding)),
                }
                .into_any_element()
            }
            _ => div()
                .size_full()
                .bg(palette::bg_elevated())
                .into_any_element(),
        }
    };
    let half = |a: AnyElement, b: AnyElement| {
        let cell = |content: AnyElement| div().flex_1().min_w_0().overflow_hidden().child(content);
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_row()
            .child(cell(a))
            .child(cell(b))
    };
    div()
        .size_full()
        .flex()
        .flex_col()
        .child(half(quarter(&thumbs[0], 0), quarter(&thumbs[1], 1)))
        .child(half(quarter(&thumbs[2], 2), quarter(&thumbs[3], 3)))
        .into_any_element()
}

fn tile_frame(
    content: AnyElement,
    side: Pixels,
    lift: Pixels,
    art_side: ArtSide,
    margin: Pixels,
) -> AnyElement {
    div()
        .absolute()
        .top_0()
        .map(|d| match art_side {
            ArtSide::Left => d.left(margin),
            ArtSide::Right => d.right(margin),
        })
        .w(side)
        .child(
            div()
                .absolute()
                .left_0()
                .w(side)
                .h(side)
                .top(margin - lift)
                .overflow_hidden()
                .child(content),
        )
        .into_any_element()
}

/// The crop is the caller's: `overflow_hidden` here masks against the image's own grown bounds and
/// crops nothing.
pub fn art_content(thumb: Thumb, rounding: f32, icon_px: f32, grayed: bool) -> AnyElement {
    match thumb {
        Thumb::Ready(image) => img(image)
            .size_full()
            .overflow_hidden()
            .object_fit(ObjectFit::Cover)
            .grayscale(grayed)
            .rounded(px(rounding))
            .into_any_element(),
        _ => div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                svg()
                    .path(icons::MUSIC)
                    .size(px(icon_px))
                    .text_color(palette::text_faint()),
            )
            .into_any_element(),
    }
}

fn flush_stats(row: Div, stats: &mut Vec<String>) -> Div {
    if stats.is_empty() {
        return row;
    }
    let text = stats.join(" | ");
    stats.clear();
    row.child(
        div()
            .flex_none()
            .text_color(palette::text_muted())
            .child(SharedString::from(text)),
    )
}

/// The name that leads a head: bright, and a step larger on an expanded head.
fn lead_name(name: impl IntoElement, look: &HeadLook, expanded: bool) -> Div {
    div()
        .text_color(palette::text_bright())
        .map(|d| {
            if expanded {
                d.min_w_0()
                    .truncate()
                    .text_size(rems(1.125 * look.font_scale))
            } else {
                d.flex_none()
            }
        })
        .child(name)
}

fn second_name(name: impl IntoElement) -> Div {
    div()
        .min_w_0()
        .truncate()
        .text_color(palette::text_secondary())
        .child(name)
}

pub fn line_content(
    pieces: &[HeadPiece],
    head: &GroupHead,
    look: &HeadLook,
    expanded: bool,
) -> Div {
    let has_tile = expanded && head.tiled && look.show_art;
    let indent = look.art_margin + look.tile_side + tokens::SPACE_SM;
    let album_here = !head.album.is_empty() && pieces.contains(&HeadPiece::Album);
    let readings = rox_core::settings::show_readings();
    let mut row = div()
        .absolute()
        .inset_0()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_SM)
        .px(tokens::SPACE_SM)
        .text_size(rems(look.font_scale))
        .when(has_tile, |d| match look.art_side {
            ArtSide::Left => d.pl(indent),
            ArtSide::Right => d.pr(indent),
        })
        .overflow_hidden();
    let mut stats: Vec<String> = Vec::new();
    for piece in pieces {
        match piece {
            HeadPiece::Artist => {
                row = flush_stats(row, &mut stats);
                if head.name.is_empty() {
                    if !album_here {
                        row = row.child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_color(palette::text_muted())
                                .child(rox_i18n::t!("head-unknown")),
                        );
                    }
                } else {
                    let name = crate::panel::named(&head.name, &head.name_reading, readings);
                    row = row.child(if look.album_leads {
                        second_name(name)
                    } else {
                        lead_name(name, look, expanded)
                    });
                }
            }
            HeadPiece::Album => {
                row = flush_stats(row, &mut stats);
                if !head.album.is_empty() {
                    let name = crate::panel::named(&head.album, &head.album_reading, readings);
                    row = row.child(if look.album_leads {
                        lead_name(name, look, expanded)
                    } else {
                        second_name(name)
                    });
                }
            }
            HeadPiece::Year => {
                row = flush_stats(row, &mut stats);
                if head.year != 0 {
                    row = row.child(
                        div()
                            .flex_none()
                            .text_color(if expanded {
                                palette::text_secondary()
                            } else {
                                palette::text_muted()
                            })
                            .child(SharedString::from(head.year.to_string())),
                    );
                }
            }
            HeadPiece::Genre => {
                if !head.genre.is_empty() {
                    stats.push(head.genre.to_string());
                }
            }
            HeadPiece::Quality => {
                if !head.quality.is_empty() {
                    stats.push(head.quality.to_string());
                }
            }
            HeadPiece::Tracks => {
                stats.push(
                    rox_i18n::t!("status-count-tracks", count = head.tracks as u64).to_string(),
                );
            }
            HeadPiece::Time => {
                stats.push(fmt_total(head.total_ms));
            }
            HeadPiece::Spacer(length) => {
                row = flush_stats(row, &mut stats);
                row = row.child(crate::panel::spacer(*length));
            }
            HeadPiece::Divider(style) => {
                row = flush_stats(row, &mut stats);
                row = row.child(crate::panel::divider(
                    *style,
                    crate::panel::bar_height(look.font_scale),
                ));
            }
            HeadPiece::Art => {
                row = flush_stats(row, &mut stats);
                if let Some(thumb) = &head.thumb {
                    let side = look.line_px - tokens::SPACE_XS * 2.;

                    row = row.child(
                        div()
                            .flex_none()
                            .w(side)
                            .h(side)
                            .overflow_hidden()
                            .child(art_content(thumb.clone(), look.art_rounding, 12., false)),
                    );
                }
            }
        }
    }
    flush_stats(row, &mut stats)
}

pub fn name_content(head: &GroupHead, look: &HeadLook, expanded: bool) -> Div {
    let mut pieces = if expanded {
        stock_name_line()
    } else {
        stock_compact()
    };
    if !look.show_year {
        pieces.retain(|p| *p != HeadPiece::Year);
    }
    line_content(&pieces, head, look, expanded)
}

pub fn meta_content(head: &GroupHead, look: &HeadLook) -> Div {
    let mut pieces = stock_meta_line();
    if !look.show_details {
        pieces.retain(|p| !matches!(p, HeadPiece::Genre | HeadPiece::Quality));
    }
    line_content(&pieces, head, look, true)
}

pub fn fmt_total(ms: u64) -> String {
    let secs = ms / 1000;
    if secs >= 3600 {
        format!("{}:{:02}:{:02}", secs / 3600, (secs % 3600) / 60, secs % 60)
    } else {
        format!("{}:{:02}", secs / 60, secs % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        HeadPiece, album_leads, khz, quality, stock_compact, stock_meta_line, stock_name_line,
        stream_format,
    };
    use crate::panel::GapLength;

    #[test]
    fn a_rate_reads_as_khz() {
        rox_i18n::pin_thread_locale("en-CA");
        assert_eq!(khz(44100), "44.1");
        assert_eq!(khz(48000), "48");
        assert_eq!(khz(96000), "96");
        assert_eq!(khz(88200), "88.2");
        assert_eq!(khz(22050), "22.05");
        assert_eq!(khz(0), "");
        rox_i18n::pin_thread_locale("de");
        assert_eq!(khz(44100), "44,1");
        assert_eq!(khz(48000), "48");
    }

    #[test]
    fn the_stream_shape_drops_what_it_lacks() {
        rox_i18n::pin_thread_locale("en-CA");
        assert_eq!(stream_format(16, 44100), "16/44.1 kHz");
        assert_eq!(stream_format(24, 96000), "24/96 kHz");
        assert_eq!(stream_format(0, 44100), "44.1 kHz");
        assert_eq!(stream_format(16, 0), "16 bit");
        assert_eq!(stream_format(0, 0), "");
    }

    #[test]
    fn the_group_line_joins_what_agrees() {
        rox_i18n::pin_thread_locale("en-CA");
        assert_eq!(
            quality(Some("flac"), 1006, 1006, 16, 44100),
            "flac 16/44.1 kHz 1006 kbps"
        );
        assert_eq!(
            quality(Some("mp3"), 192, 320, 0, 44100),
            "mp3 44.1 kHz 192-320 kbps"
        );

        assert_eq!(quality(None, 192, 320, 0, 0), "192-320 kbps");
        assert_eq!(quality(None, 0, 0, 0, 0), "");
        assert_eq!(quality(Some("wav"), 0, 0, 16, 48000), "wav 16/48 kHz");
    }

    #[test]
    fn the_name_read_first_leads_the_head() {
        let stock = [stock_name_line(), stock_meta_line()];
        assert!(!album_leads(stock.iter().map(Vec::as_slice)));
        assert!(!album_leads([stock_compact().as_slice()]));

        let album_first = [
            vec![HeadPiece::Album],
            vec![
                HeadPiece::Artist,
                HeadPiece::Spacer(GapLength::Stretch),
                HeadPiece::Year,
            ],
        ];
        assert!(album_leads(album_first.iter().map(Vec::as_slice)));

        assert!(!album_leads([
            [HeadPiece::Year, HeadPiece::Tracks].as_slice()
        ]));
    }
}
