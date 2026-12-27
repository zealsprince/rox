use std::cell::{Cell, RefCell};
use std::collections::HashSet;

use gpui::{Axis, DragMoveEvent, ScrollAnchor, ScrollHandle, relative};
use rox_core::settings::orders::{self, SavedOrder};
use rox_library::fold::fold;
use rox_library::order::{Cut, Kind, Order, Sort, choices, keys};
use rox_panel_api::order::{self as order_ui, PreviewRow, SAVED_SECTION};
use rox_panel_api::panel::{Captions, arrange_editor_captioned};
use rox_panel_kit::{EdgeScroll, Tip};

use super::*;
use crate::workspace::Reach;

const PREVIEW_ROWS: usize = 6;
const PREVIEW_W: Pixels = px(260.);
const NAME_COL_W: Pixels = px(140.);
const KIND_W: Pixels = px(120.);
const NAMES_MAX_H: Pixels = px(240.);

/// The shown text tags follow composers.
static KINDS: std::sync::LazyLock<Vec<Kind>> = std::sync::LazyLock::new(|| {
    let named = [
        Kind::Track,
        Kind::Album,
        Kind::Artist,
        Kind::Genre,
        Kind::Year,
        Kind::OriginalYear,
        Kind::Composer,
    ];

    named.into_iter().chain(Kind::TEXTS).collect()
});

pub(super) fn kind_label(kind: Kind) -> SharedString {
    match kind {
        Kind::Track => rox_i18n::t!("order-kind-tracks"),

        Kind::Album => rox_i18n::t!("order-kind-albums"),

        Kind::Artist => rox_i18n::t!("order-kind-artists"),

        Kind::Genre => rox_i18n::t!("order-kind-genres"),

        Kind::Year => rox_i18n::t!("order-kind-years"),

        Kind::Composer => rox_i18n::t!("order-kind-composers"),

        Kind::OriginalYear => rox_i18n::t!("order-kind-original-years"),

        rox_library::text_kinds!() => match kind.text() {
            Some(tag) => rox_i18n::translate(
                &format!("order-kind-{}", tag.column().replace('_', "-")),
                None,
            ),

            None => SharedString::default(),
        },
    }
}

/// The sorts a kind's base order runs, which a new order starts from.
fn base_sorts(kind: Kind) -> Vec<Sort> {
    Order::default().spelled(kind).sorts().to_vec()
}

/// The name a saved order by hand goes from and to when `entry` is kept in the place of
/// the order saved as `editing`: a rename of an order by hand that stays one.
fn hand_rename<'a>(
    saved: &'a [SavedOrder],
    entry: &'a SavedOrder,
    editing: Option<&'a str>,
) -> Option<(&'a str, &'a str)> {
    let from = editing?;
    let was_by_hand = saved
        .iter()
        .any(|held| held.kind == entry.kind && held.name == from && held.by_hand.is_some());
    let renamed = was_by_hand && entry.by_hand.is_some() && from != entry.name;

    renamed.then_some((from, entry.name.as_str()))
}

/// `saved` with `entry` kept: in the place of the order being changed, or of the one of its
/// kind that has its name, or at the end. Any other order of its kind with that name goes,
/// since a name is one order's within a kind.
fn kept(saved: Vec<SavedOrder>, entry: SavedOrder, editing: Option<&str>) -> Vec<SavedOrder> {
    let at = |name: &str| {
        saved
            .iter()
            .position(|held| held.kind == entry.kind && held.name == name)
    };
    let slot = editing.and_then(at).or_else(|| at(&entry.name));

    let mut kept: Vec<SavedOrder> = saved
        .iter()
        .enumerate()
        .filter(|(i, held)| Some(*i) == slot || held.kind != entry.kind || held.name != entry.name)
        .map(|(i, held)| match Some(i) == slot {
            true => entry.clone(),

            false => held.clone(),
        })
        .collect();

    if slot.is_none() {
        kept.push(entry);
    }

    kept
}

struct Preview {
    kind: Kind,
    sorts: Vec<Sort>,
    rows: Vec<PreviewRow>,
}

/// Which of an order by hand's names no artist in the library has.
struct Missing {
    names: Vec<String>,
    missing: Vec<bool>,
}

