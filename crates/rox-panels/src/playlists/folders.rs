//! The panel's folders: the order the tree lists things in, the folder rows and their menu.
//! Which folder holds what is the library's, shared by every Playlists panel. Which are folded
//! is each panel's own.

use super::*;

const INDENT: f32 = 14.;

pub(super) fn indent(depth: usize) -> Pixels {
    px(INDENT * depth as f32)
}

/// One line of the tree, before a playlist's tracks are read.
#[derive(Debug, PartialEq)]
pub(super) enum Line {
    Folder {
        id: i64,
        name: String,
        depth: usize,
    },
    Playlist {
        /// Its index in the listed playlists.
        at: usize,
        place: Place,
    },
}

/// The favourites first, then in every level the folders by name and the playlists in the order
/// they're listed. What a folded folder holds is left out.
pub(super) fn outline(
    playlists: &[Option<Playlist>],
    folders: &Folders,
    folded: &[i64],
) -> Vec<Line> {
    let mut held: HashMap<Option<i64>, Vec<usize>> = HashMap::new();
    let mut lines = Vec::with_capacity(playlists.len());
    for (at, playlist) in playlists.iter().enumerate() {
        let Some(playlist) = playlist else { continue };
        if playlist.favourite {
            lines.push(Line::Playlist {
                at,
                place: Place::default(),
            });
            continue;
        }

        let folder = folders.place(Item::Playlist(playlist.id));
        held.entry(folder).or_default().push(at);
    }

    level(None, 0, folders, &held, folded, &mut lines);
    lines
}

/// The playlists in `folder` at any depth, in the order [`outline`] lists them.
pub(super) fn held_in(playlists: &[Option<Playlist>], folders: &Folders, folder: i64) -> Vec<i64> {
    outline(playlists, folders, &[])
        .into_iter()
        .filter_map(|line| match line {
            Line::Playlist { at, place } if folders.within(place.folder?, folder) => {
                playlists[at].as_ref().map(|playlist| playlist.id)
            }

            _ => None,
        })
        .collect()
}

/// How many tracks the playlists in each folder add up to, at any depth, from `counts` by
/// playlist. A track in two of them counts twice. A folder without a playlist isn't in it.
pub(super) fn track_totals(
    folders: &Folders,
    counts: impl IntoIterator<Item = (i64, u64)>,
) -> HashMap<i64, u64> {
    let mut totals = HashMap::new();
    for (playlist, count) in counts {
        let Some(folder) = folders.place(Item::Playlist(playlist)) else {
            continue;
        };

        for above in folders.lineage(folder) {
            *totals.entry(above.id).or_default() += count;
        }
    }

    totals
}

/// Lists what `parent` holds.
fn level(
    parent: Option<i64>,
    depth: usize,
    folders: &Folders,
    held: &HashMap<Option<i64>, Vec<usize>>,
    folded: &[i64],
    lines: &mut Vec<Line>,
) {
    for folder in folders.children(parent) {
        lines.push(Line::Folder {
            id: folder.id,
            name: folder.name.clone(),
            depth,
        });

        if !folded.contains(&folder.id) {
            level(Some(folder.id), depth + 1, folders, held, folded, lines);
        }
    }

    let own = held.get(&parent).map(Vec::as_slice).unwrap_or_default();
    lines.extend(own.iter().map(|&at| Line::Playlist {
        at,
        place: Place {
            folder: parent,
            depth,
        },
    }));
}

impl PlaylistsPanel {
    /// The folder the row is or is in, `None` at the top level.
    pub(super) fn folder_at(&self, ix: usize) -> Option<i64> {
        match self.rows.get(ix)? {
            Row::Folder { id, .. } => Some(*id),
            Row::Head { place, .. }
            | Row::Album { place, .. }
            | Row::AlbumMeta { place, .. }
            | Row::Track(TrackRow { place, .. }) => place.folder,
        }
    }

    pub(super) fn searching(&self) -> bool {
        !self.applied_query.is_empty() || !self.applied_filter.is_empty()
    }

