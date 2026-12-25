use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gpui::{
    Action, AnyElement, AnyWeakEntity, App, Bounds, Context, Div, Element, ElementId, Entity,
    Focusable as _, FontWeight, GlobalElementId, InspectorElementId, LayoutId, MouseButton,
    MouseDownEvent, Pixels, Point, Rgba, SharedString, Stateful, Subscription, WeakEntity, Window,
    canvas, div, prelude::*, px, relative, rems, svg,
};
use gpui_component::button::Button;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{DropdownMenu, PopupMenu, PopupMenuItem};
use gpui_component::tooltip::Tooltip;
use gpui_component::{Disableable, Icon, IconName, Sizable, h_flex};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use serde::{Deserialize, Serialize};

pub mod axis;

pub mod config;

pub mod expr;

pub mod fade;

pub mod frame_rate;

pub mod grade;

pub mod matching;

pub mod plate;

pub mod wall;

mod font_picker;
pub use font_picker::{font_picker, fonts_changed};
mod icon_picker;
pub use icon_picker::{OwnIcon, compact_icon_picker, icon_picker};
mod language_picker;
pub use language_picker::language_picker;
mod search_picker;
pub use search_picker::{PickRow, search_picker};

mod edge_scroll;
pub use edge_scroll::EdgeScroll;

mod gesture;
pub use gesture::*;

mod motif;
pub use motif::motif;

mod nav_width;
pub use nav_width::{nav_width, text_width};

mod one_line;
pub use one_line::one_line;

mod placeholder;
pub use placeholder::{PlaceholderKey, reword_placeholders};

mod tracked_load;
pub use tracked_load::TrackedImage;

pub mod ui;

mod window_buttons;
pub use window_buttons::{
    arm_window_move, bar_control, icon_button, icon_controls, maximize, maximize_icon,
    maximize_tip, titlebar, traffic_lights, zoom_on_second_press,
};

mod window_chrome;
pub use window_chrome::{chrome_missing, resize_grips};

pub struct Tip {
    id: gpui::ElementId,
    text: SharedString,
    action: Option<(Box<dyn Action>, Option<&'static str>)>,
}

impl Tip {
    pub fn keyed(id: impl Into<gpui::ElementId>, text: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            action: None,
        }
    }

    /// `context` is the key context the binding resolves in, not its registration predicate.
    pub fn action(mut self, action: &dyn Action, context: Option<&'static str>) -> Self {
        self.action = Some((action.boxed_clone(), context));
        self
    }

    pub fn apply(self, control: Div) -> Stateful<Div> {
        let Self { id, text, action } = self;
        control.id(id).tooltip(move |window, cx| {
            let mut tip = Tooltip::new(text.clone());
            if let Some((action, context)) = action.as_ref() {
                tip = tip.action(action.as_ref(), *context);
            }
            tip.build(window, cx)
        })
    }
}

impl From<&'static str> for Tip {
    fn from(text: &'static str) -> Self {
        Self::keyed(text, text)
    }
}

pub fn icon_control<V: 'static>(
    icon: &'static str,
    color: Rgba,
    tip: impl Into<Tip>,
    on_click: impl Fn(&mut V, &mut Context<V>) + 'static,
    cx: &mut Context<V>,
) -> Stateful<Div> {
    icon_control_sized(icon, px(16.), color, tip, on_click, cx)
}
pub fn icon_control_sized<V: 'static>(
    icon: &'static str,
    size: Pixels,
    color: Rgba,
    tip: impl Into<Tip>,
    on_click: impl Fn(&mut V, &mut Context<V>) + 'static,
    cx: &mut Context<V>,
) -> Stateful<Div> {
    tip.into().apply(
        div()
            .p(tokens::ICON_PAD)
            .rounded(tokens::RADIUS)
            .hover(|d| d.bg(palette::bg_control()))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| on_click(this, cx)),
            )
            .child(svg().path(icon).size(size).text_color(color)),
    )
}

pub enum PatternNote {
    Preview(SharedString),
    Quiet(SharedString),
    Wrong(SharedString),
}

pub fn pattern_input(
    id: &'static str,
    input: &Entity<InputState>,
    placeholders: &[&str],
    notes: Vec<SharedString>,
    note: Option<PatternNote>,
) -> Div {
    let names = SharedString::from(placeholders.join(" "));

    div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_XS)
        .child(
            h_flex()
                .items_center()
                .gap(tokens::SPACE_XS)
                .child(Input::new(input).small().flex_1())
                .child(placeholder_tip(id, names, notes)),
        )
        .when_some(note, |column, note| {
            let (text, color) = match note {
                PatternNote::Preview(text) => (text, palette::text_bright()),
                PatternNote::Quiet(text) => (text, palette::text_muted()),
                PatternNote::Wrong(text) => (text, palette::tone_warn()),
            };

            column.child(div().text_xs().text_color(color).child(text))
        })
}

fn placeholder_tip(
    id: &'static str,
    names: SharedString,
    notes: Vec<SharedString>,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .p(tokens::ICON_PAD)
        .rounded(tokens::RADIUS)
        .child(
            svg()
                .path(icons::INFO)
                .size(px(14.))
                .text_color(palette::text_faint()),
        )
        .tooltip(move |window, cx| {
            let names = names.clone();
            let notes = notes.clone();

            Tooltip::element(move |_, _| {
                div()
                    .flex()
                    .flex_col()
                    .gap(tokens::SPACE_XS)
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette::text_muted())
                            .child(rox_i18n::t!("tags-guess-placeholders")),
                    )
                    .child(div().text_xs().child(names.clone()))
                    .children(notes.iter().map(|note| {
                        div()
                            .text_xs()
                            .text_color(palette::text_muted())
                            .child(note.clone())
                    }))
            })
            .build(window, cx)
        })
}

/// The tooltip of a button that opens a menu. With the pointer resting on the button, gpui shows
/// the tip again over the menu the press just opened, so after a press the tip waits until the
/// pointer has left the button.
pub fn menu_tip(
    id: impl Into<ElementId>,
    tip: impl Into<SharedString>,
    trigger: impl IntoElement,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let id = id.into();
    let pressed = window.use_keyed_state(id.clone(), cx, |_, _| false);
    let held = *pressed.read(cx);
    let tip: SharedString = tip.into();
    let (press, leave) = (pressed.clone(), pressed);

    div()
        .id(id)
        .capture_any_mouse_down(move |_, _, cx| {
            press.update(cx, |pressed, cx| {
                *pressed = true;
                cx.notify();
            });
        })
        .on_hover(move |hovered, _, cx| {
            if !*hovered {
                leave.update(cx, |pressed, cx| {
                    *pressed = false;
                    cx.notify();
                });
            }
        })
        .when(!held, |d| {
            d.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
        })
        .child(trigger)
}

pub fn title_text(custom: Option<&str>, default: impl Into<SharedString>) -> SharedString {
    match custom {
        Some(name) => SharedString::from(name.to_owned()),
        None => default.into(),
    }
}

pub fn display_name(name: &str) -> String {
    let key = format!("panel-title-{}", name.replace(' ', "-"));
    if let Some(title) = rox_i18n::try_translate(&key) {
        return title.to_string();
    }
    title_case(name)
}

