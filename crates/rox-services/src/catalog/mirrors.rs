//! The Library's side of a source's mirrored playlists: which edits its service takes, the
//! refusal for any other, and the edit sent once rox's own rows hold it.

use rox_library::source_playlists;
use rox_plugins::wire::MAX_PLAYLIST_ITEMS;

use super::*;
use crate::plugin_playlists::{self, Edit, Edits, Failed as SendFailed, Hold, Rewritten};

/// An edit to a playlist's own row or to its membership.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MirrorEdit {
    Rename,
    Delete,
    Items,
}

impl Library {
    /// The source whose service holds the playlist, `None` for one of rox's own.
    pub fn playlist_source(&self, id: i64) -> Option<String> {
        let conn = self.conn.as_ref()?;
        source_playlists::owner(conn, id).ok().flatten()
    }

    /// What can be done to a mirrored playlist here, `None` for one of rox's own. A stopped
    /// plugin's playlist is read only. So is the membership of one past the cap, and of one
    /// rox hasn't read whole, since rox sends the whole list back.
    pub fn mirror_edits(&self, id: i64) -> Option<Edits> {
        let state = self.mirror_state(id)?;
        let mut edits = plugin_playlists::edits(&state.source).unwrap_or_default();
        edits.items &= state.whole && state.len <= MAX_PLAYLIST_ITEMS;

        Some(edits)
    }

    fn mirror_state(&self, id: i64) -> Option<source_playlists::MirrorState> {
        let conn = self.conn.as_ref()?;
        source_playlists::state(conn, id).ok().flatten()
    }

    fn playlist_len(&self, id: i64) -> usize {
        self.mirror_state(id).map_or(0, |state| state.len)
    }

    /// What a play of the playlist files its time under. A mirror goes by its service's id for
    /// it, the id the source's browser plays it by. One the service hasn't answered for yet has
    /// no such id and files as rox's own.
    pub fn playlist_context(&self, id: i64) -> rox_library::listen_time::Context {
        use rox_library::listen_time::Context;

        let name = self.playlist_name(id);
        let remote = self
            .conn
            .as_ref()
            .and_then(|conn| source_playlists::remote(conn, id).ok().flatten());

        match (self.playlist_source(id), remote) {
            (Some(source), Some(remote)) => Context::SourcePlaylist {
                source,
                remote,
                name,
            },

            _ => Context::Playlist { id, name },
        }
    }

    fn playlist_name(&self, id: i64) -> String {
        self.conn
            .as_ref()
            .and_then(|conn| playlist_undo::name(conn, id).ok().flatten())
            .unwrap_or_default()
    }

    /// Why the edit can't be made to the playlist, or `None` when it can.
    pub fn playlist_edit_refused(&self, id: i64, edit: MirrorEdit) -> Option<SharedString> {
        let edits = self.mirror_edits(id)?;
        let name = self.playlist_name(id);

        let allowed = match edit {
            MirrorEdit::Rename => edits.rename,
            MirrorEdit::Delete => edits.delete,
            MirrorEdit::Items => edits.items,
        };
        let state = self.mirror_state(id);

        // Its rows hold a change the service never took, so another goes on top of nothing it
        // holds. The refusal reads the playlist again.
        let failed = state.as_ref().is_some_and(|state| state.failed);
        if allowed && edit == MirrorEdit::Items && failed {
            return Some(rox_i18n::t!("playlists-refuse-failed", name = name));
        }
        if allowed {
            return None;
        }

        let items = edit == MirrorEdit::Items
            && plugin_playlists::edits(&state.as_ref()?.source).is_some_and(|edits| edits.items);
        let long = state
            .as_ref()
            .is_some_and(|state| state.len > MAX_PLAYLIST_ITEMS);
        let unread = state.as_ref().is_some_and(|state| !state.whole);

        Some(match (items, long, unread) {
            (true, true, _) => rox_i18n::t!(
                "playlists-refuse-long",
                name = name,
                count = MAX_PLAYLIST_ITEMS as u64
            ),
            (true, false, true) => rox_i18n::t!("playlists-refuse-unread", name = name),
            _ => rox_i18n::t!("playlists-refuse-not-offered", name = name),
        })
    }

