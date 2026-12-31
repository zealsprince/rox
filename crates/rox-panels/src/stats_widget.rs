use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, SharedString, Subscription, WeakEntity,
    Window, div, prelude::*, px, svg,
};
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use gpui_component::{Icon, Side};
use rox_dock::{Panel, PanelEvent, TabPanel};
use serde::{Deserialize, Serialize};

use crate::assets::icons;
use crate::catalog::LibraryEvent;
use crate::design::{palette, tokens};
use crate::panel::{self, AppState, PanelChrome, PanelSettings, Query, Section, toggle};
use crate::panel_settings;
use rox_library::listens::{self, NamePlays, Rollup};
use rox_panel_api::library_read::LibraryRead;
use rox_services::history::HistoryEvent;

const DAY: i64 = 86400;

const TICK: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ListenRange {
    Day,
    #[default]
    Week,
    Month,
    Year,
    All,
}

impl ListenRange {
    fn span(self) -> Option<i64> {
        match self {
            ListenRange::Day => Some(DAY),
            ListenRange::Week => Some(7 * DAY),
            ListenRange::Month => Some(30 * DAY),
            ListenRange::Year => Some(365 * DAY),
            ListenRange::All => None,
        }
    }

    fn since(self, now: i64) -> i64 {
        self.span().map_or(0, |span| now - span)
    }

    fn label(self) -> &'static str {
        match self {
            ListenRange::Day => rox_i18n::t_static("stats-range-today"),
            ListenRange::Week => rox_i18n::t_static("stats-range-week"),
            ListenRange::Month => rox_i18n::t_static("stats-range-month"),
            ListenRange::Year => rox_i18n::t_static("stats-range-year"),
            ListenRange::All => rox_i18n::t_static("stats-range-all"),
        }
    }
}

const ALL_RANGES: &[ListenRange] = &[
    ListenRange::Day,
    ListenRange::Week,
    ListenRange::Month,
    ListenRange::Year,
    ListenRange::All,
];

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StatsLayout {
    /// The icon and the count on one line.
    #[default]
    Compact,
    /// Each stat as a card, in a row that wraps.
    Cards,
}

impl StatsLayout {
    fn is_compact(&self) -> bool {
        *self == StatsLayout::Compact
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatCard {
    Plays,
    TopArtist,
    TopAlbum,
}

const ALL_CARDS: &[StatCard] = &[StatCard::Plays, StatCard::TopArtist, StatCard::TopAlbum];

impl StatCard {
    fn key(self) -> &'static str {
        match self {
            StatCard::Plays => "stats-card-plays",
            StatCard::TopArtist => "stats-card-top-artist",
            StatCard::TopAlbum => "stats-card-top-album",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            StatCard::Plays => icons::HEADPHONES,
            StatCard::TopArtist => icons::MIC,
            StatCard::TopAlbum => icons::DISC,
        }
    }
}

fn stock_cards() -> Vec<StatCard> {
    ALL_CARDS.to_vec()
}

fn is_stock_cards(cards: &[StatCard]) -> bool {
    cards == ALL_CARDS
}

fn is_true(on: &bool) -> bool {
    *on
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct StatsWidgetConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    pub range: ListenRange,
    pub show_count: bool,
    pub show_change: bool,
    pub open_on_click: bool,
    #[serde(skip_serializing_if = "StatsLayout::is_compact")]
    pub layout: StatsLayout,
    #[serde(skip_serializing_if = "is_stock_cards")]
    pub cards: Vec<StatCard>,
    #[serde(skip_serializing_if = "is_true")]
    pub card_icons: bool,
}

impl Default for StatsWidgetConfig {
    fn default() -> Self {
        StatsWidgetConfig {
            chrome: PanelChrome::default(),
            range: ListenRange::default(),
            show_count: true,
            show_change: false,
            open_on_click: true,
            layout: StatsLayout::default(),
            cards: stock_cards(),
            card_icons: true,
        }
    }
}

impl StatsWidgetConfig {
    /// Flips a card on or off, keeping the cards in their stock order.
    fn flip_card(&mut self, card: StatCard) {
        let on = !self.cards.contains(&card);
        self.cards = ALL_CARDS
            .iter()
            .copied()
            .filter(|c| {
                if *c == card {
                    on
                } else {
                    self.cards.contains(c)
                }
            })
            .collect();
    }

