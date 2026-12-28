use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::path::PathBuf;
use std::sync::Arc;

use gpui::{
    Action, App, ClickEvent, Context, DismissEvent, Div, Entity, EventEmitter, FocusHandle,
    Focusable, KeyDownEvent, MouseButton, MouseDownEvent, ScrollStrategy, SharedString,
    Subscription, UniformListScrollHandle, Window, div, prelude::*, px, relative, svg,
    uniform_list,
};
use gpui_component::input::{MoveDown, MovePageDown, MovePageUp, MoveUp};
use gpui_component::menu::ContextMenuExt;
use gpui_component::tooltip::Tooltip;
use rox_core::QUEUE_CAP;
use rox_core::fmt::fmt_ms;
use rox_library::cue::{Origin, TrackKey};
use rox_library::projection::{GenreHit, Projection, QUERY_FIELDS, QueryField};

use rox_core::settings::declared::{self, Shard};
use rox_core::settings::{SearchTrack, SearchWhole};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_api::group_head::{self, ArtSide, TileFace};
use rox_panel_api::library_wait::{self, Face, LibraryWait};
use rox_panel_api::openers;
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

const MAX_GENRE_HITS: usize = 4;
const MAX_ARTIST_HITS: usize = 6;
const MAX_ALBUM_HITS: usize = 8;

const PAGE_ROWS: isize = 10;

/// Whether a field has a chip in the row of hints. The file's own numbers and the rarer tags
/// complete as they're typed.
fn hinted(field: QueryField) -> bool {
    !field.measured()
        && !matches!(field, QueryField::FileName | QueryField::Lyrics)
        && field.extra().is_none()
}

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
    "lyrics",
];

#[derive(Clone, Copy)]
enum Head {
    /// A genre by its place in the projection's `genre_terms`.
    Genre {
        genre: u32,
        tracks: u32,
    },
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
    is_genre: bool,
    is_head: bool,
    is_station: bool,
}

impl Head {
    /// The track whose cover the row shows. A genre draws its own tile.
    fn row(&self) -> Option<u32> {
        match *self {
            Head::Genre { .. } => None,
            Head::Artist { row, .. } | Head::Album { row, .. } => Some(row),
        }
    }

    /// Its tracks, in the library's `order`.
    fn rows(&self, projection: &Projection, order: &[u32]) -> Vec<u32> {
        let among = |held: &dyn Fn(usize) -> bool| -> Vec<u32> {
            order
                .iter()
                .copied()
                .filter(|&row| held(row as usize))
                .collect()
        };

        match *self {
            Head::Genre { genre, .. } => {
                let name = &projection.genre_terms().strings[genre as usize];
                let tags = projection.tags_holding(name);

                among(&|i| tags[projection.genre[i] as usize])
            }

            Head::Artist { album_artist, .. } => {
                let artists = &projection.album_artists;

                among(&|i| {
                    artists
                        .held(&projection.album_artist[i])
                        .contains(&album_artist)
                })
            }

            Head::Album {
                album_artist,
                album,
                ..
            } => among(&|i| {
                projection.album_artist[i] == album_artist && projection.album[i] == album
            }),
        }
    }
}

/// The genres, artists and albums `query` finds, in the order of their rows. Enter takes the first
/// row, so a genre goes above the artists only when it's what was asked for.
fn found_heads(projection: &Projection, query: &str) -> Vec<Head> {
    let (leading, others): (Vec<GenreHit>, Vec<GenreHit>) = projection
        .search_genres(query)
        .into_iter()
        .take(MAX_GENRE_HITS)
        .partition(|hit| hit.leads);
    let genre = |hit: GenreHit| Head::Genre {
        genre: hit.genre,
        tracks: hit.tracks,
    };

    let artists = projection
        .search_artists(query)
        .into_iter()
        .take(MAX_ARTIST_HITS)
        .map(|hit| Head::Artist {
            album_artist: hit.album_artist,
            row: hit.row,
        });
    let albums = projection
        .search_albums(query)
        .into_iter()
        .take(MAX_ALBUM_HITS)
        .map(|hit| Head::Album {
            album_artist: hit.album_artist,
            album: hit.album,
            row: hit.row,
        });

    leading
        .into_iter()
        .map(genre)
        .chain(artists)
        .chain(albums)
        .chain(others.into_iter().map(genre))
        .collect()
}

