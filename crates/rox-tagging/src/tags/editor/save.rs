use super::*;

impl TagEditor {
    /// What a save would write, each with its track's cue number.
    pub(super) fn edits(&self, cx: &App) -> Vec<(Edit, u16)> {
        let Some(baselines) = &self.baselines else {
            return Vec::new();
        };

        let single = self.tracks.len() == 1;
        let values: Vec<String> = self
            .inputs
            .iter()
            .map(|input| input.read(cx).value().to_string())
            .collect();
        let armed = armed_fields(&values, &self.filled, &self.cleared, single);
        let mut edits = Vec::new();
        for (t, (track, baseline)) in self.tracks.iter().zip(baselines).enumerate() {
            let mut changes = Vec::new();
            for (i, (field, _, _)) in FIELDS.iter().enumerate() {
                let value = match armed.iter().find(|(armed_ix, _)| *armed_ix == i) {
                    Some((_, value)) => value.clone(),
                    None => match &self.cells {
                        Some(cells) => cells[t][i].read(cx).value().to_string(),
                        None => continue,
                    },
                };
                if let Some(change) = change_for(field, value, baseline) {
                    changes.push(change);
                }
            }

            if let (Some(additional), Some(Some(rows))) =
                (&self.additional, self.additional_baselines.get(t))
            {
                let mut intents: Vec<(String, TagIntent)> = Vec::new();
                for (ix, row) in additional.rows.iter().enumerate() {
                    let Some(key) = row.key(cx) else { continue };
                    let armed = match (row.removed, &row.input) {
                        (true, _) => Some(TagIntent::Drop),
                        (false, Some(input)) => {
                            let value = input.read(cx).value().to_string();
                            (value != row.initial.as_ref()).then_some(TagIntent::Set(value))
                        }
                        (false, None) => None,
                    };
                    let intent = match armed {
                        Some(intent) => intent,
                        None => match self
                            .tag_cells
                            .as_ref()
                            .and_then(|cells| cells.get(t))
                            .and_then(|row| row.get(ix))
                        {
                            Some(TagCell::Edit(cell)) => {
                                TagIntent::Set(cell.read(cx).value().to_string())
                            }
                            Some(TagCell::Fixed(_)) | None => TagIntent::Keep,
                        },
                    };
                    intents.push((key, intent));
                }
                for (key, intent) in fold_tag_intents(intents) {
                    if let Some(change) = tag_change_for(&key, &intent, rows) {
                        changes.push(sheet_composer(change, track.sub));
                    }
                }
            }
            if !changes.is_empty() {
                edits.push((
                    Edit {
                        path: track.path.clone(),
                        changes,
                        pictures: Vec::new(),
                    },
                    track.sub,
                ));
            }
        }

        edits
    }

    pub(super) fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leaving.stop(window);

        if self.baselines.is_none() || self.saving || self.saved {
            return;
        }

