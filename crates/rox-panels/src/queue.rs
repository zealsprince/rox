use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{
    App, Context, Div, Entity, EventEmitter, ExternalPaths, FocusHandle, Focusable, KeyDownEvent,
    Modifiers, MouseButton, MouseDownEvent, Pixels, ScrollStrategy, SharedString, Stateful,
    Subscription, Task, UniformListScrollHandle, WeakEntity, Window, canvas, div, prelude::*, px,
    svg, uniform_list,
};
use gpui_component::Icon;
use gpui_component::menu::{ContextMenuExt, PopupMenu, PopupMenuItem};
use gpui_component::scroll::Scrollbar;
use rox_dock::{Panel, PanelEvent, TabPanel};
use serde::{Deserialize, Serialize};

use rox_library::cue::{Origin, SourceId, TrackKey};
use rox_library::projection::{FilterSet, Filterable, TrackFields, parse_query};
use rox_library::store::TrackMeta;
use rox_playback::shared::QueueEntry;

use rox_panel_api::actions::{FocusSearch, QUEUE_UNDO_CONTEXT, Redo, Undo};
use rox_panel_api::grouping_adds;
use rox_panel_kit::config::is_false;

use gpui_component::tooltip::Tooltip;

use rox_services::player::{AtTheEnd, Refill, Shown};

use crate::assets::icons;
use crate::catalog::LibraryEvent;
use crate::design::{palette, tokens};
use crate::grid_core;
use crate::group_head::Headers;
use crate::panel::{self, AppState, PageBody, PanelChrome, PanelSettings, Query, Section};
use crate::panel_settings;
use crate::query::search::{SearchBox, SearchEvent};
use crate::query::shared_query::{
    QueryFields, QueryFieldsMut, QueryFilter, QuerySource, SharedQueryEvent,
};
use crate::selection::SelectionEvent;
use crate::settings::{Settings, ShuffleMode};
use crate::track_ui::track_cells;
use crate::track_ui::track_columns::{
    self, Column, ColumnGroup, ColumnHost, GroupTrack, HeadingHost, SourceMark,
};
use crate::track_ui::track_drag::PlayDrag;
use crate::transport::playback::{mode_icon, shuffle_label, shuffle_on};

const ROW_H: f32 = 30.;

/// How strongly the rows after the queue show.
const UPCOMING: f32 = 0.7;

const TIP_W: f32 = 320.;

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
            key: "favourite",
            label: rox_i18n::t!("info-item-favourite"),
            default_on: false,
            group: ColumnGroup::Basics,
        },
    ]
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct QueueConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    pub headers: Headers,
    pub columns: Vec<String>,
    #[serde(default)]
    pub search: bool,
    #[serde(default)]
    pub query_source: QuerySource,
    #[serde(default)]
    pub query: String,
    #[serde(skip_serializing_if = "is_true")]
    pub playing_row: bool,
    /// Lists what plays after the hand-queued tracks, below them.
    #[serde(skip_serializing_if = "is_true")]
    pub upcoming_rows: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub source_icon: bool,
}

/// The most of `room` that whole rows fill, or all of it when not even one fits.
fn whole_rows(room: Pixels, row: Pixels) -> Pixels {
    // The half pixel lets rows through that fill the room but for rounding.
    let rows = ((room + px(0.5)) / row).floor();

    if rows >= 1. { row * rows } else { room }
}

fn is_true(flag: &bool) -> bool {
    *flag
}

#[derive(Clone, Copy, PartialEq)]
enum Persist {
    Layout,
    Settings,
}

impl Default for QueueConfig {
    fn default() -> Self {
        QueueConfig {
            chrome: PanelChrome::default(),
            headers: Headers::Off,
            columns: track_columns::default_columns(&columns()),
            search: false,
            query_source: QuerySource::default(),
            query: String::new(),
            playing_row: true,
            upcoming_rows: true,
            source_icon: false,
        }
    }
}

pub fn builtin_presets() -> Vec<(&'static str, QueueConfig)> {
    vec![
        (
            "queue-preset-albums",
            QueueConfig {
                headers: Headers::Expanded,
                columns: ["number", "name", "duration"].map(String::from).into(),
                ..QueueConfig::default()
            },
        ),
        (
            "queue-preset-detailed",
            QueueConfig {
                columns: [
                    "cover", "number", "name", "artist", "album", "duration", "rating",
                ]
                .map(String::from)
                .into(),
                ..QueueConfig::default()
            },
        ),
    ]
}

enum QRow {
    /// Over what plays after the queue, with what it was played from.
    Next(Option<Shown>),
    /// Under all of it: what happens when it runs out.
    End,
    Album(u32),
    AlbumMeta(u32),
    Track(u32),
}

struct TrackRow {
    entry_id: u64,
    /// Queued by hand. The rest is what plays after those.
    explicit: bool,
    /// What the entry was played from, for the rows after the queue.
    from: Option<Shown>,
    track_id: Option<i64>,
    pos: u32,
    origin: Origin,
    title: String,
    artist: String,
    album: String,
    title_reading: String,
    artist_reading: String,
    album_reading: String,
    album_artist: String,
    year: u16,
    genre: String,
    codec: String,
    bitrate_kbps: u16,
    sample_rate_hz: u32,
    bit_depth: u8,
    duration_ms: u32,
    rating: u8,
    plays: u32,
    path: PathBuf,
    source: SourceId,
}

/// What a queued track's row is made from.
enum Resolved {
    Held(TrackRow),
    Read(i64, TrackMeta),
    Missing,
}

impl Resolved {
    fn track_id(&self) -> Option<i64> {
        match self {
            Resolved::Held(row) => row.track_id,
            Resolved::Read(id, _) => Some(*id),
            Resolved::Missing => None,
        }
    }
}

impl Filterable for TrackRow {
    fn fields(&self) -> TrackFields<'_> {
        TrackFields {
            db_id: self.track_id,
            title: &self.title,
            artist: &self.artist,
            album_artist: &self.album_artist,
            album: &self.album,
            genre: &self.genre,
            year: self.year,
            codec: &self.codec,
            path: self.path.to_str().unwrap_or_default(),
            source: &self.source,
        }
    }
}

/// The headings over the rows after the queue, each with the stretch it covers: one for every
/// name in a row. A shuffle can mix what two plays left, and no name holds for a stretch then,
/// so one plain heading covers all of it.
fn upcoming_runs(names: &[Option<Shown>]) -> Vec<(Option<Shown>, usize)> {
    let mut runs: Vec<(Option<Shown>, usize)> = Vec::new();
    for run in names.chunk_by(|a, b| a == b) {
        if runs.iter().any(|(name, _)| *name == run[0]) {
            return vec![(None, names.len())];
        }
        runs.push((run[0].clone(), run.len()));
    }

    runs
}

fn origin_glyph(origin: Origin) -> Option<&'static str> {
    match origin {
        Origin::Local | Origin::Unknown => None,

        Origin::Radio => Some(icons::RADIO),

        Origin::Subsonic => Some(icons::DATABASE),

        Origin::Plugin => Some(icons::PLUG),
    }
}

fn mark_slot(path: &'static str, color: gpui::Rgba) -> Div {
    div()
        .flex_none()
        .w(px(22.))
        .flex()
        .justify_end()
        .items_center()
        .child(svg().path(path).size(px(12.)).text_color(color))
}

fn with_source(key: &str, cell: Div, source: Option<&SourceMark>) -> Div {
    match source.filter(|_| key == "name") {
        Some(source) => track_columns::title_with_source(cell, Some(source)).flex_1(),

        None => cell,
    }
}

fn group_track(t: &TrackRow) -> GroupTrack<'_> {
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
        track_id: t.track_id.unwrap_or(0),
    }
}

struct Playing {
    track_id: Option<i64>,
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
    path: PathBuf,
}

#[derive(Clone)]
struct QueueDrag {
    ids: Arc<[u64]>,
    title: SharedString,
}

struct QueueDragPreview {
    title: SharedString,
    extra: usize,
}