/// A name of an order by hand on its way to another place in the list.
#[derive(Clone)]
struct NameDrag {
    name: SharedString,
}

struct NameDragPreview {
    name: SharedString,
}

impl Render for NameDragPreview {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(tokens::SPACE_SM)
            .py(tokens::SPACE_XS)
            .rounded(tokens::RADIUS)
            .bg(palette::bg_control())
            .text_color(palette::text())
            .child(self.name.clone())
    }
}

/// The order being built on the Library page.
pub(super) struct OrderForm {
    kind: Kind,
    sorts: Vec<Sort>,
    /// Whether the order is one by hand, which has names in place of sorts. The names of
    /// a saved one are read from the saved orders and written there as they are moved.
    by_hand: bool,
    name: Entity<InputState>,
    /// The saved order being changed, by the name it is saved under.
    editing: Option<String>,
    /// The library's first rows under the order as it was last drawn. A list of tracks
    /// takes a millisecond or two to read, too long for every frame.
    preview: RefCell<Option<Preview>>,
    /// As last read for the names drawn. Every artist's name is gone through to tell.
    missing: RefCell<Option<Missing>>,
    /// How many panels hold an order for the kind, as last counted. The count reads every
    /// layout the settings hold.
    reach: Cell<Option<(Kind, Reach)>>,
    names_scroll: ScrollHandle,
    /// Scrolls the names of an order by hand under one held near the list's edge.
    names_edge: EdgeScroll,
    _submit: Subscription,
    _activated: Subscription,
}

impl OrderForm {
    pub(super) fn new(window: &mut Window, cx: &mut Context<SettingsWindow>) -> Self {
        let name =
            cx.new(|cx| InputState::new(window, cx).placeholder_key("order-name", window, cx));
        let _submit = cx.subscribe_in(
            &name,
            window,
            |this: &mut SettingsWindow, _, event: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    this.save_order(window, cx);
                }
            },
        );

        // Panels open and close while another window has the keyboard.
        let _activated =
            cx.observe_window_activation(window, |this: &mut SettingsWindow, _, cx| {
                this.order_form.forget_reach();
                cx.notify();
            });

        Self {
            kind: Kind::Album,
            sorts: base_sorts(Kind::Album),
            by_hand: false,
            name,
            editing: None,
            preview: RefCell::new(None),
            missing: RefCell::new(None),
            reach: Cell::new(None),
            names_scroll: ScrollHandle::new(),
            names_edge: EdgeScroll::default(),
            _submit,
            _activated,
        }
    }

    /// Has the preview read the library again the next time it draws.
    pub(super) fn forget_preview(&self) {
        self.preview.take();
        self.missing.take();
    }

    /// Has the panels counted again the next time the builder draws.
    pub(super) fn forget_reach(&self) {
        self.reach.take();
    }

    /// The panels that hold an order for the kind being built, when they have been counted.
    fn counted(&self) -> Option<Reach> {
        self.reach
            .get()
            .filter(|(kind, _)| *kind == self.kind)
            .map(|(_, reach)| reach)
    }

    /// Counts the panels that hold an order for the kind being built. The count reads every
    /// open workspace, so it can't be taken while one of them is being updated.
    fn count(&self, cx: &mut App) -> Reach {
        let reach = crate::workspace::order_reach(self.kind, cx);
        self.reach.set(Some((self.kind, reach)));

        reach
    }

    /// Which of `names` no artist in the library has, name for name.
    fn missing(&self, names: &[String], library: &Library) -> Vec<bool> {
        let mut held = self.missing.borrow_mut();
        if let Some(read) = held.as_ref()
            && read.names == names
        {
            return read.missing.clone();
        }

        let missing = match library.projection() {
            Some(projection) => {
                let artists: HashSet<&str> = projection
                    .album_artists
                    .lower
                    .iter()
                    .chain(&projection.artists.lower)
                    .map(String::as_str)
                    .collect();

                names
                    .iter()
                    .map(|name| !artists.contains(fold(name).as_str()))
                    .collect()
            }

            // Nothing is missing from a library that hasn't been read.
            None => vec![false; names.len()],
        };
        *held = Some(Missing {
            names: names.to_vec(),
            missing: missing.clone(),
        });

        missing
    }

    fn order(&self) -> Order {
        self.sorts.iter().copied().collect()
    }

    fn preview(&self, library: &Library) -> Vec<PreviewRow> {
        let mut held = self.preview.borrow_mut();
        if let Some(preview) = held.as_ref()
            && preview.kind == self.kind
            && preview.sorts == self.sorts
        {
            return preview.rows.clone();
        }

        let order = self.order().spelled(self.kind);
        let rows = order_ui::preview(Cut::of(self.kind), &order, PREVIEW_ROWS, library);
        *held = Some(Preview {
            kind: self.kind,
            sorts: self.sorts.clone(),
            rows: rows.clone(),
        });

        rows
    }
}

