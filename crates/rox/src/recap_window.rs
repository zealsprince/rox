//! The year in review: one calendar year of listening laid out as a single page in rox.music's
//! plate language. A headline with the year's time as its coloured phrase, a ridge field drawn
//! from that year's own hours, the calendar cards, and the top lists. The page reflows to the
//! window up to its design width and centres past it. The image is always drawn at the design
//! width, so it composes the same whatever the window's size.
//!
//! It reads only. Playing from a row is the stats window's job.

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{Datelike, NaiveDate};
use gpui::{
    AnyElement, App, AsyncWindowContext, Bounds, ClipboardItem, Corners, Div, FocusHandle,
    FontWeight, Global, Image, ImageFormat, KeyBinding, MouseMoveEvent, ObjectFit, PathBuilder,
    Pixels, Point, Rgba, ScrollHandle, SharedString, Size, Subscription, Task, WeakEntity, Window,
    WindowHandle, actions, canvas, div, fill, img, linear_color_stop, linear_gradient, point,
    prelude::*, px, size, svg,
};
use gpui_component::Root;
use gpui_component::menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem};
use gpui_component::scroll::Scrollbar;

use rox_core::QUEUE_CAP;
use rox_core::settings::{LayoutSize, Settings};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_library::listens::{NamePlays, Rollup, TrackPlays};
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

use crate::listen_play::{self, MenuTarget, TrackList};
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
    /// The read of a clicked week's listens. A newer click replaces it.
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
        if self.year == Some(year) && self.recap.as_ref().is_some_and(|r| r.year == year) {
            return;
        }

        self.year = Some(year);
        self.scroll.set_offset(point(px(0.), px(0.)));
        self.ridge_hover = None;
        self.ask(cx);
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

        wait_shows(self.asked.map(|since| since.elapsed()), pending)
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
                let lines = recap
                    .as_ref()
                    .map(|recap| ridge_lines(&recap.weeks))
                    .unwrap_or_default();
                this.ridges = Arc::new(RidgeField::new(&lines));
                this.ridge_hover = None;
                this.asked = None;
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

    fn toolbar(&self, layout: Layout, cx: &mut Context<Self>) -> Div {
        let showing = self.recap.as_ref().map(|r| r.year);
        let label: SharedString = showing.map(|y| y.to_string()).unwrap_or_default().into();
        let years = self.years.clone();
        let weak = cx.entity().downgrade();
        let picker_w = if layout.cards == 4 { 132. } else { 96. };

        let picker = settings_ui::select_field("recap-year", label, showing.is_none())
            .w(px(picker_w))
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
                settings_ui::small_button(
                    rox_i18n::t!("recap-copy"),
                    icons::COPY,
                    !self.can_export(),
                    cx.listener(|this, _, window, cx| this.export(Then::Copy, window, cx)),
                )
                .h(tokens::CONTROL_H),
            )
            .child(
                settings_ui::small_button(
                    rox_i18n::t!("recap-save"),
                    icons::DOWNLOAD,
                    !self.can_export(),
                    cx.listener(|this, _, window, cx| this.export(Then::Save, window, cx)),
                )
                .h(tokens::CONTROL_H),
            )
    }

    fn can_export(&self) -> bool {
        self.shot.is_none() && self.recap.is_some() && self.read.landed()
    }

    /// Draws the whole page into one image, then copies or saves it. The frames it's drawn from
    /// are read back and never presented, so the window shows the page as it was throughout.
    fn export(&mut self, then: Then, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_export() {
            return;
        }

        let Some(year) = self.recap.as_ref().map(|r| r.year) else {
            return;
        };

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

    /// The whole page. `on_screen` is false for the image, which leaves out the hover and what
    /// only makes sense with a pointer.
    fn page(&self, recap: &Recap, layout: Layout, on_screen: bool, cx: &mut Context<Self>) -> Div {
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
            .child(headline_block(&headline, &time, layout.scale).pt(tokens::SPACE_SM))
            .child(plate::mono_label().child(plays));

        let mut page = div()
            .w(px(layout.width))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(28.))
            .p(px(layout.pad))
            .child(masthead)
            .child(self.ridge_block(recap, on_screen, cx))
            .child(self.calendar_cards(recap, layout))
            .child(self.discovery_cards(recap, layout));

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
                    .on_click(cx.listener(|this, _, window, cx| this.play_week(window, cx)))
                    .when_some(hover, |d, hover| d.child(self.ridge_tip(recap, hover, cx)))
                    .into_any_element()
            }
        };

        div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_XS)
            .child(chart)
            .child(plate::mono_label().child(rox_i18n::t!("recap-ridges")))
            .when(on_screen, |d| {
                d.child(
                    plate::mono_label()
                        .text_color(palette::text_faint())
                        .child(rox_i18n::t!("recap-ridges-hint")),
                )
            })
    }

    fn calendar_cards(&self, recap: &Recap, layout: Layout) -> Div {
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

        // The page is one year, so the day goes without it and fits the narrowest card.
        let day = recap.longest_day().map(|(date, ms)| {
            let ix = date.ordinal0() as usize;
            card(
                rox_i18n::t!("recap-card-day"),
                rox_i18n::format::format_month_day(
                    date.year(),
                    date.month() as u8,
                    date.day() as u8,
                ),
                fmt_listened(ms),
            )
            .child(mini_bars(&weekly(&recap.days), ix / 7))
        });

        let cards = [month, weekday, hour, day].into_iter().flatten().collect();
        card_rows(cards, layout.cards)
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

        card_rows(vec![heard, split], layout.cards.min(2))
    }

    /// The top albums as sleeves. On screen, an album the library holds plays on a click.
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
                let face = sleeve(ix, album, art, side, playable);

                row = match playable {
                    false => row.child(face),

                    true => {
                        let name = album.name.clone();
                        row.child(
                            face.id(("recap-album", ix))
                                .group(SLEEVE_GROUP)
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    listen_play::play_name(&this.state, Rollup::Album, &name, cx);
                                })),
                        )
                    }
                };
            }
            grid = grid.child(row);
        }

        list_block(rox_i18n::t_static("stats-section-top-albums"), grid)
    }

    /// A list of names. With `play`, a row whose flag is set plays that name on a click.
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
                    body.child(
                        line.id((label, ix))
                            .group(ROW_GROUP)
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                listen_play::play_name(&this.state, by, &name, cx);
                            })),
                    )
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

