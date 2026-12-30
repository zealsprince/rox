use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    App, Context, Div, DragMoveEvent, Entity, EventEmitter, FocusHandle, Focusable, KeyDownEvent,
    Modifiers, MouseButton, MouseDownEvent, PathPromptOptions, Pixels, ScrollStrategy,
    ScrollWheelEvent, SharedString, Stateful, Subscription, UniformListScrollHandle, WeakEntity,
    Window, div, prelude::*, px, rems, svg, uniform_list,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::menu::{ContextMenuExt, DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_component::scroll::Scrollbar;
use gpui_component::tooltip::Tooltip;
use gpui_component::{Icon, IconName, Sizable};
use rox_dock::{Panel, PanelEvent, TabPanel};
use serde::{Deserialize, Serialize};

use rox_panel_api::actions::{
    CutPlaylistItem, FocusSearch, PLAYLISTS_UNDO_CONTEXT, PastePlaylistItem, Redo, Undo,
};
use rox_panel_api::pin::Pin;

use crate::assets::icons;
use crate::catalog::LibraryEvent;
use crate::continuation;
use crate::design::{palette, tokens};
use crate::grid_core;
use crate::group_head::{self, ArtSide, HeadPiece, Headers};
use crate::panel::{
    self, AppState, PageBody, PanelChrome, PanelSettings, Query, ResumeIdle, Rows, ScrubState,
    Section,
};
use crate::panel_settings;
use crate::query::search::{SearchBox, SearchEvent};
use crate::query::shared_query::{
    QueryFields, QueryFieldsMut, QueryFilter, QuerySource, SharedQueryEvent,
};
use crate::selection::SelectionEvent;
use crate::settings::ui as settings_ui;
use crate::track_ui::track_cells;
use crate::track_ui::track_columns::{
    self, ART_MARGIN_MAX, Column, ColumnGroup, ColumnHost, GroupTrack, HEAD_GAP_MAX,
    HEAD_HEIGHT_MAX, HEAD_TEXT_MAX, HEAD_TEXT_MIN, HEAD_TEXT_STOCK, HeadSlot, HeadingHost,
    ROW_HEIGHT_MAX, ROW_HEIGHT_MIN, ROW_HEIGHT_STOCK, ROW_SPACING_MAX, SourceMark,
};
use crate::track_ui::track_drag::PlayDrag;
use crate::unknown_play::{self, Lookup, Picker};
use rox_library::cue::TrackKey;
use rox_library::playlist_file::Format;
use rox_library::playlist_folders::{Folders, Item};
use rox_library::playlists::{Playlist, PlaylistKind, PlaylistTrack, Stored};
use rox_library::projection::{FilterSet, Filterable, Term, parse_query};
use rox_panel_kit::EdgeScroll;
use rox_panel_kit::config::{default_true, is_false};
use rox_services::catalog::MirrorEdit;
use rox_services::plugin_playlists::Edits;

mod drop;
mod folders;
mod keys;
mod rows;
mod settings_pages;

const ART_ROUNDING_MAX: f32 = 24.;

fn default_head_text() -> f32 {
    HEAD_TEXT_STOCK
}

const ROW_HEIGHT_DEFAULT: f32 = 24.;

fn columns() -> Vec<Column> {
    vec![
        Column {
            key: "cover",
            label: rox_i18n::t!("columns-cover"),
            default_on: false,
            group: ColumnGroup::Basics,
        },
        Column {
            key: "number",
            label: rox_i18n::t!("columns-number"),
            default_on: true,
            group: ColumnGroup::Basics,
        },
        Column {
            key: "name",
            label: rox_i18n::t!("columns-name"),
            default_on: true,
            group: ColumnGroup::Basics,
        },
        Column {
            key: "artist",
            label: rox_i18n::t!("head-piece-artist"),
            default_on: true,
            group: ColumnGroup::Basics,
        },
        Column {
            key: "album",
            label: rox_i18n::t!("head-piece-album"),
            default_on: false,
            group: ColumnGroup::Basics,
        },
        Column {
            key: "year",
            label: rox_i18n::t!("head-piece-year"),
            default_on: false,
            group: ColumnGroup::Basics,
        },
        Column {
            key: "genre",
            label: rox_i18n::t!("head-piece-genre"),
            default_on: false,
            group: ColumnGroup::Basics,
        },
        Column {
            key: "duration",
            label: rox_i18n::t!("info-item-duration"),
            default_on: false,
            group: ColumnGroup::Basics,
        },
        Column {
            key: "source",
            label: rox_i18n::t!("columns-source"),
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
            default_on: true,
            group: ColumnGroup::Basics,
        },
        Column {
            key: "favourite",
            label: rox_i18n::t!("info-item-favourite"),
            default_on: true,
            group: ColumnGroup::Basics,
        },
    ]
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaylistsConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    pub expanded: Vec<i64>,
    #[serde(default)]
    pub reversed: Vec<i64>,
    /// The folded folders, by id. An exported workspace leaves them out, by this key's name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folded_folders: Vec<i64>,
    pub headers: Headers,
    pub columns: Vec<String>,
    #[serde(default)]
    pub search: bool,
    #[serde(default)]
    pub query_source: QuerySource,
    #[serde(default)]
    pub query: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_height: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head_height: Option<f32>,
    #[serde(default)]
    pub row_spacing: f32,
    #[serde(default = "default_head_text")]
    pub head_text: f32,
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
    #[serde(default)]
    pub header_flush: bool,
    #[serde(
        default,
        serialize_with = "panel::serialize_items",
        deserialize_with = "panel::deserialize_items"
    )]
    pub header_compact: Vec<HeadPiece>,
    #[serde(
        default,
        serialize_with = "panel::serialize_items",
        deserialize_with = "panel::deserialize_items"
    )]
    pub header_name_line: Vec<HeadPiece>,
    #[serde(
        default,
        serialize_with = "panel::serialize_items",
        deserialize_with = "panel::deserialize_items"
    )]
    pub header_meta_line: Vec<HeadPiece>,
    #[serde(default)]
    pub compact_plays: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub source_icon: bool,
    #[serde(default = "default_true")]
    pub stripes: bool,
    #[serde(default = "default_true")]
    pub row_borders: bool,
    #[serde(default)]
    pub follow_playing: bool,
    #[serde(default)]
    pub resume_playing: bool,
    #[serde(default)]
    pub smooth_follow: bool,
    #[serde(default)]
    pub scroll_row: usize,
}

impl Default for PlaylistsConfig {
    fn default() -> Self {
        PlaylistsConfig {
            chrome: PanelChrome::default(),
            expanded: Vec::new(),
            reversed: Vec::new(),
            folded_folders: Vec::new(),
            headers: Headers::Off,
            columns: track_columns::default_columns(&columns()),
            search: false,
            query_source: QuerySource::default(),
            query: String::new(),
            row_height: None,
            head_height: None,
            row_spacing: 0.,
            head_text: HEAD_TEXT_STOCK,
            art_rounding: 0.,
            art_side: ArtSide::default(),
            art_margin: 0.,
            header_gap_above: 0.,
            header_gap_below: 0.,
            header_art: true,
            header_flush: false,
            header_compact: Vec::new(),
            header_name_line: Vec::new(),
            header_meta_line: Vec::new(),
            compact_plays: false,
            source_icon: false,
            stripes: true,
            row_borders: true,
            follow_playing: false,
            resume_playing: false,
            smooth_follow: false,
            scroll_row: 0,
        }
    }
}

pub fn builtin_presets() -> Vec<(&'static str, PlaylistsConfig)> {
    vec![
        (
            "playlists-preset-albums",
            PlaylistsConfig {
                headers: Headers::Expanded,
                columns: ["number", "name", "duration", "rating"]
                    .map(String::from)
                    .into(),
                art_rounding: 6.,
                header_gap_above: 8.,
                ..PlaylistsConfig::default()
            },
        ),
        (
            "playlists-preset-classic",
            PlaylistsConfig {
                columns: ["number", "name", "artist", "album", "duration", "plays"]
                    .map(String::from)
                    .into(),
                compact_plays: true,
                row_borders: false,
                ..PlaylistsConfig::default()
            },
        ),
        (
            "playlists-preset-covers",
            PlaylistsConfig {
                columns: ["cover", "name", "artist", "album", "duration"]
                    .map(String::from)
                    .into(),
                stripes: false,
                ..PlaylistsConfig::default()
            },
        ),
        (
            "playlists-preset-minimal",
            PlaylistsConfig {
                columns: ["name", "artist"].map(String::from).into(),
                stripes: false,
                row_borders: false,
                ..PlaylistsConfig::default()
            },
        ),
    ]
}

fn fold_head_lines(config: &PlaylistsConfig) -> (Vec<HeadPiece>, Vec<HeadPiece>, Vec<HeadPiece>) {
    let fold = |saved: &[HeadPiece], stock: fn() -> Vec<HeadPiece>| {
        if saved.is_empty() {
            stock()
        } else {
            panel::dedup(group_head::PIECES, saved.to_vec())
        }
    };
    (
        fold(&config.header_compact, group_head::stock_compact),
        fold(&config.header_name_line, group_head::stock_name_line),
        fold(&config.header_meta_line, group_head::stock_meta_line),
    )
}

fn play_order(config: &PlaylistsConfig, playlist_id: i64, mut ids: Vec<i64>) -> Vec<i64> {
    if config.reversed.contains(&playlist_id) {
        ids.reverse();
    }
    ids
}

/// Plays the playlist `id` in its own order, for where no Playlists panel lists it.
pub fn play_playlist(state: &AppState, id: i64, cx: &mut App) {
    let ids = state.library.read(cx).playlist_ids(id);
    play_lists(state, vec![(id, ids)], None, None, cx);
}