/// The kind of an order by hand and how many names it has.
fn hand_line(kind: Kind, names: usize) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_SM)
        .text_xs()
        .whitespace_nowrap()
        .text_color(palette::text_muted())
        .child(div().flex_none().child(kind_label(kind)))
        .child(
            div()
                .flex()
                .flex_row()
                .flex_none()
                .items_center()
                .gap(px(2.))
                .child(rox_i18n::t!("order-by-hand"))
                .child(
                    svg()
                        .path(order_ui::BY_HAND_ICON)
                        .size(px(10.))
                        .text_color(palette::text_faint()),
                ),
        )
        .child(
            div()
                .flex_none()
                .text_color(palette::text_faint())
                .child(rox_i18n::t!("order-by-hand-names", count = names)),
        )
}

/// The kind and the sorts of an order, each key with the arrow of its direction.
fn sorts_line(kind: Kind, sorts: &Order) -> Div {
    let cut = Cut::of(kind);
    let keys = sorts.sorts().iter().map(|sort| {
        div()
            .flex()
            .flex_row()
            .flex_none()
            .items_center()
            .gap(px(2.))
            .child(order_ui::key_label(kind, cut, sort.key))
            .child(
                svg()
                    .path(order_ui::arrow_for(sort.descending))
                    .size(px(10.))
                    .text_color(palette::text_faint()),
            )
    });

    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_SM)
        .text_xs()
        .whitespace_nowrap()
        .text_color(palette::text_muted())
        .child(div().flex_none().child(kind_label(kind)))
        .children(keys)
}

impl SettingsWindow {
    /// Scrolls the page to `section` when it is the one the window was asked to open at.
    pub(super) fn landed(&self, section: Section, window: &mut Window, cx: &mut App) -> Section {
        if section.name().is_none() || self.landing.get() != section.name() {
            return section;
        }
        self.landing.set(None);

        let anchor = ScrollAnchor::for_handle(self.scroll.clone());
        anchor.scroll_to(window, cx);
        // The anchor moves the page on the next frame and asks for no redraw of its own.
        window.on_next_frame(|window, _| window.refresh());

        section.anchored(anchor)
    }

    fn set_order_kind(&mut self, kind: Kind, cx: &mut Context<Self>) {
        if self.order_form.kind == kind {
            return;
        }

        self.order_form.kind = kind;
        self.order_form.sorts = base_sorts(kind);
        self.order_form.by_hand = false;
        self.order_form.editing = None;
        cx.notify();
    }

    fn set_order_by_hand(&mut self, by_hand: bool, cx: &mut Context<Self>) {
        self.order_form.by_hand = by_hand && orders::hand_ordered(self.order_form.kind);
        cx.notify();
    }

    fn start_order_from(&mut self, choice: usize, cx: &mut Context<Self>) {
        let Some(choice) = choices(self.order_form.kind).get(choice) else {
            return;
        };

        self.order_form.sorts = Order::of(choice).sorts().to_vec();
        cx.notify();
    }

    fn set_order_sorts(&mut self, sorts: Vec<Sort>, cx: &mut Context<Self>) {
        self.order_form.sorts = sorts;
        cx.notify();
    }