    pub(super) fn toggle_folder(&mut self, id: i64, cx: &mut Context<Self>) {
        // A search holds every folder open, so a fold wouldn't show until it was cleared.
        if self.searching() {
            return;
        }

        let folders = self.state.library.read(cx).playlist_folders();
        let folded = &mut self.config.folded_folders;
        if folded.contains(&id) {
            folded.retain(|&other| other != id);
        } else {
            folded.push(id);
        }
        folded.retain(|&id| folders.get(id).is_some());

        self.request_layout_save(cx);
        self.refold(cx);
    }

    /// Unfolds the folder and every one it's in.
    pub(super) fn unfold_to(&mut self, id: i64, cx: &mut Context<Self>) {
        let folders = self.state.library.read(cx).playlist_folders();
        let had = self.config.folded_folders.len();
        self.config
            .folded_folders
            .retain(|&folded| !folders.within(id, folded));
        if self.config.folded_folders.len() == had {
            return;
        }

        self.request_layout_save(cx);
        self.refold(cx);
    }

    /// Unfolds `folder` when run, so what's about to be made in it is seen.
    pub(super) fn unfolder(
        &self,
        folder: Option<i64>,
        cx: &mut Context<Self>,
    ) -> impl Fn(&mut App) + use<> {
        let weak = cx.entity().downgrade();
        move |cx| {
            if let (Some(this), Some(folder)) = (weak.upgrade(), folder) {
                this.update(cx, |this, cx| this.unfold_to(folder, cx));
            }
        }
    }

    pub(super) fn folder_menu(
        &mut self,
        menu: PopupMenu,
        id: i64,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        // Holding no playlist counts too: there's nothing in it to play.
        let library = self.state.library.read(cx);
        let locked = self.lists_in(Item::Folder(id), cx).iter().all(|&list| {
            let stored = library.playlist_stored(list);
            Tally::of(Some(&stored), 0) == Tally::Locked
        });
        let menu = self.play_items(menu, Item::Folder(id), locked, cx);

        let state = self.state.clone();
        let current = name.clone();
        let menu = menu.item(
            PopupMenuItem::new(rox_i18n::t!("playlists-rename"))
                .icon(Icon::default().path(icons::PENCIL))
                .on_click(move |_, _, cx| {
                    rox_panel_api::openers::playlist_folder_rename(
                        state.clone(),
                        id,
                        current.clone(),
                        cx,
                    );
                }),
        );
        let menu = self.move_item(menu, Item::Folder(id), window, cx);

        let weak = cx.entity().downgrade();
        let menu = menu.item(
            PopupMenuItem::new(rox_i18n::t!("playlists-folder-delete"))
                .icon(Icon::default().path(icons::TRASH))
                .on_click(move |_, _, cx| {
                    if let Some(this) = weak.upgrade() {
                        this.update(cx, |this, cx| this.ask_delete(Item::Folder(id), cx));
                    }
                }),
        );

        self.panel_menu(menu.separator(), Some(id), window, cx)
    }

    /// Asks before deleting a folder or a playlist. The favourites are never deleted, and a
    /// playlist its service won't delete says so.
    pub(super) fn ask_delete(&mut self, item: Item, cx: &mut Context<Self>) {
        let found = self.rows.iter().find_map(|row| match (row, item) {
            (Row::Folder { id, name, .. }, Item::Folder(want)) if *id == want => {
                Some((name.clone(), self.folder_delete_body(want)))
            }

            (
                Row::Head {
                    id,
                    name,
                    favourite: false,
                    service,
                    ..
                },
                Item::Playlist(want),
            ) if *id == want => {
                let body = match service {
                    Some(service) => rox_i18n::t!(
                        "playlists-delete-body-service",
                        service = rox_library::cue::source_label(&service.source)
                    ),
                    None => rox_i18n::t!("playlists-delete-body"),
                };
                Some((name.clone(), body))
            }

            _ => None,
        });
        let Some((name, body)) = found else { return };

        if let Item::Playlist(id) = item {
            let library = self.state.library.read(cx);
            if let Some(why) = library.playlist_edit_refused(id, MirrorEdit::Delete) {
                self.refuse(why, cx);
                return;
            }
        }

        let library = self.state.library.clone();
        let ask = rox_panel_api::openers::Confirm {
            title: rox_i18n::t!("workspace-dialog-delete-title", name = name),
            body,
            yes: rox_i18n::t!("settings-common-delete"),
            run: Box::new(move |cx| {
                library.update(cx, |library, cx| match item {
                    Item::Folder(id) => library.delete_playlist_folder(id, cx),
                    Item::Playlist(id) => library.delete_playlist(id, cx),
                });
            }),
        };
        rox_panel_api::openers::confirm(ask, cx);
    }

