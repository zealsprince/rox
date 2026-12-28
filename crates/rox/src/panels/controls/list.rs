//! The controls one under another, each a full-width row.

use gpui::{
    AnyElement, Context, Div, MouseButton, Pixels, SharedString, Stateful, div, prelude::*, px, svg,
};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_api::buttons::{self, StateSpec};
use rox_panel_api::panel::{self, GapLength};
use rox_panel_api::position_bound;
use rox_panel_kit::Tip;

use super::{
    ButtonLook, ControlsPanel, CustomButton, Furniture, GLYPH, Placed, case_label, command_label,
    hold_watch, look, needs_position, press, state_spec,
};
use crate::keymap;

const ROW_H: f32 = 28.;

const DIVIDER_H: Pixels = px(1.);

/// What a row says at its right end about how its command stands.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Mark {
    Nothing,
    Switch(bool),
    Tick(bool),
    Reading(SharedString),
}

/// States that say whether a plain action has anything to act on. Their icon tells it already.
const PLAIN: &[&str] = &["player.playback", "player.stop"];

fn switched(case: &str) -> Option<bool> {
    match case {
        "on" | "half" | "muted" | "armed" | "locked" | "shown" | "mini" | "changed" => Some(true),

        "off" | "none" | "unmuted" | "unlocked" | "hidden" | "primary" | "normal" => Some(false),

        _ => None,
    }
}

fn switches(def: &CustomButton, spec: &StateSpec) -> bool {
    let command = keymap::split(&def.action).0;
    command == spec.action
        && command.starts_with("toggle_")
        && spec.cases.iter().all(|case| switched(case.id).is_some())
}

/// The state a row reads: the one its button follows, else its command's own.
pub(super) fn followed(def: &CustomButton) -> Option<&'static StateSpec> {
    let command = keymap::split(&def.action).0;
    if command.is_empty() {
        return None;
    }
    if !def.state.is_empty() {
        return state_spec(&def.state);
    }

    buttons::own_state(command)
        .or_else(|| buttons::STATES.iter().find(|spec| spec.action == command))
}

pub(super) fn mark(def: &CustomButton, case: Option<&str>) -> Mark {
    let (Some(spec), Some(case)) = (followed(def), case) else {
        return Mark::Nothing;
    };

    if PLAIN.contains(&spec.id) {
        Mark::Nothing
    } else if buttons::is_own(spec) {
        Mark::Tick(case == "active")
    } else if switches(def, spec) {
        Mark::Switch(switched(case).unwrap_or_default())
    } else {
        Mark::Reading(case_label(Some(spec), case))
    }
}

/// The button's own text, else its command's name. A switch goes by what it switches, since
/// "Toggle Keep Pitch" beside a switch says it twice.
pub(super) fn label(def: &CustomButton, case: Option<&str>, look: &ButtonLook) -> SharedString {
    let own = case
        .and_then(|id| def.cases.iter().find(|row| row.when == id))
        .or_else(|| def.cases.first())
        .is_some_and(|row| !row.tip.is_empty());
    let missing = def.state == buttons::LAYOUT_STATE && case == Some("missing");
    if own || missing || def.action.is_empty() || def.cases.is_empty() {
        return look.tip.clone();
    }

    match followed(def).filter(|spec| switches(def, spec)) {
        Some(spec) => rox_i18n::t!(spec.label_key),
        None => command_label(&def.action),
    }
}

fn gap(length: GapLength) -> Pixels {
    length.fixed().unwrap_or(tokens::SPACE_MD)
}

fn row_height() -> Pixels {
    palette::scaled_px(ROW_H)
}

fn slider_height() -> Pixels {
    row_height() + tokens::CONTROL_H
}

fn height_of(slot: &Placed<'_>) -> Pixels {
    match slot {
        Placed::Button(_) => row_height(),

        Placed::Slider(_) => slider_height(),

        Placed::Furniture(Furniture::Spacer(length)) => gap(*length),

        Placed::Furniture(Furniture::Divider(_)) => DIVIDER_H + tokens::SPACE_XS * 2.,
    }
}

/// How tall the rows are together. Every row is drawn at the height counted here, so a card that
/// opens this tall shows them all.
pub(super) fn height(placed: &[Placed<'_>]) -> Pixels {
    let rows = placed
        .iter()
        .fold(px(0.), |height, slot| height + height_of(slot));
    let rows = if placed.is_empty() {
        row_height()
    } else {
        rows
    };

    rows + tokens::SPACE_XS * 2.
}

pub(super) fn frame(rows: Vec<AnyElement>) -> Div {
    // Two boxes: a percent height collapses inside overflow_y_scroll.
    div()
        .size_full()
        .bg(palette::bg_root())
        .flex()
        .flex_col()
        .child(
            div()
                .id("controls-list")
                .w_full()
                .max_h_full()
                .overflow_y_scroll()
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .p(tokens::SPACE_XS)
                        .children(rows),
                ),
        )
}

