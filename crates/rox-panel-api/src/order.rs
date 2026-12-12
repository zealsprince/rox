use gpui::{
    AnyElement, App, Context, Corner, Entity, FocusHandle, KeyBinding, KeyDownEvent, MouseButton,
    Pixels, SharedString, Window, actions, div, prelude::*, px, relative, svg,
};
use gpui_component::Selectable;
use gpui_component::menu::PopupMenu;
use gpui_component::popover::Popover;
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_library::order::{Cut, Kind, Order, Sort, Value, choices, head_rows};
use rox_library::projection::SortKey;
use rox_panel_kit::ui::{Query, Rows, Section, menu_button};
use rox_services::catalog::Library;

use crate::panel::{self, PanelSettings};
use crate::panel_settings;

actions!(order_list, [NextBlock]);

const LIST_CONTEXT: &str = "OrderList";

const SECTION: &str = "sorting";

/// The window's root binds Tab to move focus, and a binding runs before any key listener.
/// These are in the list's own context, which is deeper than the root's and wins.
pub fn bindings() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("tab", NextBlock, Some(LIST_CONTEXT)),
        KeyBinding::new("shift-tab", NextBlock, Some(LIST_CONTEXT)),
    ]
}

const ROW_H: Pixels = px(22.);

const LIST_MIN_W: Pixels = px(220.);
const PREVIEW_W: Pixels = px(280.);

/// The room the list is taken to need when deciding whether the preview fits beside it in
/// the window.
const LIST_ROOM: Pixels = px(340.);

/// The fewest of the library's things the preview shows.
const PREVIEW_ROWS: usize = 8;

/// What a list of tracks can gather under headings, the first being no headings.
pub const GROUPS: [Option<Kind>; 6] = [
    None,
    Some(Kind::Album),
    Some(Kind::Artist),
    Some(Kind::Genre),
    Some(Kind::Year),
    Some(Kind::Composer),
];

/// Where a control's list is drawn: in the panel, or on the panel's customize page. One
/// control serves both, and its list opens in the one that asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Site {
    Panel,
    Page,
}

impl Site {
    fn id(self) -> &'static str {
        match self {
            Site::Panel => "order",

            Site::Page => "order-page",
        }
    }
}

/// A panel that sorts what it lists.
pub trait Ordered: PanelSettings {
    /// The order of what the control lists: of the groups in a panel that has its headings
    /// on, of the items in any other.
    fn order(&self, cx: &App) -> Order;

    fn order_control(&self) -> &Entity<OrderControl>;

    /// Keeps `order` and sorts by it.
    fn set_order(&mut self, order: Order, cx: &mut Context<Self>);

    /// Whether the button shows in the panel's header. The list opens by its key binding
    /// either way.
    fn order_shown(&self) -> bool;

    fn show_order(&mut self, on: bool, cx: &mut Context<Self>);

    /// What the panel's headings gather by, for a panel that draws headings: `Some(None)`
    /// with them off.
    fn grouping(&self, _cx: &App) -> Option<Option<Kind>> {
        None
    }

    fn set_grouping(&mut self, _group: Option<Kind>, _cx: &mut Context<Self>) {}

    /// A sort the panel runs that is none of the list's orders, by its name and whether it
    /// descends. The button names it while it's on, and picking an order ends it.
    fn sort_outside(&self, _cx: &App) -> Option<(SharedString, bool)> {
        None
    }

    /// The button that names the order and opens the list of them.
    fn order_button(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.order_shown()
            .then(|| list(self, Site::Panel, true, window, cx))
    }

    /// Where the list opens from in a panel that shows no button: a point at the top right
    /// corner of whatever holds it.
    fn order_anchor(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        (!self.order_shown()).then(|| {
            div()
                .absolute()
                .top_0()
                .right_0()
                .child(list(self, Site::Panel, false, window, cx))
                .into_any_element()
        })
    }

    /// Opens the list with the keyboard on it.
    fn pick_order(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let order = self.order(cx);
        let group = self.grouping(cx);
        self.order_control()
            .clone()
            .update(cx, |control, cx| control.open(&order, group, window, cx));
        cx.notify();
    }
}

/// The panel-menu row that shows or hides the button.
pub fn shown_item<P: Ordered>(menu: PopupMenu, panel: &Entity<P>) -> PopupMenu {
    menu.item(panel::check_row(
        rox_i18n::t!("order-button"),
        Some(icons::ARROW_UP),
        |this: &P| this.order_shown(),
        |this, cx| {
            let on = !this.order_shown();
            this.show_order(on, cx);
        },
        panel,
    ))
}

/// The panel's order and the switch for its button, as a section of the customize page.
pub fn section<P: Ordered>(
    panel: &P,
    q: &Query,
    window: &mut Window,
    cx: &mut Context<P>,
) -> Section {
    titled(q, |rows| page_rows(rows, panel, window, cx))
}

/// The customize page's sorting section, holding the rows `build` gives it.
pub fn titled(q: &Query, build: impl FnOnce(Rows) -> Rows) -> Section {
    Section::new(
        q,
        icons::LIST_ORDERED,
        rox_i18n::t!("order-section"),
        None,
        build,
    )
    .named(SECTION)
}

/// The two rows every sorting section has: the order, picked from the same list the
/// panel's button opens, and the switch for that button.
pub fn page_rows<'a, P: Ordered>(
    rows: Rows<'a>,
    panel: &P,
    window: &mut Window,
    cx: &mut Context<P>,
) -> Rows<'a> {
    let order = list(panel, Site::Page, true, window, cx);
    let shown = panel::toggle(
        panel.order_shown(),
        |this: &mut P, on, cx| this.show_order(on, cx),
        cx,
    );

    rows.keyed("order-sort-by", &["sort", "order", "arrange"], order)
        .keyed("order-button", &["sort", "order", "header"], shown)
}

