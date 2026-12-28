//! The page that shows one album, artist or genre without playing it. A search shows it in place of
//! its results, and Back on the first page returns to them.
//!
//! A page holds what the grids' tiles hold: an album is cut by album artist and title, an artist
//! by album artist, or by the tracks' own artist for a name no album is filed under. A genre is
//! too big to list, so its page narrows it down by years and artists.

mod genre;
mod genre_view;

use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;

use crate::quick_play;
use crate::workspace::workspace_playing;
use gpui::{
    AnyElement, App, ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle, Focusable,
    FontWeight, KeyDownEvent, MouseButton, MouseDownEvent, NavigationDirection, ObjectFit, Pixels,
    ScrollStrategy, SharedString, Subscription, UniformListScrollHandle, Window, div, img,
    prelude::*, px, svg, uniform_list,
};
use gpui_component::menu::{ContextMenuExt as _, PopupMenu};
use gpui_component::scroll::Scrollbar;
use rox_panel_api::query::shared_query;

use rox_core::QUEUE_CAP;
use rox_core::fmt::fmt_ms;
use rox_core::settings::{SearchTrack, declared};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_library::cue::TrackKey;
use rox_library::order::pack_date;
use rox_library::projection::{Projection, SymTable};
use rox_library::text_tags::paired;
use rox_panel_api::group_head::fmt_total;
use rox_panel_api::library_wait::{self, Face, LibraryWait};
use rox_panel_api::panel::{self, AppState};
use rox_panel_api::pin::Pin;
use rox_panel_api::track_ui::track_columns;
use rox_panel_kit::ui;
use rox_services::catalog::{Library, LibraryEvent, read_failed};
use rox_services::thumbs::Thumb;

use genre::{Genre, Narrow, Whole};
use genre_view::GenreView;

/// The header's cover and portrait, larger from `WIDE` on.
const COVER: (Pixels, Pixels) = (px(168.), px(208.));
const PORTRAIT: (Pixels, Pixels) = (px(120.), px(152.));
const WIDE: Pixels = px(720.);
/// The track number's column.
const NUMBER_W: f32 = 24.;
const HEADER_GAP: Pixels = px(16.);

const TILE_MIN: f32 = 140.;
const TILE_GAP: f32 = 12.;
const TILE_CAPTION: f32 = 44.;

/// The list's side padding, with room for the scrollbar.
const WALL_PAD: f32 = 16.;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Subject {
    /// An album by its album artist, empty for an album with none, and its title.
    Album { artist: String, title: String },
    /// An artist by name.
    Artist(String),
    /// A genre by name.
    Genre(String),
}

impl Subject {
    fn pin(&self) -> Option<Pin> {
        match self.clone() {
            Subject::Album { artist, title } => Some(Pin::Album { artist, title }),
            Subject::Artist(name) => Some(Pin::Artist(name)),
            Subject::Genre(_) => None,
        }
    }

    fn name(&self) -> &str {
        match self {
            Subject::Album { title, .. } => title,
            Subject::Artist(name) | Subject::Genre(name) => name,
        }
    }

    fn rows(&self, library: &Library) -> Vec<u32> {
        match self {
            Subject::Album { artist, title } => library.album_rows(artist, title),
            Subject::Artist(name) => library.artist_rows(name),
            Subject::Genre(name) => library.genre_rows(name),
        }
    }

    /// The genre the library has by this name in another casing: tags from outside the library
    /// come in their own.
    fn cased(&self, projection: &Projection) -> Option<Subject> {
        match self {
            Subject::Genre(name) => projection
                .genre_in_any_case(name)
                .map(|name| Subject::Genre(name.to_string())),
            _ => None,
        }
    }

    /// Where the tracks `ids` went when nothing goes by this name any more, after an edit of
    /// their tags.
    fn followed(&self, library: &Library, ids: &[i64]) -> Option<Subject> {
        let kept: Vec<i64> = ids
            .iter()
            .copied()
            .filter(|&id| library.in_library(id))
            .collect();

        match self {
            Subject::Album { .. } => library
                .shared_album(&kept)
                .map(|(artist, title)| Subject::Album { artist, title }),

            // Several shared names leave open which of them it became.
            Subject::Artist(_) => match library.shared_artists(&kept).as_mut_slice() {
                [name] => Some(Subject::Artist(std::mem::take(name))),
                _ => None,
            },

            Subject::Genre(_) => match library.shared_genres(&kept).as_mut_slice() {
                [name] => Some(Subject::Genre(std::mem::take(name))),
                _ => None,
            },
        }
    }
}

/// Shows the album or artist `pin`: a tag in the workspace's filter where a Query box filters it,
/// its page in Search elsewhere. The search window turns to the page itself, and a window without
/// a workspace brings up the one its music plays in.
pub(crate) fn show(state: AppState, pin: Pin, window: &mut Window, cx: &mut App) {
    let subject = match pin.clone() {
        Pin::Album { artist, title } => Subject::Album { artist, title },
        Pin::Artist(name) => Subject::Artist(name),
        Pin::Playlist(_) => return,
    };

    open(state, subject, Some(pin), window, cx);
}

/// Shows the genre `name` on its page in Search, also where a Query box filters the workspace:
/// the genre's tag there says nothing its page does.
pub(crate) fn show_genre(state: AppState, name: String, window: &mut Window, cx: &mut App) {
    open(state, Subject::Genre(name), None, window, cx);
}

/// Opens the page of `subject`, or toggles the tag `pin` instead where that filters.
fn open(state: AppState, subject: Subject, pin: Option<Pin>, window: &mut Window, cx: &mut App) {
    let asked = window.window_handle();

    // The menu that asked can belong to the view that's about to change, and neither a view nor
    // a window can be updated from inside its own click.
    cx.defer(move |cx| {
        if crate::search_window::show_page(asked, &subject, cx) {
            return;
        }

        let Some((handle, workspace)) = workspace_playing(asked, &state, cx) else {
            crate::search_window::open_page(state, subject, cx);
            return;
        };
        let searching = workspace.read(cx).quick_play_open();
        let filter = pin.filter(|_| !searching && shared_query::filters(&state.query, cx));
        if let Some(pin) = &filter {
            shared_query::toggle_pin(&state, pin, cx);
        }

        handle
            .update(cx, |_, window, cx| {
                if handle != asked {
                    window.activate_window();
                }
                if filter.is_none() {
                    workspace.update(cx, |ws, cx| ws.show_quick_play_page(subject, window, cx));
                }
            })
            .ok();
    });
}

// ── What a page holds ──

#[derive(Clone, Debug, Default, PartialEq)]
struct Name {
    text: String,
    reading: String,
}

impl Name {
    fn of(text: &str, reading: &str) -> Self {
        Name {
            text: text.to_string(),
            reading: reading.to_string(),
        }
    }

    fn shown(&self) -> impl IntoElement + use<> {
        panel::named(
            &self.text,
            &self.reading,
            rox_core::settings::show_readings(),
        )
    }
}