/// Plays playlists one after another, each as its id and tracks, or on from `start_track`.
fn play_lists(
    state: &AppState,
    lists: Vec<(i64, Vec<i64>)>,
    start_track: Option<i64>,
    folder: Option<String>,
    cx: &mut App,
) {
    let library = state.library.read(cx);
    let mut ids = Vec::new();
    let mut keys = Vec::new();
    let mut heard = Vec::new();
    for (playlist_id, tracks) in lists {
        let context = library.playlist_context(playlist_id);

        for id in tracks {
            let key = library.queue_keys_for(&[id]).ok();
            let Some(key) = key.and_then(|mut keys| keys.pop()) else {
                continue;
            };

            ids.push(id);
            keys.push(key);
            heard.push(context.clone());
        }
    }
    if keys.is_empty() {
        return;
    }

    let start = start_track
        .and_then(|t| ids.iter().position(|&x| x == t))
        .unwrap_or(0);
    let source = unknown_play::session_source();
    state.player.update(cx, |player, cx| {
        match start_track {
            Some(_) => player.play_at(keys, start, cx),
            None => player.play_whole(keys, cx),
        }

        // After the play, never before: starting a session clears the scope and the pick.
        player.set_scope(continuation::Scope::View(ids.into()));
        player.set_unknown_source(source);
        player.set_contexts(heard);
        if let Some(folder) = folder {
            player.set_played_from(folder);
        }
    });
}

fn play_index(ids: &[i64], reversed: bool, pos: u32, track_id: i64) -> Option<usize> {
    let stored = (pos as usize).checked_sub(1);
    let at = match reversed {
        true => stored.and_then(|stored| ids.len().checked_sub(stored + 1)),
        false => stored,
    };

    match at.filter(|&at| ids.get(at) == Some(&track_id)) {
        Some(at) => Some(at),
        None => ids.iter().position(|&id| id == track_id),
    }
}

fn menu_tracks(rows: &[Row], selected: &HashSet<i64>, member_id: i64, track_id: i64) -> Vec<i64> {
    if !selected.contains(&member_id) {
        return vec![track_id];
    }

    rows.iter()
        .filter_map(|row| match row {
            Row::Track(t) if selected.contains(&t.member_id) => Some(t.track_id),
            _ => None,
        })
        .collect()
}

/// The rows of the tracks under the album heading at `ix`.
fn heading_run(rows: &[Row], ix: usize) -> Option<Range<usize>> {
    let is_track = |row: &Row| matches!(row, Row::Track(_));
    let start = ix + rows.get(ix..)?.iter().position(is_track)?;
    let len = rows[start..].iter().take_while(|row| is_track(row)).count();

    Some(start..start + len)
}

/// What a playlist's head shows where its track count sits.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Tally {
    Tracks(u64),
    /// Its rules can't be read here, so there's no count to give.
    Locked,
}

impl Tally {
    fn of(stored: Option<&Stored>, count: u64) -> Tally {
        if stored.is_some_and(|stored| stored.locked().is_some()) {
            Tally::Locked
        } else {
            Tally::Tracks(count)
        }
    }
}

/// Where a playlist's rows stand in the folders.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Place {
    /// The folder the playlist is in, `None` at the top level.
    folder: Option<i64>,
    depth: usize,
}

#[allow(clippy::large_enum_variant)]
enum Row {
    Folder {
        id: i64,
        name: String,
        depth: usize,
        open: bool,
        /// The tracks of the playlists in it and in every folder under it.
        tracks: u64,
    },
    Head {
        id: i64,
        place: Place,
        name: String,
        tally: Tally,
        expanded: bool,
        favourite: bool,
        smart: bool,
        reversed: bool,
        /// The edits its service takes, for a playlist that mirrors one.
        service: Option<Service>,
    },
    Album {
        group: u32,
        place: Place,
    },
    AlbumMeta {
        group: u32,
        place: Place,
    },
    Track(TrackRow),
}

#[derive(Clone)]
struct Service {
    source: String,
    edits: Edits,
    icon: SharedString,
}

struct TrackRow {
    playlist_id: i64,
    place: Place,
    member_id: i64,
    track_id: i64,
    smart: bool,
    /// Its playlist's membership can't change from rox.
    fixed: bool,
    pos: u32,
    title: String,
    artist: String,
    album: String,
    title_reading: String,
    artist_reading: String,
    album_reading: String,
    year: u16,
    genre: String,
    duration_ms: u32,
    rating: u8,
    plays: u32,
    path: String,
    source: String,
}

fn settle(rows: &mut [Row], place: Place, fixed: bool) {
    for row in rows {
        if let Row::Track(t) = row {
            t.place = place;
            t.fixed = fixed;
        }
    }
}

/// Forced negative so it can't collide with a real member id: `member < 0` means "from a query".
fn smart_key(playlist_id: i64, track_id: i64) -> i64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in playlist_id
        .to_le_bytes()
        .iter()
        .chain(track_id.to_le_bytes().iter())
    {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }

    -(((hash >> 1) as i64) | 1)
}

impl TrackRow {
    fn new(
        playlist_id: i64,
        pos: u32,
        t: &PlaylistTrack,
        plays: u32,
        sort: rox_services::catalog::SortNames,
        smart: bool,
    ) -> TrackRow {
        TrackRow {
            playlist_id,
            place: Place::default(),
            member_id: if smart {
                smart_key(playlist_id, t.track_id)
            } else {
                t.member_id
            },
            track_id: t.track_id,
            smart,
            fixed: false,
            pos,
            title: t.title.clone(),
            artist: t.artist.clone(),
            album: t.album.clone(),
            title_reading: sort.title,
            artist_reading: sort.artist,
            album_reading: sort.album,
            year: t.year,
            genre: t.genre.clone(),
            duration_ms: t.duration_ms,
            rating: t.rating,
            plays,
            path: t.path.clone(),
            source: t.source.clone(),
        }
    }
}

fn group_track(t: &PlaylistTrack) -> GroupTrack<'_> {
    GroupTrack {
        album: &t.album,
        album_artist: &t.album_artist,
        artist: &t.artist,
        year: t.year,
        genre: &t.genre,
        codec: &t.codec,
        bitrate_kbps: t.bitrate_kbps,
        sample_rate_hz: t.sample_rate_hz,
        bit_depth: t.bit_depth,
        duration_ms: t.duration_ms,
        track_id: t.track_id,
    }
}

#[derive(Clone)]
struct TrackDrag {
    members: Arc<[i64]>,
    title: SharedString,
}

/// A playlist or a folder on its way to another folder.
struct FilingDrag {
    item: Item,
    name: SharedString,
    /// Where it is now.
    from: Option<i64>,
    /// The folders it can't go in: itself and every one under it.
    blocked: Arc<[i64]>,
}

impl FilingDrag {
    /// Whether a drop on `folder` would move it.
    fn goes_to(&self, folder: Option<i64>) -> bool {
        folder != self.from && folder.is_none_or(|folder| !self.blocked.contains(&folder))
    }
}

struct TrackDragPreview {
    title: SharedString,
    extra: usize,
}

impl Render for TrackDragPreview {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let label = if self.extra > 0 {
            SharedString::from(format!(
                "{} +{}",
                self.title,
                rox_i18n::format::format_int(self.extra as i64)
            ))
        } else {
            self.title.clone()
        };
        div()
            .px(tokens::SPACE_SM)
            .py(tokens::SPACE_XS)
            .rounded(tokens::RADIUS)
            .bg(palette::bg_control())
            .text_color(palette::text())
            .child(label)
    }
}

pub struct PlaylistsPanel {
    state: AppState,
    config: PlaylistsConfig,
    search: Entity<SearchBox>,
    resync_box: bool,
    selection_ids: Vec<i64>,
    applied_query: String,
    applied_filter: FilterSet,
    rows: Vec<Row>,
    /// The library's folders as of the last build of the rows.
    folders: Folders,
    edge_scroll: EdgeScroll,
    albums: Vec<track_columns::AlbumGroup>,
    expanded: HashSet<i64>,
    /// Expanded smart lists' member paths, kept until the library reloads.
    smart_paths: HashMap<i64, String>,
    /// A listed smart playlist's rules read plays or when a track was last played.
    reads_listens: bool,
    sources: HashMap<String, SourceMark>,
    favourites: HashSet<i64>,
    playing_key: Option<TrackKey>,
    playing: Option<i64>,
    selected: HashSet<i64>,
    drag_gen: u64,
    drag_set: Option<(u64, Arc<[i64]>)>,
    anchor: Option<i64>,
    cursor: Option<keys::Spot>,
    /// Cut and waiting to be pasted into a folder.
    cut: Option<Item>,
    menu_row: Option<usize>,
    refusal: Option<SharedString>,
    seeking: bool,
    finding_gen: u64,
    picker: Picker,
    row_height: f32,
    row_spacing: f32,
    head_height: f32,
    head_text: f32,
    art_rounding: f32,
    art_side: ArtSide,
    art_margin: f32,
    header_gap_above: f32,
    header_gap_below: f32,
    header_art: bool,
    header_flush: bool,
    header_compact: Vec<HeadPiece>,
    header_name_line: Vec<HeadPiece>,
    header_meta_line: Vec<HeadPiece>,
    compact_plays: bool,
    stripes: bool,
    row_borders: bool,
    row_scrub: ScrubState,
    row_spacing_scrub: ScrubState,
    head_scrub: ScrubState,
    head_text_scrub: ScrubState,
    art_scrub: ScrubState,
    art_margin_scrub: ScrubState,
    header_gap_above_scrub: ScrubState,
    header_gap_below_scrub: ScrubState,
    value_edit: panel::ValueEdit,
    follow_playing: bool,
    smooth_follow: bool,
    followed_row: Option<usize>,
    resume_playing: bool,
    resume_idle: ResumeIdle,
    glide_to: Option<usize>,
    glide_tick: Instant,
    restore_scroll: Option<usize>,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
    tab_panel: Option<WeakEntity<TabPanel>>,
    _library_changed: Subscription,
    _player_changed: Subscription,
    _thumbs_changed: Subscription,
    _search_events: Subscription,
    _query_changed: Subscription,
    _selection_changed: Subscription,
}

