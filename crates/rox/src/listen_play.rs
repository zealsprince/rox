//! Playing what a list of listening shows: a name's library tracks, a song from its place in
//! its list, and the menu on a song row. The stats window and the year in review both draw
//! these lists and play them the same way.

use gpui::{App, Window};
use gpui_component::menu::PopupMenu;

use rox_core::QUEUE_CAP;
use rox_library::listens::{Rollup, TrackPlays};
use rox_panel_api::panel::{self, AppState};
use rox_playback::engine::shuffle_slice;
use rox_services::catalog::{Library, LocalCopy};
use rox_services::{plugins, unknown_resolver};

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum TrackList {
    Top,
    Recent,
}

/// The row a track menu opened on, taken whole so a reload under the open menu can't move it.
#[derive(Clone)]
pub(crate) struct MenuTarget {
    /// The song as its listen recorded it, with the path of the copy the menu acts on.
    pub(crate) text: panel::CopyText,
    /// The id the menu's actions run on: the local copy's when there is one, as play_rows
    /// queues, so a radio row never runs on the station.
    pub(crate) id: i64,
    track_id: i64,
    last_played: i64,
    pub(crate) unknown: bool,
}

impl MenuTarget {
    pub(crate) fn at(
        rows: &[TrackPlays],
        files: &[Option<LocalCopy>],
        ix: usize,
    ) -> Option<MenuTarget> {
        let row = rows.get(ix)?;
        let local = files.get(ix).and_then(|local| local.as_ref());

        let mut text = panel::CopyText::from_listen(row);
        if let Some(local) = local {
            text.path = local.path.clone();
        }

        Some(MenuTarget {
            text,
            id: local.map_or(row.track_id, |local| local.track_id),
            track_id: row.track_id,
            last_played: row.last_played,
            unknown: is_unknown(row),
        })
    }

    /// Where the row sits in `rows` as they are now. A recent listen is the track at its time;
    /// a top track is the track.
    pub(crate) fn position(&self, list: TrackList, rows: &[TrackPlays]) -> Option<usize> {
        rows.iter().position(|row| {
            row.track_id == self.track_id
                && (list == TrackList::Top || row.last_played == self.last_played)
        })
    }
}

pub(crate) fn is_unknown(row: &TrackPlays) -> bool {
    row.source == rox_library::unknown::SOURCE
}

/// The library copy of each radio row's song, None for every other row.
pub(crate) fn local_files(library: &Library, rows: &[TrackPlays]) -> Vec<Option<LocalCopy>> {
    let names: Vec<(&str, &str)> = rows
        .iter()
        .map(|row| match row.live {
            true => (row.artist.as_str(), row.title.as_str()),
            false => ("", ""),
        })
        .collect();
    library.local_copies(&names)
}

/// The ids a name plays, read through `fetch` with a row limit: an artist or a genre shuffled
/// from all of its tracks, anything else in library order.
pub(crate) fn name_ids(by: Rollup, fetch: impl FnOnce(usize) -> Vec<i64>) -> Vec<i64> {
    match by {
        Rollup::Artist | Rollup::Genre => {
            let mut ids = fetch(usize::MAX);
            shuffle_slice(&mut ids);
            ids.truncate(QUEUE_CAP);
            ids
        }

        _ => fetch(QUEUE_CAP),
    }
}

/// Plays a name's library tracks. A name with none plays nothing.
pub(crate) fn play_name(state: &AppState, by: Rollup, name: &str, cx: &mut App) {
    let library = state.library.read(cx);
    let ids = name_ids(by, |limit| library.ids_for_rollup(by, name, limit));

    let Ok(keys) = library.keys_for(&ids) else {
        return;
    };
    if keys.is_empty() {
        return;
    }

    state.player.update(cx, |player, cx| player.play(keys, cx));
}

/// Plays a list of song rows from row `ix`, with the rows before it queued ahead.
pub(crate) fn play_rows(
    state: &AppState,
    rows: &[TrackPlays],
    files: &[Option<LocalCopy>],
    ix: usize,
    cx: &mut App,
) {
    if ix >= rows.len() {
        return;
    }

    // Never queue the station for a radio row: it would play what's on air now.
    let ids: Vec<i64> = rows
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let local = files.get(i).and_then(|local| local.as_ref());
            local.map_or(row.track_id, |local| local.track_id)
        })
        .collect();

    play_ids(state, &ids, ix, cx);
}

