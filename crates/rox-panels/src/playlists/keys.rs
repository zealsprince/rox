//! The panel's keyboard: the cursor over folders, playlists and tracks, and the cut and paste
//! that file a playlist or a folder.

use rox_panel_api::panel::PANEL_NAV_CONTEXT;

use super::*;

/// What the cursor is on, by id, so it holds its row through a refresh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Spot {
    /// A playlist's track, by member id.
    Track(i64),
    Head(Item),
}

#[derive(Debug, PartialEq)]
enum Fold {
    Toggle,
    Climb,
}

/// What a key does to a folder or playlist row, `open` or not. One that can't fold, as under a
/// search, is climbed out of either way.
fn fold(key: &str, open: bool, folds: bool) -> Option<Fold> {
    match key {
        "enter" if folds => Some(Fold::Toggle),
        "right" if folds && !open => Some(Fold::Toggle),
        "left" if folds && open => Some(Fold::Toggle),
        "left" => Some(Fold::Climb),
        _ => None,
    }
}

fn spot_of(row: &Row) -> Option<Spot> {
    match row {
        Row::Folder { id, .. } => Some(Spot::Head(Item::Folder(*id))),
        Row::Head { id, .. } => Some(Spot::Head(Item::Playlist(*id))),
        Row::Track(track) => Some(Spot::Track(track.member_id)),
        Row::Album { .. } | Row::AlbumMeta { .. } => None,
    }
}

/// Where the cursor goes when what it was on at row `at` is deleted: the folder or playlist now
/// there, or the closest one above.
fn beside(rows: &[Row], at: usize) -> Option<Item> {
    let at = at.min(rows.len());
    let (above, below) = rows.split_at(at);

    below
        .iter()
        .chain(above.iter().rev())
        .find_map(|row| match spot_of(row)? {
            Spot::Head(item) => Some(item),
            Spot::Track(_) => None,
        })
}

impl PlaylistsPanel {
    fn spot_at(&self, ix: usize) -> Option<Spot> {
        self.rows.get(ix).and_then(spot_of)
    }

    fn row_of(&self, spot: Spot) -> Option<usize> {
        self.rows.iter().position(|row| spot_of(row) == Some(spot))
    }

    pub(super) fn cursor_row(&self) -> Option<usize> {
        self.cursor.and_then(|spot| self.row_of(spot))
    }

    /// The folder or playlist the cursor is on.
    pub(super) fn cursor_item(&self) -> Option<Item> {
        match self.cursor? {
            Spot::Head(item) => Some(item),
            Spot::Track(_) => None,
        }
    }

    /// Bare left and right seek, so they're only taken while the cursor is on a row that folds.
    pub(super) fn key_context(&self) -> String {
        let on_head = self.cursor_item().is_some() && self.cursor_row().is_some();
        match on_head {
            true => format!("{PLAYLISTS_UNDO_CONTEXT} {PANEL_NAV_CONTEXT}"),
            false => PLAYLISTS_UNDO_CONTEXT.to_string(),
        }
    }

    /// Lets go of what a refresh found deleted. `was` is the row the cursor was on before it.
    pub(super) fn settle_cursor(&mut self, was: Option<usize>, listed: &HashSet<i64>) {
        let gone = |item: &Item| match item {
            Item::Folder(id) => self.folders.get(*id).is_none(),
            Item::Playlist(id) => !listed.contains(id),
        };
        let cut = self.cut.filter(|item| !gone(item));

        if self.cursor_item().is_some_and(|item| gone(&item)) {
            self.cursor = was.and_then(|at| beside(&self.rows, at)).map(Spot::Head);
        }
        self.cut = cut;
    }

    /// Puts the cursor on a folder or a playlist. The tracks are deselected, so Delete never
    /// reaches ones the cursor has left behind.
    pub(super) fn pick(&mut self, item: Item, cx: &mut Context<Self>) {
        self.deselect(cx);
        self.cursor = Some(Spot::Head(item));
        cx.notify();
    }

    fn go_to(&mut self, item: Item, cx: &mut Context<Self>) {
        self.pick(item, cx);
        if let Some(ix) = self.cursor_row() {
            self.scroll.scroll_to_item(ix, ScrollStrategy::Top);
        }
    }

    pub(super) fn on_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        self.touch_resume(cx);
        let modifiers = &event.keystroke.modifiers;
        let key = event.keystroke.key.as_str();

