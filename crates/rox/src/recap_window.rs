//! Timelines: one calendar year of listening laid out as a single page in rox.music's plate
//! language, or every year at once. A year has a headline with its time as the coloured phrase,
//! a ridge field drawn from its own hours, the calendar cards, the charts of how the year
//! moved, and the top lists. The page reflows to the window up to its design width and centres
//! past it. The image is always drawn at the design width, so it composes the same whatever
//! the window's size.

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use chrono::{Datelike, NaiveDate};
use gpui::{
    AnyElement, App, AsyncWindowContext, BorderStyle, Bounds, ClickEvent, ClipboardItem, Corners,
    Div, ElementId, FocusHandle, FontWeight, Global, Image, ImageFormat, KeyBinding,
    MouseMoveEvent, ObjectFit, PathBuilder, Pixels, Point, Rgba, ScrollHandle, SharedString, Size,
    Subscription, Task, WeakEntity, Window, WindowHandle, actions, canvas, div, fill, img,
    linear_color_stop, linear_gradient, point, prelude::*, px, quad, relative, size, svg,
};
use gpui_component::Root;
use gpui_component::menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem};
use gpui_component::scroll::Scrollbar;
use gpui_component::tooltip::Tooltip;

use rox_core::QUEUE_CAP;
use rox_core::settings::Settings;
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_library::listens::{self, NamePlays, Rollup, TrackPlays};
use rox_library::projection::artist_has;
use rox_library::text_tags::names_of;
use rox_panel_api::library_read::LibraryRead;
use rox_panel_api::panel::{self, AppState, Tone};
use rox_panel_api::spin::{self, HOLD_BACK, Spinner};
use rox_panel_api::toast::{self, Toast};
use rox_panel_kit::motif;
use rox_panel_kit::plate;
use rox_panel_kit::ui as settings_ui;
use rox_services::catalog::LibraryEvent;
use rox_services::history::HistoryEvent;
use rox_services::recap::{self, Recap, RecapAsk, WEEK_HOURS};
use rox_services::thumbs::Thumb;
use rox_services::trends::{self, DayListen, Habits, Lifetime, MomentKind, TrendsAsk, YearTrends};

use crate::listen_play::{self, MenuTarget, TrackList};
use crate::recap_charts::{self as charts, Mark};
use crate::recap_image::{self, Plan};
use crate::recap_style::{self, Colours, Draw, Sheet, Style};
use crate::stats_window::fmt_listened;

actions!(
    recap_window,
    [OlderYear, NewerYear, Close, CopyImage, SaveImage]
);

const CONTEXT: &str = "RecapWindow";

pub fn bindings() -> Vec<KeyBinding> {
    let mut bindings = vec![
        KeyBinding::new("left", OlderYear, Some(CONTEXT)),
        KeyBinding::new("right", NewerYear, Some(CONTEXT)),
        KeyBinding::new("escape", Close, Some(CONTEXT)),
        KeyBinding::new("secondary-c", CopyImage, Some(CONTEXT)),
        KeyBinding::new("secondary-s", SaveImage, Some(CONTEXT)),
    ];

    if !cfg!(target_os = "macos") {
        bindings.push(KeyBinding::new("ctrl-insert", CopyImage, Some(CONTEXT)));
    }

    bindings
}

/// How long one tile may take to be drawn and read back.
const TILE_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

#[derive(Clone, Copy)]
enum Then {
    Copy,
    Save,
}

const DEFAULT_SIZE: (f32, f32) = (820., 900.);

/// The smallest the window goes. At this width the cards stand one to a row and the lists stack.
const MIN_SIZE: Size<Pixels> = Size {
    width: px(420.),
    height: px(400.),
};

/// The page's design width, which it never grows past and the image is always drawn at.
const PAGE_W: f32 = 760.;

const PAGE_PAD: f32 = 32.;

const NARROW_PAD: f32 = 20.;

/// The page width from which it takes its full padding.
const FULL_PAD_FROM: f32 = 600.;

/// The room inside the padding from which the calendar cards stand four to a row.
const FOUR_CARDS_FROM: f32 = 640.;

/// The room inside the padding from which the cards stand two to a row. Narrower, one.
const TWO_CARDS_FROM: f32 = 400.;

/// The room inside the padding from which the paired lists stand side by side.
const SIDE_BY_SIDE_FROM: f32 = 520.;

/// The headline and the sleeves never shrink past this share of their design size.
const MIN_TYPE_SCALE: f32 = 0.5;

const CARD_GAP: f32 = 8.;

const TOP: usize = 10;

const SLEEVES: usize = 10;

const SLEEVE_COLS: usize = 5;

const LIST_ROWS: usize = 8;
/// Genres in the stream, and the inks they're drawn in.
const GENRES: usize = 7;
/// Artists with a lane in the eras.
const ERA_LANES: usize = 6;
/// The least room the facts beside a dial or the rings need before they go under it.
const FACTS_MIN_W: f32 = 110.;
/// Arrivals to a row at the full layout. A narrower page halves it.
const ARRIVALS_ROW: usize = 10;

const RIDGE_H: f32 = 280.;

const HEADLINE_SIZE: f32 = 40.;

const PHRASE_SIZE: f32 = 76.;

const CARD_VALUE_SIZE: f32 = 22.;

const MINI_BARS_H: f32 = 26.;

const ROW_ART: f32 = 32.;

const ROW_GROUP: &str = "recap-row";

const SLEEVE_GROUP: &str = "recap-sleeve";

const TIP_W: f32 = 260.;

/// The tooltip's gap from the pointer, below it and above it.
const TIP_BELOW: f32 = 18.;
const TIP_ABOVE: f32 = 10.;
/// How tall a month's day bars stand.
const DAY_BARS_H: f32 = 120.;
/// How tall an hour is on a day's page, and the least a sitting's block is drawn.
const HOUR_H: f32 = 30.;
const SITTING_MIN_H: f32 = 20.;
/// How wide the hour labels are on a day's page, with their gap to the blocks.
const HOUR_LABEL_W: f32 = 60.;
/// Listens further apart than this, in seconds, are separate sittings.
const SITTING_GAP: i64 = 20 * 60;
/// How many artists get a lifeline.
const LIFELINES: usize = 8;
/// How tall a year's row is on the page of every year.
const YEAR_ROW_H: f32 = 42.;
/// How wide a year's name is beside its row.
const YEAR_LABEL_W: f32 = 38.;
/// How much room a year's name wants under a chart of years.
const YEAR_TICK_W: f32 = 34.;
/// The genre tooltip's width, its height without the line that says a click plays, and that
/// line's height.
const GENRE_TIP_W: f32 = 200.;
const GENRE_TIP_H: f32 = 96.;
const GENRE_TIP_LINE: f32 = 16.;
/// The tooltip over the habits, with room for a meaning that wraps to a third line.
const HABIT_TIP_W: f32 = 210.;
const HABIT_TIP_H: f32 = 124.;
/// The tooltip over the breadth rings, with room for its line about the mark to wrap.
const BREADTH_TIP_W: f32 = 190.;
const BREADTH_TIP_H: f32 = 108.;

struct OpenRecap(WindowHandle<Root>, WeakEntity<RecapWindow>);

impl Global for OpenRecap {}

/// Opens the year in review on `year`, or on the latest year when it's None, or raises the open
/// one and turns it to `year`.
pub fn open(state: AppState, year: Option<i32>, cx: &mut App) {
    open_at(state, year.map(Show::Year), cx);
}

/// A stretch of listening the window can be opened on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Show {
    /// Every year at once.
    All,
    Year(i32),
    /// A year and its month, 1 for January.
    Month(i32, u32),
    /// The week a date is in, as far as it's in the date's year.
    Week(NaiveDate),
    Day(NaiveDate),
}

impl Show {
    fn year(self) -> Option<i32> {
        match self {
            Show::All => None,
            Show::Year(year) | Show::Month(year, _) => Some(year),
            Show::Week(date) | Show::Day(date) => Some(date.year()),
        }
    }
}

/// What a page covers, as its export's menu names it.
fn page_name(show: Show) -> SharedString {
    match show {
        Show::All => rox_i18n::t!("recap-all-years"),

        Show::Year(year) => year.to_string().into(),

        Show::Month(year, month) => rox_i18n::t!(
            "recap-month-of-year",
            month = rox_i18n::format::format_month(month as u8),
            year = year.to_string()
        ),

        Show::Week(date) => week_span(date.year(), week_of(date))
            .map(|(from, to)| week_name(from, to))
            .unwrap_or_default(),

        Show::Day(date) => {
            rox_i18n::format::format_date(date.year(), date.month() as u8, date.day() as u8).into()
        }
    }
}

/// Opens the window on `show`, or raises the open one and turns it there. None is the latest
/// year for a new window and whatever an open one has up.
pub fn open_at(state: AppState, show: Option<Show>, cx: &mut App) {
    if let Some(OpenRecap(handle, recap)) = cx.try_global::<OpenRecap>()
        && let Some(recap) = recap.upgrade()
    {
        let handle = *handle;
        let raised = handle.update(cx, |_, window, cx| {
            if let Some(show) = show {
                recap.update(cx, |this, cx| this.jump(show, cx));
            }
            window.activate_window();
        });
        if raised.is_ok() {
            return;
        }
    }

    let year = show.and_then(Show::year);

    let (width, height) = Settings::load()
        .windows
        .recap
        .filter(|s| s.width >= f32::from(MIN_SIZE.width) && s.height >= f32::from(MIN_SIZE.height))
        .map(|s| (s.width, s.height))
        .unwrap_or(DEFAULT_SIZE);
    let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
    let made = std::rc::Rc::new(std::cell::RefCell::new(None));
    let handle = panel::open_child_window(
        cx,
        || rox_i18n::t!("recap-window-title"),
        bounds,
        Some(MIN_SIZE),
        {
            let made = made.clone();
            move |window, cx| {
                let recap = cx.new(|cx| {
                    let mut recap = RecapWindow::new(state, year, window, cx);
                    if let Some(show) = show.filter(|show| !matches!(show, Show::Year(_))) {
                        recap.jump(show, cx);
                    }
                    recap
                });
                *made.borrow_mut() = Some(recap.downgrade());
                recap
            }
        },
    );

    if let Some(recap) = made.borrow_mut().take() {
        cx.set_global(OpenRecap(handle, recap));
    }
}

/// How the page sits in the room it has.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Layout {
    width: f32,
    pad: f32,
    /// Calendar cards to a row: four, two or one.
    cards: usize,
    /// Whether the paired lists stand one above the other.
    stacked: bool,
    /// How far the headline and the sleeves are shrunk, 1 at the design width.
    scale: f32,
}

impl Layout {
    fn for_width(room: f32) -> Layout {
        let width = room.clamp(0., PAGE_W);
        let pad = if width >= FULL_PAD_FROM {
            PAGE_PAD
        } else {
            NARROW_PAD
        };
        let inner = width - 2. * pad;

        let cards = match inner {
            w if w >= FOUR_CARDS_FROM => 4,
            w if w >= TWO_CARDS_FROM => 2,
            _ => 1,
        };

        Layout {
            width,
            pad,
            cards,
            stacked: inner < SIDE_BY_SIDE_FROM,
            scale: (inner / (PAGE_W - 2. * PAGE_PAD)).clamp(MIN_TYPE_SCALE, 1.),
        }
    }

    /// The page as the image draws it.
    fn design() -> Layout {
        Layout::for_width(PAGE_W)
    }

    fn inner(&self) -> f32 {
        self.width - 2. * self.pad
    }

    fn sleeve_gap(&self) -> f32 {
        14. * self.scale
    }

    fn sleeve_side(&self) -> f32 {
        let cols = SLEEVE_COLS as f32;
        (self.inner() - self.sleeve_gap() * (cols - 1.)) / cols
    }
}

/// Which of the charts' genres and decades the library holds tracks to play, each in its
/// chart's order.
#[derive(Clone, Default)]
struct TrendPlays {
    genres: Vec<bool>,
    decades: Vec<bool>,
}

/// How much of the listening the page covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Level {
    /// Every year at once.
    All,
    Year,
    /// A month of the year showing, 1 for January.
    Month(u32),
    /// A week of the year showing, 0 for the one January 1 is in.
    Week(usize),
    Day(NaiveDate),
}

/// Where a click takes the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Go {
    All,
    Year(i32),
    /// A month of the year showing.
    Month(u32),
    Day(NaiveDate),
}

/// How a replayed stretch is queued.
#[derive(Clone)]
enum Replay {
    /// As it was heard, starting at the first listen inside the span given when there is one.
    Heard(Option<(i64, i64)>),
    /// Whoever it went to most first: these artists in this order, then the rest by their time.
    /// Each artist's listens stay as they were heard.
    TopFirst(Vec<String>),
}

/// The artists a week's replay opens with, in its top list's order.
fn week_lead(recap: &Recap, week: usize) -> Replay {
    let names = recap.week_tops.get(week).map(|top| {
        top.artists
            .iter()
            .map(|artist| artist.name.clone())
            .collect()
    });

    Replay::TopFirst(names.unwrap_or_default())
}

/// A day's listens as they were read, oldest first.
struct DayPage {
    date: NaiveDate,
    listens: Vec<DayListen>,
}

/// Which of the genres and artists on the page of every year the library holds tracks to play,
/// each in its chart's order.
#[derive(Clone, Default)]
struct LifePlays {
    genres: Vec<bool>,
    artists: Vec<bool>,
}

/// The genre band and the tick under the pointer on a stream, and where the pointer is inside
/// it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct GenreHover {
    band: usize,
    tick: usize,
    at: Point<Pixels>,
}

/// A stream of genres and what it needs to answer the pointer.
struct StreamAsk {
    title: SharedString,
    sub: SharedString,
    /// A band each: the genre and what's drawn of it at every tick.
    series: Vec<(SharedString, Vec<u64>)>,
    /// The time behind each drawn amount.
    times: Vec<Vec<u64>>,
    /// Whether the library holds tracks of each band's genre.
    held: Vec<bool>,
    /// What each tick is called in the tooltip.
    tick_names: Vec<SharedString>,
    /// The labels under the chart.
    labels: Vec<SharedString>,
    /// Where a click on each label takes the page, where it takes it anywhere.
    opens: Vec<Option<Go>>,
    /// What the tooltip's total runs over: the year, or every year.
    over: SharedString,
    hint: Option<SharedString>,
    /// A hint about what a click does, which the image leaves out.
    click_hint: Option<SharedString>,
}

/// The week and the day under the pointer on the ridge field, and where the pointer is inside
/// the field.
#[derive(Clone, Copy, Debug, PartialEq)]
struct RidgeHover {
    week: usize,
    day: usize,
    at: Point<Pixels>,
}

pub struct RecapWindow {
    state: AppState,
    /// Newest first.
    years: Vec<i32>,
    /// The year asked for. The latest year stands in until one is.
    year: Option<i32>,
    recap: Option<Arc<Recap>>,
    /// The charts read beside the year showing.
    trends: Option<Arc<YearTrends>>,
    trend_plays: TrendPlays,
    level: Level,
    lifetime: Option<Arc<Lifetime>>,
    /// The day last read for the day level.
    day: Option<Arc<DayPage>>,
    day_read: LibraryRead,
    life_plays: LifePlays,
    genre_hover: Option<GenreHover>,
    /// Where the genre stream was last laid out, in window coordinates.
    genre_bounds: Rc<Cell<Bounds<Pixels>>>,
    /// The habit pointed at, and where in the chart's box the pointer is.
    habit_hover: Option<(usize, Point<Pixels>)>,
    habit_bounds: Rc<Cell<Bounds<Pixels>>>,
    /// The breadth ring pointed at, and where in the block the pointer is.
    breadth_hover: Option<(usize, Point<Pixels>)>,
    /// The rings' own box, then the whole block's, which the tooltip keeps to.
    breadth_bounds: Rc<Cell<Bounds<Pixels>>>,
    breadth_field: Rc<Cell<Bounds<Pixels>>>,
    /// The band the stream's menu is for.
    genre_menu: Rc<Cell<Option<usize>>>,
    /// The edition the page is drawn in.
    style: Style,
    /// How the genre bands are coloured.
    colours: Colours,
    ridges: Arc<RidgeField>,
    ridge_hover: Option<RidgeHover>,
    /// Where the ridge field was last laid out, in window coordinates.
    ridge_bounds: Rc<Cell<Bounds<Pixels>>>,
    /// The scrolling part of the window, in window coordinates.
    view_bounds: Rc<Cell<Bounds<Pixels>>>,
    /// The ridge tooltip's height as last laid out, and the week it showed.
    tip_height: Rc<Cell<(usize, f32)>>,
    read: LibraryRead,
    /// When a read the user asked for began: the window's first, or another year's. A refresh
    /// of the year already showing lands without a wait.
    asked: Option<Instant>,
    _wait_wake: Option<Task<()>>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    /// Where the page sits under the window while the image is being drawn. None the rest of
    /// the time.
    shot: Option<Point<Pixels>>,
    /// The page's size at its design width, as the image's frames lay it out.
    shot_page: Rc<Cell<Size<Pixels>>>,
    /// The part of the window the page shows through in the image's frames.
    shot_area: Rc<Cell<Bounds<Pixels>>>,
    _history_changed: Subscription,
    _library_changed: Subscription,
    _thumbs_changed: Subscription,
    _portraits_changed: Subscription,
    /// The read of a span's listens to replay. A newer click replaces it.
    week_read: LibraryRead,
}

impl RecapWindow {
    fn new(
        state: AppState,
        year: Option<i32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        rox_panel_api::windows::on_close(window, cx, |window, _| {
            let frame = window.window_bounds().get_bounds();
            Settings::update(move |s| {
                let state = s.windows.recap.get_or_insert_with(Default::default);
                state.width = frame.size.width.into();
                state.height = frame.size.height.into();
            });
            true
        });

        let _history_changed = cx.subscribe(
            &state.history,
            |this: &mut Self, _, _: &HistoryEvent, cx| this.refresh(cx),
        );
        let _library_changed = cx.subscribe(
            &state.library,
            |this: &mut Self, _, event: &LibraryEvent, cx| {
                if matches!(event, LibraryEvent::Updated | LibraryEvent::PlaysReloaded) {
                    this.refresh(cx);
                }
            },
        );
        let _thumbs_changed = cx.observe(&state.thumbs, |_, _, cx| cx.notify());
        let _portraits_changed = cx.observe(&state.portraits, |_, _, cx| cx.notify());

        let focus = cx.focus_handle();
        window.focus(&focus);

        let saved = Settings::load().windows.recap.unwrap_or_default();
        let style = Style::from_key(&saved.style);
        let colours = Colours::from_key(&saved.colours);

        let mut this = RecapWindow {
            state,
            years: Vec::new(),
            year,
            recap: None,
            trends: None,
            trend_plays: TrendPlays::default(),
            level: Level::Year,
            lifetime: None,
            day: None,
            day_read: LibraryRead::default(),
            life_plays: LifePlays::default(),
            genre_hover: None,
            genre_bounds: Rc::default(),
            habit_hover: None,
            habit_bounds: Rc::default(),
            breadth_hover: None,
            breadth_bounds: Rc::default(),
            breadth_field: Rc::default(),
            genre_menu: Rc::default(),
            style,
            colours,
            ridges: Arc::default(),
            ridge_hover: None,
            ridge_bounds: Rc::default(),
            view_bounds: Rc::default(),
            tip_height: Rc::default(),
            read: LibraryRead::default(),
            asked: None,
            _wait_wake: None,
            focus,
            scroll: ScrollHandle::new(),
            shot: None,
            shot_page: Rc::default(),
            shot_area: Rc::default(),
            _history_changed,
            _library_changed,
            _thumbs_changed,
            _portraits_changed,
            week_read: LibraryRead::default(),
        };
        this.ask(cx);
        this
    }

    fn show(&mut self, year: i32, cx: &mut Context<Self>) {
        let loaded = self.year == Some(year) && self.recap.as_ref().is_some_and(|r| r.year == year);
        if loaded && self.level == Level::Year {
            return;
        }

        // A month or a day keeps its year's read current, so coming back up needs no read.
        // The page of every year reads in the year's place, so coming back from there does.
        let fresh = loaded && self.level != Level::All;

        self.level = Level::Year;
        self.year = Some(year);
        self.turn(cx);
        if !fresh {
            self.ask(cx);
        }
    }

    /// Shows every year at once.
    fn show_all(&mut self, cx: &mut Context<Self>) {
        if self.level == Level::All {
            return;
        }

        self.level = Level::All;
        self.turn(cx);
        self.ask(cx);
    }

    /// Shows a month of the year showing. It's drawn from that year's read.
    fn show_month(&mut self, month: u32, cx: &mut Context<Self>) {
        if self.level == Level::Month(month) || !(1..=12).contains(&month) {
            return;
        }

        let from_all = self.level == Level::All;
        self.level = Level::Month(month);
        self.turn(cx);
        if from_all {
            self.ask(cx);
        }
    }

    /// Shows a week of the year showing. It's drawn from that year's read, as a month is.
    fn show_week(&mut self, week: usize, cx: &mut Context<Self>) {
        let held = self
            .shown_year()
            .is_some_and(|year| week_span(year, week).is_some());
        if self.level == Level::Week(week) || !held {
            return;
        }

        let from_all = self.level == Level::All;
        self.level = Level::Week(week);
        self.turn(cx);
        if from_all {
            self.ask(cx);
        }
    }

    fn show_day(&mut self, date: NaiveDate, cx: &mut Context<Self>) {
        if self.level == Level::Day(date) {
            return;
        }

        let from_all = self.level == Level::All;
        self.level = Level::Day(date);
        self.turn(cx);

        if from_all || self.shown_year() != Some(date.year()) {
            self.year = Some(date.year());
            self.ask(cx);
        }
        self.read_day(cx);
    }

    /// Turns to a stretch another window asked for, in whichever year it's in.
    fn jump(&mut self, to: Show, cx: &mut Context<Self>) {
        match to {
            Show::All => self.show_all(cx),

            Show::Year(year) => self.show(year, cx),

            Show::Month(year, month) if (1..=12).contains(&month) => {
                let loaded = self.shown_year() == Some(year) && self.level != Level::All;
                if loaded {
                    return self.show_month(month, cx);
                }

                self.year = Some(year);
                self.level = Level::Month(month);
                self.turn(cx);
                self.ask(cx);
            }

            Show::Month(..) => {}

            Show::Week(date) => {
                let loaded = self.shown_year() == Some(date.year()) && self.level != Level::All;
                if loaded {
                    return self.show_week(week_of(date), cx);
                }

                self.year = Some(date.year());
                self.level = Level::Week(week_of(date));
                self.turn(cx);
                self.ask(cx);
            }

            Show::Day(date) => self.show_day(date, cx),
        }
    }

    fn go(&mut self, to: Go, cx: &mut Context<Self>) {
        match to {
            Go::All => self.show_all(cx),
            Go::Year(year) => self.show(year, cx),
            Go::Month(month) => self.show_month(month, cx),
            Go::Day(date) => self.show_day(date, cx),
        }
    }

    /// The stretch the page covers, as another window would ask for it.
    fn showing(&self) -> Option<Show> {
        match self.level {
            Level::All => Some(Show::All),
            Level::Year => self.shown_year().map(Show::Year),
            Level::Month(month) => self.shown_year().map(|year| Show::Month(year, month)),
            Level::Week(week) => self
                .shown_year()
                .and_then(|year| week_span(year, week))
                .map(|(from, _)| Show::Week(from)),
            Level::Day(date) => Some(Show::Day(date)),
        }
    }

    /// The year the page is in.
    fn shown_year(&self) -> Option<i32> {
        self.recap.as_ref().map(|r| r.year).or(self.year)
    }

    /// Starts the page just picked from its top, with nothing pointed at.
    fn turn(&mut self, cx: &mut Context<Self>) {
        self.scroll.set_offset(point(px(0.), px(0.)));
        self.ridge_hover = None;
        self.genre_hover = None;
        self.habit_hover = None;
        self.breadth_hover = None;
        self.genre_menu.set(None);
        cx.notify();
    }

    /// Reads the listens of the day showing.
    fn read_day(&mut self, cx: &mut Context<Self>) {
        let Level::Day(date) = self.level else {
            return;
        };
        let library = self.state.library.clone();

        self.day_read.read(
            &library,
            "recap day",
            cx,
            |this| &mut this.day_read,
            move |conn| trends::day_listens(conn, date, &chrono::Local),
            move |this, listens, cx| {
                this.day = Some(Arc::new(DayPage { date, listens }));
                cx.notify();
            },
        );
    }

