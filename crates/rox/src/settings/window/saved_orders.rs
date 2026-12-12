use std::cell::RefCell;

use gpui::{ScrollAnchor, relative};
use rox_core::settings::orders::{self, SavedOrder};
use rox_library::order::{Cut, Kind, Order, Sort, choices, descends_first, keys};
use rox_panel_api::order::{self as order_ui, PreviewRow, SAVED_SECTION};
use rox_panel_api::panel::{ArrangeEntry, Captions, arrange_editor_captioned};

use super::*;

const PREVIEW_ROWS: usize = 6;
const PREVIEW_W: Pixels = px(260.);
const NAME_COL_W: Pixels = px(140.);
const KIND_W: Pixels = px(120.);

const KINDS: [Kind; 6] = [
    Kind::Track,
    Kind::Album,
    Kind::Artist,
    Kind::Genre,
    Kind::Year,
    Kind::Composer,
];

pub(super) fn kind_label(kind: Kind) -> SharedString {
    match kind {
        Kind::Track => rox_i18n::t!("order-kind-tracks"),

        Kind::Album => rox_i18n::t!("order-kind-albums"),

        Kind::Artist => rox_i18n::t!("order-kind-artists"),

        Kind::Genre => rox_i18n::t!("order-kind-genres"),

        Kind::Year => rox_i18n::t!("order-kind-years"),

        Kind::Composer => rox_i18n::t!("order-kind-composers"),
    }
}

/// The sorts a kind's base order runs, which a new order starts from.
fn base_sorts(kind: Kind) -> Vec<Sort> {
    Order::default().spelled(kind).sorts().to_vec()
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

/// The order being built on the Library page.
pub(super) struct OrderForm {
    kind: Kind,
    sorts: Vec<Sort>,
    name: Entity<InputState>,
    /// The saved order being changed, by the name it is saved under.
    editing: Option<String>,
    /// The library's first rows under the order as it was last drawn. A list of tracks
    /// takes a millisecond or two to read, too long for every frame.
    preview: RefCell<Option<Preview>>,
    _submit: Subscription,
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

        Self {
            kind: Kind::Album,
            sorts: base_sorts(Kind::Album),
            name,
            editing: None,
            preview: RefCell::new(None),
            _submit,
        }
    }

    /// Has the preview read the library again the next time it draws.
    pub(super) fn forget_preview(&self) {
        self.preview.take();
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

/// Every key the kind sorts by as an entry of the editor, with a direction to pick on each.
fn key_entries(kind: Kind) -> Vec<ArrangeEntry<Sort>> {
    let cut = Cut::of(kind);

    keys(kind)
        .into_iter()
        .map(|key| {
            let toward = |descending| Sort { key, descending };

            ArrangeEntry {
                id: format!("{key:?}").into(),
                label: order_ui::key_label(kind, cut, key),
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
    fn landed(&self, section: Section, window: &mut Window, cx: &mut App) -> Section {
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
        self.order_form.editing = None;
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

    pub(super) fn save_order(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let form = &self.order_form;
        let name = form.name.read(cx).value().trim().to_string();
        if name.is_empty() || form.sorts.is_empty() {
            return;
        }

        let entry = SavedOrder {
            name: name.clone(),
            kind: form.kind,
            sorts: form.order(),
        };
        orders::save(kept(orders::saved(), entry, form.editing.as_deref()), cx);

        self.order_form.editing = Some(name);
        cx.notify();
    }

    fn edit_order(&mut self, saved: &SavedOrder, window: &mut Window, cx: &mut Context<Self>) {
        self.order_form.kind = saved.kind;
        self.order_form.sorts = saved.sorts.sorts().to_vec();
        self.order_form.editing = Some(saved.name.clone());
        self.order_form
            .name
            .update(cx, |input, cx| input.set_value(&saved.name, window, cx));
        cx.notify();
    }

    fn delete_order(&mut self, kind: Kind, name: &str, cx: &mut Context<Self>) {
        let mut saved = orders::saved();
        saved.retain(|held| held.kind != kind || held.name != name);
        orders::save(saved, cx);

        let form = &mut self.order_form;
        if form.kind == kind && form.editing.as_deref() == Some(name) {
            form.editing = None;
        }
        cx.notify();
    }

    /// Leaves the saved order being changed, for a new one of the same kind.
    fn done_order(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.order_form.editing = None;
        self.order_form.sorts = base_sorts(self.order_form.kind);
        self.order_form
            .name
            .update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }

    fn ask_apply_order(&mut self, cx: &mut Context<Self>) {
        let kind = self.order_form.kind;
        let order = self.order_form.order().settled(kind);

        self.pending = Some(Pending::ApplyOrder {
            kind,
            label: order_ui::order_label(kind, Cut::of(kind), &order),
            reach: crate::workspace::order_reach(kind, cx),
            order,
        });
        cx.notify();
    }

    pub(super) fn saved_orders_section(
        &self,
        q: &Query,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Section {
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
            let (kind, name) = (saved.kind, saved.name.clone());
            cx.listener(move |this, _, _, cx| this.delete_order(kind, &name, cx))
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
                    .child(sorts_line(saved.kind, &saved.sorts)),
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
                    for listed in KINDS {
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

        let start = settings_ui::menu_button(
            "order-start",
            rox_i18n::t!("order-start-from"),
            icons::LIST_ORDERED,
        )
        .dropdown_menu({
            let this = this.clone();
            move |mut menu, _, _| {
                for (at, choice) in choices(kind).iter().enumerate() {
                    let this = this.clone();
                    let label = order_ui::keys_label(kind, cut, choice.keys.iter().copied());
                    menu = menu.item(PopupMenuItem::new(label).on_click(move |_, _, cx| {
                        this.update(cx, |this, cx| this.start_order_from(at, cx))
                            .ok();
                    }));
                }
                menu
            }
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
                .child(start),
        );

        let editor = arrange_editor_captioned(
            "order-sorts",
            key_entries(kind),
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

        let named = !form.name.read(cx).value().trim().is_empty();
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
                !named || form.sorts.is_empty(),
                cx.listener(|this, _, window, cx| this.save_order(window, cx)),
            ))
            .child(small_button(
                rox_i18n::t!("order-apply-all"),
                icons::LAYOUT_GRID,
                false,
                cx.listener(|this, _, _, cx| this.ask_apply_order(cx)),
            ))
            .when(form.editing.is_some(), |d| {
                d.child(small_button(
                    rox_i18n::t!("settings-common-done"),
                    icons::CLOSE,
                    false,
                    cx.listener(|this, _, window, cx| this.done_order(window, cx)),
                ))
            });

        div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .pt(tokens::SPACE_SM)
            .child(head)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_start()
                    .gap(tokens::SPACE_MD)
                    .child(div().flex_1().min_w(px(240.)).child(editor))
                    .child(preview),
            )
            .child(foot)
    }
}

#[cfg(test)]
mod tests {
    use rox_library::projection::SortKey;

    use super::*;

    fn saved_order(name: &str, kind: Kind, key: SortKey) -> SavedOrder {
        SavedOrder {
            name: name.into(),
            kind,
            sorts: Order::by(key, true),
        }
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
    fn every_kind_has_a_name_and_keys_to_build_from() {
        for kind in KINDS {
            let entries = key_entries(kind);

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