        // Shift extends a run of tracks, and only tracks are ever in one.
        let nav = panel::list_nav(&event.keystroke, self.cursor_row(), self.rows.len(), |ix| {
            match modifiers.shift {
                true => self.member_at(ix).is_some(),
                false => self.spot_at(ix).is_some(),
            }
        });
        if let Some(ix) = nav {
            if let Some(Spot::Head(item)) = self.spot_at(ix) {
                self.go_to(item, cx);
                return;
            }

            let extend = Modifiers {
                shift: modifiers.shift,
                ..Modifiers::default()
            };
            self.select(ix, extend, cx);
            self.scroll.scroll_to_item(ix, ScrollStrategy::Top);
            return;
        }

        if modifiers.secondary() && key == "a" {
            self.select_all(cx);
            return;
        }
        if key == "escape" {
            if self.cut.take().is_some() {
                cx.notify();
                return;
            }

            self.deselect(cx);
            return;
        }

        let deletes = key == "delete" || key == "backspace";
        let Some(item) = self.cursor_item() else {
            if deletes {
                let members = self.selected_members();
                self.remove_members(members, cx);
            }
            return;
        };

        // A row folded or searched out of view keeps the cursor, and no key acts on it there.
        let Some(ix) = self.cursor_row() else { return };
        if modifiers.modified() {
            return;
        }
        if deletes {
            self.ask_delete(item, cx);
            return;
        }

        let open = match &self.rows[ix] {
            Row::Folder { open, .. } => *open,
            Row::Head { expanded, .. } => *expanded,
            _ => return,
        };
        match fold(key, open, !self.searching()) {
            Some(Fold::Toggle) => match item {
                Item::Folder(id) => self.toggle_folder(id, cx),
                Item::Playlist(id) => self.toggle(id, cx),
            },

            Some(Fold::Climb) => {
                if let Some(parent) = self.folders.place(item) {
                    self.go_to(Item::Folder(parent), cx);
                }
            }

            None => {}
        }
    }

    /// Marks the folder or playlist the next paste files. Nothing moves until then.
    pub(super) fn cut(&mut self, item: Item, cx: &mut Context<Self>) {
        let favourite = self.rows.iter().any(|row| {
            matches!(row, Row::Head { id, favourite: true, .. } if item == Item::Playlist(*id))
        });
        if favourite {
            return;
        }

        self.cut = Some(item);
        cx.notify();
    }

    /// Whether the cut item would move if it were pasted in `folder`.
    pub(super) fn pastes_in(&self, folder: Option<i64>) -> bool {
        self.cut
            .is_some_and(|item| self.filing(item, SharedString::default()).goes_to(folder))
    }

    /// Files the cut item in `folder`, or at the top level. One that can't go there stays cut.
    pub(super) fn paste(&mut self, folder: Option<i64>, cx: &mut Context<Self>) {
        if !self.pastes_in(folder) {
            return;
        }
        let Some(item) = self.cut.take() else { return };

        self.state.library.update(cx, |library, cx| {
            library.file_playlist_item(item, folder, cx);
        });
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(id: i64) -> Row {
        Row::Folder {
            id,
            name: String::new(),
            depth: 0,
            open: true,
            tracks: 0,
        }
    }

    #[test]
    fn right_opens_and_left_closes_then_climbs() {
        assert_eq!(fold("right", false, true), Some(Fold::Toggle));
        assert_eq!(fold("right", true, true), None);
        assert_eq!(fold("left", true, true), Some(Fold::Toggle));
        assert_eq!(fold("left", false, true), Some(Fold::Climb));

        for open in [true, false] {
            assert_eq!(fold("enter", open, true), Some(Fold::Toggle));
        }
    }

    #[test]
    fn nothing_folds_under_a_search() {
        assert_eq!(fold("enter", true, false), None);
        assert_eq!(fold("right", false, false), None);
        assert_eq!(fold("left", true, false), Some(Fold::Climb));
    }

    #[test]
    fn the_cursor_goes_to_the_row_that_took_a_deleted_ones_place() {
        let album = || Row::Album {
            group: 0,
            place: Place::default(),
        };
        let rows = [folder(1), album(), folder(2), album()];

        assert_eq!(beside(&rows, 0), Some(Item::Folder(1)));
        assert_eq!(beside(&rows, 1), Some(Item::Folder(2)));
        assert_eq!(beside(&rows, 3), Some(Item::Folder(2)), "the last one went");
        assert_eq!(beside(&rows, 9), Some(Item::Folder(2)));
        assert_eq!(beside(&[], 3), None);
    }
}
