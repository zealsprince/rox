use super::*;

fn shuffle_modes() -> Vec<panel::ModeSpec<ShuffleMode>> {
    vec![
        panel::ModeSpec {
            label: rox_i18n::t!("settings-playback-shuffle-random"),
            description: rox_i18n::t!("settings-playback-shuffle-random.description"),
            value: ShuffleMode::Random,
        },
        panel::ModeSpec {
            label: rox_i18n::t!("settings-playback-shuffle-similar"),
            description: rox_i18n::t!("settings-playback-shuffle-similar.description"),
            value: ShuffleMode::Similar,
        },
        panel::ModeSpec {
            label: rox_i18n::t!("settings-playback-shuffle-albums"),
            description: rox_i18n::t!("settings-playback-shuffle-albums.description"),
            value: ShuffleMode::Albums,
        },
    ]
}

fn continuation_modes() -> Vec<panel::ModeSpec<continuation::Mode>> {
    vec![
        panel::ModeSpec {
            label: rox_i18n::t!("settings-playback-continuation-off"),
            description: rox_i18n::t!("settings-playback-continuation-off.description"),
            value: continuation::Mode::Off,
        },
        panel::ModeSpec {
            label: rox_i18n::t!("settings-playback-continuation-continue"),
            description: rox_i18n::t!("settings-playback-continuation-continue.description"),
            value: continuation::Mode::Continue,
        },
        panel::ModeSpec {
            label: rox_i18n::t!("settings-playback-continuation-weighted"),
            description: rox_i18n::t!("settings-playback-continuation-weighted.description"),
            value: continuation::Mode::Weighted,
        },
    ]
}

impl SettingsWindow {
    fn set_restore_last_track(&mut self, on: bool, cx: &mut Context<Self>) {
        self.restore_last_track = on;
        Settings::update(move |s| s.restore_last_track = on);
        cx.notify();
    }

    fn set_rating_style(&mut self, style: RatingStyle, cx: &mut Context<Self>) {
        self.rating_style = style;
        declared::RATING_STYLE.set(style, cx);
        cx.notify();
    }

    fn set_rating_dots(&mut self, on: bool, cx: &mut Context<Self>) {
        self.rating_dots = on;
        declared::RATING_DOTS.set(on, cx);
        cx.notify();
    }

    fn live_buffer_description(&self, cx: &mut Context<Self>) -> SharedString {
        let player = self.playback.read(cx);
        let secs = player.live_buffer_secs() as f64;
        let weight = |bytes_per_sec: f64| live_buffer_weight(bytes_per_sec, secs);
        let mut text = format!(
            "{} {}",
            rox_i18n::t!("settings-playback-live-buffer.description"),
            rox_i18n::t!(
                "settings-playback-live-buffer-memory",
                low = weight(128_000.0 / 8.0),
                high = weight(320_000.0 / 8.0),
            )
        );

        if let Some(rate) = player.live_bytes_per_sec().filter(|rate| *rate > 0.0) {
            text.push(' ');
            text.push_str(&rox_i18n::t!(
                "settings-playback-live-buffer-playing",
                size = weight(rate),
            ));
        }

        if rox_playback::memory::total().is_some() {
            text.push(' ');
            text.push_str(&rox_i18n::t!(
                "settings-playback-live-buffer-cap",
                cap = human_size(rox_playback::memory::live_buffer_cap() as u64),
            ));
        }

        text.into()
    }

