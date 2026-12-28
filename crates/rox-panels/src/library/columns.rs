use std::collections::{BTreeMap, HashMap};
use std::sync::{LazyLock, Mutex};

use gpui::{SharedString, px};
use gpui_component::table::{Column, ColumnSort};
use rox_library::extra_tags::ExtraTag;
use rox_library::order::{Kind, Order, offers};
use rox_library::projection::{Projection, SortKey};
use rox_library::text_tags::TextTag;
use rox_library::view::CollapseState;
use rox_panel_kit::config::{default_true, is_false, is_true};
use serde::{Deserialize, Serialize};

use crate::group_head::{self, ArtSide, HeadPiece, Headers, TileFace};
use crate::panel::{PanelChrome, dedup};
use crate::query::shared_query::QuerySource;
use crate::settings::GainModeSetting;
use crate::track_ui::track_columns::ColumnGroup;

pub struct ColumnDef {
    pub key: &'static str,
    pub label: &'static str,
    pub default_width: f32,
    pub right: bool,
    pub default_on: bool,
    pub sort: SortKey,
    pub group: ColumnGroup,
}

/// Adding one is an entry here plus its arm in `TrackTable::render_td`. The shown text tags'
/// columns come from their table.
pub fn columns() -> &'static [ColumnDef] {
    static CACHE: std::sync::Mutex<Option<(usize, &'static [ColumnDef])>> =
        std::sync::Mutex::new(None);
    let wording = rox_i18n::wording();
    let mut cache = CACHE.lock().unwrap();
    if let Some((cached_wording, cached_columns)) = *cache
        && cached_wording == wording
    {
        return cached_columns;
    }
    let mut built: Vec<ColumnDef> = vec![
        ColumnDef {
            key: "cover",
            label: rox_i18n::t_static("columns-cover"),
            default_width: 36.,
            right: false,
            default_on: false,
            sort: SortKey::TrackNo,
            group: ColumnGroup::Basics,
        },
        ColumnDef {
            key: "track",
            label: "#",
            default_width: 44.,
            right: true,
            default_on: true,
            sort: SortKey::TrackNo,
            group: ColumnGroup::Basics,
        },
        ColumnDef {
            key: "title",
            label: rox_i18n::t_static("info-item-title"),
            default_width: 420.,
            right: false,
            default_on: true,
            sort: SortKey::Title,
            group: ColumnGroup::Basics,
        },
        ColumnDef {
            key: "title_sort",
            label: rox_i18n::t_static("columns-title-sort"),
            default_width: 420.,
            right: false,
            default_on: false,
            sort: SortKey::TitleSort,
            group: ColumnGroup::SortNames,
        },
        ColumnDef {
            key: "artist",
            label: rox_i18n::t_static("head-piece-artist"),
            default_width: 220.,
            right: false,
            default_on: true,
            sort: SortKey::Artist,
            group: ColumnGroup::Basics,
        },
        ColumnDef {
            key: "artist_sort",
            label: rox_i18n::t_static("columns-artist-sort"),
            default_width: 220.,
            right: false,
            default_on: false,
            sort: SortKey::ArtistSort,
            group: ColumnGroup::SortNames,
        },
        ColumnDef {
            key: "album_artist",
            label: rox_i18n::t_static("filter-field-album-artist"),
            default_width: 220.,
            right: false,
            default_on: false,
            sort: SortKey::AlbumArtist,
            group: ColumnGroup::Basics,
        },
        ColumnDef {
            key: "album_artist_sort",
            label: rox_i18n::t_static("columns-album-artist-sort"),
            default_width: 220.,
            right: false,
            default_on: false,
            sort: SortKey::AlbumArtistSort,
            group: ColumnGroup::SortNames,
        },
        ColumnDef {
            key: "album",
            label: rox_i18n::t_static("head-piece-album"),
            default_width: 220.,
            right: false,
            default_on: true,
            sort: SortKey::Album,
            group: ColumnGroup::Basics,
        },
        ColumnDef {
            key: "album_sort",
            label: rox_i18n::t_static("columns-album-sort"),
            default_width: 220.,
            right: false,
            default_on: false,
            sort: SortKey::AlbumSort,
            group: ColumnGroup::SortNames,
        },
        ColumnDef {
            key: "genre",
            label: rox_i18n::t_static("head-piece-genre"),
            default_width: 140.,
            right: false,
            default_on: false,
            sort: SortKey::Genre,
            group: ColumnGroup::Basics,
        },
        ColumnDef {
            key: "comment",
            label: rox_i18n::t_static("metadata-field-comment"),
            default_width: 220.,
            right: false,
            default_on: false,
            sort: SortKey::Comment,
            group: ColumnGroup::Basics,
        },
        ColumnDef {
            key: "composer",
            label: rox_i18n::t_static("tags-field-composer"),
            default_width: 220.,
            right: false,
            default_on: false,
            sort: SortKey::Composer,
            group: ColumnGroup::Classical,
        },
        ColumnDef {
            key: "year",
            label: rox_i18n::t_static("head-piece-year"),
            default_width: 56.,
            right: true,
            default_on: false,
            sort: SortKey::Year,
            group: ColumnGroup::Basics,
        },
        ColumnDef {
            key: "date",
            label: rox_i18n::t_static("columns-date"),
            default_width: crate::track_ui::track_columns::DATE_WIDTH,
            right: true,
            default_on: false,
            sort: SortKey::Year,
            group: ColumnGroup::Release,
        },
        ColumnDef {
            key: "original_date",
            label: rox_i18n::t_static("tags-field-original-date"),
            default_width: crate::track_ui::track_columns::DATE_WIDTH,
            right: true,
            default_on: false,
            sort: SortKey::OriginalYear,
            group: ColumnGroup::Release,
        },
        ColumnDef {
            key: "codec",
            label: rox_i18n::t_static("columns-codec"),
            default_width: 64.,
            right: false,
            default_on: false,
            sort: SortKey::Codec,
            group: ColumnGroup::File,
        },
        ColumnDef {
            key: "source",
            label: rox_i18n::t_static("columns-source"),
            default_width: 140.,
            right: false,
            default_on: false,
            sort: SortKey::Source,
            group: ColumnGroup::File,
        },
        ColumnDef {
            key: "bitrate",
            label: rox_i18n::t_static("columns-kbps"),
            default_width: 64.,
            right: true,
            default_on: true,
            sort: SortKey::Bitrate,
            group: ColumnGroup::File,
        },
        ColumnDef {
            key: "sample_rate",
            label: rox_i18n::t_static("columns-khz"),
            default_width: 64.,
            right: true,
            default_on: false,
            sort: SortKey::SampleRate,
            group: ColumnGroup::File,
        },
        ColumnDef {
            key: "bit_depth",
            label: rox_i18n::t_static("columns-bits"),
            default_width: 48.,
            right: true,
            default_on: false,
            sort: SortKey::BitDepth,
            group: ColumnGroup::File,
        },
        ColumnDef {
            key: "gain",
            label: rox_i18n::t_static("columns-gain"),
            default_width: 64.,
            right: true,
            default_on: false,
            sort: SortKey::TrackGain,
            group: ColumnGroup::File,
        },
        ColumnDef {
            key: "duration",
            label: rox_i18n::t_static("head-piece-time"),
            default_width: 64.,
            right: true,
            default_on: true,
            sort: SortKey::Duration,
            group: ColumnGroup::Basics,
        },
        ColumnDef {
            key: "bpm",
            label: rox_i18n::t_static("columns-bpm"),
            default_width: 56.,
            right: true,
            default_on: false,
            sort: SortKey::Bpm,
            group: ColumnGroup::Stats,
        },
        ColumnDef {
            key: "rating",
            label: rox_i18n::t_static("info-item-rating"),
            default_width: 110.,
            right: false,
            default_on: true,
            sort: SortKey::Rating,
            group: ColumnGroup::Basics,
        },
        ColumnDef {
            key: "favourite",
            label: rox_i18n::t_static("columns-fav"),
            default_width: 44.,
            right: false,
            default_on: false,
            sort: SortKey::Rating,
            group: ColumnGroup::Basics,
        },
        ColumnDef {
            key: "plays",
            label: rox_i18n::t_static("status-item-plays"),
            default_width: 56.,
            right: true,
            default_on: false,
            sort: SortKey::Plays,
            group: ColumnGroup::Stats,
        },
        ColumnDef {
            key: "last_played",
            label: rox_i18n::t_static("history-column-last-played"),
            // Without Click to Sort the header's sort arrow is its only click target, and at
            // Scanned's width the label pushes it out of sight.
            default_width: 104.,
            right: true,
            default_on: false,
            sort: SortKey::LastPlayed,
            group: ColumnGroup::Stats,
        },
        ColumnDef {
            key: "added",
            label: rox_i18n::t_static("columns-scanned"),
            default_width: 84.,
            right: true,
            default_on: false,
            sort: SortKey::Added,
            group: ColumnGroup::File,
        },
        ColumnDef {
            key: "modified",
            label: rox_i18n::t_static("order-key-modified"),
            default_width: 124.,
            right: true,
            default_on: false,
            sort: SortKey::Modified,
            group: ColumnGroup::File,
        },
        ColumnDef {
            key: "intake",
            label: rox_i18n::t_static("order-key-intake"),
            default_width: 124.,
            right: true,
            default_on: false,
            sort: SortKey::Intake,
            group: ColumnGroup::File,
        },
        ColumnDef {
            key: "lyrics",
            label: rox_i18n::t_static("tags-field-lyrics"),
            default_width: 64.,
            right: false,
            default_on: false,
            sort: SortKey::Lyrics,
            group: ColumnGroup::File,
        },
        ColumnDef {
            key: "similar",
            label: rox_i18n::t_static("columns-similar"),
            default_width: 64.,
            right: true,
            default_on: false,
            sort: SortKey::Title,
            group: ColumnGroup::Stats,
        },
    ];

    // The shown text tags follow the original date.
    let at = built
        .iter()
        .position(|def| def.key == "original_date")
        .map_or(built.len(), |at| at + 1);
    built.splice(at..at, TextTag::SHOWN.map(text_column));

    let leaked: &'static [ColumnDef] = Box::leak(built.into_boxed_slice());
    *cache = Some((wording, leaked));
    leaked
}

