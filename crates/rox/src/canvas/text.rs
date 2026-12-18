use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Bounds, Font, RenderImage, Rgba, SharedString, TextRun, Window, WindowId,
    canvas, point, prelude::*, px, size,
};
use rox_canvas::{Align, CanvasItem, CanvasState, Content};
use rox_core::pattern::{self, Name, Pattern, PatternField};
use rox_design::palette;
use rox_panel_api::panel::AppState;
use rox_services::discord_presence::{PresenceSample, format_quality};

use crate::canvas::fades::Mix;
use crate::canvas::{self, Body};

#[derive(Clone, PartialEq)]
pub(crate) enum CanvasField {
    Artist,
    AlbumArtist,
    Album,
    Title,
    Track,
    Year,
    Genre,
    Station,
    Source,
    Format,
    Unfilled,
}

impl PatternField for CanvasField {
    fn from_name(name: Name) -> Option<Self> {
        Some(match name {
            Name::Artist => CanvasField::Artist,
            Name::AlbumArtist => CanvasField::AlbumArtist,
            Name::Album => CanvasField::Album,
            Name::Title => CanvasField::Title,
            Name::Track => CanvasField::Track,
            Name::Year | Name::Date => CanvasField::Year,
            Name::Genre => CanvasField::Genre,
            Name::Station => CanvasField::Station,
            Name::Source => CanvasField::Source,
            Name::Format => CanvasField::Format,
            Name::Comment | Name::Disc => CanvasField::Unfilled,
            Name::Skip => return None,
        })
    }

    fn fallback(&self) -> &'static str {
        ""
    }
}

pub(crate) const PLACEHOLDERS: &[&str] = &[
    "%artist%",
    "%albumartist%",
    "%album%",
    "%title%",
    "%track%",
    "%year%",
    "%genre%",
    "%station%",
    "%source%",
    "%format%",
];

pub(crate) const NEW_TEXT: &str = "%title%";

/// How strongly a pattern that reads empty shows in design mode.
pub(crate) const FAINT: f32 = 0.45;

/// What a text item shows. In design mode one that reads empty, as `%title%` does with nothing
/// playing, shows its pattern faintly, so it can be found and picked.
pub(crate) fn in_design(rendered: String, pattern: &str, design: bool) -> (String, bool) {
    match design && rendered.trim().is_empty() && !pattern.trim().is_empty() {
        true => (pattern.to_string(), true),
        false => (rendered, false),
    }
}

pub(crate) type Values = Vec<(CanvasField, String)>;

pub(crate) struct Line {
    raw: String,
    parsed: Result<Pattern<CanvasField>, String>,
}

impl Line {
    pub(crate) fn new(text: &str) -> Line {
        Line {
            raw: text.to_string(),
            parsed: pattern::parse_line(text),
        }
    }

    pub(crate) fn error(&self) -> Option<&str> {
        self.parsed.as_ref().err().map(String::as_str)
    }

    pub(crate) fn render(&self, values: &[(CanvasField, String)]) -> String {
        match &self.parsed {
            Ok(pattern) => pattern.render_line(values),
            Err(_) => self.raw.clone(),
        }
    }
}

pub(crate) fn values(sample: Option<&PresenceSample>) -> Values {
    let Some(sample) = sample else {
        return Vec::new();
    };

    vec![
        (CanvasField::Artist, sample.artist.clone()),
        (CanvasField::AlbumArtist, sample.album_artist.clone()),
        (CanvasField::Album, sample.album.clone()),
        (CanvasField::Title, sample.title.clone()),
        (CanvasField::Track, sample.track.clone()),
        (CanvasField::Year, sample.year.clone()),
        (CanvasField::Genre, sample.genre.clone()),
        (CanvasField::Station, sample.station.clone()),
        (CanvasField::Source, sample.source.clone()),
        (
            CanvasField::Format,
            format_quality(&sample.codec, sample.bitrate_kbps),
        ),
    ]
}

pub(crate) fn renders_empty(name: &str, values: &Values) -> Option<bool> {
    static LINES: LazyLock<Vec<(&'static str, Line)>> = LazyLock::new(|| {
        PLACEHOLDERS
            .iter()
            .map(|placeholder| (placeholder.trim_matches('%'), Line::new(placeholder)))
            .collect()
    });

    let (_, line) = LINES.iter().find(|(held, _)| *held == name)?;
    Some(line.render(values).is_empty())
}

pub(crate) fn now_playing(state: &AppState, cx: &App) -> Values {
    let sample = PresenceSample::playing(state.player.read(cx), state.library.read(cx));
    values(sample.as_ref())
}

pub(crate) fn holds_text(canvas: &CanvasState) -> bool {
    let mut found = false;
    canvas.walk(&mut |item, _| found |= matches!(item.content, Content::Text { .. }));
    found
}