/// Whether `order` uses a play count or a listen's time, which change as tracks play.
pub fn by_listens(order: &Order) -> bool {
    order
        .sorts()
        .iter()
        .any(|sort| matches!(sort.key, SortKey::Plays | SortKey::LastPlayed))
}

/// A key the open list takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Up,
    Down,
    First,
    Last,
    Left,
    Right,
    Apply,
    /// On to the list's other block.
    Next,
}

impl Press {
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "up" => Some(Self::Up),

            "down" => Some(Self::Down),

            "home" => Some(Self::First),

            "end" => Some(Self::Last),

            "left" => Some(Self::Left),

            "right" => Some(Self::Right),

            "enter" | "space" => Some(Self::Apply),

            _ => None,
        }
    }
}

/// The blocks of an open list: the row of groupings, in a panel that has one, the orders
/// under it, and the entry at the foot that opens the panel's settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    Groups,
    Orders,
    Foot,
}

/// What a press or a click on the open list asks of the panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Picked {
    Order(Order),
    Group(Option<Kind>),
    Settings,
}

/// The open list: which kind's orders it holds and where the keyboard is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picker {
    kind: Kind,
    cursor: usize,
    /// The keyboard's place on the row of groupings, in a list that has the row.
    group: Option<usize>,
    foot: bool,
    block: Block,
}

impl Picker {
    /// The cursor starts on the row `order` is. `group` is the panel's grouping, for a panel
    /// that has one.
    pub fn new(kind: Kind, order: &Order, group: Option<Option<Kind>>) -> Self {
        Self {
            kind,
            cursor: order.choice(kind).unwrap_or(0),
            group: group.map(|group| GROUPS.iter().position(|g| *g == group).unwrap_or(0)),
            foot: false,
            block: Block::Orders,
        }
    }

    pub fn footed(mut self) -> Self {
        self.foot = true;
        self
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn block(&self) -> Block {
        self.block
    }

    /// How many lines the list has under the label of its orders, the row of groupings
    /// counting two with its own label. The preview beside the list fills as many.
    pub fn lines(&self) -> usize {
        let groups = if self.group.is_some() { 2 } else { 0 };

        choices(self.kind).len() + groups + usize::from(self.foot)
    }

    /// The keyboard's place on the row of groupings while it's on that row.
    pub fn group_cursor(&self) -> Option<usize> {
        self.group.filter(|_| self.block == Block::Groups)
    }

    /// Takes the orders of another kind, the keyboard staying in the block it's in.
    fn relist(&mut self, kind: Kind, order: &Order) {
        self.kind = kind;
        self.cursor = order.choice(kind).unwrap_or(0);
    }

    /// Moves the keyboard, or returns what the press asks for.
    pub fn press(&mut self, press: Press, order: &Order) -> Option<Picked> {
        match self.block {
            Block::Groups => self.press_group(press),

            Block::Orders => self.press_order(press, order),

            Block::Foot => self.press_foot(press),
        }
    }

    fn press_group(&mut self, press: Press) -> Option<Picked> {
        let at = self.group?;
        let last = GROUPS.len() - 1;

        match press {
            Press::Left => self.group = Some(at.saturating_sub(1)),

            Press::Right => self.group = Some((at + 1).min(last)),

            Press::First => self.group = Some(0),

            Press::Last => self.group = Some(last),

            Press::Apply => return Some(Picked::Group(GROUPS[at])),

            Press::Down | Press::Next => self.block = Block::Orders,

            Press::Up => {}
        }

        None
    }

    fn press_order(&mut self, press: Press, order: &Order) -> Option<Picked> {
        if press == Press::Next && self.foot {
            self.block = Block::Foot;
            return None;
        }

        if press == Press::Next || (press == Press::Up && self.cursor == 0) {
            if self.group.is_some() {
                self.block = Block::Groups;
            }
            return None;
        }

        let last = choices(self.kind).len().checked_sub(1)?;

        match press {
            Press::Up => self.cursor = self.cursor.saturating_sub(1),

            Press::Down if self.cursor == last && self.foot => self.block = Block::Foot,

            Press::Down => self.cursor = (self.cursor + 1).min(last),

            Press::First => self.cursor = 0,

            Press::Last => self.cursor = last,

            Press::Left | Press::Right => return Some(Picked::Order(self.flipped(order))),

            Press::Apply => return self.pick(self.cursor, order).map(Picked::Order),

            Press::Next => {}
        }

        None
    }

    fn press_foot(&mut self, press: Press) -> Option<Picked> {
        match press {
            Press::Up => self.block = Block::Orders,

            Press::Next if self.group.is_some() => self.block = Block::Groups,

            Press::Next => self.block = Block::Orders,

            Press::Apply => return Some(Picked::Settings),

            _ => {}
        }

        None
    }

    fn flipped(&self, order: &Order) -> Order {
        order.flipped(self.kind).settled(self.kind)
    }

    /// The order the row under the cursor stands for, with every sort spelled out: `order`
    /// on the row it is, and on any other row the order a pick would give.
    pub fn pointed(&self, order: &Order) -> Order {
        let on_it = order.choice(self.kind) == Some(self.cursor);

        let pointed = match choices(self.kind).get(self.cursor) {
            Some(choice) if !on_it => Order::of(choice),

            _ => order.clone(),
        };

        pointed.spelled(self.kind)
    }

    /// Puts the keyboard on the order row the pointer is over. Whether that moved it.
    pub fn point_row(&mut self, row: usize) -> bool {
        if row >= choices(self.kind).len() || (self.block, self.cursor) == (Block::Orders, row) {
            return false;
        }

        self.cursor = row;
        self.block = Block::Orders;
        true
    }

    /// Puts the keyboard on the settings entry the pointer is over. Whether that moved it.
    pub fn point_foot(&mut self) -> bool {
        if !self.foot || self.block == Block::Foot {
            return false;
        }

        self.block = Block::Foot;
        true
    }

    /// Picking a row takes its order. Picking the row `order` already is turns it round.
    pub fn pick(&mut self, row: usize, order: &Order) -> Option<Order> {
        let choice = choices(self.kind).get(row)?;
        self.cursor = row;
        self.block = Block::Orders;

        if order.choice(self.kind) == Some(row) {
            Some(self.flipped(order))
        } else {
            Some(Order::of(choice).settled(self.kind))
        }
    }

    /// Picking a grouping puts the keyboard on it.
    pub fn pick_group(&mut self, at: usize) -> Option<Picked> {
        let group = *GROUPS.get(at)?;
        self.group.as_mut().map(|cursor| *cursor = at)?;
        self.block = Block::Groups;

        Some(Picked::Group(group))
    }
}

pub struct OrderControl {
    kind: Kind,
    cut: Option<Cut>,
    library: Entity<Library>,
    focus: FocusHandle,
    picker: Picker,
    open: Option<Site>,
    preview: Vec<PreviewRow>,
    return_to: Option<FocusHandle>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct PreviewRow {
    name: SharedString,
    values: Vec<SharedString>,
}

impl OrderControl {
    /// A control listing the orders of `kind`. `cut` is how the panel gathers what it
    /// lists, which the preview reads the library by. A list of tracks has none.
    pub fn new(
        kind: Kind,
        cut: Option<Cut>,
        library: Entity<Library>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            kind,
            cut,
            library,
            focus: cx.focus_handle(),
            picker: Picker::new(kind, &Order::default(), None),
            open: None,
            preview: Vec::new(),
            return_to: None,
        }
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// Lists another kind's orders, `order` being the panel's order for it.
    pub fn relist(&mut self, kind: Kind, cut: Option<Cut>, order: &Order, cx: &mut Context<Self>) {
        self.kind = kind;
        self.cut = cut;
        self.picker.relist(kind, order);

        if self.open.is_some() {
            self.refresh(order, cx);
        }
    }

