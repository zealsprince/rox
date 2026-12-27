use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, DismissEvent, Div, ElementId, Entity, FocusHandle, Focusable,
    KeyDownEvent, MouseButton, MouseDownEvent, Pixels, Point, SharedString, Stateful, Subscription,
    Window, anchored, div, prelude::*, px, svg,
};
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use gpui_component::tooltip::Tooltip;
use rox_design::palette::deferred;
use serde::de::{self, DeserializeOwned};
use serde::{Deserialize, Deserializer, Serialize, Serializer, ser};
use serde_json::Value;

use rox_design::assets::icons;
use rox_design::{palette, tokens};

use crate::piece_actions::{ActionSlots, PieceActions};

pub struct ArrangeSpec<V: 'static> {
    pub key: &'static str,
    pub icon: Option<&'static str>,
    pub value: V,
    pub repeats: bool,
    pub variants: &'static [ArrangeVariant<V>],
}

pub struct ArrangeVariant<V: 'static> {
    pub key: &'static str,
    pub value: V,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GapLength {
    #[default]
    Stretch,
    Small,
    Medium,
    Large,
}

impl GapLength {
    /// A row already puts a gap between its pieces, so Small starts at the ladder's top and
    /// each step doubles.
    pub fn fixed(self) -> Option<Pixels> {
        match self {
            GapLength::Stretch => None,

            GapLength::Small => Some(tokens::SPACE_MD),

            GapLength::Medium => Some(tokens::SPACE_MD * 2.0),

            GapLength::Large => Some(tokens::SPACE_MD * 4.0),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DividerStyle {
    #[default]
    Stretch,
    Small,
    Medium,
    Large,
    Bar,
}

impl DividerStyle {
    pub fn length(self) -> Option<GapLength> {
        match self {
            DividerStyle::Stretch => Some(GapLength::Stretch),

            DividerStyle::Small => Some(GapLength::Small),

            DividerStyle::Medium => Some(GapLength::Medium),

            DividerStyle::Large => Some(GapLength::Large),

            DividerStyle::Bar => None,
        }
    }
}

fn gap_run(piece: Div, length: GapLength) -> Div {
    match length.fixed() {
        Some(run) => piece.flex_none().w(run),

        None => piece.flex_1(),
    }
}

pub fn spacer(length: GapLength) -> Div {
    gap_run(div(), length)
}

pub fn divider(style: DividerStyle, bar: Pixels) -> Div {
    let line = div().bg(palette::border());

    match style.length() {
        Some(length) => gap_run(line.h(px(1.)), length),

        None => line.flex_none().w(px(1.)).h(bar),
    }
}

pub fn bar_height(scale: f32) -> Pixels {
    palette::scaled_px(13.) * scale
}

#[macro_export]
macro_rules! spacer_spec {
    ($piece:path) => {
        $crate::panel::ArrangeSpec {
            key: "head-piece-spacer",
            icon: Some($crate::panel::SPACER_ICON),
            value: $piece($crate::panel::GapLength::Stretch),
            repeats: true,
            variants: &[
                $crate::panel::ArrangeVariant {
                    key: "piece-length-stretch",
                    value: $piece($crate::panel::GapLength::Stretch),
                },
                $crate::panel::ArrangeVariant {
                    key: "piece-length-small",
                    value: $piece($crate::panel::GapLength::Small),
                },
                $crate::panel::ArrangeVariant {
                    key: "piece-length-medium",
                    value: $piece($crate::panel::GapLength::Medium),
                },
                $crate::panel::ArrangeVariant {
                    key: "piece-length-large",
                    value: $piece($crate::panel::GapLength::Large),
                },
            ],
        }
    };
}

#[macro_export]
macro_rules! divider_spec {
    ($piece:path) => {
        $crate::panel::ArrangeSpec {
            key: "head-piece-divider",
            icon: Some($crate::panel::DIVIDER_ICON),
            value: $piece($crate::panel::DividerStyle::Stretch),
            repeats: true,
            variants: &[
                $crate::panel::ArrangeVariant {
                    key: "piece-length-stretch",
                    value: $piece($crate::panel::DividerStyle::Stretch),
                },
                $crate::panel::ArrangeVariant {
                    key: "piece-length-small",
                    value: $piece($crate::panel::DividerStyle::Small),
                },
                $crate::panel::ArrangeVariant {
                    key: "piece-length-medium",
                    value: $piece($crate::panel::DividerStyle::Medium),
                },
                $crate::panel::ArrangeVariant {
                    key: "piece-length-large",
                    value: $piece($crate::panel::DividerStyle::Large),
                },
                $crate::panel::ArrangeVariant {
                    key: "piece-length-bar",
                    value: $piece($crate::panel::DividerStyle::Bar),
                },
            ],
        }
    };
}

pub const SPACER_ICON: &str = icons::MOVE_HORIZONTAL;
pub const DIVIDER_ICON: &str = icons::MINUS;

#[derive(Clone)]
pub struct ArrangeEntry<V> {
    /// Stable across locales and registry rebuilds, or a drag loses its state mid-gesture. Derive
    /// it from the item's identity, never its label.
    pub id: SharedString,
    pub label: SharedString,
    pub icon: Option<&'static str>,
    pub value: V,
    pub repeats: bool,
    pub variants: Vec<(SharedString, V)>,
}

impl<V: PartialEq + Copy> ArrangeSpec<V> {
    fn owns(&self, value: V) -> bool {
        self.value == value || self.variants.iter().any(|variant| variant.value == value)
    }

    pub fn entry_as<W>(&self, wrap: impl Fn(V) -> W) -> ArrangeEntry<W> {
        ArrangeEntry {
            id: SharedString::new_static(self.key),
            label: rox_i18n::t!(self.key),
            icon: self.icon,
            value: wrap(self.value),
            repeats: self.repeats,
            variants: self
                .variants
                .iter()
                .map(|variant| (rox_i18n::t!(variant.key), wrap(variant.value)))
                .collect(),
        }
    }
}

impl<V: PartialEq + Copy> ArrangeEntry<V> {
    fn owns(&self, value: V) -> bool {
        self.value == value || self.variants.iter().any(|(_, variant)| *variant == value)
    }
}

pub enum Arrangement<V: 'static> {
    Stock(&'static [ArrangeSpec<V>]),
    Built(Rc<[ArrangeEntry<V>]>),
}

impl<V: 'static> Clone for Arrangement<V> {
    fn clone(&self) -> Self {
        match self {
            Arrangement::Stock(specs) => Arrangement::Stock(specs),

            Arrangement::Built(entries) => Arrangement::Built(entries.clone()),
        }
    }
}

impl<V: 'static> From<&'static [ArrangeSpec<V>]> for Arrangement<V> {
    fn from(specs: &'static [ArrangeSpec<V>]) -> Self {
        Arrangement::Stock(specs)
    }
}

impl<V: 'static> From<Vec<ArrangeEntry<V>>> for Arrangement<V> {
    fn from(entries: Vec<ArrangeEntry<V>>) -> Self {
        Arrangement::Built(entries.into())
    }
}

impl<V: PartialEq + Copy + 'static> Arrangement<V> {
    fn place(&self, value: V) -> Option<usize> {
        match self {
            Arrangement::Stock(specs) => specs.iter().position(|spec| spec.owns(value)),

            Arrangement::Built(entries) => entries.iter().position(|entry| entry.owns(value)),
        }
    }

