use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use chrono::{Datelike, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, TimeZone, Timelike};
use gpui::{
    AnyElement, App, Bounds, Context, Div, Entity, FocusHandle, FontWeight, Global, Image,
    MouseButton, ObjectFit, ScrollHandle, SharedString, Stateful, Subscription, Task, WeakEntity,
    Window, WindowHandle, div, img, linear_color_stop, linear_gradient, prelude::*, px, relative,
    size, svg,
};
use gpui_component::Root;
use gpui_component::menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem};
use gpui_component::scroll::Scrollbar;
use gpui_component::tooltip::Tooltip;

use rox_core::fmt::{fmt_ago, fmt_date};
use rox_library::cue::PLUGIN_PREFIX;
use rox_library::listen_reach::Reach;
use rox_library::listen_time::{self, StationTime};
use rox_library::listens::{self, NamePlays, Rollup, TrackPlays};
use rox_panel_kit::motif;
use rox_panel_kit::plate::{Baseline, Face};
use rox_playback::engine::shuffle_slice;

use rox_core::settings::{Settings, StatsWindowState};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_api::charts;
use rox_panel_api::library_read::LibraryRead;
use rox_panel_api::panel::{self, AppState};
use rox_panel_api::spin::{self, HOLD_BACK, Spinner};
use rox_panel_kit::ui::{self as settings_ui, SECTION_GAP, dialog_button, section};
use rox_services::backdrop::WindowBackdrop;
use rox_services::catalog::{
    LibraryEvent, ListenAsk, ListenStats, LocalCopy, Measure, listen_stats,
};
use rox_services::history::HistoryEvent;
use rox_services::recap;

use crate::listen_play::{self, MenuTarget, TrackList, is_unknown, local_files};
use crate::recap_window::{Show, week_of, week_span};
use rox_services::thumbs::Thumb;
use rox_services::{library_io, listen_export};

const TOP_NAMES: usize = 10;
const TOP_GENRES: usize = 9;
const RECENT_ROWS: usize = 15;
const STATION_SONGS: usize = 5;

const ART: f32 = 40.;
const ROW_ART: f32 = 28.;

const CHART_H: f32 = 96.;

const DAY: i64 = 86400;
const HOUR: i64 = 3600;

const ROW_GROUP: &str = "stats-row";

const PLAY_SLOT_W: f32 = 28.;

const FIGURES_W: f32 = 150.;

const TILE_LABEL_H: f32 = 40.;

/// Lists go side by side once each has this much room.
const PAIR_W: f32 = 400.;

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
enum StatsRange {
    #[default]
    All,
    Year,
    Month,
    Week,
    Span {
        since: i64,
        until: i64,
    },
    /// A calendar year on the local clock.
    Calendar(i32),
}

impl StatsRange {
    fn since(self, now: i64) -> i64 {
        match self {
            StatsRange::All => 0,
            StatsRange::Year => now - 365 * DAY,
            StatsRange::Month => now - 30 * DAY,
            StatsRange::Week => now - 7 * DAY,
            StatsRange::Span { since, .. } => since,
            StatsRange::Calendar(year) => calendar(year, &chrono::Local).0,
        }
    }

    fn until(self) -> i64 {
        match self {
            StatsRange::Span { until, .. } => until,
            StatsRange::Calendar(year) => calendar(year, &chrono::Local).1,
            _ => i64::MAX,
        }
    }

    fn key(self) -> Option<String> {
        match self {
            StatsRange::All => Some("all".into()),
            StatsRange::Year => Some("year".into()),
            StatsRange::Month => Some("month".into()),
            StatsRange::Week => Some("week".into()),
            StatsRange::Span { .. } => None,
            StatsRange::Calendar(year) => Some(format!("{CALENDAR_KEY}{year}")),
        }
    }

    /// The range a saved key opens the window on. A calendar year is no window range, so its
    /// key is all time like any other the window can't show.
    fn from_key(key: &str) -> StatsRange {
        match key {
            "year" => StatsRange::Year,
            "month" => StatsRange::Month,
            "week" => StatsRange::Week,
            _ => StatsRange::All,
        }
    }

    /// The histogram's bars. All spans from the first listen.
    fn chart<Tz: TimeZone>(self, now: i64, first: Option<i64>, measure: Measure, tz: &Tz) -> Chart {
        match self {
            StatsRange::Week => local_bars(now - 7 * DAY, now, TimeDelta::hours(6), tz),

            StatsRange::Month => local_bars(now - 30 * DAY, now, TimeDelta::days(1), tz),

            StatsRange::Year => local_bars(now - 365 * DAY, now, TimeDelta::days(7), tz),

            StatsRange::All => match first {
                Some(first) if first < now => {
                    let days = ((now - first) as u64 / DAY as u64).div_ceil(48).max(1);
                    local_bars(first, now, TimeDelta::days(days as i64), tz)
                }
                _ => StatsRange::Month.chart(now, None, measure, tz),
            },

            // A month or two reads by the day.
            StatsRange::Span { since, until }
                if (27 * DAY..=62 * DAY).contains(&(until - since)) =>
            {
                local_bars(since, now.min(until - 1), TimeDelta::days(1), tz)
            }

            StatsRange::Span { since, until } => {
                // Time is filed by the hour, so a shorter bar would draw it in lumps.
                let floor = match measure {
                    Measure::Plays => 60,
                    Measure::Time => HOUR,
                };
                let bucket = ((until - since) / 24).max(floor);
                let mut edges: Vec<i64> = (since..until).step_by(bucket as usize).collect();
                edges.push(until);

                Chart { edges, bucket }
            }

            StatsRange::Calendar(year) => {
                let (since, until) = calendar(year, tz);
                local_bars(since, now.min(until - 1), TimeDelta::days(7), tz)
            }
        }
    }

    fn card(self) -> Option<&'static str> {
        match self {
            StatsRange::All => Some(rox_i18n::t_static("stats-range-all")),
            StatsRange::Year => Some(rox_i18n::t_static("stats-range-year")),
            StatsRange::Month => Some(rox_i18n::t_static("stats-range-month")),
            StatsRange::Week => Some(rox_i18n::t_static("stats-range-week")),
            StatsRange::Span { .. } | StatsRange::Calendar(_) => None,
        }
    }

    fn single_day(self) -> bool {
        match self {
            StatsRange::Span { since, until } => fmt_date(since) == fmt_date(until - 1),
            _ => false,
        }
    }

    fn label(self) -> Option<SharedString> {
        match self {
            StatsRange::Span { since, .. } if self.single_day() => Some(fmt_date(since).into()),
            StatsRange::Span { since, until } => Some(rox_i18n::t!(
                "stats-range-span",
                from = fmt_date(since),
                to = fmt_date(until - 1)
            )),
            StatsRange::Calendar(year) => Some(year.to_string().into()),
            _ => None,
        }
    }

    fn chart_start(self) -> SharedString {
        match self {
            StatsRange::All => rox_i18n::t!("stats-chart-start-all"),
            StatsRange::Year => rox_i18n::t!("stats-chart-start-year"),
            StatsRange::Month => rox_i18n::t!("stats-chart-start-month"),
            StatsRange::Week => rox_i18n::t!("stats-chart-start-week"),
            StatsRange::Span { since, .. } => fmt_date(since).into(),
            StatsRange::Calendar(_) => fmt_date(self.since(0)).into(),
        }
    }

    fn chart_end(self, now: i64) -> SharedString {
        match self {
            StatsRange::Span { until, .. } if until <= now && self.single_day() => {
                rox_i18n::t!("stats-chart-end-day")
            }
            StatsRange::Span { until, .. } if until <= now => fmt_date(until - 1).into(),
            StatsRange::Calendar(_) if self.until() <= now => fmt_date(self.until() - 1).into(),
            _ => rox_i18n::t!("stats-now"),
        }
    }

    /// The span of the same length right before this one, that its change is against. All
    /// time has nothing before it.
    fn before(self, now: i64) -> Option<(i64, i64)> {
        match self {
            StatsRange::All => None,

            StatsRange::Year | StatsRange::Month | StatsRange::Week => {
                let len = now - self.since(now);
                Some((now - 2 * len, now - len))
            }

            StatsRange::Span { since, .. } if self.single_day() => local_day(since - 1),

            StatsRange::Span { since, until } => Some((since - (until - since), since)),

            StatsRange::Calendar(year) => {
                let (since, until) = calendar(year - 1, &chrono::Local);
                (since < until).then_some((since, until))
            }
        }
    }

    /// `$period` and `$days` for the line that names the span before.
    fn before_words(self) -> (&'static str, i64) {
        match self {
            StatsRange::Week => ("week", 7),
            StatsRange::Month => ("month", 30),
            StatsRange::Year | StatsRange::Calendar(_) | StatsRange::All => ("year", 365),
            StatsRange::Span { .. } if self.single_day() => ("day", 1),
            StatsRange::Span { since, until } => ("days", ((until - since + DAY / 2) / DAY).max(1)),
        }
    }

    /// What the page heads itself with.
    fn name(self) -> SharedString {
        match self {
            StatsRange::Calendar(year) => year.to_string().into(),
            _ => self
                .card()
                .map(SharedString::from)
                .or_else(|| self.label())
                .unwrap_or_default(),
        }
    }
}

const CALENDAR_KEY: &str = "calendar:";

/// `[since, until)` of a local calendar year. A year the clock can't place is empty.
fn calendar<Tz: TimeZone>(year: i32, tz: &Tz) -> (i64, i64) {
    recap::year_bounds(year, tz).unwrap_or((0, 0))
}

fn measure_key(measure: Measure) -> &'static str {
    match measure {
        Measure::Plays => "plays",
        Measure::Time => "time",
    }
}

fn measure_from_key(key: &str) -> Measure {
    match key {
        "time" => Measure::Time,
        _ => Measure::Plays,
    }
}

/// The lists that rank names, each with both measures.
#[derive(Clone, Copy, PartialEq)]
enum NameList {
    Artists,
    Albums,
    Genres,
}

