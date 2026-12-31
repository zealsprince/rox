use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

use rayon::prelude::*;

use gpui::{
    App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, KeyDownEvent, MouseButton,
    MouseDownEvent, Pixels, ScrollStrategy, SharedString, Subscription, UniformListScrollHandle,
    WeakEntity, Window, canvas, div, prelude::*, px, svg, uniform_list,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem};
use gpui_component::scroll::Scrollbar;
use gpui_component::{Icon, Sizable};
use rox_dock::{Panel, PanelEvent, TabPanel};
use rox_library::extra_tags::ExtraTag;
use rox_library::order::{Cut, Index, Kind, Order, Units};
use rox_library::projection::{FilterField, FilterSet, Projection, SortKey, SymTable};
use rox_library::text_tags::{SHOWN, TextTag};
use rox_panel_api::actions::{TypeAheadNext, TypeAheadPrev};
use rox_panel_api::order::{Holding, OrderControl, PreviewValue};
use rox_panel_kit::config::is_true;
use serde::{Deserialize, Serialize};

use crate::assets::icons;
use crate::catalog::LibraryEvent;
use crate::design::{palette, tokens};
use crate::panel::{self, AppState, PanelChrome, PanelSettings, Query, Section};
use crate::panel_settings;
use crate::query::shared_query::SharedQueryEvent;
use crate::track_ui::track_columns::{self, Choice, ColumnGroup};

const ROW_H: f32 = 26.;

const VALUE_CAP: usize = 5000;

/// How wide a column has to be for its order button to name the order.
const NAMED_ORDER_W: Pixels = px(170.);

const COUNT_CHUNK: usize = 256 * 1024;

const REBUILD_DEBOUNCE: Duration = Duration::from_millis(100);

const TYPE_AHEAD: Duration = Duration::from_millis(1000);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColumnKind {
    Artist,
    AlbumArtist,
    Album,
    Genre,
    Year,
    Source,
    Comment,
    Composer,
    OriginalYear,
    ReleaseType,
    Label,
    Media,
    ReleaseCountry,
    Work,
    Grouping,
    Conductor,
    Lyricist,
    Arranger,
    Remixer,
    /// A tag with no projection column. `SavedFilter` writes these apart from the others: one
    /// kind a build can't read fails the whole panel's config.
    #[serde(skip)]
    Extra(ExtraTag),
}

/// The `ColumnKind`s of the shown text tags, as a pattern.
macro_rules! text_columns {
    () => {
        ColumnKind::ReleaseType
            | ColumnKind::Label
            | ColumnKind::Media
            | ColumnKind::ReleaseCountry
            | ColumnKind::Work
            | ColumnKind::Grouping
            | ColumnKind::Conductor
            | ColumnKind::Lyricist
            | ColumnKind::Arranger
            | ColumnKind::Remixer
    };
}

impl ColumnKind {
    /// One column per tag in `TextTag::SHOWN`, in its order.
    pub const TEXTS: [ColumnKind; SHOWN] = [
        ColumnKind::ReleaseType,
        ColumnKind::Label,
        ColumnKind::Media,
        ColumnKind::ReleaseCountry,
        ColumnKind::Work,
        ColumnKind::Grouping,
        ColumnKind::Conductor,
        ColumnKind::Lyricist,
        ColumnKind::Arranger,
        ColumnKind::Remixer,
    ];

    const NAMED: [ColumnKind; 9] = [
        ColumnKind::Artist,
        ColumnKind::AlbumArtist,
        ColumnKind::Album,
        ColumnKind::Genre,
        ColumnKind::Year,
        ColumnKind::OriginalYear,
        ColumnKind::Source,
        ColumnKind::Comment,
        ColumnKind::Composer,
    ];

    pub const ALL: [ColumnKind; 9 + SHOWN] = {
        let mut all = [ColumnKind::Artist; 9 + SHOWN];
        let mut at = 0;
        while at < all.len() {
            all[at] = match at < Self::NAMED.len() {
                true => Self::NAMED[at],
                false => Self::TEXTS[at - Self::NAMED.len()],
            };
            at += 1;
        }
        all
    };

    /// Every kind a column can be: the built-in ones, the stored text tags, the library's custom
    /// tags, and any of `shown` whose tag no track has.
    fn offered(library: Option<&Projection>, shown: &[ColumnKind]) -> Vec<ColumnKind> {
        let stored = TextTag::STORED.into_iter().filter_map(ExtraTag::of_text);
        let custom = library
            .map(|library| library.extras().custom())
            .unwrap_or_default()
            .into_iter()
            .map(ExtraTag::Custom);

        let mut all: Vec<ColumnKind> = Self::ALL
            .into_iter()
            .chain(stored.chain(custom).map(ColumnKind::Extra))
            .collect();
        for &kind in shown {
            if !all.contains(&kind) {
                all.push(kind);
            }
        }

        all
    }

    fn text(self) -> Option<TextTag> {
        let at = Self::TEXTS.iter().position(|&kind| kind == self)?;
        Some(TextTag::SHOWN[at])
    }

    fn label(self) -> SharedString {
        let key = match self {
            ColumnKind::Artist => "filter-field-artist",
            ColumnKind::AlbumArtist => "filter-field-album-artist",
            ColumnKind::Album => "filter-field-album",
            ColumnKind::Genre => "filter-field-genre",
            ColumnKind::Year => "filter-field-year",
            ColumnKind::Source => "filter-field-source",
            ColumnKind::Comment => "filter-field-comment",
            ColumnKind::Composer => "tags-field-composer",
            ColumnKind::OriginalYear => "head-piece-original-year",

            text_columns!() => {
                return self
                    .text()
                    .map(rox_panel_api::order::text_label)
                    .unwrap_or_default();
            }

            ColumnKind::Extra(tag) => return rox_panel_api::order::extra_label(tag),
        };

        rox_i18n::t_static(key).into()
    }

    fn group(self) -> ColumnGroup {
        match self {
            ColumnKind::Artist
            | ColumnKind::AlbumArtist
            | ColumnKind::Album
            | ColumnKind::Genre
            | ColumnKind::Year
            | ColumnKind::Comment => ColumnGroup::Basics,

            ColumnKind::OriginalYear => ColumnGroup::Release,

            ColumnKind::Composer => ColumnGroup::Classical,

            ColumnKind::Source => ColumnGroup::File,

            text_columns!() => self
                .text()
                .map_or(ColumnGroup::Basics, ColumnGroup::of_text),

            ColumnKind::Extra(ExtraTag::Stored(tag)) => ColumnGroup::of_text(tag),

            ColumnKind::Extra(ExtraTag::Custom(_)) => ColumnGroup::Custom,
        }
    }

    fn field(self) -> FilterField {
        match self {
            ColumnKind::Artist => FilterField::Artist,
            ColumnKind::AlbumArtist => FilterField::AlbumArtist,
            ColumnKind::Album => FilterField::Album,
            ColumnKind::Genre => FilterField::Genre,
            ColumnKind::Year => FilterField::Year,
            ColumnKind::Source => FilterField::Source,
            ColumnKind::Comment => FilterField::Comment,
            ColumnKind::Composer => FilterField::Composer,
            ColumnKind::OriginalYear => FilterField::OriginalYear,
            text_columns!() => self
                .text()
                .and_then(FilterField::of_text)
                .expect("each text column names a shown tag"),
            ColumnKind::Extra(tag) => FilterField::Extra(tag),
        }
    }

    /// The kind of list whose orders the column offers, and the cut whose units carry the
    /// column's values. Source and comment have no order and list by name.
    fn sorted_as(self) -> Option<(Kind, Cut)> {
        match self {
            ColumnKind::Artist => Some((Kind::Artist, Cut::TrackArtist)),
            ColumnKind::AlbumArtist => Some((Kind::Artist, Cut::Artist)),
            ColumnKind::Album => Some((Kind::Album, Cut::Album)),
            ColumnKind::Genre => Some((Kind::Genre, Cut::GenreTerm)),
            ColumnKind::Year => Some((Kind::Year, Cut::Year)),
            ColumnKind::Composer => Some((Kind::Composer, Cut::Composer)),
            ColumnKind::OriginalYear => Some((Kind::OriginalYear, Cut::OriginalYear)),
            text_columns!() => {
                let tag = self.text()?;
                Some((Kind::of_text(tag)?, Cut::Text(tag)))
            }
            ColumnKind::Extra(tag) => Some((Kind::Extra(tag), Cut::Extra(tag))),
            ColumnKind::Source | ColumnKind::Comment => None,
        }
    }

    /// The column's order until another is picked: by name, a year's being the year. The
    /// base order of albums goes by their artist, so the album column names its own.
    fn by_name(self) -> Order {
        match self {
            ColumnKind::Album => Order::by(SortKey::Album, false),
            _ => Order::default(),
        }
    }
}

/// What the number beside a value counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CountOf {
    #[default]
    Tracks,
    Albums,
}

impl CountOf {
    fn options() -> [(SharedString, CountOf); 2] {
        [
            (rox_i18n::t!("order-key-tracks"), CountOf::Tracks),
            (rox_i18n::t!("order-key-albums"), CountOf::Albums),
        ]
    }

    fn is_tracks(&self) -> bool {
        *self == CountOf::Tracks
    }

