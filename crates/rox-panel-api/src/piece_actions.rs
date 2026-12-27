//! What a press on one piece of a panel runs, and which press: how a panel saves it, the popup
//! that sets it in the arrange editor, and the press on the piece itself.

use std::collections::BTreeMap;
use std::sync::Arc;

use gpui::{
    AnyElement, AnyWindowHandle, App, Context, Div, ElementId, Entity, MouseButton, Pixels,
    SharedString, Stateful, WeakEntity, Window, div, prelude::*, px,
};
use rox_design::{palette, tokens};
use rox_panel_kit::{PickRow, SearchPicker, Tip, choices_shared, search_picker};
use serde::{Deserialize, Serialize};

use crate::openers;

/// Room for a picked command's name.
const FIELDS_W: Pixels = px(220.);

/// The press that runs a piece's action.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PieceClick {
    Single,
    #[default]
    Double,
    Middle,
}

impl PieceClick {
    fn label(self) -> SharedString {
        match self {
            PieceClick::Single => rox_i18n::t!("piece-click"),
            PieceClick::Double => rox_i18n::t!("piece-double-click"),
            PieceClick::Middle => rox_i18n::t!("piece-middle-click"),
        }
    }

    fn tip(self, action: String) -> SharedString {
        match self {
            PieceClick::Single => rox_i18n::t!("piece-click-tip", action = action),
            PieceClick::Double => rox_i18n::t!("piece-double-click-tip", action = action),
            PieceClick::Middle => rox_i18n::t!("piece-middle-click-tip", action = action),
        }
    }
}

/// A piece that can have an action: the name it's saved under, and the presses it has free.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PieceSlot {
    pub name: &'static str,
    clicks: &'static [PieceClick],
}

impl PieceSlot {
    /// A piece that only shows something.
    pub const fn readout(name: &'static str) -> Self {
        PieceSlot {
            name,
            clicks: &[PieceClick::Single, PieceClick::Double, PieceClick::Middle],
        }
    }

    /// A piece that already does something on a click.
    pub const fn button(name: &'static str) -> Self {
        PieceSlot {
            name,
            clicks: &[PieceClick::Middle],
        }
    }

