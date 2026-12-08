use super::*;

impl TagEditor {
    pub(super) fn toggle_replace(
        &mut self,
        target: ReplaceTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.replace == Some(target) {
            self.replace = None;
        } else {
            self.replace = Some(target);
            window.focus(&self.find.read(cx).focus_handle(cx));
        }
        cx.notify();
    }

    fn close_replace(&mut self, cx: &mut Context<Self>) {
        self.replace = None;
        cx.notify();
    }

    fn toggle_replace_regex(&mut self, cx: &mut Context<Self>) {
        self.replace_regex = !self.replace_regex;
        cx.notify();
    }

    fn toggle_replace_ignore_case(&mut self, cx: &mut Context<Self>) {
        self.replace_ignore_case = !self.replace_ignore_case;
        cx.notify();
    }

    fn replace_values(&self, target: ReplaceTarget, cx: &App) -> Vec<String> {
        match target {
            ReplaceTarget::Field(i) => match &self.cells {
                Some(cells) => cells
                    .iter()
                    .map(|row| row[i].read(cx).value().to_string())
                    .collect(),
                None => self
                    .baselines
                    .iter()
                    .flatten()
                    .map(|baseline| baseline_value(baseline, &FIELDS[i].0).to_owned())
                    .collect(),
            },
            ReplaceTarget::Tag(ix) => {
                let Some(key) = self
                    .additional
                    .as_ref()
                    .and_then(|a| a.rows.get(ix))
                    .map(|row| row.key.clone())
                else {
                    return Vec::new();
                };
                match &self.tag_cells {
                    Some(cells) => cells
                        .iter()
                        .map(|row| match row.get(ix) {
                            Some(TagCell::Edit(cell)) => cell.read(cx).value().to_string(),
                            _ => String::new(),
                        })
                        .collect(),
                    None => self
                        .additional_baselines
                        .iter()
                        .map(|baseline| tag_baseline_value(baseline.as_ref(), &key))
                        .collect(),
                }
            }
        }
    }

    fn replace_rule(&self, cx: &App) -> Result<Option<replace::Rule>, String> {
        replace::compile(
            &self.find.read(cx).value(),
            &self.replacement.read(cx).value(),
            self.replace_regex,
            self.replace_ignore_case,
        )
    }

    pub(super) fn apply_replace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving || self.baselines.is_none() {
            return;
        }
        let Some(target) = self.replace else {
            return;
        };
        let Ok(Some(rule)) = self.replace_rule(cx) else {
            return;
        };

        self.seed_cells(window, cx);
        let changes: Vec<(usize, String)> = self
            .replace_values(target, cx)
            .iter()
            .enumerate()
            .filter_map(|(t, before)| rule.apply(before).map(|after| (t, after)))
            .collect();
        match target {
            ReplaceTarget::Field(i) => {
                let Some(cells) = self.cells.clone() else {
                    return;
                };
                for (t, after) in changes {
                    cells[t][i].update(cx, |cell, cx| cell.set_value(after, window, cx));
                }
            }
            ReplaceTarget::Tag(ix) => {
                let Some(cells) = self.tag_cells.clone() else {
                    return;
                };
                for (t, after) in changes {
                    if let Some(TagCell::Edit(cell)) = cells[t].get(ix) {
                        cell.update(cx, |cell, cx| cell.set_value(after, window, cx));
                    }
                }
            }
        }
        if !self.table {
            self.refill_form(window, cx);
        }
        cx.notify();
    }

    pub(super) fn replace_panel(&self, target: ReplaceTarget, cx: &mut Context<Self>) -> Div {
        let values = self.replace_values(target, cx);
        let rule = self.replace_rule(cx);
        let mut rows: Vec<(&str, String)> = Vec::new();
        let error = match &rule {
            Ok(Some(rule)) => {
                for before in &values {
                    if let Some(after) = rule.apply(before) {
                        rows.push((before, after));
                    }
                }
                None
            }
            Ok(None) => None,
            Err(e) => Some(SharedString::from(e.clone())),
        };
        let hits = rows.len();
        let status: SharedString = match error {
            Some(e) => e,
            None => rox_i18n::t!(
                "tags-editor-replace-match-count",
                hits = hits as u64,
                total = values.len() as u64
            ),
        };
        let preview = rows
            .into_iter()
            .map(|(before, after)| {
                let (after, color) = if after.is_empty() {
                    ("-".to_owned(), palette::text_faint())
                } else {
                    (after, palette::text_bright())
                };
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(tokens::SPACE_MD)
                    .py(px(1.))
                    .text_xs()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(palette::text_muted())
                            .child(SharedString::from(before.to_owned())),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_color(palette::text_faint())
                            .child("→"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(color)
                            .child(SharedString::from(after)),
                    )
            })
            .collect::<Vec<_>>();
        let inert = self.saving || self.baselines.is_none();
        let label = |text: SharedString| {
            div()
                .w(px(84.))
                .flex_none()
                .text_color(palette::text_muted())
                .child(text)
        };

        let boxed = |input: &Entity<InputState>| {
            div()
                .flex_1()
                .min_w_0()
                .on_action(|_: &Save, _, cx: &mut App| cx.stop_propagation())
                .child(Input::new(input).small())
        };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(tokens::SPACE_XS)
            .p(tokens::SPACE_SM)
            .my(tokens::SPACE_XS)
            .border_1()
            .border_color(palette::border())
            .rounded(tokens::RADIUS)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .child(label(rox_i18n::t!("tags-editor-replace-find")))
                    .child(boxed(&self.find))
                    .child(switch_row(
                        "replace-regex",
                        self.replace_regex,
                        rox_i18n::t!("tags-editor-replace-regex"),
                        cx.listener(|this, _, _, cx| this.toggle_replace_regex(cx)),
                    ))
                    .child(switch_row(
                        "replace-ignore-case",
                        self.replace_ignore_case,
                        rox_i18n::t!("tags-editor-replace-ignore-case"),
                        cx.listener(|this, _, _, cx| this.toggle_replace_ignore_case(cx)),
                    ))
                    .child(
                        div()
                            .id("replace-close")
                            .flex_none()
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| this.close_replace(cx)))
                            .child(
                                svg()
                                    .path(icons::CLOSE)
                                    .size(px(12.))
                                    .text_color(palette::text_muted()),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .child(label(rox_i18n::t!("tags-editor-replace-with")))
                    .child(boxed(&self.replacement))
                    .child(settings_ui::small_button(
                        rox_i18n::t!("tags-editor-replace-apply"),
                        icons::ARROW_DOWN,
                        inert || hits == 0,
                        cx.listener(|this, _, window, cx| this.apply_replace(window, cx)),
                    )),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("tags-editor-replace-help")),
            )
            .when(hits > 0, |d| {
                d.child(
                    div()
                        .id("replace-preview")
                        .max_h(px(200.))
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .children(preview),
                )
            })
            .child(
                div()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(status),
            )
    }
}
