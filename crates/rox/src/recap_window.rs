//! The year in review: one calendar year of listening laid out as a single page in rox.music's
//! plate language. A headline with the year's time as its coloured phrase, a ridge field drawn
//! from that year's own hours, the calendar cards, and the top lists. The page keeps one width
//! whatever the window's, so it composes the same everywhere.
//!
//! It reads only. Playing from a row is the stats window's job.

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use chrono::Datelike;
use gpui::{
    AnyElement, App, AsyncWindowContext, Bounds, ClipboardItem, Div, FocusHandle, FontWeight,
    Global, Image, ImageFormat, KeyBinding, ObjectFit, PathBuilder, Pixels, Point, Rgba,
    ScrollHandle, SharedString, Size, Subscription, WeakEntity, Window, WindowHandle, actions,
    canvas, div, img, linear_color_stop, linear_gradient, point, prelude::*, px, relative, size,
    svg,
};
use gpui_component::Root;
use gpui_component::menu::{DropdownMenu, PopupMenuItem};
use gpui_component::scroll::Scrollbar;

use rox_core::settings::{LayoutSize, Settings};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_library::listens::{NamePlays, TrackPlays};
use rox_panel_api::library_read::LibraryRead;
use rox_panel_api::panel::{self, AppState, Tone};
use rox_panel_api::toast::{self, Toast};
use rox_panel_kit::motif;
use rox_panel_kit::plate;
use rox_panel_kit::ui as settings_ui;
use rox_services::catalog::LibraryEvent;
use rox_services::history::HistoryEvent;
use rox_services::recap::{self, Recap, RecapAsk, WEEK_HOURS};
use rox_services::thumbs::Thumb;

use crate::recap_image::{self, Plan};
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

/// The page's own width. The window scrolls it and centres it, never reflows it.
const PAGE_W: f32 = 760.;

const PAGE_PAD: f32 = 32.;

const TOP: usize = 10;

const SLEEVES: usize = 10;

const SLEEVE_COLS: usize = 5;

const LIST_ROWS: usize = 8;

const RIDGE_H: f32 = 280.;

const HEADLINE_SIZE: f32 = 40.;

const PHRASE_SIZE: f32 = 76.;

const CARD_VALUE_SIZE: f32 = 22.;

const MINI_BARS_H: f32 = 26.;

const ROW_ART: f32 = 32.;

struct OpenRecap(WindowHandle<Root>, WeakEntity<RecapWindow>);

impl Global for OpenRecap {}

/// Opens the year in review on `year`, or on the latest year when it's None, or raises the open
/// one and turns it to `year`.
pub fn open(state: AppState, year: Option<i32>, cx: &mut App) {
    if let Some(OpenRecap(handle, recap)) = cx.try_global::<OpenRecap>()
        && let Some(recap) = recap.upgrade()
    {
        let handle = *handle;
        let raised = handle.update(cx, |_, window, cx| {
            if let Some(year) = year {
                recap.update(cx, |this, cx| this.show(year, cx));
            }
            window.activate_window();
        });
        if raised.is_ok() {
            return;
        }
    }

    let min = settings_ui::MIN_SIZE;
    let (width, height) = Settings::load()
        .windows
        .recap
        .filter(|s| s.width >= f32::from(min.width) && s.height >= f32::from(min.height))
        .map(|s| (s.width, s.height))
        .unwrap_or(DEFAULT_SIZE);
    let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
    let made = std::rc::Rc::new(std::cell::RefCell::new(None));
    let handle = panel::open_child_window(
        cx,
        || rox_i18n::t!("recap-window-title"),
        bounds,
        Some(min),
        {
            let made = made.clone();
            move |window, cx| {
                let recap = cx.new(|cx| RecapWindow::new(state, year, window, cx));
                *made.borrow_mut() = Some(recap.downgrade());
                recap
            }
        },
    );

    if let Some(recap) = made.borrow_mut().take() {
        cx.set_global(OpenRecap(handle, recap));
    }
}

