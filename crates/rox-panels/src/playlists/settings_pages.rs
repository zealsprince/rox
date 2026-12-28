use super::*;

impl PanelSettings for PlaylistsPanel {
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
        &[("View", icons::ROWS_3)]
    }

    fn page_body(
        &mut self,
        _page: &'static str,
        q: &Query,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageBody {
        PageBody::new().section(Section::bare(q, |rows| {
            rows.described(
                &rox_i18n::t!("library-columns"),
                &rox_i18n::t!("playlists-columns"),
                &["columns", "fields"],
                || {
                    panel::setting_block(
                        rox_i18n::t!("library-columns"),
                        Some(rox_i18n::t!("playlists-columns")),
                        None,
                        track_columns::checklist(&columns(), self, cx),
                    )
                    .into_any_element()
                },
            )
            .row(
                rox_i18n::t!("panel-headings"),
                Some(rox_i18n::t!("playlists-headings")),
                panel::choices_shared(
                    &[
                        (rox_i18n::t!("headers-off"), Headers::Off),
                        (rox_i18n::t!("headers-compact"), Headers::Compact),
                        (rox_i18n::t!("headers-expanded"), Headers::Expanded),
                    ],
                    self.config.headers,
                    |this: &mut Self, headers, cx| this.set_headers(headers, cx),
                    cx,
                ),
            )
        }))
    }

    fn behavior_section(
        &mut self,
        q: &Query,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Section> {
        let search = Section::new(
            q,
            icons::SEARCH,
            rox_i18n::t!("query-search"),
            None,
            |rows| {
                crate::query::shared_query::search_rows(
                    rows,
                    self.config.search,
                    |this: &mut Self, on, cx| this.set_search(on, cx),
                    self.config.query_source,
                    |this: &mut Self, source, cx| this.pick_query_source(source, cx),
                    cx,
                )
            },
        );

        let tracking = Section::new(
            q,
            icons::LOCATE,
            rox_i18n::t!("tracking-title"),
            None,
            |rows| {
                panel::tracking_rows(
                    rows,
                    self.follow_playing,
                    rox_i18n::t!("library-follow-description"),
                    |this: &mut Self, on, cx| {
                        this.follow_playing = on;

                        if on {
                            this.follow_playing(cx);
                        }
                        this.restyle(cx);
                    },
                    self.resume_playing,
                    rox_i18n::t!("library-resume-description"),
                    |this: &mut Self, on, cx| {
                        this.resume_playing = on;
                        this.restyle(cx);
                    },
                    self.smooth_follow,
                    rox_i18n::t!("library-smooth-description"),
                    |this: &mut Self, on, cx| {
                        this.smooth_follow = on;
                        this.restyle(cx);
                    },
                    cx,
                )
            },
        );

        vec![search, tracking]
    }

    fn appearance_section(
        &mut self,
        q: &Query,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Section> {
        let rows = Section::new(
            q,
            icons::ROWS_3,
            rox_i18n::t!("library-section-rows"),
            None,
            |rows| self.rows_rows(rows, cx),
        );

        let headers = Section::new(
            q,
            icons::PANEL_TOP,
            rox_i18n::t!("library-headers"),
            None,
            |rows| self.headings_rows(rows, cx),
        );

        let art = Section::new(
            q,
            icons::IMAGE,
            rox_i18n::t!("head-piece-art"),
            None,
            |rows| self.art_rows(rows, cx),
        );

        vec![rows, headers, art]
    }
}

impl PlaylistsPanel {
    fn restyle(&mut self, cx: &mut Context<Self>) {
        self.request_layout_save(cx);
        cx.notify();
    }

    fn rows_rows<'a>(&mut self, rows: Rows<'a>, cx: &mut Context<Self>) -> Rows<'a> {
        let (row_height, row_spacing) = (self.row_height, self.row_spacing);
        rows.keyed(
            "library-row-height",
            &[],
            settings_ui::scalar(
                &self.row_scrub,
                &self.value_edit,
                row_height,
                settings_ui::span(ROW_HEIGHT_MIN, ROW_HEIGHT_MAX, " px"),
                |this: &mut Self, value, cx| {
                    this.row_height = value;
                    this.restyle(cx);
                },
                cx,
            ),
        )
        .keyed(
            "library-row-spacing",
            &[],
            settings_ui::scalar(
                &self.row_spacing_scrub,
                &self.value_edit,
                row_spacing,
                settings_ui::span(0., ROW_SPACING_MAX, " px"),
                |this: &mut Self, value, cx| {
                    this.row_spacing = value;
                    this.restyle(cx);
                },
                cx,
            ),
        )
        .keyed(
            "library-stripes",
            &[],
            panel::toggle(
                self.stripes,
                |this: &mut Self, on, cx| {
                    this.stripes = on;
                    this.restyle(cx);
                },
                cx,
            ),
        )
        .keyed(
            "library-row-borders",
            &[],
            panel::toggle(
                self.row_borders,
                |this: &mut Self, on, cx| {
                    this.row_borders = on;
                    this.restyle(cx);
                },
                cx,
            ),
        )
        .keyed(
            "library-compact-plays",
            &[],
            panel::toggle(
                self.compact_plays,
                |this: &mut Self, on, cx| {
                    this.compact_plays = on;
                    this.restyle(cx);
                },
                cx,
            ),
        )
        .keyed(
            "source-icon",
            &["server", "plugin", "origin", "title"],
            panel::toggle(
                self.config.source_icon,
                |this: &mut Self, on, cx| {
                    this.config.source_icon = on;
                    this.restyle(cx);
                },
                cx,
            ),
        )
    }

    fn headings_rows<'a>(&mut self, rows: Rows<'a>, cx: &mut Context<Self>) -> Rows<'a> {
        let expanded = self.config.headers == Headers::Expanded;
        let (head_height, head_text) = (self.head_height, self.head_text);
        let (gap_above, gap_below) = (self.header_gap_above, self.header_gap_below);
        rows.row(
            rox_i18n::t!("library-line-height"),
            Some(rox_i18n::t!("playlists-line-height-description")),
            settings_ui::scalar(
                &self.head_scrub,
                &self.value_edit,
                head_height,
                settings_ui::span(ROW_HEIGHT_MIN, HEAD_HEIGHT_MAX, " px"),
                |this: &mut Self, value, cx| {
                    this.head_height = value;
                    this.restyle(cx);
                },
                cx,
            ),
        )
        .keyed(
            "library-text-size",
            &[],
            settings_ui::scalar(
                &self.head_text_scrub,
                &self.value_edit,
                head_text,
                settings_ui::span(HEAD_TEXT_MIN, HEAD_TEXT_MAX, " px"),
                |this: &mut Self, value, cx| {
                    this.head_text = value;
                    this.restyle(cx);
                },
                cx,
            ),
        )
        .keyed(
            "library-flush-background",
            &[],
            panel::toggle(
                self.header_flush,
                |this: &mut Self, on, cx| {
                    this.header_flush = on;
                    this.restyle(cx);
                },
                cx,
            ),
        )
        .keyed(
            "library-gap-above",
            &[],
            settings_ui::scalar(
                &self.header_gap_above_scrub,
                &self.value_edit,
                gap_above,
                settings_ui::span(0., HEAD_GAP_MAX, " px"),
                |this: &mut Self, value, cx| {
                    this.header_gap_above = value;
                    this.restyle(cx);
                },
                cx,
            ),
        )
        .keyed(
            "library-gap-below",
            &[],
            settings_ui::scalar(
                &self.header_gap_below_scrub,
                &self.value_edit,
                gap_below,
                settings_ui::span(0., HEAD_GAP_MAX, " px"),
                |this: &mut Self, value, cx| {
                    this.header_gap_below = value;
                    this.restyle(cx);
                },
                cx,
            ),
        )
        .when(!expanded, |rows| {
            rows.block(
                "library-header-row",
                &[],
                panel::arrange_editor(
                    "playlists-head-compact",
                    group_head::PIECES,
                    &self.header_compact,
                    |this: &mut Self, items, cx| {
                        this.header_compact = items;
                        this.restyle(cx);
                    },
                    cx,
                ),
            )
        })
        .when(expanded, |rows| {
            rows.described(
                &rox_i18n::t!("playlists-name-line"),
                &rox_i18n::t!("playlists-name-line-description"),
                &[],
                || {
                    panel::setting_block(
                        rox_i18n::t!("playlists-name-line"),
                        Some(rox_i18n::t!("playlists-name-line-description")),
                        None,
                        panel::arrange_editor(
                            "playlists-head-name",
                            group_head::PIECES,
                            &self.header_name_line,
                            |this: &mut Self, items, cx| {
                                this.header_name_line = items;
                                this.restyle(cx);
                            },
                            cx,
                        ),
                    )
                    .into_any_element()
                },
            )
            .described(
                &rox_i18n::t!("playlists-meta-line"),
                &rox_i18n::t!("playlists-meta-line-description"),
                &[],
                || {
                    panel::setting_block(
                        rox_i18n::t!("playlists-meta-line"),
                        Some(rox_i18n::t!("playlists-meta-line-description")),
                        None,
                        panel::arrange_editor(
                            "playlists-head-meta",
                            group_head::PIECES,
                            &self.header_meta_line,
                            |this: &mut Self, items, cx| {
                                this.header_meta_line = items;
                                this.restyle(cx);
                            },
                            cx,
                        ),
                    )
                    .into_any_element()
                },
            )
        })
    }

    fn art_rows<'a>(&mut self, rows: Rows<'a>, cx: &mut Context<Self>) -> Rows<'a> {
        let (rounding, margin) = (self.art_rounding, self.art_margin);
        rows.row(
            rox_i18n::t!("head-piece-art"),
            Some(rox_i18n::t!("playlists-art-description")),
            panel::toggle(
                self.header_art,
                |this: &mut Self, on, cx| {
                    this.header_art = on;
                    this.restyle(cx);
                },
                cx,
            ),
        )
        .keyed(
            "library-art-rounding",
            &[],
            settings_ui::scalar(
                &self.art_scrub,
                &self.value_edit,
                rounding,
                settings_ui::span(0., ART_ROUNDING_MAX, " px"),
                |this: &mut Self, value, cx| {
                    this.art_rounding = value;
                    this.restyle(cx);
                },
                cx,
            ),
        )
        .keyed(
            "library-art-position",
            &[],
            panel::choices_shared(
                &[
                    (rox_i18n::t!("side-left"), ArtSide::Left),
                    (rox_i18n::t!("side-right"), ArtSide::Right),
                ],
                self.art_side,
                |this: &mut Self, side, cx| {
                    this.art_side = side;
                    this.restyle(cx);
                },
                cx,
            ),
        )
        .keyed(
            "library-art-margin",
            &[],
            settings_ui::scalar(
                &self.art_margin_scrub,
                &self.value_edit,
                margin,
                settings_ui::span(0., ART_MARGIN_MAX, " px"),
                |this: &mut Self, value, cx| {
                    this.art_margin = value;
                    this.restyle(cx);
                },
                cx,
            ),
        )
    }
}