impl PlaylistsPanel {
    pub fn new(
        state: AppState,
        config: PlaylistsConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let expanded: HashSet<i64> = config.expanded.iter().copied().collect();

        let _library_changed = cx.subscribe(
            &state.library,
            |this: &mut Self, _, event: &LibraryEvent, cx| {
                if matches!(event, LibraryEvent::Rated) {
                    this.patch_ratings(cx);
                    return;
                }
                if matches!(event, LibraryEvent::Played) {
                    this.on_played(cx);
                    return;
                }
                if matches!(event, LibraryEvent::Updated) {
                    this.smart_paths.clear();
                }
                if matches!(
                    event,
                    LibraryEvent::PlaylistsChanged
                        | LibraryEvent::Updated
                        | LibraryEvent::PlaysReloaded
                ) {
                    this.refresh(cx);
                }
            },
        );
        let _player_changed = cx.observe(&state.player, |this: &mut Self, _, cx| {
            this.sync_playing(cx)
        });
        let _thumbs_changed = cx.observe(&state.thumbs, |_: &mut Self, _, cx| cx.notify());
        let initial = match config.query_source {
            QuerySource::Global => state.query.read(cx).text().to_string(),
            QuerySource::Local | QuerySource::Selection => config.query.clone(),
        };
        let search = cx.new(|cx| SearchBox::new("query-search", &initial, window, cx).small());
        let _search_events = cx.subscribe_in(&search, window, Self::on_search_event);
        let _query_changed = cx.subscribe(
            &state.query,
            |this: &mut Self, _, _: &SharedQueryEvent, cx| this.on_shared_query_changed(cx),
        );
        let selection_ids = state.selection.read(cx).tracks().to_vec();
        let _selection_changed = cx.subscribe(
            &state.selection,
            |this: &mut Self, _, event: &SelectionEvent, cx| {
                this.on_selection_changed(event.source, cx);
            },
        );

        let row_height =
            track_columns::fold_row_height(config.row_height, ROW_HEIGHT_DEFAULT, ROW_HEIGHT_MAX);
        let head_height =
            track_columns::fold_row_height(config.head_height, row_height, HEAD_HEIGHT_MAX);
        let (header_compact, header_name_line, header_meta_line) = fold_head_lines(&config);
        let mut this = PlaylistsPanel {
            state,
            search,
            resync_box: false,
            selection_ids,
            applied_query: String::new(),
            applied_filter: FilterSet::default(),
            rows: Vec::new(),
            folders: Folders::default(),
            edge_scroll: EdgeScroll::default(),
            albums: Vec::new(),
            expanded,
            smart_paths: HashMap::new(),
            reads_listens: false,
            sources: HashMap::new(),
            favourites: HashSet::new(),
            playing_key: None,
            playing: None,
            selected: HashSet::new(),
            drag_gen: 0,
            drag_set: None,
            anchor: None,
            cursor: None,
            cut: None,
            menu_row: None,
            refusal: None,
            seeking: false,
            finding_gen: 0,
            picker: Picker::default(),
            row_height,
            row_spacing: track_columns::fold_margin(config.row_spacing, ROW_SPACING_MAX),
            head_height,
            head_text: track_columns::fold_head_text(config.head_text),
            art_rounding: config.art_rounding,
            art_side: config.art_side,
            art_margin: track_columns::fold_margin(config.art_margin, ART_MARGIN_MAX),
            header_gap_above: track_columns::fold_margin(config.header_gap_above, HEAD_GAP_MAX),
            header_gap_below: track_columns::fold_margin(config.header_gap_below, HEAD_GAP_MAX),
            header_art: config.header_art,
            header_flush: config.header_flush,
            header_compact,
            header_name_line,
            header_meta_line,
            compact_plays: config.compact_plays,
            stripes: config.stripes,
            row_borders: config.row_borders,
            row_scrub: ScrubState::default(),
            row_spacing_scrub: ScrubState::default(),
            head_scrub: ScrubState::default(),
            head_text_scrub: ScrubState::default(),
            art_scrub: ScrubState::default(),
            art_margin_scrub: ScrubState::default(),
            header_gap_above_scrub: ScrubState::default(),
            header_gap_below_scrub: ScrubState::default(),
            value_edit: panel::ValueEdit::default(),
            follow_playing: config.follow_playing,
            smooth_follow: config.smooth_follow,
            followed_row: None,
            resume_playing: config.resume_playing,
            resume_idle: ResumeIdle::default(),
            glide_to: None,
            glide_tick: Instant::now(),
            restore_scroll: (config.scroll_row > 0).then_some(config.scroll_row),
            config,
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle().tab_stop(true),
            tab_panel: None,
            _library_changed,
            _player_changed,
            _thumbs_changed,
            _search_events,
            _query_changed,
            _selection_changed,
        };
        this.refresh(cx);
        this.sync_playing(cx);
        this
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.rebuild(cx);

        if self.follow_playing && self.playing_row() != self.followed_row {
            self.follow_playing(cx);
        }
    }

    /// For opening and folding. The playing track's row moves and the track doesn't, so the
    /// list stays where the user has it.
    fn refold(&mut self, cx: &mut Context<Self>) {
        self.rebuild(cx);
        self.followed_row = self.playing_row();
    }

    fn rebuild(&mut self, cx: &mut Context<Self>) {
        self.refresh_query(cx);
        let cursor_row = self.cursor_row();
        let terms = parse_query(&self.applied_query);
        let searching = !self.applied_query.is_empty() || !self.applied_filter.is_empty();
        let library = self.state.library.read(cx);
        let favourites = library.favourite_ids();
        let mut rows = Vec::new();
        let mut albums = Vec::new();
        let mut sources = HashMap::new();
        let mut reads_listens = false;

        let mut playlists: Vec<Option<Playlist>> =
            library.playlists().into_iter().map(Some).collect();
        let listed: HashSet<i64> = playlists.iter().flatten().map(|p| p.id).collect();
        let folders = library.playlist_folders();
        // A search looks in every folder, folded or not, and lists the ones it found something in.
        let folded: &[i64] = match searching {
            true => &[],
            false => &self.config.folded_folders,
        };
        let outline = folders::outline(&playlists, &folders, folded);
        let mut unproven: Vec<(usize, Row)> = Vec::new();
        let mut counts: HashMap<i64, u64> = HashMap::new();

        for line in outline {
            let (at, place) = match line {
                folders::Line::Folder { id, name, depth } => {
                    let row = Row::Folder {
                        id,
                        name,
                        depth,
                        open: !folded.contains(&id),
                        tracks: 0,
                    };
                    if searching {
                        unproven.retain(|(above, _)| *above < depth);
                        unproven.push((depth, row));
                    } else {
                        rows.push(row);
                    }
                    continue;
                }

                folders::Line::Playlist { at, place } => (at, place),
            };
            let Some(playlist) = playlists[at].take() else {
                continue;
            };
            let expanded = self.expanded.contains(&playlist.id);

            let show_tracks = expanded || searching;
            let smart = playlist.kind == PlaylistKind::Smart;

            let stored = smart.then(|| library.playlist_stored(playlist.id));
            let tally = |count| Tally::of(stored.as_ref(), count);
            let def = stored.clone().and_then(Stored::readable);
            reads_listens |= def.as_ref().is_some_and(|def| def.reads_listens());
            let (count, all) = match (&def, show_tracks) {
                (Some(def), true) => {
                    let rows = library.smart_tracks(def, &mut self.smart_paths);
                    (rows.len() as u64, rows)
                }
                (Some(def), false) => (library.smart_ids(def).len() as u64, Vec::new()),
                (None, _) if smart => (0, Vec::new()),
                (None, true) => (playlist.tracks, library.playlist_tracks(playlist.id)),
                (None, false) => (playlist.tracks, Vec::new()),
            };
            counts.insert(playlist.id, count);

            let mut visible: Vec<usize> = if searching {
                (0..all.len())
                    .filter(|&i| self.track_visible(&terms, &all[i]))
                    .collect()
            } else {
                (0..all.len()).collect()
            };
            let reversed = self.is_reversed(playlist.id);
            if reversed {
                visible.reverse();
            }
            if searching && visible.is_empty() {
                continue;
            }

            unproven.retain(|(above, _)| *above < place.depth);
            rows.extend(unproven.drain(..).map(|(_, row)| row));
            let service = playlist.source.clone().map(|source| Service {
                edits: library.mirror_edits(playlist.id).unwrap_or_default(),
                icon: rox_services::plugins::icon(&source).unwrap_or_else(|| icons::PLUG.into()),
                source,
            });
            let fixed = service.as_ref().is_some_and(|service| !service.edits.items);
            let first_track = rows.len() + 1;
            rows.push(Row::Head {
                id: playlist.id,
                place,
                name: playlist.name,
                tally: tally(count),
                expanded: show_tracks,
                favourite: playlist.favourite,
                smart,
                reversed,
                service,
            });
            if !show_tracks {
                continue;
            }
            for &i in &visible {
                let source = &all[i].source;
                if !source.is_empty() && !sources.contains_key(source) {
                    sources.insert(source.clone(), SourceMark::resolve(source));
                }
            }
            let ids: Vec<i64> = visible.iter().map(|&i| all[i].track_id).collect();
            let plays = library.plays_for(&ids);
            let plays_of = |t: &PlaylistTrack| plays.get(&t.track_id).copied().unwrap_or(0);

            let sort_of = |t: &PlaylistTrack| library.sort_names_for_id(t.track_id);
            if self.config.headers == Headers::Off {
                for &i in &visible {
                    rows.push(Row::Track(TrackRow::new(
                        playlist.id,
                        (i + 1) as u32,
                        &all[i],
                        plays_of(&all[i]),
                        sort_of(&all[i]),
                        smart,
                    )));
                }
                settle(&mut rows[first_track..], place, fixed);
                continue;
            }

            let mut k = 0;
            while k < visible.len() {
                let mut m = k + 1;
                let head = &all[visible[k]];
                while m < visible.len()
                    && all[visible[m]].album == head.album
                    && all[visible[m]].album_artist == head.album_artist
                {
                    m += 1;
                }
                let group: Vec<GroupTrack> = visible[k..m]
                    .iter()
                    .map(|&i| group_track(&all[i]))
                    .collect();
                albums.push(track_columns::album_group(&group));
                let group = (albums.len() - 1) as u32;
                rows.push(Row::Album { group, place });
                if self.config.headers == Headers::Expanded {
                    rows.push(Row::AlbumMeta { group, place });
                }
                for &i in &visible[k..m] {
                    rows.push(Row::Track(TrackRow::new(
                        playlist.id,
                        (i + 1) as u32,
                        &all[i],
                        plays_of(&all[i]),
                        sort_of(&all[i]),
                        smart,
                    )));
                }
                k = m;
            }
            settle(&mut rows[first_track..], place, fixed);
        }
        // What's left is in a folded folder, whose own count still takes it in.
        for playlist in playlists.iter().flatten() {
            let count = match playlist.kind {
                PlaylistKind::Smart => {
                    let def = library.playlist_stored(playlist.id).readable();
                    reads_listens |= def.as_ref().is_some_and(|def| def.reads_listens());
                    def.map_or(0, |def| library.smart_ids(&def).len() as u64)
                }

                PlaylistKind::Static => playlist.tracks,
            };
            counts.insert(playlist.id, count);
        }

        let totals = folders::track_totals(&folders, counts);
        for row in &mut rows {
            if let Row::Folder { id, tracks, .. } = row {
                *tracks = totals.get(id).copied().unwrap_or(0);
            }
        }

        self.rows = rows;
        self.drag_gen += 1;
        self.albums = albums;
        self.sources = sources;
        self.reads_listens = reads_listens;
        self.folders = folders;
        self.favourites = favourites;
        self.settle_cursor(cursor_row, &listed);

        let live: HashSet<i64> = self
            .rows
            .iter()
            .filter_map(|row| match row {
                Row::Track(t) => Some(t.member_id),
                _ => None,
            })
            .collect();
        self.selected.retain(|member| live.contains(member));
        if self.anchor.is_some_and(|a| !live.contains(&a)) {
            self.anchor = None;
        }
        self.menu_row = None;
        self.refusal = None;
        self.seeking = false;

        if let Some(row) = self.restore_scroll
            && !self.rows.is_empty()
        {
            self.restore_scroll = None;
            self.scroll.scroll_to_item_strict(row, ScrollStrategy::Top);
        }

        cx.notify();
    }

