use std::collections::HashSet;
use std::sync::atomic::Ordering;

use gpui::{
    AnyElement, AnyView, AnyWindowHandle, App, Context, Div, Entity, EventEmitter, FocusHandle,
    Focusable, Pixels, SharedString, Subscription, WeakEntity, Window, div, prelude::*, px,
};
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use rox_core::settings::Settings;
use rox_core::settings::declared::{self, Toggle};
use rox_dock::{Panel, PanelEvent, TabPanel};
use rox_panel_api::piece_actions::{ActionSlots, PieceActions, PieceSlot};
use serde::{Deserialize, Serialize};

use crate::assets::icons;
use crate::catalog::{Library, LibraryEvent};
use crate::design::{palette, tokens};
use crate::group_head;
use crate::panel::{
    self, Align, AppState, DividerStyle, GapLength, PageBody, PanelChrome, PanelSettings, Query,
    Section, align_rows, justify,
};
use crate::panel_settings;
use crate::selection::{Selection, SelectionEvent};
use crate::transport::transport_panel;

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StatusItem {
    Count,
    Time,
    Albums,
    Artists,
    Plays,
    Spacer(GapLength),
    Divider(DividerStyle),
}

impl StatusItem {
    /// How its action is saved.
    fn action_slot(self) -> Option<PieceSlot> {
        match self {
            StatusItem::Count => Some(PieceSlot::readout("count")),
            StatusItem::Time => Some(PieceSlot::readout("time")),
            StatusItem::Albums => Some(PieceSlot::readout("albums")),
            StatusItem::Artists => Some(PieceSlot::readout("artists")),
            StatusItem::Plays => Some(PieceSlot::readout("plays")),
            StatusItem::Spacer(_) | StatusItem::Divider(_) => None,
        }
    }
}

impl panel::ArrangeItem for StatusItem {
    fn catalog() -> &'static [panel::ArrangeSpec<Self>] {
        ITEMS
    }
}

const ITEMS: &[panel::ArrangeSpec<StatusItem>] = &[
    panel::ArrangeSpec {
        key: "status-item-count",
        icon: Some(icons::LIST_MUSIC),
        value: StatusItem::Count,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "status-item-time",
        icon: Some(icons::CLOCK),
        value: StatusItem::Time,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "status-item-albums",
        icon: Some(icons::DISC),
        value: StatusItem::Albums,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "status-item-artists",
        icon: Some(icons::MIC),
        value: StatusItem::Artists,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "status-item-plays",
        icon: Some(icons::CHART_PIE),
        value: StatusItem::Plays,
        repeats: false,
        variants: &[],
    },
    rox_panel_api::spacer_spec!(StatusItem::Spacer),
    rox_panel_api::divider_spec!(StatusItem::Divider),
];

fn stock_items() -> Vec<StatusItem> {
    vec![StatusItem::Count, StatusItem::Time]
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(from = "StatusConfigDump")]
pub struct StatusConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    pub align: Align,
    #[serde(serialize_with = "panel::serialize_items")]
    pub items: Vec<StatusItem>,
    /// The command a double-click on each piece runs.
    #[serde(default, skip_serializing_if = "PieceActions::is_empty")]
    pub piece_actions: PieceActions,
}

impl Default for StatusConfig {
    fn default() -> Self {
        StatusConfig {
            chrome: PanelChrome::default(),
            align: Align::default(),
            items: stock_items(),
            piece_actions: PieceActions::default(),
        }
    }
}

#[derive(Deserialize)]
struct StatusConfigDump {
    #[serde(flatten)]
    chrome: PanelChrome,
    #[serde(default)]
    align: Align,
    #[serde(default = "stock_items", deserialize_with = "panel::deserialize_items")]
    items: Vec<StatusItem>,
    #[serde(default)]
    piece_actions: PieceActions,
}

impl From<StatusConfigDump> for StatusConfig {
    fn from(dump: StatusConfigDump) -> Self {
        StatusConfig {
            chrome: dump.chrome,
            align: dump.align,
            items: panel::dedup(ITEMS, dump.items),
            piece_actions: dump.piece_actions,
        }
    }
}

struct Totals {
    tracks: usize,
    total_ms: u64,
    albums: usize,
    artists: usize,
    genres: usize,
    plays: u64,
    live: usize,
    selection: bool,
    selection_label: Option<String>,
}