    fn wants_tops(&self) -> bool {
        self.layout == StatsLayout::Cards
            && self
                .cards
                .iter()
                .any(|card| matches!(card, StatCard::TopArtist | StatCard::TopAlbum))
    }
}

/// The most played artist and album over the widget's range, read only while the cards show.
#[derive(Clone, Default)]
struct Tops {
    artist: Option<NamePlays>,
    album: Option<NamePlays>,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Tally {
    count: u64,
    before: u64,
}

#[derive(Default, PartialEq)]
struct Counts {
    day: Tally,
    week: Tally,
    month: Tally,
    year: Tally,
    total: u64,
}

impl Counts {
    fn get(&self, range: ListenRange) -> u64 {
        match range {
            ListenRange::Day => self.day.count,
            ListenRange::Week => self.week.count,
            ListenRange::Month => self.month.count,
            ListenRange::Year => self.year.count,
            ListenRange::All => self.total,
        }
    }

    fn change(&self, range: ListenRange) -> Option<i64> {
        let tally = match range {
            ListenRange::Day => self.day,
            ListenRange::Week => self.week,
            ListenRange::Month => self.month,
            ListenRange::Year => self.year,
            ListenRange::All => return None,
        };
        Some(tally.count as i64 - tally.before as i64)
    }
}

pub struct StatsWidgetPanel {
    state: AppState,
    config: StatsWidgetConfig,
    counts: Counts,
    tops: Tops,
    tops_read: LibraryRead,
    focus: FocusHandle,
    tab_panel: Option<WeakEntity<TabPanel>>,
    _history_changed: Subscription,
    _library_changed: Subscription,
}

impl StatsWidgetPanel {
    pub fn new(state: AppState, config: StatsWidgetConfig, cx: &mut Context<Self>) -> Self {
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

        cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                if view.update(cx, |this, cx| this.tick(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        let mut this = StatsWidgetPanel {
            state,
            config,
            counts: Counts::default(),
            tops: Tops::default(),
            tops_read: LibraryRead::default(),
            focus: cx.focus_handle().tab_stop(true),
            tab_panel: None,
            _history_changed,
            _library_changed,
        };
        this.refresh(cx);
        this
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        // The counts first: a listen that ages out in between then shows up as a change in the
        // next tick.
        self.recount(cx);
        self.refresh_tops(cx);
    }

    /// Time only takes listens out of the range, and everything else refreshes by itself. The
    /// tops read every listen in it, so they wait for one to go.
    fn tick(&mut self, cx: &mut Context<Self>) {
        let held = self.counts.get(self.config.range);
        self.recount(cx);

        if self.counts.get(self.config.range) != held {
            self.refresh_tops(cx);
        }
    }

    fn recount(&mut self, cx: &mut Context<Self>) {
        let now = now_secs();
        let library = self.state.library.read(cx);

        let tally = |range: ListenRange| {
            let span = range.span().unwrap_or(0);
            let count = library.listens_since(range.since(now));
            Tally {
                count,
                before: library.listens_since(now - 2 * span).saturating_sub(count),
            }
        };
        let counts = Counts {
            day: tally(ListenRange::Day),
            week: tally(ListenRange::Week),
            month: tally(ListenRange::Month),
            year: tally(ListenRange::Year),
            total: library.listens_since(0),
        };
        if counts == self.counts {
            return;
        }
        self.counts = counts;
        cx.notify();
    }

    fn refresh_tops(&mut self, cx: &mut Context<Self>) {
        if !self.config.wants_tops() {
            return;
        }

        let since = self.config.range.since(now_secs());
        let fold = rox_core::settings::fold_case();
        let top = move |conn: &rox_library::rusqlite::Connection, by| {
            listens::rollup(conn, by, since, i64::MAX, 1, fold).map(|rows| rows.into_iter().next())
        };
        self.tops_read.read(
            &self.state.library,
            "stats widget",
            cx,
            |this| &mut this.tops_read,
            move |conn| {
                Ok(Tops {
                    artist: top(conn, Rollup::Artist)?,
                    album: top(conn, Rollup::Album)?,
                })
            },
            |this, tops, _| this.tops = tops,
        );
    }

    fn set_range(&mut self, range: ListenRange, cx: &mut Context<Self>) {
        self.config.range = range;
        self.refresh_tops(cx);
        cx.notify();
    }

    fn set_layout(&mut self, layout: StatsLayout, cx: &mut Context<Self>) {
        self.config.layout = layout;
        self.refresh_tops(cx);
        cx.notify();
    }

    fn flip_card(&mut self, card: StatCard, cx: &mut Context<Self>) {
        self.config.flip_card(card);
        self.refresh_tops(cx);
        cx.notify();
    }

    fn config_menu(
        &self,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        let menu = menu
            .separator()
            .label(rox_i18n::t!("stats-readout-section"));

        let panel = cx.entity();
        let submenu = PopupMenu::build(window, cx, move |mut submenu, _, cx| {
            panel::follow_panel(&panel, cx);
            submenu = submenu.check_side(Side::Right);
            for range in ALL_RANGES.iter().copied() {
                submenu = submenu.item(panel::check_row(
                    range.label(),
                    None,
                    move |this: &Self| this.config.range == range,
                    move |this, cx| this.set_range(range, cx),
                    &panel,
                ));
            }
            submenu
        });
        let menu = menu.item(PopupMenuItem::submenu(
            rox_i18n::t!("stats-count-menu"),
            submenu,
        ));

        let panel = cx.entity();
        let layouts = PopupMenu::build(window, cx, move |mut submenu, _, cx| {
            panel::follow_panel(&panel, cx);
            submenu = submenu.check_side(Side::Right);
            for (key, layout) in [
                ("stats-layout-compact", StatsLayout::Compact),
                ("stats-layout-cards", StatsLayout::Cards),
            ] {
                submenu = submenu.item(panel::check_row(
                    rox_i18n::t!(key),
                    None,
                    move |this: &Self| this.config.layout == layout,
                    move |this, cx| this.set_layout(layout, cx),
                    &panel,
                ));
            }
            submenu
        });
        let menu = menu.item(PopupMenuItem::submenu(
            rox_i18n::t!("stats-layout"),
            layouts,
        ));

        let menu = if self.config.layout == StatsLayout::Cards {
            let panel = cx.entity();
            let cards = PopupMenu::build(window, cx, move |mut submenu, _, cx| {
                panel::follow_panel(&panel, cx);
                submenu = submenu.check_side(Side::Right);
                for card in ALL_CARDS.iter().copied() {
                    submenu = submenu.item(panel::check_row(
                        rox_i18n::t!(card.key()),
                        Some(card.icon()),
                        move |this: &Self| this.config.cards.contains(&card),
                        move |this, cx| this.flip_card(card, cx),
                        &panel,
                    ));
                }
                submenu.separator().item(panel::check_row(
                    rox_i18n::t!("stats-card-icons"),
                    None,
                    |this: &Self| this.config.card_icons,
                    |this, cx| {
                        this.config.card_icons = !this.config.card_icons;
                        cx.notify();
                    },
                    &panel,
                ))
            });
            menu.item(PopupMenuItem::submenu(
                rox_i18n::t!("stats-cards-section"),
                cards,
            ))
        } else {
            menu
        };

        let menu = self.toggle_item(
            menu,
            rox_i18n::t!("stats-show-number"),
            self.config.show_count,
            cx,
            |config| {
                config.show_count = !config.show_count;
            },
        );
        let menu = self.toggle_item(
            menu,
            rox_i18n::t!("stats-show-change"),
            self.config.show_change,
            cx,
            |config| config.show_change = !config.show_change,
        );
        self.toggle_item(
            menu,
            rox_i18n::t!("stats-click-opens"),
            self.config.open_on_click,
            cx,
            |config| config.open_on_click = !config.open_on_click,
        )
    }

    fn toggle_item(
        &self,
        menu: PopupMenu,
        label: impl Into<SharedString>,
        on: bool,
        cx: &mut Context<Self>,
        flip: impl Fn(&mut StatsWidgetConfig) + 'static,
    ) -> PopupMenu {
        let weak = cx.entity().downgrade();
        menu.item(
            PopupMenuItem::new(label)
                .checked(on)
                .on_click(move |_, _, cx| {
                    let Some(this) = weak.upgrade() else { return };
                    this.update(cx, |this, cx| {
                        flip(&mut this.config);
                        cx.notify();
                    });
                }),
        )
    }

    fn rows(&self) -> Vec<TooltipRow> {
        ALL_RANGES
            .iter()
            .map(|range| TooltipRow {
                label: SharedString::from(range.label()),
                count: SharedString::from(rox_i18n::format::format_int(
                    self.counts.get(*range) as i64
                )),
                change: self
                    .config
                    .show_change
                    .then(|| self.counts.change(*range))
                    .flatten()
                    .map(|delta| SharedString::from(change_label(delta))),
                picked: *range == self.config.range,
            })
            .collect()
    }
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

const CARD_MIN_W: gpui::Pixels = px(132.);
const CARD_MIN_H: gpui::Pixels = px(76.);

struct CardFace {
    card: StatCard,
    value: SharedString,
    empty: bool,
    change: Option<i64>,
}

fn card_faces(
    config: &StatsWidgetConfig,
    count: u64,
    change: Option<i64>,
    tops: &Tops,
) -> Vec<CardFace> {
    let named = |top: &Option<NamePlays>| match top {
        Some(top) => (SharedString::from(top.name.clone()), false),
        None => (rox_i18n::t!("stats-card-none"), true),
    };

    config
        .cards
        .iter()
        .map(|card| {
            let (value, empty, change) = match card {
                StatCard::Plays => (
                    SharedString::from(rox_i18n::format::format_int(count as i64)),
                    count == 0,
                    change,
                ),
                StatCard::TopArtist => {
                    let (value, empty) = named(&tops.artist);
                    (value, empty, None)
                }
                StatCard::TopAlbum => {
                    let (value, empty) = named(&tops.album);
                    (value, empty, None)
                }
            };
            CardFace {
                card: *card,
                value,
                empty,
                change,
            }
        })
        .collect()
}

fn change_chip(delta: i64) -> gpui::Div {
    let (icon, color) = change_look(delta);
    div()
        .flex()
        .flex_row()
        .items_center()
        .flex_none()
        .whitespace_nowrap()
        .text_xs()
        .text_color(color)
        .child(svg().path(icon).size(px(11.)).flex_none().text_color(color))
        .when(delta != 0, |d| {
            d.child(SharedString::from(rox_i18n::format::format_int(
                delta.unsigned_abs() as i64,
            )))
        })
}

fn card(face: CardFace, icons_on: bool) -> gpui::Div {
    let value_color = if face.empty {
        palette::text_muted()
    } else {
        palette::text_bright()
    };

    div()
        .flex_1()
        .min_w(CARD_MIN_W)
        .flex()
        .flex_col()
        .justify_between()
        .gap(tokens::SPACE_XS)
        .p(tokens::SPACE_MD)
        .rounded(tokens::RADIUS)
        .bg(palette::bg_elevated())
        .border_1()
        .border_color(palette::border())
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_SM)
                .min_w_0()
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_xl()
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(value_color)
                        .child(face.value),
                )
                .when_some(face.change, |d, delta| d.child(change_chip(delta))),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_XS)
                .min_w_0()
                .text_xs()
                .text_color(palette::text_muted())
                .when(icons_on, |d| {
                    d.child(
                        svg()
                            .path(face.card.icon())
                            .size(px(12.))
                            .flex_none()
                            .text_color(palette::text_muted()),
                    )
                })
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .child(rox_i18n::t!(face.card.key())),
                ),
        )
}

