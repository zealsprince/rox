use std::path::PathBuf;

use gpui::{
    AnyElement, Context, Div, Entity, MouseButton, ObjectFit, Pixels, SharedString, Stateful,
    Window, div, img, prelude::*, px, svg,
};
use gpui_component::Side;
use gpui_component::menu::PopupMenu;
use rox_core::fmt::fmt_ms;

use crate::group_head::{self, HeadPiece, Headers};
use crate::panel::{self, AppState};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_kit::ui as settings_ui;
use rox_services::thumbs::Thumb;

pub const ROW_HEIGHT_MIN: f32 = 18.;
pub const ROW_HEIGHT_MAX: f32 = 48.;
pub const ROW_HEIGHT_STOCK: f32 = 30.;
pub const HEAD_HEIGHT_MAX: f32 = 72.;

pub const HEAD_GAP_MAX: f32 = 24.;
pub const ART_MARGIN_MAX: f32 = 16.;

pub const ROW_SPACING_MAX: f32 = 32.;

pub const HEAD_TEXT_MIN: f32 = 8.;
pub const HEAD_TEXT_MAX: f32 = 32.;
pub const HEAD_TEXT_STOCK: f32 = 16.;

pub const HEAD_LINE_SLOTS: usize = 3;

pub fn fold_head_text(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(
            HEAD_TEXT_MIN,
            settings_ui::ceiling(HEAD_TEXT_MIN, HEAD_TEXT_MAX),
        )
    } else {
        HEAD_TEXT_STOCK
    }
}

pub fn fold_margin(v: f32, max: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0., settings_ui::ceiling(0., max))
    } else {
        0.
    }
}

pub fn fold_row_height(v: Option<f32>, default: f32, max: f32) -> f32 {
    match v {
        Some(v) if v.is_finite() => {
            v.clamp(ROW_HEIGHT_MIN, settings_ui::ceiling(ROW_HEIGHT_MIN, max))
        }
        _ => default,
    }
}

pub struct Column {
    pub key: &'static str,
    pub label: SharedString,
    pub default_on: bool,
}

pub fn default_columns(columns: &[Column]) -> Vec<String> {
    columns
        .iter()
        .filter(|c| c.default_on)
        .map(|c| c.key.to_string())
        .collect()
}

pub struct Cell<'a> {
    pub pos: u32,
    pub title: &'a str,
    pub artist: &'a str,
    pub album: &'a str,
    pub title_reading: &'a str,
    pub artist_reading: &'a str,
    pub album_reading: &'a str,
    pub year: u16,
    pub genre: &'a str,
    pub duration_ms: u32,
    pub rating: u8,
    pub track_id: i64,
    pub favourite: bool,
    pub playing: bool,
    pub plays: u32,
    pub cover: Option<Thumb>,
}

pub fn cell(
    key: &str,
    c: &Cell,
    state: &AppState,
    row_height: f32,
    compact_plays: bool,
) -> Option<Div> {
    let readings = rox_core::settings::show_readings();
    let text = |value: &str, reading: &str, color: gpui::Rgba| {
        div()
            .flex_1()
            .min_w_0()
            .truncate()
            .text_color(color)
            .child(crate::panel::named(value, reading, readings))
    };
    let numeric = |width: f32, value: String| numeric_cell(width, palette::text_muted(), value);
    Some(match key {
        "cover" => cover_cell(&c.cover, row_height),
        "plays" if compact_plays => div()
            .flex_none()
            .w(palette::scaled_px(COMPACT_PLAYS_WIDTH))
            .flex()
            .flex_row()
            .items_center()
            .justify_end()
            .gap(px(1.))
            .when(c.plays > 0, |d| {
                d.child(div().text_xs().text_color(palette::text_muted()).child(
                    SharedString::from(rox_i18n::format::format_int(c.plays as i64)),
                ))
                .child(div().text_xs().text_color(palette::text_faint()).child("|"))
            }),
        "plays" => numeric(PLAYS_WIDTH, fmt_plays(c.plays)),
        "number" => number_cell(c.pos.to_string().into()),
        "name" => div()
            .flex_1()
            .min_w_0()
            .truncate()
            .when(c.playing, |d| d.text_color(palette::accent()))
            .child(crate::panel::named(c.title, c.title_reading, readings)),
        "artist" => text(c.artist, c.artist_reading, palette::text_secondary()),
        "album" => text(c.album, c.album_reading, palette::text_secondary()),
        "genre" => text(c.genre, "", palette::text_muted()),
        "year" => numeric(
            YEAR_WIDTH,
            if c.year == 0 {
                String::new()
            } else {
                c.year.to_string()
            },
        ),
        "duration" => numeric(
            DURATION_WIDTH,
            if c.duration_ms == 0 {
                String::new()
            } else {
                fmt_ms(c.duration_ms)
            },
        ),
        "rating" => crate::track_ui::track_cells::rating(state.clone(), c.track_id, c.rating),
        "favourite" => {
            crate::track_ui::track_cells::favourite(state.clone(), c.track_id, c.favourite)
        }
        _ => return None,
    })
}