    // The popover moves focus only when its trigger is clicked. Opened by a key, the list
    // is focused here and focus goes back to `return_to` on close.
    fn open(
        &mut self,
        order: &Order,
        group: Option<Option<Kind>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.open.is_some() {
            return;
        }

        self.return_to = window.focused(cx);
        self.opened(Site::Panel, order, group, cx);
        self.focus.focus(window);
    }

    fn opened(
        &mut self,
        site: Site,
        order: &Order,
        group: Option<Option<Kind>>,
        cx: &mut Context<Self>,
    ) {
        let picker = Picker::new(self.kind, order, group);

        self.open = Some(site);
        self.picker = match site {
            Site::Panel => picker.footed(),

            // The page's own list is in the window the entry would open.
            Site::Page => picker,
        };
        self.refresh(order, cx);
    }

    fn closed(&mut self, window: &mut Window) {
        self.open = None;

        if let Some(before) = self.return_to.take() {
            window.focus(&before);
        }
    }

    /// Closes the list without handing focus back, for an entry that opens a window.
    fn dismiss(&mut self) {
        self.open = None;
        self.return_to = None;
    }

    fn press(&mut self, press: Press, order: &Order, cx: &mut Context<Self>) -> Option<Picked> {
        let picked = self.picker.press(press, order);
        if picked.is_none() {
            self.refresh(order, cx);
        }

        picked
    }

    fn point_row(&mut self, row: usize, order: &Order, cx: &mut Context<Self>) -> bool {
        let moved = self.picker.point_row(row);
        if moved {
            self.refresh(order, cx);
        }

        moved
    }