pub(crate) fn line_of<'a, G>(
    items: &'a [CanvasItem],
    bodies: &'a [Body<G>],
    id: &str,
) -> Option<&'a Line> {
    for (item, body) in items.iter().zip(bodies) {
        match (&item.content, body) {
            (_, Body::Text(line)) if item.id == id => return Some(line),
            (Content::Group { items }, Body::Group(bodies)) => {
                if let Some(line) = line_of(items, bodies, id) {
                    return Some(line);
                }
            }
            _ => {}
        }
    }

    None
}

pub(crate) fn color(name: &str) -> Rgba {
    if let Some(role) = palette::ROLES.iter().find(|role| role.name == name) {
        return (role.get)(&palette::eased());
    }

    palette::parse_hex(name).unwrap_or_else(palette::text)
}

pub(crate) fn mixed(colors: &Mix, own: &str) -> Rgba {
    let mut out = Rgba {
        r: 0.,
        g: 0.,
        b: 0.,
        a: 0.,
    };
    let mut total = 0.;

    for (name, weight) in colors.parts() {
        let part = color(name.unwrap_or(own));
        out.r += part.r * weight;
        out.g += part.g * weight;
        out.b += part.b * weight;
        out.a += part.a * weight;
        total += weight;
    }

    if total <= 0. {
        return color(own);
    }

    Rgba {
        r: out.r / total,
        g: out.g / total,
        b: out.b / total,
        a: out.a / total,
    }
}

pub(crate) struct Paint {
    pub id: String,
    pub text: SharedString,
    pub family: Option<String>,
    /// At the item's resting size, the box `rest` measures.
    pub size: f32,
    pub color: Rgba,
    pub opacity: f32,
    pub align: Align,
}

/// The longest side a text picture is drawn at, in device pixels.
const MAX_SIDE: f32 = 4096.;

/// How long a text picture no frame has drawn stays in the atlas.
const KEEP: Duration = Duration::from_secs(5);

#[derive(Clone, PartialEq)]
struct Key {
    text: SharedString,
    font: Font,
    size: u32,
    color: [u8; 4],
    align: Align,
    rest: [u32; 2],
    scale: u32,
}

struct Kept {
    key: Key,
    image: Arc<RenderImage>,
    used: Instant,
}

thread_local! {
    /// Each window's text pictures by item. An atlas belongs to one window, so a picture is
    /// dropped from the window that drew it.
    static PICTURES: RefCell<HashMap<(WindowId, String), Kept>> = RefCell::new(HashMap::new());
}

/// The line drawn into a picture at the item's resting size, then painted on its projected
/// corners like an image, so it turns and scales with the item. The picture is redrawn only when
/// what it shows changes, or when the item grows past the detail it was drawn at.
pub(crate) fn element(paint: Paint, corners: [[f32; 2]; 4], rest: [f32; 2]) -> AnyElement {
    let (origin, extent) = canvas::bbox(&corners);
    let local = corners.map(|[x, y]| [x - origin[0], y - origin[1]]);

    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            if paint.text.is_empty() || paint.size <= 0. || rest[0] < 1. || rest[1] < 1. {
                return;
            }

            let scale = (window.scale_factor() * detail(&corners, rest))
                .min(MAX_SIDE / rest[0].max(rest[1]));
            let Some(image) = picture(&paint, rest, scale, window) else {
                return;
            };

            let corners =
                local.map(|[x, y]| point(bounds.origin.x + px(x), bounds.origin.y + px(y)));
            let whole = Bounds::new(point(0., 0.), size(1., 1.));
            window
                .paint_image_quad(
                    corners,
                    whole,
                    image,
                    0,
                    false,
                    [paint.opacity.clamp(0., 1.); 4],
                    gpui::transparent_black(),
                )
                .ok();
        },
    )
    .absolute()
    .left(px(origin[0]))
    .top(px(origin[1]))
    .w(px(extent[0]))
    .h(px(extent[1]))
    .into_any_element()
}

/// How much finer than its resting size the text is drawn, in steps of two so a zoom or a
/// scale animation redraws it only a few times. Never coarser than rest: far text samples down.
fn detail(corners: &[[f32; 2]; 4], rest: [f32; 2]) -> f32 {
    let span = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    let wide = span(corners[0], corners[1]).max(span(corners[3], corners[2])) / rest[0];
    let tall = span(corners[0], corners[3]).max(span(corners[1], corners[2])) / rest[1];
    let ratio = wide.max(tall);

    if ratio <= 1. {
        return 1.;
    }
    ratio.log2().ceil().exp2().min(4.)
}