    /// Saves the order being built and leaves the builder ready for a new one of its kind.
    pub(super) fn save_order(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let form = &self.order_form;
        let name = form.name.read(cx).value().trim().to_string();
        if name.is_empty() || (!form.by_hand && form.sorts.is_empty()) {
            return;
        }

        let entry = match form.by_hand {
            // Saving a saved order by hand gives it the name in the box. Its names are
            // the ones it has, which move as they are dragged.
            true => {
                let names = form
                    .editing
                    .as_deref()
                    .and_then(|saved| orders::by_hand(form.kind, saved))
                    .unwrap_or_default();

                SavedOrder::by_hand(name, form.kind, names)
            }

            false => SavedOrder::sorted(name, form.kind, form.order()),
        };
        let editing = form.editing.clone();
        let saved = orders::saved();

        // The panels on it go by the new name before the old one stops being saved.
        if let Some((from, to)) = hand_rename(&saved, &entry, editing.as_deref()) {
            crate::workspace::rename_by_hand(from, to, cx);
        }
        orders::save(kept(saved, entry, editing.as_deref()), cx);

        self.new_order(window, cx);
    }

    fn edit_order(&mut self, saved: &SavedOrder, window: &mut Window, cx: &mut Context<Self>) {
        self.order_form.kind = saved.kind;
        self.order_form.sorts = saved.sorts.sorts().to_vec();
        self.order_form.by_hand = saved.by_hand.is_some();
        self.order_form.editing = Some(saved.name.clone());
        self.order_form
            .name
            .update(cx, |input, cx| input.set_value(&saved.name, window, cx));
        cx.notify();
    }

    fn ask_delete_order(&mut self, saved: &SavedOrder, cx: &mut Context<Self>) {
        self.pending = Some(Pending::DeleteOrder {
            kind: saved.kind,
            name: saved.name.clone(),
            by_hand: saved.by_hand.is_some(),
        });
        cx.notify();
    }

    pub(super) fn delete_order(&mut self, kind: Kind, name: &str, cx: &mut Context<Self>) {
        let mut saved = orders::saved();
        saved.retain(|held| held.kind != kind || held.name != name);
        orders::save(saved, cx);

        let form = &mut self.order_form;
        if form.kind == kind && form.editing.as_deref() == Some(name) {
            form.editing = None;
        }
        cx.notify();
    }

    /// Empties the builder for a new order of the kind it is on.
    fn new_order(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.order_form.editing = None;
        self.order_form.by_hand = false;
        self.order_form.sorts = base_sorts(self.order_form.kind);
        self.order_form
            .name
            .update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }

    fn ask_apply_order(&mut self, cx: &mut Context<Self>) {
        let kind = self.order_form.kind;
        let order = self.order_form.order().settled(kind);

        // The button is drawn from a cached count, so the click counts again. With
        // nothing to write into there is no confirm, and the redraw shows it inert.
        let reach = self.order_form.count(cx);
        if reach == Reach::default() {
            cx.notify();
            return;
        }

        self.pending = Some(Pending::ApplyOrder {
            kind,
            label: order_ui::order_label(kind, Cut::of(kind), &order),
            reach,
            order,
        });
        cx.notify();
    }

    /// Puts `name` in front of `before` in the saved order by hand being changed, or last.
    fn place_hand_name(&mut self, name: &str, before: Option<&str>, cx: &mut Context<Self>) {
        let form = &self.order_form;
        let Some(order) = form.editing.clone() else {
            return;
        };
        if before.is_some_and(|before| orders::same_name(before, name)) {
            return;
        }

        orders::edit_by_hand(
            form.kind,
            &order,
            |names| orders::placed(names, name, before),
            cx,
        );
    }

    fn drop_hand_name(&mut self, name: &str, cx: &mut Context<Self>) {
        let form = &self.order_form;
        let Some(order) = form.editing.clone() else {
            return;
        };

        orders::edit_by_hand(form.kind, &order, |names| orders::without(names, name), cx);
    }