impl NameList {
    fn id(self) -> &'static str {
        match self {
            NameList::Artists => "stats-artist",
            NameList::Albums => "stats-album",
            NameList::Genres => "stats-genre",
        }
    }

    fn by(self) -> Rollup {
        match self {
            NameList::Artists => Rollup::Artist,
            NameList::Albums => Rollup::Album,
            NameList::Genres => Rollup::Genre,
        }
    }

    /// The heading, which follows the artist the page is narrowed to.
    fn title(self, artist: Option<&str>) -> SharedString {
        let Some(artist) = artist else {
            return match self {
                NameList::Artists => rox_i18n::t!("stats-section-top-artists"),
                NameList::Albums => rox_i18n::t!("stats-section-top-albums"),
                NameList::Genres => rox_i18n::t!("stats-section-top-genres"),
            };
        };

        let artist = artist.to_string();
        match self {
            NameList::Artists => rox_i18n::t!("stats-section-alongside"),
            NameList::Albums => rox_i18n::t!("stats-section-albums-by", artist = artist),
            NameList::Genres => rox_i18n::t!("stats-section-genres-of", artist = artist),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum ArtShape {
    Circle,
    Square,
}

struct OpenStats(WindowHandle<Root>, WeakEntity<StatsWindow>);

impl Global for OpenStats {}

pub fn open(state: AppState, cx: &mut App) {
    if let Some(open) = cx.try_global::<OpenStats>() {
        let handle = open.0;
        if handle
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
        {
            return;
        }
    }
    let (width, height) = Settings::load()
        .windows
        .stats
        .filter(|s| s.width >= 400. && s.height >= 300.)
        .map(|s| (s.width, s.height))
        .unwrap_or((640., 720.));
    let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
    let made = std::rc::Rc::new(std::cell::RefCell::new(None));
    let handle = rox_panel_api::panel::open_child_window(
        cx,
        || rox_i18n::t!("stats-window-title"),
        bounds,
        Some(settings_ui::MIN_SIZE),
        {
            let made = made.clone();
            move |window, cx| {
                let stats = cx.new(|cx| StatsWindow::new(state, window, cx));
                *made.borrow_mut() = Some(stats.downgrade());
                stats
            }
        },
    );

    if let Some(stats) = made.borrow_mut().take() {
        cx.set_global(OpenStats(handle, stats));
    }
}

/// The open stats window, while there is one.
fn showing(cx: &App) -> Option<(WindowHandle<Root>, Entity<StatsWindow>)> {
    let OpenStats(handle, stats) = cx.try_global::<OpenStats>()?;
    Some((*handle, stats.upgrade()?))
}

/// The range the open stats window shows, or the one it showed last.
fn shown_range(cx: &App) -> StatsRange {
    match showing(cx) {
        Some((_, stats)) => stats.read(cx).range,

        None => Settings::load()
            .windows
            .stats
            .map(|s| StatsRange::from_key(&s.range))
            .unwrap_or_default(),
    }
}

/// Opens the year in review on the latest year.
pub(crate) fn open_recap(state: AppState, cx: &mut App) {
    crate::recap_window::open(state, None, cx);
}

/// Opens the window measuring the stretch a Timelines page covers, or raises the open one and
/// turns it there.
pub(crate) fn open_on(state: AppState, show: Show, cx: &mut App) {
    open(state, cx);

    let range = range_for(show, &chrono::Local);
    if let (Some(range), Some((_, stats))) = (range, showing(cx)) {
        stats.update(cx, |this, cx| this.set_range(range, cx));
    }
}

/// The range that measures a Timelines page. None for a month or day the clock can't place.
fn range_for<Tz: TimeZone>(show: Show, tz: &Tz) -> Option<StatsRange> {
    let span = |from: NaiveDate, days: u64| {
        let (since, until) = recap::span_bounds(from, days, i64::MIN, i64::MAX, tz)?;
        Some(StatsRange::Span { since, until })
    };

    match show {
        Show::All => Some(StatsRange::All),

        Show::Year(year) => Some(StatsRange::Calendar(year)),

        Show::Month(year, month) => {
            let first = NaiveDate::from_ymd_opt(year, month, 1)?;
            let next = match month {
                12 => NaiveDate::from_ymd_opt(year + 1, 1, 1),
                _ => NaiveDate::from_ymd_opt(year, month + 1, 1),
            }?;

            span(first, (next - first).num_days() as u64)
        }

        Show::Week(date) => {
            let (first, last) = week_span(date.year(), week_of(date))?;

            span(first, (last - first).num_days() as u64 + 1)
        }

        Show::Day(date) => span(date, 1),
    }
}

/// The Timelines page nearest a range: the day, whole week, month or year that holds all of it, and every
/// year at once for one that crosses years. A range that rolls with the clock goes by where it
/// ends.
fn timelines_for<Tz: TimeZone>(range: StatsRange, now: i64, tz: &Tz) -> Show {
    let date = |unix: i64| tz.timestamp_opt(unix, 0).single().map(|at| at.date_naive());
    let month = |date: NaiveDate| (date.year(), date.month());

    match range {
        StatsRange::All => Show::All,

        StatsRange::Calendar(year) => Show::Year(year),

        StatsRange::Year => date(now).map_or(Show::All, |today| Show::Year(today.year())),

        StatsRange::Month | StatsRange::Week => {
            date(now).map_or(Show::All, |today| Show::Month(today.year(), today.month()))
        }

        StatsRange::Span { since, until } => match (date(since), date(until - 1)) {
            (Some(from), Some(to)) if from == to => Show::Day(from),
            (Some(from), Some(to)) if week_span(from.year(), week_of(from)) == Some((from, to)) => {
                Show::Week(from)
            }
            (Some(from), Some(to)) if month(from) == month(to) => {
                Show::Month(from.year(), from.month())
            }
            (Some(from), Some(to)) if from.year() == to.year() => Show::Year(from.year()),
            _ => Show::All,
        },
    }
}

/// Exports the stats window's range as CSV, for a command that names no format.
pub(crate) fn export(state: AppState, cx: &mut App) {
    let range = shown_range(cx);
    let toast_on = showing(cx)
        .map(|(handle, _)| handle.into())
        .or_else(|| rox_panel_api::windows::front_workspace(cx).map(|(handle, _)| handle));

    export_range(state, range, None, listen_export::Format::Csv, toast_on, cx);
}

/// Asks where to save every listen in `range`, or `artist`'s alone, then reads and writes it
/// off the UI thread. The format follows the name: `.json` writes JSON, anything else CSV.
/// gpui's save dialog takes no file types, so the suggested name carries `format`. A failure
/// is said on `toast_on`.
fn export_range(
    state: AppState,
    range: StatsRange,
    artist: Option<String>,
    format: listen_export::Format,
    toast_on: Option<gpui::AnyWindowHandle>,
    cx: &mut App,
) {
    let now = unix_now();
    let stem = match &artist {
        Some(artist) => format!(
            "{} {}",
            export_stem(range),
            rox_core::settings::safe_file_stem(artist, "artist")
        ),
        None => export_stem(range),
    };
    let mut span = export_span(range, now);
    span.artist = artist.map(|name| listen_export::OneArtist {
        name,
        fold: rox_core::settings::fold_case(),
    });

    let folder = dirs::document_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_default();
    let ext = match format {
        listen_export::Format::Csv => "csv",
        listen_export::Format::Json => "json",
    };
    let name = format!("{stem}.{ext}");
    let rx =
        rox_core::desktop::prompt_for_new_path(cx, "stats: export listening", &folder, Some(&name));
    let library = state.library.clone();

    cx.spawn(async move |cx| {
        let Ok(Ok(Some(path))) = rx.await else {
            return;
        };

        // The dialog asked before handing back a file that's there.
        let target = path.clone();
        let reading = cx.update(|cx| {
            library_io::read(&library, cx, move |conn| {
                Ok(listen_export::to_file(
                    conn,
                    &span,
                    &target,
                    listen_export::Overwrite::Confirmed,
                    now,
                    &chrono::Local,
                ))
            })
        });
        let written = match reading {
            Ok(Some(task)) => task.await.map_err(|e| e.to_string()).and_then(|done| done),
            Ok(None) => Err("the library is still opening".to_string()),
            Err(e) => Err(e.to_string()),
        };

        match written {
            Ok(rows) => log::info!("stats: exported {rows} rows to {}", path.display()),

            Err(e) => {
                log::warn!("stats: exporting to {}: {e}", path.display());
                let toast = rox_panel_api::toast::Toast::new(panel::Tone::Bad, e)
                    .title(rox_i18n::t!("stats-export-failed"));
                if let Some(origin) = toast_on {
                    cx.update(|cx| toast.post(origin, cx)).ok();
                }
            }
        }
    })
    .detach();
}

/// What the control socket's `stats.export` names a range by: the keys the window saves, with a
/// bare year for a calendar year. None is the range the window shows.
fn range_named(key: Option<&str>, cx: &App) -> Result<StatsRange, String> {
    let Some(key) = key else {
        return Ok(shown_range(cx));
    };

    match key {
        "all" => Ok(StatsRange::All),
        "year" => Ok(StatsRange::Year),
        "month" => Ok(StatsRange::Month),
        "week" => Ok(StatsRange::Week),

        _ => key
            .strip_prefix(CALENDAR_KEY)
            .unwrap_or(key)
            .parse()
            .map(StatsRange::Calendar)
            .map_err(|_| {
                format!("no range {key:?}: all, year, month, week, or a calendar year like 2025")
            }),
    }
}

/// `stats.export` for the control socket: no dialog, so a file already at `path` is refused.
/// Gives the range's name and the task writing it.
pub(crate) fn export_unasked(
    state: &AppState,
    range: Option<&str>,
    path: std::path::PathBuf,
    cx: &mut App,
) -> Result<(String, gpui::Task<Result<usize, String>>), String> {
    let now = unix_now();
    let range = range_named(range, cx)?;
    let span = export_span(range, now);
    let name = span.name.clone();

    let read = library_io::read(&state.library, cx, move |conn| {
        Ok(listen_export::to_file(
            conn,
            &span,
            &path,
            listen_export::Overwrite::Never,
            now,
            &chrono::Local,
        ))
    })
    .ok_or("the library is still opening")?;

    let task = cx
        .background_executor()
        .spawn(async move { read.await.map_err(|e| e.to_string()).and_then(|done| done) });
    Ok((name, task))
}

fn export_span(range: StatsRange, now: i64) -> listen_export::Span {
    listen_export::Span {
        name: range.key().unwrap_or_else(|| "span".into()),
        since: range.since(now),
        until: range.until(),
        artist: None,
    }
}

/// The suggested file name, without its extension.
fn export_stem(range: StatsRange) -> String {
    let what = match range {
        StatsRange::Calendar(year) => year.to_string(),

        StatsRange::Span { since, .. } => chrono::Local
            .timestamp_opt(since, 0)
            .single()
            .map(|at| at.format("%Y-%m-%d").to_string())
            .unwrap_or_default(),

        _ => range.key().unwrap_or_default(),
    };

    format!("rox-listening-{what}")
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Bar `i` counts the listens in `[edges[i], edges[i + 1])`, and `bucket` is the length
/// the bars are named by. A local day can run 23 or 25 hours, so a bar's own length is
/// its edges'.
#[derive(Clone, Default)]
struct Chart {
    edges: Vec<i64>,
    bucket: i64,
}

/// What the bar asks the page for: a range, a measure, and the artist it's narrowed to.
type Pick = (StatsRange, Measure, Option<String>);

/// One pick as it was last read. `range` and `measure` are the pick the numbers were counted
/// for, and the page words them by that: a play count read as milliseconds is nonsense.
#[derive(Default)]
struct StatsData {
    range: StatsRange,
    measure: Measure,
    artist: Option<String>,
    week: u64,
    month: u64,
    year: u64,
    total: u64,
    range_total: u64,
    imported: u64,
    bars: Vec<u64>,
    chart: Chart,
    tracks: usize,
    heap_bytes: usize,
    artists: Vec<NamePlays>,
    albums: Vec<NamePlays>,
    genres: Vec<NamePlays>,
    top_tracks: Vec<TrackPlays>,
    top_files: Vec<Option<LocalCopy>>,
    recents: Vec<TrackPlays>,
    recent_files: Vec<Option<LocalCopy>>,
    playlists: Vec<NamePlays>,
    stations: Vec<StationTime>,
    week_before: u64,
    month_before: u64,
    year_before: u64,
    before: Option<u64>,
    other_total: u64,
    first: Option<i64>,
    artists_other: Vec<u64>,
    albums_other: Vec<u64>,
    genres_other: Vec<u64>,
    tracks_other: Vec<u64>,
    artists_from: Vec<Option<String>>,
    albums_from: Vec<Option<String>>,
    genres_from: Vec<Option<String>>,
    artist_moves: Vec<Option<i64>>,
    artists_new: Vec<bool>,
    reach: Option<Reach>,
}

struct Held {
    data: Rc<StatsData>,
    /// Listening or the library changed after this was read.
    stale: bool,
}

struct StatsWindow {
    state: AppState,
    /// The range and measure picked in the bar. The page draws `data`, which is another pick's
    /// until this one's read lands.
    range: StatsRange,
    /// The local years with listening in them, newest first.
    years: Vec<i32>,
    measure: Measure,
    /// The artist the page is narrowed to.
    artist: Option<String>,
    data: Rc<StatsData>,
    /// Every pick read since the window opened, so going back to one draws at once.
    held: HashMap<Pick, Held>,
    listened_read: LibraryRead,
    /// When a read for a pick with nothing held began. A reread of what's showing lands
    /// without a wait.
    asked: Option<Instant>,
    _wait_wake: Option<Task<()>>,
    bar_hover: charts::BarHover,
    clearing: bool,
    /// The track row a right press last landed on, for the menu it opens.
    menu_row: Option<(TrackList, usize)>,
    /// The station whose songs are showing.
    open_station: Option<i64>,
    dialog_focus: FocusHandle,
    scroll: ScrollHandle,
    backdrop: WindowBackdrop,
    _history_changed: Subscription,
    _library_changed: Subscription,
    _thumbs_changed: Subscription,
    _portraits_changed: Subscription,
    _backdrop_changed: Subscription,
}

impl StatsWindow {
    fn new(state: AppState, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let _history_changed = cx.subscribe(
            &state.history,
            |this: &mut Self, _, _: &HistoryEvent, cx| this.changed(cx),
        );

        let _library_changed = cx.subscribe(
            &state.library,
            |this: &mut Self, _, event: &LibraryEvent, cx| {
                if matches!(event, LibraryEvent::Updated | LibraryEvent::PlaysReloaded) {
                    this.changed(cx);
                }
            },
        );
        let _thumbs_changed = cx.observe(&state.thumbs, |_, _, cx| cx.notify());
        let _portraits_changed = cx.observe(&state.portraits, |_, _, cx| cx.notify());
        let _backdrop_changed = cx.observe(&state.now_art, |_, _, cx| cx.notify());
        rox_panel_api::windows::on_close(window, cx, move |window, _| {
            let frame = window.window_bounds().get_bounds();
            Settings::update(move |s| {
                let state = s.windows.stats.get_or_insert_with(Default::default);
                state.width = frame.size.width.into();
                state.height = frame.size.height.into();
            });
            true
        });
        let (range, measure) = Settings::load()
            .windows
            .stats
            .map(|s| (StatsRange::from_key(&s.range), measure_from_key(&s.measure)))
            .unwrap_or_default();
        let mut this = StatsWindow {
            state,
            range,
            years: Vec::new(),
            measure,
            artist: None,
            data: Rc::default(),
            held: HashMap::new(),
            listened_read: LibraryRead::default(),
            asked: None,
            _wait_wake: None,
            bar_hover: charts::BarHover::default(),
            clearing: false,
            menu_row: None,
            open_station: None,
            dialog_focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            backdrop: WindowBackdrop::default(),
            _history_changed,
            _library_changed,
            _thumbs_changed,
            _portraits_changed,
            _backdrop_changed,
        };
        this.refresh(cx);
        this
    }

    /// Every query runs off the UI thread: the window rereads on each play while it's open.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let pick = self.pick();
        let (range, measure, artist) = pick.clone();
        let fold = rox_core::settings::fold_case();
        let streams = rox_services::sources::streams();
        let library = self.state.library.clone();

        self.listened_read.read(
            &library,
            "stats",
            cx,
            |this| &mut this.listened_read,
            move |conn| {
                let first = match measure {
                    Measure::Plays => listens::earliest(conn)?,
                    Measure::Time => listen_time::earliest(conn)?,
                };
                let chart = range.chart(now, first, measure, &chrono::Local);
                let ask = ListenAsk {
                    now,
                    since: range.since(now),
                    until: range.until(),
                    chart: chart.edges.clone(),
                    names: TOP_NAMES,
                    genres: TOP_GENRES,
                    recents: RECENT_ROWS,
                    songs: STATION_SONGS,
                    fold,
                    measure,
                    before: range.before(now),
                    artist,
                    streams,
                };
                let years = recap::years(conn, &chrono::Local)?;
                Ok((chart, listen_stats(conn, &ask, &chrono::Local)?, years))
            },
            move |this, (chart, stats, years), cx| {
                this.years = years;
                this.land(pick, chart, stats, cx)
            },
        );
    }

    fn pick(&self) -> Pick {
        (self.range, self.measure, self.artist.clone())
    }

    /// Listening or the library changed. What's held still draws on the way back to a pick,
    /// with a fresh read behind it.
    fn changed(&mut self, cx: &mut Context<Self>) {
        for held in self.held.values_mut() {
            held.stale = true;
        }
        self.refresh(cx);
    }

    /// Reads a pick with nothing held, with the wait shown if it runs long.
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
        spin::wait_shows(
            self.asked.map(|since| since.elapsed()),
            self.listened_read.reading(),
        )
    }

    /// Puts the pick on the page: at once when it's held, and under the wait when it has to be
    /// read first.
    fn show_pick(&mut self, cx: &mut Context<Self>) {
        let Some(held) = self.held.get(&self.pick()) else {
            self.ask(cx);
            return;
        };

        let stale = held.stale;
        self.put(held.data.clone());
        if stale {
            self.refresh(cx);
        }
        cx.notify();
    }

    fn put(&mut self, data: Rc<StatsData>) {
        if (data.range, data.measure, &data.artist)
            != (self.data.range, self.data.measure, &self.data.artist)
        {
            self.bar_hover.clear();
        }

        self.data = data;
        self.asked = None;
    }

    fn land(&mut self, pick: Pick, chart: Chart, stats: ListenStats, cx: &mut Context<Self>) {
        let library = self.state.library.read(cx);
        let recent_files = local_files(library, &stats.recents);
        let top_files = local_files(library, &stats.top_tracks);

        let data = Rc::new(StatsData {
            range: pick.0,
            measure: pick.1,
            artist: pick.2.clone(),
            week: stats.week,
            month: stats.month,
            year: stats.year,
            total: stats.total,
            range_total: stats.range_total,
            imported: stats.imported,
            bars: stats.bars,
            chart,
            artists: stats.artists,
            albums: stats.albums,
            genres: stats.genres,
            top_tracks: stats.top_tracks,
            top_files,
            recents: stats.recents,
            recent_files,
            playlists: stats.playlists,
            stations: stats.stations,
            week_before: stats.week_before,
            month_before: stats.month_before,
            year_before: stats.year_before,
            before: stats.before,
            other_total: stats.other_total,
            first: stats.first,
            artists_other: stats.artists_other,
            albums_other: stats.albums_other,
            genres_other: stats.genres_other,
            tracks_other: stats.tracks_other,
            artists_from: stats.artists_from,
            albums_from: stats.albums_from,
            genres_from: stats.genres_from,
            artist_moves: stats.artist_moves,
            artists_new: stats.artists_new,
            reach: stats.reach,
            tracks: library.projection().map_or(0, |p| p.browse_len()),
            heap_bytes: library.projection().map_or(0, |p| p.heap_bytes()),
        });

        let held = Held {
            data: data.clone(),
            stale: false,
        };
        let showing = pick == self.pick();
        self.held.insert(pick, held);

        // A read for a pick the bar has since left is kept for the way back.
        if showing {
            self.put(data);
        }
        cx.notify();
    }

    fn set_range(&mut self, range: StatsRange, cx: &mut Context<Self>) {
        if self.range == range {
            return;
        }
        self.range = range;

        // Written as picked, since a quit never runs the close hook. A calendar year's key
        // opens the window on all time, so it would only lose the range saved before it.
        let saved = range
            .key()
            .filter(|_| !matches!(range, StatsRange::Calendar(_)));
        if let Some(key) = saved {
            Settings::update(move |s| {
                let state = s
                    .windows
                    .stats
                    .get_or_insert_with(StatsWindowState::default);
                state.range = key;
            });
        }
        self.show_pick(cx);
    }

    fn set_measure(&mut self, measure: Measure, cx: &mut Context<Self>) {
        if self.measure == measure {
            return;
        }
        self.measure = measure;

        let key = measure_key(measure);
        Settings::update(move |s| {
            let state = s
                .windows
                .stats
                .get_or_insert_with(StatsWindowState::default);
            state.measure = key.into();
        });
        self.show_pick(cx);
    }

    /// Narrows the page to one artist, or widens it back with None. Not saved: a window opens
    /// on everything.
    fn set_artist(&mut self, artist: Option<String>, cx: &mut Context<Self>) {
        if self.artist == artist {
            return;
        }

        self.artist = artist;
        self.scroll.set_offset(gpui::point(px(0.), px(0.)));
        self.show_pick(cx);
    }

    /// A count as this window reads it: plays as a number, time as a person says it.
    fn amount(&self, n: u64) -> String {
        match self.data.measure {
            Measure::Plays => rox_i18n::format::format_int(n as i64),
            Measure::Time => fmt_listened(n),
        }
    }

    /// A row's count at the right edge. Time reads wider, and one width for every row keeps
    /// the share bars the same length.
    fn readout(&self, n: u64) -> Div {
        let width = match self.data.measure {
            Measure::Plays => px(30.),
            Measure::Time => px(150.),
        };

        div()
            .flex_none()
            .min_w(width)
            .text_right()
            .text_color(palette::text_muted())
            .child(SharedString::from(self.amount(n)))
    }

    fn clear_listens(&mut self, what: listens::Clear, cx: &mut Context<Self>) {
        self.clearing = false;
        self.state
            .library
            .update(cx, |library, cx| library.clear_listens(what, cx));
        cx.notify();
    }

    fn clear_overlay(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if !self.clearing {
            return None;
        }

        if !self.dialog_focus.contains_focused(window, cx) {
            window.focus(&self.dialog_focus);
        }

        let split = self.data.imported > 0;
        let body = if split {
            rox_i18n::t!(
                "listens-clear-body",
                imported = self.data.imported,
                total = self.data.total
            )
        } else {
            rox_i18n::t!(
                "listens-clear-body-plain",
                listens = rox_i18n::t!("listens-count", count = self.data.total).to_string()
            )
        };
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .track_focus(&self.dialog_focus)
                .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                    if event.keystroke.modifiers.modified() {
                        return;
                    }
                    let enter =
                        event.keystroke.key == "enter" && this.dialog_focus.is_focused(window);
                    if event.keystroke.key == "escape" || enter {
                        this.clearing = false;
                        cx.stop_propagation();
                        cx.notify();
                    }
                }))
                .bg(gpui::rgba(0x00000066))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(tokens::SPACE_MD)
                        .w(px(380.))
                        .p(tokens::SPACE_MD)
                        .rounded(tokens::RADIUS)
                        .bg(palette::bg_menu_opaque())
                        .border_1()
                        .border_color(palette::border_light())
                        .shadow_md()
                        .child(div().child(rox_i18n::t!("listens-clear-title")))
                        .child(
                            div()
                                .text_xs()
                                .text_color(palette::text_muted())
                                .child(body),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .justify_end()
                                .gap(tokens::SPACE_SM)
                                .child(dialog_button(
                                    rox_i18n::t!("settings-common-cancel"),
                                    true,
                                    cx.listener(|this, _, _, cx| {
                                        this.clearing = false;
                                        cx.notify();
                                    }),
                                ))
                                .children(split.then(|| {
                                    dialog_button(
                                        rox_i18n::t!("listens-clear-imported"),
                                        false,
                                        cx.listener(|this, _, _, cx| {
                                            this.clear_listens(listens::Clear::Imported, cx)
                                        }),
                                    )
                                }))
                                .child(dialog_button(
                                    if split {
                                        rox_i18n::t!("listens-clear-everything")
                                    } else {
                                        rox_i18n::t!("settings-confirm-clear")
                                    },
                                    false,
                                    cx.listener(|this, _, _, cx| {
                                        this.clear_listens(listens::Clear::Everything, cx)
                                    }),
                                )),
                        ),
                ),
        )
    }

    fn pick_bar(&mut self, ix: usize, cx: &mut Context<Self>) {
        let edges = &self.data.chart.edges;
        let (Some(&began), Some(&ended)) = (edges.get(ix), edges.get(ix + 1)) else {
            return;
        };

        let range = if self.data.chart.bucket <= DAY {
            let Some((since, until)) = local_day(began) else {
                return;
            };
            StatsRange::Span { since, until }
        } else {
            StatsRange::Span {
                since: began,
                until: ended,
            }
        };
        self.set_range(range, cx);
    }

    fn play_name(&mut self, by: Rollup, name: &str, cx: &mut Context<Self>) {
        listen_play::play_name(&self.state, by, name, cx);
    }

    fn track_rows(&self, list: TrackList) -> (&[TrackPlays], &[Option<LocalCopy>]) {
        match list {
            TrackList::Top => (&self.data.top_tracks, &self.data.top_files),
            TrackList::Recent => (&self.data.recents, &self.data.recent_files),
        }
    }

    fn menu_target(&self, list: TrackList) -> Option<MenuTarget> {
        let (at, ix) = self.menu_row.filter(|(at, _)| *at == list)?;
        let (rows, files) = self.track_rows(at);

        MenuTarget::at(rows, files, ix)
    }

    fn track_menu(&self, list: TrackList, body: Div, cx: &mut Context<Self>) -> impl IntoElement {
        let weak = cx.entity().downgrade();

        body.context_menu(move |menu: PopupMenu, window, cx| {
            let Some(this) = weak.upgrade() else {
                return menu;
            };
            let Some(target) = this.read(cx).menu_target(list) else {
                return menu;
            };

            let state = this.read(cx).state.clone();
            let weak = weak.clone();
            let played = target.clone();

            listen_play::track_menu(menu, state, target, window, cx, move |_, cx| {
                weak.update(cx, |this, cx| this.play_target(list, &played, cx))
                    .ok();
            })
        })
    }

    /// Plays the row the menu opened on from where it sits in the list, or alone when a reload
    /// took it out.
    fn play_target(&mut self, list: TrackList, target: &MenuTarget, cx: &mut Context<Self>) {
        let (rows, files) = self.track_rows(list);
        listen_play::play_target(&self.state, list, target, rows, files, cx);
    }

    fn play_track(&mut self, list: TrackList, ix: usize, cx: &mut Context<Self>) {
        let (rows, files) = self.track_rows(list);
        listen_play::play_rows(&self.state, rows, files, ix, cx);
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

    fn track_cover(
        &self,
        row: &TrackPlays,
        local: Option<&LocalCopy>,
        cx: &mut Context<Self>,
    ) -> Option<Arc<Image>> {
        local
            .and_then(|local| self.cover(&local.path.to_string_lossy(), cx))
            .or_else(|| self.cover(&row.path, cx))
    }

    fn portrait(&self, name: &str, cx: &mut Context<Self>) -> Option<Arc<Image>> {
        self.state
            .portraits
            .update(cx, |portraits, cx| portraits.get(name, cx))
    }

    /// The range's total in both measures, and how it moved against the span before.
    fn headline_section(&self) -> Stateful<Div> {
        let data = &self.data;
        let title = match &data.artist {
            Some(artist) => rox_i18n::t!(
                "stats-headline-artist",
                artist = artist.clone(),
                range = data.range.name().to_string()
            ),
            None => data.range.name(),
        };

        let figures = |total: u64, measure: Measure| match measure {
            Measure::Plays => (plays_label(total), None),
            Measure::Time => card_parts(total),
        };
        let other = match data.measure {
            Measure::Plays => Measure::Time,
            Measure::Time => Measure::Plays,
        };

        // A figure with each of its numbers large and the unit beside it on the same baseline.
        let figure = |(lead, rest): (String, Option<String>), large: bool| {
            let mut row = HEADLINE.row().gap(px(6.)).flex_none();
            let size = if large { HEADLINE_LARGE } else { FIGURE };

            for part in [Some(lead), rest].into_iter().flatten() {
                let (number, unit) = figure_parts(&part);
                row = row.child(
                    HEADLINE
                        .set(div(), Face::Body, size)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette::text_bright())
                        .child(SharedString::from(number.to_string())),
                );

                if !unit.is_empty() {
                    row = row.child(
                        HEADLINE
                            .set(div(), Face::Body, UNIT)
                            .text_color(palette::text_secondary())
                            .child(SharedString::from(unit.trim().to_string())),
                    );
                }
            }

            row
        };

        div()
            .id("stats-headline")
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.))
            .py(tokens::SPACE_SM)
            .child(
                div()
                    .max_w_full()
                    .truncate()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(title),
            )
            .child(
                HEADLINE
                    .row()
                    .flex_wrap()
                    .justify_center()
                    .gap_x(tokens::SPACE_MD * 2.)
                    .child(figure(figures(data.range_total, data.measure), true))
                    .child(figure(figures(data.other_total, other), false)),
            )
            .children(self.change_line())
    }

    /// How the range moved against the span before it, or since when for all time.
    fn change_line(&self) -> Option<Div> {
        let data = &self.data;
        let muted = |text: SharedString| {
            div()
                .truncate()
                .text_color(palette::text_muted())
                .child(text)
        };

        if data.range == StatsRange::All {
            let first = data.first?;
            return Some(muted(rox_i18n::t!("stats-since", date = fmt_date(first))));
        }

        let before = data.before?;
        let (period, days) = data.range.before_words();
        let Some(change) = change_percent(data.range_total, before) else {
            let none = rox_i18n::t!("stats-change-none", period = period, days = days);
            return (data.range_total > 0).then(|| muted(none));
        };

        Some(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_XS)
                .min_w_0()
                .child(change_mark(change, percent(change)))
                .child(muted(rox_i18n::t!(
                    "stats-change-against",
                    period = period,
                    days = days
                ))),
        )
    }

    fn listens_section(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let data = &self.data;
        let cards = [
            (StatsRange::Week, data.week, Some(data.week_before)),
            (StatsRange::Month, data.month, Some(data.month_before)),
            (StatsRange::Year, data.year, Some(data.year_before)),
            (StatsRange::All, data.total, None),
        ];
        let scoped = data.range.card();
        let held = (data.tracks > 0).then(|| {
            div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(rox_i18n::t!(
                    "stats-library-held",
                    tracks = rox_i18n::format::format_int(data.tracks as i64),
                    size = heap_size(data.heap_bytes),
                ))
                .into_any_element()
        });
        let title = match data.measure {
            Measure::Plays => rox_i18n::t!("stats-section-listens"),
            Measure::Time => rox_i18n::t!("stats-section-time"),
        };
        section(
            title,
            held,
            div().flex().flex_row().gap(tokens::SPACE_SM).children(
                cards
                    .into_iter()
                    .enumerate()
                    .map(|(i, (range, count, before))| {
                        let label = range.card().unwrap_or_default();
                        let (value, rest) = match data.measure {
                            Measure::Plays => (self.amount(count), None),
                            Measure::Time => card_parts(count),
                        };
                        let change = before.and_then(|before| change_percent(count, before));
                        let card = Card {
                            label,
                            value,
                            rest,
                            change,
                        };
                        stat_card(i, card, range, Some(label) == scoped, cx)
                    }),
            ),
        )
    }

    fn chart_section(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let title = match self.data.measure {
            Measure::Plays => rox_i18n::t!("stats-section-listens-over-time"),
            Measure::Time => rox_i18n::t!("stats-section-time-over-time"),
        };
        if self.data.range_total == 0 {
            return section(title, None, empty_note(self.data.range));
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let start = self.data.range.chart_start();
        let end = self.data.range.chart_end(now);

        let pickable = !self.data.range.single_day();
        let picked = self.bar_hover.index().and_then(|ix| {
            let count = *self.data.bars.get(ix)?;
            let date = bar_when(&self.data.chart, ix, &chrono::Local)?;
            let line = match self.data.measure {
                Measure::Plays => {
                    rox_i18n::t!("stats-bucket-listens", count = count, date = date)
                }
                Measure::Time => {
                    rox_i18n::t!("stats-bucket-time", time = fmt_listened(count), date = date)
                }
            };
            Some(line.to_string())
        });
        let chart = charts::bars(
            self.data.bars.clone(),
            &self.bar_hover,
            palette::alpha(palette::accent(), 0x59),
            palette::accent(),
            palette::highlight(),
            pickable.then_some(|this: &mut Self, ix: usize, cx: &mut Context<Self>| {
                this.pick_bar(ix, cx)
            }),
            cx,
        );
        let body = div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_XS)
            .child(div().w_full().h(px(CHART_H)).child(chart))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_between()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(start)
                    .when_some(picked, |d, picked| {
                        d.child(
                            div()
                                .text_color(palette::text_secondary())
                                .child(SharedString::from(picked)),
                        )
                    })
                    .child(end),
            );
        section(
            title,
            Some(bars_note(self.data.chart.bucket, pickable)),
            body,
        )
    }

    /// A row's amounts at the right edge: the measure picked, and the other one under it.
    /// Time reads wider, and one width for every row keeps the share bars the same length.
    fn figures(&self, lead: u64, other: u64, moved: Option<Div>) -> Div {
        let other = match self.data.measure {
            Measure::Plays => fmt_listened(other),
            Measure::Time => plays_label(other),
        };

        div()
            .flex_none()
            .min_w(px(FIGURES_W))
            .flex()
            .flex_col()
            .items_end()
            .gap(px(1.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_XS)
                    .children(moved)
                    .child(
                        div()
                            .text_color(palette::text_secondary())
                            .child(SharedString::from(self.amount(lead))),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(SharedString::from(other)),
            )
    }

    /// How many places an artist row moved against the span before, when it moved.
    fn moved(&self, ix: usize) -> Option<Div> {
        // New is an artist never heard before the range, whatever the span before held.
        if self.data.artists_new.get(ix).copied().unwrap_or(false) {
            return Some(
                div()
                    .text_xs()
                    .text_color(palette::accent())
                    .child(rox_i18n::t!("stats-rank-new")),
            );
        }

        match self.data.artist_moves.get(ix)? {
            // Unranked in the span before, though heard some time earlier: nothing to say.
            None | Some(0) => None,

            Some(places) => Some(change_mark(
                *places,
                rox_i18n::format::format_int(places.abs()),
            )),
        }
    }

    fn name_section(&self, list: NameList, cx: &mut Context<Self>) -> Stateful<Div> {
        let data = &self.data;
        let (rows, other, from) = match list {
            NameList::Artists => (&data.artists, &data.artists_other, &data.artists_from),
            NameList::Albums => (&data.albums, &data.albums_other, &data.albums_from),
            NameList::Genres => (&data.genres, &data.genres_other, &data.genres_from),
        };
        let by = list.by();

        let mut body = div().flex().flex_col().gap(px(2.));
        if rows.is_empty() {
            body = body.child(empty_note(data.range));
        }

        let lead = rows.first().map_or(1, |row| row.plays).max(1);
        for (i, row) in rows.iter().enumerate() {
            let name = row.name.clone();

            let art = match list {
                NameList::Artists => art_frame(
                    self.portrait(&row.name, cx)
                        .or_else(|| self.cover(&row.art, cx)),
                    ArtShape::Circle,
                    &row.name,
                    px(ART),
                ),
                NameList::Albums => art_frame(
                    self.cover(&row.art, cx),
                    ArtShape::Square,
                    &row.name,
                    px(ART),
                ),
                NameList::Genres => genre_art(&row.name),
            };
            let moved = match list {
                NameList::Artists => self.moved(i),
                _ => None,
            };

            let source = from.get(i).and_then(|source| source.as_deref());
            let played = name.clone();
            let play = match source {
                Some(_) => play_button(
                    (list.id(), i),
                    rox_i18n::t_static("stats-play-these-tracks"),
                    move |this, cx| this.play_name(by, &played, cx),
                    cx,
                ),
                None => play_slot(),
            };
            let line = ranked_row(
                i,
                art,
                with_source(
                    div().truncate().child(SharedString::from(name.clone())),
                    source,
                ),
                row.sub.clone(),
                row.plays as f32 / lead as f32,
                play,
                self.figures(row.plays, other.get(i).copied().unwrap_or(0), moved),
            );

            let item = div().id((list.id(), i)).child(listen_play::with_name_menu(
                line,
                self.state.clone(),
                by,
                name.clone(),
            ));

            // The play control stops its own press, so a click here is on the row itself.
            body = body.child(match list {
                NameList::Artists => item.cursor_pointer().on_click(
                    cx.listener(move |this, _, _, cx| this.set_artist(Some(name.clone()), cx)),
                ),

                NameList::Genres if source.is_some() => item.cursor_pointer().on_click(
                    cx.listener(move |this, _, _, cx| this.play_name(Rollup::Genre, &name, cx)),
                ),

                NameList::Albums | NameList::Genres => item,
            });
        }

        let aside = (list == NameList::Artists && !rows.is_empty()).then(|| {
            div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(rox_i18n::t!("stats-artists-aside"))
                .into_any_element()
        });
        section(list.title(data.artist.as_deref()), aside, body)
    }

    fn track_section(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let rows = &self.data.top_tracks;
        let mut body = div().flex().flex_col().gap(px(2.));

        // Time ranks a song heard once, so only plays can come up empty on repeats alone.
        if rows.is_empty() && !self.data.recents.is_empty() && self.data.measure == Measure::Plays {
            body = body.child(
                div()
                    .py(tokens::SPACE_XS)
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("stats-empty-repeats")),
            );
        } else if rows.is_empty() {
            body = body.child(empty_note(self.data.range));
        }

        let lead = rows.first().map_or(1, |row| row.plays).max(1);
        for (ix, row) in rows.iter().enumerate() {
            let local = self.data.top_files.get(ix).and_then(|l| l.as_ref());
            let art = self.track_cover(row, local, cx);
            let tip = row_tip(row, local.is_some());
            body = body.child(
                ranked_row(
                    ix,
                    art_frame(art, ArtShape::Square, &row.title, px(ART)),
                    track_title(row),
                    track_sub(row),
                    row.plays as f32 / lead as f32,
                    track_play_button(row, TrackList::Top, ("top-track", ix), ix, cx),
                    self.figures(
                        row.plays,
                        self.data.tracks_other.get(ix).copied().unwrap_or(0),
                        None,
                    ),
                )
                .id(("top-track-row", ix))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, _, _, _| this.menu_row = Some((TrackList::Top, ix))),
                )
                .when_some(tip, |d, tip| {
                    d.tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
                }),
            );
        }
        let body = self.track_menu(TrackList::Top, body, cx);
        let title = match &self.data.artist {
            Some(artist) => rox_i18n::t!("stats-section-tracks-by", artist = artist.clone()),
            None => rox_i18n::t!("stats-section-top-tracks"),
        };
        section(title, None, body)
    }

    fn playlist_section(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let rows = &self.data.playlists;
        let mut body = div().flex().flex_col().gap(px(2.));
        if rows.is_empty() {
            body = body.child(empty_note(self.data.range));
        }

        let lead = rows.first().map_or(1, |row| row.plays).max(1);
        for (i, row) in rows.iter().enumerate() {
            let art = self.cover(&row.art, cx);
            body = body.child(ranked_row(
                i,
                art_frame(art, ArtShape::Square, &row.name, px(ART)),
                div().truncate().child(SharedString::from(row.name.clone())),
                String::new(),
                row.plays as f32 / lead as f32,
                play_slot(),
                self.readout(row.plays),
            ));
        }
        section(rox_i18n::t!("stats-section-top-playlists"), None, body)
    }

    fn station_section(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let rows = &self.data.stations;
        let mut body = div().flex().flex_col().gap(px(2.));
        if rows.is_empty() {
            body = body.child(empty_note(self.data.range));
        }

        let lead = rows.first().map_or(1, |row| row.ms).max(1);
        for (i, row) in rows.iter().enumerate() {
            let open = self.open_station == Some(row.track_id);
            let station = row.track_id;

            let chevron = svg()
                .path(if open {
                    icons::CHEVRON_DOWN
                } else {
                    icons::CHEVRON_RIGHT
                })
                .size(px(12.))
                .flex_none()
                .text_color(palette::text_muted());
            let title = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_XS)
                .overflow_hidden()
                .child(chevron)
                .child(div().truncate().child(SharedString::from(row.name.clone())));

            body = body.child(
                ranked_row(
                    i,
                    station_art(),
                    title,
                    String::new(),
                    row.ms as f32 / lead as f32,
                    play_slot(),
                    self.readout(row.ms),
                )
                .id(("station-row", i))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_station = (this.open_station != Some(station)).then_some(station);
                    cx.notify();
                })),
            );

            if open {
                body = body.child(self.station_songs(row));
            }
        }
        section(rox_i18n::t!("stats-section-top-stations"), None, body)
    }

    fn station_songs(&self, row: &StationTime) -> Div {
        let mut songs = div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .pl(px(16.) + px(ART) + tokens::SPACE_SM * 2.)
            .pb(tokens::SPACE_XS);

        if row.songs.is_empty() {
            return songs.child(
                div()
                    .py(tokens::SPACE_XS)
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("stats-station-no-songs")),
            );
        }

        for (title, artist, ms) in &row.songs {
            let line = if artist.is_empty() {
                title.clone()
            } else {
                format!("{title} - {artist}")
            };
            songs = songs.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .px(tokens::SPACE_XS)
                    .text_xs()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(palette::text_secondary())
                            .child(SharedString::from(line)),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_color(palette::text_muted())
                            .child(SharedString::from(self.amount(*ms))),
                    ),
            );
        }
        songs
    }

    fn recents_section(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        // A range that has ended lists the last of what it heard, by date: every row of a day
        // ten years back would read the same as an age.
        let past = self.data.range.until() <= now;

        let mut body = div().flex().flex_col().gap(px(2.));
        if self.data.recents.is_empty() {
            body = body.child(empty_note(self.data.range));
        }
        for (ix, row) in self.data.recents.iter().enumerate() {
            let sub = track_sub(row);
            let local = self.data.recent_files.get(ix).and_then(|l| l.as_ref());
            let art = self.track_cover(row, local, cx);
            let tip = row_tip(row, local.is_some());
            body = body.child(
                div()
                    .id(("recent-row", ix))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, _, _, _| {
                            this.menu_row = Some((TrackList::Recent, ix))
                        }),
                    )
                    .group(ROW_GROUP)
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .p(tokens::SPACE_XS)
                    .rounded(tokens::RADIUS)
                    .hover(|d| d.bg(palette::alpha(palette::bg_control(), 0x80)))
                    .when_some(tip, |d, tip| {
                        d.tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
                    })
                    .child(art_frame(art, ArtShape::Square, &row.title, px(ROW_ART)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .overflow_hidden()
                            .child(track_title(row))
                            .when(!sub.is_empty(), |d| {
                                d.child(
                                    div()
                                        .truncate()
                                        .text_xs()
                                        .text_color(palette::text_secondary())
                                        .child(SharedString::from(sub)),
                                )
                            }),
                    )
                    .child(track_play_button(
                        row,
                        TrackList::Recent,
                        ("recent", ix),
                        ix,
                        cx,
                    ))
                    .child(
                        div()
                            .flex_none()
                            .text_xs()
                            .text_color(palette::text_muted())
                            .child(SharedString::from(match past {
                                true => fmt_stamp(row.last_played),
                                false => fmt_ago(now - row.last_played),
                            })),
                    ),
            );
        }
        let body = self.track_menu(TrackList::Recent, body, cx);
        let title = match past {
            true => rox_i18n::t!("stats-section-last-listens"),
            false => rox_i18n::t!("stats-section-recent-listens"),
        };
        section(title, None, body)
    }

    /// The local library against its listening, with a way into each part left unheard. None
    /// while the page is narrowed to an artist.
    fn reach_section(&self) -> Option<Stateful<Div>> {
        let reach = self.data.reach?;
        if reach.tracks == 0 {
            return None;
        }

        let line = rox_i18n::t!(
            "stats-library-played",
            played = rox_i18n::format::format_int(reach.played as i64),
            tracks = rox_i18n::format::format_int(reach.tracks as i64),
            count = reach.tracks
        );
        let tiles = [
            (Unheard::Never, reach.tracks - reach.played),
            (Unheard::Quiet, reach.quiet_albums),
            (Unheard::Once, reach.once),
        ];

        let mut row = div().flex().flex_row().flex_wrap().gap(tokens::SPACE_SM);
        for (what, count) in tiles {
            row = row.child(reach_tile(self.state.clone(), what, count));
        }

        let aside = div()
            .text_xs()
            .text_color(palette::text_muted())
            .child(rox_i18n::t!("stats-library-aside"))
            .into_any_element();
        let body = div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .child(div().text_color(palette::text_secondary()).child(line))
            .child(share_bar(reach.played as f32 / reach.tracks as f32))
            .child(row);

        Some(section(
            rox_i18n::t!("stats-section-library"),
            Some(aside),
            body,
        ))
    }
}