pub fn number_cell(text: SharedString) -> Div {
    div()
        .flex_none()
        .w(px(22.))
        .flex()
        .justify_end()
        .text_color(palette::text_muted())
        .child(text)
}

/// gpui paints a `Cover` overrun rather than cropping it, so the box masks, not the image.
pub fn cover_cell(cover: &Option<Thumb>, row_height: f32) -> Div {
    let side = palette::scaled_px(row_height - 6.);
    let content: AnyElement = match cover {
        Some(Thumb::Ready(image)) => div()
            .size(side)
            .overflow_hidden()
            .child(
                img(image.clone())
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .rounded(px(3.)),
            )
            .into_any_element(),
        _ => div()
            .size(side)
            .rounded(px(3.))
            .bg(palette::bg_control())
            .flex()
            .items_center()
            .justify_center()
            .child(
                svg()
                    .path(icons::MUSIC)
                    .size(px(12.))
                    .text_color(palette::text_faint()),
            )
            .into_any_element(),
    };
    div().flex_none().flex().items_center().child(content)
}

/// Px at the stock font size, matching the library table's defaults.
pub const PLAYS_WIDTH: f32 = 56.;

pub const COMPACT_PLAYS_WIDTH: f32 = 32.;
pub const YEAR_WIDTH: f32 = 56.;
pub const DATE_WIDTH: f32 = 96.;

pub fn date_text(year: u16, month: u8, day: u8) -> String {
    match (year, month, day) {
        (0, _, _) => String::new(),
        (y, m, d) if m > 0 && d > 0 => rox_i18n::format::format_date(i32::from(y), m, d),
        (y, _, _) => y.to_string(),
    }
}
pub const DURATION_WIDTH: f32 = 64.;
pub const LAST_PLAYED_WIDTH: f32 = 84.;
pub const SOURCE_WIDTH: f32 = 140.;

pub fn numeric_cell(width: f32, color: gpui::Rgba, value: String) -> Div {
    div()
        .flex_none()
        .w(palette::scaled_px(width))
        .flex()
        .justify_end()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_color(color)
        .child(SharedString::from(value))
}

#[derive(Clone)]
pub struct SourceMark {
    pub label: SharedString,
    pub icon: Option<SharedString>,
}

impl SourceMark {
    pub fn resolve(source: &str) -> Self {
        Self {
            label: SharedString::from(rox_library::cue::source_label(source)),
            icon: rox_services::plugins::icon(source),
        }
    }
}

pub fn source_cell(mark: Option<&SourceMark>) -> Div {
    let cell = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(4.))
        .overflow_hidden()
        .text_color(palette::text_muted());

    let Some(mark) = mark else {
        return cell;
    };

    cell.child(div().min_w_0().truncate().child(mark.label.clone()))
        .children(mark.icon.clone().map(|icon| {
            svg()
                .path(icon)
                .size(px(12.))
                .flex_none()
                .text_color(palette::text_muted())
        }))
}

pub fn fmt_plays(plays: u32) -> String {
    match plays {
        0 => String::new(),
        n => rox_i18n::t!("status-count-plays", count = u64::from(n)).to_string(),
    }
}

pub fn cover_thumb<P: 'static>(
    state: &AppState,
    path: Option<&std::path::Path>,
    shown: bool,
    cx: &mut Context<P>,
) -> Option<Thumb> {
    let path = shown.then_some(path).flatten()?;
    Some(state.thumbs.update(cx, |thumbs, cx| thumbs.get(path, cx)))
}

pub struct AlbumGroup {
    pub album: String,
    pub artist: String,
    pub year: u16,
    pub genre: String,
    pub quality: String,
    pub tracks: u32,
    pub total_ms: u64,
    pub first_track_id: i64,
    pub art: Option<Option<PathBuf>>,
}

impl AlbumGroup {
    /// A run with no album tag keeps the placeholder over whichever loose track's art comes back
    /// first, but a lone track has no one to misrepresent.
    pub fn wears_art(&self) -> bool {
        self.tracks == 1 || !self.album.is_empty()
    }
}

pub struct GroupTrack<'a> {
    pub album: &'a str,
    pub album_artist: &'a str,
    pub artist: &'a str,
    pub year: u16,
    pub genre: &'a str,
    pub codec: &'a str,
    pub bitrate_kbps: u16,
    pub sample_rate_hz: u32,
    pub bit_depth: u8,
    pub duration_ms: u32,
    pub track_id: i64,
}

