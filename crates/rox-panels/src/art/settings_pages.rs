use super::*;
use crate::reel;

impl PanelSettings for ArtPanel {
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

    fn behavior_section(
        &mut self,
        q: &Query,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Section> {
        let dim_playing = self.config.dim_playing;
        let desaturate_playing = self.config.desaturate_playing;

        let layout = Section::new(
            q,
            icons::COLUMNS_2,
            rox_i18n::t!("art-layout-section"),
            None,
            |rows| {
                rows.keyed(
                    "art-vertical-layout",
                    &["orientation", "column", "row"],
                    toggle(
                        self.config.vertical,
                        |this: &mut Self, on, cx| this.set_orientation(on, cx),
                        cx,
                    ),
                )
            },
        );

        let search = Section::new(
            q,
            icons::SEARCH,
            rox_i18n::t!("query-search"),
            None,
            |rows| {
                crate::query::shared_query::search_rows(
                    rows,
                    self.config.search,
                    |this: &mut Self, on, cx| {
                        this.config.search = on;

                        this.rebuild(cx);
                        this.refresh_title_bar(cx);
                    },
                    self.config.query_source,
                    |this: &mut Self, source, cx| this.pick_query_source(source, cx),
                    cx,
                )
            },
        );

        let sorting = rox_panel_api::order::section(self, q, window, cx);

        let tracking = Section::new(
            q,
            icons::LOCATE,
            rox_i18n::t!("tracking-title"),
            None,
            |rows| {
                panel::tracking_rows(
                    rows,
                    self.config.follow_playing,
                    rox_i18n::t!("art-follow-description"),
                    |this: &mut Self, on, cx| {
                        this.config.follow_playing = on;
                        if on {
                            this.follow_playing(cx);
                        }
                        cx.notify();
                    },
                    self.config.resume_playing,
                    rox_i18n::t!("art-resume-description"),
                    |this: &mut Self, on, cx| {
                        this.config.resume_playing = on;
                        cx.notify();
                    },
                    self.config.smooth_follow,
                    rox_i18n::t!("art-smooth-description"),
                    |this: &mut Self, on, cx| {
                        this.config.smooth_follow = on;
                        cx.notify();
                    },
                    cx,
                )
            },
        );

        let dimming = Section::new(
            q,
            icons::CONTRAST,
            rox_i18n::t!("grid-section-dimming"),
            None,
            |rows| {
                rows.row(
                    rox_i18n::t!("grid-dim-while-playing"),
                    Some(rox_i18n::t!("art-dim-while-playing")),
                    toggle(
                        self.config.dim_playing,
                        |this: &mut Self, on, cx| {
                            this.config.dim_playing = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .when(dim_playing, |rows| {
                    rows.keyed(
                        "grid-dim-amount",
                        &["fade", "brightness"],
                        settings_ui::scalar(
                            &self.dim_scrub,
                            &self.value_edit,
                            self.config.dim,
                            settings_ui::span(0., TILE_DIM_MAX, "%").hard(),
                            |this: &mut Self, value, cx| {
                                this.config.dim = value;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                })
                .row(
                    rox_i18n::t!("grid-desaturate"),
                    Some(rox_i18n::t!("art-desaturate")),
                    toggle(
                        self.config.desaturate_playing,
                        |this: &mut Self, on, cx| {
                            this.config.desaturate_playing = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .when(dim_playing || desaturate_playing, |rows| {
                    rows.row(
                        rox_i18n::t!("grid-always"),
                        Some(rox_i18n::t!("art-always")),
                        toggle(
                            self.config.dim_always,
                            |this: &mut Self, on, cx| {
                                this.config.dim_always = on;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                })
            },
        );

        vec![layout, search, sorting, tracking, dimming]
    }

    fn appearance_section(
        &mut self,
        q: &Query,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Section> {
        let rounding = self.config.rounding;
        let perspective = self.config.perspective;
        let disc_style = self.config.disc_style;
        let letters = self.config.letters;
        let axis = self.axis();
        let moves = self.config.moves;
        let lacks_ffmpeg = self.preview.read(cx).lacks_ffmpeg();
        vec![Section::new(
            q,
            icons::IMAGE,
            rox_i18n::t!("art-covers-section"),
            None,
            |rows| {
                rows.keyed(
                    "art-perspective",
                    &["3d", "tilt", "flat"],
                    toggle(
                        self.config.perspective,
                        |this: &mut Self, on, cx| {
                            this.config.perspective = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .when(perspective, |rows| {
                    rows.keyed(
                        "art-tilt",
                        &["angle", "turn", "degrees"],
                        settings_ui::scalar(
                            &self.tilt_scrub,
                            &self.value_edit,
                            self.config.tilt,
                            settings_ui::span(-TILT_MAX, TILT_MAX, "°").hard(),
                            |this: &mut Self, value, cx| {
                                this.config.tilt = value;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                })
                .keyed(
                    "art-fill-panel",
                    &["stretch", "edge", "clip"],
                    toggle(
                        self.config.fill,
                        |this: &mut Self, on, cx| {
                            this.config.fill = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "art-spacing",
                    &["gap", "shelf", "distance"],
                    settings_ui::scalar(
                        &self.spacing_scrub,
                        &self.value_edit,
                        self.config.spacing,
                        settings_ui::span(SHIFT_MIN, SHIFT_MAX, "%").hard(),
                        |this: &mut Self, value, cx| {
                            this.config.spacing = value;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "art-stride",
                    &["step", "gap", "shelf"],
                    settings_ui::scalar(
                        &self.stride_scrub,
                        &self.value_edit,
                        self.config.stride,
                        settings_ui::span(STEP_MIN, STEP_MAX, "%").hard(),
                        |this: &mut Self, value, cx| {
                            this.config.stride = value;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "art-recede",
                    &["depth", "fade", "distance"],
                    settings_ui::scalar(
                        &self.recede_scrub,
                        &self.value_edit,
                        self.config.recede,
                        settings_ui::span(0., 100., "%").hard(),
                        |this: &mut Self, value, cx| {
                            this.config.recede = value;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "art-visible",
                    &["count", "shelf", "neighbors"],
                    settings_ui::scalar(
                        &self.visible_scrub,
                        &self.value_edit,
                        self.config.visible as f32,
                        settings_ui::span(1., VIS_MAX, "").hard(),
                        |this: &mut Self, value, cx| {
                            this.config.visible = value.round().clamp(1., VIS_MAX) as u8;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed("art-disc-style", &["cd", "vinyl", "disc"], {
                    let styles: Vec<_> = discs::DISC_STYLES
                        .iter()
                        .map(|(key, style)| (rox_i18n::t!(*key), *style))
                        .collect();
                    panel::choices_shared(
                        &styles,
                        self.config.disc_style,
                        |this: &mut Self, style, cx| this.set_disc_style(style, cx),
                        cx,
                    )
                })
                .when(disc_style == DiscStyle::Off && !perspective, |rows| {
                    rows.row(
                        rox_i18n::t!("library-art-rounding"),
                        Some(rox_i18n::t!("grid-art-rounding-description")),
                        settings_ui::scalar(
                            &self.rounding_scrub,
                            &self.value_edit,
                            rounding,
                            settings_ui::span(0., TILE_ROUNDING_MAX, "%").hard(),
                            |this: &mut Self, value, cx| {
                                this.config.rounding = value;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                })
                .keyed(
                    "art-reflections",
                    &["mirror", "floor"],
                    toggle(
                        self.config.reflection,
                        |this: &mut Self, on, cx| {
                            this.config.reflection = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "art-shadows",
                    &["drop shadow"],
                    toggle(
                        self.config.shadow,
                        |this: &mut Self, on, cx| {
                            this.config.shadow = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "art-glow",
                    &["highlight", "bloom"],
                    toggle(
                        self.config.glow,
                        |this: &mut Self, on, cx| {
                            this.config.glow = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "art-label-position",
                    &["caption", "title", "name"],
                    panel::choices_shared(
                        &[
                            (rox_i18n::t!("valign-top"), LabelPos::Top),
                            (rox_i18n::t!("valign-middle"), LabelPos::Center),
                            (rox_i18n::t!("valign-bottom"), LabelPos::Bottom),
                            (rox_i18n::t!("arrange-hidden"), LabelPos::Hidden),
                        ],
                        self.config.label,
                        |this: &mut Self, pos, cx| {
                            this.config.label = pos;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "art-letter-rail",
                    &["alphabet", "letter", "index", "year"],
                    toggle(
                        self.config.letters,
                        |this: &mut Self, on, cx| {
                            this.config.letters = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .when(letters, |rows| {
                    let side_icons: &'static [(&'static str, LetterSide)] =
                        if axis == Axis::Horizontal {
                            &[
                                (icons::PANEL_TOP, LetterSide::Start),
                                (icons::PANEL_BOTTOM, LetterSide::End),
                            ]
                        } else {
                            &[
                                (icons::PANEL_LEFT, LetterSide::Start),
                                (icons::PANEL_RIGHT, LetterSide::End),
                            ]
                        };
                    rows.keyed(
                        "letter-rail-compact",
                        &["small", "narrow"],
                        toggle(
                            self.config.letters_compact,
                            |this: &mut Self, on, cx| {
                                this.config.letters_compact = on;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                    .keyed(
                        "letter-rail-side",
                        &["left", "right", "top", "bottom"],
                        panel::icon_choices(
                            side_icons,
                            self.config.letters_side,
                            |this: &mut Self, side, cx| {
                                this.config.letters_side = side;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                })
                // A disc turns the still.
                .when(disc_style == DiscStyle::Off, |rows| {
                    reel::setting_row(
                        rows,
                        rox_i18n::t!("art-animated"),
                        moves != Moves::Off && lacks_ffmpeg,
                        panel::choices_shared(
                            &[
                                (rox_i18n::t!("art-animated-off"), Moves::Off),
                                (rox_i18n::t!("art-animated-hover"), Moves::Hover),
                                (rox_i18n::t!("art-animated-always"), Moves::Always),
                            ],
                            moves,
                            |this: &mut Self, moves, cx| {
                                this.config.moves = moves;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                })
            },
        )]
    }
}
