use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use gpui::{
    App, Context, Div, DragMoveEvent, Entity, EntityId, EventEmitter, FocusHandle, Focusable,
    Image, ImageFormat, KeyDownEvent, MouseButton, MouseDownEvent, ObjectFit, Pixels, SharedString,
    Stateful, Subscription, Svg, WeakEntity, Window, div, img, prelude::*, px, svg,
};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{ContextMenuExt, PopupMenu, PopupMenuItem};
use gpui_component::{Icon, Side, Sizable, Size};
use rox_dock::{Panel, PanelEvent, TabPanel};
use rox_library::cue::{Origin, TrackKey};
use rox_library::listens::TrackSummary;
use rox_library::projection::{FilterField, RowView};
use rox_library::rating;
use rox_library::store::StoredTags;
use rox_library::text_tags::{SHOWN, TextTag};
use rox_library::writer::{self, Change, Field, UnknownValue};
use rox_net::providers::TrackQuery;
use rox_net::providers::lastfm::TrackStats;
use rox_net::providers::musicbrainz::ReleaseFacts;
use rox_panel_api::library_read::Latest;
use rox_panel_api::pin::Pin;
use rox_panel_api::spin::{HOLD_BACK, Spinner};
use rox_romanize::{Japanese, Reading};
use serde::{Deserialize, Serialize};
use std::rc::Rc;

use crate::assets::icons;
use crate::catalog::LibraryEvent;
use crate::design::{palette, tokens};
use crate::panel::{
    self, Align, AppState, PageBody, PanelChrome, PanelSettings, Query, ScrubState, Section,
    VAlign, align_rows, justify, justify_v, valign_rows,
};
use crate::panel_settings;
use crate::player::fmt_time;
use crate::query::shared_query;
use crate::selection::SelectionEvent;
use crate::settings::ui as settings_ui;
use crate::source::{ResolvedTrack, TrackSource};
use crate::track_ui::track_columns::{self, Column, ColumnGroup};

mod settings_pages;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MetadataConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    pub source: MetadataSource,
    pub align: Align,
    pub valign: VAlign,
    pub cover: bool,
    pub cover_opacity: f32,
    pub hide_empty: bool,
    pub display: MetadataDisplay,
    pub stripes: bool,
    pub row_borders: bool,
    pub fields: Vec<String>,
    /// The section of stored tags under the rows. Closed, it reads nothing.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub details_open: bool,
    /// The tag fields are inputs whenever the track's file can be written, with no pencil to
    /// press, and what's typed saves as its input loses focus.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub always_edit: bool,
    /// Where the label column's edge was dragged to. Unset, the column fits its labels.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label_width: Option<f32>,
}

impl Default for MetadataConfig {
    fn default() -> Self {
        MetadataConfig {
            chrome: PanelChrome::default(),
            source: MetadataSource::default(),
            align: Align::default(),
            valign: VAlign::default(),
            cover: true,
            cover_opacity: COVER_OPACITY_DEFAULT,
            hide_empty: true,
            display: MetadataDisplay::default(),
            stripes: true,
            row_borders: false,
            fields: track_columns::default_columns(&fields()),
            details_open: false,
            always_edit: false,
            label_width: None,
        }
    }
}