fn change_look(delta: i64) -> (&'static str, gpui::Rgba) {
    match delta.signum() {
        1 => (icons::ARROW_UP, palette::accent()),
        -1 => (icons::ARROW_DOWN, palette::text_muted()),
        _ => (icons::MINUS, palette::text_faint()),
    }
}

fn change_label(delta: i64) -> String {
    if delta == 0 {
        "0".to_string()
    } else if delta > 0 {
        format!("+{}", rox_i18n::format::format_int(delta))
    } else {
        rox_i18n::format::format_int(delta)
    }
}

struct TooltipRow {
    label: SharedString,
    count: SharedString,
    change: Option<SharedString>,
    picked: bool,
}

struct StatsTooltip {
    rows: Vec<TooltipRow>,
}

impl Render for StatsTooltip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_XS)
            .p(tokens::SPACE_SM)
            .min_w(px(150.))
            .rounded(tokens::RADIUS)
            .border_1()
            .border_color(palette::border())
            .bg(palette::bg_menu_opaque())
            .shadow_md()
            .text_color(palette::text())
            .text_xs()
            .child(
                div()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("stats-tooltip-listens")),
            )
            .children(self.rows.iter().map(|row| {
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(tokens::SPACE_MD)
                    .text_color(if row.picked {
                        palette::text_bright()
                    } else {
                        palette::text_secondary()
                    })
                    .child(div().min_w_0().truncate().child(row.label.clone()))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(tokens::SPACE_SM)
                            .flex_none()
                            .when_some(row.change.clone(), |d, change| {
                                d.child(div().text_color(palette::text_faint()).child(change))
                            })
                            .child(div().child(row.count.clone())),
                    )
            }))
    }
}

