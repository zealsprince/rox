use super::*;

impl PanelSettings for FolderTreePanel {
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
        &[("Content", icons::FOLDER)]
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
                "folder-tree-cover-art",
                &["cover", "folders", "songs", "both"],
                panel::choices_shared(
                    &[
                        (rox_i18n::t!("shader-pick-none"), CoverArt::None),
                        (rox_i18n::t!("folder-tree-cover-folders"), CoverArt::Folders),
                        (rox_i18n::t!("folder-tree-cover-songs"), CoverArt::Songs),
                        (rox_i18n::t!("choice-both"), CoverArt::Both),
                    ],
                    self.config.cover,
                    |this: &mut Self, cover, cx| this.set_cover(cover, cx),
                    cx,
                ),
            )
            .keyed(
                "folder-tree-song-order",
                &["sort", "order", "track", "number", "file", "name", "album"],
                panel::choices_shared(
                    &[
                        (
                            rox_i18n::t!("folder-tree-song-order-track"),
                            SongOrder::Track,
                        ),
                        (
                            rox_i18n::t!("folder-tree-song-order-filename"),
                            SongOrder::Filename,
                        ),
                    ],
                    self.config.song_order,
                    |this: &mut Self, order, cx| this.set_song_order(order, cx),
                    cx,
                ),
            )
            .row(
                rox_i18n::t!("library-stripes"),
                Some(rox_i18n::t!("folder-tree-stripes-description")),
                panel::toggle(
                    self.config.stripes,
                    |this: &mut Self, on, cx| {
                        this.config.stripes = on;
                        cx.notify();
                    },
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
        let tracking = Section::new(
            q,
            icons::LOCATE,
            rox_i18n::t!("tracking-title"),
            None,
            |rows| {
                panel::tracking_rows(
                    rows,
                    self.config.follow_playing,
                    rox_i18n::t!("folder-tree-follow-description"),
                    |this: &mut Self, on, cx| {
                        this.config.follow_playing = on;
                        if on {
                            this.follow_playing(cx);
                        }
                        cx.notify();
                    },
                    self.config.resume_playing,
                    rox_i18n::t!("folder-tree-resume-description"),
                    |this: &mut Self, on, cx| {
                        this.config.resume_playing = on;
                        cx.notify();
                    },
                    self.config.smooth_follow,
                    rox_i18n::t!("folder-tree-smooth-description"),
                    |this: &mut Self, on, cx| {
                        this.config.smooth_follow = on;
                        cx.notify();
                    },
                    cx,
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
                    |this: &mut Self, on, cx| this.set_search(on, cx),
                    self.config.query_source,
                    |this: &mut Self, source, cx| this.pick_query_source(source, cx),
                    cx,
                )
            },
        );

        let filter = Section::new(
            q,
            icons::FUNNEL,
            rox_i18n::t!("content-filter"),
            None,
            |rows| {
                rows.keyed(
                    "folder-tree-nonmatch-folders",
                    &["filter", "dim", "hide", "match"],
                    panel::choices_shared(
                        &[
                            (rox_i18n::t!("choice-dim"), FilterEffect::Dim),
                            (rox_i18n::t!("choice-hide"), FilterEffect::Hide),
                        ],
                        self.config.folders,
                        |this: &mut Self, effect, cx| this.set_folders(effect, cx),
                        cx,
                    ),
                )
                .keyed(
                    "folder-tree-nonmatch-songs",
                    &["filter", "dim", "hide", "match", "tracks"],
                    panel::choices_shared(
                        &[
                            (rox_i18n::t!("choice-dim"), FilterEffect::Dim),
                            (rox_i18n::t!("choice-hide"), FilterEffect::Hide),
                        ],
                        self.config.songs,
                        |this: &mut Self, effect, cx| this.set_songs(effect, cx),
                        cx,
                    ),
                )
            },
        );

        vec![tracking, search, filter]
    }
}
