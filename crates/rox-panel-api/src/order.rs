use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Context, Corner, Entity, FocusHandle, Global, KeyBinding, KeyDownEvent,
    MouseButton, Pixels, ScrollHandle, SharedString, WeakEntity, Window, actions, canvas, div,
    prelude::*, px, relative, svg,
};
use gpui_component::Selectable;
use gpui_component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_component::popover::Popover;
use gpui_component::scroll::Scrollbar;
use gpui_component::tooltip::Tooltip;
use rox_core::settings::orders::{self, SavedOrder};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_library::extra_tags::ExtraTag;
use rox_library::order::{
    Choice, Cut, Kind, Order, Shown, Sort, Value, choices, descends_first, head_rows, offers_extras,
};
use rox_library::projection::{Projection, SortKey};
use rox_library::text_tags::TextTag;
use rox_panel_kit::ui::{Query, Rows, Section, menu_button, small_button};
use rox_services::catalog::Library;

use crate::panel::{self, ArrangeEntry, PanelSettings};
use crate::panel_settings;
use crate::track_ui::track_columns::{ColumnGroup, grouped};

actions!(order_list, [NextBlock, PreviousBlock]);

const LIST_CONTEXT: &str = "OrderList";

const SECTION: &str = "sorting";

/// The page of the app's settings that holds the saved orders, and the section's name on it.
pub const SAVED_PAGE: &str = "settings-page-library";
pub const SAVED_SECTION: &str = "saved-orders";

/// The window's root binds Tab to move focus, and a binding runs before any key listener.
/// These are in the list's own context, which is deeper than the root's and wins.
pub fn bindings() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("tab", NextBlock, Some(LIST_CONTEXT)),
        KeyBinding::new("shift-tab", PreviousBlock, Some(LIST_CONTEXT)),
    ]
}

const ROW_H: Pixels = px(22.);

/// The arrow beside the button: its 14 pixel icon and the button's padding.
const TURN_H: Pixels = px(18.);

/// What stands where an order's arrow does for an order by hand, which runs one way.
pub const BY_HAND_ICON: &str = icons::MOVE;

const LIST_MIN_W: Pixels = px(220.);
const PREVIEW_W: Pixels = px(280.);

/// The name leading each line of groupings.
const GROUP_LEAD_W: Pixels = px(84.);

/// The most and the fewest custom tags the list shows at once. The rest scroll.
const TAG_ROWS: usize = 8;
const TAG_ROWS_MIN: usize = 3;

/// The fewest of the library's things the preview shows.
const PREVIEW_ROWS: usize = 8;

/// What a list of tracks can gather under headings, the first being no headings. They run in
/// their column groups' order, so a row of them laid out a line per group reads in this order.
pub static GROUPS: std::sync::LazyLock<Vec<Option<Kind>>> = std::sync::LazyLock::new(|| {
    let named = [
        None,
        Some(Kind::Album),
        Some(Kind::Artist),
        Some(Kind::Genre),
        Some(Kind::Year),
        Some(Kind::OriginalYear),
        Some(Kind::Composer),
    ];
    let all = named.into_iter().chain(Kind::TEXTS.map(Some));

    grouped(all, |&kind| kind_group(kind))
        .into_iter()
        .flat_map(|(_, kinds)| kinds)
        .collect()
});

/// The column group a grouping sits in, matching where its column sits.
pub fn kind_group(kind: Option<Kind>) -> ColumnGroup {
    let Some(kind) = kind else {
        return ColumnGroup::Basics;
    };

    match kind {
        Kind::Track | Kind::Album | Kind::Artist | Kind::Genre | Kind::Year => ColumnGroup::Basics,

        Kind::OriginalYear => ColumnGroup::Release,

        Kind::Composer => ColumnGroup::Classical,

        rox_library::text_kinds!() => kind
            .text()
            .map_or(ColumnGroup::Basics, ColumnGroup::of_text),

        Kind::Extra(ExtraTag::Stored(tag)) => ColumnGroup::of_text(tag),

        Kind::Extra(ExtraTag::Custom(_)) => ColumnGroup::Custom,
    }
}

/// A grouping with its place in `GROUPS`.
pub type Placed = (usize, Option<Kind>);

/// `GROUPS` split a line per column group, each entry with its place in `GROUPS`.
pub fn group_lines() -> Vec<(ColumnGroup, Vec<Placed>)> {
    grouped(GROUPS.iter().copied().enumerate(), |&(_, kind)| {
        kind_group(kind)
    })
}

/// The name of a tag with no projection column: rox's own for a stored one, the files' spelling
/// for a custom one.
pub fn extra_label(tag: ExtraTag) -> SharedString {
    match tag {
        ExtraTag::Stored(tag) => text_label(tag),
        ExtraTag::Custom(tag) => tag.label().into(),
    }
}

/// What a shown text tag is called on a column, a row or a heading.
pub fn text_label(tag: TextTag) -> SharedString {
    rox_i18n::translate(&tag.label_key(), None)
}

/// Where a control's list is drawn: in the panel, or on the panel's customize page. One
/// control serves both, and its list opens in the one that asked. A list of a panel that
/// holds an order per list it shows opens from that list's head, with no foot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Site {
    Panel,
    Page,
    Column,
}

impl Site {
    fn id(self) -> &'static str {
        match self {
            Site::Panel => "order",

            Site::Page => "order-page",

            Site::Column => "order-column",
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

    /// Turns round the sort from outside the list, while one is on.
    fn turn_outside(&mut self, _cx: &mut Context<Self>) {}

    /// The saved order by hand the panel is on, by its name, while one of that name is
    /// saved. A panel on one lists what it lists in the order the saved names run.
    fn by_hand(&self, _cx: &App) -> Option<String> {
        None
    }

    /// Goes onto the order by hand saved as `name`. A panel that lists nothing by hand
    /// ignores it.
    fn set_by_hand(&mut self, _name: String, _cx: &mut Context<Self>) {}

    /// The saved order by hand called `from` goes by `to`. A panel on it stays on it.
    fn by_hand_renamed(&mut self, _from: &str, _to: &str, _cx: &mut Context<Self>) {}

    /// Whether the panel holds an order for lists of `kind`. A panel with one list holds
    /// the order of what that list shows.
    fn keeps(&self, kind: Kind, cx: &App) -> bool {
        self.order_control().read(cx).kind() == kind
    }

    /// Keeps `order` for its lists of `kind`, and sorts by it where one is showing.
    fn keep_order(&mut self, _kind: Kind, order: Order, cx: &mut Context<Self>) {
        self.set_order(order, cx);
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
        let off = OffList {
            by_hand: self.by_hand(cx),
            field: None,
            outside: self.sort_outside(cx).is_some(),
        };
        self.order_control().clone().update(cx, |control, cx| {
            control.open(&order, group, off, window, cx)
        });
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

/// The customize page's sorting section, holding the rows `build` gives it. Its header
/// has the way to the saved orders in the app's settings.
pub fn titled(q: &Query, build: impl FnOnce(Rows) -> Rows) -> Section {
    let saved = small_button(
        rox_i18n::t!("order-saved"),
        icons::SETTINGS,
        false,
        |_, window, cx| panel_settings::open_app_section(SAVED_PAGE, SAVED_SECTION, window, cx),
    );
    let note = || {
        div()
            .text_xs()
            .text_color(palette::text_muted())
            .child(rox_i18n::t!("order-apply-note"))
            .into_any_element()
    };

    Section::new(
        q,
        icons::LIST_ORDERED,
        rox_i18n::t!("order-section"),
        Some(saved.into_any_element()),
        |rows| build(rows.custom(&["sort", "order", "saved", "apply"], note)),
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

/// A panel that holds an order for each of several lists, each of them of one kind.
pub trait Holding: Sized + 'static {
    /// Whether one of the panel's lists is of `kind`.
    fn keeps(&self, kind: Kind) -> bool;

    /// Keeps `order` for every one of its lists of `kind`.
    fn keep_order(&mut self, kind: Kind, order: Order, cx: &mut Context<Self>);
}

/// An open panel that sorts, as an order written into every panel reaches it.
trait Reach {
    fn open(&self) -> bool;

    fn keeps(&self, kind: Kind, cx: &App) -> bool;

    fn take(&self, kind: Kind, order: &Order, cx: &mut App);

    fn renamed(&self, from: &str, to: &str, cx: &mut App);
}

impl<P: Ordered> Reach for WeakEntity<P> {
    fn open(&self) -> bool {
        self.is_upgradable()
    }

    fn keeps(&self, kind: Kind, cx: &App) -> bool {
        self.upgrade()
            .is_some_and(|panel| panel.read(cx).keeps(kind, cx))
    }

    fn take(&self, kind: Kind, order: &Order, cx: &mut App) {
        self.update(cx, |panel, cx| panel.keep_order(kind, order.clone(), cx))
            .ok();
    }

    fn renamed(&self, from: &str, to: &str, cx: &mut App) {
        self.update(cx, |panel, cx| panel.by_hand_renamed(from, to, cx))
            .ok();
    }
}

/// A [`Holding`] panel within reach.
struct Held<P>(WeakEntity<P>);

impl<P: Holding> Reach for Held<P> {
    fn open(&self) -> bool {
        self.0.is_upgradable()
    }

    fn keeps(&self, kind: Kind, cx: &App) -> bool {
        self.0
            .upgrade()
            .is_some_and(|panel| panel.read(cx).keeps(kind))
    }

    fn take(&self, kind: Kind, order: &Order, cx: &mut App) {
        self.0
            .update(cx, |panel, cx| panel.keep_order(kind, order.clone(), cx))
            .ok();
    }

    fn renamed(&self, _from: &str, _to: &str, _cx: &mut App) {}
}

#[derive(Default)]
struct Reached(Vec<Box<dyn Reach>>);

impl Global for Reached {}

/// Puts the panel within reach of [`keeping`] and [`set_all`]. A panel that sorts calls
/// this as it is built. The panels closed since the last call are forgotten here.
pub fn enlist<P: Ordered>(cx: &mut Context<P>) {
    let panel = cx.weak_entity();

    reach(Box::new(panel), cx);
}

/// [`enlist`] for a panel that holds an order per list.
pub fn enlist_holding<P: Holding>(cx: &mut Context<P>) {
    let panel = Held(cx.weak_entity());

    reach(Box::new(panel), cx);
}

fn reach(panel: Box<dyn Reach>, cx: &mut App) {
    let reached = &mut cx.default_global::<Reached>().0;
    reached.retain(|reach| reach.open());
    reached.push(panel);
}

/// Runs `visit` over every open panel within reach.
fn each_reached(cx: &mut App, mut visit: impl FnMut(&dyn Reach, &mut App)) {
    let reached = std::mem::take(&mut cx.default_global::<Reached>().0);

    for reach in &reached {
        visit(reach.as_ref(), cx);
    }

    // A panel built by a visit enlisted itself in the emptied list.
    let built = std::mem::replace(&mut cx.default_global::<Reached>().0, reached);
    cx.default_global::<Reached>().0.extend(built);
}

/// Runs `visit` over the open panels that hold an order for lists of `kind`, and returns
/// how many there are.
fn each_keeping(kind: Kind, cx: &mut App, mut visit: impl FnMut(&dyn Reach, &mut App)) -> usize {
    let mut count = 0;

    each_reached(cx, |reach, cx| {
        if reach.keeps(kind, cx) {
            visit(reach, cx);
            count += 1;
        }
    });

    count
}

/// Tells every open panel that the saved order by hand called `from` goes by `to`.
pub fn rename_by_hand(from: &str, to: &str, cx: &mut App) {
    each_reached(cx, |reach, cx| reach.renamed(from, to, cx));
}

/// How many open panels hold an order for lists of `kind`, in every window.
pub fn keeping(kind: Kind, cx: &mut App) -> usize {
    each_keeping(kind, cx, |_, _| {})
}

/// Has every open panel that holds an order for lists of `kind` keep `order`, in every
/// window. How many did.
pub fn set_all(kind: Kind, order: &Order, cx: &mut App) -> usize {
    each_keeping(kind, cx, |reach, cx| reach.take(kind, order, cx))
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
    /// On to the block under the one the keyboard is in, the last going round to the first.
    Next,
    /// Back to the block above.
    Previous,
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

/// The blocks of an open list, top to bottom: the row of groupings, in a panel that has one,
/// the orders under it, and the entry at the foot that opens the panel's settings.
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
    /// One of the place's own fields, in a list that offers them.
    Field {
        id: String,
        descending: bool,
    },
    /// The saved order by hand of this name.
    ByHand(String),
    /// An order by hand, where none is saved for the kind. Picking it saves one.
    NewByHand,
    Group(Option<Kind>),
    Settings,
    /// Turns round the sort from outside the list the panel is on.
    Outside,
}

/// What a panel sorts by that isn't one of its kind's orders: an order by hand, one of the
/// place's own fields, or a sort from outside the list.
#[derive(Clone, Debug, Default)]
struct OffList {
    by_hand: Option<String>,
    field: Option<(String, bool)>,
    outside: bool,
}

/// The open list: which kind's orders it holds and where the keyboard is. The saved orders
/// of the kind are rows under its own.
///
/// A list that offers orders by hand has one more row after the kind's own while no order
/// by hand is saved, which saves the first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picker {
    kind: Kind,
    /// Keys the list leaves out: a choice that sorts by one of them isn't offered.
    without: &'static [SortKey],
    saved: Vec<SavedOrder>,
    /// Whether the panel can go onto an order by hand.
    hands: bool,
    /// The saved order by hand the panel is on.
    on_hand: Option<String>,
    cursor: usize,
    /// The keyboard's place on the row of groupings, in a list that has the row.
    group: Option<usize>,
    foot: bool,
    block: Block,
    offer: Offer,
    /// The library's custom tags, where the list can sort by them.
    tags: Vec<ExtraTag>,
    /// The place's own field the list is sorted by, and whether it descends.
    on_field: Option<(String, bool)>,
    /// The order the reset row goes back to, in a list that has one.
    base: Option<Order>,
    /// Whether the panel is on a sort from outside the list, which a reset ends.
    astray: bool,
    /// Whether the reset row shows, which it does while the panel is off its base order.
    reset: bool,
}

/// What a list of one place's orders offers beyond the kind's choices: a first row that
/// keeps the place as its source lists it, only the choices whose keys the place can be
/// sorted by, and the place's own fields.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Offer {
    pub listed: bool,
    /// The keys a choice may sort by. `None` offers every choice.
    pub runs: Option<Vec<SortKey>>,
    pub fields: Vec<OwnField>,
}

/// A field of the place's own, as its list offers it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnField {
    pub id: String,
    pub label: SharedString,
    /// The way it runs when first picked.
    pub descends: bool,
}

impl Offer {
    fn runs(&self, key: SortKey) -> bool {
        self.runs.as_ref().is_none_or(|runs| runs.contains(&key))
    }
}

impl Picker {
    /// The cursor starts on the row `order` is. `group` is the panel's grouping, for a panel
    /// that has one.
    pub fn new(kind: Kind, order: &Order, group: Option<Option<Kind>>) -> Self {
        Self {
            kind,
            without: &[],
            saved: Vec::new(),
            hands: false,
            on_hand: None,
            cursor: order.choice(kind).unwrap_or(0),
            group: group.map(|group| GROUPS.iter().position(|g| *g == group).unwrap_or(0)),
            foot: false,
            block: Block::Orders,
            offer: Offer::default(),
            tags: Vec::new(),
            on_field: None,
            base: None,
            astray: false,
            reset: false,
        }
    }

