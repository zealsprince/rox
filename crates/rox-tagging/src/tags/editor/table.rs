use super::*;

impl TagEditor {
    /// The focus of the first track's leftmost cell that takes typing.
    pub(super) fn first_cell_focus(&self, cx: &App) -> Option<FocusHandle> {
        let grid = self.grid.as_ref()?.read(cx).delegate();
        let stars = rating_style() != RatingStyle::Numeric;
        let kind = grid.tab_stops(stars).first().copied();
        let cell = grid.cell(kind.unwrap_or(ColumnKind::Field(0)), 0)?;

        Some(cell.read(cx).focus_handle(cx))
    }

    pub(super) fn toggle_column(&mut self, key: SharedString, cx: &mut Context<Self>) {
        let Some(grid) = &self.grid else { return };
        let key = key.to_string();
        let on = column_shown(&key, &self.hidden, &self.shown);
        if !on {
            let name: SharedString = match key.strip_prefix(TAG_PREFIX) {
                Some(tag) => one_line(tag).into(),
                None => field_title(&key),
            };
            let width = match canonical_ix(&key) {
                Some(canon) => default_widths()[canon],
                None => TAG_WIDTH,
            };
            let shown = grid.update(cx, |table, cx| {
                let delegate = table.delegate_mut();
                let Some(at) = column_slot(&delegate.columns, &key, &delegate.tags) else {
                    return false;
                };
                let column = Column::new(key.clone(), name).width(px(width)).sortable();
                delegate.columns.insert(at, column);
                table.refresh(cx);
                true
            });
            if shown {
                if opt_in_column(&key) {
                    self.shown.insert(key);
                } else {
                    self.hidden.remove(&key);
                }
            }
        } else {
            let mut removed = false;
            grid.update(cx, |table, cx| {
                let delegate = table.delegate_mut();
                if delegate.columns.len() <= 1 {
                    return;
                }
                let Some(ix) = delegate.columns.iter().position(|c| c.key.as_ref() == key) else {
                    return;
                };

                let sorted = matches!(
                    delegate.columns[ix].sort,
                    Some(ColumnSort::Ascending | ColumnSort::Descending)
                );
                delegate.columns.remove(ix);
                if sorted {
                    delegate.order = (0..delegate.cells.len()).collect();
                }
                removed = true;
                table.refresh(cx);
            });
            if removed {
                if opt_in_column(&key) {
                    self.shown.remove(&key);
                } else {
                    self.hidden.insert(key);
                }
            }
        }
        cx.notify();
    }

    /// Turns a tag row added by name into a table column, so each track has its own cell for
    /// it. The row's value still fills every cell, as a carried tag's row does.
    pub(super) fn tag_row_to_column(
        &mut self,
        i: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(grid) = self.grid.clone() else {
            return;
        };
        let Some(additional) = self.additional.as_mut() else {
            return;
        };
        let keys: Vec<Option<String>> = additional.rows.iter().map(|row| row.key(cx)).collect();
        let authored = additional
            .rows
            .get(i)
            .is_some_and(|row| row.key_input.is_some() && !row.removed);
        let Some(key) = keys.get(i).cloned().flatten().filter(|_| authored) else {
            return;
        };
        if !can_be_column(&key, i, &keys) {
            return;
        }

        // Rows the table has columns for come first, at the index their cells have.
        let name: SharedString = one_line(&key).into();
        let mut row = additional.rows.remove(i);
        row.key = key.clone();
        row.label = name.clone();
        row.key_input = None;
        additional.rows.insert(additional.columns, row);
        additional.columns += 1;

        let cells: Vec<TagCell> = self
            .tracks
            .iter()
            .map(|_| TagCell::Edit(cx.new(|cx| InputState::new(window, cx))))
            .collect();
        for (row, cell) in self.tag_cells.iter_mut().flatten().zip(&cells) {
            row.push(cell.clone());
        }
        self.tag_seeds
            .push(vec![SharedString::default(); self.tracks.len()]);

        // The replace panel holds a row by its place, and rows have moved.
        if matches!(self.replace, Some(ReplaceTarget::Tag(_))) {
            self.replace = None;
        }

        grid.update(cx, |table, _| {
            let delegate = table.delegate_mut();
            delegate.tags.push(TagColumn {
                key: key.clone(),
                name,
                text: true,
            });
            for (row, cell) in delegate.tag_cells.iter_mut().zip(&cells) {
                row.push(cell.clone());
            }
        });
        self.toggle_column(format!("{TAG_PREFIX}{key}").into(), cx);
        self.seed_cells(window, cx);
        cx.notify();
    }

