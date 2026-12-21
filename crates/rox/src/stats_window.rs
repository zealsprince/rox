use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, TimeZone};
use gpui::{
    AnyElement, App, Bounds, Context, Div, Entity, FocusHandle, FontWeight, Global, Image,
    MouseButton, ObjectFit, ScrollHandle, SharedString, Stateful, Subscription, WeakEntity, Window,
    WindowHandle, div, img, linear_color_stop, linear_gradient, prelude::*, px, relative, size,
    svg,
};
use gpui_component::Root;
use gpui_component::menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem};
use gpui_component::scroll::Scrollbar;
use gpui_component::tooltip::Tooltip;

use rox_core::QUEUE_CAP;
use rox_core::fmt::{fmt_ago, fmt_date};
use rox_library::listen_time::{self, StationTime};
use rox_library::listens::{self, NamePlays, Rollup, TrackPlays};
use rox_panel_kit::motif;
use rox_playback::engine::shuffle_slice;

use rox_core::settings::{Settings, StatsWindowState};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_api::charts;
use rox_panel_api::library_read::LibraryRead;
use rox_panel_api::panel::{self, AppState};
use rox_panel_kit::ui::{self as settings_ui, SECTION_GAP, dialog_button, section};
use rox_services::backdrop::WindowBackdrop;
use rox_services::catalog::{
    Library, LibraryEvent, ListenAsk, ListenStats, LocalCopy, Measure, listen_stats,
};
use rox_services::history::HistoryEvent;
use rox_services::recap;
use rox_services::thumbs::Thumb;
use rox_services::{library_io, listen_export};
use rox_services::{plugins, unknown_resolver};

const TOP_NAMES: usize = 10;
const TOP_GENRES: usize = 9;
const RECENT_ROWS: usize = 15;
const STATION_SONGS: usize = 5;

const GENRE_COLS: usize = 3;
const GENRE_CARD_H: f32 = 76.;

const ART: f32 = 40.;
const ROW_ART: f32 = 28.;

const CHART_H: f32 = 96.;

const DAY: i64 = 86400;
const HOUR: i64 = 3600;

const ROW_GROUP: &str = "stats-row";

const CARD_GROUP: &str = "stats-card";

const PLAY_SLOT_W: f32 = 28.;