pub struct StatusPanel {
    state: AppState,
    config: StatusConfig,
    totals: Option<Totals>,
    focus: FocusHandle,
    tab_panel: Option<WeakEntity<TabPanel>>,
    items_stash: Option<Vec<StatusItem>>,
    /// The window the panel draws in, since its settings draw in one of their own.
    window: Option<AnyWindowHandle>,
    _selection_changed: Subscription,
    _library_changed: Subscription,
}

impl StatusPanel {
    pub fn new(state: AppState, config: StatusConfig, cx: &mut Context<Self>) -> Self {
        let _selection_changed = cx.subscribe(
            &state.selection,
            |this: &mut Self, _, _: &SelectionEvent, cx| {
                this.totals = None;
                cx.notify();
            },
        );

        let _library_changed = cx.subscribe(
            &state.library,
            |this: &mut Self, _, event: &LibraryEvent, cx| {
                if !matches!(event, LibraryEvent::Updated | LibraryEvent::PlaysReloaded) {
                    return;
                }
                this.totals = None;
                cx.notify();
            },
        );
        StatusPanel {
            state,
            config,
            totals: None,
            focus: cx.focus_handle(),
            tab_panel: None,
            items_stash: None,
            window: None,
            _selection_changed,
            _library_changed,
        }
    }

    fn config_menu(
        &self,
        menu: PopupMenu,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        let mut menu = menu;
        for (name, value) in [
            (rox_i18n::t!("status-item-count"), StatusItem::Count),
            (rox_i18n::t!("status-item-time"), StatusItem::Time),
            (rox_i18n::t!("status-item-albums"), StatusItem::Albums),
            (rox_i18n::t!("status-item-artists"), StatusItem::Artists),
            (rox_i18n::t!("status-item-plays"), StatusItem::Plays),
        ] {
            let weak = cx.entity().downgrade();
            menu = menu.item(
                PopupMenuItem::new(name)
                    .checked(self.config.items.contains(&value))
                    .on_click(move |_, _, cx| {
                        let Some(this) = weak.upgrade() else { return };
                        this.update(cx, |this, cx| {
                            this.config.items = panel::toggled_stashed(
                                ITEMS,
                                &this.config.items,
                                &mut this.items_stash,
                                &[value],
                            );
                            cx.notify();
                        });
                    }),
            );
        }
        menu
    }

    fn compute_totals(&mut self, cx: &App) {
        if self.totals.is_some() {
            return;
        }
        let selected: HashSet<i64> = self
            .state
            .selection
            .read(cx)
            .tracks()
            .iter()
            .copied()
            .collect();
        let library = self.state.library.read(cx);
        let Some(projection) = library.projection() else {
            return;
        };
        let mut tracks = 0usize;
        let mut total_ms = 0u64;
        let mut albums: HashSet<(u32, u32)> = HashSet::new();
        let mut artists: HashSet<u32> = HashSet::new();
        let mut genre_syms: HashSet<u32> = HashSet::new();
        let mut plays = 0u64;
        let mut live = 0usize;
        let mut first_ix: Option<u32> = None;
        for (ix, id) in projection.db_id.iter().enumerate() {
            if projection.is_dead(ix as u32) {
                continue;
            }
            if !selected.is_empty() && !selected.contains(id) {
                continue;
            }

            if !projection.is_browsable(ix as u32) {
                live += 1;
                plays += u64::from(projection.plays[ix].load(Ordering::Relaxed));
                continue;
            }
            tracks += 1;
            total_ms += u64::from(projection.duration_ms[ix]);
            albums.insert((projection.album_artist[ix], projection.album[ix]));
            artists.extend(projection.album_artists.held(&projection.album_artist[ix]));
            genre_syms.insert(projection.genre[ix]);
            plays += u64::from(projection.plays[ix].load(Ordering::Relaxed));
            if first_ix.is_none() {
                first_ix = Some(ix as u32);
            }
        }
        let genres = genre_count(genre_syms, &projection.genres.strings);
        let selection = !selected.is_empty();

        let selection_label = first_ix.filter(|_| selection && live == 0).and_then(|ix| {
            let row = projection.resolve(ix);
            if tracks == 1 {
                return (!row.title.is_empty()).then(|| row.title.to_string());
            }
            if albums.len() != 1 {
                return None;
            }
            let i = ix as usize;
            let pair = (projection.album_artist[i], projection.album[i]);
            let album_total = projection
                .album_artist
                .iter()
                .zip(&projection.album)
                .filter(|(aa, a)| (**aa, **a) == pair)
                .count();
            if album_total != tracks || row.album.is_empty() {
                return None;
            }

            let artist = if row.album_artist.is_empty() {
                row.artist
            } else {
                row.album_artist
            };
            Some(if artist.is_empty() {
                row.album.to_string()
            } else {
                format!("{artist} - {}", row.album)
            })
        });
        self.totals = Some(Totals {
            tracks,
            total_ms,
            albums: albums.len(),
            artists: artists.len(),
            genres,
            plays,
            live,
            selection,
            selection_label,
        });
    }

