use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use gpui::{
    Action, App, ClickEvent, Context, DismissEvent, Div, Entity, EventEmitter, FocusHandle,
    Focusable, KeyDownEvent, Modifiers, MouseButton, MouseDownEvent, ScrollStrategy, SharedString,
    Subscription, UniformListScrollHandle, Window, div, prelude::*, px, relative, svg,
    uniform_list,
};
use gpui_component::input::{MoveDown, MovePageDown, MovePageUp, MoveUp, SelectAll};
use gpui_component::menu::ContextMenuExt;
use gpui_component::tooltip::Tooltip;
use rox_core::QUEUE_CAP;
use rox_core::fmt::fmt_ms;
use rox_library::cue::{Origin, TrackKey};
use rox_library::projection::{FilterSet, Projection, QUERY_FIELDS};
use rox_playback::engine::shuffle_slice;

use rox_core::settings::declared::{self, Shard};
use rox_core::settings::{SearchTrack, SearchWhole};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_api::library_wait::{self, Face, LibraryWait};
use rox_panel_api::panel::{self, AppState};
use rox_panel_api::query::search::{SearchBox, SearchEvent};
use rox_panel_api::query::syntax::{syntax_button, syntax_sheet};
use rox_panel_api::suggest;
use rox_panel_api::track_ui::track_columns;
use rox_services::catalog::LibraryEvent;
use rox_services::player::Player;
use rox_services::thumbs::Thumb;

use crate::album_page::{AlbumPage, PageEvent, Subject};
use crate::workspace::{frame_size, modal_top};

const ROW_H: f32 = 30.;
const ROW_H_COMFORTABLE: f32 = 40.;

const SUBTITLE_H: f32 = 14.;

const VISIBLE_ROWS: usize = 14;

/// The modal's width: a share of the window's, between these two.
const MODAL_W: (f32, f32) = (560., 880.);
const MODAL_SHARE: f32 = 0.5;
/// How tall an album or artist page is in the modal, and the most of the window it takes.
const PAGE_H: f32 = 800.;
const PAGE_SHARE: f32 = 0.7;
/// The modal's distance from the edges of a window it has to shrink for.
const MODAL_GAP: f32 = 8.;
/// The smallest window a page in the modal has room in.
const PAGE_MIN: (f32, f32) = (360., 300.);

const MAX_ARTIST_HITS: usize = 6;
const MAX_ALBUM_HITS: usize = 8;

const PAGE_ROWS: isize = 10;

const ABSENCE_FIELDS: &[&str] = &[
    "year",
    "genre",
    "artist",
    "albumartist",
    "album",
    "title",
    "rating",
    "plays",
    "lastplayed",
];

#[derive(Clone, Copy)]
enum Head {
    Artist {
        album_artist: u32,
        row: u32,
    },
    Album {
        album_artist: u32,
        album: u32,
        row: u32,
    },
}

struct RowInfo {
    ix: usize,
    title: SharedString,
    title_reading: SharedString,
    sub: SharedString,
    trailing: SharedString,
    path: Option<PathBuf>,
    is_head: bool,
    is_station: bool,
}

impl Head {
    fn row(&self) -> u32 {
        match *self {
            Head::Artist { row, .. } | Head::Album { row, .. } => row,
        }
    }

    fn contains(&self, projection: &Projection, row: u32) -> bool {
        let i = row as usize;
        match *self {
            Head::Artist { album_artist, .. } => projection.album_artist[i] == album_artist,
            Head::Album {
                album_artist,
                album,
                ..
            } => projection.album_artist[i] == album_artist && projection.album[i] == album,
        }
    }
}

/// Whether a window has room for the modal with a page in it.
pub(crate) fn page_fits(window: &Window) -> bool {
    let frame = frame_size(window);
    frame.width >= px(PAGE_MIN.0) && frame.height >= px(PAGE_MIN.1)
}

fn modal_width(window: &Window) -> gpui::Pixels {
    let room = frame_size(window).width;

    (room * MODAL_SHARE)
        .clamp(px(MODAL_W.0), px(MODAL_W.1))
        .min(room - px(2. * MODAL_GAP))
}

/// The room inside the modal's border.
pub(crate) fn modal_inner_width(window: &Window) -> gpui::Pixels {
    modal_width(window) - px(2.)
}

#[derive(Clone)]
pub struct Seed {
    pub ids: Vec<i64>,
    pub label: SharedString,
}

struct SeedRows {
    mask: Vec<bool>,
    artists: HashSet<u32>,
    albums: HashSet<(u32, u32)>,
}

fn seed_rows(projection: &Projection, ids: &[i64]) -> SeedRows {
    let mask = projection
        .filter_mask(&FilterSet::with_ids(ids.to_vec()))
        .unwrap_or_else(|| vec![false; projection.len()]);
    let mut artists = HashSet::new();
    let mut albums = HashSet::new();
    for (row, ok) in mask.iter().enumerate() {
        if !ok {
            continue;
        }
        artists.insert(projection.album_artist[row]);
        albums.insert((projection.album_artist[row], projection.album[row]));
    }
    SeedRows {
        mask,
        artists,
        albums,
    }
}

impl SeedRows {
    fn keeps(&self, row: u32) -> bool {
        self.mask.get(row as usize).copied().unwrap_or(false)
    }

    fn keeps_head(&self, head: Head) -> bool {
        match head {
            Head::Artist { album_artist, .. } => self.artists.contains(&album_artist),
            Head::Album {
                album_artist,
                album,
                ..
            } => self.albums.contains(&(album_artist, album)),
        }
    }
}