    /// What a column of `kind` counts. An album's own number stays its tracks, since its
    /// albums would nearly always be one.
    fn in_column(self, kind: ColumnKind) -> Self {
        match kind {
            ColumnKind::Album => CountOf::Tracks,
            _ => self,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(from = "SavedFilter", into = "SavedFilter")]
pub struct FilterConfig {
    pub chrome: PanelChrome,
    pub columns: Vec<ColumnKind>,
    /// The order of each kind's column, for a kind that isn't listed by name.
    pub orders: BTreeMap<ColumnKind, Order>,
    /// Whether the add button shows beside the columns. A panel with no column always has one.
    pub add_button: bool,
    pub count: CountOf,
}

/// A `FilterConfig` as it's saved, with the columns of extra tags in fields of their own. A
/// build that doesn't know the fields, or one of the tags, keeps every other column.
#[derive(Serialize, Deserialize)]
#[serde(default)]
struct SavedFilter {
    #[serde(flatten)]
    chrome: PanelChrome,
    columns: Vec<ColumnKind>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    orders: BTreeMap<ColumnKind, Order>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    extra_columns: Vec<ExtraColumn>,
    /// By the tag's key.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    extra_orders: BTreeMap<String, Order>,
    #[serde(skip_serializing_if = "is_true")]
    add_button: bool,
    #[serde(skip_serializing_if = "CountOf::is_tracks")]
    count: CountOf,
}

/// A column of an extra tag, and its place among all the columns.
#[derive(Serialize, Deserialize)]
struct ExtraColumn {
    at: usize,
    tag: String,
}

impl Default for SavedFilter {
    fn default() -> Self {
        FilterConfig::default().into()
    }
}

impl From<SavedFilter> for FilterConfig {
    fn from(saved: SavedFilter) -> Self {
        let SavedFilter {
            chrome,
            mut columns,
            mut orders,
            mut extra_columns,
            extra_orders,
            add_button,
            count,
        } = saved;

        // From the left, so each goes in with every column before it in place.
        extra_columns.sort_by_key(|column| column.at);
        for ExtraColumn { at, tag } in extra_columns {
            if let Some(tag) = ExtraTag::of_key(&tag) {
                columns.insert(at.min(columns.len()), ColumnKind::Extra(tag));
            }
        }

        orders.extend(
            extra_orders.into_iter().filter_map(|(tag, order)| {
                Some((ColumnKind::Extra(ExtraTag::of_key(&tag)?), order))
            }),
        );

        FilterConfig {
            chrome,
            columns,
            orders,
            add_button,
            count,
        }
    }
}

impl From<FilterConfig> for SavedFilter {
    fn from(config: FilterConfig) -> Self {
        let mut saved = SavedFilter {
            chrome: config.chrome,
            columns: Vec::new(),
            orders: BTreeMap::new(),
            extra_columns: Vec::new(),
            extra_orders: BTreeMap::new(),
            add_button: config.add_button,
            count: config.count,
        };

        for (at, kind) in config.columns.into_iter().enumerate() {
            match kind {
                ColumnKind::Extra(tag) => saved.extra_columns.push(ExtraColumn {
                    at,
                    tag: tag.key().to_string(),
                }),

                kind => saved.columns.push(kind),
            }
        }

        for (kind, order) in config.orders {
            match kind {
                ColumnKind::Extra(tag) => {
                    saved.extra_orders.insert(tag.key().to_string(), order);
                }

                kind => {
                    saved.orders.insert(kind, order);
                }
            }
        }

        saved
    }
}

impl Default for FilterConfig {
    fn default() -> Self {
        FilterConfig {
            chrome: PanelChrome::default(),
            columns: vec![ColumnKind::Artist, ColumnKind::Album],
            orders: BTreeMap::new(),
            add_button: true,
            count: CountOf::Tracks,
        }
    }
}

impl FilterConfig {
    fn order(&self, kind: ColumnKind) -> Order {
        self.orders
            .get(&kind)
            .cloned()
            .unwrap_or_else(|| kind.by_name())
    }

    fn set_order(&mut self, kind: ColumnKind, order: Order) {
        if order == kind.by_name() {
            self.orders.remove(&kind);
        } else {
            self.orders.insert(kind, order);
        }
    }

    /// Whether one of its columns lists things of `kind`.
    pub fn keeps(&self, kind: Kind) -> bool {
        self.columns
            .iter()
            .any(|column| column.sorted_as().is_some_and(|(of, _)| of == kind))
    }

    /// The config with `order` for each of its columns of `kind`.
    pub fn ordered(mut self, kind: Kind, order: &Order) -> Self {
        for column in self.columns.clone() {
            if column.sorted_as().is_some_and(|(of, _)| of == kind) {
                self.set_order(column, order.clone());
            }
        }

        self
    }
}

struct Value {
    label: SharedString,
    value: String,
    /// Its tracks. The cap and a sort by tracks go by them, whatever the number shows.
    count: u32,
    /// Its albums, where the column counts those.
    albums: Option<u32>,
    selected: bool,
    /// What the value shows in place of its count while its column is sorted by a figure.
    figure: Option<Figure>,
}

impl Value {
    fn shown_count(&self) -> u32 {
        self.albums.unwrap_or(self.count)
    }
}

/// A value's figure under the key its column is sorted by. One with nothing there shows
/// the mark a jump rail gives it.
#[derive(Clone, Debug, PartialEq)]
enum Figure {
    Of(rox_library::order::Value),
    Unrated,
    Unknown,
}

impl Figure {
    fn draw(&self) -> gpui::AnyElement {
        match self {
            Figure::Of(value) => PreviewValue::of(Some(value)).draw(),

            Figure::Unrated => "-".into_any_element(),

            Figure::Unknown => "?".into_any_element(),
        }
    }
}

#[derive(Clone)]
struct ColumnDrag {
    from: usize,
    label: SharedString,
}

struct ColumnDragPreview {
    label: SharedString,
}

impl Render for ColumnDragPreview {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(tokens::SPACE_SM)
            .py(tokens::SPACE_XS)
            .rounded(tokens::RADIUS)
            .bg(palette::bg_control())
            .text_color(palette::text())
            .child(self.label.clone())
    }
}

pub struct FilterPanel {
    state: AppState,
    config: FilterConfig,
    columns: Vec<Vec<Value>>,
    over_cap: Vec<usize>,
    pending: Vec<bool>,
    rebuild_gen: u64,
    applied_text: String,
    scrolls: Vec<UniformListScrollHandle>,
    /// A control for each kind of column shown so far that has orders.
    controls: Vec<(ColumnKind, Entity<OrderControl>)>,
    /// How wide the columns last drew, all of them together.
    width: Option<Pixels>,
    active_col: usize,
    cursor: Option<usize>,
    type_ahead: String,
    type_ahead_at: Option<Instant>,
    focus: FocusHandle,
    tab_panel: Option<WeakEntity<TabPanel>>,
    _library_changed: Subscription,
    _query_changed: Subscription,
    _type_ahead_blur: Subscription,
}

impl FilterPanel {
    pub fn new(
        state: AppState,
        config: FilterConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let _library_changed = cx.subscribe(
            &state.library,
            |this: &mut Self, _, event: &LibraryEvent, cx| {
                if matches!(event, LibraryEvent::Updated) {
                    this.refresh(cx);
                }
            },
        );

        let _query_changed = cx.subscribe(
            &state.query,
            |this: &mut Self, query, _: &SharedQueryEvent, cx| {
                let typed = query.read(cx).text() != this.applied_text;
                this.schedule_refresh(typed, cx);
            },
        );
        let focus = cx.focus_handle().tab_stop(true);
        let panel = cx.weak_entity();
        let _type_ahead_blur = window.on_focus_out(&focus, cx, move |_, _, cx| {
            panel
                .update(cx, |this: &mut FilterPanel, cx| {
                    this.clear_type_ahead(cx);
                })
                .ok();
        });

        rox_panel_api::order::enlist_holding(cx);

        let mut this = FilterPanel {
            state,
            config,
            columns: Vec::new(),
            over_cap: Vec::new(),
            pending: Vec::new(),
            rebuild_gen: 0,
            applied_text: String::new(),
            scrolls: Vec::new(),
            controls: Vec::new(),
            width: None,
            active_col: 0,
            cursor: None,
            type_ahead: String::new(),
            type_ahead_at: None,
            focus,
            tab_panel: None,
            _library_changed,
            _query_changed,
            _type_ahead_blur,
        };
        this.refresh(cx);
        this
    }

    fn on_panel_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        if keystroke.modifiers.control || keystroke.modifiers.platform || keystroke.modifiers.alt {
            return;
        }
        match keystroke.key.as_str() {
            "escape" => {
                self.clear_type_ahead(cx);
            }
            "up" => self.move_cursor(-1, cx),
            "down" => self.move_cursor(1, cx),
            "home" => self.set_cursor(0, cx),
            "end" => {
                let last = self.active_len().saturating_sub(1);
                self.set_cursor(last, cx);
            }
            "enter" => {
                if let Some(ix) = self.cursor
                    && let Some(value) = self.value_at(self.active_col, ix)
                {
                    self.toggle(self.active_col, value, cx);
                }
            }
            _ => {
                let Some(text) = &keystroke.key_char else {
                    return;
                };

                let phrase_live =
                    !self.type_ahead.is_empty() && panel::type_ahead_live(self.type_ahead_at);
                if !phrase_live && text == " " {
                    return;
                }
                // Stop it so it doesn't also fire the workspace's space-bound TogglePlayback.
                cx.stop_propagation();
                self.type_to(text.clone(), cx);
            }
        }
    }

    fn type_to(&mut self, text: String, cx: &mut Context<Self>) {
        let now = Instant::now();
        let grown = self
            .type_ahead_at
            .is_some_and(|at| now.duration_since(at) < TYPE_AHEAD);
        if grown {
            self.type_ahead.push_str(&text);
        } else {
            self.type_ahead = text;
        }
        self.type_ahead_at = Some(now);

        panel::type_ahead_fade(cx);
        cx.notify();
        let Some(values) = self.columns.get(self.active_col) else {
            return;
        };
        let needle = self.type_ahead.to_lowercase();

        let start = match self.cursor {
            Some(ix) if grown => ix,
            Some(ix) => ix + 1,
            None => 0,
        };
        let len = values.len();
        let hit = (0..len)
            .map(|off| (start + off) % len)
            .find(|&ix| panel::type_ahead_hit(&values[ix].label.to_lowercase(), &needle));
        if let Some(ix) = hit {
            self.set_cursor(ix, cx);
        }
    }

    fn clear_type_ahead(&mut self, cx: &mut Context<Self>) -> bool {
        if self.type_ahead.is_empty() {
            return false;
        }
        self.type_ahead.clear();
        self.type_ahead_at = None;
        cx.notify();
        true
    }

    fn type_step(&mut self, back: bool, cx: &mut Context<Self>) {
        if self.type_ahead.is_empty() {
            return;
        }
        if self.active_len() == 0 {
            return;
        }
        cx.notify();
        let needle = self.type_ahead.to_lowercase();
        let hit = {
            let values = &self.columns[self.active_col];
            panel::type_ahead_scan(values.len(), self.cursor, back)
                .find(|&ix| panel::type_ahead_hit(&values[ix].label.to_lowercase(), &needle))
        };
        if let Some(ix) = hit {
            self.set_cursor(ix, cx);
        }
    }

    fn active_len(&self) -> usize {
        self.columns.get(self.active_col).map(Vec::len).unwrap_or(0)
    }

    fn value_at(&self, col: usize, ix: usize) -> Option<String> {
        self.columns.get(col)?.get(ix).map(|v| v.value.clone())
    }

    fn move_cursor(&mut self, delta: isize, cx: &mut Context<Self>) {
        let len = self.active_len();
        if len == 0 {
            return;
        }
        let ix = match self.cursor {
            None if delta >= 0 => 0,
            None => len - 1,
            Some(cursor) => (cursor as isize + delta).clamp(0, len as isize - 1) as usize,
        };
        self.set_cursor(ix, cx);
    }

    fn set_cursor(&mut self, ix: usize, cx: &mut Context<Self>) {
        if ix >= self.active_len() {
            return;
        }
        self.cursor = Some(ix);
        if let Some(scroll) = self.scrolls.get(self.active_col) {
            scroll.scroll_to_item(ix, ScrollStrategy::Center);
        }
        cx.notify();
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.schedule_refresh(false, cx);
    }