    /// Turns the page to another style and keeps it for the next time the window opens.
    fn set_style(&mut self, style: Style, cx: &mut Context<Self>) {
        if self.style == style {
            return;
        }

        self.style = style;
        Settings::update(move |s| {
            s.windows.recap.get_or_insert_with(Default::default).style = style.key().to_string();
        });

        // The ridge field is laid out for the way it's drawn.
        let lines = self
            .recap
            .as_ref()
            .map(|recap| ridge_lines(&recap.weeks))
            .unwrap_or_default();
        self.ridges = Arc::new(RidgeField::new(&lines, style.draw()));
        self.ridge_hover = None;
        cx.notify();
    }

    fn set_colours(&mut self, colours: Colours, cx: &mut Context<Self>) {
        if self.colours == colours {
            return;
        }

        self.colours = colours;
        Settings::update(move |s| {
            s.windows.recap.get_or_insert_with(Default::default).colours =
                colours.key().to_string();
        });
        cx.notify();
    }

    /// Reads for something the user asked for, with the wait shown if it runs long.
    fn ask(&mut self, cx: &mut Context<Self>) {
        self.asked = Some(Instant::now());
        self.refresh(cx);

        self._wait_wake = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HOLD_BACK).await;
            this.update(cx, |_, cx| cx.notify()).ok();
        }));
    }

    /// Whether to draw the wait. A read that fails lands nothing, so the wait goes by the read
    /// and not by what it brought.
    fn waiting(&self) -> bool {
        let pending = self.read.reading() || !self.read.landed();

        spin::wait_shows(self.asked.map(|since| since.elapsed()), pending)
    }

    /// Steps to the year, month, week or day before or after the one showing. Years go in the
    /// order they run, and the rest stay inside their year.
    fn step(&mut self, older: bool, cx: &mut Context<Self>) {
        match self.level {
            Level::All => return,

            Level::Year => {}

            Level::Month(month) => {
                let next = if older { month - 1 } else { month + 1 };
                return self.show_month(next, cx);
            }

            Level::Week(week) => {
                let next = match older {
                    true => week.checked_sub(1),
                    false => Some(week + 1),
                };
                if let Some(next) = next {
                    self.show_week(next, cx);
                }
                return;
            }

            Level::Day(date) => {
                let next = if older {
                    date.pred_opt()
                } else {
                    date.succ_opt()
                };
                if let Some(next) = next.filter(|next| next.year() == date.year()) {
                    self.show_day(next, cx);
                }
                return;
            }
        }

        let Some(showing) = self.recap.as_ref().map(|r| r.year) else {
            return;
        };
        let Some(at) = self.years.iter().position(|&y| y == showing) else {
            return;
        };

        let next = if older {
            self.years.get(at + 1)
        } else {
            at.checked_sub(1).and_then(|at| self.years.get(at))
        };
        if let Some(&year) = next {
            self.show(year, cx);
        }
    }

    /// Reads every year. It shares the year's read, so whichever page was asked for last is the
    /// one that lands.
    fn refresh_all(&mut self, cx: &mut Context<Self>) {
        let ask = TrendsAsk {
            genres: GENRES,
            artists: LIFELINES,
            fold: rox_core::settings::fold_case(),
        };
        let library = self.state.library.clone();
        let streams = rox_services::sources::streams();

        self.read.read(
            &library,
            "recap-all",
            cx,
            |this| &mut this.read,
            move |conn| {
                let life = trends::lifetime(conn, &chrono::Local, &ask)?;

                let held = |by: Rollup, name: &str| {
                    listens::tracks_for_name(conn, by, name, 1, ask.fold, &streams)
                        .map(|found| found.is_some())
                };
                let plays = LifePlays {
                    genres: life
                        .genre_years
                        .iter()
                        .map(|genre| held(Rollup::Genre, &genre.name))
                        .collect::<rox_library::rusqlite::Result<_>>()?,
                    artists: life
                        .lifelines
                        .iter()
                        .map(|artist| held(Rollup::Artist, &artist.name))
                        .collect::<rox_library::rusqlite::Result<_>>()?,
                };
                Ok((life, plays))
            },
            |this, (life, plays), _| {
                this.asked = None;
                this.years = life.years.iter().map(|year| year.year).collect();
                this.lifetime = Some(Arc::new(life));
                this.life_plays = plays;
                this.genre_hover = None;
                this.genre_menu.set(None);
            },
        );
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.level == Level::All {
            return self.refresh_all(cx);
        }
        self.read_day(cx);

        let want = self.year;
        let ask = RecapAsk {
            names: TOP,
            songs: 0,
            fold: rox_core::settings::fold_case(),
            streams: rox_services::sources::streams(),
        };
        let trends_ask = TrendsAsk {
            genres: GENRES,
            artists: ERA_LANES,
            fold: ask.fold,
        };
        let library = self.state.library.clone();

        self.read.read(
            &library,
            "recap",
            cx,
            |this| &mut this.read,
            move |conn| {
                let years = recap::years(conn, &chrono::Local)?;
                let year = want
                    .filter(|year| years.contains(year))
                    .or(years.first().copied());

                let recap = match year {
                    Some(year) => recap::recap(conn, year, &chrono::Local, &ask)?,
                    None => None,
                };
                let trends = match &recap {
                    Some(recap) => Some(trends::year_trends(
                        conn,
                        recap,
                        &chrono::Local,
                        &trends_ask,
                    )?),
                    None => None,
                };

                // Whether there's anything to play is asked once here, off the main thread,
                // and not per row every time the page draws.
                let any =
                    |ids: rox_library::rusqlite::Result<Vec<i64>>| ids.map(|ids| !ids.is_empty());
                let plays = match &trends {
                    Some(trends) => TrendPlays {
                        genres: trends
                            .genre_months
                            .iter()
                            .map(|genre| {
                                let (by, name) = (Rollup::Genre, &genre.name);
                                listens::tracks_for_name(conn, by, name, 1, ask.fold, &ask.streams)
                                    .map(|found| found.is_some())
                            })
                            .collect::<rox_library::rusqlite::Result<_>>()?,
                        decades: trends
                            .decades
                            .iter()
                            .map(|&(decade, _)| any(listens::ids_for_decade(conn, decade, 1)))
                            .collect::<rox_library::rusqlite::Result<_>>()?,
                    },
                    None => TrendPlays::default(),
                };
                Ok((years, recap, trends, plays))
            },
            |this, (years, recap, trends, plays), _| {
                let lines = recap
                    .as_ref()
                    .map(|recap| ridge_lines(&recap.weeks))
                    .unwrap_or_default();
                this.ridges = Arc::new(RidgeField::new(&lines, this.style.draw()));
                this.ridge_hover = None;
                this.asked = None;
                this.years = years;
                this.recap = recap.map(Arc::new);
                this.trends = trends.map(Arc::new);
                this.trend_plays = plays;
                this.genre_hover = None;
                this.genre_menu.set(None);
            },
        );
    }

    fn cover(&self, path: &str, cx: &mut Context<Self>) -> Option<Arc<Image>> {
        if path.is_empty() {
            return None;
        }

        match self
            .state
            .thumbs
            .update(cx, |thumbs, cx| thumbs.get(Path::new(path), cx))
        {
            Thumb::Ready(image) => Some(image),
            _ => None,
        }
    }

    fn portrait(&self, name: &str, cx: &mut Context<Self>) -> Option<Arc<Image>> {
        self.state
            .portraits
            .update(cx, |portraits, cx| portraits.get(name, cx))
    }

    fn toolbar(&self, layout: Layout, cx: &mut Context<Self>) -> Div {
        let all = self.level == Level::All;
        let showing = self.recap.as_ref().map(|r| r.year).filter(|_| !all);
        // The export is of what the page covers, and there's none with nothing listened to.
        let exports = self
            .showing()
            .filter(|_| !self.years.is_empty())
            .map(|show| (show, page_name(show)));
        let label: SharedString = match all {
            true => rox_i18n::t!("recap-all-years"),
            false => showing.map(|y| y.to_string()).unwrap_or_default().into(),
        };
        let years = self.years.clone();
        let weak = cx.entity().downgrade();
        // Below the full layout the bar has room for a year, or most of "All Years", and
        // little else beside its buttons.
        let picker_w = match layout.cards {
            4 => 132.,
            _ => 96.,
        };

        let picker = settings_ui::select_field("recap-year", label, years.is_empty())
            .w(px(picker_w))
            .dropdown_menu(move |mut menu, _, _| {
                let every = weak.clone();
                menu = menu
                    .item(
                        PopupMenuItem::new(rox_i18n::t!("recap-all-years"))
                            .checked(all)
                            .on_click(move |_, _, cx| {
                                every.update(cx, |this, cx| this.show_all(cx)).ok();
                            }),
                    )
                    .separator();

                for &year in &years {
                    let weak = weak.clone();
                    menu = menu.item(
                        PopupMenuItem::new(year.to_string())
                            .checked(showing == Some(year))
                            .on_click(move |_, _, cx| {
                                weak.update(cx, |this, cx| this.show(year, cx)).ok();
                            }),
                    );
                }

                menu
            });

        // The select is drawn at the control height, so the buttons beside it take it too.
        div()
            .flex()
            .flex_row()
            .flex_none()
            .items_center()
            .gap(tokens::SPACE_SM)
            .px(tokens::SPACE_MD)
            .py(tokens::SPACE_SM)
            .border_b_1()
            .border_color(palette::border())
            .bg(palette::bg_elevated())
            .child(plate::mono_label().child(rox_i18n::t!("recap-year-label")))
            .child(picker)
            .child(div().flex_1())
            .child(
                crate::stats_window::bar_button(
                    "recap-open-stats",
                    icons::CHART_PIE,
                    rox_i18n::t!("stats-open"),
                    false,
                    cx.listener(|this, _, _, cx| {
                        if let Some(show) = this.showing() {
                            crate::stats_window::open_on(this.state.clone(), show, cx);
                        }
                    }),
                )
                .h(tokens::CONTROL_H),
            )
            .child(self.style_button(layout, cx))
            .child(self.image_button(
                "recap-copy-image",
                rox_i18n::t!("recap-copy"),
                icons::COPY,
                Then::Copy,
                layout,
                cx,
            ))
            .child(self.image_button(
                "recap-save-image",
                rox_i18n::t!("recap-save"),
                icons::DOWNLOAD,
                Then::Save,
                layout,
                cx,
            ))
            .child(
                crate::stats_window::page_export_button(self.state.clone(), exports)
                    .h(tokens::CONTROL_H),
            )
    }

    /// The menu of styles. Below the full layout it's the icon alone, and the menu's heading
    /// names it.
    fn style_button(&self, layout: Layout, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let weak = cx.entity().downgrade();
        let picked = self.style;
        let colours = self.colours;
        let label = match layout.cards < 4 {
            true => SharedString::default(),
            false => rox_i18n::t!("recap-style"),
        };

        settings_ui::menu_button("recap-style", label, icons::PALETTE)
            .h(tokens::CONTROL_H)
            .dropdown_menu(move |mut menu, _, _| {
                menu = menu.label(rox_i18n::t!("recap-style"));

                for style in Style::ALL {
                    let weak = weak.clone();
                    menu = menu.item(
                        PopupMenuItem::new(style.label())
                            .checked(picked == style)
                            .on_click(move |_, _, cx| {
                                weak.update(cx, |this, cx| this.set_style(style, cx)).ok();
                            }),
                    );
                }

                menu = menu.separator().label(rox_i18n::t!("recap-colours"));
                for choice in Colours::ALL {
                    let weak = weak.clone();
                    menu = menu.item(
                        PopupMenuItem::new(choice.label())
                            .checked(colours == choice)
                            .on_click(move |_, _, cx| {
                                weak.update(cx, |this, cx| this.set_colours(choice, cx))
                                    .ok();
                            }),
                    );
                }

                menu
            })
    }

    /// A button that draws the page as an image. Below the full layout it's the icon alone,
    /// named by its tooltip: two worded buttons outgrow a narrow bar in the longer languages.
    fn image_button(
        &self,
        id: &'static str,
        label: SharedString,
        icon: &'static str,
        then: Then,
        layout: Layout,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let inert = !self.can_export();
        let on_click = cx.listener(move |this, _, window, cx| this.export(then, window, cx));

        if layout.cards < 4 {
            return crate::stats_window::bar_button(id, icon, label, inert, on_click)
                .h(tokens::CONTROL_H)
                .into_any_element();
        }

        settings_ui::small_button(label, icon, inert, on_click)
            .h(tokens::CONTROL_H)
            .into_any_element()
    }

    fn can_export(&self) -> bool {
        let page = match self.level {
            Level::All => self.lifetime.is_some(),
            Level::Day(date) => {
                self.recap.is_some() && self.day.as_ref().is_some_and(|day| day.date == date)
            }
            Level::Year | Level::Month(_) | Level::Week(_) => self.recap.is_some(),
        };

        self.shot.is_none() && page && self.read.landed()
    }

    /// Draws the whole page into one image, then copies or saves it. The frames it's drawn from
    /// are read back and never presented, so the window shows the page as it was throughout.
    fn export(&mut self, then: Then, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_export() {
            return;
        }

        let span = match (self.level, &self.recap) {
            (Level::All, _) => "all-years".to_string(),
            (Level::Year, Some(recap)) => recap.year.to_string(),
            (Level::Month(month), Some(recap)) => format!("{}-{month:02}", recap.year),
            (Level::Week(week), Some(recap)) => match week_span(recap.year, week) {
                Some((from, to)) => format!("{from}-to-{to}"),
                None => return,
            },
            (Level::Day(date), Some(_)) => date.to_string(),
            (_, None) => return,
        };
        let name = recap_image::file_name(&span);

        self.shot = Some(point(px(0.), px(0.)));
        toast::hold(window, true, cx);
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let drawn = draw_page(&this, cx).await;

            let restored = this.update_in(cx, |this, window, cx| {
                this.shot = None;
                window.set_scale_boost(1.0);
                toast::hold(window, false, cx);
                cx.notify();
            });
            if restored.is_err() {
                return;
            }

            let png = match drawn {
                Ok(image) => {
                    cx.background_executor()
                        .spawn(async move { recap_image::encode_png(&image) })
                        .await
                }
                Err(e) => Err(e),
            };

            this.update_in(cx, |_, window, cx| match png {
                Ok(png) => deliver(then, name, png, window, cx),
                Err(e) => {
                    log::warn!("recap: image: {e}");
                    Toast::new(Tone::Bad, rox_i18n::t!("recap-image-failed", error = e))
                        .show(window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// The whole page. `on_screen` is false for the image, which leaves out the hover and what
    /// only makes sense with a pointer.
    fn page(
        &self,
        recap: &Recap,
        sheet: &Sheet,
        layout: Layout,
        on_screen: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let time = round_time(recap.total);
        let headline = rox_i18n::t!(
            "recap-headline",
            year = recap.year.to_string(),
            time = time.clone()
        );
        let plays = rox_i18n::t!("stats-plays-count", count = recap.plays);
        let masthead = masthead(
            on_screen.then(|| self.crumbs(cx)),
            recap.year.to_string(),
            (&headline, &time),
            recap.total,
            plays,
            layout.scale,
            self.style,
        );

        let mut page = div()
            .w(px(layout.width))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(28.))
            .p(px(layout.pad))
            .child(masthead)
            .child(self.ridge_block(recap, on_screen, cx))
            .child(self.calendar_cards(recap, layout, on_screen, cx))
            .child(self.discovery_cards(recap, layout));

        // A refresh lands both reads together, so the charts are always the showing year's.
        if let Some(trends) = self.trends.clone().filter(|t| t.year == recap.year) {
            page = self.trend_sections(page, recap, &trends, sheet, layout, on_screen, cx);
        }

        if !recap.albums.is_empty() {
            page = page.child(self.sleeves(recap, layout, on_screen, cx));
        }

        let artists = self.name_list(
            rox_i18n::t_static("stats-section-top-artists"),
            &recap.artists,
            true,
            on_screen.then_some((Rollup::Artist, recap.playable.artists.as_slice())),
            cx,
        );
        let tracks = self.track_list(recap, on_screen, cx);
        page = page.child(two_up(artists, tracks, layout.stacked));

        let playlists = (!recap.playlists.is_empty()).then(|| {
            self.name_list(
                rox_i18n::t_static("stats-section-top-playlists"),
                &recap.playlists,
                false,
                None,
                cx,
            )
        });
        let stations = (!recap.stations.is_empty()).then(|| station_list(recap));
        let mut rest = playlists.into_iter().chain(stations);
        if let Some(first) = rest.next() {
            let second = rest.next().unwrap_or_else(|| div().into_any_element());
            page = page.child(two_up(first, second, layout.stacked));
        }

        page
    }

    /// The ridge field with its caption. On screen, pointing at it picks out a week.
    fn ridge_block(&self, recap: &Recap, on_screen: bool, cx: &mut Context<Self>) -> Div {
        let hover = self.ridge_hover.filter(|_| on_screen);
        let field = ridge_field(
            self.ridges.clone(),
            recap.year,
            hover.map(|h| (h.week, h.day)),
        );

        let chart: AnyElement = match on_screen {
            false => field,

            true => {
                let measured = self.ridge_bounds.clone();
                let bounds = self.ridge_bounds.clone();
                div()
                    .id("recap-ridges")
                    .relative()
                    .child(field)
                    .child(
                        canvas(move |b, _, _| measured.set(b), |_, _, _, _| {})
                            .absolute()
                            .inset_0(),
                    )
                    .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                        let b = bounds.get();
                        let at = event.position - b.origin;
                        let picked = this.ridges.pick(
                            f32::from(at.x),
                            f32::from(at.y),
                            f32::from(b.size.width),
                            f32::from(b.size.height),
                        );

                        let next = picked.map(|(week, day)| RidgeHover { week, day, at });
                        if next != this.ridge_hover {
                            this.ridge_hover = next;
                            cx.notify();
                        }
                    }))
                    .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                        if !*hovered && this.ridge_hover.take().is_some() {
                            cx.notify();
                        }
                    }))
                    .when(hover.is_some_and(|h| heard_in(recap, h.week)), |d| {
                        d.cursor_pointer()
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.open_week(cx)))
                    .when_some(hover, |d, hover| d.child(self.ridge_tip(recap, hover, cx)))
                    .into_any_element()
            }
        };

        // A grid has rows where the others have lines.
        let (caption, hint) = match self.style.draw() {
            Draw::Block => (
                rox_i18n::t!("recap-ridges-rows"),
                rox_i18n::t!("recap-ridges-rows-hint"),
            ),

            _ => (
                rox_i18n::t!("recap-ridges"),
                rox_i18n::t!("recap-ridges-hint"),
            ),
        };

        div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_XS)
            .child(chart)
            .child(match on_screen {
                // The image has nothing to hover, so it spells the chart out.
                false => plate::mono_label().child(caption).into_any_element(),

                true => {
                    let label = div()
                        .id("recap-ridges-about")
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(tokens::SPACE_XS)
                        .child(
                            svg()
                                .path(icons::INFO)
                                .size(px(12.))
                                .flex_none()
                                .text_color(palette::text_muted()),
                        )
                        .child(plate::mono_label().child(rox_i18n::t!("recap-weeks")))
                        .tooltip(move |window, cx| {
                            let (caption, hint) = (caption.clone(), hint.clone());
                            let width = px(TIP_W).min(window.viewport_size().width * 0.8);

                            // A set width, since text under a cap is measured unwrapped.
                            Tooltip::element(move |_, _| {
                                div()
                                    .w(width)
                                    .flex()
                                    .flex_col()
                                    .gap(tokens::SPACE_SM)
                                    .child(caption.clone())
                                    .child(hint.clone())
                            })
                            .build(window, cx)
                        });

                    div().flex().flex_row().child(label).into_any_element()
                }
            })
    }

    fn calendar_cards(
        &self,
        recap: &Recap,
        layout: Layout,
        on_screen: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let month = recap.busiest_month().map(|(ix, ms)| {
            let card = card(
                self.style,
                rox_i18n::t!("recap-card-month"),
                rox_i18n::format::format_month(ix as u8 + 1),
                fmt_listened(ms),
            )
            .child(mini_bars(&recap.months, ix, self.style.draw()));

            match on_screen {
                true => self.opening(card, "recap-open-month", Go::Month(ix as u32 + 1), cx),
                false => card,
            }
        });

        let weekday = recap.busiest_weekday().map(|(ix, ms)| {
            card(
                self.style,
                rox_i18n::t!("recap-card-weekday"),
                rox_i18n::format::format_weekday(ix as u8),
                fmt_listened(ms),
            )
            .child(mini_bars(&recap.weekdays, ix, self.style.draw()))
        });

        let hour = recap.busiest_hour().map(|(ix, ms)| {
            card(
                self.style,
                rox_i18n::t!("recap-card-hour"),
                rox_i18n::format::format_hour(ix as u8),
                fmt_listened(ms),
            )
            .child(mini_bars(&recap.hours, ix, self.style.draw()))
        });

        // The page is one year, so the day goes without it and fits the narrowest card.
        let day = recap.longest_day().map(|(date, ms)| {
            let ix = date.ordinal0() as usize;
            let card = card(
                self.style,
                rox_i18n::t!("recap-card-day"),
                rox_i18n::format::format_month_day(
                    date.year(),
                    date.month() as u8,
                    date.day() as u8,
                ),
                fmt_listened(ms),
            )
            .child(mini_bars(&weekly(&recap.days), ix / 7, self.style.draw()));

            match on_screen {
                true => self.opening(card, "recap-open-day", Go::Day(date), cx),
                false => card,
            }
        });

        let cards = [month, weekday, hour, day].into_iter().flatten().collect();
        card_rows(cards, layout.cards)
    }

    /// A card that opens another page on a click. An arrow shows in its corner while the
    /// pointer is on it.
    fn opening(&self, card: Div, id: &'static str, to: Go, cx: &mut Context<Self>) -> Div {
        card.relative()
            .group(id)
            .child(
                div()
                    .absolute()
                    .top(tokens::SPACE_MD)
                    .right(tokens::SPACE_MD)
                    .opacity(0.)
                    .group_hover(id, |s| s.opacity(1.))
                    .child(
                        svg()
                            .path(icons::ARROW_RIGHT)
                            .size(px(12.))
                            .text_color(palette::text_muted()),
                    ),
            )
            .child(
                div()
                    .id(id)
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| this.go(to, cx))),
            )
    }

    fn discovery_cards(&self, recap: &Recap, layout: Layout) -> Div {
        let first = &recap.first;
        let newcomers = first
            .top_artists
            .iter()
            .take(3)
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>()
            .join(", ");

        let heard = card(
            self.style,
            rox_i18n::t!("recap-card-new"),
            rox_i18n::t!("recap-new-songs", count = first.songs).to_string(),
            rox_i18n::t!("recap-new-artists", count = first.artists).to_string(),
        )
        .when(!newcomers.is_empty(), |d| {
            d.child(
                div()
                    .text_xs()
                    .text_color(palette::text_secondary())
                    .truncate()
                    .child(SharedString::from(newcomers)),
            )
        });

        let share = match recap.total {
            0 => 0.,
            total => recap.measured as f64 / total as f64,
        };
        let split = card(
            self.style,
            rox_i18n::t!("recap-card-measured"),
            rox_i18n::format::format_percent((share * 100.).round()),
            rox_i18n::t!("recap-measured", time = fmt_listened(recap.measured)).to_string(),
        )
        .child(
            div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(rox_i18n::t!(
                    "recap-estimated",
                    time = fmt_listened(recap.estimated())
                )),
        )
        .child(split_bar(share as f32));

        card_rows(vec![heard, split], layout.cards.min(2))
    }

    /// The top albums as sleeves. On screen, an album the library holds plays on a click and
    /// has the album menu on a right press.
    fn sleeves(
        &self,
        recap: &Recap,
        layout: Layout,
        on_screen: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let albums = &recap.albums;
        let gap = layout.sleeve_gap();
        let side = layout.sleeve_side();

        let mut grid = div().flex().flex_col().gap(px(18. * layout.scale));
        for (lane, chunk) in albums[..sleeve_count(albums.len())]
            .chunks(SLEEVE_COLS)
            .enumerate()
        {
            let mut row = div().flex().flex_row().gap(px(gap));
            for (col, album) in chunk.iter().enumerate() {
                let ix = lane * SLEEVE_COLS + col;
                let art = self.cover(&album.art, cx);
                let playable = on_screen && recap.playable.albums.get(ix) == Some(&true);
                let face = sleeve(ix, album, art, side, playable, self.style);

                row = match playable {
                    false => row.child(face),

                    true => {
                        let name = album.name.clone();
                        let face = face
                            .id(("recap-album", ix))
                            .group(SLEEVE_GROUP)
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                listen_play::play_name(&this.state, Rollup::Album, &name, cx);
                            }));

                        row.child(div().id(("recap-album-menu", ix)).child(
                            listen_play::with_name_menu(
                                face,
                                self.state.clone(),
                                Rollup::Album,
                                album.name.clone(),
                            ),
                        ))
                    }
                };
            }
            grid = grid.child(row);
        }

        list_block(rox_i18n::t_static("stats-section-top-albums"), grid)
    }

    /// A list of names. With `play`, a row whose flag is set plays that name on a click and has
    /// its menu on a right press.
    fn name_list(
        &self,
        label: &'static str,
        rows: &[NamePlays],
        portraits: bool,
        play: Option<(Rollup, &[bool])>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut body = div().flex().flex_col().gap(px(6.));
        for (ix, row) in rows.iter().take(LIST_ROWS).enumerate() {
            let art = match portraits {
                true => self
                    .portrait(&row.name, cx)
                    .or_else(|| self.cover(&row.art, cx)),
                false => self.cover(&row.art, cx),
            };
            let by = play
                .filter(|(_, flags)| flags.get(ix) == Some(&true))
                .map(|(by, _)| by);
            let line = list_row(
                ix,
                small_art(art, portraits, &row.name),
                row.name.clone(),
                row.sub.clone(),
                row.plays,
                by.is_some(),
            );

            body = match by {
                None => body.child(line),

                Some(by) => {
                    let name = row.name.clone();
                    let line = line
                        .id(("recap-name", ix))
                        .group(ROW_GROUP)
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            listen_play::play_name(&this.state, by, &name, cx);
                        }));

                    body.child(div().id((label, ix)).child(listen_play::with_name_menu(
                        line,
                        self.state.clone(),
                        by,
                        row.name.clone(),
                    )))
                }
            };
        }

        list_block(label, body).into_any_element()
    }

    /// The top songs. On screen, a song the library holds plays on a click, the list queued
    /// around it, and every song has the stats window's menu.
    fn track_list(&self, recap: &Recap, on_screen: bool, cx: &mut Context<Self>) -> AnyElement {
        let mut body = div().flex().flex_col().gap(px(6.));
        for (ix, row) in shown_songs(recap).iter().enumerate() {
            let art = self.cover(&row.path, cx);
            let playable = on_screen && recap.playable.tracks.get(ix) == Some(&true);
            let line = list_row(
                ix,
                small_art(art, false, &row.title),
                row.title.clone(),
                row.artist.clone(),
                row.plays,
                playable,
            );

            if !on_screen {
                body = body.child(line);
                continue;
            }

            let line = line.id(("recap-song", ix)).when(playable, |d| {
                d.group(ROW_GROUP)
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| this.play_song(ix, cx)))
            });
            body = body.child(
                div()
                    .id(("recap-song-menu", ix))
                    .child(self.song_menu(ix, line, cx)),
            );
        }

        list_block(rox_i18n::t_static("stats-section-top-tracks"), body).into_any_element()
    }

    /// Plays the shown songs from `ix`, as the stats window plays its top songs.
    fn play_song(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(recap) = self.recap.clone() else {
            return;
        };

        let rows = shown_songs(&recap);
        let files = listen_play::local_files(self.state.library.read(cx), rows);
        listen_play::play_rows(&self.state, rows, &files, ix, cx);
    }

    /// The stats window's song menu on one row, read from the library when it opens.
    fn song_menu(
        &self,
        ix: usize,
        line: gpui::Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let weak = cx.entity().downgrade();

        line.context_menu(move |menu: PopupMenu, window, cx| {
            let Some(this) = weak.upgrade() else {
                return menu;
            };
            let (state, recap) = {
                let this = this.read(cx);
                (this.state.clone(), this.recap.clone())
            };
            let Some(recap) = recap else {
                return menu;
            };

            let files = listen_play::local_files(state.library.read(cx), shown_songs(&recap));
            let Some(target) = MenuTarget::at(shown_songs(&recap), &files, ix) else {
                return menu;
            };

            let played = target.clone();
            listen_play::track_menu(menu, state.clone(), target, window, cx, move |_, cx| {
                let rows = shown_songs(&recap);
                listen_play::play_target(&state, TrackList::Top, &played, rows, &files, cx);
            })
        })
    }
}