pub struct RecapWindow {
    state: AppState,
    /// Newest first.
    years: Vec<i32>,
    /// The year asked for. The latest year stands in until one is.
    year: Option<i32>,
    recap: Option<Arc<Recap>>,
    ridges: Arc<Vec<Vec<f32>>>,
    read: LibraryRead,
    focus: FocusHandle,
    scroll: ScrollHandle,
    /// The page's size as last laid out, which the image is planned from.
    page_size: Rc<Cell<Size<Pixels>>>,
    /// Where the page sits under the window while the image is being drawn. None the rest of
    /// the time.
    shot: Option<Point<Pixels>>,
    _history_changed: Subscription,
    _library_changed: Subscription,
    _thumbs_changed: Subscription,
    _portraits_changed: Subscription,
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
                s.windows.recap = Some(LayoutSize {
                    width: frame.size.width.into(),
                    height: frame.size.height.into(),
                });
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

        let mut this = RecapWindow {
            state,
            years: Vec::new(),
            year,
            recap: None,
            ridges: Arc::default(),
            read: LibraryRead::default(),
            focus,
            scroll: ScrollHandle::new(),
            page_size: Rc::default(),
            shot: None,
            _history_changed,
            _library_changed,
            _thumbs_changed,
            _portraits_changed,
        };
        this.refresh(cx);
        this
    }

    fn show(&mut self, year: i32, cx: &mut Context<Self>) {
        if self.year == Some(year) && self.recap.as_ref().is_some_and(|r| r.year == year) {
            return;
        }

        self.year = Some(year);
        self.scroll.set_offset(point(px(0.), px(0.)));
        self.refresh(cx);
    }

    /// Steps to the year before or after the one showing, in the order the years run.
    fn step(&mut self, older: bool, cx: &mut Context<Self>) {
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

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let want = self.year;
        let ask = RecapAsk {
            names: TOP,
            songs: 0,
            fold: rox_core::settings::fold_case(),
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
                Ok((years, recap))
            },
            |this, (years, recap), _| {
                this.ridges = Arc::new(
                    recap
                        .as_ref()
                        .map(|recap| ridge_lines(&recap.weeks))
                        .unwrap_or_default(),
                );
                this.years = years;
                this.recap = recap.map(Arc::new);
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

    fn toolbar(&self, cx: &mut Context<Self>) -> Div {
        let showing = self.recap.as_ref().map(|r| r.year);
        let label: SharedString = showing.map(|y| y.to_string()).unwrap_or_default().into();
        let years = self.years.clone();
        let weak = cx.entity().downgrade();

        let picker = settings_ui::select_field("recap-year", label, showing.is_none())
            .w(px(132.))
            .dropdown_menu(move |mut menu, _, _| {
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
            .child(settings_ui::small_button(
                rox_i18n::t!("recap-copy"),
                icons::COPY,
                !self.can_export(),
                cx.listener(|this, _, window, cx| this.export(Then::Copy, window, cx)),
            ))
            .child(settings_ui::small_button(
                rox_i18n::t!("recap-save"),
                icons::DOWNLOAD,
                !self.can_export(),
                cx.listener(|this, _, window, cx| this.export(Then::Save, window, cx)),
            ))
    }

    fn can_export(&self) -> bool {
        self.shot.is_none() && self.recap.is_some() && self.read.landed()
    }

    /// Draws the whole page into one image, then copies or saves it.
    fn export(&mut self, then: Then, window: &mut Window, cx: &mut Context<Self>) {
        let page = self.page_size.get();
        if !self.can_export() || page.height <= px(0.) {
            return;
        }

        let Some(year) = self.recap.as_ref().map(|r| r.year) else {
            return;
        };
        let plan = Plan::new(
            f32::from(page.width),
            f32::from(page.height),
            window.scale_factor(),
        );

        self.shot = Some(point(px(0.), px(0.)));
        window.set_scale_boost(plan.boost);
        cx.notify();

        cx.spawn_in(window, async move |this, cx| {
            let drawn = draw_page(&this, plan, cx).await;

            let restored = this.update_in(cx, |this, window, cx| {
                this.shot = None;
                window.set_scale_boost(1.0);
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
                Ok(png) => deliver(then, year, png, window, cx),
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

    fn page(&self, recap: &Recap, cx: &mut Context<Self>) -> Div {
        let time = round_time(recap.total);
        let headline = rox_i18n::t!(
            "recap-headline",
            year = recap.year.to_string(),
            time = time.clone()
        );
        let plays = rox_i18n::t!("stats-plays-count", count = recap.plays);

        let masthead = div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .child(plate::rule())
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_between()
                    .child(plate::mono_label().child(rox_i18n::t!("recap-open")))
                    .child(plate::mono_label().child(SharedString::from(recap.year.to_string()))),
            )
            .child(headline_block(&headline, &time).pt(tokens::SPACE_SM))
            .child(plate::mono_label().child(plays));

        let ridges = div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_XS)
            .child(ridge_field(self.ridges.clone(), recap.year))
            .child(plate::mono_label().child(rox_i18n::t!("recap-ridges")));

        let mut page = div()
            .w(px(PAGE_W))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(28.))
            .p(px(PAGE_PAD))
            .child(masthead)
            .child(ridges)
            .child(self.calendar_cards(recap))
            .child(self.discovery_cards(recap));

        if !recap.albums.is_empty() {
            page = page.child(self.sleeves(&recap.albums, cx));
        }

        let artists = self.name_list(
            rox_i18n::t_static("stats-section-top-artists"),
            &recap.artists,
            true,
            cx,
        );
        let tracks = self.track_list(&recap.tracks, cx);
        page = page.child(two_up(artists, tracks));

        let playlists = (!recap.playlists.is_empty()).then(|| {
            self.name_list(
                rox_i18n::t_static("stats-section-top-playlists"),
                &recap.playlists,
                false,
                cx,
            )
        });
        let stations = (!recap.stations.is_empty()).then(|| station_list(recap));
        let mut rest = playlists.into_iter().chain(stations);
        if let Some(first) = rest.next() {
            let second = rest.next().unwrap_or_else(|| div().into_any_element());
            page = page.child(two_up(first, second));
        }

        page
    }

    fn calendar_cards(&self, recap: &Recap) -> Div {
        let month = recap.busiest_month().map(|(ix, ms)| {
            card(
                rox_i18n::t!("recap-card-month"),
                rox_i18n::format::format_month(ix as u8 + 1),
                fmt_listened(ms),
            )
            .child(mini_bars(&recap.months, ix))
        });

        let weekday = recap.busiest_weekday().map(|(ix, ms)| {
            card(
                rox_i18n::t!("recap-card-weekday"),
                rox_i18n::format::format_weekday(ix as u8),
                fmt_listened(ms),
            )
            .child(mini_bars(&recap.weekdays, ix))
        });

        let hour = recap.busiest_hour().map(|(ix, ms)| {
            card(
                rox_i18n::t!("recap-card-hour"),
                rox_i18n::format::format_hour(ix as u8),
                fmt_listened(ms),
            )
            .child(mini_bars(&recap.hours, ix))
        });

        let day = recap.longest_day().map(|(date, ms)| {
            let ix = date.ordinal0() as usize;
            card(
                rox_i18n::t!("recap-card-day"),
                rox_i18n::format::format_date(date.year(), date.month() as u8, date.day() as u8),
                fmt_listened(ms),
            )
            .child(mini_bars(&weekly(&recap.days), ix / 7))
        });

        div()
            .flex()
            .flex_row()
            .gap(tokens::SPACE_SM)
            .children([month, weekday, hour, day].into_iter().flatten())
    }

    fn discovery_cards(&self, recap: &Recap) -> Div {
        let first = &recap.first;
        let newcomers = first
            .top_artists
            .iter()
            .take(3)
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>()
            .join(", ");

        let heard = card(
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

        div()
            .flex()
            .flex_row()
            .gap(tokens::SPACE_SM)
            .child(heard)
            .child(split)
    }

    fn sleeves(&self, albums: &[NamePlays], cx: &mut Context<Self>) -> Div {
        let gap = 14.;
        let side = (PAGE_W - 2. * PAGE_PAD - gap * (SLEEVE_COLS - 1) as f32) / SLEEVE_COLS as f32;

        let mut grid = div().flex().flex_col().gap(px(18.));
        for (lane, chunk) in albums[..sleeve_count(albums.len())]
            .chunks(SLEEVE_COLS)
            .enumerate()
        {
            let mut row = div().flex().flex_row().gap(px(gap));
            for (col, album) in chunk.iter().enumerate() {
                let ix = lane * SLEEVE_COLS + col;
                let art = self.cover(&album.art, cx);
                row = row.child(sleeve(ix, album, art, side));
            }
            grid = grid.child(row);
        }

        list_block(rox_i18n::t_static("stats-section-top-albums"), grid)
    }

    fn name_list(
        &self,
        label: &'static str,
        rows: &[NamePlays],
        portraits: bool,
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
            body = body.child(list_row(
                ix,
                small_art(art, portraits, &row.name),
                row.name.clone(),
                row.sub.clone(),
                row.plays,
            ));
        }

        list_block(label, body).into_any_element()
    }

    fn track_list(&self, rows: &[TrackPlays], cx: &mut Context<Self>) -> AnyElement {
        let mut body = div().flex().flex_col().gap(px(6.));
        for (ix, row) in rows.iter().take(LIST_ROWS).enumerate() {
            let art = self.cover(&row.path, cx);
            body = body.child(list_row(
                ix,
                small_art(art, false, &row.title),
                row.title.clone(),
                row.artist.clone(),
                row.plays,
            ));
        }

        list_block(rox_i18n::t_static("stats-section-top-tracks"), body).into_any_element()
    }
}

/// The headline with its phrase on a line of its own, larger and in the accent, as the site sets
/// its hero. A translation that doesn't carry the phrase draws as one plain heading.
fn headline_block(text: &str, phrase: &str) -> Div {
    let Some(at) = text.find(phrase).filter(|_| !phrase.is_empty()) else {
        return plate::heading(text.to_string(), None).text_size(px(HEADLINE_SIZE));
    };

    let lead = text[..at].trim();
    let tail = text[at + phrase.len()..].trim();
    let plain = |line: &str| {
        plate::display()
            .text_size(px(HEADLINE_SIZE))
            .text_color(palette::text_bright())
            .child(SharedString::from(line.to_string()))
    };

    div()
        .flex()
        .flex_col()
        .when(!lead.is_empty(), |d| d.child(plain(lead)))
        .child(plate::heading(phrase.to_string(), Some(phrase)).text_size(px(PHRASE_SIZE)))
        .when(!tail.is_empty(), |d| d.child(plain(tail)))
}

/// Time read at a glance: whole hours once there's an hour, minutes before that.
fn round_time(ms: u64) -> String {
    let minutes = ms / 60_000;

    if minutes < 60 {
        return rox_i18n::t!("span-minutes", count = minutes).to_string();
    }
    rox_i18n::t!("span-hours", count = minutes / 60).to_string()
}

/// Each week's line as heights from 0 to 1, one per hour from Monday midnight, on one scale for
/// the whole year. Smoothed across neighbouring hours, weeks running into each other, so a
/// listen reads as a rise rather than a step. The curve lifts quiet hours so a year with one
/// huge night still draws the rest.
/// As many sleeves as fill whole rows, so the grid never ends on a ragged one. A year with
/// fewer albums than a row shows them all.
fn sleeve_count(albums: usize) -> usize {
    let shown = albums.min(SLEEVES);
    match shown < SLEEVE_COLS {
        true => shown,
        false => shown - shown % SLEEVE_COLS,
    }
}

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

/// The year's weeks as stacked contour lines, January at the back and December in front. The
/// field climbs a little to the right, as the site's hero does, and each line's height on top of
/// that is the listening in its hour.
fn ridge_field(lines: Arc<Vec<Vec<f32>>>, year: i32) -> AnyElement {
    let inks: [Rgba; 3] = [
        palette::accent(),
        palette::text_bright(),
        palette::text_muted(),
    ];

    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, _, window, _| {
            let count = lines.len();
            if count == 0 {
                return;
            }

            let (left, top) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
            let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));

            // Laid out on a unit field first, then fitted to the box, so a quiet year fills it
            // as a loud one does.
            let (amp, climb) = (0.38, 0.14);
            let depth = 1. - amp - climb;
            let rows: Vec<Vec<(f32, f32)>> = lines
                .iter()
                .enumerate()
                .map(|(i, line)| {
                    let base = amp + climb + depth * i as f32 / (count - 1).max(1) as f32;
                    line.iter()
                        .enumerate()
                        .map(|(k, &rise)| {
                            let u = k as f32 / (WEEK_HOURS - 1) as f32;
                            (u, base - climb * u * u - rise * amp)
                        })
                        .collect()
                })
                .collect();

            let highest = rows.iter().flatten().map(|p| p.1).fold(f32::MAX, f32::min);
            let lowest = rows.iter().flatten().map(|p| p.1).fold(f32::MIN, f32::max);
            let span = (lowest - highest).max(f32::EPSILON);
            let ink_room = height - 2.;

            for (i, row) in rows.iter().enumerate() {
                let bits = mix_bits(year as u64 ^ ((i as u64) << 20));
                let pick = (bits & 0xff) as f32 / 255.;
                let ink = match pick {
                    p if p < 0.62 => inks[0],
                    p if p < 0.8 => inks[1],
                    _ => inks[2],
                };
                let alpha = 0.35 + 0.6 * ((bits >> 8) & 0xff) as f32 / 255.;

                let mut path = PathBuilder::stroke(px(1.));
                for (k, &(u, y)) in row.iter().enumerate() {
                    let at = point(
                        px(left + u * width),
                        px(top + 1. + (y - highest) / span * ink_room),
                    );
                    if k == 0 {
                        path.move_to(at);
                    } else {
                        path.line_to(at);
                    }
                }

                if let Ok(path) = path.build() {
                    window.paint_path(path, palette::alpha(ink, (alpha * 255.) as u8));
                }
            }
        },
    )
    .w_full()
    .h(px(RIDGE_H))
    .into_any_element()
}

/// The days of the year summed by week, for the longest day's bars.
fn weekly(days: &[u64]) -> Vec<u64> {
    days.chunks(7).map(|week| week.iter().sum()).collect()
}

fn card(label: SharedString, value: String, sub: String) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(4.))
        .p(tokens::SPACE_MD)
        .rounded(tokens::RADIUS)
        .bg(palette::alpha(palette::accent(), 0x10))
        .border_1()
        .border_color(palette::border())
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

/// One bar per amount, the picked one in the accent.
fn mini_bars(amounts: &[u64], picked: usize) -> Div {
    let peak = amounts.iter().copied().max().unwrap_or(0).max(1) as f32;

    div()
        .mt(tokens::SPACE_XS)
        .h(px(MINI_BARS_H))
        .flex()
        .flex_row()
        .items_end()
        .gap(px(1.))
        .children(amounts.iter().enumerate().map(|(ix, &ms)| {
            div()
                .flex_1()
                .min_w(px(1.))
                .h(relative((ms as f32 / peak).max(0.04)))
                .rounded_t(px(1.))
                .bg(if ix == picked {
                    palette::accent()
                } else {
                    palette::alpha(palette::text_muted(), 0x59)
                })
        }))
}

/// Measured time in the accent beside estimated time in its shade.
fn split_bar(measured: f32) -> Div {
    div()
        .mt(tokens::SPACE_XS)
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
                .w(relative(measured.clamp(0., 1.)))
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

fn two_up(left: AnyElement, right: AnyElement) -> Div {
    div()
        .flex()
        .flex_row()
        .gap(px(28.))
        .child(div().flex_1().min_w_0().child(left))
        .child(div().flex_1().min_w_0().child(right))
}

fn sleeve(ix: usize, album: &NamePlays, art: Option<Arc<Image>>, side: f32) -> Div {
    let face: AnyElement = match art {
        Some(image) => img(image)
            .size_full()
            .object_fit(ObjectFit::Cover)
            .into_any_element(),

        // No art: the album's own line drawing on its own colours, as a genre card draws.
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
    };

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
                .rounded(px(2.))
                .child(face)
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
                ),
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
        .child(plate::mono_label().child(SharedString::from(round_time(album.plays))))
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

fn list_row(ix: usize, art: Div, title: String, sub: String, ms: u64) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_SM)
        .child(
            plate::mono_label()
                .w(px(18.))
                .flex_none()
                .when(ix < 3, |d| d.text_color(palette::accent()))
                .child(plate::number(ix)),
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
        body = body.child(list_row(ix, art, row.name.clone(), String::new(), row.ms));
    }

    list_block(rox_i18n::t_static("stats-section-top-stations"), body).into_any_element()
}