impl Render for QueueDragPreview {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let label = if self.extra > 0 {
            SharedString::from(format!("{} +{}", self.title, self.extra))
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

pub struct QueuePanel {
    state: AppState,
    config: QueueConfig,
    persist: Persist,
    tracks: Vec<TrackRow>,
    /// The key of each of `tracks`.
    keys: Vec<TrackKey>,
    search: Entity<SearchBox>,
    resync_box: bool,
    selection_ids: Vec<i64>,
    applied_query: String,
    applied_filter: FilterSet,
    rows: Vec<QRow>,
    albums: Vec<track_columns::AlbumGroup>,
    /// The first of `albums` that's over rows after the queue.
    upcoming_albums: usize,
    favourites: HashSet<i64>,
    loose_tags: HashMap<PathBuf, Option<rox_library::TrackRow>>,
    /// Reads the tags of files after the queue that no library row covers.
    reading_loose: Option<Task<()>>,
    playing: Option<Playing>,
    /// The sources of the tracks here, dropped when the library changes.
    sources: HashMap<SourceId, SourceMark>,
    rev: Option<(u64, u64)>,
    playing_key: Option<TrackKey>,
    live_rev: Option<u64>,
    at_the_end: AtTheEnd,
    /// The order what plays next is in, None in its own.
    shuffled: Option<ShuffleMode>,
    selected: HashSet<u64>,
    drag_gen: u64,
    drag_set: Option<(u64, Arc<[u64]>)>,
    anchor: Option<u64>,
    cursor: Option<u64>,
    menu_row: Option<u64>,
    scroll: UniformListScrollHandle,
    /// The height the rows have, in a panel fixed to one height.
    room: Option<Pixels>,
    focus: FocusHandle,
    tab_panel: Option<WeakEntity<TabPanel>>,
    _player_changed: Subscription,
    _library_changed: Subscription,
    _thumbs_changed: Subscription,
    _search_events: Subscription,
    _query_changed: Subscription,
    _selection_changed: Subscription,
}

impl QueuePanel {
    pub fn new(
        state: AppState,
        config: QueueConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let _player_changed = cx.observe(&state.player, |this: &mut Self, _, cx| this.sync(cx));
        let _thumbs_changed = cx.observe(&state.thumbs, |_: &mut Self, _, cx| cx.notify());

        let _library_changed = cx.subscribe(
            &state.library,
            |this: &mut Self, _, event: &LibraryEvent, cx| {
                if matches!(event, LibraryEvent::Rated) {
                    this.patch_ratings(cx);
                    return;
                }

                if matches!(event, LibraryEvent::PlaysReloaded) {
                    this.patch_plays(cx);
                    return;
                }
                if matches!(
                    event,
                    LibraryEvent::Updated | LibraryEvent::PlaylistsChanged
                ) {
                    this.rev = None;
                    this.sync(cx);
                }
            },
        );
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
        let mut this = QueuePanel {
            state,
            config,
            persist: Persist::Layout,
            tracks: Vec::new(),
            keys: Vec::new(),
            search,
            resync_box: false,
            selection_ids,
            applied_query: String::new(),
            applied_filter: FilterSet::default(),
            rows: Vec::new(),
            albums: Vec::new(),
            upcoming_albums: 0,
            favourites: HashSet::new(),
            loose_tags: HashMap::new(),
            reading_loose: None,
            playing: None,
            sources: HashMap::new(),
            rev: None,
            playing_key: None,
            live_rev: None,
            at_the_end: AtTheEnd::Stops,
            shuffled: None,
            selected: HashSet::new(),
            drag_gen: 0,
            drag_set: None,
            anchor: None,
            cursor: None,
            menu_row: None,
            scroll: UniformListScrollHandle::new(),
            room: None,
            focus: cx.focus_handle().tab_stop(true),
            tab_panel: None,
            _player_changed,
            _library_changed,
            _thumbs_changed,
            _search_events,
            _query_changed,
            _selection_changed,
        };
        this.sync(cx);
        this
    }

    pub fn windowed(state: AppState, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let config = Settings::load()
            .windows
            .queue_view
            .and_then(|value| serde_json::from_value(value).ok())
            .unwrap_or_default();
        let mut this = Self::new(state, config, window, cx);
        this.persist = Persist::Settings;
        this
    }