fn title_case(name: &str) -> String {
    name.split(' ')
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}
/// Hand-built submenus never dismiss on click, so a plain `.checked(..)` tick goes stale. Pass
/// `icon` in: a self-drawn one double-indents past the menu's reserved slot.
pub fn check_row<P: 'static>(
    label: impl Into<SharedString>,
    icon: Option<&'static str>,
    is_on: impl Fn(&P) -> bool + 'static,
    toggle: impl Fn(&mut P, &mut Context<P>) + 'static,
    panel: &Entity<P>,
) -> PopupMenuItem {
    let label: SharedString = label.into();
    let read = panel.clone();
    let weak = panel.downgrade();
    let has_icon = icon.is_some();
    let item = PopupMenuItem::element(move |_, cx| {
        let on = is_on(read.read(cx));
        if has_icon {
            h_flex()
                .w_full()
                .gap_3()
                .items_center()
                .justify_between()
                .child(label.clone())
                .when(on, |row| row.child(Icon::new(IconName::Check).xsmall()))
        } else {
            h_flex()
                .gap_x_1()
                .items_center()
                .child(if on {
                    Icon::new(IconName::Check).xsmall().into_any_element()
                } else {
                    Icon::empty().xsmall().into_any_element()
                })
                .child(label.clone())
        }
    });
    let item = match icon {
        Some(icon) => item.icon(Icon::default().path(icon)),
        None => item,
    };
    item.on_click(move |_, _, cx| {
        let Some(this) = weak.upgrade() else { return };
        this.update(cx, |this, cx| {
            toggle(this, cx);
            cx.notify();
        });
    })
}

pub fn follow_panel<P: 'static>(panel: &Entity<P>, cx: &mut Context<PopupMenu>) {
    cx.observe(panel, |_, _, cx| cx.notify()).detach();
}

pub struct WindowTint {
    tint: palette::Tint,
    backdropped: bool,
    child: AnyElement,
}

pub fn window_body(player: gpui::EntityId, body: impl FnOnce() -> AnyElement) -> WindowTint {
    tinted_body(player, false, body)
}

pub fn workspace_body(player: gpui::EntityId, body: impl FnOnce() -> AnyElement) -> WindowTint {
    tinted_body(player, true, body)
}

fn tinted_body(
    player: gpui::EntityId,
    backdropped: bool,
    body: impl FnOnce() -> AnyElement,
) -> WindowTint {
    let tint = palette::window_tint(player);
    let child = palette::backdropped(backdropped, || palette::tinted(tint, body));
    WindowTint {
        tint,
        backdropped,
        child,
    }
}

impl Element for WindowTint {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<gpui::ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let layout_id = palette::backdropped(self.backdropped, || {
            palette::tinted(self.tint, || self.child.request_layout(window, cx))
        });
        (layout_id, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) {
        palette::backdropped(self.backdropped, || {
            palette::tinted(self.tint, || {
                self.child.prepaint(window, cx);
            });
        });
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        palette::backdropped(self.backdropped, || {
            palette::tinted(self.tint, || self.child.paint(window, cx));
        });
    }
}

impl IntoElement for WindowTint {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}
#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    Info,
    Good,
    Warn,
    Bad,
}

impl Tone {
    pub fn color(self) -> Rgba {
        match self {
            Tone::Info => palette::text_muted(),
            Tone::Good => palette::tone_good(),
            Tone::Warn => palette::tone_warn(),
            Tone::Bad => palette::tone_bad(),
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Tone::Info => icons::INFO,
            Tone::Good => icons::CHECK,
            Tone::Warn | Tone::Bad => icons::ALERT,
        }
    }
}

pub fn banner(tone: Tone, headline: impl Into<SharedString>, lines: Vec<SharedString>) -> Div {
    banner_shaped(tone, headline, elements(lines), false)
}

pub fn banner_flow(tone: Tone, headline: impl Into<SharedString>, lines: Vec<SharedString>) -> Div {
    banner_shaped(tone, headline, elements(lines), true)
}

/// A banner whose one line under the headline is `body`, for a line with links in it.
pub fn banner_with(tone: Tone, headline: impl Into<SharedString>, body: impl IntoElement) -> Div {
    banner_shaped(tone, headline, vec![body.into_any_element()], false)
}

fn elements(lines: Vec<SharedString>) -> Vec<AnyElement> {
    lines
        .into_iter()
        .map(IntoElement::into_any_element)
        .collect()
}

fn banner_shaped(
    tone: Tone,
    headline: impl Into<SharedString>,
    lines: Vec<AnyElement>,
    flow: bool,
) -> Div {
    let color = tone.color();

    let head = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_SM)
        // Only when flowing: in a content-sized block a zero minimum reads as min-content.
        .when(flow, |head| head.min_w_0())
        .child(
            Icon::default()
                .path(tone.icon())
                .size_4()
                .text_color(color)
                .flex_none(),
        )
        .child(
            div()
                .min_w_0()
                .text_color(palette::text_bright())
                .child(headline.into()),
        );
    let reason = move |line: AnyElement| {
        div()
            .when(flow, |line| line.min_w_0())
            .text_xs()
            .text_color(palette::text_muted())
            .child(line)
    };
    let shell = div()
        .flex()
        .gap(tokens::SPACE_SM)
        .p(tokens::SPACE_SM)
        .pl(tokens::SPACE_MD)
        .rounded(tokens::RADIUS)
        .bg(palette::alpha(color, 0x1c))
        .border_l(px(2.))
        .border_color(color);
    if flow {
        return shell
            .flex_row()
            .flex_wrap()
            .items_center()
            .child(head)
            .children(lines.into_iter().map(reason));
    }
    let body = div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .min_w_0()
        .pl(px(16.) + tokens::SPACE_SM)
        .children(lines.into_iter().map(reason));
    shell.flex_col().child(head).child(body)
}
/// The line under a setting's label: a step down from it, and held to a width that reads
/// as a paragraph however wide the window is.
fn description_text(description: SharedString) -> Div {
    div()
        .max_w(rems(32.))
        .text_size(rems(0.8125))
        .line_height(relative(1.35))
        .text_color(palette::alpha(palette::text(), 0xbf))
        .child(description)
}

fn row_label(label: SharedString) -> Div {
    div().font_weight(FontWeight::BOLD).child(label)
}

/// A label with its help behind an (i), when it has any.
fn label_line(label: SharedString, help: Option<SharedString>) -> Div {
    let help = help.map(|text| hint(&label, text));
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_SM)
        .min_w_0()
        .child(row_label(label).min_w_0())
        .children(help)
}

/// A row for anything but a switch: the label, the control under it, then any note that
/// has to stay on the page, all on the one left edge.
fn stacked_row(
    label: SharedString,
    help: Option<SharedString>,
    note: Option<SharedString>,
    control: AnyElement,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(label_line(label.clone(), help))
        .child(
            // A row around the control, so it keeps its own width.
            div()
                .id(ElementId::Name(label))
                .flex()
                .flex_row()
                .min_w_0()
                .child(control),
        )
        .when_some(note, |d, note| d.child(description_text(note)))
}

/// A switch with something it governs, drawn under the switch's label.
#[derive(IntoElement)]
pub struct Valued {
    switch: Toggle,
    below: Option<AnyElement>,
}

pub fn valued(switch: Toggle, below: Option<AnyElement>) -> Valued {
    Valued { switch, below }
}

impl RenderOnce for Valued {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .child(self.switch)
            .children(self.below)
    }
}

/// Keeps a control on the page while its switch is off, dimmed and out of reach, so the
/// rows under it don't move.
pub fn locked_unless(on: bool, control: impl IntoElement) -> AnyElement {
    div()
        .relative()
        .child(control)
        .when(!on, |d| {
            d.opacity(0.4).child(div().absolute().inset_0().occlude())
        })
        .into_any_element()
}

pub fn setting_row(
    label: impl Into<SharedString>,
    description: Option<SharedString>,
    control: impl IntoElement + 'static,
) -> Div {
    setting_row_dyn(label, description, control)
}

pub fn setting_row_dyn(
    label: impl Into<SharedString>,
    description: Option<SharedString>,
    control: impl IntoElement + 'static,
) -> Div {
    row(label.into(), description, None, control)
}

/// A row whose text stays on the page: a warning, a lock's reason, or a value, which has
/// to be read before acting.
pub fn setting_row_noted(
    label: impl Into<SharedString>,
    note: Option<SharedString>,
    control: impl IntoElement + 'static,
) -> Div {
    row(label.into(), None, note, control)
}

