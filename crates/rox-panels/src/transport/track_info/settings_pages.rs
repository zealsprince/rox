use rox_panel_api::piece_actions::ActionSlots;

use super::*;

impl PanelSettings for TrackInfoPanel {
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
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageBody {
        let item_rows = editor_rows(&self.config.items);
        self.scale_scrubs
            .resize_with(item_rows.len(), ScrubState::default);
        let editor = panel::arrange_rows_editor_with_actions(
            "track-info-items",
            ITEMS,
            &item_rows,
            None,
            ActionSlots {
                slot: InfoPiece::action_slot,
                actions: |this: &mut Self| &mut this.config.piece_actions,
                window: |this| this.window,
            },
            &self.config.piece_actions,
            |this: &mut Self, rows, cx| {
                let items = rows.join(&InfoPiece::Break);

                if scrobble_styles(&items) != scrobble_styles(&this.config.items) {
                    this.reset_marquees();
                }
                this.config.items = items;
                cx.notify();
            },
            cx,
        );

        PageBody::new().section(Section::bare(q, |rows| {
            let rows = align_rows(
                rows,
                self.config.align,
                |this: &mut Self, align, cx| {
                    this.config.align = align;
                    cx.notify();
                },
                cx,
            );

            let rows = rows.block("transport-pieces", &["pieces", "order", "layout"], editor);

            let rows = rows.when_some(self.scrobbles_blocked(cx), |rows, why| {
                rows.custom(&["scrobbles", "last.fm", "count"], || {
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(why)
                        .into_any_element()
                })
            });

            let mut rows = rows.keyed(
                "track-info-color-output-chip",
                &["color", "warning", "resample", "fallback"],
                panel::toggle(
                    self.config.output_tint,
                    |this: &mut Self, on, cx| {
                        this.config.output_tint = on;
                        cx.notify();
                    },
                    cx,
                ),
            );

            for ix in 0..item_rows.len() {
                let label = if item_rows.len() == 1 {
                    rox_i18n::t!("track-info-text-size").to_string()
                } else {
                    rox_i18n::t!("track-info-row-size", number = (ix + 1) as u64).to_string()
                };
                let scale = self.config.scales.get(ix).copied().unwrap_or(1.0).clamp(
                    ROW_SCALE_MIN,
                    settings_ui::ceiling(ROW_SCALE_MIN, ROW_SCALE_MAX),
                );
                rows = rows.row_dyn(
                    &[],
                    label,
                    None,
                    settings_ui::scalar(
                        &self.scale_scrubs[ix],
                        &self.value_edit,
                        scale * 100.0,
                        settings_ui::span(ROW_SCALE_MIN * 100.0, ROW_SCALE_MAX * 100.0, "%"),
                        move |this: &mut Self, percent, cx| {
                            if this.config.scales.len() <= ix {
                                this.config.scales.resize(ix + 1, 1.0);
                            }
                            this.config.scales[ix] = percent / 100.0;
                            cx.notify();
                        },
                        cx,
                    ),
                );
            }
            rows
        }))
    }

    fn behavior_section(
        &mut self,
        q: &Query,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Section> {
        let speed = self.config.marquee_speed.clamp(
            MARQUEE_SPEED_MIN,
            settings_ui::ceiling(MARQUEE_SPEED_MIN, MARQUEE_SPEED_MAX),
        );
        let delay = self.config.marquee_delay.clamp(
            MARQUEE_DELAY_MIN,
            settings_ui::ceiling(MARQUEE_DELAY_MIN, MARQUEE_DELAY_MAX),
        );
        let dwell = self.config.swap_secs.clamp(
            SWAP_SECS_MIN,
            settings_ui::ceiling(SWAP_SECS_MIN, SWAP_SECS_MAX),
        );
        let marquee = self.config.marquee;
        let swap = self.config.swap;

        vec![Section::bare(q, |rows| {
            let rows = rows.keyed(
                "track-info-marquee",
                &["crawl", "scroll", "loop", "overflow"],
                panel::choices_shared(
                    &[
                        (rox_i18n::t!("panel-size-off"), MarqueeMode::Off),
                        (
                            rox_i18n::t!("track-info-overflow-scroll"),
                            MarqueeMode::Scroll,
                        ),
                        (rox_i18n::t!("track-info-overflow-loop"), MarqueeMode::Loop),
                    ],
                    self.config.marquee,
                    |this: &mut Self, mode, cx| {
                        this.config.marquee = mode;
                        this.reset_marquees();
                        cx.notify();
                    },
                    cx,
                ),
            );

            let rows = rows.when(marquee != MarqueeMode::Off, |rows| {
                rows.keyed(
                    "track-info-speed",
                    &["crawl", "pace"],
                    settings_ui::scalar(
                        &self.speed_scrub,
                        &self.value_edit,
                        speed,
                        settings_ui::span(MARQUEE_SPEED_MIN, MARQUEE_SPEED_MAX, " px/s"),
                        Self::set_marquee_speed,
                        cx,
                    ),
                )
            });

            let rows = rows.when(marquee == MarqueeMode::Scroll, |rows| {
                rows.keyed(
                    "track-info-delay",
                    &["rest", "pause", "wait"],
                    settings_ui::scalar(
                        &self.delay_scrub,
                        &self.value_edit,
                        delay,
                        settings_ui::span(MARQUEE_DELAY_MIN, MARQUEE_DELAY_MAX, " s").decimals(1),
                        Self::set_marquee_delay,
                        cx,
                    ),
                )
            });

            let rows = rows.keyed(
                "track-info-cycle-rows",
                &["cycle", "fade", "swap"],
                panel::toggle(
                    self.config.swap,
                    |this: &mut Self, swap, cx| {
                        this.config.swap = swap;
                        this.reset_marquees();
                        cx.notify();
                    },
                    cx,
                ),
            );

            rows.when(swap, |rows| {
                rows.keyed(
                    "track-info-cycle-every",
                    &["duration", "dwell"],
                    settings_ui::scalar(
                        &self.swap_scrub,
                        &self.value_edit,
                        dwell,
                        settings_ui::span(SWAP_SECS_MIN, SWAP_SECS_MAX, " s"),
                        Self::set_swap_secs,
                        cx,
                    ),
                )
            })
        })]
    }
}