fn text_column(tag: TextTag) -> ColumnDef {
    ColumnDef {
        key: tag.column(),
        label: rox_i18n::t_static(&tag.label_key()),
        default_width: 140.,
        right: false,
        default_on: false,
        sort: SortKey::of_text(tag).unwrap_or(SortKey::Title),
        group: ColumnGroup::of_text(tag),
    }
}

pub fn offered() -> impl Iterator<Item = &'static ColumnDef> {
    let acoustic = crate::settings::acoustic_analysis();
    let tempo = crate::settings::tempo_analysis();
    columns()
        .iter()
        .filter(move |def| acoustic || def.key != "similar")
        .filter(move |def| tempo || def.key != "bpm")
}

pub fn column_def(key: &str) -> Option<&'static ColumnDef> {
    columns()
        .iter()
        .find(|c| c.key == key)
        .or_else(|| ExtraTag::of_key(key).map(extra_column))
}

/// The columns for the tags `offered` leaves out: the stored text tags, and the custom tags
/// `library` has.
pub fn extra_columns(library: &Projection) -> impl Iterator<Item = &'static ColumnDef> {
    let stored = TextTag::STORED.into_iter().filter_map(ExtraTag::of_text);
    let custom = library.extras().custom().into_iter().map(ExtraTag::Custom);

    stored.chain(custom).map(extra_column)
}

/// Every column the Songs table can show: the offered ones, those of `extra_columns`, and any of
/// the `shown` keys whose tag no track has.
pub fn listed<'a>(
    library: Option<&Projection>,
    shown: impl Iterator<Item = &'a str>,
) -> Vec<&'static ColumnDef> {
    let extra = library.into_iter().flat_map(extra_columns);
    let mut all: Vec<&'static ColumnDef> = offered().chain(extra).collect();

    for tag in shown.filter_map(ExtraTag::of_key) {
        if !all.iter().any(|def| def.key == tag.key()) {
            all.push(extra_column(tag));
        }
    }

    all
}

/// The column of a tag, kept once per name it has been shown under: a stored one's follows the
/// language, and a custom one's the files.
fn extra_column(tag: ExtraTag) -> &'static ColumnDef {
    type Made = HashMap<(ExtraTag, SharedString), &'static ColumnDef>;
    static MADE: LazyLock<Mutex<Made>> = LazyLock::new(Mutex::default);

    let label = rox_panel_api::order::extra_label(tag);
    let mut made = MADE.lock().unwrap();

    made.entry((tag, label.clone())).or_insert_with(|| {
        Box::leak(Box::new(ColumnDef {
            key: tag.key(),
            label: Box::leak(label.to_string().into_boxed_str()),
            default_width: 140.,
            right: false,
            default_on: false,
            sort: SortKey::Extra(tag),
            group: match tag {
                ExtraTag::Stored(tag) => ColumnGroup::of_text(tag),
                ExtraTag::Custom(_) => ColumnGroup::Custom,
            },
        }))
    })
}

pub fn reword(columns: &mut [Column], labels: &HashMap<String, String>) {
    for column in columns {
        if let Some(label) = labels.get(column.key.as_ref()) {
            column.name = label.clone().into();
        } else if let Some(def) = column_def(&column.key) {
            column.name = def.label.into();
        }
    }
}

pub fn label_overrides(layout: &[ColumnSpec]) -> HashMap<String, String> {
    layout
        .iter()
        .filter_map(|spec| Some((spec.key.clone(), spec.label.clone()?)))
        .collect()
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ColumnSpec {
    pub key: String,
    /// For a column that fills, the least it draws at.
    pub width: f32,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,

    /// Takes a share of the room the columns leave in the panel.
    #[serde(default, skip_serializing_if = "is_false")]
    pub fill: bool,
}

/// The own widths of the columns in `layout` that fill, by key.
pub fn fill_widths(layout: &[ColumnSpec]) -> HashMap<String, f32> {
    layout
        .iter()
        .filter(|spec| spec.fill)
        .map(|spec| (spec.key.clone(), spec.width))
        .collect()
}

/// The widths `columns`, each its own width and whether it fills, draw at in `room`. The room
/// the columns leave goes to the ones that fill, in proportion to their own widths, and none
/// draws narrower than its own.
pub fn filled_widths(columns: &[(f32, bool)], room: f32) -> Vec<f32> {
    let used: f32 = columns.iter().map(|(width, _)| width).sum();
    let filling: f32 = columns
        .iter()
        .filter(|(_, fill)| *fill)
        .map(|(width, _)| width.max(1.))
        .sum();
    let spare = (room - used).max(0.);

    columns
        .iter()
        .map(|&(width, fill)| {
            if fill && filling > 0. {
                width + spare * width.max(1.) / filling
            } else {
                width
            }
        })
        .collect()
}

fn default_layout() -> Vec<ColumnSpec> {
    columns()
        .iter()
        .filter(|c| c.default_on)
        .map(|c| ColumnSpec {
            key: c.key.to_string(),
            width: c.default_width,
            label: None,
            fill: false,
        })
        .collect()
}

/// Only read so layouts saved before the height sliders still decode.
#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Density {
    #[default]
    Compact,
    Comfortable,
}

fn default_group() -> Kind {
    Kind::Album
}

/// What the table's headings gather by: `group_by` with the headings on. A list of tracks
/// has no groups of tracks, so that kind gathers nothing.
pub fn grouping(headers: Headers, group_by: Kind) -> Option<Kind> {
    (headers != Headers::Off && group_by != Kind::Track).then_some(group_by)
}

