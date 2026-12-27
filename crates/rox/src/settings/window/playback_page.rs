use super::*;
use crate::grouping_ask;
use crate::integrations::notifications;
use rox_core::settings::GroupingAdd;
use rox_panel_api::grouping_adds::Target;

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

fn grouping_add_field(id: &'static str, caption: SharedString, target: Target) -> Div {
    let current = target.setting().now();
    let field = settings_ui::select_field(id, grouping_ask::label(current), false).dropdown_menu(
        move |mut menu, _, _| {
            for answer in [
                GroupingAdd::Ask,
                GroupingAdd::Whole,
                GroupingAdd::Onward,
                GroupingAdd::Picked,
            ] {
                menu = menu.item(
                    PopupMenuItem::new(grouping_ask::label(answer))
                        .checked(answer == current)
                        .on_click(move |_, _, cx| target.setting().set(answer, cx)),
                );
            }
            menu
        },
    );

    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_SM)
        .child(
            div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(caption),
        )
        .child(field)
}

impl SettingsWindow {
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
                icons::AUDIO_LINES,
                rox_i18n::t!("settings-playback-section-transitions"),
                None,
                |rows| {
                    rows.described(
                        rox_i18n::t!("settings-audio-crossfade").as_ref(),
                        rox_i18n::t!("settings-audio-crossfade.description").as_ref(),
                        &["crossfade", "fade", "gapless", "overlap", "transition"],
                        || self.crossfade_row(cx).into_any_element(),
                    )
                    .described(
                        rox_i18n::t!("settings-audio-fade-inside-albums").as_ref(),
                        rox_i18n::t!("settings-audio-fade-inside-albums.description").as_ref(),
                        &["crossfade", "fade", "gapless", "album", "splice"],
                        || self.crossfade_albums_row(cx).into_any_element(),
                    )
                },
            ))
            .section(Section::new(
                q,
                icons::MESSAGES,
                rox_i18n::t!("settings-playback-section-notifications"),
                None,
                |rows| {
                    rows.when(notifications::supported(), |rows| {
                        let key = "settings-application-track-notifications";
                        let keywords = [
                            "notification",
                            "notify",
                            "popup",
                            "now playing",
                            "track change",
                        ];
                        let toggle = panel::toggle(
                            settings::track_notifications(),
                            Self::set_track_notifications,
                            cx,
                        );

                        match notifications::blocked() {
                            true => rows.noted(
                                &keywords,
                                rox_i18n::t!(key),
                                Some(rox_i18n::t!(
                                    "settings-application-track-notifications-blocked"
                                )),
                                toggle,
                            ),
                            false => rows.keyed(key, &keywords, toggle),
                        }
                    })
                },
            ))
            .section(Section::new(
                q,
                icons::MOVE_HORIZONTAL,
                rox_i18n::t!("settings-playback-section-stepping"),
                None,
                |rows| {
                    rows.described(
                        rox_i18n::t!("settings-playback-step").as_ref(),
                        rox_i18n::t!("settings-playback-step.description").as_ref(),
                        &["step", "frame", "nudge", "comma", "dot", "fine", "seek"],
                        || self.step_row(cx).into_any_element(),
                    )
                    .described(
                        rox_i18n::t!("settings-playback-step-preview").as_ref(),
                        rox_i18n::t!("settings-playback-step-preview.description").as_ref(),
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
                    rows.noted(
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
    }

    fn crossfade_row(&self, cx: &mut Context<Self>) -> Div {
        panel::setting_row(
            rox_i18n::t!("settings-audio-crossfade"),
            Some(rox_i18n::t!("settings-audio-crossfade.description")),
            settings_ui::scalar(
                &self.crossfade_scrub,
                &self.value_edit,
                self.playback.read(cx).crossfade_secs(),
                settings_ui::span(0., engine::CROSSFADE_MAX_SECS, " s")
                    .decimals(1)
                    .hard(),
                |this: &mut Self, secs, cx| {
                    this.playback
                        .update(cx, |player, cx| player.set_crossfade_secs(secs, cx));
                    cx.notify();
                },
                cx,
            ),
        )
    }

    fn speed_row(&self, cx: &mut Context<Self>) -> Div {
        panel::setting_row(
            rox_i18n::t!("settings-playback-speed"),
            Some(rox_i18n::t!("settings-playback-speed.description")),
            settings_ui::scalar(
                &self.speed_scrub,
                &self.value_edit,
                self.playback.read(cx).speed(),
                settings_ui::span(pace::SPEED_MIN as f32, pace::SPEED_MAX as f32, "x")
                    .decimals(2)
                    .hard(),
                |this: &mut Self, speed, cx| {
                    this.playback
                        .update(cx, |player, cx| player.set_speed(speed, cx));
                    cx.notify();
                },
                cx,
            ),
        )
    }

    fn keep_pitch_row(&self, cx: &mut Context<Self>) -> Div {
        let on = self.playback.read(cx).keep_pitch();

        panel::setting_row(
            rox_i18n::t!("settings-playback-keep-pitch"),
            Some(rox_i18n::t!("settings-playback-keep-pitch.description")),
            panel::toggle(
                on,
                |this: &mut Self, on, cx| {
                    this.playback
                        .update(cx, |player, cx| player.set_keep_pitch(on, cx));
                    cx.notify();
                },
                cx,
            ),
        )
    }

    fn pitch_row(&self, cx: &mut Context<Self>) -> Div {
        panel::setting_row(
            rox_i18n::t!("settings-playback-pitch"),
            Some(rox_i18n::t!("settings-playback-pitch.description")),
            settings_ui::scalar(
                &self.pitch_scrub,
                &self.value_edit,
                self.playback.read(cx).pitch(),
                settings_ui::span(pace::PITCH_MIN as f32, pace::PITCH_MAX as f32, " st")
                    .decimals(1)
                    .hard(),
                |this: &mut Self, semitones, cx| {
                    this.playback
                        .update(cx, |player, cx| player.set_pitch(semitones, cx));
                    cx.notify();
                },
                cx,
            ),
        )
    }

    fn keep_groupings_row(&self, cx: &mut Context<Self>) -> Div {
        panel::setting_row(
            rox_i18n::t!("settings-playback-keep-groupings"),
            Some(rox_i18n::t!("settings-playback-keep-groupings.description")),
            panel::toggle(
                self.playback.read(cx).keep_groupings(),
                |this: &mut Self, on, cx| {
                    this.playback
                        .update(cx, |player, cx| player.set_keep_groupings(on, cx));
                    cx.notify();
                },
                cx,
            ),
        )
    }

    fn grouping_adds_row(&self) -> Div {
        panel::setting_block(
            rox_i18n::t!("settings-playback-grouping-adds"),
            Some(rox_i18n::t!("settings-playback-grouping-adds.description")),
            None,
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(tokens::SPACE_MD)
                .child(grouping_add_field(
                    "grouping-add-queue",
                    rox_i18n::t!("settings-playback-section-queue"),
                    Target::Queue,
                ))
                .child(grouping_add_field(
                    "grouping-add-playlist",
                    rox_i18n::t!("navigation-block-playlists"),
                    Target::Playlist,
                )),
        )
    }

    fn crossfade_albums_row(&self, cx: &mut Context<Self>) -> Div {
        let player = self.playback.read(cx);
        let on = player.crossfade_albums();
        let control = if player.crossfade_secs() > 0.0 {
            panel::toggle(
                on,
                |this: &mut Self, on, cx| {
                    this.playback
                        .update(cx, |player, cx| player.set_crossfade_albums(on, cx));
                    cx.notify();
                },
                cx,
            )
        } else {
            panel::toggle_locked(on)
        };
        panel::setting_row(
            rox_i18n::t!("settings-audio-fade-inside-albums"),
            Some(rox_i18n::t!(
                "settings-audio-fade-inside-albums.description"
            )),
            control,
        )
    }

    fn set_track_notifications(&mut self, on: bool, cx: &mut Context<Self>) {
        declared::TRACK_NOTIFICATIONS.set(on, cx);
        cx.notify();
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
        let resume = declared::RESUME_LONG_TRACKS.now();
        let analyzed = rox_services::player::similar_ready();
        let shuffle_mode = self.playback.read(cx).shuffle_mode();
        let continuation = self.playback.read(cx).continuation_mode();
        Section::new(
            q,
            icons::LIST_MUSIC,
            rox_i18n::t!("settings-playback-section-queue"),
            None,
            move |rows| {
                rows.described(
                    rox_i18n::t!("settings-playback-play-order").as_ref(),
                    rox_i18n::t!("settings-playback-play-order.description").as_ref(),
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
                .described(
                    rox_i18n::t!("settings-playback-keep-groupings").as_ref(),
                    rox_i18n::t!("settings-playback-keep-groupings.description").as_ref(),
                    &["shuffle", "grouping", "group", "medley", "together", "tag"],
                    || self.keep_groupings_row(cx).into_any_element(),
                )
                .described(
                    rox_i18n::t!("settings-playback-grouping-adds").as_ref(),
                    rox_i18n::t!("settings-playback-grouping-adds.description").as_ref(),
                    declared::QUEUE_GROUPINGS.search,
                    || self.grouping_adds_row().into_any_element(),
                )
                .described(
                    rox_i18n::t!("settings-playback-keep-playing").as_ref(),
                    rox_i18n::t!("settings-playback-keep-playing.description").as_ref(),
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
                .described(
                    rox_i18n::t!("settings-playback-speed").as_ref(),
                    rox_i18n::t!("settings-playback-speed.description").as_ref(),
                    &[
                        "speed",
                        "tempo",
                        "pitch",
                        "rate",
                        "faster",
                        "slower",
                        "nightcore",
                        "daycore",
                    ],
                    || self.speed_row(cx).into_any_element(),
                )
                .described(
                    rox_i18n::t!("settings-playback-keep-pitch").as_ref(),
                    rox_i18n::t!("settings-playback-keep-pitch.description").as_ref(),
                    &["speed", "tempo", "pitch", "stretch", "faster", "slower"],
                    || self.keep_pitch_row(cx).into_any_element(),
                )
                .described(
                    rox_i18n::t!("settings-playback-pitch").as_ref(),
                    rox_i18n::t!("settings-playback-pitch.description").as_ref(),
                    &[
                        "pitch",
                        "semitones",
                        "transpose",
                        "key",
                        "tuning",
                        "shift",
                        "higher",
                        "lower",
                    ],
                    || self.pitch_row(cx).into_any_element(),
                )
                .toggle(&declared::RESUME_LONG_TRACKS, cx)
                .when(resume, |rows| {
                    rows.keyed(
                        declared::RESUME_MIN_MINUTES.label,
                        declared::RESUME_MIN_MINUTES.search,
                        settings_ui::scalar(
                            &self.resume_scrub,
                            &self.value_edit,
                            declared::RESUME_MIN_MINUTES.now() as f32,
                            settings_ui::span(
                                settings::RESUME_MINUTES_MIN as f32,
                                settings::RESUME_MINUTES_MAX as f32,
                                " min",
                            )
                            .hard(),
                            |_: &mut Self, minutes, cx| {
                                let minutes = (minutes.round() as u32).clamp(
                                    settings::RESUME_MINUTES_MIN,
                                    settings::RESUME_MINUTES_MAX,
                                );
                                declared::RESUME_MIN_MINUTES.set(minutes, cx);
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                })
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