    fn schedule_refresh(&mut self, debounce: bool, cx: &mut Context<Self>) {
        let (text, filter) = {
            let query = self.state.query.read(cx);
            (query.text().to_string(), query.filter().clone())
        };
        self.rebuild_gen += 1;
        let generation = self.rebuild_gen;
        self.applied_text = text.clone();
        let kinds = self.config.columns.clone();
        let count = self.config.count;
        let orders: Vec<Order> = kinds.iter().map(|&kind| self.config.order(kind)).collect();
        self.make_controls(cx);

        self.scrolls
            .resize_with(kinds.len(), UniformListScrollHandle::new);
        self.columns.resize_with(kinds.len(), Vec::new);
        self.over_cap.resize(kinds.len(), 0);
        self.pending.resize(kinds.len(), true);
        let index = self.state.library.read(cx).index();
        let Some(projection) = self.state.library.read(cx).projection().cloned() else {
            self.columns = kinds.iter().map(|_| Vec::new()).collect();
            self.over_cap = kinds.iter().map(|_| 0).collect();
            self.pending = kinds.iter().map(|_| false).collect();
            self.clamp_cursor();
            cx.notify();
            return;
        };
        cx.spawn(async move |this, cx| {
            if debounce {
                cx.background_executor().timer(REBUILD_DEBOUNCE).await;
                let live = this
                    .update(cx, |this, _| this.rebuild_gen == generation)
                    .unwrap_or(false);
                if !live {
                    return;
                }
            }
            let built = cx
                .background_executor()
                .spawn(async move {
                    let mut built = build_columns(&projection, &kinds, &text, &filter, count);
                    if let Some(index) = &index {
                        order_columns(&projection, index, &kinds, &orders, &mut built);
                    }

                    built
                })
                .await;
            this.update(cx, |this, cx| {
                if this.rebuild_gen != generation {
                    return;
                }
                let (columns, over_cap): (Vec<_>, Vec<_>) = built.into_iter().unzip();
                this.pending = columns.iter().map(|_| false).collect();
                this.columns = columns;
                this.over_cap = over_cap;
                this.clamp_cursor();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn make_controls(&mut self, cx: &mut Context<Self>) {
        for &kind in &self.config.columns {
            let Some((of, cut)) = kind.sorted_as() else {
                continue;
            };
            if self.controls.iter().any(|(made, _)| *made == kind) {
                continue;
            }

            let library = self.state.library.clone();
            let control = cx.new(|cx| OrderControl::new(of, Some(cut), library, cx));
            self.controls.push((kind, control));
        }
    }

    fn clamp_cursor(&mut self) {
        let cols = self.config.columns.len();
        if cols == 0 {
            self.active_col = 0;
            self.cursor = None;
            return;
        }
        self.active_col = self.active_col.min(cols - 1);
        if self.cursor.is_some_and(|ix| ix >= self.active_len()) {
            self.cursor = None;
        }
    }

    fn toggle(&mut self, col: usize, value: String, cx: &mut Context<Self>) {
        if self.pending.get(col).copied().unwrap_or(false) {
            return;
        }
        let Some(&kind) = self.config.columns.get(col) else {
            return;
        };
        self.state.query.clone().update(cx, |query, cx| {
            let mut filter = query.filter().clone();
            filter.toggle(kind.field(), &value);
            query.set_filter(filter, cx);
        });
    }

    fn clear_column(&mut self, col: usize, cx: &mut Context<Self>) {
        let Some(&kind) = self.config.columns.get(col) else {
            return;
        };
        self.state.query.clone().update(cx, |query, cx| {
            let mut filter = query.filter().clone();
            if filter.values(kind.field()).is_empty() {
                return;
            }
            filter.clear(kind.field());
            query.set_filter(filter, cx);
        });
    }

    fn clear_all(&mut self, cx: &mut Context<Self>) {
        self.state.query.clone().update(cx, |query, cx| {
            query.set_filter(FilterSet::default(), cx);
        });
    }

    fn toggle_kind(&mut self, kind: ColumnKind, cx: &mut Context<Self>) {
        if !self.config.columns.contains(&kind) {
            self.add_column(kind, cx);
            return;
        }
        for col in (0..self.config.columns.len()).rev() {
            if self.config.columns[col] == kind {
                self.detach_column(col);
            }
        }
        self.drop_picks_if_unused(kind, cx);
        self.clamp_cursor();
        self.refresh(cx);
    }

    fn set_kind(&mut self, col: usize, kind: ColumnKind, cx: &mut Context<Self>) {
        if self.config.columns.get(col) == Some(&kind) {
            return;
        }
        let Some(slot) = self.config.columns.get_mut(col) else {
            return;
        };
        let old = std::mem::replace(slot, kind);

        if let Some(values) = self.columns.get_mut(col) {
            values.clear();
        }
        if let Some(over) = self.over_cap.get_mut(col) {
            *over = 0;
        }
        if let Some(pending) = self.pending.get_mut(col) {
            *pending = true;
        }
        self.drop_picks_if_unused(old, cx);
        self.clamp_cursor();
        self.refresh(cx);
    }

    fn remove_column(&mut self, col: usize, cx: &mut Context<Self>) {
        let Some(old) = self.detach_column(col) else {
            return;
        };
        self.drop_picks_if_unused(old, cx);
        self.clamp_cursor();
        self.refresh(cx);
    }

    fn add_column(&mut self, kind: ColumnKind, cx: &mut Context<Self>) {
        self.config.columns.push(kind);
        self.columns.push(Vec::new());
        self.over_cap.push(0);
        self.pending.push(true);
        self.scrolls.push(UniformListScrollHandle::new());
        self.refresh(cx);
    }

    fn move_column(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        let len = self.config.columns.len();
        if from >= len || to >= len || from == to {
            return;
        }
        let kind = self.config.columns.remove(from);

        let dest = to.min(self.config.columns.len());
        self.config.columns.insert(dest, kind);
        move_slot(&mut self.columns, from, dest);
        move_slot(&mut self.over_cap, from, dest);
        move_slot(&mut self.pending, from, dest);
        move_slot(&mut self.scrolls, from, dest);

        if self.active_col == from {
            self.active_col = dest;
        } else if from < self.active_col && self.active_col <= dest {
            self.active_col -= 1;
        } else if dest <= self.active_col && self.active_col < from {
            self.active_col += 1;
        }
        self.refresh(cx);
    }

    fn detach_column(&mut self, col: usize) -> Option<ColumnKind> {
        if col >= self.config.columns.len() {
            return None;
        }
        let old = self.config.columns.remove(col);
        remove_slot(&mut self.columns, col);
        remove_slot(&mut self.over_cap, col);
        remove_slot(&mut self.pending, col);
        remove_slot(&mut self.scrolls, col);
        if col < self.active_col {
            self.active_col -= 1;
        } else if col == self.active_col {
            self.cursor = None;
        }
        Some(old)
    }

    fn drop_picks_if_unused(&mut self, kind: ColumnKind, cx: &mut Context<Self>) {
        if self.config.columns.contains(&kind) {
            return;
        }
        self.state.query.clone().update(cx, |query, cx| {
            let mut filter = query.filter().clone();
            if filter.values(kind.field()).is_empty() {
                return;
            }
            filter.clear(kind.field());
            query.set_filter(filter, cx);
        });
    }

    fn set_count(&mut self, count: CountOf, cx: &mut Context<Self>) {
        if self.config.count == count {
            return;
        }

        self.config.count = count;
        panel::refresh_tab_panel(&self.tab_panel, cx);
        self.refresh(cx);
    }

    fn set_column_order(&mut self, kind: ColumnKind, order: Order, cx: &mut Context<Self>) {
        if self.config.order(kind) == order {
            return;
        }

        self.config.set_order(kind, order);
        panel::refresh_tab_panel(&self.tab_panel, cx);
        self.refresh(cx);
    }

    /// The button that opens a column's orders, for a kind that has any.
    fn order_button(
        &self,
        kind: ColumnKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let (_, control) = self.controls.iter().find(|(of, _)| *of == kind)?;
        let order = self.config.order(kind);

        // A column by name says what it sorts by in its own label. A narrow one has no
        // room to name another order, so the arrow stands alone.
        let shown = self.config.columns.len().max(1) as f32;
        let wide = self
            .width
            .is_some_and(|width| width / shown >= NAMED_ORDER_W);

        Some(rox_panel_api::order::column_button(
            control,
            order,
            kind.by_name(),
            wide,
            move |this: &mut Self, order, cx| this.set_column_order(kind, order, cx),
            window,
            cx,
        ))
    }

    fn header(
        &self,
        col: usize,
        kind: ColumnKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let order = self.order_button(kind, window, cx);
        let weak = cx.entity().downgrade();
        let picked = !self
            .state
            .query
            .read(cx)
            .filter()
            .values(kind.field())
            .is_empty();
        let drag = ColumnDrag {
            from: col,
            label: kind.label(),
        };
        div()
            .id(("filter-header", col))
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .pr(tokens::SPACE_XS)
            .py(tokens::SPACE_XS)
            .border_b_1()
            .border_color(palette::border())
            .drag_over::<ColumnDrag>(|style, _, _, _| {
                style.bg(palette::alpha(palette::accent(), 0x1a))
            })
            .on_drop(cx.listener(move |this, drag: &ColumnDrag, _, cx| {
                this.move_column(drag.from, col, cx);
            }))
            .child(
                // The button never shrinks, so a long tag's name is cut off here.
                div().flex().flex_1().min_w_0().overflow_hidden().child(
                    Button::new(("filter-kind", col))
                        .label(kind.label())
                        .small()
                        .ghost()
                        .flex_1()
                        .justify_start()
                        .px(tokens::SPACE_SM)
                        .dropdown_menu(move |mut menu, window, cx| {
                            if let Some(panel) = weak.upgrade() {
                                let choices = kind_choices(
                                    panel.read(cx).kinds(cx),
                                    move |this, pick| this.config.columns.get(col) == Some(&pick),
                                    move |this, pick, cx| this.set_kind(col, pick, cx),
                                );
                                menu = track_columns::group_submenus(
                                    menu, choices, &panel, window, cx,
                                );
                            }
                            let clear = weak.clone();
                            let remove = weak.clone();
                            menu.separator()
                                .item(
                                    PopupMenuItem::new(rox_i18n::t!("filter-clear-selection"))
                                        .icon(Icon::default().path(icons::CLOSE))
                                        .disabled(!picked)
                                        .on_click(move |_, _, cx| {
                                            let Some(this) = clear.upgrade() else { return };
                                            this.update(cx, |this, cx| this.clear_column(col, cx));
                                        }),
                                )
                                .item(
                                    PopupMenuItem::new(rox_i18n::t!("filter-remove-column"))
                                        .icon(Icon::default().path(icons::TRASH))
                                        .on_click(move |_, _, cx| {
                                            let Some(this) = remove.upgrade() else { return };
                                            this.update(cx, |this, cx| this.remove_column(col, cx));
                                        }),
                                )
                        }),
                ),
            )
            .children(order)
            .child(
                div()
                    .id(("filter-grip", col))
                    .flex_none()
                    .flex()
                    .items_center()
                    .cursor_grab()
                    .text_color(palette::text_faint())
                    .hover(|d| d.text_color(palette::text_muted()))
                    .on_drag(drag, |drag, _pos, _window, cx| {
                        cx.new(|_| ColumnDragPreview {
                            label: drag.label.clone(),
                        })
                    })
                    .child(svg().path(icons::MOVE_HORIZONTAL).size(px(12.))),
            )
    }

    fn add_button(&self, labelled: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let weak = cx.entity().downgrade();
        let button = Button::new("filter-add")
            .icon(Icon::default().path(icons::PLUS))
            .small();
        let button = if labelled {
            button.label(rox_i18n::t!("filter-add-column")).outline()
        } else {
            button
                .ghost()
                .tooltip(rox_i18n::t!("filter-add-column-tooltip"))
        };
        button.dropdown_menu(move |menu, window, cx| {
            let Some(panel) = weak.upgrade() else {
                return menu;
            };

            // Adding keeps the menu open, so a column already in shows its check.
            let choices = kind_choices(
                panel.read(cx).kinds(cx),
                |this, kind| this.config.columns.contains(&kind),
                |this, kind, cx| this.add_column(kind, cx),
            );
            track_columns::group_submenus(menu, choices, &panel, window, cx)
        })
    }

    fn all_row(&self, col: usize, cx: &mut Context<Self>) -> Div {
        let picked = self
            .config
            .columns
            .get(col)
            .map(|kind| {
                !self
                    .state
                    .query
                    .read(cx)
                    .filter()
                    .values(kind.field())
                    .is_empty()
            })
            .unwrap_or(false);
        let distinct = self.columns.get(col).map(Vec::len).unwrap_or(0);
        div()
            .flex_none()
            .w_full()
            .h(palette::scaled_px(ROW_H))
            .px(tokens::SPACE_SM)
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .cursor_pointer()
            .when(!picked, |d| d.bg(palette::alpha(palette::accent(), 0x26)))
            .hover(|d| d.bg(palette::bg_control_hover()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| this.clear_column(col, cx)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(rox_i18n::t!("filter-all")),
            )
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(SharedString::from(rox_i18n::format::format_int(
                        distinct as i64,
                    ))),
            )
    }

    fn over_cap_row(&self, col: usize) -> Option<Div> {
        let dropped = *self.over_cap.get(col)?;
        if dropped == 0 {
            return None;
        }
        Some(
            div()
                .flex_none()
                .w_full()
                .px(tokens::SPACE_SM)
                .py(tokens::SPACE_XS)
                .border_t_1()
                .border_color(palette::border())
                .text_xs()
                .text_color(palette::text_muted())
                .truncate()
                .child(rox_i18n::t!("filter-over-cap", count = dropped as u64)),
        )
    }

    /// The number at the end of a value's row, with what it counts on a right click.
    fn number(
        &self,
        col: usize,
        ix: usize,
        value: &Value,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let number = div()
            .id(("filter-number", col << 32 | ix))
            .flex_none()
            .max_w_1_2()
            .h_full()
            .flex()
            .items_center()
            .justify_end()
            // The scrollbar takes the clicks at the row's end, so a single digit gets room
            // before it to be hit.
            .min_w(px(40.))
            .mr(-tokens::SPACE_SM)
            .pr(tokens::SPACE_SM)
            .pl(tokens::SPACE_SM)
            .text_xs()
            .text_color(palette::text_muted())
            .child(
                div().truncate().child(match &value.figure {
                    Some(figure) => figure.draw(),

                    None => {
                        SharedString::from(rox_i18n::format::format_int(value.shown_count() as i64))
                            .into_any_element()
                    }
                }),
            );

        let Some(&kind) = self.config.columns.get(col) else {
            return number.into_any_element();
        };
        if kind == ColumnKind::Album {
            return number.into_any_element();
        }

        // A sort by a figure or a count shows what the list goes by, whatever is picked here.
        let by_sort = value.figure.is_some()
            || self
                .config
                .order(kind)
                .sorts()
                .first()
                .is_some_and(|sort| matches!(sort.key, SortKey::Tracks | SortKey::Albums));
        let panel = cx.entity();

        number
            .context_menu(move |mut menu, _, _| {
                if by_sort {
                    menu = menu.label(rox_i18n::t!("filter-count-by-sort"));
                }

                count_rows(menu, &panel, by_sort)
            })
            .into_any_element()
    }

    fn list_rows(
        &mut self,
        col: usize,
        range: std::ops::Range<usize>,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let Some(values) = self.columns.get(col) else {
            return Vec::new();
        };
        let cursor = (col == self.active_col).then_some(self.cursor).flatten();
        range
            .filter_map(|ix| {
                let value = values.get(ix)?;
                let pick = value.value.clone();
                Some(
                    div()
                        .w_full()
                        .h(palette::scaled_px(ROW_H))
                        .px(tokens::SPACE_SM)
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(tokens::SPACE_SM)
                        .cursor_pointer()
                        .when(value.selected, |d| {
                            d.bg(palette::alpha(palette::accent(), 0x26))
                        })
                        .when(cursor == Some(ix), |d| {
                            d.border_1().border_color(palette::accent())
                        })
                        .hover(|d| d.bg(palette::bg_control_hover()))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                                window.focus(&this.focus);
                                this.active_col = col;
                                this.cursor = Some(ix);
                                this.type_ahead.clear();
                                this.toggle(col, pick.clone(), cx);
                            }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(value.label.clone()),
                        )
                        .child(self.number(col, ix, value, cx)),
                )
            })
            .collect()
    }

    fn kinds(&self, cx: &App) -> Vec<ColumnKind> {
        let library = self.state.library.read(cx);

        ColumnKind::offered(library.projection().map(|p| &**p), &self.config.columns)
    }

    /// Flat rows, never a flyout: a submenu built from a panel's `dropdown_menu` can't wire
    /// the parent link, so the menu hangs open with its checks frozen.
    fn columns_menu(
        &self,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        let panel = cx.entity();
        let choices = kind_choices(
            self.kinds(cx),
            |this, kind| this.config.columns.contains(&kind),
            |this, kind, cx| this.toggle_kind(kind, cx),
        );
        let submenu = PopupMenu::build(window, cx, move |submenu, window, cx| {
            track_columns::group_submenus(submenu, choices, &panel, window, cx)
        });
        menu.item(PopupMenuItem::submenu(
            rox_i18n::t!("library-columns"),
            submenu,
        ))
    }

    fn count_menu(
        &self,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        let panel = cx.entity();
        let submenu = PopupMenu::build(window, cx, move |submenu, _, _| {
            count_rows(submenu, &panel, false)
        });

        menu.item(PopupMenuItem::submenu(
            rox_i18n::t!("filter-count"),
            submenu,
        ))
    }

    fn set_add_button(&mut self, on: bool, cx: &mut Context<Self>) {
        self.config.add_button = on;
        panel::refresh_tab_panel(&self.tab_panel, cx);
        cx.notify();
    }

    fn column_checklist(&self, cx: &mut Context<Self>) -> Div {
        track_columns::grouped_checklist(self.kinds(cx).into_iter().map(|kind| {
            let on = self.config.columns.contains(&kind);
            let toggle = cx.listener(move |this: &mut Self, _: &MouseDownEvent, _, cx| {
                this.toggle_kind(kind, cx)
            });
            let line = track_columns::check_line(kind.label(), on, toggle);

            (kind.group(), (line, on))
        }))
    }
}

/// What the numbers can count, as menu checks.
fn count_rows(mut menu: PopupMenu, panel: &Entity<FilterPanel>, locked: bool) -> PopupMenu {
    for (label, count) in CountOf::options() {
        let row = panel::check_row(
            label,
            None,
            move |this: &FilterPanel| this.config.count == count,
            move |this, cx| this.set_count(count, cx),
            panel,
        );
        menu = menu.item(row.disabled(locked));
    }

    menu
}

/// `kinds` as grouped menu checks, with what's on and what a click does.
fn kind_choices(
    kinds: Vec<ColumnKind>,
    is_on: impl Fn(&FilterPanel, ColumnKind) -> bool + 'static,
    pick: impl Fn(&mut FilterPanel, ColumnKind, &mut Context<FilterPanel>) + 'static,
) -> Vec<Choice<FilterPanel>> {
    let (is_on, pick) = (Rc::new(is_on), Rc::new(pick));

    kinds
        .into_iter()
        .map(|kind| {
            let (is_on, pick) = (is_on.clone(), pick.clone());
            Choice {
                label: kind.label(),
                group: kind.group(),
                is_on: Rc::new(move |this: &FilterPanel| is_on(this, kind)),
                toggle: Rc::new(
                    move |this: &mut FilterPanel, cx: &mut Context<FilterPanel>| {
                        pick(this, kind, cx)
                    },
                ),
            }
        })
        .collect()
}

impl PanelSettings for FilterPanel {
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
        let label = rox_i18n::t!("library-columns");
        let add_button = panel::toggle(
            self.config.add_button,
            |this: &mut Self, on, cx| this.set_add_button(on, cx),
            cx,
        );
        let count = panel::choices_shared(
            &CountOf::options(),
            self.config.count,
            |this: &mut Self, count, cx| this.set_count(count, cx),
            cx,
        );

        vec![Section::bare(q, |rows| {
            rows.keyed("filter-count", &["number", "albums", "tracks"], count)
                .keyed("filter-add-button", &["add", "column", "plus"], add_button)
                .labelled(&label.clone(), &["fields"], || {
                    panel::setting_block(label, None, None, self.column_checklist(cx))
                        .into_any_element()
                })
        })]
    }
}

impl Holding for FilterPanel {
    fn keeps(&self, kind: Kind) -> bool {
        self.config.keeps(kind)
    }

    fn keep_order(&mut self, kind: Kind, order: Order, cx: &mut Context<Self>) {
        self.config = std::mem::take(&mut self.config).ordered(kind, &order);
        panel::refresh_tab_panel(&self.tab_panel, cx);
        self.refresh(cx);
    }
}

impl EventEmitter<PanelEvent> for FilterPanel {}

impl Focusable for FilterPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for FilterPanel {
    fn panel_name(&self) -> &'static str {
        "filter"
    }

    rox_panel_api::opens_settings!();

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        panel::title_text(
            self.config.chrome.title.as_deref(),
            rox_i18n::t!("content-filter"),
        )
    }

