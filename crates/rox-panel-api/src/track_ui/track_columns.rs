use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    AnyElement, Context, Div, Entity, MouseButton, ObjectFit, Pixels, SharedString, Stateful,
    Window, div, img, prelude::*, px, svg,
};
use gpui_component::Side;
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use gpui_component::tooltip::Tooltip;
use rox_core::fmt::fmt_ms;
use rox_library::cue::Origin;
use rox_library::text_tags::TextTag;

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
    pub group: ColumnGroup,
}

/// Where a column sits in the grouped column choosers. Every list a person picks columns from
/// shows these in this order, each holding its columns in the list's own order.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ColumnGroup {
    Basics,
    SortNames,
    Release,
    Classical,
    Credits,
    File,
    Stats,
    Online,
    /// The tags rox keeps no field for.
    Custom,
}

impl ColumnGroup {
    pub const ALL: [Self; 9] = [
        Self::Basics,
        Self::SortNames,
        Self::Release,
        Self::Classical,
        Self::Credits,
        Self::File,
        Self::Stats,
        Self::Online,
        Self::Custom,
    ];

    pub fn label(self) -> SharedString {
        match self {
            Self::Basics => rox_i18n::t!("column-group-basics"),

            Self::SortNames => rox_i18n::t!("column-group-sort-names"),

            Self::Release => rox_i18n::t!("column-group-release"),

            Self::Classical => rox_i18n::t!("column-group-classical"),

            Self::Credits => rox_i18n::t!("column-group-credits"),

            Self::File => rox_i18n::t!("column-group-file"),

            Self::Stats => rox_i18n::t!("column-group-stats"),

            Self::Online => rox_i18n::t!("column-group-online"),

            Self::Custom => rox_i18n::t!("column-group-custom"),
        }
    }

    /// The group of a text tag's column, wherever it's offered. Exhaustive, so a tag that
    /// becomes shown already has its place.
    pub fn of_text(tag: TextTag) -> Self {
        match tag {
            TextTag::ReleaseType
            | TextTag::ReleaseStatus
            | TextTag::Label
            | TextTag::Media
            | TextTag::ReleaseCountry
            | TextTag::CatalogNumber
            | TextTag::Barcode
            | TextTag::Asin
            | TextTag::DiscSubtitle
            | TextTag::Grouping => Self::Release,

            TextTag::Work | TextTag::Movement | TextTag::Conductor => Self::Classical,

            TextTag::Lyricist | TextTag::Arranger | TextTag::Remixer => Self::Credits,

            TextTag::ComposerSort => Self::SortNames,

            TextTag::ReleaseId
            | TextTag::ReleaseGroupId
            | TextTag::ArtistId
            | TextTag::AlbumArtistId
            | TextTag::DiscId => Self::Online,
        }
    }
}

/// `items` split by group, in `ColumnGroup::ALL`'s order, each keeping the items' own order.
/// A group with nothing in it is left out.
pub fn grouped<T>(
    items: impl IntoIterator<Item = T>,
    group: impl Fn(&T) -> ColumnGroup,
) -> Vec<(ColumnGroup, Vec<T>)> {
    let mut sorted: Vec<(ColumnGroup, Vec<T>)> =
        ColumnGroup::ALL.iter().map(|&g| (g, Vec::new())).collect();
    for item in items {
        let at = group(&item);
        if let Some((_, list)) = sorted.iter_mut().find(|(g, _)| *g == at) {
            list.push(item);
        }
    }

    sorted.retain(|(_, list)| !list.is_empty());
    sorted
}

pub type Toggle<P> = Rc<dyn Fn(&mut P, &mut Context<P>)>;

/// One column a grouped menu offers: its name, whether it's on, and what flipping it does.
pub struct Choice<P> {
    pub label: SharedString,
    pub group: ColumnGroup,
    pub is_on: Rc<dyn Fn(&P) -> bool>,
    pub toggle: Toggle<P>,
}