    fn tooltip_rows(&self) -> Vec<(SharedString, SharedString)> {
        self.totals.as_ref().map_or_else(Vec::new, |totals| {
            totals_rows(
                totals.tracks,
                totals.albums,
                totals.artists,
                totals.genres,
                totals.total_ms,
                totals.plays,
            )
        })
    }
}

fn totals_rows(
    tracks: usize,
    albums: usize,
    artists: usize,
    genres: usize,
    total_ms: u64,
    plays: u64,
) -> Vec<(SharedString, SharedString)> {
    [
        (
            rox_i18n::t!("head-piece-tracks"),
            rox_i18n::format::format_int(tracks as i64),
        ),
        (
            rox_i18n::t!("status-item-albums"),
            rox_i18n::format::format_int(albums as i64),
        ),
        (
            rox_i18n::t!("status-item-artists"),
            rox_i18n::format::format_int(artists as i64),
        ),
        (
            rox_i18n::t!("content-total-genres"),
            rox_i18n::format::format_int(genres as i64),
        ),
        (
            rox_i18n::t!("content-total-time"),
            format!(
                "{} ({})",
                group_head::fmt_total(total_ms),
                rox_core::fmt::fmt_span(total_ms / 1000)
            ),
        ),
        (
            rox_i18n::t!("status-item-plays"),
            rox_i18n::format::format_int(plays as i64),
        ),
    ]
    .into_iter()
    .map(|(label, value)| (label, SharedString::from(value)))
    .collect()
}

fn genre_count(syms: HashSet<u32>, strings: &[String]) -> usize {
    let mut genres: HashSet<&str> = HashSet::new();
    for sym in syms {
        genres.extend(rox_library::genre::split(&strings[sym as usize]));
    }
    genres.remove("");
    genres.len()
}

/// Totals over the library or a selection of it.
#[derive(Clone, Copy, Default)]
pub struct LibraryTotals {
    tracks: usize,
    albums: usize,
    artists: usize,
    genres: usize,
    total_ms: u64,
    plays: u64,
    live: usize,
}

impl LibraryTotals {
    pub fn of(library: &Entity<Library>, cx: &App) -> LibraryTotals {
        scope_totals(library, &HashSet::new(), cx)
    }

    fn rows(&self) -> Vec<(SharedString, SharedString)> {
        totals_rows(
            self.tracks,
            self.albums,
            self.artists,
            self.genres,
            self.total_ms,
            self.plays,
        )
    }

    /// The totals the menubar is set to show, on one line.
    pub fn line(&self) -> SharedString {
        let shown: Vec<String> = LibraryTotal::ALL
            .into_iter()
            .filter(|total| total.shown())
            .map(|total| total.text(self))
            .collect();

        shown.join(&rox_i18n::t!("library-status-joiner")).into()
    }
}

/// One of the library's totals, as the menubar offers it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LibraryTotal {
    Tracks,
    Albums,
    Artists,
    Genres,
    Time,
    Plays,
}

impl LibraryTotal {
    /// In the tooltip's order.
    pub const ALL: [LibraryTotal; 6] = [
        LibraryTotal::Tracks,
        LibraryTotal::Albums,
        LibraryTotal::Artists,
        LibraryTotal::Genres,
        LibraryTotal::Time,
        LibraryTotal::Plays,
    ];