    rox_panel_api::chrome_panel!();

    fn inner_padding(&self, _cx: &App) -> bool {
        false
    }

    fn min_size(&self, _cx: &App) -> gpui::Size<gpui::Pixels> {
        crate::panel::chrome_min_size(
            &self.config.chrome,
            gpui::size(
                rox_dock::resizable::PANEL_MIN_SIZE,
                rox_dock::resizable::PANEL_MIN_SIZE,
            ),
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
        let menu = self.columns_menu(menu, window, cx);
        let menu = self.count_menu(menu, window, cx);
        let menu = menu.item(panel::check_row(
            rox_i18n::t!("filter-add-button"),
            Some(icons::PLUS),
            |this: &Self| this.config.add_button,
            |this, cx| this.set_add_button(!this.config.add_button, cx),
            &cx.entity(),
        ));
        let filtering = !self.state.query.read(cx).filter().is_empty();
        let weak = cx.entity().downgrade();
        let menu = menu.item(
            PopupMenuItem::new(rox_i18n::t!("filter-clear-filters"))
                .icon(Icon::default().path(icons::CLOSE))
                .disabled(!filtering)
                .on_click(move |_, _, cx| {
                    let Some(this) = weak.upgrade() else { return };
                    this.update(cx, |this, cx| this.clear_all(cx));
                }),
        );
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
            |this, window, cx| {
                let (state, config) = {
                    let panel = this.read(cx);
                    (panel.state.clone(), panel.config.clone())
                };
                FilterPanel::new(state, config, window, cx)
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

impl Render for FilterPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = self.config.chrome.clone();
        panel::themed(&chrome, || self.body(window, cx))
    }
}

impl FilterPanel {
    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let root = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(palette::bg_root())
            .track_focus(&self.focus)
            .when_some(
                panel::type_ahead_context(&self.type_ahead, self.type_ahead_at),
                |d, context| d.key_context(context),
            )
            .capture_any_mouse_down(cx.listener(|this, _, _, cx| {
                this.clear_type_ahead(cx);
            }))
            .on_action(cx.listener(|this, _: &TypeAheadNext, _, cx| this.type_step(false, cx)))
            .on_action(cx.listener(|this, _: &TypeAheadPrev, _, cx| this.type_step(true, cx)))
            .on_key_down(
                cx.listener(|this, event: &KeyDownEvent, _, cx| this.on_panel_key(event, cx)),
            );
        if self.config.columns.is_empty() {
            return root.child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(tokens::SPACE_MD)
                    .p(tokens::SPACE_MD)
                    .text_center()
                    .child(
                        div()
                            .text_color(palette::text_faint())
                            .child(rox_i18n::t!("filter-empty")),
                    )
                    .child(self.add_button(true, cx)),
            );
        }
        let mut cols = div().flex_1().min_h_0().flex().flex_row();
        for (col, &kind) in self.config.columns.clone().iter().enumerate() {
            let count = self.columns.get(col).map(Vec::len).unwrap_or(0);
            let this = cx.entity().downgrade();
            cols = cols.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .when(col > 0, |d| d.border_l_1().border_color(palette::border()))
                    .child(self.header(col, kind, window, cx))
                    .child(self.all_row(col, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .relative()
                            .child(
                                uniform_list(("filter-values", col), count, move |range, _, cx| {
                                    this.upgrade()
                                        .map(|this| {
                                            this.update(cx, |this, cx| {
                                                this.list_rows(col, range, cx)
                                            })
                                        })
                                        .unwrap_or_default()
                                })
                                .track_scroll(self.scrolls[col].clone())
                                .size_full(),
                            )
                            .child(crate::panel::list_fades(&self.scrolls[col]))
                            .child(
                                div().absolute().inset_0().child(
                                    // Scrollbar ids default to the call site, so every column would share one.
                                    Scrollbar::vertical(&self.scrolls[col])
                                        .id(("filter-scrollbar", col)),
                                ),
                            ),
                    )
                    .children(self.over_cap_row(col)),
            );
        }
        if self.config.add_button {
            cols = cols.child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .border_l_1()
                    .border_color(palette::border())
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .items_center()
                            .px(tokens::SPACE_XS)
                            .py(tokens::SPACE_XS)
                            .border_b_1()
                            .border_color(palette::border())
                            .child(self.add_button(false, cx)),
                    ),
            );
        }
        let this = cx.entity().downgrade();
        let ruler = canvas(
            move |bounds, _, cx| {
                let width = bounds.size.width;
                this.update(cx, |this, cx| {
                    if this.width != Some(width) {
                        this.width = Some(width);
                        cx.notify();
                    }
                })
                .ok();
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();

        root.child(
            cols.relative()
                .child(ruler)
                .children(panel::type_ahead_overlay(
                    &self.type_ahead,
                    self.type_ahead_at,
                )),
        )
    }
}