/// The picture for `paint`, kept from the last frame when nothing it shows has changed.
fn picture(
    paint: &Paint,
    rest: [f32; 2],
    scale: f32,
    window: &mut Window,
) -> Option<Arc<RenderImage>> {
    let style = window.text_style();
    let base = style.font();
    let font = match &paint.family {
        Some(family) => Font {
            family: SharedString::from(family.clone()),
            ..base
        },
        None => base,
    };

    // A pattern's tag value or a hand-edited line can carry a newline.
    let text: SharedString = match rox_panel_kit::one_line(&paint.text) {
        Cow::Borrowed(_) => paint.text.clone(),
        Cow::Owned(text) => text.into(),
    };

    // Shaped here rather than through a text element, so the panel's case is applied here.
    let text: SharedString = match style.text_case.apply(&text) {
        Cow::Borrowed(_) => text,
        Cow::Owned(cased) => cased.into(),
    };

    let rgba = paint.color;
    let key = Key {
        text,
        font,
        size: paint.size.to_bits(),
        color: [rgba.r, rgba.g, rgba.b, rgba.a].map(|c| (c.clamp(0., 1.) * 255.).round() as u8),
        align: paint.align,
        rest: rest.map(f32::to_bits),
        scale: scale.to_bits(),
    };

    let window_id = window.window_handle().window_id();
    let slot = (window_id, paint.id.clone());
    let now = Instant::now();

    let kept = PICTURES.with_borrow_mut(|pictures| {
        let kept = pictures.get_mut(&slot).filter(|kept| kept.key == key)?;
        kept.used = now;
        Some(kept.image.clone())
    });
    if kept.is_some() {
        return kept;
    }

    let image = draw(&key, paint, rest, scale, window)?;

    // The picture it replaces, and any this window hasn't drawn lately, leave the atlas.
    let gone: Vec<Arc<RenderImage>> = PICTURES.with_borrow_mut(|pictures| {
        let mut gone: Vec<Arc<RenderImage>> = pictures
            .insert(
                slot,
                Kept {
                    key,
                    image: image.clone(),
                    used: now,
                },
            )
            .map(|old| old.image)
            .into_iter()
            .collect();

        let stale: Vec<(WindowId, String)> = pictures
            .iter()
            .filter(|((owner, _), kept)| *owner == window_id && now - kept.used > KEEP)
            .map(|(slot, _)| slot.clone())
            .collect();
        for slot in stale {
            gone.extend(pictures.remove(&slot).map(|kept| kept.image));
        }
        gone
    });
    for old in gone {
        window.drop_image(old).ok();
    }

    Some(image)
}