#[derive(Clone, Copy, Default, PartialEq)]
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

    fn from_key(key: &str) -> StatsRange {
        if let Some(year) = key
            .strip_prefix(CALENDAR_KEY)
            .and_then(|year| year.parse().ok())
        {
            return StatsRange::Calendar(year);
        }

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

#[derive(Clone, Copy, PartialEq)]
enum ArtShape {
    Circle,
    Square,
}

#[derive(Clone, Copy, PartialEq)]
enum TrackList {
    Top,
    Recent,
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

/// Opens the year in review on the calendar year an open stats window shows, or the latest one.
pub(crate) fn open_recap(state: AppState, cx: &mut App) {
    let year = match showing(cx).map(|(_, stats)| stats.read(cx).range) {
        Some(StatsRange::Calendar(year)) => Some(year),
        _ => None,
    };

    crate::recap_window::open(state, year, cx);
}

/// Asks where to save every listen in the stats window's range, then reads and writes it off the
/// UI thread. The format follows the name: `.json` writes JSON, anything else CSV. gpui's save
/// dialog takes no file types, so the suggested name carries the default.
pub(crate) fn export(state: AppState, cx: &mut App) {
    let range = shown_range(cx);
    export_range(state, range, cx);
}

fn export_range(state: AppState, range: StatsRange, cx: &mut App) {
    let now = unix_now();
    let span = export_span(range, now);
    let toast_on = showing(cx)
        .map(|(handle, _)| handle.into())
        .or_else(|| rox_panel_api::windows::front_workspace(cx).map(|(handle, _)| handle));

    let folder = dirs::document_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_default();
    let name = format!("{}.csv", export_stem(range));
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

#[derive(Default)]
struct StatsData {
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
}

struct StatsWindow {
    state: AppState,
    range: StatsRange,
    /// The local years with listening in them, newest first.
    years: Vec<i32>,
    measure: Measure,
    data: StatsData,
    listened_read: LibraryRead,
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
            data: StatsData::default(),
            listened_read: LibraryRead::default(),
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
        let range = self.range;
        let measure = self.measure;
        let fold = rox_core::settings::fold_case();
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
                };
                let years = recap::years(conn, &chrono::Local)?;
                Ok((chart, listen_stats(conn, &ask)?, years))
            },
            |this, (chart, stats, years), cx| {
                this.years = years;
                this.land(chart, stats, cx)
            },
        );
    }

    fn land(&mut self, chart: Chart, stats: ListenStats, cx: &mut Context<Self>) {
        let library = self.state.library.read(cx);
        let recent_files = local_files(library, &stats.recents);
        let top_files = local_files(library, &stats.top_tracks);

        self.data = StatsData {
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
            tracks: library.projection().map_or(0, |p| p.browse_len()),
            heap_bytes: library.projection().map_or(0, |p| p.heap_bytes()),
        };
        cx.notify();
    }

    fn set_range(&mut self, range: StatsRange, cx: &mut Context<Self>) {
        if self.range == range {
            return;
        }
        self.range = range;

        self.bar_hover.clear();
        // Written as picked, since a quit never runs the close hook.
        if let Some(key) = range.key() {
            Settings::update(move |s| {
                let state = s
                    .windows
                    .stats
                    .get_or_insert_with(StatsWindowState::default);
                state.range = key;
            });
        }
        self.refresh(cx);
    }

    fn set_measure(&mut self, measure: Measure, cx: &mut Context<Self>) {
        if self.measure == measure {
            return;
        }
        self.measure = measure;

        self.bar_hover.clear();
        let key = measure_key(measure);
        Settings::update(move |s| {
            let state = s
                .windows
                .stats
                .get_or_insert_with(StatsWindowState::default);
            state.measure = key.into();
        });
        self.refresh(cx);
    }

    /// A count as this window reads it: plays as a number, time as a person says it.
    fn amount(&self, n: u64) -> String {
        match self.measure {
            Measure::Plays => rox_i18n::format::format_int(n as i64),
            Measure::Time => fmt_listened(n),
        }
    }

    /// A row's count at the right edge. Time reads wider, and one width for every row keeps
    /// the share bars the same length.
    fn readout(&self, n: u64) -> Div {
        let width = match self.measure {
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

    /// The calendar years with listening, as the range group's last segment.
    fn year_picker(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let picked = match self.range {
            StatsRange::Calendar(year) => Some(year),
            _ => None,
        };
        let label: SharedString = match picked {
            Some(year) => year.to_string().into(),
            None => rox_i18n::t!("stats-range-calendar"),
        };
        let years = self.years.clone();
        let weak = cx.entity().downgrade();

        settings_ui::segment_select("stats-year", label, picked.is_some()).dropdown_menu(
            move |mut menu, _, _| {
                for &year in &years {
                    let weak = weak.clone();
                    menu = menu.item(
                        PopupMenuItem::new(year.to_string())
                            .checked(picked == Some(year))
                            .on_click(move |_, _, cx| {
                                weak.update(cx, |this, cx| {
                                    this.set_range(StatsRange::Calendar(year), cx)
                                })
                                .ok();
                            }),
                    );
                }

                menu
            },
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
        let ids = match by {
            Rollup::Artist | Rollup::Genre => {
                let mut ids = self
                    .state
                    .library
                    .read(cx)
                    .ids_for_rollup(by, name, usize::MAX);
                shuffle_slice(&mut ids);
                ids.truncate(QUEUE_CAP);
                ids
            }
            _ => self
                .state
                .library
                .read(cx)
                .ids_for_rollup(by, name, QUEUE_CAP),
        };
        let Ok(keys) = self.state.library.read(cx).keys_for(&ids) else {
            return;
        };
        if keys.is_empty() {
            return;
        }
        self.state
            .player
            .update(cx, |player, cx| player.play(keys, cx));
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

            if target.unknown {
                return panel::copy_texts_submenu(menu, window, cx, vec![target.text]);
            }

            let state = this.read(cx).state.clone();
            let weak = weak.clone();

            panel::track_actions_with(
                menu,
                state,
                vec![target.id],
                rox_i18n::t!("library-play"),
                panel::Extras {
                    copy: Some(vec![target.text.clone()]),
                    ..panel::Extras::default()
                },
                window,
                cx,
                move |_, cx| {
                    weak.update(cx, |this, cx| this.play_target(list, &target, cx))
                        .ok();
                },
            )
        })
    }

    /// Plays the row the menu opened on from where it sits in the list, or alone when a reload
    /// took it out.
    fn play_target(&mut self, list: TrackList, target: &MenuTarget, cx: &mut Context<Self>) {
        let (rows, _) = self.track_rows(list);
        if let Some(ix) = target.position(list, rows) {
            self.play_track(list, ix, cx);
            return;
        }

        let keys = self
            .state
            .library
            .read(cx)
            .queue_keys_for(&[target.id])
            .unwrap_or_default();
        if keys.is_empty() {
            return;
        }

        self.state
            .player
            .update(cx, |player, cx| player.play(keys, cx));
    }

    fn play_track(&mut self, list: TrackList, ix: usize, cx: &mut Context<Self>) {
        let (rows, files) = self.track_rows(list);

        if ix >= rows.len() {
            return;
        }

        // Never queue the station for a radio row: it would play what's on air now.
        let ids: Vec<i64> = rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let local = files.get(i).and_then(|local| local.as_ref());
                local.map_or(row.track_id, |local| local.track_id)
            })
            .collect();

        let resolved = {
            let library = self.state.library.read(cx);
            let resolve = |ids: &[i64]| library.queue_keys_for(ids).unwrap_or_default();
            let Some(key) = resolve(&ids[ix..=ix]).pop() else {
                return;
            };
            let mut keys = resolve(&ids[..ix]);
            let start = keys.len();
            keys.push(key);
            keys.extend(resolve(&ids[ix + 1..]));
            (keys, start)
        };
        let (keys, start) = resolved;

        let source = unknown_resolver::source_for(
            None,
            rox_core::settings::unknown_plugin().as_deref(),
            &plugins::searchable_sources(),
        );
        self.state.player.update(cx, |player, cx| {
            player.play_at(keys, start, cx);

            player.set_unknown_source(source);
        });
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

    fn listens_section(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let cards = [
            (
                rox_i18n::t_static("stats-range-week"),
                self.data.week,
                StatsRange::Week,
            ),
            (
                rox_i18n::t_static("stats-range-month"),
                self.data.month,
                StatsRange::Month,
            ),
            (
                rox_i18n::t_static("stats-range-year"),
                self.data.year,
                StatsRange::Year,
            ),
            (
                rox_i18n::t_static("stats-range-all"),
                self.data.total,
                StatsRange::All,
            ),
        ];
        let scoped = self.range.card();
        let held = (self.data.tracks > 0).then(|| {
            div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(rox_i18n::t!(
                    "stats-library-held",
                    tracks = rox_i18n::format::format_int(self.data.tracks as i64),
                    size = heap_size(self.data.heap_bytes),
                ))
                .into_any_element()
        });
        let title = match self.measure {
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
                    .map(|(i, (label, count, range))| {
                        let value = self.amount(count);
                        stat_card(i, label, value, range, Some(label) == scoped, cx)
                    }),
            ),
        )
    }

    fn chart_section(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let title = match self.measure {
            Measure::Plays => rox_i18n::t!("stats-section-listens-over-time"),
            Measure::Time => rox_i18n::t!("stats-section-time-over-time"),
        };
        if self.data.range_total == 0 {
            return section(title, None, empty_note(self.range));
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let start = self.range.chart_start();
        let end = self.range.chart_end(now);

        let pickable = !self.range.single_day();
        let picked = self.bar_hover.index().and_then(|ix| {
            let count = *self.data.bars.get(ix)?;
            let began = *self.data.chart.edges.get(ix)?;
            let ago = fmt_ago(now - began);
            let date = if self.data.chart.bucket < DAY {
                fmt_stamp(began)
            } else {
                fmt_date(began)
            };
            let line = match self.measure {
                Measure::Plays => rox_i18n::t!(
                    "stats-bucket-listens",
                    count = count,
                    ago = ago,
                    date = date
                ),
                Measure::Time => rox_i18n::t!(
                    "stats-bucket-time",
                    time = fmt_listened(count),
                    ago = ago,
                    date = date
                ),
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

    fn name_section(
        &self,
        label: &'static str,
        by: Rollup,
        rows: &[NamePlays],
        shape: ArtShape,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let mut body = div().flex().flex_col().gap(px(2.));
        if rows.is_empty() {
            body = body.child(empty_note(self.range));
        }

        let lead = rows.first().map_or(1, |row| row.plays).max(1);
        for (i, row) in rows.iter().enumerate() {
            let name = row.name.clone();

            let art = match shape {
                ArtShape::Circle => self
                    .portrait(&row.name, cx)
                    .or_else(|| self.cover(&row.art, cx)),
                ArtShape::Square => self.cover(&row.art, cx),
            };
            body = body.child(ranked_row(
                i,
                art_frame(art, shape, &row.name, px(ART)),
                div().truncate().child(SharedString::from(row.name.clone())),
                row.sub.clone(),
                row.plays as f32 / lead as f32,
                play_button(
                    (label, i),
                    rox_i18n::t_static("stats-play-these-tracks"),
                    move |this, cx| this.play_name(by, &name, cx),
                    cx,
                ),
                self.readout(row.plays),
            ));
        }
        section(label, None, body)
    }

    fn track_section(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let rows = &self.data.top_tracks;
        let mut body = div().flex().flex_col().gap(px(2.));

        // Time ranks a song heard once, so only plays can come up empty on repeats alone.
        if rows.is_empty() && !self.data.recents.is_empty() && self.measure == Measure::Plays {
            body = body.child(
                div()
                    .py(tokens::SPACE_XS)
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("stats-empty-repeats")),
            );
        } else if rows.is_empty() {
            body = body.child(empty_note(self.range));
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
                    self.readout(row.plays),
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
        section(rox_i18n::t!("stats-section-top-tracks"), None, body)
    }

    fn genre_section(&self, rows: &[NamePlays], cx: &mut Context<Self>) -> Stateful<Div> {
        if rows.is_empty() {
            return section(
                rox_i18n::t!("stats-section-top-genres"),
                None,
                empty_note(self.range),
            );
        }
        let mut grid = div().flex().flex_col().gap(tokens::SPACE_SM);
        for (lane, chunk) in rows.chunks(GENRE_COLS).enumerate() {
            let mut cards = div().flex().flex_row().gap(tokens::SPACE_SM);
            for (col, row) in chunk.iter().enumerate() {
                cards = cards.child(self.genre_card(lane * GENRE_COLS + col, row, cx));
            }
            for _ in chunk.len()..GENRE_COLS {
                cards = cards.child(div().flex_1().min_w_0());
            }
            grid = grid.child(cards);
        }
        section(rox_i18n::t!("stats-section-top-genres"), None, grid)
    }

    fn genre_card(&self, ix: usize, row: &NamePlays, cx: &mut Context<Self>) -> AnyElement {
        let (color, partner) = palette::genre_color_pair(&row.name);
        let seed = palette::genre_seed(&row.name);
        let ink = palette::text_on(color);
        let name = row.name.clone();
        let played = name.clone();
        div()
            .id(("genre", ix))
            .group(CARD_GROUP)
            .flex_1()
            .min_w_0()
            .h(px(GENRE_CARD_H))
            .relative()
            .overflow_hidden()
            .rounded(tokens::RADIUS)
            .cursor_pointer()
            .bg(linear_gradient(
                ((seed >> 45) % 360) as f32,
                linear_color_stop(color, 0.0),
                linear_color_stop(partner, 1.0),
            ))
            .child(motif(seed, ink))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .p(tokens::SPACE_SM)
                    .flex()
                    .flex_col()
                    .justify_end()
                    .gap(px(2.))
                    .overflow_hidden()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(ink)
                            .child(SharedString::from(name)),
                    )
                    .child(div().text_xs().text_color(palette::alpha(ink, 0xb0)).child(
                        SharedString::from(match self.measure {
                            Measure::Plays => plays_label(row.plays),
                            Measure::Time => fmt_listened(row.plays),
                        }),
                    )),
            )
            .child(
                div()
                    .absolute()
                    .top(tokens::SPACE_SM)
                    .left(tokens::SPACE_SM)
                    .text_xs()
                    .text_color(palette::alpha(ink, 0x8c))
                    .child(SharedString::from((ix + 1).to_string())),
            )
            .child(
                div()
                    .absolute()
                    .top(tokens::SPACE_SM)
                    .right(tokens::SPACE_SM)
                    .opacity(0.)
                    .group_hover(CARD_GROUP, |s| s.opacity(1.))
                    .child(svg().path(icons::PLAY).size(px(14.)).text_color(ink)),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.play_name(Rollup::Genre, &played, cx);
            }))
            .into_any_element()
    }

    fn playlist_section(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let rows = &self.data.playlists;
        let mut body = div().flex().flex_col().gap(px(2.));
        if rows.is_empty() {
            body = body.child(empty_note(self.range));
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
            body = body.child(empty_note(self.range));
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
        let mut body = div().flex().flex_col().gap(px(2.));
        if self.data.recents.is_empty() {
            body = body.child(empty_note(self.range));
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
                            .child(SharedString::from(fmt_ago(now - row.last_played))),
                    ),
            );
        }
        let body = self.track_menu(TrackList::Recent, body, cx);
        section(rox_i18n::t!("stats-section-recent-listens"), None, body)
    }
}