    fn config(&self) -> PlaylistsConfig {
        PlaylistsConfig {
            row_height: Some(self.row_height),
            head_height: Some(self.head_height),
            row_spacing: self.row_spacing,
            head_text: self.head_text,
            art_rounding: self.art_rounding,
            art_side: self.art_side,
            art_margin: self.art_margin,
            header_gap_above: self.header_gap_above,
            header_gap_below: self.header_gap_below,
            header_art: self.header_art,
            header_flush: self.header_flush,
            header_compact: self.header_compact.clone(),
            header_name_line: self.header_name_line.clone(),
            header_meta_line: self.header_meta_line.clone(),
            compact_plays: self.compact_plays,
            stripes: self.stripes,
            row_borders: self.row_borders,
            follow_playing: self.follow_playing,
            resume_playing: self.resume_playing,
            smooth_follow: self.smooth_follow,
            scroll_row: self.scroll_row(),
            ..self.config.clone()
        }
    }

    fn refuse(&mut self, why: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.refusal = Some(why.into());
        self.seeking = false;
        cx.notify();
    }

    fn is_smart(&self, playlist_id: i64) -> bool {
        self.rows
            .iter()
            .any(|row| matches!(row, Row::Head { id, smart, .. } if *id == playlist_id && *smart))
    }

    fn patch_ratings(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<i64> = self
            .rows
            .iter()
            .filter_map(|row| match row {
                Row::Track(t) => Some(t.track_id),
                _ => None,
            })
            .collect();
        if ids.is_empty() {
            return;
        }
        let ratings = self.state.library.read(cx).ratings_for(&ids);
        for row in &mut self.rows {
            if let Row::Track(t) = row
                && let Some(&r) = ratings.get(&t.track_id)
            {
                t.rating = r;
            }
        }
        cx.notify();
    }

    /// A play lands on its own time, so a line the panel is showing stays up through it.
    fn on_played(&mut self, cx: &mut Context<Self>) {
        if self.reads_listens {
            let (refusal, seeking) = (self.refusal.take(), self.seeking);
            self.refresh(cx);
            self.refusal = refusal;
            self.seeking = seeking;
            return;
        }

        let ids: Vec<i64> = self
            .rows
            .iter()
            .filter_map(|row| match row {
                Row::Track(t) => Some(t.track_id),
                _ => None,
            })
            .collect();
        if ids.is_empty() {
            return;
        }

        let plays = self.state.library.read(cx).plays_for(&ids);
        for row in &mut self.rows {
            if let Row::Track(t) = row {
                t.plays = plays.get(&t.track_id).copied().unwrap_or(0);
            }
        }
        cx.notify();
    }

    fn refresh_query(&mut self, cx: &Context<Self>) {
        self.applied_query = self.effective_query(cx);
        self.applied_filter = self.effective_filter(cx);
    }

    fn track_visible(&self, terms: &[Term], t: &PlaylistTrack) -> bool {
        t.passes(terms, &self.applied_filter, crate::settings::fold_case())
    }

    fn sync_playing(&mut self, cx: &mut Context<Self>) {
        let key = self.state.player.read(cx).now_playing().map(|now| now.key);
        if key == self.playing_key {
            return;
        }
        self.playing_key = key;
        let playing = self
            .playing_key
            .as_ref()
            .and_then(|key| self.state.library.read(cx).id_for_key(key));
        if playing != self.playing {
            self.playing = playing;
            if self.follow_playing {
                self.follow_playing(cx);
            }
            cx.notify();
        }
    }

    fn playing_row(&self) -> Option<usize> {
        let id = self.playing?;
        self.rows
            .iter()
            .position(|row| matches!(row, Row::Track(t) if t.track_id == id))
    }

    fn follow_playing(&mut self, cx: &mut Context<Self>) {
        self.followed_row = self.playing_row();
        let Some(row) = self.followed_row else {
            return;
        };
        if self.smooth_follow && !rox_core::settings::reduce_motion() {
            self.glide_to = Some(row);
        } else {
            self.scroll.scroll_to_item(row, ScrollStrategy::Center);
        }
        cx.notify();
    }

    fn touch_resume(&mut self, cx: &mut Context<Self>) {
        if self.resume_playing {
            self.resume_idle.touch(cx, Self::resume_to_playing);
        }
    }

    fn resume_to_playing(&mut self, cx: &mut Context<Self>) {
        if self.resume_playing {
            self.follow_playing(cx);
        }
    }

    fn scroll_row(&self) -> usize {
        if let Some(row) = self.restore_scroll {
            return row;
        }
        let offset = -self.scroll.0.borrow().base_handle.offset().y;
        if offset <= px(0.) {
            return 0;
        }

        let panel_scale = self
            .config
            .chrome
            .theme
            .font_scale
            .map(|s| s.clamp(palette::PANEL_FONT_SCALE_MIN, palette::PANEL_FONT_SCALE_MAX))
            .unwrap_or(1.0);
        let stride = (self.row_height + self.row_spacing) * palette::font_scale() * panel_scale;
        if stride <= 0. {
            return 0;
        }
        (f32::from(offset) / stride) as usize
    }

    fn row_px(&self) -> Pixels {
        palette::scaled_px(self.row_height + self.row_spacing)
    }

    fn row_font_scale(&self) -> f32 {
        (self.row_height / ROW_HEIGHT_STOCK).clamp(0.8, 1.8)
    }

    fn head_lines(&self) -> f32 {
        if self.config.headers == Headers::Expanded {
            2.
        } else {
            1.
        }
    }

    fn gap_above_px(&self) -> Pixels {
        palette::scaled_px(self.header_gap_above)
    }

    fn gap_below_px(&self) -> Pixels {
        palette::scaled_px(self.header_gap_below)
    }

    fn line_px(&self) -> Pixels {
        let lines = self.head_lines();
        let room = f32::from(self.row_px()) * lines
            - f32::from(self.gap_above_px())
            - f32::from(self.gap_below_px());
        px(f32::from(palette::scaled_px(self.head_height))
            .min(room / lines)
            .max(0.))
    }

    fn tile_side(&self) -> Pixels {
        let side = f32::from(self.line_px()) * self.head_lines()
            - f32::from(palette::scaled_px(self.art_margin)) * 2.;
        px(side.max(0.))
    }

