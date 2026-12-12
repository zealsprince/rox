use gpui::{
    AnyElement, App, Context, Corner, Entity, FocusHandle, KeyDownEvent, MouseButton, Pixels,
    SharedString, Window, div, prelude::*, px, svg,
};
use gpui_component::popover::Popover;
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_library::order::{Kind, Order, Sort, Value, choices};
use rox_library::projection::SortKey;
use rox_panel_kit::ui::menu_button;
use rox_services::catalog::Library;

const ROW_H: Pixels = px(22.);
const LIST_W: Pixels = px(300.);

/// How many values of the library show beside each order.
const EXAMPLES: usize = 3;

/// A panel that sorts what it lists and shows the control for it.
pub trait Ordered: Sized + 'static {
    fn order(&self) -> &Order;

    fn order_control(&self) -> &Entity<OrderControl>;

    /// Keeps `order` and sorts by it.
    fn set_order(&mut self, order: Order, cx: &mut Context<Self>);

    /// The button that names the order and opens the list of them.
    fn order_button(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        button(self, window, cx)
    }

    /// Opens the list with the keyboard on it.
    fn pick_order(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let order = self.order().clone();
        self.order_control()
            .clone()
            .update(cx, |control, cx| control.open(&order, window, cx));
        cx.notify();
    }
}

/// A key the open list takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Up,
    Down,
    First,
    Last,
    Flip,
    Apply,
}

impl Press {
    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "up" => Some(Self::Up),

            "down" => Some(Self::Down),

            "home" => Some(Self::First),

            "end" => Some(Self::Last),

            "left" | "right" => Some(Self::Flip),

            "enter" | "space" => Some(Self::Apply),

            _ => None,
        }
    }
}

/// The open list: which kind's orders it holds and which row the keyboard is on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picker {
    kind: Kind,
    cursor: usize,
}