    /// The panel's own events never reach the dock, and a repaint doesn't arm the debounced save.
    fn save_config(&self, cx: &mut Context<Self>) {
        match self.persist {
            Persist::Layout => {
                if let Some(tabs) = self.tab_panel.as_ref().and_then(|w| w.upgrade()) {
                    tabs.update(cx, |_, cx| cx.emit(PanelEvent::LayoutChanged));
                }
            }
            Persist::Settings => {
                let value = serde_json::to_value(self.config.clone()).ok();
                Settings::update(move |s| s.windows.queue_view = value);
            }
        }
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        let rev = self.state.player.read(cx).queue_version();
        let live_rev = self.state.player.read(cx).title_rev();
        let playing_key = self.state.player.read(cx).now_playing().map(|now| now.key);
        let (at_the_end, shuffled) = {
            let player = self.state.player.read(cx);
            let shuffled = player.shuffle().then(|| player.shuffle_mode());
            (player.at_the_end(), shuffled)
        };
        if at_the_end != self.at_the_end || shuffled != self.shuffled {
            self.at_the_end = at_the_end;
            self.shuffled = shuffled;
            cx.notify();
        }
        if rev == self.rev && live_rev == self.live_rev && playing_key == self.playing_key {
            return;
        }

        // The library's rows by entry id, which stay good until it changes. A queue can hold all
        // of it, too many to look up again each time a track starts.
        let keys = std::mem::take(&mut self.keys);
        let tracks = std::mem::take(&mut self.tracks);
        let mut held: Vec<Option<(TrackKey, TrackRow)>> = Vec::new();
        if self.rev.is_none() {
            self.sources.clear();
        }
        if self.rev.is_some() {
            let last = tracks.iter().map(|row| row.entry_id).max();
            held.resize_with(last.map_or(0, |id| id as usize + 1), || None);
            for (key, row) in keys.into_iter().zip(tracks) {
                if row.track_id.is_some() {
                    let id = row.entry_id as usize;
                    held[id] = Some((key, row));
                }
            }
        }
        self.rev = rev;
        self.live_rev = live_rev;
        self.playing_key = playing_key;

        // The hand-queued tracks go first. A shuffle switched on after the queueing mixes them
        // into the rest, so each keeps the number of its real turn.
        let upcoming = {
            let player = self.state.player.read(cx);
            match self.config.upcoming_rows {
                true => player.upcoming(),
                false => player.queued(),
            }
        };
        let mut queued: Vec<(usize, QueueEntry)> = upcoming.into_iter().enumerate().collect();
        queued.sort_by_key(|(_, entry)| !entry.explicit);

        // Through the pool mirror: the engine's entries hold a bare path, so two cue tracks of one
        // image would resolve to the same row.
        let library = self.state.library.read(cx);
        let (keys, resolved): (Vec<TrackKey>, Vec<Resolved>) = {
            let player = self.state.player.read(cx);
            queued
                .iter()
                .map(|(_, entry)| {
                    // A new session numbers its entries from the start again, so the key has to
                    // match too.
                    let row = held
                        .get_mut(entry.id as usize)
                        .and_then(Option::take)
                        .filter(|(was, _)| player.pool_key(entry.idx) == Some(was));
                    if let Some((key, row)) = row {
                        return (key, Resolved::Held(row));
                    }

                    let key = player.key_for(entry);
                    let row = library
                        .resolve_queued(player.pool_id(entry.idx), &key)
                        .map_or(Resolved::Missing, |(id, meta)| Resolved::Read(id, meta));
                    (key, row)
                })
                .unzip()
        };
        let names: Vec<Option<Shown>> = {
            let player = self.state.player.read(cx);
            queued
                .iter()
                .map(|(_, e)| player.entry_from(e.idx).shown())
                .collect()
        };

        let playing_resolved: Option<(i64, TrackMeta)> = self
            .playing_key
            .as_ref()
            .and_then(|key| library.resolve_key(key))
            .and_then(|(id, meta)| Some((id, self.state.player.read(cx).live_over(Some(meta))?)));

        let mut loose = Vec::new();
        for (key, known, wait) in keys
            .iter()
            .zip(&resolved)
            .zip(&queued)
            .map(|((key, row), (_, entry))| (key, row.track_id().is_some(), !entry.explicit))
            .chain(
                self.playing_key
                    .as_ref()
                    .map(|key| (key, playing_resolved.is_some(), false)),
            )
        {
            if known || self.loose_tags.contains_key(&key.path) {
                continue;
            }

            // A folder opened from outside the library can put a thousand files after the queue.
            if wait {
                loose.push(key.path.clone());
                continue;
            }

            self.loose_tags
                .insert(key.path.clone(), rox_library::scanner::read_one(&key.path));
        }
        let playing_sort = playing_resolved
            .as_ref()
            .map(|(id, _)| library.sort_names_for_id(*id))
            .unwrap_or_default();
        self.playing = self.playing_key.as_ref().map(|key| {
            let path = &key.path;
            let track_id = playing_resolved.as_ref().map(|(id, _)| *id);
            let count = track_id.map_or(0, |id| library.plays_of(id));
            match playing_resolved {
                Some((_, m)) => Playing {
                    track_id,
                    title: m.title,
                    artist: m.artist,
                    album: m.album,
                    title_reading: playing_sort.title.clone(),
                    artist_reading: playing_sort.artist.clone(),
                    album_reading: playing_sort.album.clone(),
                    year: m.year,
                    genre: m.genre,
                    duration_ms: m.duration_ms,
                    rating: m.rating,
                    plays: count,
                    path: path.clone(),
                },
                None => match self.loose_tags.get(path).and_then(Option::as_ref) {
                    Some(r) => Playing {
                        track_id,
                        title: r.title.clone(),
                        artist: r.artist.clone(),
                        album: r.album.clone(),
                        title_reading: String::new(),
                        artist_reading: String::new(),
                        album_reading: String::new(),
                        year: r.year,
                        genre: r.genre.clone(),
                        duration_ms: r.duration_ms,
                        rating: 0,
                        plays: count,
                        path: path.clone(),
                    },
                    None => Playing {
                        track_id,
                        title: file_label(path),
                        artist: String::new(),
                        album: String::new(),
                        title_reading: String::new(),
                        artist_reading: String::new(),
                        album_reading: String::new(),
                        year: 0,
                        genre: String::new(),
                        duration_ms: 0,
                        rating: 0,
                        plays: count,
                        path: path.clone(),
                    },
                },
            }
        });
        self.favourites = library.favourite_ids();
        self.tracks = queued
            .iter()
            .zip(&keys)
            .zip(names)
            .zip(resolved)
            .map(|((((at, entry), key), from), resolved)| {
                let pos = (at + 1) as u32;
                let explicit = entry.explicit;
                let track_id = resolved.track_id();
                let origin = key.origin();
                let count = track_id.map_or(0, |id| library.plays_of(id));
                match resolved {
                    Resolved::Held(row) => TrackRow {
                        entry_id: entry.id,
                        explicit,
                        from,
                        pos,
                        plays: count,
                        ..row
                    },
                    Resolved::Read(id, m) => {
                        let sort = library.sort_names_for_id(id);
                        TrackRow {
                            entry_id: entry.id,
                            explicit,
                            from,
                            track_id,
                            pos,
                            origin,
                            title: m.title,
                            artist: m.artist,
                            album: m.album,
                            title_reading: sort.title,
                            artist_reading: sort.artist,
                            album_reading: sort.album,
                            album_artist: m.album_artist,
                            year: m.year,
                            genre: m.genre,
                            codec: m.codec,
                            bitrate_kbps: m.bitrate_kbps,
                            sample_rate_hz: m.sample_rate_hz,
                            bit_depth: m.bit_depth,
                            duration_ms: m.duration_ms,
                            rating: m.rating,
                            plays: count,
                            path: key.path.clone(),
                            source: key.source.clone(),
                        }
                    }
                    Resolved::Missing => {
                        match self.loose_tags.get(&key.path).and_then(Option::as_ref) {
                            Some(r) => TrackRow {
                                entry_id: entry.id,
                                explicit,
                                from,
                                track_id,
                                pos,
                                origin,
                                title: r.title.clone(),
                                artist: r.artist.clone(),
                                album: r.album.clone(),
                                title_reading: String::new(),
                                artist_reading: String::new(),
                                album_reading: String::new(),
                                album_artist: r.album_artist.clone(),
                                year: r.year,
                                genre: r.genre.clone(),
                                codec: r.codec.clone(),
                                bitrate_kbps: r.bitrate_kbps,
                                sample_rate_hz: r.sample_rate_hz,
                                bit_depth: r.bit_depth,
                                duration_ms: r.duration_ms,
                                rating: 0,
                                plays: count,
                                path: key.path.clone(),
                                source: key.source.clone(),
                            },
                            None => TrackRow {
                                entry_id: entry.id,
                                explicit,
                                from,
                                track_id,
                                pos,
                                origin,
                                title: file_label(&key.path),
                                artist: String::new(),
                                album: String::new(),
                                title_reading: String::new(),
                                artist_reading: String::new(),
                                album_reading: String::new(),
                                album_artist: String::new(),
                                year: 0,
                                genre: String::new(),
                                codec: String::new(),
                                bitrate_kbps: 0,
                                sample_rate_hz: 0,
                                bit_depth: 0,
                                duration_ms: 0,
                                rating: 0,
                                plays: count,
                                path: key.path.clone(),
                                source: key.source.clone(),
                            },
                        }
                    }
                }
            })
            .collect();
        self.keys = keys;

        for key in self.keys.iter().chain(&self.playing_key) {
            if !self.sources.contains_key(&key.source) {
                let mark = SourceMark::resolve(&key.source);
                self.sources.insert(key.source.clone(), mark);
            }
        }

        if !self.selected.is_empty() || self.anchor.is_some() {
            let live: HashSet<u64> = self.tracks.iter().map(|t| t.entry_id).collect();
            self.selected.retain(|id| live.contains(id));
            self.anchor = self.anchor.filter(|id| live.contains(id));
        }
        self.menu_row = None;
        self.refresh_query(cx);
        self.rebuild_rows();
        self.read_loose(loose, cx);
        cx.notify();
    }

    /// Reads the tags of `paths` off the UI thread. Their rows show file names until it lands.
    fn read_loose(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if paths.is_empty() {
            self.reading_loose = None;
            return;
        }

        self.reading_loose = Some(cx.spawn(async move |this, cx| {
            let read = cx
                .background_executor()
                .spawn(async move {
                    paths
                        .into_iter()
                        .map(|path| {
                            let tags = rox_library::scanner::read_one(&path);
                            (path, tags)
                        })
                        .collect::<Vec<_>>()
                })
                .await;

            this.update(cx, |this, cx| {
                this.loose_tags.extend(read);
                this.rev = None;
                this.sync(cx);
            })
            .ok();
        }));
    }

    fn patch_ratings(&mut self, cx: &mut Context<Self>) {
        let mut ids: Vec<i64> = self.tracks.iter().filter_map(|t| t.track_id).collect();
        if let Some(id) = self.playing.as_ref().and_then(|p| p.track_id) {
            ids.push(id);
        }
        let ratings = self.state.library.read(cx).ratings_for(&ids);
        for t in &mut self.tracks {
            if let Some(&r) = t.track_id.and_then(|id| ratings.get(&id)) {
                t.rating = r;
            }
        }
        if let Some(playing) = &mut self.playing
            && let Some(&r) = playing.track_id.and_then(|id| ratings.get(&id))
        {
            playing.rating = r;
        }
        cx.notify();
    }

    fn patch_plays(&mut self, cx: &mut Context<Self>) {
        let mut ids: Vec<i64> = self.tracks.iter().filter_map(|t| t.track_id).collect();
        if let Some(id) = self.playing.as_ref().and_then(|p| p.track_id) {
            ids.push(id);
        }
        let plays = self.state.library.read(cx).plays_for(&ids);
        for t in &mut self.tracks {
            if let Some(&n) = t.track_id.and_then(|id| plays.get(&id)) {
                t.plays = n;
            }
        }
        if let Some(playing) = &mut self.playing
            && let Some(&n) = playing.track_id.and_then(|id| plays.get(&id))
        {
            playing.plays = n;
        }
        cx.notify();
    }