fn row(
    label: SharedString,
    help: Option<SharedString>,
    note: Option<SharedString>,
    control: impl IntoElement + 'static,
) -> Div {
    match as_switch(control) {
        Ok((switch, below)) => leading_row(label, help, note, switch, below),
        Err(control) => stacked_row(label, help, note, control.into_any_element()),
    }
}

/// The same row as [`setting_row_dyn`]. A control has the row's whole width to itself
/// either way.
pub fn setting_row_wrap(
    label: impl Into<SharedString>,
    description: Option<SharedString>,
    control: impl IntoElement + 'static,
) -> Div {
    setting_row_dyn(label, description, control)
}

pub fn setting_block(
    label: impl Into<SharedString>,
    description: Option<SharedString>,
    trailing: Option<AnyElement>,
    control: impl IntoElement,
) -> Div {
    block(label.into(), description, None, trailing, control)
}

/// [`setting_block`] with its text left on the page.
pub fn setting_block_noted(
    label: impl Into<SharedString>,
    note: Option<SharedString>,
    trailing: Option<AnyElement>,
    control: impl IntoElement,
) -> Div {
    block(label.into(), None, note, trailing, control)
}

fn block(
    label: SharedString,
    help: Option<SharedString>,
    note: Option<SharedString>,
    trailing: Option<AnyElement>,
    control: impl IntoElement,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(tokens::SPACE_MD)
                .child(label_line(label, help))
                .when_some(trailing, |d, trailing| {
                    d.child(div().flex_none().ml_auto().child(trailing))
                }),
        )
        .child(div().child(control))
        .when_some(note, |d, note| d.child(description_text(note)))
}

pub struct ModeSpec<V> {
    pub label: SharedString,
    pub description: SharedString,
    pub value: V,
}

pub fn mode_list<P: 'static, V: PartialEq + Copy + 'static>(
    options: &[ModeSpec<V>],
    current: V,
    available: impl Fn(V) -> bool,
    on_pick: impl Fn(&mut P, V, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Div {
    let mut list = div().flex().flex_col().gap(tokens::SPACE_XS);
    for option in options {
        let value = option.value;
        let picked = value == current;
        let usable = available(value);
        let on_pick = on_pick.clone();
        list = list.child(
            div()
                .flex()
                .flex_col()
                .gap(px(0.))
                // No explicit width: `w_full` against an unresolved parent falls back to auto.
                .min_w_0()
                .p(tokens::SPACE_SM)
                .rounded(tokens::RADIUS)
                .border_1()
                .border_color(if picked {
                    palette::accent()
                } else {
                    palette::border()
                })
                .bg(if picked {
                    palette::alpha(palette::accent(), 0x20)
                } else {
                    palette::bg_control()
                })
                .when(!usable, |d| d.opacity(0.5))
                .when(usable && !picked, |d| {
                    d.hover(|d| d.bg(palette::bg_control_hover()))
                        .cursor_pointer()
                })
                .when(usable, |d| {
                    d.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| on_pick(this, value, cx)),
                    )
                })
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(tokens::SPACE_SM)
                        .child(
                            div()
                                .flex_none()
                                .size(px(10.))
                                .rounded_full()
                                .border_1()
                                .border_color(if picked {
                                    palette::accent()
                                } else {
                                    palette::text_faint()
                                })
                                .when(picked, |d| d.bg(palette::accent())),
                        )
                        .child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .text_color(palette::text())
                                .child(option.label.clone()),
                        ),
                )
                .child(description_text(option.description.clone()).pl(px(10.) + tokens::SPACE_SM)),
        );
    }
    list
}
pub const SLIDER_W: Pixels = px(150.);
pub const READOUT_W: Pixels = px(60.);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SliderWidth {
    Fixed,
    Fill,
}

pub const SLIDER_STEP: f32 = 0.025;

/// What a value row drags: a track, or a dial for an angle.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Face {
    Track(SliderWidth),
    Dial,
}

fn slider_strip(
    scrub: &ScrubState,
    fraction: f32,
    face: Face,
    step: f32,
    host: SliderHost,
) -> SliderStrip {
    SliderStrip {
        scrub: scrub.clone(),
        fraction,
        face,
        step,
        host,
    }
}

// The slider's panel behind a type-erased handle, so the strip and the readout compile once
// instead of once per panel type.
type ApplyFraction<P> = Rc<dyn Fn(&mut P, f32, &mut Context<P>)>;
type SetFraction = Rc<dyn Fn(f32, &mut App)>;

#[derive(Clone)]
struct SliderHost {
    /// Weak: a window keeps its last frame's handlers, and a strong one keeps a closed panel alive.
    entity: AnyWeakEntity,
    apply: SetFraction,
}

impl SliderHost {
    fn new<P: 'static>(entity: WeakEntity<P>, apply: ApplyFraction<P>) -> Self {
        SliderHost {
            entity: entity.clone().into(),
            apply: Rc::new(move |fraction, cx| {
                let _ = entity.update(cx, |this, cx| apply(this, fraction, cx));
            }),
        }
    }

    fn alive(&self) -> bool {
        self.entity.upgrade().is_some()
    }

    fn apply(&self, fraction: f32, cx: &mut App) {
        (self.apply)(fraction, cx);
    }

    fn notify(&self, cx: &mut App) {
        if self.alive() {
            cx.notify(self.entity.entity_id());
        }
    }
}

#[derive(IntoElement)]
struct SliderStrip {
    scrub: ScrubState,
    fraction: f32,
    face: Face,
    step: f32,
    host: SliderHost,
}

impl RenderOnce for SliderStrip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = ui::control_focus(
            ElementId::NamedInteger("slider".into(), self.scrub.id() as u64),
            window,
            cx,
        );
        let focused = focus.is_focused(window);
        let SliderStrip {
            scrub,
            fraction,
            face,
            step,
            host,
        } = self;
        let look = tokens::slider_look();
        let dial = face == Face::Dial;
        div()
            .map(|d| match face {
                Face::Track(SliderWidth::Fixed) => d.w(SLIDER_W).flex_none(),
                Face::Track(SliderWidth::Fill) => d.flex_1(),
                Face::Dial => d.w(tokens::CONTROL_H).flex_none(),
            })
            .h(tokens::CONTROL_H)
            .key_context(ui::CONTROL_CONTEXT)
            .cursor_pointer()
            .track_focus(&focus.tab_index(0).tab_stop(true))
            .on_mouse_down(MouseButton::Left, {
                let scrub = scrub.clone();
                let host = host.clone();
                move |event: &MouseDownEvent, _, cx| {
                    ui::note_pointer_press(cx);
                    scrub.begin();
                    let at = match dial {
                        true => scrub.fraction_around(event.position),
                        false => scrub.fraction(event.position.x),
                    };
                    if let Some(fraction) = at {
                        host.apply(fraction, cx);
                        host.notify(cx);
                    }
                }
            })
            .on_key_down({
                let host = host.clone();
                move |event: &gpui::KeyDownEvent, _, cx| {
                    if event.keystroke.modifiers.modified() {
                        return;
                    }
                    let moved = match event.keystroke.key.as_str() {
                        "left" | "down" => fraction - step,
                        "right" | "up" => fraction + step,
                        "home" => 0.0,
                        "end" => 1.0,
                        _ => return,
                    };
                    host.apply(moved.clamp(0.0, 1.0), cx);
                    host.notify(cx);
                    cx.stop_propagation();
                }
            })
            .child(
                canvas(
                    {
                        let scrub = scrub.clone();
                        move |bounds, _, _| scrub.set_bounds(bounds)
                    },
                    {
                        let scrub = scrub.clone();
                        move |bounds, _, window, _| {
                            let host = host.clone();
                            let apply = move |fraction, cx: &mut App| host.apply(fraction, cx);
                            if dial {
                                paint_dial(fraction, bounds, window);
                                scrub_on_paint_around(&scrub, window, apply);
                            } else {
                                paint_slider(fraction, false, look, bounds, window);
                                scrub_on_paint(&scrub, window, apply);
                            }
                        }
                    },
                )
                .size_full(),
            )
            .children(ui::focus_ring(focused, tokens::RADIUS, cx))
    }
}