/// Whether a window has room for the modal with a page in it.
/// By track id, so a library update doesn't deal the list again.
fn shuffled(order: &[u32], ids: &[i64], shuffle: &RandomState) -> Vec<u32> {
    let mut rows = order.to_vec();
    rows.sort_by_cached_key(|&row| shuffle.hash_one(ids[row as usize]));
    rows
}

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

/// The genre's own colors and pattern, in a cover's place.
fn genre_cell(name: &str) -> Div {
    let side = palette::scaled_px(track_columns::ROW_HEIGHT_STOCK - 6.);
    div()
        .flex_none()
        .relative()
        .size(side)
        .child(group_head::genre_tile(
            TileFace::Gradient,
            &[],
            name,
            side,
            3.,
            px(0.),
            ArtSide::Left,
            px(0.),
        ))
}

struct Page {
    view: Entity<AlbumPage>,
    _events: Subscription,
}

pub struct QuickPlay {
    state: AppState,
    search: Entity<SearchBox>,
    query: String,
    /// Orders the tracks shown for an empty search, the same way until the search is reopened.
    shuffle: RandomState,
    heads: Vec<Head>,
    hits: Arc<Vec<u32>>,
    cursor: usize,
    menu_row: Option<usize>,
    cover_paths: HashMap<i64, Option<PathBuf>>,
    scroll: UniformListScrollHandle,
    error: Option<SharedString>,
    show_config: bool,
    show_syntax: bool,
    /// The album or artist drawn in place of the results.
    page: Option<Page>,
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
            shuffle: RandomState::new(),
            heads: Vec::new(),
            hits: Arc::new(Vec::new()),
            cursor: 0,
            menu_row: None,
            cover_paths: HashMap::new(),
            scroll: UniformListScrollHandle::new(),
            error: None,
            show_config: false,
            show_syntax: false,
            page: None,
            wait,
            _input_events,
            _library_changed,
            _thumbs_changed,
        };
        this.attach_suggestions(cx);
        this.refresh(cx);
        this
    }

    fn attach_suggestions(&self, cx: &mut Context<Self>) {
        let provider = suggest::query_provider(&self.state.library, cx);
        self.search
            .update(cx, |search, cx| search.set_completions(provider, cx));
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
        let (heads, hits) = {
            let library = self.state.library.read(cx);
            match library.projection() {
                Some(projection) => {
                    if !self.query.is_empty() {
                        let heads = found_heads(projection, &self.query);

                        (heads, Arc::new(projection.search_all(&self.query)))
                    } else {
                        let rows = shuffled(&library.order(), &projection.db_id, &self.shuffle);
                        (Vec::new(), Arc::new(rows))
                    }
                }
                None => (Vec::new(), Arc::new(Vec::new())),
            }
        };
        self.heads = heads;
        self.hits = hits;
        self.cover_paths.clear();
        self.cursor = 0;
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
                let query = search.read(cx).query().to_string();

                // Backspace in an empty box is a change event too.
                if query == self.query && self.page.is_none() {
                    return;
                }

                self.query = query;
                if let Some(command) = self.query.strip_prefix('>') {
                    crate::workspace::open_command_palette(command.to_string(), window, cx);
                    return;
                }
                self.page = None;
                self.refresh(cx);
            }

            SearchEvent::Submitted => {
                if self.page.is_none() && self.len() > 0 {
                    self.activate(self.cursor, window, cx);
                }
            }
            SearchEvent::Dismissed => cx.emit(DismissEvent),
            SearchEvent::FocusChanged => {}
        }
    }

    fn move_cursor(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.page.is_some() {
            return;
        }

        let len = self.len();
        if len == 0 {
            return;
        }
        let ix = (self.cursor as isize + delta).clamp(0, len as isize - 1) as usize;
        if ix == self.cursor {
            return;
        }
        self.cursor = ix;
        self.scroll.scroll_to_item(ix, ScrollStrategy::Top);
        cx.notify();
    }

    /// Puts the cursor on the row a menu opens for.
    fn point_at(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.menu_row = Some(ix);
        self.cursor = ix;
        window.focus(&self.search.read(cx).focus_handle(cx));
        cx.notify();
    }

    /// What playing the row takes: from an artist's, album's or genre's tracks, or from a track on.
    fn play_ids(&self, ix: usize, cx: &App) -> Vec<i64> {
        match (self.head_rows(ix, cx), self.heads.get(ix)) {
            (Some(rows), Some(Head::Genre { .. })) => panel::genre_ids(&self.state, &rows, cx),
            (Some(rows), _) => panel::whole_ids(&self.state, &rows, cx),
            (None, _) => self.hit_ids(ix, QUEUE_CAP, cx),
        }
    }

    /// The row alone: an artist's, album's or genre's tracks, or the one track.
    fn row_ids(&self, ix: usize, cx: &App) -> Vec<i64> {
        let Some(rows) = self.head_rows(ix, cx) else {
            return self.hit_ids(ix, 1, cx);
        };
        let Some(projection) = self.state.library.read(cx).projection() else {
            return Vec::new();
        };

        rows.iter()
            .take(QUEUE_CAP)
            .map(|&row| projection.db_id[row as usize])
            .collect()
    }

    /// All the tracks of the genre, artist or album at `ix`, None for a track.
    fn head_rows(&self, ix: usize, cx: &App) -> Option<Vec<u32>> {
        let library = self.state.library.read(cx);
        let projection = library.projection()?;

        Some(self.heads.get(ix)?.rows(projection, &library.order()))
    }

    /// Up to `count` found tracks from the one at `ix` on.
    fn hit_ids(&self, ix: usize, count: usize, cx: &App) -> Vec<i64> {
        let Some(projection) = self.state.library.read(cx).projection() else {
            return Vec::new();
        };
        let Some(hits) = ix
            .checked_sub(self.heads.len())
            .and_then(|at| self.hits.get(at..))
        else {
            return Vec::new();
        };

        hits.iter()
            .take(count)
            .map(|&row| projection.db_id[row as usize])
            .collect()
    }

    /// The name of the genre, artist or album at `ix`, None for a track.
    fn head_name(&self, ix: usize, cx: &App) -> Option<String> {
        let library = self.state.library.read(cx);
        let projection = library.projection()?;
        let name = match *self.heads.get(ix)? {
            Head::Genre { genre, .. } => &projection.genre_terms().strings[genre as usize],

            Head::Artist { album_artist, .. } => {
                &projection.album_artists.strings[album_artist as usize]
            }

            Head::Album { album, .. } => &projection.albums.strings[album as usize],
        };

        Some(name.clone())
    }

    /// Plays all of `ids` by the `name` of the genre, artist or album they are, or as a selection.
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
        let view = cx.new(|cx| AlbumPage::new(state, subject, true, window, cx));
        let _events = cx.subscribe_in(&view, window, |this, _, event, window, cx| match event {
            PageEvent::Left => this.leave_page(window, cx),
            PageEvent::Picked => this.picked(cx),
            PageEvent::Taken => cx.emit(DismissEvent),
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
            Head::Genre { genre, .. } => {
                Subject::Genre(projection.genre_terms().strings[genre as usize].clone())
            }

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
        if !declared::SEARCH_KEEP_OPEN.now() {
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

    fn enqueue(&self, ix: usize, next: bool, cx: &mut Context<Self>) {
        let ids = self.row_ids(ix, cx);

        panel::queue_tracks(&self.state, &ids, next, cx);
    }

    fn row_button(
        &self,
        ix: usize,
        name: &'static str,
        icon: &'static str,
        tip: SharedString,
        act: fn(&mut Self, usize, &mut Window, &mut Context<Self>),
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
            .on_click(
                cx.listener(move |this, _: &ClickEvent, window, cx| act(this, ix, window, cx)),
            )
            .child(
                svg()
                    .path(icon)
                    .size(px(14.))
                    .text_color(palette::text_muted()),
            )
    }

    fn hit_rows(&mut self, range: std::ops::Range<usize>, cx: &mut Context<Self>) -> Vec<Div> {
        let show_cover = declared::SEARCH_COVER.now();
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
                            Head::Genre { genre, tracks } => (
                                projection.genre_terms().strings[genre as usize].clone(),
                                String::new(),
                                rox_i18n::t!("quick-play-tag-genre").to_string(),
                                rox_i18n::t!("status-count-tracks", count = tracks as u64),
                            ),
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
                            path: head.row().and_then(&mut cover_path),
                            is_genre: matches!(head, Head::Genre { .. }),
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
                        is_genre: false,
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
                    is_genre,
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
                    .when(self.cursor == ix, |d| {
                        d.bg(palette::alpha(palette::accent(), 0x26))
                    })
                    .hover(|d| d.bg(palette::bg_control_hover_opaque()))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                            this.activate(ix, window, cx)
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                            this.point_at(ix, window, cx)
                        }),
                    )
                    .when(is_station, |d| d.child(station_cell()))
                    .when(show_cover && is_genre, |d| d.child(genre_cell(&title)))
                    .when(show_cover && !is_station && !is_genre, |d| {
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
                            // The row acts on a press.
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            // A click opens the page unless the settings have it play.
                            .when(
                                is_genre && declared::SEARCH_WHOLE.now() == SearchWhole::Play,
                                |d| {
                                    d.child(self.row_button(
                                        ix,
                                        "quick-play-show",
                                        icons::TAG,
                                        rox_i18n::t!("panel-show-genre"),
                                        Self::show,
                                        cx,
                                    ))
                                },
                            )
                            .child(self.row_button(
                                ix,
                                "quick-play-play",
                                icons::PLAY,
                                rox_i18n::t!("library-play"),
                                |this, ix, _, cx| this.play(ix, cx),
                                cx,
                            ))
                            .child(self.row_button(
                                ix,
                                "quick-play-queue",
                                icons::LIST_MUSIC,
                                rox_i18n::t!("panel-add-to-queue"),
                                |this, ix, _, cx| this.enqueue(ix, false, cx),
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
                    .filter(|(_, field)| hinted(*field))
                    .map(|(name, _)| self.hint_chip(SharedString::from(format!("{name}:")), cx)),
            )
            .child(self.hint_chip("has:lyrics ".into(), cx))
            .children(
                ABSENCE_FIELDS
                    .iter()
                    .map(|name| self.hint_chip(SharedString::from(format!("-{name} ")), cx)),
            )
    }

    /// Takes the query to Power Search, where more can be done with everything it finds.
    fn power_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .id("quick-play-power")
            .flex_none()
            .p(tokens::SPACE_XS)
            .rounded(tokens::RADIUS)
            .cursor_pointer()
            .hover(|d| d.bg(palette::bg_control()))
            .tooltip(|window, cx| Tooltip::new(rox_i18n::t!("power-search-open")).build(window, cx))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                openers::power_search(this.state.clone(), &this.query, cx);
                cx.emit(DismissEvent);
            }))
            .child(
                svg()
                    .path(icons::EXTERNAL_LINK)
                    .size(px(16.))
                    .text_color(palette::text_muted()),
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
            .child(panel::setting_row(
                rox_i18n::t!(declared::SEARCH_KEEP_OPEN.label),
                None,
                panel::toggle(
                    declared::SEARCH_KEEP_OPEN.now(),
                    |_: &mut Self, on, cx| declared::SEARCH_KEEP_OPEN.set(on, cx),
                    cx,
                ),
            ))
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
                    .child(display_toggle(icons::CONTRAST, &declared::SEARCH_DIM, cx)),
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

        row.p(tokens::SPACE_SM).child(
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
                .child(self.power_button(cx))
                .child(self.config_button(cx)),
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
        let list_h = px(self.row_h() * shown_rows as f32);
        let this = cx.entity().downgrade();
        let list = if face == Face::Wait {
            div()
                .h(relative(1.))
                .flex()
                .child(library_wait::wait(&self.wait))
                .into_any_element()
        } else if face != Face::Rows {
            div()
                .h(relative(1.))
                .flex()
                .items_center()
                .justify_center()
                .text_color(palette::text_muted())
                .child(match face {
                    Face::NoMatches => rox_i18n::t!("picker-no-matches"),
                    Face::Unopened => rox_i18n::t!("library-unopened-title"),
                    _ => rox_i18n::t!("quick-play-library-empty"),
                })
                .into_any_element()
        } else {
            uniform_list("quick-play-hits", len, move |range, _, cx| {
                this.upgrade()
                    .map(|this| this.update(cx, |this, cx| this.hit_rows(range, cx)))
                    .unwrap_or_default()
            })
            .track_scroll(self.scroll.clone())
            .h(relative(1.))
            .w_full()
            .into_any_element()
        };

        let list = {
            let weak = cx.entity().downgrade();
            div()
                .min_h_0()
                .h(list_h)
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
                    let ids = view.row_ids(ix, cx);
                    let label = match view.heads.get(ix) {
                        Some(Head::Genre { .. }) => rox_i18n::t!("library-play"),
                        Some(Head::Album { .. }) => rox_i18n::t!("library-play-album"),
                        Some(Head::Artist { .. }) => rox_i18n::t!("library-play-group"),
                        None => rox_i18n::t!("library-play"),
                    };
                    let state = view.state.clone();
                    let play = this.downgrade();
                    let extras = panel::Extras {
                        genre: matches!(view.heads.get(ix), Some(Head::Genre { .. }))
                            .then(|| view.head_name(ix, cx))
                            .flatten(),
                        pages: true,
                        ..panel::Extras::default()
                    };
                    let on_play = move |_: &mut Window, cx: &mut App| {
                        play.update(cx, |this, cx| this.play(ix, cx)).ok();
                    };
                    panel::track_actions_with(menu, state, ids, label, extras, window, cx, on_play)
                })
                .into_any_element()
        };

        let terms = declared::SEARCH_TERMS.now();
        let body = match &self.page {
            Some(page) => div()
                .min_h_0()
                .bg(palette::bg_elevated_opaque())
                .flex()
                .flex_col()
                .max_h({
                    let room = frame_size(window).height * PAGE_SHARE;
                    palette::scaled_px(PAGE_H).min(room.max(px(PAGE_MIN.1)))
                })
                .child(page.view.clone())
                .into_any_element(),

            None => list,
        };

        div()
            .w(modal_width(window))
            .max_h(frame_size(window).height - modal_top(window) - px(MODAL_GAP))
            .flex()
            .flex_col()
            .bg(palette::bg_menu_opaque())
            .rounded(tokens::RADIUS)
            .border_1()
            .border_color(palette::border_light())
            .shadow_md()
            .occlude()
            .key_context("SearchInput")
            // The single-line input swallows up, down and the page keys, so the list goes first.
            .capture_action(cx.listener(|this, _: &MoveUp, window, cx| {
                if !this.menu_action(Box::new(MoveUp), window, cx) {
                    this.move_cursor(-1, cx);
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, window, cx| {
                if !this.menu_action(Box::new(MoveDown), window, cx) {
                    this.move_cursor(1, cx);
                }
            }))
            .capture_action(
                cx.listener(|this, _: &MovePageUp, _, cx| this.move_cursor(-PAGE_ROWS, cx)),
            )
            .capture_action(
                cx.listener(|this, _: &MovePageDown, _, cx| this.move_cursor(PAGE_ROWS, cx)),
            )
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
    use rox_library::rusqlite::Connection;
    use rox_library::{TrackRow, store};

    use super::*;

    fn library() -> Projection {
        let rows: Vec<TrackRow> = [
            ("Metallica", "Metal Militia", "Metal"),
            ("Iron Maiden", "Killers", "Heavy Metal"),
            ("Iron Maiden", "Killers", "Heavy Metal"),
        ]
        .iter()
        .enumerate()
        .map(|(ix, (artist, album, genre))| TrackRow {
            path: format!("/m/{ix}.mp3"),
            album_artist: (*artist).into(),
            album: (*album).into(),
            genre: (*genre).into(),
            ..Default::default()
        })
        .collect();
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(&mut conn, &rows).unwrap();

        Projection::load_serial(&conn, false).unwrap()
    }

    fn names(query: &str) -> Vec<String> {
        let p = library();

        found_heads(&p, query)
            .iter()
            .map(|head| match *head {
                Head::Genre { genre, .. } => {
                    format!("genre {}", p.genre_terms().strings[genre as usize])
                }
                Head::Artist { album_artist, .. } => {
                    format!("artist {}", p.album_artists.strings[album_artist as usize])
                }
                Head::Album { album, .. } => format!("album {}", p.albums.strings[album as usize]),
            })
            .collect()
    }

    #[test]
    fn an_empty_search_keeps_its_order_when_the_library_changes() {
        let shuffle = RandomState::new();
        let ids: Vec<i64> = (0..200).collect();
        let rows: Vec<u32> = (0..200).collect();
        let first = shuffled(&rows, &ids, &shuffle);

        // The same tracks at other rows, as after a reload.
        let moved: Vec<i64> = ids.iter().rev().copied().collect();
        let again = shuffled(&rows, &moved, &shuffle);

        let named = |rows: &[u32], ids: &[i64]| -> Vec<i64> {
            rows.iter().map(|&row| ids[row as usize]).collect()
        };
        assert_eq!(named(&first, &ids), named(&again, &moved));
        assert_ne!(first, rows);
    }

    #[test]
    fn only_the_genre_asked_for_goes_above_the_artists() {
        assert_eq!(
            names("metal"),
            [
                "genre Metal",
                "artist Metallica",
                "album Metal Militia",
                "genre Heavy Metal"
            ]
        );

        let half = names("meta");
        assert_eq!(half[..2], ["artist Metallica", "album Metal Militia"]);
        assert_eq!(half[2..], ["genre Heavy Metal", "genre Metal"]);

        assert_eq!(names("genre:meta"), ["genre Heavy Metal", "genre Metal"]);
    }
}