    /// Offers what `offer` holds, the list being sorted by `field` where it's on one of the
    /// place's own fields and by `order` otherwise.
    pub fn offering(mut self, offer: Offer, field: Option<(String, bool)>, order: &Order) -> Self {
        self.offer = offer;
        self.on_field = field;
        self.cursor = self.row_of(order);
        self
    }

    /// Offers a sort by each of `tags`, `order` being the panel's.
    pub fn with_tags(mut self, tags: Vec<ExtraTag>, order: &Order) -> Self {
        self.tags = tags;
        self.cursor = self.row_of(order);
        self
    }

    pub fn tags(&self) -> &[ExtraTag] {
        &self.tags
    }

    pub fn first_tag_row(&self) -> usize {
        self.first_field_row() + self.offer.fields.len()
    }

    fn tag_at(&self, row: usize) -> Option<ExtraTag> {
        self.tags
            .get(row.checked_sub(self.first_tag_row())?)
            .copied()
    }

    /// The row of the custom tag the list is sorted by, that being its only sort.
    pub fn tag_row(&self, order: &Order) -> Option<usize> {
        let [sort] = order.sorts() else {
            return None;
        };
        if self.on_hand.is_some() || self.on_field.is_some() {
            return None;
        }

        let at = self
            .tags
            .iter()
            .position(|&tag| sort.key == SortKey::Extra(tag))?;

        Some(self.first_tag_row() + at)
    }

    /// The place among the custom tags of the one the keyboard is on.
    fn tag_cursor(&self) -> Option<usize> {
        self.tag_at(self.cursor)?;

        Some(self.cursor - self.first_tag_row())
    }

    /// The rows ahead of the kind's choices: the one that keeps the place as listed.
    fn lead(&self) -> usize {
        usize::from(self.offer.listed)
    }

    /// Whether `order` is the place as listed, in a list that offers that.
    fn as_listed(&self, order: &Order) -> bool {
        self.offer.listed && order.is_base() && self.on_field.is_none() && self.on_hand.is_none()
    }

    /// The row that keeps the place as listed, while the list is on it.
    pub fn listed_row(&self, order: &Order) -> Option<usize> {
        self.as_listed(order).then_some(0)
    }

    /// The row of the place's first own field.
    pub fn first_field_row(&self) -> usize {
        self.lead() + self.offered().len()
    }

    pub fn fields(&self) -> &[OwnField] {
        &self.offer.fields
    }

    /// The row of the own field the list is sorted by, and whether it descends.
    pub fn field_row(&self) -> Option<(usize, bool)> {
        let (id, descending) = self.on_field.as_ref()?;
        let at = self.offer.fields.iter().position(|field| field.id == *id)?;

        Some((self.first_field_row() + at, *descending))
    }

    fn field_at(&self, row: usize) -> Option<&OwnField> {
        self.offer
            .fields
            .get(row.checked_sub(self.first_field_row())?)
    }

    fn settle(&self, order: Order) -> Order {
        settle(self.kind, self.offer.listed, order)
    }

    /// Offers a way back to `base` while the panel is off it, `astray` being whether it's
    /// on a sort from outside the list. A list that keeps its place as listed has its first
    /// row for that, and no reset.
    pub fn resetting(mut self, base: Order, astray: bool, order: &Order) -> Self {
        self.base = (!self.offer.listed).then_some(base);
        self.astray = astray;
        self.reset = self.off_base(order);
        self.cursor = self.row_of(order);
        self
    }

    /// Whether the panel, on `order`, is off the base order a reset goes back to.
    fn off_base(&self, order: &Order) -> bool {
        self.base.as_ref().is_some_and(|base| {
            self.astray || self.on_hand.is_some() || self.on_field.is_some() || order != base
        })
    }

    /// The row that resets the order, while the panel is off its base.
    pub fn reset_row(&self) -> Option<usize> {
        self.reset
            .then(|| self.first_saved_row() + self.saved.len())
    }

    /// Shows the reset row for as long as `picked` leaves the panel off its base.
    fn rebase(&mut self, picked: Option<&Picked>) {
        self.reset = match picked {
            Some(Picked::Order(next)) => {
                self.astray = false;
                self.off_base(next)
            }

            Some(Picked::Field { .. } | Picked::ByHand(_) | Picked::NewByHand) => {
                self.astray = false;
                self.base.is_some()
            }

            _ => return,
        };

        // The reset row can go from under the cursor.
        self.cursor = self.cursor.min(self.rows().saturating_sub(1));
    }

    pub fn footed(mut self) -> Self {
        self.foot = true;
        self
    }

    /// Leaves out every choice that sorts by one of `keys`, for a list whose things all
    /// have the same value under them. `order` is the panel's.
    pub fn leaving_out(mut self, keys: &'static [SortKey], order: &Order) -> Self {
        self.without = keys;
        self.cursor = self.row_of(order);
        self
    }

    /// The kind's choices the list offers, a row each from the first.
    pub fn offered(&self) -> Vec<&'static Choice> {
        choices(self.kind)
            .iter()
            .filter(|choice| !choice.keys.iter().any(|key| self.without.contains(key)))
            .filter(|choice| choice.keys.iter().all(|key| self.offer.runs(*key)))
            .collect()
    }

    /// The row of the choice `order`'s keys are, when the list offers it.
    fn offered_row(&self, order: &Order) -> Option<usize> {
        if self.offer.listed && order.is_base() {
            return None;
        }

        let choice = choices(self.kind).get(order.choice(self.kind)?)?;
        let at = self
            .offered()
            .iter()
            .position(|offered| *offered == choice)?;

        Some(self.lead() + at)
    }

    /// Lists `saved` under the kind's own orders, `order` being the panel's.
    pub fn with_saved(mut self, saved: Vec<SavedOrder>, order: &Order) -> Self {
        self.saved = saved;
        self.cursor = self.row_of(order);
        self
    }

    /// Offers orders by hand, `on` being the saved one the panel is on. `order` is the
    /// panel's otherwise.
    pub fn by_hand(mut self, on: Option<String>, order: &Order) -> Self {
        self.hands = true;
        self.on_hand = on;
        self.cursor = self.row_of(order);
        self
    }

    pub fn saved(&self) -> &[SavedOrder] {
        &self.saved
    }

    /// The row that saves the kind's first order by hand, in a list that has it.
    pub fn new_by_hand_row(&self) -> Option<usize> {
        let offered = self.hands && self.saved.iter().all(|saved| saved.by_hand.is_none());

        offered.then(|| self.first_tag_row() + self.tags.len())
    }

    /// The row the first saved order is on.
    pub fn first_saved_row(&self) -> usize {
        self.first_tag_row() + self.tags.len() + usize::from(self.new_by_hand_row().is_some())
    }

    fn rows(&self) -> usize {
        self.first_saved_row() + self.saved.len() + usize::from(self.reset)
    }