    pub(super) fn saved_orders_section(
        &self,
        q: &Query,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Section {
        let form = &self.order_form;
        let placing = cx.active_drag_is::<NameDrag>();
        if form
            .names_edge
            .step(&form.names_scroll, Axis::Vertical, placing)
        {
            window.request_animation_frame();
        }

        let section = Section::new(
            q,
            icons::LIST_ORDERED,
            rox_i18n::t!("order-saved"),
            None,
            |rows| {
                rows.custom(
                    &["sort", "order", "saved", "custom", "arrange", "apply"],
                    || self.saved_orders_body(cx).into_any_element(),
                )
            },
        )
        .named(SAVED_SECTION);

        self.landed(section, window, cx)
    }

    fn saved_orders_body(&self, cx: &mut Context<Self>) -> Div {
        let saved = orders::saved();

        let intro = div()
            .text_xs()
            .text_color(palette::text_muted())
            .child(rox_i18n::t!("order-saved-intro"));

        let mut table = div()
            .flex()
            .flex_col()
            .border_t_1()
            .border_color(palette::border());
        if saved.is_empty() {
            table = table.child(
                div()
                    .py(tokens::SPACE_XS)
                    .border_b_1()
                    .border_color(palette::border())
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("order-saved-none")),
            );
        }
        for entry in &saved {
            table = table.child(self.saved_order_row(entry, cx));
        }

        div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .child(intro)
            .child(table)
            .child(self.order_builder(cx))
    }