fn click_selection(
    selected: &HashSet<usize>,
    anchor: Option<usize>,
    ix: usize,
    shift: bool,
    toggle: bool,
) -> (HashSet<usize>, Option<usize>) {
    if shift {
        let start = anchor.unwrap_or(ix);
        let (lo, hi) = (start.min(ix), start.max(ix));
        let range = lo..=hi;
        let set = if toggle {
            selected.iter().copied().chain(range).collect()
        } else {
            range.collect()
        };
        (set, Some(start))
    } else if toggle {
        let mut set = selected.clone();
        if !set.remove(&ix) {
            set.insert(ix);
        }
        (set, Some(ix))
    } else {
        (HashSet::from([ix]), Some(ix))
    }
}

fn nearest_selected(selected: &HashSet<usize>, from: usize) -> Option<usize> {
    selected
        .iter()
        .copied()
        .min_by_key(|&ix| (ix.abs_diff(from), ix))
}

const HIT_ROW: &str = "quick-play-row";

fn station_cell() -> Div {
    let side = palette::scaled_px(track_columns::ROW_HEIGHT_STOCK - 6.);
    div()
        .flex_none()
        .size(side)
        .flex()
        .items_center()
        .justify_center()
        .child(
            svg()
                .path(icons::RADIO)
                .size(px(14.))
                .text_color(palette::text_muted()),
        )
}

struct Page {
    view: Entity<AlbumPage>,
    _events: Subscription,
}

pub struct QuickPlay {
    state: AppState,
    search: Entity<SearchBox>,
    query: String,
    heads: Vec<Head>,
    hits: Arc<Vec<u32>>,
    selected: HashSet<usize>,
    cursor: usize,
    anchor: Option<usize>,
    menu_row: Option<usize>,
    cover_paths: HashMap<i64, Option<PathBuf>>,
    scroll: UniformListScrollHandle,
    error: Option<SharedString>,
    show_config: bool,
    seed: Option<Seed>,
    seed_rows: Option<SeedRows>,
    show_syntax: bool,
    /// The album or artist drawn in place of the results.
    page: Option<Page>,
    hosted: bool,
    wait: Entity<LibraryWait>,
    _input_events: Subscription,
    _library_changed: Subscription,
    _thumbs_changed: Subscription,
}

impl EventEmitter<DismissEvent> for QuickPlay {}

impl Focusable for QuickPlay {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        // The search box isn't drawn while a page is up.
        if let Some(page) = &self.page {
            return page.view.read(cx).focus_handle(cx);
        }

        self.search.read(cx).focus_handle(cx)
    }
}

impl QuickPlay {
    pub fn new(state: AppState, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| SearchBox::new("quick-play-search-placeholder", "", window, cx));
        let _input_events = cx.subscribe_in(&search, window, Self::on_search_event);