    /// `click` if the piece has it free.
    fn free(self, click: PieceClick) -> PieceClick {
        match self.clicks {
            [only] => *only,
            _ => click,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct PieceAction {
    action: String,
    #[serde(default, skip_serializing_if = "is_default")]
    click: PieceClick,
}

fn is_default(click: &PieceClick) -> bool {
    *click == PieceClick::default()
}

/// The action of each piece that has one, by the name the piece saves under.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PieceActions(BTreeMap<String, PieceAction>);

impl PieceActions {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn has(&self, piece: PieceSlot) -> bool {
        self.0.contains_key(piece.name)
    }

    /// Empty for a piece that runs nothing.
    pub fn action(&self, piece: PieceSlot) -> &str {
        self.0
            .get(piece.name)
            .map(|held| held.action.as_str())
            .unwrap_or_default()
    }

    pub fn click(&self, piece: PieceSlot) -> PieceClick {
        piece.free(
            self.0
                .get(piece.name)
                .map(|held| held.click)
                .unwrap_or_default(),
        )
    }

    /// Keeps the press the piece already had.
    pub fn set_action(&mut self, piece: PieceSlot, action: String) {
        if action.is_empty() {
            self.0.remove(piece.name);
            return;
        }

        let click = self.click(piece);
        self.0
            .insert(piece.name.to_string(), PieceAction { action, click });
    }

    pub fn set_click(&mut self, piece: PieceSlot, click: PieceClick) {
        if let Some(held) = self.0.get_mut(piece.name) {
            held.click = piece.free(click);
        }
    }

    /// Has two pieces trade actions, for ones named after their place.
    pub fn swap(&mut self, a: PieceSlot, b: PieceSlot) {
        let (from_a, from_b) = (self.0.remove(a.name), self.0.remove(b.name));
        self.0.extend(from_a.map(|held| (b.name.to_string(), held)));
        self.0.extend(from_b.map(|held| (a.name.to_string(), held)));
    }

    pub fn press(&self, piece: PieceSlot) -> Option<PiecePress> {
        PiecePress::on(self.action(piece), self.click(piece))
    }
}

/// How an arrange editor reads and sets the actions of its panel's pieces.
pub struct ActionSlots<P, V> {
    /// None for a piece that can't have an action.
    pub slot: fn(V) -> Option<PieceSlot>,
    pub actions: fn(&mut P) -> &mut PieceActions,
    /// The window the panel draws in. The editor draws in a window of its own.
    pub window: fn(&P) -> Option<AnyWindowHandle>,
}

impl<P, V> Clone for ActionSlots<P, V> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<P, V> Copy for ActionSlots<P, V> {}

impl<P: 'static, V: 'static> ActionSlots<P, V> {
    /// The rows that set what `piece` runs, and on which press.
    pub fn fields(self, panel: &Entity<P>, piece: PieceSlot, window: &Window, cx: &mut App) -> Div {
        let (action, own) = panel.update(cx, |panel, _| {
            let action = (self.actions)(panel).action(piece).to_string();
            let own = (self.window)(panel).unwrap_or_else(|| window.window_handle());
            (action, own)
        });

        // Outside the panel's update: the names on offer come from reading every panel in the
        // window, this one included.
        let argument = openers::command_argument(&action, own, cx);

        panel.update(cx, |panel, cx| {
            self.rows(panel, piece, action, argument, cx)
        })
    }

    fn rows(
        self,
        panel: &mut P,
        piece: PieceSlot,
        action: String,
        argument: Option<openers::CommandArgument>,
        cx: &mut Context<P>,
    ) -> Div {
        let click = (self.actions)(panel).click(piece);

        div()
            // A grid, since a column that sizes to its content leaves the pickers narrow.
            .grid()
            .grid_cols(1)
            .min_w(FIELDS_W)
            .gap(tokens::SPACE_XS)
            .child(field_label(match piece.clicks {
                [only] => only.label(),
                _ => rox_i18n::t!("piece-action"),
            }))
            .child(self.command_field(piece, &action, cx))
            .when_some(argument, |fields, argument| {
                fields
                    .child(field_label(argument.label.clone()))
                    .child(self.argument_field(piece, &action, argument, cx))
            })
            .when(piece.clicks.len() > 1 && !action.is_empty(), |fields| {
                let clicks: Vec<_> = piece
                    .clicks
                    .iter()
                    .map(|click| (click.label(), *click))
                    .collect();

                fields
                    .child(field_label(rox_i18n::t!("piece-action-on")))
                    // Outlined like the pickers: in some themes the segments nearly match the card.
                    .child(
                        div().flex().flex_row().child(
                            choices_shared(
                                &clicks,
                                click,
                                move |panel: &mut P, click, cx| {
                                    (self.actions)(panel).set_click(piece, click);
                                    cx.notify();
                                },
                                cx,
                            )
                            .rounded(tokens::RADIUS)
                            .border_1()
                            .border_color(
                                palette::control_edge().unwrap_or_else(palette::border_light),
                            ),
                        ),
                    )
            })
    }

    fn command_field(self, piece: PieceSlot, action: &str, cx: &mut Context<P>) -> SearchPicker {
        let rows = openers::command_rows();
        let command = action.split(':').next();
        let picked = rows
            .iter()
            .find(|row| row.value.as_ref().map(|value| value.as_ref()) == command)
            .or_else(|| rows.first());
        let label = picked.map(|row| row.label.clone()).unwrap_or_default();
        let current = picked.and_then(|row| row.value.clone());

        search_picker(
            "piece-action",
            rows,
            label,
            current.clone(),
            rox_i18n::t!("button-editor-action-search"),
            rox_i18n::t!("button-editor-action-empty"),
            move |panel: &mut P, value, cx| {
                // Picking the same command again keeps its argument.
                if value.as_deref() != current.as_ref().map(|held| held.as_ref()) {
                    (self.actions)(panel).set_action(piece, value.unwrap_or_default());
                    cx.notify();
                }
            },
            cx,
        )
        .full_width()
    }

    fn argument_field(
        self,
        piece: PieceSlot,
        action: &str,
        argument: openers::CommandArgument,
        cx: &mut Context<P>,
    ) -> SearchPicker {
        let (command, arg) = match action.split_once(':') {
            Some((command, arg)) => (command.to_string(), arg.to_string()),
            None => (action.to_string(), String::new()),
        };

        let rows: Vec<_> = argument
            .options
            .into_iter()
            .map(|(value, label)| PickRow {
                label,
                value: (!value.is_empty()).then(|| value.into()),
                terms: Vec::new(),
                icon: None,
            })
            .collect();
        let picked = rows
            .iter()
            .find(|row| row.value.as_ref().map_or("", |value| value.as_ref()) == arg)
            .or_else(|| rows.first());
        let label = picked.map(|row| row.label.clone()).unwrap_or_default();
        let current = picked.and_then(|row| row.value.clone());

        search_picker(
            "piece-action-argument",
            Arc::new(rows),
            label,
            current,
            rox_i18n::t!("query-search"),
            rox_i18n::t!("button-editor-action-empty"),
            move |panel: &mut P, arg, cx| {
                let action = match arg {
                    Some(arg) => format!("{command}:{arg}"),
                    None => command.clone(),
                };
                (self.actions)(panel).set_action(piece, action);
                cx.notify();
            },
            cx,
        )
        .full_width()
    }
}

/// `ActionSlots::fields` for a panel's settings page. The page builds while the panel is being
/// updated, and this waits until it's done.
#[derive(IntoElement)]
pub struct ActionFields<P: 'static, V: 'static> {
    pub slots: ActionSlots<P, V>,
    pub panel: WeakEntity<P>,
    pub piece: PieceSlot,
}

impl<P: 'static, V: 'static> RenderOnce for ActionFields<P, V> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let fields = self
            .panel
            .upgrade()
            .map(|panel| self.slots.fields(&panel, self.piece, window, cx));

        // In a row, so the fields are as wide as they need and not as wide as the page.
        div().flex().flex_row().children(fields)
    }
}

fn field_label(text: SharedString) -> Div {
    div()
        .text_xs()
        .text_color(palette::text_muted())
        .child(text)
}

/// The command a piece runs, the press that runs it, and the tip that says so.
#[derive(Clone)]
pub struct PiecePress {
    pub action: String,
    pub click: PieceClick,
    pub tip: SharedString,
    pub run: fn(&str, &mut Window, &mut App) -> bool,
}

impl PiecePress {
    fn on(action: &str, click: PieceClick) -> Option<Self> {
        let label = openers::command_label(action)?;

        Some(PiecePress {
            action: action.to_string(),
            click,
            tip: click.tip(label.to_string()),
            run: openers::run_command,
        })
    }