/// Whether a wait that began `waited` ago is drawn: while its read is still out, and past the
/// hold-back a quick read never reaches.
fn wait_shows(waited: Option<Duration>, pending: bool) -> bool {
    waited.is_some_and(|waited| pending && waited >= HOLD_BACK)
}

/// The headline with its phrase on a line of its own, larger and in the accent, as the site sets
/// its hero. A translation that doesn't carry the phrase draws as one plain heading.
fn headline_block(text: &str, phrase: &str, scale: f32) -> Div {
    let (headline, phrase_size) = (HEADLINE_SIZE * scale, PHRASE_SIZE * scale);
    let Some(at) = text.find(phrase).filter(|_| !phrase.is_empty()) else {
        return plate::heading(text.to_string(), None).text_size(px(headline));
    };

    let lead = text[..at].trim();
    let tail = text[at + phrase.len()..].trim();
    let plain = |line: &str| {
        plate::display()
            .text_size(px(headline))
            .text_color(palette::text_bright())
            .child(SharedString::from(line.to_string()))
    };

    div()
        .flex()
        .flex_col()
        .when(!lead.is_empty(), |d| d.child(plain(lead)))
        .child(plate::heading(phrase.to_string(), Some(phrase)).text_size(px(phrase_size)))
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

/// The year's weeks as stacked contour lines on a unit field, January at the back and December
/// in front. The field climbs a little to the right, as the site's hero does, and each line's
/// height on top of that is the listening in its hour. Drawing and pointing both go through it,
/// so a pick lands on the line drawn under the pointer.
#[derive(Default)]
struct RidgeField {
    /// Per week, its points as (across, down), across from 0 to 1.
    rows: Vec<Vec<(f32, f32)>>,
    /// The highest point any line reaches, the top of the box.
    highest: f32,
    /// From the highest point to the lowest.
    span: f32,
}

impl RidgeField {
    fn new(lines: &[Vec<f32>]) -> RidgeField {
        let count = lines.len();
        if count == 0 {
            return RidgeField::default();
        }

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

        RidgeField {
            rows,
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
    /// in a box `width` by `height`. A tie goes to the later week, which is drawn in front.
    fn pick(&self, x: f32, y: f32, width: f32, height: f32) -> Option<(usize, usize)> {
        if self.rows.is_empty() || width <= 0. || height <= 0. {
            return None;
        }

        let u = (x / width).clamp(0., 1.);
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

        Some((week, ((u * 7.) as usize).min(6)))
    }
}

/// The ridge field drawn into its box. With a week picked, that week's line draws over the rest
/// in the accent and the rest dim, and the picked day is shaded behind them.
fn ridge_field(field: Arc<RidgeField>, year: i32, picked: Option<(usize, usize)>) -> AnyElement {
    // The look's accent family, as rox.music draws its ridges, with the bright ink for contrast.
    let inks: [Rgba; 3] = [
        palette::accent(),
        palette::highlight(),
        palette::text_bright(),
    ];
    let lit = palette::accent();
    let band = palette::alpha(palette::accent(), 0x18);

    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, _, window, _| {
            if field.rows.is_empty() {
                return;
            }

            let (left, top) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
            let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));

            if let Some((_, day)) = picked {
                let (from, to) = (width * day as f32 / 7., width * (day + 1) as f32 / 7.);
                window.paint_quad(fill(
                    Bounds::from_corners(
                        point(px(left + from), px(top)),
                        point(px(left + to), px(top + height)),
                    ),
                    band,
                ));
            }

            let stroke = |row: &[(f32, f32)], thickness: f32| {
                let mut path = PathBuilder::stroke(px(thickness));
                for (k, &p) in row.iter().enumerate() {
                    let (x, y) = field.place(p, width, height);
                    let at = point(px(left + x), px(top + y));
                    if k == 0 {
                        path.move_to(at);
                    } else {
                        path.line_to(at);
                    }
                }
                path.build().ok()
            };

            let dim = if picked.is_some() { 0.25 } else { 1. };
            for (i, row) in field.rows.iter().enumerate() {
                if picked.is_some_and(|(week, _)| week == i) {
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

                if let Some(path) = stroke(row, 1.) {
                    window.paint_path(path, palette::alpha(ink, (alpha * 255.) as u8));
                }
            }

            if let Some((week, _)) = picked
                && let Some(path) = field.rows.get(week).and_then(|row| stroke(row, 2.))
            {
                window.paint_path(path, lit);
            }
        },
    )
    .w_full()
    .h(px(RIDGE_H))
    .into_any_element()
}

/// The first and last day of a week of the year that are in the year. Weeks run Monday to
/// Sunday, the first one holding January 1.
fn week_span(year: i32, week: usize) -> Option<(NaiveDate, NaiveDate)> {
    let days: Vec<NaiveDate> = (0..7).filter_map(|day| week_day(year, week, day)).collect();
    Some((*days.first()?, *days.last()?))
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
        let short = |date: NaiveDate| {
            rox_i18n::format::format_month_day(date.year(), date.month() as u8, date.day() as u8)
        };
        let spent = |ms: u64| match ms {
            0 => rox_i18n::t!("recap-week-quiet").to_string(),
            ms => fmt_listened(ms),
        };

        let dates = week_span(recap.year, hover.week)
            .map(|(from, to)| rox_i18n::t!("recap-week", from = short(from), to = short(to)));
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
            .bg(palette::bg_menu_opaque())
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
                let line = match song.artist.is_empty() {
                    true => song.title.clone(),
                    false => rox_i18n::t!(
                        "recap-week-song",
                        title = song.title.clone(),
                        artist = song.artist.clone()
                    )
                    .to_string(),
                };
                d.child(
                    div()
                        .text_xs()
                        .text_color(palette::text_secondary())
                        .truncate()
                        .child(SharedString::from(line)),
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

    /// Plays back the week under the pointer: its listens in the order they were heard, from
    /// the first one on the day pointed at. The listens are read when the click lands.
    fn play_week(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shot.is_some() {
            return;
        }
        let (Some(recap), Some(hover)) = (self.recap.clone(), self.ridge_hover) else {
            return;
        };
        if !heard_in(&recap, hover.week) {
            return;
        }

        let tz = chrono::Local;
        let Some((first, last)) = week_span(recap.year, hover.week) else {
            return;
        };
        let days = (last - first).num_days() as u64 + 1;
        let Some((since, until)) = recap::span_bounds(first, days, recap.since, recap.until, &tz)
        else {
            return;
        };
        let day = week_day(recap.year, hover.week, hover.day)
            .and_then(|date| recap::span_bounds(date, 1, recap.since, recap.until, &tz));

        let origin = window.window_handle();
        let library = self.state.library.clone();
        self.week_read.read(
            &library,
            "recap week",
            cx,
            |this| &mut this.week_read,
            move |conn| recap::listens_between(conn, since, until),
            move |this, heard, cx| this.land_week(heard, day, origin, cx),
        );
    }

    fn land_week(
        &mut self,
        heard: Vec<(TrackPlays, bool)>,
        day: Option<(i64, i64)>,
        origin: gpui::AnyWindowHandle,
        cx: &mut Context<Self>,
    ) {
        let (rows, held): (Vec<TrackPlays>, Vec<bool>) = heard.into_iter().unzip();
        let files = listen_play::local_files(self.state.library.read(cx), &rows);
        let ids = listen_play::heard_ids(&rows, &held, &files);

        let stamped: Vec<(i64, Option<i64>)> =
            rows.iter().map(|row| row.last_played).zip(ids).collect();
        let Some((queue, start)) = listen_play::heard_queue(&stamped, day, QUEUE_CAP) else {
            cx.defer(move |cx| {
                Toast::new(Tone::Info, rox_i18n::t!("recap-week-nothing")).post(origin, cx);
            });
            return;
        };

        listen_play::play_ids(&self.state, &queue, start, cx);
    }
}

/// Whether anything was heard in a week of the year.
fn heard_in(recap: &Recap, week: usize) -> bool {
    recap
        .weeks
        .get(week)
        .is_some_and(|hours| hours.iter().any(|&ms| ms > 0))
}

/// One of a week's top artists in the ridge tooltip: the name, cut short, and its time.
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
/// card's foot.
fn mini_bars(amounts: &[u64], picked: usize) -> Div {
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

            for (ix, bar) in bar_rects(&amounts, right - left, floor - top, scale)
                .into_iter()
                .enumerate()
            {
                let quad = fill(
                    Bounds::from_corners(
                        point(
                            px((left + bar.x0) / scale),
                            px((floor - bar.height) / scale),
                        ),
                        point(px((left + bar.x1) / scale), px(floor / scale)),
                    ),
                    if ix == picked { lit } else { rest },
                );
                let quad = match bar.x1 - bar.x0 >= 4. * scale {
                    true => quad.corner_radii(Corners {
                        top_left: px(1.),
                        top_right: px(1.),
                        ..Default::default()
                    }),
                    false => quad,
                };
                window.paint_quad(quad);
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

fn sleeve(ix: usize, album: &NamePlays, art: Option<Arc<Image>>, side: f32, play: bool) -> Div {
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
        if let (Some(at), Some(recap)) = (self.shot, self.recap.clone()) {
            return self.shot_frame(at, &recap, cx);
        }

        let player = self.state.player.entity_id();
        palette::note_focus(player, window.is_window_active(), cx);
        let focus = self.focus.clone();
        let layout = Layout::for_width(f32::from(window.viewport_size().width));

        panel::window_body(player, || {
            let body: AnyElement = match &self.recap {
                Some(recap) if self.read.landed() => {
                    let recap = Arc::clone(recap);
                    self.page(&recap, layout, true, cx).into_any_element()
                }

                _ if self.read.landed() => div()
                    .p(px(layout.pad))
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("recap-empty"))
                    .into_any_element(),

                // The first read: nothing to dim yet, and the wait's own face comes below.
                _ => div().into_any_element(),
            };

            let waiting = self.waiting();
            let first = self.recap.is_none();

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
                        .when(waiting && first, |d| {
                            d.child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .child(spin::wait_face(rox_i18n::t!("library-wait-loading"))),
                            )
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
    fn shot_frame(&self, at: Point<Pixels>, recap: &Recap, cx: &mut Context<Self>) -> AnyElement {
        let page = self.shot_page.clone();
        let area = self.shot_area.clone();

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
                    .child(self.page(recap, Layout::design(), false, cx))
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
    fn the_wait_shows_only_for_a_read_still_out_past_the_hold_back() {
        let long = HOLD_BACK + Duration::from_millis(1);

        assert!(wait_shows(Some(long), true));
        assert!(!wait_shows(Some(HOLD_BACK / 2), true), "a quick read");
        assert!(!wait_shows(Some(long), false), "the read is back");
        assert!(!wait_shows(None, true), "a refresh nobody asked for");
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
        RidgeField::new(&[vec![0.; WEEK_HOURS], vec![0.; WEEK_HOURS]])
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
        let field = RidgeField::new(&lines);
        let (w, h) = (167., 200.);

        // The back line's peak at Thursday noon reaches the top of the box.
        let (x, top) = field.place(field.rows[0][84], w, h);
        assert!(top < 2.);
        assert_eq!(field.pick(x, top, w, h), Some((0, 3)));
    }

    #[test]
    fn nothing_to_pick_on_an_empty_field() {
        assert_eq!(RidgeField::new(&[]).pick(5., 5., 100., 100.), None);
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
