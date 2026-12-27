//! A person's own add to the queue or a playlist. One that holds part of a grouping goes by the
//! answer in the settings, and asks while there's none. The control socket, an import and a play
//! go straight to the player or the library and add what they were given.

use gpui::App;
use rox_core::settings::declared::{self, Choice};
use rox_core::settings::{GroupingAdd, Settings};
use rox_library::cue::TrackKey;
use rox_services::grouping_adds::{self, Beside, Cut, Step};

use crate::openers;
use crate::panel::AppState;

/// Where an add goes. Each has an answer of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Queue,
    Playlist,
}

impl Target {
    pub fn setting(self) -> &'static Choice<Settings, GroupingAdd> {
        match self {
            Target::Queue => &declared::QUEUE_GROUPINGS,
            Target::Playlist => &declared::PLAYLIST_GROUPINGS,
        }
    }
}

type Answered = Box<dyn FnOnce(GroupingAdd, &mut App)>;

/// An add waiting for its answer. Dropped without one, it adds nothing.
pub struct Ask {
    pub state: AppState,
    pub target: Target,
    pub cut: Cut,
    pub run: Answered,
}

/// The place in a playlist an add goes: before a member, or at the end. `reversed` is for a view
/// that lists the playlist from its end, where the pick is in the order shown.
#[derive(Clone, Copy)]
pub struct PlaylistPlace {
    pub playlist: i64,
    pub before: Option<i64>,
    pub reversed: bool,
}

pub fn queue_ids(state: &AppState, ids: &[i64], next: bool, cx: &mut App) {
    let state = state.clone();

    fill_ids(
        &state.clone(),
        ids.to_vec(),
        Target::Queue,
        |state, cx| state.player.read(cx).beside_add(next),
        move |ids, cx| {
            if let Ok(keys) = state.library.read(cx).keys_for(&ids) {
                queue(&state, keys, next, cx);
            }
        },
        cx,
    );
}

/// As [`queue_ids`] for keys, some of which may not be in the library.
pub fn queue_keys(state: &AppState, keys: Vec<TrackKey>, next: bool, cx: &mut App) {
    if Target::Queue.setting().now() == GroupingAdd::Picked {
        return queue(state, keys, next, cx);
    }

    let library = state.library.read(cx);
    let picks: Vec<Option<i64>> = keys.iter().map(|key| library.id_for_key(key)).collect();
    let state = state.clone();

    fill(
        &state.clone(),
        &picks,
        Target::Queue,
        |state, cx| state.player.read(cx).beside_add(next),
        move |steps, cx| {
            let library = state.library.read(cx);
            let keys = steps
                .into_iter()
                .filter_map(|step| match step {
                    Step::Pick(at) => keys.get(at).cloned(),
                    Step::Other(id) => library.keys_for(&[id]).ok()?.pop(),
                })
                .collect();
            queue(&state, keys, next, cx);
        },
        cx,
    );
}

fn queue(state: &AppState, keys: Vec<TrackKey>, next: bool, cx: &mut App) {
    if keys.is_empty() {
        return;
    }

    state.player.update(cx, |player, cx| match next {
        true => player.play_next(keys, cx),
        false => player.enqueue(keys, cx),
    });
}

/// Adds to the end of a playlist.
pub fn add_to_playlist(state: &AppState, playlist: i64, ids: Vec<i64>, cx: &mut App) {
    let library = state.library.clone();
    let end = PlaylistPlace {
        playlist,
        before: None,
        reversed: false,
    };

    playlist_ids(
        state,
        ids,
        Some(end),
        move |ids, cx| {
            library.update(cx, |library, cx| {
                library.add_to_playlist(playlist, &ids, cx)
            });
        },
        cx,
    );
}

/// Gives `then` the tracks to add to a playlist, in the order of `ids`. Without a `place` they're
/// for a new one.
pub fn playlist_ids(
    state: &AppState,
    ids: Vec<i64>,
    place: Option<PlaylistPlace>,
    then: impl FnOnce(Vec<i64>, &mut App) + 'static,
    cx: &mut App,
) {
    let beside = |state: &AppState, cx: &App| {
        place
            .map(|place| beside_in(state, place, cx))
            .unwrap_or_default()
    };

    fill_ids(state, ids, Target::Playlist, beside, then, cx);
}

fn beside_in(state: &AppState, place: PlaylistPlace, cx: &App) -> Beside {
    let members = state.library.read(cx).playlist_tracks(place.playlist);
    let at = place
        .before
        .and_then(|before| members.iter().position(|held| held.member_id == before))
        .unwrap_or(members.len());

    let (above, below) = members.split_at(at);
    let before = above.iter().rev().map(|held| Some(held.track_id)).collect();
    let after = below.iter().map(|held| Some(held.track_id)).collect();
    match place.reversed {
        true => Beside {
            before: after,
            after: before,
        },
        false => Beside { before, after },
    }
}

fn fill_ids(
    state: &AppState,
    ids: Vec<i64>,
    target: Target,
    beside: impl FnOnce(&AppState, &App) -> Beside,
    then: impl FnOnce(Vec<i64>, &mut App) + 'static,
    cx: &mut App,
) {
    let picks: Vec<Option<i64>> = ids.iter().copied().map(Some).collect();

    fill(
        state,
        &picks,
        target,
        beside,
        move |steps, cx| {
            let ids = steps
                .into_iter()
                .map(|step| match step {
                    Step::Pick(at) => ids[at],
                    Step::Other(id) => id,
                })
                .collect();
            then(ids, cx);
        },
        cx,
    );
}

fn fill(
    state: &AppState,
    picks: &[Option<i64>],
    target: Target,
    beside: impl FnOnce(&AppState, &App) -> Beside,
    then: impl FnOnce(Vec<Step>, &mut App) + 'static,
    cx: &mut App,
) {
    let answer = target.setting().now();
    let library = state.library.read(cx);
    let cut = library
        .projection()
        .filter(|_| answer != GroupingAdd::Picked)
        .and_then(|projection| {
            let row_of = |id: i64| library.row_of(id);
            let rows: Vec<Option<u32>> = picks.iter().map(|id| id.and_then(row_of)).collect();
            grouping_adds::cut(projection, &rows, || beside(state, cx), row_of)
        });
    let Some(cut) = cut else {
        return then((0..picks.len()).map(Step::Pick).collect(), cx);
    };

    if answer != GroupingAdd::Ask {
        return then(cut.steps(answer), cx);
    }

    let asked = cut.clone();
    let ask = Ask {
        state: state.clone(),
        target,
        cut,
        run: Box::new(move |answer, cx| then(asked.steps(answer), cx)),
    };
    openers::grouping_ask(ask, cx);
}