/// `(0..len).collect()` on a ten-million-row projection is forty megabytes per rebuild.
enum RowSet<'a> {
    All(&'a Projection),
    Only(Vec<u32>),
}

impl RowSet<'_> {
    fn count_with(&self, symbols: usize, sym: impl Fn(usize) -> usize + Sync) -> Vec<u32> {
        let empty = || vec![0u32; symbols];
        let merge = |mut a: Vec<u32>, b: Vec<u32>| {
            for (slot, count) in a.iter_mut().zip(b) {
                *slot += count;
            }
            a
        };
        match self {
            RowSet::All(projection) => (0..projection.len())
                .into_par_iter()
                .with_min_len(COUNT_CHUNK)
                .fold(empty, |mut acc, row| {
                    if projection.is_browsable(row as u32) {
                        acc[sym(row)] += 1;
                    }
                    acc
                })
                .reduce(empty, merge),
            RowSet::Only(rows) => rows
                .par_iter()
                .with_min_len(COUNT_CHUNK)
                .fold(empty, |mut acc, &row| {
                    acc[sym(row as usize)] += 1;
                    acc
                })
                .reduce(empty, merge),
        }
    }

    /// Which albums each symbol's rows are on.
    fn albums_with(
        &self,
        projection: &Projection,
        symbols: usize,
        sym: impl Fn(usize) -> usize + Sync,
    ) -> SymAlbums {
        // An album's rows mostly sit together, so skipping a repeat of the last pair keeps
        // the list near the number of albums.
        let push = |mut pairs: Vec<(u32, u64)>, row: u32| {
            let row = row as usize;
            let album = (projection.album_artist[row] as u64) << 32 | projection.album[row] as u64;
            let pair = (sym(row) as u32, album);
            if pairs.last() != Some(&pair) {
                pairs.push(pair);
            }
            pairs
        };
        let merge = |mut a: Vec<(u32, u64)>, mut b: Vec<(u32, u64)>| {
            a.append(&mut b);
            a
        };

        let mut pairs = match self {
            RowSet::All(all) => (0..all.len() as u32)
                .into_par_iter()
                .with_min_len(COUNT_CHUNK)
                .filter(|&row| all.is_browsable(row))
                .fold(Vec::new, push)
                .reduce(Vec::new, merge),
            RowSet::Only(rows) => rows
                .par_iter()
                .copied()
                .with_min_len(COUNT_CHUNK)
                .fold(Vec::new, push)
                .reduce(Vec::new, merge),
        };
        pairs.par_sort_unstable();
        pairs.dedup();

        let mut start = vec![0u32; symbols + 1];
        for &(sym, _) in &pairs {
            start[sym as usize + 1] += 1;
        }
        for sym in 0..symbols {
            start[sym + 1] += start[sym];
        }

        SymAlbums {
            start,
            albums: pairs.into_iter().map(|(_, album)| album).collect(),
        }
    }

    fn tally(
        &self,
        projection: &Projection,
        count: CountOf,
        symbols: usize,
        sym: impl Fn(usize) -> usize + Sync,
    ) -> Tally {
        Tally {
            tracks: self.count_with(symbols, &sym),
            albums: (count == CountOf::Albums).then(|| self.albums_with(projection, symbols, &sym)),
        }
    }

    fn narrow(self, mask: &[bool]) -> Self {
        match self {
            RowSet::All(projection) => RowSet::Only(
                (0..projection.len() as u32)
                    .into_par_iter()
                    .with_min_len(COUNT_CHUNK)
                    .filter(|&row| mask[row as usize])
                    .collect(),
            ),
            RowSet::Only(mut rows) => {
                rows.retain(|&row| mask[row as usize]);
                RowSet::Only(rows)
            }
        }
    }
}

/// The albums of each symbol, one run after the other.
struct SymAlbums {
    start: Vec<u32>,
    albums: Vec<u64>,
}

impl SymAlbums {
    fn of(&self, sym: u32) -> &[u64] {
        let sym = sym as usize;

        &self.albums[self.start[sym] as usize..self.start[sym + 1] as usize]
    }
}

/// How many tracks each symbol of a column has, and its albums where those are counted.
struct Tally {
    tracks: Vec<u32>,
    albums: Option<SymAlbums>,
}

impl Tally {
    /// The albums of a value that `syms` make up together. One that two of them share
    /// counts once.
    fn albums_of(&self, syms: &[u32]) -> Option<u32> {
        let albums = self.albums.as_ref()?;
        if let [sym] = syms {
            return Some(albums.of(*sym).len() as u32);
        }

        let mut all: Vec<u64> = syms
            .iter()
            .flat_map(|&sym| albums.of(sym).iter().copied())
            .collect();
        all.sort_unstable();
        all.dedup();

        Some(all.len() as u32)
    }
}

fn build_columns(
    projection: &Projection,
    kinds: &[ColumnKind],
    text: &str,
    filter: &FilterSet,
    count: CountOf,
) -> Vec<(Vec<Value>, usize)> {
    let mut rows = if text.is_empty() {
        RowSet::All(projection)
    } else {
        RowSet::Only(projection.search(text))
    };
    let mut out = Vec::with_capacity(kinds.len());
    for (ix, &kind) in kinds.iter().enumerate() {
        let picks = filter.values(kind.field());
        out.push(column_values(projection, kind, &rows, picks, count));
        if picks.is_empty() || ix + 1 == kinds.len() {
            continue;
        }
        let mut sub = FilterSet::default();
        sub.fields.push((kind.field(), picks.to_vec()));
        if let Some(mask) = projection.filter_mask(&sub) {
            rows = rows.narrow(&mask);
        }
    }
    out
}

/// Puts each column's values in the column's order, where that isn't by name.
fn order_columns(
    projection: &Projection,
    index: &Index,
    kinds: &[ColumnKind],
    orders: &[Order],
    built: &mut [(Vec<Value>, usize)],
) {
    for ((&kind, order), (values, _)) in kinds.iter().zip(orders).zip(built) {
        let Some((_, cut)) = kind.sorted_as() else {
            continue;
        };
        if *order == kind.by_name() {
            continue;
        }

        let units = index.units(projection, cut);
        let name = |unit| match kind {
            ColumnKind::Year | ColumnKind::OriginalYear => units.key(unit).to_string(),

            _ => units.name(projection, unit).to_lowercase(),
        };

        order_values(projection, units, order, name, values);
    }
}

/// Sorts `values` the way `order` sorts the units `name` gives the same name, the first
/// of them where several share one. A value no unit has goes last.
///
/// The column counts only the tracks the search and the columns before it leave, where a
/// unit's own count is the whole library's. A leading sort by tracks goes by the column's
/// count and shows it, so the numbers run the way the list does. One by albums does the
/// same in a column that counts them.
fn order_values(
    projection: &Projection,
    units: &Units,
    order: &Order,
    name: impl Fn(u32) -> String,
    values: &mut Vec<Value>,
) {
    let mut ranked: Vec<u32> = (0..units.len() as u32).collect();
    let figures = match order.sorts().is_empty() {
        true => None,
        false => units.sort_by_figure(projection, order, &mut ranked, |&unit| unit),
    };

    // A name stands at the place of its first unit, and shows that unit's figure.
    let mut place: HashMap<String, (u32, u32)> = HashMap::with_capacity(ranked.len());
    for (at, &unit) in ranked.iter().enumerate() {
        place.entry(name(unit)).or_insert((at as u32, unit));
    }

    let lead = order.sorts().first();
    let by = |key| {
        lead.filter(|sort| sort.key == key)
            .map(|sort| sort.descending)
    };
    let (by_tracks, by_albums) = (by(SortKey::Tracks), by(SortKey::Albums));

    let mut keyed: Vec<((u32, u32), Value)> = values
        .drain(..)
        .map(|mut value| {
            if by_tracks.is_some() {
                value.albums = None;
            }

            let counted = by_tracks
                .map(|descending| (descending, value.count))
                .or_else(|| by_albums.zip(value.albums));
            let count = match counted {
                Some((true, count)) => u32::MAX - count,

                Some((false, count)) => count,

                None => 0,
            };
            let first = place.get(&value.value.to_lowercase()).copied();

            if let Some(figures) = figures.as_ref().filter(|_| counted.is_none()) {
                let figure = first.and_then(|(_, unit)| units.figure(projection, figures, unit));

                value.figure = Some(match figure {
                    Some(figure) => Figure::Of(figure),

                    None if figures.key == SortKey::Rating => Figure::Unrated,

                    None => Figure::Unknown,
                });
            }

            let at = first.map_or(u32::MAX, |(at, _)| at);
            ((count, at), value)
        })
        .collect();

    keyed.sort_by_key(|&(key, _)| key);
    values.extend(keyed.into_iter().map(|(_, value)| value));
}