    fn same(&self, a: V, b: V) -> bool {
        a == b
            || self
                .place(a)
                .is_some_and(|place| self.place(b) == Some(place))
    }

    fn holds(&self, items: &[V], value: V) -> bool {
        items.iter().any(|item| self.same(*item, value))
    }

    fn repeats(&self, value: V) -> bool {
        let Some(place) = self.place(value) else {
            return false;
        };

        match self {
            Arrangement::Stock(specs) => specs[place].repeats,

            Arrangement::Built(entries) => entries[place].repeats,
        }
    }

    fn rank(&self, value: V) -> usize {
        self.place(value).unwrap_or(usize::MAX)
    }

    fn entries(&self) -> Vec<ArrangeEntry<V>> {
        match self {
            Arrangement::Stock(specs) => specs.iter().map(|spec| spec.entry_as(|v| v)).collect(),

            Arrangement::Built(entries) => entries.to_vec(),
        }
    }
}

pub trait ArrangeItem: Serialize + DeserializeOwned + PartialEq + Copy + 'static {
    fn catalog() -> &'static [ArrangeSpec<Self>];
}

/// Reshapes serde's derived form so a list from before an item had variants still reads.
pub struct SavedItem<V>(pub V);

#[derive(Serialize, Deserialize)]
struct RichItem {
    item: String,
    variant: Value,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum ItemWire {
    Bare(String),
    Rich(RichItem),
}

fn derived_name<V: Serialize>(value: V) -> Option<String> {
    match serde_json::to_value(value).ok()? {
        Value::String(name) => Some(name),

        Value::Object(map) => map.into_iter().next().map(|(name, _)| name),

        _ => None,
    }
}

impl<V: ArrangeItem> Serialize for SavedItem<V> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let derived = serde_json::to_value(self.0).map_err(ser::Error::custom)?;
        let on_default = V::catalog().iter().any(|spec| spec.value == self.0);

        let tagged = match &derived {
            Value::Object(map) if map.len() == 1 => map.iter().next(),
            _ => None,
        };

        match tagged {
            Some((item, _)) if on_default => serializer.serialize_str(item),

            Some((item, variant)) => RichItem {
                item: item.clone(),
                variant: variant.clone(),
            }
            .serialize(serializer),

            None => derived.serialize(serializer),
        }
    }
}

impl<'de, V: ArrangeItem> Deserialize<'de> for SavedItem<V> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = match ItemWire::deserialize(deserializer)? {
            // serde only reads a variant carrying a choice in its tagged form.
            ItemWire::Bare(name) => match V::deserialize(Value::String(name.clone())) {
                Ok(value) => value,

                Err(e) => V::catalog()
                    .iter()
                    .map(|spec| spec.value)
                    .find(|value| derived_name(*value).as_deref() == Some(name.as_str()))
                    .ok_or_else(|| de::Error::custom(e))?,
            },

            ItemWire::Rich(RichItem { item, variant }) => {
                let tagged = Value::Object([(item.clone(), variant)].into_iter().collect());
                let value = V::deserialize(tagged).map_err(de::Error::custom)?;
                if !V::catalog().iter().any(|spec| spec.owns(value)) {
                    return Err(de::Error::custom(format!(
                        "{item} declares no such variant"
                    )));
                }
                value
            }
        };

        Ok(SavedItem(value))
    }
}

pub fn serialize_items<V: ArrangeItem, S: Serializer>(
    items: &[V],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.collect_seq(items.iter().map(|item| SavedItem(*item)))
}

pub fn deserialize_items<'de, V: ArrangeItem, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<V>, D::Error> {
    let saved = Vec::<SavedItem<V>>::deserialize(deserializer)?;
    Ok(saved.into_iter().map(|item| item.0).collect())
}

struct SavedRow<'a, V>(&'a [V]);

impl<V: ArrangeItem> Serialize for SavedRow<'_, V> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serialize_items(self.0, serializer)
    }
}

pub fn serialize_item_rows<V: ArrangeItem, S: Serializer>(
    rows: &[Vec<V>],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.collect_seq(rows.iter().map(|row| SavedRow(row)))
}

pub fn deserialize_item_rows<'de, V: ArrangeItem, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<Vec<V>>, D::Error> {
    let saved = Vec::<Vec<SavedItem<V>>>::deserialize(deserializer)?;
    Ok(saved
        .into_iter()
        .map(|row| row.into_iter().map(|item| item.0).collect())
        .collect())
}

#[derive(Clone)]
struct ArrangeDrag<V: Clone + 'static> {
    editor: &'static str,
    value: V,
    from: Option<(usize, usize)>,
    label: SharedString,
    icon: Option<&'static str>,
}