/// The songs the page lists, the ones a click queues.
fn shown_songs(recap: &Recap) -> &[TrackPlays] {
    &recap.tracks[..recap.tracks.len().min(LIST_ROWS)]
}

/// The headline with its phrase on a line of its own, larger and in the accent, as the site sets
/// its hero. A translation that doesn't carry the phrase draws as one plain heading.
fn headline_block(text: &str, phrase: &str, scale: f32, style: Style) -> Div {
    let scale = scale * style.type_scale();
    let (headline, phrase_size) = (HEADLINE_SIZE * scale, PHRASE_SIZE * scale);
    let Some(at) = text.find(phrase).filter(|_| !phrase.is_empty()) else {
        return style
            .heading(text.to_string(), None)
            .text_size(px(headline));
    };

    let lead = text[..at].trim();
    let tail = text[at + phrase.len()..].trim();
    let plain = |line: &str| {
        style
            .heading(line.to_string(), None)
            .text_size(px(headline))
    };

    div()
        .flex()
        .flex_col()
        .when(!lead.is_empty(), |d| d.child(plain(lead)))
        .child(
            style
                .heading(phrase.to_string(), Some(phrase))
                .text_size(px(phrase_size)),
        )
        .when(!tail.is_empty(), |d| d.child(plain(tail)))
}

/// The top of a page: the way up from it (the window's name where there's none), what it
/// covers, the headline with its time as the coloured phrase, and a note under it. Across
/// from the note goes the same time in days, months or years, once it comes to a day.
fn masthead(
    lead: Option<Div>,
    covers: String,
    (headline, time): (&str, &str),
    total_ms: u64,
    note: SharedString,
    scale: f32,
    style: Style,
) -> Div {
    let lead = lead.unwrap_or_else(|| plate::mono_label().child(rox_i18n::t!("recap-open")));

    div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .child(plate::rule())
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(tokens::SPACE_SM)
                .child(lead)
                .child(
                    plate::mono_label()
                        .flex_none()
                        .child(SharedString::from(covers)),
                ),
        )
        .child(headline_block(headline, time, scale, style).pt(tokens::SPACE_SM))
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_x(tokens::SPACE_MD)
                .gap_y(px(2.))
                .child(plate::mono_label().child(note))
                .children(in_longer_units(total_ms).map(|span| {
                    plate::mono_label()
                        .flex_none()
                        .child(rox_i18n::t!("recap-thats", span = span))
                })),
        )
}

/// A small button that replays what was heard over a span.
fn replay_button(
    id: impl Into<ElementId>,
    label: SharedString,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> gpui::Stateful<Div> {
    // The page's own text colour, so the button reads on a sheet that is the accent all over.
    let ink = palette::text_bright();
    let hot = palette::alpha(ink, 0x38);

    div()
        .id(id)
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(4.))
        .px(px(6.))
        .py(px(2.))
        .rounded(tokens::RADIUS)
        .cursor_pointer()
        .bg(palette::alpha(ink, 0x1c))
        .hover(move |s| s.bg(hot))
        .child(svg().path(icons::PLAY).size(px(10.)).text_color(ink))
        .child(plate::mono_label().text_color(ink).child(label))
        .on_click(on_click)
}

/// The first day of a month of a year, and how many days the month has.
fn month_span(year: i32, month: u32) -> Option<(NaiveDate, usize)> {
    let first = NaiveDate::from_ymd_opt(year, month, 1)?;
    let next = match month {
        12 => NaiveDate::from_ymd_opt(year + 1, 1, 1),
        _ => NaiveDate::from_ymd_opt(year, month + 1, 1),
    }?;

    Some((first, (next - first).num_days() as usize))
}

/// The weeks of a year, out of `weeks` of them, that have a day in the month. A week that
/// straddles two months is in both.
fn month_weeks(year: i32, month: u32, weeks: usize) -> Vec<usize> {
    (0..weeks)
        .filter(|&week| {
            week_span(year, week)
                .is_some_and(|(from, to)| from.month() == month || to.month() == month)
        })
        .collect()
}

/// Where each sitting's block sits on the hour grid, as its top and height in pixels, and how
/// many hour rows the grid needs to hold them all. `spans` are each sitting's start and end in
/// hours from the top of the grid, in order. A short sitting keeps a height its name fits in,
/// which pushes one close behind it down.
fn sitting_blocks(spans: &[(f32, f32)]) -> (Vec<(f32, f32)>, usize) {
    let mut places = Vec::with_capacity(spans.len());
    let mut floor = 0.;

    for &(start, end) in spans {
        let top = (start * HOUR_H + 2.).max(floor);
        let tall = ((end - start) * HOUR_H - 4.).max(SITTING_MIN_H);

        places.push((top, tall));
        floor = top + tall + 2.;
    }

    let rows = (floor / HOUR_H).ceil().max(1.) as usize;
    (places, rows)
}

/// A run of listens with no long gap in it.
#[derive(Debug, PartialEq)]
struct Sitting {
    /// Unix seconds.
    start: i64,
    end: i64,
    ms: u64,
    /// The artist most of it went to, and that artist's albums in the order they came up.
    artist: String,
    albums: Vec<String>,
    /// Everyone else heard in it, the most time first.
    others: Vec<String>,
}

impl Sitting {
    fn label(&self) -> String {
        let lead = match self.albums.is_empty() {
            true => self.artist.clone(),
            false => format!("{}: {}", self.artist, self.albums.join(", ")),
        };

        std::iter::once(lead)
            .chain(self.others.iter().cloned())
            .collect::<Vec<_>>()
            .join("; ")
    }
}

/// A day's listens, oldest first, cut into sittings wherever more than `SITTING_GAP` passed
/// between one ending and the next starting.
fn sittings(listens: &[DayListen]) -> Vec<Sitting> {
    let ends = |listen: &DayListen| listen.played_at + (listen.ms / 1000) as i64;

    let mut runs: Vec<Vec<&DayListen>> = Vec::new();
    let mut end: Option<i64> = None;
    for listen in listens {
        match (runs.last_mut(), end) {
            (Some(run), Some(end)) if listen.played_at - end <= SITTING_GAP => run.push(listen),
            _ => runs.push(vec![listen]),
        }
        end = Some(end.map_or(ends(listen), |end| end.max(ends(listen))));
    }

    runs.into_iter()
        .map(|run| {
            // First seen first, so a tie goes to whoever opened the sitting.
            let mut artists: Vec<(&str, u64)> = Vec::new();
            for listen in &run {
                let mut names = names_of(&listen.artist);
                if names.is_empty() {
                    names.push("");
                }

                for name in names {
                    match artists.iter_mut().find(|(held, _)| *held == name) {
                        Some(artist) => artist.1 += listen.ms,
                        None => artists.push((name, listen.ms)),
                    }
                }
            }
            artists.sort_by_key(|(_, ms)| std::cmp::Reverse(*ms));
            let artist = artists.first().map_or("", |(name, _)| *name);
            let others = artists
                .iter()
                .skip(1)
                .map(|(name, _)| name.to_string())
                .filter(|name| !name.is_empty())
                .collect();

            let mut albums: Vec<String> = Vec::new();
            for listen in run
                .iter()
                .filter(|listen| artist_has(&listen.artist, artist, false))
            {
                if !listen.album.is_empty() && !albums.contains(&listen.album) {
                    albums.push(listen.album.clone());
                }
            }
            albums.truncate(2);

            Sitting {
                start: run[0].played_at,
                end: run.iter().map(|listen| ends(listen)).max().unwrap_or(0),
                ms: run.iter().map(|listen| listen.ms).sum(),
                artist: artist.to_string(),
                albums,
                others,
            }
        })
        .collect()
}

fn month_ticks() -> Vec<SharedString> {
    (1..=12)
        .map(|month| rox_i18n::format::format_month_short(month).into())
        .collect()
}

/// A section of the page under its rule: a title, what it shows in a few words, and the chart.
fn section(title: SharedString, sub: Option<SharedString>, body: impl IntoElement) -> Div {
    // The title and the line beside it are set in different faces with different line heights.
    // Centred, their middles meet. On a baseline their boxes' bottoms do and the text doesn't.
    let head = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_SM)
        .child(plate::mono_label().flex_none().child(title))
        .children(sub.map(|sub| {
            // The title's line height, so a head is as tall with a line beside it as without
            // and two sections side by side keep their titles level.
            div()
                .min_w_0()
                .truncate()
                .text_xs()
                .line_height(gpui::rems(plate::MONO_SIZE * 1.4))
                .text_color(palette::text_muted())
                .child(sub)
        }));

    under_rule(head, body)
}

/// A section whose key shares the title's line where there's room for both, and goes under
/// the title where there isn't.
fn keyed_section(title: SharedString, key: Div, body: impl IntoElement) -> Div {
    let head = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_x(tokens::SPACE_MD)
        .gap_y(tokens::SPACE_SM)
        .child(plate::mono_label().flex_none().child(title))
        // The title's line height, as a line beside a title has, so this head is as tall as
        // the one of the section next to it.
        .child(key.line_height(gpui::rems(plate::MONO_SIZE * 1.4)));

    under_rule(head, body)
}

fn under_rule(head: Div, body: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .child(plate::rule())
        .child(head)
        .child(body)
}

/// A figure with its label over it and a line under it.
fn fact(label: impl IntoElement, value: String, sub: Option<SharedString>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .min_w_0()
        .child(label)
        .child(
            plate::display()
                .text_size(px(CARD_VALUE_SIZE))
                .text_color(palette::text_bright())
                .truncate()
                .child(SharedString::from(value)),
        )
        .children(sub.map(|sub| {
            div()
                .text_xs()
                .text_color(palette::text_secondary())
                .truncate()
                .child(sub)
        }))
}

/// One lane of a chart of lanes: a name, a play mark beside it while the pointer is on a lane
/// that plays, and the lane's body.
fn lane(name: Option<&str>, name_w: f32, playable: bool, body: AnyElement) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(10.))
        .child(
            div()
                .w(px(name_w))
                .flex_none()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_sm()
                        .text_color(palette::text_bright())
                        .children(name.map(|name| SharedString::from(name.to_string()))),
                )
                .when(playable, |d| d.child(hover_play())),
        )
        .child(div().flex_1().min_w_0().child(body))
}

/// A lane that plays its artist on a click, shuffled, and has their menu on a right press.
fn artist_lane(
    row: Div,
    (id, menu_id): (&'static str, &'static str),
    ix: usize,
    state: &AppState,
    name: &str,
) -> AnyElement {
    let (player, artist) = (state.clone(), name.to_string());
    let row = row
        .id((id, ix))
        .group(ROW_GROUP)
        .cursor_pointer()
        .on_click(move |_, _, cx| {
            listen_play::play_name(&player, Rollup::Artist, &artist, cx);
        });

    div()
        .id((menu_id, ix))
        .child(listen_play::with_name_menu(
            row,
            state.clone(),
            Rollup::Artist,
            name.to_string(),
        ))
        .into_any_element()
}

/// How wide a lane's name is.
fn lane_name_w(layout: Layout) -> f32 {
    if layout.stacked { 96. } else { 150. }
}

/// The year's top artists, a lane each, inked where their weeks were. With `play`, a lane whose
/// artist the library holds plays them on a click and has their menu on a right press.
fn eras_block(
    recap: &Recap,
    trends: &YearTrends,
    layout: Layout,
    draw: Draw,
    play: Option<&AppState>,
) -> Option<Div> {
    // The series run in the top artists' order, and so do their flags.
    let lanes: Vec<_> = trends
        .artist_weeks
        .iter()
        .enumerate()
        .filter(|(_, artist)| artist.amounts.iter().any(|&ms| ms > 0))
        .take(ERA_LANES)
        .collect();
    if lanes.is_empty() {
        return None;
    }

    let name_w = lane_name_w(layout);
    let mut body = div().flex().flex_col();
    for (ix, artist) in lanes {
        let state = play.filter(|_| recap.playable.artists.get(ix) == Some(&true));
        let row = lane(
            Some(&artist.name),
            name_w,
            state.is_some(),
            charts::track(charts::runs(&artist.amounts), draw).into_any_element(),
        )
        .h(px(26.));

        body = match state {
            None => body.child(row),
            Some(state) => body.child(artist_lane(
                row,
                ("recap-era", "recap-era-menu"),
                ix,
                state,
                &artist.name,
            )),
        };
    }

    // Weeks don't break at month ends, so the months are spaced evenly: near enough for a
    // year's width. A narrow page has room for one name a quarter.
    let months = month_ticks().into_iter().enumerate().map(|(ix, month)| {
        match layout.stacked && ix % 3 != 0 {
            true => SharedString::default(),
            false => month,
        }
    });
    let labels = charts::starts(months).into_any_element();
    body = body.child(lane(None, name_w, false, labels).pt(px(2.)));

    Some(section(
        rox_i18n::t!("recap-eras"),
        Some(rox_i18n::t!("recap-eras-sub")),
        body,
    ))
}

/// The all-time top artists, a lane each across every year: inked from the first listen to the
/// last, each year by its share of the artist's best one. With `play`, a lane whose artist the
/// library holds plays them on a click and has their menu on a right press.
fn lifelines_block(
    life: &Lifetime,
    held: &[bool],
    layout: Layout,
    draw: Draw,
    play: Option<&AppState>,
) -> Option<Div> {
    let (newest, oldest) = (life.years.first()?.year, life.years.last()?.year);
    let (since, _) = recap::year_bounds(oldest, &chrono::Local)?;
    let (_, until) = recap::year_bounds(newest, &chrono::Local)?;
    let across = |at: i64| ((at - since) as f32 / (until - since).max(1) as f32).clamp(0., 1.);
    let count = life.years.len();

    let lines: Vec<_> = life
        .lifelines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.total > 0)
        .collect();
    if lines.is_empty() {
        return None;
    }

    let name_w = lane_name_w(layout);
    let mut body = div().flex().flex_col();
    for (ix, line) in lines {
        let most = line.years.iter().copied().max().unwrap_or(0).max(1) as f32;

        // A life of one evening still gets a mark wide enough to see.
        let first = across(line.first);
        let last = across(line.last).max(first + 0.006);

        // `years` runs newest first and the lane oldest first.
        let spans = line
            .years
            .iter()
            .enumerate()
            .filter_map(|(k, &ms)| {
                let slot = (count - 1 - k.min(count - 1)) as f32;
                let (from, to) = (
                    (slot / count as f32).max(first),
                    ((slot + 1.) / count as f32).min(last),
                );
                let strength = match ms {
                    0 => 0.18,
                    ms => 0.35 + 0.65 * ms as f32 / most,
                };

                (to > from).then_some((from, to, strength))
            })
            .collect();

        let state = play.filter(|_| held.get(ix) == Some(&true));
        let row = lane(
            Some(&line.name),
            name_w,
            state.is_some(),
            charts::track(spans, draw).into_any_element(),
        )
        .h(px(26.))
        .when(!layout.stacked, |d| {
            d.child(
                div()
                    .w(px(72.))
                    .flex_none()
                    .text_xs()
                    .text_right()
                    .text_color(palette::text_muted())
                    .child(SharedString::from(round_time(line.total))),
            )
        });

        body = match state {
            None => body.child(row),
            Some(state) => body.child(artist_lane(
                row,
                ("recap-lifeline", "recap-lifeline-menu"),
                ix,
                state,
                &line.name,
            )),
        };
    }

    let room = layout.inner() - name_w - 10. - if layout.stacked { 0. } else { 82. };
    let labels = charts::starts(year_labels(life, room)).into_any_element();
    body = body.child(
        lane(None, name_w, false, labels)
            .pt(px(2.))
            .when(!layout.stacked, |d| d.child(div().w(px(72.)).flex_none())),
    );

    Some(section(
        rox_i18n::t!("recap-lifelines"),
        Some(rox_i18n::t!("recap-lifelines-sub")),
        body,
    ))
}

/// The years oldest first as labels for a chart `room` wide, every one where they fit and
/// every second or third where they don't.
fn year_labels(life: &Lifetime, room: f32) -> Vec<SharedString> {
    let count = life.years.len();
    let every = year_label_step(count, room);

    life.years
        .iter()
        .rev()
        .enumerate()
        .map(|(ix, year)| match ix % every {
            0 => SharedString::from(year.year.to_string()),
            _ => SharedString::default(),
        })
        .collect()
}

/// Every how many years gets a label when `count` of them share `room`.
fn year_label_step(count: usize, room: f32) -> usize {
    ((count as f32 * YEAR_TICK_W / room.max(1.)).ceil() as usize).max(1)
}

/// The hours of the day round a dial, against the other years' average hour by hour.
fn clock_block(recap: &Recap, trends: &YearTrends, draw: Draw) -> Div {
    let usual = trends
        .usual_hours
        .iter()
        .any(|&ms| ms > 0)
        .then_some(&trends.usual_hours);

    // Cells box the usual year's cell. The other dials draw it as a line.
    let mut keys = vec![(
        Mark::Filled(palette::accent()),
        SharedString::from(recap.year.to_string()),
    )];
    if usual.is_some() {
        let mark = match draw {
            Draw::Block => Mark::Boxed(palette::text_bright()),
            _ => Mark::Filled(palette::text_bright()),
        };
        keys.push((mark, rox_i18n::t!("recap-usual-year")));
    }

    let peak = recap.busiest_hour().map(|(hour, ms)| {
        let usually = usual
            .and_then(|usual| (0..24).max_by_key(|&hour| usual[hour]))
            .map(|hour| {
                rox_i18n::t!(
                    "recap-clock-usual",
                    hour = rox_i18n::format::format_hour(hour as u8)
                )
            });

        fact(
            plate::mono_label().child(rox_i18n::t!("recap-card-hour")),
            rox_i18n::format::format_hour(hour as u8),
            Some(usually.unwrap_or_else(|| fmt_listened(ms).into())),
        )
    });

    // Beside the dial where there's room for a fact's width, under it where there isn't.
    let facts = div()
        .flex_1()
        .min_w(px(FACTS_MIN_W))
        .flex()
        .flex_col()
        .gap(tokens::SPACE_MD)
        .children(peak)
        .child(charts::key_stack(keys, draw));

    section(
        rox_i18n::t!("recap-clock"),
        None,
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(16.))
            .child(charts::clock(&recap.hours, usual, draw))
            .child(facts),
    )
}

/// The year's time by the decade its music came out in, the fullest decade's bar the whole
/// track wide.
///
/// With `play`, a decade the library holds tracks from plays them on a click, shuffled, and has
/// their menu on a right press. `held` says which decades those are, in the decades' order.
fn decades_block(trends: &YearTrends, draw: Draw, held: &[bool], play: Option<&AppState>) -> Div {
    let dated: u64 = trends.decades.iter().map(|&(_, ms)| ms).sum();
    let total = dated + trends.undated;
    let most = trends
        .decades
        .iter()
        .map(|&(_, ms)| ms)
        .chain([trends.undated])
        .max()
        .unwrap_or(0)
        .max(1);

    let row = |label: SharedString, ms: u64, playable: bool| {
        let share = ms as f64 / total.max(1) as f64 * 100.;

        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .h(px(22.))
            .child(
                div()
                    .w(px(62.))
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(4.))
                    .child(plate::mono_label().min_w_0().truncate().child(label))
                    .when(playable, |d| d.child(hover_play())),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(charts::track(vec![(0., ms as f32 / most as f32, 1.)], draw)),
            )
            .child(
                div()
                    .w(px(40.))
                    .flex_none()
                    .text_xs()
                    .text_right()
                    .text_color(palette::text_muted())
                    .child(SharedString::from(rox_i18n::format::format_percent(
                        share.round(),
                    ))),
            )
    };

    let mut body = div().flex().flex_col();
    for (ix, &(decade, ms)) in trends.decades.iter().enumerate() {
        let state = play.filter(|_| held.get(ix) == Some(&true));
        let row = row(
            rox_i18n::t!("recap-decade", year = decade.to_string()),
            ms,
            state.is_some(),
        );

        body = match state {
            None => body.child(row),

            Some(state) => {
                let player = state.clone();
                let row = row
                    .id(("recap-decade", ix))
                    .group(ROW_GROUP)
                    .cursor_pointer()
                    .on_click(move |_, _, cx| listen_play::play_decade(&player, decade, cx));

                body.child(
                    div()
                        .id(("recap-decade-menu", ix))
                        .child(listen_play::with_decade_menu(row, state.clone(), decade)),
                )
            }
        };
    }
    if trends.undated > 0 {
        body = body.child(row(
            rox_i18n::t!("recap-decade-unknown"),
            trends.undated,
            false,
        ));
    }

    section(
        rox_i18n::t!("recap-decades"),
        Some(rox_i18n::t!("recap-decades-sub")),
        body,
    )
}