    fn folder_delete_body(&self, id: i64) -> SharedString {
        match self.folders.place(Item::Folder(id)) {
            _ if self.folders.holds_nothing(id) => {
                rox_i18n::t!("playlists-folder-delete-body-empty")
            }

            Some(parent) => rox_i18n::t!(
                "playlists-folder-delete-body",
                folder = self.folders.path(parent)
            ),

            None => rox_i18n::t!("playlists-folder-delete-body-top"),
        }
    }

    /// "Paste", offered while something is cut and disabled where it wouldn't move.
    pub(super) fn paste_item(
        &self,
        menu: PopupMenu,
        folder: Option<i64>,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        if self.cut.is_none() {
            return menu;
        }

        let weak = cx.entity().downgrade();
        menu.item(
            PopupMenuItem::new(rox_i18n::t!("playlists-paste"))
                .icon(Icon::default().path(icons::FOLDER))
                .disabled(!self.pastes_in(folder))
                // Only for the row to show its keys: an item with a handler ignores the action.
                .action(Box::new(PastePlaylistItem))
                .on_click(move |_, _, cx| {
                    if let Some(this) = weak.upgrade() {
                        this.update(cx, |this, cx| this.paste(folder, cx));
                    }
                }),
        )
        .separator()
    }

    /// "Cut" and "Move to Folder", listing every folder the item can go in by its path.
    pub(super) fn move_item(
        &self,
        menu: PopupMenu,
        item: Item,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        let folders = self.state.library.read(cx).playlist_folders();
        let place = folders.place(item);
        let targets: Vec<(Option<i64>, SharedString)> =
            std::iter::once((None, rox_i18n::t!("playlists-top-level")))
                .chain(
                    folders
                        .walk()
                        .into_iter()
                        .filter(|(folder, _)| match item {
                            Item::Folder(id) => !folders.within(folder.id, id),
                            Item::Playlist(_) => true,
                        })
                        .map(|(folder, _)| (Some(folder.id), folders.path(folder.id).into())),
                )
                .collect();

        let state = self.state.clone();
        let submenu = PopupMenu::build(window, cx, move |menu, _, _| {
            let new_state = state.clone();
            let menu = menu
                .scrollable(true)
                .max_h(px(320.))
                .item(
                    PopupMenuItem::new(rox_i18n::t!("playlists-new-folder"))
                        .icon(Icon::default().path(icons::FOLDER_PLUS))
                        .on_click(move |_, _, cx| {
                            rox_panel_api::openers::playlist_folder_create(
                                new_state.clone(),
                                place,
                                Some(item),
                                cx,
                            );
                        }),
                )
                .separator();

            targets.into_iter().fold(menu, |menu, (target, label)| {
                let library = state.library.clone();
                menu.item(PopupMenuItem::new(label).checked(target == place).on_click(
                    move |_, _, cx| {
                        library.update(cx, |library, cx| {
                            library.file_playlist_item(item, target, cx);
                        });
                    },
                ))
            })
        });

        let weak = cx.entity().downgrade();
        menu.item(
            PopupMenuItem::submenu(rox_i18n::t!("playlists-move-to-folder"), submenu)
                .icon(Icon::default().path(icons::FOLDER)),
        )
        .item(
            PopupMenuItem::new(rox_i18n::t!("playlists-cut"))
                .action(Box::new(CutPlaylistItem))
                .on_click(move |_, _, cx| {
                    if let Some(this) = weak.upgrade() {
                        this.update(cx, |this, cx| this.cut(item, cx));
                    }
                }),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn folder_row(
        &self,
        ix: usize,
        id: i64,
        name: String,
        depth: usize,
        open: bool,
        tracks: u64,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let chevron = match open {
            true => icons::CHEVRON_DOWN,
            false => icons::CHEVRON_RIGHT,
        };
        let glyph = |path: &'static str| {
            svg()
                .path(path)
                .size(px(14.))
                .flex_none()
                .text_color(palette::text_muted())
        };

        let item = Item::Folder(id);
        let row =
            div()
                .id(("playlist-folder", ix))
                .w_full()
                .h(self.row_px())
                .text_size(rems(self.row_font_scale()))
                .pl(indent(depth) + tokens::SPACE_SM)
                .pr(tokens::SPACE_SM)
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_SM)
                .cursor_pointer()
                .when(self.row_borders, |d| {
                    d.border_b_1().border_color(palette::border())
                })
                .hover(|d| d.bg(palette::bg_control_hover()))
                .when(self.cursor_item() == Some(item), |d| {
                    d.bg(palette::alpha(palette::accent(), 0x26))
                })
                .when(self.cut == Some(item), |d| d.opacity(rows::CUT_OPACITY))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.pick(item, cx);
                    this.toggle_folder(id, cx);
                }))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                        this.menu_row = Some(ix);
                        cx.notify();
                    }),
                )
                .child(glyph(chevron))
                .child(glyph(icons::FOLDER))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(SharedString::from(name.clone())),
                )
                .child(div().flex_none().text_color(palette::text_muted()).child(
                    SharedString::from(rox_i18n::format::format_int(tracks as i64)),
                ));

        let row = self.takes_filing(Some(id), row, cx);
        self.drags_filing(item, name, row)
    }

    /// Makes a row take a playlist or a folder dragged onto it, into `folder`.
    pub(super) fn takes_filing(
        &self,
        folder: Option<i64>,
        row: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        // The predicate is asked about every drag the row takes, tracks included.
        row.can_drop(move |drag, _, _| {
            drag.downcast_ref::<FilingDrag>()
                .is_none_or(|drag| drag.goes_to(folder))
        })
        .drag_over::<FilingDrag>(|style, _, _, _| style.bg(palette::alpha(palette::accent(), 0x1a)))
        .on_drop(cx.listener(move |this, drag: &FilingDrag, _, cx| {
            let item = drag.item;
            this.state.library.update(cx, |library, cx| {
                library.file_playlist_item(item, folder, cx);
            });
        }))
    }

    /// The item with where it is and the folders it can't go in.
    pub(super) fn filing(&self, item: Item, name: SharedString) -> FilingDrag {
        let blocked = match item {
            Item::Folder(id) => self
                .folders
                .walk()
                .into_iter()
                .map(|(folder, _)| folder.id)
                .filter(|&folder| self.folders.within(folder, id))
                .collect(),
            Item::Playlist(_) => Arc::default(),
        };

        FilingDrag {
            item,
            name,
            from: self.folders.place(item),
            blocked,
        }
    }

    pub(super) fn drags_filing(
        &self,
        item: Item,
        name: String,
        row: Stateful<Div>,
    ) -> Stateful<Div> {
        row.on_drag(self.filing(item, name.into()), |drag, _, _, cx| {
            cx.new(|_| TrackDragPreview {
                title: drag.name.clone(),
                extra: 0,
            })
        })
    }

    /// An album heading at its playlist's depth. It lays its cover out from its own left edge,
    /// so it's moved as a whole.
    pub(super) fn nested(
        &self,
        ix: usize,
        place: Place,
        row: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        if place.depth == 0 {
            return self.takes_filing(place.folder, row, cx);
        }

        let nested = div()
            .id(("playlist-nested", ix))
            .w_full()
            .h(self.row_px())
            .pl(indent(place.depth))
            .child(row);
        self.takes_filing(place.folder, nested, cx)
    }
}