fn heap_size(bytes: usize) -> String {
    let mb = bytes as f64 / 1_000_000.;
    if mb < 1000. {
        rox_i18n::format::format_unit(mb, 1, "MB")
    } else {
        rox_i18n::format::format_unit(mb / 1000., 1, "GB")
    }
}

/// Time listened as a person says it: minutes under an hour, hours and minutes past one. The
/// words are `fmt_span`'s, which would go on to days and weeks.
pub(crate) fn fmt_listened(ms: u64) -> String {
    let minutes = ms / 60_000;
    let (hours, rest) = (minutes / 60, minutes % 60);
    let unit = |key: &str, count: u64| rox_i18n::t!(key, count = count).to_string();

    if hours == 0 {
        return unit("span-minutes", minutes);
    }
    if rest == 0 {
        return unit("span-hours", hours);
    }

    rox_i18n::t!(
        "span-pair",
        first = unit("span-hours", hours),
        second = unit("span-minutes", rest)
    )
    .to_string()
}

fn fmt_stamp(unix: i64) -> String {
    use chrono::{Datelike, Local, Timelike};
    let Some(local) = Local.timestamp_opt(unix, 0).single() else {
        return String::new();
    };
    rox_i18n::format::format_datetime(
        local.year(),
        local.month() as u8,
        local.day() as u8,
        local.hour() as u8,
        local.minute() as u8,
    )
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

fn stat_card(
    ix: usize,
    label: &'static str,
    value: String,
    range: StatsRange,
    scoped: bool,
    cx: &mut Context<StatsWindow>,
) -> Stateful<Div> {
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
            div()
                .text_xl()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette::text_bright())
                .child(SharedString::from(value)),
        )
        .child(
            div()
                .truncate()
                .text_xs()
                .text_color(palette::text_muted())
                .child(label),
        )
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