impl RecapWindow {
    /// How many different songs, albums and artists the year heard. Each ring is scaled to the
    /// bigger of the year and the one before it, and marked where the one before stood. On
    /// screen, pointing at a ring says which year is which.
    fn breadth_block(
        &self,
        recap: &Recap,
        trends: &YearTrends,
        inks: &[Rgba],
        draw: Draw,
        on_screen: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let counts = |b: &rox_services::trends::Breadth| [b.songs, b.albums, b.artists];
        let now = counts(&trends.breadth);
        let before = trends.breadth_before.as_ref().map(counts);

        let parts: [(f32, Option<f32>); 3] =
            std::array::from_fn(|i| charts::ring_part(now[i], before.map(|before| before[i])));
        let tones: [Rgba; 3] = std::array::from_fn(|i| match inks.len() {
            0 => palette::accent(),
            len => inks[i % len],
        });
        let labels = [
            rox_i18n::t!("recap-breadth-songs"),
            rox_i18n::t!("recap-breadth-albums"),
            rox_i18n::t!("recap-breadth-artists"),
        ];

        let facts = labels.iter().cloned().enumerate().map(|(i, label)| {
            fact(
                charts::key([(tones[i], label)], draw),
                rox_i18n::format::format_int(now[i] as i64),
                before.map(|before| {
                    rox_i18n::t!(
                        "recap-breadth-before",
                        count = rox_i18n::format::format_int(before[i] as i64),
                        year = (recap.year - 1).to_string()
                    )
                }),
            )
        });
        let facts = div()
            .flex_1()
            .min_w(px(FACTS_MIN_W))
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .children(facts);

        let rings = charts::rings(parts, tones, draw);
        let body = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(16.));
        let body = match on_screen {
            false => body.child(rings).child(facts),

            true => {
                let (measured, bounds) = (self.breadth_bounds.clone(), self.breadth_bounds.clone());
                let (placed, field) = (self.breadth_field.clone(), self.breadth_field.clone());
                let tip = self.breadth_hover.map(|(ring, at)| {
                    let counts = (now[ring], before.map(|before| before[ring]));
                    self.breadth_tip(&labels[ring], recap.year, counts, at)
                });

                let rings = div()
                    .id("recap-breadth")
                    .relative()
                    .flex_none()
                    .child(rings)
                    .child(
                        canvas(move |b, _, _| measured.set(b), |_, _, _, _| {})
                            .absolute()
                            .inset_0(),
                    )
                    .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                        let b = bounds.get();
                        let at = event.position - b.origin;
                        let next = charts::ring_at(
                            draw,
                            (f32::from(at.x), f32::from(at.y)),
                            (f32::from(b.size.width), f32::from(b.size.height)),
                        )
                        .map(|ring| (ring, event.position - field.get().origin));

                        if next != this.breadth_hover {
                            this.breadth_hover = next;
                            cx.notify();
                        }
                    }))
                    .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                        if !*hovered && this.breadth_hover.take().is_some() {
                            cx.notify();
                        }
                    }));

                body.relative()
                    .child(
                        canvas(move |b, _, _| placed.set(b), |_, _, _, _| {})
                            .absolute()
                            .inset_0(),
                    )
                    .child(rings)
                    .child(facts)
                    .children(tip)
            }
        };

        section(
            rox_i18n::t!("recap-breadth"),
            Some(rox_i18n::t!("recap-breadth-sub")),
            body,
        )
    }

    /// What a breadth ring says under the pointer: what it counts, the year's count and the
    /// one before's, and that the mark is the one before.
    fn breadth_tip(
        &self,
        name: &SharedString,
        year: i32,
        (now, before): (u64, Option<u64>),
        at: Point<Pixels>,
    ) -> Div {
        let value = |year: i32, count: u64| {
            div()
                .text_xs()
                .text_color(palette::text_secondary())
                .child(rox_i18n::t!(
                    "recap-tip-time",
                    what = year.to_string(),
                    time = rox_i18n::format::format_int(count as i64)
                ))
        };
        let marked = before.filter(|&count| count > 0).map(|_| {
            div()
                .text_xs()
                .text_color(palette::text_bright())
                .child(rox_i18n::t!(
                    "recap-breadth-mark",
                    year = (year - 1).to_string()
                ))
        });

        // Kept inside the block's own box, as the habits' tooltip is in the chart's.
        let field = self.breadth_field.get();
        let view = self.view_bounds.get();
        let view_top = f32::from(view.origin.y - field.origin.y);
        let (left, top) = tip_place(
            (f32::from(at.x), f32::from(at.y)),
            (BREADTH_TIP_W, BREADTH_TIP_H),
            (f32::from(field.size.width), f32::from(field.size.height)),
            (view_top, view_top + f32::from(view.size.height)),
        );

        div()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(BREADTH_TIP_W))
            .flex()
            .flex_col()
            .gap(px(3.))
            .p(tokens::SPACE_SM)
            .rounded(tokens::RADIUS)
            .bg(self.style.raised())
            .border_1()
            .border_color(palette::border_light())
            .child(
                plate::mono_label()
                    .text_color(palette::text_bright())
                    .child(name.clone()),
            )
            .children(marked)
            .child(value(year, now))
            .children(before.map(|before| value(year - 1, before)))
    }
}

impl RecapWindow {
    /// The charts read beside the year, added to the page in their order.
    #[allow(clippy::too_many_arguments)]
    fn trend_sections(
        &self,
        mut page: Div,
        recap: &Recap,
        trends: &YearTrends,
        sheet: &Sheet,
        layout: Layout,
        on_screen: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let draw = self.style.draw();
        let inks = sheet.inks(self.colours, GENRES);

        page = page
            .children(
                self.year_stream(recap, trends)
                    .and_then(|ask| self.stream_block(ask, &inks, on_screen, cx)),
            )
            .children(eras_block(
                recap,
                trends,
                layout,
                draw,
                on_screen.then_some(&self.state),
            ));

        page = page
            .child(two_up(
                clock_block(recap, trends, draw).into_any_element(),
                decades_block(
                    trends,
                    draw,
                    &self.trend_plays.decades,
                    on_screen.then_some(&self.state),
                )
                .into_any_element(),
                layout.stacked,
            ))
            .child(two_up(
                self.habits_block(recap, trends, draw, on_screen, cx)
                    .into_any_element(),
                self.breadth_block(recap, trends, &inks, draw, on_screen, cx)
                    .into_any_element(),
                layout.stacked,
            ));

        if !trends.arrivals.is_empty() {
            page = page.child(self.arrivals(recap, trends, layout, on_screen, cx));
        }
        if !trends.moments.is_empty() {
            page = page.child(self.moments_block(recap, trends, on_screen, cx));
        }

        page
    }

    /// The year's moments, each with its date. On screen the date opens its day and the row
    /// replays the day from the moment on.
    fn moments_block(
        &self,
        recap: &Recap,
        trends: &YearTrends,
        on_screen: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let line = palette::alpha(palette::text_bright(), 0x1c);

        let mut body = div().flex().flex_col();
        for (ix, moment) in trends.moments.iter().enumerate() {
            let at = chrono::TimeZone::timestamp_opt(&chrono::Local, moment.at, 0).single();
            let Some(date) = at.map(|at| at.date_naive()) else {
                continue;
            };

            let text = match &moment.what {
                MomentKind::First { title, artist } => rox_i18n::t!(
                    "recap-moment-first",
                    title = title.clone(),
                    artist = artist.clone()
                ),

                MomentKind::Arrival { artist, songs } => rox_i18n::t!(
                    "recap-moment-arrival",
                    artist = artist.clone(),
                    songs = *songs
                ),

                MomentKind::Whole { album, times, .. } => {
                    rox_i18n::t!("recap-moment-whole", album = album.clone(), times = *times)
                }

                MomentKind::LongestDay { ms } => {
                    rox_i18n::t!("recap-moment-longest", time = fmt_listened(*ms))
                }

                // Two years of months read better as years.
                MomentKind::Return { artist, months } if *months >= 24 => rox_i18n::t!(
                    "recap-moment-return-years",
                    artist = artist.clone(),
                    years = (*months + 6) / 12
                ),

                MomentKind::Return { artist, months } => rox_i18n::t!(
                    "recap-moment-return",
                    artist = artist.clone(),
                    months = *months
                ),
            };

            let day = plate::mono_label()
                .flex_none()
                .px(px(3.))
                .rounded(px(2.))
                .whitespace_nowrap()
                .child(SharedString::from(rox_i18n::format::format_month_day(
                    date.year(),
                    date.month() as u8,
                    date.day() as u8,
                )));
            let day = match on_screen {
                false => day.into_any_element(),
                true => day
                    .id(("recap-moment-day", ix))
                    .cursor_pointer()
                    .hover(move |s| s.bg(line))
                    .on_click(cx.listener(move |this, _, _, cx| this.go(Go::Day(date), cx)))
                    .into_any_element(),
            };

            let row = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_SM)
                .py(px(7.))
                .border_b_1()
                .border_color(line)
                .child(div().w(px(64.)).flex_none().flex().child(day))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_sm()
                        .text_color(palette::text_bright())
                        .child(text),
                );

            // A moment about one listen replays the day from that listen on, and one about the
            // whole day replays all of it.
            let span = recap::span_bounds(date, 1, recap.since, recap.until, &chrono::Local);
            let from = match moment.what {
                MomentKind::LongestDay { .. } => None,
                _ => span.map(|(_, until)| (moment.at, until)),
            };