        let _library_changed = cx.subscribe(
            &state.library,
            |this: &mut QuickPlay, _, event: &LibraryEvent, cx| {
                if !matches!(event, LibraryEvent::Updated) {
                    return;
                }
                this.attach_suggestions(cx);
                this.refresh(cx);
            },
        );
        let _thumbs_changed = cx.observe(&state.thumbs, |_: &mut QuickPlay, _, cx| cx.notify());
        let wait = cx.new(|_| LibraryWait::new(state.library.clone()));
        let mut this = QuickPlay {
            state,
            search,
            query: String::new(),
            heads: Vec::new(),
            hits: Arc::new(Vec::new()),
            selected: HashSet::from([0]),
            cursor: 0,
            anchor: Some(0),
            menu_row: None,
            cover_paths: HashMap::new(),
            scroll: UniformListScrollHandle::new(),
            error: None,
            show_config: false,
            seed: None,
            seed_rows: None,
            show_syntax: false,
            page: None,
            hosted: false,
            wait,
            _input_events,
            _library_changed,
            _thumbs_changed,
        };
        this.attach_suggestions(cx);
        this.refresh(cx);
        this
    }

    pub fn set_hosted(&mut self, hosted: bool) {
        self.hosted = hosted;
    }

    fn attach_suggestions(&self, cx: &mut Context<Self>) {
        let provider = suggest::query_provider(&self.state.library, cx);
        self.search
            .update(cx, |search, cx| search.set_completions(provider, cx));
    }

    pub fn set_seed(&mut self, seed: Option<Seed>, cx: &mut Context<Self>) {
        self.seed = seed;
        self.page = None;
        self.refresh(cx);
    }

    pub fn set_query(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.search
            .update(cx, |search, cx| search.set_value(text, window, cx));
        self.query = text.to_string();
        self.page = None;
        self.refresh(cx);
    }

    fn row_h(&self) -> f32 {
        let base = if declared::SEARCH_COMFORTABLE.now() {
            ROW_H_COMFORTABLE
        } else {
            ROW_H
        };
        let base = if declared::SEARCH_SUBTITLE.now() {
            base + SUBTITLE_H
        } else {
            base
        };
        base * palette::font_scale()
    }

    fn menu_action(
        &mut self,
        action: Box<dyn Action>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.search
            .update(cx, |search, cx| search.menu_action(action, window, cx))
    }

    fn toggle_config(&mut self, cx: &mut Context<Self>) {
        self.show_config = !self.show_config;
        cx.notify();
    }

    fn len(&self) -> usize {
        self.heads.len() + self.hits.len()
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let (heads, hits, seed_rows) = {
            let library = self.state.library.read(cx);
            match library.projection() {
                Some(projection) => {
                    let seed = self
                        .seed
                        .as_ref()
                        .map(|seed| seed_rows(projection, &seed.ids));
                    if !self.query.is_empty() {
                        let mut heads = Vec::new();
                        for hit in projection
                            .search_artists(&self.query)
                            .into_iter()
                            .take(MAX_ARTIST_HITS)
                        {
                            heads.push(Head::Artist {
                                album_artist: hit.album_artist,
                                row: hit.row,
                            });
                        }
                        for hit in projection
                            .search_albums(&self.query)
                            .into_iter()
                            .take(MAX_ALBUM_HITS)
                        {
                            heads.push(Head::Album {
                                album_artist: hit.album_artist,
                                album: hit.album,
                                row: hit.row,
                            });
                        }

                        let mut hits = projection.search_all(&self.query);
                        if let Some(rows) = &seed {
                            heads.retain(|head| rows.keeps_head(*head));
                            hits.retain(|&row| rows.keeps(row));
                        }
                        (heads, Arc::new(hits), seed)
                    } else if let Some(rows) = &seed {
                        let ordered: Vec<u32> = library
                            .order()
                            .iter()
                            .copied()
                            .filter(|&row| rows.keeps(row))
                            .collect();
                        (Vec::new(), Arc::new(ordered), seed)
                    } else {
                        let mut rows = library.order().as_ref().clone();
                        shuffle_slice(&mut rows);
                        (Vec::new(), Arc::new(rows), seed)
                    }
                }
                None => (Vec::new(), Arc::new(Vec::new()), None),
            }
        };
        self.heads = heads;
        self.hits = hits;
        self.seed_rows = seed_rows;
        self.cover_paths.clear();
        self.selected = HashSet::from([0]);
        self.cursor = 0;
        self.anchor = Some(0);
        self.menu_row = None;
        self.error = None;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    fn on_search_event(
        &mut self,
        search: &Entity<SearchBox>,
        event: &SearchEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            SearchEvent::Changed => {
                self.query = search.read(cx).query().to_string();
                self.page = None;
                self.refresh(cx);
            }

            SearchEvent::Submitted => {
                if self.page.is_none() && !self.selected.is_empty() {
                    self.activate(self.cursor, window, cx);
                }
            }
            SearchEvent::Dismissed => cx.emit(DismissEvent),
            SearchEvent::FocusChanged => {}
        }
    }

    fn move_selected(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.page.is_some() {
            return;
        }

        let len = self.len();
        if len == 0 {
            return;
        }
        let ix = (self.cursor as isize + delta).clamp(0, len as isize - 1) as usize;
        if ix == self.cursor && self.selected.len() == 1 {
            return;
        }
        self.cursor = ix;
        self.selected = HashSet::from([ix]);
        self.anchor = Some(ix);
        self.scroll.scroll_to_item(ix, ScrollStrategy::Top);
        cx.notify();
    }

    fn select_all(&mut self, cx: &mut Context<Self>) {
        let len = self.len();
        if len == 0 {
            return;
        }
        self.selected = (0..len).collect();
        self.anchor = Some(0);
        cx.notify();
    }

    fn select(
        &mut self,
        ix: usize,
        modifiers: Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if ix >= self.len() {
            return;
        }
        let (selected, anchor) = click_selection(
            &self.selected,
            self.anchor,
            ix,
            modifiers.shift,
            modifiers.secondary(),
        );

        self.cursor = if selected.contains(&ix) {
            ix
        } else {
            nearest_selected(&selected, ix).unwrap_or(self.cursor)
        };
        self.selected = selected;
        self.anchor = anchor;
        let handle = self.search.read(cx).focus_handle(cx);
        window.focus(&handle);
        cx.notify();
    }

    fn play_ids(&self, ix: usize, cx: &App) -> Vec<i64> {
        if ix >= self.len() {
            return Vec::new();
        }
        let library = self.state.library.read(cx);
        let Some(projection) = library.projection() else {
            return Vec::new();
        };
        if ix < self.heads.len() {
            let head = self.heads[ix];
            let seed = self.seed_rows.as_ref();
            library
                .order()
                .iter()
                .copied()
                .filter(|&row| head.contains(projection, row))
                .filter(|&row| seed.is_none_or(|seed| seed.keeps(row)))
                .take(QUEUE_CAP)
                .map(|row| projection.db_id[row as usize])
                .collect()
        } else {
            let track_ix = ix - self.heads.len();
            self.hits[track_ix..]
                .iter()
                .take(QUEUE_CAP)
                .map(|&row| projection.db_id[row as usize])
                .collect()
        }
    }

    fn selection_ids(&self, cx: &App) -> Vec<i64> {
        let mut rows: Vec<usize> = self.selected.iter().copied().collect();
        rows.sort_unstable();
        let library = self.state.library.read(cx);
        let Some(projection) = library.projection() else {
            return Vec::new();
        };
        let seed = self.seed_rows.as_ref();
        let mut seen = HashSet::new();
        let mut ids = Vec::new();
        for ix in rows {
            if ix < self.heads.len() {
                let head = self.heads[ix];
                ids.extend(
                    library
                        .order()
                        .iter()
                        .copied()
                        .filter(|&row| head.contains(projection, row))
                        .filter(|&row| seed.is_none_or(|seed| seed.keeps(row)))
                        .map(|row| projection.db_id[row as usize]),
                );
            } else if let Some(&row) = self.hits.get(ix - self.heads.len()) {
                ids.push(projection.db_id[row as usize]);
            }
        }
        ids.retain(|id| seen.insert(*id));
        ids.truncate(QUEUE_CAP);
        ids
    }

    /// The name of the artist or album at `ix`, None for a track.
    fn head_name(&self, ix: usize, cx: &App) -> Option<String> {
        let library = self.state.library.read(cx);
        let projection = library.projection()?;
        let name = match *self.heads.get(ix)? {
            Head::Artist { album_artist, .. } => {
                &projection.album_artists.strings[album_artist as usize]
            }

            Head::Album { album, .. } => &projection.albums.strings[album as usize],
        };

        Some(name.clone())
    }

    /// Plays all of `ids` by the `name` of the artist or album they are, or as a selection.
    fn play_whole(&mut self, ids: Vec<i64>, name: Option<String>, cx: &mut Context<Self>) {
        self.play_with(ids, cx, |player, keys, cx| {
            player.play_whole(keys, cx);
            if let Some(name) = name {
                player.set_played_from(name);
            }
        });
    }

    fn play_with(
        &mut self,
        ids: Vec<i64>,
        cx: &mut Context<Self>,
        play: impl FnOnce(&mut Player, Vec<TrackKey>, &mut Context<Player>),
    ) {
        if ids.is_empty() {
            return;
        }
        let result = self.state.library.read(cx).keys_for(&ids);
        match result {
            Ok(keys) => {
                self.state
                    .player
                    .update(cx, |player, cx| play(player, keys, cx));
                self.picked(cx);
            }
            Err(e) => {
                self.error = Some(rox_services::catalog::read_failed(e));
                cx.notify();
            }
        }
    }

    fn show(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(subject) = self.subject(ix, cx) {
            self.show_page(subject, window, cx);
        }
    }

    /// Opens the page of `subject`, behind the one that's open already.
    pub(crate) fn show_page(
        &mut self,
        subject: Subject,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(page) = &self.page {
            page.view
                .update(cx, |view, cx| view.go(subject, window, cx));
            return;
        }

        let state = self.state.clone();
        let modal = !self.hosted;
        let view = cx.new(|cx| AlbumPage::new(state, subject, modal, window, cx));
        let _events = cx.subscribe_in(&view, window, |this, _, event, window, cx| match event {
            PageEvent::Left => this.leave_page(window, cx),
            PageEvent::Picked => this.picked(cx),
        });

        self.page = Some(Page { view, _events });
        cx.notify();
    }

    fn leave_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.page = None;
        window.focus(&self.search.read(cx).focus_handle(cx));
        cx.notify();
    }

    fn subject(&self, ix: usize, cx: &App) -> Option<Subject> {
        let library = self.state.library.read(cx);
        let projection = library.projection()?;
        let artist = |id: u32| projection.album_artists.strings[id as usize].clone();

        Some(match *self.heads.get(ix)? {
            Head::Artist { album_artist, .. } => Subject::Artist(artist(album_artist)),

            Head::Album {
                album_artist,
                album,
                ..
            } => Subject::Album {
                artist: artist(album_artist),
                title: projection.albums.strings[album as usize].clone(),
            },
        })
    }

    /// The search over the main window closes behind a pick.
    fn picked(&self, cx: &mut Context<Self>) {
        if !self.hosted && !declared::SEARCH_KEEP_OPEN.now() {
            cx.emit(DismissEvent);
        }
    }

    /// What a click or Enter on a row does, which the settings choose.
    fn activate(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if ix < self.heads.len() {
            match declared::SEARCH_WHOLE.now() {
                SearchWhole::Play => self.play(ix, cx),
                SearchWhole::Show => self.show(ix, window, cx),
            }
            return;
        }

        let next = match declared::SEARCH_TRACK.now() {
            SearchTrack::Play => return self.play(ix, cx),
            SearchTrack::Next => true,
            SearchTrack::Queue => false,
        };
        self.enqueue(ix, next, cx);
        self.picked(cx);
    }

    fn play(&mut self, ix: usize, cx: &mut Context<Self>) {
        let ids = self.play_ids(ix, cx);
        match self.head_name(ix, cx) {
            Some(name) => self.play_whole(ids, Some(name), cx),
            None => self.play_with(ids, cx, |player, keys, cx| player.play(keys, cx)),
        }
    }

    /// Queues the row alone: an artist's or album's tracks, or the one track.
    fn enqueue(&self, ix: usize, next: bool, cx: &mut Context<Self>) {
        let mut ids = self.play_ids(ix, cx);
        if ix >= self.heads.len() {
            ids.truncate(1);
        }

        panel::queue_tracks(&self.state, &ids, next, cx);
    }

    fn row_button(
        &self,
        ix: usize,
        name: &'static str,
        icon: &'static str,
        tip: SharedString,
        act: fn(&mut Self, usize, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        div()
            .id((name, ix))
            .flex_none()
            .size(px(24.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(tokens::RADIUS)
            .cursor_pointer()
            .opacity(0.)
            .group_hover(HIT_ROW, |button| button.opacity(1.))
            .hover(|button| button.bg(palette::bg_control_hover()))
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| act(this, ix, cx)))
            .child(
                svg()
                    .path(icon)
                    .size(px(14.))
                    .text_color(palette::text_muted()),
            )
    }

    fn hit_rows(&mut self, range: std::ops::Range<usize>, cx: &mut Context<Self>) -> Vec<Div> {
        let show_cover = declared::SEARCH_COVER.now();
        let hosted = self.hosted;
        let head_count = self.heads.len();
        let rows: Vec<RowInfo> = {
            let QuickPlay {
                state,
                heads,
                hits,
                cover_paths,
                ..
            } = self;
            let library = state.library.read(cx);
            let Some(projection) = library.projection() else {
                return Vec::new();
            };
            let mut cover_path = |row: u32| {
                if !show_cover {
                    return None;
                }
                let id = projection.db_id[row as usize];
                cover_paths
                    .entry(id)
                    .or_insert_with(|| {
                        library
                            .paths_for(&[id])
                            .ok()
                            .and_then(|mut paths| paths.pop())
                    })
                    .clone()
            };
            range
                .filter_map(|ix| {
                    if ix < head_count {
                        let head = *heads.get(ix)?;
                        let (title, reading, sub, tag) = match head {
                            Head::Artist { album_artist, .. } => (
                                projection.album_artists.strings[album_artist as usize].clone(),
                                projection
                                    .album_artists
                                    .sort_name(album_artist as usize)
                                    .to_string(),
                                String::new(),
                                rox_i18n::t!("quick-play-tag-artist"),
                            ),
                            Head::Album {
                                album_artist,
                                album,
                                ..
                            } => (
                                projection.albums.strings[album as usize].clone(),
                                projection.albums.sort_name(album as usize).to_string(),
                                projection.album_artists.strings[album_artist as usize].clone(),
                                rox_i18n::t!("quick-play-tag-album"),
                            ),
                        };
                        return Some(RowInfo {
                            ix,
                            title: SharedString::from(title),
                            title_reading: SharedString::from(reading),
                            sub: SharedString::from(sub),
                            trailing: tag,
                            path: cover_path(head.row()),
                            is_head: true,
                            is_station: false,
                        });
                    }
                    let row = *hits.get(ix - head_count)?;
                    let v = projection.resolve(row);

                    let is_station = Origin::of(v.source) == Origin::Radio;
                    let sub = match (is_station, v.artist.is_empty(), v.album.is_empty()) {
                        (true, _, _) => rox_i18n::t!("metadata-source-radio").to_string(),
                        (_, false, false) => format!("{} - {}", v.artist, v.album),
                        (_, false, true) => v.artist.to_string(),
                        (_, true, false) => v.album.to_string(),
                        (_, true, true) => String::new(),
                    };

                    let time = if v.duration_ms == 0 {
                        SharedString::default()
                    } else {
                        SharedString::from(fmt_ms(v.duration_ms))
                    };
                    Some(RowInfo {
                        ix,
                        title: SharedString::from(v.title.to_string()),
                        title_reading: SharedString::from(v.title_sort.to_string()),
                        sub: SharedString::from(sub),
                        trailing: time,
                        path: match is_station {
                            true => None,
                            false => cover_path(row),
                        },
                        is_head: false,
                        is_station,
                    })
                })
                .collect()
        };
        let covers: Vec<Option<Thumb>> = rows
            .iter()
            .map(|info| {
                track_columns::cover_thumb(&self.state, info.path.as_deref(), show_cover, cx)
            })
            .collect();
        let row_h = self.row_h();
        let readings = rox_core::settings::show_readings();
        rows.into_iter()
            .zip(covers)
            .map(|(info, cover)| {
                let RowInfo {
                    ix,
                    title,
                    title_reading,
                    sub,
                    trailing,
                    path: _,
                    is_head,
                    is_station,
                } = info;
                div()
                    .group(HIT_ROW)
                    .w_full()
                    .h(px(row_h))
                    .px(tokens::SPACE_SM)
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .cursor_pointer()
                    .when(self.selected.contains(&ix), |d| {
                        d.bg(palette::alpha(palette::accent(), 0x26))
                    })
                    .when(
                        hosted && self.cursor == ix && self.selected.len() > 1,
                        |d| d.bg(palette::alpha(palette::accent(), 0x3d)),
                    )
                    .hover(|d| d.bg(palette::bg_control_hover_opaque()))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            if !this.hosted || event.click_count > 1 {
                                this.activate(ix, window, cx);
                            } else {
                                this.select(ix, event.modifiers, window, cx);
                            }
                        }),
                    )
                    .when(hosted, |d| {
                        d.on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                                this.menu_row = Some(ix);
                                if !this.selected.contains(&ix) {
                                    this.select(ix, Modifiers::default(), window, cx);
                                }
                            }),
                        )
                    })
                    .when(is_station, |d| d.child(station_cell()))
                    .when(show_cover && !is_station, |d| {
                        d.child(track_columns::cover_cell(
                            &cover,
                            track_columns::ROW_HEIGHT_STOCK,
                        ))
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .justify_center()
                            .child(div().w_full().truncate().child(panel::named(
                                &title,
                                &title_reading,
                                readings,
                            )))
                            .when(declared::SEARCH_SUBTITLE.now() && !sub.is_empty(), |d| {
                                d.child(
                                    div()
                                        .w_full()
                                        .truncate()
                                        .text_xs()
                                        .text_color(palette::text_secondary())
                                        .child(sub),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            // The row plays or selects on a press.
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .child(self.row_button(
                                ix,
                                "quick-play-play",
                                icons::PLAY,
                                rox_i18n::t!("library-play"),
                                Self::play,
                                cx,
                            ))
                            .child(self.row_button(
                                ix,
                                "quick-play-queue",
                                icons::LIST_MUSIC,
                                rox_i18n::t!("panel-add-to-queue"),
                                |this, ix, cx| this.enqueue(ix, false, cx),
                                cx,
                            )),
                    )
                    .when(
                        is_head || (declared::SEARCH_DURATION.now() && !trailing.is_empty()),
                        |d| {
                            d.child(
                                div()
                                    .flex_none()
                                    .text_color(palette::text_muted())
                                    .child(trailing),
                            )
                        },
                    )
            })
            .collect()
    }

    fn hint_chip(&self, term: SharedString, cx: &mut Context<Self>) -> Div {
        div()
            .px(tokens::SPACE_XS)
            .rounded(tokens::RADIUS)
            .bg(palette::bg_control())
            .cursor_pointer()
            .hover(|d| d.bg(palette::bg_control_hover_opaque()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener({
                    let term = term.clone();
                    move |this, _, window, cx| {
                        this.search
                            .update(cx, |search, cx| search.append_term(&term, window, cx));
                    }
                }),
            )
            .child(term)
    }

    fn hint_row(&self, cx: &mut Context<Self>) -> Div {
        div()
            .px(tokens::SPACE_SM)
            .py(tokens::SPACE_XS)
            .border_t_1()
            .border_color(palette::border())
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(tokens::SPACE_XS)
            .text_xs()
            .text_color(palette::text_muted())
            .child(syntax_button(
                self.show_syntax,
                cx.listener(|this, _, _, cx| {
                    this.show_syntax = !this.show_syntax;
                    cx.notify();
                }),
            ))
            .children(
                QUERY_FIELDS
                    .iter()
                    .map(|(name, _)| self.hint_chip(SharedString::from(format!("{name}:")), cx)),
            )
            .children(
                ABSENCE_FIELDS
                    .iter()
                    .map(|name| self.hint_chip(SharedString::from(format!("-{name} ")), cx)),
            )
    }

    fn seed_chip(&self, label: SharedString, cx: &mut Context<Self>) -> Div {
        div()
            .pt(tokens::SPACE_SM)
            .flex()
            .flex_row()
            .items_center()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(tokens::SPACE_XS)
                    .pl(tokens::SPACE_XS)
                    .pr(px(3.))
                    .py(px(1.))
                    .rounded(tokens::RADIUS)
                    .bg(palette::bg_control())
                    .text_xs()
                    .text_color(palette::text())
                    .child(label)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| this.set_seed(None, cx)),
                            )
                            .child(
                                svg()
                                    .path(icons::CLOSE)
                                    .size(px(10.))
                                    .text_color(palette::text_muted()),
                            ),
                    ),
            )
    }

    fn config_button(&self, cx: &mut Context<Self>) -> Div {
        let on = self.show_config;
        div()
            .flex_none()
            .p(tokens::SPACE_XS)
            .rounded(tokens::RADIUS)
            .cursor_pointer()
            .when(on, |d| d.bg(palette::bg_control_active()))
            .when(!on, |d| d.hover(|d| d.bg(palette::bg_control())))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.toggle_config(cx)),
            )
            .child(svg().path(icons::SLIDERS).size(px(16.)).text_color(if on {
                palette::text()
            } else {
                palette::text_muted()
            }))
    }

    fn config_panel(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(tokens::SPACE_SM)
            .p(tokens::SPACE_SM)
            // The controls read against this ground and vanish on the search's own.
            .bg(palette::bg_elevated_opaque())
            .border_b_1()
            .border_color(palette::border())
            .child(panel::setting_row_wrap(
                rox_i18n::t!("quick-play-whole"),
                None,
                whole_choices(cx),
            ))
            .child(panel::setting_row_wrap(
                rox_i18n::t!("quick-play-track"),
                None,
                track_choices(cx),
            ))
            .when(!self.hosted, |d| {
                d.child(panel::setting_row(
                    rox_i18n::t!(declared::SEARCH_KEEP_OPEN.label),
                    None,
                    panel::toggle(
                        declared::SEARCH_KEEP_OPEN.now(),
                        |_: &mut Self, on, cx| declared::SEARCH_KEEP_OPEN.set(on, cx),
                        cx,
                    ),
                ))
            })
            .child(panel::setting_row_wrap(
                rox_i18n::t!("quick-play-display"),
                None,
                div()
                    .flex()
                    .flex_row()
                    .gap(tokens::SPACE_XS)
                    .child(display_toggle(icons::IMAGE, &declared::SEARCH_COVER, cx))
                    .child(display_toggle(
                        icons::ALIGN_LEFT,
                        &declared::SEARCH_SUBTITLE,
                        cx,
                    ))
                    .child(display_toggle(icons::CLOCK, &declared::SEARCH_DURATION, cx))
                    .child(display_toggle(
                        icons::ROWS_2,
                        &declared::SEARCH_COMFORTABLE,
                        cx,
                    ))
                    .child(display_toggle(icons::TAG, &declared::SEARCH_TERMS, cx))
                    .when(!self.hosted, |d| {
                        d.child(display_toggle(icons::CONTRAST, &declared::SEARCH_DIM, cx))
                    }),
            ))
    }

    /// The search box, or the way back while a page is up.
    fn top_row(&mut self, cx: &mut Context<Self>) -> Div {
        let row = div()
            .flex_none()
            .border_b_1()
            .border_color(palette::border());

        if let Some(page) = &self.page {
            let view = page.view.clone();
            let back = rox_panel_kit::ui::small_button(
                view.read(cx).back_label(),
                icons::ARROW_LEFT,
                false,
                move |_, window, cx| view.update(cx, |view, cx| view.back(window, cx)),
            )
            .keyed("album-page-back");

            // The page's own side padding, so the button starts at the cover's edge.
            return row.flex().px(px(16.)).py(tokens::SPACE_SM).child(back);
        }

        row.p(tokens::SPACE_SM)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(self.search.update(cx, |search, cx| search.element(cx))),
                    )
                    .child(self.config_button(cx)),
            )
            .when_some(
                self.seed.as_ref().map(|seed| seed.label.clone()),
                |d, label| d.child(self.seed_chip(label, cx)),
            )
    }
}