impl Picker {
    /// The cursor starts on the row `order` is.
    pub fn new(kind: Kind, order: &Order) -> Self {
        Self {
            kind,
            cursor: order.choice(kind).unwrap_or(0),
        }
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// Moves the cursor, or returns the order the press turns `order` into.
    pub fn press(&mut self, press: Press, order: &Order) -> Option<Order> {
        let last = choices(self.kind).len().checked_sub(1)?;

        match press {
            Press::Up => self.cursor = self.cursor.saturating_sub(1),

            Press::Down => self.cursor = (self.cursor + 1).min(last),

            Press::First => self.cursor = 0,

            Press::Last => self.cursor = last,

            Press::Flip => return Some(order.flipped(self.kind)),

            Press::Apply => return self.pick(self.cursor, order),
        }

        None
    }

    /// Picking a row takes its order. Picking the row `order` already is turns it round.
    pub fn pick(&mut self, row: usize, order: &Order) -> Option<Order> {
        let choice = choices(self.kind).get(row)?;
        self.cursor = row;

        if order.choice(self.kind) == Some(row) {
            Some(order.flipped(self.kind))
        } else {
            Some(Order::of(choice))
        }
    }
}

pub struct OrderControl {
    kind: Kind,
    library: Entity<Library>,
    focus: FocusHandle,
    picker: Picker,
    open: bool,
    examples: Vec<Vec<SharedString>>,
    return_to: Option<FocusHandle>,
}

impl OrderControl {
    pub fn new(kind: Kind, library: Entity<Library>, cx: &mut Context<Self>) -> Self {
        Self {
            kind,
            library,
            focus: cx.focus_handle(),
            picker: Picker::new(kind, &Order::default()),
            open: false,
            examples: Vec::new(),
            return_to: None,
        }
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    // The popover moves focus only when its trigger is clicked. Opened by a key, the list
    // is focused here and focus goes back to `return_to` on close.
    fn open(&mut self, order: &Order, window: &mut Window, cx: &mut Context<Self>) {
        if self.open {
            return;
        }

        self.return_to = window.focused(cx);
        self.opened(order, cx);
        self.focus.focus(window);
    }

    fn opened(&mut self, order: &Order, cx: &mut Context<Self>) {
        self.open = true;
        self.picker = Picker::new(self.kind, order);
        self.refresh(order, cx);
    }

    fn closed(&mut self, window: &mut Window) {
        self.open = false;

        if let Some(before) = self.return_to.take() {
            window.focus(&before);
        }
    }

    fn refresh(&mut self, order: &Order, cx: &mut Context<Self>) {
        self.examples = examples(self.kind, order, self.library.read(cx));
    }
}

/// Each of `kind`'s orders with the first values the library has under it. The row
/// `order` is runs in `order`'s direction, every other in the one a pick would give it.
fn examples(kind: Kind, order: &Order, library: &Library) -> Vec<Vec<SharedString>> {
    let (Some(projection), Some(index)) = (library.projection(), library.index()) else {
        return Vec::new();
    };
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

            index
                .examples(projection, kind, sort, EXAMPLES)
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

pub fn key_label(key: SortKey) -> SharedString {
    match key {
        SortKey::AlbumArtist | SortKey::Artist => rox_i18n::t!("order-key-artist"),

        SortKey::Album => rox_i18n::t!("order-key-album"),

        SortKey::Year => rox_i18n::t!("order-key-release-date"),

        SortKey::Added => rox_i18n::t!("order-key-added"),

        SortKey::LastPlayed => rox_i18n::t!("order-key-last-played"),

        SortKey::Plays => rox_i18n::t!("order-key-plays"),

        SortKey::Rating => rox_i18n::t!("order-key-rating"),

        SortKey::Duration => rox_i18n::t!("order-key-length"),

        SortKey::Tracks => rox_i18n::t!("order-key-tracks"),

        SortKey::Albums => rox_i18n::t!("order-key-albums"),

        other => format!("{other:?}").into(),
    }
}

fn keys_label(keys: impl IntoIterator<Item = SortKey>) -> SharedString {
    let mut labels = keys.into_iter().map(key_label);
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
        Some(row) => keys_label(choices(kind)[row].keys.iter().copied()),

        None => keys_label(order.sorts().iter().map(|sort| sort.key)),
    }
}

fn arrow(sort: Option<Sort>) -> &'static str {
    if sort.is_some_and(|sort| sort.descending) {
        icons::ARROW_DOWN
    } else {
        icons::ARROW_UP
    }
}

fn button<P: Ordered>(panel: &P, window: &mut Window, cx: &mut Context<P>) -> AnyElement {
    let control = panel.order_control().clone();
    let order = panel.order().clone();
    let host = cx.entity().downgrade();
    let view = window.current_view();

    let state = control.read(cx);
    let kind = state.kind;
    let focus = state.focus.clone();
    let open = state.open;
    let leading = order.leading(kind);

    let apply = {
        let control = control.clone();
        move |next: Option<Order>, cx: &mut App| {
            if let Some(next) = next {
                control.update(cx, |control, cx| control.refresh(&next, cx));
                host.update(cx, |panel, cx| panel.set_order(next, cx)).ok();
            }
            cx.notify(view);
        }
    };

    Popover::new("order")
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
                        control.opened(&order, cx);
                    } else {
                        control.closed(window);
                    }
                });
                cx.notify(view);
            }
        })
        .trigger(menu_button(
            "order-trigger",
            order_label(kind, &order),
            arrow(leading),
        ))
        .content(move |_, _, cx| {
            let state = control.read(cx);
            let cursor = state.picker.cursor();
            let picked = order.choice(kind);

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
                        apply(next, cx);
                    }
                };

                list_row(
                    keys_label(choice.keys.iter().copied()),
                    examples,
                    direction,
                    row == cursor,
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
                .key_context("MenuNav")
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
                        let next =
                            control.update(cx, |control, _| control.picker.press(press, &order));
                        apply(next, cx);
                    }
                })
                .children(rows)
        })
        .into_any_element()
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
                .overflow_hidden()
                .whitespace_nowrap()
                .text_color(palette::text_muted())
                .children(examples),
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

    #[test]
    fn the_cursor_opens_on_the_order_in_use() {
        assert_eq!(Picker::new(Kind::Album, &Order::default()).cursor(), 0);
        assert_eq!(
            Picker::new(Kind::Album, &by(SortKey::Added, true)).cursor(),
            4
        );
        assert_eq!(
            Picker::new(Kind::Album, &by(SortKey::Bpm, false)).cursor(),
            0
        );
    }

    #[test]
    fn arrows_move_the_cursor_and_stop_at_the_ends() {
        let order = Order::default();
        let mut picker = Picker::new(Kind::Album, &order);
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
        let mut picker = Picker::new(Kind::Album, &order);

        picker.press(Press::Down, &order);
        picker.press(Press::Down, &order);
        picker.press(Press::Down, &order);
        order = picker.press(Press::Apply, &order).unwrap();
        assert_eq!(order, by(SortKey::Year, false));

        order = picker.press(Press::Apply, &order).unwrap();
        assert_eq!(order, by(SortKey::Year, true));

        order = picker.pick(4, &order).unwrap();
        assert_eq!(order, by(SortKey::Added, true), "newest first on a pick");
        assert_eq!(picker.cursor(), 4);

        order = picker.pick(4, &order).unwrap();
        assert_eq!(order, by(SortKey::Added, false));

        assert_eq!(picker.pick(99, &order), None);
    }

    #[test]
    fn a_flip_turns_the_order_in_use_wherever_the_cursor_is() {
        let order = by(SortKey::Plays, true);
        let mut picker = Picker::new(Kind::Album, &order);
        picker.press(Press::First, &order);

        assert_eq!(
            picker.press(Press::Flip, &order),
            Some(by(SortKey::Plays, false))
        );
        assert_eq!(picker.cursor(), 0);

        assert_eq!(
            picker.press(Press::Flip, &Order::default()),
            Some(by(SortKey::AlbumArtist, true)),
            "base order turns round on its leading key"
        );
    }

    #[test]
    fn a_kind_with_no_orders_takes_no_keys() {
        let order = Order::default();
        let mut picker = Picker::new(Kind::Track, &order);

        for press in [Press::Down, Press::Apply, Press::Flip, Press::Last] {
            assert_eq!(picker.press(press, &order), None);
        }
    }

    #[test]
    fn keys_map_to_presses() {
        assert_eq!(Press::from_key("up"), Some(Press::Up));
        assert_eq!(Press::from_key("down"), Some(Press::Down));
        assert_eq!(Press::from_key("home"), Some(Press::First));
        assert_eq!(Press::from_key("end"), Some(Press::Last));
        assert_eq!(Press::from_key("left"), Some(Press::Flip));
        assert_eq!(Press::from_key("right"), Some(Press::Flip));
        assert_eq!(Press::from_key("enter"), Some(Press::Apply));
        assert_eq!(Press::from_key("space"), Some(Press::Apply));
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
        assert_eq!(order_label(Kind::Album, &by(SortKey::Bpm, false)), "Bpm");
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