    fn refresh_query(&mut self, cx: &Context<Self>) {
        self.applied_query = self.effective_query(cx);
        self.applied_filter = self.effective_filter(cx);
    }

    fn matches(&self, terms: &[rox_library::projection::Term], t: &TrackRow) -> bool {
        t.passes(terms, &self.applied_filter, crate::settings::fold_case())
    }

    fn rebuild_rows(&mut self) {
        self.drag_gen += 1;
        let terms = parse_query(&self.applied_query);
        let visible: Vec<u32> = (0..self.tracks.len() as u32)
            .filter(|&i| self.matches(&terms, &self.tracks[i as usize]))
            .collect();
        let queued = visible.partition_point(|&i| self.tracks[i as usize].explicit);
        let (queued, upcoming) = visible.split_at(queued);

        self.rows = Vec::new();
        self.albums = Vec::new();
        self.push_rows(queued);
        self.upcoming_albums = self.albums.len();

        let names: Vec<_> = upcoming
            .iter()
            .map(|&i| self.tracks[i as usize].from.clone())
            .collect();
        let mut rest = upcoming;
        for (name, len) in upcoming_runs(&names) {
            let (run, after) = rest.split_at(len);
            self.rows.push(QRow::Next(name));
            self.push_rows(run);
            rest = after;
        }

        // Under a search the last row isn't the end of the queue.
        let all = visible.len() == self.tracks.len() && !visible.is_empty();
        if all && self.config.upcoming_rows {
            self.rows.push(QRow::End);
        }
    }

    /// Adds the `visible` tracks to the rows, under album headings when they're on.
    fn push_rows(&mut self, visible: &[u32]) {
        if self.config.headers == Headers::Off {
            self.rows.extend(visible.iter().copied().map(QRow::Track));
            return;
        }

        let mut i = 0;
        while i < visible.len() {
            let mut j = i + 1;
            let head = &self.tracks[visible[i] as usize];
            while j < visible.len()
                && self.tracks[visible[j] as usize].album == head.album
                && self.tracks[visible[j] as usize].album_artist == head.album_artist
            {
                j += 1;
            }
            let group: Vec<GroupTrack> = visible[i..j]
                .iter()
                .map(|&ti| group_track(&self.tracks[ti as usize]))
                .collect();
            self.albums.push(track_columns::album_group(&group));
            let g = (self.albums.len() - 1) as u32;
            self.rows.push(QRow::Album(g));
            if self.config.headers == Headers::Expanded {
                self.rows.push(QRow::AlbumMeta(g));
            }
            self.rows
                .extend(visible[i..j].iter().copied().map(QRow::Track));
            i = j;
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
        self.save_config(cx);
        self.rebuild_query_view(cx);
        panel::refresh_tab_panel(&self.tab_panel, cx);
    }

    fn entry_at(&self, ix: usize) -> Option<u64> {
        match self.rows.get(ix)? {
            QRow::Track(ti) => self.tracks.get(*ti as usize).map(|t| t.entry_id),
            _ => None,
        }
    }

    fn index_of(&self, entry: u64) -> Option<usize> {
        self.rows.iter().position(|row| {
            matches!(row, QRow::Track(ti)
                if self.tracks.get(*ti as usize).map(|t| t.entry_id) == Some(entry))
        })
    }

    /// The selected tracks that can be moved and removed, the hand-queued ones.
    fn selected_ids(&self) -> Vec<u64> {
        self.rows
            .iter()
            .filter_map(|row| match row {
                QRow::Track(ti) => {
                    let track = self.tracks.get(*ti as usize)?;
                    let id = track.entry_id;
                    (track.explicit && self.selected.contains(&id)).then_some(id)
                }
                _ => None,
            })
            .collect()
    }

    fn drag_ids(&mut self) -> Arc<[u64]> {
        if self.drag_set.as_ref().map(|(generation, _)| *generation) != Some(self.drag_gen) {
            let ids: Arc<[u64]> = self.selected_ids().into();
            self.drag_set = Some((self.drag_gen, ids));
        }
        self.drag_set
            .as_ref()
            .map(|(_, ids)| ids.clone())
            .unwrap_or_else(|| Arc::from([]))
    }

    fn select(&mut self, ix: usize, modifiers: Modifiers, cx: &mut Context<Self>) {
        let Some(entry) = self.entry_at(ix) else {
            return;
        };
        if modifiers.shift {
            let anchor_ix = self.anchor.and_then(|a| self.index_of(a)).unwrap_or(ix);
            let (lo, hi) = (anchor_ix.min(ix), anchor_ix.max(ix));
            let range: Vec<u64> = self.rows[lo..=hi]
                .iter()
                .filter_map(|row| match row {
                    QRow::Track(ti) => self.tracks.get(*ti as usize).map(|t| t.entry_id),
                    _ => None,
                })
                .collect();

            if modifiers.secondary() {
                self.selected.extend(range);
            } else {
                self.selected = range.into_iter().collect();
            }
            if self.anchor.is_none() {
                self.anchor = Some(entry);
            }
        } else if modifiers.secondary() {
            if !self.selected.insert(entry) {
                self.selected.remove(&entry);
            }
            self.anchor = Some(entry);
        } else {
            self.selected = HashSet::from([entry]);
            self.anchor = Some(entry);
        }
        self.cursor = Some(entry);
        self.drag_gen += 1;
        self.publish_selection(cx);
        cx.notify();
    }

    fn select_all(&mut self, cx: &mut Context<Self>) {
        let entries = self
            .rows
            .iter()
            .filter_map(|row| match row {
                QRow::Track(ti) => self.tracks.get(*ti as usize).map(|t| t.entry_id),
                _ => None,
            })
            .collect::<Vec<_>>();
        if entries.is_empty() {
            return;
        }
        self.anchor = entries.first().copied();
        self.cursor = self.anchor;
        self.selected = entries.into_iter().collect();
        self.drag_gen += 1;
        self.publish_selection(cx);
        cx.notify();
    }

    fn publish_selection(&self, cx: &mut Context<Self>) {
        let ids: Vec<i64> = self
            .tracks
            .iter()
            .filter(|t| self.selected.contains(&t.entry_id))
            .filter_map(|t| t.track_id)
            .collect();
        if ids.is_empty() {
            return;
        }
        let source = cx.entity_id();
        self.state
            .selection
            .update(cx, |selection, cx| selection.set(ids, source, cx));
    }

    fn jump(&self, ix: usize, cx: &mut Context<Self>) {
        let Some(id) = self.entry_at(ix) else {
            return;
        };
        self.play_entry(id, cx);
    }

    fn play_entry(&self, id: u64, cx: &App) {
        let player = self.state.player.read(cx);
        match self.is_queued(id) {
            true => player.play_queued(id),
            false => player.jump_ahead(id),
        }
    }

    fn is_queued(&self, id: u64) -> bool {
        self.tracks.iter().any(|t| t.entry_id == id && t.explicit)
    }

    fn clear(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<u64> = self
            .tracks
            .iter()
            .filter(|t| t.explicit)
            .map(|t| t.entry_id)
            .collect();
        self.remove_ids(&ids, cx);
    }

    fn remove_ids(&mut self, ids: &[u64], cx: &mut Context<Self>) {
        if ids.is_empty() {
            return;
        }
        self.state
            .player
            .read(cx)
            .remove_many_from_queue(ids.to_vec());

        let drop: HashSet<u64> = ids.iter().copied().collect();
        let landing = self.tracks.iter().position(|t| drop.contains(&t.entry_id));
        let mut gone: Vec<u32> = Vec::with_capacity(drop.len());
        self.tracks.retain(|t| {
            let keep = !drop.contains(&t.entry_id);
            if !keep {
                gone.push(t.pos);
            }
            keep
        });
        gone.sort_unstable();
        for t in &mut self.tracks {
            t.pos -= gone.partition_point(|&pos| pos < t.pos) as u32;
        }
        self.selected.clear();
        self.anchor = None;
        self.cursor = None;
        if let Some(id) = landing
            .filter(|&ti| self.tracks.get(ti).is_some_and(|t| t.explicit))
            .map(|ti| self.tracks[ti].entry_id)
        {
            self.selected.insert(id);
            self.anchor = Some(id);
            self.cursor = Some(id);
        }
        self.rebuild_rows();
        self.publish_selection(cx);
        cx.notify();
    }

    fn remove(&mut self, entry: u64, cx: &mut Context<Self>) {
        let ids = if self.selected.contains(&entry) {
            self.selected_ids()
        } else {
            vec![entry]
        };
        self.remove_ids(&ids, cx);
    }

    fn on_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let modifiers = &event.keystroke.modifiers;
        let key = event.keystroke.key.as_str();

        let cursor = self.cursor.and_then(|entry| self.index_of(entry));
        let nav = panel::list_nav(&event.keystroke, cursor, self.rows.len(), |ix| {
            self.entry_at(ix).is_some()
        });
        if let Some(ix) = nav {
            let extend = Modifiers {
                shift: modifiers.shift,
                ..Modifiers::default()
            };
            self.select(ix, extend, cx);
            self.scroll.scroll_to_item(ix, ScrollStrategy::Top);
            return;
        }

        if modifiers.secondary() && key == "a" {
            self.select_all(cx);
            return;
        }
        if key == "escape" {
            self.deselect(cx);
            return;
        }
        if key == "delete" || key == "backspace" {
            let ids = self.selected_ids();
            self.remove_ids(&ids, cx);
        }
    }

