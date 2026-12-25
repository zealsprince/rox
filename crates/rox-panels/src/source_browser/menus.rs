use super::*;

impl SourceBrowserPanel {
    pub(super) fn picker(&self, cx: &mut Context<Self>) -> Div {
        let sources = plugins::live_sources();

        let body = div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(tokens::SPACE_SM)
            .p(tokens::SPACE_MD)
            .text_center()
            .child(div().text_lg().child(rox_i18n::t!("source-browser-pick")));

        if sources.is_empty() {
            return body.child(
                div()
                    .text_sm()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("source-browser-no-sources")),
            );
        }

        body.children(sources.into_iter().map(|(source, label)| {
            let chosen = source.clone();
            crate::settings::ui::small_button(
                SharedString::from(label),
                icons::GLOBE,
                false,
                cx.listener(move |this, _, _, cx| this.choose(chosen.clone(), cx)),
            )
        }))
    }

    pub(super) fn row_menu(
        &mut self,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        let Some(row) = self.menu_row else {
            return self.dropdown_menu(menu, window, cx);
        };

        let rows = match self.selected.contains(&row) {
            true => self.selected_rows(),
            false => vec![row],
        };
        let similar = (rows.len() == 1)
            .then(|| self.similar_item(row, cx))
            .flatten();
        let tracks = self.tracks_at(&rows);
        if tracks.is_empty() {
            let menu = self.node_items(menu, &rows, similar, cx).separator();
            let menu = match (rows.as_slice(), self.listing.entries.get(row)) {
                ([_], Some(Entry::Node { id, .. })) => {
                    panel::link_items(menu, self.source(), id.clone())
                }
                _ => menu,
            };

            let nodes: Vec<String> = rows
                .iter()
                .filter_map(|row| match self.listing.entries.get(*row) {
                    Some(Entry::Node { id, .. }) => Some(id.clone()),
                    _ => None,
                })
                .collect();
            let menu =
                plugin_actions::offer(menu, self.source(), "node", nodes, &self.listing.flags);

            return self.dropdown_menu(menu.separator(), window, cx);
        }

        let play_label = match tracks.len() {
            1 => rox_i18n::t!("source-browser-play"),
            n => rox_i18n::t!("source-browser-play-count", count = n as u64),
        };

        let ids: Option<Vec<i64>> = tracks
            .iter()
            .map(|track| self.ids.get(&track.key).copied())
            .collect();

        let single = (rows.len() == 1).then_some(row);
        let (panel, play_tracks) = (cx.entity().downgrade(), tracks.clone());
        let on_play = move |_: &mut Window, cx: &mut App| {
            let tracks = play_tracks.clone();
            panel
                .update(cx, |this, cx| match single {
                    Some(ix) => this.play_from(ix, cx),
                    None => this.play(tracks, None, this.listing.place.clone(), cx),
                })
                .ok();
        };

        cx.set_global(MenuOrigin(cx.entity().downgrade()));

        let go_to = match tracks.as_slice() {
            [track] => self.go_to_submenu(&track.key, window, cx),
            _ => None,
        };
        let add = self.library_item(&tracks, cx);

        let menu = match ids {
            Some(ids) => {
                let extras = panel::Extras {
                    after_next: similar,
                    go_to,
                    plugin: add.into_iter().collect(),
                    ..panel::Extras::default()
                };
                panel::track_actions_with(
                    menu,
                    self.state.clone(),
                    ids,
                    play_label,
                    extras,
                    window,
                    cx,
                    on_play,
                )
            }

            None => {
                let menu = self
                    .unpicked_menu(
                        menu,
                        tracks.clone(),
                        play_label,
                        on_play,
                        similar,
                        window,
                        cx,
                    )
                    .separator();
                let menu = match tracks.as_slice() {
                    [track] => panel::link_items(menu, self.source(), track.key.clone()),
                    _ => menu,
                };

                let keys = tracks.iter().map(|track| track.key.clone()).collect();
                let menu =
                    plugin_actions::offer(menu, self.source(), "track", keys, &self.listing.flags);

                menu.when_some(add, |menu, item| menu.item(item))
                    .separator()
                    .when_some(go_to, |menu, item| menu.item(item))
            }
        };

        self.dropdown_menu(menu.separator(), window, cx)
    }

    pub(super) fn keep_listed_go_to(&self, cx: &mut Context<Self>) {
        let listed: HashMap<String, GoTo> = self
            .listing
            .go_to
            .iter()
            .filter(|(key, _)| self.ids.contains_key(*key))
            .map(|(key, go_to)| (key.clone(), go_to.clone()))
            .collect();
        if listed.is_empty() {
            return;
        }

        let (db, source) = (
            self.state.library.read(cx).db_path(),
            self.source().to_string(),
        );
        cx.background_executor()
            .spawn(async move { plugins::keep_go_to(&db, &source, &listed) })
            .detach();
    }

    fn go_to_submenu(
        &self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<PopupMenuItem> {
        let go_to = self.listing.go_to.get(key)?;

        let here = self.listing.place.node().map(|crumb| crumb.id.as_str());
        let elsewhere = |target: &&Target| Some(target.id.as_str()) != here;
        let album = go_to.album.iter().find(elsewhere).cloned();
        let artists: Vec<Target> = go_to.artists.iter().filter(elsewhere).cloned().collect();

        if album.is_none() && artists.is_empty() {
            return None;
        }

        let panel = cx.entity().downgrade();
        let submenu = PopupMenu::build(window, cx, move |mut submenu, window, cx| {
            if let Some(album) = album {
                let label = rox_i18n::t!("source-browser-go-to-album");
                submenu = submenu.item(go_to_item(label, album, panel.clone()));
            }

            let label = rox_i18n::t!("source-browser-go-to-artist");
            match artists.as_slice() {
                [] => {}

                [artist] => {
                    submenu = submenu.item(go_to_item(label, artist.clone(), panel.clone()));
                }

                several => {
                    let several = several.to_vec();
                    let names = PopupMenu::build(window, cx, move |mut names, _, _| {
                        for artist in several {
                            let name = SharedString::from(artist.title.clone());
                            names = names.item(go_to_item(name, artist, panel.clone()));
                        }
                        names
                    });
                    submenu = submenu.item(
                        PopupMenuItem::submenu(label, names)
                            .icon(Icon::default().path(icons::USER)),
                    );
                }
            }

            submenu
        });

        Some(
            PopupMenuItem::submenu(rox_i18n::t!("source-browser-go-to"), submenu)
                .icon(Icon::default().path(icons::ARROW_RIGHT)),
        )
    }

    fn similar_item(&self, row: usize, cx: &mut Context<Self>) -> Option<PopupMenuItem> {
        if !plugins::has_radio(self.source()) {
            return None;
        }

        let (busy, title) = match self.listing.entries.get(row)? {
            Entry::Track(track) => (track.key.clone(), track.title.clone()),
            Entry::Node { id, title, .. } => (id.clone(), title.clone()),
            Entry::Section { .. } => return None,
        };

        let panel = cx.entity().downgrade();
        Some(
            PopupMenuItem::new(rox_i18n::t!("library-play-similar"))
                .icon(Icon::default().path(icons::RADIO))
                .on_click(move |_, window, cx| {
                    let (busy, title) = (busy.clone(), title.clone());
                    let origin = window.window_handle();
                    panel
                        .update(cx, |this, cx| {
                            let seed = match this.listing.entries.get(row) {
                                Some(Entry::Track(track)) => {
                                    RadioSeed::Track(Box::new(track.clone()))
                                }
                                _ => RadioSeed::Node(busy.clone()),
                            };
                            this.play_similar(seed, busy, title, origin, cx)
                        })
                        .ok();
                }),
        )
    }

    fn node_items(
        &self,
        menu: PopupMenu,
        rows: &[usize],
        similar: Option<PopupMenuItem>,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        let nodes: Vec<String> = rows
            .iter()
            .filter_map(|&ix| match self.listing.entries.get(ix) {
                Some(Entry::Node { id, .. }) => Some(id.clone()),
                _ => None,
            })
            .collect();
        if nodes.len() != 1 {
            return menu;
        }

        let node = nodes[0].clone();
        let panel = cx.entity().downgrade();
        let item = |label: SharedString, icon: &'static str, how: NodePlay| {
            let (panel, node) = (panel.clone(), node.clone());
            PopupMenuItem::new(label)
                .icon(Icon::default().path(icon))
                .on_click(move |_, _, cx| {
                    let node = node.clone();
                    panel
                        .update(cx, |this, cx| this.play_node(node, how, cx))
                        .ok();
                })
        };

        menu.item(item(
            rox_i18n::t!("source-browser-play"),
            icons::PLAY,
            NodePlay::Play,
        ))
        .item(item(
            rox_i18n::t!("panel-play-next"),
            icons::SKIP_FORWARD,
            NodePlay::Next,
        ))
        .when_some(similar, |menu, item| menu.item(item))
        .item(item(
            rox_i18n::t!("panel-add-to-queue"),
            icons::LIST_MUSIC,
            NodePlay::Queue,
        ))
    }

    fn library_item(
        &self,
        tracks: &[PluginTrack],
        cx: &mut Context<Self>,
    ) -> Option<PopupMenuItem> {
        let library = self.state.library.read(cx);
        let missing: Vec<PluginTrack> = tracks
            .iter()
            .filter(|track| {
                !self
                    .ids
                    .get(&track.key)
                    .is_some_and(|id| library.in_library(*id))
            })
            .cloned()
            .collect();
        if missing.is_empty() {
            return None;
        }

        let panel = cx.entity().downgrade();
        Some(
            PopupMenuItem::new(rox_i18n::t!("source-browser-add-to-library"))
                .icon(Icon::default().path(icons::PLUS))
                .on_click(move |_, _, cx| {
                    let tracks = missing.clone();
                    panel.update(cx, |this, cx| this.save(tracks, cx)).ok();
                }),
        )
    }

    pub(super) fn save(&mut self, tracks: Vec<PluginTrack>, cx: &mut Context<Self>) {
        self.failure = None;
        let task = plugins::save(self.state.library.clone(), self.source(), tracks, cx);
        self.after_write(task, "source-browser-save-failed", cx);
    }

    pub(super) fn unsave(&mut self, paths: Vec<String>, cx: &mut Context<Self>) {
        self.failure = None;
        let task = plugins::unsave(self.state.library.clone(), self.source(), paths, cx);
        self.after_write(task, "source-browser-unsave-failed", cx);
    }

    fn after_write<T: 'static>(
        &mut self,
        task: Task<Result<T, String>>,
        failed: &'static str,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(_) => this.resolve_ids(cx),
                    Err(e) => this.failure = Some((rox_i18n::t!(failed), e)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    #[allow(clippy::too_many_arguments)]
    fn unpicked_menu(
        &self,
        menu: PopupMenu,
        tracks: Vec<PluginTrack>,
        play_label: SharedString,
        on_play: impl Fn(&mut Window, &mut App) + 'static,
        similar: Option<PopupMenuItem>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        let panel = cx.entity().downgrade();

        let item = |label: SharedString,
                    icon: &'static str,
                    act: fn(&mut Self, Vec<PluginTrack>, &mut Context<Self>)| {
            let (panel, tracks) = (panel.clone(), tracks.clone());
            PopupMenuItem::new(label)
                .icon(Icon::default().path(icon))
                .on_click(move |_, _, cx| {
                    let tracks = tracks.clone();
                    panel.update(cx, |this, cx| act(this, tracks, cx)).ok();
                })
        };

        let menu = menu
            .item(
                PopupMenuItem::new(play_label)
                    .icon(Icon::default().path(icons::PLAY))
                    .on_click(move |_, window, cx| on_play(window, cx)),
            )
            .item(item(
                rox_i18n::t!("panel-play-next"),
                icons::SKIP_FORWARD,
                |this, tracks, cx| this.queue(tracks, true, cx),
            ))
            .when_some(similar, |menu, item| menu.item(item))
            .item(item(
                rox_i18n::t!("panel-add-to-queue"),
                icons::LIST_MUSIC,
                |this, tracks, cx| this.queue(tracks, false, cx),
            ));

        let with_ids: WithIds = Rc::new(move |then: Then, cx: &mut App| {
            let tracks = tracks.clone();
            panel
                .update(cx, |this, cx| {
                    let library = this.state.library.clone();
                    this.with_picked(
                        tracks,
                        None,
                        move |keys, cx| {
                            let ids = {
                                let library = library.read(cx);
                                keys.iter()
                                    .filter_map(|key| library.id_for_key(key))
                                    .collect()
                            };
                            then(ids, cx);
                        },
                        cx,
                    );
                })
                .ok();
        });

        panel::playlist_item_deferred(menu, self.state.clone(), with_ids, window, cx)
    }
}
