//! A source plugin that declares `playlists` has its service's playlists mirrored among rox's
//! own. rox lists them with `source.playlists` and reads each with `source.sync`, its id as the
//! collection. An edit the manifest allows shows in rox at once and goes to the plugin, one call
//! at a time, carrying the playlist as rox held it the moment the edit was made.
//!
//! The service is the truth for a mirror. rox only sends a track list built from what the service
//! held when the user made the edit, plus that edit, and when it can't be sure of that it reads
//! the playlist again and takes what the service holds:
//!
//! - A refresh and each send hold the source's lock for their whole run, so no edit of rox's
//!   lands between the pages of a read.
//! - A playlist with an edit on its way is `held` from before rox's own write until the plugin
//!   answers. A read checks that inside its write transaction and leaves a held playlist alone.
//! - An edit to the tracks keeps the list rox held before it. Before sending, rox asks the
//!   service with the token of its last read, and sends only when the playlist is unchanged or
//!   still holds that list. Otherwise the edit isn't sent and the playlist is read again.
//! - An edit marks its playlist unsent before writing, and the plugin's answer clears the mark.
//!   A failed edit leaves a mark only a whole read clears, so no later edit is sent on top of it.
//!   A refresh reads any unheld playlist still marked in full, with no token.
//! - A refresh deletes a playlist rox is still waiting to have made when no create for it is
//!   queued, and never makes again one rox is deleting on the service.
//!
//! A mirror is never a kept collection, even when the two share an id: its tracks are picked
//! rows, so they stay out of the library's views, and nothing here touches `source_members`
//! beyond the pick.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use gpui::{App, Entity, Global};
use serde_json::{Value, json};

use rox_library::rusqlite::{self, Connection};
use rox_library::{source_playlists, store};
use rox_plugins::wire::{self, CreatedPlaylist, MAX_PLAYLIST_ITEMS, PlaylistsAnswer};
use rox_plugins::{Host, Status};

use crate::catalog::{Library, LibraryEvent};
use crate::plugins::{await_first_apply, host_for};

/// The edits a plugin's manifest lets rox make to its service's playlists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Edits {
    pub create: bool,
    pub rename: bool,
    pub delete: bool,
    pub items: bool,
}

/// What a running plugin allows, or `None` when it isn't running or lists no playlists. A
/// stopped plugin's mirrors are read only until it runs again.
pub fn edits(source: &str) -> Option<Edits> {
    let running = crate::plugins::running(source)?;
    if matches!(running.host.status(), Status::Stopped(_)) {
        return None;
    }

    let decl = running
        .host
        .manifest()
        .capabilities
        .source
        .as_ref()?
        .playlists?;

    Some(Edits {
        create: decl.create,
        rename: decl.rename,
        delete: decl.delete,
        items: decl.items,
    })
}

pub(crate) fn lists(host: &Host) -> bool {
    host.manifest()
        .capabilities
        .source
        .as_ref()
        .is_some_and(|cap| cap.playlists.is_some())
}

/// The running plugins rox can make a playlist on, as `(source, label)`.
pub fn creators() -> Vec<(String, String)> {
    crate::plugins::live_sources()
        .into_iter()
        .filter(|(source, _)| edits(source).is_some_and(|edits| edits.create))
        .collect()
}

/// What each running plugin's mirrors took when the panels last heard.
static OFFERED: LazyLock<Mutex<HashMap<String, Edits>>> = LazyLock::new(Default::default);

/// Tells the panels when the edits a plugin's mirrors take moved: a plugin started, stopped, or
/// was switched on or off. The Playlists panel builds its menus from them.
pub fn offers_moved(library: &Entity<Library>, cx: &mut App) {
    let offered: HashMap<String, Edits> = crate::plugins::live_sources()
        .into_iter()
        .filter_map(|(source, _)| Some((source.clone(), edits(&source)?)))
        .collect();

    let moved = {
        let mut last = OFFERED.lock().unwrap_or_else(PoisonError::into_inner);
        let moved = *last != offered;
        *last = offered;
        moved
    };
    if moved {
        library.update(cx, |_, cx| cx.emit(LibraryEvent::PlaylistsChanged));
    }
}

/// An edit on its way, holding what it sends as it stood when the user made it.
#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    Create {
        name: String,
        items: Vec<String>,
    },
    Rename(String),
    Delete,
    /// `base` is the list rox took the service to hold when the user made the edit. The edit
    /// goes only while the service still holds it.
    Set {
        items: Vec<String>,
        base: Option<Vec<String>>,
    },
}

/// Why an edit didn't reach the service.
#[derive(Clone, Debug, PartialEq)]
pub enum Failed {
    /// The plugin wasn't running to take it.
    Offline,
    Refused(String),
    /// The service's playlist isn't what rox held when the edit was made, or an earlier edit to
    /// it failed. Nothing was sent, and rox read the playlist again.
    Moved,
}

/// The edit and the playlist it's for. `remote` is the service's id as the edit was made, so a
/// row id rox reuses never sends it to another playlist.
#[derive(Clone, Debug)]
pub(crate) struct Sending {
    pub(crate) source: String,
    pub(crate) playlist_id: i64,
    pub(crate) remote: Option<String>,
    pub(crate) edit: Edit,
}

/// What a sent edit settled to.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Delivered {
    /// The id a create was answered with.
    made: Option<String>,
    /// rox read the playlist again after the edit and took what the service holds.
    reread: bool,
}

struct Queued {
    library: Entity<Library>,
    db_path: PathBuf,
    name: String,
    sending: Sending,
}

impl Queued {
    fn is_for(&self, source: &str, playlist_id: i64, remote: Option<&str>) -> bool {
        let sending = &self.sending;
        sending.source == source
            && sending.playlist_id == playlist_id
            && (sending.remote.is_none() || sending.remote.as_deref() == remote)
    }
}

#[derive(Default)]
struct Outbox {
    queue: VecDeque<Queued>,
    sending: bool,
}

impl Global for Outbox {}

/// Per source, what rox has under way on its service. Shared with the reads on background
/// threads, which ask it inside their write transactions. Nothing holds this lock across a
/// database call, or a UI write waiting on a read's transaction could wait on it in turn.
#[derive(Default)]
struct Activity {
    held: HashMap<i64, usize>,
    making: HashSet<i64>,
    /// `(row, the service's id once known)`: a create answered after the delete brings the id.
    deleting: Vec<(i64, Option<String>)>,
    /// The list a held mirror had before the user's edit was written.
    base: HashMap<i64, Vec<String>>,
}

static ACTIVITY: LazyLock<Mutex<HashMap<String, Activity>>> = LazyLock::new(Default::default);

static LOCKS: LazyLock<Mutex<HashMap<String, Arc<Mutex<()>>>>> = LazyLock::new(Default::default);

/// Per library file, so a Library only drops its own steps.
static REWRITTEN: LazyLock<Mutex<HashMap<PathBuf, Vec<Rewritten>>>> =
    LazyLock::new(Default::default);

/// A mirror whose rows a read changed or deleted, or every mirror of a source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Rewritten {
    Playlist(i64),
    Source(String),
}

fn activity<T>(source: &str, f: impl FnOnce(&mut Activity) -> T) -> T {
    let mut all = ACTIVITY.lock().unwrap_or_else(PoisonError::into_inner);
    f(all.entry(source.to_string()).or_default())
}

fn source_lock(source: &str) -> Arc<Mutex<()>> {
    LOCKS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .entry(source.to_string())
        .or_default()
        .clone()
}

fn note(source: &str, playlist_id: i64, sending: bool) {
    activity(source, |activity| {
        let count = activity.held.entry(playlist_id).or_default();
        match sending {
            true => *count += 1,
            false => *count = count.saturating_sub(1),
        }
        if *count == 0 {
            activity.held.remove(&playlist_id);
        }
    });
}

fn is_held(source: &str, playlist_id: i64) -> bool {
    activity(source, |activity| activity.held.contains_key(&playlist_id))
}

/// A read's check before it writes over a mirror. One whose rows it will rewrite is named
/// first, so an undo step on them is gone before the write commits.
fn held_or_rewritten(db_path: &Path, source: &str, playlist_id: i64, rewrites: bool) -> bool {
    let held = is_held(source, playlist_id);
    if !held && rewrites {
        rewrote(db_path, Rewritten::Playlist(playlist_id));
    }

    held
}

fn is_deleting(source: &str, remote: &str) -> bool {
    activity(source, |activity| {
        activity
            .deleting
            .iter()
            .any(|(_, known)| known.as_deref() == Some(remote))
    })
}

/// The mirrors a read rewrote, whose undo steps name rows that are gone.
pub(crate) fn take_rewritten(db_path: &Path) -> Vec<Rewritten> {
    REWRITTEN
        .lock()
        .ok()
        .and_then(|mut all| all.remove(db_path))
        .unwrap_or_default()
}

fn rewrote(db_path: &Path, rewritten: Rewritten) {
    if let Ok(mut all) = REWRITTEN.lock() {
        all.entry(db_path.to_path_buf())
            .or_default()
            .push(rewritten);
    }
}

/// An edit the user is making to mirrors, held from before rox's own write until it's queued.
/// Dropping it lets go of the hold, and the queued edit holds on from there.
pub(crate) struct Hold {
    held: Vec<(String, i64)>,
    based: Vec<(String, i64)>,
}

impl Drop for Hold {
    fn drop(&mut self) {
        for (source, playlist_id) in &self.held {
            note(source, *playlist_id, false);
        }
        for (source, playlist_id) in &self.based {
            activity(source, |activity| activity.base.remove(playlist_id));
        }
    }
}

/// Holds the mirrors among `ids`, keeps the list each holds, and marks them unsent. Called
/// before rox writes the edit. A mark that can't be written refuses the edit: a plugin that
/// stops before answering would leave an edit nothing reads back.
pub(crate) fn hold(
    conn: &Connection,
    ids: impl IntoIterator<Item = i64>,
) -> rusqlite::Result<Hold> {
    let ids: HashSet<i64> = ids.into_iter().collect();
    let held: Vec<(String, i64)> = ids
        .into_iter()
        .filter_map(|id| Some((source_playlists::owner(conn, id).ok()??, id)))
        .collect();

    for (source, id) in &held {
        note(source, *id, true);
    }
    let mut hold = Hold {
        held,
        based: Vec::new(),
    };

    for (source, id) in &hold.held {
        let had = activity(source, |activity| activity.base.contains_key(id));
        if had {
            continue;
        }

        let items = source_playlists::items(conn, *id)?;
        activity(source, |activity| activity.base.insert(*id, items));
        hold.based.push((source.clone(), *id));
    }

    let marked: Vec<i64> = hold.held.iter().map(|(_, id)| *id).collect();
    source_playlists::mark_unsent(conn, &marked)?;

    Ok(hold)
}

/// Makes the row for a playlist rox asks the service to make. It's known as being made before
/// it commits, so no refresh takes it for one left behind.
pub(crate) fn make(conn: &mut Connection, source: &str, name: &str) -> rusqlite::Result<i64> {
    let tx = store::write_transaction(conn)?;
    let id = source_playlists::create(&tx, source, name, now())?;
    activity(source, |activity| activity.making.insert(id));

    match tx.commit() {
        Ok(()) => Ok(id),
        Err(e) => {
            unmake(source, id);
            Err(e)
        }
    }
}