    fn saved_order_row(&self, saved: &SavedOrder, cx: &mut Context<Self>) -> Stateful<Div> {
        let form = &self.order_form;
        let editing = form.kind == saved.kind && form.editing.as_deref() == Some(&saved.name);
        let id = format!("{:?}:{}", saved.kind, saved.name);

        let edit = icon_button(icons::PENCIL, false, {
            let saved = saved.clone();
            cx.listener(move |this, _, window, cx| this.edit_order(&saved, window, cx))
        })
        .keyed(ElementId::Name(format!("edit-order:{id}").into()));

        let remove = icon_button(icons::CLOSE, false, {
            let saved = saved.clone();
            cx.listener(move |this, _, _, cx| this.ask_delete_order(&saved, cx))
        })
        .keyed(ElementId::Name(format!("delete-order:{id}").into()));

        div()
            .id(ElementId::Name(format!("saved-order:{id}").into()))
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_MD)
            .py(tokens::SPACE_XS)
            .border_b_1()
            .border_color(palette::border())
            .child(
                div()
                    .w(NAME_COL_W)
                    .flex_none()
                    .truncate()
                    .when(editing, |d| d.text_color(palette::accent()))
                    .child(saved.name.clone()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .child(match &saved.by_hand {
                        Some(names) => hand_line(saved.kind, names.len()),

                        None => sorts_line(saved.kind, &saved.sorts),
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_none()
                    .child(edit)
                    .child(remove),
            )
    }

    fn order_builder(&self, cx: &mut Context<Self>) -> Div {
        let form = &self.order_form;
        let kind = form.kind;
        let cut = Cut::of(kind);
        let by_hand = form.by_hand;
        let this = cx.entity().downgrade();

        let title = match &form.editing {
            Some(name) => rox_i18n::t!("order-editing", name = name.as_str()),

            None => rox_i18n::t!("order-new"),
        };

        let kinds = settings_ui::select_field("order-kind", kind_label(kind), false)
            .w(KIND_W)
            .dropdown_menu({
                let this = this.clone();
                move |mut menu, _, _| {
                    for listed in KINDS.iter().copied() {
                        let this = this.clone();
                        menu = menu.item(
                            PopupMenuItem::new(kind_label(listed))
                                .checked(listed == kind)
                                .on_click(move |_, _, cx| {
                                    this.update(cx, |this, cx| this.set_order_kind(listed, cx))
                                        .ok();
                                }),
                        );
                    }
                    menu
                }
            });

        // A saved order stays what it is. A new one of a kind that can be put in order by
        // hand is either.
        let way_label = |by_hand| match by_hand {
            true => rox_i18n::t!("order-by-hand"),

            false => rox_i18n::t!("order-by-fields"),
        };
        let ways = (form.editing.is_none() && orders::hand_ordered(kind)).then(|| {
            let this = this.clone();

            settings_ui::select_field("order-way", way_label(by_hand), false)
                .w(KIND_W)
                .dropdown_menu(move |mut menu, _, _| {
                    for way in [false, true] {
                        let this = this.clone();
                        menu = menu.item(
                            PopupMenuItem::new(way_label(way))
                                .checked(way == by_hand)
                                .on_click(move |_, _, cx| {
                                    this.update(cx, |this, cx| this.set_order_by_hand(way, cx))
                                        .ok();
                                }),
                        );
                    }
                    menu
                })
        });

        let start = (!by_hand).then(|| {
            let this = this.clone();

            settings_ui::menu_button(
                "order-start",
                rox_i18n::t!("order-start-from"),
                icons::LIST_ORDERED,
            )
            .dropdown_menu(move |mut menu, _, _| {
                for (at, choice) in choices(kind).iter().enumerate() {
                    let this = this.clone();
                    let label = order_ui::keys_label(kind, cut, choice.keys.iter().copied());
                    menu = menu.item(PopupMenuItem::new(label).on_click(move |_, _, cx| {
                        this.update(cx, |this, cx| this.start_order_from(at, cx))
                            .ok();
                    }));
                }
                menu
            })
        });

        let head = settings_ui::block_header(
            div().min_w_0().truncate().child(title),
            div()
                .flex()
                .flex_row()
                .flex_none()
                .items_center()
                .gap(tokens::SPACE_XS)
                .child(kinds)
                .children(ways)
                .children(start),
        );

        let body = match by_hand {
            true => self.hand_names(cx),

            false => self.sorts_editor(cx),
        };

        let named = !form.name.read(cx).value().trim().is_empty();
        let apply = (!by_hand).then(|| self.apply_all_button(cx));
        let foot = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(tokens::SPACE_SM)
            .child(div().flex_1().min_w(px(140.)).child(Input::new(&form.name)))
            .child(small_button(
                rox_i18n::t!("dialog-save"),
                icons::CHECK,
                !named || (!by_hand && form.sorts.is_empty()),
                cx.listener(|this, _, window, cx| this.save_order(window, cx)),
            ))
            .children(apply)
            .when(form.editing.is_some(), |d| {
                d.child(small_button(
                    rox_i18n::t!("settings-common-done"),
                    icons::CLOSE,
                    false,
                    cx.listener(|this, _, window, cx| this.new_order(window, cx)),
                ))
            });

        div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .pt(tokens::SPACE_SM)
            .child(head)
            .child(body)
            .child(foot)
    }

    /// Apply to All, inert with the reason on it while no panel holds an order for the
    /// kind being built.
    fn apply_all_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let reach = self.order_form.counted();

        // A window draws once as it opens, inside the update of the workspace whose action
        // opened it, and a count there would read that workspace mid-update. So the count
        // waits for the update to end, and the builder draws again with it.
        if reach.is_none() {
            let settings = cx.entity().downgrade();

            cx.defer(move |cx| {
                settings
                    .update(cx, |this, cx| {
                        if this.order_form.counted().is_none() {
                            this.order_form.count(cx);
                            cx.notify();
                        }
                    })
                    .ok();
            });
        }

        let nowhere = reach == Some(Reach::default());
        let button = small_button(
            rox_i18n::t!("order-apply-all"),
            icons::LAYOUT_GRID,
            nowhere,
            cx.listener(|this, _, _, cx| this.ask_apply_order(cx)),
        );

        match nowhere {
            true => Tip::keyed("order-apply-none", rox_i18n::t!("order-apply-none"))
                .apply(div().flex_none().child(button))
                .into_any_element(),

            false => button.into_any_element(),
        }
    }

    /// The keys of the order being built, and the library's first few things under them.
    fn sorts_editor(&self, cx: &mut Context<Self>) -> Div {
        let form = &self.order_form;

        let editor = arrange_editor_captioned(
            "order-sorts",
            order_ui::sort_entries(form.kind, keys(form.kind)),
            &form.sorts,
            Captions {
                placed: rox_i18n::t!("order-sort-by"),
                tray: rox_i18n::t!("order-unused"),
            },
            Self::set_order_sorts,
            cx,
        );

        let rows = form.preview(self.library.read(cx));
        let preview = div()
            .w(PREVIEW_W)
            .max_w(relative(1.))
            .flex_none()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_XS)
            .child(
                div()
                    .text_xs()
                    .text_color(palette::text_faint())
                    .child(rox_i18n::t!("order-first-in-list")),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .py(tokens::SPACE_XS)
                    .rounded(tokens::RADIUS)
                    .border_1()
                    .border_color(palette::border())
                    .text_xs()
                    .children(rows.into_iter().map(order_ui::preview_line)),
            );

        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_start()
            .gap(tokens::SPACE_MD)
            .child(div().flex_1().min_w(px(240.)).child(editor))
            .child(preview)
    }