/// What the list shows its tracks gathered by. A search's hits lose their headings where
/// the table lists them flat, and so does a list sorted by likeness to the playing track.
pub fn shown_grouping(
    group: Option<Kind>,
    searching: bool,
    grouped_search: bool,
    by_likeness: bool,
) -> Option<Kind> {
    group.filter(|_| !by_likeness && (!searching || grouped_search))
}

/// The key a group has for one of its tracks' keys. A group has one artist, its album
/// artist, and one name to sort by, so a track's artist and the sort tags stand for those.
fn group_key(key: SortKey) -> SortKey {
    match key {
        SortKey::Artist | SortKey::ArtistSort | SortKey::AlbumArtistSort => SortKey::AlbumArtist,

        SortKey::AlbumSort => SortKey::Album,

        other => other,
    }
}

/// Which order a click on a column's header writes, and the key it writes there: the
/// groups' when the list is in groups that can be sorted by the column, the tracks'
/// otherwise. Under headings the tracks' order sorts each group's own tracks.
pub fn click_target(group: Option<Kind>, key: SortKey) -> (Kind, SortKey) {
    match group {
        Some(kind) if offers(kind, group_key(key)) => (kind, group_key(key)),

        _ => (Kind::Track, key),
    }
}

/// The arrow a column's header shows: the direction of the order a click on it writes,
/// while that order leads with the column's key. A sort by likeness to the playing track
/// is the one sort the list runs then, so only that column shows one.
pub fn column_sort(
    column: &str,
    group: Option<Kind>,
    orders: &BTreeMap<Kind, Order>,
    similar: Option<bool>,
) -> ColumnSort {
    let arrow = |descending: bool| {
        if descending {
            ColumnSort::Descending
        } else {
            ColumnSort::Ascending
        }
    };

    if let Some(descending) = similar {
        return if column == "similar" {
            arrow(descending)
        } else {
            ColumnSort::Default
        };
    }

    let Some(key) = sort_key(column) else {
        return ColumnSort::Default;
    };
    let (kind, key) = click_target(group, key);

    match orders.get(&kind).and_then(|order| order.sorts().first()) {
        Some(sort) if sort.key == key => arrow(sort.descending),

        _ => ColumnSort::Default,
    }
}

/// The group key that sorting tracks by `key` keeps every group of `kind` whole under:
/// one each track of a group has the same value for.
fn whole_group_key(kind: Kind, key: SortKey) -> Option<SortKey> {
    let own = group_key(key);

    let whole = match kind {
        Kind::Album => matches!(
            own,
            SortKey::AlbumArtist
                | SortKey::Album
                | SortKey::Year
                | SortKey::OriginalYear
                | SortKey::Added
        ),

        Kind::Artist => own == SortKey::AlbumArtist,

        Kind::Genre => own == SortKey::Genre,

        Kind::Year => own == SortKey::Year,

        Kind::OriginalYear => own == SortKey::OriginalYear,

        Kind::Composer => own == SortKey::Composer,

        rox_library::text_kinds!() => kind.text().and_then(SortKey::of_text) == Some(own),

        Kind::Track | Kind::Extra(_) => false,
    };

    whole.then_some(own)
}

/// How the table sorts and gathers.
pub struct Sorting {
    pub headers: Headers,
    pub orders: BTreeMap<Kind, Order>,
    /// The sort by likeness to the playing track, when it's on: `true` with the most alike
    /// first.
    pub similar: Option<bool>,
}

/// Reads a config's sorting. A config that names one column in `sort_key` and a direction
/// in `sort_desc` sorted every track by that column, and drew a heading only where tracks
/// of one group came out side by side. Where the column keeps each group whole it becomes
/// the groups' order. Any other column scatters the groups, so it becomes the tracks'
/// order in a list with its headings off.
pub fn fold_sorting(config: &LibraryConfig) -> Sorting {
    let mut sorting = Sorting {
        headers: config.headers,
        orders: config.orders.clone(),
        similar: config.similar,
    };
    let Some(column) = config.sort_key.as_deref() else {
        return sorting;
    };

    if column == "similar" {
        sorting.similar = Some(config.sort_desc);
        return sorting;
    }
    let Some(key) = sort_key(column) else {
        return sorting;
    };

    let whole = grouping(config.headers, config.group_by)
        .and_then(|kind| Some((kind, whole_group_key(kind, key)?)));
    let (kind, key) = whole.unwrap_or_else(|| {
        sorting.headers = Headers::Off;

        (Kind::Track, key)
    });
    sorting
        .orders
        .entry(kind)
        .or_insert_with(|| Order::by(key, config.sort_desc));

    sorting
}

impl LibraryConfig {
    /// The config as the table writes it: [`fold_sorting`]'s reading in its own fields, and
    /// no `sort_key` or `sort_desc`.
    pub fn folded(mut self) -> Self {
        let sorting = fold_sorting(&self);

        self.headers = sorting.headers;
        self.orders = sorting.orders;
        self.similar = sorting.similar;
        self.sort_key = None;
        self.sort_desc = false;
        self
    }

    /// The config with `order` as its order for lists of `kind`. A table holds an order
    /// for every kind its list can show, and sorts by the one of the kind showing. An
    /// order for what the headings gather, or for the tracks with headings off, ends a
    /// sort by likeness, as picking one in the panel does.
    pub fn ordered(self, kind: Kind, order: &Order) -> Self {
        let mut config = self.folded();

        if grouping(config.headers, config.group_by).unwrap_or(Kind::Track) == kind {
            config.similar = None;
        }

        if order.is_base() {
            config.orders.remove(&kind);
        } else {
            config.orders.insert(kind, order.clone());
        }

        config
    }
}

use crate::track_ui::track_columns::fold_row_height;
pub use crate::track_ui::track_columns::{
    ART_MARGIN_MAX, HEAD_GAP_MAX, HEAD_HEIGHT_MAX, HEAD_LINE_SLOTS, HEAD_TEXT_MAX, HEAD_TEXT_MIN,
    HEAD_TEXT_STOCK, ROW_HEIGHT_MAX, ROW_HEIGHT_MIN, ROW_HEIGHT_STOCK, ROW_SPACING_MAX,
    fold_head_text, fold_margin,
};

pub const ROW_HEIGHT_DEFAULT: f32 = 26.;
pub const HEAD_TEXT_DEFAULT: f32 = 14.;

fn default_head_text() -> f32 {
    HEAD_TEXT_DEFAULT
}

pub fn fold_row_heights(config: &LibraryConfig) -> (f32, f32) {
    let stock = match config.density {
        Some(Density::Comfortable) => 40.,
        Some(Density::Compact) => ROW_HEIGHT_STOCK,
        None => ROW_HEIGHT_DEFAULT,
    };
    let row = fold_row_height(config.row_height, stock, ROW_HEIGHT_MAX);
    let head = fold_row_height(config.head_height, row, HEAD_HEIGHT_MAX);
    (row, head)
}