/// A part of the library the listening hasn't reached, and what its tile's button plays.
#[derive(Clone, Copy)]
enum Unheard {
    /// Tracks never played, shuffled.
    Never,
    /// One album, at random, of those heard before and not in the last year.
    Quiet,
    /// Tracks played once, shuffled.
    Once,
}

impl Unheard {
    fn keys(self) -> (&'static str, &'static str) {
        match self {
            Unheard::Never => ("stats-library-never", "stats-library-never-play"),
            Unheard::Quiet => ("stats-library-quiet", "stats-library-quiet-play"),
            Unheard::Once => ("stats-library-once", "stats-library-once-play"),
        }
    }

    fn play(self, state: &AppState, cx: &mut App) {
        let library = state.library.read(cx);

        let mut ids = match self {
            Unheard::Never => library.ids_never_played(),
            Unheard::Once => library.ids_played_once(),

            Unheard::Quiet => {
                let mut albums = library.quiet_albums(unix_now() - 365 * DAY);
                shuffle_slice(&mut albums);
                if let Some(album) = albums.first() {
                    listen_play::play_name(state, Rollup::Album, album, cx);
                }
                return;
            }
        };

        shuffle_slice(&mut ids);
        ids.truncate(rox_core::QUEUE_CAP);
        listen_play::play_ids(state, &ids, 0, true, cx);
    }
}

