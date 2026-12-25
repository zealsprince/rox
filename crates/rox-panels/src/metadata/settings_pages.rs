use super::*;

impl PanelSettings for MetadataPanel {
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
        &[("Content", icons::FILE_TEXT)]
    }

    fn page_body(
        &mut self,
        _page: &'static str,
        q: &Query,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageBody {
        let sheet = self.config.display == MetadataDisplay::Sheet;
        let cover = self.config.cover;
        let field_list = self.field_list(window, cx);
        PageBody::new().section(Section::bare(q, |rows| {
            let rows = rows.keyed(
                "metadata-source",
                &["playing", "selected", "library"],
                panel::choices_shared(
                    &[
                        (rox_i18n::t!("source-playing"), MetadataSource::Playing),
                        (rox_i18n::t!("source-selected"), MetadataSource::Selected),
                        (rox_i18n::t!("panel-title-library"), MetadataSource::Library),
                    ],
                    self.config.source,
                    |this: &mut Self, source, cx| {
                        this.config.source = source;
                        cx.notify();
                    },
                    cx,
                ),
            );

            let rows = valign_rows(
                rows,
                self.config.valign,
                |this: &mut Self, valign, cx| {
                    this.config.valign = valign;
                    cx.notify();
                },
                cx,
            );

            let rows = rows.keyed(
                "metadata-display",
                &["sheet", "table"],
                panel::choices_shared(
                    &[
                        (
                            rox_i18n::t!("metadata-display-sheet"),
                            MetadataDisplay::Sheet,
                        ),
                        (
                            rox_i18n::t!("metadata-display-table"),
                            MetadataDisplay::Table,
                        ),
                    ],
                    self.config.display,
                    |this: &mut Self, display, cx| {
                        this.config.display = display;
                        cx.notify();
                    },
                    cx,
                ),
            );

            let rows = rows.when(sheet, |rows| {
                align_rows(
                    rows,
                    self.config.align,
                    |this: &mut Self, align, cx| {
                        this.config.align = align;
                        cx.notify();
                    },
                    cx,
                )
            });

            let rows = rows.keyed(
                "metadata-cover-background",
                &["cover", "art", "background"],
                panel::toggle(
                    self.config.cover,
                    |this: &mut Self, on, cx| {
                        this.config.cover = on;
                        cx.notify();
                    },
                    cx,
                ),
            );

            let rows = rows.when(cover, |rows| {
                rows.keyed(
                    "metadata-cover-opacity",
                    &["opacity", "fade"],
                    settings_ui::scalar(
                        &self.cover_scrub,
                        &self.value_edit,
                        self.config.cover_opacity,
                        settings_ui::span(0., 100., "%").hard(),
                        |this: &mut Self, value, cx| {
                            this.config.cover_opacity = value;
                            cx.notify();
                        },
                        cx,
                    ),
                )
            });

            let rows = rows.keyed(
                "metadata-hide-empty",
                &["empty", "blank", "n/a"],
                panel::toggle(
                    self.config.hide_empty,
                    |this: &mut Self, on, cx| {
                        this.config.hide_empty = on;
                        cx.notify();
                    },
                    cx,
                ),
            );

            let rows = rows.keyed(
                "metadata-always-edit",
                &["edit", "tag", "write", "save"],
                panel::toggle(
                    self.config.always_edit,
                    |this: &mut Self, on, cx| {
                        this.config.always_edit = on;
                        cx.notify();
                    },
                    cx,
                ),
            );

            rows.block("metadata-fields", &["fields", "tags", "custom"], field_list)
        }))
    }

    fn appearance_section(
        &mut self,
        q: &Query,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Section> {
        if self.config.display != MetadataDisplay::Table {
            return Vec::new();
        }
        vec![Section::new(
            q,
            icons::ROWS_3,
            rox_i18n::t!("library-section-rows"),
            None,
            |rows| {
                rows.row(
                    rox_i18n::t!("library-stripes"),
                    Some(rox_i18n::t!("metadata-stripes-description")),
                    panel::toggle(
                        self.config.stripes,
                        |this: &mut Self, on, cx| {
                            this.config.stripes = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .row(
                    rox_i18n::t!("library-row-borders"),
                    Some(rox_i18n::t!("metadata-row-borders-description")),
                    panel::toggle(
                        self.config.row_borders,
                        |this: &mut Self, on, cx| {
                            this.config.row_borders = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
            },
        )]
    }
}