    fn refresh(&mut self, order: &Order, cx: &mut Context<Self>) {
        let pointed = self.picker.pointed(order);
        let count = self.picker.lines().max(PREVIEW_ROWS);

        self.preview = preview(self.cut, &pointed, count, self.library.read(cx));
    }
}

/// The first `count` things of the library under `order`: units of `cut`, or tracks with
/// none.
fn preview(cut: Option<Cut>, order: &Order, count: usize, library: &Library) -> Vec<PreviewRow> {
    let Some(projection) = library.projection() else {
        return Vec::new();
    };

    let shown = match cut {
        Some(cut) => match library.units(cut) {
            Some(units) => units.head(projection, order, count),

            None => Vec::new(),
        },

        None => head_rows(projection, &library.order(), order, count),
    };

    shown
        .into_iter()
        .map(|shown| PreviewRow {
            name: match &shown.name {
                Some(name) => value_text(name),

                None => rox_i18n::t!("head-unknown"),
            },
            values: shown
                .values
                .iter()
                .map(|value| value.as_ref().map(value_text).unwrap_or_default())
                .collect(),
        })
        .collect()
}

pub fn value_text(value: &Value) -> SharedString {
    match value {
        Value::Name(name) => name.clone().into(),

        Value::Date(date) if date.month > 0 && date.day > 0 => {
            rox_i18n::format::format_date(date.year as i32, date.month, date.day).into()
        }

        Value::Date(date) => date.year.to_string().into(),

        Value::Time(at) => rox_core::fmt::fmt_date(*at).into(),

        Value::Count(count) => rox_i18n::format::format_int(*count as i64).into(),

        Value::Milliseconds(ms) => rox_core::fmt::fmt_total(*ms).into(),

        Value::Rating(rating) => rox_library::rating::display(*rating).into(),
    }
}

/// What a key is called in a list of `kind` gathered by `cut`. The album artist goes by
/// that name wherever it's the one meant, and "Artist" alone is a track's own. A list of
/// track artists sorts by the name each of them has, which is the track's. A year's own key
/// is the year.
pub fn key_label(kind: Kind, cut: Option<Cut>, key: SortKey) -> SharedString {
    match key {
        SortKey::AlbumArtist if cut == Some(Cut::TrackArtist) => rox_i18n::t!("order-key-artist"),

        SortKey::AlbumArtist => rox_i18n::t!("filter-field-album-artist"),

        SortKey::Artist => rox_i18n::t!("order-key-artist"),

        SortKey::Album => rox_i18n::t!("order-key-album"),

        SortKey::Year if kind == Kind::Year => rox_i18n::t!("head-piece-year"),

        SortKey::Year => rox_i18n::t!("order-key-release-date"),

        SortKey::Added => rox_i18n::t!("order-key-added"),

        SortKey::LastPlayed => rox_i18n::t!("order-key-last-played"),

        SortKey::Plays => rox_i18n::t!("order-key-plays"),

        SortKey::Rating => rox_i18n::t!("order-key-rating"),

        SortKey::Duration => rox_i18n::t!("order-key-length"),

        SortKey::Tracks => rox_i18n::t!("order-key-tracks"),

        SortKey::Albums => rox_i18n::t!("order-key-albums"),

        SortKey::Title => rox_i18n::t!("info-item-title"),

        SortKey::TitleSort => rox_i18n::t!("columns-title-sort"),

        SortKey::ArtistSort => rox_i18n::t!("columns-artist-sort"),

        SortKey::AlbumArtistSort => rox_i18n::t!("columns-album-artist-sort"),

        SortKey::AlbumSort => rox_i18n::t!("columns-album-sort"),

        SortKey::Genre => rox_i18n::t!("head-piece-genre"),

        SortKey::Comment => rox_i18n::t!("metadata-field-comment"),

        SortKey::Composer => rox_i18n::t!("tags-field-composer"),

        SortKey::TrackNo => "#".into(),

        SortKey::Codec => rox_i18n::t!("columns-codec"),

        SortKey::Source => rox_i18n::t!("columns-source"),

        SortKey::Bitrate => rox_i18n::t!("columns-kbps"),

        SortKey::SampleRate => rox_i18n::t!("columns-khz"),

        SortKey::BitDepth => rox_i18n::t!("columns-bits"),

        SortKey::TrackGain | SortKey::AlbumGain => rox_i18n::t!("columns-gain"),

        SortKey::Bpm => rox_i18n::t!("columns-bpm"),
    }
}

/// What a grouping is called wherever one is picked. Headings by artist gather by the
/// album's.
pub fn group_label(group: Option<Kind>) -> SharedString {
    match group {
        None | Some(Kind::Track) => rox_i18n::t!("headers-off"),

        Some(Kind::Album) => rox_i18n::t!("head-piece-album"),

        Some(Kind::Artist) => rox_i18n::t!("filter-field-album-artist"),

        Some(Kind::Genre) => rox_i18n::t!("head-piece-genre"),

        Some(Kind::Year) => rox_i18n::t!("head-piece-year"),

        Some(Kind::Composer) => rox_i18n::t!("tags-field-composer"),
    }
}

fn keys_label(
    kind: Kind,
    cut: Option<Cut>,
    keys: impl IntoIterator<Item = SortKey>,
) -> SharedString {
    let mut labels = keys.into_iter().map(|key| key_label(kind, cut, key));
    let Some(first) = labels.next() else {
        return SharedString::default();
    };

    labels.fold(first, |so_far, next| {
        rox_i18n::t!(
            "order-then",
            first = so_far.to_string(),
            second = next.to_string()
        )
    })
}

/// What the button calls `order`: its keys, the leading one first. Base order goes by the
/// keys of the kind's first choice.
pub fn order_label(kind: Kind, cut: Option<Cut>, order: &Order) -> SharedString {
    match order.choice(kind) {
        Some(row) => keys_label(kind, cut, choices(kind)[row].keys.iter().copied()),

        None => keys_label(kind, cut, order.sorts().iter().map(|sort| sort.key)),
    }
}

/// What the block of orders is headed by. A panel with a row of groupings sorts its groups
/// while it shows any, and its tracks while it shows none.
fn orders_label(kind: Kind, grouped: bool) -> SharedString {
    match (grouped, kind) {
        (false, _) => rox_i18n::t!("order-sort-by"),

        (true, Kind::Track) => rox_i18n::t!("order-sort-tracks-by"),

        (true, _) => rox_i18n::t!("order-sort-groups-by"),
    }
}

fn arrow(sort: Option<Sort>) -> &'static str {
    arrow_for(sort.is_some_and(|sort| sort.descending))
}

fn arrow_for(descending: bool) -> &'static str {
    if descending {
        icons::ARROW_DOWN
    } else {
        icons::ARROW_UP
    }
}

/// The popover's trigger in a panel that shows no button: nothing to see or to click.
#[derive(IntoElement)]
struct Anchor;

impl Selectable for Anchor {
    fn selected(self, _: bool) -> Self {
        self
    }