fn reach_tile(state: AppState, what: Unheard, count: u64) -> Div {
    let (label, button) = what.keys();

    div()
        .flex_1()
        .flex_basis(px(150.))
        .min_w_0()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(2.))
        .p(tokens::SPACE_SM)
        .rounded(tokens::RADIUS)
        .bg(palette::bg_control())
        .border_1()
        .border_color(palette::border())
        .child(
            div()
                .text_xl()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette::text_bright())
                .child(SharedString::from(rox_i18n::format::format_int(
                    count as i64,
                ))),
        )
        // Two lines held for every label, so the buttons line up whether a label wraps or not.
        .child(
            div()
                .w_full()
                .h(px(TILE_LABEL_H))
                .overflow_hidden()
                .text_xs()
                .text_color(palette::text_muted())
                .child(rox_i18n::t!(label, count = count)),
        )
        .child(
            div().pt(tokens::SPACE_XS).max_w_full().child(
                settings_ui::small_button(
                    rox_i18n::t!(button),
                    icons::PLAY,
                    count == 0,
                    move |_, _, cx| what.play(&state, cx),
                )
                .keyed(button),
            ),
        )
}

fn heap_size(bytes: usize) -> String {
    let mb = bytes as f64 / 1_000_000.;
    if mb < 1000. {
        rox_i18n::format::format_unit(mb, 1, "MB")
    } else {
        rox_i18n::format::format_unit(mb / 1000., 1, "GB")
    }
}

