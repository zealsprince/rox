use gpui::{
    AnyElement, App, Context, Corner, Entity, FocusHandle, KeyBinding, KeyDownEvent, MouseButton,
    Pixels, SharedString, Window, actions, div, prelude::*, px, svg,
};
use gpui_component::Selectable;
use gpui_component::menu::PopupMenu;
use gpui_component::popover::Popover;
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_library::order::{Cut, Kind, Order, Sort, Value, choices};
use rox_library::projection::SortKey;
use rox_panel_kit::ui::{Query, Rows, Section, menu_button};
use rox_services::catalog::Library;

use crate::panel;

actions!(order_list, [NextBlock]);

const LIST_CONTEXT: &str = "OrderList";

/// The window's root binds Tab to move focus, and a binding runs before any key listener.
/// These are in the list's own context, which is deeper than the root's and wins.
pub fn bindings() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("tab", NextBlock, Some(LIST_CONTEXT)),
        KeyBinding::new("shift-tab", NextBlock, Some(LIST_CONTEXT)),
    ]
}

const ROW_H: Pixels = px(22.);
const LIST_W: Pixels = px(300.);

/// How many values of the library show beside each order.
const EXAMPLES: usize = 3;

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
pub trait Ordered: Sized + 'static {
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

/// The two blocks of an open list: the row of groupings, in a panel that has one, and the
/// orders under it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    Groups,
    Orders,
}

/// What a press or a click on the open list asks of the panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Picked {
    Order(Order),
    Group(Option<Kind>),
}

/// The open list: which kind's orders it holds and where the keyboard is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picker {
    kind: Kind,
    cursor: usize,
    /// The keyboard's place on the row of groupings, in a list that has the row.
    group: Option<usize>,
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
            block: Block::Orders,
        }
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn block(&self) -> Block {
        self.block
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
        if press == Press::Next || (press == Press::Up && self.cursor == 0) {
            if self.group.is_some() {
                self.block = Block::Groups;
            }
            return None;
        }

        let last = choices(self.kind).len().checked_sub(1)?;

        match press {
            Press::Up => self.cursor = self.cursor.saturating_sub(1),

            Press::Down => self.cursor = (self.cursor + 1).min(last),

            Press::First => self.cursor = 0,

            Press::Last => self.cursor = last,

            Press::Left | Press::Right => return Some(Picked::Order(self.flipped(order))),

            Press::Apply => return self.pick(self.cursor, order).map(Picked::Order),

            Press::Next => {}
        }

        None
    }

    fn flipped(&self, order: &Order) -> Order {
        order.flipped(self.kind).settled(self.kind)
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
    examples: Vec<Vec<SharedString>>,
    return_to: Option<FocusHandle>,
}

impl OrderControl {
    /// A control listing the orders of `kind`. `cut` is how the panel gathers what it
    /// lists, which the values shown beside each order come from. A list of tracks has none.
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
            examples: Vec::new(),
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
        self.open = Some(site);
        self.picker = Picker::new(self.kind, order, group);
        self.refresh(order, cx);
    }

    fn closed(&mut self, window: &mut Window) {
        self.open = None;

        if let Some(before) = self.return_to.take() {
            window.focus(&before);
        }
    }

    fn refresh(&mut self, order: &Order, cx: &mut Context<Self>) {
        self.examples = match self.cut {
            Some(cut) => examples(cut, order, self.library.read(cx)),

            None => Vec::new(),
        };
    }
}