#[derive(Clone, Default)]
pub struct ValueEdit {
    inner: Arc<Mutex<ValueEditInner>>,
}

#[derive(Default)]
struct ValueEditInner {
    active: Option<usize>,
    input: Option<Entity<InputState>>,
    events: Option<Subscription>,
    bounds: Option<Bounds<Pixels>>,
}

impl ValueEdit {
    pub fn editing(&self, id: usize) -> Option<Entity<InputState>> {
        let inner = self.inner.lock().unwrap();
        if inner.active == Some(id) {
            inner.input.clone()
        } else {
            None
        }
    }

    fn active_id(&self) -> Option<usize> {
        self.inner.lock().unwrap().active
    }

    fn set_bounds(&self, bounds: Bounds<Pixels>) {
        self.inner.lock().unwrap().bounds = Some(bounds);
    }

    fn contains(&self, position: Point<Pixels>) -> bool {
        self.inner
            .lock()
            .unwrap()
            .bounds
            .is_some_and(|bounds| bounds.contains(&position))
    }

    fn begin(&self, id: usize, input: Entity<InputState>, events: Subscription) {
        let mut inner = self.inner.lock().unwrap();
        inner.active = Some(id);
        inner.input = Some(input);
        inner.events = Some(events);
        inner.bounds = None;
    }

    fn end(&self) {
        let mut inner = self.inner.lock().unwrap();
        inner.active = None;
        inner.input = None;
        inner.events = None;
        inner.bounds = None;
    }
}