    pub(super) fn playback_page(&self, q: &Query, cx: &mut Context<Self>) -> PageBody {
        PageBody::new()
            .section(self.playback_behavior_section(q, cx))
            .section(Section::new(
                q,
                icons::MOVE_HORIZONTAL,
                rox_i18n::t!("settings-playback-section-stepping"),
                None,
                |rows| {
                    rows.custom(
                        &["step", "frame", "nudge", "comma", "dot", "fine", "seek"],
                        || self.step_row(cx).into_any_element(),
                    )
                    .custom(
                        &["step", "preview", "audition", "blip", "hear", "paused"],
                        || self.step_preview_row(cx).into_any_element(),
                    )
                },
            ))
            .section(Section::new(
                q,
                icons::RADIO,
                rox_i18n::t!("settings-playback-section-streaming"),
                None,
                |rows| {
                    rows.row_dyn(
                        &["live", "buffer", "radio", "rewind", "timeshift"],
                        rox_i18n::t!("settings-playback-live-buffer"),
                        Some(self.live_buffer_description(cx)),
                        settings_ui::scalar(
                            &self.live_buffer_scrub,
                            &self.value_edit,
                            self.playback.read(cx).live_buffer_secs() as f32,
                            settings_ui::span_secs(
                                settings::LIVE_BUFFER_SECS_MIN as f32,
                                settings::LIVE_BUFFER_SECS_MAX as f32,
                            )
                            .log(),
                            |this: &mut Self, secs, cx| {
                                this.playback.update(cx, |player, cx| {
                                    player.set_live_buffer_secs(secs.round() as u32, cx)
                                });
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                },
            ))
            .section(Section::new(
                q,
                icons::FOLDER,
                rox_i18n::t!("settings-playback-section-files"),
                None,
                |rows| {
                    rows.keyed(
                        "settings-playback-read-ahead",
                        &[
                            "read", "ahead", "memory", "network", "buffer", "slow", "drive",
                        ],
                        panel::choices_shared(
                            &[
                                (
                                    rox_i18n::t!("settings-playback-read-ahead-network"),
                                    ReadAheadSetting::Auto,
                                ),
                                (
                                    rox_i18n::t!("settings-playback-read-ahead-always"),
                                    ReadAheadSetting::Always,
                                ),
                                (
                                    rox_i18n::t!("settings-playback-read-ahead-never"),
                                    ReadAheadSetting::Never,
                                ),
                            ],
                            self.playback.read(cx).read_ahead(),
                            |this: &mut Self, mode, cx| {
                                this.playback
                                    .update(cx, |player, cx| player.set_read_ahead(mode, cx));
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                },
            ))
            .section(Section::new(
                q,
                icons::PLAY,
                rox_i18n::t!("settings-playback-section-startup"),
                None,
                |rows| {
                    rows.keyed(
                        "settings-playback-restore-last-session",
                        &["resume", "reopen", "track", "queue"],
                        panel::toggle(self.restore_last_track, Self::set_restore_last_track, cx),
                    )
                },
            ))
            .section(Section::new(
                q,
                icons::STAR,
                rox_i18n::t!("settings-playback-section-ratings"),
                None,
                |rows| {
                    rows.keyed(
                        "settings-playback-rating-scale",
                        &["stars", "half", "numeric"],
                        panel::choices_shared(
                            &[
                                (
                                    rox_i18n::t!("settings-playback-rating-scale-stars"),
                                    RatingStyle::Stars,
                                ),
                                (
                                    rox_i18n::t!("settings-playback-rating-scale-half-stars"),
                                    RatingStyle::HalfStars,
                                ),
                                (
                                    rox_i18n::t!("settings-playback-rating-scale-numeric"),
                                    RatingStyle::Numeric,
                                ),
                            ],
                            self.rating_style,
                            Self::set_rating_style,
                            cx,
                        ),
                    )
                    .keyed(
                        "settings-playback-unrated-dots",
                        &["stars", "empty"],
                        panel::toggle(self.rating_dots, Self::set_rating_dots, cx),
                    )
                },
            ))
    }

    fn step_row(&self, cx: &mut Context<Self>) -> Div {
        panel::setting_row(
            rox_i18n::t!("settings-playback-step"),
            Some(rox_i18n::t!("settings-playback-step.description")),
            settings_ui::scalar(
                &self.step_scrub,
                &self.value_edit,
                self.playback.read(cx).step_ms(),
                settings_ui::span(
                    rox_core::settings::STEP_MS_MIN,
                    rox_core::settings::STEP_MS_MAX,
                    " ms",
                )
                .decimals(0)
                .hard(),
                |this: &mut Self, ms, cx| {
                    this.playback
                        .update(cx, |player, cx| player.set_step_ms(ms, cx));
                    cx.notify();
                },
                cx,
            ),
        )
    }

    fn step_preview_row(&self, cx: &mut Context<Self>) -> Div {
        panel::setting_row(
            rox_i18n::t!("settings-playback-step-preview"),
            Some(rox_i18n::t!("settings-playback-step-preview.description")),
            settings_ui::scalar(
                &self.step_preview_scrub,
                &self.value_edit,
                self.playback.read(cx).step_preview_ms(),
                settings_ui::span(
                    rox_core::settings::STEP_PREVIEW_MS_MIN,
                    rox_core::settings::STEP_PREVIEW_MS_MAX,
                    " ms",
                )
                .decimals(0)
                .hard(),
                |this: &mut Self, ms, cx| {
                    this.playback
                        .update(cx, |player, cx| player.set_step_preview_ms(ms, cx));
                    cx.notify();
                },
                cx,
            ),
        )
    }

    fn playback_behavior_section(&self, q: &Query, cx: &mut Context<Self>) -> Section {
        let analyzed = rox_services::player::similar_ready();
        let shuffle_mode = self.playback.read(cx).shuffle_mode();
        let continuation = self.playback.read(cx).continuation_mode();
        Section::new(
            q,
            icons::LIST_MUSIC,
            rox_i18n::t!("settings-playback-section-queue"),
            None,
            move |rows| {
                rows.custom(
                    &[
                        "shuffle",
                        "order",
                        "random",
                        "similar",
                        "albums",
                        "sound",
                        "play order",
                    ],
                    || {
                        panel::setting_block(
                            rox_i18n::t!("settings-playback-play-order"),
                            Some(rox_i18n::t!("settings-playback-play-order.description")),
                            None,
                            panel::mode_list(
                                &shuffle_modes(),
                                shuffle_mode,
                                move |mode| mode != ShuffleMode::Similar || analyzed,
                                |this: &mut Self, mode, cx| {
                                    this.playback
                                        .update(cx, |player, cx| player.set_shuffle_mode(mode, cx));
                                    cx.notify();
                                },
                                cx,
                            ),
                        )
                        .into_any_element()
                    },
                )
                .custom(
                    &[
                        "continue",
                        "continuation",
                        "endless",
                        "queue",
                        "radio",
                        "weighted",
                        "keep playing",
                    ],
                    || {
                        panel::setting_block(
                            rox_i18n::t!("settings-playback-keep-playing"),
                            Some(rox_i18n::t!("settings-playback-keep-playing.description")),
                            None,
                            panel::mode_list(
                                &continuation_modes(),
                                continuation,
                                |_| true,
                                |this: &mut Self, mode, cx| {
                                    this.playback.update(cx, |player, cx| {
                                        player.set_continuation_mode(mode, cx)
                                    });
                                    cx.notify();
                                },
                                cx,
                            ),
                        )
                        .into_any_element()
                    },
                )
            },
        )
    }
}

fn live_buffer_weight(bytes_per_sec: f64, secs: f64) -> String {
    human_size((bytes_per_sec * secs).max(0.0) as u64)
}

#[cfg(test)]
mod tests {
    use super::live_buffer_weight;

    #[test]
    fn the_buffer_weighs_its_seconds_at_the_streams_rate() {
        let at = |kbps: f64| kbps * 1000.0 / 8.0;

        assert_eq!(live_buffer_weight(at(128.0), 600.0), "9.6 MB");
        assert_eq!(live_buffer_weight(at(320.0), 600.0), "24.0 MB");
        assert_eq!(live_buffer_weight(at(128.0), 30.0), "480 KB");
        assert_eq!(live_buffer_weight(at(320.0), 43200.0), "1.7 GB");
    }
}