    fn is_selected(&self) -> bool {
        false
    }
}

impl RenderOnce for Anchor {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
    }
}

fn list<P: Ordered>(
    panel: &P,
    site: Site,
    button: bool,
    window: &mut Window,
    cx: &mut Context<P>,
) -> AnyElement {
    let control = panel.order_control().clone();
    let order = panel.order(cx);
    let group = panel.grouping(cx);
    let outside = panel.sort_outside(cx);
    let host = cx.entity().downgrade();
    let view = window.current_view();

    let state = control.read(cx);
    let kind = state.kind;
    let cut = state.cut;
    let focus = state.focus.clone();
    let open = state.open == Some(site);
    let leading = order.leading(kind);

    let apply = {
        let control = control.clone();
        move |picked: Option<Picked>, cx: &mut App| {
            match picked {
                Some(Picked::Order(next)) => {
                    control.update(cx, |control, cx| control.refresh(&next, cx));
                    host.update(cx, |panel, cx| panel.set_order(next, cx)).ok();
                }

                Some(Picked::Group(group)) => {
                    host.update(cx, |panel, cx| panel.set_grouping(group, cx))
                        .ok();
                }

                Some(Picked::Settings) => {
                    control.update(cx, |control, _| control.dismiss());

                    if let Some(panel) = host.upgrade() {
                        cx.defer(move |cx| panel_settings::open_section(panel, SECTION, cx));
                    }
                }

                None => {}
            }
            cx.notify(view);
        }
    };

    let popover = Popover::new(site.id())
        .appearance(false)
        .anchor(Corner::TopRight)
        .track_focus(&focus)
        .open(open)
        .on_open_change({
            let control = control.clone();
            let order = order.clone();
            move |open, window, cx| {
                control.update(cx, |control, cx| {
                    if *open {
                        control.opened(site, &order, group, cx);
                    } else {
                        control.closed(window);
                    }
                });
                cx.notify(view);
            }
        });
    let popover = if button {
        let (label, icon) = match &outside {
            Some((name, descending)) => (name.clone(), arrow_for(*descending)),

            None => (order_label(kind, cut, &order), arrow(leading)),
        };

        popover.trigger(menu_button("order-trigger", label, icon))
    } else {
        popover.trigger(Anchor)
    };
    let outside = outside.is_some();

    popover
        .content(move |_, window, cx| {
            let state = control.read(cx);
            let cursor = state.picker.cursor();
            let block = state.picker.block();
            let group_cursor = state.picker.group_cursor();
            let picked = order.choice(kind).filter(|_| !outside);

            let fits = window.viewport_size().width >= LIST_ROOM + PREVIEW_W;
            let preview = Some(state.preview.clone())
                .filter(|rows| fits && !rows.is_empty())
                .map(preview_pane);

            let groups = group.map(|current| {
                let segments = GROUPS.iter().enumerate().map(|(at, &choice)| {
                    let control = control.clone();
                    let apply = apply.clone();

                    segment(
                        group_label(choice),
                        choice == current,
                        group_cursor == Some(at),
                    )
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        window.prevent_default();
                        let picked = control.update(cx, |control, _| control.picker.pick_group(at));
                        apply(picked, cx);
                    })
                });

                div()
                    .flex()
                    .flex_col()
                    .pb(tokens::SPACE_XS)
                    .mb(tokens::SPACE_XS)
                    .border_b_1()
                    .border_color(palette::border_light())
                    .child(block_label(rox_i18n::t!("library-group-by")))
                    .child(div().flex().flex_row().gap(px(2.)).children(segments))
            });

            let rows = choices(kind).iter().enumerate().map(|(row, choice)| {
                let direction = (picked == Some(row)).then(|| arrow(leading));
                let pick = {
                    let control = control.clone();
                    let order = order.clone();
                    let apply = apply.clone();
                    move |cx: &mut App| {
                        let next =
                            control.update(cx, |control, _| control.picker.pick(row, &order));
                        apply(next.map(Picked::Order), cx);
                    }
                };
                let point = {
                    let control = control.clone();
                    let order = order.clone();
                    move |cx: &mut App| {
                        if control.update(cx, |control, cx| control.point_row(row, &order, cx)) {
                            cx.notify(view);
                        }
                    }
                };

                list_row(
                    keys_label(kind, cut, choice.keys.iter().copied()),
                    direction,
                    block == Block::Orders && row == cursor,
                )
                .on_mouse_move(move |_, _, cx| point(cx))
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    window.prevent_default();
                    pick(cx);
                })
            });

            let foot = (site == Site::Panel).then(|| {
                let point = control.clone();
                let apply = apply.clone();

                div()
                    .mt(tokens::SPACE_XS)
                    .pt(tokens::SPACE_XS)
                    .border_t_1()
                    .border_color(palette::border_light())
                    .child(
                        foot_row(rox_i18n::t!("order-settings"), block == Block::Foot)
                            .on_mouse_move(move |_, _, cx| {
                                if point.update(cx, |control, _| control.picker.point_foot()) {
                                    cx.notify(view);
                                }
                            })
                            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                window.prevent_default();
                                apply(Some(Picked::Settings), cx);
                            }),
                    )
            });

            let list = div()
                .min_w(LIST_MIN_W)
                .p(tokens::SPACE_XS)
                .flex()
                .flex_col()
                .children(groups)
                .child(block_label(orders_label(kind, group.is_some())))
                .children(rows)
                .children(foot);

            div()
                .flex()
                .flex_row()
                .bg(palette::bg_menu_opaque())
                .rounded(tokens::RADIUS)
                .border_1()
                .border_color(palette::border_light())
                .shadow_md()
                .text_xs()
                .track_focus(&focus)
                // Bindings run before key listeners. This context keeps the playback and
                // seek bindings off space and the arrows while the list has focus.
                .key_context(format!("MenuNav {LIST_CONTEXT}").as_str())
                .on_action({
                    let control = control.clone();
                    let order = order.clone();
                    let apply = apply.clone();
                    move |_: &NextBlock, _, cx| {
                        let picked = control
                            .update(cx, |control, cx| control.press(Press::Next, &order, cx));
                        apply(picked, cx);
                    }
                })
                .on_key_down({
                    let control = control.clone();
                    let order = order.clone();
                    let apply = apply.clone();
                    move |event: &KeyDownEvent, _, cx| {
                        if event.keystroke.modifiers.modified() {
                            return;
                        }
                        let Some(press) = Press::from_key(&event.keystroke.key) else {
                            return;
                        };

                        cx.stop_propagation();
                        let picked =
                            control.update(cx, |control, cx| control.press(press, &order, cx));
                        apply(picked, cx);
                    }
                })
                .children(preview)
                .child(list)
        })
        .into_any_element()
}