#[allow(clippy::too_many_arguments)]
pub fn value_slider_edit<P: 'static>(
    scrub: &ScrubState,
    edit: &ValueEdit,
    fraction: f32,
    readout: String,
    edit_text: String,
    to_fraction: impl Fn(f32) -> f32 + Clone + 'static,
    apply: impl Fn(&mut P, f32, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Div {
    value_slider_edit_over(
        scrub,
        edit,
        fraction,
        readout,
        edit_text,
        1.0,
        to_fraction,
        apply,
        cx,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn value_slider_edit_over<P: 'static>(
    scrub: &ScrubState,
    edit: &ValueEdit,
    fraction: f32,
    readout: String,
    edit_text: String,
    over: f32,
    to_fraction: impl Fn(f32) -> f32 + Clone + 'static,
    apply: impl Fn(&mut P, f32, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Div {
    value_slider_edit_sized(
        scrub,
        edit,
        fraction,
        readout,
        edit_text,
        over,
        SliderWidth::Fixed,
        SLIDER_STEP,
        to_fraction,
        apply,
        cx,
    )
}

/// `value_slider_edit` as a dial, for an angle: `fraction` 0 and 1 are both straight down and
/// a half is straight up. The readout takes a typed value as the slider's does.
#[allow(clippy::too_many_arguments)]
pub fn value_dial_edit<P: 'static>(
    scrub: &ScrubState,
    edit: &ValueEdit,
    fraction: f32,
    readout: String,
    edit_text: String,
    to_fraction: impl Fn(f32) -> f32 + Clone + 'static,
    apply: impl Fn(&mut P, f32, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Div {
    slider_edit_reaching_with(
        scrub,
        edit,
        fraction,
        readout,
        edit_text,
        [0.0, 1.0],
        Face::Dial,
        SLIDER_STEP / 2.0,
        parse_number,
        Rc::new(to_fraction),
        SliderHost::new(cx.entity().downgrade(), Rc::new(apply)),
    )
}

pub type ParseTyped = fn(&str) -> Option<f32>;

pub fn parse_number(text: &str) -> Option<f32> {
    text.trim().replace(',', ".").parse::<f32>().ok()
}

#[allow(clippy::too_many_arguments)]
pub fn value_slider_edit_sized<P: 'static>(
    scrub: &ScrubState,
    edit: &ValueEdit,
    fraction: f32,
    readout: String,
    edit_text: String,
    over: f32,
    width: SliderWidth,
    step: f32,
    to_fraction: impl Fn(f32) -> f32 + Clone + 'static,
    apply: impl Fn(&mut P, f32, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Div {
    value_slider_edit_typed(
        scrub,
        edit,
        fraction,
        readout,
        edit_text,
        over,
        width,
        step,
        parse_number,
        to_fraction,
        apply,
        cx,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn value_slider_edit_between<P: 'static>(
    scrub: &ScrubState,
    edit: &ValueEdit,
    fraction: f32,
    readout: String,
    edit_text: String,
    reach: [f32; 2],
    to_fraction: impl Fn(f32) -> f32 + Clone + 'static,
    apply: impl Fn(&mut P, f32, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Div {
    slider_edit_reaching(
        scrub,
        edit,
        fraction,
        readout,
        edit_text,
        reach,
        SliderWidth::Fixed,
        SLIDER_STEP,
        parse_number,
        to_fraction,
        apply,
        cx,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn value_slider_edit_typed<P: 'static>(
    scrub: &ScrubState,
    edit: &ValueEdit,
    fraction: f32,
    readout: String,
    edit_text: String,
    over: f32,
    width: SliderWidth,
    step: f32,
    parse: ParseTyped,
    to_fraction: impl Fn(f32) -> f32 + Clone + 'static,
    apply: impl Fn(&mut P, f32, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Div {
    slider_edit_reaching(
        scrub,
        edit,
        fraction,
        readout,
        edit_text,
        [0.0, over.max(1.0)],
        width,
        step,
        parse,
        to_fraction,
        apply,
        cx,
    )
}

#[allow(clippy::too_many_arguments)]
fn slider_edit_reaching<P: 'static>(
    scrub: &ScrubState,
    edit: &ValueEdit,
    fraction: f32,
    readout: String,
    edit_text: String,
    reach: [f32; 2],
    width: SliderWidth,
    step: f32,
    parse: ParseTyped,
    to_fraction: impl Fn(f32) -> f32 + Clone + 'static,
    apply: impl Fn(&mut P, f32, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Div {
    slider_edit_reaching_with(
        scrub,
        edit,
        fraction,
        readout,
        edit_text,
        reach,
        Face::Track(width),
        step,
        parse,
        Rc::new(to_fraction),
        SliderHost::new(cx.entity().downgrade(), Rc::new(apply)),
    )
}

// Generic over neither the panel nor the caller's closures, so the row compiles once.
#[allow(clippy::too_many_arguments)]
fn slider_edit_reaching_with(
    scrub: &ScrubState,
    edit: &ValueEdit,
    fraction: f32,
    readout: String,
    edit_text: String,
    reach: [f32; 2],
    face: Face,
    step: f32,
    parse: ParseTyped,
    to_fraction: Rc<dyn Fn(f32) -> f32>,
    host: SliderHost,
) -> Div {
    let row = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_SM)
        .when(face == Face::Track(SliderWidth::Fill), |d| d.w_full())
        .child(slider_strip(scrub, fraction, face, step, host.clone()));
    if let Some(input) = edit.editing(scrub.id()) {
        let id = scrub.id();
        return row.child(
            div()
                .w(READOUT_W)
                // The small input is 2px taller than CONTROL_H; left to size the row it nudges the
                // page.
                .h(tokens::CONTROL_H)
                .flex_none()
                .relative()
                .flex()
                .items_center()
                .child(
                    canvas(
                        {
                            let edit = edit.clone();
                            move |bounds, _, _| edit.set_bounds(bounds)
                        },
                        {
                            let edit = edit.clone();
                            move |_, _, window, _| {
                                let edit = edit.clone();
                                let host = host.clone();
                                window.on_mouse_event(
                                    move |event: &MouseDownEvent, phase, _, cx| {
                                        if !phase.bubble()
                                            || edit.active_id() != Some(id)
                                            || edit.contains(event.position)
                                        {
                                            return;
                                        }
                                        edit.end();
                                        host.notify(cx);
                                    },
                                );
                            }
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
                .child(Input::new(&input).small().w_full()),
        );
    }
    let id = scrub.id();
    row.child(
        div()
            .min_w(READOUT_W)
            .flex_none()
            .whitespace_nowrap()
            .text_right()
            .text_color(palette::text_muted())
            .rounded(tokens::RADIUS)
            .hover(|d| d.bg(palette::bg_control()))
            .cursor_text()
            .on_mouse_down(MouseButton::Left, {
                let edit = edit.clone();
                move |_, window, cx| {
                    if !host.alive() {
                        return;
                    }

                    let input =
                        cx.new(|cx| InputState::new(window, cx).default_value(edit_text.clone()));
                    let events = window.subscribe(&input, cx, {
                        let edit = edit.clone();
                        let to_fraction = to_fraction.clone();
                        let host = host.clone();
                        move |input, event: &InputEvent, _, cx| match event {
                            InputEvent::PressEnter { .. } => {
                                let text = input.read(cx).value().to_string();
                                if let Some(value) = parse(&text) {
                                    let [floor, ceiling] = reach;
                                    host.apply(to_fraction(value).clamp(floor, ceiling), cx);
                                }
                                edit.end();
                                host.notify(cx);
                            }
                            InputEvent::Blur => {
                                edit.end();
                                host.notify(cx);
                            }
                            _ => {}
                        }
                    });
                    window.focus(&input.read(cx).focus_handle(cx));
                    // A focus-tracking ancestor, like a settings window's root, would take it back.
                    window.prevent_default();
                    edit.begin(id, input, events);
                    host.notify(cx);
                }
            })
            .child(readout),
    )
}

pub fn toggle_face(on: bool) -> Div {
    toggle_track(on)
}

/// A row whose whole control is a switch puts it ahead of the label, where the eye
/// finds the two together. Hands the control back when it is anything else.
fn as_switch<E: 'static>(control: E) -> Result<(Toggle, Option<AnyElement>), E> {
    let mut slot = Some(control);
    let any = &mut slot as &mut dyn std::any::Any;
    if let Some(switch) = any.downcast_mut::<Option<Toggle>>() {
        return Ok((switch.take().expect("filled above"), None));
    }
    if let Some(valued) = any.downcast_mut::<Option<Valued>>() {
        let Valued { switch, below } = valued.take().expect("filled above");
        return Ok((switch, below));
    }
    Err(slot.expect("filled above"))
}

/// The switch, then its label, which flips it too.
fn leading_row(
    label: SharedString,
    help: Option<SharedString>,
    note: Option<SharedString>,
    switch: Toggle,
    below: Option<AnyElement>,
) -> Div {
    let help = help.map(|text| hint(&label, text));
    let flip = switch.on_change.clone();
    let name = div()
        .id(ElementId::Name(format!("label:{label}").into()))
        .font_weight(FontWeight::BOLD)
        .child(label.clone())
        .when_some(flip, |d, flip| {
            d.cursor_pointer()
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    ui::note_pointer_press(cx);
                    flip(&ui::Press, window, cx)
                })
        });

    div()
        .flex()
        .flex_row()
        .items_start()
        .gap(tokens::SPACE_SM)
        .child(
            div()
                .id(ElementId::Name(label))
                .flex_none()
                .pt(px(2.))
                .child(switch),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(6.))
                // In a row of its own, so only the words take the click.
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(tokens::SPACE_SM)
                        .child(name)
                        .children(help),
                )
                .when_some(below, |d, below| {
                    d.child(div().flex().flex_row().child(below))
                })
                .when_some(note, |d, note| d.child(description_text(note))),
        )
}

/// The description, kept out of the way behind an (i) until it is asked for.
fn hint(label: &SharedString, text: SharedString) -> Stateful<Div> {
    div()
        .id(ElementId::Name(format!("hint:{label}").into()))
        .flex_none()
        .child(
            svg()
                .path(icons::INFO)
                .size(px(13.))
                .text_color(palette::text_faint()),
        )
        .tooltip(move |window, cx| {
            let text = text.clone();
            Tooltip::element(move |_, _| div().max_w(rems(22.)).text_xs().child(text.clone()))
                .build(window, cx)
        })
}

fn toggle_track(on: bool) -> Div {
    ui::checkbox(on)
}

pub fn toggle<P: 'static>(
    on: bool,
    on_change: impl Fn(&mut P, bool, &mut Context<P>) + 'static,
    cx: &mut Context<P>,
) -> Toggle {
    toggle_boxed(on, Rc::new(on_change), cx)
}

type OnToggle<P> = Rc<dyn Fn(&mut P, bool, &mut Context<P>)>;

fn toggle_boxed<P: 'static>(on: bool, on_change: OnToggle<P>, cx: &mut Context<P>) -> Toggle {
    Toggle {
        on,
        on_change: Some(Rc::new(
            cx.listener(move |this, _, _, cx| on_change(this, !on, cx)),
        )),
    }
}

#[derive(IntoElement)]
pub struct Toggle {
    on: bool,
    /// `None` draws the switch locked.
    on_change: Option<ui::OnPress>,
}

impl RenderOnce for Toggle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Some(on_change) = self.on_change else {
            return toggle_track(self.on).opacity(0.5).into_any_element();
        };
        let focus = ui::control_focus("toggle", window, cx);
        let focused = focus.is_focused(window);
        let base = toggle_track(self.on)
            .key_context(ui::CONTROL_CONTEXT)
            .cursor_pointer()
            .track_focus(&focus.tab_index(0).tab_stop(true));
        ui::pressable(base, on_change)
            .children(ui::focus_ring(focused, tokens::RADIUS, cx))
            .into_any_element()
    }
}

pub fn toggle_locked(on: bool) -> Toggle {
    Toggle {
        on,
        on_change: None,
    }
}

pub const TYPE_AHEAD: Duration = Duration::from_millis(1000);

pub const TYPE_AHEAD_CONTEXT: &str = "TypeAhead";

pub const TYPE_AHEAD_CYCLE_CONTEXT: &str = "TypeAheadCycle";

/// gpui parses a space-separated context as several identifiers.
pub fn type_ahead_context(phrase: &str, at: Option<Instant>) -> Option<&'static str> {
    if phrase.is_empty() {
        None
    } else if type_ahead_live(at) {
        Some("TypeAhead TypeAheadCycle")
    } else {
        Some(TYPE_AHEAD_CYCLE_CONTEXT)
    }
}

/// The workspace binds bare left and right to seek, which would eat the keystroke.
pub const PANEL_NAV_CONTEXT: &str = "PanelNav";

/// One string, because a second `key_context` call drops the first.
pub fn panel_nav_context(phrase: &str, at: Option<Instant>) -> &'static str {
    match type_ahead_context(phrase, at) {
        None => "PanelNav",
        Some(TYPE_AHEAD_CYCLE_CONTEXT) => "PanelNav TypeAheadCycle",
        Some(_) => "PanelNav TypeAhead TypeAheadCycle",
    }
}

pub fn type_ahead_live(at: Option<Instant>) -> bool {
    at.is_some_and(|last| last.elapsed() < TYPE_AHEAD)
}

pub fn type_ahead_grow(buffer: &mut String, at: &mut Option<Instant>, text: String) -> bool {
    let now = Instant::now();
    let grown = at.is_some_and(|last| now.duration_since(last) < TYPE_AHEAD);
    if grown {
        buffer.push_str(&text);
    } else {
        *buffer = text;
    }
    *at = Some(now);
    grown
}

pub fn type_ahead_hit(text: &str, needle: &str) -> bool {
    let mut boundary = true;
    let mut at = 0;
    for c in text.chars() {
        if boundary
            && text
                .get(at..at + needle.len())
                .is_some_and(|head| head.eq_ignore_ascii_case(needle))
        {
            return true;
        }
        boundary = !c.is_alphanumeric();
        at += c.len_utf8();
    }
    false
}

pub fn type_ahead_scan(len: usize, from: Option<usize>, back: bool) -> impl Iterator<Item = usize> {
    let start = match (from, back) {
        _ if len == 0 => 0,
        (Some(ix), false) => (ix + 1) % len,
        (Some(ix), true) => (ix + len - 1) % len,
        (None, false) => 0,
        (None, true) => len - 1,
    };
    (0..len).map(move |i| {
        if back {
            (start + len - i) % len
        } else {
            (start + i) % len
        }
    })
}

pub const LIST_PAGE_ROWS: usize = 25;

pub fn list_nav(
    keystroke: &gpui::Keystroke,
    cursor: Option<usize>,
    len: usize,
    stop: impl Fn(usize) -> bool,
) -> Option<usize> {
    let modifiers = &keystroke.modifiers;
    if len == 0 || modifiers.control || modifiers.alt || modifiers.platform {
        return None;
    }

    let last = len - 1;
    let step = |delta: isize| match cursor {
        Some(ix) => ix.saturating_add_signed(delta).min(last),
        None if delta > 0 => 0,
        None => last,
    };
    let page = LIST_PAGE_ROWS as isize;
    let (raw, forward) = match keystroke.key.as_str() {
        "up" => (step(-1), false),
        "down" => (step(1), true),
        "pageup" => (step(-page), false),
        "pagedown" => (step(page), true),
        "home" => (0, true),
        "end" => (last, false),
        _ => return None,
    };

    let ahead = if forward {
        (raw..len).find(|&ix| stop(ix))
    } else {
        (0..=raw).rev().find(|&ix| stop(ix))
    };
    ahead.or_else(|| {
        if forward {
            (0..raw).rev().find(|&ix| stop(ix))
        } else {
            (raw + 1..len).find(|&ix| stop(ix))
        }
    })
}

pub fn type_ahead_overlay(phrase: &str, at: Option<Instant>) -> Option<Div> {
    if phrase.is_empty() || !type_ahead_live(at) {
        return None;
    }
    Some(
        div()
            .absolute()
            .top(tokens::SPACE_SM)
            .right(tokens::SPACE_SM)
            .px(tokens::SPACE_SM)
            .py(tokens::SPACE_XS)
            .rounded(tokens::RADIUS)
            .bg(palette::bg_menu())
            .border_1()
            .border_color(palette::border())
            .text_sm()
            .text_color(palette::text())
            .child(SharedString::from(phrase.to_string())),
    )
}

/// What a jump rail reads at one mark: text, or a count of stars.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RailLabel {
    Text(SharedString),
    Stars(u8),
}

impl RailLabel {
    /// `group` names the mark the label is in, which the star follows under the pointer:
    /// an icon takes no colour from the text around it.
    fn draw(&self, color: Rgba, group: SharedString) -> AnyElement {
        match self {
            RailLabel::Text(text) => text.clone().into_any_element(),

            RailLabel::Stars(count) => div()
                .flex()
                .flex_row()
                .items_center()
                .child(SharedString::from(count.to_string()))
                .child(
                    svg()
                        .path(icons::STAR_FILLED)
                        .size(px(9.))
                        .text_color(color)
                        .group_hover(group, |star| star.text_color(palette::text())),
                )
                .into_any_element(),
        }
    }
}

/// The marks of a list along its edge, each a place to jump to: `(label, first index)`
/// pairs in the order the list runs. A list with fewer than two has no rail.
pub fn letter_rail<P: 'static>(
    letters: &[(RailLabel, usize)],
    active: usize,
    horizontal: bool,
    compact: bool,
    pick: impl Fn(&mut P, usize, &mut Context<P>) + Copy + 'static,
    cx: &mut Context<P>,
) -> Option<Div> {
    if letters.len() < 2 {
        return None;
    }
    let mut strip = if horizontal {
        div().flex().flex_row().items_center()
    } else {
        div().flex().flex_col().items_center()
    };
    for (i, (letter, first)) in letters.iter().enumerate() {
        let first = *first;
        let color = if i == active {
            palette::accent()
        } else {
            palette::text_muted()
        };

        let group = SharedString::from(format!("letter-rail-{i}"));

        strip = strip.child(
            div()
                .id(("letter-rail", i))
                .group(group.clone())
                .px(px(3.))
                .text_xs()
                .cursor_pointer()
                .text_color(color)
                .hover(|d| d.text_color(palette::text()))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        pick(this, first, cx);
                    }),
                )
                .child(letter.draw(color, group)),
        );
    }
    Some(if compact {
        let scroll = strip.id("letter-rail-scroll");
        if horizontal {
            div()
                .w_full()
                .flex()
                .flex_row()
                .justify_center()
                .child(scroll.overflow_x_scroll().max_w(gpui::relative(1.)))
        } else {
            div()
                .h_full()
                .flex()
                .flex_col()
                .justify_center()
                .child(scroll.overflow_y_scroll().max_h(gpui::relative(1.)))
        }
    } else {
        let strip = strip.flex_wrap().justify_center();
        if horizontal {
            strip.w_full()
        } else {
            strip.h_full()
        }
    })
}