fn local_files(library: &Library, rows: &[TrackPlays]) -> Vec<Option<LocalCopy>> {
    let names: Vec<(&str, &str)> = rows
        .iter()
        .map(|row| match row.live {
            true => (row.artist.as_str(), row.title.as_str()),
            false => ("", ""),
        })
        .collect();
    library.local_copies(&names)
}

fn track_title(row: &TrackPlays) -> Div {
    div()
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
        )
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

/// The row a track menu opened on, taken whole so a reload under the open menu can't move it.
#[derive(Clone)]
struct MenuTarget {
    /// The song as its listen recorded it, with the path of the copy the menu acts on.
    text: panel::CopyText,
    /// The id the menu's actions run on: the local copy's when there is one, as play_track
    /// queues, so a radio row never runs on the station.
    id: i64,
    track_id: i64,
    last_played: i64,
    unknown: bool,
}

impl MenuTarget {
    fn at(rows: &[TrackPlays], files: &[Option<LocalCopy>], ix: usize) -> Option<MenuTarget> {
        let row = rows.get(ix)?;
        let local = files.get(ix).and_then(|local| local.as_ref());

        let mut text = panel::CopyText::from_listen(row);
        if let Some(local) = local {
            text.path = local.path.clone();
        }

        Some(MenuTarget {
            text,
            id: local.map_or(row.track_id, |local| local.track_id),
            track_id: row.track_id,
            last_played: row.last_played,
            unknown: is_unknown(row),
        })
    }