    fn deselect(&mut self, cx: &mut Context<Self>) {
        if self.selected.is_empty() {
            return;
        }
        self.selected.clear();
        self.anchor = None;
        self.cursor = None;
        self.drag_gen += 1;
        let source = cx.entity_id();
        self.state
            .selection
            .update(cx, |selection, cx| selection.set(Vec::new(), source, cx));
        cx.notify();
    }

    fn reorder(&mut self, dragged: &[u64], target: usize, cx: &mut Context<Self>) {
        if dragged.is_empty() {
            return;
        }

        let above = self.rows[..target.min(self.rows.len())]
            .iter()
            .rev()
            .filter_map(|row| match row {
                QRow::Track(ti) => self.tracks.get(*ti as usize).map(|t| t.entry_id),
                _ => None,
            })
            .find(|id| !dragged.contains(id));
        let after = match above {
            Some(id) => Some(id),
            None => self.state.player.read(cx).playing_entry(),
        };
        self.state.player.read(cx).move_run_in_queue(dragged, after);

        self.selected = dragged.iter().copied().collect();
        self.anchor = dragged.first().copied();
        self.drag_gen += 1;
    }

    fn enqueue_dropped(&mut self, drag: &PlayDrag, cx: &mut Context<Self>) {
        if drag.is_empty() {
            return;
        }
        grouping_adds::queue_keys(&self.state, drag.keys.to_vec(), false, cx);
    }

    fn enqueue_external(&mut self, paths: &ExternalPaths, cx: &mut Context<Self>) {
        let keys: Vec<TrackKey> =
            rox_library::open_files::resolve_audio_paths(paths.paths().to_vec())
                .into_iter()
                .map(TrackKey::from)
                .collect();
        if keys.is_empty() {
            return;
        }
        grouping_adds::queue_keys(&self.state, keys, false, cx);
    }

    fn measured(&mut self, room: Pixels, cx: &mut Context<Self>) {
        let moved = self
            .room
            .is_none_or(|had| (f32::from(had) - f32::from(room)).abs() > 0.5);
        if moved {
            self.room = Some(room);
            cx.notify();
        }
    }

    fn ruler(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity().downgrade();

        canvas(
            move |bounds, _, cx| {
                let room = bounds.size.height;
                cx.defer(move |cx| {
                    view.update(cx, |this, cx| this.measured(room, cx)).ok();
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }

    fn list_rows(
        &mut self,
        range: std::ops::Range<usize>,
        cx: &mut Context<Self>,
    ) -> Vec<Stateful<Div>> {
        let multi_drag = (self.selected.len() > 1).then(|| self.drag_ids());
        range
            .filter_map(|ix| {
                Some(match self.rows.get(ix)? {
                    QRow::Next(from) => {
                        next_heading(ix, from.as_ref(), self.shuffled, self.at_the_end)
                    }

                    QRow::End => end_row(ix, self.at_the_end),

                    QRow::Album(g) => {
                        let g = *g;
                        let upcoming = g as usize >= self.upcoming_albums;
                        let headers = self.config.headers;
                        track_columns::album_name_row(
                            ix,
                            &mut self.albums[g as usize],
                            headers,
                            &track_columns::HeadSlot::stock(
                                &track_columns::stock_name_pieces(headers),
                                &track_columns::stock_head_look(),
                            ),
                            &self.state,
                            cx,
                        )
                        .when(upcoming, |d| d.opacity(UPCOMING))
                        .on_mouse_down(MouseButton::Right, heading_menu(ix, cx))
                    }

                    QRow::AlbumMeta(g) => {
                        let g = *g;
                        let upcoming = g as usize >= self.upcoming_albums;
                        track_columns::album_meta_row(
                            ix,
                            &mut self.albums[g as usize],
                            &track_columns::HeadSlot::stock(
                                &crate::group_head::stock_meta_line(),
                                &track_columns::stock_head_look(),
                            ),
                            &self.state,
                            cx,
                        )
                        .when(upcoming, |d| d.opacity(UPCOMING))
                        .on_mouse_down(MouseButton::Right, heading_menu(ix, cx))
                    }

                    QRow::Track(ti) => {
                        let ti = *ti as usize;
                        self.track_row(ix, ti, multi_drag.as_ref(), cx)
                    }
                })
            })
            .collect()
    }

    fn track_row(
        &self,
        ix: usize,
        ti: usize,
        multi_drag: Option<&Arc<[u64]>>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t = &self.tracks[ti];
        let entry = t.entry_id;
        let has_track = t.track_id.is_some();
        let favourite = t
            .track_id
            .map(|id| self.favourites.contains(&id))
            .unwrap_or(false);
        let selected = self.selected.contains(&entry);

        let ids: Arc<[u64]> = match multi_drag {
            Some(set) if selected => set.clone(),
            _ => Arc::from([entry]),
        };
        let drag = QueueDrag {
            ids,
            title: SharedString::from(t.title.clone()),
        };
        let mut row = div()
            .id(("queue-row", ix))
            .group(track_cells::ROW_GROUP)
            .w_full()
            .h(palette::scaled_px(ROW_H))
            .px(tokens::SPACE_SM)
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .cursor_pointer()
            .when(selected, |d| d.bg(palette::alpha(palette::accent(), 0x26)))
            .hover(|d| d.bg(palette::bg_control_hover()))
            .when(!t.explicit, |d| d.opacity(UPCOMING))
            // Only what's queued by hand has a place of its own to move.
            .when(t.explicit, |d| {
                d.on_drag(drag, |drag, _pos, _window, cx| {
                    cx.new(|_| QueueDragPreview {
                        title: drag.title.clone(),
                        extra: drag.ids.len().saturating_sub(1),
                    })
                })
                .drag_over::<QueueDrag>(|style, _, _, _| {
                    style.bg(palette::alpha(palette::accent(), 0x1a))
                })
                .on_drop(cx.listener(move |this, drag: &QueueDrag, _, cx| {
                    this.reorder(&drag.ids, ix, cx);
                }))
            })
            .drag_over::<PlayDrag>(|style, _, _, _| {
                style.bg(palette::alpha(palette::accent(), 0x1a))
            })
            .on_drop(cx.listener(move |this, drag: &PlayDrag, _, cx| {
                this.enqueue_dropped(drag, cx);
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus);
                    if event.click_count > 1 {
                        this.jump(ix, cx);
                    } else if event.modifiers.shift || event.modifiers.secondary() {
                        this.select(ix, event.modifiers, cx);
                    } else if !this.selected.contains(&entry) {
                        // A selected row keeps the set, so a group drag still has it.
                        this.select(ix, event.modifiers, cx);
                    }
                }),
            )
            .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                let mods = event.modifiers();
                if event.click_count() == 1
                    && !mods.shift
                    && !mods.secondary()
                    && this.selected.len() > 1
                    && this.selected.contains(&entry)
                {
                    this.select(ix, Modifiers::default(), cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                    this.menu_row = Some(entry);

                    if !this.selected.contains(&entry) {
                        this.select(ix, Modifiers::default(), cx);
                    }
                }),
            );
        let cover = track_columns::cover_thumb(
            &self.state,
            Some(t.path.as_path()),
            self.column_shown("cover"),
            cx,
        );
        let cell = track_columns::Cell {
            pos: t.pos,
            title: &t.title,
            artist: &t.artist,
            album: &t.album,
            title_reading: &t.title_reading,
            artist_reading: &t.artist_reading,
            album_reading: &t.album_reading,
            year: t.year,
            genre: &t.genre,
            duration_ms: t.duration_ms,
            rating: t.rating,
            track_id: t.track_id.unwrap_or(0),
            favourite,
            playing: false,
            plays: t.plays,
            cover,
        };

        let source = self.source_mark(Some(&t.source));
        // The icon after the title says it already, so the row keeps its number.
        let mark = origin_glyph(t.origin).filter(|_| source.is_none());
        for col in columns() {
            if !self.column_shown(col.key) {
                continue;
            }
            if !has_track && (col.key == "rating" || col.key == "favourite") {
                continue;
            }
            if let Some(path) = mark.filter(|_| col.key == "number") {
                row = row.child(mark_slot(path, palette::text_muted()));
                continue;
            }
            if let Some(c) = track_columns::cell(col.key, &cell, &self.state, ROW_H, false) {
                row = row.child(with_source(col.key, c, source));
            }
        }
        row
    }

    fn source_mark(&self, source: Option<&SourceId>) -> Option<&SourceMark> {
        source
            .filter(|_| self.config.source_icon)
            .and_then(|source| self.sources.get(source))
    }
}

impl ColumnHost for QueuePanel {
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
        self.save_config(cx);
        cx.notify();
    }
}

impl HeadingHost for QueuePanel {
    fn headers(&self) -> Headers {
        self.config.headers
    }