pub fn album_group(run: &[GroupTrack]) -> AlbumGroup {
    let first = &run[0];
    let mut codec: Option<&str> = Some(first.codec);
    let (mut bit_depth, mut sample_rate_hz) = (first.bit_depth, first.sample_rate_hz);
    let (mut min_kbps, mut max_kbps, mut total_ms) = (0u16, 0u16, 0u64);
    for t in run {
        if codec != Some(t.codec) {
            codec = None;
        }
        if bit_depth != t.bit_depth {
            bit_depth = 0;
        }
        if sample_rate_hz != t.sample_rate_hz {
            sample_rate_hz = 0;
        }
        if t.bitrate_kbps > 0 {
            min_kbps = if min_kbps == 0 {
                t.bitrate_kbps
            } else {
                min_kbps.min(t.bitrate_kbps)
            };
            max_kbps = max_kbps.max(t.bitrate_kbps);
        }
        total_ms += t.duration_ms as u64;
    }
    let artist = if first.album_artist.is_empty() {
        first.artist
    } else {
        first.album_artist
    };
    AlbumGroup {
        album: first.album.to_string(),
        artist: artist.to_string(),
        year: first.year,
        genre: first.genre.to_string(),
        quality: group_head::quality(
            codec.filter(|c| !c.is_empty()),
            min_kbps,
            max_kbps,
            bit_depth,
            sample_rate_hz,
        ),
        tracks: run.len() as u32,
        total_ms,
        first_track_id: first.track_id,
        art: None,
    }
}

pub fn stock_head_look() -> group_head::HeadLook {
    group_head::HeadLook {
        tile_side: palette::scaled_px(ROW_HEIGHT_STOCK * 2.),
        show_art: true,
        show_year: true,
        show_details: true,
        line_px: palette::scaled_px(ROW_HEIGHT_STOCK),
        art_side: group_head::ArtSide::Left,
        art_margin: px(0.),
        art_rounding: 0.,
        font_scale: 1.,
        album_leads: false,
    }
}

fn head_of(g: &AlbumGroup) -> group_head::GroupHead {
    group_head::GroupHead {
        name: SharedString::from(g.artist.clone()),
        name_reading: SharedString::default(),
        album: SharedString::from(g.album.clone()),
        album_reading: SharedString::default(),
        year: g.year,
        genre: SharedString::from(g.genre.clone()),
        quality: SharedString::from(g.quality.clone()),
        tracks: g.tracks,
        total_ms: g.total_ms,
        tiled: true,
        thumb: None,
    }
}

fn tile<P: 'static>(
    group: &mut AlbumGroup,
    state: &AppState,
    look: &group_head::HeadLook,
    bottom: bool,
    cx: &mut Context<P>,
) -> AnyElement {
    let path = match group.art.clone() {
        Some(path) => path,
        None => {
            let path = group
                .wears_art()
                .then(|| {
                    state
                        .library
                        .read(cx)
                        .paths_for(&[group.first_track_id])
                        .ok()
                })
                .flatten()
                .and_then(|mut paths| paths.pop());
            group.art = Some(path.clone());
            path
        }
    };
    let thumb = match path {
        Some(path) => state.thumbs.update(cx, |thumbs, cx| thumbs.get(&path, cx)),
        None => Thumb::Missing,
    };

    let lift = if bottom { look.line_px } else { px(0.) };
    group_head::tile(
        thumb,
        look.tile_side,
        look.art_rounding,
        lift,
        look.art_side,
        look.art_margin,
    )
}

pub struct HeadSlot<'a> {
    pub pieces: &'a [HeadPiece],
    pub look: &'a group_head::HeadLook,
    pub row_px: Pixels,
    pub content_top: Pixels,
    pub flush: bool,
}

impl<'a> HeadSlot<'a> {
    pub fn stock(pieces: &'a [HeadPiece], look: &'a group_head::HeadLook) -> Self {
        HeadSlot {
            pieces,
            look,
            row_px: palette::scaled_px(ROW_HEIGHT_STOCK),
            content_top: px(0.),
            flush: false,
        }
    }

    fn strip(&self, content: Div) -> Div {
        div()
            .absolute()
            .left_0()
            .right_0()
            .top(self.content_top)
            .h(self.look.line_px)
            .when(!self.flush, |d| d.bg(palette::bg_elevated()))
            .child(content)
    }
}