/// Plays track ids as a queue from `ids[ix]`. Ids the library can't resolve drop out, and
/// nothing plays when the starting one is among them.
pub(crate) fn play_ids(state: &AppState, ids: &[i64], ix: usize, cx: &mut App) {
    if ix >= ids.len() {
        return;
    }

    let resolved = {
        let library = state.library.read(cx);
        let resolve = |ids: &[i64]| library.queue_keys_for(ids).unwrap_or_default();
        let Some(key) = resolve(&ids[ix..=ix]).pop() else {
            return;
        };
        let mut keys = resolve(&ids[..ix]);
        let start = keys.len();
        keys.push(key);
        keys.extend(resolve(&ids[ix + 1..]));
        (keys, start)
    };
    let (keys, start) = resolved;

    let source = unknown_resolver::source_for(
        None,
        rox_core::settings::unknown_plugin().as_deref(),
        &plugins::searchable_sources(),
    );
    state.player.update(cx, |player, cx| {
        player.play_at(keys, start, cx);

        player.set_unknown_source(source);
    });
}

/// What each listen plays: a radio row's library copy, any other row's own track while the
/// library holds it (`held`), and None for the rest. A radio row never plays its station.
pub(crate) fn heard_ids(
    rows: &[TrackPlays],
    held: &[bool],
    files: &[Option<LocalCopy>],
) -> Vec<Option<i64>> {
    rows.iter()
        .enumerate()
        .map(|(i, row)| match row.live {
            true => files.get(i).and_then(|f| f.as_ref()).map(|f| f.track_id),
            false => held
                .get(i)
                .copied()
                .unwrap_or(false)
                .then_some(row.track_id),
        })
        .collect()
}

/// A stretch of listens as a queue, given oldest first as `(played_at, what it plays)`. It starts
/// at the first playable listen inside `from`, or at the first of all when `from` holds none.
/// Past `cap`, it keeps the stretch around the start. None when nothing plays.
pub(crate) fn heard_queue(
    heard: &[(i64, Option<i64>)],
    from: Option<(i64, i64)>,
    cap: usize,
) -> Option<(Vec<i64>, usize)> {
    let playable: Vec<(i64, i64)> = heard
        .iter()
        .filter_map(|&(at, id)| Some((at, id?)))
        .collect();
    if playable.is_empty() || cap == 0 {
        return None;
    }

    let start = from
        .and_then(|(since, until)| {
            playable
                .iter()
                .position(|&(at, _)| at >= since && at < until)
        })
        .unwrap_or(0);

    let len = playable.len().min(cap);
    let first = start.saturating_sub(len / 2).min(playable.len() - len);
    let ids = playable[first..first + len]
        .iter()
        .map(|&(_, id)| id)
        .collect();

    Some((ids, start - first))
}

/// Plays the row a menu opened on from where it sits in the list, or alone when a reload took
/// it out.
pub(crate) fn play_target(
    state: &AppState,
    list: TrackList,
    target: &MenuTarget,
    rows: &[TrackPlays],
    files: &[Option<LocalCopy>],
    cx: &mut App,
) {
    if let Some(ix) = target.position(list, rows) {
        play_rows(state, rows, files, ix, cx);
        return;
    }

    let keys = state
        .library
        .read(cx)
        .queue_keys_for(&[target.id])
        .unwrap_or_default();
    if keys.is_empty() {
        return;
    }

    state.player.update(cx, |player, cx| player.play(keys, cx));
}

/// A song row's menu: copying alone for a song nobody could find, the track actions otherwise,
/// with `on_play` behind its play item.
pub(crate) fn track_menu(
    menu: PopupMenu,
    state: AppState,
    target: MenuTarget,
    window: &mut Window,
    cx: &mut App,
    on_play: impl Fn(&mut Window, &mut App) + 'static,
) -> PopupMenu {
    if target.unknown {
        return panel::copy_texts_submenu(menu, window, cx, vec![target.text]);
    }

    panel::track_actions_with(
        menu,
        state,
        vec![target.id],
        rox_i18n::t!("library-play"),
        panel::Extras {
            copy: Some(vec![target.text.clone()]),
            ..panel::Extras::default()
        },
        window,
        cx,
        on_play,
    )
}

#[cfg(test)]
mod tests {
    use rox_library::listens;
    use rox_library::rusqlite::{Connection, params};
    use rox_library::store;

    use super::*;