fn line() -> Div {
    div()
        .w_full()
        .h(row_height())
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_SM)
        .px(tokens::SPACE_SM)
        .text_sm()
}

pub(super) fn furniture(piece: Furniture) -> Div {
    let slot = Placed::Furniture(piece);
    let row = div().w_full().flex_none().h(height_of(&slot));

    match piece {
        Furniture::Spacer(_) => row,

        Furniture::Divider(_) => row
            .py(tokens::SPACE_XS)
            .px(tokens::SPACE_SM)
            .child(div().w_full().h(DIVIDER_H).bg(palette::border())),
    }
}

/// The row a list with nothing in it shows, which opens the settings.
pub(super) fn blank(cx: &mut Context<ControlsPanel>) -> AnyElement {
    let look = ButtonLook::placeholder();
    let label = look.tip.clone();
    pressed(
        "custom-button-empty".into(),
        &look,
        label,
        Mark::Nothing,
        false,
        press(None, String::new()),
        cx,
    )
    .into_any_element()
}

pub(super) fn button(
    def: &CustomButton,
    case: Option<&str>,
    unbound: bool,
    cx: &mut Context<ControlsPanel>,
) -> AnyElement {
    let look = look(def, case);
    let label = label(def, case, &look);
    let locked = unbound && needs_position(&def.action);

    pressed(
        format!("custom-button-{}", def.id).into(),
        &look,
        label,
        mark(def, case),
        locked,
        press(Some(def.id), def.action.clone()),
        cx,
    )
    .when(keymap::repeats(&def.action), |d| {
        d.relative()
            .child(hold_watch(def.id, cx.entity().downgrade()))
    })
    .into_any_element()
}

fn pressed(
    id: SharedString,
    look: &ButtonLook,
    label: SharedString,
    mark: Mark,
    locked: bool,
    on_press: impl Fn(&mut ControlsPanel, &mut gpui::Window, &mut Context<ControlsPanel>) + 'static,
    cx: &mut Context<ControlsPanel>,
) -> Stateful<Div> {
    let muted = palette::text_muted();
    let row = line()
        .rounded(tokens::RADIUS)
        .children(rox_panel_kit::ui::control_edge(tokens::RADIUS))
        .child(
            svg()
                .path(look.icon)
                .size(px(GLYPH))
                .flex_none()
                .text_color(if locked { muted } else { look.color }),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(if locked { muted } else { palette::text() })
                .child(label),
        )
        .children(end(mark));

    if locked {
        return Tip::keyed(id, position_bound::reason()).apply(row);
    }

    row.hover(|d| d.bg(palette::bg_control_hover()))
        .cursor_pointer()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, window, cx| on_press(this, window, cx)),
        )
        .id(id)
}

fn end(mark: Mark) -> Option<Div> {
    match mark {
        // An unticked row says nothing, the way a menu's does.
        Mark::Nothing | Mark::Tick(false) => None,

        Mark::Switch(on) => Some(panel::toggle_face(on)),

        Mark::Tick(true) => Some(
            div().flex_none().child(
                svg()
                    .path(icons::CHECK)
                    .size(px(GLYPH))
                    .text_color(palette::accent()),
            ),
        ),

        Mark::Reading(text) => Some(
            div()
                .flex_none()
                .max_w(gpui::relative(0.5))
                .truncate()
                .text_color(palette::text_muted())
                .child(text),
        ),
    }
}

/// A slider's row: its name, value and reset on one line, the track under it.
pub(super) fn slider(
    name: SharedString,
    value: String,
    reset: Option<Stateful<Div>>,
    track: Stateful<Div>,
) -> Div {
    div()
        .w_full()
        .flex_none()
        .h(slider_height())
        .flex()
        .flex_col()
        .child(
            line()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(palette::text())
                        .child(name),
                )
                .children(reset)
                .child(
                    div()
                        .flex_none()
                        .text_color(palette::text_muted())
                        .child(value),
                ),
        )
        .child(div().w_full().px(tokens::SPACE_SM).child(track))
}

pub(super) fn reset(id: &'static str, set: impl Fn(&mut gpui::App) + 'static) -> Stateful<Div> {
    let face = div()
        .flex_none()
        .p(tokens::SPACE_XS)
        .rounded(tokens::RADIUS)
        .hover(|d| d.bg(palette::bg_control()))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, move |_, _, cx| set(cx))
        .child(
            svg()
                .path(icons::RESET)
                .size(px(12.))
                .text_color(palette::text_muted()),
        );

    Tip::keyed(id, rox_i18n::t!("panel-reset")).apply(face)
}