/// The row [`make`] made won't be asked for, so the next refresh drops it.
pub(crate) fn unmake(source: &str, playlist_id: i64) {
    activity(source, |activity| activity.making.remove(&playlist_id));
}

/// Marks a mirror as being deleted before its row goes, so no refresh makes it again.
pub(crate) fn deleting(source: &str, playlist_id: i64, remote: Option<String>) {
    activity(source, |activity| {
        activity.deleting.push((playlist_id, remote));
    });
}

pub(crate) fn not_deleting(source: &str, playlist_id: i64, remote: Option<&str>) {
    activity(source, |activity| {
        let at = activity
            .deleting
            .iter()
            .position(|(id, known)| *id == playlist_id && known.as_deref() == remote);
        if let Some(at) = at {
            activity.deleting.remove(at);
        }
    });
}

/// Called from inside a `Library` method, so nothing here reads the Library: the caller hands
/// over what the send needs.
#[allow(clippy::too_many_arguments)]
pub(crate) fn push(
    library: Entity<Library>,
    db_path: PathBuf,
    source: &str,
    playlist_id: i64,
    remote: Option<String>,
    name: &str,
    edit: Edit,
    cx: &mut App,
) {
    // A list carries the one rox held before the edit, kept by the hold.
    let edit = match edit {
        Edit::Set { items, base: None } => Edit::Set {
            items,
            base: activity(source, |activity| activity.base.get(&playlist_id).cloned()),
        },
        edit => edit,
    };

    let outbox = cx.default_global::<Outbox>();

    // A later list or name takes the place of one still waiting, and keeps what it was built
    // on. A create still waiting takes the list too, and a delete drops whatever waits before
    // it on that playlist.
    let waiting = outbox.queue.iter_mut().find(|queued| {
        queued.is_for(source, playlist_id, remote.as_deref())
            && matches!(
                (&queued.sending.edit, &edit),
                (Edit::Set { .. }, Edit::Set { .. })
                    | (Edit::Rename(_), Edit::Rename(_))
                    | (Edit::Create { .. }, Edit::Set { .. } | Edit::Rename(_))
            )
    });
    if let Some(queued) = waiting {
        match (&mut queued.sending.edit, edit) {
            (Edit::Set { items, .. }, Edit::Set { items: newer, .. }) => *items = newer,
            (Edit::Rename(name), Edit::Rename(newer)) => *name = newer,
            (Edit::Create { items, .. }, Edit::Set { items: newer, .. }) => *items = newer,
            (Edit::Create { name, .. }, Edit::Rename(newer)) => *name = newer,
            _ => {}
        }
        queued.name = name.to_string();
        return;
    }

    if edit == Edit::Delete {
        let dropped: Vec<Edit> = outbox
            .queue
            .iter()
            .filter(|queued| queued.sending.edit != Edit::Delete)
            .filter(|queued| queued.is_for(source, playlist_id, remote.as_deref()))
            .map(|queued| queued.sending.edit.clone())
            .collect();
        outbox.queue.retain(|queued| {
            queued.sending.edit == Edit::Delete
                || !queued.is_for(source, playlist_id, remote.as_deref())
        });
        for _ in &dropped {
            note(source, playlist_id, false);
        }

        // The service never heard of it, so there's nothing to delete there.
        let unmade = dropped
            .iter()
            .any(|edit| matches!(edit, Edit::Create { .. }));
        if unmade {
            unmake(source, playlist_id);
            not_deleting(source, playlist_id, None);
            return;
        }
    }

    note(source, playlist_id, true);
    outbox.queue.push_back(Queued {
        library,
        db_path,
        name: name.to_string(),
        sending: Sending {
            source: source.to_string(),
            playlist_id,
            remote,
            edit,
        },
    });

    drain(cx);
}

/// Drops what's waiting for a plugin that's being removed. Nothing more reaches its service.
pub fn forget(source: &str, db_path: &Path, cx: &mut App) {
    let outbox = cx.default_global::<Outbox>();
    let dropped: Vec<i64> = outbox
        .queue
        .iter()
        .filter(|queued| queued.sending.source == source)
        .map(|queued| queued.sending.playlist_id)
        .collect();
    outbox
        .queue
        .retain(|queued| queued.sending.source != source);

    for playlist_id in dropped {
        note(source, playlist_id, false);
    }
    activity(source, |activity| {
        activity.making.clear();
        activity.deleting.clear();
    });
    rewrote(db_path, Rewritten::Source(source.to_string()));
}

fn drain(cx: &mut App) {
    let outbox = cx.default_global::<Outbox>();
    if outbox.sending {
        return;
    }
    let Some(queued) = outbox.queue.pop_front() else {
        return;
    };
    outbox.sending = true;

    let db_path = queued.db_path.clone();
    let sending = queued.sending.clone();
    let call = cx.background_executor().spawn(async move {
        await_first_apply(&sending.source);
        deliver(&db_path, &sending)
    });

    cx.spawn(async move |cx| {
        let answer = call.await;

        cx.update(|cx| {
            let Queued {
                library,
                name,
                sending,
                ..
            } = queued;
            let Sending {
                source,
                playlist_id,
                ..
            } = sending;

            match &answer {
                // Edits queued behind a create it answered go to the playlist it made.
                Ok(delivered) => {
                    if let Some(made) = &delivered.made {
                        let outbox = cx.default_global::<Outbox>();
                        for queued in &mut outbox.queue {
                            if queued.is_for(&source, playlist_id, None) {
                                queued.sending.remote = Some(made.clone());
                            }
                        }
                    }
                    if delivered.reread {
                        library.update(cx, |library, cx| library.reload_projection(cx));
                    }
                }

                Err(failed) => {
                    log::warn!("{source}: a playlist edit on {name:?}: {failed:?}");
                    library.update(cx, |library, cx| {
                        library.playlist_refused(playlist_id, &name, failed, cx);
                    });
                }
            }
            offers_moved(&library, cx);

            cx.default_global::<Outbox>().sending = false;
            drain(cx);
        })
        .ok();
    })
    .detach();
}

/// Sends one edit and settles rox's side of it, holding the source's lock throughout. A failure
/// leaves the playlist marked as failed and puts back what the service holds when the plugin is
/// there to ask, or leaves the mark for its next start when it isn't.
pub(crate) fn deliver(db_path: &Path, sending: &Sending) -> Result<Delivered, Failed> {
    let Sending {
        source,
        playlist_id,
        ..
    } = sending;
    let playlist_id = *playlist_id;

    let lock = source_lock(source);
    let _locked = lock.lock().unwrap_or_else(PoisonError::into_inner);

    let host = host_for(source).ok();
    let mut conn = store::open(db_path);
    let sent = match (&host, &conn) {
        (None, _) => Err(Failed::Offline),
        (Some(_), Err(e)) => Err(Failed::Refused(e.to_string())),
        (Some(host), Ok(conn)) => send(host, conn, sending),
    };

    match &sending.edit {
        Edit::Create { .. } => unmake(source, playlist_id),

        Edit::Delete => not_deleting(source, playlist_id, sending.remote.as_deref()),

        _ => {}
    }
    note(source, playlist_id, false);

    let Ok(conn) = conn.as_mut() else {
        return sent.map(|sent| Delivered {
            made: sent.made,
            reread: false,
        });
    };

    match (sent, &host) {
        (Ok(sent), Some(host)) => {
            let reread = settle_sent(host, db_path, conn, sending, &sent);
            Ok(Delivered {
                made: sent.made,
                reread,
            })
        }

        (Ok(sent), None) => Ok(Delivered {
            made: sent.made,
            reread: false,
        }),

        (Err(failed), host) => {
            if let Err(e) = source_playlists::mark_failed(conn, playlist_id) {
                log::warn!("{source}: marking playlist {playlist_id}'s edit failed: {e}");
            }
            match host {
                Some(host) => refresh_locked(host, db_path, conn, source),
                None => drop_unmade(db_path, conn, source),
            };

            Err(failed)
        }
    }
}

/// What the plugin answered an edit with.
#[derive(Debug, Default)]
struct Sent {
    made: Option<String>,
    token: Option<String>,
    /// The list the edit put on the service.
    wrote: Option<Vec<String>>,
}

/// Makes the call. An edit to the tracks first checks the service still holds what the edit was
/// built on.
fn send(host: &Host, conn: &Connection, sending: &Sending) -> Result<Sent, Failed> {
    let Sending {
        source,
        playlist_id,
        remote,
        edit,
    } = sending;

    let mirror = source_playlists::mirror(conn, source, *playlist_id)
        .map_err(|e| Failed::Refused(e.to_string()))?;
    let known = || {
        remote
            .clone()
            .ok_or_else(|| Failed::Refused("the service gave this playlist no id".to_string()))
    };
    let token = |token: &str| (!token.is_empty()).then(|| token.to_string());
    let timeout = host.timeouts().listing;

    match edit {
        Edit::Create { name, items } => {
            let params = json!({ "name": name, "items": capped(items)? });
            let answer = host.call("source.playlist_create", fits(params)?, timeout)?;
            let made: CreatedPlaylist = wire::decode(answer)?;

            source_playlists::set_remote(conn, source, *playlist_id, &made.id)
                .map_err(|e| Failed::Refused(e.to_string()))?;
            activity(source, |activity| {
                let deleted = activity
                    .deleting
                    .iter_mut()
                    .find(|(id, known)| id == playlist_id && known.is_none());
                if let Some((_, known)) = deleted {
                    *known = Some(made.id.clone());
                }
            });

            Ok(Sent {
                made: Some(made.id),
                token: made.token,
                wrote: Some(items.clone()),
            })
        }

        // A name or a delete carries none of the service's tracks, so neither has anything of
        // the service's to lose and neither is checked. A token a rename answers with stands for
        // a list rox hasn't read, and keeping it would let the next set pass its check over
        // tracks the service gained since, so it's dropped.
        Edit::Rename(name) => {
            let params = json!({ "id": known()?, "name": name });
            let answer = host.call("source.playlist_rename", params, timeout)?;
            wire::written(answer)?;
            Ok(Sent::default())
        }

        // A playlist the service never made has nothing to delete there.
        Edit::Delete => {
            let Some(id) = remote else {
                return Ok(Sent::default());
            };

            host.call("source.playlist_delete", json!({ "id": id }), timeout)?;
            Ok(Sent::default())
        }

        Edit::Set { items, base } => {
            // Deleted in rox since: its delete goes next.
            let Some(mirror) = mirror else {
                return Ok(Sent::default());
            };
            if mirror.failed {
                return Err(Failed::Moved);
            }

            let current = unmoved(host, source, &known()?, &mirror.token, base.as_deref())?;
            let mut params = json!({ "id": known()?, "items": capped(items)? });
            if let Some(token) = token(&current) {
                params["token"] = token.into();
            }

            let answer = host.call("source.playlist_set", fits(params)?, timeout)?;
            let written = wire::written(answer)?;
            Ok(Sent {
                token: written.token,
                wrote: Some(items.clone()),
                ..Sent::default()
            })
        }
    }
}