fn block_label(label: SharedString) -> gpui::Div {
    div()
        .h(ROW_H)
        .flex()
        .items_center()
        .px(tokens::SPACE_SM)
        .whitespace_nowrap()
        .text_color(palette::text_muted())
        .child(label)
}

fn segment(label: SharedString, current: bool, cursor: bool) -> gpui::Div {
    div()
        .flex_none()
        .h(ROW_H)
        .flex()
        .items_center()
        .px(px(6.))
        .rounded(tokens::RADIUS)
        .cursor_pointer()
        .whitespace_nowrap()
        .when(current, |d| {
            d.bg(palette::bg_control_active())
                .text_color(palette::accent())
        })
        .when(cursor && !current, |d| d.bg(palette::bg_menu_hover()))
        .when(cursor, |d| d.border_1().border_color(palette::accent()))
        .hover(|d| d.bg(palette::bg_menu_hover()))
        .child(label)
}

/// The pointer puts the cursor on the row it's over, so the cursor's fill is the only one a
/// row takes and the preview is always of the filled row.
fn list_row(label: SharedString, direction: Option<&'static str>, cursor: bool) -> gpui::Div {
    div()
        .h(ROW_H)
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_SM)
        .px(tokens::SPACE_SM)
        .rounded(tokens::RADIUS)
        .cursor_pointer()
        .when(cursor, |d| d.bg(palette::bg_menu_hover()))
        .child(div().flex_1().whitespace_nowrap().child(label))
        .child(
            div()
                .flex_none()
                .size(px(12.))
                .when_some(direction, |d, path| {
                    d.child(svg().path(path).size(px(12.)).text_color(palette::accent()))
                }),
        )
}

fn foot_row(label: SharedString, cursor: bool) -> gpui::Div {
    div()
        .h(ROW_H)
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_SM)
        .px(tokens::SPACE_SM)
        .rounded(tokens::RADIUS)
        .cursor_pointer()
        .when(cursor, |d| d.bg(palette::bg_menu_hover()))
        .child(
            svg()
                .path(icons::SETTINGS)
                .size(px(12.))
                .flex_none()
                .text_color(palette::text_muted()),
        )
        .child(div().flex_1().whitespace_nowrap().child(label))
}