/// Time listened as a person says it, in the part a card leads with and what's left over:
/// minutes under an hour, hours then minutes past one. The words are `fmt_span`'s, which would
/// go on to days and weeks.
fn listened_parts(ms: u64) -> (String, Option<String>) {
    let minutes = ms / 60_000;
    let (hours, rest) = (minutes / 60, minutes % 60);
    let unit = |key: &str, count: u64| rox_i18n::t!(key, count = count).to_string();

    if hours == 0 {
        return (unit("span-minutes", minutes), None);
    }

    let rest = (rest > 0).then(|| unit("span-minutes", rest));
    (unit("span-hours", hours), rest)
}

/// A card's time, which leads with days once there's a whole one. A total read on its own is
/// easier in its largest unit. The lists stay in hours so a column compares in one unit.
fn card_parts(ms: u64) -> (String, Option<String>) {
    let hours = ms / 3_600_000;

    if hours < 24 {
        return listened_parts(ms);
    }

    let unit = |key: &str, count: u64| rox_i18n::t!(key, count = count).to_string();
    let (days, left) = (hours / 24, hours % 24);
    let rest = (left > 0).then(|| unit("span-hours", left));
    (unit("span-days", days), rest)
}

pub(crate) fn fmt_listened(ms: u64) -> String {
    match listened_parts(ms) {
        (lead, None) => lead,

        (lead, Some(rest)) => rox_i18n::t!("span-pair", first = lead, second = rest).to_string(),
    }
}

fn fmt_stamp(unix: i64) -> String {
    use chrono::Local;
    let Some(local) = Local.timestamp_opt(unix, 0).single() else {
        return String::new();
    };
    rox_i18n::format::format_datetime_seconds(
        local.year(),
        local.month() as u8,
        local.day() as u8,
        local.hour() as u8,
        local.minute() as u8,
        local.second() as u8,
    )
}

/// The stretch bar `ix` counts, both ends named: its start alone would read as the moment of a
/// listen that came hours or days after it.
fn bar_when<Tz: TimeZone>(chart: &Chart, ix: usize, tz: &Tz) -> Option<String> {
    use rox_i18n::format::{format_date, format_time};

    let at = |unix: i64| Some(tz.timestamp_opt(unix, 0).single()?.naive_local());
    let date = |at: NaiveDateTime| format_date(at.year(), at.month() as u8, at.day() as u8);
    let time = |at: NaiveDateTime| format_time(at.hour() as u8, at.minute() as u8);

    let (since, until) = (*chart.edges.get(ix)?, *chart.edges.get(ix + 1)?);
    let (began, ended) = (at(since)?, at(until)?);

    if chart.bucket < DAY {
        return Some(
            rox_i18n::t!(
                "stats-bucket-hours",
                date = date(began),
                from = time(began),
                to = time(ended)
            )
            .to_string(),
        );
    }

    // The bar ends on a midnight, so the last day it counts is the one before.
    let last = at(until - 1)?;
    if began.date() == last.date() {
        return Some(date(began));
    }

    Some(rox_i18n::t!("stats-bucket-days", from = date(began), to = date(last)).to_string())
}

fn bars_note(bucket: i64, pickable: bool) -> AnyElement {
    const HOUR: i64 = 3600;
    let text = if !pickable {
        rox_i18n::t!("stats-bars-hourly")
    } else if bucket < DAY {
        let hours = ((bucket + HOUR / 2) / HOUR).max(1) as u64;
        rox_i18n::t!("stats-bars-hours", hours = hours)
    } else if bucket == DAY {
        rox_i18n::t!("stats-bars-daily")
    } else if bucket == 7 * DAY {
        rox_i18n::t!("stats-bars-weekly")
    } else {
        let days = ((bucket + DAY / 2) / DAY) as u64;
        rox_i18n::t!("stats-bars-days", days = days)
    };
    div()
        .text_xs()
        .text_color(palette::text_muted())
        .child(text)
        .into_any_element()
}

fn local_day(unix: i64) -> Option<(i64, i64)> {
    use chrono::{Days, Local};
    let date = Local.timestamp_opt(unix, 0).single()?.date_naive();
    let midnight = |date: NaiveDate| local_instant(date.and_time(NaiveTime::MIN), &Local);
    Some((
        midnight(date)?,
        midnight(date.checked_add_days(Days::new(1))?)?,
    ))
}