        let edits = self.edits(cx);
        if edits.is_empty() {
            self.saved = true;
            self.remember_tags(cx);
            self.persist_frame(window, cx);
            window.remove_window();
            return;
        }
        self.saving = true;
        self.save_done = 0;
        self.save_total = edits.len();
        self.error = None;
        cx.notify();
        let library = self.library.clone();
        cx.spawn_in(window, async move |this, cx| {
            if library
                .update(cx, |library, _| {
                    library.note_self_write(edits.iter().map(|(edit, _)| edit.path.clone()))
                })
                .is_err()
            {
                return;
            }

            let total = edits.len();
            let (files, sheets): (VecDeque<_>, VecDeque<_>) = edits
                .into_iter()
                .enumerate()
                .map(|(ix, (edit, sub))| (ix, edit, sub))
                .partition(|(_, _, sub)| writer::writes_to_file(*sub));
            let queue = Arc::new(Mutex::new(files));
            let (tx, rx) = async_channel::unbounded();

            // A cue track's edit goes into its sheet. One job, since a sheet takes every edit on
            // it in one write.
            let sheet_tx = tx.clone();
            let sheet_worker = cx.background_executor().spawn(async move {
                if sheets.is_empty() {
                    return;
                }

                let asks: Vec<writer::CueEdit> = sheets
                    .iter()
                    .map(|(_, edit, sub)| writer::CueEdit {
                        image: &edit.path,
                        number: *sub,
                        changes: &edit.changes,
                    })
                    .collect();
                let results = writer::commit_cue(&asks);
                drop(asks);

                for ((ix, edit, sub), result) in sheets.into_iter().zip(results) {
                    let result = result.map(|saved| saved.pinned);
                    if sheet_tx.send((ix, edit, sub, result)).await.is_err() {
                        break;
                    }
                }
            });
            let count = std::thread::available_parallelism()
                .map(|n| n.get() / 2)
                .unwrap_or(1)
                .clamp(1, SAVE_WORKERS)
                .min(total);
            let workers: Vec<_> = (0..count)
                .map(|_| {
                    let (queue, tx) = (queue.clone(), tx.clone());
                    cx.background_executor().spawn(async move {
                        loop {
                            let next = queue.lock().unwrap().pop_front();
                            let Some((ix, edit, sub)) = next else {
                                break;
                            };
                            let result =
                                writer::commit_key(&edit.path, sub, &edit.changes, &edit.pictures)
                                    .map(|()| 0);
                            if tx.send((ix, edit, sub, result)).await.is_err() {
                                break;
                            }
                        }
                    })
                })
                .collect();
            // Without this the recv never sees the queue run dry.
            drop(tx);
            let mut committed: Vec<Edit> = Vec::new();
            let mut committed_subs: Vec<u16> = Vec::new();
            let mut failures = 0usize;
            let mut pinned = 0usize;

            let mut first_error: Option<(usize, String)> = None;
            while let Ok((ix, edit, sub, result)) = rx.recv().await {
                match result {
                    Ok(added) => {
                        pinned += added;
                        committed.push(edit);
                        committed_subs.push(sub);
                    }
                    Err(e) => {
                        failures += 1;
                        if first_error.as_ref().is_none_or(|(at, _)| ix < *at) {
                            let name = edit
                                .path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_else(|| edit.path.display().to_string());
                            let reason = rox_services::tag_errors::describe(&e);
                            first_error = Some((ix, format!("{name}: {reason}")));
                        }
                    }
                }

                if this
                    .update(cx, |this, cx| {
                        this.save_done += 1;
                        cx.notify();
                    })
                    .is_err()
                {
                    return;
                }
            }
            drop(workers);
            drop(sheet_worker);
            let first_error = first_error.map(|(_, e)| e);
            this.update_in(cx, move |this, window, cx| {
                for (edit, sub) in committed.iter().zip(&committed_subs) {
                    let Some(ix) = this
                        .tracks
                        .iter()
                        .position(|t| t.path == edit.path && t.sub == *sub)
                    else {
                        continue;
                    };
                    for change in &edit.changes {
                        if let Field::Unknown(key) = &change.field {
                            let Some(Some(rows)) = this.additional_baselines.get_mut(ix) else {
                                continue;
                            };
                            rows.retain(|(k, _)| k != key);
                            if let Some(value) = &change.value {
                                rows.push((key.clone(), UnknownValue::Text(value.clone())));
                            }
                            continue;
                        }
                        let Some(baseline) = this.baselines.as_mut().and_then(|b| b.get_mut(ix))
                        else {
                            continue;
                        };
                        match &change.value {
                            Some(value) => {
                                match baseline.iter_mut().find(|(f, _)| f == &change.field) {
                                    Some(entry) => entry.1 = value.clone(),
                                    None => baseline.push((change.field.clone(), value.clone())),
                                }
                            }
                            None => baseline.retain(|(f, _)| f != &change.field),
                        }
                    }
                }
                if !committed.is_empty() {
                    library.update(cx, |library, cx| {
                        library.apply_edits(&committed, &committed_subs, cx)
                    });
                }
                // Lines the user didn't type went into a sheet, so the save says how many.
                if pinned > 0 {
                    let line = rox_i18n::t!("tags-editor-cue-pinned", count = pinned as u64);
                    let toast =
                        rox_panel_api::toast::Toast::new(rox_panel_api::panel::Tone::Info, line);
                    let origin = window.window_handle();
                    cx.defer(move |cx| toast.post(origin, cx));
                }
                match first_error {
                    None => {
                        this.remember_tags(cx);
                        this.persist_frame(window, cx);
                        window.remove_window();
                    }
                    Some(e) => {
                        this.saving = false;
                        this.error = Some(if failures > 1 {
                            rox_i18n::t!("tags-editor-save-errors", count = failures, error = e)
                        } else {
                            e.into()
                        });
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