pub fn type_ahead_fade<P: 'static>(cx: &mut Context<P>) {
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(TYPE_AHEAD).await;
        this.update(cx, |_, cx| cx.notify()).ok();
    })
    .detach();
}

#[allow(clippy::too_many_arguments)]
pub fn tracking_rows<'a, P: 'static>(
    rows: ui::Rows<'a>,
    follow: bool,
    follow_desc: SharedString,
    on_follow: impl Fn(&mut P, bool, &mut Context<P>) + 'static,
    resume: bool,
    resume_desc: SharedString,
    on_resume: impl Fn(&mut P, bool, &mut Context<P>) + 'static,
    smooth: bool,
    smooth_desc: SharedString,
    on_smooth: impl Fn(&mut P, bool, &mut Context<P>) + 'static,
    cx: &mut Context<P>,
) -> ui::Rows<'a> {
    rows.row(
        rox_i18n::t!("tracking-follow"),
        Some(follow_desc),
        toggle(follow, on_follow, cx),
    )
    .row(
        rox_i18n::t!("tracking-resume"),
        Some(resume_desc),
        toggle(resume, on_resume, cx),
    )
    .when(follow || resume, |rows| {
        rows.row(
            rox_i18n::t!("tracking-smooth"),
            Some(smooth_desc),
            toggle(smooth, on_smooth, cx),
        )
    })
}

pub fn picker<P, K, A>(
    id: &'static str,
    current: K,
    options: Vec<(K, SharedString)>,
    disabled: bool,
    apply: A,
    cx: &mut Context<P>,
) -> impl IntoElement + use<P, K, A>
where
    P: 'static,
    K: PartialEq + Clone + 'static,
    A: Fn(&mut P, K, &mut Context<P>) + Clone + 'static,
{
    let picked = options
        .iter()
        .find(|(key, _)| *key == current)
        .or_else(|| options.first());
    let label = picked.map(|(_, label)| label.clone()).unwrap_or_default();
    let current = picked.map(|(key, _)| key.clone());
    let weak = cx.entity().downgrade();
    // gpui-component only scrolls menus built with `with_menu_items`, past upstream's threshold.
    let scrollable = options.len() > 20;
    Button::new(id)
        .label(label)
        .small()
        .outline()
        .disabled(disabled)
        .dropdown_menu(move |mut menu, _, _| {
            menu = menu.scrollable(scrollable);
            for (key, label) in options.iter() {
                let checked = current.as_ref() == Some(key);
                let key = key.clone();
                let pick = weak.clone();
                let apply = apply.clone();
                menu = menu.item(PopupMenuItem::new(label.clone()).checked(checked).on_click(
                    move |_, _, cx| {
                        let key = key.clone();
                        let apply = apply.clone();
                        if let Some(this) = pick.upgrade() {
                            this.update(cx, |this, cx| apply(this, key, cx));
                        }
                    },
                ));
            }
            menu
        })
}

