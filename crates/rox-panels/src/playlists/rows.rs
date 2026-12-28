use gpui_component::Disableable as _;

use super::*;

/// A cut row until it's pasted.
pub(super) const CUT_OPACITY: f32 = 0.5;

impl PlaylistsPanel {
    pub(super) fn list_rows(
        &mut self,
        range: std::ops::Range<usize>,
        cx: &mut Context<Self>,
    ) -> Vec<Stateful<Div>> {
        let multi_drag = (self.selected.len() > 1).then(|| self.drag_members());
        range
            .filter_map(|ix| {
                Some(match self.rows.get(ix)? {
                    Row::Folder {
                        id,
                        name,
                        depth,
                        open,
                        tracks,
                    } => self.folder_row(ix, *id, name.clone(), *depth, *open, *tracks, cx),

                    Row::Head {
                        id,
                        name,
                        place,
                        tally,
                        expanded,
                        favourite,
                        smart,
                        reversed,
                        service,
                        ..
                    } => self.head_row(
                        ix,
                        *id,
                        name.clone(),
                        *place,
                        *tally,
                        *expanded,
                        *favourite,
                        *smart,
                        *reversed,
                        service.as_ref().map(|service| service.icon.clone()),
                        cx,
                    ),
                    Row::Album { group, place } => {
                        let (group, place) = (*group, *place);
                        let row = self.album_row(ix, group, cx);
                        let row = self.heading_menu(ix, row, cx);
                        self.nested(ix, place, row, cx)
                    }
                    Row::AlbumMeta { group, place } => {
                        let (group, place) = (*group, *place);
                        let row = self.album_meta_row(ix, group, cx);
                        let row = self.heading_menu(ix, row, cx);
                        self.nested(ix, place, row, cx)
                    }
                    Row::Track(t) => {
                        let selected = self.selected.contains(&t.member_id);
                        self.track_row(ix, t, selected, multi_drag.as_ref(), cx)
                    }
                })
            })
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn head_row(
        &self,
        ix: usize,
        id: i64,
        name: String,
        place: Place,
        tally: Tally,
        expanded: bool,
        favourite: bool,
        smart: bool,
        reversed: bool,
        service: Option<SharedString>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let chevron = if expanded {
            icons::CHEVRON_DOWN
        } else {
            icons::CHEVRON_RIGHT
        };
        let item = Item::Playlist(id);
        let row = div()
            .id(("playlist-head", ix))
            .w_full()
            .h(self.row_px())
            .text_size(rems(self.row_font_scale()))
            .pl(folders::indent(place.depth) + tokens::SPACE_SM)
            .pr(tokens::SPACE_SM)
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .cursor_pointer()
            .when(self.row_borders, |d| {
                d.border_b_1().border_color(palette::border())
            })
            .when(self.cursor_item() == Some(item), |d| {
                d.bg(palette::alpha(palette::accent(), 0x26))
            })
            .when(self.cut == Some(item), |d| d.opacity(CUT_OPACITY))
            .hover(|d| d.bg(palette::bg_control_hover()))
            .drag_over::<TrackDrag>(|style, _, _, _| {
                style.bg(palette::alpha(palette::accent(), 0x1a))
            })
            .drag_over::<PlayDrag>(|style, _, _, _| {
                style.bg(palette::alpha(palette::accent(), 0x1a))
            })
            .on_drop(cx.listener(move |this, drag: &TrackDrag, _, cx| {
                this.drop_on(drag, ix, cx);
            }))
            .on_drop(cx.listener(move |this, drag: &PlayDrag, _, cx| {
                this.drop_tracks(drag, ix, cx);
            }))
            // On the click, which a drag never ends in, so dragging a playlist doesn't fold it.
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(Row::Head { id, .. }) = this.rows.get(ix) {
                    let id = *id;
                    this.pick(Item::Playlist(id), cx);
                    this.toggle(id, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                    this.menu_row = Some(ix);
                    cx.notify();
                }),
            )
            .child(
                svg()
                    .path(chevron)
                    .size(px(14.))
                    .flex_none()
                    .text_color(palette::text_muted()),
            )
            .when(favourite, |d| {
                d.child(
                    svg()
                        .path(icons::HEART_FILLED)
                        .size(px(13.))
                        .flex_none()
                        .text_color(palette::accent()),
                )
            })
            .when(smart, |d| {
                d.child(
                    svg()
                        .path(icons::FUNNEL)
                        .size(px(13.))
                        .flex_none()
                        .text_color(palette::text_muted()),
                )
            })
            .when_some(service, |d, icon| {
                d.child(
                    svg()
                        .path(icon)
                        .size(px(13.))
                        .flex_none()
                        .text_color(palette::text_muted()),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(SharedString::from(name.clone())),
            )
            .child(match tally {
                Tally::Tracks(count) => {
                    div()
                        .flex_none()
                        .text_color(palette::text_muted())
                        .child(SharedString::from(rox_i18n::format::format_int(
                            count as i64,
                        )))
                }
                Tally::Locked => div().flex_none().child(
                    svg()
                        .path(icons::LOCK)
                        .size(px(13.))
                        .text_color(palette::text_muted()),
                ),
            })
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_row()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        Button::new(("playlist-reverse", ix))
                            .ghost()
                            .xsmall()
                            .icon(if reversed {
                                IconName::SortDescending
                            } else {
                                IconName::SortAscending
                            })
                            .tooltip(rox_i18n::t!("playlists-reverse-tooltip"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(Row::Head { id, .. }) = this.rows.get(ix) {
                                    this.toggle_reversed(*id, cx);
                                }
                            })),
                    )
                    .child(
                        Button::new(("playlist-export", ix))
                            .ghost()
                            .xsmall()
                            .disabled(tally == Tally::Locked)
                            .icon(Icon::default().path(icons::UPLOAD))
                            .tooltip(rox_i18n::t!("playlists-export-tooltip"))
                            .dropdown_menu({
                                let weak = cx.entity().downgrade();
                                move |mut menu, _, _| {
                                    for format in Format::ALL {
                                        let weak = weak.clone();
                                        menu =
                                            menu.item(PopupMenuItem::new(format.label()).on_click(
                                                move |_, _, cx| {
                                                    let Some(this) = weak.upgrade() else { return };
                                                    this.update(cx, |this, cx| {
                                                        if let Some(Row::Head {
                                                            id, name, ..
                                                        }) = this.rows.get(ix)
                                                        {
                                                            let (id, name) = (*id, name.clone());
                                                            this.export(id, name, format, cx);
                                                        }
                                                    });
                                                },
                                            ));
                                    }
                                    menu
                                }
                            }),
                    ),
            );