    /// Why the playlist won't take these tracks, or `None` when it will. A service's playlist
    /// takes its own source's tracks and no others.
    pub fn playlist_refuses(&self, id: i64, track_ids: &[i64]) -> Option<SharedString> {
        let source = self.playlist_source(id)?;

        let keys = self.keys_for(track_ids).unwrap_or_default();
        let foreign =
            keys.len() != track_ids.len() || keys.iter().any(|key| *key.source != *source);
        if foreign {
            return Some(rox_i18n::t!(
                "playlists-refuse-foreign",
                name = self.playlist_name(id),
                source = rox_library::cue::source_label(&source)
            ));
        }

        if let Some(why) = self.playlist_edit_refused(id, MirrorEdit::Items) {
            return Some(why);
        }

        if self.playlist_len(id) + track_ids.len() > MAX_PLAYLIST_ITEMS {
            return Some(rox_i18n::t!(
                "playlists-refuse-long",
                name = self.playlist_name(id),
                count = MAX_PLAYLIST_ITEMS as u64
            ));
        }

        None
    }

    /// Why members can't move into `target` or out of the playlists they're in, or `None`.
    pub fn playlist_move_refused(&self, target: i64, members: &[i64]) -> Option<SharedString> {
        let conn = self.conn.as_ref()?;
        let rows = playlist_undo::rows(conn, members).unwrap_or_default();

        let arriving: Vec<i64> = rows
            .iter()
            .filter(|row| row.playlist_id != target)
            .map(|row| row.track_id)
            .collect();
        let leaving: HashSet<i64> = rows
            .iter()
            .map(|row| row.playlist_id)
            .filter(|&from| from != target)
            .collect();

        if arriving.is_empty() {
            return self.playlist_edit_refused(target, MirrorEdit::Items);
        }

        self.playlist_refuses(target, &arriving).or_else(|| {
            leaving
                .into_iter()
                .find_map(|from| self.playlist_edit_refused(from, MirrorEdit::Items))
        })
    }

    pub(super) fn refuse_playlist(&mut self, line: SharedString, cx: &mut Context<Self>) {
        log::info!("library: a playlist edit refused: {line}");

        // Refusals share a key, so a different one starts its own count.
        let other = self
            .held
            .as_ref()
            .is_some_and(|held| held.key == "playlists-refused" && held.line != line);
        if other {
            self.held = None;
        }

        self.hold_failure("playlists-refused", line, cx);
        self.reread_failed(cx);
    }

    /// Reads again the playlists failed edits left marked, so each shows what its service holds
    /// and takes edits again.
    fn reread_failed(&self, cx: &mut Context<Self>) {
        let sources = self
            .conn
            .as_ref()
            .and_then(|conn| source_playlists::failed_sources(conn).ok())
            .unwrap_or_default();
        if sources.is_empty() {
            return;
        }

        let db_path = self.db_path.clone();
        let read = cx.background_executor().spawn(async move {
            sources.iter().fold(false, |read, source| {
                plugin_playlists::reread(&db_path, source) | read
            })
        });
        cx.spawn(async move |this, cx| {
            if read.await {
                this.update(cx, |library, cx| library.reload_projection(cx))
                    .ok();
            }
        })
        .detach();
    }

    /// Holds the mirrors among `ids` for an edit about to be written. Kept until the edit is
    /// queued. An error means the edit can't be marked unsent, and it isn't made.
    pub(super) fn hold_mirrors(
        &self,
        ids: impl IntoIterator<Item = i64>,
    ) -> rusqlite::Result<Option<Hold>> {
        let Some(conn) = self.conn.as_ref() else {
            return Ok(None);
        };
        plugin_playlists::hold(conn, ids).map(Some)
    }

    /// The mirrors an undo step was made on, and any it would change as the rows stand.
    pub(super) fn hold_step(&self, step: &PlaylistStep) -> rusqlite::Result<Option<Hold>> {
        let Some(conn) = self.conn.as_ref() else {
            return Ok(None);
        };
        let (renamed, membered) = step.step.touched(conn).unwrap_or_default();
        let named = step.mirrors.iter().map(|(_, id)| *id);

        self.hold_mirrors(renamed.into_iter().chain(membered).chain(named))
    }

