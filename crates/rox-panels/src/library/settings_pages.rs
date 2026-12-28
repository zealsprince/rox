use super::*;

impl panel::PanelSettings for LibraryPanel {
    fn state(&self) -> AppState {
        self.state.clone()
    }

    fn chrome(&self) -> &PanelChrome {
        &self.chrome
    }

    fn chrome_mut(&mut self) -> &mut PanelChrome {
        &mut self.chrome
    }

    fn set_custom_title(&mut self, title: Option<String>, cx: &mut Context<Self>) {
        self.chrome.title = title;
        panel::refresh_tab_panel(&self.tab_panel, cx);
        cx.notify();
    }

    fn pages(&self) -> &'static [(&'static str, &'static str)] {
        &[("Layout", icons::ALIGN_LEFT), ("View", icons::ROWS_3)]
    }

    fn behavior_section(
        &mut self,
        q: &Query,
        window: &mut Window,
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
                    self.show_search,
                    |this: &mut Self, on, cx| {
                        this.show_search = on;

                        this.refresh_view(cx);
                        cx.notify();
                        this.refresh_title_bar(cx);
                    },
                    self.query_source,
                    |this: &mut Self, source, cx| this.pick_query_source(source, cx),
                    cx,
                )
            },
        );

        let group_results = Section::bare(q, |rows| {
            rows.keyed(
                "library-group-search-results",
                &["search", "headers", "grouping"],
                panel::toggle(
                    self.group_search_results,
                    |this: &mut Self, on, cx| this.set_group_search_results(on, cx),
                    cx,
                ),
            )
        });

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
                        cx.notify();
                    },
                    self.resume_playing,
                    rox_i18n::t!("library-resume-description"),
                    |this: &mut Self, on, cx| {
                        this.resume_playing = on;
                        cx.notify();
                    },
                    self.smooth_follow,
                    rox_i18n::t!("library-smooth-description"),
                    |this: &mut Self, on, cx| {
                        this.smooth_follow = on;
                        cx.notify();
                    },
                    cx,
                )
                .row(
                    rox_i18n::t!("tracking-select"),
                    Some(rox_i18n::t!("library-select-description")),
                    panel::toggle(
                        self.select_playing,
                        |this: &mut Self, on, cx| {
                            this.select_playing = on;
                            this.select_due = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
            },
        );

        let sorting = rox_panel_api::order::titled(q, |rows| {
            rox_panel_api::order::page_rows(rows, self, window, cx).keyed(
                "library-sort-on-click",
                &["sort", "column", "header", "click"],
                panel::toggle(
                    self.sort_on_click,
                    |this: &mut Self, on, cx| this.set_sort_on_click(on, cx),
                    cx,
                ),
            )
        });

        vec![search, group_results, sorting, tracking]
    }

    fn page_body(
        &mut self,
        page: &'static str,
        q: &Query,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageBody {
        if page == "Layout" {
            return PageBody::new().section(self.layout_section(q, cx));
        }
        PageBody::new().section(Section::bare(q, |rows| {
            let rows = rows.described(
                &rox_i18n::t!("library-columns"),
                &rox_i18n::t!("library-columns.description"),
                &["fields", "table"],
                || {
                    panel::setting_block(
                        rox_i18n::t!("library-columns"),
                        Some(rox_i18n::t!("library-columns.description")),
                        Some(
                            settings_ui::small_button(
                                rox_i18n::t!("panel-reset"),
                                icons::REFRESH_CW,
                                false,
                                cx.listener(|this, _, _, cx| this.reset_columns(cx)),
                            )
                            .into_any_element(),
                        ),
                        self.column_checklist(cx),
                    )
                    .into_any_element()
                },
            );

            let rows = rows.keyed(
                "library-column-headers",
                &["header", "titles"],
                panel::toggle(
                    self.column_headers,
                    |this: &mut Self, on, cx| {
                        this.column_headers = on;
                        cx.notify();
                    },
                    cx,
                ),
            );

            rows.keyed(
                "library-compact-plays",
                &["plays", "count"],
                panel::toggle(
                    self.compact_plays,
                    |this: &mut Self, on, cx| this.set_compact_plays(on, cx),
                    cx,
                ),
            )
            .keyed(
                "source-icon",
                &["server", "plugin", "origin", "title"],
                panel::toggle(
                    self.source_icon,
                    |this: &mut Self, on, cx| this.set_source_icon(on, cx),
                    cx,
                ),
            )
        }))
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
            |rows| {
                rows.keyed(
                    "library-row-height",
                    &["size", "tall", "dense"],
                    settings_ui::scalar(
                        &self.row_scrub,
                        &self.value_edit,
                        self.row_height,
                        settings_ui::span(ROW_HEIGHT_MIN, ROW_HEIGHT_MAX, " px"),
                        Self::set_row_height,
                        cx,
                    ),
                )
                .keyed(
                    "library-row-spacing",
                    &["gap", "padding"],
                    settings_ui::scalar(
                        &self.row_spacing_scrub,
                        &self.value_edit,
                        self.row_spacing,
                        settings_ui::span(0., ROW_SPACING_MAX, " px"),
                        Self::set_row_spacing,
                        cx,
                    ),
                )
                .keyed(
                    "library-stripes",
                    &["zebra", "alternate", "background"],
                    panel::toggle(
                        self.stripes,
                        |this: &mut Self, on, cx| {
                            this.stripes = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "library-row-borders",
                    &["lines", "divider", "separator"],
                    panel::toggle(
                        self.row_borders,
                        |this: &mut Self, on, cx| {
                            this.row_borders = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
            },
        );

        let headers = Section::new(
            q,
            icons::PANEL_TOP,
            rox_i18n::t!("library-headers"),
            None,
            |rows| {
                rows.keyed(
                    "library-line-height",
                    &["header", "size", "tall", "art", "cover", "tile", "bigger"],
                    settings_ui::scalar(
                        &self.head_scrub,
                        &self.value_edit,
                        self.head_height,
                        settings_ui::span(ROW_HEIGHT_MIN, HEAD_HEIGHT_MAX, " px"),
                        Self::set_head_height,
                        cx,
                    ),
                )
                .keyed(
                    "library-text-size",
                    &["header", "font", "size"],
                    settings_ui::scalar(
                        &self.head_text_scrub,
                        &self.value_edit,
                        self.head_text,
                        settings_ui::span(HEAD_TEXT_MIN, HEAD_TEXT_MAX, " px"),
                        Self::set_head_text,
                        cx,
                    ),
                )
                .keyed(
                    "library-flush-background",
                    &["header", "fill", "background"],
                    panel::toggle(
                        self.header_flush,
                        |this: &mut Self, on, cx| {
                            this.header_flush = on;
                            this.table
                                .update(cx, |table, _| table.delegate_mut().header_flush = on);
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "library-gap-above",
                    &["header", "spacing", "margin"],
                    settings_ui::scalar(
                        &self.header_gap_above_scrub,
                        &self.value_edit,
                        self.header_gap_above,
                        settings_ui::span(0., HEAD_GAP_MAX, " px"),
                        Self::set_header_gap_above,
                        cx,
                    ),
                )
                .keyed(
                    "library-gap-below",
                    &["header", "spacing", "margin"],
                    settings_ui::scalar(
                        &self.header_gap_below_scrub,
                        &self.value_edit,
                        self.header_gap_below,
                        settings_ui::span(0., HEAD_GAP_MAX, " px"),
                        Self::set_header_gap_below,
                        cx,
                    ),
                )
            },
        );

        let art = Section::new(
            q,
            icons::IMAGE,
            rox_i18n::t!("head-piece-art"),
            None,
            |rows| {
                rows.row(
                    rox_i18n::t!("head-piece-art"),
                    Some(rox_i18n::t!("library-art-description")),
                    panel::toggle(
                        self.header_art,
                        |this: &mut Self, on, cx| {
                            this.header_art = on;
                            this.table
                                .update(cx, |table, _| table.delegate_mut().header_art = on);
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "library-art-rounding",
                    &["corner", "radius", "cover"],
                    settings_ui::scalar(
                        &self.art_scrub,
                        &self.value_edit,
                        self.art_rounding,
                        settings_ui::span(0., ART_ROUNDING_MAX, " px"),
                        |this: &mut Self, value, cx| {
                            this.art_rounding = value;
                            this.table
                                .update(cx, |table, _| table.delegate_mut().art_rounding = value);
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "library-art-position",
                    &["side", "left", "right", "cover"],
                    panel::choices_shared(
                        &[
                            (rox_i18n::t!("side-left"), ArtSide::Left),
                            (rox_i18n::t!("side-right"), ArtSide::Right),
                        ],
                        self.art_side,
                        |this: &mut Self, side, cx| this.set_art_side(side, cx),
                        cx,
                    ),
                )
                .keyed(
                    "library-art-margin",
                    &["spacing", "padding", "cover"],
                    settings_ui::scalar(
                        &self.art_margin_scrub,
                        &self.value_edit,
                        self.art_margin,
                        settings_ui::span(0., ART_MARGIN_MAX, " px"),
                        Self::set_art_margin,
                        cx,
                    ),
                )
                .keyed(
                    "library-circular-portraits",
                    &["artist", "round", "circle", "photo"],
                    panel::toggle(
                        self.portrait_circle,
                        |this: &mut Self, on, cx| {
                            this.portrait_circle = on;
                            this.table
                                .update(cx, |table, _| table.delegate_mut().portrait_circle = on);
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "library-genre-face",
                    &["genre", "tile", "mosaic", "gradient", "color"],
                    panel::choices_shared(
                        &[
                            (rox_i18n::t!("genre-face-mosaic"), TileFace::Mosaic),
                            (rox_i18n::t!("genre-face-tinted"), TileFace::Tinted),
                            (rox_i18n::t!("genre-face-gradient"), TileFace::Gradient),
                            (rox_i18n::t!("genre-face-color"), TileFace::Color),
                        ],
                        self.genre_face,
                        |this: &mut Self, face, cx| {
                            this.genre_face = face;
                            this.table
                                .update(cx, |table, _| table.delegate_mut().genre_face = face);
                            cx.notify();
                        },
                        cx,
                    ),
                )
            },
        );

        vec![rows, headers, art]
    }
}
