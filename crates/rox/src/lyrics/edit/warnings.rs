use gpui::{Context, Div, Entity, SharedString, div, prelude::*, px, svg};
use gpui_component::highlighter::{Diagnostic, DiagnosticSeverity};
use gpui_component::input::{InputState, Position};

use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_library::lyrics::{Sheet, Warning};
use rox_panel_kit::ui as settings_ui;

use super::LyricsEdit;

/// The warnings worth showing, each on its 0-based row. A sheet with no times yet is plain
/// lyrics, where every row is untimed and a translation or a background vocal has no line to
/// hang on, so none of them counts as a problem there.
pub(super) fn shown(sheet: &Sheet) -> Vec<(usize, Warning)> {
    sheet
        .warnings
        .iter()
        .filter(|(_, warning)| {
            sheet.synced
                || !matches!(
                    warning,
                    Warning::UnrecognizedLine
                        | Warning::OrphanTranslation
                        | Warning::OrphanBackground
                )
        })
        .map(|(row, warning)| (row.saturating_sub(1), *warning))
        .collect()
}

pub(super) fn message(warning: Warning) -> SharedString {
    match warning {
        Warning::MalformedOffset => rox_i18n::t!("lyrics-edit-warning-offset"),
        Warning::OrphanTranslation => rox_i18n::t!("lyrics-edit-warning-orphan-translation"),
        Warning::OrphanBackground => rox_i18n::t!("lyrics-edit-warning-orphan-background"),
        Warning::MalformedTranslation => rox_i18n::t!("lyrics-edit-warning-translation"),
        Warning::TranslationVoice => rox_i18n::t!("lyrics-edit-warning-translation-voice"),
        Warning::MalformedTimestamp => rox_i18n::t!("lyrics-edit-warning-time"),
        Warning::MalformedWordTimestamp => rox_i18n::t!("lyrics-edit-warning-word-time"),
        Warning::MalformedFurigana => rox_i18n::t!("lyrics-edit-warning-reading"),
        Warning::EmptyVoice => rox_i18n::t!("lyrics-edit-warning-empty-voice"),
        Warning::UnrecognizedLine => rox_i18n::t!("lyrics-edit-warning-untimed"),
    }
}

/// Underlines each warned row in the input, with the warning on hover.
pub(super) fn underline(
    input: &Entity<InputState>,
    text: &str,
    warnings: &[(usize, Warning)],
    cx: &mut Context<LyricsEdit>,
) {
    let rows: Vec<&str> = text.split('\n').collect();
    input.update(cx, |state, cx| {
        let rope = state.text().clone();
        let Some(set) = state.diagnostics_mut() else {
            return;
        };

        set.reset(&rope);
        for (row, warning) in warnings {
            let Some(line) = rows.get(*row) else {
                continue;
            };
            let end = line.trim_end().chars().count() as u32;
            let row = *row as u32;
            set.push(
                Diagnostic::new(
                    Position::new(row, 0)..Position::new(row, end),
                    message(*warning),
                )
                .with_severity(DiagnosticSeverity::Warning),
            );
        }
        cx.notify();
    });
}

impl LyricsEdit {
    /// One warning under the sheet: the first at or after the cursor, with a step to the
    /// next. The underlines carry the rest.
    pub(super) fn warning_strip(&self, cx: &mut Context<Self>) -> Option<Div> {
        let warnings = &self.read.warnings;
        if warnings.is_empty() {
            return self.unsynced_note();
        }

        let at = warnings
            .iter()
            .position(|(row, _)| *row >= self.cursor_row)
            .unwrap_or(0);
        let (row, warning) = warnings[at];
        let next = warnings
            .iter()
            .find(|(other, _)| *other > row)
            .or(warnings.first())
            .map_or(row, |(other, _)| *other);

        Some(
            strip(icons::ALERT, palette::tone_warn())
                .child(
                    div()
                        .id("lyrics-edit-warning")
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_row()
                        .gap(tokens::SPACE_XS)
                        .cursor_pointer()
                        .on_click(
                            cx.listener(move |this, _, window, cx| {
                                this.jump_to_row(row, window, cx)
                            }),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_color(palette::text_muted())
                                .child(rox_i18n::t!("lyrics-edit-warning-line", line = row + 1)),
                        )
                        .child(div().flex_1().min_w_0().truncate().child(message(warning))),
                )
                .when(warnings.len() > 1, |d| {
                    d.child(div().flex_none().text_color(palette::text_muted()).child(
                        rox_i18n::t!(
                            "lyrics-edit-warning-count",
                            at = at + 1,
                            count = warnings.len()
                        ),
                    ))
                    .child(
                        settings_ui::icon_button(
                            icons::CHEVRON_DOWN,
                            false,
                            cx.listener(move |this, _, window, cx| {
                                this.jump_to_row(next, window, cx)
                            }),
                        )
                        .keyed("lyrics-edit-next-warning"),
                    )
                }),
        )
    }

    /// Readings, translations and voices sit on timed lines, so a sheet with none says why
    /// they don't show yet.
    fn unsynced_note(&self) -> Option<Div> {
        if self.read.synced || !self.read.markup {
            return None;
        }

        Some(
            strip(icons::INFO, palette::text_muted()).child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("lyrics-edit-needs-times")),
            ),
        )
    }

    fn jump_to_row(&mut self, row: usize, window: &mut gpui::Window, cx: &mut Context<Self>) {
        self.input.update(cx, |state, cx| {
            state.set_cursor_position(Position::new(row as u32, 0), window, cx);
        });
        self.focus_later(&self.input.clone(), window, cx);
    }
}

fn strip(icon: &'static str, tint: gpui::Rgba) -> Div {
    div()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_SM)
        .text_xs()
        .child(svg().path(icon).size(px(12.)).flex_none().text_color(tint))
}
