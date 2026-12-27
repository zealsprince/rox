use super::*;

impl SettingsWindow {
    /// The counts take tens of milliseconds on a big library, so they're read off the UI thread
    /// and only for a page that shows them. Until the first read lands the pages say so.
    pub(super) fn read_coverage_if_shown(&mut self, cx: &mut Context<Self>) {
        let shown = [Page::Audio, Page::Library, Page::Storage]
            .into_iter()
            .any(|page| self.shows(page, cx));
        if !shown || !self.coverage_owed {
            return;
        }

        // Refused while the library opens, and its landing owes the read again.
        self.coverage_owed = false;
        let library = self.library.clone();
        let model = self.acoustic_source.id().to_string();
        self.coverage_read.read(
            &library,
            "settings coverage",
            cx,
            |this| &mut this.coverage_read,
            move |conn| rox_services::catalog::count_coverage(conn, &model, false),
            |this, counted, _| {
                this.rg_coverage = counted.gain;
                this.bpm_coverage = counted.bpm;
                this.acoustic_coverage = counted.acoustic;
            },
        );
    }

    pub(super) fn owe_coverage(&mut self, cx: &mut Context<Self>) {
        self.coverage_owed = true;
        self.read_coverage_if_shown(cx);
    }

    pub(super) fn coverage_wait(&self) -> Option<String> {
        (!self.coverage_read.landed()).then(|| rox_i18n::t!("library-wait-loading").to_string())
    }

    fn set_acoustic_analysis(&mut self, on: bool, cx: &mut Context<Self>) {
        Settings::update(move |s| s.acoustic_analysis = on);
        embeddings::set_analysis(on, cx);
        cx.notify();
    }

    /// A hand edit swaps the extractor under an open window, so the page re-reads what runs.
    pub(super) fn sync_acoustic_source(&mut self, cx: &mut Context<Self>) {
        let running = rox_services::acoustic::acoustic_source();
        if running.id() == self.acoustic_source.id() {
            return;
        }

        self.acoustic_source = running;
        self.owe_coverage(cx);
    }

    fn set_acoustic_auto(&mut self, on: bool, cx: &mut Context<Self>) {
        self.acoustic_auto = on;
        Settings::update(move |s| s.acoustic_auto = on);
        if on && self.acoustic_coverage.missing() > 0 && self.acoustic_job.is_none() {
            let library = self.library.clone();
            pass_prompt::raise_for_switch(self, pass_prompt::Pass::Acoustic, library, cx);
        }
        cx.notify();
    }

    fn set_acoustic_save(&mut self, save: AcousticSave, cx: &mut Context<Self>) {
        self.acoustic_save = save;
        Settings::update(move |s| s.acoustic_save = save);
        cx.notify();
    }

    fn set_acoustic_uses_model(&mut self, on: bool, cx: &mut Context<Self>) {
        let id = if on {
            self.acoustic_ml_source.id().to_string()
        } else {
            rox_acoustic::MODEL.to_string()
        };
        self.use_extractor(&id, cx);
        cx.notify();
    }