/// Bars `step` long on the local clock, from the midnight that starts `since`'s day until
/// one holds `now`. Stepping the wall clock keeps a day bar on midnight across a daylight
/// saving change, where stepping seconds would slide it an hour.
fn local_bars<Tz: TimeZone>(since: i64, now: i64, step: TimeDelta, tz: &Tz) -> Chart {
    const MOST_BARS: usize = 400;

    let bucket = step.num_seconds();
    let Some(first) = tz.timestamp_opt(since, 0).single() else {
        return Chart::default();
    };

    let mut at = first.date_naive().and_time(NaiveTime::MIN);
    let mut edges = Vec::new();
    while let Some(edge) = local_instant(at, tz) {
        edges.push(edge);
        if edge > now || edges.len() > MOST_BARS {
            break;
        }
        at += step;
    }

    Chart { edges, bucket }
}

/// The instant a local wall-clock time names. A clock that skips past it, as some zones
/// do at midnight on a daylight saving change, starts the day at the hour after.
fn local_instant<Tz: TimeZone>(at: NaiveDateTime, tz: &Tz) -> Option<i64> {
    tz.from_local_datetime(&at)
        .earliest()
        .or_else(|| {
            tz.from_local_datetime(&(at + TimeDelta::hours(1)))
                .earliest()
        })
        .map(|t| t.timestamp())
}

/// A figure as its number and the unit word after it, so a card can draw the number large.
/// Every locale's spans lead with the number, and a figure that doesn't is all number.
fn figure_parts(figure: &str) -> (&str, &str) {
    let numeric =
        |c: char| c.is_numeric() || c.is_whitespace() || matches!(c, ',' | '.' | '\'' | '\u{2019}');
    let end = figure.find(|c| !numeric(c)).unwrap_or(figure.len());
    let (number, unit) = figure.split_at(end);

    if number.trim().is_empty() {
        return (figure, "");
    }
    (number.trim_end(), unit)
}

/// Text sizes in rems: a figure's number, the headline's own, and the unit beside either.
const FIGURE: f32 = 1.25;
const HEADLINE_LARGE: f32 = 1.875;
const UNIT: f32 = 0.875;

const CARD: Baseline = Baseline::new(1.75, &[(Face::Body, FIGURE), (Face::Body, UNIT)]);
const HEADLINE: Baseline = Baseline::new(
    HEADLINE_LARGE * 1.2,
    &[
        (Face::Body, HEADLINE_LARGE),
        (Face::Body, FIGURE),
        (Face::Body, UNIT),
    ],
);

/// What a range card shows.
struct Card {
    label: &'static str,
    value: String,
    /// The figure's second unit, the minutes past the hours.
    rest: Option<String>,
    /// In percent, against the same length of time before.
    change: Option<i64>,
}

/// A range's total, and the way to that range. Only the number is drawn large: "3,514 hours" at
/// that size doesn't fit the card in the narrowest window.
fn stat_card(
    ix: usize,
    card: Card,
    range: StatsRange,
    scoped: bool,
    cx: &mut Context<StatsWindow>,
) -> Stateful<Div> {
    let (number, unit) = figure_parts(&card.value);

    div()
        .id(("stats-card", ix))
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(2.))
        .p(tokens::SPACE_SM)
        .rounded(tokens::RADIUS)
        .bg(palette::bg_control())
        .border_1()
        .border_color(if scoped {
            palette::accent()
        } else {
            palette::border()
        })
        .cursor_pointer()
        .when(!scoped, |d| {
            d.hover(|d| d.border_color(palette::alpha(palette::accent(), 0x80)))
        })
        .on_click(cx.listener(move |this, _, _, cx| this.set_range(range, cx)))
        .child(
            // The second unit sits beside the first while the card has the width, and drops
            // under it when it doesn't.
            CARD.row()
                .flex_wrap()
                .gap_x(px(4.))
                .gap_y(px(2.))
                .child(
                    CARD.row()
                        .gap(px(4.))
                        .min_w_0()
                        .max_w_full()
                        .overflow_hidden()
                        .child(
                            CARD.set(div(), Face::Body, FIGURE)
                                .flex_none()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette::text_bright())
                                .child(SharedString::from(number.to_string())),
                        )
                        .when(!unit.is_empty(), |d| {
                            d.child(
                                CARD.set(div(), Face::Body, UNIT)
                                    .truncate()
                                    .text_color(palette::text_secondary())
                                    .child(SharedString::from(unit.to_string())),
                            )
                        }),
                )
                .when_some(card.rest, |d, rest| {
                    d.child(
                        CARD.set(div(), Face::Body, UNIT)
                            .min_w_0()
                            .truncate()
                            .text_color(palette::text_secondary())
                            .child(rox_i18n::t!("stats-card-and", rest = rest)),
                    )
                }),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_XS)
                .mt_auto()
                .min_w_0()
                .text_xs()
                .child(
                    div()
                        .truncate()
                        .text_color(palette::text_muted())
                        .child(card.label),
                )
                .when_some(card.change, |d, change| {
                    d.child(change_mark(change, percent(change)))
                }),
        )
}

/// `now` against `before` in whole percent. None with nothing before to compare with.
fn change_percent(now: u64, before: u64) -> Option<i64> {
    if before == 0 {
        return None;
    }

    let change = (now as f64 - before as f64) / before as f64 * 100.;
    Some(change.round() as i64)
}

fn percent(change: i64) -> String {
    rox_i18n::format::format_percent(change.unsigned_abs() as f64)
}

/// An arrow up or down with `text` beside it, in the stats widget's colours for a change.
fn change_mark(change: i64, text: String) -> Div {
    let (icon, color) = match change.signum() {
        1 => (icons::ARROW_UP, palette::accent()),
        -1 => (icons::ARROW_DOWN, palette::text_muted()),
        _ => (icons::MINUS, palette::text_faint()),
    };

    div()
        .flex()
        .flex_row()
        .items_center()
        .flex_none()
        .whitespace_nowrap()
        .text_xs()
        .text_color(color)
        .child(svg().path(icon).size(px(11.)).flex_none().text_color(color))
        .child(SharedString::from(text))
}

fn rank(ix: usize) -> Div {
    div()
        .flex_none()
        .w(px(16.))
        .text_xs()
        .text_right()
        .text_color(if ix < 3 {
            palette::accent()
        } else {
            palette::text_faint()
        })
        .child(SharedString::from((ix + 1).to_string()))
}

fn ranked_row(
    ix: usize,
    art: Div,
    title: Div,
    sub: String,
    share: f32,
    play: AnyElement,
    readout: Div,
) -> Div {
    div()
        .group(ROW_GROUP)
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_SM)
        .p(tokens::SPACE_XS)
        .rounded(tokens::RADIUS)
        .hover(|d| d.bg(palette::alpha(palette::bg_control(), 0x80)))
        .child(rank(ix))
        .child(art)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(3.))
                .overflow_hidden()
                .child(title)
                .when(!sub.is_empty(), |d| {
                    d.child(
                        div()
                            .truncate()
                            .text_xs()
                            .text_color(palette::text_secondary())
                            .child(SharedString::from(sub)),
                    )
                })
                .child(share_bar(share)),
        )
        .child(play)
        .child(readout)
}

/// A title with the icon of the plugin it plays from after it.
fn with_source(title: Div, source: Option<&str>) -> Div {
    let Some(source) = source.filter(|source| source.starts_with(PLUGIN_PREFIX)) else {
        return title;
    };
    let icon = rox_services::plugins::icon(source).unwrap_or_else(|| icons::PLUG.into());

    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_XS)
        .child(title.min_w_0())
        .child(
            svg()
                .path(icon)
                .size(px(12.))
                .flex_none()
                .text_color(palette::text_muted()),
        )
}

fn track_title(row: &TrackPlays) -> Div {
    let title = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_XS)
        .overflow_hidden()
        .when(row.live, |d| {
            d.child(
                svg()
                    .path(icons::RADIO)
                    .size(px(12.))
                    .flex_none()
                    .text_color(palette::text_muted()),
            )
        })
        .child(
            div()
                .truncate()
                .child(SharedString::from(row.title.clone())),
        );

    with_source(title, Some(&row.source))
}

fn track_sub(row: &TrackPlays) -> String {
    match (row.artist.is_empty(), row.album.is_empty()) {
        (false, false) => format!("{} - {}", row.artist, row.album),
        (false, true) => row.artist.clone(),
        (true, false) => row.album.clone(),
        (true, true) => String::new(),
    }
}

fn row_tip(row: &TrackPlays, has_file: bool) -> Option<&'static str> {
    if is_unknown(row) {
        return Some(rox_i18n::t_static("stats-unknown-row"));
    }

    row.live.then(|| match has_file {
        true => rox_i18n::t_static("history-live-plays-file"),
        false => rox_i18n::t_static("history-live-plays-station"),
    })
}

fn track_play_button(
    row: &TrackPlays,
    list: TrackList,
    id: impl Into<gpui::ElementId>,
    ix: usize,
    cx: &mut Context<StatsWindow>,
) -> gpui::AnyElement {
    if is_unknown(row) {
        return play_slot();
    }

    play_button(
        id,
        rox_i18n::t_static("stats-play-this-track"),
        move |this, cx| this.play_track(list, ix, cx),
        cx,
    )
}

fn art_frame(image: Option<Arc<Image>>, shape: ArtShape, name: &str, side: gpui::Pixels) -> Div {
    let round = |element: gpui::Img| match shape {
        ArtShape::Circle => element.rounded_full(),
        ArtShape::Square => element.rounded(tokens::RADIUS),
    };
    let content: AnyElement = match image {
        Some(image) => div()
            .size(side)
            .overflow_hidden()
            .child(round(img(image).size_full().object_fit(ObjectFit::Cover)))
            .into_any_element(),
        None => {
            let empty = div()
                .size(side)
                .flex()
                .items_center()
                .justify_center()
                .bg(palette::bg_control());
            match shape {
                ArtShape::Circle => empty
                    .rounded_full()
                    .text_color(palette::text_faint())
                    .child(SharedString::from(initial(name)))
                    .into_any_element(),
                ArtShape::Square => empty
                    .rounded(tokens::RADIUS)
                    .child(
                        svg()
                            .path(icons::MUSIC)
                            .size(side * 0.4)
                            .text_color(palette::text_faint()),
                    )
                    .into_any_element(),
            }
        }
    };
    div().flex_none().child(content)
}

/// A genre's colours and motif, as a square the size of a row's art.
fn genre_art(name: &str) -> Div {
    let (color, partner) = palette::genre_color_pair(name);
    let seed = palette::genre_seed(name);

    div()
        .flex_none()
        .size(px(ART))
        .relative()
        .overflow_hidden()
        .rounded(tokens::RADIUS)
        .bg(linear_gradient(
            ((seed >> 45) % 360) as f32,
            linear_color_stop(color, 0.0),
            linear_color_stop(partner, 1.0),
        ))
        .child(motif(seed, palette::text_on(color)))
}

fn initial(name: &str) -> String {
    name.chars()
        .next()
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_default()
}

fn share_bar(fraction: f32) -> Div {
    div()
        .h(px(3.))
        .w_full()
        .rounded_full()
        .bg(palette::alpha(palette::text_muted(), 0x2e))
        .child(
            div()
                .h_full()
                .w(relative(fraction.clamp(0.02, 1.0)))
                .rounded_full()
                .bg(palette::alpha(palette::accent(), 0xcc)),
        )
}

fn plays_label(plays: u64) -> String {
    rox_i18n::t!("stats-plays-count", count = plays).to_string()
}

/// The space a play button takes, for a row with nothing to play.
fn play_slot() -> AnyElement {
    div().flex_none().w(px(PLAY_SLOT_W)).into_any_element()
}

fn station_art() -> Div {
    div().flex_none().child(
        div()
            .size(px(ART))
            .flex()
            .items_center()
            .justify_center()
            .rounded(tokens::RADIUS)
            .bg(palette::bg_control())
            .child(
                svg()
                    .path(icons::RADIO)
                    .size(px(ART) * 0.4)
                    .text_color(palette::text_faint()),
            ),
    )
}

fn play_button(
    id: impl Into<gpui::ElementId>,
    tip: &'static str,
    on_click: impl Fn(&mut StatsWindow, &mut Context<StatsWindow>) + 'static,
    cx: &mut Context<StatsWindow>,
) -> gpui::AnyElement {
    div()
        .flex_none()
        .w(px(PLAY_SLOT_W))
        .opacity(0.)
        .group_hover(ROW_GROUP, |s| s.opacity(1.))
        // A press here plays, and must not reach a row that does something else on a click.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(panel::icon_control(
            icons::PLAY,
            palette::text_muted(),
            panel::Tip::keyed(id, tip),
            on_click,
            cx,
        ))
        .into_any_element()
}