    pub fn label(self) -> SharedString {
        match self {
            LibraryTotal::Tracks => rox_i18n::t!("head-piece-tracks"),
            LibraryTotal::Albums => rox_i18n::t!("status-item-albums"),
            LibraryTotal::Artists => rox_i18n::t!("status-item-artists"),
            LibraryTotal::Genres => rox_i18n::t!("content-total-genres"),
            LibraryTotal::Time => rox_i18n::t!("content-total-time"),
            LibraryTotal::Plays => rox_i18n::t!("status-item-plays"),
        }
    }

    fn setting(self) -> &'static Toggle<Settings> {
        match self {
            LibraryTotal::Tracks => &declared::LIBRARY_TRACKS,
            LibraryTotal::Albums => &declared::LIBRARY_ALBUMS,
            LibraryTotal::Artists => &declared::LIBRARY_ARTISTS,
            LibraryTotal::Genres => &declared::LIBRARY_GENRES,
            LibraryTotal::Time => &declared::LIBRARY_TIME,
            LibraryTotal::Plays => &declared::LIBRARY_PLAYS,
        }
    }

    /// Tracks stand in where a settings file has every total off.
    pub fn shown(self) -> bool {
        self.setting().now()
            || (self == LibraryTotal::Tracks && Self::ALL.iter().all(|t| !t.setting().now()))
    }

    /// The last one shown stays: without it there'd be no number left to right-click.
    pub fn flip(self, cx: &mut App) {
        let shown = self.shown();
        if shown && Self::ALL.iter().filter(|total| total.shown()).count() == 1 {
            return;
        }

        self.setting().set(!shown, cx);
    }

    /// Whether the menubar shows the number of tracks alone, which needs no totals.
    pub fn only_tracks() -> bool {
        Self::ALL
            .iter()
            .all(|total| total.shown() == (*total == LibraryTotal::Tracks))
    }

    fn text(self, totals: &LibraryTotals) -> String {
        let (key, count) = match self {
            LibraryTotal::Tracks => ("status-count-tracks", totals.tracks as u64),
            LibraryTotal::Albums => ("status-count-albums", totals.albums as u64),
            LibraryTotal::Artists => ("status-count-artists", totals.artists as u64),
            LibraryTotal::Genres => ("status-count-genres", totals.genres as u64),
            LibraryTotal::Time => return group_head::fmt_total(totals.total_ms),
            LibraryTotal::Plays => ("status-count-plays", totals.plays),
        };

        rox_i18n::t!(key, count = count).to_string()
    }
}

fn scope_totals(library: &Entity<Library>, selected: &HashSet<i64>, cx: &App) -> LibraryTotals {
    let Some(projection) = library.read(cx).projection() else {
        return LibraryTotals::default();
    };
    let mut tracks = 0usize;
    let mut live = 0usize;
    let mut total_ms = 0u64;
    let mut plays = 0u64;
    let mut albums: HashSet<(u32, u32)> = HashSet::new();
    let mut artists: HashSet<u32> = HashSet::new();
    let mut genre_syms: HashSet<u32> = HashSet::new();
    for (ix, id) in projection.db_id.iter().enumerate() {
        if projection.is_dead(ix as u32) {
            continue;
        }
        if !selected.is_empty() && !selected.contains(id) {
            continue;
        }
        if !projection.is_browsable(ix as u32) {
            live += 1;
            plays += u64::from(projection.plays[ix].load(Ordering::Relaxed));
            continue;
        }
        tracks += 1;
        total_ms += u64::from(projection.duration_ms[ix]);
        plays += u64::from(projection.plays[ix].load(Ordering::Relaxed));
        albums.insert((projection.album_artist[ix], projection.album[ix]));
        artists.extend(projection.album_artists.held(&projection.album_artist[ix]));
        genre_syms.insert(projection.genre[ix]);
    }

    LibraryTotals {
        tracks,
        albums: albums.len(),
        artists: artists.len(),
        genres: genre_count(genre_syms, &projection.genres.strings),
        total_ms,
        plays,
        live,
    }
}

fn selected_ids(selection: &Entity<Selection>, cx: &App) -> HashSet<i64> {
    selection.read(cx).tracks().iter().copied().collect()
}