    pub(super) fn acoustic_section(&self, q: &Query, cx: &mut Context<Self>) -> Section {
        let on = settings::acoustic_analysis();
        let auto = self.acoustic_auto;
        let note = on.then(|| self.acoustic_note());
        let working = self.acoustic_job.is_some() || self.coverage_wait().is_some();
        let ml_label = self.acoustic_ml_source.label();
        let installed = self.acoustic_ml_source.installed();
        Section::new(
            q,
            icons::AUDIO_WAVEFORM,
            rox_i18n::t!("settings-acoustic-analysis-heading"),
            on.then(|| self.acoustic_control(cx)),
            move |mut rows| {
                rows = rows.keyed(
                    "settings-library-acoustic-enable",
                    &["acoustic", "embeddings", "similar", "analysis"],
                    panel::toggle(on, Self::set_acoustic_analysis, cx),
                );
                if !on {
                    return rows;
                }
                rows = rows.row_dyn(
                    &["extractor", "model", "built-in", "quality"],
                    rox_i18n::t!("settings-library-acoustic-extractor"),
                    Some(match installed {
                        true => rox_i18n::t!(
                            "settings-library-acoustic-extractor-installed",
                            model = ml_label.to_string()
                        ),
                        false => rox_i18n::t!(
                            "settings-library-acoustic-extractor-none",
                            model = ml_label.to_string()
                        ),
                    }),
                    panel::choices_gated(
                        &[
                            (rox_i18n::t!("settings-common-built-in"), false),
                            (
                                rox_i18n::t!("settings-library-acoustic-extractor-model"),
                                true,
                            ),
                        ],
                        !self.acoustic_source.is_builtin(),
                        move |model| !model || installed,
                        Self::set_acoustic_uses_model,
                        cx,
                    ),
                );
                rows = rows.keyed(
                    "settings-library-acoustic-save",
                    &["save", "write", "tags", "database", "vectors"],
                    panel::choices_shared(
                        &[
                            (
                                rox_i18n::t!("settings-common-database"),
                                AcousticSave::Database,
                            ),
                            (rox_i18n::t!("settings-common-tags"), AcousticSave::Tags),
                        ],
                        self.acoustic_save,
                        Self::set_acoustic_save,
                        cx,
                    ),
                );
                rows = rows.keyed(
                    "settings-library-acoustic-auto",
                    &["automatic", "auto", "new files", "watch"],
                    panel::toggle(auto, Self::set_acoustic_auto, cx),
                );
                match note {
                    Some(note) => rows
                        .custom(&["coverage", "analyze", "missing", "progress"], || {
                            note_for(note, working).into_any_element()
                        }),
                    None => rows,
                }
            },
        )
    }

    fn acoustic_note(&self) -> String {
        if let Some(job) = &self.acoustic_job {
            let running = self.label_for(
                &job.model(),
                rox_i18n::t_static("settings-library-acoustic-fallback"),
            );
            let total = job.total();
            if total == 0 {
                return rox_i18n::t!(
                    "settings-library-acoustic-progress-start",
                    running = running
                )
                .to_string();
            }
            let mut line = rox_i18n::t!(
                "settings-library-acoustic-progress",
                running = running,
                done = job.done().min(total) as u64,
                total = total as u64
            )
            .to_string();
            if let Some(eta) = job.eta_secs() {
                line.push_str(&rox_i18n::t!(
                    "tasks-time-left",
                    left = rox_core::pace::human(eta)
                ));
            }
            let current = job.current();
            if let Some(name) = Path::new(&current).file_name() {
                line.push_str(&format!(
                    " {}",
                    rox_i18n::t!(
                        "tasks-file-suffix",
                        file = name.to_string_lossy().to_string()
                    )
                ));
            }
            let failed = job.failed();
            if failed > 0 {
                line.push_str(&format!(
                    " {}",
                    rox_i18n::t!("tasks-failed-suffix", count = failed as u64)
                ));
            }
            return line;
        }
        if let Some(wait) = self.coverage_wait() {
            return wait;
        }
        let coverage = self.acoustic_coverage;
        if coverage.total == 0 {
            return rox_i18n::t!("settings-analyze-nothing-scanned").to_string();
        }

        let label = self.acoustic_source.label();
        if coverage.missing() == 0 {
            return rox_i18n::t!(
                "settings-library-acoustic-all-described",
                total = coverage.total as u64,
                label = label
            )
            .to_string();
        }
        let mut line = rox_i18n::t!(
            "settings-library-acoustic-partial",
            label = label,
            done = coverage.embedded as u64,
            total = coverage.total as u64
        )
        .to_string();

        if let Some(estimate) = self.acoustic_estimate(coverage.missing()) {
            line.push_str(&format!(
                " {}",
                rox_i18n::t!(
                    "tasks-estimate-at-workers",
                    estimate = estimate,
                    workers = rox_core::pace::workers_phrase(self.acoustic_workers)
                )
            ));
        }
        line
    }