/// An icon that's lit while its setting is on and says what the setting does on hover.
fn display_toggle<S: Shard>(
    icon: &'static str,
    setting: &'static declared::Toggle<S>,
    cx: &mut Context<QuickPlay>,
) -> impl IntoElement + use<S> {
    let on = setting.now();
    let tip = rox_i18n::t!(&format!("{}.description", setting.label));

    div()
        .id(setting.label)
        .relative()
        .flex_none()
        .p(tokens::SPACE_XS)
        .rounded(tokens::RADIUS)
        .children(rox_panel_kit::ui::control_edge(tokens::RADIUS))
        .cursor_pointer()
        .when(on, |d| d.bg(palette::bg_control_active()))
        .when(!on, |d| d.hover(|d| d.bg(palette::bg_control())))
        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |_, _, _, cx| {
                setting.set(!on, cx);
                cx.notify();
            }),
        )
        .child(svg().path(icon).size(px(16.)).text_color(if on {
            palette::accent()
        } else {
            palette::text_muted()
        }))
}

/// The pane here and the Settings window both draw these two.
pub(crate) fn whole_choices<P: 'static>(cx: &mut Context<P>) -> Div {
    panel::choices_shared(
        &[
            (rox_i18n::t!("library-play"), SearchWhole::Play),
            (rox_i18n::t!("quick-play-whole-show"), SearchWhole::Show),
        ],
        declared::SEARCH_WHOLE.now(),
        |_, pick, cx| declared::SEARCH_WHOLE.set(pick, cx),
        cx,
    )
}