/// Lays the line out in the resting box and composes its glyphs into a BGRA picture, the order
/// the canvas's other pictures use, with straight alpha.
fn draw(
    key: &Key,
    paint: &Paint,
    rest: [f32; 2],
    scale: f32,
    window: &mut Window,
) -> Option<Arc<RenderImage>> {
    let width = (rest[0] * scale).ceil() as u32;
    let height = (rest[1] * scale).ceil() as u32;
    if width == 0 || height == 0 {
        return None;
    }

    let rgba = paint.color;
    let run = TextRun {
        len: key.text.len(),
        font: key.font.clone(),
        color: rgba.into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let font_size = px(paint.size);
    let text_system = window.text_system().clone();
    let line = text_system.shape_line(key.text.clone(), font_size, &[run], None);

    // Placed as `ShapedLine::paint` places it: the line box centred in the item, the baseline
    // centred in the line box.
    let spare = rest[0] - f32::from(line.width);
    let x = match paint.align {
        Align::Left => 0.,
        Align::Center => spare / 2.,
        Align::Right => spare,
    };
    let line_height = paint.size * 1.25;
    let top = (rest[1] - line_height) / 2.;
    let ascent = f32::from(line.ascent);
    let descent = f32::from(line.descent);
    let baseline = top + (line_height - ascent - descent) / 2. + ascent;

    let ink = [rgba.b, rgba.g, rgba.r, rgba.a];
    let mut pixels = image::RgbaImage::new(width, height);

    for shaped in &line.runs {
        for glyph in &shaped.glyphs {
            let Ok(Some((bounds, bytes))) = text_system.glyph_bitmap(
                shaped.font_id,
                glyph.id,
                font_size,
                scale,
                glyph.is_emoji,
            ) else {
                continue;
            };

            let left =
                ((x + f32::from(glyph.position.x)) * scale).floor() as i32 + bounds.origin.x.0;
            let up = ((baseline + f32::from(glyph.position.y)) * scale).floor() as i32
                + bounds.origin.y.0;
            let [w, h] = [bounds.size.width.0, bounds.size.height.0];

            for row in 0..h {
                for col in 0..w {
                    let (px_x, px_y) = (left + col, up + row);
                    if px_x < 0 || px_y < 0 || px_x >= width as i32 || px_y >= height as i32 {
                        continue;
                    }

                    let at = (row * w + col) as usize;
                    let source = match glyph.is_emoji {
                        true => match bytes.get(at * 4..at * 4 + 4) {
                            Some(bgra) => {
                                [bgra[0], bgra[1], bgra[2], bgra[3]].map(|c| f32::from(c) / 255.)
                            }
                            None => continue,
                        },
                        false => match bytes.get(at) {
                            Some(&cover) => {
                                [ink[0], ink[1], ink[2], ink[3] * f32::from(cover) / 255.]
                            }
                            None => continue,
                        },
                    };
                    over(pixels.get_pixel_mut(px_x as u32, px_y as u32), source);
                }
            }
        }
    }

    Some(Arc::new(RenderImage::new(vec![image::Frame::new(pixels)])))
}

/// `source`, BGRA from 0 to 1 with straight alpha, laid over a pixel of the same order.
fn over(pixel: &mut image::Rgba<u8>, source: [f32; 4]) {
    let sa = source[3];
    if sa <= 0. {
        return;
    }

    let da = f32::from(pixel[3]) / 255.;
    let out_a = sa + da * (1. - sa);
    for channel in 0..3 {
        let dc = f32::from(pixel[channel]) / 255.;
        let out = (source[channel] * sa + dc * da * (1. - sa)) / out_a;
        pixel[channel] = (out * 255.).round() as u8;
    }
    pixel[3] = (out_a * 255.).round() as u8;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playing(artist: &str, title: &str) -> Values {
        vec![
            (CanvasField::Artist, artist.to_string()),
            (CanvasField::Title, title.to_string()),
        ]
    }

    #[test]
    fn text_is_drawn_finer_in_steps_of_two_as_it_grows() {
        let quad = |w: f32, h: f32| [[0., 0.], [w, 0.], [w, h], [0., h]];

        assert_eq!(detail(&quad(100., 20.), [100., 20.]), 1.);
        assert_eq!(
            detail(&quad(50., 10.), [100., 20.]),
            1.,
            "far text samples down"
        );
        assert_eq!(detail(&quad(150., 20.), [100., 20.]), 2.);
        assert_eq!(detail(&quad(100., 70.), [100., 20.]), 4.);
        assert_eq!(detail(&quad(1000., 20.), [100., 20.]), 4.);
    }

    #[test]
    fn a_glyph_lays_over_what_is_under_it() {
        let mut clear = image::Rgba([0, 0, 0, 0]);
        over(&mut clear, [1., 0., 0., 0.5]);
        assert_eq!(clear.0, [255, 0, 0, 128]);

        let mut solid = image::Rgba([0, 0, 255, 255]);
        over(&mut solid, [1., 0., 0., 0.5]);
        assert_eq!(solid.0, [128, 0, 128, 255]);

        let mut kept = image::Rgba([10, 20, 30, 40]);
        over(&mut kept, [1., 1., 1., 0.]);
        assert_eq!(kept.0, [10, 20, 30, 40]);
    }

    #[test]
    fn an_empty_field_closes_its_hole() {
        let line = Line::new("%artist% - %title%");

        assert_eq!(
            line.render(&playing("Boards", "Roygbiv")),
            "Boards - Roygbiv"
        );
        assert_eq!(line.render(&playing("", "Roygbiv")), "Roygbiv");
        assert_eq!(line.render(&playing("Boards", "")), "Boards");
    }

    #[test]
    fn a_bad_pattern_keeps_its_text() {
        let unclosed = Line::new("%artist - %title%");
        assert!(unclosed.error().is_some());
        assert_eq!(
            unclosed.render(&playing("Boards", "Roygbiv")),
            "%artist - %title%"
        );

        let unknown = Line::new("%tittle%");
        assert!(unknown.error().is_some());
        assert_eq!(unknown.render(&[]), "%tittle%");

        assert!(Line::new("%title%").error().is_none());
    }

    #[test]
    fn nothing_playing_renders_the_literals() {
        let none = values(None);
        assert!(none.is_empty());

        assert_eq!(Line::new("Now playing").render(&none), "Now playing");
        assert_eq!(Line::new("%artist% - %title%").render(&none), "");
    }

    #[test]
    fn a_color_reads_a_role_or_hex() {
        let accent = palette::ROLES.iter().find(|role| role.name == "accent");
        assert_eq!(
            Some(color("accent")),
            accent.map(|role| (role.get)(&palette::eased()))
        );
        assert_eq!(color("#ff0000"), palette::parse_hex("#ff0000").unwrap());
        assert_eq!(color("not a color"), palette::text());
    }
}