/// A line of an album's list.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Line {
    Disc(u16),
    /// A track by its place among the page's rows.
    Track(usize),
}

/// One album on an artist's page.
#[derive(Clone, Debug, PartialEq)]
struct Tile {
    artist: String,
    title: Name,
    year: u16,
    /// The album's stretch of the page's rows.
    rows: Range<usize>,
}

#[derive(Debug, PartialEq)]
enum Body {
    Album {
        artist: Name,
        title: Name,
        year: u16,
        lines: Vec<Line>,
        /// Whether a track is by someone other than `artist`, which the list then says.
        mixed: bool,
    },
    Artist {
        name: Name,
        tiles: Vec<Tile>,
    },
    Genre(Genre),
}

impl Body {
    /// The albums of the wall, none for an album's own page.
    fn tiles(&self) -> &[Tile] {
        match self {
            Body::Album { .. } => &[],
            Body::Artist { tiles, .. } => tiles,
            Body::Genre(genre) => &genre.tiles,
        }
    }
}

#[derive(Debug, PartialEq)]
struct Page {
    /// The tracks in the order the page lists and plays them.
    rows: Vec<u32>,
    total_ms: u64,
    body: Body,
}

impl Page {
    /// `None` for no rows. `rows` come in canonical order, as the cuts have them. `narrow` is for
    /// a genre.
    fn of(
        projection: &Projection,
        subject: &Subject,
        narrow: &Narrow,
        rows: Vec<u32>,
    ) -> Option<Page> {
        let first = projection.resolve(*rows.first()?);

        let (rows, body) = match subject {
            Subject::Album { .. } => {
                let artist = match first.album_artist {
                    "" => Name::of(first.artist, first.artist_sort),
                    name => Name::of(name, first.album_artist_sort),
                };
                let mixed = rows
                    .iter()
                    .any(|&row| projection.resolve(row).artist != artist.text);
                let body = Body::Album {
                    artist,
                    title: Name::of(first.album, first.album_sort),
                    year: year_of(projection, &rows),
                    lines: lines(projection, &rows),
                    mixed,
                };

                (rows, body)
            }

            Subject::Artist(name) => {
                let same = |shown: &str| {
                    shown == name
                        || (projection.fold && shown.to_lowercase() == name.to_lowercase())
                };
                let row = rows[0] as usize;
                let held = |table: &SymTable, sym: u32| {
                    let mut names = table.held(&sym).iter().map(|&name| name as usize);
                    names
                        .find(|&name| same(&table.strings[name]))
                        .map(|name| Name::of(&table.strings[name], table.sort_name(name)))
                };
                let name = held(&projection.album_artists, projection.album_artist[row])
                    .or_else(|| held(&projection.artists, projection.artist[row]))
                    .unwrap_or_else(|| Name::of(first.artist, first.artist_sort));
                let (rows, tiles) = tiles(projection, &rows);

                (rows, Body::Artist { name, tiles })
            }

            Subject::Genre(name) => {
                let name = projection.genre_named(name)?;
                let whole = Whole::of(projection, name, &rows);

                return Some(Page::genre(projection, Rc::new(whole), narrow.clone()));
            }
        };

        Some(Page::with(projection, rows, body))
    }

    fn genre(projection: &Projection, whole: Rc<Whole>, narrow: Narrow) -> Page {
        let (rows, genre) = Genre::of(projection, whole, narrow);

        Page::with(projection, rows, Body::Genre(genre))
    }

    fn with(projection: &Projection, rows: Vec<u32>, body: Body) -> Page {
        let total_ms = rows
            .iter()
            .map(|&row| u64::from(projection.duration_ms[row as usize]))
            .sum();

        Page {
            rows,
            total_ms,
            body,
        }
    }

    /// The page's subject as the library spells it.
    fn subject(&self, projection: &Projection) -> Option<Subject> {
        Some(match &self.body {
            Body::Album { title, .. } => Subject::Album {
                artist: projection
                    .resolve(*self.rows.first()?)
                    .album_artist
                    .to_string(),
                title: title.text.clone(),
            },

            Body::Artist { name, .. } => Subject::Artist(name.text.clone()),

            Body::Genre(genre) => Subject::Genre(genre.name().to_string()),
        })
    }

    /// The track whose art stands for the page: the first on an album, which an artist's loose
    /// tracks may not have.
    fn art_row(&self, projection: &Projection) -> Option<u32> {
        self.rows
            .iter()
            .copied()
            .find(|&row| !projection.resolve(row).album.is_empty())
            .or_else(|| self.rows.first().copied())
            .filter(|&row| projection.resolve(row).wears_art(self.rows.len()))
    }

    /// How many lines the cursor can stand on.
    fn len(&self) -> usize {
        match &self.body {
            Body::Album { lines, .. } => lines.len(),
            body => body.tiles().len(),
        }
    }
}

fn ids_of(projection: &Projection, rows: &[u32]) -> Vec<i64> {
    rows.iter()
        .map(|&row| projection.db_id[row as usize])
        .collect()
}

/// The first year a track of the album has.
fn year_of(projection: &Projection, rows: &[u32]) -> u16 {
    rows.iter()
        .map(|&row| projection.year[row as usize])
        .find(|&year| year > 0)
        .unwrap_or(0)
}

/// An album's tracks, with a heading over each numbered disc when it has several.
fn lines(projection: &Projection, rows: &[u32]) -> Vec<Line> {
    let disc = |row: u32| projection.disc_no[row as usize];
    let several = rows.iter().any(|&row| disc(row) != disc(rows[0]));

    let mut lines = Vec::with_capacity(rows.len());
    let mut last = 0;
    for (ix, &row) in rows.iter().enumerate() {
        if several && disc(row) != last {
            last = disc(row);
            lines.push(Line::Disc(last));
        }
        lines.push(Line::Track(ix));
    }

    lines
}

/// An artist's albums, the newest first, those with no date after them and the tracks on no
/// album last. The rows come back in that order.
fn tiles(projection: &Projection, rows: &[u32]) -> (Vec<u32>, Vec<Tile>) {
    let released = |run: &[u32]| {
        run.iter()
            .map(|&row| row as usize)
            .filter(|&row| projection.year[row] > 0)
            .map(|row| {
                pack_date(
                    projection.year[row],
                    projection.month[row],
                    projection.day[row],
                )
            })
            .min()
    };

    let mut runs: Vec<&[u32]> = rows
        .chunk_by(|&a, &b| album_of(projection, a) == album_of(projection, b))
        .collect();
    runs.sort_by_cached_key(|run| {
        let loose = projection.resolve(run[0]).album.is_empty();
        (loose, std::cmp::Reverse(released(run)))
    });

    laid(projection, runs)
}

/// The symbols that tell an album from another.
fn album_of(projection: &Projection, row: u32) -> (u32, u32) {
    (
        projection.album_artist[row as usize],
        projection.album[row as usize],
    )
}