    pub(super) fn toggle_table(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = if self.table {
            self.table = false;
            self.refill_form(window, cx);
            let first = first_form_input(self.sort_fields, self.tracks.len() == 1);
            Some(self.inputs[first].read(cx).focus_handle(cx))
        } else {
            if self.baselines.is_none() {
                return;
            }
            self.table = true;
            self.seed_cells(window, cx);
            self.first_cell_focus(cx)
        };

        if let Some(target) = target {
            cx.on_next_frame(window, move |_, window, _| window.focus(&target));
        }
        cx.notify();
    }

    pub(super) fn seed_cells(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(baselines) = self.baselines.clone() else {
            return;
        };
        let created = self.cells.is_none();
        if created {
            let library = self.library.clone();
            let mut cells = Vec::with_capacity(self.tracks.len());
            for _ in &self.tracks {
                let mut row = Vec::with_capacity(FIELDS.len());
                for (field, _, _) in FIELDS.iter() {
                    let input = cx.new(|cx| {
                        let mut input =
                            InputState::new(window, cx).placeholder(field_placeholder(field));
                        input.lsp.completion_provider = suggest::provider(&library, field, cx);
                        input
                    });
                    self._input_events.push(cx.subscribe_in(
                        &input,
                        window,
                        |_: &mut Self, _, event: &InputEvent, _, cx| {
                            if matches!(event, InputEvent::Change) {
                                cx.notify();
                            }
                        },
                    ));
                    row.push(input);
                }
                cells.push(row);
            }

            let mut tags: Vec<TagColumn> = Vec::new();
            let mut tag_cells: Vec<Vec<TagCell>> = vec![Vec::new(); self.tracks.len()];
            for ix in 0..self.additional.as_ref().map_or(0, |a| a.columns) {
                let Some((key, name, text)) = self
                    .additional
                    .as_ref()
                    .and_then(|a| a.rows.get(ix))
                    .map(|row| (row.key.clone(), row.label.clone(), row.input.is_some()))
                else {
                    continue;
                };
                for (t, row) in tag_cells.iter_mut().enumerate() {
                    row.push(if text {
                        TagCell::Edit(cx.new(|cx| InputState::new(window, cx)))
                    } else {
                        let size = self
                            .additional_baselines
                            .get(t)
                            .and_then(|baseline| baseline.as_ref())
                            .into_iter()
                            .flatten()
                            .find(|(k, _)| *k == key)
                            .map(|(_, value)| one_line(&value.display()))
                            .unwrap_or_default();
                        TagCell::Fixed(size.into())
                    });
                }
                tags.push(TagColumn { key, name, text });
            }

            let names: Vec<Entity<InputState>> = self
                .tracks
                .iter()
                .map(|track| {
                    let name = file_name(&track.path);
                    cx.new(|cx| InputState::new(window, cx).default_value(name))
                })
                .collect();
            let (saved, tag_widths, column_order) = Settings::load()
                .windows
                .tag_editor
                .map(|s| (s.columns, s.tag_columns, s.column_order))
                .unwrap_or_default();
            let columns = grid_columns(&saved, &tag_widths, &tags, &self.hidden, &self.shown);
            let delegate = CellGrid {
                columns: in_saved_order(columns, &column_order, &tags),
                cells: cells.clone(),
                tags: tags.clone(),
                tag_cells: tag_cells.clone(),
                names,
                order: (0..cells.len()).collect(),
                editor: cx.entity().downgrade(),
                lookup: self.lookup,
            };
            let grid = cx.new(|cx| TableState::new(delegate, window, cx));

            self._input_events.push(cx.subscribe_in(
                &grid,
                window,
                |_: &mut Self, grid, event: &TableEvent, _, cx| match event {
                    TableEvent::ColumnWidthsChanged(widths) => {
                        let widths = widths.clone();
                        grid.update(cx, |table, _| {
                            let columns = &mut table.delegate_mut().columns;
                            for (column, width) in columns.iter_mut().zip(widths) {
                                column.width = width;
                            }
                        });
                    }

                    // The table holds its picked column by place, and the places have moved.
                    TableEvent::MoveColumn(..) => grid.update(cx, |table, cx| {
                        if table.selected_col().is_some() {
                            table.clear_selection(cx);
                        }
                    }),

                    _ => {}
                },
            ));
            self.grid = Some(grid);
            self.cells = Some(cells);
            self.tag_cells = Some(tag_cells);
            self.seeds = vec![vec![SharedString::default(); self.tracks.len()]; FIELDS.len()];
            self.tag_seeds = vec![vec![SharedString::default(); self.tracks.len()]; tags.len()];
        }
        for (i, (field, _, _)) in FIELDS.iter().enumerate() {
            let form_value = self.inputs[i].read(cx).value().to_string();
            let filled = self.filled[i].clone();
            let bases: Vec<String> = baselines
                .iter()
                .map(|baseline| baseline_value(baseline, field).to_owned())
                .collect();
            let cells: Vec<Entity<InputState>> = self
                .cells
                .iter()
                .flatten()
                .map(|row| row[i].clone())
                .collect();
            let drifted = fold_column(
                &form_value,
                &filled,
                &bases,
                &cells,
                &mut self.seeds[i],
                created,
                window,
                cx,
            );
            if drifted {
                self.filled[i] = form_value.into();
            }

            self.cleared[i] = false;
        }
        for ix in 0..self.tag_seeds.len() {
            let Some((key, filled, input)) = self
                .additional
                .as_ref()
                .and_then(|a| a.rows.get(ix))
                .map(|row| (row.key.clone(), row.initial.clone(), row.input.clone()))
            else {
                continue;
            };
            let Some(input) = input else { continue };
            let form_value = input.read(cx).value().to_string();
            let bases: Vec<String> = self
                .additional_baselines
                .iter()
                .map(|baseline| tag_baseline_value(baseline.as_ref(), &key))
                .collect();
            let cells: Vec<Entity<InputState>> = self
                .tag_cells
                .iter()
                .flatten()
                .filter_map(|row| match &row[ix] {
                    TagCell::Edit(cell) => Some(cell.clone()),
                    TagCell::Fixed(_) => None,
                })
                .collect();
            let drifted = fold_column(
                &form_value,
                &filled,
                &bases,
                &cells,
                &mut self.tag_seeds[ix],
                created,
                window,
                cx,
            );
            if drifted && let Some(row) = self.additional.as_mut().and_then(|a| a.rows.get_mut(ix))
            {
                row.initial = form_value.into();
            }
        }
    }