fn column_values(
    projection: &Projection,
    kind: ColumnKind,
    rows: &RowSet<'_>,
    picks: &[String],
    count: CountOf,
) -> (Vec<Value>, usize) {
    let count = count.in_column(kind);
    let out = match kind {
        ColumnKind::Year | ColumnKind::OriginalYear => {
            let year = |i: usize| match kind {
                ColumnKind::Year => projection.year[i] as usize,
                _ => projection.original_or_own(i).year as usize,
            };
            let counts = rows.tally(projection, count, u16::MAX as usize + 1, year);
            counts
                .tracks
                .iter()
                .enumerate()
                .filter(|&(_, &count)| count > 0)
                .map(|(sym, &count)| {
                    let year = sym as u16;
                    let value = year.to_string();
                    Value {
                        label: year_label(year),
                        selected: picks.iter().any(|p| p == &value),
                        value,
                        count,
                        albums: counts.albums_of(&[sym as u32]),
                        figure: None,
                    }
                })
                .collect::<Vec<_>>()
        }

        ColumnKind::Genre => {
            let (column, table) = sym_source(projection, kind);
            let sym_counts = rows.tally(projection, count, table.strings.len(), |i| {
                column[i] as usize
            });
            list_values(&table.strings, &sym_counts, picks, |s| {
                rox_library::genre::split(s)
                    .map(rox_library::genre::resolve)
                    .collect()
            })
        }

        ColumnKind::Comment => {
            let table = &projection.comments;
            let sym_counts = rows.tally(projection, count, table.strings.len(), |i| {
                projection.comment_sym(i) as usize
            });
            list_values(&table.strings, &sym_counts, picks, |s| {
                rox_library::projection::comment_items(s)
                    .map(str::to_string)
                    .collect()
            })
        }

        ColumnKind::Composer => {
            let table = &projection.composers;
            let sym_counts = rows.tally(projection, count, table.strings.len(), |i| {
                projection.composer_sym(i) as usize
            });
            list_values(&table.strings, &sym_counts, picks, |s| {
                rox_library::projection::composer_items(s)
                    .map(str::to_string)
                    .collect()
            })
        }

        text_columns!() => {
            let Some(tag) = kind.text() else {
                return (Vec::new(), 0);
            };
            let table = projection.text_table(tag);
            let sym_counts = rows.tally(projection, count, table.strings.len(), |i| {
                projection.text_sym(tag, i) as usize
            });
            list_values(&table.strings, &sym_counts, picks, |s| {
                rox_library::projection::composer_items(s)
                    .map(str::to_string)
                    .collect()
            })
        }

        ColumnKind::Extra(tag) => {
            // The rows without the tag count as one more value, an empty one.
            let column = projection.extras().get(tag);
            let mut strings: Vec<&str> = column
                .into_iter()
                .flat_map(|column| column.values())
                .collect();
            let none = strings.len();
            strings.push("");

            let counts = rows.tally(projection, count, strings.len(), |i| {
                column
                    .and_then(|column| column.place(i as u32))
                    .unwrap_or(none)
            });
            list_values(&strings, &counts, picks, |s| {
                rox_library::projection::composer_items(s)
                    .map(str::to_string)
                    .collect()
            })
        }

        ColumnKind::Source => {
            let (column, table) = sym_source(projection, kind);
            let counts = rows.tally(projection, count, table.strings.len(), |i| {
                column[i] as usize
            });
            let mut values: Vec<(String, String, usize)> = (0..counts.tracks.len())
                .filter(|&sym| counts.tracks[sym] > 0)
                .map(|sym| {
                    let value = table.strings[sym].clone();
                    let label = rox_library::cue::source_label(&value);
                    (value, label, sym)
                })
                .collect();
            values.sort_unstable_by_key(|(_, label, _)| label.to_lowercase());
            values
                .into_iter()
                .map(|(value, label, sym)| Value {
                    label: SharedString::from(label),
                    selected: picks.iter().any(|p| p == &value),
                    value,
                    count: counts.tracks[sym],
                    albums: counts.albums_of(&[sym as u32]),
                    figure: None,
                })
                .collect()
        }
        _ => {
            let (column, table) = sym_source(projection, kind);
            let mut counts = rows.tally(projection, count, table.strings.len(), |i| {
                column[i] as usize
            });
            // A track by several artists counts for each of them.
            let mut joined: HashMap<u32, Vec<u32>> = HashMap::new();
            if table.any_joined() {
                for sym in (0..counts.tracks.len() as u32).filter(|&sym| table.is_joined(sym)) {
                    let shared = std::mem::take(&mut counts.tracks[sym as usize]);
                    if shared == 0 {
                        continue;
                    }

                    for &name in table.held(&sym) {
                        counts.tracks[name as usize] += shared;
                        if counts.albums.is_some() {
                            joined.entry(name).or_default().push(sym);
                        }
                    }
                }
            }
            let mut syms: Vec<u32> = (0..counts.tracks.len() as u32)
                .filter(|&sym| counts.tracks[sym as usize] > 0)
                .collect();
            syms.sort_unstable_by(|&a, &b| table.lower[a as usize].cmp(&table.lower[b as usize]));
            syms.into_iter()
                .map(|sym| {
                    let value = table.strings[sym as usize].clone();
                    let mut parts = joined.remove(&sym).unwrap_or_default();
                    parts.push(sym);
                    Value {
                        label: sym_label(&value),
                        selected: picks.iter().any(|p| p == &value),
                        count: counts.tracks[sym as usize],
                        albums: counts.albums_of(&parts),
                        figure: None,
                        value,
                    }
                })
                .collect()
        }
    };
    let (mut out, dropped) = cap_values(out, VALUE_CAP);
    for pick in picks {
        if !out.iter().any(|value| &value.value == pick) {
            let label = match kind {
                ColumnKind::Year | ColumnKind::OriginalYear => pick
                    .parse::<u16>()
                    .map(year_label)
                    .unwrap_or_else(|_| SharedString::from(pick.clone())),
                ColumnKind::Source => SharedString::from(rox_library::cue::source_label(pick)),
                _ => sym_label(pick),
            };
            out.push(Value {
                label,
                value: pick.clone(),
                count: 0,
                albums: (count == CountOf::Albums).then_some(0),
                figure: None,
                selected: true,
            });
        }
    }
    (out, dropped)
}

fn list_values(
    strings: &[impl AsRef<str>],
    tally: &Tally,
    picks: &[String],
    split: impl Fn(&str) -> Vec<String>,
) -> Vec<Value> {
    let fold = crate::settings::fold_case();
    let mut counts: HashMap<String, (HashMap<String, u32>, Vec<u32>)> = HashMap::new();
    for (sym, &count) in tally.tracks.iter().enumerate() {
        if count == 0 {
            continue;
        }

        let mut parts = split(strings[sym].as_ref());
        if fold {
            parts.sort_unstable_by_key(|p| p.to_lowercase());
            parts.dedup_by(|a, b| a.to_lowercase() == b.to_lowercase());
        } else {
            parts.sort_unstable();
            parts.dedup();
        }
        if parts.is_empty() {
            parts.push(String::new());
        }
        for part in parts {
            let key = if fold {
                part.to_lowercase()
            } else {
                part.clone()
            };
            let (casings, syms) = counts.entry(key).or_default();
            *casings.entry(part).or_default() += count;
            syms.push(sym as u32);
        }
    }
    let mut values: Vec<(String, u32, Option<u32>)> = counts
        .into_values()
        .map(|(casings, syms)| {
            let total = casings.values().sum();
            let display = casings
                .into_iter()
                .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
                .map(|(s, _)| s.to_string())
                .unwrap_or_default();
            (display, total, tally.albums_of(&syms))
        })
        .collect();
    values.sort_unstable_by_key(|(value, ..)| value.to_lowercase());
    values
        .into_iter()
        .map(|(value, count, albums)| Value {
            label: sym_label(&value),
            selected: picks.iter().any(|p| rox_library::value_eq(p, &value, fold)),
            value,
            count,
            albums,
            figure: None,
        })
        .collect()
}

fn cap_values(values: Vec<Value>, cap: usize) -> (Vec<Value>, usize) {
    if values.len() <= cap {
        return (values, 0);
    }
    let mut ranked: Vec<usize> = (0..values.len()).filter(|&i| !values[i].selected).collect();
    ranked.sort_unstable_by(|&a, &b| values[b].count.cmp(&values[a].count));
    let dropped = ranked.len().saturating_sub(cap);
    let cut: HashSet<usize> = ranked.into_iter().skip(cap).collect();
    let kept = values
        .into_iter()
        .enumerate()
        .filter(|(ix, _)| !cut.contains(ix))
        .map(|(_, value)| value)
        .collect();
    (kept, dropped)
}

fn sym_source(projection: &Projection, kind: ColumnKind) -> (&[u32], &SymTable) {
    match kind {
        ColumnKind::Artist => (&projection.artist, &projection.artists),
        ColumnKind::AlbumArtist => (&projection.album_artist, &projection.album_artists),
        ColumnKind::Album => (&projection.album, &projection.albums),
        ColumnKind::Genre => (&projection.genre, &projection.genres),
        ColumnKind::Source => (&projection.source, &projection.sources),
        ColumnKind::Year | ColumnKind::OriginalYear => unreachable!("years don't intern"),
        ColumnKind::Comment => unreachable!("the comment column can be absent"),
        ColumnKind::Composer | text_columns!() | ColumnKind::Extra(_) => {
            unreachable!("the composer and text tag columns can be absent")
        }
    }
}

fn sym_label(value: &str) -> SharedString {
    if value.is_empty() {
        rox_i18n::t!("filter-unknown")
    } else {
        // A hard break gets past `truncate` and paints over the rows below.
        SharedString::from(value.replace(['\r', '\n'], " "))
    }
}

fn year_label(year: u16) -> SharedString {
    if year == 0 {
        rox_i18n::t!("filter-unknown")
    } else {
        SharedString::from(year.to_string())
    }
}

fn remove_slot<T>(slots: &mut Vec<T>, ix: usize) {
    if ix < slots.len() {
        slots.remove(ix);
    }
}

fn move_slot<T>(slots: &mut Vec<T>, from: usize, dest: usize) {
    if from >= slots.len() {
        return;
    }
    let slot = slots.remove(from);
    let dest = dest.min(slots.len());
    slots.insert(dest, slot);
}

#[cfg(test)]
mod tests {
    use super::*;
    use rox_library::order::Value as LibraryValue;

    #[test]
    fn every_column_kind_is_offered_once_under_its_group() {
        let choices = kind_choices(ColumnKind::ALL.to_vec(), |_, _| false, |_, _, _| {});
        assert_eq!(choices.len(), ColumnKind::ALL.len());

        let lines = track_columns::grouped(ColumnKind::ALL, |kind| kind.group());
        let flat: Vec<ColumnKind> = lines.into_iter().flat_map(|(_, kinds)| kinds).collect();
        assert_eq!(flat.len(), ColumnKind::ALL.len());
        for kind in ColumnKind::ALL {
            assert_eq!(
                flat.iter().filter(|&&k| k == kind).count(),
                1,
                "{}",
                kind.label()
            );
        }

        assert_eq!(ColumnKind::OriginalYear.group(), ColumnGroup::Release);
        assert_eq!(ColumnKind::Composer.group(), ColumnGroup::Classical);
        for tag in TextTag::SHOWN {
            let kind = ColumnKind::TEXTS[tag.slot().unwrap()];
            assert_eq!(kind.group(), ColumnGroup::of_text(tag));
        }
    }
    use rox_library::{TrackRow, store};