            body = body.child(match span.filter(|_| on_screen) {
                None => row,
                Some(span) => row.child(replay_button(
                    ("recap-moment-replay", ix),
                    rox_i18n::t!("recap-replay"),
                    cx.listener(move |this, _, window, cx| {
                        let nothing = rox_i18n::t!("recap-replay-nothing");
                        this.replay(span, Replay::Heard(from), nothing, window, cx);
                    }),
                )),
            });
        }

        section(
            rox_i18n::t!("recap-moments"),
            Some(rox_i18n::t!("recap-moments-sub")),
            body,
        )
    }

    /// The year's genres month by month.
    fn year_stream(&self, recap: &Recap, trends: &YearTrends) -> Option<StreamAsk> {
        let genres = &trends.genre_months;

        // The flags run in the genres' own order, which the empty ones are dropped out of.
        let shown: Vec<usize> = (0..genres.len())
            .filter(|&ix| genres[ix].amounts.iter().any(|&ms| ms > 0))
            .collect();
        if shown.is_empty() {
            return None;
        }

        let times: Vec<Vec<u64>> = shown.iter().map(|&ix| genres[ix].amounts.clone()).collect();

        Some(StreamAsk {
            title: rox_i18n::t!("recap-genres"),
            sub: rox_i18n::t!("recap-genres-sub"),
            series: shown
                .iter()
                .zip(&times)
                .map(|(&ix, time)| (SharedString::from(genres[ix].name.clone()), time.clone()))
                .collect(),
            times,
            held: shown
                .iter()
                .map(|&ix| self.trend_plays.genres.get(ix) == Some(&true))
                .collect(),
            tick_names: (1..=12)
                .map(|month| SharedString::from(rox_i18n::format::format_month(month)))
                .collect(),
            labels: month_ticks(),
            opens: (1..=12).map(|month| Some(Go::Month(month))).collect(),
            over: recap.year.to_string().into(),
            hint: None,
            click_hint: Some(rox_i18n::t!("recap-genres-hint")),
        })
    }

    /// Every year's time by genre, oldest year first, each year drawn as shares of itself so a
    /// quiet year stands as tall as a loud one.
    fn life_stream(&self, life: &Lifetime, layout: Layout) -> Option<StreamAsk> {
        let genres = &life.genre_years;
        let count = life.years.len();

        let shown: Vec<usize> = (0..genres.len())
            .filter(|&ix| genres[ix].amounts.iter().any(|&ms| ms > 0))
            .collect();
        if shown.is_empty() || count == 0 {
            return None;
        }

        // The amounts run newest first, as the years do.
        let mut times: Vec<Vec<u64>> = shown
            .iter()
            .map(|&ix| {
                let mut years = genres[ix].amounts.clone();
                years.resize(count, 0);
                years.reverse();
                years
            })
            .collect();
        let mut names: Vec<SharedString> = life
            .years
            .iter()
            .rev()
            .map(|year| SharedString::from(year.year.to_string()))
            .collect();
        let mut labels = year_labels(life, layout.inner());
        let mut opens: Vec<Option<Go>> = life
            .years
            .iter()
            .rev()
            .map(|year| Some(Go::Year(year.year)))
            .collect();

        // A stream needs two ticks to have any width, so a lone year is drawn across both.
        if count == 1 && self.style.draw() != Draw::Block {
            for years in &mut times {
                years.push(years[0]);
            }
            names.push(names[0].clone());
            labels.push(SharedString::default());
            opens.push(None);
        }

        let ticks = names.len();
        let sums: Vec<u64> = (0..ticks)
            .map(|tick| times.iter().map(|years| years[tick]).sum())
            .collect();
        let share = |ms: u64, tick: usize| match sums[tick] {
            0 => 0,
            sum => (ms as f64 / sum as f64 * 10_000.).round() as u64,
        };

        Some(StreamAsk {
            title: rox_i18n::t!("recap-taste"),
            sub: rox_i18n::t!("recap-taste-sub"),
            series: shown
                .iter()
                .zip(&times)
                .map(|(&ix, years)| {
                    let shares = years
                        .iter()
                        .enumerate()
                        .map(|(tick, &ms)| share(ms, tick))
                        .collect();
                    (SharedString::from(genres[ix].name.clone()), shares)
                })
                .collect(),
            times,
            held: shown
                .iter()
                .map(|&ix| self.life_plays.genres.get(ix) == Some(&true))
                .collect(),
            tick_names: names,
            labels,
            opens,
            over: rox_i18n::t!("recap-all-years"),
            hint: Some(rox_i18n::t!("recap-taste-hint")),
            click_hint: None,
        })
    }

    /// A stream of genres under its key. On screen, pointing at a band picks it out and says
    /// how long it ran at that tick and over the whole chart, and a genre the library holds
    /// plays on a click of its band or its name in the key, shuffled, with its menu on a right
    /// press.
    fn stream_block(
        &self,
        ask: StreamAsk,
        inks: &[Rgba],
        on_screen: bool,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if inks.is_empty() {
            return None;
        }

        let draw = self.style.draw();
        let StreamAsk {
            title,
            sub,
            series,
            times,
            held,
            tick_names,
            labels,
            opens,
            over,
            hint,
            click_hint,
        } = ask;

        let ink = |k: usize| inks[k % inks.len()];
        let held: Vec<bool> = held.into_iter().map(|held| on_screen && held).collect();
        let hover = self
            .genre_hover
            .filter(|hover| on_screen && hover.band < series.len());

        let mut key = charts::key_row();
        for (k, (name, _)) in series.iter().enumerate() {
            let entry = charts::key_entry(Mark::Filled(ink(k)), name.clone(), draw);

            key =
                match held[k] {
                    false => key.child(entry),

                    true => {
                        let (player, genre) = (self.state.clone(), name.to_string());
                        let entry = entry.id(("recap-genre", k)).cursor_pointer().on_click(
                            move |_, _, cx| {
                                listen_play::play_name(&player, Rollup::Genre, &genre, cx);
                            },
                        );

                        key.child(div().id(("recap-genre-menu", k)).child(
                            listen_play::with_name_menu(
                                entry,
                                self.state.clone(),
                                Rollup::Genre,
                                name.to_string(),
                            ),
                        ))
                    }
                };
        }

        let stream = charts::stream(
            series.clone(),
            inks.to_vec(),
            draw,
            hover.map(|hover| hover.band),
        );

        let chart: AnyElement = match on_screen {
            false => stream,

            true => {
                let measured = self.genre_bounds.clone();
                let bounds = self.genre_bounds.clone();
                let amounts: Vec<Vec<u64>> = series.iter().map(|(_, v)| v.clone()).collect();
                let names: Vec<(String, bool)> = series
                    .iter()
                    .zip(&held)
                    .map(|((name, _), &held)| (name.to_string(), held))
                    .collect();
                let (click_names, menu_names) = (names.clone(), names);
                let (menu_at, menu_state) = (self.genre_menu.clone(), self.state.clone());

                let tip = hover.map(|hover| {
                    let time = &times[hover.band];
                    self.genre_tip(
                        (&series[hover.band].0, ink(hover.band)),
                        tick_names.get(hover.tick).cloned().unwrap_or_default(),
                        time.get(hover.tick).copied().unwrap_or(0),
                        (over.clone(), time.iter().sum()),
                        held[hover.band],
                        hover.at,
                    )
                });

                let field = div()
                    .id("recap-genre-stream")
                    .relative()
                    .child(stream)
                    .child(
                        canvas(move |b, _, _| measured.set(b), |_, _, _, _| {})
                            .absolute()
                            .inset_0(),
                    )
                    .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                        let b = bounds.get();
                        let at = event.position - b.origin;
                        let series: Vec<&[u64]> = amounts.iter().map(Vec::as_slice).collect();
                        let next = charts::stream_pick(
                            &series,
                            draw,
                            (f32::from(at.x), f32::from(at.y)),
                            f32::from(b.size.width),
                        )
                        .map(|(band, tick)| GenreHover { band, tick, at });

                        // The menu is built on the press that opens it, by which time the
                        // pointer may have left: it goes by the last band pointed at.
                        this.genre_menu.set(next.map(|hover| hover.band));
                        if next != this.genre_hover {
                            this.genre_hover = next;
                            cx.notify();
                        }
                    }))
                    .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                        if !*hovered && this.genre_hover.take().is_some() {
                            cx.notify();
                        }
                    }))
                    .when(hover.is_some_and(|hover| held[hover.band]), |d| {
                        d.cursor_pointer()
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let picked = this
                            .genre_hover
                            .and_then(|hover| click_names.get(hover.band));
                        if let Some((name, true)) = picked {
                            listen_play::play_name(&this.state, Rollup::Genre, name, cx);
                        }
                    }))
                    .children(tip);

                div()
                    .id("recap-genre-stream-menu")
                    .child(field.context_menu(move |menu, window, cx| {
                        let picked = menu_at.get().and_then(|band| menu_names.get(band));
                        let Some((name, true)) = picked else {
                            return menu;
                        };

                        listen_play::name_menu(
                            menu,
                            menu_state.clone(),
                            Rollup::Genre,
                            name.clone(),
                            window,
                            cx,
                        )
                    }))
                    .into_any_element()
            }
        };

        let body = div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .child(key)
            .child(chart)
            .child(self.ticks(labels, opens, on_screen, cx))
            .children(
                hint.into_iter()
                    .chain(click_hint.filter(|_| on_screen))
                    .map(|hint| {
                        plate::mono_label()
                            .text_color(palette::text_faint())
                            .child(hint)
                    }),
            );

        Some(section(title, Some(sub), body))
    }

    /// The labels under a chart. On screen, one that opens a page does it on a click.
    fn ticks(
        &self,
        labels: Vec<SharedString>,
        opens: Vec<Option<Go>>,
        on_screen: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let draw = self.style.draw();
        let wash = palette::alpha(palette::text_bright(), 0x1c);
        let mut opens = opens.into_iter();

        let mut row = charts::tick_row(draw);
        for (ix, label) in labels.into_iter().enumerate() {
            let open = opens
                .next()
                .flatten()
                .filter(|_| on_screen && !label.is_empty());
            let tick = charts::tick(label, draw);

            row = match open {
                None => row.child(tick),
                Some(open) => row.child(
                    tick.id(("recap-tick", ix))
                        .rounded(px(2.))
                        .cursor_pointer()
                        .hover(move |s| s.bg(wash))
                        .on_click(cx.listener(move |this, _, _, cx| this.go(open, cx))),
                ),
            };
        }

        row
    }

    /// The way up from the page showing: every level above it, a click away, then the level
    /// itself.
    fn crumbs(&self, cx: &mut Context<Self>) -> Div {
        let year = self.shown_year();
        let named = |year: Option<i32>| SharedString::from(year.unwrap_or_default().to_string());
        let month_name =
            |month: u32| SharedString::from(rox_i18n::format::format_month(month as u8));

        let mut steps: Vec<(SharedString, Option<Go>)> =
            vec![(rox_i18n::t!("recap-all-years"), Some(Go::All))];
        match self.level {
            Level::All => {}

            Level::Year => steps.push((named(year), None)),

            Level::Month(month) => {
                steps.push((named(year), year.map(Go::Year)));
                steps.push((month_name(month), None));
            }

            Level::Week(week) => {
                steps.push((named(year), year.map(Go::Year)));
                if let Some((from, to)) = year.and_then(|year| week_span(year, week)) {
                    steps.push((week_name(from, to), None));
                }
            }

            Level::Day(date) => {
                steps.push((named(Some(date.year())), Some(Go::Year(date.year()))));
                steps.push((month_name(date.month()), Some(Go::Month(date.month()))));
                steps.push((SharedString::from(date.day().to_string()), None));
            }
        }

        let wash = palette::alpha(palette::text_bright(), 0x1c);
        let last = steps.len() - 1;
        let mut row = div()
            .min_w_0()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(px(4.));

        for (ix, (label, to)) in steps.into_iter().enumerate() {
            let step = plate::mono_label().px(px(3.)).rounded(px(2.)).child(label);

            row = match to.filter(|_| ix != last) {
                Some(to) => row.child(
                    step.id(("recap-crumb", ix))
                        .cursor_pointer()
                        .hover(move |s| s.bg(wash))
                        .on_click(cx.listener(move |this, _, _, cx| this.go(to, cx))),
                ),
                None => row.child(step.text_color(palette::text_bright())),
            };
            if ix != last {
                row = row.child(
                    plate::mono_label()
                        .text_color(palette::text_faint())
                        .child("/"),
                );
            }
        }

        row
    }

    /// A month of the year: its time, its days as bars in the colour of who each went to, and
    /// its weeks.
    fn month_page(
        &self,
        recap: &Recap,
        month: u32,
        sheet: &Sheet,
        layout: Layout,
        on_screen: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let name = rox_i18n::format::format_month(month as u8);
        let total = recap.months.get(month as usize - 1).copied().unwrap_or(0);
        let time = round_time(total);
        let headline = rox_i18n::t!(
            "recap-month-headline",
            month = name.clone(),
            time = time.clone()
        );

        let busiest = recap.months.iter().copied().max().unwrap_or(0);
        let note = match total {
            0 => rox_i18n::t!("recap-week-quiet"),

            total if total == busiest => {
                rox_i18n::t!("recap-month-busiest", year = recap.year.to_string())
            }

            total => rox_i18n::t!(
                "recap-month-share",
                share = rox_i18n::format::format_percent(
                    (total as f64 / recap.total.max(1) as f64 * 100.).round()
                ),
                year = recap.year.to_string()
            ),
        };
        let covers = rox_i18n::t!(
            "recap-month-of-year",
            month = name,
            year = recap.year.to_string()
        );

        let inks = sheet.inks(self.colours, GENRES);

        div()
            .w(px(layout.width))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(28.))
            .p(px(layout.pad))
            .child(masthead(
                on_screen.then(|| self.crumbs(cx)),
                covers.to_string(),
                (&headline, &time),
                total,
                note,
                layout.scale,
                self.style,
            ))
            .child(self.day_bars(recap, month, &inks, layout, on_screen, cx))
            .child(self.week_rows(recap, month, layout, on_screen, cx))
    }

    /// The month's days as bars, each as tall as its time and in the colour of the artist it
    /// went to most. On screen a day opens on a click.
    fn day_bars(
        &self,
        recap: &Recap,
        month: u32,
        inks: &[Rgba],
        layout: Layout,
        on_screen: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let draw = self.style.draw();
        let (first, count) = month_span(recap.year, month).unwrap_or_default();
        let from = first.ordinal0() as usize;
        let day_ms = |day: usize| recap.days.get(from + day).copied().unwrap_or(0);
        let day_top = |day: usize| {
            recap
                .day_artists
                .get(from + day)
                .and_then(|top| top.as_ref())
        };
        let most = (0..count).map(day_ms).max().unwrap_or(0).max(1);

        // Who the month's days went to, the one with the most of it first. There's an ink for
        // each of the first few, and the rest share one.
        let mut who: Vec<(String, u64)> = Vec::new();
        for day in 0..count {
            let Some(top) = day_top(day) else {
                continue;
            };

            match who.iter_mut().find(|(name, _)| *name == top.name) {
                Some(artist) => artist.1 += day_ms(day),
                None => who.push((top.name.clone(), day_ms(day))),
            }
        }
        who.sort_by_key(|who| std::cmp::Reverse(who.1));
        who.truncate(inks.len());

        let wash = palette::alpha(palette::text_bright(), 0x1c);
        let rest = palette::text_muted();
        let gap = if layout.stacked { 2. } else { 3. };

        let mut bars = div()
            .flex()
            .flex_row()
            .items_end()
            .gap(px(gap))
            .h(px(DAY_BARS_H));
        for day in 0..count {
            let ms = day_ms(day);
            let top = day_top(day).filter(|_| ms > 0);
            let ink = top
                .and_then(|top| who.iter().position(|(name, _)| *name == top.name))
                .map_or(rest, |k| inks[k]);

            let bar = match ms {
                0 => div().w_full().h(px(2.)).bg(wash),
                ms => {
                    let bar = div()
                        .w_full()
                        .h(relative((ms as f32 / most as f32).max(0.03)));
                    match draw {
                        Draw::Wire => bar
                            .bg(palette::alpha(ink, 0x30))
                            .border_1()
                            .border_color(ink),
                        Draw::Soft => bar.bg(ink).rounded_t(px(6.)),
                        Draw::Line => bar.bg(ink).rounded_t(px(2.)),
                        Draw::Step | Draw::Block => bar.bg(ink),
                    }
                }
            };
            let column = div()
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .items_end()
                .child(bar);

            let date = first + chrono::Duration::days(day as i64);
            bars = match on_screen {
                false => bars.child(column),

                true => {
                    let named = rox_i18n::format::format_weekday_month_day(
                        date.year(),
                        date.month() as u8,
                        date.day() as u8,
                    );
                    let spent = match ms {
                        0 => rox_i18n::t!("recap-week-quiet").to_string(),
                        ms => fmt_listened(ms),
                    };
                    let tip = match top {
                        Some(top) => rox_i18n::t!(
                            "recap-week-day-artist",
                            day = named,
                            time = spent,
                            artist = top.name.clone()
                        ),
                        None => rox_i18n::t!("recap-week-day", day = named, time = spent),
                    };

                    bars.child(
                        column
                            .id(("recap-day", day))
                            .cursor_pointer()
                            .hover(move |s| s.bg(wash))
                            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.go(Go::Day(date), cx)),
                            ),
                    )
                }
            };
        }

        // A narrow page's columns are thinner than two digits, so it numbers the first day and
        // every fifth, each centred over its own column and free to run past it.
        let numbers = div()
            .flex()
            .flex_row()
            .gap(px(gap))
            .children((0..count).map(|day| {
                let shown = !layout.stacked || day == 0 || (day + 1) % 5 == 0;
                plate::mono_label()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .justify_center()
                    .whitespace_nowrap()
                    .text_size(px(9.))
                    .children(shown.then(|| SharedString::from((day + 1).to_string())))
            }));

        let key = charts::key(
            who.iter()
                .enumerate()
                .map(|(k, (name, _))| (inks[k], SharedString::from(name.clone()))),
            draw,
        );

        let body = div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_XS)
            .child(bars)
            .child(numbers)
            .child(key.pt(tokens::SPACE_XS))
            .when(on_screen, |d| {
                d.child(
                    plate::mono_label()
                        .text_color(palette::text_faint())
                        .child(rox_i18n::t!("recap-days-hint")),
                )
            });

        section(
            rox_i18n::t!("recap-days"),
            Some(rox_i18n::t!("recap-days-sub")),
            body,
        )
    }

    /// The weeks with a day in the month: their dates, who they went to and their time. On
    /// screen a week with anything in it opens on a click, and its button replays it.
    fn week_rows(
        &self,
        recap: &Recap,
        month: u32,
        layout: Layout,
        on_screen: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let line = palette::alpha(palette::text_bright(), 0x1c);
        let wash = palette::alpha(palette::text_bright(), 0x14);

        let mut body = div().flex().flex_col();
        for week in month_weeks(recap.year, month, recap.weeks.len()) {
            let Some((from, to)) = week_span(recap.year, week) else {
                continue;
            };

            let ms: u64 = recap.weeks[week].iter().sum();
            let dates = week_name(from, to);
            let names = recap
                .week_tops
                .get(week)
                .filter(|_| ms > 0)
                .map(|top| {
                    let names: Vec<&str> = top.artists.iter().map(|a| a.name.as_str()).collect();
                    names.join(", ")
                })
                .filter(|names| !names.is_empty());

            let days = (to - from).num_days() as u64 + 1;
            let span = recap::span_bounds(from, days, recap.since, recap.until, &chrono::Local);

            let dates = plate::mono_label()
                .flex_none()
                .whitespace_nowrap()
                .child(dates);
            let who = div()
                .min_w_0()
                .truncate()
                .text_sm()
                .text_color(match names {
                    Some(_) => palette::text_bright(),
                    None => palette::text_muted(),
                })
                .child(SharedString::from(names.unwrap_or_else(|| {
                    rox_i18n::t!("recap-week-quiet").to_string()
                })));
            let time = (ms > 0).then(|| {
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(SharedString::from(fmt_listened(ms)))
            });
            let lead = week_lead(recap, week);
            let replay = span.filter(|_| on_screen && ms > 0).map(|span| {
                replay_button(
                    ("recap-week-replay", week),
                    rox_i18n::t!("recap-replay"),
                    cx.listener(move |this, _, window, cx| {
                        // The row under the button opens the week.
                        cx.stop_propagation();
                        let nothing = rox_i18n::t!("recap-week-nothing");
                        this.replay(span, lead.clone(), nothing, window, cx);
                    }),
                )
            });

            let line_of = || div().flex().flex_row().items_center().gap(tokens::SPACE_SM);
            let row = div().py(px(7.)).border_b_1().border_color(line);

            // A narrow page gives the artists a line of their own.
            let row = match layout.stacked {
                true => row
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        line_of()
                            .child(dates)
                            .child(div().flex_1())
                            .children(time)
                            .children(replay),
                    )
                    .child(who),

                false => row.child(
                    line_of()
                        .child(dates.w(px(150.)))
                        .child(who.flex_1())
                        .children(time)
                        .children(replay),
                ),
            };

            body = match on_screen && ms > 0 {
                false => body.child(row),
                true => body.child(
                    row.id(("recap-week-row", week))
                        .cursor_pointer()
                        .hover(move |s| s.bg(wash))
                        .on_click(cx.listener(move |this, _, _, cx| this.show_week(week, cx))),
                ),
            };
        }

        section(rox_i18n::t!("recap-weeks"), None, body)
    }

    /// A week: its time, its days hour by hour, and who and what it went to.
    fn week_page(
        &self,
        recap: &Recap,
        week: usize,
        sheet: &Sheet,
        layout: Layout,
        on_screen: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let (from, to) = week_span(recap.year, week).unwrap_or_default();
        let dates = week_name(from, to);

        let sum = |hours: &[u64]| hours.iter().sum::<u64>();
        let total = recap.weeks.get(week).map_or(0, |hours| sum(hours));
        let busiest = recap.weeks.iter().map(|hours| sum(hours)).max();

        let time = round_time(total);
        let headline = rox_i18n::t!("recap-week-headline", time = time.clone());
        let note = match total {
            0 => rox_i18n::t!("recap-week-quiet"),

            total if Some(total) == busiest => {
                rox_i18n::t!("recap-week-busiest", year = recap.year.to_string())
            }

            total => rox_i18n::t!(
                "recap-month-share",
                share = rox_i18n::format::format_percent(
                    (total as f64 / recap.total.max(1) as f64 * 100.).round()
                ),
                year = recap.year.to_string()
            ),
        };

        div()
            .w(px(layout.width))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(28.))
            .p(px(layout.pad))
            .child(masthead(
                on_screen.then(|| self.crumbs(cx)),
                dates.to_string(),
                (&headline, &time),
                total,
                note,
                layout.scale,
                self.style,
            ))
            .child(self.week_days(recap, week, sheet, layout, on_screen, cx))
            .children(self.week_most(recap, week, total))
    }

    /// The week's days, each a strip of its hours inked heavier the more was heard in them. On
    /// screen a day opens on a click.
    fn week_days(
        &self,
        recap: &Recap,
        week: usize,
        sheet: &Sheet,
        layout: Layout,
        on_screen: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let title = rox_i18n::t!("recap-days");
        let Some(hours) = recap.weeks.get(week).filter(|_| heard_in(recap, week)) else {
            let quiet = div()
                .text_color(palette::text_muted())
                .child(rox_i18n::t!("recap-week-quiet"));
            return section(title, None, quiet);
        };

        let ink = sheet
            .inks(self.colours, 1)
            .first()
            .copied()
            .unwrap_or_else(palette::accent);
        let empty = palette::alpha(palette::text_bright(), 0x12);
        let line = palette::alpha(palette::text_bright(), 0x1c);
        let wash = palette::alpha(palette::text_bright(), 0x14);
        let most = hours.iter().copied().max().unwrap_or(0).max(1);

        let (name_w, time_w) = match layout.stacked {
            true => (44., 64.),
            false => (110., 90.),
        };

        let mut body = div().flex().flex_col();
        for day in 0..7 {
            let Some(date) = week_day(recap.year, week, day) else {
                continue;
            };
            let (y, m, d) = (date.year(), date.month() as u8, date.day() as u8);
            let cells = &hours[day * 24..(day + 1) * 24];
            let ms: u64 = cells.iter().sum();

            let name = match layout.stacked {
                true => rox_i18n::format::format_month_day(y, m, d),
                false => rox_i18n::format::format_weekday_month_day(y, m, d),
            };
            let who = recap
                .day_artists
                .get(date.ordinal0() as usize)
                .and_then(|top| top.as_ref())
                .filter(|_| ms > 0)
                .map_or_else(
                    || rox_i18n::t!("recap-week-quiet"),
                    |top| SharedString::from(top.name.clone()),
                );

            let strip = div()
                .h(px(20.))
                .flex()
                .flex_row()
                .gap(px(2.))
                .children(cells.iter().map(|&heard| {
                    let share = heard as f32 / most as f32;
                    div().flex_1().h_full().bg(match heard {
                        0 => empty,
                        _ => palette::alpha(ink, (0x38 as f32 + share * 0xc7 as f32) as u8),
                    })
                }));

            let row = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_SM)
                .py(px(7.))
                .border_b_1()
                .border_color(line)
                .child(
                    plate::mono_label()
                        .w(px(name_w))
                        .flex_none()
                        .whitespace_nowrap()
                        .child(SharedString::from(name)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(strip)
                        .child(
                            div()
                                .truncate()
                                .text_xs()
                                .text_color(match ms {
                                    0 => palette::text_muted(),
                                    _ => palette::text_bright(),
                                })
                                .child(who),
                        ),
                )
                .child(
                    div()
                        .w(px(time_w))
                        .flex_none()
                        .text_xs()
                        .text_right()
                        .text_color(palette::text_muted())
                        .children((ms > 0).then(|| SharedString::from(round_time(ms)))),
                );

            body = match on_screen && ms > 0 {
                false => body.child(row),
                true => body.child(
                    row.id(("recap-week-day", day))
                        .cursor_pointer()
                        .hover(move |s| s.bg(wash))
                        .on_click(cx.listener(move |this, _, _, cx| this.show_day(date, cx))),
                ),
            };
        }

        // The hours under the strips, every sixth named over its own column.
        let ticks = div()
            .flex()
            .flex_row()
            .gap(tokens::SPACE_SM)
            .child(div().w(px(name_w)).flex_none())
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_row()
                    .children((0..4u8).map(|quarter| {
                        plate::mono_label()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(9.))
                            .child(SharedString::from(rox_i18n::format::format_hour(
                                quarter * 6,
                            )))
                    })),
            )
            .child(div().w(px(time_w)).flex_none());

        let span = week_span(recap.year, week).and_then(|(from, to)| {
            let days = (to - from).num_days() as u64 + 1;
            recap::span_bounds(from, days, recap.since, recap.until, &chrono::Local)
        });
        let replay = span.filter(|_| on_screen).map(|span| {
            let lead = week_lead(recap, week);
            replay_button(
                "recap-week-page-replay",
                rox_i18n::t!("recap-replay-week"),
                cx.listener(move |this, _, window, cx| {
                    let nothing = rox_i18n::t!("recap-week-nothing");
                    this.replay(span, lead.clone(), nothing, window, cx);
                }),
            )
        });

        let body = div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .children(replay.map(|replay| div().flex().flex_row().child(replay)))
            .child(body)
            .child(ticks)
            .when(on_screen, |d| {
                d.child(
                    plate::mono_label()
                        .text_color(palette::text_faint())
                        .child(rox_i18n::t!("recap-days-hint")),
                )
            });

        section(title, Some(rox_i18n::t!("recap-week-days-sub")), body)
    }

    /// Who the week went to, and its most heard song. None for a quiet week, whatever the year
    /// read for it.
    fn week_most(&self, recap: &Recap, week: usize, total: u64) -> Option<Div> {
        let top = recap
            .week_tops
            .get(week)
            .filter(|top| total > 0 && !top.artists.is_empty())?;
        let line = palette::alpha(palette::text_bright(), 0x1c);

        let mut body = div().flex().flex_col();
        for artist in &top.artists {
            body = body.child(
                div()
                    .py(px(7.))
                    .border_b_1()
                    .border_color(line)
                    .child(tip_artist(artist)),
            );
        }
        if let Some(song) = &top.song {
            body = body.child(
                div()
                    .pt(px(7.))
                    .text_xs()
                    .text_color(palette::text_secondary())
                    .truncate()
                    .child(song_line(song)),
            );
        }

        Some(section(rox_i18n::t!("recap-week-most"), None, body))
    }

    /// A day: its time, and its sittings laid out down the hours they ran through.
    fn day_page(
        &self,
        recap: &Recap,
        day: &DayPage,
        sheet: &Sheet,
        layout: Layout,
        on_screen: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let date = day.date;
        let (y, m, d) = (date.year(), date.month() as u8, date.day() as u8);

        let total = recap
            .days
            .get(date.ordinal0() as usize)
            .copied()
            .unwrap_or(0);
        let time = round_time(total);
        let headline = rox_i18n::t!(
            "recap-day-headline",
            day = rox_i18n::format::format_month_day(y, m, d),
            time = time.clone()
        );

        let longest = recap.days.iter().copied().max().unwrap_or(0);
        let note = match total {
            0 => rox_i18n::t!("recap-week-quiet"),
            total if total == longest => {
                rox_i18n::t!("recap-day-longest", year = recap.year.to_string())
            }
            _ => rox_i18n::t!("stats-plays-count", count = day.listens.len() as u64),
        };

        let inks = sheet.inks(self.colours, GENRES);

        div()
            .w(px(layout.width))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(28.))
            .p(px(layout.pad))
            .child(masthead(
                on_screen.then(|| self.crumbs(cx)),
                rox_i18n::format::format_weekday_month_day(y, m, d),
                (&headline, &time),
                total,
                note,
                layout.scale,
                self.style,
            ))
            .child(self.hour_rows(recap, day, &inks, on_screen, cx))
    }

    /// The day's sittings as blocks down an hour grid, each in its artist's colour. On screen
    /// a block replays the day from where it starts.
    fn hour_rows(
        &self,
        recap: &Recap,
        day: &DayPage,
        inks: &[Rgba],
        on_screen: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let draw = self.style.draw();
        let sittings = sittings(&day.listens);
        let span = recap::span_bounds(day.date, 1, recap.since, recap.until, &chrono::Local);

        let (Some((since, until)), false) = (span, sittings.is_empty() || inks.is_empty()) else {
            let quiet = div()
                .text_color(palette::text_muted())
                .child(rox_i18n::t!("recap-week-quiet"));
            return section(rox_i18n::t!("recap-hours"), None, quiet);
        };

        // The artists by their time over the day, the one with the most first: an ink each.
        let mut who: Vec<(&str, u64)> = Vec::new();
        for sitting in &sittings {
            match who.iter_mut().find(|(name, _)| *name == sitting.artist) {
                Some(artist) => artist.1 += sitting.ms,
                None => who.push((&sitting.artist, sitting.ms)),
            }
        }
        who.sort_by_key(|who| std::cmp::Reverse(who.1));

        // Hours from the first sitting's own, which the grid starts at.
        let hour = |at: i64| (at - since) as f32 / 3600.;
        let from = hour(sittings[0].start).floor().clamp(0., 23.);
        let spans: Vec<(f32, f32)> = sittings
            .iter()
            .map(|sitting| (hour(sitting.start) - from, hour(sitting.end) - from))
            .collect();
        let (places, rows) = sitting_blocks(&spans);

        let line = palette::alpha(palette::text_bright(), 0x1c);
        let hours = div().flex().flex_col().children((0..rows).map(|row| {
            div()
                .h(px(HOUR_H))
                .flex()
                .flex_row()
                .child(
                    plate::mono_label()
                        .w(px(HOUR_LABEL_W))
                        .flex_none()
                        .pt(px(2.))
                        .text_size(px(10.))
                        .child(SharedString::from(rox_i18n::format::format_hour(
                            ((from as usize + row) % 24) as u8,
                        ))),
                )
                .child(div().flex_1().border_t_1().border_color(line))
        }));

        let mut blocks = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(HOUR_LABEL_W))
            .right_0();
        for (ix, sitting) in sittings.iter().enumerate() {
            let ink = who
                .iter()
                .position(|(name, _)| *name == sitting.artist)
                .map_or(palette::text_muted(), |k| inks[k % inks.len()]);
            let (top, tall) = places[ix];

            let what = sitting.label();

            let block = div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(top))
                .h(px(tall))
                .overflow_hidden()
                .flex()
                .flex_row()
                .items_start()
                .gap(tokens::SPACE_SM)
                .px(px(8.))
                .py(px(3.))
                .text_size(px(12.));
            let block = match draw {
                Draw::Wire => block
                    .bg(palette::alpha(ink, 0x30))
                    .border_1()
                    .border_color(ink)
                    .text_color(palette::text_bright()),
                Draw::Soft => block
                    .bg(ink)
                    .text_color(palette::text_on(ink))
                    .rounded(px(10.)),
                Draw::Line => block
                    .bg(ink)
                    .text_color(palette::text_on(ink))
                    .rounded(px(3.)),
                Draw::Step | Draw::Block => block.bg(ink).text_color(palette::text_on(ink)),
            };
            let block = block
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(SharedString::from(what)),
                )
                .child(
                    div()
                        .flex_none()
                        .opacity(0.8)
                        .child(SharedString::from(fmt_listened(sitting.ms))),
                );

            blocks = match on_screen {
                false => blocks.child(block),

                true => {
                    let start = sitting.start;
                    blocks.child(
                        block
                            .id(("recap-sitting", ix))
                            .cursor_pointer()
                            .hover(|s| s.opacity(0.85))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                let nothing = rox_i18n::t!("recap-replay-nothing");
                                this.replay(
                                    (since, until),
                                    Replay::Heard(Some((start, until))),
                                    nothing,
                                    window,
                                    cx,
                                );
                            })),
                    )
                }
            };
        }

        let grid = div()
            .relative()
            .overflow_hidden()
            .child(hours)
            .child(blocks);

        let body = div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .when(on_screen, |d| {
                d.child(div().flex().flex_row().child(replay_button(
                    "recap-day-replay",
                    rox_i18n::t!("recap-replay-day"),
                    cx.listener(move |this, _, window, cx| {
                        let nothing = rox_i18n::t!("recap-replay-nothing");
                        this.replay((since, until), Replay::Heard(None), nothing, window, cx);
                    }),
                )))
            })
            .child(grid)
            .when(on_screen, |d| {
                d.child(
                    plate::mono_label()
                        .text_color(palette::text_faint())
                        .child(rox_i18n::t!("recap-sittings-hint")),
                )
            });

        section(rox_i18n::t!("recap-hours"), None, body)
    }

    /// The year's five habits against the usual year. On screen, pointing at the chart says
    /// what the habit nearest the pointer measures, with no line telling anyone to: it cost
    /// the block a row of empty space. The image spells all five out under the chart.
    fn habits_block(
        &self,
        recap: &Recap,
        trends: &YearTrends,
        draw: Draw,
        on_screen: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let spokes = |h: &Habits| {
            [
                h.consistency,
                h.discovery,
                h.variance,
                h.concentration,
                h.replay,
            ]
        };
        let names = [
            rox_i18n::t!("recap-habit-consistency"),
            rox_i18n::t!("recap-habit-discovery"),
            rox_i18n::t!("recap-habit-variance"),
            rox_i18n::t!("recap-habit-concentration"),
            rox_i18n::t!("recap-habit-replay"),
        ];
        let now = spokes(&trends.habits);
        let usual = trends.usual_habits.as_ref().map(spokes);

        let mut keys = vec![(
            Mark::Filled(palette::accent()),
            SharedString::from(recap.year.to_string()),
        )];
        if usual.is_some() {
            // Cells box the usual year in the bright ink. The spokes draw it in the muted one.
            let mark = match draw {
                Draw::Block => Mark::Boxed(palette::text_bright()),
                _ => Mark::Filled(palette::text_muted()),
            };
            keys.push((mark, rox_i18n::t!("recap-usual-year")));
        }

        let chart = charts::habits(names.clone(), now, usual, draw);
        let note = |text: SharedString| {
            div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(text)
        };

        let body = div().flex().flex_col().gap(tokens::SPACE_SM);
        let body = match on_screen {
            false => body
                .child(chart)
                .child(note(rox_i18n::t!("recap-habits-hint"))),

            true => {
                let (measured, bounds) = (self.habit_bounds.clone(), self.habit_bounds.clone());
                let tip = self.habit_hover.map(|(spoke, at)| {
                    let values = (now[spoke], usual.map(|usual| usual[spoke]));
                    self.habit_tip(spoke, &names[spoke], recap.year, values, at)
                });

                let field = div()
                    .id("recap-habits")
                    .relative()
                    .child(chart)
                    .child(
                        canvas(move |b, _, _| measured.set(b), |_, _, _, _| {})
                            .absolute()
                            .inset_0(),
                    )
                    .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                        let b = bounds.get();
                        let at = event.position - b.origin;
                        let next = charts::habit_at(
                            draw,
                            (f32::from(at.x), f32::from(at.y)),
                            (f32::from(b.size.width), f32::from(b.size.height)),
                        )
                        .map(|spoke| (spoke, at));

                        if next != this.habit_hover {
                            this.habit_hover = next;
                            cx.notify();
                        }
                    }))
                    .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                        if !*hovered && this.habit_hover.take().is_some() {
                            cx.notify();
                        }
                    }))
                    .children(tip);

                body.child(field)
            }
        };

        keyed_section(rox_i18n::t!("recap-habits"), charts::key(keys, draw), body)
    }

    /// What a habit says under the pointer: its name, what it measures, and how far the year
    /// and the usual year got on it.
    fn habit_tip(
        &self,
        spoke: usize,
        name: &SharedString,
        year: i32,
        (now, usual): (f32, Option<f32>),
        at: Point<Pixels>,
    ) -> Div {
        let means = match spoke {
            0 => rox_i18n::t!("recap-habit-consistency-means"),
            1 => rox_i18n::t!("recap-habit-discovery-means"),
            2 => rox_i18n::t!("recap-habit-variance-means"),
            3 => rox_i18n::t!("recap-habit-concentration-means"),
            _ => rox_i18n::t!("recap-habit-replay-means"),
        };
        let percent = |part: f32| {
            rox_i18n::format::format_percent(f64::from(part.clamp(0., 1.) * 100.).round())
        };
        let value = |what: String, part: f32| {
            div()
                .text_xs()
                .text_color(palette::text_secondary())
                .child(rox_i18n::t!(
                    "recap-tip-time",
                    what = what,
                    time = percent(part)
                ))
        };

        // Kept inside the chart's own box, as the genre tooltip is in the stream's.
        let field = self.habit_bounds.get();
        let view = self.view_bounds.get();
        let view_top = f32::from(view.origin.y - field.origin.y);
        let (left, top) = tip_place(
            (f32::from(at.x), f32::from(at.y)),
            (HABIT_TIP_W, HABIT_TIP_H),
            (f32::from(field.size.width), f32::from(field.size.height)),
            (view_top, view_top + f32::from(view.size.height)),
        );

        div()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(HABIT_TIP_W))
            .flex()
            .flex_col()
            .gap(px(3.))
            .p(tokens::SPACE_SM)
            .rounded(tokens::RADIUS)
            .bg(self.style.raised())
            .border_1()
            .border_color(palette::border_light())
            .child(
                plate::mono_label()
                    .text_color(palette::text_bright())
                    .child(name.clone()),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(palette::text_bright())
                    .child(means),
            )
            .child(value(year.to_string(), now))
            .children(usual.map(|usual| value(rox_i18n::t!("recap-usual-year").to_string(), usual)))
    }

    /// What a genre's band says under the pointer: the genre, the tick and its time there, its
    /// time over the whole chart, and that a click plays it.
    fn genre_tip(
        &self,
        (name, ink): (&SharedString, Rgba),
        tick: SharedString,
        tick_ms: u64,
        (over, over_ms): (SharedString, u64),
        play: bool,
        at: Point<Pixels>,
    ) -> Div {
        // Kept inside the stream's own box: what's laid out after the stream paints over
        // anything of it that hangs out.
        let tip_h = GENRE_TIP_H + if play { GENRE_TIP_LINE } else { 0. };
        let field = self.genre_bounds.get();
        let view = self.view_bounds.get();
        let view_top = f32::from(view.origin.y - field.origin.y);
        let (left, top) = tip_place(
            (f32::from(at.x), f32::from(at.y)),
            (GENRE_TIP_W, tip_h),
            (f32::from(field.size.width), f32::from(field.size.height)),
            (view_top, view_top + f32::from(view.size.height)),
        );

        div()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(GENRE_TIP_W))
            .flex()
            .flex_col()
            .gap(px(2.))
            .p(tokens::SPACE_SM)
            .rounded(tokens::RADIUS)
            .bg(self.style.raised())
            .border_1()
            .border_color(palette::border_light())
            .child(charts::key_entry(
                Mark::Filled(ink),
                name.clone(),
                self.style.draw(),
            ))
            .child(plate::mono_label().child(tick))
            .child(
                plate::display()
                    .text_size(px(16.))
                    .text_color(palette::text_bright())
                    .child(SharedString::from(fmt_listened(tick_ms))),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(palette::text_secondary())
                    .child(rox_i18n::t!(
                        "recap-tip-time",
                        what = over.to_string(),
                        time = fmt_listened(over_ms)
                    )),
            )
            .when(play, |d| {
                d.child(
                    plate::mono_label()
                        .text_color(palette::text_faint())
                        .child(rox_i18n::t!("recap-click-play")),
                )
            })
    }

    /// The page of every year: the time since the first one, a line a year, how the genres'
    /// shares moved, and the artists' lifelines.
    fn all_page(
        &self,
        life: &Lifetime,
        sheet: &Sheet,
        layout: Layout,
        on_screen: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let draw = self.style.draw();
        let (newest, oldest) = (
            life.years.first().map_or(0, |year| year.year),
            life.years.last().map_or(0, |year| year.year),
        );
        let covers = match oldest == newest {
            true => newest.to_string(),
            false => format!("{oldest}-{newest}"),
        };

        let total = life.years.iter().map(|year| year.total).sum();
        let time = round_time(total);
        let headline = rox_i18n::t!(
            "recap-all-headline",
            year = oldest.to_string(),
            time = time.clone()
        );
        let plays: u64 = life.years.iter().map(|year| year.plays).sum();
        let plays = rox_i18n::t!("stats-plays-count", count = plays);

        let inks = sheet.inks(self.colours, GENRES);
        let stream = self
            .life_stream(life, layout)
            .and_then(|ask| self.stream_block(ask, &inks, on_screen, cx));

        div()
            .w(px(layout.width))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(28.))
            .p(px(layout.pad))
            .child(masthead(
                on_screen.then(|| self.crumbs(cx)),
                covers,
                (&headline, &time),
                total,
                plays,
                layout.scale,
                self.style,
            ))
            .child(self.year_rows(life, on_screen, cx))
            .children(stream)
            .children(lifelines_block(
                life,
                &self.life_plays.artists,
                layout,
                draw,
                on_screen.then_some(&self.state),
            ))
    }

    /// A row a year, newest first: its weeks as one line and its time. On screen a row opens
    /// its year.
    fn year_rows(&self, life: &Lifetime, on_screen: bool, cx: &mut Context<Self>) -> Div {
        let draw = self.style.draw();
        let lines = year_lines(life);
        let wash = palette::alpha(palette::text_bright(), 0x12);

        let mut body = div().flex().flex_col();
        for (ix, (year, heights)) in life.years.iter().zip(lines).enumerate() {
            let row = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_SM)
                .h(px(YEAR_ROW_H))
                .px(px(4.))
                .child(
                    plate::mono_label()
                        .w(px(YEAR_LABEL_W))
                        .flex_none()
                        .text_color(palette::text_bright())
                        .child(SharedString::from(year.year.to_string())),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(charts::year_line(heights, draw)),
                )
                .child(
                    div()
                        .w(px(78.))
                        .flex_none()
                        .text_xs()
                        .text_right()
                        .text_color(palette::text_muted())
                        .child(SharedString::from(round_time(year.total))),
                );

            body = match on_screen {
                false => body.child(row),

                true => {
                    let open = year.year;
                    body.child(
                        row.id(("recap-year-row", ix))
                            .cursor_pointer()
                            .hover(move |s| s.bg(wash))
                            .on_click(cx.listener(move |this, _, _, cx| this.show(open, cx))),
                    )
                }
            };
        }

        section(
            rox_i18n::t!("recap-all-rows"),
            on_screen.then(|| rox_i18n::t!("recap-all-rows-sub")),
            body,
        )
    }

    /// The page of whichever level is showing, if its read has brought one.
    fn level_page(
        &self,
        sheet: &Sheet,
        layout: Layout,
        on_screen: bool,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        match self.level {
            Level::All => {
                let life = self.lifetime.clone()?;
                Some(self.all_page(&life, sheet, layout, on_screen, cx))
            }

            Level::Year => {
                let recap = self.recap.clone()?;
                Some(self.page(&recap, sheet, layout, on_screen, cx))
            }

            Level::Month(month) => {
                let recap = self.recap.clone()?;
                Some(self.month_page(&recap, month, sheet, layout, on_screen, cx))
            }

            Level::Week(week) => {
                let recap = self.recap.clone()?;
                Some(self.week_page(&recap, week, sheet, layout, on_screen, cx))
            }

            Level::Day(date) => {
                let recap = self.recap.clone().filter(|r| r.year == date.year())?;
                let day = self.day.clone().filter(|day| day.date == date)?;
                Some(self.day_page(&recap, &day, sheet, layout, on_screen, cx))
            }
        }
    }

    /// The year's albums as a strip in the order they were first heard, each under its date.
    /// On screen, one the library holds plays on a click and has the album menu.
    fn arrivals(
        &self,
        recap: &Recap,
        trends: &YearTrends,
        layout: Layout,
        on_screen: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let per_row = match layout.cards {
            4 => ARRIVALS_ROW,
            _ => ARRIVALS_ROW / 2,
        };
        let gap = 8.;
        let side = (layout.inner() - gap * (per_row - 1) as f32) / per_row as f32;

        let mut grid = div().flex().flex_col().gap(tokens::SPACE_MD);
        for (lane, chunk) in trends.arrivals.chunks(per_row).enumerate() {
            let mut row = div().flex().flex_row().gap(px(gap));

            for (col, arrival) in chunk.iter().enumerate() {
                let ix = lane * per_row + col;
                let album = &arrival.album;
                let date = chrono::TimeZone::timestamp_opt(&chrono::Local, arrival.first, 0)
                    .single()
                    .map(|at| {
                        rox_i18n::format::format_month_day(
                            at.year(),
                            at.month() as u8,
                            at.day() as u8,
                        )
                    })
                    .unwrap_or_default();

                let face = div()
                    .w(px(side))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .size(px(side))
                            .overflow_hidden()
                            .rounded(self.style.art_radius())
                            .child(album_face(album, self.cover(&album.art, cx))),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette::text_bright())
                            .truncate()
                            .child(SharedString::from(album.name.clone())),
                    )
                    .child(
                        plate::mono_label()
                            .truncate()
                            .child(SharedString::from(date)),
                    );

                // The flags run in the top albums' order, which isn't this one.
                let playable = on_screen
                    && recap
                        .albums
                        .iter()
                        .position(|top| top.name == album.name)
                        .is_some_and(|at| recap.playable.albums.get(at) == Some(&true));

                row = match playable {
                    false => row.child(face),

                    true => {
                        let name = album.name.clone();
                        let face =
                            face.id(("recap-arrival", ix))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    listen_play::play_name(&this.state, Rollup::Album, &name, cx);
                                }));

                        row.child(div().id(("recap-arrival-menu", ix)).child(
                            listen_play::with_name_menu(
                                face,
                                self.state.clone(),
                                Rollup::Album,
                                album.name.clone(),
                            ),
                        ))
                    }
                };
            }
            grid = grid.child(row);
        }

        section(
            rox_i18n::t!("recap-arrivals"),
            Some(rox_i18n::t!("recap-arrivals-sub")),
            grid,
        )
    }
}