impl PanelSettings for StatsWidgetPanel {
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
        let readout = Section::new(
            q,
            icons::CHART_PIE,
            rox_i18n::t!("stats-readout-section"),
            None,
            |rows| {
                rows.keyed(
                    "stats-count-menu",
                    &["range", "window", "day", "week", "month", "year", "all"],
                    panel::choices_shared(
                        &[
                            (rox_i18n::t!("stats-range-day-short"), ListenRange::Day),
                            (rox_i18n::t!("stats-range-week-short"), ListenRange::Week),
                            (rox_i18n::t!("stats-range-month-short"), ListenRange::Month),
                            (rox_i18n::t!("stats-range-year-short"), ListenRange::Year),
                            (rox_i18n::t!("stats-range-all-short"), ListenRange::All),
                        ],
                        self.config.range,
                        |this: &mut Self, range, cx| this.set_range(range, cx),
                        cx,
                    ),
                )
                .keyed(
                    "stats-layout",
                    &["layout", "cards", "compact", "tiles"],
                    panel::choices_shared(
                        &[
                            (rox_i18n::t!("stats-layout-compact"), StatsLayout::Compact),
                            (rox_i18n::t!("stats-layout-cards"), StatsLayout::Cards),
                        ],
                        self.config.layout,
                        |this: &mut Self, layout, cx| this.set_layout(layout, cx),
                        cx,
                    ),
                )
                .keyed(
                    "stats-show-number",
                    &["count", "number"],
                    toggle(
                        self.config.show_count,
                        |this: &mut Self, on, cx| {
                            this.config.show_count = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "stats-show-change",
                    &["change", "trend", "compare", "up", "down"],
                    toggle(
                        self.config.show_change,
                        |this: &mut Self, on, cx| {
                            this.config.show_change = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
            },
        );

        let click = Section::new(
            q,
            icons::APP_WINDOW,
            rox_i18n::t!("stats-click-section"),
            None,
            |rows| {
                rows.keyed(
                    "stats-open-on-click",
                    &["click", "open", "window"],
                    toggle(
                        self.config.open_on_click,
                        |this: &mut Self, on, cx| {
                            this.config.open_on_click = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
            },
        );

        let cards = Section::new(
            q,
            icons::LAYOUT_GRID,
            rox_i18n::t!("stats-cards-section"),
            None,
            |mut rows| {
                for card in ALL_CARDS.iter().copied() {
                    rows = rows.keyed(
                        card.key(),
                        &["card"],
                        toggle(
                            self.config.cards.contains(&card),
                            move |this: &mut Self, on, cx| {
                                if this.config.cards.contains(&card) != on {
                                    this.flip_card(card, cx);
                                }
                            },
                            cx,
                        ),
                    );
                }
                rows.keyed(
                    "stats-card-icons",
                    &["card", "icon"],
                    toggle(
                        self.config.card_icons,
                        |this: &mut Self, on, cx| {
                            this.config.card_icons = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
            },
        );

        vec![readout, cards, click]
    }
}

impl EventEmitter<PanelEvent> for StatsWidgetPanel {}

impl Focusable for StatsWidgetPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for StatsWidgetPanel {
    fn panel_name(&self) -> &'static str {
        "stats widget"
    }

    rox_panel_api::opens_settings!();

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        panel::title_text(
            self.config.chrome.title.as_deref(),
            rox_i18n::t!("stats-title"),
        )
    }

    rox_panel_api::chrome_panel!();

    fn min_size(&self, _cx: &App) -> gpui::Size<gpui::Pixels> {
        if self.config.layout == StatsLayout::Cards {
            return crate::panel::chrome_min_size(
                &self.config.chrome,
                gpui::size(CARD_MIN_W, CARD_MIN_H),
            );
        }

        let mut width = rox_dock::resizable::PANEL_MIN_SIZE;
        if self.config.show_count {
            width += px(24.);
        }
        if self.config.show_change {
            width += px(30.);
        }
        crate::panel::chrome_min_size(
            &self.config.chrome,
            gpui::size(width, rox_dock::resizable::PANEL_MIN_SIZE),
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
        let state = self.state.clone();
        let menu = menu.item(
            PopupMenuItem::new(rox_i18n::t!("stats-open"))
                .icon(Icon::default().path(icons::CHART_PIE))
                .on_click(move |_, _, cx| {
                    rox_panel_api::openers::stats_window(state.clone(), cx);
                }),
        );
        let menu = self.config_menu(menu, window, cx);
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
                StatsWidgetPanel::new(state, config, cx)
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

impl Render for StatsWidgetPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = self.config.chrome.clone();
        let count = self.counts.get(self.config.range);
        let show_count = self.config.show_count;
        let change = self
            .config
            .show_change
            .then(|| self.counts.change(self.config.range))
            .flatten();
        let open_on_click = self.config.open_on_click;
        let weak = cx.entity().downgrade();
        let focus = self.focus.clone();

        if self.config.layout == StatsLayout::Cards {
            let faces = card_faces(&self.config, count, change, &self.tops);
            let icons_on = self.config.card_icons;
            return panel::themed(&chrome, move || {
                div()
                    .size_full()
                    .bg(palette::bg_root())
                    .track_focus(&focus)
                    .child(
                        div()
                            .id("stats-cards")
                            .size_full()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_start()
                            .content_start()
                            .gap(tokens::SPACE_SM)
                            .p(tokens::SPACE_SM)
                            .overflow_y_scroll()
                            .when(open_on_click, |d| {
                                d.cursor_pointer().on_click(move |_, _, cx| {
                                    if let Some(state) =
                                        weak.upgrade().map(|this| this.read(cx).state.clone())
                                    {
                                        rox_panel_api::openers::stats_window(state, cx);
                                    }
                                })
                            })
                            .children(faces.into_iter().map(|face| card(face, icons_on))),
                    )
            });
        }

        panel::themed(&chrome, move || {
            div()
                .size_full()
                .bg(palette::bg_root())
                .track_focus(&focus)
                .child(
                    div()
                        .id("stats-widget")
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_center()
                        .gap(tokens::SPACE_XS)
                        .px(tokens::SPACE_SM)
                        .size_full()
                        .when(open_on_click, |d| {
                            let weak = weak.clone();
                            d.cursor_pointer().on_click(move |_, _, cx| {
                                if let Some(state) =
                                    weak.upgrade().map(|this| this.read(cx).state.clone())
                                {
                                    rox_panel_api::openers::stats_window(state, cx);
                                }
                            })
                        })
                        .child(
                            svg()
                                .path(icons::CHART_PIE)
                                .size(px(16.))
                                .flex_none()
                                .text_color(if count > 0 {
                                    palette::text()
                                } else {
                                    palette::text_muted()
                                }),
                        )
                        .when(show_count, |d| {
                            d.child(
                                div()
                                    .whitespace_nowrap()
                                    .text_xs()
                                    .text_color(if count > 0 {
                                        palette::text()
                                    } else {
                                        palette::text_muted()
                                    })
                                    .child(SharedString::from(rox_i18n::format::format_int(
                                        count as i64,
                                    ))),
                            )
                        })
                        .when_some(change, |d, delta| d.child(change_chip(delta)))
                        .tooltip(move |_window, cx| {
                            let rows = weak
                                .upgrade()
                                .map(|this| this.read(cx).rows())
                                .unwrap_or_default();
                            cx.new(|_| StatsTooltip { rows }).into()
                        }),
                )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shipped Default look's stats widget, as its layout file holds it.
    const SHIPPED: &str = r#"{"locked":true,"max_width":124.0,"max_height":24.0,"range":"week","show_count":true,"show_change":true,"open_on_click":true}"#;

    fn canonical(json: &str) -> String {
        serde_json::to_string(&serde_json::from_str::<serde_json::Value>(json).unwrap()).unwrap()
    }

    #[test]
    fn a_saved_widget_loads_compact_and_saves_the_same_bytes() {
        let config: StatsWidgetConfig = serde_json::from_str(SHIPPED).unwrap();

        assert!(config.layout == StatsLayout::Compact);
        assert_eq!(config.cards, stock_cards());
        assert!(config.card_icons);
        assert!(config.range == ListenRange::Week);
        assert!(config.show_change);

        let saved = serde_json::to_string(&serde_json::to_value(&config).unwrap()).unwrap();
        assert_eq!(saved, canonical(SHIPPED));
    }

    #[test]
    fn a_new_widget_writes_no_card_fields() {
        let value = serde_json::to_value(StatsWidgetConfig::default()).unwrap();
        let object = value.as_object().unwrap();

        for field in ["layout", "cards", "card_icons"] {
            assert!(!object.contains_key(field), "{field} was written");
        }
    }

    #[test]
    fn the_cards_round_trip() {
        let mut config = StatsWidgetConfig {
            layout: StatsLayout::Cards,
            card_icons: false,
            range: ListenRange::Month,
            ..StatsWidgetConfig::default()
        };
        config.flip_card(StatCard::TopArtist);

        let value = serde_json::to_value(&config).unwrap();
        assert_eq!(value["layout"], "cards");
        assert_eq!(value["cards"], serde_json::json!(["plays", "top_album"]));
        assert_eq!(value["card_icons"], false);

        let back: StatsWidgetConfig = serde_json::from_value(value.clone()).unwrap();
        assert!(back.layout == StatsLayout::Cards);
        assert_eq!(back.cards, vec![StatCard::Plays, StatCard::TopAlbum]);
        assert!(!back.card_icons);
        assert_eq!(serde_json::to_value(&back).unwrap(), value);
    }

    #[test]
    fn a_card_flipped_back_on_takes_its_stock_place() {
        let mut config = StatsWidgetConfig::default();

        config.flip_card(StatCard::Plays);
        assert_eq!(config.cards, vec![StatCard::TopArtist, StatCard::TopAlbum]);

        config.flip_card(StatCard::Plays);
        assert_eq!(config.cards, stock_cards());
    }

    #[test]
    fn the_tops_are_read_only_for_a_card_that_shows_them() {
        let mut config = StatsWidgetConfig::default();
        assert!(!config.wants_tops());

        config.layout = StatsLayout::Cards;
        assert!(config.wants_tops());

        config.cards = vec![StatCard::Plays];
        assert!(!config.wants_tops());
    }

    #[test]
    fn a_card_with_nothing_to_name_says_so() {
        rox_i18n::pin_thread_locale("en-CA");

        let config = StatsWidgetConfig {
            layout: StatsLayout::Cards,
            ..StatsWidgetConfig::default()
        };
        let tops = Tops {
            artist: Some(NamePlays {
                name: "Erik Satie".into(),
                sub: String::new(),
                plays: 4,
                art: String::new(),
            }),
            album: None,
        };
        let faces = card_faces(&config, 1234, Some(5), &tops);

        let read: Vec<(StatCard, &str, bool, Option<i64>)> = faces
            .iter()
            .map(|face| (face.card, face.value.as_ref(), face.empty, face.change))
            .collect();
        assert_eq!(
            read,
            vec![
                (StatCard::Plays, "1,234", false, Some(5)),
                (StatCard::TopArtist, "Erik Satie", false, None),
                (StatCard::TopAlbum, "None yet", true, None),
            ]
        );
    }
}