pub fn library_tooltip(library: &Entity<Library>, cx: &mut App) -> AnyView {
    let rows = LibraryTotals::of(library, cx).rows();
    cx.new(|_| TotalsTooltip {
        scope: rox_i18n::t!("panel-title-library"),
        rows,
        note: None,
    })
    .into()
}

pub fn selection_tooltip(
    library: &Entity<Library>,
    selection: &Entity<Selection>,
    cx: &mut App,
) -> AnyView {
    let rows = scope_totals(library, &selected_ids(selection, cx), cx).rows();
    cx.new(|_| TotalsTooltip {
        scope: rox_i18n::t!("status-scope-selection"),
        rows,
        note: None,
    })
    .into()
}

pub fn selection_summary(
    library: &Entity<Library>,
    selection: &Entity<Selection>,
    cx: &App,
) -> Option<(usize, Option<u64>)> {
    let selected = selected_ids(selection, cx);
    if selected.is_empty() {
        return None;
    }
    let totals = scope_totals(library, &selected, cx);
    let picked = totals.tracks + totals.live;

    (picked > 0).then_some((picked, (totals.tracks > 0).then_some(totals.total_ms)))
}

struct TotalsTooltip {
    scope: SharedString,
    rows: Vec<(SharedString, SharedString)>,
    /// What a double-click runs.
    note: Option<SharedString>,
}

impl Render for TotalsTooltip {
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
                    .child(self.scope.clone()),
            )
            .children(self.rows.iter().map(|(label, value)| {
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(tokens::SPACE_MD)
                    .text_color(palette::text_secondary())
                    .child(div().min_w_0().truncate().child(label.clone()))
                    .child(div().flex_none().child(value.clone()))
            }))
            .children(self.note.clone())
    }
}

impl PanelSettings for StatusPanel {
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

    fn pages(&self) -> &'static [(&'static str, &'static str)] {
        &[("Layout", icons::ALIGN_LEFT)]
    }

    fn page_body(
        &mut self,
        _page: &'static str,
        q: &Query,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageBody {
        PageBody::new().section(Section::bare(q, |rows| {
            align_rows(
                rows,
                self.config.align,
                |this: &mut Self, align, cx| {
                    this.config.align = align;
                    cx.notify();
                },
                cx,
            )
            .block(
                "status-readouts",
                &["order", "reorder", "hide", "show"],
                panel::arrange_editor_with_actions(
                    "status-items",
                    ITEMS,
                    &self.config.items,
                    ActionSlots {
                        slot: StatusItem::action_slot,
                        actions: |this: &mut Self| &mut this.config.piece_actions,
                        window: |this| this.window,
                    },
                    &self.config.piece_actions,
                    |this: &mut Self, items, cx| {
                        this.config.items = items;
                        cx.notify();
                    },
                    cx,
                ),
            )
        }))
    }
}

impl Render for StatusPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.window = Some(window.window_handle());

        let chrome = self.config.chrome.clone();
        panel::themed(&chrome, || self.body(cx))
    }
}

