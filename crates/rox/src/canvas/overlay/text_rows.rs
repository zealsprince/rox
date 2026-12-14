use gpui::{AnyElement, Context, SharedString, Window, div, prelude::*};
use gpui_component::input::{InputEvent, InputState};
use rox_canvas::{Align, CanvasItem, CanvasState, Content};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_api::panel::{self, setting_block, setting_row};
use rox_panel_kit::ui as settings_ui;

use super::{PatternField, number};
use crate::canvas::text;
use crate::panels::canvas::CanvasPanel;

pub(crate) fn text_roles(color: &str) -> Vec<(String, SharedString)> {
    let mut roles: Vec<(String, SharedString)> = Vec::new();
    if !color.is_empty() && !palette::ROLES.iter().any(|role| role.name == color) {
        roles.push((color.to_string(), SharedString::from(color.to_string())));
    }
    roles.extend(
        palette::ROLES
            .iter()
            .map(|role| (role.name.to_string(), settings_ui::role_label(role.name))),
    );

    roles
}

pub(super) fn sync_pattern(
    panel: &mut CanvasPanel,
    window: &mut Window,
    cx: &mut Context<CanvasPanel>,
) {
    let selected = panel
        .selected
        .primary()
        .and_then(|id| panel.config.canvas.find(id))
        .and_then(|item| match &item.content {
            Content::Text { text, .. } => Some((item.id.clone(), text.clone())),
            _ => None,
        });
    let Some((id, held)) = selected else {
        panel.inspector.pattern = None;
        return;
    };

    if let Some(field) = &mut panel.inspector.pattern
        && field.id == id
    {
        if field.held != held {
            field.held = held.clone();
            field
                .input
                .update(cx, |input, cx| input.set_value(held, window, cx));
        }
        return;
    }

    let input = cx.new(|cx| InputState::new(window, cx).default_value(held.clone()));
    let target = id.clone();
    let events = cx.subscribe_in(
        &input,
        window,
        move |this: &mut CanvasPanel, input, event: &InputEvent, window, cx| {
            if !matches!(event, InputEvent::Change) {
                return;
            }

            let typed = input.read(cx).value().to_string();
            if let Some(field) = &mut this.inspector.pattern
                && field.id == target
            {
                field.held = typed.clone();
            }

            let same = this.config.canvas.find(&target).is_some_and(
                |item| matches!(&item.content, Content::Text { text, .. } if *text == typed),
            );
            if same {
                return;
            }

            let target = target.clone();
            this.change_keyed(
                Some("text.pattern"),
                move |canvas| {
                    if let Some(CanvasItem {
                        content: Content::Text { text, .. },
                        ..
                    }) = canvas.find_mut(&target)
                    {
                        *text = typed;
                    }
                },
                window,
                cx,
            );
        },
    );

    panel.inspector.pattern = Some(PatternField {
        id,
        input,
        held,
        _events: events,
    });
}

pub(super) fn text_rows(
    panel: &CanvasPanel,
    id: &str,
    font: Option<String>,
    size: f32,
    color: &str,
    align: Align,
    cx: &mut Context<CanvasPanel>,
) -> AnyElement {
    fn edit_text(
        id: &str,
        f: impl Fn(&mut Option<String>, &mut f32, &mut String, &mut Align) + 'static,
    ) -> impl FnOnce(&mut CanvasState) + 'static {
        let id = id.to_string();
        move |canvas| {
            if let Some(CanvasItem {
                content:
                    Content::Text {
                        font,
                        size,
                        color,
                        align,
                        ..
                    },
                ..
            }) = canvas.find_mut(&id)
            {
                f(font, size, color, align);
            }
        }
    }

    let note = panel
        .text_error(id)
        .map(|error| panel::PatternNote::Wrong(error.into()));
    let pattern = panel.inspector.pattern.as_ref().map(|field| {
        div()
            .key_context("SearchInput")
            .child(panel::pattern_input(
                "canvas-text-pattern",
                &field.input,
                text::PLACEHOLDERS,
                Vec::new(),
                note,
            ))
            .into_any_element()
    });

    let font_id = id.to_string();
    let font_row = panel::font_picker(
        "canvas-text-font",
        font,
        rox_i18n::t!("picker-font-default"),
        move |this: &mut CanvasPanel, family: Option<String>, cx| {
            this.change_later(
                "text.font",
                edit_text(&font_id, move |font, _, _, _| *font = family.clone()),
                cx,
            )
        },
        cx,
    );

    let size_id = id.to_string();
    let size_field = number(
        panel,
        &format!("text.size:{id}"),
        size,
        false,
        move |canvas, v| edit_text(&size_id, move |_, size, _, _| *size = v.max(1.))(canvas),
        cx,
    );

    let color_id = id.to_string();
    let color_row = panel::picker(
        "canvas-text-color",
        color.to_string(),
        text_roles(color),
        false,
        move |this: &mut CanvasPanel, role: String, cx| {
            this.change_later(
                "text.color",
                edit_text(&color_id, move |_, _, color, _| *color = role.clone()),
                cx,
            )
        },
        cx,
    );

    let align_id = id.to_string();
    let align_row = panel::icon_choices(
        &[
            (icons::ALIGN_LEFT, Align::Left),
            (icons::ALIGN_CENTER, Align::Center),
            (icons::ALIGN_RIGHT, Align::Right),
        ],
        align,
        move |this: &mut CanvasPanel, picked: Align, cx| {
            this.change_later(
                "text.align",
                edit_text(&align_id, move |_, _, _, align| *align = picked),
                cx,
            )
        },
        cx,
    );

    div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .children(
            pattern.map(|pattern| setting_block(rox_i18n::t!("canvas-text"), None, None, pattern)),
        )
        .child(setting_row(
            rox_i18n::t!("canvas-text-font"),
            None,
            font_row,
        ))
        .child(setting_row(
            rox_i18n::t!("canvas-text-size"),
            None,
            size_field,
        ))
        .child(setting_row(
            rox_i18n::t!("canvas-text-color"),
            None,
            color_row,
        ))
        .child(setting_row(rox_i18n::t!("align-row"), None, align_row))
        .into_any_element()
}