    fn track(path: &str, artist: &str, year: u16) -> TrackRow {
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
            artist: artist.into(),
            album_artist: artist.into(),
            album: "Album".into(),
            genre: "Rock".into(),
            comment: String::new(),
            composer: String::new(),
            recording_id: String::new(),
            isrc: String::new(),
            month: 0,
            day: 0,
            year,
            disc_no: 1,
            track_no: 1,
            duration_ms: 1000,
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

    fn projection(rows: &[TrackRow]) -> Projection {
        let mut conn = rox_library::rusqlite::Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(&mut conn, rows).unwrap();
        Projection::load_serial(&conn, false).unwrap()
    }

    fn read(values: &[Value]) -> Vec<(String, u32)> {
        values.iter().map(|v| (v.value.clone(), v.count)).collect()
    }

    #[test]
    fn the_all_rows_sentinel_counts_what_the_listed_rows_do() {
        let p = projection(&[
            track("/m/1.flac", "A", 1999),
            track("/m/2.flac", "B", 2001),
            track("/m/3.flac", "A", 2001),
            track("/m/4.flac", "C", 0),
        ]);
        let listed = RowSet::Only((0..p.len() as u32).collect());
        let all = RowSet::All(&p);
        for kind in [ColumnKind::Artist, ColumnKind::Album, ColumnKind::Year] {
            let (from_all, over) = column_values(&p, kind, &all, &[], CountOf::Tracks);
            let (from_listed, _) = column_values(&p, kind, &listed, &[], CountOf::Tracks);
            assert_eq!(read(&from_all), read(&from_listed), "{:?}", kind.label());
            assert_eq!(over, 0);
        }
    }

    #[test]
    fn the_all_rows_sentinel_skips_tombstoned_rows() {
        let mut p = projection(&[
            track("/m/1.flac", "A", 1999),
            track("/m/2.flac", "B", 2001),
            track("/m/3.flac", "A", 2001),
        ]);
        let index: HashMap<i64, u32> = p
            .db_id
            .iter()
            .enumerate()
            .map(|(row, &id)| (id, row as u32))
            .collect();
        let gone = p.db_id[2];
        p.remove_ids(&[gone], &index);
        let all = RowSet::All(&p);
        let (artists, _) = column_values(&p, ColumnKind::Artist, &all, &[], CountOf::Tracks);
        assert_eq!(read(&artists), vec![("A".into(), 1), ("B".into(), 1)]);
        let (years, _) = column_values(&p, ColumnKind::Year, &all, &[], CountOf::Tracks);
        assert_eq!(read(&years), vec![("1999".into(), 1), ("2001".into(), 1)]);
    }

    #[test]
    fn a_track_by_several_artists_counts_for_each_and_the_list_is_no_row() {
        let p = projection(&[
            track("/m/1.flac", "Ann; Bo", 1999),
            track("/m/2.flac", "Bo", 2001),
        ]);
        let all = RowSet::All(&p);
        let (artists, _) = column_values(&p, ColumnKind::Artist, &all, &[], CountOf::Tracks);
        assert_eq!(read(&artists), vec![("Ann".into(), 1), ("Bo".into(), 2)]);

        let mut filter = FilterSet::default();
        filter.toggle(FilterField::Artist, "Ann");
        let columns = build_columns(
            &p,
            &[ColumnKind::Artist, ColumnKind::Year],
            "",
            &filter,
            CountOf::Tracks,
        );
        assert_eq!(read(&columns[1].0), vec![("1999".into(), 1)]);
    }

    #[test]
    fn a_comment_list_counts_each_item_and_narrows_on_one() {
        let commented = |path: &str, artist: &str, comment: &str| {
            let mut row = track(path, artist, 2001);
            row.comment = comment.into();
            row
        };
        let p = projection(&[
            commented("/m/1.flac", "A", "P_dnb, P_chill"),
            commented("/m/2.flac", "B", "P_dnb"),
            commented("/m/3.flac", "C", ""),
        ]);
        let all = RowSet::All(&p);
        let (comments, _) = column_values(&p, ColumnKind::Comment, &all, &[], CountOf::Tracks);
        assert_eq!(
            read(&comments),
            vec![("".into(), 1), ("P_chill".into(), 1), ("P_dnb".into(), 2)]
        );

        let mut filter = FilterSet::default();
        filter.toggle(FilterField::Comment, "P_dnb");
        let columns = build_columns(
            &p,
            &[ColumnKind::Comment, ColumnKind::Artist],
            "",
            &filter,
            CountOf::Tracks,
        );
        assert!(
            columns[0]
                .0
                .iter()
                .any(|value| value.value == "P_dnb" && value.selected)
        );
        assert_eq!(read(&columns[1].0), vec![("A".into(), 1), ("B".into(), 1)]);
    }

    #[test]
    fn a_composer_pair_counts_each_name_and_keeps_a_comma_in_one() {
        let composed = |path: &str, artist: &str, composer: &str| {
            let mut row = track(path, artist, 2001);
            row.composer = composer.into();
            row
        };
        let p = projection(&[
            composed("/m/1.flac", "A", "Bach, J. S.; Telemann"),
            composed("/m/2.flac", "B", "Telemann"),
            composed("/m/3.flac", "C", ""),
        ]);
        let all = RowSet::All(&p);
        let (composers, _) = column_values(&p, ColumnKind::Composer, &all, &[], CountOf::Tracks);
        assert_eq!(
            read(&composers),
            vec![
                ("".into(), 1),
                ("Bach, J. S.".into(), 1),
                ("Telemann".into(), 2)
            ]
        );

        let mut filter = FilterSet::default();
        filter.toggle(FilterField::Composer, "Telemann");
        let columns = build_columns(
            &p,
            &[ColumnKind::Composer, ColumnKind::Artist],
            "",
            &filter,
            CountOf::Tracks,
        );
        assert_eq!(read(&columns[1].0), vec![("A".into(), 1), ("B".into(), 1)]);

        let mut unknown = FilterSet::default();
        unknown.toggle(FilterField::Composer, "");
        let columns = build_columns(
            &p,
            &[ColumnKind::Composer, ColumnKind::Artist],
            "",
            &unknown,
            CountOf::Tracks,
        );
        assert_eq!(read(&columns[1].0), vec![("C".into(), 1)]);
    }

    fn shown(values: &[Value]) -> Vec<(String, u32)> {
        values
            .iter()
            .map(|v| (v.value.clone(), v.shown_count()))
            .collect()
    }

    fn on_album(path: &str, artist: &str, album: &str, genre: &str) -> TrackRow {
        TrackRow {
            album: album.into(),
            genre: genre.into(),
            ..track(path, artist, 2000)
        }
    }

    #[test]
    fn a_column_counts_albums_once_each_and_the_album_column_keeps_tracks() {
        let p = projection(&[
            on_album("/1", "Aster", "One", "Rock; Pop"),
            on_album("/2", "Birch", "One", "Pop"),
            on_album("/3", "Aster", "One", "rock"),
            on_album("/4", "Aster", "Two", "Rock"),
        ]);
        let all = RowSet::All(&p);
        let listed = RowSet::Only((0..p.len() as u32).collect());
        let albums =
            |rows: &RowSet<'_>, kind| shown(&column_values(&p, kind, rows, &[], CountOf::Albums).0);

        for rows in [&all, &listed] {
            assert_eq!(
                albums(rows, ColumnKind::Artist),
                vec![("Aster".into(), 2), ("Birch".into(), 1)]
            );
            assert_eq!(albums(rows, ColumnKind::Year), vec![("2000".into(), 3)]);
            assert_eq!(
                albums(rows, ColumnKind::Album),
                vec![("One".into(), 3), ("Two".into(), 1)]
            );
            assert_eq!(
                albums(rows, ColumnKind::Genre)[0],
                ("Pop".into(), 2),
                "two artists' One are two albums"
            );
        }
    }

    #[test]
    fn an_album_shared_by_a_joined_artist_counts_once_for_each() {
        let by = |path: &str, artist: &str| TrackRow {
            album_artist: "Ann".into(),
            ..track(path, artist, 2000)
        };
        let p = projection(&[by("/1", "Ann; Bo"), by("/2", "Ann"), by("/3", "Bo")]);
        let (artists, _) = column_values(
            &p,
            ColumnKind::Artist,
            &RowSet::All(&p),
            &[],
            CountOf::Albums,
        );

        assert_eq!(shown(&artists), vec![("Ann".into(), 1), ("Bo".into(), 1)]);
        assert_eq!(read(&artists), vec![("Ann".into(), 2), ("Bo".into(), 2)]);
    }

    #[test]
    fn album_counts_follow_the_columns_before_and_the_sort() {
        let p = projection(&[
            on_album("/1", "Aster", "One", "Rock"),
            on_album("/2", "Aster", "Two", "Rock"),
            on_album("/3", "Aster", "Three", "Pop"),
            on_album("/4", "Birch", "Solo", "Rock"),
            on_album("/5", "Birch", "Solo", "Rock"),
            on_album("/6", "Birch", "Solo", "Rock"),
        ]);
        let index = Index::new(std::sync::Arc::new(p.sort_canonical()));
        let kinds = [ColumnKind::Genre, ColumnKind::Artist];
        let mut filter = FilterSet::default();
        filter.toggle(FilterField::Genre, "Rock");
        let sorted = |key| {
            let orders = [Order::default(), Order::by(key, true)];
            let mut built = build_columns(&p, &kinds, "", &filter, CountOf::Albums);
            order_columns(&p, &index, &kinds, &orders, &mut built);
            assert!(built[1].0.iter().all(|value| value.figure.is_none()));
            shown(&built[1].0)
        };

        assert_eq!(
            sorted(SortKey::Albums),
            vec![("Aster".into(), 2), ("Birch".into(), 1)],
            "the albums left by the genre, not the artist's three"
        );
        assert_eq!(
            sorted(SortKey::Tracks),
            vec![("Birch".into(), 3), ("Aster".into(), 2)],
            "a sort by tracks shows tracks"
        );
    }

    #[test]
    fn the_count_is_saved_only_when_its_albums() {
        let saved = serde_json::to_value(FilterConfig::default()).unwrap();
        assert!(saved.get("count").is_none());

        let albums = FilterConfig {
            count: CountOf::Albums,
            ..FilterConfig::default()
        };
        let saved = serde_json::to_value(&albums).unwrap();
        assert_eq!(saved["count"], "albums");
        let read: FilterConfig = serde_json::from_value(saved).unwrap();
        assert_eq!(read.count, CountOf::Albums);
    }

    fn mood() -> ExtraTag {
        ExtraTag::of_key("tag:mood").unwrap()
    }

    fn moody() -> Projection {
        let tagged = |path: &str, artist: &str, tags: &[(&str, &str)]| {
            let mut row = track(path, artist, 2001);
            row.custom_tags = tags
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect();
            row
        };

        projection(&[
            tagged("/m/1.flac", "A", &[("MOOD", "Warm")]),
            tagged("/m/2.flac", "B", &[("Mood", "Calm; Warm")]),
            tagged("/m/3.flac", "C", &[("Mood", "Warm"), ("Era", "Old, New")]),
            tagged("/m/4.flac", "D", &[]),
        ])
    }

    #[test]
    fn a_custom_tag_column_counts_picks_and_narrows() {
        let p = moody();
        let kind = ColumnKind::Extra(mood());
        let everything = vec![("".into(), 1), ("Calm".into(), 1), ("Warm".into(), 3)];
        let narrowed = |picks: &[&str]| {
            let mut filter = FilterSet::default();
            for pick in picks {
                filter.toggle(kind.field(), pick);
            }
            let columns = build_columns(
                &p,
                &[kind, ColumnKind::Artist],
                "",
                &filter,
                CountOf::Tracks,
            );
            assert_eq!(read(&columns[0].0), everything, "a column counts all rows");

            let picked = columns[0].0.iter().filter(|value| value.selected).count();
            assert_eq!(picked, picks.len());

            columns[1]
                .0
                .iter()
                .map(|value| value.value.clone())
                .collect::<String>()
        };

        assert_eq!(narrowed(&[]), "ABCD");
        assert_eq!(narrowed(&["Calm"]), "B");
        assert_eq!(narrowed(&["Calm", "Warm"]), "ABC");
        assert_eq!(narrowed(&["", "Calm"]), "BD");

        // The tag's own column lists what a column before it leaves.
        let mut filter = FilterSet::default();
        filter.toggle(FilterField::Artist, "B");
        let columns = build_columns(
            &p,
            &[ColumnKind::Artist, kind],
            "",
            &filter,
            CountOf::Tracks,
        );
        assert_eq!(
            read(&columns[1].0),
            vec![("Calm".into(), 1), ("Warm".into(), 1)]
        );
    }

    #[test]
    fn a_custom_tag_column_is_ordered_by_name_or_tracks() {
        let p = moody();
        let index = Index::new(std::sync::Arc::new(p.sort_canonical()));
        let kinds = [ColumnKind::Extra(mood())];
        let listed = |order: Order| -> Vec<String> {
            let mut built = build_columns(&p, &kinds, "", &FilterSet::default(), CountOf::Tracks);
            order_columns(&p, &index, &kinds, &[order], &mut built);
            built[0].0.iter().map(|value| value.value.clone()).collect()
        };

        assert_eq!(listed(Order::by(SortKey::Tracks, true))[0], "Warm");
        assert_eq!(
            listed(Order::by(SortKey::Extra(mood()), true))[..2],
            ["Warm", "Calm"]
        );
    }

    #[test]
    fn the_menus_offer_the_librarys_tags_and_a_shown_one_it_lacks() {
        let p = moody();
        let gone = ColumnKind::Extra(ExtraTag::of_key("tag:franchise").unwrap());
        let offered = ColumnKind::offered(Some(&p), &[gone, ColumnKind::Artist]);
        let lines = track_columns::grouped(offered.clone(), |kind| kind.group());
        let custom = lines
            .into_iter()
            .find(|(group, _)| *group == ColumnGroup::Custom)
            .map(|(_, kinds)| kinds)
            .unwrap();

        assert_eq!(custom.len(), 3, "era, mood and the one no track has");
        assert!(custom.contains(&gone));
        for tag in TextTag::STORED {
            let stored = ColumnKind::Extra(ExtraTag::of_text(tag).unwrap());
            assert!(offered.contains(&stored), "{tag:?}");
        }

        let (values, _) = column_values(&p, gone, &RowSet::All(&p), &[], CountOf::Tracks);
        assert_eq!(read(&values), vec![("".into(), 4)]);
    }

    #[test]
    fn a_custom_tag_column_is_saved_where_an_older_build_skips_it() {
        let gone = ExtraTag::of_key("tag:franchise").unwrap();
        let mut config = FilterConfig {
            columns: vec![
                ColumnKind::Extra(mood()),
                ColumnKind::Genre,
                ColumnKind::Extra(gone),
                ColumnKind::Album,
            ],
            ..FilterConfig::default()
        };
        let by_tracks = Order::by(SortKey::Tracks, true);
        config.set_order(ColumnKind::Extra(mood()), by_tracks.clone());
        config.set_order(ColumnKind::Genre, by_tracks.clone());

        let saved = serde_json::to_value(&config).unwrap();
        assert_eq!(saved["columns"], serde_json::json!(["genre", "album"]));
        assert_eq!(saved["orders"].as_object().unwrap().len(), 1);

        let read: FilterConfig = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(read.columns, config.columns);
        assert_eq!(read.order(ColumnKind::Extra(mood())), by_tracks);
        assert_eq!(read.order(ColumnKind::Genre), by_tracks);
        assert_eq!(serde_json::to_value(&read).unwrap(), saved);

        // A tag this build can't name costs its column alone.
        let mut newer = saved;
        newer["extra_columns"][0]["tag"] = "holotag".into();
        let read: FilterConfig = serde_json::from_value(newer).unwrap();
        assert_eq!(read.columns.len(), 3);
    }

    #[test]
    fn a_config_without_custom_tags_saves_as_before() {
        let saved = serde_json::to_value(FilterConfig::default()).unwrap();
        let fields = saved.as_object().unwrap();

        assert_eq!(saved["columns"], serde_json::json!(["artist", "album"]));
        assert!(!fields.contains_key("extra_columns"));
        assert!(!fields.contains_key("extra_orders"));

        let empty: FilterConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(empty.columns, [ColumnKind::Artist, ColumnKind::Album]);
    }

    #[test]
    fn the_add_button_is_saved_only_when_its_off() {
        let old: FilterConfig = serde_json::from_str(r#"{"columns":["genre"]}"#).unwrap();
        assert!(old.add_button, "a panel saved without the field has it");
        assert!(
            serde_json::to_value(&old)
                .unwrap()
                .get("add_button")
                .is_none()
        );

        let off = FilterConfig {
            add_button: false,
            ..old
        };
        let saved = serde_json::to_value(&off).unwrap();
        assert_eq!(saved["add_button"], false);
        let read: FilterConfig = serde_json::from_value(saved).unwrap();
        assert!(!read.add_button);
        assert_eq!(read.columns, off.columns);
    }

    #[test]
    fn a_saved_column_list_from_before_composer_still_loads() {
        let config: FilterConfig =
            serde_json::from_str(r#"{"columns":["genre","comment","albumartist"]}"#).unwrap();
        assert!(matches!(
            config.columns[..],
            [
                ColumnKind::Genre,
                ColumnKind::Comment,
                ColumnKind::AlbumArtist
            ]
        ));
    }

    #[test]
    fn the_cap_keeps_the_biggest_values_in_place() {
        let value = |name: &str, count: u32, selected: bool| Value {
            label: name.to_string().into(),
            value: name.to_string(),
            count,
            albums: None,
            figure: None,
            selected,
        };
        let (kept, dropped) = cap_values(
            vec![
                value("a", 1, false),
                value("b", 9, false),
                value("c", 4, false),
                value("d", 2, false),
            ],
            2,
        );
        assert_eq!(dropped, 2);
        assert_eq!(read(&kept), vec![("b".into(), 9), ("c".into(), 4)]);
    }

    #[test]
    fn the_value_lists_follow_the_columns_they_belong_to() {
        let pairs = |columns: &[&'static str], values: &[&'static str]| {
            columns
                .iter()
                .copied()
                .zip(values.iter().copied())
                .collect::<Vec<_>>()
        };
        let mut columns = vec!["artist", "album", "genre", "year"];
        let mut values = vec!["a", "b", "g", "y"];

        columns.remove(1);
        remove_slot(&mut values, 1);
        assert_eq!(
            pairs(&columns, &values),
            vec![("artist", "a"), ("genre", "g"), ("year", "y")]
        );

        let kind = columns.remove(0);
        let dest = 2.min(columns.len());
        columns.insert(dest, kind);
        move_slot(&mut values, 0, dest);
        assert_eq!(
            pairs(&columns, &values),
            vec![("genre", "g"), ("year", "y"), ("artist", "a")]
        );

        let kind = columns.remove(2);
        columns.insert(0, kind);
        move_slot(&mut values, 2, 0);
        assert_eq!(
            pairs(&columns, &values),
            vec![("artist", "a"), ("genre", "g"), ("year", "y")]
        );

        let mut unbuilt: Vec<&str> = Vec::new();
        remove_slot(&mut unbuilt, 2);
        move_slot(&mut unbuilt, 1, 0);
        assert!(unbuilt.is_empty());
    }

    #[test]
    fn the_cap_never_drops_a_pick() {
        let value = |name: &str, count: u32, selected: bool| Value {
            label: name.to_string().into(),
            value: name.to_string(),
            count,
            albums: None,
            figure: None,
            selected,
        };
        let (kept, dropped) = cap_values(
            vec![
                value("a", 1, true),
                value("b", 9, false),
                value("c", 4, false),
            ],
            1,
        );
        assert_eq!(dropped, 1);
        assert_eq!(read(&kept), vec![("a".into(), 1), ("b".into(), 9)]);
    }

    #[test]
    fn a_saved_column_list_with_no_orders_lists_by_name() {
        let config: FilterConfig = serde_json::from_str(r#"{"columns":["album","year"]}"#).unwrap();

        assert_eq!(
            config.order(ColumnKind::Album),
            Order::by(SortKey::Album, false)
        );
        assert_eq!(config.order(ColumnKind::Year), Order::default());
        assert!(
            serde_json::to_value(&config)
                .unwrap()
                .get("orders")
                .is_none(),
            "a config by name writes no orders"
        );
    }

    #[test]
    fn a_column_lists_its_values_in_the_order_of_their_units() {
        let p = projection(&[
            track("/a1", "Aster", 2001),
            track("/b1", "Birch", 1990),
            track("/c1", "Cedar", 2010),
        ]);
        let index = Index::new(std::sync::Arc::new(p.sort_canonical()));
        let kinds = [ColumnKind::Artist];
        let names = |built: &[(Vec<Value>, usize)]| -> Vec<String> {
            built[0].0.iter().map(|value| value.value.clone()).collect()
        };

        let mut built = build_columns(&p, &kinds, "", &FilterSet::default(), CountOf::Tracks);
        order_columns(
            &p,
            &index,
            &kinds,
            &[Order::by(SortKey::Year, false)],
            &mut built,
        );
        assert_eq!(names(&built), ["Birch", "Aster", "Cedar"], "oldest first");

        let mut built = build_columns(&p, &kinds, "", &FilterSet::default(), CountOf::Tracks);
        order_columns(&p, &index, &kinds, &[Order::default()], &mut built);
        assert_eq!(names(&built), ["Aster", "Birch", "Cedar"], "by name");
    }

    #[test]
    fn a_column_by_a_figure_shows_the_figure_each_value_was_placed_by() {
        let rated = |path: &str, artist: &str, album: &str, rating: u8| TrackRow {
            album: album.into(),
            rating,
            ..track(path, artist, 2000)
        };
        let p = projection(&[
            rated("/x1", "Aster", "Shared", 100),
            rated("/x2", "Birch", "Shared", 40),
            rated("/x3", "Cedar", "Solo", 60),
            rated("/x4", "Cedar", "Plain", 0),
        ]);
        let index = Index::new(std::sync::Arc::new(p.sort_canonical()));
        let kinds = [ColumnKind::Album];
        let shown = |built: &[(Vec<Value>, usize)]| -> Vec<(String, Option<Figure>)> {
            built[0]
                .0
                .iter()
                .map(|value| (value.value.clone(), value.figure.clone()))
                .collect()
        };

        let mut built = build_columns(&p, &kinds, "", &FilterSet::default(), CountOf::Tracks);
        order_columns(
            &p,
            &index,
            &kinds,
            &[Order::by(SortKey::Rating, true)],
            &mut built,
        );
        // Two artists' "Shared" are one value, placed and shown by the better rated.
        assert_eq!(
            shown(&built),
            [
                ("Shared".into(), Some(Figure::Of(LibraryValue::Rating(100)))),
                ("Solo".into(), Some(Figure::Of(LibraryValue::Rating(60)))),
                ("Plain".into(), Some(Figure::Unrated)),
            ]
        );

        let mut built = build_columns(&p, &kinds, "", &FilterSet::default(), CountOf::Tracks);
        order_columns(
            &p,
            &index,
            &kinds,
            &[Order::by(SortKey::Album, false)],
            &mut built,
        );
        assert!(shown(&built).iter().all(|(_, figure)| figure.is_none()));
        assert_eq!(
            read(&built[0].0)[1],
            ("Shared".into(), 2),
            "the count stays"
        );
    }

    #[test]
    fn a_column_by_tracks_goes_by_the_counts_it_shows() {
        let p = projection(&[
            track("/a1", "Aster", 1990),
            track("/a2", "Aster", 1990),
            track("/a3", "Aster", 2001),
            track("/a4", "Aster", 2001),
            track("/a5", "Aster", 2001),
            track("/b1", "Birch", 1990),
            track("/b2", "Birch", 1990),
            track("/b3", "Birch", 1990),
        ]);
        let index = Index::new(std::sync::Arc::new(p.sort_canonical()));
        let kinds = [ColumnKind::Year, ColumnKind::Artist];
        let orders = [Order::default(), Order::by(SortKey::Tracks, true)];

        let mut filter = FilterSet::default();
        filter.toggle(FilterField::Year, "1990");
        let mut built = build_columns(&p, &kinds, "", &filter, CountOf::Tracks);
        order_columns(&p, &index, &kinds, &orders, &mut built);

        assert_eq!(
            read(&built[1].0),
            vec![("Birch".into(), 3), ("Aster".into(), 2)],
            "Aster has more tracks in all, and fewer in 1990"
        );
    }
}