impl StatusPanel {
    fn body(&mut self, cx: &mut Context<Self>) -> Div {
        self.compute_totals(cx);
        let root = div()
            .size_full()
            .bg(palette::bg_root())
            .flex()
            .items_center()
            .map(|d| justify(d, self.config.align))
            .gap(tokens::SPACE_SM)
            .px(tokens::SPACE_MD);

        let Some(totals) = self
            .totals
            .as_ref()
            .filter(|t| t.tracks > 0 || (t.selection && t.live > 0))
        else {
            return root;
        };

        let live_only = totals.selection && totals.tracks == 0;
        let press = |item: StatusItem| self.config.piece_actions.press(item.action_slot()?);
        let stat = |item: StatusItem, text: SharedString| {
            let stat = div()
                .min_w_0()
                .truncate()
                .text_color(palette::text_muted())
                .child(text);

            match item.action_slot().zip(press(item)) {
                Some((slot, press)) => press.apply(slot.name, stat),
                None => stat.into_any_element(),
            }
        };
        let weak = cx.entity().downgrade();
        let pieces: Vec<AnyElement> = self
            .config
            .items
            .iter()
            .filter(|item| !(live_only && matches!(item, StatusItem::Time)))
            .map(|item| match item {
                StatusItem::Count => {
                    let label = match (totals.selection, totals.tracks) {
                        (true, n) => totals.selection_label.clone().unwrap_or_else(|| {
                            let picked = (n + totals.live) as u64;
                            rox_i18n::t!("status-count-selected", count = picked).to_string()
                        }),
                        (false, n) => {
                            rox_i18n::t!("status-count-tracks", count = n as u64).to_string()
                        }
                    };
                    let scope = if totals.selection {
                        rox_i18n::t!("status-scope-selection")
                    } else {
                        rox_i18n::t!("panel-title-library")
                    };
                    let weak = weak.clone();
                    let press = press(*item);
                    let note = press.as_ref().map(|press| press.tip.clone());
                    div()
                        .id("status-count")
                        .min_w_0()
                        .truncate()
                        .child(label)
                        .tooltip(move |_window, cx| {
                            let rows = weak
                                .upgrade()
                                .map(|this| this.read(cx).tooltip_rows())
                                .unwrap_or_default();
                            let scope = scope.clone();
                            let note = note.clone();
                            cx.new(|_| TotalsTooltip { scope, rows, note }).into()
                        })
                        .map(|count| match &press {
                            Some(press) => press.listen(count),
                            None => count,
                        })
                        .into_any_element()
                }
                StatusItem::Time => stat(*item, group_head::fmt_total(totals.total_ms).into()),
                StatusItem::Albums => stat(
                    *item,
                    rox_i18n::t!("status-count-albums", count = totals.albums as u64),
                ),
                StatusItem::Artists => stat(
                    *item,
                    rox_i18n::t!("status-count-artists", count = totals.artists as u64),
                ),
                StatusItem::Plays => stat(
                    *item,
                    rox_i18n::t!("status-count-plays", count = totals.plays),
                ),
                StatusItem::Spacer(length) => panel::spacer(*length).into_any_element(),
                StatusItem::Divider(style) => {
                    panel::divider(*style, panel::bar_height(1.0)).into_any_element()
                }
            })
            .collect();
        root.children(pieces)
    }
}

transport_panel!(
    StatusPanel,
    "status",
    rox_i18n::t!("status-title"),
    min_w = |_: &StatusPanel| px(96.),
    min_h = |_: &StatusPanel| palette::scaled_px(16.)
);

#[cfg(test)]
mod tests {
    use super::{DividerStyle, GapLength, StatusConfig, StatusItem};

    #[test]
    fn missing_items_default_to_count_and_time() {
        let config: StatusConfig = serde_json::from_str("{}").unwrap();
        assert!(config.items == vec![StatusItem::Count, StatusItem::Time]);
    }

    #[test]
    fn item_lists_read_ordered_and_deduped() {
        let config: StatusConfig =
            serde_json::from_str(r#"{"items": ["plays", "spacer", "count", "plays"]}"#).unwrap();
        assert!(
            config.items
                == vec![
                    StatusItem::Plays,
                    StatusItem::Spacer(GapLength::Stretch),
                    StatusItem::Count
                ]
        );

        let saved = serde_json::to_value(&config).unwrap();
        let back: StatusConfig = serde_json::from_value(saved).unwrap();
        assert!(back.items == config.items);
    }

    #[test]
    fn spacers_and_dividers_load_every_saved_form() {
        let saved = serde_json::json!([
            "spacer",
            { "item": "spacer", "variant": "small" },
            "divider",
            { "item": "divider", "variant": "large" },
            { "item": "divider", "variant": "bar" },
        ]);
        let config: StatusConfig =
            serde_json::from_value(serde_json::json!({ "items": saved.clone() })).unwrap();
        assert!(
            config.items
                == vec![
                    StatusItem::Spacer(GapLength::Stretch),
                    StatusItem::Spacer(GapLength::Small),
                    StatusItem::Divider(DividerStyle::Stretch),
                    StatusItem::Divider(DividerStyle::Large),
                    StatusItem::Divider(DividerStyle::Bar),
                ]
        );
        assert_eq!(serde_json::to_value(&config).unwrap()["items"], saved);
    }

    #[test]
    fn a_piece_saves_its_action_under_its_own_name() {
        for spec in super::ITEMS {
            if let Some(slot) = spec.value.action_slot() {
                let saved = serde_json::to_value(spec.value).unwrap();
                assert_eq!(saved.as_str(), Some(slot.name));
            }
        }
    }
}
