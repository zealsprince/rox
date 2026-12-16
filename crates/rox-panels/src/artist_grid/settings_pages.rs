use super::*;

impl PanelSettings for ArtistGridPanel {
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
        panel::refresh_tab_panel(&self.core.tab_panel, cx);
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
        PageBody::new().section(Section::bare(q, |rows| {
            rows.keyed(
                "grid-vertical-layout",
                &["orientation", "column", "row"],
                toggle(
                    self.config.vertical,
                    |this: &mut Self, on, cx| {
                        this.set_orientation(on, cx);
                    },
                    cx,
                ),
            )
        }))
    }

    fn behavior_section(
        &mut self,
        q: &Query,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Section> {
        let dim_playing = self.config.dim_playing;
        let desaturate_playing = self.config.desaturate_playing;

        let grouping = Section::new(
            q,
            icons::LAYERS,
            rox_i18n::t!("artist-grid-section-grouping"),
            None,
            |rows| {
                rows.keyed(
                    "artist-grid-group-mode",
                    &["album artist", "track artist", "credited"],
                    panel::choices_shared(
                        &[
                            (
                                rox_i18n::t!("filter-field-album-artist"),
                                ArtistGroup::AlbumArtist,
                            ),
                            (
                                rox_i18n::t!("artist-grid-track-artist"),
                                ArtistGroup::Artist,
                            ),
                        ],
                        self.config.group,
                        |this: &mut Self, group, cx| this.set_group(group, cx),
                        cx,
                    ),
                )
            },
        );

        let picking = Section::new(
            q,
            icons::FUNNEL,
            rox_i18n::t!("wall-section-picking"),
            None,
            |rows| {
                rows.keyed(
                    "artist-grid-pick-filters",
                    &["click", "narrow", "filter"],
                    toggle(
                        self.config.pick_filters,
                        |this: &mut Self, on, cx| {
                            this.config.pick_filters = on;

                            if on {
                                this.publish_picks(cx);
                            } else {
                                this.drop_artist_filter(cx);
                            }
                            this.rebuild(cx);
                        },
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
                        this.core.refresh_title_bar(cx);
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
                    rox_i18n::t!("artist-grid-follow-description"),
                    |this: &mut Self, on, cx| {
                        this.config.follow_playing = on;
                        if on {
                            this.follow_playing(cx);
                        }
                        cx.notify();
                    },
                    self.config.resume_playing,
                    rox_i18n::t!("artist-grid-resume-description"),
                    |this: &mut Self, on, cx| {
                        this.config.resume_playing = on;
                        cx.notify();
                    },
                    self.config.smooth_follow,
                    rox_i18n::t!("artist-grid-smooth-description"),
                    |this: &mut Self, on, cx| {
                        this.config.smooth_follow = on;
                        cx.notify();
                    },
                    cx,
                )
                .row(
                    rox_i18n::t!("tracking-select"),
                    Some(rox_i18n::t!("artist-grid-select-description")),
                    toggle(
                        self.config.select_playing,
                        |this: &mut Self, on, cx| {
                            this.config.select_playing = on;
                            this.core.select_due = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
            },
        );

        let dimming = Section::new(
            q,
            icons::CONTRAST,
            rox_i18n::t!("grid-section-dimming"),
            None,
            |rows| {
                rows.keyed(
                    "artist-grid-dim-while-playing",
                    &["dim", "fade"],
                    toggle(
                        self.config.dim_playing,
                        |this: &mut Self, on, cx| {
                            this.config.dim_playing = on;
                            this.core.dim_fading = true;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .when(dim_playing, |rows| {
                    rows.keyed(
                        "wall-dim-amount",
                        &["brightness"],
                        settings_ui::scalar(
                            &self.core.dim_scrub,
                            &self.core.value_edit,
                            self.config.dim,
                            settings_ui::span(0., TILE_DIM_MAX, "%").hard(),
                            |this: &mut Self, value, cx| {
                                this.config.dim = value;
                                this.core.dim_fading = true;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                })
                .keyed(
                    "artist-grid-desaturate",
                    &["grayscale", "color"],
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
                    rows.keyed(
                        "wall-dim-always",
                        &["idle", "nothing playing"],
                        toggle(
                            self.config.dim_always,
                            |this: &mut Self, on, cx| {
                                this.config.dim_always = on;
                                this.core.dim_fading = true;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                })
            },
        );

        vec![grouping, picking, search, sorting, tracking, dimming]
    }

    fn appearance_section(
        &mut self,
        q: &Query,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Section> {
        let rounding = self.config.rounding;
        let labels = self.config.labels;
        let letters = self.config.letters;
        let axis = self.axis();
        vec![Section::new(
            q,
            icons::LAYOUT_GRID,
            rox_i18n::t!("grid-section-tiles"),
            None,
            |rows| {
                rows.keyed(
                    "artist-grid-portraits",
                    &["photo", "headshot", "cover"],
                    toggle(
                        self.config.portraits,
                        |this: &mut Self, on, cx| {
                            this.config.portraits = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "artist-grid-show-names",
                    &["label", "caption"],
                    toggle(
                        self.config.labels,
                        |this: &mut Self, on, cx| {
                            this.config.labels = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .when(labels, |rows| {
                    rows.keyed(
                        "wall-name-alignment",
                        &["left", "center", "right"],
                        panel::icon_choices(
                            &[
                                (icons::ALIGN_LEFT, TitleAlign::Left),
                                (icons::ALIGN_CENTER, TitleAlign::Center),
                                (icons::ALIGN_RIGHT, TitleAlign::Right),
                            ],
                            self.config.label_align,
                            |this: &mut Self, align, cx| {
                                this.config.label_align = align;
                                cx.notify();
                            },
                            cx,
                        ),
                    )
                })
                .keyed(
                    "wall-show-counts",
                    &["albums", "tracks", "number"],
                    toggle(
                        self.config.counts,
                        |this: &mut Self, on, cx| {
                            this.config.counts = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "grid-letter-rail",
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
                .keyed(
                    "wall-tile-size",
                    &["size"],
                    settings_ui::scalar(
                        &self.core.tile_scrub,
                        &self.core.value_edit,
                        self.config.tile,
                        settings_ui::span(TILE_MIN, TILE_MAX, " px"),
                        |this: &mut Self, value, cx| {
                            this.config.tile = value;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "wall-gap",
                    &["spacing"],
                    settings_ui::scalar(
                        &self.core.gap_scrub,
                        &self.core.value_edit,
                        self.config.gap,
                        settings_ui::span(0., TILE_GAP_MAX, " px"),
                        |this: &mut Self, value, cx| {
                            this.config.gap = value;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "wall-rounding",
                    &["corners", "radius"],
                    settings_ui::scalar(
                        &self.core.rounding_scrub,
                        &self.core.value_edit,
                        rounding,
                        settings_ui::span(0., TILE_ROUNDING_MAX, "%").hard(),
                        |this: &mut Self, value, cx| {
                            this.config.rounding = value;
                            cx.notify();
                        },
                        cx,
                    ),
                )
            },
        )]
    }
}