/// The rows of `runs` one after another, and a tile for each.
fn laid(projection: &Projection, runs: Vec<&[u32]>) -> (Vec<u32>, Vec<Tile>) {
    let mut laid = Vec::with_capacity(runs.iter().map(|run| run.len()).sum());
    let tiles = runs
        .into_iter()
        .map(|run| {
            let first = projection.resolve(run[0]);
            let start = laid.len();
            laid.extend_from_slice(run);

            Tile {
                artist: first.album_artist.to_string(),
                title: Name::of(first.album, first.album_sort),
                year: year_of(projection, run),
                rows: start..laid.len(),
            }
        })
        .collect();

    (laid, tiles)
}

/// The stretch of `len` tracks a play from `at` queues, and where `at` is in it.
fn play_window(len: usize, at: usize) -> (Range<usize>, usize) {
    let start = if at < QUEUE_CAP { 0 } else { at };

    (start..len.min(start + QUEUE_CAP), at - start)
}

/// How many tiles go side by side in `width`, and each one's side.
fn wall(width: f32) -> (usize, f32) {
    let lanes = (((width + TILE_GAP) / (TILE_MIN + TILE_GAP)) as usize).max(1);
    let side = (width - TILE_GAP * (lanes - 1) as f32) / lanes as f32;

    (lanes, side.max(1.).floor())
}

/// A row of the wall: its covers, their captions and the gap above.
fn tile_height(side: f32) -> Pixels {
    px(side) + palette::scaled_px(TILE_CAPTION) + px(TILE_GAP)
}

/// Where an arrow key takes the cursor on a wall of `len` tiles.
fn wall_nav(key: &str, cursor: Option<usize>, len: usize, lanes: usize) -> Option<usize> {
    let last = len.checked_sub(1)?;
    let Some(at) = cursor else {
        return matches!(
            key,
            "left" | "right" | "up" | "down" | "home" | "end" | "pageup" | "pagedown"
        )
        .then_some(0);
    };

    Some(match key {
        "left" => at.saturating_sub(1),
        "right" => (at + 1).min(last),
        "up" => at.checked_sub(lanes).unwrap_or(at),
        "down" if at + lanes <= last => at + lanes,
        // The last row can be short of a tile under this one.
        "down" if at / lanes < last / lanes => last,
        "down" => at,
        "pageup" | "home" => 0,
        "pagedown" | "end" => last,
        _ => return None,
    })
}

// ── The page ──

pub(crate) enum PageEvent {
    /// Back from the first page.
    Left,
    /// Something on the page was played or queued by a click on it.
    Picked,
    /// The page's tracks went to Power Search.
    Taken,
}

/// A page Back returns to, as it was left.
struct Left {
    subject: Subject,
    cursor: Option<usize>,
    narrow: Narrow,
    view: GenreView,
}

pub(crate) struct AlbumPage {
    state: AppState,
    /// In the modal over the main window.
    modal: bool,
    subject: Subject,
    /// `None` when the library has nothing by the subject's name.
    page: Option<Page>,
    /// The tracks the page last held, to find it again when their tags change its name.
    held: Vec<i64>,
    trail: Vec<Left>,
    /// What a genre's page is narrowed down to.
    narrow: Narrow,
    genre: GenreView,
    cursor: Option<usize>,
    lanes: usize,
    /// The path a cover is stored under, by track.
    art: HashMap<i64, Option<PathBuf>>,
    playing_key: Option<TrackKey>,
    playing: Option<i64>,
    error: Option<SharedString>,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
    wait: Entity<LibraryWait>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PageEvent> for AlbumPage {}

impl Focusable for AlbumPage {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl AlbumPage {
    pub(crate) fn new(
        state: AppState,
        subject: Subject,
        modal: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let _subscriptions = vec![
            cx.subscribe(&state.library, |this, _, event: &LibraryEvent, cx| {
                if matches!(event, LibraryEvent::Updated) {
                    this.reload(cx);
                }
            }),
            cx.observe(&state.player, |this, _, cx| this.sync_playing(cx)),
            cx.observe(&state.thumbs, |_, _, cx| cx.notify()),
            cx.observe(&state.portraits, |_, _, cx| cx.notify()),
            cx.observe(&state.now_art, |_, _, cx| cx.notify()),
        ];

        let wait = cx.new(|_| LibraryWait::new(state.library.clone()));
        let focus = cx.focus_handle().tab_stop(true);
        window.focus(&focus);

        let mut this = AlbumPage {
            state,
            modal,
            subject,
            page: None,
            held: Vec::new(),
            trail: Vec::new(),
            narrow: Narrow::default(),
            genre: GenreView::default(),
            cursor: None,
            lanes: 1,
            art: HashMap::new(),
            playing_key: None,
            playing: None,
            error: None,
            scroll: UniformListScrollHandle::new(),
            focus,
            wait,
            _subscriptions,
        };
        this.load(cx);
        this.sync_playing(cx);
        this
    }

    // ── Pages ──

    pub(crate) fn go(&mut self, subject: Subject, window: &mut Window, cx: &mut Context<Self>) {
        if subject == self.subject {
            return;
        }

        let left = std::mem::replace(&mut self.subject, subject);
        self.trail.push(Left {
            subject: left,
            cursor: self.cursor,
            narrow: std::mem::take(&mut self.narrow),
            view: std::mem::take(&mut self.genre),
        });
        self.turn(None, window, cx);
    }

    /// What Back returns to: the page before this one, or the search it opened over.
    pub(crate) fn back_label(&self) -> SharedString {
        match self.trail.last() {
            Some(left) if !left.subject.name().is_empty() => left.subject.name().to_string().into(),
            Some(_) => rox_i18n::t!("album-page-no-album"),
            None if self.modal => rox_i18n::t!("menu-quick-play"),
            None => rox_i18n::t!("menu-power-search"),
        }
    }

    /// The page's own width.
    fn room(&self, window: &Window) -> Pixels {
        match self.modal {
            true => quick_play::modal_inner_width(window),
            false => window.viewport_size().width,
        }
    }

    pub(crate) fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(left) = self.trail.pop() else {
            cx.emit(PageEvent::Left);
            return;
        };

        self.subject = left.subject;
        self.narrow = left.narrow;
        self.genre = left.view;
        self.turn(left.cursor, window, cx);
    }