pub fn builtin_presets() -> Vec<(&'static str, MetadataConfig)> {
    let keys = |keys: &[&str]| keys.iter().map(|key| key.to_string()).collect();

    vec![
        (
            "metadata-preset-tagging",
            MetadataConfig {
                source: MetadataSource::Selected,
                display: MetadataDisplay::Table,
                valign: VAlign::Top,
                cover: false,
                hide_empty: false,
                row_borders: true,
                fields: keys(&[
                    "title_sort",
                    "artist_sort",
                    "album",
                    "album_sort",
                    "album_artist",
                    "album_artist_sort",
                    "disc",
                    "track",
                    "genre",
                    "year",
                    "original_date",
                    "bpm",
                    "cover",
                    "lyrics",
                    "missing",
                    "file",
                ]),
                ..MetadataConfig::default()
            },
        ),
        (
            "metadata-preset-technical",
            MetadataConfig {
                display: MetadataDisplay::Table,
                valign: VAlign::Top,
                cover: false,
                fields: keys(&[
                    "duration",
                    "codec",
                    "bitrate",
                    "sample_rate",
                    "bit_depth",
                    "gain_track",
                    "gain_album",
                    "size",
                    "file",
                    "folder",
                    "copies",
                ]),
                ..MetadataConfig::default()
            },
        ),
        (
            "metadata-preset-listening",
            MetadataConfig {
                cover_opacity: 45.,
                fields: keys(&[
                    "plays",
                    "rating",
                    "rank",
                    "recent_plays",
                    "last_played",
                    "first_played",
                    "lastfm_listeners",
                    "lastfm_plays",
                    "lastfm_user_plays",
                    "lastfm_loved",
                    "lastfm_tags",
                ]),
                ..MetadataConfig::default()
            },
        ),
        (
            "metadata-preset-minimal",
            MetadataConfig {
                align: Align::Center,
                cover_opacity: 60.,
                fields: keys(&["album", "year"]),
                ..MetadataConfig::default()
            },
        ),
        (
            "metadata-preset-overview",
            MetadataConfig {
                source: MetadataSource::Library,
                align: Align::Center,
                cover: false,
                ..MetadataConfig::default()
            },
        ),
    ]
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MetadataDisplay {
    #[default]
    Sheet,
    Table,
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MetadataSource {
    #[default]
    Playing,
    Selected,
    Library,
}

impl MetadataSource {
    fn track(self) -> Option<TrackSource> {
        match self {
            MetadataSource::Playing => Some(TrackSource::Playing),
            MetadataSource::Selected => Some(TrackSource::Selected),
            MetadataSource::Library => None,
        }
    }
}

const COVER_OPACITY_DEFAULT: f32 = 30.;

const COPY_TOLERANCE_MS: u32 = 1500;

const RECENT_WINDOW_SECS: i64 = 30 * 24 * 60 * 60;

const SIMILAR_SHOWN: usize = 3;

const SIMILAR_POOL: usize = 24;

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[derive(Clone, Default)]
struct Facts {
    size: u64,
    cover: Option<(Option<String>, (u32, u32))>,
    lyrics: Option<bool>,
    similar: Vec<(String, String)>,
}

/// The shown text tags follow the original date.
fn fields() -> Vec<Column> {
    let mut columns = named_columns();
    let at = columns
        .iter()
        .position(|col| col.key == "original_date")
        .map_or(columns.len(), |at| at + 1);
    let texts = TextTag::SHOWN.map(|tag| Column {
        key: tag.column(),
        label: rox_i18n::translate(&tag.label_key(), None),
        default_on: false,
        group: ColumnGroup::of_text(tag),
    });
    columns.splice(at..at, texts);
    columns
}

fn named_columns() -> Vec<Column> {
    vec![
        Column {
            key: "title_sort",
            label: rox_i18n::t!("metadata-field-title-sort"),
            default_on: true,
            group: ColumnGroup::SortNames,
        },
        Column {
            key: "artist_sort",
            label: rox_i18n::t!("metadata-field-artist-sort"),
            default_on: true,
            group: ColumnGroup::SortNames,
        },
        Column {
            key: "album",
            label: rox_i18n::t!("head-piece-album"),
            default_on: true,
            group: ColumnGroup::Basics,
        },
        Column {
            key: "album_sort",
            label: rox_i18n::t!("metadata-field-album-sort"),
            default_on: true,
            group: ColumnGroup::SortNames,
        },
        Column {
            key: "album_artist",
            label: rox_i18n::t!("filter-field-album-artist"),
            default_on: true,
            group: ColumnGroup::Basics,
        },
        Column {
            key: "album_artist_sort",
            label: rox_i18n::t!("metadata-field-album-artist-sort"),
            default_on: true,
            group: ColumnGroup::SortNames,
        },
        Column {
            key: "disc",
            label: rox_i18n::t!("metadata-field-disc"),
            default_on: true,
            group: ColumnGroup::Basics,
        },
        Column {
            key: "track",
            label: rox_i18n::t!("metadata-field-track"),
            default_on: true,
            group: ColumnGroup::Basics,
        },
        Column {
            key: "genre",
            label: rox_i18n::t!("head-piece-genre"),
            default_on: true,
            group: ColumnGroup::Basics,
        },
        Column {
            key: "composer",
            label: rox_i18n::t!("tags-field-composer"),
            default_on: false,
            group: ColumnGroup::Classical,
        },
        Column {
            key: "year",
            label: rox_i18n::t!("head-piece-year"),
            default_on: true,
            group: ColumnGroup::Basics,
        },
        Column {
            key: "original_date",
            label: rox_i18n::t!("tags-field-original-date"),
            default_on: false,
            group: ColumnGroup::Release,
        },
        Column {
            key: "comment",
            label: rox_i18n::t!("metadata-field-comment"),
            default_on: false,
            group: ColumnGroup::Basics,
        },
        Column {
            key: "duration",
            label: rox_i18n::t!("info-item-duration"),
            default_on: true,
            group: ColumnGroup::Basics,
        },
        Column {
            key: "bpm",
            label: rox_i18n::t!("columns-bpm"),
            default_on: true,
            group: ColumnGroup::Stats,
        },
        Column {
            key: "codec",
            label: rox_i18n::t!("metadata-field-codec"),
            default_on: true,
            group: ColumnGroup::File,
        },
        Column {
            key: "bitrate",
            label: rox_i18n::t!("metadata-field-bitrate"),
            default_on: true,
            group: ColumnGroup::File,
        },
        Column {
            key: "sample_rate",
            label: rox_i18n::t!("metadata-field-sample-rate"),
            default_on: false,
            group: ColumnGroup::File,
        },
        Column {
            key: "bit_depth",
            label: rox_i18n::t!("metadata-field-bit-depth"),
            default_on: false,
            group: ColumnGroup::File,
        },
        Column {
            key: "gain_track",
            label: rox_i18n::t!("metadata-field-gain-track"),
            default_on: false,
            group: ColumnGroup::File,
        },
        Column {
            key: "gain_album",
            label: rox_i18n::t!("metadata-field-gain-album"),
            default_on: false,
            group: ColumnGroup::File,
        },
        Column {
            key: "file",
            label: rox_i18n::t!("metadata-field-file"),
            default_on: false,
            group: ColumnGroup::File,
        },
        Column {
            key: "plays",
            label: rox_i18n::t!("status-item-plays"),
            default_on: false,
            group: ColumnGroup::Stats,
        },
        Column {
            key: "rating",
            label: rox_i18n::t!("info-item-rating"),
            default_on: false,
            group: ColumnGroup::Basics,
        },
        Column {
            key: "last_played",
            label: rox_i18n::t!("metadata-field-last-played"),
            default_on: false,
            group: ColumnGroup::Stats,
        },
        Column {
            key: "first_played",
            label: rox_i18n::t!("metadata-field-first-played"),
            default_on: false,
            group: ColumnGroup::Stats,
        },
        Column {
            key: "recent_plays",
            label: rox_i18n::t!("metadata-field-recent-plays"),
            default_on: false,
            group: ColumnGroup::Stats,
        },
        Column {
            key: "rank",
            label: rox_i18n::t!("metadata-field-rank"),
            default_on: false,
            group: ColumnGroup::Stats,
        },
        Column {
            key: "bookmarks",
            label: rox_i18n::t!("metadata-field-bookmarks"),
            default_on: false,
            group: ColumnGroup::Stats,
        },
        Column {
            key: "size",
            label: rox_i18n::t!("metadata-field-size"),
            default_on: false,
            group: ColumnGroup::File,
        },
        Column {
            key: "folder",
            label: rox_i18n::t!("metadata-field-folder"),
            default_on: false,
            group: ColumnGroup::File,
        },
        Column {
            key: "cover",
            label: rox_i18n::t!("metadata-field-cover"),
            default_on: false,
            group: ColumnGroup::Basics,
        },
        Column {
            key: "lyrics",
            label: rox_i18n::t!("metadata-field-lyrics"),
            default_on: false,
            group: ColumnGroup::Basics,
        },
        Column {
            key: "copies",
            label: rox_i18n::t!("metadata-field-copies"),
            default_on: false,
            group: ColumnGroup::Release,
        },
        Column {
            key: "linked",
            label: rox_i18n::t!("metadata-field-linked"),
            default_on: true,
            group: ColumnGroup::Release,
        },
        Column {
            key: "similar",
            label: rox_i18n::t!("metadata-field-similar"),
            default_on: false,
            group: ColumnGroup::Stats,
        },
        Column {
            key: "missing",
            label: rox_i18n::t!("metadata-field-missing"),
            default_on: false,
            group: ColumnGroup::File,
        },
        Column {
            key: "mb_label",
            label: rox_i18n::t!("metadata-field-mb-label"),
            default_on: false,
            group: ColumnGroup::Online,
        },
        Column {
            key: "mb_country",
            label: rox_i18n::t!("metadata-field-mb-country"),
            default_on: false,
            group: ColumnGroup::Online,
        },
        Column {
            key: "mb_date",
            label: rox_i18n::t!("metadata-field-mb-date"),
            default_on: false,
            group: ColumnGroup::Online,
        },
        Column {
            key: "mb_first_release",
            label: rox_i18n::t!("metadata-field-mb-first-release"),
            default_on: false,
            group: ColumnGroup::Online,
        },
        Column {
            key: "mb_isrc",
            label: rox_i18n::t!("metadata-field-mb-isrc"),
            default_on: false,
            group: ColumnGroup::Online,
        },
        Column {
            key: "lastfm_listeners",
            label: rox_i18n::t!("metadata-field-lastfm-listeners"),
            default_on: false,
            group: ColumnGroup::Online,
        },
        Column {
            key: "lastfm_plays",
            label: rox_i18n::t!("metadata-field-lastfm-plays"),
            default_on: false,
            group: ColumnGroup::Online,
        },
        Column {
            key: "lastfm_user_plays",
            label: rox_i18n::t!("metadata-field-lastfm-user-plays"),
            default_on: false,
            group: ColumnGroup::Online,
        },
        Column {
            key: "lastfm_loved",
            label: rox_i18n::t!("metadata-field-lastfm-loved"),
            default_on: false,
            group: ColumnGroup::Online,
        },
        Column {
            key: "lastfm_tags",
            label: rox_i18n::t!("metadata-field-lastfm-tags"),
            default_on: false,
            group: ColumnGroup::Online,
        },
        Column {
            key: "added",
            label: rox_i18n::t!("columns-scanned"),
            default_on: false,
            group: ColumnGroup::File,
        },
        Column {
            key: "modified",
            label: rox_i18n::t!("order-key-modified"),
            default_on: false,
            group: ColumnGroup::File,
        },
        Column {
            key: "intake",
            label: rox_i18n::t!("order-key-intake"),
            default_on: false,
            group: ColumnGroup::File,
        },
    ]
}

fn offered() -> Vec<Column> {
    let tempo = crate::settings::tempo_analysis();
    fields()
        .into_iter()
        .filter(|col| tempo || col.key != "bpm")
        .collect()
}

/// The stored tags a track has, as labelled rows in the details order.
fn stored_rows(tags: &StoredTags) -> Vec<(SharedString, String)> {
    let mut rows = Vec::new();
    for (tag, value) in &tags.texts {
        rows.push((rox_i18n::translate(&tag.label_key(), None), value.clone()));

        if *tag == TextTag::Movement && tags.movement_no > 0 {
            rows.push((
                rox_i18n::t!("tags-field-movement-number"),
                tags.movement_no.to_string(),
            ));
        }
    }

    let named_movement = tags.texts.iter().any(|(tag, _)| *tag == TextTag::Movement);
    if !named_movement && tags.movement_no > 0 {
        rows.push((
            rox_i18n::t!("tags-field-movement-number"),
            tags.movement_no.to_string(),
        ));
    }

    if let Some(compilation) = tags.compilation {
        let value = match compilation {
            true => rox_i18n::t!("metadata-details-yes"),
            false => rox_i18n::t!("metadata-details-no"),
        };
        rows.push((rox_i18n::t!("tags-field-compilation"), value.to_string()));
    }

    rows
}

fn fmt_gain(db: f32) -> String {
    let sign = if db.is_sign_negative() { "-" } else { "+" };
    let magnitude = rox_i18n::format::format_float(f64::from(db.abs()), 2);
    format!("{sign}{magnitude} dB")
}

#[derive(Clone, Copy)]
enum Search {
    Pick(FilterField),
    Term(&'static str),
}

/// Where a click on a value goes: into the workspace's filter, or to Search where nothing filters.
/// A genre goes to its page either way.
#[derive(Clone)]
struct Finds {
    state: AppState,
    /// Whether a click filters the workspace.
    filters: bool,
    /// The pages Search opens for the track's artist and album.
    page: Option<PageFinds>,
}

#[derive(Clone)]
struct PageFinds {
    state: AppState,
    /// The album artist and title of the album the tracks share.
    album: Option<(String, String)>,
}

impl PageFinds {
    fn pin(&self, search: Search, value: &str) -> Option<Pin> {
        match search {
            Search::Pick(FilterField::Artist | FilterField::AlbumArtist) => {
                Some(Pin::Artist(value.to_string()))
            }
            Search::Pick(FilterField::Album) => self
                .album
                .clone()
                .map(|(artist, title)| Pin::Album { artist, title }),
            _ => None,
        }
    }
}

impl Finds {
    fn of(state: &AppState, ids: &[i64], cx: &App) -> Finds {
        let filters = shared_query::filters(&state.query, cx);
        let library = state.library.read(cx);
        let held = !ids.is_empty() && ids.iter().all(|&id| library.in_library(id));
        let page = (!filters && held).then(|| PageFinds {
            state: state.clone(),
            album: library.shared_album(ids),
        });

        Finds {
            state: state.clone(),
            filters,
            page,
        }
    }

    /// Marks a value as clickable, by what the click does. It lights up with the value, in the
    /// hover group `group`.
    fn mark(&self, search: Search, group: SharedString) -> Svg {
        let icon = match (search, self.filters) {
            (Search::Pick(FilterField::Genre), _) | (_, false) => icons::SEARCH,
            (_, true) => icons::FUNNEL,
        };

        svg()
            .path(icon)
            .size(px(11.))
            .flex_none()
            .text_color(palette::text_faint())
            .group_hover(group, |d| d.text_color(palette::accent()))
    }

    fn page(&self, search: Search, value: &str) -> Option<(&AppState, Pin)> {
        let page = self.page.as_ref()?;
        Some((&page.state, page.pin(search, value)?))
    }

    fn find(&self, search: Search, value: &str, window: &mut Window, cx: &mut App) {
        if let Some((state, pin)) = self.page(search, value) {
            rox_panel_api::openers::show_page(state.clone(), pin, window, cx);
            return;
        }

        let query = &self.state.query;
        match search {
            Search::Pick(FilterField::Genre) => rox_panel_api::openers::show_genre(
                self.state.clone(),
                value.to_string(),
                window,
                cx,
            ),
            Search::Pick(field) => shared_query::find_pick(query, field, value, window, cx),
            Search::Term(field) => shared_query::find_term(query, field, value, window, cx),
        }
    }
}

/// What one track reads as for a field the library holds, where it has a value.
fn library_text(key: &str, d: &Details) -> Option<String> {
    match key {
        "album" => (!d.album.is_empty()).then(|| d.album.clone()),
        "title_sort" => (!d.title_sort.is_empty()).then(|| d.title_sort.clone()),
        "artist_sort" => (!d.artist_sort.is_empty()).then(|| d.artist_sort.clone()),
        "album_sort" => (!d.album_sort.is_empty()).then(|| d.album_sort.clone()),
        "album_artist_sort" => (!d.album_artist_sort.is_empty()
            && d.album_artist_sort != d.artist_sort)
            .then(|| d.album_artist_sort.clone()),
        "album_artist" => (!d.album_artist.is_empty() && d.album_artist != d.artist)
            .then(|| d.album_artist.clone()),
        "disc" => (d.disc_no > 0).then(|| d.disc_no.to_string()),

        "track" => (d.track_no > 0).then(|| {
            let track = rox_core::fmt::fmt_track_no(d.track_no).to_string();
            if d.album_tracks > 1 {
                rox_i18n::t!(
                    "metadata-track-of",
                    track = track,
                    total = d.album_tracks.to_string()
                )
                .to_string()
            } else {
                track
            }
        }),
        "last_played" => d.listens.map(|l| {
            format!(
                "{} ({})",
                rox_core::fmt::fmt_ago(now_secs() - l.last_played),
                rox_core::fmt::fmt_date(l.last_played)
            )
        }),
        "first_played" => d.listens.map(|l| rox_core::fmt::fmt_date(l.first_played)),
        "recent_plays" => d
            .listens
            .map(|l| rox_i18n::format::format_int(l.recent_plays as i64)),
        "rank" => d
            .rank
            .map(|rank| rox_i18n::t!("metadata-rank-value", rank = rank.to_string()).to_string()),
        "bookmarks" => (!d.bookmarks.is_empty()).then(|| d.bookmarks.join(", ")),
        "copies" => (!d.copies.is_empty()).then(|| {
            d.copies
                .iter()
                .map(|(codec, kbps)| {
                    if *kbps > 0 {
                        format!(
                            "{codec} {} kbps",
                            rox_i18n::format::format_int(i64::from(*kbps))
                        )
                    } else {
                        codec.clone()
                    }
                })
                .collect::<Vec<_>>()
                .join(", ")
        }),
        "linked" => (!d.linked.is_empty()).then(|| {
            d.linked
                .iter()
                .enumerate()
                .map(|(place, album)| match place {
                    0 => {
                        rox_i18n::t!("metadata-linked-original", album = album.clone()).to_string()
                    }
                    _ => album.clone(),
                })
                .collect::<Vec<_>>()
                .join(", ")
        }),
        "genre" => (!d.genre.is_empty()).then(|| d.genre.clone()),
        "composer" => (!d.composer.is_empty()).then(|| d.composer.clone()),
        key if let Some(tag) = TextTag::SHOWN.into_iter().find(|tag| tag.column() == key) => {
            let value = tag.slot().map_or("", |at| d.texts[at].as_str());
            (!value.is_empty()).then(|| value.to_string())
        }
        "year" => (d.year > 0).then(|| d.year.to_string()),
        "original_date" => {
            let date = d.original_date;

            (date.year > 0).then(|| track_columns::date_text(date.year, date.month, date.day))
        }
        "duration" => (d.duration_ms > 0).then(|| fmt_time(d.duration_ms as f64 / 1000.0)),
        "codec" => (!d.codec.is_empty()).then(|| d.codec.clone()),
        "bitrate" => (d.bitrate_kbps > 0).then(|| {
            format!(
                "{} kbps",
                rox_i18n::format::format_int(i64::from(d.bitrate_kbps))
            )
        }),
        "sample_rate" => (d.sample_rate_hz > 0).then(|| {
            format!(
                "{} {}",
                crate::group_head::khz(d.sample_rate_hz),
                rox_i18n::t!("unit-khz")
            )
        }),
        "bit_depth" => (d.bit_depth > 0).then(|| format!("{} bit", d.bit_depth)),

        "bpm" => d.bpm.map(|bpm| {
            let beats = rox_i18n::format::format_int(bpm.round() as i64);
            if d.bpm_measured {
                rox_i18n::t!("metadata-field-bpm-measured", bpm = beats).to_string()
            } else {
                beats
            }
        }),
        "gain_track" => d.track_gain_db.map(fmt_gain),
        "gain_album" => d.album_gain_db.map(fmt_gain),
        "added" => (d.added > 0).then(|| rox_core::fmt::fmt_date(d.added)),
        "modified" => (d.modified > 0).then(|| rox_core::fmt::fmt_date(d.modified)),
        "intake" => (d.intake > 0).then(|| rox_core::fmt::fmt_date(d.intake)),
        "plays" => (d.plays > 0).then(|| track_columns::fmt_plays(d.plays)),
        "rating" => (d.rating > 0).then(|| crate::rating_ui::fmt(d.rating).to_string()),
        _ => None,
    }
}

fn query_field(key: &str) -> Option<Search> {
    match key {
        "title" => Some(Search::Term("title")),
        "artist" => Some(Search::Pick(FilterField::Artist)),
        "album_artist" => Some(Search::Pick(FilterField::AlbumArtist)),
        "album" => Some(Search::Pick(FilterField::Album)),
        "genre" => Some(Search::Pick(FilterField::Genre)),
        "composer" => Some(Search::Term("composer")),
        "year" => Some(Search::Pick(FilterField::Year)),
        key => TextTag::SHOWN
            .into_iter()
            .find(|tag| tag.column() == key)
            .map(|tag| Search::Term(tag.query_name())),
    }
}

struct LibraryTotals {
    tracks: usize,
    albums: usize,
    artists: usize,
    genres: usize,
    total_ms: u64,
    plays: u64,
}

#[derive(Clone)]
#[cfg_attr(test, derive(Default))]
struct Details {
    title: String,
    artist: String,
    album_artist: String,
    album: String,
    title_sort: String,
    artist_sort: String,
    album_artist_sort: String,
    album_sort: String,
    genre: String,
    composer: String,
    year: u16,
    original_date: rox_library::year::Date,
    /// In `TextTag::SHOWN`'s order.
    texts: [String; SHOWN],
    disc_no: u16,
    track_no: u16,
    duration_ms: u32,
    codec: String,
    bitrate_kbps: u16,
    sample_rate_hz: u32,
    bit_depth: u8,
    plays: u32,
    rating: u8,
    bpm: Option<f32>,
    bpm_measured: bool,
    track_gain_db: Option<f32>,
    album_gain_db: Option<f32>,
    added: i64,
    modified: i64,
    intake: i64,
    track_id: i64,
    album_tracks: u16,
    rank: Option<usize>,
    copies: Vec<(String, u16)>,
    linked: Vec<String>,
    listens: Option<TrackSummary>,
    bookmarks: Vec<String>,
}

impl Details {
    /// What the library's own row holds for a track. The rest takes a look across the
    /// library or the listening history, and is left empty.
    fn of_row(track_id: i64, v: &RowView<'_>) -> Self {
        Details {
            track_id,
            album_tracks: 0,
            rank: None,
            copies: Vec::new(),
            linked: Vec::new(),
            listens: None,
            bookmarks: Vec::new(),
            title: v.title.to_owned(),
            artist: v.artist.to_owned(),
            album_artist: v.album_artist.to_owned(),
            album: v.album.to_owned(),
            title_sort: v.title_sort.to_owned(),
            artist_sort: v.artist_sort.to_owned(),
            album_artist_sort: v.album_artist_sort.to_owned(),
            album_sort: v.album_sort.to_owned(),
            genre: v.genre.to_owned(),
            composer: v.composer.to_owned(),
            year: v.year,
            original_date: v.original_date,
            texts: v.texts.map(str::to_owned),
            disc_no: v.disc_no,
            track_no: v.track_no,
            duration_ms: v.duration_ms,
            codec: v.codec.to_owned(),
            bitrate_kbps: v.bitrate_kbps,
            sample_rate_hz: v.sample_rate_hz,
            bit_depth: v.bit_depth,
            plays: v.plays,
            rating: v.rating,
            bpm: v.bpm,
            bpm_measured: matches!(v.bpm_source, rox_library::tempo::Source::Measured),
            track_gain_db: v.track_gain_db,
            album_gain_db: v.album_gain_db,
            added: v.added,
            modified: v.modified,
            intake: v.intake,
        }
    }
}

/// The tracks of a selection of several, read together.
struct Several {
    count: usize,
    /// Empty past `SHARED_TRACKS_MAX`, where the count is all there is to say.
    tracks: Vec<Details>,
}

/// A selection past this many tracks shows its count alone.
const SHARED_TRACKS_MAX: usize = 2000;

/// Fields that are one track's own or take a read per track. Several tracks read together
/// leave them out.
const ONE_TRACK_FIELDS: [&str; 15] = [
    "comment",
    "size",
    "folder",
    "file",
    "cover",
    "lyrics",
    "similar",
    "missing",
    "rank",
    "copies",
    "linked",
    "bookmarks",
    "last_played",
    "first_played",
    "recent_plays",
];

fn shared_field(key: &str) -> bool {
    let own = ONE_TRACK_FIELDS.contains(&key)
        || [TAG_PREFIX, "lastfm_", "mb_"]
            .iter()
            .any(|prefix| key.starts_with(prefix));

    !own
}

/// What `tracks` hold for a field between them: the value they all have, or the mark for
/// more than one.
fn shared_text(key: &str, tracks: &[Details]) -> Value {
    let filled = |text: &str| (!text.is_empty()).then(|| text.to_string());

    // One track's sheet hides an album artist that repeats the artist. Between tracks it's
    // the album artist itself that agrees or doesn't.
    let text = |d: &Details| match key {
        "title" => filled(&d.title),
        "artist" => filled(&d.artist),
        "album_artist" => filled(&d.album_artist),
        "album_artist_sort" => filled(&d.album_artist_sort),
        _ => library_text(key, d),
    };

    let mut texts = tracks.iter().map(text);
    let Some(first) = texts.next() else {
        return Value::Absent;
    };
    if texts.any(|other| other != first) {
        return Value::Mixed;
    }

    first.map_or(Value::Absent, Value::Text)
}

/// A custom tag's entry among the shown fields: this, then the tag's name.
const TAG_PREFIX: &str = "tag:";

/// A selection past this many tracks is the tag editor's to change.
const EDIT_TRACKS_MAX: usize = 200;

/// The tag a shown field writes, for the fields that can be typed into.
fn written_field(key: &str) -> Option<Field> {
    if let Some(name) = key.strip_prefix(TAG_PREFIX) {
        return Some(Field::Unknown(name.to_string()));
    }

    Some(match key {
        "title_sort" => Field::TitleSort,
        "artist_sort" => Field::ArtistSort,
        "album" => Field::Album,
        "album_sort" => Field::AlbumSort,
        "album_artist" => Field::AlbumArtist,
        "album_artist_sort" => Field::AlbumArtistSort,
        "disc" => Field::DiscNo,
        "track" => Field::TrackNo,
        "genre" => Field::Genre,
        "composer" => Field::Composer,
        "year" => Field::Year,
        "original_date" => Field::OriginalDate,
        "comment" => Field::Comment,
        "rating" => Field::Rating,
        "bpm" => Field::Tempo,
        key => Field::Text(TextTag::SHOWN.into_iter().find(|tag| tag.column() == key)?),
    })
}

/// A field that differs from track to track by its nature, so several tracks never share an
/// input for it.
fn of_one_track(field: &Field) -> bool {
    matches!(field, Field::Title | Field::TitleSort | Field::TrackNo)
}

/// Whether `name` would write a tag one of the panel's own fields already writes. A custom
/// tag by that name would shadow the field.
fn names_a_field(name: &str) -> bool {
    const OWNED: &[&str] = &[
        "title",
        "titlesort",
        "artist",
        "artistsort",
        "album",
        "albumsort",
        "albumartist",
        "albumartistsort",
        "genre",
        "composer",
        "date",
        "year",
        "originaldate",
        "originalyear",
        "track",
        "tracknumber",
        "disc",
        "discnumber",
        "comment",
        "rating",
        "lyrics",
    ];
    let letters: String = name
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect();

    OWNED.contains(&letters.as_str())
}

/// A row of the edit form before it has an input.
struct FormRow {
    field: Field,
    label: SharedString,
    /// Among the shown fields, or one of the two head rows. The rest are there for the
    /// romanize fill and stay out of sight until something fills them.
    listed: bool,
}

/// What the tracks a form edits have in common, for the rows that depend on it.
#[derive(Clone, Copy)]
struct FormFor {
    /// More than one track: the fields that belong to one track are left out.
    several: bool,
    /// Every track is a file of its own. A cue sheet has no line for a custom tag, a rating
    /// or a tempo.
    in_file: bool,
    /// Every track's format takes a tempo.
    tempo: bool,
}

impl FormFor {
    fn tracks(keys: &[TrackKey]) -> Self {
        FormFor {
            several: keys.len() > 1,
            in_file: keys.iter().all(|key| writer::writes_to_file(key.sub)),
            tempo: keys.iter().all(|key| writer::takes_tempo(&key.path)),
        }
    }

    fn takes(self, field: &Field) -> bool {
        match field {
            Field::Unknown(_) | Field::Rating => self.in_file,

            Field::Tempo => self.in_file && self.tempo,

            field => !(self.several && of_one_track(field)),
        }
    }
}

/// The form's rows for the shown fields: the title and artist, each shown field a tag backs in
/// the order shown, then the sort names not among them.
fn form_rows(shown: &[String], tracks: FormFor) -> Vec<FormRow> {
    let registry = fields();
    let label = |key: &str| match key.strip_prefix(TAG_PREFIX) {
        Some(name) => SharedString::from(name.to_string()),
        None => registry
            .iter()
            .find(|col| col.key == key)
            .map(|col| col.label.clone())
            .unwrap_or_default(),
    };

    let mut rows = vec![
        FormRow {
            field: Field::Title,
            label: rox_i18n::t!("info-item-title"),
            listed: true,
        },
        FormRow {
            field: Field::Artist,
            label: rox_i18n::t!("head-piece-artist"),
            listed: true,
        },
    ];
    for key in shown {
        let Some(field) = written_field(key) else {
            continue;
        };
        if rows.iter().any(|row| row.field == field) {
            continue;
        }

        rows.push(FormRow {
            field,
            label: label(key),
            listed: true,
        });
    }

    for (field, key) in [
        (Field::TitleSort, "title_sort"),
        (Field::ArtistSort, "artist_sort"),
        (Field::AlbumSort, "album_sort"),
        (Field::AlbumArtistSort, "album_artist_sort"),
    ] {
        if rows.iter().all(|row| row.field != field) {
            rows.push(FormRow {
                field,
                label: label(key),
                listed: false,
            });
        }
    }

    rows.retain(|row| tracks.takes(&row.field));
    rows
}

/// A track's tags as its file holds them.
#[derive(Clone, Default)]
struct Baseline {
    fields: Vec<(Field, String)>,
    /// The tags no field names, the text ones, keyed as the file spells them.
    extra: Vec<(String, String)>,
}

impl Baseline {
    fn read(key: &TrackKey) -> Result<Self, String> {
        let fields = writer::read_key(&key.path, key.sub)?;

        // A cue track's tags are its sheet's lines. The image's extra tags belong to every
        // track cut from it.
        let extra = match writer::writes_to_file(key.sub) {
            true => writer::read_unknown(&key.path).unwrap_or_default(),
            false => Vec::new(),
        };
        let extra: Vec<(String, String)> = extra
            .into_iter()
            .filter_map(|(key, value)| match value {
                UnknownValue::Text(text) => Some((key, text)),
                UnknownValue::Binary(_) => None,
            })
            .collect();

        // The writer takes a tempo as a field and files it under the format's own key, which
        // is where it reads back from.
        let mut fields = fields;
        let tempo = extra
            .iter()
            .find(|(key, _)| key == "TBPM" || key.eq_ignore_ascii_case("BPM"));
        if let Some((_, tempo)) = tempo {
            fields.push((Field::Tempo, tempo.clone()));
        }

        Ok(Baseline { fields, extra })
    }

    fn extra_at(&self, name: &str) -> Option<usize> {
        self.extra
            .iter()
            .position(|(key, _)| key.eq_ignore_ascii_case(name))
    }

    fn value(&self, field: &Field) -> &str {
        match field {
            Field::Unknown(name) => self
                .extra_at(name)
                .map_or("", |at| self.extra[at].1.as_str()),

            field => self
                .fields
                .iter()
                .find(|(f, _)| f == field)
                .map_or("", |(_, value)| value.as_str()),
        }
    }

    /// `field` as this file spells it. A custom tag keeps the case the file already has, so a
    /// format that tells `Mood` from `MOOD` doesn't end up with both.
    fn spelled(&self, field: &Field) -> Field {
        match field {
            Field::Unknown(name) => {
                let key = self.extra_at(name).map(|at| self.extra[at].0.clone());
                Field::Unknown(key.unwrap_or_else(|| name.clone()))
            }

            field => field.clone(),
        }
    }

    /// Takes on what a save wrote.
    fn apply(&mut self, changes: &[Change]) {
        for change in changes {
            let value = change.value.clone().unwrap_or_default();
            match &change.field {
                Field::Unknown(name) => match (self.extra_at(name), value.is_empty()) {
                    (Some(at), true) => {
                        self.extra.remove(at);
                    }

                    (Some(at), false) => self.extra[at].1 = value,

                    (None, true) => {}

                    (None, false) => self.extra.push((name.clone(), value)),
                },

                field => {
                    self.fields.retain(|(f, _)| f != field);
                    if !value.is_empty() {
                        self.fields.push((field.clone(), value));
                    }
                }
            }
        }
    }
}

/// What a form row holds against what it held when the tracks were read.
struct Typed {
    field: Field,
    value: String,
    loaded: String,
}

/// What to write to one track: each row whose value moved since the tracks were read, unless
/// the track already holds it. A row left alone writes nothing, which is how a row where the
/// tracks differ keeps each track's own value.
fn changes_for(typed: &[Typed], baseline: &Baseline) -> Vec<Change> {
    typed
        .iter()
        .filter(|row| row.value != row.loaded)
        .filter(|row| baseline.value(&row.field) != row.value)
        .map(|row| Change {
            field: baseline.spelled(&row.field),
            value: (!row.value.is_empty()).then(|| row.value.clone()),
        })
        .collect()
}

/// The value every track holds for `field`, or nothing and true where they differ.
fn shared_value(field: &Field, baselines: &[Baseline]) -> (String, bool) {
    let Some(first) = baselines.first() else {
        return (String::new(), false);
    };
    let value = first.value(field);

    match baselines
        .iter()
        .all(|baseline| baseline.value(field) == value)
    {
        true => (value.to_string(), false),
        false => (String::new(), true),
    }
}

#[derive(PartialEq, Debug)]
enum Fill {
    Leave,
    Value(String),
    NeedsDictionary,
}

fn sort_fill(
    base: &str,
    current: &str,
    stored: &str,
    reading: Reading,
    ja: Option<&Japanese>,
) -> Fill {
    if !current.trim().is_empty() {
        return Fill::Leave;
    }
    let read = rox_romanize::romanize_as(base, ja, reading);

    let readable = read.is_some() || rox_romanize::needs_dictionary(base, reading);
    if !readable {
        return Fill::Leave;
    }
    if !stored.trim().is_empty() {
        return Fill::Value(stored.to_string());
    }
    match read {
        Some(read) => Fill::Value(read),
        None if ja.is_none() => Fill::NeedsDictionary,
        None => Fill::Leave,
    }
}

fn sort_targets(details: Option<&Details>) -> [(Field, Field, String); 4] {
    let stored =
        |pick: fn(&Details) -> &str| details.map(|d| pick(d).to_string()).unwrap_or_default();
    [
        (Field::TitleSort, Field::Title, stored(|d| &d.title_sort)),
        (Field::ArtistSort, Field::Artist, stored(|d| &d.artist_sort)),
        (Field::AlbumSort, Field::Album, stored(|d| &d.album_sort)),
        (
            Field::AlbumArtistSort,
            Field::AlbumArtist,
            stored(|d| &d.album_artist_sort),
        ),
    ]
}

/// A row of the edit form: the tag it writes and the input its value is typed into.
struct Slot {
    field: Field,
    label: SharedString,
    listed: bool,
    input: Entity<InputState>,
    /// What the input held when the tracks were read or last saved: the value they share, or
    /// nothing where they differ.
    loaded: String,
    mixed: bool,
    _events: Subscription,
}

struct EditState {
    /// The tracks being edited. More than one shares each row.
    keys: Vec<TrackKey>,
    /// The shown fields the rows were built from.
    shown: Vec<String>,
    slots: Vec<Slot>,
    /// Each track's tags, in `keys` order. None until they're read.
    baselines: Option<Vec<Baseline>>,
    /// Opened with the pencil, and closed by its save. Otherwise the panel is always editing.
    manual: bool,
    error: Option<SharedString>,
    note: Option<SharedString>,
    romanize_on_open: bool,
    /// Pointed at its tracks and not read yet. The rows keep what they showed until the read
    /// lands, and whatever they hold then is replaced.
    fresh: bool,
    saving: bool,
    /// An input lost focus unsaved while a save ran.
    again: bool,
    /// Saved, and held open until the library shows what was written, so the rows it closes
    /// onto already have it.
    closing: bool,
}

impl EditState {
    /// Changes wait for the save button: the pencil's form, and any edit of several tracks.
    fn explicit(&self) -> bool {
        self.manual || self.keys.len() > 1
    }

    fn typed(&self, cx: &App) -> Vec<Typed> {
        self.slots
            .iter()
            .map(|slot| Typed {
                field: slot.field.clone(),
                value: slot.input.read(cx).value().to_string(),
                loaded: slot.loaded.clone(),
            })
            .collect()
    }

    fn dirty(&self, cx: &App) -> bool {
        self.baselines.is_some()
            && self
                .slots
                .iter()
                .any(|slot| slot.input.read(cx).value().as_ref() != slot.loaded.as_str())
    }

    fn slot_at(&self, field: &Field) -> Option<usize> {
        self.slots.iter().position(|slot| slot.field == *field)
    }

    /// Sets each row to what the tracks hold. A row typed into since it was last set keeps
    /// what was typed. `tempo` is what the empty BPM row of a file with no tempo tag shows.
    fn load(
        &mut self,
        baselines: &[Baseline],
        tempo: Option<SharedString>,
        window: &mut Window,
        cx: &mut App,
    ) {
        for slot in &mut self.slots {
            let (value, mixed) = shared_value(&slot.field, baselines);
            let untouched =
                self.fresh || slot.input.read(cx).value().as_ref() == slot.loaded.as_str();
            let placeholder = match (mixed, &slot.field) {
                (true, _) => rox_i18n::t!("tags-editor-multiple-values"),
                (false, Field::Tempo) => tempo.clone().unwrap_or_default(),
                (false, _) => SharedString::default(),
            };

            slot.input.update(cx, |input, cx| {
                input.set_placeholder(placeholder, window, cx);
                if untouched && input.value().as_ref() != value.as_str() {
                    input.set_value(value.clone(), window, cx);
                }
            });
            slot.loaded = value;
            slot.mixed = mixed;
        }
        self.fresh = false;
    }
}

pub struct MetadataPanel {
    state: AppState,
    config: MetadataConfig,
    edit: Option<EditState>,
    /// Counts edit reads, so one for tracks the form has left lands nowhere.
    edit_reads: u64,
    /// The library changed under the form: its tracks are read again once nothing is typed.
    edit_stale: bool,
    /// The selection's writable tracks, kept until the selection or the library moves.
    targets: Option<Vec<TrackKey>>,
    /// The selection read as several tracks, kept until it or the library changes.
    several: Option<Rc<Several>>,
    /// The shown track's file tags, for the rows the library keeps no column for.
    /// The shown track and when it came up, for holding back the marks of its reads.
    came_up: Option<(TrackKey, Instant)>,
    file_tags: Option<(TrackKey, Baseline)>,
    file_tags_pending: Option<TrackKey>,
    file_tags_generation: u64,
    file_tags_stale: bool,
    /// The input a custom tag is added with, on the settings page.
    custom_input: Option<(Entity<InputState>, Subscription)>,
    /// Why the last name typed for a custom tag wasn't added, until another is typed.
    custom_refused: Option<SharedString>,
    menu_field: Option<(SharedString, String)>,
    details: Option<(TrackKey, Option<Details>)>,
    totals: Option<LibraryTotals>,
    library_bytes: Option<u64>,
    library_bytes_pending: bool,
    library_bytes_generation: u64,
    stats: Option<(TrackKey, Option<TrackStats>)>,
    stats_pending: Option<TrackKey>,
    stats_generation: u64,
    stats_stale: bool,
    facts: Option<(TrackKey, Facts)>,
    facts_pending: Option<TrackKey>,
    facts_generation: u64,
    facts_stale: bool,
    release: Option<(TrackKey, Option<ReleaseFacts>)>,
    release_pending: Option<TrackKey>,
    release_generation: u64,
    release_stale: bool,
    stored: Option<(i64, Option<StoredTags>)>,
    /// The library changed since `stored` was read. It shows until the new read lands.
    stored_stale: bool,
    stored_reads: Latest<i64>,
    art: panel::TrackedImage,
    resolved: ResolvedTrack,
    source_label: Option<(String, SharedString)>,
    focus: FocusHandle,
    cover_scrub: ScrubState,
    value_edit: panel::ValueEdit,
    tab_panel: Option<WeakEntity<TabPanel>>,
    _player_changed: Subscription,
    _selection_changed: Subscription,
    _library_changed: Subscription,
    /// Retired on drop: gpui's asset cache never evicts on its own.
    _retire_on_drop: Subscription,
}

impl MetadataPanel {
    pub fn new(state: AppState, config: MetadataConfig, cx: &mut Context<Self>) -> Self {
        let _player_changed = crate::player::observe_view(&state.player, cx);
        let _selection_changed = cx.subscribe(
            &state.selection,
            |this: &mut Self, _, _: &SelectionEvent, cx| {
                this.resolved.invalidate();
                this.targets = None;
                this.several = None;
                cx.notify();
            },
        );

        let _library_changed = cx.subscribe(
            &state.library,
            |this: &mut Self, _, event: &LibraryEvent, cx| {
                if matches!(
                    event,
                    LibraryEvent::Rated
                        | LibraryEvent::Played
                        | LibraryEvent::BookmarksChanged
                        | LibraryEvent::PlaysReloaded
                        | LibraryEvent::LinksChanged
                ) {
                    this.details = None;
                    this.several = None;
                    this.totals = None;
                    cx.notify();
                    return;
                }
                if !matches!(event, LibraryEvent::Updated) {
                    return;
                }
                this.resolved.invalidate();
                this.targets = None;
                this.several = None;
                this.details = None;
                this.stored_stale = true;
                this.file_tags_stale = true;
                this.file_tags_pending = None;
                this.edit_stale = true;
                this.totals = None;

                if this.edit.as_ref().is_some_and(|edit| edit.closing) {
                    this.close_edit(cx);
                }
                this.library_bytes = None;
                this.library_bytes_generation += 1;
                this.mark_lookups_stale();
                this.art.refresh();
                cx.notify();
            },
        );
        let _retire_on_drop = cx.on_release(|this, cx| this.art.invalidate(cx));
        MetadataPanel {
            state,
            config,
            edit: None,
            edit_reads: 0,
            edit_stale: false,
            targets: None,
            several: None,
            came_up: None,
            file_tags: None,
            file_tags_pending: None,
            file_tags_generation: 0,
            file_tags_stale: false,
            custom_input: None,
            custom_refused: None,
            menu_field: None,
            details: None,
            totals: None,
            library_bytes: None,
            library_bytes_pending: false,
            library_bytes_generation: 0,
            stats: None,
            stats_pending: None,
            stats_generation: 0,
            stats_stale: false,
            facts: None,
            facts_pending: None,
            facts_generation: 0,
            facts_stale: false,
            release: None,
            release_pending: None,
            release_generation: 0,
            release_stale: false,
            stored: None,
            stored_stale: false,
            stored_reads: Latest::default(),
            art: panel::TrackedImage::default(),
            resolved: ResolvedTrack::default(),
            source_label: None,
            focus: cx.focus_handle().tab_stop(true),
            cover_scrub: ScrubState::default(),
            value_edit: panel::ValueEdit::default(),
            tab_panel: None,
            _player_changed,
            _selection_changed,
            _library_changed,
            _retire_on_drop,
        }
    }

    /// Reads the stored tags of `track_id` unless they're in hand. While a read runs, a newer
    /// ask only waits, so a run of selections reads the first and the last.
    fn ensure_stored(&mut self, track_id: i64, cx: &mut Context<Self>) {
        let held = self.stored.as_ref().is_some_and(|(id, _)| *id == track_id);
        if held && !self.stored_stale {
            self.stored_reads.drop_next();
            return;
        }

        if let Some(id) = self.stored_reads.ask(track_id) {
            self.read_stored(id, cx);
        }
    }

    fn read_stored(&mut self, track_id: i64, cx: &mut Context<Self>) {
        let read = rox_services::library_io::read(&self.state.library, cx, move |conn| {
            rox_library::store::stored_tags(conn, track_id)
        });

        // Still opening: let go, and the Updated its landing brings asks again.
        let Some(read) = read else {
            self.stored_reads.finish();
            return;
        };

        cx.spawn(async move |this, cx| {
            let read = read.await;
            this.update(cx, |this, cx| {
                match read {
                    Ok(tags) => {
                        this.stored = Some((track_id, tags));
                        this.stored_stale = false;
                    }

                    Err(e) => log::warn!("metadata: reading stored tags failed: {e}"),
                }

                let (_, next) = this.stored_reads.finish();
                if let Some(next) = next {
                    this.read_stored(next, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn toggle_details(&mut self, cx: &mut Context<Self>) {
        self.config.details_open = !self.config.details_open;
        if !self.config.details_open {
            self.stored_reads.drop_next();
        }
        cx.notify();
    }

    /// The stored tags under the rows: a heading that opens and closes it, then one row per tag
    /// with a value. Each row copies like any other.
    /// `sheet_w` is the label column of the rows above, which these rows line up with unless
    /// one of their own names is longer.
    fn stored_section(
        &mut self,
        track_id: Option<i64>,
        (table, sheet_w, settling): (bool, Pixels, bool),
        weak: &WeakEntity<Self>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let open = self.config.details_open;
        let heading = div()
            .id("metadata-details-head")
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .when(table, |d| d.px(tokens::SPACE_MD))
            .py(px(3.))
            .cursor_pointer()
            .text_color(palette::text_muted())
            .hover(|d| d.text_color(palette::text()))
            .on_click(cx.listener(|this, _, _, cx| this.toggle_details(cx)))
            .child(
                svg()
                    .path(if open {
                        icons::CHEVRON_DOWN
                    } else {
                        icons::CHEVRON_RIGHT
                    })
                    .size(px(12.))
                    .text_color(palette::text_muted()),
            )
            .child(rox_i18n::t!("metadata-details"));

        let section = div().flex().flex_col().mt(tokens::SPACE_SM).child(heading);
        if !open {
            return section;
        }

        let note = |text: SharedString| {
            div()
                .when(table, |d| d.px(tokens::SPACE_MD))
                .py(px(3.))
                .text_color(palette::text_faint())
                .child(text)
        };

        let Some(track_id) = track_id else {
            return section.child(note(rox_i18n::t!("metadata-details-none")));
        };

        // The last track's rows stay up while this one settles, where a spinner in their
        // place would fold the section and open it again on every track.
        self.ensure_stored(track_id, cx);
        let tags = match &self.stored {
            Some((id, Some(tags))) if *id == track_id || settling => tags.clone(),

            Some((id, None)) if *id == track_id || settling => StoredTags::default(),

            _ if settling => return section,

            _ => {
                return section.child(
                    div()
                        .when(table, |d| d.px(tokens::SPACE_MD))
                        .py(px(3.))
                        .child(Spinner::new().with_size(Size::Small)),
                );
            }
        };

        let rows = stored_rows(&tags);
        if rows.is_empty() {
            return section.child(note(rox_i18n::t!("metadata-details-none")));
        }

        let (stripes, borders) = (self.config.stripes, self.config.row_borders);
        let labels = rows.iter().map(|(label, _)| label);
        let mut col = self.label_col(labels, "metadata-stored-grip", window, cx);
        col.w = col.w.max(sheet_w);
        section.children(rows.into_iter().enumerate().map(|(ix, (label, value))| {
            let cell = div().min_w_0().truncate().child(value.clone());
            let row = match table {
                true => table_row(ix, (label.clone(), &col), cell, stripes, borders),
                false => field(ix, label.clone(), &col, cell),
            };
            copy_target(row, label, value, weak)
        }))
    }

    fn mark_lookups_stale(&mut self) {
        self.stats_stale = true;
        self.stats_pending = None;
        self.facts_stale = true;
        self.facts_pending = None;
        self.release_stale = true;
        self.release_pending = None;
    }

    fn resolved_track(&mut self, cx: &App) -> Option<TrackKey> {
        let source = self.config.source.track()?;
        self.resolved.get(source, &self.state, cx)
    }

    fn editable_track(&mut self, cx: &App) -> Option<TrackKey> {
        self.resolved_track(cx).filter(TrackKey::is_local)
    }

    /// The tempo rox measured for the form's one track, worded as the read-only row words it.
    /// It lives in the library, so the file's own BPM row is empty beside it.
    fn measured_tempo(&mut self, cx: &App) -> Option<SharedString> {
        let [key] = self.edit.as_ref()?.keys.as_slice() else {
            return None;
        };
        let key = key.clone();

        let details = self.details_for(&key, cx)?;
        let bpm = details.bpm.filter(|_| details.bpm_measured)?;
        let beats = rox_i18n::format::format_int(bpm.round() as i64);

        Some(rox_i18n::t!("metadata-field-bpm-measured", bpm = beats))
    }

    /// Whether `key` only just came up: inside the hold-back from when it did. A read that
    /// lands in that time shows no mark, and what the last track held stays up until then.
    fn settling(&mut self, key: &TrackKey, cx: &mut Context<Self>) -> bool {
        if let Some((shown, since)) = &self.came_up
            && shown == key
        {
            return since.elapsed() < HOLD_BACK;
        }

        self.came_up = Some((key.clone(), Instant::now()));
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HOLD_BACK).await;
            this.update(cx, |_, cx| cx.notify()).ok();
        })
        .detach();

        true
    }

    /// The label column's width for `labels` in the display in use, measured in the font,
    /// size and letter case the panel draws its text in.
    fn label_w<'a>(
        &self,
        labels: impl IntoIterator<Item = &'a SharedString>,
        window: &Window,
    ) -> Pixels {
        let theme = &self.config.chrome.theme;
        let style = window.text_style();

        let mut font = style.font();
        if let Some(family) = &theme.font {
            font.family = family.clone().into();
        }
        let size = style.font_size.to_pixels(window.rem_size());
        let case = theme
            .letter_case
            .map_or(style.text_case, |case| case.text_case());

        let floor = match self.config.display {
            MetadataDisplay::Table => TABLE_LABEL_W,
            _ => SHEET_LABEL_W,
        };
        label_width(labels, floor, (&font, size, case), window)
    }

    /// The label column as the rows draw it: at the width it was dragged to, or fitted to
    /// `labels`.
    fn label_col<'a>(
        &self,
        labels: impl IntoIterator<Item = &'a SharedString>,
        scope: &'static str,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> LabelCol {
        let w = match self.config.label_width {
            Some(w) => px(w.clamp(LABEL_DRAG_MIN, LABEL_DRAG_MAX)),
            None => self.label_w(labels, window),
        };

        LabelCol {
            w,
            scope,
            panel: cx.entity().downgrade(),
        }
    }

    /// Has `rows` follow the label column's edge while it's dragged. The labels start
    /// `SPACE_MD` in from its left edge.
    fn follows_label_drag(rows: Div, cx: &mut Context<Self>) -> Div {
        rows.on_drag_move(
            cx.listener(|this, moved: &DragMoveEvent<LabelDrag>, _, cx| {
                if moved.drag(cx).0 != cx.entity_id() {
                    return;
                }

                // The grip's middle goes under the pointer.
                let lead = moved.bounds.left() + tokens::SPACE_MD + tokens::SPACE_SM / 2.;
                let w = f32::from(moved.event.position.x - lead)
                    .clamp(LABEL_DRAG_MIN, LABEL_DRAG_MAX)
                    .round();

                if this.config.label_width != Some(w) {
                    this.config.label_width = Some(w);
                    cx.notify();
                }
            }),
        )
    }

    fn details_for(&mut self, key: &TrackKey, cx: &App) -> Option<&Details> {
        if self.details.as_ref().map(|(k, _)| k) != Some(key) {
            let library = self.state.library.read(cx);
            let details = library.id_for_key(key).and_then(|id| {
                let projection = library.projection()?;

                let row = (0..projection.len() as u32).find(|&row| {
                    projection.db_id[row as usize] == id && !projection.is_dead(row)
                })?;
                let v = projection.resolve(row);

                let same_song =
                    |a: &str, b: &str| rox_library::fold::fold(a) == rox_library::fold::fold(b);
                let mut album_tracks = 0u16;
                let mut above = 0usize;
                let mut copies = Vec::new();
                for other in 0..projection.len() as u32 {
                    if projection.is_dead(other) {
                        continue;
                    }
                    let o = projection.resolve(other);
                    if !v.album.is_empty()
                        && o.album == v.album
                        && o.album_artist == v.album_artist
                        && o.disc_no == v.disc_no
                    {
                        album_tracks = album_tracks.saturating_add(1);
                    }
                    if o.plays > v.plays {
                        above += 1;
                    }
                    if other != row
                        && o.duration_ms.abs_diff(v.duration_ms) <= COPY_TOLERANCE_MS
                        && same_song(o.title, v.title)
                        && same_song(o.artist, v.artist)
                    {
                        copies.push((o.codec.to_owned(), o.bitrate_kbps));
                    }
                }
                let listens = library.listen_summary(id, now_secs() - RECENT_WINDOW_SECS);
                let linked = library.linked_albums(id);
                let bookmarks = library
                    .bookmarks_for(key)
                    .into_iter()
                    .map(|mark| {
                        if mark.name.is_empty() {
                            fmt_time(f64::from(mark.position_ms) / 1000.0)
                        } else {
                            mark.name
                        }
                    })
                    .collect();
                Some(Details {
                    album_tracks,
                    rank: (v.plays > 0).then_some(above + 1),
                    copies,
                    linked,
                    listens,
                    bookmarks,
                    ..Details::of_row(id, &v)
                })
            });
            self.details = Some((key.clone(), details));
        }
        self.details
            .as_ref()
            .and_then(|(_, details)| details.as_ref())
    }

    /// The selection as several tracks read together, when it's more than one.
    fn several(&mut self, cx: &App) -> Option<Rc<Several>> {
        if self.config.source != MetadataSource::Selected {
            return None;
        }

        let ids = self.state.selection.read(cx).tracks();
        if ids.len() < 2 {
            return None;
        }
        if let Some(several) = &self.several {
            return Some(several.clone());
        }

        let count = ids.len();
        let mut tracks = Vec::new();
        let library = self.state.library.read(cx);
        if count <= SHARED_TRACKS_MAX
            && let Some(projection) = library.projection()
        {
            let picked: HashSet<i64> = ids.iter().copied().collect();
            tracks = (0..projection.len() as u32)
                .filter(|&row| !projection.is_dead(row))
                .filter(|&row| picked.contains(&projection.db_id[row as usize]))
                .map(|row| {
                    Details::of_row(projection.db_id[row as usize], &projection.resolve(row))
                })
                .collect();
        }

        let several = Rc::new(Several { count, tracks });
        self.several = Some(several.clone());
        Some(several)
    }

    /// The cover of `key`'s track behind the sheet, where the panel shows one.
    fn backdrop(&mut self, root: Div, key: &TrackKey, cx: &mut Context<Self>) -> Div {
        if !self.config.cover {
            return root;
        }

        self.ensure_art(&key.path, !key.is_local(), cx);
        let cover_opacity = (self.config.cover_opacity / 100.).clamp(0., 1.);

        root.when_some(self.art.get(&key.path), |root, image| {
            root.child(
                div().absolute().inset_0().opacity(cover_opacity).child(
                    img(image)
                        .overflow_hidden()
                        .object_fit(ObjectFit::Cover)
                        .size_full(),
                ),
            )
        })
    }

    /// Several selected tracks on one sheet: what they share, a mark where they differ,
    /// and how many they are.
    fn several_sheet(
        &mut self,
        root: Div,
        several: &Several,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let align = self.config.align;
        let table = self.config.display == MetadataDisplay::Table;
        let (stripes, borders) = (self.config.stripes, self.config.row_borders);
        let tracks = several.tracks.as_slice();

        // One cover stands for the lot only where they're one album.
        let one_album = matches!(shared_text("album", tracks), Value::Text(_));
        let root = match self.resolved_track(cx).filter(|_| one_album) {
            Some(key) => self.backdrop(root, &key, cx),
            None => root,
        };

        let ids: Vec<i64> = tracks.iter().map(|track| track.track_id).collect();
        let query = Finds::of(&self.state, &ids, cx);
        let weak = cx.entity().downgrade();
        let mut hit_id = 0usize;

        let row = |key: &str, label: SharedString| FieldRow {
            label,
            value: shared_text(key, tracks),
            reading: String::new(),
            search: query_field(key),
            slot: None,
        };

        // The table lists the title and the artist as rows. The sheet has the count where
        // one track's title goes.
        let mut rows: Vec<FieldRow> = Vec::new();
        if table && !tracks.is_empty() {
            rows.push(row("title", rox_i18n::t!("info-item-title")));
            rows.push(row("artist", rox_i18n::t!("head-piece-artist")));
        }

        let registry = self::fields();
        let listed = self
            .config
            .fields
            .iter()
            .filter(|key| !tracks.is_empty() && shared_field(key))
            .filter_map(|key| registry.iter().find(|col| col.key == key.as_str()))
            .map(|col| row(col.key, col.label.clone()))
            .filter(|row| !(self.config.hide_empty && matches!(row.value, Value::Absent)));
        rows.extend(listed);

        let labels = rows.iter().map(|row| &row.label);
        let col = self.label_col(labels, "metadata-label-grip", window, cx);
        let rows: Vec<Div> = rows
            .into_iter()
            .enumerate()
            .map(|(ix, row)| {
                let cell = row.cell(Some(&query), &mut hit_id, true);
                let element = match table {
                    true => table_row(ix, (row.label.clone(), &col), cell, stripes, borders),
                    false => field(ix, row.label.clone(), &col, cell),
                };

                match &row.value {
                    Value::Text(value) => copy_target(element, row.label, value.clone(), &weak),
                    _ => element,
                }
            })
            .collect();

        let count: SharedString =
            rox_i18n::t!("metadata-several-tracks", count = several.count as u64);
        if table {
            return root.child(
                div()
                    .id("metadata-table")
                    .w_full()
                    .max_h_full()
                    .flex_none()
                    .overflow_y_scroll()
                    .child(
                        Self::follows_label_drag(div(), cx)
                            .w_full()
                            .flex()
                            .flex_col()
                            .py(tokens::SPACE_XS)
                            .child(
                                div()
                                    .px(tokens::SPACE_MD)
                                    .py(px(3.))
                                    .text_color(palette::text_muted())
                                    .child(count),
                            )
                            .children(rows),
                    ),
            );
        }

        let artist = match shared_text("artist", tracks) {
            Value::Text(artist) => Some(
                div()
                    .max_w_full()
                    .text_color(palette::text_muted())
                    .child(artist),
            ),
            _ => None,
        };
        let sheet = Self::follows_label_drag(div(), cx)
            .max_w_full()
            .min_w_0()
            .p(tokens::SPACE_MD)
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(
                div()
                    .text_lg()
                    .text_color(palette::text_bright())
                    .max_w_full()
                    .child(count),
            )
            .children(artist)
            .when(!rows.is_empty(), |d| {
                d.child(
                    div()
                        .mt(tokens::SPACE_MD)
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .children(rows),
                )
            });

        root.child(scroll_frame("metadata-sheet", align, sheet))
    }

    fn library_totals(&mut self, cx: &App) -> Option<&LibraryTotals> {
        if self.totals.is_none() {
            let library = self.state.library.read(cx);
            let projection = library.projection()?;
            let mut total_ms = 0u64;
            let mut plays = 0u64;
            let mut albums: HashSet<(u32, u32)> = HashSet::new();
            let mut artists: HashSet<u32> = HashSet::new();
            let mut genre_syms: HashSet<u32> = HashSet::new();
            for ix in 0..projection.len() {
                if projection.is_dead(ix as u32) {
                    continue;
                }
                total_ms += u64::from(projection.duration_ms[ix]);
                plays += u64::from(projection.plays[ix].load(Ordering::Relaxed));
                albums.insert((projection.album_artist[ix], projection.album[ix]));
                artists.extend(projection.album_artists.held(&projection.album_artist[ix]));
                genre_syms.insert(projection.genre[ix]);
            }

            let mut genres: HashSet<String> = HashSet::new();
            for sym in genre_syms {
                for genre in rox_library::genre::split(&projection.genres.strings[sym as usize]) {
                    genres.insert(genre.to_string());
                }
            }
            genres.remove("");
            self.totals = Some(LibraryTotals {
                tracks: projection.browse_len(),
                albums: albums.len(),
                artists: artists.len(),
                genres: genres.len(),
                total_ms,
                plays,
            });
        }
        self.totals.as_ref()
    }

    /// The files' sizes are in the database and not in the projection, so the sum is a query
    /// off the UI thread. It's kept across plays and ratings, which don't change it.
    fn ensure_library_bytes(&mut self, cx: &mut Context<Self>) {
        if self.library_bytes.is_some() || self.library_bytes_pending {
            return;
        }

        self.library_bytes_pending = true;
        let generation = self.library_bytes_generation;
        cx.spawn(async move |this, cx| {
            let bytes = cx
                .background_executor()
                .spawn(async move { read_library_bytes() })
                .await;
            this.update(cx, |this, cx| {
                this.library_bytes_pending = false;

                // A scan that landed during the read leaves this sum stale, and the next
                // draw asks again.
                if this.library_bytes_generation == generation {
                    this.library_bytes = Some(bytes);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn ensure_stats(&mut self, key: &TrackKey, d: &Details, cx: &mut Context<Self>) {
        if (!self.stats_stale && self.stats.as_ref().is_some_and(|(k, _)| k == key))
            || self.stats_pending.as_ref() == Some(key)
        {
            return;
        }
        self.stats_pending = Some(key.clone());
        self.stats_generation += 1;
        let generation = self.stats_generation;
        let key = key.clone();
        let (artist, title, album) = (d.artist.clone(), d.title.clone(), d.album.clone());

        let username = self.state.scrobbler.read(cx).username().to_string();
        cx.spawn(async move |this, cx| {
            let result =
                cx.background_executor()
                    .spawn(async move {
                        rox_services::track_stats::get(&artist, &title, &album, &username)
                    })
                    .await;
            this.update(cx, |this, cx| {
                if this.stats_generation != generation {
                    return;
                }
                this.stats_pending = None;
                this.stats_stale = false;
                match result {
                    Ok(stats) => this.stats = Some((key, stats)),
                    Err(e) => {
                        log::debug!("metadata: track stats: {e}");
                        this.stats = Some((key, None));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn ensure_release(&mut self, key: &TrackKey, d: &Details, cx: &mut Context<Self>) {
        if (!self.release_stale && self.release.as_ref().is_some_and(|(k, _)| k == key))
            || self.release_pending.as_ref() == Some(key)
        {
            return;
        }
        self.release_pending = Some(key.clone());
        self.release_generation += 1;
        let generation = self.release_generation;
        let key = key.clone();
        let query = TrackQuery {
            artist: d.artist.clone(),
            title: d.title.clone(),
            album: d.album.clone(),
            duration_secs: (d.duration_ms > 0).then(|| f64::from(d.duration_ms) / 1000.0),
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { rox_services::release_facts::get(&query) })
                .await;
            this.update(cx, |this, cx| {
                if this.release_generation != generation {
                    return;
                }
                this.release_pending = None;
                this.release_stale = false;
                match result {
                    Ok(facts) => this.release = Some((key, facts)),
                    Err(e) => {
                        log::debug!("metadata: release facts: {e}");
                        this.release = Some((key, None));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn ensure_facts(
        &mut self,
        key: &TrackKey,
        track_id: i64,
        similar: bool,
        cx: &mut Context<Self>,
    ) {
        if (!self.facts_stale && self.facts.as_ref().is_some_and(|(k, _)| k == key))
            || self.facts_pending.as_ref() == Some(key)
        {
            return;
        }
        self.facts_pending = Some(key.clone());
        self.facts_generation += 1;
        let generation = self.facts_generation;
        let key = key.clone();
        let path = key.path.clone();
        let model = rox_services::acoustic::acoustic_source().id().to_string();
        cx.spawn(async move |this, cx| {
            let facts = cx
                .background_executor()
                .spawn(
                    async move { read_facts(&path, track_id, similar.then_some(model.as_str())) },
                )
                .await;
            this.update(cx, |this, cx| {
                if this.facts_generation != generation {
                    return;
                }
                this.facts_pending = None;
                this.facts_stale = false;
                this.facts = Some((key, facts));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn ensure_art(&mut self, path: &Path, remote: bool, cx: &mut Context<Self>) {
        let read = path.to_path_buf();
        let thumbs = remote
            .then(|| self.state.thumbs.read(cx).store_conn())
            .flatten();
        self.art.ensure(
            path,
            |this: &mut Self| &mut this.art,
            move || {
                if !remote {
                    return rox_library::art::cover_art(&read).and_then(|(bytes, mime)| {
                        let format = ImageFormat::from_mime_type(&mime)?;
                        Some(Arc::new(Image::from_bytes(format, bytes)))
                    });
                }

                let thumbs = thumbs?;
                let bytes = rox_services::sources::art(&thumbs, &read.to_string_lossy())?;
                Some(Arc::new(Image::from_bytes(ImageFormat::Jpeg, bytes)))
            },
            cx,
        );
    }

    fn config_menu(
        &self,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        let panel = cx.entity();
        let submenu = PopupMenu::build(window, cx, move |mut submenu, _, cx| {
            panel::follow_panel(&panel, cx);
            submenu = submenu.check_side(Side::Right);
            for (label, icon, source) in [
                (
                    rox_i18n::t!("source-follow-playing"),
                    icons::PLAY,
                    MetadataSource::Playing,
                ),
                (
                    rox_i18n::t!("source-follow-selection"),
                    icons::LIST_MUSIC,
                    MetadataSource::Selected,
                ),
                (
                    rox_i18n::t!("panel-title-library"),
                    icons::DATABASE,
                    MetadataSource::Library,
                ),
            ] {
                submenu = submenu.item(panel::check_row(
                    label,
                    Some(icon),
                    move |this: &Self| this.config.source == source,
                    move |this, cx| {
                        this.config.source = source;
                        cx.notify();
                    },
                    &panel,
                ));
            }
            submenu
        });
        let menu = menu.item(PopupMenuItem::submenu(
            rox_i18n::t!("metadata-source"),
            submenu,
        ));
        let submenu = track_columns::columns_submenu(offered(), window, cx);
        let menu = menu.item(PopupMenuItem::submenu(
            rox_i18n::t!("metadata-fields"),
            submenu,
        ));
        let weak = cx.entity().downgrade();
        let menu = menu.separator().item(
            PopupMenuItem::new(rox_i18n::t!("metadata-cover-background"))
                .checked(self.config.cover)
                .on_click(move |_, _, cx| {
                    let Some(this) = weak.upgrade() else { return };
                    this.update(cx, |this, cx| {
                        this.config.cover = !this.config.cover;
                        cx.notify();
                    });
                }),
        );

        let weak = cx.entity().downgrade();
        menu.item(
            PopupMenuItem::new(rox_i18n::t!("metadata-always-edit"))
                .checked(self.config.always_edit)
                .on_click(move |_, _, cx| {
                    let Some(this) = weak.upgrade() else { return };
                    this.update(cx, |this, cx| {
                        this.config.always_edit = !this.config.always_edit;
                        cx.notify();
                    });
                }),
        )
    }

    /// The tracks the form would edit: the playing one, or every selected one, where the file
    /// can be written. None for a selection past `EDIT_TRACKS_MAX`.
    fn edit_targets(&mut self, cx: &App) -> Vec<TrackKey> {
        match self.config.source {
            MetadataSource::Library => Vec::new(),

            MetadataSource::Playing => self.editable_track(cx).into_iter().collect(),

            MetadataSource::Selected => {
                if let Some(targets) = &self.targets {
                    return targets.clone();
                }

                let library = self.state.library.read(cx);
                let ids = self.state.selection.read(cx).tracks();
                let keys = match ids.len() {
                    0 => Vec::new(),
                    count if count > EDIT_TRACKS_MAX => Vec::new(),
                    _ => library.keys_for(ids).unwrap_or_default(),
                };
                let keys: Vec<TrackKey> = keys.into_iter().filter(TrackKey::is_local).collect();

                self.targets = Some(keys.clone());
                keys
            }
        }
    }

    /// How many tracks are selected when that's more than the form takes.
    fn too_many(&self, cx: &App) -> Option<usize> {
        let count = self.state.selection.read(cx).tracks().len();

        (self.config.source == MetadataSource::Selected && count > EDIT_TRACKS_MAX).then_some(count)
    }

    /// Keeps the form on the tracks the panel shows. It opens by itself under always edit,
    /// follows the playing track or the selection, and takes on a change to the shown fields.
    /// A form with something typed and unsaved stays where it is until that's saved or dropped.
    fn sync_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let targets = self.edit_targets(cx);
        let always = self.config.always_edit;

        let Some(edit) = &self.edit else {
            if always && !targets.is_empty() {
                self.open_edit(targets, false, window, cx);
            }
            return;
        };
        if edit.saving || edit.closing || edit.dirty(cx) {
            return;
        }

        let dropped = !edit.manual && !always;
        if targets.is_empty() || dropped {
            self.close_edit(cx);
            return;
        }

        if edit.keys != targets || edit.shown != self.config.fields {
            let manual = edit.manual;
            self.open_edit(targets, manual, window, cx);
            return;
        }

        if self.edit_stale {
            self.read_baselines(window, cx);
        }
    }

    fn toggle_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.edit.is_some() {
            self.close_edit(cx);
            return;
        }

        let targets = self.edit_targets(cx);
        self.open_edit(targets, true, window, cx);
        if let Some(slot) = self.edit.as_ref().and_then(|edit| edit.slots.first()) {
            window.focus(&slot.input.read(cx).focus_handle(cx));
        }
    }

    /// Points the form at `keys` and reads them.
    fn open_edit(
        &mut self,
        keys: Vec<TrackKey>,
        manual: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if keys.is_empty() {
            return;
        }

        // A row the last form had keeps its input, so following a track makes no new
        // entities and leaves no row empty while the read is out.
        let rows = form_rows(&self.config.fields, FormFor::tracks(&keys));
        let mut kept = self.edit.take().map_or_else(Vec::new, |edit| edit.slots);

        let slots = rows
            .into_iter()
            .map(|row| {
                let held = kept
                    .iter()
                    .position(|slot| slot.field == row.field && slot.listed == row.listed);
                if let Some(at) = held {
                    return kept.swap_remove(at);
                }

                let input = cx.new(|cx| InputState::new(window, cx));
                let _events = cx.subscribe_in(
                    &input,
                    window,
                    |this: &mut Self, _, event: &InputEvent, window, cx| match event {
                        InputEvent::PressEnter { .. } => this.save_edit(window, cx),

                        // Focus has moved on by the time a deferred call runs, so the
                        // save sees every input's final text.
                        InputEvent::Blur => {
                            cx.defer_in(window, |this, window, cx| this.autosave(window, cx))
                        }

                        InputEvent::Change => cx.notify(),

                        InputEvent::Focus => {}
                    },
                );

                Slot {
                    field: row.field,
                    label: row.label,
                    listed: row.listed,
                    input,
                    loaded: String::new(),
                    mixed: false,
                    _events,
                }
            })
            .collect();

        self.edit = Some(EditState {
            keys,
            shown: self.config.fields.clone(),
            slots,
            baselines: None,
            manual,
            error: None,
            note: None,
            romanize_on_open: false,
            fresh: true,
            saving: false,
            again: false,
            closing: false,
        });
        self.refresh_tabs(cx);
        self.read_baselines(window, cx);
        cx.notify();
    }

    /// Reads the form's tracks off their files and sets the rows to what they hold.
    fn read_baselines(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = &self.edit else { return };

        self.edit_stale = false;
        self.edit_reads += 1;
        let read = self.edit_reads;
        let keys = edit.keys.clone();

        cx.spawn_in(window, async move |this, cx| {
            let baselines = cx
                .background_executor()
                .spawn(async move {
                    keys.iter()
                        .map(Baseline::read)
                        .collect::<Result<Vec<_>, String>>()
                })
                .await;

            this.update_in(cx, |this, window, cx| {
                if this.edit_reads != read {
                    return;
                }
                let tempo = this.measured_tempo(cx);
                let Some(edit) = &mut this.edit else { return };

                match baselines {
                    Ok(baselines) => {
                        edit.load(&baselines, tempo, window, cx);
                        edit.baselines = Some(baselines);
                        edit.error = None;
                    }

                    Err(e) => {
                        edit.baselines = None;
                        edit.fresh = false;
                        edit.error = Some(e.into());
                    }
                }

                if edit.romanize_on_open {
                    this.fill_romanize(window, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The tab strip draws the pencil. Deferred, since this runs from the panel's own render too.
    fn refresh_tabs(&self, cx: &mut Context<Self>) {
        let tabs = self.tab_panel.clone();
        cx.defer(move |cx| panel::refresh_tab_panel(&tabs, cx));
    }

    /// Drops the form and whatever was typed into it. Under always edit the next frame opens
    /// it again on what the files hold.
    fn close_edit(&mut self, cx: &mut Context<Self>) {
        self.edit = None;
        self.refresh_tabs(cx);
        cx.notify();
    }

    /// Saves what's typed once an input loses focus, where the form saves by itself.
    fn autosave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = &self.edit else { return };
        if edit.explicit() || !edit.dirty(cx) {
            return;
        }

        self.save_edit(window, cx);
    }

    fn save_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = &mut self.edit else { return };
        let Some(baselines) = &edit.baselines else {
            return;
        };
        if edit.closing {
            return;
        }
        if edit.saving {
            edit.again = true;
            return;
        }

        let typed = edit.typed(cx);
        let writes: Vec<(usize, TrackKey, Vec<Change>)> = edit
            .keys
            .iter()
            .zip(baselines)
            .enumerate()
            .map(|(ix, (key, baseline))| (ix, key.clone(), changes_for(&typed, baseline)))
            .filter(|(_, _, changes)| !changes.is_empty())
            .collect();
        if writes.is_empty() {
            if edit.manual {
                self.close_edit(cx);
            }
            return;
        }

        edit.saving = true;
        edit.again = false;
        edit.error = None;
        let keys = edit.keys.clone();
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let done = cx
                .background_executor()
                .spawn(async move {
                    writes
                        .into_iter()
                        .map(|(ix, key, changes)| {
                            // Through the key, so a cue track's edit goes into its sheet.
                            let result = writer::commit_key(&key.path, key.sub, &changes, &[]);
                            (ix, key, changes, result)
                        })
                        .collect::<Vec<_>>()
                })
                .await;

            this.update_in(cx, |this, window, cx| {
                let mut saved = Vec::new();
                let mut failed = None;
                for (ix, key, changes, result) in done {
                    match result {
                        Ok(()) => saved.push((ix, key, changes)),

                        Err(e) => {
                            failed.get_or_insert_with(|| rox_services::tag_errors::describe(&e));
                        }
                    }
                }

                // The library first: what was written stands whatever became of the form.
                this.state.library.update(cx, |library, cx| {
                    if let [(_, key, changes)] = saved.as_slice() {
                        library.apply_edit(key, changes, cx);
                        return;
                    }

                    let edits: Vec<writer::Edit> = saved
                        .iter()
                        .map(|(_, key, changes)| writer::Edit {
                            path: key.path.clone(),
                            changes: changes.clone(),
                            pictures: Vec::new(),
                        })
                        .collect();
                    let subs: Vec<u16> = saved.iter().map(|(_, key, _)| key.sub).collect();
                    if !edits.is_empty() {
                        library.apply_edits(&edits, &subs, cx);
                    }
                });

                let tempo = this.measured_tempo(cx);
                let Some(edit) = &mut this.edit else { return };
                if edit.keys != keys {
                    return;
                }

                edit.saving = false;
                if let Some(mut baselines) = edit.baselines.take() {
                    for (ix, _, changes) in &saved {
                        baselines[*ix].apply(changes);
                    }
                    edit.load(&baselines, tempo, window, cx);

                    // The view's file rows show what was written without waiting on a read.
                    if let ([key], [baseline]) = (edit.keys.as_slice(), baselines.as_slice()) {
                        this.file_tags = Some((key.clone(), baseline.clone()));
                    }
                    edit.baselines = Some(baselines);
                }

                let closes = edit.manual && failed.is_none();
                edit.error = failed;
                edit.closing = closes;
                if closes {
                    this.close_after_reload(window, cx);
                }
                if this.edit.as_ref().is_some_and(|edit| edit.again) {
                    this.autosave(window, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// A saved form closes when the library's reload lands. This closes one whose reload
    /// never comes, as when what was written changes nothing the library keeps.
    fn close_after_reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let read = self.edit_reads;

        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_secs(2))
                .await;

            this.update(cx, |this, cx| {
                let closing = this.edit.as_ref().is_some_and(|edit| edit.closing);
                if closing && this.edit_reads == read {
                    this.close_edit(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Reads the shown track's file tags unless they're in hand. Held ones show while a
    /// changed library has them read again.
    fn ensure_file_tags(&mut self, key: &TrackKey, cx: &mut Context<Self>) {
        let held = self.file_tags.as_ref().is_some_and(|(k, _)| k == key);
        if (held && !self.file_tags_stale) || self.file_tags_pending.as_ref() == Some(key) {
            return;
        }

        self.file_tags_pending = Some(key.clone());
        self.file_tags_generation += 1;
        let generation = self.file_tags_generation;
        let key = key.clone();

        cx.spawn(async move |this, cx| {
            let read = cx
                .background_executor()
                .spawn({
                    let key = key.clone();
                    async move { Baseline::read(&key).unwrap_or_default() }
                })
                .await;

            this.update(cx, |this, cx| {
                if this.file_tags_generation != generation {
                    return;
                }

                this.file_tags_pending = None;
                this.file_tags_stale = false;
                this.file_tags = Some((key, read));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

impl MetadataPanel {
    fn romanize_sort_names(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match &mut self.edit {
            Some(edit) => {
                if edit.baselines.is_none() {
                    edit.romanize_on_open = true;
                    return;
                }
                self.fill_romanize(window, cx);
            }
            None => {
                let targets = self.edit_targets(cx);
                self.open_edit(targets, true, window, cx);
                if let Some(edit) = &mut self.edit {
                    edit.romanize_on_open = true;
                }
            }
        }
    }

    fn fill_romanize(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A reading is of one track's own names.
        let Some(key) = self
            .edit
            .as_ref()
            .filter(|edit| edit.keys.len() == 1)
            .map(|edit| edit.keys[0].clone())
        else {
            return;
        };
        let details = self.details_for(&key, cx).cloned();
        let Some(edit) = &self.edit else { return };
        let values: Vec<String> = edit
            .slots
            .iter()
            .map(|slot| slot.input.read(cx).value().to_string())
            .collect();
        let index = |field: &Field| edit.slot_at(field);

        let name = |field: &Field, from_details: fn(&Details) -> &str| -> String {
            let typed = index(field)
                .map(|ix| values[ix].trim().to_string())
                .unwrap_or_default();
            if !typed.is_empty() {
                return typed;
            }
            details
                .as_ref()
                .map(|d| from_details(d).to_string())
                .unwrap_or_default()
        };
        let title = name(&Field::Title, |d| &d.title);
        let artist = name(&Field::Artist, |d| &d.artist);
        let album = name(&Field::Album, |d| &d.album);
        let album_artist = name(&Field::AlbumArtist, |d| &d.album_artist);
        let reading = if [&title, &artist, &album, &album_artist]
            .iter()
            .any(|text| rox_romanize::has_kana(text))
        {
            Reading::Japanese
        } else {
            Reading::Auto
        };

        let mut plan: Vec<(usize, String, String, String)> = Vec::new();
        for (sort, base, stored) in sort_targets(details.as_ref()) {
            let Some(sort_ix) = index(&sort) else {
                continue;
            };
            let base_value = match base {
                Field::Title => &title,
                Field::Artist => &artist,
                Field::Album => &album,
                _ => &album_artist,
            };
            plan.push((sort_ix, base_value.clone(), values[sort_ix].clone(), stored));
        }

        if let Some(edit) = &mut self.edit {
            edit.romanize_on_open = false;
        }
        cx.spawn_in(window, async move |this, cx| {
            let filled = cx
                .background_executor()
                .spawn(async move {
                    let ja = rox_romanize::japanese();
                    plan.into_iter()
                        .map(|(sort_ix, base, current, stored)| {
                            (sort_ix, sort_fill(&base, &current, &stored, reading, ja))
                        })
                        .collect::<Vec<_>>()
                })
                .await;
            this.update_in(cx, |this, window, cx| {
                let Some(edit) = &this.edit else { return };

                if edit.keys.as_slice() != std::slice::from_ref(&key) {
                    return;
                }
                let mut needs_dictionary = false;
                let mut writes: Vec<(Entity<InputState>, String)> = Vec::new();
                for (sort_ix, fill) in filled {
                    let Some(input) = edit.slots.get(sort_ix).map(|slot| &slot.input) else {
                        continue;
                    };
                    match fill {
                        Fill::Leave => {}

                        Fill::Value(_) if !input.read(cx).value().trim().is_empty() => {}
                        Fill::Value(value) => writes.push((input.clone(), value)),
                        Fill::NeedsDictionary => needs_dictionary = true,
                    }
                }
                for (input, value) in writes {
                    input.update(cx, |input, cx| input.set_value(value, window, cx));
                }
                if let Some(edit) = &mut this.edit {
                    edit.note = needs_dictionary
                        .then(|| rox_i18n::t!("metadata-romanize-needs-dictionary"));
                }

                // Nothing lost focus to save a fill.
                this.autosave(window, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

impl track_columns::ColumnHost for MetadataPanel {
    fn column_shown(&self, key: &str) -> bool {
        self.config.fields.iter().any(|k| k == key)
    }

    fn set_column(&mut self, key: &'static str, on: bool, cx: &mut Context<Self>) {
        if on {
            if !self.config.fields.iter().any(|k| k == key) {
                self.config.fields.push(key.to_string());
            }
        } else {
            self.config.fields.retain(|k| k != key);
        }
        cx.notify();
    }
}

impl MetadataPanel {
    fn move_field(&mut self, key: &str, delta: isize, cx: &mut Context<Self>) {
        let Some(from) = self.config.fields.iter().position(|k| k == key) else {
            return;
        };
        let to = from as isize + delta;
        if to < 0 || to as usize >= self.config.fields.len() {
            return;
        }
        self.config.fields.swap(from, to as usize);
        cx.notify();
    }

    fn toggle_field(&mut self, key: &str, cx: &mut Context<Self>) {
        match self.config.fields.iter().position(|k| k == key) {
            Some(at) => {
                self.config.fields.remove(at);
            }

            None => self.config.fields.push(key.to_string()),
        }
        cx.notify();
    }

    /// The input a custom tag is added with. Enter adds what's typed and clears it.
    fn custom_input(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        if let Some((input, _)) = &self.custom_input {
            return input.clone();
        }

        let input = cx
            .new(|cx| InputState::new(window, cx).placeholder(rox_i18n::t!("metadata-custom-add")));
        let events = cx.subscribe_in(
            &input,
            window,
            |this: &mut Self, input, event: &InputEvent, window, cx| {
                // What's said about the last name goes once another is being typed.
                if matches!(event, InputEvent::Change) && this.custom_refused.take().is_some() {
                    cx.notify();
                }
                if !matches!(event, InputEvent::PressEnter { .. }) {
                    return;
                }

                let name = input.read(cx).value().to_string();
                match custom_key(&name, &this.config.fields) {
                    Ok(key) => {
                        this.config.fields.push(key);
                        input.update(cx, |input, cx| input.set_value("", window, cx));
                    }

                    Err(refused) => this.custom_refused = refused.message(&name),
                }
                cx.notify();
            },
        );

        self.custom_input = Some((input.clone(), events));
        input
    }

    /// The shown fields in their order, each moved by its arrows or by dragging it, the input
    /// that adds a custom tag, then the rest. Unticking a custom tag drops it.
    fn field_list(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let registry = offered();
        let label = |key: &str| match key.strip_prefix(TAG_PREFIX) {
            Some(name) => Some(SharedString::from(name.to_string())),
            None => registry
                .iter()
                .find(|col| col.key == key)
                .map(|col| col.label.clone()),
        };
        let shown: Vec<(String, SharedString)> = self
            .config
            .fields
            .iter()
            .filter_map(|key| Some((key.clone(), label(key)?)))
            .collect();
        let ticked: std::collections::HashSet<String> =
            self.config.fields.iter().cloned().collect();
        let is_shown = |col: &Column| ticked.contains(col.key);

        let count = shown.len();
        let lead = palette::accent();
        let mut list = div().flex().flex_col();
        for (ix, (key, label)) in shown.into_iter().enumerate() {
            let target = key.clone();
            let drag = FieldDrag {
                key: key.clone(),
                label: label.clone(),
            };

            // A shown row drags to a new place, and a row dragged over shows the line it
            // would land above.
            list = list.child(
                field_row(key.clone(), label, (ix, count), cx)
                    .id(gpui::ElementId::Name(
                        format!("metadata-field:{key}").into(),
                    ))
                    .border_t_2()
                    .border_color(gpui::transparent_black())
                    .on_drag(drag, |drag, _, _, cx| {
                        cx.new(|_| FieldDragPreview {
                            label: drag.label.clone(),
                        })
                    })
                    .drag_over::<FieldDrag>(move |style, _, _, _| style.border_color(lead))
                    .on_drop(cx.listener(move |this, drag: &FieldDrag, _, cx| {
                        this.config.fields = placed(&this.config.fields, &drag.key, Some(&target));
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_field(&key, cx))),
            );
        }

        // Under the last shown field: the input that adds a custom tag, where what it adds
        // lands. A field dragged down here goes to the end.
        let input = self.custom_input(window, cx);
        list = list.child(
            div()
                .pt(tokens::SPACE_SM)
                .pb(tokens::SPACE_SM)
                .border_t_2()
                .border_color(gpui::transparent_black())
                .drag_over::<FieldDrag>(move |style, _, _, _| style.border_color(lead))
                .on_drop(cx.listener(|this, drag: &FieldDrag, _, cx| {
                    this.config.fields = placed(&this.config.fields, &drag.key, None);
                    cx.notify();
                }))
                .child(div().max_w(px(280.)).child(Input::new(&input).small()))
                .children(self.custom_refused.clone().map(|why| {
                    div()
                        .mt(tokens::SPACE_XS)
                        .text_color(palette::text_muted())
                        .child(why)
                })),
        );

        // The fields left to show, under their groups. A heading counts the whole group, so
        // it reads how much of it is already in the list above.
        let mut pool = div().flex().flex_col().gap(tokens::SPACE_SM);
        for (group, columns) in track_columns::grouped(registry.iter(), |col| col.group) {
            let on = columns.iter().filter(|col| is_shown(col)).count();
            let total = columns.len();
            let lines: Vec<Div> = columns
                .into_iter()
                .filter(|col| !is_shown(col))
                .map(|col| {
                    let key = col.key.to_string();
                    let add = cx.listener(move |this, _: &gpui::MouseDownEvent, _, cx| {
                        this.toggle_field(&key, cx)
                    });
                    track_columns::check_line(col.label.clone(), false, add)
                })
                .collect();
            if lines.is_empty() {
                continue;
            }

            pool = pool.child(track_columns::check_section(group, on, total, lines));
        }

        list.child(pool)
    }
}

/// Why a name typed for a custom tag wasn't added.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Refused {
    Empty,
    /// A field of the panel already writes this tag.
    Owned,
    /// Already among the shown fields, whatever its case.
    Shown,
}

impl Refused {
    /// What to tell whoever typed `name`. An empty name says nothing.
    fn message(self, name: &str) -> Option<SharedString> {
        let name = name.trim().to_string();

        match self {
            Refused::Empty => None,
            Refused::Owned => Some(rox_i18n::t!("metadata-custom-owned", name = name)),
            Refused::Shown => Some(rox_i18n::t!("metadata-custom-shown", name = name)),
        }
    }
}

/// The shown-fields entry for a custom tag called `name`.
fn custom_key(name: &str, shown: &[String]) -> Result<String, Refused> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Refused::Empty);
    }
    if names_a_field(name) {
        return Err(Refused::Owned);
    }

    let taken = shown
        .iter()
        .filter_map(|key| key.strip_prefix(TAG_PREFIX))
        .any(|held| held.eq_ignore_ascii_case(name));
    if taken {
        return Err(Refused::Shown);
    }

    Ok(format!("{TAG_PREFIX}{name}"))
}

/// A shown field's row: the grip it drags by, its tick, its name, and the arrows that move
/// it a place at a time.
fn field_row(
    key: String,
    label: SharedString,
    (ix, count): (usize, usize),
    cx: &mut Context<MetadataPanel>,
) -> Div {
    let arrow = |path: &'static str, live: bool, delta: isize| {
        let key = key.clone();
        svg()
            .path(path)
            .size(px(12.))
            .text_color(if live {
                palette::text_muted()
            } else {
                palette::text_faint()
            })
            .when(live, |a| {
                a.cursor_pointer()
                    .hover(|a| a.text_color(palette::accent()))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this: &mut MetadataPanel, _, _, cx| {
                            cx.stop_propagation();
                            this.move_field(&key, delta, cx);
                        }),
                    )
            })
    };
    let arrows = div()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.))
        .child(arrow(icons::ARROW_UP, ix > 0, -1))
        .child(arrow(icons::ARROW_DOWN, ix + 1 < count, 1));

    let grip = svg()
        .flex_none()
        .path(icons::GRIP_VERTICAL)
        .size(px(14.))
        .text_color(palette::text_muted())
        .cursor(gpui::CursorStyle::OpenHand);

    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_SM)
        .py(px(1.))
        .cursor_pointer()
        .child(grip)
        .child(settings_ui::checkbox(true))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(palette::text())
                .child(label),
        )
        .child(arrows)
}

/// A shown field on its way to another place in the list.
#[derive(Clone)]
struct FieldDrag {
    key: String,
    label: SharedString,
}

struct FieldDragPreview {
    label: SharedString,
}

impl Render for FieldDragPreview {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(tokens::SPACE_SM)
            .py(tokens::SPACE_XS)
            .rounded(tokens::RADIUS)
            .bg(palette::bg_control())
            .text_color(palette::text())
            .child(self.label.clone())
    }
}

/// `fields` with `key` taken out and put back above `before`, or at the end with none. A field
/// dropped on itself, or above one that isn't shown, stays where it is.
fn placed(fields: &[String], key: &str, before: Option<&str>) -> Vec<String> {
    let known = |name: &str| fields.iter().any(|field| field == name);
    if !known(key) || before == Some(key) || before.is_some_and(|before| !known(before)) {
        return fields.to_vec();
    }

    let mut rest: Vec<String> = fields
        .iter()
        .filter(|field| *field != key)
        .cloned()
        .collect();
    let at = before
        .and_then(|before| rest.iter().position(|field| field == before))
        .unwrap_or(rest.len());
    rest.insert(at, key.to_string());
    rest
}

impl EventEmitter<PanelEvent> for MetadataPanel {}

impl Focusable for MetadataPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for MetadataPanel {
    fn panel_name(&self) -> &'static str {
        "metadata"
    }

    rox_panel_api::opens_settings!();

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        panel::title_text(
            self.config.chrome.title.as_deref(),
            rox_i18n::t!("panel-title-metadata"),
        )
    }

    rox_panel_api::chrome_panel!();

    fn title_suffix(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        // Always editing, there's nothing to switch.
        let editing = self.edit.is_some();
        if self.config.always_edit || (!editing && self.edit_targets(cx).is_empty()) {
            return None;
        }
        let weak = cx.entity().downgrade();
        Some(
            settings_ui::icon_button(icons::PENCIL, false, move |_, window, cx| {
                let Some(this) = weak.upgrade() else { return };
                this.update(cx, |this, cx| this.toggle_edit(window, cx));
            })
            .when(editing, |d| d.bg(palette::bg_control_active())),
        )
    }

    fn inner_padding(&self, _cx: &App) -> bool {
        false
    }

    fn min_size(&self, _cx: &App) -> gpui::Size<gpui::Pixels> {
        crate::panel::chrome_min_size(
            &self.config.chrome,
            gpui::size(
                rox_dock::resizable::PANEL_MIN_SIZE,
                rox_dock::resizable::PANEL_MIN_SIZE,
            ),
        )
    }

    fn on_added_to(
        &mut self,
        tab_panel: WeakEntity<TabPanel>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tab_panel = Some(tab_panel.clone());
        self.state
            .tab_hosts
            .update(cx, |hosts, _| hosts.report(tab_panel));
    }

    fn on_removed(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        self.tab_panel = None;
    }

    fn dropdown_menu(
        &mut self,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        let menu = self.config_menu(menu, window, cx);

        let lookup = rox_services::enrichment::metadata_available();
        let menu = match (lookup, self.editable_track(cx)) {
            (true, Some(key)) => {
                let library = self.state.library.clone();
                let now_art = self.state.now_art.clone();
                menu.separator().item(
                    PopupMenuItem::new(rox_i18n::t!("metadata-find-online"))
                        .icon(Icon::default().path(icons::DOWNLOAD))
                        .on_click(move |_, _, cx| {
                            rox_panel_api::openers::tags_matcher(
                                library.clone(),
                                now_art.clone(),
                                key.clone(),
                                cx,
                            );
                        }),
                )
            }
            _ => menu,
        };

        let menu = match self.editable_track(cx) {
            Some(_) => {
                let weak = cx.entity().downgrade();

                let menu = if lookup { menu } else { menu.separator() };
                menu.item(
                    PopupMenuItem::new(rox_i18n::t!("metadata-romanize-sort-names"))
                        .icon(Icon::default().path(icons::GLOBE))
                        .on_click(move |_, window, cx| {
                            let Some(this) = weak.upgrade() else { return };
                            this.update(cx, |this, cx| this.romanize_sort_names(window, cx));
                        }),
                )
            }
            None => menu,
        };

        let menu = match self.resolved_track(cx) {
            Some(key) => {
                let library = self.state.library.clone();
                panel::copy_submenu(
                    menu,
                    window,
                    cx,
                    Rc::new(move |cx: &App| {
                        vec![panel::CopyText::from_key(&key, library.read(cx))]
                    }),
                )
            }
            None => menu,
        };
        let menu = panel_settings::rename_item(
            menu,
            &cx.entity(),
            self,
            self.tab_panel.clone(),
            window,
            cx,
        );
        let menu = panel_settings::settings_item(menu, &cx.entity(), cx);
        let menu = panel::duplicate_item(
            menu,
            &cx.entity(),
            self.tab_panel.clone(),
            |this, _window, cx| {
                let (state, config) = {
                    let panel = this.read(cx);
                    (panel.state.clone(), panel.config.clone())
                };
                MetadataPanel::new(state, config, cx)
            },
        );
        panel::popout_item(
            menu,
            &cx.entity(),
            self.tab_panel.clone(),
            self.state.clone(),
            window,
        )
    }
}

fn read_library_bytes() -> u64 {
    let db = rox_core::settings::data_dir().join("library.db");
    rox_library::store::open(&db)
        .and_then(|conn| rox_library::store::stats(&conn))
        .map(|stats| stats.bytes)
        .unwrap_or(0)
}

fn read_facts(path: &Path, track_id: i64, model: Option<&str>) -> Facts {
    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let cover = match rox_library::art::cover_art_source(path) {
        rox_library::art::Cover::Found { bytes, source, .. } => {
            image::ImageReader::new(std::io::Cursor::new(&bytes))
                .with_guessed_format()
                .ok()
                .and_then(|reader| reader.into_dimensions().ok())
                .map(|dims| {
                    let file = match source {
                        rox_library::art::ArtSource::Embedded => None,
                        rox_library::art::ArtSource::Folder { file, .. } => Some(
                            file.file_name()
                                .map(|name| name.to_string_lossy().into_owned())
                                .unwrap_or_default(),
                        ),
                    };
                    (file, dims)
                })
        }
        _ => None,
    };
    let lyrics = rox_library::lyrics::load(
        &rox_library::lyrics::Subject::File(path.to_path_buf()),
        Some(&rox_core::settings::lyrics_dir()),
    )
    .map(|lyrics| lyrics.synced);
    let similar = match model {
        Some(model) if track_id > 0 => similar_songs(track_id, model),
        _ => Vec::new(),
    };
    Facts {
        size,
        cover,
        lyrics,
        similar,
    }
}

fn similar_songs(track_id: i64, model: &str) -> Vec<(String, String)> {
    let db = rox_core::settings::data_dir().join("library.db");
    let Ok(conn) = rox_library::store::open(&db) else {
        return Vec::new();
    };
    let Ok(near) = rox_library::embeddings::nearest_ranked(&conn, track_id, model, SIMILAR_POOL)
    else {
        return Vec::new();
    };
    let own = rox_library::store::names_for(&conn, &[track_id])
        .ok()
        .and_then(|names| names.into_iter().next());
    let ids: Vec<i64> = near.iter().map(|&(id, _)| id).collect();
    let Ok(names) = rox_library::store::names_for(&conn, &ids) else {
        return Vec::new();
    };
    let fold = |name: &(String, String)| {
        (
            rox_library::fold::fold(&name.0),
            rox_library::fold::fold(&name.1),
        )
    };
    let own = own.as_ref().map(fold);
    let mut seen: Vec<(String, String)> = Vec::new();
    let mut out = Vec::new();
    for name in names {
        let key = fold(&name);
        if own.as_ref() == Some(&key) || seen.contains(&key) {
            continue;
        }
        seen.push(key);
        out.push(name);
        if out.len() == SIMILAR_SHOWN {
            break;
        }
    }
    out
}

struct FieldRow {
    label: SharedString,
    value: Value,
    reading: String,
    search: Option<Search>,
    /// The edit form's row that stands in for the value, while editing.
    slot: Option<usize>,
}

enum Value {
    Text(String),
    Tags(Vec<String>, Option<SharedString>),
    /// Several tracks that don't agree.
    Mixed,
    Pending,
    Absent,
}

impl Value {
    fn text(&self) -> String {
        match self {
            Value::Text(text) => text.clone(),
            Value::Tags(tags, _) => tags.join(", "),
            _ => String::new(),
        }
    }
}

impl FieldRow {
    /// `marks` is whether a value still being read draws its spinner, or nothing yet.
    fn cell(&self, query: Option<&Finds>, next_id: &mut usize, marks: bool) -> Div {
        match &self.value {
            Value::Text(value) => value_cell(value, &self.reading, self.search, query, next_id),
            Value::Tags(tags, note) => {
                let mut row = div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(tokens::SPACE_XS)
                    .min_w_0();
                for tag in tags {
                    let id = *next_id;
                    *next_id += 1;
                    let chip = div()
                        .px(tokens::SPACE_SM)
                        .py(px(1.))
                        .rounded_full()
                        .bg(palette::bg_control())
                        .text_xs()
                        .text_color(palette::text_secondary())
                        .child(SharedString::from(tag.clone()));
                    row = match query {
                        Some(query) => {
                            let genre = Search::Pick(FilterField::Genre);
                            let query = query.clone();
                            let value = tag.clone();
                            let group = SharedString::from(format!("metadata-tag-{id}"));
                            row.child(
                                chip.id(("metadata-tag", id))
                                    .group(group.clone())
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(tokens::SPACE_XS)
                                    .child(query.mark(genre, group))
                                    .cursor_pointer()
                                    .hover(|d| d.text_color(palette::accent()))
                                    .on_click(move |_, window, cx| {
                                        query.find(genre, &value, window, cx)
                                    }),
                            )
                        }
                        None => row.child(chip),
                    };
                }
                row.when_some(note.clone(), |row, note| {
                    row.child(
                        div()
                            .text_xs()
                            .text_color(palette::text_faint())
                            .child(note),
                    )
                })
            }
            Value::Pending => div()
                .flex()
                .items_center()
                .text_color(palette::text_faint())
                .when(marks, |cell| {
                    cell.child(Spinner::new().with_size(Size::Small))
                }),
            Value::Mixed => div()
                .min_w_0()
                .text_color(palette::text_faint())
                .child(rox_i18n::t!("tags-editor-multiple-values")),

            Value::Absent => div()
                .text_color(palette::text_faint())
                .child(rox_i18n::t!("metadata-value-none")),
        }
    }
}

enum Stats<T> {
    Have(T),
    Pending,
    Miss,
}

/// What `slot` holds for `key`. While `key` is `settling` with its own read out, that's what
/// the slot held for the track before it, so the read lands as one value turning into the
/// next with no gap between.
fn held<'a, T>(
    slot: &'a Option<(TrackKey, T)>,
    pending: &Option<TrackKey>,
    key: &TrackKey,
    settling: bool,
) -> Option<&'a T> {
    let carried = settling && pending.as_ref() == Some(key);

    slot.as_ref()
        .filter(|(held, _)| held == key || carried)
        .map(|(_, value)| value)
}

fn value_cell(
    value: &str,
    reading: &str,
    search: Option<Search>,
    query: Option<&Finds>,
    next_id: &mut usize,
) -> Div {
    let readings = crate::settings::show_readings();
    let (Some(search), Some(query)) = (search, query) else {
        return div()
            .min_w_0()
            .truncate()
            .child(panel::named(value, reading, readings));
    };
    let terms: Vec<(String, &str)> = match search {
        Search::Pick(FilterField::Genre) => rox_library::genre::split(value)
            .map(|genre| (genre.to_string(), reading))
            .collect(),

        Search::Pick(FilterField::Artist | FilterField::AlbumArtist) if value.contains(';') => {
            rox_library::text_tags::paired(value, reading)
                .into_iter()
                .map(|(name, reading)| (name.to_string(), reading))
                .collect()
        }

        _ => vec![(value.to_string(), reading)],
    };
    let mut row = div().flex().flex_row().min_w_0().overflow_hidden();
    for (ix, (term, reading)) in terms.into_iter().enumerate() {
        if ix > 0 {
            row = row.child(
                div()
                    .flex_none()
                    .text_color(palette::text_muted())
                    .child("; "),
            );
        }
        let id = *next_id;
        *next_id += 1;
        let group = SharedString::from(format!("metadata-value-{id}"));
        let mark = query.mark(search, group.clone());
        let query = query.clone();
        let value = term.clone();
        row = row.child(
            div()
                .id(("metadata-value", id))
                .group(group)
                .min_w_0()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_XS)
                .cursor_pointer()
                .hover(|d| d.text_color(palette::accent()))
                .on_click(move |_, window, cx| query.find(search, &value, window, cx))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .child(panel::named(&term, reading, readings)),
                )
                .child(mark),
        );
    }
    row
}

fn copy_target(
    row: Div,
    label: SharedString,
    value: String,
    panel: &WeakEntity<MetadataPanel>,
) -> Div {
    let panel = panel.clone();
    row.on_mouse_down(MouseButton::Right, move |_: &MouseDownEvent, _, cx| {
        let Some(panel) = panel.upgrade() else { return };
        panel.update(cx, |panel, _| {
            panel.menu_field = Some((label.clone(), value.clone()));
        });
    })
}

/// The label column of the sheet display at its narrowest.
const SHEET_LABEL_W: f32 = 84.;

/// The label column of the table display at its narrowest.
const TABLE_LABEL_W: f32 = 110.;

/// Past this a label wraps at its spaces, so one long name can't take the row from its value.
const LABEL_MAX_W: f32 = 220.;

/// How wide the label column is for `labels`: the widest of them as `font` draws it at
/// `size`, between `floor` and `LABEL_MAX_W`. A fixed column broke the longer names of some
/// languages in the middle of a word.
fn label_width<'a>(
    labels: impl IntoIterator<Item = &'a SharedString>,
    floor: f32,
    (font, size, case): (&gpui::Font, Pixels, gpui::TextCase),
    window: &Window,
) -> Pixels {
    let widest = labels
        .into_iter()
        .map(|label| {
            let text = SharedString::from(case.apply(label).into_owned());
            let run = gpui::TextRun {
                len: text.len(),
                font: font.clone(),
                color: gpui::black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let line = window.text_system().shape_line(text, size, &[run], None);

            f32::from(line.width).ceil() + 2.
        })
        .fold(floor, f32::max);

    px(widest.min(LABEL_MAX_W.max(floor)))
}

/// What a value keeps of its row in a panel too narrow for both columns. The label column
/// gives way first, down to its floor.
const VALUE_MIN_W: f32 = 120.;

/// How far the label column's edge can be dragged either way.
const LABEL_DRAG_MIN: f32 = 40.;
const LABEL_DRAG_MAX: f32 = 480.;

/// The label column's edge on its way to a new width. It names its panel, since every
/// metadata panel hears a drag of this type.
struct LabelDrag(EntityId);

/// The label column as one list of rows draws it. `scope` keeps the grips of two lists in
/// one panel apart.
struct LabelCol {
    w: Pixels,
    scope: &'static str,
    panel: WeakEntity<MetadataPanel>,
}

impl LabelCol {
    /// The gap between a label and its value, which drags the column's edge. A double click
    /// hands the width back to the labels.
    fn grip(&self, ix: usize) -> Stateful<Div> {
        let panel = self.panel.clone();

        // Stretched on its own: a table row centres its cells, which would leave this no height.
        let mut grip = div().w(tokens::SPACE_SM).flex_none();
        grip.style().align_self = Some(gpui::AlignSelf::Stretch);

        grip.id((self.scope, ix))
            .cursor_col_resize()
            .on_drag(LabelDrag(self.panel.entity_id()), |_, _, _, cx| {
                cx.new(|_| gpui::Empty)
            })
            .on_click(move |event, _, cx| {
                if event.click_count() < 2 {
                    return;
                }

                panel
                    .update(cx, |panel, cx| {
                        panel.config.label_width = None;
                        cx.notify();
                    })
                    .ok();
            })
    }

    fn cell(&self, label: SharedString, floor: f32) -> Div {
        div()
            .w(self.w)
            .min_w(px(floor).min(self.w))
            .flex_shrink()
            .text_color(palette::text_muted())
            .child(label)
    }
}

fn field(ix: usize, label: impl Into<SharedString>, col: &LabelCol, value: Div) -> Div {
    div()
        .flex()
        .flex_row()
        .child(col.cell(label.into(), SHEET_LABEL_W))
        .child(col.grip(ix))
        .child(value.min_w(px(VALUE_MIN_W)))
}

fn table_row(
    ix: usize,
    (label, col): (impl Into<SharedString>, &LabelCol),
    value: Div,
    stripes: bool,
    borders: bool,
) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .px(tokens::SPACE_MD)
        .py(px(3.))
        .when(stripes && ix % 2 == 1, |d| {
            d.bg(palette::alpha(palette::bg_elevated(), 0x80))
        })
        .when(borders, |d| d.border_b_1().border_color(palette::border()))
        .child(col.cell(label.into(), TABLE_LABEL_W))
        .child(col.grip(ix))
        .child(value.min_w(px(VALUE_MIN_W)))
}

/// Not inside the scroll box: a percentage height resolves to nothing there.
fn scroll_frame(id: &'static str, align: Align, content: impl IntoElement) -> Stateful<Div> {
    div()
        .id(id)
        .w_full()
        .max_h_full()
        .flex_none()
        .overflow_y_scroll()
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .map(|d| match align {
                    Align::Left => d.items_start(),
                    Align::Center => d.items_center(),
                    Align::Right => d.items_end(),
                })
                .child(content),
        )
}

impl Render for MetadataPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_edit(window, cx);

        let chrome = self.config.chrome.clone();
        let focus = self.focus.clone();
        panel::themed(&chrome, || self.body(window, cx).track_focus(&focus))
    }
}

impl MetadataPanel {
    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let headerless = panel::draws_own_header(&self.tab_panel, cx.entity_id(), cx);

        let show_toggle = !self.config.chrome.hide_controls
            && !self.config.always_edit
            && (self.edit.is_some() || !self.edit_targets(cx).is_empty());

        let sheet = self
            .sheet_body(window, cx)
            .flex_1()
            .min_h_0()
            .capture_any_mouse_down(cx.listener(|this, event: &MouseDownEvent, _, _| {
                if event.button == MouseButton::Right {
                    this.menu_field = None;
                }
            }));
        let weak = cx.entity().downgrade();
        let sheet = sheet.context_menu(move |menu, window, cx| {
            let Some(this) = weak.upgrade() else {
                return menu;
            };

            let field = this.read(cx).menu_field.clone();
            let menu = match field {
                Some((label, value)) if !value.is_empty() => menu
                    .item(
                        PopupMenuItem::new(rox_i18n::t!(
                            "metadata-copy-field",
                            field = label.to_string()
                        ))
                        .icon(Icon::default().path(icons::COPY))
                        .on_click(move |_, window, cx| {
                            rox_panel_api::toast::copy(value.clone(), window, cx);
                        }),
                    )
                    .separator(),
                _ => menu,
            };
            this.update(cx, |this, cx| this.dropdown_menu(menu, window, cx))
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(palette::bg_root())
            .when(headerless && show_toggle, |d| d.child(self.toolbar(cx)))
            .child(sheet)
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let editing = self.edit.is_some();
        let weak = cx.entity().downgrade();
        div()
            .flex_none()
            .h(px(36.))
            .px(tokens::SPACE_SM)
            .flex()
            .flex_row()
            .items_center()
            .justify_end()
            .bg(palette::bg_toolbar())
            .border_b_1()
            .border_color(palette::border())
            .child(
                settings_ui::icon_button(icons::PENCIL, false, move |_, window, cx| {
                    let Some(this) = weak.upgrade() else { return };
                    this.update(cx, |this, cx| this.toggle_edit(window, cx));
                })
                .when(editing, |d| d.bg(palette::bg_control_active())),
            )
    }

    fn source_label(&mut self, key: &TrackKey) -> SharedString {
        let source = key.source.to_string();
        if let Some((held, label)) = &self.source_label
            && *held == source
        {
            return label.clone();
        }

        let label: SharedString = match key.origin() {
            Origin::Radio => rox_i18n::t!("metadata-source-radio"),

            Origin::Subsonic => match rox_library::cue::source_label(&source) {
                label if label == source => rox_i18n::t!("metadata-source-subsonic"),
                label => SharedString::from(label),
            },

            Origin::Plugin => SharedString::from(rox_library::cue::source_label(&source)),

            Origin::Unknown => rox_i18n::t!("metadata-source-unknown"),

            Origin::Local => SharedString::from(source.clone()),
        };
        self.source_label = Some((source, label.clone()));
        label
    }

    fn station_info(&self, key: &TrackKey, cx: &App) -> Option<rox_playback::StationInfo> {
        let player = self.state.player.read(cx);
        player
            .now_playing()
            .filter(|now| now.live && now.key == *key)?;

        player.station_info()
    }

    fn sheet_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let align = self.config.align;

        let root = justify_v(div().relative().flex().flex_col(), self.config.valign);

        if self.config.source == MetadataSource::Library && self.edit.is_none() {
            return self.library_sheet(root, window, cx);
        }
        if self.edit.is_none()
            && let Some(several) = self.several(cx)
        {
            return self.several_sheet(root, &several, window, cx);
        }

        let Some(key) = self
            .edit
            .as_ref()
            .and_then(|edit| edit.keys.first().cloned())
            .or_else(|| self.resolved_track(cx))
        else {
            return root.child(
                justify(div().w_full().flex_none().flex(), align)
                    .p(tokens::SPACE_MD)
                    .child(
                        div()
                            .text_color(palette::text_faint())
                            .child(rox_i18n::t!("content-no-track")),
                    ),
            );
        };

        let path = key.path.clone();
        let root = self.backdrop(root, &key, cx);

        // Editing, a shown field a tag backs is its input. Several tracks show those alone:
        // the first track's other values would read as every track's.
        let editing = self.edit.is_some();
        let several = self.edit.as_ref().is_some_and(|edit| edit.keys.len() > 1);
        let slot_of = |key: &str| {
            let edit = self.edit.as_ref()?;
            edit.slot_at(&written_field(key)?)
        };
        let slots: Vec<Option<usize>> = self.config.fields.iter().map(|key| slot_of(key)).collect();

        let from_file = |key: &String| key == "comment" || key.starts_with(TAG_PREFIX);
        let file_rows = !several
            && self
                .config
                .fields
                .iter()
                .zip(&slots)
                .any(|(key, slot)| slot.is_none() && from_file(key));
        let settling = self.settling(&key, cx);
        if file_rows && key.is_local() {
            self.ensure_file_tags(&key, cx);
        }
        let file_tags = held(&self.file_tags, &self.file_tags_pending, &key, settling).cloned();
        let file_pending = file_tags.is_none() && self.file_tags_pending.as_ref() == Some(&key);
        let file_value = |field: &Field| match &file_tags {
            Some(tags) => match tags.value(field) {
                "" => Value::Absent,
                value => Value::Text(value.to_string()),
            },
            None if file_pending => Value::Pending,
            None => Value::Absent,
        };

        let details = self.details_for(&key, cx).cloned();
        let title = details
            .as_ref()
            .map(|d| d.title.clone())
            .unwrap_or_else(|| {
                path.file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string())
            });

        let ids: Vec<i64> = details.iter().map(|d| d.track_id).collect();
        let query = Finds::of(&self.state, &ids, cx);
        let mut hit_id = 0usize;
        let weak = cx.entity().downgrade();

        let fields_on = self.config.fields.clone();
        let shown = |k: &str| fields_on.iter().any(|f| f == k);
        let global_rows = self.config.fields.iter().any(|k| k.starts_with("lastfm_"));
        if global_rows
            && let Some(d) = details.as_ref()
            && !d.artist.is_empty()
            && !d.title.is_empty()
        {
            self.ensure_stats(&key, d, cx);
        }
        let release_rows = fields_on.iter().any(|k| k.starts_with("mb_"));
        if release_rows
            && let Some(d) = details.as_ref()
            && !d.artist.is_empty()
            && !d.title.is_empty()
        {
            self.ensure_release(&key, d, cx);
        }
        let release = match held(&self.release, &self.release_pending, &key, settling) {
            Some(Some(facts)) => Stats::Have(facts.clone()),
            Some(None) => Stats::Miss,
            None if self.release_pending.as_ref() == Some(&key) => Stats::Pending,
            None => Stats::Miss,
        };
        let mb = |pick: &dyn Fn(&ReleaseFacts) -> String| match &release {
            Stats::Have(facts) => {
                let text = pick(facts);
                Some(if text.is_empty() {
                    Value::Absent
                } else {
                    Value::Text(text)
                })
            }
            Stats::Pending => Some(Value::Pending),
            Stats::Miss => Some(Value::Absent),
        };
        let facts_rows = ["size", "folder", "cover", "lyrics", "similar", "missing"]
            .iter()
            .any(|k| shown(k));
        if facts_rows {
            let track_id = details.as_ref().map_or(0, |d| d.track_id);
            self.ensure_facts(&key, track_id, shown("similar"), cx);
        }
        let facts = held(&self.facts, &self.facts_pending, &key, settling).cloned();
        let facts_pending = facts.is_none() && self.facts_pending.as_ref() == Some(&key);
        let fact = |pick: &dyn Fn(&Facts) -> Option<String>| match &facts {
            Some(facts) => Some(pick(facts).map_or(Value::Absent, Value::Text)),
            None if facts_pending => Some(Value::Pending),
            None => Some(Value::Absent),
        };
        let username = self.state.scrobbler.read(cx).username().to_string();
        let tempo = crate::settings::tempo_analysis();

        let stats = match held(&self.stats, &self.stats_pending, &key, settling) {
            Some(Some(stats)) => Stats::Have(stats.clone()),
            Some(None) => Stats::Miss,
            None if self.stats_pending.as_ref() == Some(&key) => Stats::Pending,
            None => Stats::Miss,
        };

        let global = |pick: &dyn Fn(&TrackStats) -> Option<String>| match &stats {
            Stats::Have(stats) => Some(pick(stats).map_or(Value::Absent, Value::Text)),
            Stats::Pending => Some(Value::Pending),
            Stats::Miss => Some(Value::Absent),
        };

        let registry = self::fields();
        let mut fields: Vec<FieldRow> = Vec::new();

        let remote = !key.is_local();
        for (shown, slot) in self.config.fields.iter().zip(&slots) {
            if slot.is_some() {
                fields.push(FieldRow {
                    label: SharedString::default(),
                    value: Value::Absent,
                    reading: String::new(),
                    search: None,
                    slot: *slot,
                });
                continue;
            }
            if several {
                continue;
            }

            if let Some(name) = shown.strip_prefix(TAG_PREFIX) {
                let value = file_value(&Field::Unknown(name.to_string()));
                if !(self.config.hide_empty && matches!(value, Value::Absent)) {
                    fields.push(FieldRow {
                        label: SharedString::from(name.to_string()),
                        value,
                        reading: String::new(),
                        search: None,
                        slot: None,
                    });
                }
                continue;
            }

            let Some(col) = registry.iter().find(|c| c.key == shown.as_str()) else {
                continue;
            };
            if remote && matches!(col.key, "added" | "modified" | "intake") {
                continue;
            }
            let value: Option<Value> = match col.key {
                "comment" => Some(file_value(&Field::Comment)),

                "lastfm_listeners" => global(&|s| {
                    (s.listeners > 0).then(|| rox_i18n::format::format_int(s.listeners as i64))
                }),
                "lastfm_plays" => global(&|s| {
                    (s.playcount > 0).then(|| rox_i18n::format::format_int(s.playcount as i64))
                }),
                "lastfm_tags" => match &stats {
                    Stats::Have(s) if !s.tags.is_empty() => {
                        let scope = match s.tags_scope.as_str() {
                            "album" => Some(rox_i18n::t!("metadata-tags-scope-album")),
                            "artist" => Some(rox_i18n::t!("metadata-tags-scope-artist")),
                            _ => None,
                        };
                        Some(Value::Tags(s.tags.clone(), scope))
                    }
                    Stats::Have(_) | Stats::Miss => Some(Value::Absent),
                    Stats::Pending => Some(Value::Pending),
                },

                "lastfm_user_plays" => global(&|s| {
                    s.user_plays
                        .filter(|_| !username.is_empty())
                        .map(|n| rox_i18n::format::format_int(n as i64))
                }),
                "lastfm_loved" => global(&|s| {
                    (!username.is_empty()).then(|| {
                        if s.loved {
                            rox_i18n::t!("metadata-loved-yes").to_string()
                        } else {
                            rox_i18n::t!("metadata-loved-no").to_string()
                        }
                    })
                }),
                "mb_label" => mb(
                    &|r| match (r.label.is_empty(), r.catalog_number.is_empty()) {
                        (false, false) => format!("{} ({})", r.label, r.catalog_number),
                        (false, true) => r.label.clone(),
                        (true, false) => r.catalog_number.clone(),
                        (true, true) => String::new(),
                    },
                ),
                "mb_country" => mb(&|r| r.country.clone()),
                "mb_date" => mb(&|r| r.release_date.clone()),
                "mb_first_release" => mb(&|r| r.first_release_date.clone()),
                "mb_isrc" => mb(&|r| r.isrc.clone()),
                "size" => fact(&|f| (f.size > 0).then(|| rox_core::fmt::fmt_bytes(f.size))),
                "folder" => path
                    .parent()
                    .map(|dir| Value::Text(dir.display().to_string())),
                "cover" => fact(&|f| {
                    f.cover.as_ref().map(|(file, (w, h))| {
                        let px = format!("{w}x{h}");
                        match file {
                            Some(file) => {
                                rox_i18n::t!("metadata-cover-folder", file = file.clone(), px = px)
                                    .to_string()
                            }
                            None => rox_i18n::t!("metadata-cover-embedded", px = px).to_string(),
                        }
                    })
                }),
                "lyrics" => fact(&|f| {
                    f.lyrics.map(|synced| {
                        if synced {
                            rox_i18n::t!("metadata-lyrics-synced").to_string()
                        } else {
                            rox_i18n::t!("metadata-lyrics-plain").to_string()
                        }
                    })
                }),
                "similar" => fact(&|f| {
                    (!f.similar.is_empty()).then(|| {
                        f.similar
                            .iter()
                            .map(|(artist, title)| format!("{title} ({artist})"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                }),

                "missing" => details.as_ref().map(|d| {
                    let Some(facts) = &facts else {
                        return if facts_pending {
                            Value::Pending
                        } else {
                            Value::Absent
                        };
                    };
                    let mut gaps: Vec<SharedString> = Vec::new();
                    if d.title.is_empty() {
                        gaps.push(rox_i18n::t!("info-item-title"));
                    }
                    if d.artist.is_empty() {
                        gaps.push(rox_i18n::t!("head-piece-artist"));
                    }
                    if d.album.is_empty() {
                        gaps.push(rox_i18n::t!("head-piece-album"));
                    }
                    if d.genre.is_empty() {
                        gaps.push(rox_i18n::t!("head-piece-genre"));
                    }
                    if d.year == 0 {
                        gaps.push(rox_i18n::t!("head-piece-year"));
                    }
                    if facts.cover.is_none() {
                        gaps.push(rox_i18n::t!("metadata-field-cover"));
                    }
                    if d.track_gain_db.is_none() {
                        gaps.push(rox_i18n::t!("metadata-field-gain-track"));
                    }
                    if tempo && d.bpm.is_none() {
                        gaps.push(rox_i18n::t!("columns-bpm"));
                    }
                    if facts.lyrics.is_none() {
                        gaps.push(rox_i18n::t!("metadata-field-lyrics"));
                    }
                    if gaps.is_empty() {
                        Value::Text(rox_i18n::t!("metadata-missing-none").to_string())
                    } else {
                        Value::Text(
                            gaps.iter()
                                .map(|g| g.to_string())
                                .collect::<Vec<_>>()
                                .join(", "),
                        )
                    }
                }),
                "file" => path
                    .file_name()
                    .map(|name| Value::Text(name.to_string_lossy().into_owned())),
                key => details.as_ref().and_then(|d| {
                    library_text(key, d).map(Value::Text).or_else(|| {
                        (!matches!(
                            key,
                            "title_sort"
                                | "artist_sort"
                                | "album_sort"
                                | "album_artist_sort"
                                | "album_artist"
                        ))
                        .then_some(Value::Absent)
                    })
                }),
            };
            if let Some(value) = value {
                if self.config.hide_empty && matches!(value, Value::Absent) {
                    continue;
                }
                fields.push(FieldRow {
                    label: col.label.clone(),
                    value,
                    reading: String::new(),
                    search: query_field(col.key),
                    slot: None,
                });
            }
        }

        if remote {
            let mut head: Vec<FieldRow> = vec![FieldRow {
                label: rox_i18n::t!("metadata-field-source"),
                value: Value::Text(self.source_label(&key).to_string()),
                reading: String::new(),
                search: None,
                slot: None,
            }];

            if let Some(info) = self.station_info(&key, cx) {
                for (label, value) in [
                    (rox_i18n::t!("metadata-field-station"), info.name),
                    (rox_i18n::t!("metadata-field-homepage"), info.homepage),
                ] {
                    let value = value.trim().to_string();
                    if value.is_empty() {
                        continue;
                    }
                    head.push(FieldRow {
                        label,
                        value: Value::Text(value),
                        reading: String::new(),
                        search: None,
                        slot: None,
                    });
                }
            }
            head.append(&mut fields);
            fields = head;
        }

        let artist = details
            .as_ref()
            .map(|d| d.artist.clone())
            .filter(|a| !a.is_empty());

        let title_reading = details
            .as_ref()
            .map(|d| d.title_sort.clone())
            .unwrap_or_default();
        let artist_reading = details
            .as_ref()
            .map(|d| d.artist_sort.clone())
            .unwrap_or_default();
        let title_field = details.as_ref().and_then(|_| query_field("title"));
        let track_id = details.as_ref().map(|d| d.track_id);

        // Rows something filled that aren't among the shown fields, so a fill is never unseen.
        let filled: Vec<usize> = self
            .edit
            .as_ref()
            .map(|edit| {
                edit.slots
                    .iter()
                    .enumerate()
                    .filter(|(_, slot)| !slot.listed)
                    .filter(|(_, slot)| {
                        let value = slot.input.read(cx).value();
                        !value.is_empty() && value.as_ref() != slot.loaded.as_str()
                    })
                    .map(|(ix, _)| ix)
                    .collect()
            })
            .unwrap_or_default();
        let head_slot = |field: Field| self.edit.as_ref().and_then(|edit| edit.slot_at(&field));
        let (title_slot, artist_slot) = (head_slot(Field::Title), head_slot(Field::Artist));
        let slot_row = |slot: usize| FieldRow {
            label: SharedString::default(),
            value: Value::Absent,
            reading: String::new(),
            search: None,
            slot: Some(slot),
        };

        let table = self.config.display == MetadataDisplay::Table;
        let mut rows: Vec<FieldRow> = Vec::new();
        match (editing, title_slot) {
            (true, Some(slot)) => rows.push(slot_row(slot)),

            // Several tracks have no one title.
            (true, None) => {}

            (false, _) if table => rows.push(FieldRow {
                label: rox_i18n::t!("info-item-title"),
                value: Value::Text(title.clone()),
                reading: title_reading.clone(),
                search: title_field,
                slot: None,
            }),

            (false, _) => {}
        }
        match (editing, artist_slot, &artist) {
            (true, Some(slot), _) => rows.push(slot_row(slot)),

            (false, _, Some(artist)) if table => rows.push(FieldRow {
                label: rox_i18n::t!("head-piece-artist"),
                value: Value::Text(artist.clone()),
                reading: artist_reading.clone(),
                search: query_field("artist"),
                slot: None,
            }),

            _ => {}
        }
        rows.extend(fields);
        rows.extend(filled.into_iter().map(slot_row));

        let (stripes, borders) = (self.config.stripes, self.config.row_borders);
        let cells: Vec<(SharedString, Div, Option<String>)> = rows
            .into_iter()
            .map(|row| match row.slot {
                Some(slot) => {
                    let (label, cell) = self.slot_cell(slot, cx);
                    (label, cell, None)
                }

                None => {
                    let cell = row.cell(Some(&query), &mut hit_id, !settling);
                    (row.label.clone(), cell, Some(row.value.text()))
                }
            })
            .collect();

        let labels = cells.iter().map(|(label, _, _)| label);
        let col = self.label_col(labels, "metadata-label-grip", window, cx);
        let label_w = col.w;
        let rows: Vec<Div> = cells
            .into_iter()
            .enumerate()
            .map(|(ix, (label, cell, value))| {
                let element = match table {
                    true => table_row(ix, (label.clone(), &col), cell, stripes, borders),
                    false => field(ix, label.clone(), &col, cell),
                };

                match value {
                    Some(value) => copy_target(element, label, value, &weak),
                    None => element,
                }
            })
            .collect();

        let stored = (!several).then(|| {
            let shape = (table, label_w, settling);
            self.stored_section(track_id, shape, &weak, window, cx)
        });
        let foot = self.edit_foot(table, cx).or_else(|| {
            // Only where a form was due: a panel that never edits has nothing to explain.
            let count = self.too_many(cx).filter(|_| self.config.always_edit)?;
            let note = rox_i18n::t!("metadata-edit-too-many", count = count as u64);

            Some(
                div()
                    .mt(tokens::SPACE_XS)
                    .when(table, |d| d.px(tokens::SPACE_MD))
                    .text_color(palette::text_muted())
                    .child(note),
            )
        });
        let escape = cx.listener(|this, event: &KeyDownEvent, _, cx| {
            if event.keystroke.key != "escape" {
                return;
            }
            cx.stop_propagation();
            this.close_edit(cx);
        });

        if table {
            return root.child(
                div()
                    .id("metadata-table")
                    .w_full()
                    .max_h_full()
                    .flex_none()
                    .overflow_y_scroll()
                    .child(
                        Self::follows_label_drag(div(), cx)
                            .w_full()
                            .flex()
                            .flex_col()
                            .py(tokens::SPACE_XS)
                            .when(editing, |d| {
                                d.key_context("SearchInput").on_key_down(escape)
                            })
                            .children(rows)
                            .children(foot)
                            .children(stored),
                    ),
            );
        }

        let title_cell = (!editing).then(|| {
            let cell = value_cell(
                &title,
                &title_reading,
                title_field,
                Some(&query),
                &mut hit_id,
            )
            .text_lg()
            .text_color(palette::text_bright())
            .max_w_full();

            copy_target(cell, rox_i18n::t!("info-item-title"), title.clone(), &weak)
        });
        let artist_cell = artist.filter(|_| !editing).map(|artist| {
            let cell = value_cell(
                &artist,
                &artist_reading,
                query_field("artist"),
                Some(&query),
                &mut hit_id,
            )
            .text_color(palette::text_muted())
            .max_w_full();
            copy_target(cell, rox_i18n::t!("head-piece-artist"), artist, &weak)
        });
        let sheet = Self::follows_label_drag(div(), cx)
            .max_w_full()
            .min_w_0()
            .p(tokens::SPACE_MD)
            .flex()
            .flex_col()
            .gap(px(2.))
            // An input takes the width it's given, where a value takes its own. A wider label
            // column adds to the cap, so longer labels don't come out of the inputs.
            .when(editing, |d| {
                d.w_full()
                    .max_w(px(420.) + label_w - px(SHEET_LABEL_W))
                    .key_context("SearchInput")
                    .on_key_down(escape)
            })
            .children(title_cell)
            .children(artist_cell)
            .when(!rows.is_empty(), |d| {
                d.child(
                    div()
                        .when(!editing, |d| d.mt(tokens::SPACE_MD))
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .children(rows),
                )
            })
            .children(foot)
            .children(stored);

        root.child(scroll_frame("metadata-sheet", align, sheet))
    }

    fn library_sheet(&mut self, root: Div, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let align = self.config.align;
        let display = self.config.display;
        let stripes = self.config.stripes;
        let borders = self.config.row_borders;
        self.ensure_library_bytes(cx);
        let bytes = self.library_bytes.filter(|&bytes| bytes > 0);
        let Some(totals) = self.library_totals(cx) else {
            return root.child(
                justify(div().w_full().flex_none().flex(), align)
                    .p(tokens::SPACE_MD)
                    .child(
                        div()
                            .text_color(palette::text_faint())
                            .child(rox_i18n::t!("metadata-no-library")),
                    ),
            );
        };
        let mut fields: Vec<(gpui::SharedString, String)> = vec![
            (
                rox_i18n::t!("head-piece-tracks"),
                rox_i18n::format::format_int(totals.tracks as i64),
            ),
            (
                rox_i18n::t!("status-item-albums"),
                rox_i18n::format::format_int(totals.albums as i64),
            ),
            (
                rox_i18n::t!("status-item-artists"),
                rox_i18n::format::format_int(totals.artists as i64),
            ),
            (
                rox_i18n::t!("content-total-genres"),
                rox_i18n::format::format_int(totals.genres as i64),
            ),
            (
                rox_i18n::t!("content-total-time"),
                format!(
                    "{} ({})",
                    crate::group_head::fmt_total(totals.total_ms),
                    rox_core::fmt::fmt_span(totals.total_ms / 1000)
                ),
            ),
            (
                rox_i18n::t!("status-item-plays"),
                rox_i18n::format::format_int(totals.plays as i64),
            ),
        ];

        // Between the running time and the plays, once the sum is in.
        if let Some(bytes) = bytes {
            let at = fields.len() - 1;
            fields.insert(
                at,
                (
                    rox_i18n::t!("metadata-field-size"),
                    rox_core::fmt::fmt_bytes(bytes),
                ),
            );
        }
        let mut hit_id = 0usize;
        let labels = fields.iter().map(|(label, _)| label);
        let col = self.label_col(labels, "metadata-label-grip", window, cx);
        if display == MetadataDisplay::Table {
            let rows: Vec<Div> = fields
                .into_iter()
                .enumerate()
                .map(|(ix, (label, value))| {
                    let cell = value_cell(&value, "", None, None, &mut hit_id);
                    table_row(ix, (label, &col), cell, stripes, borders)
                })
                .collect();
            return root.child(
                div()
                    .id("metadata-table")
                    .w_full()
                    .max_h_full()
                    .flex_none()
                    .overflow_y_scroll()
                    .child(
                        Self::follows_label_drag(div(), cx)
                            .w_full()
                            .flex()
                            .flex_col()
                            .py(tokens::SPACE_XS)
                            .children(rows),
                    ),
            );
        }
        let title_cell = value_cell(
            &rox_i18n::t!("panel-title-library"),
            "",
            None,
            None,
            &mut hit_id,
        )
        .text_lg()
        .text_color(palette::text_bright())
        .max_w_full();
        let rows: Vec<Div> = fields
            .into_iter()
            .enumerate()
            .map(|(ix, (label, value))| {
                let cell = value_cell(&value, "", None, None, &mut hit_id);
                field(ix, label, &col, cell)
            })
            .collect();
        let sheet = Self::follows_label_drag(div(), cx)
            .max_w_full()
            .min_w_0()
            .p(tokens::SPACE_MD)
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(title_cell)
            .child(
                div()
                    .mt(tokens::SPACE_MD)
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .children(rows),
            );
        root.child(scroll_frame("metadata-sheet", align, sheet))
    }

    /// A form row's label and its input, as a row's value.
    fn slot_cell(&self, slot: usize, cx: &mut Context<Self>) -> (SharedString, Div) {
        let Some(edit) = &self.edit else {
            return (SharedString::default(), div());
        };
        let slot = &edit.slots[slot];
        // A form that only just turned to its tracks keeps its rows live: greying them for
        // the few frames a read takes is a flash on every track.
        let unread = edit.baselines.is_none() && !edit.fresh;
        let held = unread || edit.closing || (edit.saving && edit.explicit());

        let cell = div().flex_1().min_w_0();
        let cell = match slot.field {
            Field::Rating => cell.child(self.rating_cell(&slot.input, held, cx)),
            _ => cell.child(Input::new(&slot.input).small().disabled(held)),
        };
        (slot.label.clone(), cell)
    }

    /// The rating as stars to press. The row's input holds the value as the writer takes it,
    /// so the rest of the form treats it as any other row.
    fn rating_cell(&self, input: &Entity<InputState>, held: bool, cx: &mut Context<Self>) -> Div {
        let current = rating::parse_display(input.read(cx).value().trim()).unwrap_or(0);
        if held {
            return crate::rating_ui::shown(current);
        }

        let weak = cx.entity().downgrade();
        let input = input.clone();
        let key = input.entity_id().as_u64();
        crate::rating_ui::control(key, current, move |value, window, cx| {
            let text = match value {
                0 => String::new(),
                value => rating::display(value),
            };
            input.update(cx, |input, cx| input.set_value(text, window, cx));

            // Nothing loses focus when a star is pressed.
            weak.update(cx, |this, cx| this.autosave(window, cx)).ok();
        })
    }

    /// What sits under the form's rows: how many tracks it edits, a note or an error, and the
    /// buttons of a form that waits to be saved. None outside an edit, or when there's nothing
    /// to say.
    fn edit_foot(&self, table: bool, cx: &mut Context<Self>) -> Option<Div> {
        let edit = self.edit.as_ref()?;
        let line = |text: SharedString| div().text_color(palette::text_muted()).child(text);

        let tracks = (edit.keys.len() > 1).then(|| {
            line(rox_i18n::t!(
                "metadata-edit-tracks",
                count = edit.keys.len() as u64
            ))
        });
        let note = edit.note.clone().map(line);
        let error = edit.error.clone().map(line);

        let waiting = edit.baselines.is_none();
        let buttons = edit.explicit().then(|| {
            let single = edit.keys.len() == 1;

            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(tokens::SPACE_SM)
                .child(settings_ui::small_button(
                    rox_i18n::t!("metadata-edit-save"),
                    icons::CHECK,
                    edit.saving || edit.closing || waiting,
                    cx.listener(|this, _, window, cx| this.save_edit(window, cx)),
                ))
                .child(settings_ui::small_button(
                    rox_i18n::t!("bake-cancel"),
                    icons::CLOSE,
                    edit.saving || edit.closing,
                    cx.listener(|this, _, _, cx| this.close_edit(cx)),
                ))
                .when(single, |d| {
                    d.child(settings_ui::small_button(
                        rox_i18n::t!("metadata-romanize"),
                        icons::GLOBE,
                        edit.saving || edit.closing || waiting,
                        cx.listener(|this, _, window, cx| this.fill_romanize(window, cx)),
                    ))
                })
        });

        if tracks.is_none() && note.is_none() && error.is_none() && buttons.is_none() {
            return None;
        }

        Some(
            div()
                .mt(tokens::SPACE_XS)
                .when(table, |d| d.px(tokens::SPACE_MD))
                .flex()
                .flex_col()
                .gap(tokens::SPACE_XS)
                .children(tracks)
                .children(note)
                .children(error)
                .children(buttons),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Baseline, Details, Fill, FormFor, MetadataConfig, MetadataSource, Refused, Typed, Value,
        builtin_presets, changes_for, custom_key, fields, form_rows, placed, shared_field,
        shared_text, shared_value, sort_fill, sort_targets,
    };
    use crate::panel;
    use rox_library::writer::Field;
    use rox_romanize::Reading;

    fn track(title: &str, artist: &str, album_artist: &str, year: u16) -> Details {
        Details {
            title: title.into(),
            artist: artist.into(),
            album_artist: album_artist.into(),
            album: "Dusk".into(),
            year,
            ..Details::default()
        }
    }

    #[test]
    fn several_tracks_show_what_they_share_and_mark_what_they_dont() {
        let tracks = [
            track("Dusk", "Andrew Hulshult", "Andrew Hulshult", 2018),
            track("Bleeding Out", "Guest", "Andrew Hulshult", 2018),
        ];

        assert!(matches!(shared_text("album", &tracks), Value::Text(album) if album == "Dusk"));
        assert!(matches!(shared_text("year", &tracks), Value::Text(year) if year == "2018"));
        assert!(matches!(shared_text("title", &tracks), Value::Mixed));
        assert!(matches!(shared_text("artist", &tracks), Value::Mixed));

        // One track's sheet would hide the first album artist as a repeat of its artist.
        assert!(matches!(
            shared_text("album_artist", &tracks),
            Value::Text(name) if name == "Andrew Hulshult"
        ));

        assert!(matches!(shared_text("genre", &tracks), Value::Absent));
        assert!(matches!(shared_text("album", &[]), Value::Absent));
    }

    #[test]
    fn a_field_that_is_one_tracks_own_stays_off_a_sheet_of_several() {
        for key in [
            "file",
            "comment",
            "tag:MOOD",
            "lastfm_plays",
            "mb_label",
            "last_played",
        ] {
            assert!(!shared_field(key), "{key}");
        }
        for key in ["album", "genre", "year", "rating", "duration", "mood"] {
            assert!(shared_field(key), "{key}");
        }
    }

    /// One track that is a file of its own, in a format that takes every row.
    const ONE_FILE: FormFor = FormFor {
        several: false,
        in_file: true,
        tempo: true,
    };

    fn baseline(fields: &[(Field, &str)], extra: &[(&str, &str)]) -> Baseline {
        Baseline {
            fields: fields
                .iter()
                .map(|(field, value)| (field.clone(), value.to_string()))
                .collect(),
            extra: extra
                .iter()
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .collect(),
        }
    }

    fn typed(field: Field, value: &str, loaded: &str) -> Typed {
        Typed {
            field,
            value: value.into(),
            loaded: loaded.into(),
        }
    }

    #[test]
    fn only_the_moved_sort_field_writes() {
        let held = baseline(
            &[
                (Field::Artist, "米津玄師"),
                (Field::ArtistSort, "Yonezu, Kenshi"),
            ],
            &[],
        );
        let rows = |album_artist_sort: &str, artist_sort: &str| {
            vec![
                typed(Field::Artist, "米津玄師", "米津玄師"),
                typed(Field::ArtistSort, artist_sort, "Yonezu, Kenshi"),
                typed(Field::AlbumArtistSort, album_artist_sort, ""),
            ]
        };

        assert!(changes_for(&rows("", "Yonezu, Kenshi"), &held).is_empty());

        let changes = changes_for(&rows("Yonezu, Kenshi", "Yonezu, Kenshi"), &held);
        assert!(changes.len() == 1);
        assert!(changes[0].field == Field::AlbumArtistSort);
        assert!(changes[0].value.as_deref() == Some("Yonezu, Kenshi"));

        let changes = changes_for(&rows("", ""), &held);
        assert!(changes.len() == 1);
        assert!(changes[0].field == Field::ArtistSort);
        assert!(changes[0].value.is_none());
    }

    #[test]
    fn a_row_shared_by_several_tracks_writes_only_where_it_differs() {
        let first = baseline(&[(Field::Genre, "Rock"), (Field::Album, "One")], &[]);
        let second = baseline(&[(Field::Genre, "Pop"), (Field::Album, "One")], &[]);
        let both = [first.clone(), second.clone()];

        assert!(shared_value(&Field::Album, &both) == ("One".to_string(), false));
        assert!(shared_value(&Field::Genre, &both) == (String::new(), true));

        // The genres differ and nothing was typed: each track keeps its own.
        let untouched = [
            typed(Field::Genre, "", ""),
            typed(Field::Album, "One", "One"),
        ];
        assert!(changes_for(&untouched, &first).is_empty());
        assert!(changes_for(&untouched, &second).is_empty());

        // Typed, it goes to the track that doesn't already hold it.
        let rock = [typed(Field::Genre, "Rock", "")];
        assert!(changes_for(&rock, &first).is_empty());
        let changes = changes_for(&rock, &second);
        assert!(changes.len() == 1 && changes[0].value.as_deref() == Some("Rock"));
    }

    #[test]
    fn a_custom_tag_reads_and_writes_as_the_file_spells_it() {
        let mood = Field::Unknown("MOOD".into());
        let held = baseline(&[], &[("Mood", "Calm")]);
        let bare = baseline(&[], &[]);

        assert!(held.value(&mood) == "Calm");
        assert!(bare.value(&mood).is_empty());

        let rows = [typed(mood.clone(), "Tense", "Calm")];
        assert!(changes_for(&rows, &held)[0].field == Field::Unknown("Mood".into()));
        assert!(changes_for(&rows, &bare)[0].field == mood);

        let mut after = held.clone();
        after.apply(&changes_for(&rows, &held));
        assert!(after.value(&mood) == "Tense");
        after.apply(&changes_for(&[typed(mood.clone(), "", "Tense")], &after));
        assert!(after.extra.is_empty());
    }

    #[test]
    fn a_rating_and_a_tempo_join_the_form_where_the_file_takes_them() {
        let shown = ["rating".to_string(), "bpm".to_string()];
        let has = |tracks: FormFor, field: Field| {
            form_rows(&shown, tracks)
                .iter()
                .any(|row| row.field == field)
        };

        assert!(has(ONE_FILE, Field::Rating));
        assert!(has(ONE_FILE, Field::Tempo));

        // Several tracks can share a rating and a tempo.
        let several = FormFor {
            several: true,
            ..ONE_FILE
        };
        assert!(has(several, Field::Rating) && has(several, Field::Tempo));

        // A format that refuses a tempo keeps the rating.
        let no_tempo = FormFor {
            tempo: false,
            ..ONE_FILE
        };
        assert!(has(no_tempo, Field::Rating) && !has(no_tempo, Field::Tempo));

        // A cue sheet has a line for neither.
        let cue = FormFor {
            in_file: false,
            ..ONE_FILE
        };
        assert!(!has(cue, Field::Rating) && !has(cue, Field::Tempo));
    }

    #[test]
    fn the_form_follows_the_shown_fields() {
        let shown: Vec<String> = ["genre", "bitrate", "tag:MOOD", "album", "comment"]
            .iter()
            .map(|key| key.to_string())
            .collect();
        let listed = |several, in_file| -> Vec<Field> {
            form_rows(
                &shown,
                FormFor {
                    several,
                    in_file,
                    tempo: true,
                },
            )
            .into_iter()
            .filter(|row| row.listed)
            .map(|row| row.field)
            .collect()
        };

        // The title and artist lead, then each shown field a tag backs, in the order shown.
        assert!(
            listed(false, true)
                == [
                    Field::Title,
                    Field::Artist,
                    Field::Genre,
                    Field::Unknown("MOOD".into()),
                    Field::Album,
                    Field::Comment,
                ]
        );
        // Several tracks have no one title, and a cue sheet no line for a custom tag.
        assert!(!listed(true, true).contains(&Field::Title));
        assert!(!listed(false, false).contains(&Field::Unknown("MOOD".into())));

        // The sort names ride along unlisted, for the romanize fill.
        let rows = form_rows(&shown, ONE_FILE);
        let unlisted = rows.iter().filter(|row| !row.listed).count();
        assert!(unlisted == 4);
        let several = form_rows(
            &shown,
            FormFor {
                several: true,
                ..ONE_FILE
            },
        );
        assert!(several.iter().all(|row| row.field != Field::TitleSort));
    }

    #[test]
    fn a_dragged_field_lands_above_the_one_it_is_dropped_on() {
        let fields: Vec<String> = ["album", "genre", "tag:MOOD", "year"]
            .iter()
            .map(|key| key.to_string())
            .collect();
        let order = |key: &str, before: Option<&str>| placed(&fields, key, before).join(" ");

        assert!(order("year", Some("album")) == "year album genre tag:MOOD");
        assert!(order("album", Some("tag:MOOD")) == "genre album tag:MOOD year");
        assert!(order("genre", None) == "album tag:MOOD year genre");

        // Dropped on itself, or naming a field that isn't shown, nothing moves.
        assert!(order("genre", Some("genre")) == fields.join(" "));
        assert!(order("genre", Some("bitrate")) == fields.join(" "));
        assert!(order("bitrate", Some("album")) == fields.join(" "));
    }

    #[test]
    fn a_custom_tag_is_added_once_and_never_over_a_field() {
        let shown = vec!["genre".to_string(), "tag:Mood".to_string()];

        assert!(custom_key(" Situation ", &shown).as_deref() == Ok("tag:Situation"));
        assert!(custom_key("MOOD", &shown) == Err(Refused::Shown));
        assert!(custom_key("  ", &shown) == Err(Refused::Empty));
        assert!(custom_key("Album Artist", &shown) == Err(Refused::Owned));
        assert!(custom_key("TRACKNUMBER", &shown) == Err(Refused::Owned));
    }

    #[test]
    fn stored_rows_leave_out_the_empty_and_name_each_value() {
        use rox_library::store::StoredTags;
        use rox_library::text_tags::TextTag;

        assert!(super::stored_rows(&StoredTags::default()).is_empty());

        let tags = StoredTags {
            texts: vec![
                (TextTag::Movement, "Adagio".into()),
                (TextTag::ReleaseId, "rel-id".into()),
            ],
            movement_no: 2,
            compilation: Some(true),
        };
        let rows: Vec<(String, String)> = super::stored_rows(&tags)
            .into_iter()
            .map(|(label, value)| (label.to_string(), value))
            .collect();
        assert_eq!(
            rows,
            [
                ("Movement".to_string(), "Adagio".to_string()),
                ("Movement number".to_string(), "2".to_string()),
                ("MusicBrainz release".to_string(), "rel-id".to_string()),
                ("Compilation".to_string(), "Yes".to_string()),
            ]
        );

        let numbered = StoredTags {
            movement_no: 4,
            ..StoredTags::default()
        };
        assert_eq!(
            super::stored_rows(&numbered).len(),
            1,
            "a number with no name still shows"
        );
    }

    #[test]
    fn the_fields_menu_groups_every_row_once() {
        use crate::track_ui::track_columns::{ColumnGroup, grouped};

        let all = fields();
        let lines = grouped(fields(), |col| col.group);
        let listed: usize = lines.iter().map(|(_, cols)| cols.len()).sum();
        assert_eq!(listed, all.len());

        for (group, cols) in &lines {
            for col in cols {
                let online = col.key.starts_with("mb_") || col.key.starts_with("lastfm_");
                assert_eq!(*group == ColumnGroup::Online, online, "{}", col.key);
            }
        }
    }

    #[test]
    fn each_shown_text_tag_has_an_opt_in_row_that_searches_by_its_name() {
        use rox_library::text_tags::TextTag;

        let keys: Vec<&str> = fields().iter().map(|col| col.key).collect();
        let after = keys.iter().position(|&key| key == "original_date").unwrap();
        let texts: Vec<&str> = TextTag::SHOWN.iter().map(|tag| tag.column()).collect();
        assert_eq!(keys[after + 1..after + 1 + texts.len()], texts[..]);

        for tag in TextTag::SHOWN {
            let column = fields()
                .into_iter()
                .find(|col| col.key == tag.column())
                .unwrap();
            assert!(
                !column.default_on,
                "{tag:?}: a saved or stock layout gains no row"
            );
            assert!(matches!(
                super::query_field(tag.column()),
                Some(super::Search::Term(name)) if name == tag.query_name()
            ));
        }
    }

    #[test]
    fn the_composer_edits_and_shows_like_the_genre() {
        let held = baseline(&[(Field::Composer, "Clara Schumann")], &[]);
        let rows = form_rows(&["composer".to_string()], ONE_FILE);
        assert!(
            rows.iter()
                .any(|row| row.listed && row.field == Field::Composer),
            "the composer is in the form once it's shown"
        );
        assert!(held.value(&Field::Composer) == "Clara Schumann");

        let same = [typed(Field::Composer, "Clara Schumann", "Clara Schumann")];
        assert!(changes_for(&same, &held).is_empty());

        let both = "Clara Schumann; Robert Schumann";
        let changes = changes_for(&[typed(Field::Composer, both, "Clara Schumann")], &held);
        assert!(changes.len() == 1);
        assert!(changes[0].field == Field::Composer);

        let column = fields()
            .into_iter()
            .find(|col| col.key == "composer")
            .unwrap();
        assert!(!column.default_on, "a saved or stock layout gains no row");
        assert!(matches!(
            super::query_field("composer"),
            Some(super::Search::Term("composer"))
        ));
    }

    #[test]
    fn sort_names_show_outside_the_edit_form() {
        for key in [
            "title_sort",
            "artist_sort",
            "album_artist_sort",
            "album_sort",
        ] {
            assert!(fields().iter().any(|col| col.key == key), "{key}");
        }
        for field in [
            Field::TitleSort,
            Field::ArtistSort,
            Field::AlbumArtistSort,
            Field::AlbumSort,
        ] {
            // In the form whatever is shown, so a fill always has somewhere to land.
            assert!(
                form_rows(&[], ONE_FILE)
                    .iter()
                    .any(|row| row.field == field)
            );
        }
    }

    #[test]
    fn projection_extras_have_fields() {
        for key in [
            "bpm",
            "gain_track",
            "gain_album",
            "added",
            "modified",
            "intake",
        ] {
            assert!(fields().iter().any(|col| col.key == key), "{key}");
        }
    }

    #[test]
    fn track_sources_read_unchanged() {
        let config: MetadataConfig = serde_json::from_str(r#"{"source": "selected"}"#).unwrap();
        assert!(config.source == MetadataSource::Selected);

        let config: MetadataConfig = serde_json::from_str("{}").unwrap();
        assert!(config.source == MetadataSource::Playing);

        let config: MetadataConfig = serde_json::from_str(r#"{"source": "library"}"#).unwrap();
        assert!(config.source == MetadataSource::Library);
    }

    #[test]
    fn romanize_fills_only_the_empty_sort_inputs() {
        assert_eq!(
            sort_fill("レモン", "", "", Reading::Auto, None),
            Fill::Value("Remon".to_string())
        );

        assert_eq!(
            sort_fill("レモン", "Lemon", "", Reading::Auto, None),
            Fill::Leave
        );
        assert_eq!(
            sort_fill("レモン", "Lemon", "remon", Reading::Auto, None),
            Fill::Leave
        );

        assert_eq!(sort_fill("Lemon", "", "", Reading::Auto, None), Fill::Leave);
        assert_eq!(
            sort_fill("The Beatles", "", "Beatles, The", Reading::Auto, None),
            Fill::Leave
        );

        assert_eq!(
            sort_fill("米津玄師", "", "Yonezu, Kenshi", Reading::Japanese, None),
            Fill::Value("Yonezu, Kenshi".to_string())
        );

        assert_eq!(
            sort_fill("米津玄師", "", "", Reading::Japanese, None),
            Fill::NeedsDictionary
        );
    }

    #[test]
    fn romanize_covers_the_four_sort_fields() {
        let targets = sort_targets(None);
        for (sort, base, stored) in &targets {
            let rows = form_rows(&["album".to_string(), "album_artist".to_string()], ONE_FILE);
            assert!(rows.iter().any(|row| row.field == *sort), "{sort:?}");
            assert!(rows.iter().any(|row| row.field == *base), "{base:?}");
            assert!(stored.is_empty());
        }
        for field in [
            Field::TitleSort,
            Field::ArtistSort,
            Field::AlbumSort,
            Field::AlbumArtistSort,
        ] {
            assert!(targets.iter().any(|(sort, _, _)| *sort == field));
        }
    }

    #[test]
    fn the_copy_entry_carries_the_rows_label() {
        let label = rox_i18n::t!("info-item-title");
        let entry = rox_i18n::t!("metadata-copy-field", field = label.to_string());
        assert!(
            entry.contains(label.as_ref()),
            "{entry} should name {label}"
        );
        assert!(entry.as_ref() != label.as_ref());
    }

    #[test]
    fn builtin_presets_round_trip_through_the_dump() {
        let presets = builtin_presets();
        let keys: std::collections::HashSet<_> = presets.iter().map(|(key, _)| *key).collect();
        assert_eq!(keys.len(), presets.len());

        for (key, config) in presets {
            let info = rox_dock::PanelInfo::panel(serde_json::to_value(&config).unwrap());
            let back: MetadataConfig = panel::config_from_info(&info);

            assert!(back.source == config.source, "{key}");
            assert!(back.align == config.align, "{key}");
            assert!(back.valign == config.valign, "{key}");
            assert_eq!(back.cover, config.cover, "{key}");
            assert_eq!(back.cover_opacity, config.cover_opacity, "{key}");
            assert_eq!(back.hide_empty, config.hide_empty, "{key}");
            assert!(back.display == config.display, "{key}");
            assert_eq!(back.stripes, config.stripes, "{key}");
            assert_eq!(back.row_borders, config.row_borders, "{key}");
            assert_eq!(back.fields, config.fields, "{key}");
            assert!(back.chrome.title.is_none(), "{key}");

            for field in &config.fields {
                assert!(
                    fields().iter().any(|col| col.key == field),
                    "{key}: {field}"
                );
            }
        }
    }
}