fn preview_pane(rows: Vec<PreviewRow>) -> gpui::Div {
    let lines = rows.into_iter().map(|row| {
        let values = row.values.into_iter().map(|value| {
            div()
                .flex_shrink()
                .min_w_0()
                .max_w(relative(0.4))
                .truncate()
                .text_color(palette::text_muted())
                .child(value)
        });

        div()
            .h(ROW_H)
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .px(tokens::SPACE_SM)
            .child(div().flex_1().min_w_0().truncate().child(row.name))
            .children(values)
    });

    div()
        .w(PREVIEW_W)
        .flex_none()
        .p(tokens::SPACE_XS)
        .flex()
        .flex_col()
        .border_r_1()
        .border_color(palette::border_light())
        .child(block_label(rox_i18n::t!("order-first-in-list")))
        .children(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn by(key: SortKey, descending: bool) -> Order {
        Order::by(key, descending)
    }

    fn order_of(picked: Option<Picked>) -> Order {
        match picked {
            Some(Picked::Order(order)) => order,

            other => panic!("expected an order, got {other:?}"),
        }
    }

    #[test]
    fn the_cursor_opens_on_the_order_in_use() {
        let at = |order: &Order| Picker::new(Kind::Album, order, None).cursor();

        assert_eq!(at(&Order::default()), 0);
        assert_eq!(at(&by(SortKey::Added, true)), 4);
        assert_eq!(at(&by(SortKey::Bpm, false)), 0);
    }

    #[test]
    fn arrows_move_the_cursor_and_stop_at_the_ends() {
        let order = Order::default();
        let mut picker = Picker::new(Kind::Album, &order, None);
        let last = choices(Kind::Album).len() - 1;

        assert_eq!(picker.press(Press::Up, &order), None);
        assert_eq!(picker.cursor(), 0);

        assert_eq!(picker.press(Press::Down, &order), None);
        assert_eq!(picker.press(Press::Down, &order), None);
        assert_eq!(picker.cursor(), 2);

        assert_eq!(picker.press(Press::Last, &order), None);
        assert_eq!(picker.press(Press::Down, &order), None);
        assert_eq!(picker.cursor(), last);

        assert_eq!(picker.press(Press::First, &order), None);
        assert_eq!(picker.cursor(), 0);
    }

    #[test]
    fn applying_a_row_takes_its_order_and_applying_it_again_turns_it_round() {
        let mut order = Order::default();
        let mut picker = Picker::new(Kind::Album, &order, None);

        picker.press(Press::Down, &order);
        picker.press(Press::Down, &order);
        picker.press(Press::Down, &order);
        order = order_of(picker.press(Press::Apply, &order));
        assert_eq!(order, by(SortKey::Year, false));

        order = order_of(picker.press(Press::Apply, &order));
        assert_eq!(order, by(SortKey::Year, true));

        order = picker.pick(4, &order).unwrap();
        assert_eq!(order, by(SortKey::Added, true), "newest first on a pick");
        assert_eq!(picker.cursor(), 4);

        order = picker.pick(4, &order).unwrap();
        assert_eq!(order, by(SortKey::Added, false));

        assert_eq!(picker.pick(99, &order), None);
    }

    #[test]
    fn the_first_row_is_base_order_and_turns_round_and_back() {
        let mut picker = Picker::new(Kind::Album, &by(SortKey::Plays, true), None);

        let order = picker.pick(0, &by(SortKey::Plays, true)).unwrap();
        assert!(order.is_base(), "the first row ascending is base order");

        let order = picker.pick(0, &order).unwrap();
        assert_eq!(order, by(SortKey::AlbumArtist, true));

        let order = picker.pick(0, &order).unwrap();
        assert!(order.is_base());
    }

    #[test]
    fn a_flip_turns_the_order_in_use_wherever_the_cursor_is() {
        let order = by(SortKey::Plays, true);
        let mut picker = Picker::new(Kind::Album, &order, None);
        picker.press(Press::First, &order);

        assert_eq!(
            order_of(picker.press(Press::Left, &order)),
            by(SortKey::Plays, false)
        );
        assert_eq!(picker.cursor(), 0);

        assert_eq!(
            order_of(picker.press(Press::Right, &Order::default())),
            by(SortKey::AlbumArtist, true),
            "base order turns round on its leading key"
        );
    }

    #[test]
    fn tab_walks_between_the_groupings_and_the_orders() {
        let order = Order::default();
        let mut picker = Picker::new(Kind::Album, &order, Some(Some(Kind::Album)));
        assert_eq!(picker.block(), Block::Orders);
        assert_eq!(picker.group_cursor(), None);

        assert_eq!(picker.press(Press::Next, &order), None);
        assert_eq!(picker.block(), Block::Groups);
        assert_eq!(picker.group_cursor(), Some(1), "on the grouping in use");

        assert_eq!(picker.press(Press::Right, &order), None);
        assert_eq!(picker.press(Press::Right, &order), None);
        assert_eq!(
            picker.press(Press::Apply, &order),
            Some(Picked::Group(Some(Kind::Genre)))
        );
        assert_eq!(
            picker.block(),
            Block::Groups,
            "the keyboard stays on the row"
        );

        assert_eq!(picker.press(Press::First, &order), None);
        assert_eq!(picker.press(Press::Left, &order), None);
        assert_eq!(
            picker.press(Press::Apply, &order),
            Some(Picked::Group(None))
        );

        assert_eq!(picker.press(Press::Last, &order), None);
        assert_eq!(picker.press(Press::Right, &order), None);
        assert_eq!(
            picker.press(Press::Apply, &order),
            Some(Picked::Group(Some(Kind::Composer)))
        );

        assert_eq!(picker.press(Press::Next, &order), None);
        assert_eq!(picker.block(), Block::Orders);

        assert_eq!(picker.press(Press::Up, &order), None);
        assert_eq!(picker.block(), Block::Groups, "up from the first order");
        assert_eq!(picker.press(Press::Down, &order), None);
        assert_eq!(picker.block(), Block::Orders);
    }

    #[test]
    fn a_list_with_no_groupings_has_one_block() {
        let order = Order::default();
        let mut picker = Picker::new(Kind::Album, &order, None);

        assert_eq!(picker.press(Press::Next, &order), None);
        assert_eq!(picker.press(Press::Up, &order), None);
        assert_eq!(picker.block(), Block::Orders);
        assert_eq!(picker.pick_group(2), None);
    }

    #[test]
    fn picking_a_grouping_moves_the_keyboard_to_it() {
        let mut picker = Picker::new(Kind::Track, &Order::default(), Some(None));

        assert_eq!(picker.pick_group(4), Some(Picked::Group(Some(Kind::Year))));
        assert_eq!(picker.group_cursor(), Some(4));

        picker.relist(Kind::Year, &by(SortKey::Plays, true));
        assert_eq!(picker.cursor(), 3, "the row of the new kind's order");
        assert_eq!(picker.block(), Block::Groups);
        assert_eq!(picker.pick_group(9), None);
    }

    #[test]
    fn keys_map_to_presses() {
        assert_eq!(Press::from_key("up"), Some(Press::Up));
        assert_eq!(Press::from_key("down"), Some(Press::Down));
        assert_eq!(Press::from_key("home"), Some(Press::First));
        assert_eq!(Press::from_key("end"), Some(Press::Last));
        assert_eq!(Press::from_key("left"), Some(Press::Left));
        assert_eq!(Press::from_key("right"), Some(Press::Right));
        assert_eq!(Press::from_key("enter"), Some(Press::Apply));
        assert_eq!(Press::from_key("space"), Some(Press::Apply));
        assert_eq!(
            Press::from_key("tab"),
            None,
            "Tab comes through its binding"
        );
        assert_eq!(Press::from_key("escape"), None);
        assert_eq!(Press::from_key("a"), None);
    }

    fn label(kind: Kind, order: &Order) -> SharedString {
        order_label(kind, Cut::of(kind), order)
    }

    #[test]
    fn an_order_is_called_by_its_keys() {
        let by_release = Order::of(&choices(Kind::Album)[1]);

        assert_eq!(label(Kind::Album, &Order::default()), "Album Artist");
        assert_eq!(
            label(Kind::Album, &by_release),
            "Album Artist, then Release date"
        );
        assert_eq!(label(Kind::Album, &by(SortKey::Added, false)), "Date added");
        assert_eq!(label(Kind::Artist, &by(SortKey::Albums, true)), "Albums");
        assert_eq!(label(Kind::Album, &by(SortKey::Bpm, false)), "BPM");
        assert_eq!(label(Kind::Genre, &Order::default()), "Genre");
        assert_eq!(label(Kind::Year, &Order::default()), "Year");
        assert_eq!(label(Kind::Composer, &Order::default()), "Composer");
    }

    #[test]
    fn the_album_artist_goes_by_that_name_and_a_tracks_own_by_artist() {
        assert_eq!(label(Kind::Track, &Order::default()), "Album Artist");
        assert_eq!(label(Kind::Track, &by(SortKey::Artist, false)), "Artist");
        assert_eq!(label(Kind::Track, &by(SortKey::Title, true)), "Title");

        assert_eq!(label(Kind::Artist, &Order::default()), "Album Artist");
        assert_eq!(
            order_label(Kind::Artist, Some(Cut::TrackArtist), &Order::default()),
            "Artist",
            "a list of track artists sorts by the track's"
        );
    }

    #[test]
    fn every_grouping_has_a_name() {
        let names: Vec<SharedString> = GROUPS.iter().map(|&group| group_label(group)).collect();

        assert_eq!(
            names,
            ["Off", "Album", "Album Artist", "Genre", "Year", "Composer"]
        );
    }

    #[test]
    fn the_orders_are_headed_by_what_they_sort() {
        assert_eq!(orders_label(Kind::Album, false), "Sort By");
        assert_eq!(orders_label(Kind::Album, true), "Sort Groups By");
        assert_eq!(orders_label(Kind::Track, true), "Sort Tracks By");
    }

    #[test]
    fn the_settings_entry_is_under_the_last_order() {
        let order = Order::default();
        let last = choices(Kind::Album).len() - 1;

        let mut bare = Picker::new(Kind::Album, &order, None);
        bare.press(Press::Last, &order);
        bare.press(Press::Down, &order);
        assert_eq!(bare.block(), Block::Orders, "a list with no entry stops");

        let mut picker = Picker::new(Kind::Album, &order, None).footed();
        picker.press(Press::Last, &order);
        assert_eq!(picker.press(Press::Down, &order), None);
        assert_eq!(picker.block(), Block::Foot);
        assert_eq!(picker.press(Press::Apply, &order), Some(Picked::Settings));

        assert_eq!(picker.press(Press::Up, &order), None);
        assert_eq!((picker.block(), picker.cursor()), (Block::Orders, last));
    }

    #[test]
    fn tab_goes_round_every_block_the_list_has() {
        let order = Order::default();
        let mut picker = Picker::new(Kind::Track, &order, Some(None)).footed();

        let mut seen = Vec::new();
        for _ in 0..3 {
            picker.press(Press::Next, &order);
            seen.push(picker.block());
        }
        assert_eq!(seen, [Block::Foot, Block::Groups, Block::Orders]);

        let mut plain = Picker::new(Kind::Album, &order, None).footed();
        plain.press(Press::Next, &order);
        plain.press(Press::Next, &order);
        assert_eq!(plain.block(), Block::Orders);
    }

    #[test]
    fn the_pointer_takes_the_cursor_to_the_row_it_is_over() {
        let order = Order::default();
        let mut picker = Picker::new(Kind::Album, &order, None).footed();

        assert!(picker.point_row(3));
        assert_eq!(picker.cursor(), 3);
        assert!(!picker.point_row(3), "already there");
        assert!(!picker.point_row(99));

        assert!(picker.point_foot());
        assert!(!picker.point_foot());
        assert!(picker.point_row(3), "back from the entry to the same row");
        assert_eq!(picker.block(), Block::Orders);

        let mut bare = Picker::new(Kind::Album, &order, None);
        assert!(!bare.point_foot());
    }

    #[test]
    fn the_cursor_row_stands_for_the_order_a_pick_would_give() {
        let newest = by(SortKey::Added, false);
        let mut picker = Picker::new(Kind::Album, &newest, None);

        assert_eq!(
            picker.pointed(&newest),
            newest,
            "the row in use, as it runs"
        );

        picker.point_row(6);
        assert_eq!(picker.pointed(&newest), by(SortKey::Plays, true));

        picker.point_row(0);
        assert_eq!(
            picker.pointed(&newest),
            by(SortKey::AlbumArtist, false),
            "base order with its sort spelled out"
        );
        assert_eq!(
            Picker::new(Kind::Album, &Order::default(), None).pointed(&Order::default()),
            by(SortKey::AlbumArtist, false)
        );
    }

    #[test]
    fn values_read_the_way_captions_do() {
        use rox_library::year::Date;

        assert_eq!(value_text(&Value::Name("Alpha".into())), "Alpha");
        assert_eq!(
            value_text(&Value::Date(Date {
                year: 1999,
                month: 0,
                day: 0
            })),
            "1999"
        );
        assert_eq!(value_text(&Value::Rating(85)), "8.5");
    }
}