    /// Where the row sits in `rows` as they are now. A recent listen is the track at its time;
    /// a top track is the track.
    fn position(&self, list: TrackList, rows: &[TrackPlays]) -> Option<usize> {
        rows.iter().position(|row| {
            row.track_id == self.track_id
                && (list == TrackList::Top || row.last_played == self.last_played)
        })
    }
}

fn is_unknown(row: &TrackPlays) -> bool {
    row.source == rox_library::unknown::SOURCE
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

/// Opens the year in review on the calendar year the window shows, or the latest one.
fn recap_button(inert: bool, cx: &mut Context<StatsWindow>) -> Stateful<Div> {
    bar_button(
        "stats-open-recap",
        icons::HISTORY,
        rox_i18n::t!("recap-open"),
        inert,
        cx.listener(|this: &mut StatsWindow, _, _, cx| {
            let year = match this.range {
                StatsRange::Calendar(year) => Some(year),
                _ => None,
            };
            crate::recap_window::open(this.state.clone(), year, cx);
        }),
    )
}

fn export_button(inert: bool, cx: &mut Context<StatsWindow>) -> Stateful<Div> {
    bar_button(
        "stats-export",
        icons::DOWNLOAD,
        rox_i18n::t!("stats-export"),
        inert,
        cx.listener(|this: &mut StatsWindow, _, _, cx| {
            export_range(this.state.clone(), this.range, cx)
        }),
    )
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

/// An icon button at the end of the range bar, as tall as the bar's controls.
fn bar_button(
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
            let mut options = vec![
                (rox_i18n::t!("stats-range-all"), StatsRange::All),
                (rox_i18n::t!("stats-range-year"), StatsRange::Year),
                (rox_i18n::t!("stats-range-month"), StatsRange::Month),
                (rox_i18n::t!("stats-range-week"), StatsRange::Week),
            ];
            if let Some(label) = self.range.label() {
                options.push((label, self.range));
            }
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
                .child(
                    panel::setting_row(
                        rox_i18n::t!("stats-range-label"),
                        None,
                        panel::choices_shared_then(
                            &options,
                            self.range,
                            |this: &mut Self, range, cx| this.set_range(range, cx),
                            self.year_picker(cx),
                            cx,
                        ),
                    )
                    .flex_1()
                    .min_w_0(),
                )
                .child(bar_buttons([
                    recap_button(self.years.is_empty(), cx),
                    export_button(self.data.total == 0, cx),
                    clear_button(self.data.total == 0, cx),
                ]));
            let page = div().flex().flex_col().gap(SECTION_GAP);
            let page = if !self.listened_read.landed() {
                page.child(
                    div()
                        .text_color(palette::text_muted())
                        .child(rox_i18n::t!("library-wait-loading")),
                )
            } else {
                page.child(self.listens_section(cx))
                    .child(self.chart_section(cx))
                    .child(self.name_section(
                        rox_i18n::t_static("stats-section-top-artists"),
                        Rollup::Artist,
                        &self.data.artists,
                        ArtShape::Circle,
                        cx,
                    ))
                    .child(self.name_section(
                        rox_i18n::t_static("stats-section-top-albums"),
                        Rollup::Album,
                        &self.data.albums,
                        ArtShape::Square,
                        cx,
                    ))
                    .child(self.track_section(cx))
                    .when(self.measure == Measure::Time, |page| {
                        page.child(self.playlist_section(cx))
                            .child(self.station_section(cx))
                    })
                    .child(self.genre_section(&self.data.genres, cx))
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
                                ),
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

    use chrono::{Days, FixedOffset, Timelike};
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