/// Time read at a glance: whole hours once there's an hour, minutes before that.
fn round_time(ms: u64) -> String {
    let minutes = ms / 60_000;

    if minutes < 60 {
        return rox_i18n::t!("span-minutes", count = minutes).to_string();
    }
    rox_i18n::t!("span-hours", count = minutes / 60).to_string()
}

/// A listening time of a day or more in the unit it reads best in: days up to two months,
/// months up to two years, years after that. One decimal under ten of a unit, none from ten.
fn in_longer_units(ms: u64) -> Option<String> {
    const DAY_MS: f64 = 86_400_000.;
    const YEAR_DAYS: f64 = 365.;
    const MONTH_DAYS: f64 = YEAR_DAYS / 12.;

    let days = ms as f64 / DAY_MS;
    if days < 1. {
        return None;
    }

    let (key, count) = match days {
        days if days < MONTH_DAYS * 2. => ("span-days", days),
        days if days < YEAR_DAYS * 2. => ("span-months", days / MONTH_DAYS),
        days => ("span-years", days / YEAR_DAYS),
    };

    // Rounded here and handed over as a number, so each language picks its own plural for it.
    let tenths = (count * 10.).round() / 10.;
    let count = match tenths < 10. && tenths.fract() != 0. {
        true => rox_i18n::format::fraction(tenths, 1),
        false => rox_i18n::format::fraction(count.round(), 0),
    };

    Some(rox_i18n::t!(key, count = count).to_string())
}

/// As many sleeves as fill whole rows, so the grid never ends on a ragged one. A year with
/// fewer albums than a row shows them all.
fn sleeve_count(albums: usize) -> usize {
    let shown = albums.min(SLEEVES);
    match shown < SLEEVE_COLS {
        true => shown,
        false => shown - shown % SLEEVE_COLS,
    }
}

/// Each week's line as heights from 0 to 1, one per hour from Monday midnight, on one scale for
/// the whole year. Smoothed across neighbouring hours, weeks running into each other, so a
/// listen reads as a rise rather than a step. The curve lifts quiet hours so a year with one
/// huge night still draws the rest.
fn ridge_lines(weeks: &[[u64; WEEK_HOURS]]) -> Vec<Vec<f32>> {
    // About three hours either side, then a little of the weeks either side, so neighbouring
    // lines move together in bands the way the site's do.
    const HOURS: [f32; 13] = [
        0.01, 0.03, 0.06, 0.1, 0.13, 0.15, 0.16, 0.15, 0.13, 0.1, 0.06, 0.03, 0.01,
    ];
    const WEEKS: [f32; 5] = [0.1, 0.2, 0.4, 0.2, 0.1];
    const LIFT: f32 = 0.7;

    let flat: Vec<f32> = weeks.iter().flatten().map(|&ms| ms as f32).collect();
    let by_hour = blur(&flat, &HOURS, 1);
    let smooth = blur(&by_hour, &WEEKS, WEEK_HOURS);

    let peak = smooth.iter().copied().fold(0., f32::max);
    if peak <= 0. {
        return vec![vec![0.; WEEK_HOURS]; weeks.len()];
    }

    smooth
        .chunks(WEEK_HOURS)
        .map(|week| week.iter().map(|v| (v / peak).powf(LIFT)).collect())
        .collect()
}

/// Each year's weeks as heights from 0 to 1, in the years' own order, every line as long as
/// the longest year. A year keeps its own shape, its tallest week standing as high as the year
/// was long beside the longest one, so a quiet year still shows when it was heard and a loud
/// one still towers. Smoothed a little across neighbouring weeks.
fn year_lines(life: &Lifetime) -> Vec<Vec<f32>> {
    const WEEKS: [f32; 3] = [0.25, 0.5, 0.25];
    /// How high the quietest year's tallest week stands.
    const FLOOR: f32 = 0.22;

    let longest = life.years.iter().map(|year| year.weeks.len()).max();
    let most = life.years.iter().map(|year| year.total).max().unwrap_or(0);

    life.years
        .iter()
        .map(|year| {
            let mut weeks: Vec<f32> = year.weeks.iter().map(|&ms| ms as f32).collect();
            weeks.resize(longest.unwrap_or(0), 0.);

            let smooth = blur(&weeks, &WEEKS, 1);
            let peak = smooth.iter().copied().fold(0., f32::max);
            if peak <= 0. || most == 0 {
                return vec![0.; smooth.len()];
            }

            let stands = FLOOR + (1. - FLOOR) * year.total as f32 / most as f32;
            smooth.into_iter().map(|v| v / peak * stands).collect()
        })
        .collect()
}

/// Each value as the weighted sum of its neighbours `stride` apart, the kernel centred on it.
/// Past either end counts as nothing.
fn blur(values: &[f32], kernel: &[f32], stride: usize) -> Vec<f32> {
    let reach = kernel.len() / 2;

    (0..values.len())
        .map(|i| {
            kernel
                .iter()
                .enumerate()
                .filter_map(|(k, w)| {
                    let at = (i + k * stride).checked_sub(reach * stride)?;
                    values.get(at).map(|v| v * w)
                })
                .sum()
        })
        .collect()
}

/// A small stable hash, so a year draws its line colours the same way every time.
fn mix_bits(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// Hours to a flat on a stepped ridge, and to a cell on a ridge grid.
const RIDGE_BIN: usize = 4;

/// The year's weeks as stacked contour lines on a unit field, January at the back and December
/// in front. The field climbs a little to the right, as the site's hero does, and each line's
/// height on top of that is the listening in its hour. Drawing and pointing both go through it,
/// so a pick lands on the line drawn under the pointer.
#[derive(Default)]
struct RidgeField {
    draw: Draw,
    /// Per week, its points as (across, down), across from 0 to 1.
    rows: Vec<Vec<(f32, f32)>>,
    /// Per week, how much of each `RIDGE_BIN` hours was heard, from 0 to 1. A grid draws these
    /// in place of the lines.
    cells: Vec<Vec<f32>>,
    /// The highest point any line reaches, the top of the box.
    highest: f32,
    /// From the highest point to the lowest.
    span: f32,
}

impl RidgeField {
    fn new(lines: &[Vec<f32>], draw: Draw) -> RidgeField {
        let count = lines.len();
        if count == 0 {
            return RidgeField::default();
        }

        let (amp, climb) = (0.38, 0.14);
        let depth = 1. - amp - climb;
        let across = |k: usize| k as f32 / (WEEK_HOURS - 1) as f32;

        let rows: Vec<Vec<(f32, f32)>> = lines
            .iter()
            .enumerate()
            .map(|(i, line)| {
                let base = amp + climb + depth * i as f32 / (count - 1).max(1) as f32;
                (0..line.len())
                    .map(|k| {
                        // A stepped line holds a bin's highest hour, and its place on the
                        // climb, across the whole bin, so the bin draws flat.
                        let (from, rise) = match draw {
                            Draw::Step => {
                                let from = k - k % RIDGE_BIN;
                                let bin = &line[from..(from + RIDGE_BIN).min(line.len())];
                                (from, bin.iter().copied().fold(0., f32::max))
                            }

                            _ => (k, line[k]),
                        };

                        let tilt = across(from);
                        (across(k), base - climb * tilt * tilt - rise * amp)
                    })
                    .collect()
            })
            .collect();

        // Averaging a bin pulls the peak down, so the cells are set back on a scale of their
        // own: the fullest one is 1.
        let binned: Vec<Vec<f32>> = lines
            .iter()
            .map(|line| {
                line.chunks(RIDGE_BIN)
                    .map(|bin| bin.iter().sum::<f32>() / bin.len() as f32)
                    .collect()
            })
            .collect();
        let fullest = binned.iter().flatten().copied().fold(0., f32::max);
        let cells = binned
            .into_iter()
            .map(|week| {
                week.into_iter()
                    .map(|heard| match fullest > 0. {
                        true => heard / fullest,
                        false => 0.,
                    })
                    .collect()
            })
            .collect();

        let highest = rows.iter().flatten().map(|p| p.1).fold(f32::MAX, f32::min);
        let lowest = rows.iter().flatten().map(|p| p.1).fold(f32::MIN, f32::max);

        RidgeField {
            draw,
            rows,
            cells,
            highest,
            span: (lowest - highest).max(f32::EPSILON),
        }
    }

    /// A field point in a box `width` by `height`, its top left at the origin. A pixel of room
    /// is kept top and bottom so a stroke on the edge isn't cut.
    fn place(&self, (u, y): (f32, f32), width: f32, height: f32) -> (f32, f32) {
        let room = (height - 2.).max(1.);
        (u * width, 1. + (y - self.highest) / self.span * room)
    }

    /// The week whose line passes nearest the point, and the day the point is over, for a point
    /// in a box `width` by `height`. A tie goes to the later week, which is drawn in front. On
    /// a grid the week is the row the point is in.
    fn pick(&self, x: f32, y: f32, width: f32, height: f32) -> Option<(usize, usize)> {
        if self.rows.is_empty() || width <= 0. || height <= 0. {
            return None;
        }

        let u = (x / width).clamp(0., 1.);
        let day = ((u * 7.) as usize).min(6);

        if self.draw == Draw::Block {
            let row = (y / height).clamp(0., 1.) * self.rows.len() as f32;
            return Some(((row as usize).min(self.rows.len() - 1), day));
        }

        let k = (u * (WEEK_HOURS - 1) as f32).round() as usize;
        let room = (height - 2.).max(1.);
        let down = self.highest + (y - 1.) / room * self.span;

        let (week, _) =
            self.rows
                .iter()
                .enumerate()
                .fold((0, f32::MAX), |(best, gap), (i, row)| match row.get(k) {
                    Some(&(_, at)) if (at - down).abs() <= gap => (i, (at - down).abs()),
                    _ => (best, gap),
                });

        Some((week, day))
    }
}

/// The ridge field drawn into its box, the way its style draws: straight lines, stepped ones,
/// curves that hide what's behind them, or a grid of cells. With a week picked, that week draws
/// in the accent and the rest dim, and the picked day is shaded.
fn ridge_field(field: Arc<RidgeField>, year: i32, picked: Option<(usize, usize)>) -> AnyElement {
    // The look's accent family, as rox.music draws its ridges, with the bright ink for contrast.
    let inks: [Rgba; 3] = [
        palette::accent(),
        palette::highlight(),
        palette::text_bright(),
    ];
    let lit = palette::accent();
    let band = palette::alpha(palette::accent(), 0x18);
    let ground = palette::bg_root();

    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, _, window, _| {
            if field.rows.is_empty() {
                return;
            }

            let (left, top) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
            let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
            let draw = field.draw;

            let shade_day = |window: &mut Window| {
                let Some((_, day)) = picked else {
                    return;
                };

                let (from, to) = (width * day as f32 / 7., width * (day + 1) as f32 / 7.);
                window.paint_quad(fill(
                    Bounds::from_corners(
                        point(px(left + from), px(top)),
                        point(px(left + to), px(top + height)),
                    ),
                    band,
                ));
            };

            if draw == Draw::Block {
                paint_ridge_grid(&field, bounds, picked, lit, window);
                shade_day(window);
                return;
            }

            // Curves are filled to the floor, which would bury a band drawn first.
            if draw != Draw::Soft {
                shade_day(window);
            }

            let place = |p: (f32, f32)| {
                let (x, y) = field.place(p, width, height);
                point(px(left + x), px(top + y))
            };

            // A week's line added to a path, left to right.
            let trace = |row: &[(f32, f32)], path: &mut PathBuilder| match draw {
                Draw::Step => {
                    let mut before: Option<Point<Pixels>> = None;
                    for (k, &p) in row.iter().enumerate() {
                        let at = place(p);
                        match before {
                            None => path.move_to(at),

                            Some(before) if before.y != at.y => {
                                path.line_to(point(at.x, before.y));
                                path.line_to(at);
                            }

                            Some(_) if k + 1 == row.len() => path.line_to(at),

                            Some(_) => {}
                        }
                        before = Some(at);
                    }
                }

                // Through every third hour: a curve through each one wobbles.
                Draw::Soft => {
                    let last = row.len().saturating_sub(1);
                    let mut before: Option<Point<Pixels>> = None;
                    for (k, &p) in row.iter().enumerate() {
                        if k % 3 != 0 && k != last {
                            continue;
                        }

                        let at = place(p);
                        match before {
                            None => path.move_to(at),

                            Some(before) => {
                                let half = (before.x + at.x) / 2.;
                                path.cubic_bezier_to(at, point(half, before.y), point(half, at.y));
                            }
                        }
                        before = Some(at);
                    }
                }

                _ => {
                    for (k, &p) in row.iter().enumerate() {
                        match k {
                            0 => path.move_to(place(p)),
                            _ => path.line_to(place(p)),
                        }
                    }
                }
            };

            let stroke = |row: &[(f32, f32)], thickness: f32, dashed: bool| {
                let mut path = PathBuilder::stroke(px(thickness));
                if dashed {
                    path = path.dash_array(&[px(4.), px(3.)]);
                }
                trace(row, &mut path);
                path.build().ok()
            };

            // The line and everything under it, to hide the weeks behind.
            let under = |row: &[(f32, f32)]| {
                let mut path = PathBuilder::fill();
                trace(row, &mut path);
                path.line_to(point(px(left + width), px(top + height)));
                path.line_to(point(px(left), px(top + height)));
                path.close();
                path.build().ok()
            };

            let thickness = match draw {
                Draw::Step => 1.2,
                Draw::Soft => 1.3,
                Draw::Wire => 0.75,
                _ => 1.,
            };
            let dim = if picked.is_some() { 0.25 } else { 1. };

            for (i, row) in field.rows.iter().enumerate() {
                let is_picked = picked.is_some_and(|(week, _)| week == i);

                // A filled line hides what's behind it, so the picked one keeps its place in
                // the stack. The others bring it to the front once the rest are down.
                if draw == Draw::Soft {
                    if let Some(path) = under(row) {
                        window.paint_path(path, ground);
                    }
                } else if is_picked {
                    continue;
                }

                let bits = mix_bits(year as u64 ^ ((i as u64) << 20));
                let pick = (bits & 0xff) as f32 / 255.;
                let ink = match pick {
                    p if p < 0.62 => inks[0],
                    p if p < 0.8 => inks[1],
                    _ => inks[2],
                };
                let alpha = (0.35 + 0.6 * ((bits >> 8) & 0xff) as f32 / 255.) * dim;

                let path = match is_picked {
                    true => stroke(row, 2., false).map(|path| (path, lit)),
                    false => stroke(row, thickness, draw == Draw::Wire && pick >= 0.62)
                        .map(|path| (path, palette::alpha(ink, (alpha * 255.) as u8))),
                };
                if let Some((path, color)) = path {
                    window.paint_path(path, color);
                }
            }

            if draw == Draw::Soft {
                shade_day(window);
                return;
            }

            if let Some((week, _)) = picked
                && let Some(path) = field.rows.get(week).and_then(|row| stroke(row, 2., false))
            {
                window.paint_path(path, lit);
            }
        },
    )
    .w_full()
    .h(px(RIDGE_H))
    .into_any_element()
}

/// The field as a grid: a row per week, a cell per `RIDGE_BIN` hours, each inked by how much
/// of it was heard. With a week picked, the other rows fade.
fn paint_ridge_grid(
    field: &RidgeField,
    bounds: Bounds<Pixels>,
    picked: Option<(usize, usize)>,
    ink: Rgba,
    window: &mut Window,
) {
    let (left, top) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
    let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let row_h = height / field.cells.len().max(1) as f32;

    window.paint_quad(fill(bounds, palette::alpha(ink, 0x14)));

    for (i, cells) in field.cells.iter().enumerate() {
        let fade = match picked {
            Some((week, _)) if week != i => 0.3,
            _ => 1.,
        };
        let cell_w = width / cells.len().max(1) as f32;

        // Whole pixels, a pixel of ground between rows and between cells.
        let (y0, y1) = (
            (top + i as f32 * row_h).round(),
            (top + (i + 1) as f32 * row_h).round() - 1.,
        );

        for (j, &heard) in cells.iter().enumerate() {
            if heard < 0.04 {
                continue;
            }

            // A cell with anything in it starts a fifth of the way in, clear of the ground.
            let strength = (0.2 + 0.8 * heard.clamp(0., 1.).powf(0.75)) * fade;

            let (x0, x1) = (
                (left + j as f32 * cell_w).round(),
                (left + (j + 1) as f32 * cell_w).round() - 1.,
            );
            window.paint_quad(fill(
                Bounds::from_corners(point(px(x0), px(y0)), point(px(x1), px(y1))),
                palette::alpha(ink, (strength * 255.) as u8),
            ));
        }

        // The picked week is boxed: on a quiet week there's no ink to show which row it is.
        if picked.is_some_and(|(week, _)| week == i) {
            window.paint_quad(quad(
                Bounds::from_corners(
                    point(px(left), px(y0 - 1.)),
                    point(px(left + width), px(y1 + 1.)),
                ),
                px(0.),
                gpui::transparent_black(),
                px(1.),
                ink,
                BorderStyle::default(),
            ));
        }
    }
}