    fn turn(&mut self, cursor: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        self.held.clear();
        self.error = None;
        self.scroll = UniformListScrollHandle::new();
        self.load(cx);

        self.cursor = cursor.filter(|&ix| ix < self.page.as_ref().map_or(0, Page::len));
        // A genre's page keeps its own place.
        if !matches!(self.subject, Subject::Genre(_)) {
            self.scroll_to_cursor();
        }

        // The control that turned the page can be gone from the new one, and its focus with it.
        window.focus(&self.focus);
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        self.load(cx);

        let len = self.page.as_ref().map_or(0, Page::len);
        self.cursor = self.cursor.filter(|&ix| ix < len);

        // A rescan can give the playing track a new id.
        self.playing = self.playing_id(cx);
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.art.clear();

        let library = self.state.library.read(cx);
        let mut rows = self.subject.rows(library);
        if rows.is_empty()
            && let Some(moved) = self
                .subject
                .followed(library, &self.held)
                .or_else(|| self.subject.cased(library.projection()?))
        {
            rows = moved.rows(library);
            self.subject = moved;
        }

        self.page = None;
        if let Some(projection) = library.projection() {
            self.page = Page::of(projection, &self.subject, &self.narrow, rows);

            if let Some(page) = &self.page {
                self.held = ids_of(projection, &page.rows);
                if let Body::Genre(genre) = &page.body {
                    self.narrow = genre.narrow.clone();
                }
                if let Some(subject) = page.subject(projection) {
                    self.subject = subject;
                }
            }
        }

        cx.notify();
    }

    fn sync_playing(&mut self, cx: &mut Context<Self>) {
        let key = self.state.player.read(cx).now_playing().map(|now| now.key);
        if key == self.playing_key {
            return;
        }

        self.playing_key = key;
        self.playing = self.playing_id(cx);
        cx.notify();
    }

    fn playing_id(&self, cx: &App) -> Option<i64> {
        let key = self.playing_key.as_ref()?;
        self.state.library.read(cx).id_for_key(key)
    }

    fn ids(&self, rows: Range<usize>) -> Vec<i64> {
        self.held
            .get(rows)
            .unwrap_or_default()
            .iter()
            .copied()
            .take(QUEUE_CAP)
            .collect()
    }

    fn all_ids(&self) -> Vec<i64> {
        self.ids(0..self.held.len())
    }

    // ── Playing ──

    fn keys(&mut self, ids: &[i64], cx: &mut Context<Self>) -> Option<Vec<TrackKey>> {
        match self.state.library.read(cx).keys_for(ids) {
            Ok(keys) => {
                self.error = None;
                (!keys.is_empty()).then_some(keys)
            }

            Err(e) => {
                self.error = Some(read_failed(e));
                cx.notify();
                None
            }
        }
    }

    /// Plays all of `ids`, an album or everything by an artist, under its `name`.
    fn play_whole(&mut self, ids: &[i64], name: String, cx: &mut Context<Self>) {
        let Some(keys) = self.keys(ids, cx) else {
            return;
        };

        self.state.player.update(cx, |player, cx| {
            player.play_whole(keys, cx);
            player.set_played_from(name);
        });
        cx.emit(PageEvent::Picked);
    }

    fn play_all(&mut self, cx: &mut Context<Self>) {
        let ids = match &self.page {
            Some(page) if matches!(page.body, Body::Genre(_)) => {
                panel::genre_ids(&self.state, &page.rows, cx)
            }
            _ => self.all_ids(),
        };
        self.play_whole(&ids, self.subject.name().to_string(), cx);
    }

    /// Plays the page shuffled once, leaving the player's own shuffle as it is.
    fn play_shuffled(&mut self, cx: &mut Context<Self>) {
        let ids = panel::shuffled_ids(&self.state, self.held.clone(), None, cx);
        let Some(keys) = self.keys(&ids, cx) else {
            return;
        };
        let name = self.subject.name().to_string();
        self.state.player.update(cx, |player, cx| {
            player.play_whole_from(keys, 0, cx);
            player.set_played_from(name);
        });
        cx.emit(PageEvent::Picked);
    }

    /// Plays the album from the track at `ix` of the page's rows.
    fn play_from(&mut self, ix: usize, cx: &mut Context<Self>) {
        if ix >= self.held.len() {
            return;
        }

        let (stretch, at) = play_window(self.held.len(), ix);
        let ids = self.ids(stretch);
        let Some(keys) = self.keys(&ids, cx) else {
            return;
        };
        let name = self.subject.name().to_string();
        self.state.player.update(cx, |player, cx| {
            player.play_at(keys, at, cx);
            player.set_played_from(name);
        });
        cx.emit(PageEvent::Picked);
    }

    /// What a click or Enter on a track does, by the same setting as in the results.
    fn pick_track(&mut self, ix: usize, cx: &mut Context<Self>) {
        let next = match declared::SEARCH_TRACK.now() {
            SearchTrack::Play => return self.play_from(ix, cx),
            SearchTrack::Next => true,
            SearchTrack::Queue => false,
        };
        let Some(&id) = self.held.get(ix) else {
            return;
        };

        panel::queue_tracks(&self.state, &[id], next, cx);
        cx.emit(PageEvent::Picked);
    }

    // ── Keys ──

    fn scroll_to_cursor(&self) {
        let Some(cursor) = self.cursor else {
            return;
        };
        let line = match self.page.as_ref().map(|page| &page.body) {
            Some(Body::Genre(_)) => return self.genre.show_line(cursor / self.lanes.max(1)),
            Some(Body::Artist { .. }) => cursor / self.lanes.max(1),
            _ => cursor,
        };

        self.scroll.scroll_to_item(line, ScrollStrategy::Center);
    }

    fn on_list_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(page) = &self.page else {
            return;
        };
        let keystroke = &event.keystroke;
        if keystroke.modifiers.modified() {
            return;
        }

        if keystroke.key == "enter" {
            if let Some(cursor) = self.cursor {
                cx.stop_propagation();
                self.enter(cursor, window, cx);
            }
            return;
        }

        let moved = match &page.body {
            Body::Album { lines, .. } => {
                panel::list_nav(keystroke, self.cursor, lines.len(), |ix| {
                    matches!(lines[ix], Line::Track(_))
                })
            }

            body => wall_nav(&keystroke.key, self.cursor, body.tiles().len(), self.lanes),
        };
        if let Some(ix) = moved {
            cx.stop_propagation();
            self.cursor = Some(ix);
            self.scroll_to_cursor();
            cx.notify();
        }
    }

    /// Enter on a line: a track plays, an album opens.
    fn enter(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        match self.page.as_ref().map(|page| &page.body) {
            Some(Body::Album { lines, .. }) => {
                if let Some(&Line::Track(track)) = lines.get(ix) {
                    self.pick_track(track, cx);
                }
            }

            Some(_) => self.open_tile(ix, window, cx),

            None => {}
        }
    }

    fn open_tile(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tile) = self
            .page
            .as_ref()
            .and_then(|page| page.body.tiles().get(ix))
        else {
            return;
        };