    /// How an order by hand gets its names, and the names of the saved one being changed.
    /// A name drags onto another to go in front of it, and each change is saved as it is
    /// made.
    fn hand_names(&self, cx: &mut Context<Self>) -> Div {
        let form = &self.order_form;
        let note = div()
            .text_xs()
            .text_color(palette::text_muted())
            .child(rox_i18n::t!("order-by-hand-intro"));

        let names = form
            .editing
            .as_deref()
            .and_then(|saved| orders::by_hand(form.kind, saved))
            .unwrap_or_default();
        if names.is_empty() {
            return div().child(note);
        }

        let missing = form.missing(&names, self.library.read(cx));
        let lead = palette::accent();

        let rows = names
            .iter()
            .zip(missing)
            .enumerate()
            .map(|(at, (name, missing))| {
                let shared: SharedString = name.clone().into();
                let target = name.clone();
                let gone = name.clone();

                div()
                    .id(ElementId::Name(format!("hand-name:{name}").into()))
                    .h(px(26.))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .px(tokens::SPACE_SM)
                    .border_t_2()
                    .border_color(gpui::transparent_black())
                    .cursor_pointer()
                    .hover(|d| d.bg(palette::bg_control_hover()))
                    .on_drag(
                        NameDrag {
                            name: shared.clone(),
                        },
                        |drag, _, _, cx| {
                            cx.new(|_| NameDragPreview {
                                name: drag.name.clone(),
                            })
                        },
                    )
                    .drag_over::<NameDrag>(move |style, _, _, _| style.border_color(lead))
                    .on_drop(cx.listener(move |this, drag: &NameDrag, _, cx| {
                        this.place_hand_name(&drag.name, Some(&target), cx);
                    }))
                    .child(
                        div()
                            .w(px(28.))
                            .flex_none()
                            .text_xs()
                            .text_color(palette::text_faint())
                            .child((at + 1).to_string()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .when(missing, |d| d.text_color(palette::text_muted()))
                            .child(shared),
                    )
                    .when(missing, |d| {
                        d.child(
                            div()
                                .flex_none()
                                .text_xs()
                                .text_color(palette::text_faint())
                                .child(rox_i18n::t!("order-by-hand-missing")),
                        )
                    })
                    .child(
                        icon_button(
                            icons::CLOSE,
                            false,
                            cx.listener(move |this, _, _, cx| this.drop_hand_name(&gone, cx)),
                        )
                        .keyed(ElementId::Name(format!("drop-hand-name:{name}").into())),
                    )
            });

        // Under the last name, for a name dragged to the end.
        let tail = div()
            .h(px(12.))
            .border_t_2()
            .border_color(gpui::transparent_black())
            .drag_over::<NameDrag>(move |style, _, _, _| style.border_color(lead))
            .on_drop(cx.listener(|this, drag: &NameDrag, _, cx| {
                this.place_hand_name(&drag.name, None, cx);
            }));

        let list = div()
            .id("order-hand-names")
            .max_h(NAMES_MAX_H)
            .overflow_y_scroll()
            .track_scroll(&form.names_scroll)
            .on_drag_move(cx.listener(|this, moved: &DragMoveEvent<NameDrag>, _, cx| {
                let at = moved.event.position;
                if this
                    .order_form
                    .names_edge
                    .aim(at, moved.bounds, Axis::Vertical)
                {
                    cx.notify();
                }
            }))
            .flex()
            .flex_col()
            .rounded(tokens::RADIUS)
            .border_1()
            .border_color(palette::border())
            .children(rows)
            .child(tail);

        div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .child(note)
            .child(list)
    }
}

#[cfg(test)]
mod tests {
    use rox_library::projection::SortKey;

    use super::*;

    fn saved_order(name: &str, kind: Kind, key: SortKey) -> SavedOrder {
        SavedOrder::sorted(name, kind, Order::by(key, true))
    }