struct ChipPreview {
    label: SharedString,
    icon: Option<&'static str>,
}

impl Render for ChipPreview {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        chip(self.label.clone(), self.icon, false)
            .border_1()
            .border_color(palette::border_light())
    }
}

type MenuBuild = Rc<dyn Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu>;

#[derive(Default)]
struct VariantMenu(Option<(Point<Pixels>, Entity<PopupMenu>, Subscription)>);

/// gpui-component's `context_menu` only answers the right button, so the chip holds its own.
#[derive(IntoElement)]
struct VariantChip {
    id: ElementId,
    chip: Stateful<Div>,
    menu: MenuBuild,
}

impl RenderOnce for VariantChip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id, cx, |_, _| VariantMenu::default());

        let open = {
            let state = state.clone();
            let build = self.menu;
            Rc::new(
                move |position: Point<Pixels>, window: &mut Window, cx: &mut App| {
                    let build = build.clone();
                    let menu = PopupMenu::build(window, cx, move |menu, window, cx| {
                        build(menu, window, cx)
                    });
                    menu.focus_handle(cx).focus(window);

                    let dismiss = state.clone();
                    let subscription =
                        window.subscribe(&menu, cx, move |_, _: &DismissEvent, _, cx| {
                            dismiss.update(cx, |open, cx| {
                                open.0 = None;
                                cx.notify();
                            });
                        });
                    state.update(cx, |open, cx| {
                        open.0 = Some((position, menu, subscription));
                        cx.notify();
                    });
                },
            )
        };

        let overlay = state.read(cx).0.as_ref().map(|(position, menu, _)| {
            let close = state.clone();
            let shut = move |cx: &mut App| {
                close.update(cx, |open, cx| {
                    open.0 = None;
                    cx.notify();
                });
            };
            over_window(*position, menu.clone(), shut, window)
        });

        let left = open.clone();
        hinted(self.chip, overlay.is_some())
            .on_click(move |event, window, cx| left(event.position(), window, cx))
            .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                cx.stop_propagation();
                open(event.position, window, cx);
            })
            .children(overlay)
    }
}

/// Says how to open the chip, until it's open: the tip would draw over what the press opened.
fn hinted(chip: Stateful<Div>, open: bool) -> Stateful<Div> {
    if open {
        return chip;
    }

    let tip = rox_i18n::t!("arrange-chip-tip");
    chip.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
}

/// `face` over everything at `position`. A press anywhere off it calls `shut`.
fn over_window(
    position: Point<Pixels>,
    face: impl IntoElement,
    shut: impl Fn(&mut App) + Clone + 'static,
    window: &Window,
) -> gpui::Deferred {
    let size = window.bounds().size;
    let press = move |_: &MouseDownEvent, _: &mut Window, cx: &mut App| {
        cx.stop_propagation();
        shut(cx);
    };

    deferred(
        anchored().child(
            div()
                .w(size.width)
                .h(size.height)
                .occlude()
                .on_mouse_down(MouseButton::Left, press.clone())
                .on_mouse_down(MouseButton::Right, press.clone())
                .on_mouse_down(MouseButton::Middle, press)
                .child(
                    anchored()
                        .position(position)
                        .snap_to_window_with_margin(px(8.))
                        .child(face),
                ),
        ),
    )
    .with_priority(1)
}

type CardBuild = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

#[derive(Default)]
struct PieceCard(Option<(Point<Pixels>, FocusHandle)>);

/// A chip that opens a card of its piece's settings, which stays up while they change.
#[derive(IntoElement)]
struct PieceChip {
    id: ElementId,
    chip: Stateful<Div>,
    card: CardBuild,
}

impl RenderOnce for PieceChip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = window.use_keyed_state(self.id, cx, |_, _| PieceCard::default());

        let shut = {
            let state = state.clone();
            move |cx: &mut App| {
                state.update(cx, |card, cx| {
                    card.0 = None;
                    cx.notify();
                });
            }
        };
        let open = {
            let state = state.clone();
            move |position: Point<Pixels>, window: &mut Window, cx: &mut App| {
                state.update(cx, |card, cx| {
                    let focus = cx.focus_handle();
                    focus.focus(window);
                    card.0 = Some((position, focus));
                    cx.notify();
                });
            }
        };

        let held = state.read(cx).0.clone();
        let overlay = held.map(|(position, focus)| {
            let escape = shut.clone();
            let face = div()
                .track_focus(&focus)
                .on_key_down(move |event: &KeyDownEvent, _, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        escape(cx);
                    }
                })
                .occlude()
                .cursor_default()
                .p(tokens::SPACE_SM)
                .rounded(tokens::RADIUS)
                .border_1()
                .border_color(palette::border_light())
                .bg(palette::bg_elevated_opaque())
                .shadow_md()
                .child((self.card)(window, cx));

            over_window(position, face, shut, window)
        });

        let left = open.clone();
        hinted(self.chip, overlay.is_some())
            .on_click(move |event, window, cx| left(event.position(), window, cx))
            .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                cx.stop_propagation();
                open(event.position, window, cx);
            })
            .children(overlay)
    }
}

/// One look a piece can have, as a row of its card.
fn look_row(ix: usize, label: SharedString, picked: bool) -> Stateful<Div> {
    div()
        .id(("piece-look", ix))
        .flex()
        .items_center()
        .justify_between()
        .gap(tokens::SPACE_SM)
        .px(tokens::SPACE_SM)
        .py(tokens::SPACE_XS)
        .rounded(tokens::RADIUS)
        .text_sm()
        .cursor_pointer()
        .hover(|row| row.bg(palette::bg_menu_hover()))
        .child(label)
        .when(picked, |row| {
            row.child(
                svg()
                    .path(icons::CHECK)
                    .size(px(12.))
                    .flex_none()
                    .text_color(palette::accent()),
            )
        })
}