    fn set_headers(&mut self, headers: Headers, cx: &mut Context<Self>) {
        if self.config.headers == headers {
            return;
        }
        self.config.headers = headers;
        self.rebuild_rows();
        self.save_config(cx);
        cx.notify();
    }
}

impl QueryFilter for QueuePanel {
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
        self.refresh_query(cx);
        self.rebuild_rows();
        cx.notify();
    }

    fn after_query_change(&mut self, cx: &mut Context<Self>) {
        panel::refresh_tab_panel(&self.tab_panel, cx);
    }
}

impl PanelSettings for QueuePanel {
    fn state(&self) -> AppState {
        self.state.clone()
    }

    fn chrome(&self) -> &PanelChrome {
        &self.config.chrome
    }

    fn chrome_mut(&mut self) -> &mut PanelChrome {
        &mut self.config.chrome
    }

    fn set_custom_title(&mut self, title: Option<String>, cx: &mut Context<Self>) {
        self.config.chrome.title = title;
        panel::refresh_tab_panel(&self.tab_panel, cx);
        cx.notify();
    }

    fn pages(&self) -> &'static [(&'static str, &'static str)] {
        &[("View", icons::ROWS_3)]
    }

    fn page_body(
        &mut self,
        _page: &'static str,
        q: &Query,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageBody {
        PageBody::new().section(Section::bare(q, |rows| {
            let rows = rows.described(
                &rox_i18n::t!("library-columns"),
                &rox_i18n::t!("panel-columns-description"),
                &["columns", "fields"],
                || {
                    panel::setting_block(
                        rox_i18n::t!("library-columns"),
                        Some(rox_i18n::t!("panel-columns-description")),
                        None,
                        track_columns::checklist(&columns(), self, cx),
                    )
                    .into_any_element()
                },
            );

            rows.row(
                rox_i18n::t!("panel-headings"),
                Some(rox_i18n::t!("queue-headings")),
                panel::choices_shared(
                    &[
                        (rox_i18n::t!("headers-off"), Headers::Off),
                        (rox_i18n::t!("headers-compact"), Headers::Compact),
                        (rox_i18n::t!("headers-expanded"), Headers::Expanded),
                    ],
                    self.config.headers,
                    |this: &mut Self, headers, cx| this.set_headers(headers, cx),
                    cx,
                ),
            )
            .keyed(
                "queue-playing-row",
                &["playing", "current", "now", "top"],
                panel::toggle(
                    self.config.playing_row,
                    |this: &mut Self, on, cx| {
                        this.config.playing_row = on;
                        this.save_config(cx);
                        cx.notify();
                    },
                    cx,
                ),
            )
            .keyed(
                "queue-upcoming-rows",
                &["next", "after", "context", "folder", "album"],
                panel::toggle(
                    self.config.upcoming_rows,
                    |this: &mut Self, on, cx| {
                        this.config.upcoming_rows = on;
                        this.rev = None;
                        this.sync(cx);
                        this.save_config(cx);
                    },
                    cx,
                ),
            )
            .keyed(
                "source-icon",
                &["server", "plugin", "origin", "title"],
                panel::toggle(
                    self.config.source_icon,
                    |this: &mut Self, on, cx| {
                        this.config.source_icon = on;
                        this.save_config(cx);
                        cx.notify();
                    },
                    cx,
                ),
            )
        }))
    }

    fn behavior_section(
        &mut self,
        q: &Query,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Section> {
        vec![Section::new(
            q,
            icons::SEARCH,
            rox_i18n::t!("query-search"),
            None,
            |rows| {
                crate::query::shared_query::search_rows(
                    rows,
                    self.config.search,
                    |this: &mut Self, on, cx| this.set_search(on, cx),
                    self.config.query_source,
                    |this: &mut Self, source, cx| {
                        this.pick_query_source(source, cx);
                        this.save_config(cx);
                    },
                    cx,
                )
            },
        )]
    }
}

impl EventEmitter<PanelEvent> for QueuePanel {}

impl Focusable for QueuePanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for QueuePanel {
    fn panel_name(&self) -> &'static str {
        "queue"
    }

    rox_panel_api::opens_settings!();

    fn accepts_drop(&self, cx: &App) -> bool {
        cx.active_drag_is::<PlayDrag>() || cx.active_drag_is::<ExternalPaths>()
    }

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        panel::title_text(
            self.config.chrome.title.as_deref(),
            rox_i18n::t!("queue-title"),
        )
    }

    rox_panel_api::chrome_panel!();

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
        let clear = cx.entity().downgrade();
        let menu = menu.item(
            PopupMenuItem::new(rox_i18n::t!("queue-clear"))
                .icon(Icon::default().path(icons::TRASH))
                .disabled(!self.tracks.iter().any(|t| t.explicit))
                .on_click(move |_, _, cx| {
                    if let Some(this) = clear.upgrade() {
                        this.update(cx, |this, cx| this.clear(cx));
                    }
                }),
        );
        let menu = menu
            .label(rox_i18n::t!("panel-menu-display"))
            .item(PopupMenuItem::submenu(
                rox_i18n::t!("library-columns"),
                track_columns::columns_submenu(columns(), window, cx),
            ))
            .item(PopupMenuItem::submenu(
                rox_i18n::t!("panel-headings"),
                track_columns::headings_submenu(window, cx),
            ));
        let menu = crate::query::shared_query::search_flyout(
            menu,
            |this: &Self| this.config.query_source,
            |this: &Self| this.config.search,
            &cx.entity(),
            |this: &mut Self, source, cx| {
                this.pick_query_source(source, cx);
                this.save_config(cx);
            },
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
                    (panel.state.clone(), panel.config.clone())
                };
                QueuePanel::new(state, config, window, cx)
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

impl Render for QueuePanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = self.config.chrome.clone();
        panel::themed(&chrome, || self.body(window, cx))
    }
}