pub(crate) fn track_choices<P: 'static>(cx: &mut Context<P>) -> Div {
    panel::choices_shared(
        &[
            (rox_i18n::t!("library-play"), SearchTrack::Play),
            (rox_i18n::t!("panel-play-next"), SearchTrack::Next),
            (rox_i18n::t!("panel-add-to-queue"), SearchTrack::Queue),
        ],
        declared::SEARCH_TRACK.now(),
        |_, pick, cx| declared::SEARCH_TRACK.set(pick, cx),
        cx,
    )
}

impl Render for QuickPlay {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let len = self.len();

        let face = library_wait::face(
            self.state.library.read(cx).phase(),
            len > 0,
            !self.query.is_empty(),
        );

        let shown_rows = if face == Face::Wait {
            3
        } else {
            len.clamp(1, VISIBLE_ROWS)
        };
        let list_h: gpui::Length = if self.hosted {
            relative(1.).into()
        } else {
            px(self.row_h() * shown_rows as f32).into()
        };
        let this = cx.entity().downgrade();
        let list = if face == Face::Wait {
            div()
                .h(list_h)
                .flex()
                .child(library_wait::wait(&self.wait))
                .into_any_element()
        } else if face != Face::Rows {
            div()
                .h(list_h)
                .flex()
                .items_center()
                .justify_center()
                .text_color(palette::text_muted())
                .child(if face == Face::NoMatches {
                    rox_i18n::t!("picker-no-matches")
                } else {
                    rox_i18n::t!("quick-play-library-empty")
                })
                .into_any_element()
        } else {
            uniform_list("quick-play-hits", len, move |range, _, cx| {
                this.upgrade()
                    .map(|this| this.update(cx, |this, cx| this.hit_rows(range, cx)))
                    .unwrap_or_default()
            })
            .track_scroll(self.scroll.clone())
            .h(list_h)
            .w_full()
            .into_any_element()
        };