impl From<String> for Failed {
    fn from(e: String) -> Failed {
        Failed::Refused(e)
    }
}

/// Asks the service for the playlist with the token rox last read, and returns the token it
/// stands at when it holds what the edit was built on: unchanged, or changed to the same list,
/// as a plugin with no tokens always answers.
fn unmoved(
    host: &Host,
    source: &str,
    remote: &str,
    token: &str,
    base: Option<&[String]>,
) -> Result<String, Failed> {
    let read = crate::plugins::fetch_collection_upto(host, remote, token, MAX_PLAYLIST_ITEMS)?;
    let Some((tracks, at, whole)) = read else {
        return Ok(token.to_string());
    };

    let held = tracks.iter().map(|track| track.key.as_str());
    let same = whole && base.is_some_and(|base| held.eq(base.iter().map(String::as_str)));
    if !same {
        log::info!("{source}: playlist {remote} moved on its service since rox read it");
        return Err(Failed::Moved);
    }

    Ok(at)
}

/// The settling after the service took an edit: the unsent mark goes, the token is learned so
/// the next edit's check costs one call, and a playlist a failed edit left marked is read again
/// once nothing else is on its way. Returns whether rox took the service's list.
fn settle_sent(
    host: &Host,
    db_path: &Path,
    conn: &mut Connection,
    sending: &Sending,
    sent: &Sent,
) -> bool {
    let Sending {
        source,
        playlist_id,
        ..
    } = sending;
    let playlist_id = *playlist_id;

    let confirmed = source_playlists::confirm(conn, playlist_id, |id| is_held(source, id));
    if let Err(e) = confirmed {
        log::warn!("{source}: clearing playlist {playlist_id}'s unsent mark: {e}");
    }

    let Ok(Some(mirror)) = source_playlists::mirror(conn, source, playlist_id) else {
        return false;
    };
    let mut reread = false;

    match (&sent.token, &sent.wrote) {
        (Some(token), _) => {
            if let Err(e) = source_playlists::set_token(conn, playlist_id, token) {
                log::warn!("{source}: keeping playlist {playlist_id}'s token: {e}");
            }
        }

        // No token came back, so a read learns it and checks the service holds what was sent.
        (None, Some(wrote)) => {
            reread = check_written(host, db_path, conn, source, &mirror, wrote);
        }

        (None, None) => {}
    }

    let failed = source_playlists::mirror(conn, source, playlist_id)
        .ok()
        .flatten()
        .filter(|mirror| mirror.failed && !is_held(source, playlist_id));
    if let Some(mirror) = failed {
        reread |= reread_mirror(host, db_path, conn, source, &mirror, "");
    }

    reread
}

/// Reads the playlist rox just wrote. One that holds what was sent gives its token, and one that
/// holds anything else is taken as the service's.
fn check_written(
    host: &Host,
    db_path: &Path,
    conn: &mut Connection,
    source: &str,
    mirror: &source_playlists::Mirror,
    wrote: &[String],
) -> bool {
    let Some(remote) = &mirror.remote else {
        return false;
    };

    let read = crate::plugins::fetch_collection_upto(host, remote, "", MAX_PLAYLIST_ITEMS);
    let (tracks, token, whole) = match read {
        Ok(Some(read)) => read,
        Ok(None) => return false,
        Err(e) => {
            log::info!("{source}: reading playlist {remote} after an edit: {e}");
            return false;
        }
    };

    let held = tracks.iter().map(|track| track.key.as_str());
    if whole && held.eq(wrote.iter().map(String::as_str)) {
        if let Err(e) = source_playlists::set_token(conn, mirror.id, &token) {
            log::warn!("{source}: keeping playlist {remote}'s token: {e}");
        }
        return false;
    }

    // A later edit holds it, so the mark keeps that edit from going out on top of this list.
    if is_held(source, mirror.id) {
        log::info!("{source}: playlist {remote} doesn't hold what rox sent");
        if let Err(e) = source_playlists::mark_failed(conn, mirror.id) {
            log::warn!("{source}: marking playlist {remote}: {e}");
        }
        return false;
    }

    take_read(db_path, conn, source, mirror, tracks, &token, whole)
}

fn capped(items: &[String]) -> Result<&[String], Failed> {
    match items.len() > MAX_PLAYLIST_ITEMS {
        true => Err(Failed::Refused(format!(
            "the playlist holds more than {MAX_PLAYLIST_ITEMS} tracks"
        ))),
        false => Ok(items),
    }
}

// The plugin holds its own lines to the cap rox holds it to, so a longer request would fail
// on the far side in a way it can't answer.
fn fits(params: Value) -> Result<Value, Failed> {
    let size = serde_json::to_vec(&params).map_or(usize::MAX, |bytes| bytes.len());
    match size > wire::MAX_FRAME {
        true => Err(Failed::Refused(format!(
            "the request would be {size} bytes, past {}",
            wire::MAX_FRAME
        ))),
        false => Ok(params),
    }
}

fn list(host: &Host) -> Result<Vec<(String, String)>, String> {
    let answer = host.call("source.playlists", Value::Null, host.timeouts().listing)?;
    let answer: PlaylistsAnswer = wire::decode(answer)?;

    Ok(answer
        .playlists
        .into_iter()
        .map(|playlist| (playlist.id, playlist.name))
        .collect())
}

/// Reads one mirror from its service, from scratch when `token` is empty, and stops once it's
/// past the cap. Returns whether the entries changed or it became whole.
fn reread_mirror(
    host: &Host,
    db_path: &Path,
    conn: &mut Connection,
    source: &str,
    mirror: &source_playlists::Mirror,
    token: &str,
) -> bool {
    let Some(remote) = &mirror.remote else {
        return false;
    };

    let fetched = crate::plugins::fetch_collection_upto(host, remote, token, MAX_PLAYLIST_ITEMS);
    match fetched {
        Ok(Some((tracks, token, whole))) => {
            take_read(db_path, conn, source, mirror, tracks, &token, whole)
        }
        Ok(None) => false,
        Err(e) => {
            log::info!("{source}: reading playlist {remote}: {e}");
            false
        }
    }
}

fn take_read(
    db_path: &Path,
    conn: &mut Connection,
    source: &str,
    mirror: &source_playlists::Mirror,
    tracks: Vec<rox_library::members::PluginTrack>,
    token: &str,
    whole: bool,
) -> bool {
    let tracks = crate::plugins::declared_only(source, tracks);
    let read = source_playlists::Read {
        tracks: &tracks,
        token,
        whole,
    };
    let written = source_playlists::set_entries(conn, source, mirror.id, &read, |id, rewrites| {
        held_or_rewritten(db_path, source, id, rewrites)
    });

    written.unwrap_or_else(|e| {
        log::warn!("{source}: keeping playlist {}: {e}", mirror.id);
        false
    })
}

fn drop_unmade(db_path: &Path, conn: &mut Connection, source: &str) -> bool {
    let dropped = source_playlists::drop_unmade(conn, source, |id| {
        let making = activity(source, |activity| activity.making.contains(&id));
        if !making {
            rewrote(db_path, Rewritten::Playlist(id));
        }

        making
    });

    match dropped {
        Ok(dropped) => !dropped.is_empty(),
        Err(e) => {
            log::warn!("{source}: dropping playlists it never made: {e}");
            false
        }
    }
}

/// Refreshes the source's playlists when its plugin is there to ask.
pub(crate) fn reread(db_path: &Path, source: &str) -> bool {
    host_for(source).is_ok_and(|host| refresh(&host, db_path, source))
}

/// Lists the plugin's playlists and reads each one whose token moved, or in full when rox holds
/// an edit it never had confirmed. A plugin that stopped declaring them has its mirrors deleted
/// from rox. Returns whether anything changed.
pub(crate) fn refresh(host: &Host, db_path: &Path, source: &str) -> bool {
    let lock = source_lock(source);
    let _locked = lock.lock().unwrap_or_else(PoisonError::into_inner);

    match store::open(db_path) {
        Ok(mut conn) => refresh_locked(host, db_path, &mut conn, source),
        Err(e) => {
            log::warn!("{source}: opening the library for playlists: {e}");
            false
        }
    }
}