    /// The saved order on `row`.
    fn saved_at(&self, row: usize) -> Option<&SavedOrder> {
        self.saved.get(row.checked_sub(self.first_saved_row())?)
    }

    /// The row the panel's order is: the order by hand it is on, or the saved order whose
    /// sorts `order` runs, or the choice its keys are.
    fn row_of(&self, order: &Order) -> usize {
        if let Some((row, _)) = self.field_row() {
            return row;
        }

        self.saved_row(order)
            .or(self.offered_row(order))
            .or(self.tag_row(order))
            .unwrap_or(0)
    }

    /// The row of the saved order the panel is on: the one by hand, or the one whose sorts
    /// `order` runs.
    pub fn saved_row(&self, order: &Order) -> Option<usize> {
        if self.on_field.is_some() || self.as_listed(order) {
            return None;
        }

        let at = self.saved.iter().position(|saved| match &self.on_hand {
            Some(name) => saved.by_hand.is_some() && saved.name == *name,

            None => saved.is(self.kind, order),
        })?;

        Some(self.first_saved_row() + at)
    }

    /// The choice the panel's order is, which no panel on an order by hand has.
    pub fn choice_row(&self, order: &Order) -> Option<usize> {
        self.offered_row(order)
            .filter(|_| self.on_hand.is_none() && self.on_field.is_none())
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn block(&self) -> Block {
        self.block
    }

    /// How many lines the list has under the label of its orders, the row of groupings
    /// counting two with its own label and the saved orders one more for theirs. The
    /// preview beside the list fills as many.
    pub fn lines(&self) -> usize {
        let groups = if self.group.is_some() { 2 } else { 0 };
        let saved_label = usize::from(!self.saved.is_empty());
        let fields_label = usize::from(!self.offer.fields.is_empty());
        let tags_label = usize::from(!self.tags.is_empty());
        let scrolled = self.tags.len().saturating_sub(TAG_ROWS);

        self.rows() - scrolled
            + saved_label
            + fields_label
            + tags_label
            + groups
            + usize::from(self.foot)
    }

    /// The keyboard's place on the row of groupings while it's on that row.
    pub fn group_cursor(&self) -> Option<usize> {
        self.group.filter(|_| self.block == Block::Groups)
    }

    /// Takes the orders of another kind and its saved ones, the keyboard staying in the
    /// block it's in.
    fn relist(&mut self, kind: Kind, saved: Vec<SavedOrder>, order: &Order) {
        self.kind = kind;
        self.saved = saved;
        self.reset = self.off_base(order);
        self.cursor = self.row_of(order);
    }

    /// Takes the saved orders as they are after one was saved, the panel being on the
    /// order by hand `on`.
    fn resaved(&mut self, saved: Vec<SavedOrder>, on: Option<String>, order: &Order) {
        self.saved = saved;
        self.on_hand = on;
        self.reset = self.off_base(order);
        self.cursor = self.row_of(order);
    }

    /// The block `forward` of the one the keyboard is in, going round at either end.
    fn beside(&self, forward: bool) -> Block {
        let blocks: Vec<Block> = [
            self.group.map(|_| Block::Groups),
            Some(Block::Orders),
            self.foot.then_some(Block::Foot),
        ]
        .into_iter()
        .flatten()
        .collect();

        let at = blocks.iter().position(|b| *b == self.block).unwrap_or(0);
        let step = if forward { 1 } else { blocks.len() - 1 };

        blocks[(at + step) % blocks.len()]
    }

    /// Moves the keyboard, or returns what the press asks for.
    pub fn press(&mut self, press: Press, order: &Order) -> Option<Picked> {
        if let Press::Next | Press::Previous = press {
            self.block = self.beside(press == Press::Next);
            return None;
        }

        let picked = match self.block {
            Block::Groups => self.press_group(press),

            Block::Orders => self.press_order(press, order),

            Block::Foot => self.press_foot(press),
        };

        self.rebase(picked.as_ref());
        picked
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

            Press::Down => self.block = Block::Orders,

            Press::Up | Press::Next | Press::Previous => {}
        }

        None
    }

    fn press_order(&mut self, press: Press, order: &Order) -> Option<Picked> {
        if press == Press::Up && self.cursor == 0 {
            if self.group.is_some() {
                self.block = Block::Groups;
            }
            return None;
        }

        let last = self.rows().checked_sub(1)?;

        match press {
            Press::Up => self.cursor = self.cursor.saturating_sub(1),

            Press::Down if self.cursor == last && self.foot => self.block = Block::Foot,

            Press::Down => self.cursor = (self.cursor + 1).min(last),

            Press::First => self.cursor = 0,

            Press::Last => self.cursor = last,

            // An order by hand runs one way.
            Press::Left | Press::Right if self.on_hand.is_some() => {}

            Press::Left | Press::Right => return self.turned(order),

            Press::Apply => return self.pick(self.cursor, order),

            Press::Next | Press::Previous => {}
        }

        None
    }

    fn press_foot(&mut self, press: Press) -> Option<Picked> {
        match press {
            Press::Up => self.block = Block::Orders,

            Press::Apply => return Some(Picked::Settings),

            _ => {}
        }

        None
    }

    fn flipped(&self, order: &Order) -> Order {
        turned(self.kind, self.offer.listed, order)
    }

    /// What turning the list's order round picks. The place as listed runs one way.
    fn turned(&self, order: &Order) -> Option<Picked> {
        if let Some((id, descending)) = &self.on_field {
            return Some(Picked::Field {
                id: id.clone(),
                descending: !descending,
            });
        }

        if self.as_listed(order) {
            return None;
        }

        Some(Picked::Order(self.flipped(order)))
    }

    /// The order the row under the cursor stands for, with every sort spelled out: `order`
    /// on the row it is, and on any other row the order a pick would give. Off the rows of
    /// orders it is `order`, which is what the list shows.
    pub fn pointed(&self, order: &Order) -> Order {
        if self.block != Block::Orders {
            return order.spelled(self.kind);
        }

        if let Some(base) = self
            .base
            .as_ref()
            .filter(|_| self.reset_row() == Some(self.cursor))
        {
            return base.spelled(self.kind);
        }

        if let Some(saved) = self.saved_at(self.cursor) {
            return saved.sorts.clone();
        }

        if let Some(tag) = self.tag_at(self.cursor)
            && self.tag_row(order) != Some(self.cursor)
        {
            return Order::by(SortKey::Extra(tag), false);
        }

        let on_it = self.choice_row(order) == Some(self.cursor);
        let offered = self.offered();
        let at = self.cursor.checked_sub(self.lead());

        let pointed = match at.and_then(|at| offered.get(at)) {
            Some(choice) if !on_it => Order::of(choice),

            _ => order.clone(),
        };

        pointed.spelled(self.kind)
    }

    /// Puts the keyboard on the order row the pointer is over. Whether that moved it.
    pub fn point_row(&mut self, row: usize) -> bool {
        if row >= self.rows() || (self.block, self.cursor) == (Block::Orders, row) {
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

    /// The names the row under the cursor puts first, on a row that is an order by hand.
    /// Off the rows of orders it is the names of the one the panel is on.
    pub fn pointed_by_hand(&self) -> Option<Vec<String>> {
        if self.block != Block::Orders {
            let on = self.on_hand.as_ref()?;

            return self
                .saved
                .iter()
                .find(|saved| saved.name == *on)
                .and_then(|saved| saved.by_hand.clone());
        }

        if self.new_by_hand_row() == Some(self.cursor) {
            return Some(Vec::new());
        }

        self.saved_at(self.cursor)?.by_hand.clone()
    }

    /// Picking a row takes its order. Picking the row `order` already is turns it round,
    /// except on a saved order, which is taken as it was saved every time. The reset row
    /// takes the base order.
    pub fn pick(&mut self, row: usize, order: &Order) -> Option<Picked> {
        if self.reset_row() == Some(row) {
            let base = self.base.clone()?;
            self.on_hand = None;
            self.on_field = None;
            self.astray = false;
            self.reset = false;
            self.block = Block::Orders;
            self.cursor = self.row_of(&base);

            return Some(Picked::Order(base));
        }

        let picked = self.pick_row(row, order);
        self.rebase(picked.as_ref());

        picked
    }

    fn pick_row(&mut self, row: usize, order: &Order) -> Option<Picked> {
        if row >= self.rows() {
            return None;
        }

        let was_on_hand = self.on_hand.take();
        let was_on_field = self.on_field.take();
        self.cursor = row;
        self.block = Block::Orders;

        if row < self.lead() {
            return Some(Picked::Order(Order::default()));
        }

        if let Some(field) = self.field_at(row) {
            let descending = match was_on_field {
                Some((id, descending)) if id == field.id => !descending,

                _ => field.descends,
            };
            let id = field.id.clone();
            self.on_field = Some((id.clone(), descending));

            return Some(Picked::Field { id, descending });
        }

        if let Some(tag) = self.tag_at(row) {
            let turned = was_on_hand.is_none()
                && was_on_field.is_none()
                && self.tag_row(order) == Some(row)
                && self.saved_row(order).is_none();

            return Some(Picked::Order(match turned {
                true => self.flipped(order),

                false => Order::by(SortKey::Extra(tag), false),
            }));
        }

        if self.new_by_hand_row() == Some(row) {
            return Some(Picked::NewByHand);
        }

        if let Some(saved) = self.saved_at(row) {
            if saved.by_hand.is_some() {
                let name = saved.name.clone();
                self.on_hand = Some(name.clone());

                return Some(Picked::ByHand(name));
            }

            return Some(Picked::Order(self.settle(saved.sorts.clone())));
        }

        let choice = *self.offered().get(row - self.lead())?;
        let turned =
            was_on_hand.is_none() && was_on_field.is_none() && self.offered_row(order) == Some(row);

        Some(Picked::Order(if turned {
            self.flipped(order)
        } else {
            self.settle(Order::of(choice))
        }))
    }

    /// Picking a grouping puts the keyboard on it.
    pub fn pick_group(&mut self, at: usize) -> Option<Picked> {
        let group = *GROUPS.get(at)?;
        self.group.as_mut().map(|cursor| *cursor = at)?;
        self.block = Block::Groups;

        Some(Picked::Group(group))
    }
}

/// An order as a pick hands it on. A list that keeps its place as listed spells base order
/// out, since base order there is the place's own.
fn settle(kind: Kind, listed: bool, order: Order) -> Order {
    match listed {
        true => order.spelled(kind),

        false => order.settled(kind),
    }
}

/// `order` with its leading sort turned round, as a pick hands it on.
fn turned(kind: Kind, listed: bool, order: &Order) -> Order {
    settle(kind, listed, order.flipped(kind))
}

/// Whether `order` is `base` either way round.
fn on_base(kind: Kind, order: &Order, base: &Order) -> bool {
    order == base || order.flipped(kind).settled(kind) == *base
}

/// Whether the button names `order`. On its base order, either way round, it's the arrow
/// alone, unless a saved order of the same sorts gives it `saved_name`.
fn names_order(kind: Kind, order: &Order, base: &Order, saved_name: Option<String>) -> bool {
    !on_base(kind, order, base) || saved_name.is_some()
}

/// Whether a list that sorts by the keys `runs` takes can run every sort of `saved`.
fn runs_all(saved: &SavedOrder, kind: Kind, runs: impl Fn(SortKey) -> bool) -> bool {
    let sorts = saved.sorts.spelled(kind);

    sorts.sorts().iter().all(|sort| runs(sort.key))
}

/// The rows of the library's tracks a list holds, for one that holds only some of them.
#[derive(Clone)]
pub struct Among {
    pub rows: Arc<Vec<u32>>,
    /// The projection the rows are of, as `Library::projection_gen` numbers it.
    pub generation: u64,
    /// The first things the list shows of `rows` under an order, for a list that doesn't
    /// show its tracks one by one in the library's order. `None` lists the tracks.
    pub shown: Option<ShowRows>,
}

/// The first `count` things a list shows of some tracks' rows under an order.
pub type ShowRows = fn(&Projection, &[u32], &Order, usize) -> Vec<Shown>;

pub struct OrderControl {
    kind: Kind,
    cut: Option<Cut>,
    without: &'static [SortKey],
    /// What a list of tracks holds, when that isn't the whole library.
    among: Option<Among>,
    /// Whether the panel can go onto an order by hand, which its list then offers.
    hands: bool,
    offer: Offer,
    /// Whether the list previews the library under the order pointed at. A list of
    /// things the library doesn't hold has nothing to preview.
    previews: bool,
    library: Entity<Library>,
    focus: FocusHandle,
    picker: Picker,
    open: Option<Site>,
    preview: Vec<PreviewRow>,
    /// How wide the list last drew, which decides whether the preview fits beside it.
    list_w: Option<Pixels>,
    tags_scroll: ScrollHandle,
    return_to: Option<FocusHandle>,
}

/// One of the library's things as a preview shows it: its name, and what it has under the
/// order's keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreviewRow {
    pub name: SharedString,
    pub values: Vec<PreviewValue>,
}

/// One value beside a name: its text, or a rating, which draws the way the panels draw
/// one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreviewValue {
    Text(SharedString),
    Rating(u8),
}