    /// Whether every member id names a row that's still there, and `before`, when given, one in
    /// `playlist`. A read on another thread deletes and makes member rows, and ids are never
    /// handed out twice, so an id the panel showed before that read names nothing.
    pub(super) fn members_current(&self, members: &[i64], anchor: Option<(i64, i64)>) -> bool {
        let Some(conn) = self.conn.as_ref() else {
            return false;
        };

        let named: HashSet<i64> = members.iter().copied().collect();
        let found = playlist_undo::rows(conn, members).unwrap_or_default();
        let found: HashSet<i64> = found.iter().map(|row| row.id).collect();
        if found != named {
            return false;
        }

        anchor.is_none_or(|(playlist_id, before)| {
            playlist_undo::rows(conn, &[before])
                .ok()
                .and_then(|rows| rows.first().map(|row| row.playlist_id))
                == Some(playlist_id)
        })
    }

    /// The panel acted on rows a read replaced. Nothing is changed and the panel catches up.
    pub(super) fn refuse_stale(&mut self, cx: &mut Context<Self>) {
        self.refuse_playlist(rox_i18n::t!("playlists-refuse-stale"), cx);
        self.reload_projection(cx);
    }

    /// The mirrors a step's rows are in, as `(source, id)`.
    pub(super) fn step_mirrors(&self, step: &playlist_undo::Step) -> Vec<(String, i64)> {
        let Some(conn) = self.conn.as_ref() else {
            return Vec::new();
        };
        let (renamed, membered) = step.touched(conn).unwrap_or_default();

        let mut mirrors: Vec<(String, i64)> = renamed
            .into_iter()
            .chain(membered)
            .filter_map(|id| Some((source_playlists::owner(conn, id).ok()??, id)))
            .collect();
        mirrors.sort_unstable();
        mirrors.dedup();
        mirrors
    }

    /// Sends the edit when the playlist mirrors a service's, carrying the name or the list as
    /// rox's rows hold them now.
    pub(super) fn send_playlist(&mut self, id: i64, edit: MirrorEdit, cx: &mut Context<Self>) {
        let Some(source) = self.playlist_source(id) else {
            return;
        };

        let name = self.playlist_name(id);
        let edit = match edit {
            MirrorEdit::Rename => Edit::Rename(name.clone()),

            MirrorEdit::Items => {
                let items = self
                    .conn
                    .as_ref()
                    .and_then(|conn| source_playlists::items(conn, id).ok());
                let Some(items) = items else {
                    log::warn!("library: reading playlist {id} to send it: no rows");
                    return;
                };
                Edit::Set { items, base: None }
            }

            MirrorEdit::Delete => return,
        };

        let remote = self
            .conn
            .as_ref()
            .and_then(|conn| source_playlists::remote(conn, id).ok().flatten());
        let (library, db_path) = (cx.entity(), self.db_path());
        plugin_playlists::push(library, db_path, &source, id, remote, &name, edit, cx);
    }

    /// Sends a set for each mirrored playlist among `ids`.
    pub(super) fn send_sets(&mut self, ids: impl IntoIterator<Item = i64>, cx: &mut Context<Self>) {
        let ids: HashSet<i64> = ids.into_iter().collect();
        for id in ids {
            self.send_playlist(id, MirrorEdit::Items, cx);
        }
    }

    /// Makes a playlist on the source's service, holding `track_ids` in order. It shows at once,
    /// and the service's id lands on it when the plugin answers.
    pub fn create_mirror(
        &mut self,
        source: &str,
        name: &str,
        track_ids: &[i64],
        cx: &mut Context<Self>,
    ) -> Option<i64> {
        let offered = plugin_playlists::edits(source).is_some_and(|edits| edits.create);
        if !offered {
            let line = rox_i18n::t!("playlists-refuse-not-offered", name = name.to_string());
            self.refuse_playlist(line, cx);
            return None;
        }

        let foreign = match self.keys_for(track_ids) {
            Ok(keys) => keys.len() != track_ids.len() || keys.iter().any(|k| &*k.source != source),
            Err(_) => true,
        };
        if foreign || track_ids.len() > MAX_PLAYLIST_ITEMS {
            let line = match foreign {
                true => rox_i18n::t!(
                    "playlists-refuse-foreign",
                    name = name.to_string(),
                    source = rox_library::cue::source_label(source)
                ),
                false => rox_i18n::t!(
                    "playlists-refuse-long",
                    name = name.to_string(),
                    count = MAX_PLAYLIST_ITEMS as u64
                ),
            };
            self.refuse_playlist(line, cx);
            return None;
        }

        let conn = self.conn.as_mut()?;
        let made = plugin_playlists::make(conn, source, name).and_then(|id| {
            // The row is there with no create on its way: dropped now, or by the next refresh
            // once it's no longer being made.
            if let Err(e) = playlists::add(conn, id, track_ids, now_secs()) {
                plugin_playlists::unmake(source, id);
                if let Err(e) = playlists::delete(conn, id) {
                    log::warn!("library: dropping playlist {id} that wasn't filled: {e}");
                }
                return Err(e);
            }
            Ok(id)
        });
        let id = match made {
            Ok(id) => id,
            Err(e) => {
                self.write_failed(Failed::PlaylistCreate { name }, &e, cx);
                return None;
            }
        };

        cx.emit(LibraryEvent::PlaylistsChanged);

        let items = self
            .conn
            .as_ref()
            .and_then(|conn| source_playlists::items(conn, id).ok())
            .unwrap_or_default();
        let edit = Edit::Create {
            name: name.to_string(),
            items,
        };
        let (library, db_path) = (cx.entity(), self.db_path());
        plugin_playlists::push(library, db_path, source, id, None, name, edit, cx);

        Some(id)
    }

