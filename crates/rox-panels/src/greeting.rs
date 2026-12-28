//! The greeting: a line that changes with the time of day on this computer's clock, and under
//! it an optional line of library totals. The hours each greeting starts at are the panel's own
//! settings. It reads no listens and draws nothing about the playing track.

use std::collections::HashSet;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, FontWeight, SharedString, Subscription,
    Task, WeakEntity, Window, div, prelude::*, px,
};
use gpui_component::menu::PopupMenu;
use rox_dock::{Panel, PanelEvent, TabPanel};
use rox_library::projection::Projection;
use serde::{Deserialize, Serialize};

use crate::assets::icons;
use crate::catalog::LibraryEvent;
use crate::design::{palette, tokens};
use crate::panel::{
    self, Align, AppState, PanelChrome, PanelSettings, Query, ScrubState, Section, toggle,
};
use crate::panel_settings;
use crate::settings::ui as settings_ui;

const TICK: Duration = Duration::from_secs(60);

const SIZE_MIN: f32 = 14.;
const SIZE_MAX: f32 = 72.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Period {
    Morning,
    Afternoon,
    Evening,
    Night,
}

impl Period {
    fn key(self) -> &'static str {
        match self {
            Period::Morning => "greeting-morning",
            Period::Afternoon => "greeting-afternoon",
            Period::Evening => "greeting-evening",
            Period::Night => "greeting-night",
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GreetingConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    pub show_totals: bool,
    pub align: Align,
    pub text_size: f32,
    pub morning_from: u8,
    pub afternoon_from: u8,
    pub evening_from: u8,
    pub night_from: u8,
}

impl Default for GreetingConfig {
    fn default() -> Self {
        GreetingConfig {
            chrome: PanelChrome::default(),
            show_totals: true,
            align: Align::Left,
            text_size: 28.,
            morning_from: 5,
            afternoon_from: 12,
            evening_from: 17,
            night_from: 22,
        }
    }
}

impl GreetingConfig {
    /// The period whose start the hour most recently passed, wrapping at midnight. Two periods
    /// set to start at the same hour leave the earlier of them out of the day.
    pub fn period_at(&self, hour: u8) -> Period {
        let starts = [
            (self.morning_from, Period::Morning),
            (self.afternoon_from, Period::Afternoon),
            (self.evening_from, Period::Evening),
            (self.night_from, Period::Night),
        ];
        let since = |start: u8| (u16::from(hour % 24) + 24 - u16::from(start % 24)) % 24;

        let mut best = (u16::MAX, Period::Night);
        for (start, period) in starts {
            let gap = since(start);
            if gap <= best.0 {
                best = (gap, period);
            }
        }
        best.1
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Totals {
    pub tracks: usize,
    pub albums: usize,
    pub artists: usize,
    pub total_ms: u64,
}

impl Totals {
    /// Counted the way the status panel counts the library: browsable rows only, an album by
    /// its album artist and title, an artist by album artist.
    pub fn of(projection: &Projection) -> Totals {
        let mut totals = Totals::default();
        let mut albums: HashSet<(u32, u32)> = HashSet::new();
        let mut artists: HashSet<u32> = HashSet::new();

        for ix in 0..projection.db_id.len() {
            let row = ix as u32;
            if projection.is_dead(row) || !projection.is_browsable(row) {
                continue;
            }
            totals.tracks += 1;
            totals.total_ms += u64::from(projection.duration_ms[ix]);
            albums.insert((projection.album_artist[ix], projection.album[ix]));
            artists.extend(projection.album_artists.held(&projection.album_artist[ix]));
        }

        totals.albums = albums.len();
        totals.artists = artists.len();
        totals
    }

    pub fn line(&self) -> String {
        rox_i18n::t!(
            "greeting-totals",
            tracks = rox_i18n::t!("status-count-tracks", count = self.tracks as u64).to_string(),
            albums = rox_i18n::t!("status-count-albums", count = self.albums as u64).to_string(),
            artists = rox_i18n::t!("status-count-artists", count = self.artists as u64).to_string(),
            time = total_time(self.total_ms),
        )
        .to_string()
    }
}

/// Whole hours from an hour up, rounded to the nearest; minutes below that.
fn total_time(ms: u64) -> String {
    const MINUTE: u64 = 60_000;
    const HOUR: u64 = 60 * MINUTE;

    if ms >= HOUR {
        rox_i18n::t!("span-hours", count = (ms + HOUR / 2) / HOUR).to_string()
    } else {
        rox_i18n::t!("span-minutes", count = ms / MINUTE).to_string()
    }
}

fn now_hour() -> u8 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    rox_core::fmt::local_hour(now)
}

pub struct GreetingPanel {
    state: AppState,
    config: GreetingConfig,
    hour: u8,
    totals: Option<Totals>,
    count: Option<Task<()>>,
    size_scrub: ScrubState,
    hour_scrubs: [ScrubState; 4],
    value_edit: panel::ValueEdit,
    focus: FocusHandle,
    tab_panel: Option<WeakEntity<TabPanel>>,
    _library_changed: Subscription,
}

impl GreetingPanel {
    pub fn new(state: AppState, config: GreetingConfig, cx: &mut Context<Self>) -> Self {
        let _library_changed = cx.subscribe(
            &state.library,
            |this: &mut Self, _, event: &LibraryEvent, cx| {
                if matches!(event, LibraryEvent::Updated) {
                    this.count_totals(cx);
                }
            },
        );

        cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                let ticked = view.update(cx, |this, cx| {
                    let hour = now_hour();
                    if hour != this.hour {
                        this.hour = hour;
                        cx.notify();
                    }
                });
                if ticked.is_err() {
                    break;
                }
            }
        })
        .detach();