    fn acoustic_estimate(&self, missing: usize) -> Option<String> {
        let pace = *self.acoustic_pace.get(self.acoustic_source.id())?;
        rox_core::pace::estimate(pace, missing as u64, self.acoustic_workers)
    }

    fn acoustic_control(&self, cx: &mut Context<Self>) -> AnyElement {
        if let Some(job) = &self.acoustic_job {
            let stopping = job.stopping();
            return small_button(
                if stopping {
                    rox_i18n::t!("settings-common-stopping")
                } else {
                    rox_i18n::t!("settings-common-stop")
                },
                icons::STOP,
                stopping,
                cx.listener(|_, _, _, cx| embeddings::stop(cx)),
            )
            .into_any_element();
        }
        // Inert while a model downloads: the pass would load the half-written file.
        let idle = self.acoustic_coverage.missing() == 0
            || self.library.read(cx).busy().is_some()
            || self.model_job.is_some();
        small_button(
            rox_i18n::t!("settings-common-analyze-missing"),
            icons::FLASK,
            idle,
            cx.listener(|this, _, _, cx| {
                let library = this.library.clone();
                pass_prompt::raise(this, pass_prompt::Pass::Acoustic, library, cx);
            }),
        )
        .into_any_element()
    }

    pub(super) fn poll_analyzing(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(RG_POLL).await;
                let live = this.update(cx, |this, cx| {
                    let was_analyzing = this.acoustic_job.is_some();
                    this.acoustic_job = embeddings::progress(cx);
                    let was_downloading = this.model_job.is_some();
                    this.model_job = embeddings::models::progress(cx);

                    if was_analyzing && this.acoustic_job.is_none() {
                        this.owe_coverage(cx);
                        this.acoustic_pace = Settings::load().session.acoustic_pace.clone();
                    }
                    if was_downloading && this.model_job.is_none() {
                        this.model_sizes = Self::measure_models();
                    }
                    cx.notify();
                    this.acoustic_job.is_some() || this.model_job.is_some()
                });
                if !matches!(live, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    pub(super) fn tempo_section(&self, q: &Query, cx: &mut Context<Self>) -> Section {
        let on = settings::tempo_analysis();
        let auto = self.tempo_auto;
        let note = on.then(|| self.tempo_note());
        let working = self.tempo_job.is_some() || self.coverage_wait().is_some();
        Section::new(
            q,
            icons::CLOCK,
            rox_i18n::t!("settings-library-section-tempo"),
            on.then(|| self.tempo_control(cx)),
            move |mut rows| {
                rows = rows.keyed(
                    "settings-library-tempo-enable",
                    &["tempo", "bpm", "analysis"],
                    panel::toggle(on, Self::set_tempo_analysis, cx),
                );
                if on {
                    rows = rows.keyed(
                        "settings-library-tempo-auto",
                        &["automatic", "auto", "new files", "watch"],
                        panel::toggle(auto, Self::set_tempo_auto, cx),
                    );
                }
                match note {
                    Some(note) => rows.custom(
                        &["coverage", "analyze", "missing", "refused", "progress"],
                        || note_for(note, working).into_any_element(),
                    ),
                    None => rows,
                }
            },
        )
    }

    fn set_tempo_analysis(&mut self, on: bool, cx: &mut Context<Self>) {
        Settings::update(move |s| s.tempo_analysis = on);
        settings::set_tempo_analysis(on, cx);
        cx.notify();
    }

    fn set_tempo_auto(&mut self, on: bool, cx: &mut Context<Self>) {
        self.tempo_auto = on;
        Settings::update(move |s| s.tempo_auto = on);
        if on && self.bpm_coverage.missing > 0 && self.tempo_job.is_none() {
            let library = self.library.clone();
            pass_prompt::raise_for_switch(
                self,
                pass_prompt::Pass::Tempo {
                    retry_refused: false,
                },
                library,
                cx,
            );
        }
        cx.notify();
    }

    fn tempo_note(&self) -> String {
        if let Some(job) = &self.tempo_job {
            let total = job.total();
            if total == 0 {
                return rox_i18n::t!("settings-library-tempo-progress-start").to_string();
            }
            let mut line = rox_i18n::t!(
                "settings-library-tempo-progress",
                done = job.done().min(total) as u64,
                total = total as u64
            )
            .to_string();
            if let Some(eta) = job.eta_secs() {
                line.push_str(&rox_i18n::t!(
                    "tasks-time-left",
                    left = rox_core::pace::human(eta)
                ));
            }
            let current = job.current();
            if let Some(name) = Path::new(&current).file_name() {
                line.push_str(&format!(
                    " {}",
                    rox_i18n::t!(
                        "tasks-file-suffix",
                        file = name.to_string_lossy().to_string()
                    )
                ));
            }
            let failed = job.failed();
            if failed > 0 {
                line.push_str(&format!(
                    " {}",
                    rox_i18n::t!("tasks-no-beat-suffix", count = failed as u64)
                ));
            }
            return line;
        }
        if let Some(wait) = self.coverage_wait() {
            return wait;
        }
        let split = self.bpm_coverage;
        let total = split.total();
        if total == 0 {
            return rox_i18n::t!("settings-analyze-nothing-scanned").to_string();
        }

        let refused = match split.refused {
            0 => String::new(),
            count => rox_i18n::t!("settings-library-tempo-refused", count = count).to_string(),
        };

        if split.covered() == 0 && split.missing > 0 {
            return format!(
                "{}{}{refused}",
                rox_i18n::t!("settings-library-tempo-status-none", total = total),
                self.tempo_estimate_suffix(split.missing)
            );
        }
        if split.missing > 0 {
            return format!(
                "{}{}{refused}",
                rox_i18n::t!(
                    "settings-library-tempo-status-partial",
                    covered = split.covered(),
                    total = total,
                    measured = split.measured,
                    missing = split.missing
                ),
                self.tempo_estimate_suffix(split.missing)
            );
        }

        if split.refused > 0 {
            let line = if split.measured > 0 {
                rox_i18n::t!(
                    "settings-library-tempo-status-measured-some",
                    covered = split.covered(),
                    total = total,
                    measured = split.measured
                )
            } else {
                rox_i18n::t!(
                    "settings-library-tempo-status-tagged-some",
                    covered = split.covered(),
                    total = total
                )
            };
            return format!("{line}{refused}");
        }
        if split.measured > 0 {
            return rox_i18n::t!(
                "settings-library-tempo-status-measured",
                total = total,
                measured = split.measured
            )
            .to_string();
        }
        rox_i18n::t!("settings-library-tempo-status-tagged", total = total).to_string()
    }

    fn tempo_estimate_suffix(&self, missing: u64) -> String {
        match rox_core::pace::estimate(self.tempo_pace, missing, self.tempo_workers) {
            Some(estimate) => format!(
                " {}",
                rox_i18n::t!(
                    "tasks-estimate-at-workers",
                    estimate = estimate,
                    workers = rox_core::pace::workers_phrase(self.tempo_workers)
                )
            ),
            None => String::new(),
        }
    }

    fn tempo_control(&self, cx: &mut Context<Self>) -> AnyElement {
        if let Some(job) = &self.tempo_job {
            let stopping = job.stopping();
            return small_button(
                if stopping {
                    rox_i18n::t!("settings-common-stopping")
                } else {
                    rox_i18n::t!("settings-common-stop")
                },
                icons::STOP,
                stopping,
                cx.listener(|_, _, _, cx| tempo_job::stop(cx)),
            )
            .into_any_element();
        }
        let busy = self.library.read(cx).busy().is_some();

        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .justify_end()
            .items_center()
            .gap(tokens::SPACE_XS)
            .child(small_button(
                rox_i18n::t!("settings-common-analyze-missing"),
                icons::CLOCK,
                self.bpm_coverage.missing == 0 || busy,
                cx.listener(|this, _, _, cx| {
                    let library = this.library.clone();
                    pass_prompt::raise(
                        this,
                        pass_prompt::Pass::Tempo {
                            retry_refused: false,
                        },
                        library,
                        cx,
                    );
                }),
            ))
            .child(small_button(
                rox_i18n::t!("settings-library-tempo-retry"),
                icons::REFRESH_CW,
                self.bpm_coverage.refused == 0 || busy,
                cx.listener(|this, _, _, cx| {
                    let library = this.library.clone();
                    pass_prompt::raise(
                        this,
                        pass_prompt::Pass::Tempo {
                            retry_refused: true,
                        },
                        library,
                        cx,
                    );
                }),
            ))
            .child(small_button(
                rox_i18n::t!("settings-library-tempo-embed"),
                icons::UPLOAD,
                self.bpm_coverage.measured == 0 || busy,
                cx.listener(|this, _, _, cx| {
                    let library = this.library.clone();
                    let now_art = this.now_art.clone();
                    crate::bake_dialog::open(
                        library,
                        now_art,
                        Some(rox_library::bake::Source::Tempo),
                        cx,
                    );
                }),
            ))
            .into_any_element()
    }

    pub(super) fn poll_timing(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(RG_POLL).await;
                let live = this.update(cx, |this, cx| {
                    let was = this.tempo_job.is_some();
                    this.tempo_job = tempo_job::progress(cx);
                    if was && this.tempo_job.is_none() {
                        this.owe_coverage(cx);
                        this.tempo_pace = Settings::load().session.tempo_pace;
                    }
                    cx.notify();
                    this.tempo_job.is_some()
                });
                if !matches!(live, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }
}

impl pass_prompt::Host for SettingsWindow {
    fn prompt(&self) -> Option<&pass_prompt::Prompt> {
        self.prompt.as_ref()
    }

    fn prompt_mut(&mut self) -> &mut Option<pass_prompt::Prompt> {
        &mut self.prompt
    }

    fn value_edit(&self) -> &panel::ValueEdit {
        &self.value_edit
    }

    fn dialog_focus(&self) -> &FocusHandle {
        &self.dialog_focus
    }

    fn pass_changed(&mut self, cx: &mut Context<Self>) {
        let settings = Settings::load();
        self.acoustic_workers = settings.acoustic_workers.max(1);
        self.rg_workers = settings.replaygain_workers.max(1);
        self.tempo_workers = settings.tempo_workers.max(1);
        self.acoustic_pace = settings.session.acoustic_pace.clone();
        self.rg_pace = settings.session.replaygain_pace;
        self.tempo_pace = settings.session.tempo_pace;
        self.owe_coverage(cx);
        let (was_analyzing, was_measuring) = (self.acoustic_job.is_some(), self.rg_job.is_some());
        let was_timing = self.tempo_job.is_some();
        self.acoustic_job = embeddings::progress(cx);
        self.rg_job = replaygain_job::progress(cx);
        self.tempo_job = tempo_job::progress(cx);
        if !was_analyzing && self.acoustic_job.is_some() {
            Self::poll_analyzing(cx);
        }
        if !was_measuring && self.rg_job.is_some() {
            Self::poll_measuring(cx);
        }
        if !was_timing && self.tempo_job.is_some() {
            Self::poll_timing(cx);
        }
        cx.notify();
    }

    fn pass_refused(&mut self, pass: pass_prompt::Pass, cx: &mut Context<Self>) {
        match pass {
            pass_prompt::Pass::Acoustic => {
                self.acoustic_auto = false;
                Settings::update(|s| s.acoustic_auto = false);
            }
            pass_prompt::Pass::ReplayGain => {
                self.playback
                    .update(cx, |player, cx| player.set_replay_gain_auto(false, cx));
            }
            pass_prompt::Pass::Tempo { .. } => {
                self.tempo_auto = false;
                Settings::update(|s| s.tempo_auto = false);
            }
            pass_prompt::Pass::SortNames { .. }
            | pass_prompt::Pass::Romanize
            | pass_prompt::Pass::Recordings
            | pass_prompt::Pass::Lyrics => {}
        }
    }
}