    fn head_look(&self) -> group_head::HeadLook {
        group_head::HeadLook {
            tile_side: self.tile_side(),
            show_art: self.header_art,
            show_year: true,
            show_details: true,
            line_px: self.line_px(),
            art_side: self.art_side,
            art_margin: palette::scaled_px(self.art_margin),
            art_rounding: self.art_rounding,
            font_scale: self.head_text / HEAD_TEXT_STOCK,
            album_leads: if self.config.headers == Headers::Expanded {
                group_head::album_leads([
                    self.header_name_line.as_slice(),
                    self.header_meta_line.as_slice(),
                ])
            } else {
                group_head::album_leads([self.header_compact.as_slice()])
            },
        }
    }

    fn on_search_event(
        &mut self,
        _search: &Entity<SearchBox>,
        event: &SearchEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            SearchEvent::Changed => self.on_query_box_changed(cx),
            SearchEvent::FocusChanged => {
                cx.notify();
                panel::refresh_tab_panel(&self.tab_panel, cx);
            }
            SearchEvent::Dismissed => {
                window.focus(&self.focus);
                cx.notify();
                panel::refresh_tab_panel(&self.tab_panel, cx);
            }
            SearchEvent::Submitted => {}
        }
    }

    fn set_search(&mut self, on: bool, cx: &mut Context<Self>) {
        self.config.search = on;
        self.rebuild_query_view(cx);
        panel::refresh_tab_panel(&self.tab_panel, cx);
    }

    /// The panel's own events never reach the dock, and a repaint doesn't arm the debounced save.
    fn request_layout_save(&self, cx: &mut Context<Self>) {
        if let Some(tabs) = self.tab_panel.as_ref().and_then(|w| w.upgrade()) {
            tabs.update(cx, |_, cx| cx.emit(PanelEvent::LayoutChanged));
        }
    }

    fn toggle(&mut self, id: i64, cx: &mut Context<Self>) {
        if !self.expanded.remove(&id) {
            self.expanded.insert(id);
        }
        self.config.expanded = self.expanded.iter().copied().collect();
        self.request_layout_save(cx);
        self.refold(cx);
    }

    /// Opens the playlist `id` and scrolls its head to the top, as a click on a closed head
    /// would. False when the panel doesn't list it.
    pub fn open_playlist(&mut self, id: i64, cx: &mut Context<Self>) -> bool {
        let folder = self
            .state
            .library
            .read(cx)
            .playlist_folders()
            .place(Item::Playlist(id));
        if let Some(folder) = folder {
            self.unfold_to(folder, cx);
        }

        // Opening adds rows below the head only, so its place holds.
        let Some(row) = self
            .rows
            .iter()
            .position(|row| matches!(row, Row::Head { id: head, .. } if *head == id))
        else {
            return false;
        };
        if !self.expanded.contains(&id) {
            self.toggle(id, cx);
        }

        self.scroll.scroll_to_item_strict(row, ScrollStrategy::Top);
        cx.notify();
        true
    }

    fn is_reversed(&self, playlist_id: i64) -> bool {
        self.config.reversed.contains(&playlist_id)
    }

    fn toggle_reversed(&mut self, id: i64, cx: &mut Context<Self>) {
        if self.is_reversed(id) {
            self.config.reversed.retain(|&r| r != id);
        } else {
            self.config.reversed.push(id);
        }

        self.request_layout_save(cx);
        self.refresh(cx);
    }

    fn ordered_ids(&self, playlist_id: i64, cx: &App) -> Vec<i64> {
        let ids = self.state.library.read(cx).playlist_ids(playlist_id);
        play_order(&self.config, playlist_id, ids)
    }

    /// The playlists a play of the item takes in: itself, or every one in the folder in the
    /// order the tree lists them.
    fn lists_in(&self, item: Item, cx: &App) -> Vec<i64> {
        match item {
            Item::Playlist(id) => vec![id],

            Item::Folder(id) => {
                let library = self.state.library.read(cx);
                let playlists: Vec<_> = library.playlists().into_iter().map(Some).collect();
                folders::held_in(&playlists, &library.playlist_folders(), id)
            }
        }
    }

    /// Plays the playlist `id` in the order this panel lists it.
    pub fn play_playlist(&self, id: i64, cx: &mut App) {
        self.play(Item::Playlist(id), None, cx);
    }

    fn play(&self, item: Item, start_track: Option<i64>, cx: &mut App) {
        let lists = self
            .lists_in(item, cx)
            .into_iter()
            .map(|id| (id, self.ordered_ids(id, cx)))
            .collect();
        // A playlist's own name comes with its context.
        let folder = match item {
            Item::Playlist(_) => None,

            Item::Folder(id) => self
                .state
                .library
                .read(cx)
                .playlist_folders()
                .get(id)
                .map(|folder| folder.name.clone()),
        };

        play_lists(&self.state, lists, start_track, folder, cx);
    }

    fn queue(&self, item: Item, next: bool, cx: &mut Context<Self>) {
        let ids: Vec<i64> = self
            .lists_in(item, cx)
            .into_iter()
            .flat_map(|id| self.ordered_ids(id, cx))
            .collect();
        panel::queue_tracks(&self.state, &ids, next, cx);
    }

    fn play_unknown(
        &mut self,
        ix: usize,
        picked: Option<String>,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let Some(Row::Track(t)) = self.rows.get(ix) else {
            return;
        };
        let (unknown_id, artist, title) = (t.track_id, t.artist.clone(), t.title.clone());

        let ids = self.ordered_ids(t.playlist_id, cx);
        let reversed = self.is_reversed(t.playlist_id);
        let Some(at) = play_index(&ids, reversed, t.pos, unknown_id) else {
            return;
        };
        let spot = unknown_play::Spot {
            ids,
            at,
            view: None,
            heard: self.state.library.read(cx).playlist_context(t.playlist_id),
        };

        let (source, label) = match (unknown_play::lookup(picked), window) {
            (Lookup::Ready(source, label), _) => (source, label),

            (Lookup::Ask, Some(window)) => {
                let pick = move |this: &mut Self, source, cx: &mut Context<Self>| {
                    this.play_unknown(ix, Some(source), None, cx);
                };
                Picker::ask(|this: &mut Self| &mut this.picker, pick, self, window, cx);
                return;
            }

            (Lookup::Ask, None) => {
                self.refuse(rox_i18n::t!("history-pick-plugin"), cx);
                return;
            }

            (Lookup::Missing, _) => {
                self.refuse(rox_i18n::t!("history-no-plugins"), cx);
                return;
            }
        };

        self.finding_gen += 1;
        let generation = self.finding_gen;
        self.refuse(unknown_play::finding_line(&label, &title), cx);
        self.seeking = true;

        let found = unknown_play::find(&self.state, &source, artist, title.clone(), cx);
        cx.spawn(async move |this, cx| {
            let found = found.await;
            this.update(cx, |this, cx| {
                if this.finding_gen != generation {
                    return;
                }

                this.seeking = false;
                this.refusal = unknown_play::found(
                    &this.state,
                    unknown_id,
                    spot,
                    found,
                    (source, label),
                    title,
                    cx,
                );
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// GPUI's save prompt has no filter list, so a typed extension wins over the picked format.
    fn export(&self, playlist_id: i64, name: String, format: Format, cx: &mut Context<Self>) {
        let rows = self
            .state
            .library
            .read(cx)
            .playlist_export_rows(playlist_id);
        if rows.is_empty() {
            return;
        }
        let home = dirs::home_dir().unwrap_or_default();
        let file = format!("{name}.{}", format.extension());
        let rx = rox_core::desktop::prompt_for_new_path(
            cx,
            "playlists: export playlist",
            &home,
            Some(file.as_str()),
        );
        cx.spawn(async move |_, _| {
            if let Ok(Ok(Some(path))) = rx.await {
                let format = Format::from_path(&path).unwrap_or(format);
                let text = rox_library::playlist_file::write(format, &rows);
                std::fs::write(path, text).ok();
            }
        })
        .detach();
    }

    fn import(&self, folder: Option<i64>, window: &mut Window, cx: &mut Context<Self>) {
        let rx = rox_core::desktop::prompt_for_paths(
            cx,
            "playlists: import playlist",
            PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: None,
            },
        );
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(mut paths))) = rx.await else {
                return;
            };
            let Some(path) = paths.pop() else {
                return;
            };
            let Ok(text) = std::fs::read_to_string(&path) else {
                return;
            };
            let entries = rox_library::playlist_file::parse(&text);
            if entries.is_empty() {
                return;
            }
            let name = path
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_else(|| rox_i18n::t!("playlists-imported-fallback").to_string());
            let base = path
                .parent()
                .map(|dir| dir.to_path_buf())
                .unwrap_or_default();
            this.update(cx, |this, cx| {
                this.state.library.update(cx, |library, cx| {
                    let made = library.import_playlist(&name, &base, &entries, cx);
                    if let Some(id) = made {
                        library.file_new_playlist(id, folder, cx);
                    }
                });
            })
            .ok();
        })
        .detach();
    }

    fn member_at(&self, ix: usize) -> Option<i64> {
        match self.rows.get(ix) {
            Some(Row::Track(t)) => Some(t.member_id),
            _ => None,
        }
    }

    fn index_of(&self, member: i64) -> Option<usize> {
        self.rows
            .iter()
            .position(|row| matches!(row, Row::Track(t) if t.member_id == member))
    }

    fn selected_members(&self) -> Vec<i64> {
        self.rows
            .iter()
            .filter_map(|row| match row {
                Row::Track(t) if self.selected.contains(&t.member_id) => Some(t.member_id),
                _ => None,
            })
            .collect()
    }

    fn drag_members(&mut self) -> Arc<[i64]> {
        if self.drag_set.as_ref().map(|(generation, _)| *generation) != Some(self.drag_gen) {
            let members: Arc<[i64]> = self.selected_members().into();
            self.drag_set = Some((self.drag_gen, members));
        }
        self.drag_set
            .as_ref()
            .map(|(_, members)| members.clone())
            .unwrap_or_else(|| Arc::from([]))
    }

    fn select(&mut self, ix: usize, modifiers: Modifiers, cx: &mut Context<Self>) {
        let Some(member) = self.member_at(ix) else {
            return;
        };
        if modifiers.shift {
            let anchor_ix = self.anchor.and_then(|a| self.index_of(a)).unwrap_or(ix);
            let (lo, hi) = (anchor_ix.min(ix), anchor_ix.max(ix));

            let range: Vec<_> = self.rows[lo..=hi]
                .iter()
                .filter_map(|row| match row {
                    Row::Track(t) => Some(t.member_id),
                    _ => None,
                })
                .collect();

            if modifiers.secondary() {
                self.selected.extend(range);
            } else {
                self.selected = range.into_iter().collect();
            }
            if self.anchor.is_none() {
                self.anchor = Some(member);
            }
        } else if modifiers.secondary() {
            if !self.selected.insert(member) {
                self.selected.remove(&member);
            }
            self.anchor = Some(member);
        } else {
            self.selected = HashSet::from([member]);
            self.anchor = Some(member);
        }
        self.cursor = Some(keys::Spot::Track(member));
        self.drag_gen += 1;
        self.publish_selection(cx);
        cx.notify();
    }

    fn select_all(&mut self, cx: &mut Context<Self>) {
        let members = self
            .rows
            .iter()
            .filter_map(|row| match row {
                Row::Track(t) => Some(t.member_id),
                _ => None,
            })
            .collect::<Vec<_>>();
        if members.is_empty() {
            return;
        }
        self.anchor = members.first().copied();
        self.cursor = self.anchor.map(keys::Spot::Track);
        self.selected = members.into_iter().collect();
        self.drag_gen += 1;
        self.publish_selection(cx);
        cx.notify();
    }

    fn publish_selection(&self, cx: &mut Context<Self>) {
        let ids: Vec<i64> = self
            .rows
            .iter()
            .filter_map(|row| match row {
                Row::Track(t) if self.selected.contains(&t.member_id) => Some(t.track_id),
                _ => None,
            })
            .collect();
        if ids.is_empty() {
            return;
        }
        let source = cx.entity_id();
        self.state
            .selection
            .update(cx, |selection, cx| selection.set(ids, source, cx));
    }

    fn remove_members(&mut self, members: Vec<i64>, cx: &mut Context<Self>) {
        if members.is_empty() {
            return;
        }

        let (members, smart): (Vec<i64>, Vec<i64>) =
            members.into_iter().partition(|&member| member > 0);
        if !smart.is_empty() {
            self.refuse(rox_i18n::t!("playlists-refuse-edit-query"), cx);
        }
        if members.is_empty() {
            return;
        }
        self.state.library.update(cx, |library, cx| {
            library.remove_playlist_members(&members, cx);
        });
    }

    fn deselect(&mut self, cx: &mut Context<Self>) {
        if self.cursor.take().is_some() {
            cx.notify();
        }
        if self.selected.is_empty() {
            return;
        }
        self.selected.clear();
        self.anchor = None;
        self.drag_gen += 1;
        let source = cx.entity_id();
        self.state
            .selection
            .update(cx, |selection, cx| selection.set(Vec::new(), source, cx));
        cx.notify();
    }

    /// What makes a new playlist or folder, in `folder` or at the top level.
    fn new_items(&self, menu: PopupMenu, folder: Option<i64>, cx: &mut Context<Self>) -> PopupMenu {
        let state = self.state.clone();
        let smart_state = self.state.clone();
        let folder_state = self.state.clone();
        let [plain, smart, nested, import] = [(); 4].map(|_| self.unfolder(folder, cx));
        menu.item(
            PopupMenuItem::new(rox_i18n::t!("playlists-new"))
                .icon(Icon::default().path(icons::PLUS))
                .on_click(move |_, _, cx| {
                    plain(cx);
                    rox_panel_api::openers::playlist_create_in(state.clone(), folder, cx);
                }),
        )
        .item(
            PopupMenuItem::new(rox_i18n::t!("playlists-new-smart"))
                .icon(Icon::default().path(icons::FUNNEL))
                .on_click(move |_, _, cx| {
                    smart(cx);
                    rox_panel_api::openers::smart_playlist(smart_state.clone(), None, folder, cx);
                }),
        )
        .item(
            PopupMenuItem::new(rox_i18n::t!("playlists-new-folder"))
                .icon(Icon::default().path(icons::FOLDER_PLUS))
                .on_click(move |_, _, cx| {
                    nested(cx);
                    rox_panel_api::openers::playlist_folder_create(
                        folder_state.clone(),
                        folder,
                        None,
                        cx,
                    );
                }),
        )
        .item(
            PopupMenuItem::new(rox_i18n::t!("playlists-import"))
                .icon(Icon::default().path(icons::DOWNLOAD))
                .on_click(cx.listener(move |this, _, window, cx| {
                    import(cx);
                    this.import(folder, window, cx);
                })),
        )
    }
}