impl PreviewValue {
    /// What a thing shows under one key. A thing with no value there shows nothing.
    pub fn of(value: Option<&Value>) -> Self {
        match value {
            Some(Value::Rating(rating)) => Self::Rating(*rating),

            Some(value) => Self::Text(value_text(value)),

            None => Self::Text(SharedString::default()),
        }
    }

    pub fn draw(self) -> AnyElement {
        match self {
            Self::Text(text) => text.into_any_element(),

            Self::Rating(rating) => crate::rating_ui::shown(rating).into_any_element(),
        }
    }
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
            without: &[],
            among: None,
            hands: false,
            offer: Offer::default(),
            previews: true,
            library,
            focus: cx.focus_handle(),
            picker: Picker::new(kind, &Order::default(), None),
            open: None,
            preview: Vec::new(),
            list_w: None,
            tags_scroll: ScrollHandle::new(),
            return_to: None,
        }
    }

    /// Has the list offer the saved orders by hand, for a panel that can go onto one.
    pub fn offering_by_hand(mut self) -> Self {
        self.hands = true;
        self
    }

    /// Has the list leave out every choice that sorts by one of `keys`, for a panel whose
    /// things all have the same value under them.
    pub fn leaving_out(mut self, keys: &'static [SortKey]) -> Self {
        self.without = keys;
        self
    }

    pub fn without_preview(mut self) -> Self {
        self.previews = false;
        self
    }

    /// What the list offers of the place the panel is on, read when the list opens.
    pub fn offer(&mut self, offer: Offer) {
        self.offer = offer;
    }

    /// Whether the list can sort by `key`.
    fn runs(&self, key: SortKey) -> bool {
        !self.without.contains(&key) && self.offer.runs(key)
    }

    /// Has the preview read only the tracks the panel's list holds.
    pub fn read_among(&mut self, among: Among) {
        self.among = Some(among);
    }

    /// Has the preview read the whole library again.
    pub fn read_library(&mut self) {
        self.among = None;
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// The saved orders the list offers: those of its kind whose every key it can sort by,
    /// the ones by hand among them only for a panel that can go onto one.
    fn saved(&self) -> Vec<SavedOrder> {
        let mut saved = orders::saved_of(self.kind);
        saved.retain(|saved| self.hands || saved.by_hand.is_none());
        saved.retain(|saved| runs_all(saved, self.kind, |key| self.runs(key)));

        saved
    }

    /// The custom tags the list offers: the library's, and one `order` sorts by that no track
    /// has any more.
    fn tags(&self, order: &Order, cx: &App) -> Vec<ExtraTag> {
        if !offers_extras(self.kind) {
            return Vec::new();
        }

        let mut tags = custom_tags(self.library.read(cx));
        for sort in order.sorts() {
            if let SortKey::Extra(tag @ ExtraTag::Custom(_)) = sort.key
                && !tags.contains(&tag)
            {
                tags.push(tag);
            }
        }
        tags.retain(|&tag| self.runs(SortKey::Extra(tag)));

        tags
    }

    /// Scrolls the custom tags to the one the keyboard is on.
    fn follow_cursor(&self) {
        if let Some(at) = self.picker.tag_cursor() {
            self.tags_scroll.scroll_to_item(at);
        }
    }

    /// Lists another kind's orders, `order` being the panel's order for it.
    pub fn relist(&mut self, kind: Kind, cut: Option<Cut>, order: &Order, cx: &mut Context<Self>) {
        self.kind = kind;
        self.cut = cut;
        self.picker.tags = self.tags(order, cx);
        self.picker.relist(kind, self.saved(), order);

        if self.open.is_some() {
            self.refresh(order, cx);
        }
    }

    /// Reads the saved orders again, the panel having gone onto the order by hand `on`.
    fn resaved(&mut self, on: Option<String>, order: &Order, cx: &mut Context<Self>) {
        self.picker.resaved(self.saved(), on, order);
        self.refresh(order, cx);
    }

    // The popover moves focus only when its trigger is clicked. Opened by a key, the list
    // is focused here and focus goes back to `return_to` on close.
    fn open(
        &mut self,
        order: &Order,
        group: Option<Option<Kind>>,
        off: OffList,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.open.is_some() {
            return;
        }

        self.return_to = window.focused(cx);
        self.opened(Site::Panel, order, group, off, Order::default(), cx);
        self.focus.focus(window);
    }

    fn opened(
        &mut self,
        site: Site,
        order: &Order,
        group: Option<Option<Kind>>,
        off: OffList,
        base: Order,
        cx: &mut Context<Self>,
    ) {
        let picker = Picker::new(self.kind, order, group)
            .leaving_out(self.without, order)
            .offering(self.offer.clone(), off.field, order)
            .with_tags(self.tags(order, cx), order)
            .with_saved(self.saved(), order);
        let picker = match self.hands {
            true => picker.by_hand(off.by_hand, order),

            false => picker,
        };
        let picker = picker.resetting(base, off.outside, order);

        self.open = Some(site);
        self.picker = match site {
            Site::Panel => picker.footed(),

            // The page's own list is in the window the entry would open.
            Site::Page | Site::Column => picker,
        };
        self.follow_cursor();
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
        self.follow_cursor();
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
        if !self.previews {
            return;
        }

        let count = self.picker.lines().max(PREVIEW_ROWS);
        let library = self.library.read(cx);

        self.preview = match self.picker.pointed_by_hand() {
            Some(names) => preview_by_hand(self.cut, &names, count, library),

            None => {
                let order = self.picker.pointed(order);

                match &self.among {
                    // Rows of a projection the library has since replaced name other tracks.
                    Some(among) if among.generation == library.projection_gen() => {
                        preview_among(among, &order, count, library)
                    }

                    Some(_) => Vec::new(),

                    None => preview(self.cut, &order, count, library),
                }
            }
        };
    }
}

/// The first `count` units of `cut` in the order by hand `names` puts them in.
pub fn preview_by_hand(
    cut: Option<Cut>,
    names: &[String],
    count: usize,
    library: &Library,
) -> Vec<PreviewRow> {
    let (Some(projection), Some(cut)) = (library.projection(), cut) else {
        return Vec::new();
    };
    let Some(units) = library.units(cut) else {
        return Vec::new();
    };

    preview_rows(units.head_by_hand(projection, names, count))
}

/// The first `count` things of the library under `order`: units of `cut`, or tracks with
/// none.
pub fn preview(
    cut: Option<Cut>,
    order: &Order,
    count: usize,
    library: &Library,
) -> Vec<PreviewRow> {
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

    preview_rows(shown)
}

/// The first `count` of the tracks on `rows` under `order`.
fn preview_among(among: &Among, order: &Order, count: usize, library: &Library) -> Vec<PreviewRow> {
    let Some(projection) = library.projection() else {
        return Vec::new();
    };

    preview_rows(match among.shown {
        Some(shown) => shown(projection, &among.rows, order, count),

        None => head_rows(projection, &among.rows, order, count),
    })
}

fn preview_rows(shown: Vec<Shown>) -> Vec<PreviewRow> {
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
                .map(|value| PreviewValue::of(value.as_ref()))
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

        // The disc shows from the second on, so a one-disc album reads as plain numbers.
        Value::TrackNumber { disc, track } if *disc > 1 => {
            format!("{disc}-{}", rox_core::fmt::fmt_track_no(*track)).into()
        }

        Value::TrackNumber { track, .. } => rox_core::fmt::fmt_track_no(*track),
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

        SortKey::OriginalYear if kind == Kind::OriginalYear => {
            rox_i18n::t!("head-piece-original-year")
        }

        SortKey::OriginalYear => rox_i18n::t!("tags-field-original-date"),

        SortKey::Added => rox_i18n::t!("order-key-added"),

        SortKey::Modified => rox_i18n::t!("order-key-modified"),

        SortKey::Intake => rox_i18n::t!("order-key-intake"),

        SortKey::Lyrics => rox_i18n::t!("tags-field-lyrics"),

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

        rox_library::text_sort_keys!() => key.text().map(text_label).unwrap_or_default(),

        SortKey::Extra(tag) => extra_label(tag),

        SortKey::TrackNo => rox_i18n::t!("order-key-track-number"),

        SortKey::Codec => rox_i18n::t!("columns-codec"),

        SortKey::Source => rox_i18n::t!("columns-source"),

        SortKey::Bitrate => rox_i18n::t!("columns-kbps"),

        SortKey::SampleRate => rox_i18n::t!("columns-khz"),

        SortKey::BitDepth => rox_i18n::t!("columns-bits"),

        SortKey::TrackGain | SortKey::AlbumGain => rox_i18n::t!("columns-gain"),

        SortKey::Bpm => rox_i18n::t!("columns-bpm"),

        SortKey::FileName => rox_i18n::t!("order-key-file-name"),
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

        Some(Kind::OriginalYear) => rox_i18n::t!("head-piece-original-year"),

        Some(Kind::Composer) => rox_i18n::t!("tags-field-composer"),

        Some(kind @ rox_library::text_kinds!()) => kind.text().map(text_label).unwrap_or_default(),

        Some(Kind::Extra(tag)) => extra_label(tag),
    }
}