/// Each order of the cut's kind with the first values the library has under it. The row
/// `order` is runs in `order`'s direction, every other in the one a pick would give it.
fn examples(cut: Cut, order: &Order, library: &Library) -> Vec<Vec<SharedString>> {
    let (Some(projection), Some(units)) = (library.projection(), library.units(cut)) else {
        return Vec::new();
    };
    let kind = cut.kind();
    let picked = order.choice(kind);

    choices(kind)
        .iter()
        .enumerate()
        .map(|(row, choice)| {
            let sort = if picked == Some(row) {
                order.leading(kind)
            } else {
                Order::of(choice).leading(kind)
            };
            let Some(sort) = sort else {
                return Vec::new();
            };

            units
                .examples(projection, sort, EXAMPLES)
                .iter()
                .map(value_text)
                .collect()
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

/// What a key is called in a list of `kind`. A track has an artist of its own beside its
/// album's, so only there do the two go by different names. A year's own key is the year.
pub fn key_label(kind: Kind, key: SortKey) -> SharedString {
    match key {
        SortKey::AlbumArtist if kind == Kind::Track => rox_i18n::t!("filter-field-album-artist"),

        SortKey::AlbumArtist | SortKey::Artist => rox_i18n::t!("order-key-artist"),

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

/// What a grouping is called on the row of them.
pub fn group_label(group: Option<Kind>) -> SharedString {
    match group {
        None | Some(Kind::Track) => rox_i18n::t!("headers-off"),

        Some(Kind::Album) => rox_i18n::t!("head-piece-album"),

        Some(Kind::Artist) => rox_i18n::t!("head-piece-artist"),

        Some(Kind::Genre) => rox_i18n::t!("head-piece-genre"),

        Some(Kind::Year) => rox_i18n::t!("head-piece-year"),

        Some(Kind::Composer) => rox_i18n::t!("tags-field-composer"),
    }
}

fn keys_label(kind: Kind, keys: impl IntoIterator<Item = SortKey>) -> SharedString {
    let mut labels = keys.into_iter().map(|key| key_label(kind, key));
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
pub fn order_label(kind: Kind, order: &Order) -> SharedString {
    match order.choice(kind) {
        Some(row) => keys_label(kind, choices(kind)[row].keys.iter().copied()),

        None => keys_label(kind, order.sorts().iter().map(|sort| sort.key)),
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

            None => (order_label(kind, &order), arrow(leading)),
        };

        popover.trigger(menu_button("order-trigger", label, icon))
    } else {
        popover.trigger(Anchor)
    };
    let outside = outside.is_some();

    popover
        .content(move |_, _, cx| {
            let state = control.read(cx);
            let cursor = state.picker.cursor();
            let on_orders = state.picker.block() == Block::Orders;
            let group_cursor = state.picker.group_cursor();
            let picked = order.choice(kind).filter(|_| !outside);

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
                    .w_full()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(2.))
                    .pb(tokens::SPACE_XS)
                    .mb(tokens::SPACE_XS)
                    .border_b_1()
                    .border_color(palette::border_light())
                    .children(segments)
            });

            let rows = choices(kind).iter().enumerate().map(|(row, choice)| {
                let examples = state.examples.get(row).cloned().unwrap_or_default();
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

                list_row(
                    keys_label(kind, choice.keys.iter().copied()),
                    examples,
                    direction,
                    on_orders && row == cursor,
                )
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    window.prevent_default();
                    pick(cx);
                })
            });

            div()
                .w(LIST_W)
                .p(tokens::SPACE_XS)
                .flex()
                .flex_col()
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
                            .update(cx, |control, _| control.picker.press(Press::Next, &order));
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
                            control.update(cx, |control, _| control.picker.press(press, &order));
                        apply(picked, cx);
                    }
                })
                .children(groups)
                .children(rows)
        })
        .into_any_element()
}

fn segment(label: SharedString, current: bool, cursor: bool) -> gpui::Div {
    div()
        .flex_none()
        .h(ROW_H)
        .flex()
        .items_center()
        .px(tokens::SPACE_SM)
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

fn list_row(
    label: SharedString,
    examples: Vec<SharedString>,
    direction: Option<&'static str>,
    cursor: bool,
) -> gpui::Div {
    div()
        .w_full()
        .h(ROW_H)
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_SM)
        .px(tokens::SPACE_SM)
        .rounded(tokens::RADIUS)
        .cursor_pointer()
        .when(cursor, |d| d.bg(palette::bg_menu_hover()))
        .hover(|d| d.bg(palette::bg_menu_hover()))
        .child(div().flex_none().whitespace_nowrap().child(label))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_row()
                .justify_end()
                .gap(tokens::SPACE_SM)
                .text_color(palette::text_muted())
                // Each value gives up room and ends in an ellipsis, so a row of long names
                // is cut at the end of each name and none loses its start.
                .children(
                    examples
                        .into_iter()
                        .map(|value| div().flex_shrink().min_w_0().truncate().child(value)),
                ),
        )
        .child(
            div()
                .flex_none()
                .size(px(12.))
                .when_some(direction, |d, path| {
                    d.child(svg().path(path).size(px(12.)).text_color(palette::accent()))
                }),
        )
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

    #[test]
    fn an_order_is_called_by_its_keys() {
        let by_release = Order::of(&choices(Kind::Album)[1]);

        assert_eq!(order_label(Kind::Album, &Order::default()), "Artist");
        assert_eq!(
            order_label(Kind::Album, &by_release),
            "Artist, then Release date"
        );
        assert_eq!(
            order_label(Kind::Album, &by(SortKey::Added, false)),
            "Date added"
        );
        assert_eq!(
            order_label(Kind::Artist, &by(SortKey::Albums, true)),
            "Albums"
        );
        assert_eq!(order_label(Kind::Album, &by(SortKey::Bpm, false)), "BPM");
        assert_eq!(order_label(Kind::Genre, &Order::default()), "Genre");
        assert_eq!(order_label(Kind::Year, &Order::default()), "Year");
        assert_eq!(order_label(Kind::Composer, &Order::default()), "Composer");
    }

    #[test]
    fn a_track_tells_its_own_artist_from_its_albums() {
        assert_eq!(order_label(Kind::Track, &Order::default()), "Album Artist");
        assert_eq!(
            order_label(Kind::Track, &by(SortKey::Artist, false)),
            "Artist"
        );
        assert_eq!(order_label(Kind::Track, &by(SortKey::Title, true)), "Title");
    }

    #[test]
    fn every_grouping_has_a_name() {
        let names: Vec<SharedString> = GROUPS.iter().map(|&group| group_label(group)).collect();

        assert_eq!(
            names,
            ["Off", "Album", "Artist", "Genre", "Year", "Composer"]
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