    fn library() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        conn
    }

    fn track(conn: &Connection, path: &str, artist: &str, album: &str, track_no: i64) -> i64 {
        conn.execute(
            "INSERT INTO tracks (source, path, title, artist, album, genre, year, track_no,
                                 duration_ms, size, mtime)
             VALUES ('local', ?1, ?1, ?2, ?3, 'G', 0, ?4, 180000, 0, 0)",
            params![path, artist, album, track_no],
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    fn ids(conn: &Connection, by: Rollup, name: &str) -> Vec<i64> {
        name_ids(by, |limit| {
            listens::ids_for_name(conn, by, name, limit, false).unwrap()
        })
    }

    #[test]
    fn an_album_in_the_library_plays_its_tracks_in_order() {
        let conn = library();
        let third = track(&conn, "/m/3.flac", "A", "Album", 3);
        let first = track(&conn, "/m/1.flac", "A", "Album", 1);
        let second = track(&conn, "/m/2.flac", "A", "Album", 2);
        track(&conn, "/m/other.flac", "A", "Other", 1);

        assert_eq!(ids(&conn, Rollup::Album, "Album"), [first, second, third]);
    }

    #[test]
    fn an_artist_plays_every_one_of_its_tracks() {
        let conn = library();
        let mut own: Vec<i64> = (1..=5)
            .map(|n| track(&conn, &format!("/m/{n}.flac"), "A", "Album", n))
            .collect();
        track(&conn, "/m/b.flac", "B", "Album", 6);

        let mut played = ids(&conn, Rollup::Artist, "A");
        played.sort_unstable();
        own.sort_unstable();
        assert_eq!(played, own);
    }

    #[test]
    fn a_name_the_library_doesnt_hold_plays_nothing() {
        let conn = library();
        track(&conn, "/m/1.flac", "A", "Album", 1);

        assert!(ids(&conn, Rollup::Album, "Gone").is_empty());
        assert!(ids(&conn, Rollup::Artist, "Gone").is_empty());
    }

    fn heard(track_id: i64, played_at: i64, live: bool) -> TrackPlays {
        TrackPlays {
            track_id,
            plays: 1,
            last_played: played_at,
            title: "t".into(),
            artist: "a".into(),
            album: "b".into(),
            album_artist: String::new(),
            year: 0,
            genre: String::new(),
            duration_ms: 0,
            codec: String::new(),
            bitrate_kbps: 0,
            sample_rate_hz: 0,
            bit_depth: 0,
            rating: 0,
            path: String::new(),
            live,
            source: "local".into(),
        }
    }

    /// Monday to Sunday of one week, an hour apart on each day: (day, track).
    fn week(listens: &[(i64, i64)]) -> Vec<(i64, Option<i64>)> {
        listens
            .iter()
            .map(|&(day, id)| (day * 86_400 + 3600, Some(id)))
            .collect()
    }

    fn day(n: i64) -> Option<(i64, i64)> {
        Some((n * 86_400, (n + 1) * 86_400))
    }

    #[test]
    fn a_week_plays_in_the_order_it_was_heard_from_the_day_pointed_at() {
        let heard = week(&[(0, 1), (0, 2), (2, 3), (2, 1), (5, 4)]);

        assert_eq!(
            heard_queue(&heard, day(2), 50),
            Some((vec![1, 2, 3, 1, 4], 2))
        );
    }

    #[test]
    fn a_day_with_nothing_starts_the_week_from_its_first_song() {
        let heard = week(&[(0, 1), (2, 3), (5, 4)]);

        assert_eq!(heard_queue(&heard, day(4), 50), Some((vec![1, 3, 4], 0)));
        assert_eq!(heard_queue(&heard, None, 50), Some((vec![1, 3, 4], 0)));
    }

    #[test]
    fn a_listen_with_nothing_to_play_drops_out() {
        let rows = [
            heard(1, 10, false),
            heard(2, 20, false),
            heard(7, 30, true),
            heard(7, 40, true),
        ];
        let held = [true, false, true, true];
        let copy = LocalCopy {
            track_id: 9,
            path: "/m/song.flac".into(),
        };
        let files = [None, None, Some(copy), None];

        let ids = heard_ids(&rows, &held, &files);
        assert_eq!(
            ids,
            [Some(1), None, Some(9), None],
            "a station alone never plays"
        );

        let heard: Vec<(i64, Option<i64>)> = rows.iter().map(|r| r.last_played).zip(ids).collect();
        assert_eq!(
            heard_queue(&heard, Some((15, 35)), 50),
            Some((vec![1, 9], 1))
        );
    }

    #[test]
    fn a_long_week_keeps_the_stretch_around_its_start() {
        let heard: Vec<(i64, Option<i64>)> = (0..100).map(|n| (n, Some(n))).collect();

        let (ids, start) = heard_queue(&heard, Some((50, 51)), 10).unwrap();
        assert_eq!(ids, (45..55).collect::<Vec<_>>());
        assert_eq!(ids[start], 50);

        let (ids, start) = heard_queue(&heard, Some((2, 3)), 10).unwrap();
        assert_eq!((ids[0], start), (0, 2));

        let (ids, start) = heard_queue(&heard, Some((98, 99)), 10).unwrap();
        assert_eq!((ids[0], ids[start]), (90, 98));
    }

    #[test]
    fn a_week_with_nothing_playable_has_no_queue() {
        assert_eq!(heard_queue(&[(1, None), (2, None)], None, 50), None);
        assert_eq!(heard_queue(&[], day(0), 50), None);
    }
}