impl QueuePanel {
    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.resync_box {
            self.resync_box = false;
            self.sync_query_box(window, cx);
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
            .key_context(QUEUE_UNDO_CONTEXT)
            .on_action(cx.listener(|this, _: &Undo, _, cx| {
                this.state
                    .player
                    .update(cx, |player, cx| player.undo_queue(cx));
            }))
            .on_action(cx.listener(|this, _: &Redo, _, cx| {
                this.state
                    .player
                    .update(cx, |player, cx| player.redo_queue(cx));
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if !this.search.read(cx).is_focused(window, cx) {
                    this.on_key(event, cx);
                }
            }))
            .children(grid_core::search_row(
                self.config.search,
                &self.tab_panel,
                cx.entity_id(),
                &self.search,
                cx,
            ));

        let playing = self.playing.as_ref().filter(|_| self.config.playing_row);
        let root =
            if let Some(p) = playing {
                let has_track = p.track_id.is_some();
                let favourite = p
                    .track_id
                    .map(|id| self.favourites.contains(&id))
                    .unwrap_or(false);
                let cover = track_columns::cover_thumb(
                    &self.state,
                    Some(p.path.as_path()),
                    self.column_shown("cover"),
                    cx,
                );
                let cell = track_columns::Cell {
                    pos: 0,
                    title: &p.title,
                    artist: &p.artist,
                    album: &p.album,
                    title_reading: &p.title_reading,
                    artist_reading: &p.artist_reading,
                    album_reading: &p.album_reading,
                    year: p.year,
                    genre: &p.genre,
                    duration_ms: p.duration_ms,
                    rating: p.rating,
                    track_id: p.track_id.unwrap_or(0),
                    favourite,
                    playing: true,
                    plays: p.plays,
                    cover,
                };
                let source = self.source_mark(self.playing_key.as_ref().map(|key| &key.source));
                let mut strip = div()
                    .flex_none()
                    .w_full()
                    .h(palette::scaled_px(ROW_H))
                    .px(tokens::SPACE_SM)
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .bg(palette::alpha(palette::highlight(), 0x12));
                for col in columns() {
                    if !self.column_shown(col.key) {
                        continue;
                    }
                    if !has_track && (col.key == "rating" || col.key == "favourite") {
                        continue;
                    }
                    let c = if col.key == "number" {
                        mark_slot(icons::PLAY, palette::accent())
                    } else {
                        match track_columns::cell(col.key, &cell, &self.state, ROW_H, false) {
                            Some(c) => with_source(col.key, c, source),
                            None => continue,
                        }
                    };
                    strip = strip.child(c);
                }
                let track_id = p.track_id;
                let weak = cx.entity().downgrade();

                root.child(div().id("queue-playing").flex_none().w_full().child(
                    strip.context_menu(move |menu, window, cx| match weak.upgrade() {
                        Some(this) => playing_menu(menu, &this, track_id, window, cx),
                        None => menu,
                    }),
                ))
            } else {
                root
            };
        let content = if self.rows.is_empty() {
            let message = if !self.tracks.is_empty() {
                rox_i18n::t!("picker-no-matches")
            } else {
                rox_i18n::t!("queue-empty")
            };
            div().flex_1().min_h_0().flex().flex_col().child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(tokens::SPACE_MD)
                    .text_center()
                    .text_color(palette::text_faint())
                    .child(message),
            )
        } else {
            let this = cx.entity().downgrade();
            let fixed = self.config.chrome.min_height.is_some()
                && self.config.chrome.min_height == self.config.chrome.max_height;
            let rows_h = self
                .room
                .filter(|_| fixed)
                .map(|room| whole_rows(room, palette::scaled_px(ROW_H)));

            div()
                .flex_1()
                .min_h_0()
                .relative()
                .when(fixed, |d| d.child(self.ruler(cx)))
                .child(
                    uniform_list("queue-rows", self.rows.len(), move |range, _, cx| {
                        this.upgrade()
                            .map(|this| this.update(cx, |this, cx| this.list_rows(range, cx)))
                            .unwrap_or_default()
                    })
                    .track_scroll(self.scroll.clone())
                    .size_full()
                    .when_some(rows_h, |list, h| list.h(h)),
                )
                .child(panel::list_fades(&self.scroll))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .child(Scrollbar::vertical(&self.scroll)),
                )
        };

        let content = content
            .drag_over::<PlayDrag>(|style, _, _, _| {
                style.bg(palette::alpha(palette::accent(), 0x0f))
            })
            .on_drop(cx.listener(move |this, drag: &PlayDrag, _, cx| {
                this.enqueue_dropped(drag, cx);
            }))
            .drag_over::<ExternalPaths>(|style, _, _, _| {
                style.bg(palette::alpha(palette::accent(), 0x0f))
            })
            .on_drop(cx.listener(move |this, paths: &ExternalPaths, _, cx| {
                this.enqueue_external(paths, cx);
            }));
        let content =
            content.capture_any_mouse_down(cx.listener(|this, event: &MouseDownEvent, _, _| {
                if event.button == MouseButton::Right {
                    this.menu_row = None;
                }
            }));
        let weak = cx.entity().downgrade();
        root.child(content.context_menu(move |menu, window, cx| {
            let Some(this) = weak.upgrade() else {
                return menu;
            };

            let target = {
                let panel = this.read(cx);
                let entry = panel
                    .menu_row
                    .filter(|e| panel.tracks.iter().any(|t| t.entry_id == *e));
                entry.map(|entry| {
                    let track_ids: Vec<i64> = panel
                        .tracks
                        .iter()
                        .filter(|t| panel.selected.contains(&t.entry_id))
                        .filter_map(|t| t.track_id)
                        .collect();
                    let count = panel
                        .is_queued(entry)
                        .then(|| panel.selected_ids().len().max(1));
                    (entry, track_ids, count)
                })
            };
            let Some((entry, track_ids, removable)) = target else {
                return this.update(cx, |this, cx| this.dropdown_menu(menu, window, cx));
            };
            let jump_panel = weak.clone();
            let remove_panel = weak.clone();
            let mut menu = menu.item(
                PopupMenuItem::new(rox_i18n::t!("library-play"))
                    .icon(Icon::default().path(icons::PLAY))
                    .on_click(move |_, _, cx| {
                        if let Some(this) = jump_panel.upgrade() {
                            this.read(cx).play_entry(entry, cx);
                        }
                    }),
            );
            if let Some(count) = removable {
                menu = menu.item(
                    PopupMenuItem::new(
                        rox_i18n::t!("queue-remove", count = count as u64).to_string(),
                    )
                    .icon(Icon::default().path(icons::CLOSE))
                    .on_click(move |_, _, cx| {
                        if let Some(this) = remove_panel.upgrade() {
                            this.update(cx, |this, cx| this.remove(entry, cx));
                        }
                    }),
                );
            }
            if !track_ids.is_empty() {
                let state = this.read(cx).state.clone();
                menu = panel::track_actions(
                    menu.separator(),
                    state,
                    track_ids,
                    rox_i18n::t!("queue-play-now"),
                    window,
                    cx,
                    {
                        let panel = weak.clone();
                        move |_, cx| {
                            if let Some(this) = panel.upgrade() {
                                this.read(cx).play_entry(entry, cx);
                            }
                        }
                    },
                );
            }
            this.update(cx, |this, cx| {
                this.dropdown_menu(menu.separator(), window, cx)
            })
        }))
    }
}

/// A right press on the album heading at `ix`: it selects the album's tracks and opens their menu.
fn heading_menu(
    ix: usize,
    cx: &mut Context<QueuePanel>,
) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |this, _: &MouseDownEvent, _, cx| {
        let Some(run) = heading_run(&this.rows, ix) else {
            return;
        };

        this.menu_row = this.entry_at(run.start);
        this.select(run.start, Modifiers::default(), cx);
        if run.len() > 1 {
            this.select(run.end - 1, Modifiers::shift(), cx);
        }
    })
}

/// The rows of the tracks under the album heading at `ix`.
fn heading_run(rows: &[QRow], ix: usize) -> Option<Range<usize>> {
    let is_track = |row: &QRow| matches!(row, QRow::Track(_));
    let start = ix + rows.get(ix..)?.iter().position(is_track)?;
    let len = rows[start..].iter().take_while(|row| is_track(row)).count();

    Some(start..start + len)
}