/// The first and last day of a week of the year that are in the year. Weeks run Monday to
/// Sunday, the first one holding January 1.
pub(crate) fn week_span(year: i32, week: usize) -> Option<(NaiveDate, NaiveDate)> {
    let days: Vec<NaiveDate> = (0..7).filter_map(|day| week_day(year, week, day)).collect();
    Some((*days.first()?, *days.last()?))
}

/// Which week of its year a date is in, 0 for the one holding January 1.
pub(crate) fn week_of(date: NaiveDate) -> usize {
    let lead = date
        .with_ordinal(1)
        .map_or(0, |first| first.weekday().num_days_from_monday());

    (date.ordinal0() + lead) as usize / 7
}

/// A week's days as one line, and one date alone for a week the year has a single day of.
fn week_name(from: NaiveDate, to: NaiveDate) -> SharedString {
    let short = |date: NaiveDate| {
        rox_i18n::format::format_month_day(date.year(), date.month() as u8, date.day() as u8)
    };

    match from == to {
        true => short(from).into(),
        false => rox_i18n::t!("recap-week", from = short(from), to = short(to)),
    }
}

/// The date of a weekday, 0 for Monday, in a week of the year. None when it falls in the year
/// before or after.
fn week_day(year: i32, week: usize, day: usize) -> Option<NaiveDate> {
    let jan_first = NaiveDate::from_ymd_opt(year, 1, 1)?;
    let lead = jan_first.weekday().num_days_from_monday() as i64;
    let offset = (week * 7 + day) as i64 - lead;
    let date = jan_first.checked_add_signed(chrono::Duration::days(offset))?;

    (date.year() == year).then_some(date)
}

/// Where the ridge tooltip goes, as its left and top inside the field. It keeps to the field
/// when it fits there and to the visible part of the page when it doesn't. `view` is the
/// visible span of the page in the field's coordinates, top and bottom.
fn tip_place(at: (f32, f32), tip: (f32, f32), field: (f32, f32), view: (f32, f32)) -> (f32, f32) {
    let ((x, y), (tip_w, tip_h), (width, height)) = (at, tip, field);

    let right = x + 14.;
    let left = match right + tip_w <= width {
        true => right,
        false => (x - 14. - tip_w).max(0.).min((width - tip_w).max(0.)),
    };

    let (mut lo, mut hi) = (view.0.max(0.), view.1.min(height));
    if hi - lo < tip_h {
        (lo, hi) = view;
    }

    let below = y + TIP_BELOW;
    let above = y - TIP_ABOVE - tip_h;
    let fits_below = below + tip_h <= hi;
    let fits_above = above >= lo;
    let top = match (y > height / 2., fits_below, fits_above) {
        (true, _, true) | (false, false, true) => above,
        (_, true, _) => below,
        _ => below.min(hi - tip_h).max(lo),
    };

    (left, top)
}

/// The tooltip's height before it has been laid out once: the fixed lines, plus the list.
fn tip_guess(artists: usize, song: bool) -> f32 {
    let list = match artists {
        0 => 0.,
        n => 20. + 18. * n as f32 + if song { 18. } else { 0. },
    };
    16. + 2. + 16. + 24. + 34. + list
}

impl RecapWindow {
    /// What's under the pointer on the ridge field: the week's dates and time, the day's with
    /// its top artist, and what the week was spent on.
    fn ridge_tip(&self, recap: &Recap, hover: RidgeHover, cx: &mut Context<Self>) -> AnyElement {
        let Some(hours) = recap.weeks.get(hover.week) else {
            return div().into_any_element();
        };
        let spent = |ms: u64| match ms {
            0 => rox_i18n::t!("recap-week-quiet").to_string(),
            ms => fmt_listened(ms),
        };

        let dates = week_span(recap.year, hover.week).map(|(from, to)| week_name(from, to));
        let week_ms: u64 = hours.iter().sum();
        let day_ms: u64 = hours[hover.day * 24..(hover.day + 1) * 24].iter().sum();

        let date = week_day(recap.year, hover.week, hover.day);
        let day_artist = date
            .filter(|_| day_ms > 0)
            .and_then(|date| recap.day_artists.get(date.ordinal0() as usize))
            .and_then(|top| top.as_ref());
        let day = date.map(|date| {
            let name = rox_i18n::format::format_weekday_month_day(
                date.year(),
                date.month() as u8,
                date.day() as u8,
            );
            match day_artist {
                Some(top) => rox_i18n::t!(
                    "recap-week-day-artist",
                    day = name,
                    time = spent(day_ms),
                    artist = top.name.clone()
                ),
                None => rox_i18n::t!("recap-week-day", day = name, time = spent(day_ms)),
            }
        });

        // A quiet week shows no list, whatever the year read for it.
        let top = recap.week_tops.get(hover.week).filter(|_| week_ms > 0);
        let artists = top.map(|top| top.artists.as_slice()).unwrap_or_default();
        let song = top.and_then(|top| top.song.as_ref());

        // Placement reads the height this week's tooltip laid out at, and guesses until then.
        let (seen_week, seen_h) = self.tip_height.get();
        let tip_h = match seen_week == hover.week && seen_h > 0. {
            true => seen_h,
            false => tip_guess(artists.len(), song.is_some()) + if week_ms > 0 { 18. } else { 0. },
        };
        let field = self.ridge_bounds.get();
        let view = self.view_bounds.get();
        let view_top = f32::from(view.origin.y - field.origin.y);
        let (left, top) = tip_place(
            (f32::from(hover.at.x), f32::from(hover.at.y)),
            (TIP_W, tip_h),
            (f32::from(field.size.width), f32::from(field.size.height)),
            (view_top, view_top + f32::from(view.size.height)),
        );

        let measured = self.tip_height.clone();
        let (week, me) = (hover.week, cx.entity_id());

        div()
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(TIP_W))
            .flex()
            .flex_col()
            .gap(px(2.))
            .p(tokens::SPACE_SM)
            .rounded(tokens::RADIUS)
            .bg(self.style.raised())
            .border_1()
            .border_color(palette::border_light())
            .child(
                canvas(
                    move |b, window, _| {
                        let height = f32::from(b.size.height);
                        let (was_week, was) = measured.get();

                        // A notify while drawing doesn't draw again, so place it on the next frame.
                        if was_week != week || (was - height).abs() > 0.5 {
                            measured.set((week, height));
                            window.on_next_frame(move |_, cx| cx.notify(me));
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .when_some(dates, |d, dates| {
                d.child(plate::mono_label().truncate().child(dates))
            })
            .child(
                plate::display()
                    .text_size(px(16.))
                    .text_color(palette::text_bright())
                    .child(SharedString::from(spent(week_ms))),
            )
            .when_some(day, |d, day| {
                d.child(
                    div()
                        .text_xs()
                        .text_color(palette::text_secondary())
                        .child(day),
                )
            })
            .when(!artists.is_empty(), |d| {
                d.child(
                    plate::mono_label()
                        .pt(tokens::SPACE_XS)
                        .truncate()
                        .child(rox_i18n::t!("recap-week-most")),
                )
                .children(artists.iter().map(tip_artist))
            })
            .when_some(song.filter(|_| !artists.is_empty()), |d, song| {
                d.child(
                    div()
                        .text_xs()
                        .text_color(palette::text_secondary())
                        .truncate()
                        .child(song_line(song)),
                )
            })
            .when(week_ms > 0, |d| {
                d.child(
                    plate::mono_label()
                        .pt(tokens::SPACE_XS)
                        .text_color(palette::text_faint())
                        .truncate()
                        .child(rox_i18n::t!("recap-week-click")),
                )
            })
            .into_any_element()
    }

    /// Opens the week under the pointer.
    fn open_week(&mut self, cx: &mut Context<Self>) {
        if self.shot.is_some() {
            return;
        }
        let (Some(recap), Some(hover)) = (self.recap.clone(), self.ridge_hover) else {
            return;
        };

        if heard_in(&recap, hover.week) {
            self.show_week(hover.week, cx);
        }
    }

    /// Plays what was heard in `span`, queued as `order` says. `nothing` is what to say when
    /// none of it is in the library.
    fn replay(
        &mut self,
        (since, until): (i64, i64),
        order: Replay,
        nothing: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.shot.is_some() {
            return;
        }

        let origin = window.window_handle();
        let library = self.state.library.clone();
        self.week_read.read(
            &library,
            "recap replay",
            cx,
            |this| &mut this.week_read,
            move |conn| recap::listens_between(conn, since, until),
            move |this, heard, cx| {
                this.land_replay(heard, order.clone(), nothing.clone(), origin, cx)
            },
        );
    }

    fn land_replay(
        &mut self,
        heard: Vec<(TrackPlays, bool)>,
        order: Replay,
        nothing: SharedString,
        origin: gpui::AnyWindowHandle,
        cx: &mut Context<Self>,
    ) {
        let (rows, held): (Vec<TrackPlays>, Vec<bool>) = heard.into_iter().unzip();
        let files = listen_play::local_files(self.state.library.read(cx), &rows);
        let ids = listen_play::heard_ids(&rows, &held, &files);

        let queued = match order {
            Replay::Heard(from) => {
                let stamped: Vec<(i64, Option<i64>)> =
                    rows.iter().map(|row| row.last_played).zip(ids).collect();
                listen_play::heard_queue(&stamped, from, QUEUE_CAP)
            }

            Replay::TopFirst(lead) => {
                let by: Vec<(&str, u64, Option<i64>)> = rows
                    .iter()
                    .zip(ids)
                    .map(|(row, id)| (row.artist.as_str(), u64::from(row.duration_ms), id))
                    .collect();
                let lead: Vec<&str> = lead.iter().map(String::as_str).collect();

                listen_play::heard_by_artist(&by, &lead, QUEUE_CAP).map(|queue| (queue, 0))
            }
        };
        let Some((queue, start)) = queued else {
            cx.defer(move |cx| {
                Toast::new(Tone::Info, nothing).post(origin, cx);
            });
            return;
        };

        listen_play::play_ids(&self.state, &queue, start, true, cx);
    }
}

/// Whether anything was heard in a week of the year.
fn heard_in(recap: &Recap, week: usize) -> bool {
    recap
        .weeks
        .get(week)
        .is_some_and(|hours| hours.iter().any(|&ms| ms > 0))
}

fn song_line(song: &TrackPlays) -> SharedString {
    match song.artist.is_empty() {
        true => song.title.clone().into(),
        false => rox_i18n::t!(
            "recap-week-song",
            title = song.title.clone(),
            artist = song.artist.clone()
        ),
    }
}

/// One of a week's top artists: the name, cut short, and its time.
fn tip_artist(row: &NamePlays) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_SM)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_xs()
                .text_color(palette::text_bright())
                .truncate()
                .child(SharedString::from(row.name.clone())),
        )
        .child(
            plate::mono_label()
                .flex_none()
                .child(SharedString::from(round_time(row.plays))),
        )
}

/// The days of the year summed by week, for the longest day's bars.
fn weekly(days: &[u64]) -> Vec<u64> {
    days.chunks(7).map(|week| week.iter().sum()).collect()
}

fn card(style: Style, label: SharedString, value: String, sub: String) -> Div {
    let frame = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(4.))
        .p(tokens::SPACE_MD);

    style
        .framed(frame)
        .child(plate::mono_label().truncate().child(label))
        .child(
            plate::display()
                .text_size(px(CARD_VALUE_SIZE))
                .text_color(palette::text_bright())
                .truncate()
                .child(SharedString::from(value)),
        )
        .child(
            div()
                .text_xs()
                .text_color(palette::text_secondary())
                .truncate()
                .child(SharedString::from(sub)),
        )
}

/// Cards `per_row` to a row, each row as tall as its tallest card. A short last row keeps the
/// cards' width.
fn card_rows(cards: Vec<Div>, per_row: usize) -> Div {
    let per_row = per_row.max(1);
    let mut rows = div().flex().flex_col().gap(px(CARD_GAP));
    let mut cards = cards.into_iter().peekable();

    while cards.peek().is_some() {
        let mut row = div().flex().flex_row().gap(px(CARD_GAP));
        for _ in 0..per_row {
            row = row.child(cards.next().unwrap_or_else(|| div().flex_1().min_w_0()));
        }
        rows = rows.child(row);
    }

    rows
}

/// One bar per amount, the picked one in the accent, all standing on the chart's floor at the
/// card's foot. A style draws them plain, round-topped, as stacks of cells or as outlines.
fn mini_bars(amounts: &[u64], picked: usize, draw: Draw) -> Div {
    let amounts = amounts.to_vec();
    let (rest, lit) = (palette::alpha(palette::accent(), 0x59), palette::accent());

    let chart = canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, _, window, _| {
            let scale = window.scale_factor();
            let left = (f32::from(bounds.origin.x) * scale).round();
            let right = (f32::from(bounds.right()) * scale).round();
            let top = (f32::from(bounds.origin.y) * scale).round();
            let floor = (f32::from(bounds.bottom()) * scale).round();

            // A box from device pixels, measured up from the floor.
            let boxed = |bar: &Bar, from: f32, to: f32| {
                Bounds::from_corners(
                    point(px((left + bar.x0) / scale), px((floor - to) / scale)),
                    point(px((left + bar.x1) / scale), px((floor - from) / scale)),
                )
            };

            for (ix, bar) in bar_rects(&amounts, right - left, floor - top, scale)
                .into_iter()
                .enumerate()
            {
                let color = if ix == picked { lit } else { rest };
                let wide = bar.x1 - bar.x0 >= 4. * scale;
                let whole = boxed(&bar, 0., bar.height);

                match draw {
                    // Cells three pixels tall with one between, counted up from the floor.
                    Draw::Block => {
                        let (cell, gap) = (3. * scale.round().max(1.), scale.round().max(1.));
                        let mut from = 0.;
                        while from < bar.height {
                            let to = (from + cell).min(bar.height);
                            window.paint_quad(fill(boxed(&bar, from, to), color));
                            from += cell + gap;
                        }
                    }

                    Draw::Wire if wide => window.paint_quad(quad(
                        whole,
                        px(0.),
                        palette::alpha(color, 0x30),
                        px(1.),
                        color,
                        BorderStyle::default(),
                    )),

                    _ => {
                        let round = match draw {
                            Draw::Soft => px(3.),
                            Draw::Line => px(1.),
                            _ => px(0.),
                        };
                        let bar = match wide {
                            true => fill(whole, color).corner_radii(Corners {
                                top_left: round,
                                top_right: round,
                                ..Default::default()
                            }),
                            false => fill(whole, color),
                        };
                        window.paint_quad(bar);
                    }
                }
            }
        },
    )
    .w_full()
    .h(px(MINI_BARS_H));

    div().mt_auto().pt(tokens::SPACE_XS).child(chart)
}

/// A bar in device pixels, measured from the chart's left edge and standing on its floor.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Bar {
    x0: f32,
    x1: f32,
    height: f32,
}

/// The bars of a chart `width` by `height` device pixels, every edge on a whole pixel so each
/// bar's foot lands on the same row. A bar for nothing still shows as a sliver.
fn bar_rects(amounts: &[u64], width: f32, height: f32, scale: f32) -> Vec<Bar> {
    if amounts.is_empty() || width < 1. || height < 1. {
        return Vec::new();
    }

    let peak = amounts.iter().copied().max().unwrap_or(0).max(1) as f32;
    let step = width / amounts.len() as f32;
    let hair = scale.round().max(1.);
    let gap = if step >= 3. * hair { hair } else { 0. };
    let least = (height * 0.04).round().max(1.);

    amounts
        .iter()
        .enumerate()
        .map(|(ix, &ms)| {
            let x0 = (ix as f32 * step).round();
            let x1 = (((ix + 1) as f32 * step).round() - gap).max(x0 + 1.);
            let tall = (ms as f32 / peak * height).round();

            Bar {
                x0,
                x1,
                height: tall.clamp(least, height),
            }
        })
        .collect()
}

/// Measured time in the accent beside estimated time in its shade.
fn split_bar(measured: f32) -> Div {
    div()
        .mt_auto()
        .h(px(6.))
        .w_full()
        .rounded_full()
        .overflow_hidden()
        .flex()
        .flex_row()
        .bg(palette::alpha(palette::accent(), 0x40))
        .child(
            div()
                .h_full()
                .w(gpui::relative(measured.clamp(0., 1.)))
                .bg(palette::accent()),
        )
}

fn list_block(label: &'static str, body: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .child(plate::rule())
        .child(plate::mono_label().child(label))
        .child(body)
}

/// Two lists side by side, or one above the other on a narrow page.
fn two_up(left: AnyElement, right: AnyElement, stacked: bool) -> Div {
    let pair = div().flex().gap(px(28.));
    let pair = match stacked {
        true => pair.flex_col(),
        false => pair.flex_row(),
    };

    pair.child(div().flex_1().min_w_0().child(left))
        .child(div().flex_1().min_w_0().child(right))
}

fn sleeve(
    ix: usize,
    album: &NamePlays,
    art: Option<Arc<Image>>,
    side: f32,
    play: bool,
    style: Style,
) -> Div {
    let face = album_face(album, art);

    div()
        .w(px(side))
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(3.))
        .child(
            div()
                .size(px(side))
                .relative()
                .overflow_hidden()
                .rounded(style.art_radius())
                .child(face)
                .when(style == Style::Vector, |d| {
                    d.child(recap_style::cut_corner())
                })
                .child(
                    div()
                        .absolute()
                        .top(px(6.))
                        .left(px(6.))
                        .px(px(4.))
                        .rounded(px(2.))
                        .bg(palette::accent())
                        .child(
                            plate::mono_label()
                                .text_color(palette::text_on_accent())
                                .child(plate::number(ix)),
                        ),
                )
                .when(play, |d| {
                    d.child(
                        div()
                            .absolute()
                            .top(px(6.))
                            .right(px(6.))
                            .p(px(4.))
                            .rounded(px(2.))
                            .bg(palette::accent())
                            .opacity(0.)
                            .group_hover(SLEEVE_GROUP, |s| s.opacity(1.))
                            .child(
                                svg()
                                    .path(icons::PLAY)
                                    .size(px(12.))
                                    .text_color(palette::text_on_accent()),
                            ),
                    )
                }),
        )
        .child(
            div()
                .mt(px(4.))
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette::text_bright())
                .truncate()
                .child(SharedString::from(album.name.clone())),
        )
        .when(!album.sub.is_empty(), |d| {
            d.child(
                div()
                    .text_xs()
                    .text_color(palette::text_secondary())
                    .truncate()
                    .child(SharedString::from(album.sub.clone())),
            )
        })
        .child(
            plate::mono_label()
                .truncate()
                .child(SharedString::from(round_time(album.plays))),
        )
}

/// An album's cover filling its frame. Without art it's the album's own line drawing on its own
/// colours, as a genre card draws.
fn album_face(album: &NamePlays, art: Option<Arc<Image>>) -> AnyElement {
    match art {
        Some(image) => img(image)
            .size_full()
            .object_fit(ObjectFit::Cover)
            .into_any_element(),

        None => {
            let (color, partner) = palette::genre_color_pair(&album.name);
            let seed = palette::genre_seed(&album.name);
            div()
                .size_full()
                .bg(linear_gradient(
                    ((seed >> 45) % 360) as f32,
                    linear_color_stop(color, 0.0),
                    linear_color_stop(partner, 1.0),
                ))
                .child(motif(seed, palette::text_on(color)))
                .into_any_element()
        }
    }
}

fn small_art(image: Option<Arc<Image>>, round: bool, name: &str) -> Div {
    let frame = div().size(px(ROW_ART)).flex_none().overflow_hidden();
    let frame = match round {
        true => frame.rounded_full(),
        false => frame.rounded(px(2.)),
    };

    match image {
        Some(image) => {
            let picture = img(image).size_full().object_fit(ObjectFit::Cover);
            frame.child(match round {
                true => picture.rounded_full(),
                false => picture.rounded(px(2.)),
            })
        }

        None => frame
            .flex()
            .items_center()
            .justify_center()
            .bg(palette::bg_control())
            .text_xs()
            .text_color(palette::text_faint())
            .child(SharedString::from(
                name.chars()
                    .next()
                    .map(|c| c.to_uppercase().to_string())
                    .unwrap_or_default(),
            )),
    }
}

/// A play mark that shows while the pointer is on its row. Text takes its colour when it's laid
/// out, before hover is known, so a row says it plays with a mark and not a change of ink.
fn hover_play() -> Div {
    div()
        .flex_none()
        .opacity(0.)
        .group_hover(ROW_GROUP, |s| s.opacity(1.))
        .child(
            svg()
                .path(icons::PLAY)
                .size(px(11.))
                .text_color(palette::accent()),
        )
}

/// One ranked row. With `play`, pointing at the row swaps its rank for a play mark.
fn list_row(ix: usize, art: Div, title: String, sub: String, ms: u64, play: bool) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_SM)
        .child(
            plate::mono_label()
                .w(px(18.))
                .flex_none()
                .relative()
                .when(ix < 3, |d| d.text_color(palette::accent()))
                .child(
                    div()
                        .when(play, |d| d.group_hover(ROW_GROUP, |s| s.opacity(0.)))
                        .child(plate::number(ix)),
                )
                .when(play, |d| {
                    d.child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .opacity(0.)
                            .group_hover(ROW_GROUP, |s| s.opacity(1.))
                            .child(
                                svg()
                                    .path(icons::PLAY)
                                    .size(px(12.))
                                    .text_color(palette::accent()),
                            ),
                    )
                }),
        )
        .child(art)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_sm()
                        .text_color(palette::text_bright())
                        .truncate()
                        .child(SharedString::from(title)),
                )
                .when(!sub.is_empty(), |d| {
                    d.child(
                        div()
                            .text_xs()
                            .text_color(palette::text_secondary())
                            .truncate()
                            .child(SharedString::from(sub)),
                    )
                }),
        )
        .child(
            plate::mono_label()
                .flex_none()
                .child(SharedString::from(round_time(ms))),
        )
}

fn station_list(recap: &Recap) -> AnyElement {
    let mut body = div().flex().flex_col().gap(px(6.));
    for (ix, row) in recap.stations.iter().take(LIST_ROWS).enumerate() {
        let art = div()
            .size(px(ROW_ART))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(2.))
            .bg(palette::bg_control())
            .child(
                svg()
                    .path(icons::RADIO)
                    .size(px(ROW_ART * 0.45))
                    .text_color(palette::text_faint()),
            );
        body = body.child(list_row(
            ix,
            art,
            row.name.clone(),
            String::new(),
            row.ms,
            false,
        ));
    }

    list_block(rox_i18n::t_static("stats-section-top-stations"), body).into_any_element()
}

impl Render for RecapWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(at) = self.shot {
            return self.shot_frame(at, cx);
        }

        let player = self.state.player.entity_id();
        palette::note_focus(player, window.is_window_active(), cx);
        let focus = self.focus.clone();
        let layout = Layout::for_width(f32::from(window.viewport_size().width));

        panel::window_body(player, || {
            // The bar stays in the workspace's colours. Everything under it is the style's.
            let sheet = Sheet::new(self.style);
            let (body, ground, ink, backdrop) = sheet.within(|| {
                let page = match self.read.landed() {
                    true => self.level_page(&sheet, layout, true, cx),
                    false => None,
                };
                let body: AnyElement = match page {
                    Some(page) => page.into_any_element(),

                    // The read came back with nothing to show.
                    None if self.read.landed()
                        && !self.read.reading()
                        && !self.day_read.reading() =>
                    {
                        div()
                            .p(px(layout.pad))
                            .text_color(palette::text_muted())
                            .child(rox_i18n::t!("recap-empty"))
                            .into_any_element()
                    }

                    // A page's first read: nothing to dim yet, and the wait's own face comes
                    // below.
                    None => div().into_any_element(),
                };

                (
                    body,
                    palette::bg_root(),
                    palette::text_bright(),
                    sheet.backdrop(),
                )
            });

            let waiting = self.waiting();
            let first = match self.level {
                Level::All => self.lifetime.is_none(),
                _ => self.recap.is_none(),
            };

            div()
                .size_full()
                .flex()
                .flex_col()
                .track_focus(&focus)
                .key_context(CONTEXT)
                .on_action(cx.listener(|this, _: &OlderYear, _, cx| this.step(true, cx)))
                .on_action(cx.listener(|this, _: &NewerYear, _, cx| this.step(false, cx)))
                .on_action(
                    cx.listener(|_, _: &Close, window, cx| {
                        rox_panel_api::windows::close(window, cx)
                    }),
                )
                .on_action(cx.listener(|this, _: &CopyImage, window, cx| {
                    this.export(Then::Copy, window, cx)
                }))
                .on_action(cx.listener(|this, _: &SaveImage, window, cx| {
                    this.export(Then::Save, window, cx)
                }))
                .bg(palette::bg_root())
                .text_color(palette::text_bright())
                .text_sm()
                .child(self.toolbar(layout, cx))
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .relative()
                        .bg(ground)
                        .text_color(ink)
                        .children(backdrop)
                        .child(
                            div()
                                .id("recap-page")
                                .size_full()
                                .overflow_y_scroll()
                                .track_scroll(&self.scroll)
                                .flex()
                                .flex_col()
                                .items_center()
                                .child(body),
                        )
                        .child({
                            let view = self.view_bounds.clone();
                            div()
                                .absolute()
                                .inset_0()
                                .child(
                                    canvas(move |b, _, _| view.set(b), |_, _, _, _| {})
                                        .absolute()
                                        .inset_0(),
                                )
                                .child(Scrollbar::vertical(&self.scroll))
                        })
                        // Built in the style's colours too, since it stands on the style's page.
                        .when(waiting && first, |d| {
                            let wait = sheet
                                .within(|| spin::wait_face(rox_i18n::t!("library-wait-loading")));
                            d.child(div().absolute().inset_0().child(wait))
                        })
                        // Another year is on its way: the one showing dims under the mark and
                        // takes no clicks.
                        .when(waiting && !first, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .occlude()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .bg(gpui::rgba(0x00000066))
                                    .child(Spinner::new()),
                            )
                        }),
                )
                .into_any_element()
        })
        .into_any_element()
    }
}