        let row = self.takes_filing(place.folder, row, cx);
        match favourite {
            true => row,
            false => self.drags_filing(Item::Playlist(id), name, row),
        }
    }

    /// Makes a right press on an album's heading select its tracks and open their menu.
    fn heading_menu(&self, ix: usize, row: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        row.on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                let Some(run) = heading_run(&this.rows, ix) else {
                    return;
                };

                this.menu_row = Some(run.start);
                this.select(run.start, Modifiers::default(), cx);
                if run.len() > 1 {
                    this.select(run.end - 1, Modifiers::shift(), cx);
                }
            }),
        )
    }

    fn album_row(&mut self, ix: usize, g: u32, cx: &mut Context<Self>) -> Stateful<Div> {
        let headers = self.config.headers;
        let expanded = headers == Headers::Expanded;
        let look = self.head_look();
        let pieces = if expanded {
            self.header_name_line.clone()
        } else {
            self.header_compact.clone()
        };
        let slot = HeadSlot {
            pieces: &pieces,
            look: &look,
            row_px: self.row_px(),
            content_top: self.gap_above_px(),
            flush: self.header_flush,
        };

        let border = self.row_borders && !expanded;
        track_columns::album_name_row(
            ix,
            &mut self.albums[g as usize],
            headers,
            &slot,
            &self.state,
            cx,
        )
        .when(border, |d| d.border_b_1().border_color(palette::border()))
    }

    fn album_meta_row(&mut self, ix: usize, g: u32, cx: &mut Context<Self>) -> Stateful<Div> {
        let look = self.head_look();
        let pieces = self.header_meta_line.clone();
        let row_px = self.row_px();
        let slot = HeadSlot {
            pieces: &pieces,
            look: &look,
            row_px,
            content_top: self.gap_above_px() + look.line_px - row_px,
            flush: self.header_flush,
        };
        let border = self.row_borders;
        track_columns::album_meta_row(ix, &mut self.albums[g as usize], &slot, &self.state, cx)
            .when(border, |d| d.border_b_1().border_color(palette::border()))
    }

    fn track_row(
        &self,
        ix: usize,
        t: &TrackRow,
        selected: bool,
        multi_drag: Option<&Arc<[i64]>>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (playlist_id, member_id, track_id) = (t.playlist_id, t.member_id, t.track_id);
        let playing = self.playing == Some(track_id);
        let favourite = self.favourites.contains(&track_id);
        let unknown = unknown_play::is_unknown(&t.source);

        let members: Arc<[i64]> = match multi_drag {
            Some(set) if selected => set.clone(),
            _ => Arc::from([member_id]),
        };
        let drag = TrackDrag {
            members,
            title: SharedString::from(t.title.clone()),
        };
        let mut row = div()
            .id(("playlist-track", ix))
            .group(track_cells::ROW_GROUP)
            .w_full()
            .h(self.row_px())
            .text_size(rems(self.row_font_scale()))
            .pl(folders::indent(t.place.depth) + px(28.))
            .pr(tokens::SPACE_SM)
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .cursor_pointer()
            .when(self.row_borders, |d| {
                d.border_b_1().border_color(palette::border())
            })
            .when(self.stripes && !ix.is_multiple_of(2), |d| {
                d.bg(palette::alpha(palette::bg_elevated(), 0x80))
            })
            .when(selected, |d| d.bg(palette::alpha(palette::accent(), 0x26)))
            .when(playing && !selected, |d| {
                d.bg(palette::alpha(palette::highlight(), 0x12))
            })
            .hover(|d| d.bg(palette::bg_control_hover()))
            .on_drag(drag, |drag, _pos, _window, cx| {
                cx.new(|_| TrackDragPreview {
                    title: drag.title.clone(),
                    extra: drag.members.len().saturating_sub(1),
                })
            })
            .drag_over::<TrackDrag>(|style, _, _, _| {
                style.bg(palette::alpha(palette::accent(), 0x1a))
            })
            .drag_over::<PlayDrag>(|style, _, _, _| {
                style.bg(palette::alpha(palette::accent(), 0x1a))
            })
            .on_drop(cx.listener(move |this, drag: &TrackDrag, _, cx| {
                this.drop_on(drag, ix, cx);
            }))
            .on_drop(cx.listener(move |this, drag: &PlayDrag, _, cx| {
                this.drop_tracks(drag, ix, cx);
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus);
                    if event.click_count > 1 && unknown {
                        this.play_unknown(ix, None, Some(window), cx);
                    } else if event.click_count > 1 {
                        this.play(Item::Playlist(playlist_id), Some(track_id), cx);
                    } else if event.modifiers.shift || event.modifiers.secondary() {
                        this.select(ix, event.modifiers, cx);
                    } else if !this.selected.contains(&member_id) {
                        // A selected row keeps the set, so a group drag still has it.
                        this.select(ix, event.modifiers, cx);
                    }
                }),
            )
            .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                let mods = event.modifiers();
                if event.click_count() == 1
                    && !mods.shift
                    && !mods.secondary()
                    && this.selected.len() > 1
                    && this.selected.contains(&member_id)
                {
                    this.select(ix, Modifiers::default(), cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                    this.menu_row = Some(ix);

                    if !this.selected.contains(&member_id) {
                        this.select(ix, Modifiers::default(), cx);
                    }
                    cx.notify();
                }),
            );

        if unknown {
            row = row.tooltip(|window, cx| {
                Tooltip::new(rox_i18n::t!("history-unknown-row")).build(window, cx)
            });
        }

        let cover = track_columns::cover_thumb(
            &self.state,
            (!t.path.is_empty() && !unknown).then(|| std::path::Path::new(&t.path)),
            self.column_shown("cover"),
            cx,
        );
        let cell = track_columns::Cell {
            pos: t.pos,
            title: &t.title,
            artist: &t.artist,
            album: &t.album,
            title_reading: &t.title_reading,
            artist_reading: &t.artist_reading,
            album_reading: &t.album_reading,
            year: t.year,
            genre: &t.genre,
            duration_ms: t.duration_ms,
            rating: t.rating,
            track_id,
            favourite,
            playing,
            plays: t.plays,
            cover,
        };
        for col in columns() {
            if !self.column_shown(col.key) {
                continue;
            }
            if let Some(c) = track_columns::cell(
                col.key,
                &cell,
                &self.state,
                self.row_height,
                self.compact_plays,
            ) {
                let mark = self
                    .sources
                    .get(&t.source)
                    .filter(|_| col.key == "name" && self.config.source_icon);
                row = row.child(match mark {
                    Some(mark) => track_columns::title_with_source(c, Some(mark)).flex_1(),
                    None => c,
                });
            } else if col.key == "source" {
                row = row.child(
                    track_columns::source_cell(self.sources.get(&t.source))
                        .flex_none()
                        .w(palette::scaled_px(track_columns::SOURCE_WIDTH)),
                );
            }
        }
        self.takes_filing(t.place.folder, row, cx)
    }
}
