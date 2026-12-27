use rox_panel_api::grouping_adds::{self, PlaylistPlace};

use super::*;

impl PlaylistsPanel {
    fn drop_target(&self, target: usize, moving: &[i64]) -> Option<(i64, Option<i64>)> {
        match self.rows.get(target) {
            Some(Row::Head { id, .. }) => Some((*id, None)),

            Some(Row::Track(t)) if self.is_reversed(t.playlist_id) => {
                let above = self.rows[..target]
                    .iter()
                    .rev()
                    .take_while(|row| !matches!(row, Row::Head { .. }))
                    .find_map(|row| match row {
                        Row::Track(u) if !moving.contains(&u.member_id) => Some(u.member_id),
                        _ => None,
                    });
                Some((t.playlist_id, above))
            }

            Some(Row::Track(t)) => Some((t.playlist_id, Some(t.member_id))),

            Some(Row::Folder { .. } | Row::Album { .. } | Row::AlbumMeta { .. }) | None => None,
        }
    }

    pub(super) fn drop_on(&mut self, drag: &TrackDrag, target: usize, cx: &mut Context<Self>) {
        if self
            .member_at(target)
            .is_some_and(|m| drag.members.contains(&m))
        {
            return;
        }

        let Some((playlist_id, before)) = self.drop_target(target, &drag.members) else {
            return;
        };

        if self.is_smart(playlist_id) {
            self.refuse(rox_i18n::t!("playlists-refuse-smart-source"), cx);
            return;
        }

        if drag.members.iter().any(|&member| member < 0) {
            self.refuse(rox_i18n::t!("playlists-refuse-drag-out"), cx);
            return;
        }

        let refused = self
            .state
            .library
            .read(cx)
            .playlist_move_refused(playlist_id, &drag.members);
        if let Some(why) = refused {
            self.refuse(why, cx);
            return;
        }

        let mut members = drag.members.to_vec();
        if self.is_reversed(playlist_id) {
            members.reverse();
        }

        self.state.library.update(cx, |library, cx| {
            library.place_playlist_members(playlist_id, &members, before, cx);
        });
    }

    pub(super) fn drop_tracks(&mut self, drag: &PlayDrag, target: usize, cx: &mut Context<Self>) {
        let Some((playlist_id, before)) = self.drop_target(target, &[]) else {
            return;
        };

        if self.is_smart(playlist_id) {
            self.refuse(rox_i18n::t!("playlists-refuse-smart-source"), cx);
            return;
        }

        let ids: Vec<i64> = if drag.ids.is_empty() {
            let library = self.state.library.read(cx);
            drag.keys
                .iter()
                .filter_map(|key| library.id_for_key(key))
                .collect()
        } else {
            drag.ids.to_vec()
        };

        if ids.is_empty() {
            return;
        }

        let refused = self
            .state
            .library
            .read(cx)
            .playlist_refuses(playlist_id, &ids);
        if let Some(why) = refused {
            self.refuse(why, cx);
            return;
        }

        let place = PlaylistPlace {
            playlist: playlist_id,
            before,
            reversed: self.is_reversed(playlist_id),
        };
        let library = self.state.library.clone();
        grouping_adds::playlist_ids(
            &self.state,
            ids,
            Some(place),
            move |mut ids, cx| {
                if place.reversed {
                    ids.reverse();
                }

                library.update(cx, |library, cx| {
                    library.add_to_playlist_at(playlist_id, &ids, before, cx);
                });
            },
            cx,
        );
    }
}
