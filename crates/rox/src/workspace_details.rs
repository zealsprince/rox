//! What a workspace says about itself, as fields to type in. The card in Settings and the export
//! dialog edit the same ones.

use gpui::{App, AppContext as _, Context, Div, Entity, Pixels, Window, div, prelude::*, px};
use gpui_component::Sizable as _;
use gpui_component::input::{Input, InputState};
use rox_core::settings::WorkspaceMeta;
use rox_design::{palette, tokens};
use rox_panel_kit::PlaceholderKey as _;

type Field = (
    &'static str,
    &'static str,
    fn(&mut WorkspaceMeta) -> &mut String,
);

const DESCRIPTION_LABEL: &str = "settings-workspace-card-description";

const FIELDS: [Field; 5] = [
    (
        "settings-workspace-card-author",
        "settings-workspace-card-author-placeholder",
        |meta| &mut meta.author,
    ),
    (
        DESCRIPTION_LABEL,
        "settings-workspace-card-description-placeholder",
        |meta| &mut meta.description,
    ),
    (
        "settings-workspace-card-website",
        "settings-workspace-card-website-placeholder",
        |meta| &mut meta.website,
    ),
    (
        "settings-workspace-card-version",
        "settings-workspace-card-version-placeholder",
        |meta| &mut meta.version,
    ),
    (
        "settings-workspace-card-license",
        "settings-workspace-card-license-placeholder",
        |meta| &mut meta.license,
    ),
];

pub(crate) const LABEL_WIDTH: Pixels = px(96.);

pub(crate) struct Fields(Vec<Entity<InputState>>);

impl Fields {
    pub(crate) fn new<P: 'static>(
        meta: &WorkspaceMeta,
        window: &mut Window,
        cx: &mut Context<P>,
    ) -> Fields {
        let mut meta = meta.clone();
        let inputs = FIELDS.map(|(label, placeholder, field)| {
            let value = field(&mut meta).clone();
            cx.new(|cx| {
                let input = InputState::new(window, cx);
                let input = match label == DESCRIPTION_LABEL {
                    true => input.auto_grow(3, 10),
                    false => input,
                };

                input
                    .placeholder_key(placeholder, window, cx)
                    .default_value(value)
            })
        });

        // A text wraps to the width it was last drawn at, so its first frame is one long line.
        cx.on_next_frame(window, |_, window, cx| {
            cx.on_next_frame(window, |_, _, cx| cx.notify());
            cx.notify();
        });

        Fields(inputs.into())
    }

    /// `base` with what's typed.
    pub(crate) fn typed(&self, base: &WorkspaceMeta, cx: &App) -> WorkspaceMeta {
        let mut meta = base.clone();
        for ((_, _, field), input) in FIELDS.iter().zip(&self.0) {
            *field(&mut meta) = input.read(cx).value().trim().to_string();
        }
        meta
    }

    pub(crate) fn rows(&self) -> impl Iterator<Item = Div> + '_ {
        FIELDS
            .iter()
            .zip(&self.0)
            .map(|((label, _, _), input)| field_row(rox_i18n::t!(*label), input))
    }
}

/// The filled-in lines, for a workspace that's only read.
pub(crate) fn lines(meta: &WorkspaceMeta) -> Vec<(gpui::SharedString, String)> {
    let mut meta = meta.clone();
    FIELDS
        .iter()
        .map(|(label, _, field)| (rox_i18n::t!(*label), field(&mut meta).clone()))
        .filter(|(_, value)| !value.trim().is_empty())
        .collect()
}

/// The workspace this one was made from, when it says.
pub(crate) fn source(meta: &WorkspaceMeta) -> Option<gpui::SharedString> {
    let source = meta.forked_from.as_ref()?;
    let name = crate::workspaces::display_title(&source.name);

    Some(match source.author.trim() {
        "" => rox_i18n::t!("settings-workspace-card-forked", name = name),
        author => rox_i18n::t!(
            "settings-workspace-card-forked-by",
            name = name,
            author = author.to_string()
        ),
    })
}

/// The label is as tall as a one-line field and the row aligns to its top, so it sits beside the
/// first line of a field that grows.
pub(crate) fn field_row(label: gpui::SharedString, input: &Entity<InputState>) -> Div {
    div()
        .flex()
        .flex_row()
        .items_start()
        .gap(tokens::SPACE_MD)
        .child(
            div()
                .w(LABEL_WIDTH)
                .h_6()
                .flex_none()
                .flex()
                .items_center()
                .text_sm()
                .text_color(palette::text_muted())
                .child(label),
        )
        .child(div().flex_1().min_w_0().child(Input::new(input).small()))
}