fn clear_button(inert: bool, cx: &mut Context<StatsWindow>) -> Stateful<Div> {
    bar_button(
        "stats-clear-history",
        icons::BROOM,
        rox_i18n::t!("listens-clear-button"),
        inert,
        cx.listener(|this: &mut StatsWindow, _, _, cx| {
            this.clearing = true;
            cx.notify();
        }),
    )
}

fn recap_button(inert: bool, cx: &mut Context<StatsWindow>) -> Stateful<Div> {
    bar_button(
        "stats-open-recap",
        icons::HISTORY,
        rox_i18n::t!("recap-open"),
        inert,
        cx.listener(|this: &mut StatsWindow, _, _, cx| {
            let show = timelines_for(this.range, unix_now(), &chrono::Local);
            crate::recap_window::open_at(this.state.clone(), Some(show), cx);
        }),
    )
}

/// The export button: a menu of the formats `range`'s listening is written in, and again for
/// `artist` alone where the page is narrowed to one. It's as tall as whatever row it's put in.
/// The menu's heading names it and says what it covers, since a tooltip would lie over the
/// open menu and the file is only ever the stretch on the page.
fn export_button(
    id: &'static str,
    icon: &'static str,
    state: AppState,
    (range, covers, artist): (StatsRange, SharedString, Option<String>),
    inert: bool,
) -> Stateful<Div> {
    let mut button = settings_ui::menu_button((id, 0usize), "", icon).h_full();
    button.style().align_self = Some(gpui::AlignSelf::Stretch);

    let button = if inert {
        button.opacity(0.5).cursor_default().into_any_element()
    } else {
        button
            .dropdown_menu(move |menu, _, _| {
                let item = |format: listen_export::Format, artist: Option<String>| {
                    let state = state.clone();
                    let label = match format {
                        listen_export::Format::Csv => rox_i18n::t!("stats-export-csv"),
                        listen_export::Format::Json => rox_i18n::t!("stats-export-json"),
                    };

                    PopupMenuItem::new(label).on_click(move |_, window, cx| {
                        let origin = Some(window.window_handle());
                        export_range(state.clone(), range, artist.clone(), format, origin, cx)
                    })
                };

                let menu = menu
                    .label(rox_i18n::t!(
                        "stats-export-range",
                        range = covers.to_string()
                    ))
                    .item(item(listen_export::Format::Csv, None))
                    .item(item(listen_export::Format::Json, None));
                let Some(artist) = artist.clone() else {
                    return menu;
                };

                menu.separator()
                    .label(rox_i18n::t!("stats-export-artist", artist = artist.clone()))
                    .item(item(listen_export::Format::Csv, Some(artist.clone())))
                    .item(item(listen_export::Format::Json, Some(artist)))
            })
            .into_any_element()
    };

    let mut lane = div().id(id).flex().flex_none().child(button);
    lane.style().align_self = Some(gpui::AlignSelf::Stretch);
    lane
}

/// The export button for the listening a Timelines page covers, named as that page names
/// itself. None, or a page the clock can't place, leaves it inert.
pub(crate) fn page_export_button(
    state: AppState,
    page: Option<(Show, SharedString)>,
) -> Stateful<Div> {
    let page = page.and_then(|(show, name)| Some((range_for(show, &chrono::Local)?, name)));
    let inert = page.is_none();
    let (range, name) = page.unwrap_or_default();

    export_button(
        "recap-export-listening",
        icons::FILE_TEXT,
        state,
        (range, name, None),
        inert,
    )
}

/// The artist the page is narrowed to, and the way back to everything.
fn artist_chip(artist: String, cx: &mut Context<StatsWindow>) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(2.))
        .flex_shrink()
        .min_w_0()
        .mr(tokens::SPACE_SM)
        .pl(tokens::SPACE_SM)
        .rounded(tokens::RADIUS)
        .bg(palette::bg_control())
        .border_1()
        .border_color(palette::alpha(palette::accent(), 0x80))
        .child(
            div()
                .truncate()
                .child(rox_i18n::t!("stats-artist-chip", artist = artist)),
        )
        .child(panel::icon_control(
            icons::CLOSE,
            palette::text_muted(),
            panel::Tip::keyed(
                "stats-artist-clear",
                rox_i18n::t_static("stats-artist-clear"),
            ),
            |this: &mut StatsWindow, cx| this.set_artist(None, cx),
            cx,
        ))
}

/// The icon buttons after the range group, a small gap from it and between each other.
fn bar_buttons(buttons: impl IntoIterator<Item = Stateful<Div>>) -> Div {
    let mut lane = div()
        .flex()
        .flex_row()
        .flex_none()
        .gap(tokens::SPACE_SM)
        .ml(tokens::SPACE_SM)
        .children(buttons);
    lane.style().align_self = Some(gpui::AlignSelf::Stretch);
    lane
}

/// An icon button for a window's bar, named by its tooltip and as tall as the row it's put in.
pub(crate) fn bar_button(
    id: &'static str,
    icon: &'static str,
    label: SharedString,
    inert: bool,
    on_click: impl Fn(&settings_ui::Press, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let mut button = settings_ui::icon_button(icon, inert, on_click)
        .filled()
        .flex()
        .items_center()
        .justify_center()
        .px(tokens::SPACE_SM);
    button.style().align_self = Some(gpui::AlignSelf::Stretch);
    let mut lane = div()
        .id(id)
        .flex()
        .flex_none()
        .tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx))
        .child(button);
    lane.style().align_self = Some(gpui::AlignSelf::Stretch);
    lane
}

/// Two lists side by side when each has `PAIR_W`, one over the other when not.
fn pair(left: impl IntoElement, right: impl IntoElement) -> Div {
    let half = || div().flex_1().flex_basis(px(PAIR_W)).min_w_0();

    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .gap(SECTION_GAP)
        .child(half().child(left))
        .child(half().child(right))
}

fn empty_note(range: StatsRange) -> Div {
    div()
        .py(tokens::SPACE_XS)
        .text_color(palette::text_muted())
        .child(match range {
            StatsRange::All => rox_i18n::t!("stats-empty-all"),
            _ => rox_i18n::t!("stats-empty-range"),
        })
}