fn chip(label: SharedString, icon: Option<&'static str>, dimmed: bool) -> Div {
    div()
        .flex()
        .flex_row()
        .flex_none()
        .items_center()
        .gap(tokens::SPACE_XS)
        .px(tokens::SPACE_SM)
        .py(tokens::SPACE_XS)
        .rounded(tokens::RADIUS)
        .bg(palette::bg_control())
        .children(icon.map(|icon| {
            svg().path(icon).size(px(14.)).text_color(if dimmed {
                palette::text_faint()
            } else {
                palette::text_muted()
            })
        }))
        .child(
            div()
                .text_sm()
                .whitespace_nowrap()
                .text_color(if dimmed {
                    palette::text_muted()
                } else {
                    palette::text()
                })
                .child(label),
        )
}

fn chip_action(icon: &'static str) -> Div {
    div()
        .flex_none()
        .rounded(tokens::RADIUS)
        .cursor_pointer()
        .child(
            svg()
                .path(icon)
                .size(px(12.))
                .text_color(palette::text_faint())
                .hover(|s| s.text_color(palette::text())),
        )
}

fn well() -> Div {
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(tokens::SPACE_XS)
        .p(tokens::SPACE_XS)
        .rounded(tokens::RADIUS)
        .border_1()
        .border_color(palette::border())
        .min_h(px(36.))
}

fn caption(text: gpui::SharedString) -> Div {
    div()
        .text_xs()
        .text_color(palette::text_faint())
        .child(text)
}

fn insert_row_unique<V: PartialEq + Copy>(
    registry: &Arrangement<V>,
    row: &mut Vec<V>,
    value: V,
    at: usize,
    unique: bool,
) {
    let mut at = at.min(row.len());
    if unique {
        let mut ix = 0;
        row.retain(|v| {
            let keep = !registry.same(*v, value);
            if !keep && ix < at {
                at -= 1;
            }
            ix += 1;
            keep
        });
    }
    row.insert(at.min(row.len()), value);
}

fn moved_at<V: PartialEq + Copy>(
    registry: &Arrangement<V>,
    rows: &[Vec<V>],
    from: (usize, usize),
    to: (usize, usize),
) -> Vec<Vec<V>> {
    let mut rows = rows.to_vec();
    let Some(value) = rows.get(from.0).and_then(|row| row.get(from.1)).copied() else {
        return rows;
    };
    rows[from.0].remove(from.1);
    let (to_row, mut to_ix) = to;
    if to_row == from.0 && from.1 < to_ix {
        to_ix -= 1;
    }
    let unique = !registry.repeats(value);
    if let Some(row) = rows.get_mut(to_row) {
        insert_row_unique(registry, row, value, to_ix, unique);
    }
    rows
}

fn inserted<V: PartialEq + Copy>(
    registry: &Arrangement<V>,
    rows: &[Vec<V>],
    value: V,
    to: (usize, usize),
) -> Vec<Vec<V>> {
    let mut rows = rows.to_vec();
    let unique = !registry.repeats(value);
    if let Some(row) = rows.get_mut(to.0) {
        insert_row_unique(registry, row, value, to.1, unique);
    }
    rows
}

fn removed_at<V: Copy>(rows: &[Vec<V>], at: (usize, usize)) -> Vec<Vec<V>> {
    let mut rows = rows.to_vec();
    if let Some(row) = rows.get_mut(at.0)
        && at.1 < row.len()
    {
        row.remove(at.1);
    }
    rows
}

fn with_look<V: Copy>(rows: &[Vec<V>], at: (usize, usize), look: V) -> Vec<Vec<V>> {
    let mut rows = rows.to_vec();
    if let Some(slot) = rows.get_mut(at.0).and_then(|row| row.get_mut(at.1)) {
        *slot = look;
    }
    rows
}

fn removed_row<V: Copy>(rows: &[Vec<V>], at: usize) -> Vec<Vec<V>> {
    let mut rows = rows.to_vec();
    if rows.len() > 1 && at < rows.len() {
        rows.remove(at);
    }
    rows
}

fn without<V: PartialEq + Copy>(registry: &Arrangement<V>, items: &[V], value: V) -> Vec<V> {
    items
        .iter()
        .copied()
        .filter(|v| !registry.same(*v, value))
        .collect()
}

fn insert_stock<V: PartialEq + Copy>(registry: &Arrangement<V>, items: &[V], value: V) -> Vec<V> {
    let target = registry.rank(value);
    let at = items.iter().filter(|v| registry.rank(**v) < target).count();
    let mut items = items.to_vec();
    items.insert(at.min(items.len()), value);
    items
}

pub fn toggled<V: PartialEq + Copy + 'static>(
    registry: impl Into<Arrangement<V>>,
    items: &[V],
    value: V,
) -> Vec<V> {
    let registry = registry.into();

    if registry.holds(items, value) {
        without(&registry, items, value)
    } else {
        insert_stock(&registry, items, value)
    }
}

fn restored<V: PartialEq + Copy>(
    registry: &Arrangement<V>,
    stash: &[V],
    items: &[V],
    hidden: &[V],
) -> Option<Vec<V>> {
    let kept: Vec<V> = stash
        .iter()
        .copied()
        .filter(|v| !registry.holds(hidden, *v))
        .collect();
    (kept == items).then(|| stash.to_vec())
}

pub fn toggled_stashed<V: PartialEq + Copy + 'static>(
    registry: impl Into<Arrangement<V>>,
    items: &[V],
    stash: &mut Option<Vec<V>>,
    values: &[V],
) -> Vec<V> {
    let registry = registry.into();

    if values.iter().any(|value| registry.holds(items, *value)) {
        *stash = Some(items.to_vec());
        return items
            .iter()
            .copied()
            .filter(|value| !registry.holds(values, *value))
            .collect();
    }
    if let Some(kept) = stash
        .take()
        .and_then(|stash| restored(&registry, &stash, items, values))
    {
        return kept;
    }
    let mut out = items.to_vec();
    for value in values {
        if !registry.holds(&out, *value) {
            out = insert_stock(&registry, &out, *value);
        }
    }
    out
}