#[cfg(test)]
mod tests {
    use rox_library::playlist_folders::Folder;

    use super::*;

    const MOOD: i64 = 1;
    const CALM: i64 = 2;

    /// `Mood` holding `Calm`, and a list in each and at the top level beside the favourites.
    fn library() -> (Vec<Option<Playlist>>, Folders) {
        let folder = |id, name: &str, parent| Folder {
            id,
            name: name.to_string(),
            parent,
        };
        let folders = Folders::new(
            vec![
                folder(MOOD, "Mood", None),
                folder(CALM, "Calm", Some(MOOD)),
                folder(3, "Attic", None),
            ],
            HashMap::from([(10, CALM), (11, MOOD)]),
        );

        let list = |id, name: &str| {
            Some(Playlist {
                id,
                name: name.to_string(),
                tracks: 0,
                favourite: name == "Favourites",
                kind: PlaylistKind::Static,
                source: None,
            })
        };
        let listed = vec![
            list(9, "Favourites"),
            list(12, "Loose"),
            list(11, "Glad"),
            list(10, "Rain"),
        ];

        (listed, folders)
    }

    fn drawn(folded: &[i64]) -> Vec<String> {
        let (listed, folders) = library();
        outline(&listed, &folders, folded)
            .into_iter()
            .map(|line| match line {
                Line::Folder { name, depth, .. } => format!("{}[{name}]", "  ".repeat(depth)),

                Line::Playlist { at, place } => {
                    let name = &listed[at].as_ref().unwrap().name;
                    format!("{}{name}", "  ".repeat(place.depth))
                }
            })
            .collect()
    }