pub fn album_name_row<P: 'static>(
    ix: usize,
    group: &mut AlbumGroup,
    headers: Headers,
    slot: &HeadSlot,
    state: &AppState,
    cx: &mut Context<P>,
) -> Stateful<Div> {
    let expanded = headers == Headers::Expanded;
    let tile = (expanded && slot.look.show_art).then(|| tile(group, state, slot.look, false, cx));
    let head = head_of(group);
    div()
        .id(("album-head", ix))
        .relative()
        .w_full()
        .h(slot.row_px)
        .child(
            slot.strip(group_head::line_content(
                slot.pieces,
                &head,
                slot.look,
                expanded,
            ))
            .when_some(tile, |d, tile| d.child(tile)),
        )
}

pub fn album_meta_row<P: 'static>(
    ix: usize,
    group: &mut AlbumGroup,
    slot: &HeadSlot,
    state: &AppState,
    cx: &mut Context<P>,
) -> Stateful<Div> {
    let tile = slot
        .look
        .show_art
        .then(|| tile(group, state, slot.look, true, cx));
    let head = head_of(group);
    div()
        .id(("album-meta", ix))
        .relative()
        .w_full()
        .h(slot.row_px)
        .child(
            slot.strip(group_head::line_content(
                slot.pieces,
                &head,
                slot.look,
                true,
            ))
            .when_some(tile, |d, tile| d.child(tile)),
        )
}

pub fn stock_name_pieces(headers: Headers) -> Vec<HeadPiece> {
    if headers == Headers::Expanded {
        group_head::stock_name_line()
    } else {
        group_head::stock_compact()
    }
}

pub trait ColumnHost: 'static + Sized {
    fn column_shown(&self, key: &str) -> bool;
    fn set_column(&mut self, key: &'static str, on: bool, cx: &mut Context<Self>);
}

pub trait HeadingHost: 'static + Sized {
    fn headers(&self) -> Headers;
    fn set_headers(&mut self, headers: Headers, cx: &mut Context<Self>);
}

pub fn checklist<P: ColumnHost>(columns: &[Column], panel: &P, cx: &mut Context<P>) -> Div {
    let mut list = div().flex().flex_col().gap(tokens::SPACE_XS);
    for col in columns {
        let key = col.key;
        let on = panel.column_shown(key);
        list = list.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_SM)
                .py(px(1.))
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this: &mut P, _, _, cx| {
                        let on = this.column_shown(key);
                        this.set_column(key, !on, cx);
                    }),
                )
                .child(settings_ui::checkbox(on))
                .child(
                    div()
                        .text_color(if on {
                            palette::text()
                        } else {
                            palette::text_muted()
                        })
                        .child(col.label.clone()),
                ),
        );
    }
    list
}

pub fn columns_submenu<P: ColumnHost>(
    columns: Vec<Column>,
    window: &mut Window,
    cx: &mut Context<P>,
) -> Entity<PopupMenu> {
    let panel = cx.entity();
    PopupMenu::build(window, cx, move |mut submenu, _, cx| {
        panel::follow_panel(&panel, cx);
        for col in &columns {
            let key = col.key;
            submenu = submenu.item(panel::check_row(
                col.label.clone(),
                None,
                move |this: &P| this.column_shown(key),
                move |this, cx| {
                    let on = this.column_shown(key);
                    this.set_column(key, !on, cx);
                },
                &panel,
            ));
        }
        submenu
    })
}

pub fn headings_submenu<P: HeadingHost>(
    window: &mut Window,
    cx: &mut Context<P>,
) -> Entity<PopupMenu> {
    let panel = cx.entity();
    PopupMenu::build(window, cx, move |submenu, _, cx| {
        panel::follow_panel(&panel, cx);
        let mut submenu = submenu.check_side(Side::Right);
        for (headers, name) in [
            (Headers::Off, rox_i18n::t!("headers-off")),
            (Headers::Compact, rox_i18n::t!("headers-compact")),
            (Headers::Expanded, rox_i18n::t!("headers-expanded")),
        ] {
            submenu = submenu.item(panel::check_row(
                name,
                None,
                move |this: &P| this.headers() == headers,
                move |this, cx| this.set_headers(headers, cx),
                &panel,
            ));
        }
        submenu
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(album: &'static str, track_id: i64) -> GroupTrack<'static> {
        GroupTrack {
            album,
            album_artist: "",
            artist: "Artist",
            year: 0,
            genre: "",
            codec: "",
            bitrate_kbps: 0,
            sample_rate_hz: 0,
            bit_depth: 0,
            duration_ms: 0,
            track_id,
        }
    }

    #[test]
    fn only_a_run_of_loose_tracks_keeps_the_placeholder() {
        assert!(album_group(&[track("Album", 1), track("Album", 2)]).wears_art());
        assert!(album_group(&[track("", 1)]).wears_art());
        assert!(!album_group(&[track("", 1), track("", 2)]).wears_art());
    }
}