    fn names(saved: &[SavedOrder]) -> Vec<(&str, Kind, SortKey)> {
        saved
            .iter()
            .map(|held| (held.name.as_str(), held.kind, held.sorts.sorts()[0].key))
            .collect()
    }

    fn saved() -> Vec<SavedOrder> {
        vec![
            saved_order("Newest", Kind::Album, SortKey::Added),
            saved_order("Most played", Kind::Album, SortKey::Plays),
            saved_order("Newest", Kind::Artist, SortKey::Added),
        ]
    }

    #[test]
    fn a_new_name_is_kept_at_the_end() {
        let entry = saved_order("Best", Kind::Album, SortKey::Rating);

        assert_eq!(
            names(&kept(saved(), entry, None)),
            [
                ("Newest", Kind::Album, SortKey::Added),
                ("Most played", Kind::Album, SortKey::Plays),
                ("Newest", Kind::Artist, SortKey::Added),
                ("Best", Kind::Album, SortKey::Rating),
            ]
        );
    }

    #[test]
    fn a_name_in_use_within_the_kind_is_written_over() {
        let entry = saved_order("Newest", Kind::Album, SortKey::Year);

        assert_eq!(
            names(&kept(saved(), entry, None)),
            [
                ("Newest", Kind::Album, SortKey::Year),
                ("Most played", Kind::Album, SortKey::Plays),
                ("Newest", Kind::Artist, SortKey::Added),
            ],
            "the artists' order of that name is another order"
        );
    }

    #[test]
    fn the_order_being_changed_keeps_its_place_under_a_new_name() {
        let renamed = saved_order("Latest", Kind::Album, SortKey::Added);
        assert_eq!(
            names(&kept(saved(), renamed, Some("Newest"))),
            [
                ("Latest", Kind::Album, SortKey::Added),
                ("Most played", Kind::Album, SortKey::Plays),
                ("Newest", Kind::Artist, SortKey::Added),
            ]
        );

        let onto_another = saved_order("Newest", Kind::Album, SortKey::Plays);
        assert_eq!(
            names(&kept(saved(), onto_another, Some("Most played"))),
            [
                ("Newest", Kind::Album, SortKey::Plays),
                ("Newest", Kind::Artist, SortKey::Added),
            ],
            "renamed onto another order's name, it takes the name alone"
        );

        let gone = saved_order("Best", Kind::Album, SortKey::Rating);
        assert_eq!(
            kept(saved(), gone, Some("Deleted meanwhile")).len(),
            4,
            "with nothing to change it is a new order"
        );
    }

    #[test]
    fn a_rename_is_of_an_order_by_hand_that_stays_one() {
        let mut held = saved();
        held.push(SavedOrder::by_hand(
            "Mine",
            Kind::Artist,
            vec!["Beta".into()],
        ));
        let renamed = SavedOrder::by_hand("Favourites", Kind::Artist, vec!["Beta".into()]);

        assert_eq!(
            hand_rename(&held, &renamed, Some("Mine")),
            Some(("Mine", "Favourites"))
        );
        assert_eq!(hand_rename(&held, &renamed, None), None, "a new order");
        assert_eq!(
            hand_rename(&held, &renamed, Some("Newest")),
            None,
            "the order being changed has sorts"
        );

        let same = SavedOrder::by_hand("Mine", Kind::Artist, Vec::new());
        assert_eq!(hand_rename(&held, &same, Some("Mine")), None);

        let kept = kept(held, renamed, Some("Mine"));
        assert_eq!(kept.len(), 4);
        assert_eq!(kept[3].name, "Favourites");
        assert_eq!(kept[3].by_hand, Some(vec!["Beta".to_string()]));
    }

    #[test]
    fn every_kind_has_a_name_and_keys_to_build_from() {
        for kind in KINDS.iter().copied() {
            let entries = order_ui::sort_entries(kind, keys(kind));

            assert_eq!(entries.len(), keys(kind).len(), "{kind:?}");
            assert!(
                entries.iter().all(|entry| entry.variants.len() == 2),
                "{kind:?}"
            );
            assert!(!base_sorts(kind).is_empty(), "{kind:?}");
        }
        assert_eq!(kind_label(Kind::Album), "Albums");
    }
}