impl Render for RecapWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let (Some(at), Some(recap)) = (self.shot, self.recap.clone()) {
            return self.shot_frame(at, &recap, cx);
        }

        let player = self.state.player.entity_id();
        palette::note_focus(player, window.is_window_active(), cx);
        let focus = self.focus.clone();

        panel::window_body(player, || {
            let body: AnyElement = match &self.recap {
                Some(recap) if self.read.landed() => {
                    let recap = Arc::clone(recap);
                    let measured = self.page_size.clone();
                    div()
                        .relative()
                        .flex_none()
                        .child(self.page(&recap, cx))
                        .child(
                            canvas(
                                move |bounds, _, _| measured.set(bounds.size),
                                |_, _, _, _| {},
                            )
                            .absolute()
                            .inset_0(),
                        )
                        .into_any_element()
                }

                _ => div()
                    .p(px(PAGE_PAD))
                    .text_color(palette::text_muted())
                    .child(if self.read.landed() {
                        rox_i18n::t!("recap-empty")
                    } else {
                        rox_i18n::t!("library-wait-loading")
                    })
                    .into_any_element(),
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
                .child(self.toolbar(cx))
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .relative()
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
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .child(Scrollbar::vertical(&self.scroll)),
                        ),
                )
                .into_any_element()
        })
        .into_any_element()
    }
}

