use super::*;

use rox_panel_kit::ui::{footer_buttons, window_footer};

impl TagEditor {
    pub(super) fn additional_section(&self, cx: &mut Context<Self>) -> Option<Div> {
        let additional = self.additional.as_ref()?;
        let open = self.additional_open;
        let mut body = div().flex().flex_col();
        if additional.failed > 0 {
            body = body.child(
                div()
                    .py(tokens::SPACE_XS)
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!(
                        "tags-editor-unread-count",
                        failed = additional.failed as u64,
                        total = additional.files as u64
                    )),
            );
        }
        let keys: Vec<Option<String>> = additional.rows.iter().map(|row| row.key(cx)).collect();
        for (i, row) in additional.rows.iter().enumerate() {
            let removed = row.removed;

            // A row added by name can become a column once the table is up and the name is one
            // a column can carry.
            let to_column = self.table
                && self.grid.is_some()
                && row.key_input.is_some()
                && !removed
                && keys[i]
                    .as_deref()
                    .is_some_and(|key| can_be_column(key, i, &keys));
            let value: gpui::AnyElement = match (&row.input, &row.binary) {
                (Some(input), _) => Input::new(input)
                    .small()
                    .appearance(false)
                    .disabled(self.saving || removed)
                    .into_any_element(),
                (None, Some(size)) => div()
                    .truncate()
                    .text_color(palette::text_muted())
                    .child(size.clone())
                    .into_any_element(),
                (None, None) => div().into_any_element(),
            };
            let (key, conflict): (gpui::AnyElement, Option<SharedString>) = match &row.key_input {
                Some(input) => {
                    let typed = input.read(cx).value().to_string();
                    let conflict = field_owning(&typed)
                        .map(|field| rox_i18n::t!("tags-editor-tag-field-conflict", field = field));
                    (
                        Input::new(input)
                            .small()
                            .appearance(false)
                            .disabled(self.saving || removed)
                            .into_any_element(),
                        conflict,
                    )
                }
                None => (
                    div()
                        .truncate()
                        .text_color(palette::text_muted())
                        .when(removed, |d| d.line_through())
                        .child(row.label.clone())
                        .into_any_element(),
                    field_owning(&row.key)
                        .map(|field| rox_i18n::t!("tags-editor-tag-field-conflict", field = field)),
                ),
            };
            body = body.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_MD)
                    .py(tokens::SPACE_XS)
                    .border_b_1()
                    .border_color(palette::border())
                    .child(div().w(px(180.)).flex_none().min_w_0().child(key))
                    .child(div().flex_1().min_w_0().child(value))
                    .when_some(conflict, |d, note| {
                        d.child(
                            div()
                                .flex_none()
                                .text_xs()
                                .text_color(palette::tone_warn())
                                .child(note),
                        )
                    })
                    .when(row.files < additional.files, |d| {
                        d.child(
                            div()
                                .flex_none()
                                .text_xs()
                                .text_color(palette::text_muted())
                                .child(rox_i18n::t!(
                                    "tags-editor-unknown-partial",
                                    count = row.files as u64,
                                    total = additional.files as u64
                                )),
                        )
                    })
                    .when(to_column, |d| {
                        d.child(
                            div()
                                .id(("column-tag", i))
                                .flex_none()
                                .px(tokens::SPACE_XS)
                                .py(px(1.))
                                .rounded(tokens::RADIUS)
                                .text_xs()
                                .cursor_pointer()
                                .text_color(palette::text_muted())
                                .hover(|d| d.text_color(palette::text()))
                                .child(rox_i18n::t!("tags-editor-as-column"))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.tag_row_to_column(i, window, cx)
                                })),
                        )
                    })
                    .child(
                        div()
                            .id(("remove-tag", i))
                            .flex_none()
                            .px(tokens::SPACE_XS)
                            .py(px(1.))
                            .rounded(tokens::RADIUS)
                            .text_xs()
                            .cursor_pointer()
                            .map(|d| {
                                if removed {
                                    d.text_color(palette::accent())
                                } else {
                                    d.text_color(palette::text_muted())
                                        .hover(|d| d.text_color(palette::text()))
                                }
                            })
                            .child(if removed {
                                rox_i18n::t!("tags-editor-will-remove")
                            } else {
                                rox_i18n::t!("tags-editor-remove")
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toggle_remove_additional(i, cx)
                            })),
                    )
                    .when(row.mixed && row.input.is_some() && !removed, |d| {
                        d.child(arm_chip(
                            ("replace-tag", i),
                            self.replace == Some(ReplaceTarget::Tag(i)),
                            rox_i18n::t!("tags-editor-replace"),
                            cx.listener(move |this, _, window, cx| {
                                this.toggle_replace(ReplaceTarget::Tag(i), window, cx)
                            }),
                        ))
                    }),
            );
            if self.replace == Some(ReplaceTarget::Tag(i)) {
                body = body.child(self.replace_panel(ReplaceTarget::Tag(i), cx));
            }
        }

        let body: gpui::AnyElement = if self.table {
            div()
                .id("additional-rows")
                .max_h(px(240.))
                .overflow_y_scroll()
                .child(body)
                .into_any_element()
        } else {
            body.into_any_element()
        };
        Some(
            div()
                .flex()
                .flex_col()
                .gap(tokens::SPACE_SM)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(tokens::SPACE_SM)
                        .pb(tokens::SPACE_XS)
                        .border_b_1()
                        .border_color(palette::border())
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(tokens::SPACE_XS)
                                .text_xs()
                                .text_color(palette::text_muted())
                                .cursor_pointer()
                                .hover(|d| d.text_color(palette::text()))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| this.toggle_additional(cx)),
                                )
                                .child(
                                    svg()
                                        .path(if open {
                                            icons::CHEVRON_DOWN
                                        } else {
                                            icons::CHEVRON_RIGHT
                                        })
                                        .size(px(12.))
                                        .flex_none()
                                        .text_color(palette::text_muted()),
                                )
                                .child(rox_i18n::t!(
                                    "tags-editor-additional-tags",
                                    count = additional.rows.len() as u64
                                )),
                        )
                        .child(settings_ui::small_button(
                            rox_i18n::t!("tags-editor-add-tag"),
                            icons::PLUS,
                            self.saving,
                            cx.listener(|this, _, window, cx| this.add_tag_row(window, cx)),
                        )),
                )
                .when(open, |d| d.child(body)),
        )
    }

    pub(super) fn tags_section(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let single = self.tracks.len() == 1;
        let look_up = (!self.table && single && self.lookup).then(|| {
            settings_ui::small_button(
                rox_i18n::t!("tags-editor-look-up"),
                icons::DOWNLOAD,
                self.saving || self.baselines.is_none(),
                cx.listener(|this, _, window, cx| this.look_up(0, window, cx)),
            )
            .into_any_element()
        });
        let buttons = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .when(!self.table, |d| {
                let on = self.sort_fields;
                d.child(
                    div()
                        .id("tag-editor-sort-fields")
                        .flex()
                        .flex_row()
                        .flex_none()
                        .items_center()
                        .gap(tokens::SPACE_XS)
                        .text_xs()
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| this.toggle_sort_fields(cx)),
                        )
                        .child(settings_ui::checkbox(on))
                        .child(
                            div()
                                .text_color(palette::text_muted())
                                .child(rox_i18n::t!("tags-editor-sort-names")),
                        ),
                )
            })
            .when(single, |d| {
                let path = self.tracks[0].path.clone();
                d.child(settings_ui::small_button(
                    rox_i18n::t!("tags-editor-reveal"),
                    icons::FOLDER,
                    false,
                    move |_, _, cx| {
                        rox_core::desktop::reveal_path(cx, "tag editor: reveal file", &path)
                    },
                ))
            })
            .when(!single, |d| {
                d.child(settings_ui::small_button(
                    if self.table {
                        rox_i18n::t!("tags-editor-form-view")
                    } else {
                        rox_i18n::t!("tags-editor-table-view")
                    },
                    icons::ROWS_3,
                    self.saving || self.baselines.is_none(),
                    cx.listener(|this, _, window, cx| this.toggle_table(window, cx)),
                ))
            })
            .child(settings_ui::small_button(
                rox_i18n::t!("tags-editor-guess-button"),
                icons::FILE_TEXT,
                self.saving || self.baselines.is_none(),
                cx.listener(|this, _, window, cx| this.toggle_guess(window, cx)),
            ))
            .into_any_element();
        let body = if self.table {
            self.table_body()
        } else {
            self.form_body(cx).into_any_element()
        };

        let content = div()
            .relative()
            .flex()
            .flex_col()
            .when(self.table, |d| d.flex_1().min_h_0())
            .when(self.guess, |d| d.child(self.guess_panel(cx)))
            .child(body)
            .when(self.saving, |d| {
                d.child(div().absolute().inset_0().occlude())
            });
        match look_up {
            Some(control) => section_with_control(
                rox_i18n::t!("tags-editor-tags-section"),
                control,
                Some(buttons),
                content,
            ),
            None => section(
                rox_i18n::t!("tags-editor-tags-section"),
                Some(buttons),
                content,
            ),
        }
    }

    fn savable(&self) -> bool {
        !self.saving && self.baselines.is_some()
    }

    pub(super) fn footer(&self, cx: &mut Context<Self>) -> Div {
        let hint: gpui::AnyElement = if self.saving {
            let label = {
                let at = (self.save_done + 1).min(self.save_total);
                rox_i18n::t!(
                    "tags-editor-saving-progress",
                    done = at as u64,
                    total = self.save_total as u64
                )
            };
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_XS)
                .text_xs()
                .text_color(palette::text_muted())
                .child(Spinner::new().with_size(Size::Small))
                .child(label)
                .into_any_element()
        } else {
            let reason: Option<SharedString> = if self.unsupported > 0 {
                Some(if self.unsupported == self.tracks.len() {
                    rox_i18n::t!("tags-editor-format-unsupported-all")
                } else {
                    rox_i18n::t!("tags-editor-format-unsupported-some")
                })
            } else if self.error.is_some() {
                self.error.clone()
            } else if self.baselines.is_none() {
                Some(rox_i18n::t!("tags-editor-loading"))
            } else {
                None
            };
            let loading = self.unsupported == 0 && self.error.is_none();
            match reason {
                Some(reason) if loading => div()
                    .flex_1()
                    .min_w_0()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(rox_panel_api::spin::working(reason))
                    .into_any_element(),
                // Shrinks and wraps, so a long refusal can't push the buttons out of the window.
                Some(reason) => div()
                    .flex_1()
                    .min_w_0()
                    .text_xs()
                    .text_color(palette::tone_warn())
                    .child(reason)
                    .into_any_element(),
                None => kbd_line([
                    Seg::Text(rox_i18n::t!("hint-press")),
                    Seg::Key(rox_i18n::t!("hint-key-enter")),
                    Seg::Text(rox_i18n::t!("hint-to-save")),
                ])
                .text_xs()
                .into_any_element(),
            }
        };
        window_footer().child(hint).child(
            footer_buttons()
                .child(settings_ui::small_button(
                    rox_i18n::t!("dialog-save"),
                    icons::CHECK,
                    !self.savable(),
                    cx.listener(|this, _, window, cx| this.save(window, cx)),
                ))
                .child(settings_ui::small_button(
                    rox_i18n::t!("settings-common-cancel"),
                    icons::CLOSE,
                    false,
                    cx.listener(|this, _, window, cx| {
                        this.persist_frame(window, cx);
                        window.remove_window();
                    }),
                )),
        )
    }

    fn form_body(&self, cx: &mut Context<Self>) -> Div {
        let single = self.tracks.len() == 1;
        let (shown, rail): (Vec<usize>, Vec<usize>) = form_fields(self.sort_fields)
            .into_iter()
            .partition(|&i| self.in_form(i, cx));
        let label_w = px(label_column_w(&shown));
        let rows = shown.iter().copied().map(|i| {
            let (field_def, label, per_track) = &FIELDS[i];
            let target = ReplaceTarget::Field(i);
            let mixed = self.mixed.get(i).copied().unwrap_or(false);

            let clearable = !single && !per_track && mixed;
            let cleared = self.cleared.get(i).copied().unwrap_or(false);

            let replaceable = !single && mixed;
            let replacing = self.replace == Some(target);
            let field: gpui::AnyElement = if *per_track && !single {
                let value = self.inputs[i].read(cx).value();
                let (text, faded) = if mixed {
                    (rox_i18n::t!("tags-editor-multiple-values"), true)
                } else if value.is_empty() {
                    (SharedString::from("-"), true)
                } else {
                    (value, false)
                };
                div()
                    .when(faded, |d| d.text_color(palette::text_muted()))
                    .when(mixed, |d| {
                        d.cursor_pointer()
                            .hover(|d| d.text_color(palette::text()))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, window, cx| {
                                    this.toggle_replace(ReplaceTarget::Field(i), window, cx)
                                }),
                            )
                    })
                    .child(text)
                    .into_any_element()
            } else if *field_def == Field::Rating && rating_style() != RatingStyle::Numeric {
                rating_field(&self.inputs[i], cx).into_any_element()
            } else {
                let input = self.inputs[i].clone();
                div()
                    .key_context("TagField")
                    .on_action({
                        let input = input.clone();
                        move |_: &FieldTab, window, cx| {
                            take_suggestion(&input, window, cx);
                            window.focus_next();

                            cx.stop_propagation();
                        }
                    })
                    .on_action(move |_: &FieldTabPrev, window, cx| {
                        take_suggestion(&input, window, cx);
                        window.focus_prev();
                        cx.stop_propagation();
                    })
                    .child(Input::new(&self.inputs[i]).small().disabled(self.saving))
                    .into_any_element()
            };
            let row = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_SM)
                .h(px(26.))
                .child(
                    div()
                        .w(label_w)
                        .flex_none()
                        .text_color(palette::text_muted())
                        .child(noted_title(("tag-field-note", i), label)),
                )
                .child(div().flex_1().min_w_0().child(field))
                .when(clearable, |d| {
                    d.child(
                        div()
                            .id(("clear-field", i))
                            .flex_none()
                            .px(tokens::SPACE_XS)
                            .py(px(1.))
                            .rounded(tokens::RADIUS)
                            .text_xs()
                            .cursor_pointer()
                            .map(|d| {
                                if cleared {
                                    d.text_color(palette::accent())
                                } else {
                                    d.text_color(palette::text_muted())
                                        .hover(|d| d.text_color(palette::text()))
                                }
                            })
                            .child(if cleared {
                                rox_i18n::t!("tags-editor-will-clear")
                            } else {
                                rox_i18n::t!("tags-editor-clear-all")
                            })
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.toggle_clear(i, window, cx)
                            })),
                    )
                })
                .when(replaceable, |d| {
                    d.child(arm_chip(
                        ("replace-field", i),
                        replacing,
                        rox_i18n::t!("tags-editor-replace"),
                        cx.listener(move |this, _, window, cx| {
                            this.toggle_replace(ReplaceTarget::Field(i), window, cx)
                        }),
                    ))
                });
            if replacing {
                div()
                    .flex()
                    .flex_col()
                    .child(row)
                    .child(self.replace_panel(target, cx))
                    .into_any_element()
            } else {
                row.into_any_element()
            }
        });
        let rows: Vec<gpui::AnyElement> = rows.collect();

        div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .children(rows)
            .when(!rail.is_empty(), |d| d.child(self.rail(rail, cx)))
    }

    /// One chip per shown text tag the form doesn't hold yet.
    fn rail(&self, rail: Vec<usize>, cx: &mut Context<Self>) -> Div {
        let chips = rail.into_iter().map(|i| {
            let chip = settings_ui::small_button(
                field_title(FIELDS[i].1),
                icons::PLUS,
                self.saving,
                cx.listener(move |this, _, window, cx| this.add_rail_field(i, window, cx)),
            )
            .keyed(("tag-rail", i));

            match field_note(FIELDS[i].1) {
                Some(note) => {
                    with_note(("tag-rail-note", i), note, div().child(chip)).into_any_element()
                }
                None => chip.into_any_element(),
            }
        });

        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(tokens::SPACE_XS)
            .pt(tokens::SPACE_SM)
            .children(chips)
    }

    fn table_body(&self) -> gpui::AnyElement {
        let Some(grid) = &self.grid else {
            return div().into_any_element();
        };
        div()
            .flex_1()
            .min_h_0()
            .child(Table::new(grid).stripe(true).bordered(true))
            .into_any_element()
    }
}