        let album = Subject::Album {
            artist: tile.artist.clone(),
            title: tile.title.text.clone(),
        };
        self.cursor = Some(ix);
        self.go(album, window, cx);
    }

    // ── Drawing ──

    fn cover(&mut self, id: i64, cx: &mut Context<Self>) -> Thumb {
        let path = match self.art.get(&id) {
            Some(path) => path.clone(),
            None => {
                let library = self.state.library.read(cx);
                let path = library
                    .paths_for(&[id])
                    .ok()
                    .and_then(|mut paths| paths.pop());
                self.art.insert(id, path.clone());
                path
            }
        };

        match path {
            Some(path) => self
                .state
                .thumbs
                .update(cx, |thumbs, cx| thumbs.get(&path, cx)),
            None => Thumb::Missing,
        }
    }

    /// The page's picture: the album's cover, or the artist's portrait with a cover standing in
    /// while there's none.
    fn picture(&mut self, side: Pixels, cx: &mut Context<Self>) -> Div {
        if matches!(self.subject, Subject::Genre(_)) {
            return self.collage(side, cx);
        }

        let portrait = match &self.subject {
            Subject::Artist(name) => self
                .state
                .portraits
                .update(cx, |portraits, cx| portraits.get(name, cx)),
            _ => None,
        };
        let id = {
            let library = self.state.library.read(cx);
            self.page
                .as_ref()
                .zip(library.projection())
                .and_then(|(page, projection)| {
                    let row = page.art_row(projection)?;
                    Some(projection.db_id[row as usize])
                })
        };
        let image = match (portrait, id) {
            (Some(portrait), _) => Thumb::Ready(portrait),
            (None, Some(id)) => self.cover(id, cx),
            (None, None) => Thumb::Missing,
        };

        match self.subject {
            Subject::Album { .. } => framed(image, side, tokens::RADIUS, icons::MUSIC),
            _ => framed(image, side, side / 2., icons::USER),
        }
    }

    fn header_with_menu(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let header = self.header(window, cx);
        let weak = cx.entity().downgrade();

        div()
            .id("album-page-header")
            .flex_none()
            .child(header.context_menu(move |menu, window, cx| {
                let Some(this) = weak.upgrade() else {
                    return menu;
                };
                let ids = this.read(cx).all_ids();

                Self::menu(&this, menu, ids, window, cx, |this, cx| this.play_all(cx))
            }))
    }

    fn header(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let room = self.room(window);
        let pick = |(small, large)| if room >= WIDE { large } else { small };
        let side = match self.subject {
            Subject::Album { .. } => pick(COVER),
            _ => pick(PORTRAIT),
        };
        let picture = self.picture(side, cx);
        let Some(page) = &self.page else {
            return div();
        };

        let tracks = page.rows.len() as u64;
        let mut facts: Vec<String> = Vec::new();
        let (title, artist) = match &page.body {
            Body::Album {
                artist,
                title,
                year,
                ..
            } => {
                if *year > 0 {
                    facts.push(year.to_string());
                }

                (
                    title.clone(),
                    (!artist.text.is_empty()).then(|| artist.clone()),
                )
            }

            Body::Artist { name, tiles } => {
                let albums = tiles.len() as u64;
                facts.push(rox_i18n::t!("status-count-albums", count = albums).to_string());

                (name.clone(), None)
            }

            Body::Genre(genre) => (Name::of(genre.name(), ""), None),
        };
        facts.push(rox_i18n::t!("status-count-tracks", count = tracks).to_string());
        if let Body::Genre(genre) = &page.body {
            facts.extend(genre_view::facts(genre));
        }
        if page.total_ms > 0 {
            facts.push(fmt_total(page.total_ms));
        }

        let heading = match title.text.is_empty() {
            true => rox_i18n::t!("album-page-no-album").into_any_element(),
            false => title.shown().into_any_element(),
        };
        let narrowed = match &page.body {
            Body::Genre(genre) => genre_view::narrowed(genre),
            _ => None,
        };
        let artist = artist.map(|artist| self.artist_links(&artist, window, cx));

        div()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(HEADER_GAP)
            .p(px(WALL_PAD))
            .child(picture)
            .child(
                // A width of its own: a flexible one is measured narrower first, and the lines a
                // long title wraps to there stay in the header's height.
                div()
                    .flex_none()
                    .w(room - px(2. * WALL_PAD) - side - HEADER_GAP)
                    .flex()
                    .flex_col()
                    .justify_center()
                    .gap(tokens::SPACE_XS)
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .line_clamp(3)
                            .child(heading),
                    )
                    .children(artist)
                    .children(narrowed.map(|line| {
                        div()
                            .text_color(palette::accent())
                            .child(SharedString::from(line))
                    }))
                    .child(
                        div()
                            .text_color(palette::text_muted())
                            .child(SharedString::from(facts.join(", "))),
                    )
                    .child(self.actions(cx)),
            )
    }

    /// A link for each artist of the album.
    fn artist_links(&self, artist: &Name, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let names = match artist.text.contains(';') {
            true => paired(&artist.text, &artist.reading)
                .into_iter()
                .map(|(name, reading)| Name::of(name, reading))
                .collect(),
            false => vec![artist.clone()],
        };

        let mut line = div().flex().flex_row().min_w_0();
        for (ix, name) in names.into_iter().enumerate() {
            if ix > 0 {
                line = line.child(
                    div()
                        .flex_none()
                        .text_color(palette::text_secondary())
                        .child("; "),
                );
            }
            line = line.child(self.artist_link(ix, name, window, cx));
        }
        line
    }

    fn artist_link(
        &self,
        ix: usize,
        artist: Name,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let focus = ui::control_focus(("album-page-artist", ix), window, cx);
        let focused = focus.is_focused(window);
        let shown = artist.shown();
        let clicked = Subject::Artist(artist.text);
        let entered = clicked.clone();

        // The link is as wide as the name, not as the row.
        div().flex().flex_row().min_w_0().child(
            div()
                .id(("album-page-artist", ix))
                .relative()
                .min_w_0()
                .truncate()
                .rounded(tokens::RADIUS)
                .key_context(ui::CONTROL_CONTEXT)
                .track_focus(&focus.tab_index(0).tab_stop(true))
                .cursor_pointer()
                .text_color(palette::text_secondary())
                .hover(|d| d.text_color(palette::accent()))
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.go(clicked.clone(), window, cx)
                }))
                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                    let key = event.keystroke.key.as_str();
                    if !event.keystroke.modifiers.modified() && matches!(key, "enter" | "space") {
                        cx.stop_propagation();
                        this.go(entered.clone(), window, cx);
                    }
                }))
                .child(shown)
                .children(ui::focus_ring(focused, tokens::RADIUS, cx)),
        )
    }

    fn actions(&self, cx: &mut Context<Self>) -> Div {
        let (play, queue) = self.action_labels();

        div()
            .pt(tokens::SPACE_SM)
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(tokens::SPACE_SM)
            .child(
                ui::small_button(
                    play,
                    icons::PLAY,
                    false,
                    cx.listener(|this, _, _, cx| this.play_all(cx)),
                )
                .keyed("album-page-play"),
            )
            .child(
                ui::small_button(
                    rox_i18n::t!("album-page-shuffle"),
                    icons::SHUFFLE,
                    false,
                    cx.listener(|this, _, _, cx| this.play_shuffled(cx)),
                )
                .keyed("album-page-shuffle"),
            )
            .child(
                ui::small_button(
                    queue,
                    icons::LIST_MUSIC,
                    false,
                    cx.listener(|this, _, _, cx| this.queue_all(cx)),
                )
                .keyed("album-page-queue"),
            )
    }

    fn list(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(page) = &self.page else {
            return div();
        };

        let this = cx.entity().downgrade();
        let mut lanes = self.lanes;
        let (list, tall) = match &page.body {
            Body::Album { lines, .. } => {
                let tall = palette::scaled_px(track_columns::ROW_HEIGHT_STOCK) * lines.len() as f32;
                let list = uniform_list("album-page-tracks", lines.len(), move |range, _, cx| {
                    this.upgrade()
                        .map(|this| this.update(cx, |this, cx| this.track_lines(range, cx)))
                        .unwrap_or_default()
                });

                (list, tall)
            }

            body => {
                let tiles = body.tiles();
                let width = f32::from(self.room(window)) - 2. * WALL_PAD;
                let (across, side) = wall(width);
                let count = tiles.len().div_ceil(across);
                lanes = across;

                let list = uniform_list("album-page-albums", count, move |range, _, cx| {
                    this.upgrade()
                        .map(|this| {
                            this.update(cx, |this, cx| this.tile_lines(range, lanes, side, cx))
                        })
                        .unwrap_or_default()
                });

                (list, tile_height(side) * count as f32)
            }
        };
        self.lanes = lanes;

        div()
            .min_h_0()
            // The modal is as tall as its page, up to the room there is.
            .map(|d| match self.modal {
                true => d.h(tall + px(WALL_PAD)),
                false => d.flex_1(),
            })
            .relative()
            .border_t_1()
            .border_color(palette::border())
            // Bare arrow keys seek in the workspace without this context.
            .key_context(rox_panel_kit::PANEL_NAV_CONTEXT)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_list_key))
            .child(list.track_scroll(self.scroll.clone()).size_full())
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(Scrollbar::vertical(&self.scroll)),
            )
    }

    fn track_lines(&mut self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<Div> {
        let Some(projection) = self.state.library.read(cx).projection().cloned() else {
            return Vec::new();
        };
        let Some(Page {
            rows,
            body:
                Body::Album {
                    artist,
                    lines,
                    mixed,
                    ..
                },
            ..
        }) = &self.page
        else {
            return Vec::new();
        };

        let height = palette::scaled_px(track_columns::ROW_HEIGHT_STOCK);
        range
            .filter_map(|ix| {
                let base = div().w_full().h(height);
                let track = match *lines.get(ix)? {
                    Line::Track(track) => track,

                    Line::Disc(disc) => {
                        return Some(
                            base.flex()
                                .items_center()
                                .px(px(WALL_PAD))
                                .text_color(palette::text_muted())
                                .when(disc > 0, |d| {
                                    d.child(rox_i18n::t!("library-disc", number = u64::from(disc)))
                                }),
                        );
                    }
                };

                let view = projection.resolve(*rows.get(track)?);
                let by = (*mixed && view.artist != artist.text)
                    .then(|| Name::of(view.artist, view.artist_sort));
                let row = self.track_row(ix, track, &view, by, cx);

                Some(base.child(row))
            })
            .collect()
    }

    fn track_row(
        &self,
        ix: usize,
        track: usize,
        view: &rox_library::projection::RowView<'_>,
        by: Option<Name>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let playing = self.playing.is_some() && self.held.get(track).copied() == self.playing;
        let picked = self.cursor == Some(ix);
        let number = match view.track_no {
            0 => SharedString::default(),
            number => number.to_string().into(),
        };
        // From the cover's left edge.
        let cell = div()
            .flex_none()
            .w(palette::scaled_px(NUMBER_W))
            .flex()
            .items_center()
            .text_color(palette::text_muted());
        let lead = match playing {
            true => cell.child(
                svg()
                    .path(icons::AUDIO_LINES)
                    .size(px(14.))
                    .text_color(palette::accent()),
            ),
            false => cell.child(number),
        };
        let length = match view.duration_ms {
            0 => String::new(),
            ms => fmt_ms(ms),
        };

        let row = div()
            .id("row")
            .size_full()
            .px(px(WALL_PAD))
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .cursor_pointer()
            .when(picked, |d| d.bg(palette::alpha(palette::accent(), 0x26)))
            .when(playing && !picked, |d| {
                d.bg(palette::alpha(palette::highlight(), 0x12))
            })
            .hover(|d| d.bg(palette::bg_control_hover()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus);
                    this.cursor = Some(ix);
                    // One click acts in the modal and selects in the search window, as on the
                    // results there.
                    if this.modal || event.click_count == 2 {
                        this.pick_track(track, cx);
                    }
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                    this.cursor = Some(ix);
                    cx.notify();
                }),
            )
            .child(lead)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(playing, |d| d.text_color(palette::accent()))
                    .child(Name::of(view.title, view.title_sort).shown()),
            )
            .when_some(by, |d, by| {
                d.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(palette::text_secondary())
                        .child(by.shown()),
                )
            })
            .child(track_columns::numeric_cell(
                track_columns::DURATION_WIDTH,
                palette::text_muted(),
                length,
            ));

        let slot = div().id(("album-page-track", ix)).size_full();
        let weak = cx.entity().downgrade();
        slot.child(row.context_menu(move |menu, window, cx| {
            let Some(this) = weak.upgrade() else {
                return menu;
            };
            let ids = this.read(cx).ids(track..track + 1);

            Self::menu(&this, menu, ids, window, cx, move |this, cx| {
                this.play_from(track, cx)
            })
        }))
    }

    fn tile_lines(
        &mut self,
        range: Range<usize>,
        lanes: usize,
        side: f32,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        range
            .map(|line| {
                let tiles: Vec<AnyElement> = (line * lanes..(line + 1) * lanes)
                    .filter_map(|ix| self.tile(ix, px(side), cx))
                    .collect();

                div()
                    .w_full()
                    .h(tile_height(side))
                    .px(px(WALL_PAD))
                    .pt(px(TILE_GAP))
                    .flex()
                    .flex_row()
                    .gap(px(TILE_GAP))
                    .children(tiles)
            })
            .collect()
    }

    fn tile(&mut self, ix: usize, side: Pixels, cx: &mut Context<Self>) -> Option<AnyElement> {
        let body = &self.page.as_ref()?.body;
        let Tile {
            artist,
            title,
            year,
            rows,
        } = body.tiles().get(ix)?.clone();
        let by = matches!(body, Body::Genre(_)) && !artist.is_empty();

        let loose = title.text.is_empty();
        let first = self.held.get(rows.start).copied()?;
        let cover = match loose && rows.len() > 1 {
            true => Thumb::Missing,
            false => self.cover(first, cx),
        };
        let caption = match loose {
            true => rox_i18n::t!("album-page-no-album").into_any_element(),
            false => title.shown().into_any_element(),
        };
        let line = match year {
            _ if by => artist.into(),
            0 => rox_i18n::t!("status-count-tracks", count = rows.len() as u64),
            year => year.to_string().into(),
        };
        let holds_playing = self
            .playing
            .is_some_and(|id| self.held[rows.clone()].contains(&id));

        let body = div()
            .id("tile")
            .w(side)
            .flex()
            .flex_col()
            .gap(px(2.))
            .cursor_pointer()
            .on_click(
                cx.listener(move |this, _: &ClickEvent, window, cx| this.open_tile(ix, window, cx)),
            )
            .child(
                div()
                    .relative()
                    .child(framed(cover, side, tokens::RADIUS, icons::MUSIC))
                    .when(self.cursor == Some(ix), |d| {
                        d.child(
                            div()
                                .absolute()
                                .inset_0()
                                .border_2()
                                .rounded(tokens::RADIUS)
                                .border_color(palette::accent()),
                        )
                    }),
            )
            .child(
                div()
                    .truncate()
                    .when(holds_playing, |d| d.text_color(palette::accent()))
                    .child(caption),
            )
            .child(
                div()
                    .truncate()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(line),
            );

        let slot = div().id(("album-page-album", ix)).flex_none();
        let weak = cx.entity().downgrade();
        let name = title.text;
        let tile = slot.child(body.context_menu(move |menu, window, cx| {
            let Some(this) = weak.upgrade() else {
                return menu;
            };
            let ids = this.read(cx).ids(rows.clone());
            let (played, name) = (ids.clone(), name.clone());

            Self::menu(&this, menu, ids, window, cx, move |this, cx| {
                this.play_whole(&played, name.clone(), cx)
            })
        }));

        Some(tile.into_any_element())
    }

    /// The page and the keys that work anywhere on it.
    fn shell(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        div()
            .w_full()
            .min_h_0()
            .when(!self.modal, |d| d.h_full())
            .flex()
            .flex_col()
            .text_color(palette::text_bright())
            .text_sm()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let keys = &event.keystroke;
                let back = match keys.key.as_str() {
                    "left" => keys.modifiers == gpui::Modifiers::alt(),
                    "backspace" => !keys.modifiers.modified(),
                    // Escape steps back through the pages before it closes.
                    "escape" => !keys.modifiers.modified(),
                    _ => false,
                };
                if back {
                    cx.stop_propagation();
                    this.back(window, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|this, _: &MouseDownEvent, window, cx| this.back(window, cx)),
            )
            .child(self.body(window, cx))
            .children(self.error.clone().map(|error| {
                div()
                    .flex_none()
                    .px(px(WALL_PAD))
                    .py(tokens::SPACE_XS)
                    .border_t_1()
                    .border_color(palette::border())
                    .text_color(palette::text_muted())
                    .child(error)
            }))
    }

    /// The track menu on `ids`, without the item for the page that's up.
    fn menu(
        this: &Entity<Self>,
        menu: PopupMenu,
        ids: Vec<i64>,
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
        play: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> PopupMenu {
        Self::menu_by(this, menu, (ids, None), window, cx, play)
    }

    /// [`Self::menu`] on the tracks of an artist, whose page it offers by that name.
    fn menu_by(
        this: &Entity<Self>,
        menu: PopupMenu,
        (ids, artist): (Vec<i64>, Option<String>),
        window: &mut Window,
        cx: &mut Context<PopupMenu>,
        play: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> PopupMenu {
        let state = this.read(cx).state.clone();
        let extras = panel::Extras {
            showing: this.read(cx).subject.pin(),
            showing_genre: match &this.read(cx).subject {
                Subject::Genre(name) => Some(name.clone()),
                _ => None,
            },
            artist,
            pages: true,
            ..panel::Extras::default()
        };
        let weak = this.downgrade();

        panel::track_actions_with(
            menu,
            state,
            ids,
            rox_i18n::t!("library-play"),
            extras,
            window,
            cx,
            move |_, cx| {
                if let Some(this) = weak.upgrade() {
                    this.update(cx, |this, cx| play(this, cx));
                }
            },
        )
    }

    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let phase = self.state.library.read(cx).phase();
        let room = div().min_h_0().when(!self.modal, |d| d.flex_1()).flex();
        let bare = div().flex_1().min_h(px(180.)).flex();

        match library_wait::face(phase, self.page.is_some(), false) {
            Face::Rows if matches!(self.subject, Subject::Genre(_)) => {
                room.flex_col().child(self.genre_body(window, cx))
            }

            Face::Rows => room
                .flex_col()
                .child(self.header_with_menu(window, cx))
                .child(self.list(window, cx)),

            // With no list to hold the focus, the body does, or Escape and Back reach nothing.
            Face::Wait => bare
                .track_focus(&self.focus)
                .child(library_wait::wait(&self.wait)),

            Face::Bare if matches!(self.subject, Subject::Genre(_)) => {
                bare.track_focus(&self.focus).child(self.genre_missing(cx))
            }

            _ => bare
                .track_focus(&self.focus)
                .flex_col()
                .items_center()
                .justify_center()
                .gap(tokens::SPACE_XS)
                .child(SharedString::from(self.subject.name().to_string()))
                .child(
                    div()
                        .text_color(palette::text_muted())
                        .child(rox_i18n::t!("album-page-missing")),
                ),
        }
    }
}