impl ColumnHost for PlaylistsPanel {
    fn column_shown(&self, key: &str) -> bool {
        self.config.columns.iter().any(|k| k == key)
    }

    fn set_column(&mut self, key: &'static str, on: bool, cx: &mut Context<Self>) {
        let has = self.column_shown(key);
        if on && !has {
            self.config.columns.push(key.to_string());
        } else if !on {
            self.config.columns.retain(|k| k != key);
        }
        self.request_layout_save(cx);
        cx.notify();
    }
}

impl HeadingHost for PlaylistsPanel {
    fn headers(&self) -> Headers {
        self.config.headers
    }

    fn set_headers(&mut self, headers: Headers, cx: &mut Context<Self>) {
        if self.config.headers == headers {
            return;
        }
        self.config.headers = headers;
        self.request_layout_save(cx);
        self.refresh(cx);
    }
}

impl QueryFilter for PlaylistsPanel {
    fn query_fields(&self) -> QueryFields<'_> {
        QueryFields {
            shared: &self.state.query,
            selection: &self.state.selection,
            query_box: &self.search,
            source: self.config.query_source,
            query: &self.config.query,
            box_shown: self.config.search,
            selection_ids: &self.selection_ids,
        }
    }

    fn query_fields_mut(&mut self) -> QueryFieldsMut<'_> {
        QueryFieldsMut {
            source: &mut self.config.query_source,
            query: &mut self.config.query,
            box_shown: &mut self.config.search,
            resync: &mut self.resync_box,
            selection_ids: &mut self.selection_ids,
        }
    }

    fn rebuild_query_view(&mut self, cx: &mut Context<Self>) {
        self.refresh(cx);
    }

    fn after_query_change(&mut self, cx: &mut Context<Self>) {
        panel::refresh_tab_panel(&self.tab_panel, cx);
    }
}

impl EventEmitter<PanelEvent> for PlaylistsPanel {}