pub fn dedup<V: PartialEq + Copy + 'static>(
    registry: impl Into<Arrangement<V>>,
    items: Vec<V>,
) -> Vec<V> {
    let registry = registry.into();

    let mut out: Vec<V> = Vec::with_capacity(items.len());
    for item in items {
        if registry.repeats(item) || !registry.holds(&out, item) {
            out.push(item);
        }
    }
    out
}

/// What an editor calls its two wells: the one holding what is placed, and the tray of
/// what isn't.
#[derive(Clone)]
pub struct Captions {
    pub placed: SharedString,
    pub tray: SharedString,
}

impl Default for Captions {
    fn default() -> Self {
        Self {
            placed: rox_i18n::t!("arrange-shown"),
            tray: rox_i18n::t!("arrange-hidden"),
        }
    }
}

pub fn arrange_editor<P: 'static, V: PartialEq + Copy + 'static>(
    id: &'static str,
    registry: impl Into<Arrangement<V>>,
    items: &[V],
    apply: impl Fn(&mut P, Vec<V>, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Stateful<Div> {
    rows_editor(
        id,
        registry,
        &[items.to_vec()],
        Some(1),
        Manner::shown(),
        None,
        move |this, rows, cx| apply(this, rows.into_iter().next().unwrap_or_default(), cx),
        cx,
    )
}

/// [`arrange_editor`] where a piece can also run a command on a double-click.
pub fn arrange_editor_with_actions<P: 'static, V: PartialEq + Copy + 'static>(
    id: &'static str,
    registry: impl Into<Arrangement<V>>,
    items: &[V],
    slots: ActionSlots<P, V>,
    set: &PieceActions,
    apply: impl Fn(&mut P, Vec<V>, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Stateful<Div> {
    rows_editor(
        id,
        registry,
        &[items.to_vec()],
        Some(1),
        Manner::shown(),
        Some((slots, set)),
        move |this, rows, cx| apply(this, rows.into_iter().next().unwrap_or_default(), cx),
        cx,
    )
}

/// [`arrange_editor`] for a list whose entries aren't shown or hidden, under its own
/// captions. Such a list is built in the order it's meant, so the plus on a tray entry
/// puts it last.
pub fn arrange_editor_captioned<P: 'static, V: PartialEq + Copy + 'static>(
    id: &'static str,
    registry: impl Into<Arrangement<V>>,
    items: &[V],
    captions: Captions,
    apply: impl Fn(&mut P, Vec<V>, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Stateful<Div> {
    rows_editor(
        id,
        registry,
        &[items.to_vec()],
        Some(1),
        Manner::sequence(captions),
        None,
        move |this, rows, cx| apply(this, rows.into_iter().next().unwrap_or_default(), cx),
        cx,
    )
}

pub fn arrange_rows_editor<P: 'static, V: PartialEq + Copy + 'static>(
    id: &'static str,
    registry: impl Into<Arrangement<V>>,
    rows: &[Vec<V>],
    max_rows: Option<usize>,
    apply: impl Fn(&mut P, Vec<Vec<V>>, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Stateful<Div> {
    let manner = Manner::shown();
    rows_editor(id, registry, rows, max_rows, manner, None, apply, cx)
}

/// [`arrange_rows_editor`] where a piece can also run a command on a double-click.
#[allow(clippy::too_many_arguments)]
pub fn arrange_rows_editor_with_actions<P: 'static, V: PartialEq + Copy + 'static>(
    id: &'static str,
    registry: impl Into<Arrangement<V>>,
    rows: &[Vec<V>],
    max_rows: Option<usize>,
    slots: ActionSlots<P, V>,
    set: &PieceActions,
    apply: impl Fn(&mut P, Vec<Vec<V>>, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Stateful<Div> {
    let manner = Manner::shown();
    rows_editor(
        id,
        registry,
        rows,
        max_rows,
        manner,
        Some((slots, set)),
        apply,
        cx,
    )
}

/// Where the plus on a tray entry puts it in its row.
#[derive(Clone, Copy, PartialEq)]
enum Plus {
    /// Where the registry has it among the entries placed.
    InStockPlace,
    Last,
}

/// What an editor's two blocks are called and where its plus puts an entry.
struct Manner {
    captions: Captions,
    plus: Plus,
}

impl Manner {
    /// An editor of what is shown and hidden, in the registry's sequence.
    fn shown() -> Self {
        Self {
            captions: Captions::default(),
            plus: Plus::InStockPlace,
        }
    }

    /// An editor of a sequence the user builds, under its own captions.
    fn sequence(captions: Captions) -> Self {
        Self {
            captions,
            plus: Plus::Last,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn rows_editor<P: 'static, V: PartialEq + Copy + 'static>(
    id: &'static str,
    registry: impl Into<Arrangement<V>>,
    rows: &[Vec<V>],
    max_rows: Option<usize>,
    manner: Manner,
    slots: Option<(ActionSlots<P, V>, &PieceActions)>,
    apply: impl Fn(&mut P, Vec<Vec<V>>, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Stateful<Div> {
    let Manner { captions, plus } = manner;
    let rows: Vec<Vec<V>> = if rows.is_empty() {
        vec![Vec::new()]
    } else {
        rows.to_vec()
    };

    let registry = registry.into();
    let entries = registry.entries();

    let mut wells = div().flex().flex_col().gap(tokens::SPACE_XS);
    for (row_ix, row) in rows.iter().enumerate() {
        let mut bar = well();
        for (ix, value) in row.iter().copied().enumerate() {
            let Some(entry) = entries.iter().find(|entry| entry.owns(value)) else {
                continue;
            };
            let drag = ArrangeDrag {
                editor: id,
                value,
                from: Some((row_ix, ix)),
                label: entry.label.clone(),
                icon: entry.icon,
            };
            let named = slots.and_then(|(slots, _)| Some((slots, (slots.slot)(value)?)));
            let picks = !entry.variants.is_empty() || named.is_some();
            let acts = slots
                .zip(named)
                .is_some_and(|((_, set), (_, piece))| set.has(piece));
            let variant_label = entry
                .variants
                .iter()
                .find(|(_, variant)| *variant == value)
                .map(|(label, _)| label.clone());

            let chip_id = ElementId::from((entry.id.clone(), (row_ix << 16) | ix));
            let drop_registry = registry.clone();
            let drop_rows = rows.clone();
            let drop_apply = apply.clone();
            let hide_rows = rows.clone();
            let hide_apply = apply.clone();
            let placed = chip(entry.label.clone(), entry.icon, false)
                .id(chip_id.clone())
                .cursor_pointer()
                .on_drag(drag, |drag, _pos, _window, cx| {
                    cx.new(|_| ChipPreview {
                        label: drag.label.clone(),
                        icon: drag.icon,
                    })
                })
                .drag_over::<ArrangeDrag<V>>(move |style, drag, _, _| {
                    if drag.editor == id {
                        style.bg(palette::alpha(palette::accent(), 0x33))
                    } else {
                        style
                    }
                })
                .on_drop(cx.listener(move |this, drag: &ArrangeDrag<V>, _, cx| {
                    if drag.editor != id {
                        return;
                    }
                    let rows = match drag.from {
                        Some(from) => moved_at(&drop_registry, &drop_rows, from, (row_ix, ix)),
                        None => inserted(&drop_registry, &drop_rows, drag.value, (row_ix, ix)),
                    };
                    drop_apply(this, rows, cx);
                }))
                .when_some(variant_label, |chip, label| {
                    chip.child(
                        div()
                            .text_xs()
                            .whitespace_nowrap()
                            .text_color(palette::text_faint())
                            .child(label),
                    )
                })
                .when(acts, |chip| {
                    chip.child(
                        svg()
                            .path(icons::POINTER)
                            .size(px(10.))
                            .flex_none()
                            .text_color(palette::accent()),
                    )
                })
                .child(chip_action(icons::CLOSE).on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        if picks {
                            cx.stop_propagation();
                        }
                        hide_apply(this, removed_at(&hide_rows, (row_ix, ix)), cx);
                    }),
                ));
            if !picks {
                bar = bar.child(placed);
                continue;
            }

            let weak = cx.entity().downgrade();
            let pick_rows = rows.clone();
            let pick_apply = apply.clone();
            let variants = entry.variants.clone();

            if let Some((slots, piece)) = named {
                let label = entry.label.clone();
                let card: CardBuild = Rc::new(move |window, cx| {
                    let Some(this) = weak.upgrade() else {
                        return div().into_any_element();
                    };

                    let looks = variants.iter().enumerate().map(|(at, (label, variant))| {
                        let variant = *variant;
                        let weak = weak.clone();
                        let rows = pick_rows.clone();
                        let apply = pick_apply.clone();
                        look_row(at, label.clone(), variant == value).on_click(move |_, _, cx| {
                            let rows = with_look(&rows, (row_ix, ix), variant);
                            if let Some(this) = weak.upgrade() {
                                this.update(cx, |this, cx| apply(this, rows, cx));
                            }
                        })
                    });
                    let looks =
                        (!variants.is_empty()).then(|| div().flex().flex_col().children(looks));
                    let fields = slots.fields(&this, piece, window, cx);

                    div()
                        .flex()
                        .flex_col()
                        .gap(tokens::SPACE_SM)
                        .child(div().text_sm().child(label.clone()))
                        .children(looks)
                        .child(fields)
                        .into_any_element()
                });
                bar = bar.child(PieceChip {
                    id: chip_id,
                    chip: placed,
                    card,
                });
                continue;
            }

            let menu: MenuBuild = Rc::new(move |mut menu, _, _| {
                for (label, variant) in &variants {
                    let variant = *variant;
                    let weak = weak.clone();
                    let rows = pick_rows.clone();
                    let apply = pick_apply.clone();
                    menu = menu.item(
                        PopupMenuItem::new(label.clone())
                            .checked(variant == value)
                            .on_click(move |_, _, cx| {
                                let rows = with_look(&rows, (row_ix, ix), variant);
                                if let Some(this) = weak.upgrade() {
                                    this.update(cx, |this, cx| apply(this, rows, cx));
                                }
                            }),
                    );
                }
                menu
            });
            bar = bar.child(VariantChip {
                id: chip_id,
                chip: placed,
                menu,
            });
        }
        let tail_registry = registry.clone();
        let tail_rows = rows.clone();
        let tail_apply = apply.clone();
        let tail_to = (row_ix, row.len());
        bar = bar.child(
            div()
                .flex_1()
                .min_w(px(24.))
                .h(px(26.))
                .rounded(tokens::RADIUS)
                .drag_over::<ArrangeDrag<V>>(move |style, drag, _, _| {
                    if drag.editor == id {
                        style.bg(palette::alpha(palette::accent(), 0x33))
                    } else {
                        style
                    }
                })
                .on_drop(cx.listener(move |this, drag: &ArrangeDrag<V>, _, cx| {
                    if drag.editor != id {
                        return;
                    }
                    let rows = match drag.from {
                        Some(from) => moved_at(&tail_registry, &tail_rows, from, tail_to),
                        None => inserted(&tail_registry, &tail_rows, drag.value, tail_to),
                    };
                    tail_apply(this, rows, cx);
                })),
        );
        if row.is_empty() && rows.len() > 1 {
            let drop_rows = rows.clone();
            let drop_apply = apply.clone();
            bar = bar.child(chip_action(icons::CLOSE).on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    drop_apply(this, removed_row(&drop_rows, row_ix), cx);
                }),
            ));
        }
        wells = wells.child(bar);
    }
    if max_rows.is_none_or(|max| rows.len() < max) {
        let add_rows = rows.clone();
        let add_apply = apply.clone();
        let drop_registry = registry.clone();
        let drop_rows = rows.clone();
        let drop_apply = apply.clone();
        wells = wells.child(
            div()
                .id("add-row")
                .flex()
                .flex_row()
                .items_center()
                .justify_center()
                .gap(tokens::SPACE_XS)
                .p(tokens::SPACE_XS)
                .min_h(px(36.))
                .rounded(tokens::RADIUS)
                .border_1()
                .border_dashed()
                .border_color(palette::border())
                .cursor_pointer()
                .hover(|s| s.border_color(palette::border_light()))
                .child(
                    svg()
                        .path(icons::PLUS)
                        .size(px(12.))
                        .text_color(palette::text_faint()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(palette::text_faint())
                        .child(rox_i18n::t!("arrange-add-row")),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut rows = add_rows.clone();
                    rows.push(Vec::new());
                    add_apply(this, rows, cx);
                }))
                .drag_over::<ArrangeDrag<V>>(move |style, drag, _, _| {
                    if drag.editor == id {
                        style.bg(palette::alpha(palette::accent(), 0x33))
                    } else {
                        style
                    }
                })
                .on_drop(cx.listener(move |this, drag: &ArrangeDrag<V>, _, cx| {
                    if drag.editor != id {
                        return;
                    }
                    let mut rows = drop_rows.clone();
                    rows.push(Vec::new());
                    let to = (rows.len() - 1, 0);
                    let rows = match drag.from {
                        Some(from) => moved_at(&drop_registry, &rows, from, to),
                        None => inserted(&drop_registry, &rows, drag.value, to),
                    };
                    drop_apply(this, rows, cx);
                })),
        );
    }

    let tray_rows = rows.clone();
    let tray_apply = apply.clone();
    let mut tray = well()
        .drag_over::<ArrangeDrag<V>>(move |style, drag, _, _| {
            if drag.editor == id {
                style.bg(palette::alpha(palette::accent(), 0x1a))
            } else {
                style
            }
        })
        .on_drop(cx.listener(move |this, drag: &ArrangeDrag<V>, _, cx| {
            if drag.editor != id {
                return;
            }
            let Some(from) = drag.from else {
                return;
            };
            tray_apply(this, removed_at(&tray_rows, from), cx);
        }));
    for entry in entries
        .iter()
        .filter(|entry| entry.repeats || rows.iter().any(|row| !row.iter().any(|v| entry.owns(*v))))
    {
        let drag = ArrangeDrag {
            editor: id,
            value: entry.value,
            from: None,
            label: entry.label.clone(),
            icon: entry.icon,
        };
        let show_registry = registry.clone();
        let show_rows = rows.clone();
        let show_apply = apply.clone();
        let value = entry.value;
        tray = tray.child(
            chip(entry.label.clone(), entry.icon, true)
                .id(entry.id.clone())
                .cursor_pointer()
                .on_drag(drag, |drag, _pos, _window, cx| {
                    cx.new(|_| ChipPreview {
                        label: drag.label.clone(),
                        icon: drag.icon,
                    })
                })
                .child(chip_action(icons::PLUS).on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        let mut rows = show_rows.clone();
                        let target = rows
                            .iter()
                            .position(|row| !show_registry.holds(row, value))
                            .unwrap_or(0);
                        match plus {
                            Plus::InStockPlace => {
                                rows[target] = insert_stock(&show_registry, &rows[target], value);
                            }

                            Plus::Last => rows[target].push(value),
                        }
                        show_apply(this, rows, cx);
                    }),
                )),
        );
    }

    div()
        .id(id)
        .flex()
        .flex_col()
        .gap(tokens::SPACE_XS)
        .child(caption(captions.placed))
        .child(wells)
        .child(caption(captions.tray))
        .child(tray)
}

#[cfg(test)]
mod tests {
    use gpui::SharedString;

    use super::{
        ArrangeEntry, ArrangeSpec, ArrangeVariant, Arrangement, dedup, insert_stock, inserted,
        moved_at, removed_at, removed_row, toggled, toggled_stashed, without,
    };

    fn moved(rows: &[Vec<u8>], from: (usize, usize), to: (usize, usize)) -> Vec<Vec<u8>> {
        moved_at(&Arrangement::Stock(REGISTRY), rows, from, to)
    }
    fn insert(rows: &[Vec<u8>], value: u8, to: (usize, usize)) -> Vec<Vec<u8>> {
        inserted(&Arrangement::Stock(REGISTRY), rows, value, to)
    }
    fn stock(items: &[u8], value: u8) -> Vec<u8> {
        insert_stock(&Arrangement::Stock(REGISTRY), items, value)
    }

    const REGISTRY: &[ArrangeSpec<u8>] = &[
        ArrangeSpec {
            key: "a",
            icon: None,
            value: 0,
            repeats: false,
            variants: &[],
        },
        ArrangeSpec {
            key: "b",
            icon: None,
            value: 1,
            repeats: false,
            variants: &[],
        },
        ArrangeSpec {
            key: "c",
            icon: None,
            value: 2,
            repeats: false,
            variants: &[],
        },
        ArrangeSpec {
            key: "d",
            icon: None,
            value: 3,
            repeats: true,
            variants: &[],
        },
    ];

    const VARIED: &[ArrangeSpec<u8>] = &[
        ArrangeSpec {
            key: "a",
            icon: None,
            value: 0,
            repeats: false,
            variants: &[],
        },
        ArrangeSpec {
            key: "e",
            icon: None,
            value: 4,
            repeats: false,
            variants: &[
                ArrangeVariant {
                    key: "e-plain",
                    value: 4,
                },
                ArrangeVariant {
                    key: "e-badge",
                    value: 5,
                },
            ],
        },
        ArrangeSpec {
            key: "b",
            icon: None,
            value: 1,
            repeats: false,
            variants: &[],
        },
    ];

    #[test]
    fn place_ops_reorder_insert_and_remove() {
        assert_eq!(moved(&[vec![0, 1, 2]], (0, 0), (0, 2)), [vec![1, 0, 2]]);
        assert_eq!(moved(&[vec![0, 1, 2]], (0, 2), (0, 0)), [vec![2, 0, 1]]);
        assert_eq!(moved(&[vec![0, 1, 2]], (0, 0), (0, 3)), [vec![1, 2, 0]]);

        assert_eq!(moved(&[vec![3, 0, 3]], (0, 2), (0, 0)), [vec![3, 3, 0]]);
        assert_eq!(insert(&[vec![0, 3]], 3, (0, 1)), [vec![0, 3, 3]]);
        assert_eq!(removed_at(&[vec![3, 0, 3]], (0, 2)), [vec![3, 0]]);
    }

    #[test]
    fn row_ops_move_across_and_drop_rows() {
        assert_eq!(
            moved(&[vec![0, 1], vec![2]], (0, 1), (1, 0)),
            [vec![0], vec![1, 2]]
        );
        assert_eq!(
            moved(&[vec![0], vec![1, 2]], (1, 0), (0, 1)),
            [vec![0, 1], vec![2]]
        );
        assert_eq!(removed_row(&[vec![0], vec![]], 1), [vec![0]]);
        assert_eq!(removed_row::<u8>(&[vec![0]], 0), [vec![0]]);
    }

    #[test]
    fn row_landings_keep_a_row_unique() {
        assert_eq!(
            moved(&[vec![0, 1], vec![0]], (1, 0), (0, 2)),
            [vec![1, 0], vec![]]
        );
        assert_eq!(
            insert(&[vec![0, 1], vec![0]], 0, (0, 2)),
            [vec![1, 0], vec![0]]
        );
        assert_eq!(insert(&[vec![3, 0]], 3, (0, 2)), [vec![3, 0, 3]]);
    }

    #[test]
    fn stock_insert_restores_catalog_order() {
        assert_eq!(stock(&[0, 1, 3], 2), vec![0, 1, 2, 3]);
        assert_eq!(stock(&[1, 2], 0), vec![0, 1, 2]);
    }

    #[test]
    fn dedup_keeps_first_positions_and_repeats() {
        assert_eq!(dedup(REGISTRY, vec![2, 0, 2, 1, 0]), vec![2, 0, 1]);
        assert_eq!(dedup(REGISTRY, vec![3, 0, 3, 3]), vec![3, 0, 3, 3]);
        assert_eq!(
            without(&Arrangement::Stock(REGISTRY), &[0, 1, 2], 1),
            vec![0, 2]
        );
    }

    #[test]
    fn stashed_toggle_returns_a_rearranged_row() {
        let row = vec![2, 0, 1];
        let mut stash = None;
        let hidden = toggled_stashed(REGISTRY, &row, &mut stash, &[0]);
        assert_eq!(hidden, vec![2, 1]);
        assert_eq!(toggled_stashed(REGISTRY, &hidden, &mut stash, &[0]), row);
        assert_eq!(stock(&hidden, 0), vec![0, 2, 1]);
        assert!(stash.is_none(), "the stash is spent once it's used");
    }

    #[test]
    fn stashed_toggle_moves_a_group() {
        let row = vec![2, 0, 3, 1];
        let mut stash = None;
        let hidden = toggled_stashed(REGISTRY, &row, &mut stash, &[0, 1]);
        assert_eq!(hidden, vec![2, 3]);
        assert_eq!(toggled_stashed(REGISTRY, &hidden, &mut stash, &[0, 1]), row);
    }

    #[test]
    fn an_edit_under_the_stash_falls_back_to_stock() {
        let mut stash = None;
        let hidden = toggled_stashed(REGISTRY, &[2, 0, 1], &mut stash, &[0]);
        assert_eq!(hidden, vec![2, 1]);
        let edited = vec![1, 2];
        assert_eq!(
            toggled_stashed(REGISTRY, &edited, &mut stash, &[0]),
            vec![0, 1, 2],
            "stock rank, not the stale stash"
        );
    }

    #[test]
    fn a_cold_stash_matches_the_plain_toggle() {
        let mut stash = None;
        assert_eq!(
            toggled_stashed(REGISTRY, &[2, 1], &mut stash, &[0]),
            toggled(REGISTRY, &[2, 1], 0)
        );
    }

    #[test]
    fn a_runtime_registry_behaves_like_a_static_one() {
        let built: Vec<ArrangeEntry<u8>> = [(0u8, false), (1, false), (2, false), (3, true)]
            .iter()
            .map(|(value, repeats)| ArrangeEntry {
                id: SharedString::from(format!("b{value}")),
                label: SharedString::from(format!("Button {value}")),
                icon: None,
                value: *value,
                repeats: *repeats,
                variants: Vec::new(),
            })
            .collect();
        let registry = Arrangement::from(built);

        assert_eq!(dedup(registry.clone(), vec![2, 0, 2, 1, 0]), vec![2, 0, 1]);
        assert_eq!(dedup(registry.clone(), vec![3, 0, 3, 3]), vec![3, 0, 3, 3]);
        assert_eq!(
            inserted(&registry, &[vec![0, 1]], 2, (0, 1)),
            [vec![0, 2, 1]]
        );
        assert_eq!(insert_stock(&registry, &[0, 1, 3], 2), vec![0, 1, 2, 3]);
    }

    #[test]
    fn variants_of_one_item_keep_a_row_unique() {
        let registry = Arrangement::Stock(VARIED);

        assert_eq!(inserted(&registry, &[vec![0, 5]], 4, (0, 0)), [vec![4, 0]]);

        assert_eq!(
            moved_at(&registry, &[vec![5, 0], vec![4]], (0, 0), (1, 1)),
            [vec![0], vec![5]]
        );
        assert_eq!(dedup(VARIED, vec![5, 0, 4, 1]), vec![5, 0, 1]);
    }

    #[test]
    fn hiding_takes_any_variant_and_the_stash_brings_it_back() {
        assert_eq!(toggled(VARIED, &[0, 5, 1], 4), vec![0, 1]);
        assert_eq!(toggled(VARIED, &[0, 1], 4), vec![0, 4, 1]);

        let row = vec![1, 5, 0];
        let mut stash = None;
        let hidden = toggled_stashed(VARIED, &row, &mut stash, &[4]);
        assert_eq!(hidden, vec![1, 0]);
        assert_eq!(toggled_stashed(VARIED, &hidden, &mut stash, &[4]), row);

        assert_eq!(
            toggled_stashed(VARIED, &[0, 1], &mut None, &[4]),
            vec![0, 4, 1]
        );
    }
}
