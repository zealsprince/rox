use super::*;

impl PanelSettings for WaveformPanel {
    fn state(&self) -> AppState {
        self.state.clone()
    }

    fn chrome(&self) -> &PanelChrome {
        &self.config.chrome
    }

    fn chrome_mut(&mut self) -> &mut PanelChrome {
        &mut self.config.chrome
    }

    fn set_custom_title(&mut self, title: Option<String>, cx: &mut Context<Self>) {
        self.config.chrome.title = title;
        panel::refresh_tab_panel(&self.tab_panel, cx);
        cx.notify();
    }

    fn pages(&self) -> &'static [(&'static str, &'static str)] {
        &[("Layout", icons::ALIGN_LEFT)]
    }

    fn page_body(
        &mut self,
        _page: &'static str,
        q: &Query,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageBody {
        if self.config.gradient == Gradient::Custom && self.ramp_pickers.is_none() {
            let (lo, hi) = self.config.custom_ramp();
            let lo = self.hex_picker(
                lo,
                |this, c, _, _| {
                    if let Some(c) = c {
                        this.config.gradient_lo = palette::to_hex(c);
                    }
                },
                window,
                cx,
            );
            let hi = self.hex_picker(
                hi,
                |this, c, _, _| {
                    if let Some(c) = c {
                        this.config.gradient_hi = palette::to_hex(c);
                    }
                },
                window,
                cx,
            );
            self.ramp_pickers = Some([lo, hi]);
        }
        if self.config.split_bars && self.side_pickers.is_none() {
            let [played, unplayed] = self.config.side_colors();
            let played = self.hex_picker(
                played,
                |this, c, window, cx| this.side_edited(0, c, window, cx),
                window,
                cx,
            );
            let unplayed = self.hex_picker(
                unplayed,
                |this, c, window, cx| this.side_edited(1, c, window, cx),
                window,
                cx,
            );
            self.side_pickers = Some([played, unplayed]);
        }

        if let Some(pickers) = self.side_pickers.clone() {
            let colors = self.config.side_colors();
            for (side, value) in self.config.side_values().into_iter().enumerate() {
                let color = colors[side];
                if linked_role(value).is_some()
                    && pickers[side].read(cx).value() != Some(color.into())
                {
                    pickers[side].update(cx, |picker, cx| picker.set_value(color, window, cx));
                }
            }
        }
        let split = self.config.split_bars;
        let (bar_w, gap) = self.config.bars();
        let live_secs = self.config.live_secs();

        let mode = self.config.live;
        let motion_error = self.motion().error.clone();
        let motion_input = self.motion_input(window, cx);

        PageBody::new()
            .section(Section::bare(q, |rows| {
                rows.keyed(
                    "waveform-bar-width",
                    &[],
                    settings_ui::scalar(
                        &self.bar_w_scrub,
                        &self.value_edit,
                        bar_w,
                        settings_ui::span(BAR_W_MIN, BAR_W_MAX, " px"),
                        Self::set_bar_width,
                        cx,
                    ),
                )
                .keyed(
                    "waveform-bar-gap",
                    &[],
                    settings_ui::scalar(
                        &self.gap_scrub,
                        &self.value_edit,
                        gap,
                        settings_ui::span(0., BAR_GAP_MAX, " px"),
                        Self::set_bar_gap,
                        cx,
                    ),
                )
                .keyed(
                    "waveform-outline",
                    &[],
                    toggle(
                        self.config.outline,
                        |this: &mut Self, on, cx| {
                            this.config.outline = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "waveform-loudness",
                    &[],
                    toggle(
                        self.config.loudness,
                        |this: &mut Self, on, cx| {
                            this.config.loudness = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "waveform-shade-played",
                    &[],
                    toggle(
                        self.config.shade_played,
                        |this: &mut Self, on, cx| {
                            this.config.shade_played = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "waveform-split-bars",
                    &[],
                    toggle(
                        split,
                        |this: &mut Self, on, cx| {
                            this.config.split_bars = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .when_some(
                    split.then(|| self.side_pickers.clone()).flatten(),
                    |rows, [played, unplayed]| {
                        rows.keyed(
                            "waveform-played-bars",
                            &[],
                            self.side_control(0, &played, cx),
                        )
                        .keyed(
                            "waveform-unplayed-bars",
                            &[],
                            self.side_control(1, &unplayed, cx),
                        )
                    },
                )
                .when(!split, |rows| {
                    rows.keyed(
                        "waveform-gradient-mode",
                        &[],
                        choices_shared(
                            &gradient_choices(),
                            self.config.gradient,
                            |this: &mut Self, gradient, cx| {
                                this.config.gradient = gradient;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                    .when_some(
                        (self.config.gradient == Gradient::Custom)
                            .then(|| self.ramp_pickers.clone())
                            .flatten(),
                        |rows, [lo, hi]| {
                            rows.keyed(
                                "spectrum-gradient-base-color",
                                &[],
                                ColorPicker::new(&lo).small(),
                            )
                            .keyed(
                                "spectrum-gradient-tip-color",
                                &[],
                                ColorPicker::new(&hi).small(),
                            )
                        },
                    )
                })
                .keyed(
                    "waveform-split-channels",
                    &[],
                    toggle(
                        self.config.split_channels,
                        |this: &mut Self, on, cx| {
                            this.config.split_channels = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "waveform-scrobble-marker",
                    &[],
                    toggle(
                        self.config.scrobble_marker,
                        |this: &mut Self, on, cx| {
                            this.config.scrobble_marker = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "waveform-bookmarks",
                    &[],
                    toggle(
                        self.config.bookmarks,
                        |this: &mut Self, on, cx| {
                            this.config.bookmarks = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
            }))
            .section(Section::new(
                q,
                icons::AUDIO_WAVEFORM,
                rox_i18n::t!("waveform-section-live"),
                None,
                |rows| {
                    rows.keyed(
                        "waveform-live-mode",
                        &[],
                        choices_shared(
                            &live_mode_choices(),
                            mode,
                            |this: &mut Self, mode, cx| {
                                this.config.live = mode;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                    .when(mode == LiveMode::Trace, |rows| {
                        rows.keyed(
                            "waveform-live-window",
                            &[],
                            settings_ui::scalar(
                                &self.live_scrub,
                                &self.value_edit,
                                live_secs,
                                settings_ui::span(LIVE_SECS_MIN, LIVE_SECS_MAX, "s").hard(),
                                Self::set_live_secs,
                                cx,
                            ),
                        )
                    })
                    .when(mode == LiveMode::Motion, |rows| {
                        let field = div()
                            .flex()
                            .flex_col()
                            .gap(tokens::SPACE_XS)
                            .child(Input::new(&motion_input).small())
                            .when_some(motion_error, |d, error| {
                                let line =
                                    rox_i18n::t!("waveform-live-expression-error", reason = error);

                                d.child(div().text_xs().text_color(palette::tone_bad()).child(line))
                            });

                        rows.described(
                            &rox_i18n::t!("waveform-live-expression"),
                            &rox_i18n::t!("waveform-live-expression.description"),
                            &[],
                            || {
                                panel::setting_block(
                                    rox_i18n::t!("waveform-live-expression"),
                                    Some(rox_i18n::t!("waveform-live-expression.description")),
                                    Some(
                                        settings_ui::small_button(
                                            rox_i18n::t!("panel-reset"),
                                            icons::REFRESH_CW,
                                            self.config.live_motion() == LIVE_MOTION_DEFAULT,
                                            cx.listener(|this, _, window, cx| {
                                                this.reset_live_motion(window, cx)
                                            }),
                                        )
                                        .into_any_element(),
                                    ),
                                    field,
                                )
                                .into_any_element()
                            },
                        )
                    })
                },
            ))
    }
}