#[derive(Serialize, Deserialize)]
pub struct LibraryConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    #[serde(default)]
    pub query: String,

    #[serde(default)]
    pub search: bool,
    #[serde(default)]
    pub query_source: QuerySource,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_height: Option<f32>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head_height: Option<f32>,

    #[serde(default)]
    pub row_spacing: f32,

    #[serde(default = "default_head_text")]
    pub head_text: f32,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub density: Option<Density>,
    #[serde(default)]
    pub headers: Headers,
    #[serde(default = "default_group")]
    pub group_by: Kind,

    #[serde(default = "default_true")]
    pub group_search_results: bool,

    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub collapsed: BTreeMap<Kind, CollapseState>,
    /// Not named `columns`: that key held index-keyed widths, which must drop quietly.
    #[serde(default)]
    pub column_layout: Vec<ColumnSpec>,

    /// The order of the tracks, and of the groups under each grouping.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub orders: BTreeMap<Kind, Order>,

    /// Set while the list is sorted by likeness to the playing track: `true` with the most
    /// alike first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub similar: Option<bool>,

    /// Read through [`fold_sorting`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort_key: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub sort_desc: bool,

    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub sort_button: bool,

    #[serde(default)]
    pub scroll_row: usize,
    #[serde(default)]
    pub follow_playing: bool,
    #[serde(default)]
    pub select_playing: bool,

    #[serde(default)]
    pub resume_playing: bool,
    #[serde(default)]
    pub smooth_follow: bool,
    #[serde(default)]
    pub art_rounding: f32,
    #[serde(default)]
    pub art_side: ArtSide,

    #[serde(default)]
    pub art_margin: f32,

    #[serde(default)]
    pub header_gap_above: f32,

    #[serde(default)]
    pub header_gap_below: f32,

    #[serde(default = "default_true")]
    pub header_art: bool,

    #[serde(default = "default_true")]
    pub portrait_circle: bool,
    #[serde(default)]
    pub genre_face: TileFace,

    #[serde(default)]
    pub header_flush: bool,

    #[serde(
        default,
        serialize_with = "crate::panel::serialize_items",
        deserialize_with = "crate::panel::deserialize_items"
    )]
    pub header_compact: Vec<HeadPiece>,

    #[serde(
        default,
        serialize_with = "crate::panel::serialize_item_rows",
        deserialize_with = "crate::panel::deserialize_item_rows"
    )]
    pub header_lines: Vec<Vec<HeadPiece>>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header_year: Option<bool>,

    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header_details: Option<bool>,

    #[serde(default)]
    pub compact_plays: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub source_icon: bool,
    #[serde(default = "default_true")]
    pub stripes: bool,
    #[serde(default = "default_true")]
    pub row_borders: bool,

    #[serde(default = "default_true")]
    pub column_headers: bool,

    #[serde(default)]
    pub sort_on_click: bool,
}

impl Default for LibraryConfig {
    fn default() -> Self {
        LibraryConfig {
            chrome: PanelChrome::default(),
            query: String::new(),
            search: false,
            query_source: QuerySource::default(),
            row_height: None,
            head_height: None,
            row_spacing: 0.,
            head_text: HEAD_TEXT_DEFAULT,
            density: None,
            headers: Headers::default(),
            group_by: default_group(),
            group_search_results: true,
            collapsed: BTreeMap::new(),
            column_layout: Vec::new(),
            orders: BTreeMap::new(),
            similar: None,
            sort_key: None,
            sort_desc: false,
            sort_button: true,
            scroll_row: 0,
            follow_playing: false,
            select_playing: false,
            resume_playing: false,
            smooth_follow: false,
            art_rounding: 0.,
            art_side: ArtSide::default(),
            art_margin: 0.,
            header_gap_above: 0.,
            header_gap_below: 0.,
            header_art: true,
            portrait_circle: true,
            genre_face: TileFace::default(),
            header_flush: false,
            header_compact: Vec::new(),
            header_lines: Vec::new(),
            header_year: None,
            header_details: None,
            compact_plays: false,
            source_icon: false,
            stripes: true,
            row_borders: true,
            column_headers: true,
            sort_on_click: false,
        }
    }
}

fn preset_layout(keys: &[&str]) -> Vec<ColumnSpec> {
    keys.iter()
        .filter_map(|key| {
            let def = column_def(key);
            debug_assert!(def.is_some(), "unknown library column {key}");
            def
        })
        .map(|def| ColumnSpec {
            key: def.key.to_string(),
            width: def.default_width,
            label: None,
            fill: false,
        })
        .collect()
}

pub fn builtin_presets() -> Vec<(&'static str, LibraryConfig)> {
    vec![
        (
            "library-preset-compact",
            LibraryConfig {
                headers: Headers::Compact,
                row_borders: false,
                column_layout: preset_layout(&["track", "title", "artist", "album", "duration"]),
                ..LibraryConfig::default()
            },
        ),
        (
            "library-preset-showcase",
            LibraryConfig {
                art_rounding: 8.,
                art_margin: 4.,
                header_gap_above: 12.,
                header_flush: true,
                stripes: false,
                column_layout: preset_layout(&["track", "title", "duration", "rating"]),
                ..LibraryConfig::default()
            },
        ),
        (
            "library-preset-dj",
            LibraryConfig {
                headers: Headers::Off,
                column_layout: preset_layout(&[
                    "title", "artist", "bpm", "genre", "duration", "rating", "plays",
                ]),
                orders: BTreeMap::from([(Kind::Track, Order::by(SortKey::Bpm, false))]),
                follow_playing: true,
                smooth_follow: true,
                ..LibraryConfig::default()
            },
        ),
        (
            "library-preset-tagging",
            LibraryConfig {
                headers: Headers::Off,
                column_layout: preset_layout(&[
                    "title",
                    "title_sort",
                    "artist",
                    "artist_sort",
                    "album_artist",
                    "album_artist_sort",
                    "album",
                    "album_sort",
                    "year",
                    "genre",
                    "comment",
                ]),
                ..LibraryConfig::default()
            },
        ),
        (
            "library-preset-audiophile",
            LibraryConfig {
                headers: Headers::Compact,
                column_layout: preset_layout(&[
                    "track",
                    "title",
                    "artist",
                    "codec",
                    "sample_rate",
                    "bit_depth",
                    "bitrate",
                    "gain",
                    "source",
                    "duration",
                ]),
                ..LibraryConfig::default()
            },
        ),
    ]
}

pub fn fold_head_lines(config: &LibraryConfig) -> (Vec<HeadPiece>, Vec<Vec<HeadPiece>>) {
    let year = config.header_year.unwrap_or(true);
    let details = config.header_details.unwrap_or(true);
    let compact = if config.header_compact.is_empty() {
        let mut row = group_head::stock_compact();
        if !year {
            row.retain(|p| *p != HeadPiece::Year);
        }
        row
    } else {
        dedup(group_head::PIECES, config.header_compact.clone())
    };
    let mut lines: Vec<Vec<HeadPiece>> = if config.header_lines.is_empty() {
        let mut name = group_head::stock_name_line();
        if !year {
            name.retain(|p| *p != HeadPiece::Year);
        }
        let mut meta = group_head::stock_meta_line();
        if !details {
            meta.retain(|p| !matches!(p, HeadPiece::Genre | HeadPiece::Quality));
        }
        vec![name, meta]
    } else {
        config
            .header_lines
            .iter()
            .take(HEAD_LINE_SLOTS)
            .map(|line| dedup(group_head::PIECES, line.clone()))
            .collect()
    };
    lines.resize(HEAD_LINE_SLOTS, Vec::new());
    (compact, lines)
}

/// The columns of a layout, none with an arrow: [`mark_sorts`] gives them theirs.
pub fn track_columns(layout: &[ColumnSpec], labels: &HashMap<String, String>) -> Vec<Column> {
    let specs = if layout.is_empty() {
        default_layout()
    } else {
        layout.to_vec()
    };
    specs
        .iter()
        .filter_map(|spec| {
            let def = column_def(&spec.key)?;
            let label: SharedString = match labels.get(def.key) {
                Some(label) => label.clone().into(),
                None => def.label.into(),
            };
            let column = Column::new(def.key, label).width(px(spec.width));
            let column = if sortable(def.key) {
                column.sort(ColumnSort::Default)
            } else {
                column
            };
            Some(if def.right {
                column.text_right()
            } else {
                column
            })
        })
        .collect()
}