        let mut this = GreetingPanel {
            state,
            config,
            hour: now_hour(),
            totals: None,
            count: None,
            size_scrub: ScrubState::default(),
            hour_scrubs: Default::default(),
            value_edit: panel::ValueEdit::default(),
            focus: cx.focus_handle().tab_stop(true),
            tab_panel: None,
            _library_changed,
        };
        this.count_totals(cx);
        this
    }

    /// A pass over the whole projection, so it runs off the UI thread.
    fn count_totals(&mut self, cx: &mut Context<Self>) {
        let Some(projection) = self.state.library.read(cx).projection().cloned() else {
            return;
        };

        self.count = Some(cx.spawn(async move |this, cx| {
            let totals = cx
                .background_executor()
                .spawn(async move { Totals::of(&projection) })
                .await;
            this.update(cx, |this, cx| {
                if this.totals != Some(totals) {
                    this.totals = Some(totals);
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    fn hour_row(
        &self,
        slot: usize,
        value: u8,
        set: fn(&mut GreetingConfig, u8),
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        settings_ui::scalar(
            &self.hour_scrubs[slot],
            &self.value_edit,
            f32::from(value),
            settings_ui::span(0., 23., ":00").hard(),
            move |this: &mut Self, value, cx| {
                set(&mut this.config, value.round().clamp(0., 23.) as u8);
                cx.notify();
            },
            cx,
        )
    }
}

impl PanelSettings for GreetingPanel {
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

    fn behavior_section(
        &mut self,
        q: &Query,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Section> {
        let text = Section::new(
            q,
            icons::A_LARGE_SMALL,
            rox_i18n::t!("greeting-text-section"),
            None,
            |rows| {
                let rows = rows
                    .keyed(
                        "greeting-show-totals",
                        &["totals", "tracks", "albums", "artists", "time", "library"],
                        toggle(
                            self.config.show_totals,
                            |this: &mut Self, on, cx| {
                                this.config.show_totals = on;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                    .keyed(
                        "greeting-text-size",
                        &["font size", "scale"],
                        settings_ui::scalar(
                            &self.size_scrub,
                            &self.value_edit,
                            self.config.text_size,
                            settings_ui::span(SIZE_MIN, SIZE_MAX, "px"),
                            |this: &mut Self, value, cx| {
                                this.config.text_size = value;
                                cx.notify();
                            },
                            cx,
                        ),
                    );
                panel::align_rows(
                    rows,
                    self.config.align,
                    |this: &mut Self, align, cx| {
                        this.config.align = align;
                        cx.notify();
                    },
                    cx,
                )
            },
        );

        let hours = Section::new(
            q,
            icons::CLOCK,
            rox_i18n::t!("greeting-hours-section"),
            None,
            |rows| {
                rows.keyed(
                    "greeting-morning-from",
                    &["hour", "morning", "clock"],
                    self.hour_row(0, self.config.morning_from, |c, h| c.morning_from = h, cx),
                )
                .keyed(
                    "greeting-afternoon-from",
                    &["hour", "afternoon", "clock"],
                    self.hour_row(
                        1,
                        self.config.afternoon_from,
                        |c, h| c.afternoon_from = h,
                        cx,
                    ),
                )
                .keyed(
                    "greeting-evening-from",
                    &["hour", "evening", "clock"],
                    self.hour_row(2, self.config.evening_from, |c, h| c.evening_from = h, cx),
                )
                .keyed(
                    "greeting-night-from",
                    &["hour", "night", "clock"],
                    self.hour_row(3, self.config.night_from, |c, h| c.night_from = h, cx),
                )
            },
        );

        vec![text, hours]
    }
}

impl EventEmitter<PanelEvent> for GreetingPanel {}

impl Focusable for GreetingPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for GreetingPanel {
    fn panel_name(&self) -> &'static str {
        "greeting"
    }

    rox_panel_api::opens_settings!();

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        panel::title_text(
            self.config.chrome.title.as_deref(),
            rox_i18n::t!("greeting-title"),
        )
    }

    rox_panel_api::chrome_panel!();

    fn min_size(&self, _cx: &App) -> gpui::Size<gpui::Pixels> {
        let mut height = self.config.text_size * 1.4 + 16.;
        if self.config.show_totals {
            height += 20.;
        }
        crate::panel::chrome_min_size(
            &self.config.chrome,
            gpui::size(rox_dock::resizable::PANEL_MIN_SIZE, px(height)),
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
                GreetingPanel::new(state, config, cx)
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

impl Render for GreetingPanel {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = self.config.chrome.clone();
        let align = self.config.align;
        let size = self.config.text_size.clamp(SIZE_MIN, SIZE_MAX);
        let greeting = rox_i18n::t!(self.config.period_at(self.hour).key());
        let totals = self
            .config
            .show_totals
            .then_some(self.totals)
            .flatten()
            .map(|totals| SharedString::from(totals.line()));
        let focus = self.focus.clone();

        panel::themed(&chrome, move || {
            let column = div()
                .size_full()
                .flex()
                .flex_col()
                .justify_center()
                .gap(tokens::SPACE_XS)
                .px(tokens::SPACE_MD)
                .overflow_hidden();

            div()
                .size_full()
                .bg(palette::bg_root())
                .track_focus(&focus)
                .child(
                    panel::items(column, align)
                        .child(
                            div()
                                .max_w_full()
                                .truncate()
                                .text_size(px(size))
                                .line_height(px(size * 1.25))
                                .font_weight(FontWeight::BOLD)
                                .text_color(palette::text_bright())
                                .child(greeting),
                        )
                        .when_some(totals, |d, line| {
                            d.child(
                                div()
                                    .max_w_full()
                                    .truncate()
                                    .text_sm()
                                    .text_color(palette::text_muted())
                                    .child(line),
                            )
                        }),
                )
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use rox_library::{TrackRow, store};

    use super::*;

    #[test]
    fn each_hour_takes_the_period_it_falls_in() {
        let config = GreetingConfig::default();

        assert_eq!(config.period_at(4), Period::Night);
        assert_eq!(config.period_at(5), Period::Morning);
        assert_eq!(config.period_at(11), Period::Morning);
        assert_eq!(config.period_at(12), Period::Afternoon);
        assert_eq!(config.period_at(16), Period::Afternoon);
        assert_eq!(config.period_at(17), Period::Evening);
        assert_eq!(config.period_at(21), Period::Evening);
        assert_eq!(config.period_at(22), Period::Night);
        assert_eq!(config.period_at(23), Period::Night);
        assert_eq!(config.period_at(0), Period::Night);
    }

    #[test]
    fn moved_boundaries_move_the_greeting() {
        let config = GreetingConfig {
            morning_from: 7,
            afternoon_from: 13,
            evening_from: 18,
            night_from: 0,
            ..GreetingConfig::default()
        };

        assert_eq!(config.period_at(6), Period::Night);
        assert_eq!(config.period_at(7), Period::Morning);
        assert_eq!(config.period_at(12), Period::Morning);
        assert_eq!(config.period_at(13), Period::Afternoon);
        assert_eq!(config.period_at(17), Period::Afternoon);
        assert_eq!(config.period_at(18), Period::Evening);
        assert_eq!(config.period_at(23), Period::Evening);
        assert_eq!(config.period_at(0), Period::Night);
    }

    #[test]
    fn a_period_out_of_order_still_wraps_the_clock() {
        // Night set before morning on the dial: the evening runs on past midnight.
        let config = GreetingConfig {
            morning_from: 9,
            afternoon_from: 12,
            evening_from: 18,
            night_from: 3,
            ..GreetingConfig::default()
        };

        assert_eq!(config.period_at(23), Period::Evening);
        assert_eq!(config.period_at(2), Period::Evening);
        assert_eq!(config.period_at(3), Period::Night);
        assert_eq!(config.period_at(8), Period::Night);
        assert_eq!(config.period_at(9), Period::Morning);
    }

    #[test]
    fn two_periods_on_one_hour_drop_the_earlier() {
        let config = GreetingConfig {
            afternoon_from: 17,
            ..GreetingConfig::default()
        };

        assert_eq!(config.period_at(12), Period::Morning);
        assert_eq!(config.period_at(17), Period::Evening);
        assert!((0..24).all(|hour| config.period_at(hour) != Period::Afternoon));
    }

    #[test]
    fn an_hour_past_the_dial_wraps() {
        let config = GreetingConfig {
            morning_from: 29,
            ..GreetingConfig::default()
        };

        assert_eq!(config.period_at(5), Period::Morning);
        assert_eq!(config.period_at(29), Period::Morning);
    }

    #[test]
    fn the_hour_boundaries_round_trip() {
        let config = GreetingConfig {
            morning_from: 6,
            night_from: 23,
            show_totals: false,
            align: Align::Center,
            text_size: 40.,
            ..GreetingConfig::default()
        };
        let value = serde_json::to_value(&config).unwrap();
        let back: GreetingConfig = serde_json::from_value(value.clone()).unwrap();

        assert_eq!(serde_json::to_value(&back).unwrap(), value);
        assert_eq!(back.morning_from, 6);
        assert_eq!(back.night_from, 23);
        assert!(back.align == Align::Center);
        assert!(!back.show_totals);
    }

    fn track(path: &str, album_artist: &str, album: &str, duration_ms: u32) -> TrackRow {
        TrackRow {
            remote_url: String::new(),
            remote_live: false,
            title_sort: String::new(),
            artist_sort: String::new(),
            album_artist_sort: String::new(),
            album_sort: String::new(),
            sub: 0,
            cue: None,
            path: path.into(),
            title: path.into(),
            artist: album_artist.into(),
            album_artist: album_artist.into(),
            album: album.into(),
            genre: String::new(),
            comment: String::new(),
            composer: String::new(),
            recording_id: String::new(),
            isrc: String::new(),
            month: 0,
            day: 0,
            year: 2000,
            disc_no: 1,
            track_no: 1,
            duration_ms,
            codec: "flac".into(),
            bitrate_kbps: 900,
            sample_rate_hz: 44100,
            bit_depth: 16,
            rating: 0,
            replay_gain: Default::default(),
            bpm: None,
            size: 0,
            mtime: 0,
            ..Default::default()
        }
    }

    fn projection(rows: &[TrackRow]) -> Arc<Projection> {
        let mut conn = rox_library::rusqlite::Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(&mut conn, rows).unwrap();
        Arc::new(Projection::load_serial(&conn, false).unwrap())
    }

    #[test]
    fn totals_count_albums_by_their_artist() {
        let minutes = |m: u32| m * 60_000;
        let p = projection(&[
            track("/a/1.flac", "Satie", "Gymnopédies", minutes(30)),
            track("/a/2.flac", "Satie", "Gymnopédies", minutes(30)),
            track("/b/1.flac", "Satie", "Nocturnes", minutes(45)),
            track("/c/1.flac", "Debussy", "Nocturnes", minutes(15)),
        ]);

        assert_eq!(
            Totals::of(&p),
            Totals {
                tracks: 4,
                albums: 3,
                artists: 2,
                total_ms: u64::from(minutes(120)),
            }
        );
    }

    #[test]
    fn the_totals_line_reads_in_whole_hours() {
        rox_i18n::pin_thread_locale("en-CA");

        let totals = Totals {
            tracks: 1859,
            albums: 122,
            artists: 1,
            total_ms: 111 * 3_600_000 + 29 * 60_000,
        };
        assert_eq!(
            totals.line(),
            "1,859 tracks, 122 albums, 1 artist, 111 hours"
        );

        let short = Totals {
            tracks: 1,
            albums: 1,
            artists: 1,
            total_ms: 4 * 60_000 + 59_000,
        };
        assert_eq!(short.line(), "1 track, 1 album, 1 artist, 4 minutes");

        let rounded = Totals {
            total_ms: 90 * 60_000,
            ..short
        };
        assert!(rounded.line().ends_with("2 hours"), "{}", rounded.line());
    }
}