impl Render for StatsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let player = self.state.player.entity_id();
        palette::note_focus(player, window.is_window_active(), cx);
        panel::window_body(player, || {
            let measures = [
                (rox_i18n::t!("stats-measure-plays"), Measure::Plays),
                (rox_i18n::t!("stats-measure-time"), Measure::Time),
            ];
            let range = div()
                .flex()
                .flex_row()
                .items_center()
                .flex_none()
                .pl(tokens::SPACE_MD)
                .pr(tokens::SPACE_MD)
                .py(tokens::SPACE_SM)
                .border_b_1()
                .border_color(palette::border())
                .child(
                    div()
                        .id("stats-measure")
                        .flex_none()
                        .mr(tokens::SPACE_MD)
                        .child(panel::choices_shared(
                            &measures,
                            self.measure,
                            |this: &mut Self, measure, cx| this.set_measure(measure, cx),
                            cx,
                        )),
                )
                .children(self.artist.clone().map(|artist| artist_chip(artist, cx)))
                // A picked bar's span is on no card, so the bar names it.
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(palette::text_secondary())
                        .children(self.range.label()),
                )
                .child(bar_buttons([
                    recap_button(self.years.is_empty(), cx),
                    export_button(
                        "stats-export",
                        icons::DOWNLOAD,
                        self.state.clone(),
                        (self.range, self.range.name(), self.artist.clone()),
                        self.data.total == 0,
                    ),
                    clear_button(self.data.total == 0, cx),
                ]));
            let waiting = self.waiting();
            let loading = !self.listened_read.landed();
            let held_back = self.asked.is_some_and(|since| since.elapsed() < HOLD_BACK);
            let page = div().flex().flex_col().gap(SECTION_GAP);
            let page = if loading {
                page
            } else {
                let whole = self.data.artist.is_none();
                page.child(self.listens_section(cx))
                    .child(self.chart_section(cx))
                    .child(self.headline_section())
                    .child(pair(
                        self.name_section(NameList::Artists, cx),
                        self.name_section(NameList::Albums, cx),
                    ))
                    .child(pair(
                        self.track_section(cx),
                        self.name_section(NameList::Genres, cx),
                    ))
                    .when(whole && self.data.measure == Measure::Time, |page| {
                        page.child(self.playlist_section(cx))
                            .child(self.station_section(cx))
                    })
                    .children(self.reach_section())
                    .child(self.recents_section(cx))
            };

            div()
                .size_full()
                .flex()
                .flex_row()
                .bg(palette::bg_elevated())
                .text_color(palette::text_bright())
                .text_sm()
                .children(self.backdrop.layer(&self.state.now_art, window, cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .flex()
                        .flex_col()
                        .bg(palette::bg_elevated())
                        .child(range)
                        .child(
                            div()
                                .flex_1()
                                .min_h_0()
                                .relative()
                                .child(
                                    div()
                                        .id("stats-page")
                                        .size_full()
                                        .overflow_y_scroll()
                                        .track_scroll(&self.scroll)
                                        .p(tokens::SPACE_MD)
                                        .pr(tokens::SPACE_MD + px(16.))
                                        .child(page),
                                )
                                .child(
                                    div()
                                        .absolute()
                                        .inset_0()
                                        .child(Scrollbar::vertical(&self.scroll)),
                                )
                                // Nothing has landed yet. A read that's back inside the
                                // hold-back never shows the wait.
                                .when(loading && !held_back, |d| {
                                    d.child(div().absolute().inset_0().child(spin::wait_face(
                                        rox_i18n::t!("library-wait-loading"),
                                    )))
                                })
                                // Another pick is on its way: the one showing dims under the
                                // mark and takes no clicks.
                                .when(waiting && !loading, |d| {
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
                        ),
                )
                .children(self.clear_overlay(window, cx))
                .into_any_element()
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use chrono::{Days, FixedOffset};
    use rox_library::listens::Listen;
    use rox_library::rusqlite::Connection;
    use rox_library::store;

    use super::*;

    fn listens_at(times: &[i64]) -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();

        for &played_at in times {
            let listen = Listen {
                track_id: 0,
                played_at,
                title: "t".into(),
                artist: "a".into(),
                album: "b".into(),
                genre: String::new(),
                path: "/m/t.flac".into(),
            };
            listens::append(&conn, &listen).unwrap();
        }
        conn
    }

    fn local(tz: &FixedOffset, unix: i64) -> NaiveDateTime {
        tz.timestamp_opt(unix, 0).unwrap().naive_local()
    }

    #[test]
    fn a_daily_bar_counts_one_local_day_and_its_hours_add_up_to_it() {
        // Five hours behind UTC, mid-afternoon.
        let tz = FixedOffset::west_opt(5 * 3600).unwrap();
        let now = tz
            .with_ymd_and_hms(2026, 12, 14, 15, 0, 0)
            .unwrap()
            .timestamp();

        // Listens a minute or two either side of each of the last ten local midnights.
        let today = local(&tz, now).date();
        let mut times = Vec::new();
        for back in 0..10 {
            let day = today.checked_sub_days(Days::new(back)).unwrap();
            let midnight = local_instant(day.and_time(NaiveTime::MIN), &tz).unwrap();
            times.extend([midnight - 120, midnight + 60, midnight + 120]);
        }
        let conn = listens_at(&times);

        let chart = StatsRange::Month.chart(now, None, Measure::Plays, &tz);
        let bars = listens::histogram(&conn, &chart.edges, i64::MAX).unwrap();
        let own: Vec<u64> = chart
            .edges
            .windows(2)
            .map(|bar| {
                let day = local(&tz, bar[0]).date();
                times
                    .iter()
                    .filter(|&&t| local(&tz, t).date() == day)
                    .count() as u64
            })
            .collect();
        assert_eq!(
            bars, own,
            "each bar counts the listens of its own local day"
        );
        assert_eq!(bars.iter().sum::<u64>(), times.len() as u64);

        for (ix, &count) in bars.iter().enumerate() {
            let (began, ended) = (chart.edges[ix], chart.edges[ix + 1]);
            let day = local(&tz, began);
            assert_eq!(
                day.time(),
                NaiveTime::MIN,
                "bar {ix} starts on a local midnight"
            );

            // Picking the bar shows that day by the hour.
            let hours = StatsRange::Span {
                since: began,
                until: ended,
            }
            .chart(now, None, Measure::Plays, &tz);
            let hourly = listens::histogram(&conn, &hours.edges, ended).unwrap();
            assert_eq!(hourly.len(), 24);
            assert_eq!(hourly.iter().sum::<u64>(), count, "bar {ix}'s hours");
        }
    }

    #[test]
    fn every_range_lays_its_bars_on_the_local_clock() {
        // Half an hour off the hour, early morning.
        let tz = FixedOffset::east_opt(5 * 3600 + 1800).unwrap();
        let now = tz
            .with_ymd_and_hms(2026, 12, 14, 3, 10, 0)
            .unwrap()
            .timestamp();
        let first = now - 400 * DAY;

        for range in [
            StatsRange::Week,
            StatsRange::Month,
            StatsRange::Year,
            StatsRange::All,
        ] {
            let chart = range.chart(now, Some(first), Measure::Plays, &tz);
            let edges = &chart.edges;

            assert!(edges.windows(2).all(|bar| bar[0] < bar[1]));
            assert!(
                edges[0] <= range.since(now).max(first),
                "the bars reach back over the range"
            );
            assert!(
                edges[edges.len() - 2] <= now && now < edges[edges.len() - 1],
                "the last bar holds now"
            );
            if range == StatsRange::All {
                assert!(edges.len() <= 50, "All has {} bars", edges.len() - 1);
            }

            for &edge in edges {
                let at = local(&tz, edge);
                let hours: &[u32] = if chart.bucket < DAY {
                    &[0, 6, 12, 18]
                } else {
                    &[0]
                };
                assert!(
                    at.minute() == 0 && hours.contains(&at.hour()),
                    "{at} is a bar edge"
                );
            }
        }

        let fresh = StatsRange::All.chart(now, Some(now - 3600), Measure::Plays, &tz);
        assert_eq!(
            fresh.edges.len(),
            2,
            "a first listen this morning makes one day bar"
        );
    }

    #[test]
    fn a_bar_is_named_by_the_stretch_it_counts() {
        rox_i18n::pin_thread_locale("de");
        // Five hours behind UTC, with one listen at ten past ten in the morning.
        let tz = FixedOffset::west_opt(5 * 3600).unwrap();
        let at = |hour, minute| {
            tz.with_ymd_and_hms(2027, 1, 1, hour, minute, 0)
                .unwrap()
                .timestamp()
        };
        let now = at(11, 14);
        let conn = listens_at(&[at(10, 10)]);
        let (since, until) = (at(0, 0), at(0, 0) + DAY);

        // The bar that holds the listen, in each view.
        let when = |range: StatsRange| {
            let chart = range.chart(now, None, Measure::Time, &tz);
            let bars = listens::histogram(&conn, &chart.edges, i64::MAX).unwrap();
            let ix = bars.iter().position(|&count| count == 1).unwrap();
            bar_when(&chart, ix, &tz).unwrap()
        };

        let day = rox_i18n::format::format_date(2027, 1, 1);
        assert_eq!(
            when(StatsRange::Span { since, until }),
            format!("{day}, 10:00 bis 11:00")
        );
        assert_eq!(when(StatsRange::Week), format!("{day}, 06:00 bis 12:00"));
        assert_eq!(when(StatsRange::Month), day);

        // A year starts on January 1 2026, and its 53rd week on December 31.
        assert_eq!(
            when(StatsRange::Year),
            format!(
                "{} bis {}",
                rox_i18n::format::format_date(2026, 12, 31),
                rox_i18n::format::format_date(2027, 1, 6)
            )
        );
    }

    #[test]
    fn a_short_span_draws_time_in_hour_bars_and_plays_finer() {
        let tz = FixedOffset::east_opt(0).unwrap();
        let since = 1_765_000_800;
        let span = StatsRange::Span {
            since,
            until: since + 6 * HOUR,
        };

        assert_eq!(span.chart(since, None, Measure::Plays, &tz).bucket, 15 * 60);

        let time = span.chart(since, None, Measure::Time, &tz);
        assert_eq!(time.bucket, HOUR);
        assert_eq!(time.edges.len(), 7, "six hour bars");
    }

    #[test]
    fn a_card_leads_with_days_from_a_whole_one() {
        let hours = |h: u64, m: u64| (h * 60 + m) * 60_000;
        let both = |lead: &str, rest: &str| (lead.to_string(), Some(rest.to_string()));

        assert_eq!(card_parts(hours(0, 32)), ("32 minutes".to_string(), None));
        assert_eq!(card_parts(hours(23, 59)), both("23 hours", "59 minutes"));
        assert_eq!(card_parts(hours(24, 59)), ("1 day".to_string(), None));
        assert_eq!(card_parts(hours(34, 52)), both("1 day", "10 hours"));
        assert_eq!(card_parts(hours(3_514, 22)), both("146 days", "10 hours"));
    }

    #[test]
    fn a_figure_splits_into_its_number_and_its_unit() {
        assert_eq!(figure_parts("3,514 hours"), ("3,514", "hours"));
        assert_eq!(figure_parts("36 minutes"), ("36", "minutes"));
        assert_eq!(figure_parts("56,459"), ("56,459", ""));
        assert_eq!(figure_parts("3\u{a0}514 часов"), ("3\u{a0}514", "часов"));
        assert_eq!(figure_parts("1.458 Stunden"), ("1.458", "Stunden"));
        assert_eq!(figure_parts("3,514 時間"), ("3,514", "時間"));
        assert_eq!(
            figure_parts("hours: 3"),
            ("hours: 3", ""),
            "no leading number"
        );
    }

    #[test]
    fn time_listened_reads_in_minutes_then_hours_and_minutes() {
        rox_i18n::pin_thread_locale("en-CA");

        assert_eq!(fmt_listened(59_999), "0 minutes");
        assert_eq!(fmt_listened(45 * 60_000), "45 minutes");
        assert_eq!(fmt_listened(60 * 60_000), "1 hour");
        assert_eq!(
            fmt_listened((152 * 60 + 30) * 60_000),
            "152 hours, 30 minutes"
        );
    }

    #[test]
    fn a_range_compares_with_the_same_length_of_time_before_it() {
        let now = 1_765_000_000;

        assert_eq!(
            StatsRange::All.before(now),
            None,
            "all time has nothing before"
        );
        assert_eq!(
            StatsRange::Week.before(now),
            Some((now - 14 * DAY, now - 7 * DAY))
        );
        assert_eq!(
            StatsRange::Year.before(now),
            Some((now - 730 * DAY, now - 365 * DAY))
        );

        let span = StatsRange::Span {
            since: now - 10 * DAY,
            until: now - 3 * DAY,
        };
        assert_eq!(span.before(now), Some((now - 17 * DAY, now - 10 * DAY)));
        assert_eq!(span.before_words(), ("days", 7));
    }

    #[test]
    fn a_range_opens_the_timelines_page_that_holds_it() {
        let tz = FixedOffset::east_opt(0).unwrap();
        let at = |y: i32, m: u32, d: u32, h: u32| {
            tz.with_ymd_and_hms(y, m, d, h, 0, 0).unwrap().timestamp()
        };
        let now = at(2026, 8, 31, 12);
        let span = |since: i64, until: i64| StatsRange::Span { since, until };
        let to = |range: StatsRange| timelines_for(range, now, &tz);

        assert_eq!(to(StatsRange::All), Show::All);
        assert_eq!(to(StatsRange::Calendar(2019)), Show::Year(2019));
        assert_eq!(to(StatsRange::Year), Show::Year(2026));
        assert_eq!(to(StatsRange::Month), Show::Month(2026, 8));
        assert_eq!(to(StatsRange::Week), Show::Month(2026, 8));

        let day = NaiveDate::from_ymd_opt(2026, 3, 9).unwrap();
        assert_eq!(
            to(span(at(2026, 3, 9, 0), at(2026, 3, 10, 0))),
            Show::Day(day)
        );
        assert_eq!(
            to(span(at(2026, 3, 1, 0), at(2026, 4, 1, 0))),
            Show::Month(2026, 3)
        );
        assert_eq!(
            to(span(at(2026, 3, 20, 0), at(2026, 4, 5, 0))),
            Show::Year(2026)
        );
        assert_eq!(to(span(at(2025, 12, 20, 0), at(2026, 1, 5, 0))), Show::All);
    }

    #[test]
    fn a_timelines_page_is_measured_over_its_own_days() {
        let tz = FixedOffset::east_opt(0).unwrap();
        let at =
            |y: i32, m: u32, d: u32| tz.with_ymd_and_hms(y, m, d, 0, 0, 0).unwrap().timestamp();
        let span = |since: i64, until: i64| Some(StatsRange::Span { since, until });

        assert!(range_for(Show::All, &tz) == Some(StatsRange::All));
        assert!(range_for(Show::Year(2019), &tz) == Some(StatsRange::Calendar(2019)));
        assert!(range_for(Show::Month(2026, 12), &tz) == span(at(2026, 12, 1), at(2027, 1, 1)));
        assert!(range_for(Show::Month(2024, 2), &tz) == span(at(2024, 2, 1), at(2024, 3, 1)));
        assert!(range_for(Show::Month(2026, 13), &tz).is_none());

        let day = NaiveDate::from_ymd_opt(2026, 8, 31).unwrap();
        assert!(range_for(Show::Day(day), &tz) == span(at(2026, 8, 31), at(2026, 9, 1)));

        let monday = NaiveDate::from_ymd_opt(2026, 8, 31).unwrap();
        let week = range_for(Show::Week(monday), &tz).unwrap();
        assert!(Some(week) == span(at(2026, 8, 31), at(2026, 9, 7)));
        assert_eq!(timelines_for(week, 0, &tz), Show::Week(monday));

        // A month's page and the range it opens name each other.
        let month = range_for(Show::Month(2026, 8), &tz).unwrap();
        assert_eq!(
            timelines_for(month, at(2026, 12, 1), &tz),
            Show::Month(2026, 8)
        );
    }

    #[test]
    fn a_month_draws_a_bar_a_day() {
        let tz = FixedOffset::east_opt(0).unwrap();
        let at = |m: u32, d: u32| {
            tz.with_ymd_and_hms(2026, m, d, 0, 0, 0)
                .unwrap()
                .timestamp()
        };
        let august = StatsRange::Span {
            since: at(8, 1),
            until: at(9, 1),
        };

        let chart = august.chart(at(12, 1), None, Measure::Time, &tz);
        assert_eq!(chart.bucket, DAY);
        assert_eq!(chart.edges.len(), 32);
        assert_eq!((chart.edges[0], chart.edges[31]), (at(8, 1), at(9, 1)));

        // A month still running stops at today's bar.
        let running = august.chart(at(8, 10) + HOUR, None, Measure::Time, &tz);
        assert_eq!(running.edges.last(), Some(&at(8, 11)));
    }

    #[test]
    fn a_change_reads_in_whole_percent_and_needs_something_before() {
        assert_eq!(change_percent(775, 249), Some(211));
        assert_eq!(change_percent(3, 4), Some(-25));
        assert_eq!(change_percent(5, 5), Some(0));
        assert_eq!(change_percent(5, 0), None);
    }

    fn listened(track_id: i64, last_played: i64, path: &str) -> TrackPlays {
        TrackPlays {
            track_id,
            plays: 1,
            last_played,
            title: "t".into(),
            artist: "a".into(),
            album: "b".into(),
            album_artist: String::new(),
            year: 0,
            genre: String::new(),
            duration_ms: 0,
            codec: String::new(),
            bitrate_kbps: 0,
            sample_rate_hz: 0,
            bit_depth: 0,
            rating: 0,
            path: path.into(),
            live: false,
            source: "local".into(),
        }
    }

    #[test]
    fn a_track_menu_copies_and_plays_the_same_track_and_follows_it_through_a_reload() {
        let rows = vec![
            listened(1, 300, "http://radio.example/stream"),
            listened(2, 200, "/m/b.flac"),
        ];
        let copy = LocalCopy {
            track_id: 9,
            path: PathBuf::from("/m/a.flac"),
        };
        let files = vec![Some(copy), None];

        let target = MenuTarget::at(&rows, &files, 0).unwrap();
        assert_eq!(target.id, 9, "the local copy, never the station");
        assert_eq!(target.text.path, PathBuf::from("/m/a.flac"));

        let plain = MenuTarget::at(&rows, &files, 1).unwrap();
        assert_eq!((plain.id, plain.text.path), (2, PathBuf::from("/m/b.flac")));

        // A new listen lands on top while the menu is open.
        let reloaded = vec![
            listened(5, 400, "/m/e.flac"),
            rows[0].clone(),
            rows[1].clone(),
        ];
        assert_eq!(target.position(TrackList::Recent, &reloaded), Some(1));

        let again = vec![listened(1, 500, "/m/a.flac"), rows[1].clone()];
        assert_eq!(
            target.position(TrackList::Recent, &again),
            None,
            "a later listen of the same track is another row"
        );
        assert_eq!(target.position(TrackList::Top, &again), Some(0));
    }
}