fn framed(thumb: Thumb, side: Pixels, radius: Pixels, fallback: &'static str) -> Div {
    let frame = div()
        .flex_none()
        .size(side)
        .overflow_hidden()
        .rounded(radius)
        .bg(palette::bg_control());

    match thumb {
        // The image is rounded itself: gpui's content masks stay rectangular.
        Thumb::Ready(image) => frame.child(
            img(image)
                .size_full()
                .overflow_hidden()
                .object_fit(ObjectFit::Cover)
                .rounded(radius),
        ),

        _ => frame.flex().items_center().justify_center().child(
            svg()
                .path(fallback)
                .size(px(24.))
                .text_color(palette::text_faint()),
        ),
    }
}

impl Render for AlbumPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.shell(window, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rox_library::order::{Cut, Index};
    use rox_library::rusqlite::Connection;
    use rox_library::{TrackRow, store};
    use std::sync::Arc;

    fn track(path: &str, artist: &str, album: &str, year: u16, disc: u16, no: u16) -> TrackRow {
        TrackRow {
            path: format!("/m/{path}.mp3"),
            title: path.into(),
            artist: artist.into(),
            album_artist: artist.into(),
            album: album.into(),
            year,
            disc_no: disc,
            track_no: no,
            duration_ms: 1000,
            ..Default::default()
        }
    }

    fn page(rows: &[TrackRow], subject: &Subject) -> (Projection, Option<Page>) {
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(&mut conn, rows).unwrap();

        let p = Projection::load_serial(&conn, true).unwrap();
        let index = Index::new(Arc::new(p.sort_canonical()));
        let (units, unit) = match subject {
            Subject::Album { artist, title } => {
                let units = index.units(&p, Cut::Album);
                let unit = units.album(&p, artist, title);
                (units, unit)
            }

            Subject::Artist(name) => {
                let units = index.units(&p, Cut::Artist);
                let unit = units.artist(&p, name);
                (units, unit)
            }

            Subject::Genre(_) => unreachable!("genre.rs has its own"),
        };
        let rows = unit
            .map(|unit| units.rows(unit).to_vec())
            .unwrap_or_default();
        let page = Page::of(&p, subject, &Narrow::default(), rows);

        (p, page)
    }

    fn titles(p: &Projection, page: &Page) -> Vec<String> {
        page.rows
            .iter()
            .map(|&row| p.resolve(row).title.to_string())
            .collect()
    }

    fn album(artist: &str, title: &str) -> Subject {
        Subject::Album {
            artist: artist.into(),
            title: title.into(),
        }
    }

    #[test]
    fn an_album_lists_its_discs_in_order_under_headings() {
        let rows = [
            track("d2t1", "Ann", "Hits", 0, 2, 1),
            track("d1t2", "Ann", "Hits", 1999, 1, 2),
            track("d1t1", "Ann", "Hits", 0, 1, 1),
            track("other", "Bob", "Hits", 2001, 1, 1),
        ];
        let (p, page) = page(&rows, &album("ann", "hits"));
        let page = page.unwrap();

        assert_eq!(titles(&p, &page), ["d1t1", "d1t2", "d2t1"]);
        assert_eq!(page.total_ms, 3000);
        assert_eq!(page.subject(&p), Some(album("Ann", "Hits")));

        let Body::Album {
            year, lines, mixed, ..
        } = page.body
        else {
            panic!("an album");
        };
        assert_eq!(year, 1999);
        assert!(!mixed);
        assert_eq!(
            lines,
            [
                Line::Disc(1),
                Line::Track(0),
                Line::Track(1),
                Line::Disc(2),
                Line::Track(2),
            ]
        );
    }

    #[test]
    fn one_disc_gets_no_heading() {
        let rows = [
            track("a", "Ann", "Hits", 0, 1, 1),
            track("b", "Ann", "Hits", 0, 1, 2),
        ];
        let (_, page) = page(&rows, &album("Ann", "Hits"));

        let Some(Body::Album { lines, .. }) = page.map(|page| page.body) else {
            panic!("an album");
        };
        assert_eq!(lines, [Line::Track(0), Line::Track(1)]);
    }

    #[test]
    fn a_compilation_says_who_each_track_is_by() {
        let mut rows = [
            track("a", "Ann", "Mix", 0, 1, 1),
            track("b", "Bob", "Mix", 0, 1, 2),
        ];
        for row in &mut rows {
            row.album_artist = "Various Artists".into();
        }
        let (_, page) = page(&rows, &album("Various Artists", "Mix"));

        let Some(Page {
            body: Body::Album { artist, mixed, .. },
            rows,
            ..
        }) = page
        else {
            panic!("an album");
        };
        assert_eq!(artist.text, "Various Artists");
        assert!(mixed);
        assert_eq!(rows.len(), 2);
    }

    #[test]
    fn each_artist_of_a_shared_album_has_a_page_in_their_own_name() {
        let mut rows = [
            track("a", "Ann; Bo", "Duets", 2001, 1, 1),
            track("b", "Bo", "Solo", 2002, 1, 1),
        ];
        rows[0].artist_sort = "One, Ann; Two, Bo".into();
        rows[0].album_artist_sort = "One, Ann; Two, Bo".into();

        for (name, reading, albums) in [("Ann", "One, Ann", 1), ("Bo", "Two, Bo", 2)] {
            let (_, page) = page(&rows, &Subject::Artist(name.into()));
            let Some(Body::Artist { name: shown, tiles }) = page.map(|page| page.body) else {
                panic!("an artist");
            };
            assert_eq!(shown, Name::of(name, reading));
            assert_eq!(tiles.len(), albums);
        }
    }

    #[test]
    fn an_artist_has_the_newest_album_first_and_loose_tracks_last() {
        let rows = [
            track("loose", "Ann", "", 2024, 0, 0),
            track("old", "Ann", "Early", 2001, 1, 1),
            track("undated", "Ann", "Demo", 0, 1, 1),
            track("new1", "Ann", "Late", 2020, 1, 1),
            track("new2", "ANN", "Late", 2020, 1, 2),
        ];
        let (p, page) = page(&rows, &Subject::Artist("Ann".into()));
        let page = page.unwrap();

        assert_eq!(
            titles(&p, &page),
            ["new1", "new2", "old", "undated", "loose"]
        );

        let Body::Artist { tiles, .. } = &page.body else {
            panic!("an artist");
        };
        let tiles: Vec<_> = tiles
            .iter()
            .map(|tile| (tile.title.text.as_str(), tile.rows.clone()))
            .collect();
        assert_eq!(
            tiles,
            [("Late", 0..2), ("Early", 2..3), ("Demo", 3..4), ("", 4..5)]
        );

        let art = page.art_row(&p).unwrap();
        assert_eq!(p.resolve(art).title, "new1");
    }

    #[test]
    fn nothing_by_the_name_is_no_page() {
        let rows = [track("a", "Ann", "Hits", 0, 1, 1)];

        assert_eq!(page(&rows, &album("Ann", "Gone")).1, None);
        assert_eq!(page(&rows, &Subject::Artist("Bob".into())).1, None);
    }

    #[test]
    fn a_play_past_the_queues_cap_starts_at_the_track() {
        assert_eq!(play_window(12, 3), (0..12, 3));

        let long = QUEUE_CAP + 50;
        assert_eq!(play_window(long, 3), (0..QUEUE_CAP, 3));
        assert_eq!(play_window(long, QUEUE_CAP + 1), (QUEUE_CAP + 1..long, 0));
    }

    #[test]
    fn arrows_walk_the_wall_by_tile_and_by_row() {
        // Three lanes, seven tiles: the last row holds one.
        let nav = |key, at| wall_nav(key, at, 7, 3);

        assert_eq!(nav("down", None), Some(0));
        assert_eq!(nav("right", Some(6)), Some(6));
        assert_eq!(nav("down", Some(1)), Some(4));
        assert_eq!(nav("down", Some(5)), Some(6), "down to the short row");
        assert_eq!(nav("down", Some(6)), Some(6));
        assert_eq!(nav("up", Some(4)), Some(1));
        assert_eq!(nav("up", Some(1)), Some(1));
        assert_eq!(nav("a", Some(1)), None);
        assert_eq!(wall_nav("down", None, 0, 3), None);
    }

    #[test]
    fn the_wall_fills_the_width() {
        for width in [100., 388., 648., 1500.] {
            let (lanes, side) = wall(width);
            let used = side * lanes as f32 + TILE_GAP * (lanes - 1) as f32;

            assert!(used <= width && used > width - lanes as f32, "{width}");
        }
    }
}