impl RecapWindow {
    /// The page alone, filling the window from its top left corner and moved up and left by
    /// `at`, with nothing over it. The frame drawn from this is one tile of the image.
    fn shot_frame(&self, at: Point<Pixels>, recap: &Recap, cx: &mut Context<Self>) -> AnyElement {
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
                    .child(self.page(recap, cx)),
            )
            .into_any_element()
    }
}

/// Moves the page under the window tile by tile, reading each frame back into the image.
async fn draw_page(
    this: &WeakEntity<RecapWindow>,
    plan: Plan,
    cx: &mut AsyncWindowContext,
) -> Result<image::RgbaImage, String> {
    let view = this
        .update_in(cx, |_, window, _| window.viewport_size())
        .map_err(|e| e.to_string())?;
    let tiles = plan.tiles((f32::from(view.width), f32::from(view.height)));
    let (width, height) = plan.size();
    let mut image = image::RgbaImage::new(width, height);

    for tile in tiles {
        let asked = this
            .update_in(cx, |this, window, cx| {
                this.shot = Some(point(px(tile.0), px(tile.1)));
                cx.notify();
                window.request_frame_capture()
            })
            .map_err(|e| e.to_string())?;
        if !asked {
            return Err("this platform can't read a window back".into());
        }

        let frame = next_frame(this, cx).await?;
        recap_image::stitch(&mut image, &frame, plan.at(tile));
    }

    Ok(image)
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

fn deliver(then: Then, year: i32, png: Vec<u8>, window: &mut Window, cx: &mut App) {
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
            let name = recap_image::file_name(year);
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
}