/// Gives every column that sorts the arrow `arrow` returns for its key. Show-only columns
/// stay stateless, or a cover header with a sort state sorts by nothing.
pub fn mark_sorts(columns: &mut [Column], arrow: impl Fn(&str) -> ColumnSort) {
    for column in columns.iter_mut() {
        if sortable(column.key.as_ref()) {
            column.sort = Some(arrow(column.key.as_ref()));
        }
    }
}

pub fn sortable(key: &str) -> bool {
    key == "similar" || sort_key(key).is_some()
}

pub fn sort_key(key: &str) -> Option<SortKey> {
    if key == "favourite" || key == "cover" || key == "similar" {
        return None;
    }
    // Gain sorts by whichever figure the leveling mode reads, or the order and numbers disagree.
    if key == "gain" && crate::settings::gain_mode() == GainModeSetting::Album {
        return Some(SortKey::AlbumGain);
    }
    column_def(key).map(|def| def.sort)
}

#[cfg(test)]
mod tests {
    use super::{
        BTreeMap, ColumnSort, ColumnSpec, HEAD_HEIGHT_MAX, HEAD_LINE_SLOTS, HashMap, HeadPiece,
        Headers, Kind, LibraryConfig, Order, ROW_HEIGHT_MIN, SortKey, click_target, column_sort,
        fill_widths, filled_widths, fold_head_lines, fold_sorting, label_overrides, mark_sorts,
        reword, track_columns,
    };
    use crate::panel::{DividerStyle, GapLength};
    use crate::settings::ui as settings_ui;
    use rox_library::projection::SymTable;

    fn orders(kind: Kind, key: SortKey, descending: bool) -> BTreeMap<Kind, Order> {
        BTreeMap::from([(kind, Order::by(key, descending))])
    }

    fn folded(json: &str) -> super::Sorting {
        let config: LibraryConfig = serde_json::from_str(json).unwrap();

        fold_sorting(&config)
    }

    #[test]
    fn a_language_switch_rewords_headers_without_moving_them() {
        let layout: Vec<ColumnSpec> = ["title", "artist", "year"]
            .iter()
            .map(|key| ColumnSpec {
                key: key.to_string(),
                width: 64.,
                label: None,
                fill: false,
            })
            .collect();
        rox_i18n::pin_thread_locale("en-CA");
        let sorted = orders(Kind::Track, SortKey::Title, true);
        let mut columns = track_columns(&layout, &HashMap::new());
        mark_sorts(&mut columns, |key| column_sort(key, None, &sorted, None));
        assert!(columns[0].sort == Some(ColumnSort::Descending));
        let english: Vec<String> = columns.iter().map(|c| c.name.to_string()).collect();
        let order: Vec<String> = columns.iter().map(|c| c.key.to_string()).collect();
        let sorts: Vec<Option<ColumnSort>> = columns.iter().map(|c| c.sort).collect();

        rox_i18n::pin_thread_locale("ja");
        reword(&mut columns, &HashMap::new());
        let japanese: Vec<String> = columns.iter().map(|c| c.name.to_string()).collect();
        assert_ne!(english, japanese, "the headers should follow the language");
        assert_eq!(
            order,
            columns
                .iter()
                .map(|c| c.key.to_string())
                .collect::<Vec<_>>(),
            "rewording must not reorder the columns"
        );
        assert_eq!(
            sorts,
            columns.iter().map(|c| c.sort).collect::<Vec<_>>(),
            "rewording must not disturb the active sort"
        );
        assert!(
            columns.iter().all(|c| c.width == gpui::px(64.)),
            "rewording must not resize the columns"
        );

        rox_i18n::pin_thread_locale("en-CA");
        reword(&mut columns, &HashMap::new());
        assert_eq!(
            english,
            columns
                .iter()
                .map(|c| c.name.to_string())
                .collect::<Vec<_>>()
        );
    }