/// Adds one submenu per group to `menu`, each holding its columns as live check rows.
pub fn group_submenus<P: 'static>(
    mut menu: PopupMenu,
    choices: Vec<Choice<P>>,
    panel: &Entity<P>,
    window: &mut Window,
    cx: &mut gpui::App,
) -> PopupMenu {
    for (group, choices) in grouped(choices, |choice| choice.group) {
        let panel = panel.clone();
        let choices = Rc::new(choices);
        let submenu = PopupMenu::build(window, cx, move |mut submenu, _, cx| {
            panel::follow_panel(&panel, cx);
            // A library can have more of these than a window is tall.
            submenu = submenu.scrollable(group == ColumnGroup::Custom);
            for choice in choices.iter() {
                let (is_on, toggle) = (choice.is_on.clone(), choice.toggle.clone());
                submenu = submenu.item(panel::check_row(
                    choice.label.clone(),
                    None,
                    move |this: &P| is_on(this),
                    move |this, cx| toggle(this, cx),
                    &panel,
                ));
            }
            submenu
        });
        menu = menu.item(PopupMenuItem::submenu(group.label(), submenu));
    }
    menu
}

/// The checks `columns` offer as group submenus, for a panel that hosts its columns by key.
pub fn column_choices<P: ColumnHost>(columns: &[Column]) -> Vec<Choice<P>> {
    columns
        .iter()
        .map(|col| {
            let key = col.key;
            Choice {
                label: col.label.clone(),
                group: col.group,
                is_on: Rc::new(move |this: &P| this.column_shown(key)),
                toggle: Rc::new(move |this: &mut P, cx: &mut Context<P>| {
                    let on = this.column_shown(key);
                    this.set_column(key, !on, cx);
                }),
            }
        })
        .collect()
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
    /// What stands for the source where only an icon fits. None for local files.
    pub glyph: Option<SharedString>,
}

impl SourceMark {
    pub fn resolve(source: &str) -> Self {
        let icon = rox_services::plugins::icon(source);
        let glyph = match Origin::of(source) {
            Origin::Local | Origin::Unknown => None,

            Origin::Radio => Some(icons::RADIO.into()),

            Origin::Subsonic => Some(icons::DATABASE.into()),

            Origin::Plugin => Some(icon.clone().unwrap_or_else(|| icons::PLUG.into())),
        };

        Self {
            label: SharedString::from(rox_library::cue::source_label(source)),
            icon,
            glyph,
        }
    }

    /// The glyph at `size`, naming the source in its tooltip. The element around it needs an id
    /// of its own.
    pub fn badge(&self, size: Pixels) -> Option<Stateful<Div>> {
        let glyph = self.glyph.clone()?;
        let label = self.label.clone();

        Some(
            div()
                .id("source-mark")
                .flex_none()
                .tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx))
                .child(
                    svg()
                        .path(glyph)
                        .size(size)
                        .text_color(palette::text_muted()),
                ),
        )
    }
}

/// A title with its source's icon after it. The title gives up its room first.
pub fn title_with_source(title: Div, mark: Option<&SourceMark>) -> Div {
    let Some(badge) = mark.and_then(|mark| mark.badge(palette::scaled_px(13.))) else {
        return title;
    };

    div()
        .min_w_0()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_XS)
        .child(title.flex_initial().min_w_0())
        .child(badge)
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
    let entries = columns.iter().map(|col| {
        let key = col.key;
        let on = panel.column_shown(key);
        let toggle = cx.listener(move |this: &mut P, _: &gpui::MouseDownEvent, _, cx| {
            let on = this.column_shown(key);
            this.set_column(key, !on, cx);
        });
        (col.group, (check_line(col.label.clone(), on, toggle), on))
    });

    grouped_checklist(entries)
}

/// One settings check line: a box and its label, muted while off.
pub fn check_line(
    label: SharedString,
    on: bool,
    toggle: impl Fn(&gpui::MouseDownEvent, &mut Window, &mut gpui::App) + 'static,
) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_SM)
        .py(px(1.))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, toggle)
        .child(settings_ui::checkbox(on))
        .child(
            div()
                .text_color(if on {
                    palette::text()
                } else {
                    palette::text_muted()
                })
                .child(label),
        )
}

/// Check lines under a heading per group, the heading counting the group's lines that are on.
pub fn grouped_checklist(entries: impl IntoIterator<Item = (ColumnGroup, (Div, bool))>) -> Div {
    let mut list = div().flex().flex_col().gap(tokens::SPACE_SM);
    for (group, lines) in grouped(entries, |(group, _)| *group) {
        let on = lines.iter().filter(|(_, (_, on))| *on).count();
        let total = lines.len();
        let lines: Vec<Div> = lines.into_iter().map(|(_, (line, _))| line).collect();

        list = list.child(check_section(group, on, total, lines));
    }
    list
}