        let list = if self.hosted {
            let weak = cx.entity().downgrade();
            div()
                .flex_1()
                .min_h_0()
                .child(list)
                .capture_any_mouse_down(cx.listener(|this, event: &MouseDownEvent, _, _| {
                    if event.button == MouseButton::Right {
                        this.menu_row = None;
                    }
                }))
                .context_menu(move |menu, window, cx| {
                    let Some(this) = weak.upgrade() else {
                        return menu;
                    };
                    let Some(ix) = ({
                        let view = this.read(cx);
                        view.menu_row.filter(|ix| *ix < view.len())
                    }) else {
                        return menu;
                    };
                    let view = this.read(cx);
                    let ids = view.selection_ids(cx);
                    let rows = view.selected.len();
                    let label = if rows > 1 {
                        rox_i18n::t!("library-play-tracks", count = rows as u64).to_string()
                    } else {
                        match view.heads.get(ix) {
                            Some(Head::Album { .. }) => {
                                rox_i18n::t!("library-play-album").to_string()
                            }
                            Some(Head::Artist { .. }) => {
                                rox_i18n::t!("library-play-group").to_string()
                            }
                            None => rox_i18n::t!("library-play").to_string(),
                        }
                    };
                    let state = view.state.clone();
                    let play = this.downgrade();
                    let extras = panel::Extras {
                        pages: true,
                        ..panel::Extras::default()
                    };
                    let on_play = move |_: &mut Window, cx: &mut App| {
                        let Some(this) = play.upgrade() else {
                            return;
                        };
                        this.update(cx, |this, cx| {
                            if this.selected.len() > 1 {
                                let ids = this.selection_ids(cx);
                                this.play_whole(ids, None, cx);
                            } else {
                                this.play(ix, cx);
                            }
                        });
                    };
                    panel::track_actions_with(menu, state, ids, label, extras, window, cx, on_play)
                })
                .into_any_element()
        } else {
            list
        };