fn refresh_locked(host: &Host, db_path: &Path, conn: &mut Connection, source: &str) -> bool {
    if !lists(host) {
        let had = source_playlists::mirrors(conn, source).is_ok_and(|had| !had.is_empty());
        if !had {
            return false;
        }

        rewrote(db_path, Rewritten::Source(source.to_string()));
        return match source_playlists::clear_source(conn, source) {
            Ok(cleared) => cleared > 0,
            Err(e) => {
                log::warn!("{source}: dropping the playlists it no longer lists: {e}");
                false
            }
        };
    }

    // A listing that fails changes nothing rox holds, the unanswered creates included.
    let listed = match list(host) {
        Ok(listed) => listed,
        Err(e) => {
            log::info!("{source}: no playlists: {e}");
            return false;
        }
    };
    let mut changed = drop_unmade(db_path, conn, source);

    let put = source_playlists::put_listed(
        conn,
        source,
        &listed,
        |id| held_or_rewritten(db_path, source, id, true),
        |remote| is_deleting(source, remote),
        now(),
    );
    match put {
        Ok(rows) => changed |= !rows.is_empty(),
        Err(e) => {
            log::warn!("{source}: keeping its playlists: {e}");
            return changed;
        }
    }

    let mirrors = source_playlists::mirrors(conn, source).unwrap_or_default();
    for mirror in &mirrors {
        if is_held(source, mirror.id) {
            continue;
        }

        let token = match mirror.unsent {
            true => "",
            false => mirror.token.as_str(),
        };
        changed |= reread_mirror(host, db_path, conn, source, mirror, token);
    }

    changed
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::Duration;

    use rox_library::rusqlite::Connection;
    use rox_library::{playlist_undo, playlists};
    use rox_plugins::{HostConfig, Kind, manifest};

    use super::*;

    const ECHO: &str = "plugin:echo";

    /// The fixture copied with `playlists` declared as given, so the shared one stays as it is.
    fn echo(tmp: &tempfile::TempDir, playlists: Value, config: Value) -> Option<Host> {
        let from =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../rox-plugins/tests/fixtures/echo");
        let dir = tmp.path().join("echo");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy(from.join("echo.py"), dir.join("echo.py")).unwrap();

        let mut manifest: Value =
            serde_json::from_slice(&std::fs::read(from.join("plugin.json")).unwrap()).unwrap();
        if !playlists.is_null() {
            manifest["capabilities"]["source"]["playlists"] = playlists;
        }
        std::fs::write(dir.join("plugin.json"), manifest.to_string()).unwrap();

        let manifest = manifest::load(&dir, Kind::Plugin).expect("the copy's manifest loads");
        if let Err(e) = manifest::entry_for(&manifest, &dir) {
            eprintln!("skipping the echo fixture tests: {e}");
            return None;
        }

        let mut config = HostConfig::new(dir, manifest, config, tmp.path().join("data"));
        config.backoff = [Duration::ZERO; 4];
        config.timeouts.listing = Duration::from_millis(1500);

        Some(Host::new(config))
    }

    fn all_edits() -> Value {
        json!({ "create": true, "rename": true, "delete": true, "items": true })
    }

    fn library(tmp: &tempfile::TempDir) -> (PathBuf, Connection) {
        let db_path = tmp.path().join("library.db");
        let conn = store::open(&db_path).unwrap();
        store::init_schema(&conn).unwrap();

        (db_path, conn)
    }

    fn mirror(conn: &Connection, remote: &str) -> i64 {
        mirror_of(conn, ECHO, remote)
    }

    fn mirror_of(conn: &Connection, source: &str, remote: &str) -> i64 {
        source_playlists::mirrors(conn, source)
            .unwrap()
            .into_iter()
            .find(|mirror| mirror.remote.as_deref() == Some(remote))
            .map(|mirror| mirror.id)
            .expect("the mirror is there")
    }

    fn served(host: &Host, remote: &str) -> Vec<String> {
        let read = crate::plugins::fetch_collection(host, remote, "")
            .unwrap()
            .unwrap();
        read.0.into_iter().map(|track| track.key).collect()
    }

    fn unsent(conn: &Connection, playlist_id: i64) -> bool {
        conn.query_row(
            "SELECT unsent FROM playlists WHERE id = ?1",
            [playlist_id],
            |row| row.get::<_, i64>(0),
        )
        .unwrap()
            != 0
    }

    fn failed(conn: &Connection, source: &str, playlist_id: i64) -> bool {
        source_playlists::mirror(conn, source, playlist_id)
            .unwrap()
            .unwrap()
            .failed
    }

    fn sending(source: &str, playlist_id: i64, remote: Option<&str>, edit: Edit) -> Sending {
        Sending {
            source: source.to_string(),
            playlist_id,
            remote: remote.map(str::to_string),
            edit,
        }
    }

    /// What the Library does for a user's edit up to the queue: hold, write, and hold on as
    /// queued. The returned edit is what goes out, built on the list rox held before.
    fn drop_first_locally(conn: &mut Connection, playlist_id: i64) -> Edit {
        let base = source_playlists::items(conn, playlist_id).unwrap();
        let _hold = hold(conn, [playlist_id]).unwrap();
        let first = playlists::tracks(conn, playlist_id).unwrap()[0].member_id;
        playlists::remove_members(conn, &[first], 2).unwrap();

        let source = source_playlists::owner(conn, playlist_id).unwrap().unwrap();
        note(&source, playlist_id, true);
        Edit::Set {
            items: source_playlists::items(conn, playlist_id).unwrap(),
            base: Some(base),
        }
    }

    fn items_of(edit: &Edit) -> &[String] {
        match edit {
            Edit::Set { items, .. } => items,
            _ => &[],
        }
    }

    /// Runs `host` as the source's plugin until dropped.
    struct Running(&'static str);

    impl Running {
        fn start(source: &'static str, host: &Host) -> Running {
            crate::plugins::run_for_test(source, host.clone());
            Running(source)
        }
    }

    impl Drop for Running {
        fn drop(&mut self) {
            crate::plugins::stop_for_test(self.0);
        }
    }

    #[test]
    fn a_refresh_mirrors_each_playlist_and_an_unchanged_one_costs_one_call() {
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = echo(&tmp, json!({}), json!({})) else {
            return;
        };
        let (db_path, conn) = library(&tmp);

        assert!(refresh(&host, &db_path, ECHO));
        let p1 = mirror(&conn, "p1");
        assert_eq!(source_playlists::items(&conn, p1).unwrap(), ["t1", "t2"]);
        assert_eq!(playlists::list(&conn).unwrap()[0].name, "Road Trip");

        assert!(
            !refresh(&host, &db_path, ECHO),
            "the token says nothing moved"
        );

        host.call(
            "source.playlist_set",
            json!({ "id": "p1", "items": ["t3"] }),
            host.timeouts().listing,
        )
        .unwrap();
        assert!(refresh(&host, &db_path, ECHO));
        assert_eq!(source_playlists::items(&conn, p1).unwrap(), ["t3"]);

        host.call(
            "source.playlist_delete",
            json!({ "id": "p1" }),
            host.timeouts().listing,
        )
        .unwrap();
        assert!(refresh(&host, &db_path, ECHO));
        assert!(source_playlists::mirrors(&conn, ECHO).unwrap().is_empty());

        host.stop("test over");
    }

    #[test]
    fn a_plugin_that_stops_listing_playlists_has_its_mirrors_deleted_from_rox() {
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = echo(&tmp, Value::Null, json!({})) else {
            return;
        };
        let (db_path, mut conn) = library(&tmp);
        let kept = [("p1".to_string(), "Road Trip".to_string())];
        source_playlists::put_listed(&mut conn, ECHO, &kept, |_| false, |_| false, 1).unwrap();

        assert!(refresh(&host, &db_path, ECHO));
        assert!(source_playlists::mirrors(&conn, ECHO).unwrap().is_empty());

        host.stop("test over");
    }

    #[test]
    fn each_edit_reaches_the_service() {
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = echo(&tmp, all_edits(), json!({})) else {
            return;
        };
        let (db_path, mut conn) = library(&tmp);
        refresh(&host, &db_path, ECHO);
        let p1 = mirror(&conn, "p1");

        let made = source_playlists::create(&conn, ECHO, "Fresh", 1).unwrap();
        let create = Edit::Create {
            name: "Fresh".into(),
            items: vec!["t1".into()],
        };
        let sent = send(&host, &conn, &sending(ECHO, made, None, create)).unwrap();
        let remote = source_playlists::remote(&conn, made).unwrap().unwrap();
        assert_eq!(served(&host, &remote), ["t1"]);
        assert_eq!(sent.token, Some(format!("{remote}-v1")));

        let rename = Edit::Rename("Longer Trip".into());
        send(&host, &conn, &sending(ECHO, p1, Some("p1"), rename)).unwrap();
        let named = list(&host).unwrap();
        assert!(named.contains(&("p1".to_string(), "Longer Trip".to_string())));

        // The rename moved the token past rox's read, and the list it was built on still holds.
        let set = Edit::Set {
            items: vec!["t2".into(), "t1".into()],
            base: Some(vec!["t1".into(), "t2".into()]),
        };
        send(&host, &conn, &sending(ECHO, p1, Some("p1"), set)).unwrap();
        assert_eq!(served(&host, "p1"), ["t2", "t1"]);

        playlists::delete(&mut conn, made).unwrap();
        let delete = sending(ECHO, made, Some(&remote), Edit::Delete);
        send(&host, &conn, &delete).unwrap();
        assert!(!list(&host).unwrap().iter().any(|(id, _)| *id == remote));

        host.stop("test over");
    }

    #[test]
    fn a_refused_edit_puts_back_what_the_service_holds() {
        const SOURCE: &str = "plugin:echo-refused-set";
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = echo(&tmp, all_edits(), json!({"refuse": "source.playlist_set"})) else {
            return;
        };
        let (db_path, mut conn) = library(&tmp);
        refresh(&host, &db_path, SOURCE);
        let p1 = mirror_of(&conn, SOURCE, "p1");
        let _running = Running::start(SOURCE, &host);

        let edit = drop_first_locally(&mut conn, p1);
        assert_eq!(items_of(&edit), ["t2"]);
        take_rewritten(&db_path);

        let failed = deliver(&db_path, &sending(SOURCE, p1, Some("p1"), edit)).unwrap_err();
        assert!(
            matches!(&failed, Failed::Refused(e) if e.contains("read only")),
            "{failed:?}"
        );

        assert_eq!(source_playlists::items(&conn, p1).unwrap(), ["t1", "t2"]);
        assert!(!unsent(&conn, p1));
        assert!(take_rewritten(&db_path).contains(&Rewritten::Playlist(p1)));

        host.stop("test over");
    }

    #[test]
    fn a_refused_delete_brings_the_playlist_back() {
        const SOURCE: &str = "plugin:echo-refused-delete";
        let tmp = tempfile::tempdir().unwrap();
        let refuse = json!({"refuse": "source.playlist_delete"});
        let Some(host) = echo(&tmp, all_edits(), refuse) else {
            return;
        };
        let (db_path, mut conn) = library(&tmp);
        refresh(&host, &db_path, SOURCE);
        let p1 = mirror_of(&conn, SOURCE, "p1");
        let _running = Running::start(SOURCE, &host);

        deleting(SOURCE, p1, Some("p1".into()));
        playlists::delete(&mut conn, p1).unwrap();
        note(SOURCE, p1, true);
        let delete = sending(SOURCE, p1, Some("p1"), Edit::Delete);
        assert!(deliver(&db_path, &delete).is_err());

        let back = mirror_of(&conn, SOURCE, "p1");
        assert_eq!(source_playlists::items(&conn, back).unwrap(), ["t1", "t2"]);

        host.stop("test over");
    }

    #[test]
    fn a_create_the_service_refuses_leaves_nothing_behind() {
        const SOURCE: &str = "plugin:echo-refused-create";
        let tmp = tempfile::tempdir().unwrap();
        let config = json!({"refuse": "source.playlist_create"});
        let Some(host) = echo(&tmp, all_edits(), config) else {
            return;
        };
        let (db_path, mut conn) = library(&tmp);
        let _running = Running::start(SOURCE, &host);

        let made = make(&mut conn, SOURCE, "Fresh").unwrap();
        note(SOURCE, made, true);
        let create = Edit::Create {
            name: "Fresh".into(),
            items: Vec::new(),
        };
        assert!(deliver(&db_path, &sending(SOURCE, made, None, create)).is_err());

        let left: Vec<Option<String>> = source_playlists::mirrors(&conn, SOURCE)
            .unwrap()
            .into_iter()
            .map(|mirror| mirror.remote)
            .collect();
        assert_eq!(left, [Some("p1".to_string())], "only the service's own");

        host.stop("test over");
    }

    #[test]
    fn a_timeout_fails_the_edit() {
        let tmp = tempfile::tempdir().unwrap();
        let config = json!({"sleep": {"source.playlist_rename": 3}});
        let Some(host) = echo(&tmp, all_edits(), config) else {
            return;
        };
        let (db_path, conn) = library(&tmp);
        refresh(&host, &db_path, ECHO);
        let p1 = mirror(&conn, "p1");

        let rename = Edit::Rename("Road Trip".into());
        let failed = send(&host, &conn, &sending(ECHO, p1, Some("p1"), rename)).unwrap_err();
        assert!(
            matches!(&failed, Failed::Refused(e) if e.contains("no answer within")),
            "{failed:?}"
        );

        host.stop("test over");
    }

    #[test]
    fn a_refresh_leaves_a_playlist_with_an_edit_on_its_way() {
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = echo(&tmp, all_edits(), json!({})) else {
            return;
        };
        let (db_path, mut conn) = library(&tmp);

        // A source of its own: what's held is shared by every test in the process.
        const HELD: &str = "plugin:echo-held";
        refresh(&host, &db_path, HELD);
        let p1 = source_playlists::mirrors(&conn, HELD).unwrap()[0].id;

        drop_first_locally(&mut conn, p1);
        host.call(
            "source.playlist_rename",
            json!({ "id": "p1", "name": "Elsewhere" }),
            host.timeouts().listing,
        )
        .unwrap();

        refresh(&host, &db_path, HELD);
        assert_eq!(source_playlists::items(&conn, p1).unwrap(), ["t2"]);
        assert_eq!(playlists::list(&conn).unwrap()[0].name, "Road Trip");

        note(HELD, p1, false);
        refresh(&host, &db_path, HELD);
        assert_eq!(source_playlists::items(&conn, p1).unwrap(), ["t1", "t2"]);
        assert_eq!(playlists::list(&conn).unwrap()[0].name, "Elsewhere");

        host.stop("test over");
    }

    /// The user's edit lands while a read is between pages, on a list the service has moved
    /// past. The read leaves the held playlist alone, the edit isn't sent over the service's
    /// third track, and the playlist is read again once nothing holds it.
    #[test]
    fn a_read_an_edit_overtakes_writes_nothing_over_it() {
        const SOURCE: &str = "plugin:echo-overtaken";
        let tmp = tempfile::tempdir().unwrap();
        let slow = json!({ "page": 1, "sleep": { "source.sync": 0.5 } });
        let Some(host) = echo(&tmp, all_edits(), slow) else {
            return;
        };
        let (db_path, mut conn) = library(&tmp);
        refresh(&host, &db_path, SOURCE);
        let p1 = mirror_of(&conn, SOURCE, "p1");
        let _running = Running::start(SOURCE, &host);

        // The service moves, and its pages come slowly: one track a page, half a second each.
        host.call(
            "source.playlist_set",
            json!({ "id": "p1", "items": ["t1", "t2", "t3"] }),
            host.timeouts().listing,
        )
        .unwrap();

        let reading = {
            let (host, db_path) = (host.clone(), db_path.clone());
            std::thread::spawn(move || refresh(&host, &db_path, SOURCE))
        };
        std::thread::sleep(Duration::from_millis(300));

        let edit = drop_first_locally(&mut conn, p1);
        let delivering = {
            let db_path = db_path.clone();
            std::thread::spawn(move || deliver(&db_path, &sending(SOURCE, p1, Some("p1"), edit)))
        };

        reading.join().unwrap();
        assert_eq!(delivering.join().unwrap(), Err(Failed::Moved));

        assert_eq!(served(&host, "p1"), ["t1", "t2", "t3"]);
        assert_eq!(
            source_playlists::items(&conn, p1).unwrap(),
            ["t1", "t2", "t3"]
        );
        assert!(!unsent(&conn, p1));

        host.stop("test over");
    }

    #[test]
    fn an_edit_with_no_plugin_to_take_it_is_read_back_in_full_once_it_runs() {
        const SOURCE: &str = "plugin:echo-offline";
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = echo(&tmp, all_edits(), json!({})) else {
            return;
        };
        let (db_path, mut conn) = library(&tmp);
        refresh(&host, &db_path, SOURCE);
        let p1 = mirror_of(&conn, SOURCE, "p1");

        let edit = drop_first_locally(&mut conn, p1);
        assert_eq!(
            deliver(&db_path, &sending(SOURCE, p1, Some("p1"), edit)),
            Err(Failed::Offline)
        );
        assert!(unsent(&conn, p1), "nothing confirmed it");
        assert_eq!(source_playlists::items(&conn, p1).unwrap(), ["t2"]);

        // The token hasn't moved, so only the mark makes this read.
        refresh(&host, &db_path, SOURCE);
        assert_eq!(source_playlists::items(&conn, p1).unwrap(), ["t1", "t2"]);
        assert!(!unsent(&conn, p1));

        host.stop("test over");
    }

    #[test]
    fn a_create_left_without_its_answer_is_dropped_at_the_next_refresh() {
        const SOURCE: &str = "plugin:echo-unanswered";
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = echo(&tmp, all_edits(), json!({})) else {
            return;
        };
        let (db_path, mut conn) = library(&tmp);

        let waiting = make(&mut conn, SOURCE, "Waiting").unwrap();
        let quit = make(&mut conn, SOURCE, "Left By A Quit").unwrap();
        activity(SOURCE, |activity| activity.making.remove(&quit));

        refresh(&host, &db_path, SOURCE);

        let left: Vec<String> = source_playlists::mirrors(&conn, SOURCE)
            .unwrap()
            .into_iter()
            .map(|mirror| mirror.name)
            .collect();
        assert_eq!(left, ["Waiting", "Road Trip"]);

        let create = Edit::Create {
            name: "Waiting".into(),
            items: Vec::new(),
        };
        note(SOURCE, waiting, true);
        assert_eq!(
            deliver(&db_path, &sending(SOURCE, waiting, None, create)),
            Err(Failed::Offline)
        );
        assert_eq!(source_playlists::owner(&conn, waiting).unwrap(), None);

        host.stop("test over");
    }

    #[test]
    fn a_refresh_waits_for_a_create_on_its_way_and_mirrors_it_once() {
        const SOURCE: &str = "plugin:echo-racing-create";
        let tmp = tempfile::tempdir().unwrap();
        let config = json!({"linger": {"source.playlist_create": 1}});
        let Some(host) = echo(&tmp, all_edits(), config) else {
            return;
        };
        let (db_path, mut conn) = library(&tmp);
        let _running = Running::start(SOURCE, &host);

        let made = make(&mut conn, SOURCE, "Fresh").unwrap();
        note(SOURCE, made, true);
        let create = Edit::Create {
            name: "Fresh".into(),
            items: Vec::new(),
        };
        let delivering = {
            let db_path = db_path.clone();
            std::thread::spawn(move || deliver(&db_path, &sending(SOURCE, made, None, create)))
        };

        // The service has made it and is yet to answer when the refresh lists it.
        std::thread::sleep(Duration::from_millis(300));
        refresh(&host, &db_path, SOURCE);
        delivering.join().unwrap().unwrap();

        let remote = source_playlists::remote(&conn, made).unwrap().unwrap();
        let mirrors: Vec<i64> = source_playlists::mirrors(&conn, SOURCE)
            .unwrap()
            .into_iter()
            .filter(|mirror| mirror.remote.as_deref() == Some(remote.as_str()))
            .map(|mirror| mirror.id)
            .collect();
        assert_eq!(mirrors, [made]);

        host.stop("test over");
    }

    #[test]
    fn a_refresh_never_brings_back_a_playlist_being_deleted() {
        const SOURCE: &str = "plugin:echo-racing-delete";
        let tmp = tempfile::tempdir().unwrap();
        let config = json!({"sleep": {"source.playlist_delete": 1}});
        let Some(host) = echo(&tmp, all_edits(), config) else {
            return;
        };
        let (db_path, mut conn) = library(&tmp);
        refresh(&host, &db_path, SOURCE);
        let p1 = mirror_of(&conn, SOURCE, "p1");
        let _running = Running::start(SOURCE, &host);

        deleting(SOURCE, p1, Some("p1".into()));
        playlists::delete(&mut conn, p1).unwrap();
        note(SOURCE, p1, true);

        // Queued: the plugin still lists it.
        refresh(&host, &db_path, SOURCE);
        assert!(source_playlists::mirrors(&conn, SOURCE).unwrap().is_empty());

        // On its way: the refresh waits for the answer.
        let delivering = {
            let db_path = db_path.clone();
            std::thread::spawn(move || {
                deliver(&db_path, &sending(SOURCE, p1, Some("p1"), Edit::Delete))
            })
        };
        std::thread::sleep(Duration::from_millis(300));
        refresh(&host, &db_path, SOURCE);
        delivering.join().unwrap().unwrap();

        assert!(source_playlists::mirrors(&conn, SOURCE).unwrap().is_empty());
        assert!(list(&host).unwrap().is_empty());

        host.stop("test over");
    }

    #[test]
    fn a_failed_edit_keeps_a_later_one_from_going_out_on_top_of_it() {
        const SOURCE: &str = "plugin:echo-later-edit";
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = echo(&tmp, all_edits(), json!({"refuse": "source.playlist_set"})) else {
            return;
        };
        let (db_path, mut conn) = library(&tmp);
        refresh(&host, &db_path, SOURCE);
        let p1 = mirror_of(&conn, SOURCE, "p1");
        let _running = Running::start(SOURCE, &host);

        let first = drop_first_locally(&mut conn, p1);
        let second = drop_first_locally(&mut conn, p1);
        assert_eq!(items_of(&second), Vec::<String>::new());

        assert!(deliver(&db_path, &sending(SOURCE, p1, Some("p1"), first)).is_err());
        assert!(
            source_playlists::items(&conn, p1).unwrap().is_empty(),
            "the second edit is still on its way"
        );
        assert!(failed(&conn, SOURCE, p1));

        // It carries the refused change, so it isn't sent, and the service's list comes back.
        let second = deliver(&db_path, &sending(SOURCE, p1, Some("p1"), second));
        assert_eq!(second, Err(Failed::Moved));
        assert_eq!(source_playlists::items(&conn, p1).unwrap(), ["t1", "t2"]);
        assert!(!unsent(&conn, p1));

        host.stop("test over");
    }

    #[test]
    fn a_failed_edit_followed_by_a_rename_that_lands_reads_the_playlist_back() {
        const SOURCE: &str = "plugin:echo-failed-then-renamed";
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = echo(&tmp, all_edits(), json!({"refuse": "source.playlist_set"})) else {
            return;
        };
        let (db_path, mut conn) = library(&tmp);
        refresh(&host, &db_path, SOURCE);
        let p1 = mirror_of(&conn, SOURCE, "p1");
        let _running = Running::start(SOURCE, &host);

        let set = drop_first_locally(&mut conn, p1);
        {
            let _hold = hold(&conn, [p1]).unwrap();
            playlists::rename(&conn, p1, "Long Drive", 2).unwrap();
            note(SOURCE, p1, true);
        }

        assert!(deliver(&db_path, &sending(SOURCE, p1, Some("p1"), set)).is_err());
        assert_eq!(
            source_playlists::items(&conn, p1).unwrap(),
            ["t2"],
            "the rename holds it"
        );

        let rename = Edit::Rename("Long Drive".into());
        let renamed = deliver(&db_path, &sending(SOURCE, p1, Some("p1"), rename)).unwrap();

        assert!(renamed.reread);
        assert_eq!(source_playlists::items(&conn, p1).unwrap(), ["t1", "t2"]);
        assert!(!unsent(&conn, p1));
        assert!(
            list(&host)
                .unwrap()
                .contains(&("p1".into(), "Long Drive".into()))
        );

        host.stop("test over");
    }

    #[test]
    fn a_set_against_a_service_that_moved_since_the_read_is_not_sent() {
        const SOURCE: &str = "plugin:echo-moved";
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = echo(&tmp, all_edits(), json!({})) else {
            return;
        };
        let (db_path, mut conn) = library(&tmp);
        refresh(&host, &db_path, SOURCE);
        let p1 = mirror_of(&conn, SOURCE, "p1");
        let _running = Running::start(SOURCE, &host);

        host.call(
            "source.playlist_set",
            json!({ "id": "p1", "items": ["t1", "t2", "t3"] }),
            host.timeouts().listing,
        )
        .unwrap();
        let edit = drop_first_locally(&mut conn, p1);

        let moved = deliver(&db_path, &sending(SOURCE, p1, Some("p1"), edit));

        assert_eq!(moved, Err(Failed::Moved));
        assert_eq!(served(&host, "p1"), ["t1", "t2", "t3"], "t3 survives");
        assert_eq!(
            source_playlists::items(&conn, p1).unwrap(),
            ["t1", "t2", "t3"]
        );

        host.stop("test over");
    }

    #[test]
    fn a_set_the_service_moved_under_after_the_check_is_refused_by_its_token() {
        const SOURCE: &str = "plugin:echo-moved-late";
        let tmp = tempfile::tempdir().unwrap();
        let slow = json!({"sleep": {"source.playlist_set": 1}});
        let Some(host) = echo(&tmp, all_edits(), slow) else {
            return;
        };
        let (db_path, mut conn) = library(&tmp);
        refresh(&host, &db_path, SOURCE);
        let p1 = mirror_of(&conn, SOURCE, "p1");
        let _running = Running::start(SOURCE, &host);

        let edit = drop_first_locally(&mut conn, p1);
        let delivering = {
            let db_path = db_path.clone();
            std::thread::spawn(move || deliver(&db_path, &sending(SOURCE, p1, Some("p1"), edit)))
        };

        // The check has passed and the set waits on the far side: another app writes first.
        std::thread::sleep(Duration::from_millis(300));
        host.call(
            "source.playlist_rename",
            json!({ "id": "p1", "name": "Elsewhere" }),
            host.timeouts().listing,
        )
        .unwrap();

        let failed = delivering.join().unwrap().unwrap_err();
        assert!(
            matches!(&failed, Failed::Refused(e) if e.contains("changed since")),
            "{failed:?}"
        );
        assert_eq!(served(&host, "p1"), ["t1", "t2"]);
        assert_eq!(source_playlists::items(&conn, p1).unwrap(), ["t1", "t2"]);

        host.stop("test over");
    }

    /// The service gains a track rox hasn't read, a rename answers with the token that covers
    /// it, and a removal follows. Kept, that token would let the set past its check and drop t3.
    #[test]
    fn a_set_after_a_rename_still_finds_what_the_service_gained() {
        const SOURCE: &str = "plugin:echo-renamed-then-set";
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = echo(&tmp, all_edits(), json!({})) else {
            return;
        };
        let (db_path, mut conn) = library(&tmp);
        refresh(&host, &db_path, SOURCE);
        let p1 = mirror_of(&conn, SOURCE, "p1");
        let _running = Running::start(SOURCE, &host);

        host.call(
            "source.playlist_set",
            json!({ "id": "p1", "items": ["t1", "t2", "t3"] }),
            host.timeouts().listing,
        )
        .unwrap();

        {
            let _hold = hold(&conn, [p1]).unwrap();
            playlists::rename(&conn, p1, "Long Drive", 2).unwrap();
            note(SOURCE, p1, true);
        }
        let rename = Edit::Rename("Long Drive".into());
        deliver(&db_path, &sending(SOURCE, p1, Some("p1"), rename)).unwrap();

        let edit = drop_first_locally(&mut conn, p1);
        let removed = deliver(&db_path, &sending(SOURCE, p1, Some("p1"), edit));

        assert_eq!(removed, Err(Failed::Moved));
        assert_eq!(served(&host, "p1"), ["t1", "t2", "t3"]);
        assert_eq!(
            source_playlists::items(&conn, p1).unwrap(),
            ["t1", "t2", "t3"]
        );

        host.stop("test over");
    }

    #[test]
    fn a_set_answered_with_no_token_is_read_back_for_it() {
        const SOURCE: &str = "plugin:echo-quiet";
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = echo(&tmp, all_edits(), json!({"quiet_tokens": true})) else {
            return;
        };
        let (db_path, mut conn) = library(&tmp);
        refresh(&host, &db_path, SOURCE);
        let p1 = mirror_of(&conn, SOURCE, "p1");
        let _running = Running::start(SOURCE, &host);

        let edit = drop_first_locally(&mut conn, p1);
        let delivered = deliver(&db_path, &sending(SOURCE, p1, Some("p1"), edit)).unwrap();

        assert!(!delivered.reread, "the service holds what rox sent");
        let mirror = source_playlists::mirror(&conn, SOURCE, p1)
            .unwrap()
            .unwrap();
        assert_eq!(mirror.token, version(&host, "p1"));
        assert!(!mirror.unsent);

        // So the next edit's check is one unchanged answer.
        let edit = drop_first_locally(&mut conn, p1);
        deliver(&db_path, &sending(SOURCE, p1, Some("p1"), edit)).unwrap();
        assert!(served(&host, "p1").is_empty());

        host.stop("test over");
    }

    #[test]
    fn a_read_stops_at_the_page_that_takes_it_past_the_cap() {
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = echo(&tmp, all_edits(), json!({"page": 1})) else {
            return;
        };

        let (tracks, token, whole) = crate::plugins::fetch_collection_upto(&host, "p1", "", 1)
            .unwrap()
            .unwrap();
        assert_eq!(tracks.len(), 2);
        assert_eq!((token.as_str(), whole), ("", false));

        let (_, token, whole) = crate::plugins::fetch_collection_upto(&host, "p1", "", 2)
            .unwrap()
            .unwrap();
        assert_eq!((token.as_str(), whole), ("p1-v1", true));

        host.stop("test over");
    }

    /// A Library over the test's file, with `host` running as the source's plugin.
    fn library_running(
        cx: &mut gpui::TestAppContext,
        db_path: &Path,
        source: &'static str,
        host: &Host,
    ) -> (Entity<Library>, Running) {
        use gpui::AppContext as _;

        rox_i18n::pin_thread_locale("en-CA");
        let running = Running::start(source, host);
        let settings = rox_core::settings::Settings::default();
        let db_path = db_path.to_path_buf();
        let library = cx.new(|cx| Library::at(db_path, settings, cx));
        cx.run_until_parked();

        (library, running)
    }

    fn version(host: &Host, remote: &str) -> String {
        crate::plugins::fetch_collection(host, remote, "")
            .unwrap()
            .unwrap()
            .1
    }

    /// Every edit reaches the outbox from inside a `Library` method, so these go through the
    /// real methods in an update and let the outbox drain against the plugin.
    #[gpui::test]
    fn edits_made_through_the_library_reach_the_service(cx: &mut gpui::TestAppContext) {
        const OUTBOX: &str = "plugin:echo-outbox";
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = echo(&tmp, all_edits(), json!({})) else {
            return;
        };
        let (db_path, conn) = library(&tmp);
        refresh(&host, &db_path, OUTBOX);
        let p1 = source_playlists::mirrors(&conn, OUTBOX).unwrap()[0].id;
        let (library, _running) = library_running(cx, &db_path, OUTBOX, &host);

        library.update(cx, |library, cx| {
            library.rename_playlist(p1, "Long Drive", cx)
        });
        cx.run_until_parked();
        assert!(
            list(&host)
                .unwrap()
                .contains(&("p1".into(), "Long Drive".into()))
        );

        library.update(cx, |library, cx| library.undo_playlists(cx));
        cx.run_until_parked();
        assert!(
            list(&host)
                .unwrap()
                .contains(&("p1".into(), "Road Trip".into()))
        );

        let members: Vec<i64> = playlists::tracks(&conn, p1)
            .unwrap()
            .iter()
            .map(|t| t.member_id)
            .collect();
        library.update(cx, |library, cx| {
            library.remove_playlist_members(&members[..1], cx)
        });
        cx.run_until_parked();
        assert_eq!(served(&host, "p1"), ["t2"]);

        library.update(cx, |library, cx| library.undo_playlists(cx));
        cx.run_until_parked();
        assert_eq!(served(&host, "p1"), ["t1", "t2"]);

        let members: Vec<i64> = playlists::tracks(&conn, p1)
            .unwrap()
            .iter()
            .map(|t| t.member_id)
            .collect();
        library.update(cx, |library, cx| {
            library.place_playlist_members(p1, &members[1..], Some(members[0]), cx)
        });
        cx.run_until_parked();
        assert_eq!(served(&host, "p1"), ["t2", "t1"]);

        let first = playlists::tracks(&conn, p1).unwrap()[0].track_id;
        library.update(cx, |library, cx| {
            library.add_to_playlist_at(p1, &[first], None, cx)
        });
        cx.run_until_parked();
        assert_eq!(served(&host, "p1"), ["t2", "t1", "t2"]);

        library.update(cx, |library, cx| library.undo_playlists(cx));
        library.update(cx, |library, cx| library.undo_playlists(cx));
        cx.run_until_parked();
        assert_eq!(served(&host, "p1"), ["t1", "t2"]);
        assert!(!unsent(&conn, p1), "the service took every edit");

        let ids: Vec<i64> = playlists::tracks(&conn, p1)
            .unwrap()
            .iter()
            .map(|t| t.track_id)
            .collect();
        let made = library
            .update(cx, |library, cx| {
                library.create_mirror(OUTBOX, "Fresh", &ids[1..], cx)
            })
            .unwrap();
        cx.run_until_parked();
        let remote = source_playlists::remote(&conn, made).unwrap().unwrap();
        assert_eq!(served(&host, &remote), ["t2"]);

        library.update(cx, |library, cx| library.delete_playlist(made, cx));
        cx.run_until_parked();
        assert!(!list(&host).unwrap().iter().any(|(id, _)| *id == remote));

        host.stop("test over");
    }

    #[gpui::test]
    fn a_refused_edit_through_the_library_says_so_and_reads_the_playlist_back(
        cx: &mut gpui::TestAppContext,
    ) {
        const REFUSING: &str = "plugin:echo-refusing";
        let tmp = tempfile::tempdir().unwrap();
        let refuse = json!({"refuse": "source.playlist_rename"});
        let Some(host) = echo(&tmp, all_edits(), refuse) else {
            return;
        };
        let (db_path, conn) = library(&tmp);
        refresh(&host, &db_path, REFUSING);
        let p1 = source_playlists::mirrors(&conn, REFUSING).unwrap()[0].id;
        let (library, _running) = library_running(cx, &db_path, REFUSING, &host);

        library.update(cx, |library, cx| {
            library.rename_playlist(p1, "Long Drive", cx)
        });
        cx.run_until_parked();

        let name = playlist_undo::name(&conn, p1).unwrap();
        assert_eq!(name.as_deref(), Some("Road Trip"));
        let status = library.read_with(cx, |library, _| library.status());
        assert!(
            status.starts_with("Couldn't change \"Long Drive\" on its service:"),
            "{status}"
        );

        host.stop("test over");
    }

    #[gpui::test]
    fn an_undo_step_on_a_mirror_its_service_rewrote_is_gone(cx: &mut gpui::TestAppContext) {
        const SOURCE: &str = "plugin:echo-undo-rewritten";
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = echo(&tmp, all_edits(), json!({})) else {
            return;
        };
        let (db_path, conn) = library(&tmp);
        refresh(&host, &db_path, SOURCE);
        let p1 = mirror_of(&conn, SOURCE, "p1");
        let (library, _running) = library_running(cx, &db_path, SOURCE, &host);

        // Its undo step deletes the member row the add made, the third.
        let first = playlists::tracks(&conn, p1).unwrap()[0].track_id;
        library.update(cx, |library, cx| library.add_to_playlist(p1, &[first], cx));
        cx.run_until_parked();
        assert_eq!(served(&host, "p1"), ["t1", "t2", "t1"]);

        // The service changes it elsewhere, and the read rewrites every row.
        host.call(
            "source.playlist_set",
            json!({ "id": "p1", "items": ["t3", "t1", "t2"] }),
            host.timeouts().listing,
        )
        .unwrap();
        refresh(&host, &db_path, SOURCE);
        assert_eq!(
            source_playlists::items(&conn, p1).unwrap(),
            ["t3", "t1", "t2"]
        );

        let undone = library.update(cx, |library, cx| library.undo_playlists(cx));
        cx.run_until_parked();

        assert!(!undone);
        assert_eq!(
            source_playlists::items(&conn, p1).unwrap(),
            ["t3", "t1", "t2"]
        );
        assert_eq!(served(&host, "p1"), ["t3", "t1", "t2"]);

        host.stop("test over");
    }

    #[gpui::test]
    fn a_mirror_never_read_whole_takes_no_track_edit(cx: &mut gpui::TestAppContext) {
        const SOURCE: &str = "plugin:echo-unread";
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = echo(&tmp, all_edits(), json!({})) else {
            return;
        };
        let (db_path, mut conn) = library(&tmp);
        let listed = [("p1".to_string(), "Road Trip".to_string())];
        source_playlists::put_listed(&mut conn, SOURCE, &listed, |_| false, |_| false, 1).unwrap();
        let p1 = mirror_of(&conn, SOURCE, "p1");
        let (library, _running) = library_running(cx, &db_path, SOURCE, &host);

        let edits = library.read_with(cx, |library, _| library.mirror_edits(p1).unwrap());
        assert!(!edits.items);
        assert!(edits.rename, "its name needs no read");
        let why = library.read_with(cx, |library, _| {
            library.playlist_edit_refused(p1, crate::catalog::MirrorEdit::Items)
        });
        assert!(
            why.as_deref()
                .is_some_and(|why| why.contains("hasn't been read")),
            "{why:?}"
        );

        refresh(&host, &db_path, SOURCE);
        let edits = library.read_with(cx, |library, _| library.mirror_edits(p1).unwrap());
        assert!(edits.items);

        host.stop("test over");
    }

    #[gpui::test]
    fn an_edit_the_plugin_never_took_says_so_and_the_service_wins_once_it_runs(
        cx: &mut gpui::TestAppContext,
    ) {
        const SOURCE: &str = "plugin:echo-stopped";
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = echo(&tmp, all_edits(), json!({})) else {
            return;
        };
        let (db_path, conn) = library(&tmp);
        refresh(&host, &db_path, SOURCE);
        let p1 = mirror_of(&conn, SOURCE, "p1");
        let (library, running) = library_running(cx, &db_path, SOURCE, &host);

        let first = playlists::tracks(&conn, p1).unwrap()[0].member_id;
        library.update(cx, |library, cx| {
            library.remove_playlist_members(&[first], cx)
        });
        drop(running);
        cx.run_until_parked();

        let status = library.read_with(cx, |library, _| library.status());
        assert!(status.contains("Couldn't reach"), "{status}");
        assert_eq!(source_playlists::items(&conn, p1).unwrap(), ["t2"]);
        assert!(unsent(&conn, p1));

        refresh(&host, &db_path, SOURCE);
        assert_eq!(source_playlists::items(&conn, p1).unwrap(), ["t1", "t2"]);
        assert_eq!(served(&host, "p1"), ["t1", "t2"]);

        host.stop("test over");
    }

    #[gpui::test]
    fn the_outbox_folds_and_drops_edits_still_waiting(cx: &mut gpui::TestAppContext) {
        const SOURCE: &str = "plugin:echo-folding";
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = echo(&tmp, all_edits(), json!({})) else {
            return;
        };
        let (db_path, mut conn) = library(&tmp);
        let doomed: CreatedPlaylist = wire::decode(
            host.call(
                "source.playlist_create",
                json!({ "name": "Doomed", "items": ["t1"] }),
                host.timeouts().listing,
            )
            .unwrap(),
        )
        .unwrap();
        refresh(&host, &db_path, SOURCE);
        let p1 = mirror_of(&conn, SOURCE, "p1");
        let gone = mirror_of(&conn, SOURCE, &doomed.id);
        let made = make(&mut conn, SOURCE, "Fresh").unwrap();
        let (library, _running) = library_running(cx, &db_path, SOURCE, &host);

        let set = |items: &[&str]| Edit::Set {
            items: items.iter().map(|item| item.to_string()).collect(),
            base: Some(vec!["t1".into(), "t2".into()]),
        };
        cx.update(|cx| {
            let push = |id: i64, remote: Option<&str>, edit: Edit, cx: &mut App| {
                let remote = remote.map(str::to_string);
                push(
                    library.clone(),
                    db_path.clone(),
                    SOURCE,
                    id,
                    remote,
                    "",
                    edit,
                    cx,
                )
            };

            // Goes out first, so everything after it waits.
            push(p1, Some("p1"), Edit::Rename("Away".into()), cx);

            push(p1, Some("p1"), set(&["t2"]), cx);
            push(p1, Some("p1"), set(&["t1"]), cx);

            push(
                made,
                None,
                Edit::Create {
                    name: "Fresh".into(),
                    items: Vec::new(),
                },
                cx,
            );
            push(made, None, set(&["t2", "t1"]), cx);

            let doomed = Some(doomed.id.as_str());
            push(gone, doomed, set(&["t2"]), cx);
            deleting(SOURCE, gone, doomed.map(str::to_string));
            push(gone, doomed, Edit::Delete, cx);
        });
        cx.run_until_parked();

        assert_eq!(served(&host, "p1"), ["t1"]);
        assert_eq!(version(&host, "p1"), "p1-v3", "a rename and one set");

        let remote = source_playlists::remote(&conn, made).unwrap().unwrap();
        assert_eq!(served(&host, &remote), ["t2", "t1"]);
        assert_eq!(
            version(&host, &remote),
            format!("{remote}-v1"),
            "made with it"
        );

        assert!(!list(&host).unwrap().iter().any(|(id, _)| *id == doomed.id));
        let status = library.read_with(cx, |library, _| library.status());
        assert!(!status.contains("Couldn't"), "{status}");

        // A create and a delete both waiting send nothing.
        let ghost = make(&mut conn, SOURCE, "Ghost").unwrap();
        cx.update(|cx| {
            let push = |id: i64, remote: Option<&str>, edit: Edit, cx: &mut App| {
                let remote = remote.map(str::to_string);
                push(
                    library.clone(),
                    db_path.clone(),
                    SOURCE,
                    id,
                    remote,
                    "",
                    edit,
                    cx,
                )
            };
            push(p1, Some("p1"), Edit::Rename("Back".into()), cx);
            push(
                ghost,
                None,
                Edit::Create {
                    name: "Ghost".into(),
                    items: Vec::new(),
                },
                cx,
            );
            deleting(SOURCE, ghost, None);
            push(ghost, None, Edit::Delete, cx);
        });
        cx.run_until_parked();

        assert!(!list(&host).unwrap().iter().any(|(_, name)| name == "Ghost"));

        host.stop("test over");
    }

    /// The member ids of a playlist's rows, as the panel shows them.
    fn member_ids(conn: &Connection, playlist_id: i64) -> Vec<i64> {
        playlists::tracks(conn, playlist_id)
            .unwrap()
            .iter()
            .map(|track| track.member_id)
            .collect()
    }

    #[gpui::test]
    fn a_plugin_that_starts_or_stops_tells_the_playlists_panel(cx: &mut gpui::TestAppContext) {
        use gpui::AppContext as _;
        use std::cell::Cell;
        use std::rc::Rc;

        const SOURCE: &str = "plugin:echo-offers";
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = echo(&tmp, all_edits(), json!({})) else {
            return;
        };
        let (db_path, conn) = library(&tmp);
        refresh(&host, &db_path, SOURCE);
        let p1 = mirror_of(&conn, SOURCE, "p1");

        rox_i18n::pin_thread_locale("en-CA");
        let settings = rox_core::settings::Settings::default();
        let path = db_path.clone();
        let library = cx.new(|cx| Library::at(path, settings, cx));
        cx.run_until_parked();

        let heard = Rc::new(Cell::new(0));
        let _heard = cx.update(|cx| {
            let heard = heard.clone();
            cx.subscribe(&library, move |_, event: &LibraryEvent, _| {
                if matches!(event, LibraryEvent::PlaylistsChanged) {
                    heard.set(heard.get() + 1);
                }
            })
        });
        let edits = |cx: &mut gpui::TestAppContext| {
            library.read_with(cx, |library, _| library.mirror_edits(p1).unwrap())
        };

        // Built before the plugin is up, as at launch.
        assert!(!edits(cx).rename);

        let running = Running::start(SOURCE, &host);
        cx.update(|cx| offers_moved(&library, cx));
        assert!(heard.get() > 0, "the panel builds its menus again");
        assert!(edits(cx).rename && edits(cx).items);

        let before = heard.get();
        drop(running);
        cx.update(|cx| offers_moved(&library, cx));
        assert!(heard.get() > before);
        assert!(!edits(cx).rename);

        host.stop("test over");
    }

    #[gpui::test]
    fn an_edit_naming_rows_a_read_replaced_changes_nothing(cx: &mut gpui::TestAppContext) {
        const SOURCE: &str = "plugin:echo-stale-rows";
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = echo(&tmp, all_edits(), json!({})) else {
            return;
        };
        let (db_path, conn) = library(&tmp);
        refresh(&host, &db_path, SOURCE);
        let p1 = mirror_of(&conn, SOURCE, "p1");
        let (library, _running) = library_running(cx, &db_path, SOURCE, &host);

        // What the panel rendered: t1 then t2. A read then rewrites every row, the way one
        // does between the user's look and the user's click.
        let shown = member_ids(&conn, p1);
        host.call(
            "source.playlist_set",
            json!({ "id": "p1", "items": ["t3", "t1", "t2"] }),
            host.timeouts().listing,
        )
        .unwrap();
        refresh(&host, &db_path, SOURCE);

        library.update(cx, |library, cx| {
            library.remove_playlist_members(&shown[1..], cx)
        });
        cx.run_until_parked();

        assert_eq!(
            source_playlists::items(&conn, p1).unwrap(),
            ["t3", "t1", "t2"]
        );
        assert_eq!(served(&host, "p1"), ["t3", "t1", "t2"]);
        let status = library.read_with(cx, |library, _| library.status());
        assert!(status.contains("changed while"), "{status}");

        // A move anchored on a row the read replaced goes nowhere either.
        let now = member_ids(&conn, p1);
        library.update(cx, |library, cx| {
            library.place_playlist_members(p1, &now[2..], Some(shown[0]), cx)
        });
        cx.run_until_parked();
        assert_eq!(served(&host, "p1"), ["t3", "t1", "t2"]);

        host.stop("test over");
    }

    #[gpui::test]
    fn a_delete_waiting_on_a_row_outlives_one_for_a_later_playlist_on_that_row(
        cx: &mut gpui::TestAppContext,
    ) {
        const SOURCE: &str = "plugin:echo-reused-delete";
        let tmp = tempfile::tempdir().unwrap();
        let slow = json!({"sleep": {"source.playlist_rename": 0.5}});
        let Some(host) = echo(&tmp, all_edits(), slow) else {
            return;
        };
        let (db_path, conn) = library(&tmp);
        refresh(&host, &db_path, SOURCE);
        let p1 = mirror_of(&conn, SOURCE, "p1");
        let (library, _running) = library_running(cx, &db_path, SOURCE, &host);

        cx.update(|cx| {
            let push = |remote: Option<&str>, edit: Edit, cx: &mut App| {
                let remote = remote.map(str::to_string);
                push(
                    library.clone(),
                    db_path.clone(),
                    SOURCE,
                    p1,
                    remote,
                    "",
                    edit,
                    cx,
                )
            };

            // Goes out first and answers slowly, so the rest waits.
            push(Some("p1"), Edit::Rename("Away".into()), cx);

            deleting(SOURCE, p1, Some("p1".into()));
            push(Some("p1"), Edit::Delete, cx);

            // Another playlist made and deleted under the same row id.
            let create = Edit::Create {
                name: "Later".into(),
                items: Vec::new(),
            };
            push(None, create, cx);
            deleting(SOURCE, p1, None);
            push(None, Edit::Delete, cx);
        });
        cx.run_until_parked();

        let listed = list(&host).unwrap();
        assert!(listed.iter().all(|(id, _)| id != "p1"), "{listed:?}");
        assert!(listed.iter().all(|(_, name)| name != "Later"), "{listed:?}");

        host.stop("test over");
    }

    #[test]
    fn an_edit_behind_a_failed_create_never_reaches_a_playlist_its_row_once_held() {
        const SOURCE: &str = "plugin:echo-reused-row";
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = echo(&tmp, all_edits(), json!({})) else {
            return;
        };
        let (db_path, mut conn) = library(&tmp);
        let _running = Running::start(SOURCE, &host);

        // Made through rox on row `row`, then gone from rox while it lives on the service.
        let row = make(&mut conn, SOURCE, "First").unwrap();
        let create = Edit::Create {
            name: "First".into(),
            items: Vec::new(),
        };
        let first = deliver(&db_path, &sending(SOURCE, row, None, create)).unwrap();
        let first = first.made.unwrap();
        conn.execute("DELETE FROM playlists WHERE id = ?1", [row])
            .unwrap();

        // Another playlist on that same row id, whose create fails before it's sent.
        conn.execute(
            "INSERT INTO playlists (id, name, created, updated, source, whole, unsent)
             VALUES (?1, 'Second', 1, 1, ?2, 1, 1)",
            rox_library::rusqlite::params![row, SOURCE],
        )
        .unwrap();
        activity(SOURCE, |activity| activity.making.insert(row));
        let too_long = Edit::Create {
            name: "Second".into(),
            items: vec!["t1".into(); MAX_PLAYLIST_ITEMS + 1],
        };
        assert!(deliver(&db_path, &sending(SOURCE, row, None, too_long)).is_err());

        let rename = Edit::Rename("Renamed".into());
        assert!(deliver(&db_path, &sending(SOURCE, row, None, rename)).is_err());
        assert!(
            list(&host).unwrap().contains(&(first, "First".into())),
            "the first playlist keeps its name"
        );

        host.stop("test over");
    }

    #[gpui::test]
    fn a_made_playlist_whose_tracks_fail_to_go_in_leaves_nothing_behind(
        cx: &mut gpui::TestAppContext,
    ) {
        const SOURCE: &str = "plugin:echo-unfilled";
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = echo(&tmp, all_edits(), json!({})) else {
            return;
        };
        let (db_path, conn) = library(&tmp);
        refresh(&host, &db_path, SOURCE);
        let p1 = mirror_of(&conn, SOURCE, "p1");
        let track = playlists::tracks(&conn, p1).unwrap()[0].track_id;
        let (library, _running) = library_running(cx, &db_path, SOURCE, &host);

        conn.execute_batch(
            "CREATE TRIGGER refuse_members BEFORE INSERT ON playlist_tracks
             BEGIN SELECT RAISE(ABORT, 'no room'); END",
        )
        .unwrap();
        let made = library.update(cx, |library, cx| {
            library.create_mirror(SOURCE, "Fresh", &[track], cx)
        });
        cx.run_until_parked();

        assert_eq!(made, None);
        let names: Vec<String> = source_playlists::mirrors(&conn, SOURCE)
            .unwrap()
            .into_iter()
            .map(|mirror| mirror.name)
            .collect();
        assert_eq!(names, ["Road Trip"]);
        assert!(list(&host).unwrap().iter().all(|(_, name)| name != "Fresh"));

        host.stop("test over");
    }

    #[gpui::test]
    fn a_track_edit_on_a_playlist_a_failed_edit_marked_writes_nothing(
        cx: &mut gpui::TestAppContext,
    ) {
        const SOURCE: &str = "plugin:echo-failed-mirror";
        let tmp = tempfile::tempdir().unwrap();
        let Some(reading) = echo(&tmp, all_edits(), json!({})) else {
            return;
        };
        let (db_path, conn) = library(&tmp);
        refresh(&reading, &db_path, SOURCE);
        reading.stop("read");
        let p1 = mirror_of(&conn, SOURCE, "p1");
        source_playlists::mark_failed(&conn, p1).unwrap();

        // The plugin that runs from here can't read the playlist back, so the mark stays.
        let other = tempfile::tempdir().unwrap();
        let unreadable = json!({"refuse": "source.sync"});
        let Some(host) = echo(&other, all_edits(), unreadable) else {
            return;
        };
        let (library, _running) = library_running(cx, &db_path, SOURCE, &host);

        let first = member_ids(&conn, p1)[0];
        library.update(cx, |library, cx| {
            library.remove_playlist_members(&[first], cx)
        });
        cx.run_until_parked();

        assert_eq!(source_playlists::items(&conn, p1).unwrap(), ["t1", "t2"]);
        let status = library.read_with(cx, |library, _| library.status());
        assert!(status.contains("didn't reach"), "{status}");

        host.stop("test over");
    }

    /// rox quit with an edit written and unsent. The service never had it, and its token didn't
    /// move, so only the mark stops the next edit carrying it out on top.
    #[gpui::test]
    fn an_edit_left_unsent_by_a_quit_never_goes_out_with_the_next(cx: &mut gpui::TestAppContext) {
        const SOURCE: &str = "plugin:echo-quit-unsent";
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = echo(&tmp, all_edits(), json!({})) else {
            return;
        };
        let (db_path, mut conn) = library(&tmp);
        refresh(&host, &db_path, SOURCE);
        let p1 = mirror_of(&conn, SOURCE, "p1");
        drop_first_locally(&mut conn, p1);
        note(SOURCE, p1, false);
        assert!(unsent(&conn, p1));

        let (library, _running) = library_running(cx, &db_path, SOURCE, &host);
        assert!(failed(&conn, SOURCE, p1), "the launch counts it as failed");

        let second = member_ids(&conn, p1)[0];
        library.update(cx, |library, cx| {
            library.remove_playlist_members(&[second], cx)
        });
        cx.run_until_parked();

        assert_eq!(served(&host, "p1"), ["t1", "t2"]);
        assert_eq!(source_playlists::items(&conn, p1).unwrap(), ["t1", "t2"]);
        assert!(!unsent(&conn, p1), "and read back");

        host.stop("test over");
    }

    #[gpui::test]
    fn an_undo_step_outlives_a_refresh_that_changed_nothing(cx: &mut gpui::TestAppContext) {
        const SOURCE: &str = "plugin:echo-undo-kept";
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = echo(&tmp, all_edits(), json!({})) else {
            return;
        };
        let (db_path, conn) = library(&tmp);
        refresh(&host, &db_path, SOURCE);
        let p1 = mirror_of(&conn, SOURCE, "p1");
        let (library, _running) = library_running(cx, &db_path, SOURCE, &host);

        let first = member_ids(&conn, p1)[0];
        library.update(cx, |library, cx| {
            library.remove_playlist_members(&[first], cx)
        });
        cx.run_until_parked();
        assert_eq!(served(&host, "p1"), ["t2"]);

        assert!(!refresh(&host, &db_path, SOURCE), "nothing moved");
        let undone = library.update(cx, |library, cx| library.undo_playlists(cx));
        cx.run_until_parked();

        assert!(undone);
        assert_eq!(served(&host, "p1"), ["t1", "t2"]);

        host.stop("test over");
    }

    #[gpui::test]
    fn an_edit_whose_unsent_mark_cant_be_written_isnt_made(cx: &mut gpui::TestAppContext) {
        const SOURCE: &str = "plugin:echo-unmarked";
        let tmp = tempfile::tempdir().unwrap();
        let Some(host) = echo(&tmp, all_edits(), json!({})) else {
            return;
        };
        let (db_path, conn) = library(&tmp);
        refresh(&host, &db_path, SOURCE);
        let p1 = mirror_of(&conn, SOURCE, "p1");
        let (library, _running) = library_running(cx, &db_path, SOURCE, &host);

        // Stands in for the mark's write giving up on a busy database.
        conn.execute_batch(
            "CREATE TRIGGER busy BEFORE UPDATE OF unsent ON playlists WHEN NEW.unsent = 1
             BEGIN SELECT RAISE(ABORT, 'database is locked'); END",
        )
        .unwrap();
        let first = member_ids(&conn, p1)[0];
        library.update(cx, |library, cx| {
            library.remove_playlist_members(&[first], cx)
        });
        cx.run_until_parked();

        assert_eq!(source_playlists::items(&conn, p1).unwrap(), ["t1", "t2"]);
        assert_eq!(served(&host, "p1"), ["t1", "t2"]);
        assert!(!is_held(SOURCE, p1));
        let status = library.read_with(cx, |library, _| library.status());
        assert!(status.contains("Couldn't remove"), "{status}");

        host.stop("test over");
    }

    #[test]
    fn a_request_past_the_frame_cap_is_never_sent() {
        let long = "k".repeat(4000);
        let items: Vec<&str> = (0..300).map(|_| long.as_str()).collect();

        assert!(fits(json!({ "id": "p1", "items": items })).is_err());
        assert!(fits(json!({ "id": "p1", "items": ["a"] })).is_ok());
    }
}