/// One group of a checklist: its heading, counting `on` of the group's `total`, over `lines`
/// in two columns. The lines can be fewer than the total, for a list that shows a group's
/// remaining choices.
pub fn check_section(group: ColumnGroup, on: usize, total: usize, lines: Vec<Div>) -> Div {
    let heading = rox_i18n::t!(
        "column-group-count",
        group = group.label().to_string(),
        on = on as i64,
        total = total as i64
    );

    div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_XS)
        .child(
            div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(heading),
        )
        .child(two_columns(lines))
}

/// Narrower than this, a check line's label stops fitting beside its box.
const CHECK_COLUMN_MIN_W: f32 = 200.;

/// The lines split down a first column and then a second. Where two columns of
/// `CHECK_COLUMN_MIN_W` don't fit, the second wraps under the first, so the order reads the
/// same in one column.
fn two_columns(lines: Vec<Div>) -> Div {
    let (first, second) = split_columns(lines);
    let column = |lines: Vec<Div>| {
        div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_XS)
            .flex_1()
            .min_w(px(CHECK_COLUMN_MIN_W))
            .children(lines)
    };

    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .gap_x(tokens::SPACE_MD)
        .gap_y(tokens::SPACE_XS)
        .child(column(first))
        .when(!second.is_empty(), |d| d.child(column(second)))
}

/// The first column takes the odd one out.
fn split_columns<T>(mut items: Vec<T>) -> (Vec<T>, Vec<T>) {
    let second = items.split_off(items.len().div_ceil(2));
    (items, second)
}

/// A Columns submenu that opens one submenu per group.
pub fn columns_submenu<P: ColumnHost>(
    columns: Vec<Column>,
    window: &mut Window,
    cx: &mut Context<P>,
) -> Entity<PopupMenu> {
    let panel = cx.entity();
    PopupMenu::build(window, cx, move |submenu, window, cx| {
        group_submenus(submenu, column_choices(&columns), &panel, window, cx)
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

    #[test]
    fn every_source_but_local_files_has_a_glyph() {
        let glyph = |source: &str| SourceMark::resolve(source).glyph;

        assert_eq!(glyph(rox_library::cue::LOCAL), None);
        assert_eq!(glyph("subsonic:home"), Some(icons::DATABASE.into()));
        assert_eq!(
            glyph(rox_library::stations::SOURCE),
            Some(icons::RADIO.into())
        );

        let gone = SourceMark::resolve("plugin:not.installed");
        assert_eq!(gone.icon, None);
        assert_eq!(gone.glyph, Some(icons::PLUG.into()));
    }

    #[test]
    fn a_checklist_splits_down_the_first_column_then_the_second() {
        assert_eq!(
            super::split_columns(vec![1, 2, 3, 4, 5]),
            (vec![1, 2, 3], vec![4, 5])
        );
        assert_eq!(super::split_columns(vec![1, 2]), (vec![1], vec![2]));
        assert_eq!(super::split_columns(vec![1]), (vec![1], vec![]));
    }

    #[test]
    fn grouped_keeps_each_items_order_and_drops_empty_groups() {
        let items = [
            ("plays", ColumnGroup::Stats),
            ("title", ColumnGroup::Basics),
            ("codec", ColumnGroup::File),
            ("artist", ColumnGroup::Basics),
        ];
        let lines: Vec<(ColumnGroup, Vec<&str>)> = grouped(items, |(_, group)| *group)
            .into_iter()
            .map(|(group, items)| (group, items.into_iter().map(|(key, _)| key).collect()))
            .collect();

        assert_eq!(
            lines,
            [
                (ColumnGroup::Basics, vec!["title", "artist"]),
                (ColumnGroup::File, vec!["codec"]),
                (ColumnGroup::Stats, vec!["plays"]),
            ]
        );
    }

    #[test]
    fn the_shown_text_tags_split_across_release_classical_and_credits() {
        let groups: Vec<ColumnGroup> = TextTag::SHOWN.map(ColumnGroup::of_text).to_vec();
        assert_eq!(
            groups,
            [
                ColumnGroup::Release,
                ColumnGroup::Release,
                ColumnGroup::Release,
                ColumnGroup::Release,
                ColumnGroup::Classical,
                ColumnGroup::Release,
                ColumnGroup::Classical,
                ColumnGroup::Credits,
                ColumnGroup::Credits,
                ColumnGroup::Credits,
            ]
        );
    }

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