fn segments<P: 'static, L: Clone, V: PartialEq + Copy + 'static>(
    options: &[(L, V)],
    picked: impl Fn(V) -> bool,
    available: impl Fn(V) -> bool,
    render: impl Fn(L, bool) -> AnyElement,
    on_pick: impl Fn(&mut P, V, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Div {
    segments_ending(options, picked, available, render, on_pick, cx)
}

#[allow(clippy::too_many_arguments)]
fn segments_ending<P: 'static, L: Clone, V: PartialEq + Copy + 'static>(
    options: &[(L, V)],
    picked: impl Fn(V) -> bool,
    available: impl Fn(V) -> bool,
    render: impl Fn(L, bool) -> AnyElement,
    on_pick: impl Fn(&mut P, V, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Div {
    let faces = options
        .iter()
        .map(|(key, value)| {
            let picked = picked(*value);
            SegmentFace {
                picked,
                available: available(*value),
                face: render(key.clone(), picked),
            }
        })
        .collect();

    // The pick goes out by index so the row and its handlers compile once, not once per caller.
    let values: Vec<V> = options.iter().map(|(_, value)| *value).collect();
    let pick: PickIndex<P> = Rc::new(move |this, i, cx| on_pick(this, values[i], cx));
    segment_row(faces, pick_on(cx.entity().downgrade(), pick))
}

type PickIndex<P> = Rc<dyn Fn(&mut P, usize, &mut Context<P>)>;
type PickAt = Rc<dyn Fn(usize, &mut App)>;

fn pick_on<P: 'static>(entity: WeakEntity<P>, pick: PickIndex<P>) -> PickAt {
    Rc::new(move |i, cx| {
        let _ = entity.update(cx, |this, cx| pick(this, i, cx));
    })
}

struct SegmentFace {
    picked: bool,
    available: bool,
    face: AnyElement,
}

fn segment_row(faces: Vec<SegmentFace>, pick: PickAt) -> Div {
    let mut group = div()
        .flex()
        .flex_row()
        .flex_none()
        .items_center()
        .gap(px(2.))
        .p(px(2.))
        .rounded(tokens::RADIUS)
        .border_1()
        .border_color(palette::alpha(palette::text_faint(), 0x80))
        .bg(palette::bg_control());
    for (i, face) in faces.into_iter().enumerate() {
        let SegmentFace {
            picked,
            available,
            face,
        } = face;
        let pick = pick.clone();
        group = group.child(
            div()
                .px(tokens::SPACE_SM)
                .py(tokens::SPACE_XS)
                .rounded(px(4.))
                .when(picked, |d| d.bg(palette::accent()))
                .when(!available, |d| d.opacity(0.5))
                .when(available, |d| {
                    d.when(!picked, |d| d.hover(|d| d.bg(palette::bg_control_hover())))
                        .cursor_pointer()
                        .on_mouse_down(MouseButton::Left, move |_, _, cx| pick(i, cx))
                })
                .child(face),
        );
    }
    group
}

pub fn choices<P: 'static, V: PartialEq + Copy + 'static>(
    options: &'static [(&'static str, V)],
    current: V,
    on_pick: impl Fn(&mut P, V, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Div {
    let owned: Vec<(SharedString, V)> = options
        .iter()
        .map(|(label, value)| (SharedString::from(*label), *value))
        .collect();
    choices_gated(&owned, current, |_| true, on_pick, cx)
}

pub fn choices_shared<P: 'static, V: PartialEq + Copy + 'static>(
    options: &[(SharedString, V)],
    current: V,
    on_pick: impl Fn(&mut P, V, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Div {
    segments(
        options,
        move |value| value == current,
        |_| true,
        segment_label,
        on_pick,
        cx,
    )
}

/// `choices_shared` with one more segment on its end, a control of the caller's drawn by
/// `ui::segment_select`, so the two read as one group.
pub fn choices_shared_then<P: 'static, V: PartialEq + Copy + 'static>(
    options: &[(SharedString, V)],
    current: V,
    on_pick: impl Fn(&mut P, V, &mut Context<P>) + Clone + 'static,
    last: impl IntoElement,
    cx: &mut Context<P>,
) -> Div {
    segments_ending(
        options,
        move |value| value == current,
        |_| true,
        segment_label,
        on_pick,
        cx,
    )
    .child(last)
}

fn segment_label(label: SharedString, picked: bool) -> AnyElement {
    div()
        .text_color(if picked {
            palette::text_on_accent()
        } else {
            palette::text()
        })
        .child(label)
        .into_any_element()
}

pub fn choices_icons<P: 'static, V: PartialEq + Copy + 'static>(
    options: &[(&'static str, V)],
    current: V,
    on_pick: impl Fn(&mut P, V, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Div {
    segments(
        options,
        move |value| value == current,
        |_| true,
        |icon, picked| {
            Icon::default()
                .path(icon)
                .xsmall()
                .text_color(if picked {
                    palette::text_on_accent()
                } else {
                    palette::text()
                })
                .into_any_element()
        },
        on_pick,
        cx,
    )
}

pub fn choices_gated<P: 'static, V: PartialEq + Copy + 'static>(
    options: &[(SharedString, V)],
    current: V,
    available: impl Fn(V) -> bool,
    on_pick: impl Fn(&mut P, V, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Div {
    segments(
        options,
        move |value| value == current,
        available,
        |label, picked| {
            div()
                .text_color(if picked {
                    palette::text_on_accent()
                } else {
                    palette::text()
                })
                .child(label)
                .into_any_element()
        },
        on_pick,
        cx,
    )
}

pub fn icon_choices<P: 'static, V: PartialEq + Copy + 'static>(
    options: &'static [(&'static str, V)],
    current: V,
    on_pick: impl Fn(&mut P, V, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Div {
    segments(
        options,
        move |value| value == current,
        |_| true,
        icon_segment,
        on_pick,
        cx,
    )
}

pub fn icon_toggles<P: 'static, V: PartialEq + Copy + 'static>(
    options: &'static [(&'static str, V)],
    active: impl Fn(V) -> bool,
    on_toggle: impl Fn(&mut P, V, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Div {
    segments(options, active, |_| true, icon_segment, on_toggle, cx)
}

fn icon_segment(icon: &'static str, picked: bool) -> AnyElement {
    svg()
        .path(icon)
        .size_4()
        .text_color(if picked {
            palette::text_on_accent()
        } else {
            palette::text()
        })
        .into_any_element()
}
#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

pub fn justify(d: Div, align: Align) -> Div {
    match align {
        Align::Left => d.justify_start(),
        Align::Center => d.justify_center(),
        Align::Right => d.justify_end(),
    }
}

pub fn items(d: Div, align: Align) -> Div {
    match align {
        Align::Left => d.items_start(),
        Align::Center => d.items_center(),
        Align::Right => d.items_end(),
    }
}

pub fn align_rows<'a, P: 'static>(
    rows: ui::Rows<'a>,
    current: Align,
    on_pick: impl Fn(&mut P, Align, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> ui::Rows<'a> {
    rows.keyed(
        "align-row",
        &["left", "center", "right", "justify"],
        align_choices(current, on_pick, cx),
    )
}

fn align_choices<P: 'static>(
    current: Align,
    on_pick: impl Fn(&mut P, Align, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Div {
    icon_choices(
        &[
            (icons::ALIGN_LEFT, Align::Left),
            (icons::ALIGN_CENTER, Align::Center),
            (icons::ALIGN_RIGHT, Align::Right),
        ],
        current,
        on_pick,
        cx,
    )
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VAlign {
    Top,
    #[default]
    Middle,
    Bottom,
}

pub fn justify_v(d: Div, align: VAlign) -> Div {
    match align {
        VAlign::Top => d.justify_start(),
        VAlign::Middle => d.justify_center(),
        VAlign::Bottom => d.justify_end(),
    }
}

pub fn valign_rows<'a, P: 'static>(
    rows: ui::Rows<'a>,
    current: VAlign,
    on_pick: impl Fn(&mut P, VAlign, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> ui::Rows<'a> {
    rows.keyed(
        "valign-row",
        &["top", "middle", "bottom", "vertical"],
        valign_choices(current, on_pick, cx),
    )
}

fn valign_choices<P: 'static>(
    current: VAlign,
    on_pick: impl Fn(&mut P, VAlign, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Div {
    choices_shared(
        &[
            (rox_i18n::t!("valign-top"), VAlign::Top),
            (rox_i18n::t!("valign-middle"), VAlign::Middle),
            (rox_i18n::t!("valign-bottom"), VAlign::Bottom),
        ],
        current,
        on_pick,
        cx,
    )
}

#[cfg(test)]
mod tests {
    use super::{LIST_PAGE_ROWS, list_nav, type_ahead_hit, type_ahead_scan};

    fn nav(
        keys: &str,
        cursor: Option<usize>,
        len: usize,
        stop: impl Fn(usize) -> bool,
    ) -> Option<usize> {
        list_nav(&gpui::Keystroke::parse(keys).unwrap(), cursor, len, stop)
    }

    #[test]
    fn list_nav_steps_and_clamps() {
        let all = |_| true;
        assert_eq!(nav("down", Some(2), 5, all), Some(3));
        assert_eq!(nav("up", Some(2), 5, all), Some(1));
        assert_eq!(nav("up", Some(0), 5, all), Some(0));
        assert_eq!(nav("down", Some(4), 5, all), Some(4));
        assert_eq!(nav("home", Some(3), 5, all), Some(0));
        assert_eq!(nav("end", Some(1), 5, all), Some(4));
        assert_eq!(
            nav("pagedown", Some(0), LIST_PAGE_ROWS * 2, all),
            Some(LIST_PAGE_ROWS)
        );
        assert_eq!(nav("pageup", Some(3), 50, all), Some(0));
    }

    #[test]
    fn list_nav_without_a_cursor_starts_at_the_edges() {
        assert_eq!(nav("down", None, 5, |_| true), Some(0));
        assert_eq!(nav("up", None, 5, |_| true), Some(4));
    }

    #[test]
    fn list_nav_skips_rows_that_cannot_hold_the_cursor() {
        let track = |ix| ix != 0 && ix != 3;
        assert_eq!(nav("down", Some(2), 6, track), Some(4));
        assert_eq!(nav("up", Some(4), 6, track), Some(2));
        assert_eq!(nav("up", Some(1), 6, track), Some(1));
        assert_eq!(nav("home", Some(5), 6, track), Some(1));
        assert_eq!(nav("end", None, 4, track), Some(2));
    }

    #[test]
    fn list_nav_leaves_other_keys_and_chords_alone() {
        assert_eq!(nav("left", Some(1), 5, |_| true), None);
        assert_eq!(nav("ctrl-down", Some(1), 5, |_| true), None);
        assert_eq!(nav("alt-up", Some(1), 5, |_| true), None);
        assert_eq!(nav("down", None, 0, |_| true), None);
        assert_eq!(nav("down", Some(1), 3, |_| false), None);
        assert_eq!(nav("shift-down", Some(1), 5, |_| true), Some(2));
    }

    #[test]
    fn scan_steps_past_the_cursor_and_wraps() {
        let forward: Vec<_> = type_ahead_scan(4, Some(1), false).collect();
        assert_eq!(forward, [2, 3, 0, 1]);
        let back: Vec<_> = type_ahead_scan(4, Some(1), true).collect();
        assert_eq!(back, [0, 3, 2, 1]);
    }

    #[test]
    fn scan_without_a_cursor_starts_at_the_edges() {
        let forward: Vec<_> = type_ahead_scan(3, None, false).collect();
        assert_eq!(forward, [0, 1, 2]);
        let back: Vec<_> = type_ahead_scan(3, None, true).collect();
        assert_eq!(back, [2, 1, 0]);
        assert_eq!(type_ahead_scan(0, None, true).count(), 0);
    }

    #[test]
    fn word_starts_match() {
        assert!(type_ahead_hit("Beat It", "beat"));
        assert!(type_ahead_hit("The Beatles", "beat"));
        assert!(type_ahead_hit("The Beatles", "the bea"));
        assert!(type_ahead_hit("Daft Punk", "punk"));
        assert!(type_ahead_hit("AC/DC", "dc"));
    }

    #[test]
    fn mid_word_does_not() {
        assert!(!type_ahead_hit("The Beatles", "eat"));
        assert!(!type_ahead_hit("Weekend", "end"));
        assert!(!type_ahead_hit("Daft Punk", "aft"));
    }
}

#[cfg(test)]
mod slider_tests {
    use std::rc::Rc;

    use gpui::{AppContext as _, TestAppContext};

    use super::{ScrubState, SliderHost, ValueEdit, value_slider_edit};

    struct Panel {
        applied: f32,
    }

    // A window keeps its last frame's elements and handlers until it draws again, so a slider row
    // still held after its panel closed must not be what keeps the panel alive.
    #[gpui::test]
    fn a_slider_row_does_not_keep_its_panel_alive(cx: &mut TestAppContext) {
        let panel = cx.new(|_| Panel { applied: 0.0 });
        let weak = panel.downgrade();
        let scrub = ScrubState::default();
        let edit = ValueEdit::default();

        let host = panel.update(cx, |_, cx| {
            let apply = |this: &mut Panel, fraction, _: &mut gpui::Context<Panel>| {
                this.applied = fraction;
            };
            SliderHost::new(cx.entity().downgrade(), Rc::new(apply))
        });
        cx.update(|cx| host.apply(0.5, cx));
        assert_eq!(panel.read_with(cx, |panel, _| panel.applied), 0.5);

        let row = panel.update(cx, |_, cx| {
            value_slider_edit(
                &scrub,
                &edit,
                0.25,
                "25".into(),
                "25".into(),
                |value| value / 100.0,
                |this: &mut Panel, fraction, cx| {
                    this.applied = fraction;
                    cx.notify();
                },
                cx,
            )
        });

        drop(panel);
        cx.run_until_parked();

        assert!(weak.upgrade().is_none());
        assert!(!host.alive());
        cx.update(|cx| {
            host.apply(1.0, cx);
            host.notify(cx);
        });
        drop(row);
    }
}

#[cfg(test)]
mod toggle_tests {
    use gpui::{AppContext as _, TestAppContext};

    use super::toggle;

    struct Panel {
        on: bool,
    }

    // Same reason as the slider row: a window's last frame can outlive the panel it drew.
    #[gpui::test]
    fn a_toggle_does_not_keep_its_panel_alive(cx: &mut TestAppContext) {
        let panel = cx.new(|_| Panel { on: false });
        let weak = panel.downgrade();

        let row = panel.update(cx, |_, cx| {
            toggle(false, |this: &mut Panel, on, _| this.on = on, cx)
        });
        assert!(!panel.read_with(cx, |panel, _| panel.on));

        drop(panel);
        cx.run_until_parked();

        assert!(weak.upgrade().is_none());
        drop(row);
    }
}