impl Focusable for PlaylistsPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for PlaylistsPanel {
    fn panel_name(&self) -> &'static str {
        "playlists"
    }

    rox_panel_api::opens_settings!();

    fn accepts_drop(&self, cx: &App) -> bool {
        cx.active_drag_is::<PlayDrag>()
    }

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        panel::title_text(
            self.config.chrome.title.as_deref(),
            rox_i18n::t!("playlists-title"),
        )
    }

    rox_panel_api::chrome_panel!(own dump);

    fn title_suffix(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        grid_core::search_suffix(self.config.search, &self.search, cx)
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

    fn dump(&self, _cx: &App) -> rox_dock::PanelState {
        let mut state = rox_dock::PanelState::new(self);
        state.info = rox_dock::PanelInfo::panel(
            serde_json::to_value(self.config()).unwrap_or(serde_json::Value::Null),
        );
        state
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
        self.panel_menu(menu, None, window, cx)
    }

    fn toolbar_buttons(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Vec<Button>> {
        Some(vec![
            Button::new("import-playlist")
                .icon(Icon::default().path(icons::DOWNLOAD))
                .tooltip(rox_i18n::t!("playlists-import-tooltip"))
                .on_click(cx.listener(|this, _, window, cx| this.import(None, window, cx))),
        ])
    }
}

impl PlaylistsPanel {
    /// The panel's own menu. What it makes goes in `folder`, the one the menu was opened on.
    fn panel_menu(
        &mut self,
        menu: PopupMenu,
        folder: Option<i64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        let menu = self.paste_item(menu, folder, cx);
        let menu = self.new_items(menu, folder, cx);

        let menu = menu.separator().label(rox_i18n::t!("panel-menu-display"));
        let columns_menu = track_columns::columns_submenu(columns(), window, cx);
        let menu = menu.item(PopupMenuItem::submenu(
            rox_i18n::t!("library-columns"),
            columns_menu,
        ));
        let headings = track_columns::headings_submenu(window, cx);
        let menu = menu.item(PopupMenuItem::submenu(
            rox_i18n::t!("panel-headings"),
            headings,
        ));
        let menu = crate::query::shared_query::search_flyout(
            menu,
            |this: &Self| this.config.query_source,
            |this: &Self| this.config.search,
            &cx.entity(),
            |this: &mut Self, source, cx| this.pick_query_source(source, cx),
            |this: &mut Self, on, cx| this.set_search(on, cx),
            window,
            cx,
        );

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
            |this, window, cx| {
                let (state, config) = {
                    let panel = this.read(cx);
                    (panel.state.clone(), panel.config())
                };
                PlaylistsPanel::new(state, config, window, cx)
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

impl Render for PlaylistsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = self.config.chrome.clone();
        panel::themed(&chrome, || self.body(window, cx))
    }
}

impl PlaylistsPanel {
    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.resync_box {
            self.resync_box = false;
            self.sync_query_box(window, cx);
        }

        let dt = self.glide_tick.elapsed().as_secs_f32().min(0.05);
        self.glide_tick = Instant::now();
        if let Some(row) = self.glide_to {
            let handle = self.scroll.0.borrow().base_handle.clone();
            let stride = self.row_px();
            let target =
                panel::glide_target_at(&handle, gpui::Axis::Vertical, stride * row as f32, stride);
            match target {
                _ if row >= self.rows.len() => self.glide_to = None,
                Some(target)
                    if !panel::glide_step_axis(&handle, gpui::Axis::Vertical, target, dt) =>
                {
                    self.glide_to = None
                }
                _ => window.request_animation_frame(),
            }
        }
        let filing = cx.active_drag_is::<FilingDrag>();
        let base = self.scroll.0.borrow().base_handle.clone();
        if self.edge_scroll.step(&base, gpui::Axis::Vertical, filing) {
            window.request_animation_frame();
        }

        let root = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(palette::bg_root())
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &FocusSearch, window, cx| {
                crate::query::search::focus_own(this.config.search, &this.search, window, cx)
            }))
            .key_context(self.key_context().as_str())
            .on_action(cx.listener(|this, _: &CutPlaylistItem, window, cx| {
                if this.search.read(cx).is_focused(window, cx) {
                    return;
                }
                if let Some(item) = this.cursor_item() {
                    this.cut(item, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PastePlaylistItem, window, cx| {
                if this.search.read(cx).is_focused(window, cx) {
                    return;
                }
                let folder = this.cursor_row().and_then(|ix| this.folder_at(ix));
                this.paste(folder, cx);
            }))
            .on_action(cx.listener(|this, _: &Undo, _, cx| {
                this.state
                    .library
                    .update(cx, |library, cx| library.undo_playlists(cx));
            }))
            .on_action(cx.listener(|this, _: &Redo, _, cx| {
                this.state
                    .library
                    .update(cx, |library, cx| library.redo_playlists(cx));
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if !this.search.read(cx).is_focused(window, cx) {
                    this.on_key(event, cx);
                }
            }))
            .on_scroll_wheel(cx.listener(|this, _: &ScrollWheelEvent, _, cx| {
                this.touch_resume(cx);
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.touch_resume(cx)),
            )
            .children(grid_core::search_row(
                self.config.search,
                &self.tab_panel,
                cx.entity_id(),
                &self.search,
                cx,
            ));
        let searching = !self.applied_query.is_empty() || !self.applied_filter.is_empty();
        let content = if self.rows.is_empty() {
            let message = if searching {
                rox_i18n::t!("picker-no-matches")
            } else {
                rox_i18n::t!("playlists-empty")
            };
            div().flex_1().min_h_0().flex().flex_col().child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(tokens::SPACE_SM)
                    .p(tokens::SPACE_MD)
                    .text_center()
                    .text_color(palette::text_faint())
                    .child(message)
                    .when(!searching, |empty| {
                        empty.child(crate::settings::ui::small_button(
                            rox_i18n::t!("playlists-import"),
                            icons::DOWNLOAD,
                            false,
                            cx.listener(|this, _, window, cx| this.import(None, window, cx)),
                        ))
                    }),
            )
        } else {
            let this = cx.entity().downgrade();
            div()
                .flex_1()
                .min_h_0()
                .relative()
                .child(
                    uniform_list("playlist-rows", self.rows.len(), move |range, _, cx| {
                        this.upgrade()
                            .map(|this| this.update(cx, |this, cx| this.list_rows(range, cx)))
                            .unwrap_or_default()
                    })
                    .track_scroll(self.scroll.clone())
                    .size_full(),
                )
                // The space under the last row. A list longer than the panel leaves it no height.
                .child(
                    self.takes_filing(
                        None,
                        div()
                            .id("playlist-top-level")
                            .absolute()
                            .inset_0()
                            .top(self.row_px() * self.rows.len() as f32),
                        cx,
                    ),
                )
                .on_drag_move(
                    cx.listener(|this, moved: &DragMoveEvent<FilingDrag>, _, cx| {
                        let at = moved.event.position;
                        if this.edge_scroll.aim(at, moved.bounds, gpui::Axis::Vertical) {
                            cx.notify();
                        }
                    }),
                )
                .child(crate::panel::list_fades(&self.scroll))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .child(Scrollbar::vertical(&self.scroll)),
                )
        };
        let content =
            content.capture_any_mouse_down(cx.listener(|this, event: &MouseDownEvent, _, _| {
                if event.button == MouseButton::Right {
                    this.menu_row = None;
                }
            }));
        let weak = cx.entity().downgrade();
        let picker = self.picker.overlay(window);
        root.children(picker)
            .child(content.context_menu(move |menu, window, cx| {
                let Some(this) = weak.upgrade() else {
                    return menu;
                };
                this.update(cx, |this, cx| this.row_menu(menu, window, cx))
            }))
            .children(self.refusal.clone().map(|why| {
                div()
                    .flex_none()
                    .px(tokens::SPACE_SM)
                    .py(tokens::SPACE_XS)
                    .border_t_1()
                    .border_color(palette::border())
                    .text_xs()
                    .text_color(palette::text_muted())
                    .map(|d| match self.seeking {
                        true => d.child(rox_panel_api::spin::working(why)),
                        false => d.child(why),
                    })
            }))
    }

    /// "Play", "Play Next" and "Add to Queue" for a playlist or a folder.
    fn play_items(
        &self,
        menu: PopupMenu,
        item: Item,
        locked: bool,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        let play_panel = cx.entity().downgrade();
        let next_panel = play_panel.clone();
        let queue_panel = play_panel.clone();

        menu.item(
            PopupMenuItem::new(rox_i18n::t!("library-play"))
                .icon(Icon::default().path(icons::PLAY))
                .disabled(locked)
                .on_click(move |_, _, cx| {
                    if let Some(this) = play_panel.upgrade() {
                        this.update(cx, |this, cx| this.play(item, None, cx));
                    }
                }),
        )
        .item(
            PopupMenuItem::new(rox_i18n::t!("panel-play-next"))
                .icon(Icon::default().path(icons::SKIP_FORWARD))
                .disabled(locked)
                .on_click(move |_, _, cx| {
                    if let Some(this) = next_panel.upgrade() {
                        this.update(cx, |this, cx| this.queue(item, true, cx));
                    }
                }),
        )
        .item(
            PopupMenuItem::new(rox_i18n::t!("panel-add-to-queue"))
                .icon(Icon::default().path(icons::LIST_MUSIC))
                .disabled(locked)
                .on_click(move |_, _, cx| {
                    if let Some(this) = queue_panel.upgrade() {
                        this.update(cx, |this, cx| this.queue(item, false, cx));
                    }
                }),
        )
    }

    fn row_menu(
        &mut self,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        let Some(ix) = self.menu_row else {
            return self.panel_menu(menu, None, window, cx);
        };
        let folder = self.folder_at(ix);
        let weak = cx.entity().downgrade();
        match self.rows.get(ix) {
            Some(Row::Folder { id, name, .. }) => {
                let (id, name) = (*id, name.clone());
                self.folder_menu(menu, id, name, window, cx)
            }

            Some(Row::Track(t)) => {
                let (playlist_id, member_id, track_id) = (t.playlist_id, t.member_id, t.track_id);
                let smart = t.smart || t.fixed;

                let menu = if unknown_play::is_unknown(&t.source) {
                    unknown_play::play_from_menu(
                        menu,
                        cx.entity(),
                        move |this, source, cx| this.play_unknown(ix, Some(source), None, cx),
                        window,
                        cx,
                    )
                } else {
                    let play_panel = weak.clone();
                    panel::track_actions(
                        menu,
                        self.state.clone(),
                        menu_tracks(&self.rows, &self.selected, member_id, track_id),
                        rox_i18n::t!("library-play"),
                        window,
                        cx,
                        move |_, cx| {
                            if let Some(this) = play_panel.upgrade() {
                                this.update(cx, |this, cx| {
                                    this.play(Item::Playlist(playlist_id), Some(track_id), cx)
                                });
                            }
                        },
                    )
                };
                let remove_panel = weak.clone();

                let remove_count = if self.selected.contains(&member_id) && self.selected.len() > 1
                {
                    self.selected.len()
                } else {
                    1
                };
                let remove_label =
                    rox_i18n::t!("playlists-remove", count = remove_count as u64).to_string();
                let menu = menu.item(
                    PopupMenuItem::new(remove_label)
                        .icon(Icon::default().path(icons::CLOSE))
                        .disabled(smart)
                        .on_click(move |_, _, cx| {
                            if let Some(this) = remove_panel.upgrade() {
                                this.update(cx, |this, cx| {
                                    let members = if this.selected.contains(&member_id) {
                                        this.selected_members()
                                    } else {
                                        vec![member_id]
                                    };
                                    this.remove_members(members, cx);
                                });
                            }
                        }),
                );
                self.panel_menu(menu.separator(), folder, window, cx)
            }
            Some(Row::Head {
                id,
                name,
                favourite,
                smart,
                tally,
                service,
                ..
            }) => {
                let (id, name, favourite, smart) = (*id, name.clone(), *favourite, *smart);
                let renames = !favourite && service.as_ref().is_none_or(|s| s.edits.rename);
                let deletes = !favourite && service.as_ref().is_none_or(|s| s.edits.delete);
                let locked = *tally == Tally::Locked;
                let menu = self.play_items(menu, Item::Playlist(id), locked, cx);

                let query_state = self.state.clone();
                let menu = menu.when(smart, |menu| {
                    menu.item(
                        PopupMenuItem::new(rox_i18n::t!("playlists-edit-query"))
                            .icon(Icon::default().path(icons::FUNNEL))
                            .on_click(move |_, _, cx| {
                                rox_panel_api::openers::smart_playlist(
                                    query_state.clone(),
                                    Some(id),
                                    None,
                                    cx,
                                );
                            }),
                    )
                });

                let rename_state = self.state.clone();
                let menu = menu.when(renames, |menu| {
                    menu.item(
                        PopupMenuItem::new(rox_i18n::t!("playlists-rename"))
                            .icon(Icon::default().path(icons::PENCIL))
                            .on_click(move |_, _, cx| {
                                rox_panel_api::openers::playlist_rename(
                                    rename_state.clone(),
                                    id,
                                    name.clone(),
                                    cx,
                                );
                            }),
                    )
                });
                let menu = match favourite {
                    true => menu,
                    false => self.move_item(menu, Item::Playlist(id), window, cx),
                };
                let delete_panel = weak.clone();
                let menu = menu.when(deletes, |menu| {
                    menu.item(
                        PopupMenuItem::new(rox_i18n::t!("playlists-delete"))
                            .icon(Icon::default().path(icons::TRASH))
                            .on_click(move |_, _, cx| {
                                if let Some(this) = delete_panel.upgrade() {
                                    this.update(cx, |this, cx| {
                                        this.ask_delete(Item::Playlist(id), cx)
                                    });
                                }
                            }),
                    )
                });
                let menu = rox_panel_api::openers::pin_item(
                    menu.separator(),
                    Pin::Playlist(id),
                    window,
                    cx,
                );
                self.panel_menu(menu.separator(), folder, window, cx)
            }

            Some(Row::Album { .. } | Row::AlbumMeta { .. }) | None => {
                self.panel_menu(menu, folder, window, cx)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use rox_library::playlists::{SmartDef, Stored};

    use super::{
        PlaylistsConfig, Row, Tally, TrackRow, fold_head_lines, heading_run, menu_tracks,
        play_index, play_order,
    };
    use crate::group_head::{self, HeadPiece};
    use crate::panel::{DividerStyle, GapLength};

    fn track(member_id: i64, track_id: i64) -> Row {
        Row::Track(TrackRow {
            playlist_id: 1,
            place: super::Place::default(),
            member_id,
            track_id,
            smart: false,
            fixed: false,
            pos: 0,
            title: String::new(),
            artist: String::new(),
            album: String::new(),
            title_reading: String::new(),
            artist_reading: String::new(),
            album_reading: String::new(),
            year: 0,
            genre: String::new(),
            duration_ms: 0,
            rating: 0,
            plays: 0,
            path: String::new(),
            source: String::new(),
        })
    }

    #[test]
    fn a_locked_list_shows_its_lock_in_place_of_a_count() {
        let newer = Stored::Newer(r#"{"sort":["Mood",true]}"#.into());
        let damaged = Stored::Damaged(r#"{"query":"air","filt"#.into());

        assert_eq!(Tally::of(Some(&newer), 0), Tally::Locked);
        assert_eq!(Tally::of(Some(&damaged), 0), Tally::Locked);

        let readable = Stored::Readable(SmartDef::default());
        assert_eq!(Tally::of(Some(&readable), 12), Tally::Tracks(12));
        assert_eq!(Tally::of(Some(&Stored::Absent), 3), Tally::Tracks(3));
        assert_eq!(
            Tally::of(None, 0),
            Tally::Tracks(0),
            "an empty static list still counts"
        );
    }

    #[test]
    fn play_order_follows_reverse_per_list() {
        let mut config = PlaylistsConfig::default();
        assert!(play_order(&config, 7, vec![1, 2, 3]) == vec![1, 2, 3]);

        config.reversed.push(7);
        assert!(play_order(&config, 7, vec![1, 2, 3]) == vec![3, 2, 1]);
        assert!(play_order(&config, 8, vec![1, 2, 3]) == vec![1, 2, 3]);
    }

    #[test]
    fn play_index_finds_the_clicked_copy_in_play_order() {
        let ids = vec![10, 20, 10, 30];
        assert!(play_index(&ids, false, 3, 10) == Some(2));

        let reversed = vec![30, 10, 20, 10];
        assert!(play_index(&reversed, true, 3, 10) == Some(1));
        assert!(play_index(&reversed, true, 1, 10) == Some(3));

        assert!(play_index(&[20, 10], false, 4, 10) == Some(1));
        assert!(play_index(&[20, 30], false, 1, 10).is_none());
    }

    #[test]
    fn menu_tracks_take_the_selection_in_drawn_order() {
        let rows = vec![
            track(10, 100),
            Row::Album {
                group: 0,
                place: super::Place::default(),
            },
            track(11, 101),
            track(12, 102),
        ];
        let selected: HashSet<i64> = [12, 10].into_iter().collect();

        assert!(menu_tracks(&rows, &selected, 12, 102) == vec![100, 102]);
        assert!(menu_tracks(&rows, &selected, 11, 101) == vec![101]);
        assert!(menu_tracks(&rows, &HashSet::new(), 10, 100) == vec![100]);
    }

    #[test]
    fn a_heading_covers_the_tracks_up_to_the_next_one() {
        let place = super::Place::default();
        let rows = vec![
            Row::Album { group: 0, place },
            Row::AlbumMeta { group: 0, place },
            track(10, 100),
            track(11, 101),
            Row::Album { group: 1, place },
            track(12, 102),
        ];

        assert_eq!(heading_run(&rows, 0), Some(2..4));
        assert_eq!(heading_run(&rows, 1), Some(2..4), "the meta line too");
        assert_eq!(heading_run(&rows, 4), Some(5..6));
        assert_eq!(heading_run(&rows, 6), None);
    }

    #[test]
    fn empty_lines_fall_back_to_stock_and_saved_ones_dedupe() {
        let config = PlaylistsConfig::default();
        let (compact, name, meta) = fold_head_lines(&config);
        assert!(compact == group_head::stock_compact());
        assert!(name == group_head::stock_name_line());
        assert!(meta == group_head::stock_meta_line());

        let config: PlaylistsConfig = serde_json::from_str(
            r#"{"header_name_line": ["artist", "spacer", "year", "artist"],
                "header_meta_line": ["album"]}"#,
        )
        .unwrap();
        let (compact, name, meta) = fold_head_lines(&config);
        assert!(compact == group_head::stock_compact());
        assert!(
            name == vec![
                HeadPiece::Artist,
                HeadPiece::Spacer(GapLength::Stretch),
                HeadPiece::Year
            ]
        );
        assert!(meta == vec![HeadPiece::Album]);
    }

    #[test]
    fn composed_lines_round_trip() {
        let config: PlaylistsConfig =
            serde_json::from_str(r#"{"header_compact": ["album", "spacer", "time"]}"#).unwrap();
        let saved = serde_json::to_value(&config).unwrap();
        let back: PlaylistsConfig = serde_json::from_value(saved).unwrap();
        assert!(back.header_compact == config.header_compact);
        assert!(fold_head_lines(&back) == fold_head_lines(&config));
    }

    #[test]
    fn builtin_presets_round_trip_through_the_dump() {
        let presets = super::builtin_presets();
        let mut keys: Vec<&str> = presets.iter().map(|(key, _)| *key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), presets.len(), "duplicate preset key");

        let known: Vec<&str> = super::columns().iter().map(|c| c.key).collect();
        for (key, config) in presets {
            let info = rox_dock::PanelInfo::panel(serde_json::to_value(&config).unwrap());
            let back: PlaylistsConfig = crate::panel::config_from_info(&info);

            for column in &config.columns {
                assert!(known.contains(&column.as_str()), "{key}: {column}");
            }
            assert_eq!(back.columns, config.columns, "{key}");
            assert!(back.headers == config.headers, "{key}");
            assert_eq!(back.row_height, config.row_height, "{key}");
            assert_eq!(back.art_rounding, config.art_rounding, "{key}");
            assert_eq!(back.header_gap_above, config.header_gap_above, "{key}");
            assert_eq!(back.compact_plays, config.compact_plays, "{key}");
            assert_eq!(back.stripes, config.stripes, "{key}");
            assert_eq!(back.row_borders, config.row_borders, "{key}");
            assert!(back.chrome.title.is_none(), "{key}");
        }
    }

    #[test]
    fn heading_gaps_load_every_saved_form() {
        let line = serde_json::json!([
            "artist",
            { "item": "spacer", "variant": "small" },
            { "item": "divider", "variant": "bar" },
            "spacer",
            "year",
        ]);
        let config: PlaylistsConfig =
            serde_json::from_value(serde_json::json!({ "header_name_line": line.clone() }))
                .unwrap();
        assert!(
            config.header_name_line
                == vec![
                    HeadPiece::Artist,
                    HeadPiece::Spacer(GapLength::Small),
                    HeadPiece::Divider(DividerStyle::Bar),
                    HeadPiece::Spacer(GapLength::Stretch),
                    HeadPiece::Year,
                ]
        );
        assert_eq!(
            serde_json::to_value(&config).unwrap()["header_name_line"],
            line
        );
    }
}