    pub fn apply(&self, id: impl Into<ElementId>, piece: Div) -> AnyElement {
        self.listen(Tip::keyed(id, self.tip.clone()).apply(piece))
            .into_any_element()
    }

    /// The press without the tip, for a piece with a tip of its own.
    ///
    /// The panel gets the first left press too, and takes focus or drags the window by it. A
    /// second one stops here, or an anchored panel would zoom the window as well.
    pub fn listen(&self, piece: Stateful<Div>) -> Stateful<Div> {
        let action = self.action.clone();
        let run = self.run;

        match self.click {
            // On the release, so a drag that starts on the piece doesn't run it.
            PieceClick::Single => piece
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, |event, _, cx| {
                    if event.click_count > 1 {
                        cx.stop_propagation();
                    }
                })
                .on_click(move |_, window, cx| {
                    run(&action, window, cx);
                }),

            PieceClick::Double => {
                piece
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                        if event.click_count != 2 {
                            return;
                        }

                        cx.stop_propagation();
                        run(&action, window, cx);
                    })
            }

            PieceClick::Middle => piece.on_mouse_down(MouseButton::Middle, move |_, window, cx| {
                cx.stop_propagation();
                run(&action, window, cx);
            }),
        }
    }
}

/// The tip of a button, with a line for the action it also has.
pub fn tip_with(tip: impl Into<SharedString>, press: Option<&PiecePress>) -> SharedString {
    let tip = tip.into();

    match press {
        Some(press) => format!("{tip}\n{}", press.tip).into(),
        None => tip,
    }
}

#[cfg(test)]
mod tests {
    use super::{PieceActions, PieceClick, PieceSlot};

    const TITLE: PieceSlot = PieceSlot::readout("title");
    const ARTIST: PieceSlot = PieceSlot::readout("artist");
    const HEART: PieceSlot = PieceSlot::button("favourite");

    #[test]
    fn a_piece_with_no_action_isnt_saved() {
        let mut actions = PieceActions::default();
        actions.set_action(TITLE, "jump_to_playing:Songs".into());
        actions.set_action(ARTIST, "toggle_play".into());
        actions.set_action(ARTIST, String::new());
        actions.set_click(ARTIST, PieceClick::Middle);

        let saved = serde_json::to_value(&actions).unwrap();
        assert_eq!(
            saved,
            serde_json::json!({ "title": { "action": "jump_to_playing:Songs" } })
        );
        assert_eq!(actions.action(ARTIST), "");

        let back: PieceActions = serde_json::from_value(saved).unwrap();
        assert_eq!(back.action(TITLE), "jump_to_playing:Songs");
        assert_eq!(back.click(TITLE), PieceClick::Double);
    }

    #[test]
    fn a_picked_press_is_saved_and_outlasts_a_new_action() {
        let mut actions = PieceActions::default();
        actions.set_action(TITLE, "toggle_play".into());
        actions.set_click(TITLE, PieceClick::Single);
        actions.set_action(TITLE, "stop".into());

        let saved = serde_json::to_value(&actions).unwrap();
        assert_eq!(
            saved,
            serde_json::json!({ "title": { "action": "stop", "click": "single" } })
        );
        let back: PieceActions = serde_json::from_value(saved).unwrap();
        assert_eq!(back.click(TITLE), PieceClick::Single);
    }

    #[test]
    fn a_button_only_ever_runs_on_a_middle_click() {
        let mut actions = PieceActions::default();
        actions.set_action(HEART, "toggle_play".into());
        assert_eq!(actions.click(HEART), PieceClick::Middle);
        actions.set_click(HEART, PieceClick::Single);
        assert_eq!(actions.click(HEART), PieceClick::Middle);

        // A file edited by hand can't take the button's own click from it.
        let typed: PieceActions = serde_json::from_value(serde_json::json!({
            "favourite": { "action": "toggle_play", "click": "single" }
        }))
        .unwrap();
        assert_eq!(typed.click(HEART), PieceClick::Middle);
    }
}