        let terms = declared::SEARCH_TERMS.now();
        let body = match &self.page {
            Some(page) => div()
                .min_h_0()
                .bg(palette::bg_elevated_opaque())
                .map(|d| match self.hosted {
                    true => d.flex_1(),
                    false => {
                        let room = frame_size(window).height * PAGE_SHARE;
                        let room = room.max(px(PAGE_MIN.1));
                        d.flex()
                            .flex_col()
                            .max_h(palette::scaled_px(PAGE_H).min(room))
                    }
                })
                .child(page.view.clone())
                .into_any_element(),

            None => list,
        };

        div()
            .when(self.hosted, |d| d.size_full())
            .when(!self.hosted, |d| {
                let room = frame_size(window).height - modal_top(window);
                d.w(modal_width(window)).max_h(room - px(MODAL_GAP))
            })
            .flex()
            .flex_col()
            .bg(palette::bg_menu_opaque())
            .when(!self.hosted, |d| {
                d.rounded(tokens::RADIUS)
                    .border_1()
                    .border_color(palette::border_light())
                    .shadow_md()
                    .occlude()
                    .on_mouse_down_out(cx.listener(|_, _, _, cx| cx.emit(DismissEvent)))
            })
            .key_context("SearchInput")
            // The single-line input swallows up, down and the page keys, so the list goes first.
            .capture_action(cx.listener(|this, _: &MoveUp, window, cx| {
                if !this.menu_action(Box::new(MoveUp), window, cx) {
                    this.move_selected(-1, cx);
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, window, cx| {
                if !this.menu_action(Box::new(MoveDown), window, cx) {
                    this.move_selected(1, cx);
                }
            }))
            .capture_action(
                cx.listener(|this, _: &MovePageUp, _, cx| this.move_selected(-PAGE_ROWS, cx)),
            )
            .capture_action(
                cx.listener(|this, _: &MovePageDown, _, cx| this.move_selected(PAGE_ROWS, cx)),
            )
            .capture_action(cx.listener(|this, _: &SelectAll, _, cx| {
                if this.hosted && this.page.is_none() {
                    this.select_all(cx);
                } else {
                    cx.propagate();
                }
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key != "escape" {
                    return;
                }

                if this.page.is_some() {
                    this.leave_page(window, cx);
                } else {
                    cx.emit(DismissEvent);
                }
            }))
            .child(self.top_row(cx))
            .when(self.show_config && self.page.is_none(), |d| {
                d.child(self.config_panel(cx))
            })
            .child(body)
            .when(self.show_syntax && self.page.is_none() && terms, |d| {
                d.child(
                    syntax_sheet(&self.search)
                        .px(tokens::SPACE_SM)
                        .py(tokens::SPACE_XS)
                        .border_t_1()
                        .border_color(palette::border()),
                )
            })
            .when(self.page.is_none() && terms, |d| d.child(self.hint_row(cx)))
            .when_some(self.error.clone(), |d, error| {
                d.child(
                    div()
                        .px(tokens::SPACE_SM)
                        .py(tokens::SPACE_XS)
                        .border_t_1()
                        .border_color(palette::border())
                        .text_color(palette::text_muted())
                        .child(error),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rox_library::rusqlite::Connection;
    use rox_library::{TrackRow, store};

    fn track(path: &str, album_artist: &str, album: &str) -> TrackRow {
        TrackRow {
            remote_url: String::new(),
            remote_live: false,
            path: path.into(),
            sub: 0,
            cue: None,
            title: "Song".into(),
            artist: album_artist.into(),
            album_artist: album_artist.into(),
            album: album.into(),
            title_sort: String::new(),
            artist_sort: String::new(),
            album_artist_sort: String::new(),
            album_sort: String::new(),
            genre: String::new(),
            comment: String::new(),
            composer: String::new(),
            recording_id: String::new(),
            isrc: String::new(),
            month: 0,
            day: 0,
            year: 0,
            disc_no: 1,
            track_no: 1,
            duration_ms: 200_000,
            codec: "mp3".into(),
            bitrate_kbps: 320,
            sample_rate_hz: 44100,
            bit_depth: 0,
            rating: 0,
            replay_gain: Default::default(),
            bpm: None,
            size: 0,
            mtime: 0,
            ..Default::default()
        }
    }

    fn projection(rows: &[TrackRow]) -> Projection {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(&mut conn, rows).unwrap();
        Projection::load_serial(&conn, false).unwrap()
    }

    #[test]
    fn a_seed_keeps_its_own_rows_and_the_groups_they_sit_in() {
        let p = projection(&[
            track("/m/a/1.mp3", "In", "First"),
            track("/m/a/2.mp3", "In", "Second"),
            track("/m/b/1.mp3", "Out", "Third"),
            track("/m/b/2.mp3", "Out", "Fourth"),
        ]);
        let row_of = |album: &str| {
            (0..p.len() as u32)
                .find(|&row| p.albums.strings[p.album[row as usize] as usize] == album)
                .expect("row present")
        };
        let (kept, dropped) = (row_of("First"), row_of("Third"));
        let seed = seed_rows(&p, &[p.db_id[kept as usize]]);

        assert!(seed.keeps(kept));
        assert!(!seed.keeps(dropped));
        assert!(!seed.keeps(p.len() as u32 + 10));

        let head = |row: u32| Head::Album {
            album_artist: p.album_artist[row as usize],
            album: p.album[row as usize],
            row,
        };
        assert!(seed.keeps_head(head(kept)));
        assert!(!seed.keeps_head(head(dropped)));
        assert!(seed.keeps_head(Head::Artist {
            album_artist: p.album_artist[kept as usize],
            row: kept,
        }));
        assert!(!seed.keeps_head(Head::Artist {
            album_artist: p.album_artist[dropped as usize],
            row: dropped,
        }));
    }

    #[test]
    fn a_click_takes_a_row_a_toggle_or_a_range() {
        let (set, anchor) = click_selection(&HashSet::new(), None, 3, false, false);
        assert_eq!(set, HashSet::from([3]));
        assert_eq!(anchor, Some(3));

        let (set, anchor) = click_selection(&set, anchor, 5, false, true);
        assert_eq!(set, HashSet::from([3, 5]));
        assert_eq!(anchor, Some(5));
        let (off, _) = click_selection(&set, anchor, 5, false, true);
        assert_eq!(off, HashSet::from([3]));

        let (set, anchor) = click_selection(&set, Some(2), 4, true, false);
        assert_eq!(set, HashSet::from([2, 3, 4]));
        assert_eq!(anchor, Some(2));
        let (set, anchor) = click_selection(&set, anchor, 0, true, false);
        assert_eq!(set, HashSet::from([0, 1, 2]));
        assert_eq!(anchor, Some(2));

        let (set, anchor) = click_selection(&HashSet::new(), None, 7, true, false);
        assert_eq!(set, HashSet::from([7]));
        assert_eq!(anchor, Some(7));

        let (set, anchor) = click_selection(&HashSet::from([0, 1]), Some(5), 7, true, true);
        assert_eq!(set, HashSet::from([0, 1, 5, 6, 7]));
        assert_eq!(anchor, Some(5));
    }

    #[test]
    fn the_cursor_follows_a_toggle_off_to_a_lit_row() {
        let set = HashSet::from([1, 4, 9]);
        assert_eq!(nearest_selected(&set, 5), Some(4));
        assert_eq!(nearest_selected(&set, 7), Some(9));
        assert_eq!(nearest_selected(&HashSet::from([2, 4]), 3), Some(2));
        assert_eq!(nearest_selected(&HashSet::new(), 3), None);
    }

    #[test]
    fn an_empty_seed_keeps_nothing() {
        let p = projection(&[track("/m/a/1.mp3", "In", "First")]);
        let seed = seed_rows(&p, &[]);
        assert!(!seed.keeps(0));
        assert!(seed.artists.is_empty());
        assert!(seed.albums.is_empty());
    }
}