    /// Dropping `Some("")` to None would put the registry's label back on a blank header.
    #[test]
    fn a_renamed_header_survives_a_language_switch_and_a_save() {
        rox_i18n::pin_thread_locale("en-CA");
        let layout = vec![
            ColumnSpec {
                key: "title".to_string(),
                width: 64.,
                label: Some("Song".to_string()),
                fill: false,
            },
            ColumnSpec {
                key: "artist".to_string(),
                width: 64.,
                label: Some(String::new()),
                fill: false,
            },
            ColumnSpec {
                key: "year".to_string(),
                width: 64.,
                label: None,
                fill: false,
            },
        ];
        let labels = label_overrides(&layout);
        let mut columns = track_columns(&layout, &labels);
        let names = |columns: &[super::Column]| -> Vec<String> {
            columns.iter().map(|c| c.name.to_string()).collect()
        };
        assert_eq!(names(&columns)[0], "Song");
        assert_eq!(names(&columns)[1], "", "a blank header draws blank");
        let year = names(&columns)[2].clone();

        rox_i18n::pin_thread_locale("ja");
        reword(&mut columns, &labels);
        assert_eq!(names(&columns)[0], "Song", "a typed name has no language");
        assert_eq!(names(&columns)[1], "");
        assert_ne!(names(&columns)[2], year, "the rest still follow the switch");

        let saved = serde_json::to_string(&layout).unwrap();
        let back: Vec<ColumnSpec> = serde_json::from_str(&saved).unwrap();
        assert_eq!(back[0].label.as_deref(), Some("Song"));
        assert_eq!(back[1].label.as_deref(), Some(""));
        assert_eq!(back[2].label, None);

        let old: Vec<ColumnSpec> =
            serde_json::from_str(r#"[{"key": "title", "width": 64.0}]"#).unwrap();
        assert_eq!(old[0].label, None);
        assert!(label_overrides(&old).is_empty());
    }

    #[test]
    fn a_sort_leaves_the_show_only_columns_alone() {
        let layout: Vec<ColumnSpec> = ["title", "cover", "favourite", "similar"]
            .iter()
            .map(|key| ColumnSpec {
                key: key.to_string(),
                width: 64.,
                label: None,
                fill: false,
            })
            .collect();
        let mut columns = track_columns(&layout, &HashMap::new());
        let of = |columns: &[super::Column], key: &str| {
            columns
                .iter()
                .find(|c| c.key.as_ref() == key)
                .unwrap_or_else(|| panic!("{key} should be built"))
                .sort
        };

        mark_sorts(&mut columns, |key| {
            column_sort(key, None, &BTreeMap::new(), Some(true))
        });
        assert!(of(&columns, "similar") == Some(ColumnSort::Descending));
        assert!(of(&columns, "title") == Some(ColumnSort::Default));
        assert!(
            of(&columns, "cover").is_none(),
            "the cover column shows, it sorts on nothing"
        );
        assert!(of(&columns, "favourite").is_none(), "and the heart toggles");

        let by_title = orders(Kind::Track, SortKey::Title, false);
        mark_sorts(&mut columns, |key| column_sort(key, None, &by_title, None));
        assert!(of(&columns, "title") == Some(ColumnSort::Ascending));
        assert!(of(&columns, "similar") == Some(ColumnSort::Default));
        assert!(of(&columns, "cover").is_none());
        assert!(of(&columns, "favourite").is_none());
    }

    #[test]
    fn a_restored_similar_column_sorts() {
        let layout: Vec<ColumnSpec> = ["title", "cover", "favourite", "similar"]
            .iter()
            .map(|key| ColumnSpec {
                key: key.to_string(),
                width: 64.,
                label: None,
                fill: false,
            })
            .collect();
        let sorting = folded(r#"{"sort_key": "similar", "sort_desc": true}"#);
        assert_eq!(sorting.similar, Some(true));
        assert!(sorting.orders.is_empty());
        assert!(
            sorting.headers == Headers::Expanded,
            "the headings stay on for when the sort ends"
        );

        let mut columns = track_columns(&layout, &HashMap::new());
        mark_sorts(&mut columns, |key| {
            column_sort(key, Some(Kind::Album), &sorting.orders, sorting.similar)
        });
        let of = |key: &str| {
            columns
                .iter()
                .find(|c| c.key.as_ref() == key)
                .unwrap_or_else(|| panic!("{key} should be built"))
                .sort
        };
        assert!(of("similar") == Some(ColumnSort::Descending));
        assert!(of("title") == Some(ColumnSort::Default));
        assert!(
            of("cover").is_none(),
            "the cover column shows, it sorts on nothing"
        );
        assert!(of("favourite").is_none(), "and the heart toggles");
    }

    #[test]
    fn grouped_search_config_defaults_on_and_round_trips_off() {
        let old: LibraryConfig = serde_json::from_str("{}").unwrap();
        assert!(old.group_search_results);

        let off: LibraryConfig =
            serde_json::from_str(r#"{"group_search_results": false}"#).unwrap();
        assert!(!off.group_search_results);
        let saved = serde_json::to_value(&off).unwrap();
        let restored: LibraryConfig = serde_json::from_value(saved).unwrap();
        assert!(!restored.group_search_results);
    }

    #[test]
    fn collapsed_groups_save_per_grouping_and_stay_out_when_empty() {
        let fresh = serde_json::to_value(LibraryConfig::default()).unwrap();
        assert!(fresh.get("collapsed").is_none());

        let saved: LibraryConfig = serde_json::from_str(
            r#"{"collapsed": {"album": {"except": [["A", "One"]]}, "genre": {"all": true}}}"#,
        )
        .unwrap();
        let album = &saved.collapsed[&Kind::Album];
        assert!(!album.all);
        let one = rox_library::view::GroupName::Album("A".into(), "One".into());
        assert_eq!(album.except, vec![one]);
        assert!(saved.collapsed[&Kind::Genre].all);

        let again: LibraryConfig =
            serde_json::from_value(serde_json::to_value(&saved).unwrap()).unwrap();
        assert!(again.collapsed == saved.collapsed);
    }

    #[test]
    fn composer_grouping_and_its_folds_round_trip() {
        let saved: LibraryConfig = serde_json::from_str(
            r#"{"group_by": "composer", "collapsed": {"composer": {"except": ["Bach"]}}}"#,
        )
        .unwrap();
        assert!(saved.group_by == Kind::Composer);
        let bach = rox_library::view::GroupName::Name("Bach".into());
        assert_eq!(saved.collapsed[&Kind::Composer].except, vec![bach]);

        let json = serde_json::to_value(&saved).unwrap();
        assert_eq!(json["group_by"], "composer");
        assert_eq!(json["collapsed"]["composer"]["except"][0], "Bach");
        let again: LibraryConfig = serde_json::from_value(json).unwrap();
        assert!(again.group_by == Kind::Composer);
        assert!(again.collapsed == saved.collapsed);
    }

    #[test]
    fn a_config_with_no_sort_reads_as_base_order_under_its_headings() {
        for (json, headers) in [
            ("{}", Headers::Expanded),
            (
                r#"{"headers": "compact", "group_by": "album", "sort_key": null, "sort_desc": false}"#,
                Headers::Compact,
            ),
            (r#"{"headers": "off"}"#, Headers::Off),
        ] {
            let sorting = folded(json);

            assert!(sorting.headers == headers, "{json}");
            assert!(sorting.orders.is_empty(), "{json}");
            assert_eq!(sorting.similar, None, "{json}");
        }
    }

    #[test]
    fn a_saved_column_sort_with_the_headings_off_is_the_tracks_order() {
        let sorting = folded(r#"{"headers": "off", "sort_key": "bpm", "sort_desc": true}"#);

        assert!(sorting.headers == Headers::Off);
        assert_eq!(sorting.orders, orders(Kind::Track, SortKey::Bpm, true));
    }

    #[test]
    fn a_saved_column_sort_that_keeps_groups_whole_is_the_groups_order() {
        for (group, column, kind, key) in [
            ("album", "artist", Kind::Album, SortKey::AlbumArtist),
            (
                "album",
                "album_artist_sort",
                Kind::Album,
                SortKey::AlbumArtist,
            ),
            ("album", "album", Kind::Album, SortKey::Album),
            ("album", "album_sort", Kind::Album, SortKey::Album),
            ("album", "year", Kind::Album, SortKey::Year),
            ("album", "added", Kind::Album, SortKey::Added),
            ("artist", "artist_sort", Kind::Artist, SortKey::AlbumArtist),
            ("genre", "genre", Kind::Genre, SortKey::Genre),
            ("year", "year", Kind::Year, SortKey::Year),
            ("composer", "composer", Kind::Composer, SortKey::Composer),
        ] {
            let json = format!(
                r#"{{"headers": "compact", "group_by": "{group}", "sort_key": "{column}", "sort_desc": true}}"#
            );
            let sorting = folded(&json);

            assert!(sorting.headers == Headers::Compact, "{json}");
            assert_eq!(sorting.orders, orders(kind, key, true), "{json}");
        }
    }

    #[test]
    fn a_saved_column_sort_that_scatters_the_groups_turns_the_headings_off() {
        for (group, column, key) in [
            ("album", "title", SortKey::Title),
            ("album", "plays", SortKey::Plays),
            ("album", "last_played", SortKey::LastPlayed),
            ("artist", "album", SortKey::Album),
            ("artist", "year", SortKey::Year),
            ("genre", "artist", SortKey::Artist),
            ("year", "added", SortKey::Added),
            ("composer", "title", SortKey::Title),
        ] {
            let json = format!(
                r#"{{"headers": "expanded", "group_by": "{group}", "sort_key": "{column}"}}"#
            );
            let sorting = folded(&json);

            assert!(sorting.headers == Headers::Off, "{json}");
            assert_eq!(sorting.orders, orders(Kind::Track, key, false), "{json}");
        }
    }

    #[test]
    fn a_saved_sort_on_a_column_that_sorts_nothing_is_dropped() {
        for column in ["cover", "favourite", "no_such_column"] {
            let json = format!(r#"{{"sort_key": "{column}", "sort_desc": true}}"#);
            let sorting = folded(&json);

            assert!(sorting.headers == Headers::Expanded, "{column}");
            assert!(sorting.orders.is_empty(), "{column}");
            assert_eq!(sorting.similar, None, "{column}");
        }
    }

    #[test]
    fn a_written_config_reads_back_the_same_and_names_no_column() {
        let config = LibraryConfig {
            headers: Headers::Compact,
            group_by: Kind::Artist,
            orders: BTreeMap::from([
                (Kind::Artist, Order::by(SortKey::Plays, true)),
                (Kind::Track, Order::by(SortKey::Title, false)),
            ]),
            similar: Some(false),
            sort_button: false,
            ..LibraryConfig::default()
        };
        let json = serde_json::to_value(&config).unwrap();
        assert!(json.get("sort_key").is_none());
        assert!(json.get("sort_desc").is_none());
        assert_eq!(json["sort_button"], false);
        assert_eq!(json["group_by"], "artist");

        let back: LibraryConfig = serde_json::from_value(json.clone()).unwrap();
        assert!(back.group_by == Kind::Artist);
        assert!(!back.sort_button);
        let sorting = fold_sorting(&back);
        assert!(sorting.headers == Headers::Compact);
        assert_eq!(sorting.orders, config.orders);
        assert_eq!(sorting.similar, Some(false));
        assert_eq!(serde_json::to_value(&back).unwrap(), json);

        let stock = serde_json::to_value(LibraryConfig::default()).unwrap();
        for key in ["orders", "similar", "sort_key", "sort_desc", "sort_button"] {
            assert!(stock.get(key).is_none(), "{key} is written only when set");
        }
    }

    #[test]
    fn a_folded_config_writes_its_orders_and_folds_to_itself() {
        let saved: LibraryConfig = serde_json::from_str(
            r#"{"headers": "compact", "group_by": "album", "sort_key": "year", "sort_desc": true}"#,
        )
        .unwrap();

        let written = serde_json::to_value(saved.folded()).unwrap();
        assert!(written.get("sort_key").is_none());
        assert!(written.get("sort_desc").is_none());
        assert_eq!(written["headers"], "compact");
        assert_eq!(
            written["orders"],
            serde_json::json!({"album": [{"key": "Year", "descending": true}]})
        );

        let again: LibraryConfig = serde_json::from_value(written.clone()).unwrap();
        assert_eq!(serde_json::to_value(again.folded()).unwrap(), written);
    }

    #[test]
    fn a_search_listed_flat_and_a_sort_by_likeness_show_no_groups() {
        let album = Some(Kind::Album);

        assert_eq!(super::shown_grouping(album, false, false, false), album);
        assert_eq!(super::shown_grouping(album, true, true, false), album);
        assert_eq!(super::shown_grouping(album, true, false, false), None);
        assert_eq!(super::shown_grouping(album, false, true, true), None);
        assert_eq!(super::shown_grouping(None, false, true, false), None);

        assert_eq!(
            super::grouping(Headers::Compact, Kind::Genre),
            Some(Kind::Genre)
        );
        assert_eq!(super::grouping(Headers::Off, Kind::Genre), None);
        assert_eq!(
            super::grouping(Headers::Expanded, Kind::Track),
            None,
            "tracks gather into no groups of tracks"
        );
    }

    #[test]
    fn a_header_click_orders_the_groups_where_they_have_the_columns_key() {
        let album = Some(Kind::Album);

        assert_eq!(
            click_target(album, SortKey::Artist),
            (Kind::Album, SortKey::AlbumArtist)
        );
        assert_eq!(
            click_target(album, SortKey::AlbumSort),
            (Kind::Album, SortKey::Album)
        );
        assert_eq!(
            click_target(album, SortKey::Plays),
            (Kind::Album, SortKey::Plays)
        );
        assert_eq!(
            click_target(album, SortKey::Title),
            (Kind::Track, SortKey::Title)
        );
        assert_eq!(
            click_target(Some(Kind::Genre), SortKey::Artist),
            (Kind::Track, SortKey::Artist),
            "a genre has no artist, so the tracks sort by their own"
        );
        assert_eq!(
            click_target(None, SortKey::Artist),
            (Kind::Track, SortKey::Artist)
        );
    }

    #[test]
    fn a_column_shows_the_arrow_of_the_order_its_click_writes() {
        rox_i18n::pin_thread_locale("en-CA");
        let album = Some(Kind::Album);
        let mut sorted = orders(Kind::Album, SortKey::Year, true);
        sorted.insert(Kind::Track, Order::by(SortKey::Title, false));

        assert!(column_sort("year", album, &sorted, None) == ColumnSort::Descending);
        assert!(column_sort("title", album, &sorted, None) == ColumnSort::Ascending);
        assert!(column_sort("artist", album, &sorted, None) == ColumnSort::Default);
        assert!(
            column_sort("year", None, &sorted, None) == ColumnSort::Default,
            "with the headings off the albums' order sorts nothing"
        );
        assert!(
            column_sort("year", album, &sorted, Some(true)) == ColumnSort::Default,
            "a sort by likeness is the only one running"
        );
        assert!(column_sort("year", album, &BTreeMap::new(), None) == ColumnSort::Default);
    }

    #[test]
    fn legacy_toggles_fold_into_stock_lines() {
        let config: LibraryConfig =
            serde_json::from_str(r#"{"header_year": false, "header_details": false}"#).unwrap();
        let (compact, lines) = fold_head_lines(&config);
        assert!(
            compact
                == vec![
                    HeadPiece::Artist,
                    HeadPiece::Album,
                    HeadPiece::Spacer(GapLength::Stretch)
                ]
        );
        assert!(lines.len() == HEAD_LINE_SLOTS);
        assert!(lines[0] == vec![HeadPiece::Artist, HeadPiece::Spacer(GapLength::Stretch)]);
        assert!(
            lines[1]
                == vec![
                    HeadPiece::Album,
                    HeadPiece::Spacer(GapLength::Stretch),
                    HeadPiece::Tracks,
                    HeadPiece::Time,
                ]
        );
        assert!(lines[2].is_empty());
    }

    #[test]
    fn composed_lines_read_ordered_and_round_trip() {
        let config: LibraryConfig = serde_json::from_str(
            r#"{"header_lines": [["artist"], ["album", "spacer", "year", "album"]]}"#,
        )
        .unwrap();
        let (_, lines) = fold_head_lines(&config);
        assert!(lines.len() == HEAD_LINE_SLOTS);
        assert!(lines[0] == vec![HeadPiece::Artist]);
        assert!(
            lines[1]
                == vec![
                    HeadPiece::Album,
                    HeadPiece::Spacer(GapLength::Stretch),
                    HeadPiece::Year
                ]
        );
        assert!(lines[2].is_empty());

        let saved = serde_json::to_value(&config).unwrap();
        assert!(saved.get("header_year").is_none());
        assert!(saved.get("header_details").is_none());
        let back: LibraryConfig = serde_json::from_value(saved).unwrap();
        assert!(back.header_lines == config.header_lines);
    }

    #[test]
    fn legacy_density_folds_into_heights() {
        let config: LibraryConfig = serde_json::from_str(r#"{"density": "comfortable"}"#).unwrap();
        assert!(super::fold_row_heights(&config) == (40., 40.));

        let config: LibraryConfig = serde_json::from_str(r#"{"density": "compact"}"#).unwrap();
        assert!(super::fold_row_heights(&config) == (30., 30.));

        let config: LibraryConfig = serde_json::from_str("{}").unwrap();
        assert!(super::fold_row_heights(&config) == (26., 26.));
        assert_eq!(config.head_text, 14.);
    }

    #[test]
    fn heights_clamp_and_round_trip() {
        let config: LibraryConfig =
            serde_json::from_str(r#"{"row_height": 4.0, "head_height": 5000.0}"#).unwrap();
        let ceiling = settings_ui::ceiling(ROW_HEIGHT_MIN, HEAD_HEIGHT_MAX);
        assert!(super::fold_row_heights(&config) == (18., ceiling));

        let config: LibraryConfig =
            serde_json::from_str(r#"{"row_height": 96.0, "head_height": 120.0}"#).unwrap();
        assert!(super::fold_row_heights(&config) == (96., 120.));

        let config: LibraryConfig =
            serde_json::from_str(r#"{"row_height": 24.0, "density": "comfortable"}"#).unwrap();
        let (row, head) = super::fold_row_heights(&config);
        assert!((row, head) == (24., 24.));

        let saved = serde_json::to_value(&config).unwrap();
        assert!(saved.get("density").is_some());
        let mut round = config;
        round.row_height = Some(row);
        round.head_height = Some(head);
        round.density = None;
        let saved = serde_json::to_value(&round).unwrap();
        assert!(saved.get("density").is_none());
        assert!(saved.get("row_height").is_some());
    }

    #[test]
    fn the_sort_columns_are_offered_and_sortable() {
        rox_i18n::pin_thread_locale("en-CA");
        let offered: Vec<&str> = super::offered().map(|def| def.key).collect();
        for (base, sort) in [
            ("title", "title_sort"),
            ("artist", "artist_sort"),
            ("album_artist", "album_artist_sort"),
            ("album", "album_sort"),
        ] {
            let base_ix = offered
                .iter()
                .position(|key| *key == base)
                .unwrap_or_else(|| panic!("{base} should be offered"));
            let sort_ix = offered
                .iter()
                .position(|key| *key == sort)
                .unwrap_or_else(|| panic!("{sort} should be offered"));
            assert!(
                sort_ix == base_ix + 1,
                "{sort} should follow {base} in the picker"
            );
            assert!(
                super::sortable(sort),
                "{sort} should offer a sort of its own"
            );
            assert!(
                super::sort_key(sort) != super::sort_key(base),
                "{sort} should order on its own key, not {base}'s, which falls \
                 back to the display name and interleaves the untagged rows"
            );
            assert!(
                !super::column_def(sort).expect("registered").default_on,
                "{sort} is a diagnostic column, off by default"
            );
        }
    }

    #[test]
    fn a_rail_off_the_sort_key_stays_monotonic() {
        let table = SymTable {
            strings: vec![
                "Adele".to_string(),
                "米津玄師".to_string(),
                "ZZ Top".to_string(),
            ],
            lower: vec![
                "adele".to_string(),
                "米津玄師".to_string(),
                "zz top".to_string(),
            ],
            sort: vec![String::new(), "Yonezu, Kenshi".to_string(), String::new()],
            sort_lower: vec![String::new(), "yonezu, kenshi".to_string(), String::new()],
            elsewhere: Vec::new(),
            parts: Default::default(),
        };
        let mut order: Vec<usize> = (0..table.strings.len()).collect();
        order.sort_by(|&a, &b| table.sort_key(a).cmp(table.sort_key(b)));

        let mut letters: Vec<String> = Vec::new();
        for &sym in &order {
            let letter = rox_library::sort::initial(table.sort_key(sym));
            if letters.last().map(String::as_str) != Some(letter.as_str()) {
                letters.push(letter);
            }
        }
        assert!(
            letters == vec!["A".to_string(), "Y".to_string(), "Z".to_string()],
            "the rail should read {letters:?} as A, Y, Z"
        );
        let mut sorted = letters.clone();
        sorted.sort();
        assert!(sorted == letters, "the rail's letters have to climb");
    }

    #[test]
    fn last_played_sits_beside_plays_and_sorts_by_the_last_play() {
        let def = super::column_def("last_played").expect("registered");
        assert!(!def.default_on);
        assert!(def.right);
        assert_eq!(
            super::sort_key("last_played"),
            Some(rox_library::projection::SortKey::LastPlayed)
        );

        let keys: Vec<&str> = super::offered().map(|def| def.key).collect();
        let plays = keys.iter().position(|key| *key == "plays").unwrap();
        assert_eq!(keys[plays + 1], "last_played");
    }

    #[test]
    fn composer_is_off_unless_a_saved_layout_turns_it_on() {
        let def = super::column_def("composer").expect("registered");
        assert!(!def.default_on);
        assert!(matches!(
            def.sort,
            rox_library::projection::SortKey::Composer
        ));

        let keys = |layout: &[ColumnSpec]| -> Vec<String> {
            super::track_columns(layout, &HashMap::new())
                .iter()
                .map(|column| column.key.to_string())
                .collect()
        };
        assert!(!keys(&[]).contains(&"composer".to_string()));

        // A layout saved before the column existed loads as it was.
        let saved: LibraryConfig = serde_json::from_value(serde_json::json!({
            "column_layout": [
                { "key": "track", "width": 44.0 },
                { "key": "title", "width": 420.0 },
                { "key": "comment", "width": 220.0 },
            ],
        }))
        .unwrap();
        assert_eq!(keys(&saved.column_layout), ["track", "title", "comment"]);

        let mut on = saved;
        on.column_layout.push(ColumnSpec {
            key: "composer".into(),
            width: 220.,
            label: None,
            fill: false,
        });
        let back: LibraryConfig =
            serde_json::from_value(serde_json::to_value(&on).unwrap()).unwrap();
        assert_eq!(
            keys(&back.column_layout),
            ["track", "title", "comment", "composer"]
        );
    }

    #[test]
    fn builtin_presets_round_trip_through_the_dump() {
        let presets = super::builtin_presets();
        let mut keys: Vec<&str> = presets.iter().map(|(key, _)| *key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), presets.len(), "duplicate preset key");

        for (key, config) in presets {
            let info = rox_dock::PanelInfo::panel(serde_json::to_value(&config).unwrap());
            let back: LibraryConfig = crate::panel::config_from_info(&info);

            let layout_keys = |layout: &[ColumnSpec]| -> Vec<String> {
                layout.iter().map(|spec| spec.key.clone()).collect()
            };
            assert!(!config.column_layout.is_empty(), "{key}");
            assert_eq!(
                layout_keys(&back.column_layout),
                layout_keys(&config.column_layout),
                "{key}"
            );

            assert_eq!(back.row_height, config.row_height, "{key}");
            assert_eq!(back.head_height, config.head_height, "{key}");
            assert_eq!(back.head_text, config.head_text, "{key}");
            assert!(back.headers == config.headers, "{key}");
            assert!(back.group_by == config.group_by, "{key}");
            assert_eq!(back.orders, config.orders, "{key}");
            assert_eq!(back.follow_playing, config.follow_playing, "{key}");
            assert_eq!(back.smooth_follow, config.smooth_follow, "{key}");
            assert_eq!(back.art_rounding, config.art_rounding, "{key}");
            assert_eq!(back.art_margin, config.art_margin, "{key}");
            assert_eq!(back.header_gap_above, config.header_gap_above, "{key}");
            assert_eq!(back.header_flush, config.header_flush, "{key}");
            assert_eq!(back.stripes, config.stripes, "{key}");
            assert_eq!(back.row_borders, config.row_borders, "{key}");
            assert!(back.chrome.title.is_none(), "{key}");
        }
    }

    #[test]
    fn header_gaps_load_every_saved_form() {
        let line = serde_json::json!([
            "album",
            "spacer",
            { "item": "spacer", "variant": "medium" },
            "divider",
            { "item": "divider", "variant": "bar" },
        ]);
        let config: LibraryConfig = serde_json::from_value(serde_json::json!({
            "header_compact": line.clone(),
            "header_lines": [["artist"], line.clone()],
        }))
        .unwrap();

        let pieces = vec![
            HeadPiece::Album,
            HeadPiece::Spacer(GapLength::Stretch),
            HeadPiece::Spacer(GapLength::Medium),
            HeadPiece::Divider(DividerStyle::Stretch),
            HeadPiece::Divider(DividerStyle::Bar),
        ];
        assert!(config.header_compact == pieces);
        assert!(config.header_lines == vec![vec![HeadPiece::Artist], pieces]);

        let saved = serde_json::to_value(&config).unwrap();
        assert_eq!(saved["header_compact"], line);
        assert_eq!(saved["header_lines"], serde_json::json!([["artist"], line]));
    }

    #[test]
    fn the_room_left_goes_to_the_columns_that_fill() {
        let columns = [(40., false), (300., true), (200., true), (60., false)];

        assert_eq!(
            filled_widths(&columns, 1100.),
            [40., 600., 400., 60.],
            "in proportion to their own widths"
        );
        assert_eq!(
            filled_widths(&columns, 400.),
            [40., 300., 200., 60.],
            "never under their own widths"
        );
        assert_eq!(
            filled_widths(&[(40., false), (60., false)], 900.),
            [40., 60.],
            "nothing fills, nothing moves"
        );
    }

    #[test]
    fn a_fill_saves_only_where_its_set() {
        let layout: Vec<ColumnSpec> = serde_json::from_value(serde_json::json!([
            { "key": "title", "width": 280.0, "fill": true },
            { "key": "cover", "width": 48.0, "label": " " },
        ]))
        .unwrap();

        assert_eq!(
            fill_widths(&layout),
            HashMap::from([("title".to_string(), 280.)])
        );
        assert_eq!(
            label_overrides(&layout)["cover"],
            " ",
            "a blank header is kept"
        );
        assert_eq!(
            serde_json::to_value(&layout).unwrap(),
            serde_json::json!([
                { "key": "title", "width": 280.0, "fill": true },
                { "key": "cover", "width": 48.0, "label": " " },
            ])
        );
    }
}