    #[test]
    fn folders_come_before_playlists_and_after_the_favourites() {
        assert_eq!(
            drawn(&[]),
            [
                "Favourites",
                "[Attic]",
                "[Mood]",
                "  [Calm]",
                "    Rain",
                "  Glad",
                "Loose",
            ]
        );
    }

    #[test]
    fn a_folded_folder_hides_what_it_holds() {
        assert_eq!(drawn(&[MOOD]), ["Favourites", "[Attic]", "[Mood]", "Loose"]);
        assert_eq!(
            drawn(&[CALM]),
            [
                "Favourites",
                "[Attic]",
                "[Mood]",
                "  [Calm]",
                "  Glad",
                "Loose",
            ]
        );
    }

    #[test]
    fn a_folder_counts_the_tracks_of_every_playlist_under_it() {
        let (_, folders) = library();

        // Favourites and Loose are at the top level, in no folder.
        let totals = track_totals(&folders, [(9, 100), (12, 50), (10, 7), (11, 20)]);
        assert_eq!(totals, HashMap::from([(MOOD, 27), (CALM, 7)]));
    }

    #[test]
    fn a_folder_holds_its_playlists_in_the_order_the_tree_lists_them() {
        let (listed, folders) = library();

        // Glad is listed ahead of Rain, but Rain's folder comes before it in the tree.
        assert_eq!(held_in(&listed, &folders, MOOD), [10, 11]);
        assert_eq!(held_in(&listed, &folders, CALM), [10]);
        assert!(held_in(&listed, &folders, 3).is_empty());
    }

    #[test]
    fn a_drag_is_taken_only_where_it_would_move_something() {
        let drag = |item, from, blocked: &[i64]| FilingDrag {
            item,
            name: "dragged".into(),
            from,
            blocked: Arc::from(blocked),
        };

        let folder = drag(Item::Folder(MOOD), None, &[MOOD, CALM]);
        assert!(folder.goes_to(Some(3)));
        for refused in [None, Some(MOOD), Some(CALM)] {
            assert!(!folder.goes_to(refused), "{refused:?}");
        }

        let playlist = drag(Item::Playlist(10), Some(CALM), &[]);
        assert!(playlist.goes_to(None) && playlist.goes_to(Some(MOOD)));
        assert!(!playlist.goes_to(Some(CALM)), "it's there already");
    }

    #[test]
    fn the_folded_folders_round_trip_and_stay_out_of_a_config_without_any() {
        let config = PlaylistsConfig {
            folded_folders: vec![3, 5],
            ..PlaylistsConfig::default()
        };
        let saved = serde_json::to_value(&config).unwrap();
        let back: PlaylistsConfig = serde_json::from_value(saved).unwrap();
        assert_eq!(back.folded_folders, [3, 5]);

        let plain = serde_json::to_value(PlaylistsConfig::default()).unwrap();
        assert!(plain.get("folded_folders").is_none());
    }
}