    pub(super) fn refill_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let fills: Vec<(SharedString, bool)> = {
            let Some(cells) = &self.cells else {
                return;
            };
            (0..FIELDS.len())
                .map(|i| {
                    let mut values = cells.iter().map(|row| row[i].read(cx).value().clone());
                    let first = values.next().unwrap_or_default();
                    let mixed = values.any(|v| v != first);
                    (
                        if mixed {
                            SharedString::default()
                        } else {
                            first
                        },
                        mixed,
                    )
                })
                .collect()
        };
        for (i, (value, mixed)) in fills.into_iter().enumerate() {
            self.inputs[i].update(cx, |input, cx| {
                let placeholder: SharedString = if mixed {
                    rox_i18n::t!("tags-editor-multiple-values")
                } else {
                    field_placeholder(&FIELDS[i].0).into()
                };
                input.set_placeholder(placeholder, window, cx);
                input.set_value(value.clone(), window, cx);
            });
            self.filled[i] = value;
            self.mixed[i] = mixed;
            self.cleared[i] = false;
        }

        for ix in 0..self.tag_seeds.len() {
            let cells: Vec<Entity<InputState>> = self
                .tag_cells
                .iter()
                .flatten()
                .filter_map(|row| match &row[ix] {
                    TagCell::Edit(cell) => Some(cell.clone()),
                    TagCell::Fixed(_) => None,
                })
                .collect();
            if cells.is_empty() {
                continue;
            }
            let mut values = cells.iter().map(|cell| cell.read(cx).value().clone());
            let first = values.next().unwrap_or_default();
            let mixed = values.any(|value| value != first);
            let value = if mixed {
                SharedString::default()
            } else {
                first
            };
            let Some(input) = self
                .additional
                .as_ref()
                .and_then(|a| a.rows.get(ix))
                .and_then(|row| row.input.clone())
            else {
                continue;
            };
            input.update(cx, |input, cx| {
                let placeholder: SharedString = if mixed {
                    rox_i18n::t!("tags-editor-multiple-values")
                } else {
                    SharedString::default()
                };
                input.set_placeholder(placeholder, window, cx);
                input.set_value(value.clone(), window, cx);
            });
            if let Some(row) = self.additional.as_mut().and_then(|a| a.rows.get_mut(ix)) {
                row.initial = value;
                row.mixed = mixed;
            }
        }
    }
}