/// The library's custom tags, by name.
pub fn custom_tags(library: &Library) -> Vec<ExtraTag> {
    library
        .projection()
        .map(|projection| projection.extras().custom())
        .unwrap_or_default()
        .into_iter()
        .map(ExtraTag::Custom)
        .collect()
}

/// The keys of `all`, then any other key `placed` sorts by. An editor of an order lists these:
/// its custom tags come from [`tag_button`], since a library can have hundreds of them.
pub fn editor_keys(mut all: Vec<SortKey>, placed: &[Sort]) -> Vec<SortKey> {
    for sort in placed {
        if !all.contains(&sort.key) {
            all.push(sort.key);
        }
    }

    all
}

/// `placed` with a sort by `tag` put last, or without the one it has.
fn toggled_tag(placed: &[Sort], tag: ExtraTag) -> Vec<Sort> {
    let key = SortKey::Extra(tag);
    let mut sorts: Vec<Sort> = placed
        .iter()
        .copied()
        .filter(|sort| sort.key != key)
        .collect();

    if sorts.len() == placed.len() {
        sorts.push(Sort {
            key,
            descending: false,
        });
    }
    sorts
}

/// The menu an editor of an order adds sorts by the library's custom tags from. `None` for a
/// library with none.
pub fn tag_button<P: 'static>(
    library: &Entity<Library>,
    placed: &[Sort],
    apply: impl Fn(&mut P, Vec<Sort>, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Option<AnyElement> {
    let tags = custom_tags(library.read(cx));
    if tags.is_empty() {
        return None;
    }

    let this = cx.entity().downgrade();
    let placed = placed.to_vec();
    let button =
        menu_button(
            "order-tags",
            rox_i18n::t!("column-group-custom"),
            icons::PLUS,
        )
        .dropdown_menu(move |menu, _, _| {
            tags.iter().fold(menu.scrollable(true), |menu, &tag| {
                let (this, apply) = (this.clone(), apply.clone());
                let on = placed.iter().any(|sort| sort.key == SortKey::Extra(tag));
                let next = toggled_tag(&placed, tag);

                menu.item(PopupMenuItem::new(extra_label(tag)).checked(on).on_click(
                    move |_, _, cx| {
                        this.update(cx, |this, cx| apply(this, next.clone(), cx))
                            .ok();
                    },
                ))
            })
        });

    Some(button.into_any_element())
}

/// `keys` as entries of an editor that builds an order for a list of `kind`, each with a
/// direction to pick.
pub fn sort_entries(
    kind: Kind,
    keys: impl IntoIterator<Item = SortKey>,
) -> Vec<ArrangeEntry<Sort>> {
    let cut = Cut::of(kind);

    keys.into_iter()
        .map(|key| {
            let toward = |descending| Sort { key, descending };

            ArrangeEntry {
                id: format!("{key:?}").into(),
                label: key_label(kind, cut, key),
                icon: None,
                value: toward(descends_first(key)),
                repeats: false,
                variants: vec![
                    (rox_i18n::t!("order-ascending"), toward(false)),
                    (rox_i18n::t!("order-descending"), toward(true)),
                ],
            }
        })
        .collect()
}

pub fn keys_label(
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

/// What the button calls `order`: the name of the saved order whose sorts it runs, or its
/// keys, the leading one first. Base order goes by the keys of the kind's first choice.
pub fn order_label(kind: Kind, cut: Option<Cut>, order: &Order) -> SharedString {
    if let Some(name) = orders::name_of(kind, order) {
        return name.into();
    }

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

pub fn arrow_for(descending: bool) -> &'static str {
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

/// What a list opens on: the control, and the order, grouping and sorts it starts from.
struct Listing {
    control: Entity<OrderControl>,
    order: Order,
    group: Option<Option<Kind>>,
    outside: Option<(SharedString, bool)>,
    by_hand: Option<String>,
    /// The place's own field the list is sorted by, and whether it descends.
    field: Option<(String, bool)>,
    /// Whether the button has room to name the order, or shows only its arrow.
    named: bool,
    /// The order the reset row goes back to.
    base: Order,
}

fn list<P: Ordered>(
    panel: &P,
    site: Site,
    button: bool,
    window: &mut Window,
    cx: &mut Context<P>,
) -> AnyElement {
    let listing = Listing {
        control: panel.order_control().clone(),
        order: panel.order(cx),
        group: panel.grouping(cx),
        outside: panel.sort_outside(cx),
        by_hand: panel.by_hand(cx),
        field: None,
        named: true,
        base: Order::default(),
    };

    list_of(
        listing,
        site,
        button,
        |panel: &mut P, picked, cx| match picked {
            Picked::Order(next) => panel.set_order(next, cx),

            Picked::ByHand(name) => panel.set_by_hand(name, cx),

            Picked::Group(group) => panel.set_grouping(group, cx),

            Picked::Outside => panel.turn_outside(cx),

            Picked::NewByHand | Picked::Settings | Picked::Field { .. } => {}
        },
        window,
        cx,
    )
}

/// The button that opens the list of `control`'s orders, in the head of one of a panel's
/// lists, naming `order` when `named`. `set` keeps the order picked.
pub fn column_button<P: PanelSettings>(
    control: &Entity<OrderControl>,
    order: Order,
    base: Order,
    named: bool,
    set: impl Fn(&mut P, Order, &mut Context<P>) + 'static,
    window: &mut Window,
    cx: &mut Context<P>,
) -> AnyElement {
    let listing = Listing {
        control: control.clone(),
        order,
        group: None,
        outside: None,
        by_hand: None,
        field: None,
        named,
        base,
    };

    list_of(
        listing,
        Site::Column,
        true,
        move |panel: &mut P, picked, cx| {
            if let Picked::Order(next) = picked {
                set(panel, next, cx);
            }
        },
        window,
        cx,
    )
}

/// The button that opens the list of one place's orders, for a panel that holds an order
/// per place it shows. The list offers what [`OrderControl::offer`] last gave it. `field`
/// is the place's own field the list is sorted by, which `order` isn't then. `take` gets
/// an order or a field.
pub fn place_button<P: PanelSettings>(
    control: &Entity<OrderControl>,
    order: Order,
    field: Option<(String, bool)>,
    take: impl Fn(&mut P, Picked, &mut Context<P>) + 'static,
    window: &mut Window,
    cx: &mut Context<P>,
) -> AnyElement {
    let listing = Listing {
        control: control.clone(),
        order,
        group: None,
        outside: None,
        by_hand: None,
        field,
        named: true,
        base: Order::default(),
    };

    list_of(
        listing,
        Site::Column,
        true,
        move |panel: &mut P, picked, cx| {
            if let Picked::Order(_) | Picked::Field { .. } = picked {
                take(panel, picked, cx);
            }
        },
        window,
        cx,
    )
}

/// The list itself. `take` hands the panel what was picked, an order by hand saved by the
/// pick coming to it as the name it was saved under.
fn list_of<P: PanelSettings>(
    listing: Listing,
    site: Site,
    button: bool,
    take: impl Fn(&mut P, Picked, &mut Context<P>) + 'static,
    window: &mut Window,
    cx: &mut Context<P>,
) -> AnyElement {
    let Listing {
        control,
        order,
        group,
        outside,
        by_hand,
        field,
        named,
        base,
    } = listing;
    let take = Rc::new(take);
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
                    host.update(cx, |panel, cx| take(panel, Picked::Order(next), cx))
                        .ok();
                }

                Some(Picked::NewByHand) => {
                    let name = orders::save_by_hand(kind, &rox_i18n::t!("order-by-hand"), cx);
                    host.update(cx, |panel, cx| {
                        take(panel, Picked::ByHand(name.clone()), cx)
                    })
                    .ok();
                    control.update(cx, |control, cx| {
                        control.resaved(Some(name), &Order::default(), cx)
                    });
                }

                Some(
                    picked @ (Picked::ByHand(_)
                    | Picked::Group(_)
                    | Picked::Field { .. }
                    | Picked::Outside),
                ) => {
                    host.update(cx, |panel, cx| take(panel, picked, cx)).ok();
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

    let off = OffList {
        by_hand: by_hand.clone(),
        field: field.clone(),
        outside: outside.is_some(),
    };
    let popover = Popover::new(site.id())
        .appearance(false)
        .anchor(Corner::TopRight)
        .track_focus(&focus)
        .open(open)
        .on_open_change({
            let control = control.clone();
            let order = order.clone();
            let base = base.clone();
            move |open, window, cx| {
                control.update(cx, |control, cx| {
                    if *open {
                        control.opened(site, &order, group, off.clone(), base.clone(), cx);
                    } else {
                        control.closed(window);
                    }
                });
                cx.notify(view);
            }
        });
    let field_label = field.as_ref().and_then(|(id, descending)| {
        let own = state.offer.fields.iter().find(|own| own.id == *id)?;

        Some((own.label.clone(), *descending))
    });
    let as_listed = state.offer.listed && order.is_base() && field.is_none();

    let named = named && names_order(kind, &order, &base, orders::name_of(kind, &order));

    let (label, icon) = match (&outside, &by_hand, &field_label) {
        (Some((name, descending)), _, _) => (name.clone(), arrow_for(*descending)),

        (None, Some(name), _) => (name.clone().into(), BY_HAND_ICON),

        (None, None, Some((name, descending))) => (name.clone(), arrow_for(*descending)),

        (None, None, None) if as_listed => (rox_i18n::t!("order-as-listed"), icons::LIST_ORDERED),

        (None, None, None) if named => (order_label(kind, cut, &order), arrow(leading)),

        (None, None, None) => (SharedString::default(), arrow(leading)),
    };

    // What the arrow beside the button turns round. An order by hand and the place as
    // listed run one way, and have no arrow to turn.
    let turn = match (
        &outside,
        &by_hand,
        field.as_ref().filter(|_| field_label.is_some()),
    ) {
        (Some(_), _, _) => Some(Picked::Outside),

        (None, Some(_), _) => None,

        (None, None, Some((id, descending))) => Some(Picked::Field {
            id: id.clone(),
            descending: !descending,
        }),

        (None, None, None) if as_listed || leading.is_none() => None,

        (None, None, None) => Some(Picked::Order(turned(kind, state.offer.listed, &order))),
    }
    .filter(|_| button);

    let popover = if button {
        let trigger = menu_button("order-trigger", label, icon)
            .tooltip(|window, cx| Tooltip::new(rox_i18n::t!("order-pick-tip")).build(window, cx));

        match turn {
            // As tall as the arrow beside it, which a caret alone isn't.
            Some(_) => popover.trigger(trigger.without_icon().rounded_l(px(0.)).min_h(TURN_H)),

            None => popover.trigger(trigger),
        }
    } else {
        popover.trigger(Anchor)
    };
    let outside = outside.is_some();
    let turn = turn.map(|turn| (turn, apply.clone()));

    popover
        .content(move |_, window, cx| {
            let state = control.read(cx);
            let cursor = state.picker.cursor();
            let block = state.picker.block();
            let group_cursor = state.picker.group_cursor();
            let picked_saved = state.picker.saved_row(&order).filter(|_| !outside);
            let picked = state
                .picker
                .choice_row(&order)
                .filter(|_| !outside && picked_saved.is_none());
            let saved = state.picker.saved().to_vec();
            let new_by_hand = state.picker.new_by_hand_row();
            let first_saved = state.picker.first_saved_row();
            let listed = state.offer.listed;
            let listed_row = state.picker.listed_row(&order);
            let lead = usize::from(listed);
            let own_fields = state.picker.fields().to_vec();
            let first_field = state.picker.first_field_row();
            let field_row = state.picker.field_row();
            let reset_row = state.picker.reset_row();
            let tags = state.picker.tags().to_vec();
            let first_tag = state.picker.first_tag_row();
            let tag_row = state
                .picker
                .tag_row(&order)
                .filter(|_| !outside && picked_saved.is_none());
            let tags_scroll = state.tags_scroll.clone();
            let other_lines = state.picker.lines() - tags.len().min(TAG_ROWS);

            let list_w = state.list_w.unwrap_or(LIST_MIN_W);
            let fits = window.viewport_size().width >= list_w + PREVIEW_W;
            let preview = Some(state.preview.clone())
                .filter(|rows| fits && !rows.is_empty())
                .map(preview_pane);

            // One line per column group, each led by the group's name, so the row never
            // outgrows the popover however many groupings there are.
            let groups = group.map(|current| {
                let lines = group_lines().into_iter().map(|(column_group, entries)| {
                    let segments = entries.into_iter().map(|(at, choice)| {
                        let control = control.clone();
                        let apply = apply.clone();

                        segment(
                            group_label(choice),
                            choice == current,
                            group_cursor == Some(at),
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            move |_, window, cx| {
                                window.prevent_default();
                                let picked =
                                    control.update(cx, |control, _| control.picker.pick_group(at));
                                apply(picked, cx);
                            },
                        )
                    });

                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(2.))
                        .child(
                            div()
                                .w(GROUP_LEAD_W)
                                .flex_none()
                                .px(tokens::SPACE_SM)
                                .text_xs()
                                .truncate()
                                .text_color(palette::text_faint())
                                .child(column_group.label()),
                        )
                        .children(segments)
                });

                div()
                    .flex()
                    .flex_col()
                    .pb(tokens::SPACE_XS)
                    .mb(tokens::SPACE_XS)
                    .border_b_1()
                    .border_color(palette::border_light())
                    .child(block_label(rox_i18n::t!("library-group-by")))
                    .children(lines)
            });

            let on_row = |row: usize, el: gpui::Div| {
                let pick = {
                    let control = control.clone();
                    let order = order.clone();
                    let apply = apply.clone();
                    move |cx: &mut App| {
                        let picked =
                            control.update(cx, |control, _| control.picker.pick(row, &order));
                        apply(picked, cx);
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

                el.on_mouse_move(move |_, _, cx| point(cx)).on_mouse_down(
                    MouseButton::Left,
                    move |_, window, cx| {
                        window.prevent_default();
                        pick(cx);
                    },
                )
            };
            let on_cursor = |row: usize| block == Block::Orders && row == cursor;
            let order_row = |row: usize, label: SharedString, mark: Option<&'static str>| {
                on_row(row, list_row(label, mark, on_cursor(row)))
            };

            let as_listed = listed.then(|| {
                let mark = listed_row.map(|_| icons::CHECK);

                order_row(0, rox_i18n::t!("order-as-listed"), mark)
            });

            let rows: Vec<gpui::Div> = as_listed
                .into_iter()
                .chain(
                    state
                        .picker
                        .offered()
                        .into_iter()
                        .enumerate()
                        .map(|(at, choice)| {
                            let row = lead + at;

                            order_row(
                                row,
                                keys_label(kind, cut, choice.keys.iter().copied()),
                                (picked == Some(row)).then(|| arrow(leading)),
                            )
                        }),
                )
                .collect();

            let field_rows: Vec<gpui::Div> = own_fields
                .iter()
                .enumerate()
                .map(|(at, own)| {
                    let row = first_field + at;
                    let mark = field_row
                        .filter(|(on, _)| *on == row)
                        .map(|(_, descending)| arrow_for(descending));

                    order_row(row, own.label.clone(), mark)
                })
                .collect();
            let fields_block = (!field_rows.is_empty()).then(|| {
                div()
                    .flex()
                    .flex_col()
                    .mt(tokens::SPACE_XS)
                    .pt(tokens::SPACE_XS)
                    .border_t_1()
                    .border_color(palette::border_light())
                    .child(block_label(rox_i18n::t!("order-fields")))
                    .children(field_rows)
            });

            // The tags give up rows in a short window, so the list keeps its foot in view.
            let room = (window.viewport_size().height / ROW_H) as usize;
            let tags_shown = room
                .saturating_sub(other_lines + 3)
                .clamp(TAG_ROWS_MIN, TAG_ROWS);
            let tag_rows: Vec<gpui::Div> = tags
                .iter()
                .enumerate()
                .map(|(at, &tag)| {
                    let row = first_tag + at;
                    let mark = (tag_row == Some(row)).then(|| arrow(leading));

                    order_row(row, extra_label(tag), mark).flex_none()
                })
                .collect();
            let tags_block = (!tag_rows.is_empty()).then(|| {
                div()
                    .flex()
                    .flex_col()
                    .mt(tokens::SPACE_XS)
                    .pt(tokens::SPACE_XS)
                    .border_t_1()
                    .border_color(palette::border_light())
                    .child(block_label(rox_i18n::t!("column-group-custom")))
                    .child(
                        div()
                            .relative()
                            .child(
                                div()
                                    .id("order-tag-rows")
                                    .flex()
                                    .flex_col()
                                    .max_h(ROW_H * tags_shown as f32)
                                    .overflow_y_scroll()
                                    .track_scroll(&tags_scroll)
                                    .children(tag_rows),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .child(Scrollbar::vertical(&tags_scroll)),
                            ),
                    )
            });
            let by_hand_row =
                new_by_hand.map(|row| order_row(row, rox_i18n::t!("order-by-hand"), None));

            let saved_rows: Vec<gpui::Div> = saved
                .iter()
                .enumerate()
                .map(|(at, saved)| {
                    let row = first_saved + at;
                    let mark = (picked_saved == Some(row)).then(|| match saved.by_hand {
                        Some(_) => BY_HAND_ICON,

                        None => arrow(leading),
                    });

                    order_row(row, saved.name.clone().into(), mark)
                })
                .collect();
            let saved_block = (!saved_rows.is_empty()).then(|| {
                div()
                    .flex()
                    .flex_col()
                    .mt(tokens::SPACE_XS)
                    .pt(tokens::SPACE_XS)
                    .border_t_1()
                    .border_color(palette::border_light())
                    .child(block_label(rox_i18n::t!("order-saved")))
                    .children(saved_rows)
            });

            let reset = reset_row.map(|row| {
                let label = rox_i18n::t!("order-reset");

                on_row(row, foot_row(icons::RESET, label, on_cursor(row)))
            });
            let settings = (site == Site::Panel).then(|| {
                let point = control.clone();
                let apply = apply.clone();
                let label = rox_i18n::t!("order-settings");

                foot_row(icons::SETTINGS, label, block == Block::Foot)
                    .on_mouse_move(move |_, _, cx| {
                        if point.update(cx, |control, _| control.picker.point_foot()) {
                            cx.notify(view);
                        }
                    })
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        window.prevent_default();
                        apply(Some(Picked::Settings), cx);
                    })
            });
            let foot = (reset.is_some() || settings.is_some()).then(|| {
                div()
                    .mt(tokens::SPACE_XS)
                    .pt(tokens::SPACE_XS)
                    .border_t_1()
                    .border_color(palette::border_light())
                    .children(reset)
                    .children(settings)
            });

            let list = div()
                .relative()
                .min_w(LIST_MIN_W)
                .p(tokens::SPACE_XS)
                .flex()
                .flex_col()
                .children(groups)
                .child(block_label(orders_label(kind, group.is_some())))
                .children(rows)
                .children(fields_block)
                .children(tags_block)
                .children(by_hand_row)
                .children(saved_block)
                .children(foot)
                .child(ruler(control.clone(), view));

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
                .on_action({
                    let control = control.clone();
                    let order = order.clone();
                    let apply = apply.clone();
                    move |_: &PreviousBlock, _, cx| {
                        let picked = control
                            .update(cx, |control, cx| control.press(Press::Previous, &order, cx));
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
        .map(|popover| beside_turn(popover, turn, icon))
}

/// The button with its arrow as a button of its own beside it, that turns the order round.
fn beside_turn(
    popover: impl IntoElement,
    turn: Option<(Picked, impl Fn(Option<Picked>, &mut App) + 'static)>,
    icon: &'static str,
) -> AnyElement {
    let Some((turn, apply)) = turn else {
        return popover.into_any_element();
    };

    div()
        .flex()
        .flex_row()
        .flex_none()
        .gap(px(1.))
        .child(turn_half(icon).on_click(move |_, _, cx| {
            cx.stop_propagation();
            apply(Some(turn.clone()), cx);
        }))
        .child(popover)
        .into_any_element()
}

fn turn_half(icon: &'static str) -> gpui::Stateful<gpui::Div> {
    div()
        .id("order-turn")
        .flex_none()
        .flex()
        .items_center()
        .px(px(6.))
        .min_h(TURN_H)
        .rounded_l(tokens::RADIUS)
        .bg(palette::bg_control())
        .hover(|d| d.bg(palette::bg_control_hover()))
        .cursor_pointer()
        .child(
            svg()
                .path(icon)
                .size(px(14.))
                .flex_none()
                .text_color(palette::text()),
        )
        .tooltip(|window, cx| Tooltip::new(rox_i18n::t!("order-turn-tip")).build(window, cx))
}

/// Reports how wide the list drew, from inside it.
fn ruler(control: Entity<OrderControl>, view: gpui::EntityId) -> impl IntoElement {
    canvas(
        move |bounds, _, cx| {
            let width = bounds.size.width;
            if control.read(cx).list_w == Some(width) {
                return;
            }

            let control = control.clone();
            cx.defer(move |cx| {
                control.update(cx, |control, _| control.list_w = Some(width));
                cx.notify(view);
            });
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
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

fn foot_row(icon: &'static str, label: SharedString, cursor: bool) -> gpui::Div {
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
                .path(icon)
                .size(px(12.))
                .flex_none()
                .text_color(palette::text_muted()),
        )
        .child(div().flex_1().whitespace_nowrap().child(label))
}

/// One line of a preview: the name, then each value in muted text.
pub fn preview_line(row: PreviewRow) -> gpui::Div {
    let values = row.values.into_iter().map(|value| {
        div()
            .flex_shrink()
            .min_w_0()
            .max_w(relative(0.4))
            .truncate()
            .text_color(palette::text_muted())
            .child(value.draw())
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
}

fn preview_pane(rows: Vec<PreviewRow>) -> gpui::Div {
    let lines = rows.into_iter().map(preview_line);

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
        assert_eq!(at(&by(SortKey::Added, true)), 5);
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

        order = order_of(picker.pick(5, &order));
        assert_eq!(order, by(SortKey::Added, true), "newest first on a pick");
        assert_eq!(picker.cursor(), 5);

        order = order_of(picker.pick(5, &order));
        assert_eq!(order, by(SortKey::Added, false));

        assert_eq!(picker.pick(99, &order), None);
    }

    #[test]
    fn the_first_row_is_base_order_and_turns_round_and_back() {
        let mut picker = Picker::new(Kind::Album, &by(SortKey::Plays, true), None);

        let order = order_of(picker.pick(0, &by(SortKey::Plays, true)));
        assert!(order.is_base(), "the first row ascending is base order");

        let order = order_of(picker.pick(0, &order));
        assert_eq!(order, by(SortKey::AlbumArtist, true));

        let order = order_of(picker.pick(0, &order));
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
            Some(Picked::Group(Some(Kind::Remixer)))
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

        picker.relist(Kind::Year, Vec::new(), &by(SortKey::Plays, true));
        assert_eq!(picker.cursor(), 5, "the row of the new kind's order");
        assert_eq!(picker.block(), Block::Groups);
        assert_eq!(picker.pick_group(GROUPS.len()), None);
    }

    #[test]
    fn a_list_leaves_out_the_choices_that_sort_by_a_key_it_was_told_to() {
        const UNHEARD: &[SortKey] = &[SortKey::LastPlayed, SortKey::Plays];
        let base = Order::default();
        let all = choices(Kind::Track).len();

        let mut picker = Picker::new(Kind::Track, &base, None).leaving_out(UNHEARD, &base);
        assert_eq!(picker.offered().len(), all - 2);
        assert_eq!(picker.first_saved_row(), all - 2);
        assert!(
            picker
                .offered()
                .iter()
                .all(|choice| !choice.keys.contains(&SortKey::Plays))
        );

        // Rating is the row Last Played has in the whole list.
        let rating = picker
            .offered()
            .iter()
            .position(|choice| choice.keys == [SortKey::Rating])
            .unwrap();
        assert_eq!(
            choices(Kind::Track)[rating].keys,
            [SortKey::LastPlayed],
            "the rows after a choice left out move up"
        );
        assert_eq!(
            order_of(picker.pick(rating, &base)),
            by(SortKey::Rating, true)
        );

        let rated = by(SortKey::Rating, true);
        let on_it = Picker::new(Kind::Track, &rated, None).leaving_out(UNHEARD, &rated);
        assert_eq!(on_it.cursor(), rating);
        assert_eq!(on_it.choice_row(&rated), Some(rating));
    }

    #[test]
    fn an_order_on_a_key_left_out_is_no_row_of_the_list() {
        const UNHEARD: &[SortKey] = &[SortKey::LastPlayed, SortKey::Plays];
        let plays = by(SortKey::Plays, true);

        let picker = Picker::new(Kind::Track, &plays, None).leaving_out(UNHEARD, &plays);

        assert_eq!(picker.choice_row(&plays), None);
        assert_eq!(picker.cursor(), 0);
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
    fn the_groupings_run_a_line_per_column_group_in_their_own_order() {
        let lines = group_lines();
        let flat: Vec<usize> = lines
            .iter()
            .flat_map(|(_, entries)| entries.iter().map(|&(at, _)| at))
            .collect();
        assert_eq!(
            flat,
            (0..GROUPS.len()).collect::<Vec<_>>(),
            "Left and Right read the lines"
        );

        let order: Vec<ColumnGroup> = lines.iter().map(|&(group, _)| group).collect();
        assert_eq!(
            order,
            [
                ColumnGroup::Basics,
                ColumnGroup::Release,
                ColumnGroup::Classical,
                ColumnGroup::Credits
            ]
        );
        for (group, entries) in &lines {
            assert!(entries.iter().all(|&(_, kind)| kind_group(kind) == *group));
        }
    }

    #[test]
    fn every_grouping_has_a_name() {
        let names: Vec<SharedString> = GROUPS.iter().map(|&group| group_label(group)).collect();

        assert_eq!(
            names,
            [
                "Off",
                "Album",
                "Album Artist",
                "Genre",
                "Year",
                "Original year",
                "Release type",
                "Label",
                "Media",
                "Release country",
                "Grouping",
                "Composer",
                "Work",
                "Conductor",
                "Lyricist",
                "Arranger",
                "Remixer"
            ]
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
    fn shift_tab_goes_round_the_other_way() {
        let order = Order::default();
        let mut picker = Picker::new(Kind::Track, &order, Some(None)).footed();

        let mut seen = Vec::new();
        for _ in 0..3 {
            picker.press(Press::Previous, &order);
            seen.push(picker.block());
        }
        assert_eq!(seen, [Block::Groups, Block::Foot, Block::Orders]);

        let keys = bindings();
        assert_ne!(
            keys[0].action().name(),
            keys[1].action().name(),
            "Tab and Shift+Tab are two actions"
        );
    }

    fn saved_order(name: &str, sorts: Order) -> SavedOrder {
        SavedOrder::sorted(name, Kind::Album, sorts)
    }

    fn two_saved() -> Vec<SavedOrder> {
        let newest: Order = [
            Sort {
                key: SortKey::Added,
                descending: true,
            },
            Sort {
                key: SortKey::AlbumArtist,
                descending: false,
            },
        ]
        .into_iter()
        .collect();

        vec![
            saved_order("Newest", newest),
            saved_order("Quiet", by(SortKey::Plays, false)),
        ]
    }

    fn library_tags() -> Vec<ExtraTag> {
        (0..20)
            .map(|at| ExtraTag::of_key(&format!("tag:shelf{at:02}")).unwrap())
            .collect()
    }

    #[test]
    fn custom_tags_are_rows_between_the_kinds_own_and_the_saved() {
        let order = Order::default();
        let tags = library_tags();
        let built_in = choices(Kind::Album).len();
        let mut picker = Picker::new(Kind::Album, &order, None)
            .with_tags(tags.clone(), &order)
            .with_saved(two_saved(), &order);

        assert_eq!(picker.first_tag_row(), built_in);
        assert_eq!(picker.first_saved_row(), built_in + 20);
        assert_eq!(picker.lines(), built_in + TAG_ROWS + 1 + 2 + 1);

        let picked = order_of(picker.pick(built_in + 3, &order));
        assert_eq!(picked, by(SortKey::Extra(tags[3]), false));
        assert_eq!(picker.tag_row(&picked), Some(built_in + 3));

        let turned = order_of(picker.pick(built_in + 3, &picked));
        assert_eq!(turned, by(SortKey::Extra(tags[3]), true));

        let opened = Picker::new(Kind::Album, &turned, None).with_tags(tags, &turned);
        assert_eq!(opened.cursor(), built_in + 3, "on the tag in use");
        assert_eq!(opened.tag_cursor(), Some(3));
    }

    #[test]
    fn a_custom_tag_goes_in_and_out_of_an_order_being_built() {
        let tag = library_tags()[0];
        let placed = by(SortKey::Year, true).sorts().to_vec();

        let with = toggled_tag(&placed, tag);
        assert_eq!(with.len(), 2);
        assert_eq!(with[1].key, SortKey::Extra(tag));
        assert_eq!(toggled_tag(&with, tag), placed);

        let listed = editor_keys(vec![SortKey::Year, SortKey::Added], &with);
        assert_eq!(listed, [SortKey::Year, SortKey::Added, SortKey::Extra(tag)]);
    }

    #[test]
    fn saved_orders_are_rows_under_the_kinds_own() {
        let order = Order::default();
        let built_in = choices(Kind::Album).len();
        let mut picker = Picker::new(Kind::Album, &order, None)
            .footed()
            .with_saved(two_saved(), &order);

        assert_eq!(
            picker.cursor(),
            0,
            "base order is the first of the kind's own"
        );
        assert_eq!(
            picker.lines(),
            built_in + 2 + 1 + 1,
            "their label and the entry"
        );
        assert_eq!(picker.saved_row(&order), None);

        picker.press(Press::Last, &order);
        assert_eq!(picker.cursor(), built_in + 1);
        assert_eq!(picker.pointed(&order), by(SortKey::Plays, false));

        picker.press(Press::Down, &order);
        assert_eq!(
            picker.block(),
            Block::Foot,
            "the entry is under the last saved"
        );

        assert!(picker.point_row(built_in));
        assert!(!picker.point_row(built_in + 2));
    }

    #[test]
    fn a_saved_order_is_taken_as_it_was_saved_every_time() {
        let saved = two_saved();
        let newest = saved[0].sorts.clone();
        let built_in = choices(Kind::Album).len();
        let mut picker =
            Picker::new(Kind::Album, &Order::default(), None).with_saved(saved, &Order::default());

        let picked = order_of(picker.pick(built_in, &Order::default()));
        assert_eq!(picked, newest);
        assert_eq!(order_of(picker.pick(built_in, &picked)), newest, "no turn");

        let opened = Picker::new(Kind::Album, &newest, None).with_saved(two_saved(), &newest);
        assert_eq!(opened.cursor(), built_in, "on the saved order in use");
        assert_eq!(opened.saved_row(&newest), Some(built_in));

        let plays = by(SortKey::Plays, false);
        let on_both = Picker::new(Kind::Album, &plays, None).with_saved(two_saved(), &plays);
        assert_eq!(
            on_both.cursor(),
            built_in + 1,
            "a saved order comes before the choice of the same keys"
        );
    }

    fn artist_orders() -> Vec<SavedOrder> {
        vec![
            SavedOrder::sorted("Busiest", Kind::Artist, by(SortKey::Tracks, true)),
            SavedOrder::by_hand("Mine", Kind::Artist, vec!["Beta".into(), "Alpha".into()]),
        ]
    }

    #[test]
    fn an_order_by_hand_is_a_saved_row_that_runs_one_way() {
        let base = Order::default();
        let built_in = choices(Kind::Artist).len();
        let mut picker = Picker::new(Kind::Artist, &base, None)
            .with_saved(artist_orders(), &base)
            .by_hand(None, &base);

        assert_eq!(picker.new_by_hand_row(), None, "one is saved");
        assert_eq!(picker.cursor(), 0);
        assert_eq!(picker.choice_row(&base), Some(0));
        assert_eq!(picker.pointed_by_hand(), None);

        assert_eq!(
            picker.pick(built_in + 1, &base),
            Some(Picked::ByHand("Mine".into()))
        );
        assert_eq!(picker.saved_row(&base), Some(built_in + 1));
        assert_eq!(
            picker.choice_row(&base),
            None,
            "the first choice is not in use under it"
        );
        assert_eq!(
            picker.pointed_by_hand(),
            Some(vec!["Beta".to_string(), "Alpha".to_string()])
        );
        assert_eq!(picker.press(Press::Left, &base), None, "nothing to turn");
        assert_eq!(
            picker.press(Press::Apply, &base),
            Some(Picked::ByHand("Mine".into()))
        );

        assert_eq!(
            order_of(picker.pick(0, &base)),
            base,
            "the first choice is taken as it is, with no turn"
        );
        assert_eq!(picker.saved_row(&base), None);
        assert_eq!(picker.choice_row(&base), Some(0));

        let opened = Picker::new(Kind::Artist, &base, None)
            .with_saved(artist_orders(), &base)
            .by_hand(Some("Mine".into()), &base);
        assert_eq!(opened.cursor(), built_in + 1, "on the order by hand in use");
    }

    #[test]
    fn a_list_with_no_order_by_hand_saved_has_a_row_that_saves_one() {
        let base = Order::default();
        let built_in = choices(Kind::Artist).len();
        let sorted = vec![artist_orders().remove(0)];
        let mut picker = Picker::new(Kind::Artist, &base, None)
            .with_saved(sorted.clone(), &base)
            .by_hand(None, &base);

        assert_eq!(picker.new_by_hand_row(), Some(built_in));
        assert_eq!(picker.first_saved_row(), built_in + 1);
        assert_eq!(
            order_of(picker.pick(built_in + 1, &base)),
            by(SortKey::Tracks, true),
            "the saved orders follow the row"
        );

        assert_eq!(picker.pick(built_in, &base), Some(Picked::NewByHand));
        assert_eq!(
            picker.pointed_by_hand(),
            Some(Vec::new()),
            "with no names yet it shows base order"
        );

        let mut saved = sorted.clone();
        saved.push(SavedOrder::by_hand("By Hand", Kind::Artist, Vec::new()));
        picker.resaved(saved, Some("By Hand".into()), &base);
        assert_eq!(picker.new_by_hand_row(), None);
        assert_eq!(picker.cursor(), built_in + 1, "on the order it saved");

        let plain = Picker::new(Kind::Artist, &base, None).with_saved(sorted, &base);
        assert_eq!(
            plain.new_by_hand_row(),
            None,
            "a panel that lists nothing by hand has no such row"
        );
    }

    #[test]
    fn off_the_orders_the_preview_is_of_the_order_in_use() {
        let newest = by(SortKey::Added, true);
        let mut picker = Picker::new(Kind::Album, &newest, Some(Some(Kind::Album))).footed();

        picker.point_row(9);
        assert_eq!(picker.pointed(&newest), by(SortKey::Plays, true));

        picker.point_foot();
        assert_eq!(picker.pointed(&newest), newest, "on the settings entry");

        picker.pick_group(2);
        assert_eq!(picker.pointed(&newest), newest, "on the row of groupings");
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

        picker.point_row(9);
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

        let number = |disc, track| value_text(&Value::TrackNumber { disc, track });
        assert_eq!(number(1, 7), rox_core::fmt::fmt_track_no(7));
        assert_eq!(number(0, 7), rox_core::fmt::fmt_track_no(7));
        assert_eq!(
            number(2, 7),
            format!("2-{}", rox_core::fmt::fmt_track_no(7))
        );
    }

    #[test]
    fn a_rating_beside_a_name_is_kept_as_a_rating_and_the_rest_as_text() {
        assert_eq!(
            PreviewValue::of(Some(&Value::Rating(100))),
            PreviewValue::Rating(100)
        );
        assert_eq!(
            PreviewValue::of(Some(&Value::Count(3))),
            PreviewValue::Text("3".into())
        );
        assert_eq!(PreviewValue::of(None), PreviewValue::Text("".into()));
    }

    fn place_offer() -> Offer {
        Offer {
            listed: true,
            runs: Some(vec![SortKey::Artist, SortKey::Title, SortKey::Plays]),
            fields: vec![
                OwnField {
                    id: "pop".into(),
                    label: "Popularity".into(),
                    descends: true,
                },
                OwnField {
                    id: "label".into(),
                    label: "Label".into(),
                    descends: false,
                },
            ],
        }
    }

    fn on_place(order: &Order, field: Option<(String, bool)>) -> Picker {
        Picker::new(Kind::Track, order, None).offering(place_offer(), field, order)
    }

    #[test]
    fn a_place_lists_as_listed_first_then_the_keys_it_runs_then_its_fields() {
        let base = Order::default();
        let picker = on_place(&base, None);

        let offered: Vec<_> = picker.offered().iter().map(|choice| choice.keys).collect();
        assert_eq!(
            offered,
            [&[SortKey::Artist], &[SortKey::Title], &[SortKey::Plays]]
        );

        assert_eq!(picker.cursor(), 0, "as listed is the first row");
        assert_eq!(picker.listed_row(&base), Some(0));
        assert_eq!(
            picker.choice_row(&base),
            None,
            "base order isn't a key there"
        );
        assert_eq!(picker.first_field_row(), 4);
        assert_eq!(picker.first_saved_row(), 6);
    }

    #[test]
    fn a_key_picked_on_a_place_is_spelled_out_and_as_listed_is_base() {
        let base = Order::default();
        let mut picker = on_place(&base, None);

        let artist = order_of(picker.pick(1, &base));
        assert_eq!(artist, by(SortKey::Artist, false));
        assert_eq!(on_place(&artist, None).cursor(), 1);

        assert_eq!(order_of(picker.pick(0, &artist)), Order::default());
        assert_eq!(
            picker.press(Press::Left, &base),
            None,
            "as listed runs one way"
        );
    }

    #[test]
    fn a_field_picked_runs_its_own_way_first_and_turns_when_picked_again() {
        let base = Order::default();
        let mut picker = on_place(&base, None);

        assert_eq!(
            picker.pick(4, &base),
            Some(Picked::Field {
                id: "pop".into(),
                descending: true,
            })
        );
        assert_eq!(
            picker.pick(4, &base),
            Some(Picked::Field {
                id: "pop".into(),
                descending: false,
            })
        );

        let on_label = on_place(&base, Some(("label".into(), false)));
        assert_eq!(on_label.cursor(), 5);
        assert_eq!(on_label.field_row(), Some((5, false)));
        assert_eq!(on_label.listed_row(&base), None);
    }

    #[test]
    fn a_flip_on_a_field_turns_the_field() {
        let base = Order::default();
        let mut picker = on_place(&base, Some(("pop".into(), true)));

        assert_eq!(
            picker.press(Press::Right, &base),
            Some(Picked::Field {
                id: "pop".into(),
                descending: false,
            })
        );
    }

    #[test]
    fn a_saved_order_is_offered_only_where_every_key_of_it_runs() {
        let newest = &two_saved()[0];
        let runs = |keys: &'static [SortKey]| move |key: SortKey| keys.contains(&key);

        assert!(runs_all(
            newest,
            Kind::Album,
            runs(&[SortKey::Added, SortKey::AlbumArtist])
        ));
        assert!(!runs_all(newest, Kind::Album, runs(&[SortKey::Added])));

        let base = saved_order("Base", Order::default());
        assert!(
            !runs_all(&base, Kind::Album, runs(&[SortKey::Added])),
            "base order is read as the keys it sorts by"
        );
    }

    #[test]
    fn the_reset_row_shows_only_off_the_base_order_and_takes_it() {
        let base = Order::default();
        let at_base = Picker::new(Kind::Album, &base, None).resetting(base.clone(), false, &base);
        assert_eq!(at_base.reset_row(), None);

        let order = by(SortKey::Year, true);
        let mut picker =
            Picker::new(Kind::Album, &order, None).resetting(base.clone(), false, &order);
        let row = choices(Kind::Album).len();
        assert_eq!(picker.reset_row(), Some(row), "under the kind's own orders");

        picker.point_row(row);
        assert_eq!(picker.pointed(&order), base.spelled(Kind::Album));

        assert_eq!(order_of(picker.pick(row, &order)), base);
        assert_eq!(picker.reset_row(), None);
        assert_eq!(picker.cursor(), 0, "on the base order's row");
    }

    #[test]
    fn turning_onto_the_base_order_takes_the_reset_row_away() {
        let base = Order::default();
        let mut picker =
            Picker::new(Kind::Album, &base, None).resetting(base.clone(), false, &base);

        let order = order_of(picker.press(Press::Left, &base));
        assert_eq!(order, by(SortKey::AlbumArtist, true));
        assert!(
            picker.reset_row().is_some(),
            "base order descending is off it"
        );

        let order = order_of(picker.press(Press::Right, &order));
        assert_eq!(order, base);
        assert_eq!(picker.reset_row(), None);
    }

    #[test]
    fn a_reset_takes_a_panel_off_its_order_by_hand_and_its_outside_sort() {
        let base = Order::default();
        let mut picker = Picker::new(Kind::Artist, &base, None)
            .with_saved(artist_orders(), &base)
            .by_hand(Some("Mine".into()), &base)
            .resetting(base.clone(), false, &base);
        let row = picker
            .reset_row()
            .expect("an order by hand is off the base");

        assert_eq!(order_of(picker.pick(row, &base)), base);
        assert_eq!(picker.saved_row(&base), None, "off the order by hand");

        let outside = Picker::new(Kind::Track, &base, None).resetting(base.clone(), true, &base);
        assert!(
            outside.reset_row().is_some(),
            "a sort by likeness is off the base"
        );
    }

    #[test]
    fn a_column_resets_to_its_own_base_order() {
        let by_name = by(SortKey::Album, false);
        let order = by(SortKey::Year, false);
        let mut picker =
            Picker::new(Kind::Album, &order, None).resetting(by_name.clone(), false, &order);
        let row = picker.reset_row().expect("off the column's base");

        assert_eq!(order_of(picker.pick(row, &order)), by_name);

        let on_it =
            Picker::new(Kind::Album, &by_name, None).resetting(by_name.clone(), false, &by_name);
        assert_eq!(
            on_it.reset_row(),
            None,
            "the kind's own base order is not this one"
        );
    }

    #[test]
    fn a_list_that_keeps_its_place_as_listed_has_no_reset() {
        let order = by(SortKey::Plays, true);
        let picker = on_place(&order, None).resetting(Order::default(), false, &order);

        assert_eq!(picker.reset_row(), None);
    }

    #[test]
    fn the_base_order_reads_as_base_either_way_round() {
        let base = Order::default();
        assert!(on_base(Kind::Artist, &base, &base));
        assert!(on_base(
            Kind::Artist,
            &by(SortKey::AlbumArtist, true),
            &base
        ));
        assert!(!on_base(Kind::Artist, &by(SortKey::Year, false), &base));

        let by_name = by(SortKey::Album, false);
        assert!(on_base(Kind::Album, &by(SortKey::Album, true), &by_name));
        assert!(!on_base(Kind::Album, &base, &by_name));
    }

    #[test]
    fn the_arrow_turns_the_order_round_and_back() {
        let base = Order::default();
        let down = turned(Kind::Artist, false, &base);
        assert_eq!(down, by(SortKey::AlbumArtist, true));
        assert_eq!(turned(Kind::Artist, false, &down), base);

        let release = by(SortKey::Year, false);
        assert_eq!(
            turned(Kind::Artist, false, &release),
            by(SortKey::Year, true)
        );
    }

    #[test]
    fn a_button_on_its_base_order_is_its_arrow_alone_unless_saved_by_name() {
        let base = Order::default();
        let named = |order: &Order, saved: Option<&str>| {
            names_order(Kind::Album, order, &base, saved.map(str::to_string))
        };

        assert!(!named(&base, None));
        assert!(
            !named(&by(SortKey::AlbumArtist, true), None),
            "descending too"
        );
        assert!(named(&by(SortKey::Year, false), None));
        assert!(named(&by(SortKey::AlbumArtist, true), Some("Reversed")));
    }
}