impl RecapWindow {
    /// The page at its design width alone, moved up and left by `at` under the part of the
    /// window it shows through, with nothing over it. The frame drawn from this is one tile of
    /// the image, and it measures the page and that part of the window as it lays out.
    fn shot_frame(&self, at: Point<Pixels>, cx: &mut Context<Self>) -> AnyElement {
        let page = self.shot_page.clone();
        let area = self.shot_area.clone();
        let sheet = Sheet::new(self.style);

        sheet.within(|| {
            div()
                .size_full()
                .relative()
                .overflow_hidden()
                .bg(palette::bg_root())
                .text_color(palette::text_bright())
                .text_sm()
                .child(
                    div()
                        .absolute()
                        .left(-at.x)
                        .top(-at.y)
                        .children(sheet.backdrop())
                        .children(self.level_page(&sheet, Layout::design(), false, cx))
                        .child(
                            canvas(move |b, _, _| page.set(b.size), |_, _, _, _| {})
                                .absolute()
                                .inset_0(),
                        ),
                )
                .child(
                    canvas(move |b, _, _| area.set(b), |_, _, _, _| {})
                        .absolute()
                        .inset_0(),
                )
                .into_any_element()
        })
    }
}

/// Lays the page out at its design width and draws it tile by tile, reading each frame back
/// into the image. None of the frames is presented.
async fn draw_page(
    this: &WeakEntity<RecapWindow>,
    cx: &mut AsyncWindowContext,
) -> Result<image::RgbaImage, String> {
    let origin = point(px(0.), px(0.));

    // One frame at the window's own scale to learn the page's size, which sets the scale the
    // image is drawn at.
    shoot(this, origin, cx).await?;
    let (page, display) = this
        .update_in(cx, |this, window, _| {
            (this.shot_page.get(), window.scale_factor())
        })
        .map_err(|e| e.to_string())?;
    if page.height <= px(0.) || page.width <= px(0.) {
        return Err("the page laid out empty".into());
    }

    let plan = Plan::new(f32::from(page.width), f32::from(page.height), display);
    this.update_in(cx, |_, window, _| window.set_scale_boost(plan.boost))
        .map_err(|e| e.to_string())?;

    // And one at the boosted scale to learn how much of the window the page shows through.
    shoot(this, origin, cx).await?;
    let (area, scale) = this
        .update_in(cx, |this, window, _| {
            (this.shot_area.get(), window.scale_factor())
        })
        .map_err(|e| e.to_string())?;

    let view = (f32::from(area.size.width), f32::from(area.size.height));
    let window_part = recap_image::Region {
        origin: (
            (f32::from(area.origin.x) * scale).round() as u32,
            (f32::from(area.origin.y) * scale).round() as u32,
        ),
        size: (
            (view.0 * scale).floor() as u32,
            (view.1 * scale).floor() as u32,
        ),
    };

    let (width, height) = plan.size();
    let mut image = image::RgbaImage::new(width, height);
    for tile in plan.tiles(view) {
        let frame = shoot(this, point(px(tile.0), px(tile.1)), cx).await?;
        recap_image::stitch(&mut image, &frame, window_part, plan.at(tile));
    }

    Ok(image)
}

/// Draws one unseen frame with the page moved by `at` and reads it back.
async fn shoot(
    this: &WeakEntity<RecapWindow>,
    at: Point<Pixels>,
    cx: &mut AsyncWindowContext,
) -> Result<gpui::FrameCapture, String> {
    let asked = this
        .update_in(cx, |this, window, cx| {
            this.shot = Some(at);
            cx.notify();
            window.request_unshown_frame_capture()
        })
        .map_err(|e| e.to_string())?;
    if !asked {
        return Err("this platform can't read a window back".into());
    }

    next_frame(this, cx).await
}

async fn next_frame(
    this: &WeakEntity<RecapWindow>,
    cx: &mut AsyncWindowContext,
) -> Result<gpui::FrameCapture, String> {
    let started = std::time::Instant::now();
    while started.elapsed() < TILE_WAIT {
        cx.background_executor()
            .timer(std::time::Duration::from_millis(16))
            .await;

        let taken = this
            .update_in(cx, |_, window, _| window.take_frame_capture())
            .map_err(|e| e.to_string())?;
        if let Some(frame) = taken {
            return Ok(frame);
        }
    }

    Err("the window drew no frame to read back".into())
}

fn deliver(then: Then, name: String, png: Vec<u8>, window: &mut Window, cx: &mut App) {
    match then {
        Then::Copy => {
            let image = Image::from_bytes(ImageFormat::Png, png);
            cx.write_to_clipboard(ClipboardItem::new_image(&image));
            toast::copied().show(window, cx);
        }

        Then::Save => {
            let folder = dirs::picture_dir()
                .or_else(dirs::home_dir)
                .unwrap_or_default();
            let rx =
                rox_core::desktop::prompt_for_new_path(cx, "recap: save", &folder, Some(&name));

            cx.spawn(async move |_| {
                let Ok(Ok(Some(path))) = rx.await else {
                    return;
                };
                if let Err(e) = std::fs::write(&path, &png) {
                    log::warn!("recap: saving to {}: {e}", path.display());
                }
            })
            .detach();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_time_reads_in_days_then_months_then_years() {
        const HOUR: u64 = 3_600_000;
        let said = |hours: u64| in_longer_units(hours * HOUR);

        rox_i18n::pin_thread_locale("en-CA");
        assert_eq!(said(23), None, "short of a day");
        assert_eq!(said(24).as_deref(), Some("1 day"));
        assert_eq!(said(36).as_deref(), Some("1.5 days"));
        assert_eq!(said(24 * 40).as_deref(), Some("40 days"));
        assert_eq!(said(3_514).as_deref(), Some("4.8 months"));
        assert_eq!(said(24 * 365).as_deref(), Some("12 months"));
        assert_eq!(said(24 * 365 * 3).as_deref(), Some("3 years"));

        // A fraction takes the plural its language gives fractions.
        if cfg!(not(feature = "verified-languages")) {
            rox_i18n::pin_thread_locale("ru");
            assert_eq!(said(3_514).as_deref(), Some("4,8 месяца"));
            assert_eq!(said(24 * 5).as_deref(), Some("5 дней"));
        }

        rox_i18n::pin_thread_locale("en-CA");
    }

    #[test]
    fn ridges_share_one_scale_and_run_across_week_edges() {
        let mut weeks = vec![[0u64; WEEK_HOURS]; 3];
        weeks[0][WEEK_HOURS - 1] = 3_600_000;
        weeks[2][80] = 900_000;

        let lines = ridge_lines(&weeks);
        assert_eq!(lines.len(), 3);
        assert!(lines.iter().all(|line| line.len() == WEEK_HOURS));

        let peak = lines.iter().flatten().copied().fold(0., f32::max);
        assert!((peak - 1.).abs() < 1e-6, "the year's peak is the top");
        assert!(
            lines[1][0] > 0.,
            "Sunday's last hour carries into Monday's first"
        );
        assert!(lines[2][80] > 0. && lines[2][80] < 1.);
        assert_eq!(lines[1][100], 0.);
        assert!(
            lines[1][80] > 0.,
            "a week takes a little of the weeks beside it"
        );
    }

    #[test]
    fn a_years_line_keeps_its_shape_and_stands_by_its_total() {
        let year = |year, weeks: &[u64]| trends::YearLine {
            year,
            total: weeks.iter().sum(),
            plays: 0,
            weeks: weeks.to_vec(),
        };
        let life = Lifetime {
            years: vec![year(2026, &[0, 100, 0]), year(2025, &[0, 0, 0, 400, 0])],
            ..Default::default()
        };

        let lines = year_lines(&life);
        assert!(lines.iter().all(|line| line.len() == 5));

        let peak = |line: &[f32]| line.iter().copied().fold(0., f32::max);
        assert!(
            (peak(&lines[1]) - 1.).abs() < 1e-6,
            "the longest year stands full height"
        );
        assert!(
            (peak(&lines[0]) - (0.22 + 0.78 * 0.25)).abs() < 1e-6,
            "a year a quarter as long stands on the floor plus a quarter of the rest"
        );

        assert!(
            year_lines(&Lifetime::default()).is_empty(),
            "no years, no lines"
        );
    }

    #[test]
    fn a_month_knows_its_days_and_the_weeks_that_touch_it() {
        let (first, days) = month_span(2026, 2).unwrap();
        assert_eq!(
            (first, days),
            (NaiveDate::from_ymd_opt(2026, 2, 1).unwrap(), 28)
        );
        assert_eq!(month_span(2024, 2).unwrap().1, 29);
        assert_eq!(month_span(2026, 12).unwrap().1, 31);
        assert!(month_span(2026, 13).is_none());

        // 2026 starts on a Thursday. Its fifth week runs January 26 to February 1, so it's in
        // both months.
        let january = month_weeks(2026, 1, 53);
        let february = month_weeks(2026, 2, 53);
        assert_eq!(january, [0, 1, 2, 3, 4]);
        assert_eq!(february, [4, 5, 6, 7, 8]);
    }

    fn heard(at: i64, minutes: u64, artist: &str, album: &str) -> DayListen {
        DayListen {
            played_at: at,
            track_id: 0,
            title: String::new(),
            artist: artist.into(),
            album: album.into(),
            ms: minutes * 60_000,
        }
    }

    #[test]
    fn sittings_keep_a_readable_height_without_overlapping() {
        // A long sitting, then two short ones close together late in the last hour.
        let (places, rows) = sitting_blocks(&[(0.5, 2.5), (3.5, 3.6), (3.95, 4.0)]);

        assert_eq!(places[0], (17., 56.));
        assert_eq!(places[1], (107., SITTING_MIN_H));
        // Its own hour would start it at 120.5, inside the block before it.
        assert_eq!(places[2], (129., SITTING_MIN_H));
        // The grid grows a row to hold what was pushed past the fourth hour.
        assert_eq!(rows, 6);

        assert_eq!(
            sitting_blocks(&[(0.1, 0.2)]),
            (vec![(5., SITTING_MIN_H)], 1)
        );
    }

    #[test]
    fn a_long_gap_starts_a_new_sitting() {
        let day = [
            heard(0, 4, "A", "First"),
            // Five minutes after the last one ended: the same sitting.
            heard(9 * 60, 30, "B", "Other"),
            heard(40 * 60, 4, "A", "Second"),
            // Two hours on.
            heard(3 * 3600, 5, "A", "First"),
        ];

        let sittings = sittings(&day);
        assert_eq!(sittings.len(), 2);

        assert_eq!((sittings[0].start, sittings[0].end), (0, 44 * 60));
        assert_eq!(sittings[0].ms, 38 * 60_000);
        assert_eq!(sittings[0].artist, "B", "most of the sitting's time");
        assert_eq!(sittings[0].albums, ["Other"]);
        assert_eq!(sittings[0].label(), "B: Other; A", "nobody goes unnamed");

        assert_eq!(sittings[1].start, 3 * 3600);
        assert_eq!(sittings[1].artist, "A");
        assert_eq!(sittings[1].label(), "A: First");

        assert!(super::sittings(&[]).is_empty());
    }

    #[test]
    fn a_sitting_nobody_leads_goes_to_who_opened_it() {
        let day = [heard(0, 3, "A", "One"), heard(180, 3, "B", "Two")];

        let sittings = sittings(&day);
        assert_eq!(sittings[0].artist, "A");
        assert_eq!(sittings[0].albums, ["One"]);
    }

    #[test]
    fn year_labels_thin_out_where_they_would_crowd() {
        assert_eq!(year_label_step(12, 700.), 1);
        assert_eq!(year_label_step(12, 300.), 2);
        assert_eq!(year_label_step(12, 150.), 3);
        assert_eq!(year_label_step(0, 300.), 1);
    }

    #[test]
    fn sleeves_end_on_a_full_row() {
        assert_eq!(sleeve_count(3), 3);
        assert_eq!(sleeve_count(5), 5);
        assert_eq!(sleeve_count(6), 5);
        assert_eq!(sleeve_count(9), 5);
        assert_eq!(sleeve_count(10), 10);
        assert_eq!(sleeve_count(14), 10);
    }

    #[test]
    fn a_silent_year_draws_flat_lines() {
        let lines = ridge_lines(&[[0; WEEK_HOURS]; 2]);
        assert!(lines.iter().flatten().all(|&v| v == 0.));
    }

    #[test]
    fn the_headline_says_hours_once_there_is_one() {
        rox_i18n::pin_thread_locale("en-CA");
        assert_eq!(round_time(59 * 60_000), "59 minutes");
        assert_eq!(round_time(125 * 60_000), "2 hours");
    }

    #[test]
    fn the_page_reflows_to_its_room_and_stops_at_its_design_width() {
        let wide = Layout::for_width(1400.);
        assert_eq!(wide, Layout::design());
        assert_eq!((wide.width, wide.pad, wide.cards), (PAGE_W, PAGE_PAD, 4));
        assert!(!wide.stacked);
        assert_eq!(wide.scale, 1.);

        // The default window, and the narrowest that still sets four cards to a row.
        assert_eq!(Layout::for_width(820.).cards, 4);
        assert_eq!(Layout::for_width(704.).cards, 4);
        assert_eq!(Layout::for_width(703.).cards, 2);

        let middle = Layout::for_width(600.);
        assert_eq!((middle.pad, middle.cards), (PAGE_PAD, 2));
        assert!(!middle.stacked, "the lists still pair up at 600");

        let narrow = Layout::for_width(500.);
        assert_eq!((narrow.pad, narrow.cards), (NARROW_PAD, 2));
        assert!(narrow.stacked);

        let least = Layout::for_width(f32::from(MIN_SIZE.width));
        assert_eq!(least.cards, 1, "the smallest window sets one card to a row");
        assert!(least.stacked);
        assert!(least.scale < 1. && least.scale >= MIN_TYPE_SCALE);
        assert!(
            least.sleeve_side() > 40.,
            "five sleeves still read at the least width"
        );
    }

    #[test]
    fn every_width_fits_its_page_inside_the_room() {
        for room in (420..1600).step_by(7) {
            let layout = Layout::for_width(room as f32);
            assert!(layout.width <= room as f32);
            assert!(layout.inner() > 0.);

            let sleeves = layout.sleeve_side() * SLEEVE_COLS as f32 + layout.sleeve_gap() * 4.;
            assert!((sleeves - layout.inner()).abs() < 0.01);
        }
    }

    /// Two flat lines across a box 168 wide and 102 tall: week 0 at the top, week 1 at the foot.
    fn two_lines() -> RidgeField {
        RidgeField::new(&[vec![0.; WEEK_HOURS], vec![0.; WEEK_HOURS]], Draw::Line)
    }

    #[test]
    fn the_pointer_picks_the_line_nearest_it_and_the_day_under_it() {
        let field = two_lines();
        let (w, h) = (168., 102.);

        // Each flat line climbs to the right, so its height is read at the pointer's hour.
        let (_, back) = field.place(field.rows[0][0], w, h);
        let (_, front) = field.place(field.rows[1][0], w, h);
        assert!(back < front, "January sits behind and above December");

        assert_eq!(field.pick(1., back + 2., w, h), Some((0, 0)));
        assert_eq!(field.pick(1., front - 2., w, h), Some((1, 0)));

        // Thursday is the fourth seventh of the box, Sunday the last.
        assert_eq!(field.pick(w * 3.5 / 7., back, w, h).map(|p| p.1), Some(3));
        assert_eq!(field.pick(w, back, w, h).map(|p| p.1), Some(6));
        assert_eq!(field.pick(w + 50., back, w, h).map(|p| p.1), Some(6));

        // Halfway between them goes to the line drawn in front.
        let (_, back_end) = field.place(field.rows[0][WEEK_HOURS - 1], w, h);
        let (_, front_end) = field.place(field.rows[1][WEEK_HOURS - 1], w, h);
        assert_eq!(
            field
                .pick(w, (back_end + front_end) / 2., w, h)
                .map(|p| p.0),
            Some(1)
        );
    }

    #[test]
    fn a_rise_moves_the_pick_to_the_line_that_rose() {
        let mut lines = vec![vec![0.; WEEK_HOURS]; 3];
        lines[0][84] = 1.;
        let field = RidgeField::new(&lines, Draw::Line);
        let (w, h) = (167., 200.);

        // The back line's peak at Thursday noon reaches the top of the box.
        let (x, top) = field.place(field.rows[0][84], w, h);
        assert!(top < 2.);
        assert_eq!(field.pick(x, top, w, h), Some((0, 3)));
    }

    #[test]
    fn a_stepped_field_holds_each_bin_flat_at_its_highest_hour() {
        let mut line = vec![0.; WEEK_HOURS];
        line[5] = 1.;
        let field = RidgeField::new(&[line, vec![0.; WEEK_HOURS]], Draw::Step);
        let row = &field.rows[0];

        assert!(
            row[4..8].iter().all(|p| p.1 == row[4].1),
            "one bin, one height"
        );
        assert!(row[4].1 < row[0].1, "the bin with the listen stands higher");
        assert!(row[8].1 > row[4].1, "and the next one is back down");
    }

    #[test]
    fn a_grid_picks_the_row_under_the_pointer() {
        let field = RidgeField::new(&vec![vec![0.; WEEK_HOURS]; 4], Draw::Block);

        assert_eq!(field.pick(10., 5., 100., 100.), Some((0, 0)));
        assert_eq!(field.pick(50., 60., 100., 100.), Some((2, 3)));
        assert_eq!(field.pick(99., 99., 100., 100.), Some((3, 6)));
    }

    #[test]
    fn a_grids_fullest_cell_is_one_and_an_empty_year_has_none() {
        let mut line = vec![0.; WEEK_HOURS];
        line[0] = 0.5;
        let field = RidgeField::new(&[line, vec![0.; WEEK_HOURS]], Draw::Block);

        assert_eq!(field.cells[0].len(), WEEK_HOURS / RIDGE_BIN);
        assert_eq!(field.cells[0][0], 1.);
        assert!(field.cells[1].iter().all(|&heard| heard == 0.));

        let quiet = RidgeField::new(&[vec![0.; WEEK_HOURS]], Draw::Block);
        assert!(quiet.cells[0].iter().all(|&heard| heard == 0.));
    }

    #[test]
    fn nothing_to_pick_on_an_empty_field() {
        assert_eq!(
            RidgeField::new(&[], Draw::Line).pick(5., 5., 100., 100.),
            None
        );
        assert_eq!(two_lines().pick(5., 5., 0., 100.), None);
    }

    #[test]
    fn weeks_run_monday_to_sunday_and_stop_at_the_years_edges() {
        let date = |m, d| NaiveDate::from_ymd_opt(2026, m, d).unwrap();

        // 2026 opened on a Thursday, so its first week holds four of its days.
        assert_eq!(week_day(2026, 0, 0), None);
        assert_eq!(week_day(2026, 0, 3), Some(date(1, 1)));
        assert_eq!(week_span(2026, 0), Some((date(1, 1), date(1, 4))));
        assert_eq!(week_span(2026, 1), Some((date(1, 5), date(1, 11))));

        // Its last week ends on its Thursday, December 31.
        let weeks = (3 + 365usize).div_ceil(7);
        assert_eq!(
            week_span(2026, weeks - 1),
            Some((date(12, 28), date(12, 31)))
        );
        assert_eq!(week_day(2026, weeks - 1, 4), None);
        assert_eq!(week_span(2026, weeks), None);

        for week in 0..weeks {
            let (from, to) = week_span(2026, week).unwrap();
            assert_eq!((week_of(from), week_of(to)), (week, week));
        }
    }

    #[test]
    fn bars_stand_on_one_floor_on_whole_pixels() {
        let amounts = [3u64, 0, 7, 1, 9, 9, 2, 5, 0, 4, 8, 6];

        for scale in [1f32, 1.25, 1.5, 2.] {
            let (width, height) = ((157. * scale).round(), (26. * scale).round());
            let bars = bar_rects(&amounts, width, height, scale);
            assert_eq!(bars.len(), amounts.len());

            for bar in &bars {
                for edge in [bar.x0, bar.x1, bar.height] {
                    assert_eq!(edge, edge.round(), "{bar:?} at {scale}");
                }
                assert!(bar.x1 > bar.x0);
                assert!(bar.height >= 1. && bar.height <= height);
            }

            for pair in bars.windows(2) {
                assert!(pair[0].x1 <= pair[1].x0, "{pair:?} overlap at {scale}");
            }

            assert_eq!(bars[4].height, height, "the peak fills the chart");
            assert_eq!(bars[5].height, bars[4].height);
            assert!(bars[1].height < bars[3].height || bars[1].height == 1.);
            assert!(bars.last().unwrap().x1 <= width);
        }
    }

    #[test]
    fn a_crowded_chart_keeps_every_bar() {
        let days = vec![1u64; 53];
        let bars = bar_rects(&days, 136., 26., 1.);
        assert_eq!(bars.len(), 53);
        assert!(bars.iter().all(|bar| bar.x1 - bar.x0 >= 1.));
        assert!(bar_rects(&[], 100., 20., 1.).is_empty());
    }

    /// A 696 by 280 field shown whole, with a 160 tall tooltip.
    const FIELD: (f32, f32) = (696., 280.);
    const TIP: (f32, f32) = (TIP_W, 160.);
    const WHOLE: (f32, f32) = (-200., 800.);

    fn inside(top: f32, tip_h: f32, lo: f32, hi: f32) -> bool {
        top >= lo && top + tip_h <= hi
    }

    #[test]
    fn the_tooltip_hangs_below_a_pointer_near_the_top_and_above_one_near_the_bottom() {
        let (_, top) = tip_place((100., 10.), TIP, FIELD, WHOLE);
        assert_eq!(top, 10. + TIP_BELOW);

        let (_, top) = tip_place((100., 270.), TIP, FIELD, WHOLE);
        assert_eq!(top, 270. - TIP_ABOVE - TIP.1);
    }

    #[test]
    fn the_tooltip_stays_in_the_field_where_neither_side_has_room() {
        for y in [0., 60., 140., 200., 280.] {
            let (_, top) = tip_place((100., y), TIP, FIELD, WHOLE);
            assert!(inside(top, TIP.1, 0., FIELD.1), "y {y} put it at {top}");
        }
    }

    #[test]
    fn near_the_right_edge_the_tooltip_goes_left_of_the_pointer() {
        let (left, _) = tip_place((690., 100.), TIP, FIELD, WHOLE);
        assert_eq!(left, 690. - 14. - TIP_W);

        let (left, _) = tip_place((100., 100.), TIP, FIELD, WHOLE);
        assert_eq!(left, 114.);
    }

    #[test]
    fn a_tooltip_taller_than_the_field_keeps_to_the_visible_page() {
        let tall = (TIP_W, 340.);
        for y in [0., 140., 280.] {
            let (_, top) = tip_place((100., y), tall, FIELD, WHOLE);
            assert!(
                inside(top, tall.1, WHOLE.0, WHOLE.1),
                "y {y} put it at {top}"
            );
        }
    }

    #[test]
    fn a_field_scrolled_half_out_of_view_keeps_the_tooltip_on_screen() {
        // The window shows the field from 150 down, and 500 past that.
        let view = (150., 650.);
        for y in [150., 200., 280.] {
            let (_, top) = tip_place((100., y), TIP, FIELD, view);
            assert!(inside(top, TIP.1, view.0, view.1), "y {y} put it at {top}");
        }
    }
}
