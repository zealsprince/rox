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
            rows.labelled(
                &rox_i18n::t!("library-columns"),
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