    /// An edit the plugin failed or refused. The playlist has been read back from its service,
    /// or is read in full once the plugin runs again.
    pub fn playlist_refused(
        &mut self,
        id: i64,
        name: &str,
        failed: &SendFailed,
        cx: &mut Context<Self>,
    ) {
        self.playlist_undo.retain(|step| !step.touches(id));

        let line = match failed {
            SendFailed::Offline => {
                rox_i18n::t!("playlists-refused-offline", name = name.to_string())
            }
            SendFailed::Refused(reason) => rox_i18n::t!(
                "playlists-refused-service",
                name = name.to_string(),
                reason = reason.to_string()
            ),
            SendFailed::Moved => {
                rox_i18n::t!("playlists-refused-moved", name = name.to_string())
            }
        };
        self.hold_failure("playlists-refused-service", line, cx);
        self.reload_projection(cx);
    }

    /// Undo steps name member rows, so a mirror a read rewrote drops every step on it.
    pub(super) fn forget_rewritten(&mut self) {
        let gone = plugin_playlists::take_rewritten(&self.db_path);
        if !gone.is_empty() {
            self.playlist_undo.retain(|step| !rewritten(step, &gone));
        }
    }

    /// Does the same, and says whether `taken`, a step off the stack, is among those dropped.
    pub(super) fn forget_rewritten_with(&mut self, taken: &PlaylistStep) -> bool {
        let gone = plugin_playlists::take_rewritten(&self.db_path);
        if gone.is_empty() {
            return false;
        }

        self.playlist_undo.retain(|step| !rewritten(step, &gone));
        rewritten(taken, &gone)
    }

    /// Why the undo or redo step can't be made, or `None`. A step on a mirror is sent to its
    /// service like any other edit, so it needs the same edits allowed.
    pub(super) fn step_refused(&self, step: &playlist_undo::Step) -> Option<SharedString> {
        let conn = self.conn.as_ref()?;
        let (renamed, membered) = step.touched(conn).ok()?;

        renamed
            .into_iter()
            .find_map(|id| self.playlist_edit_refused(id, MirrorEdit::Rename))
            .or_else(|| {
                membered
                    .into_iter()
                    .find_map(|id| self.playlist_edit_refused(id, MirrorEdit::Items))
            })
    }

    /// Sends what an undo or redo step changed on mirrored playlists.
    pub(super) fn send_step(
        &mut self,
        step: &playlist_undo::Step,
        reverse: &playlist_undo::Step,
        cx: &mut Context<Self>,
    ) {
        let Some(conn) = self.conn.as_ref() else {
            return;
        };
        let (mut renamed, mut membered) = step.touched(conn).unwrap_or_default();
        let (more_renamed, more_membered) = reverse.touched(conn).unwrap_or_default();
        renamed.extend(more_renamed);
        membered.extend(more_membered);

        let renamed: HashSet<i64> = renamed.into_iter().collect();
        for id in renamed {
            self.send_playlist(id, MirrorEdit::Rename, cx);
        }
        self.send_sets(membered, cx);
    }
}

fn rewritten(step: &PlaylistStep, gone: &[Rewritten]) -> bool {
    step.mirrors.iter().any(|(source, id)| {
        gone.iter().any(|gone| match gone {
            Rewritten::Playlist(gone) => gone == id,
            Rewritten::Source(gone) => gone == source,
        })
    })
}