/// The playing track's menu. Playing it again starts it over.
fn playing_menu(
    menu: PopupMenu,
    panel: &Entity<QueuePanel>,
    track_id: Option<i64>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let state = panel.read(cx).state.clone();
    let player = state.player.clone();
    let start_over = move |_: &mut Window, cx: &mut App| {
        let player = player.read(cx);
        if let Some(entry) = player.playing_entry() {
            player.jump_to(entry);
        }
    };

    let menu = match track_id {
        Some(id) => panel::track_actions(
            menu,
            state,
            vec![id],
            rox_i18n::t!("library-play"),
            window,
            cx,
            start_over,
        ),

        // A file the library doesn't hold.
        None => menu.item(
            PopupMenuItem::new(rox_i18n::t!("library-play"))
                .icon(Icon::default().path(icons::PLAY))
                .on_click(move |_, window, cx| start_over(window, cx)),
        ),
    }
    .separator();

    panel.update(cx, |panel, cx| panel.dropdown_menu(menu, window, cx))
}

/// The words for what follows the last track, as a sentence.
fn end_words(end: AtTheEnd) -> SharedString {
    match end {
        AtTheEnd::Stops => rox_i18n::t!("queue-end-stops"),
        AtTheEnd::Repeats => rox_i18n::t!("queue-end-repeats"),
        AtTheEnd::RepeatsTrack => rox_i18n::t!("queue-end-repeats-track"),
        AtTheEnd::Drawing => rox_i18n::t!("queue-end-drawing"),
        AtTheEnd::Refills(Refill::List) => rox_i18n::t!("queue-end-list"),
        AtTheEnd::Refills(Refill::Random) => rox_i18n::t!("queue-end-random"),
        AtTheEnd::Refills(Refill::Albums) => rox_i18n::t!("queue-end-albums"),
        AtTheEnd::Refills(Refill::Similar) => rox_i18n::t!("queue-end-similar"),
        AtTheEnd::Refills(Refill::Unplayed) => rox_i18n::t!("queue-end-unplayed"),
        AtTheEnd::Refills(Refill::Source) => rox_i18n::t!("queue-end-source"),
    }
}

fn note_row(ix: usize, icon: &'static str, label: SharedString) -> Stateful<Div> {
    div()
        .id(("queue-note", ix))
        .w_full()
        .h(palette::scaled_px(ROW_H))
        .px(tokens::SPACE_SM)
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_SM)
        .text_color(palette::text_muted())
        .child(
            div().flex_none().w(px(22.)).flex().justify_center().child(
                svg()
                    .path(icon)
                    .size(px(14.))
                    .text_color(palette::text_muted()),
            ),
        )
        .child(div().min_w_0().truncate().child(label))
}

fn next_heading(
    ix: usize,
    from: Option<&Shown>,
    shuffled: Option<ShuffleMode>,
    end: AtTheEnd,
) -> Stateful<Div> {
    let label = match from {
        Some(Shown::Named(name)) => rox_i18n::t!("queue-next-from", name = name.to_string()),
        Some(Shown::Refill) => rox_i18n::t!("queue-next-refill"),
        None => rox_i18n::t!("queue-next"),
    };
    let about = match from {
        Some(Shown::Refill) => rox_i18n::t!("queue-next-refill-about"),
        _ => rox_i18n::t!("queue-next-about"),
    };

    note_row(ix, icons::INFO, label)
        .when_some(shuffled, |row, mode| {
            row.child(
                div()
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_XS)
                    .text_color(palette::text_faint())
                    .child(
                        svg()
                            .path(mode_icon(mode))
                            .size(px(12.))
                            .text_color(palette::text_faint()),
                    )
                    .child(shuffle_label(mode)),
            )
        })
        .border_t_1()
        .border_color(palette::border())
        .tooltip(move |window, cx| {
            let about = about.clone();
            let width = px(TIP_W).min(window.viewport_size().width * 0.8);

            // A set width: under a cap the block is measured unwrapped and the text spills out.
            Tooltip::element(move |_, _| {
                div()
                    .w(width)
                    .flex()
                    .flex_col()
                    .gap(tokens::SPACE_SM)
                    .child(about.clone())
                    .when_some(shuffled, |tip, mode| tip.child(shuffle_on(mode)))
                    .child(end_words(end))
            })
            .build(window, cx)
        })
}

fn end_row(ix: usize, end: AtTheEnd) -> Stateful<Div> {
    let icon = match end {
        AtTheEnd::Stops => icons::STOP,
        AtTheEnd::Repeats => icons::REPEAT,
        AtTheEnd::RepeatsTrack => icons::REPEAT,
        AtTheEnd::Refills(_) | AtTheEnd::Drawing => icons::REFRESH_CW,
    };

    let words = end_words(end);
    note_row(ix, icon, words.clone())
        .border_t_1()
        .border_color(palette::border())
        .tooltip(move |window, cx| {
            let words = words.clone();
            Tooltip::element(move |_, _| div().max_w(px(TIP_W)).child(words.clone()))
                .build(window, cx)
        })
}

fn file_label(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fixed_height_shows_whole_rows() {
        assert_eq!(whole_rows(px(120.), px(30.)), px(120.));
        assert_eq!(whole_rows(px(120.), px(26.25)), px(105.));
        assert_eq!(whole_rows(px(119.8), px(30.)), px(120.));
        assert_eq!(whole_rows(px(20.), px(30.)), px(20.));
    }

    #[test]
    fn a_heading_covers_the_tracks_up_to_the_next_row_that_is_not_one() {
        let rows = [
            QRow::Album(0),
            QRow::AlbumMeta(0),
            QRow::Track(0),
            QRow::Track(1),
            QRow::Next(None),
            QRow::Album(1),
            QRow::Track(2),
            QRow::End,
        ];

        assert_eq!(heading_run(&rows, 0), Some(2..4));
        assert_eq!(heading_run(&rows, 1), Some(2..4), "the meta line too");
        assert_eq!(heading_run(&rows, 5), Some(6..7));
    }

    #[test]
    fn each_name_in_a_row_gets_a_heading_and_a_mix_gets_one_plain_one() {
        let named = |name: &'static str| Some(Shown::Named(name.into()));
        assert!(upcoming_runs(&[]).is_empty());

        // An album, then what the continuation picked after it.
        let after = [named("Alpha"), named("Alpha"), None];
        assert_eq!(upcoming_runs(&after), [(named("Alpha"), 2), (None, 1)]);

        let mixed = [named("Alpha"), None, named("Alpha")];
        assert_eq!(upcoming_runs(&mixed), [(None, 3)]);
    }

    #[test]
    fn a_saved_layout_shows_what_plays_next_and_says_nothing_of_it() {
        let old: QueueConfig = serde_json::from_value(serde_json::json!({
            "columns": ["name"],
            "playing_row": false,
        }))
        .unwrap();
        assert!(old.upcoming_rows);

        let saved = serde_json::to_value(&old).unwrap();
        assert!(saved.get("upcoming_rows").is_none());

        let hidden = QueueConfig {
            upcoming_rows: false,
            ..old
        };
        let back: QueueConfig =
            serde_json::from_value(serde_json::to_value(&hidden).unwrap()).unwrap();
        assert!(!back.upcoming_rows);
    }

    #[test]
    fn builtin_presets_round_trip_through_the_dump() {
        let presets = builtin_presets();
        let mut keys: Vec<&str> = presets.iter().map(|(key, _)| *key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), presets.len(), "duplicate preset key");

        let known: Vec<&str> = columns().iter().map(|c| c.key).collect();
        for (key, config) in presets {
            let info = rox_dock::PanelInfo::panel(serde_json::to_value(&config).unwrap());
            let back: QueueConfig = panel::config_from_info(&info);

            for column in &config.columns {
                assert!(known.contains(&column.as_str()), "{key}: {column}");
            }
            assert_eq!(back.columns, config.columns, "{key}");
            assert!(back.headers == config.headers, "{key}");
            assert!(back.chrome.title.is_none(), "{key}");
        }
    }
}
